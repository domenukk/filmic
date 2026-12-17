//! Reference-photo look extraction and Before/After regularized RBF `33³` `.cube` 3D LUT fitting.
//!
//! * [`extract_look_from_reference_photo_bytes`] analyzes any non-Filmic photo (`JPEG`, `PNG`,
//!   `WebP`, `JPEG XL`, `BMP`, `TIFF`) and synthesizes both an editable [`FilmRecipe`] (tone curve,
//!   contrast, saturation, 3-way `OKLab` shadow/midtone/highlight color balance, 8-band `OKLCH`
//!   saturation/lightness deviations, and high-pass grain estimate) AND a matching `33³` `.cube`
//!   3D LUT.
//! * [`fit_cube_lut_from_before_after_bytes`] aligns any Before/After photo pair at `48×48`,
//!   selects up to `96` farthest-point RGB anchors plus neutral gray anchors, solves the
//!   regularized Tikhonov RBF system `(K + λI) W = Y - X` in `f64`, and emits a smooth `33³`
//!   `.cube` 3D LUT.

use cube_lut::{LutColorSpace, format_cube_lut};
use serde::{Deserialize, Serialize};

use crate::{
    capture::image_ops::decode_upright_rgb_from_encoded_bytes,
    color_science::working_space::{OutputColorSpace, iec_61966_2_1_oetf, srgb_u8_to_linear_lut},
    constants::RGB_CHANNELS,
    cpu_reference::oklch_science::{gamut_safe_oklab_to_output_rgb, linear_srgb_to_oklab_cpu},
    presets::FilmStockId,
    recipe::{ColorBalanceThreeWay, FilmRecipe, MonoContrastFilter},
};

const ANALYSIS_MAX_EDGE: usize = 256;
const PAIR_ALIGN_EDGE: usize = 48;
const GENERATED_LUT_DIM: usize = 33;
const LUT_DECIMAL_PLACES: usize = 6;
const MAX_RBF_ANCHORS: usize = 96;
const NEUTRAL_ANCHOR_BINS: usize = 8;
const RBF_SIGMA: f64 = 0.28;
const RBF_LAMBDA: f64 = 0.015;
const PIVOT_SINGULAR_EPSILON: f64 = 1.0e-12;

const SHADOW_LUMA_CEIL: f32 = 0.30;
const HIGHLIGHT_LUMA_FLOOR: f32 = 0.70;
const MONOCHROME_P90_CHROMA_CEIL: f32 = 0.018;
const BASELINE_MEAN_CHROMA: f32 = 0.085;
const BASELINE_LUMA_SPREAD: f32 = 0.72;
const FULL_CIRCLE_DEG: f32 = 360.0;
const RAD_TO_DEG: f32 = 180.0 / std::f32::consts::PI;

// Canonical 8-band OKLCH hue sector centers (degrees).
const BAND_CENTERS_DEG: [f32; 8] = [25.0, 58.0, 96.0, 140.0, 192.0, 250.0, 298.0, 336.0];
const BAND_HALF_WIDTH_DEG: f32 = 28.0;
const BAND_MIN_WEIGHT_SUM: f32 = 24.0;
const GRAIN_FLAT_GRADIENT_CEIL: f32 = 0.035;
const GRAIN_MAD_TO_AMOUNT: f32 = 7.5;
const MAX_EXTRACTED_GRAIN: f32 = 0.42;

/// Extracted editable look recipe, `33³` `.cube` LUT, tonal swatches, and concise human summary
/// produced from a reference photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractedPhotoLook {
    /// Editable [`FilmRecipe`] capturing tone curve, contrast, saturation, 3-way color balance,
    /// 8-band `OKLCH` adjustments, and estimated film grain.
    pub recipe: FilmRecipe,
    /// Accompanying `33³` Adobe/Iridas `.cube` 3D LUT text (`LutColorSpace::PostDisplay`).
    pub cube_lut_text: String,
    /// Uppercase `#RRGGBB` swatch representing average shadow tint.
    pub shadow_swatch_hex: String,
    /// Uppercase `#RRGGBB` swatch representing average midtone tint.
    pub midtone_swatch_hex: String,
    /// Uppercase `#RRGGBB` swatch representing average highlight tint.
    pub highlight_swatch_hex: String,
    /// Up to 5 representative `#RRGGBB` swatches summarizing the photo's color palette.
    pub palette_hexes: Vec<String>,
    /// Concise plain-English summary of the extracted look.
    pub summary: String,
    /// Estimated contrast multiplier encoded in [`Self::recipe`].
    pub estimated_contrast: f32,
    /// Estimated saturation multiplier encoded in [`Self::recipe`].
    pub estimated_saturation: f32,
    /// Estimated film grain amount encoded in [`Self::recipe`].
    pub estimated_grain: f32,
}

