//! Integration tests for the Filmic batch image processing engine and DNG pipeline.
//!
//! Validates parallel Rayon execution, error isolation, overwrite skipping,
//! emulsion overrides in bulk processing, and DNG inspection.

use std::{
    fs,
    path::{Path, PathBuf},
};

use filmic_engine::{
    color_science::{
        bleach_bypass::BleachBypassMode, infrared::InfraredMode, solarization::SolarizationMode,
        toning::DarkroomToner,
    },
    constants::JPEG_SOI_MARKER,
    pipeline::{
        batch::{
            BatchConfig, BatchErrorKind, BatchItemFailure, BatchItemReport, compute_output_path,
            discover_input_files, execute_batch, resolve_effective_thread_count,
            sanitize_error_message,
        },
        dng_inspect::inspect_dng_bytes,
    },
    recipe::FilmRecipe,
};

const TEST_IMG_WIDTH: u32 = 48;
const TEST_IMG_HEIGHT: u32 = 48;
const TEST_TINY_DIM: u32 = 16;
const TEST_BATCH_SIZE: usize = 4;
const DEFAULT_QUALITY: u8 = 90;
const CUSTOM_ZONE_GAMMA: f32 = 1.35;
const CUSTOM_BLEACH_INTENSITY: f32 = 0.75;
const CUSTOM_INFRARED_INTENSITY: f32 = 0.85;

struct TempBatchDirGuard {
    path: PathBuf,
}

impl TempBatchDirGuard {
    fn new(suffix: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("filmic_batch_{suffix}_{}", std::process::id()));
        match fs::remove_dir_all(&path) {
            Ok(()) => (),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
            Err(err) => {
                eprintln!(
                    "Notice: could not clear preexisting temp dir {}: {err}",
                    path.display()
                );
            }
        }
        fs::create_dir_all(&path).expect("failed to create temp batch dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempBatchDirGuard {
    fn drop(&mut self) {
        match fs::remove_dir_all(&self.path) {
            Ok(()) => (),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => (),
            Err(err) => {
                eprintln!(
                    "Notice: failed to clean up temp batch dir {}: {err}",
                    self.path.display()
                );
            }
        }
    }
}

fn create_test_rgb_image(width: u32, height: u32) -> image::RgbImage {
    let mut img = image::RgbImage::new(width, height);
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        let r = u8::try_from(((x * 255) / width.max(1)).min(255)).unwrap_or(0);
        let g = u8::try_from(((y * 255) / height.max(1)).min(255)).unwrap_or(0);
        let b = u8::try_from((((x + y) * 128) / (width + height).max(1)).min(255)).unwrap_or(0);
        *pixel = image::Rgb([r, g, b]);
    }
    img
}

#[test]
fn test_batch_parallel_execution_and_error_isolation() {
    let guard = TempBatchDirGuard::new("parallel_isolation");
    let in_dir = guard.path().join("inputs");
    let out_dir = guard.path().join("outputs");
    fs::create_dir_all(&in_dir).expect("create inputs dir");

    let mut expected_files = Vec::new();
    for i in 0..TEST_BATCH_SIZE {
        let img = create_test_rgb_image(TEST_IMG_WIDTH, TEST_IMG_HEIGHT);
        let file_path = in_dir.join(format!("photo_{i}.png"));
        img.save(&file_path).expect("must save valid png");
        expected_files.push(file_path);
    }

    // Add 1 corrupted file to verify error isolation
    let corrupt_file = in_dir.join("corrupt_image.png");
    fs::write(&corrupt_file, b"NOT_A_VALID_PNG_HEADER_DATA").expect("must write corrupt file");

    let config = BatchConfig {
        input_paths: vec![in_dir],
        output_dir: out_dir.clone(),
        recipe: FilmRecipe::default(),
        quality: DEFAULT_QUALITY,
        overwrite: true,
        threads: Some(2),
    };

    let summary = execute_batch(&config, None::<&fn(&BatchItemReport, usize, usize)>)
        .expect("batch execution should succeed even with corrupted items");

    assert_eq!(
        summary.total_discovered,
        TEST_BATCH_SIZE + 1,
        "should discover all 4 valid + 1 corrupt image"
    );
    assert_eq!(
        summary.succeeded, TEST_BATCH_SIZE,
        "all 4 valid images must succeed"
    );
    assert_eq!(summary.failed, 1, "exactly 1 image must fail");
    assert_eq!(summary.skipped, 0, "0 images skipped when overwrite=true");
    assert!(
        summary.total_bytes_written > 0,
        "must have written output bytes"
    );
    assert!(
        summary.total_megapixels > 0.0,
        "must have processed non-zero megapixels"
    );

    // Verify all 4 valid output files exist and are valid JPEGs
    for i in 0..TEST_BATCH_SIZE {
        let expected_out = out_dir.join(format!("photo_{i}.jpg"));
        assert!(
            expected_out.exists(),
            "output file {expected_out:?} must exist"
        );
        let bytes = fs::read(&expected_out).expect("must read output jpeg");
        assert!(
            bytes.starts_with(&JPEG_SOI_MARKER),
            "output must be valid JPEG"
        );
    }

    // Verify formatted summary output
    let report_text = summary.to_pretty_string();
    assert!(
        report_text.contains("Filmic Batch Image Processing Summary"),
        "report must contain header"
    );
    assert!(
        report_text.contains("Failures:"),
        "report must display failure section"
    );
    assert!(
        report_text.contains("corrupt_image.png"),
        "report must name the failed file"
    );
}

