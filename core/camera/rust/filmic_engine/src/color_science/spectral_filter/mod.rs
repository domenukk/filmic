//! Clean-room 41-band (`380..=780 nm`, `10 nm` step) spectral optical glass filter integration:
//! Wyman-Sloan-Shirley (2013) CIE 1931 2-degree CMFs, CIE D65 SPD, exact dual-CMF reflectance
//! basis (`RGB -> spectrum -> XYZ -> RGB` identity), smooth non-linear algebraic-sigmoid spectral
//! upsampling (narrow peaks for high-purity emitters, broad SPDs for low-purity surfaces),
//! [`SpectralCustomFilter`] (`Bandpass`/`Shortpass`/`Longpass`/`Notch`), and purity-gated
//! narrowband rejection (`589 nm` sodium notch + custom notch/bandpass, scalar + `wide::f32x8`).

use std::sync::LazyLock;

mod upsample;

use serde::{Deserialize, Serialize};
pub use upsample::{
    SODIUM_CHROMA_INV_VAR, SODIUM_NOTCH_ATTEN, SODIUM_PURITY_ONSET, SODIUM_PURITY_SPAN,
    apply_narrowband_custom_filter_rec2020, apply_narrowband_custom_filter_rec2020_in_place_simd,
    apply_narrowband_sodium_notch_rec2020, apply_narrowband_sodium_notch_rec2020_in_place_simd,
    apply_spectral_transmittance_41_nonlinear_rec2020, monochromatic_rec2020_chromaticity_nm,
    reflectance_41_to_rgb_rec709, reflectance_41_to_rgb_rec2020, rgb_to_reflectance_41_rec709,
    rgb_to_reflectance_41_rec2020, rgb_to_spectral_sigmoid_41_rec709,
    rgb_to_spectral_sigmoid_41_rec2020, sodium_589_rec2020_chromaticity,
};

use crate::{
    color_science::working_space::mat3_mul_vec3,
    constants::{
        CIE_D65_COLOR_TEMP_K, CIE_D65_WHITE_XYZ, COLOR_MATRIX_LEN, CUSTOM_SPECTRAL_MAX_NM,
        CUSTOM_SPECTRAL_MAX_ROLL_NM, CUSTOM_SPECTRAL_MIN_NM, CUSTOM_SPECTRAL_MIN_ROLL_NM, LUMA_B,
        LUMA_G, LUMA_R, MONO_FILTER_REC2020_GREEN_WEIGHTS, MONO_FILTER_REC2020_NONE_WEIGHTS,
        MONO_FILTER_REC2020_ORANGE_WEIGHTS, MONO_FILTER_REC2020_RED_WEIGHTS,
        MONO_FILTER_REC2020_YELLOW_WEIGHTS, PLANCK_C2_NM_K, REC2020_LUMA_B, REC2020_LUMA_G,
        REC2020_LUMA_R, RGB_CHANNELS, RGBA_CHANNELS, SPECTRAL_BAND_COUNT,
        SPECTRAL_MIN_WAVELENGTH_NM, SPECTRAL_STEP_WAVELENGTH_NM, XYZ_D65_TO_REC2020,
        XYZ_D65_TO_SRGB,
    },
    recipe::{FilmRecipe, MonoContrastFilter},
};

const FILTER_COUNT: usize = 10;
pub(super) const SPACE_REC709: usize = 0;
pub(super) const SPACE_REC2020: usize = 1;
pub(super) const DET_EPS_F64: f64 = 1.0e-15;
pub(super) const HALF_F64: f64 = 0.5;
pub(super) const ONE_F64: f64 = 1.0;
pub(super) const ZERO_F64: f64 = 0.0;
const REF_NM_F64: f64 = 560.0;
const PLANCK_LAM_POW: i32 = -5;

const CUSTOM_NARROWBAND_MIN_INV_VAR: f32 = 18.0;
const CUSTOM_NARROWBAND_MAX_INV_VAR: f32 = 140.0;
const CUSTOM_NARROWBAND_WIDTH_REF_NM: f32 = 1800.0;
const CUSTOM_ACTIVE_EPS: f32 = 1.0e-5;
const DEFAULT_CUSTOM_LO_NM: f32 = 573.0;
const DEFAULT_CUSTOM_HI_NM: f32 = 605.0;
const DEFAULT_CUSTOM_ROLL_NM: f32 = 8.0;
const DEFAULT_CUSTOM_FLOOR: f32 = 0.10;

