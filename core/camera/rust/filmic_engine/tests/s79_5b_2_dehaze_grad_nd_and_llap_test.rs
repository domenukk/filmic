//! Wave `S79.5b-2` integration verification:
//! - Dark-Channel Patch-Min + He–Sun–Tang `O(N)` Guided-Filter Dehaze & negative fog synthesis
//!   (standalone + full RGB8 / `SceneLinearRec2020` / tiled / 16-bit `grade_f32` / `exposure_match`
//!   GPU↔CPU `<= 1 LSB` parity, zero dark-halo rings, zero legacy double-apply, `0-ULP` identity).
//! - Oriented Beer–Lambert Graduated ND / Color Glass Filter (`grad_nd`: exact optical attenuation,
//!   rotated angles `0°/45°/-90°/180°`, colored warming tint, hard edge, `0-LSB` tile seam parity,
//!   `grade_f32` + `exposure_match` parity, `0-ULP` identity).
//! - Optional Fast Local Laplacian Pyramid (`llap`, Paris–Hasinoff–Kautz 2011 / Aubry et al. 2014):
//!   `0-ULP` identity, independent fine/medium/coarse/shadow/highlight behavioral sensitivity,
//!   `< 2%` step-edge halo overshoot on GPU & CPU, odd dims / non-finite / HDR survival, and full
//!   pipeline / tiled / `grade_f32` / `exposure_match` / combined-chain GPU↔CPU `<= 1 LSB` parity.
//! - `FilmSimUniforms` 256 B budget, JSON backward-compatibility, `SparseRecipeDelta`, keyframe
//!   interpolation (including shortest-arc angle wrap), and prebaked SPIR-V shader points.

mod s79_5b_2_test_support;

use filmic_engine::{
    color_science::{
        GuidedDehazeStageConfig, LocalLaplacianStageConfig, MultiscalePyramidDomain,
        NegativeScanConfig, OpticalMistProfile, apply_guided_dehaze_and_grad_nd_in_place_cpu,
        apply_local_laplacian_cpu,
    },
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS},
    cpu_reference::{
        cpu_grade_rgb_reference, cpu_grade_rgb_tiled_with_uniforms_reference,
        cpu_grade_rgb_to_rgb_f32, cpu_grade_scene_rec2020_plane_to_rgb_f32,
        cpu_grade_scene_rec2020_plane_with_noise_reference,
    },
    gpu_compute_kernels::{FILM_SIM_UNIFORMS_BYTES, FilmSimUniforms},
    optics::{backproject_tile_source_roi, required_source_blur_halo_px},
    recipe::{
        DehazeMode, FilmRecipe, GraduatedNdRecipe, LocalContrastMode, LocalLaplacianConfig,
        SparseRecipeDelta, sanitize_recipe,
    },
    shaders::shader_bindings::embedded,
    tiling::{
        cpu_grade_rgb_tiled_with_limit_reference,
        cpu_grade_scene_rec2020_plane_tiled_with_limit_reference,
        expand_and_align_roi_for_pyramid_bounded, plan_tiles_for_recipe,
    },
    video_pipeline::lerp_film_recipe,
};
use s79_5b_2_test_support::{
    BAND_H, BAND_W, BAYER_TEST_BLACK_LEVEL, MAX_HALO_OVERSHOOT_FRAC, MAX_PARITY_LSB,
    MAX_SKY_HALO_RING_DROP, MAX_STANDALONE_DEHAZE_F32_DIFF, MAX_STANDALONE_GRAD_ND_F32_DIFF,
    MAX_STANDALONE_LLAP_F32_DIFF, NEG_SCAN_DMIN, ODD_H, ODD_W, SKY_BOTTOM_Y, SKY_SPLIT_H,
    SKY_SPLIT_W, SMALL_TILE_BINDING_BYTES, TEST_H, TEST_W, TILED_H, TILED_W,
    build_checkerboard_linear, build_hazy_cityscape_linear, build_sine_wave_linear,
    build_sky_strip_dark_ground_linear, build_step_edge_linear, build_uniform_linear,
    clean_neutral_recipe, encode_negative_scan_plane, interior_luma_mean, interior_luma_std,
    linear_plane_to_srgb8, max_abs_f32_plane, max_abs_lsb, max_tile_source_roi_y, recipe_with_llap,
    rgb_f32_to_u8_rounded, shared_pipeline, step_edge_overshoot_fractions,
};

const EXPECTED_UBO_BYTES: usize = 256;
const EXPECTED_SHADER_PASS_POINTS: usize = 8;
const DEHAZE_STRENGTH_POS: f32 = 0.72;
const DEHAZE_STRENGTH_FOG: f32 = -0.65;
const GRAD_ND_STOPS_TWO: f32 = 2.0;
const GRAD_ND_TOL: f32 = 2.0e-3;
const FLOAT_EQ_TOL: f32 = 1.0e-5;
const WARM_TINT_RGB: [f32; RGB_CHANNELS] = [0.45, 0.25, 0.0];
const PROBE_EV_LOW: f32 = -0.45;
const PROBE_EV_HIGH: f32 = 0.55;
const PROBE_CONTRAST_LOW: f32 = 0.92;
const PROBE_CONTRAST_HIGH: f32 = 1.18;

fn linear_llap_stage(params: LocalLaplacianConfig) -> LocalLaplacianStageConfig {
    LocalLaplacianStageConfig {
        domain: MultiscalePyramidDomain::Linear,
        luma_weights: [LUMA_R, LUMA_G, LUMA_B],
        params,
        negative_scan: NegativeScanConfig::DISABLED,
    }
}

