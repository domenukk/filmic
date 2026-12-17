//! 256-bin RGB/luma histograms, fixed `64 KiB` column-histogram 64-column IRE waveform,
//! SIMD box-averaged downscaling, clipping & dynamic range estimation, and 24-bit `BMP` encoding.

use std::borrow::Cow;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use wide::{f32x8, i32x8};

use crate::{
    awb::{AwbMethod, DAYLIGHT_REFERENCE_K, LUMA_B, LUMA_G, LUMA_R, estimate_awb_kelvin_and_tint},
    error::CameraMeteringError,
    focus_and_spot::compute_central_patch_sharpness,
    vectorscope::{NormalizedScopes2dBins, compute_2d_scopes_rgb8_simd},
};

/// Bin count (`256`) for luma and per-channel RGB histograms.
pub const HISTOGRAM_BIN_COUNT: usize = 256;
/// Horizontal column count (`64`) for the IRE waveform monitor.
pub const WAVEFORM_COLUMN_COUNT: usize = 64;
/// Default maximum edge (`256` px) for real-time downscaled metering.
pub const DEFAULT_SCOPE_MAX_DIM: u32 = 256;

const SHADOW_CLIP_MAX_BIN: usize = 5;
const HIGHLIGHT_CLIP_MIN_BIN: usize = 250;
const SIMD_LANES: usize = 8;
const INV_U8_MAX: f32 = 1.0 / 255.0;
const U8_MAX_F32: f32 = 255.0;
const IRE_SCALE: f32 = 100.0;
const IRE_SCALE_F64: f64 = 100.0;
const U8_MAX_F64: f64 = 255.0;
const SRGB_EOTF_CUTOFF: f32 = 0.04045;
const SRGB_EOTF_LINEAR_DIVISOR: f32 = 12.92;
const SRGB_EOTF_GAMMA_OFFSET: f32 = 0.055;
const SRGB_EOTF_GAMMA_SCALE: f32 = 1.055;
const SRGB_EOTF_GAMMA_EXP: f32 = 2.4;
const DR_PERCENTILE_DENOM: u64 = 100;
const DR_HIGH_PERCENTILE: u64 = 99;
const DR_MIN_PERCENTILE_TARGET: u64 = 1;
const DR_LOW_BIN_FLOOR: usize = 1;
const DR_HIGH_BIN_DEFAULT: usize = HISTOGRAM_BIN_COUNT - 1;
const DR_MIN_LINEAR_FLOOR: f32 = 1.0e-4;
const DR_MAX_STOPS: f32 = 16.0;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PIXELS: usize = 65_536;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_ROWS_PER_TASK: usize = 32;

/// Pixel crop rectangle `(x, y, width, height)` for region-restricted metering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CropRect {
    /// Left column offset in pixels.
    pub x: u32,
    /// Top row offset in pixels.
    pub y: u32,
    /// Region width in pixels.
    pub width: u32,
    /// Region height in pixels.
    pub height: u32,
}

/// Vertical column percentile summary of the IRE luminance and RGB parade waveform monitor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WaveformColumnStats {
    /// Normalized horizontal coordinate in `[0.0, 1.0]`.
    pub x_norm: f32,
    /// Column minimum luminance (`0.0..=100.0` IRE).
    pub min_ire: f32,
    /// Column 10th-percentile luminance (`0.0..=100.0` IRE).
    pub p10_ire: f32,
    /// Column median luminance (`0.0..=100.0` IRE).
    pub median_ire: f32,
    /// Column 90th-percentile luminance (`0.0..=100.0` IRE).
    pub p90_ire: f32,
    /// Column maximum luminance (`0.0..=100.0` IRE).
    pub max_ire: f32,
    /// Column mean red level (`0.0..=100.0` IRE).
    pub mean_r_ire: f32,
    /// Column mean green level (`0.0..=100.0` IRE).
    pub mean_g_ire: f32,
    /// Column mean blue level (`0.0..=100.0` IRE).
    pub mean_b_ire: f32,
}