#[inline]
fn usize_to_f32(v: usize) -> f32 {
    #[expect(
        clippy::cast_precision_loss,
        reason = "small downsampled dimension fits cleanly in f32"
    )]
    {
        v as f32
    }
}

#[inline]
fn f32_to_u8(unit: f32) -> u8 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0, 255] rounded float fits losslessly in u8"
    )]
    {
        (unit.clamp(0.0, 1.0) * 255.0).round() as u8
    }
}

fn rgb_unit_to_hex(rgb: [f32; 3]) -> String {
    format!(
        "#{:02X}{:02X}{:02X}",
        f32_to_u8(rgb[0]),
        f32_to_u8(rgb[1]),
        f32_to_u8(rgb[2])
    )
}

fn oklab_to_hex(lab: [f32; 3]) -> String {
    rgb_unit_to_hex(gamut_safe_oklab_to_output_rgb(lab, OutputColorSpace::Srgb))
}

fn area_downsample_rgb8(
    pixels: &[u8],
    src_w: usize,
    src_h: usize,
    dst_w: usize,
    dst_h: usize,
) -> Vec<[f32; 3]> {
    let lut = srgb_u8_to_linear_lut();
    let mut out = vec![[0.0_f32; 3]; dst_w * dst_h];
    for dy in 0..dst_h {
        let y0 = (dy * src_h) / dst_h;
        let y1 = (((dy + 1) * src_h) / dst_h).max(y0 + 1).min(src_h);
        for dx in 0..dst_w {
            let x0 = (dx * src_w) / dst_w;
            let x1 = (((dx + 1) * src_w) / dst_w).max(x0 + 1).min(src_w);
            let (mut sr, mut sg, mut sb, mut n) = (0.0_f64, 0.0_f64, 0.0_f64, 0_u64);
            for sy in y0..y1 {
                let row = sy * src_w;
                for sx in x0..x1 {
                    let off = (row + sx) * RGB_CHANNELS;
                    sr += f64::from(lut[usize::from(pixels[off])]);
                    sg += f64::from(lut[usize::from(pixels[off + 1])]);
                    sb += f64::from(lut[usize::from(pixels[off + 2])]);
                    n += 1;
                }
            }
            let inv = 1.0 / f64::from(u32::try_from(n.max(1)).unwrap_or(u32::MAX));
            #[expect(
                clippy::cast_possible_truncation,
                reason = "unit linear RGB average fits cleanly in f32"
            )]
            {
                out[dy * dst_w + dx] = [(sr * inv) as f32, (sg * inv) as f32, (sb * inv) as f32];
            }
        }
    }
    out
}

fn quantile(sorted: &[f32], q: f32) -> f32 {
    if sorted.is_empty() {
        return 0.0;
    }
    let pos = q.clamp(0.0, 1.0) * usize_to_f32(sorted.len().saturating_sub(1));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped index inside sorted slice"
    )]
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(sorted.len() - 1);
    let frac = pos - usize_to_f32(lo);
    sorted[lo] + (sorted[hi] - sorted[lo]) * frac
}

fn estimate_grain_amount(luma_grid: &[f32], w: usize, h: usize) -> f32 {
    if w < 4 || h < 4 {
        return 0.0;
    }
    let mut residuals = Vec::new();
    for y in 1..(h - 1) {
        let row = y * w;
        for x in 1..(w - 1) {
            let c = luma_grid[row + x];
            if !(0.18..=0.82).contains(&c) {
                continue;
            }
            let gx = (luma_grid[row + x + 1] - luma_grid[row + x - 1]).abs();
            let gy = (luma_grid[row + x + w] - luma_grid[row + x - w]).abs();
            if gx.max(gy) > GRAIN_FLAT_GRADIENT_CEIL {
                continue;
            }
            let avg = 0.25
                * (luma_grid[row + x - 1]
                    + luma_grid[row + x + 1]
                    + luma_grid[row + x - w]
                    + luma_grid[row + x + w]);
            residuals.push((c - avg).abs());
        }
    }
    if residuals.len() < 32 {
        return 0.0;
    }
    residuals.sort_by(f32::total_cmp);
    let mad = quantile(&residuals, 0.50);
    ((mad - 0.002).max(0.0) * GRAIN_MAD_TO_AMOUNT).clamp(0.0, MAX_EXTRACTED_GRAIN)
}

