//! Behavioral verification for `cube_lut::qa` structural metrics and CIE ΔE₀₀ round-trip QA.

use cube_lut::{
    CubeLut3D, CubeLutQaIssue, CubeLutQaThresholds, LUT_TEXEL_COMPONENTS, LutColorSpace,
    analyze_cube_lut_qa, ciede2000_srgb, evaluate_lut_round_trip_de00, format_cube_lut,
};

fn build_identity_nodes(dim: u16) -> Vec<[f32; 3]> {
    let denom = f32::from(dim - 1);
    let dim_usize = usize::from(dim);
    let mut nodes = Vec::with_capacity(dim_usize * dim_usize * dim_usize);
    for b in 0..dim {
        for g in 0..dim {
            for r in 0..dim {
                nodes.push([
                    f32::from(r) / denom,
                    f32::from(g) / denom,
                    f32::from(b) / denom,
                ]);
            }
        }
    }
    nodes
}

fn lut_from_nodes(nodes: &[[f32; 3]], dim: u16, title: &str) -> CubeLut3D {
    let text = format_cube_lut(
        nodes,
        usize::from(dim),
        title,
        LutColorSpace::PostDisplay,
        6,
    )
    .expect("format .cube");
    CubeLut3D::parse(&text).expect("parse .cube")
}

#[test]
fn identity_lut_passes_all_qa_checks_with_exact_zero_error() {
    let dim = 9_u16;
    let lut = lut_from_nodes(&build_identity_nodes(dim), dim, "Identity");
    let thresholds = CubeLutQaThresholds::default();
    let report = analyze_cube_lut_qa(&lut, &thresholds);

    assert!(report.passes_structural_integrity());
    assert_eq!(report.issues(&thresholds), Vec::<CubeLutQaIssue>::new());
    assert_eq!(report.non_finite_count, 0);
    assert_eq!(report.out_of_unit_range_count, 0);
    assert_eq!(report.neutral_diagonal_reversals, 0);
    assert_eq!(report.negative_jacobian_cells, 0);
    assert!((report.min_jacobian_det - 1.0).abs() < 1.0e-4);
    assert!((report.max_jacobian_cond - 1.0).abs() < 1.0e-4);
    assert!(report.max_second_diff < 1.0e-5);
    assert!(report.tetra_vs_trilinear_max_delta < 1.0e-5);

    let rt = evaluate_lut_round_trip_de00(&lut, 5, <[[f32; 3]]>::to_vec);
    assert_eq!(rt.sample_count, 125);
    assert!(rt.max_de00 < 1.0e-3, "identity max dE00={}", rt.max_de00);
}

#[test]
fn monochrome_rank1_lut_does_not_false_positive_jacobian_fold() {
    let dim = 7;
    let nodes: Vec<[f32; 3]> = build_identity_nodes(dim)
        .into_iter()
        .map(|[r, g, b]| {
            let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            [y, y, y]
        })
        .collect();
    let lut = lut_from_nodes(&nodes, dim, "Monochrome");
    let thresholds = CubeLutQaThresholds::default();
    let report = analyze_cube_lut_qa(&lut, &thresholds);

    assert_eq!(report.negative_jacobian_cells, 0);
    assert_eq!(report.neutral_diagonal_reversals, 0);
    assert!(report.max_neutral_chroma < 1.0e-5);
    assert!(report.passes_structural_integrity());
}

#[test]
fn synthetic_reversal_fold_and_ripple_are_detected() {
    let dim = 5_u16;
    let dim_usize = usize::from(dim);
    // 1. Neutral diagonal reversal + ripple spike.
    let mut rev_nodes = build_identity_nodes(dim);
    let mid_idx = (2 * dim_usize + 2) * dim_usize + 2;
    rev_nodes[mid_idx] = [0.05, 0.05, 0.05];
    let rev_lut = lut_from_nodes(&rev_nodes, dim, "Reversed");
    let thresholds = CubeLutQaThresholds::default();
    let rev_report = analyze_cube_lut_qa(&rev_lut, &thresholds);
    assert!(!rev_report.passes_structural_integrity());
    assert!(rev_report.neutral_diagonal_reversals >= 1);
    let rev_issues = rev_report.issues(&thresholds);
    assert!(
        rev_issues
            .iter()
            .any(|i| matches!(i, CubeLutQaIssue::NeutralDiagonalReversal { .. }))
    );
    assert!(
        rev_issues
            .iter()
            .any(|i| matches!(i, CubeLutQaIssue::ExcessiveRipple { .. }))
    );

    // 2. Orientation inversion (swap R and G -> det(J) = -1 everywhere).
    let fold_nodes: Vec<[f32; 3]> = build_identity_nodes(dim)
        .into_iter()
        .map(|[r, g, b]| [g, r, b])
        .collect();
    let fold_lut = lut_from_nodes(&fold_nodes, dim, "SwappedRG");
    let fold_report = analyze_cube_lut_qa(&fold_lut, &thresholds);
    assert_eq!(fold_report.negative_jacobian_cells, (dim_usize - 1).pow(3));
    assert!((fold_report.min_jacobian_det + 1.0).abs() < 1.0e-4);
    assert!(!fold_report.passes_structural_integrity());
    assert!(
        fold_report
            .issues(&thresholds)
            .iter()
            .any(|i| matches!(i, CubeLutQaIssue::NegativeJacobianFold { .. }))
    );

    // 3. Non-finite injection directly in parsed LUT buffer.
    let mut nan_lut = lut_from_nodes(&build_identity_nodes(3), 3, "NaN");
    nan_lut.rgba_floats[LUT_TEXEL_COMPONENTS] = f32::NAN;
    let nan_report = analyze_cube_lut_qa(&nan_lut, &thresholds);
    assert_eq!(nan_report.non_finite_count, 1);
    assert!(!nan_report.passes_structural_integrity());
}

