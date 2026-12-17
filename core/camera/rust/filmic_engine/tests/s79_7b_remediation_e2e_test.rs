//! End-to-end CLI regression tests for Wave `S79.7b` Round-2 remediation:
//! - Framed `develop` & `batch` explicit `--format` overrides + `.exr`/`.pfm`/`.hdr` inputs
//! - Batch HDR directory discovery, real pixel/MP telemetry, and conflicting format guard
//! - Strict `filmic calibrate-chart` input validation & space-separated negative `--lambda`
//! - Zero silent drops for `--demosaic` / `--hilite-*` across all commands & framed DNG live path
//! - Per-frame timeline stock LUT switching in `filmic video develop` Cinema Log / PQ pipeline

mod s79_7b_test_support;

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use filmic_engine::{
    api::KeyframeEasing,
    cli::{ChartCalibrationInputFile, ChartPatchInput, run_from_args},
    pipeline::batch::{BatchItemReport, BatchSummary, discover_input_files},
    presets::FilmStockId,
    recipe::FilmRecipe,
    video_pipeline::{VideoGradeKeyframe, VideoGradeTimelineEnvelope},
};
use img_codecs::{ExrChromaticities, ExrCompressionMode, ExrSampleFormat};
use s79_7b_test_support::{
    BGRA_CHANNELS, IMG_H, IMG_W, VIDEO_FRAMES, VIDEO_H, VIDEO_W, write_synthetic_bayer_dng,
    write_synthetic_p010_stream, write_test_png,
};
use tempfile::TempDir;

const PNG_MAGIC: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const JPEG_MAGIC: [u8; 3] = [0xFF, 0xD8, 0xFF];
const P010_SHIFT: u32 = 6;
const EXR_TEST_W: u32 = 12;
const EXR_TEST_H: u32 = 8;

fn write_constant_chromatic_p010_stream(path: &Path, width: u32, height: u32, frames: u64) {
    let w = width as usize;
    let h = height as usize;
    let mut out = Vec::new();
    for _ in 0..frames {
        for y in 0..h {
            for x in 0..w {
                let y10 = (420_u16 + u16::try_from(x * 16 + y * 12).unwrap_or(0)).min(820);
                out.extend_from_slice(&(y10 << P010_SHIFT).to_le_bytes());
            }
        }
        for _uv_y in 0..h.div_ceil(2) {
            for _uv_x in 0..w.div_ceil(2) {
                let blue_diff: u16 = 340;
                let red_diff: u16 = 740;
                out.extend_from_slice(&(blue_diff << P010_SHIFT).to_le_bytes());
                out.extend_from_slice(&(red_diff << P010_SHIFT).to_le_bytes());
            }
        }
    }
    fs::write(path, &out).expect("write constant chromatic P010 stream");
}

fn write_synthetic_hdr_float_triplet(dir: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let mut pixels = Vec::with_capacity((EXR_TEST_W * EXR_TEST_H) as usize);
    for y in 0..EXR_TEST_H {
        for x in 0..EXR_TEST_W {
            let fx = f32::from(u16::try_from(x).expect("fits")) / 11.0;
            let fy = f32::from(u16::try_from(y).expect("fits")) / 7.0;
            pixels.push([0.12 + 0.85 * fx, 0.15 + 0.65 * fy, 0.10 + 0.45 * (1.0 - fx)]);
        }
    }
    let exr_path = dir.join("scene.exr");
    let pfm_path = dir.join("scene.pfm");
    let hdr_path = dir.join("scene.hdr");
    let exr_bytes = img_codecs::encode_linear_rgb_exr(
        &pixels,
        EXR_TEST_W,
        EXR_TEST_H,
        ExrSampleFormat::Half16,
        ExrCompressionMode::Piz,
        Some(ExrChromaticities::REC2020_D65),
    )
    .expect("encode synthetic EXR");
    let pfm_bytes =
        img_codecs::encode_pfm_rgb(&pixels, EXR_TEST_W, EXR_TEST_H).expect("encode synthetic PFM");
    let hdr_bytes = img_codecs::encode_radiance_hdr(&pixels, EXR_TEST_W, EXR_TEST_H)
        .expect("encode synthetic Radiance HDR");
    fs::write(&exr_path, exr_bytes).expect("write synthetic EXR");
    fs::write(&pfm_path, pfm_bytes).expect("write synthetic PFM");
    fs::write(&hdr_path, hdr_bytes).expect("write synthetic HDR");
    (exr_path, pfm_path, hdr_path)
}

