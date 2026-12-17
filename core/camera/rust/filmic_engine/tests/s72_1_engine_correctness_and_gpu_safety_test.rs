//! Track S72.1 regression and parity tests (`P0.1`–`P0.7`):
//! - `P0.1`: Display P3 ICC + film grain + log mode preservation without `for_live_preview()` stripping.
//! - `P0.2`: Zoomed/cropped DNG full-frame Stage-3 lens correction + `LensCorrectionMode::Off` honesty
//!   in fallback mosaic development and exposure-match proxy precomputation.
//! - `P0.3`: Portrait (`RightTop`) RAW upright rotation before horizon roll / keystone warping.
//! - `P0.4`: Untiled fused GPU Bayer `DngNoiseModel` baseline-exposure gain scaling + HDR headroom
//!   bailout so scene-linear ISO 21496-1 gain maps are emitted.
//! - `P0.5`: `develop_log_video_clip_frames_flat` custom recipe preservation & direct flat output parity.
//! - `P0.6`: 1:1 DNG loupe ROI decode caching & full-frame tile-context parity (grain, vignette,
//!   halation, and radial distortion across landscape Bayer, portrait Bayer, and `LinearRaw` DNGs).
//! - `P0.7`: `CheckedOutMultiscalePyramidScratch` error-recovery & tiled float-plane dispatch parity.

use std::sync::Arc;

use filmic_engine::{
    api::{
        HardwareLogSource, develop_dng_bytes, export_synthetic_raw_dng,
        render_dng_full_res_roi_crop_bmp,
        video::{
            build_synthetic_10bit_log_frame_samples, develop_log_video_clip_frames,
            develop_log_video_clip_frames_flat,
        },
    },
    capture::{
        develop::{
            OutputGeometry, UngradedPreviewPolicy, develop_mosaic,
            develop_mosaic_with_ungraded_policy, develop_raw_or_fallback, develop_raw_with_framing,
            develop_rgb,
        },
        exposure_match::solve_preview_exposure_match,
        finishing::{
            AspectFrame, CaptureFinishing, FramingSpec, OutputResolution, PreviewExposureMatch,
            plan_finishing,
        },
        transform::{PixelRect, PixelSize, TiffOrientation},
    },
    color_science::{DISPLAY_P3_ICC_PROFILE, MultiscalePyramidConfig, OutputColorSpace},
    constants::{CFA_U16_MAX_F32, RGB_CHANNELS},
    cpu_reference::cpu_grade_float_plane_owned_with_noise_reference,
    gpu_compute_kernels::{FilmicComputePipeline, SceneLinearBayerInput},
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::{
            DngFixVignetteRadialOpcode, DngNoiseModel, DngWarpRectilinearOpcode,
            encode_dng_opcode_list_stream,
        },
        grading::shared_compute_device,
        negative::{
            RawMosaic, decode_and_normalize_mosaic,
            transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
    },
    presets::{FilmStockId, preset_for_stock},
    recipe::{FilmRecipe, LensCorrectionMode, MonitoringOverlays, SensorLogMode},
    scopes::SyntheticScenePreset,
    tiling::{cpu_grade_float_plane_tiled_with_limit_reference, requires_tiling},
};

const DNG_PHOTOMETRIC_CFA: u32 = 32_803;
const DNG_PHOTOMETRIC_LINEAR_RAW: u32 = 34_892;
const RATIONAL_SCALE_DENOM: u32 = 10_000;
const SRATIONAL_SCALE_DENOM: i32 = 10_000;
const ILLUM_STD_A_CODE: u16 = 17;
const ILLUM_D65_CODE: u16 = 21;
const DNG_BITS_PER_SAMPLE: u16 = 16;
const DNG_WHITE_LEVEL_U16: u32 = 65_535;
const IDENTITY_CM_BP: [[i32; 3]; 3] = [
    [SRATIONAL_SCALE_DENOM, 0, 0],
    [0, SRATIONAL_SCALE_DENOM, 0],
    [0, 0, SRATIONAL_SCALE_DENOM],
];
const IDENTITY_MAT3_F32: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

const TIFF_TAG_SUBFILE_TYPE: u16 = 0x00FE;
const TIFF_TAG_IMAGE_WIDTH: u16 = 0x0100;
const TIFF_TAG_IMAGE_LENGTH: u16 = 0x0101;
const TIFF_TAG_BITS_PER_SAMPLE: u16 = 0x0102;
const TIFF_TAG_COMPRESSION: u16 = 0x0103;
const TIFF_TAG_PHOTOMETRIC: u16 = 0x0106;
const TIFF_TAG_MAKE: u16 = 0x010F;
const TIFF_TAG_MODEL: u16 = 0x0110;
const TIFF_TAG_STRIP_OFFSETS: u16 = 0x0111;
const TIFF_TAG_ORIENTATION: u16 = 0x0112;
const TIFF_TAG_SAMPLES_PER_PIXEL: u16 = 0x0115;
const TIFF_TAG_ROWS_PER_STRIP: u16 = 0x0116;
const TIFF_TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
const TIFF_TAG_PLANAR_CONFIG: u16 = 0x011C;
const TIFF_TAG_CFA_REPEAT_DIM: u16 = 0x828D;
const TIFF_TAG_CFA_PATTERN: u16 = 0x828E;
const TIFF_TAG_DNG_VERSION: u16 = 0xC612;
const TIFF_TAG_BLACK_LEVEL: u16 = 0xC61A;
const TIFF_TAG_WHITE_LEVEL: u16 = 0xC61D;
const TIFF_TAG_COLOR_MATRIX_1: u16 = 0xC621;
const TIFF_TAG_COLOR_MATRIX_2: u16 = 0xC622;
const TIFF_TAG_AS_SHOT_NEUTRAL: u16 = 0xC628;
const TIFF_TAG_BASELINE_EXPOSURE: u16 = 0xC62A;
const TIFF_TAG_CALIBRATION_ILLUM_1: u16 = 0xC65A;
const TIFF_TAG_CALIBRATION_ILLUM_2: u16 = 0xC65B;
const TIFF_TAG_OPCODE_LIST_3: u16 = 0xC74E;

