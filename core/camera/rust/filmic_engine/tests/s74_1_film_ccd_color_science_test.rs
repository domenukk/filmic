//! Track S74.1 Color Science, 2005 Pocket CCD, Scene-Linear `cos⁴` Vignette, Smooth Skin-Fidelity
//! Boundary, and High-ISO Adaptive Chroma NR + Grain Attenuation Regression & GPU/CPU Parity Suite.

mod s74_1_film_ccd_color_science_test_support;

use filmic_engine::{
    color_science::{iec_61966_2_1_eotf, linear_srgb_to_rec2020},
    constants::{LUMA_B, LUMA_G, LUMA_R, RGB_CHANNELS, U8_MAX_F32},
    cpu_reference::{
        cpu_grade_rgb_reference, cpu_grade_scene_rec2020_plane_with_noise_reference,
        oklch_science::srgb_to_oklab_cpu,
    },
    pipeline::grading::grade_scene_rec2020_plane_into_or_fallback,
    presets::{FilmStockId, preset_for_stock, resolve_active_lut},
};
use s74_1_film_ccd_color_science_test_support::{
    BLACK_TRAP_SRGB, DEEP_BLACK_LINEAR, HIGHLIGHT_NEUTRAL_SRGB, LIGHT_GREY_SRGB,
    MAX_SCENE_PARITY_LSB, MID_SHADOW_LINEAR, MID_SHADOW_SRGB, NEAR_BLACK_HAIR_SRGB, PATCH_BORDER,
    PATCH_H, PATCH_W, PURE_BLACK_SRGB, WHITE_CARD_SRGB, build_solid_rgb8, cielab_chroma,
    clean_stock_srgb_recipe, interior_mean_rgb01, max_u8_diff, srgb_to_cielab,
};

const MAX_COMPACT_CCD_WHITE_CHROMA: f32 = 2.5;
const MAX_COMPACT_CCD_HIGHLIGHT_NEUTRAL_CHROMA: f32 = 2.0;
const MAX_COMPACT_CCD_MAGENTA_AXIS: f32 = 0.85;
const MAX_WARM_STOCK_WHITE_CHROMA: f32 = 3.5;
const MAX_STANDARD_WHITE_CHROMA: f32 = 0.8;
const MAX_STANDARD_BLACK_LUMA_NORM: f32 = 0.04;
const MAX_STANDARD_BLACK_CIELAB_L: f32 = 4.0;
const MAX_STANDARD_BLACK_CHROMA: f32 = 0.8;
const MAX_STREET_NEG_NEAR_BLACK_CHROMA: f32 = 2.2;
const MAX_STREET_NEG_NEAR_BLACK_BR_DIFF: f32 = 3.0;
const MIN_GREEN_AXIS_WHITE_FLOOR: f32 = -1.5;
const MAX_PURE_BLACK_OKLAB_L: f32 = 0.01;
const MAX_DEEP_BLACK_LUMA_NORM: f32 = 0.08;
const MAX_DEEP_BLACK_CIELAB_L: f32 = 8.0;
const MIN_OPEN_MID_SHADOW_OKLAB_L: f32 = 0.28;
const LAVENDER_AXIS_LIMIT: f32 = 1.5;
const MIN_TUNGSTEN_GRAIN_CORR: f32 = 0.68;
const MAX_TUNGSTEN_GRAIN_AMOUNT: f32 = 0.09;

