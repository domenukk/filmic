//! Shared constants and synthetic RAW/DNG/`.RAF` builders for Track `S75.4B` integration tests.

use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

use dng_io::{
    BayerCfa, CfaColor, DngCompressionMode, DngGainMapOpcode, DngHueSatMap, DngHueSatMapDims,
    DngProfileAndCfaSpec, DngProfileTableEncoding, DngProfileTables, DngSize,
    DngWarpRectilinearOpcode, PostRawExposureMetadata, RawCfaLayout, SensorBlackLevels,
    SensorDngMetadata, SensorDngOpticalCalibration, Srational, TAG_OPCODE_LIST_2,
    TAG_OPCODE_LIST_3, Urational, XTransCfaPattern, encode_dng_opcode_list_stream,
    write_mosaic_dng_with_profile_and_cfa,
};
use filmic_engine::{
    constants::{DNG_PHOTOMETRIC_LINEAR_RAW, RGB_CHANNELS, RGBA_CHANNELS, TIFF_LE_HEADER},
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::grading::shared_compute_device,
};
use raw_develop::constants::DEFAULT_RAW_GIC_THRESHOLD;

pub const FUJI_XTRANS_CFA_STR: &str = "GBGGRGRGRBGBGBGGRGGRGGBGBGBRGRGRGGBG";
pub const INVALID_XTRANS_ALL_GREEN: &str = "GGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGGG";
pub const EXPECTED_STRIP_ROW_ALIGN: u32 = 24;
pub const EXPECTED_XTRANS_HALO_PX: u32 = 18;
pub const TILED_W: u32 = 192;
pub const TILED_H: u32 = 144;
pub const ODD_TILED_W: u32 = 150;
pub const ODD_TILED_H: u32 = 114;
pub const ODD_PHASE_SHIFT_X: usize = 2;
pub const ODD_PHASE_SHIFT_Y: usize = 4;
pub const STRIP_BUDGET_BYTES: u64 = 256 * 1_024;
pub const TINY_TILE_BUDGET_BYTES: u64 = 64 * 1_024;
pub const TILED_VS_UNTILED_TOL: f32 = 1.0e-6;
pub const GPU_VS_CPU_F32_TOL: f32 = 1.0e-4;
pub const GPU_VS_CPU_TIGHT_TOL: f32 = 1.0e-5;
pub const GPU_VS_CPU_VST_DECONV_TOL: f32 = 1.5e-3;
pub const MAX_LSB_PARITY: u8 = 1;
pub const TEST_ISO_BASE: u32 = 200;
pub const TEST_DENOISE: f32 = 0.45;
pub const TEST_CAPTURE_SHARP: f32 = 0.55;

const GRAD_R_BASE: f32 = 0.08;
const GRAD_R_SLOPE: f32 = 0.52;
const GRAD_G_BASE: f32 = 0.10;
const GRAD_G_SLOPE: f32 = 0.44;
const GRAD_B_BASE: f32 = 0.12;
const GRAD_B_SLOPE: f32 = 0.40;
const DIAG_BAR_HALF_W: i32 = 5;
const DIAG_BAR_R: f32 = 1.28;
const DIAG_BAR_G: f32 = 1.15;
const DIAG_BAR_B: f32 = 0.92;
const HOT_SPIKE_VAL: f32 = 0.95;
const HOT_SPIKE_A: (usize, usize) = (48, 24);
const HOT_SPIKE_B: (usize, usize) = (96, 72);

pub const XT5_FULL_W: u32 = 7_728;
pub const XT5_FULL_H: u32 = 5_152;
pub const XT5_ROI_ORIGIN_X: u32 = 3_125;
pub const XT5_ROI_ORIGIN_Y: u32 = 2_017;
pub const XT5_ROI_SIDE: u32 = 256;
pub const MAX_ROI_OVER_FULL_RATIO: f64 = 0.01;

pub const LOUPE_DNG_W: u32 = 240;
pub const LOUPE_DNG_H: u32 = 180;
pub const LOUPE_TILE_SIDE: u32 = 72;
pub const LOUPE_BORDER_SKIP: usize = 3;
pub const LOUPE_NORM_CENTER: f32 = 0.5;
pub const LOUPE_NORM_OFFSET_X: f32 = 0.25;
pub const LOUPE_NORM_OFFSET_Y: f32 = 0.75;
const GAIN_MAP_GRID_DIM: usize = 2;
const GAIN_MAP_CORNERS: [f32; RGBA_CHANNELS] = [1.02, 1.06, 1.04, 1.08];

