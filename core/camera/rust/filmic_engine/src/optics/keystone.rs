//! Invertible $3 \times 3$ horizon-leveling & perspective keystone homography
//! ([`HorizonKeystoneConfig`]) with `wide::f32x8` SIMD `6×6` `Lanczos3` (`a = 3`) export
//! and `4×4` `Mitchell-Netravali` (`B = 1/3, C = 1/3`) preview resampling.

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use wide::f32x8;

use crate::constants::RGB_CHANNELS;

const MIN_ASPECT_DIVISOR: f32 = 1.0e-4;
const PARAM_ACTIVE_EPS: f32 = 1.0e-6;
const HOMOGRAPHY_IDENTITY_EPS: f32 = 1.0e-6;
const HOMOGRAPHY_DET_MIN: f32 = 1.0e-10;
const HOMOGRAPHY_MIN_W: f32 = 1.0e-6;
const MAX_ROLL_DEG: f32 = 45.0;
const MAX_KEYSTONE_TILT_RAD: f32 = 0.45;
const VIRTUAL_FOCAL_LENGTH: f32 = 1.0;
const MIN_FRONTAL_DEPTH: f32 = 0.10;
const INSCRIBED_SAFETY_MARGIN: f32 = 0.999_995;
const UV_CENTER: f32 = 0.5;

const LANCZOS_A: f32 = 3.0;
const LANCZOS_INV_A: f32 = 1.0 / LANCZOS_A;
const LANCZOS_TAPS: usize = 6;
const LANCZOS_RADIUS: isize = 3;
const SINC_SMALL_X: f32 = 1.0e-5;
const WEIGHT_SUM_MIN: f32 = 1.0e-6;

const MITCHELL_TAPS: usize = 4;
const MITCHELL_INV_18: f32 = 1.0 / 18.0;
const SIMD_LANES: usize = 8;

/// Exact $3 \times 3$ identity homography matrix in normalized `[0, 1]` UV space.
pub const IDENTITY_HOMOGRAPHY_3X3: [[f32; 3]; 3] =
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Horizon leveling (`roll_deg`) and perspective keystone (`pitch_keystone`, `yaw_keystone`)
/// configuration mapping straightened output coordinates back to source UV coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct HorizonKeystoneConfig {
    /// Horizon roll rotation in degrees (`[-45.0, +45.0]`, `0.0` = level).
    pub roll_deg: f32,
    /// Vertical perspective keystone (`[-1.0, +1.0]`, `0.0` = none).
    pub pitch_keystone: f32,
    /// Horizontal perspective keystone (`[-1.0, +1.0]`, `0.0` = none).
    pub yaw_keystone: f32,
}

impl HorizonKeystoneConfig {
    /// Neutral identity configuration (`0°` roll, `0` pitch/yaw keystone).
    pub const IDENTITY: Self = Self {
        roll_deg: 0.0,
        pitch_keystone: 0.0,
        yaw_keystone: 0.0,
    };

    /// Returns `true` when all three geometric parameters are zero within `1e-6`.
    #[inline]
    #[must_use]
    pub fn is_identity(self) -> bool {
        (!self.roll_deg.is_finite()
            || !self.pitch_keystone.is_finite()
            || !self.yaw_keystone.is_finite())
            || (self.roll_deg.abs() <= PARAM_ACTIVE_EPS
                && self.pitch_keystone.abs() <= PARAM_ACTIVE_EPS
                && self.yaw_keystone.abs() <= PARAM_ACTIVE_EPS)
    }
}

/// Returns `true` when `h` equals [`IDENTITY_HOMOGRAPHY_3X3`] within `1e-6`.
#[inline]
#[must_use]
pub fn is_identity_homography(h: &[[f32; 3]; 3]) -> bool {
    (h[0][0] - 1.0).abs() <= HOMOGRAPHY_IDENTITY_EPS
        && h[0][1].abs() <= HOMOGRAPHY_IDENTITY_EPS
        && h[0][2].abs() <= HOMOGRAPHY_IDENTITY_EPS
        && h[1][0].abs() <= HOMOGRAPHY_IDENTITY_EPS
        && (h[1][1] - 1.0).abs() <= HOMOGRAPHY_IDENTITY_EPS
        && h[1][2].abs() <= HOMOGRAPHY_IDENTITY_EPS
        && h[2][0].abs() <= HOMOGRAPHY_IDENTITY_EPS
        && h[2][1].abs() <= HOMOGRAPHY_IDENTITY_EPS
        && (h[2][2] - 1.0).abs() <= HOMOGRAPHY_IDENTITY_EPS
}

