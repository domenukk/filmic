//! Differential A/B test suite for `camera-metering` cross-checking the atomic `gpu-compute` WGSL
//! kernel against `wide::f32x8` SIMD (exact integer bin equality), `O(N)` IRE waveform quantiles
//! against full `f64` sorting, Zone V spot metering on both raw `RGB8` and `BMP`, AWB, and
//! grain-immune dual-scale Sobel focus peaking.

use std::io::Cursor;
#[cfg(feature = "gpu")]
use std::sync::Arc;

use camera_metering::{
    AwbMethod, CameraMeteringError, apply_false_color_in_place,
    apply_focus_peaking_from_clean_source, apply_zebra_in_place, calculate_awb_gains,
    compute_focus_peaking_mask, compute_frame_metering, compute_rangefinder_alignment,
    compute_region_sobel_sharpness, compute_spot_meter_exposure_ev, downscale_rgb_for_scopes,
};
#[cfg(feature = "gpu")]
use camera_metering::{
    VECTORSCOPE_CENTER_COORD, VECTORSCOPE_GRID_DIM, accumulate_2d_scopes_counts_gpu,
    compute_2d_scopes_counts_rgb8_simd,
};

#[cfg(feature = "gpu")]
#[test]
fn ab_gpu_wgsl_vs_f32x8_simd_vectorscope_and_rgb_parade_exact_parity() {
    // SMPTE 75% HD bars + skin patch + grayscale on non-multiple-of-8 77x43 frame.
    let palette: [[u8; 3]; 8] = [
        [191, 191, 191],
        [191, 191, 0],
        [0, 191, 191],
        [0, 191, 0],
        [191, 0, 191],
        [191, 0, 0],
        [0, 0, 191],
        [194, 149, 128],
    ];
    let (width, height) = (77_u32, 43_u32);
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let swatch = palette[((x * 8) / width) as usize];
            let gain = 0.4 + 0.6 * (f32::from(u8::try_from(y).unwrap()) / 42.0);
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped [0, 255] fits u8"
            )]
            rgb.extend_from_slice(&swatch.map(|c| (f32::from(c) * gain).round() as u8));
        }
    }

    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
    let dev: Arc<dyn gpu_compute::ComputeDevice> =
        if let Ok(ctx) = gpu_compute::vulkan::Context::builder().build() {
            Arc::new(ctx)
        } else {
            Arc::new(gpu_compute::wgpu::WgpuDevice::new().unwrap())
        };
    #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
    let dev: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(
        gpu_compute::vulkan::Context::builder()
            .build()
            .expect("Vulkan ComputeDevice"),
    );
    let gpu = accumulate_2d_scopes_counts_gpu(dev, &rgb, width, height).unwrap();
    let simd = compute_2d_scopes_counts_rgb8_simd(&rgb, width, height);

    assert_eq!(
        gpu.rgb_parade_counts, simd.rgb_parade_counts,
        "RGB parade must be 0-ULP identical"
    );
    assert_eq!(
        gpu.vectorscope_counts.iter().sum::<u32>(),
        width * height,
        "every pixel must land in exactly one vectorscope bin"
    );
    let center = VECTORSCOPE_CENTER_COORD * VECTORSCOPE_GRID_DIM + VECTORSCOPE_CENTER_COORD;
    assert_eq!(
        gpu.vectorscope_counts[center],
        simd.vectorscope_counts[center]
    );
    assert_eq!(
        gpu.vectorscope_counts, simd.vectorscope_counts,
        "OKab vectorscope GPU vs SIMD"
    );
}

