//! Shared synthetic scene generators, parity metrics, and exhaustive `FilmRecipe` interpolation
//! fixtures for Track `S79.6b` (`s79_6_gpu_arena_f16_and_keyframes_test`).

use std::f32::consts::TAU;

use filmic_engine::{
    constants::{COLOR_MATRIX_LEN, RGB_CHANNELS},
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        grading::shared_compute_device,
        raw::{LateralCaPolynomial, XTransCfaPattern},
    },
    recipe::{ColorBalanceThreeWay, FilmRecipe, sanitize_recipe},
};

pub const TEST_CAM_TO_REC2020: [[f32; RGB_CHANNELS]; RGB_CHANNELS] = [
    [1.16, -0.12, -0.04],
    [-0.07, 1.11, -0.04],
    [-0.02, -0.09, 1.11],
];
pub const BASELINE_EV_GAIN: f32 = 1.15;
pub const TEST_ISO_STANDARD: u32 = 400;
pub const TEST_ISO_HIGH: u32 = 1_600;

const PRNG_MULT: u64 = 6_364_136_223_846_793_005;
const PRNG_INC: u64 = 1_442_695_040_888_963_407;
const PRNG_SHIFT: u32 = 40;
const PRNG_INV_SCALE: f32 = 1.0 / 16_777_216.0;
const BAYER_SEED: u64 = 0x5796_BA7E_1234_CAFE;
const XTRANS_SEED: u64 = 0x5796_7A45_9876_BEEF;

const BAYER_NOISE_AMP: f32 = 0.012;
const XTRANS_NOISE_AMP: f32 = 0.008;
const SPECULAR_BOOST: f32 = 2.15;
const SPECULAR_RADIUS_FRAC: f32 = 0.14;
const STRIPE_FREQ_X: f32 = 6.0;
const STRIPE_FREQ_Y: f32 = 4.0;
const LUMA_R: f32 = 0.2126;
const LUMA_G: f32 = 0.7152;
const LUMA_B: f32 = 0.0722;
const FULL_CIRCLE_DEG: f32 = 360.0;
const HALF_CIRCLE_DEG: f32 = 180.0;
const FIELD_LERP_TOL: f32 = 2.0e-4;
const FIELD_DISTINCT_EPS: f32 = 1.0e-3;
const SPIKE_PATCH_HALF_PX: u32 = 4;

const SYNTH_CA_RED_C1: f32 = 0.0065;
const SYNTH_CA_RED_C2: f32 = 0.0020;
const SYNTH_CA_BLUE_C1: f32 = -0.0072;
const SYNTH_CA_BLUE_C2: f32 = -0.0018;

const RECIPE_DENOISE_LUMA: f32 = 0.42;
const RECIPE_DENOISE_CHROMA: f32 = 0.58;
const RECIPE_CAPTURE_SHARP: f32 = 0.55;
const RECIPE_CLARITY: f32 = 0.35;
const RECIPE_HALATION: f32 = 0.45;
const RECIPE_LTM: f32 = 0.30;
const RECIPE_DIFFUSION: f32 = 0.32;
const RECIPE_DEHAZE: f32 = 0.22;

pub fn open_fresh_pipeline() -> Option<(FilmicComputePipeline, String)> {
    let (device, backend_name) = shared_compute_device()?;
    let pipeline = FilmicComputePipeline::new(device).expect("compile fresh FilmicComputePipeline");
    Some((pipeline, backend_name.to_owned()))
}

pub const fn synthetic_ca_poly() -> LateralCaPolynomial {
    LateralCaPolynomial {
        red_c1_c2: [SYNTH_CA_RED_C1, SYNTH_CA_RED_C2],
        blue_c1_c2: [SYNTH_CA_BLUE_C1, SYNTH_CA_BLUE_C2],
    }
}

fn u32_to_f32(val: u32) -> f32 {
    f32::from(u16::try_from(val).unwrap_or(u16::MAX))
}

