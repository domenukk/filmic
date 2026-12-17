use super::*;
use crate::scopes::{SyntheticScenePreset, generate_synthetic_rgb_frame};

fn base_request(mode: AfTrackingMode, width: u32, height: u32) -> AfTrackingRequest {
    AfTrackingRequest {
        mode,
        width,
        height,
        hardware_faces: Vec::new(),
        has_anchor_point: false,
        anchor_x_norm: 0.5,
        anchor_y_norm: 0.5,
        has_previous_track: false,
        prev_center_x_norm: 0.5,
        prev_center_y_norm: 0.5,
        prev_width_norm: DEFAULT_OBJECT_BOX_NORM,
        prev_height_norm: DEFAULT_OBJECT_BOX_NORM,
    }
}

#[test]
fn off_mode_returns_inactive_update() {
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::GoldenHourPortrait,
        64,
        48,
        200,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let req = base_request(AfTrackingMode::Off, 64, 48);
    let out = evaluate_af_subject_tracking(&rgb, &req);
    assert_eq!(out.mode, AfTrackingMode::Off);
    assert_eq!(out.subject_kind, TrackedSubjectKind::None);
    assert!(!out.tracking_locked);
}

#[test]
fn face_priority_selects_and_smooths_hardware_faces() {
    let mut req = base_request(AfTrackingMode::FacePriority, 64, 48);
    req.hardware_faces = vec![
        HardwareFaceRect {
            center_x_norm: 0.15,
            center_y_norm: 0.20,
            width_norm: 0.12,
            height_norm: 0.14,
            confidence: 0.65,
        },
        HardwareFaceRect {
            center_x_norm: 0.52,
            center_y_norm: 0.44,
            width_norm: 0.28,
            height_norm: 0.34,
            confidence: 0.92,
        },
    ];
    let first = evaluate_af_subject_tracking(&[], &req);
    assert!(first.tracking_locked);
    assert_eq!(first.subject_kind, TrackedSubjectKind::Face);
    assert!((first.center_x_norm - 0.52).abs() < 1e-4);
    assert!((first.center_y_norm - 0.44).abs() < 1e-4);
    assert!((first.estimated_distance_m - 1.0).abs() < 0.15);

    // Move primary face slightly and verify EMA smoothing
    req.has_previous_track = true;
    req.prev_center_x_norm = first.center_x_norm;
    req.prev_center_y_norm = first.center_y_norm;
    req.prev_width_norm = first.width_norm;
    req.prev_height_norm = first.height_norm;
    req.hardware_faces[1].center_x_norm = 0.62;
    let second = evaluate_af_subject_tracking(&[], &req);
    assert!(second.center_x_norm > 0.52 && second.center_x_norm < 0.62);
}

#[test]
fn face_priority_detects_golden_hour_portrait_from_rgb_when_no_hardware_faces() {
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::GoldenHourPortrait,
        96,
        72,
        200,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let req = base_request(AfTrackingMode::FacePriority, 96, 72);
    let out = evaluate_af_subject_tracking(&rgb, &req);
    assert!(out.tracking_locked);
    assert_eq!(out.subject_kind, TrackedSubjectKind::Face);
    assert!(out.center_x_norm > 0.25 && out.center_x_norm < 0.75);
    assert!(
        out.center_y_norm > 0.20 && out.center_y_norm < 0.49,
        "portrait face focus should lock on upper-half eye line (< 0.49), got {}",
        out.center_y_norm
    );
    assert!(out.confidence >= MIN_RGB_FACE_CONFIDENCE);

    let bmp = crate::scopes::encode_rgb_to_bmp(&rgb, 96, 72);
    let bmp_out = evaluate_af_subject_tracking(&bmp, &req);
    assert!(bmp_out.tracking_locked);
    assert_eq!(bmp_out.subject_kind, TrackedSubjectKind::Face);
    assert!((bmp_out.center_x_norm - out.center_x_norm).abs() < 1e-4);
    assert!((bmp_out.center_y_norm - out.center_y_norm).abs() < 1e-4);

    // Portrait 480x640 Calibration Bench at ISO 64 (Chrome 64 default) and ISO 100 must lock onto
    // the upper-center face (< 0.49) rather than drifting into the warm sunset horizon backdrop.
    for iso in [64_u32, 100_u32] {
        let bench_portrait_rgb = generate_synthetic_rgb_frame(
            SyntheticScenePreset::GoldenHourPortrait,
            480,
            640,
            iso,
            1.0 / 125.0,
            1.2,
            0.0,
        );
        let bench_bmp = crate::scopes::encode_rgb_to_bmp(&bench_portrait_rgb, 480, 640);
        let mut bench_req = base_request(AfTrackingMode::Off, 480, 640);
        let bench_out = evaluate_af_subject_tracking(&bench_bmp, &bench_req);
        assert!(
            bench_out.center_y_norm < 0.49,
            "expected upper-half portrait face center_y_norm < 0.49 at ISO {iso}, got {}",
            bench_out.center_y_norm
        );
        bench_req.has_previous_track = true;
        bench_req.prev_center_x_norm = bench_out.center_x_norm;
        bench_req.prev_center_y_norm = bench_out.center_y_norm;
        let bench_second = evaluate_af_subject_tracking(&bench_bmp, &bench_req);
        assert!(
            bench_second.center_y_norm < 0.49,
            "expected multi-frame portrait face center_y_norm < 0.49 at ISO {iso}, got {}",
            bench_second.center_y_norm
        );
    }

    // Macbeth ColorCheckerStudio has peripheral warm patches around a cold chart center and must
    // not synthesize a phantom face in FacePriority or shift smart default focus off (0.5, 0.5).
    let studio_rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        96,
        72,
        100,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let studio_face_out = evaluate_af_subject_tracking(&studio_rgb, &req);
    assert!(!studio_face_out.tracking_locked);
    assert_eq!(studio_face_out.subject_kind, TrackedSubjectKind::None);
    assert!((studio_face_out.center_x_norm - 0.5).abs() < 1e-5);
    assert!((studio_face_out.center_y_norm - 0.5).abs() < 1e-5);
}

