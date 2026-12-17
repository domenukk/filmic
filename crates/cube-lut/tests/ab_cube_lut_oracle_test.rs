//! Differential A/B test suite for `cube-lut` cross-checking `wide::f32x8` SIMD monotone PCHIP,
//! simplex tetrahedral interpolation, Academy S-2016-001 `ACEScct` / S-2014-003 `ACEScc`, and
//! `Apple Log` transforms against exact `f64` analytical equations and boundary conditions.

use cube_lut::{
    CubeLut3D, LutColorSpace, LutInterpolationMode, aces_cc_decode, aces_cc_encode,
    aces_cct_decode, aces_cct_encode, ap1_to_srgb_linear, apple_log_decode, apple_log_encode,
    apply_lut_pchip_plane_in_place_simd, apply_lut_tetrahedral_plane_in_place_simd,
    format_cube_lut, infer_lut_dim_from_rgba_floats, sample_packed_lut_pchip, srgb_linear_to_ap1,
};

fn ref_acescct_encode_f64(x: f64) -> f64 {
    let cut = 2.0_f64.powi(-7);
    if x <= cut {
        10.540_237_741_654_5 * x + 0.072_905_534_195_835_5
    } else {
        (x.min(65_504.0).log2() + 9.72) / 17.52
    }
}

#[test]
fn ab_pchip_simd_vs_scalar_and_analytical_f64_curve_accuracy_plus_zero_overshoot() {
    // 1. Sample an exact smooth non-linear power law (r^2.2, g^0.45, b^1.6) into a 17^3 .cube LUT.
    let dim = 17_usize;
    let mut nodes = Vec::with_capacity(dim * dim * dim);
    for b in 0..dim {
        for g in 0..dim {
            for r in 0..dim {
                let rf = f64::from(u8::try_from(r).unwrap()) / 16.0;
                let gf = f64::from(u8::try_from(g).unwrap()) / 16.0;
                let bf = f64::from(u8::try_from(b).unwrap()) / 16.0;
                #[expect(clippy::cast_possible_truncation, reason = "[0, 1] f64 fits f32")]
                nodes.push([
                    rf.powf(2.2) as f32,
                    gf.powf(0.45) as f32,
                    bf.powf(1.6) as f32,
                ]);
            }
        }
    }
    let text = format_cube_lut(
        &nodes,
        dim,
        "Analytical Power",
        LutColorSpace::PostDisplay,
        7,
    )
    .unwrap();
    let lut = CubeLut3D::parse(&text).unwrap();
    assert_eq!(infer_lut_dim_from_rgba_floats(&lut.rgba_floats), Some(17));
    assert!(!lut.is_identity());

    // Verify PCHIP beats piecewise-linear tetrahedral on interior points against f64 truth,
    // and verify f32x8 SIMD matches scalar PCHIP across non-multiple-of-8 tails.
    for len in [1_usize, 7, 8, 19, 43] {
        let queries: Vec<[f32; 3]> = (0..len)
            .map(|i| {
                let t = 0.08 + 0.84 * (f32::from(u8::try_from(i).unwrap()) / 43.0);
                [t, 1.0 - 0.8 * t, 0.15 + 0.7 * t]
            })
            .collect();
        let mut simd_plane = queries.clone();
        apply_lut_pchip_plane_in_place_simd(&mut simd_plane, &lut.rgba_floats, lut.dimension);
        let mut tet_plane = queries.clone();
        apply_lut_tetrahedral_plane_in_place_simd(&mut tet_plane, &lut.rgba_floats, lut.dimension);

        let (mut pchip_err_sum, mut tet_err_sum) = (0.0_f64, 0.0_f64);
        for (i, q) in queries.iter().enumerate() {
            let scalar = sample_packed_lut_pchip(&lut.rgba_floats, lut.dimension, *q);
            for c in 0..3 {
                assert!(
                    (simd_plane[i][c] - scalar[c]).abs() < 1.0e-6,
                    "SIMD vs scalar PCHIP drift at len={len} i={i} ch={c}"
                );
            }
            let exact_r = f64::from(q[0]).powf(2.2);
            pchip_err_sum += (f64::from(simd_plane[i][0]) - exact_r).abs();
            tet_err_sum += (f64::from(tet_plane[i][0]) - exact_r).abs();
        }
        assert!(
            pchip_err_sum < tet_err_sum,
            "Monotone PCHIP ({pchip_err_sum}) should beat linear tetrahedral ({tet_err_sum})"
        );
    }

    // 2. Step-function monotonicity oracle: PCHIP must never ring outside [0.2, 0.8].
    let mut step_nodes = Vec::with_capacity(9 * 9 * 9);
    for _ in 0..9 {
        for _ in 0..9 {
            for r in 0..9 {
                let v = if r >= 4 { 0.8_f32 } else { 0.2_f32 };
                step_nodes.push([v, v, v]);
            }
        }
    }
    let step_lut = CubeLut3D::parse(
        &format_cube_lut(&step_nodes, 9, "Step", LutColorSpace::PostDisplay, 6).unwrap(),
    )
    .unwrap();
    let mut prev = 0.2_f32;
    for s in 0..=200 {
        let u = f32::from(u8::try_from(s).unwrap()) / 200.0;
        let y = step_lut.sample_pchip([u, 0.5, 0.5])[0];
        assert!(
            (0.2 - 1.0e-6..=0.8 + 1.0e-6).contains(&y) && y + 1.0e-6 >= prev,
            "Non-monotone overshoot at u={u}: prev={prev} y={y}"
        );
        prev = y;
    }
}