fn assert_highlight_zone_neutral_clean(stock: FilmStockId) {
    let recipe_srgb = clean_stock_srgb_recipe(stock);
    let hi_buf = build_solid_rgb8(PATCH_W, PATCH_H, HIGHLIGHT_NEUTRAL_SRGB);
    let graded_hi_srgb =
        cpu_grade_rgb_reference(&hi_buf, PATCH_W, PATCH_H, &recipe_srgb, Some(stock));
    let hi_lab_srgb = srgb_to_cielab(interior_mean_rgb01(
        &graded_hi_srgb,
        PATCH_W,
        PATCH_H,
        PATCH_BORDER,
    ));
    let hi_c_srgb = cielab_chroma(hi_lab_srgb);
    assert!(
        hi_c_srgb < MAX_COMPACT_CCD_HIGHLIGHT_NEUTRAL_CHROMA
            && hi_lab_srgb[1] <= MAX_COMPACT_CCD_MAGENTA_AXIS,
        "{stock:?} sRGB highlight-zone [224] neutral cast: C*={hi_c_srgb:.2} (max {MAX_COMPACT_CCD_HIGHLIGHT_NEUTRAL_CHROMA}), a*={:.2} (max {MAX_COMPACT_CCD_MAGENTA_AXIS}), Lab={hi_lab_srgb:?}",
        hi_lab_srgb[1]
    );

    let hi_lin_2020 = linear_srgb_to_rec2020(
        HIGHLIGHT_NEUTRAL_SRGB.map(|b| iec_61966_2_1_eotf(f32::from(b) / U8_MAX_F32)),
    );
    let raw_plane = vec![hi_lin_2020; (PATCH_W as usize) * (PATCH_H as usize)];
    let recipe_raw = recipe_srgb.for_raw_input();
    let lut = resolve_active_lut(Some(stock)).map(|l| l.floats);
    let mut graded_hi_raw = vec![0_u8; raw_plane.len() * RGB_CHANNELS];
    let _backend = grade_scene_rec2020_plane_into_or_fallback(
        &raw_plane,
        &mut graded_hi_raw,
        (PATCH_W, PATCH_H),
        &recipe_raw,
        lut.as_deref().map(Vec::as_slice),
        Some(stock),
        None,
    );
    let hi_lab_raw = srgb_to_cielab(interior_mean_rgb01(
        &graded_hi_raw,
        PATCH_W,
        PATCH_H,
        PATCH_BORDER,
    ));
    let hi_c_raw = cielab_chroma(hi_lab_raw);
    assert!(
        hi_c_raw < MAX_COMPACT_CCD_HIGHLIGHT_NEUTRAL_CHROMA
            && hi_lab_raw[1] <= MAX_COMPACT_CCD_MAGENTA_AXIS,
        "{stock:?} RAW highlight-zone [224] neutral cast: C*={hi_c_raw:.2} (max {MAX_COMPACT_CCD_HIGHLIGHT_NEUTRAL_CHROMA}), a*={:.2} (max {MAX_COMPACT_CCD_MAGENTA_AXIS}), Lab={hi_lab_raw:?}",
        hi_lab_raw[1]
    );
}

