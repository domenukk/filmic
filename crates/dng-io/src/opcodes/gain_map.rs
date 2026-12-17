//! DNG 1.7.1.0 §7.4.9 `GainMap` (`ID = 9`) 2D lens-shading opcode, serialization, active-area
//! cropping, dihedral orientation transform, and GPU uniform buffer packing.

use super::{
    DNG_SPEC_1_3, DngAreaSpec, OPCODE_HEADER_BYTES, OpcodeId, encode_opcode_header, f64_to_f32,
    read_be_f32, read_be_f64, read_be_usize,
};
use crate::types::{BayerCfa, CfaColor, DngOrientation, DngSize, floor_non_negative_f64_to_u32};

const GAIN_MAP_HEADER_BYTES: usize = 76;
const MAX_GRID_DIM: usize = 256;
const MAX_PITCH: usize = 8;
const MAX_PLANES: usize = 4;
const MIN_CLAMPED_GAIN: f32 = 0.0625;
const MAX_CLAMPED_GAIN: f32 = 16.0;
const MIN_SPACING: f64 = 1.0e-9;

/// 4-channel RGGB lens-shading float grid (`[R, G_even, G_odd, B]` per `(row, col)` sample).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LensShadingGrid<'a> {
    /// Horizontal grid points (`MapPointsH`).
    pub cols: u32,
    /// Vertical grid points (`MapPointsV`).
    pub rows: u32,
    /// Interleaved `[R, G_even, G_odd, B]` gains (`len >= rows * cols * 4`).
    pub rggb_gains: &'a [f32],
}

/// Serializes a 4-channel RGGB [`LensShadingGrid`] into a big-endian DNG `OpcodeList2` (`0xC741`)
/// containing four 2×2-pitched `GainMap` (`ID = 9`) entries matched to `cfa`.
#[must_use]
pub fn build_gain_map_opcode_list2(
    grid: &LensShadingGrid<'_>,
    size: DngSize,
    cfa: BayerCfa,
) -> Option<Vec<u8>> {
    if grid.rows == 0 || grid.cols == 0 || size.width < 2 || size.height < 2 {
        return None;
    }
    let points = usize::try_from(grid.rows)
        .ok()?
        .checked_mul(usize::try_from(grid.cols).ok()?)?;
    (grid.rggb_gains.len() >= points.checked_mul(4)?).then_some(())?;
    let param_bytes = GAIN_MAP_HEADER_BYTES.checked_add(points.checked_mul(4)?)?;
    let param_u32 = u32::try_from(param_bytes).ok()?;
    let spacing_v = 1.0_f64 / f64::from(grid.rows.saturating_sub(1).max(1));
    let spacing_h = 1.0_f64 / f64::from(grid.cols.saturating_sub(1).max(1));
    let mut buf = Vec::with_capacity(4 + 4 * (OPCODE_HEADER_BYTES + param_bytes));
    buf.extend_from_slice(&4_u32.to_be_bytes());
    for (phase_idx, &color) in cfa.cell().iter().enumerate() {
        let row_phase = u32::try_from(phase_idx >> 1).ok()?;
        let col_phase = u32::try_from(phase_idx & 1).ok()?;
        let ch: usize = match color {
            CfaColor::Red => 0,
            CfaColor::Blue => 3,
            CfaColor::Green if row_phase == 0 => 1,
            CfaColor::Green => 2,
        };
        for w in [
            OpcodeId::GainMap.code(),
            DNG_SPEC_1_3,
            0,
            param_u32,
            row_phase,
            col_phase,
            size.height,
            size.width,
            0,
            1,
            2,
            2,
            grid.rows,
            grid.cols,
        ] {
            buf.extend_from_slice(&w.to_be_bytes());
        }
        for d in [spacing_v, spacing_h, 0.0, 0.0] {
            buf.extend_from_slice(&d.to_be_bytes());
        }
        buf.extend_from_slice(&1_u32.to_be_bytes());
        for pt in 0..points {
            let g = grid.rggb_gains[pt * 4 + ch];
            let safe = if g.is_finite() {
                g.clamp(0.25, MAX_CLAMPED_GAIN)
            } else {
                1.0
            };
            buf.extend_from_slice(&safe.to_bits().to_be_bytes());
        }
    }
    Some(buf)
}

