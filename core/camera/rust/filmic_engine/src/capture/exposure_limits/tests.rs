//! Unit tests for auto-exposure guardrails (`Max ISO`, `Min Shutter`, `1/f`, `Min ISO`, `Max Shutter`).

use super::*;

const STD_SENSOR_CAPS: SensorExposureCapabilities = SensorExposureCapabilities {
    min_shutter_s: 1.0 / 8000.0,
    max_shutter_s: 1.0,
    min_iso: 50,
    max_iso: 6400,
};

const HIGH_ISO_SENSOR_CAPS: SensorExposureCapabilities = SensorExposureCapabilities {
    min_shutter_s: 1.0 / 8000.0,
    max_shutter_s: 1.0,
    min_iso: 50,
    max_iso: 12_800,
};

#[test]
fn passthrough_when_no_limits_are_active() {
    let limits = AutoExposureLimits::default();
    assert!(!limits.is_active());
    let res = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 1.0 / 60.0,
            iso: 400,
            focal_length_mm: 35.0,
        },
        STD_SENSOR_CAPS,
        limits,
    );
    assert!((res.shutter_speed_s - (1.0 / 60.0)).abs() < 1e-6);
    assert_eq!(res.iso, 400);
    assert!(!res.clamped_iso);
    assert!(!res.clamped_shutter);
    assert!(res.residual_ev_offset.abs() < 0.02);
}

#[test]
fn min_shutter_timing_raises_iso_proportionally() {
    let limits = AutoExposureLimits {
        min_shutter_speed_s: 1.0 / 250.0,
        ..AutoExposureLimits::default()
    };
    let res = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 1.0 / 62.5,
            iso: 200,
            focal_length_mm: 35.0,
        },
        STD_SENSOR_CAPS,
        limits,
    );
    assert!((res.shutter_speed_s - (1.0 / 250.0)).abs() < 1e-6);
    assert_eq!(res.iso, 800);
    assert!(res.clamped_shutter);
    assert!(!res.clamped_iso);
    assert!(res.residual_ev_offset.abs() < 0.02);
}

#[test]
fn max_iso_ceiling_lengthens_shutter_when_min_shutter_is_unset() {
    let limits = AutoExposureLimits {
        max_iso: 800,
        ..AutoExposureLimits::default()
    };
    let res = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 1.0 / 100.0,
            iso: 3200,
            focal_length_mm: 35.0,
        },
        HIGH_ISO_SENSOR_CAPS,
        limits,
    );
    assert_eq!(res.iso, 800);
    assert!((res.shutter_speed_s - 0.04).abs() < 1e-6);
    assert!(res.clamped_iso);
    assert!(res.residual_ev_offset.abs() < 0.02);
}

#[test]
fn simultaneous_max_iso_and_min_shutter_respects_both_hard_bounds() {
    let limits = AutoExposureLimits {
        max_iso: 1600,
        min_shutter_speed_s: 1.0 / 125.0,
        ..AutoExposureLimits::default()
    };
    let res = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 1.0 / 15.0,
            iso: 6400,
            focal_length_mm: 50.0,
        },
        HIGH_ISO_SENSOR_CAPS,
        limits,
    );
    assert_eq!(res.iso, 1600);
    assert!((res.shutter_speed_s - (1.0 / 125.0)).abs() < 1e-6);
    assert!(res.clamped_iso);
    assert!(res.clamped_shutter);
    assert!(res.residual_ev_offset < -4.5);
}

#[test]
fn reciprocal_focal_min_shutter_tracks_active_lens_focal_length() {
    let limits = AutoExposureLimits {
        reciprocal_focal_min_shutter: true,
        ..AutoExposureLimits::default()
    };
    let res_85mm = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 1.0 / 30.0,
            iso: 200,
            focal_length_mm: 85.0,
        },
        STD_SENSOR_CAPS,
        limits,
    );
    assert!((res_85mm.shutter_speed_s - (1.0 / 85.0)).abs() < 1e-6);
    assert!(res_85mm.iso > 500 && res_85mm.iso < 600);
    assert!(res_85mm.clamped_shutter);
}

