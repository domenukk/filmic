//! Dynamic `spatial_scale`-aware halo sizing and forward-warp bounding-box ROI backprojection
//! for seamless multi-tile GPU & CPU processing (`48–200 MP` frames under lens distortion,
//! anamorphic desqueeze, lateral chromatic aberration, Cauchy dispersion, and flares).

use super::{
    AnamorphicDesqueeze, CAUCHY_BAND_OFFSETS, DISPERSION_SCALE, GHOST_SCALES, STARBURST_SCALE,
    STREAK_OFFSETS, apply_anamorphic_desqueeze_uv, apply_homography_uv, is_identity_homography,
};
use crate::{
    constants::{
        BLUR_HALO_RADIUS, CAPTURE_DECONV_CLIP_FEATHER_RADIUS_PX, CAPTURE_DECONV_PSF_RADIUS,
        CAPTURE_DECONV_RL_ITERATIONS, DEMOSAIC_HALO_RADIUS, DENOISE_HALO_RADIUS, GRADE_HALO_RADIUS,
        RCD_TILE_HALO_RADIUS, TOTAL_PIPELINE_HALO_RADIUS, VST_ATROUS_FULL_HALO_PX,
    },
    gpu_compute_kernels::FilmSimUniforms,
    presets::StockSensitometry,
    recipe::FilmRecipe,
    tiling::TileRect,
};

const MIN_SPATIAL_SCALE: f32 = 0.5;
const MAX_SPATIAL_SCALE: f32 = 16.0;
const LEGACY_3000_REF_EDGE: f32 = 3_000.0;
const BLUR_MAX_TAP_STEP: f32 = 3.8;
const HALATION_RING_STEP: f32 = 3.2;
const HALATION_LOCAL_RADIUS: f32 = 2.0;
const CLARITY_STEP_RADIUS: f32 = 1.0;
const CAS_STEP_RADIUS: f32 = 1.0;
const LTM_STEP_RADIUS: f32 = 2.0;
const NLM_SHARED_APRON_PX: u32 = 3;
const FILTER_BILINEAR_GUARD_PX: u32 = 2;
const LANCZOS3_WARP_GUARD_PX: f32 = 3.0;
const CA_RADIAL_SHIFT_SCALE: f32 = 0.01;
const UV_CENTER: f32 = 0.5;
const BACKPROJECT_GRID_STEPS: u32 = 16;
const DISTORTION_ACTIVE_EPS: f32 = 1.0e-6;
const DESQUEEZE_ACTIVE_EPS: f32 = 1.000_1;

/// Full-frame pixel rectangle `[src_x..src_x + src_w, src_y..src_y + src_h]` extracted from the
/// source plane/mosaic so every warped UV lookup inside an output [`TileRect`] lands in-bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackprojectedSourceRoi {
    /// Even-aligned full-frame X origin (`src_x % 2 == 0` when `full_width >= 2`).
    pub src_x: u32,
    /// Even-aligned full-frame Y origin (`src_y % 2 == 0` when `full_height >= 2`).
    pub src_y: u32,
    /// Source window width in pixels (`1..=full_width`).
    pub src_w: u32,
    /// Source window height in pixels (`1..=full_height`).
    pub src_h: u32,
}

impl BackprojectedSourceRoi {
    /// Converts this source window into a [`TileRect`] for reusing tile extraction helpers.
    #[must_use]
    pub const fn as_extraction_tile_rect(self) -> TileRect {
        TileRect {
            interior_x: self.src_x,
            interior_y: self.src_y,
            interior_w: self.src_w,
            interior_h: self.src_h,
            padded_x: self.src_x,
            padded_y: self.src_y,
            padded_w: self.src_w,
            padded_h: self.src_h,
        }
    }

    /// Total pixel count (`src_w * src_h`) in this extracted source window.
    #[must_use]
    pub const fn pixel_count(self) -> usize {
        (self.src_w as usize).saturating_mul(self.src_h as usize)
    }
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "non-negative bounded filter radii (< 1024 px) fit in u32"
)]
fn ceil_nonneg_to_u32(val: f32) -> u32 {
    if !val.is_finite() || val <= 0.0 {
        0
    } else {
        val.ceil().min(4_096.0) as u32
    }
}

