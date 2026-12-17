//! Compact bit-packing for `SpectralEmlargerConfig`, `SpectralEmulsionMode`, and `DirCouplerMode`
//! inside spare low-halfword bits of `FilmSimUniforms` (`size_of::<FilmSimUniforms>() == 256`).

use super::{FilmSimUniforms, LUT_DIM_LOW_BYTE_MASK};
use crate::{
    color_science::{
        DEFAULT_PAPER_CONTRAST, DirCouplerMode, MIN_PAPER_CONTRAST, NegativeEmulsionProfile,
        PREFLASH_DISABLED_EV, PrintPaperProfile, SpectralEmulsionMode, SpectralEnlargerConfig,
    },
    constants::{DIR_FULL_DENSITY_FLAG_BIT, SPECTRAL_EMULSION_CASCADE_FLAG_BIT},
};

const ENLARGER_EXTRA_FLOAT_TAG: u32 = 0x3E00_0000;
const ENLARGER_CMY_MAX_CC: f32 = 2.0;
const ENLARGER_CMY_MAX_Q: u8 = 200;
const ENLARGER_CMY_STEP: f32 = 0.01;
const ENLARGER_PREFLASH_ACTIVE_MIN_EV: f32 = -15.5;
const ENLARGER_PREFLASH_STEP_EV: f32 = 0.0625;
const ENLARGER_PREFLASH_MAX_Q: u8 = 248;
const ENLARGER_PRINT_EV_LIMIT: f32 = 4.0;
const ENLARGER_PRINT_EV_MAX_Q: u8 = 240;
const ENLARGER_PRINT_EV_STEP: f32 = 8.0 / 240.0;
const ENLARGER_EXH_MAX_Q: u8 = 250;
const ENLARGER_EXH_STEP: f32 = 1.0 / 250.0;

// Low-halfword bit layout of `FilmSimUniforms::lut_color_space`:
//   bits  0..=1 : LutColorSpace (0..=3)
//   bits  2..=3 : NegativeEmulsionProfile (0..=3)
//   bits  4..=6 : PrintPaperProfile (0..=4)
//   bits  7..=13: paper_contrast ([0.50, 2.00], 0 = default 1.0, 1..=121 => 0.50 + (raw-1)*0.0125)
//   bits 14..=15: DirCouplerMode (0..=3, mirrored with DIR_FULL_DENSITY_FLAG_BIT for mode 1)
pub(super) const LUT_COLOR_SPACE_ENUM_MASK: u32 = 0x0003;
const ENL_NEG_PROFILE_SHIFT: u32 = 2;
const ENL_PAPER_PROFILE_SHIFT: u32 = 4;
const ENL_PAPER_CONTRAST_SHIFT: u32 = 7;
const ENL_LUT_CS_PACK_MASK: u32 = (0x3 << ENL_NEG_PROFILE_SHIFT)
    | (0x7 << ENL_PAPER_PROFILE_SHIFT)
    | (0x7F << ENL_PAPER_CONTRAST_SHIFT);
const DIR_MODE_EXT_SHIFT: u32 = 14;
const DIR_MODE_EXT_MASK: u32 = 0x3 << DIR_MODE_EXT_SHIFT;
const ENL_CONTRAST_SPAN: f32 = 1.50;
const ENL_CONTRAST_MAX_Q: u8 = 120;
const ENL_CONTRAST_STEP: f32 = 0.0125;

// Low-halfword bit layout of `FilmSimUniforms::lut_interp_mode`:
//   bit   0     : LutInterpolationMode (0..=1)
//   bits  1..=5 : print_glare ([0.0, 0.06], 0..=30, step 0.002)
//   bit   6     : SpectralEmulsionMode::Spectral41BandCascade selector (1 = 41-band, 0 = analytical)
//   bits  7..=11: vignette_midpoint ([0.0, 1.0], 0 = default 0.50, 1..=21 => (raw-1)*0.05)
//   bits 12..=15: vignette_feather ([0.0, 1.0], 0 = default 0.50, 1..=11 => (raw-1)*0.10)
pub(super) const LUT_INTERP_ENUM_MASK: u32 = 0x0001;
const ENL_GLARE_SHIFT: u32 = 1;
const ENL_GLARE_MASK: u32 = 0x1F << ENL_GLARE_SHIFT;
const ENL_GLARE_MAX: f32 = 0.06;
const ENL_GLARE_MAX_Q: u8 = 30;
const ENL_GLARE_STEP: f32 = 0.002;
const SPECTRAL_41BAND_FLAG_BIT: u32 = 1 << 6;
const VIG_MIDPOINT_SHIFT: u32 = 7;
const VIG_MIDPOINT_MASK: u32 = 0x1F << VIG_MIDPOINT_SHIFT;
const VIG_MIDPOINT_MAX_Q: u8 = 20;
const VIG_MIDPOINT_STEP: f32 = 0.05;
const VIG_FEATHER_SHIFT: u32 = 12;
const VIG_FEATHER_MASK: u32 = 0x0F << VIG_FEATHER_SHIFT;
const VIG_FEATHER_MAX_Q: u8 = 10;
const VIG_FEATHER_STEP: f32 = 0.10;
const VIG_DEFAULT_EPS: f32 = 1.0e-4;

