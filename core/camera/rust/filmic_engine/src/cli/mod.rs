//! `filmic` CLI engine implementation.
//!
//! Single Source of Truth for subcommands, option parsing, preset resolution, framed/unframed
//! development, and batch pipeline invocation.

pub mod args;
pub mod batch_cli;
pub mod burst_ops;
pub mod calibrate_ops;
pub mod dng_ops;
pub mod emulsion;
pub mod filter_stack_ops;
pub mod hdr_io;
pub mod io;
pub mod lut_ops;
pub mod noise_profile_ops;
pub mod preset_ops;
pub mod recipe_ops;
pub mod scopes_ops;
pub mod video_ops;

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
};

pub use args::{
    BatchOutputFormatArg, CalibrateChartArgs, ChannelIsoArg, Cli, Commands,
    DEFAULT_BATCH_OUTPUT_DIR, DEFAULT_OUTPUT_JPEG, DEFAULT_QUALITY, DehazeModeArg,
    DemosaicMethodArg, DirCouplerModeArg, DngCommands, EmulsionOverrideArgs, FilmGaugeArg,
    FrameAspectArg, FrameCliArgs, FrameStyleArg, GamutWarningArg, GlassFilterArg, HalationModeArg,
    HdrOutputCliArgs, HlreconModeArg, LensCorrectionArg, LutCommands, MAX_INTENSITY, MAX_QUALITY,
    MAX_SOLARIZATION_THRESHOLD, MAX_ZONE_GAMMA, MIN_INTENSITY, MIN_QUALITY,
    MIN_SOLARIZATION_THRESHOLD, MIN_ZONE_GAMMA, MonoContrastFilterArg, NoiseProfileArgs,
    OutputBitDepthArg, PresetCommands, RecipeCommands, SharedDevelopOptions,
    SpectralEmulsionModeArg, TonemapModeArg,
};
pub use batch_cli::{
    BatchCliArgs, execute_batch_cli, execute_batch_cli_with_options, execute_hdr_float_batch_cli,
};
pub use burst_ops::{CliBurstJsonReport, CliDevelopJsonReport, execute_burst_develop};
pub use calibrate_ops::{
    ChartCalibratedPatchRecord, ChartCalibrationInputFile, ChartCalibrationMetrics,
    ChartCalibrationProfileDocument, ChartPatchInput, SPECTRAL_RBF_FORMAT_VERSION,
    calibrate_chart_document, execute_calibrate_chart,
};
#[cfg(not(target_arch = "wasm32"))]
use clap::CommandFactory;
use clap::Parser;
pub use dng_ops::{
    embed_developed_jpeg_metadata, inspect_dng, inspect_dng_with_json, load_custom_lut,
};
pub use emulsion::{
    CliRawDevelopOverrides, apply_emulsion_overrides, parse_bleach_bypass_mode,
    parse_cross_process_mode, parse_darkroom_toner, parse_infrared_mode, parse_solarization_mode,
    resolve_cli_raw_develop_overrides,
};
pub use io::{
    InputImage, SingleDevelopRequest, execute_develop, execute_develop_with_format,
    execute_develop_with_lut, execute_develop_with_options, load_input, process_gpu,
    process_gpu_rgb_f32,
};
pub use lut_ops::{
    LutExportCliRequest, export_lut_configured, export_lut_with_options, inspect_lut, validate_lut,
    validate_lut_with_qa,
};
pub use noise_profile_ops::{
    CliNoiseProfileJsonReport, execute_noise_profile, measure_camera_noise_profile_from_bytes,
};
pub use preset_ops::{
    export_preset, list_presets, resolve_preset_by_query, resolve_recipe, show_preset_info,
};
pub use recipe_ops::{
    RecipeExportFormatArg, diff_recipes, export_recipe_document, extract_recipe,
    extract_recipe_with_options, format_recipe, import_recipe_document, inspect_recipe,
    validate_recipe,
};
pub use scopes_ops::{
    CliAwbTelemetryJson, CliScopesJsonReport, analyze_scopes, analyze_scopes_with_json,
    compute_scopes_report,
};
pub use video_ops::{
    CliVideoDevelopJsonReport, DEFAULT_OUTPUT_VIDEO, DEFAULT_VIDEO_CRF, MAX_VIDEO_CRF,
    VideoCodecArg, VideoCommands, VideoDevelopArgs, VideoLogProfileArg, develop_video_clip,
    execute_video_develop,
};

