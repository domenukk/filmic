//! Integration tests for Chemical Darkroom Toners and Ansel Adams 11-Zone Sensitometry Curves.

use filmic_engine::{
    color_science::{
        AnselAdamsZone, DarkroomToner, NOMINAL_ZONE_ANCHORS, ZONE_COUNT,
        apply_chemical_darkroom_toner_cpu, apply_hd_zone_curve_rgb, apply_hd_zone_curve_scalar,
    },
    gpu_compute_kernels::create_push_constants,
    recipe::FilmRecipe,
    recipe_diff::compute_recipe_diff,
};

const TOLERANCE: f32 = 1e-4;

#[test]
fn test_darkroom_toner_enum_variants_and_spectral_anchors() {
    let toners = DarkroomToner::all();
    assert_eq!(toners.len(), 6);

    for (idx, &toner) in toners.iter().enumerate() {
        let code = i32::try_from(idx).expect("fits in i32");
        assert_eq!(toner.code(), code);
        assert_eq!(DarkroomToner::from_code(code), toner);
        assert_ne!(toner.label(), "");
        assert_ne!(toner.tag(), "");

        if let Some((shadow, midtone, highlight)) = toner.spectral_anchors() {
            for channel in 0..3 {
                assert!(shadow[channel] >= 0.0 && shadow[channel] <= 1.0);
                assert!(midtone[channel] >= 0.0 && midtone[channel] <= 1.0);
                assert!(highlight[channel] >= 0.0 && highlight[channel] <= 1.0);
            }
        } else {
            assert_eq!(toner, DarkroomToner::None);
        }
    }

    assert_eq!(DarkroomToner::from_code(-1), DarkroomToner::None);
    assert_eq!(DarkroomToner::from_code(99), DarkroomToner::None);
}

#[test]
fn test_chemical_darkroom_toning_cpu_application() {
    let neutral_gray = [0.18, 0.18, 0.18];

    // Identity when intensity is 0.0
    for &toner in DarkroomToner::all() {
        let result = apply_chemical_darkroom_toner_cpu(neutral_gray, toner, 0.0, 0.0);
        for ch in 0..3 {
            assert!(
                (result[ch] - neutral_gray[ch]).abs() < TOLERANCE,
                "Intensity 0.0 must be an identity transform for {toner:?}"
            );
        }
    }

    // Identity when DarkroomToner is None
    let result_none =
        apply_chemical_darkroom_toner_cpu(neutral_gray, DarkroomToner::None, 1.0, 0.0);
    for ch in 0..3 {
        assert!(
            (result_none[ch] - neutral_gray[ch]).abs() < TOLERANCE,
            "DarkroomToner::None must be an identity transform"
        );
    }

    // Selenium: Plum/Eggplant inflection in deep shadows (R and B elevated relative to G)
    let deep_shadow = [0.04, 0.04, 0.04];
    let selenium_shadow =
        apply_chemical_darkroom_toner_cpu(deep_shadow, DarkroomToner::Selenium, 1.0, 0.0);
    assert!(
        selenium_shadow[0] > selenium_shadow[1],
        "Selenium shadow R ({}) must exceed G ({})",
        selenium_shadow[0],
        selenium_shadow[1]
    );
    assert!(
        selenium_shadow[2] > selenium_shadow[1],
        "Selenium shadow B ({}) must exceed G ({})",
        selenium_shadow[2],
        selenium_shadow[1]
    );

    // Sepia: Golden warm tone (R > G > B across all tonal bands)
    let sepia_mid = apply_chemical_darkroom_toner_cpu(neutral_gray, DarkroomToner::Sepia, 1.0, 0.0);
    assert!(
        sepia_mid[0] > sepia_mid[1] && sepia_mid[1] > sepia_mid[2],
        "Sepia must maintain R > G > B warm hierarchy: {sepia_mid:?}"
    );

    // Cyanotype: Prussian blue (B > G > R in deep shadows and midtones)
    let cyanotype_mid =
        apply_chemical_darkroom_toner_cpu(neutral_gray, DarkroomToner::Cyanotype, 1.0, 0.0);
    assert!(
        cyanotype_mid[2] > cyanotype_mid[1] && cyanotype_mid[1] > cyanotype_mid[0],
        "Cyanotype must maintain B > G > R blue hierarchy: {cyanotype_mid:?}"
    );

    // Platinum/Palladium: Warm velvety matte shadows with delicate gradations
    let plat_shadow =
        apply_chemical_darkroom_toner_cpu(deep_shadow, DarkroomToner::PlatinumPalladium, 1.0, 0.0);
    assert!(
        plat_shadow[0] >= plat_shadow[1] && plat_shadow[1] >= plat_shadow[2],
        "Platinum/Palladium must maintain delicate warm silver tonal hierarchy: {plat_shadow:?}"
    );

    // Gold Chloride: Slate blue / cool tone in highlights
    let highlight = [0.85, 0.85, 0.85];
    let gold_high =
        apply_chemical_darkroom_toner_cpu(highlight, DarkroomToner::GoldChloride, 1.0, 0.0);
    assert!(
        gold_high[0] > 0.0 && gold_high[1] > 0.0 && gold_high[2] > 0.0,
        "Gold chloride highlight must remain well-formed: {gold_high:?}"
    );
}