fn assert_neutral_white_casts_for_stock(
    stock: FilmStockId,
    max_white_chroma: f32,
    forbid_lavender: bool,
    forbid_green_yellow: bool,
) {
    let white_buf = build_solid_rgb8(PATCH_W, PATCH_H, WHITE_CARD_SRGB);
    let grey_buf = build_solid_rgb8(PATCH_W, PATCH_H, LIGHT_GREY_SRGB);
    let recipe_srgb = clean_stock_srgb_recipe(stock);

    let graded_white_srgb =
        cpu_grade_rgb_reference(&white_buf, PATCH_W, PATCH_H, &recipe_srgb, Some(stock));
    let white_lab_srgb = srgb_to_cielab(interior_mean_rgb01(
        &graded_white_srgb,
        PATCH_W,
        PATCH_H,
        PATCH_BORDER,
    ));
    let c_white_srgb = cielab_chroma(white_lab_srgb);
    assert!(
        c_white_srgb < max_white_chroma,
        "{stock:?} sRGB white card chroma C*={c_white_srgb:.2} >= {max_white_chroma} (Lab={white_lab_srgb:?})"
    );
    if forbid_lavender {
        assert!(
            !(white_lab_srgb[1] > LAVENDER_AXIS_LIMIT && white_lab_srgb[2] < -LAVENDER_AXIS_LIMIT),
            "{stock:?} sRGB white card shows lavender/pink cast: Lab={white_lab_srgb:?}"
        );
    }
    if forbid_green_yellow {
        assert!(
            white_lab_srgb[1] >= MIN_GREEN_AXIS_WHITE_FLOOR,
            "{stock:?} sRGB white card shows green-yellow cast (a*={:.2}): Lab={white_lab_srgb:?}",
            white_lab_srgb[1]
        );
    }

    let graded_grey_srgb =
        cpu_grade_rgb_reference(&grey_buf, PATCH_W, PATCH_H, &recipe_srgb, Some(stock));
    let grey_lab = srgb_to_cielab(interior_mean_rgb01(
        &graded_grey_srgb,
        PATCH_W,
        PATCH_H,
        PATCH_BORDER,
    ));
    if forbid_lavender {
        assert!(
            cielab_chroma(grey_lab) < MAX_COMPACT_CCD_HIGHLIGHT_NEUTRAL_CHROMA
                && grey_lab[1] <= MAX_COMPACT_CCD_MAGENTA_AXIS,
            "{stock:?} sRGB grey [200] card cast: C*={:.2}, a*={:.2} (Lab={grey_lab:?})",
            cielab_chroma(grey_lab),
            grey_lab[1]
        );
        assert_highlight_zone_neutral_clean(stock);
    }

    let white_lin_2020 = linear_srgb_to_rec2020(
        WHITE_CARD_SRGB.map(|b| iec_61966_2_1_eotf(f32::from(b) / U8_MAX_F32)),
    );
    let raw_plane = vec![white_lin_2020; (PATCH_W as usize) * (PATCH_H as usize)];
    let recipe_raw = recipe_srgb.for_raw_input();
    let lut = resolve_active_lut(Some(stock)).map(|l| l.floats);
    let mut graded_raw = vec![0_u8; raw_plane.len() * RGB_CHANNELS];
    let _backend = grade_scene_rec2020_plane_into_or_fallback(
        &raw_plane,
        &mut graded_raw,
        (PATCH_W, PATCH_H),
        &recipe_raw,
        lut.as_deref().map(Vec::as_slice),
        Some(stock),
        None,
    );
    let white_lab_raw = srgb_to_cielab(interior_mean_rgb01(
        &graded_raw,
        PATCH_W,
        PATCH_H,
        PATCH_BORDER,
    ));
    let c_white_raw = cielab_chroma(white_lab_raw);
    assert!(
        c_white_raw < max_white_chroma,
        "{stock:?} RAW white card chroma C*={c_white_raw:.2} >= {max_white_chroma} (Lab={white_lab_raw:?})"
    );
    if forbid_lavender {
        assert!(
            !(white_lab_raw[1] > LAVENDER_AXIS_LIMIT && white_lab_raw[2] < -LAVENDER_AXIS_LIMIT),
            "{stock:?} RAW white card shows lavender/pink cast: Lab={white_lab_raw:?}"
        );
    }
    if forbid_green_yellow {
        assert!(
            white_lab_raw[1] >= MIN_GREEN_AXIS_WHITE_FLOOR,
            "{stock:?} RAW white card shows green-yellow cast (a*={:.2}): Lab={white_lab_raw:?}",
            white_lab_raw[1]
        );
    }
}

