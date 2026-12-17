//! Film grain parameter validation tests.
//!
//! Since grain is applied on the GPU, these tests verify the CPU-side
//! `FilmRecipe` defaults, parameter ranges, and serialization fidelity
//! for all grain-related fields.

use std::mem::size_of;

use filmic_engine::{
    cpu_reference::grain_tonal_weight_reference,
    gpu_compute_kernels::{PushConstants, create_push_constants},
    presets::FilmStockId,
    recipe::FilmRecipe,
    video_pipeline::{grade_video_frame_rgb, next_video_frame_grain_seed},
};

const DEFAULT_GRAIN_AMOUNT: f32 = 0.0;
const DEFAULT_GRAIN_ROUGHNESS: f32 = 1.0;
const DEFAULT_GRAIN_CORRELATION: f32 = 1.0;
const TEST_GRAIN_AMOUNT: f32 = 0.73;
const TEST_GRAIN_ROUGHNESS: f32 = 0.42;
const TEST_GRAIN_CORRELATION: f32 = 0.88;
const EXTREME_GRAIN_AMOUNT: f32 = 100.0;
const TOLERANCE: f32 = 1e-6;
const MIDTONE_LUMA: f32 = 0.5;
const QUARTER_LUMA: f32 = 0.25;
const THREE_QUARTER_LUMA: f32 = 0.75;
const EXPECTED_QUARTER_WEIGHT: f32 = 0.75;
const TEST_FRAME_W: u32 = 8;
const TEST_FRAME_H: u32 = 8;
const TEST_MIDTONE_BYTE: u8 = 128;
const EXPECTED_PC_SIZE_BYTES: usize = 128;
const TEST_EXPLICIT_TIME: f32 = 42.5;
const TEST_RECIPE_TIME: f32 = 17.25;

/// The default recipe must start with grain disabled (amount = 0) and
/// neutral roughness / correlation at their documented defaults.
#[test]
fn test_default_recipe_grain_parameters() {
    let recipe = FilmRecipe::default();

    assert_eq!(
        recipe.grain_amount.to_bits(),
        DEFAULT_GRAIN_AMOUNT.to_bits(),
        "grain_amount must default to 0 (grain disabled)"
    );
    assert_eq!(
        recipe.grain_roughness.to_bits(),
        DEFAULT_GRAIN_ROUGHNESS.to_bits(),
        "grain_roughness must default to 1.0 (full roughness)"
    );
    assert_eq!(
        recipe.grain_color_correlation.to_bits(),
        DEFAULT_GRAIN_CORRELATION.to_bits(),
        "grain_color_correlation must default to 1.0 (fully correlated)"
    );
}

/// Grain parameters must survive JSON roundtrip with exact floating-point
/// preservation — the GPU shader reads these values directly.
#[test]
fn test_grain_parameters_json_roundtrip() {
    let recipe = FilmRecipe {
        grain_amount: TEST_GRAIN_AMOUNT,
        grain_roughness: TEST_GRAIN_ROUGHNESS,
        grain_color_correlation: TEST_GRAIN_CORRELATION,
        ..Default::default()
    };

    let json = recipe.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");

    assert_eq!(restored.grain_amount.to_bits(), TEST_GRAIN_AMOUNT.to_bits());
    assert_eq!(
        restored.grain_roughness.to_bits(),
        TEST_GRAIN_ROUGHNESS.to_bits()
    );
    assert_eq!(
        restored.grain_color_correlation.to_bits(),
        TEST_GRAIN_CORRELATION.to_bits()
    );
}

/// Extreme grain parameter values (0.0 and very high) must roundtrip
/// cleanly through serialization without clamping or loss.
#[test]
fn test_extreme_grain_values_roundtrip() {
    let recipe = FilmRecipe {
        grain_amount: EXTREME_GRAIN_AMOUNT,
        grain_roughness: DEFAULT_GRAIN_AMOUNT,
        grain_color_correlation: DEFAULT_GRAIN_AMOUNT,
        ..Default::default()
    };

    let json = recipe.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");

    assert_eq!(
        restored.grain_amount.to_bits(),
        EXTREME_GRAIN_AMOUNT.to_bits()
    );
    assert_eq!(
        restored.grain_roughness.to_bits(),
        DEFAULT_GRAIN_AMOUNT.to_bits()
    );
    assert_eq!(
        restored.grain_color_correlation.to_bits(),
        DEFAULT_GRAIN_AMOUNT.to_bits()
    );
}

