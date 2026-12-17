//! Recipe inspection, validation, formatting, and diffing CLI operations.

use std::path::{Path, PathBuf};

use clap::ValueEnum;

use crate::{
    constants::{JPEG_SOI_MARKER, TIFF_BE_HEADER, TIFF_LE_HEADER},
    recipe::{FilmRecipe, PhotoEditDocument, decompose_legacy_recipe, sanitize_recipe},
};

/// Output schema selector for `filmic recipe export --format`.
#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RecipeExportFormatArg {
    /// Clean reusable filmic-recipe-v1 Film Sim preset (Layer 2 + Layer 3).
    #[default]
    #[value(name = "recipe-v1", alias = "v1")]
    RecipeV1,
    /// Full 3-layer filmic-edit-doc-v2 non-destructive edit document.
    #[value(name = "edit-doc-v2", alias = "v2")]
    EditDocV2,
    /// Standalone reusable filmic-filter-stack-v1 (Layer 3 only).
    #[value(name = "filter-stack-v1", alias = "stack")]
    FilterStackV1,
}

fn load_recipe_from_path(path: &Path) -> Result<FilmRecipe, String> {
    let path_str = path.to_string_lossy();
    FilmRecipe::load_from_file(&path_str).map_err(|e| {
        format!(
            "Failed to read recipe file '{path_str}': {}",
            crate::cli::sanitize_error(e)
        )
    })
}

fn save_recipe_with_filmic_ext(
    recipe: &FilmRecipe,
    target: &Path,
    action: &str,
) -> Result<String, String> {
    let target_str = target.to_string_lossy();
    let effective_path = FilmRecipe::ensure_filmic_extension(&target_str);
    recipe.save_to_file(&effective_path).map_err(|e| {
        format!(
            "Failed to write {action} recipe to '{effective_path}': {}",
            crate::cli::sanitize_error(e)
        )
    })?;
    Ok(effective_path)
}

fn print_inspected_recipe(header_line: &str, recipe: &FilmRecipe) {
    println!("{}", crate::constants::BOX_DIVIDER);
    println!("{header_line}");
    println!("{}", crate::constants::BOX_DIVIDER);
    println!("{}", recipe.parameter_summary());
    println!("{}", crate::constants::BOX_DIVIDER);
    let warnings = recipe.validate_parameters();
    if warnings.is_empty() {
        println!("Status: Valid (all parameters within physical bounds)");
    } else {
        println!("Status: {} parameter warning(s):", warnings.len());
        for w in warnings {
            println!("  ⚠ {w}");
        }
    }
}

fn is_photo_container_bytes(raw_bytes: &[u8]) -> bool {
    raw_bytes.starts_with(&JPEG_SOI_MARKER)
        || raw_bytes.starts_with(TIFF_LE_HEADER)
        || raw_bytes.starts_with(TIFF_BE_HEADER)
        || crate::capture::exif_xmp::webp::is_webp(raw_bytes)
        || crate::pipeline::jxl::is_jxl(raw_bytes)
}