pub(super) fn quantize_bounded_u8(norm: f32, max_q: u8) -> u32 {
    let scaled = norm.clamp(0.0, 1.0) * f32::from(max_q);
    let mut lo = 0_u8;
    let mut hi = max_q;
    while lo < hi {
        let mid = lo.midpoint(hi);
        if f32::from(mid) + 0.5 <= scaled {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    u32::from(lo)
}

impl FilmSimUniforms {
    /// Overrides the DIR coupler chemistry (`EdgeOnly`, `FullDensity`, `AsymmetricHighExposure`,
    /// or `PositiveSlideComplement`) across `grain_seed_override` and `lut_color_space` bits 14..15.
    #[must_use]
    pub const fn with_dir_coupler_mode(mut self, mode: DirCouplerMode) -> Self {
        if mode.is_full_density() {
            self.grain_seed_override |= DIR_FULL_DENSITY_FLAG_BIT;
        } else {
            self.grain_seed_override &= !DIR_FULL_DENSITY_FLAG_BIT;
        }
        self.lut_color_space = (self.lut_color_space & !DIR_MODE_EXT_MASK)
            | ((mode.code() & 0x3) << DIR_MODE_EXT_SHIFT);
        self
    }

    /// Returns the active [`DirCouplerMode`] matching `fs_dir_coupler_mode_code` in WGSL 1:1.
    #[must_use]
    pub const fn dir_coupler_mode(&self) -> DirCouplerMode {
        let ext = (self.lut_color_space >> DIR_MODE_EXT_SHIFT) & 0x3;
        if ext != 0 {
            return DirCouplerMode::from_code(ext);
        }
        if (self.grain_seed_override & DIR_FULL_DENSITY_FLAG_BIT) != 0 {
            DirCouplerMode::FullDensityNeutralPreserving
        } else {
            DirCouplerMode::EdgeOnly
        }
    }

    /// Sets the active [`SpectralEmulsionMode`] (`Standard`, `AnalyticalPrintCascade`, or
    /// `Spectral41BandCascade`).
    #[must_use]
    pub const fn with_spectral_emulsion_mode(mut self, mode: SpectralEmulsionMode) -> Self {
        match mode {
            SpectralEmulsionMode::Standard => {
                self.grain_seed_override &= !SPECTRAL_EMULSION_CASCADE_FLAG_BIT;
                self.lut_interp_mode &= !SPECTRAL_41BAND_FLAG_BIT;
            }
            SpectralEmulsionMode::AnalyticalPrintCascade => {
                self.grain_seed_override |= SPECTRAL_EMULSION_CASCADE_FLAG_BIT;
                self.lut_interp_mode &= !SPECTRAL_41BAND_FLAG_BIT;
            }
            SpectralEmulsionMode::Spectral41BandCascade => {
                self.grain_seed_override |= SPECTRAL_EMULSION_CASCADE_FLAG_BIT;
                self.lut_interp_mode |= SPECTRAL_41BAND_FLAG_BIT;
            }
        }
        self
    }

    /// Returns the active [`SpectralEmulsionMode`].
    #[must_use]
    pub const fn spectral_emulsion_mode(&self) -> SpectralEmulsionMode {
        if (self.grain_seed_override & SPECTRAL_EMULSION_CASCADE_FLAG_BIT) == 0 {
            SpectralEmulsionMode::Standard
        } else if (self.lut_interp_mode & SPECTRAL_41BAND_FLAG_BIT) != 0 {
            SpectralEmulsionMode::Spectral41BandCascade
        } else {
            SpectralEmulsionMode::AnalyticalPrintCascade
        }
    }

    /// Packs [`SpectralEnlargerConfig`] (CMY filtration, preflash, print EV, exhaustion, negative
    /// stock, print paper, `D(0)`-locked paper contrast, and print glare) into `256`B uniforms.
    #[must_use]
    pub fn with_spectral_enlarger(mut self, cfg: SpectralEnlargerConfig) -> Self {
        let c = cfg.sanitized();
        self.grain_seed_override |= SPECTRAL_EMULSION_CASCADE_FLAG_BIT;
        let q_c = quantize_bounded_u8(c.filter_c / ENLARGER_CMY_MAX_CC, ENLARGER_CMY_MAX_Q);
        let q_m = quantize_bounded_u8(c.filter_m / ENLARGER_CMY_MAX_CC, ENLARGER_CMY_MAX_Q);
        let q_y = quantize_bounded_u8(c.filter_y / ENLARGER_CMY_MAX_CC, ENLARGER_CMY_MAX_Q);
        self.lut_dim =
            (self.lut_dim & LUT_DIM_LOW_BYTE_MASK) | (q_c << 8) | (q_m << 16) | (q_y << 24);
        let q_pf = if c.preflash_ev > ENLARGER_PREFLASH_ACTIVE_MIN_EV {
            let span = -ENLARGER_PREFLASH_ACTIVE_MIN_EV;
            let norm = (c.preflash_ev - ENLARGER_PREFLASH_ACTIVE_MIN_EV) / span;
            quantize_bounded_u8(norm, ENLARGER_PREFLASH_MAX_Q).max(1)
        } else {
            0
        };
        let ev_norm =
            (c.print_exposure_ev + ENLARGER_PRINT_EV_LIMIT) / (2.0 * ENLARGER_PRINT_EV_LIMIT);
        let q_ev = quantize_bounded_u8(ev_norm, ENLARGER_PRINT_EV_MAX_Q);
        let q_exh = quantize_bounded_u8(c.developer_exhaustion, ENLARGER_EXH_MAX_Q);
        self.saturation =
            f32::from_bits(ENLARGER_EXTRA_FLOAT_TAG | q_pf | (q_ev << 8) | (q_exh << 16));

        let contrast_raw = if (c.paper_contrast - DEFAULT_PAPER_CONTRAST).abs() < 1.0e-5 {
            0_u32
        } else {
            let c_norm = (c.paper_contrast - MIN_PAPER_CONTRAST) / ENL_CONTRAST_SPAN;
            quantize_bounded_u8(c_norm, ENL_CONTRAST_MAX_Q) + 1
        };
        let cs_bits = ((c.negative_profile.code() & 0x3) << ENL_NEG_PROFILE_SHIFT)
            | ((c.print_paper.code() & 0x7) << ENL_PAPER_PROFILE_SHIFT)
            | ((contrast_raw & 0x7F) << ENL_PAPER_CONTRAST_SHIFT);
        self.lut_color_space = (self.lut_color_space & !ENL_LUT_CS_PACK_MASK) | cs_bits;

        let q_glare = quantize_bounded_u8(c.print_glare / ENL_GLARE_MAX, ENL_GLARE_MAX_Q);
        self.lut_interp_mode =
            (self.lut_interp_mode & !ENL_GLARE_MASK) | ((q_glare & 0x1F) << ENL_GLARE_SHIFT);
        self
    }

    /// Unpacks [`SpectralEnlargerConfig`] matching `fs_enlarger_*` in WGSL 1:1.
    #[must_use]
    pub fn spectral_enlarger_config(&self) -> SpectralEnlargerConfig {
        if (self.grain_seed_override & SPECTRAL_EMULSION_CASCADE_FLAG_BIT) == 0 {
            return SpectralEnlargerConfig::default();
        }
        let unpack_byte = |word: u32, shift: u32, max_q: u8| -> u8 {
            u8::try_from((word >> shift) & LUT_DIM_LOW_BYTE_MASK)
                .unwrap_or(0)
                .min(max_q)
        };
        let extra = self.saturation.to_bits();
        let q_pf = unpack_byte(extra, 0, ENLARGER_PREFLASH_MAX_Q);
        let preflash_ev = if q_pf == 0 {
            PREFLASH_DISABLED_EV
        } else {
            ENLARGER_PREFLASH_ACTIVE_MIN_EV + f32::from(q_pf) * ENLARGER_PREFLASH_STEP_EV
        };
        let q_ev = unpack_byte(extra, 8, ENLARGER_PRINT_EV_MAX_Q);
        let q_exh = unpack_byte(extra, 16, ENLARGER_EXH_MAX_Q);
        let neg_profile = NegativeEmulsionProfile::from_code(
            (self.lut_color_space >> ENL_NEG_PROFILE_SHIFT) & 0x3,
        );
        let print_paper =
            PrintPaperProfile::from_code((self.lut_color_space >> ENL_PAPER_PROFILE_SHIFT) & 0x7);
        let raw_contrast = (self.lut_color_space >> ENL_PAPER_CONTRAST_SHIFT) & 0x7F;
        let paper_contrast = if raw_contrast == 0 {
            DEFAULT_PAPER_CONTRAST
        } else {
            let qc =
                u8::try_from((raw_contrast - 1).min(u32::from(ENL_CONTRAST_MAX_Q))).unwrap_or(0);
            MIN_PAPER_CONTRAST + f32::from(qc) * ENL_CONTRAST_STEP
        };
        let q_glare = u8::try_from(
            ((self.lut_interp_mode >> ENL_GLARE_SHIFT) & 0x1F).min(u32::from(ENL_GLARE_MAX_Q)),
        )
        .unwrap_or(0);
        SpectralEnlargerConfig {
            filter_c: f32::from(unpack_byte(self.lut_dim, 8, ENLARGER_CMY_MAX_Q))
                * ENLARGER_CMY_STEP,
            filter_m: f32::from(unpack_byte(self.lut_dim, 16, ENLARGER_CMY_MAX_Q))
                * ENLARGER_CMY_STEP,
            filter_y: f32::from(unpack_byte(self.lut_dim, 24, ENLARGER_CMY_MAX_Q))
                * ENLARGER_CMY_STEP,
            preflash_ev,
            print_exposure_ev: -ENLARGER_PRINT_EV_LIMIT + f32::from(q_ev) * ENLARGER_PRINT_EV_STEP,
            developer_exhaustion: f32::from(q_exh) * ENLARGER_EXH_STEP,
            negative_profile: neg_profile,
            print_paper,
            paper_contrast,
            print_glare: f32::from(q_glare) * ENL_GLARE_STEP,
        }
    }

    /// Packs `vignette_midpoint` (`[0.0, 1.0]`, default `0.50`, 5% stops in bits `7..=11`) and
    /// `vignette_feather` (`[0.0, 1.0]`, default `0.50`, 10% stops in bits `12..=15`) into spare
    /// low-halfword bits of `lut_interp_mode` while keeping `size_of::<FilmSimUniforms>() == 256`.
    #[must_use]
    pub fn with_vignette_shape(mut self, midpoint: f32, feather: f32) -> Self {
        let mid_raw = if !midpoint.is_finite()
            || (midpoint - crate::recipe::DEFAULT_VIGNETTE_MIDPOINT).abs() < VIG_DEFAULT_EPS
        {
            0_u32
        } else {
            quantize_bounded_u8(midpoint, VIG_MIDPOINT_MAX_Q) + 1
        };
        let feather_raw = if !feather.is_finite()
            || (feather - crate::recipe::DEFAULT_VIGNETTE_FEATHER).abs() < VIG_DEFAULT_EPS
        {
            0_u32
        } else {
            quantize_bounded_u8(feather, VIG_FEATHER_MAX_Q) + 1
        };
        self.lut_interp_mode = (self.lut_interp_mode & !(VIG_MIDPOINT_MASK | VIG_FEATHER_MASK))
            | ((mid_raw & 0x1F) << VIG_MIDPOINT_SHIFT)
            | ((feather_raw & 0x0F) << VIG_FEATHER_SHIFT);
        self
    }

    /// Unpacks optical vignette radial midpoint (`[0.0, 1.0]`, `0.50` default) matching WGSL 1:1.
    #[must_use]
    pub fn vignette_midpoint(&self) -> f32 {
        let raw = (self.lut_interp_mode >> VIG_MIDPOINT_SHIFT) & 0x1F;
        if raw == 0 {
            return crate::recipe::DEFAULT_VIGNETTE_MIDPOINT;
        }
        let q = u8::try_from((raw - 1).min(u32::from(VIG_MIDPOINT_MAX_Q))).unwrap_or(0);
        f32::from(q) * VIG_MIDPOINT_STEP
    }

    /// Unpacks optical vignette falloff feather (`[0.0, 1.0]`, `0.50` default) matching WGSL 1:1.
    #[must_use]
    pub fn vignette_feather(&self) -> f32 {
        let raw = (self.lut_interp_mode >> VIG_FEATHER_SHIFT) & 0x0F;
        if raw == 0 {
            return crate::recipe::DEFAULT_VIGNETTE_FEATHER;
        }
        let q = u8::try_from((raw - 1).min(u32::from(VIG_FEATHER_MAX_Q))).unwrap_or(0);
        f32::from(q) * VIG_FEATHER_STEP
    }
}
