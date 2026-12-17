//! Physical Darkroom Chemistry: Kodak Development Inhibitor Releasing (`DIR`) Coupler interlayer
//! inhibition (both legacy `EdgeOnly` Mackie-line acutance and `FullDensityNeutralPreserving`
//! full-density blurred interlayer inhibition with 1D fold-safe `256`-entry inverse neutral warp
//! LUT `dirlut`), plus Beer-Lambert / Cineon `Negadoctor` color-negative scan inversion and
//! robust `wide::f32x8` SIMD film-border `Dmin` estimation.

pub mod neg_scan;

pub use neg_scan::{
    NegativeScanConfig, apply_negative_scan_inversion_block_simd,
    apply_negative_scan_inversion_plane_simd, apply_negative_scan_inversion_scalar_rgb,
    apply_negative_scan_stage_plane_simd, sample_negative_film_border_dmin_default_border_simd,
    sample_negative_film_border_dmin_simd,
};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::constants::{
    BLUR_MAX_SCALE, BLUR_MIN_SCALE, DIR_FULL_DENSITY_COUPLING, DIR_GAUSS_AXIAL_WEIGHT,
    DIR_GAUSS_CENTER_WEIGHT, DIR_GAUSS_CORNER_WEIGHT, DIR_MATRIX_ROW_SUM, DIR_MAX_DENSITY_DELTA,
    DIR_MAX_GAUGE_MM, DIR_MIN_GAUGE_MM, DIR_RADIUS_MAX_PX, DIR_RADIUS_MIN_PX,
    DIR_WARP_LUT_MAX_DENSITY, DIR_WARP_LUT_SIZE, FILM_GAUGE_FULL_FRAME_35_MM, RGB_CHANNELS,
};

pub(super) const SIMD_LANES: usize = 8;
pub(super) const DENSITY_MIN_TRANSMITTANCE: f32 = 1.0e-4;
pub(super) const INV_LN_10: f32 = std::f32::consts::LOG10_E;
pub(super) const LN_10: f32 = std::f32::consts::LN_10;
const DIR_DELTA_EPSILON: f32 = 1.0e-7;
const MAX_STRENGTH_CLAMP: f32 = 2.0;
pub(super) const ACTIVE_STRENGTH_EPS: f32 = 1.0e-6;
const UNIT_RADIUS_PX: f32 = 1.0;
const UNIT_RADIUS_EPS: f32 = 1.0e-6;
const DIRLUT_MIN_STEP_EPS: f32 = 1.0e-6;
const DIRLUT_ALPHA_EPS: f32 = 1.0e-7;
/// Quadratic high-exposure coupler boost coefficient (`0.22`, multiplying `D_bar^2`).
pub const DIR_HIGH_EXP_QUAD_COEFF: f32 = 0.22;
/// Positive / reversal slide film reference `D_max` (`2.80`) for silver-complement interimage drive.
pub const DIR_SLIDE_D_MAX: f32 = 2.80;
const DIR_NEWTON_STEPS: usize = 5;

/// Asymmetric C-41 / E-6 donor→receiver interlayer inhibition matrix with exact common row sum
/// `+0.150` across all 3 channels (matching [`DIR_MATRIX_ROW_SUM`]) so neutral grays and neutral
/// edges acquire zero color cast while modeling stronger Yellow→Green and Green→Red/Blue inhibition.
pub const DIR_ASYMMETRIC_MATRIX: [[f32; RGB_CHANNELS]; RGB_CHANNELS] = [
    [0.620, -0.360, -0.110],
    [-0.190, 0.620, -0.280],
    [-0.100, -0.370, 0.620],
];
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_ROWS: usize = 32;

/// Operating topology for C-41 / E-6 Development Inhibitor Releasing (`DIR`) couplers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DirCouplerMode {
    /// Edge-only Mackie-line interlayer inhibition (`D' = D + s * M_dir * (D - D_bar)`).
    /// Exact `0-ULP` identity on flat uniform patches (default for stock backwards compatibility).
    #[default]
    EdgeOnly = 0,
    /// Full-density blurred interlayer inhibition (`D_eff = (D - D_bar) + beta * max(D_bar, 0)`)
    /// paired with the 1D fold-safe inverse neutral warp LUT (`dirlut`) so neutral grays remain
    /// `< 1e-4` unchanged along the H&D curve while flat colored surfaces gain interlayer purity.
    FullDensityNeutralPreserving = 1,
    /// Asymmetric donor→receiver interlayer inhibition with a quadratic high-exposure coupler term
    /// (`beta * (D_bar + q * D_bar^2)`) delivering richer highlight color purity on overexposure
    /// while preserving exact neutral gray neutrality via `dirlut` / damped Newton inversion.
    AsymmetricHighExposure = 2,
    /// Positive / slide reversal interimage inhibition driven by first-developer silver complement
    /// (`max(D_slide_max - D_bar, 0)`) plus Mackie-line edge acutance, enriching luminous positive
    /// colors while keeping `D_max` blacks and neutral grays strictly locked.
    PositiveSlideComplement = 3,
}

impl DirCouplerMode {
    /// Canonical list of all four DIR coupler modes in selector order.
    pub const ALL: [Self; 4] = [
        Self::EdgeOnly,
        Self::FullDensityNeutralPreserving,
        Self::AsymmetricHighExposure,
        Self::PositiveSlideComplement,
    ];

    /// Reconstructs [`Self`] from its compact 2-bit shader uniform discriminant (`0..=3`).
    #[inline]
    #[must_use]
    pub const fn from_code(code: u32) -> Self {
        match code & 0x3 {
            1 => Self::FullDensityNeutralPreserving,
            2 => Self::AsymmetricHighExposure,
            3 => Self::PositiveSlideComplement,
            _ => Self::EdgeOnly,
        }
    }