#[test]
fn ab_acescct_acescc_apple_log_and_all_four_lut_color_spaces_roundtrip() {
    for &lin in &[0.0_f32, 0.001, 0.007_812_5, 0.05, 0.18, 1.0, 4.0, 16.0] {
        let cct = aces_cct_encode(lin);
        let ref_cct = ref_acescct_encode_f64(f64::from(lin));
        assert!((f64::from(cct) - ref_cct).abs() < 2.0e-6, "lin={lin}");
        let back = aces_cct_decode(cct);
        assert!((back - lin).abs() <= lin.max(1.0) * 1.0e-5, "lin={lin}");

        if lin > 0.0 {
            let cc_back = aces_cc_decode(aces_cc_encode(lin));
            assert!((cc_back - lin).abs() <= lin.max(1.0) * 2.0e-5);
        }
        if lin <= 4.0 {
            let alog_back = apple_log_decode(apple_log_encode(lin));
            assert!(
                (alog_back - lin).abs() <= lin.max(1.0) * 2.0e-4,
                "lin={lin}"
            );
        }
    }

    // sRGB <-> AP1 3x3 inverse identity.
    let srgb = [0.42_f32, 0.18, 0.71];
    let rt = ap1_to_srgb_linear(srgb_linear_to_ap1(srgb));
    for c in 0..3 {
        assert!((rt[c] - srgb[c]).abs() < 1.0e-5);
    }

    // Identity 9^3 LUT round-trips cleanly across all 4 LUT color spaces and serialization.
    let mut id_nodes = Vec::with_capacity(9 * 9 * 9);
    for b in 0..9 {
        for g in 0..9 {
            for r in 0..9 {
                id_nodes.push([
                    f32::from(u8::try_from(r).unwrap()) / 8.0,
                    f32::from(u8::try_from(g).unwrap()) / 8.0,
                    f32::from(u8::try_from(b).unwrap()) / 8.0,
                ]);
            }
        }
    }
    for space in [
        LutColorSpace::PostDisplay,
        LutColorSpace::SceneLinearRec2020,
        LutColorSpace::AcesCctAp1,
        LutColorSpace::AppleLogBt2020,
    ] {
        let txt = format_cube_lut(&id_nodes, 9, "SpaceTest", space, 6).unwrap();
        let parsed = CubeLut3D::parse(&txt).unwrap();
        assert_eq!(parsed.color_space, space);
        let reserialized = CubeLut3D::parse(&parsed.to_cube_string(6).unwrap()).unwrap();
        assert_eq!(reserialized.color_space, space);
        assert!(reserialized.is_identity());
        for is_2020 in [false, true] {
            let out = parsed.evaluate_in_space(
                [0.45, 0.35, 0.25],
                is_2020,
                LutInterpolationMode::MonotonePchip,
            );
            assert!(
                (out[0] - 0.45).abs() < 2.0e-4,
                "{space:?} rec2020={is_2020}"
            );
            assert!(
                (out[1] - 0.35).abs() < 2.0e-4,
                "{space:?} rec2020={is_2020}"
            );
            assert!(
                (out[2] - 0.25).abs() < 2.0e-4,
                "{space:?} rec2020={is_2020}"
            );
        }
    }

    // Custom DOMAIN_MIN/DOMAIN_MAX & typed error variants on invalid inputs.
    assert!(matches!(
        CubeLut3D::parse("TITLE \"MissingSize\"\n0 0 0\n"),
        Err(cube_lut::CubeLutError::InvalidSyntax(_))
    ));
    assert!(matches!(
        CubeLut3D::parse("LUT_3D_SIZE 1\n0 0 0\n"),
        Err(cube_lut::CubeLutError::InvalidDimension(_))
    ));
    assert!(matches!(
        CubeLut3D::parse("LUT_3D_SIZE 2\nDOMAIN_MIN 1 0 0\nDOMAIN_MAX 0 1 1\n"),
        Err(cube_lut::CubeLutError::InvalidDomain(_))
    ));
}

