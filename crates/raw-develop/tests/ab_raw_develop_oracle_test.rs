//! Differential A/B oracle tests for `raw-develop`:
//! 1. All 5 `gpu-compute` WGSL compute stages (`bayer_prepare_and_hlrecon`, `auto_ca`,
//!    `demosaic_rcd` + `DUAL_LMMSE`, `denoise_vst_atrous`, `capture_deconv_rl`) vs `wide::f32x8` SIMD.
//! 2. `RCD` and `MHC` demosaicing across all 4 `BayerCfa` layouts vs the external `bayer` crate.
//! 3. `4×4` Quad-Bayer detection & linear remosaicing, auto lateral CA recovery, and multi-frame
//!    subpixel burst alignment, SNR reduction, Wiener ghost rejection, and exposure-bracket HDR fusion.

#[cfg(feature = "gpu")]
use std::sync::Arc;

use dng_io::{BayerCfa, CfaColor, DngNoiseModel};
#[cfg(feature = "gpu")]
use gpu_compute::ComputeDevice;
#[cfg(feature = "gpu")]
use raw_develop::{
    BayerPrepareHlreconConfig, CaptureDeconvConfig, LateralCaPolynomial, RawDevelopGpuPipeline,
    WaveletDenoiseConfig, WaveletScaleMode, apply_auto_ca_cfa_f32_simd, cpu_capture_deconv_rl,
    cpu_denoise_vst_atrous, cpu_prepare_and_hlrecon_bayer,
};
use raw_develop::{
    DemosaicRcdConfig, FrameRadiometricExposure, LinearBurstFrame, cpu_mhc_demosaic_bayer_u16_le,
    cpu_rcd_demosaic_bayer_f32, is_quad_bayer_mosaic, merge_linear_cfa_burst,
    remosaic_quad_bayer_in_place,
};

#[cfg(feature = "gpu")]
fn open_gpu() -> Option<Arc<dyn ComputeDevice>> {
    if let Ok(vk) = gpu_compute::vulkan::Context::builder().build() {
        return Some(Arc::new(vk));
    }
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
    if let Ok(wgpu_dev) = gpu_compute::wgpu::WgpuDevice::new() {
        return Some(Arc::new(wgpu_dev));
    }
    None
}

fn synth_scene_rgb(x: usize, y: usize, w: usize, h: usize) -> [f32; 3] {
    let xf = f32::from(u16::try_from(x).unwrap()) / f32::from(u16::try_from(w).unwrap());
    let yf = f32::from(u16::try_from(y).unwrap()) / f32::from(u16::try_from(h).unwrap());
    let cx = xf - 0.5;
    let cy = yf - 0.5;
    let ring = ((cx * cx + cy * cy).sqrt() * 22.0).sin() * 0.16 + 0.36;
    let edge = if xf > 0.45 && xf < 0.72 && yf > 0.25 && yf < 0.75 {
        0.25
    } else {
        0.0
    };
    [
        (ring * 1.15 + edge + 0.12 * xf).clamp(0.04, 1.4),
        (ring + edge + 0.08 * yf).clamp(0.04, 1.4),
        (ring * 0.85 + edge + 0.10 * (1.0 - xf)).clamp(0.04, 1.4),
    ]
}

fn sample_bayer_u16(w: usize, h: usize, cfa: BayerCfa, black: f32, white: f32) -> Vec<u16> {
    let span = white - black;
    let mut out = vec![0_u16; w * h];
    for y in 0..h {
        let ru = u32::try_from(y).unwrap();
        for x in 0..w {
            let cu = u32::try_from(x).unwrap();
            let rgb = synth_scene_rgb(x, y, w, h);
            let ch = match cfa.color_at(ru, cu) {
                CfaColor::Red => rgb[0],
                CfaColor::Green => rgb[1],
                CfaColor::Blue => rgb[2],
            };
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped [0.0, white <= 65535.0] rounded f32 fits in u16"
            )]
            let code_u16 = (black + ch.min(1.0) * span)
                .round()
                .clamp(0.0, white.min(f32::from(u16::MAX))) as u16;
            out[y * w + x] = code_u16;
        }
    }
    out
}