fn sample_valid_four_patches() -> Vec<ChartPatchInput> {
    vec![
        ChartPatchInput {
            name: None,
            observed: [0.5, 0.2, 0.1],
            reference: [0.5, 0.2, 0.1],
        },
        ChartPatchInput {
            name: None,
            observed: [0.1, 0.6, 0.2],
            reference: [0.1, 0.6, 0.2],
        },
        ChartPatchInput {
            name: None,
            observed: [0.2, 0.1, 0.7],
            reference: [0.2, 0.1, 0.7],
        },
        ChartPatchInput {
            name: None,
            observed: [0.3, 0.3, 0.3],
            reference: [0.3, 0.3, 0.3],
        },
    ]
}

#[test]
fn cli_framed_develop_and_batch_honor_explicit_format_overrides() {
    let dir = TempDir::new().expect("create temp dir");
    let src_png = dir.path().join("in.png");
    write_test_png(&src_png, IMG_W, IMG_H);

    // 1. Framed develop with explicit --format png onto non-.png filename must write PNG bytes
    let framed_png_out = dir.path().join("framed.out");
    run_from_args([
        "filmic",
        "develop",
        src_png.to_str().expect("utf8"),
        "-o",
        framed_png_out.to_str().expect("utf8"),
        "--format",
        "png",
        "--frame-style",
        "gallery-white",
    ])
    .expect("framed develop --format png succeeds");
    let framed_png_bytes = fs::read(&framed_png_out).expect("read framed.out");
    assert!(
        framed_png_bytes.starts_with(&PNG_MAGIC),
        "framed --format png must write PNG bytes"
    );
    let decoded_framed =
        image::load_from_memory(&framed_png_bytes).expect("decode framed PNG bytes");
    assert!(decoded_framed.width() > IMG_W && decoded_framed.height() > IMG_H);

    // 2. Framed develop with explicit --format png16 must write genuine 16-bit PNG bytes
    let framed_png16_out = dir.path().join("framed16.out");
    run_from_args([
        "filmic",
        "develop",
        src_png.to_str().expect("utf8"),
        "-o",
        framed_png16_out.to_str().expect("utf8"),
        "--format",
        "png16",
        "--frame-style",
        "gallery-white",
    ])
    .expect("framed develop --format png16 succeeds");
    let framed_png16_bytes = fs::read(&framed_png16_out).expect("read framed16.out");
    assert!(framed_png16_bytes.starts_with(&PNG_MAGIC));
    let decoded16 = image::load_from_memory(&framed_png16_bytes).expect("decode framed PNG16");
    assert_eq!(decoded16.color(), image::ColorType::Rgb16);

    // 3. Framed batch with --format png must write <stem>.png containing real PNG bytes
    let framed_batch_dir = dir.path().join("framed_batch");
    run_from_args([
        "filmic",
        "batch",
        src_png.to_str().expect("utf8"),
        "-o",
        framed_batch_dir.to_str().expect("utf8"),
        "--format",
        "png",
        "--frame-style",
        "gallery-white",
    ])
    .expect("framed batch --format png succeeds");
    let batch_png = framed_batch_dir.join("in.png");
    assert!(batch_png.exists(), "framed batch must create in.png");
    assert!(!framed_batch_dir.join("in.jpg").exists());
    assert!(
        fs::read(&batch_png)
            .expect("read batch PNG")
            .starts_with(&PNG_MAGIC)
    );
}

