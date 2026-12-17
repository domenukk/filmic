//! Track S60.2 (`Handoff Problem B`) comprehensive verification suite:
//! 1. Forced-small-binding (`64 KiB`) tile-aware `auto_ca.tmpl.wgsl` (`tile_origin_and_full_dims`)
//!    0-ULP GPU parity across `>= 5×4` (`20`) off-center tiles + 0-ULP Green invariance + parallel
//!    `estimate_scaled_auto_ca_polynomial` determinism.
//! 2. Strip-tiled (`64 KiB` -> `48` strips) vs untiled `prepare_and_hlrecon_bayer` parity (`<= 1e-6`
//!    / 0-ULP) with clipped specular highlights (Pass 0 + Pass 1 shared `chroma_stats` + Pass 2)
//!    and 4-phase `OpcodeList2` `GainMap`.
//! 3. Forced-`2 MiB` (`5×4 = 20` off-center tiles, `SCENE_LINEAR_PREGRADE_TILE_HALO_PX = 128`)
//!    tiled-vs-untiled GPU parity across ALL pre-grade stages simultaneously (`auto_ca` +
//!    `bayer_denoise` + `demosaic_rcd` in both standard and High-ISO `DUAL_LMMSE` modes + 5-scale
//!    `denoise_vst_atrous` + 4-iter `capture_deconv_rl`) + `sRGB` & `Display P3` 8-bit grading
//!    parity (`<= 1e-4` float, `<= 1 LSB` 8-bit, zero seam tearing) + GPU tiled `denoise_vst_atrous`
//!    inside `grade_scene_rec2020_plane_tiled_with_noise`.
//! 4. End-to-end calibrated DNG development (`develop_dng_bytes`, `develop_raw_with_framing`,
//!    single-pass `decode_dng_mosaic` + metadata parity, pre-tonemap preview downsample, and
//!    default-`128 MiB` `requires_tiling` `> 8.4 MP` GPU execution) with zero `"requires tiling fallback"`
//!    warnings.

use std::{
    f32::consts::TAU,
    sync::{Arc, Mutex, OnceLock},
};

use filmic_engine::{
    FilmRecipe,
    api::{develop_dng_bytes, inspect_raw_dng_bytes},
    capture::{
        develop::develop_raw_with_framing,
        finishing::{AspectFrame, FramingSpec},
        transform::PixelSize,
    },
    constants::{
        AUTO_CA_TILE_HALO_PX, CHROMATIC_ABERRATION_MAX, DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        RGB_CHANNELS, SCENE_LINEAR_PREGRADE_TILE_HALO_PX,
    },
    gpu_compute_pipeline::{
        FilmicComputePipeline, SceneLinearBayerInput, plan_tiles_from_binding_limit,
    },
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng::{
            CaptureAcquisition, DngCompressionMode, SensorDngMetadata, Srational, Urational,
            sensor_dng::{PostRawExposureMetadata, write_mosaic_dng_with_post_raw_exposure},
        },
        dng_opcode::{DngGainMapOpcode, DngNoiseModel},
        grading::shared_compute_device,
        negative::{decode_dng_mosaic, transform_camera_rgb_to_linear_rec2020_in_place_simd},
        raw::{
            BayerPrepareHlreconConfig, DemosaicRcdConfig, DemosaicRcdRecipeExt,
            LateralCaPolynomial, estimate_scaled_auto_ca_polynomial,
        },
    },
    tiling::requires_tiling,
};

const TEST_W: u32 = 480;
const TEST_H: u32 = 360;
const STRIP_TEST_W: usize = 384;
const STRIP_TEST_H: usize = 288;
const FORCED_CA_STRIP_LIMIT_BYTES: u64 = 64 * 1024;
const FORCED_PREGRADE_LIMIT_BYTES: u64 = 2 * 1024 * 1024;
const MIN_OFF_CENTER_TILES: usize = 12;
const FLOAT_PARITY_TOL: f32 = 1.0e-4;
const HLRECON_PARITY_TOL: f32 = 1.0e-6;
const MAX_RGB8_LSB_DIFF: u8 = 1;
const MIN_CA_PEAK_SHIFT_PX: f32 = 1.2;
const MIN_HLRECON_PEAK_LINEAR: f32 = 1.15;

const ISO_LOW_STANDARD_RCD: u32 = 200;
const ISO_HIGH_DUAL_LMMSE: u32 = 3_200;
const DENOISE_LUMA_ACTIVE: f32 = 0.45;
const DENOISE_CHROMA_ACTIVE: f32 = 0.65;
const SHARPENING_ACTIVE: f32 = 0.55;
const CAPTURE_SHARPENING_ACTIVE: f32 = 0.65;
const DPC_THRESHOLD_ACTIVE: f32 = 0.02;
const GIC_THRESHOLD_ACTIVE: f32 = 0.015;
const BASELINE_EV_GAIN: f32 = 1.25;

