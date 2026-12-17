//! Zero-extra-binding live-viewfinder auxiliary storage packer (`adv_color_words`, `@binding(7)`).
//!
//! Extends the `3 × vec4<f32>` `AdvancedColorGpuParams` + `3 × N` `OKLCH` slice storage buffer
//! already bound in texture-mode `film_grade_image.tmpl.wgsl` (`!BUFFER_MODE`, shared by Android
//! Vulkan `vulkan/preview` and browser WebGPU `web_preview`) with two optional zero-cost tails:
//! 1. **Live Optics Tail** (`5 × vec4<f32>` = `80 B`, [`ADV_FLAG_LIVE_OPTICS_TAIL`]):
//!    - Analytic oriented Beer–Lambert `GraduatedNdRecipe` (`grad_nd_geom`, `grad_nd_absorb`),
//!      matching `guided_dehaze.tmpl.wgsl` 1:1 with full `f32` precision and RGB glass tint.
//!    - Pre-projected 9-exponential `OpticalMistProfile` core/wide RGB scatter weights, commercial
//!      `log2` stop fraction, and physical radius scale (`sum_c == 1.0` for 0-ULP flat-field
//!      neutrality and cool-inner / warm-outer chromatic dispersion).
//!    - Multi-bounce (`1..=6`) geometric-`rho` halation weights and energy-conserving response flag.
//! 2. **Color Curves LUT Tail** (`512 × vec4<f32>` = `8 KiB`, [`ADV_FLAG_COLOR_CURVES_TAIL`]):
//!    - Exact [`PackedColorCurvesLut`] storing freeform Fritsch–Carlson PCHIP Master/R/G/B tone
//!      curves and `OKLab` `C/Y` & `C/C` chroma curves.

use crate::{
    color_science::{
        PACKED_COLOR_CURVES_LUT_LEN, PackedColorCurvesLut, compute_multibounce_halation_weights,
        is_legacy_default_halation, pack_spectral_41band_gpu_tail,
        project_mist_for_burt_adelson_pyramid,
    },
    constants::{
        DEFAULT_OPTICAL_MIST_SCALE, HALATION_BOUNCE_DECAY_RHO, MAX_HALATION_BOUNCES,
        MAX_OPTICAL_MIST_SCALE, MIN_HALATION_BOUNCES, MIN_OPTICAL_MIST_SCALE, PYRAMID_MAX_OCTAVES,
        RGB_CHANNELS,
    },
    gpu_compute_pipeline::pack_advanced_color_words,
    presets::resolve_recipe_film_gauge_mm,
    recipe::{FilmRecipe, GraduatedNdRecipe},
};

/// Header flag bit indicating a `512 × vec4<f32>` [`PackedColorCurvesLut`] tail is appended.
pub const ADV_FLAG_COLOR_CURVES_TAIL: u32 = 1 << 3;
/// Header flag bit indicating a `5 × vec4<f32>` live optics tail immediately follows any slices.
pub const ADV_FLAG_LIVE_OPTICS_TAIL: u32 = 1 << 4;
/// Header flag bit enabling analytic Beer–Lambert graduated ND attenuation in linear light.
pub const ADV_FLAG_GRAD_ND_ACTIVE: u32 = 1 << 5;
/// Header flag bit selecting hard step transition (`softness <= GRAD_ND_HARD_EDGE_EPS`) for Grad ND.
pub const ADV_FLAG_GRAD_ND_HARD_EDGE: u32 = 1 << 6;
/// Header flag bit selecting energy-conserving `(raw + hs * hal) / (1 + hs)` halation response.
pub const ADV_FLAG_HAL_ENERGY_CONSERVING: u32 = 1 << 7;
/// Header flag bit indicating a cached 41-band spectral cascade stage-LUT tail is appended after
/// any color curves tail (`33,396 × vec4<f32>` full print, or `2,146` with [`ADV_FLAG_SPECTRAL_41BAND_NEG_ONLY`]).
const ADV_FLAG_SPECTRAL_41BAND_TAIL: u32 = 1 << 8;
/// Header flag modifier narrowing the 41-band spectral tail to negative simplex only (`DirectNegativeScan`).
const ADV_FLAG_SPECTRAL_41BAND_NEG_ONLY: u32 = 1 << 9;