const WSS_X: [(f64, f64, f64, f64); 3] = [
    (0.362, 442.0, 0.0624, 0.0374),
    (1.056, 599.8, 0.0264, 0.0323),
    (-0.065, 501.1, 0.0490, 0.0382),
];
const WSS_Y: [(f64, f64, f64, f64); 2] = [
    (0.821, 568.8, 0.0213, 0.0247),
    (0.286, 530.9, 0.0613, 0.0322),
];
const WSS_Z: [(f64, f64, f64, f64); 2] = [
    (1.217, 437.0, 0.0845, 0.0278),
    (0.681, 459.0, 0.0385, 0.0725),
];

const W8_P: (f64, f64, f64) = (495.0, 18.0, 0.06);
const W21_P: (f64, f64, f64) = (548.0, 18.0, 0.05);
const W25_P: (f64, f64, f64) = (582.0, 16.0, 0.04);
const W11_P: (f64, f64, f64, f64) = (490.0, 580.0, 22.0, 0.12);
const YG_P: (f64, f64, f64, f64) = (485.0, 625.0, 28.0, 0.24);
const ORTHO_P: (f64, f64, f64) = (580.0, 12.0, 0.01);
const ORTHO550_P: (f64, f64, f64) = (550.0, 11.0, 0.008);
const W47_P: (f64, f64, f64) = (495.0, 18.0, 0.02);
const DIDYM_P: (f64, f64, f64, f64) = (589.0, 16.0, 6.0, 0.90);

/// Physical optical glass filtration profiles integrated across `380..=780 nm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpectralGlassFilter {
    #[default]
    None = 0,
    Wratten8Yellow = 1,
    Wratten21Orange = 2,
    Wratten25Red = 3,
    Wratten11Green = 4,
    Orthochromatic580 = 5,
    Wratten47Blue = 6,
    DidymiumSodiumNotch = 7,
    Orthochromatic550 = 8,
    YellowGreenFoliage = 9,
}

/// Spectral transmittance envelope topology for [`SpectralCustomFilter`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum SpectralFilterShape {
    /// Passes wavelengths between `lo_nm` and `hi_nm`, attenuating outside to `floor`.
    #[default]
    Bandpass = 0,
    /// Passes short wavelengths below `hi_nm`, blocking long wavelengths above `hi_nm`.
    Shortpass = 1,
    /// Passes long wavelengths above `lo_nm`, blocking short wavelengths below `lo_nm`.
    Longpass = 2,
    /// Attenuates a rejection band between `lo_nm` and `hi_nm` down to `floor`, passing elsewhere.
    Notch = 3,
}

/// Parametric 41-band (`380..=780 nm`) custom optical glass filter specification.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SpectralCustomFilter {
    /// Envelope topology (`Bandpass`, `Shortpass`, `Longpass`, or `Notch`).
    pub shape: SpectralFilterShape,
    /// Lower transition wavelength in nanometers (`380.0..=780.0`).
    pub lo_nm: f32,
    /// Upper transition wavelength in nanometers (`380.0..=780.0`).
    pub hi_nm: f32,
    /// Lower transition roll-off width in nanometers (`2.0..=120.0`).
    pub lo_roll_nm: f32,
    /// Upper transition roll-off width in nanometers (`2.0..=120.0`).
    pub hi_roll_nm: f32,
    /// Stop-band minimum transmittance floor (`0.0..=1.0`).
    pub floor: f32,
    /// Filter blend strength (`0.0..=1.0`; `<= 0.0` is exact identity).
    pub strength: f32,
    /// When `true`, normalizes filter gain to preserve CIE D65 neutral luminance (`1.0`).
    pub compensate_exposure: bool,
}

impl Default for SpectralCustomFilter {
    fn default() -> Self {
        Self {
            shape: SpectralFilterShape::Notch,
            lo_nm: DEFAULT_CUSTOM_LO_NM,
            hi_nm: DEFAULT_CUSTOM_HI_NM,
            lo_roll_nm: DEFAULT_CUSTOM_ROLL_NM,
            hi_roll_nm: DEFAULT_CUSTOM_ROLL_NM,
            floor: DEFAULT_CUSTOM_FLOOR,
            strength: 0.0,
            compensate_exposure: true,
        }
    }
}

