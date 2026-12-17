//! Interchange 3D LUT formats beyond Adobe/Iridas `.cube`:
//! - **Autodesk Lustre / Flame `.3dl`** (`10`-bit input shaper + `12`-bit `[0..=4095]` blue-fastest
//!   lattice serializer and parser).
//! - **Hald-CLUT** square raster layout (`level L` -> `(L^2)^3` lattice packed into an `L^3 × L^3`
//!   8-bit or genuine 16-bit RGB image, plus exact round-trip decoding back to [`CubeLut3D`]).
//! - **`OpenColorIO` v2 (`config.ocio`)** standalone color-management profile generator supporting
//!   both single-LUT look transforms and split 2-LUT (`Negative Density` -> `Print Paper`) chains.

use std::fmt::Write as _;

use crate::{
    cube::{CubeLut3D, LUT_TEXEL_COMPONENTS, LutColorSpace},
    error::CubeLutError,
};

/// Minimum supported `.3dl` cubic lattice edge dimension.
pub const MIN_3DL_DIM: usize = 2;
/// Maximum supported `.3dl` cubic lattice edge dimension.
pub const MAX_3DL_DIM: usize = 65;
/// Canonical Autodesk `.3dl` 10-bit input shaper maximum code value (`1023`).
pub const LUT_3DL_SHAPER_MAX: u16 = 1_023;
/// Canonical Autodesk `.3dl` 12-bit output lattice maximum code value (`4095`).
pub const LUT_3DL_OUT_MAX: u16 = 4_095;
const LUT_3DL_LINE_BYTES_ESTIMATE: usize = 18;
const LUT_3DL_HEADER_BYTES_ESTIMATE: usize = 256;

/// Minimum supported Hald-CLUT level (`2` -> `4^3` lattice in an `8×8` image).
pub const MIN_HALD_LEVEL: u8 = 2;
/// Maximum supported Hald-CLUT level (`12` -> `144^3` lattice in a `1728×1728` image).
pub const MAX_HALD_LEVEL: u8 = 12;
/// Default Hald-CLUT level (`8` -> `64^3` lattice in a `512×512` image).
pub const DEFAULT_HALD_LEVEL: u8 = 8;

const BYTE_MAX_F32: f32 = 255.0;
const U16_MAX_F32: f32 = 65_535.0;
const RGB_CHANNELS: usize = 3;

#[inline]
fn sanitize_comment_line(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|&ch| ch != '\n' && ch != '\r')
        .collect()
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 4095.0] rounded integer fits losslessly in u16"
)]
fn quantize_unit_12bit(val: f32) -> u16 {
    if !val.is_finite() {
        return 0;
    }
    (val.clamp(0.0, 1.0) * f32::from(LUT_3DL_OUT_MAX)).round() as u16
}