fn next_signed_noise(state: &mut u64) -> f32 {
    *state = state.wrapping_mul(PRNG_MULT).wrapping_add(PRNG_INC);
    let top24 = u32::try_from(*state >> PRNG_SHIFT).unwrap_or(0);
    #[expect(
        clippy::cast_precision_loss,
        reason = "24-bit integer fits losslessly in IEEE-754 f32 mantissa"
    )]
    let unit = (top24 as f32) * PRNG_INV_SCALE;
    unit.mul_add(2.0, -1.0)
}

fn scene_rgb_at(px: u32, py: u32, width: u32, height: u32) -> [f32; RGB_CHANNELS] {
    let norm_x = u32_to_f32(px) / u32_to_f32(width.saturating_sub(1).max(1));
    let norm_y = u32_to_f32(py) / u32_to_f32(height.saturating_sub(1).max(1));
    let wave = 0.14 * (TAU * STRIPE_FREQ_X * norm_x).sin() * (TAU * STRIPE_FREQ_Y * norm_y).cos();
    let dx = norm_x - 0.52;
    let dy = norm_y - 0.46;
    let in_spec = (dx * dx + dy * dy) < (SPECULAR_RADIUS_FRAC * SPECULAR_RADIUS_FRAC);
    let spec = if in_spec { SPECULAR_BOOST } else { 1.0 };
    let red = (0.04 + 0.72 * norm_x + 0.18 * norm_y + wave).max(0.01) * spec;
    let green = (0.05 + 0.44 * (1.0 - norm_x) + 0.36 * norm_y - 0.5 * wave).max(0.01) * spec;
    let blue = (0.03 + 0.25 * norm_x + 0.60 * (1.0 - norm_y) + 0.7 * wave).max(0.01) * spec;
    [red, green, blue]
}

pub fn build_bayer_scene_cfa(width: u32, height: u32, cfa: BayerCfa) -> Vec<f32> {
    let mut state = BAYER_SEED;
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    for py in 0..height {
        for px in 0..width {
            let rgb = scene_rgb_at(px, py, width, height);
            let ch = match cfa.color_at(py, px) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            let jitter = next_signed_noise(&mut state) * BAYER_NOISE_AMP;
            out.push(rgb[ch] + jitter);
        }
    }
    out
}

pub fn build_xtrans_scene_cfa(width: u32, height: u32, cfa: XTransCfaPattern) -> Vec<f32> {
    let mut state = XTRANS_SEED;
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    for py in 0..height {
        for px in 0..width {
            let rgb = scene_rgb_at(px, py, width, height);
            let ch = match cfa.color_at(py, px) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            let jitter = next_signed_noise(&mut state) * XTRANS_NOISE_AMP;
            out.push((rgb[ch] + jitter).max(0.002));
        }
    }
    out
}

pub fn build_hdr_rec2020_plane(
    width: u32,
    height: u32,
    spike_value: f32,
) -> Vec<[f32; RGB_CHANNELS]> {
    let cx = width / 2;
    let cy = height / 2;
    let mut plane = Vec::with_capacity((width as usize) * (height as usize));
    for py in 0..height {
        for px in 0..width {
            if px.abs_diff(cx) <= SPIKE_PATCH_HALF_PX && py.abs_diff(cy) <= SPIKE_PATCH_HALF_PX {
                plane.push([spike_value, spike_value * 0.82, spike_value * 0.70]);
            } else {
                plane.push(scene_rgb_at(px, py, width, height));
            }
        }
    }
    plane
}

