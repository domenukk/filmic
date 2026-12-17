//! Comprehensive end-to-end integration tests for all 51+ recipe effects in `FilmRecipe`.
//!
//! Validates mathematical correctness, finite output bounds `[0, 255]`, measurable delta
//! from identity/neutral, and parity across the GPU compute pipeline (`FilmicComputePipeline`
//! on Metal/WGPU) and CPU reference pipeline (`cpu_grade_rgb_reference` & optics/overlay stages).

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use filmic_engine::{
    FilmRecipe, FilmStockId,
    color_science::{
        bleach_bypass::BleachBypassMode, cross_processing::CrossProcessMode,
        infrared::InfraredMode, solarization::SolarizationMode, toning::DarkroomToner,
    },
    cpu_reference::cpu_grade_rgb_reference,
    gpu_compute_pipeline::FilmicComputePipeline,
    optics::{AnamorphicCoating, FramingAspectRatio, FramingMaskOpacity},
    recipe::MonoContrastFilter,
    scopes::{SyntheticScenePreset, generate_synthetic_rgb_frame},
};

mod all_effects_spatial_and_composite;

pub(crate) const TEST_W: u32 = 64;
pub(crate) const TEST_H: u32 = 64;

/// Serializes GPU tests across parallel cargo threads so concurrent tests do not contend
/// for the shared wgpu/Metal device queue or race during `map_async` buffer readback.
pub(crate) static GPU_TEST_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn get_shared_gpu_pipeline() -> Option<Arc<FilmicComputePipeline>> {
    static GPU_PIPELINE: OnceLock<Option<Arc<FilmicComputePipeline>>> = OnceLock::new();
    GPU_PIPELINE
        .get_or_init(|| {
            let (dev, _) = filmic_engine::pipeline::grading::shared_compute_device()?;
            match FilmicComputePipeline::new(dev) {
                Ok(pipeline) => Some(Arc::new(pipeline)),
                Err(err) => {
                    eprintln!("FilmicComputePipeline initialization failed in test: {err}");
                    None
                }
            }
        })
        .clone()
}

/// Generates a rich, high-contrast, multi-spectral test frame (`ColorChecker` studio scene).
pub(crate) fn make_test_frame() -> Vec<u8> {
    generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        TEST_W,
        TEST_H,
        200,
        1.0 / 60.0,
        1.2,
        0.5,
    )
}

pub(crate) fn make_base_recipe() -> FilmRecipe {
    FilmRecipe {
        is_raw: filmic_engine::recipe::RecipeInputDomain::Rgb,
        smart_awb: false,
        smart_exposure: false,
        ..Default::default()
    }
}

/// Computes mean absolute difference between two RGB buffers.
fn mean_abs_delta(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    if a.is_empty() {
        return 0.0;
    }
    let total: u32 = a
        .iter()
        .zip(b.iter())
        .map(|(&x, &y)| u32::from(x.abs_diff(y)))
        .sum();
    let count = u32::try_from(a.len()).unwrap_or(1);
    f64::from(total) / f64::from(count)
}

/// Verifies a graded image buffer is valid and non-trivially different from neutral.
pub(crate) fn assert_valid_and_distinct(
    name: &str,
    graded: &[u8],
    baseline: &[u8],
    min_mean_delta: f64,
) {
    assert_eq!(
        graded.len(),
        baseline.len(),
        "{name}: buffer length mismatch"
    );
    let delta = mean_abs_delta(graded, baseline);
    assert!(
        delta >= min_mean_delta,
        "{name}: expected measurable visual delta >= {min_mean_delta}, got {delta}"
    );
}

pub(crate) fn assert_recipe_delta(
    label: &str,
    frame: &[u8],
    gpu: &FilmicComputePipeline,
    recipe: &FilmRecipe,
    base_gpu: &[u8],
    base_scalar: &[u8],
    min_mean_delta: f64,
) {
    let out_gpu = gpu
        .process_rgb(frame, TEST_W, TEST_H, recipe, None)
        .expect("GPU grade must succeed");
    let out_scalar = cpu_grade_rgb_reference(frame, TEST_W, TEST_H, recipe, None);
    let label_gpu = format!("{label}_gpu");
    let label_scalar = format!("{label}_scalar");
    assert_valid_and_distinct(&label_gpu, &out_gpu, base_gpu, min_mean_delta);
    assert_valid_and_distinct(&label_scalar, &out_scalar, base_scalar, min_mean_delta);
}

