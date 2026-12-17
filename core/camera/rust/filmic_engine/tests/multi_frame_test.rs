use filmic_engine::{
    alignment::calculate_alignment,
    api::{export_synthetic_raw_dng, merge_and_develop_burst_raw},
    capture::{error::CaptureErrorKind, transform::PixelSize},
    constants::RGBA_CHANNELS,
    pipeline::{
        RgbBuffer,
        cfa::{BayerCfa, CfaColor},
        multi_exposure::{
            BorderCoveragePolicy, EvCompensationMode, MultiExposureBlendMode, MultiExposureConfig,
            RegistrationMode, composite_raw_mosaics, composite_rgb_buffers,
        },
        negative::{RawMosaic, merge_mosaics_resampled},
        raw::merge_burst_frames,
    },
    recipe::FilmRecipe,
    scopes::{
        SyntheticScenePreset, encode_rgb_to_bmp, generate_synthetic_bayer_16bit_le,
        generate_synthetic_rgb_frame,
    },
};

const ALIGN_DIM: u32 = 256;
const ALIGN_FEATURE_POS: usize = 128;
const SHIFT_X: usize = 2;
const SHIFT_Y: usize = 3;
const EXPECTED_DX: i32 = 2;
const EXPECTED_DY: i32 = 3;
const BURST_DIM: u32 = 64;
const BURST_FEATURE_POS: usize = 32;
const BURST_MID_POS: usize = 16;
const BURST_END_POS: usize = 63;
const BASE_VAL: u8 = 128;
const PEAK_VAL: u8 = 255;
const FRAME1_VAL: u8 = 100;
const FRAME2_VAL: u8 = 200;
const EXPECTED_AVG_VAL: u8 = 150;
const GREEN_CH: usize = 1;
const ALPHA_CH: usize = 3;

const WIDE_W: u32 = 64;
const WIDE_H: u32 = 48;
const TELE_W: u32 = 48;
const TELE_H: u32 = 36;
const PORTRAIT_W: u32 = 36;
const PORTRAIT_H: u32 = 48;
const RAW_SAMPLE_A: u16 = 20_000;
const RAW_SAMPLE_B: u16 = 40_000;
const RAW_EXPECTED_AVG: u16 = 30_000;
const RGB_CHANNELS_COUNT: usize = 3;
const JPEG_QUALITY: u8 = 90;
const TEST_ISO: u32 = 100;
const TEST_SHUTTER_S: f32 = 1.0 / 125.0;
const TEST_FOCUS_M: f32 = 1.5;

#[test]
fn test_calculate_alignment_identity() {
    let mut frame = vec![BASE_VAL; (ALIGN_DIM * ALIGN_DIM) as usize * RGBA_CHANNELS];
    frame
        [(ALIGN_FEATURE_POS * ALIGN_DIM as usize + ALIGN_FEATURE_POS) * RGBA_CHANNELS + GREEN_CH] =
        PEAK_VAL;

    let offset = calculate_alignment(&frame, &frame, ALIGN_DIM, ALIGN_DIM);
    assert_eq!(offset.dx, 0);
    assert_eq!(offset.dy, 0);
}

#[test]
fn test_calculate_alignment_shift() {
    let mut frame1 = vec![BASE_VAL; (ALIGN_DIM * ALIGN_DIM) as usize * RGBA_CHANNELS];
    let mut frame2 = vec![BASE_VAL; (ALIGN_DIM * ALIGN_DIM) as usize * RGBA_CHANNELS];

    let fx = ALIGN_FEATURE_POS;
    let fy = ALIGN_FEATURE_POS;
    frame1[(fy * ALIGN_DIM as usize + fx) * RGBA_CHANNELS + GREEN_CH] = PEAK_VAL;
    frame2[((fy + SHIFT_Y) * ALIGN_DIM as usize + (fx + SHIFT_X)) * RGBA_CHANNELS + GREEN_CH] =
        PEAK_VAL;

    let offset = calculate_alignment(&frame1, &frame2, ALIGN_DIM, ALIGN_DIM);
    assert_eq!(offset.dx, EXPECTED_DX);
    assert_eq!(offset.dy, EXPECTED_DY);
}

