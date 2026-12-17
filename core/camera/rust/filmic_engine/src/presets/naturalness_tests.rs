//! Film-stock naturalness regression tests.
//!
//! Grades the 24-patch `ColorChecker` reference chart (see `distinctness_tests`) through the photo
//! grade path and bounds how far each colour stock may push the chart away from a believable
//! photographic rendering:
//!
//! * **Chroma gain** — mean and per-patch CIELAB C\*ab of the graded chart relative to the
//!   ungraded chart. Real slide films (Velvia, Ektachrome E100VS) read roughly 15–30 % more
//!   chromatic than a neutral rendering; beyond that colours turn neon and posterise.
//! * **Gamut clipping** — saturated patches whose graded mean hits a channel floor/ceiling lose
//!   all tonal detail (flat cyan skies, plastic greens).
//! * **Skin hue** — the two skin patches must keep their hue angle within a few degrees, the
//!   first thing viewers notice on an over-graded look.
//! * **Neutral cast** — the grey ramp may carry a stock's tint, but only subtly.
//!
//! Run with `--nocapture` to print the per-stock table.

use super::{
    distinctness_tests::{
        CHART_H, CHART_W, PATCH_COUNT, REFERENCE_CHART, graded_chart_lab,
        graded_chart_lab_with_recipe, is_monochrome, patch_means, reference_chart_rgb, srgb_to_lab,
    },
    *,
};
use crate::pipeline::grading::grade_rgb_or_fallback;

