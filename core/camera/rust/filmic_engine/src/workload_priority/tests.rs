use std::{
    sync::{Arc, Mutex as StdMutex},
    thread,
    time::{Duration, Instant},
};

use super::*;

/// Serializes tests that mutate the process-global workload priority state.
static TEST_SERIAL_LOCK: StdMutex<()> = StdMutex::new(());

#[test]
fn priority_tiers_gate_photo_and_video_development() {
    let _serial = TEST_SERIAL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reset_workload_priority_for_test();

    assert!(!is_foreground_capture_active());
    assert!(!should_pause_photo_development());
    assert!(!should_pause_video_development());
    assert!(wait_until_photo_development_allowed(0));
    assert!(wait_until_video_development_allowed(0));

    // Tier 0: video recording pauses both photo and video development.
    set_video_recording_active(true);
    assert!(is_video_recording_active());
    assert!(is_foreground_capture_active());
    assert!(should_pause_photo_development());
    assert!(should_pause_video_development());
    assert!(!wait_until_photo_development_allowed(5));
    assert!(!wait_until_video_development_allowed(5));

    set_video_recording_active(false);
    assert!(!is_video_recording_active());
    assert!(!should_pause_photo_development());
    assert!(!should_pause_video_development());

    // Tier 0: still capture also pauses both photo and video development.
    set_still_capture_active(true);
    assert!(is_still_capture_active());
    assert!(should_pause_photo_development());
    assert!(should_pause_video_development());
    set_still_capture_active(false);
    assert!(!is_still_capture_active());

    // Tier 1: photo development pauses video development, but not photo development.
    {
        let _photo_guard = PhotoDevelopmentGuard::enter();
        assert_eq!(active_photo_development_count(), 1);
        assert!(!should_pause_photo_development());
        assert!(should_pause_video_development());
        assert!(!wait_until_video_development_allowed(5));
    }
    assert_eq!(active_photo_development_count(), 0);
    assert!(!should_pause_video_development());
    assert!(wait_until_video_development_allowed(0));
}

#[test]
fn condvar_wakes_paused_photo_then_video_in_priority_order() {
    let _serial = TEST_SERIAL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reset_workload_priority_for_test();

    set_video_recording_active(true);
    let events: Arc<StdMutex<Vec<&'static str>>> = Arc::new(StdMutex::new(Vec::new()));

    let events_photo = Arc::clone(&events);
    let photo_handle = thread::spawn(move || {
        let _guard = PhotoDevelopmentGuard::enter();
        events_photo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push("photo_started");
        thread::sleep(Duration::from_millis(35));
        events_photo
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push("photo_finished");
    });

    // Give the photo thread a moment to register its `PhotoDevelopmentGuard` while waiting
    // for `video_recording_active` to end.
    thread::sleep(Duration::from_millis(15));
    assert_eq!(active_photo_development_count(), 1);

    let events_video = Arc::clone(&events);
    let video_handle = thread::spawn(move || {
        assert!(wait_until_video_development_allowed(2_000));
        events_video
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .push("video_started");
    });

    thread::sleep(Duration::from_millis(20));
    // Neither photo nor video should have started while recording is active.
    assert!(
        events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_empty()
    );

    let release_at = Instant::now();
    set_video_recording_active(false);

    photo_handle.join().expect("photo thread panicked");
    video_handle.join().expect("video thread panicked");
    let elapsed = release_at.elapsed();
    assert!(
        elapsed < Duration::from_millis(500),
        "Condvar wakeup took too long: {elapsed:?}"
    );

    let recorded = events
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    assert_eq!(
        recorded,
        vec!["photo_started", "photo_finished", "video_started"]
    );
    reset_workload_priority_for_test();
}