#[test]
fn test_merge_burst_frames_averaging() {
    let mut frame1 = vec![FRAME1_VAL; (BURST_DIM * BURST_DIM) as usize * RGBA_CHANNELS];
    let mut frame2 = vec![FRAME2_VAL; (BURST_DIM * BURST_DIM) as usize * RGBA_CHANNELS];

    let feature_idx =
        (BURST_FEATURE_POS * BURST_DIM as usize + BURST_FEATURE_POS) * RGBA_CHANNELS + GREEN_CH;
    frame1[feature_idx] = PEAK_VAL;
    frame2[feature_idx] = PEAK_VAL;

    let burst = vec![frame1.as_slice(), frame2.as_slice()];
    let merged = merge_burst_frames(&burst, BURST_DIM, BURST_DIM)
        .unwrap()
        .into_owned();

    assert_eq!(merged[0], EXPECTED_AVG_VAL);
    assert_eq!(
        merged[GREEN_CH], EXPECTED_AVG_VAL,
        "second byte should also average to 150"
    );
    assert_eq!(
        merged[ALPHA_CH], EXPECTED_AVG_VAL,
        "alpha channel should average to 150"
    );

    let mid_idx = (BURST_MID_POS * BURST_DIM as usize + BURST_MID_POS) * RGBA_CHANNELS;
    assert_eq!(
        merged[mid_idx], EXPECTED_AVG_VAL,
        "mid-buffer pixel R should average to 150"
    );

    assert_eq!(
        merged[feature_idx], PEAK_VAL,
        "feature pixel green channel should be 255 (both frames have 255)"
    );

    let near_end = (BURST_END_POS * BURST_DIM as usize + BURST_END_POS) * RGBA_CHANNELS;
    assert_eq!(
        merged[near_end], EXPECTED_AVG_VAL,
        "near-end pixel should average to 150"
    );
}

fn make_channel_colored_mosaic(
    size: PixelSize,
    cfa: BayerCfa,
    r_val: u16,
    g_val: u16,
    b_val: u16,
) -> RawMosaic {
    let mut samples = Vec::with_capacity((size.width as usize) * (size.height as usize));
    for y in 0..size.height {
        for x in 0..size.width {
            let sample = match cfa.color_at(y, x) {
                CfaColor::Red => r_val,
                CfaColor::Green => g_val,
                CfaColor::Blue => b_val,
            };
            samples.push(sample);
        }
    }
    RawMosaic {
        size,
        cfa,
        samples,
        dng_noise: None,
        scene_linear: None,
    }
}

#[test]
fn test_composite_raw_mosaics_multi_resolution_and_cross_cfa() {
    let wide_size = PixelSize {
        width: WIDE_W,
        height: WIDE_H,
    };
    let tele_size = PixelSize {
        width: TELE_W,
        height: TELE_H,
    };
    let f1 = make_channel_colored_mosaic(
        wide_size,
        BayerCfa::Rggb,
        RAW_SAMPLE_A,
        RAW_SAMPLE_A,
        RAW_SAMPLE_A,
    );
    let f2 = make_channel_colored_mosaic(
        tele_size,
        BayerCfa::Bggr,
        RAW_SAMPLE_B,
        RAW_SAMPLE_B,
        RAW_SAMPLE_B,
    );
    let cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Average,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::PhaseLockedBayer,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let merged = composite_raw_mosaics(&[f1.clone(), f2.clone()], &cfg)
        .expect("multi-resolution cross-CFA composite_raw_mosaics must succeed");
    assert_eq!(merged.size, wide_size);
    assert_eq!(merged.cfa, BayerCfa::Rggb);
    assert_eq!(merged.samples[0], RAW_EXPECTED_AVG);

    let resampled_burst =
        merge_mosaics_resampled(vec![f1, f2]).expect("merge_mosaics_resampled must succeed");
    assert_eq!(resampled_burst.size, wide_size);
    assert_eq!(resampled_burst.cfa, BayerCfa::Rggb);
    assert_eq!(resampled_burst.samples[0], RAW_EXPECTED_AVG);

    let malformed = RawMosaic {
        size: wide_size,
        cfa: BayerCfa::Rggb,
        samples: vec![RAW_SAMPLE_A; 10],
        dng_noise: None,
        scene_linear: None,
    };
    let err = composite_raw_mosaics(&[malformed], &cfg).expect_err("malformed mosaic must fail");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}