fn ab_to_wheel_hue_deg(a: f32, b: f32) -> f32 {
    // Convert OKLab (a, b) back to a mid-gray sRGB probe so hue matches `split_hue_unit_oklab_dir`.
    let norm = a.hypot(b);
    if norm <= 1.0e-5 {
        return 0.0;
    }
    let rgb = gamut_safe_oklab_to_output_rgb(
        [0.62, (a / norm) * 0.08, (b / norm) * 0.08],
        OutputColorSpace::Srgb,
    );
    let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
    let min_c = rgb[0].min(rgb[1]).min(rgb[2]);
    let delta = max_c - min_c;
    if delta <= 1.0e-5 {
        return 0.0;
    }
    let raw = if (max_c - rgb[0]).abs() <= 1.0e-6 {
        ((rgb[1] - rgb[2]) / delta).rem_euclid(6.0)
    } else if (max_c - rgb[1]).abs() <= 1.0e-6 {
        (rgb[2] - rgb[0]) / delta + 2.0
    } else {
        (rgb[0] - rgb[1]) / delta + 4.0
    };
    (raw * 60.0).rem_euclid(FULL_CIRCLE_DEG)
}

fn hue_distance_deg(a: f32, b: f32) -> f32 {
    let d = (a - b).abs();
    d.min(FULL_CIRCLE_DEG - d)
}

struct ReferenceStats {
    sh_lab: [f32; 3],
    md_lab: [f32; 3],
    hi_lab: [f32; 3],
    p02: f32,
    p50: f32,
    p98: f32,
    p90_chroma: f32,
    mean_chroma: f32,
    grain: f32,
    band_chroma_sum: [f64; 8],
    band_luma_sum: [f64; 8],
    band_weight_sum: [f64; 8],
}

fn build_summary(
    is_mono: bool,
    contrast: f32,
    saturation: f32,
    sh_lab: [f32; 3],
    hi_lab: [f32; 3],
    grain: f32,
) -> String {
    let mut parts: Vec<&str> = Vec::with_capacity(4);
    if is_mono {
        parts.push("Monochrome");
    } else if sh_lab[2] > 0.010 || sh_lab[1] > 0.010 {
        parts.push("Warm shadows");
    } else if sh_lab[2] < -0.010 {
        parts.push("Cool shadows");
    } else {
        parts.push("Neutral shadows");
    }
    if !is_mono {
        if hi_lab[2] > 0.010 || hi_lab[1] > 0.012 {
            parts.push("golden highlights");
        } else if hi_lab[2] < -0.010 {
            parts.push("cool highlights");
        }
    }
    if contrast >= 1.12 {
        parts.push("crisp contrast");
    } else if contrast <= 0.90 {
        parts.push("soft matte contrast");
    } else {
        parts.push("balanced contrast");
    }
    if !is_mono {
        if saturation >= 1.14 {
            parts.push("vivid color");
        } else if saturation <= 0.86 {
            parts.push("muted color");
        }
    }
    if grain >= 0.14 {
        parts.push("noticeable grain");
    }
    parts.join(" · ")
}

fn synthesize_look_cube_lut(recipe: &FilmRecipe, title: &str) -> Result<String, String> {
    let mut clean = recipe.clone();
    clean.grain_amount = 0.0;
    clean.vignette_amount = 0.0;
    clean.halation_amount = 0.0;
    clean.chromatic_aberration_amount = 0.0;
    clean.lens_distortion_amount = 0.0;
    clean.defringe_amount = 0.0;
    clean.moire_suppression = 0.0;
    clean.diffusion_amount = 0.0;
    clean.sharpening = 0.0;
    clean.clarity = 0.0;
    clean.spot_heals.clear();
    clean.film_stock = Some(FilmStockId::Standard);
    clean.stock_intensity = 1.0;

    let dim = GENERATED_LUT_DIM;
    let total = dim * dim * dim;
    let inv_max = 1.0 / usize_to_f32(dim - 1);
    let mut rgb_in = Vec::with_capacity(total * RGB_CHANNELS);
    for b in 0..dim {
        let fb = f32_to_u8(usize_to_f32(b) * inv_max);
        for g in 0..dim {
            let fg = f32_to_u8(usize_to_f32(g) * inv_max);
            for r in 0..dim {
                let fr = f32_to_u8(usize_to_f32(r) * inv_max);
                rgb_in.push(fr);
                rgb_in.push(fg);
                rgb_in.push(fb);
            }
        }
    }
    let width = u32::try_from(dim * dim).map_err(|_| "LUT width overflow".to_string())?;
    let height = u32::try_from(dim).map_err(|_| "LUT height overflow".to_string())?;
    let (graded, _) = crate::pipeline::grading::grade_rgb_or_fallback(
        &rgb_in,
        width,
        height,
        &clean,
        None,
        Some(FilmStockId::Standard),
    );

    let mut lattice = Vec::with_capacity(total);
    for idx in 0..total {
        let off = idx * RGB_CHANNELS;
        lattice.push([
            f32::from(graded[off]) / 255.0,
            f32::from(graded[off + 1]) / 255.0,
            f32::from(graded[off + 2]) / 255.0,
        ]);
    }
    format_cube_lut(
        &lattice,
        dim,
        title,
        LutColorSpace::PostDisplay,
        LUT_DECIMAL_PLACES,
    )
    .map_err(|e| format!("Failed formatting extracted 3D LUT: {e}"))
}