const TIFF_TYPE_BYTE: u16 = 1;
const TIFF_TYPE_ASCII: u16 = 2;
const TIFF_TYPE_SHORT: u16 = 3;
const TIFF_TYPE_LONG: u16 = 4;
const TIFF_TYPE_RATIONAL: u16 = 5;
const TIFF_TYPE_UNDEFINED: u16 = 7;
const TIFF_TYPE_SRATIONAL: u16 = 10;
const TIFF_HEADER_BYTES: usize = 8;
const TIFF_ENTRY_BYTES: usize = 12;
const TIFF_IFD_COUNT_BYTES: usize = 2;
const TIFF_IFD_NEXT_BYTES: usize = 4;
const TIFF_INLINE_MAX_BYTES: usize = 4;
const TIFF_MAGIC_LE: u16 = 42;

const TEST_DNG_W: u32 = 128;
const TEST_DNG_H: u32 = 96;
const TEST_LOUPE_W: u32 = 160;
const TEST_LOUPE_H: u32 = 120;
const TEST_LOUPE_ROI_W: u32 = 36;
const TEST_LOUPE_ROI_H: u32 = 28;
const TEST_ISO: u32 = 200;
const TEST_SHUTTER_S: f32 = 1.0 / 125.0;
const TEST_FOCUS_M: f32 = 1.5;
const TEST_JPEG_QUALITY_HIGH: u8 = 100;
const TEST_GRAIN_STRONG: f32 = 0.65;
const TEST_VIGNETTE_STRONG: f32 = 0.70;
const TEST_HALATION_STRONG: f32 = 0.45;
const TEST_DISTORTION_BARREL: f32 = -0.14;
const TEST_ZOOM_CROP_FACTOR: f32 = 1.6;
const TEST_VIG_COEFF_STAGE3: f64 = 0.75;
const TEST_VIG_COEFF_STAGE3_F32: f32 = 0.75;
const TEST_VIG_COEFF_EXPOSURE: f64 = 1.25;
const TEST_WARP_K1: f64 = 1.10;
const TEST_WARP_K2: f64 = -0.10;
const TEST_ODD_W: u32 = 33;
const TEST_ODD_H: u32 = 25;
const TEST_PORTRAIT_W: u32 = 96;
const TEST_PORTRAIT_H: u32 = 64;
const TEST_KEYSTONE_PITCH: f32 = 0.35;
const TEST_KEYSTONE_YAW: f32 = -0.28;
const TEST_HORIZON_ROLL_DEG: f32 = 7.5;
const TEST_GPU_BAYER_W: u32 = 64;
const TEST_GPU_BAYER_H: u32 = 48;
const TEST_BASELINE_EV_2_BP: i32 = 20_000;
const TEST_BASELINE_GAIN_4X: f32 = 4.0;
const TEST_HDR_HEADROOM_STOPS: f32 = 1.5;
const TEST_NOISE_A: f32 = 0.015;
const TEST_NOISE_B: f32 = 0.002;
const TEST_NOISE_ISO_NORM: f32 = 32.0;
const TEST_HIGH_ISO: u32 = 3200;
const TEST_CLARITY_STRONG: f32 = 0.75;
const TEST_FLAT_VIDEO_W: u32 = 8;
const TEST_FLAT_VIDEO_H: u32 = 6;
const TEST_FLAT_VIDEO_FRAMES: u32 = 3;
const TEST_FLAT_VIDEO_EV: f32 = 1.4;
const TEST_FLAT_VIDEO_TEMP_K: f32 = 7400.0;
const TEST_FLAT_VIDEO_CONTRAST: f32 = 1.25;
const TEST_PYRAMID_SIDE: u32 = 64;
const TEST_TILED_FLOAT_W: u32 = 96;
const TEST_TILED_FLOAT_H: u32 = 64;
const TEST_FORCED_SMALL_BINDING_BYTES: u64 = 32_768;
const TEST_EXPOSURE_MATCH_TARGET_IRE: f32 = 58.0;
const MIN_STAGE3_DIFF_SUM: u64 = 1_000;
const MIN_EXPOSURE_MATCH_EV_DELTA: f32 = 0.04;
const MAX_PARITY_U8_DIFF: u8 = 2;
const MAX_GPU_NOISE_U8_DIFF: u8 = 1;
const MIN_CORNER_BRIGHTEN_DELTA: f32 = 4.0;
const BASE_SIGNAL_NORM: f32 = 0.35;
const HIGHLIGHT_SIGNAL_NORM: f32 = 0.72;
const STRIPE_BRIGHT_U16: u16 = 56_000;
const STRIPE_BG_U16: u16 = 9_000;
const STRIPE_THICKNESS_PX: u32 = 10;

struct SyntheticDngSpec<'a> {
    width: u32,
    height: u32,
    samples_per_pixel: u16,
    photometric: u32,
    orientation: TiffOrientation,
    baseline_exposure_ev_bp: Option<i32>,
    opcode_3: Option<&'a [u8]>,
    samples_u16: &'a [u16],
}

impl<'a> SyntheticDngSpec<'a> {
    const fn cfa(width: u32, height: u32, samples_u16: &'a [u16]) -> Self {
        Self {
            width,
            height,
            samples_per_pixel: 1,
            photometric: DNG_PHOTOMETRIC_CFA,
            orientation: TiffOrientation::TopLeft,
            baseline_exposure_ev_bp: None,
            opcode_3: None,
            samples_u16,
        }
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 fits losslessly in u16"
)]
fn quantize_u16(val: f32) -> u16 {
    (val.clamp(0.0, 1.0) * CFA_U16_MAX_F32).round() as u16
}

fn encode_srational_mat3(mat_bp: &[[i32; 3]; 3]) -> Vec<u8> {
    mat_bp
        .iter()
        .flatten()
        .flat_map(|&num| [num.to_le_bytes(), SRATIONAL_SCALE_DENOM.to_le_bytes()].concat())
        .collect()
}

