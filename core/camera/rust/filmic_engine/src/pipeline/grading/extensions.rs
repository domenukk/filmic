//! Shared pre-grade and post-grade dispatch helpers for `stock_intensity` LUT/recipe blending,
//! linear pre-grade non-destructive spot/object removal, local adjustment mask layers, and
//! post-grade 3-way color balance / targeted `OKLCH` color slices / mask overlays.

use std::{borrow::Cow, sync::Arc};

use crate::{
    color_science::{
        PregradeMaskOverlay, apply_local_layers_to_float_plane_in_place,
        apply_local_layers_to_float_window_in_place, apply_local_layers_to_rgb8_in_place,
        apply_pregrade_mask_overlay_to_rgb8_in_place,
        apply_spot_heal_strokes_to_float_plane_in_place,
        apply_spot_heal_strokes_to_float_window_in_place, apply_spot_heal_strokes_to_rgb8_in_place,
        capture_pregrade_mask_overlay_from_float_plane, capture_pregrade_mask_overlay_from_rgb8,
        infer_lut_dim_from_rgba_floats, render_local_mask_overlays_to_rgb8_in_place,
    },
    presets::{
        FilmStockId, blend_recipe_stock_character_in_place, blend_rgba_lut_toward_identity_cached,
        is_sub_full_stock_intensity, resolve_recipe_active_lut,
    },
    recipe::{FilmRecipe, STOCK_INTENSITY_ZERO_EPSILON},
};

/// Resolved 3D LUT slice avoiding allocation when `stock_intensity == 1.0`.
pub(crate) enum ResolvedLut<'a> {
    None,
    Borrowed(&'a [f32]),
    Owned(Arc<Vec<f32>>),
}

impl<'a> ResolvedLut<'a> {
    #[inline]
    pub(crate) fn as_slice(&'a self) -> Option<&'a [f32]> {
        match self {
            Self::None => None,
            Self::Borrowed(slice) => Some(slice),
            Self::Owned(arc) => Some(arc.as_slice()),
        }
    }
}

/// Returns `true` when pre-grade spatial healing or local mask layers require float/RGB evaluation
/// prior to main grading kernels.
#[inline]
#[must_use]
pub(crate) fn has_pregrade_spatial_edits(recipe: &FilmRecipe) -> bool {
    recipe.has_active_spot_heals() || recipe.has_active_local_adjustments()
}

/// Resolves `stock_id`, applies `recipe.stock_intensity` once to `recipe`'s stock-character
/// fields, and returns the matching blended 3D LUT buffer so GPU and CPU paths stay identical.
pub(crate) fn resolve_stock_and_blended_lut<'a>(
    recipe: &mut FilmRecipe,
    stock_id: Option<FilmStockId>,
    lut_floats: Option<&'a [f32]>,
) -> (Option<FilmStockId>, ResolvedLut<'a>) {
    let resolved_stock_id = stock_id.or(recipe.film_stock);
    if stock_id.is_some() {
        recipe.film_stock = stock_id;
    }
    let sub_full = is_sub_full_stock_intensity(recipe);
    if sub_full {
        blend_recipe_stock_character_in_place(recipe);
    }

    let resolved_lut = if sub_full {
        let t = if recipe.stock_intensity.is_finite() {
            recipe.stock_intensity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        if t <= STOCK_INTENSITY_ZERO_EPSILON {
            ResolvedLut::None
        } else if let Some(raw) = lut_floats {
            match infer_lut_dim_from_rgba_floats(raw)
                .and_then(|dim| blend_rgba_lut_toward_identity_cached(raw, dim, t))
            {
                Some(arc) => ResolvedLut::Owned(arc),
                None => ResolvedLut::None,
            }
        } else {
            match resolve_recipe_active_lut(recipe, resolved_stock_id) {
                Some(lut) => ResolvedLut::Owned(lut.floats),
                None => ResolvedLut::None,
            }
        }
    } else if let Some(raw) = lut_floats {
        ResolvedLut::Borrowed(raw)
    } else {
        match resolve_recipe_active_lut(recipe, resolved_stock_id) {
            Some(lut) => ResolvedLut::Owned(lut.floats),
            None => ResolvedLut::None,
        }
    };

    (resolved_stock_id, resolved_lut)
}

#[inline]
pub(super) fn heal_borrowed_rgb8<'a>(
    rgb_bytes: &'a [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> Cow<'a, [u8]> {
    if !has_pregrade_spatial_edits(recipe) {
        return Cow::Borrowed(rgb_bytes);
    }
    let mut owned = rgb_bytes.to_vec();
    heal_rgb8_in_place(&mut owned, width, height, recipe);
    Cow::Owned(owned)
}

#[inline]
pub(super) fn heal_borrowed_float_plane<'a>(
    rgb_plane: &'a [[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> Cow<'a, [[f32; 3]]> {
    if !has_pregrade_spatial_edits(recipe) {
        return Cow::Borrowed(rgb_plane);
    }
    let mut owned = rgb_plane.to_vec();
    heal_owned_float_plane(&mut owned, width, height, recipe);
    Cow::Owned(owned)
}

#[inline]
pub(crate) fn heal_borrowed_float_window<'a>(
    rgb_plane: &'a [[f32; 3]],
    win_dims: (u32, u32),
    win_origin: (u32, u32),
    full_dims: (u32, u32),
    recipe: &FilmRecipe,
) -> Cow<'a, [[f32; 3]]> {
    if !has_pregrade_spatial_edits(recipe) {
        return Cow::Borrowed(rgb_plane);
    }
    let mut owned = rgb_plane.to_vec();
    if recipe.has_active_spot_heals() {
        apply_spot_heal_strokes_to_float_window_in_place(
            &mut owned,
            win_dims,
            win_origin,
            full_dims,
            &recipe.spot_heals,
        );
    }
    if recipe.has_active_local_adjustments() {
        apply_local_layers_to_float_window_in_place(
            &mut owned,
            win_dims,
            win_origin,
            full_dims,
            recipe.is_raw.is_raw(),
            &recipe.local_layers,
        );
    }
    Cow::Owned(owned)
}

