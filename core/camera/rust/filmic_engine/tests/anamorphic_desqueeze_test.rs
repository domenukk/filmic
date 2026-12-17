//! Integration tests for Anamorphic Desqueeze, Framing Masks, and Brown-Conrady Lens Distortion.

use std::mem::size_of;

use filmic_engine::{
    cpu_reference::cpu_grade_rgb_reference,
    gpu_compute_kernels::{
        FilmicComputePipeline, PushConstants, create_push_constants, f16_to_f32, f32_to_f16,
    },
    optics::{
        AnamorphicDesqueeze, FramingAspectRatio, FramingMaskOpacity, apply_anamorphic_desqueeze_uv,
        apply_brown_conrady_uv, calculate_framing_bounds, evaluate_framing_mask_cpu,
    },
    pipeline::grading::shared_compute_device,
    recipe::FilmRecipe,
};

const TOLERANCE: f32 = 1e-4;
const TEST_W: usize = 32;
const TEST_H: usize = 18; // 16:9 aspect ratio
const TEST_W_U32: u32 = 32;
const TEST_H_U32: u32 = 18;
const TEST_CHANNELS: usize = 3;
const MAX_GPU_CPU_PARITY_LSB: u8 = 1;

fn neutral_optics_rgb_recipe() -> FilmRecipe {
    FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_exposure: false,
        smart_awb: false,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    }
}

fn max_channel_diff(a: &[u8], b: &[u8]) -> u8 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b.iter())
        .map(|(&x, &y)| x.abs_diff(y))
        .max()
        .unwrap_or(0)
}

#[test]
fn test_anamorphic_desqueeze_factors_and_invariants() {
    assert!((AnamorphicDesqueeze::Spherical1_0x.factor() - 1.00).abs() < TOLERANCE);
    assert!((AnamorphicDesqueeze::Desqueeze1_25x.factor() - 1.25).abs() < TOLERANCE);
    assert!((AnamorphicDesqueeze::Desqueeze1_33x.factor() - 1.333_333_4).abs() < TOLERANCE);
    assert!((AnamorphicDesqueeze::Desqueeze1_50x.factor() - 1.50).abs() < TOLERANCE);
    assert!((AnamorphicDesqueeze::Desqueeze1_60x.factor() - 1.60).abs() < TOLERANCE);
    assert!((AnamorphicDesqueeze::Desqueeze1_80x.factor() - 1.80).abs() < TOLERANCE);
    assert!((AnamorphicDesqueeze::Desqueeze2_00x.factor() - 2.00).abs() < TOLERANCE);

    // Inverse factor relation: factor * inv_factor == 1.0
    for factor in AnamorphicDesqueeze::all() {
        let product = factor.factor() * factor.inv_factor();
        assert!(
            (product - 1.0).abs() < TOLERANCE,
            "factor * inv_factor must equal 1.0 for {factor:?}"
        );
        assert_eq!(
            AnamorphicDesqueeze::from_code(factor.code()),
            *factor,
            "Roundtrip code conversion failed for {factor:?}"
        );
    }
}

