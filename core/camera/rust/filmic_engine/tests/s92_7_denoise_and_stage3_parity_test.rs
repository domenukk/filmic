//! Track S92.7 verification suite:
//! 1. Light chroma-only 3×3 bilateral GPU↔CPU parity (`<= 1 LSB`) on both RGB and RAW, plus
//!    proof that heavy denoise (`denoise_luma > 1e-4` or `denoise_chroma > 0.15`) still runs
//!    full 5×5 patch NLM and 5-scale à-trous VST.
//! 2. `capture_wavelet_scale_mode_for_recipe` single-source-of-truth gate (`Preview3Scale` vs `Full5Scale`).
//! 3. Optimized 2-trig Lanczos-3 + row-major unoriented `stage3_lens_warp` GPU↔CPU parity across
//!    all 8 TIFF orientations (`1..=8`, untiled and strip-tiled).

#![cfg(not(target_arch = "wasm32"))]

use dng_io::{DngFixVignetteRadialOpcode, DngStage3LensSpec, DngWarpRectilinearOpcode};
use filmic_engine::{
    capture::transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    constants::{
        LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD, LIGHT_CHROMA_DENOISE_LUMA_EPS, RGB_CHANNELS,
        RGBA_F32_BYTES_PER_PIXEL, is_light_chroma_only_denoise,
    },
    cpu_reference::{
        WaveletScaleMode, capture_wavelet_scale_mode_for_recipe, cpu_grade_rgb_reference,
        spatial_denoise::{
            apply_opponent_ycbcr_3x3_preview_bilateral_and_wiener_pixel,
            apply_opponent_ycbcr_5x5_nlm_and_wiener_pixel,
        },
    },
    gpu_compute_kernels::{FilmicComputePipeline, Stage3ColorMatrix},
    gpu_compute_pipeline::Stage3WarpDispatchSpec,
    pipeline::{
        grading::shared_compute_device,
        negative::transform_camera_rgb_to_linear_rec2020_in_place_simd,
    },
    presets::{FilmStockId, preset_for_stock, resolve_active_lut},
    recipe::FilmRecipe,
};

const PARITY_W: u32 = 96;
const PARITY_H: u32 = 72;
const STAGE3_W: u32 = 80;
const STAGE3_H: u32 = 60;
const MAX_LSB_DIFF: u8 = 1;
const MAX_FULL_STOCK_FP16_LSB_DIFF: u8 = 2;
const STAGE3_PARITY_TOL: f32 = 5.0e-4;
const LIGHT_CHROMA_STRENGTH: f32 = 0.04;
const HEAVY_CHROMA_STRENGTH: f32 = 0.35;
const HEAVY_LUMA_STRENGTH: f32 = 0.25;
const NOISE_A_TEST: f32 = 0.002;
const NOISE_B_TEST: f32 = 0.0005;
const DETAIL_PRESERVE_TEST: f32 = 0.75;
const TEST_BASELINE_GAIN: f32 = 1.15;
const FORCED_STRIP_ROWS: u64 = 24;
const TEST_CAM_TO_REC2020: [[f32; 3]; 3] = [
    [1.18, -0.14, -0.04],
    [-0.08, 1.14, -0.06],
    [0.02, -0.12, 1.10],
];

fn build_noisy_test_rgb8(width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity((width as usize) * (height as usize) * RGB_CHANNELS);
    let mut state: u32 = 0x5EED_9271;
    for y in 0..height {
        for x in 0..width {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let nr = i32::from(((state >> 24) & 0x1F) as u8) - 16;
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let ng = i32::from(((state >> 24) & 0x1F) as u8) - 16;
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let nb = i32::from(((state >> 24) & 0x1F) as u8) - 16;
            let base_r = i32::try_from((x * 220) / width.max(1) + 20).expect("r fits");
            let base_g = i32::try_from((y * 200) / height.max(1) + 28).expect("g fits");
            let base_b = i32::try_from(((x ^ y) * 3) % 210 + 20).expect("b fits");
            out.push(u8::try_from((base_r + nr).clamp(0, 255)).expect("u8"));
            out.push(u8::try_from((base_g + ng).clamp(0, 255)).expect("u8"));
            out.push(u8::try_from((base_b + nb).clamp(0, 255)).expect("u8"));
        }
    }
    out
}