#[test]
fn cli_framed_develop_and_batch_decode_hdr_float_inputs() {
    let dir = TempDir::new().expect("create temp dir");
    let hdr_dir = dir.path().join("hdr_in");
    fs::create_dir_all(&hdr_dir).expect("create hdr_in");
    let (exr_path, pfm_path, hdr_path) = write_synthetic_hdr_float_triplet(&hdr_dir);

    for (label, input_path) in [("exr", &exr_path), ("pfm", &pfm_path), ("hdr", &hdr_path)] {
        let out_jpg = dir.path().join(format!("framed_{label}.jpg"));
        run_from_args([
            "filmic",
            "develop",
            input_path.to_str().expect("utf8"),
            "-o",
            out_jpg.to_str().expect("utf8"),
            "--frame-style",
            "gallery-white",
        ])
        .unwrap_or_else(|err| panic!("framed develop {label} failed: {err}"));
        let bytes = fs::read(&out_jpg).expect("read framed HDR JPEG");
        assert!(
            bytes.starts_with(&JPEG_MAGIC),
            "valid JPEG for framed {label}"
        );
        let img = image::load_from_memory(&bytes).expect("decode framed HDR JPEG");
        assert!(img.width() > EXR_TEST_W && img.height() > EXR_TEST_H);
    }

    let framed_hdr_batch = dir.path().join("framed_hdr_batch");
    run_from_args([
        "filmic",
        "batch",
        hdr_dir.to_str().expect("utf8"),
        "-o",
        framed_hdr_batch.to_str().expect("utf8"),
        "--format",
        "png",
        "--frame-style",
        "gallery-white",
    ])
    .expect("framed batch over HDR directory succeeds");
    let mut framed_png_count = 0_usize;
    for entry in fs::read_dir(&framed_hdr_batch).expect("read framed_hdr_batch") {
        let path = entry.expect("dir entry").path();
        if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            assert!(fs::read(&path).expect("read PNG").starts_with(&PNG_MAGIC));
            framed_png_count += 1;
        }
    }
    assert_eq!(framed_png_count, 3, "expected 3 framed PNGs from HDR dir");
}

#[test]
fn cli_batch_discovers_hdr_directories_reports_real_telemetry_and_rejects_conflicts() {
    let dir = TempDir::new().expect("create temp dir");
    let hdr_dir = dir.path().join("hdr_inputs");
    fs::create_dir_all(&hdr_dir).expect("create hdr_inputs");
    let _triplet = write_synthetic_hdr_float_triplet(&hdr_dir);

    let discovered =
        discover_input_files(std::slice::from_ref(&hdr_dir)).expect("discover HDR directory");
    assert_eq!(discovered.len(), 3, "must discover .exr, .pfm, and .hdr");

    let out_exr = dir.path().join("batch_exr");
    let exr_cmd = Command::new(env!("CARGO_BIN_EXE_filmic"))
        .args([
            "batch",
            hdr_dir.to_str().expect("utf8"),
            "-o",
            out_exr.to_str().expect("utf8"),
            "--exr",
            "--json",
        ])
        .output()
        .expect("spawn filmic batch --exr --json");
    assert!(
        exr_cmd.status.success(),
        "batch --exr failed: {}",
        String::from_utf8_lossy(&exr_cmd.stderr)
    );
    let summary: BatchSummary =
        serde_json::from_slice(&exr_cmd.stdout).expect("parse BatchSummary");
    assert_eq!(summary.total_discovered, 3);
    assert_eq!(summary.succeeded, 3);
    assert_eq!(summary.failed, 0);
    assert!(summary.total_megapixels > 0.0, "real total_megapixels");
    assert!(
        summary.aggregate_throughput_mp_s > 0.0,
        "real aggregate_throughput_mp_s"
    );
    for report in &summary.items {
        let BatchItemReport::Success(s) = report else {
            panic!("expected Success item, got {report:?}");
        };
        assert_eq!((s.width, s.height), (EXR_TEST_W, EXR_TEST_H));
        assert!(s.megapixels > 0.0);
        assert!(s.bytes_written > 0);
    }

    let out_png = dir.path().join("batch_png");
    let png_cmd = Command::new(env!("CARGO_BIN_EXE_filmic"))
        .args([
            "batch",
            hdr_dir.to_str().expect("utf8"),
            "-o",
            out_png.to_str().expect("utf8"),
            "--format",
            "png",
            "--json",
        ])
        .output()
        .expect("spawn filmic batch --format png --json");
    assert!(
        png_cmd.status.success(),
        "batch --format png on HDR dir failed: {}",
        String::from_utf8_lossy(&png_cmd.stderr)
    );
    let png_summary: BatchSummary =
        serde_json::from_slice(&png_cmd.stdout).expect("parse PNG BatchSummary");
    assert_eq!(png_summary.succeeded, 3);
    assert!(png_summary.total_megapixels > 0.0);

    let batch_conflict = run_from_args([
        "filmic",
        "batch",
        hdr_dir.to_str().expect("utf8"),
        "-o",
        dir.path().join("conflict").to_str().expect("utf8"),
        "--format",
        "jpg",
        "--exr",
    ])
    .expect_err("batch --format jpg --exr must fail loudly");
    assert!(batch_conflict.to_ascii_lowercase().contains("conflict"));

    let src_png = dir.path().join("single.png");
    write_test_png(&src_png, 8, 8);
    let dev_conflict = run_from_args([
        "filmic",
        "develop",
        src_png.to_str().expect("utf8"),
        "-o",
        dir.path().join("c.out").to_str().expect("utf8"),
        "--format",
        "png",
        "--exr",
    ])
    .expect_err("develop --format png --exr must fail loudly");
    assert!(dev_conflict.to_ascii_lowercase().contains("conflict"));
}

