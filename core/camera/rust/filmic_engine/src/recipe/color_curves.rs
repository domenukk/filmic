//! Strongly-typed freeform Fritsch-Carlson PCHIP tone curves, `OKLab` `C/Y` (luma-vs-sat) and
//! `C/C` (sat-vs-sat) chroma curves, guided `OKLab` `(a, b)` chroma pre-smoothing configuration,
//! and gamut-warning / RGB channel-isolation monitoring overlay enums (`S79.5b-1`).

use serde::{Deserialize, Serialize};

use super::FilmRecipe;

/// Maximum number of control points permitted in a [`FreeformSplineCurve`].
pub const MAX_SPLINE_CONTROL_POINTS: usize = 16;

/// Number of evenly spaced knots in [`ChromaByLumaCurve`] (`C/Y`) and [`ChromaByChromaCurve`] (`C/C`).
pub const CHROMA_CURVE_KNOT_COUNT: usize = 8;

/// Minimum multiplier clamp (`0.0` = full desaturation) for `C/Y` and `C/C` chroma curves.
pub const CHROMA_CURVE_MIN_MULTIPLIER: f32 = 0.0;

/// Maximum multiplier clamp (`2.0` = `2x` chroma boost) for `C/Y` and `C/C` chroma curves.
pub const CHROMA_CURVE_MAX_MULTIPLIER: f32 = 2.0;

/// Neutral identity multiplier (`1.0`) for `C/Y` and `C/C` chroma curves.
pub const CHROMA_CURVE_NEUTRAL_MULTIPLIER: f32 = 1.0;

/// Upper `OKLab` chroma domain bound (`0.40`) spanned by the 8 knots of [`ChromaByChromaCurve`].
pub const CHROMA_BY_CHROMA_MAX_C: f32 = 0.40;

/// Minimum allowed strength (`0.0`) for `L`-guided `OKLab` `(a, b)` pre-smoothing.
pub const MIN_GUIDED_OKLAB_SMOOTH: f32 = 0.0;

/// Maximum allowed strength (`1.0`) for `L`-guided `OKLab` `(a, b)` pre-smoothing.
pub const MAX_GUIDED_OKLAB_SMOOTH: f32 = 1.0;

/// Minimum knot `x` separation enforced when deduplicating [`SplineControlPoint`]s.
pub const SPLINE_KNOT_DEDUP_EPSILON: f32 = 1.0e-5;

/// Activity threshold below which a curve deviation from identity is treated as inactive.
pub const COLOR_CURVE_IDENTITY_EPSILON: f32 = 1.0e-4;

/// Quantization steps (`20` -> exact `0.05` increments including `0.0`, `0.25`, `0.5`, `0.75`, `1.0`)
/// used to pack `guided_oklab_chroma_smooth` into 5 spare bits of `FilmSimUniforms::neg_enabled`.
pub const GUIDED_OKLAB_SMOOTH_QUANT_STEPS: u32 = 20;

/// Float scale corresponding to [`GUIDED_OKLAB_SMOOTH_QUANT_STEPS`].
pub const GUIDED_OKLAB_SMOOTH_QUANT_STEPS_F32: f32 = 20.0;

/// Target color gamut checked by the out-of-gamut checkerboard preview overlay (`S79.5b-1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum GamutWarningSpace {
    /// Gamut warning overlay disabled (`code = 0`).
    #[default]
    Off = 0,
    /// Flag pixels outside linear ITU-R BT.709 / sRGB `[0, 1]^3` (`code = 1`).
    Rec709 = 1,
    /// Flag pixels outside linear SMPTE EG 432-1 Display P3 `[0, 1]^3` (`code = 2`).
    DisplayP3 = 2,
    /// Flag pixels outside linear ITU-R BT.2020 `[0, 1]^3` (`code = 3`).
    Rec2020 = 3,
    /// Flag imaginary pixels outside the physical CIE 1931 2-degree spectral locus (`code = 4`).
    SpectralLocus = 4,
}