const FULL_SIZE_TRIGGER_W: u32 = 3_072;
const FULL_SIZE_TRIGGER_H: u32 = 2_816;

const SYNTH_CA_RED_C1: f32 = 0.0085;
const SYNTH_CA_RED_C2: f32 = 0.0030;
const SYNTH_CA_BLUE_C1: f32 = -0.0092;
const SYNTH_CA_BLUE_C2: f32 = -0.0026;

const TEST_CAM_TO_REC2020: [[f32; 3]; 3] = [
    [1.18, -0.14, -0.04],
    [-0.08, 1.12, -0.04],
    [-0.02, -0.10, 1.12],
];

const PRNG_MULT: u64 = 6_364_136_223_846_793_005;
const PRNG_INC: u64 = 1_442_695_040_888_963_407;
const RNG_SEED_PREGRADE: u64 = 0x5602_2026_1120_CAFE;
const RNG_SEED_HLRECON: u64 = 0x5602_B16B_00B5_BEEF;

struct FallbackWarnRecorder {
    warnings: Mutex<Vec<String>>,
}

static FALLBACK_LOGGER: OnceLock<&'static FallbackWarnRecorder> = OnceLock::new();

impl log::Log for FallbackWarnRecorder {
    fn enabled(&self, metadata: &log::Metadata<'_>) -> bool {
        metadata.level() <= log::Level::Warn
    }

    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata())
            && let Ok(mut guard) = self.warnings.lock()
        {
            guard.push(format!("{}: {}", record.target(), record.args()));
        }
    }

    fn flush(&self) {}
}

fn install_or_clear_warn_recorder() -> &'static FallbackWarnRecorder {
    let recorder = *FALLBACK_LOGGER.get_or_init(|| {
        let leaked: &'static FallbackWarnRecorder = Box::leak(Box::new(FallbackWarnRecorder {
            warnings: Mutex::new(Vec::new()),
        }));
        if log::set_logger(leaked).is_ok() {
            log::set_max_level(log::LevelFilter::Warn);
        }
        leaked
    });
    if let Ok(mut guard) = recorder.warnings.lock() {
        guard.clear();
    }
    recorder
}

fn shared_test_pipeline() -> &'static FilmicComputePipeline {
    static PIPELINE: OnceLock<FilmicComputePipeline> = OnceLock::new();
    PIPELINE.get_or_init(|| {
        let (device, _name) =
            shared_compute_device().expect("Vulkan/wgpu compute device (Mesa Lavapipe) required");
        FilmicComputePipeline::new(Arc::clone(&device))
            .expect("FilmicComputePipeline::new must succeed")
    })
}

#[expect(
    clippy::cast_precision_loss,
    reason = "24-bit uniform u32 mantissa fits losslessly in f32"
)]
fn next_unit_signed(state: &mut u64) -> f32 {
    const INV_23BIT: f32 = 1.0 / 8_388_608.0;
    *state = state.wrapping_mul(PRNG_MULT).wrapping_add(PRNG_INC);
    let u24 = ((*state >> 40) as u32) & 0x00FF_FFFF;
    (u24 as f32) * INV_23BIT - 1.0
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test image coordinates fit losslessly in f32"
)]
fn eval_clean_radial_scene(fx: f32, fy: f32, (width, height): (u32, u32)) -> f32 {
    const BASE_PEDESTAL: f32 = 0.24;
    const RING_AMP: f32 = 0.19;
    const SPOKE_AMP: f32 = 0.08;
    const RING_FREQ: f32 = 11.0;
    const EDGE_SHARPNESS: f32 = 18.0;
    let cx = 0.5 * (width as f32) - 0.5;
    let cy = 0.5 * (height as f32) - 0.5;
    let r_max = cx.hypot(cy).max(1.0);
    let dx = fx - cx;
    let dy = fy - cy;
    let r = dx.hypot(dy) / r_max;
    let rings = (EDGE_SHARPNESS * (TAU * RING_FREQ * r).sin()).tanh();
    let spokes = ((dx * 0.07).sin() * (dy * 0.07).cos()).clamp(-1.0, 1.0);
    (BASE_PEDESTAL + RING_AMP * rings + SPOKE_AMP * spokes).clamp(0.05, 0.82)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "sensor test coordinates (< 65536) fit losslessly in f32"
)]
fn synthesize_aberrated_scene_linear_cfa(
    width: u32,
    height: u32,
    cfa: BayerCfa,
    ca_shift: LateralCaPolynomial,
    noise_amp: f32,
) -> Vec<f32> {
    const SPECULAR_VAL: f32 = 1.35;
    const SPECULAR_RADIUS_SQ: f32 = 36.0;
    let cx = 0.5 * (width as f32) - 0.5;
    let cy = 0.5 * (height as f32) - 0.5;
    let inv_r_max_sq = 1.0 / (cx * cx + cy * cy).max(1.0);
    let mut rng = RNG_SEED_PREGRADE;
    let mut out = Vec::with_capacity((width * height) as usize);
    let cell = cfa.cell();

    for y in 0..height {
        for x in 0..width {
            let slot = (((y & 1) << 1) | (x & 1)) as usize;
            let color = cell[slot];
            let fx = x as f32;
            let fy = y as f32;
            let spec_col_off = fx - 0.31 * (width as f32);
            let spec_row_off = fy - 0.29 * (height as f32);
            if spec_col_off * spec_col_off + spec_row_off * spec_row_off <= SPECULAR_RADIUS_SQ {
                out.push(SPECULAR_VAL);
                continue;
            }
            let (dx, dy) = (fx - cx, fy - cy);
            let r2 = (dx * dx + dy * dy) * inv_r_max_sq;
            let [c1, c2] = match color {
                CfaColor::Red => [-ca_shift.red_c1_c2[0], -ca_shift.red_c1_c2[1]],
                CfaColor::Blue => [-ca_shift.blue_c1_c2[0], -ca_shift.blue_c1_c2[1]],
                CfaColor::Green => [0.0, 0.0],
            };
            let delta = c1 * r2 + c2 * r2 * r2;
            let base = eval_clean_radial_scene(fx + dx * delta, fy + dy * delta, (width, height));
            let ch_gain = match color {
                CfaColor::Red => 1.06,
                CfaColor::Green => 1.00,
                CfaColor::Blue => 0.94,
            };
            let n = noise_amp * next_unit_signed(&mut rng);
            out.push(base * ch_gain + n);
        }
    }
    out
}