use crate::{
    capture::photo_frame::cli_framing::{
        execute_framed_batch_summary_with_format, run_framed_single_develop_with_format,
    },
    constants::BYTES_PER_KIB,
    pipeline::batch::{BatchItemReport, BatchOutputFormat},
    presets::FilmStockId,
};

const DECIMAL_BASE: usize = 10;

/// Sanitizes downstream error strings into a clean, single-line message without raw newlines.
#[must_use]
pub fn sanitize_error(err: impl std::fmt::Display) -> String {
    let raw = err.to_string();
    let parts: Vec<&str> = raw
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect();
    if parts.is_empty() {
        "unknown error".to_string()
    } else {
        parts.join(": ")
    }
}

/// Main entrypoint executed by the `filmic` command-line binary.
///
/// # Errors
///
/// Returns an error message if argument parsing, image decoding, pipeline execution,
/// preset resolution, or file output encounters a failure.
pub fn run() -> Result<(), String> {
    let cli = Cli::parse();
    run_parsed_cli(cli)
}

/// Parses an iterator of arguments into [`Cli`] and runs the unified CLI dispatcher.
///
/// # Errors
///
/// Returns a sanitized single-line error message if argument parsing or execution fails.
pub fn run_from_args<I, T>(args: I) -> Result<(), String>
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = Cli::try_parse_from(args).map_err(|e| sanitize_error(e.to_string()))?;
    run_parsed_cli(cli)
}

fn emit_presets_list(as_json: bool) -> Result<(), String> {
    if as_json {
        let items: Vec<burst_ops::CliPresetSummaryJson> = FilmStockId::all()
            .iter()
            .map(|&stock| burst_ops::CliPresetSummaryJson {
                id: stock.id_str(),
                name: stock.display_name(),
                code: stock.short_code(),
            })
            .collect();
        let json = serde_json::to_string_pretty(&items)
            .map_err(|e| format!("JSON serialization failed: {e}"))?;
        println!("{json}");
    } else {
        list_presets();
    }
    Ok(())
}

/// Executes an already-parsed [`Cli`] configuration.
///
/// # Errors
///
/// Returns a sanitized single-line error message on failure.
pub fn run_parsed_cli(cli: Cli) -> Result<(), String> {
    let as_json = cli.json;
    if cli.list_presets {
        return emit_presets_list(as_json).map_err(sanitize_error);
    }

    let result = if let Some(cmd) = cli.command {
        dispatch_command(cmd, as_json)
    } else {
        dispatch_shorthand(&cli)
    };

    result.map_err(sanitize_error)
}

fn execute_develop_command(
    input_path: &Path,
    output_path: &Path,
    shared: &SharedDevelopOptions,
    output_format: Option<BatchOutputFormatArg>,
    hdr_output: HdrOutputCliArgs,
    as_json: bool,
) -> Result<(), String> {
    if !(MIN_QUALITY..=MAX_QUALITY).contains(&shared.quality) {
        return Err(format!(
            "Quality must be between {MIN_QUALITY} and {MAX_QUALITY}, got {}",
            shared.quality
        ));
    }
    let resolved_format = hdr_output.resolve_develop_format(output_format, output_path)?;
    if !shared.framing.requires_rgb_framing_pipeline() {
        return execute_develop_with_format(
            &SingleDevelopRequest {
                input_path,
                output_path,
                preset_opt: shared.preset.as_deref(),
                recipe_path_opt: shared.recipe.as_deref(),
                lut_path_opt: shared.lut.as_deref(),
                emulsion_args: &shared.emulsion,
                quality: shared.quality,
                as_json,
            },
            resolved_format,
        );
    }
    if resolved_format.is_some_and(BatchOutputFormatArg::is_hdr_float) {
        return Err(
            "Photo border framing (--frame-style / --frame-aspect) cannot be combined with floating-point HDR output"
                .to_string(),
        );
    }
    let stopwatch = crate::constants::Stopwatch::start();
    let outcome =
        run_framed_single_develop_with_format(input_path, output_path, shared, resolved_format)?;
    if as_json {
        let report = CliDevelopJsonReport {
            input: input_path.to_path_buf(),
            output: output_path.to_path_buf(),
            width: outcome.width,
            height: outcome.height,
            bytes_written: outcome.bytes_written,
            bit_depth: outcome.bit_depth,
            color_space: outcome.color_space,
            elapsed_ms: stopwatch.elapsed_ms(),
        };
        let json = serde_json::to_string_pretty(&report)
            .map_err(|e| format!("JSON serialization failed: {e}"))?;
        println!("{json}");
    } else {
        let whole_kb = outcome.bytes_written / BYTES_PER_KIB;
        let frac_kb = (outcome.bytes_written % BYTES_PER_KIB) * DECIMAL_BASE / BYTES_PER_KIB;
        eprintln!(
            "✓ Wrote {} ({whole_kb}.{frac_kb} KB)",
            output_path.display()
        );
    }
    Ok(())
}

