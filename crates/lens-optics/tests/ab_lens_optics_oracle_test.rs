//! Differential A/B oracle tests for `lens-optics` cross-checking `wide::f32x8` + `wide::f32x4`
//! SIMD optical kernels against scalar references and closed-form boundary invariants.

use lens_optics::{
    LensOpticsError, apply_axial_defringe_12tap_simd, apply_brown_conrady_uv_inscribed,
    apply_diffusion_and_dehaze_row_simd, apply_moire_suppression_3x3_simd,
    apply_optical_dehaze_pixel, apply_optical_diffusion_pixel,
    apply_physical_diffusion_and_dehaze_pixel, apply_physical_diffusion_and_dehaze_row_simd,
    compute_brown_conrady_inscribed_scale, pack_low16_with_unit_hi, pack_seed_flags_and_dehaze,
    try_apply_brown_conrady_uv_inscribed, try_apply_diffusion_and_dehaze_row_simd,
    try_apply_physical_diffusion_and_dehaze_row_simd, try_compute_brown_conrady_inscribed_scale,
    unpack_dehaze_hi, unpack_unit_hi,
};

const PARITY_TOL: f32 = 1.0e-5;
const PACK_TOL: f32 = 1.0e-4;
const ROW_RAMP_DENOM: f32 = 24.0;
const TEST_DIFFUSION_AMOUNT: f32 = 0.45;
const ASPECT_3_2: f32 = 1.5;