    /// Returns the compact 2-bit shader uniform discriminant (`0..=3`).
    #[inline]
    #[must_use]
    pub const fn code(self) -> u32 {
        self as u32
    }

    /// Returns `true` when any full-density neutral-preserving DIR chemistry is active.
    #[inline]
    #[must_use]
    pub const fn is_full_density(self) -> bool {
        !matches!(self, Self::EdgeOnly)
    }

    /// Returns the `3×3` interlayer inhibition matrix for this coupler chemistry.
    #[inline]
    #[must_use]
    pub const fn matrix(self) -> &'static [[f32; RGB_CHANNELS]; RGB_CHANNELS] {
        match self {
            Self::EdgeOnly | Self::FullDensityNeutralPreserving => &DIR_COUPLER_MATRIX,
            Self::AsymmetricHighExposure | Self::PositiveSlideComplement => &DIR_ASYMMETRIC_MATRIX,
        }
    }
}

/// Exact damped-Newton inverse of `F_asym(d) = d + M * a * u / (M + a * u)` with `u = d + q * d^2`
/// for `y >= 0, a >= 0`, matching `invert_dir_high_exp_neutral_wgsl` to `< 1e-6`.
#[inline]
#[must_use]
pub fn invert_dir_high_exp_neutral_scalar(warped_y: f32, alpha: f32) -> f32 {
    if !warped_y.is_finite() || !alpha.is_finite() || warped_y <= 0.0 || alpha <= DIRLUT_ALPHA_EPS {
        return warped_y;
    }
    let cap = DIR_MAX_DENSITY_DELTA;
    let quad = DIR_HIGH_EXP_QUAD_COEFF;
    let mut density = invert_dir_neutral_density_closed_form_scalar(warped_y, alpha).max(0.0);
    for _ in 0..DIR_NEWTON_STEPS {
        let drive = density + quad * density * density;
        let scaled = alpha * drive;
        let denom = cap + scaled;
        let fwd = density + (cap * scaled) / denom;
        let drive_slope = 1.0 + 2.0 * quad * density;
        let fwd_slope = 1.0 + (alpha * cap * cap * drive_slope) / (denom * denom);
        density = (density - (fwd - warped_y) / fwd_slope.max(1.0)).max(0.0);
    }
    density
}

/// Exact inverse of `F_slide(d) = d - M * a * c / (M + a * c)` with `c = max(D_slide - d, 0)` for
/// `alpha >= 0`, matching `invert_dir_slide_neutral_wgsl` 1:1 (reduces to a single Citardauq root
/// via the exact change of variables `c = D_slide - d`!).
#[inline]
#[must_use]
pub fn invert_dir_slide_neutral_scalar(y: f32, alpha: f32) -> f32 {
    if !y.is_finite() || !alpha.is_finite() || alpha <= DIRLUT_ALPHA_EPS || y >= DIR_SLIDE_D_MAX {
        return y;
    }
    // Let `c = D_slide - d >= 0` and `w = D_slide - y > 0`. Then:
    // `F_slide(d) = y  <=>  c + M * alpha * c / (M + alpha * c) = w  <=>  c = F_linear^{-1}(w)`!
    let w = DIR_SLIDE_D_MAX - y;
    let c = invert_dir_neutral_density_closed_form_scalar(w, alpha);
    (DIR_SLIDE_D_MAX - c).max(0.0)
}

#[inline]
fn invert_dir_high_exp_neutral_simd(y: f32x8, alpha: f32) -> f32x8 {
    if !alpha.is_finite() || alpha <= DIRLUT_ALPHA_EPS {
        return y;
    }
    let m_v = f32x8::splat(DIR_MAX_DENSITY_DELTA);
    let m2_a = f32x8::splat(alpha * DIR_MAX_DENSITY_DELTA * DIR_MAX_DENSITY_DELTA);
    let a_v = f32x8::splat(alpha);
    let q_v = f32x8::splat(DIR_HIGH_EXP_QUAD_COEFF);
    let two_q = f32x8::splat(2.0 * DIR_HIGH_EXP_QUAD_COEFF);
    let mut d = invert_dir_neutral_density_closed_form_simd(y, alpha).max(f32x8::ZERO);
    for _ in 0..DIR_NEWTON_STEPS {
        let u = d + q_v * d * d;
        let au = a_v * u;
        let denom = m_v + au;
        let fwd = d + (m_v * au) / denom;
        let df_dd = f32x8::ONE + (m2_a * (f32x8::ONE + two_q * d)) / (denom * denom);
        d = (d - (fwd - y) / df_dd.max(f32x8::ONE)).max(f32x8::ZERO);
    }
    y.simd_gt(f32x8::ZERO).bitselect(d, y)
}

#[inline]
fn invert_dir_slide_neutral_simd(y: f32x8, alpha: f32) -> f32x8 {
    if !alpha.is_finite() || alpha <= DIRLUT_ALPHA_EPS {
        return y;
    }
    let dmax_v = f32x8::splat(DIR_SLIDE_D_MAX);
    let w = (dmax_v - y).max(f32x8::ZERO);
    let c = invert_dir_neutral_density_closed_form_simd(w, alpha);
    let solved = (dmax_v - c).max(f32x8::ZERO);
    y.simd_lt(dmax_v).bitselect(solved, y)
}

/// Deterministic `256`-entry 1D fold-safe inverse neutral warp LUT (`dirlut`) mapping warped
/// neutral optical densities `y in [0.0, max_density]` back to unwarped neutral H&D density `d`.
#[derive(Debug, Clone, PartialEq)]
pub struct DirNeutralWarpLut {
    /// Uniform output-density domain ceiling (`4.0` log10 decades by default).
    pub max_density: f32,
    /// Monotone inverse density samples `d_inv[i] = F^{-1}(i / (N - 1) * max_density)`.
    pub inverse_table: [f32; DIR_WARP_LUT_SIZE],
    /// Monotone Fritsch-Carlson PCHIP tangents per node (`dd/dy`) for $C^1$ evaluation.
    pub tangents: [f32; DIR_WARP_LUT_SIZE],
    /// Asymptotic neutral slope multiplier `alpha = s * beta * row_sum` for closed-form tail.
    pub neutral_alpha: f32,
}