/// Non-linear purity-gated narrowband spectral rejection parameters mirrored 1:1 on GPU WGSL
/// (`color_science.tmpl.wgsl`) and CPU `wide::f32x8` SIMD.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NarrowbandSpectralParams {
    /// Target monochromatic chromaticity `[r, g, b]` (`r + g + b == 1`) in `Linear Rec.2020`.
    pub target_chroma_rec2020: [f32; RGB_CHANNELS],
    /// Gaussian inverse variance over Rec.2020 simplex distance squared (`55.0` for `589 nm`).
    pub chroma_inv_var: f32,
    /// Normalized rejection/pass strength in `[0.0, 1.0]`.
    pub strength: f32,
    /// When `true`, acts as a narrowband bandpass (attenuating off-band pure colors);
    /// when `false`, acts as a narrowband notch (attenuating on-band pure emitters).
    pub is_bandpass: bool,
}

type BandMat3 = [[f64; SPECTRAL_BAND_COUNT]; 3];
type DualBasis = [[f64; 3]; SPECTRAL_BAND_COUNT];

#[derive(Clone, Copy)]
pub(super) struct DualCmfSpace {
    pub(super) s_mat: BandMat3,
    pub(super) phi: DualBasis,
    pub(super) luma: [f64; 3],
    pub(super) rgb_to_xyz: [[f64; 3]; 3],
    pub(super) xyz_to_rgb: [[f64; 3]; 3],
}

#[derive(Clone, Copy)]
struct FilterEntry {
    mats: [[[f32; RGB_CHANNELS]; RGB_CHANNELS]; 2],
    monos: [[f32; RGB_CHANNELS]; 2],
}

pub(super) struct SpectralTables {
    pub(super) band_chroma_rec2020: [[f64; RGB_CHANNELS]; SPECTRAL_BAND_COUNT],
    pub(super) spaces: [DualCmfSpace; 2],
    entries: [FilterEntry; FILTER_COUNT],
}

fn wss_lobe(lam: f64, (amp, mu, tau_lo, tau_hi): (f64, f64, f64, f64)) -> f64 {
    let u = (lam - mu) * if lam < mu { tau_lo } else { tau_hi };
    amp * (-HALF_F64 * u * u).exp()
}

#[must_use]
pub fn cie_1931_2deg_xyz_wyman_nm(lambda_nm: f64) -> [f64; RGB_CHANNELS] {
    [
        WSS_X.iter().map(|&p| wss_lobe(lambda_nm, p)).sum(),
        WSS_Y.iter().map(|&p| wss_lobe(lambda_nm, p)).sum(),
        WSS_Z.iter().map(|&p| wss_lobe(lambda_nm, p)).sum(),
    ]
}

#[must_use]
pub fn cie_d65_relative_spd_nm(lambda_nm: f64) -> f64 {
    let safe_lam = lambda_nm.max(SPECTRAL_MIN_WAVELENGTH_NM);
    let denom = (PLANCK_C2_NM_K / (safe_lam * CIE_D65_COLOR_TEMP_K)).exp() - ONE_F64;
    (safe_lam / REF_NM_F64).powi(PLANCK_LAM_POW) / denom.max(DET_EPS_F64)
}

pub(super) fn band_nm(k: usize) -> f64 {
    SPECTRAL_MIN_WAVELENGTH_NM
        + u16::try_from(k).map_or(ZERO_F64, f64::from) * SPECTRAL_STEP_WAVELENGTH_NM
}

pub(super) fn invert_mat3_f64(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let adj: [[f64; 3]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            let (r1, r2, c1, c2) = ((r + 1) % 3, (r + 2) % 3, (c + 1) % 3, (c + 2) % 3);
            m[c1][r1] * m[c2][r2] - m[c1][r2] * m[c2][r1]
        })
    });
    let det = m[0][0] * adj[0][0] + m[0][1] * adj[1][0] + m[0][2] * adj[2][0];
    let inv_det = if det.abs() > DET_EPS_F64 {
        ONE_F64 / det
    } else {
        ZERO_F64
    };
    adj.map(|row| row.map(|v| v * inv_det))
}

