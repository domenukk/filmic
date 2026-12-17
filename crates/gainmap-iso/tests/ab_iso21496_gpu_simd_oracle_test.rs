//! Differential A/B test suite for `gainmap-iso` comparing `gpu-compute` WGSL execution,
//! `wide::f32x8` SIMD execution, an independent `f64` mathematical reference, `jixel::IsoGainMap`
//! metadata serialization, `jxl` (`libjxl/jxl-rs`) container decoding, and `image` Ultra HDR JPEG
//! decoding.

#[cfg(feature = "gpu")]
use gainmap_iso::synthesize_display_gain_map_gpu;
use gainmap_iso::{
    DecodedGainMap, GainMapError, GainMapGamut, IsoGainMapParams, ShoulderHeadroomConfig,
    SynthesizedGainMap, embed_iso21496_in_jpeg, jpeg_has_iso21496_gain_map, parse_jhgm_bundle,
    reconstruct_hdr_linear_rgb, synthesize_display_gain_map_simd,
    synthesize_scene_linear_gain_map_simd,
};

fn reference_f64_display_gain_map(
    rgb8: &[u8],
    width: usize,
    height: usize,
    gamut: GainMapGamut,
    cfg: ShoulderHeadroomConfig,
) -> Vec<u8> {
    let step = if width >= 4 && height >= 4 {
        cfg.downsample_factor.max(1) as usize
    } else {
        1
    };
    let (gw, gh) = (width.div_ceil(step), height.div_ceil(step));
    let [wr, wg, wb] = gamut.luma_weights().map(f64::from);
    let onset = f64::from(cfg.onset_linear);
    let inv_span = 1.0 / (f64::from(cfg.ceiling_linear) - onset);
    let peak_mix = f64::from(cfg.peak_channel_mix);
    let srgb_to_lin = |b: u8| -> f64 {
        let v = f64::from(b) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    let mut out = Vec::with_capacity(gw * gh);
    for gy in 0..gh {
        let (y0, y1) = (gy * step, (gy * step + step).min(height));
        for gx in 0..gw {
            let (x0, x1) = (gx * step, (gx * step + step).min(width));
            let (mut sy, mut sp, mut n) = (0.0_f64, 0.0_f64, 0_u32);
            for py in y0..y1 {
                for px in x0..x1 {
                    let off = (py * width + px) * 3;
                    let (r, g, b) = (
                        srgb_to_lin(rgb8[off]),
                        srgb_to_lin(rgb8[off + 1]),
                        srgb_to_lin(rgb8[off + 2]),
                    );
                    sy += wr * r + wg * g + wb * b;
                    sp += r.max(g).max(b);
                    n += 1;
                }
            }
            let eff = (1.0 - peak_mix) * (sy / f64::from(n)) + peak_mix * (sp / f64::from(n));
            if eff <= onset {
                out.push(0);
            } else {
                let t = ((eff - onset) * inv_span).clamp(0.0, 1.0);
                let ramp = t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped [0.0, 255.0] rounded f64 fits u8"
                )]
                out.push((ramp * 255.0).round() as u8);
            }
        }
    }
    out
}