#[test]
fn min_iso_and_max_shutter_clamp_bright_sunlight_properly() {
    let limits = AutoExposureLimits {
        min_iso: 200,
        max_shutter_speed_s: 1.0 / 2000.0,
        ..AutoExposureLimits::default()
    };
    let res = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 1.0 / 4000.0,
            iso: 100,
            focal_length_mm: 28.0,
        },
        STD_SENSOR_CAPS,
        limits,
    );
    assert_eq!(res.iso, 200);
    assert!((res.shutter_speed_s - (1.0 / 2000.0)).abs() < 1e-6);
    assert!(res.clamped_iso);
    assert!(res.clamped_shutter);
}

#[test]
fn bench_metering_adapts_to_scene_and_limits() {
    let limits = AutoExposureLimits {
        max_iso: 800,
        min_shutter_speed_s: 1.0 / 125.0,
        ..AutoExposureLimits::default()
    };
    let night =
        metered_bench_auto_exposure(SyntheticScenePreset::NeonNightStreet, 0.0, 35.0, limits);
    assert_eq!(night.iso, 800);
    assert!((night.shutter_speed_s - (1.0 / 125.0)).abs() < 1e-6);
    assert!(night.clamped_iso);
    assert!(night.clamped_shutter);

    let sun = metered_bench_auto_exposure(
        SyntheticScenePreset::HighContrastArchitecture,
        0.0,
        35.0,
        limits,
    );
    assert!(sun.shutter_speed_s <= 1.0 / 400.0);
    assert!(sun.iso <= 800);
}

#[test]
fn iso_ceiling_recovery_hitting_sensor_max_shutter_sets_clamped_shutter() {
    let limits = AutoExposureLimits {
        max_iso: 400,
        ..AutoExposureLimits::default()
    };
    let res = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 0.5,
            iso: 3200,
            focal_length_mm: 35.0,
        },
        STD_SENSOR_CAPS,
        limits,
    );
    assert_eq!(res.iso, 400);
    assert!((res.shutter_speed_s - 1.0).abs() < 1e-6);
    assert!(res.clamped_iso);
    assert!(res.clamped_shutter);
}

#[test]
fn stabilizer_suppresses_micro_jitter_on_third_stop_photographic_scale() {
    let limits = AutoExposureLimits::default();
    let initial = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: 2330,
        raw_shutter_s: 1.0 / 59.0,
        prev_display_iso: 0,
        prev_display_shutter_s: 0.0,
        elapsed_since_iso_change_ms: 0,
        elapsed_since_shutter_change_ms: 0,
        limits,
        focal_length_mm: 35.0,
    });
    assert_eq!(initial.display_iso, 2500);
    assert!((initial.display_shutter_s - (1.0 / 60.0)).abs() < 1e-6);
    assert!(initial.iso_changed);
    assert!(initial.shutter_changed);

    let jitter_samples = [
        (2317_u32, 1.0 / 58.5),
        (2358, 1.0 / 61.2),
        (2324, 1.0 / 59.1),
        (2349, 1.0 / 60.8),
        (2319, 1.0 / 58.9),
        (2355, 1.0 / 61.5),
    ];
    let mut display_iso = initial.display_iso;
    let mut display_shutter = initial.display_shutter_s;
    for (idx, (raw_iso, raw_shutter_s)) in jitter_samples.into_iter().enumerate() {
        let elapsed_ms = u32::try_from((idx + 1) * 500).unwrap_or(u32::MAX);
        let next = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
            raw_iso,
            raw_shutter_s,
            prev_display_iso: display_iso,
            prev_display_shutter_s: display_shutter,
            elapsed_since_iso_change_ms: elapsed_ms,
            elapsed_since_shutter_change_ms: elapsed_ms,
            limits,
            focal_length_mm: 35.0,
        });
        assert_eq!(next.display_iso, 2500);
        assert!((next.display_shutter_s - (1.0 / 60.0)).abs() < 1e-6);
        assert!(!next.iso_changed);
        assert!(!next.shutter_changed);
        display_iso = next.display_iso;
        display_shutter = next.display_shutter_s;
    }
}