fn build_dng_ifd_entries(
    spec: &SyntheticDngSpec<'_>,
    strip_len: usize,
) -> Vec<(u16, u16, u32, Vec<u8>)> {
    let u32_e = |t: u16, v: u32| (t, TIFF_TYPE_LONG, 1_u32, v.to_le_bytes().to_vec());
    let u16_e = |t: u16, vs: &[u16]| {
        let b: Vec<u8> = vs.iter().flat_map(|v| v.to_le_bytes()).collect();
        (
            t,
            TIFF_TYPE_SHORT,
            u32::try_from(vs.len()).expect("u16 count"),
            b,
        )
    };
    let mut entries = vec![
        u32_e(TIFF_TAG_SUBFILE_TYPE, 0),
        u32_e(TIFF_TAG_IMAGE_WIDTH, spec.width),
        u32_e(TIFF_TAG_IMAGE_LENGTH, spec.height),
        u16_e(
            TIFF_TAG_BITS_PER_SAMPLE,
            &vec![DNG_BITS_PER_SAMPLE; usize::from(spec.samples_per_pixel)],
        ),
        u16_e(TIFF_TAG_COMPRESSION, &[1]),
        u16_e(
            TIFF_TAG_PHOTOMETRIC,
            &[u16::try_from(spec.photometric).expect("photometric u16")],
        ),
        (TIFF_TAG_MAKE, TIFF_TYPE_ASCII, 7, b"Filmic\0".to_vec()),
        (TIFF_TAG_MODEL, TIFF_TYPE_ASCII, 10, b"FilmicPro\0".to_vec()),
        u32_e(TIFF_TAG_STRIP_OFFSETS, 0),
        u16_e(TIFF_TAG_ORIENTATION, &[spec.orientation.tag_value()]),
        u16_e(TIFF_TAG_SAMPLES_PER_PIXEL, &[spec.samples_per_pixel]),
        u32_e(TIFF_TAG_ROWS_PER_STRIP, spec.height),
        u32_e(
            TIFF_TAG_STRIP_BYTE_COUNTS,
            u32::try_from(strip_len).expect("strip len u32"),
        ),
        u16_e(TIFF_TAG_PLANAR_CONFIG, &[1]),
        (TIFF_TAG_DNG_VERSION, TIFF_TYPE_BYTE, 4, vec![1, 4, 0, 0]),
        (
            TIFF_TAG_BLACK_LEVEL,
            TIFF_TYPE_RATIONAL,
            1,
            [0_u32.to_le_bytes(), 1_u32.to_le_bytes()].concat(),
        ),
        u32_e(TIFF_TAG_WHITE_LEVEL, DNG_WHITE_LEVEL_U16),
        (
            TIFF_TAG_COLOR_MATRIX_1,
            TIFF_TYPE_SRATIONAL,
            9,
            encode_srational_mat3(&IDENTITY_CM_BP),
        ),
        (
            TIFF_TAG_COLOR_MATRIX_2,
            TIFF_TYPE_SRATIONAL,
            9,
            encode_srational_mat3(&IDENTITY_CM_BP),
        ),
        (
            TIFF_TAG_AS_SHOT_NEUTRAL,
            TIFF_TYPE_RATIONAL,
            3,
            [RATIONAL_SCALE_DENOM; 3]
                .into_iter()
                .flat_map(|n| [n.to_le_bytes(), RATIONAL_SCALE_DENOM.to_le_bytes()].concat())
                .collect(),
        ),
        u16_e(TIFF_TAG_CALIBRATION_ILLUM_1, &[ILLUM_STD_A_CODE]),
        u16_e(TIFF_TAG_CALIBRATION_ILLUM_2, &[ILLUM_D65_CODE]),
    ];
    if spec.photometric == DNG_PHOTOMETRIC_CFA {
        entries.extend([
            u16_e(TIFF_TAG_CFA_REPEAT_DIM, &[2, 2]),
            (TIFF_TAG_CFA_PATTERN, TIFF_TYPE_BYTE, 4, vec![0, 1, 1, 2]),
        ]);
    }
    if let Some(ev_bp) = spec.baseline_exposure_ev_bp {
        entries.push((
            TIFF_TAG_BASELINE_EXPOSURE,
            TIFF_TYPE_SRATIONAL,
            1,
            [ev_bp.to_le_bytes(), SRATIONAL_SCALE_DENOM.to_le_bytes()].concat(),
        ));
    }
    if let Some(op3) = spec.opcode_3 {
        entries.push((
            TIFF_TAG_OPCODE_LIST_3,
            TIFF_TYPE_UNDEFINED,
            u32::try_from(op3.len()).expect("op3 len"),
            op3.to_vec(),
        ));
    }
    entries.sort_by_key(|e| e.0);
    entries
}

fn build_synthetic_dng(spec: &SyntheticDngSpec<'_>) -> Vec<u8> {
    let strip_bytes: Vec<u8> = spec
        .samples_u16
        .iter()
        .flat_map(|w| w.to_le_bytes())
        .collect();
    let entries = build_dng_ifd_entries(spec, strip_bytes.len());
    let entry_count = u16::try_from(entries.len()).expect("ifd entry count");
    let payload_base = TIFF_HEADER_BYTES
        + TIFF_IFD_COUNT_BYTES
        + entries.len() * TIFF_ENTRY_BYTES
        + TIFF_IFD_NEXT_BYTES;
    let mut payload = Vec::new();
    let mut raw_entries: Vec<(u16, u16, u32, [u8; 4])> = Vec::with_capacity(entries.len());
    for (tag, ty, count, data) in entries {
        if tag == TIFF_TAG_STRIP_OFFSETS {
            raw_entries.push((tag, ty, count, [0; 4]));
        } else if data.len() <= TIFF_INLINE_MAX_BYTES {
            let mut inline = [0_u8; 4];
            inline[..data.len()].copy_from_slice(&data);
            raw_entries.push((tag, ty, count, inline));
        } else {
            let offset = u32::try_from(payload_base + payload.len()).expect("payload offset");
            payload.extend_from_slice(&data);
            if payload.len() % 2 != 0 {
                payload.push(0);
            }
            raw_entries.push((tag, ty, count, offset.to_le_bytes()));
        }
    }
    let strip_offset = u32::try_from(payload_base + payload.len()).expect("strip offset");
    for entry in &mut raw_entries {
        if entry.0 == TIFF_TAG_STRIP_OFFSETS {
            entry.3 = strip_offset.to_le_bytes();
        }
    }

    let mut out = Vec::with_capacity(payload_base + payload.len() + strip_bytes.len());
    out.extend_from_slice(b"II");
    out.extend_from_slice(&TIFF_MAGIC_LE.to_le_bytes());
    out.extend_from_slice(
        &u32::try_from(TIFF_HEADER_BYTES)
            .expect("ifd0")
            .to_le_bytes(),
    );
    out.extend_from_slice(&entry_count.to_le_bytes());
    for (tag, ty, count, val) in raw_entries {
        out.extend_from_slice(&tag.to_le_bytes());
        out.extend_from_slice(&ty.to_le_bytes());
        out.extend_from_slice(&count.to_le_bytes());
        out.extend_from_slice(&val);
    }
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&payload);
    out.extend_from_slice(&strip_bytes);
    out
}

fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&lhs, &rhs)| lhs.abs_diff(rhs))
        .max()
        .unwrap_or(0)
}

