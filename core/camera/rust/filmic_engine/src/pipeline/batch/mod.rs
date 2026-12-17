//! Batch multi-image RAW / DNG / JPEG / PNG processing engine.
//!
//! Provides parallel discovery, error-isolated execution, throughput benchmarking (MP/s),
//! and summary reporting across folders, glob patterns, or explicit file lists.

use std::{
    fmt::Write,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

mod worker;

use worker::{extract_panic_message, process_single_item};

use crate::{
    constants::{
        DEFAULT_BATCH_OUTPUT_DIR, DEFAULT_FALLBACK_FILE_STEM, DEFAULT_JPEG_QUALITY, Stopwatch,
    },
    recipe::FilmRecipe,
};

const MEGAPIXEL_DIVISOR: f64 = 1_000_000.0;
const MILLIS_PER_SECOND_F64: f64 = 1000.0;
const DEFAULT_BATCH_JPEG_QUALITY: u8 = DEFAULT_JPEG_QUALITY;
pub use crate::constants::{
    MAX_CONCURRENT_BATCH_THREADS, MAX_JPEG_QUALITY as MAX_BATCH_JPEG_QUALITY,
    MIN_CONCURRENT_BATCH_THREADS, MIN_JPEG_QUALITY as MIN_BATCH_JPEG_QUALITY,
};
const DECIMAL_BASE: usize = 10;
const INITIAL_COLLISION_INDEX: usize = 2;

/// Configuration for a batch image processing job.
#[derive(Debug, Clone)]
pub struct BatchConfig {
    /// Explicit file paths or directories to process.
    pub input_paths: Vec<PathBuf>,
    /// Destination directory for developed output files.
    pub output_dir: PathBuf,
    /// Film recipe to apply to all images in the batch.
    pub recipe: FilmRecipe,
    /// JPEG compression quality (`1..=100`).
    pub quality: u8,
    /// Whether to overwrite existing files in `output_dir`.
    pub overwrite: bool,
    /// Number of worker threads for parallel processing (`None` = auto based on CPU count).
    pub threads: Option<usize>,
}

impl Default for BatchConfig {
    fn default() -> Self {
        Self {
            input_paths: Vec::new(),
            output_dir: PathBuf::from(DEFAULT_BATCH_OUTPUT_DIR),
            recipe: FilmRecipe::default(),
            quality: DEFAULT_BATCH_JPEG_QUALITY,
            overwrite: false,
            threads: None,
        }
    }
}

/// Detailed outcome for a successfully processed image.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatchItemSuccess {
    /// Source file path.
    pub input_path: PathBuf,
    /// Generated output file path.
    pub output_path: PathBuf,
    /// Decoded width in pixels.
    pub width: u32,
    /// Decoded height in pixels.
    pub height: u32,
    /// Image size in Megapixels.
    pub megapixels: f64,
    /// Output file size in bytes.
    pub bytes_written: usize,
    /// Processing duration in milliseconds.
    pub elapsed_ms: f32,
    /// Throughput in Megapixels per second.
    pub throughput_mp_s: f64,
}

/// Category of failure encountered when processing a batch item.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BatchErrorKind {
    /// File could not be read or directory could not be accessed.
    Io,
    /// Unsupported image file extension or unrecognized format header.
    UnsupportedFormat,
    /// Image decoding failed (corrupted container or malformed data).
    Decode,
    /// Invalid pixel dimensions (zero, negative, or overflow).
    InvalidDimensions,
    /// WebGPU/CPU render pipeline failure.
    RenderGpu,
    /// JPEG compression/encoding failure.
    EncodeJpeg,
    /// Output file write failure.
    WriteOutput,
    /// Unexpected panic caught during image processing.
    Panic,
}