pub fn build_gradient_rgb8(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width as usize) * (height as usize) * RGB_CHANNELS);
    for py in 0..height {
        let norm_y = u32_to_f32(py) / u32_to_f32(height.saturating_sub(1).max(1));
        for px in 0..width {
            let norm_x = u32_to_f32(px) / u32_to_f32(width.saturating_sub(1).max(1));
            let red = quantize_unit_u8(0.12 + 0.78 * norm_x);
            let green = quantize_unit_u8(0.16 + 0.68 * norm_y);
            let blue = quantize_unit_u8(0.20 + 0.62 * (1.0 - f32::midpoint(norm_x, norm_y)));
            out.extend_from_slice(&[red, green, blue]);
        }
    }
    out
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0, 255] rounded value fits losslessly in u8"
)]
fn quantize_unit_u8(val: f32) -> u8 {
    (val.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn active_scene_linear_recipe(iso: u32, enable_pyramid_and_blur: bool) -> FilmRecipe {
    let mut recipe = FilmRecipe::default().for_raw_input();
    recipe.smart_awb = false;
    recipe.smart_exposure = false;
    recipe.iso = iso;
    recipe.grain_amount = 0.0;
    recipe.denoise_luma = RECIPE_DENOISE_LUMA;
    recipe.denoise_chroma = RECIPE_DENOISE_CHROMA;
    recipe.capture_sharpening = RECIPE_CAPTURE_SHARP;
    recipe.chromatic_aberration_amount = 0.0;
    if enable_pyramid_and_blur {
        recipe.clarity = RECIPE_CLARITY;
        recipe.halation_amount = RECIPE_HALATION;
        recipe.local_tonemap_strength = RECIPE_LTM;
        recipe.diffusion_amount = RECIPE_DIFFUSION;
        recipe.dehaze_amount = RECIPE_DEHAZE;
    }
    sanitize_recipe(recipe)
}

pub fn max_rgb_f32_diff(a: &[[f32; RGB_CHANNELS]], b: &[[f32; RGB_CHANNELS]]) -> f32 {
    assert_eq!(a.len(), b.len(), "float RGB plane length mismatch");
    a.iter()
        .zip(b.iter())
        .flat_map(|(pa, pb)| {
            [
                (pa[0] - pb[0]).abs(),
                (pa[1] - pb[1]).abs(),
                (pa[2] - pb[2]).abs(),
            ]
        })
        .fold(0.0_f32, f32::max)
}

pub fn max_rgb8_lsb_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len(), "RGB8 buffer length mismatch");
    a.iter()
        .zip(b.iter())
        .map(|(&lhs, &rhs)| lhs.abs_diff(rhs))
        .max()
        .unwrap_or(0)
}

pub fn mean_rgb8_luma(rgb: &[u8]) -> f32 {
    let pixels = rgb.as_chunks::<RGB_CHANNELS>().0;
    if pixels.is_empty() {
        return 0.0;
    }
    let sum: f64 = pixels
        .iter()
        .map(|&[red, green, blue]| {
            f64::from(LUMA_R) * f64::from(red)
                + f64::from(LUMA_G) * f64::from(green)
                + f64::from(LUMA_B) * f64::from(blue)
        })
        .sum();
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "bounded image pixel count and [0, 255] mean luma fit in f64/f32"
    )]
    let mean = (sum / (pixels.len() as f64)) as f32;
    mean
}

pub fn build_distinct_recipe_pair() -> (FilmRecipe, FilmRecipe) {
    let start = populate_recipe_a_extended(populate_recipe_a_core());
    let end = populate_recipe_b_extended(populate_recipe_b_core());
    (sanitize_recipe(start), sanitize_recipe(end))
}

