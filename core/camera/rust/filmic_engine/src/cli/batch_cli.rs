//! Parallel batch image processing CLI execution.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use crate::{
    cli::{
        args::{BatchOutputFormatArg, EmulsionOverrideArgs, MAX_QUALITY, MIN_QUALITY},
        emulsion::{
            DeferredCliOverrides, apply_emulsion_overrides_deferred,
            resolve_cli_raw_develop_overrides,
        },
        io::{SingleDevelopRequest, execute_develop_with_format_and_dims},
        preset_ops::resolve_recipe,
    },
    constants::{MAX_CONCURRENT_BATCH_THREADS, MIN_CONCURRENT_BATCH_THREADS, Stopwatch},
    pipeline,
};

const MEGAPIXEL_DIVISOR_F64: f64 = 1_000_000.0;
const MILLIS_PER_SECOND_F64: f64 = 1_000.0;

/// Arguments passed to the batch CLI driver.
#[derive(Debug)]
pub struct BatchCliArgs<'a> {
    pub inputs: &'a [PathBuf],
    pub output_dir: &'a Path,
    pub preset_opt: Option<&'a str>,
    pub recipe_path_opt: Option<&'a Path>,
    pub emulsion_args: &'a EmulsionOverrideArgs,
    pub threads: Option<usize>,
    pub quality: u8,
    pub overwrite: bool,
}

fn log_batch_item_report(report: &pipeline::batch::BatchItemReport, current: usize, total: usize) {
    match report {
        pipeline::batch::BatchItemReport::Success(succ) => {
            eprintln!(
                "  [{current}/{total}] ✓ {} → {} ({:.1} MP, {:.1} ms, {:.2} MP/s)",
                succ.input_path.display(),
                succ.output_path.display(),
                succ.megapixels,
                succ.elapsed_ms,
                succ.throughput_mp_s
            );
        }
        pipeline::batch::BatchItemReport::Failure(fail) => {
            eprintln!(
                "  [{current}/{total}] ✖ {}: {}",
                fail.input_path.display(),
                crate::cli::sanitize_error(&fail.error_message)
            );
        }
        pipeline::batch::BatchItemReport::Skipped { input_path, .. } => {
            eprintln!(
                "  [{current}/{total}] ↷ Skipped {} (exists)",
                input_path.display()
            );
        }
    }
}

/// Executes parallel or sequential batch processing across multiple files/directories.
///
/// # Errors
///
/// Returns an error message if recipe resolution fails, emulsion overrides are invalid,
/// or one or more batch items fail during processing.
pub fn execute_batch_cli(args: &BatchCliArgs<'_>) -> Result<(), String> {
    execute_batch_cli_with_options(args, pipeline::batch::BatchOutputFormat::Jpeg, None, false)
}

