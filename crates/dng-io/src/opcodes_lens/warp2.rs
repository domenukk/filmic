//! Adobe DNG 1.6.0.0 §7.4.14 `WarpRectilinear2` (`ID = 14`) 15-term radial polynomial,
//! tangential distortion, valid-radius bounds, reciprocal-radial mode, binary codec, and
//! `wide::f32x8` SIMD + `6×6` `Lanczos3` evaluator.

use wide::f32x8;

use super::{
    IDENTITY_EPS_F64, OPTICAL_CENTER_BYTES, RGB_WARP_PLANES,
    eval::{center_and_max_radius, for_each_row_mut, sample_lanczos3_rgb_f32, usize_f32},
    orientation_axis_ops, read_be_f64_array, transform_center,
};
use crate::{
    opcodes::{
        DNG_SPEC_1_6, OPCODE_HEADER_BYTES, OpcodeId, encode_opcode_header_with_version, f64_to_f32,
        read_be_u32, read_be_usize,
    },
    types::DngOrientation,
};

/// Number of radial polynomial coefficients (`kr0..=kr14`) per plane in `WarpRectilinear2`.
pub const WARP_RECTILINEAR2_RADIAL_TERMS: usize = 15;
const WARP2_TANGENTIAL_TERMS: usize = 2;
const WARP2_VALID_RADIUS_TERMS: usize = 2;
const WARP2_DOUBLES_PER_PLANE: usize =
    WARP_RECTILINEAR2_RADIAL_TERMS + WARP2_TANGENTIAL_TERMS + WARP2_VALID_RADIUS_TERMS;
const WARP2_BYTES_PER_PLANE: usize = WARP2_DOUBLES_PER_PLANE * 8;
const WARP2_RADIAL_COEFF_LIMIT: f64 = 64.0;
const WARP2_TANGENTIAL_COEFF_LIMIT: f64 = 16.0;
const WARP2_MAX_VALID_RADIUS_CEIL: f64 = 2.0;
const WARP2_MIN_POLY_DENOM: f64 = 1.0e-5;
const WARP2_MIN_POLY_DENOM_F32: f32 = 1.0e-5;
const WARP2_RECIPROCAL_FLAG_BYTES: usize = 4;
const SIMD_LANES: usize = 8;
const INSCRIBED_EDGE_SAMPLES: usize = 32;
const INSCRIBED_BISECTION_STEPS: usize = 18;
const INSCRIBED_SCALE_MIN: f64 = 0.5;
const INSCRIBED_SCALE_SAFETY: f64 = 0.999_5;
const MIN_RADIUS_RANGE_SPAN: f64 = 1.0e-9;

/// Per-plane parameters for Adobe DNG 1.6 `WarpRectilinear2` (`ID = 14`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DngWarpRectilinear2Plane {
    /// 15 radial polynomial coefficients `[kr0, kr1, ..., kr14]` evaluated as
    /// `f(r) = sum_{p=0}^{14} kr_p * r^p` on clamped normalized radius `r`.
    pub radial: [f64; WARP_RECTILINEAR2_RADIAL_TERMS],
    /// Tangential distortion coefficients `[kt0, kt1]`.
    pub tangential: [f64; WARP2_TANGENTIAL_TERMS],
    /// `[min_valid_radius, max_valid_radius]` clamping domain for `r` (default `[0.0, 1.0]`).
    pub valid_radius: [f64; WARP2_VALID_RADIUS_TERMS],
}

#[inline]
fn ordered_valid_radius_sq(valid_radius: [f64; WARP2_VALID_RADIUS_TERMS]) -> (f64, f64) {
    let r0 = if valid_radius[0].is_finite() {
        valid_radius[0].max(0.0)
    } else {
        0.0
    };
    let r1 = if valid_radius[1].is_finite() {
        valid_radius[1].max(0.0)
    } else {
        1.0
    };
    let (lo, hi) = if r0 <= r1 { (r0, r1) } else { (r1, r0) };
    (lo * lo, hi * hi)
}

impl DngWarpRectilinear2Plane {
    /// Identity plane (`kr0 = 1.0`, all higher terms `0.0`, valid radius `[0.0, 1.0]`).
    pub const IDENTITY: Self = Self {
        radial: [
            1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        ],
        tangential: [0.0, 0.0],
        valid_radius: [0.0, 1.0],
    };

