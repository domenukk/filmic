//! Built-in canonical film stock preset resolution, inspection, and export.

use std::path::{Path, PathBuf};

use crate::{
    presets::{
        FilmStockCategory, FilmStockId, FilmStockPreset, all_film_stock_presets, preset_for_stock,
    },
    recipe::{FilmRecipe, sanitize_recipe},
};

const BOX_DIVIDER: &str = crate::constants::BOX_DIVIDER;

pub const PRESET_COL_WIDTH_SLUG: usize = 16;
pub const PRESET_COL_WIDTH_CODE: usize = 7;
pub const PRESET_COL_WIDTH_ISO: usize = 5;
pub const PRESET_COL_WIDTH_CAT: usize = 18;

const STANDARD_ALIASES: &[&str] = &[
    "standard",
    "std",
    "st-100",
    "std-100",
    "st100",
    "std100",
    "neutral",
    "default",
    "std-neutral",
    "standard-neutral",
];
const CHROME_64_ALIASES: &[&str] = &[
    "chrome-64",
    "ch-64",
    "ch64",
    "kodachrome-64",
    "kodachrome",
    "kod-64",
    "kr-64",
    "chr-64",
    "k-64",
    "kr64",
    "chr64",
    "kod64",
];
const GOLDEN_200_ALIASES: &[&str] = &[
    "golden-200",
    "gd-200",
    "gd200",
    "gold-200",
    "gold",
    "gld-200",
    "gld200",
    "gold200",
];
const NOSTALGIC_SUN_ALIASES: &[&str] = &[
    "nostalgic-sun",
    "nostalgic",
    "sun-160",
    "ns-160",
    "sun160",
    "ns160",
];
const TUNGSTEN_800T_ALIASES: &[&str] = &[
    "tungsten-800t",
    "tg-800t",
    "tg800t",
    "cinestill-800t",
    "cinestill",
    "cs-800",
    "cs-800t",
    "tng-800t",
    "cs800t",
    "cs800",
    "tng800t",
];
const SUNDAY_MORNING_ALIASES: &[&str] = &[
    "sunday-morning",
    "sun-200",
    "sm-800",
    "sun200",
    "sm800",
    "instant",
];
const IRON_AND_SILVER_ALIASES: &[&str] = &[
    "iron-and-silver",
    "iron-silver",
    "is-400",
    "is400",
    "ag-400",
    "irs-400",
    "ag400",
    "irs400",
    "silver",
];
const CLASSIC_BW_ALIASES: &[&str] = &[
    "classic-bw",
    "classic-b&w",
    "classic-black-and-white",
    "bw-100",
    "cbw-100",
    "bw100",
    "cbw100",
];
const FADED_NEWSPRINT_ALIASES: &[&str] = &[
    "faded-newsprint",
    "newsprint",
    "fn-400",
    "fn400",
    "fnp-400",
    "fnp400",
];
const VIVID_400_ALIASES: &[&str] = &["vivid-400", "vivid", "vv-400", "vv400", "viv-400", "viv400"];
const COMPACT_CCD_ALIASES: &[&str] = &[
    "compact-ccd",
    "compactccd",
    "digicam-05",
    "digicam05",
    "digicam",
    "cd-200",
    "cd200",
    "ccd-200",
    "ccd200",
    "ccd",
];
pub(super) const STREET_NEG_ALIASES: &[&str] =
    &["street-neg", "street_neg", "streetneg", "sn-160", "sn160"];

const fn preset_aliases(stock_id: FilmStockId) -> &'static [&'static str] {
    match stock_id {
        FilmStockId::Standard => STANDARD_ALIASES,
        FilmStockId::Chrome64 => CHROME_64_ALIASES,
        FilmStockId::Golden200 => GOLDEN_200_ALIASES,
        FilmStockId::NostalgicSun => NOSTALGIC_SUN_ALIASES,
        FilmStockId::StreetNeg => STREET_NEG_ALIASES,
        FilmStockId::Tungsten800T => TUNGSTEN_800T_ALIASES,
        FilmStockId::SundayMorning => SUNDAY_MORNING_ALIASES,
        FilmStockId::CompactCcd => COMPACT_CCD_ALIASES,
        FilmStockId::IronAndSilver => IRON_AND_SILVER_ALIASES,
        FilmStockId::ClassicBw => CLASSIC_BW_ALIASES,
        FilmStockId::FadedNewsprint => FADED_NEWSPRINT_ALIASES,
        FilmStockId::Vivid400 => VIVID_400_ALIASES,
    }
}

fn resolve_preset_id_by_query(query: &str) -> Option<FilmStockId> {
    let trimmed = query.trim();
    if let Some(stock_id) = FilmStockId::from_name(trimmed) {
        return Some(stock_id);
    }
    let lower = trimmed.to_lowercase();
    let normalized = lower.replace(['_', ' '], "-");
    if let Some(stock_id) = FilmStockId::from_name(&normalized) {
        return Some(stock_id);
    }
    let stripped = lower.replace(['-', '_', ' '], "");
    for &stock_id in FilmStockId::all() {
        let aliases = preset_aliases(stock_id);
        if aliases.contains(&normalized.as_str()) || aliases.contains(&stripped.as_str()) {
            return Some(stock_id);
        }
    }
    None
}

