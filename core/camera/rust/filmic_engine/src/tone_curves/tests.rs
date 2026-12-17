// Tests for the scalar tone references and their parity with the RAW branch of
// `film_grade_image.tmpl.wgsl`.

use super::*;
use crate::{
    constants::{BYTES_PER_U16, LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, TONEMAP_MODE_AGX},
    presets::{FilmStockId, get_preset_lut_33, preset_for_stock},
};

/// Scene-linear reflectance of mid-grey.
const MID_GREY_LINEAR: f32 = 0.18;
/// Exposure offsets (stops around mid-grey) of the probe ramp; the last patch is diffuse white.
const RAMP_STOPS: [i32; 9] = [-6, -5, -4, -3, -2, -1, 0, 1, 2];
/// Number of ramp patches including the white patch.
const PATCH_COUNT: usize = RAMP_STOPS.len() + 1;
/// Width of one flat ramp patch in pixels (wide enough that spatial kernels never see an edge
/// from the centre column).
const PATCH_WIDTH: usize = 48;
/// Height of the probe mosaic in pixels (even, for the RGGB cell).
const RAMP_HEIGHT: usize = 16;
/// Width of the probe mosaic in pixels.
const RAMP_WIDTH: usize = PATCH_WIDTH * PATCH_COUNT;
/// Display band that mid-grey must land in after the bare `AgX` transform.
const AGX_MID_GREY_BAND: (f32, f32) = (0.45, 0.55);
/// Largest 8-bit difference tolerated between the GPU output and the scalar reference (dither
/// adds up to ±1 LSB, float ordering another).
const MAX_PARITY_DIFF: u8 = 2;
/// Highest 8-bit value still considered "black" by the shadow-detail assertions.
const BLACK_CEILING: u8 = 4;
/// Lowest 8-bit mid-grey luma accepted for any built-in preset.
const PRESET_MID_GREY_MIN: u8 = 60;
/// Highest 8-bit mid-grey luma accepted for any built-in preset.
const PRESET_MID_GREY_MAX: u8 = 200;
/// Lowest 8-bit luma accepted for the diffuse-white patch of any built-in preset.
const PRESET_WHITE_MIN: u8 = 185;
/// Contrast of the parity recipe (Chrome 64 strength).
const PARITY_CONTRAST: f32 = 1.16;
/// HDR contrast of the parity recipe.
const PARITY_HDR_INTENSITY: f32 = 0.25;
/// Shadow lift of the parity recipe.
const PARITY_SHADOW_LIFT: f32 = 0.05;
/// Highlight roll-off of the parity recipe.
const PARITY_HIGHLIGHT_ROLLOFF: f32 = 0.2;
/// Master-curve midpoint of the parity recipe.
const PARITY_CURVES_MIDPOINT: f32 = 0.56;
/// Tolerance for the ACES / Reinhard scalar spot checks.
const SCALAR_TOLERANCE: f32 = 1e-5;
/// Exact `f32` machine epsilon tolerance for closed-form identity and endpoint assertions.
const EXACT_F32_EPSILON: f32 = f32::EPSILON;

fn f32_to_u8_clamped(value: f32) -> u8 {
    let clamped = value.clamp(0.0, f32::from(u8::MAX));
    (0_u8..=u8::MAX)
        .rfind(|&candidate| f32::from(candidate) <= clamped)
        .unwrap_or(0)
}

