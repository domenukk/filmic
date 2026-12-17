//! End-to-end integration tests for Track `S80.4b` (`HighlightReconstructConfig` /
//! `HighlightReconstructMode` across `FilmRecipe`, Layer-1 `NegativeDevelopState`,
//! `PhotoEditDocument`, `PreDemosaicCacheKey`, `DecodedLoupeDngPayload`, FRB live preview &
//! full-res develop, CLI partial `--hilite-*` overrides, and P3 airlight radius-0 guard).

use std::fs;

use clap::Parser;
use dng_io::{
    BayerCfa, CfaColor, DngCompressionMode, DngProfileAndCfaSpec, DngSize, PostRawExposureMetadata,
    RawCfaLayout, SensorBlackLevels, SensorDngOpticalCalibration, XTransCfaPattern,
    write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::{
    api::{
        KeyframeEasing, close_dng_preview_session, describe_recipe_edit_delta, develop_dng_bytes,
        grade_dng_preview_session, lerp_film_recipe_with_easing, open_dng_preview_session,
        render_dng_full_res_roi_crop_bmp,
    },
    capture::{develop::decode_raw_preview_plane, transform::PixelSize},
    cli::{Cli, Commands, emulsion::resolve_cli_raw_develop_overrides_with_base, run_from_args},
    color_science::{NegativeScanConfig, estimate_global_airlight_for_float_plane_with_radius},
    constants::LIVE_PREVIEW_NO_JPEG_QUALITY,
    pipeline::dng::{SensorDngMetadata, Srational, Urational, write_mosaic_dng},
    presets::{FilmStockId, preset_for_stock},
    recipe::{
        DehazeMode, FilmRecipe, HLRECON_DEFAULT_UNIT, HLRECON_MAX_DESAT_STRENGTH,
        HLRECON_MAX_SOFTNESS, HLRECON_MAX_WHITE_LEVEL_SCALE, HLRECON_MIN_DESAT_STRENGTH,
        HLRECON_MIN_SOFTNESS, HLRECON_MIN_WHITE_LEVEL_SCALE, HighlightReconstructConfig,
        HighlightReconstructMode, PhotoEditDocument, RecipeCopyCategory, SparseRecipeDelta,
        decompose_legacy_recipe, merge_documents_selective, to_sparse_link_json,
    },
    recipe_diff::{TOTAL_RECIPE_PARAMETERS, compute_recipe_diff},
};
use raw_develop::HlreconMode;
use tempfile::TempDir;

const DNG_W: u32 = 64;
const DNG_H: u32 = 48;
const FLOAT_EPS: f32 = 1.0e-5;

/// Synthesizes a calibrated `RGGB` 16-bit Bayer DNG whose central bright region clips green (`G = 65535`)
/// while red (`50000`) and blue (`45000`) stay unclipped below saturation with WB gains `[1.9, 1.0, 1.4]`.
fn build_clipped_highlight_bayer_dng() -> Vec<u8> {
    let mut raw_bytes = Vec::with_capacity((DNG_W * DNG_H * 2) as usize);
    let cx = DNG_W / 2;
    let cy = DNG_H / 2;
    for y in 0..DNG_H {
        for x in 0..DNG_W {
            let dx = x.abs_diff(cx);
            let dy = y.abs_diff(cy);
            let in_clipped_core = dx <= 10 && dy <= 8;
            let in_transition = dx <= 16 && dy <= 14;
            let sample: u16 = match (y & 1, x & 1) {
                (0, 0) => {
                    if in_clipped_core {
                        50_000
                    } else if in_transition {
                        36_000
                    } else {
                        16_000
                    }
                }
                (1, 1) => {
                    if in_clipped_core {
                        45_000
                    } else if in_transition {
                        32_000
                    } else {
                        14_000
                    }
                }
                _ => {
                    if in_clipped_core {
                        u16::MAX
                    } else if in_transition {
                        58_000
                    } else {
                        28_000
                    }
                }
            };
            raw_bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let identity_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        color_matrix_1: Some(identity_cm),
        as_shot_neutral: Some([
            Urational::from_f32(1.0 / 1.9),
            Urational::from_f32(1.0),
            Urational::from_f32(1.0 / 1.4),
        ]),
        ..SensorDngMetadata::default()
    };
    let mut dng_bytes = Vec::new();
    write_mosaic_dng(
        &mut dng_bytes,
        &raw_bytes,
        PixelSize {
            width: DNG_W,
            height: DNG_H,
        },
        &meta,
    )
    .expect("write synthetic clipped Bayer DNG");
    dng_bytes
}

fn assert_mean_rgb_diff_gt_one(lhs: &[u8], rhs: &[u8], context: &str) {
    assert_eq!(
        lhs.len(),
        rhs.len(),
        "{context}: decoded buffer lengths must match"
    );
    assert!(
        !lhs.is_empty(),
        "{context}: decoded image buffers must be non-empty"
    );
    let sum: u64 = lhs
        .iter()
        .zip(rhs.iter())
        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
        .sum();
    let count = u64::try_from(lhs.len()).expect("buffer len fits u64");
    assert!(
        sum > count,
        "{context}: expected mean abs RGB diff > 1.0 (sum={sum}, count={count})"
    );
}

fn decode_rgb_bytes(encoded: &[u8], label: &str) -> Vec<u8> {
    image::load_from_memory(encoded)
        .expect(label)
        .to_rgb8()
        .into_raw()
}

fn base_underexposed_raw_recipe(hlrecon: HighlightReconstructConfig) -> FilmRecipe {
    FilmRecipe {
        smart_awb: false,
        smart_exposure: false,
        exposure_compensation: -1.5,
        grain_amount: 0.0,
        highlight_reconstruct: hlrecon,
        ..FilmRecipe::default()
    }
}

#[test]
fn dng_preview_cache_and_session_honor_highlight_reconstruct() {
    let dng = build_clipped_highlight_bayer_dng();
    let recipe_auto = base_underexposed_raw_recipe(HighlightReconstructConfig::DEFAULT);
    let recipe_off = base_underexposed_raw_recipe(HighlightReconstructConfig {
        mode: HighlightReconstructMode::Off,
        ..HighlightReconstructConfig::DEFAULT
    });
    let recipe_pyr_low_clip = base_underexposed_raw_recipe(HighlightReconstructConfig {
        mode: HighlightReconstructMode::ForcePyramid,
        white_level_scale: 0.72,
        desat_strength: 0.2,
        softness: 2.0,
    });

    let prev_auto = develop_dng_bytes(dng.clone(), recipe_auto, None, LIVE_PREVIEW_NO_JPEG_QUALITY)
        .expect("live preview AutoPyramid");
    let prev_off_cached_sentinel = develop_dng_bytes(
        Vec::new(),
        recipe_off.clone(),
        None,
        LIVE_PREVIEW_NO_JPEG_QUALITY,
    )
    .expect("live preview Off via empty-bytes cached DNG sentinel");
    assert_mean_rgb_diff_gt_one(
        &decode_rgb_bytes(&prev_auto.preview_bmp_bytes, "auto preview BMP"),
        &decode_rgb_bytes(
            &prev_off_cached_sentinel.preview_bmp_bytes,
            "off preview BMP",
        ),
        "cached preview sentinel AutoPyramid vs Off",
    );

    let s_off = open_dng_preview_session(dng.clone(), 512, recipe_off.clone()).expect("open off");
    let s_pyr = open_dng_preview_session(dng, 512, recipe_pyr_low_clip.clone()).expect("open pyr");
    let g_off = grade_dng_preview_session(
        s_off.session_id,
        recipe_off,
        None,
        LIVE_PREVIEW_NO_JPEG_QUALITY,
    )
    .expect("grade off");
    let g_pyr = grade_dng_preview_session(
        s_pyr.session_id,
        recipe_pyr_low_clip,
        None,
        LIVE_PREVIEW_NO_JPEG_QUALITY,
    )
    .expect("grade pyr");
    assert!(close_dng_preview_session(s_off.session_id));
    assert!(close_dng_preview_session(s_pyr.session_id));
    assert_mean_rgb_diff_gt_one(
        &decode_rgb_bytes(&g_off.preview_bmp_bytes, "session off BMP"),
        &decode_rgb_bytes(&g_pyr.preview_bmp_bytes, "session pyr BMP"),
        "DNG preview session Off vs ForcePyramid",
    );
}

#[test]
fn dng_loupe_and_full_develop_honor_highlight_reconstruct() {
    let dng = build_clipped_highlight_bayer_dng();
    let recipe_auto = base_underexposed_raw_recipe(HighlightReconstructConfig::DEFAULT);
    let recipe_off = base_underexposed_raw_recipe(HighlightReconstructConfig {
        mode: HighlightReconstructMode::Off,
        ..HighlightReconstructConfig::DEFAULT
    });

    let loupe_auto =
        render_dng_full_res_roi_crop_bmp(dng.clone(), recipe_auto.clone(), None, 0.5, 0.5, 32, 32)
            .expect("loupe auto");
    let loupe_off =
        render_dng_full_res_roi_crop_bmp(dng.clone(), recipe_off.clone(), None, 0.5, 0.5, 32, 32)
            .expect("loupe off");
    assert_mean_rgb_diff_gt_one(
        &decode_rgb_bytes(&loupe_auto.bmp_bytes, "loupe auto BMP"),
        &decode_rgb_bytes(&loupe_off.bmp_bytes, "loupe off BMP"),
        "1:1 loupe ROI AutoPyramid vs Off",
    );

    let full_auto = develop_dng_bytes(dng.clone(), recipe_auto, None, 95).expect("full auto");
    let full_off = develop_dng_bytes(dng, recipe_off, None, 95).expect("full off");
    assert_mean_rgb_diff_gt_one(
        &decode_rgb_bytes(&full_auto.jpeg_bytes, "full auto JPEG"),
        &decode_rgb_bytes(&full_off.jpeg_bytes, "full off JPEG"),
        "full-res develop AutoPyramid vs Off",
    );
}

#[test]
fn layer1_persistence_and_serde_defaults_round_trip() {
    let custom_hl = HighlightReconstructConfig {
        mode: HighlightReconstructMode::ForcePyramid,
        white_level_scale: 0.84,
        desat_strength: 1.45,
        softness: 1.75,
    };

    let recipe = FilmRecipe {
        highlight_reconstruct: custom_hl,
        ..FilmRecipe::default()
    };
    let doc = decompose_legacy_recipe(&recipe);
    assert_eq!(doc.negative.highlight_reconstruct, custom_hl);
    let doc_json = doc.to_json().expect("serialize edit doc");
    let doc_parsed = PhotoEditDocument::from_json_any(&doc_json).expect("deserialize edit doc");
    assert_eq!(doc_parsed.compile().highlight_reconstruct, custom_hl);

    let alt_stock = preset_for_stock(FilmStockId::FadedNewsprint).recipe;
    let switched = doc.switch_stock_preserving_layers(&alt_stock);
    assert_eq!(switched.negative.highlight_reconstruct, custom_hl);
    assert_eq!(switched.compile().highlight_reconstruct, custom_hl);
    assert_eq!(
        alt_stock
            .apply_film_sim_preserving_raw_develop(&recipe)
            .highlight_reconstruct,
        custom_hl
    );
    assert_eq!(
        recipe.extract_film_sim().highlight_reconstruct,
        HighlightReconstructConfig::DEFAULT
    );

    let merged = merge_documents_selective(
        &PhotoEditDocument::default(),
        &doc,
        &[RecipeCopyCategory::ExposureAndWb],
    );
    assert_eq!(merged.negative.highlight_reconstruct, custom_hl);

    let serialized = serde_json::to_string(&FilmRecipe::default()).expect("serialize recipe");
    let key = r#","highlight_reconstruct":{"mode":"AutoPyramid","white_level_scale":1.0,"desat_strength":1.0,"softness":1.0}"#;
    assert!(
        serialized.contains(key),
        "serialized recipe must include highlight_reconstruct"
    );
    let stripped = serialized.replacen(key, "", 1);
    let from_legacy: FilmRecipe =
        serde_json::from_str(&stripped).expect("legacy JSON without highlight_reconstruct");
    assert_eq!(
        from_legacy.highlight_reconstruct,
        HighlightReconstructConfig::DEFAULT
    );

    let partial = serialized.replacen(key, r#","highlight_reconstruct":{"mode":"Off"}"#, 1);
    let from_partial: FilmRecipe =
        serde_json::from_str(&partial).expect("partial highlight_reconstruct JSON");
    assert_eq!(
        from_partial.highlight_reconstruct,
        HighlightReconstructConfig {
            mode: HighlightReconstructMode::Off,
            white_level_scale: HLRECON_DEFAULT_UNIT,
            desat_strength: HLRECON_DEFAULT_UNIT,
            softness: HLRECON_DEFAULT_UNIT,
        }
    );
}

#[test]
fn validation_and_sanitize_clamp_highlight_reconstruct() {
    let mut r = FilmRecipe {
        highlight_reconstruct: HighlightReconstructConfig {
            mode: HighlightReconstructMode::OpposedOnly,
            white_level_scale: 2.5,
            desat_strength: -0.4,
            softness: 9.0,
        },
        ..FilmRecipe::default()
    };
    let warnings = r.validate_parameters();
    assert!(warnings.iter().any(|w| w.contains("White Scale")));
    assert!(warnings.iter().any(|w| w.contains("Desat")));
    assert!(warnings.iter().any(|w| w.contains("Softness")));
    r.sanitize();
    assert_eq!(
        r.highlight_reconstruct.white_level_scale,
        HLRECON_MAX_WHITE_LEVEL_SCALE
    );
    assert_eq!(
        r.highlight_reconstruct.desat_strength,
        HLRECON_MIN_DESAT_STRENGTH
    );
    assert_eq!(r.highlight_reconstruct.softness, HLRECON_MAX_SOFTNESS);

    r.highlight_reconstruct = HighlightReconstructConfig {
        mode: HighlightReconstructMode::AutoPyramid,
        white_level_scale: 0.1,
        desat_strength: 5.0,
        softness: 0.05,
    };
    r.sanitize();
    assert_eq!(
        r.highlight_reconstruct.white_level_scale,
        HLRECON_MIN_WHITE_LEVEL_SCALE
    );
    assert_eq!(
        r.highlight_reconstruct.desat_strength,
        HLRECON_MAX_DESAT_STRENGTH
    );
    assert_eq!(r.highlight_reconstruct.softness, HLRECON_MIN_SOFTNESS);

    r.highlight_reconstruct = HighlightReconstructConfig {
        mode: HighlightReconstructMode::AutoPyramid,
        white_level_scale: f32::NAN,
        desat_strength: f32::INFINITY,
        softness: f32::NEG_INFINITY,
    };
    r.sanitize();
    assert_eq!(r.highlight_reconstruct, HighlightReconstructConfig::DEFAULT);
}

#[test]
fn diff_delta_sparse_and_keyframes_track_highlight_reconstruct() {
    let custom_hl = HighlightReconstructConfig {
        mode: HighlightReconstructMode::ForcePyramid,
        white_level_scale: 0.84,
        desat_strength: 1.45,
        softness: 1.75,
    };
    assert_eq!(TOTAL_RECIPE_PARAMETERS, 151);
    let base = FilmRecipe::default();
    let changed = FilmRecipe {
        highlight_reconstruct: custom_hl,
        ..FilmRecipe::default()
    };
    let diff = compute_recipe_diff(&base, &changed);
    assert_eq!(diff.differences.len(), 1);
    assert_eq!(
        diff.differences[0].parameter_name,
        "Highlight Reconstruction"
    );
    assert_eq!(diff.unchanged_count, TOTAL_RECIPE_PARAMETERS - 1);

    assert_eq!(
        describe_recipe_edit_delta(base.clone(), changed.clone()),
        "Highlight Recon · Pyramid"
    );
    let clip_only = FilmRecipe {
        highlight_reconstruct: HighlightReconstructConfig {
            white_level_scale: 0.85,
            ..HighlightReconstructConfig::DEFAULT
        },
        ..FilmRecipe::default()
    };
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), clip_only),
        "Highlight Clip 85%"
    );
    let desat_only = FilmRecipe {
        highlight_reconstruct: HighlightReconstructConfig {
            desat_strength: 1.4,
            ..HighlightReconstructConfig::DEFAULT
        },
        ..FilmRecipe::default()
    };
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), desat_only),
        "Highlight Desat 140%"
    );
    let soft_only = FilmRecipe {
        highlight_reconstruct: HighlightReconstructConfig {
            softness: 2.25,
            ..HighlightReconstructConfig::DEFAULT
        },
        ..FilmRecipe::default()
    };
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), soft_only),
        "Highlight Softness 2.25×"
    );

    let sparse_json = to_sparse_link_json(&changed).expect("sparse json");
    let sparse: SparseRecipeDelta =
        serde_json::from_str(&sparse_json).expect("deserialize sparse delta");
    assert_eq!(sparse.into_recipe().highlight_reconstruct, custom_hl);

    let mid = lerp_film_recipe_with_easing(base, changed, 0.5, KeyframeEasing::Linear);
    assert_eq!(
        mid.highlight_reconstruct.mode,
        HighlightReconstructMode::ForcePyramid
    );
    assert!((mid.highlight_reconstruct.white_level_scale - 0.92).abs() < FLOAT_EPS);
    assert!((mid.highlight_reconstruct.desat_strength - 1.225).abs() < FLOAT_EPS);
    assert!((mid.highlight_reconstruct.softness - 1.375).abs() < FLOAT_EPS);
}

