//! Optical constants, enums, and configuration structures for physical lens simulation.

use serde::{Deserialize, Serialize};

/// 4-tap half-kernel sample count for horizontal anamorphic streak convolution.
pub const STREAK_TAP_COUNT: usize = 4;

/// Normalized UV horizontal offsets for anamorphic streak exponential filter.
pub const STREAK_OFFSETS: [f32; STREAK_TAP_COUNT] = [0.008, 0.022, 0.055, 0.120];

/// Convolution weights for anamorphic streak exponential decay filter (sum to 1.0).
pub const STREAK_WEIGHTS: [f32; STREAK_TAP_COUNT] = [0.38, 0.28, 0.20, 0.14];

/// Scene-linear luminance threshold above which highlights bloom into anamorphic streaks.
pub const ANAMORPHIC_LUMA_THRESHOLD: f32 = 0.65;

/// Output gain multiplier for anamorphic flare streaks.
pub const ANAMORPHIC_GAIN_SCALE: f32 = 1.50;

/// Number of spectral bands evaluated in the Cauchy dispersion model.
pub const CAUCHY_BAND_COUNT: usize = 5;

/// Wavelength centers in nanometers for 5-band Cauchy dispersion model.
pub const CAUCHY_LAMBDAS_NM: [f32; CAUCHY_BAND_COUNT] = [650.0, 580.0, 530.0, 490.0, 440.0];

/// Physical Cauchy dispersion asymmetry ratio: Blue (440nm) refracts 1.738× stronger than Red (650nm) relative to Green (530nm).
pub const CAUCHY_DISPERSION_RATIO_BLUE_RED: f32 = 1.738;

/// Normalized relative radial shift multipliers for 5-band Cauchy spectral dispersion.
pub const CAUCHY_BAND_OFFSETS: [f32; CAUCHY_BAND_COUNT] = [-1.000, -0.450, 0.000, 0.650, 1.738];

/// Master scaling factor mapping normalized dispersion amount `[0.0, 1.0]` to UV radius displacement.
pub const DISPERSION_SCALE: f32 = 0.025;

/// Luminance threshold for optical conjugate iris ghost reflection generation.
pub const GHOST_LUMA_THRESHOLD: f32 = 0.70;

/// Number of discrete conjugate iris reflection nodes along the optical axis.
pub const GHOST_NODE_COUNT: usize = 5;

/// Relative optical axis scaling coordinates for iris ghost reflections centered at (0.5, 0.5).
pub const GHOST_SCALES: [f32; GHOST_NODE_COUNT] = [-0.80, -0.40, 0.30, 0.70, 1.20];

/// Relative brightness multipliers for each conjugate iris ghost node.
pub const GHOST_INTENSITIES: [f32; GHOST_NODE_COUNT] = [0.18, 0.24, 0.12, 0.28, 0.15];

/// Luminance threshold for Fraunhofer diffraction starburst rays.
pub const STARBURST_LUMA_THRESHOLD: f32 = 0.75;

/// Radial reach scaling factor for aperture diffraction starburst spikes.
pub const STARBURST_SCALE: f32 = 0.040;

/// Spectral anti-reflective coating tint profiles for horizontal anamorphic lens flare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AnamorphicCoating {
    /// Classic cinema Cooke cyan/blue anamorphic coating (`[0.25, 0.65, 1.00]`).
    #[default]
    CookeBlue = 0,
    /// Warm golden-hour vintage amber flare (`[1.00, 0.68, 0.22]`).
    VintageAmber = 1,
    /// Sci-fi neon magenta prism streak (`[0.95, 0.25, 0.85]`).
    MagentaSciFi = 2,
    /// Uncoated neutral silver-white streak (`[0.90, 0.92, 0.95]`).
    NeutralWhite = 3,
}

impl AnamorphicCoating {
    /// Returns all canonical [`AnamorphicCoating`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::CookeBlue,
            Self::VintageAmber,
            Self::MagentaSciFi,
            Self::NeutralWhite,
        ]
    }

    /// Integer code (`0..=3`) passed in GPU shader push constants.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs an [`AnamorphicCoating`] from its shader push-constant integer code (`0..=3`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::VintageAmber,
            2 => Self::MagentaSciFi,
            3 => Self::NeutralWhite,
            _ => Self::CookeBlue,
        }
    }

    /// Human-readable coating tint label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::CookeBlue => "Cooke Cyan",
            Self::VintageAmber => "Vintage Amber",
            Self::MagentaSciFi => "Magenta Prism",
            Self::NeutralWhite => "Neutral Silver",
        }
    }

    /// Spectral RGB tint multipliers (`[R, G, B]`).
    #[must_use]
    pub const fn tint_rgb(self) -> [f32; 3] {
        match self {
            Self::CookeBlue => [0.25, 0.65, 1.00],
            Self::VintageAmber => [1.00, 0.68, 0.22],
            Self::MagentaSciFi => [0.95, 0.25, 0.85],
            Self::NeutralWhite => [0.90, 0.92, 0.95],
        }
    }
}