fn unit_f32_to_u16_rounded(linear: f32) -> u16 {
    let target = (linear.clamp(0.0, 1.0) * f32::from(u16::MAX)).round();
    let mut lo: u32 = 0;
    let mut hi: u32 = u32::from(u16::MAX);
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let mid_u16 = u16::try_from(mid).unwrap_or(u16::MAX);
        if f32::from(mid_u16) <= target {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    u16::try_from(lo).unwrap_or(u16::MAX)
}

/// Scene-linear value of every ramp patch (mid-grey offsets, then white).
fn ramp_linear() -> Vec<f32> {
    RAMP_STOPS
        .iter()
        .map(|&stop| MID_GREY_LINEAR * 2.0_f32.powi(stop))
        .chain(std::iter::once(1.0))
        .collect()
}

/// Flat-patch RGGB mosaic of the ramp as 16-bit little-endian bytes.
fn ramp_mosaic_le() -> Vec<u8> {
    let patch_samples: Vec<u16> = ramp_linear()
        .into_iter()
        .map(unit_f32_to_u16_rounded)
        .collect();
    let mut bytes = Vec::with_capacity(RAMP_WIDTH * RAMP_HEIGHT * BYTES_PER_U16);
    for _row in 0..RAMP_HEIGHT {
        for x in 0..RAMP_WIDTH {
            let sample = patch_samples[x / PATCH_WIDTH];
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    bytes
}

/// Centre pixel of every patch of a graded RGB8 ramp.
fn patch_centres(rgb: &[u8]) -> Vec<[u8; RGB_CHANNELS]> {
    let row = RAMP_HEIGHT / 2;
    (0..PATCH_COUNT)
        .map(|patch| {
            let x = patch * PATCH_WIDTH + PATCH_WIDTH / 2;
            let index = (row * RAMP_WIDTH + x) * RGB_CHANNELS;
            [rgb[index], rgb[index + 1], rgb[index + 2]]
        })
        .collect()
}

fn luma_u8(pixel: [u8; RGB_CHANNELS]) -> u8 {
    let luma =
        LUMA_R * f32::from(pixel[0]) + LUMA_G * f32::from(pixel[1]) + LUMA_B * f32::from(pixel[2]);
    f32_to_u8_clamped(luma.round())
}

/// 8-bit quantisation used by the GPU readback (`write_srgb8_rgb`).
fn quantize(display: f32) -> u8 {
    f32_to_u8_clamped(display.clamp(0.0, 1.0) * f32::from(u8::MAX))
}

fn parity_recipe(tonemap_mode: i32) -> FilmRecipe {
    FilmRecipe {
        contrast: PARITY_CONTRAST,
        hdr_intensity: PARITY_HDR_INTENSITY,
        shadow_lift: PARITY_SHADOW_LIFT,
        highlight_rolloff: PARITY_HIGHLIGHT_ROLLOFF,
        curves_midpoint: PARITY_CURVES_MIDPOINT,
        tonemap_mode: crate::recipe::TonemapMode::from_code(tonemap_mode),
        ..FilmRecipe::default()
    }
    .for_raw_input()
}

#[test]
fn agx_puts_mid_grey_near_display_mid_grey_and_is_monotonic() {
    let mid = agx_tonemap_scalar(MID_GREY_LINEAR);
    assert!(
        (AGX_MID_GREY_BAND.0..=AGX_MID_GREY_BAND.1).contains(&mid),
        "AgX(0.18) = {mid}"
    );
    let ramp = ramp_linear();
    for pair in ramp.windows(2) {
        assert!(
            agx_tonemap_scalar(pair[1]) >= agx_tonemap_scalar(pair[0]),
            "AgX must be monotonic: {pair:?}"
        );
    }
    assert!(agx_tonemap_scalar(0.0) <= 0.0, "black stays black");
    let diffuse_white = agx_tonemap_scalar(1.0);
    let hdr_peak = agx_tonemap_scalar(16.0);
    let super_peak = agx_tonemap_scalar(64.0);
    assert!(
        diffuse_white >= 0.82 && hdr_peak >= 0.96 && super_peak > hdr_peak && super_peak < 1.0,
        "AgX shoulder must stay luminous and monotonic: w(1.0)={diffuse_white:.4}, w(16.0)={hdr_peak:.4}, w(64.0)={super_peak:.4}"
    );
}

#[test]
fn aces_and_reinhard_scalars_match_their_closed_forms() {
    let reinhard_1 = reinhard_tonemap_scalar(1.0);
    let expected_reinhard_1 = f32::midpoint(1.0, REINHARD_INV_WHITE_POINT_SQ);
    assert!(
        (reinhard_1 - expected_reinhard_1).abs() <= SCALAR_TOLERANCE,
        "Extended Reinhard(1) = {reinhard_1}, expected {expected_reinhard_1}"
    );
    let reinhard_white = reinhard_tonemap_scalar(REINHARD_EXTENDED_WHITE_POINT);
    assert!(
        (reinhard_white - 1.0).abs() <= SCALAR_TOLERANCE,
        "Extended Reinhard(L_w={REINHARD_EXTENDED_WHITE_POINT}) = {reinhard_white}, expected 1.0"
    );
    let colored_in = [0.8_f32, 0.4, 0.2];
    let colored_out = reinhard_tonemap_rgb(colored_in);
    assert!(
        (colored_out[0] / colored_out[1] - 2.0).abs() <= SCALAR_TOLERANCE
            && (colored_out[1] / colored_out[2] - 2.0).abs() <= SCALAR_TOLERANCE,
        "Luminance Reinhard must preserve exact RGB hue ratios: {colored_out:?}"
    );
    let [num_slope, num_offset, den_slope, den_offset, den_bias] = ACES_FIT_COEFFICIENTS;
    let expected = (num_slope + num_offset) / (den_slope + den_offset + den_bias);
    let aces = aces_tonemap_scalar(1.0);
    assert!(
        (aces - expected).abs() <= SCALAR_TOLERANCE,
        "ACES(1) = {aces}"
    );
    assert!((tonemap_scalar(1.0, TONEMAP_MODE_ACES) - aces).abs() <= SCALAR_TOLERANCE);
    assert!((tonemap_scalar(1.0, TONEMAP_MODE_REINHARD) - reinhard_1).abs() <= SCALAR_TOLERANCE);
    assert!(
        (tonemap_scalar(1.0, TONEMAP_MODE_AGX) - agx_tonemap_scalar(1.0)).abs() <= SCALAR_TOLERANCE
    );
}

#[test]
fn raw_tone_reference_keeps_shadow_detail_for_contrasty_presets() {
    let recipe = preset_for_stock(FilmStockId::Chrome64).recipe;
    let ramp = ramp_linear();
    let graded: Vec<u8> = ramp
        .iter()
        .map(|&linear| quantize(raw_tone_reference_scalar(linear, &recipe)))
        .collect();
    for pair in graded.windows(2) {
        assert!(
            pair[1] >= pair[0],
            "RAW tone chain must be monotonic: {graded:?}"
        );
    }
    let two_under = graded[RAMP_STOPS
        .iter()
        .position(|&s| s == -2)
        .expect("ramp has -2 EV")];
    assert!(
        two_under > BLACK_CEILING,
        "-2 EV must keep shadow detail, got {two_under} ({graded:?})"
    );
    let mid = graded[RAMP_STOPS
        .iter()
        .position(|&s| s == 0)
        .expect("ramp has 0 EV")];
    assert!(
        (PRESET_MID_GREY_MIN..=PRESET_MID_GREY_MAX).contains(&mid),
        "mid-grey landed at {mid} ({graded:?})"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gpu_raw_tone_chain_matches_scalar_reference() {
    let Ok((pipeline, backend)) = crate::pipeline::grading::get_or_init_compute_pipeline() else {
        return;
    };
    let mosaic = ramp_mosaic_le();
    let width = u32::try_from(RAMP_WIDTH).expect("fits");
    let height = u32::try_from(RAMP_HEIGHT).expect("fits");
    for tonemap_mode in [
        TONEMAP_MODE_AGX,
        TONEMAP_MODE_ACES,
        TONEMAP_MODE_REINHARD,
        TONEMAP_MODE_SIGMOID,
    ] {
        let recipe = parity_recipe(tonemap_mode);
        let graded = pipeline
            .process(&mosaic, width, height, &recipe, None)
            .expect("GPU RAW development of the flat ramp must succeed");
        for (linear, pixel) in ramp_linear().into_iter().zip(patch_centres(&graded)) {
            let expected = quantize(raw_tone_reference_scalar(linear, &recipe));
            for (channel, &value) in pixel.iter().enumerate() {
                assert!(
                    value.abs_diff(expected) <= MAX_PARITY_DIFF,
                    "{backend} tonemap {tonemap_mode} linear {linear}: channel {channel} gpu={value} cpu={expected}"
                );
            }
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn gpu_presets_develop_a_neutral_ramp_monotonically_with_visible_mid_grey() {
    let Ok((pipeline, backend)) = crate::pipeline::grading::get_or_init_compute_pipeline() else {
        return;
    };
    let mosaic = ramp_mosaic_le();
    let width = u32::try_from(RAMP_WIDTH).expect("fits");
    let height = u32::try_from(RAMP_HEIGHT).expect("fits");
    let mid_index = RAMP_STOPS
        .iter()
        .position(|&s| s == 0)
        .expect("ramp has 0 EV");
    for &stock in FilmStockId::all() {
        let mut recipe = preset_for_stock(stock).recipe.for_raw_input();
        recipe.grain_amount = 0.0;
        recipe.vignette_amount = 0.0;
        recipe.light_leak_intensity = 0.0;
        let lut = get_preset_lut_33(stock);
        let graded = pipeline
            .process(
                &mosaic,
                width,
                height,
                &recipe,
                lut.as_deref().map(Vec::as_slice),
            )
            .expect("GPU RAW development with a preset must succeed");
        let lumas: Vec<u8> = patch_centres(&graded).into_iter().map(luma_u8).collect();
        for pair in lumas.windows(2) {
            assert!(
                pair[1].saturating_add(1) >= pair[0],
                "{backend} {stock:?}: ramp luma must not decrease: {lumas:?}"
            );
        }
        assert!(
            (PRESET_MID_GREY_MIN..=PRESET_MID_GREY_MAX).contains(&lumas[mid_index]),
            "{backend} {stock:?}: mid-grey luma {} outside the visible band ({lumas:?})",
            lumas[mid_index]
        );
        let white = lumas[PATCH_COUNT - 1];
        assert!(
            white >= PRESET_WHITE_MIN,
            "{backend} {stock:?}: diffuse white luma {white} too dark ({lumas:?})"
        );
    }
}

#[test]
fn agx_inverse_and_display_round_trip_monotonically() {
    const ROUND_TRIP_TOLERANCE: f32 = 0.025;
    const STEPS: u16 = 20;
    let mut prev_linear = 0.0_f32;
    let mut prev_display = 0.0_f32;
    for i in 0..=STEPS {
        let perceptual = f32::from(i) / f32::from(STEPS);
        let linear = agx_inverse_tonemap_scalar(perceptual);
        let display = agx_display_from_linear_scalar(linear);
        assert!(
            linear >= prev_linear,
            "agx_inverse_tonemap_scalar must be monotonic at {perceptual}: {linear} < {prev_linear}"
        );
        assert!(
            display >= prev_display,
            "agx_display_from_linear_scalar must be monotonic at {perceptual}: {display} < {prev_display}"
        );
        assert!(
            (display - perceptual).abs() <= ROUND_TRIP_TOLERANCE,
            "round-trip at {perceptual} drifted: linear={linear}, display={display}"
        );
        prev_linear = linear;
        prev_display = display;
    }
}

#[test]
fn tone_curve_endpoints_and_neutral_s_curve_identity_within_epsilon() {
    assert!((reinhard_tonemap_scalar(0.0) - 0.0).abs() <= EXACT_F32_EPSILON);
    assert!((aces_tonemap_scalar(0.0) - 0.0).abs() <= EXACT_F32_EPSILON);
    assert!((agx_inverse_tonemap_scalar(0.0) - 0.0).abs() <= EXACT_F32_EPSILON);
    assert!((agx_display_from_linear_scalar(0.0) - 0.0).abs() <= EXACT_F32_EPSILON);
    assert!(
        (apply_s_curve_scalar(MID_GREY_LINEAR, S_CURVE_NEUTRAL_MIDPOINT) - MID_GREY_LINEAR).abs()
            <= EXACT_F32_EPSILON
    );
    assert!((smoothstep_scalar(0.0, 1.0, 0.5) - 0.5).abs() <= EXACT_F32_EPSILON);
}

#[test]
fn low_contrast_anchors_true_black_stays_monotonic_and_matches_gpu_raw_chain() {
    const LOW_CONTRAST_VALUES: [f32; 3] = [0.70, 0.91, 0.96];
    const MAX_TRUE_BLACK_LIFT: f32 = 0.005;
    const DARK_DOORMAT_DISPLAY: f32 = 12.0 / 255.0;
    const MAX_DARK_DOORMAT_LIFTED: f32 = 20.0 / 255.0;
    const MONOTONIC_STEPS: u16 = 256;

    for contrast in LOW_CONTRAST_VALUES {
        let recipe = FilmRecipe {
            contrast,
            shadow_lift: 0.0,
            ..FilmRecipe::default()
        };
        let black = apply_display_adjustments_scalar(0.0, &recipe);
        assert!(
            black <= MAX_TRUE_BLACK_LIFT,
            "contrast={contrast} lifted pure black to {black}"
        );
        let doormat = apply_display_adjustments_scalar(DARK_DOORMAT_DISPLAY, &recipe);
        assert!(
            doormat <= MAX_DARK_DOORMAT_LIFTED,
            "contrast={contrast} lifted dark doormat to {doormat}"
        );
        let white = apply_display_adjustments_scalar(1.0, &recipe);
        assert!(
            white >= 1.0 - MAX_TRUE_BLACK_LIFT,
            "contrast={contrast} pulled pure white down to {white}"
        );

        let mut prev = -1.0_f32;
        for step in 0..=MONOTONIC_STEPS {
            let x = f32::from(step) / f32::from(MONOTONIC_STEPS);
            let y = apply_display_adjustments_scalar(x, &recipe);
            assert!(
                y >= prev,
                "contrast={contrast} non-monotonic at x={x}: {y} < {prev}"
            );
            prev = y;
        }
    }

    let neg_hdr_recipe = FilmRecipe {
        hdr_intensity: -0.5,
        ..FilmRecipe::default()
    };
    assert!(
        apply_hdr_contrast_scalar(0.0, &neg_hdr_recipe) <= MAX_TRUE_BLACK_LIFT,
        "negative hdr_intensity must not lift pure black"
    );

    #[cfg(not(target_arch = "wasm32"))]
    if let Ok((pipeline, backend)) = crate::pipeline::grading::get_or_init_compute_pipeline() {
        let mosaic = ramp_mosaic_le();
        let width = u32::try_from(RAMP_WIDTH).expect("fits");
        let height = u32::try_from(RAMP_HEIGHT).expect("fits");
        let low_contrast_raw = FilmRecipe {
            contrast: 0.72,
            hdr_intensity: -0.25,
            shadow_lift: 0.0,
            ..FilmRecipe::default()
        }
        .for_raw_input();
        let graded = pipeline
            .process(&mosaic, width, height, &low_contrast_raw, None)
            .expect("GPU RAW low-contrast ramp must succeed");
        for (linear, pixel) in ramp_linear().into_iter().zip(patch_centres(&graded)) {
            let expected = quantize(raw_tone_reference_scalar(linear, &low_contrast_raw));
            for (channel, &value) in pixel.iter().enumerate() {
                assert!(
                    value.abs_diff(expected) <= MAX_PARITY_DIFF,
                    "{backend} low-contrast linear {linear}: ch {channel} gpu={value} cpu={expected}"
                );
            }
        }
    }
}
