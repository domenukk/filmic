//! DNG 1.4/1.7 spec-compliant `ProPhoto` RGB <-> HSV trilinear lookup (`wide::f32x8` SIMD +
//! Rayon), sRGB encoding gamma, Fritsch-Carlson / PCHIP monotone cubic Hermite `ProfileToneCurve`
//! evaluation, and batch parallel slice evaluators for [`super`].

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
use rayon::prelude::*;
use wide::f32x8;

use super::{
    DngHueSatEntry, DngHueSatMap, DngProfileTableEncoding, DngProfileTables, DngProfileToneCurve,
    PROPHOTO_D50_TO_REC2020_D65, REC2020_D65_TO_PROPHOTO_D50,
};
use crate::{
    calibration::{DngCalibrationInput, DngColorCalibration, mat3_mul, mat3_vec3},
    opcodes::XYZ_D50_TO_RIMM,
    types::{floor_non_negative_f32_to_u32, usize_to_f32},
};

const SIMD_LANES: usize = 8;
const HUE_FULL_CIRCLE_DEG: f32 = 360.0;
const INV_HUE_FULL_CIRCLE_DEG: f32 = 1.0 / HUE_FULL_CIRCLE_DEG;
const HUE_SECTOR_DEG: f32 = 60.0;
const INV_HUE_SECTOR_DEG: f32 = 1.0 / HUE_SECTOR_DEG;
const HUE_SECTOR_COUNT: u32 = 6;
const HUE_GREEN_OFFSET: f32 = 2.0;
const HUE_BLUE_OFFSET: f32 = 4.0;
const BLACK_EPSILON: f32 = 1.0e-7;
const DELTA_SAFE_FLOOR: f32 = 1.0e-12;
const NEUTRAL_SAT_EPSILON: f32 = 1.0e-6;
const EV_GAIN_EPSILON: f32 = 1.0e-5;
const MIN_EXPOSURE_GAIN: f32 = 1.0e-6;

const SRGB_LINEAR_ENCODE_CUTOFF: f32 = 0.003_130_8;
const SRGB_LINEAR_DECODE_CUTOFF: f32 = 0.040_45;
const SRGB_LINEAR_SLOPE: f32 = 12.92;
const INV_SRGB_LINEAR_SLOPE: f32 = 1.0 / SRGB_LINEAR_SLOPE;
const SRGB_GAMMA_SCALE: f32 = 1.055;
const INV_SRGB_GAMMA_SCALE: f32 = 1.0 / SRGB_GAMMA_SCALE;
const SRGB_GAMMA_OFFSET: f32 = 0.055;
const SRGB_ENCODE_EXP: f32 = 1.0 / 2.4;
const SRGB_DECODE_EXP: f32 = 2.4;

const HERMITE_C3: f32 = 2.0;
const HERMITE_C2: f32 = 3.0;
const HERMITE_H10_C2: f32 = 2.0;

#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const MIN_PARALLEL_PIXELS: usize = 4_096;
#[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
const PARALLEL_BLOCK_CHUNK_SIZE: usize = 256;

#[inline]
fn srgb_encode_channel(x: f32) -> f32 {
    if !x.is_finite() || x <= 0.0 {
        return 0.0;
    }
    if x <= SRGB_LINEAR_ENCODE_CUTOFF {
        SRGB_LINEAR_SLOPE * x
    } else {
        SRGB_GAMMA_SCALE * x.powf(SRGB_ENCODE_EXP) - SRGB_GAMMA_OFFSET
    }
}

#[inline]
fn srgb_decode_channel(x: f32) -> f32 {
    if !x.is_finite() || x <= 0.0 {
        return 0.0;
    }
    if x <= SRGB_LINEAR_DECODE_CUTOFF {
        x * INV_SRGB_LINEAR_SLOPE
    } else {
        ((x + SRGB_GAMMA_OFFSET) * INV_SRGB_GAMMA_SCALE).powf(SRGB_DECODE_EXP)
    }
}

#[inline]
fn srgb_encode_f32x8(v: f32x8) -> f32x8 {
    let clamped = v.max(f32x8::ZERO);
    let lin = clamped * f32x8::splat(SRGB_LINEAR_SLOPE);
    let gamma = f32x8::splat(SRGB_GAMMA_SCALE) * clamped.powf_simd(f32x8::splat(SRGB_ENCODE_EXP))
        - f32x8::splat(SRGB_GAMMA_OFFSET);
    let use_lin = clamped.simd_le(f32x8::splat(SRGB_LINEAR_ENCODE_CUTOFF));
    let non_pos = v.simd_le(f32x8::ZERO);
    non_pos.select(f32x8::ZERO, use_lin.select(lin, gamma))
}

