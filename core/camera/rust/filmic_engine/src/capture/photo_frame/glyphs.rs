//! Sub-pixel anti-aliased SDF geometric stroke glyph table and linear-light text rasterizer
//! for photographic print borders and 35mm film rebates.

use crate::{
    color_science::{iec_61966_2_1_oetf, srgb_u8_to_linear_lut},
    constants::{RGB_CHANNELS, U8_MAX_F32},
    pipeline::RgbBuffer,
};

/// Anti-aliasing feather half-width in pixels (`0.5px` inside and `0.5px` outside stroke edge).
const SDF_FEATHER_HALF_PX: f32 = 0.50;
/// Total anti-aliasing ramp width in pixels (`1.0px` tight smoothstep transition).
const SDF_FEATHER_SPAN_PX: f32 = 1.00;
/// Space advance width in normalized cap-height units.
const SPACE_ADVANCE: f32 = 0.40;
/// Punctuation dot advance width (`.` decimal point).
const DOT_ADVANCE: f32 = 0.28;
/// Centered middle-dot separator advance width (`·`).
const MIDDOT_ADVANCE: f32 = 0.32;
/// Narrow glyph advance width (`I`, `1`, `:`, `|`, `,`, `'`, `"`, `°`, `(`, `)`).
const NARROW_ADVANCE: f32 = 0.36;
/// Compact slash advance width (`/`) for `1/125s` and `f/1.8`.
const SLASH_ADVANCE: f32 = 0.48;
/// Lowercase aperture `f` advance width.
const LOWER_F_ADVANCE: f32 = 0.42;
/// Lowercase `s` and `x` advance width.
const LOWER_STD_ADVANCE: f32 = 0.50;
/// Lowercase `m` advance width (`mm` focal-length suffix).
const LOWER_M_ADVANCE: f32 = 0.76;
/// Standard uppercase/digit advance width (`A-Z`, `0-9`, symbols).
const STD_ADVANCE: f32 = 0.62;
/// Slightly wider bowl/arch advance width (`O`, `Q`, `G`).
const ROUND_ADVANCE: f32 = 0.64;
/// Uppercase `R` advance width with balanced right leg clearance.
const R_ADVANCE: f32 = 0.63;
/// Uppercase `M` advance width with symmetric sidebearings.
const M_ADVANCE: f32 = 0.82;
/// Wide glyph advance width (`W`, `∞`).
const WIDE_ADVANCE: f32 = 0.84;
/// Normalized vertical descender bound covering `,` (`1.12`), `Q`/`|` (`1.04`), and `_` (`1.02`).
const GLYPH_DESCENDER_LIMIT: f32 = 1.14;
/// Extra bounding-box safety margin in pixels around SDF feather bounds.
const BBOX_MARGIN_PX: f32 = 1.5;
/// Minimum cap height in pixels required for readable SDF rasterization.
const MIN_RENDERABLE_CAP_HEIGHT_PX: f32 = 2.0;
/// Maximum number of line segments in any glyph definition.
const MAX_GLYPH_SEGMENTS: usize = 16;
/// Degenerate segment squared-length floor.
const MIN_SEG_LEN_SQ: f32 = 1e-8;

/// Single normalized `[0..width] x [0..1]` line segment `(x0, y0, x1, y1)` where `y = 0` is cap top and `y = 1` is baseline.
type Seg = (f32, f32, f32, f32);

