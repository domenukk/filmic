use super::*;

/// Rotation just inside the hysteresis band (`45° + 7.5° = 52.5°`) around portrait (`0°`).
const INSIDE_HYSTERESIS_DEG: f32 = 50.0;
/// Rotation just past the hysteresis band (`45° + 7.5° = 52.5°`) around portrait (`0°`).
const PAST_HYSTERESIS_DEG: f32 = 55.0;
/// Tilt from flat that is still treated as lying flat.
const NEARLY_FLAT_TILT_DEG: f32 = 20.0;
/// Tilt from flat that is enough to resolve an orientation.
const RAISED_TILT_DEG: f32 = 30.0;
/// Gravity magnitude below the usable threshold.
const TINY_GRAVITY_G: f32 = 0.01;
/// Typical back-camera sensor mount on phones.
const BACK_SENSOR_DEG: u32 = 90;
/// Typical front-camera sensor mount on phones.
const FRONT_SENSOR_DEG: u32 = 270;
/// Sensor mount of an upside-down external camera.
const EXTERNAL_SENSOR_DEG: u32 = 180;
/// Sensor mounts that are not a quarter turn in 0..360.
const INVALID_SENSOR_DEG: [u32; 3] = [45, 360, 450];

/// Gravity for a device rotated `rotation_deg` clockwise and tilted `tilt_deg` away from flat
/// (90° = held vertically), screen facing the user.
fn gravity(rotation_deg: f32, tilt_deg: f32) -> GravityVector {
    let rotation = rotation_deg.to_radians();
    let tilt = tilt_deg.to_radians();
    GravityVector {
        x: rotation.sin() * tilt.sin(),
        y: -rotation.cos() * tilt.sin(),
        z: -tilt.cos(),
        source: GravitySource::Gravity,
    }
}

fn upright(rotation_deg: f32) -> GravityVector {
    gravity(rotation_deg, QUARTER_TURN_DEG)
}

fn opposite(orientation: CaptureOrientation) -> CaptureOrientation {
    CaptureOrientation::ALL[usize::from((orientation.quarter_turns() + 2) % 4)]
}

#[test]
fn upright_poses_resolve_from_any_previous_orientation() {
    for (expected, rotation) in CaptureOrientation::ALL
        .into_iter()
        .zip([0.0, 90.0, 180.0, 270.0])
    {
        let resolved = resolve_capture_orientation(upright(rotation), opposite(expected));
        assert_eq!(resolved, expected, "rotation {rotation}°");
    }
    let portrait = GravityVector {
        x: 0.0,
        y: -1.0,
        z: 0.0,
        source: GravitySource::Accelerometer,
    };
    assert_eq!(
        resolve_capture_orientation(portrait, CaptureOrientation::Deg90),
        CaptureOrientation::Deg0
    );
    let top_edge_right = GravityVector {
        x: 1.0,
        y: 0.0,
        z: 0.0,
        source: GravitySource::Gravity,
    };
    assert_eq!(
        resolve_capture_orientation(top_edge_right, CaptureOrientation::Deg0),
        CaptureOrientation::Deg90
    );
}

#[test]
fn face_up_and_face_down_keep_the_last_orientation() {
    let face_up = GravityVector {
        x: 0.0,
        y: 0.0,
        z: -1.0,
        source: GravitySource::Gravity,
    };
    let face_down = GravityVector { z: 1.0, ..face_up };
    for previous in CaptureOrientation::ALL {
        assert_eq!(resolve_capture_orientation(face_up, previous), previous);
        assert_eq!(resolve_capture_orientation(face_down, previous), previous);
        let nearly_flat = gravity(opposite(previous).center_deg(), NEARLY_FLAT_TILT_DEG);
        assert_eq!(resolve_capture_orientation(nearly_flat, previous), previous);
    }
    let raised = gravity(QUARTER_TURN_DEG, RAISED_TILT_DEG);
    assert_eq!(
        resolve_capture_orientation(raised, CaptureOrientation::Deg0),
        CaptureOrientation::Deg90
    );
}

