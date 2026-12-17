//! Single-file and Rayon-parallel batch execution runners for framed CLI development.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    FrameRenderContext, FramedDevelopOutcome, FramedExecutionContext, PhotoFrameStyle,
    ResolvedPresetIdentity, SharedDevelopOptions, develop_and_frame_single_file_with_overrides,
    resolve_active_preset_identity,
};
use crate::{
    cli::{
        MAX_QUALITY, MIN_QUALITY, apply_emulsion_overrides,
        args::{BatchOutputFormatArg, ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE, OutputBitDepthArg},
        burst_ops::MetadataPrivacy,
        dng_ops::load_custom_lut,
        emulsion::{
            CliRawDevelopOverrides, DeferredCliOverrides, apply_emulsion_overrides_deferred,
            resolve_cli_raw_develop_overrides, resolve_cli_raw_develop_overrides_with_base,
        },
        resolve_recipe,
    },
    constants::{MAX_CONCURRENT_BATCH_THREADS, MIN_CONCURRENT_BATCH_THREADS, Stopwatch},
    pipeline::batch::{
        BatchErrorKind, BatchItemFailure, BatchItemReport, BatchItemSuccess, BatchSummary,
        discover_input_files, plan_batch_output_paths_with_ext, resolve_effective_thread_count,
        summarize_batch_items,
    },
    presets::{ActiveCustomLut, with_scoped_custom_lut},
    recipe::FilmRecipe,
};

const MEGAPIXEL_DIVISOR_F64: f64 = 1_000_000.0;
const MILLIS_PER_SECOND_F64: f64 = 1_000.0;
const OUTPUT_BIT_DEPTH_8: u8 = 8;
const OUTPUT_BIT_DEPTH_16: u8 = 16;

/// Writes `bytes` to `output_path`, creating any missing parent directory cleanly.
///
/// # Errors
///
/// Returns an error description if directory creation or file writing fails.
pub fn write_output_file_with_parent(output_path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        fs::create_dir_all(parent).map_err(|e| {
            format!(
                "Failed to create output directory '{}': {e}",
                parent.display()
            )
        })?;
    }
    fs::write(output_path, bytes)
        .map_err(|e| format!("Failed to write '{}': {e}", output_path.display()))
}

/// Develops a single image with `shared` options and writes the framed output to `output_path`,
/// returning exact framed dimensions, bit depth, canonical color space, and written byte count.
///
/// # Errors
///
/// Returns an error if recipe/LUT loading, image development, framing, or writing fails.
pub fn run_framed_single_develop_with_outcome(
    input_path: &Path,
    output_path: &Path,
    shared: &SharedDevelopOptions,
) -> Result<FramedDevelopOutcome, String> {
    run_framed_single_develop_with_format(input_path, output_path, shared, None)
}

struct PreparedFramedRun {
    recipe: FilmRecipe,
    identity: ResolvedPresetIdentity,
    deferred: DeferredCliOverrides,
    raw_overrides: CliRawDevelopOverrides,
    custom_lut: Option<ActiveCustomLut>,
    style: PhotoFrameStyle,
    bit_depth: OutputBitDepthArg,
}

impl PreparedFramedRun {
    fn prepare(shared: &SharedDevelopOptions) -> Result<Self, String> {
        let mut recipe = resolve_recipe(shared.preset.as_deref(), shared.recipe.as_deref())?;
        let deferred = apply_emulsion_overrides_deferred(&mut recipe, &shared.emulsion)?;
        let raw_overrides = resolve_cli_raw_develop_overrides_with_base(
            &shared.emulsion.raw_develop,
            recipe.resolved_hlrecon_config(),
        )?;
        let identity = resolve_active_preset_identity(
            shared.preset.as_deref(),
            shared.recipe.as_deref(),
            &recipe,
        );
        let custom_lut = load_custom_lut(shared.lut.as_deref())?;
        Ok(Self {
            recipe,
            identity,
            deferred,
            raw_overrides,
            custom_lut,
            style: shared.framing.resolve_effective_style(),
            bit_depth: shared
                .emulsion
                .bit_depth
                .unwrap_or(OutputBitDepthArg::Bits8),
        })
    }

