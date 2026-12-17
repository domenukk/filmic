//! Clean-room spectral & analytical color-negative → `3400 K` tungsten-halogen enlarger → CMY
//! dichroic filtration + preflash → RA-4 / fiber print paper (or direct-scan) cascade, lazy `25³`
//! per-stage 41-band Beer-Lambert 3D LUT cache, `D(0)`/`D_max`-locked print contrast morphing,
//! print surface glare, `C¹` pre-halation highlight irradiance expansion, pre-halation emulsion
//! micro-scatter, and energy-conserving multi-bounce halation (`MIT OR Apache-2.0`).

pub mod profiles;
mod spectral_lut;

use std::sync::LazyLock;

use profiles::{
    DEFAULT_NEG_EXHAUSTION_ETA, EXPOSURE_FLOOR, LN_10, NEG_MID_GRAY_REF,
    eval_direct_scan_reflectance_simd, eval_negative_profile_hd_simd,
    eval_paper_profile_density_simd,
};
pub use profiles::{
    DEFAULT_PAPER_CONTRAST, MAX_PAPER_CONTRAST, MAX_PRINT_GLARE, MIN_PAPER_CONTRAST,
    MIN_PRINT_GLARE, NegativeEmulsionProfile, PrintPaperProfile, apply_print_glare_linear_rgb,
    eval_direct_scan_reflectance_scalar, eval_negative_profile_hd_scalar,
    eval_paper_profile_density_scalar,
};
use serde::{Deserialize, Serialize};
use spectral_lut::evaluate_exact_41band_reference_rec2020;
pub use spectral_lut::{
    SPECTRAL_41BAND_FULL_VEC4S, SPECTRAL_41BAND_NEG_ONLY_VEC4S, SPLIT_NEG_WIRE_MAX_DENSITY,
    SPLIT_NEG_WIRE_MIN_DENSITY, decode_split_negative_density_wire,
    encode_split_negative_density_wire, evaluate_spectral_emulsion_cascade_cached_rec2020,
    evaluate_spectral_negative_density_41band_rec2020,
    evaluate_spectral_print_from_density_cached_rec2020, pack_spectral_41band_gpu_tail,
    spectral_41band_gpu_tail_key,
};
use wide::f32x8;

use crate::{
    color_science::spectral_filter::{cie_1931_2deg_xyz_wyman_nm, cie_d65_relative_spd_nm},
    constants::{
        CIE_D65_WHITE_XYZ, DEFAULT_HALATION_BOUNCES, ENLARGER_LAMP_TEMP_K,
        HALATION_BOUNCE_DECAY_RHO, HALATION_PRE_SCATTER_L0_WEIGHT, MAX_HALATION_BOUNCES,
        MIN_HALATION_BOUNCES, PLANCK_C2_NM_K, PYRAMID_MAX_OCTAVES, RGB_CHANNELS,
        SPECTRAL_BAND_COUNT, SPECTRAL_MIN_WAVELENGTH_NM, SPECTRAL_STEP_WAVELENGTH_NM,
    },
};

const SIMD_LANES: usize = 8;
const REF_NM_F64: f64 = 560.0;
const PLANCK_LAM_POW: i32 = -5;
const EPS_F64: f64 = 1.0e-15;
const MAX_DICHROIC_CC: f32 = 2.0;
const MIN_PREFLASH_EV: f32 = -16.0;
const MAX_PREFLASH_EV: f32 = 0.0;
const PRINT_EXPOSURE_EV_LIMIT: f32 = 4.0;
/// Disabled sentinel (`-16.0 EV`) below which optical enlarger preflash is inactive.
pub const PREFLASH_DISABLED_EV: f32 = -16.0;
const PREFLASH_ACTIVE_MIN_EV: f32 = -15.5;

// Analytical CMY dye cross-absorption matrix (Cyan->R, Magenta->G, Yellow->B + secondary lobes,
// row-normalized to exact 1.0, integrated under a balanced 3400 K enlarger lamp).
const DYE_CROSS_ROW_R: [f32; RGB_CHANNELS] = [0.90, 0.07, 0.03];
const DYE_CROSS_ROW_G: [f32; RGB_CHANNELS] = [0.10, 0.84, 0.06];
const DYE_CROSS_ROW_B: [f32; RGB_CHANNELS] = [0.04, 0.14, 0.82];

