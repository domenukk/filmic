//! Non-vacuous end-to-end verification suite for Track S57.2 (`G-13b` Part A):
//! 1. Unified deterministic 1-LSB 3-channel Roberts R2-TPDF dithering (`dither_tpdf`, `film_grade_image`,
//!    `rgb8_codec`, `preview_downsample`, and `wide::f32x8` CPU).
//! 2. IEC 61966-2-1 linear-light `preview_downsample` (`0/255` checkerboard `2x` -> sRGB `~188`).
//! 3. Pre-grain dual-scale ($\Delta=1, \Delta=2$) bokeh-rejecting focus peaking & zero bottom-strip waveform.
//! 4. GPU (`scopes_accumulate.tmpl.wgsl`) + `wide::f32x8` SIMD (`scopes/vectorscope.rs`) `64x64` `OKab`
//!    vectorscope & `3x64x64` logarithmic RGB parade + additive `FilmRecipe` & XMP round-trip wiring.

use std::sync::Arc;

use filmic_engine::{
    MonitoringOverlays,
    api::capture::extract_recipe_from_photo_bytes,
    capture::exif_xmp::{
        PhotoExifMetadata, build_recipe_xmp_packet_with_metadata, embed_jpeg_exif_and_recipe_xmp,
    },
    color_science::quantize_rgb_tpdf_dither_simd,
    cpu_reference::{
        apply_preview_overlays_in_place, cpu_grade_float_plane_reference, cpu_grade_rgb_reference,
    },
    gpu_compute_kernels::{
        DownsampleCrop, DownsampleCropOrientSpec, DownsampleDims, FilmSimUniforms,
        FilmicComputePipeline, ORIENT_TOP_LEFT, RgbaPixel, TileRect, cpu_downsample_rgb8_to_rgb8,
        cpu_downsample_rgba_f32_to_rgb8, create_push_constants, rgba_f32_to_srgb8,
    },
    optics::backproject_tile_source_roi,
    pipeline::{
        RgbBuffer, encode_jpeg,
        grading::shared_compute_device,
        raw::{CaptureDeconvConfig, CaptureDeconvRecipeExt},
    },
    presets::{FilmFormatGauge, FilmStockId, StockSensitometry},
    recipe::{FilmRecipe, sanitize_recipe},
    scopes::{
        RGB_PARADE_BIN_COUNT, RGB_PARADE_COLS, RGB_PARADE_PLANE_BINS, RGB_PARADE_ROWS,
        SyntheticScenePreset, VECTORSCOPE_BIN_COUNT, VECTORSCOPE_CENTER_COORD,
        VECTORSCOPE_GRID_DIM, calculate_scopes_from_rgb, compute_2d_scopes_rgb8_simd,
        compute_focus_peaking_mask, generate_synthetic_rgb_frame,
    },
};
use gpu_compute::TypedBuffer;

fn shared_test_pipeline() -> FilmicComputePipeline {
    let (device, _label) = shared_compute_device().expect("Vulkan/Lavapipe ComputeDevice required");
    FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new")
}

fn usize_to_f32(v: usize) -> f32 {
    f32::from(u16::try_from(v).expect("bounded test coordinate/count fits u16"))
}

fn build_shallow_sky_gradient(w: usize, h: usize) -> (Vec<[f32; 3]>, Vec<RgbaPixel>) {
    const SKY_MIN: f32 = 0.40;
    const SKY_SPAN: f32 = 0.04;
    let denom = usize_to_f32(w - 1);
    let mut plane = vec![[0.0_f32; 3]; w * h];
    let mut rgba = vec![[0.0_f32; 4]; w * h];
    for py in 0..h {
        for px in 0..w {
            let v = SKY_MIN + SKY_SPAN * (usize_to_f32(px) / denom);
            plane[py * w + px] = [v * 0.85, v * 0.94, v];
            rgba[py * w + px] = [v * 0.85, v * 0.94, v, 1.0];
        }
    }
    (plane, rgba)
}