#[test]
fn stabilizer_enforces_hold_time_for_moderate_shifts_and_bypasses_on_fast_pan() {
    let limits = AutoExposureLimits::default();
    // Moderate shift (~0.36 EV: ISO 2500 -> 1950, shutter 1/60 -> 1/78): holds below 350 ms.
    let held = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: 1950,
        raw_shutter_s: 1.0 / 78.0,
        prev_display_iso: 2500,
        prev_display_shutter_s: 1.0 / 60.0,
        elapsed_since_iso_change_ms: AUTO_EXPOSURE_READOUT_MIN_HOLD_MS - 1,
        elapsed_since_shutter_change_ms: AUTO_EXPOSURE_READOUT_MIN_HOLD_MS - 1,
        limits,
        focal_length_mm: 35.0,
    });
    assert_eq!(held.display_iso, 2500);
    assert!((held.display_shutter_s - (1.0 / 60.0)).abs() < 1e-6);
    assert!(!held.iso_changed);
    assert!(!held.shutter_changed);

    // Same moderate shift at >= 350 ms steps cleanly to the next 1/3-stop.
    let stepped = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: 1950,
        raw_shutter_s: 1.0 / 78.0,
        prev_display_iso: 2500,
        prev_display_shutter_s: 1.0 / 60.0,
        elapsed_since_iso_change_ms: AUTO_EXPOSURE_READOUT_MIN_HOLD_MS,
        elapsed_since_shutter_change_ms: AUTO_EXPOSURE_READOUT_MIN_HOLD_MS,
        limits,
        focal_length_mm: 35.0,
    });
    assert_eq!(stepped.display_iso, 2000);
    assert!((stepped.display_shutter_s - (1.0 / 80.0)).abs() < 1e-6);
    assert!(stepped.iso_changed);
    assert!(stepped.shutter_changed);

    // Fast pan (>= 0.75 EV jump: ISO 2500 -> 400, shutter 1/60 -> 1/500) updates immediately even at 0 ms!
    let fast_pan = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: 400,
        raw_shutter_s: 1.0 / 500.0,
        prev_display_iso: 2500,
        prev_display_shutter_s: 1.0 / 60.0,
        elapsed_since_iso_change_ms: 0,
        elapsed_since_shutter_change_ms: 0,
        limits,
        focal_length_mm: 35.0,
    });
    assert_eq!(fast_pan.display_iso, 400);
    assert!((fast_pan.display_shutter_s - (1.0 / 500.0)).abs() < 1e-6);
    assert!(fast_pan.iso_changed);
    assert!(fast_pan.shutter_changed);
}