/// Sanitizes and flattens an error message into a single line, trimming whitespace and joining lines with spaces.
#[must_use]
pub fn sanitize_error_message(err_msg: &str) -> String {
    err_msg
        .lines()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Outcome for a failed image item within a batch job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatchItemFailure {
    /// Source file path that failed.
    pub input_path: PathBuf,
    /// Specific failure category.
    pub kind: BatchErrorKind,
    /// Descriptive error message explaining the failure.
    pub error_message: String,
    /// Time spent before failure occurred in milliseconds.
    pub elapsed_ms: f32,
}

impl BatchItemFailure {
    /// Creates a new failure record with an automatically sanitized and flattened single-line error message.
    #[must_use]
    pub fn new(
        input_path: PathBuf,
        kind: BatchErrorKind,
        error_message: impl AsRef<str>,
        elapsed_ms: f32,
    ) -> Self {
        Self {
            input_path,
            kind,
            error_message: sanitize_error_message(error_message.as_ref()),
            elapsed_ms,
        }
    }
}

/// Outcome of an individual image processing attempt.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BatchItemReport {
    /// Image developed and written to disk successfully.
    Success(BatchItemSuccess),
    /// Image failed to decode or process.
    Failure(BatchItemFailure),
    /// Image skipped because output file already exists and `overwrite == false`.
    Skipped {
        input_path: PathBuf,
        output_path: PathBuf,
    },
}

/// Aggregate performance and tally summary for a completed batch job.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BatchSummary {
    /// Total candidate input files discovered.
    pub total_discovered: usize,
    /// Number of successfully developed and saved images.
    pub succeeded: usize,
    /// Number of images that failed processing.
    pub failed: usize,
    /// Number of images skipped because output already exists.
    pub skipped: usize,
    /// Cumulative Megapixels processed across all successful items.
    pub total_megapixels: f64,
    /// Total bytes written to destination directory.
    pub total_bytes_written: usize,
    /// Total wall-clock duration of the batch run in milliseconds.
    pub total_duration_ms: f32,
    /// Overall throughput across the entire batch run in Megapixels per second.
    pub aggregate_throughput_mp_s: f64,
    /// Per-file outcome reports.
    pub items: Vec<BatchItemReport>,
}

impl BatchSummary {
    /// Returns an iterator over all failed items in the batch.
    pub fn failures(&self) -> impl Iterator<Item = &BatchItemFailure> {
        self.items.iter().filter_map(|item| match item {
            BatchItemReport::Failure(fail) => Some(fail),
            BatchItemReport::Success(_) | BatchItemReport::Skipped { .. } => None,
        })
    }

    /// Formats the batch summary as a clean, structured terminal report.
    #[must_use]
    pub fn to_pretty_string(&self) -> String {
        let mut out = String::new();
        let whole_kb = self.total_bytes_written / crate::constants::BYTES_PER_KIB;
        let frac_kb = (self.total_bytes_written % crate::constants::BYTES_PER_KIB) * DECIMAL_BASE
            / crate::constants::BYTES_PER_KIB;
        let duration_s = (f64::from(self.total_duration_ms)) / MILLIS_PER_SECOND_F64;
        if let Err(err) = write!(
            out,
            "{div}Filmic Batch Image Processing Summary\n{div}\
             Total Discovered:   {}\n\
             Succeeded:          {}\n\
             Failed:             {}\n\
             Skipped:            {}\n\
             Total Megapixels:   {:.2} MP\n\
             Total Written:      {whole_kb}.{frac_kb} KB\n\
             Total Duration:     {duration_s:.2}s\n\
             Aggregate Speed:    {:.2} MP/s\n\
             {div}",
            self.total_discovered,
            self.succeeded,
            self.failed,
            self.skipped,
            self.total_megapixels,
            self.aggregate_throughput_mp_s,
            div = crate::constants::BOX_DIVIDER_NL,
        ) {
            log::warn!("Formatting error: {err}");
        }
        if self.failed > 0 {
            out.push_str("Failures:\n");
            for fail in self.failures() {
                if let Err(err) = writeln!(
                    out,
                    "  ✖ {}: [{:?}] {}",
                    fail.input_path.display(),
                    fail.kind,
                    fail.error_message
                ) {
                    log::warn!("Formatting error: {err}");
                }
            }
            out.push_str(crate::constants::BOX_DIVIDER_NL);
        }
        out
    }
}

/// Recursively scans paths, collecting all supported RAW, DNG, JPEG, and PNG images.
///
/// # Errors
///
/// Returns a descriptive error if path access fails.
pub fn discover_input_files(inputs: &[PathBuf]) -> Result<Vec<PathBuf>, String> {
    let mut discovered = Vec::new();
    for input in inputs {
        if input.is_file() {
            if is_supported_image_extension(input) {
                discovered.push(input.clone());
            } else {
                return Err(format!(
                    "Unsupported input image format '{}'",
                    input.display()
                ));
            }
        } else if input.is_dir() {
            scan_directory_recursive(input, &mut discovered);
        } else {
            return Err(format!(
                "Input path '{}' does not exist or is inaccessible",
                input.display()
            ));
        }
    }
    discovered.sort();
    discovered.dedup();
    Ok(discovered)
}