fn populate_recipe_a_core() -> FilmRecipe {
    FilmRecipe {
        temperature: 3_400.0,
        tint: -22.0,
        shadow_lift: -0.20,
        highlight_rolloff: 0.12,
        saturation: 0.35,
        contrast: 0.80,
        clarity: -0.25,
        sharpening: 0.10,
        denoise_chroma: 0.08,
        denoise_luma: 0.06,
        face_priority_weight: 0.20,
        vignette_amount: 0.05,
        vignette_midpoint: 0.22,
        vignette_feather: 0.28,
        hdr_intensity: 0.04,
        curves_midpoint: 0.38,
        light_leak_intensity: 0.05,
        halation_amount: 0.08,
        grain_amount: 0.04,
        grain_roughness: 0.60,
        grain_color_correlation: 0.25,
        chromatic_aberration_amount: 0.04,
        lens_distortion_amount: -0.08,
        exposure_compensation: -1.20,
        peaking_sensitivity: 0.15,
        curves_toe_r: -0.10,
        curves_toe_g: -0.08,
        curves_toe_b: -0.06,
        curves_shoulder_r: 0.05,
        curves_shoulder_g: 0.07,
        curves_shoulder_b: 0.09,
        hsl_sat_reds: -0.20,
        hsl_sat_oranges: -0.18,
        hsl_sat_yellows: -0.16,
        hsl_sat_greens: -0.14,
        hsl_sat_cyans: -0.12,
        hsl_sat_blues: -0.10,
        hsl_sat_purples: -0.08,
        hsl_sat_magentas: -0.06,
        hsl_lum_reds: -0.15,
        hsl_lum_oranges: -0.13,
        hsl_lum_yellows: -0.11,
        hsl_lum_greens: -0.09,
        hsl_lum_cyans: -0.07,
        hsl_lum_blues: -0.05,
        hsl_lum_purples: -0.04,
        hsl_lum_magentas: -0.03,
        ..FilmRecipe::default()
    }
}

