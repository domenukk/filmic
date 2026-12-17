use super::*;
use crate::{
    presets::{FilmStockId, preset_for_stock},
    recipe::{LensCorrectionMode, MonitoringOverlays},
};

#[test]
fn describe_recipe_edit_delta_matches_primary_optics_geometry_hsl_and_extended_fields() {
    let base = FilmRecipe::default();

    let mut r = base.clone();
    r.exposure_compensation = 0.7;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Exposure +0.7 EV"
    );

    let mut r = base.clone();
    r.exposure_compensation = -1.3;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Exposure -1.3 EV"
    );

    let mut r = base.clone();
    r.contrast = 1.25;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Contrast 1.25×"
    );

    let mut r = base.clone();
    r.temperature = 6400.0;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Temp 6400K");

    let mut r = base.clone();
    r.tint = -12.0;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Tint -12");

    let mut r = base.clone();
    r.tonemap_mode = crate::recipe::TonemapMode::Sigmoid;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Tonemap · Sigmoid"
    );

    let mut r = base.clone();
    r.color_space = crate::color_science::OutputColorSpace::DisplayP3;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Gamut · Display P3"
    );

    let mut r = base.clone();
    r.grain_amount = 0.45;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Grain Strength 45%"
    );

    let mut r = base.clone();
    r.clarity = -0.2;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Clarity -20%");

    let mut r = base.clone();
    r.mono_contrast_filter = MonoContrastFilter::Red;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Contrast Filter · red"
    );

    let mut r = base.clone();
    r.film_format_gauge = crate::presets::FilmFormatGauge::Medium6x7;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Film Format · 6×7 Medium"
    );

    let mut r = base.clone();
    r.cross_process_mode = crate::color_science::CrossProcessMode::LumaSkinPro;
    assert_eq!(
        describe_recipe_edit_delta(base, r),
        "Chemistry · Portrait Luma & Skin Uniformity"
    );
}

#[test]
fn describe_recipe_edit_delta_matches_geometry_hsl_and_extended_fields() {
    let base = FilmRecipe::default();

    let mut r = base.clone();
    r.horizon_roll_deg = 2.5;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Horizon +2.5°");

    let mut r = base.clone();
    r.negative_scan_inversion = true;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Negative Scan On"
    );

    let mut r = base.clone();
    r.hsl_hue_blue = -10.0;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Blue Hue -10°");

    let mut r = base.clone();
    r.hsl_sat_greens = 0.35;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Green Sat +35%"
    );

    let mut r = base.clone();
    r.hsl_lum_oranges = -0.15;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Orange Lum -15%"
    );

    let mut r = base.clone();
    r.defringe_amount = 0.6;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Defringe 60%");

    let mut r = base.clone();
    r.moire_suppression = 0.4;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Moiré 40%");

    let mut r = base.clone();
    r.diffusion_amount = 0.25;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Diffusion 25%");

    let mut r = base.clone();
    r.dehaze_amount = 0.30;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Dehaze +30%");

    let mut r = base.clone();
    r.hdr_headroom = 1.0;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "HDR Headroom +1.0 EV"
    );

    let mut r = base.clone();
    r.lens_correction = LensCorrectionMode::Off;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Lens Correction · Off"
    );

    let mut r = base.clone();
    r.awb_shift_kelvin = 450.0;
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "AWB Shift +450K"
    );

    let mut r = base.clone();
    r.color_matrix[0] = 1.15;
    assert_eq!(describe_recipe_edit_delta(base.clone(), r), "Color Matrix");

    let mut r = base.clone();
    r.name = "Kyoto Dusk".to_string();
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), r),
        "Recipe · Kyoto Dusk"
    );

    // Identical fallback
    assert_eq!(
        describe_recipe_edit_delta(base.clone(), base),
        "Adjust Default Pro"
    );
}