/// Forward neutral density shift `F(d) = d + (M * alpha * d) / (M + |alpha * d|)` for `d >= 0`.
#[inline]
#[must_use]
pub fn dir_forward_neutral_density(d: f32, alpha: f32) -> f32 {
    if d <= 0.0 || alpha.abs() <= DIRLUT_ALPHA_EPS {
        return d;
    }
    let raw = alpha * d;
    let eff = (DIR_MAX_DENSITY_DELTA * raw) / (DIR_MAX_DENSITY_DELTA + raw.abs());
    d + eff
}

/// Exact numerically stable Citardauq inverse `F^{-1}(y)` of [`dir_forward_neutral_density`] for
/// `y >= 0, alpha >= 0`, matching `invert_dir_neutral_density_wgsl` 1:1.
#[inline]
#[must_use]
pub fn invert_dir_neutral_density_closed_form_scalar(y: f32, alpha: f32) -> f32 {
    if !y.is_finite() || !alpha.is_finite() || y <= 0.0 || alpha <= DIRLUT_ALPHA_EPS {
        return y;
    }
    let m = DIR_MAX_DENSITY_DELTA;
    let m_over_a = m / alpha;
    let u = y - m - m_over_a;
    let q = 2.0 * m_over_a.sqrt() * y.sqrt();
    let disc = u.hypot(q);
    if u <= 0.0 {
        (m_over_a * y) / (0.5 * (-u) + 0.5 * disc).max(DIRLUT_ALPHA_EPS)
    } else {
        0.5 * u + 0.5 * disc
    }
}

/// `wide::f32x8` SIMD exact Citardauq inverse `F^{-1}(y)` matching WGSL 1:1.
#[inline]
#[must_use]
pub fn invert_dir_neutral_density_closed_form_simd(y: f32x8, alpha: f32) -> f32x8 {
    if !alpha.is_finite() || alpha <= DIRLUT_ALPHA_EPS {
        return y;
    }
    let m = DIR_MAX_DENSITY_DELTA;
    let m_over_a = m / alpha;
    let m_over_a_v = f32x8::splat(m_over_a);
    let shift = f32x8::splat(m + m_over_a);
    let y_finite = y.abs().simd_lt(f32x8::splat(f32::INFINITY));
    let y_safe = y_finite.bitselect(y.max(f32x8::ZERO), f32x8::ZERO);
    let u = y_safe - shift;
    let q = f32x8::splat(2.0 * m_over_a.sqrt()) * y_safe.sqrt();
    let abs_u = u.abs();
    let hi = abs_u.max(q);
    let lo = abs_u.min(q);
    let ratio = lo / hi.max(f32x8::splat(f32::MIN_POSITIVE));
    let disc = hi * (f32x8::ONE + ratio * ratio).sqrt();
    let half = f32x8::splat(0.5);
    let eps = f32x8::splat(DIRLUT_ALPHA_EPS);
    let branch_le = (m_over_a_v * y_safe) / (half * (-u) + half * disc).max(eps);
    let branch_gt = half * u + half * disc;
    let inv = u.simd_le(f32x8::ZERO).bitselect(branch_le, branch_gt);
    (y_finite & y.simd_gt(f32x8::ZERO)).bitselect(inv, y)
}

/// Enforces non-decreasing monotonicity via Pool-Adjacent-Violators (PAV) fold merging, followed
/// by a minimal positive tie-break slope so the merged curve is strictly invertible everywhere.
fn enforce_monotone_fold_safe(samples: &[f32; DIR_WARP_LUT_SIZE]) -> [f32; DIR_WARP_LUT_SIZE] {
    // Each block stores (start_idx, len, weighted_sum).
    let mut blocks: Vec<(usize, usize, f64)> = Vec::with_capacity(DIR_WARP_LUT_SIZE);
    for (idx, &val) in samples.iter().enumerate() {
        let clean = if val.is_finite() { f64::from(val) } else { 0.0 };
        blocks.push((idx, 1, clean));
        while blocks.len() >= 2 {
            let n = blocks.len();
            let (s1, l1, sum1) = blocks[n - 2];
            let (_, l2, sum2) = blocks[n - 1];
            let m1 = sum1 / f64::from(u32::try_from(l1).unwrap_or(1));
            let m2 = sum2 / f64::from(u32::try_from(l2).unwrap_or(1));
            if m1 <= m2 {
                break;
            }
            blocks.pop();
            blocks[n - 2] = (s1, l1 + l2, sum1 + sum2);
        }
    }
    let mut mono = [0.0_f32; DIR_WARP_LUT_SIZE];
    for (start, len, sum) in blocks {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "merged isotonic density values fit in f32"
        )]
        let mean = (sum / f64::from(u32::try_from(len).unwrap_or(1))) as f32;
        for slot in mono.iter_mut().skip(start).take(len) {
            *slot = mean;
        }
    }
    for i in 1..DIR_WARP_LUT_SIZE {
        if mono[i] <= mono[i - 1] {
            mono[i] = mono[i - 1] + DIRLUT_MIN_STEP_EPS;
        }
    }
    mono
}