/// Number of `vec4<f32>` words in the optional live optics tail (`80` bytes).
pub const LIVE_OPTICS_TAIL_VEC4S: usize = 5;

/// Reference 1080p long edge matching `FilmSimUniforms::REFERENCE_LONG_EDGE` for gauge-normalized
/// Maxwell–Boltzmann octave projection.
const LIVE_MIST_REFERENCE_LONG_EDGE_PX: u32 = 1080;
/// Base pixel radius (at 1080p unit `spatial_scale`) of the outer multi-bounce halation ring.
const HALATION_OUTER_BASE_RADIUS_PX: f32 = 4.0;
/// Incremental pixel spread per additional halation bounce above single-bounce (`1..=6`).
const HALATION_OUTER_STEP_RADIUS_PX: f32 = 3.5;
/// Softness threshold below which Graduated ND switches to a hard step edge.
const GRAD_ND_HARD_EDGE_EPS: f32 = 1.0e-6;
/// Neutral halation geometry when only grad ND or optical mist is active.
const DEFAULT_GRAD_ND_GEOM: [f32; 4] = [0.5, 0.5, 0.0, 1.0];

fn pack_live_optics_tail(
    recipe: &FilmRecipe,
    allow_blur_effects: bool,
) -> Option<(u32, [[f32; 4]; LIVE_OPTICS_TAIL_VEC4S])> {
    let grad_nd = recipe
        .graduated_nd
        .map(GraduatedNdRecipe::sanitized)
        .filter(|g| g.is_active());
    let mist_active = allow_blur_effects && recipe.has_active_optical_mist();
    let hal_energy_conserving = recipe.halation_energy_conserving.is_energy_conserving();
    let custom_halation = allow_blur_effects
        && recipe.halation_amount > 0.0
        && !is_legacy_default_halation(recipe.halation_bounces, hal_energy_conserving);

    if grad_nd.is_none() && !mist_active && !custom_halation {
        return None;
    }

    let mut flags = ADV_FLAG_LIVE_OPTICS_TAIL;
    let (grad_geom, grad_absorb) = if let Some(g) = grad_nd {
        flags |= ADV_FLAG_GRAD_ND_ACTIVE;
        if g.softness <= GRAD_ND_HARD_EDGE_EPS {
            flags |= ADV_FLAG_GRAD_ND_HARD_EDGE;
        }
        let (nx, ny) = g.angle_deg.to_radians().sin_cos();
        let neg_abs: [f32; RGB_CHANNELS] =
            std::array::from_fn(|ch| -(1.0 - g.tint_rgb[ch]) * g.density_stops);
        (
            [g.anchor_x, g.anchor_y, nx, ny],
            [neg_abs[0], neg_abs[1], neg_abs[2], 0.5 * g.softness],
        )
    } else {
        (DEFAULT_GRAD_ND_GEOM, [0.0; 4])
    };

    let (mist_core_word, mist_wide_word) = if mist_active {
        let gauge_mm = resolve_recipe_film_gauge_mm(recipe);
        let params = recipe.optical_mist_params(gauge_mm);
        let proj = project_mist_for_burt_adelson_pyramid(
            params,
            LIVE_MIST_REFERENCE_LONG_EDGE_PX,
            PYRAMID_MAX_OCTAVES,
        );
        let core_rgb: [f32; RGB_CHANNELS] = std::array::from_fn(|ch| {
            (proj.octave_weights_rgb[0][ch] + proj.octave_weights_rgb[1][ch]).clamp(0.0, 1.0)
        });
        let wide_rgb: [f32; RGB_CHANNELS] = std::array::from_fn(|ch| 1.0 - core_rgb[ch]);
        let radius_scale = if recipe.optical_mist_scale.is_finite() {
            recipe
                .optical_mist_scale
                .clamp(MIN_OPTICAL_MIST_SCALE, MAX_OPTICAL_MIST_SCALE)
        } else {
            DEFAULT_OPTICAL_MIST_SCALE
        };
        (
            [proj.scatter_fraction, core_rgb[0], core_rgb[1], core_rgb[2]],
            [wide_rgb[0], wide_rgb[1], wide_rgb[2], radius_scale],
        )
    } else {
        ([0.0; 4], [0.0, 0.0, 0.0, DEFAULT_OPTICAL_MIST_SCALE])
    };

    let hal_word = if custom_halation {
        if hal_energy_conserving {
            flags |= ADV_FLAG_HAL_ENERGY_CONSERVING;
        }
        let clamped_bounces = recipe
            .halation_bounces
            .clamp(MIN_HALATION_BOUNCES, MAX_HALATION_BOUNCES);
        let weights = compute_multibounce_halation_weights(
            clamped_bounces,
            HALATION_BOUNCE_DECAY_RHO,
            hal_energy_conserving,
        );
        let core_w = weights[0];
        let mid_w = weights[1] + weights[2];
        let outer_w = (1.0 - core_w - mid_w).max(0.0);
        let extra_bounces = u8::try_from(clamped_bounces.saturating_sub(1)).unwrap_or(0);
        let outer_radius_px = HALATION_OUTER_BASE_RADIUS_PX
            + HALATION_OUTER_STEP_RADIUS_PX * f32::from(extra_bounces);
        [core_w, mid_w, outer_w, outer_radius_px]
    } else {
        [0.0; 4]
    };

    Some((
        flags,
        [
            grad_geom,
            grad_absorb,
            mist_core_word,
            mist_wide_word,
            hal_word,
        ],
    ))
}

