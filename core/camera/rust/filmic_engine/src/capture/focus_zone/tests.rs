use super::*;

const ANALYTICAL_DOF_TOLERANCE_M: f32 = 1e-3;
const SMARTPHONE_1_OVER_1_3_W_MM: f32 = 9.8;
const SMARTPHONE_1_OVER_1_3_H_MM: f32 = 7.3;
const SMARTPHONE_MAIN_FOCAL_MM: f32 = 6.9;
const FAST_APERTURE_F1_68: f32 = 1.68;
const FULL_FRAME_24MM_FOCAL_MM: f32 = 24.0;
const PORTRAIT_FOCUS_M: f32 = 1.2;

fn analytical_dof_reference(
    focus_m: f64,
    aperture: f64,
    focal_mm: f64,
    sensor_width_mm: f64,
    sensor_height_mm: f64,
) -> (f32, f32, f32) {
    let diag_mm = (sensor_width_mm * sensor_width_mm + sensor_height_mm * sensor_height_mm).sqrt();
    let coc_mm = diag_mm / 1500.0;
    let h0_mm = (focal_mm * focal_mm) / (aperture * coc_mm);
    let hyperfocal_m = (h0_mm + focal_mm) / 1000.0;
    let s_mm = focus_m * 1000.0;
    let s_minus_f = s_mm - focal_mm;
    let near_m = (h0_mm * s_mm) / (h0_mm + s_minus_f) / 1000.0;
    let far_m = (h0_mm * s_mm) / (h0_mm - s_minus_f) / 1000.0;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "analytical reference distances in metres fit in f32"
    )]
    (near_m as f32, far_m as f32, hyperfocal_m as f32)
}

#[test]
fn test_calculate_dof_zone_35mm_f2() {
    let zone = calculate_depth_of_field_zone(35.0, 2.0, 1.2, 0.029).expect("valid optics");
    assert!((zone.hyperfocal_distance_m - 21.155).abs() < 0.05);
    assert!((zone.near_limit_m - 1.13).abs() < 0.05);
    assert!((zone.far_limit_m - 1.27).abs() < 0.05);
    assert_eq!(zone.summary_label(), "DoF 1.14–1.27 m");
}

#[test]
fn test_calculate_dof_zone_hyperfocal_infinity() {
    let zone = calculate_depth_of_field_zone(50.0, 1.8, 48.0, 0.029).expect("valid optics");
    assert!(zone.far_limit_m.is_infinite());
    assert!(zone.near_limit_m > 20.0);
    assert!(zone.summary_label().ends_with("m–∞"));
}

#[test]
fn test_calculate_dof_zone_telephoto_optical_infinity() {
    for focal_mm in [35.0_f32, 50.0, 85.0, 135.0] {
        let zone_max = calculate_depth_of_field_zone(
            focal_mm,
            2.0,
            MAX_MANUAL_FOCUS_DISTANCE_M,
            DEFAULT_CIRCLE_OF_CONFUSION_MM,
        )
        .expect("valid infinity stop");
        assert!(
            zone_max.far_limit_m.is_infinite(),
            "far_limit_m must be infinite at MAX_MANUAL_FOCUS_DISTANCE_M for {focal_mm}mm"
        );
        assert!((zone_max.near_limit_m - zone_max.hyperfocal_distance_m).abs() < 0.05);
        assert!(zone_max.summary_label().ends_with("m–∞"));

        let zone_inf = calculate_depth_of_field_zone(
            focal_mm,
            2.0,
            f32::INFINITY,
            DEFAULT_CIRCLE_OF_CONFUSION_MM,
        )
        .expect("valid f32::INFINITY");
        assert_eq!(zone_inf, zone_max);
    }
}

#[test]
fn test_calculate_dof_zone_macro() {
    let zone = calculate_depth_of_field_zone(90.0, 2.8, 0.30, 0.029).expect("valid optics");
    assert!(zone.near_limit_m < 0.30);
    assert!(zone.far_limit_m > 0.30);
    assert!((zone.far_limit_m - zone.near_limit_m) < 0.02);
}

#[test]
fn test_calculate_dof_zone_invalid_inputs() {
    assert!(calculate_depth_of_field_zone(0.0, 2.0, 1.0, 0.029).is_err());
    assert!(calculate_depth_of_field_zone(-35.0, 2.0, 1.0, 0.029).is_err());
    assert!(calculate_depth_of_field_zone(35.0, 0.0, 1.0, 0.029).is_err());
    assert!(calculate_depth_of_field_zone(35.0, 2.0, -1.0, 0.029).is_err());
    assert!(calculate_depth_of_field_zone(35.0, 2.0, 1.0, 0.0).is_err());
    assert!(calculate_depth_of_field_zone(f32::NAN, 2.0, 1.0, 0.029).is_err());
    assert!(calculate_depth_of_field_zone_for_sensor(1.2, 0.0, 6.9, 9.8, 7.3).is_err());
}