#[inline]
fn resolved_spatial_scale(width: u32, height: u32) -> f32 {
    let shader_scale = FilmSimUniforms::compute_spatial_scale(width, height)
        .clamp(MIN_SPATIAL_SCALE, MAX_SPATIAL_SCALE);
    let max_dim = width.max(height).max(1);
    let min_3k_scale = f32::from(u16::try_from(max_dim).unwrap_or(u16::MAX)) / LEGACY_3000_REF_EDGE;
    shader_scale.max(min_3k_scale)
}

/// Computes the dynamic even-aligned output-tile spatial halo radius (in pixels) required for
/// `width × height` and `recipe`, scaling with `spatial_scale` and active multi-scale filters
/// (including 5-scale À-Trous `62 px` when RAW VST runs per-tile, halation + separable blur,
/// clarity, CAS/acutance, NLM, and local tonemapping).
#[must_use]
pub fn required_spatial_halo_px(width: u32, height: u32, recipe: &FilmRecipe) -> u32 {
    let s = resolved_spatial_scale(width, height);
    let sens = StockSensitometry::resolve(recipe, None);
    let mut post_optics_halo = GRADE_HALO_RADIUS;

    if recipe.denoise_luma > 0.0
        || recipe.denoise_chroma > 0.0
        || recipe.defringe_amount > crate::color_science::LENS_OPTICS_EPSILON
        || recipe.moire_suppression > crate::color_science::LENS_OPTICS_EPSILON
    {
        post_optics_halo = post_optics_halo.max(NLM_SHARED_APRON_PX + FILTER_BILINEAR_GUARD_PX);
    }
    if recipe.clarity.abs() > 0.0 {
        post_optics_halo = post_optics_halo
            .max(ceil_nonneg_to_u32(CLARITY_STEP_RADIUS * s) + FILTER_BILINEAR_GUARD_PX);
    }
    if recipe.sharpening > 0.0 || sens.eberhard_acutance > 0.0 {
        post_optics_halo = post_optics_halo
            .max(ceil_nonneg_to_u32(CAS_STEP_RADIUS * s) + FILTER_BILINEAR_GUARD_PX);
    }
    if recipe.local_tonemap_strength > 0.0 {
        post_optics_halo = post_optics_halo
            .max(ceil_nonneg_to_u32(LTM_STEP_RADIUS * s) + FILTER_BILINEAR_GUARD_PX);
    }
    if recipe.halation_amount > 0.0 {
        let hal_reach = (BLUR_MAX_TAP_STEP + HALATION_RING_STEP).max(HALATION_LOCAL_RADIUS) * s;
        post_optics_halo =
            post_optics_halo.max(ceil_nonneg_to_u32(hal_reach) + FILTER_BILINEAR_GUARD_PX + 1);
    } else if recipe.flare_anamorphic_streak > 0.0
        || recipe.diffusion_amount > crate::color_science::LENS_OPTICS_EPSILON
        || recipe.has_active_legacy_dehaze()
    {
        post_optics_halo = post_optics_halo
            .max(ceil_nonneg_to_u32(BLUR_MAX_TAP_STEP * s) + FILTER_BILINEAR_GUARD_PX);
    }

    let mut raw_pre_halo = 0_u32;
    if recipe.is_raw.is_raw() {
        let rcd_u32 = u32::try_from(RCD_TILE_HALO_RADIUS).unwrap_or(6);
        raw_pre_halo = DEMOSAIC_HALO_RADIUS.max(rcd_u32);
        if recipe.sharpening > 0.0 || recipe.capture_sharpening > 0.0 {
            let rl_iters = u32::try_from(CAPTURE_DECONV_RL_ITERATIONS).unwrap_or(4);
            let rl_psf = u32::try_from(CAPTURE_DECONV_PSF_RADIUS).unwrap_or(3);
            let rl_halo =
                rl_iters * rl_psf + ceil_nonneg_to_u32(CAPTURE_DECONV_CLIP_FEATHER_RADIUS_PX);
            raw_pre_halo = raw_pre_halo.saturating_add(rl_halo);
        }
        if recipe.denoise_luma > 0.0 || recipe.denoise_chroma > 0.0 {
            raw_pre_halo =
                raw_pre_halo.saturating_add(VST_ATROUS_FULL_HALO_PX.max(DENOISE_HALO_RADIUS));
        }
    }

    let combined = raw_pre_halo
        .saturating_add(post_optics_halo)
        .max(TOTAL_PIPELINE_HALO_RADIUS + BLUR_HALO_RADIUS.min(1));
    (combined.saturating_add(1)) & !1
}

