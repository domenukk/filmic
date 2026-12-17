//! Track S75.3 integration & parity test suite:
//! 1. Cross-platform unclipped-aware `2×2` Bayer (`ratio >= 2.5`) and `3×3` X-Trans (`ratio >= 3.5`)
//!    superpixel RAW preview fast-paths (`< 2%` highlight cast on realistic daylight WB
//!    `[2.0, 1.0, 1.6]`, ROI assertions on single-green & dual-green clipped discs, odd-short-edge
//!    `2.5×`/`3.5×` ratio boundary, `< 2.5 LSB` smooth sRGB parity, `ProfileHueSatMap`, `1:1` loupe
//!    acutance, and phase-preserving `decimate_rggb_crop_for_preview` variance reduction).
//! 2. Noise-profiled top-2 trimmed 8-neighbor order-statistic hot-pixel filter on Bayer (`RGGB`,
//!    `BGGR`), `6×6` X-Trans, and small-`max_binding_bytes` (`64 KiB`) high-ISO strip-tiled GPU
//!    dispatches (`1:1` GPU == CPU parity with `noise_ab` preserved).
//! 3. Clean-room empirical non-DNG sensor noise `(a, b)` estimation before cropping (even when
//!    EXIF ISO `0x8827` is present without `0xC761`), `.with_wb_gains` channel scaling across
//!    preview, full-res export, and `1:1` loupe ROI, `0xC761` `NoiseProfile` authority, and real
//!    `.cr2`/`.nef`/`.arw`/`.dng` corpus verification.

use std::{fs, path::PathBuf};