#[inline]
fn srgb_decode_f32x8(v: f32x8) -> f32x8 {
    let clamped = v.max(f32x8::ZERO);
    let lin = clamped * f32x8::splat(INV_SRGB_LINEAR_SLOPE);
    let base = (clamped + f32x8::splat(SRGB_GAMMA_OFFSET)) * f32x8::splat(INV_SRGB_GAMMA_SCALE);
    let gamma = base.powf_simd(f32x8::splat(SRGB_DECODE_EXP));
    let use_lin = clamped.simd_le(f32x8::splat(SRGB_LINEAR_DECODE_CUTOFF));
    let non_pos = v.simd_le(f32x8::ZERO);
    non_pos.select(f32x8::ZERO, use_lin.select(lin, gamma))
}

#[inline]
fn wrap_hue_deg_f32x8(h: f32x8) -> f32x8 {
    let full = f32x8::splat(HUE_FULL_CIRCLE_DEG);
    let q = (h * f32x8::splat(INV_HUE_FULL_CIRCLE_DEG)).floor();
    let w = h - q * full;
    let fix_lo = w.simd_lt(f32x8::ZERO).select(w + full, w);
    fix_lo.simd_ge(full).select(fix_lo - full, fix_lo)
}

#[inline]
fn mat3_f32x8(m: &[[f32; 3]; 3], [r, g, b]: [f32x8; 3]) -> [f32x8; 3] {
    [
        f32x8::splat(m[0][0]) * r + f32x8::splat(m[0][1]) * g + f32x8::splat(m[0][2]) * b,
        f32x8::splat(m[1][0]) * r + f32x8::splat(m[1][1]) * g + f32x8::splat(m[1][2]) * b,
        f32x8::splat(m[2][0]) * r + f32x8::splat(m[2][1]) * g + f32x8::splat(m[2][2]) * b,
    ]
}

#[inline]
fn load_rgb_f32x8(blk: &[[f32; 3]; SIMD_LANES]) -> [f32x8; 3] {
    [
        f32x8::from(blk.map(|p| p[0])),
        f32x8::from(blk.map(|p| p[1])),
        f32x8::from(blk.map(|p| p[2])),
    ]
}

#[inline]
fn store_rgb_f32x8(blk: &mut [[f32; 3]; SIMD_LANES], [r, g, b]: [f32x8; 3]) {
    let (ra, ga, ba) = (r.to_array(), g.to_array(), b.to_array());
    for lane in 0..SIMD_LANES {
        blk[lane] = [ra[lane], ga[lane], ba[lane]];
    }
}

#[inline]
fn prophoto_rgb_to_hsv_f32x8([r_in, g_in, b_in]: [f32x8; 3]) -> [f32x8; 3] {
    let red = r_in.max(f32x8::ZERO);
    let grn = g_in.max(f32x8::ZERO);
    let blu = b_in.max(f32x8::ZERO);
    let max_c = red.max(grn).max(blu);
    let min_c = red.min(grn).min(blu);
    let delta = max_c - min_c;
    let eps = f32x8::splat(BLACK_EPSILON);
    let black_mask = max_c.simd_le(eps);
    let gray_mask = black_mask | delta.simd_le(eps * max_c);
    let safe_max = max_c.max(eps);
    let safe_delta = delta.max(f32x8::splat(DELTA_SAFE_FLOOR));
    let sat = gray_mask.select(
        f32x8::ZERO,
        (delta / safe_max).max(f32x8::ZERO).min(f32x8::ONE),
    );

    let tol = eps * max_c;
    let is_r = (max_c - red).abs().simd_le(tol);
    let is_g = (max_c - grn).abs().simd_le(tol);
    let sec_r = (grn - blu) / safe_delta;
    let sec_g = f32x8::splat(HUE_GREEN_OFFSET) + (blu - red) / safe_delta;
    let sec_b = f32x8::splat(HUE_BLUE_OFFSET) + (red - grn) / safe_delta;
    let raw_sector = is_r.select(sec_r, is_g.select(sec_g, sec_b));
    let hue_deg = gray_mask.select(
        f32x8::ZERO,
        wrap_hue_deg_f32x8(raw_sector * f32x8::splat(HUE_SECTOR_DEG)),
    );
    let val = black_mask.select(f32x8::ZERO, max_c);
    [hue_deg, sat, val]
}

