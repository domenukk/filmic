//! Adobe/Iridas `.cube` 3D LUT parsing, serialization, identity checks, and PCHIP resampling.

use std::fmt::Write as _;

use serde::{Deserialize, Serialize};

use crate::{
    CubeLutError,
    aces::{
        aces_cct_decode_rgb, aces_cct_encode_rgb, ap1_to_srgb_linear, apple_log_decode,
        apple_log_encode, iec_61966_2_1_eotf, iec_61966_2_1_oetf, linear_rec2020_to_srgb,
        linear_srgb_to_rec2020, scene_linear_to_display_srgb, srgb_linear_to_ap1,
    },
    interp_simd::{sample_packed_lut_pchip, sample_packed_lut_tetrahedral},
    shaper::{CubeLut, evaluate_domain_lut_in_space, normalize_channel_in_domain},
};

/// Standard storage-buffer 3D LUT cube edge dimension (`33×33×33`).
pub const SHADER_BUFFER_LUT_DIM: usize = 33;
/// Standard hardware `Image3D` texture 3D LUT cube edge dimension (`64×64×64`).
pub const SHADER_IMAGE3D_LUT_DIM: usize = 64;
/// Number of `RGBA32F` float components per packed LUT texel (`4`).
pub const LUT_TEXEL_COMPONENTS: usize = 4;
/// Maximum native custom 3D LUT cube edge dimension kept without downsampling (`65`).
pub const MAX_NATIVE_CUSTOM_LUT_DIM: usize = 65;

pub(crate) const OPAQUE_ALPHA: f32 = 1.0;
pub(crate) const DOMAIN_EPSILON: f32 = 1.0e-5;
pub(crate) const IDENTITY_GRID_EPSILON: f32 = 1.0e-5;
pub(crate) const MIN_DOMAIN_SPAN_F64: f64 = 1.0e-6;
pub(crate) const MAX_DOMAIN_SPAN_F64: f64 = 1.0e12;
pub(crate) const MIN_SUPPORTED_LUT_DIM: usize = 2;
pub(crate) const MAX_SUPPORTED_LUT_DIM: usize = 128;
const CUBE_LINE_BYTES_ESTIMATE: usize = 32;
const CUBE_HEADER_BYTES_ESTIMATE: usize = 128;

/// Native evaluation color space of a 3D LUT lattice.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LutColorSpace {
    /// Display-referred `[0.0, 1.0]` `sRGB` (`0`).
    #[default]
    PostDisplay = 0,
    /// Scene-linear `ITU-R BT.2020 (D65)` `[0.0, 1.0]` (`1`).
    SceneLinearRec2020 = 1,
    /// Academy S-2016-001 `ACEScct` log transfer in `ACES AP1 (D60)` primaries (`2`).
    AcesCctAp1 = 2,
    /// `Apple Log` transfer curve in `ITU-R BT.2020 (D65)` primaries (`3`).
    AppleLogBt2020 = 3,
}

impl LutColorSpace {
    /// Reconstructs [`LutColorSpace`] from a shader uniform `u32` discriminant.
    #[must_use]
    pub const fn from_code(code: u32) -> Self {
        match code {
            1 => Self::SceneLinearRec2020,
            2 => Self::AcesCctAp1,
            3 => Self::AppleLogBt2020,
            _ => Self::PostDisplay,
        }
    }