use dng_io::{
    BayerCfa, CaptureAcquisition, CfaColor, DNG_VERSION_TAG, DngCompressionMode, DngHueSatMap,
    DngHueSatMapDims, DngNoiseModel, DngOpcodeLists, DngProfileAndCfaSpec, DngProfileTableEncoding,
    DngProfileTables, DngSize, ILLUMINANT_D65, PostRawExposureMetadata, RawCfaLayout,
    SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration, Srational, Urational,
    XTransCfaPattern, write_float16_mosaic_dng, write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::{
    api::render_dng_full_res_roi_crop_bmp,
    capture::{
        develop::{
            OutputGeometry, RawPreviewPlaneDomain, decode_raw_preview_plane,
            develop_raw_or_fallback,
        },
        image_ops::decode_upright_rgb_from_encoded_bytes,
        transform::PixelSize,
    },
    constants::{
        BYTES_PER_U16, RGB_CHANNELS, SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA,
        SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE, U8_MAX_F32,
    },
    gpu_compute_kernels::{DownsampleCrop, DownsampleDims},
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::{
        grading::shared_compute_device,
        negative::{crop_raw_image_to_active_area, decode_and_normalize_mosaic, normalized_mosaic},
        raw::{
            BayerPrepareHlreconConfig, DemosaicXTransConfig, cpu_xtrans_demosaic_f32,
            prepare_hlrecon::{
                cpu_prepare_and_hlrecon_bayer_with_noise, gpu_prepare_and_hlrecon_bayer_with_noise,
            },
        },
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

const SUPERPIXEL_SRC_W: u32 = 2_400;
const SUPERPIXEL_SRC_H: u32 = 1_600;
const SUPERPIXEL_PREVIEW_MAX_EDGE: u32 = 600;
const SUPERPIXEL_PREVIEW_H: u32 = 400;
const BAYER_ODD_SHORT_W: u32 = 1_000;
const BAYER_ODD_SHORT_H: u32 = 672;
const BAYER_ODD_SHORT_MAX_EDGE: u32 = 400;
const BAYER_ODD_SHORT_DST_H: u32 = 268;
const XTRANS_ODD_SHORT_W: u32 = 1_050;
const XTRANS_ODD_SHORT_H: u32 = 702;
const XTRANS_ODD_SHORT_MAX_EDGE: u32 = 300;
const XTRANS_ODD_SHORT_DST_H: u32 = 200;

const LOUPE_ROI_EDGE: u32 = 128;
const LOUPE_BORDER_SKIP: usize = 4;
const LOUPE_CENTER_NORM: f32 = 0.5;
const GRATING_HALF_SPAN_PX: usize = 96;
const GRATING_BASE_LINEAR: f32 = 0.08;
const GRATING_PEAK_LINEAR: f32 = 0.52;
const MIN_LOUPE_GRATING_CONTRAST: f32 = 0.25;
const MAX_LOUPE_VS_FULL_LSB: u8 = 2;

const HIGHLIGHT_DISC_RADIUS_SQ: usize = 576;
const HIGHLIGHT_DISC_ROI_RADIUS_SQ: usize = 196;
const HIGHLIGHT_DISC_EXCLUSION_RADIUS_SQ: usize = 900;
const DISC_A_CENTER: (usize, usize) = (420, 360);
const DISC_B_CENTER: (usize, usize) = (420, 1_240);
const DISC_A_NEUTRAL: f32 = 0.72;
const DISC_B_SPECULAR_NEUTRAL: f32 = 1.40;
const SENSOR_CLIP_CEILING: f32 = 1.00;
const HEADROOM_MINUS_ONE_EV_SCALE: f32 = 0.50;
const MAX_HIGHLIGHT_MAGENTA_REL_CAST: f32 = 0.02;
const MIN_BROKEN_DUAL_CLIP_MAGENTA_CAST: f32 = 0.15;
const MIN_BROKEN_SINGLE_GREEN_LSB: u8 = 8;
const MAX_DISC_ROI_LSB: u8 = 3;
const MAX_PREVIEW_MEAN_LSB: f64 = 2.5;
const FORCE_FULL_RES_TINY_SHARP: f32 = 1.0e-5;
const PEAK_DENOM_FLOOR: f32 = 1.0e-4;
const GRAD_R_COEFFS: [f32; 3] = [0.06, 0.42, 0.10];
const GRAD_G_COEFFS: [f32; 3] = [0.07, 0.14, 0.34];
const GRAD_B_COEFFS: [f32; 3] = [0.08, 0.25, 0.12];

const RAW_BLACK_U16: u16 = 256;
const RAW_BLACK_F32: f32 = 256.0;
const RAW_WHITE_U32: u32 = 16_383;
const RAW_WHITE_U16: u16 = 16_383;
const RAW_WHITE_F32: f32 = 16_383.0;
const RAW_SPAN_F32: f32 = RAW_WHITE_F32 - RAW_BLACK_F32;
const FLOAT16_WHITE_LEVEL_U32: u32 = 1;
const U16_FULL_F32: f32 = 65_535.0;
const PHASE_SLOTS: usize = 4;

const D50_SRGB_FORWARD_MAT3: [f32; 9] = [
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
const DAYLIGHT_WB_GAINS: [f32; RGB_CHANNELS] = [2.0, 1.0, 1.6];
const DAYLIGHT_AS_SHOT_NEUTRAL: [Urational; RGB_CHANNELS] = [
    Urational(5_000, 10_000),
    Urational(10_000, 10_000),
    Urational(6_250, 10_000),
];
const HUE_DIVS_SMALL: u32 = 6;
const SAT_DIVS_SMALL: u32 = 3;
const VAL_DIVS_SMALL: u32 = 2;
const SUBTLE_SAT_BOOST: f32 = 1.08;

const DECIMATE_SRC_DIM: u32 = 512;
const DECIMATE_TARGET_EDGE: u32 = 128;
const DECIMATE_EXPECTED_PROXY_DIM: u32 = 256;
const DECIMATE_BASE_NORM: f32 = 0.25;
const DECIMATE_NOISE_STD: f32 = 0.02;
const DECIMATE_CLAMP_LO: f32 = 0.01;
const DECIMATE_CLAMP_HI: f32 = 0.95;
const VAR_DENOM_EPS: f64 = 1.0e-12;
const MIN_STRIDE2_VARIANCE_REDUCTION: f64 = 3.2;
const MAX_DECIMATE_MEAN_DRIFT: f64 = 2.0e-3;

const HOTPX_W: usize = 128;
const HOTPX_H: usize = 96;
const XTRANS_PERIOD: usize = 6;
const NOISE_FIELD_DIM: usize = 256;
const NOISE_FIELD_BG: f32 = 0.08;
const NOISE_FIELD_CLAMP_LO: f32 = 0.001;
const NOISE_FIELD_CLAMP_HI: f32 = 0.90;
const STRIP_TILED_SMALL_MAX_BINDING_BYTES: u64 = 64 * 1_024;
const STRIP_TILED_HIGH_ISO: u32 = 6_400;
const STRIP_TILED_NOISE_MULT: f32 = 4.0;
const MIN_DROPPED_NOISE_AB_FALSE_POSITIVES: usize = 12;
const DARK_BG_A: f32 = 0.000_8;
const DARK_BG_B: f32 = 0.000_5;
const SHADOW_HOT_A: f32 = 0.008;
const SHADOW_HOT_B: f32 = 0.004;
const PAIRED_HOT_SHADOW: f32 = 0.012;
const PAIRED_HOT_MID: f32 = 0.085;
const STAR_PEAK_VAL: f32 = 0.18;
const STAR_CROSS_SPILL_FRAC: f32 = 0.36;
const STAR_DIAG_SPILL_FRAC: f32 = 0.28;
const BASE_SENSOR_NOISE_A: f32 = 6.0e-5;
const BASE_SENSOR_NOISE_B: f32 = 1.6e-7;
const HOTPX_ISO_NOMINAL: u32 = 100;
const HOTPX_NOISE_FIELD_ISO: u32 = 800;
const MAX_HOT_RESIDUAL_FRAC: f32 = 0.05;
const STAR_EXACT_TOL: f32 = 1.0e-6;
const GPU_CPU_BAYER_TOL: f32 = 1.0e-5;
const GPU_CPU_XTRANS_TOL: f32 = 5.0e-4;
const MAX_GAUSSIAN_FALSE_POSITIVES: usize = 1;
const MIN_XTRANS_STAR_RETENTION: f32 = 0.95;
const ISO_HOT_POS_A: (usize, usize) = (16, 16);
const ISO_HOT_POS_B: (usize, usize) = (21, 68);
const PAIR_SHADOW_POS: (usize, usize) = (48, 20);
const PAIR_MID_POS: (usize, usize) = (52, 72);
const BAYER_STAR_POS: (usize, usize) = (92, 28);
const XTRANS_STAR_POS: (usize, usize) = (96, 48);
const XTRANS_G_SEARCH: (usize, usize) = (18, 18);
const XTRANS_R_SEARCH: (usize, usize) = (42, 18);
const XTRANS_B_SEARCH: (usize, usize) = (66, 18);
const XTRANS_PAIR_SEARCH: (usize, usize) = (30, 60);

const NPROF_ACTIVE_W: usize = 320;
const NPROF_ACTIVE_H: usize = 240;
const NPROF_XTRANS_W: u32 = 324;
const NPROF_XTRANS_H: u32 = 240;
const NPROF_OB_MARGIN: usize = 16;
const NPROF_TEST_ISO: u32 = 400;
const NPROF_EXIF_ISO_U16: u16 = 400;
const LOW_SENSOR_A_MULT: f32 = 0.40;
const LOW_SENSOR_B_MULT: f32 = 0.35;
const HIGH_SENSOR_A_MULT: f32 = 1.60;
const HIGH_SENSOR_B_MULT: f32 = 1.40;
const NON_DNG_4X_NOISE_MULT: f32 = 4.0;
const MIN_NON_DNG_EMPIRICAL_OVER_NOMINAL: f32 = 2.4;
const WB_RATIO_TOL: f32 = 0.03;
const WB_OB_READ_REL_TOL: f32 = 0.10;
const MAX_EMPIRICAL_REL_ERR: f32 = 0.35;
const MIN_HIGH_OVER_LOW_RATIO: f32 = 2.7;
const MAX_HIGH_OVER_LOW_RATIO: f32 = 5.5;
const MIN_CORPUS_EMPIRICAL_VS_NOMINAL_REL_DIFF: f32 = 0.04;
const DENOISE_STRENGTH_STRONG: f32 = 0.85;
const RAMP_MIN_NORM: f32 = 0.006;
const RAMP_MAX_NORM: f32 = 0.65;
const RAMP_WEIGHT_X: f32 = 0.75;
const RAMP_WEIGHT_Y: f32 = 0.25;
const CHECKER_PATCH_DIM: usize = 48;
const CHECKER_LO: f32 = 0.12;
const CHECKER_HI: f32 = 0.58;
const EXPLICIT_TAG_A: f64 = 2.5e-4;
const EXPLICIT_TAG_B: f64 = 9.0e-6;
const EXPLICIT_TAG_TOL: f32 = 2.0e-6;
const CORPUS_PREVIEW_EDGE: u32 = 640;
const TIFF_IFD0_OFFSET_POS: usize = 4;
const TIFF_IFD_COUNT_BYTES: usize = 2;
const TIFF_IFD_ENTRY_BYTES: usize = 12;
const SCRUBBED_NON_DNG_TAG: u16 = 0xC611;
const SYNTH_WB_COEFFS: [f32; PHASE_SLOTS] = [2.0, 1.0, 1.6, f32::NAN];
const SYNTH_XYZ_TO_CAM: [[f32; RGB_CHANNELS]; PHASE_SLOTS] = [
    [0.65, 0.20, 0.15],
    [0.18, 0.72, 0.10],
    [0.08, 0.17, 0.75],
    [0.0, 0.0, 0.0],
];

const SEED_DECIMATE: u64 = 0x5753_0001;
const SEED_NOISE_FIELD: u64 = 0x5753_0002;
const SEED_STRIP_TILED_NOISE: u64 = 0x5753_0003;
const SEED_LOW_OB: u64 = 0x5753_0101;
const SEED_HIGH_OB: u64 = 0x5753_0102;
const SEED_HIGH_NO_OB: u64 = 0x5753_0103;
const SEED_NON_DNG_TIFF: u64 = 0x5753_0104;
const PRNG_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
const PRNG_MIX_A: u64 = 0xBF58_476D_1CE4_E5B9;
const PRNG_MIX_B: u64 = 0x94D0_49BB_1331_11EB;
const PRNG_SHIFT_A: u32 = 30;
const PRNG_SHIFT_B: u32 = 27;
const PRNG_SHIFT_C: u32 = 31;
const PRNG_U32_SHIFT: u32 = 32;
const PRNG_INV_U32: f64 = 1.0 / 4_294_967_296.0;
const GAUSS_EPS: f64 = 1.0e-12;
const SMOOTH_ZONE_MARGIN_DIV: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SceneRegion {
    Grating,
    DiscASingleGreenClip,
    DiscBDualGreenClip,
    SmoothGradient,
}

struct SplitMix64(u64);

impl SplitMix64 {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(PRNG_GAMMA);
        let mut z = self.0;
        z = (z ^ (z >> PRNG_SHIFT_A)).wrapping_mul(PRNG_MIX_A);
        z = (z ^ (z >> PRNG_SHIFT_B)).wrapping_mul(PRNG_MIX_B);
        z ^= z >> PRNG_SHIFT_C;
        f64::from((z >> PRNG_U32_SHIFT) as u32) * PRNG_INV_U32
    }

    fn next_gaussian(&mut self) -> f32 {
        let u1 = self.next_f64().max(GAUSS_EPS);
        let u2 = self.next_f64();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Box-Muller draw fits in f32"
        )]
        {
            ((-2.0 * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()) as f32
        }
    }
}

fn linear_to_srgb_u8(val: f32) -> u8 {
    let clamped = val.clamp(0.0, 1.0);
    let enc = if clamped <= SRGB_LINEAR_CUT {
        clamped * SRGB_LINEAR_SLOPE
    } else {
        SRGB_GAMMA_SCALE * clamped.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
    };
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped u8"
    )]
    {
        (enc * U8_MAX_F32).round().clamp(0.0, U8_MAX_F32) as u8
    }
}