pub const RAW_BLACK_U16: u16 = 256;
pub const RAW_BLACK_F32: f32 = 256.0;
pub const RAW_WHITE_U16: u16 = 16_383;
const RAW_WHITE_U32: u32 = 16_383;
const RAW_SPAN_F32: f32 = 16_383.0 - 256.0;
const U16_MAX_F32: f32 = 65_535.0;
const BYTES_PER_U16: usize = 2;
pub const PHASE_SLOTS: usize = 4;
const ILLUM_D65: u16 = 21;
const ASN_DENOM: u32 = 10_000;
const ASN_DAYLIGHT: [Urational; RGB_CHANNELS] = [
    Urational(5_000, ASN_DENOM),
    Urational(10_000, ASN_DENOM),
    Urational(6_250, ASN_DENOM),
];
pub const DAYLIGHT_WB: [f32; RGB_CHANNELS] = [2.0, 1.0, 1.6];
const SYNTH_WB_COEFFS: [f32; PHASE_SLOTS] = [2.0, 1.0, 1.6, f32::NAN];
const SYNTH_XYZ_TO_CAM: [[f32; RGB_CHANNELS]; PHASE_SLOTS] = [
    [0.64, 0.21, 0.15],
    [0.19, 0.71, 0.10],
    [0.08, 0.18, 0.74],
    [0.0, 0.0, 0.0],
];

pub const RAF_ACTIVE_W: usize = 324;
pub const RAF_ACTIVE_H: usize = 240;
pub const RAF_CROPS_MOD6: [usize; PHASE_SLOTS] = [14, 14, 14, 16];
pub const RAF_ISO: u32 = 400;
pub const RAF_NOISE_MULT_LO: f32 = 0.40;
pub const RAF_NOISE_MULT_HI: f32 = 1.60;
pub const RAF_MIN_NOISE_RATIO: f32 = 2.7;
pub const RAF_WB_REL_TOL: f32 = 0.12;
const RAF_RAMP_LO: f32 = 0.01;
const RAF_RAMP_HI: f32 = 0.55;
pub const PRNG_SEED_LO: u64 = 0x5754_B001;
pub const PRNG_SEED_HI: u64 = 0x5754_B002;
const PRNG_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
const PRNG_MIX_A: u64 = 0xBF58_476D_1CE4_E5B9;
const PRNG_MIX_B: u64 = 0x94D0_49BB_1331_11EB;
const PRNG_SHIFT_A: u32 = 30;
const PRNG_SHIFT_B: u32 = 27;
const PRNG_SHIFT_C: u32 = 31;
const PRNG_TOP_U32_SHIFT: u32 = 32;
const PRNG_INV_U32: f64 = 1.0 / 4_294_967_296.0;
const GAUSS_FLOOR: f64 = 1.0e-12;
const GAUSS_NEG_TWO: f64 = -2.0;

pub const CLI_DNG_W: u32 = 36;
pub const CLI_DNG_H: u32 = 24;
const HSV_HUE_DIVS: u32 = 6;
const HSV_SAT_DIVS: u32 = 2;
const HSV_VAL_DIVS: u32 = 2;
const PROFILE_HUE_SHIFT_DEG: f32 = 28.0;
const PROFILE_SAT_BOOST: f32 = 1.45;
pub const MIN_PROFILE_CHROMA_DIFF_U8: u8 = 8;
const PATCH_SAT_RGB: [f32; RGB_CHANNELS] = [0.62, 0.22, 0.10];
const PATCH_R_BASE_SCALE: f32 = 0.70;
const PATCH_R_SLOPE_SCALE: f32 = 0.30;
const PATCH_B_SLOPE: f32 = 0.15;

