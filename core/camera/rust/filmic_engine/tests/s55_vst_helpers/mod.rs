//! Synthetic DNG + noisy chroma-blotch Bayer fixtures and assertions for Track S55.2 (`B2`, `B3`).

use std::f32::consts::TAU;

use filmic_engine::{
    FilmRecipe,
    api::develop_dng_bytes,
    capture::{develop::decode_raw_preview_plane, transform::PixelSize},
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS},
    cpu_reference::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode, cpu_denoise_vst_atrous,
        cpu_grade_scene_rec2020_plane_owned_with_noise_reference,
    },
    pipeline::{
        dng::{
            CaptureAcquisition, DngCompressionMode, SensorDngMetadata, Srational, Urational,
            sensor_dng::{
                PostRawExposureMetadata, SensorDngOpticalCalibration,
                write_mosaic_dng_with_calibration,
            },
        },
        dng_opcode::{DngNoiseModel, resolve_dng_noise_model},
    },
};

use super::{DNG_PREVIEW_CACHE_LOCK, max_u8_abs_diff, next_standard_normal};

fn luma_px(rgb: [f32; RGB_CHANNELS]) -> f32 {
    LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2]
}

pub fn build_calibrated_test_dng(
    raw_16_le: &[u8],
    (width, height): (u32, u32),
    iso: i32,
    baseline_exposure_ev: Option<f32>,
) -> Vec<u8> {
    const CM_D65: [f32; 9] = [
        1.124, -0.481, -0.092, -0.311, 1.132, 0.201, -0.038, 0.132, 0.549,
    ];
    const CM_A: [f32; 9] = [
        1.302, -0.621, -0.118, -0.352, 1.168, 0.208, -0.049, 0.154, 0.618,
    ];
    let iso_u32 = u32::try_from(iso.max(100)).expect("positive ISO");
    let nominal_noise = DngNoiseModel::from_iso(iso_u32);
    let (na, nb) = (
        f64::from(nominal_noise.noise_a),
        f64::from(nominal_noise.noise_b),
    );
    let noise_pairs = [na, nb, na, nb, na, nb];
    let meta = SensorDngMetadata {
        acquisition: CaptureAcquisition::from_camera_values(0, 10_000_000, iso, 1.8, 6.9, 0.0),
        color_matrix_1: Some(CM_A.map(Srational::from_f32)),
        color_matrix_2: Some(CM_D65.map(Srational::from_f32)),
        calibration_illuminant_1: Some(17),
        calibration_illuminant_2: Some(21),
        as_shot_neutral: Some([Urational::from_f32(1.0); 3]),
        compression: DngCompressionMode::FastCaptureStaging,
        ..SensorDngMetadata::default()
    };
    let post_raw = PostRawExposureMetadata {
        recommended_exposure_index: Some(iso_u32),
        baseline_exposure_ev,
    };
    let optical = SensorDngOpticalCalibration {
        noise_profile: Some(&noise_pairs),
        ..SensorDngOpticalCalibration::default()
    };
    let mut out = Vec::new();
    write_mosaic_dng_with_calibration(
        &mut out,
        raw_16_le,
        PixelSize { width, height },
        &meta,
        post_raw,
        optical,
    )
    .expect("write calibrated test DNG");
    out
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded [0, 65535] synthetic noisy RGGB test frame"
)]
pub fn build_noisy_chroma_blotch_rggb_le(width: u32, height: u32, signal_scale: f32) -> Vec<u8> {
    let mut rng = 0xB2B3_2026_5502_CAFE_u64;
    let mut out = Vec::with_capacity((width * height * 2) as usize);
    for y in 0..height {
        for x in 0..width {
            let blotch = 0.075 * (TAU * (x as f32) / 20.0).sin() * (TAU * (y as f32) / 20.0).cos()
                + 0.045 * next_standard_normal(&mut rng);
            let base = if (x >= width / 2) ^ (y >= height / 2) {
                0.28_f32
            } else {
                0.14_f32
            };
            let ch_val = match (y & 1, x & 1) {
                (0, 0) => base + blotch,
                (1, 1) => base - blotch,
                _ => base + 0.015 * next_standard_normal(&mut rng),
            };
            let sample = ((ch_val * signal_scale).clamp(0.0, 1.0) * 65_535.0).round() as u16;
            out.extend_from_slice(&sample.to_le_bytes());
        }
    }
    out
}