fn resolve_batch_output_format(
    arg: BatchOutputFormatArg,
    bit_depth: Option<OutputBitDepthArg>,
) -> Option<BatchOutputFormat> {
    let want_16 = bit_depth == Some(OutputBitDepthArg::Bits16);
    match arg {
        BatchOutputFormatArg::Jpg => Some(BatchOutputFormat::Jpeg),
        BatchOutputFormatArg::Webp => Some(BatchOutputFormat::Webp),
        BatchOutputFormatArg::Jxl if want_16 => Some(BatchOutputFormat::Jxl16),
        BatchOutputFormatArg::Jxl => Some(BatchOutputFormat::Jxl),
        BatchOutputFormatArg::Png if want_16 => Some(BatchOutputFormat::Png16),
        BatchOutputFormatArg::Png => Some(BatchOutputFormat::Png),
        BatchOutputFormatArg::Png16 => Some(BatchOutputFormat::Png16),
        BatchOutputFormatArg::Tiff16 => Some(BatchOutputFormat::Tiff16),
        BatchOutputFormatArg::Jxl16 => Some(BatchOutputFormat::Jxl16),
        BatchOutputFormatArg::Exr
        | BatchOutputFormatArg::ExrF32
        | BatchOutputFormatArg::Pfm
        | BatchOutputFormatArg::Hdr
        | BatchOutputFormatArg::TiffF32
        | BatchOutputFormatArg::JxlF16
        | BatchOutputFormatArg::JxlF32 => None,
    }
}

fn log_framed_batch_item(report: &BatchItemReport, current: usize, total: usize) {
    match report {
        BatchItemReport::Success(succ) => eprintln!(
            "  [{current}/{total}] ✓ {} → {} ({:.1} MP, {:.1} ms, {:.2} MP/s)",
            succ.input_path.display(),
            succ.output_path.display(),
            succ.megapixels,
            succ.elapsed_ms,
            succ.throughput_mp_s
        ),
        BatchItemReport::Failure(fail) => eprintln!(
            "  [{current}/{total}] ✖ {}: {}",
            fail.input_path.display(),
            sanitize_error(&fail.error_message)
        ),
        BatchItemReport::Skipped { input_path, .. } => {
            eprintln!(
                "  [{current}/{total}] ↷ Skipped {} (exists)",
                input_path.display()
            );
        }
    }
}