#[test]
fn guided_dehaze_hazy_scene_gpu_cpu_parity_zero_halo_and_no_legacy_double_apply() {
    let pipeline = shared_pipeline();
    let plane = build_hazy_cityscape_linear(TEST_W, TEST_H);
    let base = clean_neutral_recipe().for_raw_input();
    let dehaze_recipe = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: DEHAZE_STRENGTH_POS,
        ..base.clone()
    };

    let cfg = GuidedDehazeStageConfig::from_recipe(
        &dehaze_recipe,
        (0, 0),
        (TEST_W, TEST_H),
        NegativeScanConfig::DISABLED,
        None,
    );
    let mut cpu_f32 = plane.clone();
    apply_guided_dehaze_and_grad_nd_in_place_cpu(&mut cpu_f32, TEST_W, TEST_H, &cfg);
    let gpu_f32 = pipeline
        .apply_guided_dehaze_and_grad_nd_f32(&plane, TEST_W, TEST_H, &cfg)
        .expect("GPU standalone guided_dehaze");
    let f32_diff = max_abs_f32_plane(&gpu_f32, &cpu_f32);
    assert!(
        f32_diff <= MAX_STANDALONE_DEHAZE_F32_DIFF,
        "standalone guided_dehaze GPU↔CPU max diff {f32_diff} > {MAX_STANDALONE_DEHAZE_F32_DIFF}"
    );

    let fg_before = interior_luma_mean(&plane, TEST_W, TEST_H, (8, TEST_W - 8, 42, TEST_H - 4));
    let fg_after = interior_luma_mean(&gpu_f32, TEST_W, TEST_H, (8, TEST_W - 8, 42, TEST_H - 4));
    assert!(
        fg_after < fg_before - 0.05,
        "dehaze must remove foreground veil: before={fg_before:.4}, after={fg_after:.4}"
    );

    let bldg_x0 = TEST_W / 3;
    let sky_far = interior_luma_mean(&gpu_f32, TEST_W, TEST_H, (2, 12, 16, 34));
    let sky_near_edge =
        interior_luma_mean(&gpu_f32, TEST_W, TEST_H, (bldg_x0 - 4, bldg_x0, 16, 34));
    assert!(
        (sky_far - sky_near_edge) < f64::from(MAX_SKY_HALO_RING_DROP),
        "guided dehaze dark-halo ring near building edge: far={sky_far:.4}, near={sky_near_edge:.4}"
    );

    let gpu_rgb = pipeline
        .process_scene_rec2020_plane_with_noise(&plane, TEST_W, TEST_H, &dehaze_recipe, None, None)
        .expect("GPU scene_rec2020 guided_dehaze");
    let cpu_rgb = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &plane,
        TEST_W,
        TEST_H,
        &dehaze_recipe,
        None,
        None,
    );
    assert!(max_abs_lsb(&gpu_rgb, &cpu_rgb) <= MAX_PARITY_LSB);

    let no_double_gpu = pipeline
        .process_scene_rec2020_plane_with_noise(&gpu_f32, TEST_W, TEST_H, &base, None, None)
        .expect("GPU pre-dehazed baseline");
    assert!(
        max_abs_lsb(&gpu_rgb, &no_double_gpu) <= MAX_PARITY_LSB,
        "legacy dehaze appears double-applied"
    );

    let export_f32 =
        cpu_grade_scene_rec2020_plane_to_rgb_f32(plane, TEST_W, TEST_H, &dehaze_recipe, None, None);
    let export_u8 = rgb_f32_to_u8_rounded(&export_f32);
    assert!(max_abs_lsb(&gpu_rgb, &export_u8) <= MAX_PARITY_LSB);
}

#[test]
fn guided_dehaze_fog_synthesis_odd_dims_nonfinite_and_zero_ulp_identity() {
    let pipeline = shared_pipeline();
    let base = clean_neutral_recipe().for_raw_input();

    let mut plane = build_hazy_cityscape_linear(ODD_W, ODD_H);
    plane[0] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    plane[1] = [-0.25, -0.10, 0.15];
    let fog_recipe = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: DEHAZE_STRENGTH_FOG,
        ..base.clone()
    };
    let fog_cfg = GuidedDehazeStageConfig::from_recipe(
        &fog_recipe,
        (0, 0),
        (ODD_W, ODD_H),
        NegativeScanConfig::DISABLED,
        None,
    );
    let mut cpu_fog = plane.clone();
    apply_guided_dehaze_and_grad_nd_in_place_cpu(&mut cpu_fog, ODD_W, ODD_H, &fog_cfg);
    let gpu_fog = pipeline
        .apply_guided_dehaze_and_grad_nd_f32(&plane, ODD_W, ODD_H, &fog_cfg)
        .expect("GPU standalone fog synthesis");
    for px in &gpu_fog {
        assert!(px.iter().all(|v| v.is_finite() && *v >= 0.0));
    }
    assert!(max_abs_f32_plane(&gpu_fog, &cpu_fog) <= MAX_STANDALONE_DEHAZE_F32_DIFF);

    let clean_rgb8 = linear_plane_to_srgb8(&build_hazy_cityscape_linear(ODD_W, ODD_H));
    let rgb_fog_recipe = fog_recipe.for_rgb_input();
    let gpu_rgb_fog = pipeline
        .process_rgb(&clean_rgb8, ODD_W, ODD_H, &rgb_fog_recipe, None)
        .expect("GPU RGB8 fog");
    let cpu_rgb_fog = cpu_grade_rgb_reference(&clean_rgb8, ODD_W, ODD_H, &rgb_fog_recipe, None);
    assert!(max_abs_lsb(&gpu_rgb_fog, &cpu_rgb_fog) <= MAX_PARITY_LSB);

    let zero_guided = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.0,
        ..base.for_rgb_input()
    };
    let legacy_zero = base.for_rgb_input();
    let gpu_zero = pipeline
        .process_rgb(&clean_rgb8, ODD_W, ODD_H, &zero_guided, None)
        .expect("GPU zero guided dehaze");
    let gpu_base = pipeline
        .process_rgb(&clean_rgb8, ODD_W, ODD_H, &legacy_zero, None)
        .expect("GPU legacy baseline");
    assert_eq!(
        gpu_zero, gpu_base,
        "zero guided dehaze must be 0-ULP identical to baseline"
    );
}