    /// Returns `true` when this plane represents an identity transformation.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        (self.radial[0] - 1.0).abs() <= IDENTITY_EPS_F64
            && self.radial[1..].iter().all(|v| v.abs() <= IDENTITY_EPS_F64)
            && self.tangential.iter().all(|v| v.abs() <= IDENTITY_EPS_F64)
    }

    /// Evaluates the clamped radial ratio `f(r)` (or `1 / f(r)` when `reciprocal_radial` is set).
    #[inline]
    #[must_use]
    pub fn eval_radial_ratio(&self, r2: f64, reciprocal_radial: bool) -> f64 {
        let (lo_r2, hi_r2) = ordered_valid_radius_sq(self.valid_radius);
        let r2_clamped = if r2.is_finite() {
            r2.clamp(lo_r2, hi_r2)
        } else {
            lo_r2
        };
        let r = r2_clamped.sqrt();
        let mut poly = self.radial[WARP_RECTILINEAR2_RADIAL_TERMS - 1];
        for i in (0..WARP_RECTILINEAR2_RADIAL_TERMS - 1).rev() {
            poly = poly.mul_add(r, self.radial[i]);
        }
        if reciprocal_radial {
            if poly.abs() <= WARP2_MIN_POLY_DENOM {
                1.0
            } else {
                1.0 / poly
            }
        } else {
            poly
        }
    }

    fn is_valid(&self, reciprocal_radial: bool) -> bool {
        let [min_r, max_r] = self.valid_radius;
        if !(min_r.is_finite()
            && max_r.is_finite()
            && min_r >= 0.0
            && max_r <= WARP2_MAX_VALID_RADIUS_CEIL
            && max_r - min_r > MIN_RADIUS_RANGE_SPAN)
        {
            return false;
        }
        let ratio_lo = self.eval_radial_ratio(min_r * min_r, reciprocal_radial);
        let ratio_hi = self.eval_radial_ratio(max_r * max_r, reciprocal_radial);
        ratio_lo.is_finite() && ratio_hi.is_finite() && ratio_lo > 0.05 && ratio_hi > 0.05
    }
}

/// Adobe DNG 1.6.0.0 §7.4.14 `WarpRectilinear2` (`ID = 14`, 1 or 3 planes, 15-term radial +
/// tangential + valid radius bounds + reciprocal radial mode).
#[derive(Debug, Clone, PartialEq)]
pub struct DngWarpRectilinear2Opcode {
    /// Per-plane distortion parameters (`len == 1` or `3`).
    pub planes: Vec<DngWarpRectilinear2Plane>,
    /// Normalized optical center `(cx, cy)`.
    pub optical_center: (f64, f64),
    /// When `true`, radial ratio is `1.0 / f(r)` instead of `f(r)`.
    pub reciprocal_radial: bool,
}

impl DngWarpRectilinear2Opcode {
    /// Builds a single-plane achromatic DNG 1.6 `WarpRectilinear2` opcode.
    #[must_use]
    pub fn single_plane(
        plane: DngWarpRectilinear2Plane,
        optical_center: (f64, f64),
        reciprocal_radial: bool,
    ) -> Self {
        Self {
            planes: vec![plane],
            optical_center,
            reciprocal_radial,
        }
    }

