//! Track S73.1 hardware safety, post-demosaic IQ, Rayon stack-safety, and cold-start tests:
//! 1. Mali-G710 watchdog-safe mobile Vulkan compute tiling (`ComputeTargetPlatform`,
//!    `effective_storage_binding_limit_for_platform`, `requires_tiling_for_platform`) and
//!    `<= 1 LSB` parity between tiled (`32 MiB`) and untiled (`256 MiB`) `3000×1107` `XPan`
//!    `process_scene_rec2020_with_vst_and_noise`.
//! 2. Post-demosaic edge-aware `3×3` chroma-difference median false-color suppression + pinpoint
//!    clipped-specular achromatic repair + WB-normalized cross-color hot-pixel optical guard
//!    (catchlight neutralization, ColorChecker/step-edge preservation `< 1e-4`, GPU == CPU parity).
//! 3. `filmic scopes` / `camera-metering` boxed heap `MeteringAccum` small-stack (`256 KiB`–`384 KiB`)
//!    multi-megapixel Rayon regression test.
//! 4. Build-time `PRECOMPUTED_SHADER_BUNDLE_BLAKE3` (`0.0 ms`, non-zero, deterministic, exact
//!    `ALL_KERNELS` match) and prioritized background GPU `warmup_capture_pipelines()`.

use std::sync::Arc;

use filmic_engine::{
    constants::{
        DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE, LUMA_B, LUMA_G, LUMA_R,
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES, MOBILE_MAX_SINGLE_SUBMISSION_PIXELS,
        RGB_CHANNELS, RGBA_F32_BYTES_PER_PIXEL, TONEMAP_MODE_ACES, TONEMAP_MODE_AGX,
        TONEMAP_MODE_REINHARD, TONEMAP_MODE_SIGMOID,
    },
    cpu_reference::WaveletScaleMode,
    gpu_compute_kernels::FilmicComputePipeline,
    pipeline::{
        cfa::{BayerCfa, CfaColor},
        dng_opcode::DngNoiseModel,
        grading::shared_compute_device,
        raw::{
            BayerPrepareHlreconConfig, DemosaicRcdConfig, cpu_prepare_and_hlrecon_bayer,
            cpu_rcd_demosaic_bayer_f32, suppress_false_color_and_specular_cpu,
        },
    },
    recipe::{FilmRecipe, RECIPE_INPUT_RAW, RECIPE_INPUT_RGB},
    scopes::{AwbAlgorithm, WAVEFORM_COLUMN_COUNT, compute_frame_scopes},
    shaders::shader_bindings::embedded,
    tiling::{
        ComputeTargetPlatform, effective_storage_binding_limit_for_platform, plan_tiles_for_recipe,
        requires_tiling_for_platform,
    },
    vulkan::pipeline::filmic_shader_bundle_blake3,
};

const FULL_HD_W: u32 = 1_920;
const FULL_HD_H: u32 = 1_080;
const XPAN_W: u32 = 3_000;
const XPAN_H: u32 = 1_107;
const PHONE_12MP_W: u32 = 4_080;
const PHONE_12MP_H: u32 = 3_072;
const HIGH_MP_50MP_W: u32 = 8_160;
const HIGH_MP_50MP_H: u32 = 6_144;
const ADAPTER_LIMIT_1_GIB: u64 = 1024 * 1024 * 1024;
const ADAPTER_TINY_LIMIT_16_MIB: u64 = 16 * 1024 * 1024;
const MAX_XPAN_PARITY_LSB: u8 = 1;
const XPAN_TEST_ISO: u32 = 800;
const XPAN_DENOISE_LUMA: f32 = 0.35;
const XPAN_DENOISE_CHROMA: f32 = 0.45;
const XPAN_CLARITY: f32 = 0.25;
const XPAN_HALATION: f32 = 0.22;
const XPAN_LOCAL_TM: f32 = 0.28;
const XPAN_STRIPE_PERIOD: usize = 64;
const XPAN_ROW_PERIOD: usize = 48;
const XPAN_BASE_LUMA: f32 = 0.14;
const XPAN_STRIPE_GAIN: f32 = 0.42;
const XPAN_SPECULAR_VAL: f32 = 1.65;
const XPAN_SPECULAR_X0: usize = 1_360;
const XPAN_SPECULAR_X1: usize = 1_480;
const XPAN_SPECULAR_Y0: usize = 480;
const XPAN_SPECULAR_Y1: usize = 560;