#[test]
fn graduated_nd_beer_lambert_attenuation_angles_and_tint_parity() {
    let pipeline = shared_pipeline();
    let uniform = build_uniform_linear(TEST_W, TEST_H, [0.80, 0.80, 0.80]);
    let base = clean_neutral_recipe().for_raw_input();

    let neutral_nd = GraduatedNdRecipe {
        density_stops: GRAD_ND_STOPS_TWO,
        anchor_x: 0.5,
        anchor_y: 0.5,
        angle_deg: 0.0,
        softness: 0.25,
        tint_rgb: [0.0, 0.0, 0.0],
    };
    let nd_recipe = FilmRecipe {
        graduated_nd: Some(neutral_nd),
        ..base.clone()
    };
    let cfg = GuidedDehazeStageConfig::from_recipe(
        &nd_recipe,
        (0, 0),
        (TEST_W, TEST_H),
        NegativeScanConfig::DISABLED,
        None,
    );
    let mut cpu_out = uniform.clone();
    apply_guided_dehaze_and_grad_nd_in_place_cpu(&mut cpu_out, TEST_W, TEST_H, &cfg);
    let gpu_out = pipeline
        .apply_guided_dehaze_and_grad_nd_f32(&uniform, TEST_W, TEST_H, &cfg)
        .expect("GPU standalone grad_nd");
    assert!(max_abs_f32_plane(&gpu_out, &cpu_out) <= MAX_STANDALONE_GRAD_ND_F32_DIFF);

    let mid_x = (TEST_W as usize) / 2;
    let w_us = TEST_W as usize;
    let h_us = TEST_H as usize;
    let top_px = gpu_out[mid_x][1];
    let bot_px = gpu_out[(h_us - 1) * w_us + mid_x][1];
    let mid_avg = f32::midpoint(
        gpu_out[(h_us / 2 - 1) * w_us + mid_x][1],
        gpu_out[(h_us / 2) * w_us + mid_x][1],
    );
    assert!(
        (top_px - 0.20).abs() < GRAD_ND_TOL,
        "top 2-stop expected 0.20, got {top_px}"
    );
    assert!(
        (bot_px - 0.80).abs() < GRAD_ND_TOL,
        "bottom clear expected 0.80, got {bot_px}"
    );
    assert!(
        (mid_avg - 0.40).abs() < 0.02,
        "anchor midpoint expected ~0.40, got {mid_avg}"
    );

    for (angle_deg, softness) in [
        (0.0_f32, 0.30_f32),
        (45.0, 0.20),
        (-90.0, 0.15),
        (180.0, 0.0),
    ] {
        let tinted = GraduatedNdRecipe {
            density_stops: 1.8,
            anchor_x: 0.45,
            anchor_y: 0.55,
            angle_deg,
            softness,
            tint_rgb: WARM_TINT_RGB,
        };
        let r_tinted = FilmRecipe {
            graduated_nd: Some(tinted),
            ..base.clone()
        };
        let t_cfg = GuidedDehazeStageConfig::from_recipe(
            &r_tinted,
            (0, 0),
            (TEST_W, TEST_H),
            NegativeScanConfig::DISABLED,
            None,
        );
        let mut c_rot = uniform.clone();
        apply_guided_dehaze_and_grad_nd_in_place_cpu(&mut c_rot, TEST_W, TEST_H, &t_cfg);
        let g_rot = pipeline
            .apply_guided_dehaze_and_grad_nd_f32(&uniform, TEST_W, TEST_H, &t_cfg)
            .expect("GPU rotated tinted grad_nd");
        assert!(max_abs_f32_plane(&g_rot, &c_rot) <= MAX_STANDALONE_GRAD_ND_F32_DIFF);
        let max_rb_delta = g_rot.iter().map(|p| p[0] - p[2]).fold(0.0_f32, f32::max);
        assert!(
            max_rb_delta > 0.12,
            "warming tint R-B delta too small: {max_rb_delta}"
        );
    }
}

#[test]
fn graduated_nd_rgb8_export_and_zero_ulp_identity() {
    let pipeline = shared_pipeline();
    let rgb_in = linear_plane_to_srgb8(&build_hazy_cityscape_linear(TEST_W, TEST_H));
    let base_rgb = clean_neutral_recipe().for_rgb_input();
    let rgb_nd_recipe = FilmRecipe {
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 1.6,
            anchor_x: 0.5,
            anchor_y: 0.45,
            angle_deg: 35.0,
            softness: 0.25,
            tint_rgb: WARM_TINT_RGB,
        }),
        ..base_rgb.clone()
    };
    let gpu_rgb = pipeline
        .process_rgb(&rgb_in, TEST_W, TEST_H, &rgb_nd_recipe, None)
        .expect("GPU RGB8 grad_nd");
    let cpu_rgb = cpu_grade_rgb_reference(&rgb_in, TEST_W, TEST_H, &rgb_nd_recipe, None);
    assert!(max_abs_lsb(&gpu_rgb, &cpu_rgb) <= MAX_PARITY_LSB);

    let export_u8 = rgb_f32_to_u8_rounded(&cpu_grade_rgb_to_rgb_f32(
        &rgb_in,
        TEST_W,
        TEST_H,
        &rgb_nd_recipe,
        None,
    ));
    assert!(max_abs_lsb(&gpu_rgb, &export_u8) <= MAX_PARITY_LSB);

    let zero_nd = FilmRecipe {
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 0.0,
            ..GraduatedNdRecipe::default()
        }),
        ..base_rgb.clone()
    };
    let gpu_zero = pipeline
        .process_rgb(&rgb_in, TEST_W, TEST_H, &zero_nd, None)
        .expect("GPU zero grad_nd");
    let gpu_none = pipeline
        .process_rgb(&rgb_in, TEST_W, TEST_H, &base_rgb, None)
        .expect("GPU none grad_nd");
    assert_eq!(
        gpu_zero, gpu_none,
        "density_stops==0 must be 0-ULP identical to None"
    );
}

