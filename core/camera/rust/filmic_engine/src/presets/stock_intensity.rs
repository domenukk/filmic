//! Floating-point `stock_intensity` (`0.0..=1.0`) blending for built-in film stocks and 3D LUTs.
//!
//! At `1.0` (`100%`), this module is a zero-cost passthrough. Between `0.0` and `1.0`, it blends
//! stock character fields in `f32` toward [`FilmStockId::Standard`] while preserving per-shot
//! exposure, manual white balance, crop/horizon geometry, targeted color slices, 3-way color
//! balance wheels, and non-destructive spot-heal strokes, and blends the active 3D `.cube` LUT
//! toward the identity lattice in `f32` with bounded LRU-style caching for smooth slider scrubbing.

use std::{
    collections::HashMap,
    sync::{Arc, OnceLock, PoisonError, RwLock},
};

use wide::f32x4;

use super::{ActiveCustomLut, FilmStockId, LUT_TEXEL_COMPONENTS, preset_for_stock};
use crate::{
    constants::COLOR_MATRIX_LEN,
    recipe::{
        FilmRecipe, IDENTITY_COLOR_MATRIX, MAX_STOCK_INTENSITY, MIN_STOCK_INTENSITY,
        STOCK_INTENSITY_IDENTITY_EPSILON, STOCK_INTENSITY_ZERO_EPSILON,
    },
};

const FULL_CIRCLE_DEG: f32 = 360.0;
const HALF_CIRCLE_DEG: f32 = 180.0;
const QUANTIZE_STEPS_PER_UNIT: f32 = 200.0;
const MAX_BLENDED_LUT_CACHE_ENTRIES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct BlendedLutCacheKey {
    lut_hash: [u8; blake3::OUT_LEN],
    dimension: u32,
    quantized_strength: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ArcLutCacheKey {
    data_ptr: usize,
    dimension: u32,
    quantized_strength: u16,
}

/// Retains a strong reference to `source` alongside `blended` so `data_ptr` is never recycled
/// while the entry resides in [`ARC_BLENDED_LUT_CACHE`] (zero ABA hazard, zero per-frame hashing).
#[derive(Clone)]
struct ArcLutCacheValue {
    _source: Arc<Vec<f32>>,
    blended: Arc<Vec<f32>>,
}

static BLENDED_LUT_CACHE: OnceLock<RwLock<HashMap<BlendedLutCacheKey, Arc<Vec<f32>>>>> =
    OnceLock::new();
static ARC_BLENDED_LUT_CACHE: OnceLock<RwLock<HashMap<ArcLutCacheKey, ArcLutCacheValue>>> =
    OnceLock::new();
static STANDARD_BASELINE_RECIPE: OnceLock<FilmRecipe> = OnceLock::new();

fn standard_baseline_recipe() -> &'static FilmRecipe {
    STANDARD_BASELINE_RECIPE.get_or_init(|| preset_for_stock(FilmStockId::Standard).recipe)
}

