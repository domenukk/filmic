use std::sync::Arc;

use super::*;
use crate::{
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS},
    cpu_reference::cpu_grade_rgb_reference,
    gpu_compute_pipeline::FilmicComputePipeline,
    presets::{FilmStockId, preset_for_stock},
    scopes::{SyntheticScenePreset, generate_synthetic_rgb_frame},
};

/// Test frame width on the `ColorChecker` synthetic bench.
const BENCH_W: u32 = 48;
/// Test frame height on the `ColorChecker` synthetic bench.
const BENCH_H: u32 = 32;
/// Nominal ISO for the synthetic `ColorChecker` scene.
const BENCH_ISO: u32 = 400;
/// Nominal shutter speed (seconds) for the synthetic `ColorChecker` scene.
const BENCH_SHUTTER_S: f32 = 1.0 / 125.0;
/// Optimal focus distance (meters) for the synthetic `ColorChecker` scene.
const BENCH_FOCUS_M: f32 = 1.2;

fn color_checker_frame() -> Vec<u8> {
    generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        BENCH_W,
        BENCH_H,
        BENCH_ISO,
        BENCH_SHUTTER_S,
        BENCH_FOCUS_M,
        0.0,
    )
}

#[expect(
    clippy::cast_precision_loss,
    reason = "small test frame pixel counts fit losslessly in f32"
)]
fn luma_stats(rgb: &[u8]) -> (f32, f32, f32) {
    let mut min_l = f32::INFINITY;
    let mut max_l = f32::NEG_INFINITY;
    let mut sum_l = 0.0_f32;
    let mut count = 0usize;
    for px in rgb.as_chunks::<RGB_CHANNELS>().0 {
        let l = (LUMA_R * f32::from(px[0]) + LUMA_G * f32::from(px[1]) + LUMA_B * f32::from(px[2]))
            / 255.0;
        min_l = min_l.min(l);
        max_l = max_l.max(l);
        sum_l += l;
        count += 1;
    }
    let mean_l = sum_l / (count.max(1) as f32);
    (min_l, mean_l, max_l - min_l)
}

#[test]
fn same_roll_and_seed_produce_bit_identical_recipe_and_pixels_while_different_seeds_differ() {
    let base = preset_for_stock(FilmStockId::NostalgicSun).recipe;
    let char_a1 = RollCharacter {
        batch_seed: 0xCAFE_F00D_1234_5678,
        expiry: FilmExpiry::Expired5y,
        push_pull: PushPull::Push1,
        authentic_leader: false,
    };
    let char_a2 = char_a1;
    let char_b = RollCharacter {
        batch_seed: 0xDEAD_BEEF_8765_4321,
        ..char_a1
    };

    let recipe_a1 = apply_roll_character(&base, &char_a1, 2);
    let recipe_a2 = apply_roll_character(&base, &char_a2, 2);
    let recipe_b = apply_roll_character(&base, &char_b, 2);
    assert_eq!(recipe_a1, recipe_a2);
    assert_ne!(recipe_a1, recipe_b);

    let frame = color_checker_frame();
    let graded_a1 = cpu_grade_rgb_reference(
        &frame,
        BENCH_W,
        BENCH_H,
        &recipe_a1,
        Some(FilmStockId::NostalgicSun),
    );
    let graded_a2 = cpu_grade_rgb_reference(
        &frame,
        BENCH_W,
        BENCH_H,
        &recipe_a2,
        Some(FilmStockId::NostalgicSun),
    );
    let graded_b = cpu_grade_rgb_reference(
        &frame,
        BENCH_W,
        BENCH_H,
        &recipe_b,
        Some(FilmStockId::NostalgicSun),
    );
    assert_eq!(graded_a1, graded_a2);
    assert_ne!(graded_a1, graded_b);
}