fn verify_sky_patch_quantization_errors(
    sky_plane: &[[f32; 3]],
    dithered_cpu: &[u8],
    undithered: &[u8],
    (w, h): (usize, usize),
) {
    const PATCH_SIDE: usize = 8;
    let patch_area = usize_to_f32(PATCH_SIDE * PATCH_SIDE);
    let mut max_patch_err_dithered = 0.0_f32;
    let mut sum_patch_err_dithered = 0.0_f32;
    let mut sum_patch_err_undithered = 0.0_f32;
    let mut patch_count = 0_usize;

    for by in (0..h).step_by(PATCH_SIDE) {
        for bx in (0..w).step_by(PATCH_SIDE) {
            let mut true_sum = 0.0_f32;
            let mut dith_sum = 0.0_f32;
            let mut undith_sum = 0.0_f32;
            for dy in 0..PATCH_SIDE {
                for dx in 0..PATCH_SIDE {
                    let idx = (by + dy) * w + (bx + dx);
                    true_sum += sky_plane[idx][2] * 255.0;
                    dith_sum += f32::from(dithered_cpu[idx * 3 + 2]);
                    undith_sum += f32::from(undithered[idx * 3 + 2]);
                }
            }
            let err_d = (dith_sum - true_sum).abs() / patch_area;
            let err_u = (undith_sum - true_sum).abs() / patch_area;
            max_patch_err_dithered = max_patch_err_dithered.max(err_d);
            sum_patch_err_dithered += err_d;
            sum_patch_err_undithered += err_u;
            patch_count += 1;
        }
    }
    let mean_dith_err = sum_patch_err_dithered / usize_to_f32(patch_count);
    let mean_undith_err = sum_patch_err_undithered / usize_to_f32(patch_count);
    assert!(
        max_patch_err_dithered <= 0.15,
        "1-LSB R2-TPDF max 8x8 patch quantization error {max_patch_err_dithered:.4} LSB must be <= 0.15 LSB"
    );
    assert!(
        mean_dith_err * 4.0 < mean_undith_err,
        "1-LSB R2-TPDF mean patch error ({mean_dith_err:.4} LSB) must beat undithered stair-steps ({mean_undith_err:.4} LSB)"
    );
}

fn verify_dither_decorrelation_and_endpoints() {
    let sky_tint_plane = vec![[92.42_f32 / 255.0, 102.42 / 255.0, 112.42 / 255.0]; 64];
    let mut sky_tint_dithered = vec![0_u8; 64 * 3];
    quantize_rgb_tpdf_dither_simd(&sky_tint_plane, 0, 0, &mut sky_tint_dithered);
    let decorrelated_px = sky_tint_dithered
        .as_chunks::<{ filmic_engine::constants::RGB_CHANNELS }>()
        .0
        .iter()
        .filter(|px| {
            let dr = i32::from(px[0]) - 92;
            let dg = i32::from(px[1]) - 102;
            let db = i32::from(px[2]) - 112;
            !(dr == dg && dg == db)
        })
        .count();
    assert!(
        decorrelated_px >= 20,
        "3-channel R2-TPDF must decorrelate R/G/B phases on colored sky patches (got {decorrelated_px}/64)"
    );

    let mono_plane = vec![[0.4215_f32; 3]; 64];
    let mut mono_dithered = vec![0_u8; 64 * 3];
    quantize_rgb_tpdf_dither_simd(&mono_plane, 0, 0, &mut mono_dithered);
    for px in mono_dithered
        .as_chunks::<{ filmic_engine::constants::RGB_CHANNELS }>()
        .0
    {
        assert_eq!((px[0], px[1]), (px[1], px[2]));
    }

    let endpoints = vec![[0.0_f32, 0.0, 0.0], [1.0, 1.0, 1.0], [-0.5, 1.5, f32::NAN]];
    let mut ep_out = vec![0_u8; endpoints.len() * 3];
    quantize_rgb_tpdf_dither_simd(&endpoints, 0, 0, &mut ep_out);
    assert_eq!(&ep_out[0..3], &[0, 0, 0]);
    assert_eq!(&ep_out[3..6], &[255, 255, 255]);
    assert_eq!(&ep_out[6..9], &[0, 255, 0]);
}