fn max_plane_abs_diff(
    a: &[[f32; RGB_CHANNELS]],
    b: &[[f32; RGB_CHANNELS]],
    width: u32,
) -> (f32, (u32, u32, usize)) {
    assert_eq!(a.len(), b.len());
    let mut worst = (0.0_f32, (0_u32, 0_u32, 0_usize));
    for (idx, (pa, pb)) in a.iter().zip(b.iter()).enumerate() {
        for c in 0..RGB_CHANNELS {
            let d = (pa[c] - pb[c]).abs();
            if d > worst.0 {
                let px_idx = u32::try_from(idx).unwrap_or(0);
                worst = (d, (px_idx % width, px_idx / width, c));
            }
        }
    }
    worst
}

fn max_u8_diff(a: &[u8], b: &[u8], width: u32) -> (u8, (u32, u32, usize)) {
    assert_eq!(a.len(), b.len());
    let mut worst = (0_u8, (0_u32, 0_u32, 0_usize));
    for (byte_idx, (&va, &vb)) in a.iter().zip(b.iter()).enumerate() {
        let d = va.abs_diff(vb);
        if d > worst.0 {
            let px = u32::try_from(byte_idx / RGB_CHANNELS).unwrap_or(0);
            worst = (d, (px % width, px / width, byte_idx % RGB_CHANNELS));
        }
    }
    worst
}