/// Inverts a rank-3 $3 \times 3$ homography matrix, normalized so `inv[2][2] == 1.0` when non-zero.
#[must_use]
pub fn invert_homography_3x3(m: &[[f32; 3]; 3]) -> Option<[[f32; 3]; 3]> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = m[1][2] * m[2][0] - m[1][0] * m[2][2];
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if !det.is_finite() || det.abs() < HOMOGRAPHY_DET_MIN {
        return None;
    }
    let inv_det = 1.0 / det;
    let raw = [
        [
            c00 * inv_det,
            (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv_det,
            (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv_det,
        ],
        [
            c01 * inv_det,
            (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv_det,
            (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv_det,
        ],
        [
            c02 * inv_det,
            (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv_det,
            (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv_det,
        ],
    ];
    let norm = if raw[2][2].abs() > HOMOGRAPHY_MIN_W {
        1.0 / raw[2][2]
    } else {
        1.0
    };
    Some(std::array::from_fn(|r| {
        std::array::from_fn(|c| raw[r][c] * norm)
    }))
}

fn mat3_mul(a: &[[f32; 3]; 3], b: &[[f32; 3]; 3]) -> [[f32; 3]; 3] {
    std::array::from_fn(|r| {
        std::array::from_fn(|c| a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c])
    })
}

fn compute_inscribed_crop_scale(col1: [f32; 3], col2: [f32; 3], half_w: f32, half_h: f32) -> f32 {
    let mut s_max = 1.0_f32;
    for sx in [-1.0_f32, 1.0_f32] {
        for sy in [-1.0_f32, 1.0_f32] {
            let xc = sx * half_w;
            let yc = sy * half_h;
            let a = col1[0] * xc + col2[0] * yc;
            let b = col1[1] * xc + col2[1] * yc;
            let d = (col1[2] * xc + col2[2] * yc) / VIRTUAL_FOCAL_LENGTH;
            if d < 0.0 {
                s_max = s_max.min((1.0 - MIN_FRONTAL_DEPTH) / (-d));
            }
            let denom_x = a.abs() - half_w * d;
            if denom_x > HOMOGRAPHY_MIN_W {
                s_max = s_max.min(half_w / denom_x);
            }
            let denom_y = b.abs() - half_h * d;
            if denom_y > HOMOGRAPHY_MIN_W {
                s_max = s_max.min(half_h / denom_y);
            }
        }
    }
    (s_max * INSCRIBED_SAFETY_MARGIN).clamp(0.05, 1.0)
}

/// Builds the invertible $3 \times 3$ normalized-UV inverse homography `H^{-1}` mapping output
/// `[u, v, 1]` into source `[u_src, v_src, w_src]`.
///
/// Returns exact [`IDENTITY_HOMOGRAPHY_3X3`] when `cfg.is_identity()`, and scales the rectified
/// plane to the exact largest inscribed crop when `auto_crop == true` so corners never expose
/// out-of-frame black wedges.
#[must_use]
pub fn build_inverse_keystone_homography(
    cfg: HorizonKeystoneConfig,
    aspect_ratio: f32,
    auto_crop: bool,
) -> [[f32; 3]; 3] {
    if cfg.is_identity() || !aspect_ratio.is_finite() {
        return IDENTITY_HOMOGRAPHY_3X3;
    }
    let asp = aspect_ratio.max(MIN_ASPECT_DIVISOR);
    let rz = cfg.roll_deg.clamp(-MAX_ROLL_DEG, MAX_ROLL_DEG).to_radians();
    let rx = cfg.pitch_keystone.clamp(-1.0, 1.0) * MAX_KEYSTONE_TILT_RAD;
    let ry = cfg.yaw_keystone.clamp(-1.0, 1.0) * MAX_KEYSTONE_TILT_RAD;

    let (sz, cz) = rz.sin_cos();
    let (sx, cx) = rx.sin_cos();
    let (sy, cy) = ry.sin_cos();

    // First two columns of R = R_z(rz) * R_x(rx) * R_y(ry).
    let col1 = [cz * cy - sz * sx * sy, sz * cy + cz * sx * sy, -cx * sy];
    let col2 = [-sz * cx, cz * cx, sx];

    let scale = if auto_crop {
        compute_inscribed_crop_scale(col1, col2, UV_CENTER * asp, UV_CENTER)
    } else {
        1.0
    };

    let m_metric = [
        [scale * col1[0], scale * col2[0], 0.0],
        [scale * col1[1], scale * col2[1], 0.0],
        [
            scale * col1[2] / VIRTUAL_FOCAL_LENGTH,
            scale * col2[2] / VIRTUAL_FOCAL_LENGTH,
            1.0,
        ],
    ];
    let uv_to_metric = [
        [asp, 0.0, -UV_CENTER * asp],
        [0.0, 1.0, -UV_CENTER],
        [0.0, 0.0, 1.0],
    ];
    let metric_to_uv = [
        [1.0 / asp, 0.0, UV_CENTER],
        [0.0, 1.0, UV_CENTER],
        [0.0, 0.0, 1.0],
    ];
    let raw = mat3_mul(&metric_to_uv, &mat3_mul(&m_metric, &uv_to_metric));
    let inv_w = if raw[2][2].abs() > HOMOGRAPHY_MIN_W {
        1.0 / raw[2][2]
    } else {
        1.0
    };
    std::array::from_fn(|r| std::array::from_fn(|c| raw[r][c] * inv_w))
}

/// Maps normalized output coordinate `uv` (`[u, v]`) through `h_inv` (`[u', v', w'] -> [u'/w', v'/w']`).
#[inline]
#[must_use]
pub fn apply_homography_uv(uv: [f32; 2], h_inv: &[[f32; 3]; 3]) -> [f32; 2] {
    let wx = h_inv[0][0] * uv[0] + h_inv[0][1] * uv[1] + h_inv[0][2];
    let wy = h_inv[1][0] * uv[0] + h_inv[1][1] * uv[1] + h_inv[1][2];
    let wz = h_inv[2][0] * uv[0] + h_inv[2][1] * uv[1] + h_inv[2][2];
    let safe_wz = if wz >= 0.0 {
        wz.max(HOMOGRAPHY_MIN_W)
    } else {
        wz.min(-HOMOGRAPHY_MIN_W)
    };
    let inv_wz = 1.0 / safe_wz;
    [wx * inv_wz, wy * inv_wz]
}

/// Evaluates the 1D `Lanczos3` (`a = 3`) windowed-sinc kernel weight at offset `x` (`|x| < 3`).
#[inline]
#[must_use]
pub fn lanczos3_weight(x: f32) -> f32 {
    let ax = x.abs();
    if ax < SINC_SMALL_X {
        return 1.0;
    }
    if ax >= LANCZOS_A {
        return 0.0;
    }
    let px = std::f32::consts::PI * x;
    let px_a = px * LANCZOS_INV_A;
    (px.sin() * px_a.sin()) / (px * px_a)
}

/// Evaluates the 1D `Mitchell-Netravali` (`B = 1/3, C = 1/3`) cubic weight at offset `x` (`|x| < 2`).
#[inline]
#[must_use]
pub fn mitchell_netravali_weight(x: f32) -> f32 {
    let t = x.abs();
    if t < 1.0 {
        let t2 = t * t;
        (21.0 * t2 * t - 36.0 * t2 + 16.0) * MITCHELL_INV_18
    } else if t < 2.0 {
        let t2 = t * t;
        (-7.0 * t2 * t + 36.0 * t2 - 60.0 * t + 32.0) * MITCHELL_INV_18
    } else {
        0.0
    }
}

const LANCZOS_LUT_PHASES: usize = 1024;
const LANCZOS_LUT_ENTRIES: usize = LANCZOS_LUT_PHASES + 1;
const LANCZOS_LUT_SCALE: f32 = 1024.0;

static LANCZOS3_WEIGHT_LUT: std::sync::OnceLock<Box<[[f32; LANCZOS_TAPS]]>> =
    std::sync::OnceLock::new();

fn compute_lanczos3_weights_exact(frac_x: f32) -> [f32; LANCZOS_TAPS] {
    let offsets = f32x8::from([
        frac_x + 2.0,
        frac_x + 1.0,
        frac_x,
        frac_x - 1.0,
        frac_x - 2.0,
        frac_x - 3.0,
        LANCZOS_A,
        LANCZOS_A,
    ]);
    let ax = offsets.abs().to_array();
    let px = offsets * f32x8::splat(std::f32::consts::PI);
    let px_a = px * f32x8::splat(LANCZOS_INV_A);
    let raw = ((px.sin() * px_a.sin()) / (px * px_a).max(f32x8::splat(1.0e-12))).to_array();
    let mut weights = [0.0_f32; LANCZOS_TAPS];
    let mut sum = 0.0_f32;
    for k in 0..LANCZOS_TAPS {
        let w = if ax[k] < SINC_SMALL_X {
            1.0
        } else if ax[k] >= LANCZOS_A {
            0.0
        } else {
            raw[k]
        };
        weights[k] = w;
        sum += w;
    }
    let inv_sum = if sum.abs() > WEIGHT_SUM_MIN {
        1.0 / sum
    } else {
        0.0
    };
    weights.map(|w| w * inv_sum)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "1024 LUT phase index fits losslessly in f32"
)]
fn get_lanczos3_weight_lut() -> &'static [[f32; LANCZOS_TAPS]] {
    LANCZOS3_WEIGHT_LUT.get_or_init(|| {
        (0..LANCZOS_LUT_ENTRIES)
            .map(|phase| compute_lanczos3_weights_exact((phase as f32) / LANCZOS_LUT_SCALE))
            .collect::<Vec<_>>()
            .into_boxed_slice()
    })
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 1024.0] phase index converts cleanly to usize"
)]
fn lanczos3_weights_6_simd(frac_x: f32) -> [f32; LANCZOS_TAPS] {
    let lut = get_lanczos3_weight_lut();
    let idx = (frac_x.clamp(0.0, 1.0) * LANCZOS_LUT_SCALE + 0.5) as usize;
    lut[idx.min(LANCZOS_LUT_PHASES)]
}