#[test]
fn fast_local_laplacian_multiband_frequency_selectivity_gpu_and_cpu() {
    let pipeline = shared_pipeline();
    let fine_pat = build_checkerboard_linear(BAND_W, BAND_H, 2, 0.35, 0.06);
    let med_pat = build_sine_wave_linear(BAND_W, BAND_H, 16.0, 0.35, 0.08);
    let coarse_pat = build_sine_wave_linear(BAND_W, BAND_H, 64.0, 0.35, 0.08);
    let fine_base = interior_luma_std(&fine_pat, BAND_W, BAND_H, 8);
    let med_base = interior_luma_std(&med_pat, BAND_W, BAND_H, 12);
    let coarse_base = interior_luma_std(&coarse_pat, BAND_W, BAND_H, 12);

    let cfg_fine = linear_llap_stage(LocalLaplacianConfig {
        detail_fine: 1.0,
        edge_sigma: 0.25,
        ..LocalLaplacianConfig::default()
    });
    let cfg_med = linear_llap_stage(LocalLaplacianConfig {
        detail_medium: 1.0,
        edge_sigma: 0.25,
        ..LocalLaplacianConfig::default()
    });
    let cfg_coarse = linear_llap_stage(LocalLaplacianConfig {
        detail_coarse: 1.0,
        edge_sigma: 0.25,
        ..LocalLaplacianConfig::default()
    });

    let gpu_fine_on_fine = pipeline
        .apply_local_laplacian_f32(&fine_pat, BAND_W, BAND_H, &cfg_fine)
        .expect("GPU llap fine on fine");
    let cpu_fine_on_fine = apply_local_laplacian_cpu(&fine_pat, BAND_W, BAND_H, &cfg_fine);
    assert!(
        max_abs_f32_plane(&gpu_fine_on_fine, &cpu_fine_on_fine) <= MAX_STANDALONE_LLAP_F32_DIFF
    );

    let gpu_fine_on_coarse = pipeline
        .apply_local_laplacian_f32(&coarse_pat, BAND_W, BAND_H, &cfg_fine)
        .expect("GPU llap fine on coarse");
    let gpu_med_on_med = pipeline
        .apply_local_laplacian_f32(&med_pat, BAND_W, BAND_H, &cfg_med)
        .expect("GPU llap med on med");
    let gpu_coarse_on_coarse = pipeline
        .apply_local_laplacian_f32(&coarse_pat, BAND_W, BAND_H, &cfg_coarse)
        .expect("GPU llap coarse on coarse");
    let gpu_coarse_on_fine = pipeline
        .apply_local_laplacian_f32(&fine_pat, BAND_W, BAND_H, &cfg_coarse)
        .expect("GPU llap coarse on fine");

    let fine_gain = interior_luma_std(&gpu_fine_on_fine, BAND_W, BAND_H, 8) / fine_base;
    let fine_leak_to_coarse =
        (interior_luma_std(&gpu_fine_on_coarse, BAND_W, BAND_H, 12) / coarse_base - 1.0).abs();
    let med_gain = interior_luma_std(&gpu_med_on_med, BAND_W, BAND_H, 12) / med_base;
    let coarse_gain = interior_luma_std(&gpu_coarse_on_coarse, BAND_W, BAND_H, 12) / coarse_base;
    let coarse_leak_to_fine =
        (interior_luma_std(&gpu_coarse_on_fine, BAND_W, BAND_H, 8) / fine_base - 1.0).abs();
    assert!(
        fine_gain > 1.25,
        "detail_fine gain too small: {fine_gain:.3}"
    );
    assert!(
        fine_leak_to_coarse < 0.08,
        "detail_fine leaked onto 64px wave: {fine_leak_to_coarse:.3}"
    );
    assert!(
        med_gain > 1.20,
        "detail_medium gain too small: {med_gain:.3}"
    );
    assert!(
        coarse_gain > 1.15,
        "detail_coarse gain too small: {coarse_gain:.3}"
    );
    assert!(
        coarse_leak_to_fine < 0.08,
        "detail_coarse leaked onto 2px checkerboard: {coarse_leak_to_fine:.3}"
    );
}

#[test]
fn fast_local_laplacian_step_edge_halo_shadow_lift_and_highlight_pull() {
    let pipeline = shared_pipeline();
    let step = build_step_edge_linear(BAND_W, 32);
    let step_cfg = linear_llap_stage(LocalLaplacianConfig {
        detail_fine: 1.0,
        detail_medium: 1.0,
        edge_sigma: 0.20,
        ..LocalLaplacianConfig::default()
    });
    let gpu_step = pipeline
        .apply_local_laplacian_f32(&step, BAND_W, 32, &step_cfg)
        .expect("GPU llap step edge");
    let cpu_step = apply_local_laplacian_cpu(&step, BAND_W, 32, &step_cfg);
    assert!(max_abs_f32_plane(&gpu_step, &cpu_step) <= MAX_STANDALONE_LLAP_F32_DIFF);
    let (hi_over, lo_over) = step_edge_overshoot_fractions(&gpu_step, BAND_W, 32);
    assert!(
        hi_over < MAX_HALO_OVERSHOOT_FRAC && lo_over < MAX_HALO_OVERSHOOT_FRAC,
        "GPU step-edge halo exceeded 2%: hi={hi_over:.4}, lo={lo_over:.4}"
    );

    let cfg_shadow = linear_llap_stage(LocalLaplacianConfig {
        shadow_lift: 0.80,
        edge_sigma: 0.22,
        ..LocalLaplacianConfig::default()
    });
    let gpu_sh = pipeline
        .apply_local_laplacian_f32(&step, BAND_W, 32, &cfg_shadow)
        .expect("GPU llap shadow_lift");
    let cpu_sh = apply_local_laplacian_cpu(&step, BAND_W, 32, &cfg_shadow);
    assert!(max_abs_f32_plane(&gpu_sh, &cpu_sh) <= MAX_STANDALONE_LLAP_F32_DIFF);
    let dark_lifted = interior_luma_mean(&gpu_sh, BAND_W, 32, (8, 48, 4, 28));
    let bright_after_sh = interior_luma_mean(&gpu_sh, BAND_W, 32, (80, 120, 4, 28));
    assert!(
        dark_lifted > 0.062,
        "shadow_lift dark half too low: {dark_lifted:.4}"
    );
    assert!(
        (bright_after_sh - 0.85).abs() < 0.05,
        "shadow_lift shifted bright half: {bright_after_sh:.4}"
    );

    let cfg_hi = linear_llap_stage(LocalLaplacianConfig {
        highlight_pull: 0.80,
        edge_sigma: 0.22,
        ..LocalLaplacianConfig::default()
    });
    let gpu_hi = pipeline
        .apply_local_laplacian_f32(&step, BAND_W, 32, &cfg_hi)
        .expect("GPU llap highlight_pull");
    let cpu_hi = apply_local_laplacian_cpu(&step, BAND_W, 32, &cfg_hi);
    assert!(max_abs_f32_plane(&gpu_hi, &cpu_hi) <= MAX_STANDALONE_LLAP_F32_DIFF);
    let bright_pulled = interior_luma_mean(&gpu_hi, BAND_W, 32, (80, 120, 4, 28));
    let dark_after_hi = interior_luma_mean(&gpu_hi, BAND_W, 32, (8, 48, 4, 28));
    assert!(
        bright_pulled < 0.70,
        "highlight_pull bright half too high: {bright_pulled:.4}"
    );
    assert!(
        (dark_after_hi - 0.05).abs() < 0.02,
        "highlight_pull shifted dark half: {dark_after_hi:.4}"
    );
}

