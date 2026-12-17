//! Zone V (`18%` linear) SIMD spot exposure metering, grain-immune dual-scale Sobel focus peaking,
//! rangefinder sharpness alignment, IRE false color, and highlight zebra monitoring overlays.

use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::awb::{LUMA_B, LUMA_G, LUMA_R};

/// Target Zone V middle-grey reflectance in linear light (`18%`).
pub const SPOT_METER_TARGET_LINEAR_LUMA: f32 = 0.18;
/// Floor on measured linear spot luminance preventing shadow noise from pegging EV.
pub const SPOT_METER_MIN_LINEAR_LUMA: f32 = 0.012;
/// Photographic `1/3`-stop quantization factor (`3.0`).
pub const SPOT_METER_THIRD_STOP_SCALE: f32 = 3.0;
/// Minimum software spot-meter EV adjustment (`-8/3 ≈ -2.67 EV`).
pub const SPOT_METER_MIN_EV: f32 = -8.0 / SPOT_METER_THIRD_STOP_SCALE;
/// Maximum software spot-meter EV adjustment (`+8/3 ≈ +2.67 EV`).
pub const SPOT_METER_MAX_EV: f32 = 8.0 / SPOT_METER_THIRD_STOP_SCALE;
/// Minimum clamped normalized spot-meter patch radius (`0.015`).
pub const SPOT_METER_MIN_RADIUS_NORM: f32 = 0.015;
/// Maximum clamped normalized spot-meter patch radius (`0.25`).
pub const SPOT_METER_MAX_RADIUS_NORM: f32 = 0.25;

/// Per-frame rangefinder peak retention when the focus ring is stationary (`0.88`).
pub const RANGEFINDER_IDLE_PEAK_DECAY: f32 = 0.88;
/// Per-frame rangefinder peak retention during active focus sweeps (`0.992`).
pub const RANGEFINDER_SWEEP_PEAK_DECAY: f32 = 0.992;
/// Focus dial step below which the ring is treated as stationary (`1e-4 m`).
pub const RANGEFINDER_DIAL_IDLE_EPSILON_M: f32 = 1.0e-4;
/// Focus distance jump triggering immediate peak reset (`3.5 m`).
pub const RANGEFINDER_FOCUS_JUMP_RESET_M: f32 = 3.5;
/// Relative sharpness delta while idle triggering scene-change peak reset (`0.45`).
pub const RANGEFINDER_SCENE_CHANGE_REL_STEP: f32 = 0.45;
/// Soft noise-coring floor on `3×3` Sobel gradient magnitude for sharpness scoring (`0.012`).
pub const SHARPNESS_NOISE_CORE_FLOOR: f32 = 0.012;
/// Noise-coring floor on coherent `3×3` Sobel gradient magnitude for focus peaking (`0.068`).
pub const PEAKING_NOISE_CORE_FLOOR: f32 = 0.068;
/// Focus-peaking threshold scale (`0.78`).
pub const PEAKING_SENSITIVITY_SCALE: f32 = 0.78;

/// Upper luminance ceiling of the false-color crushed-black band (`12%`).
pub const FALSE_COLOR_CRUSH_MAX: f32 = 0.12;
/// Upper luminance ceiling of the false-color deep-shadow band (`24%`).
pub const FALSE_COLOR_SHADOW_MAX: f32 = 0.24;
/// Center luminance of the false-color Zone V middle-grey green band (`48%`).
pub const FALSE_COLOR_MIDTONE_CENTER: f32 = 0.48;
/// Half-width of the false-color middle-grey band (`6%`).
pub const FALSE_COLOR_MIDTONE_HALF_WIDTH: f32 = 0.06;
/// Lower bound of the false-color highlight skin-key band (`64%`).
pub const FALSE_COLOR_SKIN_MIN: f32 = 0.64;
/// Upper bound of the false-color highlight skin-key band (`74%`).
pub const FALSE_COLOR_SKIN_MAX: f32 = 0.74;
/// Upper bound of the false-color shoulder warning band (`84%`).
pub const FALSE_COLOR_SHOULDER_MAX: f32 = 0.84;
/// Lower bound of the false-color highlight clip band (`84%`).
pub const FALSE_COLOR_HIGHLIGHT_MIN: f32 = 0.84;
/// Luminance threshold above which diagonal highlight zebra stripes activate (`95%`).
pub const ZEBRA_LUMA_THRESHOLD: f32 = 0.95;

const RANGEFINDER_SOBEL_SCALE: f32 = 320.0;
const RANGEFINDER_MIN_PEAK: f32 = 1.0e-4;
const BMP_HEADER_BYTES: usize = 54;
const SIMD_LANES: usize = 8;

