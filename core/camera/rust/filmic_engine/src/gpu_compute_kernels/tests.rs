use gpu_compute::KernelId;

use super::*;

const TEST_DIM_W: u32 = 32;
const TEST_DIM_H: u32 = 16;
const TEST_TIME_SEC: f32 = 1.25;
const FLOAT_EPSILON: f32 = 1e-5;
const F16_POS_ZERO: u16 = 0x0000;
const F16_NEG_ZERO: u16 = 0x8000;
const F16_MIN_SUBNORMAL: u16 = 0x0001;
const F16_ONE: u16 = 0x3C00;
const F16_HALF: u16 = 0x3800;
const F16_NEG_TWO: u16 = 0xC000;
const F16_POS_INF: u16 = 0x7C00;
const F16_NEG_INF: u16 = 0xFC00;
const F16_NAN: u16 = 0x7E00;
const EXPECTED_F16_MIN_SUBNORMAL: f32 = 5.960_464_5e-8;
const EXPECTED_PUSH_CONSTANTS_BYTES: usize = 128;

#[test]
fn test_push_constants_bitfield_packing_and_layout() {
    assert_eq!(size_of::<PushConstants>(), EXPECTED_PUSH_CONSTANTS_BYTES);
    let default_pc = PushConstants::default();
    assert_eq!(default_pc.is_raw(), 1);
    assert_eq!(default_pc.lut_enabled(), 0);
    assert_eq!(default_pc.grain_seed.to_bits(), 0.0_f32.to_bits());
    assert_eq!(default_pc.aperture_blades(), 0);
    assert_eq!(default_pc.flare_streak_tint(), 0);

    for peaking_color in 0..=3 {
        for log_mode in 0..=2 {
            for tonemap_mode in 0..=3 {
                for bool_mask in 0..32_u8 {
                    let zebra = (bool_mask & 1) != 0;
                    let lut = (bool_mask & 2) != 0;
                    let is_raw = i32::from((bool_mask & 4) != 0);
                    let false_color = (bool_mask & 8) != 0;
                    let waveform = (bool_mask & 16) != 0;
                    for &mono_filter in crate::recipe::MonoContrastFilter::all() {
                        let recipe = FilmRecipe {
                            peaking_color: crate::recipe::FocusPeakingColor::from_code(
                                peaking_color,
                            ),
                            overlays: crate::recipe::MonitoringOverlays {
                                zebra_stripes_enabled: zebra,
                                false_color_enabled: false_color,
                                waveform_enabled: waveform,
                            },
                            log_mode: crate::recipe::SensorLogMode::from_code(log_mode),
                            tonemap_mode: crate::recipe::TonemapMode::from_code(tonemap_mode),
                            is_raw: crate::recipe::RecipeInputDomain::from_code(is_raw),
                            mono_contrast_filter: mono_filter,
                            aperture_blades: crate::optics::ApertureBladeCount::Six,
                            flare_streak_tint: crate::optics::AnamorphicCoating::MagentaSciFi,
                            desqueeze_ratio: crate::optics::AnamorphicDesqueeze::Desqueeze1_50x,
                            framing_mask: crate::optics::FramingAspectRatio::Ratio2_39x1,
                            framing_mask_mode: crate::optics::FramingMaskOpacity::Matte75,
                            lens_distortion_amount: 0.15,
                            lens_distortion_k2: -0.05,
                            darkroom_toner: crate::color_science::toning::DarkroomToner::Cyanotype,
                            toner_intensity: 0.75,
                            toner_balance: -0.25,
                            hd_gamma: 1.25,
                            hd_toe: 0.40,
                            hd_shoulder: -0.30,
                            ..FilmRecipe::default()
                        };
                        let pc = create_push_constants(
                            TEST_DIM_W,
                            TEST_DIM_H,
                            &recipe,
                            TEST_TIME_SEC,
                            lut,
                        );
                        assert_eq!(pc.peaking_color(), peaking_color);
                        assert_eq!(pc.zebra_stripes_enabled(), i32::from(zebra));
                        assert_eq!(pc.log_mode(), log_mode);
                        assert_eq!(pc.lut_enabled(), i32::from(lut));
                        assert_eq!(pc.tonemap_mode(), tonemap_mode);
                        assert_eq!(pc.is_raw(), is_raw);
                        assert_eq!(pc.false_color_enabled(), i32::from(false_color));
                        assert_eq!(pc.waveform_enabled(), i32::from(waveform));
                        assert_eq!(pc.mono_contrast_filter(), mono_filter.code());
                        assert_eq!(pc.aperture_blades(), 6);
                        assert_eq!(pc.flare_streak_tint(), 2);
                        assert_eq!(pc.desqueeze_ratio(), 3);
                        assert_eq!(pc.framing_mask(), 4);
                        assert_eq!(pc.framing_mask_mode(), 1);
                        assert_eq!(pc.chemical_toner(), 3);
                        assert!((pc.toner_intensity() - 0.75).abs() < 1e-3);
                        assert!((pc.toner_balance() - (-0.25)).abs() < 1e-3);
                        assert!((pc.hd_gamma() - 1.25).abs() < 1e-3);
                        assert!((pc.hd_toe() - 0.40).abs() < 2e-2);
                        assert!((pc.hd_shoulder() - (-0.30)).abs() < 2e-2);
                        assert!((pc.lens_distortion_k1() - 0.15).abs() < 1e-3);
                        assert!((pc.lens_distortion_k2() - (-0.05)).abs() < 1e-3);
                    }
                }
            }
        }
    }
}