fn build_stage3_scene(width: u32, height: u32) -> Vec<[f32; RGB_CHANNELS]> {
    let mut out = Vec::with_capacity((width as usize) * (height as usize));
    for y in 0..height {
        for x in 0..width {
            let fx = f32::from(u16::try_from(x).expect("x fits u16"))
                / f32::from(u16::try_from(width).expect("w fits u16"));
            let fy = f32::from(u16::try_from(y).expect("y fits u16"))
                / f32::from(u16::try_from(height).expect("h fits u16"));
            out.push([
                0.14 + 0.95 * fx + 0.25 * (fx * 11.0).sin() * (fy * 7.0).cos(),
                0.18 + 0.85 * fy + 0.20 * (fx * 9.0 + fy * 13.0).cos(),
                0.12 + 0.75 * (1.0 - fx) * fy + 0.22 * (fy * 17.0).sin(),
            ]);
        }
    }
    out
}

fn max_u8_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

#[test]
fn light_chroma_denoise_threshold_and_wavelet_scale_selection_match_ssot() {
    assert!(is_light_chroma_only_denoise(0.0, LIGHT_CHROMA_STRENGTH));
    assert!(is_light_chroma_only_denoise(
        LIGHT_CHROMA_DENOISE_LUMA_EPS,
        LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD,
    ));
    assert!(!is_light_chroma_only_denoise(0.0, 0.0));
    assert!(!is_light_chroma_only_denoise(0.0, HEAVY_CHROMA_STRENGTH));
    assert!(!is_light_chroma_only_denoise(
        HEAVY_LUMA_STRENGTH,
        LIGHT_CHROMA_STRENGTH,
    ));

    let newsprint = preset_for_stock(FilmStockId::FadedNewsprint).recipe;
    assert_eq!(
        capture_wavelet_scale_mode_for_recipe(&newsprint),
        WaveletScaleMode::Preview3Scale,
        "Faded Newsprint light chroma-only preset must select fast 3-scale VST",
    );

    let heavy_chroma = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: HEAVY_CHROMA_STRENGTH,
        ..FilmRecipe::default()
    };
    assert_eq!(
        capture_wavelet_scale_mode_for_recipe(&heavy_chroma),
        WaveletScaleMode::Full5Scale,
    );

    let heavy_luma = FilmRecipe {
        denoise_luma: HEAVY_LUMA_STRENGTH,
        denoise_chroma: LIGHT_CHROMA_STRENGTH,
        ..FilmRecipe::default()
    };
    assert_eq!(
        capture_wavelet_scale_mode_for_recipe(&heavy_luma),
        WaveletScaleMode::Full5Scale,
    );
}