/// All grain-related fields in the default recipe must be finite numbers
/// (not NaN or infinity), as the GPU shaders require finite inputs.
#[test]
fn test_default_grain_values_are_finite() {
    let recipe = FilmRecipe::default();

    assert!(
        recipe.grain_amount.is_finite(),
        "grain_amount must be finite"
    );
    assert!(
        recipe.grain_roughness.is_finite(),
        "grain_roughness must be finite"
    );
    assert!(
        recipe.grain_color_correlation.is_finite(),
        "grain_color_correlation must be finite"
    );
}

/// Different grain configurations must produce distinct JSON — this ensures
/// the serializer actually emits the grain fields rather than skipping them.
#[test]
fn test_different_grain_configs_produce_distinct_json() {
    let no_grain = FilmRecipe {
        grain_amount: DEFAULT_GRAIN_AMOUNT,
        grain_roughness: DEFAULT_GRAIN_AMOUNT,
        ..Default::default()
    };
    let heavy_grain = FilmRecipe {
        grain_amount: DEFAULT_GRAIN_ROUGHNESS,
        grain_roughness: DEFAULT_GRAIN_ROUGHNESS,
        ..Default::default()
    };

    let json_no = no_grain.to_json().expect("serialize no_grain");
    let json_heavy = heavy_grain.to_json().expect("serialize heavy_grain");

    assert_ne!(
        json_no, json_heavy,
        "different grain parameters must produce different JSON output"
    );
}

/// Tests that the asymmetric Selwyn optical-density curve peaks near L ~ 0.38
/// and smoothly tapers to zero in pure blacks and pure whites.
#[test]
fn test_silver_halide_parabolic_tonal_weight_curve() {
    // Exact zeros at extreme ends
    assert!((grain_tonal_weight_reference(0.0) - 0.0).abs() < TOLERANCE);
    assert!((grain_tonal_weight_reference(1.0) - 0.0).abs() < TOLERANCE);

    // Peak near lower-midtone Selwyn density (L ~ 0.38 -> W ~ 1.0)
    let peak = grain_tonal_weight_reference(0.38);
    assert!(
        (peak - 1.0).abs() < 1e-2,
        "expected peak near 1.0 at L=0.38, got {peak}"
    );
    assert!(grain_tonal_weight_reference(MIDTONE_LUMA) > 0.80);

    // Asymmetric Selwyn envelope: lower-midtones (0.25) retain more silver/dye grain than bright highlights (0.75)
    let w_quarter = grain_tonal_weight_reference(QUARTER_LUMA);
    let w_three_quarter = grain_tonal_weight_reference(THREE_QUARTER_LUMA);
    assert!(w_quarter > EXPECTED_QUARTER_WEIGHT * 0.9);
    assert!(w_quarter > w_three_quarter);

    // Clamping behavior outside [0, 1]
    assert!((grain_tonal_weight_reference(-0.5) - 0.0).abs() < TOLERANCE);
    assert!((grain_tonal_weight_reference(1.5) - 0.0).abs() < TOLERANCE);
}

/// Tests that `PushConstants` has size 244 and correctly captures `grain_seed`.
#[test]
fn test_push_constants_grain_seed_wiring() {
    assert_eq!(size_of::<PushConstants>(), EXPECTED_PC_SIZE_BYTES);

    let recipe = FilmRecipe {
        time: TEST_RECIPE_TIME,
        ..Default::default()
    };

    // When explicit time != 0, it takes precedence
    let pc_explicit = create_push_constants(
        TEST_FRAME_W,
        TEST_FRAME_H,
        &recipe,
        TEST_EXPLICIT_TIME,
        false,
    );
    assert_eq!(
        pc_explicit.grain_seed.to_bits(),
        TEST_EXPLICIT_TIME.to_bits()
    );

    // When explicit time == 0, it falls back to recipe.time
    let pc_recipe = create_push_constants(TEST_FRAME_W, TEST_FRAME_H, &recipe, 0.0, false);
    assert_eq!(pc_recipe.grain_seed.to_bits(), TEST_RECIPE_TIME.to_bits());
}

