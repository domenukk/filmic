//! DNG / TIFF Bayer metadata inspection, custom `.cube` LUT activation, and JPEG EXIF/XMP helpers.

use std::{fs, path::Path, str::FromStr};

use crate::{
    capture::exif_xmp::{PhotoExifMetadata, embed_jpeg_exif_and_recipe_xmp},
    color_science::lut_3d::CubeLut3D,
    pipeline,
    presets::ActiveCustomLut,
    recipe::FilmRecipe,
};

/// Inspects a DNG / RAW file and prints its IFD tags and Bayer mosaic characteristics (or JSON).
///
/// # Errors
///
/// Returns an error message if the file cannot be read or if DNG metadata inspection fails.
pub fn inspect_dng(path: &Path) -> Result<(), String> {
    inspect_dng_with_json(path, false)
}

/// Inspects a DNG / RAW file, emitting pretty human text or structured JSON when `as_json` is set.
///
/// # Errors
///
/// Returns an error message if reading, DNG inspection, or JSON serialization fails.
pub fn inspect_dng_with_json(path: &Path, as_json: bool) -> Result<(), String> {
    let file_bytes = fs::read(path).map_err(|e| {
        format!(
            "Failed to read '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    let report = pipeline::dng_inspect::inspect_dng_bytes(&file_bytes)
        .map_err(|e| format!("DNG inspection failed: {}", crate::cli::sanitize_error(e)))?;
    if as_json {
        let json = serde_json::to_string_pretty(&report)
            .map_err(|e| format!("Failed to serialize DNG report JSON: {e}"))?;
        println!("{json}");
    } else {
        print!("{}", report.to_pretty_string());
    }
    Ok(())
}

/// Loads an optional custom `.cube` 3D LUT file (`CubeLut3D::from_str`) into an [`ActiveCustomLut`]
/// without mutating process-global state (use with [`crate::presets::with_scoped_custom_lut`]).
///
/// # Errors
///
/// Returns an error message if reading or parsing the `.cube` LUT fails.
pub fn load_custom_lut(lut_path: Option<&Path>) -> Result<Option<ActiveCustomLut>, String> {
    let Some(path) = lut_path else {
        return Ok(None);
    };
    let cube_text = fs::read_to_string(path).map_err(|e| {
        format!(
            "Failed to read custom LUT file '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    let lut = CubeLut3D::from_str(&cube_text).map_err(|e| {
        format!(
            "Failed to parse custom .cube LUT '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    Ok(Some(ActiveCustomLut::from_cube_lut(&lut)))
}

/// Embeds standard photographic EXIF tags and the `.filmic` recipe XMP packet into developed JPEG bytes.
///
/// # Errors
///
/// Returns an error message if JPEG APP1 EXIF/XMP injection fails.
pub fn embed_developed_jpeg_metadata(
    jpeg_bytes: &[u8],
    recipe: &FilmRecipe,
) -> Result<Vec<u8>, String> {
    let stock_id = recipe.film_stock;
    let exif = PhotoExifMetadata::from_recipe_and_camera(recipe, None, None);
    embed_jpeg_exif_and_recipe_xmp(jpeg_bytes, &exif, recipe, stock_id).map_err(|e| {
        format!(
            "Failed to embed EXIF/XMP metadata: {}",
            crate::cli::sanitize_error(e)
        )
    })
}