#[inline]
fn mitchell_weights_4(frac_x: f32) -> [f32; MITCHELL_TAPS] {
    let raw = [
        mitchell_netravali_weight(frac_x + 1.0),
        mitchell_netravali_weight(frac_x),
        mitchell_netravali_weight(frac_x - 1.0),
        mitchell_netravali_weight(frac_x - 2.0),
    ];
    let sum = raw[0] + raw[1] + raw[2] + raw[3];
    let inv_sum = if sum.abs() > WEIGHT_SUM_MIN {
        1.0 / sum
    } else {
        0.0
    };
    raw.map(|w| w * inv_sum)
}

#[inline]
fn read_clamped_rgb(
    plane: &[[f32; RGB_CHANNELS]],
    (w, h): (usize, usize),
    x: isize,
    y: isize,
) -> [f32; RGB_CHANNELS] {
    let cx = x
        .clamp(0, w.saturating_sub(1).cast_signed())
        .cast_unsigned();
    let cy = y
        .clamp(0, h.saturating_sub(1).cast_signed())
        .cast_unsigned();
    plane[cy * w + cx]
}

/// Samples a `[[f32; 3]]` plane at continuous texel-center coordinates `(fx, fy)` using a
/// separable `6×6` `Lanczos3` (`a = 3`) kernel accelerated with `wide::f32x8` SIMD.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "floored f32 pixel coordinates fit in isize"
)]
pub fn sample_lanczos3_rgb_f32(
    plane: &[[f32; RGB_CHANNELS]],
    dims: (usize, usize),
    fx: f32,
    fy: f32,
) -> [f32; RGB_CHANNELS] {
    if dims.0 == 0
        || dims.1 == 0
        || plane.len() < dims.0 * dims.1
        || !fx.is_finite()
        || !fy.is_finite()
    {
        return [0.0; RGB_CHANNELS];
    }
    let bx = fx.floor();
    let by = fy.floor();
    let ix = bx as isize;
    let iy = by as isize;
    let wx = lanczos3_weights_6_simd(fx - bx);
    let wy = lanczos3_weights_6_simd(fy - by);
    let (w, h) = dims;

    // Fast branch-free interior path (~99.7% of all 12 MP / 50 MP sensor pixels).
    if ix >= 2
        && iy >= 2
        && let (x0, y0) = ((ix - 2).cast_unsigned(), (iy - 2).cast_unsigned())
        && x0 + LANCZOS_TAPS <= w
        && y0 + LANCZOS_TAPS <= h
    {
        let mut r_acc = 0.0_f32;
        let mut g_acc = 0.0_f32;
        let mut b_acc = 0.0_f32;
        for (ky, &wy_k) in wy.iter().enumerate() {
            let row = &plane[(y0 + ky) * w + x0..(y0 + ky) * w + x0 + LANCZOS_TAPS];
            let r_row = row[0][0] * wx[0]
                + row[1][0] * wx[1]
                + row[2][0] * wx[2]
                + row[3][0] * wx[3]
                + row[4][0] * wx[4]
                + row[5][0] * wx[5];
            let g_row = row[0][1] * wx[0]
                + row[1][1] * wx[1]
                + row[2][1] * wx[2]
                + row[3][1] * wx[3]
                + row[4][1] * wx[4]
                + row[5][1] * wx[5];
            let b_row = row[0][2] * wx[0]
                + row[1][2] * wx[1]
                + row[2][2] * wx[2]
                + row[3][2] * wx[3]
                + row[4][2] * wx[4]
                + row[5][2] * wx[5];
            r_acc = wy_k.mul_add(r_row, r_acc);
            g_acc = wy_k.mul_add(g_row, g_acc);
            b_acc = wy_k.mul_add(b_row, b_acc);
        }
        return [r_acc.max(0.0), g_acc.max(0.0), b_acc.max(0.0)];
    }

    let wx_v = f32x8::from([wx[0], wx[1], wx[2], wx[3], wx[4], wx[5], 0.0, 0.0]);
    let mut acc = [0.0_f32; RGB_CHANNELS];
    for (ky, &wy_k) in wy.iter().enumerate() {
        let sy = iy + ky.cast_signed() - (LANCZOS_RADIUS - 1);
        let p0 = read_clamped_rgb(plane, dims, ix - 2, sy);
        let p1 = read_clamped_rgb(plane, dims, ix - 1, sy);
        let p2 = read_clamped_rgb(plane, dims, ix, sy);
        let p3 = read_clamped_rgb(plane, dims, ix + 1, sy);
        let p4 = read_clamped_rgb(plane, dims, ix + 2, sy);
        let p5 = read_clamped_rgb(plane, dims, ix + 3, sy);
        for ch in 0..RGB_CHANNELS {
            let row_v = f32x8::from([p0[ch], p1[ch], p2[ch], p3[ch], p4[ch], p5[ch], 0.0, 0.0]);
            acc[ch] += wy_k * (row_v * wx_v).reduce_add();
        }
    }
    acc.map(|v| v.max(0.0))
}