/// Adobe DNG 1.7.1.0 §7.4.9 `GainMap` (`ID = 9`) 2D lens-shading grid.
#[derive(Debug, Clone, PartialEq)]
pub struct DngGainMapOpcode {
    /// Inclusive top row.
    pub top: usize,
    /// Inclusive left column.
    pub left: usize,
    /// Exclusive bottom row.
    pub bottom: usize,
    /// Exclusive right column.
    pub right: usize,
    /// First target plane index.
    pub plane: usize,
    /// Target plane count.
    pub planes: usize,
    /// Vertical pixel pitch (`1..=8`).
    pub row_pitch: usize,
    /// Horizontal pixel pitch (`1..=8`).
    pub col_pitch: usize,
    /// Vertical grid sample count (`MapPointsV`).
    pub points_v: usize,
    /// Horizontal grid sample count (`MapPointsH`).
    pub points_h: usize,
    /// Normalized vertical grid spacing (`MapSpacingV`).
    pub map_spacing_v: f64,
    /// Normalized horizontal grid spacing (`MapSpacingH`).
    pub map_spacing_h: f64,
    /// Normalized vertical grid origin (`MapOriginV`).
    pub map_origin_v: f64,
    /// Normalized horizontal grid origin (`MapOriginH`).
    pub map_origin_h: f64,
    /// Gain channels per grid point (`MapPlanes`).
    pub map_planes: usize,
    /// Row-major `[points_v][points_h][map_planes]` float gains.
    pub gains: Vec<f32>,
}

pub(crate) fn parse_single_gain_map_opcode(params: &[u8]) -> Option<DngGainMapOpcode> {
    (params.len() >= GAIN_MAP_HEADER_BYTES).then_some(())?;
    let area = DngAreaSpec::parse(params, 0)?;
    if area.plane.saturating_add(area.planes) > MAX_PLANES
        || area.row_pitch > MAX_PITCH
        || area.col_pitch > MAX_PITCH
    {
        return None;
    }
    let points_v = read_be_usize(params, 32).filter(|&n| (1..=MAX_GRID_DIM).contains(&n))?;
    let points_h = read_be_usize(params, 36).filter(|&n| (1..=MAX_GRID_DIM).contains(&n))?;
    let map_spacing_v = read_be_f64(params, 40).filter(|v| v.is_finite() && *v >= 0.0)?;
    let map_spacing_h = read_be_f64(params, 48).filter(|v| v.is_finite() && *v >= 0.0)?;
    let map_origin_v = read_be_f64(params, 56).filter(|v| v.is_finite())?;
    let map_origin_h = read_be_f64(params, 64).filter(|v| v.is_finite())?;
    let map_planes = read_be_usize(params, 72).filter(|&n| (1..=MAX_PLANES).contains(&n))?;
    let total = points_v.checked_mul(points_h)?.checked_mul(map_planes)?;
    (params.len() >= GAIN_MAP_HEADER_BYTES.checked_add(total.checked_mul(4)?)?).then_some(())?;
    let mut gains = Vec::with_capacity(total);
    for idx in 0..total {
        let v = read_be_f32(params, GAIN_MAP_HEADER_BYTES + idx * 4).filter(|x| x.is_finite())?;
        gains.push(v.clamp(MIN_CLAMPED_GAIN, MAX_CLAMPED_GAIN));
    }
    Some(DngGainMapOpcode {
        top: area.top,
        left: area.left,
        bottom: area.bottom,
        right: area.right,
        plane: area.plane,
        planes: area.planes,
        row_pitch: area.row_pitch,
        col_pitch: area.col_pitch,
        points_v,
        points_h,
        map_spacing_v,
        map_spacing_h,
        map_origin_v,
        map_origin_h,
        map_planes,
        gains,
    })
}

#[inline]
fn usize_f64(v: usize) -> f64 {
    f64::from(u32::try_from(v).unwrap_or(u32::MAX))
}