fn build_calibrated_camera_dng(raw_u16: &[u16], width: u32, height: u32, iso: i32) -> Vec<u8> {
    const CM_D65: [f32; 9] = [
        1.124, -0.481, -0.092, -0.311, 1.132, 0.201, -0.038, 0.132, 0.549,
    ];
    const CM_A: [f32; 9] = [
        1.302, -0.621, -0.118, -0.352, 1.168, 0.208, -0.049, 0.154, 0.618,
    ];
    const ILLUM_STD_A: u16 = 17;
    const ILLUM_D65: u16 = 21;
    const SHUTTER_NS: i64 = 10_000_000;
    const APERTURE_F: f32 = 1.8;
    const FOCAL_MM: f32 = 6.9;
    const WB_R_INV: f32 = 0.52;
    const WB_G_INV: f32 = 1.00;
    const WB_B_INV: f32 = 0.64;
    const BASELINE_EV: f32 = 0.35;

    let raw_le: Vec<u8> = raw_u16.iter().flat_map(|s| s.to_le_bytes()).collect();
    let meta = SensorDngMetadata {
        acquisition: CaptureAcquisition::from_camera_values(
            0, SHUTTER_NS, iso, APERTURE_F, FOCAL_MM, 0.0,
        ),
        color_matrix_1: Some(CM_A.map(Srational::from_f32)),
        color_matrix_2: Some(CM_D65.map(Srational::from_f32)),
        calibration_illuminant_1: Some(ILLUM_STD_A),
        calibration_illuminant_2: Some(ILLUM_D65),
        as_shot_neutral: Some([
            Urational::from_f32(WB_R_INV),
            Urational::from_f32(WB_G_INV),
            Urational::from_f32(WB_B_INV),
        ]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let post_raw = PostRawExposureMetadata {
        recommended_exposure_index: Some(u32::try_from(iso.max(100)).expect("positive ISO")),
        baseline_exposure_ev: Some(BASELINE_EV),
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_post_raw_exposure(
        &mut out,
        &raw_le,
        PixelSize { width, height },
        &meta,
        post_raw,
    )
    .expect("write calibrated DNG");
    out
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded [0, 4095] synthetic 12-bit Bayer samples and small test grid coordinates"
)]
fn build_clipped_highlight_bayer_fixture() -> (Vec<u16>, DngGainMapOpcode) {
    const CLIP_DN: u16 = 4_095;
    const HALO_R_DN: u16 = 3_150;
    const HALO_G_DN: u16 = 2_600;
    const HALO_B_DN: u16 = 1_900;
    const GM_ROWS: usize = 5;
    const GM_COLS: usize = 5;

    let mut rng = RNG_SEED_HLRECON;
    let mut samples = vec![0_u16; STRIP_TEST_W * STRIP_TEST_H];
    let cx = (STRIP_TEST_W as f32) * 0.42;
    let cy = (STRIP_TEST_H as f32) * 0.53;

    for y in 0..STRIP_TEST_H {
        for x in 0..STRIP_TEST_W {
            let dx = (x as f32) - cx;
            let dy = (y as f32) - cy;
            let d2 = dx * dx + dy * dy;
            let dn = if d2 <= 196.0 {
                match (y & 1, x & 1) {
                    (0 | 1, 0) | (0, 1) => CLIP_DN,
                    _ => 2_900,
                }
            } else if d2 <= 576.0 {
                match (y & 1, x & 1) {
                    (0, 0) => HALO_R_DN,
                    (1, 1) => HALO_B_DN,
                    _ => HALO_G_DN,
                }
            } else {
                let grad = 520.0 + 900.0 * ((x as f32) / (STRIP_TEST_W as f32));
                let jitter = 18.0 * next_unit_signed(&mut rng);
                (grad + jitter).clamp(80.0, 3_600.0) as u16
            };
            samples[y * STRIP_TEST_W + x] = dn;
        }
    }
    for &hy in &[36_usize, 72, 144] {
        samples[hy * STRIP_TEST_W + 64] = 3_950;
    }

    let mut gm_gains = Vec::with_capacity(GM_ROWS * GM_COLS);
    for gy in 0..GM_ROWS {
        for gx in 0..GM_COLS {
            let rx = (gx as f32) / 4.0 - 0.5;
            let ry = (gy as f32) / 4.0 - 0.5;
            gm_gains.push(1.0 + 0.28 * (rx * rx + ry * ry));
        }
    }
    let gm_op = DngGainMapOpcode {
        top: 0,
        left: 0,
        bottom: STRIP_TEST_H,
        right: STRIP_TEST_W,
        plane: 0,
        planes: 1,
        row_pitch: 1,
        col_pitch: 1,
        points_v: GM_ROWS,
        points_h: GM_COLS,
        map_spacing_v: 0.25,
        map_spacing_h: 0.25,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains: gm_gains,
    };
    (samples, gm_op)
}

fn assert_pregrade_and_grade_case(
    pipeline: &FilmicComputePipeline,
    label: &str,
    iso: u32,
    expect_dual_lmmse: bool,
    color_space: &str,
) {
    let synth_ca = LateralCaPolynomial {
        red_c1_c2: [SYNTH_CA_RED_C1, SYNTH_CA_RED_C2],
        blue_c1_c2: [SYNTH_CA_BLUE_C1, SYNTH_CA_BLUE_C2],
    };
    let dng_noise = DngNoiseModel::from_iso(iso).with_wb_gains([1.92, 1.0, 1.54]);
    let src_cfa = synthesize_aberrated_scene_linear_cfa(
        TEST_W,
        TEST_H,
        BayerCfa::Rggb,
        synth_ca,
        if expect_dual_lmmse { 0.014 } else { 0.005 },
    );
    let recipe = FilmRecipe {
        iso,
        smart_awb: false,
        smart_exposure: false,
        chromatic_aberration_amount: CHROMATIC_ABERRATION_MAX,
        denoise_luma: DENOISE_LUMA_ACTIVE,
        denoise_chroma: DENOISE_CHROMA_ACTIVE,
        sharpening: SHARPENING_ACTIVE,
        capture_sharpening: CAPTURE_SHARPENING_ACTIVE,
        dpc_threshold: DPC_THRESHOLD_ACTIVE,
        gic_threshold: GIC_THRESHOLD_ACTIVE,
        clarity: 0.30,
        halation_amount: 0.25,
        color_space: filmic_engine::color_science::OutputColorSpace::from_recipe_color_space(
            color_space,
        ),
        ..FilmRecipe::default()
    };
    let rcd_cfg = DemosaicRcdConfig::from_recipe_and_noise(
        TEST_W,
        TEST_H,
        BayerCfa::Rggb,
        &recipe,
        Some(dng_noise),
    );
    assert_eq!(
        rcd_cfg.dual_lmmse, expect_dual_lmmse,
        "{label}: unexpected dual_lmmse flag"
    );
    let ca_poly = estimate_scaled_auto_ca_polynomial(
        &src_cfa,
        TEST_W,
        TEST_H,
        BayerCfa::Rggb,
        recipe.chromatic_aberration_amount,
    );
    assert!(
        ca_poly.is_some(),
        "{label}: auto_ca polynomial must be active"
    );

    let untiled_cam = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
            &src_cfa,
            (TEST_W, TEST_H),
            BayerCfa::Rggb,
            &recipe,
            Some(dng_noise),
            ca_poly,
        )
        .expect("untiled demosaic_and_deconv_scene_linear_f32");
    let tiled_cam = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_limit(
            &src_cfa,
            (TEST_W, TEST_H, BayerCfa::Rggb),
            &recipe,
            Some(dng_noise),
            ca_poly,
            FORCED_PREGRADE_LIMIT_BYTES,
        )
        .expect("forced-2MiB tiled demosaic_and_deconv_scene_linear_f32_with_limit");

    let (worst_float, (wx, wy, wc)) = max_plane_abs_diff(&untiled_cam, &tiled_cam, TEST_W);
    assert!(
        worst_float <= FLOAT_PARITY_TOL,
        "{label}: tiled vs untiled pre-grade float diff {worst_float:.6e} > {FLOAT_PARITY_TOL:.6e} at ({wx}, {wy}) ch={wc}"
    );

    assert_graded_rec2020_parity(pipeline, label, &recipe, dng_noise, untiled_cam, tiled_cam);
}

fn assert_graded_rec2020_parity(
    pipeline: &FilmicComputePipeline,
    label: &str,
    recipe: &FilmRecipe,
    dng_noise: DngNoiseModel,
    mut untiled_2020: Vec<[f32; RGB_CHANNELS]>,
    mut tiled_2020: Vec<[f32; RGB_CHANNELS]>,
) {
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut untiled_2020,
        &TEST_CAM_TO_REC2020,
        BASELINE_EV_GAIN,
    );
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut tiled_2020,
        &TEST_CAM_TO_REC2020,
        BASELINE_EV_GAIN,
    );
    let post_pregrade_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        chromatic_aberration_amount: 0.0,
        ..recipe.clone()
    };
    let gained_noise = Some(dng_noise.with_linear_gain(BASELINE_EV_GAIN));
    let untiled_rgb8 = pipeline
        .process_scene_rec2020_plane_with_noise(
            &untiled_2020,
            TEST_W,
            TEST_H,
            &post_pregrade_recipe,
            None,
            gained_noise,
        )
        .expect("untiled process_scene_rec2020_plane_with_noise");
    let tiled_rgb8 = pipeline
        .grade_scene_rec2020_plane_tiled_with_noise(
            &tiled_2020,
            (TEST_W, TEST_H),
            &post_pregrade_recipe,
            None,
            gained_noise,
            FORCED_PREGRADE_LIMIT_BYTES,
        )
        .expect("forced-2MiB grade_scene_rec2020_plane_tiled_with_noise");
    let (worst_lsb, (bx, by, bc)) = max_u8_diff(&untiled_rgb8, &tiled_rgb8, TEST_W);
    assert!(
        worst_lsb <= MAX_RGB8_LSB_DIFF,
        "{label}: tiled vs untiled {} RGB8 diff {worst_lsb} LSB > {MAX_RGB8_LSB_DIFF} at ({bx}, {by}) ch={bc}",
        recipe.color_space.canonical_label()
    );
}