/// Serializes a red-fastest unit-domain `dim^3` `[R, G, B]` lattice into an Autodesk Lustre /
/// Flame `.3dl` document (`10`-bit shaper row + `12`-bit blue-fastest RGB triples).
///
/// # Errors
///
/// Returns [`CubeLutError`] if `dim` is outside [`MIN_3DL_DIM`]..=[`MAX_3DL_DIM`] or
/// `nodes_red_fastest.len() != dim^3`.
#[expect(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "dim <= 65 and shaper values in [0, 1023] fit losslessly in f32/u16"
)]
pub fn format_3dl_lut(
    nodes_red_fastest: &[[f32; RGB_CHANNELS]],
    dim: usize,
    title: &str,
    banner_comment: Option<&str>,
) -> Result<String, CubeLutError> {
    if !(MIN_3DL_DIM..=MAX_3DL_DIM).contains(&dim) {
        return Err(CubeLutError::InvalidDimension(format!(
            ".3dl dimension {dim} out of supported range [{MIN_3DL_DIM}, {MAX_3DL_DIM}]"
        )));
    }
    let total = dim * dim * dim;
    if nodes_red_fastest.len() != total {
        return Err(CubeLutError::InvalidDimension(format!(
            ".3dl node count mismatch: got {}, expected {total} ({dim}^3)",
            nodes_red_fastest.len()
        )));
    }
    let mut out =
        String::with_capacity(total * LUT_3DL_LINE_BYTES_ESTIMATE + LUT_3DL_HEADER_BYTES_ESTIMATE);
    if let Some(banner) = banner_comment {
        let clean = sanitize_comment_line(banner);
        if !clean.is_empty() {
            writeln!(out, "# {clean}").map_err(|err| CubeLutError::Format(err.to_string()))?;
        }
    }
    let clean_title = sanitize_comment_line(title);
    if !clean_title.is_empty() {
        writeln!(out, "# TITLE: {clean_title}")
            .map_err(|err| CubeLutError::Format(err.to_string()))?;
    }
    writeln!(out, "# LUT_3D_SIZE: {dim} (12-bit Autodesk 3DL)")
        .map_err(|err| CubeLutError::Format(err.to_string()))?;

    let denom = (dim - 1) as f32;
    let shaper_max = f32::from(LUT_3DL_SHAPER_MAX);
    for idx in 0..dim {
        if idx > 0 {
            out.push(' ');
        }
        let code = (((idx as f32) / denom) * shaper_max).round() as u16;
        write!(out, "{code}").map_err(|err| CubeLutError::Format(err.to_string()))?;
    }
    out.push('\n');

    // Autodesk `.3dl` stores triples in R-slowest, G-middle, B-fastest order (transpose of `.cube`).
    for r_idx in 0..dim {
        for g_idx in 0..dim {
            for b_idx in 0..dim {
                let px = nodes_red_fastest[(b_idx * dim + g_idx) * dim + r_idx];
                writeln!(
                    out,
                    "{} {} {}",
                    quantize_unit_12bit(px[0]),
                    quantize_unit_12bit(px[1]),
                    quantize_unit_12bit(px[2])
                )
                .map_err(|err| CubeLutError::Format(err.to_string()))?;
            }
        }
    }
    Ok(out)
}

