//! End-to-end behavioral, GPU↔CPU parity (including `!BUFFER_MODE` live-preview `rgba16float`),
//! 16-bit smooth-ramp framing & 16-bit sRGB input preservation, pyramid airlight,
//! delta-compressed prebaked SPIR-V, essential 6-kernel warmup, and parallel `PqF16` JXL tests
//! for Tracks `S80.1` and `S80.2`.

use std::{collections::BTreeSet, io::Cursor, sync::Arc};

use filmic_engine::{
    batch::{BatchConfig, BatchItemReport, BatchOutputFormat, execute_batch_with_options},
    capture::photo_frame::{
        PhotoFrameStyle,
        cli_framing::{
            FrameAspectArg, FrameCliArgs, FrameRenderContext, FrameStyleArg,
            ResolvedPresetIdentity, develop_and_frame_single_file,
        },
    },
    cli::{
        args::{BatchOutputFormatArg, EmulsionOverrideArgs, OutputBitDepthArg},
        io::{InputImage, SingleDevelopRequest, execute_develop_with_format, process_gpu_rgb},
    },
    color_science::{
        NegativeScanConfig, OutputColorSpace, apply_advanced_color_to_rgb_f32_in_place,
        apply_advanced_color_to_rgb8_in_place,
        local_laplacian::{
            estimate_global_airlight_for_float_plane, estimate_global_airlight_for_rgb8,
        },
    },
    constants::RGB_CHANNELS,
    cpu_reference::{
        cpu_grade_rgb_reference, cpu_grade_rgb_to_rgb_f32,
        cpu_grade_scene_rec2020_plane_with_noise_reference,
    },
    gpu_compute_kernels::{
        FilmSimUniforms, create_push_constants, f16_to_f32, fill_rgb_floats, rgba_f16_to_srgb8,
    },
    gpu_compute_pipeline::{
        FilmicComputePipeline, INACTIVE_ADVANCED_COLOR_WORDS, pack_advanced_color_words,
    },
    recipe::{ColorBalanceThreeWay, DehazeMode, FilmRecipe, TargetedColorSlice},
    shaders::{compile_wgsl_to_spirv, shader_bindings, spirv_cache_key},
    tiling::cpu_grade_scene_rec2020_plane_tiled_with_limit_reference,
};
use img_codecs::{
    JxlHdrEncoding, JxlMetadata, PhotoMetadataPayloads, Rgb16Image, decode_jxl_to_linear_rec2020,
    encode_linear_rec2020_jxl_hdr, encode_linear_rec2020_tiff_f32,
    encode_linear_rec2020_to_pq_flat_simd, encode_rgb16_png, encode_rgb16_tiff,
};

fn new_vulkan_pipeline() -> Option<FilmicComputePipeline> {
    let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
        return None;
    };
    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(ctx);
    Some(FilmicComputePipeline::new(device).expect("create Vulkan compute pipeline"))
}

const PARITY_W: u32 = 32;
const PARITY_H: u32 = 24;
const MAX_GPU_CPU_F32_DIFF: f32 = 2.0e-4;
const MAX_LIVE_PREVIEW_F16_DIFF: f32 = 2.0e-3;
const MIN_LIVE_PREVIEW_ACTIVE_DELTA: f32 = 0.04;
const MAX_GPU_CPU_U8_DIFF: u8 = 1;
const MIN_DOUBLE_APPLY_DIFF_LSB: u8 = 4;
const OVERFLOW_SLICE_COUNT: usize = 10;

const RAMP_W: u32 = 2_048;
const RAMP_H: u32 = 16;
const MIN_DISTINCT_16BIT_LEVELS: usize = 1_024;
const ENCODE_QUALITY_HIGH: u8 = 92;
const ENCODE_QUALITY_LOSSLESS: u8 = 100;

const AIRLIGHT_W: u32 = 1_024;
const AIRLIGHT_H: u32 = 640;
const TILED_AIRLIGHT_W: u32 = 160;
const TILED_AIRLIGHT_H: u32 = 128;
const SMALL_TILE_BINDING_BYTES: u64 = 16_384 * 16;
const SKY_AIRLIGHT_RGB: [f32; RGB_CHANNELS] = [0.78, 0.85, 0.93];
const MAX_FLOAT_AIRLIGHT_ERR: f32 = 1.0e-3;
const MAX_RGB8_AIRLIGHT_ERR: f32 = 1.0e-2;

const EXPECTED_ESSENTIAL_WARMUP_KERNELS: usize = 11;
const MAX_PREBAKED_SPIRV_BYTES: usize = 1_000_000;
const MIN_PREBAKED_SPIRV_ENTRIES: usize = 80;

const PQ_PAR_W: u32 = 280;
const PQ_PAR_H: u32 = 260;
const MAX_PQ_SIMD_ERR: f32 = 1.0e-5;
const PQ_DIFFUSE_WHITE_NITS: f64 = 203.0;
const PQ_PEAK_NITS: f64 = 10_000.0;
const PQ_M1: f64 = 2_610.0 / 16_384.0;
const PQ_M2: f64 = (2_523.0 / 4_096.0) * 128.0;
const PQ_C1: f64 = 3_424.0 / 4_096.0;
const PQ_C2: f64 = (2_413.0 / 4_096.0) * 32.0;
const PQ_C3: f64 = (2_392.0 / 4_096.0) * 32.0;

fn build_active_wheels_recipe(space: OutputColorSpace) -> FilmRecipe {
    FilmRecipe {
        color_space: space,
        grain_amount: 0.0,
        color_balance_three_way: ColorBalanceThreeWay {
            shadow_luma: -0.06,
            midtone_hue_deg: 36.0,
            midtone_saturation: 0.30,
            midtone_luma: 0.04,
            highlight_luma: 0.03,
        },
        ..FilmRecipe::default()
    }
}