    /// Returns the canonical header tag written to `.cube` metadata comments.
    #[must_use]
    pub const fn canonical_header_tag(self) -> &'static str {
        match self {
            Self::PostDisplay => "PostDisplay",
            Self::SceneLinearRec2020 => "SceneLinearRec2020",
            Self::AcesCctAp1 => "AcesCctAp1",
            Self::AppleLogBt2020 => "AppleLogBt2020",
        }
    }

    /// Parses a `# LUT_SPACE:` or `# FILMIC_LUT_SPACE:` tag from a `.cube` comment line.
    #[must_use]
    pub fn from_header_tag(raw: &str) -> Option<Self> {
        let tag = raw.trim().trim_matches('"');
        if tag.eq_ignore_ascii_case("PostDisplay")
            || tag.eq_ignore_ascii_case("srgb")
            || tag.eq_ignore_ascii_case("post_display")
        {
            Some(Self::PostDisplay)
        } else if tag.eq_ignore_ascii_case("SceneLinearRec2020")
            || tag.eq_ignore_ascii_case("scene_linear_rec2020")
            || tag.eq_ignore_ascii_case("rec2020_linear")
        {
            Some(Self::SceneLinearRec2020)
        } else if tag.eq_ignore_ascii_case("AcesCctAp1")
            || tag.eq_ignore_ascii_case("acescct")
            || tag.eq_ignore_ascii_case("aces_cct_ap1")
        {
            Some(Self::AcesCctAp1)
        } else if tag.eq_ignore_ascii_case("AppleLogBt2020")
            || tag.eq_ignore_ascii_case("applelog")
            || tag.eq_ignore_ascii_case("apple_log_bt2020")
        {
            Some(Self::AppleLogBt2020)
        } else {
            None
        }
    }

    /// Encodes a linear `sRGB (D65)` triple into this LUT's native evaluation space without
    /// hard-clipping extended scene-linear or cinema-log headroom.
    #[must_use]
    pub fn encode_from_linear_srgb(self, lin_srgb: [f32; 3]) -> [f32; 3] {
        match self {
            Self::PostDisplay => lin_srgb.map(|c| iec_61966_2_1_oetf(c.clamp(0.0, 1.0))),
            Self::SceneLinearRec2020 => linear_srgb_to_rec2020(lin_srgb),
            Self::AcesCctAp1 => aces_cct_encode_rgb(srgb_linear_to_ap1(lin_srgb)),
            Self::AppleLogBt2020 => linear_srgb_to_rec2020(lin_srgb).map(apple_log_encode),
        }
    }

    /// Decodes a `[0.0, 1.0]^3` triple from this LUT's evaluation space back to linear `sRGB (D65)`.
    #[must_use]
    pub fn decode_to_linear_srgb(self, encoded: [f32; 3]) -> [f32; 3] {
        match self {
            Self::PostDisplay => encoded.map(iec_61966_2_1_eotf),
            Self::SceneLinearRec2020 => linear_rec2020_to_srgb(encoded.map(|c| c.max(0.0))),
            Self::AcesCctAp1 => ap1_to_srgb_linear(aces_cct_decode_rgb(encoded)),
            Self::AppleLogBt2020 => linear_rec2020_to_srgb(encoded.map(apple_log_decode)),
        }
    }
}

/// 3D lattice interpolation kernel mode.
#[repr(u32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum LutInterpolationMode {
    /// Fast 4-tap `C^0` simplex tetrahedral interpolation.
    #[default]
    Tetrahedral = 0,
    /// Separable `C^1` Fritsch-Carlson Monotone Piecewise Cubic Hermite (`PCHIP`) interpolation.
    MonotonePchip = 1,
}

impl LutInterpolationMode {
    /// Reconstructs [`LutInterpolationMode`] from a uniform `u32` code.
    #[must_use]
    pub const fn from_code(code: u32) -> Self {
        match code {
            1 => Self::MonotonePchip,
            _ => Self::Tetrahedral,
        }
    }
}

/// Infers the exact cube edge dimension `N` (`2..=128`) from a flat `RGBA32F` 3D LUT buffer
/// (`N^3 * 4` floats), returning `None` if `lut_floats.len()` is not an exact cube.
#[must_use]
pub fn infer_lut_dim_from_rgba_floats(lut_floats: &[f32]) -> Option<u32> {
    if !lut_floats.len().is_multiple_of(LUT_TEXEL_COMPONENTS) {
        return None;
    }
    let entries = lut_floats.len() / LUT_TEXEL_COMPONENTS;
    if entries < MIN_SUPPORTED_LUT_DIM * MIN_SUPPORTED_LUT_DIM * MIN_SUPPORTED_LUT_DIM {
        return None;
    }
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "cube root of LUT entry count (<= 128^3) fits in f64 and usize"
    )]
    let dim = (entries as f64).cbrt().round() as usize;
    if (MIN_SUPPORTED_LUT_DIM..=MAX_SUPPORTED_LUT_DIM).contains(&dim)
        && dim.saturating_mul(dim).saturating_mul(dim) == entries
    {
        u32::try_from(dim).ok()
    } else {
        None
    }
}

