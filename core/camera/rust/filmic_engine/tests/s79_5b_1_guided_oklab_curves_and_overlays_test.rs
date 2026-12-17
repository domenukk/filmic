//! Wave `S79.5b-1` verification:
//! - `3×3` `L`-guided `OKLab` `(a, b)` pre-smoothing before 8-band selective color & `C/Y` / `C/C`
//!   curves (high-ISO chroma noise variance drop `>= 40%`, `< 1 LSB` bleed across sharp step edges,
//!   and `<= 1 LSB` GPU↔CPU parity).
//! - Fritsch-Carlson (1980) monotone cubic `PCHIP` freeform tone curves (`Master`, `R`, `G`, `B`)
//!   and `C/Y` (luma-vs-sat) / `C/C` (sat-vs-sat) curves via compact `512 × vec4<f32>` LUT
//!   (`<= 1 LSB` GPU↔CPU parity with and without 33³ 3D LUT, `0-ULP` when inactive).
//! - Out-of-gamut `8×8 px` checkerboard overlay (`Off`/`Rec709`/`DisplayP3`/`Rec2020`/`SpectralLocus`)
//!   & RGB channel isolation (`Off`/`Red`/`Green`/`Blue`/`Luminance`) (`<= 1 LSB` GPU↔CPU parity
//!   across all 5 + 5 modes, clean stripping on export/preview helpers, and exact packed layouts).

mod s79_5b_1_test_support;

use filmic_engine::{
    api::viewfinder::{LiveViewfinderFrameRequest, render_live_viewfinder_frame},
    color_science::{
        COLOR_CURVES_LUT_SIZE, LutInterpolationMode, PACKED_COLOR_CURVES_LUT_LEN,
        PackedColorCurvesLut, evaluate_chroma_by_chroma_curve, evaluate_chroma_by_luma_curve,
        evaluate_freeform_spline_curve, export_aces_cct_look_cube_lut,
        is_linear_working_rgb_out_of_gamut,
    },
    constants::{
        LUMA_B, LUMA_G, LUMA_R, REC2020_LUMA_B, REC2020_LUMA_G, REC2020_LUMA_R, RGB_CHANNELS,
    },
    cpu_reference::{
        apply_preview_overlays_in_place, cpu_grade_float_plane_preview_with_uniforms_reference,
        cpu_grade_float_plane_with_uniforms_reference, cpu_grade_rgb_to_rgb_f32,
        cpu_grade_rgb_with_uniforms_reference, rec2020_science::WorkingSpaceMode,
    },
    cpu_reference_overlays::{
        PreclipGamutSource, apply_preview_overlays_with_preclip_gamut_in_place,
    },
    gpu_compute_kernels::{
        FILM_SIM_UNIFORMS_BYTES, FilmSimUniforms, PushConstants, create_push_constants,
    },
    gpu_compute_pipeline::FilmicComputePipeline,
    presets::{FilmStockId, resolve_active_lut},
    recipe::{
        ChannelIsolationMode, ColorCurvesConfig, FilmRecipe, FreeformSplineCurve,
        GamutWarningSpace, MonitoringOverlays, MonoContrastFilter, RecipeInputDomain,
        SparseRecipeDelta, SplineControlPoint, sanitize_recipe,
    },
    scopes::SyntheticScenePreset,
    video_pipeline::lerp_film_recipe,
    web_preview::plan::recipe_has_preview_overlays,
};
use s79_5b_1_test_support::{
    C1_DERIV_TOL, CHECKER_CELL_PX, CHECKER_CYAN, CHECKER_MAGENTA, CHECKER_TOL_U8, DERIV_STEP_H,
    FLOAT_EPS, LUT_33_DIM, LUT_33_TEXELS, MAX_PARITY_LSB, MIN_CHROMA_VARIANCE_REDUCTION,
    MIN_EDGE_MARGIN_PX, MONOTONE_TOL, OVERLAY_H, OVERLAY_PATCH_COLS, OVERLAY_PATCH_SIZE, OVERLAY_W,
    PCHIP_SAMPLES, PCHIP_SAMPLES_F, PLATEAU_TOL, PUSH_CONSTANTS_BYTES, SELECTIVE_RED_BOOST, TEST_H,
    TEST_W, U8_MAX_F, build_gradient_and_color_ramp_rgb8, build_noisy_high_iso_raw_plane,
    build_noisy_red_and_step_edge_rgb8, decode_24bit_bmp_to_rgb8, dispatch_gpu_float_plane,
    float_to_u8_rounded, is_checker_pixel, max_abs_lsb, oklab_chroma_of_u8,
    oklab_chroma_variance_f32_in_rect, oklab_chroma_variance_in_rect, shared_pipeline,
};