fn build_wheels_and_many_slices_recipe(space: OutputColorSpace, isolate: bool) -> FilmRecipe {
    let mut recipe = build_active_wheels_recipe(space);
    for idx in 0..OVERFLOW_SLICE_COUNT {
        let idx_f = f32::from(u16::try_from(idx).expect("slice index fits in u16"));
        let sign = if idx % 2 == 0 { 1.0_f32 } else { -1.0_f32 };
        recipe.color_slices.push(TargetedColorSlice {
            target_hue_deg: (idx_f * 36.0 + 14.0) % 360.0,
            target_chroma: 0.08 + 0.015 * (idx_f % 4.0),
            target_lightness: 0.35 + 0.05 * (idx_f % 5.0),
            smoothness_deg: 42.0,
            hue_shift_deg: sign * (6.0 + idx_f),
            saturation_delta: sign * 0.14,
            lightness_delta: sign * 0.03,
            uniformity: 0.15,
            isolate_range_preview: isolate && idx == 0,
        });
    }
    recipe
}

fn build_hdr_and_adversarial_grid() -> Vec<[f32; RGB_CHANNELS]> {
    let count = (PARITY_W * PARITY_H) as usize;
    let mut pixels = Vec::with_capacity(count);
    for idx in 0..count {
        let x = f32::from(u16::try_from(idx % (PARITY_W as usize)).expect("x"))
            / f32::from(u16::try_from(PARITY_W - 1).expect("w"));
        let y = f32::from(u16::try_from(idx / (PARITY_W as usize)).expect("y"))
            / f32::from(u16::try_from(PARITY_H - 1).expect("h"));
        let hdr_boost = if idx % 11 == 0 { 1.0 + 2.8 * x } else { 1.0 };
        pixels.push([
            (0.03 + 0.92 * x) * hdr_boost,
            (0.05 + 0.86 * y) * hdr_boost,
            (0.07 + 0.82 * (1.0 - 0.5 * x - 0.4 * y)) * hdr_boost,
        ]);
    }
    pixels[1] = [f32::NAN, 0.5, 0.25];
    pixels[2] = [0.4, f32::INFINITY, 0.6];
    pixels[3] = [0.2, 0.3, f32::NEG_INFINITY];
    pixels[4] = [-0.75, -0.1, 0.0];
    pixels[5] = [2.4, 1.8, 1.3];
    pixels
}

fn build_parity_rgb8_grid() -> Vec<u8> {
    let mut rgb8 = Vec::with_capacity((PARITY_W * PARITY_H) as usize * RGB_CHANNELS);
    for y in 0..PARITY_H {
        for x in 0..PARITY_W {
            let r = u8::try_from((x * 245) / (PARITY_W - 1)).expect("r");
            let g = u8::try_from((y * 235) / (PARITY_H - 1)).expect("g");
            let b = u8::try_from(((x + y) * 190) / (PARITY_W + PARITY_H - 2)).expect("b");
            rgb8.extend_from_slice(&[r, g, b]);
        }
    }
    rgb8
}

fn max_u8_abs_diff(lhs: &[u8], rhs: &[u8]) -> u8 {
    lhs.iter()
        .zip(rhs.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0)
}

#[test]
fn s80_1_gpu_advanced_color_f32_and_u8_parity_including_hdr_and_non_finite() {
    let Some(pipeline) = new_vulkan_pipeline() else {
        return;
    };
    let grid = build_hdr_and_adversarial_grid();
    let recipes = [
        build_active_wheels_recipe(OutputColorSpace::Srgb),
        build_active_wheels_recipe(OutputColorSpace::DisplayP3),
        build_wheels_and_many_slices_recipe(OutputColorSpace::Srgb, false),
        build_wheels_and_many_slices_recipe(OutputColorSpace::DisplayP3, false),
        build_wheels_and_many_slices_recipe(OutputColorSpace::Srgb, true),
    ];

    for recipe in &recipes {
        let mut cpu = grid.clone();
        apply_advanced_color_to_rgb_f32_in_place(&mut cpu, recipe);
        let gpu = pipeline
            .apply_advanced_color_f32_gpu(&grid, PARITY_W, PARITY_H, recipe)
            .expect("apply_advanced_color_f32_gpu succeeds");
        assert_eq!(gpu.len(), cpu.len());
        let mut max_diff = 0.0_f32;
        for (px_idx, (c, g)) in cpu.iter().zip(gpu.iter()).enumerate() {
            for ch in 0..RGB_CHANNELS {
                assert!(
                    g[ch].is_finite() && g[ch] >= 0.0,
                    "non-finite or negative GPU pixel [{px_idx}][{ch}] = {}",
                    g[ch]
                );
                let diff = (c[ch] - g[ch]).abs();
                let scale = c[ch].abs().max(1.0);
                max_diff = max_diff.max(diff / scale);
            }
        }
        assert!(
            max_diff < MAX_GPU_CPU_F32_DIFF,
            "GPU vs CPU advanced_color relative diff {max_diff:.6} >= {MAX_GPU_CPU_F32_DIFF} (space={:?}, slices={})",
            recipe.color_space,
            recipe.color_slices.len()
        );
        assert!(
            gpu[5][0] > 1.0,
            "extended HDR pixel must stay > 1.0, got {:?}",
            gpu[5]
        );
    }

    let rgb8 = build_parity_rgb8_grid();
    let multi_slice_rgb_recipe =
        build_wheels_and_many_slices_recipe(OutputColorSpace::Srgb, false).for_rgb_input();
    let gpu_u8 = pipeline
        .process_rgb(&rgb8, PARITY_W, PARITY_H, &multi_slice_rgb_recipe, None)
        .expect("GPU process_rgb with 3-way wheels + 10 slices");
    let cpu_u8 = cpu_grade_rgb_reference(&rgb8, PARITY_W, PARITY_H, &multi_slice_rgb_recipe, None);
    let max_u8_diff = max_u8_abs_diff(&gpu_u8, &cpu_u8);
    assert!(
        max_u8_diff <= MAX_GPU_CPU_U8_DIFF,
        "GPU vs CPU u8 diff {max_u8_diff} exceeds {MAX_GPU_CPU_U8_DIFF} LSB"
    );

    let dispatched = process_gpu_rgb(
        InputImage::Rgb {
            rgb_pixels: rgb8,
            width: PARITY_W,
            height: PARITY_H,
        },
        &multi_slice_rgb_recipe,
    )
    .expect("full dispatch process_gpu_rgb with advanced color");
    let dispatch_diff = max_u8_abs_diff(&dispatched.pixels, &cpu_u8);
    assert!(
        dispatch_diff <= MAX_GPU_CPU_U8_DIFF,
        "full dispatch diff {dispatch_diff} exceeds {MAX_GPU_CPU_U8_DIFF} LSB (possible double-apply)"
    );
    let mut double_applied = cpu_u8;
    apply_advanced_color_to_rgb8_in_place(&mut double_applied, &multi_slice_rgb_recipe);
    let vs_double_diff = max_u8_abs_diff(&dispatched.pixels, &double_applied);
    assert!(
        vs_double_diff >= MIN_DOUBLE_APPLY_DIFF_LSB,
        "full dispatch matched double-applied RGB8 within {vs_double_diff} LSB (redundant post-GPU CPU pass?)"
    );

    assert!(
        pipeline
            .apply_advanced_color_f32_gpu(&grid, 0, PARITY_H, &recipes[0])
            .is_err()
    );
    assert!(
        pipeline
            .apply_advanced_color_f32_gpu(&grid[..4], PARITY_W, PARITY_H, &recipes[0])
            .is_err()
    );
}

