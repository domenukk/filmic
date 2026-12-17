//! Targeted `OKLCH` point-color editor slices, 3-way `OKab` color balance wheels
//! (midtone wheel + shadow/midtone/highlight luma bars), and direct-on-photo color / white-balance
//! eyedropper sampling.
//!
//! Runs with `wide::f32x8` SIMD lane batching and Rayon row-chunk parallelism on native targets,
//! returning immediately with zero overhead when `!recipe.has_advanced_color_edits()`.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::{
    color_science::{
        dither_tpdf::{quantize_rgb_tpdf_dither_scalar, quantize_rgb_tpdf_dither_simd},
        working_space::{
            OutputColorSpace, iec_61966_2_1_eotf, iec_61966_2_1_oetf, srgb_u8_to_linear_lut,
        },
    },
    constants::{
        DEFAULT_TEMP_K, MAX_TEMP_K, MAX_TINT, MIN_TEMP_K, MIN_TINT, RGB_CHANNELS, SRGB_EOTF_GAMMA,
        SRGB_GAMMA_OFFSET, SRGB_GAMMA_SCALE, SRGB_INV_GAMMA,
    },
    cpu_reference::oklch_science::{
        gamut_safe_oklab_to_output_rgb, linear_srgb_to_oklab_cpu, split_hue_unit_oklab_dir,
    },
    recipe::{FilmRecipe, TargetedColorSlice},
};

const U16_MAX_F32: f32 = 65_535.0;
const ROUND_HALF_UP: f32 = 0.5;
const RGB8_DITHER_ROW_WRAP: usize = 4096;

const FULL_CIRCLE_DEG: f32 = 360.0;
const HALF_CIRCLE_DEG: f32 = 180.0;
const DEG_TO_RAD: f32 = std::f32::consts::PI / 180.0;
const RAD_TO_DEG: f32 = 180.0 / std::f32::consts::PI;

// Exact closed-form inverse constants matching `resolve_recipe_wb_gains` and WGSL AWB gains.
const WB_NEUTRAL_KELVIN: f32 = 5500.0;
const WB_TINT_DIVISOR: f32 = 100.0;
const WB_TEMP_GAIN_EXPONENT: f32 = 0.22;
const WB_TINT_GREEN_SCALE: f32 = 0.32;
const WB_TINT_RB_COMP_SCALE: f32 = 0.10;
const WB_MIN_LINEAR_CHANNEL: f32 = 1.0e-4;

// Sample patch bounds for eyedropper clicks.
const DEFAULT_SAMPLE_RADIUS_NORM: f32 = 0.008;
const MIN_SAMPLE_RADIUS_PX: i32 = 1;
const MAX_SAMPLE_RADIUS_PX: i32 = 24;

// 3-way color balance scaling tuned for smooth photographic response without posterization.
const BALANCE_BASE_MIDPOINT: f32 = 0.50;
const BALANCE_SHIFT_SCALE: f32 = 0.18;
const BALANCE_MIDPOINT_MIN: f32 = 0.20;
const BALANCE_MIDPOINT_MAX: f32 = 0.80;
const MIDTONE_CHROMA_SCALE: f32 = 0.085;
const WHEEL_LUMA_SCALE: f32 = 0.55;
const BLACK_ANCHOR_START: f32 = 0.015;
const BLACK_ANCHOR_END: f32 = 0.14;
const WHITE_ANCHOR_START: f32 = 0.84;
const WHITE_ANCHOR_END: f32 = 0.99;

// Targeted OKLCH color slice shaping constants.
const SLICE_NEUTRAL_CHROMA_THRESHOLD: f32 = 0.025;
const SLICE_NEUTRAL_GATE_LOW: f32 = 0.008;
const SLICE_NEUTRAL_CHROMA_RATIO: f32 = 0.45;
const SLICE_LIGHTNESS_BASE_FLOOR: f32 = 0.35;
const SLICE_LIGHTNESS_SIGMA_INV_SQ: f32 = 1.0 / (0.42 * 0.42);
const SLICE_UNIFORMITY_HUE_GAIN: f32 = 0.75;
const SLICE_UNIFORMITY_CHROMA_GAIN: f32 = 0.50;
const SLICE_LIGHTNESS_SCALE: f32 = 0.22;
const ISOLATE_OUTSIDE_LUMA_FLOOR: f32 = 0.72;
const CHROMA_EPSILON: f32 = 1.0e-5;
const ACTIVITY_EPSILON: f32 = 1.0e-4;
const SIMD_LANES: usize = 8;
#[cfg(not(target_arch = "wasm32"))]
const PARALLEL_PIXELS_PER_CHUNK: usize = 4096;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_PIXELS: usize = 65_536;

// Linear Display P3 -> Linear sRGB (D65) row-major 3x3 matrix.
const P3_TO_SRGB: [[f32; 3]; 3] = [
    [1.224_940_2, -0.224_940_18, 0.0],
    [-0.042_056_955, 1.042_057, 0.0],
    [-0.019_637_555, -0.078_636_04, 1.098_273_6],
];

/// Color and white-balance measurement sampled from a circular patch on a photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SampledPhotoColor {
    /// Gamma-encoded sRGB red channel (`0..=255`).
    pub srgb_r: u8,
    /// Gamma-encoded sRGB green channel (`0..=255`).
    pub srgb_g: u8,
    /// Gamma-encoded sRGB blue channel (`0..=255`).
    pub srgb_b: u8,
    /// Uppercase `#RRGGBB` hex string representing the sampled patch.
    pub hex: String,
    /// Perceptual `OKLCH` lightness (`0.0..=1.0`).
    pub oklch_l: f32,
    /// Perceptual `OKLCH` chroma (`>= 0.0`).
    pub oklch_c: f32,
    /// Perceptual `OKLCH` hue angle in degrees (`[0.0, 360.0)`).
    pub oklch_h_deg: f32,
    /// Manual Kelvin white balance (`[2000, 12000]`) that neutralizes the sampled patch to D65.
    pub suggested_temperature_k: f32,
    /// Manual green/magenta tint (`[-100, +100]`) that neutralizes the sampled patch to D65.
    pub suggested_tint: f32,
}

