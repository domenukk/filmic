use super::*;

/// 12 MP 4:3 sensor width.
const SENSOR_W: u32 = 4000;
/// 12 MP 4:3 sensor height.
const SENSOR_H: u32 = 3000;
/// Standard portrait viewport width.
const VIEWPORT_W: f32 = 1080.0;
/// Standard 9:16 portrait viewport height.
const VIEWPORT_H_16X9: f32 = 1920.0;
/// Exact 3:4 portrait viewport height matching a 90°-mounted 4:3 sensor.
const VIEWPORT_H_4X3: f32 = 1440.0;
/// Default AF/AE region half-size (5% of sensor).
const DEFAULT_HALF_SIZE: f32 = 0.05;
/// Typical back-camera sensor mount on phones.
const BACK_MOUNT_DEG: i32 = 90;
/// Typical front-camera sensor mount on phones.
const FRONT_MOUNT_DEG: i32 = 270;
/// Zero-rotation desktop/web sensor mount.
const ZERO_MOUNT_DEG: i32 = 0;
/// No digital zoom.
const CROP_1X: f32 = 1.0;
/// 2× digital zoom.
const CROP_2X: f32 = 2.0;
/// Floating-point comparison tolerance.
const EPSILON: f32 = 1e-4;

fn base_transform() -> ViewTransform {
    ViewTransform {
        viewport_width: VIEWPORT_W,
        viewport_height: VIEWPORT_H_4X3,
        sensor_width: SENSOR_W,
        sensor_height: SENSOR_H,
        fit: PreviewFit::Contain,
        crop_factor: CROP_1X,
        aspect: AspectFrame::Native,
        sensor_orientation_degrees: ZERO_MOUNT_DEG,
        lens_facing: LensFacing::Back,
        capture_orientation: CaptureOrientation::Deg0,
        region_half_size_norm: DEFAULT_HALF_SIZE,
    }
}

#[test]
fn center_tap_maps_to_sensor_center_across_all_orientations_and_facings() {
    let center = ViewPoint {
        x_norm: 0.5,
        y_norm: 0.5,
    };
    for facing in [LensFacing::Back, LensFacing::Front, LensFacing::External] {
        for mount in [0, 90, 180, 270] {
            for capture_orientation in CaptureOrientation::ALL {
                for fit in [PreviewFit::Cover, PreviewFit::Contain] {
                    let transform = ViewTransform {
                        viewport_width: VIEWPORT_W,
                        viewport_height: VIEWPORT_H_16X9,
                        fit,
                        crop_factor: CROP_2X,
                        aspect: AspectFrame::Ratio3x2,
                        sensor_orientation_degrees: mount,
                        lens_facing: facing,
                        capture_orientation,
                        ..base_transform()
                    };
                    let region =
                        map_view_point_to_sensor(center, &transform).expect("valid center tap");
                    assert!((region.norm_x - 0.5).abs() < EPSILON);
                    assert!((region.norm_y - 0.5).abs() < EPSILON);
                    assert_eq!(region.center_x, SENSOR_W / 2);
                    assert_eq!(region.center_y, SENSOR_H / 2);
                    assert_eq!(region.left, 1800);
                    assert_eq!(region.right, 2200);
                    assert_eq!(region.top, 1350);
                    assert_eq!(region.bottom, 1650);
                }
            }
        }
    }
}

#[test]
fn cover_versus_contain_maps_off_center_tap_accurately() {
    // 4:3 upright image (3000×4000) in a 9:16 portrait viewport (1080×1920):
    // - In Cover: height scales by 1920/4000 = 0.48 -> scaled width = 1440.
    //   The 1080 viewport sees the central 1080/1440 = 0.75 of the horizontal width [0.125, 0.875].
    //   So x_norm = 0.0 (left viewport edge) maps to u_crop = 0.125.
    // - In Contain: width scales by 1080/3000 = 0.36 -> scaled height = 1440.
    //   The 1920 viewport has top/bottom letterbox bars of (1920-1440)/2 = 240 px (0.125 each).
    //   So y_norm = 0.125 maps to the top edge of the image (v_crop = 0.0), and x_norm = 0.25 maps to u_crop = 0.25.
    let cover_tx = ViewTransform {
        viewport_width: VIEWPORT_W,
        viewport_height: VIEWPORT_H_16X9,
        sensor_width: 3000,
        sensor_height: 4000,
        fit: PreviewFit::Cover,
        ..base_transform()
    };
    let left_edge_cover = map_view_point_to_sensor(
        ViewPoint {
            x_norm: 0.0,
            y_norm: 0.5,
        },
        &cover_tx,
    )
    .expect("cover left edge");
    assert!((left_edge_cover.norm_x - 0.125).abs() < EPSILON);
    assert!((left_edge_cover.norm_y - 0.5).abs() < EPSILON);
    assert_eq!(left_edge_cover.center_x, 375);

    let contain_tx = ViewTransform {
        fit: PreviewFit::Contain,
        ..cover_tx
    };
    let quarter_contain = map_view_point_to_sensor(
        ViewPoint {
            x_norm: 0.25,
            y_norm: 0.125,
        },
        &contain_tx,
    )
    .expect("contain top-quarter");
    assert!((quarter_contain.norm_x - 0.25).abs() < EPSILON);
    assert!(quarter_contain.norm_y.abs() < EPSILON);
    assert_eq!(quarter_contain.center_x, 750);
    assert_eq!(quarter_contain.top, 0);
}

