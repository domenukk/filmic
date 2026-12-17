use super::*;
use crate::{
    CaptureAcquisition, DngCompressionMode, DngProfileAndCfaSpec, DngSize, PostRawExposureMetadata,
    RawCfaLayout, SensorBlackLevels, SensorDngMetadata, SensorDngOpticalCalibration, Urational,
    decode_dng_xtrans_mosaic, extract_optional_dng_noise_model,
    write_mosaic_dng_with_profile_and_cfa,
};

const TEST_W: usize = 320;
const TEST_H: usize = 240;
const TEST_ISO: u32 = 100;
const TEST_EXIF_ONLY_ISO: u16 = 400;
const TEST_BLACK: f32 = 512.0;
const TEST_WHITE: f32 = 65_535.0;
const TEST_OB_MARGIN: usize = 8;
const TEST_LOW_A: f32 = 4.5e-5;
const TEST_LOW_B: f32 = 5.5e-7;
const TEST_HIGH_A: f32 = 2.4e-4;
const TEST_HIGH_B: f32 = 3.2e-6;
const TEST_EXPLICIT_A: f64 = 3.1e-4;
const TEST_EXPLICIT_B: f64 = 7.2e-6;
const TEST_MAX_REL_ERR: f32 = 0.25;
const TEST_RAMP_LO: f32 = 0.004;
const TEST_RAMP_HI: f32 = 0.70;
const TEST_U16_MAX: f32 = 65_535.0;
const TEST_WB_GAINS: [f32; RGB_CHANNELS] = [2.0, 1.0, 1.6];
const TEST_AS_SHOT_NEUTRAL: [Urational; RGB_CHANNELS] = [
    Urational(5_000, 10_000),
    Urational(10_000, 10_000),
    Urational(6_250, 10_000),
];
const TEST_SMALL_DNG_DIM: u32 = 24;
const TEST_SMALL_SAMPLE: u16 = 2_048;
const TEST_WB_RATIO_TOL: f32 = 1.0e-5;
const RNG_SEED: u64 = 0x5EED_7503_CAFE_F00D;
const SPLITMIX_GAMMA: u64 = 0x9E37_79B9_7F4A_7C15;
const SPLITMIX_MUL1: u64 = 0xBF58_476D_1CE4_E5B9;
const SPLITMIX_MUL2: u64 = 0x94D0_49BB_1331_11EB;
const U32_TO_UNIT_F64: f64 = 1.0 / 4_294_967_296.0;
const MIN_UNIFORM_U: f64 = 1.0e-12;
const CHECKER_ALT_VAL: u16 = 48_000;
const HIGH_U32_SHIFT: u32 = 32;

fn next_u32(state: &mut u64) -> u32 {
    *state = state.wrapping_add(SPLITMIX_GAMMA);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(SPLITMIX_MUL1);
    z = (z ^ (z >> 27)).wrapping_mul(SPLITMIX_MUL2);
    u32::try_from((z ^ (z >> 31)) >> HIGH_U32_SHIFT).unwrap_or(0)
}

fn next_gauss_f32(state: &mut u64) -> f32 {
    let u1 = (f64::from(next_u32(state)) * U32_TO_UNIT_F64).max(MIN_UNIFORM_U);
    let u2 = f64::from(next_u32(state)) * U32_TO_UNIT_F64;
    let r = (-2.0 * u1.ln()).sqrt();
    f64_to_f32(r * (std::f64::consts::TAU * u2).cos())
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded sample fits in u16"
)]
fn synth_bayer(crops: [usize; 4], true_a: f32, true_b: f32) -> Vec<u16> {
    let mut rng = RNG_SEED;
    let span = TEST_WHITE - TEST_BLACK;
    let [top, right, bottom, left] = crops;
    let mut out = vec![0_u16; TEST_W * TEST_H];
    for y in 0..TEST_H {
        for x in 0..TEST_W {
            let active = y >= top && y < TEST_H - bottom && x >= left && x < TEST_W - right;
            let clean = if active {
                let u = usize_to_f32(x - left)
                    / usize_to_f32((TEST_W - left - right).saturating_sub(1).max(1));
                TEST_RAMP_LO * (TEST_RAMP_HI / TEST_RAMP_LO).powf(u)
            } else {
                0.0
            };
            let std = (true_a * clean + true_b).max(0.0).sqrt();
            let noisy = clean + std * next_gauss_f32(&mut rng);
            out[y * TEST_W + x] =
                (TEST_BLACK + noisy * span).round().clamp(0.0, TEST_U16_MAX) as u16;
        }
    }
    out
}