#[test]
fn ab_waveform_quantiles_vs_sorted_f64_bmp_vs_image_spot_meter_awb_and_peaking() {
    // 1. Vertical gradient -> cross-check O(N) waveform quantiles against sorted f64 oracle.
    let (width, height) = (32_u32, 50_u32);
    let mut grad = Vec::with_capacity((width * height * 3) as usize);
    let mut col0_ire = Vec::new();
    for y in 0..height {
        let v = u8::try_from((y * 255) / (height - 1)).unwrap();
        col0_ire.push((f64::from(v) / 255.0) * 100.0);
        for _ in 0..width {
            grad.extend_from_slice(&[v, v, v]);
        }
    }
    col0_ire.sort_by(f64::total_cmp);
    let m = compute_frame_metering(&grad, width, height, AwbMethod::WeightedGrayWorld).unwrap();
    let c0 = &m.waveform_columns[0];
    assert!((f64::from(c0.min_ire) - col0_ire[0]).abs() < 1.0e-3);
    assert!((f64::from(c0.p10_ire) - col0_ire[5]).abs() < 1.0e-3);
    assert!((f64::from(c0.median_ire) - col0_ire[25]).abs() < 1.0e-3);
    assert!((f64::from(c0.p90_ire) - col0_ire[45]).abs() < 1.0e-3);
    assert!((f64::from(c0.max_ire) - col0_ire[49]).abs() < 1.0e-3);
    assert!(m.shadow_clipping_ratio > 0.0 && m.highlight_clipping_ratio > 0.0);
    assert!(m.dynamic_range_stops > 8.0);

    // 2. Spot meter verified identically on both raw RGB8 and an independent `image`-encoded BMP.
    let mut split = vec![0_u8; 33 * 24 * 3];
    for y in 0..24_usize {
        for x in 0..33_usize {
            let v = if x < 16 { 85_u8 } else { 162_u8 };
            let i = (y * 33 + x) * 3;
            split[i..i + 3].copy_from_slice(&[v, v, v]);
        }
    }
    let mut bmp = Vec::new();
    image::RgbImage::from_raw(33, 24, split.clone())
        .unwrap()
        .write_to(&mut Cursor::new(&mut bmp), image::ImageFormat::Bmp)
        .unwrap();
    assert!((compute_spot_meter_exposure_ev(&split, 33, 24, 0.2, 0.5, 0.08) - 1.0).abs() < 0.05);
    assert!((compute_spot_meter_exposure_ev(&bmp, 33, 24, 0.2, 0.5, 0.08) - 1.0).abs() < 0.05);
    assert!((compute_spot_meter_exposure_ev(&bmp, 33, 24, 0.8, 0.5, 0.08) + 1.0).abs() < 0.05);

    // 3. AWB corrects warm cast (boosts blue) + focus peaking fires on sharp edge & aligns.
    let warm = [180_u8, 140, 100].repeat(16 * 16);
    let gains = calculate_awb_gains(&warm, 16, AwbMethod::WeightedGrayWorld, None, 1.0);
    assert!(gains.b > 1.2 && gains.r < 0.85);

    let flat_mask = compute_focus_peaking_mask(&vec![128_u8; 24 * 24 * 3], 24, 24, 0.8);
    assert!(flat_mask.iter().all(|&a| a == 0.0));
    let mut edge_img = vec![30_u8; 24 * 24 * 3];
    for y in 0..24_usize {
        for x in 12..24_usize {
            let off = (y * 24 + x) * 3;
            edge_img[off..off + 3].copy_from_slice(&[235, 235, 235]);
        }
    }
    let edge_mask = compute_focus_peaking_mask(&edge_img, 24, 24, 0.8);
    assert!(edge_mask.iter().any(|&a| a > 0.3));
    let rf = compute_rangefinder_alignment(&edge_img, 24, 24, 0.0, 0.0, 0.02);
    assert!(rf.aligned && rf.current_sharpness > 5.0);

    let mut overlay = edge_img.clone();
    apply_focus_peaking_from_clean_source(&mut overlay, &edge_img, 24, 24, 0.8, 0);
    apply_zebra_in_place(&mut overlay, 24, 24, 0.90, 0.0);
    apply_false_color_in_place(&mut overlay);
    assert_eq!(&overlay[0..3], &[115, 38, 179]);
}