const SUPPORTED_IMAGE_EXTENSIONS: &[&str] = &[
    "dng", "raw", "nef", "cr2", "cr3", "arw", "rw2", "orf", "pef", "raf", "rwl", "3fr", "srw",
    "crw", "jpg", "jpeg", "png", "tif", "tiff", "webp", "jxl", "exr", "pfm", "hdr", "rgbe",
];

/// Output file format produced by [`execute_batch_with_options`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BatchOutputFormat {
    /// Baseline optimized 8-bit JPEG (`.jpg`).
    #[default]
    Jpeg,
    /// Lossy/lossless 8-bit WebP (`.webp`).
    Webp,
    /// Hardware-SIMD 8-bit JPEG XL (`.jxl`).
    Jxl,
    /// Lossless 8-bit PNG (`.png`).
    Png,
    /// Genuine 16-bit lossless PNG (`.png`).
    Png16,
    /// Genuine 16-bit lossless Deflate TIFF (`.tif`).
    Tiff16,
    /// Genuine 16-bit JPEG XL (`.jxl`).
    Jxl16,
}

impl BatchOutputFormat {
    /// Canonical lowercase file extension without leading dot.
    #[must_use]
    pub const fn file_extension(self) -> &'static str {
        match self {
            Self::Jpeg => "jpg",
            Self::Webp => "webp",
            Self::Jxl | Self::Jxl16 => "jxl",
            Self::Png | Self::Png16 => "png",
            Self::Tiff16 => "tif",
        }
    }
}

const DEFAULT_FALLBACK_EXTENSION_TAG: &str = "ext";

fn is_supported_image_extension(path: &Path) -> bool {
    let Some(ext_os) = path.extension() else {
        return false;
    };
    let Some(ext) = ext_os.to_str() else {
        return false;
    };
    let lower = ext.to_ascii_lowercase();
    SUPPORTED_IMAGE_EXTENSIONS.contains(&lower.as_str())
}

const MAX_DIRECTORY_SCAN_DEPTH: usize = 64;
const DEFAULT_OUTPUT_STEM: &str = DEFAULT_FALLBACK_FILE_STEM;
const JPEG_EXTENSION: &str = "jpg";

fn scan_directory_recursive(root_dir: &Path, list: &mut Vec<PathBuf>) {
    use std::collections::HashSet;

    let mut stack: Vec<(PathBuf, usize)> = vec![(root_dir.to_path_buf(), 0)];
    let mut visited_canonical: HashSet<PathBuf> = HashSet::new();

    if let Ok(canonical) = fs::canonicalize(root_dir) {
        visited_canonical.insert(canonical);
    }

    while let Some((current_dir, depth)) = stack.pop() {
        if depth >= MAX_DIRECTORY_SCAN_DEPTH {
            log::warn!(
                "Directory recursion limit ({MAX_DIRECTORY_SCAN_DEPTH}) exceeded at '{}', skipping subdirectories",
                current_dir.display()
            );
            continue;
        }

        let entries = match fs::read_dir(&current_dir) {
            Ok(iter) => iter,
            Err(err) => {
                log::warn!(
                    "Failed to read directory '{}': {}",
                    current_dir.display(),
                    sanitize_error_message(&err.to_string())
                );
                continue;
            }
        };

        for entry_res in entries {
            let entry = match entry_res {
                Ok(e) => e,
                Err(err) => {
                    log::warn!(
                        "Directory traversal error: {}",
                        sanitize_error_message(&err.to_string())
                    );
                    continue;
                }
            };

            let path = entry.path();
            let file_type = match entry.file_type() {
                Ok(ft) => ft,
                Err(err) => {
                    log::warn!(
                        "Failed to inspect file type for '{}': {}",
                        path.display(),
                        sanitize_error_message(&err.to_string())
                    );
                    continue;
                }
            };

            let is_dir = file_type.is_dir() || (file_type.is_symlink() && path.is_dir());
            let is_file = file_type.is_file() || (file_type.is_symlink() && path.is_file());

            if is_dir {
                if let Ok(canonical) = fs::canonicalize(&path) {
                    if visited_canonical.insert(canonical) {
                        stack.push((path, depth + 1));
                    } else {
                        log::warn!(
                            "Cycle or duplicate directory symlink ignored: '{}'",
                            path.display()
                        );
                    }
                } else if !file_type.is_symlink() {
                    stack.push((path, depth + 1));
                }
            } else if is_file && is_supported_image_extension(&path) {
                list.push(path);
            }
        }
    }
}

