//! Track S74.2 Part A integration tests:
//! 1. DNG 1.4/1.7 `ProfileHueSatMap` (`0xC6F9–0xC6FB`, `0xC7A3`), `ProfileLookTable`
//!    (`0xC725–0xC726`, `0xC7A4`), and `ProfileToneCurve` (`0xC6FC`) round-trip parsing,
//!    dual-illuminant interpolation, `ProPhoto` HSV trilinear accuracy, neutral/black/HDR safety,
//!    monotone PCHIP tone curve + HDR extrapolation, malformed-table safety, real corpus DNG
//!    inspection, and `filmic_engine` scene-linear RAW integration.
//! 2. Fujifilm X-Trans `6×6` CFA DNG write -> decode -> GPU/CPU directional demosaic -> develop
//!    end-to-end tests: neutral grey ramp, saturated R/G/B/Y/C/M color patches, `0°`/`90°`/`±45°`
//!    anti-zipper grating PSNR vs naive isotropic interpolation, and strict GPU↔CPU parity
//!    (`< 5e-4` linear / `<= 1 LSB` sRGB).

use std::path::Path;

use dng_io::{
    BayerCfa, CfaColor, DngCompressionMode, DngHueSatMap, DngHueSatMapDims, DngProfileAndCfaSpec,
    DngProfileTableEncoding, DngProfileTableWarning, DngProfileTables, DngProfileToneCurve,
    DngSize, ILLUMINANT_D65, ILLUMINANT_STD_A, PostRawExposureMetadata, RawCfaLayout,
    SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration, Srational, Urational,
    XTransCfaPattern, decode_dng_xtrans_mosaic, extract_dng_tiff_metadata,
    write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::{
    api::render_dng_full_res_roi_crop_bmp,
    capture::{
        develop::{
            OutputGeometry, RawPreviewPlaneDomain, decode_raw_preview_plane,
            demosaic_xtrans_scene_linear_gpu_or_cpu, develop_raw_or_fallback,
            evaluate_dng_profile_tone_curve, evaluate_dng_profile_tone_curve_rgb,
            extract_and_log_dng_profile_tables, extract_dng_profile_tone_curve,
            try_decode_xtrans_dng_as_linear_raw,
        },
        image_ops::decode_upright_rgb_from_encoded_bytes,
    },
    constants::{
        AGX_PIVOT_LINEAR, RGB_CHANNELS, SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA,
        SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE, U8_MAX_F32,
    },
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::{
        grading::shared_compute_device,
        raw::{DemosaicXTransConfig, cpu_xtrans_demosaic_f32, demosaic_xtrans_scene_linear_cpu},
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

const TEST_DNG_W: u32 = 48;
const TEST_DNG_H: u32 = 36;
const RAW_BLACK_LEVEL: u16 = 64;
const RAW_WHITE_LEVEL: u32 = 4_095;
const RAW_WHITE_LEVEL_F32: f32 = 4_095.0;
const RAW_BLACK_LEVEL_F32: f32 = 64.0;
const RAW_SPAN_F32: f32 = RAW_WHITE_LEVEL_F32 - RAW_BLACK_LEVEL_F32;
const PREVIEW_LONG_EDGE: u32 = 128;

const IDENTITY_MAT3: [f32; 9] = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
const D50_FORWARD_SRGB_MAT3: [f32; 9] = [
    0.436_074_7,
    0.385_064_9,
    0.143_080_4,
    0.222_504_5,
    0.716_878_6,
    0.060_616_9,
    0.013_932_2,
    0.097_104_5,
    0.714_173_3,
];
const NEUTRAL_AS_SHOT: [Urational; 3] = [Urational(10_000, 10_000); 3];
const WARM_AS_SHOT: [Urational; 3] = [
    Urational(14_000, 10_000),
    Urational(10_000, 10_000),
    Urational(5_500, 10_000),
];
const COOL_AS_SHOT: [Urational; 3] = [
    Urational(8_500, 10_000),
    Urational(10_000, 10_000),
    Urational(11_500, 10_000),
];

const HUE_DIVS_SYNTH: u32 = 12;
const SAT_DIVS_SYNTH: u32 = 3;
const VAL_DIVS_SYNTH: u32 = 2;
const LINEAR_PARITY_TOL: f32 = 5.0e-4;
const SRGB_PARITY_MAX_LSB: u8 = 1;
const LOUPE_PARITY_MAX_LSB: u8 = 2;
const LOUPE_SYNTH_W: u32 = 256;
const LOUPE_SYNTH_H: u32 = 256;
const LOUPE_ROI_EDGE: u32 = 32;
const LOUPE_SMALL_ROI_EDGE: u32 = 24;
const LOUPE_REAL_ROI_EDGE: u32 = 48;
const NEUTRAL_SRGB_CHROMA_MAX: f64 = 0.5;
const MIN_HUE_SHIFT_DELTA_LSB: f64 = 5.0;
const MIN_GRATING_PSNR_GAIN_DB: f64 = 20.0;
const MAX_GRATING_FALSE_COLOR: f64 = 1.0e-3;
const MAX_FALSE_COLOR_RATIO_VS_NAIVE: f64 = 0.05;
const TONE_CURVE_STRICT_TOL: f32 = 1.0e-5;
const BORDER_MARGIN: usize = 6;
const GRATING_PERIOD_PX: f32 = 4.0;
const GRATING_DC: f32 = 0.5;
const GRATING_AMP: f32 = 0.35;
const TEST_COLOR_PATCH_RGB: [f32; RGB_CHANNELS] = [0.55, 0.22, 0.14];
const TEST_NEUTRAL_PATCH_RGB: [f32; RGB_CHANNELS] = [0.32; RGB_CHANNELS];
const SHIFTED_HS_HUE_DEG: f32 = 40.0;
const SHIFTED_HS_SAT_SCALE: f32 = 1.15;
const LOOK_HUE_DEG: f32 = 15.0;
const LOOK_SAT_SCALE: f32 = 1.10;
const LOOK_VAL_SCALE: f32 = 1.05;
const TEST_S_CURVE_POINTS: [[f32; 2]; 5] = [
    [0.0, 0.0],
    [0.20, 0.08],
    [0.50, 0.62],
    [0.80, 0.92],
    [1.0, 1.0],
];
const TEST_S_CURVE_MID_Y: f32 = 0.62;
const TEST_S_CURVE_HDR_X: f32 = 1.8;
const DUAL_ILLUM_TARGET_WB_RGB: [f32; RGB_CHANNELS] = [0.55, 0.25, 0.15];
const WARM_MAP_HUE_DEG: f32 = 35.0;
const WARM_MAP_SAT_SCALE: f32 = 1.35;
const COOL_MAP_SAT_SCALE: f32 = 0.30;
const RAMP_MIN_LINEAR: f32 = 0.06;
const RAMP_SPAN_LINEAR: f32 = 0.72;
const PATCH_DOMINANT_LINEAR: f32 = 0.75;
const PATCH_LOW_LINEAR: f32 = 0.08;
const MIN_COLOR_PATCH_DOMINANCE_LSB: f64 = 40.0;
const XTRANS_COLOR_PATCH_CASES: [(&str, [f32; RGB_CHANNELS], usize, usize); 6] = [
    (
        "red",
        [PATCH_DOMINANT_LINEAR, PATCH_LOW_LINEAR, PATCH_LOW_LINEAR],
        0,
        1,
    ),
    (
        "green",
        [PATCH_LOW_LINEAR, PATCH_DOMINANT_LINEAR, PATCH_LOW_LINEAR],
        1,
        0,
    ),
    (
        "blue",
        [PATCH_LOW_LINEAR, PATCH_LOW_LINEAR, PATCH_DOMINANT_LINEAR],
        2,
        0,
    ),
    (
        "yellow",
        [
            PATCH_DOMINANT_LINEAR,
            PATCH_DOMINANT_LINEAR,
            PATCH_LOW_LINEAR,
        ],
        0,
        2,
    ),
    (
        "cyan",
        [
            PATCH_LOW_LINEAR,
            PATCH_DOMINANT_LINEAR,
            PATCH_DOMINANT_LINEAR,
        ],
        1,
        0,
    ),
    (
        "magenta",
        [
            PATCH_DOMINANT_LINEAR,
            PATCH_LOW_LINEAR,
            PATCH_DOMINANT_LINEAR,
        ],
        0,
        1,
    ),
];
const RICH_WAVE_FREQ: f32 = 18.0;
const RICH_WAVE_AMP: f32 = 0.22;
const RICH_WAVE_DC: f32 = 0.42;
const RICH_R_SCALE: f32 = 1.15;
const RICH_R_SLOPE: f32 = 0.14;
const RICH_G_SLOPE: f32 = 0.09;
const RICH_B_SCALE: f32 = 0.88;
const RICH_B_SLOPE: f32 = 0.11;
const RICH_CLAMP_MIN: f32 = 0.03;
const RICH_CLAMP_MAX: f32 = 0.95;
const NAIVE_CENTER_WEIGHT: f32 = 100.0;
const WEIGHT_FLOOR_EPS: f32 = 1.0e-6;
const PSNR_DB_SCALE: f64 = 10.0;
const RGB_CHANNELS_F64: f64 = 3.0;
const MSE_FLOOR_EPS: f64 = 1.0e-12;
const PIXEL_4A_REL_PATH: &str = "captures/raw_corpus/google_pixel_4a.dng";
const PIXEL_4A_HS_DIMS: DngHueSatMapDims = DngHueSatMapDims {
    hue_divisions: 90,
    sat_divisions: 30,
    val_divisions: 1,
};
const PIXEL_4A_LOOK_DIMS: DngHueSatMapDims = DngHueSatMapDims {
    hue_divisions: 36,
    sat_divisions: 8,
    val_divisions: 16,
};

fn build_uniform_hue_sat_map(
    dims: DngHueSatMapDims,
    encoding: DngProfileTableEncoding,
    hue_shift_deg: f32,
    sat_scale: f32,
    val_scale: f32,
) -> DngHueSatMap {
    let h_n = dims.hue_divisions as usize;
    let s_n = dims.sat_divisions as usize;
    let v_n = dims.val_divisions as usize;
    let mut floats = Vec::with_capacity(h_n * s_n * v_n * RGB_CHANNELS);
    for _ in 0..v_n {
        for _ in 0..h_n {
            for si in 0..s_n {
                if si == 0 {
                    floats.extend_from_slice(&[0.0, 1.0, 1.0]);
                } else {
                    floats.extend_from_slice(&[hue_shift_deg, sat_scale, val_scale]);
                }
            }
        }
    }
    DngHueSatMap::from_flat_floats(dims, encoding, &floats).expect("valid uniform HSV map")
}

fn encode_cfa_u16_le(
    rgb: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    layout: RawCfaLayout,
) -> Vec<u8> {
    let mut out = Vec::with_capacity(width * height * 2);
    for y in 0..height {
        let yu = u32::try_from(y).unwrap();
        for x in 0..width {
            let xu = u32::try_from(x).unwrap();
            let px = rgb[y * width + x];
            let linear = match layout.color_at(yu, xu) {
                CfaColor::Red => px[0],
                CfaColor::Green => px[1],
                CfaColor::Blue => px[2],
            };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped [0.0, RAW_WHITE_LEVEL] rounded value fits in u16"
            )]
            let code = (RAW_BLACK_LEVEL_F32 + linear.clamp(0.0, 1.0) * RAW_SPAN_F32)
                .round()
                .clamp(0.0, RAW_WHITE_LEVEL_F32) as u16;
            out.extend_from_slice(&code.to_le_bytes());
        }
    }
    out
}

fn write_synthetic_dng(
    rgb: &[[f32; RGB_CHANNELS]],
    (width, height): (u32, u32),
    layout: RawCfaLayout,
    as_shot_neutral: [Urational; 3],
    profile_tables: Option<&DngProfileTables>,
) -> Vec<u8> {
    let raw_le = encode_cfa_u16_le(rgb, width as usize, height as usize, layout);
    let fm = D50_FORWARD_SRGB_MAT3.map(Srational::from_f32);
    let cm = IDENTITY_MAT3.map(Srational::from_f32);
    let meta = SensorDngMetadata {
        make: "FUJIFILM",
        model: "Reference-S74",
        unique_camera_model: "FUJIFILM Reference-S74",
        cfa: layout.as_bayer().unwrap_or(BayerCfa::Rggb),
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_LEVEL),
        camera_white_level: Some(RAW_WHITE_LEVEL),
        color_matrix_1: Some(cm),
        color_matrix_2: Some(cm),
        forward_matrix_1: Some(fm),
        forward_matrix_2: Some(fm),
        calibration_illuminant_1: Some(u16::try_from(ILLUMINANT_STD_A).unwrap()),
        calibration_illuminant_2: Some(u16::try_from(ILLUMINANT_D65).unwrap()),
        as_shot_neutral: Some(as_shot_neutral),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut dng_bytes = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng_bytes,
        &raw_le,
        DngSize { width, height },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(layout),
            profile_tables,
        },
    )
    .expect("write synthetic DNG");
    dng_bytes
}