/// Index of the first neutral-ramp patch (`white 9.5`) in [`REFERENCE_CHART`].
const FIRST_NEUTRAL_PATCH: usize = 18;
/// Index of the Zone V middle-gray patch (`neutral 5`, `[122, 122, 121]`) in [`REFERENCE_CHART`].
const ZONE_V_NEUTRAL_PATCH: usize = 21;
/// Indices of the `dark skin` and `light skin` patches.
const SKIN_PATCHES: [usize; 2] = [0, 1];
/// Index of the `light skin` patch (`[194, 150, 130]`, reference C\*ab ≈ 24.1).
const LIGHT_SKIN_PATCH: usize = 1;
/// Index of the `blue sky` patch (`[98, 122, 157]`).
const BLUE_SKY_PATCH: usize = 2;
/// Index of the `black 2` darkest neutral patch (`[52, 52, 52]`).
const BLACK_2_NEUTRAL_PATCH: usize = 23;
/// Largest accepted mean chroma gain over the 18 chromatic patches.
const MAX_MEAN_CHROMA_GAIN: f32 = 1.32;
/// Minimum mean chroma gain for `Standard` (true-to-life reference).
const MIN_STANDARD_MEAN_CHROMA_GAIN: f32 = 0.98;
/// Minimum mean chroma gain for warm portrait negative `NostalgicSun`.
const MIN_NOSTALGIC_SUN_MEAN_CHROMA_GAIN: f32 = 0.95;
/// Minimum mean chroma gain for consumer daylight `Golden200` (calmed foliage greens).
const MIN_GOLDEN_200_MEAN_CHROMA_GAIN: f32 = 1.14;
/// Minimum mean chroma gain for slide reversal `Vivid400`.
const MIN_VIVID_400_MEAN_CHROMA_GAIN: f32 = 1.18;
/// Minimum mean chroma gain for archival slide `Chrome64`.
const MIN_KODACHROME_64_MEAN_CHROMA_GAIN: f32 = 0.95;
/// Minimum mean chroma gain for tungsten cinema `Tungsten800T`.
const MIN_CINESTILL_800T_MEAN_CHROMA_GAIN: f32 = 1.14;
/// Minimum mean chroma gain for compact CCD digital `CompactCcd`.
const MIN_COMPACT_CCD_MEAN_CHROMA_GAIN: f32 = 1.10;
/// Minimum mean chroma gain for documentary street negative `StreetNeg`.
const MIN_STREET_NEG_MEAN_CHROMA_GAIN: f32 = 1.00;
/// Minimum mean chroma gain for pastel instant print `SundayMorning`.
const MIN_SUNDAY_MORNING_MEAN_CHROMA_GAIN: f32 = 0.62;
/// Largest accepted chroma gain on any single strongly chromatic patch.
const MAX_PATCH_CHROMA_GAIN: f32 = 1.60;
/// Smallest accepted chroma gain on `light skin` for standard, negative, and slide colour stocks
/// (prevents cyan/grey drained skin tones).
const MIN_COLOR_STOCK_LIGHT_SKIN_CHROMA_GAIN: f32 = 0.90;
/// Smallest accepted chroma gain on `light skin` for pastel instant print film (`SundayMorning`).
const MIN_PASTEL_INSTANT_LIGHT_SKIN_CHROMA_GAIN: f32 = 0.72;
/// Minimum `light skin` chroma gain specifically required for `Vivid400` slide reversal.
const MIN_VIVID_400_LIGHT_SKIN_CHROMA_GAIN: f32 = 0.92;
/// Largest accepted chroma gain on `light skin` (prevents sunburned/red skin; was 1.53 before fix).
const MAX_LIGHT_SKIN_CHROMA_GAIN: f32 = 1.22;
/// Reference C\*ab below which a patch is excluded from the per-patch gain bound: on
/// near-neutral patches (dark skin, C\* ≈ 14) an intended warm or cool stock tint inflates the
/// ratio without looking oversaturated.
const MIN_REFERENCE_CHROMA_FOR_PATCH_GAIN: f32 = 20.0;
/// Largest accepted skin hue rotation (degrees).
const MAX_SKIN_HUE_SHIFT_DEG: f32 = 7.5;
/// Largest accepted skin hue rotation specifically for `Chrome64`.
const MAX_KODACHROME_64_SKIN_HUE_SHIFT_DEG: f32 = 6.0;
/// Largest accepted CIELAB lightness shift (`|ΔL*|`) on Zone V middle gray (`neutral 5`).
const MAX_ZONE_V_LIGHTNESS_SHIFT: f32 = 3.5;
/// Largest accepted mean neutral-ramp chroma (C\*ab) for a colour stock. Warm consumer stocks
/// carry a deliberate tint, but greys beyond this read as a colour cast rather than a look.
const MAX_NEUTRAL_CAST_CHROMA: f32 = 6.5;
/// Largest accepted mean neutral-ramp chroma specifically for `NostalgicSun`.
const MAX_NOSTALGIC_SUN_NEUTRAL_CAST_CHROMA: f32 = 5.2;
/// Largest accepted mean neutral-ramp chroma for chemical-toned monochrome stocks.
const MAX_MONO_TONER_NEUTRAL_CHROMA: f32 = 4.5;
/// Patch-mean channel value at or below which a chromatic patch counts as clipped to black.
const CLIP_LOW: f32 = 0.004;
/// Patch-mean channel value at or above which a chromatic patch counts as clipped to white.
const CLIP_HIGH: f32 = 0.996;
/// Reference 8-bit channel value below which a patch already sits on the sRGB gamut edge
/// (`cyan` R = 8, `yellow` B = 31): any saturation boost clips that channel, so such patches
/// are exempt from the clipping bound.
const GAMUT_EDGE_CODE_VALUE: u8 = 32;
/// Maximum intrinsic Film Sim default exposure offset magnitude (`[-0.5, +0.5] EV`) for built-in stocks.
const MAX_BUILTIN_DEFAULT_EV_ABS: f32 = 0.5;

fn chroma(lab: [f32; 3]) -> f32 {
    lab[1].hypot(lab[2])
}

fn hue_deg(lab: [f32; 3]) -> f32 {
    lab[2].atan2(lab[1]).to_degrees()
}

fn signed_hue_shift_deg(a: [f32; 3], b: [f32; 3]) -> f32 {
    /// Half a turn, used to wrap hue differences into `[-180, 180]`.
    const HALF_TURN_DEG: f32 = 180.0;
    /// Full turn.
    const FULL_TURN_DEG: f32 = 360.0;
    let d = hue_deg(b) - hue_deg(a);
    (d + HALF_TURN_DEG).rem_euclid(FULL_TURN_DEG) - HALF_TURN_DEG
}

fn hue_shift_deg(a: [f32; 3], b: [f32; 3]) -> f32 {
    signed_hue_shift_deg(a, b).abs()
}

/// Per-stock naturalness metrics on the reference chart.
#[derive(Debug)]
struct Naturalness {
    mean_chroma_gain: f32,
    max_patch_chroma_gain: f32,
    max_patch_name: &'static str,
    light_skin_chroma_gain: f32,
    skin_hue_shift_deg: f32,
    zone_v_lightness_shift: f32,
    neutral_cast: f32,
    clipped_patches: Vec<&'static str>,
}

