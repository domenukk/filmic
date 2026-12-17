//! Helper defaults, sanitization, and resolved parameter accessors for Track `S79.4` / `S79.5b-2`
//! physical optics, 41-band spectral glass filters, full-density DIR couplers, clean-room spectral
//! emulsion cascade, multi-bounce halation, 7-parameter `Negadoctor` calibration, Dark-Channel
//! guided dehaze, oriented Beer–Lambert graduated ND filters, and Fast Local Laplacian multi-band
//! local contrast on [`super::FilmRecipe`].

use serde::{Deserialize, Deserializer, Serialize};

use super::FilmRecipe;
use crate::{
    color_science::{
        LENS_OPTICS_EPSILON, NegativeScanConfig, OpticalMistParams, OpticalMistProfile,
        SpectralCustomFilter, SpectralEnlargerConfig, SpectralGlassFilter,
    },
    constants::{
        DEFAULT_HALATION_BOUNCES, DEFAULT_OPTICAL_MIST_SCALE, MAX_HALATION_BOUNCES,
        MAX_OPTICAL_MIST_SCALE, MAX_OPTICAL_MIST_STRENGTH, MAX_OPTICAL_MIST_WARMTH,
        MIN_HALATION_BOUNCES, MIN_OPTICAL_MIST_SCALE, MIN_OPTICAL_MIST_WARMTH,
        OPTICAL_MIST_ACTIVE_EPS,
    },
};

/// Minimum allowed rotation angle (`-180.0°`) for [`GraduatedNdRecipe::angle_deg`].
pub const MIN_GRAD_ND_ANGLE_DEG: f32 = -180.0;
/// Maximum allowed rotation angle (`+180.0°`) for [`GraduatedNdRecipe::angle_deg`].
pub const MAX_GRAD_ND_ANGLE_DEG: f32 = 180.0;
/// Activity threshold below which [`GraduatedNdRecipe::density_stops`] is treated as an exact no-op.
pub const GRAD_ND_ACTIVE_EPS: f32 = 1.0e-5;
/// Minimum allowed detail multiplier (`-1.0` = full octave suppression) on [`LocalLaplacianConfig`].
pub const LLAP_MIN_DETAIL: f32 = -1.0;
/// Maximum allowed detail multiplier (`+2.0` = strong octave boost) on [`LocalLaplacianConfig`].
pub const LLAP_MAX_DETAIL: f32 = 2.0;
/// Minimum allowed edge-stopping threshold (`0.05`) on [`LocalLaplacianConfig::edge_sigma`].
pub const LLAP_MIN_EDGE_SIGMA: f32 = 0.05;
/// Maximum allowed edge-stopping threshold (`1.0`) on [`LocalLaplacianConfig::edge_sigma`].
pub const LLAP_MAX_EDGE_SIGMA: f32 = 1.0;
/// Default log-luminance edge-stopping threshold (`0.22`) separating local detail from strong edges.
pub const LLAP_DEFAULT_EDGE_SIGMA: f32 = 0.22;
/// Minimum allowed shadow/highlight tone shift (`-1.0`) on [`LocalLaplacianConfig`].
pub const LLAP_MIN_TONE_SHIFT: f32 = -1.0;
/// Maximum allowed shadow/highlight tone shift (`+1.0`) on [`LocalLaplacianConfig`].
pub const LLAP_MAX_TONE_SHIFT: f32 = 1.0;
/// Activity threshold below which [`LocalLaplacianConfig`] short-circuits with exact `0-ULP` identity.
pub const LLAP_ACTIVE_EPS: f32 = 1.0e-4;

/// Atmospheric dehaze algorithm selector on [`FilmRecipe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum DehazeMode {
    /// Legacy single-scale local-contrast veiling-glare dehaze (`0-ULP` stock default).
    #[default]
    LocalContrast = 0,
    /// Dark-Channel Patch-Min + He–Sun–Tang `O(N)` luminance-guided transmission dehaze.
    DarkChannelGuided = 1,
}

impl DehazeMode {
    /// Returns all canonical [`DehazeMode`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::LocalContrast, Self::DarkChannelGuided]
    }

    /// Returns `true` when [`Self::DarkChannelGuided`] is selected.
    #[inline]
    #[must_use]
    pub const fn is_dark_channel_guided(self) -> bool {
        matches!(self, Self::DarkChannelGuided)
    }

    /// Human-readable UI selector label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LocalContrast => "Local Contrast",
            Self::DarkChannelGuided => "Dark-Channel Guided",
        }
    }
}

