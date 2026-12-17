use super::*;
use crate::synthetic_scenes::{OPTIMAL_SUBJECT_FOCUS_M, synthetic_scene_depth_meters};

#[test]
fn test_compute_frame_scopes_histograms_and_waveform() {
    let rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        128,
        96,
        100,
        1.0 / 125.0,
        OPTIMAL_SUBJECT_FOCUS_M,
        0.0,
    );
    let scopes = compute_frame_scopes(&rgb, 128, 96, AwbAlgorithm::GrayWorld)
        .expect("compute_frame_scopes should succeed");
    assert_eq!(scopes.luma_histogram.len(), HISTOGRAM_BIN_COUNT);
    assert_eq!(scopes.red_histogram.len(), HISTOGRAM_BIN_COUNT);
    assert_eq!(scopes.waveform_columns.len(), WAVEFORM_COLUMN_COUNT);
    let total_luma: u32 = scopes.luma_histogram.iter().sum();
    assert_eq!(total_luma, 128 * 96);
    assert!(scopes.mean_luma_ire > 5.0 && scopes.mean_luma_ire < 95.0);
    assert!(scopes.focus_sharpness_score > 0.0);
}

#[test]
fn test_downscale_rgb_for_scopes_preserves_dimensions_when_within_max_dim() {
    let rgb = vec![128u8; 64 * 48 * RGB_CHANNELS];
    let (downscaled, w, h) = downscale_rgb_for_scopes(&rgb, 64, 48, DEFAULT_SCOPE_MAX_DIM);
    assert_eq!(downscaled.len(), rgb.len());
    assert_eq!((w, h), (64, 48));
}

#[test]
fn test_focus_sharpness_peaks_at_optimal_subject_distance() {
    let sharp_rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::HighContrastArchitecture,
        128,
        96,
        100,
        1.0 / 125.0,
        OPTIMAL_SUBJECT_FOCUS_M,
        0.0,
    );
    let defocused_rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::HighContrastArchitecture,
        128,
        96,
        100,
        1.0 / 125.0,
        4.0,
        0.0,
    );
    let sharp_scopes = compute_frame_scopes(&sharp_rgb, 128, 96, AwbAlgorithm::GrayWorld)
        .expect("sharp scopes should succeed");
    let defocused_scopes = compute_frame_scopes(&defocused_rgb, 128, 96, AwbAlgorithm::GrayWorld)
        .expect("defocused scopes should succeed");
    assert!(
        sharp_scopes.focus_sharpness_score > defocused_scopes.focus_sharpness_score,
        "Expected focused frame sharpness ({}) > defocused ({})",
        sharp_scopes.focus_sharpness_score,
        defocused_scopes.focus_sharpness_score
    );
}