/// Complete frame metering report combining histograms, IRE waveform, clipping, dynamic range,
/// focus sharpness, auto white balance, `64×64` `OKab` vectorscope, and `3×64×64` RGB parade.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FrameMetering {
    /// 256-bin Rec.709 luminance histogram.
    pub luma_histogram: Vec<u32>,
    /// 256-bin red channel histogram.
    pub red_histogram: Vec<u32>,
    /// 256-bin green channel histogram.
    pub green_histogram: Vec<u32>,
    /// 256-bin blue channel histogram.
    pub blue_histogram: Vec<u32>,
    /// Up to 64 horizontal IRE waveform columns.
    pub waveform_columns: Vec<WaveformColumnStats>,
    /// Fraction of pixels (`0.0..=1.0`) in bins `0..=5` (`< 2%` luma).
    pub shadow_clipping_ratio: f32,
    /// Fraction of pixels (`0.0..=1.0`) in bins `250..=255` (`> 98%` luma).
    pub highlight_clipping_ratio: f32,
    /// Frame mean luminance in IRE (`0.0..=100.0`).
    pub mean_luma_ire: f32,
    /// Estimated scene dynamic range (`P1..P99`) in EV stops (`0.0..=16.0`).
    pub dynamic_range_stops: f32,
    /// Central-patch noise-cored Sobel sharpness score (`0.0..=100.0`).
    pub focus_sharpness_score: f32,
    /// Estimated correlated color temperature in Kelvin (`2000.0..=12000.0`).
    pub estimated_temperature_k: f32,
    /// Estimated green/magenta tint (`-100.0..=100.0`).
    pub estimated_tint: f32,
    /// `64 × 64` (`4,096`) normalized `[0.0..=1.0]` `OKab` vectorscope bins.
    pub vectorscope_bins: Vec<f32>,
    /// `3 × 64 × 64` (`12,288`) normalized `[0.0..=1.0]` RGB parade bins.
    pub rgb_parade_bins: Vec<f32>,
}

impl FrameMetering {
    /// Returns a zeroed [`FrameMetering`] report.
    #[must_use]
    pub fn empty() -> Self {
        Self {
            luma_histogram: vec![0; HISTOGRAM_BIN_COUNT],
            red_histogram: vec![0; HISTOGRAM_BIN_COUNT],
            green_histogram: vec![0; HISTOGRAM_BIN_COUNT],
            blue_histogram: vec![0; HISTOGRAM_BIN_COUNT],
            waveform_columns: Vec::new(),
            shadow_clipping_ratio: 0.0,
            highlight_clipping_ratio: 0.0,
            mean_luma_ire: 0.0,
            dynamic_range_stops: 0.0,
            focus_sharpness_score: 0.0,
            estimated_temperature_k: DAYLIGHT_REFERENCE_K,
            estimated_tint: 0.0,
            vectorscope_bins: Vec::new(),
            rgb_parade_bins: Vec::new(),
        }
    }
}

#[inline]
#[expect(
    clippy::cast_sign_loss,
    reason = "non-negative u8 sums fit cleanly in non-negative i32 lanes"
)]
fn sum_rgb_span_simd(span: &[[u8; 3]]) -> (u64, u64, u64) {
    let (blks, rem) = span.as_chunks::<SIMD_LANES>();
    let (mut vr, mut vg, mut vb) = (i32x8::ZERO, i32x8::ZERO, i32x8::ZERO);
    for blk in blks {
        vr += i32x8::from(blk.map(|p| i32::from(p[0])));
        vg += i32x8::from(blk.map(|p| i32::from(p[1])));
        vb += i32x8::from(blk.map(|p| i32::from(p[2])));
    }
    let mut sr = vr.reduce_add() as u64;
    let mut sg = vg.reduce_add() as u64;
    let mut sb = vb.reduce_add() as u64;
    for &[r, g, b] in rem {
        sr += u64::from(r);
        sg += u64::from(g);
        sb += u64::from(b);
    }
    (sr, sg, sb)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "averaged 8-bit RGB channels fit in u8"
)]
fn box_downscale_row(
    src_pixels: &[[u8; 3]],
    sw: usize,
    y_start: usize,
    y_end: usize,
    x_ranges: &[(usize, usize)],
    dst_row: &mut [[u8; 3]],
) {
    let row_count = (y_end - y_start) as u64;
    for (&(sx0, sx1), dst_px) in x_ranges.iter().zip(dst_row.iter_mut()) {
        let (mut sr, mut sg, mut sb) = (0_u64, 0_u64, 0_u64);
        for sy in y_start..y_end {
            let row_off = sy * sw;
            let (rr, rg, rb) = sum_rgb_span_simd(&src_pixels[row_off + sx0..row_off + sx1]);
            sr += rr;
            sg += rg;
            sb += rb;
        }
        let count = row_count * ((sx1 - sx0) as u64);
        let half = count / 2;
        *dst_px = [
            ((sr + half) / count) as u8,
            ((sg + half) / count) as u8,
            ((sb + half) / count) as u8,
        ];
    }
}

struct DownscaleRegion {
    src_width: usize,
    origin_x: usize,
    origin_y: usize,
    region_w: usize,
    region_h: usize,
    out_w: usize,
    out_h: usize,
}

