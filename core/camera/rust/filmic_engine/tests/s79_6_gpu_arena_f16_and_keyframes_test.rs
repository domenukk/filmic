//! Track `S79.6b` comprehensive behavioral verification suite:
//! 1. Cross-platform `TransientGpuBufferArena` lifetime-aliased buffer reuse (`reuse_count > 0`,
//!    `0` new allocations on 2nd frame, `retain_scratch` lifecycle & ABA stream invalidation).
//! 2. Single-pass GPU-fused tiled Bayer (`process_scene_linear_bayer_tiled`) and X-Trans
//!    (`demosaic_xtrans_and_deconv_tiled`) pre-grade + grade parity (`< 1.5e-3` linear /
//!    `<= 1 LSB` sRGB8 across `>= 4` tiles) with double-buffered async tile overlap.
//! 3. Core-WGSL `pack2x16float` (`PackedHalfRgba = [u32; 2]`, `8 B/px`) 50% intermediate VRAM cut
//!    for blur + multiscale pyramid with finite `[-65504.0, 65504.0]` HDR specular clamp.
//! 4. Opt-in GPU pass timing telemetry (`TimingSource::{GpuTimestampQuery, HostStageClock}`) and
//!    `InteractiveLodMode` (`lod_interact`) scrubbing-to-full preview refinement.
//! 5. `KeyframeEasing` (`Linear`/`Step`/`EaseIn`/`EaseOut`/`Smoothstep`, `#[serde(default)]`) and
//!    compile-time-exhaustive `FilmRecipe` continuous field interpolation in `lerp_film_recipe`.

mod s79_6_test_support;

use std::mem::size_of;

use filmic_engine::{
    color_science::MultiscalePyramidConfig,
    constants::RGB_CHANNELS,
    gpu_compute_pipeline::{
        ArenaBufferKind, DEFAULT_SCRUBBING_LOD_DIVISOR, DownsampleCrop, DownsampleCropOrientSpec,
        DownsampleDims, FilmicComputePipeline, InteractiveLodMode, MAX_INTERACTIVE_LOD_DIVISOR,
        MIN_INTERACTIVE_LOD_DIVISOR, ORIENT_TOP_LEFT, SceneLinearBayerInput, TimingSource,
        packed_intermediate_bytes_for_dims, packed_intermediate_vram_report,
        plan_tiles_from_binding_limit, resolve_interactive_preview_dims,
        unpacked_intermediate_bytes_for_dims,
    },
    gpu_conversions::{
        FP16_MAX_FINITE, PACKED_HALF_RGBA_BYTES, PackedHalfRgba, RgbaPixel, f32_to_f16_finite,
        pack_f16_pair_finite, unpack_f16_pair,
    },
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::DngNoiseModel,
        raw::{
            BayerPrepareHlreconConfig, CaptureDeconvConfig, CaptureDeconvRecipeExt,
            DemosaicRcdConfig, DemosaicRcdRecipeExt, XTransCfaPattern,
        },
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
    video_pipeline::{
        KeyframeEasing, VideoFrameReframe, VideoGradeKeyframe, evaluate_video_grade_timeline,
        evaluate_video_reframe_timeline, lerp_film_recipe, lerp_film_recipe_with_easing,
        lerp_video_reframe_with_easing, parse_video_timeline_from_json, smoothstep_unit,
    },
};
use s79_6_test_support::{
    BASELINE_EV_GAIN, TEST_CAM_TO_REC2020, TEST_ISO_HIGH, TEST_ISO_STANDARD,
    active_scene_linear_recipe, assert_all_f32_fields_lerped, build_bayer_scene_cfa,
    build_distinct_recipe_pair, build_gradient_rgb8, build_hdr_rec2020_plane,
    build_xtrans_scene_cfa, max_rgb_f32_diff, max_rgb8_lsb_diff, mean_rgb8_luma,
    open_fresh_pipeline, synthetic_ca_poly,
};

const ARENA_UNTILED_W: u32 = 144;
const ARENA_UNTILED_H: u32 = 108;
const ARENA_OVERSIZED_PAD_PX: u32 = 16;
const ARENA_OVERSIZED_ALIGN_PX: u32 = 16;
const ARENA_OVERSIZED_FILL_VAL: f32 = 0.25;

const BAYER_TILED_W: u32 = 480;
const BAYER_TILED_H: u32 = 360;
const FORCED_BAYER_TILE_LIMIT_BYTES: u64 = 2 * 1024 * 1024;
const MIN_TILED_OVERLAP_COUNT: u64 = 3;
const MIN_TILES_REQUIRED: usize = 4;
const LINEAR_PARITY_MAX_DIFF: f32 = 1.5e-3;
const SRGB8_PARITY_MAX_LSB: u8 = 1;
const WARPED_LENS_DISTORTION_AMOUNT: f32 = 0.08;
const WARPED_HORIZON_ROLL_DEG: f32 = 2.5;

const XTRANS_FAST_W: u32 = 288;
const XTRANS_FAST_H: u32 = 216;
const FORCED_XTRANS_FAST_LIMIT_BYTES: u64 = 640 * 1024;
const XTRANS_VST_W: u32 = 432;
const XTRANS_VST_H: u32 = 336;
const FORCED_XTRANS_VST_LIMIT_BYTES: u64 = 2_097_152;

const VRAM_REPORT_W: u32 = 4_080;
const VRAM_REPORT_H: u32 = 3_072;
const HDR_SPIKE_W: u32 = 96;
const HDR_SPIKE_H: u32 = 72;
const EXTREME_HDR_SPIKE_LINEAR: f32 = 120_000.0;
const HDR_FLARE_STREAK_STRENGTH: f32 = 0.28;
const FP16_ROUNDTRIP_TOL: f32 = 2.0e-3;

const LOD_FRAME_W: u32 = 256;
const LOD_FRAME_H: u32 = 192;
const LOD_DIVISOR_4: u32 = 4;
const LOD_MAX_MEAN_LUMA_DRIFT_LSB: f32 = 3.0;
const LOD_FULL_4K_W: u32 = 4_000;
const LOD_FULL_4K_H: u32 = 3_000;
const LOD_MAX_EDGE_1600: u32 = 1_600;
const LOD_OUT_OF_RANGE_DIV_LOW: u32 = 0;
const LOD_OUT_OF_RANGE_DIV_HIGH: u32 = 64;

const TIMING_FRAME_W: u32 = 96;
const TIMING_FRAME_H: u32 = 72;

const EASING_TOL: f32 = 1.0e-5;
const QUARTER_T: f32 = 0.25;
const HALF_T: f32 = 0.5;
const THREE_QUARTER_T: f32 = 0.75;
const REFRAME_ZOOM_START: f32 = 1.0;
const REFRAME_ZOOM_END: f32 = 1.8;
const REFRAME_PAN_X_END: f32 = 0.6;
const REFRAME_PAN_Y_END: f32 = -0.4;