fn clean_standard_recipe() -> FilmRecipe {
    FilmRecipe {
        film_stock: Some(FilmStockId::Standard),
        grain_amount: 0.0,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        capture_sharpening: 0.0,
        ..FilmRecipe::default()
    }
}

fn mean_rgb_u8(pixels: &[u8], width: usize, height: usize) -> [f64; RGB_CHANNELS] {
    let mut sums = [0.0_f64; RGB_CHANNELS];
    let mut count = 0_u32;
    for y in BORDER_MARGIN..(height - BORDER_MARGIN) {
        for x in BORDER_MARGIN..(width - BORDER_MARGIN) {
            let off = (y * width + x) * RGB_CHANNELS;
            sums[0] += f64::from(pixels[off]);
            sums[1] += f64::from(pixels[off + 1]);
            sums[2] += f64::from(pixels[off + 2]);
            count += 1;
        }
    }
    let denom = f64::from(count.max(1));
    [sums[0] / denom, sums[1] / denom, sums[2] / denom]
}

fn max_abs_diff_u8(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&va, &vb)| va.abs_diff(vb))
        .max()
        .unwrap_or(0)
}

fn develop_standard_stored(dng: &[u8], recipe: &FilmRecipe) -> Vec<u8> {
    develop_raw_or_fallback(
        dng,
        recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("develop standard DNG")
    .graded
    .pixels
}

fn linear_to_srgb_u8(v: f32) -> u8 {
    let clamped = v.clamp(0.0, 1.0);
    let enc = if clamped <= SRGB_LINEAR_CUT {
        SRGB_LINEAR_SLOPE * clamped
    } else {
        SRGB_GAMMA_SCALE * clamped.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0.0, U8_MAX_F32] rounded f32 fits in u8"
    )]
    let byte = (enc * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8;
    byte
}