#[test]
fn test_batch_overwrite_skipping() {
    let guard = TempBatchDirGuard::new("overwrite_skipping");
    let in_dir = guard.path().join("inputs");
    let out_dir = guard.path().join("outputs");
    fs::create_dir_all(&in_dir).expect("create inputs dir");

    let img = create_test_rgb_image(TEST_IMG_WIDTH, TEST_IMG_HEIGHT);
    let file_path = in_dir.join("single.png");
    img.save(&file_path).expect("must save single png");

    let initial_config = BatchConfig {
        input_paths: vec![in_dir.clone()],
        output_dir: out_dir.clone(),
        recipe: FilmRecipe::default(),
        quality: DEFAULT_QUALITY,
        overwrite: false,
        threads: Some(1),
    };

    // First run: processes image
    let summary1 = execute_batch(&initial_config, None::<&fn(&BatchItemReport, usize, usize)>)
        .expect("initial batch run must succeed");
    assert_eq!(summary1.succeeded, 1);
    assert_eq!(summary1.skipped, 0);

    // Second run with overwrite=false: should skip existing output
    let summary2 = execute_batch(&initial_config, None::<&fn(&BatchItemReport, usize, usize)>)
        .expect("second batch run must succeed");
    assert_eq!(summary2.succeeded, 0);
    assert_eq!(summary2.skipped, 1);

    // Third run with overwrite=true: should re-process
    let overwrite_config = BatchConfig {
        overwrite: true,
        ..initial_config
    };
    let summary3 = execute_batch(
        &overwrite_config,
        None::<&fn(&BatchItemReport, usize, usize)>,
    )
    .expect("third batch run with overwrite must succeed");
    assert_eq!(summary3.succeeded, 1);
    assert_eq!(summary3.skipped, 0);
}

#[test]
fn test_batch_emulsion_overrides() {
    let guard = TempBatchDirGuard::new("emulsion_overrides");
    let in_dir = guard.path().join("inputs");
    let out_dir = guard.path().join("outputs");
    fs::create_dir_all(&in_dir).expect("create inputs dir");

    let img = create_test_rgb_image(TEST_IMG_WIDTH, TEST_IMG_HEIGHT);
    let file_path = in_dir.join("film_frame.jpg");
    let jpeg_bytes = {
        let mut buf = std::io::Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Jpeg)
            .expect("encode test jpeg");
        buf.into_inner()
    };
    fs::write(&file_path, &jpeg_bytes).expect("must save input jpeg");

    let recipe = FilmRecipe {
        bleach_bypass_mode: BleachBypassMode::Full100,
        bleach_bypass_intensity: CUSTOM_BLEACH_INTENSITY,
        infrared_mode: InfraredMode::AerochromeEir,
        infrared_intensity: CUSTOM_INFRARED_INTENSITY,
        darkroom_toner: DarkroomToner::Cyanotype,
        solarization_mode: SolarizationMode::Subtle,
        hd_gamma: CUSTOM_ZONE_GAMMA,
        ..FilmRecipe::default()
    };

    let config = BatchConfig {
        input_paths: vec![file_path],
        output_dir: out_dir.clone(),
        recipe,
        quality: DEFAULT_QUALITY,
        overwrite: true,
        threads: Some(0), // tests num_threads(0).max(1) clamp
    };

    let summary = execute_batch(&config, None::<&fn(&BatchItemReport, usize, usize)>)
        .expect("batch execution with emulsion overrides and thread clamp must succeed");

    assert_eq!(summary.succeeded, 1);
    assert_eq!(summary.failed, 0);
    let developed_path = out_dir.join("film_frame.jpg");
    assert!(developed_path.exists());
    let file_data = fs::read(&developed_path).expect("must read developed frame");
    assert!(file_data.starts_with(&JPEG_SOI_MARKER));
}

