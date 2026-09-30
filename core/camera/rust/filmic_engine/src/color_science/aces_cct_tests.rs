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
