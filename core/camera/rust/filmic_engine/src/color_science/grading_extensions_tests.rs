//! Regression and property tests for `stock_intensity` blending, WB/color eyedropper sampling,
//! 3-way `OKab` color balance wheels, targeted `OKLCH` color slices, linear pre-grade spot/object
//! healing (`Heal` & `Clone`), reference-photo look extraction, and Before/After RBF `.cube` fitting.

use cube_lut::{CubeLut3D, LutInterpolationMode};

use crate::{
    color_science::{
        apply_advanced_color_to_rgb8_in_place, apply_spot_heal_strokes_to_float_plane_in_place,
        extract_look_from_reference_photo_bytes, fit_cube_lut_from_before_after_bytes,
        sample_rgb8_color_and_wb, solve_wb_temperature_and_tint_from_linear_rgb,
        suggest_spot_heal_source_offset_rgb8,
    },
    cpu_reference::oklch_science::srgb_to_oklab_cpu,
    pipeline::grading::{
        grade_rgb_or_fallback, grade_scene_rec2020_plane_owned_with_noise_or_fallback,
    },
    presets::{FilmStockId, preset_for_stock},
    recipe::{ColorBalanceThreeWay, FilmRecipe, SpotHealMode, SpotHealStroke, TargetedColorSlice},
};

fn unit_to_u8(unit: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0, 255] rounded float fits losslessly in u8"
    )]
    {
        (unit.clamp(0.0, 1.0) * 255.0).round() as u8
    }
}

fn idx_ratio(index: u32, max_index: u32) -> f32 {
    f32::from(u16::try_from(index).unwrap_or(0)) / f32::from(u16::try_from(max_index).unwrap_or(1))
}

fn encode_test_png(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let mut enc = png::Encoder::new(&mut out, width, height);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut writer = enc.write_header().expect("png header");
    writer.write_image_data(rgb).expect("png data");
    drop(writer);
    out
}

#[test]
fn legacy_recipe_json_without_extension_fields_deserializes_with_defaults() {
    let mut map: std::collections::BTreeMap<String, serde_json::Value> =
        serde_json::from_str(&serde_json::to_string(&FilmRecipe::default()).expect("serialize"))
            .expect("map");
    for key in [
        "stock_intensity",
        "color_balance_three_way",
        "color_slices",
        "spot_heals",
    ] {
        assert!(
            map.remove(key).is_some(),
            "expected {key} in serialized JSON"
        );
    }
    let legacy_json = serde_json::to_string(&map).expect("re-serialize");
    let parsed: FilmRecipe = serde_json::from_str(&legacy_json).expect("legacy recipe JSON parses");
    assert!((parsed.stock_intensity - 1.0).abs() < 1.0e-6);
    assert!(!parsed.color_balance_three_way.is_active());
    assert_eq!(parsed.color_slices, Vec::new());
    assert_eq!(parsed.spot_heals, Vec::new());
    assert!(!parsed.has_advanced_color_edits());
    assert!(!parsed.has_active_spot_heals());
}