const SEG_A: &[Seg] = &[
    (0.04, 1.0, 0.31, 0.0),
    (0.31, 0.0, 0.58, 1.0),
    (0.13, 0.64, 0.49, 0.64),
];
const SEG_B: &[Seg] = &[
    (0.06, 0.0, 0.06, 1.0),
    (0.06, 0.0, 0.41, 0.0),
    (0.41, 0.0, 0.53, 0.12),
    (0.53, 0.12, 0.53, 0.36),
    (0.53, 0.36, 0.41, 0.48),
    (0.06, 0.48, 0.43, 0.48),
    (0.43, 0.48, 0.56, 0.62),
    (0.56, 0.62, 0.56, 0.86),
    (0.56, 0.86, 0.43, 1.0),
    (0.43, 1.0, 0.06, 1.0),
];
const SEG_C: &[Seg] = &[
    (0.55, 0.16, 0.41, 0.0),
    (0.41, 0.0, 0.18, 0.0),
    (0.18, 0.0, 0.05, 0.18),
    (0.05, 0.18, 0.05, 0.82),
    (0.05, 0.82, 0.18, 1.0),
    (0.18, 1.0, 0.41, 1.0),
    (0.41, 1.0, 0.55, 0.84),
];
const SEG_D: &[Seg] = &[
    (0.06, 0.0, 0.06, 1.0),
    (0.06, 0.0, 0.38, 0.0),
    (0.38, 0.0, 0.56, 0.20),
    (0.56, 0.20, 0.56, 0.80),
    (0.56, 0.80, 0.38, 1.0),
    (0.38, 1.0, 0.06, 1.0),
];
const SEG_E: &[Seg] = &[
    (0.06, 0.0, 0.06, 1.0),
    (0.06, 0.0, 0.53, 0.0),
    (0.06, 0.48, 0.43, 0.48),
    (0.06, 1.0, 0.55, 1.0),
];
const SEG_F: &[Seg] = &[
    (0.06, 0.0, 0.06, 1.0),
    (0.06, 0.0, 0.53, 0.0),
    (0.06, 0.48, 0.41, 0.48),
];
const SEG_G: &[Seg] = &[
    (0.57, 0.16, 0.43, 0.0),
    (0.43, 0.0, 0.18, 0.0),
    (0.18, 0.0, 0.05, 0.18),
    (0.05, 0.18, 0.05, 0.82),
    (0.05, 0.82, 0.18, 1.0),
    (0.18, 1.0, 0.45, 1.0),
    (0.45, 1.0, 0.57, 0.84),
    (0.57, 0.84, 0.57, 0.54),
    (0.33, 0.54, 0.57, 0.54),
];
const SEG_H: &[Seg] = &[
    (0.06, 0.0, 0.06, 1.0),
    (0.56, 0.0, 0.56, 1.0),
    (0.06, 0.48, 0.56, 0.48),
];
const SEG_I: &[Seg] = &[
    (0.06, 0.0, 0.30, 0.0),
    (0.18, 0.0, 0.18, 1.0),
    (0.06, 1.0, 0.30, 1.0),
];
const SEG_J: &[Seg] = &[
    (0.48, 0.0, 0.48, 0.82),
    (0.48, 0.82, 0.34, 1.0),
    (0.34, 1.0, 0.16, 1.0),
    (0.16, 1.0, 0.05, 0.84),
];
const SEG_K: &[Seg] = &[
    (0.06, 0.0, 0.06, 1.0),
    (0.55, 0.0, 0.08, 0.52),
    (0.20, 0.40, 0.57, 1.0),
];
const SEG_L: &[Seg] = &[(0.06, 0.0, 0.06, 1.0), (0.06, 1.0, 0.53, 1.0)];
const SEG_M: &[Seg] = &[
    (0.06, 1.0, 0.06, 0.0),
    (0.06, 0.0, 0.41, 0.60),
    (0.41, 0.60, 0.76, 0.0),
    (0.76, 0.0, 0.76, 1.0),
];
const SEG_N: &[Seg] = &[
    (0.06, 1.0, 0.06, 0.0),
    (0.06, 0.0, 0.56, 1.0),
    (0.56, 1.0, 0.56, 0.0),
];
const SEG_O: &[Seg] = &[
    (0.19, 0.0, 0.45, 0.0),
    (0.45, 0.0, 0.59, 0.18),
    (0.59, 0.18, 0.59, 0.82),
    (0.59, 0.82, 0.45, 1.0),
    (0.45, 1.0, 0.19, 1.0),
    (0.19, 1.0, 0.05, 0.82),
    (0.05, 0.82, 0.05, 0.18),
    (0.05, 0.18, 0.19, 0.0),
];
const SEG_P: &[Seg] = &[
    (0.06, 0.0, 0.06, 1.0),
    (0.06, 0.0, 0.41, 0.0),
    (0.41, 0.0, 0.55, 0.14),
    (0.55, 0.14, 0.55, 0.38),
    (0.55, 0.38, 0.41, 0.52),
    (0.41, 0.52, 0.06, 0.52),
];
const SEG_Q: &[Seg] = &[
    (0.19, 0.0, 0.45, 0.0),
    (0.45, 0.0, 0.59, 0.18),
    (0.59, 0.18, 0.59, 0.82),
    (0.59, 0.82, 0.45, 1.0),
    (0.45, 1.0, 0.19, 1.0),
    (0.19, 1.0, 0.05, 0.82),
    (0.05, 0.82, 0.05, 0.18),
    (0.05, 0.18, 0.19, 0.0),
    (0.36, 0.72, 0.60, 1.04),
];
const SEG_R: &[Seg] = &[
    (0.06, 0.0, 0.06, 1.0),
    (0.06, 0.0, 0.41, 0.0),
    (0.41, 0.0, 0.55, 0.14),
    (0.55, 0.14, 0.55, 0.37),
    (0.55, 0.37, 0.41, 0.50),
    (0.41, 0.50, 0.06, 0.50),
    (0.34, 0.50, 0.57, 1.0),
];
const SEG_S: &[Seg] = &[
    (0.53, 0.14, 0.41, 0.0),
    (0.41, 0.0, 0.18, 0.0),
    (0.18, 0.0, 0.06, 0.14),
    (0.06, 0.14, 0.06, 0.34),
    (0.06, 0.34, 0.18, 0.46),
    (0.18, 0.46, 0.43, 0.52),
    (0.43, 0.52, 0.55, 0.66),
    (0.55, 0.66, 0.55, 0.86),
    (0.55, 0.86, 0.41, 1.0),
    (0.41, 1.0, 0.18, 1.0),
    (0.18, 1.0, 0.05, 0.86),
];
const SEG_T: &[Seg] = &[(0.03, 0.0, 0.59, 0.0), (0.31, 0.0, 0.31, 1.0)];
const SEG_U: &[Seg] = &[
    (0.06, 0.0, 0.06, 0.82),
    (0.06, 0.82, 0.18, 1.0),
    (0.18, 1.0, 0.44, 1.0),
    (0.44, 1.0, 0.56, 0.82),
    (0.56, 0.82, 0.56, 0.0),
];
const SEG_V: &[Seg] = &[(0.04, 0.0, 0.31, 1.0), (0.31, 1.0, 0.58, 0.0)];
const SEG_W: &[Seg] = &[
    (0.04, 0.0, 0.22, 1.0),
    (0.22, 1.0, 0.42, 0.32),
    (0.42, 0.32, 0.62, 1.0),
    (0.62, 1.0, 0.80, 0.0),
];
const SEG_X: &[Seg] = &[(0.05, 0.0, 0.57, 1.0), (0.57, 0.0, 0.05, 1.0)];
const SEG_Y: &[Seg] = &[
    (0.04, 0.0, 0.31, 0.48),
    (0.58, 0.0, 0.31, 0.48),
    (0.31, 0.48, 0.31, 1.0),
];
const SEG_Z: &[Seg] = &[
    (0.05, 0.0, 0.57, 0.0),
    (0.57, 0.0, 0.05, 1.0),
    (0.05, 1.0, 0.57, 1.0),
];

