use super::*;

#[test]
fn test_all_nominal_anchors_classify_accurately() {
    for (idx, &anchor) in NOMINAL_ZONE_ANCHORS.iter().enumerate() {
        let zone = AnselAdamsZone::from_normalized_luma(anchor);
        assert_eq!(
            zone.index(),
            idx,
            "Anchor {anchor} for Zone {} classified as Zone {}",
            idx,
            zone.index()
        );
    }
}

#[test]
fn test_zone_extremes() {
    assert_eq!(
        AnselAdamsZone::from_normalized_luma(0.0),
        AnselAdamsZone::Zone0
    );
    assert_eq!(
        AnselAdamsZone::from_normalized_luma(1.0),
        AnselAdamsZone::ZoneX
    );
}

#[test]
fn smooth_zone_curve_has_exact_gamma_slope_at_midpoint_and_matches_simd() {
    const H: f32 = 1.0e-4;
    for midpoint in [0.35_f32, 0.50, 0.65] {
        for gamma in [0.6_f32, 1.0, 1.8, 2.4] {
            assert!(eval_exhaustion_zone_curve_scalar(0.0, midpoint, gamma, 0.0).abs() <= 1.0e-7);
            assert!(
                (eval_exhaustion_zone_curve_scalar(1.0, midpoint, gamma, 0.0) - 1.0).abs()
                    <= 1.0e-7
            );
            assert!(
                (eval_exhaustion_zone_curve_scalar(midpoint, midpoint, gamma, 0.0) - midpoint)
                    .abs()
                    <= 1.0e-6
            );
            let yp = eval_exhaustion_zone_curve_scalar(midpoint + H, midpoint, gamma, 0.0);
            let ym = eval_exhaustion_zone_curve_scalar(midpoint - H, midpoint, gamma, 0.0);
            let fd_slope = (yp - ym) / (2.0 * H);
            let rel_err = (fd_slope - gamma).abs() / gamma;
            assert!(
                rel_err <= 0.02,
                "m={midpoint}, gamma={gamma}: finite-diff slope={fd_slope}, rel_err={rel_err}"
            );

            let samples = [0.0_f32, 0.05, 0.18, 0.35, midpoint, 0.65, 0.85, 1.0];
            let simd_out =
                eval_exhaustion_zone_curve_simd(f32x8::from(samples), midpoint, gamma, 0.0)
                    .to_array();
            for (x, s_val) in samples.into_iter().zip(simd_out) {
                let ref_val = eval_exhaustion_zone_curve_scalar(x, midpoint, gamma, 0.0);
                assert!(
                    (s_val - ref_val).abs() <= 1.0e-5,
                    "x={x}: {s_val} vs {ref_val}"
                );
            }
        }
    }
}

#[test]
fn black_anchored_shadow_lift_preserves_dmax_black_and_lifts_shadows_monotonically() {
    for s in [-0.6_f32, 0.0, 0.25, 0.55] {
        assert!(apply_black_anchored_shadow_lift_scalar(0.0, s).abs() <= 1.0e-7);
        assert!((apply_black_anchored_shadow_lift_scalar(1.0, s) - 1.0).abs() <= 1.0e-6);
        let mut prev = -1.0_f32;
        for step in 0..=256_u16 {
            let x = f32::from(step) / 256.0;
            let y = apply_black_anchored_shadow_lift_scalar(x, s);
            assert!(
                y >= prev - 1.0e-6,
                "s={s} non-monotonic at x={x}: {y} < {prev}"
            );
            prev = y;
        }
    }
    let lifted = apply_black_anchored_shadow_lift_scalar(0.15, 0.30);
    assert!(
        lifted > 0.22,
        "0.15 shadow must lift above 0.22 at s=0.30, got {lifted}"
    );
}