#[inline]
fn hsv_to_prophoto_rgb_f32x8([hue_deg, sat_raw, val_raw]: [f32x8; 3]) -> [f32x8; 3] {
    let val = val_raw.max(f32x8::ZERO);
    let sat = sat_raw.max(f32x8::ZERO).min(f32x8::ONE);
    let neutral = val.simd_le(f32x8::ZERO) | sat.simd_le(f32x8::splat(NEUTRAL_SAT_EPSILON));
    let h_wrapped = wrap_hue_deg_f32x8(hue_deg) * f32x8::splat(INV_HUE_SECTOR_DEG);
    let hf = h_wrapped.floor();
    let frac = h_wrapped - hf;
    let p_val = val * (f32x8::ONE - sat);
    let q_val = val * (f32x8::ONE - sat * frac);
    let t_val = val * (f32x8::ONE - sat * (f32x8::ONE - frac));

    let sec0 = hf.simd_lt(f32x8::splat(1.0));
    let sec1 = hf.simd_lt(f32x8::splat(2.0));
    let sec2 = hf.simd_lt(f32x8::splat(3.0));
    let sec3 = hf.simd_lt(f32x8::splat(4.0));
    let sec4 = hf.simd_lt(f32x8::splat(5.0));

    let red = sec0.select(
        val,
        sec1.select(
            q_val,
            sec2.select(p_val, sec3.select(p_val, sec4.select(t_val, val))),
        ),
    );
    let grn = sec0.select(
        t_val,
        sec1.select(
            val,
            sec2.select(val, sec3.select(q_val, sec4.select(p_val, p_val))),
        ),
    );
    let blu = sec0.select(
        p_val,
        sec1.select(
            p_val,
            sec2.select(t_val, sec3.select(val, sec4.select(val, q_val))),
        ),
    );
    [
        neutral.select(val, red),
        neutral.select(val, grn),
        neutral.select(val, blu),
    ]
}

/// Converts non-negative `ProPhoto` RGB `[r, g, b]` into `[hue_deg, sat, val]` with
/// `hue_deg in [0.0, 360.0)`, `sat in [0.0, 1.0]`, and `val = max(r, g, b)`.
#[inline]
#[must_use]
pub fn prophoto_rgb_to_hsv(rgb: [f32; 3]) -> [f32; 3] {
    let r = rgb[0].max(0.0);
    let g = rgb[1].max(0.0);
    let b = rgb[2].max(0.0);
    let max_c = r.max(g).max(b);
    let min_c = r.min(g).min(b);
    let delta = max_c - min_c;
    if max_c <= BLACK_EPSILON {
        return [0.0, 0.0, 0.0];
    }
    if delta <= BLACK_EPSILON * max_c {
        return [0.0, 0.0, max_c];
    }
    let sat = (delta / max_c).clamp(0.0, 1.0);
    let raw_sector = if (max_c - r).abs() <= BLACK_EPSILON * max_c {
        (g - b) / delta
    } else if (max_c - g).abs() <= BLACK_EPSILON * max_c {
        HUE_GREEN_OFFSET + (b - r) / delta
    } else {
        HUE_BLUE_OFFSET + (r - g) / delta
    };
    let hue_deg = (raw_sector * HUE_SECTOR_DEG).rem_euclid(HUE_FULL_CIRCLE_DEG);
    [hue_deg, sat, max_c]
}

/// Converts `[hue_deg, sat, val]` back into linear `ProPhoto` RGB `[r, g, b]`.
#[inline]
#[must_use]
pub fn hsv_to_prophoto_rgb(hsv: [f32; 3]) -> [f32; 3] {
    let [hue_deg, sat_raw, val_raw] = hsv;
    let val = val_raw.max(0.0);
    let sat = sat_raw.clamp(0.0, 1.0);
    if val <= 0.0 || sat <= NEUTRAL_SAT_EPSILON {
        return [val, val, val];
    }
    let h_wrapped = hue_deg.rem_euclid(HUE_FULL_CIRCLE_DEG) / HUE_SECTOR_DEG;
    let sector = floor_non_negative_f32_to_u32(h_wrapped) % HUE_SECTOR_COUNT;
    let frac = h_wrapped - h_wrapped.floor();
    let p = val * (1.0 - sat);
    let q = val * (1.0 - sat * frac);
    let t = val * (1.0 - sat * (1.0 - frac));
    match sector {
        0 => [val, t, p],
        1 => [q, val, p],
        2 => [p, val, t],
        3 => [p, q, val],
        4 => [t, p, val],
        _ => [val, p, q],
    }
}

#[inline]
fn lerp_f32x8(a: f32x8, b: f32x8, t: f32x8) -> f32x8 {
    (b - a).mul_add(t, a)
}

#[inline]
fn gather_entries_f32x8(
    entries: &[DngHueSatEntry],
    indices: [usize; SIMD_LANES],
) -> (f32x8, f32x8, f32x8) {
    let mut dh = [0.0_f32; SIMD_LANES];
    let mut ds = [1.0_f32; SIMD_LANES];
    let mut dv = [1.0_f32; SIMD_LANES];
    for lane in 0..SIMD_LANES {
        let e = entries[indices[lane]];
        dh[lane] = e.hue_shift_deg;
        ds[lane] = e.sat_scale;
        dv[lane] = e.val_scale;
    }
    (f32x8::from(dh), f32x8::from(ds), f32x8::from(dv))
}