/// Multi-scale local contrast algorithm selector on [`FilmRecipe`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LocalContrastMode {
    /// Default EIGF + Wiener multi-scale pyramid (`0-ULP` legacy default).
    #[default]
    EdgeAwarePyramid = 0,
    /// Clean-room Fast Local Laplacian Pyramid with multi-band detail and halo-free tone remapping.
    FastLocalLaplacian = 1,
}

impl LocalContrastMode {
    /// Returns all canonical [`LocalContrastMode`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[Self::EdgeAwarePyramid, Self::FastLocalLaplacian]
    }

    /// Returns `true` when [`Self::FastLocalLaplacian`] is selected.
    #[inline]
    #[must_use]
    pub const fn is_fast_local_laplacian(self) -> bool {
        matches!(self, Self::FastLocalLaplacian)
    }

    /// Human-readable UI selector label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::EdgeAwarePyramid => "Edge-Aware Pyramid",
            Self::FastLocalLaplacian => "Fast Local Laplacian",
        }
    }
}

/// Canonical default [`GraduatedNdRecipe::anchor_x`] (`0.5`) for `#[serde(default = ...)]`.
#[must_use]
pub const fn default_grad_nd_anchor_x() -> f32 {
    lens_optics::DEFAULT_GRAD_ND_ANCHOR_X
}

/// Canonical default [`GraduatedNdRecipe::anchor_y`] (`0.5`) for `#[serde(default = ...)]`.
#[must_use]
pub const fn default_grad_nd_anchor_y() -> f32 {
    lens_optics::DEFAULT_GRAD_ND_ANCHOR_Y
}

/// Canonical default [`GraduatedNdRecipe::softness`] (`0.25`) for `#[serde(default = ...)]`.
#[must_use]
pub const fn default_grad_nd_softness() -> f32 {
    lens_optics::DEFAULT_GRAD_ND_SOFTNESS
}

/// Default optical vignette midpoint (`0.50` = canonical physical `cos⁴(θ)` roll-off).
pub const DEFAULT_VIGNETTE_MIDPOINT: f32 = 0.5;
/// Default optical vignette feather (`0.50` = canonical quadratic `r²` falloff exponent).
pub const DEFAULT_VIGNETTE_FEATHER: f32 = 0.5;

/// Canonical default [`FilmRecipe::vignette_midpoint`] (`0.5`) for `#[serde(default = ...)]`.
#[must_use]
pub const fn default_vignette_midpoint() -> f32 {
    DEFAULT_VIGNETTE_MIDPOINT
}

/// Canonical default [`FilmRecipe::vignette_feather`] (`0.5`) for `#[serde(default = ...)]`.
#[must_use]
pub const fn default_vignette_feather() -> f32 {
    DEFAULT_VIGNETTE_FEATHER
}

/// Canonical default [`LocalLaplacianConfig::edge_sigma`] (`0.22`) for `#[serde(default = ...)]`.
#[must_use]
pub const fn default_llap_edge_sigma() -> f32 {
    LLAP_DEFAULT_EDGE_SIGMA
}

/// Oriented Beer–Lambert graduated neutral-density or colored glass filter attached to
/// [`FilmRecipe::graduated_nd`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct GraduatedNdRecipe {
    /// Optical density in photographic stops (`0.0..=MAX_GRAD_ND_STOPS`); `0.0` is an exact no-op.
    #[serde(default)]
    pub density_stops: f32,
    /// Normalized horizontal horizon pivot in `[0.0, 1.0]` (`0.5` = center).
    #[serde(default = "default_grad_nd_anchor_x")]
    pub anchor_x: f32,
    /// Normalized vertical horizon pivot in `[0.0, 1.0]` (`0.0` = top, `1.0` = bottom).
    #[serde(default = "default_grad_nd_anchor_y")]
    pub anchor_y: f32,
    /// Clockwise filter rotation angle in degrees (`-180.0..=180.0`; `0.0` darkens the top half).
    #[serde(default)]
    pub angle_deg: f32,
    /// Normalized smoothstep transition width in `[0.0, MAX_GRAD_ND_SOFTNESS]`.
    #[serde(default = "default_grad_nd_softness")]
    pub softness: f32,
    /// Transmitted glass color in `[0.0, 1.0]^3` (`[0.0, 0.0, 0.0]` = pure neutral ND glass).
    #[serde(default)]
    pub tint_rgb: [f32; 3],
}

impl Default for GraduatedNdRecipe {
    fn default() -> Self {
        Self {
            density_stops: 0.0,
            anchor_x: lens_optics::DEFAULT_GRAD_ND_ANCHOR_X,
            anchor_y: lens_optics::DEFAULT_GRAD_ND_ANCHOR_Y,
            angle_deg: 0.0,
            softness: lens_optics::DEFAULT_GRAD_ND_SOFTNESS,
            tint_rgb: lens_optics::DEFAULT_GRAD_ND_TINT_RGB,
        }
    }
}

