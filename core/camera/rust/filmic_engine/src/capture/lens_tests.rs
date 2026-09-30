use super::*;

/// Relative tolerance for floating-point focal/crop comparisons.
const EPSILON: f32 = 1e-4;
/// Wide turret pill.
const TARGET_24MM: f32 = 24.0;
/// Classic 28 mm pill.
const TARGET_28MM: f32 = 28.0;
/// Normal 50 mm pill.
const TARGET_50MM: f32 = 50.0;
/// Short tele 75 mm pill.
const TARGET_75MM: f32 = 75.0;
/// 135 mm pill.
const TARGET_135MM: f32 = 135.0;
/// Ultra-wide 14 mm pill.
const TARGET_14MM: f32 = 14.0;
/// Wider than any test camera.
const TARGET_8MM: f32 = 8.0;
/// Megapixels of the main camera.
const MAIN_MEGAPIXELS: f32 = 48.0;
/// Camera id of the main module.
const MAIN_ID: &str = "0";
/// Camera id of the ultra-wide module.
const ULTRAWIDE_ID: &str = "2";
/// Camera id of the tele module.
const TELE_ID: &str = "3";
/// Invalid targets.
const INVALID_TARGETS: [f32; 4] = [0.0, -24.0, f32::NAN, f32::INFINITY];

/// 48 MP 1/1.3" main camera (about 24 mm equivalent).
fn main_camera() -> PhysicalCamera {
    PhysicalCamera {
        camera_id: MAIN_ID.to_owned(),
        focal_length_mm: 6.9,
        sensor_width_mm: 9.8,
        sensor_height_mm: 7.4,
        pixel_width: 8000,
        pixel_height: 6000,
    }
}

/// 12 MP ultra-wide (about 13.6 mm equivalent).
fn ultrawide_camera() -> PhysicalCamera {
    PhysicalCamera {
        camera_id: ULTRAWIDE_ID.to_owned(),
        focal_length_mm: 2.2,
        sensor_width_mm: 5.6,
        sensor_height_mm: 4.2,
        pixel_width: 4000,
        pixel_height: 3000,
    }
}

/// 12 MP 3× tele (about 77 mm equivalent).
fn tele_camera() -> PhysicalCamera {
    PhysicalCamera {
        camera_id: TELE_ID.to_owned(),
        focal_length_mm: 12.5,
        sensor_width_mm: 5.6,
        sensor_height_mm: 4.2,
        pixel_width: 4000,
        pixel_height: 3000,
    }
}

fn assert_close(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() <= EPSILON * expected.abs().max(1.0),
        "{actual} != {expected}"
    );
}

fn route(target: f32, cameras: &[PhysicalCamera]) -> LensRoute {
    route_lens(target, cameras)
        .expect("valid input")
        .unwrap_or_else(|| panic!("{target} mm should be reachable"))
}

#[test]
fn main_only_phone_crops_longer_focals_and_rejects_wider_ones() {
    let main = main_camera();
    let main_equivalent = main.equivalent_focal_mm();
    let cameras = [main];
    let wide = route(TARGET_24MM, &cameras);
    assert_eq!(wide.physical_camera_id, MAIN_ID);
    assert_close(wide.crop_factor, NO_CROP);
    let normal = route(TARGET_50MM, &cameras);
    assert_close(normal.crop_factor, TARGET_50MM / main_equivalent);
    assert_close(
        normal.effective_megapixels,
        MAIN_MEGAPIXELS / (normal.crop_factor * normal.crop_factor),
    );
    assert_eq!(route_lens(TARGET_14MM, &cameras).expect("valid"), None);
}

#[test]
fn ultrawide_serves_focals_below_the_main_camera() {
    let cameras = [main_camera(), ultrawide_camera()];
    let ultra = route(TARGET_14MM, &cameras);
    assert_eq!(ultra.physical_camera_id, ULTRAWIDE_ID);
    assert_close(
        ultra.crop_factor,
        TARGET_14MM / ultrawide_camera().equivalent_focal_mm(),
    );
    assert_eq!(route(TARGET_28MM, &cameras).physical_camera_id, MAIN_ID);
    assert_eq!(route_lens(TARGET_8MM, &cameras).expect("valid"), None);
}

#[test]
fn tele_takes_over_at_and_beyond_its_focal() {
    let cameras = [main_camera(), ultrawide_camera(), tele_camera()];
    let tele_equivalent = tele_camera().equivalent_focal_mm();
    assert_eq!(route(TARGET_50MM, &cameras).physical_camera_id, MAIN_ID);
    let short_tele = route(TARGET_75MM, &cameras);
    assert_eq!(short_tele.physical_camera_id, TELE_ID);
    assert_close(short_tele.crop_factor, NO_CROP);
    assert_close(short_tele.equivalent_focal_mm, tele_equivalent);
    let long_tele = route(TARGET_135MM, &cameras);
    assert_eq!(long_tele.physical_camera_id, TELE_ID);
    assert_close(long_tele.crop_factor, TARGET_135MM / tele_equivalent);
}

#[test]
fn invalid_targets_and_cameras_are_rejected() {
    let cameras = [main_camera()];
    for target in INVALID_TARGETS {
        let err = route_lens(target, &cameras).expect_err("invalid target");
        assert_eq!(err.kind, CaptureErrorKind::InvalidInput, "{target}");
    }
    let broken = PhysicalCamera {
        focal_length_mm: 0.0,
        ..main_camera()
    };
    let err = route_lens(TARGET_50MM, &[broken]).expect_err("invalid camera");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
    assert_eq!(route_lens(TARGET_50MM, &[]).expect("valid"), None);
}