const TIFF_HEADER_BYTES: usize = 8;
const IFD_ENTRY_BYTES: usize = 12;
const TIFF_BYTE: u16 = 1;
const TIFF_SHORT: u16 = 3;
const TIFF_LONG: u16 = 4;
const TIFF_RATIONAL: u16 = 5;
const TIFF_SRATIONAL: u16 = 10;
const TIFF_FLOAT: u16 = 11;
const TAG_WIDTH: u16 = 0x0100;
const TAG_HEIGHT: u16 = 0x0101;
const TAG_BPS: u16 = 0x0102;
const TAG_COMPRESSION: u16 = 0x0103;
const TAG_PHOTOMETRIC: u16 = 0x0106;
const TAG_STRIP_OFFSETS: u16 = 0x0111;
const TAG_SPP: u16 = 0x0115;
const TAG_ROWS_PER_STRIP: u16 = 0x0116;
const TAG_STRIP_BYTES: u16 = 0x0117;
const TAG_PLANAR: u16 = 0x011C;
const TAG_DNG_VERSION: u16 = 0xC612;
const TAG_BLACK_LEVEL: u16 = 0xC61A;
const TAG_WHITE_LEVEL: u16 = 0xC61D;
const TAG_COLOR_MATRIX_1: u16 = 0xC621;
const TAG_AS_SHOT_NEUTRAL: u16 = 0xC628;
const TAG_CALIB_ILLUM_1: u16 = 0xC65A;
const TAG_HSV_DIMS: u16 = 0xC6F9;
const TAG_HSV_DATA_1: u16 = 0xC6FA;
const DNG_VERSION_BYTES: [u8; RGBA_CHANNELS] = [1, 6, 0, 0];
const BITS_16: u16 = 16;
const LINEAR_SPP_U16: u16 = 3;
const LINEAR_SPP_COUNT: u32 = 3;
const DNG_VER_COUNT: u32 = 4;
const MAT3_COUNT: u32 = 9;
const SRAT_SCALE: i32 = 10_000;

pub const CAL_W: u32 = 96;
pub const CAL_H: u32 = 72;
pub const CAL_BG_NORM: f32 = 0.24;
pub const BL_STEP_MID: f32 = 0.04;
pub const BL_STEP_HIGH: f32 = 0.10;
pub const DPC_OFF: f32 = 0.0;
pub const DPC_TIGHT: f32 = 0.03;
pub const DPC_LOOSE: f32 = 0.35;
pub const WARM_SUBTLE_VAL: f32 = 0.34;
pub const HOT_MEDIUM_VAL: f32 = 0.54;
pub const HOT_EXTREME_VAL: f32 = 0.96;
pub const WARM_SUBTLE_POS: (usize, usize) = (20, 20);
pub const HOT_MEDIUM_POS: (usize, usize) = (48, 36);
pub const HOT_EXTREME_POS: (usize, usize) = (76, 52);
pub const DPC_CLAMP_TOL: f32 = 0.02;
pub const SURVIVING_ALL_THREE: usize = 3;
pub const SURVIVING_TWO: usize = 2;
pub const GIC_GR_VAL: f32 = 0.43;
pub const GIC_GB_VAL: f32 = 0.39;
pub const GIC_RB_VAL: f32 = 0.32;
pub const GIC_STEPS: [f32; 5] = [0.0, 0.05, DEFAULT_RAW_GIC_THRESHOLD, 0.55, 1.0];
pub const GIC_FULL_EQUIL_TOL: f32 = 1.0e-5;
pub const GIC_PROBE_MARGIN: usize = 8;
pub const MIN_WARP_DELTA_U8: u8 = 12;
pub const MIN_F32_BLACK_LEVEL_DELTA: f32 = 0.03;
pub const MIN_F32_HOT_PIXEL_DELTA: f32 = 0.15;
pub const MIN_F32_WARM_PIXEL_DELTA: f32 = 0.02;
pub const MIN_U8_BLACK_LEVEL_MEAN_DELTA: f32 = 6.0;
pub const MIN_U8_CALIBRATION_DELTA: u8 = 15;
pub const MIN_U8_WARM_PIXEL_DELTA: u8 = 4;
const WARP_OP2_COEFFS: [f64; 6] = [1.14, -0.22, 0.0, 0.0, 0.0, 0.0];
const WARP_OP2_CENTER: (f64, f64) = (0.5, 0.5);
const WARP_CHECKER_PERIOD_PX: usize = 12;
const WARP_CHECKER_LO: [f32; RGB_CHANNELS] = [0.10, 0.12, 0.14];
const WARP_CHECKER_HI: [f32; RGB_CHANNELS] = [0.72, 0.68, 0.60];
const TIFF_IFD0_OFFSET_POS: usize = 4;
const TIFF_IFD0_OFFSET_END: usize = 8;

static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

pub struct ScratchDir(pub PathBuf);