fn verify_untiled_bayer_and_xtrans_arena_reuse(pipeline: &FilmicComputePipeline) {
    let bayer_cfa = build_bayer_scene_cfa(ARENA_UNTILED_W, ARENA_UNTILED_H, BayerCfa::Rggb);
    let recipe = active_scene_linear_recipe(TEST_ISO_HIGH, false);
    let noise = Some(DngNoiseModel::from_iso(TEST_ISO_HIGH));
    let ca_poly = Some(synthetic_ca_poly());

    let f1 = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
            &bayer_cfa,
            (ARENA_UNTILED_W, ARENA_UNTILED_H),
            BayerCfa::Rggb,
            &recipe,
            noise,
            ca_poly,
        )
        .expect("untiled Bayer pre-grade frame 1");
    let alloc_f1 = pipeline.arena_alloc_count();
    let reuse_f1 = pipeline.arena_reuse_count();
    assert!(alloc_f1 > 0, "frame 1 must allocate arena buffers");
    assert!(
        pipeline.arena_retained_slot_count() > 0 && pipeline.arena_retained_bytes() > 0,
        "arena must retain returned slots below max_retained_scratch_pixels"
    );

    let f2 = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
            &bayer_cfa,
            (ARENA_UNTILED_W, ARENA_UNTILED_H),
            BayerCfa::Rggb,
            &recipe,
            noise,
            ca_poly,
        )
        .expect("untiled Bayer pre-grade frame 2");
    assert_eq!(
        pipeline.arena_alloc_count(),
        alloc_f1,
        "2nd untiled Bayer pre-grade frame must perform 0 new arena allocations"
    );
    assert!(pipeline.arena_reuse_count() > reuse_f1);
    assert!(max_rgb_f32_diff(&f1, &f2) <= 1.0e-6);

    let bayer_input = SceneLinearBayerInput {
        cfa_f32: &bayer_cfa,
        width: ARENA_UNTILED_W,
        height: ARENA_UNTILED_H,
        cfa: BayerCfa::Rggb,
        cam_to_rec2020: &TEST_CAM_TO_REC2020,
        baseline_exposure_gain: BASELINE_EV_GAIN,
    };
    let grade_recipe = active_scene_linear_recipe(TEST_ISO_STANDARD, true);
    let graded_1 = pipeline
        .process_scene_linear_bayer_with_noise(&bayer_input, &grade_recipe, None, noise)
        .expect("untiled full Bayer frame 1");
    let alloc_after_full_1 = pipeline.arena_alloc_count();
    let reuse_after_full_1 = pipeline.arena_reuse_count();
    let graded_2 = pipeline
        .process_scene_linear_bayer_with_noise(&bayer_input, &grade_recipe, None, noise)
        .expect("untiled full Bayer frame 2");
    assert_eq!(
        pipeline.arena_alloc_count(),
        alloc_after_full_1,
        "2nd untiled full Bayer frame must perform 0 new arena allocations"
    );
    assert!(pipeline.arena_reuse_count() > reuse_after_full_1);
    assert_eq!(max_rgb8_lsb_diff(&graded_1, &graded_2), 0);

    let xtrans_pattern = XTransCfaPattern::FUJIFILM_DEFAULT;
    let xtrans_cfa = build_xtrans_scene_cfa(ARENA_UNTILED_W, ARENA_UNTILED_H, xtrans_pattern);
    let xt1 = pipeline
        .demosaic_xtrans_and_deconv_scene_linear_f32(
            &xtrans_cfa,
            (ARENA_UNTILED_W, ARENA_UNTILED_H),
            xtrans_pattern,
            &recipe,
            noise,
        )
        .expect("untiled X-Trans frame 1");
    let alloc_xt1 = pipeline.arena_alloc_count();
    let reuse_xt1 = pipeline.arena_reuse_count();
    let xt2 = pipeline
        .demosaic_xtrans_and_deconv_scene_linear_f32(
            &xtrans_cfa,
            (ARENA_UNTILED_W, ARENA_UNTILED_H),
            xtrans_pattern,
            &recipe,
            noise,
        )
        .expect("untiled X-Trans frame 2");
    assert_eq!(
        pipeline.arena_alloc_count(),
        alloc_xt1,
        "2nd untiled X-Trans frame must perform 0 new arena allocations"
    );
    assert!(pipeline.arena_reuse_count() > reuse_xt1);
    assert!(max_rgb_f32_diff(&xt1, &xt2) <= 1.0e-6);
}

#[test]
fn arena_reuses_buffers_across_consecutive_untiled_bayer_and_xtrans_frames_with_zero_second_frame_allocs()
 {
    let Some((pipeline, backend)) = open_fresh_pipeline() else {
        return;
    };
    assert_eq!(pipeline.arena_alloc_count(), 0);
    assert_eq!(pipeline.arena_reuse_count(), 0);
    assert_eq!(ArenaBufferKind::F32.element_bytes(), size_of::<f32>());
    assert_eq!(
        ArenaBufferKind::PackedHalfRgba.element_bytes(),
        PACKED_HALF_RGBA_BYTES
    );
    assert_eq!(
        ArenaBufferKind::RgbaF32.element_bytes(),
        size_of::<RgbaPixel>()
    );

    verify_untiled_bayer_and_xtrans_arena_reuse(&pipeline);

    let max_retained = pipeline.max_retained_scratch_pixels();
    let oversized_side = u32::try_from(max_retained.isqrt())
        .expect("max_retained.isqrt() fits u32")
        .saturating_add(ARENA_OVERSIZED_PAD_PX)
        .next_multiple_of(ARENA_OVERSIZED_ALIGN_PX);
    let oversized_pixels = (oversized_side as usize).saturating_mul(oversized_side as usize);
    assert!(oversized_pixels > max_retained);
    let big_cfa = vec![ARENA_OVERSIZED_FILL_VAL; oversized_pixels];
    let fast_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        capture_sharpening: 0.0,
        ..FilmRecipe::default().for_raw_input()
    };
    let invalidations_before_drop;
    let bytes_while_retained;
    {
        let _guard = pipeline.retain_scratch();
        let _big1 = pipeline
            .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
                &big_cfa,
                (oversized_side, oversized_side),
                BayerCfa::Rggb,
                &fast_recipe,
                None,
                None,
            )
            .expect("oversized retained frame 1");
        let alloc_big1 = pipeline.arena_alloc_count();
        let reuse_big1 = pipeline.arena_reuse_count();
        let _big2 = pipeline
            .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
                &big_cfa,
                (oversized_side, oversized_side),
                BayerCfa::Rggb,
                &fast_recipe,
                None,
                None,
            )
            .expect("oversized retained frame 2");
        assert_eq!(pipeline.arena_alloc_count(), alloc_big1);
        assert!(pipeline.arena_reuse_count() > reuse_big1);
        bytes_while_retained = pipeline.arena_retained_bytes();
        invalidations_before_drop = pipeline.stream_invalidation_count();
    }
    assert!(
        pipeline.arena_retained_bytes() < bytes_while_retained,
        "dropping retain_scratch must trim oversized arena buffers (before={bytes_while_retained}, after={})",
        pipeline.arena_retained_bytes()
    );
    assert!(
        pipeline.stream_invalidation_count() > invalidations_before_drop,
        "trimming oversized arena buffers must invalidate pooled CommandStreams for ABA safety"
    );
    assert!(pipeline.arena_vk_heap_suballoc_count() <= pipeline.arena_alloc_count());
    eprintln!(
        "[s79.6b arena] backend={backend} max_retained={max_retained} px, allocs={}, reuses={}, vk_heap_suballocs={}",
        pipeline.arena_alloc_count(),
        pipeline.arena_reuse_count(),
        pipeline.arena_vk_heap_suballoc_count()
    );
}