#[test]
fn object_tracking_locks_onto_tapped_subject_and_follows_shift() {
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::NeonNightStreet,
        96,
        72,
        400,
        1.0 / 60.0,
        1.2,
        0.0,
    );
    let mut req = base_request(AfTrackingMode::ObjectTracking, 96, 72);
    req.has_anchor_point = true;
    req.anchor_x_norm = 0.35;
    req.anchor_y_norm = 0.42;

    let out = evaluate_af_subject_tracking(&rgb, &req);
    assert!(out.tracking_locked);
    assert_eq!(out.subject_kind, TrackedSubjectKind::Object);
    assert!((out.center_x_norm - 0.35).abs() < 0.15);
    assert!((out.center_y_norm - 0.42).abs() < 0.15);
    assert!(out.estimated_distance_m >= MIN_TRACKED_FOCUS_DISTANCE_M);
}

#[test]
fn face_and_object_mode_falls_back_to_object_when_no_face_present() {
    // Cool monochrome/blue frame with zero warm skin chromaticity
    let mut rgb = vec![0u8; 64 * 48 * 3];
    for py in 0..48 {
        for px in 0..64 {
            let idx = (py * 64 + px) * 3;
            let in_box = (20..36).contains(&px) && (16..32).contains(&py);
            rgb[idx] = if in_box { 40 } else { 10 };
            rgb[idx + 1] = if in_box { 180 } else { 20 };
            rgb[idx + 2] = if in_box { 240 } else { 35 };
        }
    }
    let mut req = base_request(AfTrackingMode::FaceAndObject, 64, 48);
    req.has_anchor_point = true;
    req.anchor_x_norm = 0.44;
    req.anchor_y_norm = 0.50;

    let out = evaluate_af_subject_tracking(&rgb, &req);
    assert!(out.tracking_locked);
    assert_eq!(out.subject_kind, TrackedSubjectKind::Object);
}

#[test]
fn smart_default_focus_picks_up_faces_or_centers_on_middle_when_no_anchor_point() {
    let mut hw_face_req = base_request(AfTrackingMode::Off, 96, 72);
    hw_face_req.hardware_faces = vec![HardwareFaceRect {
        center_x_norm: 0.64,
        center_y_norm: 0.38,
        width_norm: 0.28,
        height_norm: 0.34,
        confidence: 0.90,
    }];
    let hw_out = evaluate_af_subject_tracking(&[], &hw_face_req);
    assert!(!hw_out.tracking_locked);
    assert_eq!(hw_out.mode, AfTrackingMode::Off);
    assert!((hw_out.center_x_norm - 0.64).abs() < 1e-4);
    assert!((hw_out.center_y_norm - 0.38).abs() < 1e-4);
    assert!((hw_out.estimated_distance_m - 1.0).abs() < 0.15);

    // Cool monochrome frame without faces: should default to the middle (0.5, 0.5).
    let mut cool_rgb = vec![0u8; 64 * 48 * 3];
    for py in 0..48 {
        for px in 0..64 {
            let idx = (py * 64 + px) * 3;
            let in_center = (24..40).contains(&px) && (18..30).contains(&py);
            cool_rgb[idx] = if in_center { 30 } else { 12 };
            cool_rgb[idx + 1] = if in_center { 150 } else { 24 };
            cool_rgb[idx + 2] = if in_center { 220 } else { 40 };
        }
    }
    let center_req = base_request(AfTrackingMode::Off, 64, 48);
    let center_out = evaluate_af_subject_tracking(&cool_rgb, &center_req);
    assert!(!center_out.tracking_locked);
    assert!((center_out.center_x_norm - 0.5).abs() < 1e-5);
    assert!((center_out.center_y_norm - 0.5).abs() < 1e-5);
    assert!(center_out.confidence >= 0.50);
    assert!((center_out.estimated_distance_m - DEFAULT_NEUTRAL_FOCUS_DISTANCE_M).abs() < 1e-5);

    for scene in [
        SyntheticScenePreset::ColorCheckerStudio,
        SyntheticScenePreset::GoldenHourPortrait,
        SyntheticScenePreset::NeonNightStreet,
        SyntheticScenePreset::HighContrastArchitecture,
        SyntheticScenePreset::MonochromeStillLife,
    ] {
        let rgb = generate_synthetic_rgb_frame(scene, 96, 72, 100, 1.0 / 125.0, 1.2, 0.0);
        let req = base_request(AfTrackingMode::Off, 96, 72);
        let out = evaluate_af_subject_tracking(&rgb, &req);
        assert!(
            (out.estimated_distance_m - DEFAULT_NEUTRAL_FOCUS_DISTANCE_M).abs() < 1e-5,
            "smart default focus should preserve sharp 1.2m subject distance on {scene:?}, got {}",
            out.estimated_distance_m
        );
    }
}