#[test]
fn fast_local_laplacian_odd_dims_hdr_nonfinite_zero_ulp_and_grade_f32_parity() {
    let pipeline = shared_pipeline();
    let mut odd = build_hazy_cityscape_linear(ODD_W, ODD_H);
    odd[0] = [f32::NAN, f32::INFINITY, f32::NEG_INFINITY];
    odd[1] = [-0.4, -0.2, 0.1];
    let hdr_idx = (ODD_H as usize / 2) * (ODD_W as usize) + (ODD_W as usize / 2);
    odd[hdr_idx] = [3.6, 2.9, 2.4];

    let llap_params = LocalLaplacianConfig {
        detail_fine: 0.65,
        detail_medium: 0.45,
        detail_coarse: 0.30,
        edge_sigma: 0.22,
        shadow_lift: 0.25,
        highlight_pull: 0.20,
    };
    let stage_cfg = linear_llap_stage(llap_params);
    let gpu_f32 = pipeline
        .apply_local_laplacian_f32(&odd, ODD_W, ODD_H, &stage_cfg)
        .expect("GPU odd-dim HDR llap");
    let cpu_f32 = apply_local_laplacian_cpu(&odd, ODD_W, ODD_H, &stage_cfg);
    for px in &gpu_f32 {
        assert!(px.iter().all(|v| v.is_finite() && *v >= 0.0));
    }
    assert!(
        gpu_f32[hdr_idx][0] > 1.4,
        "HDR specular clipped on GPU: {:?}",
        gpu_f32[hdr_idx]
    );
    assert!(max_abs_f32_plane(&gpu_f32, &cpu_f32) <= MAX_STANDALONE_LLAP_F32_DIFF);

    let clean_plane = build_hazy_cityscape_linear(ODD_W, ODD_H);
    let base_raw = clean_neutral_recipe().for_raw_input();
    let llap_raw = recipe_with_llap(&base_raw, llap_params);
    let gpu_rgb = pipeline
        .process_scene_rec2020_plane_with_noise(&clean_plane, ODD_W, ODD_H, &llap_raw, None, None)
        .expect("GPU scene_rec2020 llap");
    let cpu_rgb = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &clean_plane,
        ODD_W,
        ODD_H,
        &llap_raw,
        None,
        None,
    );
    assert!(max_abs_lsb(&gpu_rgb, &cpu_rgb) <= MAX_PARITY_LSB);
    let export_u8 = rgb_f32_to_u8_rounded(&cpu_grade_scene_rec2020_plane_to_rgb_f32(
        clean_plane.clone(),
        ODD_W,
        ODD_H,
        &llap_raw,
        None,
        None,
    ));
    assert!(max_abs_lsb(&gpu_rgb, &export_u8) <= MAX_PARITY_LSB);

    let inactive_mode = FilmRecipe {
        local_contrast_mode: LocalContrastMode::EdgeAwarePyramid,
        local_laplacian_config: Some(llap_params),
        ..base_raw.clone()
    };
    let gpu_inactive = pipeline
        .process_scene_rec2020_plane_with_noise(
            &clean_plane,
            ODD_W,
            ODD_H,
            &inactive_mode,
            None,
            None,
        )
        .expect("GPU EdgeAwarePyramid baseline");
    let gpu_base = pipeline
        .process_scene_rec2020_plane_with_noise(&clean_plane, ODD_W, ODD_H, &base_raw, None, None)
        .expect("GPU clean baseline");
    assert_eq!(
        gpu_inactive, gpu_base,
        "EdgeAwarePyramid must ignore local_laplacian_config 0-ULP"
    );
}

#[test]
fn tiled_grad_nd_and_guided_dehaze_zero_seam_parity() {
    let pipeline = shared_pipeline();
    let plane = build_hazy_cityscape_linear(TILED_W, TILED_H);
    let rgb8 = linear_plane_to_srgb8(&plane);
    let base_rgb = clean_neutral_recipe().for_rgb_input();
    let base_raw = clean_neutral_recipe().for_raw_input();

    let grad_recipe = FilmRecipe {
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 1.75,
            anchor_x: 0.48,
            anchor_y: 0.52,
            angle_deg: 45.0,
            softness: 0.22,
            tint_rgb: WARM_TINT_RGB,
        }),
        ..base_rgb.clone()
    };
    let untiled_grad = pipeline
        .process_rgb(&rgb8, TILED_W, TILED_H, &grad_recipe, None)
        .expect("untiled GPU grad_nd");
    let tiled_grad = pipeline
        .grade_rgba_tiled(
            &rgb8,
            TILED_W,
            TILED_H,
            &grad_recipe,
            None,
            SMALL_TILE_BINDING_BYTES,
        )
        .expect("tiled GPU grad_nd");
    let tiled_grad_cpu = cpu_grade_rgb_tiled_with_limit_reference(
        &rgb8,
        TILED_W,
        TILED_H,
        &grad_recipe,
        None,
        SMALL_TILE_BINDING_BYTES,
    );
    assert_eq!(
        max_abs_lsb(&untiled_grad, &tiled_grad),
        0,
        "rotated grad_nd 0-LSB tile seam"
    );
    assert!(max_abs_lsb(&tiled_grad, &tiled_grad_cpu) <= MAX_PARITY_LSB);

    let dehaze_raw = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.65,
        ..base_raw
    };
    let untiled_dehaze = pipeline
        .process_scene_rec2020_plane_with_noise(&plane, TILED_W, TILED_H, &dehaze_raw, None, None)
        .expect("untiled GPU guided_dehaze");
    let tiled_dehaze = pipeline
        .grade_scene_rec2020_plane_tiled_with_noise(
            &plane,
            (TILED_W, TILED_H),
            &dehaze_raw,
            None,
            None,
            SMALL_TILE_BINDING_BYTES,
        )
        .expect("tiled GPU guided_dehaze");
    assert!(max_abs_lsb(&untiled_dehaze, &tiled_dehaze) <= MAX_PARITY_LSB);

    let dehaze_rgb = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.65,
        ..base_rgb
    };
    let u_rgb = FilmSimUniforms::from_recipe(&dehaze_rgb, (TILED_W, TILED_H), None);
    let gpu_tiled_rgb = pipeline
        .process_rgb_tiled_with_uniforms(
            &rgb8,
            (TILED_W, TILED_H),
            &dehaze_rgb,
            None,
            u_rgb,
            SMALL_TILE_BINDING_BYTES,
        )
        .expect("tiled uniforms GPU dehaze");
    let cpu_tiled_rgb = cpu_grade_rgb_tiled_with_uniforms_reference(
        &rgb8,
        (TILED_W, TILED_H),
        &dehaze_rgb,
        None,
        &u_rgb,
        SMALL_TILE_BINDING_BYTES,
    );
    assert!(max_abs_lsb(&gpu_tiled_rgb, &cpu_tiled_rgb) <= MAX_PARITY_LSB);
}