#[test]
fn test_framing_aspect_ratio_targets_and_bounds() {
    let ratios = FramingAspectRatio::all();
    assert_eq!(ratios.len(), 13);

    assert!(FramingAspectRatio::OpenGate.target_aspect_f32().abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio16x9.target_aspect_f32() - (16.0 / 9.0)).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio1_85x1.target_aspect_f32() - 1.85).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio2_35x1.target_aspect_f32() - 2.35).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio2_39x1.target_aspect_f32() - 2.39).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio2_76x1.target_aspect_f32() - 2.76).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio1_66x1.target_aspect_f32() - (5.0 / 3.0)).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio1_375x1.target_aspect_f32() - 1.375).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio1x1.target_aspect_f32() - 1.00).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio4x5.target_aspect_f32() - 0.80).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio65x24.target_aspect_f32() - (65.0 / 24.0)).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio3x2.target_aspect_f32() - 1.50).abs() < TOLERANCE);
    assert!((FramingAspectRatio::Ratio4x3.target_aspect_f32() - (4.0 / 3.0)).abs() < TOLERANCE);

    let sensor_aspect = 16.0 / 9.0; // ~1.7778

    // Wider framing (2.39:1 on 16:9) -> Letterbox (x bounds full, y bounds centered)
    let (xb_scope, yb_scope) =
        calculate_framing_bounds(sensor_aspect, FramingAspectRatio::Ratio2_39x1);
    assert!((xb_scope[0] - 0.0).abs() < TOLERANCE && (xb_scope[1] - 1.0).abs() < TOLERANCE);
    assert!(yb_scope[0] > 0.0 && yb_scope[1] < 1.0);
    let expected_h = sensor_aspect / 2.39;
    assert!(((yb_scope[1] - yb_scope[0]) - expected_h).abs() < TOLERANCE);

    // Taller/narrower framing (1:1 Square on 16:9) -> Pillarbox (y bounds full, x bounds centered)
    let (xb_sq, yb_sq) = calculate_framing_bounds(sensor_aspect, FramingAspectRatio::Ratio1x1);
    assert!((yb_sq[0] - 0.0).abs() < TOLERANCE && (yb_sq[1] - 1.0).abs() < TOLERANCE);
    assert!(xb_sq[0] > 0.0 && xb_sq[1] < 1.0);
    let expected_w = 1.0 / sensor_aspect;
    assert!(((xb_sq[1] - xb_sq[0]) - expected_w).abs() < TOLERANCE);
}

#[test]
fn test_framing_mask_opacity_transmission() {
    assert!((FramingMaskOpacity::Solid100.alpha() - 1.00).abs() < TOLERANCE);
    assert!((FramingMaskOpacity::Matte75.alpha() - 0.75).abs() < TOLERANCE);
    assert!((FramingMaskOpacity::Matte50.alpha() - 0.50).abs() < TOLERANCE);
    assert!((FramingMaskOpacity::LinesOnly.alpha() - 0.00).abs() < TOLERANCE);

    let sensor_aspect = 16.0 / 9.0;
    // Inside optical center (0.5, 0.5) must always have transmission 1.0
    let inside_transmission = evaluate_framing_mask_cpu(
        [0.5, 0.5],
        sensor_aspect,
        FramingAspectRatio::Ratio2_39x1,
        FramingMaskOpacity::Matte75,
    );
    assert!((inside_transmission - 1.0).abs() < TOLERANCE);

    // Extreme top edge (0.5, 0.02) outside 2.39:1 crop must have transmission (1.0 - 0.75) = 0.25
    let outside_transmission = evaluate_framing_mask_cpu(
        [0.5, 0.02],
        sensor_aspect,
        FramingAspectRatio::Ratio2_39x1,
        FramingMaskOpacity::Matte75,
    );
    assert!((outside_transmission - 0.25).abs() < TOLERANCE);
}

#[test]
fn test_brown_conrady_lens_distortion_symmetry_and_aspect_correction() {
    let aspect = 16.0 / 9.0;

    // Zero coefficients must yield exact identity
    let uv_in = [0.85, 0.25];
    let uv_ident = apply_brown_conrady_uv(uv_in, aspect, 0.0, 0.0);
    assert!((uv_ident[0] - uv_in[0]).abs() < TOLERANCE);
    assert!((uv_ident[1] - uv_in[1]).abs() < TOLERANCE);

    // Center point (0.5, 0.5) must never move under any distortion
    let center = [0.5, 0.5];
    let center_dist = apply_brown_conrady_uv(center, aspect, 0.35, -0.15);
    assert!((center_dist[0] - 0.5).abs() < TOLERANCE);
    assert!((center_dist[1] - 0.5).abs() < TOLERANCE);

    // Barrel distortion (k1 > 0) expands coordinates outward from center
    let p_right = [0.90, 0.50];
    let p_dist = apply_brown_conrady_uv(p_right, aspect, 0.20, 0.0);
    assert!(
        p_dist[0] > p_right[0],
        "Barrel distortion should push u > 0.90: got {}",
        p_dist[0]
    );

    // Pincushion distortion (k1 < 0) pulls coordinates inward toward center
    let p_pin = apply_brown_conrady_uv(p_right, aspect, -0.20, 0.0);
    assert!(
        p_pin[0] < p_right[0],
        "Pincushion distortion should pull u < 0.90: got {}",
        p_pin[0]
    );
}

