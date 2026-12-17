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

#[test]
fn multi_lens_sweep_monotonic_effective_focal_and_handoff_invariants() {
    let periscope = PhysicalCamera {
        camera_id: "4".to_owned(),
        focal_length_mm: 19.5,
        sensor_width_mm: 5.6,
        sensor_height_mm: 4.2,
        pixel_width: 4000,
        pixel_height: 3000,
    };
    let cameras = [ultrawide_camera(), main_camera(), tele_camera(), periscope];

    let mut prev_route: Option<LensRoute> = None;
    let mut prev_effective_focal: f32 = 0.0;

    for focal_int in 14..=135 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "small integer focal lengths 14..=135"
        )]
        let target_mm = focal_int as f32;
        let current = route(target_mm, &cameras);
        assert!(
            current.crop_factor >= NO_CROP,
            "crop_factor {} < 1.0 at {target_mm} mm",
            current.crop_factor
        );
        let effective_focal = current.equivalent_focal_mm * current.crop_factor;
        assert!(
            effective_focal + EPSILON >= prev_effective_focal,
            "effective focal decreased from {prev_effective_focal} to {effective_focal} at {target_mm} mm"
        );

        if let Some(prev) = &prev_route {
            if prev.physical_camera_id == current.physical_camera_id {
                assert!(
                    current.crop_factor >= prev.crop_factor,
                    "same-camera crop decreased from {} to {} at {target_mm} mm on camera {}",
                    prev.crop_factor,
                    current.crop_factor,
                    current.physical_camera_id
                );
            } else {
                // Switching to a longer physical camera: pre-switch handoff crop on the outer camera
                // must exceed the previous crop on that outer camera, and the new inner camera must
                // start near 1.0x.
                assert!(
                    current.equivalent_focal_mm > prev.equivalent_focal_mm,
                    "expected longer physical camera at {target_mm} mm"
                );
                let handoff_crop_on_outer = target_mm / prev.equivalent_focal_mm;
                assert!(
                    handoff_crop_on_outer > prev.crop_factor,
                    "outer handoff crop {handoff_crop_on_outer} must exceed previous crop {}",
                    prev.crop_factor
                );
                assert!(
                    current.crop_factor <= 1.06,
                    "inner camera should start near 1.0x at handoff ({target_mm} mm), got {}",
                    current.crop_factor
                );
            }
        }

        prev_effective_focal = effective_focal;
        prev_route = Some(current);
    }
}

/// Equivalent focal of the main test camera (6.9 mm on a 9.8 × 7.4 mm sensor).
fn main_equivalent() -> f32 {
    main_camera().equivalent_focal_mm()
}

/// Focal framed by a planned stop.
fn framed_focal(stop: &LensRoute) -> f32 {
    stop.equivalent_focal_mm * stop.crop_factor
}

#[test]
fn focal_stops_are_native_cameras_plus_2x_crops_that_do_not_collide() {
    let cameras = [tele_camera(), ultrawide_camera(), main_camera()];
    let stops = plan_focal_stops(&cameras).expect("valid cameras");
    let summary: Vec<(String, f32)> = stops
        .iter()
        .map(|s| (s.physical_camera_id.clone(), s.crop_factor))
        .collect();
    // Ultra-wide 2× (~27 mm) collides with the ~24 mm main and is dropped; main 2× (~48 mm)
    // sits well below the ~77 mm tele; the longest camera always offers its 2× crop.
    assert_eq!(
        summary,
        vec![
            (ULTRAWIDE_ID.to_owned(), NO_CROP),
            (MAIN_ID.to_owned(), NO_CROP),
            (MAIN_ID.to_owned(), CROP_STOP_FACTOR),
            (TELE_ID.to_owned(), NO_CROP),
            (TELE_ID.to_owned(), CROP_STOP_FACTOR),
        ]
    );
    for pair in stops.windows(2) {
        assert!(framed_focal(&pair[0]) < framed_focal(&pair[1]));
    }
    let main_2x = &stops[2];
    assert_close(framed_focal(main_2x), main_equivalent() * CROP_STOP_FACTOR);
    assert_close(
        main_2x.effective_megapixels,
        MAIN_MEGAPIXELS / (CROP_STOP_FACTOR * CROP_STOP_FACTOR),
    );
}

#[test]
fn crop_stop_is_kept_only_when_clearly_shorter_than_the_next_camera() {
    // A ~44 mm "2×" module sits within 15 % of the main camera's ~48 mm 2× crop, so the main
    // camera's crop is dropped in favour of the real optics.
    let near_2x_tele = PhysicalCamera {
        camera_id: "5".to_owned(),
        focal_length_mm: 12.6,
        ..main_camera()
    };
    let stops = plan_focal_stops(&[main_camera(), near_2x_tele]).expect("valid");
    let main_crops = stops
        .iter()
        .filter(|s| s.physical_camera_id == MAIN_ID && s.crop_factor > NO_CROP)
        .count();
    assert_eq!(main_crops, 0);
    assert_eq!(stops.len(), 3, "main native, tele native, tele 2×");
}

#[test]
fn single_camera_device_gets_native_and_2x_stops() {
    let stops = plan_focal_stops(&[main_camera()]).expect("valid camera");
    assert_eq!(stops.len(), 2);
    assert_close(stops[0].crop_factor, NO_CROP);
    assert_close(stops[1].crop_factor, CROP_STOP_FACTOR);
    assert_close(framed_focal(&stops[0]), main_equivalent());
    assert_eq!(plan_focal_stops(&[]).expect("empty").len(), 0);
}

#[test]
fn duplicate_focal_modules_collapse_to_the_highest_resolution_one() {
    let low_res_twin = PhysicalCamera {
        camera_id: "9".to_owned(),
        pixel_width: 2000,
        pixel_height: 1500,
        ..main_camera()
    };
    let stops = plan_focal_stops(&[low_res_twin, main_camera()]).expect("valid");
    assert!(stops.iter().all(|s| s.physical_camera_id == MAIN_ID));
    assert_eq!(stops.len(), 2);
}

#[test]
fn focal_stops_reject_invalid_optics() {
    let broken = PhysicalCamera {
        sensor_width_mm: 0.0,
        ..main_camera()
    };
    let err = plan_focal_stops(&[broken]).expect_err("invalid optics");
    assert_eq!(err.kind, CaptureErrorKind::InvalidInput);
}

#[test]
fn sensor_and_fov_equivalent_focal_helpers_round_trip() {
    let equiv = equivalent_focal_from_sensor_mm(6.9, 9.8, 7.4);
    let recovered = focal_length_from_equivalent_mm(equiv, 9.8, 7.4);
    assert!((recovered - 6.9).abs() < 1e-6);
    assert!(
        (equivalent_focal_from_sensor_mm(-1.0, 9.8, 7.4) - DEFAULT_EQUIVALENT_FOCAL_MM).abs()
            < 1e-6
    );
    // 73.74 degrees horizontal FOV on 36mm full-frame width is 24.0mm focal length.
    let fov_24mm = 2.0 * (18.0_f64 / 24.0_f64).atan().to_degrees();
    assert!((equivalent_focal_from_horizontal_fov_deg(fov_24mm) - 24.0).abs() < 0.11);
    assert!(equivalent_focal_from_horizontal_fov_deg(0.0).abs() < 1e-6);
}