/// Samples a `[[f32; 3]]` plane at continuous texel-center coordinates `(fx, fy)` using a
/// separable `4×4` `Mitchell-Netravali` (`B = 1/3, C = 1/3`) cubic kernel.
#[inline]
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "floored f32 pixel coordinates fit in isize"
)]
pub fn sample_mitchell_rgb_f32(
    plane: &[[f32; RGB_CHANNELS]],
    dims: (usize, usize),
    fx: f32,
    fy: f32,
) -> [f32; RGB_CHANNELS] {
    if dims.0 == 0
        || dims.1 == 0
        || plane.len() < dims.0 * dims.1
        || !fx.is_finite()
        || !fy.is_finite()
    {
        return [0.0; RGB_CHANNELS];
    }
    let bx = fx.floor();
    let by = fy.floor();
    let ix = bx as isize;
    let iy = by as isize;
    let wx = mitchell_weights_4(fx - bx);
    let wy = mitchell_weights_4(fy - by);

    let mut acc = [0.0_f32; RGB_CHANNELS];
    for (ky, &wy_k) in wy.iter().enumerate() {
        let sy = iy + ky.cast_signed() - 1;
        let p0 = read_clamped_rgb(plane, dims, ix - 1, sy);
        let p1 = read_clamped_rgb(plane, dims, ix, sy);
        let p2 = read_clamped_rgb(plane, dims, ix + 1, sy);
        let p3 = read_clamped_rgb(plane, dims, ix + 2, sy);
        for ch in 0..RGB_CHANNELS {
            let row_sum = p0[ch] * wx[0] + p1[ch] * wx[1] + p2[ch] * wx[2] + p3[ch] * wx[3];
            acc[ch] += wy_k * row_sum;
        }
    }
    acc.map(|v| v.max(0.0))
}