fn populate_recipe_a_extended(base: FilmRecipe) -> FilmRecipe {
    FilmRecipe {
        split_shadow_hue: 350.0,
        split_shadow_saturation: 0.12,
        split_highlight_hue: 40.0,
        split_highlight_saturation: 0.10,
        split_balance: -0.35,
        time: 1.5,
        black_level: 0.002,
        dpc_threshold: 0.01,
        gic_threshold: 0.008,
        lens_shading_r: 0.96,
        lens_shading_g: 0.98,
        lens_shading_b: 0.94,
        local_tonemap_strength: 0.05,
        flare_anamorphic_streak: 0.06,
        flare_ghost_intensity: 0.08,
        spectral_dispersion_amount: 0.04,
        lens_distortion_k2: -0.04,
        toner_intensity: 0.10,
        toner_balance: -0.25,
        hd_gamma: 0.85,
        hd_toe: 0.10,
        hd_shoulder: 0.12,
        solarization_intensity: 0.05,
        solarization_threshold: 0.30,
        bleach_bypass_intensity: 0.08,
        infrared_intensity: 0.04,
        hsl_hue_red: -14.0,
        hsl_hue_orange: -12.0,
        hsl_hue_yellow: -10.0,
        hsl_hue_green: -8.0,
        hsl_hue_aqua: -6.0,
        hsl_hue_blue: -4.0,
        hsl_hue_purple: -5.0,
        hsl_hue_magenta: -7.0,
        capture_sharpening: 0.10,
        dir_coupler_strength: 0.10,
        horizon_roll_deg: -6.0,
        keystone_pitch: -0.20,
        keystone_yaw: -0.18,
        default_exposure_ev: -0.40,
        awb_shift_kelvin: -300.0,
        awb_shift_tint: -12.0,
        defringe_amount: 0.10,
        moire_suppression: 0.08,
        diffusion_amount: 0.06,
        dehaze_amount: -0.15,
        hdr_headroom: 0.10,
        stock_intensity: 0.25,
        color_balance_three_way: ColorBalanceThreeWay {
            shadow_luma: -0.15,
            midtone_hue_deg: 345.0,
            midtone_saturation: 0.20,
            midtone_luma: -0.10,
            highlight_luma: -0.08,
        },
        color_matrix: vec![
            1.05, 0.02, -0.01, 0.0, //
            -0.02, 1.04, 0.01, 0.0, //
            0.01, -0.02, 1.03, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
        ..base
    }
}

fn populate_recipe_b_core() -> FilmRecipe {
    FilmRecipe {
        temperature: 7_600.0,
        tint: 28.0,
        shadow_lift: 0.30,
        highlight_rolloff: 0.68,
        saturation: 1.45,
        contrast: 1.38,
        clarity: 0.45,
        sharpening: 0.72,
        denoise_chroma: 0.64,
        denoise_luma: 0.56,
        face_priority_weight: 0.90,
        vignette_amount: 0.62,
        vignette_midpoint: 0.78,
        vignette_feather: 0.82,
        hdr_intensity: 0.64,
        curves_midpoint: 0.64,
        light_leak_intensity: 0.55,
        halation_amount: 0.72,
        halation_highlight_boost: 0.65,
        grain_amount: 0.68,
        grain_roughness: 1.40,
        grain_color_correlation: 0.85,
        chromatic_aberration_amount: 0.52,
        lens_distortion_amount: 0.14,
        exposure_compensation: 1.40,
        peaking_sensitivity: 0.85,
        curves_toe_r: 0.18,
        curves_toe_g: 0.16,
        curves_toe_b: 0.14,
        curves_shoulder_r: 0.25,
        curves_shoulder_g: 0.27,
        curves_shoulder_b: 0.29,
        hsl_sat_reds: 0.30,
        hsl_sat_oranges: 0.28,
        hsl_sat_yellows: 0.26,
        hsl_sat_greens: 0.24,
        hsl_sat_cyans: 0.22,
        hsl_sat_blues: 0.20,
        hsl_sat_purples: 0.18,
        hsl_sat_magentas: 0.16,
        hsl_lum_reds: 0.22,
        hsl_lum_oranges: 0.20,
        hsl_lum_yellows: 0.18,
        hsl_lum_greens: 0.16,
        hsl_lum_cyans: 0.14,
        hsl_lum_blues: 0.12,
        hsl_lum_purples: 0.10,
        hsl_lum_magentas: 0.08,
        ..FilmRecipe::default()
    }
}

fn populate_recipe_b_extended(base: FilmRecipe) -> FilmRecipe {
    FilmRecipe {
        split_shadow_hue: 10.0,
        split_shadow_saturation: 0.68,
        split_highlight_hue: 120.0,
        split_highlight_saturation: 0.62,
        split_balance: 0.45,
        time: 11.5,
        black_level: 0.042,
        dpc_threshold: 0.05,
        gic_threshold: 0.048,
        lens_shading_r: 1.24,
        lens_shading_g: 1.18,
        lens_shading_b: 1.26,
        local_tonemap_strength: 0.65,
        flare_anamorphic_streak: 0.58,
        flare_ghost_intensity: 0.62,
        spectral_dispersion_amount: 0.48,
        lens_distortion_k2: 0.08,
        toner_intensity: 0.78,
        toner_balance: 0.35,
        hd_gamma: 1.35,
        hd_toe: 0.62,
        hd_shoulder: 0.68,
        solarization_intensity: 0.65,
        solarization_threshold: 0.78,
        bleach_bypass_intensity: 0.74,
        infrared_intensity: 0.66,
        hsl_hue_red: 16.0,
        hsl_hue_orange: 14.0,
        hsl_hue_yellow: 12.0,
        hsl_hue_green: 10.0,
        hsl_hue_aqua: 8.0,
        hsl_hue_blue: 12.0,
        hsl_hue_purple: 15.0,
        hsl_hue_magenta: 13.0,
        capture_sharpening: 0.74,
        dir_coupler_strength: 0.78,
        horizon_roll_deg: 8.0,
        keystone_pitch: 0.28,
        keystone_yaw: 0.24,
        default_exposure_ev: 0.60,
        awb_shift_kelvin: 500.0,
        awb_shift_tint: 16.0,
        defringe_amount: 0.72,
        moire_suppression: 0.64,
        diffusion_amount: 0.62,
        dehaze_amount: 0.55,
        hdr_headroom: 0.80,
        stock_intensity: 0.95,
        optical_mist_strength: 0.52,
        optical_mist_scale: 1.45,
        optical_mist_warmth: 0.35,
        color_balance_three_way: ColorBalanceThreeWay {
            shadow_luma: 0.25,
            midtone_hue_deg: 25.0,
            midtone_saturation: 0.70,
            midtone_luma: 0.18,
            highlight_luma: 0.22,
        },
        color_matrix: vec![
            0.92, -0.04, 0.05, 0.0, //
            0.04, 0.94, -0.03, 0.0, //
            -0.03, 0.06, 0.95, 0.0, //
            0.0, 0.0, 0.0, 1.0,
        ],
        ..base
    }
}

fn expected_shortest_hue(a: f32, b: f32, t: f32) -> f32 {
    let na = a.rem_euclid(FULL_CIRCLE_DEG);
    let nb = b.rem_euclid(FULL_CIRCLE_DEG);
    let mut delta = nb - na;
    if delta > HALF_CIRCLE_DEG {
        delta -= FULL_CIRCLE_DEG;
    } else if delta < -HALF_CIRCLE_DEG {
        delta += FULL_CIRCLE_DEG;
    }
    (na + delta * t).rem_euclid(FULL_CIRCLE_DEG)
}

fn assert_field_lerped(name: &str, va: f32, vb: f32, got: f32, eased_t: f32) {
    assert!(
        (va - vb).abs() >= FIELD_DISTINCT_EPS,
        "fixture error: {name} endpoints must be distinct (a={va}, b={vb})"
    );
    let expected = va + (vb - va) * eased_t;
    assert!(
        (got - expected).abs() <= FIELD_LERP_TOL,
        "FilmRecipe::{name} failed lerp at t={eased_t}: a={va}, b={vb}, expected={expected}, got={got}"
    );
}

fn assert_hue_lerped(name: &str, va: f32, vb: f32, got: f32, eased_t: f32) {
    let expected = expected_shortest_hue(va, vb, eased_t);
    let diff = (got - expected).abs();
    let wrap_diff = diff.min(FULL_CIRCLE_DEG - diff);
    assert!(
        wrap_diff <= FIELD_LERP_TOL,
        "FilmRecipe::{name} failed shortest-arc hue lerp at t={eased_t}: a={va}, b={vb}, expected={expected}, got={got}"
    );
}

pub fn assert_all_f32_fields_lerped(
    a: &FilmRecipe,
    b: &FilmRecipe,
    got: &FilmRecipe,
    eased_t: f32,
) {
    macro_rules! check_all {
        (
            lin: [ $($f:ident),* $(,)? ],
            hue: [ $($h:ident),* $(,)? ],
            custom: [ $($c:ident),* $(,)? ],
            discrete: [ $($d:ident),* $(,)? ],
        ) => {
            let FilmRecipe { $($f: _,)* $($h: _,)* $($c: _,)* $($d: _,)* } = a;
            $(assert_field_lerped(stringify!($f), a.$f, b.$f, got.$f, eased_t);)*
            $(assert_hue_lerped(stringify!($h), a.$h, b.$h, got.$h, eased_t);)*
        };
    }

    check_all!(
        lin: [
            temperature, tint, shadow_lift, highlight_rolloff, saturation, contrast, clarity,
            sharpening, denoise_chroma, denoise_luma, face_priority_weight, vignette_amount,
            vignette_midpoint, vignette_feather,
            hdr_intensity, curves_midpoint, light_leak_intensity, halation_amount, grain_amount,
            grain_roughness, grain_color_correlation, chromatic_aberration_amount,
            lens_distortion_amount, exposure_compensation, peaking_sensitivity, curves_toe_r,
            curves_toe_g, curves_toe_b, curves_shoulder_r, curves_shoulder_g, curves_shoulder_b,
            hsl_sat_reds, hsl_sat_oranges, hsl_sat_yellows, hsl_sat_greens, hsl_sat_cyans,
            hsl_sat_blues, hsl_sat_purples, hsl_sat_magentas, hsl_lum_reds, hsl_lum_oranges,
            hsl_lum_yellows, hsl_lum_greens, hsl_lum_cyans, hsl_lum_blues, hsl_lum_purples,
            hsl_lum_magentas, split_shadow_saturation, split_highlight_saturation, split_balance,
            time, black_level, dpc_threshold, gic_threshold, lens_shading_r, lens_shading_g,
            lens_shading_b, local_tonemap_strength, flare_anamorphic_streak, flare_ghost_intensity,
            spectral_dispersion_amount, lens_distortion_k2, toner_intensity, toner_balance,
            hd_gamma, hd_toe, hd_shoulder, solarization_intensity, solarization_threshold,
            bleach_bypass_intensity, infrared_intensity, hsl_hue_red, hsl_hue_orange,
            hsl_hue_yellow, hsl_hue_green, hsl_hue_aqua, hsl_hue_blue, hsl_hue_purple,
            hsl_hue_magenta, capture_sharpening, dir_coupler_strength, horizon_roll_deg,
            keystone_pitch, keystone_yaw, default_exposure_ev, awb_shift_kelvin, awb_shift_tint,
            defringe_amount, moire_suppression, diffusion_amount, dehaze_amount, hdr_headroom,
            stock_intensity, optical_mist_strength, optical_mist_scale, optical_mist_warmth,
            halation_highlight_boost,
        ],
        hue: [split_shadow_hue, split_highlight_hue],
        custom: [
            color_matrix, color_balance_three_way, film_stock, color_curves, graduated_nd,
            local_laplacian_config, highlight_reconstruct,
        ],
        discrete: [
            smart_awb, smart_exposure, iso, exposure_time_ns, name, author, description,
            peaking_color, overlays, log_mode, tonemap_mode, is_raw, color_space,
            mono_contrast_filter, flare_streak_tint, aperture_blades, desqueeze_ratio,
            framing_mask, framing_mask_mode, darkroom_toner, cross_process_mode,
            solarization_mode, bleach_bypass_mode, infrared_mode, film_format_gauge,
            negative_scan_inversion, lens_correction, color_slices, spot_heals, local_layers,
            optical_mist_profile, spectral_glass_filter, spectral_custom_filter,
            negative_scan_config, dir_coupler_mode, spectral_emulsion_mode,
            spectral_enlarger_config, halation_bounces, halation_energy_conserving,
            gamut_warning_space, channel_isolation_mode, dehaze_mode, local_contrast_mode,
        ],
    );

    assert_field_lerped(
        "color_balance_three_way.shadow_luma",
        a.color_balance_three_way.shadow_luma,
        b.color_balance_three_way.shadow_luma,
        got.color_balance_three_way.shadow_luma,
        eased_t,
    );
    assert_hue_lerped(
        "color_balance_three_way.midtone_hue_deg",
        a.color_balance_three_way.midtone_hue_deg,
        b.color_balance_three_way.midtone_hue_deg,
        got.color_balance_three_way.midtone_hue_deg,
        eased_t,
    );
    assert_field_lerped(
        "color_balance_three_way.midtone_saturation",
        a.color_balance_three_way.midtone_saturation,
        b.color_balance_three_way.midtone_saturation,
        got.color_balance_three_way.midtone_saturation,
        eased_t,
    );
    assert_field_lerped(
        "color_balance_three_way.midtone_luma",
        a.color_balance_three_way.midtone_luma,
        b.color_balance_three_way.midtone_luma,
        got.color_balance_three_way.midtone_luma,
        eased_t,
    );
    assert_field_lerped(
        "color_balance_three_way.highlight_luma",
        a.color_balance_three_way.highlight_luma,
        b.color_balance_three_way.highlight_luma,
        got.color_balance_three_way.highlight_luma,
        eased_t,
    );
    assert_eq!(got.color_matrix.len(), COLOR_MATRIX_LEN);
    for idx in 0..COLOR_MATRIX_LEN {
        let exp = a.color_matrix[idx] + (b.color_matrix[idx] - a.color_matrix[idx]) * eased_t;
        assert!(
            (got.color_matrix[idx] - exp).abs() <= FIELD_LERP_TOL,
            "color_matrix[{idx}] mismatch: expected={exp}, got={}",
            got.color_matrix[idx]
        );
    }
}