fn build_space(
    xyz_to_rgb_f32: [[f32; 3]; 3],
    luma_f32: [f32; 3],
    c_xyz: &BandMat3,
) -> DualCmfSpace {
    let xyz_to_rgb = xyz_to_rgb_f32.map(|row| row.map(f64::from));
    let rgb_to_xyz = invert_mat3_f64(xyz_to_rgb);
    let luma_raw = luma_f32.map(f64::from);
    let luma = luma_raw.map(|v| v / luma_raw.iter().sum::<f64>().max(DET_EPS_F64));
    let s_mat: BandMat3 = std::array::from_fn(|ch| {
        let raw: [f64; SPECTRAL_BAND_COUNT] =
            std::array::from_fn(|k| (0..3).map(|i| xyz_to_rgb[ch][i] * c_xyz[i][k]).sum());
        let inv_sum = ONE_F64 / raw.iter().sum::<f64>().max(DET_EPS_F64);
        raw.map(|v| v * inv_sum)
    });
    let gram: [[f64; 3]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            (0..SPECTRAL_BAND_COUNT)
                .map(|k| s_mat[r][k] * s_mat[c][k])
                .sum()
        })
    });
    let gram_inv = invert_mat3_f64(gram);
    let phi = std::array::from_fn(|k| {
        let p0: [f64; 3] =
            std::array::from_fn(|j| (0..3).map(|i| s_mat[i][k] * gram_inv[i][j]).sum());
        let err = ONE_F64 - p0.iter().sum::<f64>();
        std::array::from_fn(|j| p0[j] + err * luma[j])
    });
    DualCmfSpace {
        s_mat,
        phi,
        luma,
        rgb_to_xyz,
        xyz_to_rgb,
    }
}

#[expect(clippy::cast_possible_truncation, reason = "normalized f64 fits f32")]
fn integrate_filter_with_comp(
    trans: &[f64; SPECTRAL_BAND_COUNT],
    sp: &DualCmfSpace,
    compensate_exposure: bool,
) -> ([[f32; 3]; 3], [f32; 3]) {
    let m_raw: [[f64; 3]; 3] = std::array::from_fn(|r| {
        std::array::from_fn(|c| {
            (0..SPECTRAL_BAND_COUNT)
                .map(|k| trans[k] * sp.s_mat[r][k] * sp.phi[k][c])
                .sum()
        })
    });
    let factor = if compensate_exposure {
        ONE_F64
            / (0..3)
                .map(|r| sp.luma[r] * m_raw[r].iter().sum::<f64>())
                .sum::<f64>()
                .max(DET_EPS_F64)
    } else {
        ONE_F64
    };
    let m_norm = m_raw.map(|row| row.map(|v| v * factor));
    let raw_w: [f64; 3] = std::array::from_fn(|c| {
        (0..3)
            .map(|r| sp.luma[r] * m_norm[r][c])
            .sum::<f64>()
            .max(ZERO_F64)
    });
    let w_sum = raw_w.iter().sum::<f64>().max(DET_EPS_F64);
    let mut w_f32 = raw_w.map(|v| (v / w_sum) as f32);
    w_f32[1] += 1.0_f32 - (w_f32[0] + w_f32[1] + w_f32[2]);
    (m_norm.map(|row| row.map(|v| v as f32)), w_f32)
}

fn integrate_filter(
    trans: &[f64; SPECTRAL_BAND_COUNT],
    sp: &DualCmfSpace,
) -> ([[f32; 3]; 3], [f32; 3]) {
    integrate_filter_with_comp(trans, sp, true)
}

pub(super) static SPECTRAL_TABLES: LazyLock<SpectralTables> = LazyLock::new(|| {
    let raw_xyz: BandMat3 = std::array::from_fn(|ch| {
        std::array::from_fn(|k| {
            cie_d65_relative_spd_nm(band_nm(k)) * cie_1931_2deg_xyz_wyman_nm(band_nm(k))[ch]
        })
    });
    let c_xyz: BandMat3 = std::array::from_fn(|ch| {
        let scale =
            f64::from(CIE_D65_WHITE_XYZ[ch]) / raw_xyz[ch].iter().sum::<f64>().max(DET_EPS_F64);
        raw_xyz[ch].map(|v| v * scale)
    });
    let band_chroma_rec2020: [[f64; RGB_CHANNELS]; SPECTRAL_BAND_COUNT] =
        std::array::from_fn(|k| {
            let xyz = cie_1931_2deg_xyz_wyman_nm(band_nm(k));
            let rgb_pos: [f64; RGB_CHANNELS] = std::array::from_fn(|r| {
                let m = XYZ_D65_TO_REC2020[r];
                (f64::from(m[0]) * xyz[0] + f64::from(m[1]) * xyz[1] + f64::from(m[2]) * xyz[2])
                    .max(ZERO_F64)
            });
            let sum = (rgb_pos[0] + rgb_pos[1] + rgb_pos[2]).max(DET_EPS_F64);
            [rgb_pos[0] / sum, rgb_pos[1] / sum, rgb_pos[2] / sum]
        });
    let spaces = [
        (XYZ_D65_TO_SRGB, [LUMA_R, LUMA_G, LUMA_B]),
        (
            XYZ_D65_TO_REC2020,
            [REC2020_LUMA_R, REC2020_LUMA_G, REC2020_LUMA_B],
        ),
    ]
    .map(|(m, l)| build_space(m, l, &c_xyz));
    let entries = SpectralGlassFilter::ALL.map(|flt| {
        let t = flt.transmittance_41();
        let [(m709, w709), (m2020, w2020)] =
            std::array::from_fn(|s| integrate_filter(&t, &spaces[s]));
        FilterEntry {
            mats: [m709, m2020],
            monos: [w709, w2020],
        }
    });
    SpectralTables {
        band_chroma_rec2020,
        spaces,
        entries,
    }
});