#[test]
fn stock_intensity_blends_smoothly_between_standard_and_full_stock() {
    let width = 16_u32;
    let height = 16_u32;
    let mut input = Vec::with_capacity((width * height * 3) as usize);
    for y in 0..height {
        for x in 0..width {
            input.push(u8::try_from(40 + x * 12).unwrap_or(255));
            input.push(u8::try_from(60 + y * 10).unwrap_or(255));
            input.push(u8::try_from(90 + ((x + y) * 5)).unwrap_or(255));
        }
    }

    let mut std_recipe = preset_for_stock(FilmStockId::Standard).recipe;
    std_recipe.grain_amount = 0.0;
    std_recipe.exposure_compensation = 0.0;

    let mut golden_zero = preset_for_stock(FilmStockId::Golden200).recipe;
    golden_zero.grain_amount = 0.0;
    golden_zero.exposure_compensation = 0.0;
    golden_zero.stock_intensity = 0.0;

    let mut golden_half = golden_zero.clone();
    golden_half.stock_intensity = 0.5;

    let mut golden_full = golden_zero.clone();
    golden_full.stock_intensity = 1.0;

    let (out_std, _) = grade_rgb_or_fallback(
        &input,
        width,
        height,
        &std_recipe,
        None,
        Some(FilmStockId::Standard),
    );
    let (out_zero, _) = grade_rgb_or_fallback(
        &input,
        width,
        height,
        &golden_zero,
        None,
        Some(FilmStockId::Golden200),
    );
    let (out_half, _) = grade_rgb_or_fallback(
        &input,
        width,
        height,
        &golden_half,
        None,
        Some(FilmStockId::Golden200),
    );
    let (out_full, _) = grade_rgb_or_fallback(
        &input,
        width,
        height,
        &golden_full,
        None,
        Some(FilmStockId::Golden200),
    );

    let mae = |lhs: &[u8], rhs: &[u8]| -> f32 {
        let sum: f32 = lhs
            .iter()
            .zip(rhs.iter())
            .map(|(&x, &y)| (f32::from(x) - f32::from(y)).abs())
            .sum();
        sum / f32::from(u16::try_from(lhs.len()).unwrap_or(1))
    };

    assert!(
        mae(&out_std, &out_zero) <= 1.5,
        "0% Golden 200 should match Standard, got MAE {:.2}",
        mae(&out_std, &out_zero)
    );
    let diff_full = mae(&out_std, &out_full);
    let diff_half = mae(&out_std, &out_half);
    assert!(
        diff_full > 3.0,
        "100% Golden 200 must differ visibly from Standard ({diff_full:.2})"
    );
    assert!(
        diff_half > 0.5 && diff_half < diff_full,
        "50% Golden 200 ({diff_half:.2}) must sit strictly between 0% and 100% ({diff_full:.2})"
    );
}

#[test]
fn wb_eyedropper_inverts_shader_gains_and_neutralizes_cast() {
    let (t_neutral, tint_neutral) =
        solve_wb_temperature_and_tint_from_linear_rgb([0.22, 0.22, 0.22]);
    assert!((t_neutral - 5500.0).abs() < 1.0);
    assert!(tint_neutral.abs() < 0.1);

    let (t_cool, _) = solve_wb_temperature_and_tint_from_linear_rgb([0.16, 0.20, 0.28]);
    assert!(
        t_cool > 6200.0,
        "blue cast should suggest warmer Kelvin, got {t_cool}"
    );

    let (t_warm, _) = solve_wb_temperature_and_tint_from_linear_rgb([0.28, 0.20, 0.15]);
    assert!(
        t_warm < 4800.0,
        "amber cast should suggest cooler Kelvin, got {t_warm}"
    );

    let (_, tint_green) = solve_wb_temperature_and_tint_from_linear_rgb([0.18, 0.26, 0.18]);
    assert!(
        tint_green > 15.0,
        "green cast should suggest positive magenta tint, got {tint_green}"
    );

    let img = vec![140_u8, 175, 195].repeat(16 * 16);
    let sampled = sample_rgb8_color_and_wb(&img, 16, 16, 0.5, 0.5, 0.05).expect("sample ok");
    assert_eq!(sampled.hex, "#8CAFC3");
    assert!(sampled.suggested_temperature_k > 6000.0);
    assert!(sampled.oklch_c > 0.03);
}