fn average_lab(sum: [f64; 3], cnt: u64, fallback_l: f32) -> [f32; 3] {
    if cnt == 0 {
        return [fallback_l, 0.0, 0.0];
    }
    let inv = 1.0 / f64::from(u32::try_from(cnt).unwrap_or(u32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "averaged OKLab coordinates fit cleanly in f32"
    )]
    [
        (sum[0] * inv) as f32,
        (sum[1] * inv) as f32,
        (sum[2] * inv) as f32,
    ]
}

fn collect_reference_stats(lin_grid: &[[f32; 3]], dw: usize, dh: usize) -> ReferenceStats {
    let total_pixels = lin_grid.len();
    let mut lumas = Vec::with_capacity(total_pixels);
    let mut chromas = Vec::with_capacity(total_pixels);
    let mut luma_spatial = Vec::with_capacity(total_pixels);
    let (mut sh_sum, mut sh_n) = ([0.0_f64; 3], 0_u64);
    let (mut md_sum, mut md_n) = ([0.0_f64; 3], 0_u64);
    let (mut hi_sum, mut hi_n) = ([0.0_f64; 3], 0_u64);
    let mut band_chroma_sum = [0.0_f64; 8];
    let mut band_luma_sum = [0.0_f64; 8];
    let mut band_weight_sum = [0.0_f64; 8];

    for &lin in lin_grid {
        let lab = linear_srgb_to_oklab_cpu(lin);
        let luma = lab[0].clamp(0.0, 1.0);
        let chroma = lab[1].hypot(lab[2]);
        let hue_deg = if chroma > 1.0e-5 {
            (lab[2].atan2(lab[1]) * RAD_TO_DEG).rem_euclid(FULL_CIRCLE_DEG)
        } else {
            0.0
        };
        lumas.push(luma);
        luma_spatial.push(luma);
        chromas.push(chroma);

        if luma < SHADOW_LUMA_CEIL {
            sh_sum[0] += f64::from(luma);
            sh_sum[1] += f64::from(lab[1]);
            sh_sum[2] += f64::from(lab[2]);
            sh_n += 1;
        } else if luma > HIGHLIGHT_LUMA_FLOOR {
            hi_sum[0] += f64::from(luma);
            hi_sum[1] += f64::from(lab[1]);
            hi_sum[2] += f64::from(lab[2]);
            hi_n += 1;
        } else {
            md_sum[0] += f64::from(luma);
            md_sum[1] += f64::from(lab[1]);
            md_sum[2] += f64::from(lab[2]);
            md_n += 1;
        }

        if chroma > 0.025 {
            for (idx, &center) in BAND_CENTERS_DEG.iter().enumerate() {
                let dist = hue_distance_deg(hue_deg, center);
                if dist < BAND_HALF_WIDTH_DEG {
                    let weight = f64::from(1.0 - dist / BAND_HALF_WIDTH_DEG);
                    band_chroma_sum[idx] += f64::from(chroma) * weight;
                    band_luma_sum[idx] += f64::from(luma) * weight;
                    band_weight_sum[idx] += weight;
                }
            }
        }
    }

    lumas.sort_by(f32::total_cmp);
    chromas.sort_by(f32::total_cmp);
    let mean_chroma = chromas.iter().copied().sum::<f32>() / usize_to_f32(chromas.len().max(1));
    ReferenceStats {
        sh_lab: average_lab(sh_sum, sh_n, 0.20),
        md_lab: average_lab(md_sum, md_n, 0.50),
        hi_lab: average_lab(hi_sum, hi_n, 0.82),
        p02: quantile(&lumas, 0.02),
        p50: quantile(&lumas, 0.50),
        p98: quantile(&lumas, 0.98),
        p90_chroma: quantile(&chromas, 0.90),
        mean_chroma,
        grain: estimate_grain_amount(&luma_spatial, dw, dh),
        band_chroma_sum,
        band_luma_sum,
        band_weight_sum,
    }
}