impl ScratchDir {
    pub fn new(tag: &str) -> Self {
        let root = std::env::var_os("TMPDIR")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("filmic-scratch");
        let seq = SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = root.join(format!("s75_4b_{tag}_{}_{seq}", std::process::id()));
        fs::create_dir_all(&dir).expect("create scratch dir");
        Self(dir)
    }
}

impl Drop for ScratchDir {
    fn drop(&mut self) {
        if self.0.exists()
            && let Err(err) = fs::remove_dir_all(&self.0)
        {
            log::warn!("scratch cleanup warning {}: {err}", self.0.display());
        }
    }
}

struct TestRng(u64);

impl TestRng {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(PRNG_GAMMA);
        let mut z = self.0;
        z = (z ^ (z >> PRNG_SHIFT_A)).wrapping_mul(PRNG_MIX_A);
        z = (z ^ (z >> PRNG_SHIFT_B)).wrapping_mul(PRNG_MIX_B);
        z ^= z >> PRNG_SHIFT_C;
        let hi = (z >> PRNG_TOP_U32_SHIFT) as u32;
        f64::from(hi) * PRNG_INV_U32
    }

    #[expect(clippy::cast_possible_truncation, reason = "unit Gaussian fits f32")]
    fn next_gaussian(&mut self) -> f32 {
        let u1 = self.next_f64().max(GAUSS_FLOOR);
        let u2 = self.next_f64();
        ((GAUSS_NEG_TWO * u1.ln()).sqrt() * (std::f64::consts::TAU * u2).cos()) as f32
    }
}

pub fn test_gpu_pipeline() -> Option<FilmicComputePipeline> {
    let (dev, _) = shared_compute_device()?;
    Some(FilmicComputePipeline::new(dev).expect("FilmicComputePipeline"))
}

pub fn norm_to_u16(norm: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped u16 ADC"
    )]
    {
        (RAW_BLACK_F32 + norm * RAW_SPAN_F32)
            .round()
            .clamp(0.0, U16_MAX_F32) as u16
    }
}

pub fn max_rgb_f32_diff(a: &[[f32; RGB_CHANNELS]], b: &[[f32; RGB_CHANNELS]]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).fold(0.0_f32, |acc, (pa, pb)| {
        acc.max((pa[0] - pb[0]).abs())
            .max((pa[1] - pb[1]).abs())
            .max((pa[2] - pb[2]).abs())
    })
}

pub fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

pub fn build_xtrans_scene_cfa((w, h): (u32, u32), cfa: XTransCfaPattern) -> Vec<f32> {
    let (wu, hu) = (w as usize, h as usize);
    let mut out = vec![0.0_f32; wu * hu];
    for y in 0..hu {
        let ry = u32::try_from(y).expect("u32");
        let yi = i32::try_from(y).expect("i32");
        for x in 0..wu {
            #[expect(clippy::cast_precision_loss, reason = "small test dimensions")]
            let (fx, fy) = (x as f32 / w as f32, y as f32 / h as f32);
            let xi = i32::try_from(x).expect("i32");
            let rgb = if (xi - yi).abs() <= DIAG_BAR_HALF_W {
                [DIAG_BAR_R, DIAG_BAR_G, DIAG_BAR_B]
            } else {
                [
                    GRAD_R_BASE + GRAD_R_SLOPE * fx,
                    GRAD_G_BASE + GRAD_G_SLOPE * fy,
                    GRAD_B_BASE + GRAD_B_SLOPE * (1.0 - fx),
                ]
            };
            let ch = match cfa.color_at(ry, u32::try_from(x).expect("u32")) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            out[y * wu + x] = rgb[ch];
        }
    }
    if HOT_SPIKE_A.0 < wu && HOT_SPIKE_A.1 < hu {
        out[HOT_SPIKE_A.1 * wu + HOT_SPIKE_A.0] = HOT_SPIKE_VAL;
    }
    if HOT_SPIKE_B.0 < wu && HOT_SPIKE_B.1 < hu {
        out[HOT_SPIKE_B.1 * wu + HOT_SPIKE_B.0] = HOT_SPIKE_VAL;
    }
    out
}

