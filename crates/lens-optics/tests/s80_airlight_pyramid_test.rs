//! Behavioral and numerical parity tests for `S80.1.3` pyramid-accelerated `DarkChannelGuided`
//! airlight estimation (`AIRLIGHT_PYRAMID_MAX_EDGE = 512`, `wide::f32x8` + `rayon`).

use lens_optics::{
    AIRLIGHT_MAX_CHANNEL, AIRLIGHT_MIN_CHANNEL, AIRLIGHT_PYRAMID_MAX_EDGE,
    DEFAULT_GUIDED_PATCH_RADIUS, LensOpticsError, estimate_guided_dehaze_airlight,
};

const RGB_CHANNELS: usize = 3;
const MAX_PYRAMID_AIRLIGHT_ERR: f32 = 1.0e-3;
const BOUND_CLAMP_EPSILON: f32 = 1.0e-6;
const RIPPLE_PERIOD: usize = 17;
const RIPPLE_DIVISOR: f32 = 16.0;
const RIPPLE_SCALE: f32 = 0.03;
const SKY_AIRLIGHT_RGB: [f32; RGB_CHANNELS] = [0.76, 0.84, 0.94];
const FOREGROUND_BASE_RGB: [f32; RGB_CHANNELS] = [0.06, 0.11, 0.08];

fn usize_to_f32_exact(val: usize) -> f32 {
    f32::from(u16::try_from(val).expect("test dimensions fit in u16"))
}

fn build_hazy_sky_scene(
    width: usize,
    height: usize,
    sky_rgb: [f32; RGB_CHANNELS],
) -> Vec<[f32; 3]> {
    let sky_rows = height / 4;
    let mut pixels = Vec::with_capacity(width * height);
    for y in 0..height {
        for x in 0..width {
            if y < sky_rows {
                pixels.push(sky_rgb);
            } else {
                let tx = usize_to_f32_exact(x) / usize_to_f32_exact(width.max(1));
                let ty = usize_to_f32_exact(y - sky_rows)
                    / usize_to_f32_exact((height - sky_rows).max(1));
                let ripple =
                    RIPPLE_SCALE * (usize_to_f32_exact(x % RIPPLE_PERIOD) / RIPPLE_DIVISOR);
                let transmission = (0.35 + 0.55 * ty).clamp(0.1, 1.0);
                let radiance = [
                    FOREGROUND_BASE_RGB[0] + 0.20 * tx + ripple,
                    FOREGROUND_BASE_RGB[1] + 0.16 * (1.0 - tx) + ripple,
                    FOREGROUND_BASE_RGB[2] + 0.14 * ty,
                ];
                pixels.push(std::array::from_fn(|c| {
                    radiance[c] * transmission + sky_rgb[c] * (1.0 - transmission)
                }));
            }
        }
    }
    pixels
}

#[test]
fn pyramid_airlight_recovers_sky_within_1e3_for_large_even_and_odd_frames() {
    assert_eq!(AIRLIGHT_PYRAMID_MAX_EDGE, 512);
    for (width, height) in [(1200_usize, 800_usize), (1029_usize, 643_usize)] {
        let scene = build_hazy_sky_scene(width, height, SKY_AIRLIGHT_RGB);
        let est =
            estimate_guided_dehaze_airlight(&scene, width, height, DEFAULT_GUIDED_PATCH_RADIUS)
                .expect("estimate pyramid airlight");
        for ch in 0..RGB_CHANNELS {
            let err = (est[ch] - SKY_AIRLIGHT_RGB[ch]).abs();
            assert!(
                err < MAX_PYRAMID_AIRLIGHT_ERR,
                "{width}x{height} channel {ch}: got {}, expected {}, err={err:.6}",
                est[ch],
                SKY_AIRLIGHT_RGB[ch]
            );
        }
    }
}

