pub mod advanced_stages;
pub mod auto_ca;
mod burst_and_highlight;
pub mod capture_deconv;
mod mhc_demosaic;
mod phase_aware;
pub mod prepare_hlrecon;
pub mod rcd_demosaic;
pub mod xtrans_demosaic;

use std::borrow::Cow;

pub use advanced_stages::{
    BurstFrameRole, BurstGpuFrameSpec, BurstGpuUniforms, BurstGpuWarpMode, BurstHighlightSafeguard,
    BurstMergeMode, CaDefringeConfig, CaDefringeUniforms, DemosaicMethod, DemosaicNeuralConfig,
    DemosaicNeuralUniforms, DemosaicedStageOutput, LinearBurstFrame, MergedLinearBurst,
    MosaicDenoiseConfig, MosaicDenoiseUniforms, MosaicPhaseBounds, NEURAL_DEMOSAIC_WEIGHT_COUNT,
    NeuralDemosaicWeights, NeuralWeightsError, RawDevelopStageOptions,
    align_linear_xtrans_cfa_pair, cpu_ca_defringe_in_place, cpu_ca_defringe_rgb_f32,
    cpu_denoise_mosaic_f32, cpu_half_size_demosaic_f32, cpu_neural_demosaic_f32,
    demosaic_scene_linear_with_options, merge_cfa_burst_gpu_or_cpu, merge_linear_cfa_burst,
    merge_linear_xtrans_cfa_burst, resample_same_color_xtrans_cfa,
    resample_same_color_xtrans_cfa_into, try_cpu_ca_defringe_in_place, try_cpu_ca_defringe_rgb_f32,
    try_cpu_denoise_mosaic_f32,
};
pub use auto_ca::{
    AutoCaUniforms, LateralCaPolynomial, apply_auto_ca_cfa_f32_simd,
    apply_auto_ca_cfa_roi_f32_simd, apply_xtrans_auto_ca_cfa_f32_simd,
    estimate_or_reuse_auto_ca_for_roi, estimate_raw_lateral_ca_polynomial,
    estimate_scaled_auto_ca_polynomial, estimate_scaled_xtrans_auto_ca_polynomial,
    estimate_xtrans_auto_ca_polynomial, normalize_auto_ca_strength,
};
pub(crate) use burst_and_highlight::{
    demosaic_bayer_u16_le, finish_white_balanced_raw_rgb_with_noise,
};
pub use burst_and_highlight::{develop_raw_to_rgb, merge_burst_frames, neutral_highlight_blend};
pub use capture_deconv::{
    CaptureDeconvConfig, CaptureDeconvRecipeExt, CaptureDeconvUniforms, cpu_capture_deconv_rl,
    cpu_capture_deconv_rl_in_place,
};
pub use mhc_demosaic::{
    apply_dpc_5x5, cpu_mhc_demosaic_bayer_f32_unbounded, quantize_rgb_float_plane,
};
pub(crate) use phase_aware::{
    demosaic_bayer_u16_phase_aware_f32_for_recipe, maybe_denoise_bayer_u16_le_cpu,
};
pub use phase_aware::{
    demosaic_bayer_u16_phase_aware_f32_with_recipe, demosaic_bayer_u16_phase_aware_with_recipe,
};
pub use prepare_hlrecon::{
    BayerPrepareHlreconConfig, BayerPrepareHlreconUniforms, cpu_prepare_and_hlrecon_bayer,
    rawloader_rgbg_to_phase_slots,
};
pub use rcd_demosaic::{
    DemosaicRcdConfig, DemosaicRcdRecipeExt, DemosaicRcdUniforms, cpu_rcd_demosaic_bayer_f32,
    suppress_false_color_and_specular_cpu,
};
pub use xtrans_demosaic::{
    DemosaicXTransConfig, DemosaicXTransRecipeExt, DemosaicXTransUniforms, RawCfaLayout,
    XTransCfaPattern, cpu_xtrans_demosaic_f32, demosaic_xtrans_scene_linear_cpu,
};

use super::{
    RgbBuffer,
    cfa::BayerCfa,
    negative::{
        RawMosaic, SceneLinearRawPayload, decode_and_normalize_mosaic_with_recipe,
        transform_camera_rgb_to_linear_rec2020_in_place_simd,
    },
};
#[cfg(test)]
use crate::capture::transform::PixelSize;
use crate::{
    color_science::{
        OutputColorSpace, compress_out_of_gamut_rec2020_in_place_simd,
        gamut_map_and_encode_rec2020_yrg, gamut_map_rec2020_plane_to_rgb8_simd,
    },
    constants::{BYTES_PER_U16, JPEG_SOI_MARKER, RGB_CHANNELS},
    recipe::FilmRecipe,
};