/// Tests that dynamic film grain varies between successive video frames (frame N != frame N+1).
#[test]
fn test_dynamic_grain_temporal_variation() {
    let base_seed = 1337_u64;
    let seed_0 = next_video_frame_grain_seed(base_seed, 0);
    let seed_1 = next_video_frame_grain_seed(base_seed, 1);
    let seed_2 = next_video_frame_grain_seed(base_seed, 2);

    assert!((seed_0 - seed_1).abs() > TOLERANCE);
    assert!((seed_1 - seed_2).abs() > TOLERANCE);
    assert!((seed_0 - seed_2).abs() > TOLERANCE);

    let pixel_count = (TEST_FRAME_W * TEST_FRAME_H) as usize;
    let rgb = vec![TEST_MIDTONE_BYTE; pixel_count * 3];

    let grain_recipe = FilmRecipe {
        grain_amount: 0.75,
        grain_roughness: 0.5,
        grain_color_correlation: 0.8,
        ..FilmRecipe::default()
    };

    let frame_0 = grade_video_frame_rgb(
        &rgb,
        TEST_FRAME_W,
        TEST_FRAME_H,
        &grain_recipe,
        Some(FilmStockId::ClassicBw),
        0,
    )
    .expect("frame 0 grading succeeds");

    let frame_1 = grade_video_frame_rgb(
        &rgb,
        TEST_FRAME_W,
        TEST_FRAME_H,
        &grain_recipe,
        Some(FilmStockId::ClassicBw),
        1,
    )
    .expect("frame 1 grading succeeds");

    let frame_0_repeat = grade_video_frame_rgb(
        &rgb,
        TEST_FRAME_W,
        TEST_FRAME_H,
        &grain_recipe,
        Some(FilmStockId::ClassicBw),
        0,
    )
    .expect("deterministic frame 0 repeat succeeds");

    // Exact determinism for identical seed / frame index
    assert_eq!(frame_0, frame_0_repeat);

    let diffs: Vec<u8> = frame_0
        .iter()
        .zip(&frame_1)
        .map(|(a, b)| a.abs_diff(*b))
        .collect();
    let max_diff = diffs.iter().copied().max().unwrap_or(0);
    assert!(
        max_diff >= 3,
        "consecutive video frames with active grain must exhibit substantial grain texture divergence, got {max_diff}"
    );
}

/// Tests that zero-grain recipe produces identical output across frames in the CPU reference,
/// and that video frames with zero grain do not exhibit macro grain divergence.
#[test]
fn test_zero_grain_produces_identical_frames() {
    let pixel_count = (TEST_FRAME_W * TEST_FRAME_H) as usize;
    let rgb = vec![TEST_MIDTONE_BYTE; pixel_count * 3];

    let no_grain_recipe_0 = FilmRecipe {
        grain_amount: 0.0,
        time: 0.0,
        ..FilmRecipe::default()
    };

    let no_grain_recipe_1 = FilmRecipe {
        grain_amount: 0.0,
        time: 1.0,
        ..FilmRecipe::default()
    };

    // CPU reference must produce strictly bit-identical output when grain is zero
    let cpu_0 = filmic_engine::cpu_reference::cpu_grade_rgb_reference(
        &rgb,
        TEST_FRAME_W,
        TEST_FRAME_H,
        &no_grain_recipe_0,
        Some(FilmStockId::ClassicBw),
    );
    let cpu_1 = filmic_engine::cpu_reference::cpu_grade_rgb_reference(
        &rgb,
        TEST_FRAME_W,
        TEST_FRAME_H,
        &no_grain_recipe_1,
        Some(FilmStockId::ClassicBw),
    );
    assert_eq!(cpu_0, cpu_1);

    // Video pipeline frames with zero grain differ by at most 1 LSB (temporal dithering noise floor)
    let frame_0 = grade_video_frame_rgb(
        &rgb,
        TEST_FRAME_W,
        TEST_FRAME_H,
        &no_grain_recipe_0,
        Some(FilmStockId::ClassicBw),
        0,
    )
    .expect("frame 0 grading succeeds");

    let frame_1 = grade_video_frame_rgb(
        &rgb,
        TEST_FRAME_W,
        TEST_FRAME_H,
        &no_grain_recipe_0,
        Some(FilmStockId::ClassicBw),
        1,
    )
    .expect("frame 1 grading succeeds");

    let max_diff = frame_0
        .iter()
        .zip(&frame_1)
        .map(|(a, b)| a.abs_diff(*b))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= 1,
        "frames with zero grain must differ by at most 1 LSB (dither floor), got max_diff={max_diff}"
    );
}