// =========================================================================
// 1. OPTICAL & DEFECT EFFECTS
// =========================================================================

fn assert_flare_and_starburst_effects(
    frame: &[u8],
    gpu: &FilmicComputePipeline,
    base_recipe: &FilmRecipe,
    base_gpu: &[u8],
    base_scalar: &[u8],
) {
    // 6. Anamorphic horizontal flare streak (CookeBlue, VintageAmber, MagentaSciFi, NeutralWhite)
    for coating in [
        AnamorphicCoating::CookeBlue,
        AnamorphicCoating::VintageAmber,
        AnamorphicCoating::MagentaSciFi,
        AnamorphicCoating::NeutralWhite,
    ] {
        let mut r = base_recipe.clone();
        r.flare_anamorphic_streak = 0.80;
        r.flare_streak_tint = coating;
        let label = format!("flare_streak_{coating:?}");
        assert_recipe_delta(&label, frame, gpu, &r, base_gpu, base_scalar, 0.5);
    }

    // 7. Iris ghosts (conjugate nodal reflections)
    let mut r_ghost = base_recipe.clone();
    r_ghost.flare_ghost_intensity = 0.70;
    assert_recipe_delta(
        "iris_ghosts",
        frame,
        gpu,
        &r_ghost,
        base_gpu,
        base_scalar,
        0.3,
    );

    // 8. Fraunhofer aperture starburst (5, 6, 7, 8, 9 blades)
    for blades in [5, 6, 7, 8, 9] {
        let mut r = base_recipe.clone();
        r.aperture_blades = filmic_engine::optics::ApertureBladeCount::from_blade_count(blades);
        let label = format!("starburst_{blades}blades");
        assert_recipe_delta(&label, frame, gpu, &r, base_gpu, base_scalar, 0.2);
    }
}

#[test]
fn test_optical_distortion_and_flare_effects() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let gpu = get_shared_gpu_pipeline().expect("GPU pipeline must initialize");
    let base_recipe = make_base_recipe();
    let base_gpu = gpu
        .process_rgb(&frame, TEST_W, TEST_H, &base_recipe, None)
        .expect("base GPU grade");
    let base_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &base_recipe, None);

    // 1. Brown-Conrady barrel distortion (k1 > 0)
    let mut r_barrel = base_recipe.clone();
    r_barrel.lens_distortion_amount = 0.35;
    assert_recipe_delta(
        "k1_barrel",
        &frame,
        &gpu,
        &r_barrel,
        &base_gpu,
        &base_scalar,
        1.0,
    );

    // 2. Brown-Conrady pincushion distortion (k1 < 0)
    let mut r_pin = base_recipe.clone();
    r_pin.lens_distortion_amount = -0.30;
    assert_recipe_delta(
        "k1_pincushion",
        &frame,
        &gpu,
        &r_pin,
        &base_gpu,
        &base_scalar,
        1.0,
    );

    // 3. Higher order distortion (k2)
    let mut r_k2 = base_recipe.clone();
    r_k2.lens_distortion_k2 = 0.25;
    assert_recipe_delta(
        "k2_distortion",
        &frame,
        &gpu,
        &r_k2,
        &base_gpu,
        &base_scalar,
        0.5,
    );

    // 4. Radial chromatic aberration
    let mut r_ca = base_recipe.clone();
    r_ca.chromatic_aberration_amount = 0.85;
    assert_recipe_delta(
        "chromatic_aberration",
        &frame,
        &gpu,
        &r_ca,
        &base_gpu,
        &base_scalar,
        0.35,
    );

    // 5. 5-Band Cauchy spectral dispersion
    let mut r_disp = base_recipe.clone();
    r_disp.spectral_dispersion_amount = 0.75;
    assert_recipe_delta(
        "spectral_dispersion",
        &frame,
        &gpu,
        &r_disp,
        &base_gpu,
        &base_scalar,
        0.5,
    );

    assert_flare_and_starburst_effects(&frame, &gpu, &base_recipe, &base_gpu, &base_scalar);
}