fn estimate_via_canonical_bayer_u16(
    raw: &[u16],
    dims: (usize, usize),
    crops: [usize; 4],
    cfa: BayerCfa,
    levels: ([f32; 4], [f32; 4]),
    iso: u32,
) -> DngNoiseModel {
    if let Some((shot_rgb, read_rgb)) =
        DngNoiseModel::estimate_unclamped_bayer_u16_rgb(raw, dims, crops, cfa, levels)
    {
        DngNoiseModel::from_empirical_rgb_and_iso(shot_rgb, read_rgb, iso)
    } else {
        let nominal = DngNoiseModel::from_iso(iso);
        DngNoiseModel::from_empirical_rgb_and_iso(
            [f32::MIN_POSITIVE; 3],
            [f32::MIN_POSITIVE; 3],
            nominal.iso,
        )
    }
}

#[test]
fn empirical_bayer_estimator_recovers_ab_with_and_without_optical_black_and_clamps_degenerate() {
    for (ta, tb) in [(TEST_LOW_A, TEST_LOW_B), (TEST_HIGH_A, TEST_HIGH_B)] {
        for crops in [[TEST_OB_MARGIN, 0, 0, TEST_OB_MARGIN], [0, 0, 0, 0]] {
            let raw = synth_bayer(crops, ta, tb);
            let est = estimate_via_canonical_bayer_u16(
                &raw,
                (TEST_W, TEST_H),
                crops,
                BayerCfa::Rggb,
                ([TEST_BLACK; 4], [TEST_WHITE; 4]),
                TEST_ISO,
            );
            let rel_a = (est.noise_a - ta).abs() / ta;
            let rel_b = (est.noise_b - tb).abs() / tb;
            assert!(
                rel_a < TEST_MAX_REL_ERR && rel_b < TEST_MAX_REL_ERR,
                "crops={crops:?} target=({ta:.2e},{tb:.2e}) got=({:.2e},{:.2e}) rel=({rel_a:.3},{rel_b:.3})",
                est.noise_a,
                est.noise_b
            );
        }
    }

    let flat = vec![1_024_u16; TEST_W * TEST_H];
    let flat_est = estimate_via_canonical_bayer_u16(
        &flat,
        (TEST_W, TEST_H),
        [0; 4],
        BayerCfa::Rggb,
        ([TEST_BLACK; 4], [TEST_WHITE; 4]),
        TEST_ISO,
    );
    let nominal = DngNoiseModel::from_iso(TEST_ISO);
    assert!(flat_est.noise_a >= EMPIRICAL_MIN_ISO_BOUND_SCALE * nominal.noise_a);
    assert!(flat_est.noise_b >= EMPIRICAL_MIN_ISO_BOUND_SCALE * nominal.noise_b);

    let checker: Vec<u16> = (0..TEST_W * TEST_H)
        .map(|i| {
            if ((i / TEST_W) + (i % TEST_W)).is_multiple_of(2) {
                0
            } else {
                CHECKER_ALT_VAL
            }
        })
        .collect();
    let chk_est = estimate_via_canonical_bayer_u16(
        &checker,
        (TEST_W, TEST_H),
        [0; 4],
        BayerCfa::Bggr,
        ([TEST_BLACK; 4], [TEST_WHITE; 4]),
        TEST_ISO,
    );
    assert!(
        chk_est.noise_a > 0.0 && chk_est.noise_a <= EMPIRICAL_MAX_ISO_BOUND_SCALE * nominal.noise_a
    );
    assert!(
        chk_est.noise_b > 0.0 && chk_est.noise_b <= EMPIRICAL_MAX_ISO_BOUND_SCALE * nominal.noise_b
    );
}