fn sum_u8_diff(a: &[u8], b: &[u8]) -> u64 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&lhs, &rhs)| u64::from(lhs.abs_diff(rhs)))
        .sum()
}

fn extract_rgb_subrect(pixels: &[u8], full_w: u32, rect: PixelRect) -> Vec<u8> {
    let row_bytes = (full_w as usize) * RGB_CHANNELS;
    let crop_bytes = (rect.width as usize) * RGB_CHANNELS;
    let x_byte = (rect.x as usize) * RGB_CHANNELS;
    let mut out = Vec::with_capacity(crop_bytes * (rect.height as usize));
    for r in 0..(rect.height as usize) {
        let start = ((rect.y as usize) + r) * row_bytes + x_byte;
        out.extend_from_slice(&pixels[start..start + crop_bytes]);
    }
    out
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test dimensions fit losslessly in f32"
)]
fn build_radial_test_cfa(width: u32, height: u32, vig_coeff: f32) -> Vec<u16> {
    let mut samples = vec![0_u16; (width * height) as usize];
    let (cx, cy) = (0.5 * (width as f32) - 0.5, 0.5 * (height as f32) - 0.5);
    let r_max2 = (cx * cx + cy * cy).max(1.0);
    for y in 0..height {
        for x in 0..width {
            let dx = (x as f32) - cx;
            let dy = (y as f32) - cy;
            let r2 = (dx * dx + dy * dy) / r_max2;
            let falloff = 1.0 / (1.0 + vig_coeff * r2);
            let checker = if ((x / 8) + (y / 8)) % 2 == 0 {
                1.0
            } else {
                0.78
            };
            let val = BASE_SIGNAL_NORM * falloff * checker;
            samples[(y * width + x) as usize] = quantize_u16(val);
        }
    }
    samples
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test dimensions fit losslessly in f32"
)]
fn build_textured_cfa_with_highlights(width: u32, height: u32) -> Vec<u16> {
    let mut samples = vec![0_u16; (width * height) as usize];
    for y in 0..height {
        for x in 0..width {
            let u = (x as f32) / (width.max(1) as f32);
            let v = (y as f32) / (height.max(1) as f32);
            let mut val = BASE_SIGNAL_NORM * (0.65 + 0.55 * u) * (0.7 + 0.45 * (1.0 - v));
            let in_patch =
                x > width / 4 && x < (width * 3) / 4 && y > height / 4 && y < (height * 3) / 4;
            if in_patch && ((x / 6) + (y / 6)) % 2 == 0 {
                val = HIGHLIGHT_SIGNAL_NORM;
            }
            // Differentiate R/G/B Bayer sites slightly for rich chroma across the frame.
            let cfa_mod = match (y % 2, x % 2) {
                (0, 0) => 1.12,
                (1, 1) => 0.88,
                _ => 1.0,
            };
            samples[(y * width + x) as usize] = quantize_u16(val * cfa_mod);
        }
    }
    samples
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test dimensions fit losslessly in f32"
)]
fn build_linear_raw_rgb_samples(width: u32, height: u32) -> Vec<u16> {
    let mut samples = Vec::with_capacity((width * height) as usize * RGB_CHANNELS);
    for y in 0..height {
        for x in 0..width {
            let u = (x as f32) / (width.max(1) as f32);
            let v = (y as f32) / (height.max(1) as f32);
            let boost =
                if x > width / 3 && x < (width * 2) / 3 && y > height / 3 && y < (height * 2) / 3 {
                    HIGHLIGHT_SIGNAL_NORM
                } else {
                    BASE_SIGNAL_NORM
                };
            samples.push(quantize_u16(boost * (0.7 + 0.5 * u)));
            samples.push(quantize_u16(boost * (0.8 - 0.3 * v)));
            samples.push(quantize_u16(boost * (0.55 + 0.45 * (1.0 - u))));
        }
    }
    samples
}

#[test]
fn p0_1_recipe_overlay_strip_and_display_p3_export_preserve_gamut_and_grain() {
    let recipe = FilmRecipe {
        film_stock: Some(FilmStockId::Golden200),
        color_space: OutputColorSpace::DisplayP3,
        grain_amount: TEST_GRAIN_STRONG,
        log_mode: SensorLogMode::FilmicLog2,
        overlays: MonitoringOverlays {
            false_color_enabled: true,
            ..MonitoringOverlays::NONE
        },
        ..FilmRecipe::default()
    };
    let export_grade = recipe.without_preview_overlays().without_framing_matte();
    assert_eq!(export_grade.color_space, OutputColorSpace::DisplayP3);
    assert_eq!(
        export_grade.grain_amount.to_bits(),
        TEST_GRAIN_STRONG.to_bits()
    );
    assert_eq!(export_grade.log_mode, SensorLogMode::FilmicLog2);
    assert!(!export_grade.overlays.false_color_enabled);

    let dng = export_synthetic_raw_dng(
        SyntheticScenePreset::ColorCheckerStudio,
        TEST_DNG_W,
        TEST_DNG_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("synthetic DNG");
    let p3_fc = FilmRecipe {
        film_stock: Some(FilmStockId::Golden200),
        color_space: OutputColorSpace::DisplayP3,
        grain_amount: TEST_GRAIN_STRONG,
        overlays: MonitoringOverlays {
            false_color_enabled: true,
            ..MonitoringOverlays::NONE
        },
        ..FilmRecipe::default()
    };
    let p3_clean = p3_fc.without_preview_overlays();
    let res_fc = develop_dng_bytes(
        dng.clone(),
        p3_fc,
        Some(FilmStockId::Golden200),
        TEST_JPEG_QUALITY_HIGH,
    )
    .expect("DisplayP3 export with false_color");
    let res_clean = develop_dng_bytes(
        dng,
        p3_clean,
        Some(FilmStockId::Golden200),
        TEST_JPEG_QUALITY_HIGH,
    )
    .expect("DisplayP3 clean export");
    assert!(
        res_fc
            .jpeg_bytes
            .windows(DISPLAY_P3_ICC_PROFILE.len())
            .any(|w| w == DISPLAY_P3_ICC_PROFILE),
        "DisplayP3 export must embed DISPLAY_P3_ICC_PROFILE"
    );
    assert_eq!(res_fc.scopes, res_clean.scopes);
}

fn stage3_lens_opcode_blob() -> Vec<u8> {
    let vig = DngFixVignetteRadialOpcode {
        coeffs: [TEST_VIG_COEFF_STAGE3, 0.0, 0.0, 0.0, 0.0],
        optical_center: (0.5, 0.5),
    };
    let warp = DngWarpRectilinearOpcode::single_plane(
        [TEST_WARP_K1, TEST_WARP_K2, 0.0, 0.0, 0.0, 0.0],
        (0.5, 0.5),
    );
    encode_dng_opcode_list_stream(&[vig.encode_opcode_bytes(0), warp.encode_opcode_bytes(0)])
}

fn clean_lens_test_recipe(mode: LensCorrectionMode) -> FilmRecipe {
    FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        chromatic_aberration_amount: 0.0,
        lens_correction: mode,
        ..FilmRecipe::default()
    }
}