fn decode_png16_samples(bytes: &[u8]) -> (u32, u32, Vec<u16>) {
    let decoder = png::Decoder::new(Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("read PNG header");
    let info = reader.info();
    assert_eq!(
        info.bit_depth,
        png::BitDepth::Sixteen,
        "expected 16-bit PNG output"
    );
    let buf_size = reader
        .output_buffer_size()
        .expect("PNG output buffer size fits in usize");
    let mut raw = vec![0_u8; buf_size];
    let out_info = reader.next_frame(&mut raw).expect("decode PNG16 frame");
    let samples: Vec<u16> = raw[..out_info.buffer_size()]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&be| u16::from_be_bytes(be))
        .collect();
    (out_info.width, out_info.height, samples)
}

fn decode_tiff16_samples(bytes: &[u8]) -> (u32, u32, Vec<u16>) {
    let mut decoder = tiff::decoder::Decoder::new(Cursor::new(bytes)).expect("open TIFF16");
    let (w, h) = decoder.dimensions().expect("TIFF16 dimensions");
    let tiff::decoder::DecodingResult::U16(samples) = decoder.read_image().expect("read TIFF16")
    else {
        panic!("expected 16-bit U16 TIFF output");
    };
    (w, h, samples)
}

fn count_distinct_interior_red_levels(samples: &[u16], out_w: u32, out_h: u32) -> usize {
    let mid_y = (out_h / 2) as usize;
    let margin_x = ((out_w.saturating_sub(RAMP_W)) / 2) as usize;
    let mut distinct = BTreeSet::new();
    for x in margin_x..(margin_x + RAMP_W as usize) {
        let idx = (mid_y * out_w as usize + x) * RGB_CHANNELS;
        distinct.insert(samples[idx]);
    }
    distinct.len()
}

fn assert_framed_16bit_png_and_tiff(
    input_tiff_path: &std::path::Path,
    out_dir: &std::path::Path,
    ctx: &FrameRenderContext<'_>,
) {
    let png_out_path = out_dir.join("framed_out.png");
    let (png_bytes, png_width, png_height) =
        develop_and_frame_single_file(input_tiff_path, &png_out_path, ctx)
            .expect("develop framed 16-bit PNG");
    assert!(
        png_width > RAMP_W && png_height > RAMP_H,
        "PNG must include border"
    );
    let (decoded_png_width, decoded_png_height, png_samples) = decode_png16_samples(&png_bytes);
    assert_eq!(
        (decoded_png_width, decoded_png_height),
        (png_width, png_height)
    );
    let png_levels =
        count_distinct_interior_red_levels(&png_samples, decoded_png_width, decoded_png_height);
    assert!(
        png_levels > MIN_DISTINCT_16BIT_LEVELS,
        "framed 16-bit PNG suffered quantization bottleneck: only {png_levels} distinct levels (need > {MIN_DISTINCT_16BIT_LEVELS})"
    );

    let tiff_out_path = out_dir.join("framed_out.tiff");
    let (out_tiff_bytes, tiff_width, tiff_height) =
        develop_and_frame_single_file(input_tiff_path, &tiff_out_path, ctx)
            .expect("develop framed 16-bit TIFF");
    assert!(
        tiff_width > RAMP_W && tiff_height > RAMP_H,
        "TIFF must include border"
    );
    let (decoded_tiff_width, decoded_tiff_height, tiff_samples) =
        decode_tiff16_samples(&out_tiff_bytes);
    assert_eq!(
        (decoded_tiff_width, decoded_tiff_height),
        (tiff_width, tiff_height)
    );
    let tiff_levels =
        count_distinct_interior_red_levels(&tiff_samples, decoded_tiff_width, decoded_tiff_height);
    assert!(
        tiff_levels > MIN_DISTINCT_16BIT_LEVELS,
        "framed 16-bit TIFF suffered quantization bottleneck: only {tiff_levels} distinct levels (need > {MIN_DISTINCT_16BIT_LEVELS})"
    );
}