#[cfg(feature = "gpu")]
#[test]
fn ab_all_five_gpu_wgsl_stages_match_wide_f32x8_simd() {
    let device = open_gpu().expect("Vulkan or WebGPU compute device required");
    let gpu = RawDevelopGpuPipeline::new(device).expect("compile all 5 RAW WGSL shader stages");
    let (w, h) = (48_usize, 36_usize);
    let mut raw_u16 = sample_bayer_u16(w, h, BayerCfa::Rggb, 64.0, 1_023.0);
    // Inject isolated hot pixel + clipped highlight disc to exercise both branches.
    raw_u16[10 * w + 12] = 1_000;
    for y in 16..22 {
        for x in 22..28 {
            raw_u16[y * w + x] = 1_023;
        }
    }

    let prep_cfg = BayerPrepareHlreconConfig {
        width: w,
        height: h,
        cfa: BayerCfa::Rggb,
        phase_black_levels: [64.0, 65.0, 65.5, 64.0],
        phase_white_levels: [1_023.0; 4],
        wb_gains_rgb: [1.75, 1.0, 1.45],
        kappa_rgb: [1.0; 3],
        opcode_list_2: &[],
        hot_pixel_filter: true,
        highlight_recon: true,
    };
    let prep_simd = cpu_prepare_and_hlrecon_bayer(&prep_cfg, &raw_u16);
    let prep_wgsl = gpu.prepare_and_hlrecon_bayer(&prep_cfg, &raw_u16).unwrap();
    let max_prep = prep_simd
        .iter()
        .zip(&prep_wgsl)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_prep < 2.0e-4,
        "prepare+hlrecon GPU vs SIMD drift: {max_prep}"
    );

    let poly = LateralCaPolynomial {
        red_c1_c2: [0.008, -0.002],
        blue_c1_c2: [-0.010, 0.003],
    };
    let (wu, hu) = (u32::try_from(w).unwrap(), u32::try_from(h).unwrap());
    let ca_simd = apply_auto_ca_cfa_f32_simd(&prep_simd, w, h, BayerCfa::Rggb, poly);
    let ca_wgsl = gpu
        .apply_auto_ca(&prep_simd, wu, hu, BayerCfa::Rggb, poly)
        .unwrap();
    let max_ca = ca_simd
        .iter()
        .zip(&ca_wgsl)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(max_ca < 1.0e-5, "auto_ca GPU vs SIMD drift: {max_ca}");

    for iso in [100_u32, 3_200_u32] {
        let rcd_cfg = DemosaicRcdConfig::from_sensor_and_noise(
            wu,
            hu,
            BayerCfa::Rggb,
            (0.0, 0.02, 0.005),
            iso,
            None,
        );
        let rcd_simd = cpu_rcd_demosaic_bayer_f32(&ca_simd, &rcd_cfg).unwrap();
        let rcd_wgsl = gpu.demosaic_rcd(&ca_simd, &rcd_cfg).unwrap();
        let max_rcd = rcd_simd
            .iter()
            .flatten()
            .zip(rcd_wgsl.iter().flatten())
            .map(|(a, b)| (a - b).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_rcd < 1.0e-4,
            "RCD (iso={iso}) GPU vs SIMD drift: {max_rcd}"
        );
    }

    verify_vst_and_deconv_gpu_parity(&gpu, &ca_simd, wu, hu);
}