#[test]
fn p0_2a_zoomed_dng_applies_full_frame_stage3_lens_before_crop() {
    let op3_blob = stage3_lens_opcode_blob();
    let cfa_u16 = build_radial_test_cfa(TEST_DNG_W, TEST_DNG_H, TEST_VIG_COEFF_STAGE3_F32);
    let dng = build_synthetic_dng(&SyntheticDngSpec {
        opcode_3: Some(&op3_blob),
        ..SyntheticDngSpec::cfa(TEST_DNG_W, TEST_DNG_H, &cfa_u16)
    });

    let auto_recipe = clean_lens_test_recipe(LensCorrectionMode::Auto);
    let off_recipe = clean_lens_test_recipe(LensCorrectionMode::Off);
    let zoom_framing = FramingSpec {
        crop_factor: TEST_ZOOM_CROP_FACTOR,
        aspect: AspectFrame::Native,
    };

    let full_auto =
        develop_raw_or_fallback(&dng, &auto_recipe, None, OutputGeometry::Stored).expect("full");
    let zoomed_auto =
        develop_raw_with_framing(&dng, &auto_recipe, None, zoom_framing).expect("zoomed auto");
    let zoomed_off =
        develop_raw_with_framing(&dng, &off_recipe, None, zoom_framing).expect("zoomed off");

    assert_eq!(
        (zoomed_auto.graded.width, zoomed_auto.graded.height),
        (zoomed_off.graded.width, zoomed_off.graded.height)
    );
    assert!(
        sum_u8_diff(&zoomed_auto.graded.pixels, &zoomed_off.graded.pixels) >= MIN_STAGE3_DIFF_SUM,
        "zoomed/cropped DNG with LensCorrectionMode::Auto must apply full-frame Stage-3 lens opcodes"
    );

    let crop_rect = PixelRect {
        x: (full_auto.graded.width - zoomed_auto.graded.width) / 2,
        y: (full_auto.graded.height - zoomed_auto.graded.height) / 2,
        width: zoomed_auto.graded.width,
        height: zoomed_auto.graded.height,
    };
    let full_center_slice =
        extract_rgb_subrect(&full_auto.graded.pixels, full_auto.graded.width, crop_rect);
    assert!(
        max_u8_diff(&zoomed_auto.graded.pixels, &full_center_slice) <= MAX_PARITY_U8_DIFF,
        "zoomed Auto must match full-frame Stage-3 corrected center crop"
    );
}

#[test]
fn p0_2b_fallback_mosaic_and_exposure_match_honor_lens_correction_off() {
    let op3_blob = stage3_lens_opcode_blob();
    let auto_recipe = clean_lens_test_recipe(LensCorrectionMode::Auto);
    let off_recipe = clean_lens_test_recipe(LensCorrectionMode::Off);

    // Fallback non-alignable odd-dimension scene-linear mosaic must honor LensCorrectionMode::Off.
    let odd_cfa = build_radial_test_cfa(TEST_ODD_W, TEST_ODD_H, TEST_VIG_COEFF_STAGE3_F32);
    let odd_dng = build_synthetic_dng(&SyntheticDngSpec {
        opcode_3: Some(&op3_blob),
        ..SyntheticDngSpec::cfa(TEST_ODD_W, TEST_ODD_H, &odd_cfa)
    });
    let mut odd_mosaic = decode_and_normalize_mosaic(&odd_dng).expect("decode odd DNG");
    odd_mosaic.cfa = BayerCfa::Bggr;
    assert!(
        odd_mosaic.align_to_rggb().is_err(),
        "odd-dimension BGGR mosaic must exercise develop_fallback_scene_linear_mosaic"
    );
    let fb_auto = develop_mosaic(&odd_mosaic, &auto_recipe, None, OutputGeometry::Stored)
        .expect("fallback auto");
    let fb_off = develop_mosaic(&odd_mosaic, &off_recipe, None, OutputGeometry::Stored)
        .expect("fallback off");
    let corner_luma = |rgb: &[u8]| f32::from(rgb[0]) + f32::from(rgb[1]) + f32::from(rgb[2]);
    assert!(
        corner_luma(&fb_auto.graded.pixels)
            > corner_luma(&fb_off.graded.pixels) + MIN_CORNER_BRIGHTEN_DELTA,
        "fallback mosaic with LensCorrectionMode::Auto must brighten corners vs Off"
    );

    // Exposure-match proxy precomputation must honor LensCorrectionMode::Off.
    let cfa_u16 = build_radial_test_cfa(TEST_DNG_W, TEST_DNG_H, TEST_VIG_COEFF_STAGE3_F32);
    let strong_vig = DngFixVignetteRadialOpcode {
        coeffs: [TEST_VIG_COEFF_EXPOSURE, 0.0, 0.0, 0.0, 0.0],
        optical_center: (0.5, 0.5),
    };
    let vig_blob = encode_dng_opcode_list_stream(&[strong_vig.encode_opcode_bytes(0)]);
    let em_dng = build_synthetic_dng(&SyntheticDngSpec {
        opcode_3: Some(&vig_blob),
        ..SyntheticDngSpec::cfa(TEST_DNG_W, TEST_DNG_H, &cfa_u16)
    });
    let em_mosaic = decode_and_normalize_mosaic(&em_dng).expect("decode exposure-match DNG");
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let target = PreviewExposureMatch {
        target_mean_luma_ire: TEST_EXPOSURE_MATCH_TARGET_IRE,
        preview_recipe_offset_ev: 0.0,
        target_luma_std_ire: None,
    };
    let ev_auto = solve_preview_exposure_match(&em_mosaic, &auto_recipe, None, finishing, target)
        .expect("solve exposure match auto");
    let ev_off = solve_preview_exposure_match(&em_mosaic, &off_recipe, None, finishing, target)
        .expect("solve exposure match off");
    assert!(
        (ev_off - ev_auto).abs() >= MIN_EXPOSURE_MATCH_EV_DELTA && ev_off > ev_auto,
        "exposure-match proxy must honor LensCorrectionMode::Off (ev_auto={ev_auto}, ev_off={ev_off})"
    );
}