// Lowercase SI & optical unit glyphs (`mm`, `s`, `f/`, `x`).
const SEG_LOWER_M: &[Seg] = &[
    (0.06, 0.36, 0.06, 1.0),
    (0.06, 0.48, 0.16, 0.36),
    (0.16, 0.36, 0.28, 0.36),
    (0.28, 0.36, 0.38, 0.48),
    (0.38, 0.48, 0.38, 1.0),
    (0.38, 0.48, 0.48, 0.36),
    (0.48, 0.36, 0.60, 0.36),
    (0.60, 0.36, 0.70, 0.48),
    (0.70, 0.48, 0.70, 1.0),
];
const SEG_LOWER_S: &[Seg] = &[
    (0.42, 0.45, 0.33, 0.36),
    (0.33, 0.36, 0.15, 0.36),
    (0.15, 0.36, 0.06, 0.45),
    (0.06, 0.45, 0.06, 0.57),
    (0.06, 0.57, 0.16, 0.65),
    (0.16, 0.65, 0.34, 0.70),
    (0.34, 0.70, 0.44, 0.79),
    (0.44, 0.79, 0.44, 0.91),
    (0.44, 0.91, 0.33, 1.0),
    (0.33, 1.0, 0.15, 1.0),
    (0.15, 1.0, 0.05, 0.91),
];
const SEG_LOWER_F: &[Seg] = &[
    (0.38, 0.06, 0.30, 0.0),
    (0.30, 0.0, 0.22, 0.0),
    (0.22, 0.0, 0.16, 0.12),
    (0.16, 0.12, 0.16, 1.0),
    (0.04, 0.40, 0.34, 0.40),
];
const SEG_LOWER_X: &[Seg] = &[(0.05, 0.36, 0.43, 1.0), (0.43, 0.36, 0.05, 1.0)];