#[test]
fn cli_honors_recipe_highlight_reconstruct_and_partial_hilite_override() {
    let dir = TempDir::new().expect("temp dir");
    let dng_path = dir.path().join("clipped.dng");
    fs::write(&dng_path, build_clipped_highlight_bayer_dng()).expect("write clipped DNG");

    let recipe_off = base_underexposed_raw_recipe(HighlightReconstructConfig {
        mode: HighlightReconstructMode::Off,
        ..HighlightReconstructConfig::DEFAULT
    });
    let recipe_auto = base_underexposed_raw_recipe(HighlightReconstructConfig::DEFAULT);
    let rec_off_path = dir.path().join("off.filmic");
    let rec_auto_path = dir.path().join("auto.filmic");
    fs::write(
        &rec_off_path,
        serde_json::to_string(&recipe_off).expect("serialize off recipe"),
    )
    .expect("write off recipe");
    fs::write(
        &rec_auto_path,
        serde_json::to_string(&recipe_auto).expect("serialize auto recipe"),
    )
    .expect("write auto recipe");

    let out_off = dir.path().join("out_off.png");
    let out_auto = dir.path().join("out_auto.png");
    let out_override = dir.path().join("out_override.png");

    run_from_args([
        "filmic",
        "develop",
        dng_path.to_str().expect("utf8"),
        "--recipe",
        rec_off_path.to_str().expect("utf8"),
        "-o",
        out_off.to_str().expect("utf8"),
    ])
    .expect("CLI develop with Off recipe");

    run_from_args([
        "filmic",
        "develop",
        dng_path.to_str().expect("utf8"),
        "--recipe",
        rec_auto_path.to_str().expect("utf8"),
        "-o",
        out_auto.to_str().expect("utf8"),
    ])
    .expect("CLI develop with AutoPyramid recipe");

    run_from_args([
        "filmic",
        "develop",
        dng_path.to_str().expect("utf8"),
        "--recipe",
        rec_off_path.to_str().expect("utf8"),
        "--hilite-mode",
        "force-pyramid",
        "-o",
        out_override.to_str().expect("utf8"),
    ])
    .expect("CLI develop overriding Off recipe with --hilite-mode force-pyramid");

    let rgb_off = image::open(&out_off).expect("open out_off").to_rgb8();
    let rgb_auto = image::open(&out_auto).expect("open out_auto").to_rgb8();
    let rgb_ov = image::open(&out_override)
        .expect("open out_override")
        .to_rgb8();
    assert_mean_rgb_diff_gt_one(
        rgb_off.as_raw(),
        rgb_auto.as_raw(),
        "CLI --recipe Off vs AutoPyramid",
    );
    assert_mean_rgb_diff_gt_one(
        rgb_off.as_raw(),
        rgb_ov.as_raw(),
        "CLI --hilite-mode force-pyramid overriding Off recipe",
    );

    let cli = Cli::try_parse_from([
        "filmic",
        "develop",
        "in.dng",
        "-o",
        "out.png",
        "--hilite-desat",
        "0.35",
    ])
    .expect("parse partial --hilite-desat");
    let Commands::Develop { shared, .. } = cli.command.expect("develop") else {
        panic!("expected Develop");
    };
    let base_hl = HighlightReconstructConfig {
        mode: HighlightReconstructMode::ForcePyramid,
        white_level_scale: 0.82,
        desat_strength: 1.5,
        softness: 2.1,
    }
    .to_raw_develop();
    let resolved =
        resolve_cli_raw_develop_overrides_with_base(&shared.emulsion.raw_develop, base_hl)
            .expect("resolve with base")
            .hlrecon
            .expect("active hlrecon override");
    assert_eq!(resolved.mode, HlreconMode::ForcePyramid);
    assert!((resolved.white_level_scale - 0.82).abs() < FLOAT_EPS);
    assert!((resolved.desat_strength - 0.35).abs() < FLOAT_EPS);
    assert!((resolved.softness - 2.1).abs() < FLOAT_EPS);
}