/// Physical aperture diaphragm blade configuration for diffraction starburst simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ApertureBladeCount {
    /// Circular iris (0 blades) — smooth circular bokeh with zero starburst rays.
    #[default]
    Circular = 0,
    /// 5-blade polygonal aperture — 10 diffraction starburst rays.
    Five = 5,
    /// 6-blade polygonal aperture — 6 diffraction starburst rays.
    Six = 6,
    /// 7-blade polygonal aperture — 14 diffraction starburst rays.
    Seven = 7,
    /// 8-blade polygonal aperture — 8 diffraction starburst rays.
    Eight = 8,
    /// 9-blade polygonal aperture — 18 diffraction starburst rays.
    Nine = 9,
}

impl ApertureBladeCount {
    /// Returns all canonical [`ApertureBladeCount`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Circular,
            Self::Five,
            Self::Six,
            Self::Seven,
            Self::Eight,
            Self::Nine,
        ]
    }

    /// Integer blade count (`0, 5, 6, 7, 8, 9`) stored in recipes and shaders.
    #[must_use]
    pub const fn blade_count(self) -> i32 {
        self as i32
    }

    /// Reconstructs an [`ApertureBladeCount`] from an integer blade count.
    #[must_use]
    pub const fn from_blade_count(count: i32) -> Self {
        match count {
            5 => Self::Five,
            6 => Self::Six,
            7 => Self::Seven,
            8 => Self::Eight,
            9 => Self::Nine,
            _ => Self::Circular,
        }
    }

    /// Returns the number of Fraunhofer diffraction starburst rays ($M = N$ if even, $2N$ if odd).
    #[must_use]
    pub const fn starburst_ray_count(self) -> usize {
        match self {
            Self::Circular => 0,
            Self::Five => 10,
            Self::Six => 6,
            Self::Seven => 14,
            Self::Eight => 8,
            Self::Nine => 18,
        }
    }

    /// Human-readable aperture blade label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Circular => "Circular (No Spikes)",
            Self::Five => "5 Blades (10 Rays)",
            Self::Six => "6 Blades (6 Rays)",
            Self::Seven => "7 Blades (14 Rays)",
            Self::Eight => "8 Blades (8 Rays)",
            Self::Nine => "9 Blades (18 Rays)",
        }
    }
}

/// Anamorphic optical horizontal squeeze/desqueeze factors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum AnamorphicDesqueeze {
    /// 1.0× (Standard Spherical Lens) — no anamorphic scaling.
    #[default]
    Spherical1_0x = 0,
    /// 1.25× Squeeze (Modern 16:9 to 2.22:1 / Irix Cine / Sirui).
    Desqueeze1_25x = 1,
    /// 1.33× Squeeze (16:9 to 2.39:1 `CinemaScope` widescreen).
    Desqueeze1_33x = 2,
    /// 1.50× Squeeze (3:2 sensor to 2.25:1 Scope / Sirui full frame).
    Desqueeze1_50x = 3,
    /// 1.60× Squeeze (3:2 sensor to 2.40:1 Scope / Atlas Mercury).
    Desqueeze1_60x = 4,
    /// 1.80× Squeeze (4:3 sensor to 2.40:1 Scope / Cooke Anamorphic/i).
    Desqueeze1_80x = 5,
    /// 2.00× Squeeze (Classic 4:3 Academy to 2.66:1 / 2.39:1 Panavision C-Series).
    Desqueeze2_00x = 6,
}