fn execute_batch_command(
    inputs: &[PathBuf],
    output_dir: &Path,
    shared: &SharedDevelopOptions,
    threads: Option<usize>,
    (overwrite, as_json): (bool, bool),
    format: Option<BatchOutputFormatArg>,
    hdr_output: HdrOutputCliArgs,
) -> Result<(), String> {
    if inputs.is_empty() {
        return Err(
            "No input files or directories specified for batch. Use `filmic batch <INPUTS>...` or `filmic batch -i <INPUTS>...`.".to_string(),
        );
    }
    let effective_format = hdr_output.resolve_batch_format(format)?;
    if !shared.framing.requires_rgb_framing_pipeline() {
        if effective_format.is_hdr_float() {
            return execute_hdr_float_batch_cli(
                &BatchCliArgs {
                    inputs,
                    output_dir,
                    preset_opt: shared.preset.as_deref(),
                    recipe_path_opt: shared.recipe.as_deref(),
                    emulsion_args: &shared.emulsion,
                    threads,
                    quality: shared.quality,
                    overwrite,
                },
                effective_format,
                shared.lut.as_deref(),
                as_json,
            );
        }
        let custom_lut = load_custom_lut(shared.lut.as_deref())?;
        let output_format =
            resolve_batch_output_format(effective_format, shared.emulsion.bit_depth)
                .ok_or_else(|| format!("Unsupported batch format {effective_format:?}"))?;
        return execute_batch_cli_with_options(
            &BatchCliArgs {
                inputs,
                output_dir,
                preset_opt: shared.preset.as_deref(),
                recipe_path_opt: shared.recipe.as_deref(),
                emulsion_args: &shared.emulsion,
                threads,
                quality: shared.quality,
                overwrite,
            },
            output_format,
            custom_lut.as_ref(),
            as_json,
        );
    }
    if effective_format.is_hdr_float() {
        return Err(
            "Photo border framing (--frame-style / --frame-aspect) cannot be combined with floating-point HDR batch output"
                .to_string(),
        );
    }

    eprintln!(
        "Executing framed batch processing over {} input specification(s)...",
        inputs.len()
    );
    let summary = execute_framed_batch_summary_with_format(
        inputs,
        output_dir,
        shared,
        effective_format,
        threads,
        overwrite,
        Some(&log_framed_batch_item),
    )?;
    if as_json {
        let json = serde_json::to_string_pretty(&summary)
            .map_err(|e| format!("JSON serialization failed: {e}"))?;
        println!("{json}");
    } else {
        print!("{}", summary.to_pretty_string());
    }
    if summary.failed > 0 {
        return Err(format!(
            "Batch completed with {} failure(s) out of {} items",
            summary.failed, summary.total_discovered
        ));
    }
    Ok(())
}

fn dispatch_batch_command(
    (mut inputs, input_flags): (Vec<PathBuf>, Vec<PathBuf>),
    output_dir: &Path,
    shared: &SharedDevelopOptions,
    threads: Option<usize>,
    (overwrite, as_json): (bool, bool),
    (format, hdr_output): (Option<BatchOutputFormatArg>, HdrOutputCliArgs),
) -> Result<(), String> {
    inputs.extend(input_flags);
    execute_batch_command(
        &inputs,
        output_dir,
        shared,
        threads,
        (overwrite, as_json),
        format,
        hdr_output,
    )
}

fn dispatch_command(cmd: Commands, as_json: bool) -> Result<(), String> {
    match cmd {
        Commands::Develop {
            input,
            input_flag,
            output,
            output_format,
            hdr_output,
            shared,
        } => {
            let target_input = resolve_single_input_target(input, input_flag, None, "develop")?;
            execute_develop_command(
                &target_input,
                &output,
                &shared,
                output_format,
                hdr_output,
                as_json,
            )
        }
        Commands::Batch {
            inputs,
            input_flags,
            output_dir,
            shared,
            threads,
            overwrite,
            format,
            hdr_output,
        } => dispatch_batch_command(
            (inputs, input_flags),
            &output_dir,
            &shared,
            threads,
            (overwrite, as_json),
            (format, hdr_output),
        ),
        Commands::Burst {
            inputs,
            output,
            output_dng,
            shared,
        } => execute_burst_develop(&inputs, &output, output_dng.as_deref(), &shared, as_json),
        Commands::Video { command } => match command {
            VideoCommands::Develop(video_args) => execute_video_develop(&video_args, as_json),
        },
        Commands::CalibrateChart(cal_args) => execute_calibrate_chart(&cal_args, as_json),
        #[cfg(not(target_arch = "wasm32"))]
        Commands::Completions { shell } => {
            let mut command = Cli::command();
            clap_complete::generate(shell, &mut command, "filmic", &mut std::io::stdout());
            Ok(())
        }
        Commands::Dng { command } => dispatch_dng_command(command, as_json),
        Commands::NoiseProfile(np_args) => execute_noise_profile(&np_args, as_json),
        Commands::Preset { command } => {
            dispatch_preset_command(command.unwrap_or(PresetCommands::List), as_json)
        }
        Commands::PresetInfo {
            preset,
            preset_flag,
            name_flag,
        } => show_preset_info(&resolve_preset_target(preset, preset_flag, name_flag)?),
        Commands::FilterStack { command } => {
            filter_stack_ops::dispatch_filter_stack_command(command, as_json)
        }
        Commands::Recipe { command } => dispatch_recipe_command(command),
        Commands::Lut { command } => dispatch_lut_command(command),
        other => dispatch_utility_command(other, as_json),
    }
}