#[test]
fn pchip_monotonicity_c1_continuity_and_edge_safety() {
    let steep_s = FreeformSplineCurve {
        points: vec![
            SplineControlPoint::new(0.0, 0.0),
            SplineControlPoint::new(0.20, 0.04),
            SplineControlPoint::new(0.45, 0.45),
            SplineControlPoint::new(0.60, 0.88),
            SplineControlPoint::new(0.82, 0.88),
            SplineControlPoint::new(1.0, 1.0),
        ],
    };
    let mut prev = -1.0_f32;
    for step in 0..=PCHIP_SAMPLES {
        let query_x = f32::from(step) / PCHIP_SAMPLES_F;
        let eval_y = evaluate_freeform_spline_curve(&steep_s, query_x);
        assert!(
            eval_y >= prev - MONOTONE_TOL,
            "non-monotone at x={query_x}: {eval_y} < {prev}"
        );
        if (0.60..=0.82).contains(&query_x) {
            assert!(
                (eval_y - 0.88).abs() <= PLATEAU_TOL,
                "plateau overshoot at x={query_x}: {eval_y}"
            );
        }
        prev = eval_y;
    }

    for knot_x in [0.20_f32, 0.45, 0.60, 0.82] {
        let val_left = evaluate_freeform_spline_curve(&steep_s, knot_x - DERIV_STEP_H);
        let val_mid = evaluate_freeform_spline_curve(&steep_s, knot_x);
        let val_right = evaluate_freeform_spline_curve(&steep_s, knot_x + DERIV_STEP_H);
        let left_slope = (val_mid - val_left) / DERIV_STEP_H;
        let right_slope = (val_right - val_mid) / DERIV_STEP_H;
        assert!(
            (left_slope - right_slope).abs() < C1_DERIV_TOL,
            "C^1 jump at knot x={knot_x}: left={left_slope:.4}, right={right_slope:.4}"
        );
    }

    let empty = FreeformSplineCurve::default();
    assert!((evaluate_freeform_spline_curve(&empty, 0.42) - 0.42).abs() < FLOAT_EPS);
    assert!(evaluate_freeform_spline_curve(&empty, f32::NAN).is_finite());

    let one = FreeformSplineCurve {
        points: vec![SplineControlPoint::new(0.3, 0.65)],
    };
    assert!((evaluate_freeform_spline_curve(&one, 0.0) - 0.65).abs() < FLOAT_EPS);
    assert!((evaluate_freeform_spline_curve(&one, 1.0) - 0.65).abs() < FLOAT_EPS);

    let two = FreeformSplineCurve {
        points: vec![
            SplineControlPoint::new(1.0, 0.9),
            SplineControlPoint::new(0.0, 0.1),
        ],
    };
    assert!((evaluate_freeform_spline_curve(&two, 0.5) - 0.5).abs() < FLOAT_EPS);

    let noisy_knots = FreeformSplineCurve {
        points: vec![
            SplineControlPoint::new(f32::NEG_INFINITY, 0.2),
            SplineControlPoint::new(0.5, 0.3),
            SplineControlPoint::new(0.5, 0.7),
            SplineControlPoint::new(f32::NAN, f32::INFINITY),
            SplineControlPoint::new(0.0, 0.0),
            SplineControlPoint::new(1.0, 1.0),
        ],
    };
    assert!((evaluate_freeform_spline_curve(&noisy_knots, 0.5) - 0.7).abs() < FLOAT_EPS);
    assert!((evaluate_freeform_spline_curve(&noisy_knots, -2.0)).abs() < FLOAT_EPS);
    assert!((evaluate_freeform_spline_curve(&noisy_knots, 2.0) - 1.0).abs() < FLOAT_EPS);

    let luma_sat_knots = [0.25, 0.50, 0.95, 1.35, 1.45, 1.20, 0.75, 0.30];
    assert!((evaluate_chroma_by_luma_curve(luma_sat_knots, 0.0) - 0.25).abs() < FLOAT_EPS);
    assert!((evaluate_chroma_by_luma_curve(luma_sat_knots, 1.0) - 0.30).abs() < FLOAT_EPS);
    let sat_sat_knots = [1.60, 1.50, 1.25, 1.05, 0.90, 0.80, 0.70, 0.60];
    assert!((evaluate_chroma_by_chroma_curve(sat_sat_knots, 0.0) - 1.60).abs() < FLOAT_EPS);
    assert!((evaluate_chroma_by_chroma_curve(sat_sat_knots, 0.40) - 0.60).abs() < FLOAT_EPS);

    let baked_id = PackedColorCurvesLut::identity();
    assert_eq!(baked_id.entries.len(), PACKED_COLOR_CURVES_LUT_LEN);
    assert!((baked_id.sample_tone_channel(0.5, 0) - 0.5).abs() < FLOAT_EPS);
    assert!((baked_id.sample_c_by_y(0.5) - 1.0).abs() < FLOAT_EPS);
    assert!((baked_id.sample_c_by_c(0.20) - 1.0).abs() < FLOAT_EPS);
    assert_eq!(COLOR_CURVES_LUT_SIZE, 256);
}

fn build_sample_color_curves_config() -> ColorCurvesConfig {
    ColorCurvesConfig {
        master_luma: Some(FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(0.0, 0.03),
                SplineControlPoint::new(0.25, 0.18),
                SplineControlPoint::new(0.55, 0.62),
                SplineControlPoint::new(0.85, 0.90),
                SplineControlPoint::new(1.0, 0.98),
            ],
        }),
        red: Some(FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(0.0, 0.0),
                SplineControlPoint::new(0.50, 0.56),
                SplineControlPoint::new(1.0, 1.0),
            ],
        }),
        green: Some(FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(0.0, 0.0),
                SplineControlPoint::new(0.50, 0.48),
                SplineControlPoint::new(1.0, 1.0),
            ],
        }),
        blue: Some(FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(0.0, 0.04),
                SplineControlPoint::new(0.50, 0.45),
                SplineControlPoint::new(1.0, 0.95),
            ],
        }),
        chroma_by_luma: Some([0.35, 0.65, 1.15, 1.40, 1.35, 1.10, 0.70, 0.40]),
        chroma_by_chroma: Some([1.50, 1.35, 1.15, 1.00, 0.90, 0.80, 0.72, 0.65]),
        guided_oklab_chroma_smooth: 0.0,
    }
}

fn assert_chroma_curves_behavior(pipeline: &FilmicComputePipeline, base_recipe: &FilmRecipe) {
    let mut luma_sat_recipe = base_recipe.clone();
    luma_sat_recipe.color_curves = Some(ColorCurvesConfig {
        chroma_by_luma: Some([0.10, 0.12, 0.25, 1.65, 1.70, 1.25, 0.25, 0.10]),
        ..ColorCurvesConfig::default()
    });
    let shadow_px = [48_u8, 16, 16];
    let mid_px = [170_u8, 95, 95];
    let hi_px = [242_u8, 200, 200];
    let base_shadow = pipeline
        .process_rgb(&shadow_px, 1, 1, base_recipe, None)
        .expect("base shadow");
    let cy_shadow = pipeline
        .process_rgb(&shadow_px, 1, 1, &luma_sat_recipe, None)
        .expect("cy shadow");
    let base_mid = pipeline
        .process_rgb(&mid_px, 1, 1, base_recipe, None)
        .expect("base mid");
    let cy_mid = pipeline
        .process_rgb(&mid_px, 1, 1, &luma_sat_recipe, None)
        .expect("cy mid");
    let base_hi = pipeline
        .process_rgb(&hi_px, 1, 1, base_recipe, None)
        .expect("base hi");
    let cy_hi = pipeline
        .process_rgb(&hi_px, 1, 1, &luma_sat_recipe, None)
        .expect("cy hi");
    assert!(oklab_chroma_of_u8(&cy_shadow) < oklab_chroma_of_u8(&base_shadow) * 0.50);
    assert!(oklab_chroma_of_u8(&cy_mid) > oklab_chroma_of_u8(&base_mid) * 1.20);
    assert!(oklab_chroma_of_u8(&cy_hi) < oklab_chroma_of_u8(&base_hi) * 0.65);

    let mut sat_sat_recipe = base_recipe.clone();
    sat_sat_recipe.color_curves = Some(ColorCurvesConfig {
        chroma_by_chroma: Some([1.65, 1.55, 1.35, 1.00, 0.75, 0.60, 0.50, 0.45]),
        ..ColorCurvesConfig::default()
    });
    let pastel_px = [155_u8, 122, 122];
    let vivid_px = [235_u8, 35, 35];
    let base_pastel = pipeline
        .process_rgb(&pastel_px, 1, 1, base_recipe, None)
        .expect("base pastel");
    let cc_pastel = pipeline
        .process_rgb(&pastel_px, 1, 1, &sat_sat_recipe, None)
        .expect("cc pastel");
    let base_vivid = pipeline
        .process_rgb(&vivid_px, 1, 1, base_recipe, None)
        .expect("base vivid");
    let cc_vivid = pipeline
        .process_rgb(&vivid_px, 1, 1, &sat_sat_recipe, None)
        .expect("cc vivid");
    assert!(oklab_chroma_of_u8(&cc_pastel) > oklab_chroma_of_u8(&base_pastel) * 1.25);
    assert!(oklab_chroma_of_u8(&cc_vivid) < oklab_chroma_of_u8(&base_vivid) * 0.85);
}

