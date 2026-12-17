use super::*;

#[test]
fn web_bounded_auto_exposure_clamps_reconciles_and_releases_with_hysteresis() {
    let limits = AutoExposureLimits {
        min_iso: 0,
        max_iso: 800,
        min_shutter_speed_s: 1.0 / 60.0, // ~16.67 ms slowest shutter
        max_shutter_speed_s: 0.0,
        reciprocal_focal_min_shutter: false,
    };
    let base_input = WebAutoExposureInput {
        limits,
        effective_focal_length_mm: 35.0,
        sensor_min_exposure_ns: 100_000,
        sensor_max_exposure_ns: 200_000_000,
        sensor_min_iso: 50,
        sensor_max_iso: 6400,
        bounded_active: false,
        metered_exposure_ns: 33_333_333, // 1/30s violates 1/60s guardrail
        metered_iso: 400,
        applied_clamped_exposure_ns: 16_666_667,
        applied_clamped_iso: 400,
        reference_converged_luma_y: 112.0,
        measured_luma_y: Some(112.0),
        hysteresis_ratio: 0.12,
    };

    // Entering bounded manual clamp when continuous AE breaches slowest shutter guardrail.
    let enter = solve_web_bounded_auto_exposure_step(base_input);
    assert_eq!(enter.action, WebAutoExposureAction::ApplyManual);
    assert!(enter.next_bounded_active);
    assert!(enter.target_exposure_ns <= 16_666_667 + 1);
    assert_eq!(enter.target_iso, 800);

    // Reconciling limits while bounded uses unclamped metered state (no self-poisoning).
    let reconcile = solve_web_bounded_auto_exposure_step(WebAutoExposureInput {
        bounded_active: true,
        applied_clamped_exposure_ns: enter.target_exposure_ns,
        applied_clamped_iso: enter.target_iso,
        measured_luma_y: None,
        ..base_input
    });
    assert_eq!(reconcile.action, WebAutoExposureAction::ApplyManual);
    assert!(reconcile.next_bounded_active);

    // Much brighter scene luma while clamped recovers safely inside guardrails -> ReleaseContinuous.
    let recover = solve_web_bounded_auto_exposure_step(WebAutoExposureInput {
        bounded_active: true,
        applied_clamped_exposure_ns: enter.target_exposure_ns,
        applied_clamped_iso: enter.target_iso,
        measured_luma_y: Some(250.0),
        reference_converged_luma_y: 112.0,
        ..base_input
    });
    assert_eq!(recover.action, WebAutoExposureAction::ReleaseContinuous);
    assert!(!recover.next_bounded_active);
    assert!(recover.can_release_to_continuous);

    // Clearing limits immediately releases bounded mode.
    let cleared = solve_web_bounded_auto_exposure_step(WebAutoExposureInput {
        limits: AutoExposureLimits::default(),
        bounded_active: true,
        measured_luma_y: None,
        ..base_input
    });
    assert_eq!(cleared.action, WebAutoExposureAction::ReleaseContinuous);
    assert!(!cleared.next_bounded_active);
}