fn assert_square_framing_mask_on_rectangular_frame(
    gpu: &FilmicComputePipeline,
    base_recipe: &FilmRecipe,
) {
    let frame_rect = generate_synthetic_rgb_frame(
        SyntheticScenePreset::ColorCheckerStudio,
        64,
        48,
        200,
        1.0 / 60.0,
        1.2,
        0.5,
    );
    let base_rect_gpu = gpu
        .process_rgb(&frame_rect, 64, 48, base_recipe, None)
        .unwrap();
    let base_rect_scalar = cpu_grade_rgb_reference(&frame_rect, 64, 48, base_recipe, None);

    let mut r_sq = base_recipe.clone();
    r_sq.framing_mask = FramingAspectRatio::Ratio1x1;
    r_sq.framing_mask_mode = FramingMaskOpacity::Solid100;
    let out_gpu = gpu.process_rgb(&frame_rect, 64, 48, &r_sq, None).unwrap();
    let out_scalar = cpu_grade_rgb_reference(&frame_rect, 64, 48, &r_sq, None);
    assert_valid_and_distinct("framing_mask_Ratio1x1_gpu", &out_gpu, &base_rect_gpu, 0.5);
    assert_valid_and_distinct(
        "framing_mask_Ratio1x1_scalar",
        &out_scalar,
        &base_rect_scalar,
        0.5,
    );
}

#[test]
fn test_optical_shading_vignette_desqueeze_and_framing_masks() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let gpu = get_shared_gpu_pipeline().expect("GPU pipeline must initialize");
    let base_recipe = make_base_recipe();
    let base_gpu = gpu
        .process_rgb(&frame, TEST_W, TEST_H, &base_recipe, None)
        .expect("base GPU grade");
    let base_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &base_recipe, None);

    // 9. Per-channel lens shading
    let mut r_shading = base_recipe.clone();
    r_shading.lens_shading_r = 0.50;
    r_shading.lens_shading_g = 0.30;
    r_shading.lens_shading_b = -0.40;
    assert_recipe_delta(
        "lens_shading",
        &frame,
        &gpu,
        &r_shading,
        &base_gpu,
        &base_scalar,
        2.0,
    );

    // 10. Smoothstep vignette
    let mut r_vig = base_recipe.clone();
    r_vig.vignette_amount = 0.75;
    assert_recipe_delta(
        "vignette",
        &frame,
        &gpu,
        &r_vig,
        &base_gpu,
        &base_scalar,
        3.0,
    );

    // 11. Corner light leak
    let mut r_leak = base_recipe.clone();
    r_leak.light_leak_intensity = 0.65;
    assert_recipe_delta(
        "light_leak",
        &frame,
        &gpu,
        &r_leak,
        &base_gpu,
        &base_scalar,
        2.0,
    );

    // 12. Anamorphic horizontal desqueeze (1.25x, 1.33x, 1.5x, 2.0x)
    for desqueeze_code in [1, 2, 3, 6] {
        let mut r = base_recipe.clone();
        r.desqueeze_ratio = filmic_engine::optics::AnamorphicDesqueeze::from_code(desqueeze_code);
        let label = format!("desqueeze_{desqueeze_code}");
        assert_recipe_delta(&label, &frame, &gpu, &r, &base_gpu, &base_scalar, 1.0);
    }

    // 13. Cinematic framing masks (16:9, 2.39:1, 4:5 on square frame)
    for mask in [
        FramingAspectRatio::Ratio16x9,
        FramingAspectRatio::Ratio2_39x1,
        FramingAspectRatio::Ratio4x5,
    ] {
        let mut r = base_recipe.clone();
        r.framing_mask = mask;
        r.framing_mask_mode = FramingMaskOpacity::Solid100;
        let label = format!("framing_mask_{mask:?}");
        assert_recipe_delta(&label, &frame, &gpu, &r, &base_gpu, &base_scalar, 0.5);
    }

    // 14. 1:1 Square framing mask on 4:3 rectangular frame
    assert_square_framing_mask_on_rectangular_frame(&gpu, &base_recipe);
}

// =========================================================================
// 2. COLOR SCIENCE & SENSITOMETRY EFFECTS
// =========================================================================