#[test]
fn hysteresis_prevents_flicker_around_the_diagonal() {
    assert_eq!(
        resolve_capture_orientation(upright(INSIDE_HYSTERESIS_DEG), CaptureOrientation::Deg0),
        CaptureOrientation::Deg0
    );
    assert_eq!(
        resolve_capture_orientation(upright(PAST_HYSTERESIS_DEG), CaptureOrientation::Deg0),
        CaptureOrientation::Deg90
    );
    // Coming back from landscape, 40° (50° from 90°) stays Deg90 until < 37.5° (e.g. 35°).
    assert_eq!(
        resolve_capture_orientation(
            upright(QUARTER_TURN_DEG - INSIDE_HYSTERESIS_DEG),
            CaptureOrientation::Deg90
        ),
        CaptureOrientation::Deg90
    );
    assert_eq!(
        resolve_capture_orientation(
            upright(QUARTER_TURN_DEG - PAST_HYSTERESIS_DEG),
            CaptureOrientation::Deg90
        ),
        CaptureOrientation::Deg0
    );
    // Wrap-around: 360° − 55° from portrait transitions to 270°.
    assert_eq!(
        resolve_capture_orientation(
            upright(FULL_TURN_DEG - PAST_HYSTERESIS_DEG),
            CaptureOrientation::Deg0
        ),
        CaptureOrientation::Deg270
    );
}

#[test]
fn unusable_samples_keep_the_last_orientation() {
    let nan = GravityVector {
        x: f32::NAN,
        y: -1.0,
        z: 0.0,
        source: GravitySource::Accelerometer,
    };
    let tiny = GravityVector {
        x: TINY_GRAVITY_G,
        y: 0.0,
        z: 0.0,
        source: GravitySource::Accelerometer,
    };
    for previous in CaptureOrientation::ALL {
        assert_eq!(resolve_capture_orientation(nan, previous), previous);
        assert_eq!(resolve_capture_orientation(tiny, previous), previous);
    }
}

#[test]
fn back_camera_adds_device_rotation_to_sensor_mount() {
    let expected = [
        TiffOrientation::RightTop,
        TiffOrientation::BottomRight,
        TiffOrientation::LeftBottom,
        TiffOrientation::TopLeft,
    ];
    for (device, want) in CaptureOrientation::ALL.into_iter().zip(expected) {
        let got = dng_tiff_orientation(BACK_SENSOR_DEG, LensFacing::Back, device).expect("valid");
        assert_eq!(got, want, "{device:?}");
    }
}

#[test]
fn front_camera_subtracts_device_rotation_from_sensor_mount() {
    let expected = [
        TiffOrientation::LeftBottom,
        TiffOrientation::BottomRight,
        TiffOrientation::RightTop,
        TiffOrientation::TopLeft,
    ];
    for (device, want) in CaptureOrientation::ALL.into_iter().zip(expected) {
        let got = dng_tiff_orientation(FRONT_SENSOR_DEG, LensFacing::Front, device).expect("valid");
        assert_eq!(got, want, "{device:?}");
        assert!(!got.is_mirrored());
    }
}

#[test]
fn external_camera_ignores_device_rotation() {
    for device in CaptureOrientation::ALL {
        let got =
            dng_tiff_orientation(EXTERNAL_SENSOR_DEG, LensFacing::External, device).expect("valid");
        assert_eq!(got, TiffOrientation::BottomRight, "{device:?}");
        let display_deg = i32::from(device.quarter_turns()) * 90;
        let preview_deg = relative_preview_rotation_degrees(
            EXTERNAL_SENSOR_DEG,
            LensFacing::External,
            display_deg,
        )
        .expect("valid preview rotation");
        assert_eq!(
            preview_deg, EXTERNAL_SENSOR_DEG,
            "external camera preview rotation must stay invariant at display_rotation={display_deg}°"
        );
    }
}

#[test]
fn invalid_sensor_mounts_are_rejected() {
    for degrees in INVALID_SENSOR_DEG {
        let err = dng_tiff_orientation(degrees, LensFacing::Back, CaptureOrientation::Deg0)
            .expect_err("invalid mount");
        assert_eq!(err.kind, CaptureErrorKind::InvalidInput, "{degrees}°");
    }
}

#[test]
fn counter_rotation_turns_and_degrees_keep_ui_upright_in_world_space() {
    assert!((CaptureOrientation::Deg0.counter_rotation_turns() - 0.0).abs() < f32::EPSILON);
    assert!((CaptureOrientation::Deg90.counter_rotation_turns() - (-0.25)).abs() < f32::EPSILON);
    assert!((CaptureOrientation::Deg180.counter_rotation_turns() - 0.5).abs() < f32::EPSILON);
    assert!((CaptureOrientation::Deg270.counter_rotation_turns() - 0.25).abs() < f32::EPSILON);

    for orientation in CaptureOrientation::ALL {
        let device_cw_deg = i32::from(orientation.quarter_turns()) * 90;
        let counter_deg = orientation.counter_rotation_degrees();
        assert_eq!(
            (device_cw_deg + counter_deg).rem_euclid(360),
            0,
            "{orientation:?} counter-rotation should cancel device rotation"
        );
    }
}

