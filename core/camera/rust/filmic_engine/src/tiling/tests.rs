use super::*;
use crate::{
    constants::{
        DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE, DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE,
        MOBILE_MAX_STORAGE_BUFFER_BINDING_SIZE,
    },
    gpu_compute_kernels::{
        BLUR_HALO_RADIUS, DEMOSAIC_HALO_RADIUS, DENOISE_HALO_RADIUS, GRADE_HALO_RADIUS,
    },
    presets::{FilmStockId, get_preset_lut_33},
    scopes::{
        SyntheticScenePreset, generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
    },
};

const FRAME_48MP_W: u32 = 8000;
const FRAME_48MP_H: u32 = 6000;
const FRAME_50MP_W: u32 = 8160;
const FRAME_50MP_H: u32 = 6144;
const EXPECTED_DESKTOP_50MP_TILE_SIDE: u32 = 2880;
const EXPECTED_DESKTOP_50MP_MAX_TILES: usize = 9;
const FORCED_TILE_SIDE: u32 = 64;
const FORCED_BINDING_LIMIT: u64 =
    (FORCED_TILE_SIDE as u64) * (FORCED_TILE_SIDE as u64) * RGBA_F32_BYTES_PER_PIXEL;
const PARITY_TEST_W: u32 = 128;
const PARITY_TEST_H: u32 = 96;
const MAX_ALLOWED_LSB_DIFF: u8 = 1;

#[test]
fn test_halo_constants_and_48mp_tile_plan_invariants() {
    assert_eq!(DEMOSAIC_HALO_RADIUS, 2);
    assert_eq!(DENOISE_HALO_RADIUS, 4);
    assert_eq!(BLUR_HALO_RADIUS, 4);
    assert_eq!(GRADE_HALO_RADIUS, 3);
    assert_eq!(TOTAL_PIPELINE_HALO_RADIUS, 13);
    assert!(requires_tiling(
        FRAME_48MP_W,
        FRAME_48MP_H,
        DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE
    ));

    let plan = plan_tiles_from_binding_limit(
        FRAME_48MP_W,
        FRAME_48MP_H,
        DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
        TOTAL_PIPELINE_HALO_RADIUS,
    );
    assert_eq!(plan.frame_width, FRAME_48MP_W);
    assert_eq!(plan.frame_height, FRAME_48MP_H);
    assert_eq!(plan.halo_radius, 14);
    assert_eq!(plan.max_tile_side % TILE_WORKGROUP_ALIGNMENT, 0);
    assert!(plan.tiles.len() > 1);

    let mut total_interior_pixels = 0u64;
    for tile in &plan.tiles {
        assert_eq!(tile.interior_x % 2, 0, "interior_x must be even");
        assert_eq!(tile.interior_y % 2, 0, "interior_y must be even");
        assert_eq!(
            tile.padded_x % 2,
            0,
            "padded_x must be even for RGGB CFA parity"
        );
        assert_eq!(
            tile.padded_y % 2,
            0,
            "padded_y must be even for RGGB CFA parity"
        );
        assert!(tile.padded_w <= plan.max_tile_side);
        assert!(tile.padded_h <= plan.max_tile_side);
        assert!(
            tile.rgba_f32_buffer_bytes() <= DEFAULT_MAX_STORAGE_BUFFER_BINDING_SIZE,
            "tile buffer {} exceeds 128 MiB",
            tile.rgba_f32_buffer_bytes()
        );
        total_interior_pixels += u64::from(tile.interior_w) * u64::from(tile.interior_h);
    }
    assert_eq!(
        total_interior_pixels,
        u64::from(FRAME_48MP_W) * u64::from(FRAME_48MP_H)
    );
}

#[test]
fn test_50mp_desktop_256mib_pyramid_and_warp_plan_uses_2880_tiles() {
    let pyramid_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        clarity: 0.35,
        halation_amount: 0.25,
        local_tonemap_strength: 0.3,
        ..FilmRecipe::default()
    };
    let warp_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        lens_distortion_amount: -0.06,
        chromatic_aberration_amount: 0.02,
        ..FilmRecipe::default()
    };

    for (label, recipe) in [("pyramid", &pyramid_recipe), ("warp", &warp_recipe)] {
        let plan = plan_tiles_for_recipe(
            FRAME_50MP_W,
            FRAME_50MP_H,
            DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE,
            recipe,
        );
        assert_eq!(
            plan.max_tile_side, EXPECTED_DESKTOP_50MP_TILE_SIDE,
            "{label}: 256 MiB halved to 128 MiB must yield 2880x2880 max tile side"
        );
        assert!(
            plan.tiles.len() <= EXPECTED_DESKTOP_50MP_MAX_TILES,
            "{label}: expected <= {EXPECTED_DESKTOP_50MP_MAX_TILES} tiles on 50 MP at 256 MiB, got {}",
            plan.tiles.len()
        );
        let halved_limit = DESKTOP_MAX_STORAGE_BUFFER_BINDING_SIZE / 2;
        let mut total_interior = 0_u64;
        for tile in &plan.tiles {
            assert_eq!(tile.padded_x % 2, 0, "{label}: padded_x must be even");
            assert_eq!(tile.padded_y % 2, 0, "{label}: padded_y must be even");
            assert!(tile.padded_w <= plan.max_tile_side);
            assert!(tile.padded_h <= plan.max_tile_side);
            assert!(
                tile.rgba_f32_buffer_bytes() <= halved_limit,
                "{label}: tile RGBA32F buffer {} exceeds halved 128 MiB budget",
                tile.rgba_f32_buffer_bytes()
            );
            total_interior += u64::from(tile.interior_w) * u64::from(tile.interior_h);
        }
        assert_eq!(
            total_interior,
            u64::from(FRAME_50MP_W) * u64::from(FRAME_50MP_H)
        );
    }
}