#[test]
fn s57_r2_tpdf_dither_eliminates_sky_banding_preserves_endpoints_and_matches_gpu_cpu() {
    const SKY_W: u32 = 256;
    const SKY_H: u32 = 64;
    let w = SKY_W as usize;
    let h = SKY_H as usize;

    let (sky_plane, sky_rgba) = build_shallow_sky_gradient(w, h);
    let mut dithered_cpu = vec![0_u8; w * h * 3];
    for py in 0..h {
        quantize_rgb_tpdf_dither_simd(
            &sky_plane[py * w..(py + 1) * w],
            0,
            i32::try_from(py).expect("py fits i32"),
            &mut dithered_cpu[py * w * 3..(py + 1) * w * 3],
        );
    }
    let undithered = rgba_f32_to_srgb8(&sky_rgba);
    verify_sky_patch_quantization_errors(&sky_plane, &dithered_cpu, &undithered, (w, h));
    verify_dither_decorrelation_and_endpoints();

    let mut neutral_rgb = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_awb: false,
        smart_exposure: false,
        contrast: 1.0,
        saturation: 1.0,
        time: 0.125,
        ..FilmRecipe::default()
    };
    let cpu_run_a = cpu_grade_float_plane_reference(&sky_plane, SKY_W, SKY_H, &neutral_rgb, None);
    neutral_rgb.time = 9.875;
    let cpu_run_b = cpu_grade_float_plane_reference(&sky_plane, SKY_W, SKY_H, &neutral_rgb, None);
    assert_eq!(cpu_run_a, cpu_run_b);

    let pipeline = shared_test_pipeline();
    let gpu_pack = pipeline
        .gpu_pack_rgba_f32_to_rgb8_dithered(&sky_rgba, SKY_W, SKY_H)
        .expect("GPU rgb8_codec pack_dithered");
    assert_eq!(gpu_pack, dithered_cpu);

    let uniforms = FilmSimUniforms::from_recipe(&neutral_rgb, (SKY_W, SKY_H), None);
    let gpu_graded = pipeline
        .process_float_plane_with_uniforms(&sky_plane, SKY_W, SKY_H, &neutral_rgb, None, uniforms)
        .expect("GPU film_grade_image + rgb8_codec");
    for (i, (&g, &c)) in gpu_graded.iter().zip(&cpu_run_a).enumerate() {
        assert!(g.abs_diff(c) <= 1, "grade diff > 1 LSB at {i}: {g} vs {c}");
    }

    let ds_spec = DownsampleCropOrientSpec {
        src: DownsampleDims::new(SKY_W, SKY_H),
        crop: DownsampleCrop::full(DownsampleDims::new(SKY_W, SKY_H)),
        dst: DownsampleDims::new(SKY_W / 2, SKY_H / 2),
        orientation_tag: ORIENT_TOP_LEFT,
    };
    let gpu_ds = pipeline
        .gpu_downsample_rgba_f32(&sky_rgba, ds_spec)
        .expect("GPU downsample sky");
    let cpu_ds = cpu_downsample_rgba_f32_to_rgb8(&sky_rgba, ds_spec).expect("CPU downsample sky");
    for (i, (&g, &c)) in gpu_ds.iter().zip(&cpu_ds).enumerate() {
        assert!(
            g.abs_diff(c) <= 1,
            "downsample diff > 1 LSB at {i}: {g} vs {c}"
        );
    }
}