impl GamutWarningSpace {
    /// Returns all canonical [`GamutWarningSpace`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Off,
            Self::Rec709,
            Self::DisplayP3,
            Self::Rec2020,
            Self::SpectralLocus,
        ]
    }

    /// Integer code (`0..=4`) packed into GPU shader push constants.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs a [`GamutWarningSpace`] from its integer code (`0..=4`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Rec709,
            2 => Self::DisplayP3,
            3 => Self::Rec2020,
            4 => Self::SpectralLocus,
            _ => Self::Off,
        }
    }

    /// Returns `true` when any gamut warning overlay space is enabled.
    #[must_use]
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Human-readable UI selector label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Rec709 => "Rec.709 / sRGB",
            Self::DisplayP3 => "Display P3",
            Self::Rec2020 => "Rec.2020",
            Self::SpectralLocus => "CIE Spectral Locus",
        }
    }
}

/// Monochrome RGB / luminance channel isolation viewfinder overlay mode (`S79.5b-1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum ChannelIsolationMode {
    /// Full-color view (`code = 0`).
    #[default]
    Off = 0,
    /// Display isolated red channel as monochrome `[r, r, r]` (`code = 1`).
    Red = 1,
    /// Display isolated green channel as monochrome `[g, g, g]` (`code = 2`).
    Green = 2,
    /// Display isolated blue channel as monochrome `[b, b, b]` (`code = 3`).
    Blue = 3,
    /// Display working-space-accurate monochrome luminance `[y, y, y]` (`code = 4`).
    Luminance = 4,
}

impl ChannelIsolationMode {
    /// Returns all canonical [`ChannelIsolationMode`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Off,
            Self::Red,
            Self::Green,
            Self::Blue,
            Self::Luminance,
        ]
    }

    /// Integer code (`0..=4`) packed into GPU shader push constants.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs a [`ChannelIsolationMode`] from its integer code (`0..=4`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Red,
            2 => Self::Green,
            3 => Self::Blue,
            4 => Self::Luminance,
            _ => Self::Off,
        }
    }

    /// Returns `true` when monochrome channel isolation is active.
    #[must_use]
    pub const fn is_active(self) -> bool {
        !matches!(self, Self::Off)
    }

    /// Human-readable UI selector label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Red => "Red Channel",
            Self::Green => "Green Channel",
            Self::Blue => "Blue Channel",
            Self::Luminance => "Luminance",
        }
    }
}

/// One `(x, y)` control knot in `[0.0, 1.0]^2` for a [`FreeformSplineCurve`].
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplineControlPoint {
    pub x: f32,
    pub y: f32,
}

impl SplineControlPoint {
    /// Creates a new [`SplineControlPoint`].
    #[must_use]
    pub const fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
}

/// Multi-point freeform tone curve evaluated via Fritsch-Carlson (1980) monotone cubic PCHIP.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FreeformSplineCurve {
    #[serde(default)]
    pub points: Vec<SplineControlPoint>,
}

impl FreeformSplineCurve {
    /// Canonical two-point identity curve `[(0, 0), (1, 1)]`.
    #[must_use]
    pub fn identity() -> Self {
        Self {
            points: vec![
                SplineControlPoint::new(0.0, 0.0),
                SplineControlPoint::new(1.0, 1.0),
            ],
        }
    }

    /// Sanitizes control points: drops non-finite entries, clamps `(x, y)` to `[0.0, 1.0]`,
    /// sorts by ascending `x`, strictly deduplicates duplicate `x` values within
    /// [`SPLINE_KNOT_DEDUP_EPSILON`], and caps point count at [`MAX_SPLINE_CONTROL_POINTS`].
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let mut clean: Vec<SplineControlPoint> = self
            .points
            .iter()
            .filter(|pt| pt.x.is_finite() && pt.y.is_finite())
            .map(|pt| SplineControlPoint {
                x: pt.x.clamp(0.0, 1.0),
                y: pt.y.clamp(0.0, 1.0),
            })
            .collect();
        clean.sort_by(|lhs, rhs| lhs.x.total_cmp(&rhs.x));