/// Computes the source-space halo (in pixels) needed around backprojected UV coordinates so
/// separable `blur_buffer` (`±3.8 * s`), bilinear interpolation (`+2 px`), and any pre-grade
/// Bayer stages stay completely free of internal border clamping.
#[must_use]
pub fn required_source_blur_halo_px(
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    bayer_input: bool,
) -> u32 {
    let s = resolved_spatial_scale(width, height);
    let mut halo = FILTER_BILINEAR_GUARD_PX;
    if recipe.halation_amount > 0.0
        || recipe.flare_anamorphic_streak > 0.0
        || recipe.diffusion_amount > crate::color_science::LENS_OPTICS_EPSILON
        || recipe.has_active_legacy_dehaze()
    {
        halo = halo.saturating_add(ceil_nonneg_to_u32(BLUR_MAX_TAP_STEP * s) + 2);
    }
    if recipe.has_active_guided_dehaze() {
        halo = halo.max(crate::color_science::GUIDED_DEHAZE_TILE_HALO_PX);
    }
    if bayer_input {
        halo = halo.saturating_add(DEMOSAIC_HALO_RADIUS + DENOISE_HALO_RADIUS + 2);
    }
    (halo.saturating_add(1)) & !1
}

fn expand_uv_bounds(bounds: &mut ([f32; 2], [f32; 2]), uv: [f32; 2]) {
    if uv[0].is_finite() && uv[1].is_finite() {
        bounds.0[0] = bounds.0[0].min(uv[0]);
        bounds.0[1] = bounds.0[1].max(uv[0]);
        bounds.1[0] = bounds.1[0].min(uv[1]);
        bounds.1[1] = bounds.1[1].max(uv[1]);
    }
}

fn accumulate_point_warped_uvs(
    uv: [f32; 2],
    aspect: f32,
    desqueeze: AnamorphicDesqueeze,
    recipe: &FilmRecipe,
    keystone_inv: Option<&[[f32; 3]; 3]>,
    bounds: &mut ([f32; 2], [f32; 2]),
) {
    let hom_uv = keystone_inv.map_or(uv, |h| apply_homography_uv(uv, h));
    let desq = apply_anamorphic_desqueeze_uv(hom_uv, desqueeze);
    let dist_uv = crate::optics::apply_brown_conrady_uv_auto_crop(
        desq,
        aspect,
        recipe.lens_distortion_amount,
        recipe.lens_distortion_k2,
        recipe.lens_correction.is_auto(),
    );
    expand_uv_bounds(bounds, dist_uv);

    let dx = dist_uv[0] - UV_CENTER;
    let dy = dist_uv[1] - UV_CENTER;
    let r_sq = dx * dx + dy * dy;
    if recipe.chromatic_aberration_amount.abs() > DISTORTION_ACTIVE_EPS {
        let shift = recipe.chromatic_aberration_amount * r_sq.sqrt() * CA_RADIAL_SHIFT_SCALE;
        expand_uv_bounds(bounds, [dist_uv[0] + dx * shift, dist_uv[1] + dy * shift]);
        expand_uv_bounds(bounds, [dist_uv[0] - dx * shift, dist_uv[1] - dy * shift]);
    }
    if recipe.spectral_dispersion_amount > DISTORTION_ACTIVE_EPS {
        let base = recipe.spectral_dispersion_amount * DISPERSION_SCALE * r_sq;
        let min_band = CAUCHY_BAND_OFFSETS[0];
        let max_band = CAUCHY_BAND_OFFSETS[CAUCHY_BAND_OFFSETS.len() - 1];
        for mult in [min_band, max_band] {
            expand_uv_bounds(
                bounds,
                [dist_uv[0] + dx * base * mult, dist_uv[1] + dy * base * mult],
            );
        }
    }
    if recipe.flare_anamorphic_streak > 0.0 {
        let max_streak = STREAK_OFFSETS[STREAK_OFFSETS.len() - 1];
        expand_uv_bounds(bounds, [uv[0] - max_streak, uv[1]]);
        expand_uv_bounds(bounds, [uv[0] + max_streak, uv[1]]);
    }
    if recipe.flare_ghost_intensity > 0.0 {
        let off_x = uv[0] - UV_CENTER;
        let off_y = uv[1] - UV_CENTER;
        for &g_scale in &GHOST_SCALES {
            expand_uv_bounds(
                bounds,
                [UV_CENTER - off_x * g_scale, UV_CENTER - off_y * g_scale],
            );
        }
    }
    if recipe.aperture_blades.starburst_ray_count() > 0 {
        expand_uv_bounds(bounds, [uv[0] - STARBURST_SCALE, uv[1] - STARBURST_SCALE]);
        expand_uv_bounds(bounds, [uv[0] + STARBURST_SCALE, uv[1] + STARBURST_SCALE]);
    }
}