#[test]
fn airlight_float_plane_preserves_zero_patch_radius_when_downsampled() {
    let w: u32 = 640;
    let h: u32 = 480;
    let plane = vec![[0.65_f32, 0.72, 0.80]; (w * h) as usize];
    let recipe = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.5,
        ..FilmRecipe::default()
    };
    let air = estimate_global_airlight_for_float_plane_with_radius(
        &plane,
        w,
        h,
        &recipe,
        NegativeScanConfig::DISABLED,
        Some(0),
    )
    .expect("radius-0 airlight on downsampled float plane");
    assert!(air.iter().all(|c| c.is_finite() && *c > 0.0));
}

const SUPERPIXEL_BAYER_W: u32 = 640;
const SUPERPIXEL_BAYER_H: u32 = 480;
const SUPERPIXEL_BAYER_PREVIEW_LONG_EDGE: u32 = 256;
const SUPERPIXEL_XTRANS_W: u32 = 504;
const SUPERPIXEL_XTRANS_H: u32 = 360;
const SUPERPIXEL_XTRANS_PREVIEW_LONG_EDGE: u32 = 128;
const SUPERPIXEL_CORE_HALF_W: u32 = 84;
const SUPERPIXEL_CORE_HALF_H: u32 = 60;
const SUPERPIXEL_RING_HALF_W: u32 = 132;
const SUPERPIXEL_RING_HALF_H: u32 = 96;
const SUPERPIXEL_WB_RED: f32 = 1.9;
const SUPERPIXEL_WB_BLUE: f32 = 1.6;
const SUPERPIXEL_RED_CORE_U16: u16 = 50_000;
const SUPERPIXEL_BLUE_CORE_U16: u16 = 52_000;
const SUPERPIXEL_GREEN_RING_U16: u16 = 64_950;
const SUPERPIXEL_RED_RING_U16: u16 = 46_000;
const SUPERPIXEL_BLUE_RING_U16: u16 = 48_000;
const SUPERPIXEL_RED_BG_U16: u16 = 16_000;
const SUPERPIXEL_GREEN_BG_U16: u16 = 28_000;
const SUPERPIXEL_BLUE_BG_U16: u16 = 14_000;
const SUPERPIXEL_ILLUM_D65: u16 = 21;
const SUPERPIXEL_MIN_GREEN_DIFF: f32 = 0.08;
const SUPERPIXEL_MIN_RING_DIFF: f32 = 0.015;
const SUPERPIXEL_OFF_FULL_RES_TOL: f32 = 0.03;
const SUPERPIXEL_MAX_UNLIFTED_GREEN: f32 = 1.15;

