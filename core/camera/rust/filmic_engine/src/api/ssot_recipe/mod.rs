//! Single-Source-of-Truth [`FilmRecipe`] transition descriptions, non-destructive Film Simulation
//! extraction/application, lab push/pull stop profiles, and monochrome Wratten filter helpers.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8
//! exports module-level `const` items in `src/api/**` as broken getters).

mod delta;
mod delta_s79;
pub(crate) mod edit_doc_api;

pub use edit_doc_api::*;

use super::sanitize_recipe;
use crate::{
    color_science::PchipSpline1D,
    constants::COLOR_MATRIX_LEN,
    gpu_compute_pipeline::{InteractiveLodMode, resolve_interactive_preview_dims},
    recipe::{
        FilmRecipe, FreeformSplineCurve, MonoContrastFilter, SplineControlPoint,
        evaluate_push_pull_stop_offsets,
    },
};

/// Interactive Level-of-Detail (`lod_interact`) scaling policy kind exposed over FRB without `freezed`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrbInteractiveLodKind {
    /// Full target preview resolution (slider release and static review).
    Full,
    /// Coarse preview resolution dividing both dimensions by `scrubbing_divisor` (clamped `2..=8`).
    Scrubbing,
}

/// Flat strongly-typed FRB projection of [`InteractiveLodMode`] (zero `freezed` dependency).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FrbInteractiveLodMode {
    pub kind: FrbInteractiveLodKind,
    /// Edge divisor applied when `kind == FrbInteractiveLodKind::Scrubbing` (clamped to `2..=8`).
    pub scrubbing_divisor: u32,
}

impl FrbInteractiveLodMode {
    /// Converts this FRB projection into the domain [`InteractiveLodMode`].
    #[flutter_rust_bridge::frb(ignore)]
    #[must_use]
    pub const fn into_domain(self) -> InteractiveLodMode {
        match self.kind {
            FrbInteractiveLodKind::Full => InteractiveLodMode::Full,
            FrbInteractiveLodKind::Scrubbing => InteractiveLodMode::Scrubbing {
                divisor: self.scrubbing_divisor,
            },
        }
    }

    /// Projects a domain [`InteractiveLodMode`] into its zero-`freezed` FRB representation.
    #[flutter_rust_bridge::frb(ignore)]
    #[must_use]
    pub const fn from_domain(mode: InteractiveLodMode) -> Self {
        match mode {
            InteractiveLodMode::Full => Self {
                kind: FrbInteractiveLodKind::Full,
                scrubbing_divisor: 1,
            },
            InteractiveLodMode::Scrubbing { divisor } => Self {
                kind: FrbInteractiveLodKind::Scrubbing,
                scrubbing_divisor: divisor,
            },
        }
    }
}

/// Derives a concise, human-readable label for a [`FilmRecipe`] transition across all recipe
/// parameters (matching Film Lab undo/redo history labels).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn describe_recipe_edit_delta(previous: FilmRecipe, next: FilmRecipe) -> String {
    delta::describe_recipe_edit_delta_impl(&previous, &next)
}

/// Extracts a reusable Film Simulation [`FilmRecipe`] preserving creative emulsion, curves,
/// chemistry, HSL, split-toning, grain, optical character, and Film Sim WB/EV offsets while
/// resetting shot-specific RAW recovery, sensor calibration, perspective, and monitoring overlays.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn extract_film_sim_recipe(recipe: FilmRecipe) -> FilmRecipe {
    sanitize_recipe(recipe.extract_film_sim())
}

/// Applies `film_sim` onto an existing photo's `raw_state`, adopting all creative emulsion/look
/// parameters from `film_sim` while preserving `raw_state`'s explicit per-shot exposure, white
/// balance, dynamic range recovery, sensor calibration, perspective, and framing overlays.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn apply_film_sim_preserving_raw_develop(
    film_sim: FilmRecipe,
    raw_state: FilmRecipe,
) -> FilmRecipe {
    sanitize_recipe(film_sim.apply_film_sim_preserving_raw_develop(&raw_state))
}