#[test]
fn ab_gpu_wgsl_vs_f32x8_simd_vs_f64_reference_across_srgb_and_display_p3() {
    // Non-multiple-of-8 dimensions exercise both SIMD 8-lanes and scalar tail + WGSL partial words.
    let (width, height) = (53_u32, 37_u32);
    let mut rgb = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            let red = u8::try_from((x * 255) / (width - 1)).unwrap();
            let green = u8::try_from((y * 255) / (height - 1)).unwrap();
            let blue = u8::try_from(((x + y) * 255) / (width + height - 2)).unwrap();
            rgb.extend_from_slice(&[red, green, blue]);
        }
    }
    let cfg = ShoulderHeadroomConfig::with_headroom_stops(0.85);
    #[cfg(all(
        feature = "gpu",
        any(target_os = "macos", target_os = "ios", target_os = "windows")
    ))]
    let dev: std::sync::Arc<dyn gpu_compute::ComputeDevice> =
        if let Ok(ctx) = gpu_compute::vulkan::Context::builder().build() {
            std::sync::Arc::new(ctx)
        } else {
            std::sync::Arc::new(gpu_compute::wgpu::WgpuDevice::new().unwrap())
        };
    #[cfg(all(
        feature = "gpu",
        not(any(target_os = "macos", target_os = "ios", target_os = "windows"))
    ))]
    let dev: std::sync::Arc<dyn gpu_compute::ComputeDevice> = std::sync::Arc::new(
        gpu_compute::vulkan::Context::builder()
            .build()
            .expect("Vulkan ComputeDevice"),
    );

    for gamut in [GainMapGamut::Srgb, GainMapGamut::DisplayP3] {
        let simd = synthesize_display_gain_map_simd(&rgb, width, height, gamut, cfg).unwrap();
        let ref_f64 =
            reference_f64_display_gain_map(&rgb, width as usize, height as usize, gamut, cfg);
        assert_eq!(simd.gray8.len(), ref_f64.len());
        let max_simd_vs_f64 = simd
            .gray8
            .iter()
            .zip(&ref_f64)
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(
            max_simd_vs_f64 <= 1,
            "SIMD vs f64 reference drifted by {max_simd_vs_f64} LSB on {gamut:?}"
        );
        assert_eq!(simd.gray8[0], 0, "dark corner must have exact 0.0 EV gain");

        #[cfg(feature = "gpu")]
        {
            let gpu = synthesize_display_gain_map_gpu(dev.clone(), &rgb, width, height, gamut, cfg)
                .unwrap()
                .unwrap();
            assert_eq!((gpu.width, gpu.height), (simd.width, simd.height));
            let max_gpu_vs_simd = gpu
                .gray8
                .iter()
                .zip(&simd.gray8)
                .map(|(&a, &b)| a.abs_diff(b))
                .max()
                .unwrap();
            assert!(
                max_gpu_vs_simd <= 1,
                "GPU WGSL vs f32x8 SIMD drifted by {max_gpu_vs_simd} LSB on {gamut:?}"
            );
        }
    }

    // Scene-linear Rec.2020 SIMD gain map: midtones stay strictly 0 while bright 3.0x sun opens.
    let mut scene = vec![[0.18_f32, 0.18, 0.18]; 36 * 12];
    let mut sdr = vec![118_u8; 36 * 12 * 3];
    for px in scene.iter_mut().skip(36 * 8) {
        *px = [3.2, 3.0, 2.8];
    }
    for b in sdr.iter_mut().skip(36 * 8 * 3) {
        *b = 252;
    }
    let sl_gm =
        synthesize_scene_linear_gain_map_simd(&scene, &sdr, 36, 12, 0.0, GainMapGamut::Srgb, cfg)
            .unwrap();
    assert!(sl_gm.gray8[..18 * 3].iter().all(|&g| g == 0));
    assert!(sl_gm.gray8.last().copied().unwrap() > 180);
}