fn assert_unframed_16bit_png_and_tiff(
    input_tiff_path: &std::path::Path,
    out_dir: &std::path::Path,
    recipe: &FilmRecipe,
) {
    let recipe_path = out_dir.join("wheels_slices_recipe.json");
    let recipe_json = serde_json::to_string_pretty(recipe).expect("serialize recipe JSON");
    std::fs::write(&recipe_path, recipe_json).expect("write recipe JSON");
    let unframed_args = EmulsionOverrideArgs {
        bit_depth: Some(OutputBitDepthArg::Bits16),
        ..EmulsionOverrideArgs::default()
    };

    let png_path = out_dir.join("unframed_out.png");
    execute_develop_with_format(
        &SingleDevelopRequest {
            input_path: input_tiff_path,
            output_path: &png_path,
            preset_opt: None,
            recipe_path_opt: Some(&recipe_path),
            lut_path_opt: None,
            emulsion_args: &unframed_args,
            quality: ENCODE_QUALITY_LOSSLESS,
            as_json: false,
        },
        Some(BatchOutputFormatArg::Png16),
    )
    .expect("develop unframed 16-bit PNG");
    let png_bytes = std::fs::read(&png_path).expect("read unframed PNG16");
    let (png_width, png_height, png_samples) = decode_png16_samples(&png_bytes);
    assert_eq!((png_width, png_height), (RAMP_W, RAMP_H));
    let png_levels = count_distinct_interior_red_levels(&png_samples, png_width, png_height);
    assert!(
        png_levels > MIN_DISTINCT_16BIT_LEVELS,
        "unframed 16-bit PNG suffered quantization bottleneck: only {png_levels} distinct levels (need > {MIN_DISTINCT_16BIT_LEVELS})"
    );

    let tiff_path = out_dir.join("unframed_out.tiff");
    execute_develop_with_format(
        &SingleDevelopRequest {
            input_path: input_tiff_path,
            output_path: &tiff_path,
            preset_opt: None,
            recipe_path_opt: Some(&recipe_path),
            lut_path_opt: None,
            emulsion_args: &unframed_args,
            quality: ENCODE_QUALITY_LOSSLESS,
            as_json: false,
        },
        Some(BatchOutputFormatArg::Tiff16),
    )
    .expect("develop unframed 16-bit TIFF");
    let tiff_bytes = std::fs::read(&tiff_path).expect("read unframed TIFF16");
    let (tiff_width, tiff_height, tiff_samples) = decode_tiff16_samples(&tiff_bytes);
    assert_eq!((tiff_width, tiff_height), (RAMP_W, RAMP_H));
    let tiff_levels = count_distinct_interior_red_levels(&tiff_samples, tiff_width, tiff_height);
    assert!(
        tiff_levels > MIN_DISTINCT_16BIT_LEVELS,
        "unframed 16-bit TIFF suffered quantization bottleneck: only {tiff_levels} distinct levels (need > {MIN_DISTINCT_16BIT_LEVELS})"
    );
}

#[test]
fn s80_1_framed_16bit_png_and_tiff_preserve_over_1024_distinct_levels_with_wheels_and_slices() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let input_tiff_path = tmp.path().join("smooth_ramp_linear.tiff");

    let mut ramp = Vec::with_capacity((RAMP_W * RAMP_H) as usize);
    for _y in 0..RAMP_H {
        for x in 0..RAMP_W {
            let t = f32::from(u16::try_from(x).expect("x"))
                / f32::from(u16::try_from(RAMP_W - 1).expect("w"));
            let base = 0.002 + 0.90 * t;
            ramp.push([base, base * 0.88, base * 0.72]);
        }
    }
    let tiff_bytes =
        encode_linear_rec2020_tiff_f32(&ramp, RAMP_W, RAMP_H, &PhotoMetadataPayloads::default())
            .expect("encode f32 TIFF");
    std::fs::write(&input_tiff_path, &tiff_bytes).expect("write input TIFF");

    let mut recipe = build_active_wheels_recipe(OutputColorSpace::Srgb);
    recipe.color_slices.push(TargetedColorSlice {
        target_hue_deg: 55.0,
        target_chroma: 0.08,
        target_lightness: 0.55,
        smoothness_deg: 75.0,
        hue_shift_deg: 10.0,
        saturation_delta: 0.18,
        lightness_delta: 0.04,
        uniformity: 0.12,
        isolate_range_preview: false,
    });
    let identity = ResolvedPresetIdentity {
        display_name: "Neutral 16".to_owned(),
        stock_code: "N-16".to_owned(),
        stock_id: None,
    };
    let framing = FrameCliArgs {
        frame_style: FrameStyleArg::GalleryWhite,
        frame_aspect: FrameAspectArg::Original,
        hide_frame_sim: false,
        hide_frame_exif: false,
    };
    let ctx = FrameRenderContext {
        recipe: &recipe,
        identity: &identity,
        style: PhotoFrameStyle::GalleryWhite,
        caption_opt: Some("S80 16-bit Ramp"),
        framing,
        quality: ENCODE_QUALITY_LOSSLESS,
        bit_depth: OutputBitDepthArg::Bits16,
    };

    assert_framed_16bit_png_and_tiff(&input_tiff_path, tmp.path(), &ctx);
    assert_unframed_16bit_png_and_tiff(&input_tiff_path, tmp.path(), &recipe);
}

#[test]
fn s80_1_global_airlight_float_plane_and_rgb8_pyramid_parity() {
    let w = AIRLIGHT_W as usize;
    let h = AIRLIGHT_H as usize;
    let sky_rows = h / 4;
    let mut linear_plane = Vec::with_capacity(w * h);
    let mut rgb8 = Vec::with_capacity(w * h * RGB_CHANNELS);
    for y in 0..h {
        for x in 0..w {
            let px = if y < sky_rows {
                SKY_AIRLIGHT_RGB
            } else {
                let tx = f32::from(u16::try_from(x).expect("x"))
                    / f32::from(u16::try_from(w - 1).expect("w"));
                [0.08 + 0.18 * tx, 0.12 + 0.14 * (1.0 - tx), 0.10]
            };
            linear_plane.push(px);
            for ch in px {
                let srgb = img_codecs::iec_61966_2_1_oetf(ch);
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "clamped [0, 255]"
                )]
                let byte = (srgb * 255.0).round().clamp(0.0, 255.0) as u8;
                rgb8.push(byte);
            }
        }
    }

    let mut recipe = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.55,
        ..FilmRecipe::default()
    };
    let est_linear = estimate_global_airlight_for_float_plane(
        &linear_plane,
        AIRLIGHT_W,
        AIRLIGHT_H,
        &recipe,
        NegativeScanConfig::default(),
    )
    .expect("linear float plane pyramid airlight");
    let est_rgb8 = estimate_global_airlight_for_rgb8(
        &rgb8,
        AIRLIGHT_W,
        AIRLIGHT_H,
        &recipe.for_rgb_input(),
        NegativeScanConfig::default(),
    )
    .expect("rgb8 pyramid airlight");
    for ch in 0..RGB_CHANNELS {
        assert!(
            (est_linear[ch] - SKY_AIRLIGHT_RGB[ch]).abs() < MAX_FLOAT_AIRLIGHT_ERR,
            "float plane channel {ch}: got {}, expected {}",
            est_linear[ch],
            SKY_AIRLIGHT_RGB[ch]
        );
        assert!(
            (est_rgb8[ch] - SKY_AIRLIGHT_RGB[ch]).abs() < MAX_RGB8_AIRLIGHT_ERR,
            "rgb8 channel {ch}: got {}, expected {}",
            est_rgb8[ch],
            SKY_AIRLIGHT_RGB[ch]
        );
    }

    assert!(
        estimate_global_airlight_for_float_plane(
            &linear_plane,
            0,
            AIRLIGHT_H,
            &recipe,
            NegativeScanConfig::default(),
        )
        .is_none()
    );
    recipe.dehaze_mode = DehazeMode::LocalContrast;
    assert!(
        estimate_global_airlight_for_float_plane(
            &linear_plane,
            AIRLIGHT_W,
            AIRLIGHT_H,
            &recipe,
            NegativeScanConfig::default(),
        )
        .is_none()
    );
}