const SINGLE_FRAME: usize = 1;
/// Raw sensor channel level (before WB) where clipped-channel floor reconstruction starts.
pub(crate) const RAW_HIGHLIGHT_RECON_START: f32 = 0.86;
/// Raw sensor clip point (`>= 0.98` of white level before WB gain) treated as saturated.
pub const RAW_SENSOR_CLIP_THRESHOLD: f32 = 0.98;
/// Reconstructed post-WB minimum channel level where highlight chroma begins desaturating.
const POST_WB_NEUTRAL_MIN_START: f32 = 0.80;
/// Reconstructed post-WB minimum channel level where highlight chroma is fully neutral.
const POST_WB_NEUTRAL_MIN_END: f32 = 1.05;
/// Post-WB channel ceiling (`1.0`) above which asymmetric WB clipping occurs.
pub(crate) const POST_WB_CLIP_CEILING: f32 = 1.0;
/// Post-WB peak value where clipped highlight desaturation reaches full strength.
const POST_WB_NEUTRAL_MAX_END: f32 = 1.20;
/// Slope for gentle highlight chroma rolloff on extreme post-WB excess.
const POST_WB_GAMUT_DESAT_SLOPE: f32 = 2.0;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_WB_PIXELS: usize = 4096;

fn normalize_bayer_input_to_u16_le(
    file_bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Cow<'_, [u8]>, Box<dyn std::error::Error>> {
    let expected_8bit = (width as usize)
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow")?;
    let expected_16bit = expected_8bit
        .checked_mul(BYTES_PER_U16)
        .ok_or("Buffer size overflow")?;

    if file_bytes.len() == expected_16bit {
        Ok(Cow::Borrowed(file_bytes))
    } else if file_bytes.len() == expected_8bit {
        let mut out = Vec::with_capacity(expected_16bit);
        for &b in file_bytes {
            out.push(0);
            out.push(b);
        }
        Ok(Cow::Owned(out))
    } else {
        let input_len = file_bytes.len();
        Err(format!(
            "Unrecognized raw format: {input_len} bytes (expected DNG/TIFF header, JPEG SOI, or {width}×{height}={expected_8bit} Bayer bytes)"
        )
        .into())
    }
}

/// Converts raw Bayer CFA image data to RGB pixels via demosaicing.
///
/// Accepts JPEG, DNG/TIFF, or raw 8/16-bit Bayer buffers and writes the
/// decoded RGB result into `buffer`.
///
/// # Errors
///
/// Returns an error if the input format is unrecognized or buffer dimensions
/// don't match the expected Bayer layout.
pub fn demosaic_raw<'a>(
    file_bytes: &'a [u8],
    width: u32,
    height: u32,
    buffer: &'a mut RgbBuffer,
) -> Result<Cow<'a, [u8]>, Box<dyn std::error::Error>> {
    demosaic_raw_with_recipe(file_bytes, width, height, 0.0, 0.0, 0.0, buffer)
}

fn build_sensor_calibration_recipe(
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> FilmRecipe {
    FilmRecipe {
        black_level,
        dpc_threshold,
        gic_threshold,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..FilmRecipe::default()
    }
}

fn demosaic_scene_linear_mosaic_to_linear_rec2020(
    mosaic: &RawMosaic,
    sl: &std::sync::Arc<SceneLinearRawPayload>,
    sensor_recipe: &FilmRecipe,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    let mut cam_rgb = demosaic_scene_linear_cfa_f32_for_recipe(
        &sl.cfa_f32,
        mosaic.size.width,
        mosaic.size.height,
        mosaic.cfa,
        sensor_recipe,
        mosaic.dng_noise,
    )?;
    SceneLinearRawPayload::apply_post_demosaic_opcodes_arc(
        sl,
        mosaic.size.width as usize,
        mosaic.size.height as usize,
        &mut cam_rgb,
    );
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cam_rgb,
        &sl.calibration.cam_to_rec2020_d65,
        sl.calibration.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cam_rgb);
    compress_out_of_gamut_rec2020_in_place_simd(&mut cam_rgb);
    Ok(cam_rgb)
}