#[test]
fn targeted_color_slice_isolates_hue_and_applies_uniformity() {
    let mut rgb = vec![210_u8, 52, 48, 46, 98, 215, 128, 128, 128];
    let red_lab = srgb_to_oklab_cpu([210.0 / 255.0, 52.0 / 255.0, 48.0 / 255.0]);
    let red_hue = red_lab[2].atan2(red_lab[1]).to_degrees().rem_euclid(360.0);
    let red_chroma = red_lab[1].hypot(red_lab[2]);

    let mut recipe = FilmRecipe::default();
    recipe.color_slices.push(TargetedColorSlice {
        target_hue_deg: red_hue,
        target_chroma: red_chroma,
        target_lightness: red_lab[0],
        smoothness_deg: 24.0,
        hue_shift_deg: 35.0,
        saturation_delta: -0.45,
        lightness_delta: 0.10,
        uniformity: 0.0,
        isolate_range_preview: false,
    });

    apply_advanced_color_to_rgb8_in_place(&mut rgb, &recipe);

    assert!(
        (i16::from(rgb[1]) - 52).abs() > 20,
        "red pixel green channel should move: {:?}",
        &rgb[0..3]
    );
    assert!((i16::from(rgb[3]) - 46).abs() <= 1 && (i16::from(rgb[5]) - 215).abs() <= 1);
    assert!((i16::from(rgb[6]) - 128).abs() <= 1 && (i16::from(rgb[7]) - 128).abs() <= 1);

    let mut iso_rgb = vec![210_u8, 52, 48, 46, 98, 215];
    recipe.color_slices[0].hue_shift_deg = 0.0;
    recipe.color_slices[0].saturation_delta = 0.0;
    recipe.color_slices[0].lightness_delta = 0.0;
    recipe.color_slices[0].isolate_range_preview = true;
    apply_advanced_color_to_rgb8_in_place(&mut iso_rgb, &recipe);
    assert!(
        iso_rgb[0].abs_diff(iso_rgb[2]) > 80,
        "red stays chromatic in range preview"
    );
    assert!(
        iso_rgb[3].abs_diff(iso_rgb[5]) <= 3,
        "blue desaturated outside range preview"
    );
    let export_recipe = recipe.without_range_isolation_preview();
    assert!(!export_recipe.color_slices[0].isolate_range_preview);
}

#[test]
fn three_way_color_balance_shifts_midtones_and_preserves_black_white_anchors() {
    let mut rgb = vec![0_u8, 0, 0, 128, 128, 128, 255, 255, 255];
    let mut recipe = FilmRecipe {
        color_balance_three_way: ColorBalanceThreeWay {
            shadow_luma: 0.0,
            midtone_hue_deg: 35.0,
            midtone_saturation: 0.65,
            midtone_luma: 0.15,
            highlight_luma: 0.0,
        },
        ..FilmRecipe::default()
    };
    recipe.sanitize();
    apply_advanced_color_to_rgb8_in_place(&mut rgb, &recipe);
    assert_eq!(&rgb[0..3], &[0, 0, 0], "pure black anchor preserved");
    assert_eq!(&rgb[6..9], &[255, 255, 255], "pure white anchor preserved");
    assert!(
        rgb[3] > rgb[5] + 10,
        "warm midtone wheel pushes red > blue: {:?}",
        &rgb[3..6]
    );
    assert!(
        rgb[4] > 135,
        "positive midtone luma lifts mid-gray: {:?}",
        &rgb[3..6]
    );
}

#[test]
fn spot_heal_removes_blemish_on_linear_gradient_sky_and_suggests_clean_source() {
    let width = 64_u32;
    let height = 64_u32;
    let mut clean_plane = Vec::with_capacity((width * height) as usize);
    let mut rgb8 = Vec::with_capacity((width * height * 3) as usize);
    for row in 0..height {
        let fy = idx_ratio(row, height - 1);
        for col in 0..width {
            let fx = idx_ratio(col, width - 1);
            let red = 0.25 + 0.30 * fx;
            let green = 0.35 + 0.25 * fy;
            let blue = 0.55 + 0.20 * (1.0 - fy);
            clean_plane.push([red, green, blue]);
            rgb8.push(unit_to_u8(red.sqrt()));
            rgb8.push(unit_to_u8(green.sqrt()));
            rgb8.push(unit_to_u8(blue.sqrt()));
        }
    }

    let mut blemished = clean_plane.clone();
    for row in 29..=35 {
        for col in 29..=35 {
            let idx = (row * width + col) as usize;
            blemished[idx] = [0.02, 0.02, 0.02];
            rgb8[idx * 3] = 20;
            rgb8[idx * 3 + 1] = 20;
            rgb8[idx * 3 + 2] = 20;
        }
    }

    let mut stroke = SpotHealStroke {
        start_x: 0.5,
        start_y: 0.5,
        end_x: 0.5,
        end_y: 0.5,
        radius: 0.09,
        feather: 0.30,
        source_dx: 0.0,
        source_dy: 0.0,
        opacity: 1.0,
        mode: SpotHealMode::Heal,
    };
    let suggestion =
        suggest_spot_heal_source_offset_rgb8(&rgb8, width, height, &stroke).expect("suggest ok");
    assert!(suggestion.source_dx.hypot(suggestion.source_dy) > 0.14);
    stroke.source_dx = suggestion.source_dx;
    stroke.source_dy = suggestion.source_dy;

    let mut healed = blemished.clone();
    apply_spot_heal_strokes_to_float_plane_in_place(&mut healed, width, height, &[stroke]);

    let center = (32 * width + 32) as usize;
    let err_before = (blemished[center][2] - clean_plane[center][2]).abs();
    let err_after = (healed[center][2] - clean_plane[center][2]).abs();
    assert!(err_before > 0.55);
    assert!(
        err_after < 0.06,
        "harmonic membrane heal should match linear gradient seamlessly: before={err_before:.3}, after={err_after:.3}"
    );

    let mut recipe = FilmRecipe::default();
    recipe.spot_heals.push(stroke);
    let (graded, _) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
        blemished,
        width,
        height,
        &recipe,
        None,
        Some(FilmStockId::Standard),
        None,
    );
    assert_eq!(graded.len(), (width * height * 3) as usize);
    assert!(
        graded[center * 3 + 2] > 120,
        "healed center pixel should no longer be black"
    );
}