fn linear_to_raw_u16(norm: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped u16"
    )]
    {
        (RAW_BLACK_F32 + norm * RAW_SPAN_F32)
            .round()
            .clamp(0.0, U16_FULL_F32) as u16
    }
}

fn mat3_mul_rgb(
    m: &[[f32; RGB_CHANNELS]; RGB_CHANNELS],
    v: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    std::array::from_fn(|r| m[r][0] * v[0] + m[r][1] * v[1] + m[r][2] * v[2])
}

fn magenta_cast_ratio(px: [f32; RGB_CHANNELS]) -> f32 {
    let min_rb = px[0].min(px[2]);
    ((min_rb - px[1]).max(0.0)) / min_rb.max(PEAK_DENOM_FLOOR)
}

fn build_subtle_hue_sat_tables() -> DngProfileTables {
    let dims = DngHueSatMapDims {
        hue_divisions: HUE_DIVS_SMALL,
        sat_divisions: SAT_DIVS_SMALL,
        val_divisions: VAL_DIVS_SMALL,
    };
    let total = (HUE_DIVS_SMALL * SAT_DIVS_SMALL * VAL_DIVS_SMALL) as usize;
    let mut floats = Vec::with_capacity(total * RGB_CHANNELS);
    for _ in 0..VAL_DIVS_SMALL {
        for _ in 0..HUE_DIVS_SMALL {
            for sat_idx in 0..SAT_DIVS_SMALL {
                let scale = if sat_idx == 0 { 1.0 } else { SUBTLE_SAT_BOOST };
                floats.extend_from_slice(&[0.0, scale, 1.0]);
            }
        }
    }
    let map = DngHueSatMap::from_flat_floats(dims, DngProfileTableEncoding::Linear, &floats)
        .expect("valid subtle HSV map");
    DngProfileTables {
        hue_sat_map_1: Some(map),
        ..DngProfileTables::default()
    }
}