impl GraduatedNdRecipe {
    /// Constructs a pure-neutral graduated ND filter centered horizontally at `anchor_y`.
    #[inline]
    #[must_use]
    pub const fn neutral(density_stops: f32, anchor_y: f32, angle_deg: f32, softness: f32) -> Self {
        Self {
            density_stops,
            anchor_x: lens_optics::DEFAULT_GRAD_ND_ANCHOR_X,
            anchor_y,
            angle_deg,
            softness,
            tint_rgb: lens_optics::DEFAULT_GRAD_ND_TINT_RGB,
        }
    }

    /// Returns a sanitized copy with all fields clamped to finite physical bounds.
    #[inline]
    #[must_use]
    pub fn sanitized(self) -> Self {
        let density_stops = if self.density_stops.is_finite() {
            self.density_stops
                .clamp(0.0, lens_optics::MAX_GRAD_ND_STOPS)
        } else {
            0.0
        };
        let anchor_x = if self.anchor_x.is_finite() {
            self.anchor_x.clamp(0.0, 1.0)
        } else {
            lens_optics::DEFAULT_GRAD_ND_ANCHOR_X
        };
        let anchor_y = if self.anchor_y.is_finite() {
            self.anchor_y.clamp(0.0, 1.0)
        } else {
            lens_optics::DEFAULT_GRAD_ND_ANCHOR_Y
        };
        let angle_deg = if self.angle_deg.is_finite() {
            self.angle_deg
                .clamp(MIN_GRAD_ND_ANGLE_DEG, MAX_GRAD_ND_ANGLE_DEG)
        } else {
            0.0
        };
        let softness = if self.softness.is_finite() {
            self.softness.clamp(0.0, lens_optics::MAX_GRAD_ND_SOFTNESS)
        } else {
            lens_optics::DEFAULT_GRAD_ND_SOFTNESS
        };
        let tint_rgb = self.tint_rgb.map(|c| {
            if c.is_finite() {
                c.clamp(0.0, 1.0)
            } else {
                0.0
            }
        });
        Self {
            density_stops,
            anchor_x,
            anchor_y,
            angle_deg,
            softness,
            tint_rgb,
        }
    }

    /// Returns `true` when this filter applies non-zero optical density (`density_stops > eps`).
    #[inline]
    #[must_use]
    pub fn is_active(self) -> bool {
        self.density_stops.is_finite() && self.density_stops > GRAD_ND_ACTIVE_EPS
    }

    /// Converts this recipe struct into the verified `lens_optics::GraduatedNdConfig` single source of truth.
    #[inline]
    #[must_use]
    pub fn to_lens_optics_config(self) -> lens_optics::GraduatedNdConfig {
        let clean = self.sanitized();
        lens_optics::GraduatedNdConfig {
            stops: clean.density_stops,
            anchor_x: clean.anchor_x,
            anchor_y: clean.anchor_y,
            angle_deg: clean.angle_deg,
            softness: clean.softness,
            tint_rgb: clean.tint_rgb,
            enabled: clean.is_active(),
        }
    }
}

/// Multi-band Fast Local Laplacian Pyramid parameters attached to
/// [`FilmRecipe::local_laplacian_config`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LocalLaplacianConfig {
    /// Fine high-frequency octave (`L0..=L1`) micro-detail gain (`-1.0..=2.0`, default `0.0`).
    #[serde(default)]
    pub detail_fine: f32,
    /// Medium mid-frequency octave (`L2..=L3`) structure gain (`-1.0..=2.0`, default `0.0`).
    #[serde(default)]
    pub detail_medium: f32,
    /// Coarse octave (`L4+`) macro local-contrast gain (`-1.0..=2.0`, default `0.0`).
    #[serde(default)]
    pub detail_coarse: f32,
    /// Log-luminance edge-stopping threshold (`0.05..=1.0`, default `0.22`) separating detail from
    /// strong edges so detail boosts remain halo-free.
    #[serde(default = "default_llap_edge_sigma")]
    pub edge_sigma: f32,
    /// Halo-free local shadow tone lift (`-1.0..=1.0`, default `0.0`).
    #[serde(default)]
    pub shadow_lift: f32,
    /// Halo-free local highlight compression (`-1.0..=1.0`, default `0.0`).
    #[serde(default)]
    pub highlight_pull: f32,
}