#[test]
fn gpu_and_cpu_af_saliency_grids_match_within_tolerance() {
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::GoldenHourPortrait,
        96,
        72,
        200,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    let mut req = base_request(AfTrackingMode::FaceAndObject, 96, 72);
    req.has_anchor_point = true;
    req.anchor_x_norm = 0.48;
    req.anchor_y_norm = 0.44;

    let cpu_grid = cpu_evaluate_af_saliency_grid(&rgb, &req);
    if let Ok((pipeline, _)) = crate::pipeline::grading::get_or_init_compute_pipeline() {
        let (ref_pt, anchor_pt) = saliency::resolve_object_search_ref_and_anchor(&req);
        let gpu_grid = pipeline
            .gpu_evaluate_af_saliency_grid(&rgb, req.width, req.height, ref_pt, anchor_pt)
            .expect("GPU AF saliency grid evaluation should succeed");
        for (i, (cpu_cell, gpu_cell)) in cpu_grid
            .face_cells
            .iter()
            .zip(gpu_grid.face_cells.iter())
            .enumerate()
        {
            assert!(
                (cpu_cell[0] - gpu_cell[0]).abs() < 1e-3,
                "face score mismatch at cell {i}: cpu={} gpu={}",
                cpu_cell[0],
                gpu_cell[0]
            );
            assert!(
                (cpu_cell[1] - gpu_cell[1]).abs() < 1e-3,
                "face edge mismatch at cell {i}: cpu={} gpu={}",
                cpu_cell[1],
                gpu_cell[1]
            );
        }
        for (i, (cpu_cell, gpu_cell)) in cpu_grid
            .object_cells
            .iter()
            .zip(gpu_grid.object_cells.iter())
            .enumerate()
        {
            assert!(
                (cpu_cell[0] - gpu_cell[0]).abs() < 1e-3,
                "object weight mismatch at cell {i}: cpu={} gpu={}",
                cpu_cell[0],
                gpu_cell[0]
            );
            assert!(
                (cpu_cell[1] - gpu_cell[1]).abs() < 1e-3,
                "object edge mismatch at cell {i}: cpu={} gpu={}",
                cpu_cell[1],
                gpu_cell[1]
            );
        }
    }
}