fn synthesize_superpixel_post_wb_scene(
    (col, row): (usize, usize),
    (width, height): (usize, usize),
) -> ([f32; RGB_CHANNELS], SceneRegion) {
    if col.abs_diff(width / 2) < GRATING_HALF_SPAN_PX
        && row.abs_diff(height / 2) < GRATING_HALF_SPAN_PX
    {
        let stripe = if ((col / 2) & 1) == 0 {
            GRATING_PEAK_LINEAR
        } else {
            GRATING_BASE_LINEAR
        };
        return ([stripe; RGB_CHANNELS], SceneRegion::Grating);
    }
    let (dax, day) = (col.abs_diff(DISC_A_CENTER.0), row.abs_diff(DISC_A_CENTER.1));
    if dax * dax + day * day <= HIGHLIGHT_DISC_RADIUS_SQ {
        return (
            [DISC_A_NEUTRAL; RGB_CHANNELS],
            SceneRegion::DiscASingleGreenClip,
        );
    }
    let (dbx, dby) = (col.abs_diff(DISC_B_CENTER.0), row.abs_diff(DISC_B_CENTER.1));
    if dbx * dbx + dby * dby <= HIGHLIGHT_DISC_RADIUS_SQ {
        return (
            [DISC_B_SPECULAR_NEUTRAL; RGB_CHANNELS],
            SceneRegion::DiscBDualGreenClip,
        );
    }
    #[expect(clippy::cast_precision_loss, reason = "test dims <= 2400 fit in f32")]
    let (fx, fy) = (col as f32 / width as f32, row as f32 / height as f32);
    let red = GRAD_R_COEFFS[0] + GRAD_R_COEFFS[1] * fx + GRAD_R_COEFFS[2] * fy;
    let green = GRAD_G_COEFFS[0] + GRAD_G_COEFFS[1] * fx + GRAD_G_COEFFS[2] * fy;
    let blue = GRAD_B_COEFFS[0] + GRAD_B_COEFFS[1] * (1.0 - fx) + GRAD_B_COEFFS[2] * fy;
    ([red, green, blue], SceneRegion::SmoothGradient)
}

fn sample_raw_pre_wb_cfa_norm(
    (col, row): (usize, usize),
    (width, height): (usize, usize),
    layout: RawCfaLayout,
) -> f32 {
    let (post_wb_rgb, region) = synthesize_superpixel_post_wb_scene((col, row), (width, height));
    let (yu, xu) = (u32::try_from(row).unwrap(), u32::try_from(col).unwrap());
    match (layout.color_at(yu, xu), region) {
        (CfaColor::Red, _) => (post_wb_rgb[0] / DAYLIGHT_WB_GAINS[0]).min(SENSOR_CLIP_CEILING),
        (CfaColor::Blue, _) => (post_wb_rgb[2] / DAYLIGHT_WB_GAINS[2]).min(SENSOR_CLIP_CEILING),
        (CfaColor::Green, SceneRegion::DiscASingleGreenClip) if (row & 1) == 0 => {
            SENSOR_CLIP_CEILING
        }
        (CfaColor::Green, SceneRegion::DiscBDualGreenClip) => SENSOR_CLIP_CEILING,
        (CfaColor::Green, _) => (post_wb_rgb[1] / DAYLIGHT_WB_GAINS[1]).min(SENSOR_CLIP_CEILING),
    }
}