#[test]
fn s57_linear_preview_downsample_checkerboard_yields_gamma_correct_188_not_128() {
    const SRC_SIDE: u32 = 64;
    const DST_SIDE: u32 = 32;

    let n = (SRC_SIDE * SRC_SIDE) as usize;
    let mut byte_checker = vec![0_u8; n * 3];
    let mut float_checker = vec![[0.0_f32; 4]; n];
    for y in 0..SRC_SIDE as usize {
        for x in 0..SRC_SIDE as usize {
            let idx = y * (SRC_SIDE as usize) + x;
            let white = (x + y) % 2 == 0;
            let u = if white { 255_u8 } else { 0_u8 };
            let f = if white { 1.0_f32 } else { 0.0_f32 };
            byte_checker[idx * 3] = u;
            byte_checker[idx * 3 + 1] = u;
            byte_checker[idx * 3 + 2] = u;
            float_checker[idx] = [f, f, f, 1.0];
        }
    }

    let spec = DownsampleCropOrientSpec {
        src: DownsampleDims::new(SRC_SIDE, SRC_SIDE),
        crop: DownsampleCrop::full(DownsampleDims::new(SRC_SIDE, SRC_SIDE)),
        dst: DownsampleDims::new(DST_SIDE, DST_SIDE),
        orientation_tag: ORIENT_TOP_LEFT,
    };
    let pipeline = shared_test_pipeline();
    let gpu_u8 = pipeline
        .gpu_downsample_rgb8(&byte_checker, spec)
        .expect("GPU RGB8 checkerboard downsample");
    let cpu_u8 =
        cpu_downsample_rgb8_to_rgb8(&byte_checker, spec).expect("CPU RGB8 checkerboard downsample");
    let gpu_f32 = pipeline
        .gpu_downsample_rgba_f32(&float_checker, spec)
        .expect("GPU RGBA32F checkerboard downsample");
    let cpu_f32 = cpu_downsample_rgba_f32_to_rgb8(&float_checker, spec)
        .expect("CPU RGBA32F checkerboard downsample");

    for (label, buf) in [
        ("gpu_rgb8", &gpu_u8),
        ("cpu_rgb8", &cpu_u8),
        ("gpu_rgba_f32", &gpu_f32),
        ("cpu_rgba_f32", &cpu_f32),
    ] {
        let mean: f32 = buf.iter().map(|&v| f32::from(v)).sum::<f32>() / usize_to_f32(buf.len());
        assert!(
            (mean - 187.52).abs() <= 1.0,
            "{label} 2x checkerboard mean {mean:.2} must match linear-light sRGB ~188 (not gamma-averaged 128)"
        );
        for &b in buf {
            assert!(
                (186..=189).contains(&b),
                "{label} pixel {b} outside 186..=189"
            );
        }
    }
}

fn build_peaking_and_bokeh_fixture(w: usize, h: usize) -> (Vec<RgbaPixel>, Vec<u8>) {
    let mut float_src = vec![[0.0_f32; 4]; w * h];
    for py in 0..h {
        for px in 0..w {
            let v = if px < 30 {
                0.45_f32
            } else if px < 66 {
                let t = ((usize_to_f32(px) - 34.0) / 24.0).clamp(0.0, 1.0);
                let s = t * t * (3.0 - 2.0 * t);
                0.20 + 0.60 * s
            } else if px < 80 {
                0.20
            } else {
                0.85
            };
            float_src[py * w + px] = [v, v, v, 1.0];
        }
    }
    let byte_src = rgba_f32_to_srgb8(&float_src);
    (float_src, byte_src)
}