#[test]
fn test_50mp_mobile_64mib_cap_is_strictly_enforced() {
    let plain_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        ..FilmRecipe::default()
    };
    let pyramid_warp_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        clarity: 0.3,
        halation_amount: 0.25,
        lens_distortion_amount: 0.05,
        ..FilmRecipe::default()
    };

    for (label, recipe) in [
        ("plain", &plain_recipe),
        ("pyramid+warp", &pyramid_warp_recipe),
    ] {
        let plan = plan_tiles_for_recipe(
            FRAME_50MP_W,
            FRAME_50MP_H,
            MOBILE_MAX_STORAGE_BUFFER_BINDING_SIZE,
            recipe,
        );
        assert!(plan.tiles.len() > EXPECTED_DESKTOP_50MP_MAX_TILES);
        let mut total_interior = 0_u64;
        for tile in &plan.tiles {
            assert!(
                tile.rgba_f32_buffer_bytes() <= MOBILE_MAX_STORAGE_BUFFER_BINDING_SIZE,
                "{label}: mobile tile buffer {} exceeds 64 MiB cap",
                tile.rgba_f32_buffer_bytes()
            );
            total_interior += u64::from(tile.interior_w) * u64::from(tile.interior_h);
        }
        assert_eq!(
            total_interior,
            u64::from(FRAME_50MP_W) * u64::from(FRAME_50MP_H)
        );
    }
}

const PARITY_TEST_ISO: u32 = 400;
const PARITY_TEST_SHUTTER_S: f32 = 1.0 / 125.0;
const PARITY_TEST_FOCUS_M: f32 = 1.2;
const EXPECTED_MIN_TILES_128X96: usize = 12;

