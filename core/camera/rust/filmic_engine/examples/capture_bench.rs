//! On-device capture-development profiler (developer tool, not shipped).
//!
//! Runs the exact app capture path (`develop_capture_file`) on a real DNG and prints per-stage
//! timings, plus standalone encoder/codec timings for the CPU stages:
//!
//! ```sh
//! cargo ndk -t arm64-v8a build --release -p filmic_engine --example capture_bench
//! adb push target/aarch64-linux-android/release/examples/capture_bench /data/local/tmp/
//! adb push FMC_….dng /data/local/tmp/in.dng
//! adb shell /data/local/tmp/capture_bench /data/local/tmp/in.dng 3
//! ```

use std::{process::ExitCode, time::Instant};

use filmic_engine::{
    FilmRecipe,
    api::capture::develop_capture_file,
    capture::{
        finishing::{
            AspectFrame, CaptureFinishing, FramingSpec, OutputResolution, PreviewExposureMatch,
        },
        transform::TiffOrientation,
    },
};

const DEFAULT_BENCH_RUNS: usize = 2;
const BENCH_JPEG_QUALITY: u8 = 95;
const BENCH_WEBP_QUALITY: u8 = 90;
const MILLIS_PER_SECOND: f64 = 1_000.0;
const BYTES_PER_MB: f64 = 1_000_000.0;

/// Prints `capture stage` timings always, and every `filmic_engine` / `gpu_compute` debug record
/// (with process-relative timestamps) when `FILMIC_BENCH_VERBOSE` is set.
struct StderrLogger;

static PROCESS_START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

fn verbose() -> bool {
    std::env::var_os("FILMIC_BENCH_VERBOSE").is_some()
}

impl log::Log for StderrLogger {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        let target = metadata.target();
        target.starts_with("filmic_engine") || target.starts_with("gpu_compute")
    }

    fn log(&self, record: &log::Record<'_>) {
        if !self.enabled(record.metadata()) {
            return;
        }
        let message = record.args().to_string();
        if message.starts_with("capture stage") {
            eprintln!("  {message}");
        } else if verbose() {
            let elapsed = PROCESS_START.get_or_init(Instant::now).elapsed();
            eprintln!(
                "    [{:>7.1} ms {} {}] {message}",
                elapsed.as_secs_f64() * MILLIS_PER_SECOND,
                record.level(),
                record.target()
            );
        }
    }

    fn flush(&self) {}
}

static LOGGER: StderrLogger = StderrLogger;

fn main() -> ExitCode {
    let _process_start = PROCESS_START.get_or_init(Instant::now);
    let mut args = std::env::args().skip(1);
    let Some(input) = args.next() else {
        eprintln!("usage: capture_bench <in.dng> [runs]");
        return ExitCode::FAILURE;
    };
    let runs: usize = args
        .next()
        .and_then(|r| r.parse().ok())
        .unwrap_or(DEFAULT_BENCH_RUNS);
    if let Err(err) = log::set_logger(&LOGGER) {
        eprintln!("failed to initialize logger: {err}");
        return ExitCode::FAILURE;
    }
    log::set_max_level(log::LevelFilter::Debug);

    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Native,
        gps: None,
        // `FILMIC_BENCH_TARGET_IRE=<mean luma>` reproduces the app's preview-matched exposure solve
        // against a viewfinder mean luma, to check how closely the developed frame lands on it.
        preview_exposure_match: std::env::var("FILMIC_BENCH_TARGET_IRE")
            .ok()
            .and_then(|value| value.parse::<f32>().ok())
            .map(|target_mean_luma_ire| PreviewExposureMatch {
                target_mean_luma_ire,
                preview_recipe_offset_ev: 0.0,
                target_luma_std_ire: std::env::var("FILMIC_BENCH_TARGET_STD_IRE")
                    .ok()
                    .and_then(|value| value.parse::<f32>().ok()),
            }),
    };
    for (ext, quality) in [("jpg", BENCH_JPEG_QUALITY), ("webp", BENCH_WEBP_QUALITY)] {
        for run in 0..runs {
            // Work on a copy: development rewrites and archives the source DNG in place.
            let work = format!("{input}.work.dng");
            if let Err(err) = std::fs::copy(&input, &work) {
                eprintln!("failed to copy {input} -> {work}: {err}");
                return ExitCode::FAILURE;
            }
            let out = format!("{input}.out.{ext}");
            eprintln!("{ext} run {run}:");
            let t = Instant::now();
            let developed = match develop_capture_file(
                work.clone(),
                out.clone(),
                FilmRecipe::default(),
                None,
                finishing,
                quality,
            ) {
                Ok(res) => res,
                Err(err) => {
                    if let Err(rm_err) = std::fs::remove_file(&work) {
                        eprintln!("  warning: failed to remove {work}: {rm_err}");
                    }
                    eprintln!("develop failed: {err}");
                    return ExitCode::FAILURE;
                }
            };
            let size = std::fs::metadata(&out).map_or(0, |m| m.len());
            let size_mb = f64::from(u32::try_from(size).unwrap_or(u32::MAX)) / BYTES_PER_MB;
            eprintln!(
                "  TOTAL {:.0} ms  backend={}  {}x{}  {size_mb:.2} MB  match={:+.2} EV  contrast={:+.2}  luma={:.1} IRE",
                t.elapsed().as_secs_f64() * MILLIS_PER_SECOND,
                developed.manifest.execution_backend,
                developed.manifest.width,
                developed.manifest.height,
                developed.exposure_match_ev,
                developed.contrast_match_delta,
                developed.manifest.scopes.mean_luma_ire,
            );
            if let Err(err) = std::fs::remove_file(&work) {
                eprintln!("  warning: failed to remove {work}: {err}");
            }
        }
    }
    ExitCode::SUCCESS
}