fn compute_pchip_tangents(table: &[f32; DIR_WARP_LUT_SIZE], step: f32) -> [f32; DIR_WARP_LUT_SIZE] {
    let inv_step = 1.0 / step.max(DIRLUT_MIN_STEP_EPS);
    let mut secants = [0.0_f32; DIR_WARP_LUT_SIZE - 1];
    for i in 0..(DIR_WARP_LUT_SIZE - 1) {
        secants[i] = (table[i + 1] - table[i]) * inv_step;
    }
    let mut tangents = [0.0_f32; DIR_WARP_LUT_SIZE];
    tangents[0] = secants[0];
    tangents[DIR_WARP_LUT_SIZE - 1] = secants[DIR_WARP_LUT_SIZE - 2];
    for i in 1..(DIR_WARP_LUT_SIZE - 1) {
        let d0 = secants[i - 1];
        let d1 = secants[i];
        if d0 * d1 > 0.0 {
            // Harmonic mean guarantees strict C^1 monotonicity without overshoot.
            tangents[i] = (2.0 * d0 * d1) / (d0 + d1);
        }
    }
    tangents
}

impl DirNeutralWarpLut {
    /// Builds a fold-safe 1D inverse neutral warp LUT from arbitrary forward neutral density
    /// samples `forward_y[i] = F(i / (N - 1) * max_density)`, automatically merging non-monotone
    /// folds via PAV isotonic regression before inverting onto a uniform density grid.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "small LUT index (0..255) fits losslessly in f32"
    )]
    pub fn from_forward_samples(
        forward_y: &[f32; DIR_WARP_LUT_SIZE],
        max_density: f32,
        neutral_alpha: f32,
    ) -> Self {
        let d_max = if max_density.is_finite() && max_density > 0.1 {
            max_density
        } else {
            DIR_WARP_LUT_MAX_DENSITY
        };
        let mono_y = enforce_monotone_fold_safe(forward_y);
        let denom = (DIR_WARP_LUT_SIZE - 1) as f32;
        let step = d_max / denom;
        let mut inv = [0.0_f32; DIR_WARP_LUT_SIZE];
        let mut cursor = 0_usize;
        let y_min = mono_y[0];
        let y_max = mono_y[DIR_WARP_LUT_SIZE - 1];
        for (j, slot) in inv.iter_mut().enumerate() {
            let target_y = (j as f32) * step;
            if target_y <= y_min {
                *slot = 0.0;
                continue;
            }
            if target_y >= y_max {
                // Linearly extrapolate smoothly beyond y_max using upper slope.
                let dy = (y_max - mono_y[DIR_WARP_LUT_SIZE - 2]).max(DIRLUT_MIN_STEP_EPS);
                let upper_slope = step / dy;
                *slot = d_max + (target_y - y_max) * upper_slope;
                continue;
            }
            while cursor + 1 < DIR_WARP_LUT_SIZE - 1 && mono_y[cursor + 1] < target_y {
                cursor += 1;
            }
            let y0 = mono_y[cursor];
            let y1 = mono_y[cursor + 1];
            let t = ((target_y - y0) / (y1 - y0).max(DIRLUT_MIN_STEP_EPS)).clamp(0.0, 1.0);
            *slot = ((cursor as f32) + t) * step;
        }
        let tangents = compute_pchip_tangents(&inv, step);
        Self {
            max_density: d_max,
            inverse_table: inv,
            tangents,
            neutral_alpha: neutral_alpha.max(0.0),
        }
    }

    /// Builds the deterministic `256`-entry `dirlut` for [`DIR_COUPLER_MATRIX`] at `strength`.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "small LUT index (0..255) fits losslessly in f32"
    )]
    pub fn for_dir_coupler(strength: f32) -> Self {
        let s = if strength.is_finite() {
            strength.clamp(0.0, MAX_STRENGTH_CLAMP)
        } else {
            0.0
        };
        let alpha = s * DIR_FULL_DENSITY_COUPLING * DIR_MATRIX_ROW_SUM;
        let denom = (DIR_WARP_LUT_SIZE - 1) as f32;
        let forward_y: [f32; DIR_WARP_LUT_SIZE] = std::array::from_fn(|i| {
            let d = ((i as f32) / denom) * DIR_WARP_LUT_MAX_DENSITY;
            dir_forward_neutral_density(d, alpha)
        });
        Self::from_forward_samples(&forward_y, DIR_WARP_LUT_MAX_DENSITY, alpha)
    }

    /// Evaluates the $C^1$ monotone PCHIP inverse density `d = F^{-1}(y)` at scalar `y`.
    #[inline]
    #[must_use]
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss,
        reason = "clamped LUT index [0, 254] fits losslessly in usize and f32"
    )]
    pub fn eval_scalar(&self, y: f32) -> f32 {
        if !y.is_finite() || y <= 0.0 {
            return y;
        }
        if y >= self.max_density {
            if self.neutral_alpha > DIRLUT_ALPHA_EPS {
                return invert_dir_neutral_density_closed_form_scalar(y, self.neutral_alpha);
            }
            let last = DIR_WARP_LUT_SIZE - 1;
            return self.inverse_table[last] + (y - self.max_density) * self.tangents[last];
        }
        let intervals = (DIR_WARP_LUT_SIZE - 1) as f32;
        let step = self.max_density / intervals;
        let pos = (y / step).clamp(0.0, intervals - DIRLUT_MIN_STEP_EPS);
        let idx = (pos.floor() as usize).min(DIR_WARP_LUT_SIZE - 2);
        let t = (pos - (idx as f32)).clamp(0.0, 1.0);
        let t2 = t * t;
        let t3 = t2 * t;
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        h00 * self.inverse_table[idx]
            + h10 * step * self.tangents[idx]
            + h01 * self.inverse_table[idx + 1]
            + h11 * step * self.tangents[idx + 1]
    }

    /// Evaluates the inverse neutral warp LUT across 8 lanes (`wide::f32x8`).
    #[inline]
    #[must_use]
    pub fn eval_simd(&self, y: f32x8) -> f32x8 {
        let arr = y.to_array();
        f32x8::from(arr.map(|v| self.eval_scalar(v)))
    }
}