#[test]
fn freeform_tone_curves_and_chroma_curves_gpu_cpu_parity_with_and_without_3d_lut() {
    let pipeline = shared_pipeline();
    let src_rgb = build_gradient_and_color_ramp_rgb8(TEST_W, TEST_H);
    let base_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let id_recipe = FilmRecipe {
        color_curves: Some(ColorCurvesConfig {
            master_luma: Some(FreeformSplineCurve::identity()),
            chroma_by_luma: Some([1.0; 8]),
            chroma_by_chroma: Some([1.0; 8]),
            ..ColorCurvesConfig::default()
        }),
        ..base_recipe.clone()
    };
    let gpu_none = pipeline
        .process_rgb(&src_rgb, TEST_W, TEST_H, &base_recipe, None)
        .expect("GPU base");
    let gpu_id = pipeline
        .process_rgb(&src_rgb, TEST_W, TEST_H, &id_recipe, None)
        .expect("GPU explicit identity");
    assert_eq!(
        gpu_none, gpu_id,
        "identity ColorCurvesConfig must stay 0-LSB"
    );

    let curved_recipe = FilmRecipe {
        color_curves: Some(build_sample_color_curves_config()),
        ..base_recipe.clone()
    };
    let uniforms = FilmSimUniforms::from_recipe(&curved_recipe, (TEST_W, TEST_H), None);
    assert!(uniforms.has_tone_curves_lut() && uniforms.has_chroma_curves_lut());
    let gpu_curved = pipeline
        .process_rgb_with_uniforms(&src_rgb, TEST_W, TEST_H, &curved_recipe, None, uniforms)
        .expect("GPU curves without LUT");
    let cpu_curved = cpu_grade_rgb_with_uniforms_reference(
        &src_rgb,
        TEST_W,
        TEST_H,
        &curved_recipe,
        None,
        &uniforms,
    );
    assert_ne!(gpu_curved, gpu_none);
    let diff_no_lut = max_abs_lsb(&gpu_curved, &cpu_curved);
    assert!(
        diff_no_lut <= MAX_PARITY_LSB,
        "curves without 3D LUT parity failed: max_lsb={diff_no_lut}"
    );

    let stock = FilmStockId::Golden200;
    let lut = resolve_active_lut(Some(stock)).expect("Golden200 33^3 LUT");
    assert_eq!(lut.floats.len(), LUT_33_TEXELS * 4);
    let lut_recipe = FilmRecipe {
        film_stock: Some(stock),
        ..curved_recipe
    };
    let lut_uniforms = FilmSimUniforms::from_recipe(&lut_recipe, (TEST_W, TEST_H), Some(stock))
        .with_lut_config(
            LUT_33_DIM,
            lut.color_space,
            LutInterpolationMode::Tetrahedral,
        );
    let gpu_with_lut = pipeline
        .process_rgb_with_uniforms(
            &src_rgb,
            TEST_W,
            TEST_H,
            &lut_recipe,
            Some(&lut.floats),
            lut_uniforms,
        )
        .expect("GPU curves + 33^3 LUT");
    let cpu_with_lut = cpu_grade_rgb_with_uniforms_reference(
        &src_rgb,
        TEST_W,
        TEST_H,
        &lut_recipe,
        Some(&lut.floats),
        &lut_uniforms,
    );
    let diff_with_lut = max_abs_lsb(&gpu_with_lut, &cpu_with_lut);
    assert!(
        diff_with_lut <= MAX_PARITY_LSB,
        "curves + 33^3 LUT parity failed: max_lsb={diff_with_lut}"
    );

    assert_chroma_curves_behavior(pipeline, &base_recipe);
}

#[test]
fn guided_oklab_chroma_presmoothing_cuts_high_iso_variance_and_preserves_sharp_edges() {
    let pipeline = shared_pipeline();
    let src_rgb = build_noisy_red_and_step_edge_rgb8(TEST_W, TEST_H);
    let img_w = TEST_W as usize;
    let img_h = TEST_H as usize;

    let unguided_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        grain_amount: 0.0,
        hsl_sat_reds: SELECTIVE_RED_BOOST,
        color_curves: Some(ColorCurvesConfig {
            guided_oklab_chroma_smooth: 0.0,
            ..ColorCurvesConfig::default()
        }),
        ..FilmRecipe::default()
    };
    let guided_recipe = FilmRecipe {
        color_curves: Some(ColorCurvesConfig {
            guided_oklab_chroma_smooth: 1.0,
            ..ColorCurvesConfig::default()
        }),
        ..unguided_recipe.clone()
    };

    let u_unguided = FilmSimUniforms::from_recipe(&unguided_recipe, (TEST_W, TEST_H), None);
    let u_guided = FilmSimUniforms::from_recipe(&guided_recipe, (TEST_W, TEST_H), None);
    assert!((u_guided.guided_oklab_chroma_smooth() - 1.0).abs() < FLOAT_EPS);

    let gpu_unguided = pipeline
        .process_rgb_with_uniforms(&src_rgb, TEST_W, TEST_H, &unguided_recipe, None, u_unguided)
        .expect("GPU unguided selective color");
    let gpu_guided = pipeline
        .process_rgb_with_uniforms(&src_rgb, TEST_W, TEST_H, &guided_recipe, None, u_guided)
        .expect("GPU guided selective color");
    let cpu_guided = cpu_grade_rgb_with_uniforms_reference(
        &src_rgb,
        TEST_W,
        TEST_H,
        &guided_recipe,
        None,
        &u_guided,
    );

    let parity_lsb = max_abs_lsb(&gpu_guided, &cpu_guided);
    assert!(
        parity_lsb <= MAX_PARITY_LSB,
        "GPU vs CPU parity failed for guided OKLab pre-smoothing: max_lsb={parity_lsb}"
    );

    let x_inner = MIN_EDGE_MARGIN_PX..(img_w - MIN_EDGE_MARGIN_PX);
    let y_noisy = MIN_EDGE_MARGIN_PX..(img_h / 2 - MIN_EDGE_MARGIN_PX);
    let var_unguided =
        oklab_chroma_variance_in_rect(&gpu_unguided, img_w, x_inner.clone(), y_noisy.clone());
    let var_guided = oklab_chroma_variance_in_rect(&gpu_guided, img_w, x_inner, y_noisy);
    let reduction = 1.0 - (var_guided / var_unguided.max(1.0e-12));
    assert!(
        reduction >= MIN_CHROMA_VARIANCE_REDUCTION,
        "guided variance reduction too low: {:.1}% (unguided={var_unguided:.6}, guided={var_guided:.6})",
        reduction * 100.0
    );

    let edge_left_x = img_w / 2 - 1;
    let mut max_chroma_bleed = 0_u8;
    for py in (img_h / 2 + MIN_EDGE_MARGIN_PX)..(img_h - MIN_EDGE_MARGIN_PX) {
        let idx = (py * img_w + edge_left_x) * RGB_CHANNELS;
        let ch_r = gpu_guided[idx];
        let ch_g = gpu_guided[idx + 1];
        let ch_b = gpu_guided[idx + 2];
        let span = ch_r.max(ch_g).max(ch_b) - ch_r.min(ch_g).min(ch_b);
        max_chroma_bleed = max_chroma_bleed.max(span);
    }
    assert!(
        max_chroma_bleed <= MAX_PARITY_LSB,
        "chroma bled across sharp step edge: max_span={max_chroma_bleed} LSB"
    );
}