impl AnamorphicDesqueeze {
    /// Returns all canonical [`AnamorphicDesqueeze`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Spherical1_0x,
            Self::Desqueeze1_25x,
            Self::Desqueeze1_33x,
            Self::Desqueeze1_50x,
            Self::Desqueeze1_60x,
            Self::Desqueeze1_80x,
            Self::Desqueeze2_00x,
        ]
    }

    /// Integer code (`0..=6`) passed in GPU shader push constants and recipe serialization.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs an [`AnamorphicDesqueeze`] from its integer code (`0..=6`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Desqueeze1_25x,
            2 => Self::Desqueeze1_33x,
            3 => Self::Desqueeze1_50x,
            4 => Self::Desqueeze1_60x,
            5 => Self::Desqueeze1_80x,
            6 => Self::Desqueeze2_00x,
            _ => Self::Spherical1_0x,
        }
    }

    /// Horizontal expansion factor $`S_x` \ge 1.0$.
    #[must_use]
    pub const fn factor(self) -> f32 {
        match self {
            Self::Spherical1_0x => 1.00,
            Self::Desqueeze1_25x => 1.25,
            Self::Desqueeze1_33x => 1.333_333_4,
            Self::Desqueeze1_50x => 1.50,
            Self::Desqueeze1_60x => 1.60,
            Self::Desqueeze1_80x => 1.80,
            Self::Desqueeze2_00x => 2.00,
        }
    }

    /// Inverse horizontal squeeze factor ($1 / `S_x`$).
    #[must_use]
    pub const fn inv_factor(self) -> f32 {
        1.0 / self.factor()
    }

    /// Human-readable anamorphic squeeze label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Spherical1_0x => "1.0× (Spherical)",
            Self::Desqueeze1_25x => "1.25× Squeeze",
            Self::Desqueeze1_33x => "1.33× Squeeze",
            Self::Desqueeze1_50x => "1.50× Squeeze",
            Self::Desqueeze1_60x => "1.60× Squeeze",
            Self::Desqueeze1_80x => "1.80× Squeeze",
            Self::Desqueeze2_00x => "2.00× (Panavision)",
        }
    }

    /// Compact chip selector label.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::Spherical1_0x => "1.0×",
            Self::Desqueeze1_25x => "1.25×",
            Self::Desqueeze1_33x => "1.33×",
            Self::Desqueeze1_50x => "1.50×",
            Self::Desqueeze1_60x => "1.60×",
            Self::Desqueeze1_80x => "1.80×",
            Self::Desqueeze2_00x => "2.00×",
        }
    }
}

/// Cinematic aspect ratio framing mask profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FramingAspectRatio {
    /// Full sensor / Open gate (no crop or masking).
    #[default]
    OpenGate = 0,
    /// 16:9 Standard widescreen television / HDTV (`1.777...`).
    Ratio16x9 = 1,
    /// 1.85:1 Academy Flat theatrical release standard (`1.85`).
    Ratio1_85x1 = 2,
    /// 2.35:1 Classic 35mm anamorphic scope (`2.35`).
    Ratio2_35x1 = 3,
    /// 2.39:1 Modern `CinemaScope` / Panavision (`2.39`).
    Ratio2_39x1 = 4,
    /// 2.76:1 Ultra Panavision 70 / MGM 65 (`2.76`).
    Ratio2_76x1 = 5,
    /// 1.66:1 European Flat theatrical standard (`5:3 = 1.666...`).
    Ratio1_66x1 = 6,
    /// 1.375:1 Golden Age Academy Ratio (`11:8 = 1.375`).
    Ratio1_375x1 = 7,
    /// 1:1 Square Medium Format / 6x6 / Square (`1.0`).
    Ratio1x1 = 8,
    /// 4:5 Large format sheet film / Portrait print (`0.80`).
    Ratio4x5 = 9,
    /// 65:24 Ultra-wide panoramic format (`2.7083...`).
    Ratio65x24 = 10,
    /// 3:2 Classic 35mm still film format (`1.5`).
    Ratio3x2 = 11,
    /// 4:3 Medium format / classic broadcast (`1.333...`).
    Ratio4x3 = 12,
}

impl FramingAspectRatio {
    /// Highest valid integer code accepted by shader push constants and recipe validation.
    pub const MAX_CODE: i32 = 12;

