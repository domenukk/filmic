use dng_io::{BayerCfa, DngGainMapOpcode, XTransCfaPattern, pack_dng_gain_maps_for_gpu};

use super::*;
use crate::{
    constants::{CFA_U16_MAX_F32, f32_round_u16},
    prepare_hlrecon::{BayerPrepareHlreconConfig, cpu_prepare_and_hlrecon_bayer},
};

const WIDE_W: usize = 192;
const WIDE_H: usize = 168;
const WIDE_WB: [f32; 3] = [1.85, 1.00, 1.45];
const WARM_SUNSET: [f32; 3] = [1.45, 0.82, 0.34];
const COOL_SKY: [f32; 3] = [0.36, 0.84, 1.28];
const WIDE_BOOST: f32 = 2.15;
const CORE_3CH_BOOST: f32 = 3.20;
#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
const MAX_GPU_CPU_DIFF: f32 = 3.0e-4;

fn sunset_gradient_rgb(x: usize, width: usize) -> [f32; 3] {
    let u = (simd::usize_to_f32(x) / simd::usize_to_f32(width.saturating_sub(1).max(1)))
        .clamp(0.0, 1.0);
    std::array::from_fn(|c| WARM_SUNSET[c] * (1.0 - u) + COOL_SKY[c] * u)
}

fn build_wide_clipped_mosaic(cfa: HlreconMosaicCfa, include_3ch_core: bool) -> Vec<f32> {
    let mut out = vec![0.0_f32; WIDE_W * WIDE_H];
    let (cx, cy) = (WIDE_W / 2, WIDE_H / 2);
    for y in 0..WIDE_H {
        let dy = y.abs_diff(cy);
        for x in 0..WIDE_W {
            let dx = x.abs_diff(cx);
            let dist_sq = dx * dx + dy * dy;
            let boost = if include_3ch_core && dist_sq <= 20 * 20 {
                CORE_3CH_BOOST
            } else if dist_sq <= 48 * 48 {
                WIDE_BOOST
            } else {
                1.0
            };
            let base = sunset_gradient_rgb(x, WIDE_W);
            let ch = cfa.color_idx_at(x, y);
            let sensor = (base[ch] * boost / WIDE_WB[ch]).clamp(0.0, 1.0);
            out[y * WIDE_W + x] = sensor * WIDE_WB[ch];
        }
    }
    out
}

fn sample_block_rgb(cfa: HlreconMosaicCfa, buf: &[f32], (cx, cy): (usize, usize)) -> [f32; 3] {
    let blk = cfa.block_size();
    let x0 = (cx / blk) * blk;
    let y0 = (cy / blk) * blk;
    let (mut s, mut n) = ([0.0_f32; 3], [0.0_f32; 3]);
    for dy in 0..blk {
        for dx in 0..blk {
            let ch = cfa.color_idx_at(x0 + dx, y0 + dy);
            s[ch] += buf[(y0 + dy) * WIDE_W + (x0 + dx)];
            n[ch] += 1.0;
        }
    }
    std::array::from_fn(|k| s[k] / n[k].max(1.0))
}

#[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
fn open_test_gpu() -> crate::RawDevelopGpuPipeline {
    use std::sync::Arc;
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
    let device: Arc<dyn gpu_compute::ComputeDevice> =
        if let Ok(vk) = gpu_compute::vulkan::Context::builder().build() {
            Arc::new(vk)
        } else {
            Arc::new(gpu_compute::wgpu::WgpuDevice::new().expect("GPU compute device"))
        };
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(
        gpu_compute::vulkan::Context::builder()
            .build()
            .expect("Vulkan compute device"),
    );
    crate::RawDevelopGpuPipeline::new(device).expect("compile RawDevelopGpuPipeline")
}

#[test]
fn unclipped_mosaics_are_exact_zero_ulp_identity_for_bayer_and_xtrans() {
    let xtrans = XTransCfaPattern::FUJIFILM_DEFAULT;
    for cfa in [
        HlreconMosaicCfa::Bayer(BayerCfa::Rggb),
        HlreconMosaicCfa::XTrans(xtrans),
    ] {
        let cfg = HlreconPyramidConfig {
            width: 48,
            height: 36,
            cfa,
            wb_gains_rgb: WIDE_WB,
            clip_threshold_frac: HLRECON_CLIP_THRESHOLD_FRAC,
            hlrecon: HlreconConfig::DEFAULT,
        };
        let mut src = vec![0.0_f32; 48 * 36];
        for (i, v) in src.iter_mut().enumerate() {
            let (x, y) = (i % 48, i / 48);
            let ch = cfa.color_idx_at(x, y);
            *v = 0.72 * WIDE_WB[ch] * (0.2 + 0.8 * (simd::usize_to_f32(x) / 48.0));
        }
        assert!(!mosaic_has_clipped_highlights(&cfg, &src));
        let out = cpu_reconstruct_highlights_pyramid(&cfg, &src);
        for (a, b) in src.iter().zip(out.iter()) {
            assert_eq!(a.to_bits(), b.to_bits(), "expected exact 0-ULP identity");
        }
    }
}

