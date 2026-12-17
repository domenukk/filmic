//! Film-stock distinctness regression tests.
//!
//! Every built-in stock grades a synthetic 24-patch reference chart (ColorChecker-classic sRGB
//! values: skin, sky, foliage, primaries/secondaries and a neutral ramp) through the exact photo
//! grade path (`grade_rgb_or_fallback` fed by `resolve_active_lut_33`, as used by
//! `capture::develop::crop_orient_and_grade_rgb`). The metric is the **mean CIE76 ΔE\*ab over
//! the 24 patch means** (sRGB D65 → CIELAB), which approximates how different two stocks look
//! on typical scene colours. Run with `--nocapture` to print the full pairwise matrix.

use super::*;
use crate::{
    constants::{
        SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA, SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE,
    },
    pipeline::{dng_opcode::D65_WHITE_XYZ, grading::grade_rgb_or_fallback},
};

/// Side length (pixels) of one chart patch.
const PATCH_PX: usize = 8;
/// Pixels excluded at every patch edge so spatial filters (clarity, halation) bleeding across
/// patch boundaries do not pollute the patch mean.
const PATCH_BORDER_PX: usize = 2;
/// Number of patch columns in the chart.
const CHART_COLUMNS: usize = 6;
/// Number of patch rows in the chart.
const CHART_ROWS: usize = 4;
/// Chart width in pixels (48 px; > 256 total pixels keeps the full-frame grade path).
pub(super) const CHART_W: usize = CHART_COLUMNS * PATCH_PX;
/// Chart height in pixels.
pub(super) const CHART_H: usize = CHART_ROWS * PATCH_PX;
/// Number of patches in the chart.
pub(super) const PATCH_COUNT: usize = CHART_COLUMNS * CHART_ROWS;
/// Interleaved RGB channel count.
const CHANNELS: usize = 3;
/// Full-scale 8-bit code value.
const U8_FULL_SCALE: f32 = 255.0;

/// ColorChecker-classic patches in display-referred sRGB (D65).
pub(super) const REFERENCE_CHART: [(&str, [u8; 3]); PATCH_COUNT] = [
    ("dark skin", [115, 82, 68]),
    ("light skin", [194, 150, 130]),
    ("blue sky", [98, 122, 157]),
    ("foliage", [87, 108, 67]),
    ("blue flower", [133, 128, 177]),
    ("bluish green", [103, 189, 170]),
    ("orange", [214, 126, 44]),
    ("purplish blue", [80, 91, 166]),
    ("moderate red", [193, 90, 99]),
    ("purple", [94, 60, 108]),
    ("yellow green", [157, 188, 64]),
    ("orange yellow", [224, 163, 46]),
    ("blue", [56, 61, 150]),
    ("green", [70, 148, 73]),
    ("red", [175, 54, 60]),
    ("yellow", [231, 199, 31]),
    ("magenta", [187, 86, 149]),
    ("cyan", [8, 133, 161]),
    ("white 9.5", [243, 243, 242]),
    ("neutral 8", [200, 200, 200]),
    ("neutral 6.5", [160, 160, 160]),
    ("neutral 5", [122, 122, 121]),
    ("neutral 3.5", [85, 85, 85]),
    ("black 2", [52, 52, 52]),
];

/// Linear sRGB (D65) → CIE XYZ matrix (IEC 61966-2-1).
const LINEAR_SRGB_TO_XYZ_D65: [[f32; 3]; 3] = [
    [0.412_456_4, 0.357_576_1, 0.180_437_5],
    [0.212_672_9, 0.715_152_2, 0.072_175],
    [0.019_333_9, 0.119_192, 0.950_304_1],
];
/// CIE ε = (6/29)³.
const LAB_EPSILON: f32 = 216.0 / 24_389.0;
/// CIE κ = (29/3)³.
const LAB_KAPPA: f32 = 24_389.0 / 27.0;
/// L\* scale (116).
const LAB_L_SCALE: f32 = 116.0;
/// L\* offset (16).
const LAB_L_OFFSET: f32 = 16.0;
/// a\* scale (500).
const LAB_A_SCALE: f32 = 500.0;
/// b\* scale (200).
const LAB_B_SCALE: f32 = 200.0;
/// Cube-root exponent of the CIELAB transfer function.
const LAB_CUBE_ROOT: f32 = 1.0 / 3.0;