#[test]
fn test_anamorphic_desqueeze_uv_mapping() {
    let center = [0.5, 0.5];
    let desq_center = apply_anamorphic_desqueeze_uv(center, AnamorphicDesqueeze::Desqueeze2_00x);
    assert!((desq_center[0] - 0.5).abs() < TOLERANCE);
    assert!((desq_center[1] - 0.5).abs() < TOLERANCE);

    let edge = [0.9, 0.5];
    let desq_edge = apply_anamorphic_desqueeze_uv(edge, AnamorphicDesqueeze::Desqueeze2_00x);
    // (0.9 - 0.5) / 2.0 = 0.2 -> 0.5 + 0.2 = 0.7
    assert!((desq_edge[0] - 0.70).abs() < TOLERANCE);
    assert!((desq_edge[1] - 0.50).abs() < TOLERANCE);
}

#[test]
fn test_framing_mask_cpu_application() {
    let image = vec![200u8; TEST_W * TEST_H * TEST_CHANNELS];
    let recipe = FilmRecipe {
        framing_mask: FramingAspectRatio::Ratio2_39x1,
        framing_mask_mode: FramingMaskOpacity::Solid100,
        ..neutral_optics_rgb_recipe()
    };
    let masked = cpu_grade_rgb_reference(&image, TEST_W_U32, TEST_H_U32, &recipe, None);

    // Top-left corner (0, 0) should be solid black (0)
    assert_eq!(masked[0], 0);
    assert_eq!(masked[1], 0);
    assert_eq!(masked[2], 0);

    // Center pixel (TEST_W / 2, TEST_H / 2) should remain intact (200)
    let center_idx = ((TEST_H / 2) * TEST_W + (TEST_W / 2)) * TEST_CHANNELS;
    assert_eq!(masked[center_idx], 200);

    if let Some((device, backend)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline init");
        let gpu_masked = pipeline
            .process_rgb(&image, TEST_W_U32, TEST_H_U32, &recipe, None)
            .expect("GPU framing mask render must succeed");
        let diff = max_channel_diff(&gpu_masked, &masked);
        assert!(
            diff <= MAX_GPU_CPU_PARITY_LSB,
            "{backend} vs CPU framing mask parity diff {diff} > {MAX_GPU_CPU_PARITY_LSB} LSB"
        );
    }
}

#[test]
fn test_push_constants_push_size_and_distortion_packing() {
    assert_eq!(size_of::<PushConstants>(), 128);

    let recipe = FilmRecipe {
        lens_distortion_amount: 0.125,
        lens_distortion_k2: -0.0625,
        desqueeze_ratio: AnamorphicDesqueeze::Desqueeze1_33x,
        framing_mask: FramingAspectRatio::Ratio2_39x1,
        framing_mask_mode: FramingMaskOpacity::Matte50,
        ..neutral_optics_rgb_recipe()
    };

    let pc = create_push_constants(1920, 1080, &recipe, 0.0, false);
    assert!((pc.lens_distortion_k1() - 0.125).abs() < TOLERANCE);
    assert!((pc.lens_distortion_k2() - (-0.0625)).abs() < TOLERANCE);
    assert_eq!(
        pc.desqueeze_ratio(),
        AnamorphicDesqueeze::Desqueeze1_33x.code()
    );
    assert_eq!(pc.framing_mask(), FramingAspectRatio::Ratio2_39x1.code());
    assert_eq!(pc.framing_mask_mode(), FramingMaskOpacity::Matte50.code());

    // f16 half-precision conversions
    let h1 = f32_to_f16(0.125);
    let f1 = f16_to_f32(h1);
    assert!((f1 - 0.125).abs() < TOLERANCE);

    // Live production grading pipeline with distortion, desqueeze, and Matte50 framing mask
    let image = vec![180u8; TEST_W * TEST_H * TEST_CHANNELS];
    let processed = cpu_grade_rgb_reference(&image, TEST_W_U32, TEST_H_U32, &recipe, None);
    let center_idx = ((TEST_H / 2) * TEST_W + (TEST_W / 2)) * TEST_CHANNELS;
    assert!(
        processed[center_idx].abs_diff(180) <= 1,
        "Unmasked center pixel must stay near 180, got {}",
        processed[center_idx]
    );
    // Outer border is masked by Matte50 (50% transmission ≈ 90, within 1 LSB of half center)
    assert!(
        processed[0].abs_diff(90) <= 1 && processed[0].abs_diff(processed[center_idx] / 2) <= 1,
        "Outer border must be attenuated by Matte50 (~90): got border={}, center={}",
        processed[0],
        processed[center_idx]
    );

    if let Some((device, backend)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline init");
        let gpu_processed = pipeline
            .process_rgb(&image, TEST_W_U32, TEST_H_U32, &recipe, None)
            .expect("GPU distortion + Matte50 render must succeed");
        let diff = max_channel_diff(&gpu_processed, &processed);
        assert!(
            diff <= MAX_GPU_CPU_PARITY_LSB,
            "{backend} vs CPU distortion + Matte50 parity diff {diff} > {MAX_GPU_CPU_PARITY_LSB} LSB"
        );
    }
}