fn build_gamut_warning_test_plane() -> Vec<[f32; RGB_CHANNELS]> {
    let width = OVERLAY_W as usize;
    let height = OVERLAY_H as usize;
    let patches: [[f32; RGB_CHANNELS]; OVERLAY_PATCH_COLS] = [
        [0.45, 0.45, 0.45],
        [0.1549, 0.7346, 0.0137],
        [0.00, 0.78, 0.00],
        [-0.03, 0.78, 0.12],
        [-0.35, 0.78, -0.25],
    ];
    assert!(!is_linear_working_rgb_out_of_gamut(
        patches[0],
        true,
        GamutWarningSpace::Rec709
    ));
    assert!(is_linear_working_rgb_out_of_gamut(
        patches[1],
        true,
        GamutWarningSpace::Rec709
    ));
    assert!(!is_linear_working_rgb_out_of_gamut(
        patches[1],
        true,
        GamutWarningSpace::DisplayP3
    ));
    assert!(is_linear_working_rgb_out_of_gamut(
        patches[2],
        true,
        GamutWarningSpace::DisplayP3
    ));
    assert!(!is_linear_working_rgb_out_of_gamut(
        patches[2],
        true,
        GamutWarningSpace::Rec2020
    ));
    assert!(is_linear_working_rgb_out_of_gamut(
        patches[3],
        true,
        GamutWarningSpace::Rec2020
    ));
    assert!(!is_linear_working_rgb_out_of_gamut(
        patches[3],
        true,
        GamutWarningSpace::SpectralLocus
    ));
    assert!(is_linear_working_rgb_out_of_gamut(
        patches[4],
        true,
        GamutWarningSpace::SpectralLocus
    ));

    let mut rec2020_plane = Vec::with_capacity(width * height);
    for _py in 0..height {
        for px in 0..width {
            let patch_idx = (px / OVERLAY_PATCH_SIZE).min(OVERLAY_PATCH_COLS - 1);
            rec2020_plane.push(patches[patch_idx]);
        }
    }
    rec2020_plane
}

fn assert_gamut_warning_modes_parity(pipeline: &FilmicComputePipeline) {
    let width = OVERLAY_W as usize;
    let rec2020_plane = build_gamut_warning_test_plane();
    let expected_oob: [(GamutWarningSpace, [bool; OVERLAY_PATCH_COLS]); 5] = [
        (GamutWarningSpace::Off, [false, false, false, false, false]),
        (GamutWarningSpace::Rec709, [false, true, true, true, true]),
        (
            GamutWarningSpace::DisplayP3,
            [false, false, true, true, true],
        ),
        (
            GamutWarningSpace::Rec2020,
            [false, false, false, true, true],
        ),
        (
            GamutWarningSpace::SpectralLocus,
            [false, false, false, false, true],
        ),
    ];

    for (space, patch_flags) in expected_oob {
        let recipe = FilmRecipe {
            is_raw: RecipeInputDomain::Raw,
            grain_amount: 0.0,
            gamut_warning_space: space,
            ..FilmRecipe::default()
        };
        let uniforms = FilmSimUniforms::from_recipe(&recipe, (OVERLAY_W, OVERLAY_H), None)
            .with_scene_linear_rec2020(recipe.effective_temperature_k(), recipe.effective_tint());
        let gpu_out = dispatch_gpu_float_plane(
            pipeline,
            &rec2020_plane,
            (OVERLAY_W, OVERLAY_H),
            &recipe,
            uniforms,
            true,
        );
        let cpu_out = cpu_grade_float_plane_preview_with_uniforms_reference(
            &rec2020_plane,
            OVERLAY_W,
            OVERLAY_H,
            &recipe,
            None,
            &uniforms,
        );
        let max_diff = max_abs_lsb(&gpu_out, &cpu_out);
        assert!(
            max_diff <= MAX_PARITY_LSB,
            "GamutWarningSpace::{space:?} GPU vs CPU mismatch: max_lsb={max_diff}"
        );
        for (patch_idx, &expect_warn) in patch_flags.iter().enumerate() {
            let x_even = patch_idx * OVERLAY_PATCH_SIZE + 2;
            let x_odd = patch_idx * OVERLAY_PATCH_SIZE + CHECKER_CELL_PX + 2;
            let idx_even = (2 * width + x_even) * RGB_CHANNELS;
            let idx_odd = (2 * width + x_odd) * RGB_CHANNELS;
            let is_cyan_even = gpu_out[idx_even].abs_diff(CHECKER_CYAN[0]) <= CHECKER_TOL_U8
                && gpu_out[idx_even + 1].abs_diff(CHECKER_CYAN[1]) <= CHECKER_TOL_U8
                && gpu_out[idx_even + 2].abs_diff(CHECKER_CYAN[2]) <= CHECKER_TOL_U8;
            let is_mag_odd = gpu_out[idx_odd].abs_diff(CHECKER_MAGENTA[0]) <= CHECKER_TOL_U8
                && gpu_out[idx_odd + 1].abs_diff(CHECKER_MAGENTA[1]) <= CHECKER_TOL_U8
                && gpu_out[idx_odd + 2].abs_diff(CHECKER_MAGENTA[2]) <= CHECKER_TOL_U8;
            if expect_warn {
                assert!(
                    is_cyan_even && is_mag_odd,
                    "missing checkerboard in {space:?} patch {patch_idx}"
                );
            } else {
                assert!(
                    !is_cyan_even && !is_mag_odd,
                    "false checkerboard in {space:?} patch {patch_idx}"
                );
            }
        }
    }
}