fn smooth_pass(lam: f64, (cut, width, floor): (f64, f64, f64), sign: f64) -> f64 {
    floor + (ONE_F64 - floor) * HALF_F64 * (ONE_F64 + sign * ((lam - cut) / width).tanh())
}

fn smooth_band(lam: f64, lo: f64, hi: f64, w: f64) -> f64 {
    HALF_F64 * (ONE_F64 + ((lam - lo) / w).tanh()) * HALF_F64 * (ONE_F64 - ((lam - hi) / w).tanh())
}

fn smooth_band_asym(lam: f64, lo: f64, hi: f64, lo_roll: f64, hi_roll: f64) -> f64 {
    HALF_F64
        * (ONE_F64 + ((lam - lo) / lo_roll).tanh())
        * HALF_F64
        * (ONE_F64 - ((lam - hi) / hi_roll).tanh())
}

impl SpectralCustomFilter {
    /// Sanitizes wavelength, roll-off, floor, and strength bounds.
    #[must_use]
    pub fn sanitized(self) -> Self {
        let lo_raw = if self.lo_nm.is_finite() {
            self.lo_nm
                .clamp(CUSTOM_SPECTRAL_MIN_NM, CUSTOM_SPECTRAL_MAX_NM)
        } else {
            DEFAULT_CUSTOM_LO_NM
        };
        let hi_raw = if self.hi_nm.is_finite() {
            self.hi_nm
                .clamp(CUSTOM_SPECTRAL_MIN_NM, CUSTOM_SPECTRAL_MAX_NM)
        } else {
            DEFAULT_CUSTOM_HI_NM
        };
        let (lo_nm, hi_nm) = if lo_raw <= hi_raw {
            (lo_raw, hi_raw)
        } else {
            (hi_raw, lo_raw)
        };
        let lo_roll_nm = if self.lo_roll_nm.is_finite() {
            self.lo_roll_nm
                .clamp(CUSTOM_SPECTRAL_MIN_ROLL_NM, CUSTOM_SPECTRAL_MAX_ROLL_NM)
        } else {
            DEFAULT_CUSTOM_ROLL_NM
        };
        let hi_roll_nm = if self.hi_roll_nm.is_finite() {
            self.hi_roll_nm
                .clamp(CUSTOM_SPECTRAL_MIN_ROLL_NM, CUSTOM_SPECTRAL_MAX_ROLL_NM)
        } else {
            DEFAULT_CUSTOM_ROLL_NM
        };
        let floor = if self.floor.is_finite() {
            self.floor.clamp(0.0, 1.0)
        } else {
            DEFAULT_CUSTOM_FLOOR
        };
        let strength = if self.strength.is_finite() {
            self.strength.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            shape: self.shape,
            lo_nm,
            hi_nm,
            lo_roll_nm,
            hi_roll_nm,
            floor,
            strength,
            compensate_exposure: self.compensate_exposure,
        }
    }