/// Applies a non-destructive lab push/pull development delta (`delta_stops`, e.g. `-1.0`, `0.0`,
/// `+1.0`, `+2.0`) onto `recipe`, matching the canonical `roll_character::PushPull` stop profiles
/// bit-for-bit at integer stops and smoothly interpolating intermediate stops.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn apply_film_push_pull_stops(mut recipe: FilmRecipe, delta_stops: f32) -> FilmRecipe {
    let offsets = evaluate_push_pull_stop_offsets(delta_stops);
    recipe.exposure_compensation += offsets.exposure_ev;
    recipe.contrast += offsets.contrast;
    recipe.grain_amount += offsets.grain_amount;
    recipe.grain_roughness += offsets.grain_roughness;
    recipe.shadow_lift += offsets.shadow_lift;
    sanitize_recipe(recipe)
}

/// Applies a monochrome optical Wratten glass [`MonoContrastFilter`] to `recipe` while preserving
/// the monochrome stock's calibrated panchromatic/IR `color_matrix` (and restoring
/// `baseline_color_matrix` when returning to [`MonoContrastFilter::None`] if valid 16-element
/// finite matrix bytes are supplied).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn apply_mono_contrast_filter_preserving_matrix(
    mut recipe: FilmRecipe,
    filter: MonoContrastFilter,
    baseline_color_matrix: Vec<f32>,
) -> FilmRecipe {
    let is_mono = recipe.monochrome_mode();
    if is_mono
        && filter == MonoContrastFilter::None
        && baseline_color_matrix.len() == COLOR_MATRIX_LEN
        && baseline_color_matrix.iter().all(|v| v.is_finite())
    {
        recipe.color_matrix = baseline_color_matrix;
    }
    recipe.mono_contrast_filter = filter;
    sanitize_recipe(recipe)
}

/// Resolves target preview dimensions `(dst_width, dst_height)` for a source frame under the
/// requested [`FrbInteractiveLodMode`] (`Full` vs `Scrubbing` clamped to `2..=8`) and optional
/// `target_max_edge` ceiling (`0` = no extra long-edge clamp).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub const fn resolve_interactive_lod_preview_dims(
    full_width: u32,
    full_height: u32,
    mode: FrbInteractiveLodMode,
    target_max_edge: u32,
) -> (u32, u32) {
    resolve_interactive_preview_dims(
        (full_width, full_height),
        mode.into_domain(),
        target_max_edge,
    )
}

/// Applies the requested [`FrbInteractiveLodMode`] policy to `recipe`:
/// [`FrbInteractiveLodKind::Full`] preserves full-resolution fidelity (`sanitize_recipe`), while
/// [`FrbInteractiveLodKind::Scrubbing`] uses the lean real-time preview projection
/// (`for_realtime_vulkan_preview(false)`), stripping capture-only sub-pixel micro-filters
/// (`denoise_*`, `defringe`, `moire`, `sharpening`, `< 0.05` `diffusion`) while preserving 100%
/// of stock color, 3D LUT, tone curves, monochrome filters, split toning, vignette, clarity,
/// halation, and grain during active slider/wheel drags.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn apply_interactive_lod_mode(recipe: FilmRecipe, mode: FrbInteractiveLodMode) -> FilmRecipe {
    match mode.into_domain() {
        InteractiveLodMode::Full => sanitize_recipe(recipe),
        InteractiveLodMode::Scrubbing { .. } => {
            sanitize_recipe(recipe.for_realtime_vulkan_preview(false))
        }
    }
}

/// Uniformly samples a freeform monotone cubic spline defined by `points` at `sample_count`
/// positions across `[0.0, 1.0]` (`sample_count` clamped to `2..=256`), matching the GPU/CPU tone
/// curve LUT evaluator 1:1 with zero duplicated frontend curve math.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn sample_freeform_spline_curve(
    points: Vec<SplineControlPoint>,
    sample_count: u32,
) -> Vec<f32> {
    let count_u16 = u16::try_from(sample_count.clamp(2, 256)).unwrap_or(64);
    let last_u16 = count_u16.saturating_sub(1).max(1);
    let inv_last = 1.0_f32 / f32::from(last_u16);
    let clean = FreeformSplineCurve { points }.sanitized();
    let spline = PchipSpline1D::from_sorted_knots(&clean.points, 0.0, 1.0);
    (0..count_u16)
        .map(|idx| spline.evaluate(f32::from(idx) * inv_last))
        .collect()
}

#[cfg(test)]
mod tests;