impl Default for LocalLaplacianConfig {
    fn default() -> Self {
        Self {
            detail_fine: 0.0,
            detail_medium: 0.0,
            detail_coarse: 0.0,
            edge_sigma: LLAP_DEFAULT_EDGE_SIGMA,
            shadow_lift: 0.0,
            highlight_pull: 0.0,
        }
    }
}

impl LocalLaplacianConfig {
    #[inline]
    const fn clamp_detail(v: f32) -> f32 {
        if v.is_finite() {
            v.clamp(LLAP_MIN_DETAIL, LLAP_MAX_DETAIL)
        } else {
            0.0
        }
    }

    #[inline]
    const fn clamp_tone(v: f32) -> f32 {
        if v.is_finite() {
            v.clamp(LLAP_MIN_TONE_SHIFT, LLAP_MAX_TONE_SHIFT)
        } else {
            0.0
        }
    }

    /// Returns a sanitized copy with all fields clamped to finite physical bounds.
    #[inline]
    #[must_use]
    pub const fn sanitized(self) -> Self {
        let edge_sigma = if self.edge_sigma.is_finite() {
            self.edge_sigma
                .clamp(LLAP_MIN_EDGE_SIGMA, LLAP_MAX_EDGE_SIGMA)
        } else {
            LLAP_DEFAULT_EDGE_SIGMA
        };
        Self {
            detail_fine: Self::clamp_detail(self.detail_fine),
            detail_medium: Self::clamp_detail(self.detail_medium),
            detail_coarse: Self::clamp_detail(self.detail_coarse),
            edge_sigma,
            shadow_lift: Self::clamp_tone(self.shadow_lift),
            highlight_pull: Self::clamp_tone(self.highlight_pull),
        }
    }

    /// Returns `true` when at least one detail band or shadow/highlight control is active.
    #[inline]
    #[must_use]
    pub fn is_active(self) -> bool {
        let clean = self.sanitized();
        clean.detail_fine.abs() > LLAP_ACTIVE_EPS
            || clean.detail_medium.abs() > LLAP_ACTIVE_EPS
            || clean.detail_coarse.abs() > LLAP_ACTIVE_EPS
            || clean.shadow_lift.abs() > LLAP_ACTIVE_EPS
            || clean.highlight_pull.abs() > LLAP_ACTIVE_EPS
    }
}

/// Physical energy-conservation mode for multi-bounce emulsion halation (strongly-typed enum
/// replacing a bare `bool` on [`FilmRecipe`], accepting both enum names and JSON booleans).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum HalationResponseMode {
    /// Legacy additive halation (`raw + scatter`, default for exact `0-ULP` stock parity).
    #[default]
    Additive = 0,
    /// Energy-conserving multi-bounce halation (`(raw + hs * hal) / (1.0 + hs)`).
    EnergyConserving = 1,
}

impl HalationResponseMode {
    /// Returns `true` when [`Self::EnergyConserving`] is active.
    #[inline]
    #[must_use]
    pub const fn is_energy_conserving(self) -> bool {
        matches!(self, Self::EnergyConserving)
    }
}

#[derive(Deserialize)]
#[serde(untagged)]
enum HalationResponseWire {
    Mode(HalationResponseMode),
    Flag(bool),
}

/// Deserializes [`HalationResponseMode`] from either canonical enum strings or legacy JSON `bool`.
///
/// # Errors
///
/// Returns a deserialization error if the JSON value is neither a valid mode variant nor a `bool`.
pub fn deserialize_halation_energy_conserving<'de, D>(
    deserializer: D,
) -> Result<HalationResponseMode, D::Error>
where
    D: Deserializer<'de>,
{
    match HalationResponseWire::deserialize(deserializer)? {
        HalationResponseWire::Mode(mode) => Ok(mode),
        HalationResponseWire::Flag(true) => Ok(HalationResponseMode::EnergyConserving),
        HalationResponseWire::Flag(false) => Ok(HalationResponseMode::Additive),
    }
}

/// Canonical default `FilmRecipe::optical_mist_scale` (`1.0`) for `#[serde(default = ...)]`.
#[must_use]
pub const fn default_optical_mist_scale() -> f32 {
    DEFAULT_OPTICAL_MIST_SCALE
}

/// Canonical default `FilmRecipe::halation_bounces` (`3`) for `#[serde(default = ...)]`.
#[must_use]
pub const fn default_halation_bounces() -> u32 {
    DEFAULT_HALATION_BOUNCES
}