#[test]
fn pyramid_recovers_96px_blown_sunset_and_3ch_core_across_bayer_and_xtrans() {
    let cases = [
        HlreconMosaicCfa::Bayer(BayerCfa::Rggb),
        HlreconMosaicCfa::Bayer(BayerCfa::Bggr),
        HlreconMosaicCfa::Bayer(BayerCfa::Grbg),
        HlreconMosaicCfa::Bayer(BayerCfa::Gbrg),
        HlreconMosaicCfa::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT),
        HlreconMosaicCfa::XTrans(XTransCfaPattern::FUJIFILM_DEFAULT.shifted(2, 5)),
    ];
    #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
    let gpu = Some(open_test_gpu());

    for cfa in cases {
        let cfg = HlreconPyramidConfig {
            width: WIDE_W,
            height: WIDE_H,
            cfa,
            wb_gains_rgb: WIDE_WB,
            clip_threshold_frac: HLRECON_CLIP_THRESHOLD_FRAC,
            hlrecon: HlreconConfig::DEFAULT,
        };
        let src = build_wide_clipped_mosaic(cfa, false);
        let cpu = cpu_reconstruct_highlights_pyramid(&cfg, &src);
        assert!(cpu.iter().all(|v| v.is_finite() && *v >= 0.0));

        let cy = WIDE_H / 2;
        let warm_rgb = sample_block_rgb(cfa, &cpu, (60, cy));
        let mid_rgb = sample_block_rgb(cfa, &cpu, (96, cy));
        let cool_rgb = sample_block_rgb(cfa, &cpu, (132, cy));
        let rb_warm = warm_rgb[0] / warm_rgb[2].max(1.0e-5);
        let rb_mid = mid_rgb[0] / mid_rgb[2].max(1.0e-5);
        let rb_cool = cool_rgb[0] / cool_rgb[2].max(1.0e-5);
        assert!(
            rb_warm > 1.45 && rb_warm > rb_mid && rb_mid > rb_cool && rb_cool < 0.85,
            "{cfa:?}: expected smooth warm->cool interior chroma: {rb_warm:.3} > {rb_mid:.3} > {rb_cool:.3}"
        );
        assert!(
            warm_rgb[0] > 2.05 && cool_rgb[2] > 1.70,
            "{cfa:?}: expected over-clip highlight recovery: warm={warm_rgb:?}, cool={cool_rgb:?}"
        );

        let src_3ch = build_wide_clipped_mosaic(cfa, true);
        let cpu_3ch = cpu_reconstruct_highlights_pyramid(&cfg, &src_3ch);
        let core_rgb = sample_block_rgb(cfa, &cpu_3ch, (WIDE_W / 2, cy));
        assert!(
            core_rgb
                .iter()
                .all(|v| v.is_finite() && *v >= WIDE_WB[0] * 0.85),
            "{cfa:?}: unexpected 3-ch core={core_rgb:?}"
        );

        #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
        if let Some(ref pipe) = gpu {
            let gpu_out = pipe
                .reconstruct_highlights_pyramid(&cfg, &src_3ch)
                .expect("GPU pyramid highlight reconstruction");
            let max_diff = cpu_3ch
                .iter()
                .zip(gpu_out.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                max_diff < MAX_GPU_CPU_DIFF,
                "{cfa:?}: GPU/CPU pyramid max_diff={max_diff:.6} exceeds {MAX_GPU_CPU_DIFF}"
            );
        }
    }
}

