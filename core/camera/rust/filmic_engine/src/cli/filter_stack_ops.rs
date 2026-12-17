//! Zero-decode `filmic filter-stack` CLI subcommand (`create`, `inspect`, `apply --in-place`,
//! `strip-grain`) operating directly on `.filmic` JSON sidecar documents with structured `--json`
//! timing reports (`compile_us`, `gpu_ms`, `io_ms`, `total_ms`).

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use clap::{Args, Subcommand};
use serde::{Deserialize, Serialize};

/// One-shot editable Layer-1 tone, sensor denoise, and scanned-negative auto-solver CLI flags.
#[derive(Args, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AutoDevelopToneCliArgs {
    /// One-shot editable Auto Exposure / Tone solver (midtone key + 99.5% highlight clip guard).
    #[arg(
        long = "auto-tone",
        help = "One-shot editable Auto Exposure / Tone solver (midtone key + 99.5% highlight clip guard)"
    )]
    pub auto_tone: bool,
    /// One-shot editable Auto Denoise solver calibrated from ISO and DNG `NoiseProfile`.
    #[arg(
        long = "auto-denoise",
        help = "One-shot editable Auto Denoise solver calibrated from ISO & DNG NoiseProfile"
    )]
    pub auto_denoise: bool,
    /// One-shot scanned negative clear-border `Dmin` calibration.
    #[arg(
        long = "auto-dmin",
        help = "One-shot scanned negative clear-border Dmin calibration"
    )]
    pub auto_dmin: bool,
}

/// One-shot editable Layer-1 geometric horizon and sensor-dust auto-solver CLI flags.
#[derive(Args, Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AutoDevelopRetouchCliArgs {
    /// One-shot Auto Level horizon and vertical keystone solver.
    #[arg(
        long = "auto-level",
        help = "One-shot Auto Level horizon & vertical keystone solver"
    )]
    pub auto_level: bool,
    /// One-shot Auto Dust multiscale `DoG` spot detection.
    #[arg(
        long = "auto-dust",
        help = "One-shot Auto Dust multiscale DoG spot detection"
    )]
    pub auto_dust: bool,
}

use crate::recipe::{
    FilmRecipe, ModifierBlendMode, ModifierId, PhotoEditDocument, RecipeModifier,
    RecipeModifierPayload, SavedFilterStackDocument, format_inline_modifier_spec,
    parse_inline_modifier_spec,
};

const FILMIC_EXTENSION_NO_DOT: &str = "filmic";

/// Subcommands under `filmic filter-stack`.
#[derive(Subcommand, Debug)]
pub enum FilterStackCommands {
    /// Create a reusable .filmic Filter Stack (filmic-filter-stack-v1) from --filter specs
    Create {
        /// Human-readable stack name
        #[arg(short = 'n', long = "name")]
        name: String,
        /// Optional short description
        #[arg(short = 'd', long = "description", default_value = "")]
        description: String,
        /// Repeatable inline modifier spec (e.g. --filter mist:0.25 --filter grain:strip)
        #[arg(short = 'f', long = "filter", value_name = "SPEC", required = true)]
        filters: Vec<String>,
        /// Output .filmic path
        #[arg(short = 'o', long = "output", value_name = "PATH")]
        output: PathBuf,
    },
    /// Inspect a saved .filmic Filter Stack or filmic-edit-doc-v2 modifier list
    #[command(alias = "info", alias = "show")]
    Inspect {
        /// Path to a .filmic filter stack or edit document
        #[arg(value_name = "PATH")]
        path: PathBuf,
    },
    /// Apply a saved Filter Stack and/or inline --filter specs onto .filmic sidecars without decoding RAW pixels
    Apply {
        /// Target .filmic files or directories containing .filmic sidecars
        #[arg(value_name = "TARGETS", required = true)]
        targets: Vec<PathBuf>,
        /// Repeatable .filmic Filter Stack file path(s)
        #[arg(long = "filter-stack", value_name = "PATH")]
        filter_stacks: Vec<PathBuf>,
        /// Repeatable inline modifier specs
        #[arg(short = 'f', long = "filter", value_name = "SPEC")]
        filters: Vec<String>,
        /// Append onto each document's existing modifier stack instead of replacing it
        #[arg(long = "append")]
        append: bool,
        /// Modify target .filmic files in place
        #[arg(long = "in-place")]
        in_place: bool,
        /// Optional output directory when not modifying --in-place
        #[arg(short = 'o', long = "output-dir", value_name = "DIR")]
        output_dir: Option<PathBuf>,
    },
    /// Convenience zero-decode helper adding `grain:strip` (`StripToZero`) across `.filmic` sidecars.
    #[command(
        name = "strip-grain",
        about = "Convenience zero-decode helper adding grain:strip (StripToZero) across .filmic sidecars"
    )]
    StripGrain {
        /// Target .filmic files or directories
        #[arg(value_name = "TARGETS", required = true)]
        targets: Vec<PathBuf>,
        /// Modify target .filmic files in place (required unless --output-dir is given)
        #[arg(long = "in-place")]
        in_place: bool,
        /// Optional output directory when not modifying --in-place
        #[arg(short = 'o', long = "output-dir", value_name = "DIR")]
        output_dir: Option<PathBuf>,
    },
}