impl FilmRecipe {
    /// Sanitizes all `S79.4` / `S79.5b-2` optical mist, spectral custom filter, negative-scan,
    /// halation, graduated ND, and Fast Local Laplacian fields in place to finite physical ranges.
    pub fn sanitize_optics_and_emulsion(&mut self) {
        self.optical_mist_strength = if self.optical_mist_strength.is_finite() {
            self.optical_mist_strength
                .clamp(0.0, MAX_OPTICAL_MIST_STRENGTH)
        } else {
            0.0
        };
        self.optical_mist_scale = if self.optical_mist_scale.is_finite() {
            self.optical_mist_scale
                .clamp(MIN_OPTICAL_MIST_SCALE, MAX_OPTICAL_MIST_SCALE)
        } else {
            DEFAULT_OPTICAL_MIST_SCALE
        };
        self.optical_mist_warmth = if self.optical_mist_warmth.is_finite() {
            self.optical_mist_warmth
                .clamp(MIN_OPTICAL_MIST_WARMTH, MAX_OPTICAL_MIST_WARMTH)
        } else {
            0.0
        };
        if let Some(ref mut custom) = self.spectral_custom_filter {
            *custom = custom.sanitized();
        }
        if let Some(ref mut neg) = self.negative_scan_config {
            *neg = neg.sanitized();
        }
        if let Some(ref mut enl) = self.spectral_enlarger_config {
            *enl = enl.sanitized();
        }
        if let Some(ref mut grad) = self.graduated_nd {
            *grad = grad.sanitized();
        }
        if let Some(ref mut llap) = self.local_laplacian_config {
            *llap = llap.sanitized();
        }
        self.halation_bounces = if self.halation_bounces == 0 {
            DEFAULT_HALATION_BOUNCES
        } else {
            self.halation_bounces
                .clamp(MIN_HALATION_BOUNCES, MAX_HALATION_BOUNCES)
        };
        self.halation_highlight_boost = if self.halation_highlight_boost.is_finite() {
            self.halation_highlight_boost.clamp(0.0, 1.0)
        } else {
            0.0
        };
    }

    /// Returns `true` when Dark-Channel + He–Sun–Tang guided-filter dehaze (or fog synthesis) is
    /// active on this recipe.
    #[inline]
    #[must_use]
    pub fn has_active_guided_dehaze(&self) -> bool {
        self.dehaze_mode.is_dark_channel_guided()
            && self.dehaze_amount.is_finite()
            && self.dehaze_amount.abs() > LENS_OPTICS_EPSILON
    }

    /// Returns `true` when the legacy single-scale local-contrast dehaze in `lens_optics` is active.
    #[inline]
    #[must_use]
    pub fn has_active_legacy_dehaze(&self) -> bool {
        !self.dehaze_mode.is_dark_channel_guided()
            && self.dehaze_amount.is_finite()
            && self.dehaze_amount.abs() > LENS_OPTICS_EPSILON
    }

    /// Resolves the [`lens_optics::GuidedDehazeConfig`] driven by `self.dehaze_amount`.
    #[inline]
    #[must_use]
    pub fn guided_dehaze_config(&self) -> lens_optics::GuidedDehazeConfig {
        let strength = if self.has_active_guided_dehaze() {
            self.dehaze_amount.clamp(
                lens_optics::MIN_GUIDED_DEHAZE_STRENGTH,
                lens_optics::MAX_GUIDED_DEHAZE_STRENGTH,
            )
        } else {
            0.0
        };
        lens_optics::GuidedDehazeConfig::with_strength(strength)
    }

    /// Returns the sanitized active [`GraduatedNdRecipe`] when `density_stops > 0`.
    #[inline]
    #[must_use]
    pub fn active_graduated_nd(&self) -> Option<GraduatedNdRecipe> {
        self.graduated_nd
            .map(GraduatedNdRecipe::sanitized)
            .filter(|cfg| cfg.is_active())
    }

    /// Returns `true` when an oriented Beer–Lambert graduated ND filter is active.
    #[inline]
    #[must_use]
    pub fn has_active_graduated_nd(&self) -> bool {
        self.active_graduated_nd().is_some()
    }

    /// Returns the sanitized active [`LocalLaplacianConfig`] when
    /// `local_contrast_mode == LocalContrastMode::FastLocalLaplacian` and at least one control is
    /// non-zero.
    #[inline]
    #[must_use]
    pub fn active_local_laplacian(&self) -> Option<LocalLaplacianConfig> {
        self.local_contrast_mode
            .is_fast_local_laplacian()
            .then(|| {
                self.local_laplacian_config
                    .map(LocalLaplacianConfig::sanitized)
            })
            .flatten()
            .filter(|cfg| cfg.is_active())
    }

    /// Returns `true` when the Fast Local Laplacian Pyramid stage is active.
    #[inline]
    #[must_use]
    pub fn has_active_local_laplacian(&self) -> bool {
        self.active_local_laplacian().is_some()
    }