#[test]
fn live_viewfinder_pauses_video_development_until_it_goes_idle() {
    let _serial = TEST_SERIAL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reset_workload_priority_for_test();
    LIVE_VIEWFINDER_TRACKING_FOR_TEST.store(true, Ordering::Release);

    assert!(!is_live_viewfinder_active());
    assert!(!should_pause_video_development());

    note_live_preview_frame();
    assert!(is_live_viewfinder_active());
    assert!(should_pause_video_development());
    // The viewfinder never blocks photo development (only video clip development).
    assert!(!should_pause_photo_development());
    assert!(wait_until_photo_development_allowed(0));
    assert!(!wait_until_video_development_allowed(20));

    // Once frames stop arriving, video development resumes within the idle window.
    assert!(wait_until_video_development_allowed(3_000));
    assert!(!is_live_viewfinder_active());
    assert!(!should_pause_video_development());
    reset_workload_priority_for_test();
}

#[test]
fn live_viewfinder_tracking_is_inert_unless_enabled_in_tests() {
    let _serial = TEST_SERIAL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reset_workload_priority_for_test();
    note_live_preview_frame();
    assert!(!is_live_viewfinder_active());
    assert!(wait_until_video_development_allowed(0));
    reset_workload_priority_for_test();
}

#[test]
fn background_photo_pool_executes_on_named_bounded_worker_threads() {
    const PAR_WORK_ITEMS: usize = 64;

    let configured_threads = background_photo_pool_thread_count();
    assert!(
        (BG_PHOTO_POOL_MIN_THREADS..=BG_PHOTO_POOL_MAX_THREADS).contains(&configured_threads),
        "background_photo_pool_thread_count() = {configured_threads} outside [{BG_PHOTO_POOL_MIN_THREADS}, {BG_PHOTO_POOL_MAX_THREADS}]"
    );
    assert!(configured_threads <= BG_PHOTO_POOL_MAX_THREADS);

    #[cfg(not(target_arch = "wasm32"))]
    {
        use rayon::prelude::*;

        let ((outer_name, inner_name, active_threads, par_names), telemetry) =
            capture_background_photo_telemetry(|| {
                run_in_background_photo_pool(|| {
                    let outer = thread::current().name().unwrap_or_default().to_owned();
                    let inner = run_in_background_photo_pool(|| {
                        thread::current().name().unwrap_or_default().to_owned()
                    });
                    let pool_threads = rayon::current_num_threads();
                    let names: Vec<String> = (0..PAR_WORK_ITEMS)
                        .into_par_iter()
                        .map(|_| thread::current().name().unwrap_or_default().to_owned())
                        .collect();
                    (outer, inner, pool_threads, names)
                })
            });

        assert!(
            outer_name.starts_with(BG_PHOTO_THREAD_PREFIX),
            "expected outer worker thread starting with {BG_PHOTO_THREAD_PREFIX}, got '{outer_name}'"
        );
        assert_eq!(
            outer_name, inner_name,
            "nested run_in_background_photo_pool should re-enter on the same worker thread"
        );
        assert_eq!(active_threads, configured_threads);
        assert_eq!(par_names.len(), PAR_WORK_ITEMS);
        for worker_name in &par_names {
            assert!(
                worker_name.starts_with(BG_PHOTO_THREAD_PREFIX),
                "Rayon parallel iterator inside background pool ran on '{worker_name}'"
            );
        }
        assert_eq!(telemetry.worker_thread_names.len(), 2);
    }
}