#[inline]
fn trilinear_3_f32x8(
    corners: &[(f32x8, f32x8, f32x8); 8],
    (fh, fs, fv): (f32x8, f32x8, f32x8),
) -> (f32x8, f32x8, f32x8) {
    let interp_lane = |extract: fn((f32x8, f32x8, f32x8)) -> f32x8| {
        let s00 = lerp_f32x8(extract(corners[0]), extract(corners[1]), fs);
        let s01 = lerp_f32x8(extract(corners[2]), extract(corners[3]), fs);
        let s10 = lerp_f32x8(extract(corners[4]), extract(corners[5]), fs);
        let s11 = lerp_f32x8(extract(corners[6]), extract(corners[7]), fs);
        let h0 = lerp_f32x8(s00, s01, fh);
        let h1 = lerp_f32x8(s10, s11, fh);
        lerp_f32x8(h0, h1, fv)
    };
    (
        interp_lane(|x| x.0),
        interp_lane(|x| x.1),
        interp_lane(|x| x.2),
    )
}

impl DngHueSatMap {
    /// Trilinearly samples `(hue_shift_deg, sat_scale, val_scale)` at `(hue_deg, sat, val)`
    /// with periodic hue wrapping modulo `hue_divisions` and clamped saturation/value axes.
    #[must_use]
    pub fn sample_hsv(&self, hue_deg: f32, sat: f32, val: f32) -> DngHueSatEntry {
        let h_divs = self.dims.hue_divisions as usize;
        let s_divs = self.dims.sat_divisions as usize;
        let v_divs = self.dims.val_divisions as usize;
        let expected = h_divs.saturating_mul(s_divs).saturating_mul(v_divs);
        if expected == 0 || self.entries.len() < expected {
            return DngHueSatEntry::IDENTITY;
        }

        let (h0, h1, fh) = if h_divs <= 1 {
            (0_usize, 0_usize, 0.0_f32)
        } else {
            let h_norm = hue_deg.rem_euclid(HUE_FULL_CIRCLE_DEG) / HUE_FULL_CIRCLE_DEG;
            let h_pos = h_norm * usize_to_f32(h_divs);
            let h_idx = (floor_non_negative_f32_to_u32(h_pos) as usize) % h_divs;
            let h_next = (h_idx + 1) % h_divs;
            (h_idx, h_next, (h_pos - h_pos.floor()).clamp(0.0, 1.0))
        };

        let (s0, s1, fs) = clamped_axis_coord(sat, s_divs);
        let (v0, v1, fv) = clamped_axis_coord(val, v_divs);

        let at = |vi: usize, hi: usize, si: usize| -> DngHueSatEntry {
            self.entries[(vi * h_divs + hi) * s_divs + si]
        };

        let c00 = at(v0, h0, s0).lerp(at(v0, h0, s1), fs);
        let c01 = at(v0, h1, s0).lerp(at(v0, h1, s1), fs);
        let c10 = at(v1, h0, s0).lerp(at(v1, h0, s1), fs);
        let c11 = at(v1, h1, s0).lerp(at(v1, h1, s1), fs);
        let c0 = c00.lerp(c01, fh);
        let c1 = c10.lerp(c11, fh);
        c0.lerp(c1, fv)
    }

    fn sample_hsv_f32x8(&self, hue_deg: f32x8, sat: f32x8, val: f32x8) -> (f32x8, f32x8, f32x8) {
        let h_divs = self.dims.hue_divisions as usize;
        let s_divs = self.dims.sat_divisions as usize;
        let v_divs = self.dims.val_divisions as usize;
        let expected = h_divs.saturating_mul(s_divs).saturating_mul(v_divs);
        if expected == 0 || self.entries.len() < expected {
            return (f32x8::ZERO, f32x8::ONE, f32x8::ONE);
        }

        let (h0_a, h1_a, frac_hue) = if h_divs <= 1 {
            ([0_usize; SIMD_LANES], [0_usize; SIMD_LANES], f32x8::ZERO)
        } else {
            let h_pos = wrap_hue_deg_f32x8(hue_deg)
                * f32x8::splat(INV_HUE_FULL_CIRCLE_DEG * usize_to_f32(h_divs));
            let h_floor = h_pos.floor();
            let fh = (h_pos - h_floor).max(f32x8::ZERO).min(f32x8::ONE);
            let h_floor_a = h_floor.to_array();
            let mut h0 = [0_usize; SIMD_LANES];
            let mut h1 = [0_usize; SIMD_LANES];
            for lane in 0..SIMD_LANES {
                let idx = (floor_non_negative_f32_to_u32(h_floor_a[lane]) as usize) % h_divs;
                h0[lane] = idx;
                h1[lane] = (idx + 1) % h_divs;
            }
            (h0, h1, fh)
        };
        let (sat_lo, sat_hi, frac_sat) = clamped_axis_coord_f32x8(sat, s_divs);
        let (val_lo, val_hi, frac_val) = clamped_axis_coord_f32x8(val, v_divs);

        let idx_arr =
            |va: [usize; SIMD_LANES], ha: [usize; SIMD_LANES], sa: [usize; SIMD_LANES]| {
                std::array::from_fn::<usize, SIMD_LANES, _>(|l| {
                    (va[l] * h_divs + ha[l]) * s_divs + sa[l]
                })
            };
        let corners = [
            gather_entries_f32x8(&self.entries, idx_arr(val_lo, h0_a, sat_lo)),
            gather_entries_f32x8(&self.entries, idx_arr(val_lo, h0_a, sat_hi)),
            gather_entries_f32x8(&self.entries, idx_arr(val_lo, h1_a, sat_lo)),
            gather_entries_f32x8(&self.entries, idx_arr(val_lo, h1_a, sat_hi)),
            gather_entries_f32x8(&self.entries, idx_arr(val_hi, h0_a, sat_lo)),
            gather_entries_f32x8(&self.entries, idx_arr(val_hi, h0_a, sat_hi)),
            gather_entries_f32x8(&self.entries, idx_arr(val_hi, h1_a, sat_lo)),
            gather_entries_f32x8(&self.entries, idx_arr(val_hi, h1_a, sat_hi)),
        ];
        trilinear_3_f32x8(&corners, (frac_hue, frac_sat, frac_val))
    }