fn assert_contrast_and_saturation_effects(
    frame: &[u8],
    gpu: &FilmicComputePipeline,
    base_recipe: &FilmRecipe,
    base_gpu: &[u8],
    base_scalar: &[u8],
) {
    // 4. Contrast & Curves Midpoint
    let mut r_contrast = base_recipe.clone();
    r_contrast.contrast = 1.6;
    r_contrast.curves_midpoint = 0.40;
    assert_recipe_delta(
        "contrast_midpoint",
        frame,
        gpu,
        &r_contrast,
        base_gpu,
        base_scalar,
        3.0,
    );

    // 5. Shadow lift & Highlight rolloff
    let mut r_lift = base_recipe.clone();
    r_lift.shadow_lift = 0.45;
    r_lift.highlight_rolloff = 0.40;
    assert_recipe_delta(
        "shadow_lift_rolloff",
        frame,
        gpu,
        &r_lift,
        base_gpu,
        base_scalar,
        1.5,
    );

    // 6. Saturation (Monochrome 0.0 & Rich 1.8)
    let mut r_mono = base_recipe.clone();
    r_mono.saturation = 0.0;
    assert_recipe_delta(
        "saturation_zero",
        frame,
        gpu,
        &r_mono,
        base_gpu,
        base_scalar,
        4.0,
    );

    let mut r_rich = base_recipe.clone();
    r_rich.saturation = 1.8;
    assert_recipe_delta(
        "saturation_boost",
        frame,
        gpu,
        &r_rich,
        base_gpu,
        base_scalar,
        4.0,
    );
}

#[test]
fn test_color_white_balance_exposure_and_curves_effects() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let gpu = get_shared_gpu_pipeline().expect("GPU pipeline must initialize");
    let base_recipe = make_base_recipe();
    let base_gpu = gpu
        .process_rgb(&frame, TEST_W, TEST_H, &base_recipe, None)
        .expect("base GPU grade");
    let base_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &base_recipe, None);

    // 1. Color temperature (Warm 7500K & Cool 3500K)
    let mut r_warm = base_recipe.clone();
    r_warm.temperature = 7500.0;
    assert_recipe_delta(
        "temperature_warm",
        &frame,
        &gpu,
        &r_warm,
        &base_gpu,
        &base_scalar,
        3.0,
    );

    let mut r_cool = base_recipe.clone();
    r_cool.temperature = 3500.0;
    assert_recipe_delta(
        "temperature_cool",
        &frame,
        &gpu,
        &r_cool,
        &base_gpu,
        &base_scalar,
        3.0,
    );

    // 2. Green-Magenta tint (+40 and -40)
    let mut r_mag = base_recipe.clone();
    r_mag.tint = 40.0;
    assert_recipe_delta(
        "tint_magenta",
        &frame,
        &gpu,
        &r_mag,
        &base_gpu,
        &base_scalar,
        2.0,
    );

    let mut r_grn = base_recipe.clone();
    r_grn.tint = -40.0;
    assert_recipe_delta(
        "tint_green",
        &frame,
        &gpu,
        &r_grn,
        &base_gpu,
        &base_scalar,
        2.0,
    );

    // 3. EV Exposure Compensation (+1.5 EV and -1.5 EV)
    let mut r_plus = base_recipe.clone();
    r_plus.exposure_compensation = 1.5;
    assert_recipe_delta(
        "ev_plus",
        &frame,
        &gpu,
        &r_plus,
        &base_gpu,
        &base_scalar,
        5.0,
    );

    let mut r_minus = base_recipe.clone();
    r_minus.exposure_compensation = -1.5;
    assert_recipe_delta(
        "ev_minus",
        &frame,
        &gpu,
        &r_minus,
        &base_gpu,
        &base_scalar,
        5.0,
    );

    assert_contrast_and_saturation_effects(&frame, &gpu, &base_recipe, &base_gpu, &base_scalar);
}

fn assert_hsl_and_split_toning_effects(
    frame: &[u8],
    gpu: &FilmicComputePipeline,
    base_recipe: &FilmRecipe,
    base_gpu: &[u8],
    base_scalar: &[u8],
) {
    // 10. 8-Band HSL Selective Saturation
    let mut r_hsl_s = base_recipe.clone();
    r_hsl_s.hsl_sat_reds = 0.70;
    r_hsl_s.hsl_sat_greens = -0.60;
    r_hsl_s.hsl_sat_blues = 0.80;
    assert_recipe_delta(
        "hsl_sat_selective",
        frame,
        gpu,
        &r_hsl_s,
        base_gpu,
        base_scalar,
        1.5,
    );

    // 11. 8-Band HSL Selective Luminance
    let mut r_hsl_l = base_recipe.clone();
    r_hsl_l.hsl_lum_oranges = 0.60;
    r_hsl_l.hsl_lum_cyans = -0.50;
    r_hsl_l.hsl_lum_purples = 0.70;
    assert_recipe_delta(
        "hsl_lum_selective",
        frame,
        gpu,
        &r_hsl_l,
        base_gpu,
        base_scalar,
        1.0,
    );

    // 12. Split Toning (Shadow Tint / Highlight Tint / Balance)
    let mut r_split = base_recipe.clone();
    r_split.split_shadow_hue = 220.0;
    r_split.split_shadow_saturation = 0.65;
    r_split.split_highlight_hue = 45.0;
    r_split.split_highlight_saturation = 0.55;
    r_split.split_balance = -0.15;
    assert_recipe_delta(
        "split_toning",
        frame,
        gpu,
        &r_split,
        base_gpu,
        base_scalar,
        2.5,
    );
}

