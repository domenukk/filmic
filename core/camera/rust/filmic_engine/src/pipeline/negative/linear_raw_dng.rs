//! 3-channel DNG 1.4–1.7 `LinearRaw` (`SamplesPerPixel = 3`, `PhotometricInterpretation = 34892`)
//! decoder supporting striped and tiled IFDs (`0x0142..=0x0145`), `SubIFDs`, `8/10/12/14/16`-bit
//! integer with `LinearizationTable` (`0xC618`), IEEE 754 float `SampleFormat = 3` (`f16`/`fp24`/`f32`
//! with `Predictor = 3`), `Compression = 1` (uncompressed), `7` (ITU-T T.81 `SOF3` lossless JPEG),
//! `8`/`32946` (Deflate), `34892` (lossy JPEG), and `52546` (DNG 1.7 JPEG XL), per-channel
//! `BlackLevel`/`WhiteLevel`, DNG 1.6 `ProfileGainTableMap` (`0xCD2D`), `OpcodeList1/2/3`
//! (including `WarpFisheye` and honoring `recipe.lens_correction`), WB-adaptive VST wavelet
//! denoising, and clip-safe Richardson-Lucy capture deconvolution.

use super::scene_linear::{
    run_capture_deconv_rl_gpu_or_simd_in_place, run_vst_wavelet_denoise_gpu_or_simd_in_place,
    transform_camera_rgb_to_linear_rec2020_in_place_simd,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        transform::{PixelSize, TiffOrientation},
    },
    constants::RGB_CHANNELS,
    cpu_reference::wavelet_denoise::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, capture_wavelet_scale_mode_for_recipe,
    },
    pipeline::{
        dng_opcode::{
            DngColorCalibration, DngNoiseModel, DngOpcodeLists,
            apply_fix_vignette_radial_rgb_f32_simd, apply_opcode_list3_linear_rgb,
            apply_warp_fisheye_rgb_f32, apply_warp_rectilinear_rgb_f32_simd, decode_dng_linear_raw,
            invert_mat3,
        },
        raw::{CaptureDeconvConfig, CaptureDeconvRecipeExt},
    },
    recipe::FilmRecipe,
};

/// Decoded 3-channel `LinearRaw` (`cpp == 3`, `PhotometricInterpretation = 34892`) DNG ready for
/// scene-referred `Linear Rec.2020 (D65)` grading (`is_raw = 1`).
#[derive(Debug, Clone)]
pub struct DecodedLinearRawDng {
    pub plane_rec2020: Vec<[f32; RGB_CHANNELS]>,
    pub size: PixelSize,
    pub embedded_orientation: TiffOrientation,
    pub dng_noise: Option<DngNoiseModel>,
    pub calibration: Box<DngColorCalibration>,
    pub vst_denoise_applied: bool,
    pub deconv_applied: bool,
    pub pre_ca_applied: bool,
}

impl DecodedLinearRawDng {
    /// Consumes `self` and returns `plane_rec2020`, running WB-adaptive VST + 5-scale `Y0U0V0`
    /// À-Trous wavelet denoising and/or 4-iteration clip-safe Richardson-Lucy capture deconvolution
    /// in linear camera RGB when active on `recipe` and not yet applied during decode.
    #[must_use]
    pub fn into_plane_rec2020_for_recipe(
        mut self,
        recipe: &FilmRecipe,
    ) -> Vec<[f32; RGB_CHANNELS]> {
        let stock_id = recipe.film_stock;
        let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            recipe,
            self.dng_noise,
            stock_id,
            capture_wavelet_scale_mode_for_recipe(recipe),
        );
        let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(recipe, self.dng_noise, 1.0);
        let need_vst = !self.vst_denoise_applied && vst_cfg.is_active();
        let need_deconv = !self.deconv_applied && deconv_cfg.is_active();
        if (need_vst || need_deconv)
            && let Some(inv_m) = invert_mat3(&self.calibration.cam_to_rec2020_d65)
        {
            let inv_ev = 1.0 / self.calibration.baseline_exposure_gain.max(1.0e-6);
            transform_camera_rgb_to_linear_rec2020_in_place_simd(
                &mut self.plane_rec2020,
                &inv_m,
                inv_ev,
            );
            if need_vst {
                run_vst_wavelet_denoise_gpu_or_simd_in_place(
                    &mut self.plane_rec2020,
                    self.size.width,
                    self.size.height,
                    &vst_cfg,
                );
            }
            if need_deconv {
                run_capture_deconv_rl_gpu_or_simd_in_place(
                    &mut self.plane_rec2020,
                    self.size.width,
                    self.size.height,
                    &deconv_cfg,
                );
            }
            transform_camera_rgb_to_linear_rec2020_in_place_simd(
                &mut self.plane_rec2020,
                &self.calibration.cam_to_rec2020_d65,
                self.calibration.baseline_exposure_gain,
            );
            dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut self.plane_rec2020);
        }
        self.plane_rec2020
    }
}