    fn apply_prophoto_rgb_f32x8(&self, [r, g, b]: [f32x8; 3]) -> [f32x8; 3] {
        let inf = f32x8::splat(f32::INFINITY);
        let finite = r.abs().simd_lt(inf) & g.abs().simd_lt(inf) & b.abs().simd_lt(inf);
        let max_c = r.max(g).max(b);
        let valid = finite & max_c.simd_gt(f32x8::ZERO);
        let hdr_scale = max_c.max(f32x8::ONE);
        let inv_hdr = f32x8::ONE / hdr_scale;
        let norm_lin = [
            (r * inv_hdr).max(f32x8::ZERO),
            (g * inv_hdr).max(f32x8::ZERO),
            (b * inv_hdr).max(f32x8::ZERO),
        ];
        let encoded = match self.encoding {
            DngProfileTableEncoding::Linear => norm_lin,
            DngProfileTableEncoding::Srgb => norm_lin.map(srgb_encode_f32x8),
        };
        let [h_deg, sat, val] = prophoto_rgb_to_hsv_f32x8(encoded);
        let non_black = valid & val.simd_gt(f32x8::splat(BLACK_EPSILON));
        let (dh, ds, dv) = self.sample_hsv_f32x8(h_deg, sat, val);
        let v_out = (val * dv).max(f32x8::ZERO);
        let h_out = wrap_hue_deg_f32x8(h_deg + dh);
        let s_out = (sat * ds).max(f32x8::ZERO).min(f32x8::ONE);
        let colored = hsv_to_prophoto_rgb_f32x8([h_out, s_out, v_out]);
        let neutral = sat.simd_le(f32x8::splat(NEUTRAL_SAT_EPSILON));
        let adj_encoded = [
            neutral.select(v_out, colored[0]),
            neutral.select(v_out, colored[1]),
            neutral.select(v_out, colored[2]),
        ];
        let out_lin = match self.encoding {
            DngProfileTableEncoding::Linear => adj_encoded,
            DngProfileTableEncoding::Srgb => adj_encoded.map(srgb_decode_f32x8),
        };
        [
            non_black.select(out_lin[0] * hdr_scale, f32x8::ZERO),
            non_black.select(out_lin[1] * hdr_scale, f32x8::ZERO),
            non_black.select(out_lin[2] * hdr_scale, f32x8::ZERO),
        ]
    }