fn apply_band_deviations_to_recipe(recipe: &mut FilmRecipe, stats: &ReferenceStats) {
    let mut band_sat = [0.0_f32; 8];
    let mut band_lum = [0.0_f32; 8];
    for idx in 0..8 {
        if stats.band_weight_sum[idx] >= f64::from(BAND_MIN_WEIGHT_SUM) {
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded band statistics fit cleanly in f32"
            )]
            let avg_chroma = (stats.band_chroma_sum[idx] / stats.band_weight_sum[idx]) as f32;
            #[expect(
                clippy::cast_possible_truncation,
                reason = "bounded band statistics fit cleanly in f32"
            )]
            let avg_luma = (stats.band_luma_sum[idx] / stats.band_weight_sum[idx]) as f32;
            band_sat[idx] =
                ((avg_chroma / stats.mean_chroma.max(0.03) - 1.0) * 0.25).clamp(-0.35, 0.35);
            band_lum[idx] = ((avg_luma - stats.p50) * 0.18).clamp(-0.22, 0.22);
        }
    }
    recipe.hsl_sat_reds = band_sat[0];
    recipe.hsl_sat_oranges = band_sat[1];
    recipe.hsl_sat_yellows = band_sat[2];
    recipe.hsl_sat_greens = band_sat[3];
    recipe.hsl_sat_cyans = band_sat[4];
    recipe.hsl_sat_blues = band_sat[5];
    recipe.hsl_sat_purples = band_sat[6];
    recipe.hsl_sat_magentas = band_sat[7];
    recipe.hsl_lum_reds = band_lum[0];
    recipe.hsl_lum_oranges = band_lum[1];
    recipe.hsl_lum_yellows = band_lum[2];
    recipe.hsl_lum_greens = band_lum[3];
    recipe.hsl_lum_cyans = band_lum[4];
    recipe.hsl_lum_blues = band_lum[5];
    recipe.hsl_lum_purples = band_lum[6];
    recipe.hsl_lum_magentas = band_lum[7];
}

fn build_recipe_from_stats(stats: &ReferenceStats) -> (FilmRecipe, bool, f32, f32) {
    let is_mono = stats.p90_chroma < MONOCHROME_P90_CHROMA_CEIL;
    let spread = (stats.p98 - stats.p02).clamp(0.32, 0.98);
    let contrast = (spread / BASELINE_LUMA_SPREAD).clamp(0.76, 1.38);
    let saturation = if is_mono {
        0.0
    } else {
        (stats.mean_chroma / BASELINE_MEAN_CHROMA).clamp(0.60, 1.42)
    };
    let sh_c = stats.sh_lab[1].hypot(stats.sh_lab[2]);
    let md_c = stats.md_lab[1].hypot(stats.md_lab[2]);
    let hi_c = stats.hi_lab[1].hypot(stats.hi_lab[2]);

    let mut recipe = FilmRecipe {
        name: "Matched Photo Look".to_string(),
        author: "Filmic Look Match".to_string(),
        film_stock: Some(FilmStockId::Standard),
        stock_intensity: 1.0,
        contrast,
        saturation,
        shadow_lift: ((stats.p02 - 0.06) * 1.4).clamp(-0.20, 0.35),
        highlight_rolloff: ((0.94 - stats.p98) * 1.6).clamp(0.0, 0.55),
        curves_midpoint: (0.50 + (0.50 - stats.p50) * 0.25).clamp(0.38, 0.62),
        grain_amount: stats.grain,
        mono_contrast_filter: if is_mono {
            MonoContrastFilter::Yellow
        } else {
            MonoContrastFilter::None
        },
        split_shadow_hue: if is_mono {
            0.0
        } else {
            ab_to_wheel_hue_deg(stats.sh_lab[1], stats.sh_lab[2])
        },
        split_shadow_saturation: if is_mono {
            0.0
        } else {
            ((sh_c - 0.008).max(0.0) * 2.8).clamp(0.0, 0.42)
        },
        split_highlight_hue: if is_mono {
            0.0
        } else {
            ab_to_wheel_hue_deg(stats.hi_lab[1], stats.hi_lab[2])
        },
        split_highlight_saturation: if is_mono {
            0.0
        } else {
            ((hi_c - 0.008).max(0.0) * 2.6).clamp(0.0, 0.38)
        },
        color_balance_three_way: ColorBalanceThreeWay {
            midtone_hue_deg: if is_mono {
                0.0
            } else {
                ab_to_wheel_hue_deg(stats.md_lab[1], stats.md_lab[2])
            },
            midtone_saturation: if is_mono {
                0.0
            } else {
                ((md_c - 0.010).max(0.0) * 2.0).clamp(0.0, 0.30)
            },
            ..ColorBalanceThreeWay::default()
        },
        ..FilmRecipe::default()
    };
    if !is_mono {
        apply_band_deviations_to_recipe(&mut recipe, stats);
    }
    recipe.sanitize();
    (recipe, is_mono, contrast, saturation)
}