/// Optical rangefinder split-image sharpness alignment state.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RangefinderAlignment {
    /// Signed normalized ghost displacement in `[-1.0, 1.0]` (`0.0` when aligned).
    pub offset_norm: f32,
    /// Current central-patch Sobel sharpness score (`0.0..=100.0`).
    pub current_sharpness: f32,
    /// Decaying running peak sharpness score (`>= current_sharpness`).
    pub peak_sharpness: f32,
    /// `true` when `current_sharpness` is within `5%` of `peak_sharpness`.
    pub aligned: bool,
}

fn srgb_u8_lut() -> &'static [f32; 256] {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    LUT.get_or_init(|| {
        std::array::from_fn(|i| {
            let c = f32::from(u8::try_from(i).unwrap_or(0)) / 255.0;
            if c <= 0.040_45 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    })
}

/// Computes the `1/3`-stop exposure compensation (`EV` in `[-8/3, +8/3]`) placing the normalized
/// patch `(norm_x, norm_y, radius_norm)` of an `RGB8` or 24-bit `BMP` frame at `18%` Zone V grey.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "bounded frame coordinates and [0, 1] linear luminance fit in usize/f32"
)]
pub fn compute_spot_meter_exposure_ev(
    rgb_or_bmp_bytes: &[u8],
    width: u32,
    height: u32,
    norm_x: f32,
    norm_y: f32,
    radius_norm: f32,
) -> f32 {
    if !norm_x.is_finite()
        || !norm_y.is_finite()
        || !radius_norm.is_finite()
        || width == 0
        || height == 0
    {
        return 0.0;
    }
    let (iw, ih) = (width as usize, height as usize);
    let layout =
        if rgb_or_bmp_bytes.len() >= BMP_HEADER_BYTES && rgb_or_bmp_bytes.starts_with(b"BM") {
            let stride = (iw.saturating_mul(3) + 3) & !3;
            let needed = BMP_HEADER_BYTES.saturating_add(stride.saturating_mul(ih));
            (rgb_or_bmp_bytes.len() >= needed).then(|| {
                let h_i32 = i32::from_le_bytes([
                    rgb_or_bmp_bytes[22],
                    rgb_or_bmp_bytes[23],
                    rgb_or_bmp_bytes[24],
                    rgb_or_bmp_bytes[25],
                ]);
                (
                    &rgb_or_bmp_bytes[BMP_HEADER_BYTES..needed],
                    stride,
                    [LUMA_B, LUMA_G, LUMA_R],
                    h_i32 > 0,
                )
            })
        } else {
            let stride = iw.saturating_mul(3);
            let needed = stride.saturating_mul(ih);
            (rgb_or_bmp_bytes.len() >= needed).then(|| {
                (
                    &rgb_or_bmp_bytes[..needed],
                    stride,
                    [LUMA_R, LUMA_G, LUMA_B],
                    false,
                )
            })
        };
    let Some((pixels, row_stride, [w0, w1, w2], bottom_up)) = layout else {
        return 0.0;
    };
    let cx = (norm_x.clamp(0.0, 1.0) * (iw.saturating_sub(1) as f32)).round() as usize;
    let cy = (norm_y.clamp(0.0, 1.0) * (ih.saturating_sub(1) as f32)).round() as usize;
    let half = ((radius_norm.clamp(SPOT_METER_MIN_RADIUS_NORM, SPOT_METER_MAX_RADIUS_NORM)
        * (iw.min(ih) as f32))
        .round() as usize)
        .max(1);
    let (x0, x1) = (cx.saturating_sub(half), (cx + half).min(iw - 1));
    let (y0, y1) = (cy.saturating_sub(half), (cy + half).min(ih - 1));

    let lut = srgb_u8_lut();
    let (v0, v1, v2) = (f32x8::splat(w0), f32x8::splat(w1), f32x8::splat(w2));
    let (mut sum, mut count) = (0.0_f64, 0_usize);
    for y in y0..=y1 {
        let sy = if bottom_up { ih - 1 - y } else { y };
        let row = &pixels[sy * row_stride..(sy + 1) * row_stride];
        let span = &row.as_chunks::<3>().0[x0..=x1];
        let (blks, rem) = span.as_chunks::<SIMD_LANES>();
        let mut acc = f32x8::ZERO;
        for blk in blks {
            acc += f32x8::from(blk.map(|p| lut[usize::from(p[0])])) * v0
                + f32x8::from(blk.map(|p| lut[usize::from(p[1])])) * v1
                + f32x8::from(blk.map(|p| lut[usize::from(p[2])])) * v2;
        }
        let tail: f32 = rem
            .iter()
            .map(|p| {
                lut[usize::from(p[0])] * w0
                    + lut[usize::from(p[1])] * w1
                    + lut[usize::from(p[2])] * w2
            })
            .sum();
        sum += f64::from(acc.reduce_add() + tail);
        count += span.len();
    }
    if count == 0 {
        return 0.0;
    }
    let mean = ((sum / count as f64) as f32).clamp(SPOT_METER_MIN_LINEAR_LUMA, 1.0);
    let thirds = ((SPOT_METER_TARGET_LINEAR_LUMA / mean).log2() * SPOT_METER_THIRD_STOP_SCALE)
        .round()
        .clamp(-8.0, 8.0);
    let q = (thirds / SPOT_METER_THIRD_STOP_SCALE).clamp(SPOT_METER_MIN_EV, SPOT_METER_MAX_EV);
    if q.abs() < 1.0e-4 { 0.0 } else { q }
}