/// Minimum mean ΔE\*ab between every pair of colour stocks. After the naturalness retune the
/// tightest pairs measured 7.54 (`Golden200` ↔ `Tungsten800T`), 8.14 (`Golden200` ↔
/// `Vivid400`) and 8.17 (`Vivid400` ↔ `Tungsten800T`); 6 ΔE is already an unmistakable
/// side-by-side difference, and the margin absorbs GPU-vs-CPU (≤ 1 LSB) differences.
const MIN_COLOR_PAIR_MEAN_DELTA_E: f32 = 7.0;
/// Minimum mean ΔE\*ab between `Vivid400` and `Chrome64`, the user-reported look-alikes
/// (11.84 when reported). An earlier 20 ΔE floor could only be met by pushing Vivid to 2×
/// chart chroma, which users then reported as neon. They are now separated by hue character
/// (Vivid: emerald greens, saturated blues; Chrome: olive greens, deep restrained blues,
/// crimson/ochre, cool shadows) within the `naturalness_tests` bounds: measured 12.29.
const MIN_VIVID_KODACHROME_MEAN_DELTA_E: f32 = 10.0;
/// Minimum mean ΔE\*ab between a colour stock and any monochrome stock (measured minimum 24.94,
/// `SundayMorning` ↔ `FadedNewsprint`).
const MIN_COLOR_VS_MONO_MEAN_DELTA_E: f32 = 15.0;
/// Minimum mean ΔE\*ab between two monochrome stocks, which differ only in tone/toning
/// (measured minimum 5.67, `IronAndSilver` ↔ `ClassicBw`).
const MIN_MONO_PAIR_MEAN_DELTA_E: f32 = 3.0;

/// Builds the 48×32 reference chart as interleaved RGB8.
pub(super) fn reference_chart_rgb() -> Vec<u8> {
    let mut rgb = vec![0_u8; CHART_W * CHART_H * CHANNELS];
    for (index, px) in rgb.as_chunks_mut::<CHANNELS>().0.iter_mut().enumerate() {
        let (x, y) = (index % CHART_W, index / CHART_W);
        let patch = (y / PATCH_PX) * CHART_COLUMNS + x / PATCH_PX;
        *px = REFERENCE_CHART[patch].1;
    }
    rgb
}

/// Mean display-referred sRGB (0–1) of every patch interior.
pub(super) fn patch_means(rgb: &[u8]) -> [[f32; 3]; PATCH_COUNT] {
    let mut means = [[0.0_f32; 3]; PATCH_COUNT];
    for (patch, mean) in means.iter_mut().enumerate() {
        let (x0, y0) = (
            (patch % CHART_COLUMNS) * PATCH_PX,
            (patch / CHART_COLUMNS) * PATCH_PX,
        );
        let mut sum = [0.0_f32; 3];
        let mut count = 0_u16;
        for y in (y0 + PATCH_BORDER_PX)..(y0 + PATCH_PX - PATCH_BORDER_PX) {
            for x in (x0 + PATCH_BORDER_PX)..(x0 + PATCH_PX - PATCH_BORDER_PX) {
                let offset = (y * CHART_W + x) * CHANNELS;
                for (acc, &value) in sum.iter_mut().zip(&rgb[offset..offset + CHANNELS]) {
                    *acc += f32::from(value);
                }
                count = count.saturating_add(1);
            }
        }
        let denom = f32::from(count) * U8_FULL_SCALE;
        *mean = sum.map(|s| s / denom);
    }
    means
}

fn srgb_decode(encoded: f32) -> f32 {
    if encoded <= SRGB_LINEAR_CUT * SRGB_LINEAR_SLOPE {
        encoded / SRGB_LINEAR_SLOPE
    } else {
        ((encoded + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(1.0 / SRGB_INV_GAMMA)
    }
}

fn lab_f(t: f32) -> f32 {
    if t > LAB_EPSILON {
        t.powf(LAB_CUBE_ROOT)
    } else {
        (LAB_KAPPA * t + LAB_L_OFFSET) / LAB_L_SCALE
    }
}

/// Display-referred sRGB (0–1, D65) → CIELAB (D65 white).
pub(super) fn srgb_to_lab(srgb: [f32; 3]) -> [f32; 3] {
    let linear = srgb.map(srgb_decode);
    let xyz: [f32; 3] = std::array::from_fn(|row| {
        LINEAR_SRGB_TO_XYZ_D65[row]
            .iter()
            .zip(linear)
            .map(|(m, c)| m * c)
            .sum::<f32>()
    });
    let [fx, fy, fz]: [f32; 3] = std::array::from_fn(|i| lab_f(xyz[i] / D65_WHITE_XYZ[i]));
    [
        LAB_L_SCALE * fy - LAB_L_OFFSET,
        LAB_A_SCALE * (fx - fy),
        LAB_B_SCALE * (fy - fz),
    ]
}

fn delta_e76(a: [f32; 3], b: [f32; 3]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y) * (x - y))
        .sum::<f32>()
        .sqrt()
}