#[test]
fn s57_pre_grain_dual_scale_peaking_rejects_grain_and_bokeh_and_waveform_leaves_zero_bottom_strip()
{
    const W: u32 = 96;
    const H: u32 = 64;
    let w = W as usize;
    let h = H as usize;
    let bottom_start_y = (h * 4) / 5;
    let (float_src, byte_src) = build_peaking_and_bokeh_fixture(w, h);

    let wf_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        overlays: MonitoringOverlays {
            waveform_enabled: true,
            ..MonitoringOverlays::NONE
        },
        ..FilmRecipe::default()
    };
    let mut wf_cpu = byte_src.clone();
    apply_preview_overlays_in_place(&mut wf_cpu, W, H, &wf_recipe);
    let cpu_green_strip_px = wf_cpu[bottom_start_y * w * 3..]
        .as_chunks::<{ filmic_engine::constants::RGB_CHANNELS }>()
        .0
        .iter()
        .filter(|px| px[1] > px[0].saturating_add(40) && px[1] > px[2].saturating_add(40))
        .count();
    assert_eq!(cpu_green_strip_px, 0);

    let cpu_mask = compute_focus_peaking_mask(&byte_src, W, H, 0.70);
    let cpu_mask_slice = cpu_mask.as_slice();
    let bokeh_hits_cpu = (6..h - 6)
        .flat_map(|py| (36..58).map(move |px| cpu_mask_slice[py * w + px]))
        .filter(|&m| m > 0.0)
        .count();
    let crisp_hits_cpu = (6..h - 6)
        .filter(|&py| (79..=81).any(|px| cpu_mask_slice[py * w + px] > 0.15))
        .count();
    assert_eq!(bokeh_hits_cpu, 0);
    assert_eq!(crisp_hits_cpu, h - 12);

    let pipeline = shared_test_pipeline();
    let dev = pipeline.device_arc();
    let in_buf = TypedBuffer::<RgbaPixel>::storage_from(&dev, &float_src).expect("in_buf");
    let out_buf = TypedBuffer::<RgbaPixel>::storage(&dev, w * h).expect("out_buf");
    let lut_buf = TypedBuffer::<RgbaPixel>::storage_from(&dev, &vec![[0.0_f32; 4]; 33 * 33 * 33])
        .expect("lut_buf");

    let run_gpu_preview = |recipe: &FilmRecipe| -> Vec<RgbaPixel> {
        let ubo = FilmSimUniforms::from_recipe(recipe, (W, H), None);
        let ubo_buf = TypedBuffer::<FilmSimUniforms>::uniform_from(&dev, &[ubo]).expect("ubo");
        let pc = create_push_constants(W, H, recipe, recipe.time, false);
        let kernel = Arc::clone(
            pipeline
                .kernels()
                .film_grade_preview
                .kernel()
                .expect("compile lazy film_grade_preview"),
        );
        let mut stream = gpu_compute::CommandStream::recording(Arc::clone(&dev)).expect("stream");
        stream
            .dispatch_pushed(
                kernel.as_ref(),
                kernel.grid(W, H),
                &[&in_buf, &out_buf, &lut_buf, &in_buf, &ubo_buf],
                &pc,
            )
            .expect("dispatch film_grade_preview");
        stream.submit_and_wait().expect("submit film_grade_preview");
        out_buf.read().expect("read preview output")
    };

    let gpu_wf_out = run_gpu_preview(&wf_recipe);
    let gpu_green_strip_px = gpu_wf_out[bottom_start_y * w..]
        .iter()
        .filter(|px| px[1] - px[0] > 0.15 && px[1] - px[2] > 0.15)
        .count();
    assert_eq!(gpu_green_strip_px, 0);

    let pk_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        grain_amount: 0.85,
        grain_roughness: 1.0,
        grain_color_correlation: 1.0,
        peaking_sensitivity: 0.70,
        peaking_color: filmic_engine::recipe::FocusPeakingColor::Green,
        time: 0.5,
        ..FilmRecipe::default()
    };
    let gpu_pk_out = run_gpu_preview(&pk_recipe);
    let gpu_pk_slice = gpu_pk_out.as_slice();
    let is_peaked_gpu = |px: RgbaPixel| (px[1] - px[0]) > 0.10;
    let flat_grain_fp = (4..h - 4)
        .flat_map(|py| (4..26).map(move |px| gpu_pk_slice[py * w + px]))
        .filter(|&p| is_peaked_gpu(p))
        .count();
    let bokeh_fp = (4..h - 4)
        .flat_map(|py| (36..58).map(move |px| gpu_pk_slice[py * w + px]))
        .filter(|&p| is_peaked_gpu(p))
        .count();
    let crisp_rows = (4..h - 4)
        .filter(|&py| (79..=81).any(|px| is_peaked_gpu(gpu_pk_slice[py * w + px])))
        .count();
    assert_eq!(flat_grain_fp, 0);
    assert_eq!(bokeh_fp, 0);
    assert_eq!(crisp_rows, h - 8);
}