#[test]
fn test_discover_input_files_unsupported_format_error() {
    let guard = TempBatchDirGuard::new("unsupported_error");
    let unsupported_txt = guard.path().join("notes.txt");
    fs::write(&unsupported_txt, b"Just some notes, not an image").expect("must write txt");

    let res = discover_input_files(&[unsupported_txt]);
    assert!(
        res.is_err(),
        "discovering explicit non-image file must return an error"
    );
    let err_msg = res.unwrap_err();
    assert!(
        err_msg.contains("Unsupported input image format"),
        "error message must describe unsupported format: {err_msg}"
    );
}

#[test]
fn test_dng_inspection_roundtrip() {
    let tiff_bytes: [u8; 8] = [b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00];
    let inspect_res = inspect_dng_bytes(&tiff_bytes);
    // Since this is a minimal 8-byte container with EOF at IFD offset, it should return a structured report or error without panic
    match inspect_res {
        Ok(info) => {
            assert!(info.to_pretty_string().contains("DNG Container"));
        }
        Err(err) => {
            assert_ne!(err.to_string(), "");
        }
    }
}

#[test]
fn test_batch_failures_iterator_and_error_kinds() {
    let guard = TempBatchDirGuard::new("failures_iter");
    let in_dir = guard.path().join("inputs");
    let out_dir = guard.path().join("outputs");
    fs::create_dir_all(&in_dir).expect("create inputs dir");

    let bad_img = in_dir.join("corrupt.png");
    fs::write(&bad_img, b"CORRUPTED_NOT_A_PNG_PAYLOAD").expect("write corrupt file");

    let config = BatchConfig {
        input_paths: vec![in_dir],
        output_dir: out_dir,
        recipe: FilmRecipe::default(),
        quality: DEFAULT_QUALITY,
        overwrite: true,
        threads: Some(1),
    };

    let summary = execute_batch(&config, None::<&fn(&BatchItemReport, usize, usize)>)
        .expect("batch execution should succeed even with failures");

    assert_eq!(summary.failed, 1);
    let failures: Vec<&BatchItemFailure> = summary.failures().collect();
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].kind, BatchErrorKind::Decode);
    assert!(
        failures[0].error_message.contains("decode failed")
            || failures[0].error_message.contains("Decode error")
    );
}

static ENV_MUTEX: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn test_batch_resolve_effective_thread_count() {
    let env_lock = ENV_MUTEX.lock().expect("must acquire env mutex lock");
    // Some(0) must clamp to >= 1 threads
    let threads_zero = resolve_effective_thread_count(Some(0));
    assert!(threads_zero >= 1, "0 threads must resolve to >= 1");

    // Explicit count > 0 must be respected
    let threads_four = resolve_effective_thread_count(Some(4));
    assert_eq!(threads_four, 4);

    // None must resolve to >= 1 threads
    let threads_none = resolve_effective_thread_count(None);
    assert!(threads_none >= 1, "None must resolve to >= 1");
    drop(env_lock);
}

#[test]
fn test_batch_resolve_thread_count_cargo_build_jobs() {
    let env_lock = ENV_MUTEX.lock().expect("must acquire env mutex lock");
    // SAFETY: Mutating test environment variables in bounded scope with mutex lock
    unsafe {
        std::env::remove_var("RAYON_NUM_THREADS");
        std::env::set_var("CARGO_BUILD_JOBS", "3");
    }
    let count = resolve_effective_thread_count(None);
    assert_eq!(
        count, 3,
        "CARGO_BUILD_JOBS=3 must resolve when RAYON_NUM_THREADS is unset"
    );
    // SAFETY: Restoring test environment variable
    unsafe {
        std::env::remove_var("CARGO_BUILD_JOBS");
    }
    drop(env_lock);
}

#[test]
fn test_batch_panic_isolation_mapping() {
    let guard = TempBatchDirGuard::new("panic_isolation");
    let in_dir = guard.path().join("inputs");
    let out_dir = guard.path().join("outputs");
    fs::create_dir_all(&in_dir).expect("create inputs dir");

    let panic_file = in_dir.join("corrupt_header.raw");
    fs::write(&panic_file, b"MALFORMED_HEADER_DATA_NOT_A_VALID_IMAGE")
        .expect("write panic test file");

    let config = BatchConfig {
        input_paths: vec![in_dir],
        output_dir: out_dir,
        recipe: FilmRecipe::default(),
        quality: DEFAULT_QUALITY,
        overwrite: true,
        threads: Some(1),
    };

    let summary = execute_batch(&config, None::<&fn(&BatchItemReport, usize, usize)>)
        .expect("batch execution must isolate failures");
    assert_eq!(summary.failed, 1);
    let failures: Vec<&BatchItemFailure> = summary.failures().collect();
    assert_eq!(failures.len(), 1);
    assert!(
        failures[0].kind == BatchErrorKind::Decode || failures[0].kind == BatchErrorKind::Panic,
        "failure kind must be Decode or Panic, got {:?}",
        failures[0].kind
    );
}

