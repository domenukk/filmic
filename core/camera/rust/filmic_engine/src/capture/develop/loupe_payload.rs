//! Darkroom `1:1` loupe negative caching and ROI sub-tile development across `2×2` Bayer,
//! `6×6` Fujifilm X-Trans (DNG & `.RAF`), `cpp == 3` `LinearRaw` DNG, and 32-bit float TIFFs.

use std::sync::{Arc, Mutex, PoisonError};

use dng_io::DecodedDngXTransMosaic;

use super::{
    LoupeTileContext, even_enclosing_rggb_crop_with_halo,
    linear_raw::{
        decode_tiff_rgb32f_plane, demosaic_rggb_scene_linear_gpu_or_cpu,
        slice_or_extract_cfa_f32_crop,
    },
    profile_eval::{
        LoupeDngProfileContext, SceneLinearRoiGradeMeta, apply_cropped_opcode_list3,
        apply_dng_profile_tables_to_camera_rgb, apply_profile_tables_to_decoded_linear_raw,
        apply_stage3_and_matrix_to_rec2020, convert_camera_rgb_to_rec2020_with_optional_profile,
        resolve_active_loupe_bayer_noise, resolve_bayer_mosaic_noise_model,
    },
    xtrans_dispatch::{
        demosaic_xtrans_scene_linear_gpu_or_cpu_with_ca_poly,
        finish_xtrans_full_frame_stage3_and_profiles, resolve_cached_xtrans_noise,
        try_decode_any_xtrans_mosaic,
    },
};
use crate::{
    capture::{
        error::CaptureError,
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    constants::{
        CAPTURE_DECONV_TILE_HALO_PX, RCD_TILE_HALO_RADIUS, RGB_CHANNELS, VST_ATROUS_FULL_HALO_PX,
    },
    cpu_reference::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
        rec2020_science::WorkingSpaceMode,
    },
    gpu_compute_pipeline::XTRANS_TILE_HALO_PX,
    pipeline::{
        RgbBuffer,
        cfa::{BayerCfa, XTRANS_CFA_DIM},
        dng_opcode::DngNoiseModel,
        negative::{
            AlignedMosaic, DecodedLinearRawDng, RawMosaic, SceneLinearRawPayload,
            decode_and_normalize_mosaic_with_recipe, extract_dng_tiff_orientation,
            resolve_dng_noise_model, try_decode_linear_raw_dng_with_recipe,
        },
        raw::{
            LateralCaPolynomial, apply_auto_ca_cfa_roi_f32_simd, estimate_or_reuse_auto_ca_for_roi,
            estimate_scaled_xtrans_auto_ca_polynomial,
        },
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

const XTRANS_PERIOD_U32: u32 = 6;
const _: () = assert!(XTRANS_PERIOD_U32 as usize == XTRANS_CFA_DIM);
/// Extra CFA border halo for pre-demosaic lateral CA polynomial warping inside `1:1` Bayer loupe ROIs.
const AUTO_CA_TILE_HALO_PX: u32 = 4;
const FULL_CA_CACHE_SLOTS: usize = 8;
const CA_FINGERPRINT_SAMPLES: usize = 16;
const FNV_OFFSET_BASIS_64: u64 = 0xCBF2_9CE4_8422_2325;
const FNV_PRIME_64: u64 = 0x0100_0000_01B3;

#[derive(Clone, Copy)]
struct CachedFullAutoCa {
    key: (u64, u32, u32, u8),
    base_poly: Option<LateralCaPolynomial>,
}

struct FullAutoCaRing {
    entries: [Option<CachedFullAutoCa>; FULL_CA_CACHE_SLOTS],
    next_idx: usize,
}

static FULL_BAYER_CA_CACHE: Mutex<FullAutoCaRing> = Mutex::new(FullAutoCaRing {
    entries: [None; FULL_CA_CACHE_SLOTS],
    next_idx: 0,
});

fn fingerprint_cfa_slice(cfa_f32: &[f32]) -> u64 {
    let mut hash = FNV_OFFSET_BASIS_64 ^ u64::try_from(cfa_f32.len()).unwrap_or(0);
    if cfa_f32.is_empty() {
        return hash;
    }
    let step = (cfa_f32.len() / CA_FINGERPRINT_SAMPLES).max(1);
    for i in 0..CA_FINGERPRINT_SAMPLES {
        let idx = (i * step).min(cfa_f32.len() - 1);
        hash ^= u64::from(cfa_f32[idx].to_bits());
        hash = hash.wrapping_mul(FNV_PRIME_64);
    }
    hash
}

fn cfa_cache_tag(cfa: BayerCfa) -> u8 {
    match cfa {
        BayerCfa::Rggb => 0,
        BayerCfa::Bggr => 1,
        BayerCfa::Grbg => 2,
        BayerCfa::Gbrg => 3,
    }
}

/// Returns the cached full-frame [`LateralCaPolynomial`] for `sl.cfa_f32`, scaled by
/// `normalize_auto_ca_strength(ca_amount)` (matching full-frame `estimate_scaled_auto_ca_polynomial`),
/// so zoomed `1:1` Bayer loupe ROIs reuse the exact full-frame polynomial cleanly.
fn get_or_estimate_full_bayer_auto_ca(
    cfa_f32: &[f32],
    size: PixelSize,
    cfa: BayerCfa,
    ca_amount: f32,
) -> Option<LateralCaPolynomial> {
    let strength = raw_develop::normalize_auto_ca_strength(ca_amount);
    if strength <= 0.0 {
        return None;
    }
    let (w, h) = (
        usize::try_from(size.width).ok()?,
        usize::try_from(size.height).ok()?,
    );
    let key = (
        fingerprint_cfa_slice(cfa_f32),
        size.width,
        size.height,
        cfa_cache_tag(cfa),
    );
    let base_poly = {
        let ring = FULL_BAYER_CA_CACHE
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        ring.entries
            .iter()
            .flatten()
            .find(|e| e.key == key)
            .map(|e| e.base_poly)
    }
    .unwrap_or_else(|| {
        let raw_poly = raw_develop::estimate_raw_lateral_ca_polynomial(cfa_f32, w, h, cfa);
        let estimated = (!raw_poly.is_negligible(w, h)).then_some(raw_poly);
        let mut ring = FULL_BAYER_CA_CACHE
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let slot = ring.next_idx % FULL_CA_CACHE_SLOTS;
        ring.entries[slot] = Some(CachedFullAutoCa {
            key,
            base_poly: estimated,
        });
        ring.next_idx = (slot + 1) % FULL_CA_CACHE_SLOTS;
        estimated
    });
    let scaled = base_poly?.scaled(strength);
    (!scaled.is_negligible(w, h)).then_some(scaled)
}

const fn canonical_f32_bits(v: f32) -> u32 {
    let bits = v.to_bits();
    if bits == (-0.0_f32).to_bits() {
        0.0_f32.to_bits()
    } else {
        bits
    }
}

/// Expands `region` by `halo` pixels on all sides and snaps `(x, y)` down and `(x1, y1)` up to
/// `6×6` Fujifilm X-Trans CFA lattice boundaries (clamped inside `bounds`), keeping `1:1` loupe
/// ROI demosaicing limited to the requested tile window while preserving exact CFA phase.
#[must_use]
pub fn enclosing_xtrans_6x6_crop_with_halo(
    region: PixelRect,
    bounds: PixelSize,
    halo: u32,
) -> PixelRect {
    if bounds.width == 0 || bounds.height == 0 {
        return PixelRect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
    }
    let min_left = region.x.saturating_sub(halo).min(bounds.width - 1);
    let min_top = region.y.saturating_sub(halo).min(bounds.height - 1);
    let x0 = (min_left / XTRANS_PERIOD_U32) * XTRANS_PERIOD_U32;
    let y0 = (min_top / XTRANS_PERIOD_U32) * XTRANS_PERIOD_U32;
    let max_right = region
        .x
        .saturating_add(region.width)
        .saturating_add(halo)
        .min(bounds.width)
        .max(x0.saturating_add(1).min(bounds.width));
    let max_bottom = region
        .y
        .saturating_add(region.height)
        .saturating_add(halo)
        .min(bounds.height)
        .max(y0.saturating_add(1).min(bounds.height));
    let x1 = max_right
        .next_multiple_of(XTRANS_PERIOD_U32)
        .min(bounds.width);
    let y1 = max_bottom
        .next_multiple_of(XTRANS_PERIOD_U32)
        .min(bounds.height);
    PixelRect {
        x: x0,
        y: y0,
        width: x1.saturating_sub(x0),
        height: y1.saturating_sub(y0),
    }
}

fn finish_scene_linear_roi_tile(
    plane: Vec<[f32; RGB_CHANNELS]>,
    (plane_size, grade_region, grade_orientation): (PixelSize, PixelRect, TiffOrientation),
    ctx: LoupeTileContext,
    (recipe, pre_ca_active, stock_id): (&FilmRecipe, bool, Option<FilmStockId>),
    (dng_noise, ev_gain): (Option<DngNoiseModel>, f32),
) -> Result<RgbBuffer, CaptureError> {
    let len_matches = usize::try_from(plane_size.pixel_count()).is_ok_and(|px| px == plane.len());
    let src_plane = if grade_region == PixelRect::full(plane_size)
        && grade_orientation == TiffOrientation::TopLeft
        && len_matches
    {
        plane
    } else {
        orient_region(&plane, 1, plane_size, grade_region, grade_orientation)?.0
    };
    let post_vst_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        chromatic_aberration_amount: if pre_ca_active {
            0.0
        } else {
            recipe.chromatic_aberration_amount
        },
        ..recipe.clone()
    };
    let gained_noise = dng_noise.map(|nm| nm.with_linear_gain(ev_gain));
    Ok(super::grade_float_window_with_tile_context(
        &src_plane,
        ctx,
        &post_vst_recipe,
        stock_id,
        gained_noise,
        WorkingSpaceMode::SceneLinearRec2020,
    ))
}

fn apply_bayer_loupe_auto_ca_if_needed<'a>(
    sl_cfa: &[f32],
    cropped_cfa: std::borrow::Cow<'a, [f32]>,
    (full_size, even_crop, cfa): (PixelSize, PixelRect, BayerCfa),
    ca_amount: f32,
) -> (
    std::borrow::Cow<'a, [f32]>,
    Option<LateralCaPolynomial>,
    bool,
) {
    let even_size = even_crop.size();
    let full_ca_poly = get_or_estimate_full_bayer_auto_ca(sl_cfa, full_size, cfa, ca_amount);
    if even_crop == PixelRect::full(full_size) {
        let active = full_ca_poly.is_some();
        return (cropped_cfa, full_ca_poly, active);
    }
    if let Some((reused_poly, _roi_uni)) = estimate_or_reuse_auto_ca_for_roi(
        &cropped_cfa,
        (even_size.width, even_size.height),
        (even_crop.x, even_crop.y),
        (full_size.width, full_size.height),
        cfa,
        ca_amount,
        full_ca_poly,
    ) {
        let corrected = apply_auto_ca_cfa_roi_f32_simd(
            &cropped_cfa,
            (even_size.width as usize, even_size.height as usize),
            (even_crop.x as usize, even_crop.y as usize),
            (full_size.width as usize, full_size.height as usize),
            cfa,
            reused_poly,
        );
        return (std::borrow::Cow::Owned(corrected), None, true);
    }
    (cropped_cfa, None, false)
}