fn dispatch_utility_command(cmd: Commands, as_json: bool) -> Result<(), String> {
    match cmd {
        Commands::RecipeInfo {
            path,
            recipe_flag,
            input_flag,
            path_flag,
        } => inspect_recipe(&resolve_single_recipe_target(
            path,
            recipe_flag,
            input_flag,
            path_flag,
            "info",
        )?),
        Commands::RecipeExtract {
            input,
            input_flag,
            path_flag,
            output,
        } => extract_recipe(
            &resolve_single_input_target(input, input_flag, path_flag, "recipe-extract")?,
            output.as_deref(),
        ),
        Commands::Scopes {
            input,
            input_flag,
            path_flag,
        } => analyze_scopes_with_json(
            &resolve_single_input_target(input, input_flag, path_flag, "scopes")?,
            as_json,
        ),
        Commands::Diff {
            recipe_a,
            recipe_b,
            base_flag,
            target_flag,
            recipe_flags,
        } => {
            let (a, b) =
                resolve_diff_targets(recipe_a, recipe_b, base_flag, target_flag, &recipe_flags)?;
            diff_recipes(&a, &b)
        }
        other => Err(format!("Unhandled CLI command: {other:?}")),
    }
}

fn resolve_unique_target<T>(
    candidates: impl IntoIterator<Item = Option<T>>,
    missing_err: impl FnOnce() -> String,
    multiple_err: &str,
) -> Result<T, String> {
    let mut targets: Vec<T> = candidates.into_iter().flatten().collect();
    match targets.len() {
        0 => Err(missing_err()),
        1 => Ok(targets.remove(0)),
        _ => Err(multiple_err.to_string()),
    }
}

fn resolve_preset_target(
    preset: Option<String>,
    preset_flag: Option<String>,
    name_flag: Option<String>,
) -> Result<String, String> {
    resolve_unique_target(
        [preset, preset_flag, name_flag],
        || {
            "Missing required preset name (e.g., `filmic preset info chrome-64` or `filmic preset info -p chrome-64`)".to_string()
        },
        args::ERR_MULTIPLE_PRESET_TARGETS,
    )
}

fn resolve_single_input_target(
    input: Option<PathBuf>,
    input_flag: Option<PathBuf>,
    path_flag: Option<PathBuf>,
    cmd_name: &str,
) -> Result<PathBuf, String> {
    resolve_unique_target(
        [input, input_flag, path_flag],
        || {
            format!(
                "Missing required input image file (e.g., `filmic {cmd_name} photo.dng` or `filmic {cmd_name} -i photo.dng`)"
            )
        },
        args::ERR_MULTIPLE_INPUT_TARGETS,
    )
}

fn resolve_single_lut_target(
    path: Option<PathBuf>,
    lut_flag: Option<PathBuf>,
    input_flag: Option<PathBuf>,
    path_flag: Option<PathBuf>,
    cmd_name: &str,
) -> Result<PathBuf, String> {
    resolve_unique_target(
        [path, lut_flag, input_flag, path_flag],
        || {
            format!(
                "Missing required 3D LUT file path (e.g., `filmic lut {cmd_name} grade.cube` or `filmic lut {cmd_name} -l grade.cube`)"
            )
        },
        args::ERR_MULTIPLE_LUT_TARGETS,
    )
}

fn resolve_single_recipe_target(
    path: Option<PathBuf>,
    recipe_flag: Option<PathBuf>,
    input_flag: Option<PathBuf>,
    path_flag: Option<PathBuf>,
    cmd_name: &str,
) -> Result<PathBuf, String> {
    resolve_unique_target(
        [path, recipe_flag, input_flag, path_flag],
        || {
            format!(
                "Missing required recipe target (e.g., `filmic recipe {cmd_name} custom.filmic` or `filmic recipe {cmd_name} -r custom.filmic`)"
            )
        },
        args::ERR_MULTIPLE_RECIPE_TARGETS,
    )
}

fn dispatch_dng_command(command: DngCommands, as_json: bool) -> Result<(), String> {
    match command {
        DngCommands::Inspect {
            path,
            input_flag,
            path_flag,
        } => {
            let target = resolve_single_input_target(path, input_flag, path_flag, "dng inspect")?;
            inspect_dng_with_json(&target, as_json)
        }
    }
}