    /// Returns `true` when filter strength is finite and strictly positive.
    #[inline]
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.strength.is_finite() && self.strength > CUSTOM_ACTIVE_EPS
    }

    /// Evaluates continuous transmittance in `[0.0, 1.0]` at `wavelength_nm`.
    #[must_use]
    pub fn transmittance_nm(&self, wavelength_nm: f64) -> f64 {
        let c = self.sanitized();
        if c.strength <= CUSTOM_ACTIVE_EPS {
            return ONE_F64;
        }
        let lo = f64::from(c.lo_nm);
        let hi = f64::from(c.hi_nm);
        let lr = f64::from(c.lo_roll_nm);
        let hr = f64::from(c.hi_roll_nm);
        let fl = f64::from(c.floor);
        let raw_t = match c.shape {
            SpectralFilterShape::Longpass => smooth_pass(wavelength_nm, (lo, lr, fl), ONE_F64),
            SpectralFilterShape::Shortpass => smooth_pass(wavelength_nm, (hi, hr, fl), -ONE_F64),
            SpectralFilterShape::Bandpass => {
                let ctr = HALF_F64 * (lo + hi);
                let pk = smooth_band_asym(ctr, lo, hi, lr, hr).max(DET_EPS_F64);
                fl + (ONE_F64 - fl) * (smooth_band_asym(wavelength_nm, lo, hi, lr, hr) / pk)
            }
            SpectralFilterShape::Notch => {
                let ctr = HALF_F64 * (lo + hi);
                let pk = smooth_band_asym(ctr, lo, hi, lr, hr).max(DET_EPS_F64);
                (ONE_F64 - (ONE_F64 - fl) * (smooth_band_asym(wavelength_nm, lo, hi, lr, hr) / pk))
                    .clamp(ZERO_F64, ONE_F64)
            }
        };
        let s = f64::from(c.strength);
        (ONE_F64 + s * (raw_t - ONE_F64)).clamp(ZERO_F64, ONE_F64)
    }

    /// Evaluates the 41-band (`380..=780 nm`, `10 nm` step) spectral transmittance vector.
    #[must_use]
    pub fn transmittance_41(&self) -> [f64; SPECTRAL_BAND_COUNT] {
        std::array::from_fn(|k| self.transmittance_nm(band_nm(k)))
    }

    /// Computes the integrated `3×3` filter matrix in `Linear Rec.2020 (D65)`.
    #[must_use]
    pub fn spectral_filter_matrix_rec2020(&self) -> [[f32; RGB_CHANNELS]; RGB_CHANNELS] {
        let c = self.sanitized();
        integrate_filter_with_comp(
            &c.transmittance_41(),
            &SPECTRAL_TABLES.spaces[SPACE_REC2020],
            c.compensate_exposure,
        )
        .0
    }

    /// Computes the integrated `3×3` filter matrix in `Linear Rec.709 (D65)`.
    #[must_use]
    pub fn spectral_filter_matrix_rec709(&self) -> [[f32; RGB_CHANNELS]; RGB_CHANNELS] {
        let c = self.sanitized();
        integrate_filter_with_comp(
            &c.transmittance_41(),
            &SPECTRAL_TABLES.spaces[SPACE_REC709],
            c.compensate_exposure,
        )
        .0
    }

    /// Computes non-linear narrowband rejection parameters for `Notch` and `Bandpass` custom
    /// filters (`None` for broad `Longpass`/`Shortpass` or inactive strength).
    #[must_use]
    pub fn narrowband_params_rec2020(&self) -> Option<NarrowbandSpectralParams> {
        let c = self.sanitized();
        if !c.is_active() {
            return None;
        }
        let is_bandpass = match c.shape {
            SpectralFilterShape::Notch => false,
            SpectralFilterShape::Bandpass => true,
            SpectralFilterShape::Shortpass | SpectralFilterShape::Longpass => return None,
        };
        let depth = (1.0 - c.floor) * c.strength;
        if depth <= CUSTOM_ACTIVE_EPS {
            return None;
        }
        let center_nm = f64::midpoint(f64::from(c.lo_nm), f64::from(c.hi_nm));
        let span_nm = (c.hi_nm - c.lo_nm)
            .abs()
            .max(f32::midpoint(c.lo_roll_nm, c.hi_roll_nm));
        let chroma_inv_var = (CUSTOM_NARROWBAND_WIDTH_REF_NM / span_nm.max(6.0))
            .clamp(CUSTOM_NARROWBAND_MIN_INV_VAR, CUSTOM_NARROWBAND_MAX_INV_VAR);
        Some(NarrowbandSpectralParams {
            target_chroma_rec2020: monochromatic_rec2020_chromaticity_nm(center_nm),
            chroma_inv_var,
            strength: depth.clamp(0.0, 1.0),
            is_bandpass,
        })
    }
}

impl SpectralGlassFilter {
    pub const ALL: [Self; FILTER_COUNT] = [
        Self::None,
        Self::Wratten8Yellow,
        Self::Wratten21Orange,
        Self::Wratten25Red,
        Self::Wratten11Green,
        Self::Orthochromatic580,
        Self::Wratten47Blue,
        Self::DidymiumSodiumNotch,
        Self::Orthochromatic550,
        Self::YellowGreenFoliage,
    ];

