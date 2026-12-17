//! Integration tests for physical lens optics, flare synthesis, spectral dispersion, and aperture diffraction.

use std::mem::size_of;

use filmic_engine::{
    cpu_reference::{
        CpuTileWindow, cpu_grade_rgb_reference,
        pregrade_optics::{
            evaluate_pregrade_optics_and_spatial_cpu, needs_pregrade_optics_eval,
            unpack_raw_rgb8_plane,
        },
    },
    cpu_reference_spatial::SpatialContext,
    gpu_compute_kernels::{FilmicComputePipeline, PushConstants, create_push_constants},
    optics::{
        AnamorphicCoating, ApertureBladeCount, CAUCHY_BAND_COUNT, CAUCHY_BAND_OFFSETS,
        CAUCHY_DISPERSION_RATIO_BLUE_RED, CAUCHY_LAMBDAS_NM,
    },
    pipeline::grading::shared_compute_device,
    recipe::FilmRecipe,
};

const TOLERANCE: f32 = 1e-4;
const EXPECTED_PC_SIZE_BYTES: usize = 128;
const TEST_W: usize = 32;
const TEST_H: usize = 32;
const TEST_W_U32: u32 = 32;
const TEST_H_U32: u32 = 32;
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
fn test_push_constants_size_and_optical_field_offsets() {
    assert_eq!(
        size_of::<PushConstants>(),
        EXPECTED_PC_SIZE_BYTES,
        "PushConstants must remain exactly 128 bytes for Vulkan/WebGPU push constant compatibility"
    );

    let recipe = FilmRecipe {
        flare_anamorphic_streak: 0.65,
        flare_streak_tint: AnamorphicCoating::MagentaSciFi,
        flare_ghost_intensity: 0.45,
        spectral_dispersion_amount: 0.85,
        aperture_blades: ApertureBladeCount::Seven,
        lens_distortion_amount: 0.25,
        lens_distortion_k2: -0.10,
        desqueeze_ratio: filmic_engine::optics::AnamorphicDesqueeze::Desqueeze1_50x,
        framing_mask: filmic_engine::optics::FramingAspectRatio::Ratio2_39x1,
        framing_mask_mode: filmic_engine::optics::FramingMaskOpacity::Matte75,
        ..Default::default()
    };

    let pc = create_push_constants(1920, 1080, &recipe, 0.0, false);
    assert!((pc.flare_anamorphic_streak() - 0.65).abs() < 1e-2);
    assert!((pc.flare_ghost_intensity() - 0.45).abs() < 1e-2);
    assert!((pc.spectral_dispersion_amount() - 0.85).abs() < 1e-2);
    assert!((pc.lens_distortion_k1() - 0.25).abs() < 1e-3);
    assert!((pc.lens_distortion_k2() - (-0.10)).abs() < 1e-3);

    // Verify packed flags (aperture_blades in bits 14..=17, flare_streak_tint in bits 18..=19,
    // desqueeze_ratio in bits 20..=22, framing_mask in bits 23..=26, framing_mask_mode in bits 27..=28)
    let packed_blades = (pc.packed_flags >> 14) & 0x0F;
    assert_eq!(
        packed_blades, 7,
        "Aperture blades (7) must be packed at bit 14"
    );

    let packed_tint = (pc.packed_flags >> 18) & 0x03;
    assert_eq!(
        packed_tint,
        AnamorphicCoating::MagentaSciFi.code().cast_unsigned(),
        "Flare tint (MagentaSciFi=2) must be packed at bit 18"
    );

    let packed_desqueeze = (pc.packed_flags >> 20) & 0x07;
    assert_eq!(
        packed_desqueeze, 3,
        "Desqueeze ratio (3) must be packed at bit 20"
    );

    let packed_mask = (pc.packed_flags >> 23) & 0x0F;
    assert_eq!(packed_mask, 4, "Framing mask (4) must be packed at bit 23");

    let packed_mask_mode = (pc.packed_flags >> 27) & 0x03;
    assert_eq!(
        packed_mask_mode, 1,
        "Framing mask mode (1) must be packed at bit 27"
    );
}

#[test]
fn test_cauchy_dispersion_physics_invariants() {
    // 1. Wavelength ordering: 650nm (Red) > 580nm (Amber) > 530nm (Green) > 490nm (Cyan) > 440nm (Blue)
    assert_eq!(CAUCHY_BAND_COUNT, 5);
    assert!((CAUCHY_LAMBDAS_NM[0] - 650.0).abs() < TOLERANCE);
    assert!((CAUCHY_LAMBDAS_NM[1] - 580.0).abs() < TOLERANCE);
    assert!((CAUCHY_LAMBDAS_NM[2] - 530.0).abs() < TOLERANCE);
    assert!((CAUCHY_LAMBDAS_NM[3] - 490.0).abs() < TOLERANCE);
    assert!((CAUCHY_LAMBDAS_NM[4] - 440.0).abs() < TOLERANCE);

    // 2. Cauchy index relation: Δn_Blue / Δn_Red relative to Green (530nm) ≈ 1.738
    let offset_red = CAUCHY_BAND_OFFSETS[0].abs();
    let offset_blue = CAUCHY_BAND_OFFSETS[4].abs();
    let ratio = offset_blue / offset_red;
    assert!(
        (ratio - CAUCHY_DISPERSION_RATIO_BLUE_RED).abs() < 0.05,
        "Cauchy dispersion ratio Blue/Red must be approx 1.738: got {ratio}"
    );

    // 3. Green center offset must be within tolerance of 0
    assert!(CAUCHY_BAND_OFFSETS[2].abs() < TOLERANCE);
}

