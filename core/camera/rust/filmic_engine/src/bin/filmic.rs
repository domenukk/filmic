//! `filmic` — Cinema Film Simulation & RAW Darkroom Studio CLI.
//!
//! Uses the same Vulkan/MoltenVK/WGPU compute shaders and color science as the
//! mobile camera app, guaranteeing 100% pixel-identical output.
//!
//! Supports developing DNG/RAW and JPEG captures, inspecting and validating `.filmic`
//! recipes, exporting canonical built-in presets, analyzing real-time frame scopes,
//! and verifying 3D `.cube` LUTs.

use std::{
    borrow::Cow,
    fs,
    path::{Path, PathBuf},
    process::ExitCode,
};

use clap::{Parser, Subcommand};
use filmic_engine::{
    constants::{BYTES_PER_KIB_F64, JPEG_SOI_MARKER},
    pipeline::{self, RgbBuffer},
    presets::{CubeLut3D, FilmStockPreset, all_film_stock_presets},
    recipe::{FilmRecipe, sanitize_recipe},
    scopes::{AwbAlgorithm, compute_awb_telemetry, compute_frame_scopes},
};

const DEFAULT_OUTPUT_JPEG: &str = "output.jpg";
const DEFAULT_QUALITY: u8 = 95;
const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Apply Filmic cinema film simulations to DNG or JPEG images, inspect `.filmic` recipes,
/// or export canonical film presets.
#[derive(Parser, Debug)]
#[command(
    name = "filmic",
    version,
    about = "Filmic — Cinema Film Simulation & RAW Darkroom Studio CLI"
)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,

    /// Input image file (DNG or JPEG) for shorthand processing
    #[arg(value_name = "INPUT")]
    input: Option<PathBuf>,

    /// Output JPEG path
    #[arg(short, long, default_value = DEFAULT_OUTPUT_JPEG)]
    output: PathBuf,

    /// Path to a .filmic recipe file (or legacy JSON)
    #[arg(short, long)]
    recipe: Option<PathBuf>,

    /// Use a built-in film stock preset (by slug, code like 'KOD-64', or name)
    #[arg(short, long)]
    preset: Option<String>,

    /// JPEG output quality (1-100)
    #[arg(short, long, default_value_t = DEFAULT_QUALITY)]
    quality: u8,

    /// List available built-in film presets
    #[arg(long)]
    list_presets: bool,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Develop a DNG or JPEG image using GPU pipeline and a film stock recipe
    Develop {
        /// Input image file (DNG or JPEG)
        input: PathBuf,
        /// Output JPEG path
        #[arg(short, long, default_value = DEFAULT_OUTPUT_JPEG)]
        output: PathBuf,
        /// Use a built-in film stock preset (slug, code, or name)
        #[arg(short, long)]
        preset: Option<String>,
        /// Path to a .filmic recipe file
        #[arg(short, long)]
        recipe: Option<PathBuf>,
        /// JPEG output quality (1-100)
        #[arg(short, long, default_value_t = DEFAULT_QUALITY)]
        quality: u8,
    },
    /// Manage and inspect built-in canonical film stock presets
    Preset {
        #[command(subcommand)]
        command: PresetCommands,
    },
    /// Inspect, validate, and format .filmic recipe documents
    Recipe {
        #[command(subcommand)]
        command: RecipeCommands,
    },
    /// Inspect and validate Adobe/Iridas .cube 3D Lookup Tables
    Lut {
        #[command(subcommand)]
        command: LutCommands,
    },
    /// Compute real-time frame scopes (histogram, IRE waveform, focus, AWB) from an image
    Scopes {
        /// Input image file (DNG or JPEG)
        input: PathBuf,
    },
}