const DYE_CYAN_GAUSS: [(f64, f64, f64); 3] = [
    (652.0, 46.0, 1.00),
    (512.0, 38.0, 0.12),
    (436.0, 32.0, 0.06),
];
const DYE_MAGENTA_GAUSS: [(f64, f64, f64); 2] = [(546.0, 35.0, 1.00), (432.0, 30.0, 0.18)];
const DYE_YELLOW_GAUSS: [(f64, f64, f64); 2] = [(442.0, 33.0, 1.00), (520.0, 28.0, 0.04)];

const MICRO_SCATTER_MAX_FRACTION: f32 = 0.14;
const MICRO_SCATTER_TINT_WEIGHTS: [f32; RGB_CHANNELS] = [1.12, 0.98, 0.90];
const HALATION_APPLY_GAIN: f32 = 0.72;

// Smooth C^1 exponential pre-halation highlight expansion for clipped/SDR frames:
// `x' = x + boost * K * (exp(A * dx) - A * dx - 1)` for `dx = clamp(x - FLOOR, 0, MAX_DX)`.
/// Protected mid-gray linear floor (`0.36`, 1 stop above 18% gray) below which pre-halation
/// highlight boost is exact `0-ULP` identity.
pub const HALATION_HIGHLIGHT_BOOST_FLOOR: f32 = 0.36;
const HALATION_HIGHLIGHT_BOOST_RATE: f32 = 2.40;
const HALATION_HIGHLIGHT_BOOST_SCALE: f32 = 0.95;
const HALATION_HIGHLIGHT_BOOST_MAX_DX: f32 = 1.50;

const fn default_paper_contrast_serde() -> f32 {
    DEFAULT_PAPER_CONTRAST
}

/// Emulsion rendering mode on [`crate::recipe::FilmRecipe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpectralEmulsionMode {
    /// Standard parametric stock H&D curve + `33³` 3D LUT pipeline (default, `0-ULP` compatible).
    #[default]
    Standard = 0,
    /// Real-time analytical negative → `3400 K` enlarger CMY dichroic → print-paper cascade
    /// (supports all `NegativeEmulsionProfile × PrintPaperProfile` pairings, CPU/WGSL 1:1).
    AnalyticalPrintCascade = 1,
    /// Full 41-band (`380..=780 nm`) Beer-Lambert spectral negative → `3400 K` enlarger → print
    /// cascade accelerated via cached `25³` per-stage tetrahedral 3D LUTs.
    Spectral41BandCascade = 2,
}

impl SpectralEmulsionMode {
    /// Returns `true` when either darkroom print cascade (`Analytical` or `Spectral41Band`) is active.
    #[inline]
    #[must_use]
    pub const fn is_analytical_cascade(self) -> bool {
        matches!(
            self,
            Self::AnalyticalPrintCascade | Self::Spectral41BandCascade
        )
    }

    /// Returns `true` when the full 41-band cached Beer-Lambert spectral cascade is selected.
    #[inline]
    #[must_use]
    pub const fn is_full_spectral_41band(self) -> bool {
        matches!(self, Self::Spectral41BandCascade)
    }
}

/// Clean-room darkroom enlarger, negative stock, and RA-4 / fiber print-paper configuration.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpectralEnlargerConfig {
    /// Cyan dichroic filter density (`[0.0, 2.0]`; absorbs red enlarger light -> redder print).
    pub filter_c: f32,
    /// Magenta dichroic filter density (`[0.0, 2.0]`; absorbs green enlarger light -> greener print).
    pub filter_m: f32,
    /// Yellow dichroic filter density (`[0.0, 2.0]`; absorbs blue enlarger light -> bluer print).
    pub filter_y: f32,
    /// Uniform optical paper preflash exposure in EV (`[-16.0, 0.0]`; `<= -15.5` = disabled).
    pub preflash_ev: f32,
    /// Enlarger exposure offset in EV (`[-4.0, 4.0]`; `0.0` = nominal 18% gray anchor).
    pub print_exposure_ev: f32,
    /// Developer exhaustion strength (`[0.0, 1.0]`; default `0.22`).
    pub developer_exhaustion: f32,
    /// Selected color-negative emulsion stock profile (default `BalancedColorNeg`).
    #[serde(default)]
    pub negative_profile: NegativeEmulsionProfile,
    /// Selected darkroom print paper or direct-scan profile (default `StandardPrint`).
    #[serde(default)]
    pub print_paper: PrintPaperProfile,
    /// Mid-gray `D(0)`- and `D_max`-locked print-paper contrast morph (`[0.50, 2.00]`, default `1.0`).
    #[serde(default = "default_paper_contrast_serde")]
    pub paper_contrast: f32,
    /// Subtle print-paper surface glare reflectance fraction (`[0.0, 0.06]`, default `0.0`).
    #[serde(default)]
    pub print_glare: f32,
}