#[test]
fn fused_bayer_tiled_pregrade_and_grade_matches_untiled_across_multiple_tiles() {
    let Some((pipeline, _backend)) = open_fresh_pipeline() else {
        return;
    };
    let tile_check = plan_tiles_from_binding_limit(
        BAYER_TILED_W,
        BAYER_TILED_H,
        FORCED_BAYER_TILE_LIMIT_BYTES,
        u32::try_from(filmic_engine::constants::SCENE_LINEAR_PREGRADE_TILE_HALO_PX)
            .expect("SCENE_LINEAR_PREGRADE_TILE_HALO_PX fits u32"),
    );
    assert!(
        tile_check.tiles.len() >= MIN_TILES_REQUIRED,
        "expected >= {MIN_TILES_REQUIRED} Bayer tiles, got {}",
        tile_check.tiles.len()
    );

    let cfa_f32 = build_bayer_scene_cfa(BAYER_TILED_W, BAYER_TILED_H, BayerCfa::Rggb);
    let noise = Some(DngNoiseModel::from_iso(TEST_ISO_HIGH));
    let ca_poly = Some(synthetic_ca_poly());
    let recipe = active_scene_linear_recipe(TEST_ISO_HIGH, true);

    let untiled_linear = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
            &cfa_f32,
            (BAYER_TILED_W, BAYER_TILED_H),
            BayerCfa::Rggb,
            &recipe,
            noise,
            ca_poly,
        )
        .expect("untiled Bayer linear pre-grade");
    let overlaps_before_pre = pipeline.async_tile_overlap_count();
    let tiled_linear = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_limit(
            &cfa_f32,
            (BAYER_TILED_W, BAYER_TILED_H, BayerCfa::Rggb),
            &recipe,
            noise,
            ca_poly,
            FORCED_BAYER_TILE_LIMIT_BYTES,
        )
        .expect("tiled Bayer linear pre-grade");
    let linear_diff = max_rgb_f32_diff(&untiled_linear, &tiled_linear);
    assert!(
        linear_diff < LINEAR_PARITY_MAX_DIFF,
        "Bayer tiled vs untiled linear max diff {linear_diff:.6} >= {LINEAR_PARITY_MAX_DIFF}"
    );
    assert!(
        pipeline.async_tile_overlap_count() >= overlaps_before_pre + MIN_TILED_OVERLAP_COUNT,
        "desktop tiled Bayer pre-grade must execute double-buffered async tile overlap"
    );

    let input = SceneLinearBayerInput {
        cfa_f32: &cfa_f32,
        width: BAYER_TILED_W,
        height: BAYER_TILED_H,
        cfa: BayerCfa::Rggb,
        cam_to_rec2020: &TEST_CAM_TO_REC2020,
        baseline_exposure_gain: BASELINE_EV_GAIN,
    };
    let untiled_rgb8 = pipeline
        .process_scene_linear_bayer_with_noise(&input, &recipe, None, noise)
        .expect("untiled full Bayer sRGB8");
    let fused_before = pipeline.fused_bayer_tiled_dispatch_count();
    let overlaps_before_fused = pipeline.async_tile_overlap_count();
    let fused_tiled_rgb8 = pipeline
        .process_scene_linear_bayer_with_noise_and_limit(
            &input,
            &recipe,
            None,
            noise,
            FORCED_BAYER_TILE_LIMIT_BYTES,
        )
        .expect("fused tiled full Bayer sRGB8");

    assert_eq!(
        pipeline.fused_bayer_tiled_dispatch_count(),
        fused_before + 1,
        "non-warped Bayer tiled path must run single-pass GPU fusion without full-frame rec2020_plane round-trip"
    );
    assert!(
        pipeline.async_tile_overlap_count() >= overlaps_before_fused + MIN_TILED_OVERLAP_COUNT,
        "fused tiled Bayer loop must overlap async GPU submits with host staging across >= 4 tiles"
    );
    let max_lsb = max_rgb8_lsb_diff(&untiled_rgb8, &fused_tiled_rgb8);
    assert!(
        max_lsb <= SRGB8_PARITY_MAX_LSB,
        "fused tiled Bayer sRGB8 max diff {max_lsb} LSB > {SRGB8_PARITY_MAX_LSB} LSB"
    );
    eprintln!(
        "[s79.6b bayer_fused] tiles={}, linear_diff={linear_diff:.6}, srgb8_max_lsb={max_lsb}, overlaps={}",
        tile_check.tiles.len(),
        pipeline.async_tile_overlap_count()
    );
}