#[test]
fn gpu_vs_cpu_light_chroma_3x3_bilateral_and_heavy_5x5_nlm_parity_within_1_lsb() {
    let Some((device, _backend)) = shared_compute_device() else {
        return;
    };
    let pipeline = FilmicComputePipeline::new(device).expect("create FilmicComputePipeline");
    let src_rgb = build_noisy_test_rgb8(PARITY_W, PARITY_H);

    let newsprint_base = preset_for_stock(FilmStockId::FadedNewsprint).recipe;
    let light_cases = [
        FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: LIGHT_CHROMA_STRENGTH,
            grain_amount: 0.0,
            ..FilmRecipe::default()
        },
        FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: LIGHT_CHROMA_DENOISE_BILATERAL_THRESHOLD,
            grain_amount: 0.0,
            ..FilmRecipe::default()
        },
        FilmRecipe {
            denoise_luma: newsprint_base.denoise_luma,
            denoise_chroma: newsprint_base.denoise_chroma,
            grain_amount: 0.0,
            ..FilmRecipe::default()
        },
    ];
    for (idx, recipe) in light_cases.iter().enumerate() {
        let lut = resolve_active_lut(recipe.film_stock);
        let gpu_out = pipeline
            .process_rgb(
                &src_rgb,
                PARITY_W,
                PARITY_H,
                recipe,
                lut.as_ref().map(|l| l.floats.as_slice()),
            )
            .expect("GPU light chroma bilateral grade");
        let cpu_out =
            cpu_grade_rgb_reference(&src_rgb, PARITY_W, PARITY_H, recipe, recipe.film_stock);
        let diff = max_u8_diff(&gpu_out, &cpu_out);
        assert!(
            diff <= MAX_LSB_DIFF,
            "light chroma case #{idx} GPU vs CPU max diff {diff} > {MAX_LSB_DIFF} LSB"
        );
    }

    assert_full_stock_newsprint_parity(&pipeline, &src_rgb, &newsprint_base);

    // Heavy denoise must still match 5×5 patch NLM within <= 1 LSB on GPU and differ from 3×3 bilateral.
    let heavy_cases = [
        FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: HEAVY_CHROMA_STRENGTH,
            grain_amount: 0.0,
            ..FilmRecipe::default()
        },
        FilmRecipe {
            denoise_luma: HEAVY_LUMA_STRENGTH,
            denoise_chroma: LIGHT_CHROMA_STRENGTH,
            grain_amount: 0.0,
            ..FilmRecipe::default()
        },
    ];
    for (idx, recipe) in heavy_cases.iter().enumerate() {
        let gpu_out = pipeline
            .process_rgb(&src_rgb, PARITY_W, PARITY_H, recipe, None)
            .expect("GPU heavy 5x5 NLM grade");
        let cpu_out = cpu_grade_rgb_reference(&src_rgb, PARITY_W, PARITY_H, recipe, None);
        let diff = max_u8_diff(&gpu_out, &cpu_out);
        assert!(
            diff <= MAX_LSB_DIFF,
            "heavy 5x5 NLM case #{idx} GPU vs CPU max diff {diff} > {MAX_LSB_DIFF} LSB"
        );
    }

    assert_heavy_nlm5_distinct_from_bilateral3(&src_rgb, &heavy_cases[0]);
}

fn assert_full_stock_newsprint_parity(
    pipeline: &FilmicComputePipeline,
    src_rgb: &[u8],
    newsprint_base: &FilmRecipe,
) {
    let full_newsprint = FilmRecipe {
        grain_amount: 0.0,
        ..newsprint_base.clone()
    };
    let newsprint_lut = resolve_active_lut(full_newsprint.film_stock);
    let gpu_newsprint = pipeline
        .process_rgb(
            src_rgb,
            PARITY_W,
            PARITY_H,
            &full_newsprint,
            newsprint_lut.as_ref().map(|l| l.floats.as_slice()),
        )
        .expect("GPU Faded Newsprint stock grade");
    let cpu_newsprint = cpu_grade_rgb_reference(
        src_rgb,
        PARITY_W,
        PARITY_H,
        &full_newsprint,
        full_newsprint.film_stock,
    );
    let newsprint_diff = max_u8_diff(&gpu_newsprint, &cpu_newsprint);
    assert!(
        newsprint_diff <= MAX_FULL_STOCK_FP16_LSB_DIFF,
        "Faded Newsprint full-stock GPU vs CPU max diff {newsprint_diff} > {MAX_FULL_STOCK_FP16_LSB_DIFF} LSB"
    );
}

fn assert_heavy_nlm5_distinct_from_bilateral3(src_rgb: &[u8], heavy_recipe: &FilmRecipe) {
    let plane: Vec<[f32; 3]> = src_rgb
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .map(|px| {
            [
                f32::from(px[0]) / 255.0,
                f32::from(px[1]) / 255.0,
                f32::from(px[2]) / 255.0,
            ]
        })
        .collect();
    let dims = (PARITY_W as usize, PARITY_H as usize);
    let mut max_kernel_delta = 0.0_f32;
    for py in 4..dims.1 - 4 {
        for px in 4..dims.0 - 4 {
            let center = plane[py * dims.0 + px];
            let nlm5 = apply_opponent_ycbcr_5x5_nlm_and_wiener_pixel(
                &plane,
                dims,
                (px, py),
                center,
                heavy_recipe,
                (NOISE_A_TEST, NOISE_B_TEST, DETAIL_PRESERVE_TEST),
            );
            let bilat3 = apply_opponent_ycbcr_3x3_preview_bilateral_and_wiener_pixel(
                &plane,
                dims,
                (px, py),
                center,
                heavy_recipe,
                (NOISE_A_TEST, NOISE_B_TEST, DETAIL_PRESERVE_TEST),
            );
            for c in 0..RGB_CHANNELS {
                max_kernel_delta = max_kernel_delta.max((nlm5[c] - bilat3[c]).abs());
            }
        }
    }
    assert!(
        max_kernel_delta > 0.005,
        "heavy chroma denoise must remain distinct from 3x3 bilateral (delta={max_kernel_delta})"
    );
}