impl Default for SpectralEnlargerConfig {
    fn default() -> Self {
        Self {
            filter_c: 0.0,
            filter_m: 0.0,
            filter_y: 0.0,
            preflash_ev: PREFLASH_DISABLED_EV,
            print_exposure_ev: 0.0,
            developer_exhaustion: DEFAULT_NEG_EXHAUSTION_ETA,
            negative_profile: NegativeEmulsionProfile::BalancedColorNeg,
            print_paper: PrintPaperProfile::StandardPrint,
            paper_contrast: DEFAULT_PAPER_CONTRAST,
            print_glare: 0.0,
        }
    }
}

impl SpectralEnlargerConfig {
    /// Sanitizes all enlarger filtration, profile, contrast, and glare parameters to physical bounds.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let finite_clamp = |v: f32, lo: f32, hi: f32, def: f32| {
            if v.is_finite() { v.clamp(lo, hi) } else { def }
        };
        Self {
            filter_c: finite_clamp(self.filter_c, 0.0, MAX_DICHROIC_CC, 0.0),
            filter_m: finite_clamp(self.filter_m, 0.0, MAX_DICHROIC_CC, 0.0),
            filter_y: finite_clamp(self.filter_y, 0.0, MAX_DICHROIC_CC, 0.0),
            preflash_ev: finite_clamp(
                self.preflash_ev,
                MIN_PREFLASH_EV,
                MAX_PREFLASH_EV,
                PREFLASH_DISABLED_EV,
            ),
            print_exposure_ev: finite_clamp(
                self.print_exposure_ev,
                -PRINT_EXPOSURE_EV_LIMIT,
                PRINT_EXPOSURE_EV_LIMIT,
                0.0,
            ),
            developer_exhaustion: finite_clamp(
                self.developer_exhaustion,
                0.0,
                1.0,
                DEFAULT_NEG_EXHAUSTION_ETA,
            ),
            negative_profile: self.negative_profile,
            print_paper: self.print_paper,
            paper_contrast: finite_clamp(
                self.paper_contrast,
                MIN_PAPER_CONTRAST,
                MAX_PAPER_CONTRAST,
                DEFAULT_PAPER_CONTRAST,
            ),
            print_glare: finite_clamp(self.print_glare, MIN_PRINT_GLARE, MAX_PRINT_GLARE, 0.0),
        }
    }

    #[inline]
    pub(super) fn preflash_linear(self) -> f32 {
        if self.preflash_ev > PREFLASH_ACTIVE_MIN_EV {
            self.preflash_ev
                .clamp(MIN_PREFLASH_EV, MAX_PREFLASH_EV)
                .exp2()
        } else {
            0.0
        }
    }
}

pub(super) struct SpectralDarkroomTables {
    pub(super) neg_sens: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS],
    pub(super) dye_cmy: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS],
    pub(super) enlarger_3400k: [f64; SPECTRAL_BAND_COUNT],
    pub(super) view_d65_xyz: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS],
}

#[inline]
pub(super) fn band_nm(k: usize) -> f64 {
    SPECTRAL_MIN_WAVELENGTH_NM
        + u16::try_from(k).map_or(0.0, f64::from) * SPECTRAL_STEP_WAVELENGTH_NM
}

#[inline]
pub(super) fn gauss_nm(lam: f64, mu: f64, sigma: f64) -> f64 {
    let u = (lam - mu) / sigma;
    (-0.5 * u * u).exp()
}