#[test]
fn tapping_small_foreground_object_locks_on_foreground_and_ignores_larger_background() {
    // Construct a 128x96 scene with a large textured background (and a background portrait face
    // at (0.68, 0.36)) plus a small high-contrast cyan foreground object at (0.22, 0.72) (~5% of frame).
    let w = 128_u32;
    let h = 96_u32;
    let mut rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::GoldenHourPortrait,
        w,
        h,
        200,
        1.0 / 125.0,
        1.2,
        0.0,
    );
    // Paint a small sharp cyan foreground object spanning x in [25..31] (0.195..0.242), y in [66..72] (0.687..0.750).
    for py in 66..=72_usize {
        for px in 25..=31_usize {
            let idx = (py * w as usize + px) * 3;
            rgb[idx] = 20;
            rgb[idx + 1] = 235;
            rgb[idx + 2] = 250;
        }
    }

    for mode in [
        AfTrackingMode::ObjectTracking,
        AfTrackingMode::FaceAndObject,
        AfTrackingMode::FacePriority,
    ] {
        let mut req = base_request(mode, w, h);
        req.has_anchor_point = true;
        req.anchor_x_norm = 0.22;
        req.anchor_y_norm = 0.72;
        req.hardware_faces = vec![HardwareFaceRect {
            center_x_norm: 0.68,
            center_y_norm: 0.36,
            width_norm: 0.32,
            height_norm: 0.38,
            confidence: 0.96,
        }];

        let out = evaluate_af_subject_tracking(&rgb, &req);
        assert!(out.tracking_locked, "expected tracking lock in {mode:?}");
        assert_eq!(
            out.subject_kind,
            TrackedSubjectKind::Object,
            "tapping a small foreground object away from a background face must lock onto the object in {mode:?}"
        );
        assert!(
            (out.center_x_norm - 0.22).abs() < 0.04,
            "expected small foreground object center_x near 0.22 in {mode:?}, got {}",
            out.center_x_norm
        );
        assert!(
            (out.center_y_norm - 0.72).abs() < 0.04,
            "expected small foreground object center_y near 0.72 in {mode:?}, got {}",
            out.center_y_norm
        );
        assert!(
            (out.estimated_distance_m - DEFAULT_NEUTRAL_FOCUS_DISTANCE_M).abs() < 1e-4,
            "tapped small foreground object must keep foreground focus distance (1.2m), got {} in {mode:?}",
            out.estimated_distance_m
        );
    }

    // Conversely, tapping a low-contrast background sky corner at (0.08, 0.10) must estimate
    // background depth (> 2.0m) rather than unconditionally returning 1.2m.
    let mut bg_req = base_request(AfTrackingMode::ObjectTracking, w, h);
    bg_req.has_anchor_point = true;
    bg_req.anchor_x_norm = 0.08;
    bg_req.anchor_y_norm = 0.10;
    let bg_out = evaluate_af_subject_tracking(&rgb, &bg_req);
    assert!(
        bg_out.estimated_distance_m >= 2.4,
        "tapping a low-contrast background sky corner must estimate midground/background depth (>= 2.4m), got {}",
        bg_out.estimated_distance_m
    );
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "synthetic test frame coordinates in 160x120 fit in usize and u8"
)]
fn render_subject_and_creeping_distractor(
    width: u32,
    height: u32,
    subject_center: (f32, f32),
    subject_scale: f32,
    distractor_x_norm: f32,
    occlude_subject: bool,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let mut rgb = vec![0_u8; w * h * 3];
    let sub_half_w = 0.08 * subject_scale;
    let sub_half_h = 0.10 * subject_scale;

    for py in 0..h {
        let ny = (py as f32 + 0.5) / h as f32;
        for px in 0..w {
            let nx = (px as f32 + 0.5) / w as f32;
            let idx = (py * w + px) * 3;
            // Subtle background gradient + creeping background distractor bar.
            let in_distractor = (nx - distractor_x_norm).abs() <= 0.09 && (ny - 0.50).abs() <= 0.18;
            if in_distractor {
                let stripe = if (px / 3 + py / 3) % 2 == 0 { 195 } else { 75 };
                rgb[idx] = stripe;
                rgb[idx + 1] = 145;
                rgb[idx + 2] = 60;
            } else {
                rgb[idx] = 28 + ((nx * 24.0) as u8);
                rgb[idx + 1] = 34 + ((ny * 20.0) as u8);
                rgb[idx + 2] = 44;
            }

            if !occlude_subject
                && (nx - subject_center.0).abs() <= sub_half_w
                && (ny - subject_center.1).abs() <= sub_half_h
            {
                let u = (nx - subject_center.0) / sub_half_w;
                let v = (ny - subject_center.1) / sub_half_h;
                // Distinct asymmetric bullseye/crosshair texture on locked foreground subject.
                let ring = u.hypot(v);
                if ring < 0.38 {
                    rgb[idx] = 25;
                    rgb[idx + 1] = 235;
                    rgb[idx + 2] = 245;
                } else if u > 0.0 {
                    rgb[idx] = 240;
                    rgb[idx + 1] = 55;
                    rgb[idx + 2] = 195;
                } else {
                    rgb[idx] = 45;
                    rgb[idx + 1] = 195;
                    rgb[idx + 2] = 95;
                }
            }
        }
    }
    rgb
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "frame index 0..60 fits losslessly in f32"
)]
fn latched_template_prevents_gradual_drift_over_fifty_frames() {
    const W: u32 = 160;
    const H: u32 = 120;
    const TRUE_SUBJECT: (f32, f32) = (0.46, 0.50);
    const TOTAL_FRAMES: usize = 52;

    let mut tracker = AfSubjectTracker::new();
    let frame0 = render_subject_and_creeping_distractor(W, H, TRUE_SUBJECT, 1.0, 0.15, false);
    let lock = tracker.lock_subject(
        &frame0,
        W,
        H,
        AfTrackingMode::ObjectTracking,
        TRUE_SUBJECT,
        (0.18, 0.22),
    );
    assert!(lock.tracking_locked);
    let initial_aspect = lock.width_norm / lock.height_norm;

    // Sweep a high-contrast background distractor slowly right behind and past the stationary
    // locked subject across 52 consecutive frames: without `initial_template` latching, EMA
    // template adaptation would absorb the distractor and get dragged away toward x = 0.80.
    for frame_idx in 1..=TOTAL_FRAMES {
        let distractor_x = 0.15 + 0.65 * (frame_idx as f32 / TOTAL_FRAMES as f32);
        let frame =
            render_subject_and_creeping_distractor(W, H, TRUE_SUBJECT, 1.0, distractor_x, false);
        let out = tracker.update_frame(&frame, W, H);
        assert!(
            out.tracking_locked,
            "tracker must stay locked on frame {frame_idx}"
        );
        assert!(
            (out.center_x_norm - TRUE_SUBJECT.0).abs() <= 0.025
                && (out.center_y_norm - TRUE_SUBJECT.1).abs() <= 0.025,
            "latched template drifted off subject at frame {frame_idx}: got ({:.4}, {:.4}), expected {:?}",
            out.center_x_norm,
            out.center_y_norm,
            TRUE_SUBJECT
        );
        let aspect = out.width_norm / out.height_norm;
        assert!(
            (aspect - initial_aspect).abs() <= initial_aspect * 0.06,
            "aspect ratio drifted at frame {frame_idx}: {aspect} vs {initial_aspect}"
        );
    }
}