fn verify_neutral_grey_vectorscope(pipeline: &FilmicComputePipeline, w: usize, h: usize) {
    let width = u32::try_from(w).expect("w fits u32");
    let height = u32::try_from(h).expect("h fits u32");
    let mut grey_rgb = vec![0_u8; w * h * 3];
    for py in 0..h {
        for px in 0..w {
            let v = u8::try_from(((px + py) * 255) / (w + h)).unwrap_or(128);
            let idx = (py * w + px) * 3;
            grey_rgb[idx] = v;
            grey_rgb[idx + 1] = v;
            grey_rgb[idx + 2] = v;
        }
    }
    let grey_gpu = pipeline
        .accumulate_2d_scopes_rgb8(&grey_rgb, width, height)
        .expect("GPU neutral vectorscope");
    let grey_simd = compute_2d_scopes_rgb8_simd(&grey_rgb, width, height);
    assert_eq!(grey_gpu.vectorscope_bins.len(), VECTORSCOPE_BIN_COUNT);
    assert_eq!(grey_gpu.rgb_parade_bins.len(), RGB_PARADE_BIN_COUNT);

    let center_idx = VECTORSCOPE_CENTER_COORD * VECTORSCOPE_GRID_DIM + VECTORSCOPE_CENTER_COORD;
    assert!((grey_gpu.vectorscope_bins[center_idx] - 1.0).abs() <= 1e-6);
    for (idx, &val) in grey_gpu.vectorscope_bins.iter().enumerate() {
        if idx != center_idx {
            assert_eq!(val.to_bits(), 0.0_f32.to_bits());
        }
    }
    assert_eq!(grey_gpu, grey_simd);
}

#[test]
fn s57_gpu_and_simd_2d_okab_vectorscope_and_rgb_parade_parity_and_quadrants() {
    const W: u32 = 192;
    const H: u32 = 96;
    let w = W as usize;
    let h = H as usize;

    let pipeline = shared_test_pipeline();
    verify_neutral_grey_vectorscope(&pipeline, w, h);

    let mut bars_rgb = vec![0_u8; w * h * 3];
    for py in 0..h {
        for px in 0..w {
            let c = if px < w / 3 {
                [240_u8, 20, 20]
            } else if px < (2 * w) / 3 {
                [20_u8, 235, 30]
            } else {
                [25_u8, 40, 245]
            };
            let idx = (py * w + px) * 3;
            bars_rgb[idx..idx + 3].copy_from_slice(&c);
        }
    }
    let bars_scopes =
        calculate_scopes_from_rgb(&bars_rgb, W, H).expect("calculate_scopes_from_rgb");
    let bars_gpu = pipeline
        .accumulate_2d_scopes_rgb8(&bars_rgb, W, H)
        .expect("GPU colour bars scopes");

    let mut q2_red_energy = 0.0_f32;
    let mut q3_green_energy = 0.0_f32;
    let mut q4_blue_energy = 0.0_f32;
    for gy in 0..VECTORSCOPE_GRID_DIM {
        for gx in 0..VECTORSCOPE_GRID_DIM {
            let e = bars_gpu.vectorscope_bins[gy * VECTORSCOPE_GRID_DIM + gx];
            if gx < 32 && gy < 32 {
                q2_red_energy += e;
            } else if gx < 32 && gy > 32 {
                q3_green_energy += e;
            } else if gx > 32 && gy > 32 {
                q4_blue_energy += e;
            }
        }
    }
    assert!(q2_red_energy > 0.9);
    assert!(q3_green_energy > 0.9);
    assert!(q4_blue_energy > 0.9);

    let parade = &bars_scopes.rgb_parade_bins;
    assert_eq!(parade.len(), 3 * RGB_PARADE_COLS * RGB_PARADE_ROWS);
    assert!(parade[8 * RGB_PARADE_ROWS + (240 >> 2)] > 0.9);
    assert!(parade[RGB_PARADE_PLANE_BINS + 32 * RGB_PARADE_ROWS + (235 >> 2)] > 0.9);
    assert!(parade[2 * RGB_PARADE_PLANE_BINS + 56 * RGB_PARADE_ROWS + (245 >> 2)] > 0.9);

    let scene_rgb = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        W,
        H,
        200,
        1.0 / 125.0,
        1.5,
        0.0,
    );
    let gpu_scene = pipeline
        .accumulate_2d_scopes_rgb8(&scene_rgb, W, H)
        .expect("GPU ColorChecker scopes");
    let simd_scene = compute_2d_scopes_rgb8_simd(&scene_rgb, W, H);
    let max_vec_diff = gpu_scene
        .vectorscope_bins
        .iter()
        .zip(&simd_scene.vectorscope_bins)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    let max_par_diff = gpu_scene
        .rgb_parade_bins
        .iter()
        .zip(&simd_scene.rgb_parade_bins)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0_f32, f32::max);
    assert!(max_vec_diff <= 1e-4, "max_vec_diff={max_vec_diff}");
    assert!(max_par_diff <= 1e-4, "max_par_diff={max_par_diff}");
}

