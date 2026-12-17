//! Pre-demosaic Green-anchored radial cubic lateral chromatic aberration estimation and
//! `wide::f32x8` SIMD + Rayon same-color CFA warping for both `2×2` Bayer and `6×6` X-Trans.

mod bayer;
mod xtrans;

#[cfg(feature = "gpu")]
use gpu_compute::layout::ShaderType;

use crate::constants::{CHROMATIC_ABERRATION_MAX, f64_to_f32, pack_cfa_quad_colors, usize_to_f32};
pub use bayer::{
    apply_auto_ca_cfa_f32_simd, apply_auto_ca_cfa_roi_f32_simd, estimate_or_reuse_auto_ca_for_roi,
    estimate_raw_lateral_ca_polynomial, estimate_scaled_auto_ca_polynomial,
};
use dng_io::{BayerCfa, XTransCfaPattern};
pub use xtrans::{
    apply_xtrans_auto_ca_cfa_f32_simd, estimate_scaled_xtrans_auto_ca_polynomial,
    estimate_xtrans_auto_ca_polynomial,
};

pub(super) const SIMD_LANES: usize = 8;
pub(super) const MIN_CFA_DIM: usize = 16;
pub(super) const CLIP_CEILING: f32 = 0.90;
pub(super) const DARK_NOISE_FLOOR: f32 = 0.02;
pub(super) const MAX_CA_SHIFT_PX: f32 = 6.0;
pub(super) const NEGLIGIBLE_SHIFT_PX: f32 = 0.03;
pub(super) const MIN_RADIUS_FRAC: f32 = 0.14;
pub(super) const MIN_RADIAL_GRAD: f32 = 0.015;
pub(super) const MIN_RADIAL_COS: f32 = 0.45;
pub(super) const MIN_PATCH_STD: f32 = 0.012;
pub(super) const MIN_ZNCC: f32 = 0.88;
pub(super) const MIN_VALID_OBS: usize = 8;
pub(super) const PATCH_RAD: isize = 2;
pub(super) const PATCH_SIDE: f32 = 5.0;
pub(super) const PATCH_LEN: usize = 25;
pub(super) const PATCH_INV_LEN: f32 = 1.0 / 25.0;
pub(super) const COARSE_STEPS: usize = 25;
pub(super) const COARSE_CENTER_IDX: usize = COARSE_STEPS / 2;
pub(super) const COARSE_STEP_PX: f32 = 0.5;
pub(super) const GN_ITERS: usize = 3;
pub(super) const GN_FD_EPS: f32 = 0.10;
pub(super) const GN_STEP_CLAMP: f32 = 0.5;
pub(super) const IRLS_ITERS: usize = 5;
pub(super) const HUBER_DELTA: f32 = 0.25;
pub(super) const RIDGE_LAMBDA: f64 = 2.0e-2;
pub(super) const ESTIMATION_GRID_DIVISOR: usize = 48;
pub(super) const STRENGTH_MAX_SCALE: f32 = 2.0;
pub(super) const PEAK_EVAL_STEPS: u8 = 16;
pub(super) const PEAK_EVAL_INV_STEPS_F32: f32 = 1.0 / 16.0;
pub(super) const PEAK_EVAL_STEPS_F64: f64 = 16.0;
pub(super) const CURVATURE_EPS: f32 = 1.0e-5;
/// Minimum negative second difference `ZNCC(-0.5) - 2*ZNCC(0) + ZNCC(+0.5)` required for an
/// edge observation to be identifiable (rejects flat ZNCC = 1.0 plateaus on pure linear ramps
/// while preserving smooth low-frequency lens CA edges).
pub(super) const MIN_ZNCC_PEAK_CURVATURE: f32 = 5.0e-5;
pub(super) const DIST_EPS: f32 = 1.0e-6;
pub(super) const RIDGE_FLOOR: f64 = 1.0e-8;
pub(super) const DET_MIN_F64: f64 = 1.0e-18;

