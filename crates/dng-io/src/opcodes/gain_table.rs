//! DNG 1.6 `ProfileGainTableMap` (`0xCD2D` / `52525`) spatial + intensity-indexed 3D gain table
//! parser, serializer, orientation transformer, and Rayon trilinear RGB evaluator.

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;

use crate::{
    strip_and_sensor::SampleByteOrder,
    types::{DngOrientation, f64_to_f32, floor_non_negative_f64_to_u32},
};

/// DNG 1.6 `ProfileGainTableMap` tag ID (`52525`, `0xCD2D`).
pub const TAG_PROFILE_GAIN_TABLE_MAP: u16 = 0xCD2D;

const HEADER_BYTES: usize = 64;
const INPUT_WEIGHT_COUNT: usize = 5;
const MAX_SPATIAL_POINTS: usize = 256;
const MAX_TABLE_POINTS: usize = 4_096;
const MAX_TOTAL_ENTRIES: usize = 4 * 1024 * 1024;
const MIN_SPACING: f64 = 1.0e-9;
const MIN_GAIN: f32 = 0.015_625;
const MAX_GAIN: f32 = 64.0;
const MAX_WEIGHT_ABS: f32 = 64.0;

/// CIE `XYZ (D50)` -> `RIMM` / `ROMM` (`ProPhoto RGB D50`) linear matrix (DNG 1.6 §4 `ProfileGainTableMap`).
pub const XYZ_D50_TO_RIMM: [[f32; 3]; 3] = [
    [1.345_943_3, -0.255_607_5, -0.051_111_8],
    [-0.544_598_9, 1.508_167_3, 0.020_535_1],
    [0.0, 0.0, 1.211_812_8],
];

/// DNG 1.6 `ProfileGainTableMap` (`0xCD2D`) 2D spatial × 1D intensity gain lookup table.
#[derive(Debug, Clone, PartialEq)]
pub struct DngProfileGainTableMap {
    /// Vertical spatial grid count (`MapPointsV >= 1`).
    pub points_v: usize,
    /// Horizontal spatial grid count (`MapPointsH >= 1`).
    pub points_h: usize,
    /// Relative vertical grid spacing (`MapSpacingV`).
    pub map_spacing_v: f64,
    /// Relative horizontal grid spacing (`MapSpacingH`).
    pub map_spacing_h: f64,
    /// Relative vertical grid origin (`MapOriginV`).
    pub map_origin_v: f64,
    /// Relative horizontal grid origin (`MapOriginH`).
    pub map_origin_h: f64,
    /// Number of 1D intensity entries per spatial node (`MapPointsN >= 1`).
    pub points_n: usize,
    /// Five-element `[w_R, w_G, w_B, w_min, w_max]` linear `RIMM` input weighting vector.
    pub input_weights: [f32; INPUT_WEIGHT_COUNT],
    /// Row-major `[points_v][points_h][points_n]` gain table values.
    pub gains: Vec<f32>,
}

fn read_f64_order(bytes: &[u8], off: usize, order: SampleByteOrder) -> Option<f64> {
    let &[b0, b1, b2, b3, b4, b5, b6, b7] = bytes.get(off..off.checked_add(8)?)? else {
        return None;
    };
    let arr = [b0, b1, b2, b3, b4, b5, b6, b7];
    Some(match order {
        SampleByteOrder::Little => f64::from_le_bytes(arr),
        SampleByteOrder::Big => f64::from_be_bytes(arr),
    })
}