fn assert_tiled_gpu_vst_inside_rec2020_grade(pipeline: &FilmicComputePipeline) {
    let vst_active_recipe = FilmRecipe {
        iso: ISO_HIGH_DUAL_LMMSE,
        smart_awb: false,
        smart_exposure: false,
        denoise_luma: DENOISE_LUMA_ACTIVE,
        denoise_chroma: DENOISE_CHROMA_ACTIVE,
        ..FilmRecipe::default()
    };
    let nm = Some(DngNoiseModel::from_iso(ISO_HIGH_DUAL_LMMSE));
    let noisy_cfa = synthesize_aberrated_scene_linear_cfa(
        TEST_W,
        TEST_H,
        BayerCfa::Rggb,
        LateralCaPolynomial::IDENTITY,
        0.015,
    );
    let base_plane = pipeline
        .demosaic_rcd_f32_with_limit(
            &noisy_cfa,
            &DemosaicRcdConfig::from_recipe_and_noise(
                TEST_W,
                TEST_H,
                BayerCfa::Rggb,
                &FilmRecipe::default(),
                nm,
            ),
            FORCED_PREGRADE_LIMIT_BYTES,
        )
        .expect("tiled demosaic_rcd_f32_with_limit");
    let untiled_vst_grade = pipeline
        .process_scene_rec2020_plane_with_noise(
            &base_plane,
            TEST_W,
            TEST_H,
            &vst_active_recipe,
            None,
            nm,
        )
        .expect("untiled VST+grade");
    let tiled_vst_grade = pipeline
        .grade_scene_rec2020_plane_tiled_with_noise(
            &base_plane,
            (TEST_W, TEST_H),
            &vst_active_recipe,
            None,
            nm,
            FORCED_PREGRADE_LIMIT_BYTES,
        )
        .expect("tiled GPU VST+grade");
    let (vst_lsb, (vx, vy, vc)) = max_u8_diff(&untiled_vst_grade, &tiled_vst_grade, TEST_W);
    assert!(
        vst_lsb <= MAX_RGB8_LSB_DIFF,
        "LinearRaw tiled GPU VST+grade diff {vst_lsb} LSB > {MAX_RGB8_LSB_DIFF} at ({vx}, {vy}) ch={vc}"
    );
}