/// Relative Planckian blackbody spectral power distribution at `temp_k` (e.g. `3400 K` enlarger).
#[must_use]
pub fn planckian_spd_nm(lambda_nm: f64, temp_k: f64) -> f64 {
    let safe_lam = lambda_nm.max(SPECTRAL_MIN_WAVELENGTH_NM);
    let safe_t = temp_k.max(500.0);
    let denom = (PLANCK_C2_NM_K / (safe_lam * safe_t)).exp() - 1.0;
    (safe_lam / REF_NM_F64).powi(PLANCK_LAM_POW) / denom.max(EPS_F64)
}

/// Evaluates the clean-room `3400 K` tungsten-halogen enlarger lamp 41-band SPD (`380..=780 nm`).
#[must_use]
pub fn enlarger_lamp_3400k_spd_41() -> [f64; SPECTRAL_BAND_COUNT] {
    SPECTRAL_DARKROOM_TABLES.enlarger_3400k
}

/// Evaluates the clean-room analytical `[Cyan, Magenta, Yellow]` dye absorption spectra (`41` bands).
#[must_use]
pub fn analytical_cmy_dye_absorption_41() -> [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] {
    SPECTRAL_DARKROOM_TABLES.dye_cmy
}

/// Evaluates the clean-room analytical `[Red, Green, Blue]` negative emulsion sensitivities (`41` bands).
#[must_use]
pub fn analytical_negative_sensitivities_41() -> [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] {
    SPECTRAL_DARKROOM_TABLES.neg_sens
}

pub(super) static SPECTRAL_DARKROOM_TABLES: LazyLock<SpectralDarkroomTables> =
    LazyLock::new(|| {
        let d65: [f64; SPECTRAL_BAND_COUNT] =
            std::array::from_fn(|k| cie_d65_relative_spd_nm(band_nm(k)));
        let base_neg = NegativeEmulsionProfile::BalancedColorNeg.spec();
        let build_neg = |lobes: &[(f64, f64, f64)]| -> [f64; SPECTRAL_BAND_COUNT] {
            let raw: [f64; SPECTRAL_BAND_COUNT] = std::array::from_fn(|k| {
                let lam = band_nm(k);
                d65[k]
                    * lobes
                        .iter()
                        .map(|&(mu, sig, amp)| amp * gauss_nm(lam, mu, sig))
                        .sum::<f64>()
            });
            let norm = raw.iter().sum::<f64>().max(EPS_F64);
            raw.map(|v| v / norm)
        };
        let b_lobe = [(base_neg.neg_b_gauss.0, base_neg.neg_b_gauss.1, 1.0)];
        let neg_sens = [
            build_neg(&base_neg.neg_r_gauss),
            build_neg(&base_neg.neg_g_gauss),
            build_neg(&b_lobe),
        ];

        let build_dye = |lobes: &[(f64, f64, f64)]| -> [f64; SPECTRAL_BAND_COUNT] {
            std::array::from_fn(|k| {
                let lam = band_nm(k);
                lobes
                    .iter()
                    .map(|&(mu, sig, amp)| amp * gauss_nm(lam, mu, sig))
                    .sum::<f64>()
            })
        };
        let dye_cmy = [
            build_dye(&DYE_CYAN_GAUSS),
            build_dye(&DYE_MAGENTA_GAUSS),
            build_dye(&DYE_YELLOW_GAUSS),
        ];

        let raw_lamp: [f64; SPECTRAL_BAND_COUNT] =
            std::array::from_fn(|k| planckian_spd_nm(band_nm(k), ENLARGER_LAMP_TEMP_K));
        let lamp_peak = raw_lamp.iter().copied().fold(EPS_F64, f64::max);
        let enlarger_3400k = raw_lamp.map(|v| v / lamp_peak);

        let raw_xyz: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] = std::array::from_fn(|ch| {
            std::array::from_fn(|k| d65[k] * cie_1931_2deg_xyz_wyman_nm(band_nm(k))[ch])
        });
        let view_d65_xyz: [[f64; SPECTRAL_BAND_COUNT]; RGB_CHANNELS] = std::array::from_fn(|ch| {
            let scale =
                f64::from(CIE_D65_WHITE_XYZ[ch]) / raw_xyz[ch].iter().sum::<f64>().max(EPS_F64);
            raw_xyz[ch].map(|v| v * scale)
        });

        SpectralDarkroomTables {
            neg_sens,
            dye_cmy,
            enlarger_3400k,
            view_d65_xyz,
        }
    });