pub fn decode_bmp_rgb8(bmp_bytes: &[u8]) -> Vec<u8> {
    image::load_from_memory(bmp_bytes)
        .expect("BMP")
        .into_rgb8()
        .into_raw()
}

pub fn decode_bmp_chroma_rms(bmp_bytes: &[u8], width: u32, height: u32) -> f64 {
    let rgb = decode_bmp_rgb8(bmp_bytes);
    let (mut sum_sq, mut count) = (0.0_f64, 0_u32);
    for y in 8..(height - 8) {
        for x in 8..(width - 8) {
            let i = ((y * width + x) * 3) as usize;
            let px = [rgb[i], rgb[i + 1], rgb[i + 2]].map(|v| f32::from(v) / 255.0);
            let yl = luma_px(px);
            sum_sq += f64::from(px[0] - yl).powi(2) + f64::from(px[2] - yl).powi(2);
            count += 1;
        }
    }
    (sum_sq / f64::from(count.max(1))).sqrt()
}

pub fn assert_b3_dng_preview_and_post_gain_parity(recipe: &FilmRecipe) {
    const GAIN_2EV: f32 = 4.0;
    const W: u32 = 96;
    const H: u32 = 72;
    let _cache_guard = DNG_PREVIEW_CACHE_LOCK.lock().expect("preview cache lock");
    let dng_down = build_calibrated_test_dng(
        &build_noisy_chroma_blotch_rggb_le(320, 240, 0.25),
        (320, 240),
        6_400,
        Some(2.0),
    );
    let raw_nm = resolve_dng_noise_model(&dng_down, 6_400);
    let dec_prev = decode_raw_preview_plane(&dng_down, recipe, 160).expect("downscaled +2EV");
    let exp_nm = raw_nm
        .with_linear_gain(GAIN_2EV)
        .with_area_downscale((320, 240), (dec_prev.size.width, dec_prev.size.height));
    assert_eq!(
        dec_prev.dng_noise,
        Some(exp_nm),
        "B3: propagated preview DngNoiseModel"
    );

    let dng_1x = build_calibrated_test_dng(
        &build_noisy_chroma_blotch_rggb_le(W, H, 0.25),
        (W, H),
        6_400,
        Some(2.0),
    );
    let dec_1x = decode_raw_preview_plane(&dng_1x, recipe, 1_280).expect("1:1 +2EV");
    let pre_plane: Vec<[f32; 3]> = dec_1x
        .plane
        .iter()
        .map(|px| px.map(|v| v / GAIN_2EV))
        .collect();
    let cfg_pre = WaveletDenoiseConfig::from_recipe_and_noise(
        recipe,
        Some(raw_nm),
        None,
        WaveletScaleMode::Preview3Scale,
    );
    let pre_4x: Vec<[f32; 3]> = cpu_denoise_vst_atrous(&pre_plane, W, H, &cfg_pre)
        .into_iter()
        .map(|px| px.map(|v| v * GAIN_2EV))
        .collect();
    let off_rec = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..recipe.clone()
    };
    let expected = cpu_grade_scene_rec2020_plane_owned_with_noise_reference(
        pre_4x,
        W,
        H,
        &off_rec,
        None,
        dec_1x.dng_noise,
    );
    let live = develop_dng_bytes(dng_1x, recipe.clone(), None, 1).expect("live +2EV");
    let (ev2_lsb, _) = max_u8_abs_diff(&decode_bmp_rgb8(&live.preview_bmp_bytes), &expected);
    assert!(
        ev2_lsb <= 1,
        "B3: +2.0 EV live preview vs pre-gain VST diff {ev2_lsb} > 1 LSB"
    );
}
