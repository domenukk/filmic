//! Spatial, monitoring overlay, neutral-idempotency, and master composite production recipe tests.

use std::sync::PoisonError;

use filmic_engine::{
    FilmRecipe,
    color_science::toning::DarkroomToner,
    cpu_reference::{apply_preview_overlays_in_place, cpu_grade_rgb_reference},
    gpu_compute_pipeline::FilmicComputePipeline,
    optics::{AnamorphicCoating, FramingAspectRatio, FramingMaskOpacity},
    recipe::MonoContrastFilter,
};

use super::{
    GPU_TEST_LOCK, TEST_H, TEST_W, assert_recipe_delta, assert_valid_and_distinct,
    get_shared_gpu_pipeline, make_base_recipe, make_test_frame,
};

// =========================================================================
// 3. SPATIAL & TEXTURE EFFECTS
// =========================================================================

fn assert_ltm_halation_and_grain_effects(
    frame: &[u8],
    gpu: &FilmicComputePipeline,
    base_recipe: &FilmRecipe,
    base_gpu: &[u8],
    base_scalar: &[u8],
) {
    // 5. Retinex Local Tone Mapping
    let mut r_ltm = base_recipe.clone();
    r_ltm.local_tonemap_strength = 0.75;
    assert_recipe_delta(
        "local_tonemap",
        frame,
        gpu,
        &r_ltm,
        base_gpu,
        base_scalar,
        1.5,
    );

    // 6. Red Halation Bloom
    let mut r_halo = base_recipe.clone();
    r_halo.halation_amount = 0.85;
    assert_recipe_delta("halation", frame, gpu, &r_halo, base_gpu, base_scalar, 0.5);

    // 7. Silver-Halide Film Grain (monochrome & color correlation)
    let mut r_grain = base_recipe.clone();
    r_grain.grain_amount = 0.75;
    r_grain.grain_roughness = 1.30;
    r_grain.grain_color_correlation = 0.25;
    assert_recipe_delta(
        "film_grain",
        frame,
        gpu,
        &r_grain,
        base_gpu,
        base_scalar,
        1.0,
    );
}

#[test]
fn test_spatial_and_texture_effects() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let gpu = get_shared_gpu_pipeline().expect("GPU pipeline must initialize");
    let base_recipe = make_base_recipe();
    let base_gpu = gpu
        .process_rgb(&frame, TEST_W, TEST_H, &base_recipe, None)
        .expect("base GPU grade");
    let base_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &base_recipe, None);

    // 1. Positive Clarity (acutance boost)
    let mut r_pos_clarity = base_recipe.clone();
    r_pos_clarity.clarity = 0.85;
    assert_recipe_delta(
        "clarity_positive",
        &frame,
        &gpu,
        &r_pos_clarity,
        &base_gpu,
        &base_scalar,
        0.5,
    );

    // 2. Negative Clarity (soft diffusion)
    let mut r_neg_clarity = base_recipe.clone();
    r_neg_clarity.clarity = -0.85;
    assert_recipe_delta(
        "clarity_negative",
        &frame,
        &gpu,
        &r_neg_clarity,
        &base_gpu,
        &base_scalar,
        0.5,
    );

    // 3. CAS Sharpening
    let mut r_sharp = base_recipe.clone();
    r_sharp.sharpening = 0.85;
    assert_recipe_delta(
        "cas_sharpening",
        &frame,
        &gpu,
        &r_sharp,
        &base_gpu,
        &base_scalar,
        0.5,
    );

    // 4. Bilateral Denoise (Luma & Chroma)
    let mut r_denoise = base_recipe.clone();
    r_denoise.denoise_luma = 0.70;
    r_denoise.denoise_chroma = 0.70;
    assert_recipe_delta(
        "denoise",
        &frame,
        &gpu,
        &r_denoise,
        &base_gpu,
        &base_scalar,
        0.5,
    );

    assert_ltm_halation_and_grain_effects(&frame, &gpu, &base_recipe, &base_gpu, &base_scalar);
}

// =========================================================================
// 4. MONITORING AIDS & OVERLAYS
// =========================================================================