#[test]
fn horizon_level_handles_all_four_orientations_and_signed_tilts() {
    let cardinals = [
        (CaptureOrientation::Deg0, 0.0_f32),
        (CaptureOrientation::Deg90, 90.0),
        (CaptureOrientation::Deg180, 180.0),
        (CaptureOrientation::Deg270, 270.0),
    ];
    for (expected_orientation, base_deg) in cardinals {
        let exact = evaluate_horizon_level(upright(base_deg), HorizonLevelState::initial());
        assert_eq!(exact.orientation, expected_orientation);
        assert_eq!(exact.mode, HorizonLevelMode::Horizon);
        assert!((exact.roll_degrees - 0.0).abs() < f32::EPSILON);
        assert!(
            exact.is_level,
            "exact {expected_orientation:?} must be level"
        );

        // +10° CW device tilt requires -10.0° counter-rotation in every cardinal orientation.
        let clockwise_tilted = evaluate_horizon_level(upright(base_deg + 10.0), exact);
        assert_eq!(clockwise_tilted.orientation, expected_orientation);
        assert_eq!(clockwise_tilted.mode, HorizonLevelMode::Horizon);
        assert!(
            (clockwise_tilted.roll_degrees - (-10.0)).abs() < 1e-4,
            "expected -10.0° for +10° CW from {expected_orientation:?}, got {}",
            clockwise_tilted.roll_degrees
        );
        assert!(!clockwise_tilted.is_level);

        // -10° CCW device tilt requires +10.0° counter-rotation in every cardinal orientation.
        let counter_clockwise_tilted = evaluate_horizon_level(upright(base_deg - 10.0), exact);
        assert_eq!(counter_clockwise_tilted.orientation, expected_orientation);
        assert_eq!(counter_clockwise_tilted.mode, HorizonLevelMode::Horizon);
        assert!(
            (counter_clockwise_tilted.roll_degrees - 10.0).abs() < 1e-4,
            "expected +10.0° for -10° CCW from {expected_orientation:?}, got {}",
            counter_clockwise_tilted.roll_degrees
        );
        assert!(!counter_clockwise_tilted.is_level);
    }
}

#[test]
fn horizon_level_lock_and_dutch_angle_hysteresis_prevent_chatter() {
    // Enter level at <= 0.6°, stay level at 0.8° (<= 0.9°), exit at 1.0°, stay unlevel at 0.8°.
    let start = evaluate_horizon_level(upright(2.0), HorizonLevelState::initial());
    assert!(!start.is_level);

    let still_unlevel_at_0_8 = evaluate_horizon_level(upright(0.8), start);
    assert!(!still_unlevel_at_0_8.is_level);

    let entered_level_at_0_5 = evaluate_horizon_level(upright(0.5), still_unlevel_at_0_8);
    assert!(entered_level_at_0_5.is_level);

    let latched_level_at_0_8 = evaluate_horizon_level(upright(0.8), entered_level_at_0_5);
    assert!(latched_level_at_0_8.is_level);

    let exited_level_at_1_0 = evaluate_horizon_level(upright(1.0), latched_level_at_0_8);
    assert!(!exited_level_at_1_0.is_level);

    // Dutch angle enters at >= 25.0°, stays Dutch at 23.5°, exits back to Horizon below 22.0°.
    let below_dutch = evaluate_horizon_level(upright(24.0), exited_level_at_1_0);
    assert_eq!(below_dutch.mode, HorizonLevelMode::Horizon);

    let entered_dutch = evaluate_horizon_level(upright(26.0), below_dutch);
    assert_eq!(entered_dutch.mode, HorizonLevelMode::DutchAngle);
    assert!(!entered_dutch.is_level);

    let latched_dutch = evaluate_horizon_level(upright(23.5), entered_dutch);
    assert_eq!(latched_dutch.mode, HorizonLevelMode::DutchAngle);

    let exited_dutch = evaluate_horizon_level(upright(21.5), latched_dutch);
    assert_eq!(exited_dutch.mode, HorizonLevelMode::Horizon);
}