#[test]
fn cli_calibrate_chart_rejects_underdetermined_negative_black_singular_and_negative_lambda() {
    let dir = TempDir::new().expect("create temp dir");
    let valid_four = sample_valid_four_patches();
    let mut neg_obs = valid_four.clone();
    neg_obs[0].observed[0] = -0.05;
    let mut neg_ref = valid_four.clone();
    neg_ref[1].reference[2] = -0.02;
    let all_zero = vec![
        ChartPatchInput {
            name: None,
            observed: [0.0, 0.0, 0.0],
            reference: [0.0, 0.0, 0.0],
        };
        4
    ];

    let invalid_docs: [(&str, ChartCalibrationInputFile); 6] = [
        (
            "single_patch",
            ChartCalibrationInputFile {
                camera_name: None,
                base_matrix: None,
                patches: valid_four[..1].to_vec(),
            },
        ),
        (
            "three_patches",
            ChartCalibrationInputFile {
                camera_name: None,
                base_matrix: None,
                patches: valid_four[..3].to_vec(),
            },
        ),
        (
            "neg_observed",
            ChartCalibrationInputFile {
                camera_name: None,
                base_matrix: None,
                patches: neg_obs,
            },
        ),
        (
            "neg_reference",
            ChartCalibrationInputFile {
                camera_name: None,
                base_matrix: None,
                patches: neg_ref,
            },
        ),
        (
            "all_zero_black",
            ChartCalibrationInputFile {
                camera_name: None,
                base_matrix: None,
                patches: all_zero,
            },
        ),
        (
            "singular_base_matrix",
            ChartCalibrationInputFile {
                camera_name: None,
                base_matrix: Some([[1.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 0.0]]),
                patches: valid_four.clone(),
            },
        ),
    ];

    for (slug, doc) in &invalid_docs {
        let chart_path = dir.path().join(format!("{slug}.json"));
        fs::write(&chart_path, serde_json::to_string(doc).expect("serialize"))
            .expect("write invalid chart");
        let err = run_from_args([
            "filmic",
            "calibrate-chart",
            chart_path.to_str().expect("utf8"),
        ])
        .expect_err(&format!("calibrate-chart must reject {slug}"));
        assert!(!err.trim().is_empty(), "non-empty error for {slug}");
    }

    let ok_chart = dir.path().join("ok4.json");
    fs::write(
        &ok_chart,
        serde_json::to_string(&ChartCalibrationInputFile {
            camera_name: None,
            base_matrix: None,
            patches: valid_four,
        })
        .expect("serialize ok4"),
    )
    .expect("write ok4");
    let neg_lambda_err = run_from_args([
        "filmic",
        "calibrate-chart",
        ok_chart.to_str().expect("utf8"),
        "--lambda",
        "-1e-4",
    ])
    .expect_err("space-separated negative lambda must fail loudly");
    assert!(
        neg_lambda_err.contains("--lambda") && neg_lambda_err.contains("> 0.0"),
        "expected domain lambda error, got: {neg_lambda_err}"
    );
}

fn p_str(path: &Path) -> &str {
    path.to_str().expect("utf8")
}

fn assert_raw_override_rejected(argv: &[&str]) {
    let err = run_from_args(argv.iter().copied())
        .expect_err(&format!("expected RAW override rejection: {argv:?}"));
    assert!(
        err.contains("--demosaic") || err.contains("--hilite"),
        "error must name RAW override flags, got: {err}"
    );
}