    /// Evaluates this HSV profile table on a single scene-linear `ProPhoto` RGB pixel `[r, g, b]`,
    /// preserving pure black `(0, 0, 0)`, neutral grays (`sat == 0`), and HDR `> 1.0` headroom.
    #[must_use]
    pub fn apply_prophoto_rgb(&self, rgb: [f32; 3]) -> [f32; 3] {
        if !rgb[0].is_finite() || !rgb[1].is_finite() || !rgb[2].is_finite() {
            return [0.0, 0.0, 0.0];
        }
        let max_c = rgb[0].max(rgb[1]).max(rgb[2]);
        if max_c <= 0.0 {
            return [0.0, 0.0, 0.0];
        }

        // Factor out HDR headroom (> 1.0) so both Linear and sRGB table encodings preserve
        // scene-referred specular highlights continuously without clipping at 1.0.
        let hdr_scale = max_c.max(1.0);
        let inv_hdr = 1.0 / hdr_scale;
        let norm_lin = [
            (rgb[0] * inv_hdr).max(0.0),
            (rgb[1] * inv_hdr).max(0.0),
            (rgb[2] * inv_hdr).max(0.0),
        ];

        let encoded = match self.encoding {
            DngProfileTableEncoding::Linear => norm_lin,
            DngProfileTableEncoding::Srgb => norm_lin.map(srgb_encode_channel),
        };

        let [h_deg, sat, val] = prophoto_rgb_to_hsv(encoded);
        if val <= BLACK_EPSILON {
            return [0.0, 0.0, 0.0];
        }
        let delta = self.sample_hsv(h_deg, sat, val);
        let adj_encoded = if sat <= NEUTRAL_SAT_EPSILON {
            let v_out = (val * delta.val_scale).max(0.0);
            [v_out, v_out, v_out]
        } else {
            let h_out = (h_deg + delta.hue_shift_deg).rem_euclid(HUE_FULL_CIRCLE_DEG);
            let s_out = (sat * delta.sat_scale).clamp(0.0, 1.0);
            let v_out = (val * delta.val_scale).max(0.0);
            hsv_to_prophoto_rgb([h_out, s_out, v_out])
        };

        let out_lin = match self.encoding {
            DngProfileTableEncoding::Linear => adj_encoded,
            DngProfileTableEncoding::Srgb => adj_encoded.map(srgb_decode_channel),
        };
        [
            out_lin[0] * hdr_scale,
            out_lin[1] * hdr_scale,
            out_lin[2] * hdr_scale,
        ]
    }
}

#[inline]
fn clamped_axis_coord(coord: f32, divs: usize) -> (usize, usize, f32) {
    if divs <= 1 {
        return (0, 0, 0.0);
    }
    let last = divs - 1;
    let pos = coord.clamp(0.0, 1.0) * usize_to_f32(last);
    let i0 = (floor_non_negative_f32_to_u32(pos) as usize).min(last);
    let i1 = (i0 + 1).min(last);
    let frac = (pos - usize_to_f32(i0)).clamp(0.0, 1.0);
    (i0, i1, frac)
}

#[inline]
fn clamped_axis_coord_f32x8(
    coord: f32x8,
    divs: usize,
) -> ([usize; SIMD_LANES], [usize; SIMD_LANES], f32x8) {
    if divs <= 1 {
        return ([0; SIMD_LANES], [0; SIMD_LANES], f32x8::ZERO);
    }
    let last = divs - 1;
    let pos = coord.max(f32x8::ZERO).min(f32x8::ONE) * f32x8::splat(usize_to_f32(last));
    let fl = pos.floor();
    let frac = (pos - fl).max(f32x8::ZERO).min(f32x8::ONE);
    let fl_a = fl.to_array();
    let mut i0 = [0_usize; SIMD_LANES];
    let mut i1 = [0_usize; SIMD_LANES];
    for lane in 0..SIMD_LANES {
        let a = (floor_non_negative_f32_to_u32(fl_a[lane]) as usize).min(last);
        i0[lane] = a;
        i1[lane] = (a + 1).min(last);
    }
    (i0, i1, frac)
}

impl DngProfileToneCurve {
    /// Evaluates the Fritsch-Carlson / PCHIP monotone cubic Hermite spline at `x`, with smooth
    /// `C^1` linear extrapolation above the top knot (`x > x_last`, typically `1.0`) for HDR
    /// scene-referred highlights.
    #[must_use]
    pub fn eval_scalar(&self, x: f32) -> f32 {
        let pts = self.points();
        let slopes = self.tangents();
        let count = pts.len();
        if count < 2 || !x.is_finite() {
            return 0.0;
        }
        let first = pts[0];
        if x <= first[0] {
            return first[1];
        }
        let last = pts[count - 1];
        if x >= last[0] {
            let top_slope = slopes[count - 1].max(0.0);
            return last[1] + top_slope * (x - last[0]);
        }
        let idx = pts
            .partition_point(|p| p[0] <= x)
            .saturating_sub(1)
            .min(count - 2);
        let p0 = pts[idx];
        let p1 = pts[idx + 1];
        let span = p1[0] - p0[0];
        let u = ((x - p0[0]) / span).clamp(0.0, 1.0);
        let u2 = u * u;
        let u3 = u2 * u;
        let h00 = HERMITE_C3 * u3 - HERMITE_C2 * u2 + 1.0;
        let h10 = u3 - HERMITE_H10_C2 * u2 + u;
        let h01 = -HERMITE_C3 * u3 + HERMITE_C2 * u2;
        let h11 = u3 - u2;
        h00 * p0[1] + h10 * span * slopes[idx] + h01 * p1[1] + h11 * span * slopes[idx + 1]
    }