    /// Returns `true` when grading this recipe commutes with 90°/180°/270° dihedral image
    /// rotations and flips (no orientation- or aspect-dependent geometric, graduated ND, local
    /// mask, spot-heal, or asymmetric optical edits).
    #[must_use]
    pub fn is_orientation_invariant(&self) -> bool {
        const ORIENT_DISTORTION_EPSILON: f32 = 1e-6;
        self.horizon_keystone_config().is_identity()
            && !self.has_active_graduated_nd()
            && (self.framing_mask == crate::optics::FramingAspectRatio::OpenGate
                || self.framing_mask_mode == crate::optics::FramingMaskOpacity::LinesOnly)
            && self.desqueeze_ratio == crate::optics::AnamorphicDesqueeze::Spherical1_0x
            && self.flare_anamorphic_streak <= 0.0
            && self.light_leak_intensity <= 0.0
            && self.lens_distortion_amount.abs() <= ORIENT_DISTORTION_EPSILON
            && self.lens_distortion_k2.abs() <= ORIENT_DISTORTION_EPSILON
            && !self.has_active_spot_heals()
            && !self.has_active_local_adjustments()
            && !self.has_active_local_mask_overlays()
    }

    /// Returns `true` when any `S79.5b-2` pre-tonemap compute stage (`DarkChannelGuided` dehaze,
    /// Beer–Lambert `grad_nd`, or `FastLocalLaplacian`) is active.
    #[inline]
    #[must_use]
    pub fn has_active_pregrade_s79_5b2_stages(&self) -> bool {
        self.has_active_guided_dehaze()
            || self.has_active_graduated_nd()
            || self.has_active_local_laplacian()
    }

    /// Resolves the sanitized [`SpectralEnlargerConfig`] (CMY dichroic filtration + preflash).
    #[must_use]
    pub fn effective_spectral_enlarger_config(&self) -> SpectralEnlargerConfig {
        self.spectral_enlarger_config.map_or_else(
            SpectralEnlargerConfig::default,
            SpectralEnlargerConfig::sanitized,
        )
    }

    /// Returns `true` when linear pre-tonemap 9-exponential [`OpticalMistProfile`] is active.
    #[inline]
    #[must_use]
    pub fn has_active_optical_mist(&self) -> bool {
        self.optical_mist_strength.is_finite()
            && self.optical_mist_strength > OPTICAL_MIST_ACTIVE_EPS
    }

    /// Resolves the [`OpticalMistParams`] for this recipe given a resolved `film_gauge_mm`.
    #[inline]
    #[must_use]
    pub const fn optical_mist_params(&self, film_gauge_mm: f32) -> OpticalMistParams {
        OpticalMistParams {
            profile: self.optical_mist_profile,
            strength: self.optical_mist_strength,
            scale: self.optical_mist_scale,
            warmth: self.optical_mist_warmth,
            film_gauge_mm,
        }
    }

    /// Returns a copy with `(profile, strength)` optical mist enabled for linear pre-tonemap
    /// pyramid execution.
    #[must_use]
    pub fn with_optical_mist(mut self, profile: OpticalMistProfile, strength: f32) -> Self {
        self.optical_mist_profile = profile;
        self.optical_mist_strength = if strength.is_finite() {
            strength.clamp(0.0, MAX_OPTICAL_MIST_STRENGTH)
        } else {
            0.0
        };
        self
    }

    /// Resolves the effective 7-parameter [`NegativeScanConfig`], honoring an explicit
    /// `self.negative_scan_config` when supplied while preserving backwards compatibility with
    /// legacy `self.negative_scan_inversion == true` (`DEFAULT_C41_ORANGE_MASK`).
    #[must_use]
    pub fn effective_negative_scan_config(&self) -> NegativeScanConfig {
        if let Some(cfg) = self.negative_scan_config {
            let mut clean = cfg.sanitized();
            if self.negative_scan_inversion {
                clean.enabled = true;
            }
            return clean;
        }
        if self.negative_scan_inversion {
            NegativeScanConfig::DEFAULT_C41_ORANGE_MASK
        } else {
            NegativeScanConfig::DISABLED
        }
    }

    /// Returns `true` when narrowband `589 nm` sodium-vapor emission rejection is active via
    /// `self.spectral_glass_filter == SpectralGlassFilter::DidymiumSodiumNotch` (and not overridden
    /// by an active `self.spectral_custom_filter`).
    #[inline]
    #[must_use]
    pub fn has_active_sodium_notch(&self) -> bool {
        let custom_active = self.spectral_custom_filter.is_some_and(|c| c.is_active());
        !custom_active && self.spectral_glass_filter == SpectralGlassFilter::DidymiumSodiumNotch
    }