#[test]
fn reference_photo_look_extraction_and_before_after_rbf_lut_fitting() {
    let width = 48_u32;
    let height = 48_u32;
    let mut before_rgb = Vec::with_capacity((width * height * 3) as usize);
    let mut after_rgb = Vec::with_capacity((width * height * 3) as usize);
    let mut mono_rgb = Vec::with_capacity((width * height * 3) as usize);
    for row in 0..height {
        for col in 0..width {
            let red = idx_ratio(col, width - 1);
            let green = idx_ratio(row, height - 1);
            let blue = idx_ratio(col + row, width + height - 2);
            before_rgb.push(unit_to_u8(red));
            before_rgb.push(unit_to_u8(green));
            before_rgb.push(unit_to_u8(blue));

            let ar = (red * 0.92 + 0.06).clamp(0.0, 1.0);
            let ag = (green * 0.88 + 0.04).clamp(0.0, 1.0);
            let ab = (blue * 0.78 + 0.02).clamp(0.0, 1.0);
            after_rgb.push(unit_to_u8(ar));
            after_rgb.push(unit_to_u8(ag));
            after_rgb.push(unit_to_u8(ab));

            let gray = unit_to_u8(0.3 * red + 0.59 * green + 0.11 * blue);
            mono_rgb.extend_from_slice(&[gray, gray, gray]);
        }
    }

    let before_png = encode_test_png(&before_rgb, width, height);
    let after_png = encode_test_png(&after_rgb, width, height);
    let mono_png = encode_test_png(&mono_rgb, width, height);

    let extracted = extract_look_from_reference_photo_bytes(&after_png).expect("extract ok");
    assert!(extracted.shadow_swatch_hex.starts_with('#'));
    assert!(extracted.midtone_swatch_hex.starts_with('#'));
    assert!(extracted.highlight_swatch_hex.starts_with('#'));
    assert_ne!(extracted.summary, "");
    let parsed_look_lut = CubeLut3D::parse(&extracted.cube_lut_text).expect("valid look .cube");
    assert_eq!(parsed_look_lut.dimension, 33);

    let extracted_mono = extract_look_from_reference_photo_bytes(&mono_png).expect("mono ok");
    assert!(extracted_mono.recipe.saturation <= 0.01);
    assert!(extracted_mono.summary.contains("Monochrome"));

    let fitted_text = fit_cube_lut_from_before_after_bytes(&before_png, &after_png, "Warm Cinema")
        .expect("fit pair .cube");
    let fitted = CubeLut3D::parse(&fitted_text).expect("valid fitted .cube");
    assert_eq!(fitted.dimension, 33);
    let sample = fitted.sample_with_mode([0.5, 0.5, 0.5], LutInterpolationMode::Tetrahedral);
    assert!(
        (sample[0] - (0.5 * 0.92 + 0.06)).abs() < 0.04,
        "R mismatch: {sample:?}"
    );
    assert!(
        (sample[2] - (0.5 * 0.78 + 0.02)).abs() < 0.04,
        "B mismatch: {sample:?}"
    );
}