#[expect(
    clippy::cast_precision_loss,
    reason = "bounded image dimensions (< 65536) fit losslessly in f32"
)]
fn resample_homography_plane_impl<F>(
    src: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    h_inv: &[[f32; 3]; 3],
    sampler: F,
) -> Vec<[f32; RGB_CHANNELS]>
where
    F: Fn(&[[f32; RGB_CHANNELS]], (usize, usize), f32, f32) -> [f32; RGB_CHANNELS] + Sync,
{
    let total = width.saturating_mul(height);
    if width == 0 || height == 0 || src.len() < total {
        return vec![[0.0; RGB_CHANNELS]; total];
    }
    if is_identity_homography(h_inv) {
        return src[..total].to_vec();
    }
    let wf = width as f32;
    let hf = height as f32;
    let inv_w = 1.0 / wf;
    let inv_h = 1.0 / hf;
    let lane_offsets = f32x8::from([0.5, 1.5, 2.5, 3.5, 4.5, 5.5, 6.5, 7.5]);
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; total];

    let eval_row = |(row, dst_row): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let v = ((row as f32) + UV_CENTER) * inv_h;
        let bias_u = f32x8::splat(h_inv[0][1] * v + h_inv[0][2]);
        let bias_v = f32x8::splat(h_inv[1][1] * v + h_inv[1][2]);
        let bias_w = f32x8::splat(h_inv[2][1] * v + h_inv[2][2]);
        let h00 = f32x8::splat(h_inv[0][0]);
        let h10 = f32x8::splat(h_inv[1][0]);
        let h20 = f32x8::splat(h_inv[2][0]);

        let (chunks, rem) = dst_row.as_chunks_mut::<SIMD_LANES>();
        for (chunk_idx, blk) in chunks.iter_mut().enumerate() {
            let x0 = (chunk_idx * SIMD_LANES) as f32;
            let u_v = (f32x8::splat(x0) + lane_offsets) * f32x8::splat(inv_w);
            let denom_w = (h20 * u_v + bias_w).to_array();
            let numer_u = (h00 * u_v + bias_u).to_array();
            let numer_v = (h10 * u_v + bias_v).to_array();
            for lane in 0..SIMD_LANES {
                let wz = denom_w[lane];
                let safe_wz = if wz >= 0.0 {
                    wz.max(HOMOGRAPHY_MIN_W)
                } else {
                    wz.min(-HOMOGRAPHY_MIN_W)
                };
                let u_s = numer_u[lane] / safe_wz;
                let v_s = numer_v[lane] / safe_wz;
                blk[lane] = sampler(
                    src,
                    (width, height),
                    u_s * wf - UV_CENTER,
                    v_s * hf - UV_CENTER,
                );
            }
        }
        let rem_start = chunks.len() * SIMD_LANES;
        for (idx, slot) in rem.iter_mut().enumerate() {
            let u = ((rem_start + idx) as f32 + UV_CENTER) * inv_w;
            let [u_s, v_s] = apply_homography_uv([u, v], h_inv);
            *slot = sampler(
                src,
                (width, height),
                u_s * wf - UV_CENTER,
                v_s * hf - UV_CENTER,
            );
        }
    };

    #[cfg(not(target_arch = "wasm32"))]
    if width.saturating_mul(height) >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS {
        out.par_chunks_exact_mut(width)
            .enumerate()
            .for_each(eval_row);
        return out;
    }
    out.chunks_exact_mut(width).enumerate().for_each(eval_row);

    out
}