#[inline]
fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    if (edge1 - edge0).abs() <= 1.0e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn signed_hue_delta_deg(from_deg: f32, to_deg: f32) -> f32 {
    (to_deg - from_deg + HALF_CIRCLE_DEG).rem_euclid(FULL_CIRCLE_DEG) - HALF_CIRCLE_DEG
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

#[inline]
fn f32_to_u16(unit: f32) -> u16 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0, 65535] rounded float fits losslessly in u16"
    )]
    {
        (unit.clamp(0.0, 1.0) * U16_MAX_F32 + ROUND_HALF_UP) as u16
    }
}

#[inline]
fn iec_eotf_extended(enc: f32) -> f32 {
    if !enc.is_finite() || enc <= 0.0 {
        return 0.0;
    }
    if enc <= 1.0 {
        iec_61966_2_1_eotf(enc)
    } else {
        ((enc + SRGB_GAMMA_OFFSET) / SRGB_GAMMA_SCALE).powf(SRGB_EOTF_GAMMA)
    }
}

#[inline]
fn iec_oetf_extended(lin: f32) -> f32 {
    if !lin.is_finite() || lin <= 0.0 {
        return 0.0;
    }
    if lin <= 1.0 {
        iec_61966_2_1_oetf(lin)
    } else {
        SRGB_GAMMA_SCALE * lin.powf(SRGB_INV_GAMMA) - SRGB_GAMMA_OFFSET
    }
}

#[inline]
fn rescale_hdr_output_rgb(out_rgb: [f32; RGB_CHANNELS], hdr_scale: f32) -> [f32; RGB_CHANNELS] {
    if hdr_scale > 1.0 {
        [
            iec_oetf_extended(iec_61966_2_1_eotf(out_rgb[0]) * hdr_scale),
            iec_oetf_extended(iec_61966_2_1_eotf(out_rgb[1]) * hdr_scale),
            iec_oetf_extended(iec_61966_2_1_eotf(out_rgb[2]) * hdr_scale),
        ]
    } else {
        [
            out_rgb[0].clamp(0.0, 1.0),
            out_rgb[1].clamp(0.0, 1.0),
            out_rgb[2].clamp(0.0, 1.0),
        ]
    }
}

/// Solves `(temperature_k, tint)` to neutralize a linear D65 RGB patch using the exact closed-form
/// inverse of Filmic's shader/CPU white-balance gain curve.
#[must_use]
pub fn solve_wb_temperature_and_tint_from_linear_rgb(linear_rgb: [f32; 3]) -> (f32, f32) {
    let r = if linear_rgb[0].is_finite() {
        linear_rgb[0].max(WB_MIN_LINEAR_CHANNEL)
    } else {
        WB_MIN_LINEAR_CHANNEL
    };
    let g = if linear_rgb[1].is_finite() {
        linear_rgb[1].max(WB_MIN_LINEAR_CHANNEL)
    } else {
        WB_MIN_LINEAR_CHANNEL
    };
    let b = if linear_rgb[2].is_finite() {
        linear_rgb[2].max(WB_MIN_LINEAR_CHANNEL)
    } else {
        WB_MIN_LINEAR_CHANNEL
    };

    let warm_gain = (b / r).sqrt();
    let temp_ratio = warm_gain.powf(1.0 / WB_TEMP_GAIN_EXPONENT);
    let temp_k = if temp_ratio.is_finite() {
        (WB_NEUTRAL_KELVIN * temp_ratio).clamp(MIN_TEMP_K, MAX_TEMP_K)
    } else {
        DEFAULT_TEMP_K
    };

    let rb_geom = (r * b).sqrt().max(WB_MIN_LINEAR_CHANNEL);
    let g_over_rb = g / rb_geom;
    let denom = WB_TINT_RB_COMP_SCALE + g_over_rb * WB_TINT_GREEN_SCALE;
    let tint_norm = if denom.abs() > 1.0e-6 {
        (g_over_rb - 1.0) / denom
    } else {
        0.0
    };
    let tint = if tint_norm.is_finite() {
        (tint_norm * WB_TINT_DIVISOR).clamp(MIN_TINT, MAX_TINT)
    } else {
        0.0
    };
    (temp_k, tint)
}

fn average_circular_linear_patch(
    pixels: &[u8],
    width: u32,
    height: u32,
    center: (i32, i32),
    r_px: i32,
) -> [f32; 3] {
    let w_i32 = i32::try_from(width).unwrap_or(i32::MAX);
    let h_i32 = i32::try_from(height).unwrap_or(i32::MAX);
    let (cx, cy) = center;
    let r_sq = r_px * r_px;
    let lut = srgb_u8_to_linear_lut();
    let y0 = (cy - r_px).max(0);
    let y1 = (cy + r_px).min(h_i32 - 1);
    let x0 = (cx - r_px).max(0);
    let x1 = (cx + r_px).min(w_i32 - 1);

    let (mut sum_r, mut sum_g, mut sum_b, mut count) = (0.0_f64, 0.0_f64, 0.0_f64, 0_u64);
    for y in y0..=y1 {
        let dy = y - cy;
        let row_base = (usize::try_from(y).unwrap_or(0)) * (width as usize);
        for x in x0..=x1 {
            let dx = x - cx;
            if dx * dx + dy * dy <= r_sq {
                let off = (row_base + usize::try_from(x).unwrap_or(0)) * RGB_CHANNELS;
                sum_r += f64::from(lut[usize::from(pixels[off])]);
                sum_g += f64::from(lut[usize::from(pixels[off + 1])]);
                sum_b += f64::from(lut[usize::from(pixels[off + 2])]);
                count += 1;
            }
        }
    }
    let inv = if count > 0 {
        1.0 / (f64::from(u32::try_from(count).unwrap_or(u32::MAX)))
    } else {
        1.0
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "averaged unit [0, 1] linear channel fits cleanly in f32"
    )]
    [
        (sum_r * inv) as f32,
        (sum_g * inv) as f32,
        (sum_b * inv) as f32,
    ]
}