    /// Evaluates `ProfileToneCurve` on an RGB triplet using the Adobe DNG 1.4/1.7 hue-preserving
    /// middle-channel interpolation rule (maps `min` and `max` through the curve and interpolates
    /// `mid` proportionally so hue remains invariant).
    #[must_use]
    pub fn apply_rgb_hue_preserving(&self, rgb: [f32; 3]) -> [f32; 3] {
        let [r, g, b] = rgb;
        let mut order = [0_usize, 1, 2];
        if rgb[order[0]] > rgb[order[1]] {
            order.swap(0, 1);
        }
        if rgb[order[1]] > rgb[order[2]] {
            order.swap(1, 2);
        }
        if rgb[order[0]] > rgb[order[1]] {
            order.swap(0, 1);
        }
        let lo = rgb[order[0]];
        let mid = rgb[order[1]];
        let hi = rgb[order[2]];
        let lo_out = self.eval_scalar(lo);
        let hi_out = self.eval_scalar(hi);
        let span = hi - lo;
        let mid_out = if span.abs() <= BLACK_EPSILON {
            lo_out
        } else {
            lo_out + (hi_out - lo_out) * ((mid - lo) / span)
        };
        let mut out = [r, g, b];
        out[order[0]] = lo_out;
        out[order[1]] = mid_out;
        out[order[2]] = hi_out;
        out
    }
}

fn for_each_simd_block_and_tail<FB, FT>(
    pixels: &mut [[f32; 3]],
    process_block: FB,
    process_tail: FT,
) where
    FB: Fn(&mut [[f32; 3]; SIMD_LANES]) + Sync,
    FT: Fn(&mut [f32; 3]),
{
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    let total = pixels.len();
    let (blocks, tail) = pixels.as_chunks_mut::<SIMD_LANES>();
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if total >= MIN_PARALLEL_PIXELS {
        blocks
            .par_chunks_mut(PARALLEL_BLOCK_CHUNK_SIZE)
            .for_each(|chunk| {
                for blk in chunk {
                    process_block(blk);
                }
            });
        for px in tail {
            process_tail(px);
        }
        return;
    }
    for blk in blocks {
        process_block(blk);
    }
    for px in tail {
        process_tail(px);
    }
}

/// Applies `map` in place across a `ProPhoto` linear RGB pixel slice using `wide::f32x8` SIMD
/// (+ Rayon on non-`wasm32` hosts when `prophoto_rgb.len() >= 4096`).
pub fn apply_hue_sat_map_prophoto_slice(map: &DngHueSatMap, prophoto_rgb: &mut [[f32; 3]]) {
    for_each_simd_block_and_tail(
        prophoto_rgb,
        |blk| {
            let out = map.apply_prophoto_rgb_f32x8(load_rgb_f32x8(blk));
            store_rgb_f32x8(blk, out);
        },
        |px| *px = map.apply_prophoto_rgb(*px),
    );
}

/// Applies `curve` in place across an RGB pixel slice using the DNG hue-preserving RGB tone curve
/// rule (Rayon-parallelized on non-`wasm32` hosts when `rgb.len() >= 4096`).
pub fn apply_profile_tone_curve_slice(curve: &DngProfileToneCurve, rgb: &mut [[f32; 3]]) {
    #[cfg(all(feature = "rayon", not(target_arch = "wasm32")))]
    if rgb.len() >= MIN_PARALLEL_PIXELS {
        rgb.par_iter_mut()
            .for_each(|px| *px = curve.apply_rgb_hue_preserving(*px));
        return;
    }
    for px in rgb {
        *px = curve.apply_rgb_hue_preserving(*px);
    }
}

/// Transforms a white-balanced linear camera RGB plane in place to `Linear Rec.2020 (D65)` while
/// applying DNG 1.4/1.7 `ProfileHueSatMap` (interpolated between illuminants 1 & 2) and
/// `ProfileLookTable` in `ProPhoto` D50 linear RGB around `BaselineExposure` (`wide::f32x8` SIMD +
/// Rayon).
///
/// When `tables.has_color_tables()` is `false`, applies `cal.cam_to_rec2020_d65 * baseline_exposure_gain`
/// directly as a strict identity passthrough.
pub fn apply_profile_tables_camera_to_rec2020_slice(
    tables: &DngProfileTables,
    cal: &DngColorCalibration,
    calib_input: &DngCalibrationInput,
    cam_rgb: &mut [[f32; 3]],
) {
    let ev_gain = if cal.baseline_exposure_gain.is_finite() && cal.baseline_exposure_gain > 0.0 {
        cal.baseline_exposure_gain
    } else {
        1.0
    };
    if !tables.has_color_tables() {
        let m: [[f32; 3]; 3] = std::array::from_fn(|r| {
            std::array::from_fn(|c| cal.cam_to_rec2020_d65[r][c] * ev_gain)
        });
        apply_mat3_slice(&m, cam_rgb);
        return;
    }

    let cam_to_prophoto = mat3_mul(&XYZ_D50_TO_RIMM, &cal.cam_to_xyz_d50);
    let weight_1 = DngProfileTables::hue_sat_map_weight_1(cal, calib_input);
    let hs_map = tables.resolve_hue_sat_map(weight_1);
    let look_map = tables.look_table.as_ref();
    let has_ev = (ev_gain - 1.0).abs() > EV_GAIN_EPSILON;
    let ev_v = f32x8::splat(ev_gain);

    for_each_simd_block_and_tail(
        cam_rgb,
        |blk| {
            let mut pp = mat3_f32x8(&cam_to_prophoto, load_rgb_f32x8(blk));
            if let Some(ref hs) = hs_map {
                pp = hs.apply_prophoto_rgb_f32x8(pp);
            }
            if has_ev {
                pp = [pp[0] * ev_v, pp[1] * ev_v, pp[2] * ev_v];
            }
            if let Some(look) = look_map {
                pp = look.apply_prophoto_rgb_f32x8(pp);
            }
            store_rgb_f32x8(blk, mat3_f32x8(&PROPHOTO_D50_TO_REC2020_D65, pp));
        },
        |px| {
            let mut pp = mat3_vec3(&cam_to_prophoto, *px);
            if let Some(ref hs) = hs_map {
                pp = hs.apply_prophoto_rgb(pp);
            }
            if has_ev {
                pp = [pp[0] * ev_gain, pp[1] * ev_gain, pp[2] * ev_gain];
            }
            if let Some(look) = look_map {
                pp = look.apply_prophoto_rgb(pp);
            }
            *px = mat3_vec3(&PROPHOTO_D50_TO_REC2020_D65, pp);
        },
    );
}