#[test]
fn test_monitoring_aids_and_overlays() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let base_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        ..Default::default()
    };
    let base_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &base_recipe, None);

    // 1. Sobel Focus Peaking (Red, Green, Blue, Amber)
    for color_id in 0..=3 {
        let mut r = base_recipe.clone();
        r.peaking_sensitivity = 0.90;
        r.peaking_color = filmic_engine::recipe::FocusPeakingColor::from_code(color_id);
        let mut graded = base_scalar.clone();
        apply_preview_overlays_in_place(&mut graded, TEST_W, TEST_H, &r);
        let name = format!("focus_peaking_{color_id}");
        assert_valid_and_distinct(&name, &graded, &base_scalar, 0.5);
    }

    // 2. IRE Highlight Zebra Stripes
    let mut bright_frame = base_scalar.clone();
    for y in 10..25 {
        for x in 10..25 {
            let idx = (y * TEST_W as usize + x) * 3;
            bright_frame[idx] = 255;
            bright_frame[idx + 1] = 255;
            bright_frame[idx + 2] = 255;
        }
    }
    let baseline = bright_frame.clone();
    let mut r_zebra = base_recipe.clone();
    r_zebra.overlays.zebra_stripes_enabled = true;
    apply_preview_overlays_in_place(&mut bright_frame, TEST_W, TEST_H, &r_zebra);
    assert_valid_and_distinct("zebra_stripes", &bright_frame, &baseline, 0.5);

    // 3. Arri False Color IRE Map
    let mut r_fc = base_recipe.clone();
    r_fc.overlays.false_color_enabled = true;
    let mut graded_fc = base_scalar.clone();
    apply_preview_overlays_in_place(&mut graded_fc, TEST_W, TEST_H, &r_fc);
    assert_valid_and_distinct("false_color", &graded_fc, &base_scalar, 10.0);

    // 4. Broadcast Scopes & Waveform (zero bottom-strip pixel burn-in; real 2D scopes populated)
    let mut r_wf = base_recipe;
    r_wf.overlays.waveform_enabled = true;
    let mut graded_wf = base_scalar.clone();
    apply_preview_overlays_in_place(&mut graded_wf, TEST_W, TEST_H, &r_wf);
    assert_eq!(graded_wf, base_scalar);
    let scopes = filmic_engine::scopes::calculate_scopes_from_rgb(&graded_wf, TEST_W, TEST_H)
        .expect("calculate_scopes_from_rgb");
    assert_ne!(scopes.waveform_columns.len(), 0);
    assert_eq!(scopes.vectorscope_bins.len(), 64 * 64);
    assert_eq!(scopes.rgb_parade_bins.len(), 3 * 64 * 64);
}

// =========================================================================
// 5. NEUTRAL EARLY-OUTS & IDEMPOTENCY
// =========================================================================

#[test]
fn test_neutral_early_outs_are_idempotent() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let gpu = get_shared_gpu_pipeline().expect("GPU pipeline must initialize");

    let default_recipe = make_base_recipe();
    let default_gpu = gpu
        .process_rgb(&frame, TEST_W, TEST_H, &default_recipe, None)
        .expect("default GPU grade");
    let default_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &default_recipe, None);

    let neutral_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_awb: false,
        smart_exposure: false,
        lens_distortion_amount: 0.0,
        lens_distortion_k2: 0.0,
        lens_shading_r: 0.0,
        lens_shading_g: 0.0,
        lens_shading_b: 0.0,
        curves_toe_r: 0.0,
        curves_shoulder_r: 0.0,
        curves_toe_g: 0.0,
        curves_shoulder_g: 0.0,
        curves_toe_b: 0.0,
        curves_shoulder_b: 0.0,
        hsl_sat_reds: 0.0,
        hsl_sat_oranges: 0.0,
        hsl_sat_yellows: 0.0,
        hsl_sat_greens: 0.0,
        hsl_sat_cyans: 0.0,
        hsl_sat_blues: 0.0,
        hsl_sat_purples: 0.0,
        hsl_sat_magentas: 0.0,
        hsl_lum_reds: 0.0,
        hsl_lum_oranges: 0.0,
        hsl_lum_yellows: 0.0,
        hsl_lum_greens: 0.0,
        hsl_lum_cyans: 0.0,
        hsl_lum_blues: 0.0,
        hsl_lum_purples: 0.0,
        hsl_lum_magentas: 0.0,
        split_shadow_saturation: 0.0,
        split_highlight_saturation: 0.0,
        toner_intensity: 0.0,
        bleach_bypass_intensity: 0.0,
        solarization_intensity: 0.0,
        infrared_intensity: 0.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        light_leak_intensity: 0.0,
        spectral_dispersion_amount: 0.0,
        flare_anamorphic_streak: 0.0,
        flare_ghost_intensity: 0.0,
        aperture_blades: filmic_engine::optics::ApertureBladeCount::Circular,
        framing_mask: FramingAspectRatio::OpenGate,
        clarity: 0.0,
        sharpening: 0.0,
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        local_tonemap_strength: 0.0,
        halation_amount: 0.0,
        ..Default::default()
    };

    let neutral_gpu = gpu
        .process_rgb(&frame, TEST_W, TEST_H, &neutral_recipe, None)
        .expect("neutral GPU grade");
    let neutral_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &neutral_recipe, None);

    assert_eq!(
        default_gpu, neutral_gpu,
        "GPU pipeline with neutral parameters must match default recipe exactly"
    );
    assert_eq!(
        default_scalar, neutral_scalar,
        "CPU reference with neutral parameters must match default recipe exactly"
    );
}