#[test]
fn test_blur_push_constants_and_film_sim_uniforms() {
    let horiz = BlurPushConstants::horizontal(TEST_DIM_W, TEST_DIM_H);
    assert_eq!(horiz.direction_x, 1);
    assert_eq!(horiz.direction_y, 0);

    let vert = BlurPushConstants::vertical(TEST_DIM_W, TEST_DIM_H);
    assert_eq!(vert.direction_x, 0);
    assert_eq!(vert.direction_y, 1);

    let def_uniforms = FilmSimUniforms::default();
    assert!((def_uniforms.saturation - 1.0).abs() < FLOAT_EPSILON);
    assert!((def_uniforms.color_matrix[0] - 1.0).abs() < FLOAT_EPSILON);
    assert!((def_uniforms.color_matrix[5] - 1.0).abs() < FLOAT_EPSILON);
    assert!((def_uniforms.color_matrix[10] - 1.0).abs() < FLOAT_EPSILON);
}

#[test]
fn test_bayer_and_rgb_float_conversions() {
    let raw_u8 = [0u8, u8::MAX];
    let mut dst_u8 = [0.0_f32; 2];
    fill_bayer_floats(&mut dst_u8, &raw_u8, false);
    assert!(dst_u8[0].abs() < FLOAT_EPSILON);
    assert!((dst_u8[1] - 1.0).abs() < FLOAT_EPSILON);

    let mut raw_u16 = Vec::new();
    raw_u16.extend_from_slice(&0u16.to_le_bytes());
    raw_u16.extend_from_slice(&u16::MAX.to_le_bytes());
    let mut dst_u16 = [0.0_f32; 2];
    fill_bayer_floats(&mut dst_u16, &raw_u16, true);
    assert!(dst_u16[0].abs() < FLOAT_EPSILON);
    assert!((dst_u16[1] - 1.0).abs() < FLOAT_EPSILON);

    let rgb_in = [0u8, 128, u8::MAX, u8::MAX, 0, 64];
    let mut rgba_pixels = [[0.0_f32; 4]; 2];
    fill_rgb_floats(&mut rgba_pixels, &rgb_in);
    assert!((rgba_pixels[0][3] - OPAQUE_ALPHA).abs() < FLOAT_EPSILON);
    assert!((rgba_pixels[1][0] - 1.0).abs() < FLOAT_EPSILON);

    let srgb_out = rgba_f32_to_srgb8(&[[-0.5, 0.0, 1.0, 1.0], [1.5, 0.5, 0.0, 1.0]]);
    assert_eq!(srgb_out[0], 0);
    assert_eq!(srgb_out[1], 0);
    assert_eq!(srgb_out[2], u8::MAX);
    assert_eq!(srgb_out[3], u8::MAX);

    // Exercise SIMD blocks, non-divisible remainders, over-allocated buffers, and parallel threshold:
    for count in [0usize, 1, 7, 8, 9, 19, 16_395] {
        // 1. 8-bit Bayer (with extra trailing bytes in raw_bytes)
        let u8_src: Vec<u8> = (0..(count + 13))
            .map(|i| u8::try_from((i * 37) % 256).unwrap_or(0))
            .collect();
        let mut u8_dst = vec![-1.0_f32; count];
        fill_bayer_floats_typed(&mut u8_dst, &u8_src, BayerSampleDepth::U8);
        for (idx, &got) in u8_dst.iter().enumerate() {
            let expected = bayer_u8_to_f32(u8_src[idx]);
            assert!(
                (got - expected).abs() < FLOAT_EPSILON,
                "u8 bayer mismatch at {idx}/{count}: got {got}, expected {expected}"
            );
        }

        // 2. 16-bit LE Bayer (with extra trailing samples in raw_bytes)
        let mut u16_src = Vec::with_capacity((count + 11) * BYTES_PER_U16);
        for i in 0..(count + 11) {
            let val = u16::try_from((i * 257) % 65536).unwrap_or(0);
            u16_src.extend_from_slice(&val.to_le_bytes());
        }
        let mut u16_dst = vec![-1.0_f32; count];
        fill_bayer_floats_typed(&mut u16_dst, &u16_src, BayerSampleDepth::U16Le);
        let (u16_samples, _) = u16_src.as_chunks::<BYTES_PER_U16>();
        for (idx, &got) in u16_dst.iter().enumerate() {
            let expected = bayer_u16_le_to_f32(u16_samples[idx]);
            assert!(
                (got - expected).abs() < FLOAT_EPSILON,
                "u16 bayer mismatch at {idx}/{count}: got {got}, expected {expected}"
            );
        }

        // 3. RGB8 -> RgbaPixel and RgbaPixel -> sRGB8 roundtrip & clamping
        let rgb_src: Vec<u8> = (0..((count + 9) * RGB_CHANNELS))
            .map(|i| u8::try_from((i * 53) % 256).unwrap_or(0))
            .collect();
        let mut rgba_dst = vec![[0.0_f32; RGBA_CHANNELS]; count];
        fill_rgb_floats(&mut rgba_dst, &rgb_src);
        let (rgb_triples, _) = rgb_src.as_chunks::<RGB_CHANNELS>();
        for (idx, &got) in rgba_dst.iter().enumerate() {
            let expected = rgb8_to_rgba_f32(rgb_triples[idx]);
            for ch in 0..RGBA_CHANNELS {
                assert!(
                    (got[ch] - expected[ch]).abs() < FLOAT_EPSILON,
                    "rgb8_to_rgba_f32 mismatch at pixel {idx}/{count} ch {ch}"
                );
            }
        }
        let roundtrip_srgb = rgba_f32_to_srgb8(&rgba_dst);
        assert_eq!(roundtrip_srgb, &rgb_src[..(count * RGB_CHANNELS)]);
    }
}