#[cfg(feature = "gpu")]
fn verify_vst_and_deconv_gpu_parity(
    gpu: &RawDevelopGpuPipeline,
    ca_simd: &[f32],
    wu: u32,
    hu: u32,
) {
    let base_rgb =
        cpu_rcd_demosaic_bayer_f32(ca_simd, &DemosaicRcdConfig::new(wu, hu, BayerCfa::Rggb))
            .unwrap();
    let vst_cfg = WaveletDenoiseConfig::from_noise_model(
        DngNoiseModel::from_iso(1_600),
        0.5,
        0.7,
        0.3,
        WaveletScaleMode::Full5Scale,
    );
    let vst_simd = cpu_denoise_vst_atrous(&base_rgb, wu, hu, &vst_cfg);
    let vst_wgsl = gpu.denoise_vst_atrous(&base_rgb, wu, hu, &vst_cfg).unwrap();
    let max_vst = vst_simd
        .iter()
        .flatten()
        .zip(vst_wgsl.iter().flatten())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_vst < 5.0e-4,
        "5-scale Anscombe VST GPU vs SIMD drift: {max_vst}"
    );

    let rl_cfg = CaptureDeconvConfig::new(0.68, 0.75, 1.8e-4, 2.5e-6);
    let rl_simd = cpu_capture_deconv_rl(&vst_simd, wu, hu, &rl_cfg);
    let rl_wgsl = gpu.capture_deconv_rl(&vst_simd, wu, hu, &rl_cfg).unwrap();
    let max_rl = rl_simd
        .iter()
        .flatten()
        .zip(rl_wgsl.iter().flatten())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_rl < 2.0e-4,
        "4-iter RL deconv GPU vs SIMD drift: {max_rl}"
    );
}

#[test]
fn ab_rcd_and_mhc_match_external_bayer_crate_across_all_four_cfas() {
    let (w, h) = (40_usize, 32_usize);
    let cfa_map = [
        (BayerCfa::Rggb, bayer::CFA::RGGB),
        (BayerCfa::Bggr, bayer::CFA::BGGR),
        (BayerCfa::Grbg, bayer::CFA::GRBG),
        (BayerCfa::Gbrg, bayer::CFA::GBRG),
    ];
    for (our_cfa, ext_cfa) in cfa_map {
        let samples = sample_bayer_u16(w, h, our_cfa, 0.0, 65_535.0);
        let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut ext_rgb16 = vec![0_u8; w * h * 6];
        let mut dst = bayer::RasterMut::new(w, h, bayer::RasterDepth::Depth16, &mut ext_rgb16);
        bayer::run_demosaic(
            &mut std::io::Cursor::new(&raw_le),
            bayer::BayerDepth::Depth16LE,
            ext_cfa,
            bayer::Demosaic::Cubic,
            &mut dst,
        )
        .expect("external bayer crate demosaic");

        let lin_cfa: Vec<f32> = samples.iter().map(|&s| f32::from(s) / 65_535.0).collect();
        let rcd = cpu_rcd_demosaic_bayer_f32(
            &lin_cfa,
            &DemosaicRcdConfig::new(
                u32::try_from(w).unwrap(),
                u32::try_from(h).unwrap(),
                our_cfa,
            ),
        )
        .unwrap();
        let mhc = cpu_mhc_demosaic_bayer_u16_le(
            &raw_le,
            u32::try_from(w).unwrap(),
            u32::try_from(h).unwrap(),
            our_cfa,
            0.0,
            0.0,
            0.0,
        )
        .unwrap();

        let (mut sum_rcd, mut sum_mhc, mut cnt) = (0.0_f64, 0.0_f64, 0_u32);
        for y in 4..(h - 4) {
            for x in 4..(w - 4) {
                let idx = y * w + x;
                for c in 0..3 {
                    let b_off = (idx * 3 + c) * 2;
                    let ext =
                        f64::from(u16::from_ne_bytes([ext_rgb16[b_off], ext_rgb16[b_off + 1]]))
                            / 65_535.0;
                    sum_rcd += (f64::from(rcd[idx][c]) - ext).abs();
                    sum_mhc += (f64::from(mhc[idx * 3 + c]) / 255.0 - ext).abs();
                    cnt += 1;
                }
            }
        }
        let mae_rcd = sum_rcd / f64::from(cnt);
        let mae_mhc = sum_mhc / f64::from(cnt);
        assert!(
            mae_rcd < 0.025,
            "{our_cfa:?} RCD vs external bayer MAE too high: {mae_rcd}"
        );
        assert!(
            mae_mhc < 0.025,
            "{our_cfa:?} MHC vs external bayer MAE too high: {mae_mhc}"
        );
    }
}

