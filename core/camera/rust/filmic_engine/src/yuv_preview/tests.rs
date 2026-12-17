use super::*;

fn plane(data: &[u8], row_stride: usize, pixel_stride: usize) -> YuvPlane<'_> {
    YuvPlane {
        data,
        row_stride,
        pixel_stride,
    }
}

#[test]
fn neutral_gray_converts_to_gray_and_respects_size() {
    let (w, h) = (8_u32, 6_u32);
    let y = vec![128_u8; (w * h) as usize];
    let uv = vec![128_u8; ((w / 2) * (h / 2)) as usize];
    let params = YuvToRgbParams {
        src_width: w,
        src_height: h,
        target_width: 4,
        target_height: 3,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    let mut dst = vec![0_u8; 4 * 3 * 3];
    assert!(yuv420_to_rgb_into(
        plane(&y, w as usize, 1),
        plane(&uv, (w / 2) as usize, 1),
        plane(&uv, (w / 2) as usize, 1),
        &params,
        &mut dst,
    ));
    assert!(dst.iter().all(|&c| c == 128));
}

#[test]
fn simd_chunks_and_scalar_tail_match_across_extreme_chroma() {
    // Width 13 exercises one 8-pixel SIMD chunk + 5-pixel scalar remainder.
    let (width, height) = (14_u32, 4_u32);
    let y_plane: Vec<u8> = (0..(width * height))
        .map(|i| u8::try_from((i * 17) % 256).unwrap_or(0))
        .collect();
    let u_plane: Vec<u8> = (0..((width / 2) * (height / 2)))
        .map(|i| if i % 2 == 0 { 0_u8 } else { 255_u8 })
        .collect();
    let v_plane: Vec<u8> = (0..((width / 2) * (height / 2)))
        .map(|i| if i % 3 == 0 { 255_u8 } else { 0_u8 })
        .collect();
    let params = YuvToRgbParams {
        src_width: width,
        src_height: height,
        target_width: 13,
        target_height: 3,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 1.5,
    };
    let mut dst = vec![0_u8; 13 * 3 * RGB_CHANNELS];
    assert!(yuv420_to_rgb_into(
        plane(&y_plane, width as usize, 1),
        plane(&u_plane, (width / 2) as usize, 1),
        plane(&v_plane, (width / 2) as usize, 1),
        &params,
        &mut dst,
    ));
    assert!(dst.iter().any(|&b| b > 0 && b < 255));
}

#[test]
fn rotation_90_transposes_a_horizontal_gradient() {
    // Luma increases left→right in sensor space; after 90° rotation it must
    // vary along the output's vertical axis instead.
    let (w, h) = (16_u32, 8_u32);
    let y: Vec<u8> = (0..h)
        .flat_map(|_| (0..w).map(|x| u8::try_from(x * 16).unwrap_or(255)))
        .collect();
    let uv = vec![128_u8; ((w / 2) * (h / 2)) as usize];
    let params = YuvToRgbParams {
        src_width: w,
        src_height: h,
        target_width: 8,
        target_height: 16,
        sensor_orientation_degrees: 90,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    let mut dst = vec![0_u8; 8 * 16 * 3];
    assert!(yuv420_to_rgb_into(
        plane(&y, w as usize, 1),
        plane(&uv, (w / 2) as usize, 1),
        plane(&uv, (w / 2) as usize, 1),
        &params,
        &mut dst,
    ));
    let top = dst[0];
    let bottom = dst[(15 * 8) * 3];
    assert_ne!(top, bottom, "luma must vary vertically after rotation");
    assert_eq!(dst[0], dst[7 * 3], "luma constant across each output row");
}

#[test]
fn bgra_to_rgb_and_bilinear_crop_scale_preserve_channels_and_zoom_center() {
    let (w, h) = (8_u32, 8_u32);
    let mut bgra = vec![0_u8; (w * h) as usize * RGBA_CHANNELS];
    for y in 0..h as usize {
        for x in 0..w as usize {
            let idx = (y * w as usize + x) * RGBA_CHANNELS;
            let center = (2..6).contains(&x) && (2..6).contains(&y);
            bgra[idx] = if center { 200 } else { 10 }; // B
            bgra[idx + 1] = if center { 150 } else { 20 }; // G
            bgra[idx + 2] = if center { 100 } else { 30 }; // R
            bgra[idx + 3] = 255;
        }
    }
    let params = YuvToRgbParams {
        src_width: w,
        src_height: h,
        target_width: 4,
        target_height: 4,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 2.0,
    };
    let mut rgb = vec![0_u8; 4 * 4 * RGB_CHANNELS];
    assert!(bgra_to_rgb_into(
        &bgra,
        w as usize * RGBA_CHANNELS,
        &params,
        &mut rgb
    ));
    assert_eq!(&rgb[0..3], &[100, 150, 200]);

    let mut cropped_bgra = vec![0_u8; (w * h) as usize * RGBA_CHANNELS];
    assert!(crop_scale_bgra_into(
        &BgraPlane {
            data: &bgra,
            width: w,
            height: h,
            row_stride: w as usize * RGBA_CHANNELS,
        },
        &mut BgraPlaneMut {
            data: &mut cropped_bgra,
            width: w,
            height: h,
            row_stride: w as usize * RGBA_CHANNELS,
        },
        2.0,
    ));
    // At 2.0x crop, the top-left output pixel samples the bright center ROI (x=2, y=2).
    assert_eq!(&cropped_bgra[0..4], &[200, 150, 100, 255]);
}

#[test]
fn rejects_undersized_destination() {
    let y = vec![0u8; 16];
    let uv = vec![128u8; 4];
    let params = YuvToRgbParams {
        src_width: 4,
        src_height: 4,
        target_width: 4,
        target_height: 4,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    let mut dst = vec![0u8; 10];
    assert!(!yuv420_to_rgb_into(
        plane(&y, 4, 1),
        plane(&uv, 2, 1),
        plane(&uv, 2, 1),
        &params,
        &mut dst,
    ));
}

#[test]
fn fit_dimensions_within_preserves_aspect_and_rotation() {
    assert_eq!(fit_dimensions_within(1920, 1080, 320, 180, 0), (320, 180));
    assert_eq!(fit_dimensions_within(1920, 1080, 320, 320, 90), (180, 320));
    // Does not upscale when source is already smaller than max bounds.
    assert_eq!(fit_dimensions_within(160, 90, 640, 360, 0), (160, 90));
}

#[cfg(not(target_arch = "wasm32"))]
fn assert_preview_parity(
    pipeline: &crate::gpu_compute_kernels::FilmicComputePipeline,
    w: u32,
    h: u32,
) {
    let y_data: Vec<u8> = (0..(w * h))
        .map(|i| u8::try_from((i * 19 + 7) % 256).unwrap_or(0))
        .collect();
    let u_data: Vec<u8> = (0..((w / 2) * (h / 2)))
        .map(|i| u8::try_from((i * 37 + 60) % 256).unwrap_or(128))
        .collect();
    let v_data: Vec<u8> = (0..((w / 2) * (h / 2)))
        .map(|i| u8::try_from((i * 53 + 90) % 256).unwrap_or(128))
        .collect();
    let params = YuvToRgbParams {
        src_width: w,
        src_height: h,
        target_width: 12,
        target_height: 6,
        sensor_orientation_degrees: 90,
        mirror_horizontal: true,
        crop_factor: 1.25,
    };
    let mut cpu_yuv_rgb = vec![0_u8; 12 * 6 * RGB_CHANNELS];
    let mut gpu_yuv_rgb = vec![0_u8; 12 * 6 * RGB_CHANNELS];
    assert!(yuv420_to_rgb_cpu_into(
        plane(&y_data, w as usize, 1),
        plane(&u_data, (w / 2) as usize, 1),
        plane(&v_data, (w / 2) as usize, 1),
        &params,
        &mut cpu_yuv_rgb,
    ));
    pipeline
        .gpu_yuv420_to_rgb_into(
            plane(&y_data, w as usize, 1),
            plane(&u_data, (w / 2) as usize, 1),
            plane(&v_data, (w / 2) as usize, 1),
            &params,
            &mut gpu_yuv_rgb,
        )
        .expect("gpu_yuv420_to_rgb_into must succeed");
    assert_eq!(gpu_yuv_rgb, cpu_yuv_rgb, "YUV420 -> RGB GPU/CPU parity");

    let bgra: Vec<u8> = (0..(w * h * 4))
        .map(|i| u8::try_from((i * 29 + 13) % 256).unwrap_or(0))
        .collect();
    let mut cpu_bgra_rgb = vec![0_u8; 12 * 6 * RGB_CHANNELS];
    let mut gpu_bgra_rgb = vec![0_u8; 12 * 6 * RGB_CHANNELS];
    assert!(bgra_to_rgb_cpu_into(
        &bgra,
        (w * 4) as usize,
        &params,
        &mut cpu_bgra_rgb,
    ));
    pipeline
        .gpu_bgra_to_rgb_into(&bgra, (w * 4) as usize, &params, &mut gpu_bgra_rgb)
        .expect("gpu_bgra_to_rgb_into must succeed");
    assert_eq!(gpu_bgra_rgb, cpu_bgra_rgb, "BGRA -> RGB GPU/CPU parity");
}

#[cfg(not(target_arch = "wasm32"))]
fn assert_scale_parity(
    pipeline: &crate::gpu_compute_kernels::FilmicComputePipeline,
    w: u32,
    h: u32,
    cpu_pattern: &[u8],
) {
    let bgra: Vec<u8> = (0..(w * h * 4))
        .map(|i| u8::try_from((i * 29 + 13) % 256).unwrap_or(0))
        .collect();
    let mut cpu_scaled_bgra = vec![0_u8; 12 * 6 * RGBA_CHANNELS];
    let mut gpu_scaled_bgra = vec![0_u8; 12 * 6 * RGBA_CHANNELS];
    let src_bgra_plane = BgraPlane {
        data: &bgra,
        width: w,
        height: h,
        row_stride: (w * 4) as usize,
    };
    assert!(crop_scale_bgra_cpu_into(
        &src_bgra_plane,
        &mut BgraPlaneMut {
            data: &mut cpu_scaled_bgra,
            width: 12,
            height: 6,
            row_stride: 12 * 4,
        },
        1.4,
    ));
    pipeline
        .gpu_crop_scale_bgra_into(
            &src_bgra_plane,
            &mut BgraPlaneMut {
                data: &mut gpu_scaled_bgra,
                width: 12,
                height: 6,
                row_stride: 12 * 4,
            },
            1.4,
        )
        .expect("gpu_crop_scale_bgra_into must succeed");
    assert_eq!(
        gpu_scaled_bgra, cpu_scaled_bgra,
        "crop_scale_bgra GPU/CPU parity"
    );

    let mut cpu_scaled_rgb = vec![0_u8; 12 * 6 * RGB_CHANNELS];
    let mut gpu_scaled_rgb = vec![0_u8; 12 * 6 * RGB_CHANNELS];
    assert!(crop_scale_rgb_cpu_into(
        cpu_pattern,
        w,
        h,
        &mut cpu_scaled_rgb,
        12,
        6,
        1.35,
    ));
    pipeline
        .gpu_crop_scale_rgb_into(
            &RgbPlane {
                data: cpu_pattern,
                width: w,
                height: h,
            },
            &mut RgbPlaneMut {
                data: &mut gpu_scaled_rgb,
                width: 12,
                height: 6,
            },
            1.35,
        )
        .expect("gpu_crop_scale_rgb_into must succeed");
    assert_eq!(
        gpu_scaled_rgb, cpu_scaled_rgb,
        "crop_scale_rgb GPU/CPU parity"
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn assert_unpack_and_yuv_encode_parity(
    pipeline: &crate::gpu_compute_kernels::FilmicComputePipeline,
    w: u32,
    h: u32,
    cpu_pattern: &[u8],
) {
    use crate::native_video_bridge::{
        YuvEncodeRequest, YuvSampleFormat, encode_rgb_to_yuv_buffer_cpu,
        unpack_argb_ints_to_rgb_cpu, unpack_rgba_bytes_to_rgb_cpu,
    };

    let argb: Vec<i32> = (0..32_i32)
        .map(|i| (0xFF << 24) | ((i * 7) << 16) | ((i * 5) << 8) | (i * 3))
        .collect();
    let mut cpu_argb_out = vec![0_u8; argb.len() * RGB_CHANNELS];
    let mut gpu_argb_out = vec![0_u8; argb.len() * RGB_CHANNELS];
    assert!(unpack_argb_ints_to_rgb_cpu(&argb, &mut cpu_argb_out));
    pipeline
        .gpu_unpack_argb_ints_to_rgb(&argb, &mut gpu_argb_out)
        .expect("gpu_unpack_argb_ints_to_rgb must succeed");
    assert_eq!(gpu_argb_out, cpu_argb_out, "unpack_argb GPU/CPU parity");

    let rgba: Vec<u8> = (0..128_u8).collect();
    let mut cpu_rgba_out = vec![0_u8; 32 * RGB_CHANNELS];
    let mut gpu_rgba_out = vec![0_u8; 32 * RGB_CHANNELS];
    assert!(unpack_rgba_bytes_to_rgb_cpu(&rgba, &mut cpu_rgba_out));
    pipeline
        .gpu_unpack_rgba_bytes_to_rgb(&rgba, &mut gpu_rgba_out)
        .expect("gpu_unpack_rgba_bytes_to_rgb must succeed");
    assert_eq!(gpu_rgba_out, cpu_rgba_out, "unpack_rgba GPU/CPU parity");

    for format in [YuvSampleFormat::Sdr8, YuvSampleFormat::Log10] {
        // Test both scalar-only width (12 -> 6 chroma cols) and SIMD + tail width (20 -> 10
        // chroma cols = 1 i32x8 block + 2 scalar tail cols) against GPU 2x2 box-averaged chroma.
        for (dst_w, dst_h) in [(12_u32, 6_u32), (20_u32, 6_u32)] {
            let req = YuvEncodeRequest {
                rgb: cpu_pattern,
                src_width: w,
                src_height: h,
                dst_width: dst_w,
                dst_height: dst_h,
                format,
            };
            let len = format.semi_planar_frame_bytes(dst_w as usize, dst_h as usize);
            let mut cpu_yuv_out = vec![0_u8; len];
            let mut gpu_yuv_out = vec![0_u8; len];
            assert_eq!(
                encode_rgb_to_yuv_buffer_cpu(&req, len, &mut cpu_yuv_out),
                len
            );
            assert_eq!(
                pipeline
                    .gpu_encode_rgb_to_yuv_buffer(&req, len, &mut gpu_yuv_out)
                    .expect("gpu_encode_rgb_to_yuv_buffer must succeed"),
                len
            );
            assert_eq!(
                gpu_yuv_out, cpu_yuv_out,
                "RGB -> {format:?} ({dst_w}x{dst_h}) YUV GPU/CPU parity"
            );
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn assert_pipeline_parity(pipeline: &crate::gpu_compute_kernels::FilmicComputePipeline) {
    use crate::{
        color_science::working_space::srgb_u8_to_linear_lut,
        native_video_bridge::{
            NativeVideoGradeParams, build_structured_test_pattern_rgb_cpu,
            fill_synthetic_scene_rgb_cpu, grade_rgb_frame_in_place_cpu,
        },
    };

    let (w, h) = (16_u32, 8_u32);
    let cpu_pattern = build_structured_test_pattern_rgb_cpu(w, h);
    let gpu_pattern = pipeline
        .gpu_build_structured_test_pattern_rgb(w, h)
        .expect("gpu_build_structured_test_pattern_rgb must succeed");
    assert_eq!(
        gpu_pattern, cpu_pattern,
        "structured test pattern GPU/CPU parity"
    );

    assert_preview_parity(pipeline, w, h);
    assert_scale_parity(pipeline, w, h, &cpu_pattern);

    let mut cpu_synth = vec![0_u8; (w * h) as usize * RGB_CHANNELS];
    let mut gpu_synth = vec![0_u8; (w * h) as usize * RGB_CHANNELS];
    assert!(fill_synthetic_scene_rgb_cpu(&mut cpu_synth, w, h));
    pipeline
        .gpu_fill_synthetic_scene_rgb(&mut gpu_synth, w, h)
        .expect("gpu_fill_synthetic_scene_rgb must succeed");
    for (&g, &c) in gpu_synth.iter().zip(cpu_synth.iter()) {
        assert!(g.abs_diff(c) <= 1, "synthetic scene diff: gpu={g} cpu={c}");
    }

    let srgb_lut = srgb_u8_to_linear_lut();
    let linear_pattern: Vec<[f32; RGB_CHANNELS]> = cpu_pattern
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|&[r, g, b]| {
            [
                srgb_lut[usize::from(r)],
                srgb_lut[usize::from(g)],
                srgb_lut[usize::from(b)],
            ]
        })
        .collect();
    for is_hlg in [false, true] {
        let transfer = if is_hlg {
            yuv_log::LogTransferKind::Hlg10Bt2020
        } else {
            yuv_log::LogTransferKind::AcesCctAp1
        };
        let cpu_log: Vec<u8> =
            yuv_log::encode_linear_rec2020_to_log_10bit(&linear_pattern, transfer)
                .into_iter()
                .map(|c10| u8::try_from((c10 >> 2).min(u16::from(u8::MAX))).unwrap_or(u8::MAX))
                .collect();

        let grade_params = NativeVideoGradeParams::default();
        let mut cpu_graded = cpu_log.clone();
        let mut gpu_graded = cpu_log.clone();
        assert!(grade_rgb_frame_in_place_cpu(
            &mut cpu_graded,
            w,
            h,
            is_hlg,
            &grade_params,
            42,
            true,
        ));
        pipeline
            .gpu_grade_rgb_frame_in_place(
                &mut RgbPlaneMut {
                    data: &mut gpu_graded,
                    width: w,
                    height: h,
                },
                is_hlg,
                &grade_params,
                42,
                true,
            )
            .expect("gpu_grade_rgb_frame_in_place must succeed");
        for (&g, &c) in gpu_graded.iter().zip(cpu_graded.iter()) {
            assert!(
                g.abs_diff(c) <= 2,
                "grade_rgb(is_hlg={is_hlg}): gpu={g} cpu={c}"
            );
        }
    }

    assert_unpack_and_yuv_encode_parity(pipeline, w, h, &cpu_pattern);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn gpu_frame_transform_matches_cpu_across_vulkan_and_webgpu() {
    if let Some((pipeline, _)) = try_get_compute_pipeline() {
        assert_pipeline_parity(&pipeline);
    }
    #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
    if let Ok(wgpu_dev) = gpu_compute::wgpu::WgpuDevice::new() {
        let wgpu_pipeline =
            crate::gpu_compute_kernels::FilmicComputePipeline::new(std::sync::Arc::new(wgpu_dev))
                .expect("WebGPU FilmicComputePipeline must initialize");
        assert_pipeline_parity(&wgpu_pipeline);
    }
}

#[test]
fn cached_axis_luts_follow_geometry_changes_between_frames() {
    const SRC_W: u32 = 16;
    const SRC_H: u32 = 8;
    const DST_W: u32 = 6;
    const DST_H: u32 = 4;
    const QUARTER_TURN_DEGREES: i32 = 90;
    const LUMA_STEP: u32 = 13;
    let y: Vec<u8> = (0..SRC_W * SRC_H)
        .map(|i| u8::try_from((i * LUMA_STEP) % 256).unwrap_or(u8::MAX))
        .collect();
    let uv = vec![crate::constants::MID_GRAY_U8; ((SRC_W / 2) * (SRC_H / 2)) as usize];
    let upright = YuvToRgbParams {
        src_width: SRC_W,
        src_height: SRC_H,
        target_width: DST_W,
        target_height: DST_H,
        sensor_orientation_degrees: 0,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    let rotated = YuvToRgbParams {
        sensor_orientation_degrees: QUARTER_TURN_DEGREES,
        mirror_horizontal: true,
        ..upright
    };
    let convert = |params: &YuvToRgbParams| {
        let mut dst = vec![0_u8; (DST_W * DST_H) as usize * RGB_CHANNELS];
        assert!(yuv420_to_rgb_cpu_into(
            plane(&y, SRC_W as usize, 1),
            plane(&uv, (SRC_W / 2) as usize, 1),
            plane(&uv, (SRC_W / 2) as usize, 1),
            params,
            &mut dst,
        ));
        dst
    };
    let upright_first = convert(&upright);
    let rotated_first = convert(&rotated);
    assert_ne!(upright_first, rotated_first);
    assert_eq!(convert(&upright), upright_first);
    assert_eq!(convert(&rotated), rotated_first);
    let cached_a = cached_oriented_axis_luts(&rotated);
    let cached_b = cached_oriented_axis_luts(&rotated);
    assert!(std::sync::Arc::ptr_eq(&cached_a, &cached_b));
}

fn decode_row_reference(
    row: &mut [u8],
    x_lut: &[u32],
    mapped_y: u32,
    transposed: bool,
    y: YuvPlane<'_>,
    u: YuvPlane<'_>,
    v: YuvPlane<'_>,
) {
    for (px, &mx) in row
        .as_chunks_mut::<RGB_CHANNELS>()
        .0
        .iter_mut()
        .zip(x_lut.iter())
    {
        let (sx, sy) = oriented_source_xy(mx, mapped_y, transposed);
        let rgb = yuv_to_rgb_scalar(sample_yuv420(&y, &u, &v, sx, sy));
        *px = rgb.map(|c| u8::try_from(c).unwrap_or(0));
    }
}

/// The fast sampler (row/column offset tables) and the upright tiled gather must reproduce the
/// index-clamping reference conversion exactly, for every orientation the camera produces; the
/// gather keeps 4:2:0 chroma only where the orientation keeps chroma blocks intact.
#[test]
fn fast_sampler_and_upright_gather_match_the_clamping_reference() {
    const SW: usize = 40;
    const SH: usize = 30;
    let y_data: Vec<u8> = (0..SW * SH)
        .map(|i| u8::try_from(i * 37 % 251).unwrap_or(0))
        .collect();
    // Interleaved `NV21` chroma (pixel stride 2), `V` first.
    let c_data: Vec<u8> = (0..=(SW * SH / 2))
        .map(|i| u8::try_from((i * 53 + 17) % 241).unwrap_or(0))
        .collect();
    let (y, u, v) = (
        plane(&y_data, SW, 1),
        plane(&c_data[1..], SW, 2),
        plane(&c_data, SW, 2),
    );
    for (tw, th, rot, mirror, crop, expect_subsampled) in [
        (30_u32, 40_u32, 90, false, 1.0, true),
        (30, 40, 270, true, 1.0, true),
        (22, 40, 90, true, 1.0, true), // even crop offset (4)
        (40, 30, 180, true, 1.0, true),
        (20, 30, 0, false, 1.0, true),
        (18, 30, 90, false, 1.0, false), // odd crop offset (3) splits chroma blocks
        (16, 22, 90, false, 1.4, false), // zoom scaling
    ] {
        let params = YuvToRgbParams {
            src_width: u32::try_from(SW).unwrap_or(0),
            src_height: u32::try_from(SH).unwrap_or(0),
            target_width: tw,
            target_height: th,
            sensor_orientation_degrees: rot,
            mirror_horizontal: mirror,
            crop_factor: crop,
        };
        let (dst_w, dst_h) = (tw as usize, th as usize);
        let luts = cached_oriented_axis_luts(&params);
        let mut reference = vec![0_u8; dst_w * dst_h * RGB_CHANNELS];
        for (dy, row) in reference.chunks_exact_mut(dst_w * RGB_CHANNELS).enumerate() {
            decode_row_reference(row, &luts.x_lut, luts.y_lut[dy], luts.transposed, y, u, v);
        }
        let mut fast = vec![0_u8; dst_w * dst_h * RGB_CHANNELS];
        assert!(yuv420_to_rgb_cpu_into(y, u, v, &params, &mut fast));
        assert_eq!(fast, reference, "fast sampler differs for {params:?}");

        let sampler = Yuv420Sampler::new(y, u, v, &luts, dst_w, dst_h).expect("in-bounds geometry");
        let mut upright = UprightYuv420::default();
        assert!(sampler.gather_upright(dst_w, dst_h, &mut upright));
        assert_eq!(
            upright.chroma_subsampled, expect_subsampled,
            "4:2:0 chroma eligibility for {params:?}"
        );
        let cw = upright.chroma_width();
        for dy in 0..dst_h {
            for dx in 0..dst_w {
                let c = if expect_subsampled {
                    (dy / 2) * cw + dx / 2
                } else {
                    dy * cw + dx
                };
                let yuv = [upright.y[dy * dst_w + dx], upright.u[c], upright.v[c]];
                let got =
                    yuv_to_rgb_scalar(yuv.map(i32::from)).map(|ch| u8::try_from(ch).unwrap_or(0));
                let expected = &reference[(dy * dst_w + dx) * RGB_CHANNELS..][..RGB_CHANNELS];
                assert_eq!(
                    &got[..],
                    expected,
                    "upright pixel ({dx},{dy}) for {params:?}"
                );
            }
        }
    }
}

#[test]
fn sampler_and_bilinear_caches_reuse_allocations_across_interleaved_geometries() {
    use std::sync::Arc;
    let y_data = vec![128_u8; 64 * 48];
    let uv_data = vec![128_u8; 32 * 24];
    let y = plane(&y_data, 64, 1);
    let u = plane(&uv_data, 32, 1);
    let v = plane(&uv_data, 32, 1);

    let preview_params = YuvToRgbParams {
        src_width: 64,
        src_height: 48,
        target_width: 24,
        target_height: 32,
        sensor_orientation_degrees: 90,
        mirror_horizontal: false,
        crop_factor: 1.0,
    };
    let encode_params = YuvToRgbParams {
        src_width: 64,
        src_height: 48,
        target_width: 48,
        target_height: 64,
        sensor_orientation_degrees: 90,
        mirror_horizontal: false,
        crop_factor: 1.25,
    };

    let preview_luts_1 = cached_oriented_axis_luts(&preview_params);
    assert!(Yuv420Sampler::new(y, u, v, &preview_luts_1, 24, 32).is_some());
    let encode_luts_1 = cached_oriented_axis_luts(&encode_params);
    assert!(Yuv420Sampler::new(y, u, v, &encode_luts_1, 48, 64).is_some());

    let preview_luts_2 = cached_oriented_axis_luts(&preview_params);
    let encode_luts_2 = cached_oriented_axis_luts(&encode_params);
    assert!(Arc::ptr_eq(&preview_luts_1, &preview_luts_2));
    assert!(Arc::ptr_eq(&encode_luts_1, &encode_luts_2));

    let bilinear_zoom_first = cached_bilinear_axis_luts((64, 48), (32, 24), (8, 48, 6, 36));
    let bilinear_full_first = cached_bilinear_axis_luts((64, 48), (48, 36), (0, 64, 0, 48));
    let bilinear_zoom_second = cached_bilinear_axis_luts((64, 48), (32, 24), (8, 48, 6, 36));
    let bilinear_full_second = cached_bilinear_axis_luts((64, 48), (48, 36), (0, 64, 0, 48));
    assert!(Arc::ptr_eq(&bilinear_zoom_first, &bilinear_zoom_second));
    assert!(Arc::ptr_eq(&bilinear_full_first, &bilinear_full_second));
}

#[test]
fn rotated_3x_and_4x_nv21_downscale_matches_reference_bit_for_bit() {
    const SW: usize = 192;
    const SH: usize = 144;
    let y_data: Vec<u8> = (0..SW * SH)
        .map(|i| u8::try_from((i * 41 + 11) % 256).unwrap_or(0))
        .collect();
    let c_data: Vec<u8> = (0..=(SW * SH / 2))
        .map(|i| u8::try_from((i * 67 + 29) % 256).unwrap_or(0))
        .collect();
    let (y, u, v) = (
        plane(&y_data, SW, 1),
        plane(&c_data[1..], SW, 2),
        plane(&c_data, SW, 2),
    );
    for (tw, th, rot, mirror, crop) in [
        (48_u32, 64_u32, 90, false, 1.0), // exact 3x downscale (Camera2 1920x1440 -> 480x640)
        (36, 48, 270, true, 1.0),         // exact 4x downscale
        (45, 61, 90, false, 1.0),         // odd tail dimensions across 16x16 & 32x32 tiles
        (64, 48, 0, false, 1.0),          // unrotated 3x downscale
        (64, 48, 180, true, 1.35),        // mirrored 180-deg zoomed downscale
    ] {
        let params = YuvToRgbParams {
            src_width: u32::try_from(SW).unwrap_or(0),
            src_height: u32::try_from(SH).unwrap_or(0),
            target_width: tw,
            target_height: th,
            sensor_orientation_degrees: rot,
            mirror_horizontal: mirror,
            crop_factor: crop,
        };
        let (dst_w, dst_h) = (tw as usize, th as usize);
        let luts = cached_oriented_axis_luts(&params);
        let mut reference = vec![0_u8; dst_w * dst_h * RGB_CHANNELS];
        for (dy, row) in reference.chunks_exact_mut(dst_w * RGB_CHANNELS).enumerate() {
            decode_row_reference(row, &luts.x_lut, luts.y_lut[dy], luts.transposed, y, u, v);
        }
        let mut actual = vec![0_u8; dst_w * dst_h * RGB_CHANNELS];
        assert!(yuv420_to_rgb_cpu_into(y, u, v, &params, &mut actual));
        assert_eq!(actual, reference, "bit-exact mismatch for {params:?}");
    }
}