#[test]
fn schmitt_hysteresis_and_grace_frames_prevent_single_frame_noise_dropouts() {
    const W: u32 = 160;
    const H: u32 = 120;
    const SUBJECT: (f32, f32) = (0.50, 0.48);

    const { assert!(ACQUIRE_NCC_THRESHOLD > RELEASE_NCC_THRESHOLD) };
    let mut tracker = AfSubjectTracker::new();
    let clean_frame = render_subject_and_creeping_distractor(W, H, SUBJECT, 1.0, 0.12, false);
    let occluded_frame = render_subject_and_creeping_distractor(W, H, SUBJECT, 1.0, 0.12, true);

    let locked = tracker.lock_subject(
        &clean_frame,
        W,
        H,
        AfTrackingMode::ObjectTracking,
        SUBJECT,
        (0.18, 0.22),
    );
    assert!(locked.tracking_locked);

    // Inject 2 consecutive occluded/noise frames (<= LOST_GRACE_FRAMES = 4): lock MUST hold!
    let grace1 = tracker.update_frame(&occluded_frame, W, H);
    let grace2 = tracker.update_frame(&occluded_frame, W, H);
    assert!(
        grace1.tracking_locked && grace2.tracking_locked,
        "Schmitt grace window must prevent 1-2 frame noise drop-outs"
    );
    assert!((grace2.center_x_norm - locked.center_x_norm).abs() <= f32::EPSILON);
    assert!((grace2.center_y_norm - locked.center_y_norm).abs() <= f32::EPSILON);

    // Clean frame resets the grace counter to 0.
    let recovered = tracker.update_frame(&clean_frame, W, H);
    assert!(recovered.tracking_locked);
    assert_eq!(tracker.lost_grace_frames(), 0);

    // Sustained occlusion exceeding LOST_GRACE_FRAMES cleanly drops lock.
    for _ in 0..=LOST_GRACE_FRAMES {
        let _step = tracker.update_frame(&occluded_frame, W, H);
    }
    let dropped = tracker.update_frame(&occluded_frame, W, H);
    assert!(
        !dropped.tracking_locked,
        "sustained occlusion past LOST_GRACE_FRAMES must release lock"
    );

    // Re-presenting the subject above ACQUIRE_NCC_THRESHOLD cleanly re-acquires lock.
    let reacquired = tracker.update_frame(&clean_frame, W, H);
    assert!(
        reacquired.tracking_locked,
        "subject above ACQUIRE_NCC_THRESHOLD must re-lock cleanly"
    );
}