/// Updates the running rangefinder contrast peak with exponential decay and scene-change reset.
#[must_use]
pub fn decay_or_reset_rangefinder_peak(
    prev_peak_sharpness: f32,
    prev_sharpness: f32,
    current_sharpness: f32,
    dial_delta_m: f32,
) -> f32 {
    let cur = if current_sharpness.is_finite() && current_sharpness > 0.0 {
        current_sharpness
    } else {
        0.0
    };
    let prev_pk = if prev_peak_sharpness.is_finite() && prev_peak_sharpness > 0.0 {
        prev_peak_sharpness
    } else {
        0.0
    };
    if prev_pk <= cur {
        return cur.max(RANGEFINDER_MIN_PEAK);
    }
    let dm = if dial_delta_m.is_finite() {
        dial_delta_m
    } else {
        0.0
    };
    if dm.abs() >= RANGEFINDER_FOCUS_JUMP_RESET_M {
        return cur.max(RANGEFINDER_MIN_PEAK);
    }
    let idle = dm.abs() <= RANGEFINDER_DIAL_IDLE_EPSILON_M;
    let prev_s = if prev_sharpness.is_finite() && prev_sharpness > 0.0 {
        prev_sharpness
    } else {
        cur
    };
    if idle && prev_s >= 2.0 && (cur - prev_s).abs() / prev_s >= RANGEFINDER_SCENE_CHANGE_REL_STEP {
        return cur.max(RANGEFINDER_MIN_PEAK);
    }
    let keep = if idle {
        RANGEFINDER_IDLE_PEAK_DECAY
    } else {
        RANGEFINDER_SWEEP_PEAK_DECAY
    };
    (cur + (prev_pk - cur) * keep)
        .max(cur)
        .max(RANGEFINDER_MIN_PEAK)
}

#[inline]
fn luma_at(rgb: &[u8], w: usize, h: usize, x: usize, y: usize) -> f32 {
    let idx = (y.min(h - 1) * w + x.min(w - 1)) * 3;
    (LUMA_R * f32::from(rgb[idx])
        + LUMA_G * f32::from(rgb[idx + 1])
        + LUMA_B * f32::from(rgb[idx + 2]))
        / 255.0
}

#[inline]
fn load_f32x8(slice: &[f32]) -> f32x8 {
    let arr: [f32; SIMD_LANES] = [
        slice[0], slice[1], slice[2], slice[3], slice[4], slice[5], slice[6], slice[7],
    ];
    f32x8::from(arr)
}

fn fill_luma_row_simd(row_pixels: &[[u8; 3]], dst: &mut [f32]) {
    let red_w = f32x8::splat(LUMA_R);
    let green_w = f32x8::splat(LUMA_G);
    let blue_w = f32x8::splat(LUMA_B);
    let inv_u8 = f32x8::splat(1.0 / 255.0);
    let (src_blks, src_rem) = row_pixels.as_chunks::<SIMD_LANES>();
    let (dst_blks, dst_rem) = dst.as_chunks_mut::<SIMD_LANES>();
    for (s_blk, d_blk) in src_blks.iter().zip(dst_blks.iter_mut()) {
        let luma = (red_w * f32x8::from(s_blk.map(|p| f32::from(p[0])))
            + green_w * f32x8::from(s_blk.map(|p| f32::from(p[1])))
            + blue_w * f32x8::from(s_blk.map(|p| f32::from(p[2]))))
            * inv_u8;
        *d_blk = luma.to_array();
    }
    for (&[r, g, b], out) in src_rem.iter().zip(dst_rem.iter_mut()) {
        *out = (LUMA_R * f32::from(r) + LUMA_G * f32::from(g) + LUMA_B * f32::from(b)) / 255.0;
    }
}