        let mut deduped: Vec<SplineControlPoint> =
            Vec::with_capacity(clean.len().min(MAX_SPLINE_CONTROL_POINTS));
        for pt in clean {
            if let Some(last) = deduped.last_mut()
                && (pt.x - last.x).abs() <= SPLINE_KNOT_DEDUP_EPSILON
            {
                last.y = pt.y;
                continue;
            }
            if deduped.len() >= MAX_SPLINE_CONTROL_POINTS {
                break;
            }
            deduped.push(pt);
        }
        Self { points: deduped }
    }

    /// Returns `true` when this curve represents an identity `y == x` transfer function.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        let clean = self.sanitized();
        if clean.points.is_empty() {
            return true;
        }
        if clean.points.len() == 1 {
            return false;
        }
        let first = clean.points[0];
        let last = clean.points[clean.points.len() - 1];
        if first.x > COLOR_CURVE_IDENTITY_EPSILON || (1.0 - last.x) > COLOR_CURVE_IDENTITY_EPSILON {
            return false;
        }
        clean
            .points
            .iter()
            .all(|pt| (pt.y - pt.x).abs() <= COLOR_CURVE_IDENTITY_EPSILON)
    }
}

/// 8-knot `C/Y` (chroma-multiplier vs. `OKLab` lightness `L in [0.0, 1.0]`) curve.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChromaByLumaCurve {
    pub multipliers: [f32; 8],
}

impl Default for ChromaByLumaCurve {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl ChromaByLumaCurve {
    /// Neutral identity `C/Y` curve (`[1.0; 8]`).
    pub const IDENTITY: Self = Self {
        multipliers: [CHROMA_CURVE_NEUTRAL_MULTIPLIER; CHROMA_CURVE_KNOT_COUNT],
    };

    /// Sanitizes every knot multiplier to finite `[0.0, 2.0]` (replacing non-finite entries with `1.0`).
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            multipliers: sanitize_chroma_knots(self.multipliers),
        }
    }

    /// Returns `true` when every multiplier equals `1.0` within [`COLOR_CURVE_IDENTITY_EPSILON`].
    #[must_use]
    pub fn is_identity(self) -> bool {
        chroma_knots_are_identity(&self.multipliers)
    }
}

/// 8-knot `C/C` (chroma-multiplier vs. `OKLab` chroma `C in [0.0, 0.40]`) curve.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ChromaByChromaCurve {
    pub multipliers: [f32; 8],
}

impl Default for ChromaByChromaCurve {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl ChromaByChromaCurve {
    /// Neutral identity `C/C` curve (`[1.0; 8]`).
    pub const IDENTITY: Self = Self {
        multipliers: [CHROMA_CURVE_NEUTRAL_MULTIPLIER; CHROMA_CURVE_KNOT_COUNT],
    };

    /// Sanitizes every knot multiplier to finite `[0.0, 2.0]` (replacing non-finite entries with `1.0`).
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self {
            multipliers: sanitize_chroma_knots(self.multipliers),
        }
    }

    /// Returns `true` when every multiplier equals `1.0` within [`COLOR_CURVE_IDENTITY_EPSILON`].
    #[must_use]
    pub fn is_identity(self) -> bool {
        chroma_knots_are_identity(&self.multipliers)
    }
}

/// Sanitizes an 8-knot chroma multiplier array to finite values in `[0.0, 2.0]`.
#[must_use]
pub fn sanitize_chroma_knots(
    knots: [f32; CHROMA_CURVE_KNOT_COUNT],
) -> [f32; CHROMA_CURVE_KNOT_COUNT] {
    knots.map(|v| {
        if v.is_finite() {
            v.clamp(CHROMA_CURVE_MIN_MULTIPLIER, CHROMA_CURVE_MAX_MULTIPLIER)
        } else {
            CHROMA_CURVE_NEUTRAL_MULTIPLIER
        }
    })
}