#[test]
fn test_multiline_error_message_sanitization() {
    let multiline_err = "Decode error occurred:\n  corrupted chunk at byte 1024\n  expected valid TIFF tag header\n";
    let sanitized = sanitize_error_message(multiline_err);
    assert_eq!(
        sanitized,
        "Decode error occurred: corrupted chunk at byte 1024 expected valid TIFF tag header"
    );

    let empty_err = "   \n\n\t  \n";
    let sanitized_empty = sanitize_error_message(empty_err);
    assert_eq!(sanitized_empty, "");

    let single_line = "Image dimensions overflow: 65536x65536";
    let sanitized_single = sanitize_error_message(single_line);
    assert_eq!(sanitized_single, "Image dimensions overflow: 65536x65536");

    let failure = BatchItemFailure::new(
        PathBuf::from("test/corrupted.dng"),
        BatchErrorKind::Decode,
        multiline_err,
        12.5,
    );
    assert_eq!(
        failure.error_message,
        "Decode error occurred: corrupted chunk at byte 1024 expected valid TIFF tag header"
    );
}

#[test]
fn test_scan_directory_symlink_cycle_termination() {
    let guard = TempBatchDirGuard::new("symlink_cycle");
    let base_dir = guard.path().join("base");
    let sub_dir = base_dir.join("sub");
    fs::create_dir_all(&sub_dir).expect("create sub directory");

    let img = create_test_rgb_image(16, 16);
    img.save(sub_dir.join("image.png")).expect("save image");

    // Create a symlink cycle: base/sub/loop_link -> base
    #[cfg(unix)]
    {
        let symlink_path = sub_dir.join("loop_link");
        if std::os::unix::fs::symlink(&base_dir, &symlink_path).is_ok() {
            let discovered =
                discover_input_files(&[base_dir]).expect("must terminate safely on cycle");
            assert_eq!(
                discovered.len(),
                1,
                "must only discover 1 file despite symlink cycle"
            );
        }
    }
}

#[test]
fn test_compute_output_path_empty_and_whitespace_stem() {
    let out_dir = std::env::temp_dir().join("filmic_batch_output");

    // Normal file
    let normal_path = PathBuf::from("photos/trip.png");
    let normal_out = compute_output_path(&normal_path, &out_dir);
    assert_eq!(normal_out, out_dir.join("trip.jpg"));

    // Dotfile without stem (e.g. `.dng`)
    let dotfile_path = PathBuf::from("photos/.dng");
    let dotfile_out = compute_output_path(&dotfile_path, &out_dir);
    assert_eq!(dotfile_out, out_dir.join("output.jpg"));

    // Whitespace stem
    let space_path = PathBuf::from("photos/   .jpg");
    let space_out = compute_output_path(&space_path, &out_dir);
    assert_eq!(space_out, out_dir.join("output.jpg"));
}

#[test]
fn test_batch_stem_collision_and_multi_ext_disambiguation() {
    let guard = TempBatchDirGuard::new("stem_collision");
    let in_dir = guard.path().join("inputs");
    let out_dir = guard.path().join("outputs");
    fs::create_dir_all(&in_dir).expect("create inputs dir");

    // 1 PNG and 1 JPG with identical stems
    let img = create_test_rgb_image(TEST_TINY_DIM, TEST_TINY_DIM);
    img.save(in_dir.join("photo.png")).expect("save photo.png");
    img.save(in_dir.join("photo.jpg")).expect("save photo.jpg");

    let config = BatchConfig {
        input_paths: vec![in_dir],
        output_dir: out_dir.clone(),
        recipe: FilmRecipe::default(),
        quality: 90,
        overwrite: true,
        threads: Some(2),
    };

    let summary = execute_batch(&config, None::<&fn(&BatchItemReport, usize, usize)>)
        .expect("batch execution must succeed");

    assert_eq!(summary.total_discovered, 2);
    assert_eq!(summary.succeeded, 2);
    assert_eq!(summary.failed, 0);

    // Verify both developed files exist independently without clobbering
    let out_files: Vec<_> = fs::read_dir(&out_dir)
        .expect("read out dir")
        .map(|e| e.expect("read dir entry").path())
        .collect();
    assert_eq!(
        out_files.len(),
        2,
        "both files must exist without collision overwrite"
    );
}

#[test]
fn test_panic_payload_extraction_and_sanitization() {
    let failure = BatchItemFailure::new(
        PathBuf::from("/photos/sample.jpg"),
        BatchErrorKind::Panic,
        "Caught unexpected panic during image processing: internal calculation failed\nmultiline dump\r\n",
        12.5,
    );
    assert_eq!(failure.kind, BatchErrorKind::Panic);
    assert!(!failure.error_message.contains('\n'));
    assert!(!failure.error_message.contains('\r'));
    assert_eq!(
        failure.error_message,
        "Caught unexpected panic during image processing: internal calculation failed multiline dump"
    );
}