#[test]
fn neutral_white_grey_and_near_black_casts_stay_clean_across_calibrated_stocks() {
    assert_neutral_white_casts_for_stock(
        FilmStockId::CompactCcd,
        MAX_COMPACT_CCD_WHITE_CHROMA,
        true,
        false,
    );
    assert_neutral_white_casts_for_stock(
        FilmStockId::Golden200,
        MAX_WARM_STOCK_WHITE_CHROMA,
        false,
        true,
    );
    assert_neutral_white_casts_for_stock(
        FilmStockId::Chrome64,
        MAX_WARM_STOCK_WHITE_CHROMA,
        false,
        true,
    );
    assert_neutral_white_casts_for_stock(
        FilmStockId::StreetNeg,
        MAX_WARM_STOCK_WHITE_CHROMA,
        false,
        false,
    );
    assert_neutral_white_casts_for_stock(
        FilmStockId::Standard,
        MAX_STANDARD_WHITE_CHROMA,
        true,
        true,
    );

    let street_recipe = clean_stock_srgb_recipe(FilmStockId::StreetNeg);
    for patch in [BLACK_TRAP_SRGB, NEAR_BLACK_HAIR_SRGB] {
        let buf = build_solid_rgb8(PATCH_W, PATCH_H, patch);
        let graded = cpu_grade_rgb_reference(
            &buf,
            PATCH_W,
            PATCH_H,
            &street_recipe,
            Some(FilmStockId::StreetNeg),
        );
        let mean01 = interior_mean_rgb01(&graded, PATCH_W, PATCH_H, PATCH_BORDER);
        let lab = srgb_to_cielab(mean01);
        let c = cielab_chroma(lab);
        let br_diff_lsb = (mean01[2] - mean01[0]) * U8_MAX_F32;
        assert!(
            c < MAX_STREET_NEG_NEAR_BLACK_CHROMA
                && br_diff_lsb <= MAX_STREET_NEG_NEAR_BLACK_BR_DIFF,
            "StreetNeg dyed near-black {patch:?} cyan-teal: C*={c:.2}, B-R={br_diff_lsb:.2} LSB (Lab={lab:?})"
        );
    }

    let mid_shadow_buf = build_solid_rgb8(PATCH_W, PATCH_H, MID_SHADOW_SRGB);
    let mid_shadow_graded = cpu_grade_rgb_reference(
        &mid_shadow_buf,
        PATCH_W,
        PATCH_H,
        &street_recipe,
        Some(FilmStockId::StreetNeg),
    );
    let mid_shadow_mean = interior_mean_rgb01(&mid_shadow_graded, PATCH_W, PATCH_H, PATCH_BORDER);
    assert!(
        mid_shadow_mean[2] > mid_shadow_mean[0],
        "StreetNeg mid-shadows must keep subtle slate-teal character (B > R), got {mid_shadow_mean:?}"
    );

    let tungsten = preset_for_stock(FilmStockId::Tungsten800T).recipe;
    assert!(
        tungsten.grain_color_correlation >= MIN_TUNGSTEN_GRAIN_CORR
            && tungsten.grain_amount <= MAX_TUNGSTEN_GRAIN_AMOUNT,
        "Tungsten800T grain settings out of clean cinema grit range: corr={}, amount={}",
        tungsten.grain_color_correlation,
        tungsten.grain_amount
    );
}