/// Parses an Autodesk `.3dl` document (with `12`-bit `[0..=4095]` output codes and optional 1D
/// input shaper row) into a canonical red-fastest unit-domain [`CubeLut3D`].
///
/// # Errors
///
/// Returns [`CubeLutError`] if the lattice is malformed, empty, or does not form an exact `N^3`
/// cube within [`MIN_3DL_DIM`]..=[`MAX_3DL_DIM`].
pub fn parse_3dl_lut(text: &str) -> Result<CubeLut3D, CubeLutError> {
    let mut title: Option<String> = None;
    let mut shaper_len: Option<usize> = None;
    let mut triples_blue_fastest: Vec<[f32; RGB_CHANNELS]> = Vec::new();
    let inv_max = 1.0_f32 / f32::from(LUT_3DL_OUT_MAX);

    for (line_idx, raw_line) in text.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Some(comment) = trimmed.strip_prefix('#') {
            if let Some(rest) = comment.trim().strip_prefix("TITLE:") {
                let parsed_title = rest.trim();
                if !parsed_title.is_empty() {
                    title = Some(parsed_title.to_string());
                }
            }
            continue;
        }
        if trimmed.starts_with("Mesh") || trimmed.starts_with("3DMESH") {
            continue;
        }
        let tokens: Vec<&str> = trimmed.split_whitespace().collect();
        if shaper_len.is_none() && triples_blue_fastest.is_empty() && tokens.len() != RGB_CHANNELS {
            // Validate all shaper entries parse as non-negative integers.
            for tok in &tokens {
                tok.parse::<u32>().map_err(|err| {
                    CubeLutError::InvalidSyntax(format!(
                        ".3dl line {}: invalid shaper integer '{tok}': {err}",
                        line_idx + 1
                    ))
                })?;
            }
            shaper_len = Some(tokens.len());
            continue;
        }
        if tokens.len() != RGB_CHANNELS {
            return Err(CubeLutError::InvalidSyntax(format!(
                ".3dl line {}: expected 3 integer channels, got {}",
                line_idx + 1,
                tokens.len()
            )));
        }
        let mut rgb = [0.0_f32; RGB_CHANNELS];
        for (slot, tok) in rgb.iter_mut().zip(tokens.iter()) {
            let code = tok.parse::<u16>().map_err(|err| {
                CubeLutError::InvalidSyntax(format!(
                    ".3dl line {}: invalid lattice integer '{tok}': {err}",
                    line_idx + 1
                ))
            })?;
            *slot = (f32::from(code) * inv_max).clamp(0.0, 1.0);
        }
        triples_blue_fastest.push(rgb);
    }

    let count = triples_blue_fastest.len();
    let dim = (MIN_3DL_DIM..=MAX_3DL_DIM)
        .find(|&cand| cand * cand * cand == count)
        .ok_or_else(|| {
            CubeLutError::InvalidDimension(format!(
                ".3dl triple count {count} is not a supported cubic N^3 in [{MIN_3DL_DIM}, {MAX_3DL_DIM}]"
            ))
        })?;
    if let Some(shaper_n) = shaper_len
        && shaper_n != dim
    {
        return Err(CubeLutError::InvalidDimension(format!(
            ".3dl shaper length {shaper_n} does not match inferred lattice dimension {dim}"
        )));
    }

    let mut rgba_floats = vec![1.0_f32; count * LUT_TEXEL_COMPONENTS];
    for r_idx in 0..dim {
        for g_idx in 0..dim {
            for b_idx in 0..dim {
                let src = triples_blue_fastest[(r_idx * dim + g_idx) * dim + b_idx];
                let dst_base = ((b_idx * dim + g_idx) * dim + r_idx) * LUT_TEXEL_COMPONENTS;
                rgba_floats[dst_base] = src[0];
                rgba_floats[dst_base + 1] = src[1];
                rgba_floats[dst_base + 2] = src[2];
                rgba_floats[dst_base + 3] = 1.0;
            }
        }
    }

    Ok(CubeLut3D {
        title,
        dimension: dim,
        domain_min: [0.0, 0.0, 0.0],
        domain_max: [1.0, 1.0, 1.0],
        color_space: LutColorSpace::PostDisplay,
        rgba_floats,
    })
}

/// Geometry of a square Eskil Steenberg Hald-CLUT image for a given `level`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HaldClutGeometry {
    /// Hald level `L` (`MIN_HALD_LEVEL..=MAX_HALD_LEVEL`).
    pub level: u8,
    /// Equivalent 3D LUT cube edge dimension `L^2` (e.g. `64` for `level = 8`).
    pub lut_dimension: usize,
    /// Square PNG image width and height `L^3` in pixels (e.g. `512` for `level = 8`).
    pub image_side: u32,
}

impl HaldClutGeometry {
    /// Validates `level` and computes the exact `(lut_dimension, image_side)` pair.
    ///
    /// # Errors
    ///
    /// Returns [`CubeLutError::InvalidDimension`] if `level` is outside
    /// [`MIN_HALD_LEVEL`]..=[`MAX_HALD_LEVEL`].
    pub fn from_level(level: u8) -> Result<Self, CubeLutError> {
        if !(MIN_HALD_LEVEL..=MAX_HALD_LEVEL).contains(&level) {
            return Err(CubeLutError::InvalidDimension(format!(
                "Hald-CLUT level {level} out of supported range [{MIN_HALD_LEVEL}, {MAX_HALD_LEVEL}]"
            )));
        }
        let lvl = usize::from(level);
        let lut_dimension = lvl * lvl;
        let side_u32 = u32::from(level) * u32::from(level) * u32::from(level);
        Ok(Self {
            level,
            lut_dimension,
            image_side: side_u32,
        })
    }