/// Inspects a `.filmic` recipe document, an embedded XMP recipe inside a `.jpg`/`.webp`/`.dng`
/// photo, or a built-in preset slug/code, and prints its full parameter summary.
///
/// # Errors
///
/// Returns an error message if the target is neither a readable `.filmic` recipe, a photo with
/// an embedded Filmic XMP packet, nor a known built-in preset identifier.
pub fn inspect_recipe(path: &Path) -> Result<(), String> {
    let path_str = path.to_string_lossy();
    if !path.exists() {
        if let Ok(preset) = crate::cli::preset_ops::resolve_preset_by_query(&path_str) {
            let header = format!(
                "Inspecting Built-in Preset Recipe: {} [{}] ({})",
                preset.name, preset.code, preset.slug
            );
            print_inspected_recipe(&header, &preset.recipe);
            return Ok(());
        }
        return Err(format!(
            "Failed to read recipe target '{path_str}': file does not exist and does not match a built-in preset"
        ));
    }

    let raw_bytes = std::fs::read(path).map_err(|e| {
        format!(
            "Failed to read '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;

    if is_photo_container_bytes(&raw_bytes) {
        let embedded = crate::capture::exif_xmp::extract_recipe_from_photo_xmp(&raw_bytes)
            .map_err(|e| {
                format!(
                    "Failed to extract embedded XMP recipe from '{}': {}",
                    path.display(),
                    crate::cli::sanitize_error(e)
                )
            })?;
        let header = format!("Inspecting Embedded Photo XMP Recipe: {}", path.display());
        print_inspected_recipe(&header, &embedded);
        return Ok(());
    }

    let text = std::str::from_utf8(&raw_bytes).map_err(|e| {
        format!(
            "Failed to decode UTF-8 in recipe file '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    let recipe = FilmRecipe::from_json(text).map_err(|e| {
        format!(
            "Failed to parse recipe file '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    let header = format!("Inspecting .filmic Recipe File: {}", path.display());
    print_inspected_recipe(&header, &recipe);
    Ok(())
}

/// Validates that a `.filmic` recipe's parameters are strictly within bounds.
///
/// # Errors
///
/// Returns an error message if loading the file fails or if any parameter warnings are encountered.
pub fn validate_recipe(path: &Path) -> Result<(), String> {
    let path_str = path.to_string_lossy();
    let recipe = FilmRecipe::load_from_file(&path_str).map_err(|e| {
        format!(
            "Failed to load recipe in '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    let warnings = recipe.validate_parameters();
    if warnings.is_empty() {
        println!("✓ Recipe '{}' is strictly valid.", recipe.name);
        Ok(())
    } else {
        eprintln!(
            "Recipe '{}' has {} parameter warning(s):",
            recipe.name,
            warnings.len()
        );
        for w in warnings {
            eprintln!("  ⚠ {w}");
        }
        Err(crate::cli::args::ERR_RECIPE_VALIDATION_WARNINGS.to_string())
    }
}

/// Canonicalizes and formats a `.filmic` recipe document.
///
/// # Errors
///
/// Returns an error message if reading the input recipe or saving the formatted recipe fails.
pub fn format_recipe(path: &Path, output: Option<&Path>) -> Result<(), String> {
    let recipe = load_recipe_from_path(path)?;
    let sanitized = sanitize_recipe(recipe);
    let effective_path =
        save_recipe_with_filmic_ext(&sanitized, output.unwrap_or(path), "formatted")?;
    println!("✓ Formatted recipe written to {effective_path}");
    Ok(())
}

fn load_recipe_or_preset(path: &Path, role: &str) -> Result<FilmRecipe, String> {
    let path_str = path.to_string_lossy();
    if path.exists() {
        let raw_bytes = std::fs::read(path).map_err(|e| {
            format!(
                "Failed to read {role} recipe '{path_str}': {}",
                crate::cli::sanitize_error(e)
            )
        })?;
        if is_photo_container_bytes(&raw_bytes) {
            return crate::capture::exif_xmp::extract_recipe_from_photo_xmp(&raw_bytes).map_err(
                |e| {
                    format!(
                        "Failed to extract embedded XMP {role} recipe from '{path_str}': {}",
                        crate::cli::sanitize_error(e)
                    )
                },
            );
        }
    } else if let Ok(preset) = crate::cli::preset_ops::resolve_preset_by_query(&path_str) {
        return Ok(preset.recipe);
    }
    FilmRecipe::load_from_file(&path_str).map_err(|e| {
        format!(
            "Failed to read {role} recipe '{path_str}': {}",
            crate::cli::sanitize_error(e)
        )
    })
}

/// Diffs two `.filmic` recipes (or built-in preset identifiers) and prints the delta table.
///
/// # Errors
///
/// Returns an error message if either recipe file or preset identifier cannot be read or parsed.
pub fn diff_recipes(path_a: &Path, path_b: &Path) -> Result<(), String> {
    let recipe_a = load_recipe_or_preset(path_a, "base")?;
    let recipe_b = load_recipe_or_preset(path_b, "target")?;
    let diff = crate::recipe_diff::compute_recipe_diff(&recipe_a, &recipe_b);
    print!("{}", diff.to_pretty_string());
    Ok(())
}

/// Extracts an embedded `.filmic` recipe from a JPEG or DNG photo's XMP metadata (`filmic:RecipeJson`).
///
/// If `output` is provided, writes the extracted recipe to disk (enforcing `.filmic` extension);
/// otherwise prints the canonical `.filmic` JSON document to stdout.
///
/// # Errors
///
/// Returns an error message if reading the photo fails, if no embedded `filmic:RecipeJson` XMP
/// packet is found, or if writing the output file fails.
pub fn extract_recipe(input_path: &Path, output: Option<&Path>) -> Result<(), String> {
    extract_recipe_with_options(input_path, output, false, false)
}

/// Extracts an embedded `.filmic` recipe from a JPEG or DNG photo's XMP metadata, optionally
/// stripping per-image Layer-1 edits into a clean Film Sim preset (`--film-sim-only`).
///
/// # Errors
///
/// Returns an error message if reading/extracting XMP or writing the output file fails.
pub fn extract_recipe_with_options(
    input_path: &Path,
    output: Option<&Path>,
    film_sim_only: bool,
    include_point_color: bool,
) -> Result<(), String> {
    let raw_recipe =
        crate::capture::exif_xmp::import_recipe_from_photo_file(input_path).map_err(|e| {
            format!(
                "Failed to extract recipe from '{}': {}",
                input_path.display(),
                crate::cli::sanitize_error(e)
            )
        })?;
    let recipe = if film_sim_only {
        decompose_legacy_recipe(&raw_recipe).extract_film_recipe_preset(include_point_color)
    } else {
        raw_recipe
    };
    if let Some(out_path) = output {
        let effective_path = save_recipe_with_filmic_ext(&recipe, out_path, "extracted")?;
        println!("✓ Extracted recipe '{}' to {effective_path}", recipe.name);
    } else {
        let json = recipe.to_json().map_err(|e| {
            format!(
                "Failed to serialize extracted recipe: {}",
                crate::cli::sanitize_error(e)
            )
        })?;
        println!("{json}");
    }
    Ok(())
}

/// Exports a `.filmic` file, embedded photo XMP, or built-in preset slug as `recipe-v1`,
/// `edit-doc-v2`, or `filter-stack-v1`.
///
/// # Errors
///
/// Returns an error message if reading, parsing, serializing, or writing fails.
pub fn export_recipe_document(
    source: &Path,
    output: Option<&Path>,
    format: RecipeExportFormatArg,
    include_point_color: bool,
) -> Result<(), String> {
    let doc = if source.exists() {
        let raw_bytes = std::fs::read(source)
            .map_err(|e| format!("Failed to read '{}': {e}", source.display()))?;
        if is_photo_container_bytes(&raw_bytes) {
            let embedded = crate::capture::exif_xmp::extract_recipe_from_photo_xmp(&raw_bytes)
                .map_err(|e| format!("Failed to extract XMP from '{}': {e}", source.display()))?;
            decompose_legacy_recipe(&embedded)
        } else {
            let text = std::str::from_utf8(&raw_bytes)
                .map_err(|e| format!("Invalid UTF-8 in '{}': {e}", source.display()))?;
            PhotoEditDocument::from_json_any(text)
                .map_err(|e| format!("Failed to parse '{}': {e}", source.display()))?
        }
    } else {
        let preset = crate::cli::preset_ops::resolve_preset_by_query(&source.to_string_lossy())?;
        decompose_legacy_recipe(&preset.recipe)
    };
    let json = match format {
        RecipeExportFormatArg::RecipeV1 => doc
            .extract_film_recipe_preset(include_point_color)
            .to_json()
            .map_err(|e| format!("Failed to serialize recipe-v1: {e}"))?,
        RecipeExportFormatArg::EditDocV2 => doc.to_json().map_err(|e| e.to_string())?,
        RecipeExportFormatArg::FilterStackV1 => doc
            .extract_filter_stack(doc.stock.name.clone(), doc.stock.description.clone())
            .to_json()
            .map_err(|e| e.to_string())?,
    };
    if let Some(out_path) = output {
        let dest = FilmRecipe::ensure_filmic_extension(&out_path.to_string_lossy());
        if let Some(parent) = Path::new(&dest).parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create '{}': {e}", parent.display()))?;
        }
        std::fs::write(&dest, json).map_err(|e| format!("Failed to write '{dest}': {e}"))?;
        println!("✓ Exported '{}' to {dest}", doc.stock.name);
    } else {
        println!("{json}");
    }
    Ok(())
}

/// Validates and optionally installs a `.filmic` document or XMP-embedded photo into the local
/// recipes library (`--library-dir` or `$HOME/.filmic/recipes`).
///
/// # Errors
///
/// Returns an error message if reading, validation, or library installation fails.
pub fn import_recipe_document(
    input: &Path,
    install: bool,
    library_dir: Option<&Path>,
    film_sim_only: bool,
    include_point_color: bool,
) -> Result<(), String> {
    let raw_bytes =
        std::fs::read(input).map_err(|e| format!("Failed to read '{}': {e}", input.display()))?;
    let doc = if is_photo_container_bytes(&raw_bytes) {
        let embedded = crate::capture::exif_xmp::extract_recipe_from_photo_xmp(&raw_bytes)
            .map_err(|e| format!("Failed to extract XMP from '{}': {e}", input.display()))?;
        decompose_legacy_recipe(&embedded)
    } else {
        let text = std::str::from_utf8(&raw_bytes)
            .map_err(|e| format!("Invalid UTF-8 in '{}': {e}", input.display()))?;
        PhotoEditDocument::from_json_any(text)
            .map_err(|e| format!("Failed to parse '{}': {e}", input.display()))?
    };
    let recipe = if film_sim_only {
        doc.extract_film_recipe_preset(include_point_color)
    } else {
        doc.compile()
    };
    let warnings = recipe.validate_parameters();
    if !warnings.is_empty() {
        return Err(format!(
            "Imported recipe '{}' failed validation: {}",
            recipe.name,
            warnings.join("; ")
        ));
    }
    if install {
        let dir = if let Some(custom) = library_dir {
            custom.to_path_buf()
        } else {
            let home = std::env::var_os("HOME")
                .map(PathBuf::from)
                .ok_or_else(|| "HOME is not set; pass `--library-dir <DIR>`".to_string())?;
            home.join(".filmic").join("recipes")
        };
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create '{}': {e}", dir.display()))?;
        let dest = dir.join(recipe.filmic_filename());
        let saved = save_recipe_with_filmic_ext(&recipe, &dest, "imported")?;
        println!("✓ Installed recipe '{}' into {saved}", recipe.name);
    } else {
        println!(
            "✓ Validated recipe '{}' ({} active modifier(s))",
            recipe.name,
            doc.modifiers.len()
        );
    }
    Ok(())
}