    #[must_use]
    pub const fn all() -> &'static [Self] {
        &Self::ALL
    }

    #[must_use]
    pub fn transmittance_nm(self, wavelength_nm: f64) -> f64 {
        match self {
            Self::None => ONE_F64,
            Self::Wratten8Yellow => smooth_pass(wavelength_nm, W8_P, ONE_F64),
            Self::Wratten21Orange => smooth_pass(wavelength_nm, W21_P, ONE_F64),
            Self::Wratten25Red => smooth_pass(wavelength_nm, W25_P, ONE_F64),
            Self::Wratten11Green => {
                let (lo, hi, w, floor) = W11_P;
                let pk = smooth_band(HALF_F64 * (lo + hi), lo, hi, w).max(DET_EPS_F64);
                floor + (ONE_F64 - floor) * (smooth_band(wavelength_nm, lo, hi, w) / pk)
            }
            Self::YellowGreenFoliage => {
                let (lo, hi, w, floor) = YG_P;
                let pk = smooth_band(HALF_F64 * (lo + hi), lo, hi, w).max(DET_EPS_F64);
                floor + (ONE_F64 - floor) * (smooth_band(wavelength_nm, lo, hi, w) / pk)
            }
            Self::Orthochromatic580 => smooth_pass(wavelength_nm, ORTHO_P, -ONE_F64),
            Self::Orthochromatic550 => smooth_pass(wavelength_nm, ORTHO550_P, -ONE_F64),
            Self::Wratten47Blue => smooth_pass(wavelength_nm, W47_P, -ONE_F64),
            Self::DidymiumSodiumNotch => {
                let (ctr, hw, sharp, depth) = DIDYM_P;
                let pk = smooth_band(ctr, ctr - hw, ctr + hw, sharp).max(DET_EPS_F64);
                (ONE_F64 - depth * (smooth_band(wavelength_nm, ctr - hw, ctr + hw, sharp) / pk))
                    .clamp(ZERO_F64, ONE_F64)
            }
        }
    }

    #[must_use]
    pub fn transmittance_41(self) -> [f64; SPECTRAL_BAND_COUNT] {
        std::array::from_fn(|k| self.transmittance_nm(band_nm(k)))
    }

    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Wratten8Yellow => "yellow8",
            Self::Wratten21Orange => "orange21",
            Self::Wratten25Red => "red25",
            Self::Wratten11Green => "green11",
            Self::Orthochromatic580 => "ortho580",
            Self::Wratten47Blue => "blue47",
            Self::DidymiumSodiumNotch => "sodium-notch",
            Self::Orthochromatic550 => "ortho550",
            Self::YellowGreenFoliage => "yellow-green",
        }
    }

    #[must_use]
    pub fn spectral_filter_matrix_rec2020(self) -> [[f32; RGB_CHANNELS]; RGB_CHANNELS] {
        SPECTRAL_TABLES.entries[self as usize].mats[SPACE_REC2020]
    }
    #[must_use]
    pub fn spectral_filter_matrix_rec709(self) -> [[f32; RGB_CHANNELS]; RGB_CHANNELS] {
        SPECTRAL_TABLES.entries[self as usize].mats[SPACE_REC709]
    }

    /// Right-multiplies this physical 41-band optical glass filter (`3×3` `Linear Rec.2020` for
    /// RAW inputs, or `Linear Rec.709` for display-referred RGB inputs) into `recipe.color_matrix`,
    /// modeling physical lens filtration (`C_out = C_emulsion * F_glass`) ahead of the emulsion.
    ///
    /// Clears `recipe.spectral_glass_filter` to [`Self::None`] so overriding or baking into
    /// `recipe.color_matrix` never leaves a stale recipe-level filter (such as
    /// [`Self::DidymiumSodiumNotch`]) active for downstream
    /// [`apply_recipe_spectral_glass_to_color_matrix_4x4`] double-application.
    pub fn apply_to_recipe_matrix(self, recipe: &mut FilmRecipe) {
        recipe.spectral_glass_filter = Self::None;
        if self == Self::None {
            return;
        }
        let flt = if recipe.is_raw.is_raw() {
            self.spectral_filter_matrix_rec2020()
        } else {
            self.spectral_filter_matrix_rec709()
        };
        let base = recipe.color_matrix_array();
        recipe.color_matrix = right_mul_color_matrix_4x4_by_mat3(base, flt).to_vec();
    }

    #[must_use]
    pub fn monochrome_weights_rec2020(self) -> [f32; RGB_CHANNELS] {
        SPECTRAL_TABLES.entries[self as usize].monos[SPACE_REC2020]
    }
    #[must_use]
    pub fn monochrome_weights_rec709(self) -> [f32; RGB_CHANNELS] {
        SPECTRAL_TABLES.entries[self as usize].monos[SPACE_REC709]
    }
    #[must_use]
    pub fn apply_color_filter_rec2020(self, rgb: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
        mat3_mul_vec3(&self.spectral_filter_matrix_rec2020(), rgb)
    }
    #[must_use]
    pub fn apply_color_filter_rec709(self, rgb: [f32; RGB_CHANNELS]) -> [f32; RGB_CHANNELS] {
        mat3_mul_vec3(&self.spectral_filter_matrix_rec709(), rgb)
    }

    #[must_use]
    pub fn filter_spd_41_luminance_ratio(self, spd_41: &[f64; SPECTRAL_BAND_COUNT]) -> f64 {
        let trans = self.transmittance_41();
        let (num, den) = (0..SPECTRAL_BAND_COUNT).fold((ZERO_F64, ZERO_F64), |(n, d), k| {
            let w = spd_41[k].max(ZERO_F64) * cie_1931_2deg_xyz_wyman_nm(band_nm(k))[1];
            (n + w * trans[k], d + w)
        });
        if den > ZERO_F64 { num / den } else { ZERO_F64 }
    }
}