#[inline]
fn lerp_f32(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

#[inline]
fn lerp_hue_deg(a: f32, b: f32, t: f32) -> f32 {
    let delta = (b - a + HALF_CIRCLE_DEG).rem_euclid(FULL_CIRCLE_DEG) - HALF_CIRCLE_DEG;
    (a + delta * t).rem_euclid(FULL_CIRCLE_DEG)
}

#[inline]
fn clamp_intensity(raw: f32) -> f32 {
    if raw.is_finite() {
        raw.clamp(MIN_STOCK_INTENSITY, MAX_STOCK_INTENSITY)
    } else {
        MAX_STOCK_INTENSITY
    }
}

/// Returns `true` when `recipe.stock_intensity` requires sub-`100%` blending.
#[must_use]
pub fn is_sub_full_stock_intensity(recipe: &FilmRecipe) -> bool {
    clamp_intensity(recipe.stock_intensity) < MAX_STOCK_INTENSITY - STOCK_INTENSITY_IDENTITY_EPSILON
}

/// Blends `recipe`'s film-stock character parameters toward [`FilmStockId::Standard`] according to
/// `recipe.stock_intensity` (`0.0..=1.0`), leaving per-shot RAW exposure, manual white balance,
/// geometry, targeted color slices, 3-way color balance wheels, and spot heals intact.
pub fn blend_recipe_stock_character_in_place(recipe: &mut FilmRecipe) {
    let t = clamp_intensity(recipe.stock_intensity);
    if t >= MAX_STOCK_INTENSITY - STOCK_INTENSITY_IDENTITY_EPSILON {
        return;
    }
    let baseline = standard_baseline_recipe();

    blend_tone_and_color_fields(recipe, baseline, t);
    blend_hsl_and_split_fields(recipe, baseline, t);
    blend_optics_and_chemistry_fields(recipe, baseline, t);

    let base_mat = baseline.color_matrix_array();
    let cur_mat = recipe.color_matrix_array();
    let mut blended_mat = IDENTITY_COLOR_MATRIX;
    for idx in 0..COLOR_MATRIX_LEN {
        blended_mat[idx] = lerp_f32(base_mat[idx], cur_mat[idx], t);
    }
    recipe.color_matrix = blended_mat.to_vec();

    if t <= STOCK_INTENSITY_ZERO_EPSILON {
        recipe.mono_contrast_filter = baseline.mono_contrast_filter;
        recipe.darkroom_toner = baseline.darkroom_toner;
        recipe.cross_process_mode = baseline.cross_process_mode;
        recipe.solarization_mode = baseline.solarization_mode;
        recipe.bleach_bypass_mode = baseline.bleach_bypass_mode;
        recipe.infrared_mode = baseline.infrared_mode;
    }
}

fn blend_tone_and_color_fields(recipe: &mut FilmRecipe, base: &FilmRecipe, t: f32) {
    recipe.saturation = lerp_f32(base.saturation, recipe.saturation, t);
    recipe.contrast = lerp_f32(base.contrast, recipe.contrast, t);
    recipe.clarity = lerp_f32(base.clarity, recipe.clarity, t);
    recipe.sharpening = lerp_f32(base.sharpening, recipe.sharpening, t);
    recipe.curves_midpoint = lerp_f32(base.curves_midpoint, recipe.curves_midpoint, t);
    recipe.curves_toe_r = lerp_f32(base.curves_toe_r, recipe.curves_toe_r, t);
    recipe.curves_toe_g = lerp_f32(base.curves_toe_g, recipe.curves_toe_g, t);
    recipe.curves_toe_b = lerp_f32(base.curves_toe_b, recipe.curves_toe_b, t);
    recipe.curves_shoulder_r = lerp_f32(base.curves_shoulder_r, recipe.curves_shoulder_r, t);
    recipe.curves_shoulder_g = lerp_f32(base.curves_shoulder_g, recipe.curves_shoulder_g, t);
    recipe.curves_shoulder_b = lerp_f32(base.curves_shoulder_b, recipe.curves_shoulder_b, t);
    recipe.hd_gamma = lerp_f32(base.hd_gamma, recipe.hd_gamma, t);
    recipe.hd_toe = lerp_f32(base.hd_toe, recipe.hd_toe, t);
    recipe.hd_shoulder = lerp_f32(base.hd_shoulder, recipe.hd_shoulder, t);
    recipe.awb_shift_kelvin = lerp_f32(base.awb_shift_kelvin, recipe.awb_shift_kelvin, t);
    recipe.awb_shift_tint = lerp_f32(base.awb_shift_tint, recipe.awb_shift_tint, t);
}

fn blend_hsl_and_split_fields(recipe: &mut FilmRecipe, base: &FilmRecipe, t: f32) {
    recipe.hsl_sat_reds = lerp_f32(base.hsl_sat_reds, recipe.hsl_sat_reds, t);
    recipe.hsl_sat_oranges = lerp_f32(base.hsl_sat_oranges, recipe.hsl_sat_oranges, t);
    recipe.hsl_sat_yellows = lerp_f32(base.hsl_sat_yellows, recipe.hsl_sat_yellows, t);
    recipe.hsl_sat_greens = lerp_f32(base.hsl_sat_greens, recipe.hsl_sat_greens, t);
    recipe.hsl_sat_cyans = lerp_f32(base.hsl_sat_cyans, recipe.hsl_sat_cyans, t);
    recipe.hsl_sat_blues = lerp_f32(base.hsl_sat_blues, recipe.hsl_sat_blues, t);
    recipe.hsl_sat_purples = lerp_f32(base.hsl_sat_purples, recipe.hsl_sat_purples, t);
    recipe.hsl_sat_magentas = lerp_f32(base.hsl_sat_magentas, recipe.hsl_sat_magentas, t);
    recipe.hsl_lum_reds = lerp_f32(base.hsl_lum_reds, recipe.hsl_lum_reds, t);
    recipe.hsl_lum_oranges = lerp_f32(base.hsl_lum_oranges, recipe.hsl_lum_oranges, t);
    recipe.hsl_lum_yellows = lerp_f32(base.hsl_lum_yellows, recipe.hsl_lum_yellows, t);
    recipe.hsl_lum_greens = lerp_f32(base.hsl_lum_greens, recipe.hsl_lum_greens, t);
    recipe.hsl_lum_cyans = lerp_f32(base.hsl_lum_cyans, recipe.hsl_lum_cyans, t);
    recipe.hsl_lum_blues = lerp_f32(base.hsl_lum_blues, recipe.hsl_lum_blues, t);
    recipe.hsl_lum_purples = lerp_f32(base.hsl_lum_purples, recipe.hsl_lum_purples, t);
    recipe.hsl_lum_magentas = lerp_f32(base.hsl_lum_magentas, recipe.hsl_lum_magentas, t);
    recipe.hsl_hue_red = lerp_f32(base.hsl_hue_red, recipe.hsl_hue_red, t);
    recipe.hsl_hue_orange = lerp_f32(base.hsl_hue_orange, recipe.hsl_hue_orange, t);
    recipe.hsl_hue_yellow = lerp_f32(base.hsl_hue_yellow, recipe.hsl_hue_yellow, t);
    recipe.hsl_hue_green = lerp_f32(base.hsl_hue_green, recipe.hsl_hue_green, t);
    recipe.hsl_hue_aqua = lerp_f32(base.hsl_hue_aqua, recipe.hsl_hue_aqua, t);
    recipe.hsl_hue_blue = lerp_f32(base.hsl_hue_blue, recipe.hsl_hue_blue, t);
    recipe.hsl_hue_purple = lerp_f32(base.hsl_hue_purple, recipe.hsl_hue_purple, t);
    recipe.hsl_hue_magenta = lerp_f32(base.hsl_hue_magenta, recipe.hsl_hue_magenta, t);

    if base.split_shadow_saturation > 0.0 && recipe.split_shadow_saturation > 0.0 {
        recipe.split_shadow_hue = lerp_hue_deg(base.split_shadow_hue, recipe.split_shadow_hue, t);
    }
    if base.split_highlight_saturation > 0.0 && recipe.split_highlight_saturation > 0.0 {
        recipe.split_highlight_hue =
            lerp_hue_deg(base.split_highlight_hue, recipe.split_highlight_hue, t);
    }
    recipe.split_shadow_saturation = lerp_f32(
        base.split_shadow_saturation,
        recipe.split_shadow_saturation,
        t,
    );
    recipe.split_highlight_saturation = lerp_f32(
        base.split_highlight_saturation,
        recipe.split_highlight_saturation,
        t,
    );
    recipe.split_balance = lerp_f32(base.split_balance, recipe.split_balance, t);
}

fn blend_optics_and_chemistry_fields(recipe: &mut FilmRecipe, base: &FilmRecipe, t: f32) {
    recipe.vignette_amount = lerp_f32(base.vignette_amount, recipe.vignette_amount, t);
    recipe.vignette_midpoint = lerp_f32(base.vignette_midpoint, recipe.vignette_midpoint, t);
    recipe.vignette_feather = lerp_f32(base.vignette_feather, recipe.vignette_feather, t);
    recipe.halation_amount = lerp_f32(base.halation_amount, recipe.halation_amount, t);
    recipe.grain_amount = lerp_f32(base.grain_amount, recipe.grain_amount, t);
    recipe.grain_roughness = lerp_f32(base.grain_roughness, recipe.grain_roughness, t);
    recipe.grain_color_correlation = lerp_f32(
        base.grain_color_correlation,
        recipe.grain_color_correlation,
        t,
    );
    recipe.light_leak_intensity =
        lerp_f32(base.light_leak_intensity, recipe.light_leak_intensity, t);
    recipe.diffusion_amount = lerp_f32(base.diffusion_amount, recipe.diffusion_amount, t);
    recipe.dehaze_amount = lerp_f32(base.dehaze_amount, recipe.dehaze_amount, t);
    recipe.toner_intensity = lerp_f32(base.toner_intensity, recipe.toner_intensity, t);
    recipe.solarization_intensity = lerp_f32(
        base.solarization_intensity,
        recipe.solarization_intensity,
        t,
    );
    recipe.bleach_bypass_intensity = lerp_f32(
        base.bleach_bypass_intensity,
        recipe.bleach_bypass_intensity,
        t,
    );
    recipe.infrared_intensity = lerp_f32(base.infrared_intensity, recipe.infrared_intensity, t);
    recipe.dir_coupler_strength =
        lerp_f32(base.dir_coupler_strength, recipe.dir_coupler_strength, t);
}

/// Blends an RGBA32F 3D LUT buffer (`dim^3 * 4` floats) toward the identity lattice in `f32`
/// using `wide::f32x4` SIMD with bounded caching by `(blake3(src), dim, quantized_strength)`.
///
/// Returns `None` when `raw_intensity <= 0.0005` (exact identity passthrough) or if `src` does
/// not match `dimension^3 * 4`.
#[must_use]
pub fn blend_rgba_lut_toward_identity_cached(
    src: &[f32],
    dimension: u32,
    raw_intensity: f32,
) -> Option<Arc<Vec<f32>>> {
    let t = clamp_intensity(raw_intensity);
    if t <= STOCK_INTENSITY_ZERO_EPSILON {
        return None;
    }
    let dim = dimension as usize;
    let expected = dim
        .checked_mul(dim)?
        .checked_mul(dim)?
        .checked_mul(LUT_TEXEL_COMPONENTS)?;
    if dim < 2 || src.len() != expected {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0, 1] strength * 200 fits cleanly in u16 (0..=200)"
    )]
    let quantized = (t * QUANTIZE_STEPS_PER_UNIT).round() as u16;
    let key = BlendedLutCacheKey {
        lut_hash: *blake3::hash(bytemuck::cast_slice(src)).as_bytes(),
        dimension,
        quantized_strength: quantized,
    };
    let cache = BLENDED_LUT_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Some(hit) = cache
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned()
    {
        return Some(hit);
    }

    let blended = Arc::new(blend_rgba_lut_toward_identity_simd(src, dim, t));
    let mut guard = cache.write().unwrap_or_else(PoisonError::into_inner);
    if guard.len() >= MAX_BLENDED_LUT_CACHE_ENTRIES {
        guard.clear();
    }
    guard.insert(key, Arc::clone(&blended));
    Some(blended)
}