fn assert_stock_black_anchor_and_mid_shadows(
    stock: FilmStockId,
    pure_black_srgb: &[u8],
    black_srgb: &[u8],
    black_raw_plane: &[[f32; 3]],
    mid_raw_plane: &[[f32; 3]],
) {
    let pixel_count = (PATCH_W as usize) * (PATCH_H as usize);
    let mut recipe = preset_for_stock(stock).recipe;
    recipe.grain_amount = 0.0;
    recipe.vignette_amount = 0.0;
    recipe.halation_amount = 0.0;

    let srgb_recipe = recipe.for_rgb_input();
    let graded_pure =
        cpu_grade_rgb_reference(pure_black_srgb, PATCH_W, PATCH_H, &srgb_recipe, Some(stock));
    let l_pure = srgb_to_oklab_cpu(interior_mean_rgb01(
        &graded_pure,
        PATCH_W,
        PATCH_H,
        PATCH_BORDER,
    ))[0];
    assert!(
        l_pure < MAX_PURE_BLACK_OKLAB_L,
        "{stock:?} sRGB pure black lifted to L={l_pure:.4} (>= {MAX_PURE_BLACK_OKLAB_L})"
    );

    let graded_srgb =
        cpu_grade_rgb_reference(black_srgb, PATCH_W, PATCH_H, &srgb_recipe, Some(stock));
    let srgb_mean = interior_mean_rgb01(&graded_srgb, PATCH_W, PATCH_H, PATCH_BORDER);
    let srgb_luma = LUMA_R * srgb_mean[0] + LUMA_G * srgb_mean[1] + LUMA_B * srgb_mean[2];
    let srgb_lab_l = srgb_to_cielab(srgb_mean)[0];
    assert!(
        srgb_luma < MAX_DEEP_BLACK_LUMA_NORM && srgb_lab_l < MAX_DEEP_BLACK_CIELAB_L,
        "{stock:?} sRGB near-black lifted to milky Y={srgb_luma:.4}, L*={srgb_lab_l:.2}"
    );

    let raw_recipe = recipe.for_raw_input();
    let lut = resolve_active_lut(Some(stock)).map(|l| l.floats);
    let mut graded_black_raw = vec![0_u8; pixel_count * RGB_CHANNELS];
    let _b0 = grade_scene_rec2020_plane_into_or_fallback(
        black_raw_plane,
        &mut graded_black_raw,
        (PATCH_W, PATCH_H),
        &raw_recipe,
        lut.as_deref().map(Vec::as_slice),
        Some(stock),
        None,
    );
    let raw_mean = interior_mean_rgb01(&graded_black_raw, PATCH_W, PATCH_H, PATCH_BORDER);
    let raw_luma = LUMA_R * raw_mean[0] + LUMA_G * raw_mean[1] + LUMA_B * raw_mean[2];
    let raw_lab_l = srgb_to_cielab(raw_mean)[0];
    assert!(
        raw_luma < MAX_DEEP_BLACK_LUMA_NORM && raw_lab_l < MAX_DEEP_BLACK_CIELAB_L,
        "{stock:?} RAW black patch lifted to milky Y={raw_luma:.4}, L*={raw_lab_l:.2}"
    );

    let mut graded_mid_raw = vec![0_u8; pixel_count * RGB_CHANNELS];
    let _b1 = grade_scene_rec2020_plane_into_or_fallback(
        mid_raw_plane,
        &mut graded_mid_raw,
        (PATCH_W, PATCH_H),
        &raw_recipe,
        lut.as_deref().map(Vec::as_slice),
        Some(stock),
        None,
    );
    let l_mid_raw = srgb_to_oklab_cpu(interior_mean_rgb01(
        &graded_mid_raw,
        PATCH_W,
        PATCH_H,
        PATCH_BORDER,
    ))[0];
    assert!(
        l_mid_raw >= MIN_OPEN_MID_SHADOW_OKLAB_L,
        "{stock:?} RAW mid-shadows crushed too dark: L={l_mid_raw:.4} (< {MIN_OPEN_MID_SHADOW_OKLAB_L})"
    );

    let cpu_black_raw = cpu_grade_scene_rec2020_plane_with_noise_reference(
        black_raw_plane,
        PATCH_W,
        PATCH_H,
        &raw_recipe,
        Some(stock),
        None,
    );
    let parity = max_u8_diff(&graded_black_raw, &cpu_black_raw);
    assert!(
        parity <= MAX_SCENE_PARITY_LSB,
        "{stock:?} RAW black-anchor GPU vs CPU parity drifted by {parity} LSB"
    );
}