fn map_dng_error(err: dng_io::DngError) -> CaptureError {
    let kind = match err.kind {
        dng_io::DngErrorKind::UnsupportedFormat | dng_io::DngErrorKind::UnsupportedCfa => {
            CaptureErrorKind::UnsupportedFormat
        }
        dng_io::DngErrorKind::InvalidInput => CaptureErrorKind::InvalidInput,
        dng_io::DngErrorKind::Io => CaptureErrorKind::Io,
        dng_io::DngErrorKind::Decode | dng_io::DngErrorKind::Encode => CaptureErrorKind::Decode,
    };
    CaptureError::new(kind, err.detail)
}

fn apply_stage2_polynomials_rgb(
    opcodes: &DngOpcodeLists,
    width: usize,
    height: usize,
    plane: &mut [[f32; RGB_CHANNELS]],
) {
    for poly in &opcodes.map_polynomials_2 {
        let Some((top, left, bottom, right)) = poly.area.clamped_bounds(height, width) else {
            continue;
        };
        let (rp, cp) = (poly.area.row_pitch.max(1), poly.area.col_pitch.max(1));
        let p_end = (poly.area.plane + poly.area.planes).min(RGB_CHANNELS);
        let mut row = top;
        while row < bottom {
            let mut col = left;
            while col < right {
                let px = &mut plane[row * width + col];
                for slot in px.iter_mut().take(p_end).skip(poly.area.plane) {
                    let s = f64::from(*slot);
                    let acc = poly
                        .coeffs
                        .iter()
                        .rev()
                        .fold(0.0_f64, |a, &c| a.mul_add(s, c));
                    if acc.is_finite() {
                        #[expect(
                            clippy::cast_possible_truncation,
                            reason = "finite f64 clamped to f32 range"
                        )]
                        let out = acc.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32;
                        *slot = out;
                    }
                }
                col = col.saturating_add(cp);
            }
            row = row.saturating_add(rp);
        }
    }
}

fn apply_linear_raw_stage2_and_stage3_opcodes(
    opcodes: &DngOpcodeLists,
    active_w: usize,
    active_h: usize,
    apply_lens_correction: bool,
    plane: &mut [[f32; RGB_CHANNELS]],
) {
    apply_stage2_polynomials_rgb(opcodes, active_w, active_h, plane);
    // Sensor shading `GainMap`s preserve radiometric flat-field calibration regardless of lens mode.
    apply_opcode_list3_linear_rgb(&opcodes.opcode_list_2, active_w, active_h, plane);
    if apply_lens_correction {
        apply_fix_vignette_radial_rgb_f32_simd(
            &opcodes.vignette_radial_2,
            active_w,
            active_h,
            plane,
        );
        apply_warp_rectilinear_rgb_f32_simd(&opcodes.warp_rectilinear_2, active_w, active_h, plane);
    }
    apply_opcode_list3_linear_rgb(&opcodes.opcode_list_3, active_w, active_h, plane);
    if apply_lens_correction {
        apply_fix_vignette_radial_rgb_f32_simd(
            &opcodes.vignette_radial_3,
            active_w,
            active_h,
            plane,
        );
        apply_warp_rectilinear_rgb_f32_simd(&opcodes.warp_rectilinear_3, active_w, active_h, plane);
        apply_warp_fisheye_rgb_f32(plane, active_w, active_h, &opcodes.warp_fisheye_3);
    }
}