    /// Infers [`HaldClutGeometry`] from square raster dimensions `(width, height)`.
    ///
    /// # Errors
    ///
    /// Returns [`CubeLutError::InvalidDimension`] if `width != height` or `width` is not `L^3` for
    /// `L in MIN_HALD_LEVEL..=MAX_HALD_LEVEL`.
    pub fn from_image_dimensions(width: u32, height: u32) -> Result<Self, CubeLutError> {
        if width != height {
            return Err(CubeLutError::InvalidDimension(format!(
                "Hald-CLUT image must be square, got {width}x{height}"
            )));
        }
        for level in MIN_HALD_LEVEL..=MAX_HALD_LEVEL {
            let side = u32::from(level).pow(3);
            if side == width {
                return Self::from_level(level);
            }
        }
        Err(CubeLutError::InvalidDimension(format!(
            "Hald-CLUT side {width} is not L^3 for any L in [{MIN_HALD_LEVEL}, {MAX_HALD_LEVEL}]"
        )))
    }

    /// Total pixel (and 3D LUT node) count `image_side^2 == lut_dimension^3`.
    #[must_use]
    pub const fn pixel_count(self) -> usize {
        self.lut_dimension * self.lut_dimension * self.lut_dimension
    }

    /// Generates the canonical Hald-CLUT identity coordinate sequence (`pixel_count()` `[R, G, B]`
    /// triples in `[0.0, 1.0]^3`, ordered red-fastest row-major across the `L^3 × L^3` image).
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "Hald lut_dimension <= 144 fits losslessly in f32"
    )]
    pub fn build_identity_coords(self) -> Vec<[f32; RGB_CHANNELS]> {
        let dim = self.lut_dimension;
        let denom = (dim - 1) as f32;
        let mut coords = Vec::with_capacity(self.pixel_count());
        for b_idx in 0..dim {
            let b_val = (b_idx as f32) / denom;
            for g_idx in 0..dim {
                let g_val = (g_idx as f32) / denom;
                for r_idx in 0..dim {
                    coords.push([(r_idx as f32) / denom, g_val, b_val]);
                }
            }
        }
        coords
    }
}

/// Packs graded unit-range `[0.0, 1.0]` Hald-CLUT pixels into interleaved 16-bit RGB samples
/// suitable for lossless 16-bit PNG encoding.
///
/// # Errors
///
/// Returns [`CubeLutError::InvalidDimension`] if `pixels.len() != geom.pixel_count()`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded integer fits losslessly in u16"
)]
pub fn pack_hald_clut_rgb16(
    geom: HaldClutGeometry,
    pixels: &[[f32; RGB_CHANNELS]],
) -> Result<Vec<u16>, CubeLutError> {
    let expected = geom.pixel_count();
    if pixels.len() != expected {
        return Err(CubeLutError::InvalidDimension(format!(
            "Hald-CLUT pixel count mismatch: got {}, expected {expected}",
            pixels.len()
        )));
    }
    let mut out = Vec::with_capacity(expected * RGB_CHANNELS);
    for px in pixels {
        for &ch in px {
            let clean = if ch.is_finite() {
                ch.clamp(0.0, 1.0)
            } else {
                0.0
            };
            out.push((clean * U16_MAX_F32).round() as u16);
        }
    }
    Ok(out)
}

/// Packs graded unit-range `[0.0, 1.0]` Hald-CLUT pixels into interleaved 8-bit RGB bytes.
///
/// # Errors
///
/// Returns [`CubeLutError::InvalidDimension`] if `pixels.len() != geom.pixel_count()`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 255.0] rounded integer fits losslessly in u8"
)]
pub fn pack_hald_clut_rgb8(
    geom: HaldClutGeometry,
    pixels: &[[f32; RGB_CHANNELS]],
) -> Result<Vec<u8>, CubeLutError> {
    let expected = geom.pixel_count();
    if pixels.len() != expected {
        return Err(CubeLutError::InvalidDimension(format!(
            "Hald-CLUT pixel count mismatch: got {}, expected {expected}",
            pixels.len()
        )));
    }
    let mut out = Vec::with_capacity(expected * RGB_CHANNELS);
    for px in pixels {
        for &ch in px {
            let clean = if ch.is_finite() {
                ch.clamp(0.0, 1.0)
            } else {
                0.0
            };
            out.push((clean * BYTE_MAX_F32).round() as u8);
        }
    }
    Ok(out)
}