#[test]
fn fused_xtrans_tiled_pregrade_matches_untiled_across_multiple_tiles() {
    let Some((pipeline, _backend)) = open_fresh_pipeline() else {
        return;
    };
    let pattern = XTransCfaPattern::FUJIFILM_DEFAULT;

    let fast_cfa = build_xtrans_scene_cfa(XTRANS_FAST_W, XTRANS_FAST_H, pattern);
    let mut fast_recipe = active_scene_linear_recipe(TEST_ISO_STANDARD, false);
    fast_recipe.denoise_luma = 0.0;
    fast_recipe.denoise_chroma = 0.0;
    let fast_noise = Some(DngNoiseModel::from_iso(TEST_ISO_STANDARD));

    let untiled_fast = pipeline
        .demosaic_xtrans_and_deconv_scene_linear_f32(
            &fast_cfa,
            (XTRANS_FAST_W, XTRANS_FAST_H),
            pattern,
            &fast_recipe,
            fast_noise,
        )
        .expect("untiled X-Trans fast");
    let fused_before = pipeline.fused_xtrans_tiled_dispatch_count();
    let overlaps_before = pipeline.async_tile_overlap_count();
    let tiled_fast = pipeline
        .demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
            &fast_cfa,
            (XTRANS_FAST_W, XTRANS_FAST_H),
            pattern,
            &fast_recipe,
            fast_noise,
            FORCED_XTRANS_FAST_LIMIT_BYTES,
        )
        .expect("fused tiled X-Trans fast");
    assert_eq!(
        pipeline.fused_xtrans_tiled_dispatch_count(),
        fused_before + 1
    );
    assert!(
        pipeline.async_tile_overlap_count() >= overlaps_before + MIN_TILED_OVERLAP_COUNT,
        "fused tiled X-Trans must overlap >= 4 tiles via double-buffered submit_async"
    );
    let fast_diff = max_rgb_f32_diff(&untiled_fast, &tiled_fast);
    assert!(
        fast_diff < LINEAR_PARITY_MAX_DIFF,
        "fused tiled X-Trans (CA + demosaic + RL) max diff {fast_diff:.6} >= {LINEAR_PARITY_MAX_DIFF}"
    );

    let alloc_before_second = pipeline.arena_alloc_count();
    let reuse_before_second = pipeline.arena_reuse_count();
    let tiled_fast_2 = pipeline
        .demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
            &fast_cfa,
            (XTRANS_FAST_W, XTRANS_FAST_H),
            pattern,
            &fast_recipe,
            fast_noise,
            FORCED_XTRANS_FAST_LIMIT_BYTES,
        )
        .expect("fused tiled X-Trans repeat");
    assert_eq!(pipeline.arena_alloc_count(), alloc_before_second);
    assert!(pipeline.arena_reuse_count() > reuse_before_second);
    assert!(max_rgb_f32_diff(&tiled_fast, &tiled_fast_2) <= 1.0e-6);

    let vst_cfa = build_xtrans_scene_cfa(XTRANS_VST_W, XTRANS_VST_H, pattern);
    let vst_recipe = active_scene_linear_recipe(TEST_ISO_HIGH, false);
    let vst_noise = Some(DngNoiseModel::from_iso(TEST_ISO_HIGH));
    let untiled_vst = pipeline
        .demosaic_xtrans_and_deconv_scene_linear_f32(
            &vst_cfa,
            (XTRANS_VST_W, XTRANS_VST_H),
            pattern,
            &vst_recipe,
            vst_noise,
        )
        .expect("untiled X-Trans VST+RL");
    let tiled_vst = pipeline
        .demosaic_xtrans_and_deconv_scene_linear_f32_with_limit(
            &vst_cfa,
            (XTRANS_VST_W, XTRANS_VST_H),
            pattern,
            &vst_recipe,
            vst_noise,
            FORCED_XTRANS_VST_LIMIT_BYTES,
        )
        .expect("fused tiled X-Trans VST+RL");
    let vst_diff = max_rgb_f32_diff(&untiled_vst, &tiled_vst);
    assert!(
        vst_diff < LINEAR_PARITY_MAX_DIFF,
        "fused tiled X-Trans (CA + demosaic + VST + RL) max diff {vst_diff:.6} >= {LINEAR_PARITY_MAX_DIFF}"
    );
    eprintln!(
        "[s79.6b xtrans_fused] fast_diff={fast_diff:.6}, vst_diff={vst_diff:.6}, fused_dispatches={}, overlaps={}",
        pipeline.fused_xtrans_tiled_dispatch_count(),
        pipeline.async_tile_overlap_count()
    );
}

#[test]
fn packed_half_rgba_layout_vram_halving_and_hdr_finite_clamp_parity() {
    assert_eq!(size_of::<PackedHalfRgba>(), PACKED_HALF_RGBA_BYTES);
    assert_eq!(size_of::<PackedHalfRgba>() * 2, size_of::<RgbaPixel>());

    let report = packed_intermediate_vram_report(VRAM_REPORT_W, VRAM_REPORT_H);
    assert!(report.blur_packed_bytes > 0 && report.pyramid_packed_bytes > 0);
    assert_eq!(report.blur_packed_bytes * 2, report.blur_unpacked_bytes);
    assert_eq!(
        report.pyramid_packed_bytes * 2,
        report.pyramid_unpacked_bytes
    );
    assert_eq!(report.total_packed_bytes * 2, report.total_unpacked_bytes);
    assert_eq!(
        packed_intermediate_bytes_for_dims(VRAM_REPORT_W, VRAM_REPORT_H) * 2,
        unpacked_intermediate_bytes_for_dims(VRAM_REPORT_W, VRAM_REPORT_H)
    );

    let normal_px: RgbaPixel = [-0.25, 0.18, 12.5, 1.0];
    let unpacked_normal = PackedHalfRgba::from_rgba_f32(normal_px).to_rgba_f32();
    for ch in 0..4 {
        assert!(
            (unpacked_normal[ch] - normal_px[ch]).abs()
                <= FP16_ROUNDTRIP_TOL * normal_px[ch].abs().max(1.0),
            "channel {ch} FP16 round-trip drift: got {}, expected {}",
            unpacked_normal[ch],
            normal_px[ch]
        );
    }
    let extreme = PackedHalfRgba::from_rgba_f32([
        EXTREME_HDR_SPIKE_LINEAR,
        -EXTREME_HDR_SPIKE_LINEAR,
        f32::INFINITY,
        f32::NAN,
    ]);
    let unpacked_extreme = extreme.to_rgba_f32();
    assert!((unpacked_extreme[0] - FP16_MAX_FINITE).abs() <= 1.0e-3);
    assert!((unpacked_extreme[1] + FP16_MAX_FINITE).abs() <= 1.0e-3);
    assert!((unpacked_extreme[2] - FP16_MAX_FINITE).abs() <= 1.0e-3);
    assert!(unpacked_extreme[3].is_finite() && unpacked_extreme[3].abs() <= 1.0e-6);
    let pair = unpack_f16_pair(pack_f16_pair_finite(f32::NEG_INFINITY, 1.0e9));
    assert!((pair[0] + FP16_MAX_FINITE).abs() <= 1.0e-3);
    assert!((pair[1] - FP16_MAX_FINITE).abs() <= 1.0e-3);
    assert_eq!(f32_to_f16_finite(f32::NAN), 0);

    let Some((pipeline, _backend)) = open_fresh_pipeline() else {
        return;
    };
    let hdr_plane = build_hdr_rec2020_plane(HDR_SPIKE_W, HDR_SPIKE_H, EXTREME_HDR_SPIKE_LINEAR);
    let mut recipe = active_scene_linear_recipe(TEST_ISO_STANDARD, true);
    recipe.flare_anamorphic_streak = HDR_FLARE_STREAK_STRENGTH;
    let pyr_cfg =
        MultiscalePyramidConfig::from_recipe(&recipe, (HDR_SPIKE_W, HDR_SPIKE_H), None, None, true);
    let pyr_out = pipeline
        .apply_multiscale_pyramid_f32(&hdr_plane, HDR_SPIKE_W, HDR_SPIKE_H, &pyr_cfg)
        .expect("multiscale pyramid with extreme >65504 HDR spike");
    assert_eq!(
        pyr_out.len(),
        (HDR_SPIKE_W as usize) * (HDR_SPIKE_H as usize)
    );
    for (idx, px) in pyr_out.iter().enumerate() {
        assert!(
            px.iter().all(|val| val.is_finite()),
            "multiscale_pyramid emitted non-finite pixel at idx={idx}: {px:?}"
        );
    }
    let graded = pipeline
        .process_scene_rec2020_plane_with_noise(
            &hdr_plane,
            HDR_SPIKE_W,
            HDR_SPIKE_H,
            &recipe,
            None,
            None,
        )
        .expect("scene Rec.2020 grading with packed half blur + pyramid on >65504 HDR spike");
    assert_eq!(
        graded.len(),
        (HDR_SPIKE_W as usize) * (HDR_SPIKE_H as usize) * RGB_CHANNELS
    );
    let mean_luma = mean_rgb8_luma(&graded);
    assert!(
        mean_luma > 20.0 && mean_luma < 250.0,
        "graded HDR spike frame must stay well-exposed and non-corrupted, mean_luma={mean_luma}"
    );
    eprintln!(
        "[s79.6b pack2x16] 12.5MP packed={} B vs unpacked={} B (-50%), hdr_spike_luma={mean_luma:.2}",
        report.total_packed_bytes, report.total_unpacked_bytes
    );
}

