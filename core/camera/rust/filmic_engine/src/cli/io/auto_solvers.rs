//! CLI deferred glass-filter adaptation, preserved photo-layer sidecar merging, and automatic
//! tone / level / dust / Dmin solvers across `Rgb`, `Dng`, `WideGamutRec2020`, and
//! `SceneLinearRec2020` inputs.

use std::{borrow::Cow, fs, path::Path};

use super::InputImage;
use crate::{
    capture::{
        develop::{
            RawPreviewPlaneDomain, decode_raw_preview_plane,
            downsample::downsample_float_plane_to_size, render_ungraded_raw_preview_rgb,
        },
        finishing::fit_long_edge,
        transform::PixelSize,
    },
    cli::args::EmulsionOverrideArgs,
    color_science::{
        OutputColorSpace, SpectralGlassFilter, gamut_map_rec2020_plane_to_rgb8_simd,
        iec_61966_2_1_eotf,
    },
    pipeline,
    recipe::FilmRecipe,
};

const AUTO_SOLVER_ANALYSIS_MAX_EDGE: u32 = 1024;

pub(crate) fn apply_deferred_glass_filter_for_input(
    recipe: &FilmRecipe,
    input: &InputImage,
    glass_filter: Option<SpectralGlassFilter>,
) -> FilmRecipe {
    let Some(flt) = glass_filter else {
        return recipe.clone();
    };
    if flt == SpectralGlassFilter::DidymiumSodiumNotch {
        let mut out = recipe.clone();
        out.spectral_glass_filter = flt;
        return out;
    }
    match input {
        InputImage::Dng { .. } | InputImage::SceneLinearRec2020 { .. } => {
            let mut out = recipe.for_raw_input();
            out.spectral_glass_filter = SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut out);
            out
        }
        InputImage::WideGamutRec2020 { .. } => {
            let mut out = recipe.for_raw_input();
            out.spectral_glass_filter = SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut out);
            out.for_rgb_input()
        }
        InputImage::Rgb { .. } => {
            let mut out = recipe.for_rgb_input();
            out.spectral_glass_filter = SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut out);
            out
        }
    }
}

pub(super) fn merge_preserved_photo_layers(
    input_path: &Path,
    source_bytes: &[u8],
    emulsion_args: &EmulsionOverrideArgs,
    recipe: &mut FilmRecipe,
) -> Result<(), String> {
    if !emulsion_args.preserve_photo_layers {
        return Ok(());
    }
    let sidecar = input_path.with_extension("filmic");
    let existing_doc = if sidecar.exists() {
        match fs::read_to_string(&sidecar) {
            Ok(text) => match crate::recipe::PhotoEditDocument::from_json_any(&text) {
                Ok(doc) => Some(doc),
                Err(err) => {
                    log::warn!("Ignoring malformed sidecar '{}': {err}", sidecar.display());
                    None
                }
            },
            Err(err) => {
                log::warn!("Failed to read sidecar '{}': {err}", sidecar.display());
                None
            }
        }
    } else {
        match crate::capture::exif_xmp::extract_recipe_from_photo_xmp(source_bytes) {
            Ok(embedded) => Some(crate::recipe::decompose_legacy_recipe(&embedded)),
            Err(err) => {
                log::debug!(
                    "No embedded Filmic XMP found in '{}' for --preserve-photo-layers: {err}",
                    input_path.display()
                );
                None
            }
        }
    };
    if let Some(photo_doc) = existing_doc {
        let mut merged = photo_doc.switch_stock_preserving_layers(recipe);
        let cli_mods = crate::cli::filter_stack_ops::resolve_cli_modifiers(
            &emulsion_args.filter_stacks,
            &emulsion_args.filters,
        )?;
        for mut m in cli_mods {
            m.id = crate::recipe::ModifierId::new(0);
            merged = merged
                .upsert_modifier(&m, false)
                .map_err(|e| e.to_string())?;
        }
        *recipe = merged.compile();
    }
    Ok(())
}