#[test]
fn s80_1_dark_channel_guided_multi_tile_and_untiled_parity() {
    let tiled_w = TILED_AIRLIGHT_W as usize;
    let tiled_h = TILED_AIRLIGHT_H as usize;
    let tiled_sky_rows = tiled_h / 4;
    let mut tiled_plane = Vec::with_capacity(tiled_w * tiled_h);
    for y in 0..tiled_h {
        for x in 0..tiled_w {
            if y < tiled_sky_rows {
                tiled_plane.push(SKY_AIRLIGHT_RGB);
            } else {
                let tx = f32::from(u16::try_from(x).expect("x"))
                    / f32::from(u16::try_from(tiled_w - 1).expect("w"));
                tiled_plane.push([0.12 + 0.22 * tx, 0.16 + 0.18 * (1.0 - tx), 0.18]);
            }
        }
    }
    let dehaze_raw_recipe = FilmRecipe {
        dehaze_mode: DehazeMode::DarkChannelGuided,
        dehaze_amount: 0.55,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    }
    .for_raw_input();
    let cpu_untiled = cpu_grade_scene_rec2020_plane_with_noise_reference(
        &tiled_plane,
        TILED_AIRLIGHT_W,
        TILED_AIRLIGHT_H,
        &dehaze_raw_recipe,
        None,
        None,
    );
    let cpu_tiled = cpu_grade_scene_rec2020_plane_tiled_with_limit_reference(
        tiled_plane.clone(),
        (TILED_AIRLIGHT_W, TILED_AIRLIGHT_H),
        &dehaze_raw_recipe,
        None,
        None,
        SMALL_TILE_BINDING_BYTES,
    );
    let cpu_tile_diff = max_u8_abs_diff(&cpu_untiled, &cpu_tiled);
    assert!(
        cpu_tile_diff <= MAX_GPU_CPU_U8_DIFF,
        "DarkChannelGuided CPU tiled vs untiled diff {cpu_tile_diff} > {MAX_GPU_CPU_U8_DIFF} LSB"
    );
    if let Some(pipeline) = new_vulkan_pipeline() {
        let gpu_untiled = pipeline
            .process_scene_rec2020_plane_with_noise(
                &tiled_plane,
                TILED_AIRLIGHT_W,
                TILED_AIRLIGHT_H,
                &dehaze_raw_recipe,
                None,
                None,
            )
            .expect("GPU untiled DarkChannelGuided");
        let gpu_tiled = pipeline
            .grade_scene_rec2020_plane_tiled_with_noise(
                &tiled_plane,
                (TILED_AIRLIGHT_W, TILED_AIRLIGHT_H),
                &dehaze_raw_recipe,
                None,
                None,
                SMALL_TILE_BINDING_BYTES,
            )
            .expect("GPU tiled DarkChannelGuided");
        let gpu_tile_diff = max_u8_abs_diff(&gpu_untiled, &gpu_tiled);
        assert!(
            gpu_tile_diff <= MAX_GPU_CPU_U8_DIFF,
            "DarkChannelGuided GPU tiled vs untiled diff {gpu_tile_diff} > {MAX_GPU_CPU_U8_DIFF} LSB"
        );
        let gpu_cpu_diff = max_u8_abs_diff(&gpu_tiled, &cpu_untiled);
        assert!(
            gpu_cpu_diff <= MAX_GPU_CPU_U8_DIFF,
            "DarkChannelGuided GPU tiled vs CPU untiled diff {gpu_cpu_diff} > {MAX_GPU_CPU_U8_DIFF} LSB"
        );
    }
}

#[test]
fn s80_2_prebaked_spirv_delta_table_and_essential_6_kernel_warmup() {
    let index = shader_bindings::embedded::PREBAKED_SPIRV_INDEX;
    let blob_len = shader_bindings::embedded::PREBAKED_SPIRV_COMPRESSED_BYTES.len();
    let entry_count = index.len();
    assert!(
        blob_len > 0 && blob_len < MAX_PREBAKED_SPIRV_BYTES,
        "prebaked_spirv.bin should be compressed below {MAX_PREBAKED_SPIRV_BYTES} B, got {blob_len} B"
    );
    assert!(
        entry_count >= MIN_PREBAKED_SPIRV_ENTRIES,
        "expected >= {MIN_PREBAKED_SPIRV_ENTRIES} prebaked SPIR-V entries, got {entry_count}"
    );
    for (pt_idx, pt) in shader_bindings::embedded::advanced_color_apply::PRECOMPILED_POINTS
        .iter()
        .enumerate()
    {
        let expanded = if pt.vulkan_source.is_empty() {
            shader_bindings::embedded::advanced_color_apply::TEST_MATRIX[pt_idx]
                .expand_for(wgsl_tmpl::TargetDialect::Vulkan)
                .expect("expand advanced_color_apply WGSL")
                .source
        } else {
            std::borrow::Cow::Borrowed(pt.vulkan_source)
        };
        let key = spirv_cache_key(&expanded);
        assert!(
            index
                .binary_search_by_key(&key, |entry| (entry.fingerprint, entry.digest))
                .is_ok(),
            "advanced_color_apply[{pt_idx}] missing from PREBAKED_SPIRV_INDEX (would trigger cold Naga parse)"
        );
        let spv = compile_wgsl_to_spirv(&expanded)
            .expect("prebaked advanced_color_apply SPIR-V inflates cleanly");
        assert_ne!(spv.len(), 0);
    }

    let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
        return;
    };
    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(ctx);
    let pipeline = FilmicComputePipeline::new(device).expect("create fresh compute pipeline");
    let mut sync_counts = Vec::new();
    let warmed = pipeline.warmup_capture_pipelines_observed(|n| sync_counts.push(n));
    assert_eq!(warmed, EXPECTED_ESSENTIAL_WARMUP_KERNELS);
    assert_ne!(
        sync_counts.len(),
        0,
        "cold warmup must record at least one pipeline cache sync"
    );
    assert_eq!(sync_counts.last().copied(), Some(warmed));
}