pub fn build_strong_hue_sat_tables() -> DngProfileTables {
    let dims = DngHueSatMapDims {
        hue_divisions: HSV_HUE_DIVS,
        sat_divisions: HSV_SAT_DIVS,
        val_divisions: HSV_VAL_DIVS,
    };
    let entries = (HSV_HUE_DIVS * HSV_SAT_DIVS * HSV_VAL_DIVS) as usize;
    let floats: Vec<f32> = (0..entries)
        .flat_map(|i| {
            if i % (HSV_SAT_DIVS as usize) == 0 {
                [0.0, 1.0, 1.0]
            } else {
                [PROFILE_HUE_SHIFT_DEG, PROFILE_SAT_BOOST, 1.0]
            }
        })
        .collect();
    DngProfileTables {
        hue_sat_map_1: Some(
            DngHueSatMap::from_flat_floats(dims, DngProfileTableEncoding::Linear, &floats)
                .expect("hue_sat_map_1"),
        ),
        ..DngProfileTables::default()
    }
}

pub fn write_xtrans_dng(
    (w, h): (u32, u32),
    tables: Option<&DngProfileTables>,
    with_op3: bool,
) -> Vec<u8> {
    let cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
    let (wu, hu) = (w as usize, h as usize);
    let mut raw_le = Vec::with_capacity(wu * hu * BYTES_PER_U16);
    for y in 0..hu {
        let ry = u32::try_from(y).expect("u32");
        for x in 0..wu {
            #[expect(clippy::cast_precision_loss, reason = "small test dimensions")]
            let fx = x as f32 / w as f32;
            let rgb = [
                PATCH_SAT_RGB[0] * (PATCH_R_BASE_SCALE + PATCH_R_SLOPE_SCALE * fx),
                PATCH_SAT_RGB[1],
                PATCH_SAT_RGB[2] + PATCH_B_SLOPE * (1.0 - fx),
            ];
            let ch = match cfa.color_at(ry, u32::try_from(x).expect("u32")) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            raw_le.extend_from_slice(&norm_to_u16(rgb[ch] / DAYLIGHT_WB[ch]).to_le_bytes());
        }
    }
    let op3_bytes = with_op3.then(|| {
        let gm = DngGainMapOpcode {
            top: 0,
            left: 0,
            bottom: hu,
            right: wu,
            plane: 0,
            planes: RGB_CHANNELS,
            row_pitch: 1,
            col_pitch: 1,
            points_v: GAIN_MAP_GRID_DIM,
            points_h: GAIN_MAP_GRID_DIM,
            map_spacing_v: 1.0,
            map_spacing_h: 1.0,
            map_origin_v: 0.0,
            map_origin_h: 0.0,
            map_planes: 1,
            gains: GAIN_MAP_CORNERS.to_vec(),
        };
        encode_dng_opcode_list_stream(&[gm.encode_opcode_bytes(0)])
    });
    let id_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        make: "FUJIFILM",
        model: "X-T5",
        unique_camera_model: "Fujifilm X-T5",
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_U16),
        camera_white_level: Some(RAW_WHITE_U32),
        color_matrix_1: Some(id_cm),
        calibration_illuminant_1: Some(ILLUM_D65),
        as_shot_neutral: Some(ASN_DAYLIGHT),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let opt = SensorDngOpticalCalibration {
        opcode_list_3: op3_bytes.as_deref(),
        ..SensorDngOpticalCalibration::default()
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut out,
        &raw_le,
        DngSize {
            width: w,
            height: h,
        },
        &meta,
        PostRawExposureMetadata::default(),
        opt,
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(cfa)),
            profile_tables: tables,
        },
    )
    .expect("encode X-Trans DNG");
    out
}