fn derive_analysis_srgb_for_auto_solvers<'a>(
    input: &'a InputImage,
    recipe: &FilmRecipe,
) -> Result<(Cow<'a, [u8]>, u32, u32), String> {
    match input {
        InputImage::Rgb {
            rgb_pixels,
            width,
            height,
        } => Ok((Cow::Borrowed(rgb_pixels.as_slice()), *width, *height)),
        InputImage::Dng { file_bytes, .. } => {
            let decoded =
                decode_raw_preview_plane(file_bytes, recipe, AUTO_SOLVER_ANALYSIS_MAX_EDGE)
                    .map_err(|e| format!("Auto-solver RAW preview decode failed: {e}"))?;
            let srgb =
                render_ungraded_raw_preview_rgb(&decoded.plane, decoded.size, decoded.domain);
            Ok((Cow::Owned(srgb), decoded.size.width, decoded.size.height))
        }
        InputImage::SceneLinearRec2020 {
            linear_rec2020,
            width,
            height,
        } => {
            let src_size = PixelSize {
                width: *width,
                height: *height,
            };
            let target = fit_long_edge(src_size, AUTO_SOLVER_ANALYSIS_MAX_EDGE);
            let plane: Cow<'_, [[f32; 3]]> = if target == src_size {
                Cow::Borrowed(linear_rec2020.as_slice())
            } else {
                let down = downsample_float_plane_to_size(linear_rec2020, src_size, target)
                    .map_err(|e| format!("Auto-solver HDR preview downsample failed: {e}"))?;
                Cow::Owned(down)
            };
            let srgb = render_ungraded_raw_preview_rgb(
                &plane,
                target,
                RawPreviewPlaneDomain::SceneLinearRec2020,
            );
            Ok((Cow::Owned(srgb), target.width, target.height))
        }
        InputImage::WideGamutRec2020 {
            display_rec2020,
            width,
            height,
        } => {
            let src_size = PixelSize {
                width: *width,
                height: *height,
            };
            let target = fit_long_edge(src_size, AUTO_SOLVER_ANALYSIS_MAX_EDGE);
            let plane: Cow<'_, [[f32; 3]]> = if target == src_size {
                Cow::Borrowed(display_rec2020.as_slice())
            } else {
                let down = downsample_float_plane_to_size(display_rec2020, src_size, target)
                    .map_err(|e| format!("Auto-solver P3 preview downsample failed: {e}"))?;
                Cow::Owned(down)
            };
            let lin_2020: Vec<[f32; 3]> =
                plane.iter().map(|px| px.map(iec_61966_2_1_eotf)).collect();
            let srgb = gamut_map_rec2020_plane_to_rgb8_simd(&lin_2020, OutputColorSpace::Srgb);
            Ok((Cow::Owned(srgb), target.width, target.height))
        }
    }
}

pub(super) fn apply_cli_auto_solvers(
    input: &InputImage,
    emulsion_args: &EmulsionOverrideArgs,
    recipe: &mut FilmRecipe,
) -> Result<(), String> {
    let tone = emulsion_args.auto_tone_sensor;
    let retouch = emulsion_args.auto_retouch;
    if !(tone.auto_tone
        || tone.auto_denoise
        || tone.auto_dmin
        || retouch.auto_level
        || retouch.auto_dust)
    {
        return Ok(());
    }
    let mut doc = crate::recipe::decompose_legacy_recipe(recipe);
    if tone.auto_denoise {
        let dng_noise = match input {
            InputImage::Dng { file_bytes, .. } => {
                pipeline::dng_opcode::extract_optional_dng_noise_model(file_bytes)
            }
            InputImage::Rgb { .. }
            | InputImage::WideGamutRec2020 { .. }
            | InputImage::SceneLinearRec2020 { .. } => None,
        };
        let (updated, _) =
            crate::recipe::auto_solve_denoise_for_sensor(recipe.iso, dng_noise, &doc);
        doc = updated;
    }
    if tone.auto_tone || retouch.auto_level || retouch.auto_dust || tone.auto_dmin {
        let (rgb_pixels, width, height) = derive_analysis_srgb_for_auto_solvers(input, recipe)?;
        if tone.auto_tone {
            let (u, _) = crate::recipe::auto_solve_tone_rgb8(&rgb_pixels, width, height, &doc)
                .map_err(|e| e.to_string())?;
            doc = u;
        }
        if retouch.auto_level {
            let (u, _) = crate::recipe::auto_solve_level_rgb8(&rgb_pixels, width, height, &doc)
                .map_err(|e| e.to_string())?;
            doc = u;
        }
        if retouch.auto_dust {
            let (u, _) = crate::recipe::auto_solve_dust_rgb8(&rgb_pixels, width, height, &doc)
                .map_err(|e| e.to_string())?;
            doc = u;
        }
        if tone.auto_dmin {
            let (u, _) =
                crate::recipe::auto_solve_negative_dmin_rgb8(&rgb_pixels, width, height, &doc)
                    .map_err(|e| e.to_string())?;
            doc = u;
        }
    }
    *recipe = doc.compile();
    Ok(())
}