#[test]
fn ab_combined_1d_shaper_plus_3d_lattice_and_extended_hdr_domain_roundtrip() {
    use std::fmt::Write as _;
    // Build a Resolve-style combined 1D log shaper (257 rows over [-0.1, 8.0]) + 9^3 3D lattice
    // storing unbounded HDR outputs up to 4.0: shaper maps [-0.1, 8.0] via sqrt(u), 3D applies
    // [s^2 * 0.5, s^2 * 0.4, s^2 * 0.25] * 8.1 so total transform is linear scaling on [0, 8.0].
    let n1 = 257_usize;
    let n3 = 9_usize;
    let (in_lo, in_hi) = (-0.1_f64, 8.0_f64);
    let mut doc = String::new();
    writeln!(doc, "# LUT_SPACE: SceneLinearRec2020").unwrap();
    writeln!(doc, "TITLE \"Combined Shaper and HDR Lattice\"").unwrap();
    writeln!(doc, "LUT_1D_SIZE {n1}").unwrap();
    writeln!(doc, "LUT_1D_INPUT_RANGE {in_lo} {in_hi}").unwrap();
    writeln!(doc, "LUT_3D_SIZE {n3}").unwrap();
    writeln!(doc, "DOMAIN_MIN 0.0 0.0 0.0").unwrap();
    writeln!(doc, "DOMAIN_MAX 1.0 1.0 1.0").unwrap();
    for i in 0..n1 {
        let u = f64::from(u16::try_from(i).unwrap()) / 256.0;
        let s = u.sqrt();
        writeln!(doc, "{s:.7} {s:.7} {s:.7}").unwrap();
    }
    for bi in 0..n3 {
        let b = f64::from(u8::try_from(bi).unwrap()) / 8.0;
        for gi in 0..n3 {
            let g = f64::from(u8::try_from(gi).unwrap()) / 8.0;
            for ri in 0..n3 {
                let r = f64::from(u8::try_from(ri).unwrap()) / 8.0;
                writeln!(
                    doc,
                    "{:.7} {:.7} {:.7}",
                    r * r * 4.0,
                    g * g * 3.0,
                    b * b * 2.0
                )
                .unwrap();
            }
        }
    }

    let full = cube_lut::CubeLut::parse(&doc).expect("parse 1D+3D cube");
    assert_eq!(full.shaper_1d.as_ref().map(|s| s.size), Some(n1));
    assert_eq!(full.lut_3d.as_ref().map(|l| l.dimension), Some(n3));
    assert_eq!(full.color_space, LutColorSpace::SceneLinearRec2020);
    assert!((full.input_min[0] - (-0.1)).abs() < 1.0e-6);
    assert!((full.input_max[0] - 8.0).abs() < 1.0e-6);

    // Evaluate at super-white HDR input [6.0, 3.95, 1.925] -> u = [0.753086, 0.5, 0.25]:
    // expected unbounded output = [3.0123, 1.5, 0.5] (well above 1.0 — never clamped!).
    let hdr_out = full.sample_pchip([6.0, 3.95, 1.925]);
    assert!(
        (hdr_out[0] - 4.0 * (6.1 / 8.1)).abs() < 5.0e-3,
        "got {hdr_out:?}"
    );
    assert!((hdr_out[1] - 1.5).abs() < 5.0e-3, "got {hdr_out:?}");
    assert!((hdr_out[2] - 0.5).abs() < 5.0e-3, "got {hdr_out:?}");

    // Round-trip serialization preserves both LUT_1D_SIZE and LUT_3D_SIZE and HDR outputs.
    let reencoded = full.to_cube_string(6).unwrap();
    let reparsed = cube_lut::CubeLut::parse(&reencoded).unwrap();
    assert_eq!(reparsed.shaper_1d.as_ref().map(|s| s.size), Some(n1));
    assert_eq!(reparsed.lut_3d.as_ref().map(|l| l.dimension), Some(n3));
    let rt_out = reparsed.sample_pchip([6.0, 3.95, 1.925]);
    for c in 0..3 {
        assert!((rt_out[c] - hdr_out[c]).abs() < 1.0e-4);
    }

    // CubeLut3D::parse also loads combined 1D+3D and 1D-only .cube files cleanly.
    let baked = CubeLut3D::parse(&doc).expect("CubeLut3D::parse 1D+3D");
    assert_eq!(baked.dimension, n3);
    let baked_out = baked.sample_tetrahedral([6.0, 3.95, 1.925]);
    assert!(baked_out[0] > 2.9 && (baked_out[1] - 1.5).abs() < 0.02);

    let only_1d = "TITLE \"ShaperOnly\"\nLUT_1D_SIZE 3\nDOMAIN_MIN -1.0 0.0 0.0\nDOMAIN_MAX 3.0 2.0 1.0\n0.0 0.0 0.0\n0.5 1.0 0.25\n2.0 2.0 1.0\n";
    let parsed_1d = CubeLut3D::parse(only_1d).expect("1D-only .cube");
    let mid_1d = parsed_1d.sample_tetrahedral([1.0, 1.0, 0.5]);
    assert!((mid_1d[0] - 0.5).abs() < 0.02 && (mid_1d[1] - 1.0).abs() < 0.02);

    // Reject malformed headers, duplicate sizes, wrong row counts, and trailing numbers.
    assert!(CubeLut3D::parse("LUT_1D_SIZE 2\nLUT_1D_SIZE 2\n0 0 0\n1 1 1\n").is_err());
    assert!(CubeLut3D::parse("LUT_1D_SIZE 3\nLUT_3D_SIZE 2\n0 0 0\n1 1 1\n").is_err());
    assert!(CubeLut3D::parse("LUT_1D_SIZE 2\n0 0 0 0\n1 1 1\n").is_err());
    assert!(CubeLut3D::parse("LUT_1D_SIZE 2\nLUT_1D_INPUT_RANGE 2.0 1.0\n0 0 0\n1 1 1\n").is_err());
}

