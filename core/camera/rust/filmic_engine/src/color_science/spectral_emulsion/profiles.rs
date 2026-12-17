//! Brand-free decoupled color-negative emulsion profiles and RA-4 / fiber darkroom print-paper
//! profiles (plus a calibrated direct negative-scan bypass), with coupled two-sublayer curve
//! morphing that holds 18% mid-gray density `D(0)`, paper-base white `D_min`, and maximum black
//! density `D_max` strictly invariant across all contrast settings.

use serde::{Deserialize, Serialize};
use wide::f32x8;

use crate::constants::RGB_CHANNELS;

pub(super) const SUBLAYER_COUNT: usize = 3;
pub(super) const PAPER_SUBLAYER_COUNT: usize = 2;
pub(super) const EXPOSURE_FLOOR: f32 = 1.0e-5;
pub(super) const INV_LN_10: f32 = std::f32::consts::LOG10_E;
pub(super) const LN_10: f32 = std::f32::consts::LN_10;
const LOGISTIC_ARG_LIMIT: f32 = 20.0;

/// Minimum allowed print-paper contrast morph multiplier (`0.50`).
pub const MIN_PAPER_CONTRAST: f32 = 0.50;
/// Nominal unity print-paper contrast morph multiplier (`1.00`, exact legacy identity).
pub const DEFAULT_PAPER_CONTRAST: f32 = 1.00;
/// Maximum allowed print-paper contrast morph multiplier (`2.00`).
pub const MAX_PAPER_CONTRAST: f32 = 2.00;

/// Minimum print-paper surface glare reflectance fraction (`0.0`, disabled / exact identity).
pub const MIN_PRINT_GLARE: f32 = 0.0;
/// Maximum print-paper surface glare reflectance fraction (`0.06`, ~1.22 D matte floor).
pub const MAX_PRINT_GLARE: f32 = 0.06;

/// Default negative developer exhaustion coefficient (`0.22`).
pub(super) const DEFAULT_NEG_EXHAUSTION_ETA: f32 = 0.22;
/// Nominal 18% scene-linear middle-gray exposure anchor (`0.18`).
pub(super) const NEG_MID_GRAY_REF: f32 = 0.18;

/// Brand-free color-negative silver-halide emulsion stock profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum NegativeEmulsionProfile {
    /// Balanced daylight color negative (default; exact `0-ULP` match to baseline S79 cascade).
    #[default]
    BalancedColorNeg = 0,
    /// Low-contrast, wide-latitude portrait color negative with gentle highlight shoulder.
    PortraitSoftNeg = 1,
    /// High-saturation daylight color negative with crisper interlayer spectral separation.
    VividColorNeg = 2,
    /// Wide-dynamic-range tungsten-balanced motion-picture color negative.
    TungstenCineNeg = 3,
}

impl NegativeEmulsionProfile {
    /// Canonical list of all four negative emulsion profiles in selector order.
    pub const ALL: [Self; 4] = [
        Self::BalancedColorNeg,
        Self::PortraitSoftNeg,
        Self::VividColorNeg,
        Self::TungstenCineNeg,
    ];

    /// Reconstructs [`Self`] from its compact 2-bit shader uniform code (`0..=3`).
    #[must_use]
    pub const fn from_code(code: u32) -> Self {
        match code & 0x3 {
            1 => Self::PortraitSoftNeg,
            2 => Self::VividColorNeg,
            3 => Self::TungstenCineNeg,
            _ => Self::BalancedColorNeg,
        }
    }

    /// Returns the compact 2-bit shader uniform discriminant (`0..=3`).
    #[must_use]
    pub const fn code(self) -> u32 {
        self as u32
    }