#[test]
fn plumb_mode_handles_face_up_face_down_and_hysteresis() {
    let landscape_prev = evaluate_horizon_level(upright(90.0), HorizonLevelState::initial());
    assert_eq!(landscape_prev.orientation, CaptureOrientation::Deg90);

    // Face-up flat-lay (0.5° tilt -> level Plumb, preserving previous Deg90 orientation).
    let flat_face_up = evaluate_horizon_level(gravity(0.0, 0.5), landscape_prev);
    assert_eq!(flat_face_up.mode, HorizonLevelMode::Plumb);
    assert_eq!(flat_face_up.orientation, CaptureOrientation::Deg90);
    assert!(flat_face_up.is_level);
    assert!((flat_face_up.roll_degrees - 0.0).abs() < f32::EPSILON);

    // Plumb level hysteresis: stays level at 1.2° (<= 1.4°), exits level at 2.0°.
    let latched_plumb = evaluate_horizon_level(gravity(90.0, 1.2), flat_face_up);
    assert_eq!(latched_plumb.mode, HorizonLevelMode::Plumb);
    assert!(latched_plumb.is_level);

    let tilted_plumb = evaluate_horizon_level(gravity(90.0, 10.0), latched_plumb);
    assert_eq!(tilted_plumb.mode, HorizonLevelMode::Plumb);
    assert!(!tilted_plumb.is_level);
    assert!(tilted_plumb.plumb_y_norm > 0.35);
    assert!(tilted_plumb.plumb_x_norm.abs() < f32::EPSILON);

    // Mode hysteresis: at 26.5° (< 28.0° exit) stays Plumb; at 29.0° exits to Horizon.
    let latched_mode = evaluate_horizon_level(gravity(90.0, 26.5), tilted_plumb);
    assert_eq!(latched_mode.mode, HorizonLevelMode::Plumb);

    let exited_to_horizon = evaluate_horizon_level(gravity(90.0, 29.0), latched_mode);
    assert_eq!(exited_to_horizon.mode, HorizonLevelMode::Horizon);

    // Face-down flat-lay (`z = +1.0`) also resolves to level Plumb.
    let face_down = GravityVector {
        x: 0.0,
        y: 0.0,
        z: 1.0,
        source: GravitySource::Gravity,
    };
    let plumb_down = evaluate_horizon_level(face_down, exited_to_horizon);
    assert_eq!(plumb_down.mode, HorizonLevelMode::Plumb);
    assert!(plumb_down.is_level);
}

#[test]
fn plumb_level_rotates_2d_crosshair_axes_across_all_four_orientations() {
    let cardinals = [
        (CaptureOrientation::Deg0, 0.0_f32),
        (CaptureOrientation::Deg90, 90.0),
        (CaptureOrientation::Deg180, 180.0),
        (CaptureOrientation::Deg270, 270.0),
    ];
    for (orientation, base_deg) in cardinals {
        let prev = evaluate_horizon_level(upright(base_deg), HorizonLevelState::initial());
        assert_eq!(prev.orientation, orientation);

        // Tilting in `base_deg` tilts the bottom edge of the oriented screen downward (+plumb_y_norm).
        let bottom_down = evaluate_horizon_level(gravity(base_deg, 10.0), prev);
        assert_eq!(bottom_down.mode, HorizonLevelMode::Plumb);
        assert_eq!(bottom_down.orientation, orientation);
        assert!(
            bottom_down.plumb_y_norm > 0.35 && bottom_down.plumb_x_norm.abs() < 1e-4,
            "{orientation:?} bottom-down tilt expected (+y, 0), got ({}, {})",
            bottom_down.plumb_x_norm,
            bottom_down.plumb_y_norm
        );

        // Tilting in `base_deg + 90°` tilts the right edge of the oriented screen downward (+plumb_x_norm).
        let right_down = evaluate_horizon_level(gravity(base_deg + 90.0, 10.0), prev);
        assert_eq!(right_down.mode, HorizonLevelMode::Plumb);
        assert_eq!(right_down.orientation, orientation);
        assert!(
            right_down.plumb_x_norm > 0.35 && right_down.plumb_y_norm.abs() < 1e-4,
            "{orientation:?} right-down tilt expected (+x, 0), got ({}, {})",
            right_down.plumb_x_norm,
            right_down.plumb_y_norm
        );
    }
}