const IQ_PATCH_W: u32 = 48;
const IQ_PATCH_H: u32 = 40;
const IQ_U16_WHITE: f32 = 65_535.0;
const IQ_U16_BLACK: f32 = 64.0;
const IQ_IRIS_RAW_CODE: u16 = 1_400;
const IQ_CLIP_RAW_CODE: u16 = 65_535;
const IQ_HOT_PIXEL_X: usize = 10;
const IQ_HOT_PIXEL_Y: usize = 10;
const IQ_CATCHLIGHT_CX: usize = 24;
const IQ_CATCHLIGHT_CY: usize = 20;
const IQ_TUNGSTEN_WB: [f32; 3] = [2.15, 1.0, 1.72];
const IQ_MAX_HOT_PIXEL_RESIDUAL: f32 = 0.10;
const IQ_MIN_CATCHLIGHT_LUMA: f32 = 0.70;
const IQ_MAX_CATCHLIGHT_REL_CHROMA: f32 = 0.12;

const DARK_IRIS_RGB: [f32; 3] = [0.03, 0.03, 0.03];
const DARK_LIP_RGB: [f32; 3] = [0.10, 0.04, 0.04];
const CYAN_SPIKE_1PX: [f32; 3] = [0.08, 1.35, 1.40];
const MAGENTA_SPIKE_1PX: [f32; 3] = [1.65, 0.35, 1.55];
const CYAN_SPIKE_2X2: [f32; 3] = [0.10, 1.25, 1.30];
const MAX_NEUTRALIZED_CHROMA_RATIO: f32 = 0.15;
const MAX_LUMA_DRIFT: f32 = 1.0e-4;
const MAX_PATCH_PRESERVATION_DELTA: f32 = 1.0e-4;
const MAX_GPU_CPU_FLOAT_DIFF: f32 = 1.0e-4;
const HIGH_ISO_TEST: u32 = 3_200;
const BASE_ISO_TEST: u32 = 100;

const PATCH_RED_SHIRT: [f32; 3] = [0.72, 0.08, 0.07];
const PATCH_BLUE_CHECKER: [f32; 3] = [0.09, 0.18, 0.65];
const PATCH_GREEN_CHECKER: [f32; 3] = [0.12, 0.55, 0.16];
const PATCH_NEUTRAL_BG: [f32; 3] = [0.22, 0.22, 0.22];
const PATCH_SKIN_TONE: [f32; 3] = [0.46, 0.29, 0.20];

const SCOPES_STACK_BYTES: usize = 384 * 1024;
const SCOPES_RAYON_STACK_BYTES: usize = 256 * 1024;
const SCOPES_RAYON_THREADS: usize = 2;
const SCOPES_TEST_W: u32 = 4_096;
const SCOPES_TEST_H: u32 = 2_560;
const SCOPES_R_STRIDE: usize = 17;
const SCOPES_G_STRIDE: usize = 43;
const SCOPES_B_STRIDE: usize = 89;
const U8_MOD: usize = 256;

const MAX_PRECOMPUTED_HASH_MS: f64 = 5.0;
const EXPECTED_PRIORITIZED_WARMUP_COUNT: usize = 11;
const LEGACY_UNPRIORITIZED_WARMUP_COUNT: usize = 30;
const FORCED_XPAN_TILE_BINDING_BYTES: u64 = 32 * 1024 * 1024;
const MAX_MOBILE_12MP_TILES: usize = 8;
const LOG_MODE_STANDARD: i32 = 0;
const LOG_MODE_ACESCCT: i32 = 1;

fn luma_rec709(rgb: [f32; 3]) -> f32 {
    LUMA_R * rgb[0] + LUMA_G * rgb[1] + LUMA_B * rgb[2]
}

fn chroma_spread(rgb: [f32; 3]) -> f32 {
    let hi = rgb[0].max(rgb[1]).max(rgb[2]);
    let lo = rgb[0].min(rgb[1]).min(rgb[2]);
    hi - lo
}