#[test]
fn bayer_prepare_auto_upgrades_wide_clusters_with_and_without_gain_map_gpu_parity() {
    let src_f32 = build_wide_clipped_mosaic(HlreconMosaicCfa::Bayer(BayerCfa::Rggb), false);
    let black = 64.0_f32;
    let span = CFA_U16_MAX_F32 - black;
    let raw_u16: Vec<u16> = src_f32
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            let ch = HlreconMosaicCfa::Bayer(BayerCfa::Rggb).color_idx_at(i % WIDE_W, i / WIDE_W);
            f32_round_u16(
                black + (v / WIDE_WB[ch]).clamp(0.0, 1.0) * span,
                CFA_U16_MAX_F32,
            )
        })
        .collect();
    let gm = DngGainMapOpcode {
        top: 0,
        left: 0,
        bottom: WIDE_H,
        right: WIDE_W,
        plane: 0,
        planes: 1,
        row_pitch: 1,
        col_pitch: 1,
        points_v: 3,
        points_h: 3,
        map_spacing_v: 0.5,
        map_spacing_h: 0.5,
        map_origin_v: 0.0,
        map_origin_h: 0.0,
        map_planes: 1,
        gains: vec![1.6, 1.3, 1.6, 1.3, 1.0, 1.3, 1.6, 1.3, 1.6],
    };
    let gm_slice = [gm];
    assert!(pack_dng_gain_maps_for_gpu(&gm_slice, WIDE_W, WIDE_H).is_some());

    #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
    let pipe = open_test_gpu();

    for op2 in [&[][..], &gm_slice[..]] {
        let cfg = BayerPrepareHlreconConfig {
            width: WIDE_W,
            height: WIDE_H,
            cfa: BayerCfa::Rggb,
            phase_black_levels: [black; 4],
            phase_white_levels: [CFA_U16_MAX_F32; 4],
            wb_gains_rgb: WIDE_WB,
            kappa_rgb: [1.0; 3],
            opcode_list_2: op2,
            hot_pixel_filter: false,
            highlight_recon: true,
        };
        let cpu = cpu_prepare_and_hlrecon_bayer(&cfg, &raw_u16);
        let warm = sample_block_rgb(
            HlreconMosaicCfa::Bayer(BayerCfa::Rggb),
            &cpu,
            (60, WIDE_H / 2),
        );
        let cool = sample_block_rgb(
            HlreconMosaicCfa::Bayer(BayerCfa::Rggb),
            &cpu,
            (132, WIDE_H / 2),
        );
        assert!(
            warm[0] / warm[2] > 1.35 && cool[0] / cool[2] < 0.90,
            "op2_len={}: warm={warm:?}, cool={cool:?}",
            op2.len()
        );

        #[cfg(all(feature = "gpu", not(target_arch = "wasm32")))]
        {
            let gpu = pipe
                .prepare_and_hlrecon_bayer(&cfg, &raw_u16)
                .expect("GPU prepare");
            let max_diff = cpu
                .iter()
                .zip(gpu.iter())
                .map(|(a, b)| (a - b).abs())
                .fold(0.0_f32, f32::max);
            assert!(
                max_diff < MAX_GPU_CPU_DIFF,
                "op2_len={} Bayer wide GPU/CPU diff={max_diff:.6}",
                op2.len()
            );
        }
    }
}

#[test]
fn plan_gpu_strips_enforces_both_cfa_and_l0_budgets_for_odd_dims() {
    let odd_cfg = HlreconPyramidConfig::bayer(4097, 2047, BayerCfa::Rggb, WIDE_WB);
    let budget_32m: u64 = 32 * 1024 * 1024;
    assert!(odd_cfg.cfa_binding_bytes().expect("odd cfa") <= budget_32m);
    assert!(odd_cfg.l0_binding_bytes().expect("odd l0") > budget_32m);
    let odd_strips = odd_cfg
        .plan_gpu_strips(budget_32m)
        .expect("4097x2047 must split under 32 MiB L0 budget");
    assert!(odd_strips.len() >= 2);
    for s in &odd_strips {
        let (sb_cfa, sb_l0) = s.binding_bytes(4097, odd_cfg.cfa, odd_cfg.hlrecon.mode);
        assert!(sb_cfa <= budget_32m && sb_l0 <= budget_32m);
    }

    let knife_cfg = HlreconPyramidConfig::bayer(4097, 12, BayerCfa::Rggb, WIDE_WB);
    let knife_budget: u64 = 196_680;
    assert!(knife_cfg.cfa_binding_bytes().expect("knife cfa") <= knife_budget);
    assert!(knife_cfg.l0_binding_bytes().expect("knife l0") > knife_budget);
    let knife_strips = knife_cfg
        .plan_gpu_strips(knife_budget)
        .expect("4097x12 must split when L0 exceeds CFA-fitting budget");
    assert!(knife_strips.len() >= 2);
    for s in &knife_strips {
        let (sb_cfa, sb_l0) = s.binding_bytes(4097, knife_cfg.cfa, knife_cfg.hlrecon.mode);
        assert!(sb_cfa <= knife_budget && sb_l0 <= knife_budget);
    }
    assert!(odd_cfg.plan_gpu_strips(1024).is_none());
}