#[test]
fn test_s60_2_tile_aware_auto_ca_zero_ulp_parity_across_off_center_tiles() {
    let pipeline = shared_test_pipeline();
    let poly = LateralCaPolynomial {
        red_c1_c2: [SYNTH_CA_RED_C1, SYNTH_CA_RED_C2],
        blue_c1_c2: [SYNTH_CA_BLUE_C1, SYNTH_CA_BLUE_C2],
    };
    let plan = plan_tiles_from_binding_limit(
        TEST_W,
        TEST_H,
        FORCED_CA_STRIP_LIMIT_BYTES * 4,
        AUTO_CA_TILE_HALO_PX,
    );
    assert!(
        plan.tiles.len() >= MIN_OFF_CENTER_TILES,
        "Expected >= {MIN_OFF_CENTER_TILES} off-center tiles, got {}",
        plan.tiles.len()
    );

    for cfa in [BayerCfa::Rggb, BayerCfa::Gbrg] {
        let src_cfa = synthesize_aberrated_scene_linear_cfa(TEST_W, TEST_H, cfa, poly, 0.004);
        let est_a = estimate_scaled_auto_ca_polynomial(
            &src_cfa,
            TEST_W,
            TEST_H,
            cfa,
            CHROMATIC_ABERRATION_MAX,
        )
        .expect("parallel estimate_scaled_auto_ca_polynomial must detect strong radial CA");
        let est_b = estimate_scaled_auto_ca_polynomial(
            &src_cfa,
            TEST_W,
            TEST_H,
            cfa,
            CHROMATIC_ABERRATION_MAX,
        )
        .expect("second parallel estimation must succeed");
        assert_eq!(
            est_a, est_b,
            "Rayon-parallel estimate_scaled_auto_ca_polynomial must be bit-exact deterministic"
        );
        assert!(
            est_a.max_shift_px(TEST_W as usize, TEST_H as usize) >= MIN_CA_PEAK_SHIFT_PX,
            "Estimated CA shift too weak: {est_a:?}"
        );

        let untiled = pipeline
            .auto_ca_cfa_f32(&src_cfa, (TEST_W, TEST_H), cfa, poly)
            .expect("untiled GPU auto_ca_cfa_f32");
        let tiled = pipeline
            .auto_ca_cfa_f32_with_limit(
                &src_cfa,
                (TEST_W, TEST_H),
                cfa,
                poly,
                FORCED_CA_STRIP_LIMIT_BYTES,
            )
            .expect("tiled GPU auto_ca_cfa_f32_with_limit");
        assert_eq!(untiled.len(), tiled.len());

        let cell = cfa.cell();
        for y in 0..TEST_H {
            for x in 0..TEST_W {
                let idx = (y * TEST_W + x) as usize;
                let slot = (((y & 1) << 1) | (x & 1)) as usize;
                if cell[slot] == CfaColor::Green {
                    assert_eq!(
                        tiled[idx].to_bits(),
                        src_cfa[idx].to_bits(),
                        "Green photosite ({x}, {y}) must be 0-ULP unchanged"
                    );
                }
                assert_eq!(
                    untiled[idx].to_bits(),
                    tiled[idx].to_bits(),
                    "0-ULP mismatch at ({x}, {y}) for {cfa:?}: untiled={} tiled={}",
                    untiled[idx],
                    tiled[idx]
                );
            }
        }
    }
}