#[test]
fn ab_quad_bayer_remosaic_and_burst_alignment_snr_ghost_and_hdr_bracket() {
    // 1. 4x4 Quad-Bayer detection and remosaic converts 4-cell to standard 2x2 Bayer.
    let (qw, qh) = (32_usize, 32_usize);
    let mut quad = vec![0_u16; qw * qh];
    for y in 0..qh {
        for x in 0..qw {
            let color = BayerCfa::Rggb
                .color_at(u32::try_from(y / 2).unwrap(), u32::try_from(x / 2).unwrap());
            quad[y * qw + x] = match color {
                CfaColor::Red => 28_000,
                CfaColor::Green => 16_000,
                CfaColor::Blue => 9_000,
            };
        }
    }
    assert!(is_quad_bayer_mosaic(qw, qh, BayerCfa::Rggb, &quad));
    remosaic_quad_bayer_in_place(qw, qh, BayerCfa::Rggb, [0; 4], [65_535; 4], &mut quad);
    assert!(!is_quad_bayer_mosaic(qw, qh, BayerCfa::Rggb, &quad));
    assert!((i32::from(quad[4 * qw + 4]) - 28_000).abs() < 100);
    assert!((i32::from(quad[4 * qw + 5]) - 16_000).abs() < 100);
    assert!((i32::from(quad[5 * qw + 5]) - 9_000).abs() < 100);
}

#[test]
fn ab_burst_alignment_snr_wiener_ghost_rejection_and_hdr_bracket_merge() {
    let (bw, bh) = (96_usize, 72_usize);
    let clean: Vec<f32> = (0..(bw * bh))
        .map(|i| {
            let rgb = synth_scene_rgb(i % bw, i / bw, bw, bh);
            rgb[(i / bw + i % bw) % 3].clamp(0.1, 0.85)
        })
        .collect();
    let nm = DngNoiseModel::from_iso(800);
    let make_noisy = |seed: u64, shift_x: usize, ghost: bool| -> Vec<f32> {
        let mut s = seed;
        (0..(bw * bh))
            .map(|i| {
                s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let u = f64::from(u32::try_from(s >> 32).unwrap_or(0)) / f64::from(u32::MAX) - 0.5;
                let (x, y) = (i % bw, i / bw);
                let sx = x.saturating_sub(shift_x);
                let base = if ghost && (30..42).contains(&x) && (24..36).contains(&y) {
                    0.92
                } else {
                    clean[y * bw + sx]
                };
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "clamped [-1.0, 1.0] noise converts cleanly from f64 to f32"
                )]
                let noise = (u * 0.03).clamp(-1.0, 1.0) as f32;
                base + noise
            })
            .collect()
    };
    let f0 = make_noisy(11, 0, false);
    let f1 = make_noisy(23, 2, false);
    let f2 = make_noisy(37, 0, true);
    let f3 = make_noisy(53, 0, false);
    let exp = FrameRadiometricExposure::default();
    let burst = [
        LinearBurstFrame {
            cfa_f32: &f0,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(nm),
            exposure: exp,
        },
        LinearBurstFrame {
            cfa_f32: &f1,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(nm),
            exposure: exp,
        },
        LinearBurstFrame {
            cfa_f32: &f2,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(nm),
            exposure: exp,
        },
        LinearBurstFrame {
            cfa_f32: &f3,
            wb_gains_rgb: [1.0; 3],
            noise_model: Some(nm),
            exposure: exp,
        },
    ];
    let merged = merge_linear_cfa_burst(
        &burst,
        u32::try_from(bw).unwrap(),
        u32::try_from(bh).unwrap(),
        BayerCfa::Rggb,
    )
    .expect("merge equal-exposure burst");
    assert!(!merged.is_hdr_bracket);
    let ghost_px = 30 * bw + 36;
    assert!(
        (merged.cfa_f32[ghost_px] - clean[ghost_px]).abs() < 0.03,
        "Wiener ghost rejection preserved ghost: {} vs {}",
        merged.cfa_f32[ghost_px],
        clean[ghost_px]
    );
    let mse = |buf: &[f32]| -> f64 {
        (8..bh - 8)
            .flat_map(|y| (8..bw - 8).map(move |x| y * bw + x))
            .filter(|&i| !((30..42).contains(&(i % bw)) && (24..36).contains(&(i / bw))))
            .map(|i| f64::from(buf[i] - clean[i]).powi(2))
            .sum()
    };
    assert!(
        mse(&merged.cfa_f32) < mse(&f0) * 0.65,
        "multi-frame burst must cut noise variance"
    );
}

