use super::*;
use crate::presets::preset_for_stock;

/// Canonical linear AP1 test points from the Academy S-2016-001 specification (including negative
/// sub-black, zero, linear toe, the $2^{-7}$ cut point, 18% middle gray, unity, and super-whites).
const ROUND_TRIP_SAMPLES: [f32; 8] = [-0.05, 0.0, 0.001, 0.007_812_5, 0.18, 1.0, 16.0, 222.86];
/// Maximum absolute/relative round-trip error allowed by S7b.
const MAX_ROUND_TRIP_ERR: f32 = 1e-5;
/// Expected `ACEScct` value for 18% middle gray (`0.18` linear AP1).
const EXPECTED_MID_GRAY_CCT: f32 = 0.413_588_4;

#[test]
fn aces_cct_scalar_and_rgb_round_trip_within_1e_minus_5() {
    for &x in &ROUND_TRIP_SAMPLES {
        let encoded = aces_cct_encode(x);
        let decoded = aces_cct_decode(encoded);
        let abs_err = (decoded - x).abs();
        if x <= ACESCCT_CUT_LINEAR {
            assert!(
                abs_err < MAX_ROUND_TRIP_ERR,
                "toe sample {x}: encoded={encoded}, decoded={decoded}, abs_err={abs_err}"
            );
        } else {
            let rel_err = abs_err / x;
            assert!(
                rel_err < MAX_ROUND_TRIP_ERR,
                "log sample {x}: encoded={encoded}, decoded={decoded}, rel_err={rel_err}"
            );
            if x <= 1.0 {
                assert!(
                    abs_err < MAX_ROUND_TRIP_ERR,
                    "sample {x}: abs_err={abs_err}"
                );
            }
        }
    }

    // Verify continuity at the 2^-7 cut point and exact 18% mid-gray value.
    let at_cut = aces_cct_encode(ACESCCT_CUT_LINEAR);
    assert!((at_cut - ACESCCT_CUT_LOG).abs() < MAX_ROUND_TRIP_ERR);
    let mid_gray = aces_cct_encode(0.18);
    assert!((mid_gray - EXPECTED_MID_GRAY_CCT).abs() < MAX_ROUND_TRIP_ERR);

    // RGB triple round-trip
    let rgb_in = [0.001, 0.18, 1.0];
    let rgb_cct = aces_cct_encode_rgb(rgb_in);
    let rgb_out = aces_cct_decode_rgb(rgb_cct);
    for ch in 0..3 {
        assert!((rgb_out[ch] - rgb_in[ch]).abs() < MAX_ROUND_TRIP_ERR);
    }
}

#[test]
fn camera_to_ap1_and_srgb_ap1_round_trip() {
    let test_colors = [
        [0.0, 0.0, 0.0],
        [0.18, 0.18, 0.18],
        [1.0, 1.0, 1.0],
        [0.75, 0.25, 0.10],
        [0.12, 0.64, 0.88],
    ];
    for srgb in test_colors {
        let ap1_direct = srgb_linear_to_ap1(srgb);
        let ap1_from_camera = camera_to_ap1(srgb, &SRGB_LINEAR_TO_XYZ_D50_MATRIX);
        let back_to_srgb = ap1_to_srgb_linear(ap1_direct);
        let back_from_camera = ap1_to_srgb_linear(ap1_from_camera);
        for ch in 0..3 {
            assert!(
                (ap1_direct[ch] - ap1_from_camera[ch]).abs() < MAX_ROUND_TRIP_ERR,
                "srgb={srgb:?} ch={ch}: direct={} vs camera={}",
                ap1_direct[ch],
                ap1_from_camera[ch]
            );
            assert!(
                (back_to_srgb[ch] - srgb[ch]).abs() < MAX_ROUND_TRIP_ERR,
                "srgb={srgb:?} ch={ch}: round-trip={}",
                back_to_srgb[ch]
            );
            assert!(
                (back_from_camera[ch] - srgb[ch]).abs() < MAX_ROUND_TRIP_ERR,
                "srgb={srgb:?} ch={ch}: camera round-trip={}",
                back_from_camera[ch]
            );
        }
    }
}