/// Samples a circular patch centered at normalized `(norm_x, norm_y)` on an `RGB8` image buffer in
/// linear light and returns sRGB swatch values, `OKLCH` coordinates, and neutralizing WB settings.
///
/// # Errors
///
/// Returns an error string when `width`/`height` is zero or `pixels` is shorter than `width * height * 3`.
pub fn sample_rgb8_color_and_wb(
    pixels: &[u8],
    width: u32,
    height: u32,
    norm_x: f32,
    norm_y: f32,
    radius_norm: f32,
) -> Result<SampledPhotoColor, String> {
    if width == 0 || height == 0 {
        return Err("Cannot sample color from an empty image".to_string());
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| "Image dimensions overflow RGB byte count".to_string())?;
    if pixels.len() < expected {
        return Err(format!(
            "RGB buffer too short for {width}x{height}: got {}, expected {expected}",
            pixels.len()
        ));
    }

    let nx = if norm_x.is_finite() {
        norm_x.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let ny = if norm_y.is_finite() {
        norm_y.clamp(0.0, 1.0)
    } else {
        0.5
    };
    let r_norm = if radius_norm.is_finite() && radius_norm > 0.0 {
        radius_norm.clamp(0.001, 0.15)
    } else {
        DEFAULT_SAMPLE_RADIUS_NORM
    };

    let min_edge = f64::from(width.min(height));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped normalized coordinate times u32 image bound fits cleanly in i32"
    )]
    let cx = (f64::from(nx) * f64::from(width.saturating_sub(1))).round() as i32;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped normalized coordinate times u32 image bound fits cleanly in i32"
    )]
    let cy = (f64::from(ny) * f64::from(height.saturating_sub(1))).round() as i32;
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped patch radius fits in [1, 24]"
    )]
    let r_px = ((f64::from(r_norm) * min_edge).round() as i32)
        .clamp(MIN_SAMPLE_RADIUS_PX, MAX_SAMPLE_RADIUS_PX);
    let lin = average_circular_linear_patch(pixels, width, height, (cx, cy), r_px);
    let srgb_r = f32_to_u8(iec_61966_2_1_oetf(lin[0]));
    let srgb_g = f32_to_u8(iec_61966_2_1_oetf(lin[1]));
    let srgb_b = f32_to_u8(iec_61966_2_1_oetf(lin[2]));
    let lab = linear_srgb_to_oklab_cpu(lin);
    let chroma = lab[1].hypot(lab[2]);
    let hue_deg = if chroma > CHROMA_EPSILON {
        (lab[2].atan2(lab[1]) * RAD_TO_DEG).rem_euclid(FULL_CIRCLE_DEG)
    } else {
        0.0
    };
    let (suggested_temperature_k, suggested_tint) =
        solve_wb_temperature_and_tint_from_linear_rgb(lin);

    Ok(SampledPhotoColor {
        srgb_r,
        srgb_g,
        srgb_b,
        hex: format!("#{srgb_r:02X}{srgb_g:02X}{srgb_b:02X}"),
        oklch_l: lab[0].clamp(0.0, 1.0),
        oklch_c: chroma,
        oklch_h_deg: hue_deg,
        suggested_temperature_k,
        suggested_tint,
    })
}

#[derive(Clone, Copy)]
pub(crate) struct PreparedThreeWay {
    pub(crate) active: bool,
    pub(crate) midpoint: f32,
    pub(crate) shadow_luma: f32,
    pub(crate) midtone_dir: [f32; 2],
    pub(crate) midtone_chroma_amp: f32,
    pub(crate) midtone_luma: f32,
    pub(crate) highlight_luma: f32,
}

#[derive(Clone, Copy)]
pub(crate) struct PreparedSlice {
    pub(crate) target_hue_deg: f32,
    pub(crate) target_chroma: f32,
    pub(crate) target_lightness: f32,
    pub(crate) smoothness_deg: f32,
    pub(crate) hue_shift_deg: f32,
    pub(crate) saturation_delta: f32,
    pub(crate) lightness_delta: f32,
    pub(crate) uniformity: f32,
    pub(crate) isolate_range_preview: bool,
}

impl PreparedSlice {
    fn from_slice(raw: &TargetedColorSlice) -> Self {
        let mut clean = *raw;
        clean.sanitize();
        Self {
            target_hue_deg: clean.target_hue_deg,
            target_chroma: clean.target_chroma,
            target_lightness: clean.target_lightness,
            smoothness_deg: clean.smoothness_deg,
            hue_shift_deg: clean.hue_shift_deg,
            saturation_delta: clean.saturation_delta,
            lightness_delta: clean.lightness_delta,
            uniformity: clean.uniformity,
            isolate_range_preview: clean.isolate_range_preview,
        }
    }
}

const SRGB_TO_LMS: [[f32; 3]; 3] = [
    [0.412_221_47, 0.536_332_55, 0.051_445_995],
    [0.211_903_5, 0.680_699_5, 0.107_396_96],
    [0.088_302_46, 0.281_718_85, 0.629_978_7],
];

