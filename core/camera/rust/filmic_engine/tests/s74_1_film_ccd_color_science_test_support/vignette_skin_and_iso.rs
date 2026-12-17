//! Scene-linear `cos⁴` vignette, C1 portrait skin-fidelity boundary, and high-ISO adaptive
//! chroma NR + synthetic grain attenuation tests for Track S74.1.

use filmic_engine::{
    color_science::iec_61966_2_1_eotf,
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, U8_MAX_F32},
    cpu_reference::{
        cpu_grade_float_plane_with_uniforms_reference, cpu_grade_rgb_floats,
        cpu_grade_rgb_reference, oklch_science::gamut_safe_oklab_to_srgb_cpu,
    },
    gpu_compute_kernels::FilmSimUniforms,
    gpu_compute_pipeline::FilmicComputePipeline,
    pipeline::dng_opcode::DngNoiseModel,
    presets::{FilmStockId, resolve_active_lut_33},
    recipe::FilmRecipe,
    tone_curves::compute_optical_vignette_cos4_gain_cpu,
};

use super::{
    COOL_SKY_SRGB, MAX_PARITY_LSB, MAX_SCENE_PARITY_LSB, NOISE_BORDER, NOISE_H, NOISE_W, SWEEP_H,
    SWEEP_W, TEST_GRAIN_TIME_SEC, VIG_CORNER_INSET, VIG_H, VIG_PATCH_SIDE, VIG_W, WARM_ORANGE_SRGB,
    abs_hue_delta_deg, build_solid_rgb8, clean_stock_srgb_recipe, delta_e76,
    gpu_pipeline_if_available, hsv_hue_deg, max_u8_diff, oklab_hue_deg, patch_mean_rgb01,
    pcg_signed_unit, pixel_rgb01, srgb_to_cielab,
};

const MAX_CORNER_VIG_HUE_SHIFT_DEG: f32 = 0.5;
const MAX_VIG_CORNER_TO_CENTER_LUMA: f32 = 0.72;
const VIG_TEST_AMOUNT: f32 = 0.40;
const CENTER_VIG_TOL_LSB: f32 = 1.5;
const MAX_SKIN_BOUNDARY_STEP_DE76: f32 = 1.2;

const ISO_100: u32 = 100;
const ISO_400: u32 = 400;
const ISO_3200: u32 = 3200;
const ISO_6400: u32 = 6400;
const TEST_RAW_GRAIN_AMOUNT: f32 = 0.35;
const TEST_RAW_GRAIN_ROUGHNESS: f32 = 0.30;
const TEST_EXPLICIT_USER_CHROMA_NR: f32 = 0.75;
const FLAT_MID_LINEAR: f32 = 0.18;
const SYNTH_NOISE_AMPLITUDE: f32 = 0.045;
const ISO_3200_EQUIV_NOISE_A: f32 = 5.76e-3;
const ISO_3200_EQUIV_NOISE_B: f32 = 1.0e-4;
const HIGH_ISO_CHROMA_VAR_RATIO_CEIL: f64 = 0.90;
const USER_NR_CHROMA_VAR_RATIO_CEIL: f64 = 0.65;
const HIGH_ISO_GRAIN_RMS_RATIO_CEIL: f64 = 0.80;
const MIN_RETAINED_GRAIN_RMS: f64 = 0.002;
const MIN_ISO3200_FLOOR_CHECK: f32 = 0.04;
const MAX_ISO3200_GRAIN_SCALE_CHECK: f32 = 0.80;
const NOISE_SALT_R: u32 = 0x1111_2222;
const NOISE_SALT_G: u32 = 0x3333_4444;
const NOISE_SALT_B: u32 = 0x5555_6666;
const LINEAR_NOISE_MIN: f32 = 0.01;