#[test]
fn film_expiry_and_push_pull_produce_monotonic_shifts_on_color_checker() {
    let base = preset_for_stock(FilmStockId::Golden200).recipe;
    let frame = color_checker_frame();

    // Expiry progression: Fresh -> Expired5y -> Expired15y -> Expired30y
    // Shadow lift increases monotonically and contrast decreases monotonically.
    let mut prev_shadow_lift = -1.0_f32;
    let mut prev_contrast = f32::INFINITY;
    let mut prev_min_luma = -1.0_f32;
    for expiry in FilmExpiry::ALL {
        let character = RollCharacter {
            batch_seed: 42,
            expiry,
            push_pull: PushPull::BoxSpeed,
            authentic_leader: false,
        };
        let mut recipe = apply_roll_character(&base, &character, 3);
        recipe.grain_amount = 0.0; // isolate tonal shift from stochastic grain
        assert!(
            recipe.shadow_lift > prev_shadow_lift,
            "{expiry:?}: shadow_lift {} not > {prev_shadow_lift}",
            recipe.shadow_lift
        );
        assert!(
            recipe.contrast < prev_contrast,
            "{expiry:?}: contrast {} not < {prev_contrast}",
            recipe.contrast
        );
        prev_shadow_lift = recipe.shadow_lift;
        prev_contrast = recipe.contrast;

        let graded = cpu_grade_rgb_reference(
            &frame,
            BENCH_W,
            BENCH_H,
            &recipe,
            Some(FilmStockId::Golden200),
        );
        let (min_luma, _, _) = luma_stats(&graded);
        assert!(
            min_luma >= prev_min_luma,
            "{expiry:?}: min_luma {min_luma} < {prev_min_luma}"
        );
        prev_min_luma = min_luma;
    }

    // Push/Pull progression: Pull1 -> BoxSpeed -> Push1 -> Push2
    // Exposure compensation, contrast, grain_amount, and mean developed luma increase monotonically.
    let mut prev_ev = f32::NEG_INFINITY;
    let mut prev_pp_contrast = f32::NEG_INFINITY;
    let mut prev_grain = f32::NEG_INFINITY;
    let mut prev_mean_luma = f32::NEG_INFINITY;
    for push_pull in PushPull::ALL {
        let character = RollCharacter {
            batch_seed: 99,
            expiry: FilmExpiry::Fresh,
            push_pull,
            authentic_leader: false,
        };
        let recipe = apply_roll_character(&base, &character, 3);
        assert!(recipe.exposure_compensation > prev_ev);
        assert!(recipe.contrast > prev_pp_contrast);
        assert!(recipe.grain_amount > prev_grain);
        prev_ev = recipe.exposure_compensation;
        prev_pp_contrast = recipe.contrast;
        prev_grain = recipe.grain_amount;

        let graded = cpu_grade_rgb_reference(
            &frame,
            BENCH_W,
            BENCH_H,
            &recipe,
            Some(FilmStockId::Golden200),
        );
        let (_, mean_luma, _) = luma_stats(&graded);
        assert!(
            mean_luma > prev_mean_luma,
            "{push_pull:?}: mean_luma {mean_luma} not > {prev_mean_luma}"
        );
        prev_mean_luma = mean_luma;
    }
}

#[test]
fn authentic_leader_fogs_frame_1_only() {
    let base = preset_for_stock(FilmStockId::Standard).recipe;
    let with_leader = RollCharacter {
        batch_seed: 777,
        expiry: FilmExpiry::Fresh,
        push_pull: PushPull::BoxSpeed,
        authentic_leader: true,
    };
    let without_leader = RollCharacter {
        authentic_leader: false,
        ..with_leader
    };

    let f1_leader = apply_roll_character(&base, &with_leader, 1);
    let f2_leader = apply_roll_character(&base, &with_leader, 2);
    let f1_no_leader = apply_roll_character(&base, &without_leader, 1);

    assert!(f1_leader.light_leak_intensity >= LEADER_LIGHT_LEAK_BASE_BOOST);
    assert!((f2_leader.light_leak_intensity - base.light_leak_intensity).abs() < f32::EPSILON);
    assert_eq!(f2_leader, f1_no_leader);
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn cpu_and_gpu_pipeline_parity_on_roll_character_recipe() {
    let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
        return;
    };
    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(ctx);
    let pipeline =
        FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new should succeed");

    let mut base = FilmRecipe {
        is_raw: 0,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };
    base.sanitize();
    let character = RollCharacter {
        batch_seed: 2026,
        expiry: FilmExpiry::Expired15y,
        push_pull: PushPull::Push1,
        authentic_leader: true,
    };
    let mut rolled = apply_roll_character(&base, &character, 1);
    // Zero stochastic grain (which uses Box-Muller on GPU vs integer hash on CPU) to verify
    // deterministic tonal/color/split-tone/light-leak parity between CPU and GPU.
    rolled.grain_amount = 0.0;
    rolled.is_raw = 0;

    let frame = color_checker_frame();
    let cpu_out = cpu_grade_rgb_reference(&frame, BENCH_W, BENCH_H, &rolled, None);
    let gpu_out = pipeline
        .process_rgb(&frame, BENCH_W, BENCH_H, &rolled, None)
        .expect("GPU process_rgb should succeed");
    assert_eq!(cpu_out.len(), gpu_out.len());

    let mut total_abs_diff = 0u64;
    for (&c, &g) in cpu_out.iter().zip(gpu_out.iter()) {
        total_abs_diff += u64::from(c.abs_diff(g));
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "test buffer length and byte diff sum fit losslessly in f32"
    )]
    let mean_abs_diff = (total_abs_diff as f32) / (cpu_out.len() as f32);
    assert!(
        mean_abs_diff < 2.5,
        "CPU vs GPU mean absolute byte difference {mean_abs_diff} exceeds parity threshold"
    );
}
