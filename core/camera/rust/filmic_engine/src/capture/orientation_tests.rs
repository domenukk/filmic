use super::*;

/// Rotation just inside the hysteresis band around the previous orientation.
const INSIDE_HYSTERESIS_DEG: f32 = 55.0;
/// Rotation just past the hysteresis band around the previous orientation.
const PAST_HYSTERESIS_DEG: f32 = 65.0;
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
    // Coming back from landscape, the same 55° stays landscape until 30° (60° away from 90°).
    assert_eq!(
        resolve_capture_orientation(upright(INSIDE_HYSTERESIS_DEG), CaptureOrientation::Deg90),
        CaptureOrientation::Deg90
    );
    assert_eq!(
        resolve_capture_orientation(
            upright(QUARTER_TURN_DEG - PAST_HYSTERESIS_DEG),
            CaptureOrientation::Deg90
        ),
        CaptureOrientation::Deg0
    );
    // Wrap-around: 360° − 65° from portrait is 270°.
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