#[test]
fn stabilizer_never_rounds_past_max_iso_or_min_shutter_limits_and_clamps_stale_prev() {
    let limits = AutoExposureLimits {
        min_iso: 100,
        max_iso: 1600,
        min_shutter_speed_s: 1.0 / 60.0,
        max_shutter_speed_s: 1.0 / 2000.0,
        reciprocal_focal_min_shutter: false,
    };

    // Max ISO = 1600 must NEVER round 1590 (or 1850) up to 2000; Min Shutter = 1/60 must NEVER round 1/58 down to 1/50!
    let capped = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: 1590,
        raw_shutter_s: 1.0 / 58.0,
        prev_display_iso: 0,
        prev_display_shutter_s: 0.0,
        elapsed_since_iso_change_ms: 0,
        elapsed_since_shutter_change_ms: 0,
        limits,
        focal_length_mm: 35.0,
    });
    assert_eq!(capped.display_iso, 1600);
    assert!((capped.display_shutter_s - (1.0 / 60.0)).abs() < 1e-6);

    // Stale prev_display values violating newly enabled limits snap immediately even at elapsed = 0 ms!
    let clamped_stale = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: 1850,
        raw_shutter_s: 1.0 / 50.0,
        prev_display_iso: 2500,
        prev_display_shutter_s: 1.0 / 30.0,
        elapsed_since_iso_change_ms: 0,
        elapsed_since_shutter_change_ms: 0,
        limits,
        focal_length_mm: 35.0,
    });
    assert_eq!(clamped_stale.display_iso, 1600);
    assert!((clamped_stale.display_shutter_s - (1.0 / 60.0)).abs() < 1e-6);
    assert!(clamped_stale.iso_changed);
    assert!(clamped_stale.shutter_changed);

    // 1/f hand-holding rule at 85mm (slowest = 1/85s) excludes 1/80s and snaps to 1/100s.
    let reciprocal = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: 80,
        raw_shutter_s: 1.0 / 82.0,
        prev_display_iso: 0,
        prev_display_shutter_s: 0.0,
        elapsed_since_iso_change_ms: 0,
        elapsed_since_shutter_change_ms: 0,
        limits: AutoExposureLimits {
            min_iso: 100,
            reciprocal_focal_min_shutter: true,
            ..AutoExposureLimits::default()
        },
        focal_length_mm: 85.0,
    });
    assert_eq!(reciprocal.display_iso, 100);
    assert!((reciprocal.display_shutter_s - (1.0 / 100.0)).abs() < 1e-6);
}

#[test]
fn stabilizer_holds_midpoint_straddling_readings_within_ev_hysteresis_after_hold_window() {
    const POST_HOLD_ELAPSED_MS: u32 = 500;
    const PREV_ISO: u32 = 2500;
    const STRADDLE_ISO: u32 = 2150;
    const STEP_ISO: u32 = 2020;
    const PREV_SHUTTER_S: f64 = 1.0 / 60.0;
    const STRADDLE_SHUTTER_S: f64 = 1.0 / 70.0;
    const STEP_SHUTTER_S: f64 = 1.0 / 74.0;

    let limits = AutoExposureLimits::default();

    // Nearest 1/3-stop for ISO 2150 is 2000 (|log2(2150/2500)| ~= 0.218 EV < 0.28 EV)
    // and for shutter 1/70s is 1/80s (|log2(70/60)| ~= 0.222 EV < 0.28 EV).
    // Even after hold time elapses (500 ms >= 350 ms), Schmitt hysteresis must hold both.
    let held = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: STRADDLE_ISO,
        raw_shutter_s: STRADDLE_SHUTTER_S,
        prev_display_iso: PREV_ISO,
        prev_display_shutter_s: PREV_SHUTTER_S,
        elapsed_since_iso_change_ms: POST_HOLD_ELAPSED_MS,
        elapsed_since_shutter_change_ms: POST_HOLD_ELAPSED_MS,
        limits,
        focal_length_mm: 35.0,
    });
    assert_eq!(held.display_iso, PREV_ISO);
    assert!((held.display_shutter_s - PREV_SHUTTER_S).abs() < 1e-6);
    assert!(!held.iso_changed);
    assert!(!held.shutter_changed);

    // Once past 0.28 EV (~0.308 EV ISO, ~0.303 EV shutter) after hold time, both step cleanly.
    let stepped = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
        raw_iso: STEP_ISO,
        raw_shutter_s: STEP_SHUTTER_S,
        prev_display_iso: PREV_ISO,
        prev_display_shutter_s: PREV_SHUTTER_S,
        elapsed_since_iso_change_ms: POST_HOLD_ELAPSED_MS,
        elapsed_since_shutter_change_ms: POST_HOLD_ELAPSED_MS,
        limits,
        focal_length_mm: 35.0,
    });
    assert_eq!(stepped.display_iso, 2000);
    assert!((stepped.display_shutter_s - (1.0 / 80.0)).abs() < 1e-6);
    assert!(stepped.iso_changed);
    assert!(stepped.shutter_changed);
}