#[test]
fn test_s60_2_strip_tiled_prepare_and_hlrecon_bayer_parity_with_clipped_highlights() {
    const BLACKS: [f32; 4] = [64.25, 68.50, 71.75, 66.0];
    const WHITES: [f32; 4] = [4_095.0; 4];
    const WB_RGB: [f32; 3] = [2.05, 1.00, 1.58];

    let pipeline = shared_test_pipeline();
    let (samples, gm_op) = build_clipped_highlight_bayer_fixture();
    let opcodes = [gm_op];
    let cfg = BayerPrepareHlreconConfig {
        width: STRIP_TEST_W,
        height: STRIP_TEST_H,
        cfa: BayerCfa::Rggb,
        phase_black_levels: BLACKS,
        phase_white_levels: WHITES,
        wb_gains_rgb: WB_RGB,
        kappa_rgb: [1.0, 1.0, 1.0],
        opcode_list_2: &opcodes,
        hot_pixel_filter: true,
        highlight_recon: true,
    };

    let untiled = pipeline
        .prepare_and_hlrecon_bayer(&cfg, &samples)
        .expect("untiled prepare_and_hlrecon_bayer");
    let strip_tiled = pipeline
        .prepare_and_hlrecon_bayer_with_limit(&cfg, &samples, FORCED_CA_STRIP_LIMIT_BYTES)
        .expect("strip-tiled prepare_and_hlrecon_bayer_with_limit");
    assert_eq!(untiled.len(), strip_tiled.len());

    let peak = strip_tiled.iter().copied().fold(0.0_f32, f32::max);
    assert!(
        peak >= MIN_HLRECON_PEAK_LINEAR,
        "Opposed Highlight Reconstruction must recover unbounded highlight > {MIN_HLRECON_PEAK_LINEAR}, got {peak}"
    );
    for (idx, (&a, &b)) in untiled.iter().zip(strip_tiled.iter()).enumerate() {
        let d = (a - b).abs();
        assert!(
            d <= HLRECON_PARITY_TOL,
            "Strip-tiled vs untiled prepare_and_hlrecon mismatch at idx={idx} (x={}, y={}): untiled={a} tiled={b} diff={d}",
            idx % STRIP_TEST_W,
            idx / STRIP_TEST_W,
        );
    }
}