/// Normalizes a dial value in `[0.0, CHROMATIC_ABERRATION_MAX]` onto `[0.0, 1.0]` lateral CA strength.
#[inline]
#[must_use]
pub fn normalize_auto_ca_strength(chromatic_aberration_amount: f32) -> f32 {
    if !chromatic_aberration_amount.is_finite() || chromatic_aberration_amount <= 0.0 {
        0.0
    } else {
        (chromatic_aberration_amount / CHROMATIC_ABERRATION_MAX).clamp(0.0, 1.0)
    }
}

const AUTO_CA_MODE_BAYER: u32 = 0;
const AUTO_CA_MODE_XTRANS: u32 = 1;

/// 64-byte uniform buffer matching `struct AutoCaUniforms` in `auto_ca.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "gpu", derive(bytemuck::Pod, bytemuck::Zeroable, ShaderType))]
pub struct AutoCaUniforms {
    /// `[width, height, packed_bayer_cfa, mode (0=Bayer, 1=XTrans)]`.
    pub dims_and_cfa: [u32; 4],
    /// `[red_c1, red_c2, blue_c1, blue_c2]`.
    pub poly_coeffs: [f32; 4],
    /// `[tile_x, tile_y, full_w, full_h]`.
    pub tile_origin_and_full_dims: [u32; 4],
    /// Packed `6×6` X-Trans CFA pattern `[w0, w1, w2, 0]` (zeroed in Bayer mode).
    pub xtrans_cfa: [u32; 4],
}

/// Radial cubic lateral CA polynomial (`Delta(r^2) = c1 * r^2 + c2 * r^4`) relative to Green.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LateralCaPolynomial {
    /// Red-vs-Green `[c_r1, c_r2]`.
    pub red_c1_c2: [f32; 2],
    /// Blue-vs-Green `[c_b1, c_b2]`.
    pub blue_c1_c2: [f32; 2],
}

impl LateralCaPolynomial {
    /// Exact identity polynomial (`0.0 px` displacement).
    pub const IDENTITY: Self = Self {
        red_c1_c2: [0.0, 0.0],
        blue_c1_c2: [0.0, 0.0],
    };

    /// Scales Red and Blue coefficients by `strength` (clamped to `[0.0, 2.0]`).
    #[must_use]
    pub fn scaled(self, strength: f32) -> Self {
        let s = if strength.is_finite() {
            strength.clamp(0.0, STRENGTH_MAX_SCALE)
        } else {
            0.0
        };
        Self {
            red_c1_c2: [self.red_c1_c2[0] * s, self.red_c1_c2[1] * s],
            blue_c1_c2: [self.blue_c1_c2[0] * s, self.blue_c1_c2[1] * s],
        }
    }

    /// Evaluates the maximum radial pixel displacement across `r in [0, 1]` on `(width, height)`.
    #[must_use]
    pub fn max_shift_px(&self, width: usize, height: usize) -> f32 {
        let r_max = (0.5 * usize_to_f32(width) - 0.5)
            .hypot(0.5 * usize_to_f32(height) - 0.5)
            .max(1.0);
        let mut peak = 0.0_f32;
        for step in 1..=PEAK_EVAL_STEPS {
            let r = f32::from(step) * PEAK_EVAL_INV_STEPS_F32;
            let r2 = r * r;
            let dr = (r_max * r * (self.red_c1_c2[0] * r2 + self.red_c1_c2[1] * r2 * r2)).abs();
            let db = (r_max * r * (self.blue_c1_c2[0] * r2 + self.blue_c1_c2[1] * r2 * r2)).abs();
            peak = peak.max(dr).max(db);
        }
        peak
    }

    /// Returns `true` when [`Self::max_shift_px`] is `< 0.03 px`.
    #[must_use]
    pub fn is_negligible(&self, width: usize, height: usize) -> bool {
        self.max_shift_px(width, height) < NEGLIGIBLE_SHIFT_PX
    }

    /// Packs full-frame [`AutoCaUniforms`].
    #[must_use]
    pub const fn to_gpu_uniforms(&self, width: u32, height: u32, cfa: BayerCfa) -> AutoCaUniforms {
        self.to_tiled_gpu_uniforms((width, height), (0, 0), (width, height), cfa)
    }