    /// Returns all canonical [`FramingAspectRatio`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::OpenGate,
            Self::Ratio16x9,
            Self::Ratio1_85x1,
            Self::Ratio2_35x1,
            Self::Ratio2_39x1,
            Self::Ratio2_76x1,
            Self::Ratio1_66x1,
            Self::Ratio1_375x1,
            Self::Ratio1x1,
            Self::Ratio4x5,
            Self::Ratio65x24,
            Self::Ratio3x2,
            Self::Ratio4x3,
        ]
    }

    /// Integer code (`0..=12`) passed in GPU shader push constants and recipe serialization.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs a [`FramingAspectRatio`] from its integer code (`0..=12`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Ratio16x9,
            2 => Self::Ratio1_85x1,
            3 => Self::Ratio2_35x1,
            4 => Self::Ratio2_39x1,
            5 => Self::Ratio2_76x1,
            6 => Self::Ratio1_66x1,
            7 => Self::Ratio1_375x1,
            8 => Self::Ratio1x1,
            9 => Self::Ratio4x5,
            10 => Self::Ratio65x24,
            11 => Self::Ratio3x2,
            12 => Self::Ratio4x3,
            _ => Self::OpenGate,
        }
    }

    /// Target numerical aspect ratio ($W / H$). Returns `0.0` for [`Self::OpenGate`].
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "small rational aspect ratio terms (<= 276) fit losslessly in f32"
    )]
    pub const fn target_aspect_f32(self) -> f32 {
        match self.ratio_terms() {
            Some((w, h)) => (w as f32) / (h as f32),
            None => 0.0,
        }
    }

    /// Rational `(width, height)` ratio terms, or `None` for [`Self::OpenGate`].
    #[must_use]
    pub const fn ratio_terms(self) -> Option<(u32, u32)> {
        match self {
            Self::OpenGate => None,
            Self::Ratio16x9 => Some((16, 9)),
            Self::Ratio1_85x1 => Some((185, 100)),
            Self::Ratio2_35x1 => Some((235, 100)),
            Self::Ratio2_39x1 => Some((239, 100)),
            Self::Ratio2_76x1 => Some((276, 100)),
            Self::Ratio1_66x1 => Some((5, 3)),
            Self::Ratio1_375x1 => Some((11, 8)),
            Self::Ratio1x1 => Some((1, 1)),
            Self::Ratio4x5 => Some((4, 5)),
            Self::Ratio65x24 => Some((65, 24)),
            Self::Ratio3x2 => Some((3, 2)),
            Self::Ratio4x3 => Some((4, 3)),
        }
    }

    /// Human-readable framing aspect ratio label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OpenGate => "Open Gate (Full Sensor)",
            Self::Ratio16x9 => "16:9 (1.78:1 Widescreen)",
            Self::Ratio1_85x1 => "1.85:1 (Academy Flat)",
            Self::Ratio2_35x1 => "2.35:1 (Classic Scope)",
            Self::Ratio2_39x1 => "2.39:1 (CinemaScope)",
            Self::Ratio2_76x1 => "2.76:1 (Ultra Panavision)",
            Self::Ratio1_66x1 => "1.66:1 (European Flat)",
            Self::Ratio1_375x1 => "1.375:1 (Academy Standard)",
            Self::Ratio1x1 => "1:1 (Square Format)",
            Self::Ratio4x5 => "4:5 (Portrait Print)",
            Self::Ratio65x24 => "65:24 (Ultra-Wide Panorama)",
            Self::Ratio3x2 => "3:2 (35mm Still)",
            Self::Ratio4x3 => "4:3 (Medium Format)",
        }
    }

    /// Compact chip selector label.
    #[must_use]
    pub const fn short_label(self) -> &'static str {
        match self {
            Self::OpenGate => "GATE",
            Self::Ratio16x9 => "16:9",
            Self::Ratio1_85x1 => "1.85",
            Self::Ratio2_35x1 => "2.35",
            Self::Ratio2_39x1 => "2.39",
            Self::Ratio2_76x1 => "2.76",
            Self::Ratio1_66x1 => "1.66",
            Self::Ratio1_375x1 => "1.375",
            Self::Ratio1x1 => "1:1",
            Self::Ratio4x5 => "4:5",
            Self::Ratio65x24 => "65:24",
            Self::Ratio3x2 => "3:2",
            Self::Ratio4x3 => "4:3",
        }
    }
}

/// Shading opacity mode for viewfinder and finishing framing masks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum FramingMaskOpacity {
    /// 100% Solid black cinema crop (full delivery matte).
    #[default]
    Solid100 = 0,
    /// 75% Dark translucent matte guide.
    Matte75 = 1,
    /// 50% Studio preview matte guide.
    Matte50 = 2,
    /// 0% Shading (guide boundary lines only, full frame visible).
    LinesOnly = 3,
}

impl FramingMaskOpacity {
    /// Returns all canonical [`FramingMaskOpacity`] variants in selector order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::Solid100,
            Self::Matte75,
            Self::Matte50,
            Self::LinesOnly,
        ]
    }

    /// Integer code (`0..=3`) passed in GPU shader push constants and recipe serialization.
    #[must_use]
    pub const fn code(self) -> i32 {
        self as i32
    }

    /// Reconstructs a [`FramingMaskOpacity`] from its integer code (`0..=3`).
    #[must_use]
    pub const fn from_code(code: i32) -> Self {
        match code {
            1 => Self::Matte75,
            2 => Self::Matte50,
            3 => Self::LinesOnly,
            _ => Self::Solid100,
        }
    }

    /// Mask alpha opacity value $\in [0.0, 1.0]$.
    #[must_use]
    pub const fn alpha(self) -> f32 {
        match self {
            Self::Solid100 => 1.00,
            Self::Matte75 => 0.75,
            Self::Matte50 => 0.50,
            Self::LinesOnly => 0.00,
        }
    }

    /// Human-readable opacity label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Solid100 => "100% Solid Matte",
            Self::Matte75 => "75% Dark Matte",
            Self::Matte50 => "50% Studio Matte",
            Self::LinesOnly => "Lines Only (0% Matte)",
        }
    }
}