fn has_non_identity_uv_mapping(recipe: &FilmRecipe, keystone_inv: Option<&[[f32; 3]; 3]>) -> bool {
    let desqueeze = recipe.desqueeze_ratio;
    keystone_inv.is_some_and(|h| !is_identity_homography(h))
        || desqueeze.factor() > DESQUEEZE_ACTIVE_EPS
        || recipe.lens_distortion_amount.abs() > DISTORTION_ACTIVE_EPS
        || recipe.lens_distortion_k2.abs() > DISTORTION_ACTIVE_EPS
        || recipe.chromatic_aberration_amount.abs() > DISTORTION_ACTIVE_EPS
        || recipe.spectral_dispersion_amount > DISTORTION_ACTIVE_EPS
        || recipe.flare_anamorphic_streak > 0.0
        || recipe.flare_ghost_intensity > 0.0
        || recipe.aperture_blades.starburst_ray_count() > 0
}

/// Maps `out_tile_rect`'s padded perimeter and interior `(17 × 17)` grid through the exact
/// forward shader UV chain (`anamorphic_desqueeze` -> `apply_brown_conrady_distortion` ->
/// lateral CA + 5-band Cauchy dispersion + flare reaches), returning the clamped, even-origin
/// [`BackprojectedSourceRoi`] expanded by `spatial_halo` in full-frame source pixel coordinates.
#[must_use]
pub fn backproject_tile_source_roi(
    out_tile_rect: &TileRect,
    full_dims: (u32, u32),
    recipe: &FilmRecipe,
    spatial_halo: u32,
) -> BackprojectedSourceRoi {
    backproject_tile_source_roi_with_keystone(out_tile_rect, full_dims, recipe, spatial_halo, None)
}