#[test]
fn explicit_0xc761_distinguishes_exif_iso_and_xtrans_estimator_applies_wb_gains() {
    let cfa = XTransCfaPattern::FUJIFILM_DEFAULT;
    let mut rng = RNG_SEED;
    let mut wb_xtrans = vec![0.0_f32; TEST_W * TEST_H];
    for y in 0..TEST_H {
        let yu = u32::try_from(y).unwrap_or(0);
        for x in 0..TEST_W {
            let xu = u32::try_from(x).unwrap_or(0);
            let u = usize_to_f32(x) / usize_to_f32(TEST_W - 1);
            let clean = TEST_RAMP_LO * (TEST_RAMP_HI / TEST_RAMP_LO).powf(u);
            let std = (TEST_HIGH_A * clean + TEST_HIGH_B).sqrt();
            let wb = TEST_WB_GAINS[color_idx(cfa.color_at(yu, xu))];
            wb_xtrans[y * TEST_W + x] = (clean + std * next_gauss_f32(&mut rng)) * wb;
        }
    }
    let xt_est = DngNoiseModel::estimate_from_unprofiled_xtrans_f32(
        &wb_xtrans,
        (TEST_W, TEST_H),
        cfa,
        TEST_WB_GAINS,
        TEST_ISO,
    );
    assert!(
        (xt_est.noise_a_rgb[0] / xt_est.noise_a_rgb[1] - TEST_WB_GAINS[0]).abs()
            < TEST_WB_RATIO_TOL
    );
    assert!(
        (xt_est.noise_b_rgb[0] / xt_est.noise_b_rgb[1] - TEST_WB_GAINS[0] * TEST_WB_GAINS[0]).abs()
            < TEST_WB_RATIO_TOL
    );

    let px_count = (TEST_SMALL_DNG_DIM * TEST_SMALL_DNG_DIM) as usize;
    let raw_le: Vec<u8> = std::iter::repeat_n(TEST_SMALL_SAMPLE, px_count)
        .flat_map(u16::to_le_bytes)
        .collect();
    let meta = SensorDngMetadata {
        black_levels: SensorBlackLevels::Scalar(0),
        as_shot_neutral: Some(TEST_AS_SHOT_NEUTRAL),
        acquisition: CaptureAcquisition {
            iso: Some(TEST_EXIF_ONLY_ISO),
            ..CaptureAcquisition::default()
        },
        compression: DngCompressionMode::ArchivalLossless,
        ..SensorDngMetadata::default()
    };
    let mut iso_only_xtrans = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut iso_only_xtrans,
        &raw_le,
        DngSize {
            width: TEST_SMALL_DNG_DIM,
            height: TEST_SMALL_DNG_DIM,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(cfa)),
            profile_tables: None,
        },
    )
    .expect("write EXIF-ISO-only X-Trans DNG");
    assert!(extract_optional_dng_noise_model(&iso_only_xtrans).is_some());
    assert!(DngNoiseModel::extract_explicit_dng_noise_profile_model(&iso_only_xtrans).is_none());
    assert!(DngNoiseModel::extract_pre_wb_explicit_dng_noise_ab(&iso_only_xtrans).is_none());
    let decoded_xt = decode_dng_xtrans_mosaic(&iso_only_xtrans)
        .expect("decode X-Trans")
        .expect("is X-Trans");
    assert!(decoded_xt.noise_model.is_none());

    let mut explicit_dng = Vec::new();
    write_mosaic_dng_with_profile_and_cfa(
        &mut explicit_dng,
        &raw_le,
        DngSize {
            width: TEST_SMALL_DNG_DIM,
            height: TEST_SMALL_DNG_DIM,
        },
        &meta,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration {
            noise_profile: Some(&[TEST_EXPLICIT_A, TEST_EXPLICIT_B]),
            ..SensorDngOpticalCalibration::default()
        },
        DngProfileAndCfaSpec {
            cfa_layout: Some(RawCfaLayout::XTrans(cfa)),
            profile_tables: None,
        },
    )
    .expect("write explicit 0xC761 X-Trans DNG");
    let pre_wb = DngNoiseModel::extract_pre_wb_explicit_dng_noise_ab(&explicit_dng)
        .expect("pre-WB explicit 0xC761");
    let explicit = DngNoiseModel::extract_explicit_dng_noise_profile_model(&explicit_dng)
        .expect("WB-scaled explicit 0xC761");
    assert!((pre_wb.0 - f64_to_f32(TEST_EXPLICIT_A)).abs() < TEST_WB_RATIO_TOL);
    assert!((explicit.noise_a_rgb[0] - pre_wb.0 * TEST_WB_GAINS[0]).abs() < TEST_WB_RATIO_TOL);
    let decoded_exp = decode_dng_xtrans_mosaic(&explicit_dng)
        .expect("decode explicit X-Trans")
        .expect("is X-Trans");
    assert_eq!(decoded_exp.noise_model, Some(explicit));
}