fn box_downscale_rgb_region_simd(rgb: &[u8], region: &DownscaleRegion) -> Vec<u8> {
    let DownscaleRegion {
        src_width: sw,
        origin_x: rx,
        origin_y: ry,
        region_w: rw,
        region_h: rh,
        out_w: ow,
        out_h: oh,
    } = *region;
    let src_pixels = rgb.as_chunks::<3>().0;
    let x_ranges: Vec<(usize, usize)> = (0..ow)
        .map(|dx| {
            let sx0 = rx + (dx * rw) / ow;
            let sx1 = (rx + ((dx + 1) * rw) / ow).max(sx0 + 1).min(rx + rw);
            (sx0, sx1)
        })
        .collect();
    let mut out = vec![0_u8; ow * oh * 3];
    let dst_pixels = out.as_chunks_mut::<3>().0;

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if rw.saturating_mul(rh) >= MIN_PARALLEL_PIXELS {
        dst_pixels
            .par_chunks_exact_mut(ow)
            .enumerate()
            .for_each(|(dy, dst_row)| {
                let sy0 = ry + (dy * rh) / oh;
                let sy1 = (ry + ((dy + 1) * rh) / oh).max(sy0 + 1).min(ry + rh);
                box_downscale_row(src_pixels, sw, sy0, sy1, &x_ranges, dst_row);
            });
        return out;
    }

    for (dy, dst_row) in dst_pixels.chunks_exact_mut(ow).enumerate() {
        let sy0 = ry + (dy * rh) / oh;
        let sy1 = (ry + ((dy + 1) * rh) / oh).max(sy0 + 1).min(ry + rh);
        box_downscale_row(src_pixels, sw, sy0, sy1, &x_ranges, dst_row);
    }
    out
}

/// Anti-aliased SIMD box-averaged aspect-preserving downscaler capping `max(w, h) <= max_scope_dim`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded by max_scope_dim (u32)"
)]
pub fn downscale_rgb_for_scopes(
    rgb: &[u8],
    width: u32,
    height: u32,
    max_scope_dim: u32,
) -> (Cow<'_, [u8]>, u32, u32) {
    let limit = max_scope_dim.max(1);
    let max_d = width.max(height);
    if width == 0 || height == 0 || max_d <= limit {
        return (Cow::Borrowed(rgb), width, height);
    }
    let dw = ((u64::from(width) * u64::from(limit)) / u64::from(max_d)).max(1) as u32;
    let dh = ((u64::from(height) * u64::from(limit)) / u64::from(max_d)).max(1) as u32;
    let (sw, sh, ow, oh) = (width as usize, height as usize, dw as usize, dh as usize);
    let Some(expected) = sw.checked_mul(sh).and_then(|px| px.checked_mul(3)) else {
        return (Cow::Borrowed(&[]), 0, 0);
    };
    if rgb.len() < expected {
        return (Cow::Borrowed(&[]), 0, 0);
    }
    let out = box_downscale_rgb_region_simd(
        &rgb[..expected],
        &DownscaleRegion {
            src_width: sw,
            origin_x: 0,
            origin_y: 0,
            region_w: sw,
            region_h: sh,
            out_w: ow,
            out_h: oh,
        },
    );
    (Cow::Owned(out), dw, dh)
}

#[inline]
fn u32_lossless_f32(val: u32) -> f32 {
    f32::from(u16::try_from(val >> 16).unwrap_or(0)) * 65_536.0
        + f32::from(u16::try_from(val & 0xFFFF).unwrap_or(0))
}

struct MeteringAccum {
    luma_histogram: Vec<u32>,
    red_histogram: Vec<u32>,
    green_histogram: Vec<u32>,
    blue_histogram: Vec<u32>,
    col_luma_hists: Vec<u32>,
    col_rgb_sums: Vec<[u64; 3]>,
    col_counts: Vec<usize>,
    luma_sum: f64,
}