fn parse_with_order(bytes: &[u8], order: SampleByteOrder) -> Option<DngProfileGainTableMap> {
    if bytes.len() < HEADER_BYTES {
        return None;
    }
    let points_v = usize::try_from(order.read_u32(bytes, 0)?)
        .ok()
        .filter(|&v| (1..=MAX_SPATIAL_POINTS).contains(&v))?;
    let points_h = usize::try_from(order.read_u32(bytes, 4)?)
        .ok()
        .filter(|&v| (1..=MAX_SPATIAL_POINTS).contains(&v))?;
    let map_spacing_v = read_f64_order(bytes, 8, order).filter(|v| v.is_finite() && *v >= 0.0)?;
    let map_spacing_h = read_f64_order(bytes, 16, order).filter(|v| v.is_finite() && *v >= 0.0)?;
    let map_origin_v =
        read_f64_order(bytes, 24, order).filter(|v| v.is_finite() && v.abs() <= 4.0)?;
    let map_origin_h =
        read_f64_order(bytes, 32, order).filter(|v| v.is_finite() && v.abs() <= 4.0)?;
    let points_n = usize::try_from(order.read_u32(bytes, 40)?)
        .ok()
        .filter(|&v| (1..=MAX_TABLE_POINTS).contains(&v))?;
    let total = points_v
        .checked_mul(points_h)?
        .checked_mul(points_n)
        .filter(|&n| n <= MAX_TOTAL_ENTRIES)?;
    let need = HEADER_BYTES.checked_add(total.checked_mul(4)?)?;
    if bytes.len() < need {
        return None;
    }
    let mut input_weights = [0.0_f32; INPUT_WEIGHT_COUNT];
    for (i, slot) in input_weights.iter_mut().enumerate() {
        let v = f32::from_bits(order.read_u32(bytes, 44 + i * 4)?);
        if !v.is_finite() || v.abs() > MAX_WEIGHT_ABS {
            return None;
        }
        *slot = v;
    }
    let mut gains = Vec::with_capacity(total);
    for idx in 0..total {
        let g = f32::from_bits(order.read_u32(bytes, HEADER_BYTES + idx * 4)?);
        if !g.is_finite() || g <= 0.0 {
            return None;
        }
        gains.push(g.clamp(MIN_GAIN, MAX_GAIN));
    }
    Some(DngProfileGainTableMap {
        points_v,
        points_h,
        map_spacing_v,
        map_spacing_h,
        map_origin_v,
        map_origin_h,
        points_n,
        input_weights,
        gains,
    })
}

#[inline]
fn usize_f64(v: usize) -> f64 {
    f64::from(u32::try_from(v).unwrap_or(u32::MAX))
}

impl DngProfileGainTableMap {
    /// Parses a DNG 1.6 `ProfileGainTableMap` (`0xCD2D`) tag payload, trying the container's
    /// primary TIFF `order` first and falling back to big-endian when an encoder emitted network order.
    #[must_use]
    pub fn parse(bytes: &[u8], order: SampleByteOrder) -> Option<Self> {
        parse_with_order(bytes, order).or_else(|| {
            let alt = match order {
                SampleByteOrder::Little => SampleByteOrder::Big,
                SampleByteOrder::Big => SampleByteOrder::Little,
            };
            parse_with_order(bytes, alt)
        })
    }

    /// Serializes this `ProfileGainTableMap` into `order`-endian tag bytes.
    #[must_use]
    pub fn encode_bytes(&self, order: SampleByteOrder) -> Vec<u8> {
        let total = self
            .points_v
            .saturating_mul(self.points_h)
            .saturating_mul(self.points_n);
        let mut out = Vec::with_capacity(HEADER_BYTES + total * 4);
        let push_f64 = |dst: &mut Vec<u8>, v: f64| match order {
            SampleByteOrder::Little => dst.extend_from_slice(&v.to_le_bytes()),
            SampleByteOrder::Big => dst.extend_from_slice(&v.to_be_bytes()),
        };
        out.extend_from_slice(&order.u32_bytes(u32::try_from(self.points_v).unwrap_or(0)));
        out.extend_from_slice(&order.u32_bytes(u32::try_from(self.points_h).unwrap_or(0)));
        push_f64(&mut out, self.map_spacing_v);
        push_f64(&mut out, self.map_spacing_h);
        push_f64(&mut out, self.map_origin_v);
        push_f64(&mut out, self.map_origin_h);
        out.extend_from_slice(&order.u32_bytes(u32::try_from(self.points_n).unwrap_or(0)));
        for w in self.input_weights {
            out.extend_from_slice(&order.u32_bytes(w.to_bits()));
        }
        for &g in self.gains.iter().take(total) {
            out.extend_from_slice(&order.u32_bytes(g.to_bits()));
        }
        out
    }