fn dispatch_preset_command(command: PresetCommands, as_json: bool) -> Result<(), String> {
    match command {
        PresetCommands::List => emit_presets_list(as_json),
        PresetCommands::Info {
            preset,
            preset_flag,
            name_flag,
        } => {
            let target = resolve_preset_target(preset, preset_flag, name_flag)?;
            show_preset_info(&target)
        }
        PresetCommands::Export {
            preset,
            preset_flag,
            name_flag,
            output,
        } => {
            let target = resolve_preset_target(preset, preset_flag, name_flag)?;
            export_preset(&target, output.as_deref())
        }
    }
}

fn dispatch_recipe_command(command: RecipeCommands) -> Result<(), String> {
    match command {
        RecipeCommands::Inspect {
            path,
            recipe_flag,
            input_flag,
            path_flag,
        } => {
            let target =
                resolve_single_recipe_target(path, recipe_flag, input_flag, path_flag, "inspect")?;
            inspect_recipe(&target)
        }
        RecipeCommands::Validate {
            path,
            recipe_flag,
            input_flag,
            path_flag,
        } => {
            let target =
                resolve_single_recipe_target(path, recipe_flag, input_flag, path_flag, "validate")?;
            validate_recipe(&target)
        }
        RecipeCommands::Format {
            path,
            recipe_flag,
            input_flag,
            path_flag,
            output,
        } => {
            let target =
                resolve_single_recipe_target(path, recipe_flag, input_flag, path_flag, "format")?;
            format_recipe(&target, output.as_deref())
        }
        RecipeCommands::Diff {
            recipe_a,
            recipe_b,
            base_flag,
            target_flag,
            recipe_flags,
        } => {
            let (a, b) =
                resolve_diff_targets(recipe_a, recipe_b, base_flag, target_flag, &recipe_flags)?;
            diff_recipes(&a, &b)
        }
        RecipeCommands::Extract {
            input,
            input_flag,
            path_flag,
            output,
            film_sim_only,
            include_point_color,
        } => {
            let target =
                resolve_single_input_target(input, input_flag, path_flag, "recipe extract")?;
            extract_recipe_with_options(
                &target,
                output.as_deref(),
                film_sim_only,
                include_point_color,
            )
        }
        RecipeCommands::Export {
            source,
            output,
            format,
            include_point_color,
        } => export_recipe_document(&source, output.as_deref(), format, include_point_color),
        RecipeCommands::Import {
            input,
            install,
            library_dir,
            film_sim_only,
            include_point_color,
        } => import_recipe_document(
            &input,
            install,
            library_dir.as_deref(),
            film_sim_only,
            include_point_color,
        ),
    }
}

fn resolve_diff_targets(
    recipe_a: Option<PathBuf>,
    recipe_b: Option<PathBuf>,
    base_flag: Option<PathBuf>,
    target_flag: Option<PathBuf>,
    recipe_flags: &[PathBuf],
) -> Result<(PathBuf, PathBuf), String> {
    let mut positionals = [recipe_a, recipe_b]
        .into_iter()
        .flatten()
        .collect::<std::collections::VecDeque<_>>();

    let has_base_flag = base_flag.is_some();
    let has_target_flag = target_flag.is_some();
    let total_targets = positionals.len()
        + usize::from(has_base_flag)
        + usize::from(has_target_flag)
        + recipe_flags.len();

    if total_targets > 2 || recipe_flags.len() > 2 {
        return Err(args::ERR_MULTIPLE_RECIPE_TARGETS.to_string());
    }

    let a = base_flag
        .or_else(|| recipe_flags.first().cloned())
        .or_else(|| positionals.pop_front())
        .ok_or_else(|| {
            "Missing base recipe path for diff. Use `filmic recipe diff <BASE> <TARGET>` or `filmic recipe diff -a <BASE> -b <TARGET>`.".to_string()
        })?;

    let b = target_flag
        .or_else(|| {
            let index = usize::from(!has_base_flag);
            recipe_flags.get(index).cloned()
        })
        .or_else(|| positionals.pop_front())
        .ok_or_else(|| {
            "Missing target recipe path for diff. Use `filmic recipe diff <BASE> <TARGET>` or `filmic recipe diff -a <BASE> -b <TARGET>`.".to_string()
        })?;

    Ok((a, b))
}