const SEG_0: &[Seg] = &[
    (0.18, 0.0, 0.44, 0.0),
    (0.44, 0.0, 0.56, 0.18),
    (0.56, 0.18, 0.56, 0.82),
    (0.56, 0.82, 0.44, 1.0),
    (0.44, 1.0, 0.18, 1.0),
    (0.18, 1.0, 0.06, 0.82),
    (0.06, 0.82, 0.06, 0.18),
    (0.06, 0.18, 0.18, 0.0),
    (0.14, 0.80, 0.48, 0.20),
];
const SEG_1: &[Seg] = &[
    (0.08, 0.18, 0.21, 0.0),
    (0.21, 0.0, 0.21, 1.0),
    (0.08, 1.0, 0.33, 1.0),
];
const SEG_2: &[Seg] = &[
    (0.06, 0.18, 0.18, 0.0),
    (0.18, 0.0, 0.44, 0.0),
    (0.44, 0.0, 0.56, 0.16),
    (0.56, 0.16, 0.56, 0.36),
    (0.56, 0.36, 0.06, 1.0),
    (0.06, 1.0, 0.57, 1.0),
];
const SEG_3: &[Seg] = &[
    (0.06, 0.14, 0.18, 0.0),
    (0.18, 0.0, 0.44, 0.0),
    (0.44, 0.0, 0.56, 0.16),
    (0.56, 0.16, 0.56, 0.36),
    (0.56, 0.36, 0.42, 0.48),
    (0.24, 0.48, 0.44, 0.48),
    (0.44, 0.48, 0.57, 0.64),
    (0.57, 0.64, 0.57, 0.84),
    (0.57, 0.84, 0.44, 1.0),
    (0.44, 1.0, 0.18, 1.0),
    (0.18, 1.0, 0.06, 0.86),
];
const SEG_4: &[Seg] = &[
    (0.44, 1.0, 0.44, 0.0),
    (0.44, 0.0, 0.04, 0.66),
    (0.04, 0.66, 0.57, 0.66),
];
const SEG_5: &[Seg] = &[
    (0.54, 0.0, 0.08, 0.0),
    (0.08, 0.0, 0.06, 0.46),
    (0.06, 0.46, 0.42, 0.46),
    (0.42, 0.46, 0.56, 0.60),
    (0.56, 0.60, 0.56, 0.84),
    (0.56, 0.84, 0.42, 1.0),
    (0.42, 1.0, 0.18, 1.0),
    (0.18, 1.0, 0.06, 0.86),
];
const SEG_6: &[Seg] = &[
    (0.50, 0.12, 0.38, 0.0),
    (0.38, 0.0, 0.18, 0.0),
    (0.18, 0.0, 0.06, 0.20),
    (0.06, 0.20, 0.06, 0.82),
    (0.06, 0.82, 0.18, 1.0),
    (0.18, 1.0, 0.44, 1.0),
    (0.44, 1.0, 0.56, 0.84),
    (0.56, 0.84, 0.56, 0.62),
    (0.56, 0.62, 0.42, 0.48),
    (0.42, 0.48, 0.06, 0.48),
];
const SEG_7: &[Seg] = &[(0.04, 0.0, 0.57, 0.0), (0.57, 0.0, 0.20, 1.0)];
const SEG_8: &[Seg] = &[
    (0.18, 0.0, 0.44, 0.0),
    (0.44, 0.0, 0.56, 0.14),
    (0.56, 0.14, 0.56, 0.34),
    (0.56, 0.34, 0.44, 0.48),
    (0.44, 0.48, 0.18, 0.48),
    (0.18, 0.48, 0.06, 0.34),
    (0.06, 0.34, 0.06, 0.14),
    (0.06, 0.14, 0.18, 0.0),
    (0.44, 0.48, 0.57, 0.62),
    (0.57, 0.62, 0.57, 0.86),
    (0.57, 0.86, 0.44, 1.0),
    (0.44, 1.0, 0.18, 1.0),
    (0.18, 1.0, 0.05, 0.86),
    (0.05, 0.86, 0.05, 0.62),
    (0.05, 0.62, 0.18, 0.48),
];
const SEG_9: &[Seg] = &[
    (0.56, 0.52, 0.20, 0.52),
    (0.20, 0.52, 0.06, 0.38),
    (0.06, 0.38, 0.06, 0.16),
    (0.06, 0.16, 0.20, 0.0),
    (0.20, 0.0, 0.44, 0.0),
    (0.44, 0.0, 0.56, 0.18),
    (0.56, 0.18, 0.56, 0.82),
    (0.56, 0.82, 0.42, 1.0),
    (0.42, 1.0, 0.18, 1.0),
    (0.18, 1.0, 0.08, 0.88),
];

const SEG_SLASH: &[Seg] = &[(0.05, 1.02, 0.43, -0.02)];
const SEG_DASH: &[Seg] = &[(0.08, 0.50, 0.52, 0.50)];
const SEG_PLUS: &[Seg] = &[(0.08, 0.50, 0.52, 0.50), (0.30, 0.24, 0.30, 0.76)];
const SEG_DOT: &[Seg] = &[(0.14, 0.93, 0.14, 0.98)];
const SEG_MIDDOT: &[Seg] = &[(0.16, 0.47, 0.16, 0.53)];
const SEG_COLON: &[Seg] = &[(0.18, 0.28, 0.18, 0.32), (0.18, 0.76, 0.18, 0.80)];
const SEG_PIPE: &[Seg] = &[(0.18, -0.04, 0.18, 1.04)];
const SEG_HASH: &[Seg] = &[
    (0.18, 0.06, 0.12, 0.94),
    (0.46, 0.06, 0.40, 0.94),
    (0.04, 0.36, 0.56, 0.36),
    (0.02, 0.66, 0.54, 0.66),
];
const SEG_AMP: &[Seg] = &[
    (0.56, 1.0, 0.10, 0.34),
    (0.10, 0.34, 0.10, 0.14),
    (0.10, 0.14, 0.24, 0.0),
    (0.24, 0.0, 0.40, 0.14),
    (0.40, 0.14, 0.06, 0.68),
    (0.06, 0.68, 0.06, 0.86),
    (0.06, 0.86, 0.22, 1.0),
    (0.22, 1.0, 0.54, 0.62),
];
const SEG_ARROW: &[Seg] = &[(0.10, 0.18, 0.50, 0.50), (0.50, 0.50, 0.10, 0.82)];
const SEG_LPAREN: &[Seg] = &[
    (0.28, 0.0, 0.12, 0.30),
    (0.12, 0.30, 0.12, 0.70),
    (0.12, 0.70, 0.28, 1.0),
];
const SEG_RPAREN: &[Seg] = &[
    (0.08, 0.0, 0.24, 0.30),
    (0.24, 0.30, 0.24, 0.70),
    (0.24, 0.70, 0.08, 1.0),
];
const SEG_COMMA: &[Seg] = &[(0.20, 0.90, 0.12, 1.12)];
const SEG_UNDERSCORE: &[Seg] = &[(0.04, 1.02, 0.56, 1.02)];
const SEG_APOSTROPHE: &[Seg] = &[(0.18, 0.02, 0.14, 0.28)];
const SEG_QUOTE: &[Seg] = &[(0.10, 0.02, 0.08, 0.28), (0.26, 0.02, 0.24, 0.28)];
const SEG_DEGREE: &[Seg] = &[
    (0.14, 0.04, 0.26, 0.04),
    (0.26, 0.04, 0.30, 0.14),
    (0.30, 0.14, 0.26, 0.24),
    (0.26, 0.24, 0.14, 0.24),
    (0.14, 0.24, 0.10, 0.14),
    (0.10, 0.14, 0.14, 0.04),
];
const SEG_PERCENT: &[Seg] = &[
    (0.08, 0.98, 0.54, 0.02),
    (0.10, 0.06, 0.22, 0.06),
    (0.22, 0.06, 0.22, 0.26),
    (0.22, 0.26, 0.10, 0.26),
    (0.10, 0.26, 0.10, 0.06),
    (0.40, 0.74, 0.52, 0.74),
    (0.52, 0.74, 0.52, 0.94),
    (0.52, 0.94, 0.40, 0.94),
    (0.40, 0.94, 0.40, 0.74),
];
const SEG_INFINITY: &[Seg] = &[
    (0.40, 0.50, 0.22, 0.28),
    (0.22, 0.28, 0.06, 0.38),
    (0.06, 0.38, 0.06, 0.62),
    (0.06, 0.62, 0.22, 0.72),
    (0.22, 0.72, 0.58, 0.28),
    (0.58, 0.28, 0.74, 0.38),
    (0.74, 0.38, 0.74, 0.62),
    (0.74, 0.62, 0.58, 0.72),
    (0.58, 0.72, 0.40, 0.50),
];