#[test]
fn export_aces_cct_look_cube_lut_parses_cleanly_and_distinguishes_stocks() {
    let color_stock = FilmStockId::NostalgicSun;
    let mono_stock = FilmStockId::ClassicBw;
    let color_recipe = preset_for_stock(color_stock).recipe;
    let mono_recipe = preset_for_stock(mono_stock).recipe;

    let color_cube = export_aces_cct_look_cube_lut(&color_recipe, Some(color_stock), "Portra400")
        .expect("export color stock .cube");
    let mono_cube = export_aces_cct_look_cube_lut(&mono_recipe, Some(mono_stock), "Acros100")
        .expect("export mono stock .cube");

    let parsed_color = CubeLut3D::parse(&color_cube).expect("parse color .cube");
    let parsed_mono = CubeLut3D::parse(&mono_cube).expect("parse mono .cube");

    assert_eq!(parsed_color.title.as_deref(), Some("Portra400"));
    assert_eq!(parsed_mono.title.as_deref(), Some("Acros100"));
    assert_eq!(parsed_color.dimension, SHADER_BUFFER_LUT_DIM);
    assert_eq!(parsed_mono.dimension, SHADER_BUFFER_LUT_DIM);
    for ch in 0..3 {
        assert!(parsed_color.domain_min[ch].abs() < MAX_ROUND_TRIP_ERR);
        assert!((parsed_color.domain_max[ch] - 1.0).abs() < MAX_ROUND_TRIP_ERR);
    }
    assert_ne!(parsed_color.rgba_floats, parsed_mono.rgba_floats);

    // Sampling a chromatic ACEScct input through the monochrome stock LUT must produce a neutral
    // (R == G == B) output, whereas the color negative stock preserves chroma.
    let chromatic_cct = aces_cct_encode_rgb([0.65, 0.22, 0.08]);
    let graded_color = parsed_color.sample_tetrahedral(chromatic_cct);
    let graded_mono = parsed_mono.sample_tetrahedral(chromatic_cct);
    assert!(
        (graded_mono[0] - graded_mono[1]).abs() < 1e-4
            && (graded_mono[1] - graded_mono[2]).abs() < 1e-4,
        "mono LUT output must be neutral: {graded_mono:?}"
    );
    assert!(
        (graded_color[0] - graded_color[2]).abs() > 0.05,
        "color LUT output must retain chromatic separation: {graded_color:?}"
    );
}

#[test]
fn aces_cc_scalar_and_rgb_round_trip() {
    let test_samples: [f32; 7] = [
        0.0,
        0.000_015_258_789,
        0.000_030_517_578,
        0.18,
        1.0,
        16.0,
        100.0,
    ];
    for &x in &test_samples {
        let encoded = aces_cc_encode(x);
        let decoded = aces_cc_decode(encoded);
        let abs_err = (decoded - x).abs();
        if x <= ACESCC_CUT_LINEAR {
            assert!(
                abs_err < MAX_ROUND_TRIP_ERR,
                "ACEScc toe sample {x}: encoded={encoded}, decoded={decoded}, abs_err={abs_err}"
            );
        } else {
            let rel_err = abs_err / x;
            assert!(
                rel_err < MAX_ROUND_TRIP_ERR,
                "ACEScc log sample {x}: encoded={encoded}, decoded={decoded}, rel_err={rel_err}"
            );
        }
    }

    // Continuity at 2^-15 cut point
    let at_cut = aces_cc_encode(ACESCC_CUT_LINEAR);
    assert!((at_cut - ACESCC_CUT_LOG).abs() < MAX_ROUND_TRIP_ERR);

    // Negative / zero handling
    assert!((aces_cc_encode(-0.1) - ACESCC_MIN_LOG).abs() < MAX_ROUND_TRIP_ERR);
    assert!((aces_cc_encode(0.0) - ACESCC_MIN_LOG).abs() < MAX_ROUND_TRIP_ERR);
    assert!((aces_cc_decode(ACESCC_MIN_LOG) - 0.0).abs() < MAX_ROUND_TRIP_ERR);

    // RGB triple round-trip
    let rgb_in = [0.0001, 0.18, 1.0];
    let rgb_cc = aces_cc_encode_rgb(rgb_in);
    let rgb_out = aces_cc_decode_rgb(rgb_cc);
    for ch in 0..3 {
        assert!((rgb_out[ch] - rgb_in[ch]).abs() < MAX_ROUND_TRIP_ERR);
    }
}