impl MeteringAccum {
    fn new_boxed(col_count: usize) -> Box<Self> {
        Box::new(Self {
            luma_histogram: vec![0_u32; HISTOGRAM_BIN_COUNT],
            red_histogram: vec![0_u32; HISTOGRAM_BIN_COUNT],
            green_histogram: vec![0_u32; HISTOGRAM_BIN_COUNT],
            blue_histogram: vec![0_u32; HISTOGRAM_BIN_COUNT],
            col_luma_hists: vec![0_u32; col_count.saturating_mul(HISTOGRAM_BIN_COUNT)],
            col_rgb_sums: vec![[0; 3]; col_count],
            col_counts: vec![0; col_count],
            luma_sum: 0.0,
        })
    }

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped [0.0, 255.0] luma bins fit in usize"
    )]
    fn accumulate_row(&mut self, row_pixels: &[[u8; 3]], col_lut: &[usize]) {
        let red_w = f32x8::splat(LUMA_R);
        let green_w = f32x8::splat(LUMA_G);
        let blue_w = f32x8::splat(LUMA_B);
        let v_inv255 = f32x8::splat(INV_U8_MAX);
        let v_255 = f32x8::splat(U8_MAX_F32);

        let (blks, rem) = row_pixels.as_chunks::<SIMD_LANES>();
        for (bi, blk) in blks.iter().enumerate() {
            let rf = f32x8::from(blk.map(|p| f32::from(p[0]))) * v_inv255;
            let gf = f32x8::from(blk.map(|p| f32::from(p[1]))) * v_inv255;
            let bf = f32x8::from(blk.map(|p| f32::from(p[2]))) * v_inv255;
            let y_clamped = (red_w * rf + green_w * gf + blue_w * bf)
                .max(f32x8::ZERO)
                .min(f32x8::ONE);
            self.luma_sum += f64::from(y_clamped.reduce_add());
            let y_bins = (y_clamped * v_255).round().to_array();
            let base_x = bi * SIMD_LANES;
            for lane in 0..SIMD_LANES {
                let [ru, gu, bu] = blk[lane];
                let yb = (y_bins[lane] as usize).min(HISTOGRAM_BIN_COUNT - 1);
                let ci = col_lut[base_x + lane];
                self.red_histogram[usize::from(ru)] += 1;
                self.green_histogram[usize::from(gu)] += 1;
                self.blue_histogram[usize::from(bu)] += 1;
                self.luma_histogram[yb] += 1;
                self.col_luma_hists[ci * HISTOGRAM_BIN_COUNT + yb] += 1;
                self.col_rgb_sums[ci][0] += u64::from(ru);
                self.col_rgb_sums[ci][1] += u64::from(gu);
                self.col_rgb_sums[ci][2] += u64::from(bu);
                self.col_counts[ci] += 1;
            }
        }
        let base_rem = blks.len() * SIMD_LANES;
        for (i, &[ru, gu, bu]) in rem.iter().enumerate() {
            let ci = col_lut[base_rem + i];
            self.red_histogram[usize::from(ru)] += 1;
            self.green_histogram[usize::from(gu)] += 1;
            self.blue_histogram[usize::from(bu)] += 1;
            let y = (LUMA_R * f32::from(ru) * INV_U8_MAX
                + LUMA_G * f32::from(gu) * INV_U8_MAX
                + LUMA_B * f32::from(bu) * INV_U8_MAX)
                .clamp(0.0, 1.0);
            let yb = ((y * U8_MAX_F32).round() as usize).min(HISTOGRAM_BIN_COUNT - 1);
            self.luma_histogram[yb] += 1;
            self.luma_sum += f64::from(y);
            self.col_luma_hists[ci * HISTOGRAM_BIN_COUNT + yb] += 1;
            self.col_rgb_sums[ci][0] += u64::from(ru);
            self.col_rgb_sums[ci][1] += u64::from(gu);
            self.col_rgb_sums[ci][2] += u64::from(bu);
            self.col_counts[ci] += 1;
        }
    }

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    fn merge_from(&mut self, other: &Self) {
        for b in 0..HISTOGRAM_BIN_COUNT {
            self.luma_histogram[b] += other.luma_histogram[b];
            self.red_histogram[b] += other.red_histogram[b];
            self.green_histogram[b] += other.green_histogram[b];
            self.blue_histogram[b] += other.blue_histogram[b];
        }
        for (d, &s) in self.col_luma_hists.iter_mut().zip(&other.col_luma_hists) {
            *d += s;
        }
        for (dst_rgb, src_rgb) in self.col_rgb_sums.iter_mut().zip(&other.col_rgb_sums) {
            dst_rgb[0] += src_rgb[0];
            dst_rgb[1] += src_rgb[1];
            dst_rgb[2] += src_rgb[2];
        }
        for (dst_c, &src_c) in self.col_counts.iter_mut().zip(&other.col_counts) {
            *dst_c += src_c;
        }
        self.luma_sum += other.luma_sum;
    }
}