    /// Returns the sanitized active [`SpectralCustomFilter`] if configured with `strength > 0`.
    #[inline]
    #[must_use]
    pub fn active_spectral_custom_filter(&self) -> Option<SpectralCustomFilter> {
        self.spectral_custom_filter
            .filter(SpectralCustomFilter::is_active)
            .map(SpectralCustomFilter::sanitized)
    }

    /// Resolves the sanitized [`raw_develop::HlreconConfig`] used during Bayer & X-Trans RAW
    /// highlight reconstruction.
    #[inline]
    #[must_use]
    pub const fn resolved_hlrecon_config(&self) -> raw_develop::HlreconConfig {
        self.highlight_reconstruct.to_raw_develop()
    }
}

/// Minimum allowed sensor clip-threshold multiplier (`0.50`) for [`HighlightReconstructConfig`].
pub const HLRECON_MIN_WHITE_LEVEL_SCALE: f32 = 0.50;
/// Maximum allowed sensor clip-threshold multiplier (`1.05`) for [`HighlightReconstructConfig`].
pub const HLRECON_MAX_WHITE_LEVEL_SCALE: f32 = 1.05;
/// Minimum allowed boundary CA fringe desaturation multiplier (`0.0`).
pub const HLRECON_MIN_DESAT_STRENGTH: f32 = 0.0;
/// Maximum allowed boundary CA fringe desaturation multiplier (`2.0`).
pub const HLRECON_MAX_DESAT_STRENGTH: f32 = 2.0;
/// Minimum allowed smooth clip-onset transition multiplier (`0.25`).
pub const HLRECON_MIN_SOFTNESS: f32 = 0.25;
/// Maximum allowed smooth clip-onset transition multiplier (`4.0`).
pub const HLRECON_MAX_SOFTNESS: f32 = 4.0;
/// Canonical default unit multiplier (`1.0`) for [`HighlightReconstructConfig`] numeric controls.
pub const HLRECON_DEFAULT_UNIT: f32 = 1.0;

const HLRECON_DEFAULT_UNIT_EPS: f32 = 1.0e-6;

/// Serde default helper returning [`HLRECON_DEFAULT_UNIT`] (`1.0`).
#[must_use]
pub const fn default_hlrecon_unit() -> f32 {
    HLRECON_DEFAULT_UNIT
}

/// RAW sensor highlight reconstruction algorithm selector stored on [`FilmRecipe`] (Layer 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum HighlightReconstructMode {
    /// Disabled: exact `0-ULP` passthrough without reconstructing clipped photosites.
    Off = 0,
    /// Local cube-root opposed reconstruction only (never escalates to multi-octave pyramid).
    OpposedOnly = 1,
    /// Automatic: local opposed for small speculars and multi-octave chrominance pyramid for wide
    /// clipped clusters (`0-ULP` default baseline).
    #[default]
    AutoPyramid = 2,
    /// Always run multi-octave push-pull chrominance pyramid whenever any photosite reaches onset.
    ForcePyramid = 3,
}

impl HighlightReconstructMode {
    /// Returns all canonical [`HighlightReconstructMode`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Off,
            Self::OpposedOnly,
            Self::AutoPyramid,
            Self::ForcePyramid,
        ]
    }

    /// Concise UI selector label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::OpposedOnly => "Local",
            Self::AutoPyramid => "Auto",
            Self::ForcePyramid => "Pyramid",
        }
    }

    /// Converts this recipe enum into the underlying [`raw_develop::HlreconMode`].
    #[inline]
    #[must_use]
    pub const fn to_raw_develop(self) -> raw_develop::HlreconMode {
        match self {
            Self::Off => raw_develop::HlreconMode::Off,
            Self::OpposedOnly => raw_develop::HlreconMode::OpposedOnly,
            Self::AutoPyramid => raw_develop::HlreconMode::AutoPyramid,
            Self::ForcePyramid => raw_develop::HlreconMode::ForcePyramid,
        }
    }

    /// Converts a [`raw_develop::HlreconMode`] into [`HighlightReconstructMode`].
    #[inline]
    #[must_use]
    pub const fn from_raw_develop(mode: raw_develop::HlreconMode) -> Self {
        match mode {
            raw_develop::HlreconMode::Off => Self::Off,
            raw_develop::HlreconMode::OpposedOnly => Self::OpposedOnly,
            raw_develop::HlreconMode::AutoPyramid => Self::AutoPyramid,
            raw_develop::HlreconMode::ForcePyramid => Self::ForcePyramid,
        }
    }
}