    /// Packs tile-aware Bayer [`AutoCaUniforms`] anchored to `(full_w, full_h)`.
    #[must_use]
    pub const fn to_tiled_gpu_uniforms(
        &self,
        (tile_w, tile_h): (u32, u32),
        (tile_x, tile_y): (u32, u32),
        (full_w, full_h): (u32, u32),
        cfa: BayerCfa,
    ) -> AutoCaUniforms {
        AutoCaUniforms {
            dims_and_cfa: [
                tile_w,
                tile_h,
                pack_cfa_quad_colors(cfa),
                AUTO_CA_MODE_BAYER,
            ],
            poly_coeffs: [
                self.red_c1_c2[0],
                self.red_c1_c2[1],
                self.blue_c1_c2[0],
                self.blue_c1_c2[1],
            ],
            tile_origin_and_full_dims: [tile_x, tile_y, full_w, full_h],
            xtrans_cfa: [0, 0, 0, 0],
        }
    }

    /// Packs full-frame `6×6` Fujifilm X-Trans [`AutoCaUniforms`] matching `auto_ca.tmpl.wgsl`.
    #[must_use]
    pub const fn to_xtrans_gpu_uniforms(
        &self,
        width: u32,
        height: u32,
        cfa: XTransCfaPattern,
    ) -> AutoCaUniforms {
        self.to_xtrans_tiled_gpu_uniforms((width, height), (0, 0), (width, height), cfa)
    }