/// Computes the output JPEG file path for an input image in the batch output directory.
#[must_use]
pub fn compute_output_path(input_path: &Path, output_dir: &Path) -> PathBuf {
    compute_output_path_with_ext(input_path, output_dir, JPEG_EXTENSION)
}

/// Computes the output file path with extension `ext` for an input image in `output_dir`.
#[must_use]
pub fn compute_output_path_with_ext(input_path: &Path, output_dir: &Path, ext: &str) -> PathBuf {
    let stem = input_path
        .file_stem()
        .and_then(|s| {
            let s_lossy = s.to_string_lossy();
            let trimmed = s_lossy.trim();
            let trimmed_no_dots = trimmed.trim_matches('.');
            let is_dot_ext = trimmed.starts_with('.')
                && is_supported_image_extension(&PathBuf::from(format!("a{trimmed}")));
            if trimmed_no_dots.is_empty() || is_dot_ext {
                None
            } else {
                Some(trimmed.to_string())
            }
        })
        .unwrap_or_else(|| DEFAULT_OUTPUT_STEM.to_string());

    output_dir.join(format!("{stem}.{ext}"))
}

/// Computes unique, collision-free output paths with extension `ext` for all discovered batch inputs.
#[must_use]
pub fn plan_batch_output_paths_with_ext(
    discovered: &[PathBuf],
    output_dir: &Path,
    ext: &str,
) -> Vec<PathBuf> {
    use std::collections::HashSet;

    let mut planned = Vec::with_capacity(discovered.len());
    let mut used_paths = HashSet::with_capacity(discovered.len());

    for path in discovered {
        let base_out = compute_output_path_with_ext(path, output_dir, ext);
        if used_paths.insert(base_out.clone()) {
            planned.push(base_out);
            continue;
        }

        let ext_tag_owned = path.extension().and_then(|e| e.to_str()).map_or_else(
            || DEFAULT_FALLBACK_EXTENSION_TAG.to_string(),
            str::to_ascii_lowercase,
        );
        let ext_tag = ext_tag_owned.as_str();
        let parent = base_out.parent().unwrap_or(output_dir);
        let base_stem = base_out
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(DEFAULT_OUTPUT_STEM);

        let ext_candidate = parent.join(format!("{base_stem}_{ext_tag}.{ext}"));
        if used_paths.insert(ext_candidate.clone()) {
            planned.push(ext_candidate);
            continue;
        }

        let mut index = INITIAL_COLLISION_INDEX;
        loop {
            let indexed_candidate = parent.join(format!("{base_stem}_{ext_tag}_{index}.{ext}"));
            if used_paths.insert(indexed_candidate.clone()) {
                planned.push(indexed_candidate);
                break;
            }
            index = index.saturating_add(1);
        }
    }

    planned
}

const DEFAULT_PARALLELISM_FALLBACK: usize = 4;
const ENV_RAYON_NUM_THREADS: &str = "RAYON_NUM_THREADS";
const ENV_CARGO_BUILD_JOBS: &str = "CARGO_BUILD_JOBS";

fn parse_positive_env_usize(var_name: &str) -> Option<usize> {
    let Ok(val) = std::env::var(var_name) else {
        return None;
    };
    let Ok(n) = val.trim().parse::<usize>() else {
        return None;
    };
    (n > 0).then_some(n)
}