#[inline]
pub(super) fn heal_owned_float_plane(
    rgb_plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    if recipe.has_active_spot_heals() {
        apply_spot_heal_strokes_to_float_plane_in_place(
            rgb_plane,
            width,
            height,
            &recipe.spot_heals,
        );
    }
    if recipe.has_active_local_adjustments() {
        apply_local_layers_to_float_plane_in_place(
            rgb_plane,
            width,
            height,
            recipe.is_raw.is_raw(),
            &recipe.local_layers,
        );
    }
}

#[inline]
pub(super) fn heal_rgb8_in_place(
    rgb_bytes: &mut [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    if recipe.has_active_spot_heals() {
        apply_spot_heal_strokes_to_rgb8_in_place(rgb_bytes, width, height, &recipe.spot_heals);
    }
    if recipe.has_active_local_adjustments() {
        apply_local_layers_to_rgb8_in_place(rgb_bytes, width, height, &recipe.local_layers);
    }
}

#[inline]
pub(super) fn heal_owned_float_plane_with_overlay(
    rgb_plane: &mut [[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> Option<PregradeMaskOverlay> {
    use crate::color_science::local_masks::apply_local_layers_and_capture_overlay_float_plane_in_place;

    if recipe.has_active_spot_heals() {
        apply_spot_heal_strokes_to_float_plane_in_place(
            rgb_plane,
            width,
            height,
            &recipe.spot_heals,
        );
    }
    let want_overlay = recipe.has_active_local_mask_overlays();
    if recipe.has_active_local_adjustments() || want_overlay {
        apply_local_layers_and_capture_overlay_float_plane_in_place(
            rgb_plane,
            width,
            height,
            recipe.is_raw.is_raw(),
            &recipe.local_layers,
            want_overlay,
        )
    } else {
        None
    }
}

#[inline]
pub(super) fn heal_borrowed_float_plane_with_overlay<'a>(
    rgb_plane: &'a [[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> (Cow<'a, [[f32; 3]]>, Option<PregradeMaskOverlay>) {
    if !has_pregrade_spatial_edits(recipe) {
        let overlay = capture_overlay_for_float_plane(rgb_plane, width, height, recipe);
        return (Cow::Borrowed(rgb_plane), overlay);
    }
    let mut owned = rgb_plane.to_vec();
    let overlay = heal_owned_float_plane_with_overlay(&mut owned, width, height, recipe);
    (Cow::Owned(owned), overlay)
}

#[inline]
pub(super) fn heal_borrowed_rgb8_with_overlay<'a>(
    rgb_bytes: &'a [u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> (Cow<'a, [u8]>, Option<PregradeMaskOverlay>) {
    use crate::color_science::local_masks::apply_local_layers_and_capture_overlay_rgb8_in_place;

    if !has_pregrade_spatial_edits(recipe) {
        let overlay = capture_overlay_for_rgb8(rgb_bytes, width, height, recipe);
        return (Cow::Borrowed(rgb_bytes), overlay);
    }
    let mut owned = rgb_bytes.to_vec();
    if recipe.has_active_spot_heals() {
        apply_spot_heal_strokes_to_rgb8_in_place(&mut owned, width, height, &recipe.spot_heals);
    }
    let want_overlay = recipe.has_active_local_mask_overlays();
    let overlay = if recipe.has_active_local_adjustments() || want_overlay {
        apply_local_layers_and_capture_overlay_rgb8_in_place(
            &mut owned,
            width,
            height,
            &recipe.local_layers,
            want_overlay,
        )
    } else {
        None
    };
    (Cow::Owned(owned), overlay)
}

#[inline]
pub(super) fn capture_overlay_for_float_plane(
    rgb_plane: &[[f32; 3]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> Option<PregradeMaskOverlay> {
    if !recipe.has_active_local_mask_overlays() {
        return None;
    }
    capture_pregrade_mask_overlay_from_float_plane(
        rgb_plane,
        width,
        height,
        recipe.is_raw.is_raw(),
        &recipe.local_layers,
    )
}

#[inline]
pub(super) fn capture_overlay_for_rgb8(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> Option<PregradeMaskOverlay> {
    if !recipe.has_active_local_mask_overlays() {
        return None;
    }
    capture_pregrade_mask_overlay_from_rgb8(rgb_bytes, width, height, &recipe.local_layers)
}

/// Applies any preview-only local mask overlay onto the graded `RGB8` buffer.
///
/// Post-grade 3-way color balance wheels and targeted `OKLCH` color slices already execute in
/// unquantized 32-bit floating-point space prior to single-pass R2-TPDF dithering on both the GPU
/// (`advanced_color_apply.tmpl.wgsl`) and CPU (`cpu_reference::dispatch`) pipelines, avoiding
/// `RGB8` double-quantization.
#[inline]
pub(super) fn finish_advanced_color_with_overlay_in_place(
    rgb: &mut [u8],
    dims: (u32, u32),
    recipe: &FilmRecipe,
    pregrade_overlay: Option<&PregradeMaskOverlay>,
) {
    if let Some(overlay) = pregrade_overlay {
        apply_pregrade_mask_overlay_to_rgb8_in_place(rgb, dims.0, dims.1, overlay);
    } else if recipe.has_active_local_mask_overlays() {
        render_local_mask_overlays_to_rgb8_in_place(rgb, dims.0, dims.1, &recipe.local_layers);
    }
}

#[inline]
pub(super) fn finish_advanced_color_with_overlay(
    mut rgb: Vec<u8>,
    dims: (u32, u32),
    recipe: &FilmRecipe,
    pregrade_overlay: Option<&PregradeMaskOverlay>,
) -> Vec<u8> {
    finish_advanced_color_with_overlay_in_place(&mut rgb, dims, recipe, pregrade_overlay);
    rgb
}

#[inline]
pub(crate) fn finish_advanced_color_in_place(
    rgb: &mut [u8],
    dims: (u32, u32),
    recipe: &FilmRecipe,
) {
    finish_advanced_color_with_overlay_in_place(rgb, dims, recipe, None);
}

#[inline]
pub(crate) fn finish_advanced_color(
    rgb: Vec<u8>,
    dims: (u32, u32),
    recipe: &FilmRecipe,
) -> Vec<u8> {
    finish_advanced_color_with_overlay(rgb, dims, recipe, None)
}