#[test]
fn test_anamorphic_coating_profiles() {
    assert_eq!(
        AnamorphicCoating::from_code(0),
        AnamorphicCoating::CookeBlue
    );
    assert_eq!(
        AnamorphicCoating::from_code(1),
        AnamorphicCoating::VintageAmber
    );
    assert_eq!(
        AnamorphicCoating::from_code(2),
        AnamorphicCoating::MagentaSciFi
    );
    assert_eq!(
        AnamorphicCoating::from_code(3),
        AnamorphicCoating::NeutralWhite
    );

    let blue_tint = AnamorphicCoating::CookeBlue.tint_rgb();
    assert!(
        blue_tint[2] > blue_tint[0],
        "Cooke Blue must have higher Blue than Red"
    );

    let amber_tint = AnamorphicCoating::VintageAmber.tint_rgb();
    assert!(
        amber_tint[0] > amber_tint[2],
        "Vintage Amber must have higher Red than Blue"
    );
}

#[test]
fn test_aperture_diffraction_ray_counts() {
    assert_eq!(ApertureBladeCount::Circular.starburst_ray_count(), 0);
    assert_eq!(ApertureBladeCount::Five.starburst_ray_count(), 10); // 2N for odd
    assert_eq!(ApertureBladeCount::Six.starburst_ray_count(), 6); // N for even
    assert_eq!(ApertureBladeCount::Seven.starburst_ray_count(), 14); // 2N for odd
    assert_eq!(ApertureBladeCount::Eight.starburst_ray_count(), 8); // N for even
    assert_eq!(ApertureBladeCount::Nine.starburst_ray_count(), 18); // 2N for odd
}

#[test]
fn test_anamorphic_streak_horizontal_spread() {
    // 32x32 image with single bright highlight pixel at center (16, 16)
    let mut image = vec![0u8; TEST_W * TEST_H * TEST_CHANNELS];
    let center_idx = (16 * TEST_W + 16) * TEST_CHANNELS;
    image[center_idx] = 255;
    image[center_idx + 1] = 255;
    image[center_idx + 2] = 255;

    let recipe = FilmRecipe {
        flare_anamorphic_streak: 1.0,
        flare_streak_tint: AnamorphicCoating::CookeBlue,
        ..neutral_optics_rgb_recipe()
    };

    let streaked = cpu_grade_rgb_reference(&image, TEST_W_U32, TEST_H_U32, &recipe, None);

    // Verify horizontal neighboring pixels on same row (16) received Cooke Blue flare streak energy
    let left_idx = (16 * TEST_W + 12) * TEST_CHANNELS;
    let right_idx = (16 * TEST_W + 20) * TEST_CHANNELS;
    assert!(
        streaked[left_idx + 2] > 0 && streaked[left_idx + 2] > streaked[left_idx],
        "Horizontal left pixel should receive Cooke Blue streak energy: got {:?}",
        &streaked[left_idx..left_idx + TEST_CHANNELS]
    );
    assert!(
        streaked[right_idx + 2] > 0 && streaked[right_idx + 2] > streaked[right_idx],
        "Horizontal right pixel should receive Cooke Blue streak energy: got {:?}",
        &streaked[right_idx..right_idx + TEST_CHANNELS]
    );

    // Verify vertical neighboring pixels (above and below center) did not receive streak spread
    let above_idx = (10 * TEST_W + 16) * TEST_CHANNELS;
    let below_idx = (22 * TEST_W + 16) * TEST_CHANNELS;
    assert_eq!(
        &streaked[above_idx..above_idx + TEST_CHANNELS],
        &[0, 0, 0],
        "Vertical pixel above should have zero anamorphic streak energy"
    );
    assert_eq!(
        &streaked[below_idx..below_idx + TEST_CHANNELS],
        &[0, 0, 0],
        "Vertical pixel below should have zero anamorphic streak energy"
    );

    if let Some((device, backend)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline init");
        let gpu_streaked = pipeline
            .process_rgb(&image, TEST_W_U32, TEST_H_U32, &recipe, None)
            .expect("GPU anamorphic streak render must succeed");
        let diff = max_channel_diff(&gpu_streaked, &streaked);
        assert!(
            diff <= MAX_GPU_CPU_PARITY_LSB,
            "{backend} vs CPU anamorphic streak parity diff {diff} > {MAX_GPU_CPU_PARITY_LSB} LSB"
        );
    }

    // Black frame with all optical flares enabled must remain exact zero
    let black = vec![0u8; TEST_W * TEST_H * TEST_CHANNELS];
    let all_flares_recipe = FilmRecipe {
        flare_anamorphic_streak: 1.0,
        flare_streak_tint: AnamorphicCoating::CookeBlue,
        flare_ghost_intensity: 1.0,
        aperture_blades: ApertureBladeCount::Six,
        ..neutral_optics_rgb_recipe()
    };
    assert_eq!(
        cpu_grade_rgb_reference(&black, TEST_W_U32, TEST_H_U32, &all_flares_recipe, None),
        black,
        "Flares on an all-black frame must produce exact zero output"
    );
}