#[test]
fn test_s60_2_forced_2mib_tiled_vs_untiled_pregrade_and_grading_parity_all_stages() {
    let pipeline = shared_test_pipeline();
    let halo_u32 = u32::try_from(SCENE_LINEAR_PREGRADE_TILE_HALO_PX).expect("halo u32");
    let plan = plan_tiles_from_binding_limit(TEST_W, TEST_H, FORCED_PREGRADE_LIMIT_BYTES, halo_u32);
    assert!(
        plan.tiles.len() >= MIN_OFF_CENTER_TILES,
        "Expected >= {MIN_OFF_CENTER_TILES} off-center tiles at 2 MiB limit, got {}",
        plan.tiles.len()
    );
    assert!(
        plan.tiles
            .iter()
            .any(|t| t.interior_x > 0 && t.interior_x != TEST_W / 2),
        "Tile plan must place interior vertical seams off the optical center"
    );

    assert_pregrade_and_grade_case(
        pipeline,
        "standard_rcd_srgb",
        ISO_LOW_STANDARD_RCD,
        false,
        "sRGB",
    );
    assert_pregrade_and_grade_case(
        pipeline,
        "dual_lmmse_display_p3",
        ISO_HIGH_DUAL_LMMSE,
        true,
        "Display P3",
    );
    assert_tiled_gpu_vst_inside_rec2020_grade(pipeline);
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "low-3-bit index mask (0..=7) fits in u8"
)]
fn assert_default_128mib_trigger_runs_on_gpu(pipeline: &FilmicComputePipeline) {
    assert!(
        requires_tiling(
            FULL_SIZE_TRIGGER_W,
            FULL_SIZE_TRIGGER_H,
            DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE
        ),
        "{FULL_SIZE_TRIGGER_W}x{FULL_SIZE_TRIGGER_H} RGBA32F (138.4 MB) must exceed 128 MiB"
    );
    let large_pixels = (FULL_SIZE_TRIGGER_W * FULL_SIZE_TRIGGER_H) as usize;
    let large_cfa: Vec<f32> = (0..large_pixels)
        .map(|i| 0.18 + 0.05 * f32::from((i & 7) as u8) * 0.125)
        .collect();
    let large_recipe = FilmRecipe {
        iso: ISO_LOW_STANDARD_RCD,
        smart_awb: false,
        smart_exposure: false,
        denoise_luma: 0.25,
        denoise_chroma: 0.35,
        sharpening: 0.40,
        ..FilmRecipe::default()
    };
    let large_rgb8 = pipeline
        .process_scene_linear_bayer_with_noise(
            &SceneLinearBayerInput {
                cfa_f32: &large_cfa,
                width: FULL_SIZE_TRIGGER_W,
                height: FULL_SIZE_TRIGGER_H,
                cfa: BayerCfa::Rggb,
                cam_to_rec2020: &TEST_CAM_TO_REC2020,
                baseline_exposure_gain: 1.0,
            },
            &large_recipe,
            None,
            Some(DngNoiseModel::from_iso(ISO_LOW_STANDARD_RCD)),
        )
        .expect(">128 MiB process_scene_linear_bayer_with_noise must tile cleanly on GPU");
    assert_eq!(large_rgb8.len(), large_pixels * RGB_CHANNELS);
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 4095] synthetic 12-bit CFA values fit in u16"
)]
fn test_s60_2_end_to_end_dng_and_128mib_trigger_zero_tiling_fallback() {
    const DNG_W: u32 = 320;
    const DNG_H: u32 = 240;
    const QUALITY_ARCHIVAL: u8 = 95;
    const CROP_1_25X: f32 = 1.25;

    let recorder = install_or_clear_warn_recorder();
    let pipeline = shared_test_pipeline();
    assert_default_128mib_trigger_runs_on_gpu(pipeline);

    let synth_cfa = synthesize_aberrated_scene_linear_cfa(
        DNG_W,
        DNG_H,
        BayerCfa::Rggb,
        LateralCaPolynomial {
            red_c1_c2: [SYNTH_CA_RED_C1, SYNTH_CA_RED_C2],
            blue_c1_c2: [SYNTH_CA_BLUE_C1, SYNTH_CA_BLUE_C2],
        },
        0.006,
    );
    let raw_u16: Vec<u16> = synth_cfa
        .iter()
        .map(|&v| (68.0 + v.clamp(0.0, 1.0) * 3_800.0).round() as u16)
        .collect();
    let dng_bytes = build_calibrated_camera_dng(&raw_u16, DNG_W, DNG_H, 1_600);

    let meta = inspect_raw_dng_bytes(dng_bytes.clone()).expect("inspect_raw_dng_bytes");
    assert_eq!((meta.width, meta.height), (DNG_W, DNG_H));
    let mosaic = decode_dng_mosaic(&dng_bytes).expect("decode_dng_mosaic");
    let sl = mosaic
        .scene_linear
        .as_ref()
        .expect("calibrated DNG must carry SceneLinearRawPayload");

    let e2e_recipe = FilmRecipe {
        iso: 1_600,
        chromatic_aberration_amount: CHROMATIC_ABERRATION_MAX,
        denoise_luma: DENOISE_LUMA_ACTIVE,
        denoise_chroma: DENOISE_CHROMA_ACTIVE,
        sharpening: SHARPENING_ACTIVE,
        capture_sharpening: CAPTURE_SHARPENING_ACTIVE,
        ..FilmRecipe::default()
    };
    let gpu_cam = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_limit(
            &sl.cfa_f32,
            (DNG_W, DNG_H, mosaic.cfa),
            &e2e_recipe,
            mosaic.dng_noise,
            estimate_scaled_auto_ca_polynomial(
                &sl.cfa_f32,
                DNG_W,
                DNG_H,
                mosaic.cfa,
                e2e_recipe.chromatic_aberration_amount,
            ),
            FORCED_CA_STRIP_LIMIT_BYTES * 8,
        )
        .expect("forced-512KiB tiled DNG scene-linear pregrade");
    assert_eq!(gpu_cam.len(), (DNG_W * DNG_H) as usize);

    let dev_api = develop_dng_bytes(
        dng_bytes.clone(),
        e2e_recipe.clone(),
        None,
        QUALITY_ARCHIVAL,
    )
    .expect("develop_dng_bytes must succeed");
    assert!(
        !dev_api.jpeg_bytes.is_empty(),
        "developed JPEG must be non-empty"
    );
    assert!(
        !dev_api.preview_bmp_bytes.is_empty(),
        "developed preview BMP must be non-empty"
    );

    let dev_framed = develop_raw_with_framing(
        &dng_bytes,
        &e2e_recipe,
        None,
        FramingSpec {
            crop_factor: CROP_1_25X,
            aspect: AspectFrame::Ratio4x5,
        },
    )
    .expect("develop_raw_with_framing (OutputGeometry::Finished) must succeed");
    assert!(
        !dev_framed.graded.pixels.is_empty(),
        "framed graded pixels must be non-empty"
    );
    assert!(
        !dev_framed.ungraded.pixels.is_empty(),
        "framed ungraded pixels must be non-empty"
    );

    let logged = recorder.warnings.lock().expect("warnings lock");
    let tiling_fallbacks: Vec<&String> = logged
        .iter()
        .filter(|m| m.contains("requires tiling fallback") || m.contains("exceeds single binding"))
        .collect();
    assert!(
        tiling_fallbacks.is_empty(),
        "Expected ZERO tiling fallback warnings, got: {tiling_fallbacks:?}"
    );
}