#[test]
fn test_rangefinder_patch_state_sweep_peaks_and_aligns_at_subject_focus() {
    const FOCUS_SWEEP_M: [f32; 5] = [0.5, 0.8, 1.2, 2.5, 5.0];
    const OPTIMAL_INDEX: usize = 2;
    const W: u32 = 128;
    const H: u32 = 96;

    for &scene in SyntheticScenePreset::all() {
        assert!(
            (synthetic_scene_depth_meters(scene, 0.5, 0.5) - OPTIMAL_SUBJECT_FOCUS_M).abs()
                < f32::EPSILON
        );
        assert!((synthetic_scene_depth_meters(scene, 0.05, 0.05) - 12.0).abs() < f32::EPSILON);

        let frames: Vec<Vec<u8>> = FOCUS_SWEEP_M
            .iter()
            .map(|&d| generate_synthetic_rgb_frame(scene, W, H, 100, 1.0 / 125.0, d, 0.0))
            .collect();

        let sharpnesses: Vec<f32> = frames
            .iter()
            .map(|rgb| compute_central_patch_sharpness(rgb, W, H))
            .collect();

        let peak_s = sharpnesses[OPTIMAL_INDEX];
        for (idx, &s) in sharpnesses.iter().enumerate() {
            if idx != OPTIMAL_INDEX {
                assert!(
                    peak_s > s,
                    "Expected central-patch sharpness for {scene:?} to peak at 1.2m ({peak_s}), but got {s} at {}m",
                    FOCUS_SWEEP_M[idx]
                );
            }
        }

        // Simulate sweeping the focus dial across [0.5, 0.8, 1.2, 2.5, 5.0]
        let mut running_peak = 0.0_f32;
        let mut prev_s = 0.0_f32;
        let mut prev_d = FOCUS_SWEEP_M[0];
        let mut states = Vec::with_capacity(FOCUS_SWEEP_M.len());
        for (idx, (&d, rgb)) in FOCUS_SWEEP_M.iter().zip(frames.iter()).enumerate() {
            let delta_m = if idx == 0 { 0.1 } else { d - prev_d };
            let state = compute_rangefinder_patch_state(rgb, W, H, running_peak, prev_s, delta_m);
            running_peak = state.peak_sharpness;
            prev_s = state.current_sharpness;
            prev_d = d;
            states.push(state);
        }

        // At 1.2m (index 2), rangefinder patch must be aligned with offset_norm == 0.0
        assert!(
            states[OPTIMAL_INDEX].aligned,
            "Expected RangefinderPatchState.aligned == true at 1.2m for {scene:?}"
        );
        assert!(
            states[OPTIMAL_INDEX].offset_norm.abs() <= f32::EPSILON,
            "Expected offset_norm == 0.0 at 1.2m for {scene:?}, got {}",
            states[OPTIMAL_INDEX].offset_norm
        );
        // At 2.5m and 5.0m (after passing the 1.2m peak), patch must be unaligned with non-zero offset
        for &defocused_idx in &[3usize, 4usize] {
            assert!(
                !states[defocused_idx].aligned,
                "Expected unaligned patch at {}m for {scene:?}",
                FOCUS_SWEEP_M[defocused_idx]
            );
            assert!(
                states[defocused_idx].offset_norm.abs() > 0.05,
                "Expected non-zero offset_norm at {}m for {scene:?}, got {}",
                FOCUS_SWEEP_M[defocused_idx],
                states[defocused_idx].offset_norm
            );
        }

        // Also verify approaching 1.2m when peak_sharpness is already known (e.g. return sweep)
        let state_at_0_5 = compute_rangefinder_patch_state(&frames[0], W, H, peak_s, peak_s, -0.7);
        assert!(!state_at_0_5.aligned);
        assert!(state_at_0_5.offset_norm.abs() > 0.05);
        let state_at_1_2 = compute_rangefinder_patch_state(
            &frames[OPTIMAL_INDEX],
            W,
            H,
            state_at_0_5.peak_sharpness,
            state_at_0_5.current_sharpness,
            0.7,
        );
        assert!(state_at_1_2.aligned);
        assert!(state_at_1_2.offset_norm.abs() <= f32::EPSILON);
    }
}

#[test]
fn test_encode_rgb_to_bmp_valid_header_and_size() {
    let rgb = vec![128u8; 16 * 12 * 3];
    let bmp = encode_rgb_to_bmp(&rgb, 16, 12);
    assert_eq!(&bmp[0..2], b"BM");
    assert_eq!(bmp.len(), 54 + 16 * 12 * 3);
}