fn assert_channel_isolation_modes_parity(pipeline: &FilmicComputePipeline) {
    let width = OVERLAY_W as usize;
    let height = OVERLAY_H as usize;
    let sdr_plane: Vec<[f32; RGB_CHANNELS]> = (0..(width * height))
        .map(|idx| {
            let fx = f32::from(u16::try_from(idx % width).unwrap_or(0))
                / f32::from(u16::try_from(width).unwrap_or(1));
            let fy = f32::from(u16::try_from(idx / width).unwrap_or(0))
                / f32::from(u16::try_from(height).unwrap_or(1));
            [
                (0.15 + 0.75 * fx).clamp(0.0, 1.0),
                (0.10 + 0.70 * fy).clamp(0.0, 1.0),
                0.30,
            ]
        })
        .collect();
    for (domain, rec2020_mode) in [
        (RecipeInputDomain::Rgb, false),
        (RecipeInputDomain::Raw, true),
    ] {
        let mut recipe = FilmRecipe {
            is_raw: domain,
            grain_amount: 0.0,
            channel_isolation_mode: ChannelIsolationMode::Off,
            ..FilmRecipe::default()
        };
        let base_u = if rec2020_mode {
            FilmSimUniforms::from_recipe(&recipe, (OVERLAY_W, OVERLAY_H), None)
                .with_scene_linear_rec2020(
                    recipe.effective_temperature_k(),
                    recipe.effective_tint(),
                )
        } else {
            FilmSimUniforms::from_recipe(&recipe, (OVERLAY_W, OVERLAY_H), None)
        };
        let gpu_off = dispatch_gpu_float_plane(
            pipeline,
            &sdr_plane,
            (OVERLAY_W, OVERLAY_H),
            &recipe,
            base_u,
            true,
        );
        for &mode in ChannelIsolationMode::all() {
            recipe.channel_isolation_mode = mode;
            let gpu_iso = dispatch_gpu_float_plane(
                pipeline,
                &sdr_plane,
                (OVERLAY_W, OVERLAY_H),
                &recipe,
                base_u,
                true,
            );
            let cpu_iso = cpu_grade_float_plane_preview_with_uniforms_reference(
                &sdr_plane, OVERLAY_W, OVERLAY_H, &recipe, None, &base_u,
            );
            let diff = max_abs_lsb(&gpu_iso, &cpu_iso);
            assert!(
                diff <= MAX_PARITY_LSB,
                "ChannelIsolationMode::{mode:?} ({domain:?}) mismatch: max_lsb={diff}"
            );
            if mode.is_active() {
                for px in gpu_iso.as_chunks::<RGB_CHANNELS>().0 {
                    assert!(
                        px[0].abs_diff(px[1]) <= MAX_PARITY_LSB
                            && px[1].abs_diff(px[2]) <= MAX_PARITY_LSB
                    );
                }
                let mid = ((height / 2) * width + (width / 2)) * RGB_CHANNELS;
                let expected = match mode {
                    ChannelIsolationMode::Red | ChannelIsolationMode::Off => gpu_off[mid],
                    ChannelIsolationMode::Green => gpu_off[mid + 1],
                    ChannelIsolationMode::Blue => gpu_off[mid + 2],
                    ChannelIsolationMode::Luminance => {
                        let [wr, wg, wb] = if rec2020_mode {
                            [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B]
                        } else {
                            [LUMA_R, LUMA_G, LUMA_B]
                        };
                        float_to_u8_rounded(
                            wr * (f32::from(gpu_off[mid]) / U8_MAX_F)
                                + wg * (f32::from(gpu_off[mid + 1]) / U8_MAX_F)
                                + wb * (f32::from(gpu_off[mid + 2]) / U8_MAX_F),
                        )
                    }
                };
                assert!(gpu_iso[mid].abs_diff(expected) <= CHECKER_TOL_U8);
            }
        }
    }
}

#[test]
fn gamut_warning_checkerboard_and_channel_isolation_gpu_cpu_parity_all_modes() {
    let pipeline = shared_pipeline();
    assert_gamut_warning_modes_parity(pipeline);
    assert_channel_isolation_modes_parity(pipeline);
}

#[test]
fn push_constants_uniforms_strip_overlays_serde_and_keyframes_roundtrip() {
    assert_eq!(size_of::<PushConstants>(), PUSH_CONSTANTS_BYTES);
    assert_eq!(size_of::<FilmSimUniforms>(), FILM_SIM_UNIFORMS_BYTES);

    for &gamut in GamutWarningSpace::all() {
        for &iso in ChannelIsolationMode::all() {
            for peaking in [0.0_f32, 0.25, 0.70, 1.0] {
                let recipe = FilmRecipe {
                    hdr_intensity: 0.45,
                    peaking_sensitivity: peaking,
                    gamut_warning_space: gamut,
                    channel_isolation_mode: iso,
                    ..FilmRecipe::default()
                };
                let pc = create_push_constants(TEST_W, TEST_H, &recipe, 0.0, false);
                assert_eq!(pc.gamut_warning_space(), gamut.code());
                assert_eq!(pc.channel_isolation_mode(), iso.code());
                assert!((pc.peaking_sensitivity() - peaking).abs() < 1.0e-3);
                assert!((pc.hdr_intensity() - 0.45).abs() < 1.0e-3);
            }
        }
    }

    let overlay_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        grain_amount: 0.0,
        gamut_warning_space: GamutWarningSpace::Rec709,
        channel_isolation_mode: ChannelIsolationMode::Red,
        ..FilmRecipe::default()
    };
    let clean = overlay_recipe.without_preview_overlays();
    assert_eq!(clean.gamut_warning_space, GamutWarningSpace::Off);
    assert_eq!(clean.channel_isolation_mode, ChannelIsolationMode::Off);
    assert!(!clean.has_any_monitoring_overlay());

    let cube_ov =
        export_aces_cct_look_cube_lut(&overlay_recipe, None, "ov").expect("cube lut with overlays");
    let cube_clean = export_aces_cct_look_cube_lut(&clean, None, "ov").expect("cube lut clean");
    assert_eq!(cube_ov, cube_clean);

    let pipeline = shared_pipeline();
    let src_rgb = build_gradient_and_color_ramp_rgb8(TEST_W, TEST_H);
    let mut dst_ov = vec![0_u8; src_rgb.len()];
    let mut dst_cl = vec![0_u8; src_rgb.len()];
    pipeline
        .process_rgb_live_preview_into(&src_rgb, &mut dst_ov, TEST_W, TEST_H, &overlay_recipe, None)
        .expect("live_preview_into with new overlays");
    pipeline
        .process_rgb_live_preview_into(&src_rgb, &mut dst_cl, TEST_W, TEST_H, &clean, None)
        .expect("live_preview_into clean");
    assert_eq!(dst_ov, dst_cl);

    let mut cpu_iso_buf = vec![200_u8, 60, 20].repeat((TEST_W * TEST_H) as usize);
    let cpu_iso_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        channel_isolation_mode: ChannelIsolationMode::Blue,
        ..FilmRecipe::default()
    };
    apply_preview_overlays_in_place(&mut cpu_iso_buf, TEST_W, TEST_H, &cpu_iso_recipe);
    assert_eq!(&cpu_iso_buf[0..RGB_CHANNELS], &[20, 20, 20]);
}