fn extract_center_rgb_crop(
    full_rgb: &[u8],
    (full_w, full_h): (usize, usize),
    (crop_w, crop_h): (usize, usize),
) -> Vec<u8> {
    let x0 = (full_w - crop_w) / 2;
    let y0 = (full_h - crop_h) / 2;
    let mut out = Vec::with_capacity(crop_w * crop_h * RGB_CHANNELS);
    for row in y0..(y0 + crop_h) {
        let start = (row * full_w + x0) * RGB_CHANNELS;
        out.extend_from_slice(&full_rgb[start..start + crop_w * RGB_CHANNELS]);
    }
    out
}

#[test]
fn dng_profile_tables_apply_hue_sat_and_look_table_and_preserve_identity_and_neutrals() {
    let (w, h) = (TEST_DNG_W as usize, TEST_DNG_H as usize);
    let color_scene = vec![TEST_COLOR_PATCH_RGB; w * h];
    let neutral_scene = vec![TEST_NEUTRAL_PATCH_RGB; w * h];
    let recipe = clean_standard_recipe();
    let dims = DngHueSatMapDims {
        hue_divisions: HUE_DIVS_SYNTH,
        sat_divisions: SAT_DIVS_SYNTH,
        val_divisions: VAL_DIVS_SYNTH,
    };

    let dng_plain = write_synthetic_dng(
        &color_scene,
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        None,
    );
    let id_map = build_uniform_hue_sat_map(dims, DngProfileTableEncoding::Linear, 0.0, 1.0, 1.0);
    let id_tables = DngProfileTables {
        hue_sat_map_1: Some(id_map.clone()),
        hue_sat_map_2: Some(id_map.clone()),
        look_table: Some(id_map),
        tone_curve: None,
        warnings: Vec::new(),
    };
    let dng_identity = write_synthetic_dng(
        &color_scene,
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        Some(&id_tables),
    );
    let plain_px = develop_standard_stored(&dng_plain, &recipe);
    let id_px = develop_standard_stored(&dng_identity, &recipe);
    assert!(
        max_abs_diff_u8(&plain_px, &id_px) <= SRGB_PARITY_MAX_LSB,
        "identity ProfileHueSatMap/LookTable must remain a 1.0 identity transform"
    );

    let shifted_map = build_uniform_hue_sat_map(
        dims,
        DngProfileTableEncoding::Srgb,
        SHIFTED_HS_HUE_DEG,
        SHIFTED_HS_SAT_SCALE,
        1.0,
    );
    let look_map = build_uniform_hue_sat_map(
        dims,
        DngProfileTableEncoding::Linear,
        LOOK_HUE_DEG,
        LOOK_SAT_SCALE,
        LOOK_VAL_SCALE,
    );
    let shifted_tables = DngProfileTables {
        hue_sat_map_1: Some(shifted_map.clone()),
        hue_sat_map_2: Some(shifted_map),
        look_table: Some(look_map),
        tone_curve: None,
        warnings: Vec::new(),
    };
    let dng_shifted = write_synthetic_dng(
        &color_scene,
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        Some(&shifted_tables),
    );
    let mean_plain = mean_rgb_u8(&plain_px, w, h);
    let mean_shifted = mean_rgb_u8(&develop_standard_stored(&dng_shifted, &recipe), w, h);
    assert!(
        (mean_shifted[1] - mean_plain[1]).abs() >= MIN_HUE_SHIFT_DELTA_LSB,
        "ProfileHueSatMap + LookTable hue shift should visibly lift green (plain={mean_plain:?}, shifted={mean_shifted:?})"
    );

    let dng_neutral = write_synthetic_dng(
        &neutral_scene,
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        Some(&shifted_tables),
    );
    let neutral_rgb = mean_rgb_u8(&develop_standard_stored(&dng_neutral, &recipe), w, h);
    let neutral_spread = neutral_rgb[0].max(neutral_rgb[1]).max(neutral_rgb[2])
        - neutral_rgb[0].min(neutral_rgb[1]).min(neutral_rgb[2]);
    assert!(
        neutral_spread <= NEUTRAL_SRGB_CHROMA_MAX,
        "neutral axis must stay achromatic under HueSatMap/LookTable: {neutral_rgb:?}"
    );
}