/// Extracts an editable [`FilmRecipe`], `33³` `.cube` LUT, tonal swatches, and summary from any
/// encoded reference photo (`JPEG`, `PNG`, `WebP`, `JPEG XL`, `BMP`, `TIFF`).
///
/// # Errors
///
/// Returns an error string when `photo_bytes` is empty or cannot be decoded.
pub fn extract_look_from_reference_photo_bytes(
    photo_bytes: &[u8],
) -> Result<ExtractedPhotoLook, String> {
    if photo_bytes.is_empty() {
        return Err("Reference photo buffer is empty".to_string());
    }
    let decoded = decode_upright_rgb_from_encoded_bytes(photo_bytes).map_err(|e| e.to_string())?;
    let src_w = decoded.width as usize;
    let src_h = decoded.height as usize;
    if src_w == 0 || src_h == 0 {
        return Err("Reference photo has zero dimensions".to_string());
    }
    let scale = (usize_to_f32(ANALYSIS_MAX_EDGE) / usize_to_f32(src_w.max(src_h))).min(1.0);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "downsampled edge is bounded in [1, 256]"
    )]
    let dw = ((usize_to_f32(src_w) * scale).round() as usize).clamp(1, ANALYSIS_MAX_EDGE);
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "downsampled edge is bounded in [1, 256]"
    )]
    let dh = ((usize_to_f32(src_h) * scale).round() as usize).clamp(1, ANALYSIS_MAX_EDGE);

    let lin_grid = area_downsample_rgb8(&decoded.pixels, src_w, src_h, dw, dh);
    let stats = collect_reference_stats(&lin_grid, dw, dh);
    let (recipe, is_mono, contrast, saturation) = build_recipe_from_stats(&stats);

    let shadow_swatch_hex = oklab_to_hex(stats.sh_lab);
    let midtone_swatch_hex = oklab_to_hex(stats.md_lab);
    let highlight_swatch_hex = oklab_to_hex(stats.hi_lab);
    let mut band_order: Vec<(usize, f64)> = stats
        .band_weight_sum
        .iter()
        .copied()
        .enumerate()
        .filter(|&(_, weight)| weight >= f64::from(BAND_MIN_WEIGHT_SUM))
        .collect();
    band_order.sort_by(|a, b| b.1.total_cmp(&a.1));

    let mut palette_hexes = vec![
        shadow_swatch_hex.clone(),
        midtone_swatch_hex.clone(),
        highlight_swatch_hex.clone(),
    ];
    for (idx, weight) in band_order.into_iter().take(2) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "band chroma and luma averages fit cleanly in f32"
        )]
        let chroma = (stats.band_chroma_sum[idx] / weight) as f32;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "band chroma and luma averages fit cleanly in f32"
        )]
        let luma = (stats.band_luma_sum[idx] / weight) as f32;
        let rad = BAND_CENTERS_DEG[idx].to_radians();
        palette_hexes.push(oklab_to_hex([luma, chroma * rad.cos(), chroma * rad.sin()]));
    }

    let summary = build_summary(
        is_mono,
        contrast,
        saturation,
        stats.sh_lab,
        stats.hi_lab,
        stats.grain,
    );
    let cube_lut_text = synthesize_look_cube_lut(&recipe, "Matched Photo Look")?;

    Ok(ExtractedPhotoLook {
        recipe,
        cube_lut_text,
        shadow_swatch_hex,
        midtone_swatch_hex,
        highlight_swatch_hex,
        palette_hexes,
        summary,
        estimated_contrast: contrast,
        estimated_saturation: saturation,
        estimated_grain: stats.grain,
    })
}

fn rgb_dist_sq_f64(a: [f64; 3], b: [f64; 3]) -> f64 {
    let dr = a[0] - b[0];
    let dg = a[1] - b[1];
    let db = a[2] - b[2];
    dr * dr + dg * dg + db * db
}

fn rbf_kernel(dist_sq: f64) -> f64 {
    (-dist_sq / (2.0 * RBF_SIGMA * RBF_SIGMA)).exp()
}