fn coord_to_f32(v: usize) -> f32 {
    f32::from(u16::try_from(v).unwrap_or(u16::MAX))
}

fn synth_xpan_scene_rec2020(w: u32, h: u32) -> Vec<[f32; RGB_CHANNELS]> {
    let (wu, hu) = (w as usize, h as usize);
    let mut plane = vec![[0.0_f32; RGB_CHANNELS]; wu * hu];
    let inv_w = 1.0 / coord_to_f32(wu);
    let inv_h = 1.0 / coord_to_f32(hu);
    for y in 0..hu {
        let fy = coord_to_f32(y) * inv_h;
        let row = &mut plane[y * wu..(y + 1) * wu];
        for (x, px) in row.iter_mut().enumerate() {
            if (XPAN_SPECULAR_X0..XPAN_SPECULAR_X1).contains(&x)
                && (XPAN_SPECULAR_Y0..XPAN_SPECULAR_Y1).contains(&y)
            {
                *px = [
                    XPAN_SPECULAR_VAL,
                    XPAN_SPECULAR_VAL * 0.92,
                    XPAN_SPECULAR_VAL * 0.85,
                ];
                continue;
            }
            let fx = coord_to_f32(x) * inv_w;
            let stripe = if (x / XPAN_STRIPE_PERIOD + y / XPAN_ROW_PERIOD).is_multiple_of(2) {
                XPAN_STRIPE_GAIN
            } else {
                0.0
            };
            let base = XPAN_BASE_LUMA + stripe * (0.4 + 0.6 * fx);
            *px = [
                base * (0.85 + 0.35 * fx),
                base * (0.90 + 0.20 * fy),
                base * (1.05 - 0.35 * fx),
            ];
        }
    }
    plane
}

fn assert_platform_tiling_policy_matrix() {
    assert_eq!(
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
        MOBILE_MAX_SINGLE_SUBMISSION_PIXELS * RGBA_F32_BYTES_PER_PIXEL
    );
    assert_eq!(
        effective_storage_binding_limit_for_platform(
            ADAPTER_LIMIT_1_GIB,
            ADAPTER_LIMIT_1_GIB,
            ComputeTargetPlatform::Mobile,
        ),
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES
    );
    assert_eq!(
        effective_storage_binding_limit_for_platform(
            ADAPTER_LIMIT_1_GIB,
            ADAPTER_LIMIT_1_GIB,
            ComputeTargetPlatform::Desktop,
        ),
        DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE
    );
    assert_eq!(
        effective_storage_binding_limit_for_platform(
            ADAPTER_TINY_LIMIT_16_MIB,
            ADAPTER_LIMIT_1_GIB,
            ComputeTargetPlatform::Mobile,
        ),
        ADAPTER_TINY_LIMIT_16_MIB
    );
    for (w, h, expect_mobile, expect_desktop) in [
        (FULL_HD_W, FULL_HD_H, false, false),
        (XPAN_W, XPAN_H, false, false),
        (PHONE_12MP_W, PHONE_12MP_H, true, false),
        (HIGH_MP_50MP_W, HIGH_MP_50MP_H, true, true),
    ] {
        assert_eq!(
            requires_tiling_for_platform(
                w,
                h,
                ADAPTER_LIMIT_1_GIB,
                ADAPTER_LIMIT_1_GIB,
                ComputeTargetPlatform::Mobile,
            ),
            expect_mobile,
            "mobile policy mismatch at {w}x{h}"
        );
        assert_eq!(
            requires_tiling_for_platform(
                w,
                h,
                ADAPTER_LIMIT_1_GIB,
                ADAPTER_LIMIT_1_GIB,
                ComputeTargetPlatform::Desktop,
            ),
            expect_desktop,
            "desktop policy mismatch at {w}x{h}"
        );
    }
}