#[test]
fn ab_diffusion_and_dehaze_simd_row_matches_pixel_reference_across_odd_tails() {
    for len in [1_usize, 7, 8, 9, 15, 16, 23] {
        let base_row: Vec<[f32; 3]> = (0..len)
            .map(|i| {
                let t = f32::from(u8::try_from(i).unwrap()) / ROW_RAMP_DENOM;
                [0.12 + 0.68 * t, 0.20 + 0.55 * t, 0.30 + 0.45 * t]
            })
            .collect();
        let core_row: Vec<[f32; 3]> = base_row
            .iter()
            .map(|c| [c[0] * 0.96 + 0.02, c[1] * 0.96 + 0.02, c[2] * 0.96 + 0.02])
            .collect();
        let wide_row: Vec<[f32; 3]> = base_row
            .iter()
            .map(|c| [c[0] * 0.92 + 0.04, c[1] * 0.92 + 0.04, c[2] * 0.92 + 0.04])
            .collect();
        for is_raw_linear in [false, true] {
            for dehaze in [-0.35_f32, 0.0, 0.65] {
                let mut simd_2scale = base_row.clone();
                apply_physical_diffusion_and_dehaze_row_simd(
                    &mut simd_2scale,
                    &core_row,
                    &wide_row,
                    TEST_DIFFUSION_AMOUNT,
                    dehaze,
                    is_raw_linear,
                );
                let mut simd_single = base_row.clone();
                apply_diffusion_and_dehaze_row_simd(
                    &mut simd_single,
                    &wide_row,
                    TEST_DIFFUSION_AMOUNT,
                    dehaze,
                    is_raw_linear,
                );
                for i in 0..len {
                    let exp_2scale = apply_physical_diffusion_and_dehaze_pixel(
                        base_row[i],
                        core_row[i],
                        wide_row[i],
                        TEST_DIFFUSION_AMOUNT,
                        dehaze,
                        is_raw_linear,
                    );
                    let after_dehaze =
                        apply_optical_dehaze_pixel(base_row[i], wide_row[i], dehaze, is_raw_linear);
                    let exp_single = apply_optical_diffusion_pixel(
                        after_dehaze,
                        wide_row[i],
                        TEST_DIFFUSION_AMOUNT,
                        is_raw_linear,
                    );
                    for c in 0..3 {
                        assert!(
                            (simd_2scale[i][c] - exp_2scale[c]).abs() < PARITY_TOL,
                            "2-scale mismatch len={len} i={i} c={c} lin={is_raw_linear} dehaze={dehaze}: got={} exp={}",
                            simd_2scale[i][c],
                            exp_2scale[c]
                        );
                        assert!(
                            (simd_single[i][c] - exp_single[c]).abs() < PARITY_TOL,
                            "single-tap mismatch len={len} i={i} c={c} lin={is_raw_linear} dehaze={dehaze}: got={} exp={}",
                            simd_single[i][c],
                            exp_single[c]
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn ab_moire_defringe_ubo_packing_and_inscribed_brown_conrady_warp() {
    const LOW16_MASK: u32 = 0xFFFF;
    const PACKED_UNIT: f32 = 0.73;
    const PACKED_DEHAZE: f32 = -0.35;
    const MOIRE_MAX_DIFF: f32 = 0.02;
    const DEFRINGE_MAX_RESIDUAL: f32 = 0.15;
    const UV_MIN_BOUND: f32 = -1.0e-3;
    const UV_MAX_BOUND: f32 = 1.001;

    let w1 = pack_low16_with_unit_hi(3, PACKED_UNIT);
    assert_eq!(w1 & LOW16_MASK, 3);
    assert!((unpack_unit_hi(w1) - PACKED_UNIT).abs() < PACK_TOL);
    let w2 = pack_seed_flags_and_dehaze(true, true, PACKED_DEHAZE);
    assert_eq!(w2 & 0b11, 0b11);
    assert!((unpack_dehaze_hi(w2) - PACKED_DEHAZE).abs() < PACK_TOL);

    let damped =
        apply_moire_suppression_3x3_simd([0.65, 0.45, 0.25], &[[0.25, 0.45, 0.65]; 8], 1.0);
    assert!((damped[0] - damped[2]).abs() < MOIRE_MAX_DIFF);

    let mut ring = [[0.15_f32, 0.15, 0.15]; 12];
    ring[0] = [0.97, 0.97, 0.97];
    let clean = apply_axial_defringe_12tap_simd([0.55, 0.15, 0.56], &ring, 1.0);
    assert!(clean[0].min(clean[2]) - clean[1] < DEFRINGE_MAX_RESIDUAL);

    for (k1, k2) in [(0.32_f32, 0.08_f32), (-0.32, -0.08)] {
        for uv in [[0.0_f32, 0.0], [1.0, 0.0], [0.0, 1.0], [1.0, 1.0]] {
            let [u, v] = apply_brown_conrady_uv_inscribed(uv, ASPECT_3_2, k1, k2, true);
            assert!(
                (UV_MIN_BOUND..=UV_MAX_BOUND).contains(&u)
                    && (UV_MIN_BOUND..=UV_MAX_BOUND).contains(&v)
            );
        }
    }
}

#[test]
fn typed_lens_optics_error_variants_reject_invalid_dimensions_and_params() {
    let mut empty: Vec<[f32; 3]> = Vec::new();
    assert!(matches!(
        try_apply_diffusion_and_dehaze_row_simd(&mut empty, &[], 0.25, 0.0, false),
        Err(LensOpticsError::InvalidDimensions(_))
    ));
    assert!(matches!(
        try_apply_physical_diffusion_and_dehaze_row_simd(&mut empty, &[], &[], 0.25, 0.0, false),
        Err(LensOpticsError::InvalidDimensions(_))
    ));
    let mut row = [[0.4_f32, 0.5, 0.6]; 8];
    let short_blur = [[0.4_f32, 0.5, 0.6]; 4];
    let blur = [[0.4_f32, 0.5, 0.6]; 8];
    assert!(matches!(
        try_apply_diffusion_and_dehaze_row_simd(&mut row, &short_blur, 0.25, 0.0, false),
        Err(LensOpticsError::InvalidDimensions(_))
    ));
    assert!(matches!(
        try_apply_physical_diffusion_and_dehaze_row_simd(
            &mut row,
            &short_blur,
            &blur,
            0.25,
            0.0,
            false
        ),
        Err(LensOpticsError::InvalidDimensions(_))
    ));
    assert!(matches!(
        try_apply_physical_diffusion_and_dehaze_row_simd(
            &mut row,
            &blur,
            &short_blur,
            0.25,
            0.0,
            false
        ),
        Err(LensOpticsError::InvalidDimensions(_))
    ));

    for bad_diff in [f32::NAN, -0.01, 1.05] {
        assert!(matches!(
            try_apply_diffusion_and_dehaze_row_simd(&mut row, &blur, bad_diff, 0.0, false),
            Err(LensOpticsError::InvalidParameter(_))
        ));
    }
    for bad_dehaze in [f32::INFINITY, -0.55, 1.05] {
        assert!(matches!(
            try_apply_diffusion_and_dehaze_row_simd(&mut row, &blur, 0.25, bad_dehaze, false),
            Err(LensOpticsError::InvalidParameter(_))
        ));
    }

    let mut checked_row = row;
    try_apply_diffusion_and_dehaze_row_simd(&mut checked_row, &blur, 0.40, 0.50, false)
        .expect("valid diffusion+dehaze row");
    apply_diffusion_and_dehaze_row_simd(&mut row, &blur, 0.40, 0.50, false);
    assert_eq!(checked_row, row);

    for bad_aspect in [0.0_f32, -1.5, f32::NAN, f32::INFINITY] {
        assert!(matches!(
            try_compute_brown_conrady_inscribed_scale(bad_aspect, 0.2, 0.0),
            Err(LensOpticsError::InvalidParameter(_))
        ));
    }
    assert!(matches!(
        try_compute_brown_conrady_inscribed_scale(ASPECT_3_2, f32::NAN, 0.0),
        Err(LensOpticsError::InvalidParameter(_))
    ));
    assert!(matches!(
        try_compute_brown_conrady_inscribed_scale(ASPECT_3_2, 0.1, f32::NEG_INFINITY),
        Err(LensOpticsError::InvalidParameter(_))
    ));
    assert!(matches!(
        try_apply_brown_conrady_uv_inscribed([f32::NAN, 0.5], ASPECT_3_2, 0.2, 0.0, true),
        Err(LensOpticsError::InvalidParameter(_))
    ));
    assert!(matches!(
        try_apply_brown_conrady_uv_inscribed([0.5, 0.5], 0.0, 0.2, 0.0, true),
        Err(LensOpticsError::InvalidParameter(_))
    ));

    let s_checked = try_compute_brown_conrady_inscribed_scale(ASPECT_3_2, 0.25, 0.04)
        .expect("valid inscribed scale");
    assert_eq!(
        s_checked.to_bits(),
        compute_brown_conrady_inscribed_scale(ASPECT_3_2, 0.25, 0.04).to_bits()
    );
    let uv_checked =
        try_apply_brown_conrady_uv_inscribed([0.85, 0.2], ASPECT_3_2, 0.25, 0.04, true)
            .expect("valid warped UV");
    let uv_ref = apply_brown_conrady_uv_inscribed([0.85, 0.2], ASPECT_3_2, 0.25, 0.04, true);
    assert_eq!(uv_checked[0].to_bits(), uv_ref[0].to_bits());
    assert_eq!(uv_checked[1].to_bits(), uv_ref[1].to_bits());
}