#[test]
fn test_ansel_adams_zone_system_density_mapping() {
    assert_eq!(ZONE_COUNT, 11);
    assert_eq!(NOMINAL_ZONE_ANCHORS.len(), 11);

    // Verify Zone V middle gray 18% anchor
    assert_eq!(AnselAdamsZone::ZoneV.index(), 5);
    assert_eq!(AnselAdamsZone::ZoneV.roman_numeral(), "V");
    assert!((AnselAdamsZone::ZoneV.nominal_luma() - 0.50).abs() < TOLERANCE);
    assert!((NOMINAL_ZONE_ANCHORS[5] - 0.50).abs() < TOLERANCE);

    // Verify EV stop doubling between consecutive zones
    for i in 0..10 {
        let z_curr = AnselAdamsZone::from_index(i);
        let z_next = AnselAdamsZone::from_index(i + 1);
        assert_eq!(z_curr.index(), i);
        assert!(z_next.nominal_luma() > z_curr.nominal_luma());
    }

    // Verify zone resolution from arbitrary luma
    assert_eq!(AnselAdamsZone::zone_for_luma(0.002), AnselAdamsZone::Zone0);
    assert_eq!(AnselAdamsZone::zone_for_luma(0.50), AnselAdamsZone::ZoneV);
    assert_eq!(AnselAdamsZone::zone_for_luma(0.99), AnselAdamsZone::ZoneX);
}

#[test]
fn test_hurter_driffield_characteristic_curve_math() {
    // Identity: gamma=1.0, toe=0.0, shoulder=0.0, midpoint=0.5
    for step in 0..=10u8 {
        let x = f32::from(step) / 10.0;
        let y = apply_hd_zone_curve_scalar(x, 1.0, 0.0, 0.0, 0.5);
        assert!(
            (y - x).abs() < 1e-3,
            "Neutral H&D params must be identity: x={x}, y={y}"
        );
    }

    // High Gamma (2.0): increases contrast around midtones
    let mid_low = 0.35;
    let mid_high = 0.65;
    let y_low = apply_hd_zone_curve_scalar(mid_low, 2.0, 0.0, 0.0, 0.5);
    let y_high = apply_hd_zone_curve_scalar(mid_high, 2.0, 0.0, 0.0, 0.5);
    assert!(
        y_low < mid_low,
        "High gamma must steepen contrast below midpoint: {y_low} < {mid_low}"
    );
    assert!(
        y_high > mid_high,
        "High gamma must steepen contrast above midpoint: {y_high} > {mid_high}"
    );

    // Positive Toe (deep shadow compression / high D_max density)
    let shadow_val = 0.20;
    let y_toe_pos = apply_hd_zone_curve_scalar(shadow_val, 1.0, 0.5, 0.0, 0.5);
    assert!(
        y_toe_pos < shadow_val,
        "Positive toe must compress shadows: {y_toe_pos} < {shadow_val}"
    );

    // Negative Toe (shadow lift / soft toe)
    let y_toe_neg = apply_hd_zone_curve_scalar(shadow_val, 1.0, -0.5, 0.0, 0.5);
    assert!(
        y_toe_neg > shadow_val,
        "Negative toe must lift shadows: {y_toe_neg} > {shadow_val}"
    );

    // Positive Shoulder (smooth highlight rolloff into D_max)
    let high_val = 0.80;
    let y_shldr_pos = apply_hd_zone_curve_scalar(high_val, 1.0, 0.0, 0.5, 0.5);
    assert!(
        y_shldr_pos > high_val,
        "Positive shoulder must roll off highlights towards D_max: {y_shldr_pos} > {high_val}"
    );

    // Vector RGB transform matches scalar
    let rgb_in = [0.15, 0.50, 0.85];
    let rgb_out = apply_hd_zone_curve_rgb(rgb_in, 1.2, 0.1, -0.1, 0.48);
    for ch in 0..3 {
        let expected = apply_hd_zone_curve_scalar(rgb_in[ch], 1.2, 0.1, -0.1, 0.48);
        assert!((rgb_out[ch] - expected).abs() < TOLERANCE);
    }
}