#[test]
fn uniforms_clear_curves_bits_serde_sparse_delta_and_keyframe_nan_sanitization() {
    let rich = FilmRecipe {
        gamut_warning_space: GamutWarningSpace::DisplayP3,
        channel_isolation_mode: ChannelIsolationMode::Luminance,
        color_curves: Some(ColorCurvesConfig {
            master_luma: Some(FreeformSplineCurve {
                points: vec![
                    SplineControlPoint::new(0.0, 0.0),
                    SplineControlPoint::new(0.5, 0.65),
                    SplineControlPoint::new(1.0, 1.0),
                ],
            }),
            chroma_by_luma: Some([0.5, 0.8, 1.0, 1.2, 1.3, 1.1, 0.9, 0.7]),
            guided_oklab_chroma_smooth: 0.75,
            ..ColorCurvesConfig::default()
        }),
        ..FilmRecipe::default()
    };
    let u_with_curves = FilmSimUniforms::from_recipe(&rich, (TEST_W, TEST_H), None);
    assert!(u_with_curves.has_tone_curves_lut() && u_with_curves.has_chroma_curves_lut());
    assert!(u_with_curves.guided_oklab_chroma_smooth() > 0.7);
    let u_cleared = u_with_curves.with_color_curves_from_recipe(&FilmRecipe::default());
    assert!(!u_cleared.has_tone_curves_lut() && !u_cleared.has_chroma_curves_lut());
    assert!(u_cleared.guided_oklab_chroma_smooth().abs() < FLOAT_EPS);

    let json = rich.to_json().expect("serialize recipe with color_curves");
    let decoded = FilmRecipe::from_json(&json).expect("deserialize recipe with color_curves");
    assert_eq!(decoded.color_curves, rich.color_curves);
    assert_eq!(decoded.gamut_warning_space, GamutWarningSpace::DisplayP3);
    assert_eq!(
        decoded.channel_isolation_mode,
        ChannelIsolationMode::Luminance
    );

    let sparse = SparseRecipeDelta::from_recipe(&rich);
    assert_eq!(sparse.into_recipe().color_curves, rich.color_curves);

    let mut nan_recipe = rich.clone();
    if let Some(ref mut cfg) = nan_recipe.color_curves {
        cfg.chroma_by_luma = Some([f32::NAN, 0.8, 1.0, 1.2, 1.3, 1.1, 0.9, f32::INFINITY]);
    }
    let mid_nan = lerp_film_recipe(&FilmRecipe::default(), &nan_recipe, 0.5);
    let mid_nan_knots = mid_nan
        .color_curves
        .and_then(|c| c.chroma_by_luma)
        .expect("nan-sanitized midpoint chroma_by_luma");
    assert!(
        mid_nan_knots.iter().all(|v| v.is_finite()),
        "lerp_chroma_knots_opt must sanitize NaN/Inf knots: {mid_nan_knots:?}"
    );

    let mid = lerp_film_recipe(&FilmRecipe::default(), &sanitize_recipe(rich), 0.5);
    let mid_curves = mid.color_curves.expect("keyframe midpoint color_curves");
    assert!((mid_curves.guided_oklab_chroma_smooth - 0.375).abs() < 0.05);
}

#[test]
fn high_iso_raw_and_denoise_chroma_guided_oklab_parity_and_no_inverted_noise() {
    let pipeline = shared_pipeline();
    let raw_plane = build_noisy_high_iso_raw_plane(TEST_W, TEST_H);

    // 1. High-ISO RAW (ISO 3200 adaptive chroma NR active) + selective red push + contrast:
    //    must achieve <= 1 LSB GPU<->CPU parity AND strictly lower-or-equal chroma variance
    //    vs guided = 0.0 (never inverted noise!).
    let make_raw_recipe = |guided: f32| FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        iso: 3200,
        grain_amount: 0.0,
        contrast: 1.20,
        hsl_sat_reds: SELECTIVE_RED_BOOST,
        color_curves: Some(ColorCurvesConfig {
            guided_oklab_chroma_smooth: guided,
            ..ColorCurvesConfig::default()
        }),
        ..FilmRecipe::default()
    };
    let raw_off = make_raw_recipe(0.0);
    let raw_on = make_raw_recipe(1.0);
    let u_off = FilmSimUniforms::from_recipe(&raw_off, (TEST_W, TEST_H), None)
        .with_scene_linear_rec2020(raw_off.effective_temperature_k(), raw_off.effective_tint());
    let u_on = FilmSimUniforms::from_recipe(&raw_on, (TEST_W, TEST_H), None)
        .with_scene_linear_rec2020(raw_on.effective_temperature_k(), raw_on.effective_tint());

    let gpu_raw_off = dispatch_gpu_float_plane(
        pipeline,
        &raw_plane,
        (TEST_W, TEST_H),
        &raw_off,
        u_off,
        false,
    );
    let gpu_raw_on =
        dispatch_gpu_float_plane(pipeline, &raw_plane, (TEST_W, TEST_H), &raw_on, u_on, false);
    let cpu_raw_on = cpu_grade_float_plane_with_uniforms_reference(
        &raw_plane, TEST_W, TEST_H, &raw_on, None, &u_on,
    );
    let diff_raw = max_abs_lsb(&gpu_raw_on, &cpu_raw_on);
    assert!(
        diff_raw <= MAX_PARITY_LSB,
        "High-ISO RAW guided OKLab GPU vs CPU mismatch: max_lsb={diff_raw}"
    );
    let var_off = oklab_chroma_variance_in_rect(
        &gpu_raw_off,
        TEST_W as usize,
        2..(TEST_W as usize - 2),
        2..(TEST_H as usize - 2),
    );
    let var_on = oklab_chroma_variance_in_rect(
        &gpu_raw_on,
        TEST_W as usize,
        2..(TEST_W as usize - 2),
        2..(TEST_H as usize - 2),
    );
    assert!(
        var_on <= var_off,
        "High-ISO RAW guided OKLab must reduce (never invert/amplify) chroma variance: off={var_off:.6}, on={var_on:.6}"
    );

    // 2. RGB with explicit NLM denoise_chroma = 0.6 + selective red push + non-identity exposure &
    //    contrast: must achieve <= 1 LSB GPU<->CPU parity!
    let rgb_noisy = build_noisy_red_and_step_edge_rgb8(TEST_W, TEST_H);
    let rgb_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        grain_amount: 0.0,
        exposure_compensation: 0.25,
        contrast: 1.25,
        denoise_chroma: 0.60,
        hsl_sat_reds: SELECTIVE_RED_BOOST,
        color_curves: Some(ColorCurvesConfig {
            guided_oklab_chroma_smooth: 1.0,
            ..ColorCurvesConfig::default()
        }),
        ..FilmRecipe::default()
    };
    let u_rgb = FilmSimUniforms::from_recipe(&rgb_recipe, (TEST_W, TEST_H), None);
    let gpu_rgb = pipeline
        .process_rgb_with_uniforms(&rgb_noisy, TEST_W, TEST_H, &rgb_recipe, None, u_rgb)
        .expect("GPU denoise_chroma + guided OKLab");
    let cpu_rgb = cpu_grade_rgb_with_uniforms_reference(
        &rgb_noisy,
        TEST_W,
        TEST_H,
        &rgb_recipe,
        None,
        &u_rgb,
    );
    let diff_rgb = max_abs_lsb(&gpu_rgb, &cpu_rgb);
    assert!(
        diff_rgb <= MAX_PARITY_LSB,
        "RGB denoise_chroma + guided OKLab GPU vs CPU mismatch: max_lsb={diff_rgb}"
    );
}