fn blend_rgba_lut_toward_identity_simd(src: &[f32], dim: usize, t: f32) -> Vec<f32> {
    let inv_max = 1.0 / f32::from(u16::try_from(dim.saturating_sub(1)).unwrap_or(1));
    let t_vec = f32x4::from_array([t, t, t, 1.0]);
    let mut out = vec![0.0_f32; src.len()];
    let mut idx = 0_usize;
    for b in 0..dim {
        let fb = f32::from(u16::try_from(b).unwrap_or(0)) * inv_max;
        for g in 0..dim {
            let fg = f32::from(u16::try_from(g).unwrap_or(0)) * inv_max;
            for r in 0..dim {
                let fr = f32::from(u16::try_from(r).unwrap_or(0)) * inv_max;
                let id = f32x4::from_array([fr, fg, fb, 1.0]);
                let sample = f32x4::from_array([src[idx], src[idx + 1], src[idx + 2], 1.0]);
                let mixed = (id + (sample - id) * t_vec).to_array();
                out[idx] = mixed[0];
                out[idx + 1] = mixed[1];
                out[idx + 2] = mixed[2];
                out[idx + 3] = 1.0;
                idx += LUT_TEXEL_COMPONENTS;
            }
        }
    }
    out
}

/// Blends an immutable `Arc<Vec<f32>>` RGBA32F 3D LUT toward identity with O(1) pointer-keyed
/// caching (retaining the source `Arc` inside the bounded cache to prevent address reuse).
#[must_use]
pub fn blend_arc_rgba_lut_toward_identity_cached(
    src: &Arc<Vec<f32>>,
    dimension: u32,
    raw_intensity: f32,
) -> Option<Arc<Vec<f32>>> {
    let t = clamp_intensity(raw_intensity);
    if t <= STOCK_INTENSITY_ZERO_EPSILON {
        return None;
    }
    let dim = dimension as usize;
    let expected = dim
        .checked_mul(dim)?
        .checked_mul(dim)?
        .checked_mul(LUT_TEXEL_COMPONENTS)?;
    if dim < 2 || src.len() != expected {
        return None;
    }
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0, 1] strength * 200 fits cleanly in u16 (0..=200)"
    )]
    let quantized = (t * QUANTIZE_STEPS_PER_UNIT).round() as u16;
    let key = ArcLutCacheKey {
        data_ptr: src.as_ptr().addr(),
        dimension,
        quantized_strength: quantized,
    };
    let cache = ARC_BLENDED_LUT_CACHE.get_or_init(|| RwLock::new(HashMap::new()));
    if let Some(hit) = cache
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .map(|entry| Arc::clone(&entry.blended))
    {
        return Some(hit);
    }

    let blended = Arc::new(blend_rgba_lut_toward_identity_simd(src, dim, t));
    let mut guard = cache.write().unwrap_or_else(PoisonError::into_inner);
    if guard.len() >= MAX_BLENDED_LUT_CACHE_ENTRIES {
        guard.clear();
    }
    guard.insert(
        key,
        ArcLutCacheValue {
            _source: Arc::clone(src),
            blended: Arc::clone(&blended),
        },
    );
    Some(blended)
}