#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "histogram bin index 0..=255 fits exactly in f32"
)]
fn bin_to_ire(bin: usize) -> f32 {
    (bin as f32 / U8_MAX_F32) * IRE_SCALE
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "bounded waveform column counts and [0, 100] IRE values fit in f32"
)]
fn build_waveform_from_histograms(
    col_luma_hists: &[u32],
    col_count: usize,
    rgb_sums: &[[u64; 3]],
    counts: &[usize],
) -> Vec<WaveformColumnStats> {
    let mut cols = Vec::with_capacity(col_count);
    let denom = (col_count.saturating_sub(1)).max(1) as f32;
    for ci in 0..col_count {
        let n = counts[ci];
        let (min_ire, p10_ire, median_ire, p90_ire, max_ire) = if n == 0 {
            (0.0, 0.0, 0.0, 0.0, 0.0)
        } else {
            let p10_rank = (n * 10) / 100;
            let p50_rank = n / 2;
            let p90_rank = (n * 90) / 100;
            let mut min_bin = None;
            let mut max_bin = 0_usize;
            let mut p10_bin = 0_usize;
            let mut p50_bin = 0_usize;
            let mut p90_bin = 0_usize;
            let mut cum = 0_usize;
            let col_start = ci * HISTOGRAM_BIN_COUNT;
            let col_hist = &col_luma_hists[col_start..col_start + HISTOGRAM_BIN_COUNT];
            for (b, &bin_count) in col_hist.iter().enumerate() {
                if bin_count == 0 {
                    continue;
                }
                if min_bin.is_none() {
                    min_bin = Some(b);
                }
                max_bin = b;
                let prev = cum;
                cum += bin_count as usize;
                if prev <= p10_rank && p10_rank < cum {
                    p10_bin = b;
                }
                if prev <= p50_rank && p50_rank < cum {
                    p50_bin = b;
                }
                if prev <= p90_rank && p90_rank < cum {
                    p90_bin = b;
                }
            }
            (
                bin_to_ire(min_bin.unwrap_or(0)),
                bin_to_ire(p10_bin),
                bin_to_ire(p50_bin),
                bin_to_ire(p90_bin),
                bin_to_ire(max_bin),
            )
        };
        let scale = IRE_SCALE_F64 / (U8_MAX_F64 * (n.max(1) as f64));
        cols.push(WaveformColumnStats {
            x_norm: ci as f32 / denom,
            min_ire,
            p10_ire,
            median_ire,
            p90_ire,
            max_ire,
            mean_r_ire: (rgb_sums[ci][0] as f64 * scale) as f32,
            mean_g_ire: (rgb_sums[ci][1] as f64 * scale) as f32,
            mean_b_ire: (rgb_sums[ci][2] as f64 * scale) as f32,
        });
    }
    cols
}

/// Exact piecewise IEC 61966-2-1 sRGB EOTF for a histogram bin index (`0..=255`).
#[inline]
#[expect(
    clippy::cast_precision_loss,
    reason = "histogram bin indices (0..=255) are represented exactly in f32"
)]
fn srgb_bin_to_linear(bin: usize) -> f32 {
    let c = bin as f32 / U8_MAX_F32;
    if c <= SRGB_EOTF_CUTOFF {
        c / SRGB_EOTF_LINEAR_DIVISOR
    } else {
        ((c + SRGB_EOTF_GAMMA_OFFSET) / SRGB_EOTF_GAMMA_SCALE).powf(SRGB_EOTF_GAMMA_EXP)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "percentile targets are explicitly clamped to 1..=u32::MAX before cast"
)]
fn dynamic_range_stops(luma_hist: &[u32], pixel_count: usize) -> f32 {
    let pct = |target: u32, floor: usize, def: usize| {
        let target_u64 = u64::from(target);
        let mut c = 0_u64;
        for (b, &n) in luma_hist.iter().enumerate() {
            c += u64::from(n);
            if c >= target_u64 {
                return b.max(floor);
            }
        }
        def
    };
    let px = pixel_count as u64;
    let max_target = u64::from(u32::MAX);
    let lo_target = (px / DR_PERCENTILE_DENOM).clamp(DR_MIN_PERCENTILE_TARGET, max_target) as u32;
    let hi_target = ((px * DR_HIGH_PERCENTILE) / DR_PERCENTILE_DENOM)
        .clamp(DR_MIN_PERCENTILE_TARGET, max_target) as u32;
    let lo = pct(lo_target, DR_LOW_BIN_FLOOR, DR_LOW_BIN_FLOOR);
    let hi = pct(hi_target, lo, DR_HIGH_BIN_DEFAULT);
    let min_l = srgb_bin_to_linear(lo).max(DR_MIN_LINEAR_FLOOR);
    let max_l = srgb_bin_to_linear(hi).max(min_l);
    (max_l / min_l).log2().clamp(0.0, DR_MAX_STOPS)
}