#[test]
fn s73_1_mobile_vs_desktop_tiling_policy_and_3000x1107_xpan_parity() {
    assert_platform_tiling_policy_matrix();

    let recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Raw,
        iso: XPAN_TEST_ISO,
        denoise_luma: XPAN_DENOISE_LUMA,
        denoise_chroma: XPAN_DENOISE_CHROMA,
        clarity: XPAN_CLARITY,
        halation_amount: XPAN_HALATION,
        local_tonemap_strength: XPAN_LOCAL_TM,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let mobile_12mp_plan = plan_tiles_for_recipe(
        PHONE_12MP_W,
        PHONE_12MP_H,
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
        &recipe,
    );
    assert!(
        (2..=MAX_MOBILE_12MP_TILES).contains(&mobile_12mp_plan.tiles.len()),
        "12.5 MP mobile plan must split into 2..={MAX_MOBILE_12MP_TILES} balanced tiles, got {}",
        mobile_12mp_plan.tiles.len()
    );
    let mut covered_12mp = 0_u64;
    for tile in &mobile_12mp_plan.tiles {
        assert!(tile.rgba_f32_buffer_bytes() <= MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES);
        covered_12mp += u64::from(tile.interior_w) * u64::from(tile.interior_h);
    }
    assert_eq!(
        covered_12mp,
        u64::from(PHONE_12MP_W) * u64::from(PHONE_12MP_H)
    );

    let xpan_forced_plan =
        plan_tiles_for_recipe(XPAN_W, XPAN_H, FORCED_XPAN_TILE_BINDING_BYTES, &recipe);
    assert!(
        xpan_forced_plan.tiles.len() >= 2,
        "3000x1107 forced 32 MiB plan must split into >= 2 tiles, got {}",
        xpan_forced_plan.tiles.len()
    );

    // GPU tiled (forced 32 MiB cap) vs untiled (256 MiB desktop cap) <= 1 LSB parity on 3000x1107.
    let (device, backend) = shared_compute_device().expect("Vulkan or WGPU test device");
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");
    let plane = synth_xpan_scene_rec2020(XPAN_W, XPAN_H);
    let noise = Some(DngNoiseModel::from_iso(XPAN_TEST_ISO));

    for scale_mode in [
        WaveletScaleMode::Full5Scale,
        WaveletScaleMode::Preview3Scale,
    ] {
        let untiled = pipeline
            .process_scene_rec2020_with_vst_and_noise_with_limit(
                &plane,
                (XPAN_W, XPAN_H),
                &recipe,
                None,
                noise,
                (scale_mode, DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE),
            )
            .expect("untiled 3000x1107 process_scene_rec2020_with_vst_and_noise");
        let tiled = pipeline
            .process_scene_rec2020_with_vst_and_noise_with_limit(
                &plane,
                (XPAN_W, XPAN_H),
                &recipe,
                None,
                noise,
                (scale_mode, FORCED_XPAN_TILE_BINDING_BYTES),
            )
            .expect("tiled 3000x1107 process_scene_rec2020_with_vst_and_noise");
        assert_eq!(untiled.len(), tiled.len());
        let max_diff = untiled
            .iter()
            .zip(&tiled)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_diff <= MAX_XPAN_PARITY_LSB,
            "{backend} 3000x1107 ({scale_mode:?}) mobile-tiled vs desktop-untiled max LSB diff {max_diff} > {MAX_XPAN_PARITY_LSB}"
        );
    }
}

fn synth_colorchecker_chart(w: usize, h: usize) -> Vec<[f32; 3]> {
    let mut chart = vec![PATCH_NEUTRAL_BG; w * h];
    for y in 0..h {
        for x in 0..w {
            chart[y * w + x] = if (4..18).contains(&x) && (4..16).contains(&y) {
                PATCH_RED_SHIRT
            } else if (22..36).contains(&x) && (4..16).contains(&y) {
                PATCH_BLUE_CHECKER
            } else if (4..18).contains(&x) && (22..34).contains(&y) {
                PATCH_GREEN_CHECKER
            } else if x + y >= w + h / 2 {
                PATCH_SKIN_TONE
            } else {
                PATCH_NEUTRAL_BG
            };
        }
    }
    chart
}