impl DngGainMapOpcode {
    /// Bilinearly samples `map_plane_idx` at `(row, col)` in a `(full_height, full_width)` frame.
    #[must_use]
    pub fn sample_gain_for_plane(
        &self,
        row: usize,
        col: usize,
        full_height: usize,
        full_width: usize,
        map_plane_idx: usize,
    ) -> f32 {
        if self.points_v == 0 || self.points_h == 0 || self.map_planes == 0 {
            return 1.0;
        }
        let p = map_plane_idx.min(self.map_planes - 1);
        let rel_v = (usize_f64(row) + 0.5) / usize_f64(full_height.max(1));
        let rel_h = (usize_f64(col) + 0.5) / usize_f64(full_width.max(1));
        let (max_v, max_h) = (usize_f64(self.points_v - 1), usize_f64(self.points_h - 1));
        let gv = if self.points_v <= 1 {
            0.0
        } else if self.map_spacing_v > MIN_SPACING {
            ((rel_v - self.map_origin_v) / self.map_spacing_v).clamp(0.0, max_v)
        } else {
            let span = usize_f64(self.bottom.saturating_sub(self.top).max(1));
            (usize_f64(row.saturating_sub(self.top)) / span).clamp(0.0, 1.0) * max_v
        };
        let gh = if self.points_h <= 1 {
            0.0
        } else if self.map_spacing_h > MIN_SPACING {
            ((rel_h - self.map_origin_h) / self.map_spacing_h).clamp(0.0, max_h)
        } else {
            let span = usize_f64(self.right.saturating_sub(self.left).max(1));
            (usize_f64(col.saturating_sub(self.left)) / span).clamp(0.0, 1.0) * max_h
        };
        let v0 = (floor_non_negative_f64_to_u32(gv) as usize).min(self.points_v - 1);
        let h0 = (floor_non_negative_f64_to_u32(gh) as usize).min(self.points_h - 1);
        let (v1, h1) = (
            (v0 + 1).min(self.points_v - 1),
            (h0 + 1).min(self.points_h - 1),
        );
        let fv = f64_to_f32((gv - usize_f64(v0)).clamp(0.0, 1.0));
        let fh = f64_to_f32((gh - usize_f64(h0)).clamp(0.0, 1.0));
        let sh = self.map_planes;
        let sv = self.points_h * sh;
        let g00 = self.gains[v0 * sv + h0 * sh + p];
        let g01 = self.gains[v0 * sv + h1 * sh + p];
        let g10 = self.gains[v1 * sv + h0 * sh + p];
        let g11 = self.gains[v1 * sv + h1 * sh + p];
        let top_v = g00 + (g01 - g00) * fh;
        let bot_v = g10 + (g11 - g10) * fh;
        top_v + (bot_v - top_v) * fv
    }

    /// Single-plane convenience sampler using `[bottom, right]` as frame dimensions.
    #[inline]
    #[must_use]
    pub fn sample_gain(&self, row: usize, col: usize) -> f32 {
        self.sample_gain_for_plane(row, col, self.bottom.max(1), self.right.max(1), 0)
    }