#[test]
fn close_focus_handoff_routes_macro_ultrawide_and_telephoto_while_rejecting_fixed_focus() {
    let rear_triple_af = vec![
        CameraLensRoutingCandidate {
            camera_id: "uw".to_string(),
            equivalent_focal_mm: 13.0,
            effective_megapixels: 12.0,
            min_focus_distance_diopters: Some(20.0), // 5 cm macro AF
        },
        CameraLensRoutingCandidate {
            camera_id: "main".to_string(),
            equivalent_focal_mm: 24.0,
            effective_megapixels: 48.0,
            min_focus_distance_diopters: Some(8.0), // 12.5 cm
        },
        CameraLensRoutingCandidate {
            camera_id: "tele".to_string(),
            equivalent_focal_mm: 115.0,
            effective_megapixels: 12.0,
            min_focus_distance_diopters: Some(2.0), // 50 cm close-limited tele
        },
    ];

    // Main -> macro-AF ultrawide enters <= 0.17 m, exits >= 0.38 m.
    let main_close = resolve_close_focus_handoff(CloseFocusHandoffRequest {
        is_rear_camera: true,
        source_camera_id: "main".to_string(),
        default_main_camera_id: Some("main".to_string()),
        framed_focal_mm_override: None,
        candidates: rear_triple_af.clone(),
        focus_distance_m: Some(0.14),
        sensor_diopters: Some(7.1),
    })
    .expect("main -> macro uw plan");
    assert_eq!(main_close.target_camera_id, "uw");
    assert!(!main_close.is_tele_close_focus);
    assert!(main_close.should_enter);
    assert!(!main_close.should_exit);

    let main_far = resolve_close_focus_handoff(CloseFocusHandoffRequest {
        is_rear_camera: true,
        source_camera_id: "main".to_string(),
        default_main_camera_id: Some("main".to_string()),
        framed_focal_mm_override: None,
        candidates: rear_triple_af.clone(),
        focus_distance_m: Some(0.45),
        sensor_diopters: Some(2.2),
    })
    .expect("main -> macro uw plan at far distance");
    assert!(!main_far.should_enter);
    assert!(main_far.should_exit);

    // Telephoto -> closer-focusing main AF (115/24 = 4.79x <= 5.0x crop).
    let tele_near = resolve_close_focus_handoff(CloseFocusHandoffRequest {
        is_rear_camera: true,
        source_camera_id: "tele".to_string(),
        default_main_camera_id: Some("main".to_string()),
        framed_focal_mm_override: None,
        candidates: rear_triple_af,
        focus_distance_m: Some(0.52),
        sensor_diopters: Some(1.90), // >= 2.0 * 0.92 = 1.84 D
    })
    .expect("tele -> main handoff");
    assert_eq!(tele_near.target_camera_id, "main");
    assert!(tele_near.is_tele_close_focus);
    assert!(tele_near.should_enter);
    assert!(!tele_near.should_exit);

    // Fixed-focus (0.0 D) ultrawide must NEVER be chosen.
    let fixed_uw = vec![
        CameraLensRoutingCandidate {
            camera_id: "uw".to_string(),
            equivalent_focal_mm: 13.0,
            effective_megapixels: 12.0,
            min_focus_distance_diopters: Some(0.0),
        },
        CameraLensRoutingCandidate {
            camera_id: "main".to_string(),
            equivalent_focal_mm: 24.0,
            effective_megapixels: 48.0,
            min_focus_distance_diopters: Some(8.0),
        },
    ];
    assert!(
        resolve_close_focus_handoff(CloseFocusHandoffRequest {
            is_rear_camera: true,
            source_camera_id: "main".to_string(),
            default_main_camera_id: Some("main".to_string()),
            framed_focal_mm_override: None,
            candidates: fixed_uw,
            focus_distance_m: Some(0.10),
            sensor_diopters: Some(10.0),
        })
        .is_none()
    );
}

#[test]
fn compute_thin_lens_dof_matches_physical_optics_and_infallible_fallbacks() {
    let ff = compute_thin_lens_dof(35.0, 2.0, 2.0, 36.0, 24.0);
    assert!(!ff.is_far_infinite);
    assert!(ff.near_limit_m > 1.7 && ff.near_limit_m < 2.0);
    assert!(ff.far_limit_m > 2.0 && ff.far_limit_m < 2.5);
    assert!(ff.hyperfocal_distance_m > 20.0 && ff.hyperfocal_distance_m < 22.0);

    // Optical infinity returns near = hyperfocal and far = INFINITY.
    let inf = compute_thin_lens_dof(35.0, 2.0, 100.0, 36.0, 24.0);
    assert!(inf.is_far_infinite);
    assert!(inf.far_limit_m.is_infinite());
    assert!((inf.near_limit_m - inf.hyperfocal_distance_m).abs() < 1e-6);

    // Zero/NaN fallback inputs still produce finite valid DoF without panicking.
    let fallback = compute_thin_lens_dof(0.0, f64::NAN, 1.5, 0.0, 0.0);
    assert!(fallback.hyperfocal_distance_m.is_finite() && fallback.hyperfocal_distance_m > 0.0);
    assert!(fallback.near_limit_m > 0.0 && fallback.near_limit_m <= 1.5);
}