#[test]
fn stabilizer_handles_zero_negative_nan_and_infinite_inputs_without_panic() {
    let cases = [
        (0_u32, f64::NAN, f64::NAN, 0.0_f64, false, 35.0_f32),
        (0, f64::INFINITY, 0.0, f64::NAN, false, 35.0),
        (0, -1.0, -0.5, -1.0, false, 35.0),
        (
            0,
            f64::NEG_INFINITY,
            f64::NAN,
            f64::INFINITY,
            true,
            f32::NAN,
        ),
    ];

    for (raw_iso, raw_shutter_s, min_shutter_speed_s, prev_shutter_s, reciprocal, focal_mm) in cases
    {
        let out = stabilize_auto_exposure_readout(AutoExposureReadoutInput {
            raw_iso,
            raw_shutter_s,
            prev_display_iso: 0,
            prev_display_shutter_s: prev_shutter_s,
            elapsed_since_iso_change_ms: AUTO_EXPOSURE_READOUT_MIN_HOLD_MS,
            elapsed_since_shutter_change_ms: AUTO_EXPOSURE_READOUT_MIN_HOLD_MS,
            limits: AutoExposureLimits {
                min_shutter_speed_s,
                reciprocal_focal_min_shutter: reciprocal,
                ..AutoExposureLimits::default()
            },
            focal_length_mm: focal_mm,
        });
        assert!(
            out.display_iso >= ABSOLUTE_MIN_ISO && out.display_iso <= ABSOLUTE_MAX_ISO,
            "expected bounded positive ISO for raw_iso={raw_iso}, got {}",
            out.display_iso,
        );
        assert!(
            out.display_shutter_s.is_finite()
                && out.display_shutter_s >= ABSOLUTE_MIN_SHUTTER_S
                && out.display_shutter_s <= ABSOLUTE_MAX_SHUTTER_S,
            "expected finite bounded positive shutter for raw_shutter_s={raw_shutter_s}, min_shutter_speed_s={min_shutter_speed_s}, got {}",
            out.display_shutter_s,
        );
    }
}

#[test]
fn shutter_priority_and_iso_priority_lock_their_axis_while_metering_the_other() {
    let sensor = SensorExposureCapabilities {
        min_shutter_s: 1.0 / 8000.0,
        max_shutter_s: 1.0,
        min_iso: 50,
        max_iso: 6400,
    };
    let guardrails = AutoExposureLimits {
        min_iso: 100,
        max_iso: 3200,
        min_shutter_speed_s: 1.0 / 30.0,
        max_shutter_speed_s: 1.0 / 4000.0,
        reciprocal_focal_min_shutter: false,
    };

    // Shutter Priority (Tv) at 1/500s: metered 1/125s @ ISO 200 -> 1/500s @ ISO 800.
    let tv_limits = resolve_exposure_priority_limits(
        ExposureControlMode::ShutterPriority,
        1.0 / 500.0,
        200,
        guardrails,
    );
    let tv_solved = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 1.0 / 125.0,
            iso: 200,
            focal_length_mm: 35.0,
        },
        sensor,
        tv_limits,
    );
    assert!((tv_solved.shutter_speed_s - (1.0 / 500.0)).abs() < 1e-6);
    assert_eq!(tv_solved.iso, 800);
    assert!(tv_solved.residual_ev_offset.abs() < 0.02);

    // ISO Priority at ISO 400: metered 1/100s @ ISO 200 -> 1/200s @ ISO 400.
    let iso_limits = resolve_exposure_priority_limits(
        ExposureControlMode::IsoPriority,
        1.0 / 125.0,
        400,
        guardrails,
    );
    let iso_solved = solve_bounded_auto_exposure(
        MeteredExposureInput {
            shutter_s: 1.0 / 100.0,
            iso: 200,
            focal_length_mm: 35.0,
        },
        sensor,
        iso_limits,
    );
    assert_eq!(iso_solved.iso, 400);
    assert!((iso_solved.shutter_speed_s - (1.0 / 200.0)).abs() < 1e-6);
    assert!(iso_solved.residual_ev_offset.abs() < 0.02);
}