#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "bounded sample count and [0, 100] sharpness fit cleanly"
)]
fn compute_contiguous_region_sobel_sharpness_simd(
    rgb_bytes: &[u8],
    img_w: usize,
    img_h: usize,
    x_span: std::ops::Range<usize>,
    y_span: std::ops::Range<usize>,
    step_y: usize,
) -> f32 {
    let (xs, xe) = (x_span.start, x_span.end);
    let (ys, ye) = (y_span.start, y_span.end);
    let col_start = xs.saturating_sub(1);
    let col_end = (xe + 1).min(img_w);
    let tile_w = col_end - col_start;
    let row_start = ys.saturating_sub(1);
    let row_end = (ye + 1).min(img_h);
    let tile_h = row_end - row_start;
    let pixels = rgb_bytes.as_chunks::<3>().0;
    let mut luma_tile = vec![0.0_f32; tile_w * tile_h];
    for ty in 0..tile_h {
        let src_y = row_start + ty;
        let src_slice = &pixels[src_y * img_w + col_start..src_y * img_w + col_end];
        fill_luma_row_simd(src_slice, &mut luma_tile[ty * tile_w..(ty + 1) * tile_w]);
    }
    let v_two = f32x8::splat(2.0);
    let v_quarter = f32x8::splat(0.25);
    let v_floor = f32x8::splat(SHARPNESS_NOISE_CORE_FLOOR);
    let (mut sum, mut n) = (0.0_f64, 0_usize);
    let mut py = ys;
    while py < ye {
        let ym1 = py.saturating_sub(1) - row_start;
        let yc = py - row_start;
        let yp1 = (py + 1).min(img_h - 1) - row_start;
        let row_t = &luma_tile[ym1 * tile_w..(ym1 + 1) * tile_w];
        let row_m = &luma_tile[yc * tile_w..(yc + 1) * tile_w];
        let row_b = &luma_tile[yp1 * tile_w..(yp1 + 1) * tile_w];

        let mut px = xs;
        if px == 0 && px < xe {
            let rx = (1_usize).min(img_w - 1) - col_start;
            let gx = ((row_t[rx] + 2.0 * row_m[rx] + row_b[rx])
                - (row_t[0] + 2.0 * row_m[0] + row_b[0]))
                * 0.25;
            let gy = ((row_b[0] + 2.0 * row_b[0] + row_b[rx])
                - (row_t[0] + 2.0 * row_t[0] + row_t[rx]))
                * 0.25;
            sum += f64::from((gx.hypot(gy) - SHARPNESS_NOISE_CORE_FLOOR).max(0.0));
            n += 1;
            px = 1;
        }
        let simd_end = xe.min(img_w - 1);
        let mut acc = f32x8::ZERO;
        while px + SIMD_LANES <= simd_end {
            let lx = (px - 1) - col_start;
            let cx = px - col_start;
            let rx = (px + 1) - col_start;
            let tl = load_f32x8(&row_t[lx..lx + SIMD_LANES]);
            let tc = load_f32x8(&row_t[cx..cx + SIMD_LANES]);
            let tr = load_f32x8(&row_t[rx..rx + SIMD_LANES]);
            let ml = load_f32x8(&row_m[lx..lx + SIMD_LANES]);
            let mr = load_f32x8(&row_m[rx..rx + SIMD_LANES]);
            let bl = load_f32x8(&row_b[lx..lx + SIMD_LANES]);
            let bc = load_f32x8(&row_b[cx..cx + SIMD_LANES]);
            let br = load_f32x8(&row_b[rx..rx + SIMD_LANES]);
            let gx = ((tr + v_two * mr + br) - (tl + v_two * ml + bl)) * v_quarter;
            let gy = ((bl + v_two * bc + br) - (tl + v_two * tc + tr)) * v_quarter;
            let mag = (gx * gx + gy * gy).sqrt();
            acc += (mag - v_floor).max(f32x8::ZERO);
            n += SIMD_LANES;
            px += SIMD_LANES;
        }
        sum += f64::from(acc.reduce_add());
        while px < xe {
            let lx = px.saturating_sub(1) - col_start;
            let cx = px - col_start;
            let rx = (px + 1).min(img_w - 1) - col_start;
            let gx = ((row_t[rx] + 2.0 * row_m[rx] + row_b[rx])
                - (row_t[lx] + 2.0 * row_m[lx] + row_b[lx]))
                * 0.25;
            let gy = ((row_b[lx] + 2.0 * row_b[cx] + row_b[rx])
                - (row_t[lx] + 2.0 * row_t[cx] + row_t[rx]))
                * 0.25;
            sum += f64::from((gx.hypot(gy) - SHARPNESS_NOISE_CORE_FLOOR).max(0.0));
            n += 1;
            px += 1;
        }
        py += step_y;
    }
    if n == 0 {
        0.0
    } else {
        ((sum / n as f64) as f32 * RANGEFINDER_SOBEL_SCALE).clamp(0.0, 100.0)
    }
}