#[test]
fn tiled_fast_local_laplacian_matches_untiled_gpu() {
    let pipeline = shared_pipeline();
    let plane = build_hazy_cityscape_linear(TILED_W, TILED_H);
    let base_raw = clean_neutral_recipe().for_raw_input();
    let llap_raw = recipe_with_llap(
        &base_raw,
        LocalLaplacianConfig {
            detail_fine: 0.6,
            detail_medium: 0.4,
            detail_coarse: 0.25,
            edge_sigma: 0.22,
            shadow_lift: 0.2,
            highlight_pull: 0.15,
        },
    );
    let untiled_llap = pipeline
        .process_scene_rec2020_plane_with_noise(&plane, TILED_W, TILED_H, &llap_raw, None, None)
        .expect("untiled GPU llap");
    let tiled_llap = pipeline
        .grade_scene_rec2020_plane_tiled_with_noise(
            &plane,
            (TILED_W, TILED_H),
            &llap_raw,
            None,
            None,
            SMALL_TILE_BINDING_BYTES,
        )
        .expect("tiled GPU llap");
    assert!(
        max_abs_lsb(&untiled_llap, &tiled_llap) <= MAX_PARITY_LSB,
        "tiled vs untiled llap diff {} > {MAX_PARITY_LSB}",
        max_abs_lsb(&untiled_llap, &tiled_llap)
    );
}

#[test]
fn combined_pregrade_chain_with_negative_scan_gpu_cpu_parity() {
    let pipeline = shared_pipeline();
    let plane = build_hazy_cityscape_linear(TEST_W, TEST_H);
    let neg_plane = encode_negative_scan_plane(&plane);
    let neg_cfg = NegativeScanConfig::orange_mask_c41(NEG_SCAN_DMIN);
    let combined = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.55,
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 1.2,
            anchor_x: 0.5,
            anchor_y: 0.45,
            angle_deg: 20.0,
            softness: 0.30,
            tint_rgb: WARM_TINT_RGB,
        }),
        optical_mist_profile: OpticalMistProfile::ClassicMist,
        optical_mist_strength: 0.35,
        local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
        local_laplacian_config: Some(LocalLaplacianConfig {
            detail_fine: 0.55,
            detail_medium: 0.35,
            detail_coarse: 0.20,
            edge_sigma: 0.22,
            shadow_lift: 0.20,
            highlight_pull: 0.15,
        }),
        negative_scan_config: Some(neg_cfg),
        ..clean_neutral_recipe().for_raw_input()
    };
    let gpu_combined = pipeline
        .process_scene_rec2020_plane_with_noise(&neg_plane, TEST_W, TEST_H, &combined, None, None)
        .expect("GPU combined chain");
    let cpu_combined = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &neg_plane, TEST_W, TEST_H, &combined, None, None,
    );
    assert!(max_abs_lsb(&gpu_combined, &cpu_combined) <= MAX_PARITY_LSB);
}

#[test]
fn exposure_match_session_parity_with_dehaze_grad_nd_llap_and_dynamic_halation() {
    let pipeline = shared_pipeline();
    let plane = build_hazy_cityscape_linear(TEST_W, TEST_H);
    let neg_plane = encode_negative_scan_plane(&plane);
    let neg_cfg = NegativeScanConfig::orange_mask_c41(NEG_SCAN_DMIN);
    let base_raw = clean_neutral_recipe().for_raw_input();

    let session_cases: [(&str, &[[f32; RGB_CHANNELS]], FilmRecipe); 3] = [
        (
            "neg_scan_dehaze_grad_llap",
            &neg_plane,
            FilmRecipe {
                dehaze_mode: DehazeMode::DarkChannelGuided,
                dehaze_amount: 0.55,
                graduated_nd: Some(GraduatedNdRecipe::neutral(1.2, 0.45, 20.0, 0.30)),
                local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
                local_laplacian_config: Some(LocalLaplacianConfig {
                    detail_fine: 0.55,
                    detail_medium: 0.35,
                    detail_coarse: 0.20,
                    edge_sigma: 0.22,
                    shadow_lift: 0.20,
                    highlight_pull: 0.15,
                }),
                negative_scan_config: Some(neg_cfg),
                ..base_raw.clone()
            },
        ),
        (
            "guided_dehaze_plus_grad_nd",
            &plane,
            FilmRecipe {
                dehaze_mode: DehazeMode::DarkChannelGuided,
                dehaze_amount: 0.65,
                graduated_nd: Some(GraduatedNdRecipe::neutral(1.5, 0.5, 15.0, 0.25)),
                ..base_raw.clone()
            },
        ),
        (
            "dynamic_halation_plus_llap_and_dehaze",
            &plane,
            FilmRecipe {
                dehaze_mode: DehazeMode::DarkChannelGuided,
                dehaze_amount: 0.50,
                halation_amount: 0.45,
                local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
                local_laplacian_config: Some(LocalLaplacianConfig {
                    detail_fine: 0.50,
                    detail_medium: 0.35,
                    detail_coarse: 0.0,
                    edge_sigma: 0.22,
                    shadow_lift: 0.20,
                    highlight_pull: 0.15,
                }),
                ..base_raw
            },
        ),
    ];
    let probes = [
        (PROBE_EV_LOW, PROBE_CONTRAST_LOW),
        (PROBE_EV_HIGH, PROBE_CONTRAST_HIGH),
    ];
    for (label, src_plane, recipe_case) in session_cases {
        s79_5b_2_test_support::assert_exposure_match_probe_parity(
            pipeline,
            label,
            src_plane,
            &recipe_case,
            &probes,
        );
    }
}