#[test]
fn cli_raw_overrides_fail_loudly_on_non_raw_and_unsupported_commands() {
    let dir = TempDir::new().expect("create temp dir");
    let src_png = dir.path().join("src.png");
    let dng1 = dir.path().join("b1.dng");
    let dng2 = dir.path().join("b2.dng");
    let p010 = dir.path().join("v.p010");
    write_test_png(&src_png, IMG_W, IMG_H);
    write_synthetic_bayer_dng(&dng1, 32, 24);
    write_synthetic_bayer_dng(&dng2, 32, 24);
    write_synthetic_p010_stream(&p010, VIDEO_W, VIDEO_H, 1);
    let (exr_path, _, _) = write_synthetic_hdr_float_triplet(dir.path());

    let cube_out = dir.path().join("l.cube");
    let vid_out = dir.path().join("v.bgra");
    let burst_out = dir.path().join("burst.jpg");
    let dev_out = dir.path().join("d.jpg");

    assert_raw_override_rejected(&[
        "filmic",
        "lut",
        "export",
        "-p",
        "chrome-64",
        "-o",
        p_str(&cube_out),
        "--demosaic",
        "half-size",
    ]);
    assert_raw_override_rejected(&[
        "filmic",
        "video",
        "develop",
        p_str(&p010),
        "-o",
        p_str(&vid_out),
        "--raw-p010",
        "--width",
        "8",
        "--height",
        "8",
        "--hilite-mode",
        "lch",
    ]);
    assert_raw_override_rejected(&[
        "filmic",
        "burst",
        p_str(&dng1),
        p_str(&dng2),
        "-o",
        p_str(&burst_out),
        "--demosaic",
        "half-size",
    ]);
    assert_raw_override_rejected(&[
        "filmic",
        "develop",
        p_str(&src_png),
        "-o",
        p_str(&dev_out),
        "--demosaic",
        "half-size",
    ]);
    assert_raw_override_rejected(&[
        "filmic",
        "develop",
        p_str(&src_png),
        "-o",
        p_str(&dev_out),
        "--frame-style",
        "gallery-white",
        "--hilite-mode",
        "lch",
    ]);
    assert_raw_override_rejected(&[
        "filmic",
        "develop",
        p_str(&exr_path),
        "-o",
        p_str(&dev_out),
        "--frame-style",
        "gallery-white",
        "--demosaic",
        "half-size",
    ]);
}

#[test]
fn cli_batch_raw_override_fails_loudly_on_non_raw_input() {
    let dir = TempDir::new().expect("create temp dir");
    let src_png = dir.path().join("src.png");
    write_test_png(&src_png, IMG_W, IMG_H);

    let batch_fail_cmd = Command::new(env!("CARGO_BIN_EXE_filmic"))
        .args([
            "batch",
            p_str(&src_png),
            "-o",
            p_str(&dir.path().join("b_out")),
            "--demosaic",
            "half-size",
            "--json",
        ])
        .output()
        .expect("spawn filmic batch non-RAW --demosaic");
    assert!(!batch_fail_cmd.status.success());
    let fail_summary: BatchSummary =
        serde_json::from_slice(&batch_fail_cmd.stdout).expect("parse failed BatchSummary");
    assert_eq!(fail_summary.failed, 1);
    let BatchItemReport::Failure(ref item_fail) = fail_summary.items[0] else {
        panic!("expected Failure item");
    };
    assert!(item_fail.error_message.contains("--demosaic"));
}

#[test]
fn cli_framed_dng_applies_demosaic_override_live() {
    let dir = TempDir::new().expect("create temp dir");
    let dng = dir.path().join("synth.dng");
    write_synthetic_bayer_dng(&dng, 32, 24);
    let framed_rcd = dir.path().join("framed_rcd.jpg");
    let framed_half = dir.path().join("framed_half.jpg");

    run_from_args([
        "filmic",
        "develop",
        dng.to_str().expect("utf8"),
        "-o",
        framed_rcd.to_str().expect("utf8"),
        "--frame-style",
        "gallery-white",
        "--demosaic",
        "rcd",
    ])
    .expect("framed DNG rcd succeeds");
    run_from_args([
        "filmic",
        "develop",
        dng.to_str().expect("utf8"),
        "-o",
        framed_half.to_str().expect("utf8"),
        "--frame-style",
        "gallery-white",
        "--demosaic",
        "half-size",
    ])
    .expect("framed DNG half-size succeeds");

    let rcd_img = image::open(&framed_rcd).expect("open framed rcd");
    let half_img = image::open(&framed_half).expect("open framed half-size");
    assert!(
        half_img.width() < rcd_img.width() && half_img.height() < rcd_img.height(),
        "framed DNG half-size ({}x{}) must be smaller than rcd ({}x{})",
        half_img.width(),
        half_img.height(),
        rcd_img.width(),
        rcd_img.height()
    );
}

#[derive(serde::Serialize)]
struct TimelineRecipeFile {
    #[serde(flatten)]
    recipe: FilmRecipe,
    #[serde(flatten)]
    timeline: VideoGradeTimelineEnvelope,
}

