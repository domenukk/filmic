use super::*;
use crate::{
    presets::{FilmStockId, get_preset_lut_33, preset_for_stock},
    recipe::{FilmRecipe, MonoContrastFilter},
};

#[test]
fn test_mono_contrast_filter_red_darkens_blue_sky_and_preserves_neutral_gray() {
    // 3 pixels: [Blue sky (40, 120, 240), Warm red (230, 50, 40), Neutral gray (128, 128, 128)]
    let patches: [u8; 9] = [40, 120, 240, 230, 50, 40, 128, 128, 128];
    let mut base_recipe = preset_for_stock(FilmStockId::ClassicBw).recipe;
    base_recipe.is_raw = crate::recipe::RecipeInputDomain::Rgb;
    base_recipe.grain_amount = 0.0;
    base_recipe.vignette_amount = 0.0;

    let mut none_recipe = base_recipe.clone();
    none_recipe.mono_contrast_filter = MonoContrastFilter::None;
    let none_out = cpu_grade_rgb_reference(&patches, 3, 1, &none_recipe, None);

    let mut red_recipe = base_recipe.clone();
    red_recipe.mono_contrast_filter = MonoContrastFilter::Red;
    let red_out = cpu_grade_rgb_reference(&patches, 3, 1, &red_recipe, None);

    // Red filter (#25) must measurably darken the blue patch vs None
    assert!(
        red_out[0] + 25 < none_out[0],
        "Expected Red filter to darken blue patch: red_out={} vs none_out={}",
        red_out[0],
        none_out[0]
    );
    // Red filter (#25) must measurably brighten the red patch vs None
    assert!(
        red_out[3] > none_out[3] + 25,
        "Expected Red filter to brighten red patch: red_out={} vs none_out={}",
        red_out[3],
        none_out[3]
    );
    // Neutral gray patch (128, 128, 128) must remain invariant across all 5 filters
    for &filter in MonoContrastFilter::all() {
        let mut r = base_recipe.clone();
        r.mono_contrast_filter = filter;
        let out = cpu_grade_rgb_reference(&patches, 3, 1, &r, None);
        assert!(
            out[6].abs_diff(none_out[6]) <= 1,
            "Neutral gray must remain invariant for {filter:?}: got {}, expected {}",
            out[6],
            none_out[6]
        );
    }
}