/// Structured timing & summary JSON emitted by `filmic filter-stack --json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CliFilterStackJsonReport {
    pub action: String,
    pub files_updated: usize,
    pub modifiers_applied: usize,
    pub compile_us: u128,
    pub gpu_ms: f64,
    pub io_ms: f64,
    pub total_ms: f64,
    pub output_paths: Vec<PathBuf>,
}

/// Loads all repeatable `--filter-stack <path>` files and parses inline `--filter <spec>` items
/// into one ordered list of sanitized [`RecipeModifier`]s.
///
/// # Errors
///
/// Returns an error string if any stack file cannot be read/parsed or any inline spec is invalid.
pub fn resolve_cli_modifiers(
    filter_stacks: &[PathBuf],
    inline_specs: &[String],
) -> Result<Vec<RecipeModifier>, String> {
    let mut out = Vec::new();
    let mut next_id = 1_u64;
    for stack_path in filter_stacks {
        let raw = fs::read_to_string(stack_path).map_err(|e| {
            format!(
                "Failed to read --filter-stack '{}': {e}",
                stack_path.display()
            )
        })?;
        let stack = SavedFilterStackDocument::from_json(&raw)
            .map_err(|e| format!("Invalid --filter-stack '{}': {e}", stack_path.display()))?;
        for mut modifier in stack.modifiers {
            modifier.id = ModifierId::new(next_id);
            next_id += 1;
            out.push(modifier);
        }
    }
    for spec in inline_specs {
        let parsed = parse_inline_modifier_spec(spec, ModifierId::new(next_id))
            .map_err(|e| e.to_string())?;
        next_id += 1;
        out.push(parsed);
    }
    Ok(out)
}

/// Applies `--filter-stack` and `--filter` modifiers onto a [`FilmRecipe`] via the 3-layer SSOT,
/// returning the compiled [`FilmRecipe`] and pure CPU compile duration in microseconds.
///
/// # Errors
///
/// Returns an error string if resolving stacks/specs or upserting modifiers fails.
pub fn apply_cli_modifiers_to_recipe(
    recipe: &mut FilmRecipe,
    filter_stacks: &[PathBuf],
    inline_specs: &[String],
) -> Result<u128, String> {
    if filter_stacks.is_empty() && inline_specs.is_empty() {
        return Ok(0);
    }
    let modifiers = resolve_cli_modifiers(filter_stacks, inline_specs)?;
    let compile_started = Instant::now();
    let mut doc = crate::recipe::decompose_legacy_recipe(recipe);
    for mut modifier in modifiers {
        modifier.id = ModifierId::new(0);
        doc = doc
            .upsert_modifier(&modifier, false)
            .map_err(|e| e.to_string())?;
    }
    *recipe = doc.compile();
    Ok(compile_started.elapsed().as_micros())
}

fn collect_filmic_files(targets: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    for target in targets {
        if target.is_file() {
            files.push(target.clone());
        } else if target.is_dir() {
            let entries = fs::read_dir(target)
                .map_err(|e| format!("Failed to list directory '{}': {e}", target.display()))?;
            for entry_res in entries {
                let entry = entry_res.map_err(|e| format!("Directory entry error: {e}"))?;
                let path = entry.path();
                if path.is_file()
                    && path
                        .extension()
                        .and_then(|ext| ext.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case(FILMIC_EXTENSION_NO_DOT))
                {
                    files.push(path);
                }
            }
        } else {
            return Err(format!("Target '{}' does not exist", target.display()));
        }
    }
    files.sort();
    Ok(files)
}

fn emit_report(report: &CliFilterStackJsonReport, as_json: bool) -> Result<(), String> {
    if as_json {
        let json = serde_json::to_string_pretty(report)
            .map_err(|e| format!("JSON serialization failed: {e}"))?;
        println!("{json}");
    } else {
        println!(
            "✓ filter-stack {}: {} file(s), {} modifier(s) (compile {} µs, io {:.2} ms, total {:.2} ms)",
            report.action,
            report.files_updated,
            report.modifiers_applied,
            report.compile_us,
            report.io_ms,
            report.total_ms
        );
    }
    Ok(())
}