/// Evaluates the default `BalancedColorNeg` 3-sublayer silver-halide H&D density + developer
/// exhaustion curve at linear exposure `h` (mirrored 1:1 in `darkroom_chemistry.tmpl.wgsl`).
#[inline]
#[must_use]
pub fn eval_negative_sublayer_hd_scalar(h: f32, exhaustion_eta: f32) -> f32 {
    eval_negative_profile_hd_scalar(NegativeEmulsionProfile::BalancedColorNeg, h, exhaustion_eta)
}

/// Evaluates the exact unapproximated 41-band (`380..=780 nm`) spectral negative → `3400 K`
/// Planckian enlarger → CMY dichroic filter + preflash → print paper / direct-scan cascade in
/// `Linear Rec.2020`. For fast O(1) tetrahedral LUT-cached evaluation, prefer
/// [`evaluate_spectral_emulsion_cascade_cached_rec2020`].
#[must_use]
pub fn evaluate_spectral_emulsion_cascade_41band_rec2020(
    scene_rec2020: [f32; RGB_CHANNELS],
    enlarger: &SpectralEnlargerConfig,
) -> [f32; RGB_CHANNELS] {
    evaluate_exact_41band_reference_rec2020(scene_rec2020, enlarger)
}

/// Evaluates the fast real-time analytical negative → `3400 K` enlarger CMY dichroic → print paper
/// (or direct-scan) cascade on one linear RGB pixel (1:1 twin of `apply_spectral_emulsion_cascade_wgsl`).
#[inline]
#[must_use]
pub fn apply_spectral_emulsion_cascade_pixel(
    linear_rgb: [f32; RGB_CHANNELS],
    enlarger: &SpectralEnlargerConfig,
) -> [f32; RGB_CHANNELS] {
    let cfg = enlarger.sanitized();
    let pos = linear_rgb.map(|c| c.max(0.0));
    let neg_m = cfg.negative_profile.spec().sens_matrix;
    let h_neg = [
        neg_m[0][0] * pos[0] + neg_m[0][1] * pos[1] + neg_m[0][2] * pos[2],
        neg_m[1][0] * pos[0] + neg_m[1][1] * pos[1] + neg_m[1][2] * pos[2],
        neg_m[2][0] * pos[0] + neg_m[2][1] * pos[1] + neg_m[2][2] * pos[2],
    ];
    let d_mid = eval_negative_profile_hd_scalar(
        cfg.negative_profile,
        NEG_MID_GRAY_REF,
        cfg.developer_exhaustion,
    );
    let d_neg = [
        eval_negative_profile_hd_scalar(cfg.negative_profile, h_neg[0], cfg.developer_exhaustion)
            + cfg.filter_c,
        eval_negative_profile_hd_scalar(cfg.negative_profile, h_neg[1], cfg.developer_exhaustion)
            + cfg.filter_m,
        eval_negative_profile_hd_scalar(cfg.negative_profile, h_neg[2], cfg.developer_exhaustion)
            + cfg.filter_y,
    ];
    let d_eff = [
        DYE_CROSS_ROW_R[0] * d_neg[0]
            + DYE_CROSS_ROW_R[1] * d_neg[1]
            + DYE_CROSS_ROW_R[2] * d_neg[2]
            - d_mid,
        DYE_CROSS_ROW_G[0] * d_neg[0]
            + DYE_CROSS_ROW_G[1] * d_neg[1]
            + DYE_CROSS_ROW_G[2] * d_neg[2]
            - d_mid,
        DYE_CROSS_ROW_B[0] * d_neg[0]
            + DYE_CROSS_ROW_B[1] * d_neg[1]
            + DYE_CROSS_ROW_B[2] * d_neg[2]
            - d_mid,
    ];
    let print_gain = cfg.print_exposure_ev.exp2();
    if cfg.print_paper.is_direct_scan() {
        return std::array::from_fn(|ch| {
            let inv_trans = (-LN_10 * d_eff[ch]).clamp(-18.0, 18.0).exp();
            eval_direct_scan_reflectance_scalar(inv_trans, print_gain, cfg.paper_contrast)
        });
    }
    let flash = cfg.preflash_linear();
    let d_paper: [f32; RGB_CHANNELS] = std::array::from_fn(|ch| {
        let e_paper = print_gain * (-LN_10 * d_eff[ch]).exp() + flash;
        eval_paper_profile_density_scalar(cfg.print_paper, e_paper, cfg.paper_contrast)
    });
    let paper_spec = cfg.print_paper.spec();
    let pm = paper_spec.print_dye_matrix;
    let d_view = [
        pm[0][0] * d_paper[0] + pm[0][1] * d_paper[1] + pm[0][2] * d_paper[2],
        pm[1][0] * d_paper[0] + pm[1][1] * d_paper[1] + pm[1][2] * d_paper[2],
        pm[2][0] * d_paper[0] + pm[2][1] * d_paper[1] + pm[2][2] * d_paper[2],
    ];
    let raw_refl = std::array::from_fn(|ch| (-LN_10 * d_view[ch]).exp().clamp(0.0, 1.0));
    apply_print_glare_linear_rgb(raw_refl, paper_spec.base_tint_rgb, cfg.print_glare)
}