#[test]
fn lens_crop_factor_and_aspect_frame_constrain_sensor_mapping() {
    // 2x digital crop on a 4000×3000 sensor (0° mount) restricts display_crop to central 2000×1500
    // (x in [1000, 3000], y in [750, 2250]).
    // A tap at (0.25, 0.75) inside that 2x crop lands at:
    // x = 1000 + 0.25 * 2000 = 1500 (norm_x = 0.375)
    // y = 750 + 0.75 * 1500 = 1875 (norm_y = 0.625)
    let zoomed_tx = ViewTransform {
        viewport_width: 2000.0,
        viewport_height: 1500.0,
        crop_factor: CROP_2X,
        aspect: AspectFrame::Native,
        ..base_transform()
    };
    let region = map_view_point_to_sensor(
        ViewPoint {
            x_norm: 0.25,
            y_norm: 0.75,
        },
        &zoomed_tx,
    )
    .expect("2x crop tap");
    assert!((region.norm_x - 0.375).abs() < EPSILON);
    assert!((region.norm_y - 0.625).abs() < EPSILON);
    assert_eq!(region.center_x, 1500);
    assert_eq!(region.center_y, 1875);

    // 1:1 square aspect on 4000×3000 crops to 3000×3000 at x=500..3500, y=0..3000.
    // A tap at x_norm = 0.0 in a square viewport lands at x = 500 (norm_x = 0.125).
    let square_tx = ViewTransform {
        viewport_width: 1000.0,
        viewport_height: 1000.0,
        crop_factor: CROP_1X,
        aspect: AspectFrame::Ratio1x1,
        ..base_transform()
    };
    let square_left = map_view_point_to_sensor(
        ViewPoint {
            x_norm: 0.0,
            y_norm: 0.5,
        },
        &square_tx,
    )
    .expect("1:1 left edge");
    assert!((square_left.norm_x - 0.125).abs() < EPSILON);
    assert_eq!(square_left.center_x, 500);
}

#[test]
fn all_four_capture_orientations_and_front_mirroring_map_correctly() {
    // Back camera with 90° mount on 4000×3000 sensor:
    // - Deg0 (portrait): total_turns = 90° CW (RightTop), display = 3000×4000.
    //   Tap at (du = 0.2, dv = 0.3) -> sensor (su = dv = 0.3, sv = 1 - du = 0.8).
    // - Deg90: total_turns = 180° CW (BottomRight), display = 4000×3000.
    //   Tap at (du = 0.2, dv = 0.3) -> sensor (su = 1 - du = 0.8, sv = 1 - dv = 0.7).
    // - Deg180: total_turns = 270° CW (LeftBottom), display = 3000×4000.
    //   Tap at (du = 0.2, dv = 0.3) -> sensor (su = 1 - dv = 0.7, sv = du = 0.2).
    // - Deg270: total_turns = 0° (TopLeft), display = 4000×3000.
    //   Tap at (du = 0.2, dv = 0.3) -> sensor (su = 0.2, sv = 0.3).
    let tap = ViewPoint {
        x_norm: 0.2,
        y_norm: 0.3,
    };
    let expected_back = [
        (
            CaptureOrientation::Deg0,
            (3000.0, 4000.0),
            (0.3_f32, 0.8_f32),
        ),
        (
            CaptureOrientation::Deg90,
            (4000.0, 3000.0),
            (0.8_f32, 0.7_f32),
        ),
        (
            CaptureOrientation::Deg180,
            (3000.0, 4000.0),
            (0.7_f32, 0.2_f32),
        ),
        (
            CaptureOrientation::Deg270,
            (4000.0, 3000.0),
            (0.2_f32, 0.3_f32),
        ),
    ];
    for (capture_orientation, (vp_w, vp_h), (want_u, want_v)) in expected_back {
        let tx = ViewTransform {
            viewport_width: vp_w,
            viewport_height: vp_h,
            sensor_orientation_degrees: BACK_MOUNT_DEG,
            lens_facing: LensFacing::Back,
            capture_orientation,
            ..base_transform()
        };
        let got = map_view_point_to_sensor(tap, &tx).expect("back orientation");
        assert!(
            (got.norm_x - want_u).abs() < EPSILON && (got.norm_y - want_v).abs() < EPSILON,
            "{capture_orientation:?}: got ({}, {}), want ({want_u}, {want_v})",
            got.norm_x,
            got.norm_y
        );
    }

    // Front camera horizontal mirroring check:
    // With 0° mount at Deg0, tapping x_norm = 0.2 on Front camera mirrors horizontally to norm_x = 0.8,
    // whereas Back camera maps to norm_x = 0.2.
    let back_0 = map_view_point_to_sensor(
        tap,
        &ViewTransform {
            viewport_width: 4000.0,
            viewport_height: 3000.0,
            sensor_orientation_degrees: ZERO_MOUNT_DEG,
            lens_facing: LensFacing::Back,
            ..base_transform()
        },
    )
    .expect("back 0");
    let front_0 = map_view_point_to_sensor(
        tap,
        &ViewTransform {
            viewport_width: 4000.0,
            viewport_height: 3000.0,
            sensor_orientation_degrees: ZERO_MOUNT_DEG,
            lens_facing: LensFacing::Front,
            ..base_transform()
        },
    )
    .expect("front 0");
    assert!((back_0.norm_x - 0.2).abs() < EPSILON);
    assert!((front_0.norm_x - 0.8).abs() < EPSILON);
    assert!((back_0.norm_y - front_0.norm_y).abs() < EPSILON);

    // Front camera with standard 270° phone mount at Deg0:
    // base_orientation = LeftBottom (270° CW), then TopRight = RightBottom.
    // Tap at (du = 0.2, dv = 0.3) -> sensor (su = 1 - dv = 0.7, sv = 1 - du = 0.8).
    let front_270 = map_view_point_to_sensor(
        tap,
        &ViewTransform {
            viewport_width: 3000.0,
            viewport_height: 4000.0,
            sensor_orientation_degrees: FRONT_MOUNT_DEG,
            lens_facing: LensFacing::Front,
            capture_orientation: CaptureOrientation::Deg0,
            ..base_transform()
        },
    )
    .expect("front 270");
    assert!((front_270.norm_x - 0.7).abs() < EPSILON);
    assert!((front_270.norm_y - 0.8).abs() < EPSILON);
}