/// Packs `recipe`'s advanced-color payload (`3-way` wheels + targeted `OKLCH` slices) together with
/// optional live-viewfinder optics (`GraduatedNdRecipe`, `OpticalMistProfile`, multi-bounce /
/// energy-conserving halation) and optional `512 × vec4<f32>` [`PackedColorCurvesLut`] tail for
/// `!BUFFER_MODE` live viewfinder grading (Vulkan & WebGPU).
///
/// Set `allow_blur_effects` to `false` when thermal throttling disables the half-res blur pass so
/// optical mist and multi-bounce halation ring taps stay cleanly inactive.
#[must_use]
pub fn pack_live_preview_adv_color_words(
    recipe: &FilmRecipe,
    allow_blur_effects: bool,
) -> Vec<[f32; 4]> {
    let mut words = pack_advanced_color_words(recipe);
    let optics_tail = pack_live_optics_tail(recipe, allow_blur_effects);
    let curves_tail = recipe
        .color_curves
        .as_ref()
        .filter(|cfg| cfg.has_active_tone_curves() || cfg.has_active_chroma_curves())
        .map(PackedColorCurvesLut::bake);
    let spectral_41band_tail = recipe
        .spectral_emulsion_mode
        .is_full_spectral_41band()
        .then(|| {
            let cfg = recipe.effective_spectral_enlarger_config();
            (
                cfg.print_paper.is_direct_scan(),
                pack_spectral_41band_gpu_tail(&cfg),
            )
        });

    if optics_tail.is_none() && curves_tail.is_none() && spectral_41band_tail.is_none() {
        return words;
    }

    let extra_len = optics_tail.as_ref().map_or(0, |_| LIVE_OPTICS_TAIL_VEC4S)
        + curves_tail
            .as_ref()
            .map_or(0, |_| PACKED_COLOR_CURVES_LUT_LEN)
        + spectral_41band_tail
            .as_ref()
            .map_or(0, |(_, tail)| tail.len());
    words.reserve(extra_len);

    let mut header_flags = words[0][3].to_bits();
    if let Some((optics_flags, tail_words)) = optics_tail {
        header_flags |= optics_flags;
        words.extend_from_slice(&tail_words);
    }
    if let Some(baked) = curves_tail {
        header_flags |= ADV_FLAG_COLOR_CURVES_TAIL;
        words.extend_from_slice(baked.entries.as_slice());
    }
    if let Some((neg_only, tail_words)) = spectral_41band_tail {
        header_flags |= ADV_FLAG_SPECTRAL_41BAND_TAIL;
        if neg_only {
            header_flags |= ADV_FLAG_SPECTRAL_41BAND_NEG_ONLY;
        }
        words.extend_from_slice(&tail_words);
    }
    words[0][3] = f32::from_bits(header_flags);
    words
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        color_science::OpticalMistProfile,
        gpu_compute_pipeline::ADVANCED_COLOR_HEADER_VEC4S,
        recipe::{
            ColorCurvesConfig, FreeformSplineCurve, HalationResponseMode, SplineControlPoint,
        },
    };

    #[test]
    fn default_recipe_packs_compact_inactive_header_only() {
        let words = pack_live_preview_adv_color_words(&FilmRecipe::default(), true);
        assert_eq!(words.len(), ADVANCED_COLOR_HEADER_VEC4S);
        assert_eq!(words[0][2].to_bits(), 0);
        assert_eq!(words[0][3].to_bits(), 0);
    }

    #[test]
    fn active_color_curves_append_exact_512_vec4_lut_tail() {
        let curves = ColorCurvesConfig {
            master_luma: Some(FreeformSplineCurve {
                points: vec![
                    SplineControlPoint { x: 0.0, y: 0.0 },
                    SplineControlPoint { x: 0.5, y: 0.65 },
                    SplineControlPoint { x: 1.0, y: 1.0 },
                ],
            }),
            ..ColorCurvesConfig::default()
        };
        let recipe = FilmRecipe {
            color_curves: Some(curves),
            ..FilmRecipe::default()
        };
        let words = pack_live_preview_adv_color_words(&recipe, true);
        assert_eq!(
            words.len(),
            ADVANCED_COLOR_HEADER_VEC4S + PACKED_COLOR_CURVES_LUT_LEN
        );
        let flags = words[0][3].to_bits();
        assert_ne!(flags & ADV_FLAG_COLOR_CURVES_TAIL, 0);
        assert_eq!(flags & ADV_FLAG_LIVE_OPTICS_TAIL, 0);
        let mid_master = words[ADVANCED_COLOR_HEADER_VEC4S + 128][0];
        assert!(mid_master > 0.60 && mid_master < 0.70);
    }

    #[test]
    fn grad_nd_optical_mist_and_balanced_halation_pack_unit_sum_optics_plus_curves() {
        let recipe = FilmRecipe {
            graduated_nd: Some(GraduatedNdRecipe::neutral(2.0, 0.45, 15.0, 0.30)),
            optical_mist_profile: OpticalMistProfile::WarmHalo,
            optical_mist_strength: 0.5,
            optical_mist_scale: 1.6,
            optical_mist_warmth: 0.4,
            halation_amount: 0.6,
            halation_bounces: 5,
            halation_energy_conserving: HalationResponseMode::EnergyConserving,
            color_curves: Some(ColorCurvesConfig {
                chroma_by_luma: Some([0.7, 0.85, 1.0, 1.2, 1.3, 1.15, 0.95, 0.8]),
                guided_oklab_chroma_smooth: 0.5,
                ..ColorCurvesConfig::default()
            }),
            ..FilmRecipe::default()
        };
        let words = pack_live_preview_adv_color_words(&recipe, true);
        assert_eq!(
            words.len(),
            ADVANCED_COLOR_HEADER_VEC4S + LIVE_OPTICS_TAIL_VEC4S + PACKED_COLOR_CURVES_LUT_LEN
        );
        let flags = words[0][3].to_bits();
        assert_ne!(flags & ADV_FLAG_LIVE_OPTICS_TAIL, 0);
        assert_ne!(flags & ADV_FLAG_GRAD_ND_ACTIVE, 0);
        assert_eq!(flags & ADV_FLAG_GRAD_ND_HARD_EDGE, 0);
        assert_ne!(flags & ADV_FLAG_HAL_ENERGY_CONSERVING, 0);
        assert_ne!(flags & ADV_FLAG_COLOR_CURVES_TAIL, 0);

        let grad_absorb = words[ADVANCED_COLOR_HEADER_VEC4S + 1];
        assert!((grad_absorb[0] - (-2.0)).abs() < 1.0e-5);
        assert!((grad_absorb[3] - 0.15).abs() < 1.0e-5);

        let mist_core = words[ADVANCED_COLOR_HEADER_VEC4S + 2];
        let mist_wide = words[ADVANCED_COLOR_HEADER_VEC4S + 3];
        assert!(mist_core[0] > 0.1);
        for ch in 0..RGB_CHANNELS {
            assert!((mist_core[ch + 1] + mist_wide[ch] - 1.0).abs() <= f32::EPSILON);
        }
        // Positive warmth concentrates red in outer halo (`wide_r > wide_b`).
        assert!(mist_wide[0] > mist_wide[2]);

        let hal = words[ADVANCED_COLOR_HEADER_VEC4S + 4];
        assert!((hal[0] + hal[1] + hal[2] - 1.0).abs() < 1.0e-5);
        assert!(hal[2] > 0.0);

        // Thermal throttling disables blur-dependent mist/halation while keeping Grad ND & curves.
        let throttled = pack_live_preview_adv_color_words(&recipe, false);
        assert_eq!(throttled[ADVANCED_COLOR_HEADER_VEC4S + 2][0], 0.0);
        assert_eq!(
            throttled[0][3].to_bits() & ADV_FLAG_HAL_ENERGY_CONSERVING,
            0
        );
        assert_ne!(throttled[0][3].to_bits() & ADV_FLAG_GRAD_ND_ACTIVE, 0);
    }

    #[test]
    fn spectral_41band_appends_exact_full_and_direct_scan_stage_lut_tails() {
        use crate::color_science::{
            PrintPaperProfile, SPECTRAL_41BAND_FULL_VEC4S, SPECTRAL_41BAND_NEG_ONLY_VEC4S,
            SpectralEmulsionMode, SpectralEnlargerConfig,
        };

        let full_recipe = FilmRecipe {
            spectral_emulsion_mode: SpectralEmulsionMode::Spectral41BandCascade,
            spectral_enlarger_config: Some(SpectralEnlargerConfig {
                print_paper: PrintPaperProfile::StandardPrint,
                ..SpectralEnlargerConfig::default()
            }),
            ..FilmRecipe::default()
        };
        let full_words = pack_live_preview_adv_color_words(&full_recipe, true);
        assert_eq!(
            full_words.len(),
            ADVANCED_COLOR_HEADER_VEC4S + SPECTRAL_41BAND_FULL_VEC4S
        );
        let full_flags = full_words[0][3].to_bits();
        assert_ne!(full_flags & ADV_FLAG_SPECTRAL_41BAND_TAIL, 0);
        assert_eq!(full_flags & ADV_FLAG_SPECTRAL_41BAND_NEG_ONLY, 0);
        assert!(full_words[ADVANCED_COLOR_HEADER_VEC4S][0] > 1.5);

        let scan_recipe = FilmRecipe {
            spectral_emulsion_mode: SpectralEmulsionMode::Spectral41BandCascade,
            spectral_enlarger_config: Some(SpectralEnlargerConfig {
                print_paper: PrintPaperProfile::DirectNegativeScan,
                ..SpectralEnlargerConfig::default()
            }),
            ..FilmRecipe::default()
        };
        let scan_words = pack_live_preview_adv_color_words(&scan_recipe, true);
        assert_eq!(
            scan_words.len(),
            ADVANCED_COLOR_HEADER_VEC4S + SPECTRAL_41BAND_NEG_ONLY_VEC4S
        );
        let scan_flags = scan_words[0][3].to_bits();
        assert_ne!(scan_flags & ADV_FLAG_SPECTRAL_41BAND_TAIL, 0);
        assert_ne!(scan_flags & ADV_FLAG_SPECTRAL_41BAND_NEG_ONLY, 0);
    }
}