    /// Human-readable label for UI summaries and recipe diffs.
    #[must_use]
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::BalancedColorNeg => "Balanced Daylight Neg",
            Self::PortraitSoftNeg => "Portrait Soft Neg",
            Self::VividColorNeg => "Vivid Daylight Neg",
            Self::TungstenCineNeg => "Tungsten Cine Neg",
        }
    }

    pub(super) const fn spec(self) -> NegativeProfileSpec {
        match self {
            Self::BalancedColorNeg => NegativeProfileSpec {
                sublayer_weights: [0.30, 0.45, 0.25],
                sublayer_log_h0: [-1.35, -0.55, 0.25],
                sublayer_slope: [2.40, 2.75, 2.20],
                d_max: 2.05,
                exhaustion_knee: 1.15,
                sens_matrix: [[0.88, 0.10, 0.02], [0.07, 0.86, 0.07], [0.01, 0.09, 0.90]],
                neg_r_gauss: [(642.0, 28.0, 1.00), (548.0, 24.0, 0.10)],
                neg_g_gauss: [(545.0, 26.0, 1.00), (455.0, 22.0, 0.08)],
                neg_b_gauss: (448.0, 24.0),
            },
            Self::PortraitSoftNeg => NegativeProfileSpec {
                sublayer_weights: [0.34, 0.42, 0.24],
                sublayer_log_h0: [-1.48, -0.60, 0.34],
                sublayer_slope: [2.05, 2.30, 1.85],
                d_max: 1.92,
                exhaustion_knee: 1.05,
                sens_matrix: [[0.85, 0.12, 0.03], [0.08, 0.84, 0.08], [0.02, 0.10, 0.88]],
                neg_r_gauss: [(638.0, 31.0, 1.00), (550.0, 26.0, 0.13)],
                neg_g_gauss: [(546.0, 28.0, 1.00), (458.0, 24.0, 0.10)],
                neg_b_gauss: (450.0, 26.0),
            },
            Self::VividColorNeg => NegativeProfileSpec {
                sublayer_weights: [0.28, 0.47, 0.25],
                sublayer_log_h0: [-1.28, -0.52, 0.20],
                sublayer_slope: [2.65, 3.05, 2.45],
                d_max: 2.20,
                exhaustion_knee: 1.28,
                sens_matrix: [[0.92, 0.07, 0.01], [0.05, 0.90, 0.05], [0.01, 0.06, 0.93]],
                neg_r_gauss: [(646.0, 23.0, 1.00), (546.0, 20.0, 0.06)],
                neg_g_gauss: [(544.0, 22.0, 1.00), (452.0, 19.0, 0.05)],
                neg_b_gauss: (446.0, 21.0),
            },
            Self::TungstenCineNeg => NegativeProfileSpec {
                sublayer_weights: [0.32, 0.43, 0.25],
                sublayer_log_h0: [-1.52, -0.58, 0.38],
                sublayer_slope: [2.15, 2.45, 1.95],
                d_max: 2.00,
                exhaustion_knee: 1.10,
                sens_matrix: [[0.86, 0.11, 0.03], [0.06, 0.85, 0.09], [0.01, 0.07, 0.92]],
                neg_r_gauss: [(648.0, 29.0, 1.00), (552.0, 25.0, 0.11)],
                neg_g_gauss: [(542.0, 27.0, 1.00), (460.0, 23.0, 0.09)],
                neg_b_gauss: (444.0, 23.0),
            },
        }
    }
}

/// Brand-free optical darkroom print paper profile (plus direct negative-scan bypass).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum PrintPaperProfile {
    /// Balanced commercial RA-4 color print paper (default; exact `0-ULP` baseline S79 match).
    #[default]
    StandardPrint = 0,
    /// Soft-shoulder portrait RA-4 paper preserving pastel highlights and delicate skin gradations.
    PortraitSoftPrint = 1,
    /// Deep-black exhibition gloss display paper (`D_max = 2.55`) with rich shadow separation.
    DisplayGlossPrint = 2,
    /// Warm-base fiber print paper (`D_max = 2.15`) with gentle cream highlight warmth.
    WarmFiberPrint = 3,
    /// Direct optical negative scanner bypass (inverts negative densities without RA-4 S-curve).
    DirectNegativeScan = 4,
}