fn synthetic_wb_metadata(
    make: &'static str,
    model: &'static str,
) -> dng_io::SensorDngMetadata<'static> {
    let identity_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    dng_io::SensorDngMetadata {
        make,
        model,
        unique_camera_model: model,
        cfa: BayerCfa::Rggb,
        black_levels: SensorBlackLevels::Scalar(0),
        camera_white_level: Some(u32::from(u16::MAX)),
        color_matrix_1: Some(identity_cm),
        calibration_illuminant_1: Some(SUPERPIXEL_ILLUM_D65),
        as_shot_neutral: Some([
            Urational::from_f32(1.0 / SUPERPIXEL_WB_RED),
            Urational::from_f32(1.0),
            Urational::from_f32(1.0 / SUPERPIXEL_WB_BLUE),
        ]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..dng_io::SensorDngMetadata::default()
    }
}

fn clipped_region_sample(
    ch: usize,
    dx: u32,
    dy: u32,
    core_half: (u32, u32),
    ring_half: (u32, u32),
) -> u16 {
    let in_core = dx <= core_half.0 && dy <= core_half.1;
    let in_ring = dx <= ring_half.0 && dy <= ring_half.1;
    match (ch, in_core, in_ring) {
        (0, true, _) => SUPERPIXEL_RED_CORE_U16,
        (0, false, true) => SUPERPIXEL_RED_RING_U16,
        (0, false, false) => SUPERPIXEL_RED_BG_U16,
        (1, true, _) => u16::MAX,
        (1, false, true) => SUPERPIXEL_GREEN_RING_U16,
        (1, false, false) => SUPERPIXEL_GREEN_BG_U16,
        (_, true, _) => SUPERPIXEL_BLUE_CORE_U16,
        (_, false, true) => SUPERPIXEL_BLUE_RING_U16,
        (_, false, false) => SUPERPIXEL_BLUE_BG_U16,
    }
}