/// Parsed Adobe/Iridas `.cube` 3D Lookup Table backed by packed `RGBA32F` storage.
#[derive(Debug, Clone, PartialEq)]
pub struct CubeLut3D {
    /// Optional `TITLE` extracted from the `.cube` header.
    pub title: Option<String>,
    /// Cube edge dimension `N` (`N * N * N` total lattice entries).
    pub dimension: usize,
    /// Per-channel input domain minimum `[R, G, B]`.
    pub domain_min: [f32; 3],
    /// Per-channel input domain maximum `[R, G, B]`.
    pub domain_max: [f32; 3],
    /// Native evaluation color space (from `# LUT_SPACE:` / `# FILMIC_LUT_SPACE:` or `PostDisplay`).
    pub color_space: LutColorSpace,
    /// Flat `RGBA32F` storage (`dimension^3 * 4` floats) ordered R fastest, then G, then B.
    pub rgba_floats: Vec<f32>,
}

type SimplexOffsetsAndWeights = (([usize; 3], [usize; 3], [usize; 3]), [f32; 4]);

impl CubeLut3D {
    /// Parses an Adobe/Iridas or Resolve `.cube` LUT file from UTF-8 text.
    ///
    /// Supports 3D-only (`LUT_3D_SIZE`), 1D-only (`LUT_1D_SIZE`), and combined `LUT_1D_SIZE`
    /// pre-shaper + `LUT_3D_SIZE` lattice `.cube` files, plus `DOMAIN_MIN`, `DOMAIN_MAX`,
    /// `LUT_1D_INPUT_RANGE`, and `LUT_3D_INPUT_RANGE`. For exact un-baked two-stage sampling of
    /// high-density 1D shapers, see [`CubeLut::parse`].
    ///
    /// # Errors
    ///
    /// Returns [`CubeLutError`] if size headers are missing/out of range, domain bounds are
    /// invalid, unknown headers appear, or RGB entry counts do not match the declared sizes.
    pub fn parse(cube_text: &str) -> Result<Self, CubeLutError> {
        Ok(CubeLut::parse(cube_text)?.into_cube_lut_3d())
    }

    /// Serializes this [`CubeLut3D`] back to a standard Adobe/Iridas `.cube` document.
    ///
    /// # Errors
    ///
    /// Returns [`CubeLutError`] if formatting fails or internal storage is inconsistent with
    /// `dimension`.
    pub fn to_cube_string(&self, precision: usize) -> Result<String, CubeLutError> {
        let count = self.dimension * self.dimension * self.dimension;
        if self.rgba_floats.len() != count * LUT_TEXEL_COMPONENTS {
            return Err(CubeLutError::InvalidDimension(
                "CubeLut3D rgba_floats length mismatch".to_owned(),
            ));
        }
        let mut out =
            String::with_capacity(count * CUBE_LINE_BYTES_ESTIMATE + CUBE_HEADER_BYTES_ESTIMATE);
        writeln!(
            out,
            "# LUT_SPACE: {}",
            self.color_space.canonical_header_tag()
        )
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
        if let Some(ref title) = self.title {
            let safe: String = title
                .chars()
                .filter(|&c| c != '"' && c != '\n' && c != '\r')
                .collect();
            writeln!(out, "TITLE \"{safe}\"").map_err(|e| CubeLutError::Format(e.to_string()))?;
        }
        writeln!(out, "LUT_3D_SIZE {}", self.dimension)
            .map_err(|e| CubeLutError::Format(e.to_string()))?;
        writeln!(
            out,
            "DOMAIN_MIN {} {} {}",
            self.domain_min[0], self.domain_min[1], self.domain_min[2]
        )
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
        writeln!(
            out,
            "DOMAIN_MAX {} {} {}",
            self.domain_max[0], self.domain_max[1], self.domain_max[2]
        )
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
        for chunk in self.rgba_floats.as_chunks::<LUT_TEXEL_COMPONENTS>().0 {
            writeln!(
                out,
                "{:.prec$} {:.prec$} {:.prec$}",
                chunk[0],
                chunk[1],
                chunk[2],
                prec = precision
            )
            .map_err(|e| CubeLutError::Format(e.to_string()))?;
        }
        Ok(out)
    }