fn lookup_glyph(ch: char) -> (&'static [Seg], f32) {
    match ch {
        'm' => return (SEG_LOWER_M, LOWER_M_ADVANCE),
        's' => return (SEG_LOWER_S, LOWER_STD_ADVANCE),
        'f' | 'ƒ' => return (SEG_LOWER_F, LOWER_F_ADVANCE),
        'x' => return (SEG_LOWER_X, LOWER_STD_ADVANCE),
        _ => {}
    }
    match ch.to_ascii_uppercase() {
        'A' => (SEG_A, STD_ADVANCE),
        'B' => (SEG_B, STD_ADVANCE),
        'C' => (SEG_C, STD_ADVANCE),
        'D' => (SEG_D, STD_ADVANCE),
        'E' => (SEG_E, STD_ADVANCE),
        'F' => (SEG_F, STD_ADVANCE),
        'G' => (SEG_G, ROUND_ADVANCE),
        'H' => (SEG_H, STD_ADVANCE),
        'I' => (SEG_I, NARROW_ADVANCE),
        'J' => (SEG_J, STD_ADVANCE),
        'K' => (SEG_K, STD_ADVANCE),
        'L' => (SEG_L, STD_ADVANCE),
        'M' => (SEG_M, M_ADVANCE),
        'N' => (SEG_N, STD_ADVANCE),
        'O' => (SEG_O, ROUND_ADVANCE),
        'P' => (SEG_P, STD_ADVANCE),
        'Q' => (SEG_Q, ROUND_ADVANCE),
        'R' => (SEG_R, R_ADVANCE),
        'S' => (SEG_S, STD_ADVANCE),
        'T' => (SEG_T, STD_ADVANCE),
        'U' => (SEG_U, STD_ADVANCE),
        'V' => (SEG_V, STD_ADVANCE),
        'W' => (SEG_W, WIDE_ADVANCE),
        'X' | '×' => (SEG_X, STD_ADVANCE),
        'Y' => (SEG_Y, STD_ADVANCE),
        'Z' => (SEG_Z, STD_ADVANCE),
        '0' => (SEG_0, STD_ADVANCE),
        '1' => (SEG_1, NARROW_ADVANCE),
        '2' => (SEG_2, STD_ADVANCE),
        '3' => (SEG_3, STD_ADVANCE),
        '4' => (SEG_4, STD_ADVANCE),
        '5' => (SEG_5, STD_ADVANCE),
        '6' => (SEG_6, STD_ADVANCE),
        '7' => (SEG_7, STD_ADVANCE),
        '8' => (SEG_8, STD_ADVANCE),
        '9' => (SEG_9, STD_ADVANCE),
        '/' => (SEG_SLASH, SLASH_ADVANCE),
        '-' | '−' | '–' => (SEG_DASH, STD_ADVANCE),
        '+' => (SEG_PLUS, STD_ADVANCE),
        '.' => (SEG_DOT, DOT_ADVANCE),
        ',' => (SEG_COMMA, NARROW_ADVANCE),
        '_' => (SEG_UNDERSCORE, STD_ADVANCE),
        '\'' | '‘' | '’' => (SEG_APOSTROPHE, NARROW_ADVANCE),
        '"' | '“' | '”' => (SEG_QUOTE, NARROW_ADVANCE),
        '°' => (SEG_DEGREE, NARROW_ADVANCE),
        '%' => (SEG_PERCENT, STD_ADVANCE),
        '∞' => (SEG_INFINITY, WIDE_ADVANCE),
        '·' | '•' => (SEG_MIDDOT, MIDDOT_ADVANCE),
        ':' => (SEG_COLON, NARROW_ADVANCE),
        '|' => (SEG_PIPE, NARROW_ADVANCE),
        '#' => (SEG_HASH, STD_ADVANCE),
        '&' => (SEG_AMP, STD_ADVANCE),
        '>' | '►' | '▸' => (SEG_ARROW, STD_ADVANCE),
        '(' => (SEG_LPAREN, NARROW_ADVANCE),
        ')' => (SEG_RPAREN, NARROW_ADVANCE),
        _ => (&[], SPACE_ADVANCE),
    }
}