pub(super) fn develop_scene_linear_roi_tile(
    sl: &Arc<SceneLinearRawPayload>,
    (size, cfa, region, eff_orientation): (PixelSize, BayerCfa, PixelRect, TiffOrientation),
    allow_rggb_subcrop: bool,
    ctx: LoupeTileContext,
    meta: SceneLinearRoiGradeMeta<'_>,
    recipe: &FilmRecipe,
) -> Result<RgbBuffer, CaptureError> {
    let requires_full_frame_stage3 = (recipe.lens_correction.is_auto()
        && !sl.calibration.stage3_lens.is_empty())
        || sl.calibration.stage3_lens.trim_bounds().is_some();
    let even_crop = if !allow_rggb_subcrop || requires_full_frame_stage3 {
        PixelRect::full(size)
    } else {
        let vst_active = WaveletDenoiseConfig::from_recipe_and_noise(
            recipe,
            meta.dng_noise,
            meta.stock_id.or(recipe.film_stock),
            WaveletScaleMode::Full5Scale,
        )
        .is_active();
        let rcd_halo = u32::try_from(RCD_TILE_HALO_RADIUS).unwrap_or(super::BAYER_CROP_HALO_PX);
        let deconv_halo = if recipe.capture_sharpening > 0.0 {
            CAPTURE_DECONV_TILE_HALO_PX
        } else {
            0
        };
        let ca_halo = if recipe.effective_raw_auto_ca_amount() > 0.0 {
            AUTO_CA_TILE_HALO_PX
        } else {
            0
        };
        let base_halo = if vst_active {
            VST_ATROUS_FULL_HALO_PX.saturating_add(rcd_halo)
        } else {
            super::BAYER_CROP_HALO_PX
        };
        let halo = base_halo
            .saturating_add(deconv_halo)
            .saturating_add(ca_halo);
        even_enclosing_rggb_crop_with_halo(region, size, halo)
    };
    let even_size = even_crop.size();
    let sub_region = PixelRect {
        x: region.x.saturating_sub(even_crop.x),
        y: region.y.saturating_sub(even_crop.y),
        width: region.width,
        height: region.height,
    };
    let cropped_cfa = slice_or_extract_cfa_f32_crop(&sl.cfa_f32, size, even_crop)?;
    let is_full_frame = even_crop == PixelRect::full(size);
    let (demosaic_cfa, demosaic_ca_poly, pre_ca_active) = apply_bayer_loupe_auto_ca_if_needed(
        &sl.cfa_f32,
        cropped_cfa,
        (size, even_crop, cfa),
        recipe.effective_raw_auto_ca_amount(),
    );
    let mut cam_rgb = demosaic_rggb_scene_linear_gpu_or_cpu(
        &demosaic_cfa,
        (even_size.width, even_size.height),
        cfa,
        recipe,
        meta.dng_noise,
        demosaic_ca_poly,
    )?;
    drop(demosaic_cfa);
    let (rec2020_plane, plane_size, grade_region, grade_orientation) = if is_full_frame {
        apply_stage3_and_matrix_to_rec2020(
            cam_rgb,
            sl,
            even_size,
            (sub_region, eff_orientation),
            (recipe.lens_correction.is_auto(), meta.profile),
        )
    } else {
        apply_cropped_opcode_list3(&sl.opcode_list_3, size, even_crop, &mut cam_rgb);
        convert_camera_rgb_to_rec2020_with_optional_profile(
            &mut cam_rgb,
            &sl.calibration,
            meta.profile,
        );
        (cam_rgb, even_size, sub_region, eff_orientation)
    };
    finish_scene_linear_roi_tile(
        rec2020_plane,
        (plane_size, grade_region, grade_orientation),
        ctx,
        (recipe, pre_ca_active, meta.stock_id),
        (meta.dng_noise, sl.calibration.baseline_exposure_gain),
    )
}