/// Grades the chart through the photo path and returns per-patch CIELAB values.
pub(super) fn graded_chart_lab(stock: FilmStockId, chart: &[u8]) -> [[f32; 3]; PATCH_COUNT] {
    graded_chart_lab_with_recipe(stock, &preset_for_stock(stock).recipe, chart)
}

pub(super) fn graded_chart_lab_with_recipe(
    stock: FilmStockId,
    recipe: &FilmRecipe,
    chart: &[u8],
) -> [[f32; 3]; PATCH_COUNT] {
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
    assert_eq!(graded.len(), chart.len(), "{stock:?} graded size");
    patch_means(&graded).map(srgb_to_lab)
}

fn mean_delta_e(a: &[[f32; 3]; PATCH_COUNT], b: &[[f32; 3]; PATCH_COUNT]) -> f32 {
    let count = f32::from(u16::try_from(PATCH_COUNT).unwrap_or(1));
    a.iter().zip(b).map(|(&x, &y)| delta_e76(x, y)).sum::<f32>() / count
}

/// A stock is monochrome when every row of its colour matrix is identical (all output channels
/// receive the same weighted luminance), regardless of its UI category.
pub(super) fn is_monochrome(stock: FilmStockId) -> bool {
    /// Floats per row of the padded 4×4 colour matrix.
    const MATRIX_ROW_STRIDE: usize = 4;
    let m = preset_for_stock(stock).recipe.color_matrix_array();
    (1..CHANNELS).all(|row| {
        (0..CHANNELS).all(|col| (m[row * MATRIX_ROW_STRIDE + col] - m[col]).abs() <= f32::EPSILON)
    })
}

fn required_floor(a: FilmStockId, b: FilmStockId) -> f32 {
    let vivid_kodachrome = [FilmStockId::Vivid400, FilmStockId::Chrome64];
    match (is_monochrome(a), is_monochrome(b)) {
        (true, true) => MIN_MONO_PAIR_MEAN_DELTA_E,
        (true, false) | (false, true) => MIN_COLOR_VS_MONO_MEAN_DELTA_E,
        (false, false) if vivid_kodachrome.contains(&a) && vivid_kodachrome.contains(&b) => {
            MIN_VIVID_KODACHROME_MEAN_DELTA_E
        }
        (false, false) => MIN_COLOR_PAIR_MEAN_DELTA_E,
    }
}

#[test]
fn reference_chart_has_named_patches_on_a_neutral_ramp() {
    const MAX_NEUTRAL_CHROMA: f32 = 1.0;
    let chart = reference_chart_rgb();
    assert_eq!(chart.len(), CHART_W * CHART_H * CHANNELS);
    let means = patch_means(&chart);
    for ((name, srgb), mean) in REFERENCE_CHART.iter().zip(means) {
        let expected = srgb.map(|c| f32::from(c) / U8_FULL_SCALE);
        let max_err = mean
            .iter()
            .zip(expected)
            .map(|(m, e)| (m - e).abs())
            .fold(0.0_f32, f32::max);
        assert!(
            max_err <= f32::EPSILON,
            "{name} patch mean {mean:?} != {expected:?}"
        );
    }
    // The last six patches form a strictly darkening neutral ramp with near-zero chroma.
    let ramp: Vec<[f32; 3]> = means[PATCH_COUNT - CHART_COLUMNS..]
        .iter()
        .map(|&m| srgb_to_lab(m))
        .collect();
    for pair in ramp.windows(2) {
        assert!(
            pair[0][0] > pair[1][0],
            "neutral ramp must darken: {ramp:?}"
        );
    }
    for lab in &ramp {
        assert!(
            lab[1].hypot(lab[2]) < MAX_NEUTRAL_CHROMA,
            "neutral patch {lab:?}"
        );
    }
}

#[test]
fn every_film_stock_pair_is_visibly_distinct_on_the_reference_chart() {
    let chart = reference_chart_rgb();
    let stocks = FilmStockId::all();
    let labs: Vec<(FilmStockId, [[f32; 3]; PATCH_COUNT])> = stocks
        .iter()
        .map(|&stock| (stock, graded_chart_lab(stock, &chart)))
        .collect();

    let mut failures = Vec::new();
    for (i, (stock_a, lab_a)) in labs.iter().enumerate() {
        for (stock_b, lab_b) in &labs[i + 1..] {
            let distance = mean_delta_e(lab_a, lab_b);
            let floor = required_floor(*stock_a, *stock_b);
            println!("{stock_a:?} <-> {stock_b:?}: mean dE76 = {distance:.2} (floor {floor:.1})");
            if distance < floor {
                failures.push(format!(
                    "{stock_a:?} <-> {stock_b:?}: mean dE76 {distance:.2} < {floor:.1}"
                ));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "film stocks too similar on the reference chart:\n{}",
        failures.join("\n")
    );
}