/// Converts raw Bayer CFA image data to RGB pixels via demosaicing with recipe sensor parameters
/// (`black_level`, `dpc_threshold`, and `gic_threshold`).
///
/// # Errors
///
/// Returns an error if the input format is unrecognized or buffer dimensions
/// don't match the expected Bayer layout.
pub fn demosaic_raw_with_recipe<'a>(
    file_bytes: &'a [u8],
    width: u32,
    height: u32,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
    buffer: &'a mut RgbBuffer,
) -> Result<Cow<'a, [u8]>, Box<dyn std::error::Error>> {
    if file_bytes.starts_with(&JPEG_SOI_MARKER) {
        let img = crate::capture::image_ops::load_image_from_memory_bounded(file_bytes)
            .map_err(|e| e.to_string())?;
        let rgb = img.to_rgb8();
        let (w, h) = (rgb.width(), rgb.height());
        buffer.width = w;
        buffer.height = h;
        buffer.pixels = rgb.into_raw();
        return Ok(Cow::Borrowed(&buffer.pixels));
    }

    let sensor_recipe = build_sensor_calibration_recipe(black_level, dpc_threshold, gic_threshold);
    if let Ok(mosaic) = decode_and_normalize_mosaic_with_recipe(file_bytes, &sensor_recipe) {
        buffer.width = mosaic.size.width;
        buffer.height = mosaic.size.height;
        if let Some(ref sl) = mosaic.scene_linear {
            let lin_2020 =
                demosaic_scene_linear_mosaic_to_linear_rec2020(&mosaic, sl, &sensor_recipe)?;
            buffer.pixels = gamut_map_rec2020_plane_to_rgb8_simd(&lin_2020, OutputColorSpace::Srgb);
            return Ok(Cow::Borrowed(&buffer.pixels));
        }
        let bytes = mosaic.as_le_bytes();
        buffer.pixels = demosaic_bayer_u16_le_with_recipe(
            &bytes,
            mosaic.size.width,
            mosaic.size.height,
            mosaic.cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
        )?;
        return Ok(Cow::Borrowed(&buffer.pixels));
    }

    let bayer_16_cow = normalize_bayer_input_to_u16_le(file_bytes, width, height)?;
    buffer.width = width;
    buffer.height = height;
    buffer.pixels = demosaic_bayer_u16_le_with_recipe(
        &bayer_16_cow,
        width,
        height,
        BayerCfa::Rggb,
        black_level,
        dpc_threshold,
        gic_threshold,
    )?;
    Ok(Cow::Borrowed(&buffer.pixels))
}

/// Unquantized 32-bit float `[f32; 3]` demosaiced image plane paired with `(width, height)`.
pub type DemosaicedFloatPlane = (Vec<[f32; RGB_CHANNELS]>, u32, u32);