#[cfg(not(target_arch = "wasm32"))]
fn assert_tiled_rgb_parity(pipeline: &FilmicComputePipeline, lut_33: &[f32]) {
    let rgb_in = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        PARITY_TEST_W,
        PARITY_TEST_H,
        PARITY_TEST_ISO,
        PARITY_TEST_SHUTTER_S,
        PARITY_TEST_FOCUS_M,
        0.0,
    );
    let rgb_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        contrast: 1.15,
        saturation: 1.1,
        clarity: 0.35,
        sharpening: 0.4,
        halation_amount: 0.3,
        vignette_amount: 0.4,
        grain_amount: 0.25,
        denoise_luma: 0.25,
        denoise_chroma: 0.25,
        ..FilmRecipe::default()
    };
    let untiled_rgb = pipeline
        .process_rgb(
            &rgb_in,
            PARITY_TEST_W,
            PARITY_TEST_H,
            &rgb_recipe,
            Some(lut_33),
        )
        .expect("untiled process_rgb should succeed");
    let tiled_rgb = pipeline
        .grade_rgba_tiled(
            &rgb_in,
            PARITY_TEST_W,
            PARITY_TEST_H,
            &rgb_recipe,
            Some(lut_33),
            FORCED_BINDING_LIMIT,
        )
        .expect("grade_rgba_tiled should succeed");
    assert_eq!(untiled_rgb.len(), tiled_rgb.len());
    let max_rgb_diff = untiled_rgb
        .iter()
        .zip(tiled_rgb.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_rgb_diff <= MAX_ALLOWED_LSB_DIFF,
        "grade_rgba_tiled max diff {max_rgb_diff} exceeds {MAX_ALLOWED_LSB_DIFF} LSB"
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn assert_tiled_raw_parity(pipeline: &FilmicComputePipeline, lut_33: &[f32]) {
    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::ColorCheckerStudio,
        PARITY_TEST_W,
        PARITY_TEST_H,
        PARITY_TEST_ISO,
        PARITY_TEST_SHUTTER_S,
        PARITY_TEST_FOCUS_M,
        0.0,
    );
    let raw_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        denoise_luma: 0.35,
        denoise_chroma: 0.2,
        clarity: 0.3,
        sharpening: 0.35,
        halation_amount: 0.25,
        local_tonemap_strength: 0.3,
        vignette_amount: 0.35,
        grain_amount: 0.2,
        chromatic_aberration_amount: 0.02,
        ..FilmRecipe::default()
    };
    let untiled_raw = pipeline
        .process(
            &raw_16,
            PARITY_TEST_W,
            PARITY_TEST_H,
            &raw_recipe,
            Some(lut_33),
        )
        .expect("untiled process should succeed");
    let tiled_raw = pipeline
        .develop_raw_tiled(
            &raw_16,
            PARITY_TEST_W,
            PARITY_TEST_H,
            &raw_recipe,
            Some(lut_33),
            FORCED_BINDING_LIMIT,
        )
        .expect("develop_raw_tiled should succeed");
    assert_eq!(untiled_raw.len(), tiled_raw.len());
    let max_raw_diff = untiled_raw
        .iter()
        .zip(tiled_raw.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_raw_diff <= MAX_ALLOWED_LSB_DIFF,
        "develop_raw_tiled max diff {max_raw_diff} exceeds {MAX_ALLOWED_LSB_DIFF} LSB"
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn assert_tiled_bayer_dual_and_float_parity(pipeline: &FilmicComputePipeline, lut_33: &[f32]) {
    let raw_16 = generate_synthetic_bayer_16bit_le(
        SyntheticScenePreset::ColorCheckerStudio,
        PARITY_TEST_W,
        PARITY_TEST_H,
        PARITY_TEST_ISO,
        PARITY_TEST_SHUTTER_S,
        PARITY_TEST_FOCUS_M,
        0.0,
    );
    let rgb_recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        denoise_luma: 0.25,
        denoise_chroma: 0.2,
        clarity: 0.3,
        sharpening: 0.35,
        halation_amount: 0.25,
        vignette_amount: 0.35,
        grain_amount: 0.2,
        ..FilmRecipe::default()
    };
    let (untiled_graded, untiled_ungraded) = pipeline
        .process_bayer_graded_and_ungraded(
            &raw_16,
            PARITY_TEST_W,
            PARITY_TEST_H,
            &rgb_recipe,
            Some(lut_33),
        )
        .expect("untiled process_bayer_graded_and_ungraded should succeed");
    let (tiled_graded, tiled_ungraded) = pipeline
        .develop_raw_tiled_graded_and_ungraded(
            &raw_16,
            PARITY_TEST_W,
            PARITY_TEST_H,
            &rgb_recipe,
            Some(lut_33),
            FORCED_BINDING_LIMIT,
        )
        .expect("develop_raw_tiled_graded_and_ungraded should succeed");
    let max_graded_diff = untiled_graded
        .iter()
        .zip(tiled_graded.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    let max_ungraded_diff = untiled_ungraded
        .iter()
        .zip(tiled_ungraded.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_graded_diff <= MAX_ALLOWED_LSB_DIFF && max_ungraded_diff <= MAX_ALLOWED_LSB_DIFF,
        "dual tiled Bayer max diff graded={max_graded_diff}, ungraded={max_ungraded_diff}"
    );

    let float_plane = pipeline
        .demosaic_bayer_f32_tiled(
            &raw_16,
            PARITY_TEST_W,
            PARITY_TEST_H,
            &rgb_recipe,
            FORCED_BINDING_LIMIT,
        )
        .expect("demosaic_bayer_f32_tiled should succeed");
    let untiled_float = pipeline
        .process_float_plane(
            &float_plane,
            PARITY_TEST_W,
            PARITY_TEST_H,
            &rgb_recipe,
            Some(lut_33),
        )
        .expect("untiled process_float_plane should succeed");
    let tiled_float = pipeline
        .grade_float_plane_tiled_with_noise(
            &float_plane,
            (PARITY_TEST_W, PARITY_TEST_H),
            &rgb_recipe,
            Some(lut_33),
            None,
            FORCED_BINDING_LIMIT,
        )
        .expect("grade_float_plane_tiled_with_noise should succeed");
    let max_float_diff = untiled_float
        .iter()
        .zip(tiled_float.iter())
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_float_diff <= MAX_ALLOWED_LSB_DIFF,
        "grade_float_plane_tiled_with_noise max diff {max_float_diff} exceeds {MAX_ALLOWED_LSB_DIFF} LSB"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_tiled_gpu_parity_matches_untiled_within_one_lsb() {
    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };

    let plan = plan_tiles_from_binding_limit(
        PARITY_TEST_W,
        PARITY_TEST_H,
        FORCED_BINDING_LIMIT,
        TOTAL_PIPELINE_HALO_RADIUS,
    );
    assert_eq!(plan.max_tile_side, FORCED_TILE_SIDE);
    assert!(
        plan.tiles.len() >= EXPECTED_MIN_TILES_128X96,
        "128x96 must split into multiple 64x64 tiles"
    );

    let lut_33 = get_preset_lut_33(FilmStockId::Chrome64).expect("Chrome64 should have 33^3 LUT");

    assert_tiled_rgb_parity(&pipeline, &lut_33);
    assert_tiled_raw_parity(&pipeline, &lut_33);
    assert_tiled_bayer_dual_and_float_parity(&pipeline, &lut_33);
}