fn verify_legacy_recipe_json_and_xmp_roundtrip() {
    let mut legacy_val = serde_json::to_value(FilmRecipe::default()).expect("default recipe JSON");
    let obj = legacy_val.as_object_mut().expect("JSON object");
    for new_key in [
        "hsl_hue_red",
        "hsl_hue_orange",
        "hsl_hue_yellow",
        "hsl_hue_green",
        "hsl_hue_aqua",
        "hsl_hue_blue",
        "hsl_hue_purple",
        "hsl_hue_magenta",
        "film_format_gauge",
        "capture_sharpening",
        "dir_coupler_strength",
        "negative_scan_inversion",
        "horizon_roll_deg",
        "keystone_pitch",
        "keystone_yaw",
    ] {
        assert!(obj.remove(new_key).is_some(), "missing key {new_key}");
    }
    let legacy_str = serde_json::to_string(&legacy_val).expect("serialize legacy JSON");
    let decoded_legacy = FilmRecipe::from_json(&legacy_str).expect("deserialize legacy JSON");
    assert_eq!(decoded_legacy, FilmRecipe::default());

    let dirty = FilmRecipe {
        hsl_hue_red: 45.0,
        hsl_hue_aqua: -42.0,
        film_format_gauge: FilmFormatGauge::Large4x5,
        capture_sharpening: 2.5,
        dir_coupler_strength: 1.8,
        negative_scan_inversion: true,
        horizon_roll_deg: 25.0,
        keystone_pitch: -0.9,
        keystone_yaw: 0.8,
        ..FilmRecipe::default()
    };
    assert!(dirty.validate().is_err());
    let clean = sanitize_recipe(dirty);
    assert!(clean.validate().is_ok());
    assert_eq!(clean.hsl_hue_red.to_bits(), 30.0_f32.to_bits());
    assert_eq!(clean.hsl_hue_aqua.to_bits(), (-30.0_f32).to_bits());
    assert_eq!(clean.film_format_gauge, FilmFormatGauge::Large4x5);
    assert_eq!(clean.capture_sharpening.to_bits(), 1.0_f32.to_bits());
    assert_eq!(clean.dir_coupler_strength.to_bits(), 1.0_f32.to_bits());
    assert!(clean.negative_scan_inversion);
    assert_eq!(clean.horizon_roll_deg.to_bits(), 15.0_f32.to_bits());
    assert_eq!(clean.keystone_pitch.to_bits(), (-0.5_f32).to_bits());
    assert_eq!(clean.keystone_yaw.to_bits(), 0.5_f32.to_bits());

    let xmp =
        build_recipe_xmp_packet_with_metadata(&clean, Some(FilmStockId::Golden200), None, None)
            .expect("build XMP packet");
    assert!(xmp.contains("hsl_hue_aqua"));
    let tiny_jpeg = encode_jpeg(
        &RgbBuffer {
            width: 8,
            height: 8,
            pixels: vec![120_u8; 8 * 8 * 3],
        },
        92,
    )
    .expect("encode tiny JPEG");
    let meta = PhotoExifMetadata::from_recipe_and_camera(&clean, Some("Filmic"), Some("S57"));
    let stamped =
        embed_jpeg_exif_and_recipe_xmp(&tiny_jpeg, &meta, &clean, Some(FilmStockId::Golden200))
            .expect("stamp JPEG EXIF+XMP");
    let roundtripped =
        extract_recipe_from_photo_bytes(&stamped).expect("extract embedded XMP recipe from JPEG");
    assert_eq!(roundtripped, clean);
}