#[test]
fn test_composite_rgb_buffers_multi_resolution_and_orientation() {
    let wide = RgbBuffer {
        width: WIDE_W,
        height: WIDE_H,
        pixels: vec![FRAME1_VAL; (WIDE_W as usize) * (WIDE_H as usize) * RGB_CHANNELS_COUNT],
    };
    let portrait = RgbBuffer {
        width: PORTRAIT_W,
        height: PORTRAIT_H,
        pixels: vec![
            FRAME2_VAL;
            (PORTRAIT_W as usize) * (PORTRAIT_H as usize) * RGB_CHANNELS_COUNT
        ],
    };
    let cfg = MultiExposureConfig {
        blend_mode: MultiExposureBlendMode::Average,
        ev_compensation: EvCompensationMode::None,
        registration: RegistrationMode::StandardRgb,
        border_policy: BorderCoveragePolicy::NormalizeByCoverage,
    };
    let composited = composite_rgb_buffers(&[wide, portrait], &cfg)
        .expect("multi-resolution composite_rgb_buffers must succeed");
    assert_eq!(composited.width, WIDE_W);
    assert_eq!(composited.height, WIDE_H);
    assert_eq!(composited.pixels[0], EXPECTED_AVG_VAL);

    let malformed = RgbBuffer {
        width: WIDE_W,
        height: WIDE_H,
        pixels: vec![FRAME1_VAL; 12],
    };
    let err = composite_rgb_buffers(&[malformed], &cfg).expect_err("malformed RGB must fail");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}

#[test]
fn test_merge_and_develop_burst_raw_multi_resolution_and_cross_format() {
    let recipe = FilmRecipe::default();
    let dng_wide = export_synthetic_raw_dng(
        SyntheticScenePreset::ColorCheckerStudio,
        WIDE_W,
        WIDE_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("wide DNG");
    let dng_tele = export_synthetic_raw_dng(
        SyntheticScenePreset::GoldenHourPortrait,
        TELE_W,
        TELE_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
    )
    .expect("tele DNG");

    // 1. Multi-resolution DNG + DNG (64x48 + 48x36)
    let dng_merged = merge_and_develop_burst_raw(
        vec![dng_wide.clone(), dng_tele],
        WIDE_W,
        WIDE_H,
        recipe.clone(),
        None,
        JPEG_QUALITY,
    )
    .expect("multi-resolution DNG burst must succeed");
    assert_eq!(dng_merged.width, WIDE_W);
    assert_eq!(dng_merged.height, WIDE_H);
    assert!(dng_merged.dng_bytes.is_some());

    // 2. Cross-format DNG (64x48) + BMP (36x48 portrait)
    let rgb_portrait = generate_synthetic_rgb_frame(
        SyntheticScenePreset::NeonNightStreet,
        PORTRAIT_W,
        PORTRAIT_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let bmp_portrait = encode_rgb_to_bmp(&rgb_portrait, PORTRAIT_W, PORTRAIT_H);
    let mixed_merged = merge_and_develop_burst_raw(
        vec![dng_wide, bmp_portrait],
        WIDE_W,
        WIDE_H,
        recipe.clone(),
        None,
        JPEG_QUALITY,
    )
    .expect("cross-format DNG + BMP burst must succeed");
    assert_eq!(mixed_merged.width, WIDE_W);
    assert_eq!(mixed_merged.height, WIDE_H);
    assert_ne!(mixed_merged.jpeg_bytes.len(), 0);

    // 3. Multi-resolution un-headered 16-bit LE Bayer slices (64x48 + 48x36)
    let raw_wide = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::ColorCheckerStudio,
        WIDE_W,
        WIDE_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let raw_tele = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::GoldenHourPortrait,
        TELE_W,
        TELE_H,
        TEST_ISO,
        TEST_SHUTTER_S,
        TEST_FOCUS_M,
        0.0,
    );
    let raw_merged = merge_and_develop_burst_raw(
        vec![raw_wide, raw_tele],
        WIDE_W,
        WIDE_H,
        recipe,
        None,
        JPEG_QUALITY,
    )
    .expect("multi-resolution raw 16-bit Bayer burst must succeed");
    assert_eq!(raw_merged.width, WIDE_W);
    assert_eq!(raw_merged.height, WIDE_H);
    assert!(raw_merged.dng_bytes.is_some());
}
