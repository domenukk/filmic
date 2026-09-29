//! Film grain parameter validation tests.
//!
//! Since grain is applied on the GPU, these tests verify the CPU-side
//! `FilmRecipe` defaults, parameter ranges, and serialization fidelity
//! for all grain-related fields.

use filmic_engine::recipe::FilmRecipe;

const DEFAULT_GRAIN_AMOUNT: f32 = 0.0;
const DEFAULT_GRAIN_ROUGHNESS: f32 = 1.0;
const DEFAULT_GRAIN_CORRELATION: f32 = 1.0;
const TEST_GRAIN_AMOUNT: f32 = 0.73;
const TEST_GRAIN_ROUGHNESS: f32 = 0.42;
const TEST_GRAIN_CORRELATION: f32 = 0.88;
const EXTREME_GRAIN_AMOUNT: f32 = 100.0;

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