#[test]
fn grade_f32_honors_guided_oklab_chroma_smooth_on_16bit_export_path() {
    let rgb_noisy = build_noisy_red_and_step_edge_rgb8(TEST_W, TEST_H);
    let make_recipe = |guided: f32| FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        grain_amount: 0.0,
        hsl_sat_reds: SELECTIVE_RED_BOOST,
        color_curves: Some(ColorCurvesConfig {
            guided_oklab_chroma_smooth: guided,
            ..ColorCurvesConfig::default()
        }),
        ..FilmRecipe::default()
    };
    let out_off = cpu_grade_rgb_to_rgb_f32(&rgb_noisy, TEST_W, TEST_H, &make_recipe(0.0), None);
    let out_on = cpu_grade_rgb_to_rgb_f32(&rgb_noisy, TEST_W, TEST_H, &make_recipe(1.0), None);
    let var_off = oklab_chroma_variance_f32_in_rect(
        &out_off,
        TEST_W as usize,
        2..(TEST_W as usize - 2),
        2..(TEST_H as usize / 2 - 2),
    );
    let var_on = oklab_chroma_variance_f32_in_rect(
        &out_on,
        TEST_W as usize,
        2..(TEST_W as usize - 2),
        2..(TEST_H as usize / 2 - 2),
    );
    let reduction = 1.0 - (var_on / var_off.max(1.0e-12));
    assert!(
        reduction >= MIN_CHROMA_VARIANCE_REDUCTION,
        "cpu_grade_rgb_to_rgb_f32 guided OKLab must reduce chroma variance >= 40%, got {:.1}%",
        reduction * 100.0
    );
}

#[test]
fn viewfinder_api_executes_channel_isolation_and_preclip_gamut_warning() {
    let base_req = |recipe: FilmRecipe| LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::ColorCheckerStudio,
        width: 48,
        height: 32,
        recipe,
        stock_id: None,
        iso: 100,
        shutter_speed_s: 1.0 / 125.0,
        focus_distance_m: 2.0,
        time_sec: 0.0,
        use_bayer_raw_pipeline: false,
    };
    let frame_off = render_live_viewfinder_frame(base_req(FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    }))
    .expect("viewfinder off");
    let frame_iso = render_live_viewfinder_frame(base_req(FilmRecipe {
        grain_amount: 0.0,
        overlays: MonitoringOverlays::NONE,
        peaking_sensitivity: 0.0,
        channel_isolation_mode: ChannelIsolationMode::Red,
        ..FilmRecipe::default()
    }))
    .expect("viewfinder red isolation");
    let rgb_off = decode_24bit_bmp_to_rgb8(&frame_off.graded_bmp_bytes, 48, 32);
    let rgb_iso = decode_24bit_bmp_to_rgb8(&frame_iso.graded_bmp_bytes, 48, 32);
    assert_ne!(rgb_off, rgb_iso, "Red isolation must alter viewfinder BMP");
    for px in rgb_iso.as_chunks::<RGB_CHANNELS>().0 {
        assert_eq!(px[0], px[1], "Red isolation pixel must be monochrome");
        assert_eq!(px[1], px[2], "Red isolation pixel must be monochrome");
    }

    let frame_gamut = render_live_viewfinder_frame(base_req(FilmRecipe {
        grain_amount: 0.0,
        exposure_compensation: 2.5,
        overlays: MonitoringOverlays::NONE,
        peaking_sensitivity: 0.0,
        gamut_warning_space: GamutWarningSpace::Rec709,
        ..FilmRecipe::default()
    }))
    .expect("viewfinder gamut warning");
    let rgb_gamut = decode_24bit_bmp_to_rgb8(&frame_gamut.graded_bmp_bytes, 48, 32);
    let checker_hits = rgb_gamut
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .filter(|px| is_checker_pixel(*px))
        .count();
    assert!(
        checker_hits > 0,
        "render_live_viewfinder_frame must stamp checkerboard on overexposed Rec.709 pixels"
    );
}