#[test]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    reason = "bounded test image coordinates and 8-bit channels fit cleanly"
)]
fn ab_simd_box_downscale_fixed_waveform_and_sobel_peaking_parity() {
    // 1. Typed error variants on invalid frame dimensions / short buffers.
    assert_eq!(
        compute_frame_metering(&[], 0, 16, AwbMethod::GrayWorld),
        Err(CameraMeteringError::InvalidDimensions {
            width: 0,
            height: 16
        })
    );
    assert_eq!(
        compute_frame_metering(&[0_u8; 10], 4, 4, AwbMethod::GrayWorld),
        Err(CameraMeteringError::BufferTooSmall {
            actual: 10,
            expected: 48
        })
    );

    // 2. Anti-aliased SIMD box downscale eliminates 1px checkerboard aliasing (50/50 -> ~128).
    let (cw, ch) = (100_u32, 60_u32);
    let mut checker = Vec::with_capacity((cw * ch * 3) as usize);
    for y in 0..ch {
        for x in 0..cw {
            let v = if (x + y) % 2 == 0 { 20_u8 } else { 236_u8 };
            checker.extend_from_slice(&[v, v.wrapping_add(1), 255 - v]);
        }
    }
    let (ds, dw, dh) = downscale_rgb_for_scopes(&checker, cw, ch, 25);
    assert_eq!((dw, dh), (25, 15));
    for px in ds.as_chunks::<3>().0 {
        assert!((i32::from(px[0]) - 128).abs() <= 1, "box avg R={}", px[0]);
        assert!((i32::from(px[2]) - 127).abs() <= 1, "box avg B={}", px[2]);
    }

    // 3. Large (> 65,536 px) frame exercises Rayon parallel histogram/waveform path + exact totals.
    let (lw, lh) = (320_u32, 240_u32);
    let mut large = Vec::with_capacity((lw * lh * 3) as usize);
    for y in 0..lh {
        for x in 0..lw {
            let r = ((x * 255) / (lw - 1)) as u8;
            let g = ((y * 255) / (lh - 1)) as u8;
            let b = (((x + y) * 255) / (lw + lh - 2)) as u8;
            large.extend_from_slice(&[r, g, b]);
        }
    }
    let lm = compute_frame_metering(&large, lw, lh, AwbMethod::GrayWorld).unwrap();
    assert_eq!(lm.luma_histogram.iter().sum::<u32>(), lw * lh);
    assert_eq!(lm.red_histogram.iter().sum::<u32>(), lw * lh);
    assert_eq!(lm.waveform_columns.len(), 64);
    for col in &lm.waveform_columns {
        assert!(col.min_ire <= col.p10_ire + 1e-4);
        assert!(col.p10_ire <= col.median_ire + 1e-4);
        assert!(col.median_ire <= col.p90_ire + 1e-4);
        assert!(col.p90_ire <= col.max_ire + 1e-4);
    }

    // 4. SIMD Sobel sharpness (`step_x == 1`) matches scalar strided formula on odd-width frame.
    let (sw, sh) = (37_usize, 29_usize);
    let mut scene = Vec::with_capacity(sw * sh * 3);
    for y in 0..sh {
        for x in 0..sw {
            let v = if x >= 17 && (6..=23).contains(&y) {
                220_u8
            } else {
                40_u8
            };
            scene.extend_from_slice(&[v, v.saturating_sub(5), v.saturating_add(5)]);
        }
    }
    let simd_sharp = compute_region_sobel_sharpness(&scene, sw, sh, 0..sw, 0..sh, (1, 1));
    let mut scalar_sum = 0.0_f64;
    let luma = |x: usize, y: usize| -> f32 {
        let i = (y.min(sh - 1) * sw + x.min(sw - 1)) * 3;
        (0.2126 * f32::from(scene[i])
            + 0.7152 * f32::from(scene[i + 1])
            + 0.0722 * f32::from(scene[i + 2]))
            / 255.0
    };
    for y in 0..sh {
        let (ym, yp) = (y.saturating_sub(1), (y + 1).min(sh - 1));
        for x in 0..sw {
            let (xm, xp) = (x.saturating_sub(1), (x + 1).min(sw - 1));
            let gx = ((luma(xp, ym) + 2.0 * luma(xp, y) + luma(xp, yp))
                - (luma(xm, ym) + 2.0 * luma(xm, y) + luma(xm, yp)))
                * 0.25;
            let gy = ((luma(xm, yp) + 2.0 * luma(x, yp) + luma(xp, yp))
                - (luma(xm, ym) + 2.0 * luma(x, ym) + luma(xp, ym)))
                * 0.25;
            scalar_sum += f64::from((gx.hypot(gy) - 0.012).max(0.0));
        }
    }
    let scalar_sharp = ((scalar_sum / (sw * sh) as f64) as f32 * 320.0).clamp(0.0, 100.0);
    assert!(
        (simd_sharp - scalar_sharp).abs() < 1e-3,
        "SIMD sharpness {simd_sharp} != scalar {scalar_sharp}"
    );
}