/// Dispatches a single linear pixel through either the real-time analytical print cascade or the
/// cached 41-band Beer-Lambert spectral cascade according to `mode`.
#[inline]
#[must_use]
pub fn apply_spectral_emulsion_mode_pixel(
    linear_rgb: [f32; RGB_CHANNELS],
    mode: SpectralEmulsionMode,
    enlarger: &SpectralEnlargerConfig,
) -> [f32; RGB_CHANNELS] {
    if mode.is_full_spectral_41band() {
        evaluate_spectral_emulsion_cascade_cached_rec2020(linear_rgb, enlarger)
    } else {
        apply_spectral_emulsion_cascade_pixel(linear_rgb, enlarger)
    }
}

/// `wide::f32x8` 8-pixel SIMD twin of [`apply_spectral_emulsion_cascade_pixel`].
#[inline]
#[must_use]
pub fn apply_spectral_emulsion_cascade_block_simd(
    linear_rgb: [f32x8; RGB_CHANNELS],
    enlarger: &SpectralEnlargerConfig,
) -> [f32x8; RGB_CHANNELS] {
    let cfg = enlarger.sanitized();
    let pos = linear_rgb.map(|c| c.max(f32x8::ZERO));
    let dot_row = |row: [f32; 3], v: [f32x8; 3]| {
        f32x8::splat(row[0]) * v[0] + f32x8::splat(row[1]) * v[1] + f32x8::splat(row[2]) * v[2]
    };
    let neg_m = cfg.negative_profile.spec().sens_matrix;
    let h_neg = [
        dot_row(neg_m[0], pos),
        dot_row(neg_m[1], pos),
        dot_row(neg_m[2], pos),
    ];
    let d_mid = f32x8::splat(eval_negative_profile_hd_scalar(
        cfg.negative_profile,
        NEG_MID_GRAY_REF,
        cfg.developer_exhaustion,
    ));
    let d_neg = [
        eval_negative_profile_hd_simd(cfg.negative_profile, h_neg[0], cfg.developer_exhaustion)
            + f32x8::splat(cfg.filter_c),
        eval_negative_profile_hd_simd(cfg.negative_profile, h_neg[1], cfg.developer_exhaustion)
            + f32x8::splat(cfg.filter_m),
        eval_negative_profile_hd_simd(cfg.negative_profile, h_neg[2], cfg.developer_exhaustion)
            + f32x8::splat(cfg.filter_y),
    ];
    let d_eff = [
        dot_row(DYE_CROSS_ROW_R, d_neg) - d_mid,
        dot_row(DYE_CROSS_ROW_G, d_neg) - d_mid,
        dot_row(DYE_CROSS_ROW_B, d_neg) - d_mid,
    ];
    let neg_ln10 = f32x8::splat(-LN_10);
    let print_gain = cfg.print_exposure_ev.exp2();
    if cfg.print_paper.is_direct_scan() {
        let lo_e = f32x8::splat(-18.0);
        let hi_e = f32x8::splat(18.0);
        return std::array::from_fn(|ch| {
            let inv_trans = (neg_ln10 * d_eff[ch]).max(lo_e).min(hi_e).exp();
            eval_direct_scan_reflectance_simd(inv_trans, print_gain, cfg.paper_contrast)
        });
    }
    let gain_v = f32x8::splat(print_gain);
    let flash_v = f32x8::splat(cfg.preflash_linear());
    let d_paper: [f32x8; RGB_CHANNELS] = std::array::from_fn(|ch| {
        eval_paper_profile_density_simd(
            cfg.print_paper,
            gain_v * (neg_ln10 * d_eff[ch]).exp() + flash_v,
            cfg.paper_contrast,
        )
    });
    let paper_spec = cfg.print_paper.spec();
    let pm = paper_spec.print_dye_matrix;
    let d_view = [
        dot_row(pm[0], d_paper),
        dot_row(pm[1], d_paper),
        dot_row(pm[2], d_paper),
    ];
    let g_v = f32x8::splat(cfg.print_glare);
    let keep_v = f32x8::splat(1.0 - cfg.print_glare);
    std::array::from_fn(|ch| {
        let tinted = ((neg_ln10 * d_view[ch]).exp() * f32x8::splat(paper_spec.base_tint_rgb[ch]))
            .max(f32x8::ZERO)
            .min(f32x8::ONE);
        if cfg.print_glare > 0.0 {
            (keep_v * tinted + g_v).max(f32x8::ZERO).min(f32x8::ONE)
        } else {
            tinted
        }
    })
}