/// Returns `true` when all 8 chroma multipliers are neutral (`1.0`) within epsilon.
#[must_use]
pub fn chroma_knots_are_identity(knots: &[f32; CHROMA_CURVE_KNOT_COUNT]) -> bool {
    knots.iter().all(|&v| {
        !v.is_finite()
            || (v - CHROMA_CURVE_NEUTRAL_MULTIPLIER).abs() <= COLOR_CURVE_IDENTITY_EPSILON
    })
}

/// Quantizes `guided_oklab_chroma_smooth` to the exact 5-bit GPU/CPU uniform representation.
#[must_use]
pub fn quantize_guided_oklab_smooth_u32(raw: f32) -> u32 {
    if !raw.is_finite() || raw <= MIN_GUIDED_OKLAB_SMOOTH {
        return 0;
    }
    let clamped = raw.clamp(MIN_GUIDED_OKLAB_SMOOTH, MAX_GUIDED_OKLAB_SMOOTH);
    let scaled = clamped * GUIDED_OKLAB_SMOOTH_QUANT_STEPS_F32;
    let mut lo = 0_u32;
    let mut hi = GUIDED_OKLAB_SMOOTH_QUANT_STEPS;
    while lo < hi {
        let mid = lo.midpoint(hi);
        let mid_f = f32::from(u16::try_from(mid).unwrap_or(u16::MAX));
        if mid_f + 0.5 <= scaled {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

/// Unpacks a quantized 5-bit `guided_oklab_chroma_smooth` step back into `[0.0, 1.0]`.
#[must_use]
pub fn dequantize_guided_oklab_smooth(code: u32) -> f32 {
    let clamped = code.min(GUIDED_OKLAB_SMOOTH_QUANT_STEPS);
    let as_u16 = u16::try_from(clamped).unwrap_or(0);
    f32::from(as_u16) / GUIDED_OKLAB_SMOOTH_QUANT_STEPS_F32
}

/// Optional freeform PCHIP tone curves, `OKLab` `C/Y` & `C/C` chroma curves, and guided `OKLab`
/// chroma pre-smoothing configuration attached to [`FilmRecipe::color_curves`].
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ColorCurvesConfig {
    #[serde(default)]
    pub master_luma: Option<FreeformSplineCurve>,
    #[serde(default)]
    pub red: Option<FreeformSplineCurve>,
    #[serde(default)]
    pub green: Option<FreeformSplineCurve>,
    #[serde(default)]
    pub blue: Option<FreeformSplineCurve>,
    #[serde(default)]
    pub chroma_by_luma: Option<[f32; 8]>,
    #[serde(default)]
    pub chroma_by_chroma: Option<[f32; 8]>,
    #[serde(default)]
    pub guided_oklab_chroma_smooth: f32,
}

impl ColorCurvesConfig {
    /// Returns a sanitized copy with sorted/deduped spline knots, clamped `C/Y` & `C/C`
    /// multipliers, and finite `guided_oklab_chroma_smooth` in `[0.0, 1.0]`.
    #[must_use]
    pub fn sanitized(&self) -> Self {
        let sanitize_spline = |opt: &Option<FreeformSplineCurve>| {
            opt.as_ref().and_then(|curve| {
                let clean = curve.sanitized();
                if clean.points.is_empty() {
                    None
                } else {
                    Some(clean)
                }
            })
        };
        let guided = if self.guided_oklab_chroma_smooth.is_finite() {
            self.guided_oklab_chroma_smooth
                .clamp(MIN_GUIDED_OKLAB_SMOOTH, MAX_GUIDED_OKLAB_SMOOTH)
        } else {
            MIN_GUIDED_OKLAB_SMOOTH
        };
        Self {
            master_luma: sanitize_spline(&self.master_luma),
            red: sanitize_spline(&self.red),
            green: sanitize_spline(&self.green),
            blue: sanitize_spline(&self.blue),
            chroma_by_luma: self.chroma_by_luma.map(sanitize_chroma_knots),
            chroma_by_chroma: self.chroma_by_chroma.map(sanitize_chroma_knots),
            guided_oklab_chroma_smooth: guided,
        }
    }

    /// Returns `true` when any freeform master or RGB tone spline deviates from identity.
    #[must_use]
    pub fn has_active_tone_curves(&self) -> bool {
        let active = |opt: &Option<FreeformSplineCurve>| {
            opt.as_ref().is_some_and(|curve| !curve.is_identity())
        };
        active(&self.master_luma) || active(&self.red) || active(&self.green) || active(&self.blue)
    }

    /// Returns `true` when either `C/Y` or `C/C` chroma curve deviates from identity `[1.0; 8]`.
    #[must_use]
    pub fn has_active_chroma_curves(&self) -> bool {
        let luma_chroma_active = self
            .chroma_by_luma
            .is_some_and(|knots| !chroma_knots_are_identity(&sanitize_chroma_knots(knots)));
        let sat_chroma_active = self
            .chroma_by_chroma
            .is_some_and(|knots| !chroma_knots_are_identity(&sanitize_chroma_knots(knots)));
        luma_chroma_active || sat_chroma_active
    }

    /// Returns `true` when guided `OKLab` `(a, b)` chroma pre-smoothing is active (`> 0`).
    #[must_use]
    pub fn has_active_guided_chroma_smooth(&self) -> bool {
        quantize_guided_oklab_smooth_u32(self.guided_oklab_chroma_smooth) > 0
    }

    /// Returns `true` when any tone curve, chroma curve, or guided `OKLab` pre-smoothing is active.
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.has_active_tone_curves()
            || self.has_active_chroma_curves()
            || self.has_active_guided_chroma_smooth()
    }

    /// Returns the strongly-typed [`ChromaByLumaCurve`] when configured.
    #[must_use]
    pub fn chroma_by_luma_curve(&self) -> Option<ChromaByLumaCurve> {
        self.chroma_by_luma
            .map(|multipliers| ChromaByLumaCurve { multipliers }.sanitized())
    }

    /// Returns the strongly-typed [`ChromaByChromaCurve`] when configured.
    #[must_use]
    pub fn chroma_by_chroma_curve(&self) -> Option<ChromaByChromaCurve> {
        self.chroma_by_chroma
            .map(|multipliers| ChromaByChromaCurve { multipliers }.sanitized())
    }
}

impl FilmRecipe {
    /// Sanitizes `color_curves` in place (called by [`super::sanitize_recipe`]).
    pub fn sanitize_color_curves(&mut self) {
        if let Some(ref mut curves) = self.color_curves {
            *curves = curves.sanitized();
        }
    }

    /// Returns `true` when any freeform tone curve or `C/Y` / `C/C` chroma curve LUT is active.
    #[must_use]
    pub fn has_active_color_curves_lut(&self) -> bool {
        self.color_curves
            .as_ref()
            .is_some_and(|cfg| cfg.has_active_tone_curves() || cfg.has_active_chroma_curves())
    }

    /// Returns the sanitized `guided_oklab_chroma_smooth` strength in `[0.0, 1.0]`.
    #[must_use]
    pub fn effective_guided_oklab_chroma_smooth(&self) -> f32 {
        self.color_curves.as_ref().map_or(0.0, |cfg| {
            dequantize_guided_oklab_smooth(quantize_guided_oklab_smooth_u32(
                cfg.guided_oklab_chroma_smooth,
            ))
        })
    }

    /// Returns `true` when any monitoring overlay (false color, zebra, waveform, peaking, gamut
    /// warning checkerboard, or RGB channel isolation) is active on this recipe.
    #[must_use]
    pub fn has_any_monitoring_overlay(&self) -> bool {
        self.overlays.any_enabled()
            || self.peaking_sensitivity > 0.0
            || self.gamut_warning_space.is_active()
            || self.channel_isolation_mode.is_active()
    }
}