/// Executes batch processing with explicit [`pipeline::batch::BatchOutputFormat`], an optional
/// thread-scoped custom `.cube` LUT (zero global mutation), and optional JSON summary output.
///
/// # Errors
///
/// Returns an error message if recipe resolution fails, overrides are invalid, or any item fails.
pub fn execute_batch_cli_with_options(
    args: &BatchCliArgs<'_>,
    output_format: pipeline::batch::BatchOutputFormat,
    custom_lut: Option<&crate::presets::ActiveCustomLut>,
    as_json: bool,
) -> Result<(), String> {
    if args.inputs.is_empty() {
        return Err("No input files or directories specified for batch processing".to_string());
    }
    if let Some(threads) = args.threads
        && !(MIN_CONCURRENT_BATCH_THREADS..=MAX_CONCURRENT_BATCH_THREADS).contains(&threads)
    {
        return Err(format!(
            "Worker thread count (-j/--threads) must be between {MIN_CONCURRENT_BATCH_THREADS} and {MAX_CONCURRENT_BATCH_THREADS}, got {threads}"
        ));
    }
    if !(MIN_QUALITY..=MAX_QUALITY).contains(&args.quality) {
        return Err(format!(
            "Quality must be between {MIN_QUALITY} and {MAX_QUALITY}, got {}",
            args.quality
        ));
    }
    let mut recipe = resolve_recipe(args.preset_opt, args.recipe_path_opt)?;
    let base_hl = recipe.resolved_hlrecon_config();
    let DeferredCliOverrides {
        glass_filter,
        optical_mist,
    } = apply_emulsion_overrides_deferred(&mut recipe, args.emulsion_args)?;
    let raw_overrides = crate::cli::emulsion::resolve_cli_raw_develop_overrides_with_base(
        &args.emulsion_args.raw_develop,
        base_hl,
    )?;
    let config = pipeline::batch::BatchConfig {
        input_paths: args.inputs.to_vec(),
        output_dir: args.output_dir.to_path_buf(),
        recipe,
        quality: args.quality,
        overwrite: args.overwrite,
        threads: args.threads,
    };
    eprintln!(
        "Executing batch processing over {} input specification(s)...",
        args.inputs.len()
    );
    let summary = pipeline::batch::execute_batch_with_run_options(
        &config,
        pipeline::batch::BatchOptions {
            output_format,
            custom_lut,
            glass_filter,
            optical_mist,
            strip_metadata: args.emulsion_args.strip_metadata,
            raw_options: crate::capture::develop::RawDevelopOptions::with_demosaic(
                raw_overrides.demosaic,
            ),
            hlrecon_override: raw_overrides.hlrecon,
        },
        Some(&log_batch_item_report),
    )
    .map_err(|e| format!("Batch execution failed: {}", crate::cli::sanitize_error(e)))?;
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

fn run_single_hdr_batch_item(
    in_path: &Path,
    out_path: &Path,
    args: &BatchCliArgs<'_>,
    format: BatchOutputFormatArg,
    lut_path_opt: Option<&Path>,
) -> pipeline::batch::BatchItemReport {
    if out_path.exists() && !args.overwrite {
        return pipeline::batch::BatchItemReport::Skipped {
            input_path: in_path.to_path_buf(),
            output_path: out_path.to_path_buf(),
        };
    }
    let stopwatch = Stopwatch::start();
    let req = SingleDevelopRequest {
        input_path: in_path,
        output_path: out_path,
        preset_opt: args.preset_opt,
        recipe_path_opt: args.recipe_path_opt,
        lut_path_opt,
        emulsion_args: args.emulsion_args,
        quality: args.quality,
        as_json: false,
    };
    match execute_develop_with_format_and_dims(&req, Some(format)) {
        Ok((width, height)) => {
            let bytes_written = fs::metadata(out_path)
                .map_or(0, |m| usize::try_from(m.len()).unwrap_or(usize::MAX));
            let elapsed_ms = stopwatch.elapsed_ms();
            let secs = f64::from(elapsed_ms) / MILLIS_PER_SECOND_F64;
            let megapixels = (f64::from(width) * f64::from(height)) / MEGAPIXEL_DIVISOR_F64;
            let throughput_mp_s = if secs > 0.0 { megapixels / secs } else { 0.0 };
            pipeline::batch::BatchItemReport::Success(pipeline::batch::BatchItemSuccess {
                input_path: in_path.to_path_buf(),
                output_path: out_path.to_path_buf(),
                width,
                height,
                megapixels,
                bytes_written,
                elapsed_ms,
                throughput_mp_s,
            })
        }
        Err(err) => {
            pipeline::batch::BatchItemReport::Failure(pipeline::batch::BatchItemFailure::new(
                in_path.to_path_buf(),
                pipeline::batch::BatchErrorKind::Decode,
                err,
                stopwatch.elapsed_ms(),
            ))
        }
    }
}

/// Executes parallel batch processing for floating-point HDR output containers (`.exr`, `.pfm`,
/// `.hdr`, `f32` TIFF, `f16`/`f32` JXL) or explicit CLI RAW `--demosaic` / `--hilite-*` overrides.
///
/// # Errors
///
/// Returns an error message on invalid parameters, discovery/directory failure, or item failures.
pub fn execute_hdr_float_batch_cli(
    args: &BatchCliArgs<'_>,
    format: BatchOutputFormatArg,
    lut_path_opt: Option<&Path>,
    as_json: bool,
) -> Result<(), String> {
    if args.inputs.is_empty() {
        return Err("No input files or directories specified for batch processing".to_string());
    }
    if let Some(threads) = args.threads
        && !(MIN_CONCURRENT_BATCH_THREADS..=MAX_CONCURRENT_BATCH_THREADS).contains(&threads)
    {
        return Err(format!(
            "Worker thread count (-j/--threads) must be between {MIN_CONCURRENT_BATCH_THREADS} and {MAX_CONCURRENT_BATCH_THREADS}, got {threads}"
        ));
    }
    if !(MIN_QUALITY..=MAX_QUALITY).contains(&args.quality) {
        return Err(format!(
            "Quality must be between {MIN_QUALITY} and {MAX_QUALITY}, got {}",
            args.quality
        ));
    }
    let mut recipe = resolve_recipe(args.preset_opt, args.recipe_path_opt)?;
    let _deferred = apply_emulsion_overrides_deferred(&mut recipe, args.emulsion_args)?;
    let _raw_ov = resolve_cli_raw_develop_overrides(&args.emulsion_args.raw_develop)?;

    let total_stopwatch = Stopwatch::start();
    let discovered = pipeline::batch::discover_input_files(args.inputs)?;
    if !args.output_dir.exists() {
        fs::create_dir_all(args.output_dir).map_err(|e| {
            format!(
                "Failed to create output directory '{}': {}",
                args.output_dir.display(),
                crate::cli::sanitize_error(e)
            )
        })?;
    }
    let planned_outputs = pipeline::batch::plan_batch_output_paths_with_ext(
        &discovered,
        args.output_dir,
        format.file_extension(),
    );
    let work_items: Vec<(&PathBuf, &PathBuf)> = discovered.iter().zip(&planned_outputs).collect();
    let total = work_items.len();
    let counter = AtomicUsize::new(0);
    let run_one = |(in_path, out_path): &(&PathBuf, &PathBuf)| {
        let report = run_single_hdr_batch_item(in_path, out_path, args, format, lut_path_opt);
        let current = counter.fetch_add(1, Ordering::Relaxed) + 1;
        log_batch_item_report(&report, current, total);
        report
    };

    #[cfg(not(target_arch = "wasm32"))]
    let items: Vec<pipeline::batch::BatchItemReport> = {
        let effective_threads = pipeline::batch::resolve_effective_thread_count(args.threads);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(effective_threads)
            .build()
            .map_err(|e| format!("Failed to build Rayon threadpool: {e}"))?;
        pool.install(|| work_items.par_iter().map(run_one).collect())
    };
    #[cfg(target_arch = "wasm32")]
    let items: Vec<pipeline::batch::BatchItemReport> = work_items.iter().map(run_one).collect();

    let summary =
        pipeline::batch::summarize_batch_items(items, total, total_stopwatch.elapsed_ms());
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