/// Applies the analytical spectral emulsion → enlarger → print cascade in place via `wide::f32x8`.
pub fn apply_spectral_emulsion_cascade_plane_simd(
    plane: &mut [[f32; RGB_CHANNELS]],
    enlarger: &SpectralEnlargerConfig,
) {
    let (chunks, rem) = plane.as_chunks_mut::<SIMD_LANES>();
    for chunk in chunks {
        let r = f32x8::from(std::array::from_fn(|i| chunk[i][0]));
        let g = f32x8::from(std::array::from_fn(|i| chunk[i][1]));
        let b = f32x8::from(std::array::from_fn(|i| chunk[i][2]));
        let [or, og, ob] = apply_spectral_emulsion_cascade_block_simd([r, g, b], enlarger);
        let (ra, ga, ba) = (or.to_array(), og.to_array(), ob.to_array());
        for i in 0..SIMD_LANES {
            chunk[i] = [ra[i], ga[i], ba[i]];
        }
    }
    for px in rem {
        *px = apply_spectral_emulsion_cascade_pixel(*px, enlarger);
    }
}

/// Smooth `C¹` exponential pre-halation highlight irradiance expansion for clipped / SDR inputs:
/// `f(x) = x + boost * K * (exp(A * dx) - A * dx - 1)` with `dx = max(x - FLOOR, 0)`.
///
/// Satisfies `f(FLOOR) == FLOOR` and `f'(FLOOR) == 1.0` continuously (zero kink across the
/// threshold), exact `0-ULP` identity whenever `boost <= 0.0` or `x <= FLOOR`, and restores
/// plausible pre-clip specular energy so clipped JPEG/SDR highlights bloom naturally through
/// optical mist and multi-bounce halation (mirrored 1:1 in `multiscale_pyramid.tmpl.wgsl`).
#[inline]
#[must_use]
pub fn apply_pre_halation_highlight_boost_scalar(linear_val: f32, boost: f32) -> f32 {
    if !boost.is_finite()
        || boost <= 0.0
        || !linear_val.is_finite()
        || linear_val <= HALATION_HIGHLIGHT_BOOST_FLOOR
    {
        return linear_val;
    }
    let b = boost.clamp(0.0, 1.0);
    let dx =
        (linear_val - HALATION_HIGHLIGHT_BOOST_FLOOR).clamp(0.0, HALATION_HIGHLIGHT_BOOST_MAX_DX);
    let adx = HALATION_HIGHLIGHT_BOOST_RATE * dx;
    let extra = b * HALATION_HIGHLIGHT_BOOST_SCALE * (adx.exp() - adx - 1.0);
    linear_val + extra.max(0.0)
}

/// Channel-wise `C¹` exponential pre-halation highlight irradiance expansion on linear `[R, G, B]`.
#[inline]
#[must_use]
pub fn apply_pre_halation_highlight_boost_rgb(
    linear_rgb: [f32; RGB_CHANNELS],
    boost: f32,
) -> [f32; RGB_CHANNELS] {
    if !boost.is_finite() || boost <= 0.0 {
        return linear_rgb;
    }
    linear_rgb.map(|ch| apply_pre_halation_highlight_boost_scalar(ch, boost))
}