#[test]
fn test_f16_to_f32_and_rgba_f16_to_srgb8() {
    assert_eq!(f16_to_f32(F16_POS_ZERO).to_bits(), 0.0_f32.to_bits());
    assert_eq!(f16_to_f32(F16_NEG_ZERO).to_bits(), (-0.0_f32).to_bits());
    assert!(
        (f16_to_f32(F16_MIN_SUBNORMAL) - EXPECTED_F16_MIN_SUBNORMAL).abs() < 1e-12,
        "subnormal f16 conversion mismatch"
    );
    assert!((f16_to_f32(F16_ONE) - 1.0).abs() < FLOAT_EPSILON);
    assert!((f16_to_f32(F16_HALF) - 0.5).abs() < FLOAT_EPSILON);
    assert!((f16_to_f32(F16_NEG_TWO) - (-2.0)).abs() < FLOAT_EPSILON);
    assert!(f16_to_f32(F16_POS_INF).is_infinite() && f16_to_f32(F16_POS_INF).is_sign_positive());
    assert!(f16_to_f32(F16_NEG_INF).is_infinite() && f16_to_f32(F16_NEG_INF).is_sign_negative());
    assert!(f16_to_f32(F16_NAN).is_nan());

    assert_eq!(f32_to_f16(0.0), F16_POS_ZERO);
    assert_eq!(f32_to_f16(1.0), F16_ONE);
    assert_eq!(f32_to_f16(0.5), F16_HALF);
    assert_eq!(f32_to_f16(-2.0), F16_NEG_TWO);
    assert_eq!(f32_to_f16(f32::INFINITY), F16_POS_INF);
    assert_eq!(f32_to_f16(f32::NEG_INFINITY), F16_NEG_INF);

    for &val in &[0.0_f32, 0.125, -0.375, 1.5, -2.25, 0.001] {
        let encoded = f32_to_f16(val);
        let decoded = f16_to_f32(encoded);
        assert!(
            (decoded - val).abs() < 1e-3,
            "f16 roundtrip mismatch for {val}"
        );
    }

    let halves = [F16_ONE, F16_HALF, F16_POS_ZERO, F16_ONE];
    let srgb = rgba_f16_to_srgb8(&halves, 1);
    assert_eq!(srgb, vec![u8::MAX, 128, 0]);

    // Test SIMD block + remainder + over-allocated staging buffer for rgba_f16_to_srgb8:
    for pixel_count in [0usize, 1, 7, 8, 11, 23] {
        let mut padded_halves = Vec::with_capacity((pixel_count + 16) * RGBA_CHANNELS);
        let mut expected_srgb = Vec::with_capacity(pixel_count * RGB_CHANNELS);
        for i in 0..(pixel_count + 16) {
            let r_u8 = u8::try_from((i * 19) % 256).unwrap_or(0);
            let g_u8 = u8::try_from((i * 73) % 256).unwrap_or(0);
            let b_u8 = u8::try_from((i * 151) % 256).unwrap_or(0);
            let pixel_halves = [
                f32_to_f16(f32::from(r_u8) * INV_U8_MAX_F32),
                f32_to_f16(f32::from(g_u8) * INV_U8_MAX_F32),
                f32_to_f16(f32::from(b_u8) * INV_U8_MAX_F32),
                F16_ONE,
            ];
            padded_halves.extend_from_slice(&pixel_halves);
            if i < pixel_count {
                expected_srgb.extend_from_slice(&rgba_f16_to_srgb8_pixel(pixel_halves));
            }
        }
        let actual_srgb = rgba_f16_to_srgb8(&padded_halves, pixel_count);
        assert_eq!(
            actual_srgb, expected_srgb,
            "rgba_f16_to_srgb8 mismatch for pixel_count={pixel_count} with padded staging buffer"
        );
    }
}