#[test]
fn out_of_bounds_points_clamp_to_active_array_and_invalid_inputs_error() {
    let tx = ViewTransform {
        viewport_width: 4000.0,
        viewport_height: 3000.0,
        ..base_transform()
    };
    let top_left_oob = map_view_point_to_sensor(
        ViewPoint {
            x_norm: -0.4,
            y_norm: -0.2,
        },
        &tx,
    )
    .expect("clamped negative point");
    assert_eq!(top_left_oob.left, 0);
    assert_eq!(top_left_oob.top, 0);
    assert_eq!(top_left_oob.center_x, 0);
    assert_eq!(top_left_oob.center_y, 0);
    assert!(top_left_oob.right > top_left_oob.left);
    assert!(top_left_oob.bottom > top_left_oob.top);

    let bottom_right_oob = map_view_point_to_sensor(
        ViewPoint {
            x_norm: 1.5,
            y_norm: 2.0,
        },
        &tx,
    )
    .expect("clamped >1 point");
    assert_eq!(bottom_right_oob.right, SENSOR_W);
    assert_eq!(bottom_right_oob.bottom, SENSOR_H);
    assert_eq!(bottom_right_oob.center_x, SENSOR_W);
    assert_eq!(bottom_right_oob.center_y, SENSOR_H);
    assert!(bottom_right_oob.left < bottom_right_oob.right);
    assert!(bottom_right_oob.top < bottom_right_oob.bottom);

    // Invalid inputs must return CaptureErrorKind::InvalidInput
    let nan_point = ViewPoint {
        x_norm: f32::NAN,
        y_norm: 0.5,
    };
    assert_eq!(
        map_view_point_to_sensor(nan_point, &tx).unwrap_err().kind,
        CaptureErrorKind::InvalidInput
    );
    let bad_vp = ViewTransform {
        viewport_width: 0.0,
        ..tx
    };
    assert_eq!(
        map_view_point_to_sensor(
            ViewPoint {
                x_norm: 0.5,
                y_norm: 0.5
            },
            &bad_vp
        )
        .unwrap_err()
        .kind,
        CaptureErrorKind::InvalidInput
    );
    let bad_mount = ViewTransform {
        sensor_orientation_degrees: -90,
        ..tx
    };
    assert_eq!(
        map_view_point_to_sensor(
            ViewPoint {
                x_norm: 0.5,
                y_norm: 0.5
            },
            &bad_mount
        )
        .unwrap_err()
        .kind,
        CaptureErrorKind::InvalidInput
    );
    let bad_region = ViewTransform {
        region_half_size_norm: 0.0,
        ..tx
    };
    assert_eq!(
        map_view_point_to_sensor(
            ViewPoint {
                x_norm: 0.5,
                y_norm: 0.5
            },
            &bad_region
        )
        .unwrap_err()
        .kind,
        CaptureErrorKind::InvalidInput
    );
}