    /// Encodes this `GainMap` (`ID = 9`) into a standalone big-endian opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let total = self
            .points_v
            .saturating_mul(self.points_h)
            .saturating_mul(self.map_planes);
        let param_bytes = GAIN_MAP_HEADER_BYTES + total * 4;
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + param_bytes);
        encode_opcode_header(OpcodeId::GainMap, flags, param_bytes, &mut out);
        DngAreaSpec {
            top: self.top,
            left: self.left,
            bottom: self.bottom,
            right: self.right,
            plane: self.plane,
            planes: self.planes,
            row_pitch: self.row_pitch.max(1),
            col_pitch: self.col_pitch.max(1),
        }
        .encode_into(&mut out);
        out.extend_from_slice(&u32::try_from(self.points_v).unwrap_or(0).to_be_bytes());
        out.extend_from_slice(&u32::try_from(self.points_h).unwrap_or(0).to_be_bytes());
        for d in [
            self.map_spacing_v,
            self.map_spacing_h,
            self.map_origin_v,
            self.map_origin_h,
        ] {
            out.extend_from_slice(&d.to_be_bytes());
        }
        out.extend_from_slice(&u32::try_from(self.map_planes).unwrap_or(0).to_be_bytes());
        for &g in self.gains.iter().take(total) {
            out.extend_from_slice(&g.to_bits().to_be_bytes());
        }
        out
    }

    /// Adjusts `[top, left, bottom, right]` and relative grid geometry after cropping an
    /// `ActiveArea` origin `(crop_top, crop_left)` of size `(active_h, active_w)`, preserving
    /// exact modular `row_pitch`/`col_pitch` CFA phase when `crop_top` or `crop_left` is odd.
    #[must_use]
    pub fn cropped_to_active_area(
        &self,
        crop_top: usize,
        crop_left: usize,
        active_h: usize,
        active_w: usize,
    ) -> Option<Self> {
        if active_h == 0 || active_w == 0 {
            return None;
        }
        let rp = self.row_pitch.max(1);
        let cp = self.col_pitch.max(1);
        // DNG 1.7.1.0 §7.1 compliant opcodes already authored in `[0..active_h, 0..active_w]` local space.
        if self.top < rp && self.left < cp && self.bottom == active_h && self.right == active_w {
            return Some(self.clone());
        }
        let shifted_start = |start: usize, crop: usize, pitch: usize| -> usize {
            if start >= crop {
                start - crop
            } else {
                let rem = (crop - start) % pitch;
                if rem == 0 { 0 } else { pitch - rem }
            }
        };
        let top = shifted_start(self.top, crop_top, rp);
        let left = shifted_start(self.left, crop_left, cp);
        let bottom = self.bottom.saturating_sub(crop_top).min(active_h);
        let right = self.right.saturating_sub(crop_left).min(active_w);
        if bottom <= top || right <= left {
            return None;
        }
        let mut copy = self.clone();
        // Rescale frame-normalized `[0, 1]` grid origin/spacing across all phases whenever the map
        // covered full uncropped sensor coordinates (including 1-px odd crops where `top == crop_top`
        // and bottom/right-only crops where `crop_top == 0` or `crop_left == 0`).
        if self.top < rp && self.bottom > active_h && self.map_spacing_v > MIN_SPACING {
            let (full_h, act_h) = (usize_f64(self.bottom), usize_f64(active_h));
            copy.map_origin_v = (self.map_origin_v * full_h - usize_f64(crop_top)) / act_h;
            copy.map_spacing_v = self.map_spacing_v * (full_h / act_h);
        }
        if self.left < cp && self.right > active_w && self.map_spacing_h > MIN_SPACING {
            let (full_w, act_w) = (usize_f64(self.right), usize_f64(active_w));
            copy.map_origin_h = (self.map_origin_h * full_w - usize_f64(crop_left)) / act_w;
            copy.map_spacing_h = self.map_spacing_h * (full_w / act_w);
        }
        copy.top = top;
        copy.left = left;
        copy.bottom = bottom;
        copy.right = right;
        Some(copy)
    }

    /// Reorients `[top, left, bottom, right]`, `row_pitch`/`col_pitch`, `map_origin`/`map_spacing`,
    /// and the 2D `gains` grid across any [`DngOrientation`] on a `(height, width)` image.
    #[must_use]
    pub fn transformed_for_orientation(
        &self,
        orientation: DngOrientation,
        height: usize,
        width: usize,
    ) -> Self {
        if orientation == DngOrientation::TopLeft
            || self.points_v == 0
            || self.points_h == 0
            || self.map_planes == 0
            || height == 0
            || width == 0
        {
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
        let flip_span = |start: usize, end: usize, pitch: usize, dim: usize| -> (usize, usize) {
            let ec = end.min(dim);
            if ec <= start {
                return (0, 0);
            }
            let p = pitch.max(1);
            let last_hit = start + ((ec - 1 - start) / p) * p;
            let new_start = dim - 1 - last_hit;
            let new_end = dim - start;
            (new_start, new_end)
        };
        let (rp, cp) = (self.row_pitch.max(1), self.col_pitch.max(1));
        let (mt, mb) = if fy {
            flip_span(self.top, self.bottom, rp, height)
        } else {
            (self.top.min(height), self.bottom.min(height))
        };
        let (ml, mr) = if fx {
            flip_span(self.left, self.right, cp, width)
        } else {
            (self.left.min(width), self.right.min(width))
        };
        let (pv, ph, mp) = (self.points_v, self.points_h, self.map_planes);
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
        let expected = pv.saturating_mul(ph).saturating_mul(mp);
        let mut gains = vec![1.0_f32; dst_rows * dst_cols * mp];
        if self.gains.len() >= expected {
            for dv in 0..dst_rows {
                for dh in 0..dst_cols {
                    let (gv, gh) = if sw { (dh, dv) } else { (dv, dh) };
                    let sv = if fy { pv - 1 - gv } else { gv };
                    let sh = if fx { ph - 1 - gh } else { gh };
                    let sb = (sv * ph + sh) * mp;
                    let db = (dv * dst_cols + dh) * mp;
                    gains[db..db + mp].copy_from_slice(&self.gains[sb..sb + mp]);
                }
            }
        }
        Self {
            top: if sw { ml } else { mt },
            left: if sw { mt } else { ml },
            bottom: if sw { mr } else { mb },
            right: if sw { mb } else { mr },
            plane: self.plane,
            planes: self.planes,
            row_pitch: if sw { cp } else { rp },
            col_pitch: if sw { rp } else { cp },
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
            map_planes: mp,
            gains,
        }
    }
}