#[test]
fn extract_and_apply_film_sim_preserve_creative_vs_raw_develop_fields() {
    let photo = FilmRecipe {
        name: "Street Gold".to_string(),
        contrast: 1.35,
        grain_amount: 0.4,
        exposure_compensation: 0.67,
        awb_shift_kelvin: 350.0,
        awb_shift_tint: -4.0,
        shadow_lift: 0.22,
        highlight_rolloff: 0.30,
        hdr_intensity: 0.50,
        horizon_roll_deg: 3.5,
        overlays: MonitoringOverlays {
            zebra_stripes_enabled: true,
            false_color_enabled: false,
            waveform_enabled: true,
        },
        ..FilmRecipe::default()
    };
    let sim = extract_film_sim_recipe(photo);
    assert!((sim.contrast - 1.35).abs() < 1e-5);
    assert!((sim.grain_amount - 0.4).abs() < 1e-5);
    assert!((sim.default_exposure_ev - 0.67).abs() < 1e-5);
    assert!((sim.awb_shift_kelvin - 350.0).abs() < 1e-5);
    assert!((sim.shadow_lift).abs() < 1e-6);
    assert!((sim.highlight_rolloff).abs() < 1e-6);
    assert!((sim.horizon_roll_deg).abs() < 1e-6);
    assert!(!sim.overlays.any_enabled());

    // Applying sim onto raw_state without explicit EV override adopts sim's default_exposure_ev.
    let raw_auto_ev = FilmRecipe {
        shadow_lift: 0.18,
        highlight_rolloff: 0.25,
        horizon_roll_deg: -1.5,
        iso: 1600,
        exposure_compensation: 0.0,
        default_exposure_ev: 0.0,
        ..FilmRecipe::default()
    };
    let applied_default = apply_film_sim_preserving_raw_develop(sim.clone(), raw_auto_ev.clone());
    assert!((applied_default.contrast - 1.35).abs() < 1e-5);
    assert!((applied_default.shadow_lift - 0.18).abs() < 1e-5);
    assert!((applied_default.horizon_roll_deg - (-1.5)).abs() < 1e-5);
    assert_eq!(applied_default.iso, 1600);
    assert!((applied_default.exposure_compensation - 0.67).abs() < 1e-5);

    // Explicit per-shot EV override on raw_state survives sim application.
    let raw_explicit_ev = FilmRecipe {
        exposure_compensation: -1.0,
        ..raw_auto_ev
    };
    let applied_override = apply_film_sim_preserving_raw_develop(sim, raw_explicit_ev);
    assert!((applied_override.exposure_compensation - (-1.0)).abs() < 1e-5);
}

#[test]
fn push_pull_stops_and_mono_wratten_filter_preserve_calibration() {
    let base = FilmRecipe {
        contrast: 1.0,
        grain_amount: 0.20,
        grain_roughness: 0.80,
        shadow_lift: 0.05,
        exposure_compensation: 0.0,
        ..FilmRecipe::default()
    };
    let pull1 = apply_film_push_pull_stops(base.clone(), -1.0);
    assert!((pull1.exposure_compensation - (-0.50)).abs() < 1e-5);
    assert!((pull1.contrast - 0.86).abs() < 1e-5);
    assert!((pull1.grain_amount - 0.14).abs() < 1e-5);

    let box_speed = apply_film_push_pull_stops(base.clone(), 0.0);
    assert!((box_speed.exposure_compensation - base.exposure_compensation).abs() < 1e-5);
    assert!((box_speed.contrast - base.contrast).abs() < 1e-5);

    let push1 = apply_film_push_pull_stops(base.clone(), 1.0);
    assert!((push1.exposure_compensation - 0.60).abs() < 1e-5);
    assert!((push1.contrast - 1.16).abs() < 1e-5);
    assert!((push1.grain_amount - 0.30).abs() < 1e-5);

    let push2 = apply_film_push_pull_stops(base.clone(), 2.0);
    assert!((push2.exposure_compensation - 1.15).abs() < 1e-5);
    assert!((push2.contrast - 1.32).abs() < 1e-5);
    assert!((push2.grain_amount - 0.42).abs() < 1e-5);

    let half_push = apply_film_push_pull_stops(base, 0.5);
    assert!((half_push.exposure_compensation - 0.30).abs() < 1e-5);

    // Mono Wratten filter preserves B&W stock's calibrated color_matrix and restores baseline on None.
    let mono_preset = preset_for_stock(FilmStockId::ClassicBw).recipe;
    let baseline = mono_preset.color_matrix.clone();
    let with_red = apply_mono_contrast_filter_preserving_matrix(
        mono_preset,
        MonoContrastFilter::Red,
        baseline.clone(),
    );
    assert_eq!(with_red.mono_contrast_filter, MonoContrastFilter::Red);
    assert_eq!(with_red.color_matrix, baseline);

    let mut mutated_mono = with_red;
    mutated_mono.color_matrix[0] = 1.42;
    let cleared = apply_mono_contrast_filter_preserving_matrix(
        mutated_mono,
        MonoContrastFilter::None,
        baseline.clone(),
    );
    assert_eq!(cleared.mono_contrast_filter, MonoContrastFilter::None);
    assert_eq!(cleared.color_matrix, baseline);
}

fn assert_s79_5b_recipe_parity(actual: &FilmRecipe, expected: &FilmRecipe) {
    assert_eq!(actual.color_curves, expected.color_curves);
    assert_eq!(actual.gamut_warning_space, expected.gamut_warning_space);
    assert_eq!(
        actual.channel_isolation_mode,
        expected.channel_isolation_mode
    );
    assert_eq!(actual.dehaze_mode, expected.dehaze_mode);
    assert_eq!(actual.graduated_nd, expected.graduated_nd);
    assert_eq!(actual.local_contrast_mode, expected.local_contrast_mode);
    assert_eq!(
        actual.local_laplacian_config,
        expected.local_laplacian_config
    );
}