fn assert_standard_rich_neutral_black_anchor(
    pure_black_srgb: &[u8],
    black_srgb: &[u8],
    black_raw_plane: &[[f32; 3]],
) {
    let pixel_count = (PATCH_W as usize) * (PATCH_H as usize);
    let recipe = preset_for_stock(FilmStockId::Standard).recipe;

    let srgb_recipe = recipe.for_rgb_input();
    let graded_pure = cpu_grade_rgb_reference(
        pure_black_srgb,
        PATCH_W,
        PATCH_H,
        &srgb_recipe,
        Some(FilmStockId::Standard),
    );
    let l_pure = srgb_to_oklab_cpu(interior_mean_rgb01(
        &graded_pure,
        PATCH_W,
        PATCH_H,
        PATCH_BORDER,
    ))[0];
    assert!(
        l_pure < MAX_PURE_BLACK_OKLAB_L,
        "Standard sRGB pure black lifted to L={l_pure:.4} (>= {MAX_PURE_BLACK_OKLAB_L})"
    );

    let graded_srgb = cpu_grade_rgb_reference(
        black_srgb,
        PATCH_W,
        PATCH_H,
        &srgb_recipe,
        Some(FilmStockId::Standard),
    );
    let srgb_mean = interior_mean_rgb01(&graded_srgb, PATCH_W, PATCH_H, PATCH_BORDER);
    let srgb_luma = LUMA_R * srgb_mean[0] + LUMA_G * srgb_mean[1] + LUMA_B * srgb_mean[2];
    let srgb_lab = srgb_to_cielab(srgb_mean);
    let srgb_c = cielab_chroma(srgb_lab);
    assert!(
        srgb_luma < MAX_STANDARD_BLACK_LUMA_NORM
            && srgb_lab[0] < MAX_STANDARD_BLACK_CIELAB_L
            && srgb_c < MAX_STANDARD_BLACK_CHROMA,
        "Standard sRGB black card must stay rich & neutral: Y={srgb_luma:.4}, Lab={srgb_lab:?}, C*={srgb_c:.2}"
    );

    let raw_recipe = recipe.for_raw_input();
    let mut graded_raw = vec![0_u8; pixel_count * RGB_CHANNELS];
    let _b = grade_scene_rec2020_plane_into_or_fallback(
        black_raw_plane,
        &mut graded_raw,
        (PATCH_W, PATCH_H),
        &raw_recipe,
        None,
        Some(FilmStockId::Standard),
        None,
    );
    let raw_mean = interior_mean_rgb01(&graded_raw, PATCH_W, PATCH_H, PATCH_BORDER);
    let raw_luma = LUMA_R * raw_mean[0] + LUMA_G * raw_mean[1] + LUMA_B * raw_mean[2];
    let raw_lab = srgb_to_cielab(raw_mean);
    let raw_c = cielab_chroma(raw_lab);
    assert!(
        raw_luma < MAX_STANDARD_BLACK_LUMA_NORM
            && raw_lab[0] < MAX_STANDARD_BLACK_CIELAB_L
            && raw_c < MAX_STANDARD_BLACK_CHROMA,
        "Standard RAW black card must stay rich & neutral: Y={raw_luma:.4}, Lab={raw_lab:?}, C*={raw_c:.2}"
    );

    let cpu_raw = cpu_grade_scene_rec2020_plane_with_noise_reference(
        black_raw_plane,
        PATCH_W,
        PATCH_H,
        &raw_recipe,
        Some(FilmStockId::Standard),
        None,
    );
    let parity = max_u8_diff(&graded_raw, &cpu_raw);
    assert!(
        parity <= MAX_SCENE_PARITY_LSB,
        "Standard RAW black-anchor GPU vs CPU parity drifted by {parity} LSB"
    );
}

#[test]
fn nostalgic_sun_and_sunday_morning_preserve_deep_black_anchor_and_luminous_mid_shadows() {
    let pixel_count = (PATCH_W as usize) * (PATCH_H as usize);
    let black_raw_plane = vec![DEEP_BLACK_LINEAR; pixel_count];
    let mid_raw_plane = vec![MID_SHADOW_LINEAR; pixel_count];
    let pure_black_srgb = build_solid_rgb8(PATCH_W, PATCH_H, PURE_BLACK_SRGB);
    let black_srgb = build_solid_rgb8(PATCH_W, PATCH_H, BLACK_TRAP_SRGB);

    for stock in [FilmStockId::NostalgicSun, FilmStockId::SundayMorning] {
        assert_stock_black_anchor_and_mid_shadows(
            stock,
            &pure_black_srgb,
            &black_srgb,
            &black_raw_plane,
            &mid_raw_plane,
        );
    }
    assert_standard_rich_neutral_black_anchor(&pure_black_srgb, &black_srgb, &black_raw_plane);
}
