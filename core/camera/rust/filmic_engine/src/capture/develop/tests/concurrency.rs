use super::*;
use crate::capture::exif_xmp::PhotoExifMetadata;

fn build_live_viewfinder_test_request(
    width: u32,
    height: u32,
    frame_idx: u32,
    use_bayer_raw_pipeline: bool,
) -> crate::api::LiveViewfinderFrameRequest {
    const LIVE_ISO: u32 = 200;
    const LIVE_SHUTTER_S: f32 = 1.0 / 60.0;
    const LIVE_FOCUS_M: f32 = 2.0;
    const FRAME_TIME_STEP_S: f32 = 1.0 / 30.0;

    let step_idx = f32::from(u8::try_from(frame_idx).expect("frame_idx fits u8"));
    crate::api::LiveViewfinderFrameRequest {
        scene: crate::scopes::SyntheticScenePreset::ColorCheckerStudio,
        width,
        height,
        recipe: plain_recipe(),
        stock_id: Some(FilmStockId::NostalgicSun),
        iso: LIVE_ISO,
        shutter_speed_s: LIVE_SHUTTER_S,
        focus_distance_m: LIVE_FOCUS_M,
        time_sec: step_idx * FRAME_TIME_STEP_S,
        use_bayer_raw_pipeline,
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn execute_background_photo_pipeline_for_test(
    mosaic: &RawMosaic,
    fallback_mosaic: &RawMosaic,
    plan: &FinishingPlan,
    recipe: &FilmRecipe,
    export_jpeg_quality: u8,
) -> (
    (FinishedImages, Vec<u8>, DevelopedImage),
    crate::workload_priority::BgPhotoTestTelemetry,
) {
    crate::workload_priority::capture_background_photo_telemetry(|| {
        let developed = develop_mosaic(
            mosaic,
            recipe,
            Some(FilmStockId::NostalgicSun),
            OutputGeometry::Finished(*plan),
        )
        .expect("background develop_mosaic");
        let finished = finish_developed_regrading_preview(
            developed,
            plan,
            recipe,
            Some(FilmStockId::NostalgicSun),
        )
        .expect("background finish_developed_regrading_preview");
        let exif = PhotoExifMetadata::from_recipe_and_camera(recipe, None, None);
        let jpeg = encode_finished_jpeg_with_metadata(
            &finished.output,
            export_jpeg_quality,
            &exif,
            recipe,
            Some(FilmStockId::NostalgicSun),
        )
        .expect("background encode_finished_jpeg_with_metadata");
        let fallback_dev = develop_mosaic(
            fallback_mosaic,
            &plain_recipe(),
            None,
            OutputGeometry::Stored,
        )
        .expect("background fallback develop_mosaic");
        (finished, jpeg, fallback_dev)
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn render_concurrent_live_viewfinder_burst(
    width: u32,
    height: u32,
    frame_count: u32,
) -> (
    Vec<crate::api::LiveViewfinderFrame>,
    crate::workload_priority::BgPhotoTestTelemetry,
) {
    crate::workload_priority::capture_background_photo_telemetry(|| {
        (0..frame_count)
            .map(|idx| {
                let frame = crate::api::render_live_viewfinder_frame(
                    build_live_viewfinder_test_request(width, height, idx, idx % 2 == 1),
                )
                .expect("concurrent render_live_viewfinder_frame should succeed");
                assert_eq!(frame.width, width);
                assert_eq!(frame.height, height);
                assert_ne!(frame.graded_bmp_bytes.len(), 0);
                assert_ne!(frame.ungraded_bmp_bytes.len(), 0);
                assert!(frame.processing_time_ms.is_finite() && frame.processing_time_ms >= 0.0);
                frame
            })
            .collect()
    })
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn concurrent_background_develop_mosaic_runs_on_bg_photo_pool_without_blocking_live_viewfinder() {
    const BG_SENSOR: PixelSize = PixelSize {
        width: 1_280,
        height: 960,
    };
    const FALLBACK_ODD_SENSOR: PixelSize = PixelSize {
        width: 33,
        height: 25,
    };
    const VIEWFINDER_WIDTH: u32 = 64;
    const VIEWFINDER_HEIGHT: u32 = 48;
    const LIVE_FRAME_COUNT: u32 = 8;
    const DISTORTION_FOR_TWO_STAGE: f32 = 0.04;
    const EXPORT_JPEG_QUALITY: u8 = 90;
    const MIN_EXPECTED_YIELD_CHECKPOINTS: usize = 6;

    // Warm up the live viewfinder compute pipeline once before launching concurrent threads.
    let warmup = crate::api::render_live_viewfinder_frame(build_live_viewfinder_test_request(
        VIEWFINDER_WIDTH,
        VIEWFINDER_HEIGHT,
        0,
        false,
    ))
    .expect("warmup viewfinder frame");
    assert_eq!(warmup.width, VIEWFINDER_WIDTH);
    assert_eq!(warmup.height, VIEWFINDER_HEIGHT);

    let mosaic = synthetic_mosaic(BayerCfa::Rggb, BG_SENSOR);
    let fallback_mosaic = synthetic_mosaic(BayerCfa::Bggr, FALLBACK_ODD_SENSOR);
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: NO_CROP,
            aspect: AspectFrame::Ratio4x3,
        },
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let plan = plan_finishing(BG_SENSOR, finishing).expect("bg finishing plan");
    let recipe = FilmRecipe {
        lens_distortion_amount: DISTORTION_FOR_TWO_STAGE,
        ..plain_recipe()
    };

    let start_barrier = std::sync::Arc::new(std::sync::Barrier::new(2));
    let bg_barrier = std::sync::Arc::clone(&start_barrier);
    let bg_handle = std::thread::Builder::new()
        .name("test-caller-still-develop".to_string())
        .spawn(move || {
            bg_barrier.wait();
            execute_background_photo_pipeline_for_test(
                &mosaic,
                &fallback_mosaic,
                &plan,
                &recipe,
                EXPORT_JPEG_QUALITY,
            )
        })
        .expect("spawn background develop thread");

    start_barrier.wait();
    let (live_frames, viewfinder_telemetry) = render_concurrent_live_viewfinder_burst(
        VIEWFINDER_WIDTH,
        VIEWFINDER_HEIGHT,
        LIVE_FRAME_COUNT,
    );
    assert_eq!(live_frames.len(), LIVE_FRAME_COUNT as usize);
    assert!(
        viewfinder_telemetry.worker_thread_names.is_empty(),
        "live viewfinder frames must never run on filmic-bg-photo: {:?}",
        viewfinder_telemetry.worker_thread_names
    );

    let ((finished, jpeg_bytes, fallback_dev), bg_telemetry) = bg_handle
        .join()
        .expect("background develop thread panicked");
    assert_eq!(rgb_size(&finished.output), plan.output_size);
    assert_eq!(rgb_size(&finished.preview), plan.preview_size);
    assert!(plan.preview_size.height < plan.output_size.height);
    assert_ne!(jpeg_bytes.len(), 0);
    assert_eq!(rgb_size(&fallback_dev.graded), FALLBACK_ODD_SENSOR);
    assert!(
        !bg_telemetry.worker_thread_names.is_empty(),
        "develop_mosaic must execute on filmic-bg-photo pool"
    );
    for worker_name in &bg_telemetry.worker_thread_names {
        assert!(
            worker_name.starts_with(crate::workload_priority::BG_PHOTO_THREAD_PREFIX),
            "expected worker starting with '{}', got '{worker_name}'",
            crate::workload_priority::BG_PHOTO_THREAD_PREFIX
        );
    }
    assert!(
        bg_telemetry.yield_checkpoint_hits >= MIN_EXPECTED_YIELD_CHECKPOINTS,
        "expected at least {MIN_EXPECTED_YIELD_CHECKPOINTS} inter-stage yield checkpoints, got {}",
        bg_telemetry.yield_checkpoint_hits
    );
}

#[test]
fn finished_mosaic_downsamples_preview_directly_and_supports_omit_ungraded_policy() {
    const LARGE_SENSOR: PixelSize = PixelSize {
        width: 1_440,
        height: 1_080,
    };

    let mosaic = synthetic_mosaic(BayerCfa::Rggb, LARGE_SENSOR);
    let recipe = plain_recipe();
    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: NO_CROP,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::RightTop,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };
    let plan = plan_finishing(LARGE_SENSOR, finishing).expect("finishing plan");
    assert!(plan.preview_size.height < plan.output_size.height);

    let included = develop_mosaic_with_ungraded_policy(
        &mosaic,
        &recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Finished(plan),
        UngradedPreviewPolicy::Include,
    )
    .expect("develop finished with ungraded preview");
    assert_eq!(rgb_size(&included.graded), plan.output_size);
    assert_eq!(
        rgb_size(&included.ungraded),
        plan.preview_size,
        "Finished development must materialize ungraded directly at preview_size, never full-res"
    );
    let finished_inc =
        finish_developed_regrading_preview(included, &plan, &recipe, Some(FilmStockId::Standard))
            .expect("finish included");
    assert_eq!(rgb_size(&finished_inc.output), plan.output_size);
    assert_eq!(rgb_size(&finished_inc.preview), plan.preview_size);
    assert_eq!(rgb_size(&finished_inc.ungraded_preview), plan.preview_size);

    let omitted = develop_mosaic_with_ungraded_policy(
        &mosaic,
        &recipe,
        Some(FilmStockId::Standard),
        OutputGeometry::Finished(plan),
        UngradedPreviewPolicy::Omit,
    )
    .expect("develop finished omitting ungraded preview");
    assert_eq!(rgb_size(&omitted.graded), plan.output_size);
    assert!(
        omitted.ungraded.pixels.is_empty(),
        "UngradedPreviewPolicy::Omit must skip computing/reading back any ungraded pixels"
    );
    let finished_omit =
        finish_developed_regrading_preview(omitted, &plan, &recipe, Some(FilmStockId::Standard))
            .expect("finish omitted");
    assert_eq!(rgb_size(&finished_omit.output), plan.output_size);
    assert_eq!(rgb_size(&finished_omit.preview), plan.preview_size);
    assert_eq!(finished_omit.ungraded_preview.pixels.len(), 0);
}