    fn with_exec<R>(
        &self,
        shared: &SharedDevelopOptions,
        explicit_format: Option<BatchOutputFormatArg>,
        f: impl FnOnce(&FramedExecutionContext<'_>) -> R,
    ) -> R {
        let ctx = FrameRenderContext {
            recipe: &self.recipe,
            identity: &self.identity,
            style: self.style,
            caption_opt: shared.emulsion.frame_caption.as_deref(),
            framing: shared.framing,
            quality: shared.quality,
            bit_depth: self.bit_depth,
        };
        let exec = FramedExecutionContext {
            render: &ctx,
            deferred: self.deferred,
            raw_overrides: self.raw_overrides,
            explicit_format,
            privacy: MetadataPrivacy::from_strip_flag(shared.emulsion.strip_metadata),
        };
        f(&exec)
    }
}

/// Develops a single image with `shared` options and an optional explicit [`BatchOutputFormatArg`]
/// override, writing the framed output to `output_path` and returning exact dimensions/telemetry.
///
/// # Errors
///
/// Returns an error if recipe/LUT loading, image development, framing, or writing fails.
pub fn run_framed_single_develop_with_format(
    input_path: &Path,
    output_path: &Path,
    shared: &SharedDevelopOptions,
    explicit_format: Option<BatchOutputFormatArg>,
) -> Result<FramedDevelopOutcome, String> {
    if shared.preset.is_some() && shared.recipe.is_some() {
        return Err(ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE.to_string());
    }
    apply_emulsion_overrides(&mut FilmRecipe::default(), &shared.emulsion)?;
    let _raw_check = resolve_cli_raw_develop_overrides(&shared.emulsion.raw_develop)?;
    if shared.recipe.is_none() && !input_path.exists() {
        return Err(format!(
            "Failed to read '{}': No such file or directory",
            input_path.display()
        ));
    }
    let prepared = PreparedFramedRun::prepare(shared)?;
    let (encoded_bytes, width, height) = prepared.with_exec(shared, explicit_format, |exec| {
        with_scoped_custom_lut(prepared.custom_lut.as_ref(), || {
            develop_and_frame_single_file_with_overrides(input_path, output_path, exec)
        })
    })?;
    write_output_file_with_parent(output_path, &encoded_bytes)?;
    let is_16bit = matches!(
        explicit_format,
        Some(
            BatchOutputFormatArg::Png16
                | BatchOutputFormatArg::Tiff16
                | BatchOutputFormatArg::Jxl16
        )
    ) || prepared.bit_depth == OutputBitDepthArg::Bits16
        || (explicit_format.is_none()
            && output_path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("tif") || e.eq_ignore_ascii_case("tiff")));
    Ok(FramedDevelopOutcome {
        bytes_written: encoded_bytes.len(),
        width,
        height,
        bit_depth: if is_16bit {
            OUTPUT_BIT_DEPTH_16
        } else {
            OUTPUT_BIT_DEPTH_8
        },
        color_space: prepared.recipe.color_space.canonical_label().to_string(),
    })
}

/// Develops a single image with `shared` options and writes the framed output to `output_path`,
/// returning the written byte count.
///
/// # Errors
///
/// Returns an error if recipe/LUT loading, image development, framing, or writing fails.
pub fn run_framed_single_develop(
    input_path: &Path,
    output_path: &Path,
    shared: &SharedDevelopOptions,
) -> Result<usize, String> {
    Ok(run_framed_single_develop_with_outcome(input_path, output_path, shared)?.bytes_written)
}

/// Executes a parallel framed batch job across `inputs`, invoking `progress_fn` per item and
/// returning the aggregate [`BatchSummary`].
///
/// # Errors
///
/// Returns an error if validation, recipe/LUT loading, directory discovery, or pool setup fails.
pub fn execute_framed_batch_summary<F>(
    inputs: &[PathBuf],
    output_dir: &Path,
    shared: &SharedDevelopOptions,
    threads: Option<usize>,
    overwrite: bool,
    progress_fn: Option<&F>,
) -> Result<BatchSummary, String>
where
    F: Fn(&BatchItemReport, usize, usize) + Send + Sync,
{
    execute_framed_batch_summary_with_format(
        inputs,
        output_dir,
        shared,
        BatchOutputFormatArg::Jpg,
        threads,
        overwrite,
        progress_fn,
    )
}

/// Executes a parallel framed batch job across `inputs` writing outputs in `format`, invoking
/// `progress_fn` per item and returning the aggregate [`BatchSummary`].
///
/// # Errors
///
/// Returns an error if validation, recipe/LUT loading, directory discovery, or pool setup fails.
pub fn execute_framed_batch_summary_with_format<F>(
    inputs: &[PathBuf],
    output_dir: &Path,
    shared: &SharedDevelopOptions,
    format: BatchOutputFormatArg,
    threads: Option<usize>,
    overwrite: bool,
    progress_fn: Option<&F>,
) -> Result<BatchSummary, String>
where
    F: Fn(&BatchItemReport, usize, usize) + Send + Sync,
{
    if let Some(t) = threads
        && !(MIN_CONCURRENT_BATCH_THREADS..=MAX_CONCURRENT_BATCH_THREADS).contains(&t)
    {
        return Err(format!(
            "Worker thread count (-j/--threads) must be between {MIN_CONCURRENT_BATCH_THREADS} and {MAX_CONCURRENT_BATCH_THREADS}, got {t}"
        ));
    }
    if !(MIN_QUALITY..=MAX_QUALITY).contains(&shared.quality) {
        return Err(format!(
            "Quality must be between {MIN_QUALITY} and {MAX_QUALITY}, got {}",
            shared.quality
        ));
    }
    let prepared = PreparedFramedRun::prepare(shared)?;
    prepared.with_exec(shared, Some(format), |exec| {
        run_framed_batch_workers(
            inputs,
            output_dir,
            threads,
            overwrite,
            exec,
            prepared.custom_lut.as_ref(),
            progress_fn,
        )
    })
}