/// Returns `true` when X-Trans `1:1` loupe development must evaluate full-frame Stage-2/Stage-3
/// radial lens warps (`warp_rectilinear_2`, `warp_rectilinear_3`, `warp_fisheye_3`,
/// `vignette_radial_3`) or `ProfileGainTableMap` to stay bit-exact with full-frame develop.
fn xtrans_requires_full_frame_stage3(decoded: &DecodedDngXTransMosaic, auto_lens: bool) -> bool {
    let ops = &decoded.metadata.opcodes;
    let has_lens = !ops.warp_rectilinear_2.is_empty()
        || !ops.warp_rectilinear2_2.is_empty()
        || !ops.warp_rectilinear_3.is_empty()
        || !ops.warp_rectilinear2_3.is_empty()
        || !ops.warp_fisheye_3.is_empty()
        || !ops.vignette_radial_3.is_empty();
    (auto_lens && has_lens)
        || !ops.trim_bounds_3.is_empty()
        || decoded.metadata.profile_gain_table_map.is_some()
}

fn xtrans_roi_crop_rect(
    decoded: &DecodedDngXTransMosaic,
    region: PixelRect,
    full_size: PixelSize,
    dng_noise: DngNoiseModel,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> PixelRect {
    if xtrans_requires_full_frame_stage3(decoded, recipe.lens_correction.is_auto()) {
        return PixelRect::full(full_size);
    }
    let vst_active = WaveletDenoiseConfig::from_recipe_and_noise(
        recipe,
        Some(dng_noise),
        stock_id.or(recipe.film_stock),
        WaveletScaleMode::Full5Scale,
    )
    .is_active();
    let vst_halo = if vst_active {
        VST_ATROUS_FULL_HALO_PX
    } else {
        0
    };
    let deconv_halo = if recipe.capture_sharpening > 0.0 {
        CAPTURE_DECONV_TILE_HALO_PX
    } else {
        0
    };
    let halo = XTRANS_TILE_HALO_PX
        .saturating_add(vst_halo)
        .saturating_add(deconv_halo);
    enclosing_xtrans_6x6_crop_with_halo(region, full_size, halo)
}

fn xtrans_trimmed_size(decoded: &DecodedDngXTransMosaic) -> PixelSize {
    let (mut width, mut height) = (decoded.size.width as usize, decoded.size.height as usize);
    for trim in &decoded.metadata.opcodes.trim_bounds_3 {
        if let Some((top, left, bottom, right)) = trim.clamped_bounds(height, width) {
            width = right - left;
            height = bottom - top;
        }
    }
    PixelSize {
        width: u32::try_from(width).unwrap_or(decoded.size.width),
        height: u32::try_from(height).unwrap_or(decoded.size.height),
    }
}

fn apply_xtrans_stage3_trim_bounds(
    mut cam_rgb: Vec<[f32; RGB_CHANNELS]>,
    size: PixelSize,
    trims: &[dng_io::DngTrimBoundsOpcode],
) -> (Vec<[f32; RGB_CHANNELS]>, PixelSize) {
    let (mut trimmed_width, mut trimmed_height) = (size.width as usize, size.height as usize);
    for trim in trims {
        if let Some((trimmed, next_width, next_height, _, _)) =
            dng_io::apply_trim_bounds_rgb_f32(&cam_rgb, (trimmed_width, trimmed_height), trim)
        {
            cam_rgb = trimmed;
            trimmed_width = next_width;
            trimmed_height = next_height;
        }
    }
    let final_size = PixelSize {
        width: u32::try_from(trimmed_width).unwrap_or(size.width),
        height: u32::try_from(trimmed_height).unwrap_or(size.height),
    };
    (cam_rgb, final_size)
}

fn bayer_stage3_trim_rect(mosaic: &RawMosaic) -> Option<PixelRect> {
    let trim = mosaic
        .scene_linear
        .as_ref()?
        .calibration
        .stage3_lens
        .trim_bounds()?;
    let (top, left, bottom, right) =
        trim.clamped_bounds(mosaic.size.height as usize, mosaic.size.width as usize)?;
    let (Ok(x), Ok(y), Ok(width), Ok(height)) = (
        u32::try_from(left),
        u32::try_from(top),
        u32::try_from(right - left),
        u32::try_from(bottom - top),
    ) else {
        return None;
    };
    Some(PixelRect {
        x,
        y,
        width,
        height,
    })
}

fn develop_xtrans_roi_tile(
    decoded: &DecodedDngXTransMosaic,
    ctx: LoupeTileContext,
    dng_noise: DngNoiseModel,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<RgbBuffer, CaptureError> {
    let full_size = PixelSize {
        width: decoded.size.width,
        height: decoded.size.height,
    };
    let trimmed_size = xtrans_trimmed_size(decoded);
    let region = ctx
        .orientation
        .display_to_stored_rect(ctx.src_display_rect(), trimmed_size)?;
    let auto_lens = recipe.lens_correction.is_auto();
    let crop = xtrans_roi_crop_rect(decoded, region, full_size, dng_noise, recipe, stock_id);
    let crop_size = crop.size();
    let sub_region = PixelRect {
        x: region.x.saturating_sub(crop.x),
        y: region.y.saturating_sub(crop.y),
        width: region.width,
        height: region.height,
    };
    let cropped_cfa = slice_or_extract_cfa_f32_crop(&decoded.cfa_f32, full_size, crop)?;
    let shifted_cfa = decoded.cfa.shifted(crop.x as usize, crop.y as usize);
    let is_full_frame = crop == PixelRect::full(full_size);
    let ca_amount = recipe.effective_raw_auto_ca_amount();
    let ca_poly = (is_full_frame && ca_amount > 0.0)
        .then(|| {
            estimate_scaled_xtrans_auto_ca_polynomial(
                &cropped_cfa,
                crop_size.width,
                crop_size.height,
                shifted_cfa,
                ca_amount,
            )
        })
        .flatten();
    let pre_ca_active = ca_poly.is_some();
    let mut cam_rgb = demosaic_xtrans_scene_linear_gpu_or_cpu_with_ca_poly(
        &cropped_cfa,
        (crop_size.width, crop_size.height),
        shifted_cfa,
        recipe,
        Some(dng_noise),
        ca_poly,
    )?;
    drop(cropped_cfa);
    let (cam_rgb, plane_size) = if is_full_frame {
        dng_io::apply_opcode_list3_linear_rgb(
            &decoded.metadata.opcodes.opcode_list_3,
            crop_size.width as usize,
            crop_size.height as usize,
            &mut cam_rgb,
        );
        finish_xtrans_full_frame_stage3_and_profiles(
            decoded,
            (crop_size.width as usize, crop_size.height as usize),
            auto_lens,
            &mut cam_rgb,
        );
        apply_xtrans_stage3_trim_bounds(cam_rgb, crop_size, &decoded.metadata.opcodes.trim_bounds_3)
    } else {
        apply_cropped_opcode_list3(
            &decoded.metadata.opcodes.opcode_list_3,
            full_size,
            crop,
            &mut cam_rgb,
        );
        apply_dng_profile_tables_to_camera_rgb(
            &mut cam_rgb,
            &decoded.calibration,
            &decoded.metadata.calibration_input,
            &decoded.metadata.profile_tables,
        );
        (cam_rgb, crop_size)
    };
    finish_scene_linear_roi_tile(
        cam_rgb,
        (plane_size, sub_region, ctx.orientation),
        ctx,
        (recipe, pre_ca_active, stock_id),
        (Some(dng_noise), decoded.calibration.baseline_exposure_gain),
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinearRawLoupeCacheKey {
    lens_correction_auto: bool,
    iso: u32,
    denoise_luma_bits: u32,
    denoise_chroma_bits: u32,
    capture_sharpening_bits: u32,
    sharpening_bits: u32,
    film_stock: Option<FilmStockId>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BayerPrepLoupeKey {
    black_level_bits: u32,
    dpc_threshold_bits: u32,
    hlrecon_key: (u8, u32, u32, u32),
}

#[derive(Clone)]
pub(crate) enum DecodedLoupeDngPayload {
    LinearRaw {
        decoded: Arc<DecodedLinearRawDng>,
        key: LinearRawLoupeCacheKey,
    },
    XTrans {
        decoded: Arc<DecodedDngXTransMosaic>,
        orientation: TiffOrientation,
        noise: (DngNoiseModel, u32),
        black_level_bits: u32,
        hlrecon_key: (u8, u32, u32, u32),
    },
    Bayer {
        mosaic: Arc<RawMosaic>,
        aligned: Option<Arc<AlignedMosaic>>,
        orientation: TiffOrientation,
        noise: (DngNoiseModel, u32),
        prep_key: BayerPrepLoupeKey,
        profile: Option<Arc<LoupeDngProfileContext>>,
    },
    FallbackTiff {
        plane: Arc<Vec<[f32; RGB_CHANNELS]>>,
        size: PixelSize,
        orientation: TiffOrientation,
        noise: (DngNoiseModel, u32),
    },
}

impl DecodedLoupeDngPayload {
    const fn lr_key(r: &FilmRecipe) -> LinearRawLoupeCacheKey {
        LinearRawLoupeCacheKey {
            lens_correction_auto: r.lens_correction.is_auto(),
            iso: r.iso,
            denoise_luma_bits: canonical_f32_bits(r.denoise_luma),
            denoise_chroma_bits: canonical_f32_bits(r.denoise_chroma),
            capture_sharpening_bits: canonical_f32_bits(r.capture_sharpening),
            sharpening_bits: canonical_f32_bits(r.sharpening),
            film_stock: r.film_stock,
        }
    }

    const fn bayer_prep_key(r: &FilmRecipe) -> BayerPrepLoupeKey {
        BayerPrepLoupeKey {
            black_level_bits: canonical_f32_bits(r.black_level),
            dpc_threshold_bits: canonical_f32_bits(r.dpc_threshold),
            hlrecon_key: r.highlight_reconstruct.cache_key_tuple(),
        }
    }

    pub(crate) fn matches_recipe(&self, r: &FilmRecipe) -> bool {
        match self {
            Self::LinearRaw { key, .. } => *key == Self::lr_key(r),
            Self::XTrans {
                black_level_bits,
                hlrecon_key,
                ..
            } => {
                *black_level_bits == canonical_f32_bits(r.black_level)
                    && *hlrecon_key == r.highlight_reconstruct.cache_key_tuple()
            }
            Self::Bayer { prep_key, .. } => *prep_key == Self::bayer_prep_key(r),
            Self::FallbackTiff { .. } => true,
        }
    }

    pub(crate) fn geometry(&self) -> (PixelSize, TiffOrientation, bool) {
        match self {
            Self::LinearRaw { decoded, .. } => (decoded.size, decoded.embedded_orientation, false),
            Self::XTrans {
                decoded,
                orientation,
                ..
            } => (xtrans_trimmed_size(decoded), *orientation, false),
            Self::Bayer {
                mosaic,
                orientation,
                ..
            } => (
                bayer_stage3_trim_rect(mosaic).map_or(mosaic.size, PixelRect::size),
                *orientation,
                true,
            ),
            Self::FallbackTiff {
                size, orientation, ..
            } => (*size, *orientation, false),
        }
    }
}

pub(crate) fn decode_loupe_dng_payload(
    bytes: &[u8],
    recipe: &FilmRecipe,
) -> Result<DecodedLoupeDngPayload, CaptureError> {
    if let Some(lr_res) = try_decode_linear_raw_dng_with_recipe(bytes, recipe) {
        let mut decoded = lr_res?;
        apply_profile_tables_to_decoded_linear_raw(bytes, &mut decoded);
        return Ok(DecodedLoupeDngPayload::LinearRaw {
            decoded: Arc::new(decoded),
            key: DecodedLoupeDngPayload::lr_key(recipe),
        });
    }
    if let Some(xt_res) = try_decode_any_xtrans_mosaic(bytes, recipe) {
        let (mut decoded, nm) = xt_res?;
        // Run full-frame pre-demosaic highlight reconstruction once on loupe decode so wide
        // highlights straddling `1:1` tile edges match full-frame export cleanly without halos.
        let full_recon = super::xtrans_dispatch::reconstruct_xtrans_highlights_gpu_or_cpu(
            &decoded.cfa_f32,
            (decoded.size.width as usize, decoded.size.height as usize),
            decoded.cfa,
            decoded.calibration.wb_gains,
            recipe.resolved_hlrecon_config(),
        )?;
        if let std::borrow::Cow::Owned(recon) = full_recon {
            decoded.cfa_f32 = recon;
        }
        let orientation = TiffOrientation::from_tag_value(decoded.orientation.tag_value())
            .unwrap_or(TiffOrientation::TopLeft);
        return Ok(DecodedLoupeDngPayload::XTrans {
            decoded: Arc::new(decoded),
            orientation,
            noise: (nm, recipe.iso),
            black_level_bits: canonical_f32_bits(recipe.black_level),
            hlrecon_key: recipe.highlight_reconstruct.cache_key_tuple(),
        });
    }
    let orientation = extract_dng_tiff_orientation(bytes);
    match decode_and_normalize_mosaic_with_recipe(bytes, recipe) {
        Ok(mosaic) => {
            let resolved = resolve_bayer_mosaic_noise_model(bytes, &mosaic, recipe.iso);
            let mosaic = mosaic.with_dng_noise(Some(resolved));
            let aligned = match mosaic.align_to_rggb() {
                Ok(al) => Some(Arc::new(al)),
                Err(_) => None,
            };
            Ok(DecodedLoupeDngPayload::Bayer {
                mosaic: Arc::new(mosaic),
                aligned,
                orientation,
                noise: (resolved, recipe.iso),
                prep_key: DecodedLoupeDngPayload::bayer_prep_key(recipe),
                profile: LoupeDngProfileContext::extract_if_present(bytes),
            })
        }
        Err(raw_err) => {
            let (plane, size) = decode_tiff_rgb32f_plane(bytes, &raw_err)?;
            Ok(DecodedLoupeDngPayload::FallbackTiff {
                plane: Arc::new(plane),
                size,
                orientation,
                noise: (resolve_dng_noise_model(bytes, recipe.iso), recipe.iso),
            })
        }
    }
}

fn develop_trimmed_bayer_loupe_roi(
    mosaic: &RawMosaic,
    aligned: Option<&AlignedMosaic>,
    trim_rect: PixelRect,
    ctx: LoupeTileContext,
    meta: SceneLinearRoiGradeMeta<'_>,
    recipe: &FilmRecipe,
) -> Result<RgbBuffer, CaptureError> {
    let trimmed_crop = ctx
        .orientation
        .display_to_stored_rect(ctx.src_display_rect(), trim_rect.size())?;
    let sensor_crop = PixelRect {
        x: trim_rect.x.saturating_add(trimmed_crop.x),
        y: trim_rect.y.saturating_add(trimmed_crop.y),
        width: trimmed_crop.width,
        height: trimmed_crop.height,
    };
    if let Some(al) = aligned
        && let Some(ref sl) = al.scene_linear
    {
        let region = al
            .alignment
            .stored_to_display_rect(sensor_crop, mosaic.size)?;
        let eff_orientation = al.alignment.inverse().then(ctx.orientation);
        return develop_scene_linear_roi_tile(
            sl,
            (al.aligned_size, BayerCfa::Rggb, region, eff_orientation),
            true,
            ctx,
            meta,
            recipe,
        );
    }
    if let Some(ref sl) = mosaic.scene_linear {
        return develop_scene_linear_roi_tile(
            sl,
            (mosaic.size, mosaic.cfa, sensor_crop, ctx.orientation),
            false,
            ctx,
            meta,
            recipe,
        );
    }
    super::develop_mosaic_roi_with_tile_context(mosaic, aligned, ctx, meta, recipe)
}

pub(crate) fn develop_loupe_dng_payload_roi(
    payload: &DecodedLoupeDngPayload,
    bytes: &[u8],
    ctx: LoupeTileContext,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<RgbBuffer, CaptureError> {
    match payload {
        DecodedLoupeDngPayload::LinearRaw { decoded, .. } => {
            super::develop_linear_raw_roi_with_tile_context(decoded, ctx, recipe, stock_id)
        }
        DecodedLoupeDngPayload::XTrans { decoded, noise, .. } => {
            let active_noise = if noise.1 == recipe.iso {
                noise.0
            } else {
                resolve_cached_xtrans_noise(bytes, decoded, recipe.iso)
            };
            develop_xtrans_roi_tile(decoded, ctx, active_noise, recipe, stock_id)
        }
        DecodedLoupeDngPayload::Bayer {
            mosaic,
            aligned,
            noise,
            profile,
            ..
        } => {
            let dng_noise = Some(resolve_active_loupe_bayer_noise(
                bytes, mosaic, *noise, recipe.iso,
            ));
            let meta = SceneLinearRoiGradeMeta {
                dng_noise,
                stock_id,
                profile: profile.as_deref(),
            };
            if let Some(trim_rect) = bayer_stage3_trim_rect(mosaic) {
                develop_trimmed_bayer_loupe_roi(
                    mosaic,
                    aligned.as_deref(),
                    trim_rect,
                    ctx,
                    meta,
                    recipe,
                )
            } else {
                super::develop_mosaic_roi_with_tile_context(
                    mosaic,
                    aligned.as_deref(),
                    ctx,
                    meta,
                    recipe,
                )
            }
        }
        DecodedLoupeDngPayload::FallbackTiff {
            plane, size, noise, ..
        } => {
            let tiff_noise = if noise.1 == recipe.iso {
                noise.0
            } else {
                resolve_dng_noise_model(bytes, recipe.iso)
            };
            super::develop_tiff_plane_roi_with_tile_context(
                plane,
                *size,
                ctx,
                Some(tiff_noise),
                recipe,
                stock_id,
            )
        }
    }
}