/// Optical pair-kerning adjustment in cap-height (`em`) units.
#[inline]
fn pair_kerning_em(prev: char, next: char) -> f32 {
    match (prev, next) {
        ('f' | 'F' | 'ƒ', '/') => -0.07,
        ('A', 'V' | 'W' | 'T' | 'Y') | ('V' | 'W' | 'T' | 'Y', 'A') => -0.05,
        ('/', '1') | ('L', 'T' | 'V' | 'W' | 'Y') | ('T', 'O' | 'C' | 'G') => -0.04,
        (d, '.') | ('.', d) if d.is_ascii_digit() => -0.04,
        (d, 'm' | 's' | 'x') if d.is_ascii_digit() => -0.03,
        (_, '/') | ('/', _) => -0.03,
        ('R' | 'r', 'O' | 'o' | 'C' | 'G' | 'Q') => -0.025,
        ('m', 'm') | ('O' | 'o', 'M' | 'X' | 'V' | 'W' | 'Y' | 'T') => -0.02,
        _ => 0.0,
    }
}

/// Measures the total rendered width in pixels of `text` at `cap_height_px` and `tracking_em`.
#[must_use]
pub fn measure_sdf_text_width(text: &str, cap_height_px: f32, tracking_em: f32) -> f32 {
    if text.is_empty() || cap_height_px <= 0.0 {
        return 0.0;
    }
    let mut total_em = 0.0_f32;
    let mut prev_ch: Option<char> = None;
    for ch in text.chars() {
        if let Some(prev) = prev_ch {
            total_em += tracking_em + pair_kerning_em(prev, ch);
        }
        let (_, adv) = lookup_glyph(ch);
        total_em += adv;
        prev_ch = Some(ch);
    }
    (total_em * cap_height_px).max(0.0)
}

/// Hermite smoothstep ramp in `[0.0, 1.0]` for crisp sub-pixel SDF edge anti-aliasing.
#[inline]
pub(super) fn smoothstep01(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

#[inline]
fn point_to_segment_dist_sq(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let vx = x1 - x0;
    let vy = y1 - y0;
    let wx = px - x0;
    let wy = py - y0;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > MIN_SEG_LEN_SQ {
        ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (x0 + t * vx);
    let dy = py - (y0 + t * vy);
    dx * dx + dy * dy
}

#[inline]
// SAFETY-OF-CAST: Clamped [0.0, 255.0] sRGB-encoded values fit in u8.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "sRGB OETF output is clamped to [0.0, 255.0] before u8 cast"
)]
fn linear_to_srgb_u8(lin: f32) -> u8 {
    (iec_61966_2_1_oetf(lin) * U8_MAX_F32)
        .clamp(0.0, U8_MAX_F32)
        .round() as u8
}