fn assert_srgb_vignette_chromaticity_and_parity(
    srgb_frame: &[u8],
    center: (usize, usize),
    pipeline: Option<&FilmicComputePipeline>,
) {
    let srgb_no_vig = FilmRecipe {
        vignette_amount: 0.0,
        grain_amount: 0.0,
        ..FilmRecipe::default().for_rgb_input()
    };
    let srgb_vig = FilmRecipe {
        vignette_amount: VIG_TEST_AMOUNT,
        ..srgb_no_vig.clone()
    };
    let cpu_ref = cpu_grade_rgb_reference(srgb_frame, VIG_W, VIG_H, &srgb_no_vig, None);
    let cpu_vig = cpu_grade_rgb_reference(srgb_frame, VIG_W, VIG_H, &srgb_vig, None);

    let center_ref = patch_mean_rgb01(&cpu_ref, VIG_W, center.0, center.1, VIG_PATCH_SIDE);
    let center_vig = patch_mean_rgb01(&cpu_vig, VIG_W, center.0, center.1, VIG_PATCH_SIDE);
    let corner_vig = patch_mean_rgb01(
        &cpu_vig,
        VIG_W,
        VIG_CORNER_INSET,
        VIG_CORNER_INSET,
        VIG_PATCH_SIDE,
    );
    let hue_shift = abs_hue_delta_deg(oklab_hue_deg(center_vig), oklab_hue_deg(corner_vig));
    let luma_center = LUMA_R * center_vig[0] + LUMA_G * center_vig[1] + LUMA_B * center_vig[2];
    let luma_corner = LUMA_R * corner_vig[0] + LUMA_G * corner_vig[1] + LUMA_B * corner_vig[2];
    assert!(
        (center_vig[0] - center_ref[0]).abs() <= CENTER_VIG_TOL_LSB / U8_MAX_F32,
        "sRGB cos^4 vignette altered center pixel: ref={center_ref:?}, vig={center_vig:?}"
    );
    assert!(
        luma_corner < luma_center * MAX_VIG_CORNER_TO_CENTER_LUMA,
        "sRGB cos^4 vignette failed to darken corners: center={luma_center:.3}, corner={luma_corner:.3}"
    );
    assert!(
        hue_shift < MAX_CORNER_VIG_HUE_SHIFT_DEG,
        "sRGB scene-linear vignette shifted corner hue by {hue_shift:.3}° (>= {MAX_CORNER_VIG_HUE_SHIFT_DEG}°)"
    );

    if let Some(pipe) = pipeline {
        let gpu_vig = pipe
            .process_rgb(srgb_frame, VIG_W, VIG_H, &srgb_vig, None)
            .expect("GPU sRGB vignette");
        let diff = max_u8_diff(&gpu_vig, &cpu_vig);
        assert!(
            diff <= MAX_PARITY_LSB,
            "sRGB scene-linear vignette GPU vs CPU parity drifted by {diff} LSB"
        );
    }
}