/// Computes noise-cored `3×3` Sobel edge sharpness (`0.0..=100.0`) over a strided pixel sub-region
/// using `wide::f32x8` SIMD on contiguous (`step_x == 1`) regions.
#[must_use]
#[expect(clippy::cast_precision_loss, reason = "sample count fits in f32")]
pub fn compute_region_sobel_sharpness(
    rgb_bytes: &[u8],
    img_w: usize,
    img_h: usize,
    x_range: std::ops::Range<usize>,
    y_range: std::ops::Range<usize>,
    (step_x, step_y): (usize, usize),
) -> f32 {
    if img_w < 3 || img_h < 3 || rgb_bytes.len() < img_w.saturating_mul(img_h).saturating_mul(3) {
        return 0.0;
    }
    let sx = step_x.max(1);
    let sy = step_y.max(1);
    let xs = x_range.start.min(img_w);
    let xe = x_range.end.min(img_w);
    let ys = y_range.start.min(img_h);
    let ye = y_range.end.min(img_h);
    if xs >= xe || ys >= ye {
        return 0.0;
    }
    if sx == 1 {
        return compute_contiguous_region_sobel_sharpness_simd(
            rgb_bytes,
            img_w,
            img_h,
            xs..xe,
            ys..ye,
            sy,
        );
    }

    let (mut sum, mut n) = (0.0_f32, 0_usize);
    let mut py = ys;
    while py < ye {
        let (ym1, yp1) = (py.saturating_sub(1), (py + 1).min(img_h - 1));
        let mut px = xs;
        while px < xe {
            let (xm1, xp1) = (px.saturating_sub(1), (px + 1).min(img_w - 1));
            let (tl, tc, tr) = (
                luma_at(rgb_bytes, img_w, img_h, xm1, ym1),
                luma_at(rgb_bytes, img_w, img_h, px, ym1),
                luma_at(rgb_bytes, img_w, img_h, xp1, ym1),
            );
            let (ml, mr) = (
                luma_at(rgb_bytes, img_w, img_h, xm1, py),
                luma_at(rgb_bytes, img_w, img_h, xp1, py),
            );
            let (bl, bc, br) = (
                luma_at(rgb_bytes, img_w, img_h, xm1, yp1),
                luma_at(rgb_bytes, img_w, img_h, px, yp1),
                luma_at(rgb_bytes, img_w, img_h, xp1, yp1),
            );
            let gx = ((tr + 2.0 * mr + br) - (tl + 2.0 * ml + bl)) * 0.25;
            let gy = ((bl + 2.0 * bc + br) - (tl + 2.0 * tc + tr)) * 0.25;
            sum += (gx.hypot(gy) - SHARPNESS_NOISE_CORE_FLOOR).max(0.0);
            n += 1;
            px += sx;
        }
        py += sy;
    }
    if n == 0 {
        0.0
    } else {
        ((sum / n as f32) * RANGEFINDER_SOBEL_SCALE).clamp(0.0, 100.0)
    }
}

/// Computes noise-cored Sobel sharpness (`0.0..=100.0`) inside the central `[0.30..0.70]^2` patch.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "bounded image dimensions fit in usize and f32"
)]
pub fn compute_central_patch_sharpness(rgb_bytes: &[u8], width: u32, height: u32) -> f32 {
    let (iw, ih) = (width as usize, height as usize);
    if iw < 3 || ih < 3 || rgb_bytes.len() < iw.saturating_mul(ih).saturating_mul(3) {
        return 0.0;
    }
    let xs = ((iw as f32 * 0.30).floor() as usize).max(1);
    let xe = ((iw as f32 * 0.70).ceil() as usize).min(iw - 1);
    let ys = ((ih as f32 * 0.30).floor() as usize).max(1);
    let ye = ((ih as f32 * 0.70).ceil() as usize).min(ih - 1);
    if xs >= xe || ys >= ye {
        return compute_region_sobel_sharpness(
            rgb_bytes,
            iw,
            ih,
            1..(iw - 1),
            1..(ih - 1),
            ((iw / 64).max(1), (ih / 64).max(1)),
        );
    }
    compute_region_sobel_sharpness(rgb_bytes, iw, ih, xs..xe, ys..ye, (1, 1))
}