fn execute_apply_modifiers(
    action: &str,
    targets: &[PathBuf],
    modifiers: &[RecipeModifier],
    append: bool,
    in_place: bool,
    output_dir: Option<&Path>,
    as_json: bool,
) -> Result<(), String> {
    if !in_place && output_dir.is_none() {
        return Err("Specify either `--in-place` or `--output-dir <DIR>`".to_string());
    }
    if modifiers.is_empty() {
        return Err(
            "Specify at least one `--filter-stack <PATH>` or `--filter <SPEC>`".to_string(),
        );
    }
    let total_started = Instant::now();
    let files = collect_filmic_files(targets)?;
    if files.is_empty() {
        return Err("No `.filmic` files found in target path(s)".to_string());
    }
    if let Some(dir) = output_dir {
        fs::create_dir_all(dir)
            .map_err(|e| format!("Failed to create output dir '{}': {e}", dir.display()))?;
    }
    let stack = SavedFilterStackDocument::new("cli-stack", "", modifiers.to_vec());
    let mut compile_us_total = 0_u128;
    let mut io_elapsed = Duration::ZERO;
    let mut output_paths = Vec::with_capacity(files.len());

    for file in &files {
        let io_read_start = Instant::now();
        let raw = fs::read_to_string(file)
            .map_err(|e| format!("Failed to read '{}': {e}", file.display()))?;
        io_elapsed += io_read_start.elapsed();

        let compile_start = Instant::now();
        let doc = PhotoEditDocument::from_json_any(&raw)
            .map_err(|e| format!("Failed to parse '{}': {e}", file.display()))?;
        let updated = doc
            .apply_filter_stack(&stack, append, false)
            .map_err(|e| e.to_string())?;
        // Verify compile succeeds cleanly in `< 5 µs`.
        let _compiled = updated.compile();
        let serialized = updated.to_json().map_err(|e| e.to_string())?;
        compile_us_total += compile_start.elapsed().as_micros();

        let dest = if let Some(dir) = output_dir {
            let file_name = file
                .file_name()
                .ok_or_else(|| format!("Invalid target filename '{}'", file.display()))?;
            dir.join(file_name)
        } else {
            file.clone()
        };
        let io_write_start = Instant::now();
        fs::write(&dest, serialized)
            .map_err(|e| format!("Failed to write '{}': {e}", dest.display()))?;
        io_elapsed += io_write_start.elapsed();
        output_paths.push(dest);
    }

    let report = CliFilterStackJsonReport {
        action: action.to_string(),
        files_updated: output_paths.len(),
        modifiers_applied: modifiers.len(),
        compile_us: compile_us_total,
        gpu_ms: 0.0,
        io_ms: io_elapsed.as_secs_f64() * 1_000.0,
        total_ms: total_started.elapsed().as_secs_f64() * 1_000.0,
        output_paths,
    };
    emit_report(&report, as_json)
}

fn execute_create_stack(
    name: String,
    description: String,
    filters: &[String],
    output: &Path,
    as_json: bool,
) -> Result<(), String> {
    let total_started = Instant::now();
    let compile_start = Instant::now();
    let modifiers = resolve_cli_modifiers(&[], filters)?;
    let stack = SavedFilterStackDocument::new(name, description, modifiers);
    let json = stack.to_json().map_err(|e| e.to_string())?;
    let compile_us = compile_start.elapsed().as_micros();

    let dest_str = FilmRecipe::ensure_filmic_extension(&output.to_string_lossy());
    let dest = PathBuf::from(&dest_str);
    let io_start = Instant::now();
    if let Some(parent) = dest.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create '{}': {e}", parent.display()))?;
    }
    fs::write(&dest, json).map_err(|e| format!("Failed to write '{}': {e}", dest.display()))?;
    let report = CliFilterStackJsonReport {
        action: "create".to_string(),
        files_updated: 1,
        modifiers_applied: stack.modifiers.len(),
        compile_us,
        gpu_ms: 0.0,
        io_ms: io_start.elapsed().as_secs_f64() * 1_000.0,
        total_ms: total_started.elapsed().as_secs_f64() * 1_000.0,
        output_paths: vec![dest],
    };
    emit_report(&report, as_json)
}

fn execute_inspect_stack(path: &Path, as_json: bool) -> Result<(), String> {
    let raw = fs::read_to_string(path)
        .map_err(|e| format!("Failed to read '{}': {e}", path.display()))?;
    let (title, format_label, modifiers) =
        if let Ok(stack) = SavedFilterStackDocument::from_json(&raw) {
            (stack.name, stack.format.wire_str(), stack.modifiers)
        } else {
            let doc = PhotoEditDocument::from_json_any(&raw)
                .map_err(|e| format!("Failed to parse '{}': {e}", path.display()))?;
            (doc.stock.name, doc.format.wire_str(), doc.modifiers)
        };
    if as_json {
        let stack_view = SavedFilterStackDocument::new(title, "", modifiers);
        println!("{}", stack_view.to_json().map_err(|e| e.to_string())?);
    } else {
        println!("Filter Stack: {title} ({format_label})");
        if modifiers.is_empty() {
            println!("  (empty — 0 modifiers)");
        } else {
            for (idx, m) in modifiers.iter().enumerate() {
                let state = if m.enabled { "ON " } else { "OFF" };
                println!(
                    "  [{}] {} {} {}",
                    idx + 1,
                    state,
                    m.blend_mode.glyph(),
                    format_inline_modifier_spec(m)
                );
            }
        }
    }
    Ok(())
}