fn dispatch_lut_command(command: LutCommands) -> Result<(), String> {
    match command {
        LutCommands::Info {
            path,
            lut_flag,
            input_flag,
            path_flag,
        } => {
            let target = resolve_single_lut_target(path, lut_flag, input_flag, path_flag, "info")?;
            inspect_lut(&target)
        }
        LutCommands::Validate {
            path,
            lut_flag,
            input_flag,
            path_flag,
            strict,
        } => {
            let target =
                resolve_single_lut_target(path, lut_flag, input_flag, path_flag, "validate")?;
            validate_lut_with_qa(&target, strict)
        }
        LutCommands::Export {
            target,
            preset_flag,
            name_flag,
            recipe_flag,
            output,
            title,
            aces_cct,
            input_space,
            output_space,
            format,
            topology,
            hald_level,
            size,
            header_profile,
            sdr_headroom_stops,
            run_qa,
            emulsion,
        } => {
            if preset_flag.is_some() && name_flag.is_some() {
                return Err(args::ERR_MULTIPLE_PRESET_TARGETS.to_string());
            }
            let mut resolved_preset = preset_flag.or(name_flag);
            let mut resolved_recipe = recipe_flag;
            let mut output_path = output;

            if let Some(pos) = target {
                let path = Path::new(&pos);
                let is_cube = path.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case(crate::constants::CUBE_EXTENSION_STR)
                });
                let is_filmic = path.extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case(crate::constants::FILMIC_EXTENSION_STR)
                });

                if is_cube {
                    if output_path.is_some() {
                        return Err(args::ERR_MULTIPLE_OUTPUT_TARGETS.to_string());
                    }
                    output_path = Some(PathBuf::from(pos));
                } else if is_filmic || (path.exists() && resolve_preset_by_query(&pos).is_err()) {
                    if resolved_recipe.is_some() {
                        return Err(args::ERR_MULTIPLE_RECIPE_TARGETS.to_string());
                    }
                    if resolved_preset.is_some() {
                        return Err(args::ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE.to_string());
                    }
                    resolved_recipe = Some(PathBuf::from(pos));
                } else {
                    if resolved_preset.is_some() {
                        return Err(args::ERR_MULTIPLE_PRESET_TARGETS.to_string());
                    }
                    if resolved_recipe.is_some() {
                        return Err(args::ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE.to_string());
                    }
                    resolved_preset = Some(pos);
                }
            }

            export_lut_configured(&LutExportCliRequest {
                output_path: output_path.as_deref(),
                preset: resolved_preset.as_deref(),
                recipe_path: resolved_recipe.as_deref(),
                title: title.as_deref(),
                emulsion_args: Some(&emulsion),
                aces_cct_flag: aces_cct,
                input_space: input_space.map(args::LutInputSpaceArg::to_lut_input_space),
                output_space: output_space.to_output_color_space(),
                format,
                topology,
                hald_level,
                dimension: usize::from(size),
                header_profile: header_profile.to_lut_header_profile(),
                sdr_headroom_stops,
                run_qa,
            })
        }
    }
}

fn dispatch_shorthand(cli: &Cli) -> Result<(), String> {
    if cli.input.is_some() && cli.input_flag.is_some() {
        return Err(args::ERR_MULTIPLE_INPUT_TARGETS.to_string());
    }
    if let Some(input_path) = cli.input.as_ref().or(cli.input_flag.as_ref()) {
        if !input_path.exists() {
            return Err(format!(
                "Input file '{}' does not exist (run 'filmic --help' to list available commands)",
                input_path.display()
            ));
        }
        return execute_develop_command(
            input_path,
            &cli.output,
            &cli.shared,
            cli.output_format,
            cli.hdr_output,
            cli.json,
        );
    }

    if cli.shared.is_non_default()
        || cli.output.as_os_str() != DEFAULT_OUTPUT_JPEG
        || cli.output_format.is_some()
        || cli.hdr_output.any_active()
    {
        return Err(
            "Missing required input image file (e.g., `filmic <INPUT> -o graded.jpg` or `filmic develop <INPUT>`)".to_string(),
        );
    }

    emit_presets_list(cli.json)
}

#[cfg(test)]
mod tests;