#[test]
fn gpu_pass_timing_telemetry_opt_in_and_honest_source() {
    let Some((pipeline, _backend)) = open_fresh_pipeline() else {
        return;
    };
    let recipe = FilmRecipe {
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        contrast: 1.15,
        saturation: 1.12,
        ..FilmRecipe::default().for_rgb_input()
    };

    assert!(!pipeline.is_gpu_pass_timings_enabled());
    let timing_rgb = build_gradient_rgb8(TIMING_FRAME_W, TIMING_FRAME_H);
    let _off_out = pipeline
        .process_rgb(&timing_rgb, TIMING_FRAME_W, TIMING_FRAME_H, &recipe, None)
        .expect("process_rgb with timing off");
    let snap_off = pipeline.last_gpu_timing_snapshot();
    assert!(snap_off.passes.is_empty() && snap_off.source.is_none());

    pipeline.set_gpu_pass_timings_enabled(true);
    assert!(pipeline.is_gpu_pass_timings_enabled());
    let _on_out = pipeline
        .process_rgb(&timing_rgb, TIMING_FRAME_W, TIMING_FRAME_H, &recipe, None)
        .expect("process_rgb with timing on");
    let snap_on = pipeline.last_gpu_timing_snapshot();
    let src = snap_on
        .source
        .expect("enabled timing telemetry must populate TimingSource");
    assert!(matches!(
        src,
        TimingSource::GpuTimestampQuery | TimingSource::HostStageClock
    ));
    assert_ne!(snap_on.passes.len(), 0);
    assert!(snap_on.total_ms.is_finite() && snap_on.total_ms >= 0.0);
    for rec in &snap_on.passes {
        assert_eq!(rec.source, src);
        assert!(rec.duration_ms.is_finite() && rec.duration_ms >= 0.0);
        assert_ne!(rec.pass_name, "");
    }
    eprintln!(
        "[s79.6b timing] source={src:?}, total_ms={:.3}, passes={}",
        snap_on.total_ms,
        snap_on.passes.len()
    );
    pipeline.set_gpu_pass_timings_enabled(false);
    assert!(!pipeline.is_gpu_pass_timings_enabled());
}

fn verify_interactive_lod_dim_resolution() {
    assert_eq!(InteractiveLodMode::Full.effective_divisor(), 1);
    assert_eq!(
        InteractiveLodMode::Scrubbing {
            divisor: LOD_OUT_OF_RANGE_DIV_LOW
        }
        .effective_divisor(),
        MIN_INTERACTIVE_LOD_DIVISOR
    );
    assert_eq!(
        InteractiveLodMode::Scrubbing {
            divisor: LOD_OUT_OF_RANGE_DIV_HIGH
        }
        .effective_divisor(),
        MAX_INTERACTIVE_LOD_DIVISOR
    );
    assert_eq!(
        resolve_interactive_preview_dims(
            (LOD_FULL_4K_W, LOD_FULL_4K_H),
            InteractiveLodMode::Full,
            0
        ),
        (LOD_FULL_4K_W, LOD_FULL_4K_H)
    );
    assert_eq!(
        resolve_interactive_preview_dims(
            (LOD_FULL_4K_W, LOD_FULL_4K_H),
            InteractiveLodMode::Scrubbing {
                divisor: DEFAULT_SCRUBBING_LOD_DIVISOR
            },
            0
        ),
        (LOD_FULL_4K_W / 2, LOD_FULL_4K_H / 2)
    );
    assert_eq!(
        resolve_interactive_preview_dims(
            (LOD_FULL_4K_W, LOD_FULL_4K_H),
            InteractiveLodMode::Scrubbing {
                divisor: LOD_DIVISOR_4
            },
            LOD_MAX_EDGE_1600
        ),
        (400, 300)
    );
    assert_eq!(
        resolve_interactive_preview_dims(
            (0, 0),
            InteractiveLodMode::Scrubbing {
                divisor: MAX_INTERACTIVE_LOD_DIVISOR
            },
            0
        ),
        (1, 1)
    );
}