#[test]
fn deadband_suppresses_micro_jitter_on_stationary_subjects() {
    const W: u32 = 160;
    const H: u32 = 120;
    const BASE_POS: (f32, f32) = (0.50, 0.50);

    let mut tracker = AfSubjectTracker::new();
    let frame0 = render_subject_and_creeping_distractor(W, H, BASE_POS, 1.0, 0.12, false);
    let initial = tracker.lock_subject(
        &frame0,
        W,
        H,
        AfTrackingMode::ObjectTracking,
        BASE_POS,
        (0.18, 0.22),
    );
    assert!(initial.tracking_locked);

    // Apply +-0.004 normalized sub-deadband camera tremor (< AF_SPATIAL_DEADBAND_NORM = 0.010)
    // and +-2% scale noise across 30 frames: published AF metering box must emit ZERO jitter!
    for i in 0..30_usize {
        let sign = if i % 2 == 0 { 1.0_f32 } else { -1.0_f32 };
        let jittered_pos = (BASE_POS.0 + sign * 0.004, BASE_POS.1 - sign * 0.004);
        let jittered_scale = 1.0 + sign * 0.02;
        let frame =
            render_subject_and_creeping_distractor(W, H, jittered_pos, jittered_scale, 0.12, false);
        let out = tracker.update_frame(&frame, W, H);
        assert!(out.tracking_locked);
        assert!(
            (out.center_x_norm - initial.center_x_norm).abs() <= f32::EPSILON
                && (out.center_y_norm - initial.center_y_norm).abs() <= f32::EPSILON,
            "deadband must suppress sub-0.010 spatial micro-jitter at frame {i}: got ({}, {}) vs ({}, {})",
            out.center_x_norm,
            out.center_y_norm,
            initial.center_x_norm,
            initial.center_y_norm
        );
        assert!(
            (out.width_norm - initial.width_norm).abs() <= f32::EPSILON
                && (out.height_norm - initial.height_norm).abs() <= f32::EPSILON,
            "deadband must suppress micro-size jitter at frame {i}"
        );
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "synthetic cache-collision test coordinates fit losslessly in f32"
)]
fn render_colliding_stream_frame(
    width: u32,
    height: u32,
    subject_center: (f32, f32),
    distractor_center: Option<(f32, f32)>,
    occlude_subject: bool,
) -> Vec<u8> {
    const BG_RGB: [u8; 3] = [36, 42, 48];
    const SUB_HALF_W: f32 = 0.08;
    const SUB_HALF_H: f32 = 0.10;
    const DIST_RADIUS: f32 = 0.034;

    let w = width as usize;
    let h = height as usize;
    let mut rgb = vec![0_u8; w * h * 3];
    for py in 0..h {
        let ny = (py as f32 + 0.5) / h as f32;
        for px in 0..w {
            let nx = (px as f32 + 0.5) / w as f32;
            let idx = (py * w + px) * 3;
            rgb[idx..idx + 3].copy_from_slice(&BG_RGB);

            if let Some((dist_x, dist_y)) = distractor_center
                && (nx - dist_x).hypot(ny - dist_y) <= DIST_RADIUS
            {
                // Low-frequency solid red-amber disc: orthogonal at every shift to the subject's
                // high-frequency cyan/blue spatial grating (`NCC < RELEASE`), while producing a
                // >35x saliency peak when an evicted/overwritten tracker re-seeds near `anchor`.
                rgb[idx..idx + 3].copy_from_slice(&[225, 65, 15]);
            }

            if !occlude_subject
                && (nx - subject_center.0).abs() <= SUB_HALF_W
                && (ny - subject_center.1).abs() <= SUB_HALF_H
            {
                let stripe = ((px / 2) % 2 == 0) ^ ((py / 3) % 2 == 0);
                let px_rgb = if stripe {
                    [15, 245, 250]
                } else {
                    [20, 45, 215]
                };
                rgb[idx..idx + 3].copy_from_slice(&px_rgb);
            }
        }
    }
    rgb
}

fn sync_prev_track(req: &mut AfTrackingRequest, out: &AfTrackingUpdate) {
    req.has_previous_track = true;
    req.prev_center_x_norm = out.center_x_norm;
    req.prev_center_y_norm = out.center_y_norm;
    req.prev_width_norm = out.width_norm;
    req.prev_height_norm = out.height_norm;
}

const COLLIDING_STREAM_COUNT: usize = STREAM_TRACKER_WAYS_PER_SET + 1;
const COLLIDING_BASE_W: u32 = 160;
const COLLIDING_BASE_H: u32 = 120;
const COLLIDING_SUBJECT_SHIFT_X: f32 = 0.080;
const COLLIDING_ANCHORS: [(f32, f32); COLLIDING_STREAM_COUNT] = [
    (0.28, 0.34),
    (0.30, 0.40),
    (0.28, 0.48),
    (0.30, 0.56),
    (0.28, 0.62),
];