// =========================================================================
// 6. MASTER COMPOSITE PRODUCTION RECIPES
// =========================================================================

#[test]
fn test_complex_multi_effect_production_recipes() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let gpu = get_shared_gpu_pipeline().expect("GPU pipeline must initialize");

    // Recipe A: Cinematic 1970s Anamorphic Warm Vintage
    let vintage_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        temperature: 6200.0,
        tint: 12.0,
        exposure_compensation: 0.25,
        contrast: 1.25,
        shadow_lift: 0.15,
        saturation: 1.15,
        desqueeze_ratio: filmic_engine::optics::AnamorphicDesqueeze::Desqueeze1_50x,
        lens_distortion_amount: 0.12,
        chromatic_aberration_amount: 0.25,
        spectral_dispersion_amount: 0.30,
        flare_anamorphic_streak: 0.45,
        flare_streak_tint: AnamorphicCoating::VintageAmber,
        aperture_blades: filmic_engine::optics::ApertureBladeCount::Seven,
        vignette_amount: 0.35,
        light_leak_intensity: 0.20,
        halation_amount: 0.40,
        grain_amount: 0.35,
        grain_roughness: 1.15,
        split_shadow_hue: 215.0,
        split_shadow_saturation: 0.30,
        split_highlight_hue: 45.0,
        split_highlight_saturation: 0.25,
        darkroom_toner: DarkroomToner::Sepia,
        toner_intensity: 0.20,
        framing_mask: FramingAspectRatio::Ratio2_39x1,
        framing_mask_mode: FramingMaskOpacity::Solid100,
        ..Default::default()
    };
    assert_recipe_delta(
        "vintage",
        &frame,
        &gpu,
        &vintage_recipe,
        &frame,
        &frame,
        5.0,
    );

    // Recipe B: Cyberpunk Sci-Fi Cold Anamorphic
    let scifi_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        temperature: 4200.0,
        tint: -15.0,
        exposure_compensation: -0.30,
        contrast: 1.40,
        saturation: 1.30,
        desqueeze_ratio: filmic_engine::optics::AnamorphicDesqueeze::Desqueeze2_00x,
        chromatic_aberration_amount: 0.40,
        flare_anamorphic_streak: 0.65,
        flare_streak_tint: AnamorphicCoating::MagentaSciFi,
        flare_ghost_intensity: 0.35,
        aperture_blades: filmic_engine::optics::ApertureBladeCount::Nine,
        clarity: 0.45,
        sharpening: 0.60,
        split_shadow_hue: 240.0,
        split_shadow_saturation: 0.45,
        split_highlight_hue: 180.0,
        split_highlight_saturation: 0.35,
        framing_mask: FramingAspectRatio::Ratio2_39x1,
        framing_mask_mode: FramingMaskOpacity::Solid100,
        ..Default::default()
    };
    assert_recipe_delta("scifi", &frame, &gpu, &scifi_recipe, &frame, &frame, 5.0);

    // Recipe C: Silver-Gelatin Fine Art Monochrome
    let mono_recipe = FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        saturation: 0.0,
        mono_contrast_filter: MonoContrastFilter::Red,
        contrast: 1.50,
        curves_midpoint: 0.45,
        hd_gamma: 1.25,
        hd_toe: 0.15,
        hd_shoulder: -0.20,
        sharpening: 0.70,
        grain_amount: 0.50,
        grain_roughness: 1.40,
        grain_color_correlation: 1.0,
        darkroom_toner: DarkroomToner::Selenium,
        toner_intensity: 0.40,
        vignette_amount: 0.40,
        framing_mask: FramingAspectRatio::Ratio1x1,
        framing_mask_mode: FramingMaskOpacity::Solid100,
        ..Default::default()
    };
    assert_recipe_delta("mono", &frame, &gpu, &mono_recipe, &frame, &frame, 5.0);
}