fn assert_pinpoint_spikes_neutralized_and_chart_preserved(chart: &[[f32; 3]], w: usize, h: usize) {
    let mut spike_plane = vec![DARK_IRIS_RGB; w * h];
    for y in (h / 2)..h {
        for x in 0..w {
            spike_plane[y * w + x] = DARK_LIP_RGB;
        }
    }
    let cyan_1px_idx = 10 * w + 12;
    let mag_1px_idx = 30 * w + 14;
    let cyan_2x2_origin = (30_usize, 10_usize);
    spike_plane[cyan_1px_idx] = CYAN_SPIKE_1PX;
    spike_plane[mag_1px_idx] = MAGENTA_SPIKE_1PX;
    for dy in 0..2 {
        for dx in 0..2 {
            spike_plane[(cyan_2x2_origin.1 + dy) * w + (cyan_2x2_origin.0 + dx)] = CYAN_SPIKE_2X2;
        }
    }
    let repaired =
        suppress_false_color_and_specular_cpu(&spike_plane, IQ_PATCH_W, IQ_PATCH_H, 0.0, 0.0);
    for (label, idx, before) in [
        ("1px_cyan_catchlight", cyan_1px_idx, CYAN_SPIKE_1PX),
        ("1px_magenta_lip_dot", mag_1px_idx, MAGENTA_SPIKE_1PX),
        (
            "2x2_cyan_catchlight",
            cyan_2x2_origin.1 * w + cyan_2x2_origin.0,
            CYAN_SPIKE_2X2,
        ),
    ] {
        let after = repaired[idx];
        let c_before = chroma_spread(before);
        let c_after = chroma_spread(after);
        assert!(
            c_after < c_before * MAX_NEUTRALIZED_CHROMA_RATIO,
            "{label}: expected dramatic chroma drop ({c_after:.4} vs {c_before:.4}, before={before:?}, after={after:?})"
        );
        assert!(
            (luma_rec709(after) - luma_rec709(before)).abs() < MAX_LUMA_DRIFT,
            "{label}: luminance must be preserved ({} vs {})",
            luma_rec709(after),
            luma_rec709(before)
        );
    }

    let chart_out = suppress_false_color_and_specular_cpu(chart, IQ_PATCH_W, IQ_PATCH_H, 0.0, 0.0);
    let max_chart_delta = chart
        .iter()
        .flatten()
        .zip(chart_out.iter().flatten())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_chart_delta < MAX_PATCH_PRESERVATION_DELTA,
        "ColorChecker patches, red shirt, corners, and diagonal step edge drifted by {max_chart_delta:.6}"
    );
}

fn assert_rcd_gpu_cpu_parity_across_all_cfas(
    pipeline: &FilmicComputePipeline,
    backend: &str,
    chart: &[[f32; 3]],
    w: usize,
    h: usize,
) {
    for cfa in BayerCfa::ALL {
        let mut cfa_in = vec![0.0_f32; w * h];
        for y in 0..h {
            for x in 0..w {
                let px = if y == IQ_CATCHLIGHT_CY
                    && (x == IQ_CATCHLIGHT_CX || x == IQ_CATCHLIGHT_CX + 1)
                {
                    CYAN_SPIKE_1PX
                } else if x == 14 && y == 28 {
                    MAGENTA_SPIKE_1PX
                } else {
                    chart[y * w + x]
                };
                cfa_in[y * w + x] = match cfa
                    .color_at(u32::try_from(y).unwrap_or(0), u32::try_from(x).unwrap_or(0))
                {
                    CfaColor::Red => px[0],
                    CfaColor::Green => px[1],
                    CfaColor::Blue => px[2],
                };
            }
        }
        for iso in [BASE_ISO_TEST, HIGH_ISO_TEST] {
            let cfg = DemosaicRcdConfig::from_sensor_and_noise(
                IQ_PATCH_W,
                IQ_PATCH_H,
                cfa,
                (0.0, 0.0, 0.0),
                iso,
                Some(DngNoiseModel::from_iso(iso)),
            );
            let cpu_rgb = cpu_rcd_demosaic_bayer_f32(&cfa_in, &cfg).expect("CPU RCD");
            let gpu_rgb = pipeline
                .demosaic_rcd_f32_with_config(&cfa_in, &cfg)
                .expect("GPU RCD");
            let max_rcd_diff = cpu_rgb
                .iter()
                .flatten()
                .zip(gpu_rgb.iter().flatten())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                max_rcd_diff < MAX_GPU_CPU_FLOAT_DIFF,
                "{backend} demosaic_rcd ({cfa:?}, iso={iso}) GPU vs CPU diff {max_rcd_diff:.6}"
            );
        }
    }
}