fn run_framed_batch_workers<F>(
    inputs: &[PathBuf],
    output_dir: &Path,
    threads: Option<usize>,
    overwrite: bool,
    exec: &FramedExecutionContext<'_>,
    custom_lut: Option<&ActiveCustomLut>,
    progress_fn: Option<&F>,
) -> Result<BatchSummary, String>
where
    F: Fn(&BatchItemReport, usize, usize) + Send + Sync,
{
    let stopwatch = Stopwatch::start();
    let discovered = discover_input_files(inputs)?;
    if !output_dir.exists() {
        fs::create_dir_all(output_dir).map_err(|e| {
            format!(
                "Failed to create output directory '{}': {e}",
                output_dir.display()
            )
        })?;
    }
    let out_ext = exec.explicit_format.map_or(
        BatchOutputFormatArg::Jpg.file_extension(),
        BatchOutputFormatArg::file_extension,
    );
    let planned_outputs = plan_batch_output_paths_with_ext(&discovered, output_dir, out_ext);
    let work_items: Vec<(&PathBuf, &PathBuf)> = discovered.iter().zip(&planned_outputs).collect();
    let total = work_items.len();
    let counter = AtomicUsize::new(0);
    let run_item = |(in_path, out_path): &(&PathBuf, &PathBuf)| {
        let report = with_scoped_custom_lut(custom_lut, || {
            process_framed_batch_item(in_path, out_path, overwrite, exec)
        });
        let current = counter.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(cb) = progress_fn {
            cb(&report, current, total);
        }
        report
    };
    #[cfg(not(target_arch = "wasm32"))]
    let items: Vec<BatchItemReport> = {
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(resolve_effective_thread_count(threads))
            .build()
            .map_err(|e| format!("Failed to initialize batch worker pool: {e}"))?;
        pool.install(|| work_items.par_iter().map(run_item).collect())
    };
    #[cfg(target_arch = "wasm32")]
    let items: Vec<BatchItemReport> = {
        let requested = resolve_effective_thread_count(threads);
        log::debug!("wasm32 framed batch executing sequentially (requested {requested} worker(s))");
        work_items.iter().map(run_item).collect()
    };
    Ok(summarize_batch_items(items, total, stopwatch.elapsed_ms()))
}

fn process_framed_batch_item(
    in_path: &Path,
    out_path: &Path,
    overwrite: bool,
    exec: &FramedExecutionContext<'_>,
) -> BatchItemReport {
    if out_path.exists() && !overwrite {
        return BatchItemReport::Skipped {
            input_path: in_path.to_path_buf(),
            output_path: out_path.to_path_buf(),
        };
    }
    let stopwatch = Stopwatch::start();
    match develop_and_frame_single_file_with_overrides(in_path, out_path, exec) {
        Ok((bytes, width, height)) => {
            if let Err(write_err) = write_output_file_with_parent(out_path, &bytes) {
                return BatchItemReport::Failure(BatchItemFailure::new(
                    in_path.to_path_buf(),
                    BatchErrorKind::WriteOutput,
                    write_err,
                    stopwatch.elapsed_ms(),
                ));
            }
            let elapsed_ms = stopwatch.elapsed_ms();
            let megapixels = (f64::from(width) * f64::from(height)) / MEGAPIXEL_DIVISOR_F64;
            let secs = f64::from(elapsed_ms) / MILLIS_PER_SECOND_F64;
            let throughput_mp_s = if secs > 0.0 { megapixels / secs } else { 0.0 };
            BatchItemReport::Success(BatchItemSuccess {
                input_path: in_path.to_path_buf(),
                output_path: out_path.to_path_buf(),
                width,
                height,
                megapixels,
                bytes_written: bytes.len(),
                elapsed_ms,
                throughput_mp_s,
            })
        }
        Err(err) => BatchItemReport::Failure(BatchItemFailure::new(
            in_path.to_path_buf(),
            BatchErrorKind::Decode,
            err,
            stopwatch.elapsed_ms(),
        )),
    }
}