/// Computes full [`FrameMetering`] using `wide::f32x8` SIMD for 1D histograms, fixed `64 KiB`
/// column-histogram waveform quantiles, and 2D scopes.
///
/// # Errors
///
/// Returns [`CameraMeteringError`] if `width == 0`, `height == 0`, or
/// `rgb_bytes.len() < width * height * 3`.
pub fn compute_frame_metering(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    awb_method: AwbMethod,
) -> Result<FrameMetering, CameraMeteringError> {
    compute_frame_metering_with_2d(
        rgb_bytes,
        width,
        height,
        awb_method,
        compute_2d_scopes_rgb8_simd,
    )
}

/// Computes full [`FrameMetering`], delegating 2D vectorscope/parade evaluation to `eval_2d`
/// (allowing callers to plug in a GPU accumulator with SIMD fallback).
///
/// # Errors
///
/// Returns [`CameraMeteringError`] if `width == 0`, `height == 0`, or
/// `rgb_bytes.len() < width * height * 3`.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "bounded pixel counts and [0, 100] IRE values fit cleanly"
)]
pub fn compute_frame_metering_with_2d<F>(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    awb_method: AwbMethod,
    eval_2d: F,
) -> Result<FrameMetering, CameraMeteringError>
where
    F: FnOnce(&[u8], u32, u32) -> NormalizedScopes2dBins,
{
    if width == 0 || height == 0 {
        return Err(CameraMeteringError::InvalidDimensions { width, height });
    }
    let (iw, ih) = (width as usize, height as usize);
    let pixel_count = iw
        .checked_mul(ih)
        .ok_or(CameraMeteringError::LengthOverflow { width, height })?;
    let expected = pixel_count
        .checked_mul(3)
        .ok_or(CameraMeteringError::LengthOverflow { width, height })?;
    if rgb_bytes.len() < expected {
        return Err(CameraMeteringError::BufferTooSmall {
            actual: rgb_bytes.len(),
            expected,
        });
    }
    let active = &rgb_bytes[..expected];
    let col_count = WAVEFORM_COLUMN_COUNT.min(iw).max(1);
    let col_lut: Vec<usize> = (0..iw)
        .map(|px_x| ((px_x * col_count) / iw).min(col_count - 1))
        .collect();
    let pixels = active.as_chunks::<3>().0;

    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    let accum = if pixel_count >= MIN_PARALLEL_PIXELS {
        pixels
            .par_chunks_exact(iw)
            .with_min_len(MIN_PARALLEL_ROWS_PER_TASK)
            .fold(
                || MeteringAccum::new_boxed(col_count),
                |mut acc, row| {
                    acc.accumulate_row(row, &col_lut);
                    acc
                },
            )
            .reduce(
                || MeteringAccum::new_boxed(col_count),
                |mut lhs, rhs| {
                    lhs.merge_from(&rhs);
                    lhs
                },
            )
    } else {
        let mut acc = MeteringAccum::new_boxed(col_count);
        for row in pixels.chunks_exact(iw) {
            acc.accumulate_row(row, &col_lut);
        }
        acc
    };

    #[cfg(any(not(feature = "rayon"), target_arch = "wasm32"))]
    let accum = {
        let mut acc = MeteringAccum::new_boxed(col_count);
        for row in pixels.chunks_exact(iw) {
            acc.accumulate_row(row, &col_lut);
        }
        acc
    };

    let waveform_columns = build_waveform_from_histograms(
        &accum.col_luma_hists,
        col_count,
        &accum.col_rgb_sums,
        &accum.col_counts,
    );
    let total_f = u32_lossless_f32(u32::try_from(pixel_count).unwrap_or(u32::MAX)).max(1.0);
    let sh_clip: u32 = accum.luma_histogram[..=SHADOW_CLIP_MAX_BIN].iter().sum();
    let hi_clip: u32 = accum.luma_histogram[HIGHLIGHT_CLIP_MIN_BIN..].iter().sum();
    let awb = estimate_awb_kelvin_and_tint(active, width, awb_method);
    let s2d = eval_2d(active, width, height);
    let dynamic_range = dynamic_range_stops(&accum.luma_histogram, pixel_count);
    Ok(FrameMetering {
        dynamic_range_stops: dynamic_range,
        shadow_clipping_ratio: (u32_lossless_f32(sh_clip) / total_f).clamp(0.0, 1.0),
        highlight_clipping_ratio: (u32_lossless_f32(hi_clip) / total_f).clamp(0.0, 1.0),
        mean_luma_ire: ((accum.luma_sum / pixel_count as f64) * IRE_SCALE_F64) as f32,
        focus_sharpness_score: compute_central_patch_sharpness(active, width, height),
        estimated_temperature_k: awb.estimated_temperature_k,
        estimated_tint: awb.estimated_tint,
        luma_histogram: accum.luma_histogram,
        red_histogram: accum.red_histogram,
        green_histogram: accum.green_histogram,
        blue_histogram: accum.blue_histogram,
        waveform_columns,
        vectorscope_bins: s2d.vectorscope_bins,
        rgb_parade_bins: s2d.rgb_parade_bins,
    })
}