#[test]
fn elongated_capsule_auto_source_picks_close_structure_aligned_offset_and_avoids_obstacle() {
    let width = 96_u32;
    let height = 96_u32;
    let mut rgb8 = Vec::with_capacity((width * height * 3) as usize);
    for row in 0..height {
        for col in 0..width {
            // Slight horizontal curb line at y = 48: brighter stone below, darker plaza above.
            let base: u8 = if row >= 48 { 168 } else { 132 };
            // Dark vertical post at col 46..=50, rows 24..=72, plus a dark obstacle on the right (col 60..=66).
            let on_target_post = (46..=50).contains(&col) && (24..=72).contains(&row);
            let on_right_obstacle = (60..=66).contains(&col) && (28..=68).contains(&row);
            let val = if on_target_post || on_right_obstacle {
                24
            } else {
                base
            };
            rgb8.extend_from_slice(&[val, val, val]);
        }
    }

    let mut stroke = SpotHealStroke {
        start_x: 48.0 / 96.0,
        start_y: 24.0 / 96.0,
        end_x: 48.0 / 96.0,
        end_y: 72.0 / 96.0,
        radius: 4.5 / 96.0,
        feather: 0.35,
        source_dx: 0.0,
        source_dy: 0.0,
        opacity: 1.0,
        mode: SpotHealMode::Heal,
    };
    let suggestion =
        suggest_spot_heal_source_offset_rgb8(&rgb8, width, height, &stroke).expect("suggest ok");
    assert!(
        suggestion.source_dx < -0.08 && suggestion.source_dx > -0.35,
        "elongated post should pick clean left side close to stroke, got dx={} dy={}",
        suggestion.source_dx,
        suggestion.source_dy
    );
    assert!(
        suggestion.source_dy.abs() < 0.08,
        "curb line crossing post should keep vertical shift near zero, got dy={}",
        suggestion.source_dy
    );

    stroke.source_dx = suggestion.source_dx;
    stroke.source_dy = suggestion.source_dy;
    crate::color_science::apply_spot_heal_strokes_to_rgb8_in_place(
        &mut rgb8,
        width,
        height,
        &[stroke],
    );
    let healed_mid_above = rgb8[((40 * width + 48) * 3) as usize];
    let healed_mid_below = rgb8[((56 * width + 48) * 3) as usize];
    assert!(
        healed_mid_above > 115,
        "post above curb removed: {healed_mid_above}"
    );
    assert!(
        healed_mid_below > 150,
        "post below curb removed: {healed_mid_below}"
    );
}

#[test]
fn dng_loupe_roi_crop_applies_spot_heal_and_stock_intensity_parity() {
    let _guard = crate::api::loupe_roi::LOUPE_DNG_TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let dng = crate::api::export_synthetic_raw_dng(
        crate::scopes::SyntheticScenePreset::ColorCheckerStudio,
        128,
        96,
        200,
        1.0 / 125.0,
        1.2,
    )
    .expect("synthetic dng");

    let unhealed = crate::api::render_dng_full_res_roi_crop_bmp(
        dng.clone(),
        FilmRecipe::default(),
        Some(FilmStockId::Standard),
        0.5,
        0.5,
        32,
        24,
    )
    .expect("unhealed roi");

    let mut healed_recipe = FilmRecipe {
        stock_intensity: 0.45,
        ..FilmRecipe::default()
    };
    healed_recipe.spot_heals.push(SpotHealStroke {
        start_x: 0.5,
        start_y: 0.5,
        end_x: 0.5,
        end_y: 0.5,
        radius: 0.08,
        feather: 0.30,
        source_dx: 0.25,
        source_dy: -0.20,
        opacity: 1.0,
        mode: SpotHealMode::Clone,
    });
    let healed = crate::api::render_dng_full_res_roi_crop_bmp(
        dng,
        healed_recipe,
        Some(FilmStockId::Golden200),
        0.5,
        0.5,
        32,
        24,
    )
    .expect("healed roi");

    assert_ne!(
        unhealed.bmp_bytes, healed.bmp_bytes,
        "1:1 DNG Loupe ROI must apply active SpotHealStroke and stock_intensity"
    );
}