#[test]
fn ab_hdr_exposure_bracket_recovers_clipped_highlights() {
    let (bw, bh) = (96_usize, 72_usize);
    let nm = DngNoiseModel::from_iso(800);
    let exp = FrameRadiometricExposure::default();
    let ref_clipped: Vec<f32> = (0..(bw * bh))
        .map(|i| if i % bw > 60 { 1.0 } else { 0.35 })
        .collect();
    let short_unclipped: Vec<f32> = (0..(bw * bh))
        .map(|i| if i % bw > 60 { 0.60 } else { 0.35 * 0.25 })
        .collect();
    let hdr = merge_linear_cfa_burst(
        &[
            LinearBurstFrame {
                cfa_f32: &short_unclipped,
                wb_gains_rgb: [1.0; 3],
                noise_model: Some(nm),
                exposure: FrameRadiometricExposure {
                    exposure_time_s: 0.002,
                    ..exp
                },
            },
            LinearBurstFrame {
                cfa_f32: &ref_clipped,
                wb_gains_rgb: [1.0; 3],
                noise_model: Some(nm),
                exposure: FrameRadiometricExposure {
                    exposure_time_s: 0.008,
                    ..exp
                },
            },
        ],
        u32::try_from(bw).unwrap(),
        u32::try_from(bh).unwrap(),
        BayerCfa::Rggb,
    )
    .expect("merge HDR bracket");
    assert!(hdr.is_hdr_bracket);
    assert!(
        (hdr.cfa_f32[20 * bw + 70] - 2.40).abs() < 0.05,
        "HDR highlight should recover 2.40"
    );
}

#[cfg(feature = "gpu")]
fn dispatch_fused_vst_rec2020(
    device: &Arc<dyn ComputeDevice>,
    rgb: &[[f32; 3]],
    dims: (u32, u32),
    cfg: &WaveletDenoiseConfig,
    rec2020_transform: (&[[f32; 3]; 3], f32),
) -> Vec<[f32; 3]> {
    use gpu_compute::{CommandStream, KernelId, TypedBuffer};
    use raw_develop::{WaveletDenoiseUniforms, shaders::raw_develop_shaders::denoise_vst_atrous};

    const FLAGS_LANE: usize = 3;
    const FLAG_FIRST: u32 = 1 << 1;
    const FLAG_FINAL: u32 = 1 << 2;

    let (w, h) = dims;
    let count = rgb.len();
    let k0 = device
        .compile_template(
            KernelId::new("test_vst_r2020_p0"),
            &denoise_vst_atrous::Params { pass_mode: 0 }.template(),
        )
        .expect("compile vst p0");
    let k1 = device
        .compile_template(
            KernelId::new("test_vst_r2020_p1"),
            &denoise_vst_atrous::Params { pass_mode: 1 }.template(),
        )
        .expect("compile vst p1");
    let rgba_in: Vec<[f32; 4]> = rgb.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    let in_buf = TypedBuffer::<[f32; 4]>::storage_from(device, &rgba_in).expect("in_buf");
    let buf_even = TypedBuffer::<[u32; 2]>::storage(device, count).expect("even");
    let buf_odd = TypedBuffer::<[u32; 2]>::storage(device, count).expect("odd");
    let accum = TypedBuffer::<[f32; 4]>::storage(device, count).expect("accum");
    let out_buf = TypedBuffer::<[f32; 4]>::storage(device, count).expect("out_buf");
    let n_scales = cfg.scale_mode.num_scales().max(1);
    let unis: Vec<_> = (0..n_scales)
        .map(|s| {
            let mut u = cfg.to_gpu_uniforms(w, h, s, Some(rec2020_transform));
            if s == 0 {
                u.dims_step_flags[FLAGS_LANE] |= FLAG_FIRST;
            }
            if s + 1 == n_scales {
                u.dims_step_flags[FLAGS_LANE] |= FLAG_FINAL;
            }
            TypedBuffer::<WaveletDenoiseUniforms>::uniform_from(device, &[u]).expect("vst ubo")
        })
        .collect();
    let mut stream = CommandStream::recording(Arc::clone(device)).expect("stream");
    stream
        .dispatch(
            k0.as_ref(),
            k0.grid(w, h),
            &[&in_buf, &buf_even, &buf_odd, &accum, &out_buf, &unis[0]],
        )
        .expect("vst p0");
    for (s, u) in unis.iter().enumerate() {
        stream.barrier_compute().expect("barrier");
        let (cur_in, cur_out) = if s % 2 == 0 {
            (&buf_even, &buf_odd)
        } else {
            (&buf_odd, &buf_even)
        };
        stream
            .dispatch(
                k1.as_ref(),
                k1.grid(w, h),
                &[&in_buf, cur_in, cur_out, &accum, &out_buf, u],
            )
            .expect("vst p1");
    }
    stream.submit_and_wait().expect("submit vst");
    out_buf
        .with_slice(|s| s[..count].iter().map(|&[r, g, b, _]| [r, g, b]).collect())
        .expect("read vst out")
}