fn build_colliding_stream_requests() -> [AfTrackingRequest; COLLIDING_STREAM_COUNT] {
    let mut reqs: [AfTrackingRequest; COLLIDING_STREAM_COUNT] = std::array::from_fn(|idx| {
        let mut req = base_request(
            AfTrackingMode::ObjectTracking,
            COLLIDING_BASE_W,
            COLLIDING_BASE_H,
        );
        req.has_anchor_point = true;
        req.anchor_x_norm = COLLIDING_ANCHORS[idx].0;
        req.anchor_y_norm = COLLIDING_ANCHORS[idx].1;
        req
    });
    let target_set = StreamSessionKey::from_request(&reqs[0]).set_index();
    let mut chosen_keys = vec![StreamSessionKey::from_request(&reqs[0])];
    let mut next_candidate_w = 144_u32;
    for req in reqs.iter_mut().skip(1) {
        while next_candidate_w <= 512 {
            let candidate_w = next_candidate_w;
            next_candidate_w += 2;
            req.width = candidate_w;
            let key = StreamSessionKey::from_request(req);
            if key.set_index() == target_set && !chosen_keys.contains(&key) {
                chosen_keys.push(key);
                break;
            }
        }
    }
    assert_eq!(
        chosen_keys.len(),
        COLLIDING_STREAM_COUNT,
        "must discover 5 distinct StreamSessionKeys colliding in cache set {target_set}"
    );
    reqs
}

fn assert_fifth_key_lru_eviction_and_grace_expiry(
    cache: &StreamTrackerCache,
    reqs: &mut [AfTrackingRequest; COLLIDING_STREAM_COUNT],
    pre_occ_pos: &mut [(f32, f32); COLLIDING_STREAM_COUNT],
) {
    const LRU_VICTIM: usize = 2;
    const SURVIVING_MRU: [usize; 3] = [0, 1, 3];
    const OCCLUSION_STEPS_PAST_GRACE: u32 = LOST_GRACE_FRAMES + 1;

    // Recover all 4 streams in explicit touch order `[2, 0, 1, 3]` so `stream 2` (non-zero way!)
    // becomes the unique `AtomicU64` LRU victim.
    for &i in &[LRU_VICTIM, 0, 1, 3] {
        let moved = (
            COLLIDING_ANCHORS[i].0 + COLLIDING_SUBJECT_SHIFT_X,
            COLLIDING_ANCHORS[i].1,
        );
        let vis =
            render_colliding_stream_frame(reqs[i].width, COLLIDING_BASE_H, moved, None, false);
        let out = evaluate_af_subject_tracking_in_cache(cache, &vis, &reqs[i]);
        assert!(out.tracking_locked, "stream {i} must recover lock");
        sync_prev_track(&mut reqs[i], &out);
        pre_occ_pos[i] = (out.center_x_norm, out.center_y_norm);
    }

    let fifth_idx = STREAM_TRACKER_WAYS_PER_SET;
    let fifth_init = render_colliding_stream_frame(
        reqs[fifth_idx].width,
        COLLIDING_BASE_H,
        COLLIDING_ANCHORS[fifth_idx],
        None,
        false,
    );
    let fifth_out = evaluate_af_subject_tracking_in_cache(cache, &fifth_init, &reqs[fifth_idx]);
    assert!(fifth_out.tracking_locked, "5th colliding stream must lock");

    for occ_step in 1..=OCCLUSION_STEPS_PAST_GRACE {
        for &mru_i in &SURVIVING_MRU {
            let moved = (
                COLLIDING_ANCHORS[mru_i].0 + COLLIDING_SUBJECT_SHIFT_X,
                COLLIDING_ANCHORS[mru_i].1,
            );
            let occ_frame = render_colliding_stream_frame(
                reqs[mru_i].width,
                COLLIDING_BASE_H,
                moved,
                Some(COLLIDING_ANCHORS[mru_i]),
                true,
            );
            let out = evaluate_af_subject_tracking_in_cache(cache, &occ_frame, &reqs[mru_i]);
            if occ_step <= LOST_GRACE_FRAMES {
                assert!(
                    out.tracking_locked
                        && (out.center_x_norm - pre_occ_pos[mru_i].0).abs() <= f32::EPSILON,
                    "MRU stream {mru_i} must survive 5th-key eviction and hold pos at step {occ_step}"
                );
            } else {
                assert!(
                    !out.tracking_locked && out.subject_kind == TrackedSubjectKind::None,
                    "preserved MRU stream {mru_i} must release lock after LOST_GRACE_FRAMES"
                );
            }
            sync_prev_track(&mut reqs[mru_i], &out);
        }

        let victim_moved = (
            COLLIDING_ANCHORS[LRU_VICTIM].0 + COLLIDING_SUBJECT_SHIFT_X,
            COLLIDING_ANCHORS[LRU_VICTIM].1,
        );
        let victim_occ = render_colliding_stream_frame(
            reqs[LRU_VICTIM].width,
            COLLIDING_BASE_H,
            victim_moved,
            Some(COLLIDING_ANCHORS[LRU_VICTIM]),
            true,
        );
        let victim_out =
            evaluate_af_subject_tracking_in_cache(cache, &victim_occ, &reqs[LRU_VICTIM]);
        if occ_step == 1 {
            assert!(
                victim_out.tracking_locked
                    && (victim_out.center_x_norm - COLLIDING_ANCHORS[LRU_VICTIM].0).abs() <= 0.035
                    && (pre_occ_pos[LRU_VICTIM].0 - victim_out.center_x_norm) >= 0.035,
                "evicted LRU stream {LRU_VICTIM} must re-seed onto distractor near anchor"
            );
        } else if occ_step == OCCLUSION_STEPS_PAST_GRACE {
            assert!(
                victim_out.tracking_locked,
                "evicted LRU stream {LRU_VICTIM} re-latched on visible distractor and must stay locked"
            );
        }
        sync_prev_track(&mut reqs[LRU_VICTIM], &victim_out);
    }
}