#[test]
fn wait_for_photo_development_slot_pauses_during_still_capture_and_returns_waited_ms() {
    const SHUTTER_HOLD_MS: u64 = 35;
    const MIN_EXPECTED_WAIT_MS: u64 = 20;
    const MAX_WAKEUP_LATENCY_MS: u64 = 500;

    let _serial = TEST_SERIAL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reset_workload_priority_for_test();

    assert_eq!(wait_for_photo_development_slot(), 0);

    set_still_capture_active(true);
    let ready = Arc::new(std::sync::Barrier::new(2));
    let ready_bg = Arc::clone(&ready);
    let handle = thread::spawn(move || {
        run_in_background_photo_pool(move || {
            ready_bg.wait();
            let worker_name = thread::current().name().unwrap_or_default().to_owned();
            let waited_ms = wait_for_photo_development_slot();
            (worker_name, waited_ms)
        })
    });

    ready.wait();
    thread::sleep(Duration::from_millis(SHUTTER_HOLD_MS));
    let released_at = Instant::now();
    set_still_capture_active(false);

    let (worker_name, waited_ms) = handle.join().expect("bg photo slot waiter panicked");
    let wakeup_latency = released_at.elapsed();
    assert!(
        worker_name.starts_with(BG_PHOTO_THREAD_PREFIX),
        "expected {BG_PHOTO_THREAD_PREFIX} worker, got '{worker_name}'"
    );
    assert!(
        waited_ms >= MIN_EXPECTED_WAIT_MS,
        "expected wait_for_photo_development_slot() >= {MIN_EXPECTED_WAIT_MS} ms while shutter held, got {waited_ms} ms"
    );
    assert!(
        wakeup_latency < Duration::from_millis(MAX_WAKEUP_LATENCY_MS),
        "wakeup after still_capture_active release took {wakeup_latency:?}"
    );
    reset_workload_priority_for_test();
}

#[test]
fn live_preview_thermal_throttle_round_trips_and_skips_only_modest_clarity() {
    use crate::{FilmStockId, presets::preset_for_stock};

    const MODEST_CLARITY: f32 = 0.14;
    const STRONG_CLARITY: f32 = 0.40;
    const EPSILON: f32 = 1e-6;

    let _serial = TEST_SERIAL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reset_workload_priority_for_test();

    assert!(!is_live_preview_thermal_throttled());
    set_live_preview_thermal_throttled(true);
    assert!(is_live_preview_thermal_throttled());

    let mut modest = preset_for_stock(FilmStockId::Chrome64).recipe;
    modest.halation_amount = 0.0;
    modest.optical_mist_strength = 0.0;
    modest.clarity = MODEST_CLARITY;

    let cool = modest.for_realtime_vulkan_preview(false);
    assert!((cool.clarity - MODEST_CLARITY).abs() < EPSILON);

    let hot = modest.for_realtime_vulkan_preview(is_live_preview_thermal_throttled());
    assert!(hot.clarity.abs() < EPSILON);

    let mut negative_modest = modest.clone();
    negative_modest.clarity = -MODEST_CLARITY;
    assert!(
        negative_modest
            .for_realtime_vulkan_preview(true)
            .clarity
            .abs()
            < EPSILON
    );

    let mut strong = modest;
    strong.clarity = STRONG_CLARITY;
    let hot_strong = strong.for_realtime_vulkan_preview(true);
    assert!((hot_strong.clarity - STRONG_CLARITY).abs() < EPSILON);

    // Thermal throttling must NEVER zero strong user-dialed diffusion, flare, local tonemap, or
    // dehaze even when halation and optical mist are both off (< 0.25).
    let mut strong_optics = preset_for_stock(FilmStockId::Chrome64).recipe;
    strong_optics.halation_amount = 0.0;
    strong_optics.optical_mist_strength = 0.0;
    strong_optics.diffusion_amount = STRONG_CLARITY;
    strong_optics.flare_anamorphic_streak = STRONG_CLARITY;
    strong_optics.local_tonemap_strength = STRONG_CLARITY;
    strong_optics.dehaze_amount = STRONG_CLARITY;
    let hot_optics = strong_optics.for_realtime_vulkan_preview(true);
    assert!((hot_optics.diffusion_amount - STRONG_CLARITY).abs() < EPSILON);
    assert!((hot_optics.flare_anamorphic_streak - STRONG_CLARITY).abs() < EPSILON);
    assert!((hot_optics.local_tonemap_strength - STRONG_CLARITY).abs() < EPSILON);
    assert!((hot_optics.dehaze_amount - STRONG_CLARITY).abs() < EPSILON);

    reset_workload_priority_for_test();
    assert!(!is_live_preview_thermal_throttled());
}