/// Alpha-blends `rgb` onto `(x, y)` in linear light so bright text on dark mats never thins out.
#[inline]
pub fn blend_pixel(buf: &mut RgbBuffer, x: u32, y: u32, rgb: [u8; RGB_CHANNELS], alpha: f32) {
    if x >= buf.width || y >= buf.height || alpha <= 0.0 {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let idx = ((y as usize) * (buf.width as usize) + (x as usize)) * RGB_CHANNELS;
    if a >= 1.0 {
        buf.pixels[idx..idx + RGB_CHANNELS].copy_from_slice(&rgb);
        return;
    }
    let to_lin = srgb_u8_to_linear_lut();
    for (c, &src_c) in rgb.iter().enumerate() {
        let dst_lin = to_lin[usize::from(buf.pixels[idx + c])];
        let src_lin = to_lin[usize::from(src_c)];
        buf.pixels[idx + c] = linear_to_srgb_u8(dst_lin + (src_lin - dst_lin) * a);
    }
}

/// Parameters for drawing a single anti-aliased SDF text string onto an [`RgbBuffer`].
#[derive(Debug, Clone, Copy)]
pub struct TextDrawStyle {
    /// Cap height in pixels.
    pub cap_height_px: f32,
    /// Stroke radius (half stroke thickness) in pixels.
    pub stroke_radius_px: f32,
    /// Inter-character tracking in em units (`0.14` typical for engraved caps).
    pub tracking_em: f32,
    /// Foreground RGB color.
    pub color: [u8; RGB_CHANNELS],
    /// Overall opacity (`[0.0, 1.0]`).
    pub opacity: f32,
}

// SAFETY-OF-CAST: Pixel bounding boxes are clamped to [0, buf.width/height] before u32 cast.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped non-negative pixel coordinates fit within u32 and f32"
)]
fn rasterize_single_glyph(
    buf: &mut RgbBuffer,
    segs: &[Seg],
    adv_em: f32,
    cursor_x: f32,
    origin_y: f32,
    style: TextDrawStyle,
) {
    let max_w = buf.width as f32;
    let max_h = buf.height as f32;
    let outer_edge = style.stroke_radius_px + SDF_FEATHER_HALF_PX;
    let outer_edge_sq = outer_edge * outer_edge;
    let pad = outer_edge + BBOX_MARGIN_PX;

    let mut px_segs = [(0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32); MAX_GLYPH_SEGMENTS];
    let seg_count = segs.len().min(MAX_GLYPH_SEGMENTS);
    for (dst, &(sx0, sy0, sx1, sy1)) in px_segs[..seg_count].iter_mut().zip(segs.iter()) {
        *dst = (
            cursor_x + sx0 * style.cap_height_px,
            origin_y + sy0 * style.cap_height_px,
            cursor_x + sx1 * style.cap_height_px,
            origin_y + sy1 * style.cap_height_px,
        );
    }

    let col_start = (cursor_x - pad).floor().clamp(0.0, max_w) as u32;
    let col_end = (cursor_x + adv_em * style.cap_height_px + pad)
        .ceil()
        .clamp(0.0, max_w) as u32;
    let row_start = (origin_y - pad).floor().clamp(0.0, max_h) as u32;
    let row_end = (origin_y + style.cap_height_px * GLYPH_DESCENDER_LIMIT + pad)
        .ceil()
        .clamp(0.0, max_h) as u32;

    for py in row_start..row_end {
        let sample_y = (py as f32) + 0.5;
        for px in col_start..col_end {
            let sample_x = (px as f32) + 0.5;
            let mut min_d_sq = outer_edge_sq;
            for &(x0, y0, x1, y1) in &px_segs[..seg_count] {
                let d_sq = point_to_segment_dist_sq(sample_x, sample_y, x0, y0, x1, y1);
                if d_sq < min_d_sq {
                    min_d_sq = d_sq;
                }
            }
            if min_d_sq < outer_edge_sq {
                let min_d = min_d_sq.sqrt();
                let raw_t = (outer_edge - min_d) / SDF_FEATHER_SPAN_PX;
                let coverage = smoothstep01(raw_t);
                if coverage > 0.0 {
                    blend_pixel(buf, px, py, style.color, coverage * style.opacity);
                }
            }
        }
    }
}

/// Cubic Bézier tessellation subdivisions per hook of the Filmic cursive `ƒ` emblem.
const CURSIVE_F_BEZIER_STEPS: usize = 6;
/// Total polyline segments for the cursive `ƒ` stem (`6` lower hook + `1` stem + `6` upper hook).
const CURSIVE_F_STEM_SEGMENTS: usize = CURSIVE_F_BEZIER_STEPS * 2 + 1;
/// Normalized medallion-radius cubic control points matching `filmic_app_icon.svg` (`cx=110, cy=117, r=22.5`).
const CURSIVE_F_LOWER_HOOK: [(f32, f32); 4] = [
    (-0.480, 0.507),
    (-0.284, 0.604),
    (-0.160, 0.471),
    (-0.089, 0.204),
];
const CURSIVE_F_UPPER_HOOK: [(f32, f32); 4] = [
    (0.098, -0.240),
    (0.169, -0.507),
    (0.302, -0.640),
    (0.507, -0.542),
];
const CURSIVE_F_CROSSBAR: Seg = (-0.320, -0.036, 0.329, -0.036);
const CURSIVE_F_STEM_RADIUS_FRAC: f32 = 0.098;
const CURSIVE_F_BAR_RADIUS_FRAC: f32 = 0.080;
const CURSIVE_F_MIN_STEM_RADIUS_PX: f32 = 0.55;
const CURSIVE_F_MIN_BAR_RADIUS_PX: f32 = 0.48;
const CURSIVE_F_MIN_DRAW_RADIUS_PX: f32 = 1.6;

#[inline]
fn eval_cubic_bezier(pts: [(f32, f32); 4], t: f32) -> (f32, f32) {
    let u = 1.0 - t;
    let uu = u * u;
    let tt = t * t;
    let b0 = uu * u;
    let b1 = 3.0 * uu * t;
    let b2 = 3.0 * u * tt;
    let b3 = tt * t;
    (
        b0 * pts[0].0 + b1 * pts[1].0 + b2 * pts[2].0 + b3 * pts[3].0,
        b0 * pts[0].1 + b1 * pts[1].1 + b2 * pts[2].1 + b3 * pts[3].1,
    )
}