#[test]
fn recipe_serde_sanitization_and_sparse_link_roundtrip() {
    assert_eq!(
        FILM_SIM_UNIFORMS_BYTES, EXPECTED_UBO_BYTES,
        "FilmSimUniforms must remain exact 256 bytes"
    );

    let legacy_sparse: SparseRecipeDelta =
        serde_json::from_str("{}").expect("empty sparse JSON deserialize");
    let from_sparse = legacy_sparse.into_recipe();
    assert_eq!(from_sparse.dehaze_mode, DehazeMode::LocalContrast);
    assert!(from_sparse.graduated_nd.is_none());
    assert_eq!(
        from_sparse.local_contrast_mode,
        LocalContrastMode::EdgeAwarePyramid
    );
    assert!(from_sparse.local_laplacian_config.is_none());

    let default_json = serde_json::to_string(&FilmRecipe::default()).expect("serialize default");
    let stripped_json = default_json
        .replace(",\"dehaze_mode\":\"LocalContrast\"", "")
        .replace(",\"graduated_nd\":null", "")
        .replace(",\"local_contrast_mode\":\"EdgeAwarePyramid\"", "")
        .replace(",\"local_laplacian_config\":null", "");
    assert!(!stripped_json.contains("\"dehaze_mode\""));
    assert!(!stripped_json.contains("\"graduated_nd\""));
    assert!(!stripped_json.contains("\"local_contrast_mode\""));
    assert!(!stripped_json.contains("\"local_laplacian_config\""));
    let legacy: FilmRecipe =
        serde_json::from_str(&stripped_json).expect("legacy FilmRecipe JSON deserialize");
    assert_eq!(legacy.dehaze_mode, DehazeMode::LocalContrast);
    assert!(legacy.graduated_nd.is_none());
    assert_eq!(
        legacy.local_contrast_mode,
        LocalContrastMode::EdgeAwarePyramid
    );
    assert!(legacy.local_laplacian_config.is_none());

    let dirty = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 99.0,
            anchor_x: -2.0,
            anchor_y: f32::NAN,
            angle_deg: 540.0,
            softness: 9.0,
            tint_rgb: [f32::INFINITY, -1.0, 2.0],
        }),
        local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
        local_laplacian_config: Some(LocalLaplacianConfig {
            detail_fine: 99.0,
            detail_medium: f32::NAN,
            detail_coarse: -99.0,
            edge_sigma: 0.0,
            shadow_lift: 10.0,
            highlight_pull: -10.0,
        }),
        ..FilmRecipe::default()
    };
    let clean = sanitize_recipe(dirty);
    let clean_nd = clean.graduated_nd.expect("sanitized grad_nd");
    assert!(clean_nd.density_stops <= lens_optics::MAX_GRAD_ND_STOPS);
    assert!(clean_nd.anchor_x.abs() < FLOAT_EQ_TOL);
    assert!((clean_nd.anchor_y - 0.5).abs() < FLOAT_EQ_TOL);
    assert!((-180.0..=180.0).contains(&clean_nd.angle_deg));
    let clean_llap = clean.local_laplacian_config.expect("sanitized llap");
    assert!((clean_llap.detail_fine - 2.0).abs() < FLOAT_EQ_TOL);
    assert!(clean_llap.detail_medium.abs() < FLOAT_EQ_TOL);
    assert!(clean_llap.edge_sigma >= 0.05 && clean_llap.shadow_lift <= 1.0);

    let reconstructed = SparseRecipeDelta::from_recipe(&clean).into_recipe();
    assert_eq!(reconstructed.dehaze_mode, clean.dehaze_mode);
    assert_eq!(reconstructed.graduated_nd, clean.graduated_nd);
    assert_eq!(reconstructed.local_contrast_mode, clean.local_contrast_mode);
    assert_eq!(
        reconstructed.local_laplacian_config,
        clean.local_laplacian_config
    );
}

#[test]
fn keyframes_shortest_arc_angle_wrap_and_prebaked_spirv_points() {
    let base = FilmRecipe::default();
    let kf_a = FilmRecipe {
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 1.0,
            anchor_x: 0.4,
            anchor_y: 0.4,
            angle_deg: -170.0,
            softness: 0.2,
            tint_rgb: [0.0, 0.0, 0.0],
        }),
        local_laplacian_config: None,
        ..base.clone()
    };
    let kf_b = FilmRecipe {
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 3.0,
            anchor_x: 0.6,
            anchor_y: 0.6,
            angle_deg: 170.0,
            softness: 0.4,
            tint_rgb: [0.4, 0.2, 0.0],
        }),
        local_laplacian_config: Some(LocalLaplacianConfig {
            detail_fine: 1.0,
            detail_medium: 0.8,
            detail_coarse: 0.4,
            edge_sigma: 0.30,
            shadow_lift: 0.6,
            highlight_pull: 0.4,
        }),
        ..base
    };
    let mid = lerp_film_recipe(&kf_a, &kf_b, 0.5);
    let mid_nd = mid.graduated_nd.expect("mid grad_nd");
    assert!((mid_nd.density_stops - 2.0).abs() < 1.0e-4);
    assert!(
        mid_nd.angle_deg.abs() > 179.0,
        "angle wrap -170 -> +170 at t=0.5 must pass through ±180, got {}",
        mid_nd.angle_deg
    );
    let mid_llap = mid.local_laplacian_config.expect("mid llap");
    assert!((mid_llap.detail_fine - 0.5).abs() < 1.0e-4);
    assert!((mid_llap.shadow_lift - 0.3).abs() < 1.0e-4);

    assert_eq!(
        embedded::guided_dehaze::TEST_MATRIX.len(),
        EXPECTED_SHADER_PASS_POINTS
    );
    assert_eq!(
        embedded::local_laplacian::TEST_MATRIX.len(),
        EXPECTED_SHADER_PASS_POINTS
    );
    for pt in embedded::guided_dehaze::TEST_MATRIX {
        let vk_src = pt
            .expand_for(wgsl_tmpl::TargetDialect::Vulkan)
            .expect("expand guided_dehaze Vulkan");
        let wgpu_src = pt
            .expand_for(wgsl_tmpl::TargetDialect::WebGpu)
            .expect("expand guided_dehaze WebGpu");
        assert!(!vk_src.as_str().is_empty() && !wgpu_src.as_str().is_empty());
    }
    for pt in embedded::local_laplacian::TEST_MATRIX {
        let vk_src = pt
            .expand_for(wgsl_tmpl::TargetDialect::Vulkan)
            .expect("expand local_laplacian Vulkan");
        let wgpu_src = pt
            .expand_for(wgsl_tmpl::TargetDialect::WebGpu)
            .expect("expand local_laplacian WebGpu");
        assert!(!vk_src.as_str().is_empty() && !wgpu_src.as_str().is_empty());
    }
}

#[test]
fn multitile_p010_and_bayer_global_airlight_parity() {
    const MAX_SUPERPIXEL_PARITY_LSB: u8 = 2;
    const BRIGHT_SKY_RGB: [f32; RGB_CHANNELS] = [0.82, 0.85, 0.90];
    const BAYER_SKY_RGB: [f32; RGB_CHANNELS] = [0.62, 0.65, 0.70];
    let pipeline = shared_pipeline();

    let (p010_max_src_y, p010_diff) =
        s79_5b_2_test_support::run_multitile_p010_sky_split(pipeline, BRIGHT_SKY_RGB);
    assert!(
        p010_max_src_y >= SKY_BOTTOM_Y,
        "P010 test must include a sky-free dark-ground tile: max src_y={p010_max_src_y} < {SKY_BOTTOM_Y}"
    );
    assert!(
        p010_diff <= MAX_SUPERPIXEL_PARITY_LSB,
        "multi-tile P010 global-airlight diff {p010_diff} > {MAX_SUPERPIXEL_PARITY_LSB}"
    );

    let (bayer_max_src_y, bayer_diff) =
        s79_5b_2_test_support::run_multitile_bayer_black_level_sky_split(
            pipeline,
            BAYER_SKY_RGB,
            BAYER_TEST_BLACK_LEVEL,
        );
    assert!(
        bayer_max_src_y >= SKY_BOTTOM_Y,
        "Bayer test must include a sky-free dark-ground tile: max src_y={bayer_max_src_y} < {SKY_BOTTOM_Y}"
    );
    assert!(
        bayer_diff <= MAX_SUPERPIXEL_PARITY_LSB,
        "multi-tile Bayer (black_level={BAYER_TEST_BLACK_LEVEL}) diff {bayer_diff} > {MAX_SUPERPIXEL_PARITY_LSB}"
    );
    println!(
        "sky-free tile verification: SKY_BOTTOM_Y={SKY_BOTTOM_Y}, p010_max_src_y={p010_max_src_y} (diff={p010_diff} LSB), bayer_max_src_y={bayer_max_src_y} (black_level={BAYER_TEST_BLACK_LEVEL}, diff={bayer_diff} LSB)"
    );
}