/// Resolves a [`FilmStockPreset`] from a loose query (slug, code, or name).
///
/// # Errors
///
/// Returns a single-line error message if the query does not match any built-in preset.
pub fn resolve_preset_by_query(query: &str) -> Result<FilmStockPreset, String> {
    if let Some(stock_id) = resolve_preset_id_by_query(query) {
        return Ok(preset_for_stock(stock_id));
    }
    let available: Vec<String> = FilmStockId::all()
        .iter()
        .map(|&id| format!("{} [{}]", id.id_str(), id.short_code()))
        .collect();
    Err(format!(
        "Unknown preset '{query}'. Available: {}",
        available.join(", ")
    ))
}

/// Resolves a [`FilmRecipe`] from an optional preset name or an optional recipe file path.
///
/// # Errors
///
/// Returns an error message if both `--preset` and `--recipe` are specified, or if
/// reading/parsing the requested recipe or resolving the preset fails.
pub fn resolve_recipe(
    preset_opt: Option<&str>,
    recipe_path_opt: Option<&Path>,
) -> Result<FilmRecipe, String> {
    if preset_opt.is_some() && recipe_path_opt.is_some() {
        return Err(crate::cli::args::ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE.to_string());
    }

    if let Some(preset_name) = preset_opt {
        let preset = resolve_preset_by_query(preset_name)?;
        eprintln!("Using canonical preset: {} [{}]", preset.name, preset.code);
        return Ok(preset.recipe);
    }

    if let Some(recipe_path) = recipe_path_opt {
        let path_str = recipe_path.to_string_lossy();
        let loaded = FilmRecipe::load_from_file(&path_str).map_err(|e| {
            format!(
                "Failed to load recipe '{path_str}': {}",
                crate::cli::sanitize_error(e)
            )
        })?;
        let sanitized = sanitize_recipe(loaded);
        eprintln!(
            "Loaded recipe: {} (by {})",
            sanitized.name, sanitized.author
        );
        return Ok(sanitized);
    }

    eprintln!("Using default recipe (Standard Neutral)");
    Ok(FilmRecipe::default())
}

/// Human-readable label for [`FilmStockCategory`].
#[must_use]
pub fn format_preset_category(category: FilmStockCategory) -> &'static str {
    category.label()
}

/// Prints a formatted table of all canonical built-in film stocks.
pub fn list_presets() {
    let presets = all_film_stock_presets();
    println!("{BOX_DIVIDER}");
    println!(
        "Filmic Canonical Built-in Film Stocks ({} Stocks):",
        presets.len()
    );
    println!("{BOX_DIVIDER}");
    for p in presets {
        println!(
            "  {:<PRESET_COL_WIDTH_SLUG$} [{:<PRESET_COL_WIDTH_CODE$}] ISO {:<PRESET_COL_WIDTH_ISO$} {:<PRESET_COL_WIDTH_CAT$} — {}",
            p.slug,
            p.code,
            p.iso_native,
            format_preset_category(p.category),
            p.explanation()
        );
    }
    println!("{BOX_DIVIDER}");
    println!("Usage:");
    println!("  filmic develop photo.dng --preset chrome-64 -o graded.jpg");
    println!("  filmic preset export chrome-64 -o chrome-64.filmic");
    println!("  filmic preset info chrome-64");
    println!("{BOX_DIVIDER}");
}

/// Displays detailed sensitometric and color characteristics for a preset.
///
/// # Errors
///
/// Returns an error message if the preset name cannot be resolved.
pub fn show_preset_info(name: &str) -> Result<(), String> {
    let p = resolve_preset_by_query(name)?;
    println!("{BOX_DIVIDER}");
    println!("Stock:        {} [{}]", p.name, p.code);
    println!("Slug:         {}", p.slug);
    println!("Tagline:      {}", p.tagline);
    println!("Explanation:  {}", p.explanation());
    println!("Category:     {}", format_preset_category(p.category));
    println!("Native ISO:   {}", p.iso_native);
    println!("Accent Color: #{:06X}", p.accent_hex);
    if let Some(lut) = &p.lut_asset_name {
        println!("3D LUT Asset: {lut}");
    }
    println!("Characteristics:\n  {}", p.characteristic_summary);
    println!("{BOX_DIVIDER}");
    println!("Recipe Parameters:\n{}", p.recipe.parameter_summary());
    println!("{BOX_DIVIDER}");
    Ok(())
}

/// Exports a built-in canonical film preset to a standalone `.filmic` document.
///
/// # Errors
///
/// Returns an error message if the preset name cannot be resolved or saving to disk fails.
pub fn export_preset(name: &str, output: Option<&Path>) -> Result<(), String> {
    let p = resolve_preset_by_query(name)?;
    let out_path = match output {
        Some(path) => PathBuf::from(FilmRecipe::ensure_filmic_extension(&path.to_string_lossy())),
        None => PathBuf::from(format!(
            "{}{}",
            p.slug,
            crate::recipe::FILMIC_FILE_EXTENSION
        )),
    };
    let path_str = out_path.to_string_lossy();
    p.recipe.save_to_file(&path_str).map_err(|e| {
        format!(
            "Failed to export preset to '{path_str}': {}",
            crate::cli::sanitize_error(e)
        )
    })?;
    println!("✓ Exported preset '{}' to {}", p.name, out_path.display());
    Ok(())
}