fn build_superpixel_ratio_clipped_bayer_dng() -> Vec<u8> {
    let mut raw_bytes = Vec::with_capacity((SUPERPIXEL_BAYER_W * SUPERPIXEL_BAYER_H * 2) as usize);
    let (cx, cy) = (SUPERPIXEL_BAYER_W / 2, SUPERPIXEL_BAYER_H / 2);
    for y in 0..SUPERPIXEL_BAYER_H {
        let dy = y.abs_diff(cy);
        for x in 0..SUPERPIXEL_BAYER_W {
            let dx = x.abs_diff(cx);
            let ch = match (y & 1, x & 1) {
                (0, 0) => 0,
                (1, 1) => 2,
                _ => 1,
            };
            let sample = clipped_region_sample(
                ch,
                dx,
                dy,
                (SUPERPIXEL_CORE_HALF_W, SUPERPIXEL_CORE_HALF_H),
                (SUPERPIXEL_RING_HALF_W, SUPERPIXEL_RING_HALF_H),
            );
            raw_bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let meta = synthetic_wb_metadata("Synthetic", "Bayer-Superpixel-Test");
    let mut dng_bytes = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng_bytes,
        &raw_bytes,
        DngSize {
            width: SUPERPIXEL_BAYER_W,
            height: SUPERPIXEL_BAYER_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::Bayer(BayerCfa::Rggb)),
            profile_tables: None,
        },
    )
    .expect("write 640x480 clipped Bayer DNG");
    dng_bytes
}