fn solve_linear_system_3rhs(
    mut mat: Vec<Vec<f64>>,
    mut rhs: Vec<[f64; 3]>,
) -> Result<Vec<[f64; 3]>, String> {
    let n = mat.len();
    for col in 0..n {
        let mut pivot_row = col;
        let mut pivot_abs = mat[col][col].abs();
        for (offset, row_vals) in mat[(col + 1)..].iter().enumerate() {
            let v = row_vals[col].abs();
            if v > pivot_abs {
                pivot_abs = v;
                pivot_row = col + 1 + offset;
            }
        }
        if pivot_abs <= PIVOT_SINGULAR_EPSILON {
            return Err("Regularized RBF LUT matrix became singular".to_string());
        }
        if pivot_row != col {
            mat.swap(col, pivot_row);
            rhs.swap(col, pivot_row);
        }
        let inv_pivot = 1.0 / mat[col][col];
        for row in (col + 1)..n {
            let factor = mat[row][col] * inv_pivot;
            if factor == 0.0 {
                continue;
            }
            mat[row][col] = 0.0;
            for k in (col + 1)..n {
                mat[row][k] -= factor * mat[col][k];
            }
            for ch in 0..3 {
                rhs[row][ch] -= factor * rhs[col][ch];
            }
        }
    }

    let mut sol = vec![[0.0_f64; 3]; n];
    for row in (0..n).rev() {
        let mut acc = rhs[row];
        for k in (row + 1)..n {
            let a = mat[row][k];
            acc[0] -= a * sol[k][0];
            acc[1] -= a * sol[k][1];
            acc[2] -= a * sol[k][2];
        }
        let inv_diag = 1.0 / mat[row][row];
        sol[row] = [acc[0] * inv_diag, acc[1] * inv_diag, acc[2] * inv_diag];
    }
    Ok(sol)
}

fn select_before_after_anchors(
    before: &[[f64; 3]],
    after: &[[f64; 3]],
) -> (Vec<[f64; 3]>, Vec<[f64; 3]>) {
    let mut centers = Vec::with_capacity(MAX_RBF_ANCHORS);
    let mut targets = Vec::with_capacity(MAX_RBF_ANCHORS);
    if before.is_empty() {
        return (centers, targets);
    }

    // Seed with neutral/luminance bin averages so grayscale ramps stay smooth.
    let mut bin_x = [[0.0_f64; 3]; NEUTRAL_ANCHOR_BINS];
    let mut bin_y = [[0.0_f64; 3]; NEUTRAL_ANCHOR_BINS];
    let mut bin_n = [0_u64; NEUTRAL_ANCHOR_BINS];
    for (&x, &y) in before.iter().zip(after.iter()) {
        let luma = (0.2126 * x[0] + 0.7152 * x[1] + 0.0722 * x[2]).clamp(0.0, 0.9999);
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "clamped bin index fits in 0..NEUTRAL_ANCHOR_BINS"
        )]
        let bin =
            (luma * f64::from(u8::try_from(NEUTRAL_ANCHOR_BINS).unwrap_or(1))).floor() as usize;
        for ch in 0..3 {
            bin_x[bin][ch] += x[ch];
            bin_y[bin][ch] += y[ch];
        }
        bin_n[bin] += 1;
    }
    for bin in 0..NEUTRAL_ANCHOR_BINS {
        if bin_n[bin] > 0 {
            let inv = 1.0 / f64::from(u32::try_from(bin_n[bin]).unwrap_or(u32::MAX));
            centers.push([
                bin_x[bin][0] * inv,
                bin_x[bin][1] * inv,
                bin_x[bin][2] * inv,
            ]);
            targets.push([
                bin_y[bin][0] * inv,
                bin_y[bin][1] * inv,
                bin_y[bin][2] * inv,
            ]);
        }
    }

    let mut min_dist_sq = vec![f64::INFINITY; before.len()];
    for &c in &centers {
        for (i, &x) in before.iter().enumerate() {
            min_dist_sq[i] = min_dist_sq[i].min(rgb_dist_sq_f64(x, c));
        }
    }

    while centers.len() < MAX_RBF_ANCHORS {
        let mut best_idx = 0_usize;
        let mut best_d = -1.0_f64;
        for (i, &d) in min_dist_sq.iter().enumerate() {
            if d > best_d {
                best_d = d;
                best_idx = i;
            }
        }
        if best_d <= 1.0e-5 {
            break;
        }
        let chosen = before[best_idx];
        // Average immediate RGB neighbors around `chosen` to suppress noise/grain outliers.
        let (mut sx, mut sy, mut cnt) = ([0.0_f64; 3], [0.0_f64; 3], 0_u64);
        for (&x, &y) in before.iter().zip(after.iter()) {
            if rgb_dist_sq_f64(x, chosen) <= 0.0025 {
                for ch in 0..3 {
                    sx[ch] += x[ch];
                    sy[ch] += y[ch];
                }
                cnt += 1;
            }
        }
        let inv = 1.0 / f64::from(u32::try_from(cnt.max(1)).unwrap_or(u32::MAX));
        let avg_x = [sx[0] * inv, sx[1] * inv, sx[2] * inv];
        let avg_y = [sy[0] * inv, sy[1] * inv, sy[2] * inv];
        centers.push(avg_x);
        targets.push(avg_y);
        for (i, &x) in before.iter().enumerate() {
            min_dist_sq[i] = min_dist_sq[i].min(rgb_dist_sq_f64(x, avg_x));
        }
    }

    (centers, targets)
}