#[test]
fn interactive_lod_mode_resolves_dims_and_snaps_scrubbing_to_full_preview() {
    verify_interactive_lod_dim_resolution();

    let Some((pipeline, _backend)) = open_fresh_pipeline() else {
        return;
    };
    let recipe = FilmRecipe {
        smart_awb: false,
        smart_exposure: false,
        grain_amount: 0.0,
        contrast: 1.15,
        saturation: 1.12,
        ..FilmRecipe::default().for_rgb_input()
    };
    let lod_rgb = build_gradient_rgb8(LOD_FRAME_W, LOD_FRAME_H);
    let grade_at_lod = |mode: InteractiveLodMode| -> (Vec<u8>, u32, u32) {
        let (dw, dh) = resolve_interactive_preview_dims((LOD_FRAME_W, LOD_FRAME_H), mode, 0);
        let mut out = vec![0_u8; (dw as usize) * (dh as usize) * RGB_CHANNELS];
        if (dw, dh) == (LOD_FRAME_W, LOD_FRAME_H) {
            pipeline
                .process_rgb_live_preview_into(&lod_rgb, &mut out, dw, dh, &recipe, None)
                .expect("live preview at full LOD");
        } else {
            let src_dims = DownsampleDims::new(LOD_FRAME_W, LOD_FRAME_H);
            let ds = pipeline
                .downsample_rgb8_gpu_or_cpu(
                    &lod_rgb,
                    DownsampleCropOrientSpec {
                        src: src_dims,
                        crop: DownsampleCrop::full(src_dims),
                        dst: DownsampleDims::new(dw, dh),
                        orientation_tag: ORIENT_TOP_LEFT,
                    },
                )
                .expect("LOD downsample");
            pipeline
                .process_rgb_live_preview_into(&ds, &mut out, dw, dh, &recipe, None)
                .expect("live preview at scrubbing LOD");
        }
        (out, dw, dh)
    };
    let (scrub2, sw2, sh2) = grade_at_lod(InteractiveLodMode::Scrubbing {
        divisor: DEFAULT_SCRUBBING_LOD_DIVISOR,
    });
    assert_eq!((sw2, sh2), (LOD_FRAME_W / 2, LOD_FRAME_H / 2));
    assert_eq!(scrub2.len(), (sw2 as usize) * (sh2 as usize) * RGB_CHANNELS);

    let (scrub4, sw4, sh4) = grade_at_lod(InteractiveLodMode::Scrubbing {
        divisor: LOD_DIVISOR_4,
    });
    assert_eq!((sw4, sh4), (LOD_FRAME_W / 4, LOD_FRAME_H / 4));
    assert_eq!(scrub4.len(), (sw4 as usize) * (sh4 as usize) * RGB_CHANNELS);

    let (full_out, fw, fh) = grade_at_lod(InteractiveLodMode::Full);
    assert_eq!((fw, fh), (LOD_FRAME_W, LOD_FRAME_H));
    let mut direct_live = vec![0_u8; lod_rgb.len()];
    pipeline
        .process_rgb_live_preview_into(
            &lod_rgb,
            &mut direct_live,
            LOD_FRAME_W,
            LOD_FRAME_H,
            &recipe,
            None,
        )
        .expect("direct live preview");
    assert_eq!(max_rgb8_lsb_diff(&full_out, &direct_live), 0);
    let luma_drift = (mean_rgb8_luma(&scrub2) - mean_rgb8_luma(&full_out)).abs();
    assert!(
        luma_drift <= LOD_MAX_MEAN_LUMA_DRIFT_LSB,
        "Scrubbing 2x vs Full mean luma drift {luma_drift:.2} > {LOD_MAX_MEAN_LUMA_DRIFT_LSB}"
    );
}

#[test]
fn keyframe_easing_curves_json_compat_and_exhaustive_recipe_field_lerp() {
    for easing in KeyframeEasing::ALL {
        assert!((easing.apply(0.0) - 0.0).abs() <= EASING_TOL);
        assert!((easing.apply(-1.0) - 0.0).abs() <= EASING_TOL);
        assert!((easing.apply(f32::NAN) - 0.0).abs() <= EASING_TOL);
        assert!((easing.apply(1.0) - 1.0).abs() <= EASING_TOL);
        assert!((easing.apply(2.0) - 1.0).abs() <= EASING_TOL);
    }
    let q_step = KeyframeEasing::Step.apply(QUARTER_T);
    let q_ease_in = KeyframeEasing::EaseIn.apply(QUARTER_T);
    let q_smooth = KeyframeEasing::Smoothstep.apply(QUARTER_T);
    let q_linear = KeyframeEasing::Linear.apply(QUARTER_T);
    let q_ease_out = KeyframeEasing::EaseOut.apply(QUARTER_T);
    assert!((q_step - 0.0).abs() <= EASING_TOL);
    assert!((q_ease_in - QUARTER_T.powi(3)).abs() <= EASING_TOL);
    assert!((q_smooth - smoothstep_unit(QUARTER_T)).abs() <= EASING_TOL);
    assert!((q_linear - QUARTER_T).abs() <= EASING_TOL);
    assert!((q_ease_out - (1.0 - (1.0 - QUARTER_T).powi(3))).abs() <= EASING_TOL);
    assert!(
        q_step < q_ease_in && q_ease_in < q_smooth && q_smooth < q_linear && q_linear < q_ease_out
    );

    let tq_step = KeyframeEasing::Step.apply(THREE_QUARTER_T);
    let tq_ease_in = KeyframeEasing::EaseIn.apply(THREE_QUARTER_T);
    let tq_linear = KeyframeEasing::Linear.apply(THREE_QUARTER_T);
    let tq_smooth = KeyframeEasing::Smoothstep.apply(THREE_QUARTER_T);
    let tq_ease_out = KeyframeEasing::EaseOut.apply(THREE_QUARTER_T);
    assert!(
        tq_step < tq_ease_in
            && tq_ease_in < tq_linear
            && tq_linear < tq_smooth
            && tq_smooth < tq_ease_out
    );

    let (recipe_a, recipe_b) = build_distinct_recipe_pair();
    let lin_q =
        lerp_film_recipe_with_easing(&recipe_a, &recipe_b, QUARTER_T, KeyframeEasing::Linear);
    assert_all_f32_fields_lerped(&recipe_a, &recipe_b, &lin_q, QUARTER_T);

    let smooth_q = lerp_film_recipe(&recipe_a, &recipe_b, QUARTER_T);
    assert_all_f32_fields_lerped(&recipe_a, &recipe_b, &smooth_q, smoothstep_unit(QUARTER_T));

    let ease_in_q =
        lerp_film_recipe_with_easing(&recipe_a, &recipe_b, QUARTER_T, KeyframeEasing::EaseIn);
    assert_all_f32_fields_lerped(&recipe_a, &recipe_b, &ease_in_q, q_ease_in);

    let step_mid = lerp_film_recipe_with_easing(&recipe_a, &recipe_b, HALF_T, KeyframeEasing::Step);
    assert_eq!(step_mid, recipe_a);
    let step_end = lerp_film_recipe_with_easing(&recipe_a, &recipe_b, 1.0, KeyframeEasing::Step);
    assert_eq!(step_end, recipe_b);

    let kfs_step = vec![
        VideoGradeKeyframe {
            time_fraction: 0.0,
            stock_id: Some(FilmStockId::ClassicBw),
            recipe: recipe_a.clone(),
            crop_zoom: REFRAME_ZOOM_START,
            pan_x: 0.0,
            pan_y: 0.0,
            easing: KeyframeEasing::Step,
        },
        VideoGradeKeyframe {
            time_fraction: 1.0,
            stock_id: Some(FilmStockId::Golden200),
            recipe: recipe_b,
            crop_zoom: REFRAME_ZOOM_END,
            pan_x: REFRAME_PAN_X_END,
            pan_y: REFRAME_PAN_Y_END,
            easing: KeyframeEasing::Linear,
        },
    ];
    let (step_rec_mid, step_stock_mid) =
        evaluate_video_grade_timeline(&kfs_step, HALF_T).expect("step timeline midpoint");
    assert_eq!(step_stock_mid, Some(FilmStockId::ClassicBw));
    assert!((step_rec_mid.temperature - recipe_a.temperature).abs() <= 1.0e-3);
    let step_rf_mid = evaluate_video_reframe_timeline(&kfs_step, HALF_T).expect("step reframe");
    assert!((step_rf_mid.crop_zoom - REFRAME_ZOOM_START).abs() <= 1.0e-4);

    let rf_ease_out = lerp_video_reframe_with_easing(
        VideoFrameReframe::IDENTITY,
        VideoFrameReframe {
            crop_zoom: REFRAME_ZOOM_END,
            pan_x: REFRAME_PAN_X_END,
            pan_y: REFRAME_PAN_Y_END,
        },
        QUARTER_T,
        KeyframeEasing::EaseOut,
    );
    let expected_zoom = REFRAME_ZOOM_START + (REFRAME_ZOOM_END - REFRAME_ZOOM_START) * q_ease_out;
    assert!((rf_ease_out.crop_zoom - expected_zoom).abs() <= 1.0e-4);

    let recipe_json = serde_json::to_string(&recipe_a).expect("serialize recipe_a");
    let legacy_payload = format!(
        r#"{{"video_total_frames":30,"video_grade_keyframes":[{{"time_fraction":0.0,"recipe":{recipe_json}}}]}}"#
    );
    let parsed = parse_video_timeline_from_json(&legacy_payload).expect("parse legacy timeline");
    assert_eq!(parsed.video_grade_keyframes.len(), 1);
    assert_eq!(
        parsed.video_grade_keyframes[0].easing,
        KeyframeEasing::Smoothstep
    );
}