/// Decodes a 16-bit interleaved RGB Hald-CLUT buffer (`L^3 × L^3 × 3` samples) back into an exact
/// unit-domain [`CubeLut3D`] of dimension `L^2`.
///
/// # Errors
///
/// Returns [`CubeLutError::InvalidDimension`] if `(width, height)` is not a valid Hald square or
/// `rgb16.len() != width * height * 3`.
pub fn decode_hald_clut_rgb16(
    rgb16: &[u16],
    width: u32,
    height: u32,
    space: LutColorSpace,
) -> Result<CubeLut3D, CubeLutError> {
    let geom = HaldClutGeometry::from_image_dimensions(width, height)?;
    let expected = geom.pixel_count() * RGB_CHANNELS;
    if rgb16.len() != expected {
        return Err(CubeLutError::InvalidDimension(format!(
            "Hald-CLUT RGB16 length mismatch: got {}, expected {expected}",
            rgb16.len()
        )));
    }
    let inv = 1.0_f32 / U16_MAX_F32;
    let mut rgba_floats = Vec::with_capacity(geom.pixel_count() * LUT_TEXEL_COMPONENTS);
    for px in rgb16.as_chunks::<RGB_CHANNELS>().0 {
        rgba_floats.push(f32::from(px[0]) * inv);
        rgba_floats.push(f32::from(px[1]) * inv);
        rgba_floats.push(f32::from(px[2]) * inv);
        rgba_floats.push(1.0);
    }
    Ok(CubeLut3D {
        title: Some(format!("Hald Level {}", geom.level)),
        dimension: geom.lut_dimension,
        domain_min: [0.0, 0.0, 0.0],
        domain_max: [1.0, 1.0, 1.0],
        color_space: space,
        rgba_floats,
    })
}

/// LUT file chain embedded inside a generated `OpenColorIO` v2 `config.ocio` bundle.
#[derive(Debug, Clone, PartialEq)]
pub enum OcioLutTopology {
    /// Single 1-LUT transform (`input_space -> display_space`).
    Single {
        /// Relative `.cube` filename inside the OCIO bundle `luts/` directory.
        lut_filename: String,
    },
    /// Split 2-LUT negative/print pipeline exposing an explicit negative CMY density wire with
    /// negative fog headroom so physical film grain can be injected between the two LUTs.
    SplitNegativePrint {
        /// Relative filename of Stage 1 (`input_space -> normalized negative CMY density`).
        negative_lut_filename: String,
        /// Relative filename of Stage 2 (`normalized negative CMY density -> print display RGB`).
        print_lut_filename: String,
        /// Reserved negative fog headroom below zero density (e.g. `-0.20 D`).
        fog_headroom_d: f32,
        /// Maximum encoded negative density (e.g. `2.20 D`).
        max_density_d: f32,
    },
}

/// Specification for generating a standalone `OpenColorIO` v2 (`ocio_profile_version: 2`) config.
#[derive(Debug, Clone, PartialEq)]
pub struct OcioV2ConfigSpec {
    /// Human-readable look / profile name (e.g. `"Filmic Nostalgic Sun"`).
    pub look_name: String,
    /// Input encoding colorspace name (e.g. `"ACEScct AP1"`).
    pub input_space_name: String,
    /// Target display name (e.g. `"sRGB"` or `"Display P3"`).
    pub display_name: String,
    /// Single-LUT or split 2-LUT file chain inside `luts/`.
    pub topology: OcioLutTopology,
}

fn sanitize_ocio_yaml_scalar(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|&ch| ch != '\n' && ch != '\r' && ch != '"' && ch != '\\')
        .collect()
}