/// Resolves the effective worker thread count for parallel batch processing.
///
/// Precedence order:
/// 1. Explicitly requested thread count (`requested > 0`)
/// 2. `RAYON_NUM_THREADS` environment variable (`> 0`)
/// 3. `CARGO_BUILD_JOBS` environment variable (`> 0`)
/// 4. System hardware parallelism via [`std::thread::available_parallelism`] (fallback: 4)
#[must_use]
pub fn resolve_effective_thread_count(requested: Option<usize>) -> usize {
    let raw = requested
        .filter(|&n| n > 0)
        .or_else(|| parse_positive_env_usize(ENV_RAYON_NUM_THREADS))
        .or_else(|| parse_positive_env_usize(ENV_CARGO_BUILD_JOBS))
        .unwrap_or_else(|| {
            std::thread::available_parallelism()
                .map_or(DEFAULT_PARALLELISM_FALLBACK, std::num::NonZeroUsize::get)
        });
    raw.clamp(MIN_CONCURRENT_BATCH_THREADS, MAX_CONCURRENT_BATCH_THREADS)
}

/// Accumulator for aggregate batch processing execution metrics.
#[derive(Debug, Default)]
struct BatchMetricsAccumulator {
    succeeded: usize,
    failed: usize,
    skipped: usize,
    total_megapixels: f64,
    total_bytes_written: usize,
}

impl BatchMetricsAccumulator {
    fn accumulate(items: &[BatchItemReport]) -> Self {
        let mut acc = Self::default();
        for item in items {
            match item {
                BatchItemReport::Success(succ) => {
                    acc.succeeded += 1;
                    acc.total_megapixels += succ.megapixels;
                    acc.total_bytes_written += succ.bytes_written;
                }
                BatchItemReport::Failure(_) => {
                    acc.failed += 1;
                }
                BatchItemReport::Skipped { .. } => {
                    acc.skipped += 1;
                }
            }
        }
        acc
    }
}

/// Executes a batch processing job over all files defined in [`BatchConfig`].
///
/// Progress updates can optionally be received via `progress_fn`.
///
/// # Errors
///
/// Returns a `String` if directory discovery or creation fails.
pub fn execute_batch<F>(
    config: &BatchConfig,
    progress_fn: Option<&F>,
) -> Result<BatchSummary, String>
where
    F: Fn(&BatchItemReport, usize, usize) + Send + Sync,
{
    execute_batch_with_options(config, BatchOutputFormat::Jpeg, None, progress_fn)
}

/// Optional per-run execution parameters for [`execute_batch_with_run_options`].
#[derive(Debug, Clone, Copy, Default)]
pub struct BatchOptions<'a> {
    /// Encoded output file format (`.jpg`, `.webp`, `.jxl`, `.png`, 16-bit PNG/TIFF/JXL).
    pub output_format: BatchOutputFormat,
    /// Optional thread-scoped custom `.cube` 3D LUT applied without mutating global state.
    pub custom_lut: Option<&'a crate::presets::ActiveCustomLut>,
    /// Optional 41-band optical glass filter deferred until each item's working space
    /// (`Linear Rec.2020` for RAW/DNG/Display P3 vs `Linear Rec.709` for SDR JPEG/PNG) is known.
    pub glass_filter: Option<crate::color_science::SpectralGlassFilter>,
    /// Optional physical 9-exponential optical mist diffusion profile and strength (`0.0..=1.0`).
    pub optical_mist: Option<(crate::color_science::OpticalMistProfile, f32)>,
    /// When `true`, scrubs all non-allowlisted metadata from every encoded output (fail-closed).
    pub strip_metadata: bool,
    /// Optional explicit `2×2` Bayer `--demosaic` override for scene-linear RAW/DNG batch items.
    pub raw_options: crate::capture::develop::RawDevelopOptions,
    /// Optional explicit `--hilite-*` override applied to RAW/DNG batch items (rejected on non-RAW).
    pub hlrecon_override: Option<raw_develop::HlreconConfig>,
}

/// Executes a batch processing job with explicit [`BatchOutputFormat`] (`.jpg`, `.webp`, `.jxl`,
/// `.png`, 16-bit PNG/TIFF/JXL) and an optional thread-scoped custom `.cube` LUT (zero global
/// state mutation).
///
/// # Errors
///
/// Returns a `String` if directory discovery, creation, or worker pool initialization fails.
pub fn execute_batch_with_options<F>(
    config: &BatchConfig,
    output_format: BatchOutputFormat,
    custom_lut: Option<&crate::presets::ActiveCustomLut>,
    progress_fn: Option<&F>,
) -> Result<BatchSummary, String>
where
    F: Fn(&BatchItemReport, usize, usize) + Send + Sync,
{
    execute_batch_with_run_options(
        config,
        BatchOptions {
            output_format,
            custom_lut,
            ..BatchOptions::default()
        },
        progress_fn,
    )
}