/// Applies DNG 1.4/1.7 `ProfileHueSatMap` and `ProfileLookTable` in place to an already-calibrated
/// `BaselineExposure`-scaled `Linear Rec.2020 (D65)` plane (e.g. `LinearRaw` DNGs), converting
/// `Rec.2020 D65 -> ProPhoto D50 -> tables -> Rec.2020 D65` (`wide::f32x8` SIMD + Rayon).
pub fn apply_profile_tables_rec2020_in_place(
    tables: &DngProfileTables,
    cal: &DngColorCalibration,
    calib_input: &DngCalibrationInput,
    rec2020_rgb: &mut [[f32; 3]],
) {
    if !tables.has_color_tables() {
        return;
    }
    let ev_gain = if cal.baseline_exposure_gain.is_finite()
        && cal.baseline_exposure_gain > MIN_EXPOSURE_GAIN
    {
        cal.baseline_exposure_gain
    } else {
        1.0
    };
    let inv_ev = 1.0 / ev_gain;
    let has_ev = (ev_gain - 1.0).abs() > EV_GAIN_EPSILON;
    let weight_1 = DngProfileTables::hue_sat_map_weight_1(cal, calib_input);
    let hs_map = tables.resolve_hue_sat_map(weight_1);
    let look_map = tables.look_table.as_ref();
    let ev_v = f32x8::splat(ev_gain);
    let inv_ev_v = f32x8::splat(inv_ev);

    for_each_simd_block_and_tail(
        rec2020_rgb,
        |blk| {
            let mut pp = mat3_f32x8(&REC2020_D65_TO_PROPHOTO_D50, load_rgb_f32x8(blk));
            if let Some(ref hs) = hs_map {
                if has_ev {
                    pp = [pp[0] * inv_ev_v, pp[1] * inv_ev_v, pp[2] * inv_ev_v];
                }
                pp = hs.apply_prophoto_rgb_f32x8(pp);
                if has_ev {
                    pp = [pp[0] * ev_v, pp[1] * ev_v, pp[2] * ev_v];
                }
            }
            if let Some(look) = look_map {
                pp = look.apply_prophoto_rgb_f32x8(pp);
            }
            store_rgb_f32x8(blk, mat3_f32x8(&PROPHOTO_D50_TO_REC2020_D65, pp));
        },
        |px| {
            let mut pp = mat3_vec3(&REC2020_D65_TO_PROPHOTO_D50, *px);
            if let Some(ref hs) = hs_map {
                if has_ev {
                    pp = [pp[0] * inv_ev, pp[1] * inv_ev, pp[2] * inv_ev];
                }
                pp = hs.apply_prophoto_rgb(pp);
                if has_ev {
                    pp = [pp[0] * ev_gain, pp[1] * ev_gain, pp[2] * ev_gain];
                }
            }
            if let Some(look) = look_map {
                pp = look.apply_prophoto_rgb(pp);
            }
            *px = mat3_vec3(&PROPHOTO_D50_TO_REC2020_D65, pp);
        },
    );
}

fn apply_mat3_slice(m: &[[f32; 3]; 3], pixels: &mut [[f32; 3]]) {
    for_each_simd_block_and_tail(
        pixels,
        |blk| {
            let out = mat3_f32x8(m, load_rgb_f32x8(blk));
            store_rgb_f32x8(blk, out);
        },
        |px| *px = mat3_vec3(m, *px),
    );
}