#[test]
fn fixed_and_unusable_gravity_sources_behave_safely() {
    let active = evaluate_horizon_level(upright(8.0), HorizonLevelState::initial());
    assert_eq!(active.mode, HorizonLevelMode::Horizon);

    let fixed = GravityVector {
        x: 0.0,
        y: -1.0,
        z: 0.0,
        source: GravitySource::Fixed,
    };
    let fixed_state = evaluate_horizon_level(fixed, active);
    assert_eq!(fixed_state, HorizonLevelState::initial());
    assert_eq!(fixed_state.mode, HorizonLevelMode::Unavailable);

    let nan_sample = GravityVector {
        x: f32::NAN,
        y: -1.0,
        z: 0.0,
        source: GravitySource::Gravity,
    };
    assert_eq!(evaluate_horizon_level(nan_sample, active), active);

    let tiny_sample = GravityVector {
        x: TINY_GRAVITY_G,
        y: 0.0,
        z: 0.0,
        source: GravitySource::Accelerometer,
    };
    assert_eq!(evaluate_horizon_level(tiny_sample, active), active);
}

fn flat_gravity_sample(rotation_deg: f32, tilt_deg: f32, z_sign: f32) -> GravityVector {
    let rot = rotation_deg.to_radians();
    let tilt = tilt_deg.to_radians();
    GravityVector {
        x: rot.sin() * tilt.sin(),
        y: -rot.cos() * tilt.sin(),
        z: z_sign * tilt.cos(),
        source: GravitySource::Gravity,
    }
}

fn assert_plumb_cardinal_tilts_for_pose(
    orientation: CaptureOrientation,
    base_deg: f32,
    prev: HorizonLevelState,
    z_sign: f32,
    pose: &str,
) -> HorizonLevelState {
    const TILT_10_DEG: f32 = 10.0;
    const MIN_AXIS_NORM: f32 = 0.35;
    const ZERO_AXIS_TOL: f32 = 1e-4;

    let bottom_down =
        evaluate_horizon_level(flat_gravity_sample(base_deg, TILT_10_DEG, z_sign), prev);
    assert_eq!(
        bottom_down.mode,
        HorizonLevelMode::Plumb,
        "{orientation:?} {pose}"
    );
    assert_eq!(
        bottom_down.orientation, orientation,
        "{orientation:?} {pose}"
    );
    assert!(
        bottom_down.plumb_y_norm > MIN_AXIS_NORM && bottom_down.plumb_x_norm.abs() < ZERO_AXIS_TOL,
        "{orientation:?} {pose} bottom-down expected (0, +y), got ({}, {})",
        bottom_down.plumb_x_norm,
        bottom_down.plumb_y_norm
    );

    let right_down = evaluate_horizon_level(
        flat_gravity_sample(base_deg + 90.0, TILT_10_DEG, z_sign),
        prev,
    );
    assert_eq!(
        right_down.mode,
        HorizonLevelMode::Plumb,
        "{orientation:?} {pose}"
    );
    assert!(
        right_down.plumb_x_norm > MIN_AXIS_NORM && right_down.plumb_y_norm.abs() < ZERO_AXIS_TOL,
        "{orientation:?} {pose} right-down expected (+x, 0), got ({}, {})",
        right_down.plumb_x_norm,
        right_down.plumb_y_norm
    );

    let top_down = evaluate_horizon_level(
        flat_gravity_sample(base_deg + 180.0, TILT_10_DEG, z_sign),
        prev,
    );
    assert_eq!(
        top_down.mode,
        HorizonLevelMode::Plumb,
        "{orientation:?} {pose}"
    );
    assert!(
        top_down.plumb_y_norm < -MIN_AXIS_NORM && top_down.plumb_x_norm.abs() < ZERO_AXIS_TOL,
        "{orientation:?} {pose} top-down expected (0, -y), got ({}, {})",
        top_down.plumb_x_norm,
        top_down.plumb_y_norm
    );

    let left_down = evaluate_horizon_level(
        flat_gravity_sample(base_deg + 270.0, TILT_10_DEG, z_sign),
        prev,
    );
    assert_eq!(
        left_down.mode,
        HorizonLevelMode::Plumb,
        "{orientation:?} {pose}"
    );
    assert!(
        left_down.plumb_x_norm < -MIN_AXIS_NORM && left_down.plumb_y_norm.abs() < ZERO_AXIS_TOL,
        "{orientation:?} {pose} left-down expected (-x, 0), got ({}, {})",
        left_down.plumb_x_norm,
        left_down.plumb_y_norm
    );

    let opposite_z = evaluate_horizon_level(
        flat_gravity_sample(base_deg + 90.0, TILT_10_DEG, -z_sign),
        prev,
    );
    assert_eq!(
        (right_down.plumb_x_norm, right_down.plumb_y_norm),
        (opposite_z.plumb_x_norm, opposite_z.plumb_y_norm),
        "{orientation:?} screen-up vs screen-down must produce identical plumb coordinates"
    );

    bottom_down
}