#[test]
fn export_aces_cct_look_cube_lut_bakes_color_balance_three_way_and_color_slices() {
    const MIN_LUT_DELTA: f32 = 0.02;
    let base_recipe = FilmRecipe::default();
    let base_cube =
        export_aces_cct_look_cube_lut(&base_recipe, None, "BaseNeutral").expect("base .cube");
    let parsed_base = CubeLut3D::parse(&base_cube).expect("parse base .cube");

    let mut wheels_recipe = base_recipe.clone();
    wheels_recipe.color_balance_three_way = crate::recipe::ColorBalanceThreeWay {
        midtone_hue_deg: 36.0,
        midtone_saturation: 0.45,
        midtone_luma: 0.10,
        shadow_luma: -0.08,
        highlight_luma: 0.06,
    };
    let wheels_cube =
        export_aces_cct_look_cube_lut(&wheels_recipe, None, "WheelsLook").expect("wheels .cube");
    let parsed_wheels = CubeLut3D::parse(&wheels_cube).expect("parse wheels .cube");

    let max_wheels_diff = parsed_base
        .rgba_floats
        .iter()
        .zip(parsed_wheels.rgba_floats.iter())
        .map(|(&a, &b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_wheels_diff > MIN_LUT_DELTA,
        "export_aces_cct_look_cube_lut must bake color_balance_three_way (max_diff={max_wheels_diff:.6})"
    );

    let mut slices_recipe = base_recipe;
    slices_recipe
        .color_slices
        .push(crate::recipe::TargetedColorSlice {
            target_hue_deg: 35.0,
            target_chroma: 0.12,
            target_lightness: 0.55,
            smoothness_deg: 65.0,
            hue_shift_deg: 24.0,
            saturation_delta: 0.35,
            lightness_delta: 0.12,
            uniformity: 0.25,
            isolate_range_preview: false,
        });
    let slices_cube =
        export_aces_cct_look_cube_lut(&slices_recipe, None, "SlicesLook").expect("slices .cube");
    let parsed_slices = CubeLut3D::parse(&slices_cube).expect("parse slices .cube");

    let max_slices_diff = parsed_base
        .rgba_floats
        .iter()
        .zip(parsed_slices.rgba_floats.iter())
        .map(|(&a, &b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_slices_diff > MIN_LUT_DELTA,
        "export_aces_cct_look_cube_lut must bake color_slices (max_diff={max_slices_diff:.6})"
    );
}

#[test]
fn export_aces_cct_uses_true_scene_linear_rec2020_without_pre_reinhard_or_srgb_clip() {
    let recipe = FilmRecipe::default();
    let cube = export_aces_cct_look_cube_lut(&recipe, None, "TrueSceneAcesCct")
        .expect("export ACEScct .cube");
    let parsed = CubeLut3D::parse(&cube).expect("parse ACEScct .cube");

    // 1. Mid-gray (0.18), diffuse white (1.0), super-white (+4.5 stops = 4.0), and wide-gamut AP1
    //    red (whose linear sRGB G and B channels are negative and used to be hard-clipped to 0.0).
    let ap1_probes: [[f32; 3]; 4] = [
        [0.18, 0.18, 0.18],
        [1.0, 1.0, 1.0],
        [4.0, 4.0, 4.0],
        [0.90, 0.02, 0.02],
    ];
    let srgb_wide = ap1_to_srgb_linear(ap1_probes[3]);
    assert!(
        srgb_wide[1] < 0.0 || srgb_wide[2] < 0.0,
        "probe must be genuinely outside sRGB gamut: {srgb_wide:?}"
    );
    let rec2020_probes: Vec<[f32; 3]> = ap1_probes
        .iter()
        .map(|&ap1| CinemaColorGamut::AcesAp1.to_linear_rec2020(ap1))
        .collect();
    let oracle = cpu_grade_scene_rec2020_floats(
        &rec2020_probes,
        &strip_recipe_spatial_effects_for_lut(recipe),
        None,
    );
    for (idx, (&ap1, &expected)) in ap1_probes.iter().zip(oracle.iter()).enumerate() {
        let cct = aces_cct_encode_rgb(ap1);
        let got = parsed.sample_tetrahedral(cct);
        for ch in 0..3 {
            let err = (got[ch] - expected[ch]).abs();
            assert!(
                err < 0.025,
                "probe[{idx}] ap1={ap1:?} ch={ch}: lut={} vs oracle={} (err={err:.5})",
                got[ch],
                expected[ch]
            );
        }
    }
    // Super-white must remain strictly brighter than diffuse white along the scene-linear shoulder.
    let w1 = parsed.sample_tetrahedral(aces_cct_encode_rgb([1.0, 1.0, 1.0]));
    let w4 = parsed.sample_tetrahedral(aces_cct_encode_rgb([4.0, 4.0, 4.0]));
    assert!(
        w4[0] > w1[0] + 0.05,
        "expected super-white highlight headroom above 1.0: w1={w1:?} w4={w4:?}"
    );

    // Structural QA + off-grid CIE dE00 round-trip accuracy check.
    let qa = cube_lut::analyze_cube_lut_qa(&parsed, &cube_lut::CubeLutQaThresholds::default());
    assert_eq!(qa.non_finite_count, 0);
    assert_eq!(qa.out_of_unit_range_count, 0);
    assert_eq!(qa.neutral_diagonal_reversals, 0);
    assert!(
        qa.max_neutral_chroma < 1.0e-4,
        "neutral axis must stay achromatic: max_neutral_chroma={}",
        qa.max_neutral_chroma
    );
    let rt_cfg = LutExportConfig {
        input_space: LutInputSpace::AcesCct,
        ..LutExportConfig::default()
    };
    let rt = cube_lut::evaluate_lut_round_trip_de00(&parsed, 7, |coords| {
        evaluate_recipe_lut_samples(coords, &FilmRecipe::default(), None, &rt_cfg)
    });
    assert!(
        rt.p99_de00 <= 1.0 && rt.max_de00 <= 2.0,
        "ACEScct 33^3 round-trip dE00 exceeded budget: {rt:?}"
    );
    // Non-dyadic off-grid sampling should report non-zero tetrahedral vs trilinear curvature
    // on a curved scene-referred tonemapping LUT.
    assert!(
        qa.tetra_vs_trilinear_max_delta > 0.0,
        "expected non-zero tetra_vs_trilinear_max_delta on curved ACEScct LUT"
    );
}

#[test]
fn export_srgb_cube_lut_is_unquantized_and_strips_all_spatial_fields() {
    let base = preset_for_stock(FilmStockId::Golden200).recipe;
    let mut dirty = base.clone();
    dirty.lens_shading_r = 0.85;
    dirty.lens_shading_g = -0.55;
    dirty.lens_shading_b = 0.70;
    dirty.local_tonemap_strength = 0.90;
    dirty.dir_coupler_strength = 0.80;
    dirty.dehaze_amount = 0.65;
    dirty.diffusion_amount = 0.50;
    dirty.optical_mist_profile = OpticalMistProfile::AtmosphericBloom;
    dirty.optical_mist_strength = 0.75;
    dirty.horizon_roll_deg = 7.5;
    dirty.keystone_pitch = 0.25;
    dirty.capture_sharpening = 1.2;
    dirty.defringe_amount = 0.8;
    dirty.moire_suppression = 0.7;

    let cube_base = crate::native_video_bridge::export_srgb_recipe_cube_lut(
        &base,
        Some(FilmStockId::Golden200),
        17,
    );
    let cube_dirty = crate::native_video_bridge::export_srgb_recipe_cube_lut(
        &dirty,
        Some(FilmStockId::Golden200),
        17,
    );
    assert_eq!(
        cube_base, cube_dirty,
        "spatial fields must be completely stripped from sRGB .cube LUT export"
    );

    let parsed = CubeLut3D::parse(&cube_base).expect("parse sRGB 17^3 .cube");
    let non_u8_count = parsed
        .rgba_floats
        .as_chunks::<LUT_TEXEL_COMPONENTS>()
        .0
        .iter()
        .flat_map(|px| px[..3].iter().copied())
        .filter(|&v| {
            let scaled = v * 255.0;
            (scaled - scaled.round()).abs() > 0.05
        })
        .count();
    assert!(
        non_u8_count > 1_000,
        "expected unquantized float LUT entries (not k/255), found only {non_u8_count}"
    );
    let srgb_qa = cube_lut::analyze_cube_lut_qa(&parsed, &cube_lut::CubeLutQaThresholds::default());
    assert_eq!(srgb_qa.non_finite_count, 0);
    assert_eq!(srgb_qa.out_of_unit_range_count, 0);
    assert_eq!(srgb_qa.neutral_diagonal_reversals, 0);
    assert!(srgb_qa.tetra_vs_trilinear_max_delta > 0.0);

    // A neutral default recipe sRGB LUT must pass strict structural integrity (0 folds).
    let neutral_cube =
        crate::native_video_bridge::export_srgb_recipe_cube_lut(&FilmRecipe::default(), None, 17);
    let parsed_neutral = CubeLut3D::parse(&neutral_cube).expect("parse neutral sRGB 17^3 .cube");
    let neutral_qa =
        cube_lut::analyze_cube_lut_qa(&parsed_neutral, &cube_lut::CubeLutQaThresholds::default());
    assert!(
        neutral_qa.passes_structural_integrity(),
        "neutral sRGB LUT must pass strict structural integrity QA: {neutral_qa:?}"
    );
}

#[test]
fn export_recipe_cube_lut_supports_camera_spaces_lumix_header_headroom_and_intensity() {
    let base = preset_for_stock(FilmStockId::NostalgicSun).recipe;

    // 1. Panasonic V-Log with Lumix Real-Time LUT directive.
    let vlog_cfg = LutExportConfig {
        input_space: LutInputSpace::PanasonicVLog,
        output_space: OutputColorSpace::Srgb,
        dimension: 9,
        title: "Nostalgic VLog".to_string(),
        header_profile: LutHeaderProfile::LumixRealTimeVLog,
        sdr_headroom_stops: None,
    };
    let vlog_cube = export_recipe_cube_lut(&base, Some(FilmStockId::NostalgicSun), &vlog_cfg)
        .expect("export V-Log LUT");
    assert!(
        vlog_cube.starts_with("#LUMIXPHOTOSTYLE VLOG\n"),
        "missing Lumix header directive"
    );
    let parsed_vlog = CubeLut3D::parse(&vlog_cube).expect("parse V-Log LUT");
    assert_eq!(parsed_vlog.dimension, 9);

    // 2. Display P3 output gamut produces distinct output from sRGB on saturated tones.
    let p3_cfg = LutExportConfig {
        output_space: OutputColorSpace::DisplayP3,
        header_profile: LutHeaderProfile::Standard,
        ..vlog_cfg
    };
    let p3_cube = export_recipe_cube_lut(&base, Some(FilmStockId::NostalgicSun), &p3_cfg)
        .expect("export P3 LUT");
    assert_ne!(vlog_cube, p3_cube);

    // 3. SDR highlight headroom expansion shifts white into scene-linear shoulder.
    let sdr_plain = export_recipe_cube_lut(
        &base,
        Some(FilmStockId::NostalgicSun),
        &LutExportConfig {
            input_space: LutInputSpace::Srgb,
            dimension: 9,
            title: "SDR Plain".to_string(),
            sdr_headroom_stops: None,
            ..LutExportConfig::default()
        },
    )
    .expect("export plain sRGB");
    let sdr_headroom = export_recipe_cube_lut(
        &base,
        Some(FilmStockId::NostalgicSun),
        &LutExportConfig {
            input_space: LutInputSpace::Srgb,
            dimension: 9,
            title: "SDR +4 Stops".to_string(),
            sdr_headroom_stops: Some(4.0),
            ..LutExportConfig::default()
        },
    )
    .expect("export headroom sRGB");
    assert_ne!(sdr_plain, sdr_headroom);

    // 4. stock_intensity < 1.0 actually blends the exported LUT output.
    let mut half_stock = base.clone();
    half_stock.stock_intensity = 0.5;
    let half_cube = export_recipe_cube_lut(
        &half_stock,
        Some(FilmStockId::NostalgicSun),
        &LutExportConfig {
            input_space: LutInputSpace::Srgb,
            dimension: 9,
            title: "Half".to_string(),
            ..LutExportConfig::default()
        },
    )
    .expect("export half-intensity LUT");
    assert_ne!(sdr_plain, half_cube);
}

#[cfg(feature = "cli")]
#[test]
fn export_lut_configured_rejects_conflicting_space_and_header_flags() {
    let err = crate::cli::export_lut_configured(&crate::cli::LutExportCliRequest {
        output_path: None,
        preset: None,
        recipe_path: None,
        title: None,
        emulsion_args: None,
        aces_cct_flag: true,
        input_space: Some(LutInputSpace::Srgb),
        output_space: OutputColorSpace::Srgb,
        format: crate::cli::args::LutFormatArg::Cube,
        topology: crate::cli::args::LutTopologyArg::Single,
        hald_level: 8,
        dimension: 9,
        header_profile: LutHeaderProfile::Standard,
        sdr_headroom_stops: None,
        run_qa: false,
    })
    .expect_err("conflicting --aces-cct and --input-space srgb must fail");
    assert!(err.contains("Conflicting flags"), "unexpected error: {err}");

    let err_lumix = crate::cli::export_lut_configured(&crate::cli::LutExportCliRequest {
        output_path: None,
        preset: None,
        recipe_path: None,
        title: None,
        emulsion_args: None,
        aces_cct_flag: false,
        input_space: Some(LutInputSpace::SonySLog3),
        output_space: OutputColorSpace::Srgb,
        format: crate::cli::args::LutFormatArg::Cube,
        topology: crate::cli::args::LutTopologyArg::Single,
        hald_level: 8,
        dimension: 9,
        header_profile: LutHeaderProfile::LumixRealTimeVLog,
        sdr_headroom_stops: None,
        run_qa: false,
    })
    .expect_err("lumix-vlog header with non-v-log space must fail");
    assert!(err_lumix.contains("v-log"), "unexpected error: {err_lumix}");
}