/// Renders a self-contained, spec-compliant `OpenColorIO` v2 (`ocio_profile_version: 2`) YAML
/// configuration referencing tetrahedral `.cube` LUT files under `search_path: luts`.
#[must_use]
pub fn format_ocio_v2_config(spec: &OcioV2ConfigSpec) -> String {
    let look = sanitize_ocio_yaml_scalar(&spec.look_name);
    let input_cs = sanitize_ocio_yaml_scalar(&spec.input_space_name);
    let display = sanitize_ocio_yaml_scalar(&spec.display_name);
    let view_cs = format!("{look} ({display})");

    match &spec.topology {
        OcioLutTopology::Single { lut_filename } => {
            let file = sanitize_ocio_yaml_scalar(lut_filename);
            format!(
                "\
ocio_profile_version: 2
description: \"Generated by Filmic Engine — {look} ({input_cs} -> {display})\"
search_path: luts

roles:
  default: \"{input_cs}\"
  scene_linear: \"{input_cs}\"
  color_timing: \"{input_cs}\"
  compositing_log: \"{input_cs}\"

file_rules:
  - !<Rule> {{name: Default, colorspace: default}}

displays:
  \"{display}\":
    - !<View> {{name: \"{look}\", colorspace: \"{view_cs}\"}}
    - !<View> {{name: Raw, colorspace: \"{input_cs}\"}}

active_displays: [\"{display}\"]
active_views: [\"{look}\", Raw]

colorspaces:
  - !<ColorSpace>
    name: \"{input_cs}\"
    family: Input
    bitdepth: 32f
    isdata: false

  - !<ColorSpace>
    name: \"{view_cs}\"
    family: Output
    bitdepth: 32f
    isdata: false
    from_reference: !<FileTransform> {{src: \"{file}\", interpolation: tetrahedral}}
"
            )
        }
        OcioLutTopology::SplitNegativePrint {
            negative_lut_filename,
            print_lut_filename,
            fog_headroom_d,
            max_density_d,
        } => {
            let neg_file = sanitize_ocio_yaml_scalar(negative_lut_filename);
            let prt_file = sanitize_ocio_yaml_scalar(print_lut_filename);
            let neg_cs = format!("{look} Negative Density");
            format!(
                "\
ocio_profile_version: 2
description: \"Generated by Filmic Engine — {look} Split Negative+Print ({input_cs} -> [{fog_headroom_d:.2}..{max_density_d:.2} D] -> {display})\"
search_path: luts

roles:
  default: \"{input_cs}\"
  scene_linear: \"{input_cs}\"
  color_timing: \"{neg_cs}\"
  compositing_log: \"{input_cs}\"

file_rules:
  - !<Rule> {{name: Default, colorspace: default}}

displays:
  \"{display}\":
    - !<View> {{name: \"{look}\", colorspace: \"{view_cs}\"}}
    - !<View> {{name: \"Negative Density (Grain Insert)\", colorspace: \"{neg_cs}\"}}
    - !<View> {{name: Raw, colorspace: \"{input_cs}\"}}

active_displays: [\"{display}\"]
active_views: [\"{look}\", \"Negative Density (Grain Insert)\", Raw]

colorspaces:
  - !<ColorSpace>
    name: \"{input_cs}\"
    family: Input
    bitdepth: 32f
    isdata: false

  - !<ColorSpace>
    name: \"{neg_cs}\"
    family: Emulsion
    description: \"Normalized CMY negative optical density [{fog_headroom_d:.2} D .. {max_density_d:.2} D] with fog headroom for inter-stage grain\"
    bitdepth: 32f
    isdata: false
    from_reference: !<FileTransform> {{src: \"{neg_file}\", interpolation: tetrahedral}}

  - !<ColorSpace>
    name: \"{view_cs}\"
    family: Output
    bitdepth: 32f
    isdata: false
    from_reference: !<GroupTransform>
      children:
        - !<FileTransform> {{src: \"{neg_file}\", interpolation: tetrahedral}}
        - !<FileTransform> {{src: \"{prt_file}\", interpolation: tetrahedral}}
"
            )
        }
    }
}