#[test]
fn test_expand_shader_for_all_dialects() {
    for dialect in [
        wgsl_tmpl::TargetDialect::Vulkan,
        wgsl_tmpl::TargetDialect::WebGpu,
    ] {
        let base = embedded::bayer_denoise::TEST_MATRIX[0]
            .expand_for(dialect)
            .expect("bayer_denoise template should expand for dialect");
        let expanded = expand_shader_for_dialect(base.source, dialect)
            .expect("bayer_denoise source should expand for dialect");
        assert!(!expanded.source.is_empty());
    }
}

fn assert_dispatch_workgroup(name: &str, actual: [u32; 3], declared: [u32; 3]) {
    assert_eq!(
        actual, declared,
        "{name}: dispatch workgroup size must match the shader's @workgroup_size, otherwise \
         grid() under-dispatches and leaves rows of the image unprocessed"
    );
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) static TEST_TEMP_DEVICE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// `@workgroup_size(X, Y, Z)` parsed structurally from the expanded WGSL AST via `naga`.
#[cfg(not(target_arch = "wasm32"))]
fn declared_wg_width_height(name: &str, source: &str) -> [u32; 3] {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{name}: expanded WGSL must parse via naga: {e}"));
    module.entry_points.first().map_or_else(
        || panic!("{name}: shader must declare a compute entry point"),
        |ep| ep.workgroup_size,
    )
}