fn neutral_exposure_recipe(stock: FilmStockId) -> FilmRecipe {
    let mut recipe = preset_for_stock(stock).recipe;
    recipe.exposure_compensation = 0.0;
    recipe
}

fn clipped_patches_for_recipe(
    stock: FilmStockId,
    recipe: &FilmRecipe,
    chart: &[u8],
) -> Vec<&'static str> {
    let lut = resolve_active_lut_33(Some(stock));
    let width = u32::try_from(CHART_W).expect("chart width fits u32");
    let height = u32::try_from(CHART_H).expect("chart height fits u32");
    let (graded, _backend) = grade_rgb_or_fallback(
        chart,
        width,
        height,
        recipe,
        lut.as_deref().map(Vec::as_slice),
        Some(stock),
    );
    patch_means(&graded)[..FIRST_NEUTRAL_PATCH]
        .iter()
        .zip(REFERENCE_CHART)
        .filter(|(_, (_, reference))| reference.iter().all(|&c| c >= GAMUT_EDGE_CODE_VALUE))
        .filter(|(rgb, _)| rgb.iter().any(|&c| c <= CLIP_LOW || c >= CLIP_HIGH))
        .map(|(_, (name, _))| name)
        .collect()
}

fn assert_active_default_ev_preserves_monotonic_unclipped_ramp(stock: FilmStockId, chart: &[u8]) {
    let stock_recipe = preset_for_stock(stock).recipe;
    assert!(
        stock_recipe.default_exposure_ev.abs() <= MAX_BUILTIN_DEFAULT_EV_ABS,
        "{stock:?} default_exposure_ev {} exceeds ±{MAX_BUILTIN_DEFAULT_EV_ABS} EV",
        stock_recipe.default_exposure_ev
    );
    assert!(
        (stock_recipe.exposure_compensation - stock_recipe.default_exposure_ev).abs()
            <= f32::EPSILON,
        "{stock:?} exposure_compensation {} must equal default_exposure_ev {}",
        stock_recipe.exposure_compensation,
        stock_recipe.default_exposure_ev
    );
    let clipped = clipped_patches_for_recipe(stock, &stock_recipe, chart);
    assert!(
        clipped.is_empty(),
        "{stock:?} with active default_exposure_ev={} clipped patches: {clipped:?}",
        stock_recipe.default_exposure_ev
    );
    let mut ramp_recipe = stock_recipe.clone();
    ramp_recipe.vignette_amount = 0.0;
    ramp_recipe.grain_amount = 0.0;
    ramp_recipe.halation_amount = 0.0;
    let graded = graded_chart_lab_with_recipe(stock, &ramp_recipe, chart);
    for pair in graded[FIRST_NEUTRAL_PATCH..].windows(2) {
        assert!(
            pair[0][0] > pair[1][0],
            "{stock:?} active default_exposure_ev={} broke monotonic neutral ramp: {:?}",
            stock_recipe.default_exposure_ev,
            &graded[FIRST_NEUTRAL_PATCH..]
        );
    }
}

fn measure(stock: FilmStockId, chart: &[u8], reference: &[[f32; 3]; PATCH_COUNT]) -> Naturalness {
    let neutral_ev_recipe = neutral_exposure_recipe(stock);
    let graded = graded_chart_lab_with_recipe(stock, &neutral_ev_recipe, chart);
    let mut gain_sum = 0.0_f32;
    let mut max_gain = 0.0_f32;
    let mut max_name = REFERENCE_CHART[0].0;
    for patch in 0..FIRST_NEUTRAL_PATCH {
        let gain = chroma(graded[patch]) / chroma(reference[patch]);
        gain_sum += gain;
        if chroma(reference[patch]) >= MIN_REFERENCE_CHROMA_FOR_PATCH_GAIN && gain > max_gain {
            max_gain = gain;
            max_name = REFERENCE_CHART[patch].0;
        }
    }
    let chromatic = f32::from(u16::try_from(FIRST_NEUTRAL_PATCH).unwrap_or(1));
    let neutral = f32::from(u16::try_from(PATCH_COUNT - FIRST_NEUTRAL_PATCH).unwrap_or(1));
    Naturalness {
        mean_chroma_gain: gain_sum / chromatic,
        max_patch_chroma_gain: max_gain,
        max_patch_name: max_name,
        light_skin_chroma_gain: chroma(graded[LIGHT_SKIN_PATCH])
            / chroma(reference[LIGHT_SKIN_PATCH]),
        skin_hue_shift_deg: SKIN_PATCHES
            .iter()
            .map(|&p| hue_shift_deg(reference[p], graded[p]))
            .fold(0.0, f32::max),
        zone_v_lightness_shift: (graded[ZONE_V_NEUTRAL_PATCH][0]
            - reference[ZONE_V_NEUTRAL_PATCH][0])
            .abs(),
        neutral_cast: graded[FIRST_NEUTRAL_PATCH..]
            .iter()
            .map(|&lab| chroma(lab))
            .sum::<f32>()
            / neutral,
        clipped_patches: clipped_patches_for_recipe(stock, &neutral_ev_recipe, chart),
    }
}