#[test]
fn frb_photo_edit_document_round_trip_and_auto_solve_preserve_all_s79_5b_fields() {
    use crate::{
        recipe::{
            AutoSolveKind, ChannelIsolationMode, ColorCurvesConfig, DehazeMode, GamutWarningSpace,
            GraduatedNdRecipe, LocalContrastMode, LocalLaplacianConfig,
        },
        scopes::encode_rgb_to_bmp,
    };

    let curves = ColorCurvesConfig {
        master_luma: Some(FreeformSplineCurve {
            points: vec![
                SplineControlPoint::new(0.0, 0.0),
                SplineControlPoint::new(0.35, 0.28),
                SplineControlPoint::new(0.75, 0.84),
                SplineControlPoint::new(1.0, 1.0),
            ],
        }),
        red: None,
        green: None,
        blue: None,
        chroma_by_luma: Some([1.0, 1.0, 1.12, 1.24, 1.15, 1.0, 0.95, 0.90]),
        chroma_by_chroma: Some([1.0, 1.10, 1.18, 1.0, 1.0, 0.92, 0.85, 0.80]),
        guided_oklab_chroma_smooth: 0.42,
    };
    let source = sanitize_recipe(FilmRecipe {
        color_curves: Some(curves),
        gamut_warning_space: GamutWarningSpace::DisplayP3,
        channel_isolation_mode: ChannelIsolationMode::Luminance,
        dehaze_mode: DehazeMode::DarkChannelGuided,
        graduated_nd: Some(GraduatedNdRecipe {
            density_stops: 2.5,
            anchor_x: 0.5,
            anchor_y: 0.44,
            angle_deg: -12.0,
            softness: 0.38,
            tint_rgb: [1.0, 0.96, 0.92],
        }),
        local_contrast_mode: LocalContrastMode::FastLocalLaplacian,
        local_laplacian_config: Some(LocalLaplacianConfig {
            detail_fine: 0.35,
            detail_medium: 0.20,
            detail_coarse: -0.10,
            edge_sigma: 0.22,
            shadow_lift: 0.15,
            highlight_pull: 0.25,
        }),
        ..FilmRecipe::default()
    });

    let frb_doc = decompose_recipe_to_edit_document(source.clone());
    assert_s79_5b_recipe_parity(&compile_photo_edit_document(frb_doc.clone()), &source);

    let (w, h) = (24_u32, 48_u32);
    let mut rgb = vec![120_u8; (w * h * 3) as usize];
    for px in rgb[..(w * 4 * 3) as usize].as_chunks_mut::<3>().0 {
        *px = [220, 148, 96];
    }
    let bmp = encode_rgb_to_bmp(&rgb, w, h);
    let outcome =
        run_photo_auto_solve(AutoSolveKind::NegativeDmin, frb_doc, bmp, 200, None).expect("solve");
    let after = outcome.compiled_recipe;
    assert!(after.negative_scan_inversion);
    assert!(
        after
            .negative_scan_config
            .is_some_and(|c| c.enabled && c.dmin_rgb[0] > 0.6)
    );
    assert_s79_5b_recipe_parity(&after, &source);
}

fn assert_clean_delta_cases(base: &FilmRecipe, cases: &[(&str, FilmRecipe)]) {
    for (expected_label, next) in cases {
        let got = describe_recipe_edit_delta(base.clone(), next.clone());
        assert_eq!(got, *expected_label);
        for forbidden in [
            "Wratten",
            "Tiffen",
            "Kodak",
            "PCHIP",
            "LLAP",
            "Beer-Lambert",
        ] {
            assert!(!got.contains(forbidden), "leaked brand/jargon in `{got}`");
        }
    }
}