#[test]
fn p0_3_portrait_raw_applies_horizon_roll_and_keystone_after_upright_rotation() {
    let stored_size = PixelSize {
        width: TEST_PORTRAIT_W,
        height: TEST_PORTRAIT_H,
    };
    // Build a sensor-space RGGB pattern with a bright stripe along the top edge (y < 10)
    // and left edge (x < 10); after RightTop (90° CW), top edge becomes right edge.
    let mut stored_samples = vec![STRIPE_BG_U16; (TEST_PORTRAIT_W * TEST_PORTRAIT_H) as usize];
    for y in 0..TEST_PORTRAIT_H {
        for x in 0..TEST_PORTRAIT_W {
            if y < STRIPE_THICKNESS_PX || x < STRIPE_THICKNESS_PX {
                stored_samples[(y * TEST_PORTRAIT_W + x) as usize] = STRIPE_BRIGHT_U16;
            }
        }
    }
    let portrait_mosaic = RawMosaic {
        size: stored_size,
        cfa: BayerCfa::Rggb,
        samples: stored_samples,
        dng_noise: None,
        scene_linear: None,
    };
    let portrait_plan = plan_finishing(
        stored_size,
        CaptureFinishing {
            framing: FramingSpec {
                crop_factor: 1.0,
                aspect: AspectFrame::Native,
            },
            orientation: TiffOrientation::RightTop,
            output: OutputResolution::Native,
            gps: None,
            preview_exposure_match: None,
        },
    )
    .expect("portrait finishing plan");
    assert_eq!(
        portrait_plan.output_size,
        PixelSize {
            width: TEST_PORTRAIT_H,
            height: TEST_PORTRAIT_W,
        }
    );

    for (label, recipe) in [
        (
            "keystone_pitch",
            FilmRecipe {
                keystone_pitch: TEST_KEYSTONE_PITCH,
                denoise_luma: 0.0,
                denoise_chroma: 0.0,
                ..FilmRecipe::default()
            },
        ),
        (
            "keystone_yaw",
            FilmRecipe {
                keystone_yaw: TEST_KEYSTONE_YAW,
                denoise_luma: 0.0,
                denoise_chroma: 0.0,
                ..FilmRecipe::default()
            },
        ),
        (
            "horizon_roll",
            FilmRecipe {
                horizon_roll_deg: TEST_HORIZON_ROLL_DEG,
                denoise_luma: 0.0,
                denoise_chroma: 0.0,
                ..FilmRecipe::default()
            },
        ),
    ] {
        let portrait_dev = develop_mosaic(
            &portrait_mosaic,
            &recipe,
            None,
            OutputGeometry::Finished(portrait_plan),
        )
        .expect("portrait develop");
        assert_eq!(
            (portrait_dev.ungraded.width, portrait_dev.ungraded.height),
            (portrait_dev.graded.width, portrait_dev.graded.height),
            "{label} upright ungraded dimensions"
        );
        let upright_dev = develop_rgb(portrait_dev.ungraded, &recipe, None, OutputGeometry::Stored)
            .expect("upright TopLeft reference develop");
        let max_err = max_u8_diff(&portrait_dev.graded.pixels, &upright_dev.graded.pixels);
        assert!(
            max_err <= MAX_PARITY_U8_DIFF,
            "{label}: portrait RightTop must rotate upright before applying keystone/roll (max_err={max_err})"
        );
    }
}

#[test]
fn p0_4a_untiled_fused_gpu_bayer_scales_noise_by_baseline_gain() {
    let Some((device, _name)) = shared_compute_device() else {
        return;
    };
    let pipeline = FilmicComputePipeline::new(device).expect("compute pipeline");
    let raw_samples = build_textured_cfa_with_highlights(TEST_GPU_BAYER_W, TEST_GPU_BAYER_H);
    let normalized_cfa: Vec<f32> = raw_samples
        .iter()
        .map(|&s| f32::from(s) / CFA_U16_MAX_F32)
        .collect();
    let dng_noise = DngNoiseModel {
        noise_a: TEST_NOISE_A,
        noise_b: TEST_NOISE_B,
        noise_a_rgb: [TEST_NOISE_A; RGB_CHANNELS],
        noise_b_rgb: [TEST_NOISE_B; RGB_CHANNELS],
        iso_norm: TEST_NOISE_ISO_NORM,
        iso: TEST_HIGH_ISO,
    };
    let recipe = FilmRecipe {
        clarity: TEST_CLARITY_STRONG,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        grain_amount: 0.0,
        lens_correction: LensCorrectionMode::Off,
        ..FilmRecipe::default()
    };
    let fused_rgb = pipeline
        .process_scene_linear_bayer_with_noise(
            &SceneLinearBayerInput {
                cfa_f32: &normalized_cfa,
                width: TEST_GPU_BAYER_W,
                height: TEST_GPU_BAYER_H,
                cfa: BayerCfa::Rggb,
                cam_to_rec2020: &IDENTITY_MAT3_F32,
                baseline_exposure_gain: TEST_BASELINE_GAIN_4X,
            },
            &recipe,
            None,
            Some(dng_noise),
        )
        .expect("fused untiled GPU Bayer");

    let mut cam_rgb = pipeline
        .demosaic_and_deconv_scene_linear_f32(
            &normalized_cfa,
            (TEST_GPU_BAYER_W, TEST_GPU_BAYER_H),
            BayerCfa::Rggb,
            &recipe,
            Some(dng_noise),
        )
        .expect("demosaic stage");
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cam_rgb,
        &IDENTITY_MAT3_F32,
        TEST_BASELINE_GAIN_4X,
    );
    let two_stage_gained = pipeline
        .process_scene_rec2020_plane_with_noise(
            &cam_rgb,
            TEST_GPU_BAYER_W,
            TEST_GPU_BAYER_H,
            &recipe,
            None,
            Some(dng_noise.with_linear_gain(TEST_BASELINE_GAIN_4X)),
        )
        .expect("two-stage gained-noise grade");
    assert!(
        max_u8_diff(&fused_rgb, &two_stage_gained) <= MAX_GPU_NOISE_U8_DIFF,
        "untiled fused GPU Bayer must match two-stage pipeline with gained DngNoiseModel"
    );
}