/// Computes the resolution- and format-gauge-invariant C-41 DIR coupler diffusion step in pixels
/// (`~20 µm` physical oxidized-developer diffusion radius across `1080p`..`50 MP` and `Super8`..`4×5`).
#[inline]
#[must_use]
pub fn compute_dir_coupler_radius_px(spatial_scale: f32, film_gauge_mm: f32) -> f32 {
    let eff_scale = spatial_scale.clamp(BLUR_MIN_SCALE, BLUR_MAX_SCALE);
    let eff_gauge = if film_gauge_mm.is_finite() && film_gauge_mm > 0.0 {
        film_gauge_mm.clamp(DIR_MIN_GAUGE_MM, DIR_MAX_GAUGE_MM)
    } else {
        FILM_GAUGE_FULL_FRAME_35_MM
    };
    (eff_scale * (FILM_GAUGE_FULL_FRAME_35_MM / eff_gauge))
        .clamp(DIR_RADIUS_MIN_PX, DIR_RADIUS_MAX_PX)
}

/// Physical Kodak C-41 / K-14 Development Inhibitor Releasing (`DIR`) coupler matrix in optical
/// density space (`D' = D + s * M_dir * D_eff`).
///
/// Positive diagonal (`+0.60`) models intra-layer bromide/DIR Mackie-line edge inhibition;
/// negative off-diagonals (`-0.32` adjacent R-G / G-B layers, `-0.13` distant R-B layers,
/// `-0.225` symmetric into Green) suppress neighboring dye layers at color boundaries while
/// keeping identical row sums (`+0.15` per row) so neutral greyscale edges acquire **zero** color cast.
pub const DIR_COUPLER_MATRIX: [[f32; RGB_CHANNELS]; RGB_CHANNELS] = [
    [0.600, -0.320, -0.130],
    [-0.225, 0.600, -0.225],
    [-0.130, -0.320, 0.600],
];

/// Applies physical DIR coupler interlayer density inhibition to a single pixel given its local
/// `3×3` Gaussian diffused neighborhood `blurred_rgb` in the requested [`DirCouplerMode`].
#[inline]
#[must_use]
pub fn apply_dir_coupler_pixel_with_mode(
    rgb: [f32; RGB_CHANNELS],
    blurred_rgb: [f32; RGB_CHANNELS],
    strength: f32,
    mode: DirCouplerMode,
    dirlut: Option<&DirNeutralWarpLut>,
) -> [f32; RGB_CHANNELS] {
    let s = if strength.is_finite() {
        strength.clamp(0.0, MAX_STRENGTH_CLAMP)
    } else {
        0.0
    };
    if s <= ACTIVE_STRENGTH_EPS {
        return rgb;
    }
    let d_cur = rgb.map(|c| -c.max(DENSITY_MIN_TRANSMITTANCE).log10());
    let d_bar = blurred_rgb.map(|c| -c.max(DENSITY_MIN_TRANSMITTANCE).log10());
    let m = mode.matrix();
    let alpha = s * DIR_FULL_DENSITY_COUPLING * DIR_MATRIX_ROW_SUM;
    match mode {
        DirCouplerMode::EdgeOnly => {
            let diff = [
                d_cur[0] - d_bar[0],
                d_cur[1] - d_bar[1],
                d_cur[2] - d_bar[2],
            ];
            if diff[0].abs() <= DIR_DELTA_EPSILON
                && diff[1].abs() <= DIR_DELTA_EPSILON
                && diff[2].abs() <= DIR_DELTA_EPSILON
            {
                return rgb;
            }
            std::array::from_fn(|row| {
                let raw_delta =
                    s * (m[row][0] * diff[0] + m[row][1] * diff[1] + m[row][2] * diff[2]);
                let eff_delta =
                    (DIR_MAX_DENSITY_DELTA * raw_delta) / (DIR_MAX_DENSITY_DELTA + raw_delta.abs());
                (rgb[row].max(0.0) * (-LN_10 * eff_delta).exp()).max(0.0)
            })
        }
        DirCouplerMode::FullDensityNeutralPreserving => {
            let drive = std::array::from_fn::<f32, RGB_CHANNELS, _>(|c| {
                (d_cur[c] - d_bar[c]) + DIR_FULL_DENSITY_COUPLING * d_bar[c].max(0.0)
            });
            std::array::from_fn(|row| {
                let raw_delta =
                    s * (m[row][0] * drive[0] + m[row][1] * drive[1] + m[row][2] * drive[2]);
                let eff_delta =
                    (DIR_MAX_DENSITY_DELTA * raw_delta) / (DIR_MAX_DENSITY_DELTA + raw_delta.abs());
                let d_shifted = d_cur[row] + eff_delta;
                let d_warped = if d_shifted > 0.0 {
                    match dirlut {
                        Some(lut) => lut.eval_scalar(d_shifted),
                        None => invert_dir_neutral_density_closed_form_scalar(d_shifted, alpha),
                    }
                } else {
                    d_shifted
                };
                let net_delta = d_warped - d_cur[row];
                (rgb[row].max(0.0) * (-LN_10 * net_delta).exp()).max(0.0)
            })
        }
        DirCouplerMode::AsymmetricHighExposure => {
            let drive = std::array::from_fn::<f32, RGB_CHANNELS, _>(|c| {
                let dp = d_bar[c].max(0.0);
                (d_cur[c] - d_bar[c])
                    + DIR_FULL_DENSITY_COUPLING * (dp + DIR_HIGH_EXP_QUAD_COEFF * dp * dp)
            });
            std::array::from_fn(|row| {
                let raw_delta =
                    s * (m[row][0] * drive[0] + m[row][1] * drive[1] + m[row][2] * drive[2]);
                let eff_delta =
                    (DIR_MAX_DENSITY_DELTA * raw_delta) / (DIR_MAX_DENSITY_DELTA + raw_delta.abs());
                let d_shifted = d_cur[row] + eff_delta;
                let d_warped = invert_dir_high_exp_neutral_scalar(d_shifted, alpha);
                let net_delta = d_warped - d_cur[row];
                (rgb[row].max(0.0) * (-LN_10 * net_delta).exp()).max(0.0)
            })
        }
        DirCouplerMode::PositiveSlideComplement => {
            // Reversal interimage chemistry: developed first-developer silver is proportional to
            // the complement `max(D_slide_max - D_bar, 0)`, boosting chroma on luminous positives
            // while preserving Mackie-line micro-acutance on `(D_cur - D_bar)` and exact neutrals.
            let drive = std::array::from_fn::<f32, RGB_CHANNELS, _>(|c| {
                let d_comp = (DIR_SLIDE_D_MAX - d_bar[c].max(0.0)).max(0.0);
                (d_cur[c] - d_bar[c]) - DIR_FULL_DENSITY_COUPLING * d_comp
            });
            std::array::from_fn(|row| {
                let raw_delta =
                    s * (m[row][0] * drive[0] + m[row][1] * drive[1] + m[row][2] * drive[2]);
                let eff_delta =
                    (DIR_MAX_DENSITY_DELTA * raw_delta) / (DIR_MAX_DENSITY_DELTA + raw_delta.abs());
                let d_shifted = d_cur[row] + eff_delta;
                let d_warped = invert_dir_slide_neutral_scalar(d_shifted, alpha);
                let net_delta = d_warped - d_cur[row];
                (rgb[row].max(0.0) * (-LN_10 * net_delta).exp()).max(0.0)
            })
        }
    }
}