#[test]
fn test_iris_ghosts_and_starburst_live_pipeline() {
    let mut image = vec![0u8; TEST_W * TEST_H * TEST_CHANNELS];
    for dy in 0..2 {
        for dx in 0..2 {
            let idx = ((8 + dy) * TEST_W + (8 + dx)) * TEST_CHANNELS;
            image[idx..idx + TEST_CHANNELS].fill(255);
        }
    }

    let recipe = FilmRecipe {
        flare_ghost_intensity: 0.90,
        aperture_blades: ApertureBladeCount::Six,
        ..neutral_optics_rgb_recipe()
    };
    let cpu_out = cpu_grade_rgb_reference(&image, TEST_W_U32, TEST_H_U32, &recipe, None);

    // Opposite quadrant across optical axis must receive conjugate iris ghost energy
    let mut opposite_quad_max = 0u8;
    for y in 18..TEST_H {
        for x in 18..TEST_W {
            let idx = (y * TEST_W + x) * TEST_CHANNELS;
            opposite_quad_max = opposite_quad_max.max(cpu_out[idx + 2]);
        }
    }
    assert!(
        opposite_quad_max > 0,
        "Conjugate iris ghost reflection must appear in the opposite quadrant across (0.5, 0.5)"
    );

    // Immediate surround of the 2x2 highlight at (8..=9, 8..=9) must receive diffraction starburst
    // energy within STARBURST_SCALE * TEST_W (~1.28 px).
    let spike_idx = (8 * TEST_W + 10) * TEST_CHANNELS;
    assert!(
        cpu_out[spike_idx] > 0,
        "Aperture diffraction starburst must illuminate spike pixels near highlight: got {:?}",
        &cpu_out[spike_idx..spike_idx + TEST_CHANNELS]
    );

    if let Some((device, backend)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline init");
        let gpu_out = pipeline
            .process_rgb(&image, TEST_W_U32, TEST_H_U32, &recipe, None)
            .expect("GPU ghost/starburst render must succeed");
        let diff = max_channel_diff(&gpu_out, &cpu_out);
        assert!(
            diff <= MAX_GPU_CPU_PARITY_LSB,
            "{backend} vs CPU ghost/starburst parity diff {diff} > {MAX_GPU_CPU_PARITY_LSB} LSB"
        );
    }
}

#[test]
fn test_optics_pipeline_zero_params_is_identity() {
    let mut image = vec![0u8; TEST_W * TEST_H * TEST_CHANNELS];
    for (i, b) in image.iter_mut().enumerate() {
        *b = u8::try_from(i % 256).expect("i % 256 fits in u8");
    }

    let recipe = neutral_optics_rgb_recipe();
    let window = CpuTileWindow::full_frame(TEST_W_U32, TEST_H_U32);
    assert!(
        !needs_pregrade_optics_eval(&recipe, &window),
        "Neutral recipe with zero optics params must not require pregrade optics evaluation"
    );

    // Float32 pre-grade optics stage must be exact bit-for-bit identity when optics knobs are zero.
    let float_plane = unpack_raw_rgb8_plane(&image, TEST_W * TEST_H);
    let spatial_ctx = SpatialContext::from_recipe(&recipe, TEST_W, TEST_H, None, None);
    let optics_out =
        evaluate_pregrade_optics_and_spatial_cpu(&float_plane, window, &recipe, spatial_ctx);
    assert_eq!(
        float_plane, optics_out,
        "Live float32 pregrade optics stage with zero params must be exact identity"
    );

    let cpu_processed = cpu_grade_rgb_reference(&image, TEST_W_U32, TEST_H_U32, &recipe, None);
    if let Some((device, backend)) = shared_compute_device() {
        let pipeline = FilmicComputePipeline::new(device).expect("GPU pipeline init");
        let gpu_processed = pipeline
            .process_rgb(&image, TEST_W_U32, TEST_H_U32, &recipe, None)
            .expect("GPU neutral render must succeed");
        let diff = max_channel_diff(&gpu_processed, &cpu_processed);
        assert!(
            diff <= MAX_GPU_CPU_PARITY_LSB,
            "{backend} vs CPU neutral render diff {diff} > {MAX_GPU_CPU_PARITY_LSB} LSB"
        );
    }
}