#[test]
fn every_colour_stock_stays_photographically_natural_on_the_reference_chart() {
    let chart = reference_chart_rgb();
    let reference = patch_means(&chart).map(srgb_to_lab);
    let mut failures = Vec::new();
    for &stock in FilmStockId::all() {
        if is_monochrome(stock) {
            continue;
        }
        assert_active_default_ev_preserves_monotonic_unclipped_ramp(stock, &chart);
        let m = measure(stock, &chart, &reference);
        println!(
            "{stock:?}: chroma x{:.2} (max x{:.2} {}, light skin x{:.2}), skin hue {:.1} deg, Zone V |dL*| {:.1}, neutral C* {:.1}, clipped {:?}",
            m.mean_chroma_gain,
            m.max_patch_chroma_gain,
            m.max_patch_name,
            m.light_skin_chroma_gain,
            m.skin_hue_shift_deg,
            m.zone_v_lightness_shift,
            m.neutral_cast,
            m.clipped_patches,
        );
        let min_mean_chroma_gain = match stock {
            FilmStockId::NostalgicSun => MIN_NOSTALGIC_SUN_MEAN_CHROMA_GAIN,
            FilmStockId::Golden200 => MIN_GOLDEN_200_MEAN_CHROMA_GAIN,
            FilmStockId::Vivid400 => MIN_VIVID_400_MEAN_CHROMA_GAIN,
            FilmStockId::Chrome64 => MIN_KODACHROME_64_MEAN_CHROMA_GAIN,
            FilmStockId::Tungsten800T => MIN_CINESTILL_800T_MEAN_CHROMA_GAIN,
            FilmStockId::CompactCcd => MIN_COMPACT_CCD_MEAN_CHROMA_GAIN,
            FilmStockId::StreetNeg => MIN_STREET_NEG_MEAN_CHROMA_GAIN,
            FilmStockId::SundayMorning => MIN_SUNDAY_MORNING_MEAN_CHROMA_GAIN,
            _ => MIN_STANDARD_MEAN_CHROMA_GAIN,
        };
        let min_light_skin_gain = match stock {
            FilmStockId::SundayMorning => MIN_PASTEL_INSTANT_LIGHT_SKIN_CHROMA_GAIN,
            FilmStockId::Vivid400 => MIN_VIVID_400_LIGHT_SKIN_CHROMA_GAIN,
            _ => MIN_COLOR_STOCK_LIGHT_SKIN_CHROMA_GAIN,
        };
        let max_skin_hue = if stock == FilmStockId::Chrome64 {
            MAX_KODACHROME_64_SKIN_HUE_SHIFT_DEG
        } else {
            MAX_SKIN_HUE_SHIFT_DEG
        };
        let max_neutral_cast = if stock == FilmStockId::NostalgicSun {
            MAX_NOSTALGIC_SUN_NEUTRAL_CAST_CHROMA
        } else {
            MAX_NEUTRAL_CAST_CHROMA
        };
        let checks = [
            (
                (min_mean_chroma_gain..=MAX_MEAN_CHROMA_GAIN).contains(&m.mean_chroma_gain),
                "mean chroma gain",
            ),
            (
                m.max_patch_chroma_gain <= MAX_PATCH_CHROMA_GAIN,
                "patch chroma gain",
            ),
            (
                (min_light_skin_gain..=MAX_LIGHT_SKIN_CHROMA_GAIN)
                    .contains(&m.light_skin_chroma_gain),
                "light skin chroma gain",
            ),
            (m.skin_hue_shift_deg <= max_skin_hue, "skin hue shift"),
            (
                m.zone_v_lightness_shift <= MAX_ZONE_V_LIGHTNESS_SHIFT,
                "Zone V middle-gray exposure shift",
            ),
            (m.neutral_cast <= max_neutral_cast, "neutral cast"),
            (m.clipped_patches.is_empty(), "clipped patches"),
        ];
        for (ok, what) in checks {
            if !ok {
                failures.push(format!("{stock:?}: {what} out of bounds ({m:?})"));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "film stocks render the reference chart unnaturally:\n{}",
        failures.join("\n")
    );
}

#[test]
fn every_monochrome_stock_preserves_zone_v_monotonic_ramp_and_spectral_character() {
    let chart = reference_chart_rgb();
    let reference = patch_means(&chart).map(srgb_to_lab);
    let neutral_count = f32::from(u16::try_from(PATCH_COUNT - FIRST_NEUTRAL_PATCH).unwrap_or(1));

    let classic_bw = graded_chart_lab(FilmStockId::ClassicBw, &chart);
    let iron = graded_chart_lab(FilmStockId::IronAndSilver, &chart);
    let newsprint = graded_chart_lab(FilmStockId::FadedNewsprint, &chart);

    for (stock, lab) in [
        (FilmStockId::ClassicBw, &classic_bw),
        (FilmStockId::IronAndSilver, &iron),
        (FilmStockId::FadedNewsprint, &newsprint),
    ] {
        assert_eq!(
            preset_for_stock(stock).category,
            FilmStockCategory::BlackAndWhite,
            "{stock:?} must belong to BlackAndWhite category"
        );
        let zone_v_shift =
            (lab[ZONE_V_NEUTRAL_PATCH][0] - reference[ZONE_V_NEUTRAL_PATCH][0]).abs();
        let neutral_cast = lab[FIRST_NEUTRAL_PATCH..]
            .iter()
            .map(|&p| chroma(p))
            .sum::<f32>()
            / neutral_count;
        println!(
            "{stock:?}: Zone V |dL*| {zone_v_shift:.2}, neutral C* {neutral_cast:.2}, black 2 L* {:.2}, blue sky L* {:.2}",
            lab[BLACK_2_NEUTRAL_PATCH][0], lab[BLUE_SKY_PATCH][0]
        );
        assert!(
            zone_v_shift <= MAX_ZONE_V_LIGHTNESS_SHIFT,
            "{stock:?} Zone V |dL*| {zone_v_shift:.2} > {MAX_ZONE_V_LIGHTNESS_SHIFT}"
        );
        assert!(
            neutral_cast <= MAX_MONO_TONER_NEUTRAL_CHROMA,
            "{stock:?} neutral-ramp toner chroma {neutral_cast:.2} > {MAX_MONO_TONER_NEUTRAL_CHROMA}"
        );
        for pair in lab[FIRST_NEUTRAL_PATCH..].windows(2) {
            assert!(
                pair[0][0] > pair[1][0],
                "{stock:?} neutral ramp must darken strictly monotonically: {:?}",
                &lab[FIRST_NEUTRAL_PATCH..]
            );
        }
    }

    assert!(
        newsprint[BLACK_2_NEUTRAL_PATCH][0] > classic_bw[BLACK_2_NEUTRAL_PATCH][0],
        "FadedNewsprint matte black lift must keep black 2 L* ({:.2}) lighter than ClassicBw ({:.2})",
        newsprint[BLACK_2_NEUTRAL_PATCH][0],
        classic_bw[BLACK_2_NEUTRAL_PATCH][0]
    );
    assert!(
        iron[BLUE_SKY_PATCH][0] < classic_bw[BLUE_SKY_PATCH][0],
        "IronAndSilver red-filter weights must darken blue sky L* ({:.2}) relative to ClassicBw ({:.2})",
        iron[BLUE_SKY_PATCH][0],
        classic_bw[BLUE_SKY_PATCH][0]
    );
}

const TWO_PATCH_W: usize = 32;
const TWO_PATCH_H: usize = 32;
const TWO_PATCH_BORDER: usize = 6;
const TWO_PATCH_CHANNELS: usize = 3;

fn build_two_patch_scene(left: [u8; 3], right: [u8; 3]) -> Vec<u8> {
    let mut buf = vec![0_u8; TWO_PATCH_W * TWO_PATCH_H * TWO_PATCH_CHANNELS];
    for y in 0..TWO_PATCH_H {
        for x in 0..TWO_PATCH_W {
            let color = if x < TWO_PATCH_W / 2 { left } else { right };
            let off = (y * TWO_PATCH_W + x) * TWO_PATCH_CHANNELS;
            buf[off..off + TWO_PATCH_CHANNELS].copy_from_slice(&color);
        }
    }
    buf
}

fn two_patch_half_mean(buf: &[u8], right_half: bool) -> [f32; 3] {
    let x_start = if right_half {
        TWO_PATCH_W / 2 + TWO_PATCH_BORDER / 2
    } else {
        TWO_PATCH_BORDER / 2
    };
    let x_end = if right_half {
        TWO_PATCH_W - TWO_PATCH_BORDER / 2
    } else {
        TWO_PATCH_W / 2 - TWO_PATCH_BORDER / 2
    };
    let mut sum = [0.0_f32; 3];
    let mut count = 0_u16;
    for y in TWO_PATCH_BORDER..(TWO_PATCH_H - TWO_PATCH_BORDER) {
        for x in x_start..x_end {
            let off = (y * TWO_PATCH_W + x) * TWO_PATCH_CHANNELS;
            sum[0] += f32::from(buf[off]);
            sum[1] += f32::from(buf[off + 1]);
            sum[2] += f32::from(buf[off + 2]);
            count = count.saturating_add(1);
        }
    }
    let denom = f32::from(count);
    sum.map(|v| v / denom)
}

fn assert_low_contrast_anchors_true_black(
    width: u32,
    height: u32,
    pure_black: [u8; 3],
    dark_doormat: [u8; 3],
    max_dark_doormat_luma_code: f32,
) {
    use crate::cpu_reference::cpu_grade_rgb_reference;

    const LOW_CONTRAST_RECIPE_VALUE: f32 = 0.72;
    const MAX_PURE_BLACK_FLOAT: f32 = 0.005;

    let black_scene = build_two_patch_scene(pure_black, dark_doormat);
    let low_contrast_recipe = FilmRecipe {
        contrast: LOW_CONTRAST_RECIPE_VALUE,
        shadow_lift: 0.0,
        grain_amount: 0.0,
        vignette_amount: 0.0,
        ..FilmRecipe::default().for_rgb_input()
    };
    let cpu_black =
        cpu_grade_rgb_reference(&black_scene, width, height, &low_contrast_recipe, None);
    let (gpu_or_fallback_black, _backend) = grade_rgb_or_fallback(
        &black_scene,
        width,
        height,
        &low_contrast_recipe,
        None,
        None,
    );
    for (label, buf) in [
        ("CPU", &cpu_black),
        ("GPU/dispatch", &gpu_or_fallback_black),
    ] {
        let pure_black_norm = two_patch_half_mean(buf, false).map(|c| c / 255.0);
        let max_channel = pure_black_norm.into_iter().fold(0.0_f32, f32::max);
        assert!(
            max_channel <= MAX_PURE_BLACK_FLOAT,
            "{label} contrast={LOW_CONTRAST_RECIPE_VALUE} lifted pure black to {pure_black_norm:?} (> {MAX_PURE_BLACK_FLOAT})"
        );
        let doormat_mean = two_patch_half_mean(buf, true);
        let doormat_luma =
            0.2126 * doormat_mean[0] + 0.7152 * doormat_mean[1] + 0.0722 * doormat_mean[2];
        assert!(
            doormat_luma <= max_dark_doormat_luma_code,
            "{label} contrast={LOW_CONTRAST_RECIPE_VALUE} lifted dark doormat to {doormat_luma:.1}/255"
        );
    }
}

#[test]
fn warm_wood_dark_doormat_and_true_blacks_preserve_chroma_depth_and_gpu_cpu_parity() {
    use crate::cpu_reference::cpu_grade_rgb_reference;

    const PURE_BLACK_SRGB: [u8; 3] = [0, 0, 0];
    const DARK_DOORMAT_SRGB: [u8; 3] = [12, 12, 12];
    const WARM_WOOD_SRGB: [u8; 3] = [170, 112, 58];
    const MAX_DARK_DOORMAT_LUMA_CODE: f32 = 22.0;
    const MIN_WARM_WOOD_CHROMA_GAIN_COLOR: f32 = 0.90;
    const MIN_WARM_WOOD_CHROMA_GAIN_PASTEL: f32 = 0.65;
    const MAX_WARM_WOOD_HUE_SHIFT_DEG: f32 = 12.0;
    const MAX_GPU_CPU_PARITY_DIFF_LSB: u8 = 2;

    let width = u32::try_from(TWO_PATCH_W).expect("patch width fits u32");
    let height = u32::try_from(TWO_PATCH_H).expect("patch height fits u32");

    // 1. User contrast < 1.0 with shadow_lift == 0.0 must keep pure black <= 0.005 (CPU & GPU).
    assert_low_contrast_anchors_true_black(
        width,
        height,
        PURE_BLACK_SRGB,
        DARK_DOORMAT_SRGB,
        MAX_DARK_DOORMAT_LUMA_CODE,
    );

    // 2. Warm-wood + dark-doormat pair across every colour stock:
    //    - dark doormat stays deep dark (not lifted to mid-gray)
    //    - warm wood retains rich warm chroma & hue (OKLCH skin window must NOT flatten wood!)
    //    - GPU and CPU reference agree within <= 2 LSB across every pixel.
    let wood_mat_scene = build_two_patch_scene(DARK_DOORMAT_SRGB, WARM_WOOD_SRGB);
    let ref_wood_lab = srgb_to_lab(WARM_WOOD_SRGB.map(|c| f32::from(c) / 255.0));
    let ref_wood_chroma = chroma(ref_wood_lab);

    for &stock in FilmStockId::all() {
        if is_monochrome(stock) {
            continue;
        }
        let mut recipe = preset_for_stock(stock).recipe.for_rgb_input();
        recipe.grain_amount = 0.0;
        recipe.vignette_amount = 0.0;
        recipe.clarity = 0.0;
        recipe.halation_amount = 0.0;
        recipe.sharpening = 0.0;

        let lut = resolve_active_lut_33(Some(stock));
        let (graded, backend) = grade_rgb_or_fallback(
            &wood_mat_scene,
            width,
            height,
            &recipe,
            lut.as_deref().map(Vec::as_slice),
            Some(stock),
        );
        let cpu_graded =
            cpu_grade_rgb_reference(&wood_mat_scene, width, height, &recipe, Some(stock));

        let max_diff = graded
            .iter()
            .zip(cpu_graded.iter())
            .map(|(&a, &b)| a.abs_diff(b))
            .max()
            .unwrap_or(0);
        assert!(
            max_diff <= MAX_GPU_CPU_PARITY_DIFF_LSB,
            "{stock:?} ({backend:?}) GPU vs CPU parity drifted by {max_diff} LSB (> {MAX_GPU_CPU_PARITY_DIFF_LSB})"
        );

        let doormat_mean = two_patch_half_mean(&graded, false);
        let doormat_luma =
            0.2126 * doormat_mean[0] + 0.7152 * doormat_mean[1] + 0.0722 * doormat_mean[2];
        assert!(
            doormat_luma <= MAX_DARK_DOORMAT_LUMA_CODE,
            "{stock:?} lifted dark doormat to {doormat_luma:.1}/255 (> {MAX_DARK_DOORMAT_LUMA_CODE})"
        );

        let wood_mean_norm = two_patch_half_mean(&graded, true).map(|c| c / 255.0);
        let wood_lab = srgb_to_lab(wood_mean_norm);
        let wood_chroma_gain = chroma(wood_lab) / ref_wood_chroma;
        let wood_hue_shift = hue_shift_deg(ref_wood_lab, wood_lab);
        let min_wood_gain = if stock == FilmStockId::SundayMorning {
            MIN_WARM_WOOD_CHROMA_GAIN_PASTEL
        } else {
            MIN_WARM_WOOD_CHROMA_GAIN_COLOR
        };
        assert!(
            wood_chroma_gain >= min_wood_gain,
            "{stock:?} flattened warm wood chroma gain to {wood_chroma_gain:.2} (< {min_wood_gain})"
        );
        assert!(
            wood_hue_shift <= MAX_WARM_WOOD_HUE_SHIFT_DEG,
            "{stock:?} shifted warm wood hue by {wood_hue_shift:.1} deg (> {MAX_WARM_WOOD_HUE_SHIFT_DEG})"
        );
    }
}