pub fn build_synthetic_raf_rawimage(noise_ab: (f32, f32), seed: u64) -> dng_io::RawImage {
    let [top, right, bottom, left] = RAF_CROPS_MOD6;
    let (fw, fh) = (RAF_ACTIVE_W + left + right, RAF_ACTIVE_H + top + bottom);
    let cfa = dng_io::RawCfa::new(FUJI_XTRANS_CFA_STR);
    let mut rng = TestRng(seed);
    let mut data = vec![RAW_BLACK_U16; fw * fh];
    for y in 0..fh {
        for x in 0..fw {
            let active = y >= top && y < top + RAF_ACTIVE_H && x >= left && x < left + RAF_ACTIVE_W;
            let pre_wb = if active {
                #[expect(clippy::cast_precision_loss, reason = "small active width")]
                let t = (x - left) as f32 / (RAF_ACTIVE_W - 1) as f32;
                let post_wb = RAF_RAMP_LO * (RAF_RAMP_HI / RAF_RAMP_LO).powf(t);
                post_wb / DAYLIGHT_WB[cfa.color_at(y, x)]
            } else {
                0.0
            };
            let sigma = (noise_ab.0 * pre_wb + noise_ab.1).sqrt();
            data[y * fw + x] = norm_to_u16(pre_wb + sigma * rng.next_gaussian());
        }
    }
    dng_io::RawImage {
        make: "FUJIFILM".to_string(),
        model: "X-T5".to_string(),
        clean_make: "Fujifilm".to_string(),
        clean_model: "X-T5".to_string(),
        width: fw,
        height: fh,
        cpp: 1,
        wb_coeffs: SYNTH_WB_COEFFS,
        whitelevels: [RAW_WHITE_U16; PHASE_SLOTS],
        blacklevels: [RAW_BLACK_U16; PHASE_SLOTS],
        xyz_to_cam: SYNTH_XYZ_TO_CAM,
        cfa,
        crops: RAF_CROPS_MOD6,
        blackareas: Vec::new(),
        orientation: dng_io::RawOrientation::Normal,
        data: dng_io::RawImageData::Integer(data),
    }
}

struct TiffTagEntry {
    tag: u16,
    field_type: u16,
    count: u32,
    data: Vec<u8>,
    force_offset: bool,
}

fn tiff_entry(
    tag: u16,
    field_type: u16,
    count: u32,
    data: Vec<u8>,
    force_offset: bool,
) -> TiffTagEntry {
    TiffTagEntry {
        tag,
        field_type,
        count,
        data,
        force_offset,
    }
}

fn encode_sorted_tiff_ifd(mut entries: Vec<TiffTagEntry>) -> Vec<u8> {
    entries.sort_by_key(|e| e.tag);
    let ifd_len = BYTES_PER_U16 + entries.len() * IFD_ENTRY_BYTES + RGBA_CHANNELS;
    let mut heap = Vec::new();
    let mut out = Vec::from(TIFF_LE_HEADER);
    out.extend_from_slice(&u32::try_from(TIFF_HEADER_BYTES).expect("8").to_le_bytes());
    out.extend_from_slice(&u16::try_from(entries.len()).expect("u16").to_le_bytes());
    for entry in entries {
        out.extend_from_slice(&entry.tag.to_le_bytes());
        out.extend_from_slice(&entry.field_type.to_le_bytes());
        out.extend_from_slice(&entry.count.to_le_bytes());
        if !entry.force_offset && entry.data.len() <= RGBA_CHANNELS {
            let mut inl = [0_u8; RGBA_CHANNELS];
            inl[..entry.data.len()].copy_from_slice(&entry.data);
            out.extend_from_slice(&inl);
        } else {
            let off = u32::try_from(TIFF_HEADER_BYTES + ifd_len + heap.len()).expect("u32");
            heap.extend_from_slice(&entry.data);
            if !heap.len().is_multiple_of(BYTES_PER_U16) {
                heap.push(0);
            }
            out.extend_from_slice(&off.to_le_bytes());
        }
    }
    out.extend_from_slice(&0_u32.to_le_bytes());
    out.extend_from_slice(&heap);
    out
}

fn append_hsv_profile_tags(entries: &mut Vec<TiffTagEntry>) {
    let dims_b: Vec<u8> = [HSV_HUE_DIVS, HSV_SAT_DIVS, HSV_VAL_DIVS]
        .into_iter()
        .flat_map(u32::to_le_bytes)
        .collect();
    let map = build_strong_hue_sat_tables().hue_sat_map_1.expect("map");
    let data_b: Vec<u8> = map
        .entries
        .iter()
        .flat_map(|e| [e.hue_shift_deg, e.sat_scale, e.val_scale])
        .flat_map(f32::to_le_bytes)
        .collect();
    let cnt = u32::try_from(map.entries.len() * RGB_CHANNELS).expect("u32");
    entries.push(tiff_entry(
        TAG_HSV_DIMS,
        TIFF_LONG,
        LINEAR_SPP_COUNT,
        dims_b,
        false,
    ));
    entries.push(tiff_entry(TAG_HSV_DATA_1, TIFF_FLOAT, cnt, data_b, false));
}