#[test]
fn s73_1_post_demosaic_false_color_and_pinpoint_specular_repair_and_gpu_parity() {
    let (w, h) = (IQ_PATCH_W as usize, IQ_PATCH_H as usize);
    let mut raw_u16 = vec![IQ_IRIS_RAW_CODE; w * h];
    raw_u16[IQ_HOT_PIXEL_Y * w + IQ_HOT_PIXEL_X] = IQ_CLIP_RAW_CODE;
    for dy in -1_isize..=1 {
        for dx in -1_isize..=1 {
            let y = IQ_CATCHLIGHT_CY.saturating_add_signed(dy);
            let x = IQ_CATCHLIGHT_CX.saturating_add_signed(dx);
            raw_u16[y * w + x] = IQ_CLIP_RAW_CODE;
        }
    }
    let prep_cfg = BayerPrepareHlreconConfig {
        width: w,
        height: h,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [IQ_U16_BLACK; 4],
        phase_white_levels: [IQ_U16_WHITE; 4],
        wb_gains_rgb: IQ_TUNGSTEN_WB,
        kappa_rgb: [1.0; 3],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let cpu_prep = cpu_prepare_and_hlrecon_bayer(&prep_cfg, &raw_u16);
    assert!(
        cpu_prep[IQ_HOT_PIXEL_Y * w + IQ_HOT_PIXEL_X] < IQ_MAX_HOT_PIXEL_RESIDUAL,
        "isolated single-site stuck hot pixel must still be suppressed, got {}",
        cpu_prep[IQ_HOT_PIXEL_Y * w + IQ_HOT_PIXEL_X]
    );
    let rcd_cfg = DemosaicRcdConfig::new(IQ_PATCH_W, IQ_PATCH_H, BayerCfa::Rggb);
    let cpu_catchlight_rgb = cpu_rcd_demosaic_bayer_f32(&cpu_prep, &rcd_cfg).expect("CPU RCD");
    let center_px = cpu_catchlight_rgb[IQ_CATCHLIGHT_CY * w + IQ_CATCHLIGHT_CX];
    let center_peak = center_px[0].max(center_px[1]).max(center_px[2]);
    let center_rel_chroma = chroma_spread(center_px) / center_peak.max(1.0e-5);
    assert!(
        luma_rec709(center_px) >= IQ_MIN_CATCHLIGHT_LUMA,
        "eye catchlight must remain bright white, got {center_px:?}"
    );
    assert!(
        center_rel_chroma <= IQ_MAX_CATCHLIGHT_REL_CHROMA,
        "optical eye catchlight must not turn cyan under hot-pixel filter, got {center_px:?} (rel_chroma={center_rel_chroma:.4})"
    );

    let chart = synth_colorchecker_chart(w, h);
    assert_pinpoint_spikes_neutralized_and_chart_preserved(&chart, w, h);

    let (device, backend) = shared_compute_device().expect("Vulkan or WGPU test device");
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");
    let gpu_prep = pipeline
        .prepare_and_hlrecon_bayer(&prep_cfg, &raw_u16)
        .expect("GPU prepare_and_hlrecon_bayer");
    let max_prep_diff = cpu_prep
        .iter()
        .zip(&gpu_prep)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_prep_diff < MAX_GPU_CPU_FLOAT_DIFF,
        "{backend} prepare_hlrecon optical-guard GPU vs CPU diff {max_prep_diff:.6}"
    );
    assert_rcd_gpu_cpu_parity_across_all_cfas(&pipeline, backend, &chart, w, h);
}