impl PrintPaperProfile {
    /// Canonical list of all five print-paper / scan profiles in selector order.
    pub const ALL: [Self; 5] = [
        Self::StandardPrint,
        Self::PortraitSoftPrint,
        Self::DisplayGlossPrint,
        Self::WarmFiberPrint,
        Self::DirectNegativeScan,
    ];

    /// Reconstructs [`Self`] from its compact 3-bit shader uniform code (`0..=4`).
    #[must_use]
    pub const fn from_code(code: u32) -> Self {
        match code & 0x7 {
            1 => Self::PortraitSoftPrint,
            2 => Self::DisplayGlossPrint,
            3 => Self::WarmFiberPrint,
            4 => Self::DirectNegativeScan,
            _ => Self::StandardPrint,
        }
    }

    /// Returns the compact 3-bit shader uniform discriminant (`0..=4`).
    #[must_use]
    pub const fn code(self) -> u32 {
        self as u32
    }

    /// Returns `true` when [`Self::DirectNegativeScan`] bypasses optical RA-4 print paper.
    #[must_use]
    pub const fn is_direct_scan(self) -> bool {
        matches!(self, Self::DirectNegativeScan)
    }

    /// Human-readable label for UI summaries and recipe diffs.
    #[must_use]
    pub const fn display_label(self) -> &'static str {
        match self {
            Self::StandardPrint => "Standard RA-4 Paper",
            Self::PortraitSoftPrint => "Portrait Soft Paper",
            Self::DisplayGlossPrint => "Exhibition Gloss Paper",
            Self::WarmFiberPrint => "Warm Fiber Paper",
            Self::DirectNegativeScan => "Direct Negative Scan",
        }
    }

    pub(super) const fn spec(self) -> PrintPaperSpec {
        match self {
            // Exact single-active-sublayer baseline (`w = [1.0, 0.0]`) matching legacy S79 to 0 ULP
            // at `paper_contrast == 1.0`, while holding `D(e = 1.0)` and `D_max = 2.25` exact across
            // all `paper_contrast in [0.50, 2.00]`.
            Self::StandardPrint => PrintPaperSpec {
                d_max: 2.25,
                sublayer_weights: [1.0, 0.0],
                sublayer_mu: [0.02, 0.0],
                sublayer_slope: [2.85 * 2.35 * 0.5, 1.0],
                paper_sens_gauss: [(682.0, 24.0), (550.0, 22.0), (464.0, 22.0)],
                print_dye_matrix: [[0.93, 0.05, 0.02], [0.06, 0.90, 0.04], [0.02, 0.09, 0.89]],
                base_tint_rgb: [1.0, 1.0, 1.0],
            },
            // Soft dual-sublayer portrait RA-4 paper (fast highlight toe + slow shadow shoulder).
            Self::PortraitSoftPrint => PrintPaperSpec {
                d_max: 2.12,
                sublayer_weights: [0.56, 0.44],
                sublayer_mu: [-0.12, 0.22],
                sublayer_slope: [2.55, 3.10],
                paper_sens_gauss: [(678.0, 26.0), (552.0, 24.0), (466.0, 24.0)],
                print_dye_matrix: [[0.91, 0.06, 0.03], [0.07, 0.88, 0.05], [0.03, 0.10, 0.87]],
                base_tint_rgb: [1.0, 0.996, 0.988],
            },
            // High-D_max exhibition gloss print paper (punchy midtones, deep blacks, pure dyes).
            Self::DisplayGlossPrint => PrintPaperSpec {
                d_max: 2.55,
                sublayer_weights: [0.46, 0.54],
                sublayer_mu: [-0.08, 0.16],
                sublayer_slope: [3.45, 4.15],
                paper_sens_gauss: [(686.0, 21.0), (549.0, 20.0), (462.0, 20.0)],
                print_dye_matrix: [[0.95, 0.04, 0.01], [0.04, 0.93, 0.03], [0.01, 0.07, 0.92]],
                base_tint_rgb: [1.0, 1.0, 1.0],
            },
            // Warm fiber-base darkroom paper (gentle highlight roll-off, warm ivory paper base).
            Self::WarmFiberPrint => PrintPaperSpec {
                d_max: 2.16,
                sublayer_weights: [0.52, 0.48],
                sublayer_mu: [-0.10, 0.18],
                sublayer_slope: [2.80, 3.35],
                paper_sens_gauss: [(680.0, 25.0), (551.0, 23.0), (465.0, 23.0)],
                print_dye_matrix: [[0.92, 0.06, 0.02], [0.06, 0.89, 0.05], [0.02, 0.11, 0.87]],
                base_tint_rgb: [1.0, 0.982, 0.948],
            },
            // Direct positive transmittance scan anchored at 18% gray (`e = 1.0 -> R = 0.18`).
            Self::DirectNegativeScan => PrintPaperSpec {
                d_max: 2.40,
                sublayer_weights: [1.0, 0.0],
                sublayer_mu: [0.0, 0.0],
                sublayer_slope: [1.0, 1.0],
                paper_sens_gauss: [(650.0, 26.0), (546.0, 24.0), (448.0, 24.0)],
                print_dye_matrix: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                base_tint_rgb: [1.0, 1.0, 1.0],
            },
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct NegativeProfileSpec {
    pub(super) sublayer_weights: [f32; SUBLAYER_COUNT],
    pub(super) sublayer_log_h0: [f32; SUBLAYER_COUNT],
    pub(super) sublayer_slope: [f32; SUBLAYER_COUNT],
    pub(super) d_max: f32,
    pub(super) exhaustion_knee: f32,
    pub(super) sens_matrix: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
    pub(super) neg_r_gauss: [(f64, f64, f64); 2],
    pub(super) neg_g_gauss: [(f64, f64, f64); 2],
    pub(super) neg_b_gauss: (f64, f64),
}

#[derive(Clone, Copy)]
pub(super) struct PrintPaperSpec {
    pub(super) d_max: f32,
    pub(super) sublayer_weights: [f32; PAPER_SUBLAYER_COUNT],
    pub(super) sublayer_mu: [f32; PAPER_SUBLAYER_COUNT],
    pub(super) sublayer_slope: [f32; PAPER_SUBLAYER_COUNT],
    pub(super) paper_sens_gauss: [(f64, f64); RGB_CHANNELS],
    pub(super) print_dye_matrix: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
    pub(super) base_tint_rgb: [f32; RGB_CHANNELS],
}

/// Evaluates the 3-sublayer silver-halide H&D density + developer exhaustion curve for `profile`
/// at linear exposure `h` (mirrored 1:1 in `darkroom_chemistry.tmpl.wgsl`).
#[inline]
#[must_use]
pub fn eval_negative_profile_hd_scalar(
    profile: NegativeEmulsionProfile,
    h: f32,
    exhaustion_eta: f32,
) -> f32 {
    let sp = profile.spec();
    let log_h = h.max(EXPOSURE_FLOOR).ln() * INV_LN_10;
    let mut d_sum = 0.0_f32;
    for k in 0..SUBLAYER_COUNT {
        let z = (-sp.sublayer_slope[k] * (log_h - sp.sublayer_log_h0[k]))
            .clamp(-LOGISTIC_ARG_LIMIT, LOGISTIC_ARG_LIMIT);
        d_sum += sp.sublayer_weights[k] / (1.0 + z.exp());
    }
    let d_raw = sp.d_max * d_sum;
    let over = (d_raw - sp.exhaustion_knee).max(0.0);
    d_raw / (1.0 + exhaustion_eta.max(0.0) * over)
}

#[inline]
pub(super) fn eval_negative_profile_hd_simd(
    profile: NegativeEmulsionProfile,
    h: f32x8,
    exhaustion_eta: f32,
) -> f32x8 {
    let sp = profile.spec();
    let log_h = h.max(f32x8::splat(EXPOSURE_FLOOR)).ln() * f32x8::splat(INV_LN_10);
    let mut d_sum = f32x8::ZERO;
    let lo_c = f32x8::splat(-LOGISTIC_ARG_LIMIT);
    let hi_c = f32x8::splat(LOGISTIC_ARG_LIMIT);
    for k in 0..SUBLAYER_COUNT {
        let z = (-f32x8::splat(sp.sublayer_slope[k])
            * (log_h - f32x8::splat(sp.sublayer_log_h0[k])))
        .max(lo_c)
        .min(hi_c);
        d_sum += f32x8::splat(sp.sublayer_weights[k]) / (f32x8::ONE + z.exp());
    }
    let d_raw = f32x8::splat(sp.d_max) * d_sum;
    let over = (d_raw - f32x8::splat(sp.exhaustion_knee)).max(f32x8::ZERO);
    d_raw / (f32x8::ONE + f32x8::splat(exhaustion_eta.max(0.0)) * over)
}

/// Evaluates the coupled two-sublayer RA-4 print-paper optical density curve at calibrated linear
/// paper exposure `paper_exposure` (`1.0` = 18% mid-gray) with contrast morph `paper_contrast`.
///
/// Using coupled sublayer scaling `sigma_i' = sigma_i / contrast, mu_i' = mu_i / contrast` gives
/// `z_i = -slope_i * (contrast * log10(e) - mu_i)`, guaranteeing:
/// - **Exact `D(0)` mid-gray lock:** at `paper_exposure == 1.0` (`log10(e) == 0`), `z_i = slope_i * mu_i`
///   is completely independent of `paper_contrast`.
/// - **Exact `D_min` and `D_max` lock:** `lim_{e->0+} D = 0` and `lim_{e->+inf} D = spec.d_max`.
/// - **Exact `0-ULP` baseline parity:** `(StandardPrint, 1.0)` matches S79 bit-for-bit.
#[inline]
#[must_use]
pub fn eval_paper_profile_density_scalar(
    paper: PrintPaperProfile,
    paper_exposure: f32,
    paper_contrast: f32,
) -> f32 {
    let contrast = if paper_contrast.is_finite() {
        paper_contrast.clamp(MIN_PAPER_CONTRAST, MAX_PAPER_CONTRAST)
    } else {
        DEFAULT_PAPER_CONTRAST
    };
    let sp = paper.spec();
    let log_e = paper_exposure.max(EXPOSURE_FLOOR).ln() * INV_LN_10;
    let scaled_le = contrast * log_e;
    let mut d_unit = 0.0_f32;
    for k in 0..PAPER_SUBLAYER_COUNT {
        let w = sp.sublayer_weights[k];
        if w <= 0.0 {
            continue;
        }
        let z = (-sp.sublayer_slope[k] * (scaled_le - sp.sublayer_mu[k]))
            .clamp(-LOGISTIC_ARG_LIMIT, LOGISTIC_ARG_LIMIT);
        d_unit += w / (1.0 + z.exp());
    }
    sp.d_max * d_unit
}

#[inline]
pub(super) fn eval_paper_profile_density_simd(
    paper: PrintPaperProfile,
    paper_exposure: f32x8,
    paper_contrast: f32,
) -> f32x8 {
    let contrast = if paper_contrast.is_finite() {
        paper_contrast.clamp(MIN_PAPER_CONTRAST, MAX_PAPER_CONTRAST)
    } else {
        DEFAULT_PAPER_CONTRAST
    };
    let sp = paper.spec();
    let scaled_le =
        paper_exposure.max(f32x8::splat(EXPOSURE_FLOOR)).ln() * f32x8::splat(INV_LN_10 * contrast);
    let lo_c = f32x8::splat(-LOGISTIC_ARG_LIMIT);
    let hi_c = f32x8::splat(LOGISTIC_ARG_LIMIT);
    let mut d_unit = f32x8::ZERO;
    for k in 0..PAPER_SUBLAYER_COUNT {
        let w = sp.sublayer_weights[k];
        if w <= 0.0 {
            continue;
        }
        let z = (-f32x8::splat(sp.sublayer_slope[k])
            * (scaled_le - f32x8::splat(sp.sublayer_mu[k])))
        .max(lo_c)
        .min(hi_c);
        d_unit += f32x8::splat(w) / (f32x8::ONE + z.exp());
    }
    f32x8::splat(sp.d_max) * d_unit
}

/// Evaluates a calibrated direct negative-scanner positive reflectance from inverted negative
/// transmittance ratio `inv_trans = 10^(d_eff)` (`1.0` at 18% mid-gray -> exact `0.18` linear
/// reflectance across every `paper_contrast in [0.50, 2.00]`, soft Reinhard highlight shoulder).
#[inline]
#[must_use]
pub fn eval_direct_scan_reflectance_scalar(inv_trans: f32, print_gain: f32, contrast: f32) -> f32 {
    const SCAN_SHOULDER_K: f32 = (1.0 - NEG_MID_GRAY_REF) / NEG_MID_GRAY_REF;
    let c = if contrast.is_finite() {
        contrast.clamp(MIN_PAPER_CONTRAST, MAX_PAPER_CONTRAST)
    } else {
        DEFAULT_PAPER_CONTRAST
    };
    let rel = (inv_trans.max(EXPOSURE_FLOOR) * print_gain.max(EXPOSURE_FLOOR)).powf(c);
    // Anchor `rel == 1.0` (18% gray at 0 EV) to exact `0.18` linear reflectance with `[0, 1)` knee:
    // `f(r) = r / (r + K)` with `K = (1 - 0.18) / 0.18 = 41 / 9`.
    (rel / (rel + SCAN_SHOULDER_K)).clamp(0.0, 1.0)
}

#[inline]
pub(super) fn eval_direct_scan_reflectance_simd(
    inv_trans: f32x8,
    print_gain: f32,
    contrast: f32,
) -> f32x8 {
    const SCAN_SHOULDER_K: f32 = (1.0 - NEG_MID_GRAY_REF) / NEG_MID_GRAY_REF;
    let c = if contrast.is_finite() {
        contrast.clamp(MIN_PAPER_CONTRAST, MAX_PAPER_CONTRAST)
    } else {
        DEFAULT_PAPER_CONTRAST
    };
    let base = (inv_trans.max(f32x8::splat(EXPOSURE_FLOOR))
        * f32x8::splat(print_gain.max(EXPOSURE_FLOOR)))
    .max(f32x8::splat(EXPOSURE_FLOOR));
    let rel = (base.ln() * f32x8::splat(c)).exp();
    (rel / (rel + f32x8::splat(SCAN_SHOULDER_K)))
        .max(f32x8::ZERO)
        .min(f32x8::ONE)
}

/// Applies physical darkroom print-paper surface glare veil `R' = (1 - g) * R + g` in linear
/// reflectance space, anchoring paper white at `1.0` while gently lifting deep `D_max` shadows
/// (`0-ULP` exact identity when `glare <= 0.0`).
#[inline]
#[must_use]
pub fn apply_print_glare_linear_rgb(
    refl: [f32; RGB_CHANNELS],
    base_tint: [f32; RGB_CHANNELS],
    glare: f32,
) -> [f32; RGB_CHANNELS] {
    let tinted = [
        (refl[0] * base_tint[0]).clamp(0.0, 1.0),
        (refl[1] * base_tint[1]).clamp(0.0, 1.0),
        (refl[2] * base_tint[2]).clamp(0.0, 1.0),
    ];
    if !glare.is_finite() || glare <= 0.0 {
        return tinted;
    }
    let g = glare.clamp(MIN_PRINT_GLARE, MAX_PRINT_GLARE);
    let keep = 1.0 - g;
    tinted.map(|ch| (keep * ch + g).clamp(0.0, 1.0))
}