#[test]
// SAFETY-OF-CAST: Test pixel coordinates (0..1920, 0..1440) scaled to [0..255] fit in u8.
#[expect(
    clippy::cast_possible_truncation,
    reason = "test pixel coordinates scaled to [0..255] fit in u8"
)]
fn test_compute_frame_scopes_downscaled_1920x1440_matches_downscaled_image() {
    const FULL_W: u32 = 1920;
    const FULL_H: u32 = 1440;
    let mut rgb = vec![0u8; (FULL_W as usize) * (FULL_H as usize) * RGB_CHANNELS];
    for py in 0..(FULL_H as usize) {
        for px in 0..(FULL_W as usize) {
            let idx = (py * (FULL_W as usize) + px) * RGB_CHANNELS;
            rgb[idx] = ((px * 255) / (FULL_W as usize - 1)) as u8;
            rgb[idx + 1] = ((py * 255) / (FULL_H as usize - 1)) as u8;
            rgb[idx + 2] = if ((px / 32) + (py / 32)) % 2 == 0 {
                220
            } else {
                35
            };
        }
    }

    let scopes = compute_frame_scopes_downscaled(&rgb, FULL_W, FULL_H, DEFAULT_SCOPE_MAX_DIM);
    let (downscaled, dst_w, dst_h) =
        downscale_rgb_for_scopes(&rgb, FULL_W, FULL_H, DEFAULT_SCOPE_MAX_DIM);
    assert_eq!(dst_w, 256);
    assert_eq!(dst_h, 192);
    let expected = compute_frame_scopes(&downscaled, dst_w, dst_h, AwbAlgorithm::WeightedGrayWorld)
        .expect("downscaled scopes should succeed");

    assert_eq!(scopes, expected);
    assert_eq!(scopes.luma_histogram.len(), HISTOGRAM_BIN_COUNT);
    assert_eq!(scopes.waveform_columns.len(), WAVEFORM_COLUMN_COUNT);
    let total_luma: u32 = scopes.luma_histogram.iter().sum();
    assert_eq!(total_luma, dst_w * dst_h);
    assert!(scopes.focus_sharpness_score > 0.0);

    let scopes_wp = compute_frame_scopes_downscaled_with_awb(
        &rgb,
        FULL_W,
        FULL_H,
        DEFAULT_SCOPE_MAX_DIM,
        AwbAlgorithm::WhitePatch,
    );
    let expected_wp = compute_frame_scopes(&downscaled, dst_w, dst_h, AwbAlgorithm::WhitePatch)
        .expect("downscaled WhitePatch scopes should succeed");
    assert_eq!(scopes_wp, expected_wp);
}

#[test]
// SAFETY-OF-CAST: Clamped [0.0, 255.0] test gray-card channels fit in u8.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] test gray-card channels fit in u8"
)]
fn test_compute_awb_telemetry_sqrt_roundtrip_matches_color_science_shader() {
    const W: u32 = 16;
    const H: u32 = 16;
    const BASE_GRAY: f32 = 120.0;
    const TEMP_TOLERANCE_K: f32 = 45.0;

    for target_temp_k in [3600.0_f32, 5500.0_f32, 8200.0_f32] {
        // Synthesize a scene illuminated so that `color_science.tmpl.wgsl` (`offset = T / 5500`,
        // `awb_r = 1 / offset`, `awb_b = offset`) neutralizes it to `[BASE_GRAY, BASE_GRAY, BASE_GRAY]`.
        let offset_factor = target_temp_k / 5500.0;
        let scene_r = (BASE_GRAY * offset_factor).round().clamp(1.0, 255.0) as u8;
        let scene_g = BASE_GRAY as u8;
        let scene_b = (BASE_GRAY / offset_factor).round().clamp(1.0, 255.0) as u8;
        let rgb: Vec<u8> = [scene_r, scene_g, scene_b]
            .into_iter()
            .cycle()
            .take((W * H) as usize * RGB_CHANNELS)
            .collect();

        let awb = compute_awb_telemetry(&rgb, W, AwbAlgorithm::GrayWorld);
        assert!(
            (awb.estimated_temperature_k - target_temp_k).abs() <= TEMP_TOLERANCE_K,
            "expected sqrt AWB temperature ~{target_temp_k}K, got {}K",
            awb.estimated_temperature_k
        );

        // Verify round-trip neutralization through the shader's `apply_linear_adjustments_precomputed_for_space` WB math.
        let shader_offset = (awb.estimated_temperature_k / 5500.0).clamp(0.5, 2.0);
        let corrected_r = f32::from(scene_r) * (1.0 / shader_offset);
        let corrected_b = f32::from(scene_b) * shader_offset;
        assert!(
            (corrected_r - corrected_b).abs() <= 2.0,
            "shader WB round-trip must neutralize R ({corrected_r}) and B ({corrected_b})"
        );
    }
}