#[cfg(feature = "gpu")]
fn dispatch_fused_deconv_p2_rec2020(
    device: &Arc<dyn ComputeDevice>,
    rgb: &[[f32; 3]],
    dims: (u32, u32),
    rec2020_transform: (&[[f32; 3]; 3], f32),
) -> Vec<[f32; 3]> {
    use gpu_compute::{CommandStream, KernelId, TypedBuffer};
    use raw_develop::{CaptureDeconvUniforms, shaders::raw_develop_shaders::capture_deconv_rl};

    let (w, h) = dims;
    let count = rgb.len();
    let k2 = device
        .compile_template(
            KernelId::new("test_deconv_r2020_p2"),
            &capture_deconv_rl::Params { pass_stage: 2 }.template(),
        )
        .expect("compile deconv p2");
    let rgba_in: Vec<[f32; 4]> = rgb.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
    let in_buf = TypedBuffer::<[f32; 4]>::storage_from(device, &rgba_in).expect("in_buf");
    let dummy = TypedBuffer::<f32>::storage(device, 1).expect("dummy");
    let out_buf = TypedBuffer::<[f32; 4]>::storage(device, count).expect("out_buf");
    let passthrough_cfg = CaptureDeconvConfig::new(0.68, 0.0, 0.0, 0.0);
    let uni = TypedBuffer::<CaptureDeconvUniforms>::uniform_from(
        device,
        &[passthrough_cfg.to_gpu_uniforms(w, h, Some(rec2020_transform))],
    )
    .expect("deconv ubo");
    let mut stream = CommandStream::recording(Arc::clone(device)).expect("stream");
    stream
        .dispatch(
            k2.as_ref(),
            k2.grid(w, h),
            &[&in_buf, &dummy, &dummy, &dummy, &dummy, &out_buf, &uni],
        )
        .expect("deconv p2");
    stream.submit_and_wait().expect("submit p2");
    out_buf
        .with_slice(|s| s[..count].iter().map(|&[r, g, b, _]| [r, g, b]).collect())
        .expect("read deconv out")
}