#[test]
fn multitile_cpu_stitch_and_unsanitized_llap_config_consistency() {
    const BRIGHT_SKY_RGB: [f32; RGB_CHANNELS] = [0.82, 0.85, 0.90];
    let pipeline = shared_pipeline();
    let plane =
        build_sky_strip_dark_ground_linear(SKY_SPLIT_W, SKY_SPLIT_H, SKY_BOTTOM_Y, BRIGHT_SKY_RGB);
    let rgb8 = linear_plane_to_srgb8(&plane);
    let raw_dehaze = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.65,
        ..clean_neutral_recipe().for_raw_input()
    };
    let cpu_max_src_y = max_tile_source_roi_y(
        (SKY_SPLIT_W, SKY_SPLIT_H),
        &raw_dehaze,
        false,
        SMALL_TILE_BINDING_BYTES,
    );
    assert!(
        cpu_max_src_y >= SKY_BOTTOM_Y,
        "CPU tiled test must include a sky-free dark-ground tile: max src_y={cpu_max_src_y} < {SKY_BOTTOM_Y}"
    );
    println!(
        "sky-free tile verification: SKY_BOTTOM_Y={SKY_BOTTOM_Y}, cpu_max_src_y={cpu_max_src_y}"
    );
    let untiled_cpu_raw = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &plane,
        SKY_SPLIT_W,
        SKY_SPLIT_H,
        &raw_dehaze,
        None,
        None,
    );
    let tiled_cpu_raw = cpu_grade_scene_rec2020_plane_tiled_with_limit_reference(
        plane,
        (SKY_SPLIT_W, SKY_SPLIT_H),
        &raw_dehaze,
        None,
        None,
        SMALL_TILE_BINDING_BYTES,
    );
    assert!(max_abs_lsb(&untiled_cpu_raw, &tiled_cpu_raw) <= MAX_PARITY_LSB);

    let rgb_dehaze = raw_dehaze.for_rgb_input();
    let untiled_cpu_rgb =
        cpu_grade_rgb_reference(&rgb8, SKY_SPLIT_W, SKY_SPLIT_H, &rgb_dehaze, None);
    let tiled_cpu_rgb = cpu_grade_rgb_tiled_with_limit_reference(
        &rgb8,
        SKY_SPLIT_W,
        SKY_SPLIT_H,
        &rgb_dehaze,
        None,
        SMALL_TILE_BINDING_BYTES,
    );
    assert!(max_abs_lsb(&untiled_cpu_rgb, &tiled_cpu_rgb) <= MAX_PARITY_LSB);

    let dirty_params = LocalLaplacianConfig {
        detail_fine: f32::NAN,
        detail_medium: 99.0,
        detail_coarse: f32::NEG_INFINITY,
        edge_sigma: f32::NAN,
        shadow_lift: 5.0,
        highlight_pull: -8.0,
    };
    let dirty_cfg = linear_llap_stage(dirty_params);
    let clean_cfg = linear_llap_stage(dirty_params.sanitized());
    let small_plane = build_hazy_cityscape_linear(TEST_W, TEST_H);
    let cpu_dirty = apply_local_laplacian_cpu(&small_plane, TEST_W, TEST_H, &dirty_cfg);
    let cpu_clean = apply_local_laplacian_cpu(&small_plane, TEST_W, TEST_H, &clean_cfg);
    for (a, b) in cpu_dirty.iter().zip(cpu_clean.iter()) {
        for ch in 0..RGB_CHANNELS {
            assert!(a[ch].is_finite() && a[ch].to_bits() == b[ch].to_bits());
        }
    }
    let gpu_dirty = pipeline
        .apply_local_laplacian_f32(&small_plane, TEST_W, TEST_H, &dirty_cfg)
        .expect("GPU unsanitized llap");
    assert!(max_abs_f32_plane(&gpu_dirty, &cpu_clean) <= MAX_STANDALONE_LLAP_F32_DIFF);
}

#[test]
fn guided_dehaze_plus_llap_tile_budget_and_no_double_halo_8k() {
    const FRAME_W: u32 = 8_000;
    const FRAME_H: u32 = 6_000;
    const MIB: u64 = 1024 * 1024;
    const RGBA_F32_BPP: u64 = 16;
    const MAX_8K_16MIB_RGB_TILES: usize = 500;
    let combo_rgb = s79_5b_2_test_support::build_8k_dehaze_llap_rgb_recipe();
    let src_blur_halo = required_source_blur_halo_px(FRAME_W, FRAME_H, &combo_rgb, false);
    for limit_mib in [256_u64, 128, 64, 32, 16] {
        let limit = limit_mib * MIB;
        let plan = plan_tiles_for_recipe(FRAME_W, FRAME_H, limit, &combo_rgb);
        assert!(
            plan.tiles.len() >= 2,
            "8000x6000 @ {limit_mib} MiB must split into tiles"
        );
        if limit_mib == 16 {
            assert!(
                plan.tiles.len() < MAX_8K_16MIB_RGB_TILES,
                "8000x6000 @ 16 MiB dehaze+llap tile count {} >= {MAX_8K_16MIB_RGB_TILES}",
                plan.tiles.len()
            );
        }
        for tile in &plan.tiles {
            let base_roi =
                backproject_tile_source_roi(tile, (FRAME_W, FRAME_H), &combo_rgb, src_blur_halo);
            let roi = expand_and_align_roi_for_pyramid_bounded(
                base_roi,
                (FRAME_W, FRAME_H),
                &combo_rgb,
                false,
                limit,
            );
            let roi_bytes = u64::from(roi.src_w) * u64::from(roi.src_h) * RGBA_F32_BPP;
            assert!(
                roi_bytes <= limit,
                "{limit_mib} MiB: src_roi {}x{} ({roi_bytes} B) > {limit} B",
                roi.src_w,
                roi.src_h
            );
        }
    }
}