fn daylight_dng_metadata(cfa: BayerCfa, iso: Option<u16>) -> SensorDngMetadata<'static> {
    SensorDngMetadata {
        cfa,
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_U16),
        camera_white_level: Some(RAW_WHITE_U32),
        color_matrix_1: None,
        forward_matrix_1: Some(D50_SRGB_FORWARD_MAT3.map(Srational::from_f32)),
        calibration_illuminant_1: Some(u16::try_from(ILLUMINANT_D65).unwrap()),
        as_shot_neutral: Some(DAYLIGHT_AS_SHOT_NEUTRAL),
        acquisition: CaptureAcquisition {
            iso,
            ..CaptureAcquisition::default()
        },
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    }
}

fn write_test_cfa_dng(
    (width, height): (u32, u32),
    layout: RawCfaLayout,
    tables: Option<&DngProfileTables>,
    noise_profile: Option<&[f64]>,
) -> Vec<u8> {
    let (wu, hu) = (width as usize, height as usize);
    let mut raw_le = Vec::with_capacity(wu * hu * BYTES_PER_U16);
    for row in 0..hu {
        for col in 0..wu {
            let norm = sample_raw_pre_wb_cfa_norm((col, row), (wu, hu), layout);
            raw_le.extend_from_slice(&linear_to_raw_u16(norm).to_le_bytes());
        }
    }
    let meta = daylight_dng_metadata(layout.as_bayer().unwrap_or(BayerCfa::Rggb), None);
    let optical = SensorDngOpticalCalibration {
        noise_profile,
        ..SensorDngOpticalCalibration::default()
    };
    let spec = DngProfileAndCfaSpec {
        cfa_layout: Some(layout),
        profile_tables: tables,
    };
    let mut dng = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng,
        &raw_le,
        DngSize { width, height },
        &meta,
        PostRawExposureMetadata::default(),
        optical,
        spec,
    )
    .expect("write test CFA DNG");
    dng
}