/// Resamples a `[[f32; 3]]` image plane under inverse normalized-UV homography `h_inv` using
/// `wide::f32x8` SIMD `6×6` `Lanczos3` (`a = 3`) export interpolation.
#[must_use]
pub fn resample_homography_lanczos3_rgb_f32_simd(
    src: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    h_inv: &[[f32; 3]; 3],
) -> Vec<[f32; RGB_CHANNELS]> {
    resample_homography_plane_impl(src, width, height, h_inv, sample_lanczos3_rgb_f32)
}

/// Resamples a `[[f32; 3]]` image plane under inverse normalized-UV homography `h_inv` using
/// `wide::f32x8` SIMD `4×4` `Mitchell-Netravali` (`B = 1/3, C = 1/3`) preview interpolation.
#[must_use]
pub fn resample_homography_mitchell_rgb_f32_simd(
    src: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    h_inv: &[[f32; 3]; 3],
) -> Vec<[f32; RGB_CHANNELS]> {
    resample_homography_plane_impl(src, width, height, h_inv, sample_mitchell_rgb_f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_GRID_W: usize = 16;
    const TEST_GRID_H: usize = 12;
    const PHASE_SAMPLES: usize = 64;
    const PHASE_SCALE: f32 = 64.0;
    const MAX_LUT_WEIGHT_ERR: f32 = 2.0e-3;
    const WEIGHT_UNITY_EPS: f32 = 1.0e-5;
    const INTERIOR_PARITY_EPS: f32 = 1.0e-6;
    const INTERIOR_FX: f32 = 6.37;
    const INTERIOR_FY: f32 = 5.64;
    const INTERIOR_IX: isize = 6;
    const INTERIOR_IY: isize = 5;
    const GRAD_SCALE_X: f32 = 0.05;
    const GRAD_SCALE_Y: f32 = 0.07;
    const GRAD_BIAS_B: f32 = 0.15;

    #[test]
    #[expect(
        clippy::cast_precision_loss,
        reason = "small bounded test grid indices fit losslessly in f32"
    )]
    fn lanczos3_lut_preserves_unity_and_interior_gather_matches_clamped_reference() {
        for step in 0..=PHASE_SAMPLES {
            let frac = (step as f32) / PHASE_SCALE;
            let lut_w = lanczos3_weights_6_simd(frac);
            let exact_w = compute_lanczos3_weights_exact(frac);
            let sum: f32 = lut_w.iter().sum();
            assert!((sum - 1.0).abs() <= WEIGHT_UNITY_EPS);
            for (got, want) in lut_w.iter().zip(exact_w.iter()) {
                assert!((got - want).abs() <= MAX_LUT_WEIGHT_ERR);
            }
        }

        let mut plane = Vec::with_capacity(TEST_GRID_W * TEST_GRID_H);
        for row in 0..TEST_GRID_H {
            for col in 0..TEST_GRID_W {
                let r = (col as f32) * GRAD_SCALE_X;
                let g = (row as f32) * GRAD_SCALE_Y;
                let b = GRAD_BIAS_B + r * g;
                plane.push([r, g, b]);
            }
        }

        let interior =
            sample_lanczos3_rgb_f32(&plane, (TEST_GRID_W, TEST_GRID_H), INTERIOR_FX, INTERIOR_FY);
        let bx = INTERIOR_FX.floor();
        let by = INTERIOR_FY.floor();
        let (ix, iy) = (INTERIOR_IX, INTERIOR_IY);
        let wx = lanczos3_weights_6_simd(INTERIOR_FX - bx);
        let wy = lanczos3_weights_6_simd(INTERIOR_FY - by);
        let wx_v = f32x8::from([wx[0], wx[1], wx[2], wx[3], wx[4], wx[5], 0.0, 0.0]);
        let mut clamped_ref = [0.0_f32; RGB_CHANNELS];
        for (ky, &wy_k) in wy.iter().enumerate() {
            let sy = iy + ky.cast_signed() - (LANCZOS_RADIUS - 1);
            let taps = [
                read_clamped_rgb(&plane, (TEST_GRID_W, TEST_GRID_H), ix - 2, sy),
                read_clamped_rgb(&plane, (TEST_GRID_W, TEST_GRID_H), ix - 1, sy),
                read_clamped_rgb(&plane, (TEST_GRID_W, TEST_GRID_H), ix, sy),
                read_clamped_rgb(&plane, (TEST_GRID_W, TEST_GRID_H), ix + 1, sy),
                read_clamped_rgb(&plane, (TEST_GRID_W, TEST_GRID_H), ix + 2, sy),
                read_clamped_rgb(&plane, (TEST_GRID_W, TEST_GRID_H), ix + 3, sy),
            ];
            for ch in 0..RGB_CHANNELS {
                let row_v = f32x8::from([
                    taps[0][ch],
                    taps[1][ch],
                    taps[2][ch],
                    taps[3][ch],
                    taps[4][ch],
                    taps[5][ch],
                    0.0,
                    0.0,
                ]);
                clamped_ref[ch] += wy_k * (row_v * wx_v).reduce_add();
            }
        }
        for ch in 0..RGB_CHANNELS {
            assert!((interior[ch] - clamped_ref[ch].max(0.0)).abs() <= INTERIOR_PARITY_EPS);
        }
    }
}