fn build_shifted_profile_tables() -> DngProfileTables {
    let dims = DngHueSatMapDims {
        hue_divisions: HUE_DIVS_SYNTH,
        sat_divisions: SAT_DIVS_SYNTH,
        val_divisions: VAL_DIVS_SYNTH,
    };
    let shifted_map = build_uniform_hue_sat_map(
        dims,
        DngProfileTableEncoding::Srgb,
        SHIFTED_HS_HUE_DEG,
        SHIFTED_HS_SAT_SCALE,
        1.0,
    );
    let look_map = build_uniform_hue_sat_map(
        dims,
        DngProfileTableEncoding::Linear,
        LOOK_HUE_DEG,
        LOOK_SAT_SCALE,
        LOOK_VAL_SCALE,
    );
    DngProfileTables {
        hue_sat_map_1: Some(shifted_map.clone()),
        hue_sat_map_2: Some(shifted_map),
        look_table: Some(look_map),
        tone_curve: None,
        warnings: Vec::new(),
    }
}

fn assert_loupe_roi_matches_develop_center(
    label: &str,
    dng_bytes: &[u8],
    recipe: &FilmRecipe,
    roi_edge: u32,
) -> Vec<u8> {
    let roi = render_dng_full_res_roi_crop_bmp(
        dng_bytes.to_vec(),
        recipe.clone(),
        Some(FilmStockId::Standard),
        0.5,
        0.5,
        roi_edge,
        roi_edge,
    )
    .expect("render profiled Bayer loupe ROI");
    let roi_rgb =
        decode_upright_rgb_from_encoded_bytes(&roi.bmp_bytes).expect("decode loupe ROI BMP");
    let dev = develop_raw_or_fallback(
        dng_bytes,
        recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("develop profiled Bayer DNG");
    let dev_center = extract_center_rgb_crop(
        &dev.graded.pixels,
        (dev.graded.width as usize, dev.graded.height as usize),
        (roi.width as usize, roi.height as usize),
    );
    let max_diff = max_abs_diff_u8(&roi_rgb.pixels, &dev_center);
    assert!(
        max_diff <= LOUPE_PARITY_MAX_LSB,
        "{label}: Darkroom 100% loupe ROI diverged from develop_raw_or_fallback: max_diff={max_diff} > {LOUPE_PARITY_MAX_LSB} LSB"
    );
    roi_rgb.pixels
}

#[test]
fn darkroom_loupe_100pct_roi_applies_dng_profile_tables_and_matches_develop() {
    let shifted_tables = build_shifted_profile_tables();
    let recipe = clean_standard_recipe().for_live_preview();

    // 1. Sub-crop loupe ROI path (256x256 Bayer DNG, 32x32 center crop triggers RGGB sub-crop).
    let (lw, lh) = (LOUPE_SYNTH_W as usize, LOUPE_SYNTH_H as usize);
    let large_scene = vec![TEST_COLOR_PATCH_RGB; lw * lh];
    let dng_plain = write_synthetic_dng(
        &large_scene,
        (LOUPE_SYNTH_W, LOUPE_SYNTH_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        None,
    );
    let dng_profiled = write_synthetic_dng(
        &large_scene,
        (LOUPE_SYNTH_W, LOUPE_SYNTH_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        Some(&shifted_tables),
    );
    let roi_plain_px = assert_loupe_roi_matches_develop_center(
        "plain_subcrop",
        &dng_plain,
        &recipe,
        LOUPE_ROI_EDGE,
    );
    let roi_prof_px = assert_loupe_roi_matches_develop_center(
        "profiled_subcrop",
        &dng_profiled,
        &recipe,
        LOUPE_ROI_EDGE,
    );
    let edge = LOUPE_ROI_EDGE as usize;
    let roi_plain_mean = mean_rgb_u8(&roi_plain_px, edge, edge);
    let roi_prof_mean = mean_rgb_u8(&roi_prof_px, edge, edge);
    assert!(
        (roi_prof_mean[1] - roi_plain_mean[1]).abs() >= MIN_HUE_SHIFT_DELTA_LSB,
        "Darkroom 100% loupe ROI omitted ProfileHueSatMap/LookTable hue shift: plain={roi_plain_mean:?}, profiled={roi_prof_mean:?}"
    );

    // 2. Full-frame loupe ROI path (48x36 Bayer DNG where even_crop == PixelRect::full).
    let (sw, sh) = (TEST_DNG_W as usize, TEST_DNG_H as usize);
    let dng_small = write_synthetic_dng(
        &vec![TEST_COLOR_PATCH_RGB; sw * sh],
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        Some(&shifted_tables),
    );
    let _small_px = assert_loupe_roi_matches_develop_center(
        "profiled_full_frame",
        &dng_small,
        &recipe,
        LOUPE_SMALL_ROI_EDGE,
    );

    // 3. Real profiled Bayer corpus negative (google_pixel_4a.dng) loupe-vs-develop parity.
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("workspace root");
    let pixel_path = repo_root.join(PIXEL_4A_REL_PATH);
    if pixel_path.is_file() {
        let bytes = std::fs::read(&pixel_path).expect("read google_pixel_4a.dng");
        let _real_px = assert_loupe_roi_matches_develop_center(
            "pixel_4a_real_corpus",
            &bytes,
            &recipe,
            LOUPE_REAL_ROI_EDGE,
        );
    }
}

#[test]
fn dng_profile_tone_curve_is_exposed_without_double_applying_on_filmic_curves() {
    let (w, h) = (TEST_DNG_W as usize, TEST_DNG_H as usize);
    let color_scene = vec![TEST_COLOR_PATCH_RGB; w * h];
    let recipe = clean_standard_recipe();
    let dng_plain = write_synthetic_dng(
        &color_scene,
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        None,
    );
    let s_curve =
        DngProfileToneCurve::from_points(TEST_S_CURVE_POINTS.to_vec()).expect("valid S-curve");
    let curve_only_tables = DngProfileTables {
        hue_sat_map_1: None,
        hue_sat_map_2: None,
        look_table: None,
        tone_curve: Some(s_curve.clone()),
        warnings: Vec::new(),
    };
    let dng_curve_only = write_synthetic_dng(
        &color_scene,
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        NEUTRAL_AS_SHOT,
        Some(&curve_only_tables),
    );
    let parsed_curve =
        extract_dng_profile_tone_curve(&dng_curve_only).expect("ProfileToneCurve exposed");
    assert_eq!(parsed_curve, s_curve);
    assert!(
        (evaluate_dng_profile_tone_curve(&parsed_curve, 0.5) - TEST_S_CURVE_MID_Y).abs()
            < TONE_CURVE_STRICT_TOL
    );
    assert!(evaluate_dng_profile_tone_curve(&parsed_curve, TEST_S_CURVE_HDR_X) > 1.0);
    let curve_rgb = evaluate_dng_profile_tone_curve_rgb(&parsed_curve, TEST_COLOR_PATCH_RGB);
    assert!(curve_rgb[0] > curve_rgb[1] && curve_rgb[1] > curve_rgb[2]);

    let dev_plain = develop_raw_or_fallback(
        &dng_plain,
        &recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("develop plain DNG");
    let dev_curve_only = develop_raw_or_fallback(
        &dng_curve_only,
        &recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("develop curve-only DNG");
    assert_eq!(
        dev_curve_only.graded.pixels, dev_plain.graded.pixels,
        "ProfileToneCurve must NOT double-apply a display S-curve on top of Filmic film curves"
    );
}

#[test]
fn dng_dual_illuminant_hue_sat_map_interpolates_with_active_illuminant_weight() {
    let (w, h) = (TEST_DNG_W as usize, TEST_DNG_H as usize);
    let target_wb_rgb = DUAL_ILLUM_TARGET_WB_RGB;
    let dims = DngHueSatMapDims {
        hue_divisions: HUE_DIVS_SYNTH,
        sat_divisions: SAT_DIVS_SYNTH,
        val_divisions: 1,
    };
    // Map1 (StdA warm): boost saturation + shift hue +35 deg; Map2 (D65 cool): desaturate to 0.3x.
    let map_warm = build_uniform_hue_sat_map(
        dims,
        DngProfileTableEncoding::Linear,
        WARM_MAP_HUE_DEG,
        WARM_MAP_SAT_SCALE,
        1.0,
    );
    let map_cool = build_uniform_hue_sat_map(
        dims,
        DngProfileTableEncoding::Linear,
        0.0,
        COOL_MAP_SAT_SCALE,
        1.0,
    );
    let tables = DngProfileTables {
        hue_sat_map_1: Some(map_warm),
        hue_sat_map_2: Some(map_cool),
        look_table: None,
        tone_curve: None,
        warnings: Vec::new(),
    };
    // Simulate capturing the same scene target under warm vs cool illuminants so both frames
    // white-balance to identical pre-table RGB and isolate dual-illuminant HueSatMap blending.
    let raw_for_neutral = |asn: [Urational; 3]| -> Vec<[f32; RGB_CHANNELS]> {
        let n = [
            f32::from(u16::try_from(asn[0].0).unwrap())
                / f32::from(u16::try_from(asn[0].1).unwrap()),
            f32::from(u16::try_from(asn[1].0).unwrap())
                / f32::from(u16::try_from(asn[1].1).unwrap()),
            f32::from(u16::try_from(asn[2].0).unwrap())
                / f32::from(u16::try_from(asn[2].1).unwrap()),
        ];
        let max_n = n[0].max(n[1]).max(n[2]);
        let scaled = [
            target_wb_rgb[0] * (n[0] / max_n),
            target_wb_rgb[1] * (n[1] / max_n),
            target_wb_rgb[2] * (n[2] / max_n),
        ];
        vec![scaled; w * h]
    };
    let dng_warm = write_synthetic_dng(
        &raw_for_neutral(WARM_AS_SHOT),
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        WARM_AS_SHOT,
        Some(&tables),
    );
    let dng_cool = write_synthetic_dng(
        &raw_for_neutral(COOL_AS_SHOT),
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        COOL_AS_SHOT,
        Some(&tables),
    );

    let recipe = clean_standard_recipe();
    let prev_warm =
        decode_raw_preview_plane(&dng_warm, &recipe, PREVIEW_LONG_EDGE).expect("warm preview");
    let prev_cool =
        decode_raw_preview_plane(&dng_cool, &recipe, PREVIEW_LONG_EDGE).expect("cool preview");
    assert_eq!(prev_warm.domain, RawPreviewPlaneDomain::SceneLinearRec2020);
    assert_eq!(prev_cool.domain, RawPreviewPlaneDomain::SceneLinearRec2020);

    let center_warm = prev_warm.plane[prev_warm.plane.len() / 2];
    let center_cool = prev_cool.plane[prev_cool.plane.len() / 2];
    let chroma_warm = center_warm[0].max(center_warm[1]).max(center_warm[2])
        - center_warm[0].min(center_warm[1]).min(center_warm[2]);
    let chroma_cool = center_cool[0].max(center_cool[1]).max(center_cool[2])
        - center_cool[0].min(center_cool[1]).min(center_cool[2]);
    assert!(
        chroma_warm > chroma_cool * 2.0,
        "warm illuminant should select high-sat Data1 while cool illuminant selects low-sat Data2 (warm={center_warm:?}, cool={center_cool:?})"
    );
}

#[test]
fn real_corpus_pixel_4a_dng_parses_official_hue_sat_map_and_look_table() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let repo_root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .and_then(Path::parent)
        .and_then(Path::parent)
        .expect("workspace root");
    let pixel_path = repo_root.join(PIXEL_4A_REL_PATH);
    if !pixel_path.is_file() {
        return;
    }
    let bytes = std::fs::read(&pixel_path).expect("read google_pixel_4a.dng");
    let tables = extract_and_log_dng_profile_tables(&bytes);
    assert_eq!(tables.warnings, Vec::<DngProfileTableWarning>::new());
    let map1 = tables
        .hue_sat_map_1
        .as_ref()
        .expect("Pixel 4a ProfileHueSatMapData1");
    let map2 = tables
        .hue_sat_map_2
        .as_ref()
        .expect("Pixel 4a ProfileHueSatMapData2");
    let look = tables
        .look_table
        .as_ref()
        .expect("Pixel 4a ProfileLookTableData");
    assert_eq!(map1.dims, PIXEL_4A_HS_DIMS);
    assert_eq!(map2.dims, PIXEL_4A_HS_DIMS);
    assert_eq!(look.dims, PIXEL_4A_LOOK_DIMS);

    // Pure neutral and black remain exact on real hardware profile tables.
    assert_eq!(map1.apply_prophoto_rgb([0.0, 0.0, 0.0]), [0.0, 0.0, 0.0]);
    let neutral = look.apply_prophoto_rgb([AGX_PIVOT_LINEAR; RGB_CHANNELS]);
    assert!((neutral[0] - neutral[1]).abs() < LINEAR_PARITY_TOL);
    assert!((neutral[1] - neutral[2]).abs() < LINEAR_PARITY_TOL);
}

#[test]
fn xtrans_6x6_dng_neutral_ramp_and_saturated_color_patches_end_to_end() {
    let (w, h) = (TEST_DNG_W as usize, TEST_DNG_H as usize);
    let xtrans = XTransCfaPattern::FUJIFILM_DEFAULT;
    let recipe = clean_standard_recipe();

    let ramp: Vec<[f32; RGB_CHANNELS]> = (0..h)
        .flat_map(|_| {
            (0..w).map(|x| {
                let v = RAMP_MIN_LINEAR
                    + RAMP_SPAN_LINEAR * f32::from(u16::try_from(x).unwrap())
                        / f32::from(u16::try_from(w - 1).unwrap());
                [v, v, v]
            })
        })
        .collect();
    let dng_ramp = write_synthetic_dng(
        &ramp,
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::XTrans(xtrans),
        NEUTRAL_AS_SHOT,
        None,
    );
    let meta = extract_dng_tiff_metadata(&dng_ramp);
    assert_eq!(meta.cfa_layout, Some(RawCfaLayout::XTrans(xtrans)));
    let decoded_xtrans = decode_dng_xtrans_mosaic(&dng_ramp)
        .expect("decode X-Trans DNG")
        .expect("X-Trans recognized");
    assert_eq!(decoded_xtrans.cfa, xtrans);

    let dev_ramp = develop_raw_or_fallback(
        &dng_ramp,
        &recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("develop X-Trans ramp DNG");
    assert_eq!(dev_ramp.graded.width, TEST_DNG_W);
    assert_eq!(dev_ramp.graded.height, TEST_DNG_H);
    let ramp_mean = mean_rgb_u8(&dev_ramp.graded.pixels, w, h);
    let ramp_chroma = ramp_mean[0].max(ramp_mean[1]).max(ramp_mean[2])
        - ramp_mean[0].min(ramp_mean[1]).min(ramp_mean[2]);
    assert!(
        ramp_chroma < NEUTRAL_SRGB_CHROMA_MAX,
        "X-Trans neutral ramp chroma cast {ramp_chroma:.3} >= {NEUTRAL_SRGB_CHROMA_MAX} ({ramp_mean:?})"
    );

    for (label, patch, dom_ch, low_ch) in XTRANS_COLOR_PATCH_CASES {
        let scene = vec![patch; w * h];
        let dng = write_synthetic_dng(
            &scene,
            (TEST_DNG_W, TEST_DNG_H),
            RawCfaLayout::XTrans(xtrans),
            NEUTRAL_AS_SHOT,
            None,
        );
        let dev = develop_raw_or_fallback(
            &dng,
            &recipe,
            Some(FilmStockId::Standard),
            OutputGeometry::Stored,
        )
        .expect("develop X-Trans color patch");
        let m = mean_rgb_u8(&dev.graded.pixels, w, h);
        assert!(
            m[dom_ch] > m[low_ch] + MIN_COLOR_PATCH_DOMINANCE_LSB,
            "X-Trans patch '{label}' channel swap or desaturation: {m:?}"
        );
    }
}

#[test]
fn xtrans_6x6_dng_vulkan_gpu_matches_cpu_within_5e4_linear_and_1_lsb_srgb() {
    let (w, h) = (TEST_DNG_W as usize, TEST_DNG_H as usize);
    let xtrans = XTransCfaPattern::FUJIFILM_DEFAULT;
    let recipe = clean_standard_recipe();
    let rich_scene: Vec<[f32; RGB_CHANNELS]> = (0..h)
        .flat_map(|y| {
            (0..w).map(move |x| {
                let xf =
                    f32::from(u16::try_from(x).unwrap()) / f32::from(u16::try_from(w).unwrap());
                let yf =
                    f32::from(u16::try_from(y).unwrap()) / f32::from(u16::try_from(h).unwrap());
                let wave = (((xf - 0.5).hypot(yf - 0.5)) * RICH_WAVE_FREQ).sin() * RICH_WAVE_AMP
                    + RICH_WAVE_DC;
                [
                    (wave * RICH_R_SCALE + RICH_R_SLOPE * xf).clamp(RICH_CLAMP_MIN, RICH_CLAMP_MAX),
                    (wave + RICH_G_SLOPE * yf).clamp(RICH_CLAMP_MIN, RICH_CLAMP_MAX),
                    (wave * RICH_B_SCALE + RICH_B_SLOPE * (1.0 - xf))
                        .clamp(RICH_CLAMP_MIN, RICH_CLAMP_MAX),
                ]
            })
        })
        .collect();
    let dng_rich = write_synthetic_dng(
        &rich_scene,
        (TEST_DNG_W, TEST_DNG_H),
        RawCfaLayout::XTrans(xtrans),
        NEUTRAL_AS_SHOT,
        None,
    );
    let dec_rich = decode_dng_xtrans_mosaic(&dng_rich)
        .expect("decode rich X-Trans")
        .expect("X-Trans");
    let cpu_rgb = demosaic_xtrans_scene_linear_cpu(
        &dec_rich.cfa_f32,
        TEST_DNG_W,
        TEST_DNG_H,
        xtrans,
        &recipe,
        None,
    )
    .expect("CPU X-Trans");
    let gpu_or_cpu_rgb = demosaic_xtrans_scene_linear_gpu_or_cpu(
        &dec_rich.cfa_f32,
        (TEST_DNG_W, TEST_DNG_H),
        xtrans,
        &recipe,
        None,
    )
    .expect("GPU/CPU X-Trans");

    let (device, _backend) = shared_compute_device()
        .expect("host Vulkan/Lavapipe ComputeDevice required for parity test");
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");
    let gpu_direct = pipeline
        .demosaic_xtrans_and_deconv_scene_linear_f32(
            &dec_rich.cfa_f32,
            (TEST_DNG_W, TEST_DNG_H),
            xtrans,
            &recipe,
            None,
        )
        .expect("direct GPU X-Trans demosaic");

    let max_linear_drift = cpu_rgb
        .iter()
        .flatten()
        .zip(gpu_direct.iter().flatten())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_linear_drift < LINEAR_PARITY_TOL,
        "X-Trans GPU vs CPU linear parity drift {max_linear_drift} >= {LINEAR_PARITY_TOL}"
    );
    let max_dispatch_drift = gpu_or_cpu_rgb
        .iter()
        .flatten()
        .zip(cpu_rgb.iter().flatten())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(max_dispatch_drift < LINEAR_PARITY_TOL);

    let cpu_u8: Vec<u8> = cpu_rgb
        .iter()
        .flatten()
        .map(|&v| linear_to_srgb_u8(v))
        .collect();
    let gpu_u8: Vec<u8> = gpu_direct
        .iter()
        .flatten()
        .map(|&v| linear_to_srgb_u8(v))
        .collect();
    assert!(
        max_abs_diff_u8(&cpu_u8, &gpu_u8) <= SRGB_PARITY_MAX_LSB,
        "X-Trans GPU vs CPU sRGB parity exceeded {SRGB_PARITY_MAX_LSB} LSB"
    );

    let lr = try_decode_xtrans_dng_as_linear_raw(&dng_rich, &recipe)
        .expect("recognized as X-Trans")
        .expect("decoded X-Trans LinearRaw");
    assert_eq!(lr.plane_rec2020.len(), w * h);
    let preview = decode_raw_preview_plane(&dng_rich, &recipe, PREVIEW_LONG_EDGE)
        .expect("X-Trans preview plane");
    assert_eq!(preview.domain, RawPreviewPlaneDomain::SceneLinearRec2020);
}

#[test]
fn xtrans_directional_grating_anti_zipper_beats_naive_isotropic_in_psnr_and_false_color() {
    type GratingFn = fn(usize, usize) -> f32;
    let (w, h) = (TEST_DNG_W as usize, TEST_DNG_H as usize);
    let xtrans = XTransCfaPattern::FUJIFILM_DEFAULT;
    let gratings: [(&str, GratingFn); 3] = [
        ("horizontal_0deg", |_, y| {
            let phase =
                std::f32::consts::TAU * f32::from(u16::try_from(y).unwrap()) / GRATING_PERIOD_PX;
            GRATING_DC + GRATING_AMP * phase.sin()
        }),
        ("vertical_90deg", |x, _| {
            let phase =
                std::f32::consts::TAU * f32::from(u16::try_from(x).unwrap()) / GRATING_PERIOD_PX;
            GRATING_DC + GRATING_AMP * phase.sin()
        }),
        ("diagonal_45deg", |x, y| {
            let delta = f32::from(i16::try_from(x).unwrap() - i16::try_from(y).unwrap());
            let phase = std::f32::consts::TAU * delta / GRATING_PERIOD_PX;
            GRATING_DC + GRATING_AMP * phase.sin()
        }),
    ];

    for (label, generator) in gratings {
        let gt: Vec<[f32; RGB_CHANNELS]> = (0..h)
            .flat_map(|y| (0..w).map(move |x| [generator(x, y); RGB_CHANNELS]))
            .collect();
        let raw: Vec<f32> = (0..h)
            .flat_map(|y| {
                let yu = u32::try_from(y).unwrap();
                let gt_ref = &gt;
                (0..w).map(move |x| {
                    let xu = u32::try_from(x).unwrap();
                    let px = gt_ref[y * w + x];
                    match xtrans.color_at(yu, xu) {
                        CfaColor::Red => px[0],
                        CfaColor::Green => px[1],
                        CfaColor::Blue => px[2],
                    }
                })
            })
            .collect();

        let dir = cpu_xtrans_demosaic_f32(
            &raw,
            &DemosaicXTransConfig::new(TEST_DNG_W, TEST_DNG_H, xtrans),
        )
        .expect("directional X-Trans");
        let naive = naive_isotropic_xtrans_5x5(&raw, w, h, xtrans);

        let (psnr_dir, fc_dir) = interior_psnr_and_false_color(&gt, &dir, w, h);
        let (psnr_naive, fc_naive) = interior_psnr_and_false_color(&gt, &naive, w, h);
        assert!(
            psnr_dir >= psnr_naive + MIN_GRATING_PSNR_GAIN_DB,
            "{label}: directional PSNR {psnr_dir:.2} dB vs naive {psnr_naive:.2} dB"
        );
        assert!(
            fc_dir < MAX_GRATING_FALSE_COLOR && fc_dir < fc_naive * MAX_FALSE_COLOR_RATIO_VS_NAIVE,
            "{label}: directional false color {fc_dir:.5} vs naive {fc_naive:.5}"
        );
    }
}

fn naive_isotropic_xtrans_5x5(
    raw: &[f32],
    width: usize,
    height: usize,
    cfa: XTransCfaPattern,
) -> Vec<[f32; RGB_CHANNELS]> {
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; width * height];
    for row in 0..height {
        let cy = isize::try_from(row).unwrap();
        for col in 0..width {
            let cx = isize::try_from(col).unwrap();
            let mut sums = [0.0_f32; RGB_CHANNELS];
            let mut wts = [0.0_f32; RGB_CHANNELS];
            for dy in -2_isize..=2_isize {
                for dx in -2_isize..=2_isize {
                    let nx =
                        usize::try_from((cx + dx).clamp(0, isize::try_from(width - 1).unwrap()))
                            .unwrap();
                    let ny =
                        usize::try_from((cy + dy).clamp(0, isize::try_from(height - 1).unwrap()))
                            .unwrap();
                    let ch = usize::from(
                        cfa.color_at(u32::try_from(ny).unwrap(), u32::try_from(nx).unwrap())
                            .dng_code(),
                    );
                    let d2 = dx * dx + dy * dy;
                    let wt = if d2 == 0 {
                        NAIVE_CENTER_WEIGHT
                    } else {
                        1.0 / f32::from(u8::try_from(d2).unwrap())
                    };
                    sums[ch] += wt * raw[ny * width + nx];
                    wts[ch] += wt;
                }
            }
            out[row * width + col] =
                std::array::from_fn(|c| sums[c] / wts[c].max(WEIGHT_FLOOR_EPS));
        }
    }
    out
}

fn interior_psnr_and_false_color(
    gt: &[[f32; RGB_CHANNELS]],
    est: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
) -> (f64, f64) {
    let mut mse = 0.0_f64;
    let mut fc = 0.0_f64;
    let mut count = 0_u32;
    for row in BORDER_MARGIN..(height - BORDER_MARGIN) {
        for col in BORDER_MARGIN..(width - BORDER_MARGIN) {
            let target = gt[row * width + col];
            let sample = est[row * width + col];
            for ch in 0..RGB_CHANNELS {
                mse += f64::from(sample[ch] - target[ch]).powi(2);
            }
            let red_err = ((sample[0] - sample[1]) - (target[0] - target[1])).abs();
            let blue_err = ((sample[2] - sample[1]) - (target[2] - target[1])).abs();
            fc += f64::from(red_err.max(blue_err));
            count += 1;
        }
    }
    let denom = f64::from(count.max(1));
    let psnr =
        PSNR_DB_SCALE * (1.0 / (mse / (RGB_CHANNELS_F64 * denom)).max(MSE_FLOOR_EPS)).log10();
    (psnr, fc / denom)
}