#[cfg(not(target_arch = "wasm32"))]
fn assert_lazy_kernel_workgroup(name: &str, lazy_kernel: &LazyComputeKernel, declared: [u32; 3]) {
    let actual = lazy_kernel
        .kernel()
        .unwrap_or_else(|e| panic!("{name} must compile: {e}"))
        .workgroup_size();
    assert_dispatch_workgroup(name, actual, declared);
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn test_buffer_mode_kernels_dispatch_with_reflected_workgroup_sizes() {
    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let device = pipeline.device_arc();
    let kernels = pipeline.kernels();
    let specialized = FilmicKernels::compile_specialized_film_grade_buffer_mode(
        device.as_ref(),
        false,
        0,
        false,
        0,
        1,
    )
    .expect("specialized buffer-mode film_grade_image must compile");

    assert_dispatch_workgroup(
        "passthrough",
        kernels.passthrough.workgroup_size(),
        embedded::passthrough::WORKGROUP_SIZE,
    );
    assert_dispatch_workgroup(
        "rgb8_codec",
        kernels.rgb8_codec.workgroup_size(),
        embedded::rgb8_codec::WORKGROUP_SIZE,
    );
    assert_dispatch_workgroup(
        "film_grade_specialized_buf",
        specialized.workgroup_size(),
        embedded::film_grade_image::WORKGROUP_SIZE,
    );

    let bayer_cal_0 = embedded::bayer_calibrate::TEST_MATRIX[0]
        .expand_for(wgsl_tmpl::TargetDialect::Vulkan)
        .expect("expand bayer_calibrate[0]");
    let bayer_cal_1 = embedded::bayer_calibrate::TEST_MATRIX[1]
        .expand_for(wgsl_tmpl::TargetDialect::Vulkan)
        .expect("expand bayer_calibrate[1]");
    let lazy_cases = [
        (
            "bayer_calibrate",
            &kernels.bayer_calibrate,
            declared_wg_width_height("bayer_calibrate", bayer_cal_0.as_str()),
        ),
        (
            "bayer_calibrate_gain_map",
            &kernels.bayer_calibrate_gain_map,
            declared_wg_width_height("bayer_calibrate_gain_map", bayer_cal_1.as_str()),
        ),
        (
            "bayer_denoise",
            &kernels.bayer_denoise,
            embedded::bayer_denoise::WORKGROUP_SIZE,
        ),
        (
            "demosaic",
            &kernels.demosaic,
            embedded::demosaic::WORKGROUP_SIZE,
        ),
        (
            "blur_buffer",
            &kernels.blur_buffer,
            embedded::blur_buffer::WORKGROUP_SIZE,
        ),
        (
            "film_grade_preview",
            &kernels.film_grade_preview,
            embedded::film_grade_image::WORKGROUP_SIZE,
        ),
        (
            "film_grade_capture",
            &kernels.film_grade_capture,
            embedded::film_grade_image::WORKGROUP_SIZE,
        ),
        (
            "frame_transform",
            &kernels.frame_transform,
            embedded::frame_transform::WORKGROUP_SIZE,
        ),
        (
            "preview_downsample",
            &kernels.preview_downsample,
            embedded::preview_downsample::WORKGROUP_SIZE,
        ),
        (
            "preview_downsample_rgb8",
            &kernels.preview_downsample_rgb8,
            embedded::preview_downsample::WORKGROUP_SIZE,
        ),
    ];
    for (name, lazy_kernel, declared) in lazy_cases {
        assert_lazy_kernel_workgroup(name, lazy_kernel, declared);
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn test_vulkan_preview_image_shader_compiles_with_reflected_workgroup_size() {
    let Some((device, _)) = crate::pipeline::grading::shared_compute_device() else {
        return;
    };
    let Some(ctx) = device
        .as_any()
        .downcast_ref::<gpu_compute::vulkan::Context>()
    else {
        return;
    };
    let blur = ctx
        .kernel_builder()
        .id(kernel_ids::BLUR)
        .template(&embedded::blur::Params {}.template())
        .build()
        .expect("image-mode blur kernel must compile");
    assert_dispatch_workgroup(
        "blur",
        blur.workgroup_size(),
        embedded::blur::WORKGROUP_SIZE,
    );

    for (is_preview, log_mode, lut_enabled, tonemap_mode) in
        [(true, 0, false, 1), (false, 1, true, 0)]
    {
        let params = crate::shaders::specialized_film_grade_params(
            is_preview,
            log_mode,
            i32::from(lut_enabled),
            tonemap_mode,
            1,
            false,
        );
        let spec = ctx
            .kernel_builder()
            .id(kernel_ids::FILM_GRADE_SPECIALIZED)
            .template(&params.template())
            .build()
            .expect("image-mode specialized film_grade_image must compile");
        assert_dispatch_workgroup(
            "film_grade_specialized",
            spec.workgroup_size(),
            embedded::film_grade_image::WORKGROUP_SIZE,
        );
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn test_gpu_bayer_development_covers_every_row() {
    const WIDTH: u32 = 64;
    const HEIGHT: u32 = 48;
    const ROW_BYTES: usize = WIDTH as usize * crate::constants::RGB_CHANNELS;
    const MID_GRAY_RAW: u16 = 0x8000;
    const MIN_ROW_MEAN: f64 = 16.0;
    const MAX_ROW_MEAN_DELTA: f64 = 6.0;

    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let raw: Vec<u8> = std::iter::repeat_n(MID_GRAY_RAW.to_le_bytes(), (WIDTH * HEIGHT) as usize)
        .flatten()
        .collect();
    let developed = pipeline
        .process(&raw, WIDTH, HEIGHT, &FilmRecipe::default(), None)
        .expect("GPU Bayer development must succeed");

    let row_means: Vec<f64> = developed
        .as_chunks::<ROW_BYTES>()
        .0
        .iter()
        .map(|row| {
            let row_len = u32::try_from(row.len()).expect("row length fits in u32");
            row.iter().map(|&v| f64::from(v)).sum::<f64>() / f64::from(row_len)
        })
        .collect();
    assert_eq!(row_means.len(), HEIGHT as usize);
    let reference = row_means[0];
    assert!(
        reference > MIN_ROW_MEAN,
        "uniform mid-gray Bayer input must develop to a visible gray, got mean {reference:.1}"
    );
    for (row, mean) in row_means.iter().enumerate() {
        assert!(
            (mean - reference).abs() <= MAX_ROW_MEAN_DELTA,
            "row {row} mean {mean:.1} deviates from row 0 mean {reference:.1}: \
             the GPU dispatch did not develop every row"
        );
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn test_filmic_kernels_compile_and_specialize_with_gpu_compute() {
    let Some((device, _)) = crate::pipeline::grading::shared_compute_device() else {
        return;
    };
    if device.backend_kind() != gpu_compute::BackendKind::Vulkan {
        return;
    }
    assert_eq!(
        dialect_for_device(device.as_ref()),
        wgsl_tmpl::TargetDialect::Vulkan
    );

    let kernels =
        FilmicKernels::compile(device.as_ref()).expect("FilmicKernels::compile must succeed");
    assert_eq!(kernels.bayer_denoise.id(), KernelId::new("bayer_denoise"));
    assert_eq!(kernels.demosaic.id(), KernelId::new("demosaic"));
    assert_eq!(kernels.passthrough.id(), KernelId::new("passthrough"));
    assert_eq!(kernels.blur.id(), KernelId::new("blur"));
    assert_eq!(kernels.blur_buffer.id(), KernelId::new("blur_buffer"));
    assert_eq!(
        kernels.film_grade_capture.id(),
        KernelId::new("film_grade_capture")
    );
    assert_eq!(
        kernels.film_grade_preview.id(),
        KernelId::new("film_grade_preview")
    );

    for (log_mode, tonemap_mode) in [(1, 2), (0, 1)] {
        let specialized = FilmicKernels::compile_specialized_film_grade(
            device.as_ref(),
            true,
            log_mode,
            true,
            tonemap_mode,
            1,
        )
        .expect("Specialized film_grade_image compilation must succeed");
        assert_eq!(specialized.id(), KernelId::new("film_grade_specialized"));
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn test_vulkan_filmic_kernels_and_compute_pipeline_real_gpu() {
    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };
    let raw_bayer = vec![128u8; (TEST_DIM_W * TEST_DIM_H) as usize];
    let recipe = FilmRecipe {
        halation_amount: 0.25,
        ..FilmRecipe::default()
    };
    let out_raw = pipeline
        .process(&raw_bayer, TEST_DIM_W, TEST_DIM_H, &recipe, None)
        .expect("FilmicComputePipeline::process must succeed");
    assert_eq!(out_raw.len(), (TEST_DIM_W * TEST_DIM_H * 3) as usize);

    let rgb_in = vec![140u8; (TEST_DIM_W * TEST_DIM_H * 3) as usize];
    for is_raw in [
        crate::recipe::RecipeInputDomain::Rgb,
        crate::recipe::RecipeInputDomain::Raw,
    ] {
        let rgb_recipe = FilmRecipe {
            is_raw,
            ..recipe.clone()
        };
        let out_rgb = pipeline
            .process_rgb(&rgb_in, TEST_DIM_W, TEST_DIM_H, &rgb_recipe, None)
            .expect("FilmicComputePipeline::process_rgb must succeed");
        assert_eq!(out_rgb.len(), (TEST_DIM_W * TEST_DIM_H * 3) as usize);
    }
}

#[test]
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
fn test_wgpu_filmic_compute_pipeline_real_gpu() {
    let _guard = TEST_TEMP_DEVICE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Ok(wgpu_dev) = gpu_compute::wgpu::WgpuDevice::new() else {
        return;
    };
    let device: Arc<dyn ComputeDevice> = Arc::new(wgpu_dev);
    let pipeline = FilmicComputePipeline::new(Arc::clone(&device))
        .expect("FilmicComputePipeline::new on WgpuDevice must succeed");

    let raw_bayer = vec![128u8; (TEST_DIM_W * TEST_DIM_H) as usize];
    let recipe = FilmRecipe::default();
    let out_raw = pipeline
        .process(&raw_bayer, TEST_DIM_W, TEST_DIM_H, &recipe, None)
        .expect("WgpuDevice FilmicComputePipeline::process must succeed");
    assert_eq!(out_raw.len(), (TEST_DIM_W * TEST_DIM_H * 3) as usize);

    let rgb_in = vec![140u8; (TEST_DIM_W * TEST_DIM_H * 3) as usize];
    for is_raw in [
        crate::recipe::RecipeInputDomain::Rgb,
        crate::recipe::RecipeInputDomain::Raw,
    ] {
        let rgb_recipe = FilmRecipe {
            is_raw,
            ..FilmRecipe::default()
        };
        let out_rgb = pipeline
            .process_rgb(&rgb_in, TEST_DIM_W, TEST_DIM_H, &rgb_recipe, None)
            .expect("WgpuDevice FilmicComputePipeline::process_rgb must succeed");
        assert_eq!(out_rgb.len(), (TEST_DIM_W * TEST_DIM_H * 3) as usize);
    }
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn bench_startup_time_to_first_preview_frame() {
    const MAX_TIER0_SYNC_SHADERS: usize = 4;

    let _guard = TEST_TEMP_DEVICE_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let Ok(vk_dev) = gpu_compute::vulkan::Context::new() else {
        return;
    };
    let device: Arc<dyn ComputeDevice> = Arc::new(vk_dev);
    let rgb_in = vec![128u8; (TEST_DIM_W * TEST_DIM_H * 3) as usize];

    let compiles_before_cold = device.compile_count();
    let cold_start = std::time::Instant::now();
    let cold_kernels = FilmicKernels::compile_tiered(&device, true)
        .expect("cold FilmicKernels::compile_tiered must succeed");
    let cold_ms = cold_start.elapsed().as_secs_f64() * 1e3;
    let cold_compiles = device.compile_count() - compiles_before_cold;
    const {
        assert!(
            FilmicKernels::TIER0_SHADER_COUNT <= MAX_TIER0_SYNC_SHADERS,
            "Tier-0 must compile at most MAX_TIER0_SYNC_SHADERS shaders synchronously"
        );
    }
    assert_eq!(
        cold_compiles,
        FilmicKernels::TIER0_SHADER_COUNT,
        "cold start must compile exactly the Tier-0 shaders before the first preview frame"
    );
    assert_eq!(
        cold_kernels.tier1_initialized_shader_count(),
        0,
        "Tier-1 capture/effect shaders must remain uncompiled before first preview frame"
    );

    let compiles_before_warm = device.compile_count();
    let warm_start = std::time::Instant::now();
    let warm_pipeline = FilmicComputePipeline::new(Arc::clone(&device))
        .expect("warm FilmicComputePipeline::new must succeed");
    assert!(warm_pipeline.tier0_compiled_shader_count() <= MAX_TIER0_SYNC_SHADERS);
    assert_eq!(warm_pipeline.tier1_initialized_shader_count(), 0);

    let in_buf =
        gpu_compute::TypedBuffer::<RgbaPixel>::storage(&device, (TEST_DIM_W * TEST_DIM_H) as usize)
            .expect("preview input buffer");
    let out_buf =
        gpu_compute::TypedBuffer::<RgbaPixel>::storage(&device, (TEST_DIM_W * TEST_DIM_H) as usize)
            .expect("preview output buffer");
    let pc = create_push_constants(TEST_DIM_W, TEST_DIM_H, &FilmRecipe::default(), 0.0, false);
    let mut stream =
        gpu_compute::CommandStream::recording(Arc::clone(&device)).expect("record preview stream");
    stream
        .dispatch_pushed(
            warm_pipeline.kernels.passthrough.as_ref(),
            warm_pipeline
                .kernels
                .passthrough
                .grid(TEST_DIM_W, TEST_DIM_H),
            &[&in_buf, &out_buf],
            &pc,
        )
        .expect("dispatch first preview frame");
    stream
        .submit_and_wait()
        .expect("submit first preview frame");
    let warm_ms = warm_start.elapsed().as_secs_f64() * 1e3;
    assert_eq!(
        device.compile_count(),
        compiles_before_warm,
        "warm start must reuse the compiled Tier-0 kernels without recompiling"
    );
    eprintln!("time to first preview frame: cold {cold_ms:.2} ms, warm {warm_ms:.2} ms");

    let graded = warm_pipeline
        .process_rgb(
            &rgb_in,
            TEST_DIM_W,
            TEST_DIM_H,
            &FilmRecipe::default(),
            None,
        )
        .expect("process_rgb on warm pipeline");
    assert_eq!(graded.len(), rgb_in.len());
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn untiled_high_res_dispatches_trim_oversized_scratch_pools() {
    const HI_RES_W: u32 = 2560;
    const HI_RES_H: u32 = 1440;
    const HI_RES_PIXELS: usize = (HI_RES_W as usize) * (HI_RES_H as usize);
    const MAX_RETAINED_PIXELS: usize = 1920 * 1080;

    let Some((device, _)) = crate::pipeline::grading::shared_compute_device() else {
        return;
    };
    let pipeline =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new must succeed");

    let rgba_in = vec![[0.25_f32, 0.5_f32, 0.75_f32, 1.0_f32]; HI_RES_PIXELS];
    let packed = pipeline
        .gpu_pack_rgba_f32_to_rgb8_dithered(&rgba_in, HI_RES_W, HI_RES_H)
        .expect("gpu_pack_rgba_f32_to_rgb8_dithered on 2560x1440");
    assert_eq!(packed.len(), HI_RES_PIXELS * 3);
    assert!(
        pipeline.retained_rgb_scratch_max_capacity_for_test() <= MAX_RETAINED_PIXELS,
        "oversized untiled gpu_pack_rgba_f32_to_rgb8_dithered scratch must be trimmed"
    );

    let bayer_in = vec![128_u8; HI_RES_PIXELS];
    let demosaiced = pipeline
        .run_bayer_demosaic_cached(&bayer_in, HI_RES_W, HI_RES_H, &FilmRecipe::default(), None)
        .expect("run_bayer_demosaic_cached on 2560x1440");
    assert_eq!(demosaiced.len(), HI_RES_PIXELS * 3);
    assert!(
        pipeline.retained_rgb_scratch_max_capacity_for_test() <= MAX_RETAINED_PIXELS,
        "oversized untiled run_bayer_demosaic_cached scratch must be trimmed"
    );
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn tiled_scene_linear_pregrade_matches_untiled_across_off_center_seams() {
    const W: u32 = 544;
    const H: u32 = 416;
    const TILED_MAX_BINDING_BYTES: u64 = 320 * 320 * 16;

    let Some((device, _)) = crate::pipeline::grading::shared_compute_device() else {
        return;
    };
    let pipeline =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new must succeed");

    let mut cfa = Vec::with_capacity((W * H) as usize);
    for y in 0..H {
        for x in 0..W {
            #[expect(
                clippy::cast_precision_loss,
                reason = "544x416 coordinates fit exact f32 mantissa"
            )]
            let (fx, fy) = ((x as f32) / (W as f32), (y as f32) / (H as f32));
            let base = 0.08 + 0.55 * fx + 0.25 * fy + 0.06 * (fx * 19.0 + fy * 13.0).sin();
            let gain = match (y & 1, x & 1) {
                (0, 0) => 1.18,
                (1, 1) => 0.86,
                _ => 1.00,
            };
            cfa.push((base * gain).max(0.002));
        }
    }
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        denoise_luma: 0.35,
        denoise_chroma: 0.40,
        capture_sharpening: 0.45,
        chromatic_aberration_amount: 0.50,
        ..FilmRecipe::default()
    };
    let noise = Some(crate::pipeline::dng_opcode::DngNoiseModel::from_iso(400));

    let cfa_pattern = crate::pipeline::cfa::BayerCfa::Rggb;
    let ca_poly = Some(crate::pipeline::raw::estimate_raw_lateral_ca_polynomial(
        &cfa,
        W as usize,
        H as usize,
        cfa_pattern,
    ));
    let untiled = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_ca_poly(
            &cfa,
            (W, H),
            cfa_pattern,
            &recipe,
            noise,
            ca_poly,
        )
        .expect("untiled scene-linear pregrade");
    let tiled = pipeline
        .demosaic_and_deconv_scene_linear_f32_with_limit(
            &cfa,
            (W, H, cfa_pattern),
            &recipe,
            noise,
            ca_poly,
            TILED_MAX_BINDING_BYTES,
        )
        .expect("tiled scene-linear pregrade");
    assert_eq!(untiled.len(), tiled.len());
    let max_diff = untiled
        .iter()
        .zip(tiled.iter())
        .flat_map(|(a, b)| (0..3).map(move |c| (a[c] - b[c]).abs()))
        .fold(0.0_f32, f32::max);
    assert!(
        max_diff <= 1.0e-5,
        "tiled scene-linear pregrade seam drift {max_diff:.7} > 1e-5"
    );
}