#[test]
fn pyramid_airlight_matches_small_fullres_exact_reference_on_scaled_scene() {
    let small_w = 512_usize;
    let small_h = 384_usize;
    let large_w = 1024_usize;
    let large_h = 768_usize;
    let small = build_hazy_sky_scene(small_w, small_h, SKY_AIRLIGHT_RGB);
    let large = build_hazy_sky_scene(large_w, large_h, SKY_AIRLIGHT_RGB);
    let est_small =
        estimate_guided_dehaze_airlight(&small, small_w, small_h, DEFAULT_GUIDED_PATCH_RADIUS)
            .expect("small full-res airlight");
    let est_large =
        estimate_guided_dehaze_airlight(&large, large_w, large_h, DEFAULT_GUIDED_PATCH_RADIUS * 2)
            .expect("large pyramid airlight");
    for ch in 0..RGB_CHANNELS {
        assert!(
            (est_small[ch] - est_large[ch]).abs() < MAX_PYRAMID_AIRLIGHT_ERR,
            "channel {ch}: small={} vs large={}",
            est_small[ch],
            est_large[ch]
        );
    }
}

#[test]
fn pyramid_airlight_sanitizes_non_finite_negative_black_and_extreme_hdr_pixels() {
    let (width, height) = (773_usize, 521_usize);
    let mut poisoned = vec![[0.0_f32; RGB_CHANNELS]; width * height];
    poisoned[0] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    poisoned[17] = [-5.0, -0.25, f32::NAN];
    poisoned[width * height - 1] = [f32::INFINITY, 100.0, f32::NAN];
    let dark_est =
        estimate_guided_dehaze_airlight(&poisoned, width, height, DEFAULT_GUIDED_PATCH_RADIUS)
            .expect("dark/poisoned pyramid airlight");
    for (ch, &channel_val) in dark_est.iter().enumerate() {
        assert!(channel_val.is_finite());
        assert!(
            (AIRLIGHT_MIN_CHANNEL..=AIRLIGHT_MAX_CHANNEL).contains(&channel_val),
            "channel {ch} out of clamp bounds: {channel_val}"
        );
        assert!(
            (channel_val - AIRLIGHT_MIN_CHANNEL).abs() < BOUND_CLAMP_EPSILON,
            "all-black frame should clamp to AIRLIGHT_MIN_CHANNEL, got {channel_val}"
        );
    }

    let hdr_val = [12.0_f32, 9.5, 8.0];
    let hdr_frame = vec![hdr_val; width * height];
    let hdr_est =
        estimate_guided_dehaze_airlight(&hdr_frame, width, height, DEFAULT_GUIDED_PATCH_RADIUS)
            .expect("HDR pyramid airlight");
    for (ch, &channel_val) in hdr_est.iter().enumerate() {
        assert!((channel_val - hdr_val[ch]).abs() < MAX_PYRAMID_AIRLIGHT_ERR);
    }

    let bright = vec![[2.5e4_f32, 1.8e4, 1.2e4]; width * height];
    let bright_est =
        estimate_guided_dehaze_airlight(&bright, width, height, DEFAULT_GUIDED_PATCH_RADIUS)
            .expect("extreme HDR ceiling clamp pyramid airlight");
    for &channel_val in &bright_est {
        assert!(channel_val.is_finite());
        assert!((channel_val - AIRLIGHT_MAX_CHANNEL).abs() < BOUND_CLAMP_EPSILON);
    }
}

#[test]
fn pyramid_airlight_rejects_zero_and_mismatched_dimensions() {
    let empty: Vec<[f32; 3]> = Vec::new();
    assert!(matches!(
        estimate_guided_dehaze_airlight(&empty, 0, 600, DEFAULT_GUIDED_PATCH_RADIUS),
        Err(LensOpticsError::InvalidDimensions { .. })
    ));
    assert!(matches!(
        estimate_guided_dehaze_airlight(&empty, 600, 0, DEFAULT_GUIDED_PATCH_RADIUS),
        Err(LensOpticsError::InvalidDimensions { .. })
    ));
    let short = vec![[0.5_f32; 3]; 100];
    assert!(matches!(
        estimate_guided_dehaze_airlight(&short, 600, 600, DEFAULT_GUIDED_PATCH_RADIUS),
        Err(LensOpticsError::InvalidDimensions { .. })
    ));
}