/// Executes a batch processing job with explicit [`BatchOptions`] (output format, thread-scoped
/// custom `.cube` LUT, and per-item working-space-aware optical glass filtration).
///
/// # Errors
///
/// Returns a `String` if directory discovery, creation, or worker pool initialization fails.
pub fn execute_batch_with_run_options<F>(
    config: &BatchConfig,
    options: BatchOptions<'_>,
    progress_fn: Option<&F>,
) -> Result<BatchSummary, String>
where
    F: Fn(&BatchItemReport, usize, usize) + Send + Sync,
{
    if !(MIN_BATCH_JPEG_QUALITY..=MAX_BATCH_JPEG_QUALITY).contains(&config.quality) {
        return Err(format!(
            "Invalid batch JPEG quality {}. Quality must be between {MIN_BATCH_JPEG_QUALITY} and {MAX_BATCH_JPEG_QUALITY}.",
            config.quality
        ));
    }

    let total_stopwatch = Stopwatch::start();
    let discovered = discover_input_files(&config.input_paths)?;

    if !config.output_dir.exists() {
        fs::create_dir_all(&config.output_dir).map_err(|e| {
            format!(
                "Failed to create output directory '{}': {}",
                config.output_dir.display(),
                sanitize_error_message(&e.to_string())
            )
        })?;
    }

    let planned_outputs = plan_batch_output_paths_with_ext(
        &discovered,
        &config.output_dir,
        options.output_format.file_extension(),
    );
    let work_items: Vec<(&PathBuf, &PathBuf)> = discovered.iter().zip(&planned_outputs).collect();
    let total = work_items.len();
    let counter = AtomicUsize::new(0);

    let run_one = |(file_path, output_path): &(&PathBuf, &PathBuf)| {
        let report = match process_single_item(file_path, output_path, config, options) {
            Ok(rep) => rep,
            Err(fail) => BatchItemReport::Failure(fail),
        };
        let current = counter.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(cb) = progress_fn
            && let Err(payload) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                cb(&report, current, total);
            }))
        {
            let panic_msg = extract_panic_message(&*payload);
            log::error!("Batch progress callback panicked: {panic_msg}");
        }
        report
    };

    #[cfg(not(target_arch = "wasm32"))]
    let items: Vec<BatchItemReport> = {
        let effective_threads = resolve_effective_thread_count(config.threads);
        let pool = rayon::ThreadPoolBuilder::new()
            .num_threads(effective_threads)
            .build()
            .map_err(|e| {
                format!(
                    "Failed to build Rayon threadpool: {}",
                    sanitize_error_message(&e.to_string())
                )
            })?;
        pool.install(|| work_items.par_iter().map(run_one).collect())
    };
    #[cfg(target_arch = "wasm32")]
    let items: Vec<BatchItemReport> = {
        let requested = resolve_effective_thread_count(config.threads);
        log::debug!("wasm32 batch executing sequentially (requested {requested} worker(s))");
        work_items.iter().map(run_one).collect()
    };

    Ok(summarize_batch_items(
        items,
        total,
        total_stopwatch.elapsed_ms(),
    ))
}

/// Aggregates per-item [`BatchItemReport`] telemetry into a [`BatchSummary`] with accurate
/// total megapixels, written byte count, and aggregate throughput.
#[must_use]
pub fn summarize_batch_items(
    items: Vec<BatchItemReport>,
    total_discovered: usize,
    total_duration_ms: f32,
) -> BatchSummary {
    let metrics = BatchMetricsAccumulator::accumulate(&items);
    let total_seconds = f64::from(total_duration_ms) / MILLIS_PER_SECOND_F64;
    let aggregate_throughput_mp_s = if total_seconds > 0.0 {
        metrics.total_megapixels / total_seconds
    } else {
        0.0
    };
    BatchSummary {
        total_discovered,
        succeeded: metrics.succeeded,
        failed: metrics.failed,
        skipped: metrics.skipped,
        total_megapixels: metrics.total_megapixels,
        total_bytes_written: metrics.total_bytes_written,
        total_duration_ms,
        aggregate_throughput_mp_s,
        items,
    }
}

#[cfg(test)]
mod tests;