/// Applies legacy `EdgeOnly` DIR coupler interlayer density inhibition to a single pixel.
///
/// Guarantees **0-ULP exact identity (`delta == 0.0`)** on flat uniform patches where `rgb == blurred_rgb`.
#[inline]
#[must_use]
pub fn apply_dir_coupler_pixel(
    rgb: [f32; RGB_CHANNELS],
    blurred_rgb: [f32; RGB_CHANNELS],
    strength: f32,
) -> [f32; RGB_CHANNELS] {
    apply_dir_coupler_pixel_with_mode(rgb, blurred_rgb, strength, DirCouplerMode::EdgeOnly, None)
}

/// Evaluates [`apply_dir_coupler_pixel_with_mode`] across 8 pixels simultaneously (`wide::f32x8`).
#[inline]
#[must_use]
pub fn apply_dir_coupler_block_simd_with_mode(
    rgb: [f32x8; RGB_CHANNELS],
    blurred_rgb: [f32x8; RGB_CHANNELS],
    strength: f32,
    mode: DirCouplerMode,
    dirlut: Option<&DirNeutralWarpLut>,
) -> [f32x8; RGB_CHANNELS] {
    let s = if strength.is_finite() {
        strength.clamp(0.0, MAX_STRENGTH_CLAMP)
    } else {
        0.0
    };
    if s <= ACTIVE_STRENGTH_EPS {
        return rgb;
    }
    let floor_v = f32x8::splat(DENSITY_MIN_TRANSMITTANCE);
    let neg_inv_ln10 = f32x8::splat(-INV_LN_10);
    let d_cur: [f32x8; 3] = std::array::from_fn(|c| rgb[c].max(floor_v).ln() * neg_inv_ln10);
    let d_bar: [f32x8; 3] =
        std::array::from_fn(|c| blurred_rgb[c].max(floor_v).ln() * neg_inv_ln10);
    let s_v = f32x8::splat(s);
    let cap_v = f32x8::splat(DIR_MAX_DENSITY_DELTA);
    let neg_ln10 = f32x8::splat(-LN_10);
    let m = mode.matrix();
    let beta = f32x8::splat(DIR_FULL_DENSITY_COUPLING);
    let alpha = s * DIR_FULL_DENSITY_COUPLING * DIR_MATRIX_ROW_SUM;

    match mode {
        DirCouplerMode::EdgeOnly => {
            let diff = [
                d_cur[0] - d_bar[0],
                d_cur[1] - d_bar[1],
                d_cur[2] - d_bar[2],
            ];
            let eps = f32x8::splat(DIR_DELTA_EPSILON);
            let has_edge = diff[0].abs().simd_gt(eps)
                | diff[1].abs().simd_gt(eps)
                | diff[2].abs().simd_gt(eps);
            std::array::from_fn(|row| {
                let raw_delta = s_v
                    * (f32x8::splat(m[row][0]) * diff[0]
                        + f32x8::splat(m[row][1]) * diff[1]
                        + f32x8::splat(m[row][2]) * diff[2]);
                let eff_delta = (cap_v * raw_delta) / (cap_v + raw_delta.abs());
                let modulated =
                    (rgb[row].max(f32x8::ZERO) * (neg_ln10 * eff_delta).exp()).max(f32x8::ZERO);
                has_edge.bitselect(modulated, rgb[row])
            })
        }
        DirCouplerMode::FullDensityNeutralPreserving => {
            let drive: [f32x8; 3] =
                std::array::from_fn(|c| (d_cur[c] - d_bar[c]) + beta * d_bar[c].max(f32x8::ZERO));
            std::array::from_fn(|row| {
                let raw_delta = s_v
                    * (f32x8::splat(m[row][0]) * drive[0]
                        + f32x8::splat(m[row][1]) * drive[1]
                        + f32x8::splat(m[row][2]) * drive[2]);
                let eff_delta = (cap_v * raw_delta) / (cap_v + raw_delta.abs());
                let d_shifted = d_cur[row] + eff_delta;
                let d_warped = match dirlut {
                    Some(lut) => lut.eval_simd(d_shifted),
                    None => invert_dir_neutral_density_closed_form_simd(d_shifted, alpha),
                };
                let net_delta = d_warped - d_cur[row];
                (rgb[row].max(f32x8::ZERO) * (neg_ln10 * net_delta).exp()).max(f32x8::ZERO)
            })
        }
        DirCouplerMode::AsymmetricHighExposure => {
            let q_v = f32x8::splat(DIR_HIGH_EXP_QUAD_COEFF);
            let drive: [f32x8; 3] = std::array::from_fn(|c| {
                let dp = d_bar[c].max(f32x8::ZERO);
                (d_cur[c] - d_bar[c]) + beta * (dp + q_v * dp * dp)
            });
            std::array::from_fn(|row| {
                let raw_delta = s_v
                    * (f32x8::splat(m[row][0]) * drive[0]
                        + f32x8::splat(m[row][1]) * drive[1]
                        + f32x8::splat(m[row][2]) * drive[2]);
                let eff_delta = (cap_v * raw_delta) / (cap_v + raw_delta.abs());
                let d_shifted = d_cur[row] + eff_delta;
                let d_warped = invert_dir_high_exp_neutral_simd(d_shifted, alpha);
                let net_delta = d_warped - d_cur[row];
                (rgb[row].max(f32x8::ZERO) * (neg_ln10 * net_delta).exp()).max(f32x8::ZERO)
            })
        }
        DirCouplerMode::PositiveSlideComplement => {
            let dmax_v = f32x8::splat(DIR_SLIDE_D_MAX);
            let drive: [f32x8; 3] = std::array::from_fn(|c| {
                let d_comp = (dmax_v - d_bar[c].max(f32x8::ZERO)).max(f32x8::ZERO);
                (d_cur[c] - d_bar[c]) - beta * d_comp
            });
            std::array::from_fn(|row| {
                let raw_delta = s_v
                    * (f32x8::splat(m[row][0]) * drive[0]
                        + f32x8::splat(m[row][1]) * drive[1]
                        + f32x8::splat(m[row][2]) * drive[2]);
                let eff_delta = (cap_v * raw_delta) / (cap_v + raw_delta.abs());
                let d_shifted = d_cur[row] + eff_delta;
                let d_warped = invert_dir_slide_neutral_simd(d_shifted, alpha);
                let net_delta = d_warped - d_cur[row];
                (rgb[row].max(f32x8::ZERO) * (neg_ln10 * net_delta).exp()).max(f32x8::ZERO)
            })
        }
    }
}