/// Evaluates optical rangefinder split-image alignment from current and prior contrast sharpness.
#[must_use]
pub fn compute_rangefinder_alignment(
    rgb: &[u8],
    width: u32,
    height: u32,
    prev_peak_sharpness: f32,
    prev_sharpness: f32,
    dial_delta_m: f32,
) -> RangefinderAlignment {
    let current_sharpness = compute_central_patch_sharpness(rgb, width, height);
    let peak_sharpness = decay_or_reset_rangefinder_peak(
        prev_peak_sharpness,
        prev_sharpness,
        current_sharpness,
        dial_delta_m,
    );
    let deficit = (1.0 - current_sharpness / peak_sharpness).clamp(0.0, 1.0);
    let aligned = deficit <= 0.05;
    let offset_norm = if aligned {
        0.0
    } else {
        let prod = (current_sharpness - prev_sharpness) * dial_delta_m;
        let sign = if prod < -1.0e-5 || (prod.abs() <= 1.0e-5 && dial_delta_m < 0.0) {
            -1.0
        } else {
            1.0
        };
        (sign * 1.35 * deficit).clamp(-1.0, 1.0)
    };
    RangefinderAlignment {
        offset_norm,
        current_sharpness,
        peak_sharpness,
        aligned,
    }
}

fn smoothed_luma_plane(rgb: &[u8], w: usize, h: usize) -> Vec<f32> {
    let total = w * h;
    let mut raw = vec![0.0_f32; total];
    fill_luma_row_simd(&rgb.as_chunks::<3>().0[..total], &mut raw);

    let v_two = f32x8::splat(2.0);
    let v_quarter = f32x8::splat(0.25);

    let mut horiz = vec![0.0_f32; total];
    for (src_row, dst_row) in raw.chunks_exact(w).zip(horiz.chunks_exact_mut(w)) {
        dst_row[0] = (src_row[0] + 2.0 * src_row[0] + src_row[1.min(w - 1)]) * 0.25;
        let mut x = 1;
        while x + SIMD_LANES < w {
            let left = load_f32x8(&src_row[x - 1..x - 1 + SIMD_LANES]);
            let center = load_f32x8(&src_row[x..x + SIMD_LANES]);
            let right = load_f32x8(&src_row[x + 1..x + 1 + SIMD_LANES]);
            let sm = (left + v_two * center + right) * v_quarter;
            dst_row[x..x + SIMD_LANES].copy_from_slice(&sm.to_array());
            x += SIMD_LANES;
        }
        while x + 1 < w {
            dst_row[x] = (src_row[x - 1] + 2.0 * src_row[x] + src_row[x + 1]) * 0.25;
            x += 1;
        }
        if w > 1 {
            dst_row[w - 1] = (src_row[w - 2] + 2.0 * src_row[w - 1] + src_row[w - 1]) * 0.25;
        }
    }

    let mut out = vec![0.0_f32; total];
    for y in 0..h {
        let rm = &horiz[y.saturating_sub(1) * w..(y.saturating_sub(1) + 1) * w];
        let rc = &horiz[y * w..(y + 1) * w];
        let rp = &horiz[(y + 1).min(h - 1) * w..((y + 1).min(h - 1) + 1) * w];
        let dst = &mut out[y * w..(y + 1) * w];
        let mut x = 0;
        while x + SIMD_LANES <= w {
            let top = load_f32x8(&rm[x..x + SIMD_LANES]);
            let mid = load_f32x8(&rc[x..x + SIMD_LANES]);
            let bot = load_f32x8(&rp[x..x + SIMD_LANES]);
            let sm = (top + v_two * mid + bot) * v_quarter;
            dst[x..x + SIMD_LANES].copy_from_slice(&sm.to_array());
            x += SIMD_LANES;
        }
        while x < w {
            dst[x] = (rm[x] + 2.0 * rc[x] + rp[x]) * 0.25;
            x += 1;
        }
    }
    out
}