fn render_single_stock_p010_frame(
    dir: &Path,
    p010_path: &Path,
    slug: &str,
    stock: FilmStockId,
) -> Vec<u8> {
    let recipe = FilmRecipe {
        grain_amount: 0.0,
        film_stock: Some(stock),
        ..FilmRecipe::default()
    };
    let recipe_path = dir.join(format!("solo_{slug}.filmic"));
    let out_path = dir.join(format!("solo_{slug}.bgra"));
    fs::write(
        &recipe_path,
        serde_json::to_string_pretty(&recipe).expect("serialize solo recipe"),
    )
    .expect("write solo recipe");
    run_from_args([
        "filmic",
        "video",
        "develop",
        p_str(p010_path),
        "-o",
        p_str(&out_path),
        "--raw-p010",
        "--width",
        &VIDEO_W.to_string(),
        "--height",
        &VIDEO_H.to_string(),
        "--frames",
        "1",
        "--log-profile",
        "arri-logc4",
        "-r",
        p_str(&recipe_path),
    ])
    .expect("solo cinema-log develop succeeds");
    fs::read(&out_path).expect("read solo BGRA")
}

#[test]
fn cli_video_cinema_log_switches_stock_lut_per_frame_along_timeline() {
    let dir = TempDir::new().expect("create temp dir");
    let p010_path = dir.path().join("const_chromatic.p010");
    write_constant_chromatic_p010_stream(&p010_path, VIDEO_W, VIDEO_H, VIDEO_FRAMES);

    let solo_bw =
        render_single_stock_p010_frame(dir.path(), &p010_path, "bw", FilmStockId::ClassicBw);
    let solo_800t =
        render_single_stock_p010_frame(dir.path(), &p010_path, "800t", FilmStockId::Tungsten800T);
    assert_ne!(
        solo_bw, solo_800t,
        "ClassicBw and Tungsten800T LUTs must differ"
    );

    let flat_recipe = FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let timeline_doc = TimelineRecipeFile {
        recipe: flat_recipe.clone(),
        timeline: VideoGradeTimelineEnvelope {
            video_total_frames: VIDEO_FRAMES,
            video_grade_keyframes: vec![
                VideoGradeKeyframe {
                    time_fraction: 0.0,
                    stock_id: Some(FilmStockId::ClassicBw),
                    recipe: flat_recipe.clone(),
                    crop_zoom: 1.0,
                    pan_x: 0.0,
                    pan_y: 0.0,
                    easing: KeyframeEasing::Step,
                },
                VideoGradeKeyframe {
                    time_fraction: 1.0,
                    stock_id: Some(FilmStockId::Tungsten800T),
                    recipe: flat_recipe,
                    crop_zoom: 1.0,
                    pan_x: 0.0,
                    pan_y: 0.0,
                    easing: KeyframeEasing::Step,
                },
            ],
            ..VideoGradeTimelineEnvelope::default()
        },
    };
    let timeline_path = dir.path().join("timeline.filmic");
    fs::write(
        &timeline_path,
        serde_json::to_string_pretty(&timeline_doc).expect("serialize timeline recipe"),
    )
    .expect("write timeline.filmic");

    let timeline_out = dir.path().join("timeline_out.bgra");
    run_from_args([
        "filmic",
        "video",
        "develop",
        p_str(&p010_path),
        "-o",
        p_str(&timeline_out),
        "--raw-p010",
        "--width",
        &VIDEO_W.to_string(),
        "--height",
        &VIDEO_H.to_string(),
        "--log-profile",
        "arri-logc4",
        "-r",
        p_str(&timeline_path),
    ])
    .expect("cinema-log timeline develop succeeds");

    let frame_bytes = (VIDEO_W as usize) * (VIDEO_H as usize) * BGRA_CHANNELS;
    let out_bytes = fs::read(&timeline_out).expect("read timeline BGRA");
    assert_eq!(out_bytes.len(), frame_bytes * 2);
    let (frame0, frame1) = out_bytes.split_at(frame_bytes);
    assert_ne!(frame0, frame1, "timeline frames must switch stock LUTs");
    assert_eq!(
        frame0,
        solo_bw.as_slice(),
        "frame 0 must match standalone ClassicBw LUT byte-for-byte"
    );
    assert_eq!(
        frame1,
        solo_800t.as_slice(),
        "frame 1 must match standalone Tungsten800T LUT byte-for-byte"
    );
}