fn assert_plumb_hysteresis_for_pose(
    orientation: CaptureOrientation,
    base_deg: f32,
    prev: HorizonLevelState,
    bottom_down: HorizonLevelState,
    z_sign: f32,
    pose: &str,
) {
    const ENTER_TILT_DEG: f32 = 24.5;
    const HYSTERESIS_BAND_TILT_DEG: f32 = 26.5;
    const EXIT_TILT_DEG: f32 = 28.5;
    const LEVEL_ENTER_TILT_DEG: f32 = 0.8;
    const LEVEL_LATCH_TILT_DEG: f32 = 1.2;
    const LEVEL_EXIT_TILT_DEG: f32 = 1.6;

    let entered =
        evaluate_horizon_level(flat_gravity_sample(base_deg, ENTER_TILT_DEG, z_sign), prev);
    assert_eq!(
        entered.mode,
        HorizonLevelMode::Plumb,
        "{orientation:?} {pose} 24.5°"
    );
    let stayed = evaluate_horizon_level(
        flat_gravity_sample(base_deg, HYSTERESIS_BAND_TILT_DEG, z_sign),
        entered,
    );
    assert_eq!(
        stayed.mode,
        HorizonLevelMode::Plumb,
        "{orientation:?} {pose} 26.5°"
    );
    let exited =
        evaluate_horizon_level(flat_gravity_sample(base_deg, EXIT_TILT_DEG, z_sign), stayed);
    assert_eq!(
        exited.mode,
        HorizonLevelMode::Horizon,
        "{orientation:?} {pose} 28.5°"
    );

    let unlevel = evaluate_horizon_level(
        flat_gravity_sample(base_deg, LEVEL_LATCH_TILT_DEG, z_sign),
        bottom_down,
    );
    assert!(
        !unlevel.is_level,
        "{orientation:?} {pose} must not enter level at 1.2°"
    );
    let locked = evaluate_horizon_level(
        flat_gravity_sample(base_deg, LEVEL_ENTER_TILT_DEG, z_sign),
        unlevel,
    );
    assert!(
        locked.is_level,
        "{orientation:?} {pose} must enter level at 0.8°"
    );
    let latched = evaluate_horizon_level(
        flat_gravity_sample(base_deg, LEVEL_LATCH_TILT_DEG, z_sign),
        locked,
    );
    assert!(
        latched.is_level,
        "{orientation:?} {pose} must hold level at 1.2°"
    );
    let unlocked = evaluate_horizon_level(
        flat_gravity_sample(base_deg, LEVEL_EXIT_TILT_DEG, z_sign),
        latched,
    );
    assert!(
        !unlocked.is_level,
        "{orientation:?} {pose} must exit level at 1.6°"
    );
}

#[test]
fn plumb_level_matches_screen_up_and_screen_down_across_all_four_orientations_and_hysteresis() {
    let cardinals = [
        (CaptureOrientation::Deg0, 0.0_f32),
        (CaptureOrientation::Deg90, 90.0),
        (CaptureOrientation::Deg180, 180.0),
        (CaptureOrientation::Deg270, 270.0),
    ];

    for (orientation, base_deg) in cardinals {
        let prev = evaluate_horizon_level(upright(base_deg), HorizonLevelState::initial());
        assert_eq!(prev.orientation, orientation);
        for z_sign in [-1.0_f32, 1.0_f32] {
            let pose = if z_sign < 0.0 {
                "screen-up (z<0)"
            } else {
                "screen-down (z>0)"
            };
            let bottom_down =
                assert_plumb_cardinal_tilts_for_pose(orientation, base_deg, prev, z_sign, pose);
            assert_plumb_hysteresis_for_pose(
                orientation,
                base_deg,
                prev,
                bottom_down,
                z_sign,
                pose,
            );
        }
    }
}