/// Evaluates legacy `EdgeOnly` [`apply_dir_coupler_pixel`] across 8 pixels (`wide::f32x8`).
#[inline]
#[must_use]
pub fn apply_dir_coupler_block_simd(
    rgb: [f32x8; RGB_CHANNELS],
    blurred_rgb: [f32x8; RGB_CHANNELS],
    strength: f32,
) -> [f32x8; RGB_CHANNELS] {
    apply_dir_coupler_block_simd_with_mode(
        rgb,
        blurred_rgb,
        strength,
        DirCouplerMode::EdgeOnly,
        None,
    )
}

#[inline]
fn read_clamped_px(
    plane: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    x: isize,
    y: isize,
) -> [f32; RGB_CHANNELS] {
    let cx = x
        .clamp(0, width.saturating_sub(1).cast_signed())
        .cast_unsigned();
    let cy = y
        .clamp(0, height.saturating_sub(1).cast_signed())
        .cast_unsigned();
    plane[cy * width + cx]
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    reason = "floored bounded pixel coordinates fit in isize"
)]
fn sample_bilinear_clamped_px(
    plane: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    fx: f32,
    fy: f32,
) -> [f32; RGB_CHANNELS] {
    let bx = fx.floor();
    let by = fy.floor();
    let ix = bx as isize;
    let iy = by as isize;
    let tx = fx - bx;
    let ty = fy - by;
    let c00 = read_clamped_px(plane, width, height, ix, iy);
    let c10 = read_clamped_px(plane, width, height, ix + 1, iy);
    let c01 = read_clamped_px(plane, width, height, ix, iy + 1);
    let c11 = read_clamped_px(plane, width, height, ix + 1, iy + 1);
    std::array::from_fn(|ch| {
        let top = c00[ch] + (c10[ch] - c00[ch]) * tx;
        let bot = c01[ch] + (c11[ch] - c01[ch]) * tx;
        top + (bot - top) * ty
    })
}

#[inline]
fn gaussian_3x3_at(
    plane: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    px: usize,
    py: usize,
) -> [f32; RGB_CHANNELS] {
    let ix = px.cast_signed();
    let iy = py.cast_signed();
    let c00 = read_clamped_px(plane, width, height, ix - 1, iy - 1);
    let c10 = read_clamped_px(plane, width, height, ix, iy - 1);
    let c20 = read_clamped_px(plane, width, height, ix + 1, iy - 1);
    let c01 = read_clamped_px(plane, width, height, ix - 1, iy);
    let c11 = read_clamped_px(plane, width, height, ix, iy);
    let c21 = read_clamped_px(plane, width, height, ix + 1, iy);
    let c02 = read_clamped_px(plane, width, height, ix - 1, iy + 1);
    let c12 = read_clamped_px(plane, width, height, ix, iy + 1);
    let c22 = read_clamped_px(plane, width, height, ix + 1, iy + 1);
    std::array::from_fn(|ch| {
        DIR_GAUSS_CORNER_WEIGHT * (c00[ch] + c20[ch] + c02[ch] + c22[ch])
            + DIR_GAUSS_AXIAL_WEIGHT * (c10[ch] + c01[ch] + c21[ch] + c12[ch])
            + DIR_GAUSS_CENTER_WEIGHT * c11[ch]
    })
}