    /// Returns `true` when every plane is effectively the identity transformation.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.planes
            .iter()
            .all(DngWarpRectilinear2Plane::is_identity)
    }

    /// Transforms tangential signs/axes and optical center for `orientation`.
    #[must_use]
    pub fn transformed_for_orientation(&self, orientation: DngOrientation) -> Self {
        let (fx, fy, sw) = orientation_axis_ops(orientation);
        let planes = self
            .planes
            .iter()
            .map(|p| {
                let [t0, t1] = p.tangential;
                let (st1, st0) = (if fx { -t1 } else { t1 }, if fy { -t0 } else { t0 });
                let (nt0, nt1) = if sw { (st1, st0) } else { (st0, st1) };
                DngWarpRectilinear2Plane {
                    radial: p.radial,
                    tangential: [nt0, nt1],
                    valid_radius: p.valid_radius,
                }
            })
            .collect();
        Self {
            planes,
            optical_center: transform_center(self.optical_center, orientation),
            reciprocal_radial: self.reciprocal_radial,
        }
    }

    /// Encodes a single DNG 1.6 `WarpRectilinear2` (`ID = 14`) opcode entry.
    #[must_use]
    pub fn encode_opcode_bytes(&self, flags: u32) -> Vec<u8> {
        let n = self.planes.len();
        let param_bytes =
            4 + n * WARP2_BYTES_PER_PLANE + OPTICAL_CENTER_BYTES + WARP2_RECIPROCAL_FLAG_BYTES;
        let mut out = Vec::with_capacity(OPCODE_HEADER_BYTES + param_bytes);
        encode_opcode_header_with_version(
            OpcodeId::WarpRectilinear2,
            DNG_SPEC_1_6,
            flags,
            param_bytes,
            &mut out,
        );
        out.extend_from_slice(&u32::try_from(n).unwrap_or(0).to_be_bytes());
        for plane in &self.planes {
            for &v in &plane.radial {
                out.extend_from_slice(&v.to_be_bytes());
            }
            for &v in &plane.tangential {
                out.extend_from_slice(&v.to_be_bytes());
            }
            for &v in &plane.valid_radius {
                out.extend_from_slice(&v.to_be_bytes());
            }
        }
        out.extend_from_slice(&self.optical_center.0.to_be_bytes());
        out.extend_from_slice(&self.optical_center.1.to_be_bytes());
        let recip_u32 = u32::from(self.reciprocal_radial);
        out.extend_from_slice(&recip_u32.to_be_bytes());
        out
    }

    /// Parses a big-endian DNG 1.6 `WarpRectilinear2` parameter block.
    #[must_use]
    pub fn parse(params: &[u8]) -> Option<Self> {
        let n = read_be_usize(params, 0).filter(|&v| matches!(v, 1 | RGB_WARP_PLANES))?;
        let center_off = 4_usize.checked_add(n.checked_mul(WARP2_BYTES_PER_PLANE)?)?;
        let recip_off = center_off.checked_add(OPTICAL_CENTER_BYTES)?;
        let expected_len = recip_off.checked_add(WARP2_RECIPROCAL_FLAG_BYTES)?;
        (params.len() == expected_len).then_some(())?;

        let reciprocal_radial = read_be_u32(params, recip_off)? != 0;
        let [cx, cy] = read_be_f64_array::<2>(params, center_off, 2.0)?;
        (cx >= -1.0 && cy >= -1.0).then_some(())?;

        let mut planes = Vec::with_capacity(n);
        for p in 0..n {
            let base = 4 + p * WARP2_BYTES_PER_PLANE;
            let radial = read_be_f64_array::<WARP_RECTILINEAR2_RADIAL_TERMS>(
                params,
                base,
                WARP2_RADIAL_COEFF_LIMIT,
            )?;
            let tan_off = base + WARP_RECTILINEAR2_RADIAL_TERMS * 8;
            let tangential = read_be_f64_array::<WARP2_TANGENTIAL_TERMS>(
                params,
                tan_off,
                WARP2_TANGENTIAL_COEFF_LIMIT,
            )?;
            let vr_off = tan_off + WARP2_TANGENTIAL_TERMS * 8;
            let valid_radius = read_be_f64_array::<WARP2_VALID_RADIUS_TERMS>(
                params,
                vr_off,
                WARP2_MAX_VALID_RADIUS_CEIL,
            )?;
            let plane = DngWarpRectilinear2Plane {
                radial,
                tangential,
                valid_radius,
            };
            plane.is_valid(reciprocal_radial).then_some(())?;
            planes.push(plane);
        }
        Some(Self {
            planes,
            optical_center: (cx, cy),
            reciprocal_radial,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct InlineWarpRect2 {
    num_planes: u8,
    reciprocal_radial: bool,
    planes: [DngWarpRectilinear2Plane; RGB_WARP_PLANES],
    optical_center: (f64, f64),
}

impl InlineWarpRect2 {
    pub(super) const EMPTY: Self = Self {
        num_planes: 0,
        reciprocal_radial: false,
        planes: [DngWarpRectilinear2Plane::IDENTITY; RGB_WARP_PLANES],
        optical_center: (0.5, 0.5),
    };

    pub(super) fn from_opcode(op: &DngWarpRectilinear2Opcode) -> Option<Self> {
        let mut planes = [DngWarpRectilinear2Plane::IDENTITY; RGB_WARP_PLANES];
        let num_planes = match op.planes.as_slice() {
            [p0] => {
                planes[0] = *p0;
                1_u8
            }
            [p0, p1, p2, ..] => {
                planes = [*p0, *p1, *p2];
                3_u8
            }
            _ => return None,
        };
        Some(Self {
            num_planes,
            reciprocal_radial: op.reciprocal_radial,
            planes,
            optical_center: op.optical_center,
        })
    }

    pub(super) fn to_opcode(self) -> DngWarpRectilinear2Opcode {
        DngWarpRectilinear2Opcode {
            planes: self.planes[..usize::from(self.num_planes)].to_vec(),
            optical_center: self.optical_center,
            reciprocal_radial: self.reciprocal_radial,
        }
    }
}

/// Evaluates the exact Adobe DNG 1.6 §7.4.14 `WarpRectilinear2` inverse coordinate map at
/// destination pixel-edge coordinate `(px, py)` (in `[0, width] × [0, height]`), returning
/// continuous source pixel-edge coordinates `(x_src, y_src)`.
#[must_use]
pub fn eval_warp_rectilinear2_source_coord(
    (px, py): (f64, f64),
    (width, height): (usize, usize),
    optical_center: (f64, f64),
    plane: &DngWarpRectilinear2Plane,
    reciprocal_radial: bool,
) -> (f64, f64) {
    let wf = f64::from(u32::try_from(width).unwrap_or(u32::MAX));
    let hf = f64::from(u32::try_from(height).unwrap_or(u32::MAX));
    let (xc, yc) = (optical_center.0 * wf, optical_center.1 * hf);
    let m = xc
        .abs()
        .max((wf - xc).abs())
        .hypot(yc.abs().max((hf - yc).abs()))
        .max(1.0);
    eval_warp2_scalar_f64((px, py), (xc, yc, m), 1.0, plane, reciprocal_radial)
}

#[inline]
fn eval_warp2_scalar_f64(
    (x, y): (f64, f64),
    (xc, yc, m): (f64, f64, f64),
    scale: f64,
    plane: &DngWarpRectilinear2Plane,
    reciprocal_radial: bool,
) -> (f64, f64) {
    let dx = (x - xc) * (scale / m);
    let dy = (y - yc) * (scale / m);
    let dx2 = dx * dx;
    let dy2 = dy * dy;
    let r2 = dx2 + dy2;
    let f_rad = plane.eval_radial_ratio(r2, reciprocal_radial);
    let [kt0, kt1] = plane.tangential;
    let two_xy = 2.0 * dx * dy;
    let hw = f_rad * dx + kt0 * two_xy + kt1 * (r2 + 2.0 * dx2);
    let vw = f_rad * dy + kt1 * two_xy + kt0 * (r2 + 2.0 * dy2);
    (xc + m * hw, yc + m * vw)
}

fn compute_warp2_inscribed_scale(
    op: &DngWarpRectilinear2Opcode,
    width: usize,
    height: usize,
) -> f32 {
    if width < 4 || height < 4 || op.planes.is_empty() {
        return 1.0;
    }
    let wf = f64::from(u32::try_from(width).unwrap_or(u32::MAX));
    let hf = f64::from(u32::try_from(height).unwrap_or(u32::MAX));
    let (xc, yc) = (op.optical_center.0 * wf, op.optical_center.1 * hf);
    let m = xc
        .abs()
        .max((wf - xc).abs())
        .hypot(yc.abs().max((hf - yc).abs()))
        .max(1.0);
    let (lo_x, hi_x, lo_y, hi_y) = (0.5_f64, wf - 0.5, 0.5_f64, hf - 0.5);
    let denom = f64::from(u32::try_from(INSCRIBED_EDGE_SAMPLES).unwrap_or(1));
    let all_inside = |scale: f64| -> bool {
        for plane in &op.planes {
            for i in 0..=INSCRIBED_EDGE_SAMPLES {
                let t = f64::from(u32::try_from(i).unwrap_or(0)) / denom;
                let tx = lo_x + t * (hi_x - lo_x);
                let ty = lo_y + t * (hi_y - lo_y);
                for (px, py) in [(tx, lo_y), (tx, hi_y), (lo_x, ty), (hi_x, ty)] {
                    let (sx, sy) = eval_warp2_scalar_f64(
                        (px, py),
                        (xc, yc, m),
                        scale,
                        plane,
                        op.reciprocal_radial,
                    );
                    if !sx.is_finite()
                        || !sy.is_finite()
                        || sx < lo_x
                        || sx > hi_x
                        || sy < lo_y
                        || sy > hi_y
                    {
                        return false;
                    }
                }
            }
        }
        true
    };
    if all_inside(1.0) {
        return 1.0;
    }
    let (mut lo, mut hi) = (INSCRIBED_SCALE_MIN, 1.0_f64);
    if !all_inside(lo) {
        return f64_to_f32(lo);
    }
    for _ in 0..INSCRIBED_BISECTION_STEPS {
        let mid = f64::midpoint(lo, hi);
        if all_inside(mid) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    f64_to_f32((lo * INSCRIBED_SCALE_SAFETY).clamp(INSCRIBED_SCALE_MIN, 1.0))
}

fn eval_warp2_f32x8(
    x_v: f32x8,
    y_s: f32,
    (xc, yc, m): (f32, f32, f32),
    scale: f32,
    plane: &DngWarpRectilinear2Plane,
    reciprocal_radial: bool,
) -> ([f32; SIMD_LANES], [f32; SIMD_LANES]) {
    let inv_m = scale / m;
    let dx = (x_v - f32x8::splat(xc)) * f32x8::splat(inv_m);
    let dy = f32x8::splat((y_s - yc) * inv_m);
    let (dx2, dy2) = (dx * dx, dy * dy);
    let r2 = dx2 + dy2;
    let (lo_r2, hi_r2) = ordered_valid_radius_sq(plane.valid_radius);
    let r2_clamped = r2
        .max(f32x8::splat(f64_to_f32(lo_r2)))
        .min(f32x8::splat(f64_to_f32(hi_r2)));
    let r = r2_clamped.sqrt();

    let mut poly = f32x8::splat(f64_to_f32(plane.radial[WARP_RECTILINEAR2_RADIAL_TERMS - 1]));
    for i in (0..WARP_RECTILINEAR2_RADIAL_TERMS - 1).rev() {
        poly = poly.mul_add(r, f32x8::splat(f64_to_f32(plane.radial[i])));
    }
    let f_rad = if reciprocal_radial {
        let safe_mask = poly.abs().simd_gt(f32x8::splat(WARP2_MIN_POLY_DENOM_F32));
        let safe_poly = safe_mask.select(poly, f32x8::ONE);
        safe_mask.select(f32x8::ONE / safe_poly, f32x8::ONE)
    } else {
        poly
    };
    let kt0 = f32x8::splat(f64_to_f32(plane.tangential[0]));
    let kt1 = f32x8::splat(f64_to_f32(plane.tangential[1]));
    let two_xy = (dx + dx) * dy;
    let hw = f_rad * dx + kt0 * two_xy + kt1 * (r2 + dx2 + dx2);
    let vw = f_rad * dy + kt1 * two_xy + kt0 * (r2 + dy2 + dy2);
    let (mv, half) = (f32x8::splat(m), f32x8::splat(0.5));
    (
        (f32x8::splat(xc) + mv * hw - half).to_array(),
        (f32x8::splat(yc) + mv * vw - half).to_array(),
    )
}

/// Applies DNG 1.6 `WarpRectilinear2` (`ID = 14`) onto a 3-channel linear RGB image via
/// `wide::f32x8` SIMD + `6×6` `Lanczos3` + Rayon.
pub fn apply_warp_rectilinear2_rgb_f32_simd(
    opcodes: &[DngWarpRectilinear2Opcode],
    width: usize,
    height: usize,
    rgb_plane: &mut [[f32; 3]],
) {
    let total = width.saturating_mul(height);
    if opcodes.is_empty() || width == 0 || height == 0 || rgb_plane.len() < total {
        return;
    }
    let lanes = f32x8::from([0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5]);
    for op in opcodes {
        if op.is_identity() || op.planes.is_empty() {
            continue;
        }
        let src = rgb_plane[..total].to_vec();
        let geom = center_and_max_radius(op.optical_center, width, height);
        let inscribed_scale = compute_warp2_inscribed_scale(op, width, height);
        let eval_span = |xv: f32x8, ys: f32, dst: &mut [[f32; 3]]| {
            if op.planes.len() < RGB_WARP_PLANES {
                let (fx, fy) = eval_warp2_f32x8(
                    xv,
                    ys,
                    geom,
                    inscribed_scale,
                    &op.planes[0],
                    op.reciprocal_radial,
                );
                for (lane, out) in dst.iter_mut().enumerate() {
                    *out = sample_lanczos3_rgb_f32(&src, (width, height), fx[lane], fy[lane]);
                }
            } else {
                for ch in 0..RGB_WARP_PLANES {
                    let (fx, fy) = eval_warp2_f32x8(
                        xv,
                        ys,
                        geom,
                        inscribed_scale,
                        &op.planes[ch],
                        op.reciprocal_radial,
                    );
                    for (lane, out) in dst.iter_mut().enumerate() {
                        out[ch] =
                            sample_lanczos3_rgb_f32(&src, (width, height), fx[lane], fy[lane])[ch];
                    }
                }
            }
        };
        for_each_row_mut(&mut rgb_plane[..total], width, |(row, dst_row)| {
            let ys = usize_f32(row) + 0.5;
            let (chunks, rem) = dst_row.as_chunks_mut::<SIMD_LANES>();
            for (ci, blk) in chunks.iter_mut().enumerate() {
                eval_span(f32x8::splat(usize_f32(ci * SIMD_LANES)) + lanes, ys, blk);
            }
            if !rem.is_empty() {
                eval_span(
                    f32x8::splat(usize_f32(chunks.len() * SIMD_LANES)) + lanes,
                    ys,
                    rem,
                );
            }
        });
    }
}