fn build_superpixel_ratio_clipped_xtrans_dng() -> Vec<u8> {
    let xtrans = XTransCfaPattern::FUJIFILM_DEFAULT;
    let mut raw_bytes =
        Vec::with_capacity((SUPERPIXEL_XTRANS_W * SUPERPIXEL_XTRANS_H * 2) as usize);
    let (cx, cy) = (SUPERPIXEL_XTRANS_W / 2, SUPERPIXEL_XTRANS_H / 2);
    for y in 0..SUPERPIXEL_XTRANS_H {
        let dy = y.abs_diff(cy);
        for x in 0..SUPERPIXEL_XTRANS_W {
            let dx = x.abs_diff(cx);
            let ch = match xtrans.color_at(y, x) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            let sample = clipped_region_sample(
                ch,
                dx,
                dy,
                (SUPERPIXEL_CORE_HALF_W, SUPERPIXEL_CORE_HALF_H),
                (SUPERPIXEL_RING_HALF_W, SUPERPIXEL_RING_HALF_H),
            );
            raw_bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let meta = synthetic_wb_metadata("Synthetic", "XTrans-Superpixel-Test");
    let mut dng_bytes = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng_bytes,
        &raw_bytes,
        DngSize {
            width: SUPERPIXEL_XTRANS_W,
            height: SUPERPIXEL_XTRANS_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(xtrans)),
            profile_tables: None,
        },
    )
    .expect("write 504x360 clipped X-Trans DNG");
    dng_bytes
}

fn sample_pixel_at_fraction(plane: &[[f32; 3]], size: PixelSize, fx: f32, fy: f32) -> [f32; 3] {
    let w = size.width as usize;
    let h = size.height as usize;
    let x = usize::try_from(size.width.saturating_sub(1)).expect("width fits usize");
    let y = usize::try_from(size.height.saturating_sub(1)).expect("height fits usize");
    let px = (f64::from(size.width) * f64::from(fx)).round().max(0.0);
    let py = (f64::from(size.height) * f64::from(fy)).round().max(0.0);
    let mut ix = 0_usize;
    while ix < x && f64::from(u32::try_from(ix).expect("ix fits u32")) < px {
        ix += 1;
    }
    let mut iy = 0_usize;
    while iy < y && f64::from(u32::try_from(iy).expect("iy fits u32")) < py {
        iy += 1;
    }
    plane[iy.min(h - 1) * w + ix.min(w - 1)]
}