    #[inline]
    fn normalize_domain_coords(&self, rgb: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|ch| {
            normalize_channel_in_domain(rgb[ch], self.domain_min[ch], self.domain_max[ch])
        })
    }

    /// Evaluates the 3D LUT at `rgb` using 4-tap simplex tetrahedral interpolation.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "LUT dimensions (<= 128) and clamped [0.0, dim-1] coordinates fit in f32 and usize"
    )]
    pub fn sample_tetrahedral(&self, rgb: [f32; 3]) -> [f32; 3] {
        let dim = self.dimension;
        if dim < MIN_SUPPORTED_LUT_DIM {
            return rgb;
        }
        let max_idx = dim - 1;
        let scale = max_idx as f32;
        let [ux, uy, uz] = self.normalize_domain_coords(rgb);
        let (rx, gy, bz) = (ux * scale, uy * scale, uz * scale);
        let bx = (rx.floor() as usize).min(max_idx);
        let by = (gy.floor() as usize).min(max_idx);
        let bz_i = (bz.floor() as usize).min(max_idx);
        let (fx, fy, fz) = (rx - bx as f32, gy - by as f32, bz - bz_i as f32);

        let v000 = self.texel(bx, by, bz_i);
        let ((c1, c2, c3), [w0, w1, w2, w3]) = Self::tetrahedral_simplex_and_weights(fx, fy, fz);
        let at = |off: [usize; 3]| {
            self.texel(
                (bx + off[0]).min(max_idx),
                (by + off[1]).min(max_idx),
                (bz_i + off[2]).min(max_idx),
            )
        };
        let (val_1, val_2, val_3) = (at(c1), at(c2), at(c3));
        std::array::from_fn(|ch| {
            let v = w0 * v000[ch] + w1 * val_1[ch] + w2 * val_2[ch] + w3 * val_3[ch];
            if v.is_finite() { v } else { 0.0 }
        })
    }

    /// Evaluates the 3D LUT at `rgb` using separable `C^1` Fritsch-Carlson Monotone PCHIP interpolation.
    #[must_use]
    pub fn sample_pchip(&self, rgb: [f32; 3]) -> [f32; 3] {
        if self.dimension < MIN_SUPPORTED_LUT_DIM {
            return rgb;
        }
        sample_packed_lut_pchip(
            &self.rgba_floats,
            self.dimension,
            self.normalize_domain_coords(rgb),
        )
    }

    /// Evaluates the 3D LUT using `mode` (`Tetrahedral` or `MonotonePchip`).
    #[must_use]
    pub fn sample_with_mode(&self, rgb: [f32; 3], mode: LutInterpolationMode) -> [f32; 3] {
        match mode {
            LutInterpolationMode::Tetrahedral => sample_packed_lut_tetrahedral(
                &self.rgba_floats,
                self.dimension,
                self.normalize_domain_coords(rgb),
            ),
            LutInterpolationMode::MonotonePchip => self.sample_pchip(rgb),
        }
    }

    /// Evaluates this [`CubeLut3D`] in its declared [`Self::color_space`] on an OETF-encoded
    /// pixel, honoring arbitrary `[domain_min, domain_max]` and extended scene/log ranges.
    #[must_use]
    pub fn evaluate_in_space(
        &self,
        color_enc: [f32; 3],
        working_is_rec2020: bool,
        interp: LutInterpolationMode,
    ) -> [f32; 3] {
        evaluate_domain_lut_in_space(color_enc, working_is_rec2020, self.color_space, |v| {
            self.sample_with_mode(v, interp)
        })
    }

    #[inline]
    fn tetrahedral_simplex_and_weights(fx: f32, fy: f32, fz: f32) -> SimplexOffsetsAndWeights {
        if fx > fy {
            if fy > fz {
                (
                    ([1, 0, 0], [1, 1, 0], [1, 1, 1]),
                    [1.0 - fx, fx - fy, fy - fz, fz],
                )
            } else if fx > fz {
                (
                    ([1, 0, 0], [1, 0, 1], [1, 1, 1]),
                    [1.0 - fx, fx - fz, fz - fy, fy],
                )
            } else {
                (
                    ([0, 0, 1], [1, 0, 1], [1, 1, 1]),
                    [1.0 - fz, fz - fx, fx - fy, fy],
                )
            }
        } else if fz > fy {
            (
                ([0, 0, 1], [0, 1, 1], [1, 1, 1]),
                [1.0 - fz, fz - fy, fy - fx, fx],
            )
        } else if fz > fx {
            (
                ([0, 1, 0], [0, 1, 1], [1, 1, 1]),
                [1.0 - fy, fy - fz, fz - fx, fx],
            )
        } else {
            (
                ([0, 1, 0], [1, 1, 0], [1, 1, 1]),
                [1.0 - fy, fy - fx, fx - fz, fz],
            )
        }
    }

    /// Returns `true` when the LUT covers `[0.0, 1.0]^3` and every lattice node is within `1e-5` of identity.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "LUT grid indices (<= 128) fit losslessly in f32"
    )]
    pub fn is_identity(&self) -> bool {
        let dim = self.dimension;
        if dim < MIN_SUPPORTED_LUT_DIM
            || self.rgba_floats.len() != dim * dim * dim * LUT_TEXEL_COMPONENTS
        {
            return false;
        }
        let standard = self.domain_min.iter().all(|&m| m.abs() <= DOMAIN_EPSILON)
            && self
                .domain_max
                .iter()
                .all(|&m| (m - 1.0).abs() <= DOMAIN_EPSILON);
        if !standard {
            return false;
        }
        let denom = (dim - 1) as f32;
        for z_idx in 0..dim {
            let exp_b = z_idx as f32 / denom;
            for y_idx in 0..dim {
                let exp_g = y_idx as f32 / denom;
                for x_idx in 0..dim {
                    let exp_r = x_idx as f32 / denom;
                    let [r, g, b] = self.texel(x_idx, y_idx, z_idx);
                    if !r.is_finite()
                        || !g.is_finite()
                        || !b.is_finite()
                        || (r - exp_r).abs() > IDENTITY_GRID_EPSILON
                        || (g - exp_g).abs() > IDENTITY_GRID_EPSILON
                        || (b - exp_b).abs() > IDENTITY_GRID_EPSILON
                    {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// Exports unit-domain `[0.0, 1.0]^3` `RGBA32F` floats clamped to `2..=65` along with `dimension`.
    #[must_use]
    pub fn to_rgba_floats(&self) -> (Vec<f32>, u32) {
        let target_dim = self
            .dimension
            .clamp(MIN_SUPPORTED_LUT_DIM, MAX_NATIVE_CUSTOM_LUT_DIM);
        let floats = self.resample_rgba_floats(target_dim);
        (floats, u32::try_from(target_dim).unwrap_or(33))
    }

    /// Resamples the 3D LUT to `target_dim^3` packed `RGBA32F` floats using monotone PCHIP.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "LUT grid indices fit losslessly in f32"
    )]
    pub fn resample_rgba_floats(&self, target_dim: usize) -> Vec<f32> {
        let standard = self.domain_min.iter().all(|&m| m.abs() < DOMAIN_EPSILON)
            && self
                .domain_max
                .iter()
                .all(|&m| (m - 1.0).abs() < DOMAIN_EPSILON);
        if self.dimension == target_dim && standard {
            return self.rgba_floats.clone();
        }
        let mut out =
            Vec::with_capacity(target_dim * target_dim * target_dim * LUT_TEXEL_COMPONENTS);
        let denom = (target_dim.saturating_sub(1)).max(1) as f32;
        for z_idx in 0..target_dim {
            let blue = z_idx as f32 / denom;
            for y_idx in 0..target_dim {
                let green = y_idx as f32 / denom;
                for x_idx in 0..target_dim {
                    let red = x_idx as f32 / denom;
                    let s = self.sample_pchip([red, green, blue]);
                    out.extend_from_slice(&[s[0], s[1], s[2], OPAQUE_ALPHA]);
                }
            }
        }
        out
    }

    #[inline]
    fn texel(&self, x: usize, y: usize, z: usize) -> [f32; 3] {
        let idx = ((z * self.dimension + y) * self.dimension + x) * LUT_TEXEL_COMPONENTS;
        [
            self.rgba_floats[idx],
            self.rgba_floats[idx + 1],
            self.rgba_floats[idx + 2],
        ]
    }
}

impl std::str::FromStr for CubeLut3D {
    type Err = CubeLutError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse(s)
    }
}

pub(crate) fn validate_domain_bounds(
    domain_min: &[f32; 3],
    domain_max: &[f32; 3],
) -> Result<(), CubeLutError> {
    for (&min, &max) in domain_min.iter().zip(domain_max) {
        let span = f64::from(max) - f64::from(min);
        if !min.is_finite()
            || !max.is_finite()
            || !span.is_finite()
            || span <= MIN_DOMAIN_SPAN_F64
            || span > MAX_DOMAIN_SPAN_F64
        {
            return Err(CubeLutError::InvalidDomain(
                "DOMAIN_MIN must be strictly less than DOMAIN_MAX with finite span in (1e-6, 1e12] in all 3 channels"
                    .to_owned(),
            ));
        }
    }
    Ok(())
}

/// Parses a space-delimited `[R, G, B]` float triple from a `.cube` line.
///
/// # Errors
///
/// Returns [`CubeLutError::InvalidSyntax`] if components are missing, extra tokens trail, or
/// values are non-finite.
pub fn parse_rgb_triple(s: &str, line_number: usize) -> Result<[f32; 3], CubeLutError> {
    let mut parts = s.split_whitespace();
    let mut next_channel = |ch: char| -> Result<f32, CubeLutError> {
        let token = parts.next().ok_or_else(|| {
            CubeLutError::InvalidSyntax(format!("Missing {ch} value on line {line_number}"))
        })?;
        let val = token.parse::<f32>().map_err(|e| {
            CubeLutError::InvalidSyntax(format!("Invalid {ch} float on line {line_number}: {e}"))
        })?;
        if !val.is_finite() {
            return Err(CubeLutError::InvalidSyntax(format!(
                "Non-finite float value on line {line_number}"
            )));
        }
        Ok(val)
    };
    let triple = [next_channel('R')?, next_channel('G')?, next_channel('B')?];
    if let Some(extra) = parts.next() {
        return Err(CubeLutError::InvalidSyntax(format!(
            "Unexpected trailing token '{extra}' on RGB line {line_number}"
        )));
    }
    Ok(triple)
}

/// Generates a uniform `dim^3` lattice sampled across `[0.0, 1.0]^3` in `ACEScct AP1`, mapped
/// into `[0.0, 1.0]` display `sRGB` (R fastest, then G, then B) for baking look LUTs.
#[must_use]
#[expect(
    clippy::cast_precision_loss,
    reason = "LUT lattice indices (<= 128) fit losslessly in f32"
)]
pub fn generate_aces_cct_display_srgb_lattice(dim: usize) -> Vec<[f32; 3]> {
    if dim < MIN_SUPPORTED_LUT_DIM {
        return Vec::new();
    }
    let denom = (dim - 1) as f32;
    let mut out = Vec::with_capacity(dim * dim * dim);
    for b_idx in 0..dim {
        let b_cct = b_idx as f32 / denom;
        for g_idx in 0..dim {
            let g_cct = g_idx as f32 / denom;
            for r_idx in 0..dim {
                let r_cct = r_idx as f32 / denom;
                let srgb_lin = ap1_to_srgb_linear(aces_cct_decode_rgb([r_cct, g_cct, b_cct]));
                out.push(srgb_lin.map(scene_linear_to_display_srgb));
            }
        }
    }
    out
}