#[test]
fn test_cpu_grade_rgb_reference_optics_and_denoise_parity() {
    use filmic_engine::cpu_reference::cpu_grade_rgb_reference;

    let w_u32 = u32::try_from(TEST_W).expect("TEST_W fits u32");
    let h_u32 = u32::try_from(TEST_H).expect("TEST_H fits u32");

    // Build a synthetic textured gradient RGB frame so spatial & geometric stages have signal.
    let mut src = Vec::with_capacity(TEST_W * TEST_H * TEST_CHANNELS);
    for y in 0..TEST_H {
        for x in 0..TEST_W {
            let checker = if (x + y) % 2 == 0 { 24u8 } else { 0u8 };
            let r = u8::try_from(x * 200 / TEST_W)
                .expect("r fits u8")
                .saturating_add(checker);
            let g = u8::try_from(y * 200 / TEST_H)
                .expect("g fits u8")
                .saturating_add(checker / 2);
            let b = u8::try_from((x + y) * 100 / (TEST_W + TEST_H))
                .expect("b fits u8")
                .saturating_add(checker);
            src.extend_from_slice(&[r, g, b]);
        }
    }

    let base_recipe = FilmRecipe {
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    let baseline = cpu_grade_rgb_reference(&src, w_u32, h_u32, &base_recipe, None);

    // 1. Anamorphic desqueeze must alter horizontal geometry in CPU reference grading.
    let desqueezed = cpu_grade_rgb_reference(
        &src,
        w_u32,
        h_u32,
        &FilmRecipe {
            desqueeze_ratio: AnamorphicDesqueeze::Desqueeze1_50x,
            ..base_recipe.clone()
        },
        None,
    );
    assert_ne!(
        baseline, desqueezed,
        "desqueeze_ratio must modify cpu_grade_rgb_reference output"
    );

    // 2. Brown-Conrady distortion + CA + lens shading must alter edge pixels.
    let optics_modified = cpu_grade_rgb_reference(
        &src,
        w_u32,
        h_u32,
        &FilmRecipe {
            lens_distortion_amount: 0.22,
            lens_distortion_k2: -0.08,
            chromatic_aberration_amount: 0.45,
            lens_shading_r: 0.35,
            lens_shading_b: 0.25,
            ..base_recipe.clone()
        },
        None,
    );
    assert_ne!(
        baseline, optics_modified,
        "lens distortion, CA, and shading must modify cpu_grade_rgb_reference output"
    );

    // 3. Denoise + local tonemapping must alter high-frequency / contrast pixels.
    let denoised_tonemapped = cpu_grade_rgb_reference(
        &src,
        w_u32,
        h_u32,
        &FilmRecipe {
            denoise_luma: 0.65,
            denoise_chroma: 0.65,
            local_tonemap_strength: 0.60,
            ..base_recipe.clone()
        },
        None,
    );
    assert_ne!(
        baseline, denoised_tonemapped,
        "denoise_luma/chroma and local_tonemap_strength must modify cpu_grade_rgb_reference output"
    );
}