fn mul_mat3(a: [[f32; 3]; 3], b: [[f32; 3]; 3]) -> [[f32; 3]; 3] {
    let mut out = [[0.0_f32; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            out[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    out
}

#[inline]
fn fast_cbrt_nonneg_f32x8(x: f32x8) -> f32x8 {
    let pos_mask = x.simd_gt(f32x8::splat(1e-30));
    let safe_x = pos_mask.select(x, f32x8::ONE);
    let arr = safe_x.to_array();
    let seed = f32x8::from_array([
        f32::from_bits(arr[0].to_bits() / 3 + 0x2a51_7d47),
        f32::from_bits(arr[1].to_bits() / 3 + 0x2a51_7d47),
        f32::from_bits(arr[2].to_bits() / 3 + 0x2a51_7d47),
        f32::from_bits(arr[3].to_bits() / 3 + 0x2a51_7d47),
        f32::from_bits(arr[4].to_bits() / 3 + 0x2a51_7d47),
        f32::from_bits(arr[5].to_bits() / 3 + 0x2a51_7d47),
        f32::from_bits(arr[6].to_bits() / 3 + 0x2a51_7d47),
        f32::from_bits(arr[7].to_bits() / 3 + 0x2a51_7d47),
    ]);
    let two = f32x8::splat(2.0);
    let two_x = two * safe_x;
    let y3_a = seed * seed * seed;
    let y1 = seed * ((y3_a + two_x) / (two * y3_a + safe_x));
    let y3_b = y1 * y1 * y1;
    let y2 = y1 * ((y3_b + two_x) / (two * y3_b + safe_x));
    pos_mask.select(y2, f32x8::ZERO)
}

#[inline]
fn smoothstep_x8(edge0: f32, edge1: f32, x: f32x8) -> f32x8 {
    let inv = 1.0 / (edge1 - edge0).max(1e-6);
    let t = ((x - f32x8::splat(edge0)) * f32x8::splat(inv))
        .max(f32x8::ZERO)
        .min(f32x8::ONE);
    t * t * (f32x8::splat(3.0) - f32x8::splat(2.0) * t)
}

#[inline]
fn apply_three_way_balance_x8(
    l_in: f32x8,
    mut a: f32x8,
    mut b: f32x8,
    tw: &PreparedThreeWay,
) -> (f32x8, f32x8, f32x8) {
    let l = l_in.max(f32x8::ZERO).min(f32x8::ONE);
    let black_anchor = smoothstep_x8(BLACK_ANCHOR_START, BLACK_ANCHOR_END, l);
    let white_anchor = f32x8::ONE - smoothstep_x8(WHITE_ANCHOR_START, WHITE_ANCHOR_END, l);
    let mid = tw.midpoint;

    let w_sh = black_anchor
        * (f32x8::ONE - smoothstep_x8((mid - 0.30).max(0.02), (mid + 0.08).min(0.96), l));
    let w_mid = (smoothstep_x8(0.05, mid, l)
        * (f32x8::ONE - smoothstep_x8(mid, 0.95, l))
        * f32x8::splat(4.0))
    .max(f32x8::ZERO)
    .min(f32x8::ONE);
    let w_hi = white_anchor * smoothstep_x8((mid - 0.08).max(0.04), (mid + 0.30).min(0.98), l);

    if tw.midtone_chroma_amp > ACTIVITY_EPSILON {
        let chroma_shift = w_mid * f32x8::splat(tw.midtone_chroma_amp);
        a += chroma_shift * f32x8::splat(tw.midtone_dir[0]);
        b += chroma_shift * f32x8::splat(tw.midtone_dir[1]);
    }
    let dl = w_sh * f32x8::splat(tw.shadow_luma)
        + w_mid * f32x8::splat(tw.midtone_luma)
        + w_hi * f32x8::splat(tw.highlight_luma);
    ((l + dl).max(f32x8::ZERO).min(f32x8::ONE), a, b)
}

pub(crate) struct AdvancedColorContext {
    pub(crate) three_way: PreparedThreeWay,
    pub(crate) slices: Vec<PreparedSlice>,
    pub(crate) any_isolate: bool,
    pub(crate) output_space: OutputColorSpace,
    rgb_to_lms: [[f32; 3]; 3],
    u8_to_lin: &'static [f32; 256],
}

impl AdvancedColorContext {
    pub(crate) fn from_recipe_if_active(recipe: &FilmRecipe) -> Option<Self> {
        if !recipe.has_advanced_color_edits() {
            return None;
        }
        let ctx = Self::from_recipe(recipe);
        (ctx.three_way.active || !ctx.slices.is_empty()).then_some(ctx)
    }

    pub(crate) fn from_recipe(recipe: &FilmRecipe) -> Self {
        let mut tw = recipe.color_balance_three_way;
        tw.sanitize();
        let balance = if recipe.split_balance.is_finite() {
            recipe.split_balance.clamp(-1.0, 1.0)
        } else {
            0.0
        };
        let midpoint = (BALANCE_BASE_MIDPOINT + balance * BALANCE_SHIFT_SCALE)
            .clamp(BALANCE_MIDPOINT_MIN, BALANCE_MIDPOINT_MAX);
        let midtone_dir = split_hue_unit_oklab_dir(tw.midtone_hue_deg, tw.midtone_saturation);
        let slices: Vec<PreparedSlice> = recipe
            .color_slices
            .iter()
            .filter(|s| s.is_active())
            .map(PreparedSlice::from_slice)
            .collect();
        let any_isolate = slices.iter().any(|s| s.isolate_range_preview);
        let rgb_to_lms = if recipe.color_space == OutputColorSpace::DisplayP3 {
            mul_mat3(SRGB_TO_LMS, P3_TO_SRGB)
        } else {
            SRGB_TO_LMS
        };
        Self {
            three_way: PreparedThreeWay {
                active: tw.is_active(),
                midpoint,
                shadow_luma: tw.shadow_luma * WHEEL_LUMA_SCALE,
                midtone_dir,
                midtone_chroma_amp: tw.midtone_saturation * MIDTONE_CHROMA_SCALE,
                midtone_luma: tw.midtone_luma * WHEEL_LUMA_SCALE,
                highlight_luma: tw.highlight_luma * WHEEL_LUMA_SCALE,
            },
            slices,
            any_isolate,
            output_space: recipe.color_space,
            rgb_to_lms,
            u8_to_lin: srgb_u8_to_linear_lut(),
        }
    }

    #[inline]
    fn grade_oklab_pixel(&self, mut lab: [f32; 3]) -> [f32; 3] {
        if self.three_way.active {
            lab = apply_three_way_balance(lab, &self.three_way);
        }
        if !self.slices.is_empty() {
            lab = apply_targeted_slices(lab, &self.slices, self.any_isolate);
        }
        lab
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_possible_wrap,
        reason = "bounded 2D wrapped dither coordinates fit losslessly in i32"
    )]
    fn process_rgb_chunk(&self, chunk: &mut [u8], base_pixel_index: usize) {
        let pixel_count = chunk.len() / RGB_CHANNELS;
        let simd_blocks = pixel_count / SIMD_LANES;
        let mut px_idx = 0_usize;

        let m = self.rgb_to_lms;
        let has_slices = !self.slices.is_empty();
        for _ in 0..simd_blocks {
            let mut lr = [0.0_f32; SIMD_LANES];
            let mut lg = [0.0_f32; SIMD_LANES];
            let mut lb = [0.0_f32; SIMD_LANES];
            for lane in 0..SIMD_LANES {
                let off = (px_idx + lane) * RGB_CHANNELS;
                lr[lane] = self.u8_to_lin[usize::from(chunk[off])];
                lg[lane] = self.u8_to_lin[usize::from(chunk[off + 1])];
                lb[lane] = self.u8_to_lin[usize::from(chunk[off + 2])];
            }

            let vr = f32x8::from_array(lr);
            let vg = f32x8::from_array(lg);
            let vb = f32x8::from_array(lb);
            let l_cone = (vr * m[0][0] + vg * m[0][1] + vb * m[0][2]).max(f32x8::ZERO);
            let m_cone = (vr * m[1][0] + vg * m[1][1] + vb * m[1][2]).max(f32x8::ZERO);
            let s_cone = (vr * m[2][0] + vg * m[2][1] + vb * m[2][2]).max(f32x8::ZERO);

            let l_root = fast_cbrt_nonneg_f32x8(l_cone);
            let m_root = fast_cbrt_nonneg_f32x8(m_cone);
            let s_root = fast_cbrt_nonneg_f32x8(s_cone);

            let mut vl = l_root * 0.210_454_26 + m_root * 0.793_617_8 - s_root * 0.004_072_047;
            let mut va = l_root * 1.977_998_5 - m_root * 2.428_592_2 + s_root * 0.450_593_7;
            let mut vb_ok = l_root * 0.025_904_037 + m_root * 0.782_771_77 - s_root * 0.808_675_77;

            if self.three_way.active {
                (vl, va, vb_ok) = apply_three_way_balance_x8(vl, va, vb_ok, &self.three_way);
            }
            let al = vl.to_array();
            let aa = va.to_array();
            let ab = vb_ok.to_array();

            let mut graded_block = [[0.0_f32; RGB_CHANNELS]; SIMD_LANES];
            for lane in 0..SIMD_LANES {
                let mut lab = [al[lane], aa[lane], ab[lane]];
                if has_slices {
                    lab = apply_targeted_slices(lab, &self.slices, self.any_isolate);
                }
                graded_block[lane] = gamut_safe_oklab_to_output_rgb(lab, self.output_space);
            }
            let gpx = base_pixel_index.saturating_add(px_idx);
            let off = px_idx * RGB_CHANNELS;
            quantize_rgb_tpdf_dither_simd(
                &graded_block,
                (gpx % RGB8_DITHER_ROW_WRAP) as i32,
                (gpx / RGB8_DITHER_ROW_WRAP) as i32,
                &mut chunk[off..off + SIMD_LANES * RGB_CHANNELS],
            );
            px_idx += SIMD_LANES;
        }

        while px_idx < pixel_count {
            let off = px_idx * RGB_CHANNELS;
            let r = self.u8_to_lin[usize::from(chunk[off])];
            let g = self.u8_to_lin[usize::from(chunk[off + 1])];
            let b = self.u8_to_lin[usize::from(chunk[off + 2])];
            let lin_srgb = if self.output_space == OutputColorSpace::DisplayP3 {
                [
                    P3_TO_SRGB[0][0] * r + P3_TO_SRGB[0][1] * g + P3_TO_SRGB[0][2] * b,
                    P3_TO_SRGB[1][0] * r + P3_TO_SRGB[1][1] * g + P3_TO_SRGB[1][2] * b,
                    P3_TO_SRGB[2][0] * r + P3_TO_SRGB[2][1] * g + P3_TO_SRGB[2][2] * b,
                ]
            } else {
                [r, g, b]
            };
            let lab = linear_srgb_to_oklab_cpu(lin_srgb);
            let out_rgb =
                gamut_safe_oklab_to_output_rgb(self.grade_oklab_pixel(lab), self.output_space);
            let gpx = base_pixel_index.saturating_add(px_idx);
            let quantized = quantize_rgb_tpdf_dither_scalar(
                out_rgb,
                (
                    (gpx % RGB8_DITHER_ROW_WRAP) as i32,
                    (gpx / RGB8_DITHER_ROW_WRAP) as i32,
                ),
            );
            chunk[off..off + RGB_CHANNELS].copy_from_slice(&quantized);
            px_idx += 1;
        }
    }

    #[inline]
    pub(crate) fn process_rgb_f32_pixel(&self, px: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
        let r_raw = iec_eotf_extended(px[0]);
        let g_raw = iec_eotf_extended(px[1]);
        let b_raw = iec_eotf_extended(px[2]);
        let hdr_scale = r_raw.max(g_raw).max(b_raw).max(1.0);
        let inv_scale = 1.0 / hdr_scale;
        let (r, g, b) = (r_raw * inv_scale, g_raw * inv_scale, b_raw * inv_scale);
        let lin_srgb = if self.output_space == OutputColorSpace::DisplayP3 {
            [
                P3_TO_SRGB[0][0] * r + P3_TO_SRGB[0][1] * g + P3_TO_SRGB[0][2] * b,
                P3_TO_SRGB[1][0] * r + P3_TO_SRGB[1][1] * g + P3_TO_SRGB[1][2] * b,
                P3_TO_SRGB[2][0] * r + P3_TO_SRGB[2][1] * g + P3_TO_SRGB[2][2] * b,
            ]
        } else {
            [r, g, b]
        };
        let lab = linear_srgb_to_oklab_cpu(lin_srgb);
        let out_rgb =
            gamut_safe_oklab_to_output_rgb(self.grade_oklab_pixel(lab), self.output_space);
        rescale_hdr_output_rgb(out_rgb, hdr_scale)
    }

    pub(crate) fn process_rgb_f32_chunk(&self, chunk: &mut [[f32; RGB_CHANNELS]]) {
        let pixel_count = chunk.len();
        let simd_blocks = pixel_count / SIMD_LANES;
        let mut px_idx = 0_usize;

        let m = self.rgb_to_lms;
        let has_slices = !self.slices.is_empty();
        for _ in 0..simd_blocks {
            let mut lr = [0.0_f32; SIMD_LANES];
            let mut lg = [0.0_f32; SIMD_LANES];
            let mut lb = [0.0_f32; SIMD_LANES];
            let mut scales = [1.0_f32; SIMD_LANES];
            for lane in 0..SIMD_LANES {
                let px = chunk[px_idx + lane];
                let rr = iec_eotf_extended(px[0]);
                let gg = iec_eotf_extended(px[1]);
                let bb = iec_eotf_extended(px[2]);
                let scale = rr.max(gg).max(bb).max(1.0);
                let inv = 1.0 / scale;
                scales[lane] = scale;
                lr[lane] = rr * inv;
                lg[lane] = gg * inv;
                lb[lane] = bb * inv;
            }

            let vr = f32x8::from_array(lr);
            let vg = f32x8::from_array(lg);
            let vb = f32x8::from_array(lb);
            let l_cone = (vr * m[0][0] + vg * m[0][1] + vb * m[0][2]).max(f32x8::ZERO);
            let m_cone = (vr * m[1][0] + vg * m[1][1] + vb * m[1][2]).max(f32x8::ZERO);
            let s_cone = (vr * m[2][0] + vg * m[2][1] + vb * m[2][2]).max(f32x8::ZERO);

            let l_root = fast_cbrt_nonneg_f32x8(l_cone);
            let m_root = fast_cbrt_nonneg_f32x8(m_cone);
            let s_root = fast_cbrt_nonneg_f32x8(s_cone);

            let mut vl = l_root * 0.210_454_26 + m_root * 0.793_617_8 - s_root * 0.004_072_047;
            let mut va = l_root * 1.977_998_5 - m_root * 2.428_592_2 + s_root * 0.450_593_7;
            let mut vb_ok = l_root * 0.025_904_037 + m_root * 0.782_771_77 - s_root * 0.808_675_77;

            if self.three_way.active {
                (vl, va, vb_ok) = apply_three_way_balance_x8(vl, va, vb_ok, &self.three_way);
            }
            let al = vl.to_array();
            let aa = va.to_array();
            let ab = vb_ok.to_array();

            for lane in 0..SIMD_LANES {
                let mut lab = [al[lane], aa[lane], ab[lane]];
                if has_slices {
                    lab = apply_targeted_slices(lab, &self.slices, self.any_isolate);
                }
                let out_rgb = gamut_safe_oklab_to_output_rgb(lab, self.output_space);
                chunk[px_idx + lane] = rescale_hdr_output_rgb(out_rgb, scales[lane]);
            }
            px_idx += SIMD_LANES;
        }

        while px_idx < pixel_count {
            chunk[px_idx] = self.process_rgb_f32_pixel(chunk[px_idx]);
            px_idx += 1;
        }
    }
}

#[inline]
fn apply_three_way_balance(mut lab: [f32; 3], tw: &PreparedThreeWay) -> [f32; 3] {
    let l = lab[0].clamp(0.0, 1.0);
    let black_anchor = smoothstep(BLACK_ANCHOR_START, BLACK_ANCHOR_END, l);
    let white_anchor = 1.0 - smoothstep(WHITE_ANCHOR_START, WHITE_ANCHOR_END, l);
    let mid = tw.midpoint;

    let w_sh = black_anchor * (1.0 - smoothstep((mid - 0.30).max(0.02), (mid + 0.08).min(0.96), l));
    let w_mid = (smoothstep(0.05, mid, l) * (1.0 - smoothstep(mid, 0.95, l)) * 4.0).clamp(0.0, 1.0);
    let w_hi = white_anchor * smoothstep((mid - 0.08).max(0.04), (mid + 0.30).min(0.98), l);

    if tw.midtone_chroma_amp > ACTIVITY_EPSILON {
        let chroma_shift = tw.midtone_chroma_amp * w_mid;
        lab[1] += tw.midtone_dir[0] * chroma_shift;
        lab[2] += tw.midtone_dir[1] * chroma_shift;
    }
    let dl = w_sh * tw.shadow_luma + w_mid * tw.midtone_luma + w_hi * tw.highlight_luma;
    lab[0] = (l + dl).clamp(0.0, 1.0);
    lab
}

#[inline]
fn apply_targeted_slices(
    mut lab: [f32; 3],
    slices: &[PreparedSlice],
    any_isolate: bool,
) -> [f32; 3] {
    let mut l = lab[0].clamp(0.0, 1.0);
    let mut chroma = lab[1].hypot(lab[2]);
    let mut hue_deg = if chroma > CHROMA_EPSILON {
        (lab[2].atan2(lab[1]) * RAD_TO_DEG).rem_euclid(FULL_CIRCLE_DEG)
    } else {
        0.0
    };
    let mut max_isolate_weight = 0.0_f32;
    let mut modified = false;

    for slice in slices {
        let d_hue = signed_hue_delta_deg(slice.target_hue_deg, hue_deg).abs();
        if d_hue >= slice.smoothness_deg {
            continue;
        }
        let w_hue = f32::midpoint(
            1.0,
            (std::f32::consts::PI * d_hue / slice.smoothness_deg).cos(),
        );
        let w_chroma = if slice.target_chroma > SLICE_NEUTRAL_CHROMA_THRESHOLD {
            let hi = (slice.target_chroma * SLICE_NEUTRAL_CHROMA_RATIO)
                .max(SLICE_NEUTRAL_CHROMA_THRESHOLD);
            smoothstep(SLICE_NEUTRAL_GATE_LOW, hi, chroma)
        } else {
            1.0
        };
        let dl_ref = l - slice.target_lightness;
        let w_luma = SLICE_LIGHTNESS_BASE_FLOOR
            + (1.0 - SLICE_LIGHTNESS_BASE_FLOOR)
                * (-dl_ref * dl_ref * SLICE_LIGHTNESS_SIGMA_INV_SQ).exp();
        let weight = (w_hue * w_chroma * w_luma).clamp(0.0, 1.0);
        if weight <= ACTIVITY_EPSILON {
            continue;
        }
        if slice.isolate_range_preview {
            max_isolate_weight = max_isolate_weight.max(weight);
        }
        if slice.uniformity > ACTIVITY_EPSILON {
            let hue_pull = signed_hue_delta_deg(hue_deg, slice.target_hue_deg);
            hue_deg = (hue_deg + hue_pull * weight * slice.uniformity * SLICE_UNIFORMITY_HUE_GAIN)
                .rem_euclid(FULL_CIRCLE_DEG);
            chroma += (slice.target_chroma - chroma)
                * weight
                * slice.uniformity
                * SLICE_UNIFORMITY_CHROMA_GAIN;
            modified = true;
        }
        if slice.hue_shift_deg.abs() > ACTIVITY_EPSILON {
            hue_deg = (hue_deg + weight * slice.hue_shift_deg).rem_euclid(FULL_CIRCLE_DEG);
            modified = true;
        }
        if slice.saturation_delta.abs() > ACTIVITY_EPSILON {
            chroma = (chroma * (1.0 + weight * slice.saturation_delta).max(0.0)).max(0.0);
            modified = true;
        }
        if slice.lightness_delta.abs() > ACTIVITY_EPSILON {
            l = (l + weight * slice.lightness_delta * SLICE_LIGHTNESS_SCALE).clamp(0.0, 1.0);
            modified = true;
        }
    }

    if !modified && !any_isolate {
        lab[0] = l;
        return lab;
    }

    if any_isolate {
        chroma *= max_isolate_weight;
        l *= ISOLATE_OUTSIDE_LUMA_FLOOR + (1.0 - ISOLATE_OUTSIDE_LUMA_FLOOR) * max_isolate_weight;
    }

    let hue_rad = hue_deg * DEG_TO_RAD;
    lab[0] = l;
    let (sin_h, cos_h) = hue_rad.sin_cos();
    lab[1] = chroma * cos_h;
    lab[2] = chroma * sin_h;
    lab
}

/// Applies 3-way `OKab` color balance wheels (midtones + shadow/midtone/highlight luma) and
/// targeted `OKLCH` point-color slices in place to an output-space `RGB8` image.
///
/// Immediate zero-cost no-op when `!recipe.has_advanced_color_edits()`.
pub fn apply_advanced_color_to_rgb8_in_place(rgb: &mut [u8], recipe: &FilmRecipe) {
    if rgb.len() < RGB_CHANNELS || !recipe.has_advanced_color_edits() {
        return;
    }
    let ctx = AdvancedColorContext::from_recipe(recipe);
    if !ctx.three_way.active && ctx.slices.is_empty() {
        return;
    }
    let usable_len = (rgb.len() / RGB_CHANNELS) * RGB_CHANNELS;
    let slice = &mut rgb[..usable_len];
    #[cfg(not(target_arch = "wasm32"))]
    {
        let chunk_bytes = PARALLEL_PIXELS_PER_CHUNK * RGB_CHANNELS;
        if slice.len() >= MIN_PARALLEL_PIXELS * RGB_CHANNELS {
            slice
                .par_chunks_mut(chunk_bytes)
                .enumerate()
                .for_each(|(chunk_idx, chunk)| {
                    ctx.process_rgb_chunk(chunk, chunk_idx * PARALLEL_PIXELS_PER_CHUNK);
                });
            return;
        }
    }
    ctx.process_rgb_chunk(slice, 0);
}

/// Applies 3-way `OKab` color balance wheels and targeted `OKLCH` color slices in place to
/// unquantized display-encoded `[0.0, 1.0]` `f32` RGB pixels prior to 16-bit quantization or
/// 8-bit R2-TPDF dithering.
///
/// Immediate zero-cost no-op when `!recipe.has_advanced_color_edits()`.
pub fn apply_advanced_color_to_rgb_f32_in_place(
    pixels: &mut [[f32; RGB_CHANNELS]],
    recipe: &FilmRecipe,
) {
    if pixels.is_empty() || !recipe.has_advanced_color_edits() {
        return;
    }
    let ctx = AdvancedColorContext::from_recipe(recipe);
    if !ctx.three_way.active && ctx.slices.is_empty() {
        return;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        if pixels.len() >= MIN_PARALLEL_PIXELS {
            pixels
                .par_chunks_mut(PARALLEL_PIXELS_PER_CHUNK)
                .for_each(|chunk| ctx.process_rgb_f32_chunk(chunk));
            return;
        }
    }
    ctx.process_rgb_f32_chunk(pixels);
}

/// Quantizes unquantized `[0.0, 1.0]` display-encoded `f32` RGB pixels into packed interleaved
/// 16-bit unsigned samples (`width * height * 3`) without intermediate 8-bit rounding.
#[must_use]
pub fn quantize_rgb_f32_to_rgb16(pixels: &[[f32; RGB_CHANNELS]]) -> Vec<u16> {
    let mut out = vec![0_u16; pixels.len().saturating_mul(RGB_CHANNELS)];
    let write_chunk = |(src, dst): (&[[f32; RGB_CHANNELS]], &mut [u16])| {
        for (px, dst_px) in src.iter().zip(dst.as_chunks_mut::<RGB_CHANNELS>().0) {
            dst_px[0] = f32_to_u16(px[0]);
            dst_px[1] = f32_to_u16(px[1]);
            dst_px[2] = f32_to_u16(px[2]);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        if pixels.len() >= MIN_PARALLEL_PIXELS {
            pixels
                .par_chunks(PARALLEL_PIXELS_PER_CHUNK)
                .zip(out.par_chunks_mut(PARALLEL_PIXELS_PER_CHUNK * RGB_CHANNELS))
                .for_each(write_chunk);
            return out;
        }
    }
    write_chunk((pixels, &mut out));
    out
}

/// Applies 3-way color balance wheels and targeted `OKLCH` color slices in unquantized 32-bit
/// floating-point space, then applies R2-TPDF dithering into packed `RGB8` bytes.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    reason = "bounded image pixel coordinates fit cleanly in i32 for TPDF hash"
)]
pub fn apply_advanced_color_and_tpdf_dither_f32_to_rgb8(
    pixels: &mut [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) -> Vec<u8> {
    let w = width as usize;
    let h = height as usize;
    let expected = w.saturating_mul(h);
    if expected == 0 || pixels.len() < expected {
        return vec![0_u8; expected.saturating_mul(RGB_CHANNELS)];
    }
    let usable = &mut pixels[..expected];
    apply_advanced_color_to_rgb_f32_in_place(usable, recipe);
    let mut out = vec![0_u8; expected.saturating_mul(RGB_CHANNELS)];
    let row_bytes = w * RGB_CHANNELS;
    let dither_row = |(py, (src_row, dst_row)): (usize, (&[[f32; RGB_CHANNELS]], &mut [u8]))| {
        let gy = py as i32;
        let mut px = 0_usize;
        while px + SIMD_LANES <= w {
            let block: [[f32; RGB_CHANNELS]; SIMD_LANES] =
                std::array::from_fn(|lane| src_row[px + lane]);
            let off = px * RGB_CHANNELS;
            quantize_rgb_tpdf_dither_simd(
                &block,
                px as i32,
                gy,
                &mut dst_row[off..off + SIMD_LANES * RGB_CHANNELS],
            );
            px += SIMD_LANES;
        }
        while px < w {
            let off = px * RGB_CHANNELS;
            let q = quantize_rgb_tpdf_dither_scalar(src_row[px], (px as i32, gy));
            dst_row[off..off + RGB_CHANNELS].copy_from_slice(&q);
            px += 1;
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    {
        if expected >= MIN_PARALLEL_PIXELS {
            usable
                .par_chunks_exact(w)
                .zip(out.par_chunks_exact_mut(row_bytes))
                .enumerate()
                .for_each(dither_row);
            return out;
        }
    }
    usable
        .chunks_exact(w)
        .zip(out.chunks_exact_mut(row_bytes))
        .enumerate()
        .for_each(dither_row);
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::recipe::ColorBalanceThreeWay;

    const RAMP_LEN: usize = 256;
    const SUB_LSB_START: f32 = 0.5000;
    const SUB_LSB_SPAN: f32 = 1.0 / 255.0;
    const MIN_DISTINCT_SUB_LSB_U16: usize = 200;
    const DITHER_GRID_W: u32 = 64;
    const DITHER_GRID_H: u32 = 64;
    const DITHER_MEAN_TOLERANCE: f32 = 0.75;

    fn sample_advanced_recipe(space: OutputColorSpace) -> FilmRecipe {
        let mut recipe = FilmRecipe {
            color_space: space,
            color_balance_three_way: ColorBalanceThreeWay {
                midtone_hue_deg: 42.0,
                midtone_saturation: 0.35,
                shadow_luma: -0.08,
                midtone_luma: 0.06,
                highlight_luma: 0.04,
            },
            ..FilmRecipe::default()
        };
        recipe.color_slices.push(TargetedColorSlice {
            target_hue_deg: 40.0,
            target_chroma: 0.10,
            target_lightness: 0.55,
            smoothness_deg: 60.0,
            hue_shift_deg: 12.0,
            saturation_delta: 0.25,
            lightness_delta: 0.10,
            uniformity: 0.15,
            isolate_range_preview: false,
        });
        recipe
    }

    #[test]
    fn f32_advanced_color_matches_rgb8_within_one_lsb() {
        for space in [OutputColorSpace::Srgb, OutputColorSpace::DisplayP3] {
            let recipe = sample_advanced_recipe(space);
            let mut u8_buf = Vec::with_capacity(67 * RGB_CHANNELS);
            let mut f32_buf = Vec::with_capacity(67);
            for i in 0_u8..67 {
                let r = i.wrapping_mul(37);
                let g = i.wrapping_mul(73).wrapping_add(19);
                let b = i.wrapping_mul(113).wrapping_add(83);
                u8_buf.extend_from_slice(&[r, g, b]);
                f32_buf.push([
                    f32::from(r) / 255.0,
                    f32::from(g) / 255.0,
                    f32::from(b) / 255.0,
                ]);
            }
            apply_advanced_color_to_rgb8_in_place(&mut u8_buf, &recipe);
            apply_advanced_color_to_rgb_f32_in_place(&mut f32_buf, &recipe);
            for (idx, px) in f32_buf.iter().enumerate() {
                for ch in 0..RGB_CHANNELS {
                    let expected = u8_buf[idx * RGB_CHANNELS + ch];
                    let actual = f32_to_u8(px[ch]);
                    assert!(
                        expected.abs_diff(actual) <= 1,
                        "space={space:?} px={idx} ch={ch} expected={expected} actual={actual}"
                    );
                }
            }
        }
    }

    #[test]
    fn f32_advanced_color_preserves_sub_8bit_monotonic_16bit_ramp() {
        let recipe = sample_advanced_recipe(OutputColorSpace::Srgb);
        #[expect(
            clippy::cast_precision_loss,
            reason = "RAMP_LEN=256 fits losslessly in f32"
        )]
        let denom = (RAMP_LEN - 1) as f32;
        let mut ramp: Vec<[f32; RGB_CHANNELS]> = (0..RAMP_LEN)
            .map(|i| {
                #[expect(clippy::cast_precision_loss, reason = "i < 256 fits losslessly in f32")]
                let t = i as f32 / denom;
                let base = SUB_LSB_START + t * SUB_LSB_SPAN;
                [
                    base,
                    (base * 0.92).clamp(0.0, 1.0),
                    (base * 0.78).clamp(0.0, 1.0),
                ]
            })
            .collect();
        apply_advanced_color_to_rgb_f32_in_place(&mut ramp, &recipe);
        let q16 = quantize_rgb_f32_to_rgb16(&ramp);
        let red_vals: Vec<u16> = q16
            .as_chunks::<RGB_CHANNELS>()
            .0
            .iter()
            .map(|px| px[0])
            .collect();
        for pair in red_vals.windows(2) {
            assert!(
                pair[1] >= pair[0],
                "sub-8bit ramp must stay monotonic in u16: {} -> {}",
                pair[0],
                pair[1]
            );
        }
        let distinct: BTreeSet<u16> = red_vals.iter().copied().collect();
        assert!(
            distinct.len() > MIN_DISTINCT_SUB_LSB_U16,
            "expected > {MIN_DISTINCT_SUB_LSB_U16} distinct u16 red levels across 1 8-bit LSB, got {}",
            distinct.len()
        );
    }

    #[test]
    fn tpdf_dither_after_f32_advanced_color_tracks_unquantized_mean() {
        let recipe = sample_advanced_recipe(OutputColorSpace::Srgb);
        let count = (DITHER_GRID_W * DITHER_GRID_H) as usize;
        let mut ref_px = vec![[0.4123_f32, 0.3517_f32, 0.2891_f32]];
        apply_advanced_color_to_rgb_f32_in_place(&mut ref_px, &recipe);
        let mut grid = vec![[0.4123_f32, 0.3517_f32, 0.2891_f32]; count];
        let dithered = apply_advanced_color_and_tpdf_dither_f32_to_rgb8(
            &mut grid,
            DITHER_GRID_W,
            DITHER_GRID_H,
            &recipe,
        );
        assert_eq!(dithered.len(), count * RGB_CHANNELS);
        #[expect(
            clippy::cast_precision_loss,
            reason = "4096 pixels fits losslessly in f32"
        )]
        let inv_count = 1.0 / (count as f32);
        for ch in 0..RGB_CHANNELS {
            let sum: u32 = dithered
                .as_chunks::<RGB_CHANNELS>()
                .0
                .iter()
                .map(|px| u32::from(px[ch]))
                .sum();
            #[expect(clippy::cast_precision_loss, reason = "sum <= 4096*255 fits in f32")]
            let mean = (sum as f32) * inv_count;
            let target = ref_px[0][ch] * 255.0;
            assert!(
                (mean - target).abs() <= DITHER_MEAN_TOLERANCE,
                "ch={ch} mean={mean} target={target}"
            );
        }
    }
}