#[derive(Subcommand, Debug)]
enum PresetCommands {
    /// List all 10 canonical built-in film stock presets
    List,
    /// Display detailed characteristics and parameters for a preset
    Info {
        /// Preset identifier (slug, code like 'KOD-64', or name like 'Kodachrome 64')
        name: String,
    },
    /// Export a canonical built-in preset to a .filmic recipe file
    Export {
        /// Preset identifier (slug, code like 'KOD-64', or name)
        name: String,
        /// Output file path (defaults to <slug>.filmic)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
enum RecipeCommands {
    /// Inspect all 51 parameters of a .filmic recipe document
    Inspect {
        /// Path to the .filmic recipe file
        path: PathBuf,
    },
    /// Validate syntax and physical parameter bounds of a .filmic recipe document
    Validate {
        /// Path to the .filmic recipe file
        path: PathBuf,
    },
    /// Re-format and canonicalize a recipe file to pretty filmic-recipe-v1 format
    Format {
        /// Path to the .filmic recipe file
        path: PathBuf,
        /// Optional output file path (defaults to in-place formatting)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
}

#[derive(Subcommand, Debug)]
enum LutCommands {
    /// Inspect a 3D .cube LUT file (title, dimensions, lattice points, domain)
    Info {
        /// Path to the .cube LUT file
        path: PathBuf,
    },
}

// ── Preset Resolution ──────────────────────────────────────────────────────

fn resolve_preset_by_query(query: &str) -> Result<FilmStockPreset, String> {
    let trimmed = query.trim();
    let lower = trimmed.to_lowercase();
    let normalized = lower.replace(['_', ' '], "-");
    let all = all_film_stock_presets();
    for p in all {
        if p.slug == normalized
            || p.code.to_lowercase() == lower
            || p.name.to_lowercase() == lower
            || p.name.to_lowercase().replace(['_', ' '], "-") == normalized
            || (p.slug == "chrome-64"
                && (normalized == "kodachrome-64"
                    || normalized == "kodachrome"
                    || lower == "kod-64"))
            || (p.slug == "golden-200"
                && (normalized == "gold-200" || normalized == "gold" || lower == "gld-200"))
            || (p.slug == "tungsten-800t"
                && (normalized == "cinestill-800t"
                    || normalized == "cinestill"
                    || lower == "cs-800"))
        {
            return Ok(p);
        }
    }
    let available: Vec<String> = all_film_stock_presets()
        .iter()
        .map(|p| format!("{:<16} [{:<7}] {}", p.slug, p.code, p.name))
        .collect();
    Err(format!(
        "Unknown preset '{query}'. Available presets:\n  {}",
        available.join("\n  ")
    ))
}

fn resolve_recipe(
    preset_opt: Option<&str>,
    recipe_path_opt: Option<&PathBuf>,
) -> Result<FilmRecipe, String> {
    if let Some(preset_name) = preset_opt {
        let preset = resolve_preset_by_query(preset_name)?;
        eprintln!("Using canonical preset: {} [{}]", preset.name, preset.code);
        return Ok(preset.recipe);
    }

    if let Some(recipe_path) = recipe_path_opt {
        let path_str = recipe_path.to_string_lossy();
        let loaded = FilmRecipe::load_from_file(&path_str)
            .map_err(|e| format!("Failed to load recipe '{path_str}': {e}"))?;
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

fn list_presets() {
    println!("Filmic Canonical Built-in Film Stocks (10 Stocks):\n");
    for p in all_film_stock_presets() {
        println!(
            "  {:<16} [{:<7}] ISO {:<5} {:<18} — {}",
            p.slug,
            p.code,
            p.iso_native,
            format!("{:?}", p.category),
            p.tagline
        );
    }
    println!("\nUsage:");
    println!("  filmic develop photo.dng --preset kodachrome-64 -o graded.jpg");
    println!("  filmic preset export kodachrome-64 -o kodachrome-64.filmic");
    println!("  filmic preset info kodachrome-64");
}

fn show_preset_info(name: &str) -> Result<(), String> {
    let p = resolve_preset_by_query(name)?;
    println!("────────────────────────────────────────────────────────────────");
    println!("Stock:        {} [{}]", p.name, p.code);
    println!("Slug:         {}", p.slug);
    println!("Tagline:      {}", p.tagline);
    println!("Category:     {:?}", p.category);
    println!("Native ISO:   {}", p.iso_native);
    println!("Accent Color: #{:06X}", p.accent_hex);
    if let Some(lut) = &p.lut_asset_name {
        println!("3D LUT Asset: {lut}");
    }
    println!("Characteristics:\n  {}", p.characteristic_summary);
    println!("────────────────────────────────────────────────────────────────");
    println!("Recipe Parameters:\n{}", p.recipe.parameter_summary());
    println!("────────────────────────────────────────────────────────────────");
    Ok(())
}

fn export_preset(name: &str, output: Option<&PathBuf>) -> Result<(), String> {
    let p = resolve_preset_by_query(name)?;
    let out_path = match output {
        Some(path) => path.clone(),
        None => PathBuf::from(p.recipe.filmic_filename()),
    };
    let path_str = out_path.to_string_lossy();
    p.recipe
        .save_to_file(&path_str)
        .map_err(|e| format!("Failed to export preset to '{path_str}': {e}"))?;
    println!("✓ Exported preset '{}' to {}", p.name, out_path.display());
    Ok(())
}

// ── Recipe Operations ──────────────────────────────────────────────────────

fn inspect_recipe(path: &Path) -> Result<(), String> {
    let path_str = path.to_string_lossy();
    let recipe = FilmRecipe::load_from_file(&path_str)
        .map_err(|e| format!("Failed to read recipe file '{path_str}': {e}"))?;
    println!("────────────────────────────────────────────────────────────────");
    println!("Inspecting .filmic Recipe File: {}", path.display());
    println!("────────────────────────────────────────────────────────────────");
    println!("{}", recipe.parameter_summary());
    println!("────────────────────────────────────────────────────────────────");
    let warnings = recipe.validate_parameters();
    if warnings.is_empty() {
        println!("Status: Valid (all parameters within physical bounds)");
    } else {
        println!("Status: {} parameter warning(s):", warnings.len());
        for w in warnings {
            println!("  ⚠ {w}");
        }
    }
    Ok(())
}

fn validate_recipe(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read file '{}': {e}", path.display()))?;
    let recipe = FilmRecipe::from_json(&text)
        .map_err(|e| format!("Invalid recipe JSON in '{}': {e}", path.display()))?;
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
        Err("Recipe validation encountered warnings".to_string())
    }
}

fn format_recipe(path: &Path, output: Option<&PathBuf>) -> Result<(), String> {
    let path_str = path.to_string_lossy();
    let recipe = FilmRecipe::load_from_file(&path_str)
        .map_err(|e| format!("Failed to read recipe file '{path_str}': {e}"))?;
    let sanitized = sanitize_recipe(recipe);
    let target = output.unwrap_or(&path.to_path_buf()).clone();
    let target_str = target.to_string_lossy();
    sanitized
        .save_to_file(&target_str)
        .map_err(|e| format!("Failed to write formatted recipe to '{target_str}': {e}"))?;
    println!("✓ Formatted recipe written to {}", target.display());
    Ok(())
}

// ── 3D LUT Inspection ──────────────────────────────────────────────────────

fn inspect_lut(path: &Path) -> Result<(), String> {
    let text = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read LUT file '{}': {e}", path.display()))?;
    let lut = CubeLut3D::parse(&text)
        .map_err(|e| format!("Failed to parse .cube LUT '{}': {e}", path.display()))?;
    println!("────────────────────────────────────────────────────────────────");
    println!("3D .cube Lookup Table: {}", path.display());
    println!("────────────────────────────────────────────────────────────────");
    println!(
        "Title:          {}",
        lut.title.as_deref().unwrap_or("Untitled")
    );
    println!(
        "Dimension:      {}³ ({} lattice points)",
        lut.dimension,
        lut.dimension.pow(3)
    );
    println!(
        "Domain Min:     [{:.3}, {:.3}, {:.3}]",
        lut.domain_min[0], lut.domain_min[1], lut.domain_min[2]
    );
    println!(
        "Domain Max:     [{:.3}, {:.3}, {:.3}]",
        lut.domain_max[0], lut.domain_max[1], lut.domain_max[2]
    );
    let center_sample = lut.sample_tetrahedral([0.5, 0.5, 0.5]);
    println!(
        "Midpoint RGB:   [{:.4}, {:.4}, {:.4}]",
        center_sample[0], center_sample[1], center_sample[2]
    );
    println!("────────────────────────────────────────────────────────────────");
    Ok(())
}

// ── Image Scopes Analysis ──────────────────────────────────────────────────

fn analyze_scopes(path: &Path) -> Result<(), String> {
    let input = load_input(path)?;
    let (rgb_bytes, w, h) = match input {
        InputImage::Jpeg {
            rgb_pixels,
            width,
            height,
        } => (rgb_pixels, width, height),
        InputImage::Dng {
            file_bytes,
            width,
            height,
        } => {
            let mut rgb_buf = RgbBuffer::try_new_rgb(width, height)
                .map_err(|e| format!("Buffer allocation failed: {e}"))?;
            let demosaiced_cow =
                pipeline::raw::demosaic_raw(&file_bytes, width, height, &mut rgb_buf)
                    .map_err(|e| format!("RAW demosaic failed: {e}"))?;
            let pixels = match demosaiced_cow {
                Cow::Borrowed(b) => b.to_vec(),
                Cow::Owned(b) => b,
            };
            (pixels, width, height)
        }
    };

    let scopes = compute_frame_scopes(&rgb_bytes, w, h, AwbAlgorithm::GrayWorld)
        .map_err(|e| format!("Frame scopes computation failed: {e}"))?;
    let awb_gray = compute_awb_telemetry(&rgb_bytes, w, AwbAlgorithm::GrayWorld);
    let awb_patch = compute_awb_telemetry(&rgb_bytes, w, AwbAlgorithm::WhitePatch);

    println!("────────────────────────────────────────────────────────────────");
    println!("Frame Scopes Analysis: {} ({}×{})", path.display(), w, h);
    println!("────────────────────────────────────────────────────────────────");
    println!("Focus Sharpness Score: {:.1}", scopes.focus_sharpness_score);
    println!(
        "Dynamic Range:         {:.1} EV stops",
        scopes.dynamic_range_stops
    );
    println!("Mean Scene Luma:       {:.1} IRE", scopes.mean_luma_ire);
    println!(
        "Shadow Crush (<2%):    {:.2}%",
        scopes.shadow_clipping_ratio * 100.0
    );
    println!(
        "Highlight Clip (>98%): {:.2}%",
        scopes.highlight_clipping_ratio * 100.0
    );
    println!(
        "AWB (Gray-World):      {:.0}K (Tint: {:+.1}) | Gains [R:{:.2}, G:{:.2}, B:{:.2}]",
        awb_gray.estimated_temperature_k,
        awb_gray.estimated_tint,
        awb_gray.r_gain,
        awb_gray.g_gain,
        awb_gray.b_gain
    );
    println!(
        "AWB (White-Patch):     {:.0}K (Tint: {:+.1}) | Gains [R:{:.2}, G:{:.2}, B:{:.2}]",
        awb_patch.estimated_temperature_k,
        awb_patch.estimated_tint,
        awb_patch.r_gain,
        awb_patch.g_gain,
        awb_patch.b_gain
    );
    println!("────────────────────────────────────────────────────────────────");
    Ok(())
}

// ── Input Detection ────────────────────────────────────────────────────────

enum InputImage {
    /// Raw DNG/Bayer data: raw file bytes and decoded dimensions.
    Dng {
        file_bytes: Vec<u8>,
        width: u32,
        height: u32,
    },
    /// Already-decoded RGB pixels from a JPEG.
    Jpeg {
        rgb_pixels: Vec<u8>,
        width: u32,
        height: u32,
    },
}

fn load_input(path: &Path) -> Result<InputImage, String> {
    let file_bytes =
        fs::read(path).map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;

    // Check for JPEG SOI marker
    if file_bytes.starts_with(&JPEG_SOI_MARKER) {
        eprintln!("Detected JPEG input");
        let img = image::load_from_memory(&file_bytes)
            .map_err(|e| format!("Failed to decode JPEG: {e}"))?;
        let rgb = img.to_rgb8();
        let (w, h) = (rgb.width(), rgb.height());
        return Ok(InputImage::Jpeg {
            rgb_pixels: rgb.into_raw(),
            width: w,
            height: h,
        });
    }

    // Check for PNG header
    if file_bytes.starts_with(&PNG_MAGIC) {
        eprintln!("Detected PNG input");
        let img = image::load_from_memory(&file_bytes)
            .map_err(|e| format!("Failed to decode PNG: {e}"))?;
        let rgb = img.to_rgb8();
        let (w, h) = (rgb.width(), rgb.height());
        return Ok(InputImage::Jpeg {
            rgb_pixels: rgb.into_raw(),
            width: w,
            height: h,
        });
    }

    // Try rawloader for DNG/TIFF
    let mut cursor = std::io::Cursor::new(&file_bytes);
    if let Ok(mut raw) = rawloader::decode(&mut cursor) {
        let width = u32::try_from(raw.width).unwrap_or(0);
        let height = u32::try_from(raw.height).unwrap_or(0);
        eprintln!(
            "Detected DNG/RAW input: {width}×{height}, CFA: {}",
            raw.cfa.name
        );
        if let rawloader::RawImageData::Integer(data) = &mut raw.data {
            pipeline::raw::normalize_raw_image(
                raw.width,
                raw.height,
                &raw.cfa,
                &raw.blacklevels,
                &raw.whitelevels,
                data,
            );
            let byte_slice: &[u8] = bytemuck::cast_slice(data);
            return Ok(InputImage::Dng {
                file_bytes: byte_slice.to_vec(),
                width,
                height,
            });
        }
    }

    Err(format!(
        "Unrecognized file format for '{}'. Supported: JPEG, PNG, DNG/RAW",
        path.display()
    ))
}

// ── GPU Processing ─────────────────────────────────────────────────────────

fn process_gpu(input: InputImage, recipe: &FilmRecipe, quality: u8) -> Result<Vec<u8>, String> {
    match input {
        InputImage::Dng {
            file_bytes,
            width,
            height,
        } => {
            eprintln!("Processing DNG via GPU (demosaic → blur → film grade)...");
            pipeline::gpu::gpu_processing(&file_bytes, recipe, width, height, quality)
                .map_err(|e| format!("GPU processing failed: {e}"))
        }
        InputImage::Jpeg {
            rgb_pixels,
            width,
            height,
        } => {
            eprintln!("Processing JPEG via GPU (passthrough → blur → film grade)...");
            pipeline::gpu::gpu_processing(&rgb_pixels, recipe, width, height, quality)
                .map_err(|e| format!("GPU processing failed: {e}"))
        }
    }
}

// ── Command Dispatch ───────────────────────────────────────────────────────

fn execute_develop(
    input_path: &Path,
    output_path: &Path,
    preset_opt: Option<&str>,
    recipe_path_opt: Option<&PathBuf>,
    quality: u8,
) -> Result<(), String> {
    let recipe = resolve_recipe(preset_opt, recipe_path_opt)?;
    let input = load_input(input_path)?;
    let jpeg_bytes = process_gpu(input, &recipe, quality)?;

    fs::write(output_path, &jpeg_bytes)
        .map_err(|e| format!("Failed to write '{}': {e}", output_path.display()))?;

    // SAFETY-OF-CAST: File sizes fit within f64 53-bit mantissa precision.
    #[expect(
        clippy::cast_precision_loss,
        reason = "File sizes fit within f64 53-bit mantissa precision"
    )]
    let size_kb = jpeg_bytes.len() as f64 / BYTES_PER_KIB_F64;
    eprintln!("✓ Wrote {} ({size_kb:.1} KB)", output_path.display());
    Ok(())
}

fn run() -> Result<(), String> {
    let cli = Cli::parse();

    if cli.list_presets {
        list_presets();
        return Ok(());
    }

    if let Some(cmd) = cli.command {
        return match cmd {
            Commands::Develop {
                input,
                output,
                preset,
                recipe,
                quality,
            } => execute_develop(&input, &output, preset.as_deref(), recipe.as_ref(), quality),
            Commands::Preset { command } => match command {
                PresetCommands::List => {
                    list_presets();
                    Ok(())
                }
                PresetCommands::Info { name } => show_preset_info(&name),
                PresetCommands::Export { name, output } => export_preset(&name, output.as_ref()),
            },
            Commands::Recipe { command } => match command {
                RecipeCommands::Inspect { path } => inspect_recipe(&path),
                RecipeCommands::Validate { path } => validate_recipe(&path),
                RecipeCommands::Format { path, output } => format_recipe(&path, output.as_ref()),
            },
            Commands::Lut { command } => match command {
                LutCommands::Info { path } => inspect_lut(&path),
            },
            Commands::Scopes { input } => analyze_scopes(&input),
        };
    }

    // Top-level shorthand fallback: `filmic photo.dng -o graded.jpg`
    if let Some(input_path) = &cli.input {
        return execute_develop(
            input_path,
            &cli.output,
            cli.preset.as_deref(),
            cli.recipe.as_ref(),
            cli.quality,
        );
    }

    list_presets();
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use filmic_engine::{constants::RGB_CHANNELS, pipeline::RgbBuffer};

    use super::*;

    const TEST_WIDTH: u32 = 16;
    const TEST_HEIGHT: u32 = 16;
    const TEST_QUALITY: u8 = 90;
    const TEST_MID_U16: u16 = 32_768;
    const TEST_MID_U8: u8 = 128;
    const EXPECTED_PRESET_COUNT: usize = 10;

    #[test]
    fn test_cli_presets_and_resolve_recipe() {
        list_presets();
        let all = all_film_stock_presets();
        assert_eq!(all.len(), EXPECTED_PRESET_COUNT);

        for entry in all {
            let by_slug = resolve_preset_by_query(&entry.slug).expect("Slug should resolve");
            assert_eq!(by_slug.id, entry.id);

            let by_code = resolve_preset_by_query(&entry.code).expect("Code should resolve");
            assert_eq!(by_code.id, entry.id);

            let by_name = resolve_preset_by_query(&entry.name).expect("Name should resolve");
            assert_eq!(by_name.id, entry.id);
        }

        let unknown = resolve_preset_by_query("nonexistent_preset");
        assert!(unknown.is_err());

        let default_recipe = resolve_recipe(None, None).expect("Default recipe should resolve");
        assert_eq!(default_recipe.name, FilmRecipe::default().name);

        let preset_recipe =
            resolve_recipe(Some("kodachrome-64"), None).expect("Kodachrome 64 should resolve");
        assert_eq!(preset_recipe.film_stock, "Chrome 64");

        let canonical_recipe =
            resolve_recipe(Some("chrome-64"), None).expect("Chrome 64 should resolve");
        assert_eq!(canonical_recipe.film_stock, "Chrome 64");
    }

    #[test]
    fn test_preset_commands_info_and_export() {
        let tmp_dir = std::env::temp_dir();
        let pid = std::process::id();
        let export_path = tmp_dir.join(format!("filmic_export_test_{pid}.filmic"));

        show_preset_info("chrome-64").expect("show_preset_info should succeed");
        show_preset_info("KR-64").expect("show_preset_info with code should succeed");
        show_preset_info("kodachrome-64").expect("show_preset_info with alias should succeed");
        assert!(show_preset_info("nonexistent").is_err());

        export_preset("chrome-64", Some(&export_path)).expect("export_preset should succeed");
        assert!(export_path.exists());

        inspect_recipe(&export_path).expect("inspect_recipe should succeed");
        validate_recipe(&export_path).expect("validate_recipe should succeed");

        let formatted_path = tmp_dir.join(format!("filmic_formatted_test_{pid}.filmic"));
        format_recipe(&export_path, Some(&formatted_path)).expect("format_recipe should succeed");
        assert!(formatted_path.exists());

        fs::remove_file(&export_path).expect("Clean up export file");
        fs::remove_file(&formatted_path).expect("Clean up formatted file");
    }

    #[test]
    fn test_resolve_recipe_from_file_and_load_process_inputs() {
        let tmp_dir = std::env::temp_dir();
        let pid = std::process::id();
        let recipe_path = tmp_dir.join(format!("filmic_cli_recipe_{pid}.filmic"));
        let bad_recipe_path = tmp_dir.join(format!("filmic_cli_bad_recipe_{pid}.filmic"));
        let dng_path = tmp_dir.join(format!("filmic_cli_test_{pid}.dng"));
        let jpg_path = tmp_dir.join(format!("filmic_cli_test_{pid}.jpg"));
        let txt_path = tmp_dir.join(format!("filmic_cli_test_{pid}.txt"));

        let custom = resolve_preset_by_query("nostalgic-sun")
            .expect("nostalgic-sun should resolve")
            .recipe;
        custom
            .save_to_file(&recipe_path.to_string_lossy())
            .expect("Recipe should save");

        let loaded = resolve_recipe(None, Some(&recipe_path)).expect("Recipe file should load");
        assert_eq!(loaded.name, "Nostalgic Sun");

        assert!(resolve_recipe(None, Some(&bad_recipe_path)).is_err());

        let bayer_u16 = vec![TEST_MID_U16; (TEST_WIDTH * TEST_HEIGHT) as usize];
        let bayer_bytes: &[u8] = bytemuck::cast_slice(&bayer_u16);
        let mut dng_cursor = std::io::Cursor::new(Vec::new());
        pipeline::dng::export_dng(&mut dng_cursor, bayer_bytes, TEST_WIDTH, TEST_HEIGHT)
            .expect("DNG export should succeed");
        fs::write(&dng_path, dng_cursor.into_inner()).expect("Write DNG should succeed");

        let dng_input = load_input(&dng_path).expect("load_input should detect DNG");
        let graded_from_dng = process_gpu(dng_input, &custom, TEST_QUALITY)
            .expect("GPU DNG processing should succeed");
        assert!(graded_from_dng.starts_with(&JPEG_SOI_MARKER));

        // Test analyze_scopes on DNG
        analyze_scopes(&dng_path).expect("analyze_scopes on DNG should succeed");

        let rgb_buf = RgbBuffer {
            width: TEST_WIDTH,
            height: TEST_HEIGHT,
            pixels: vec![TEST_MID_U8; (TEST_WIDTH * TEST_HEIGHT) as usize * RGB_CHANNELS],
        };
        let jpeg_bytes =
            pipeline::encode_jpeg(&rgb_buf, TEST_QUALITY).expect("JPEG encode should succeed");
        fs::write(&jpg_path, &jpeg_bytes).expect("Write JPEG should succeed");

        let jpeg_input = load_input(&jpg_path).expect("load_input should detect JPEG");
        let graded_from_jpeg = process_gpu(jpeg_input, &custom, TEST_QUALITY)
            .expect("GPU JPEG processing should succeed");
        assert!(graded_from_jpeg.starts_with(&JPEG_SOI_MARKER));

        // Test analyze_scopes on JPEG
        analyze_scopes(&jpg_path).expect("analyze_scopes on JPEG should succeed");

        // Test inspect_lut on custom 3D LUT
        let sample_lut = "TITLE \"Test LUT\"\nLUT_3D_SIZE 2\nDOMAIN_MIN 0.0 0.0 0.0\nDOMAIN_MAX 1.0 1.0 1.0\n0.0 0.0 0.0\n1.0 0.0 0.0\n0.0 1.0 0.0\n1.0 1.0 0.0\n0.0 0.0 1.0\n1.0 0.0 1.0\n0.0 1.0 1.0\n1.0 1.0 1.0\n";
        let lut_path = tmp_dir.join(format!("filmic_test_lut_{pid}.cube"));
        fs::write(&lut_path, sample_lut).expect("Write sample LUT should succeed");
        inspect_lut(&lut_path).expect("inspect_lut should succeed");
        fs::remove_file(&lut_path).expect("Clean up LUT file");

        fs::write(&txt_path, b"not an image").expect("Write text file should succeed");
        assert!(load_input(&txt_path).is_err());
        assert!(load_input(&tmp_dir.join("nonexistent_filmic_input.dng")).is_err());

        fs::remove_file(&recipe_path).expect("Clean up recipe file");
        fs::remove_file(&dng_path).expect("Clean up DNG file");
        fs::remove_file(&jpg_path).expect("Clean up JPEG file");
        fs::remove_file(&txt_path).expect("Clean up text file");
    }
}