#[test]
fn p0_4b_upright_hdr_raw_bails_out_of_fused_gpu_for_gain_map() {
    let raw_samples = build_textured_cfa_with_highlights(TEST_DNG_W, TEST_DNG_H);
    let hdr_dng = build_synthetic_dng(&SyntheticDngSpec {
        baseline_exposure_ev_bp: Some(TEST_BASELINE_EV_2_BP),
        ..SyntheticDngSpec::cfa(TEST_DNG_W, TEST_DNG_H, &raw_samples)
    });
    let mosaic = decode_and_normalize_mosaic(&hdr_dng).expect("decode HDR Bayer DNG");
    let hdr_recipe = FilmRecipe {
        hdr_headroom: TEST_HDR_HEADROOM_STOPS,
        ..FilmRecipe::default()
    };
    let sdr_recipe = FilmRecipe {
        hdr_headroom: 0.0,
        ..FilmRecipe::default()
    };
    let hdr_dev = develop_mosaic_with_ungraded_policy(
        &mosaic,
        &hdr_recipe,
        None,
        OutputGeometry::Stored,
        UngradedPreviewPolicy::Omit,
    )
    .expect("HDR Bayer develop");
    let sdr_dev = develop_mosaic_with_ungraded_policy(
        &mosaic,
        &sdr_recipe,
        None,
        OutputGeometry::Stored,
        UngradedPreviewPolicy::Omit,
    )
    .expect("SDR Bayer develop");
    assert!(
        hdr_dev.has_scene_gain_map(),
        "upright scene-linear RAW with hdr_headroom > 0 must emit scene-linear gain map"
    );
    assert!(!sdr_dev.has_scene_gain_map());
}

#[test]
fn p0_5_flat_log_video_clip_preserves_custom_recipe_and_matches_batch() {
    let stock = FilmStockId::Chrome64;
    let stock_default = preset_for_stock(stock).recipe;
    let custom_recipe = FilmRecipe {
        exposure_compensation: TEST_FLAT_VIDEO_EV,
        temperature: TEST_FLAT_VIDEO_TEMP_K,
        smart_awb: false,
        contrast: TEST_FLAT_VIDEO_CONTRAST,
        grain_amount: TEST_GRAIN_STRONG,
        ..stock_default.clone()
    };
    let samples_per_frame = (TEST_FLAT_VIDEO_W * TEST_FLAT_VIDEO_H) as usize * RGB_CHANNELS;
    let mut frames_vec = Vec::with_capacity(TEST_FLAT_VIDEO_FRAMES as usize);
    let mut frames_flat = Vec::with_capacity(samples_per_frame * (TEST_FLAT_VIDEO_FRAMES as usize));
    for idx in 0..TEST_FLAT_VIDEO_FRAMES {
        let frame =
            build_synthetic_10bit_log_frame_samples(TEST_FLAT_VIDEO_W, TEST_FLAT_VIDEO_H, idx);
        frames_flat.extend_from_slice(&frame);
        frames_vec.push(frame);
    }

    for source in [
        HardwareLogSource::AppleLog,
        HardwareLogSource::Hlg10,
        HardwareLogSource::FilmicLogFromRaw,
    ] {
        let flat_custom = develop_log_video_clip_frames_flat(
            frames_flat.clone(),
            TEST_FLAT_VIDEO_FRAMES,
            TEST_FLAT_VIDEO_W,
            TEST_FLAT_VIDEO_H,
            custom_recipe.clone(),
            source,
            Some(stock),
        )
        .expect("flat custom log clip");
        let batch_custom: Vec<u8> = develop_log_video_clip_frames(
            frames_vec.clone(),
            TEST_FLAT_VIDEO_W,
            TEST_FLAT_VIDEO_H,
            custom_recipe.clone(),
            source,
            Some(stock),
        )
        .expect("batch custom log clip")
        .into_iter()
        .flatten()
        .collect();
        let flat_default = develop_log_video_clip_frames_flat(
            frames_flat.clone(),
            TEST_FLAT_VIDEO_FRAMES,
            TEST_FLAT_VIDEO_W,
            TEST_FLAT_VIDEO_H,
            stock_default.clone(),
            source,
            Some(stock),
        )
        .expect("flat default log clip");

        assert_eq!(
            flat_custom, batch_custom,
            "{source:?}: flat develop must match batch develop bit-for-bit"
        );
        assert_ne!(
            flat_custom, flat_default,
            "{source:?}: flat develop must preserve custom recipe tweaks when stock_id is Some"
        );
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped normalized coordinate times u32 dimension fits cleanly in i64"
)]
fn expected_roi_rect(
    full_w: u32,
    full_h: u32,
    norm_x: f32,
    norm_y: f32,
    out_w: u32,
    out_h: u32,
) -> PixelRect {
    let crop_w = out_w.min(full_w);
    let crop_h = out_h.min(full_h);
    let cx = (f64::from(norm_x.clamp(0.0, 1.0)) * f64::from(full_w)).round() as i64;
    let cy = (f64::from(norm_y.clamp(0.0, 1.0)) * f64::from(full_h)).round() as i64;
    let max_x = i64::from(full_w.saturating_sub(crop_w));
    let max_y = i64::from(full_h.saturating_sub(crop_h));
    PixelRect {
        x: u32::try_from((cx - i64::from(crop_w) / 2).clamp(0, max_x)).unwrap_or(0),
        y: u32::try_from((cy - i64::from(crop_h) / 2).clamp(0, max_y)).unwrap_or(0),
        width: crop_w,
        height: crop_h,
    }
}