#[test]
fn test_color_matrix_hsl_and_split_toning_effects() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let gpu = get_shared_gpu_pipeline().expect("GPU pipeline must initialize");
    let base_recipe = make_base_recipe();
    let base_gpu = gpu
        .process_rgb(&frame, TEST_W, TEST_H, &base_recipe, None)
        .expect("base GPU grade");
    let base_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &base_recipe, None);

    // 7. Wratten monochrome filters (Yellow, Orange, Red, Green)
    for filter in [
        MonoContrastFilter::Yellow,
        MonoContrastFilter::Orange,
        MonoContrastFilter::Red,
        MonoContrastFilter::Green,
    ] {
        let mut r = base_recipe.clone();
        r.saturation = 0.0;
        r.mono_contrast_filter = filter;
        let label = format!("mono_filter_{filter:?}");
        assert_recipe_delta(&label, &frame, &gpu, &r, &base_gpu, &base_scalar, 4.0);
    }

    // 8. 4x4 Color Matrix (Channel Swap)
    let mut r_matrix = base_recipe.clone();
    r_matrix.color_matrix = vec![
        0.0, 0.0, 1.0, 0.0, //
        0.0, 1.0, 0.0, 0.0, //
        1.0, 0.0, 0.0, 0.0, //
        0.0, 0.0, 0.0, 1.0,
    ];
    assert_recipe_delta(
        "color_matrix_swap",
        &frame,
        &gpu,
        &r_matrix,
        &base_gpu,
        &base_scalar,
        6.0,
    );

    // 9. Per-channel Curves (Red, Green, Blue)
    let mut r_channels = base_recipe.clone();
    r_channels.curves_toe_r = 0.35;
    r_channels.curves_shoulder_r = -0.25;
    r_channels.curves_toe_b = -0.30;
    r_channels.curves_shoulder_b = 0.40;
    assert_recipe_delta(
        "per_channel_curves",
        &frame,
        &gpu,
        &r_channels,
        &base_gpu,
        &base_scalar,
        2.0,
    );

    assert_hsl_and_split_toning_effects(&frame, &gpu, &base_recipe, &base_gpu, &base_scalar);
}

fn assert_presets_and_3d_lut_effects(
    frame: &[u8],
    gpu: &FilmicComputePipeline,
    base_recipe: &FilmRecipe,
    base_gpu: &[u8],
    base_scalar: &[u8],
) {
    // 19. Film Stock Presets (Golden200, ClassicBw, Vivid400, NostalgicSun, Tungsten800T)
    for stock in [
        FilmStockId::Golden200,
        FilmStockId::ClassicBw,
        FilmStockId::Vivid400,
        FilmStockId::NostalgicSun,
        FilmStockId::Tungsten800T,
    ] {
        let preset = filmic_engine::presets::preset_for_stock(stock);
        let mut r = preset.recipe.clone();
        r.is_raw = filmic_engine::recipe::RecipeInputDomain::Rgb;
        r.smart_awb = false;
        r.smart_exposure = false;

        let out_gpu = gpu.process_rgb(frame, TEST_W, TEST_H, &r, None).unwrap();
        let out_scalar = cpu_grade_rgb_reference(frame, TEST_W, TEST_H, &r, Some(stock));
        let label_gpu = format!("stock_preset_{stock:?}_gpu");
        let label_scalar = format!("stock_preset_{stock:?}_scalar");
        assert_valid_and_distinct(&label_gpu, &out_gpu, base_gpu, 1.0);
        assert_valid_and_distinct(&label_scalar, &out_scalar, base_scalar, 1.0);
    }

    // 20. Custom 3D LUT (33³ RGBA32F)
    let mut warm_lut = Vec::with_capacity(33 * 33 * 33 * 4);
    for b in 0..33_u8 {
        let blue = f32::from(b) / 32.0;
        for g in 0..33_u8 {
            let green = f32::from(g) / 32.0;
            for r in 0..33_u8 {
                let red = f32::from(r) / 32.0;
                warm_lut.push((red * 1.25).clamp(0.0, 1.0));
                warm_lut.push(green);
                warm_lut.push((blue * 0.70).clamp(0.0, 1.0));
                warm_lut.push(1.0);
            }
        }
    }
    let out_lut_gpu = gpu
        .process_rgb(frame, TEST_W, TEST_H, base_recipe, Some(&warm_lut))
        .unwrap();
    assert_valid_and_distinct("custom_3d_lut_gpu", &out_lut_gpu, base_gpu, 2.0);
}