/// Right-multiplies a row-major `4×4` recipe `color_matrix` by a `3×3` spectral glass filter matrix.
#[must_use]
pub fn right_mul_color_matrix_4x4_by_mat3(
    base: [f32; COLOR_MATRIX_LEN],
    flt: [[f32; RGB_CHANNELS]; RGB_CHANNELS],
) -> [f32; COLOR_MATRIX_LEN] {
    let mut out = base;
    for r in 0..RGB_CHANNELS {
        let row = r * RGBA_CHANNELS;
        for c in 0..RGB_CHANNELS {
            out[row + c] =
                base[row] * flt[0][c] + base[row + 1] * flt[1][c] + base[row + 2] * flt[2][c];
        }
    }
    out
}

/// Fuses any recipe-level [`SpectralCustomFilter`] or [`SpectralGlassFilter`] `3×3` optical glass
/// matrix into `base_cm` for the active working space (`Rec.2020` vs `Rec.709`).
#[must_use]
pub fn apply_recipe_spectral_glass_to_color_matrix_4x4(
    base_cm: [f32; COLOR_MATRIX_LEN],
    recipe: &FilmRecipe,
    is_rec2020: bool,
) -> [f32; COLOR_MATRIX_LEN] {
    if let Some(custom) = recipe.spectral_custom_filter
        && custom.is_active()
    {
        let mat = if is_rec2020 {
            custom.spectral_filter_matrix_rec2020()
        } else {
            custom.spectral_filter_matrix_rec709()
        };
        return right_mul_color_matrix_4x4_by_mat3(base_cm, mat);
    }
    if recipe.spectral_glass_filter != SpectralGlassFilter::None {
        let mat = if is_rec2020 {
            recipe
                .spectral_glass_filter
                .spectral_filter_matrix_rec2020()
        } else {
            recipe.spectral_glass_filter.spectral_filter_matrix_rec709()
        };
        return right_mul_color_matrix_4x4_by_mat3(base_cm, mat);
    }
    base_cm
}

impl MonoContrastFilter {
    #[must_use]
    pub const fn spectral_glass_filter(self) -> SpectralGlassFilter {
        match self {
            Self::None => SpectralGlassFilter::None,
            Self::Yellow => SpectralGlassFilter::Wratten8Yellow,
            Self::Orange => SpectralGlassFilter::Wratten21Orange,
            Self::Red => SpectralGlassFilter::Wratten25Red,
            Self::Green => SpectralGlassFilter::Wratten11Green,
        }
    }

    #[must_use]
    pub const fn channel_weights_rec2020(self) -> [f32; RGB_CHANNELS] {
        match self {
            Self::None => MONO_FILTER_REC2020_NONE_WEIGHTS,
            Self::Yellow => MONO_FILTER_REC2020_YELLOW_WEIGHTS,
            Self::Orange => MONO_FILTER_REC2020_ORANGE_WEIGHTS,
            Self::Red => MONO_FILTER_REC2020_RED_WEIGHTS,
            Self::Green => MONO_FILTER_REC2020_GREEN_WEIGHTS,
        }
    }

    #[must_use]
    pub const fn channel_weights_for_space(self, is_rec2020: bool) -> [f32; RGB_CHANNELS] {
        if is_rec2020 {
            self.channel_weights_rec2020()
        } else {
            self.channel_weights()
        }
    }
}