/// Computes [`FrameMetering`] on an aspect-preserving box-downscaled thumbnail capped to `max_dim`.
#[must_use]
pub fn compute_frame_metering_downscaled(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    max_dim: u32,
    awb_method: AwbMethod,
) -> FrameMetering {
    if width == 0 || height == 0 {
        return FrameMetering::empty();
    }
    let (ds, dw, dh) = downscale_rgb_for_scopes(rgb_bytes, width, height, max_dim);
    compute_frame_metering(&ds, dw, dh, awb_method).unwrap_or_else(|_| FrameMetering::empty())
}

/// Computes downscaled [`FrameMetering`] restricted to the sub-rectangle `rect`.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "bounded by max_scope_dim (u32)"
)]
pub fn compute_cropped_metering_downscaled(
    rgb: &[u8],
    width: u32,
    height: u32,
    rect: CropRect,
    max_scope_dim: u32,
) -> FrameMetering {
    if width == 0 || height == 0 || rect.width == 0 || rect.height == 0 {
        return FrameMetering::empty();
    }
    if rect.x == 0 && rect.y == 0 && rect.width == width && rect.height == height {
        return compute_frame_metering_downscaled(
            rgb,
            width,
            height,
            max_scope_dim,
            AwbMethod::WeightedGrayWorld,
        );
    }
    let (sw, sh) = (width as usize, height as usize);
    let Some(expected) = sw.checked_mul(sh).and_then(|px| px.checked_mul(3)) else {
        return FrameMetering::empty();
    };
    if rgb.len() < expected {
        return FrameMetering::empty();
    }
    let rx = (rect.x as usize).min(sw - 1);
    let ry = (rect.y as usize).min(sh - 1);
    let rw = (rect.width as usize).min(sw - rx).max(1);
    let rh = (rect.height as usize).min(sh - ry).max(1);
    let lim = max_scope_dim.max(1);
    let max_d = (rw as u32).max(rh as u32);
    let (dw, dh) = if max_d <= lim {
        (rw as u32, rh as u32)
    } else {
        (
            ((rw as u64 * u64::from(lim)) / u64::from(max_d)).max(1) as u32,
            ((rh as u64 * u64::from(lim)) / u64::from(max_d)).max(1) as u32,
        )
    };
    let (ow, oh) = (dw as usize, dh as usize);
    let ds = box_downscale_rgb_region_simd(
        &rgb[..expected],
        &DownscaleRegion {
            src_width: sw,
            origin_x: rx,
            origin_y: ry,
            region_w: rw,
            region_h: rh,
            out_w: ow,
            out_h: oh,
        },
    );
    compute_frame_metering(&ds, dw, dh, AwbMethod::WeightedGrayWorld)
        .unwrap_or_else(|_| FrameMetering::empty())
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod small_stack_tests {
    use super::{AwbMethod, MeteringAccum, WAVEFORM_COLUMN_COUNT, compute_frame_metering};

    const SMALL_STACK_BYTES: usize = 256 * 1024;
    const MULTI_MP_WIDTH: u32 = 3_072;
    const MULTI_MP_HEIGHT: u32 = 2_048;
    const RGB_CHANNELS: usize = 3;
    #[cfg(feature = "rayon")]
    const SMALL_POOL_THREADS: usize = 2;
    const PATTERN_R_STRIDE: usize = 13;
    const PATTERN_G_STRIDE: usize = 37;
    const PATTERN_B_STRIDE: usize = 73;

    #[test]
    fn parallel_histogram_runs_inside_256kib_stack_without_overflow() {
        assert_eq!(size_of::<Box<MeteringAccum>>(), size_of::<usize>());
        let pixel_count = (MULTI_MP_WIDTH as usize) * (MULTI_MP_HEIGHT as usize);
        let mut rgb = vec![0_u8; pixel_count * RGB_CHANNELS];
        for (idx, px) in rgb.as_chunks_mut::<RGB_CHANNELS>().0.iter_mut().enumerate() {
            let r =
                u8::try_from((idx * PATTERN_R_STRIDE) % super::HISTOGRAM_BIN_COUNT).unwrap_or(0);
            let g =
                u8::try_from((idx * PATTERN_G_STRIDE) % super::HISTOGRAM_BIN_COUNT).unwrap_or(0);
            let b =
                u8::try_from((idx * PATTERN_B_STRIDE) % super::HISTOGRAM_BIN_COUNT).unwrap_or(0);
            *px = [r, g, b];
        }

        let handle = std::thread::Builder::new()
            .name("metering-256k-stack".to_owned())
            .stack_size(SMALL_STACK_BYTES)
            .spawn(move || {
                #[cfg(feature = "rayon")]
                {
                    let pool = rayon::ThreadPoolBuilder::new()
                        .num_threads(SMALL_POOL_THREADS)
                        .stack_size(SMALL_STACK_BYTES)
                        .build()
                        .expect("build 256 KiB Rayon test pool");
                    pool.install(|| {
                        compute_frame_metering(
                            &rgb,
                            MULTI_MP_WIDTH,
                            MULTI_MP_HEIGHT,
                            AwbMethod::WeightedGrayWorld,
                        )
                    })
                }
                #[cfg(not(feature = "rayon"))]
                {
                    compute_frame_metering(
                        &rgb,
                        MULTI_MP_WIDTH,
                        MULTI_MP_HEIGHT,
                        AwbMethod::WeightedGrayWorld,
                    )
                }
            })
            .expect("spawn 256 KiB stack test thread");

        let report = handle
            .join()
            .expect("256 KiB stack metering thread must not overflow")
            .expect("compute_frame_metering must succeed");
        let total_luma: u64 = report.luma_histogram.iter().map(|&c| u64::from(c)).sum();
        assert_eq!(total_luma, pixel_count as u64);
        assert_eq!(report.waveform_columns.len(), WAVEFORM_COLUMN_COUNT);
    }
}

#[cfg(test)]
mod dynamic_range_tests {
    use super::{HISTOGRAM_BIN_COUNT, dynamic_range_stops, srgb_bin_to_linear};

    const PIXEL_COUNT_48MP: usize = 48_000_000;
    const PIXEL_COUNT_50MP: usize = 50_000_000;
    const SHADOW_NOISE_LO_BIN: usize = 5;
    const SHADOW_NOISE_HI_BIN: usize = 11;
    const SHADOW_NOISE_HALF_COUNT: u32 = 500;
    const SHADOW_NOISE_TOTAL_COUNT: usize = 1_000;
    const SHADOW_NOISE_MAX_EV: f32 = 1.4;
    const SHADOW_NOISE_MIN_EV: f32 = 0.8;
    const HIGH_MP_LO_BIN: usize = 16;
    const HIGH_MP_HI_BIN: usize = 240;
    const HALF_DIVISOR: usize = 2;
    const DR_ASSERT_TOLERANCE_EV: f32 = 1.0e-3;

    #[test]
    fn dynamic_range_high_megapixel_counts_never_overflow() {
        for pixel_count in [PIXEL_COUNT_48MP, PIXEL_COUNT_50MP] {
            let mut hist = vec![0_u32; HISTOGRAM_BIN_COUNT];
            let half = u32::try_from(pixel_count / HALF_DIVISOR).expect("half count fits in u32");
            hist[HIGH_MP_LO_BIN] = half;
            hist[HIGH_MP_HI_BIN] = half;
            let stops = dynamic_range_stops(&hist, pixel_count);
            let expected =
                (srgb_bin_to_linear(HIGH_MP_HI_BIN) / srgb_bin_to_linear(HIGH_MP_LO_BIN)).log2();
            assert!(stops.is_finite());
            assert!(
                (stops - expected).abs() < DR_ASSERT_TOLERANCE_EV,
                "expected ~{expected:.4} EV for {pixel_count} px, got {stops:.4} EV"
            );
        }
    }

    #[test]
    fn dynamic_range_exact_srgb_eotf_does_not_inflate_dark_shadow_noise() {
        let mut hist = vec![0_u32; HISTOGRAM_BIN_COUNT];
        hist[SHADOW_NOISE_LO_BIN] = SHADOW_NOISE_HALF_COUNT;
        hist[SHADOW_NOISE_HI_BIN] = SHADOW_NOISE_HALF_COUNT;
        let stops = dynamic_range_stops(&hist, SHADOW_NOISE_TOTAL_COUNT);
        assert!(
            stops > SHADOW_NOISE_MIN_EV && stops < SHADOW_NOISE_MAX_EV,
            "expected covered-lens shadow noise (bins {SHADOW_NOISE_LO_BIN}..={SHADOW_NOISE_HI_BIN}) in ({SHADOW_NOISE_MIN_EV}, {SHADOW_NOISE_MAX_EV}) EV, got {stops:.4} EV"
        );
    }
}