#[test]
fn imu_complementary_filter_fuses_roll_pitch_gyro_magnitude_and_wraps_cleanly() {
    let uninit = ImuOrientationState {
        initialized: false,
        roll_deg: 0.0,
        pitch_deg: 0.0,
        gyro_motion_magnitude_rad_s: 0.0,
        filtered_gravity_x: 0.0,
        filtered_gravity_y: -1.0,
        filtered_gravity_z: 0.0,
    };

    // Cold init upright portrait: (0, -1, 0) -> roll = 0, pitch = 0.
    let s0 = step_imu_orientation_filter(
        uninit,
        ImuSampleInput {
            accel_x: 0.0,
            accel_y: -1.0,
            accel_z: 0.0,
            gyro_x_rad_s: 0.3,
            gyro_y_rad_s: 0.4,
            gyro_z_rad_s: 0.0,
            dt_seconds: 0.016,
            complementary_alpha: 0.96,
        },
    );
    assert!(s0.initialized);
    assert!(s0.roll_deg.abs() < 1e-6);
    assert!(s0.pitch_deg.abs() < 1e-6);
    assert!((s0.gyro_motion_magnitude_rad_s - 0.5).abs() < 1e-6);

    // Gyro roll rate +1 rad/s over 0.1 s (~5.73°) fused with upright accel moves roll positively,
    // and oversized dt (10.0 s) is clamped to 0.25 s.
    let s1 = step_imu_orientation_filter(
        s0,
        ImuSampleInput {
            accel_x: 0.0,
            accel_y: -1.0,
            accel_z: 0.0,
            gyro_x_rad_s: 0.0,
            gyro_y_rad_s: 0.0,
            gyro_z_rad_s: 1.0,
            dt_seconds: 10.0, // clamped to 0.25 s -> ~14.32° * 0.96 ≈ 13.75°
            complementary_alpha: 0.96,
        },
    );
    assert!(
        s1.roll_deg > 12.0 && s1.roll_deg < 15.0,
        "got {}",
        s1.roll_deg
    );

    // Screen-up flat-lay (0, 0, -1) initializes pitch to -90°.
    let flat = step_imu_orientation_filter(
        uninit,
        ImuSampleInput {
            accel_x: 0.0,
            accel_y: 0.0,
            accel_z: -1.0,
            gyro_x_rad_s: 0.0,
            gyro_y_rad_s: 0.0,
            gyro_z_rad_s: 0.0,
            dt_seconds: 0.016,
            complementary_alpha: 0.96,
        },
    );
    assert!((flat.pitch_deg - (-90.0)).abs() < 1e-4);

    // Free-fall (zero accel) preserves previous filtered gravity and integrates gyro only.
    let freefall = step_imu_orientation_filter(
        s0,
        ImuSampleInput {
            accel_x: 0.0,
            accel_y: 0.0,
            accel_z: 0.0,
            gyro_x_rad_s: 0.0,
            gyro_y_rad_s: 0.0,
            gyro_z_rad_s: 1.0,
            dt_seconds: 0.1,
            complementary_alpha: 0.96,
        },
    );
    assert!((freefall.filtered_gravity_y - (-1.0)).abs() < 1e-6);
    assert!((freefall.roll_deg - 1.0_f64.to_degrees() * 0.1).abs() < 1e-4);
}