#[test]
fn test_raw_mode_applies_linear_exposure_wb_and_matrix_before_tonemap() {
    // 1. Two bright scene-linear patches (153/255 = 0.60 and 230/255 = 0.90) pushed by +1.0 EV:
    // linear values become 1.20 and 1.80 (> 1.0). Because raw_tone_reference_scalar runs
    // AFTER linear exposure without premature [0, 1] clamping, the brighter patch must stay
    // strictly brighter than the dimmer patch after AgX tonemapping.
    let linear_patches: [u8; 6] = [153, 153, 153, 230, 230, 230];
    let mut raw_recipe = FilmRecipe::default().for_raw_input();
    raw_recipe.exposure_compensation = 1.0;
    raw_recipe.grain_amount = 0.0;
    raw_recipe.vignette_amount = 0.0;

    let out = cpu_grade_rgb_reference(&linear_patches, 2, 1, &raw_recipe, None);
    assert!(
        out[3] > out[0],
        "RAW linear +1 EV highlights > 1.0 must preserve monotonic separation in AgX tonemap: patch0={} patch1={}",
        out[0],
        out[3]
    );

    // 2. Verify white balance (awb) is applied BEFORE the 4x4 color matrix:
    // At temperature = 2750K (temp_ratio = 0.5, warm_gain = 0.5^0.22 ≈ 0.8586),
    // awb = [0.8586, 1.0, 1.1647], so [116, 100, 86] becomes neutral [100, 100, 100] after awb.
    // A channel-swapping row-stochastic matrix (R_out = G_in, G_out = B_in, B_out = R_in) must
    // preserve that neutrality [v, v, v] (whereas matrix-before-WB would skew to [86, 86, 135]).
    let wb_patch: [u8; 3] = [116, 100, 86];
    let mut wb_recipe = FilmRecipe::default().for_raw_input();
    wb_recipe.smart_awb = false;
    wb_recipe.temperature = 2750.0;
    wb_recipe.grain_amount = 0.0;
    wb_recipe.vignette_amount = 0.0;
    wb_recipe.color_matrix = vec![
        0.0, 1.0, 0.0, 0.0, // R_out = G_in
        0.0, 0.0, 1.0, 0.0, // G_out = B_in
        1.0, 0.0, 0.0, 0.0, // B_out = R_in
        0.0, 0.0, 0.0, 1.0,
    ];
    let wb_out = cpu_grade_rgb_reference(&wb_patch, 1, 1, &wb_recipe, None);
    assert!(
        wb_out[0].abs_diff(wb_out[1]) <= 1 && wb_out[1].abs_diff(wb_out[2]) <= 1,
        "White-balanced neutral patch must remain neutral after row-stochastic matrix: {wb_out:?}"
    );

    // 3. Also verify RAW LOG_MODE_ENCODE (log_mode = 1) applies white balance BEFORE the 4x4
    // color matrix before encoding into log2(c + 1):
    let mut log_wb_recipe = wb_recipe;
    log_wb_recipe.log_mode = crate::recipe::SensorLogMode::FilmicLog2;
    let log_wb_out = cpu_grade_rgb_reference(&wb_patch, 1, 1, &log_wb_recipe, None);
    assert!(
        log_wb_out[0].abs_diff(log_wb_out[1]) <= 1
            && log_wb_out[1].abs_diff(log_wb_out[2]) <= 1
            && log_wb_out[0] > 0,
        "RAW LOG_MODE_ENCODE white-balanced neutral patch must remain neutral after row-stochastic matrix: {log_wb_out:?}"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn test_mono_contrast_filter_gpu_cpu_parity_on_classic_bw() {
    let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
        return;
    };

    // 4x1 test strip: Blue sky, Foliage green, Warm red, Mid gray
    let input_rgb: [u8; 12] = [40, 120, 240, 50, 200, 60, 230, 55, 45, 128, 128, 128];
    let lut_33 = get_preset_lut_33(FilmStockId::ClassicBw);

    let mut base_recipe = preset_for_stock(FilmStockId::ClassicBw).recipe;
    base_recipe.is_raw = crate::recipe::RecipeInputDomain::Rgb;
    base_recipe.grain_amount = 0.0;
    base_recipe.vignette_amount = 0.0;

    for &filter in MonoContrastFilter::all() {
        let mut recipe = base_recipe.clone();
        recipe.mono_contrast_filter = filter;

        let cpu_out =
            cpu_grade_rgb_reference(&input_rgb, 4, 1, &recipe, Some(FilmStockId::ClassicBw));
        let gpu_out = pipeline
            .process_rgb(
                &input_rgb,
                4,
                1,
                &recipe,
                lut_33.as_deref().map(Vec::as_slice),
            )
            .expect("GPU process_rgb should succeed for MonoContrastFilter parity");

        for (idx, (&c, &g)) in cpu_out.iter().zip(gpu_out.iter()).enumerate() {
            assert!(
                c.abs_diff(g) <= 2,
                "GPU/CPU parity mismatch for {filter:?} at byte {idx}: cpu={c}, gpu={g}"
            );
        }
    }

    // Also verify GPU vs CPU parity on RAW LOG_MODE_ENCODE with white balance + channel-swapping matrix
    let wb_patch: [u8; 3] = [116, 100, 86];
    let mut raw_log_recipe = FilmRecipe::default().for_raw_input();
    raw_log_recipe.log_mode = crate::recipe::SensorLogMode::FilmicLog2;
    raw_log_recipe.smart_awb = false;
    raw_log_recipe.temperature = 2750.0;
    raw_log_recipe.grain_amount = 0.0;
    raw_log_recipe.vignette_amount = 0.0;
    raw_log_recipe.color_matrix = vec![
        0.0, 1.0, 0.0, 0.0, // R_out = G_in
        0.0, 0.0, 1.0, 0.0, // G_out = B_in
        1.0, 0.0, 0.0, 0.0, // B_out = R_in
        0.0, 0.0, 0.0, 1.0,
    ];
    let cpu_log_out = cpu_grade_rgb_reference(&wb_patch, 1, 1, &raw_log_recipe, None);
    let gpu_log_out = pipeline
        .process_rgb(&wb_patch, 1, 1, &raw_log_recipe, None)
        .expect("GPU process_rgb should succeed for RAW LOG_MODE_ENCODE");
    assert!(
        gpu_log_out[0].abs_diff(gpu_log_out[1]) <= 1
            && gpu_log_out[1].abs_diff(gpu_log_out[2]) <= 1,
        "GPU RAW LOG_MODE_ENCODE must apply white balance before color_matrix: {gpu_log_out:?}"
    );
    for (idx, (&c, &g)) in cpu_log_out.iter().zip(gpu_log_out.iter()).enumerate() {
        assert!(
            c.abs_diff(g) <= 2,
            "GPU/CPU RAW LOG_MODE_ENCODE parity mismatch at byte {idx}: cpu={c}, gpu={g}"
        );
    }
}

#[test]
fn test_cpu_smart_exposure_smart_awb_and_film_stock_lut_resolution() {
    let dark_16x16 = vec![12u8; 16 * 16 * 3];
    let dark_17x16 = vec![12u8; 17 * 16 * 3];
    let recipe_smart = FilmRecipe {
        smart_exposure: true,
        smart_awb: true,
        face_priority_weight: 1.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let graded_256 = cpu_grade_rgb_reference(&dark_16x16, 16, 16, &recipe_smart, None);
    let graded_272 = cpu_grade_rgb_reference(&dark_17x16, 17, 16, &recipe_smart, None);
    assert!(
        graded_256[0].abs_diff(graded_272[0]) <= 1,
        "CPU reference must have zero <=256px smart_exposure discontinuity: 256px={} vs 272px={}",
        graded_256[0],
        graded_272[0]
    );

    // Manual temperature vs smart_awb shift routing remains deterministic across patch sizes.
    let warm_rgb = [150_u8, 135, 115].repeat(8 * 8);
    let manual_wb = FilmRecipe {
        smart_awb: false,
        temperature: 4200.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let auto_wb = FilmRecipe {
        smart_awb: true,
        awb_shift_kelvin: 0.0,
        temperature: 4200.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let graded_manual = cpu_grade_rgb_reference(&warm_rgb, 8, 8, &manual_wb, None);
    let graded_auto = cpu_grade_rgb_reference(&warm_rgb, 8, 8, &auto_wb, None);
    assert_ne!(
        graded_manual, graded_auto,
        "smart_awb=true must route through awb_shift_kelvin rather than manual temperature"
    );

    // Built-in film_stock name resolution when stock_id is None
    let mid_rgb = vec![128u8; 4 * 4 * 3];
    let recipe_named = FilmRecipe {
        film_stock: Some(FilmStockId::ClassicBw),
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default()
    };
    let by_name = cpu_grade_rgb_reference(&mid_rgb, 4, 4, &recipe_named, None);
    let by_id =
        cpu_grade_rgb_reference(&mid_rgb, 4, 4, &recipe_named, Some(FilmStockId::ClassicBw));
    assert_eq!(by_name, by_id);
}

#[test]
fn test_waveform_preview_overlay_preserves_clean_bottom_frame() {
    let mut rgb = vec![128u8; 16 * 20 * 3];
    let recipe = FilmRecipe {
        overlays: crate::recipe::MonitoringOverlays {
            waveform_enabled: true,
            false_color_enabled: false,
            zebra_stripes_enabled: false,
        },
        peaking_sensitivity: 0.0,
        ..FilmRecipe::default()
    };
    apply_preview_overlays_in_place(&mut rgb, 16, 20, &recipe);
    let green_trace_pixels = rgb
        .as_chunks::<RGB_CHANNELS>()
        .0
        .iter()
        .filter(|px| px[0] == 0 && px[1] == u8::MAX && px[2] == 0)
        .count();
    assert_eq!(
        green_trace_pixels, 0,
        "waveform_enabled must never burn green bottom-strip contour pixels into preview frames"
    );
}

#[test]
fn test_bw_film_stocks_apply_distinct_spectral_color_matrix_when_filter_is_none() {
    // Pure red patch (240, 20, 20): Iron & Silver has higher red weight (0.40) than Classic B&W (0.299)
    // and Faded Newsprint (0.33). Make curves/contrast identical so only color_matrix differs.
    let red_patch: [u8; 3] = [240, 20, 20];
    let mut iron_recipe = FilmRecipe {
        saturation: 0.0,
        mono_contrast_filter: MonoContrastFilter::None,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        color_matrix: preset_for_stock(FilmStockId::IronAndSilver)
            .recipe
            .color_matrix,
        ..FilmRecipe::default()
    };
    iron_recipe.is_raw = crate::recipe::RecipeInputDomain::Rgb;

    let mut classic_recipe = iron_recipe.clone();
    classic_recipe.color_matrix = preset_for_stock(FilmStockId::ClassicBw).recipe.color_matrix;

    let iron_out = cpu_grade_rgb_reference(&red_patch, 1, 1, &iron_recipe, None);
    let classic_out = cpu_grade_rgb_reference(&red_patch, 1, 1, &classic_recipe, None);

    assert_eq!(iron_out[0], iron_out[1]);
    assert_eq!(iron_out[1], iron_out[2]);
    assert!(
        iron_out[0] > classic_out[0] + 10,
        "Iron & Silver (0.40 R weight) must render pure red brighter than Classic B&W (0.299 R weight): iron={} vs classic={}",
        iron_out[0],
        classic_out[0]
    );
}

#[test]
fn test_smooth_gaussian_row_cache_is_bit_identical_to_uncached() {
    use crate::cpu_reference_spatial::{
        CpuGrainParams, GrainRowCache, SmoothGaussianRowCache, apply_cpu_film_grain_pixel,
        apply_cpu_film_grain_pixel_cached, sample_smooth_gaussian_cached,
        sample_smooth_gaussian_cpu,
    };

    let scales = [0.22_f32, 0.425_f32, 0.625_f32, 1.0_f32];
    let time_sec = 1.375_f32;
    for &scale in &scales {
        for py in 0..8_u16 {
            let mut cache = SmoothGaussianRowCache::default();
            let pos_y = f32::from(py) * scale;
            for px in 0..128_u16 {
                let pos_x = f32::from(px) * scale;
                let cached = sample_smooth_gaussian_cached(pos_x, pos_y, time_sec, &mut cache);
                let uncached = sample_smooth_gaussian_cpu(pos_x, pos_y, time_sec);
                assert_eq!(
                    cached.to_bits(),
                    uncached.to_bits(),
                    "0.0 ULP bit-identity required at scale={scale}, px={px}, py={py}: cached={cached} vs uncached={uncached}"
                );
            }
        }
    }

    for py in 0..4_usize {
        let mut grain_cache = GrainRowCache::default();
        let params = CpuGrainParams::from_coord_scale(0.5, 0.45, 0.75, 0.82, time_sec);
        for px in 0..64_usize {
            let in_rgb = [0.42_f32, 0.51_f32, 0.38_f32];
            let cached_rgb =
                apply_cpu_film_grain_pixel_cached(in_rgb, (px, py), params, &mut grain_cache);
            let uncached_rgb = apply_cpu_film_grain_pixel(
                in_rgb,
                (px, py),
                0.5,
                params.amount,
                params.roughness,
                params.color_correlation,
                params.time_sec,
            );
            for ch in 0..3 {
                assert_eq!(
                    cached_rgb[ch].to_bits(),
                    uncached_rgb[ch].to_bits(),
                    "Grain pixel channel {ch} must be bit-identical at ({px}, {py})"
                );
            }
        }
    }
}

#[test]
fn test_display_referred_exposure_scales_in_linear_light_with_gpu_parity() {
    const MID_GRAY: u8 = 128;
    const EV_MINUS_THIRD: f32 = -0.33;
    const EV_PLUS_THIRD: f32 = 0.33;
    const PATCH_DIM: u32 = 8;
    const MAX_LSB_PARITY: u8 = 2;

    let pixel_count = (PATCH_DIM * PATCH_DIM) as usize;
    let mut flat = vec![MID_GRAY; pixel_count * 3];
    for px in flat.as_chunks_mut::<3>().0 {
        px.copy_from_slice(&[MID_GRAY, MID_GRAY, MID_GRAY]);
    }

    for (ev, lo_u8, hi_u8) in [
        (EV_MINUS_THIRD, 111_u8, 120_u8),
        (EV_PLUS_THIRD, 138_u8, 148_u8),
    ] {
        let mut recipe = FilmRecipe {
            exposure_compensation: ev,
            grain_amount: 0.0,
            vignette_amount: 0.0,
            ..FilmRecipe::default()
        };
        recipe.is_raw = crate::recipe::RecipeInputDomain::Rgb;

        let cpu_out = cpu_grade_rgb_reference(&flat, PATCH_DIM, PATCH_DIM, &recipe, None);
        let center_off = ((PATCH_DIM / 2) * PATCH_DIM + (PATCH_DIM / 2)) as usize * 3;
        let cpu_ch = cpu_out[center_off];
        assert!(
            (lo_u8..=hi_u8).contains(&cpu_ch),
            "display-referred {ev:+.2} EV on mid-gray 128 must scale in linear light into [{lo_u8}..={hi_u8}], got {cpu_ch}"
        );

        #[cfg(not(target_arch = "wasm32"))]
        if let Ok((gpu_out, _backend)) = std::panic::catch_unwind(|| {
            crate::pipeline::grading::grade_rgb_or_fallback(
                &flat, PATCH_DIM, PATCH_DIM, &recipe, None, None,
            )
        }) {
            let gpu_ch = gpu_out[center_off];
            assert!(
                gpu_ch.abs_diff(cpu_ch) <= MAX_LSB_PARITY,
                "GPU/CPU parity mismatch at {ev:+.2} EV: gpu={gpu_ch}, cpu={cpu_ch}"
            );
        }
    }
}

fn build_scope_test_chart(width: u32, height: u32) -> Vec<u8> {
    let (cols, rows) = (width as usize, height as usize);
    let mut rgb = vec![0_u8; cols * rows * 3];
    for py in 0..rows {
        for px in 0..cols {
            let off = (py * cols + px) * 3;
            let red = u8::try_from((px * 255) / cols.saturating_sub(1).max(1)).unwrap_or(0);
            let grn = u8::try_from((py * 255) / rows.saturating_sub(1).max(1)).unwrap_or(0);
            let blu =
                u8::try_from(((px * 3 + py * 5) * 255) / ((cols + rows) * 4).max(1)).unwrap_or(0);
            rgb[off..off + 3].copy_from_slice(&[red, grn, blu]);
        }
    }
    rgb
}

fn mean_abs_lsb_diff(lhs: &[u8], rhs: &[u8]) -> f64 {
    assert_eq!(lhs.len(), rhs.len());
    let total: u64 = lhs
        .iter()
        .zip(rhs.iter())
        .map(|(&a, &b)| u64::from(a.abs_diff(b)))
        .sum();
    #[expect(
        clippy::cast_precision_loss,
        reason = "test thumbnail byte counts fit losslessly in f64"
    )]
    {
        (total as f64) / (lhs.len() as f64)
    }
}

#[test]
fn test_scope_lut_17_matches_direct_point_grade_across_stocks_wheels_slices_and_vignette() {
    use crate::{
        presets::preset_for_stock,
        recipe::{ColorBalanceThreeWay, TargetedColorSlice},
    };

    const THUMB_W: u32 = 120;
    const THUMB_H: u32 = 160;
    const MAX_MEAN_ABS_LSB: f64 = 1.5;

    let src = build_scope_test_chart(THUMB_W, THUMB_H);
    let mut lut_out = vec![0_u8; src.len()];
    let mut ref_out = vec![0_u8; src.len()];

    for stock in [
        FilmStockId::Tungsten800T,
        FilmStockId::Golden200,
        FilmStockId::Chrome64,
        FilmStockId::ClassicBw,
    ] {
        let recipe = preset_for_stock(stock)
            .recipe
            .for_live_scope_thumbnail()
            .without_preview_overlays()
            .for_rgb_input();
        let lut_arc = crate::presets::resolve_recipe_active_lut(&recipe, Some(stock));
        let lut_slice = lut_arc.as_ref().map(|l| l.floats.as_slice());

        cpu_grade_rgb_scope_fast_into(
            &src,
            &mut lut_out,
            THUMB_W,
            THUMB_H,
            &recipe,
            lut_slice,
            Some(stock),
        );
        dispatch::cpu_grade_rgb_scope_direct_into(
            &src,
            &mut ref_out,
            THUMB_W,
            THUMB_H,
            &recipe,
            lut_slice,
            Some(stock),
        );
        let mad = mean_abs_lsb_diff(&lut_out, &ref_out);
        assert!(
            mad < MAX_MEAN_ABS_LSB,
            "17^3 scope LUT mean abs diff for {stock:?} must be < {MAX_MEAN_ABS_LSB} LSB, got {mad:.3}"
        );
    }

    // Also verify fused 3-way color wheels + targeted OKLCH slice + stronger radial vignette.
    let mut styled = preset_for_stock(FilmStockId::Tungsten800T)
        .recipe
        .for_live_scope_thumbnail()
        .without_preview_overlays()
        .for_rgb_input();
    styled.vignette_amount = 0.35;
    styled.color_balance_three_way = ColorBalanceThreeWay {
        shadow_luma: -0.08,
        midtone_hue_deg: 34.0,
        midtone_saturation: 0.28,
        midtone_luma: 0.05,
        highlight_luma: 0.06,
    };
    styled.color_slices = vec![TargetedColorSlice {
        target_hue_deg: 220.0,
        target_chroma: 0.14,
        target_lightness: 0.55,
        smoothness_deg: 36.0,
        hue_shift_deg: -12.0,
        saturation_delta: 0.25,
        lightness_delta: -0.08,
        uniformity: 0.30,
        isolate_range_preview: false,
    }];
    cpu_grade_rgb_scope_fast_into(
        &src,
        &mut lut_out,
        THUMB_W,
        THUMB_H,
        &styled,
        None,
        Some(FilmStockId::Tungsten800T),
    );
    dispatch::cpu_grade_rgb_scope_direct_into(
        &src,
        &mut ref_out,
        THUMB_W,
        THUMB_H,
        &styled,
        None,
        Some(FilmStockId::Tungsten800T),
    );
    let styled_mad = mean_abs_lsb_diff(&lut_out, &ref_out);
    assert!(
        styled_mad < MAX_MEAN_ABS_LSB,
        "17^3 scope LUT with 3-way wheels + slice + vignette must be < {MAX_MEAN_ABS_LSB} LSB, got {styled_mad:.3}"
    );
}

fn build_warm_cool_test_luts<const DIM: usize>() -> (Vec<f32>, Vec<f32>) {
    let len = DIM * DIM * DIM * 4;
    let max_idx = f32::from(u8::try_from(DIM - 1).unwrap_or(1));
    let mut warm_lut = vec![0.0_f32; len];
    let mut cool_lut = vec![0.0_f32; len];
    for bz in 0..DIM {
        for gy in 0..DIM {
            for rx in 0..DIM {
                let idx = ((bz * DIM + gy) * DIM + rx) * 4;
                let rf = f32::from(u8::try_from(rx).unwrap_or(0)) / max_idx;
                let gf = f32::from(u8::try_from(gy).unwrap_or(0)) / max_idx;
                let bf = f32::from(u8::try_from(bz).unwrap_or(0)) / max_idx;
                warm_lut[idx..idx + 4].copy_from_slice(&[(rf * 1.15).min(1.0), gf, bf * 0.75, 1.0]);
                cool_lut[idx..idx + 4].copy_from_slice(&[rf * 0.75, gf, (bf * 1.15).min(1.0), 1.0]);
            }
        }
    }
    (warm_lut, cool_lut)
}

#[test]
fn test_scope_lut_17_cache_reuses_across_telemetry_and_invalidates_on_recipe_or_lut_change() {
    use crate::{
        color_science::LutColorSpace,
        presets::{ActiveCustomLut, preset_for_stock, with_scoped_custom_lut},
    };

    const DIM: u32 = 32;
    const CUSTOM_LUT_DIM: usize = 17;

    let src = build_scope_test_chart(DIM, DIM);
    let mut out_a = vec![0_u8; src.len()];
    let mut out_b = vec![0_u8; src.len()];

    let mut base = preset_for_stock(FilmStockId::Tungsten800T)
        .recipe
        .for_live_scope_thumbnail()
        .without_preview_overlays()
        .for_rgb_input();
    base.exposure_compensation = 0.137_9;
    cpu_grade_rgb_scope_fast_into(
        &src,
        &mut out_a,
        DIM,
        DIM,
        &base,
        None,
        Some(FilmStockId::Tungsten800T),
    );
    assert!(scope_lut::is_scope_lut_cached_for_test(
        &base,
        None,
        Some(FilmStockId::Tungsten800T),
    ));

    // Changing time, ISO, shutter, horizon/keystone, or vignette MUST hit the exact cached entry.
    let telemetry_tick = FilmRecipe {
        time: 42.75,
        iso: 3200,
        exposure_time_ns: 8_000_000,
        horizon_roll_deg: 3.5,
        keystone_pitch: 0.12,
        keystone_yaw: -0.08,
        vignette_amount: 0.25,
        ..base.clone()
    };
    let stock = Some(FilmStockId::Tungsten800T);
    assert!(scope_lut::is_scope_lut_cached_for_test(
        &telemetry_tick,
        None,
        stock
    ));

    // Mutating a point-grade parameter MUST invalidate and produce a distinct graded output.
    let warmer = FilmRecipe {
        exposure_compensation: 0.85,
        ..base.clone()
    };
    assert!(!scope_lut::is_scope_lut_cached_for_test(
        &warmer, None, stock
    ));
    cpu_grade_rgb_scope_fast_into(&src, &mut out_b, DIM, DIM, &warmer, None, stock);
    assert_ne!(out_a, out_b);

    // Mutating a borrowed LUT slice or activating a custom LUT MUST invalidate and alter output.
    let (warm_lut, cool_lut) = build_warm_cool_test_luts::<CUSTOM_LUT_DIM>();
    cpu_grade_rgb_scope_fast_into(
        &src,
        &mut out_a,
        DIM,
        DIM,
        &base,
        Some(&warm_lut),
        Some(FilmStockId::Tungsten800T),
    );
    assert!(!scope_lut::is_scope_lut_cached_for_test(
        &base,
        Some(&cool_lut),
        Some(FilmStockId::Tungsten800T),
    ));
    cpu_grade_rgb_scope_fast_into(
        &src,
        &mut out_b,
        DIM,
        DIM,
        &base,
        Some(&cool_lut),
        Some(FilmStockId::Tungsten800T),
    );
    assert_ne!(out_a, out_b);

    let scoped = ActiveCustomLut {
        floats: std::sync::Arc::new(cool_lut),
        dimension: u32::try_from(CUSTOM_LUT_DIM).unwrap_or(0),
        color_space: LutColorSpace::PostDisplay,
        title: None,
        blake3_hex: String::new(),
    };
    let mut scoped_out = vec![0_u8; src.len()];
    with_scoped_custom_lut(Some(&scoped), || {
        cpu_grade_rgb_scope_fast_into(
            &src,
            &mut scoped_out,
            DIM,
            DIM,
            &base,
            None,
            Some(FilmStockId::Tungsten800T),
        );
    });
    assert_eq!(scoped_out, out_b);
}

#[test]
fn live_preview_lut_fallback_handles_bitmap_viewfinder_dims_and_rejects_short_buffers() {
    const PREVIEW_W: u32 = 320;
    const PREVIEW_H: u32 = 240;
    const OVERSIZED_DIM: u32 = 2049;
    const MAX_MEAN_DELTA: f64 = 2.5;
    let pixels = (PREVIEW_W as usize) * (PREVIEW_H as usize);
    let mut src = vec![0_u8; pixels * RGB_CHANNELS];
    for (idx, chunk) in src.as_chunks_mut::<RGB_CHANNELS>().0.iter_mut().enumerate() {
        chunk[0] = u8::try_from((idx * 17) & 0xFF).unwrap_or(0);
        chunk[1] = u8::try_from((idx * 31 + 53) & 0xFF).unwrap_or(0);
        chunk[2] = u8::try_from((idx * 47 + 101) & 0xFF).unwrap_or(0);
    }
    let recipe = preset_for_stock(FilmStockId::Chrome64)
        .recipe
        .for_rgb_input()
        .for_live_scope_thumbnail()
        .without_preview_overlays();
    let mut lut_out = vec![0_u8; src.len()];
    let mut ref_out = vec![0_u8; src.len()];
    assert!(
        try_grade_rgb_live_preview_lut_into(
            &src,
            &mut lut_out,
            (PREVIEW_W, PREVIEW_H),
            &recipe,
            None,
            Some(FilmStockId::Chrome64),
        ),
        "bitmap viewfinder dims above 160px must use the cached 17^3 LUT fallback"
    );
    assert!(
        !try_grade_rgb_live_preview_lut_into(
            &src[..src.len() - 1],
            &mut lut_out,
            (PREVIEW_W, PREVIEW_H),
            &recipe,
            None,
            Some(FilmStockId::Chrome64),
        ),
        "short source buffer must return false instead of panicking"
    );
    assert!(
        !try_grade_rgb_live_preview_lut_into(
            &src,
            &mut lut_out,
            (OVERSIZED_DIM, PREVIEW_H),
            &recipe,
            None,
            Some(FilmStockId::Chrome64),
        ),
        "dimensions above LIVE_PREVIEW_LUT_FALLBACK_MAX_DIM must be rejected"
    );
    dispatch::cpu_grade_rgb_scope_direct_into(
        &src,
        &mut ref_out,
        PREVIEW_W,
        PREVIEW_H,
        &recipe,
        None,
        Some(FilmStockId::Chrome64),
    );
    let total_delta: u32 = lut_out
        .iter()
        .zip(ref_out.iter())
        .map(|(&a, &b)| u32::from(a.abs_diff(b)))
        .sum();
    let mean_delta = f64::from(total_delta) / f64::from(u32::try_from(lut_out.len()).unwrap_or(1));
    assert!(
        mean_delta <= MAX_MEAN_DELTA,
        "17^3 live-preview LUT fallback drifted from direct eval: mean_delta={mean_delta:.3}"
    );
}