/// Applies flux-conserving emulsion turbidity pre-halation micro-scatter between `raw_rgb` and its
/// tight local Gaussian surround `micro_blur_rgb` (wavelength-dependent sub-pixel halide scatter).
#[inline]
#[must_use]
pub fn apply_pre_halation_micro_scatter_pixel(
    raw_rgb: [f32; RGB_CHANNELS],
    micro_blur_rgb: [f32; RGB_CHANNELS],
    amount: f32,
) -> [f32; RGB_CHANNELS] {
    if !amount.is_finite() || amount <= 0.0 {
        return raw_rgb;
    }
    let base = amount.clamp(0.0, 1.0) * MICRO_SCATTER_MAX_FRACTION;
    std::array::from_fn(|c| {
        let s = (base * MICRO_SCATTER_TINT_WEIGHTS[c]).clamp(0.0, 0.5);
        ((1.0 - s) * raw_rgb[c].max(0.0) + s * micro_blur_rgb[c].max(0.0)).max(0.0)
    })
}

/// Computes normalized multi-bounce halation octave weights (`L0..=L6`) for `bounces` (`1..=6`)
/// with geometric decay `rho` ([`HALATION_BOUNCE_DECAY_RHO`]) and optional `L0` pre-halation
/// micro-scatter (`include_pre_scatter`), summing to exact `1.0`.
#[must_use]
pub fn compute_multibounce_halation_weights(
    bounces: u32,
    rho: f32,
    include_pre_scatter: bool,
) -> [f32; PYRAMID_MAX_OCTAVES] {
    let b = bounces.clamp(MIN_HALATION_BOUNCES, MAX_HALATION_BOUNCES) as usize;
    let safe_rho = if rho.is_finite() {
        rho.clamp(0.05, 0.98)
    } else {
        HALATION_BOUNCE_DECAY_RHO
    };
    let mut weights = [0.0_f32; PYRAMID_MAX_OCTAVES];
    let l0_w = if include_pre_scatter {
        HALATION_PRE_SCATTER_L0_WEIGHT
    } else {
        0.0
    };
    weights[0] = l0_w;
    let bounce_budget = 1.0 - l0_w;
    let mut geom_sum = 0.0_f32;
    let mut term = 1.0_f32;
    for slot in weights.iter_mut().skip(1).take(b) {
        *slot = term;
        geom_sum += term;
        term *= safe_rho;
    }
    let inv = bounce_budget / geom_sum.max(EXPOSURE_FLOOR);
    let mut total = weights[0];
    for slot in weights.iter_mut().skip(1).take(b) {
        *slot *= inv;
        total += *slot;
    }
    weights[1] += 1.0 - total;
    weights
}

/// Returns `true` when `(bounces, energy_conserving)` matches the legacy 3-bounce halation default.
#[inline]
#[must_use]
pub const fn is_legacy_default_halation(bounces: u32, energy_conserving: bool) -> bool {
    bounces == DEFAULT_HALATION_BOUNCES && !energy_conserving
}

/// Evaluates the energy-conserving multi-bounce halation blend `(raw + hs * hal) / (1.0 + hs)` on
/// a single linear RGB pixel (mirrored 1:1 in `multiscale_pyramid.tmpl.wgsl` `PASS_MODE == 3`).
#[inline]
#[must_use]
pub fn apply_energy_conserving_halation_pixel(
    raw_linear: [f32; RGB_CHANNELS],
    hal_scalar: f32,
    halation_amount: f32,
    halation_tint: [f32; RGB_CHANNELS],
) -> [f32; RGB_CHANNELS] {
    if !halation_amount.is_finite() || halation_amount <= 0.0 {
        return raw_linear;
    }
    let h = hal_scalar.max(0.0);
    let base_s = halation_amount.clamp(0.0, 1.0) * HALATION_APPLY_GAIN;
    std::array::from_fn(|c| {
        let hs = (base_s * halation_tint[c].max(0.0)).max(0.0);
        ((raw_linear[c] + hs * h) / (1.0 + hs)).max(0.0)
    })
}