#[test]
fn adaptive_live_preview_scale_steps_down_under_sustained_load_and_recovers_with_hysteresis() {
    const SLOW_FRAME_MS: f64 = 38.0;
    const FAST_FRAME_MS: f64 = 10.0;
    const EPSILON: f32 = 1e-5;

    let _serial = TEST_SERIAL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reset_workload_priority_for_test();

    assert!((live_preview_adaptive_resolution_scale() - 1.0).abs() < EPSILON);

    // Samples while still capture is active must be ignored so shutter bursts never downgrade scale.
    set_still_capture_active(true);
    for _ in 0..40 {
        record_live_preview_frame_ms(SLOW_FRAME_MS);
    }
    assert!((live_preview_adaptive_resolution_scale() - 1.0).abs() < EPSILON);
    set_still_capture_active(false);

    // Sustained slow frames during normal preview or video recording step down through the ladder.
    set_video_recording_active(true);
    for _ in 0..25 {
        record_live_preview_frame_ms(SLOW_FRAME_MS);
    }
    assert!(
        (live_preview_adaptive_resolution_scale() - LIVE_PREVIEW_ADAPTIVE_SCALE_LADDER[1]).abs()
            < EPSILON
    );

    // Continue slow frames to reach the floor (0.5).
    for _ in 0..80 {
        record_live_preview_frame_ms(SLOW_FRAME_MS);
    }
    assert!(
        (live_preview_adaptive_resolution_scale() - LIVE_PREVIEW_ADAPTIVE_SCALE_LADDER[3]).abs()
            < EPSILON
    );
    set_video_recording_active(false);

    // A short burst of fast frames must NOT immediately oscillate back up (hysteresis).
    for _ in 0..30 {
        record_live_preview_frame_ms(FAST_FRAME_MS);
    }
    assert!(
        (live_preview_adaptive_resolution_scale() - LIVE_PREVIEW_ADAPTIVE_SCALE_LADDER[3]).abs()
            < EPSILON
    );

    // Sustained fast frames climb smoothly back up one rung at a time to 1.0.
    for _ in 0..350 {
        record_live_preview_frame_ms(FAST_FRAME_MS);
    }
    assert!((live_preview_adaptive_resolution_scale() - 1.0).abs() < EPSILON);

    reset_workload_priority_for_test();
}

#[test]
fn c_abi_reset_live_preview_adaptive_scale_restores_full_scale_and_clears_streak() {
    const SLOW_FRAME_MS: f64 = 38.0;
    const STEP_DOWN_FRAMES: usize = 60;
    const EPSILON: f32 = 1e-5;

    let _serial = TEST_SERIAL_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    reset_workload_priority_for_test();

    for _ in 0..STEP_DOWN_FRAMES {
        record_live_preview_frame_ms(SLOW_FRAME_MS);
    }
    let stepped_down = crate::native_video_bridge::filmic_live_preview_adaptive_scale();
    assert!(
        stepped_down < 1.0 - EPSILON,
        "expected sustained slow frames to step down scale, got {stepped_down}"
    );

    crate::native_video_bridge::filmic_reset_live_preview_adaptive_scale();
    let after_reset = crate::native_video_bridge::filmic_live_preview_adaptive_scale();
    assert!(
        (after_reset - 1.0).abs() < EPSILON,
        "expected reset to restore 1.0 scale, got {after_reset}"
    );

    // A single slow frame after reset must not immediately re-drop scale (EWMA/streak cleared).
    record_live_preview_frame_ms(SLOW_FRAME_MS);
    let after_one_slow = crate::native_video_bridge::filmic_live_preview_adaptive_scale();
    assert!(
        (after_one_slow - 1.0).abs() < EPSILON,
        "expected cleared streak after reset, got {after_one_slow}"
    );

    reset_workload_priority_for_test();
}