#[test]
fn optimized_stage3_lens_warp_matches_cpu_across_all_orientations_untiled_and_striped() {
    let Some((device, _backend)) = shared_compute_device() else {
        return;
    };
    let pipeline = FilmicComputePipeline::new(device).expect("create FilmicComputePipeline");
    let src_size = PixelSize {
        width: STAGE3_W,
        height: STAGE3_H,
    };
    let crop = PixelRect {
        x: 6,
        y: 4,
        width: STAGE3_W - 12,
        height: STAGE3_H - 8,
    };
    let src = build_stage3_scene(STAGE3_W, STAGE3_H);
    let vig = DngFixVignetteRadialOpcode {
        coeffs: [0.18, -0.06, 0.02, 0.0, 0.0],
        optical_center: (0.49, 0.51),
    };
    let warp = DngWarpRectilinearOpcode {
        plane_coeffs: vec![[1.0, -0.075, 0.018, -0.004, 0.002, -0.0015]],
        optical_center: (0.49, 0.51),
    };
    let lens_spec = DngStage3LensSpec::from_slices(&[vig], &[warp], &[]);

    let mut cpu_warped = src.clone();
    lens_spec.apply_to_rgb_f32(STAGE3_W as usize, STAGE3_H as usize, &mut cpu_warped);
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cpu_warped,
        &TEST_CAM_TO_REC2020,
        TEST_BASELINE_GAIN,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cpu_warped);

    let color_matrix = Some(Stage3ColorMatrix {
        cam_to_rec2020_d65: TEST_CAM_TO_REC2020,
        baseline_exposure_gain: TEST_BASELINE_GAIN,
    });
    let forced_strip_limit = u64::from(STAGE3_W) * FORCED_STRIP_ROWS * RGBA_F32_BYTES_PER_PIXEL;

    for orientation in [
        TiffOrientation::TopLeft,
        TiffOrientation::TopRight,
        TiffOrientation::BottomRight,
        TiffOrientation::BottomLeft,
        TiffOrientation::LeftTop,
        TiffOrientation::RightTop,
        TiffOrientation::RightBottom,
        TiffOrientation::LeftBottom,
    ] {
        let (cpu_oriented, expected_size) =
            orient_region(&cpu_warped, 1, src_size, crop, orientation).expect("cpu orient_region");
        let spec = Stage3WarpDispatchSpec {
            lens_spec,
            apply_lens_warp: true,
            src_size,
            crop,
            orientation,
            color_matrix,
        };
        let (gpu_untiled, untiled_size) = pipeline
            .apply_stage3_lens_warp_f32(&src, &spec)
            .expect("GPU untiled stage3")
            .expect("GPU untiled Some");
        assert_eq!(untiled_size, expected_size);
        let untiled_err = gpu_untiled
            .iter()
            .zip(cpu_oriented.iter())
            .flat_map(|(a, b)| (0..RGB_CHANNELS).map(move |c| (a[c] - b[c]).abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            untiled_err <= STAGE3_PARITY_TOL,
            "untiled stage3 orientation {orientation:?} max err {untiled_err:.6} > {STAGE3_PARITY_TOL}"
        );

        let (gpu_striped, striped_size) = pipeline
            .apply_stage3_lens_warp_f32_with_limit(&src, &spec, forced_strip_limit)
            .expect("GPU striped stage3")
            .expect("GPU striped Some");
        assert_eq!(striped_size, expected_size);
        let striped_err = gpu_striped
            .iter()
            .zip(cpu_oriented.iter())
            .flat_map(|(a, b)| (0..RGB_CHANNELS).map(move |c| (a[c] - b[c]).abs()))
            .fold(0.0_f32, f32::max);
        assert!(
            striped_err <= STAGE3_PARITY_TOL,
            "striped stage3 orientation {orientation:?} max err {striped_err:.6} > {STAGE3_PARITY_TOL}"
        );
    }
}