/// Evaluates the `3×3` Gaussian neighborhood at pixel `(px, py)` with fractional step `radius_px`.
#[inline]
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "bounded pixel coordinates (< 65536) fit losslessly in f32"
)]
pub fn gaussian_3x3_scaled_at(
    plane: &[[f32; RGB_CHANNELS]],
    (width, height): (usize, usize),
    (px, py): (usize, usize),
    radius_px: f32,
) -> [f32; RGB_CHANNELS] {
    let r = radius_px.clamp(DIR_RADIUS_MIN_PX, DIR_RADIUS_MAX_PX);
    if (r - UNIT_RADIUS_PX).abs() <= UNIT_RADIUS_EPS {
        return gaussian_3x3_at(plane, width, height, px, py);
    }
    let fx = px as f32;
    let fy = py as f32;
    let c11 = plane[py * width + px];
    let c00 = sample_bilinear_clamped_px(plane, width, height, fx - r, fy - r);
    let c10 = sample_bilinear_clamped_px(plane, width, height, fx, fy - r);
    let c20 = sample_bilinear_clamped_px(plane, width, height, fx + r, fy - r);
    let c01 = sample_bilinear_clamped_px(plane, width, height, fx - r, fy);
    let c21 = sample_bilinear_clamped_px(plane, width, height, fx + r, fy);
    let c02 = sample_bilinear_clamped_px(plane, width, height, fx - r, fy + r);
    let c12 = sample_bilinear_clamped_px(plane, width, height, fx, fy + r);
    let c22 = sample_bilinear_clamped_px(plane, width, height, fx + r, fy + r);
    std::array::from_fn(|ch| {
        DIR_GAUSS_CORNER_WEIGHT * (c00[ch] + c20[ch] + c02[ch] + c22[ch])
            + DIR_GAUSS_AXIAL_WEIGHT * (c10[ch] + c01[ch] + c21[ch] + c12[ch])
            + DIR_GAUSS_CENTER_WEIGHT * c11[ch]
    })
}

/// Applies `3×3` Gaussian-diffused DIR coupler interlayer inhibition across `plane` at step
/// `radius_px` using `wide::f32x8` SIMD in the requested [`DirCouplerMode`].
#[must_use]
pub fn apply_dir_coupler_plane_scaled_with_mode_cpu(
    plane: &[[f32; RGB_CHANNELS]],
    (width, height): (usize, usize),
    strength: f32,
    radius_px: f32,
    mode: DirCouplerMode,
) -> Vec<[f32; RGB_CHANNELS]> {
    if width == 0
        || height == 0
        || plane.len() < width.saturating_mul(height)
        || !strength.is_finite()
        || strength <= ACTIVE_STRENGTH_EPS
    {
        return plane.to_vec();
    }
    let r = radius_px.clamp(DIR_RADIUS_MIN_PX, DIR_RADIUS_MAX_PX);
    let dirlut = mode
        .is_full_density()
        .then(|| DirNeutralWarpLut::for_dir_coupler(strength));
    let mut out = vec![[0.0_f32; RGB_CHANNELS]; width * height];
    let process_row = |(py, row_out): (usize, &mut [[f32; RGB_CHANNELS]])| {
        let row_in = &plane[py * width..(py + 1) * width];
        let mut x = 0usize;
        while x + SIMD_LANES <= width {
            let mut cur_ch = [[0.0_f32; SIMD_LANES]; RGB_CHANNELS];
            let mut bar_ch = [[0.0_f32; SIMD_LANES]; RGB_CHANNELS];
            for lane in 0..SIMD_LANES {
                let c = row_in[x + lane];
                let b = gaussian_3x3_scaled_at(plane, (width, height), (x + lane, py), r);
                for ch in 0..RGB_CHANNELS {
                    cur_ch[ch][lane] = c[ch];
                    bar_ch[ch][lane] = b[ch];
                }
            }
            let res = apply_dir_coupler_block_simd_with_mode(
                cur_ch.map(f32x8::from),
                bar_ch.map(f32x8::from),
                strength,
                mode,
                dirlut.as_ref(),
            );
            let res_arr = res.map(f32x8::to_array);
            for lane in 0..SIMD_LANES {
                row_out[x + lane] = [res_arr[0][lane], res_arr[1][lane], res_arr[2][lane]];
            }
            x += SIMD_LANES;
        }
        for px in x..width {
            let b = gaussian_3x3_scaled_at(plane, (width, height), (px, py), r);
            row_out[px] =
                apply_dir_coupler_pixel_with_mode(row_in[px], b, strength, mode, dirlut.as_ref());
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if height >= MIN_PARALLEL_ROWS
        && width.saturating_mul(height) >= crate::cpu_reference::MIN_CPU_PARALLEL_PIXELS
    {
        out.par_chunks_exact_mut(width)
            .enumerate()
            .for_each(process_row);
        return out;
    }
    out.chunks_exact_mut(width)
        .enumerate()
        .for_each(process_row);
    out
}

/// Applies legacy `EdgeOnly` `3×3` Gaussian-diffused DIR coupler inhibition across `plane`.
#[must_use]
pub fn apply_dir_coupler_plane_scaled_cpu(
    plane: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    strength: f32,
    radius_px: f32,
) -> Vec<[f32; RGB_CHANNELS]> {
    apply_dir_coupler_plane_scaled_with_mode_cpu(
        plane,
        (width, height),
        strength,
        radius_px,
        DirCouplerMode::EdgeOnly,
    )
}

/// Applies legacy `EdgeOnly` `3×3` Gaussian-diffused DIR coupler inhibition (`1.0 px` step).
#[must_use]
pub fn apply_dir_coupler_plane_cpu(
    plane: &[[f32; RGB_CHANNELS]],
    width: usize,
    height: usize,
    strength: f32,
) -> Vec<[f32; RGB_CHANNELS]> {
    apply_dir_coupler_plane_scaled_cpu(plane, width, height, strength, UNIT_RADIUS_PX)
}