pub fn build_linear_raw_dng(with_hsv_profile: bool) -> Vec<u8> {
    let count = (CLI_DNG_W as usize) * (CLI_DNG_H as usize);
    let strip: Vec<u8> = (0..count)
        .flat_map(|_| PATCH_SAT_RGB.map(|v| norm_to_u16(v / DAYLIGHT_WB[0]).to_le_bytes()))
        .flatten()
        .collect();
    let cm1: Vec<u8> = (0..RGB_CHANNELS * RGB_CHANNELS)
        .flat_map(|i| {
            [
                if i % RGBA_CHANNELS == 0 {
                    SRAT_SCALE
                } else {
                    0
                },
                SRAT_SCALE,
            ]
        })
        .flat_map(i32::to_le_bytes)
        .collect();
    let asn: Vec<u8> = ASN_DAYLIGHT
        .into_iter()
        .flat_map(|u| [u.0, u.1])
        .flat_map(u32::to_le_bytes)
        .collect();
    let pack_shorts =
        |xs: &[u16]| -> Vec<u8> { xs.iter().copied().flat_map(u16::to_le_bytes).collect() };
    let single_short = |v: u16| v.to_le_bytes().to_vec();
    let single_long = |v: u32| v.to_le_bytes().to_vec();
    let photo_lr = u16::try_from(DNG_PHOTOMETRIC_LINEAR_RAW).expect("u16");
    let strip_len = u32::try_from(strip.len()).expect("u32");
    let mut entries = vec![
        tiff_entry(TAG_WIDTH, TIFF_LONG, 1, single_long(CLI_DNG_W), false),
        tiff_entry(TAG_HEIGHT, TIFF_LONG, 1, single_long(CLI_DNG_H), false),
        tiff_entry(
            TAG_BPS,
            TIFF_SHORT,
            LINEAR_SPP_COUNT,
            pack_shorts(&[BITS_16; RGB_CHANNELS]),
            false,
        ),
        tiff_entry(TAG_COMPRESSION, TIFF_SHORT, 1, single_short(1), false),
        tiff_entry(
            TAG_PHOTOMETRIC,
            TIFF_SHORT,
            1,
            single_short(photo_lr),
            false,
        ),
        tiff_entry(TAG_STRIP_BYTES, TIFF_LONG, 1, single_long(strip_len), false),
        tiff_entry(TAG_STRIP_OFFSETS, TIFF_LONG, 1, strip, true),
        tiff_entry(TAG_SPP, TIFF_SHORT, 1, single_short(LINEAR_SPP_U16), false),
        tiff_entry(
            TAG_ROWS_PER_STRIP,
            TIFF_LONG,
            1,
            single_long(CLI_DNG_H),
            false,
        ),
        tiff_entry(TAG_PLANAR, TIFF_SHORT, 1, single_short(1), false),
        tiff_entry(
            TAG_DNG_VERSION,
            TIFF_BYTE,
            DNG_VER_COUNT,
            DNG_VERSION_BYTES.to_vec(),
            false,
        ),
        tiff_entry(
            TAG_BLACK_LEVEL,
            TIFF_SHORT,
            LINEAR_SPP_COUNT,
            pack_shorts(&[RAW_BLACK_U16; RGB_CHANNELS]),
            false,
        ),
        tiff_entry(
            TAG_WHITE_LEVEL,
            TIFF_SHORT,
            LINEAR_SPP_COUNT,
            pack_shorts(&[RAW_WHITE_U16; RGB_CHANNELS]),
            false,
        ),
        tiff_entry(TAG_COLOR_MATRIX_1, TIFF_SRATIONAL, MAT3_COUNT, cm1, false),
        tiff_entry(
            TAG_AS_SHOT_NEUTRAL,
            TIFF_RATIONAL,
            LINEAR_SPP_COUNT,
            asn,
            false,
        ),
        tiff_entry(
            TAG_CALIB_ILLUM_1,
            TIFF_SHORT,
            1,
            single_short(ILLUM_D65),
            false,
        ),
    ];
    if with_hsv_profile {
        append_hsv_profile_tags(&mut entries);
    }
    encode_sorted_tiff_ifd(entries)
}