#[test]
fn warped_bayer_tiled_falls_back_from_fusion_and_matches_untiled_parity() {
    let Some((pipeline, _backend)) = open_fresh_pipeline() else {
        return;
    };
    let cfa_f32 = build_bayer_scene_cfa(BAYER_TILED_W, BAYER_TILED_H, BayerCfa::Rggb);
    let noise = Some(DngNoiseModel::from_iso(TEST_ISO_HIGH));
    let ca_poly = Some(synthetic_ca_poly());
    let input = SceneLinearBayerInput {
        cfa_f32: &cfa_f32,
        width: BAYER_TILED_W,
        height: BAYER_TILED_H,
        cfa: BayerCfa::Rggb,
        cam_to_rec2020: &TEST_CAM_TO_REC2020,
        baseline_exposure_gain: BASELINE_EV_GAIN,
    };

    let mut lens_warped = active_scene_linear_recipe(TEST_ISO_HIGH, true);
    lens_warped.lens_distortion_amount = WARPED_LENS_DISTORTION_AMOUNT;

    let mut roll_warped = active_scene_linear_recipe(TEST_ISO_HIGH, true);
    roll_warped.horizon_roll_deg = WARPED_HORIZON_ROLL_DEG;

    for (label, recipe) in [
        ("lens_distortion", &lens_warped),
        ("horizon_roll", &roll_warped),
    ] {
        let untiled_linear = pipeline
            .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
                &cfa_f32,
                (BAYER_TILED_W, BAYER_TILED_H),
                BayerCfa::Rggb,
                recipe,
                noise,
                ca_poly,
            )
            .expect("untiled warped Bayer pre-grade");
        let tiled_linear = pipeline
            .demosaic_and_deconv_scene_linear_f32_with_limit(
                &cfa_f32,
                (BAYER_TILED_W, BAYER_TILED_H, BayerCfa::Rggb),
                recipe,
                noise,
                ca_poly,
                FORCED_BAYER_TILE_LIMIT_BYTES,
            )
            .expect("tiled warped Bayer pre-grade");
        let linear_diff = max_rgb_f32_diff(&untiled_linear, &tiled_linear);
        assert!(
            linear_diff < LINEAR_PARITY_MAX_DIFF,
            "warped ({label}) tiled vs untiled linear max diff {linear_diff:.6} >= {LINEAR_PARITY_MAX_DIFF}"
        );

        let untiled_rgb8 = pipeline
            .process_scene_linear_bayer_with_noise(&input, recipe, None, noise)
            .expect("untiled warped full Bayer sRGB8");
        let fused_before = pipeline.fused_bayer_tiled_dispatch_count();
        let tiled_rgb8 = pipeline
            .process_scene_linear_bayer_with_noise_and_limit(
                &input,
                recipe,
                None,
                noise,
                FORCED_BAYER_TILE_LIMIT_BYTES,
            )
            .expect("tiled warped fallback full Bayer sRGB8");
        assert_eq!(
            pipeline.fused_bayer_tiled_dispatch_count(),
            fused_before,
            "warped ({label}) recipe must NOT take single-pass fused Bayer tiling (can_fuse_scene_linear_bayer_tiled == false)"
        );
        let max_lsb = max_rgb8_lsb_diff(&untiled_rgb8, &tiled_rgb8);
        assert!(
            max_lsb <= SRGB8_PARITY_MAX_LSB,
            "warped ({label}) tiled fallback sRGB8 max diff {max_lsb} LSB > {SRGB8_PARITY_MAX_LSB} LSB"
        );
        eprintln!(
            "[s79.6c warped_fallback] case={label}, linear_diff={linear_diff:.6}, srgb8_max_lsb={max_lsb}, fused_dispatches={}",
            pipeline.fused_bayer_tiled_dispatch_count()
        );
    }
}

const STANDALONE_LARGE_W: u32 = 160;
const STANDALONE_LARGE_H: u32 = 120;
const STANDALONE_SMALL_W: u32 = 120;
const STANDALONE_SMALL_H: u32 = 90;
const STANDALONE_RAW12_BLACK: f32 = 64.0;
const STANDALONE_RAW12_WHITE: f32 = 4_095.0;
const STANDALONE_RAW12_CLIPPED: u16 = 4_095;
const STANDALONE_PARITY_TOL: f32 = 1.0e-6;

fn build_raw12_bayer_u16(width: u32, height: u32, with_clipped_patch: bool) -> Vec<u16> {
    let cols = width as usize;
    let rows = height as usize;
    let mut out = Vec::with_capacity(cols * rows);
    for row in 0..rows {
        for col in 0..cols {
            let in_spot = with_clipped_patch
                && col.abs_diff(cols / 2) <= 3
                && row.abs_diff(rows / 2) <= 3
                && (row % 2 == 0 && col % 2 == 0);
            let sample = if in_spot {
                STANDALONE_RAW12_CLIPPED
            } else {
                let ramp = ((col * 17 + row * 13) % 2_400) + 320;
                u16::try_from(ramp).expect("ramp value in 320..2720 fits u16")
            };
            out.push(sample);
        }
    }
    out
}

const fn make_prepare_cfg(
    width: u32,
    height: u32,
    highlight_recon: bool,
) -> BayerPrepareHlreconConfig<'static> {
    BayerPrepareHlreconConfig {
        width: width as usize,
        height: height as usize,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [STANDALONE_RAW12_BLACK; 4],
        phase_white_levels: [STANDALONE_RAW12_WHITE; 4],
        wb_gains_rgb: [1.6, 1.0, 1.4],
        kappa_rgb: [1.0, 1.0, 1.0],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon,
    }
}