#[test]
fn s57_additive_film_recipe_legacy_json_xmp_and_engine_wiring_end_to_end() {
    verify_legacy_recipe_json_and_xmp_roundtrip();

    let deconv = CaptureDeconvConfig::from_recipe(&FilmRecipe {
        capture_sharpening: 0.65,
        sharpening: 0.0,
        ..FilmRecipe::default()
    });
    assert!(deconv.is_active() && (deconv.strength - 0.65).abs() <= 1e-6);

    let sens = StockSensitometry::resolve(
        &FilmRecipe {
            film_format_gauge: FilmFormatGauge::Super8,
            dir_coupler_strength: 0.55,
            ..FilmRecipe::default()
        },
        None,
    );
    assert_eq!(sens.format_gauge, FilmFormatGauge::Super8);
    assert!((sens.dir_coupler_strength - 0.55).abs() <= 1e-6);

    let tile = TileRect {
        interior_x: 0,
        interior_y: 0,
        interior_w: 64,
        interior_h: 64,
        padded_x: 0,
        padded_y: 0,
        padded_w: 64,
        padded_h: 64,
    };
    let roi_identity = backproject_tile_source_roi(&tile, (256, 256), &FilmRecipe::default(), 4);
    let roi_tilted = backproject_tile_source_roi(
        &tile,
        (256, 256),
        &FilmRecipe {
            horizon_roll_deg: 8.0,
            keystone_pitch: 0.18,
            ..FilmRecipe::default()
        },
        4,
    );
    assert_ne!(roi_tilted, roi_identity);

    let scene = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        64,
        48,
        200,
        1.0 / 125.0,
        1.5,
        0.0,
    );
    let base_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_awb: false,
        smart_exposure: false,
        ..FilmRecipe::default()
    };
    let styled_recipe = FilmRecipe {
        hsl_hue_red: 18.0,
        hsl_hue_blue: -16.0,
        film_format_gauge: FilmFormatGauge::Super8,
        dir_coupler_strength: 0.60,
        negative_scan_inversion: true,
        horizon_roll_deg: 4.5,
        grain_amount: 0.25,
        time: 0.5,
        ..base_recipe.clone()
    };
    let cpu_base = cpu_grade_rgb_reference(&scene, 64, 48, &base_recipe, None);
    let cpu_styled = cpu_grade_rgb_reference(&scene, 64, 48, &styled_recipe, None);
    assert_ne!(cpu_base, cpu_styled);

    let pipeline = shared_test_pipeline();
    let gpu_styled = pipeline
        .process_rgb(&scene, 64, 48, &styled_recipe, None)
        .expect("GPU process_rgb with all new S57.2 FilmRecipe fields");
    let mean_diff: f32 = gpu_styled
        .iter()
        .zip(&cpu_styled)
        .map(|(&g, &c)| f32::from(g.abs_diff(c)))
        .sum::<f32>()
        / usize_to_f32(gpu_styled.len());
    assert!(mean_diff <= 1.5, "mean_diff={mean_diff:.3}");
}