#[test]
fn test_rangefinder_peak_decays_after_transient_spike_and_resets_on_scene_or_focus_jump() {
    const W: u32 = 128;
    const H: u32 = 96;
    const TRANSIENT_SPIKE_PEAK: f32 = 95.0;

    let portrait_focused = generate_synthetic_rgb_frame(
        SyntheticScenePreset::GoldenHourPortrait,
        W,
        H,
        100,
        1.0 / 125.0,
        OPTIMAL_SUBJECT_FOCUS_M,
        0.0,
    );
    let portrait_s = compute_central_patch_sharpness(&portrait_focused, W, H);
    assert!(portrait_s > 1.0 && portrait_s < TRANSIENT_SPIKE_PEAK);

    // 1. Graceful frame-by-frame peak decay when holding a newly framed scene (`dial_delta_m = 0.0`)
    // after a transient 95.0 sharpness spike: within 45 frames (~1.5s at 30fps), `peak_sharpness`
    // decays down into alignment (`<= 5%` deficit) instead of staying stuck at 95.0 forever.
    let mut running_peak = TRANSIENT_SPIKE_PEAK;
    let mut prev_s = portrait_s;
    let mut aligned_after_decay = false;
    for _ in 0..45 {
        let state =
            compute_rangefinder_patch_state(&portrait_focused, W, H, running_peak, prev_s, 0.0);
        assert!(state.peak_sharpness <= running_peak);
        running_peak = state.peak_sharpness;
        prev_s = state.current_sharpness;
        if state.aligned {
            aligned_after_decay = true;
            break;
        }
    }
    assert!(
        aligned_after_decay,
        "transient sharpness spike ({TRANSIENT_SPIKE_PEAK}) must decay to true scene peak ({portrait_s}), got {running_peak}"
    );

    // 2. Instantaneous scene-change reset when the focus dial is idle (`dial_delta_m = 0.0`)
    // and scene sharpness drops abruptly (`prev_sharpness = 95.0 -> portrait_s`).
    let scene_cut_state = compute_rangefinder_patch_state(
        &portrait_focused,
        W,
        H,
        TRANSIENT_SPIKE_PEAK,
        TRANSIENT_SPIKE_PEAK,
        0.0,
    );
    assert!(
        scene_cut_state.aligned,
        "abrupt scene change at idle dial must re-anchor peak immediately, got {scene_cut_state:?}"
    );

    // 3. Large focus-distance jump (`|dial_delta_m| >= RANGEFINDER_FOCUS_JUMP_RESET_M`) resets stale peak.
    let focus_jump_state = compute_rangefinder_patch_state(
        &portrait_focused,
        W,
        H,
        TRANSIENT_SPIKE_PEAK,
        portrait_s,
        RANGEFINDER_FOCUS_JUMP_RESET_M + 1.0,
    );
    assert!(focus_jump_state.aligned);
}