#[test]
fn describe_recipe_edit_delta_covers_s79_optics_and_local_detail_fields() {
    use crate::{
        color_science::OpticalMistProfile,
        recipe::{
            DehazeMode, GraduatedNdRecipe, HalationResponseMode, LocalContrastMode,
            LocalLaplacianConfig,
        },
    };

    let base = FilmRecipe::default();
    let mut r_prof = base.clone();
    r_prof.optical_mist_profile = OpticalMistProfile::WarmHalo;
    let mut r_str = base.clone();
    r_str.optical_mist_strength = 0.65;
    let mut r_scale = base.clone();
    r_scale.optical_mist_scale = 1.5;
    let mut r_warm = base.clone();
    r_warm.optical_mist_warmth = 0.30;
    let mut r_dehaze = base.clone();
    r_dehaze.dehaze_mode = DehazeMode::DarkChannelGuided;
    let mut r_bounce = base.clone();
    r_bounce.halation_bounces = 4;
    let mut r_hal_resp = base.clone();
    r_hal_resp.halation_energy_conserving = HalationResponseMode::EnergyConserving;
    let mut r_gnd = base.clone();
    r_gnd.graduated_nd = Some(GraduatedNdRecipe {
        density_stops: 2.0,
        ..GraduatedNdRecipe::default()
    });
    let mut r_lcm = base.clone();
    r_lcm.local_contrast_mode = LocalContrastMode::FastLocalLaplacian;
    let mut r_llap = base.clone();
    r_llap.local_laplacian_config = Some(LocalLaplacianConfig {
        detail_fine: 0.40,
        ..LocalLaplacianConfig::default()
    });
    assert_clean_delta_cases(
        &base,
        &[
            ("Optical Mist · Warm Halo", r_prof),
            ("Optical Mist 65%", r_str),
            ("Mist Scale 1.50×", r_scale),
            ("Mist Warmth +30%", r_warm),
            ("Dehaze · Guided Dehaze", r_dehaze),
            ("Halation Bounces 4×", r_bounce),
            ("Halation · Balanced", r_hal_resp),
            ("Graduated ND 2.0 EV", r_gnd),
            ("Local Contrast · Local Detail", r_lcm),
            ("Local Detail · Fine +40%", r_llap),
        ],
    );
}

#[test]
fn describe_recipe_edit_delta_covers_s79_spectral_scan_curves_and_monitoring() {
    use crate::{
        color_science::{
            DirCouplerMode, NegativeScanConfig, SpectralCustomFilter, SpectralEmulsionMode,
            SpectralEnlargerConfig, SpectralFilterShape, SpectralGlassFilter,
        },
        recipe::{ChannelIsolationMode, ColorCurvesConfig, GamutWarningSpace},
    };

    let base = FilmRecipe::default();
    let mut r_glass = base.clone();
    r_glass.spectral_glass_filter = SpectralGlassFilter::DidymiumSodiumNotch;
    let mut r_custom = base.clone();
    r_custom.spectral_custom_filter = Some(SpectralCustomFilter {
        shape: SpectralFilterShape::Bandpass,
        ..SpectralCustomFilter::default()
    });
    let mut r_dir = base.clone();
    r_dir.dir_coupler_mode = DirCouplerMode::FullDensityNeutralPreserving;
    let mut r_emul = base.clone();
    r_emul.spectral_emulsion_mode = SpectralEmulsionMode::AnalyticalPrintCascade;
    let mut r_enl = base.clone();
    r_enl.spectral_enlarger_config = Some(SpectralEnlargerConfig {
        filter_c: 0.35,
        ..SpectralEnlargerConfig::default()
    });
    let mut r_neg = base.clone();
    r_neg.negative_scan_config = Some(NegativeScanConfig {
        enabled: true,
        ..NegativeScanConfig::default()
    });
    let mut r_curves = base.clone();
    r_curves.color_curves = Some(ColorCurvesConfig {
        guided_oklab_chroma_smooth: 0.50,
        ..ColorCurvesConfig::default()
    });
    let mut r_gamut = base.clone();
    r_gamut.gamut_warning_space = GamutWarningSpace::DisplayP3;
    let mut r_chan = base.clone();
    r_chan.channel_isolation_mode = ChannelIsolationMode::Luminance;
    assert_clean_delta_cases(
        &base,
        &[
            ("Glass Filter · Sodium 589", r_glass),
            ("Custom Filter · Bandpass", r_custom),
            ("Full Density DIR", r_dir),
            ("Emulsion · Print Enlarger", r_emul),
            ("Print Enlarger · Cyan 0.35", r_enl),
            ("Negative Scan On", r_neg),
            ("Chroma Smooth 50%", r_curves),
            ("Gamut Check · Display P3", r_gamut),
            ("Channel View · Luma", r_chan),
        ],
    );
}

#[test]
fn sample_freeform_spline_curve_matches_pchip_ssot_smoothly() {
    use crate::color_science::evaluate_freeform_spline_curve;

    let points = vec![
        SplineControlPoint::new(0.0, 0.0),
        SplineControlPoint::new(0.25, 0.12),
        SplineControlPoint::new(0.75, 0.88),
        SplineControlPoint::new(1.0, 1.0),
    ];
    let samples = sample_freeform_spline_curve(points.clone(), 64);
    assert_eq!(samples.len(), 64);
    let curve = FreeformSplineCurve { points };
    for (i, &y) in samples.iter().enumerate() {
        let idx = u16::try_from(i).unwrap_or(0);
        let x = f32::from(idx) / 63.0;
        let exact = evaluate_freeform_spline_curve(&curve, x);
        assert!((y - exact).abs() <= 1e-6);
        if i > 0 {
            assert!(y >= samples[i - 1] - 1e-6, "spline must stay monotone");
        }
    }
}