/// Formats `dim^3` RGB triples into a unit-domain Adobe/Iridas `.cube` document tagged with `space`.
///
/// # Errors
///
/// Returns [`CubeLutError`] if `dim` is outside `2..=128`, `nodes.len() != dim^3`, or formatting
/// fails.
pub fn format_cube_lut(
    nodes: &[[f32; 3]],
    dim: usize,
    title: &str,
    space: LutColorSpace,
    precision: usize,
) -> Result<String, CubeLutError> {
    format_cube_lut_with_header_comment(nodes, dim, title, space, "LUT_SPACE", None, precision)
}

/// Formats `dim^3` RGB triples into a `.cube` document with a custom space-comment key and banner.
///
/// # Errors
///
/// Returns [`CubeLutError`] if `dim` is outside `2..=128`, `nodes.len() != dim^3`, or formatting
/// fails.
pub fn format_cube_lut_with_header_comment(
    nodes: &[[f32; 3]],
    dim: usize,
    title: &str,
    space: LutColorSpace,
    space_tag_key: &str,
    banner_comment: Option<&str>,
    precision: usize,
) -> Result<String, CubeLutError> {
    if !(MIN_SUPPORTED_LUT_DIM..=MAX_SUPPORTED_LUT_DIM).contains(&dim) {
        return Err(CubeLutError::InvalidDimension(format!(
            "LUT_3D_SIZE {dim} out of supported range [{MIN_SUPPORTED_LUT_DIM}, {MAX_SUPPORTED_LUT_DIM}]"
        )));
    }
    let total = dim * dim * dim;
    if nodes.len() != total {
        return Err(CubeLutError::InvalidDimension(format!(
            "LUT node count mismatch: got {}, expected {total} ({dim}^3)",
            nodes.len()
        )));
    }
    let safe_title: String = title
        .trim()
        .chars()
        .filter(|&c| c != '"' && c != '\n' && c != '\r')
        .collect();
    let mut cube =
        String::with_capacity(total * CUBE_LINE_BYTES_ESTIMATE + CUBE_HEADER_BYTES_ESTIMATE);
    if let Some(banner) = banner_comment {
        writeln!(cube, "# {banner}").map_err(|e| CubeLutError::Format(e.to_string()))?;
    }
    writeln!(cube, "# {space_tag_key}: {}", space.canonical_header_tag())
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
    if !safe_title.is_empty() {
        writeln!(cube, "TITLE \"{safe_title}\"")
            .map_err(|e| CubeLutError::Format(e.to_string()))?;
    }
    writeln!(cube, "LUT_3D_SIZE {dim}").map_err(|e| CubeLutError::Format(e.to_string()))?;
    writeln!(cube, "DOMAIN_MIN 0.0 0.0 0.0").map_err(|e| CubeLutError::Format(e.to_string()))?;
    writeln!(cube, "DOMAIN_MAX 1.0 1.0 1.0").map_err(|e| CubeLutError::Format(e.to_string()))?;
    for px in nodes {
        writeln!(
            cube,
            "{:.prec$} {:.prec$} {:.prec$}",
            px[0],
            px[1],
            px[2],
            prec = precision
        )
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
    }
    Ok(cube)
}