/// Maps `out_tile_rect` through optional inverse horizon/keystone homography `keystone_inv`
/// (`H^{-1}`) followed by the full optical warp chain (`6×6` `Lanczos3` guard radius included),
/// guaranteeing zero seam tearing across multi-tile renders under horizon/keystone warps.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded image dimensions and clamped [0..width/height] source bounds fit in f32 and u32"
)]
pub fn backproject_tile_source_roi_with_keystone(
    out_tile_rect: &TileRect,
    full_dims: (u32, u32),
    recipe: &FilmRecipe,
    spatial_halo: u32,
    keystone_inv: Option<&[[f32; 3]; 3]>,
) -> BackprojectedSourceRoi {
    let (full_w, full_h) = full_dims;
    if full_w == 0 || full_h == 0 || out_tile_rect.padded_w == 0 || out_tile_rect.padded_h == 0 {
        return BackprojectedSourceRoi {
            src_x: 0,
            src_y: 0,
            src_w: full_w,
            src_h: full_h,
        };
    }

    let fw = full_w as f32;
    let fh = full_h as f32;
    let aspect = fw / fh.max(1.0);
    let recipe_hk_matrix =
        (keystone_inv.is_none() && !recipe.horizon_keystone_config().is_identity()).then(|| {
            super::build_inverse_keystone_homography(recipe.horizon_keystone_config(), aspect, true)
        });
    let active_keystone = keystone_inv
        .or(recipe_hk_matrix.as_ref())
        .filter(|h| !is_identity_homography(h));
    if !has_non_identity_uv_mapping(recipe, active_keystone) {
        let even_halo = (spatial_halo.saturating_add(1)) & !1;
        let sx0 = out_tile_rect.padded_x.saturating_sub(even_halo) & !1;
        let sy0 = out_tile_rect.padded_y.saturating_sub(even_halo) & !1;
        let sx1 = out_tile_rect
            .padded_x
            .saturating_add(out_tile_rect.padded_w)
            .saturating_add(even_halo)
            .min(full_w);
        let sy1 = out_tile_rect
            .padded_y
            .saturating_add(out_tile_rect.padded_h)
            .saturating_add(even_halo)
            .min(full_h);
        return BackprojectedSourceRoi {
            src_x: sx0,
            src_y: sy0,
            src_w: sx1.saturating_sub(sx0).max(1),
            src_h: sy1.saturating_sub(sy0).max(1),
        };
    }

    let desqueeze = recipe.desqueeze_ratio;
    let x_start = out_tile_rect.padded_x as f32;
    let y_start = out_tile_rect.padded_y as f32;
    let x_span = (out_tile_rect.padded_w.saturating_sub(1)) as f32;
    let y_span = (out_tile_rect.padded_h.saturating_sub(1)) as f32;
    let inv_steps = 1.0 / (BACKPROJECT_GRID_STEPS as f32);

    let mut bounds = (
        [f32::INFINITY, f32::NEG_INFINITY],
        [f32::INFINITY, f32::NEG_INFINITY],
    );
    for gy in 0..=BACKPROJECT_GRID_STEPS {
        let py = y_start + y_span * (gy as f32) * inv_steps;
        let v = (py + UV_CENTER) / fh;
        for gx in 0..=BACKPROJECT_GRID_STEPS {
            let px = x_start + x_span * (gx as f32) * inv_steps;
            let u = (px + UV_CENTER) / fw;
            accumulate_point_warped_uvs(
                [u, v],
                aspect,
                desqueeze,
                recipe,
                active_keystone,
                &mut bounds,
            );
        }
    }

    let halo_f = (spatial_halo as f32) + LANCZOS3_WARP_GUARD_PX;
    let left_f = (bounds.0[0] * fw - UV_CENTER - halo_f)
        .floor()
        .clamp(0.0, (full_w - 1) as f32);
    let right_f = (bounds.0[1] * fw - UV_CENTER + halo_f + 1.0)
        .ceil()
        .clamp(1.0, fw);
    let top_f = (bounds.1[0] * fh - UV_CENTER - halo_f)
        .floor()
        .clamp(0.0, (full_h - 1) as f32);
    let bottom_f = (bounds.1[1] * fh - UV_CENTER + halo_f + 1.0)
        .ceil()
        .clamp(1.0, fh);

    let src_x = ((left_f as u32) & !1).min(full_w.saturating_sub(1));
    let src_y = ((top_f as u32) & !1).min(full_h.saturating_sub(1));
    let end_x = (right_f as u32).clamp(src_x + 1, full_w);
    let end_y = (bottom_f as u32).clamp(src_y + 1, full_h);
    let aligned_end_x = if end_x < full_w {
        (end_x + 1) & !1
    } else {
        full_w
    };
    let aligned_end_y = if end_y < full_h {
        (end_y + 1) & !1
    } else {
        full_h
    };

    BackprojectedSourceRoi {
        src_x,
        src_y,
        src_w: aligned_end_x.saturating_sub(src_x).max(1),
        src_h: aligned_end_y.saturating_sub(src_y).max(1),
    }
}