fn exact_pq_oetf_f64(linear_diffuse: f32) -> f32 {
    if !linear_diffuse.is_finite() || linear_diffuse <= 0.0 {
        return 0.0;
    }
    let y = (f64::from(linear_diffuse) * PQ_DIFFUSE_WHITE_NITS / PQ_PEAK_NITS).clamp(0.0, 1.0);
    let ym1 = y.powf(PQ_M1);
    let encoded = ((PQ_C1 + PQ_C2 * ym1) / (1.0 + PQ_C3 * ym1)).powf(PQ_M2);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "ST-2084 [0, 1] fits in f32"
    )]
    let out = encoded as f32;
    out
}

#[test]
fn s80_2_pq_f16_hdr_jxl_parallel_simd_parity_and_roundtrip() {
    let count = (PQ_PAR_W * PQ_PAR_H) as usize;
    let mut hdr = Vec::with_capacity(count);
    for idx in 0..count {
        let t = f32::from(u16::try_from(idx % 4_096).expect("t")) / 4_095.0;
        let peak = (t * t) * 48.0;
        hdr.push([peak, peak * 0.65, peak * 0.30]);
    }
    hdr[0] = [0.0, -1.0, f32::NAN];
    hdr[1] = [f32::INFINITY, f32::NEG_INFINITY, 1.0];

    let pq = encode_linear_rec2020_to_pq_flat_simd(&hdr);
    assert_eq!(pq.len(), count * RGB_CHANNELS);
    let mut max_err = 0.0_f32;
    for (idx, px) in hdr.iter().enumerate() {
        for ch in 0..RGB_CHANNELS {
            let got = pq[idx * RGB_CHANNELS + ch];
            assert!(
                got.is_finite() && (0.0..=1.0).contains(&got),
                "non-finite or out-of-range PQ sample [{idx}][{ch}] = {got}"
            );
            if px[ch].is_finite() && px[ch] >= 0.0 {
                let want = exact_pq_oetf_f64(px[ch]);
                max_err = max_err.max((got - want).abs());
            } else {
                assert_eq!(got, 0.0);
            }
        }
    }
    assert!(
        max_err < MAX_PQ_SIMD_ERR,
        "parallel SIMD PQ max error {max_err:.8} >= {MAX_PQ_SIMD_ERR}"
    );

    let (jw, jh) = (64_u32, 32_u32);
    let small_hdr: Vec<[f32; RGB_CHANNELS]> = (0..(jw * jh) as usize)
        .map(|i| {
            let t = f32::from(u16::try_from(i % (jw as usize)).expect("x"))
                / f32::from(u16::try_from(jw - 1).expect("w"));
            let v = 0.05 + 4.5 * t * t;
            [v, v * 0.8, v * 0.5]
        })
        .collect();
    for quality in [ENCODE_QUALITY_HIGH, ENCODE_QUALITY_LOSSLESS] {
        let jxl_bytes = encode_linear_rec2020_jxl_hdr(
            &small_hdr,
            jw,
            jh,
            quality,
            JxlHdrEncoding::PqF16,
            JxlMetadata::default(),
        )
        .expect("encode PqF16 HDR JXL");
        let decoded = decode_jxl_to_linear_rec2020(&jxl_bytes).expect("decode PqF16 HDR JXL");
        assert_eq!((decoded.width, decoded.height), (jw, jh));
        let max_red = decoded.pixels.iter().map(|p| p[0]).fold(0.0_f32, f32::max);
        assert!(
            max_red > 3.5,
            "PqF16 HDR JXL q={quality} clipped highlights: max_red={max_red}"
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn dispatch_live_preview_texture_mode_film_grade(
    ctx: &gpu_compute::vulkan::Context,
    passthrough: &gpu_compute::vulkan::Kernel,
    live_kernel: &gpu_compute::vulkan::Kernel,
    rgb8: &[u8],
    recipe: &FilmRecipe,
    adv_words: &[[f32; 4]],
) -> (Vec<[f32; RGB_CHANNELS]>, Vec<u8>) {
    use gpu_compute::vulkan::{Binding, Image2D, Image3D, ImageBarrier, Sampler};

    let px_count = (PARITY_W as usize) * (PARITY_H as usize);
    let input_buf = ctx
        .storage_with::<[f32; 4]>(px_count, |dst| fill_rgb_floats(dst, rgb8))
        .expect("upload RGB8 as RGBA32F");
    let in_img = Image2D::new_rgba16f(ctx, PARITY_W, PARITY_H).expect("alloc in_img");
    let out_img = Image2D::new_rgba16f(ctx, PARITY_W, PARITY_H).expect("alloc out_img");
    let fallback_lut = Image3D::new(ctx, 1).expect("alloc fallback_lut");
    let sampler = Sampler::new_linear_clamp(ctx).expect("alloc sampler");
    let film_sim = FilmSimUniforms::for_live_preview_surface(recipe, (PARITY_W, PARITY_H), None);
    let film_sim_buf = ctx.uniform_from(&[film_sim]).expect("alloc film_sim_buf");
    let adv_color_buf = ctx
        .storage_from(adv_words)
        .expect("alloc adv_color_words buf");
    let readback_buf = ctx
        .storage_uninit::<u16>(px_count * 4)
        .expect("alloc f16 readback buf");
    let pc = create_push_constants(PARITY_W, PARITY_H, recipe, 0.0, false);

    let mut cmd = ctx.command_list().expect("create command list");
    cmd.begin().expect("begin cmd");
    cmd.image_barrier(&ImageBarrier::to_general(&in_img))
        .expect("in_img -> GENERAL");
    cmd.dispatch_pushed(
        passthrough,
        passthrough.grid(PARITY_W, PARITY_H),
        &[&input_buf as &dyn Binding, &in_img],
        &pc,
    )
    .expect("dispatch passthrough");
    cmd.image_barrier(&ImageBarrier::general_to_shader_read(&in_img))
        .expect("in_img -> SHADER_READ");
    cmd.image_barrier(&ImageBarrier::to_general(&out_img))
        .expect("out_img -> GENERAL");

    let sampled_in = in_img.as_sampled_optimal();
    cmd.dispatch_pushed(
        live_kernel,
        live_kernel.grid(PARITY_W, PARITY_H),
        &[
            &sampled_in as &dyn Binding,
            &out_img,
            &fallback_lut,
            &sampler,
            &sampled_in,
            &film_sim_buf,
            &sampler,
            &adv_color_buf,
        ],
        &pc,
    )
    .expect("dispatch PREVIEW=true BUFFER_MODE=false film_grade_image");
    cmd.image_barrier(&ImageBarrier::general_to_transfer_src(&out_img))
        .expect("out_img -> TRANSFER_SRC");
    cmd.copy_image2d_to_buffer(
        &out_img,
        ash::vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
        &readback_buf,
    )
    .expect("copy out_img -> readback_buf");
    cmd.submit_and_wait().expect("submit live preview cmd");

    readback_buf
        .with_slice(|halves| {
            let mut floats = Vec::with_capacity(px_count);
            for rgba in halves[..px_count * 4].as_chunks::<4>().0 {
                floats.push([
                    f16_to_f32(rgba[0]),
                    f16_to_f32(rgba[1]),
                    f16_to_f32(rgba[2]),
                ]);
            }
            let srgb8 = rgba_f16_to_srgb8(halves, px_count);
            (floats, srgb8)
        })
        .expect("readback f16 halves")
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn s80_1_live_preview_texture_mode_applies_wheels_and_slices_matching_cpu_and_buffer_mode() {
    let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
        return;
    };
    let passthrough = ctx
        .kernel_builder()
        .template(&shader_bindings::embedded::passthrough::Params { buffer_mode: false }.template())
        .build()
        .expect("compile BUFFER_MODE=false passthrough");
    let live_params =
        filmic_engine::shaders::specialized_film_grade_params(true, 0, 0, 0, 0, false);
    let live_kernel = ctx
        .kernel_builder()
        .template(&live_params.template())
        .build()
        .expect("compile PREVIEW=true BUFFER_MODE=false film_grade_image");
    let rgb8 = build_parity_rgb8_grid();
    let neutral_recipe = FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    }
    .for_rgb_input();
    let (neutral_f32, _) = dispatch_live_preview_texture_mode_film_grade(
        &ctx,
        &passthrough,
        &live_kernel,
        &rgb8,
        &neutral_recipe,
        &INACTIVE_ADVANCED_COLOR_WORDS,
    );

    let pipeline = FilmicComputePipeline::new(Arc::new(ctx.clone())).expect("buffer pipeline");

    for isolate in [false, true] {
        let recipe = build_wheels_and_many_slices_recipe(OutputColorSpace::Srgb, isolate)
            .for_rgb_input()
            .for_live_preview();
        let adv_words = pack_advanced_color_words(&recipe);
        let (live_f32, live_u8) = dispatch_live_preview_texture_mode_film_grade(
            &ctx,
            &passthrough,
            &live_kernel,
            &rgb8,
            &recipe,
            &adv_words,
        );

        let max_vs_neutral = live_f32
            .iter()
            .zip(neutral_f32.iter())
            .flat_map(|(a, b)| [0, 1, 2].map(|c| (a[c] - b[c]).abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            max_vs_neutral > MIN_LIVE_PREVIEW_ACTIVE_DELTA,
            "live-preview !BUFFER_MODE did not apply color_balance_three_way + color_slices (isolate={isolate}): max_vs_neutral={max_vs_neutral:.6}"
        );

        let buf_u8 = pipeline
            .process_rgb(&rgb8, PARITY_W, PARITY_H, &recipe, None)
            .expect("BUFFER_MODE process_rgb");
        let cpu_u8 = cpu_grade_rgb_reference(&rgb8, PARITY_W, PARITY_H, &recipe, None);
        let max_buf_u8 = max_u8_abs_diff(&live_u8, &buf_u8);
        let max_cpu_u8 = max_u8_abs_diff(&live_u8, &cpu_u8);
        assert!(
            max_buf_u8 <= MAX_GPU_CPU_U8_DIFF,
            "live-preview !BUFFER_MODE vs BUFFER_MODE u8 diff {max_buf_u8} > {MAX_GPU_CPU_U8_DIFF} (isolate={isolate})"
        );
        assert!(
            max_cpu_u8 <= MAX_GPU_CPU_U8_DIFF,
            "live-preview !BUFFER_MODE vs CPU u8 diff {max_cpu_u8} > {MAX_GPU_CPU_U8_DIFF} (isolate={isolate})"
        );

        if !isolate {
            let cpu_f32 = cpu_grade_rgb_to_rgb_f32(&rgb8, PARITY_W, PARITY_H, &recipe, None);
            let mut max_f16_err = 0.0_f32;
            for y in 0..PARITY_H {
                for x in 0..PARITY_W {
                    let idx = (y * PARITY_W + x) as usize;
                    let want = filmic_engine::color_science::dither_tpdf::apply_tpdf_dither_rgb_cpu(
                        cpu_f32[idx],
                        (x.cast_signed(), y.cast_signed()),
                    );
                    for ch in 0..RGB_CHANNELS {
                        max_f16_err = max_f16_err.max((live_f32[idx][ch] - want[ch]).abs());
                    }
                }
            }
            assert!(
                max_f16_err < MAX_LIVE_PREVIEW_F16_DIFF,
                "live-preview !BUFFER_MODE rgba16float vs CPU f32+TPDF diff {max_f16_err:.6} >= {MAX_LIVE_PREVIEW_F16_DIFF}"
            );
        }
    }
}

fn assert_cli_16bit_srgb_input_preserves_levels(
    input_path: &std::path::Path,
    output_path: &std::path::Path,
    recipe_path: &std::path::Path,
    format: BatchOutputFormatArg,
    label: &str,
) {
    let args16 = EmulsionOverrideArgs {
        bit_depth: Some(OutputBitDepthArg::Bits16),
        ..EmulsionOverrideArgs::default()
    };
    execute_develop_with_format(
        &SingleDevelopRequest {
            input_path,
            output_path,
            preset_opt: None,
            recipe_path_opt: Some(recipe_path),
            lut_path_opt: None,
            emulsion_args: &args16,
            quality: ENCODE_QUALITY_LOSSLESS,
            as_json: false,
        },
        Some(format),
    )
    .unwrap_or_else(|e| panic!("CLI develop {label} failed: {e}"));
    let raw = std::fs::read(output_path).expect("read CLI 16-bit output");
    let (w, h, samples) = match format {
        BatchOutputFormatArg::Png16 => decode_png16_samples(&raw),
        BatchOutputFormatArg::Tiff16 => decode_tiff16_samples(&raw),
        other => panic!("unexpected format {other:?}"),
    };
    let levels = count_distinct_interior_red_levels(&samples, w, h);
    assert!(
        levels > MIN_DISTINCT_16BIT_LEVELS,
        "CLI {label} truncated to 8-bit: only {levels} levels"
    );
}

fn assert_batch_16bit_srgb_input_preserves_levels(
    input_path: std::path::PathBuf,
    output_dir: std::path::PathBuf,
    recipe: FilmRecipe,
    format: BatchOutputFormat,
    label: &str,
) {
    let cfg = BatchConfig {
        input_paths: vec![input_path],
        output_dir,
        recipe,
        quality: ENCODE_QUALITY_LOSSLESS,
        overwrite: true,
        threads: Some(1),
    };
    let summary = execute_batch_with_options(
        &cfg,
        format,
        None,
        None::<&fn(&BatchItemReport, usize, usize)>,
    )
    .unwrap_or_else(|e| panic!("Batch {label} failed: {e}"));
    assert_eq!(summary.succeeded, 1);
    let Some(BatchItemReport::Success(item)) = summary.items.first() else {
        panic!("expected successful batch {label} item");
    };
    let raw = std::fs::read(&item.output_path).expect("read batch 16-bit output");
    let (w, h, samples) = match format {
        BatchOutputFormat::Png16 => decode_png16_samples(&raw),
        BatchOutputFormat::Tiff16 => decode_tiff16_samples(&raw),
        other => panic!("unexpected batch format {other:?}"),
    };
    let levels = count_distinct_interior_red_levels(&samples, w, h);
    assert!(
        levels > MIN_DISTINCT_16BIT_LEVELS,
        "Batch {label} truncated to 8-bit: only {levels} levels"
    );
}

#[test]
fn s80_1_16bit_srgb_png_and_tiff_inputs_preserve_over_1024_levels_in_cli_and_batch() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut ramp16 = Vec::with_capacity((RAMP_W * RAMP_H) as usize * RGB_CHANNELS);
    for _y in 0..RAMP_H {
        for x in 0..RAMP_W {
            let r16 = u16::try_from((u64::from(x) * 65_535) / u64::from(RAMP_W - 1))
                .expect("r16 fits in u16");
            let g16 = u16::try_from((u64::from(r16) * 85) / 100).expect("g16 fits in u16");
            let b16 = u16::try_from((u64::from(r16) * 70) / 100).expect("b16 fits in u16");
            ramp16.extend_from_slice(&[r16, g16, b16]);
        }
    }
    let img16 = Rgb16Image {
        samples: &ramp16,
        width: RAMP_W,
        height: RAMP_H,
    };
    let in_png16_path = tmp.path().join("ramp_srgb16.png");
    let in_tiff16_path = tmp.path().join("ramp_srgb16.tiff");
    std::fs::write(
        &in_png16_path,
        encode_rgb16_png(
            img16,
            img_codecs::OutputColorSpace::Srgb,
            &PhotoMetadataPayloads::default(),
        )
        .expect("encode 16-bit sRGB PNG input"),
    )
    .expect("write 16-bit PNG input");
    std::fs::write(
        &in_tiff16_path,
        encode_rgb16_tiff(
            img16,
            img_codecs::OutputColorSpace::Srgb,
            &PhotoMetadataPayloads::default(),
        )
        .expect("encode 16-bit sRGB TIFF input"),
    )
    .expect("write 16-bit TIFF input");

    let recipe = build_active_wheels_recipe(OutputColorSpace::Srgb);
    let recipe_path = tmp.path().join("srgb16_recipe.json");
    std::fs::write(
        &recipe_path,
        serde_json::to_string_pretty(&recipe).expect("serialize recipe"),
    )
    .expect("write recipe");

    assert_cli_16bit_srgb_input_preserves_levels(
        &in_png16_path,
        &tmp.path().join("cli_from_png16.png"),
        &recipe_path,
        BatchOutputFormatArg::Png16,
        "16-bit sRGB PNG",
    );
    assert_cli_16bit_srgb_input_preserves_levels(
        &in_tiff16_path,
        &tmp.path().join("cli_from_tiff16.tiff"),
        &recipe_path,
        BatchOutputFormatArg::Tiff16,
        "16-bit sRGB TIFF",
    );
    assert_batch_16bit_srgb_input_preserves_levels(
        in_png16_path,
        tmp.path().join("batch_png16"),
        recipe.clone(),
        BatchOutputFormat::Png16,
        "16-bit sRGB PNG",
    );
    assert_batch_16bit_srgb_input_preserves_levels(
        in_tiff16_path,
        tmp.path().join("batch_tiff16"),
        recipe,
        BatchOutputFormat::Tiff16,
        "16-bit sRGB TIFF",
    );
}