/// Configurable RAW Bayer & X-Trans highlight reconstruction settings stored in Layer 1 on
/// [`FilmRecipe::highlight_reconstruct`] (`#[serde(default)]` backwards-compatible).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct HighlightReconstructConfig {
    /// Active reconstruction mode ([`HighlightReconstructMode::AutoPyramid`] by default).
    #[serde(default)]
    pub mode: HighlightReconstructMode,
    /// Scale factor applied to sensor clip threshold (`1.0` default, clamped `[0.50, 1.05]`).
    #[serde(default = "default_hlrecon_unit")]
    pub white_level_scale: f32,
    /// Boundary CA fringe desaturation multiplier (`1.0` default, `0.0` disables, `[0.0, 2.0]`).
    #[serde(default = "default_hlrecon_unit")]
    pub desat_strength: f32,
    /// Smooth clip-onset ramp width multiplier (`1.0` default, clamped `[0.25, 4.0]`).
    #[serde(default = "default_hlrecon_unit")]
    pub softness: f32,
}

impl Default for HighlightReconstructConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl HighlightReconstructConfig {
    /// Canonical default highlight reconstruction settings (`AutoPyramid`, unit multipliers).
    pub const DEFAULT: Self = Self {
        mode: HighlightReconstructMode::AutoPyramid,
        white_level_scale: HLRECON_DEFAULT_UNIT,
        desat_strength: HLRECON_DEFAULT_UNIT,
        softness: HLRECON_DEFAULT_UNIT,
    };

    #[inline]
    const fn clamp_unit(v: f32, lo: f32, hi: f32) -> f32 {
        if v.is_finite() {
            v.clamp(lo, hi)
        } else {
            HLRECON_DEFAULT_UNIT
        }
    }

    /// Returns a sanitized copy with all fields clamped to finite physical bounds.
    #[inline]
    #[must_use]
    pub const fn sanitized(self) -> Self {
        Self {
            mode: self.mode,
            white_level_scale: Self::clamp_unit(
                self.white_level_scale,
                HLRECON_MIN_WHITE_LEVEL_SCALE,
                HLRECON_MAX_WHITE_LEVEL_SCALE,
            ),
            desat_strength: Self::clamp_unit(
                self.desat_strength,
                HLRECON_MIN_DESAT_STRENGTH,
                HLRECON_MAX_DESAT_STRENGTH,
            ),
            softness: Self::clamp_unit(self.softness, HLRECON_MIN_SOFTNESS, HLRECON_MAX_SOFTNESS),
        }
    }

    /// Returns `true` when this configuration equals [`Self::DEFAULT`] within floating epsilon.
    #[inline]
    #[must_use]
    pub const fn is_default(self) -> bool {
        let s = self.sanitized();
        matches!(s.mode, HighlightReconstructMode::AutoPyramid)
            && (s.white_level_scale - HLRECON_DEFAULT_UNIT).abs() <= HLRECON_DEFAULT_UNIT_EPS
            && (s.desat_strength - HLRECON_DEFAULT_UNIT).abs() <= HLRECON_DEFAULT_UNIT_EPS
            && (s.softness - HLRECON_DEFAULT_UNIT).abs() <= HLRECON_DEFAULT_UNIT_EPS
    }

    /// Converts this recipe struct into a sanitized [`raw_develop::HlreconConfig`].
    #[inline]
    #[must_use]
    pub const fn to_raw_develop(self) -> raw_develop::HlreconConfig {
        let s = self.sanitized();
        raw_develop::HlreconConfig {
            mode: s.mode.to_raw_develop(),
            white_level_scale: s.white_level_scale,
            desat_strength: s.desat_strength,
            softness: s.softness,
        }
    }

    /// Converts a [`raw_develop::HlreconConfig`] into a sanitized [`HighlightReconstructConfig`].
    #[inline]
    #[must_use]
    pub const fn from_raw_develop(cfg: raw_develop::HlreconConfig) -> Self {
        Self {
            mode: HighlightReconstructMode::from_raw_develop(cfg.mode),
            white_level_scale: cfg.white_level_scale,
            desat_strength: cfg.desat_strength,
            softness: cfg.softness,
        }
        .sanitized()
    }

    /// Returns a canonical `(mode_discriminant, white_scale_bits, desat_bits, softness_bits)`
    /// cache-key tuple for RAW preview and `1:1` loupe decode invalidation.
    #[inline]
    #[must_use]
    pub const fn cache_key_tuple(self) -> (u8, u32, u32, u32) {
        let s = self.sanitized();
        (
            s.mode as u8,
            (s.white_level_scale + 0.0).to_bits(),
            (s.desat_strength + 0.0).to_bits(),
            (s.softness + 0.0).to_bits(),
        )
    }
}