    /// Packs tile-aware `6×6` Fujifilm X-Trans [`AutoCaUniforms`] anchored to `(full_w, full_h)`
    /// (`cfa` must already be phase-shifted to `(tile_x, tile_y)` when tiling).
    #[must_use]
    pub const fn to_xtrans_tiled_gpu_uniforms(
        &self,
        (tile_w, tile_h): (u32, u32),
        (tile_x, tile_y): (u32, u32),
        (full_w, full_h): (u32, u32),
        cfa: XTransCfaPattern,
    ) -> AutoCaUniforms {
        let [w0, w1, w2] = cfa.pack_u32_words();
        AutoCaUniforms {
            dims_and_cfa: [tile_w, tile_h, 0, AUTO_CA_MODE_XTRANS],
            poly_coeffs: [
                self.red_c1_c2[0],
                self.red_c1_c2[1],
                self.blue_c1_c2[0],
                self.blue_c1_c2[1],
            ],
            tile_origin_and_full_dims: [tile_x, tile_y, full_w, full_h],
            xtrans_cfa: [w0, w1, w2, 0],
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct EdgeObs {
    pub(super) r_norm: f32,
    pub(super) shift_px: f32,
    pub(super) weight: f32,
}

pub(super) fn norm_patch(patch: &[f32; PATCH_LEN]) -> Option<[f32; PATCH_LEN]> {
    let mean = patch.iter().sum::<f32>() * PATCH_INV_LEN;
    let mut sq = 0.0_f32;
    let centered = patch.map(|v| {
        let d = v - mean;
        sq += d * d;
        d
    });
    let norm = sq.sqrt();
    (norm >= MIN_PATCH_STD * PATCH_SIDE).then(|| centered.map(|d| d / norm))
}

pub(super) fn refine_radial_shift<F: Fn(f32) -> Option<[f32; PATCH_LEN]>>(
    g_norm: &[f32; PATCH_LEN],
    r_norm: f32,
    grad_r: f32,
    sample_shifted: F,
) -> Option<EdgeObs> {
    let (mut scores, mut best_i, mut best_z) =
        ([-1.0_f32; COARSE_STEPS], COARSE_CENTER_IDX, -1.0_f32);
    for (i, slot) in scores.iter_mut().enumerate() {
        let s = -MAX_CA_SHIFT_PX + usize_to_f32(i) * COARSE_STEP_PX;
        if let Some(cn) = sample_shifted(s) {
            let z: f32 = g_norm.iter().zip(&cn).map(|(a, b)| a * b).sum();
            *slot = z;
            if z > best_z {
                best_z = z;
                best_i = i;
            }
        }
    }
    (best_z >= MIN_ZNCC).then_some(())?;
    if best_i == 0 || best_i + 1 >= COARSE_STEPS {
        return None;
    }
    let (ym, y0, yp) = (scores[best_i - 1], scores[best_i], scores[best_i + 1]);
    if ym < 0.0 || yp < 0.0 {
        return None;
    }
    let den = ym - 2.0 * y0 + yp;
    if den >= -MIN_ZNCC_PEAK_CURVATURE {
        return None;
    }
    let mut s_est = -MAX_CA_SHIFT_PX + usize_to_f32(best_i) * COARSE_STEP_PX;
    if den < -CURVATURE_EPS {
        s_est += (0.5 * (ym - yp) / den).clamp(-GN_STEP_CLAMP, GN_STEP_CLAMP) * COARSE_STEP_PX;
    }
    let inv_2e = 0.5 / GN_FD_EPS;
    for _ in 0..GN_ITERS {
        let (Some(c0), Some(cp), Some(cm)) = (
            sample_shifted(s_est),
            sample_shifted(s_est + GN_FD_EPS),
            sample_shifted(s_est - GN_FD_EPS),
        ) else {
            break;
        };
        let (mut num, mut den) = (0.0_f32, 0.0_f32);
        for idx in 0..PATCH_LEN {
            let j = (cp[idx] - cm[idx]) * inv_2e;
            num += j * (g_norm[idx] - c0[idx]);
            den += j * j;
        }
        if den > DIST_EPS {
            s_est = (s_est + (num / den).clamp(-GN_STEP_CLAMP, GN_STEP_CLAMP))
                .clamp(-MAX_CA_SHIFT_PX, MAX_CA_SHIFT_PX);
        }
    }
    Some(EdgeObs {
        r_norm,
        shift_px: s_est,
        weight: grad_r * grad_r * best_z,
    })
}

pub(super) fn solve_cubic_irls(obs: &[EdgeObs], r_max: f32) -> [f32; 2] {
    if obs.len() < MIN_VALID_OBS {
        return [0.0, 0.0];
    }
    let (mut a1, mut a2) = (0.0_f64, 0.0_f64);
    for iter in 0..IRLS_ITERS {
        let (mut m00, mut m01, mut m11, mut b0, mut b1) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for o in obs {
            let r = f64::from(o.r_norm);
            let r2 = r * r;
            let (x0, x1, y) = (r2 * r, r2 * r2 * r, f64::from(o.shift_px));
            let mut w = f64::from(o.weight);
            if iter > 0 {
                let err = (y - (a1 * x0 + a2 * x1)).abs();
                if err > f64::from(HUBER_DELTA) {
                    w *= f64::from(HUBER_DELTA) / err;
                }
            }
            m00 += w * x0 * x0;
            m01 += w * x0 * x1;
            m11 += w * x1 * x1;
            b0 += w * x0 * y;
            b1 += w * x1 * y;
        }
        m11 += RIDGE_LAMBDA * m00.max(RIDGE_FLOOR);
        let det = m00 * m11 - m01 * m01;
        if det <= DET_MIN_F64 || !det.is_finite() {
            return [0.0, 0.0];
        }
        a1 = (m11 * b0 - m01 * b1) / det;
        a2 = (m00 * b1 - m01 * b0) / det;
    }
    let mut peak = 0.0_f64;
    for step in 1..=PEAK_EVAL_STEPS {
        let r = f64::from(step) / PEAK_EVAL_STEPS_F64;
        let r3 = r * r * r;
        peak = peak.max((a1 * r3 + a2 * r3 * r * r).abs());
    }
    let scale = if peak > f64::from(MAX_CA_SHIFT_PX) {
        f64::from(MAX_CA_SHIFT_PX) / peak
    } else {
        1.0
    } / f64::from(r_max.max(1.0));
    [f64_to_f32(a1 * scale), f64_to_f32(a2 * scale)]
}