#[test]
fn bayer_superpixel_ratio_preview_honors_custom_highlight_reconstruct() {
    let dng = build_superpixel_ratio_clipped_bayer_dng();
    let recipe_auto = base_underexposed_raw_recipe(HighlightReconstructConfig::DEFAULT);
    let recipe_off = base_underexposed_raw_recipe(HighlightReconstructConfig {
        mode: HighlightReconstructMode::Off,
        ..HighlightReconstructConfig::DEFAULT
    });
    let recipe_wls_105 = base_underexposed_raw_recipe(HighlightReconstructConfig {
        mode: HighlightReconstructMode::AutoPyramid,
        white_level_scale: HLRECON_MAX_WHITE_LEVEL_SCALE,
        ..HighlightReconstructConfig::DEFAULT
    });

    let full_off = decode_raw_preview_plane(&dng, &recipe_off, u32::MAX)
        .expect("full-res Bayer Off preview plane");
    let prev_off = decode_raw_preview_plane(&dng, &recipe_off, SUPERPIXEL_BAYER_PREVIEW_LONG_EDGE)
        .expect("superpixel-ratio Bayer Off preview plane");
    let prev_auto =
        decode_raw_preview_plane(&dng, &recipe_auto, SUPERPIXEL_BAYER_PREVIEW_LONG_EDGE)
            .expect("superpixel-ratio Bayer AutoPyramid preview plane");
    let prev_wls =
        decode_raw_preview_plane(&dng, &recipe_wls_105, SUPERPIXEL_BAYER_PREVIEW_LONG_EDGE)
            .expect("superpixel-ratio Bayer white_level_scale=1.05 preview plane");

    let full_center_g = sample_pixel_at_fraction(&full_off.plane, full_off.size, 0.5, 0.5)[1];
    let off_center_g = sample_pixel_at_fraction(&prev_off.plane, prev_off.size, 0.5, 0.5)[1];
    let auto_center_g = sample_pixel_at_fraction(&prev_auto.plane, prev_auto.size, 0.5, 0.5)[1];
    let wls_center_g = sample_pixel_at_fraction(&prev_wls.plane, prev_wls.size, 0.5, 0.5)[1];
    assert!(
        off_center_g < SUPERPIXEL_MAX_UNLIFTED_GREEN,
        "Bayer Off preview must not lift clipped green via superpixel shortcut: off={off_center_g}, auto={auto_center_g}"
    );
    assert!(
        (off_center_g - full_center_g).abs() <= SUPERPIXEL_OFF_FULL_RES_TOL,
        "Bayer Off preview ({off_center_g}) must match full-res Off ({full_center_g})"
    );
    assert!(
        auto_center_g - off_center_g > SUPERPIXEL_MIN_GREEN_DIFF,
        "Bayer AutoPyramid ({auto_center_g}) must lift clipped highlight above Off ({off_center_g})"
    );
    assert!(
        wls_center_g - off_center_g > SUPERPIXEL_MIN_GREEN_DIFF,
        "Bayer white_level_scale=1.05 ({wls_center_g}) must still lift fully clipped center above Off ({off_center_g})"
    );

    // Near-clip ring (`dx = 108` => `fx = (320 + 108) / 640 = 0.66875`, `G = 64950/65535 = 0.9911`):
    // clipped at default `0.987`, stays unclipped at `1.0` when `white_level_scale = 1.05`.
    let ring_auto_g = sample_pixel_at_fraction(&prev_auto.plane, prev_auto.size, 0.67, 0.5)[1];
    let ring_wls_g = sample_pixel_at_fraction(&prev_wls.plane, prev_wls.size, 0.67, 0.5)[1];
    let ring_off_g = sample_pixel_at_fraction(&prev_off.plane, prev_off.size, 0.67, 0.5)[1];
    assert!(
        (ring_auto_g - ring_wls_g).abs() > SUPERPIXEL_MIN_RING_DIFF,
        "Bayer white_level_scale=1.05 ({ring_wls_g}) must differ from AutoPyramid ({ring_auto_g}) at near-clip ring"
    );
    assert!(
        (ring_wls_g - ring_off_g).abs() <= SUPERPIXEL_OFF_FULL_RES_TOL,
        "Bayer white_level_scale=1.05 ({ring_wls_g}) must leave sub-1.0 near-clip ring unlifted like Off ({ring_off_g})"
    );
}

#[test]
fn xtrans_superpixel_ratio_preview_honors_custom_highlight_reconstruct() {
    let dng = build_superpixel_ratio_clipped_xtrans_dng();
    let recipe_auto = base_underexposed_raw_recipe(HighlightReconstructConfig::DEFAULT);
    let recipe_off = base_underexposed_raw_recipe(HighlightReconstructConfig {
        mode: HighlightReconstructMode::Off,
        ..HighlightReconstructConfig::DEFAULT
    });

    let full_off = decode_raw_preview_plane(&dng, &recipe_off, u32::MAX)
        .expect("full-res X-Trans Off preview plane");
    let prev_off = decode_raw_preview_plane(&dng, &recipe_off, SUPERPIXEL_XTRANS_PREVIEW_LONG_EDGE)
        .expect("superpixel-ratio X-Trans Off preview plane");
    let prev_auto =
        decode_raw_preview_plane(&dng, &recipe_auto, SUPERPIXEL_XTRANS_PREVIEW_LONG_EDGE)
            .expect("superpixel-ratio X-Trans AutoPyramid preview plane");

    let full_center_g = sample_pixel_at_fraction(&full_off.plane, full_off.size, 0.5, 0.5)[1];
    let off_center_g = sample_pixel_at_fraction(&prev_off.plane, prev_off.size, 0.5, 0.5)[1];
    let auto_center_g = sample_pixel_at_fraction(&prev_auto.plane, prev_auto.size, 0.5, 0.5)[1];
    assert!(
        off_center_g < SUPERPIXEL_MAX_UNLIFTED_GREEN,
        "X-Trans Off preview must not lift clipped green via hardcoded 0.987 superpixel: off={off_center_g}, auto={auto_center_g}"
    );
    assert!(
        (off_center_g - full_center_g).abs() <= SUPERPIXEL_OFF_FULL_RES_TOL,
        "X-Trans Off preview ({off_center_g}) must match full-res Off ({full_center_g})"
    );
    assert!(
        auto_center_g - off_center_g > SUPERPIXEL_MIN_GREEN_DIFF,
        "X-Trans AutoPyramid ({auto_center_g}) must lift clipped highlight above Off ({off_center_g})"
    );
}

const FRAMED_NON_RAW_DIM: u32 = 16;
const FRAMED_OP3_DISTORTION: [f32; 5] = [-0.12, 0.04, 0.0, 0.0, 0.0];
const FRAMED_OP3_INTRINSICS: [f32; 5] = [64.0, 64.0, 32.0, 24.0, 0.0];
const FRAMED_NON_RAW_RGB: [u8; 3] = [120, 150, 180];