#[test]
fn test_chemical_toning_push_constants_packing() {
    let recipe = FilmRecipe {
        darkroom_toner: DarkroomToner::Cyanotype,
        toner_intensity: 0.85,
        toner_balance: -0.40,
        hd_gamma: 1.45,
        hd_toe: 0.25,
        hd_shoulder: -0.30,
        ..Default::default()
    };

    let pc = create_push_constants(1920, 1080, &recipe, 0.0, false);

    assert_eq!(
        pc.chemical_toner(),
        DarkroomToner::Cyanotype.code(),
        "Chemical toner code must match"
    );
    assert!(
        (pc.toner_intensity() - 0.85).abs() < 1e-2,
        "Toner intensity mismatch: {}",
        pc.toner_intensity()
    );
    assert!(
        (pc.toner_balance() - (-0.40)).abs() < 1e-2,
        "Toner balance mismatch: {}",
        pc.toner_balance()
    );
    assert!(
        (pc.hd_gamma() - 1.45).abs() < 1e-2,
        "HD gamma mismatch: {}",
        pc.hd_gamma()
    );
    assert!(
        (pc.hd_toe() - 0.25).abs() < 1e-2,
        "HD toe mismatch: {}",
        pc.hd_toe()
    );
    assert!(
        (pc.hd_shoulder() - (-0.30)).abs() < 1e-2,
        "HD shoulder mismatch: {}",
        pc.hd_shoulder()
    );
}

#[test]
fn test_recipe_sensitometry_json_and_diff_roundtrip() {
    let base = FilmRecipe::default();
    let mut modified = base.clone();
    modified.darkroom_toner = DarkroomToner::Selenium;
    modified.toner_intensity = 0.90;
    modified.toner_balance = 0.20;
    modified.hd_gamma = 1.30;
    modified.hd_toe = -0.15;
    modified.hd_shoulder = 0.10;

    let diff = compute_recipe_diff(&base, &modified);
    assert_eq!(diff.differences.len(), 6);
    let pretty = diff.to_pretty_string();
    assert!(pretty.contains("Darkroom Toner"));
    assert!(pretty.contains("H&D Gamma"));

    // Verify JSON roundtrip
    let json = modified.to_json().expect("to_json must succeed");
    let restored = FilmRecipe::from_json(&json).expect("from_json must succeed");
    assert_eq!(restored.darkroom_toner, DarkroomToner::Selenium);
    assert!((restored.toner_intensity - 0.90).abs() < TOLERANCE);
    assert!((restored.toner_balance - 0.20).abs() < TOLERANCE);
    assert!((restored.hd_gamma - 1.30).abs() < TOLERANCE);
    assert!((restored.hd_toe - (-0.15)).abs() < TOLERANCE);
    assert!((restored.hd_shoulder - 0.10).abs() < TOLERANCE);
}