/// Computes the per-pixel focus-peaking opacity mask (`0.0..=0.72`) using `wide::f32x8` SIMD
/// `3×3` Gaussian smoothing, dual-scale Sobel bokeh rejection, and `5×5` directional vector
/// coherence to suppress film/sensor grain.
#[must_use]
pub fn compute_focus_peaking_mask(
    clean_luma_rgb: &[u8],
    width: u32,
    height: u32,
    sensitivity: f32,
) -> Vec<f32> {
    let (iw, ih) = (width as usize, height as usize);
    let total = iw.saturating_mul(ih);
    if iw < 3 || ih < 3 || sensitivity <= 0.0 || clean_luma_rgb.len() < total.saturating_mul(3) {
        return vec![0.0; total];
    }
    let sm = smoothed_luma_plane(clean_luma_rgb, iw, ih);
    let mut horiz_grad = vec![0.0_f32; total];
    let mut vert_grad = vec![0.0_f32; total];
    let mut grad_mag = vec![0.0_f32; total];
    let v_two = f32x8::splat(2.0);
    let v_quarter = f32x8::splat(0.25);

    for y in 1..(ih - 1) {
        let (rp, rc, rn) = ((y - 1) * iw, y * iw, (y + 1) * iw);
        let mut x = 1;
        while x + SIMD_LANES < iw {
            let tl = load_f32x8(&sm[rp + x - 1..rp + x - 1 + SIMD_LANES]);
            let tc = load_f32x8(&sm[rp + x..rp + x + SIMD_LANES]);
            let tr = load_f32x8(&sm[rp + x + 1..rp + x + 1 + SIMD_LANES]);
            let ml = load_f32x8(&sm[rc + x - 1..rc + x - 1 + SIMD_LANES]);
            let mr = load_f32x8(&sm[rc + x + 1..rc + x + 1 + SIMD_LANES]);
            let bl = load_f32x8(&sm[rn + x - 1..rn + x - 1 + SIMD_LANES]);
            let bc = load_f32x8(&sm[rn + x..rn + x + SIMD_LANES]);
            let br = load_f32x8(&sm[rn + x + 1..rn + x + 1 + SIMD_LANES]);
            let gx = ((tr + v_two * mr + br) - (tl + v_two * ml + bl)) * v_quarter;
            let gy = ((bl + v_two * bc + br) - (tl + v_two * tc + tr)) * v_quarter;
            let gmag = (gx * gx + gy * gy).sqrt();
            horiz_grad[rc + x..rc + x + SIMD_LANES].copy_from_slice(&gx.to_array());
            vert_grad[rc + x..rc + x + SIMD_LANES].copy_from_slice(&gy.to_array());
            grad_mag[rc + x..rc + x + SIMD_LANES].copy_from_slice(&gmag.to_array());
            x += SIMD_LANES;
        }
        while x < iw - 1 {
            let gx = ((sm[rp + x + 1] + 2.0 * sm[rc + x + 1] + sm[rn + x + 1])
                - (sm[rp + x - 1] + 2.0 * sm[rc + x - 1] + sm[rn + x - 1]))
                * 0.25;
            let gy = ((sm[rn + x - 1] + 2.0 * sm[rn + x] + sm[rn + x + 1])
                - (sm[rp + x - 1] + 2.0 * sm[rp + x] + sm[rp + x + 1]))
                * 0.25;
            horiz_grad[rc + x] = gx;
            vert_grad[rc + x] = gy;
            grad_mag[rc + x] = gx.hypot(gy);
            x += 1;
        }
    }

    let threshold = 1.0 - sensitivity.clamp(0.0, 1.0) * PEAKING_SENSITIVITY_SCALE;
    let mut mask = vec![0.0_f32; total];
    for y in 1..(ih - 1) {
        let ym2 = y.saturating_sub(2) * iw;
        let yc = y * iw;
        let yp2 = (y + 2).min(ih - 1) * iw;
        let (y0, y1) = (y.saturating_sub(2), (y + 2).min(ih - 1));
        for x in 1..(iw - 1) {
            let cmag = grad_mag[yc + x];
            if cmag <= PEAKING_NOISE_CORE_FLOOR {
                continue;
            }
            let (xm2, xp2) = (x.saturating_sub(2), (x + 2).min(iw - 1));
            let gx2 = ((sm[ym2 + xp2] + 2.0 * sm[yc + xp2] + sm[yp2 + xp2])
                - (sm[ym2 + xm2] + 2.0 * sm[yc + xm2] + sm[yp2 + xm2]))
                * 0.25;
            let gy2 = ((sm[yp2 + xm2] + 2.0 * sm[yp2 + x] + sm[yp2 + xp2])
                - (sm[ym2 + xm2] + 2.0 * sm[ym2 + x] + sm[ym2 + xp2]))
                * 0.25;
            if cmag < 0.65 * gx2.hypot(gy2) {
                continue;
            }
            let (mut sh, mut sv, mut smag) = (0.0_f32, 0.0_f32, 0.0_f32);
            let (x0, x1) = (x.saturating_sub(2), (x + 2).min(iw - 1));
            for wy in y0..=y1 {
                let row_off = wy * iw;
                for wx in x0..=x1 {
                    let idx = row_off + wx;
                    sh += horiz_grad[idx];
                    sv += vert_grad[idx];
                    smag += grad_mag[idx];
                }
            }
            let coh = if smag > 1.0e-6 {
                (sh.hypot(sv) / smag).clamp(0.0, 1.0)
            } else {
                0.0
            };
            if coh < 0.78 {
                continue;
            }
            let edge = ((cmag - PEAKING_NOISE_CORE_FLOOR) * coh * coh * 2.85).clamp(0.0, 1.0);
            if edge > threshold {
                mask[yc + x] =
                    ((edge - threshold) / (1.0 - threshold).max(0.08)).clamp(0.0, 1.0) * 0.72;
            }
        }
    }
    mask
}