#[test]
fn preclip_rec2020_gamut_warning_and_channel_isolation_zebra_luma_order() {
    let plane_w = 32_u32;
    let plane_h = 16_u32;
    let wide_plane = vec![[0.0_f32, 0.85, 0.0]; (plane_w * plane_h) as usize];
    let mut graded_u8 = vec![40_u8, 200, 40].repeat((plane_w * plane_h) as usize);
    let gamut_recipe = FilmRecipe {
        gamut_warning_space: GamutWarningSpace::Rec709,
        ..FilmRecipe::default()
    };
    apply_preview_overlays_with_preclip_gamut_in_place(
        &mut graded_u8,
        PreclipGamutSource::FloatPlane {
            plane: &wide_plane,
            working_space: WorkingSpaceMode::DisplayRec2020,
        },
        None,
        plane_w,
        plane_h,
        &gamut_recipe,
    );
    assert!(
        is_checker_pixel(&graded_u8[0..RGB_CHANNELS]),
        "wide-gamut DisplayRec2020 green must trigger Rec.709 gamut checkerboard"
    );

    let pipeline = shared_pipeline();
    let warm_hi_plane = vec![[1.0_f32, 1.0, 0.63]; (OVERLAY_W * OVERLAY_H) as usize];
    let iso_zebra_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        grain_amount: 0.0,
        overlays: MonitoringOverlays {
            zebra_stripes_enabled: true,
            ..MonitoringOverlays::NONE
        },
        channel_isolation_mode: ChannelIsolationMode::Blue,
        ..FilmRecipe::default()
    };
    let u_iz = FilmSimUniforms::from_recipe(&iso_zebra_recipe, (OVERLAY_W, OVERLAY_H), None);
    let gpu_iz = dispatch_gpu_float_plane(
        pipeline,
        &warm_hi_plane,
        (OVERLAY_W, OVERLAY_H),
        &iso_zebra_recipe,
        u_iz,
        true,
    );
    let cpu_iz = cpu_grade_float_plane_preview_with_uniforms_reference(
        &warm_hi_plane,
        OVERLAY_W,
        OVERLAY_H,
        &iso_zebra_recipe,
        None,
        &u_iz,
    );
    assert!(
        max_abs_lsb(&gpu_iz, &cpu_iz) <= MAX_PARITY_LSB,
        "ChannelIsolation + Zebra GPU vs CPU mismatch"
    );
    let mut host_iz = vec![255_u8, 255, 160].repeat((OVERLAY_W * OVERLAY_H) as usize);
    apply_preview_overlays_in_place(&mut host_iz, OVERLAY_W, OVERLAY_H, &iso_zebra_recipe);
    let zebra_pixels = host_iz
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .filter(|px| px[0] >= 250 && px[1] <= 40 && px[2] <= 40)
        .count();
    assert!(
        zebra_pixels > 0,
        "Zebra must fire from unmodified pre-isolation luma even when Blue channel is isolated"
    );
}

#[test]
fn web_preview_recipe_has_preview_overlays_covers_gamut_and_channel_isolation() {
    assert!(!recipe_has_preview_overlays(&FilmRecipe::default()));
    assert!(recipe_has_preview_overlays(&FilmRecipe {
        gamut_warning_space: GamutWarningSpace::Rec709,
        ..FilmRecipe::default()
    }));
    assert!(recipe_has_preview_overlays(&FilmRecipe {
        channel_isolation_mode: ChannelIsolationMode::Red,
        ..FilmRecipe::default()
    }));
}

#[test]
fn mono_contrast_filter_and_non_finite_gamut_warning_gpu_cpu_parity() {
    let pipeline = shared_pipeline();

    // 1. MonoContrastFilter::Red + GamutWarningSpace::Rec709 on wide-gamut Rec.2020 must match
    //    between GPU and CPU (both collapse to monochrome luma before gamut check).
    let mono_plane = vec![[0.05_f32, 0.85, 0.05]; (OVERLAY_W * OVERLAY_H) as usize];
    let mono_recipe = FilmRecipe {
        is_raw: RecipeInputDomain::Raw,
        grain_amount: 0.0,
        mono_contrast_filter: MonoContrastFilter::Red,
        gamut_warning_space: GamutWarningSpace::Rec709,
        ..FilmRecipe::default()
    };
    let u_mono = FilmSimUniforms::from_recipe(&mono_recipe, (OVERLAY_W, OVERLAY_H), None)
        .with_scene_linear_rec2020(
            mono_recipe.effective_temperature_k(),
            mono_recipe.effective_tint(),
        );
    let gpu_mono = dispatch_gpu_float_plane(
        pipeline,
        &mono_plane,
        (OVERLAY_W, OVERLAY_H),
        &mono_recipe,
        u_mono,
        true,
    );
    let cpu_mono = cpu_grade_float_plane_preview_with_uniforms_reference(
        &mono_plane,
        OVERLAY_W,
        OVERLAY_H,
        &mono_recipe,
        None,
        &u_mono,
    );
    let diff_mono = max_abs_lsb(&gpu_mono, &cpu_mono);
    assert!(
        diff_mono <= MAX_PARITY_LSB,
        "MonoContrastFilter + GamutWarning GPU vs CPU mismatch: max_lsb={diff_mono}"
    );
    assert!(
        !is_checker_pixel(&gpu_mono[0..RGB_CHANNELS]),
        "Monochrome-collapsed positive luma must not falsely trigger Rec.709 out-of-gamut"
    );

    // 2. Non-finite inputs ([NaN, 0.5, 0.5], [NaN; 3], [+Inf, 0.5, 0.5], [-Inf, 0.5, 0.5]) must
    //    deterministically flag out-of-gamut on BOTH GPU and CPU across all 4 active spaces.
    let w = 32_u32;
    let h = 16_u32;
    let mut non_finite_plane = vec![[0.25_f32, 0.25, 0.25]; (w * h) as usize];
    let bad_samples = [
        [f32::NAN, 0.5, 0.5],
        [f32::NAN, f32::NAN, f32::NAN],
        [f32::INFINITY, 0.5, 0.5],
        [f32::NEG_INFINITY, 0.5, 0.5],
    ];
    for row in 0..(h as usize) {
        for col in 0..(w as usize) {
            let bucket = (col / CHECKER_CELL_PX).min(bad_samples.len() - 1);
            non_finite_plane[row * (w as usize) + col] = bad_samples[bucket];
        }
    }
    for space in [
        GamutWarningSpace::Rec709,
        GamutWarningSpace::DisplayP3,
        GamutWarningSpace::Rec2020,
        GamutWarningSpace::SpectralLocus,
    ] {
        let nf_recipe = FilmRecipe {
            is_raw: RecipeInputDomain::Raw,
            grain_amount: 0.0,
            gamut_warning_space: space,
            ..FilmRecipe::default()
        };
        let u_nf = FilmSimUniforms::from_recipe(&nf_recipe, (w, h), None)
            .with_scene_linear_rec2020(
                nf_recipe.effective_temperature_k(),
                nf_recipe.effective_tint(),
            );
        let gpu_nf =
            dispatch_gpu_float_plane(pipeline, &non_finite_plane, (w, h), &nf_recipe, u_nf, true);
        let cpu_nf = cpu_grade_float_plane_preview_with_uniforms_reference(
            &non_finite_plane,
            w,
            h,
            &nf_recipe,
            None,
            &u_nf,
        );
        let diff_nf = max_abs_lsb(&gpu_nf, &cpu_nf);
        assert!(
            diff_nf <= MAX_PARITY_LSB,
            "Non-finite GamutWarningSpace::{space:?} GPU vs CPU mismatch: max_lsb={diff_nf}"
        );
        for bucket in 0..bad_samples.len() {
            let col = bucket * CHECKER_CELL_PX + 2;
            let idx = (2 * (w as usize) + col) * RGB_CHANNELS;
            assert!(
                is_checker_pixel(&gpu_nf[idx..idx + RGB_CHANNELS]),
                "Non-finite bucket {bucket} must flag out-of-gamut in {space:?}"
            );
        }
    }
}