    /// Trilinearly samples the scalar gain at pixel `(row, col)` in `(height, width)` for linear
    /// `BaselineExposure`-scaled `RIMM` pixel `rimm_rgb`.
    #[must_use]
    pub fn sample_gain(
        &self,
        (row, col): (usize, usize),
        (height, width): (usize, usize),
        rimm_rgb: [f32; 3],
    ) -> f32 {
        let expected = self
            .points_v
            .saturating_mul(self.points_h)
            .saturating_mul(self.points_n);
        if expected == 0 || self.gains.len() < expected {
            return 1.0;
        }
        let rel_v = (usize_f64(row) + 0.5) / usize_f64(height.max(1));
        let rel_h = (usize_f64(col) + 0.5) / usize_f64(width.max(1));
        let gv = if self.points_v <= 1 {
            0.0
        } else if self.map_spacing_v > MIN_SPACING {
            ((rel_v - self.map_origin_v) / self.map_spacing_v)
                .clamp(0.0, usize_f64(self.points_v - 1))
        } else {
            rel_v.clamp(0.0, 1.0) * usize_f64(self.points_v - 1)
        };
        let gh = if self.points_h <= 1 {
            0.0
        } else if self.map_spacing_h > MIN_SPACING {
            ((rel_h - self.map_origin_h) / self.map_spacing_h)
                .clamp(0.0, usize_f64(self.points_h - 1))
        } else {
            rel_h.clamp(0.0, 1.0) * usize_f64(self.points_h - 1)
        };
        let v0 = (floor_non_negative_f64_to_u32(gv) as usize).min(self.points_v - 1);
        let h0 = (floor_non_negative_f64_to_u32(gh) as usize).min(self.points_h - 1);
        let (v1, h1) = (
            (v0 + 1).min(self.points_v - 1),
            (h0 + 1).min(self.points_h - 1),
        );
        let fv = f64_to_f32((gv - usize_f64(v0)).clamp(0.0, 1.0));
        let fh = f64_to_f32((gh - usize_f64(h0)).clamp(0.0, 1.0));

        let [rc, gc, bc] = rimm_rgb;
        let c_min = rc.min(gc).min(bc);
        let c_max = rc.max(gc).max(bc);
        let [wr, wg, wb, wmin, wmax] = self.input_weights;
        let pos_u = (wr * rc + wg * gc + wb * bc + wmin * c_min + wmax * c_max).clamp(0.0, 1.0);
        let gn = f64::from(pos_u) * usize_f64(self.points_n - 1);
        let n0 = (floor_non_negative_f64_to_u32(gn) as usize).min(self.points_n - 1);
        let n1 = (n0 + 1).min(self.points_n - 1);
        let fn_t = f64_to_f32((gn - usize_f64(n0)).clamp(0.0, 1.0));

        let node = |vi: usize, hi: usize| -> f32 {
            let base = (vi * self.points_h + hi) * self.points_n;
            let lo = self.gains[base + n0];
            let hi_val = self.gains[base + n1];
            lo + (hi_val - lo) * fn_t
        };
        let top = node(v0, h0) + (node(v0, h1) - node(v0, h0)) * fh;
        let bot = node(v1, h0) + (node(v1, h1) - node(v1, h0)) * fh;
        top + (bot - top) * fv
    }