/// Decodes a 3-channel `LinearRaw` (`PhotometricInterpretation = 34892`, `cpp == 3`) DNG into an
/// unbounded `Linear Rec.2020 (D65)` float plane (`None` when `bytes` is not a `LinearRaw` DNG).
#[must_use]
pub fn try_decode_linear_raw_dng(
    bytes: &[u8],
    fallback_iso: u32,
) -> Option<Result<DecodedLinearRawDng, CaptureError>> {
    let base_recipe = FilmRecipe {
        iso: fallback_iso,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        ..FilmRecipe::default()
    };
    try_decode_linear_raw_dng_with_recipe(bytes, &base_recipe)
}

/// Decodes a 3-channel `LinearRaw` (`cpp == 3`) DNG across all DNG 1.4–1.7 layouts and codecs,
/// honoring `LinearizationTable`, per-channel `BlackLevel`/`WhiteLevel`, `ProfileGainTableMap`,
/// `OpcodeList1/2/3` (including `WarpFisheye` gated by `recipe.lens_correction`), WB-adaptive VST
/// wavelet denoising, and 4-iteration clip-safe Richardson-Lucy deconvolution in linear camera RGB.
#[must_use]
pub fn try_decode_linear_raw_dng_with_recipe(
    bytes: &[u8],
    recipe: &FilmRecipe,
) -> Option<Result<DecodedLinearRawDng, CaptureError>> {
    let decoded = match decode_dng_linear_raw(bytes) {
        Ok(Some(d)) => d,
        Ok(None) => return None,
        Err(err) => return Some(Err(map_dng_error(err))),
    };
    let (w_u32, h_u32) = (decoded.size.width, decoded.size.height);
    let (active_w, active_h) = (w_u32 as usize, h_u32 as usize);
    let calib = decoded.calibration;
    let wb = calib.wb_gains;
    let mut plane = decoded.camera_rgb;
    for px in &mut plane {
        *px = [px[0] * wb[0], px[1] * wb[1], px[2] * wb[2]];
    }

    apply_linear_raw_stage2_and_stage3_opcodes(
        &decoded.metadata.opcodes,
        active_w,
        active_h,
        recipe.lens_correction.is_auto(),
        &mut plane,
    );

    if let Some(ref gtm) = decoded.metadata.profile_gain_table_map {
        gtm.apply_to_camera_rgb_in_place(
            active_w,
            active_h,
            &calib.cam_to_xyz_d50,
            calib.baseline_exposure_gain,
            &mut plane,
        );
    }

    let dng_noise = Some(
        decoded
            .noise_model
            .unwrap_or_else(|| DngNoiseModel::from_iso(recipe.iso)),
    );
    let stock_id = recipe.film_stock;
    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        recipe,
        dng_noise,
        stock_id,
        capture_wavelet_scale_mode_for_recipe(recipe),
    );
    let vst_denoise_applied = vst_cfg.is_active();
    if vst_denoise_applied {
        run_vst_wavelet_denoise_gpu_or_simd_in_place(&mut plane, w_u32, h_u32, &vst_cfg);
    }

    let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(recipe, dng_noise, 1.0);
    let deconv_applied = deconv_cfg.is_active();
    if deconv_applied {
        run_capture_deconv_rl_gpu_or_simd_in_place(&mut plane, w_u32, h_u32, &deconv_cfg);
    }

    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut plane,
        &calib.cam_to_rec2020_d65,
        calib.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut plane);

    let embedded_orientation = TiffOrientation::from_tag_value(decoded.orientation.tag_value())
        .unwrap_or(TiffOrientation::TopLeft);

    Some(Ok(DecodedLinearRawDng {
        plane_rec2020: plane,
        size: PixelSize {
            width: w_u32,
            height: h_u32,
        },
        embedded_orientation,
        dng_noise,
        calibration: Box::new(calib),
        vst_denoise_applied,
        deconv_applied,
        pre_ca_applied: false,
    }))
}