#[test]
fn ab_iso21496_metadata_jixel_jxl_and_ultra_hdr_jpeg_roundtrip() {
    let mut rgb = Vec::with_capacity(32 * 16 * 3);
    for i in 0..(32 * 16) {
        let v = u8::try_from((i * 255) / (32 * 16 - 1)).unwrap();
        rgb.extend_from_slice(&[v, v, v]);
    }
    let gm = synthesize_display_gain_map_simd(
        &rgb,
        32,
        16,
        GainMapGamut::DisplayP3,
        ShoulderHeadroomConfig::with_headroom_stops(1.0),
    )
    .unwrap();

    // 1. Binary ISO/TS 21496-1 rational round-trip via `jixel::IsoGainMap::from_metadata`.
    let iso = gm.to_iso_metadata().unwrap();
    let bytes = iso.to_metadata().unwrap();
    let parsed_iso = jixel::IsoGainMap::from_metadata(&bytes).unwrap();
    assert_eq!(parsed_iso.gain_map_max_n, iso.gain_map_max_n);
    assert_eq!(parsed_iso.gain_map_max_d, iso.gain_map_max_d);
    assert_eq!(
        parsed_iso.alternate_hdr_headroom_n,
        iso.alternate_hdr_headroom_n
    );

    // 2. JPEG XL `jhgm` encode via `jixel` -> decode via `jxl` (`libjxl/jxl-rs`).
    let jxl_gm = gm.to_jixel_gain_map(GainMapGamut::DisplayP3).unwrap();
    let jxl_cfg = jixel::EncodeConfig::default()
        .with_color_encoding(jixel::ColorEncoding::display_p3())
        .with_gain_map(jxl_gm);
    let jxl_bytes = jixel::encode_image(&rgb, 32, 16, &jxl_cfg).unwrap();
    let mut dec = jxl::api::JxlDecoder::new(jxl::api::JxlDecoderOptions::default());
    let mut input = jxl_bytes.as_slice();
    let ev = dec.process(&mut input, None, None).unwrap();
    assert!(matches!(ev, jxl::api::Event::BasicInfo));
    assert_eq!(dec.basic_info().unwrap().size, (32, 16));

    // 3. Ultra HDR JPEG primary rendition decodes pixel-identically via `image`.
    let mut base_jpg = Vec::new();
    jpeg_encoder::Encoder::new(&mut base_jpg, 95)
        .encode(&rgb, 32, 16, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    let ultra_jpg = embed_iso21496_in_jpeg(&base_jpg, &gm).unwrap();
    assert!(jpeg_has_iso21496_gain_map(&ultra_jpg));
    let base_decoded = image::load_from_memory(&base_jpg)
        .unwrap()
        .to_rgb8()
        .into_raw();
    let ultra_decoded = image::load_from_memory(&ultra_jpg)
        .unwrap()
        .to_rgb8()
        .into_raw();
    assert_eq!(base_decoded, ultra_decoded);
}

#[test]
fn typed_gain_map_error_variants_reject_malformed_inputs() {
    // InvalidMetadata: corrupt binary ISO/TS 21496-1 payload.
    assert!(matches!(
        IsoGainMapParams::from_iso21496_bytes(&[0xFF, 0xFF]),
        Err(GainMapError::InvalidMetadata(_))
    ));

    // Container: empty, unsupported version, and truncated JXL `jhgm` bundles, plus non-JPEG input.
    assert!(matches!(
        parse_jhgm_bundle(&[]),
        Err(GainMapError::Container(_))
    ));
    assert!(matches!(
        parse_jhgm_bundle(&[1, 0, 0]),
        Err(GainMapError::Container(_))
    ));
    assert!(matches!(
        parse_jhgm_bundle(&[0, 0, 20, 0, 0]),
        Err(GainMapError::Container(_))
    ));
    let sample_gm = SynthesizedGainMap {
        width: 2,
        height: 2,
        headroom_stops: 1.0,
        gray8: vec![0, 64, 128, 255],
    };
    assert!(matches!(
        embed_iso21496_in_jpeg(b"NOT_A_JPEG_CONTAINER", &sample_gm),
        Err(GainMapError::Container(_))
    ));

    // InvalidDimensions: zero dimensions, unsupported channel count, buffer mismatch, >u16 width.
    let iso_bytes = sample_gm.to_iso_metadata().unwrap().to_metadata().unwrap();
    let params = IsoGainMapParams::from_iso21496_bytes(&iso_bytes).unwrap();
    let valid_decoded_gm = DecodedGainMap {
        width: 2,
        height: 2,
        channels: 1,
        samples: vec![0.0, 0.25, 0.5, 1.0],
        params,
    };
    assert!(matches!(
        reconstruct_hdr_linear_rgb(&[], 0, 4, &valid_decoded_gm, None),
        Err(GainMapError::InvalidDimensions(_))
    ));
    assert!(matches!(
        reconstruct_hdr_linear_rgb(&[[0.5; 3]; 2], 4, 4, &valid_decoded_gm, None),
        Err(GainMapError::InvalidDimensions(_))
    ));
    let bad_channels_gm = DecodedGainMap {
        channels: 2,
        samples: vec![0.5; 8],
        ..valid_decoded_gm.clone()
    };
    assert!(matches!(
        reconstruct_hdr_linear_rgb(&[[0.5; 3]; 4], 2, 2, &bad_channels_gm, None),
        Err(GainMapError::InvalidDimensions(_))
    ));
    let bad_samples_gm = DecodedGainMap {
        samples: vec![0.5; 2],
        ..valid_decoded_gm
    };
    assert!(matches!(
        reconstruct_hdr_linear_rgb(&[[0.5; 3]; 4], 2, 2, &bad_samples_gm, None),
        Err(GainMapError::InvalidDimensions(_))
    ));

    let mut base_jpg = Vec::new();
    jpeg_encoder::Encoder::new(&mut base_jpg, 90)
        .encode(&[128_u8; 8 * 8 * 3], 8, 8, jpeg_encoder::ColorType::Rgb)
        .unwrap();
    let oversize_gm = SynthesizedGainMap {
        width: 70_000,
        height: 1,
        headroom_stops: 1.0,
        gray8: Vec::new(),
    };
    assert!(matches!(
        embed_iso21496_in_jpeg(&base_jpg, &oversize_gm),
        Err(GainMapError::InvalidDimensions(_))
    ));

    // Encoding: truncated gain-map gray8 buffer fails secondary JPEG compression.
    let truncated_gm = SynthesizedGainMap {
        width: 4,
        height: 4,
        headroom_stops: 1.0,
        gray8: vec![0; 2],
    };
    assert!(matches!(
        embed_iso21496_in_jpeg(&base_jpg, &truncated_gm),
        Err(GainMapError::Encoding(_))
    ));
}