#[test]
fn s73_1_scopes_parallel_metering_runs_on_small_stack_without_overflow() {
    // Warm the lazy `scopes_accumulate` GPU kernel (and its one-time VkPipelineCache BLAKE3
    // flush) on the normal test thread before exercising 10.5 MP parallel Rayon metering inside
    // tight 256 KiB worker / 384 KiB caller stacks.
    const WARMUP_W: u32 = 512;
    const WARMUP_H: u32 = 256;
    let warmup_rgb = vec![
        filmic_engine::constants::MID_GRAY_U8;
        (WARMUP_W as usize) * (WARMUP_H as usize) * RGB_CHANNELS
    ];
    let _warmed = compute_frame_scopes(
        &warmup_rgb,
        WARMUP_W,
        WARMUP_H,
        AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("warmup compute_frame_scopes");

    let pixel_count = (SCOPES_TEST_W as usize) * (SCOPES_TEST_H as usize);
    let mut rgb = vec![0_u8; pixel_count * RGB_CHANNELS];
    for (idx, px) in rgb.as_chunks_mut::<RGB_CHANNELS>().0.iter_mut().enumerate() {
        let r = u8::try_from((idx * SCOPES_R_STRIDE) % U8_MOD).unwrap_or(0);
        let g = u8::try_from((idx * SCOPES_G_STRIDE) % U8_MOD).unwrap_or(0);
        let b = u8::try_from((idx * SCOPES_B_STRIDE) % U8_MOD).unwrap_or(0);
        *px = [r, g, b];
    }

    let handle = std::thread::Builder::new()
        .name("s73-scopes-small-stack".to_owned())
        .stack_size(SCOPES_STACK_BYTES)
        .spawn(move || {
            let pool = rayon::ThreadPoolBuilder::new()
                .num_threads(SCOPES_RAYON_THREADS)
                .stack_size(SCOPES_RAYON_STACK_BYTES)
                .build()
                .expect("build small-stack Rayon pool");
            pool.install(|| {
                compute_frame_scopes(
                    &rgb,
                    SCOPES_TEST_W,
                    SCOPES_TEST_H,
                    AwbAlgorithm::WeightedGrayWorld,
                )
            })
        })
        .expect("spawn small-stack scopes thread");

    let scopes = handle
        .join()
        .expect("small-stack scopes thread must not overflow")
        .expect("compute_frame_scopes must succeed");
    let total_luma: u64 = scopes.luma_histogram.iter().map(|&c| u64::from(c)).sum();
    assert_eq!(total_luma, pixel_count as u64);
    assert_eq!(scopes.waveform_columns.len(), WAVEFORM_COLUMN_COUNT);
    assert!(scopes.dynamic_range_stops.is_finite());
    assert!(scopes.mean_luma_ire.is_finite());
}

fn assert_prioritized_warmup_slots(pipeline: &FilmicComputePipeline) {
    assert!(pipeline.is_specialized_kernel_ready(
        LOG_MODE_STANDARD,
        false,
        TONEMAP_MODE_AGX,
        RECIPE_INPUT_RGB
    ));
    assert!(pipeline.is_specialized_kernel_ready(
        LOG_MODE_STANDARD,
        false,
        TONEMAP_MODE_AGX,
        RECIPE_INPUT_RAW
    ));
    assert!(
        pipeline
            .kernels()
            .bayer_prepare_hlrecon_p0_gm
            .is_initialized()
    );
    assert!(
        pipeline
            .kernels()
            .bayer_prepare_hlrecon_p1_gm
            .is_initialized()
    );
    assert!(
        pipeline
            .kernels()
            .bayer_prepare_hlrecon_p2_gm
            .is_initialized()
    );
    assert!(pipeline.kernels().bayer_prepare_hlrecon_p0.is_initialized());
    assert!(pipeline.kernels().bayer_prepare_hlrecon_p1.is_initialized());
    assert!(pipeline.kernels().bayer_prepare_hlrecon_p2.is_initialized());
    assert!(pipeline.kernels().demosaic_rcd.is_initialized());
    assert!(pipeline.kernels().blur_buffer.is_initialized());
    assert!(pipeline.kernels().luma_histogram.is_initialized());
    assert!(!pipeline.kernels().preview_downsample.is_initialized());
    assert!(!pipeline.kernels().preview_downsample_rgb8.is_initialized());

    // Secondary & heavy capture kernels compile lazily on first use (batched cache flush).
    assert!(!pipeline.is_specialized_kernel_ready(
        LOG_MODE_STANDARD,
        true,
        TONEMAP_MODE_AGX,
        RECIPE_INPUT_RGB
    ));
    assert!(!pipeline.is_specialized_kernel_ready(
        LOG_MODE_STANDARD,
        true,
        TONEMAP_MODE_AGX,
        RECIPE_INPUT_RAW
    ));
    assert!(!pipeline.kernels().auto_ca.is_initialized());
    assert!(!pipeline.kernels().denoise_vst_atrous_p0.is_initialized());
    assert!(!pipeline.kernels().multiscale_pyramid_p0.is_initialized());
    assert!(!pipeline.kernels().capture_deconv_rl_p2.is_initialized());

    for niche_tm in [
        TONEMAP_MODE_SIGMOID,
        TONEMAP_MODE_ACES,
        TONEMAP_MODE_REINHARD,
    ] {
        assert!(!pipeline.is_specialized_kernel_ready(
            LOG_MODE_STANDARD,
            false,
            niche_tm,
            RECIPE_INPUT_RAW
        ));
        assert!(!pipeline.is_specialized_kernel_ready(
            LOG_MODE_STANDARD,
            true,
            niche_tm,
            RECIPE_INPUT_RAW
        ));
    }
    assert!(!pipeline.is_specialized_kernel_ready(
        LOG_MODE_ACESCCT,
        false,
        TONEMAP_MODE_AGX,
        RECIPE_INPUT_RAW
    ));
    assert!(!pipeline.kernels().demosaic_rcd_dual.is_initialized());
    assert!(!pipeline.kernels().capture_deconv_rl_p0.is_initialized());
    assert!(!pipeline.kernels().frame_transform.is_initialized());
    assert!(!pipeline.kernels().film_grade_capture.is_initialized());
    assert!(!pipeline.kernels().film_grade_preview.is_initialized());
}

#[test]
fn s73_1_precomputed_shader_bundle_blake3_and_prioritized_warmup() {
    let t0 = std::time::Instant::now();
    let digest_a = filmic_shader_bundle_blake3();
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1_000.0;
    let digest_b = filmic_shader_bundle_blake3();

    assert_ne!(digest_a, [0_u8; 32], "bundle BLAKE3 must be non-zero");
    assert_eq!(digest_a, digest_b, "bundle BLAKE3 must be deterministic");
    assert!(
        elapsed_ms < MAX_PRECOMPUTED_HASH_MS,
        "precomputed shader bundle hash must return in < {MAX_PRECOMPUTED_HASH_MS} ms (took {elapsed_ms:.3} ms)"
    );

    let mut hasher = blake3::Hasher::new();
    for kernel in embedded::ALL_KERNELS {
        hasher.update(kernel.name.as_bytes());
        for point_idx in 0..kernel.point_count {
            let source = (kernel.render_point)(point_idx)
                .unwrap_or_else(|e| panic!("failed to render {}[{point_idx}]: {e}", kernel.name));
            hasher.update(source.as_bytes());
        }
    }
    let runtime_digest = *hasher.finalize().as_bytes();
    assert_eq!(
        digest_a, runtime_digest,
        "build-time PRECOMPUTED_SHADER_BUNDLE_BLAKE3 must match runtime ALL_KERNELS digest byte-for-byte"
    );

    let temp_dir = tempfile::tempdir().expect("tempdir");
    let cache_path = temp_dir.path().join("s73_prioritized_vk_cache.bin");
    let Ok(cold_ctx) = gpu_compute::vulkan::Context::builder()
        .pipeline_cache_path(&cache_path)
        .shader_bundle_blake3(digest_a)
        .build()
    else {
        return;
    };
    let pipeline = FilmicComputePipeline::new(Arc::new(cold_ctx)).expect("init pipeline");
    let warmed = pipeline.warmup_capture_pipelines();
    assert_eq!(
        warmed, EXPECTED_PRIORITIZED_WARMUP_COUNT,
        "expected {EXPECTED_PRIORITIZED_WARMUP_COUNT} prioritized warmup kernels (< {LEGACY_UNPRIORITIZED_WARMUP_COUNT}), got {warmed}"
    );
    assert_prioritized_warmup_slots(&pipeline);
}