/// Fits a smooth `33³` `.cube` 3D LUT mapping `before_bytes` to `after_bytes` via regularized
/// Tikhonov Gaussian RBF interpolation over farthest-point RGB anchors.
///
/// # Errors
///
/// Returns an error string when either buffer is empty, fails to decode, or the solver fails.
pub fn fit_cube_lut_from_before_after_bytes(
    before_bytes: &[u8],
    after_bytes: &[u8],
    title: &str,
) -> Result<String, String> {
    if before_bytes.is_empty() || after_bytes.is_empty() {
        return Err("Both Before and After photo buffers must be non-empty".to_string());
    }
    let dec_a = decode_upright_rgb_from_encoded_bytes(before_bytes).map_err(|e| e.to_string())?;
    let dec_b = decode_upright_rgb_from_encoded_bytes(after_bytes).map_err(|e| e.to_string())?;
    let grid_a = area_downsample_rgb8(
        &dec_a.pixels,
        dec_a.width as usize,
        dec_a.height as usize,
        PAIR_ALIGN_EDGE,
        PAIR_ALIGN_EDGE,
    );
    let grid_b = area_downsample_rgb8(
        &dec_b.pixels,
        dec_b.width as usize,
        dec_b.height as usize,
        PAIR_ALIGN_EDGE,
        PAIR_ALIGN_EDGE,
    );

    let before_srgb: Vec<[f64; 3]> = grid_a
        .iter()
        .map(|p| {
            [
                f64::from(iec_61966_2_1_oetf(p[0])),
                f64::from(iec_61966_2_1_oetf(p[1])),
                f64::from(iec_61966_2_1_oetf(p[2])),
            ]
        })
        .collect();
    let after_srgb: Vec<[f64; 3]> = grid_b
        .iter()
        .map(|p| {
            [
                f64::from(iec_61966_2_1_oetf(p[0])),
                f64::from(iec_61966_2_1_oetf(p[1])),
                f64::from(iec_61966_2_1_oetf(p[2])),
            ]
        })
        .collect();

    let (centers, targets) = select_before_after_anchors(&before_srgb, &after_srgb);
    if centers.is_empty() {
        return Err("Could not extract color anchors from Before/After photo pair".to_string());
    }
    let m = centers.len();
    let mut mat = vec![vec![0.0_f64; m]; m];
    let mut rhs = vec![[0.0_f64; 3]; m];
    for i in 0..m {
        rhs[i] = [
            targets[i][0] - centers[i][0],
            targets[i][1] - centers[i][1],
            targets[i][2] - centers[i][2],
        ];
        for j in 0..m {
            let k = rbf_kernel(rgb_dist_sq_f64(centers[i], centers[j]));
            mat[i][j] = if i == j { k + RBF_LAMBDA } else { k };
        }
    }
    let weights = solve_linear_system_3rhs(mat, rhs)?;

    let dim = GENERATED_LUT_DIM;
    let inv_max = 1.0 / f64::from(u32::try_from(dim - 1).unwrap_or(1));
    let mut lattice = Vec::with_capacity(dim * dim * dim);
    for b in 0..dim {
        let fb = f64::from(u32::try_from(b).unwrap_or(0)) * inv_max;
        for g in 0..dim {
            let fg = f64::from(u32::try_from(g).unwrap_or(0)) * inv_max;
            for r in 0..dim {
                let fr = f64::from(u32::try_from(r).unwrap_or(0)) * inv_max;
                let query = [fr, fg, fb];
                let mut out = query;
                for (&c, &w) in centers.iter().zip(weights.iter()) {
                    let k = rbf_kernel(rgb_dist_sq_f64(query, c));
                    out[0] += k * w[0];
                    out[1] += k * w[1];
                    out[2] += k * w[2];
                }
                #[expect(
                    clippy::cast_possible_truncation,
                    reason = "clamped unit [0, 1] LUT coordinate fits cleanly in f32"
                )]
                lattice.push([
                    out[0].clamp(0.0, 1.0) as f32,
                    out[1].clamp(0.0, 1.0) as f32,
                    out[2].clamp(0.0, 1.0) as f32,
                ]);
            }
        }
    }

    let clean_title = if title.trim().is_empty() {
        "Matched Pair Look"
    } else {
        title.trim()
    };
    format_cube_lut(
        &lattice,
        dim,
        clean_title,
        LutColorSpace::PostDisplay,
        LUT_DECIMAL_PLACES,
    )
    .map_err(|e| format!("Failed formatting fitted 3D LUT: {e}"))
}