fn write_test_float16_bayer_dng((width, height): (u32, u32), cfa: BayerCfa) -> Vec<u8> {
    let (wu, hu) = (width as usize, height as usize);
    let layout = RawCfaLayout::Bayer(cfa);
    let mut cfa_f32 = Vec::with_capacity(wu * hu);
    for row in 0..hu {
        for col in 0..wu {
            cfa_f32.push(sample_raw_pre_wb_cfa_norm((col, row), (wu, hu), layout));
        }
    }
    let meta = SensorDngMetadata {
        black_levels: SensorBlackLevels::Scalar(0),
        camera_white_level: Some(FLOAT16_WHITE_LEVEL_U32),
        ..daylight_dng_metadata(cfa, None)
    };
    let mut dng = Vec::new();
    write_float16_mosaic_dng(
        &mut dng,
        &cfa_f32,
        DngSize { width, height },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
    .expect("write float16 Bayer DNG");
    dng
}

fn assert_highlight_disc_rois(
    fast_plane: &[[f32; RGB_CHANNELS]],
    ref_plane: Option<&[[f32; RGB_CHANNELS]]>,
    size: PixelSize,
    check_single_green_disc_a: bool,
) {
    let (pw, ph) = (size.width as usize, size.height as usize);
    let (scale_x, scale_y) = (
        SUPERPIXEL_SRC_W as usize / pw,
        SUPERPIXEL_SRC_H as usize / ph,
    );
    let target_a_u8 = linear_to_srgb_u8(DISC_A_NEUTRAL);
    let target_b_headroom_u8 =
        linear_to_srgb_u8(DISC_B_SPECULAR_NEUTRAL * HEADROOM_MINUS_ONE_EV_SCALE);
    let (mut single_green_count, mut single_green_max_lsb) = (0_usize, 0_u8);
    let (mut specular_count, mut specular_max_cast, mut specular_max_lsb) =
        (0_usize, 0.0_f32, 0_u8);

    for py in 0..ph {
        for px in 0..pw {
            let (sx, sy) = (px * scale_x + scale_x / 2, py * scale_y + scale_y / 2);
            let fast_px = fast_plane[py * pw + px];
            let (dax, day) = (sx.abs_diff(DISC_A_CENTER.0), sy.abs_diff(DISC_A_CENTER.1));
            if check_single_green_disc_a && dax * dax + day * day <= HIGHLIGHT_DISC_ROI_RADIUS_SQ {
                single_green_count += 1;
                for channel_val in fast_px {
                    single_green_max_lsb = single_green_max_lsb
                        .max(linear_to_srgb_u8(channel_val).abs_diff(target_a_u8));
                }
            }
            let (dbx, dby) = (sx.abs_diff(DISC_B_CENTER.0), sy.abs_diff(DISC_B_CENTER.1));
            if dbx * dbx + dby * dby <= HIGHLIGHT_DISC_ROI_RADIUS_SQ {
                specular_count += 1;
                specular_max_cast = specular_max_cast.max(magenta_cast_ratio(fast_px));
                for (ch, channel_val) in fast_px.into_iter().enumerate() {
                    let fast_u8 = linear_to_srgb_u8(channel_val * HEADROOM_MINUS_ONE_EV_SCALE);
                    let ref_u8 = ref_plane.map_or(target_b_headroom_u8, |rp| {
                        linear_to_srgb_u8(rp[py * pw + px][ch] * HEADROOM_MINUS_ONE_EV_SCALE)
                    });
                    specular_max_lsb = specular_max_lsb.max(fast_u8.abs_diff(ref_u8));
                }
            }
        }
    }
    if check_single_green_disc_a {
        assert!(
            single_green_count > 0,
            "Disc A ROI must contain preview pixels"
        );
        assert!(
            single_green_max_lsb <= MAX_DISC_ROI_LSB,
            "Disc A single-green clip ROI max_lsb={single_green_max_lsb} > {MAX_DISC_ROI_LSB}"
        );
    }
    assert!(specular_count > 0, "Disc B ROI must contain preview pixels");
    assert!(
        specular_max_cast < MAX_HIGHLIGHT_MAGENTA_REL_CAST,
        "Disc B specular ROI magenta cast={specular_max_cast:.4} >= {MAX_HIGHLIGHT_MAGENTA_REL_CAST}"
    );
    assert!(
        specular_max_lsb <= MAX_DISC_ROI_LSB,
        "Disc B specular ROI -1EV max_lsb={specular_max_lsb} > {MAX_DISC_ROI_LSB}"
    );
}

fn measure_smooth_preview_mean_lsb(
    fast_plane: &[[f32; RGB_CHANNELS]],
    ref_plane: &[[f32; RGB_CHANNELS]],
    size: PixelSize,
) -> f64 {
    let (pw, ph) = (size.width as usize, size.height as usize);
    let (scale_x, scale_y) = (
        SUPERPIXEL_SRC_W as usize / pw,
        SUPERPIXEL_SRC_H as usize / ph,
    );
    let (margin_x, margin_y) = (pw / SMOOTH_ZONE_MARGIN_DIV, ph / SMOOTH_ZONE_MARGIN_DIV);
    let (mut sum_lsb, mut count) = (0.0_f64, 0_u64);
    for py in margin_y..(ph - margin_y) {
        for px in margin_x..(pw - margin_x) {
            let (sx, sy) = (px * scale_x + scale_x / 2, py * scale_y + scale_y / 2);
            let in_grating = sx.abs_diff(SUPERPIXEL_SRC_W as usize / 2)
                <= GRATING_HALF_SPAN_PX + scale_x
                && sy.abs_diff(SUPERPIXEL_SRC_H as usize / 2) <= GRATING_HALF_SPAN_PX + scale_y;
            let (dax, day) = (sx.abs_diff(DISC_A_CENTER.0), sy.abs_diff(DISC_A_CENTER.1));
            let (dbx, dby) = (sx.abs_diff(DISC_B_CENTER.0), sy.abs_diff(DISC_B_CENTER.1));
            if in_grating
                || dax * dax + day * day <= HIGHLIGHT_DISC_EXCLUSION_RADIUS_SQ
                || dbx * dbx + dby * dby <= HIGHLIGHT_DISC_EXCLUSION_RADIUS_SQ
            {
                continue;
            }
            let (fast_px, ref_px) = (fast_plane[py * pw + px], ref_plane[py * pw + px]);
            for ch in 0..RGB_CHANNELS {
                sum_lsb += f64::from(
                    linear_to_srgb_u8(fast_px[ch]).abs_diff(linear_to_srgb_u8(ref_px[ch])),
                );
                count += 1;
            }
        }
    }
    #[expect(clippy::cast_precision_loss, reason = "preview pixel count << 2^52")]
    {
        sum_lsb / (count.max(1) as f64)
    }
}

fn assert_counterfactual_unrecovered_highlights_exceed_thresholds(dng_bytes: &[u8]) {
    let mosaic = decode_and_normalize_mosaic(dng_bytes).expect("decode mosaic calibration");
    let cam_to_2020 = mosaic
        .scene_linear
        .as_ref()
        .expect("scene_linear")
        .calibration
        .cam_to_rec2020_d65;
    let broken_single_green_cam = [
        DISC_A_NEUTRAL,
        f32::midpoint(SENSOR_CLIP_CEILING, DISC_A_NEUTRAL),
        DISC_A_NEUTRAL,
    ];
    let broken_single_2020 = mat3_mul_rgb(&cam_to_2020, broken_single_green_cam);
    let broken_single_lsb =
        linear_to_srgb_u8(broken_single_2020[1]).abs_diff(linear_to_srgb_u8(DISC_A_NEUTRAL));
    assert!(
        broken_single_lsb > MIN_BROKEN_SINGLE_GREEN_LSB,
        "broken midpoint single-green LSB={broken_single_lsb}"
    );

    let broken_dual_cam = [
        DISC_B_SPECULAR_NEUTRAL,
        SENSOR_CLIP_CEILING,
        DISC_B_SPECULAR_NEUTRAL,
    ];
    let broken_dual_2020 = mat3_mul_rgb(&cam_to_2020, broken_dual_cam);
    let broken_cast = magenta_cast_ratio(broken_dual_2020);
    assert!(
        broken_cast > MIN_BROKEN_DUAL_CLIP_MAGENTA_CAST,
        "broken dual-clip cast={broken_cast:.4}"
    );
}

fn verify_odd_short_edge_ratio_boundaries(recipe: &FilmRecipe) {
    let bayer_odd = write_test_cfa_dng(
        (BAYER_ODD_SHORT_W, BAYER_ODD_SHORT_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        None,
        None,
    );
    let bayer_prev = decode_raw_preview_plane(&bayer_odd, recipe, BAYER_ODD_SHORT_MAX_EDGE)
        .expect("2.5x Bayer preview with odd-ratio short edge");
    let full_res_edge_recipe = FilmRecipe {
        capture_sharpening: FORCE_FULL_RES_TINY_SHARP,
        ..recipe.clone()
    };
    let bayer_full_at_25 =
        decode_raw_preview_plane(&bayer_odd, &full_res_edge_recipe, BAYER_ODD_SHORT_MAX_EDGE)
            .expect("2.5x Bayer full-res preview");
    assert_eq!(
        bayer_prev.size,
        PixelSize {
            width: BAYER_ODD_SHORT_MAX_EDGE,
            height: BAYER_ODD_SHORT_DST_H,
        }
    );
    assert_ne!(
        bayer_prev.plane, bayer_full_at_25.plane,
        "exact 2.5x ratio must take Bayer superpixel fast path"
    );
    let xtrans_odd = write_test_cfa_dng(
        (XTRANS_ODD_SHORT_W, XTRANS_ODD_SHORT_H),
        RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT),
        None,
        None,
    );
    let xtrans_prev = decode_raw_preview_plane(&xtrans_odd, recipe, XTRANS_ODD_SHORT_MAX_EDGE)
        .expect("3.5x X-Trans preview with odd-ratio short edge");
    let xtrans_full_at_35 = decode_raw_preview_plane(
        &xtrans_odd,
        &full_res_edge_recipe,
        XTRANS_ODD_SHORT_MAX_EDGE,
    )
    .expect("3.5x X-Trans full-res preview");
    assert_eq!(
        xtrans_prev.size,
        PixelSize {
            width: XTRANS_ODD_SHORT_MAX_EDGE,
            height: XTRANS_ODD_SHORT_DST_H,
        }
    );
    assert_ne!(
        xtrans_prev.plane, xtrans_full_at_35.plane,
        "exact 3.5x ratio must take X-Trans superpixel fast path"
    );
}

fn assert_loupe_center_preserves_full_res_grating(dng_bytes: &[u8], recipe: &FilmRecipe) {
    let roi = render_dng_full_res_roi_crop_bmp(
        dng_bytes.to_vec(),
        recipe.clone(),
        Some(FilmStockId::Standard),
        LOUPE_CENTER_NORM,
        LOUPE_CENTER_NORM,
        LOUPE_ROI_EDGE,
        LOUPE_ROI_EDGE,
    )
    .expect("render 1:1 loupe ROI");
    let roi_rgb = decode_upright_rgb_from_encoded_bytes(&roi.bmp_bytes).expect("decode loupe BMP");
    let full = develop_raw_or_fallback(
        dng_bytes,
        recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Stored,
    )
    .expect("full-res develop");

    let (rw, rh) = (roi.width as usize, roi.height as usize);
    let (fw, fh) = (full.graded.width as usize, full.graded.height as usize);
    let (x0, y0) = ((fw - rw) / 2, (fh - rh) / 2);
    let (mut max_diff, mut min_luma, mut max_luma) = (0_u8, u8::MAX, 0_u8);
    for ry in LOUPE_BORDER_SKIP..(rh - LOUPE_BORDER_SKIP) {
        for rx in LOUPE_BORDER_SKIP..(rw - LOUPE_BORDER_SKIP) {
            let r_base = (ry * rw + rx) * RGB_CHANNELS;
            let f_base = ((y0 + ry) * fw + (x0 + rx)) * RGB_CHANNELS;
            min_luma = min_luma.min(roi_rgb.pixels[r_base + 1]);
            max_luma = max_luma.max(roi_rgb.pixels[r_base + 1]);
            for ch in 0..RGB_CHANNELS {
                max_diff = max_diff
                    .max(roi_rgb.pixels[r_base + ch].abs_diff(full.graded.pixels[f_base + ch]));
            }
        }
    }
    let contrast = f32::from(max_luma - min_luma) / U8_MAX_F32;
    assert!(
        contrast >= MIN_LOUPE_GRATING_CONTRAST,
        "loupe lost 2px acutance: {contrast}"
    );
    assert!(
        max_diff <= MAX_LOUPE_VS_FULL_LSB,
        "loupe vs full max_diff={max_diff}"
    );
}

fn verify_rggb_crop_decimation_variance_reduction() {
    let mut rng = SplitMix64(SEED_DECIMATE);
    let src_dim = DECIMATE_SRC_DIM as usize;
    let mut src_le = Vec::with_capacity(src_dim * src_dim * BYTES_PER_U16);
    let mut point_skip_vals = Vec::new();
    for row in 0..src_dim {
        for col in 0..src_dim {
            let noisy = (DECIMATE_BASE_NORM + DECIMATE_NOISE_STD * rng.next_gaussian())
                .clamp(DECIMATE_CLAMP_LO, DECIMATE_CLAMP_HI);
            let code = linear_to_raw_u16(noisy);
            src_le.extend_from_slice(&code.to_le_bytes());
            if ((row / 2) & 1) == 0 && ((col / 2) & 1) == 0 && (row & 1) == 0 && (col & 1) == 0 {
                point_skip_vals.push(f64::from(code));
            }
        }
    }
    let (dec_le, out_dims, _out_crop) = FilmicComputePipeline::decimate_rggb_crop_for_preview(
        &src_le,
        DownsampleDims {
            width: DECIMATE_SRC_DIM,
            height: DECIMATE_SRC_DIM,
        },
        DownsampleCrop {
            x: 0,
            y: 0,
            width: DECIMATE_SRC_DIM,
            height: DECIMATE_SRC_DIM,
        },
        BYTES_PER_U16,
        DECIMATE_TARGET_EDGE,
    );
    assert_eq!(
        (out_dims.width, out_dims.height),
        (DECIMATE_EXPECTED_PROXY_DIM, DECIMATE_EXPECTED_PROXY_DIM)
    );
    let (dw, dh) = (out_dims.width as usize, out_dims.height as usize);
    let mut area_vals = Vec::new();
    for row in (0..dh).step_by(2) {
        for col in (0..dw).step_by(2) {
            let idx = (row * dw + col) * BYTES_PER_U16;
            area_vals.push(f64::from(u16::from_le_bytes([
                dec_le[idx],
                dec_le[idx + 1],
            ])));
        }
    }
    let stats = |xs: &[f64]| -> (f64, f64) {
        #[expect(clippy::cast_precision_loss, reason = "sample count << 2^52")]
        let len_f = xs.len() as f64;
        let mean = xs.iter().sum::<f64>() / len_f;
        let var = xs
            .iter()
            .map(|&val| (val - mean) * (val - mean))
            .sum::<f64>()
            / len_f;
        (mean, var)
    };
    let (mean_skip, var_skip) = stats(&point_skip_vals);
    let (mean_area, var_area) = stats(&area_vals);
    let reduction = var_skip / var_area.max(VAR_DENOM_EPS);
    assert!(
        reduction >= MIN_STRIDE2_VARIANCE_REDUCTION,
        "reduction={reduction:.2}x"
    );
    assert!(((mean_area - mean_skip) / f64::from(RAW_SPAN_F32)).abs() < MAX_DECIMATE_MEAN_DRIFT);
}

#[test]
fn s75_3_superpixel_preview_fast_path_loupe_acutance_and_crop_decimation_parity() {
    let base_recipe = FilmRecipe {
        film_stock: Some(FilmStockId::Standard),
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let full_res_recipe = FilmRecipe {
        capture_sharpening: FORCE_FULL_RES_TINY_SHARP,
        ..base_recipe.clone()
    };
    let tables = build_subtle_hue_sat_tables();

    let bayer_dng = write_test_cfa_dng(
        (SUPERPIXEL_SRC_W, SUPERPIXEL_SRC_H),
        RawCfaLayout::Bayer(BayerCfa::Rggb),
        Some(&tables),
        None,
    );
    assert_counterfactual_unrecovered_highlights_exceed_thresholds(&bayer_dng);

    let bayer_fast =
        decode_raw_preview_plane(&bayer_dng, &base_recipe, SUPERPIXEL_PREVIEW_MAX_EDGE)
            .expect("Bayer 2x2 superpixel preview");
    let bayer_ref =
        decode_raw_preview_plane(&bayer_dng, &full_res_recipe, SUPERPIXEL_PREVIEW_MAX_EDGE)
            .expect("Bayer full-res RCD preview reference");
    assert_eq!(bayer_fast.domain, RawPreviewPlaneDomain::SceneLinearRec2020);
    assert_eq!(
        bayer_fast.size,
        PixelSize {
            width: SUPERPIXEL_PREVIEW_MAX_EDGE,
            height: SUPERPIXEL_PREVIEW_H,
        }
    );
    assert_highlight_disc_rois(
        &bayer_fast.plane,
        Some(&bayer_ref.plane),
        bayer_fast.size,
        true,
    );
    let bayer_mean_lsb =
        measure_smooth_preview_mean_lsb(&bayer_fast.plane, &bayer_ref.plane, bayer_fast.size);
    assert!(
        bayer_mean_lsb < MAX_PREVIEW_MEAN_LSB,
        "Bayer mean LSB={bayer_mean_lsb:.3}"
    );
    assert_loupe_center_preserves_full_res_grating(&bayer_dng, &base_recipe);

    let bayer_f16_dng =
        write_test_float16_bayer_dng((SUPERPIXEL_SRC_W, SUPERPIXEL_SRC_H), BayerCfa::Rggb);
    let bayer_f16_fast =
        decode_raw_preview_plane(&bayer_f16_dng, &base_recipe, SUPERPIXEL_PREVIEW_MAX_EDGE)
            .expect("float16 Bayer 2x2 superpixel preview");
    assert_highlight_disc_rois(&bayer_f16_fast.plane, None, bayer_f16_fast.size, true);

    let xtrans_dng = write_test_cfa_dng(
        (SUPERPIXEL_SRC_W, SUPERPIXEL_SRC_H),
        RawCfaLayout::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT),
        Some(&tables),
        None,
    );
    let xtrans_fast =
        decode_raw_preview_plane(&xtrans_dng, &base_recipe, SUPERPIXEL_PREVIEW_MAX_EDGE)
            .expect("X-Trans 3x3 superpixel preview");
    let xtrans_ref =
        decode_raw_preview_plane(&xtrans_dng, &full_res_recipe, SUPERPIXEL_PREVIEW_MAX_EDGE)
            .expect("X-Trans full-res preview reference");
    assert_highlight_disc_rois(&xtrans_fast.plane, None, xtrans_fast.size, false);
    let xtrans_mean_lsb =
        measure_smooth_preview_mean_lsb(&xtrans_fast.plane, &xtrans_ref.plane, xtrans_fast.size);
    assert!(
        xtrans_mean_lsb < MAX_PREVIEW_MEAN_LSB,
        "X-Trans mean LSB={xtrans_mean_lsb:.3}"
    );
    assert_loupe_center_preserves_full_res_grating(&xtrans_dng, &base_recipe);
    verify_odd_short_edge_ratio_boundaries(&base_recipe);
    verify_rggb_crop_decimation_variance_reduction();
}

mod s75_3_raw_test_support;