pub fn build_bayer_cal_dng() -> (Vec<u8>, Vec<u16>) {
    let (wu, hu) = (CAL_W as usize, CAL_H as usize);
    let mut samples = vec![norm_to_u16(CAL_BG_NORM); wu * hu];
    samples[WARM_SUBTLE_POS.1 * wu + WARM_SUBTLE_POS.0] = norm_to_u16(WARM_SUBTLE_VAL);
    samples[HOT_MEDIUM_POS.1 * wu + HOT_MEDIUM_POS.0] = norm_to_u16(HOT_MEDIUM_VAL);
    samples[HOT_EXTREME_POS.1 * wu + HOT_EXTREME_POS.0] = norm_to_u16(HOT_EXTREME_VAL);
    let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
    let id_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        cfa: BayerCfa::Rggb,
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_U16),
        camera_white_level: Some(RAW_WHITE_U32),
        color_matrix_1: Some(id_cm),
        calibration_illuminant_1: Some(ILLUM_D65),
        as_shot_neutral: Some([Urational(ASN_DENOM, ASN_DENOM); RGB_CHANNELS]),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut dng = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng,
        &raw_le,
        DngSize {
            width: CAL_W,
            height: CAL_H,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::Bayer(BayerCfa::Rggb)),
            profile_tables: None,
        },
    )
    .expect("encode Bayer cal DNG");
    (dng, samples)
}

fn retag_ifd0_entry(dng: &mut [u8], from_tag: u16, to_tag: u16) -> usize {
    let ifd_off = u32::from_le_bytes(
        dng[TIFF_IFD0_OFFSET_POS..TIFF_IFD0_OFFSET_END]
            .try_into()
            .expect("IFD0 offset"),
    ) as usize;
    let count = usize::from(u16::from_le_bytes(
        dng[ifd_off..ifd_off + BYTES_PER_U16]
            .try_into()
            .expect("IFD0 count"),
    ));
    let mut replaced = 0_usize;
    for idx in 0..count {
        let pos = ifd_off + BYTES_PER_U16 + idx * IFD_ENTRY_BYTES;
        let tag = u16::from_le_bytes(dng[pos..pos + BYTES_PER_U16].try_into().expect("tag"));
        if tag == from_tag {
            dng[pos..pos + BYTES_PER_U16].copy_from_slice(&to_tag.to_le_bytes());
            replaced += 1;
        }
    }
    replaced
}

pub fn write_xtrans_dng_with_warp_rectilinear_op2((w, h): (u32, u32)) -> Vec<u8> {
    let cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
    let (wu, hu) = (w as usize, h as usize);
    let mut raw_le = Vec::with_capacity(wu * hu * BYTES_PER_U16);
    for y in 0..hu {
        let ry = u32::try_from(y).expect("u32");
        let cy = (y / WARP_CHECKER_PERIOD_PX) & 1;
        for x in 0..wu {
            let cx = (x / WARP_CHECKER_PERIOD_PX) & 1;
            let rgb = if (cx ^ cy) == 0 {
                WARP_CHECKER_HI
            } else {
                WARP_CHECKER_LO
            };
            let ch = match cfa.color_at(ry, u32::try_from(x).expect("u32")) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            raw_le.extend_from_slice(&norm_to_u16(rgb[ch] / DAYLIGHT_WB[ch]).to_le_bytes());
        }
    }
    let warp = DngWarpRectilinearOpcode::single_plane(WARP_OP2_COEFFS, WARP_OP2_CENTER);
    let warp_stream = encode_dng_opcode_list_stream(&[warp.encode_opcode_bytes(0)]);
    let id_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        make: "FUJIFILM",
        model: "X-T5",
        unique_camera_model: "Fujifilm X-T5",
        black_levels: SensorBlackLevels::Scalar(RAW_BLACK_U16),
        camera_white_level: Some(RAW_WHITE_U32),
        color_matrix_1: Some(id_cm),
        calibration_illuminant_1: Some(ILLUM_D65),
        as_shot_neutral: Some(ASN_DAYLIGHT),
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let opt = SensorDngOpticalCalibration {
        opcode_list_3: Some(&warp_stream),
        ..SensorDngOpticalCalibration::default()
    };
    let mut dng = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut dng,
        &raw_le,
        DngSize {
            width: w,
            height: h,
        },
        &meta,
        PostRawExposureMetadata::default(),
        opt,
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(cfa)),
            profile_tables: None,
        },
    )
    .expect("encode X-Trans DNG for OpcodeList2 WarpRectilinear");
    assert_eq!(
        retag_ifd0_entry(&mut dng, TAG_OPCODE_LIST_3, TAG_OPCODE_LIST_2),
        1,
        "must retag exactly one OpcodeList3 entry to OpcodeList2"
    );
    dng
}