/// Demosaics raw Bayer CFA image data (DNG/TIFF or raw 8/16-bit Bayer buffer) directly into
/// unquantized 32-bit float `[f32; 3]` pixels (`[0.0, 1.0]`), returning `(pixels, width, height)`.
///
/// # Errors
///
/// Returns an error if the input format is unrecognized or buffer dimensions do not match.
pub fn demosaic_raw_f32_with_recipe(
    file_bytes: &[u8],
    width: u32,
    height: u32,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<DemosaicedFloatPlane, Box<dyn std::error::Error>> {
    if file_bytes.starts_with(&JPEG_SOI_MARKER) {
        let img = crate::capture::image_ops::load_image_from_memory_bounded(file_bytes)
            .map_err(|e| e.to_string())?;
        let rgb32 = img.to_rgb32f();
        let (w, h) = (rgb32.width(), rgb32.height());
        let floats = rgb32.into_raw();
        let plane = floats
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .map(|&[r, g, b]| [r.clamp(0.0, 1.0), g.clamp(0.0, 1.0), b.clamp(0.0, 1.0)])
            .collect();
        return Ok((plane, w, h));
    }

    let sensor_recipe = build_sensor_calibration_recipe(black_level, dpc_threshold, gic_threshold);
    if let Ok(mosaic) = decode_and_normalize_mosaic_with_recipe(file_bytes, &sensor_recipe) {
        if let Some(ref sl) = mosaic.scene_linear {
            let mut plane =
                demosaic_scene_linear_mosaic_to_linear_rec2020(&mosaic, sl, &sensor_recipe)?;
            for px in &mut plane {
                *px = gamut_map_and_encode_rec2020_yrg(*px, OutputColorSpace::Srgb);
            }
            return Ok((plane, mosaic.size.width, mosaic.size.height));
        }
        let bytes = mosaic.as_le_bytes();
        let plane = demosaic_bayer_u16_le_f32_with_recipe(
            &bytes,
            mosaic.size.width,
            mosaic.size.height,
            mosaic.cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
        )?;
        return Ok((plane, mosaic.size.width, mosaic.size.height));
    }

    let bayer_16_cow = normalize_bayer_input_to_u16_le(file_bytes, width, height)?;
    let plane = demosaic_bayer_u16_le_f32_with_recipe(
        &bayer_16_cow,
        width,
        height,
        BayerCfa::Rggb,
        black_level,
        dpc_threshold,
        gic_threshold,
    )?;
    Ok((plane, width, height))
}

/// Demosaics a 16-bit little-endian RGGB mosaic (for example an
/// [`AlignedMosaic`](super::negative::AlignedMosaic)) to 8-bit interleaved RGB on the CPU.
///
/// # Errors
///
/// Returns an error if the buffer is shorter than `width × height` samples or the size
/// overflows.
pub fn demosaic_rggb_u16_le(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    demosaic_bayer_u16_le(u16_le_bytes, width, height, BayerCfa::Rggb)
}

/// Demosaics a 16-bit little-endian RGGB mosaic with optional sensor black-level subtraction,
/// defective pixel correction (`dpc_threshold`), and green imbalance correction (`gic_threshold`).
///
/// # Errors
///
/// Returns an error if the buffer is shorter than `width × height` samples or the size overflows.
pub fn demosaic_rggb_u16_le_with_recipe(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    demosaic_bayer_u16_le_with_recipe(
        u16_le_bytes,
        width,
        height,
        BayerCfa::Rggb,
        black_level,
        dpc_threshold,
        gic_threshold,
    )
}

/// Resolves the Poisson-Gaussian `(noise_a, noise_b)` variance pair for `recipe`, honoring an
/// explicit calibrated [`super::dng_opcode::DngNoiseModel`] when provided and falling back to
/// [`super::dng_opcode::DngNoiseModel::from_iso`].
#[must_use]
pub(crate) const fn resolve_bayer_noise_ab_for_recipe(
    recipe: &FilmRecipe,
    dng_noise: Option<super::dng_opcode::DngNoiseModel>,
) -> (f32, f32) {
    if let Some(model) = dng_noise {
        return (model.noise_a, model.noise_b);
    }
    let fallback = super::dng_opcode::DngNoiseModel::from_iso(recipe.iso);
    (fallback.noise_a, fallback.noise_b)
}

/// Runs CPU same-phase Poisson-Gaussian Bayer denoising ([`crate::cpu_reference::spatial_denoise::denoise_bayer_plane_cpu`])
/// when `recipe.denoise_luma > 0.0 || recipe.denoise_chroma > 0.0`, followed by 5×5 Malvar-He-Cutler
/// RGGB demosaicing into unquantized `[f32; 3]` pixels (`[0.0, 1.0]`).
///
/// # Errors
///
/// Returns an error if the buffer is shorter than `width * height * 2` bytes or dimensions overflow.
pub fn demosaic_rggb_u16_le_f32_for_recipe(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    demosaic_rggb_u16_le_f32_for_recipe_with_noise(u16_le_bytes, width, height, recipe, None)
}

pub(crate) fn demosaic_rggb_u16_le_f32_for_recipe_with_noise(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    dng_noise: Option<super::dng_opcode::DngNoiseModel>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    let denoised = maybe_denoise_bayer_u16_le_cpu(u16_le_bytes, width, height, recipe, dng_noise)?;
    demosaic_rggb_u16_le_f32_with_recipe(
        &denoised,
        width,
        height,
        recipe.black_level,
        recipe.dpc_threshold,
        recipe.gic_threshold,
    )
}

/// Demosaics a 16-bit little-endian RGGB mosaic directly into unquantized 32-bit float `[f32; 3]`
/// pixels (`[0.0, 1.0]`) with optional sensor black-level subtraction, defective pixel correction,
/// and green imbalance correction.
///
/// # Errors
///
/// Returns an error if the buffer is shorter than `width × height` samples or the size overflows.
pub fn demosaic_rggb_u16_le_f32_with_recipe(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    demosaic_bayer_u16_le_f32_with_recipe(
        u16_le_bytes,
        width,
        height,
        BayerCfa::Rggb,
        black_level,
        dpc_threshold,
        gic_threshold,
    )
}

pub(crate) fn demosaic_bayer_u16_le_f32_with_recipe(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    if width < 4 || height < 4 {
        demosaic_bayer_u16_phase_aware_f32_with_recipe(
            u16_le_bytes,
            width,
            height,
            cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
        )
    } else {
        mhc_demosaic::cpu_mhc_demosaic_bayer_u16_le_f32(
            u16_le_bytes,
            width,
            height,
            cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
        )
        .map_err(Into::into)
    }
}

pub(crate) fn demosaic_bayer_u16_le_with_recipe(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    black_level: f32,
    dpc_threshold: f32,
    gic_threshold: f32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    if width < 4 || height < 4 {
        demosaic_bayer_u16_phase_aware_with_recipe(
            u16_le_bytes,
            width,
            height,
            cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
        )
    } else {
        mhc_demosaic::cpu_mhc_demosaic_bayer_u16_le(
            u16_le_bytes,
            width,
            height,
            cfa,
            black_level,
            dpc_threshold,
            gic_threshold,
        )
        .map_err(Into::into)
    }
}

/// Runs automatic Green-anchored lateral CA correction on an unbounded scene-linear `f32` CFA
/// plane (preserving `< 0.0` zero-mean shadow noise and `> 1.0` Opposed Highlight Reconstruction
/// & HDR burst headroom unclipped), followed by Ratio Corrected Demosaicing (`RCD` + High-ISO Dual
/// `Wiener LMMSE`), WB-adaptive Generalized Anscombe VST + 5-scale `Y0U0V0` À-Trous wavelet
/// denoising, and optional 4-iteration clip-safe Richardson-Lucy capture deconvolution.
///
/// # Errors
///
/// Returns an error if dimensions are zero or `cfa_f32` is shorter than `width * height`.
pub fn demosaic_scene_linear_cfa_f32_for_recipe(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    recipe: &FilmRecipe,
    dng_noise: Option<super::dng_opcode::DngNoiseModel>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    let ca_poly = estimate_scaled_auto_ca_polynomial(
        cfa_f32,
        width,
        height,
        cfa,
        recipe.effective_raw_auto_ca_amount(),
    );
    demosaic_scene_linear_cfa_f32_with_ca_poly(
        cfa_f32, width, height, cfa, recipe, dng_noise, ca_poly,
    )
}

/// Variant of [`demosaic_scene_linear_cfa_f32_for_recipe`] accepting a pre-estimated
/// `Option<LateralCaPolynomial>` so callers never estimate lateral CA polynomials twice.
///
/// # Errors
///
/// Returns an error if dimensions are zero or `cfa_f32` is shorter than `width * height`.
pub fn demosaic_scene_linear_cfa_f32_with_ca_poly(
    cfa_f32: &[f32],
    width: u32,
    height: u32,
    cfa: BayerCfa,
    recipe: &FilmRecipe,
    dng_noise: Option<super::dng_opcode::DngNoiseModel>,
    ca_poly: Option<LateralCaPolynomial>,
) -> Result<Vec<[f32; RGB_CHANNELS]>, Box<dyn std::error::Error>> {
    let w = usize::try_from(width).map_err(|_| "Width overflow")?;
    let h = usize::try_from(height).map_err(|_| "Height overflow")?;
    let ca_corrected_opt = ca_poly.map(|poly| apply_auto_ca_cfa_f32_simd(cfa_f32, w, h, cfa, poly));
    let active_cfa = ca_corrected_opt.as_deref().unwrap_or(cfa_f32);
    if width < 4 || height < 4 {
        return Ok(phase_aware::demosaic_tiny_scene_linear_cfa_3x3(
            active_cfa,
            (w, h),
            cfa,
            0.0,
        ));
    }
    let rcd_cfg = DemosaicRcdConfig::from_recipe_and_noise(width, height, cfa, recipe, dng_noise);
    let mut cam_rgb = cpu_rcd_demosaic_bayer_f32(active_cfa, &rcd_cfg)?;
    let stock_id = recipe.film_stock;
    let vst_cfg = <crate::cpu_reference::WaveletDenoiseConfig as crate::cpu_reference::WaveletDenoiseRecipeExt>::from_recipe_and_noise(
        recipe,
        dng_noise,
        stock_id,
        crate::cpu_reference::capture_wavelet_scale_mode_for_recipe(recipe),
    );
    if vst_cfg.is_active() {
        crate::cpu_reference::cpu_denoise_vst_atrous_in_place(
            &mut cam_rgb,
            width,
            height,
            &vst_cfg,
        );
    }
    let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(recipe, dng_noise, 1.0);
    if deconv_cfg.is_active() {
        cpu_capture_deconv_rl_in_place(&mut cam_rgb, width, height, &deconv_cfg);
    }
    Ok(cam_rgb)
}

mod white_balance;

pub use white_balance::{
    RawCalibration, RawWhiteBalance, normalize_raw_image, normalize_raw_mosaic,
};

#[cfg(test)]
mod wb_tests;