/// GPU-ready 4-plane DNG `GainMap` buffer and shader uniform layout.
#[derive(Debug, Clone, PartialEq)]
pub struct PackedDngGainMap {
    /// Four contiguous `[points_v * points_h]` phase planes.
    pub planes: Vec<f32>,
    /// `[points_v, points_h, top_aligned, left_aligned]`.
    pub grid: [u32; 4],
    /// `[origin_v, origin_h, inv_spacing_v, inv_spacing_h]`.
    pub geom: [f32; 4],
    /// `[bottom, right, full_height, full_width]`.
    pub bounds: [u32; 4],
}

/// Packs a uniform 1-plane or 4-phase 2×2-pitched `GainMap` slice for GPU compute shaders.
#[must_use]
pub fn pack_dng_gain_maps_for_gpu(
    gain_maps: &[DngGainMapOpcode],
    width: usize,
    height: usize,
) -> Option<PackedDngGainMap> {
    let first = gain_maps.first()?;
    let (pv, ph) = (first.points_v, first.points_h);
    if pv == 0 || ph == 0 || width < 2 || height < 2 || first.map_planes != 1 {
        return None;
    }
    let stride = pv.checked_mul(ph)?;
    (first.gains.len() == stride).then_some(())?;
    let (ta, la) = (first.top & !1, first.left & !1);
    let (bc, rc) = (first.bottom.min(height), first.right.min(width));
    (bc > ta && rc > la).then_some(())?;
    let mut planes = vec![1.0_f32; stride.checked_mul(4)?];
    if gain_maps.len() == 1 && first.plane == 0 && first.row_pitch == 1 && first.col_pitch == 1 {
        for p in 0..4 {
            planes[p * stride..(p + 1) * stride].copy_from_slice(&first.gains);
        }
    } else if gain_maps.iter().all(|gm| {
        gm.plane == 0
            && gm.map_planes == 1
            && gm.row_pitch == 2
            && gm.col_pitch == 2
            && gm.points_v == pv
            && gm.points_h == ph
            && gm.gains.len() == stride
            && (gm.top & !1) == ta
            && (gm.left & !1) == la
            && gm.bottom.min(height) == bc
            && gm.right.min(width) == rc
            && (gm.map_origin_v - first.map_origin_v).abs() <= 1.0e-6
            && (gm.map_origin_h - first.map_origin_h).abs() <= 1.0e-6
            && (gm.map_spacing_v - first.map_spacing_v).abs() <= 1.0e-6
            && (gm.map_spacing_h - first.map_spacing_h).abs() <= 1.0e-6
    }) {
        for gm in gain_maps {
            let idx = ((gm.top & 1) << 1) | (gm.left & 1);
            planes[idx * stride..(idx + 1) * stride].copy_from_slice(&gm.gains);
        }
    } else {
        return None;
    }
    let inv_sp = |pts: usize, sp: f64| -> Option<f32> {
        if pts <= 1 {
            Some(0.0)
        } else if sp > MIN_SPACING {
            Some(f64_to_f32(1.0 / sp))
        } else {
            u16::try_from(pts - 1).ok().map(f32::from)
        }
    };
    let (ov, oh) = (
        if first.map_spacing_v > MIN_SPACING {
            f64_to_f32(first.map_origin_v)
        } else {
            0.0
        },
        if first.map_spacing_h > MIN_SPACING {
            f64_to_f32(first.map_origin_h)
        } else {
            0.0
        },
    );
    Some(PackedDngGainMap {
        planes,
        grid: [
            u32::try_from(pv).ok()?,
            u32::try_from(ph).ok()?,
            u32::try_from(ta).ok()?,
            u32::try_from(la).ok()?,
        ],
        geom: [
            ov,
            oh,
            inv_sp(pv, first.map_spacing_v)?,
            inv_sp(ph, first.map_spacing_h)?,
        ],
        bounds: [
            u32::try_from(bc).ok()?,
            u32::try_from(rc).ok()?,
            u32::try_from(height).ok()?,
            u32::try_from(width).ok()?,
        ],
    })
}