#[test]
fn smartphone_1_over_1_3_sensor_vs_full_frame_dof_matches_analytical_optics() {
    let phone_zone = calculate_depth_of_field_zone_for_sensor(
        PORTRAIT_FOCUS_M,
        FAST_APERTURE_F1_68,
        SMARTPHONE_MAIN_FOCAL_MM,
        SMARTPHONE_1_OVER_1_3_W_MM,
        SMARTPHONE_1_OVER_1_3_H_MM,
    )
    .expect("valid 1/1.3\" smartphone optics");
    let (exp_phone_near, exp_phone_far, exp_phone_hyp) = analytical_dof_reference(
        f64::from(PORTRAIT_FOCUS_M),
        f64::from(FAST_APERTURE_F1_68),
        f64::from(SMARTPHONE_MAIN_FOCAL_MM),
        f64::from(SMARTPHONE_1_OVER_1_3_W_MM),
        f64::from(SMARTPHONE_1_OVER_1_3_H_MM),
    );
    assert!(
        (phone_zone.hyperfocal_distance_m - exp_phone_hyp).abs() <= ANALYTICAL_DOF_TOLERANCE_M,
        "phone hyperfocal {} != analytical {}",
        phone_zone.hyperfocal_distance_m,
        exp_phone_hyp
    );
    assert!(
        (phone_zone.near_limit_m - exp_phone_near).abs() <= ANALYTICAL_DOF_TOLERANCE_M,
        "phone near {} != analytical {}",
        phone_zone.near_limit_m,
        exp_phone_near
    );
    assert!(
        (phone_zone.far_limit_m - exp_phone_far).abs() <= ANALYTICAL_DOF_TOLERANCE_M,
        "phone far {} != analytical {}",
        phone_zone.far_limit_m,
        exp_phone_far
    );

    let ff_zone = calculate_depth_of_field_zone_for_sensor(
        PORTRAIT_FOCUS_M,
        FAST_APERTURE_F1_68,
        FULL_FRAME_24MM_FOCAL_MM,
        FULL_FRAME_SENSOR_WIDTH_MM,
        FULL_FRAME_SENSOR_HEIGHT_MM,
    )
    .expect("valid full-frame 24mm f/1.68 optics");
    let (exp_ff_near, exp_ff_far, exp_ff_hyp) = analytical_dof_reference(
        f64::from(PORTRAIT_FOCUS_M),
        f64::from(FAST_APERTURE_F1_68),
        f64::from(FULL_FRAME_24MM_FOCAL_MM),
        f64::from(FULL_FRAME_SENSOR_WIDTH_MM),
        f64::from(FULL_FRAME_SENSOR_HEIGHT_MM),
    );
    assert!(
        (ff_zone.hyperfocal_distance_m - exp_ff_hyp).abs() <= ANALYTICAL_DOF_TOLERANCE_M,
        "full-frame hyperfocal {} != analytical {}",
        ff_zone.hyperfocal_distance_m,
        exp_ff_hyp
    );
    assert!(
        (ff_zone.near_limit_m - exp_ff_near).abs() <= ANALYTICAL_DOF_TOLERANCE_M,
        "full-frame near {} != analytical {}",
        ff_zone.near_limit_m,
        exp_ff_near
    );
    assert!(
        (ff_zone.far_limit_m - exp_ff_far).abs() <= ANALYTICAL_DOF_TOLERANCE_M,
        "full-frame far {} != analytical {}",
        ff_zone.far_limit_m,
        exp_ff_far
    );

    // Physical smartphone CoC (~0.00815 mm) produces ~3.66x longer hyperfocal than a bogus
    // 0.030 mm full-frame CoC applied to a 6.9 mm lens (~3.49 m vs ~0.95 m), while still having
    // deeper DoF at 1.2 m than a real 36x24 mm 24 mm f/1.68 full-frame lens (~0.93 m vs ~0.24 m).
    assert!(phone_zone.hyperfocal_distance_m > 3.4 && phone_zone.hyperfocal_distance_m < 3.6);
    assert!(
        (phone_zone.far_limit_m - phone_zone.near_limit_m)
            > (ff_zone.far_limit_m - ff_zone.near_limit_m) * 3.0
    );

    // Non-positive sensor dimensions fall back cleanly to 36x24 mm full-frame CoC.
    let fallback_zone = calculate_depth_of_field_zone_for_sensor(
        PORTRAIT_FOCUS_M,
        FAST_APERTURE_F1_68,
        FULL_FRAME_24MM_FOCAL_MM,
        0.0,
        -1.0,
    )
    .expect("zero sensor dims fall back to full-frame CoC");
    assert!(
        (fallback_zone.hyperfocal_distance_m - ff_zone.hyperfocal_distance_m).abs()
            <= ANALYTICAL_DOF_TOLERANCE_M
    );
}