#[test]
fn ab_branchless_simd_tetrahedral_matches_scalar_across_all_six_simplices_and_ties() {
    let mut lut = Vec::with_capacity(9 * 9 * 9 * 4);
    for bi in 0..9_u8 {
        let b = f32::from(bi) / 8.0;
        for gi in 0..9_u8 {
            let g = f32::from(gi) / 8.0;
            for ri in 0..9_u8 {
                let r = f32::from(ri) / 8.0;
                lut.extend_from_slice(&[
                    (r.powf(1.3) * 0.9 + g * 0.1).min(1.0),
                    (g.powf(0.85) * 0.85 + b * 0.15).min(1.0),
                    (b.powf(1.15) * 0.92 + r * 0.08).min(1.0),
                    1.0,
                ]);
            }
        }
    }
    // Include all 6 strict simplex orderings, equalities/ties, corners, and an odd tail (29 pixels).
    let mut simd_plane = vec![
        [0.12_f32, 0.34, 0.78],
        [0.78, 0.34, 0.12],
        [0.78, 0.12, 0.34],
        [0.34, 0.78, 0.12],
        [0.12, 0.78, 0.34],
        [0.34, 0.12, 0.78],
        [0.50, 0.50, 0.50],
        [0.50, 0.50, 0.25],
        [0.50, 0.25, 0.50],
        [0.25, 0.50, 0.50],
        [0.00, 0.00, 0.00],
        [1.00, 1.00, 1.00],
        [0.99, 0.01, 0.50],
    ];
    for i in 0..16_u8 {
        let f = f32::from(i) / 15.0;
        simd_plane.push([f, (f * 1.7) % 1.0, (1.0 - f * 0.83).clamp(0.0, 1.0)]);
    }
    let scalar_ref: Vec<[f32; 3]> = simd_plane
        .iter()
        .map(|&px| cube_lut::sample_packed_lut_tetrahedral(&lut, 9, px))
        .collect();
    apply_lut_tetrahedral_plane_in_place_simd(&mut simd_plane, &lut, 9);
    for (idx, (got, exp)) in simd_plane.iter().zip(&scalar_ref).enumerate() {
        for ch in 0..3 {
            assert!(
                (got[ch] - exp[ch]).abs() <= 1.0e-5,
                "px {idx} ch {ch}: simd={} scalar={}",
                got[ch],
                exp[ch]
            );
        }
    }
}