#[test]
#[expect(
    clippy::cast_precision_loss,
    reason = "bounded 1..=8 motion step indices fit losslessly in f32"
)]
fn colliding_stream_sessions_in_same_cache_set_preserve_independent_trackers() {
    const MOVE_STEPS: usize = 8;
    const SETTLE_STEPS: usize = 4;

    static ISOLATED_CACHE: StreamTrackerCache = const_stream_tracker_cache!();
    let cache = &ISOLATED_CACHE;
    let mut reqs = build_colliding_stream_requests();
    for i in 0..STREAM_TRACKER_WAYS_PER_SET {
        let init_frame = render_colliding_stream_frame(
            reqs[i].width,
            COLLIDING_BASE_H,
            COLLIDING_ANCHORS[i],
            None,
            false,
        );
        let init_out = evaluate_af_subject_tracking_in_cache(cache, &init_frame, &reqs[i]);
        assert!(init_out.tracking_locked, "stream {i} must lock initially");
        sync_prev_track(&mut reqs[i], &init_out);
    }

    let mut pre_occ_pos = [(0.0_f32, 0.0_f32); COLLIDING_STREAM_COUNT];
    for step in 1..=(MOVE_STEPS + SETTLE_STEPS) {
        let frac = (step.min(MOVE_STEPS) as f32) / (MOVE_STEPS as f32);
        for i in 0..STREAM_TRACKER_WAYS_PER_SET {
            let moved = (
                COLLIDING_ANCHORS[i].0 + COLLIDING_SUBJECT_SHIFT_X * frac,
                COLLIDING_ANCHORS[i].1,
            );
            let frame =
                render_colliding_stream_frame(reqs[i].width, COLLIDING_BASE_H, moved, None, false);
            let out = evaluate_af_subject_tracking_in_cache(cache, &frame, &reqs[i]);
            assert!(
                out.tracking_locked,
                "4-way colliding stream {i} must stay locked while moving at step {step}"
            );
            sync_prev_track(&mut reqs[i], &out);
            pre_occ_pos[i] = (out.center_x_norm, out.center_y_norm);
        }
    }
    for i in 0..STREAM_TRACKER_WAYS_PER_SET {
        let moved_delta = pre_occ_pos[i].0 - COLLIDING_ANCHORS[i].0;
        assert!(
            (0.055..OBJECT_SEARCH_RADIUS_NORM).contains(&moved_delta),
            "stream {i} must move away from anchor while keeping anchor inside OBJECT_SEARCH_RADIUS_NORM: delta={moved_delta}"
        );
    }

    for grace_step in 1..=LOST_GRACE_FRAMES {
        for i in 0..STREAM_TRACKER_WAYS_PER_SET {
            let moved = (
                COLLIDING_ANCHORS[i].0 + COLLIDING_SUBJECT_SHIFT_X,
                COLLIDING_ANCHORS[i].1,
            );
            let occ_frame = render_colliding_stream_frame(
                reqs[i].width,
                COLLIDING_BASE_H,
                moved,
                Some(COLLIDING_ANCHORS[i]),
                true,
            );
            let out = evaluate_af_subject_tracking_in_cache(cache, &occ_frame, &reqs[i]);
            assert!(
                out.tracking_locked,
                "stream {i} must hold lock during grace step {grace_step}/{LOST_GRACE_FRAMES}"
            );
            assert!(
                (out.center_x_norm - pre_occ_pos[i].0).abs() <= f32::EPSILON,
                "stream {i} way was overwritten at grace step {grace_step}: jumped from {} to {} toward distractor {}",
                pre_occ_pos[i].0,
                out.center_x_norm,
                COLLIDING_ANCHORS[i].0
            );
            sync_prev_track(&mut reqs[i], &out);
        }
    }

    assert_fifth_key_lru_eviction_and_grace_expiry(cache, &mut reqs, &mut pre_occ_pos);
}