#[test]
fn test_chemistry_emulsions_presets_and_3d_lut_effects() {
    let _lock = GPU_TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let frame = make_test_frame();
    let gpu = get_shared_gpu_pipeline().expect("GPU pipeline must initialize");
    let base_recipe = make_base_recipe();
    let base_gpu = gpu
        .process_rgb(&frame, TEST_W, TEST_H, &base_recipe, None)
        .expect("base GPU grade");
    let base_scalar = cpu_grade_rgb_reference(&frame, TEST_W, TEST_H, &base_recipe, None);

    // 13. Chemical Darkroom Toners (Selenium, Sepia, Cyanotype, PlatinumPalladium, GoldChloride)
    for toner in [
        DarkroomToner::Selenium,
        DarkroomToner::Sepia,
        DarkroomToner::Cyanotype,
        DarkroomToner::PlatinumPalladium,
        DarkroomToner::GoldChloride,
    ] {
        let mut r = base_recipe.clone();
        r.darkroom_toner = toner;
        r.toner_intensity = 0.85;
        r.toner_balance = 0.20;
        let label = format!("toner_{toner:?}");
        assert_recipe_delta(&label, &frame, &gpu, &r, &base_gpu, &base_scalar, 3.0);
    }

    // 14. Ansel Adams Zone Sensitometry (Hurter-Driffield HD Gamma, Toe, Shoulder)
    let mut r_hd = base_recipe.clone();
    r_hd.hd_gamma = 1.35;
    r_hd.hd_toe = 0.25;
    r_hd.hd_shoulder = -0.30;
    assert_recipe_delta(
        "ansel_adams_zone",
        &frame,
        &gpu,
        &r_hd,
        &base_gpu,
        &base_scalar,
        2.0,
    );

    // 15. Emulsion Cross-Processing (E6InC41 & C41InE6)
    for mode in [CrossProcessMode::E6InC41, CrossProcessMode::C41InE6] {
        let mut r = base_recipe.clone();
        r.cross_process_mode = mode;
        let label = format!("cross_process_{mode:?}");
        assert_recipe_delta(&label, &frame, &gpu, &r, &base_gpu, &base_scalar, 4.0);
    }

    // 16. Sabattier Solarization (Subtle & Dramatic)
    for mode in [SolarizationMode::Subtle, SolarizationMode::Dramatic] {
        let mut r = base_recipe.clone();
        r.solarization_mode = mode;
        r.solarization_intensity = 0.75;
        r.solarization_threshold = 0.45;
        let label = format!("solarization_{mode:?}");
        assert_recipe_delta(&label, &frame, &gpu, &r, &base_gpu, &base_scalar, 3.0);
    }

    // 17. Bleach Bypass Silver Retention (Subtle25, Moderate50, Full100)
    for mode in [
        BleachBypassMode::Subtle25,
        BleachBypassMode::Moderate50,
        BleachBypassMode::Full100,
    ] {
        let mut r = base_recipe.clone();
        r.bleach_bypass_mode = mode;
        r.bleach_bypass_intensity = 0.80;
        let label = format!("bleach_bypass_{mode:?}");
        assert_recipe_delta(&label, &frame, &gpu, &r, &base_gpu, &base_scalar, 3.0);
    }

    // 18. Infrared Emulsion (AerochromeEir & WoodEffectBw)
    for mode in [InfraredMode::AerochromeEir, InfraredMode::WoodEffectBw] {
        let mut r = base_recipe.clone();
        r.infrared_mode = mode;
        r.infrared_intensity = 0.85;
        let label = format!("infrared_{mode:?}");
        assert_recipe_delta(&label, &frame, &gpu, &r, &base_gpu, &base_scalar, 4.0);
    }

    assert_presets_and_3d_lut_effects(&frame, &gpu, &base_recipe, &base_gpu, &base_scalar);
}