fn build_clipped_highlight_bayer_dng_with_opcode3() -> Vec<u8> {
    use filmic_engine::pipeline::dng_opcode::build_camera2_warp_rectilinear_opcode_list3;

    let mut raw_bytes = Vec::with_capacity((DNG_W * DNG_H * 2) as usize);
    let (cx, cy) = (DNG_W / 2, DNG_H / 2);
    for y in 0..DNG_H {
        let dy = y.abs_diff(cy);
        for x in 0..DNG_W {
            let dx = x.abs_diff(cx);
            let ch = match (y & 1, x & 1) {
                (0, 0) => 0,
                (1, 1) => 2,
                _ => 1,
            };
            let sample = clipped_region_sample(ch, dx, dy, (10, 8), (16, 14));
            raw_bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let op3_bytes = build_camera2_warp_rectilinear_opcode_list3(
        &FRAMED_OP3_DISTORTION,
        &FRAMED_OP3_INTRINSICS,
        DNG_W,
        DNG_H,
    )
    .expect("build OpcodeList3 WarpRectilinear");
    let meta = synthetic_wb_metadata("Synthetic", "Framed-Opcode3-Test");
    let mut dng_bytes = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng_bytes,
        &raw_bytes,
        DngSize {
            width: DNG_W,
            height: DNG_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration {
            opcode_list_3: Some(&op3_bytes),
            ..SensorDngOpticalCalibration::default()
        },
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::Bayer(BayerCfa::Rggb)),
            profile_tables: None,
        },
    )
    .expect("write clipped Bayer DNG with OpcodeList3");
    dng_bytes
}

#[test]
fn cli_framed_8bit_hilite_mode_preserves_opcode3_and_rejects_non_raw() {
    let dir = TempDir::new().expect("temp dir");
    let dng_path = dir.path().join("clipped_op3.dng");
    fs::write(&dng_path, build_clipped_highlight_bayer_dng_with_opcode3())
        .expect("write clipped OpcodeList3 DNG");

    let recipe_auto = base_underexposed_raw_recipe(HighlightReconstructConfig::DEFAULT);
    let recipe_path = dir.path().join("auto.filmic");
    fs::write(
        &recipe_path,
        serde_json::to_string(&recipe_auto).expect("serialize auto recipe"),
    )
    .expect("write auto recipe");

    let out_default = dir.path().join("framed_default.png");
    let out_auto = dir.path().join("framed_auto.png");
    let out_off = dir.path().join("framed_off.png");

    run_from_args([
        "filmic",
        "develop",
        dng_path.to_str().expect("utf8"),
        "--recipe",
        recipe_path.to_str().expect("utf8"),
        "--frame-style",
        "gallery-white",
        "-o",
        out_default.to_str().expect("utf8"),
    ])
    .expect("framed 8-bit DNG without --hilite-mode succeeds");

    run_from_args([
        "filmic",
        "develop",
        dng_path.to_str().expect("utf8"),
        "--recipe",
        recipe_path.to_str().expect("utf8"),
        "--frame-style",
        "gallery-white",
        "--hilite-mode",
        "auto-pyramid",
        "-o",
        out_auto.to_str().expect("utf8"),
    ])
    .expect("framed 8-bit DNG with --hilite-mode auto-pyramid succeeds");

    run_from_args([
        "filmic",
        "develop",
        dng_path.to_str().expect("utf8"),
        "--recipe",
        recipe_path.to_str().expect("utf8"),
        "--frame-style",
        "gallery-white",
        "--hilite-mode",
        "off",
        "-o",
        out_off.to_str().expect("utf8"),
    ])
    .expect("framed 8-bit DNG with --hilite-mode off succeeds");

    let default_bytes = fs::read(&out_default).expect("read framed_default.png");
    let auto_bytes = fs::read(&out_auto).expect("read framed_auto.png");
    let off_bytes = fs::read(&out_off).expect("read framed_off.png");
    assert_eq!(
        default_bytes, auto_bytes,
        "framed 8-bit DNG with --hilite-mode auto-pyramid must be byte-identical to un-overridden framed DNG"
    );
    assert_mean_rgb_diff_gt_one(
        &decode_rgb_bytes(&auto_bytes, "framed auto PNG"),
        &decode_rgb_bytes(&off_bytes, "framed off PNG"),
        "framed 8-bit --hilite-mode auto-pyramid vs off",
    );

    let raster = image::RgbImage::from_pixel(
        FRAMED_NON_RAW_DIM,
        FRAMED_NON_RAW_DIM,
        image::Rgb(FRAMED_NON_RAW_RGB),
    );
    let non_raw_png = dir.path().join("non_raw.png");
    let non_raw_tif = dir.path().join("non_raw.tif");
    raster
        .save_with_format(&non_raw_png, image::ImageFormat::Png)
        .expect("write non-RAW PNG");
    raster
        .save_with_format(&non_raw_tif, image::ImageFormat::Tiff)
        .expect("write non-RAW TIFF");

    for (label, input) in [("PNG", &non_raw_png), ("TIFF", &non_raw_tif)] {
        let rej_out = dir.path().join(format!("rejected_{label}.png"));
        let err = run_from_args([
            "filmic",
            "develop",
            input.to_str().expect("utf8"),
            "--frame-style",
            "gallery-white",
            "--hilite-mode",
            "off",
            "-o",
            rej_out.to_str().expect("utf8"),
        ])
        .expect_err(&format!(
            "framed non-RAW {label} with --hilite-mode off must fail loudly"
        ));
        assert!(
            err.contains("--hilite") || err.contains("--demosaic"),
            "non-RAW {label} error must name RAW override flags, got: {err}"
        );
    }
}