#[test]
fn portrait_narrow_rgb_parade_covers_all_64_columns_with_zero_gaps_and_gpu_parity() {
    use camera_metering::{
        RGB_PARADE_COLS, RGB_PARADE_LANE_COUNT, RGB_PARADE_PLANE_BINS, RGB_PARADE_ROWS,
        compute_2d_scopes_counts_rgb8_simd, compute_frame_metering_downscaled,
    };

    const PORTRAIT_THUMB_W: u32 = 120;
    const PORTRAIT_THUMB_H: u32 = 160;
    const LIVE_SCOPE_MAX_DIM: u32 = 64;

    // 1. Portrait 120x160 thumbnail downscaled to max_dim=64 -> 48x64: every single parade column
    //    0..64 in R, G, and B must receive non-zero density (zero empty vertical striping).
    let mut portrait_120x160 =
        Vec::with_capacity((PORTRAIT_THUMB_W as usize) * (PORTRAIT_THUMB_H as usize) * 3);
    for y in 0..PORTRAIT_THUMB_H {
        for x in 0..PORTRAIT_THUMB_W {
            let r = u8::try_from(40 + ((x * 180) / PORTRAIT_THUMB_W)).unwrap_or(128);
            let g = u8::try_from(60 + ((y * 160) / PORTRAIT_THUMB_H)).unwrap_or(128);
            let b = u8::try_from(80 + (((x + y) * 140) / (PORTRAIT_THUMB_W + PORTRAIT_THUMB_H)))
                .unwrap_or(128);
            portrait_120x160.extend_from_slice(&[r, g, b]);
        }
    }
    let metering = compute_frame_metering_downscaled(
        &portrait_120x160,
        PORTRAIT_THUMB_W,
        PORTRAIT_THUMB_H,
        LIVE_SCOPE_MAX_DIM,
        AwbMethod::WeightedGrayWorld,
    );
    assert_eq!(
        metering.rgb_parade_bins.len(),
        RGB_PARADE_LANE_COUNT * RGB_PARADE_PLANE_BINS
    );
    for lane in 0..RGB_PARADE_LANE_COUNT {
        for col in 0..RGB_PARADE_COLS {
            let start = lane * RGB_PARADE_PLANE_BINS + col * RGB_PARADE_ROWS;
            let col_energy: f32 = metering.rgb_parade_bins[start..start + RGB_PARADE_ROWS]
                .iter()
                .copied()
                .sum();
            assert!(
                col_energy > 0.0,
                "portrait 120x160 -> 48x64 RGB parade lane {lane} col {col} has empty vertical gap!"
            );
        }
    }

    // 2. Direct narrow portrait frames (48x64 3:4, 36x64 9:16, 17x41 odd): exact height samples
    //    per column across all 64 columns, and 0-ULP GPU vs SIMD parity.
    for (w, h) in [(48_u32, 64_u32), (36_u32, 64_u32), (17_u32, 41_u32)] {
        let mut rgb = Vec::with_capacity((w as usize) * (h as usize) * 3);
        for y in 0..h {
            for x in 0..w {
                let r = u8::try_from((x * 255) / w.max(1)).unwrap_or(0);
                let g = u8::try_from((y * 255) / h.max(1)).unwrap_or(0);
                let b = u8::try_from((x * 7 + y * 13) % 256).unwrap_or(0);
                rgb.extend_from_slice(&[r, g, b]);
            }
        }
        let simd = compute_2d_scopes_counts_rgb8_simd(&rgb, w, h);
        for lane in 0..RGB_PARADE_LANE_COUNT {
            for col in 0..RGB_PARADE_COLS {
                let start = lane * RGB_PARADE_PLANE_BINS + col * RGB_PARADE_ROWS;
                let col_sum: u32 = simd.rgb_parade_counts[start..start + RGB_PARADE_ROWS]
                    .iter()
                    .sum();
                assert_eq!(
                    col_sum, h,
                    "{w}x{h} lane {lane} col {col} must have exact {h} vertical samples (got {col_sum})"
                );
            }
        }
        #[cfg(feature = "gpu")]
        {
            #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
            let dev: Arc<dyn gpu_compute::ComputeDevice> =
                if let Ok(ctx) = gpu_compute::vulkan::Context::builder().build() {
                    Arc::new(ctx)
                } else {
                    Arc::new(gpu_compute::wgpu::WgpuDevice::new().unwrap())
                };
            #[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
            let dev: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(
                gpu_compute::vulkan::Context::builder()
                    .build()
                    .expect("Vulkan ComputeDevice"),
            );
            let gpu = accumulate_2d_scopes_counts_gpu(dev, &rgb, w, h).unwrap();
            assert_eq!(
                gpu.rgb_parade_counts, simd.rgb_parade_counts,
                "{w}x{h} GPU vs SIMD narrow RGB parade must be 0-ULP identical"
            );
            assert_eq!(
                gpu.vectorscope_counts, simd.vectorscope_counts,
                "{w}x{h} GPU vs SIMD vectorscope must be 0-ULP identical"
            );
        }
    }
}