/// Applies `raw_intensity` (`0.0..=1.0`) to an [`ActiveCustomLut`], returning `None` at `0%`
/// and returning `lut` unchanged (O(1) clone) at `100%`.
#[must_use]
pub fn apply_intensity_to_active_lut(
    lut: ActiveCustomLut,
    raw_intensity: f32,
) -> Option<ActiveCustomLut> {
    let t = clamp_intensity(raw_intensity);
    if t >= MAX_STOCK_INTENSITY - STOCK_INTENSITY_IDENTITY_EPSILON {
        return Some(lut);
    }
    let floats = blend_arc_rgba_lut_toward_identity_cached(&lut.floats, lut.dimension, t)?;
    Some(ActiveCustomLut {
        floats,
        dimension: lut.dimension,
        color_space: lut.color_space,
        title: lut.title,
        blake3_hex: lut.blake3_hex,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color_science::lut_3d::LutColorSpace;

    #[test]
    fn arc_lut_blend_cache_returns_same_arc_and_matches_slice_blend() {
        const DIM: u32 = 4;
        const GRID_POINTS: usize = (DIM as usize) * (DIM as usize) * (DIM as usize);
        const GRID_POINTS_F32: f32 = 64.0;
        let mut raw = Vec::with_capacity(GRID_POINTS * LUT_TEXEL_COMPONENTS);
        for idx in 0..GRID_POINTS {
            let v =
                f32::from(u8::try_from(idx).expect("64 grid points fit in u8")) / GRID_POINTS_F32;
            raw.extend_from_slice(&[(v * 0.8 + 0.1).min(1.0), (1.0 - v) * 0.7, v * 0.5, 1.0]);
        }
        let lut = ActiveCustomLut {
            floats: Arc::new(raw),
            dimension: DIM,
            color_space: LutColorSpace::PostDisplay,
            title: None,
            blake3_hex: String::new(),
        };
        let first = apply_intensity_to_active_lut(lut.clone(), 0.5).expect("half-strength blend");
        let second = apply_intensity_to_active_lut(lut.clone(), 0.5).expect("cached blend hit");
        assert!(
            Arc::ptr_eq(&first.floats, &second.floats),
            "repeat lookup for identical Arc + quantized strength must hit O(1) cache"
        );
        let reference =
            blend_rgba_lut_toward_identity_cached(&lut.floats, DIM, 0.5).expect("slice blend");
        assert_eq!(*first.floats, *reference);
        assert!(apply_intensity_to_active_lut(lut, 0.0).is_none());
    }

    #[test]
    fn cached_standard_baseline_blends_stock_to_standard_at_zero_intensity() {
        let baseline = standard_baseline_recipe();
        let mut recipe = preset_for_stock(FilmStockId::Vivid400).recipe;
        recipe.stock_intensity = 0.0;
        blend_recipe_stock_character_in_place(&mut recipe);
        assert!((recipe.saturation - baseline.saturation).abs() < 1.0e-5);
        assert!((recipe.contrast - baseline.contrast).abs() < 1.0e-5);
        assert_eq!(recipe.color_matrix, baseline.color_matrix);
    }
}