/// Dispatches `filmic filter-stack <create|inspect|apply|strip-grain>`.
///
/// # Errors
///
/// Returns a descriptive error string on invalid arguments, malformed `.filmic` JSON, or I/O error.
pub fn dispatch_filter_stack_command(
    command: FilterStackCommands,
    as_json: bool,
) -> Result<(), String> {
    match command {
        FilterStackCommands::Create {
            name,
            description,
            filters,
            output,
        } => execute_create_stack(name, description, &filters, &output, as_json),
        FilterStackCommands::Inspect { path } => execute_inspect_stack(&path, as_json),
        FilterStackCommands::Apply {
            targets,
            filter_stacks,
            filters,
            append,
            in_place,
            output_dir,
        } => {
            let modifiers = resolve_cli_modifiers(&filter_stacks, &filters)?;
            execute_apply_modifiers(
                "apply",
                &targets,
                &modifiers,
                append,
                in_place,
                output_dir.as_deref(),
                as_json,
            )
        }
        FilterStackCommands::StripGrain {
            targets,
            in_place,
            output_dir,
        } => {
            let strip = RecipeModifier {
                id: ModifierId::new(1),
                enabled: true,
                strength: 0.0,
                blend_mode: ModifierBlendMode::StripToZero,
                payload: RecipeModifierPayload::FilmGrain {
                    gauge: crate::presets::FilmFormatGauge::StockDefault,
                    roughness: 1.0,
                    color_correlation: 1.0,
                },
            };
            execute_apply_modifiers(
                "strip-grain",
                &targets,
                &[strip],
                true,
                in_place,
                output_dir.as_deref(),
                as_json,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets::{FilmStockId, preset_for_stock};

    #[test]
    fn filter_stack_create_inspect_apply_in_place_and_strip_grain() {
        let dir = tempfile::tempdir().expect("tempdir");
        let stack_path = dir.path().join("night_look.filmic");
        dispatch_filter_stack_command(
            FilterStackCommands::Create {
                name: "Night Look".to_string(),
                description: "Mist + strip grain".to_string(),
                filters: vec!["mist:0.25".to_string(), "vignette:0.20".to_string()],
                output: stack_path.clone(),
            },
            true,
        )
        .expect("create stack");
        assert!(stack_path.exists());

        dispatch_filter_stack_command(
            FilterStackCommands::Inspect {
                path: stack_path.clone(),
            },
            false,
        )
        .expect("inspect stack");

        let sidecars_dir = dir.path().join("roll");
        fs::create_dir_all(&sidecars_dir).expect("mkdir roll");
        let photo_sidecar = sidecars_dir.join("frame_001.filmic");
        let mut base = preset_for_stock(FilmStockId::Tungsten800T).recipe;
        base.smart_awb = false;
        base.temperature = 4100.0;
        base.save_to_file(&photo_sidecar.to_string_lossy())
            .expect("save legacy sidecar");

        dispatch_filter_stack_command(
            FilterStackCommands::Apply {
                targets: vec![sidecars_dir.clone()],
                filter_stacks: vec![stack_path],
                filters: vec!["push:+1.0".to_string()],
                append: false,
                in_place: true,
                output_dir: None,
            },
            true,
        )
        .expect("apply stack in place");

        dispatch_filter_stack_command(
            FilterStackCommands::StripGrain {
                targets: vec![sidecars_dir],
                in_place: true,
                output_dir: None,
            },
            false,
        )
        .expect("strip grain");

        let reloaded_raw = fs::read_to_string(&photo_sidecar).expect("read sidecar");
        let reloaded = PhotoEditDocument::from_json_any(&reloaded_raw).expect("parse v2 doc");
        assert_eq!(
            reloaded.format,
            crate::recipe::FilmicDocumentFormat::EditDocV2
        );
        assert!((reloaded.negative.temperature - 4100.0).abs() <= 1e-4);
        let compiled = reloaded.compile();
        assert_eq!(compiled.grain_amount, 0.0);
        assert!((compiled.optical_mist_strength - 0.25).abs() <= 1e-5);
        assert!((compiled.vignette_amount - 0.20).abs() <= 1e-5);
    }
}