fn assert_raw_vignette_chromaticity_ev_equiv_and_parity(
    lin_plane: &[[f32; 3]],
    center: (usize, usize),
    pipeline: Option<&FilmicComputePipeline>,
) {
    let raw_sig_vig = FilmRecipe {
        vignette_amount: VIG_TEST_AMOUNT,
        grain_amount: 0.0,
        tonemap_mode: filmic_engine::recipe::TonemapMode::Sigmoid,
        ..FilmRecipe::default().for_raw_input()
    };
    let sig_u = FilmSimUniforms::from_recipe(&raw_sig_vig, (VIG_W, VIG_H), None);
    let cpu_sig = cpu_grade_float_plane_with_uniforms_reference(
        lin_plane,
        VIG_W,
        VIG_H,
        &raw_sig_vig,
        None,
        &sig_u,
    );
    let sig_c = patch_mean_rgb01(&cpu_sig, VIG_W, center.0, center.1, VIG_PATCH_SIDE);
    let sig_k = patch_mean_rgb01(
        &cpu_sig,
        VIG_W,
        VIG_CORNER_INSET,
        VIG_CORNER_INSET,
        VIG_PATCH_SIDE,
    );
    let hue_shift_sig = abs_hue_delta_deg(hsv_hue_deg(sig_c), hsv_hue_deg(sig_k));
    assert!(
        hue_shift_sig < MAX_CORNER_VIG_HUE_SHIFT_DEG,
        "RAW Sigmoid scene-linear vignette shifted corner RGB hue by {hue_shift_sig:.3}° (>= {MAX_CORNER_VIG_HUE_SHIFT_DEG}°)"
    );

    let raw_agx_vig = FilmRecipe {
        vignette_amount: VIG_TEST_AMOUNT,
        grain_amount: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    let agx_u = FilmSimUniforms::from_recipe(&raw_agx_vig, (VIG_W, VIG_H), None);
    let cpu_agx = cpu_grade_float_plane_with_uniforms_reference(
        lin_plane,
        VIG_W,
        VIG_H,
        &raw_agx_vig,
        None,
        &agx_u,
    );
    let agx_c = patch_mean_rgb01(&cpu_agx, VIG_W, center.0, center.1, VIG_PATCH_SIDE);
    let agx_k = patch_mean_rgb01(
        &cpu_agx,
        VIG_W,
        VIG_CORNER_INSET,
        VIG_CORNER_INSET,
        VIG_PATCH_SIDE,
    );
    let agx_luma_c = LUMA_R * agx_c[0] + LUMA_G * agx_c[1] + LUMA_B * agx_c[2];
    let agx_luma_k = LUMA_R * agx_k[0] + LUMA_G * agx_k[1] + LUMA_B * agx_k[2];
    assert!(
        agx_luma_k < agx_luma_c * MAX_VIG_CORNER_TO_CENTER_LUMA,
        "RAW AgX cos^4 vignette failed to darken corners: center={agx_luma_c:.3}, corner={agx_luma_k:.3}"
    );

    let frame_width = f32::from(u16::try_from(VIG_W).expect("VIG_W fits u16"));
    let frame_height = f32::from(u16::try_from(VIG_H).expect("VIG_H fits u16"));
    let inset_mid = f32::from(u16::try_from(VIG_CORNER_INSET).expect("inset fits u16"))
        + 0.5 * f32::from(u16::try_from(VIG_PATCH_SIDE).expect("side fits u16"));
    let expected_gain = compute_optical_vignette_cos4_gain_cpu(
        [inset_mid / frame_width, inset_mid / frame_height],
        frame_width / frame_height,
        VIG_TEST_AMOUNT,
    );
    let ev_equiv = FilmRecipe {
        vignette_amount: 0.0,
        exposure_compensation: expected_gain.log2(),
        ..raw_agx_vig.clone()
    };
    let ev_u = FilmSimUniforms::from_recipe(&ev_equiv, (VIG_W, VIG_H), None);
    let cpu_ev = cpu_grade_float_plane_with_uniforms_reference(
        lin_plane, VIG_W, VIG_H, &ev_equiv, None, &ev_u,
    );
    let ev_c = patch_mean_rgb01(&cpu_ev, VIG_W, center.0, center.1, VIG_PATCH_SIDE);
    let ev_hue_err = abs_hue_delta_deg(oklab_hue_deg(agx_k), oklab_hue_deg(ev_c));
    let ev_max_ch_lsb = (0..RGB_CHANNELS)
        .map(|ch| (agx_k[ch] - ev_c[ch]).abs() * U8_MAX_F32)
        .fold(0.0_f32, f32::max);
    assert!(
        ev_hue_err < MAX_CORNER_VIG_HUE_SHIFT_DEG && ev_max_ch_lsb <= CENTER_VIG_TOL_LSB,
        "RAW AgX corner must match pre-tonemap EV-equivalent exposure: hue_err={ev_hue_err:.3}°, max_ch_diff={ev_max_ch_lsb:.2} LSB"
    );

    if let Some(pipe) = pipeline {
        for (label, recipe, u, cpu) in [
            ("RAW Sigmoid", &raw_sig_vig, sig_u, &cpu_sig),
            ("RAW AgX", &raw_agx_vig, agx_u, &cpu_agx),
        ] {
            let gpu = pipe
                .process_float_plane_with_uniforms(lin_plane, VIG_W, VIG_H, recipe, None, u)
                .expect("GPU RAW vignette");
            let diff = max_u8_diff(&gpu, cpu);
            assert!(
                diff <= MAX_PARITY_LSB,
                "{label} scene-linear vignette GPU vs CPU parity drifted by {diff} LSB"
            );
        }
    }
}

#[test]
fn scene_linear_optical_vignette_preserves_corner_chromaticity_and_gpu_cpu_parity() {
    let pipeline = gpu_pipeline_if_available();
    let center = (
        (VIG_W as usize) / 2 - VIG_PATCH_SIDE / 2,
        (VIG_H as usize) / 2 - VIG_PATCH_SIDE / 2,
    );

    for color in [WARM_ORANGE_SRGB, COOL_SKY_SRGB] {
        let srgb_frame = build_solid_rgb8(VIG_W, VIG_H, color);
        let lin_rgb = color.map(|b| iec_61966_2_1_eotf(f32::from(b) / U8_MAX_F32));
        let lin_plane = vec![lin_rgb; (VIG_W as usize) * (VIG_H as usize)];
        assert_srgb_vignette_chromaticity_and_parity(&srgb_frame, center, pipeline.as_ref());
        assert_raw_vignette_chromaticity_ev_equiv_and_parity(&lin_plane, center, pipeline.as_ref());
    }
}

#[test]
fn portrait_skin_fidelity_boundary_is_c1_smooth_across_warm_chroma_sweep() {
    const SWEEP_LUMA: f32 = 0.65;
    const SWEEP_HUE_DEG: f32 = 52.0;
    const SWEEP_C_MIN: f32 = 0.045;
    const SWEEP_C_MAX: f32 = 0.145;
    let rad = SWEEP_HUE_DEG.to_radians();
    let mut float_ramp = Vec::with_capacity(SWEEP_W as usize);
    let mut ramp = vec![0_u8; (SWEEP_W as usize) * (SWEEP_H as usize) * RGB_CHANNELS];
    for x in 0..(SWEEP_W as usize) {
        let t = f32::from(u16::try_from(x).expect("x fits u16"))
            / f32::from(u16::try_from(SWEEP_W - 1).expect("w fits u16"));
        let c = SWEEP_C_MIN + (SWEEP_C_MAX - SWEEP_C_MIN) * t;
        let rgb = gamut_safe_oklab_to_srgb_cpu([SWEEP_LUMA, c * rad.cos(), c * rad.sin()]);
        float_ramp.push(rgb);
        let px = rgb.map(|v| {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped [0, 255] rounded byte"
            )]
            let b = (v.clamp(0.0, 1.0) * U8_MAX_F32).round() as u8;
            b
        });
        for y in 0..(SWEEP_H as usize) {
            let off = (y * (SWEEP_W as usize) + x) * RGB_CHANNELS;
            ramp[off..off + RGB_CHANNELS].copy_from_slice(&px);
        }
    }

    let pipeline = gpu_pipeline_if_available();
    for stock in [
        FilmStockId::Golden200,
        FilmStockId::Vivid400,
        FilmStockId::NostalgicSun,
        FilmStockId::CompactCcd,
        FilmStockId::StreetNeg,
    ] {
        let mut recipe = clean_stock_srgb_recipe(stock);
        recipe.clarity = 0.0;
        recipe.sharpening = 0.0;
        recipe.defringe_amount = 0.0;
        let graded_floats = cpu_grade_rgb_floats(&float_ramp, &recipe, Some(stock));
        let mut max_step = 0.0_f32;
        for x in 1..(SWEEP_W as usize) {
            let lab_prev = srgb_to_cielab(graded_floats[x - 1]);
            let lab_curr = srgb_to_cielab(graded_floats[x]);
            max_step = max_step.max(delta_e76(lab_prev, lab_curr));
        }
        assert!(
            max_step <= MAX_SKIN_BOUNDARY_STEP_DE76,
            "{stock:?} skin-to-warm-object boundary cliff: max adjacent dE76={max_step:.2} > {MAX_SKIN_BOUNDARY_STEP_DE76}"
        );
        let cpu = cpu_grade_rgb_reference(&ramp, SWEEP_W, SWEEP_H, &recipe, Some(stock));
        if let Some(ref pipe) = pipeline {
            let lut = resolve_active_lut_33(Some(stock));
            let gpu = pipe
                .process_rgb(
                    &ramp,
                    SWEEP_W,
                    SWEEP_H,
                    &recipe,
                    lut.as_deref().map(Vec::as_slice),
                )
                .expect("GPU skin sweep grade");
            let diff = max_u8_diff(&gpu, &cpu);
            assert!(
                diff <= MAX_SCENE_PARITY_LSB,
                "{stock:?} skin-fidelity GPU vs CPU parity drifted by {diff} LSB"
            );
        }
    }
}