    /// Applies `self` in place to a white-balanced linear camera RGB plane, mapping each pixel to
    /// `BaselineExposure`-scaled `RIMM` (`ProPhoto RGB D50`) via `cam_to_xyz_d50` and
    /// `baseline_exposure_gain` per DNG 1.6 §4.
    pub fn apply_to_camera_rgb_in_place(
        &self,
        width: usize,
        height: usize,
        cam_to_xyz_d50: &[[f32; 3]; 3],
        baseline_exposure_gain: f32,
        cam_rgb: &mut [[f32; 3]],
    ) {
        let total = width.saturating_mul(height);
        if width == 0 || height == 0 || cam_rgb.len() < total {
            return;
        }
        let ev = if baseline_exposure_gain.is_finite() && baseline_exposure_gain > 0.0 {
            baseline_exposure_gain
        } else {
            1.0
        };
        let cam_to_rimm: [[f32; 3]; 3] = std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                ev * (XYZ_D50_TO_RIMM[r][0] * cam_to_xyz_d50[0][c]
                    + XYZ_D50_TO_RIMM[r][1] * cam_to_xyz_d50[1][c]
                    + XYZ_D50_TO_RIMM[r][2] * cam_to_xyz_d50[2][c])
            })
        });
        let run_row = |(row, slice): (usize, &mut [[f32; 3]])| {
            for (col, px) in slice.iter_mut().enumerate() {
                let rimm = [
                    cam_to_rimm[0][0] * px[0]
                        + cam_to_rimm[0][1] * px[1]
                        + cam_to_rimm[0][2] * px[2],
                    cam_to_rimm[1][0] * px[0]
                        + cam_to_rimm[1][1] * px[1]
                        + cam_to_rimm[1][2] * px[2],
                    cam_to_rimm[2][0] * px[0]
                        + cam_to_rimm[2][1] * px[1]
                        + cam_to_rimm[2][2] * px[2],
                ];
                let g = self.sample_gain((row, col), (height, width), rimm);
                *px = [px[0] * g, px[1] * g, px[2] * g];
            }
        };
        #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
        cam_rgb[..total]
            .par_chunks_exact_mut(width)
            .enumerate()
            .for_each(run_row);
        #[cfg(not(all(feature = "rayon", not(target_arch = "wasm32"))))]
        cam_rgb[..total]
            .chunks_exact_mut(width)
            .enumerate()
            .for_each(run_row);
    }

    /// Adjusts spatial origin and spacing when cropping an uncropped image by `(crop_top, crop_left)`
    /// from `(full_h, full_w)` to `(active_h, active_w)`.
    #[must_use]
    pub fn cropped_to_active_area(
        &self,
        (crop_top, crop_left): (usize, usize),
        (full_h, full_w): (usize, usize),
        (active_h, active_w): (usize, usize),
    ) -> Self {
        if (crop_top == 0 && crop_left == 0 && active_h == full_h && active_w == full_w)
            || active_h == 0
            || active_w == 0
        {
            return self.clone();
        }
        let mut out = self.clone();
        if out.map_spacing_v > MIN_SPACING && full_h > 0 {
            let (fh, ah) = (usize_f64(full_h), usize_f64(active_h));
            out.map_origin_v = (out.map_origin_v * fh - usize_f64(crop_top)) / ah;
            out.map_spacing_v *= fh / ah;
        }
        if out.map_spacing_h > MIN_SPACING && full_w > 0 {
            let (fw, aw) = (usize_f64(full_w), usize_f64(active_w));
            out.map_origin_h = (out.map_origin_h * fw - usize_f64(crop_left)) / aw;
            out.map_spacing_h *= fw / aw;
        }
        out
    }

    /// Reorients spatial `(v, h)` grid vertices and origin/spacing to match `orientation`.
    #[must_use]
    pub fn transformed_for_orientation(&self, orientation: DngOrientation) -> Self {
        if orientation == DngOrientation::TopLeft {
            return self.clone();
        }
        let (fx, fy, sw) = match orientation {
            DngOrientation::TopLeft => (false, false, false),
            DngOrientation::TopRight => (true, false, false),
            DngOrientation::BottomRight => (true, true, false),
            DngOrientation::BottomLeft => (false, true, false),
            DngOrientation::LeftTop => (false, false, true),
            DngOrientation::RightTop => (false, true, true),
            DngOrientation::RightBottom => (true, true, true),
            DngOrientation::LeftBottom => (true, false, true),
        };
        let (pv, ph, pn) = (self.points_v, self.points_h, self.points_n);
        let ov = if fy && pv > 1 && self.map_spacing_v > MIN_SPACING {
            1.0 - (self.map_origin_v + self.map_spacing_v * usize_f64(pv - 1))
        } else if fy {
            1.0 - self.map_origin_v
        } else {
            self.map_origin_v
        };
        let oh = if fx && ph > 1 && self.map_spacing_h > MIN_SPACING {
            1.0 - (self.map_origin_h + self.map_spacing_h * usize_f64(ph - 1))
        } else if fx {
            1.0 - self.map_origin_h
        } else {
            self.map_origin_h
        };
        let (dst_rows, dst_cols) = if sw { (ph, pv) } else { (pv, ph) };
        let mut gains = vec![1.0_f32; dst_rows * dst_cols * pn];
        for dv in 0..dst_rows {
            for dh in 0..dst_cols {
                let (mv, mh) = if sw { (dh, dv) } else { (dv, dh) };
                let sv = if fy { pv - 1 - mv } else { mv };
                let sh = if fx { ph - 1 - mh } else { mh };
                let src_base = (sv * ph + sh) * pn;
                let dst_base = (dv * dst_cols + dh) * pn;
                gains[dst_base..dst_base + pn]
                    .copy_from_slice(&self.gains[src_base..src_base + pn]);
            }
        }
        Self {
            points_v: dst_rows,
            points_h: dst_cols,
            map_spacing_v: if sw {
                self.map_spacing_h
            } else {
                self.map_spacing_v
            },
            map_spacing_h: if sw {
                self.map_spacing_v
            } else {
                self.map_spacing_h
            },
            map_origin_v: if sw { oh } else { ov },
            map_origin_h: if sw { ov } else { oh },
            points_n: pn,
            input_weights: self.input_weights,
            gains,
        }
    }
}