#[test]
fn test_pre_grain_focus_peaking_strips_high_grain_speckles_while_preserving_sharp_edges() {
    use crate::{
        api::{LiveViewfinderFrameRequest, render_live_viewfinder_frame},
        cpu_reference::cpu_grade_rgb_reference,
        presets::{FilmStockId, preset_for_stock},
    };

    const W: u32 = 96;
    const H: u32 = 72;

    // Construct a scene whose left half is a completely flat out-of-focus card (`x < 44`) and
    // whose right side has a crisp high-contrast optical bar target (`dark 28 -> bright 242` at `x == 68`).
    let mut clean_rgb = vec![118_u8; (W * H) as usize * RGB_CHANNELS];
    for py in 12..(H as usize - 12) {
        for px in 54..(W as usize - 8) {
            let idx = (py * W as usize + px) * RGB_CHANNELS;
            let val = if px < 68 { 28_u8 } else { 242_u8 };
            clean_rgb[idx] = val;
            clean_rgb[idx + 1] = val;
            clean_rgb[idx + 2] = val;
        }
    }

    for stock_id in [FilmStockId::IronAndSilver, FilmStockId::Tungsten800T] {
        let mut grainy_recipe = preset_for_stock(stock_id).recipe;
        grainy_recipe.grain_amount = 0.92;
        grainy_recipe.grain_roughness = 1.0;
        let grainy_rgb = cpu_grade_rgb_reference(&clean_rgb, W, H, &grainy_recipe, Some(stock_id));

        // Direct peaking mask on the grainy graded frame itself must produce ZERO speckles inside
        // the flat out-of-focus region (`x in 4..40, y in 4..68`) while lighting up the real edge at `x = 68`!
        let mask_on_grainy = compute_focus_peaking_mask(&grainy_rgb, W, H, 0.85);
        let mut flat_speckles = 0_usize;
        for py in 4..(H as usize - 4) {
            for px in 4..40_usize {
                if mask_on_grainy[py * W as usize + px] > 0.0 {
                    flat_speckles += 1;
                }
            }
        }
        assert_eq!(
            flat_speckles, 0,
            "expected 0 false focus-peaking speckles on flat region for high-grain {stock_id:?}, got {flat_speckles}"
        );

        let mut edge_peaked = 0_usize;
        for py in 16..(H as usize - 16) {
            for px in 66..=70_usize {
                if mask_on_grainy[py * W as usize + px] > 0.10 {
                    edge_peaked += 1;
                }
            }
        }
        assert!(
            edge_peaked > 30,
            "expected crisp focus peaking along true optical edge at x=68 for {stock_id:?}, got {edge_peaked}"
        );

        // Also verify `render_live_viewfinder_frame` evaluates pre-grain luminance identically
        // whether `grain_amount == 0.0` or `grain_amount == 0.95`.
        let mut vf_clean_recipe = preset_for_stock(stock_id).recipe;
        vf_clean_recipe.grain_amount = 0.0;
        vf_clean_recipe.peaking_sensitivity = 0.85;
        let vf_clean = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
            scene: SyntheticScenePreset::MonochromeStillLife,
            width: W,
            height: H,
            recipe: vf_clean_recipe,
            stock_id: Some(stock_id),
            iso: 800,
            shutter_speed_s: 1.0 / 125.0,
            focus_distance_m: 6.0,
            time_sec: 0.25,
            use_bayer_raw_pipeline: false,
        })
        .expect("render clean live viewfinder frame");

        let mut vf_grainy_recipe = preset_for_stock(stock_id).recipe;
        vf_grainy_recipe.grain_amount = 0.95;
        vf_grainy_recipe.peaking_sensitivity = 0.85;
        let vf_grainy = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
            scene: SyntheticScenePreset::MonochromeStillLife,
            width: W,
            height: H,
            recipe: vf_grainy_recipe,
            stock_id: Some(stock_id),
            iso: 800,
            shutter_speed_s: 1.0 / 125.0,
            focus_distance_m: 6.0,
            time_sec: 0.25,
            use_bayer_raw_pipeline: false,
        })
        .expect("render grainy live viewfinder frame");
        assert!(
            (vf_grainy.scopes.focus_sharpness_score - vf_clean.scopes.focus_sharpness_score).abs()
                <= f32::EPSILON,
            "live viewfinder focus_sharpness_score must evaluate pre-grain luminance identically: grainy={} vs clean={}",
            vf_grainy.scopes.focus_sharpness_score,
            vf_clean.scopes.focus_sharpness_score
        );
    }
}