#[test]
fn p0_6_dng_loupe_roi_matches_full_frame_export_with_grain_vignette_halation_and_distortion() {
    let cfa_u16 = build_textured_cfa_with_highlights(TEST_LOUPE_W, TEST_LOUPE_H);
    let landscape_dng =
        build_synthetic_dng(&SyntheticDngSpec::cfa(TEST_LOUPE_W, TEST_LOUPE_H, &cfa_u16));
    let portrait_dng = build_synthetic_dng(&SyntheticDngSpec {
        orientation: TiffOrientation::RightTop,
        ..SyntheticDngSpec::cfa(TEST_LOUPE_W, TEST_LOUPE_H, &cfa_u16)
    });
    let lr_u16 = build_linear_raw_rgb_samples(TEST_DNG_W, TEST_DNG_H);
    let linear_raw_dng = build_synthetic_dng(&SyntheticDngSpec {
        width: TEST_DNG_W,
        height: TEST_DNG_H,
        samples_per_pixel: u16::try_from(RGB_CHANNELS).expect("rgb channels"),
        photometric: DNG_PHOTOMETRIC_LINEAR_RAW,
        orientation: TiffOrientation::TopLeft,
        baseline_exposure_ev_bp: None,
        opcode_3: None,
        samples_u16: &lr_u16,
    });

    let stock = Some(FilmStockId::Golden200);
    let recipe = FilmRecipe {
        film_stock: stock,
        color_space: OutputColorSpace::Srgb,
        grain_amount: TEST_GRAIN_STRONG,
        vignette_amount: TEST_VIGNETTE_STRONG,
        halation_amount: TEST_HALATION_STRONG,
        lens_distortion_amount: TEST_DISTORTION_BARREL,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        sharpening: 0.0,
        lens_correction: LensCorrectionMode::Off,
        ..FilmRecipe::default()
    };

    for (label, dng) in [
        ("landscape_bayer", landscape_dng),
        ("portrait_bayer", portrait_dng),
        ("linear_raw", linear_raw_dng),
    ] {
        let full = develop_raw_or_fallback(&dng, &recipe, stock, OutputGeometry::Stored)
            .expect("full-frame DNG export");
        for (norm_x, norm_y) in [(0.1_f32, 0.15_f32), (0.5_f32, 0.5_f32), (0.9_f32, 0.85_f32)] {
            let roi_res = render_dng_full_res_roi_crop_bmp(
                dng.clone(),
                recipe.clone(),
                stock,
                norm_x,
                norm_y,
                TEST_LOUPE_ROI_W,
                TEST_LOUPE_ROI_H,
            )
            .expect("loupe ROI BMP");
            assert_eq!(
                (roi_res.full_width, roi_res.full_height),
                (full.graded.width, full.graded.height),
                "{label} full dims"
            );
            let (roi_rgb, rw, rh) =
                img_codecs::decode_bmp_to_rgb8(&roi_res.bmp_bytes).expect("decode ROI BMP");
            assert_eq!((rw, rh), (roi_res.width, roi_res.height));
            let rect = expected_roi_rect(
                full.graded.width,
                full.graded.height,
                norm_x,
                norm_y,
                TEST_LOUPE_ROI_W,
                TEST_LOUPE_ROI_H,
            );
            let full_slice = extract_rgb_subrect(&full.graded.pixels, full.graded.width, rect);
            let max_err = max_u8_diff(&roi_rgb, &full_slice);
            assert!(
                max_err <= MAX_PARITY_U8_DIFF,
                "{label} ({norm_x}, {norm_y}): loupe ROI must match full-frame export 1:1 (max_err={max_err})"
            );
        }
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test pixel indices fit losslessly in f32"
)]
#[test]
fn p0_7_multiscale_pyramid_error_recovery_and_tiled_float_plane_parity() {
    if let Some((device, _name)) = shared_compute_device() {
        let pipeline = Arc::new(FilmicComputePipeline::new(device).expect("compute pipeline"));
        let pyr_recipe = FilmRecipe {
            halation_amount: TEST_HALATION_STRONG,
            clarity: TEST_CLARITY_STRONG,
            ..FilmRecipe::default()
        };
        let cfg = MultiscalePyramidConfig::from_recipe(
            &pyr_recipe,
            (TEST_PYRAMID_SIDE, TEST_PYRAMID_SIDE),
            None,
            None,
            false,
        );
        let short_plane = vec![[BASE_SIGNAL_NORM; RGB_CHANNELS]; 4];
        assert!(
            pipeline
                .apply_multiscale_pyramid_f32(
                    &short_plane,
                    TEST_PYRAMID_SIDE,
                    TEST_PYRAMID_SIDE,
                    &cfg
                )
                .is_err(),
            "undersized plane must return an error cleanly"
        );
        let full_plane = vec![
            [BASE_SIGNAL_NORM; RGB_CHANNELS];
            (TEST_PYRAMID_SIDE * TEST_PYRAMID_SIDE) as usize
        ];
        let first = pipeline
            .apply_multiscale_pyramid_f32(&full_plane, TEST_PYRAMID_SIDE, TEST_PYRAMID_SIDE, &cfg)
            .expect("first valid pyramid run");
        let second = pipeline
            .apply_multiscale_pyramid_f32(&full_plane, TEST_PYRAMID_SIDE, TEST_PYRAMID_SIDE, &cfg)
            .expect("second valid pyramid run");
        assert_eq!(first, second);
    }

    assert!(requires_tiling(
        TEST_TILED_FLOAT_W,
        TEST_TILED_FLOAT_H,
        TEST_FORCED_SMALL_BINDING_BYTES
    ));
    let px_count = (TEST_TILED_FLOAT_W * TEST_TILED_FLOAT_H) as usize;
    let mut plane = Vec::with_capacity(px_count);
    for y in 0..TEST_TILED_FLOAT_H {
        for x in 0..TEST_TILED_FLOAT_W {
            let u = (x as f32) / (TEST_TILED_FLOAT_W as f32);
            let v = (y as f32) / (TEST_TILED_FLOAT_H as f32);
            plane.push([
                (0.2 + 0.6 * u).clamp(0.0, 1.0),
                (0.25 + 0.5 * v).clamp(0.0, 1.0),
                (0.3 + 0.4 * (1.0 - u)).clamp(0.0, 1.0),
            ]);
        }
    }
    let recipe = FilmRecipe {
        grain_amount: TEST_GRAIN_STRONG,
        vignette_amount: TEST_VIGNETTE_STRONG,
        halation_amount: TEST_HALATION_STRONG,
        lens_distortion_amount: TEST_DISTORTION_BARREL,
        ..FilmRecipe::default()
    };
    let tiled = cpu_grade_float_plane_tiled_with_limit_reference(
        &plane,
        (TEST_TILED_FLOAT_W, TEST_TILED_FLOAT_H),
        &recipe,
        Some(FilmStockId::Golden200),
        None,
        TEST_FORCED_SMALL_BINDING_BYTES,
    );
    let untiled = cpu_grade_float_plane_owned_with_noise_reference(
        plane,
        TEST_TILED_FLOAT_W,
        TEST_TILED_FLOAT_H,
        &recipe,
        Some(FilmStockId::Golden200),
        None,
    );
    let max_err = max_u8_diff(&tiled, &untiled);
    assert!(
        max_err <= MAX_PARITY_U8_DIFF,
        "tiled float-plane fallback must match owned untiled float-plane reference (max_err={max_err})"
    );
}