#[cfg(feature = "gpu")]
#[test]
fn ab_vst_and_deconv_fused_rec2020_guard_out_of_locus_narrowband_blue_led() {
    use dng_io::{guard_out_of_locus_rec2020, guard_out_of_locus_rec2020_in_place_simd};

    const AGGRESSIVE_MAT: [[f32; 3]; 3] = [
        [1.65, -0.25, -0.40],
        [-0.18, 1.32, -0.14],
        [0.04, -0.24, 1.20],
    ];
    const IDENTITY_MAT: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    const GAIN: f32 = 1.25;
    const W: u32 = 16;
    const H: u32 = 16;
    const BLUE_LED: [f32; 3] = [0.01, 0.04, 1.85];
    const IN_GAMUT: [f32; 3] = [0.42, 0.28, 0.21];

    let device = open_gpu().expect("Vulkan or WebGPU compute device required");
    let apply_mat = |rgb: &mut [[f32; 3]], mat: &[[f32; 3]; 3], gain: f32| {
        for px in rgb.iter_mut() {
            let [r, g, b] = *px;
            *px = [
                (mat[0][0] * r + mat[0][1] * g + mat[0][2] * b) * gain,
                (mat[1][0] * r + mat[1][1] * g + mat[1][2] * b) * gain,
                (mat[2][0] * r + mat[2][1] * g + mat[2][2] * b) * gain,
            ];
        }
    };

    // Split frame: left half narrowband 450 nm blue LED (post-matrix R < -0.9), right half in-gamut.
    let led_plane: Vec<[f32; 3]> = (0..(W * H))
        .map(|i| {
            if (i % W) < (W / 2) {
                BLUE_LED
            } else {
                IN_GAMUT
            }
        })
        .collect();
    let vst_cfg = WaveletDenoiseConfig::from_noise_model(
        DngNoiseModel::from_iso(1_600),
        0.4,
        0.5,
        0.2,
        WaveletScaleMode::Full5Scale,
    );
    let mut cpu_vst_unguarded = cpu_denoise_vst_atrous(&led_plane, W, H, &vst_cfg);
    apply_mat(&mut cpu_vst_unguarded, &AGGRESSIVE_MAT, GAIN);
    let mut cpu_vst_guarded = cpu_vst_unguarded.clone();
    guard_out_of_locus_rec2020_in_place_simd(&mut cpu_vst_guarded);
    assert!(cpu_vst_unguarded[0][0] < -0.70);
    assert!(cpu_vst_guarded[0][0] > cpu_vst_unguarded[0][0] * 0.45);

    let gpu_vst = dispatch_fused_vst_rec2020(
        &device,
        &led_plane,
        (W, H),
        &vst_cfg,
        (&AGGRESSIVE_MAT, GAIN),
    );
    let max_vst_err = gpu_vst
        .iter()
        .flatten()
        .zip(cpu_vst_guarded.iter().flatten())
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_vst_err < 5.0e-4,
        "fused VST+Rec.2020 locus guard drift: {max_vst_err}"
    );

    // Extreme overflow & non-finite guard parity through capture_deconv_rl PASS_STAGE == 2.
    let edges: [[f32; 3]; 8] = [
        [-1.0e38, 1.0e-5, 1.0e-5],
        [1.0e38, -1.0e38, 1.0e38],
        [1.0e38, 1.0e38, -1.0e38],
        [f32::NEG_INFINITY, 1.0, 1.0],
        [f32::INFINITY, 1.0, 1.0],
        [f32::NAN, 1.0, 1.0],
        [-0.70, -0.15, 2.0],
        IN_GAMUT,
    ];
    let gpu_p2 = dispatch_fused_deconv_p2_rec2020(&device, &edges, (8, 1), (&IDENTITY_MAT, 1.0));
    for (idx, (&src, &got)) in edges.iter().zip(&gpu_p2).enumerate() {
        let want = guard_out_of_locus_rec2020(src);
        for ch in 0..3 {
            assert!(
                got[ch].is_finite() && want[ch].is_finite(),
                "deconv p2 locus guard emitted non-finite at edge[{idx}][{ch}]: got={} want={}",
                got[ch],
                want[ch]
            );
            let tol = 1.0e-5 * (1.0 + want[ch].abs());
            assert!(
                (got[ch] - want[ch]).abs() <= tol,
                "deconv p2 edge[{idx}][{ch}] mismatch: got={} want={}",
                got[ch],
                want[ch]
            );
        }
    }
}