/// Blends focus-peaking edge highlights (`0` = red, `1` = green, `2` = blue, else amber) onto `target_rgb`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] blend fits in u8"
)]
pub fn apply_focus_peaking_from_clean_source(
    target_rgb: &mut [u8],
    clean_luma_rgb: &[u8],
    width: u32,
    height: u32,
    sensitivity: f32,
    color_code: i32,
) {
    let total = (width as usize).saturating_mul(height as usize);
    if sensitivity <= 0.0 || target_rgb.len() < total.saturating_mul(3) {
        return;
    }
    let src = if clean_luma_rgb.len() >= total.saturating_mul(3) {
        clean_luma_rgb
    } else {
        &*target_rgb
    };
    let mask = compute_focus_peaking_mask(src, width, height, sensitivity);
    let pk: [u8; 3] = match color_code {
        0 => [255, 40, 40],
        1 => [40, 255, 80],
        2 => [60, 160, 255],
        _ => [255, 220, 40],
    };
    for (px, &b) in target_rgb
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .take(total)
        .zip(&mask)
    {
        if b > 0.0 {
            let inv = 1.0 - b;
            *px = [
                (f32::from(px[0]) * inv + f32::from(pk[0]) * b).clamp(0.0, 255.0) as u8,
                (f32::from(px[1]) * inv + f32::from(pk[1]) * b).clamp(0.0, 255.0) as u8,
                (f32::from(px[2]) * inv + f32::from(pk[2]) * b).clamp(0.0, 255.0) as u8,
            ];
        }
    }
}

/// Maps packed `RGB8` pixels in place into an IRE broadcast false-color exposure overlay.
pub fn apply_false_color_in_place(rgb: &mut [u8]) {
    for px in rgb.as_chunks_mut::<3>().0 {
        let y = (LUMA_R * f32::from(px[0]) + LUMA_G * f32::from(px[1]) + LUMA_B * f32::from(px[2]))
            / 255.0;
        *px = if y < FALSE_COLOR_CRUSH_MAX {
            [115, 38, 179]
        } else if y < FALSE_COLOR_SHADOW_MAX {
            [38, 102, 217]
        } else if (y - FALSE_COLOR_MIDTONE_CENTER).abs() <= FALSE_COLOR_MIDTONE_HALF_WIDTH {
            [46, 199, 77]
        } else if (FALSE_COLOR_SKIN_MIN..=FALSE_COLOR_SKIN_MAX).contains(&y) {
            [242, 166, 179]
        } else if y >= FALSE_COLOR_HIGHLIGHT_MIN {
            [242, 46, 46]
        } else if (FALSE_COLOR_SKIN_MAX..FALSE_COLOR_SHOULDER_MAX).contains(&y) {
            [242, 217, 51]
        } else {
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "clamped [0, 255] grey fits u8"
            )]
            let g = (y * 255.0).round().clamp(0.0, 255.0) as u8;
            [g, g, g]
        };
    }
}

/// Applies animated diagonal highlight zebra stripes in place on pixels with luminance `>= threshold`.
pub fn apply_zebra_in_place(
    rgb: &mut [u8],
    width: u32,
    height: u32,
    threshold: f32,
    time_sec: f32,
) {
    let (iw, ih) = (width as usize, height as usize);
    let total = iw.saturating_mul(ih);
    if iw == 0 || rgb.len() < total.saturating_mul(3) {
        return;
    }
    let phase = if time_sec.is_finite() {
        time_sec * 50.0
    } else {
        0.0
    };
    for (idx, px) in rgb
        .as_chunks_mut::<3>()
        .0
        .iter_mut()
        .take(total)
        .enumerate()
    {
        let y = (LUMA_R * f32::from(px[0]) + LUMA_G * f32::from(px[1]) + LUMA_B * f32::from(px[2]))
            / 255.0;
        if y >= threshold {
            #[expect(clippy::cast_precision_loss, reason = "screen coords fit f32")]
            let stripe = ((idx % iw) as f32 + (idx / iw) as f32 + phase).rem_euclid(20.0);
            if stripe < 10.0 {
                *px = [20, 20, 20];
            }
        }
    }
}