fn max_f32_slice_diff(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len(), "f32 slice length mismatch");
    a.iter()
        .zip(b.iter())
        .map(|(&lhs, &rhs)| (lhs - rhs).abs())
        .fold(0.0_f32, f32::max)
}

struct StandaloneStageOutputs {
    prep_plain: Vec<f32>,
    prep_hlrecon: Vec<f32>,
    auto_ca: Vec<f32>,
    rcd: Vec<[f32; RGB_CHANNELS]>,
    deconv: Vec<[f32; RGB_CHANNELS]>,
}

fn run_all_four_standalone_raw_helpers(
    pipeline: &FilmicComputePipeline,
    width: u32,
    height: u32,
) -> StandaloneStageOutputs {
    let raw_plain = build_raw12_bayer_u16(width, height, false);
    let raw_clip = build_raw12_bayer_u16(width, height, true);
    let prep_plain = pipeline
        .prepare_and_hlrecon_bayer(&make_prepare_cfg(width, height, false), &raw_plain)
        .expect("standalone prepare_and_hlrecon_bayer plain");
    let prep_hlrecon = pipeline
        .prepare_and_hlrecon_bayer(&make_prepare_cfg(width, height, true), &raw_clip)
        .expect("standalone prepare_and_hlrecon_bayer hlrecon");

    let cfa_f32 = build_bayer_scene_cfa(width, height, BayerCfa::Rggb);
    let auto_ca = pipeline
        .auto_ca_cfa_f32(
            &cfa_f32,
            (width, height),
            BayerCfa::Rggb,
            synthetic_ca_poly(),
        )
        .expect("standalone auto_ca_cfa_f32");

    let recipe = active_scene_linear_recipe(TEST_ISO_STANDARD, false);
    let rcd_cfg =
        DemosaicRcdConfig::from_recipe_and_noise(width, height, BayerCfa::Rggb, &recipe, None);
    let rcd = pipeline
        .demosaic_rcd_f32_with_config(&cfa_f32, &rcd_cfg)
        .expect("standalone demosaic_rcd_f32_with_config");

    let deconv_cfg = CaptureDeconvConfig::from_recipe_and_noise(&recipe, None, 1.0);
    let deconv = pipeline
        .capture_deconv_rl_f32(&rcd, width, height, &deconv_cfg)
        .expect("standalone capture_deconv_rl_f32");

    StandaloneStageOutputs {
        prep_plain,
        prep_hlrecon,
        auto_ca,
        rcd,
        deconv,
    }
}

#[test]
fn standalone_scene_linear_raw_helpers_reuse_arena_buffers_with_zero_second_call_allocs() {
    let Some((pipeline, _backend)) = open_fresh_pipeline() else {
        return;
    };
    let Some((ref_pipeline, _ref_backend)) = open_fresh_pipeline() else {
        return;
    };

    // 1. Warm all 4 standalone helpers at larger (160x120 = 19,200 px) dims to populate oversized
    //    arena slots, then verify a 2nd 160x120 pass performs 0 new allocations.
    let large_1 =
        run_all_four_standalone_raw_helpers(&pipeline, STANDALONE_LARGE_W, STANDALONE_LARGE_H);
    let alloc_after_large = pipeline.arena_alloc_count();
    let reuse_after_large_1 = pipeline.arena_reuse_count();
    assert!(alloc_after_large > 0);
    let large_2 =
        run_all_four_standalone_raw_helpers(&pipeline, STANDALONE_LARGE_W, STANDALONE_LARGE_H);
    assert_eq!(
        pipeline.arena_alloc_count(),
        alloc_after_large,
        "2nd 160x120 pass across all 4 standalone helpers must perform 0 new arena allocations"
    );
    assert!(pipeline.arena_reuse_count() > reuse_after_large_1);
    assert!(max_f32_slice_diff(&large_1.prep_plain, &large_2.prep_plain) <= STANDALONE_PARITY_TOL);
    assert!(
        max_f32_slice_diff(&large_1.prep_hlrecon, &large_2.prep_hlrecon) <= STANDALONE_PARITY_TOL
    );
    assert!(max_f32_slice_diff(&large_1.auto_ca, &large_2.auto_ca) <= STANDALONE_PARITY_TOL);
    assert!(max_rgb_f32_diff(&large_1.rcd, &large_2.rcd) <= STANDALONE_PARITY_TOL);
    assert!(max_rgb_f32_diff(&large_1.deconv, &large_2.deconv) <= STANDALONE_PARITY_TOL);

    // 2. Larger-then-smaller (160x120 -> 120x90 = 10,800 px): reusing oversized cached arena slots
    //    must perform 0 new allocations, return exact 10,800-element lengths, and match a fresh
    //    non-oversized reference pipeline to <= 1e-6 across all 4 helpers.
    let small_px = (STANDALONE_SMALL_W as usize) * (STANDALONE_SMALL_H as usize);
    let reuse_before_small = pipeline.arena_reuse_count();
    let small_reused =
        run_all_four_standalone_raw_helpers(&pipeline, STANDALONE_SMALL_W, STANDALONE_SMALL_H);
    assert_eq!(
        pipeline.arena_alloc_count(),
        alloc_after_large,
        "smaller 120x90 pass must reuse oversized 160x120 arena buffers with 0 new allocations"
    );
    assert!(pipeline.arena_reuse_count() > reuse_before_small);
    assert_eq!(small_reused.prep_plain.len(), small_px);
    assert_eq!(small_reused.prep_hlrecon.len(), small_px);
    assert_eq!(small_reused.auto_ca.len(), small_px);
    assert_eq!(small_reused.rcd.len(), small_px);
    assert_eq!(small_reused.deconv.len(), small_px);

    let small_ref =
        run_all_four_standalone_raw_helpers(&ref_pipeline, STANDALONE_SMALL_W, STANDALONE_SMALL_H);
    assert!(
        max_f32_slice_diff(&small_reused.prep_plain, &small_ref.prep_plain)
            <= STANDALONE_PARITY_TOL
    );
    assert!(
        max_f32_slice_diff(&small_reused.prep_hlrecon, &small_ref.prep_hlrecon)
            <= STANDALONE_PARITY_TOL
    );
    assert!(max_f32_slice_diff(&small_reused.auto_ca, &small_ref.auto_ca) <= STANDALONE_PARITY_TOL);
    assert!(max_rgb_f32_diff(&small_reused.rcd, &small_ref.rcd) <= STANDALONE_PARITY_TOL);
    assert!(max_rgb_f32_diff(&small_reused.deconv, &small_ref.deconv) <= STANDALONE_PARITY_TOL);
}