fn interior_opponent_chroma_variance(rgb: &[u8], w: u32, h: u32) -> f64 {
    let (wu, hu) = (w as usize, h as usize);
    let mut samples = Vec::with_capacity((wu - 2 * NOISE_BORDER) * (hu - 2 * NOISE_BORDER));
    for y in NOISE_BORDER..(hu - NOISE_BORDER) {
        for x in NOISE_BORDER..(wu - NOISE_BORDER) {
            let px = pixel_rgb01(rgb, w, x, y);
            let luma = LUMA_R * px[0] + LUMA_G * px[1] + LUMA_B * px[2];
            samples.push([f64::from(px[2] - luma), f64::from(px[0] - luma)]);
        }
    }
    let n = f64::from(u32::try_from(samples.len()).expect("len fits u32")).max(1.0);
    let mean_blue_diff = samples.iter().map(|s| s[0]).sum::<f64>() / n;
    let mean_red_diff = samples.iter().map(|s| s[1]).sum::<f64>() / n;
    samples
        .iter()
        .map(|s| (s[0] - mean_blue_diff).powi(2) + (s[1] - mean_red_diff).powi(2))
        .sum::<f64>()
        / n
}

fn interior_luma_rms(rgb: &[u8], w: u32, h: u32) -> f64 {
    let (wu, hu) = (w as usize, h as usize);
    let mut vals = Vec::with_capacity((wu - 2 * NOISE_BORDER) * (hu - 2 * NOISE_BORDER));
    for y in NOISE_BORDER..(hu - NOISE_BORDER) {
        for x in NOISE_BORDER..(wu - NOISE_BORDER) {
            let px = pixel_rgb01(rgb, w, x, y);
            vals.push(f64::from(LUMA_R * px[0] + LUMA_G * px[1] + LUMA_B * px[2]));
        }
    }
    let n = f64::from(u32::try_from(vals.len()).expect("len fits u32")).max(1.0);
    let mean = vals.iter().sum::<f64>() / n;
    (vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt()
}

fn eval_raw_noise_parity_pair(
    pipeline: Option<&FilmicComputePipeline>,
    plane: &[[f32; 3]],
    recipe: &FilmRecipe,
    noise: Option<DngNoiseModel>,
) -> Vec<u8> {
    let mut uniforms = FilmSimUniforms::from_recipe(recipe, (NOISE_W, NOISE_H), None);
    if let Some(m) = noise {
        uniforms = uniforms.with_noise_profile(m.noise_a, m.noise_b, m.iso_norm);
    }
    let cpu = cpu_grade_float_plane_with_uniforms_reference(
        plane, NOISE_W, NOISE_H, recipe, None, &uniforms,
    );
    if let Some(pipe) = pipeline {
        let gpu = pipe
            .process_float_plane_with_uniforms(plane, NOISE_W, NOISE_H, recipe, None, uniforms)
            .expect("GPU adaptive RAW grade");
        let diff = max_u8_diff(&gpu, &cpu);
        assert!(
            diff <= MAX_PARITY_LSB,
            "ISO={} denoise_c={} grain={} GPU vs CPU parity drifted by {diff} LSB",
            recipe.iso,
            recipe.denoise_chroma,
            recipe.grain_amount
        );
    }
    cpu
}

fn assert_high_iso_grain_attenuation(
    pipeline: Option<&FilmicComputePipeline>,
    clean_plane: &[[f32; 3]],
) {
    let raw_grain_recipe = |iso: u32| FilmRecipe {
        iso,
        denoise_chroma: 0.0,
        denoise_luma: 0.0,
        grain_amount: TEST_RAW_GRAIN_AMOUNT,
        grain_roughness: TEST_RAW_GRAIN_ROUGHNESS,
        grain_color_correlation: 1.0,
        vignette_amount: 0.0,
        time: TEST_GRAIN_TIME_SEC,
        ..FilmRecipe::default().for_raw_input()
    };
    let grain_base =
        eval_raw_noise_parity_pair(pipeline, clean_plane, &raw_grain_recipe(ISO_100), None);
    let grain_low =
        eval_raw_noise_parity_pair(pipeline, clean_plane, &raw_grain_recipe(ISO_400), None);
    let grain_high =
        eval_raw_noise_parity_pair(pipeline, clean_plane, &raw_grain_recipe(ISO_3200), None);
    let grain_extreme =
        eval_raw_noise_parity_pair(pipeline, clean_plane, &raw_grain_recipe(ISO_6400), None);
    assert_eq!(
        grain_base, grain_low,
        "Synthetic grain at ISO 100 and ISO 400 must remain bit-identical"
    );
    let rms_base = interior_luma_rms(&grain_base, NOISE_W, NOISE_H);
    let rms_high = interior_luma_rms(&grain_high, NOISE_W, NOISE_H);
    let rms_extreme = interior_luma_rms(&grain_extreme, NOISE_W, NOISE_H);
    assert!(
        rms_high < rms_base * HIGH_ISO_GRAIN_RMS_RATIO_CEIL
            && rms_extreme < rms_high * HIGH_ISO_GRAIN_RMS_RATIO_CEIL
            && rms_extreme > MIN_RETAINED_GRAIN_RMS,
        "High-ISO RAW synthetic grain must attenuate smoothly: rms_base={rms_base:.5}, rms_high={rms_high:.5}, rms_extreme={rms_extreme:.5}"
    );

    let rgb_base = eval_raw_noise_parity_pair(
        pipeline,
        clean_plane,
        &raw_grain_recipe(ISO_100).for_rgb_input(),
        None,
    );
    let rgb_extreme = eval_raw_noise_parity_pair(
        pipeline,
        clean_plane,
        &raw_grain_recipe(ISO_6400).for_rgb_input(),
        None,
    );
    assert_eq!(
        rgb_base, rgb_extreme,
        "Display-referred is_raw=0 synthetic grain must stay invariant across ISO"
    );
}

fn build_noisy_raw_plane() -> Vec<[f32; RGB_CHANNELS]> {
    let px_total = (NOISE_W as usize) * (NOISE_H as usize);
    let mut noisy_plane = Vec::with_capacity(px_total);
    for idx in 0..px_total {
        let i = u32::try_from(idx).expect("idx fits u32");
        let nr = pcg_signed_unit(i, NOISE_SALT_R) * SYNTH_NOISE_AMPLITUDE;
        let ng = pcg_signed_unit(i, NOISE_SALT_G) * SYNTH_NOISE_AMPLITUDE;
        let nb = pcg_signed_unit(i, NOISE_SALT_B) * SYNTH_NOISE_AMPLITUDE;
        noisy_plane.push([
            (FLAT_MID_LINEAR + nr).clamp(LINEAR_NOISE_MIN, 1.0),
            (FLAT_MID_LINEAR + ng).clamp(LINEAR_NOISE_MIN, 1.0),
            (FLAT_MID_LINEAR + nb).clamp(LINEAR_NOISE_MIN, 1.0),
        ]);
    }
    noisy_plane
}

#[test]
fn high_iso_raw_adaptive_chroma_nr_and_grain_attenuation_with_gpu_cpu_parity() {
    const ISO_NORM_BASE: f32 = 1.0;
    const ISO_NORM_LOW: f32 = 4.0;
    const ISO_NORM_HIGH: f32 = 32.0;
    const ISO_NORM_EXTREME: f32 = 64.0;
    let floor_base = FilmSimUniforms::compute_raw_adaptive_chroma_nr_floor(0.0, ISO_NORM_BASE);
    let floor_low = FilmSimUniforms::compute_raw_adaptive_chroma_nr_floor(0.0, ISO_NORM_LOW);
    let floor_high = FilmSimUniforms::compute_raw_adaptive_chroma_nr_floor(0.0, ISO_NORM_HIGH);
    let floor_extreme =
        FilmSimUniforms::compute_raw_adaptive_chroma_nr_floor(0.0, ISO_NORM_EXTREME);
    assert!(floor_base == 0.0 && floor_low == 0.0);
    assert!(floor_high > MIN_ISO3200_FLOOR_CHECK && floor_extreme > floor_high);

    let scale_base = FilmSimUniforms::compute_raw_adaptive_grain_scale(0.0, ISO_NORM_BASE);
    let scale_low = FilmSimUniforms::compute_raw_adaptive_grain_scale(0.0, ISO_NORM_LOW);
    let scale_high = FilmSimUniforms::compute_raw_adaptive_grain_scale(0.0, ISO_NORM_HIGH);
    let scale_extreme = FilmSimUniforms::compute_raw_adaptive_grain_scale(0.0, ISO_NORM_EXTREME);
    assert!((scale_base - 1.0).abs() <= f32::EPSILON && (scale_low - 1.0).abs() <= f32::EPSILON);
    assert!(scale_high < MAX_ISO3200_GRAIN_SCALE_CHECK && scale_extreme < scale_high);

    let noisy_plane = build_noisy_raw_plane();
    let clean_plane = vec![[FLAT_MID_LINEAR; RGB_CHANNELS]; noisy_plane.len()];
    let pipeline = gpu_pipeline_if_available();
    let raw_nr_recipe = |iso: u32, denoise_chroma: f32| FilmRecipe {
        iso,
        denoise_chroma,
        denoise_luma: 0.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    let out_base = eval_raw_noise_parity_pair(
        pipeline.as_ref(),
        &noisy_plane,
        &raw_nr_recipe(ISO_100, 0.0),
        None,
    );
    let out_low = eval_raw_noise_parity_pair(
        pipeline.as_ref(),
        &noisy_plane,
        &raw_nr_recipe(ISO_400, 0.0),
        None,
    );
    let out_high = eval_raw_noise_parity_pair(
        pipeline.as_ref(),
        &noisy_plane,
        &raw_nr_recipe(ISO_3200, 0.0),
        None,
    );
    let out_extreme = eval_raw_noise_parity_pair(
        pipeline.as_ref(),
        &noisy_plane,
        &raw_nr_recipe(ISO_6400, 0.0),
        None,
    );
    let out_user75 = eval_raw_noise_parity_pair(
        pipeline.as_ref(),
        &noisy_plane,
        &raw_nr_recipe(ISO_3200, TEST_EXPLICIT_USER_CHROMA_NR),
        None,
    );
    let high_noise_model = DngNoiseModel::from_metadata_or_iso(
        Some((ISO_3200_EQUIV_NOISE_A, ISO_3200_EQUIV_NOISE_B)),
        Some(ISO_100),
        ISO_100,
    );
    let out_dng_noise = eval_raw_noise_parity_pair(
        pipeline.as_ref(),
        &noisy_plane,
        &raw_nr_recipe(ISO_100, 0.0),
        Some(high_noise_model),
    );

    assert_eq!(
        out_base, out_low,
        "ISO 100 and ISO 400 RAWs with denoise_chroma=0 must remain bit-identical"
    );
    let var_base = interior_opponent_chroma_variance(&out_base, NOISE_W, NOISE_H);
    let var_high = interior_opponent_chroma_variance(&out_high, NOISE_W, NOISE_H);
    let var_extreme = interior_opponent_chroma_variance(&out_extreme, NOISE_W, NOISE_H);
    let var_user75 = interior_opponent_chroma_variance(&out_user75, NOISE_W, NOISE_H);
    let var_dng_noise = interior_opponent_chroma_variance(&out_dng_noise, NOISE_W, NOISE_H);
    assert!(
        var_high < var_base * HIGH_ISO_CHROMA_VAR_RATIO_CEIL && var_extreme < var_high,
        "High-ISO automatic chroma NR floor must reduce chroma noise smoothly: var_base={var_base:.6}, var_high={var_high:.6}, var_extreme={var_extreme:.6}"
    );
    assert!(
        var_dng_noise < var_base * HIGH_ISO_CHROMA_VAR_RATIO_CEIL,
        "High calibrated DngNoiseModel must engage chroma NR floor even at nominal ISO 100: var_base={var_base:.6}, var_dng={var_dng_noise:.6}"
    );
    assert!(
        var_user75 < var_high * USER_NR_CHROMA_VAR_RATIO_CEIL,
        "Explicit user denoise_chroma={TEST_EXPLICIT_USER_CHROMA_NR} must override automatic floor: var_user75={var_user75:.6}, var_high={var_high:.6}"
    );

    assert_high_iso_grain_attenuation(pipeline.as_ref(), &clean_plane);
}