#[test]
fn ciede2000_srgb_satisfies_identity_symmetry_and_endpoints() {
    let a = [0.72, 0.34, 0.18];
    let b = [0.68, 0.38, 0.22];
    let c = [0.15, 0.78, 0.64];
    assert!(ciede2000_srgb(a, a) < 1.0e-6);
    assert!((ciede2000_srgb(a, b) - ciede2000_srgb(b, a)).abs() < 1.0e-5);
    assert!(ciede2000_srgb(a, c) > ciede2000_srgb(a, b));
    let bw = ciede2000_srgb([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]);
    assert!((bw - 100.0).abs() < 0.05, "black-white dE00={bw}");
}

#[test]
fn autodesk_3dl_hald_clut_and_ocio_v2_round_trip_accurately() {
    use cube_lut::{
        HaldClutGeometry, OcioLutTopology, OcioV2ConfigSpec, decode_hald_clut_rgb16,
        format_3dl_lut, format_ocio_v2_config, pack_hald_clut_rgb8, pack_hald_clut_rgb16,
        parse_3dl_lut,
    };

    // 1. Asymmetric non-identity LUT catches R-slowest / B-fastest axis transpose bugs in .3dl.
    let dim = 9_u16;
    let asym_nodes: Vec<[f32; 3]> = build_identity_nodes(dim)
        .into_iter()
        .map(|[r, g, b]| [0.85 * r + 0.10 * g, 0.90 * g + 0.05 * b, (b * b).min(1.0)])
        .collect();
    let text_3dl = format_3dl_lut(&asym_nodes, usize::from(dim), "Asym3dl", Some("Clean-room"))
        .expect("format 3dl");
    let parsed_3dl = parse_3dl_lut(&text_3dl).expect("parse 3dl");
    assert_eq!(parsed_3dl.dimension, usize::from(dim));
    assert_eq!(parsed_3dl.title.as_deref(), Some("Asym3dl"));
    for probe in [[0.8, 0.2, 0.1], [0.1, 0.7, 0.9], [0.4, 0.5, 0.6]] {
        let got = parsed_3dl.sample_tetrahedral(probe);
        let exp = [
            0.85 * probe[0] + 0.10 * probe[1],
            0.90 * probe[1] + 0.05 * probe[2],
            probe[2] * probe[2],
        ];
        assert!(
            (got[0] - exp[0]).abs() < 0.002 && (got[1] - exp[1]).abs() < 0.002,
            "3dl axis transpose or precision drift at {probe:?}: got={got:?} exp={exp:?}"
        );
    }

    // 2. Hald-CLUT 16-bit and 8-bit geometry and round-trip.
    let geom = HaldClutGeometry::from_level(4).expect("level 4 -> 16^3 in 64x64");
    assert_eq!(geom.lut_dimension, 16);
    assert_eq!(geom.image_side, 64);
    assert_eq!(geom.pixel_count(), 4_096);
    let coords = geom.build_identity_coords();
    let graded: Vec<[f32; 3]> = coords
        .iter()
        .map(|&[r, g, b]| [r.sqrt(), g * 0.9, b * b])
        .collect();
    let rgb16 = pack_hald_clut_rgb16(geom, &graded).expect("pack hald16");
    let rgb8 = pack_hald_clut_rgb8(geom, &graded).expect("pack hald8");
    assert_eq!(rgb16.len(), 64 * 64 * 3);
    assert_eq!(rgb8.len(), 64 * 64 * 3);
    let decoded =
        decode_hald_clut_rgb16(&rgb16, 64, 64, LutColorSpace::AcesCctAp1).expect("decode hald16");
    assert_eq!(decoded.dimension, 16);
    assert_eq!(decoded.color_space, LutColorSpace::AcesCctAp1);
    let probe = [0.25_f32, 0.60, 0.80];
    let sampled = decoded.sample_tetrahedral(probe);
    assert!((sampled[0] - probe[0].sqrt()).abs() < 0.01);
    assert!((sampled[1] - probe[1] * 0.9).abs() < 1.0e-3);
    assert!((sampled[2] - probe[2] * probe[2]).abs() < 0.01);

    // 3. OpenColorIO v2 config covers both single and split Negative+Print topologies.
    let ocio_split = format_ocio_v2_config(&OcioV2ConfigSpec {
        look_name: "Nostalgic Sun".to_string(),
        input_space_name: "ACEScct AP1".to_string(),
        display_name: "Display P3".to_string(),
        topology: OcioLutTopology::SplitNegativePrint {
            negative_lut_filename: "neg.cube".to_string(),
            print_lut_filename: "prt.cube".to_string(),
            fog_headroom_d: -0.20,
            max_density_d: 2.40,
        },
    });
    assert!(ocio_split.starts_with("ocio_profile_version: 2\n"));
    assert!(ocio_split.contains("Negative Density (Grain Insert)"));
    assert!(ocio_split.contains("!<GroupTransform>"));
    assert!(ocio_split.contains("src: \"neg.cube\""));
    assert!(ocio_split.contains("src: \"prt.cube\""));
}