/// Rasterizes Filmic's canonical cursive sensitometric S-curve `ƒ` emblem centered at `(cx, cy)`
/// inside a medallion of `radius` pixels using exact union SDF anti-aliasing in linear light.
// SAFETY-OF-CAST: Clamped non-negative pixel coordinates fit within u32 and f32.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped non-negative pixel coordinates fit within u32 and f32"
)]
pub(crate) fn draw_filmic_cursive_f_mark(
    buf: &mut RgbBuffer,
    cx: f32,
    cy: f32,
    radius: f32,
    color: [u8; RGB_CHANNELS],
    opacity: f32,
) {
    if radius < CURSIVE_F_MIN_DRAW_RADIUS_PX || buf.width == 0 || buf.height == 0 || opacity <= 0.0
    {
        return;
    }

    let stem_r = (radius * CURSIVE_F_STEM_RADIUS_FRAC).max(CURSIVE_F_MIN_STEM_RADIUS_PX);
    let bar_r = (radius * CURSIVE_F_BAR_RADIUS_FRAC).max(CURSIVE_F_MIN_BAR_RADIUS_PX);
    let map_pt = |(nx, ny): (f32, f32)| -> (f32, f32) { (cx + nx * radius, cy + ny * radius) };

    let mut stem_segs = [(0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32); CURSIVE_F_STEM_SEGMENTS];
    let mut seg_idx = 0usize;

    let mut prev = map_pt(CURSIVE_F_LOWER_HOOK[0]);
    for step in 1..=CURSIVE_F_BEZIER_STEPS {
        let t = (step as f32) / (CURSIVE_F_BEZIER_STEPS as f32);
        let next = map_pt(eval_cubic_bezier(CURSIVE_F_LOWER_HOOK, t));
        stem_segs[seg_idx] = (prev.0, prev.1, next.0, next.1);
        seg_idx += 1;
        prev = next;
    }

    let upper_start = map_pt(CURSIVE_F_UPPER_HOOK[0]);
    stem_segs[seg_idx] = (prev.0, prev.1, upper_start.0, upper_start.1);
    seg_idx += 1;
    prev = upper_start;

    for step in 1..=CURSIVE_F_BEZIER_STEPS {
        let t = (step as f32) / (CURSIVE_F_BEZIER_STEPS as f32);
        let next = map_pt(eval_cubic_bezier(CURSIVE_F_UPPER_HOOK, t));
        stem_segs[seg_idx] = (prev.0, prev.1, next.0, next.1);
        seg_idx += 1;
        prev = next;
    }

    let bar_p0 = map_pt((CURSIVE_F_CROSSBAR.0, CURSIVE_F_CROSSBAR.1));
    let bar_p1 = map_pt((CURSIVE_F_CROSSBAR.2, CURSIVE_F_CROSSBAR.3));

    let max_w = buf.width as f32;
    let max_h = buf.height as f32;
    let extent = radius + stem_r + BBOX_MARGIN_PX;
    let col_start = (cx - extent).floor().clamp(0.0, max_w) as u32;
    let col_end = (cx + extent).ceil().clamp(0.0, max_w) as u32;
    let row_start = (cy - extent).floor().clamp(0.0, max_h) as u32;
    let row_end = (cy + extent).ceil().clamp(0.0, max_h) as u32;

    for py in row_start..row_end {
        let sample_y = (py as f32) + 0.5;
        for px in col_start..col_end {
            let sample_x = (px as f32) + 0.5;
            let mut min_stem_d_sq = f32::INFINITY;
            for &(x0, y0, x1, y1) in &stem_segs {
                let d_sq = point_to_segment_dist_sq(sample_x, sample_y, x0, y0, x1, y1);
                if d_sq < min_stem_d_sq {
                    min_stem_d_sq = d_sq;
                }
            }
            let bar_d_sq = point_to_segment_dist_sq(
                sample_x, sample_y, bar_p0.0, bar_p0.1, bar_p1.0, bar_p1.1,
            );
            let signed_d = (min_stem_d_sq.sqrt() - stem_r).min(bar_d_sq.sqrt() - bar_r);
            if signed_d < SDF_FEATHER_HALF_PX {
                let raw_t = (SDF_FEATHER_HALF_PX - signed_d) / SDF_FEATHER_SPAN_PX;
                let coverage = smoothstep01(raw_t);
                if coverage > 0.0 {
                    blend_pixel(buf, px, py, color, coverage * opacity);
                }
            }
        }
    }
}

/// Rasterizes `text` at `(origin_x, origin_y)` onto `buf` using sub-pixel SDF anti-aliasing.
pub fn draw_sdf_text(
    buf: &mut RgbBuffer,
    text: &str,
    origin_x: f32,
    origin_y: f32,
    style: TextDrawStyle,
) {
    if text.is_empty()
        || style.cap_height_px < MIN_RENDERABLE_CAP_HEIGHT_PX
        || buf.width == 0
        || buf.height == 0
    {
        return;
    }
    let mut cursor_x = origin_x;
    let mut prev_ch: Option<char> = None;

    for ch in text.chars() {
        if let Some(prev) = prev_ch {
            cursor_x += (style.tracking_em + pair_kerning_em(prev, ch)) * style.cap_height_px;
        }
        let (segs, adv_em) = lookup_glyph(ch);
        if !segs.is_empty() {
            rasterize_single_glyph(buf, segs, adv_em, cursor_x, origin_y, style);
        }
        cursor_x += adv_em * style.cap_height_px;
        prev_ch = Some(ch);
    }
}
