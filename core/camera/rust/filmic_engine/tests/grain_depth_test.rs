//! Film grain parameter validation tests.
//!
//! Since grain is applied on the GPU, these tests verify the CPU-side
//! `FilmRecipe` defaults, parameter ranges, and serialization fidelity
//! for all grain-related fields.

use filmic_engine::recipe::FilmRecipe;

/// The default recipe must start with grain disabled (amount = 0) and
/// neutral roughness / correlation at their documented defaults.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_default_recipe_grain_parameters() {
    let recipe = FilmRecipe::default();

    assert_eq!(
        recipe.grain_amount, 0.0,
        "grain_amount must default to 0 (grain disabled)"
    );
    assert_eq!(
        recipe.grain_roughness, 1.0,
        "grain_roughness must default to 1.0 (full roughness)"
    );
    assert_eq!(
        recipe.grain_color_correlation, 1.0,
        "grain_color_correlation must default to 1.0 (fully correlated)"
    );
}

/// Grain parameters must survive JSON roundtrip with exact floating-point
/// preservation — the GPU shader reads these values directly.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_grain_parameters_json_roundtrip() {
    let recipe = FilmRecipe {
        grain_amount: 0.73,
        grain_roughness: 0.42,
        grain_color_correlation: 0.88,
        ..Default::default()
    };

    let json = recipe.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");

    assert_eq!(restored.grain_amount, 0.73);
    assert_eq!(restored.grain_roughness, 0.42);
    assert_eq!(restored.grain_color_correlation, 0.88);
}

/// Extreme grain parameter values (0.0 and very high) must roundtrip
/// cleanly through serialization without clamping or loss.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_extreme_grain_values_roundtrip() {
    let recipe = FilmRecipe {
        grain_amount: 100.0,
        grain_roughness: 0.0,
        grain_color_correlation: 0.0,
        ..Default::default()
    };

    let json = recipe.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");

    assert_eq!(restored.grain_amount, 100.0);
    assert_eq!(restored.grain_roughness, 0.0);
    assert_eq!(restored.grain_color_correlation, 0.0);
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
        grain_amount: 0.0,
        grain_roughness: 0.0,
        ..Default::default()
    };
    let heavy_grain = FilmRecipe {
        grain_amount: 1.0,
        grain_roughness: 1.0,
        ..Default::default()
    };

    let json_no = no_grain.to_json().expect("serialize no_grain");
    let json_heavy = heavy_grain.to_json().expect("serialize heavy_grain");

    assert_ne!(
        json_no, json_heavy,
        "different grain parameters must produce different JSON output"
    );
}
