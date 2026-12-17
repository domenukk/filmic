//! 1D shaper LUT (`LUT_1D_SIZE`, `LUT_1D_INPUT_RANGE`) and full combined 1D+3D Adobe/Resolve
//! `.cube` container parsing, validation, exact two-stage evaluation, and serialization.

use std::fmt::Write as _;

use crate::{
    CubeLutError,
    aces::{
        aces_cct_decode_rgb, aces_cct_encode_rgb, ap1_to_srgb_linear, apple_log_decode,
        apple_log_encode, iec_61966_2_1_eotf, iec_61966_2_1_oetf, linear_rec2020_to_srgb,
        linear_srgb_to_rec2020, srgb_linear_to_ap1,
    },
    cube::{
        CubeLut3D, DOMAIN_EPSILON, IDENTITY_GRID_EPSILON, LUT_TEXEL_COMPONENTS, LutColorSpace,
        LutInterpolationMode, MAX_DOMAIN_SPAN_F64, MAX_SUPPORTED_LUT_DIM, MIN_DOMAIN_SPAN_F64,
        MIN_SUPPORTED_LUT_DIM, OPAQUE_ALPHA, SHADER_BUFFER_LUT_DIM, parse_rgb_triple,
        validate_domain_bounds,
    },
    interp_simd::pchip_1d_scalar,
};

/// Minimum valid entry count for a `.cube` `LUT_1D_SIZE` shaper table (`2`).
pub const MIN_SUPPORTED_SHAPER_1D_SIZE: usize = 2;
/// Maximum valid entry count for a `.cube` `LUT_1D_SIZE` shaper table (`65536`).
pub const MAX_SUPPORTED_SHAPER_1D_SIZE: usize = 65_536;

const CUBE_LINE_BYTES_ESTIMATE: usize = 32;
const CUBE_HEADER_BYTES_ESTIMATE: usize = 192;

#[inline]
pub(crate) fn normalize_channel_in_domain(val: f32, lo: f32, hi: f32) -> f32 {
    let span = f64::from(hi) - f64::from(lo);
    if !val.is_finite()
        || !span.is_finite()
        || span <= MIN_DOMAIN_SPAN_F64
        || span > MAX_DOMAIN_SPAN_F64
    {
        0.0
    } else {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "clamped [0.0, 1.0] f64 domain coordinate fits in f32"
        )]
        let norm = ((f64::from(val) - f64::from(lo)) / span).clamp(0.0, 1.0) as f32;
        norm
    }
}

/// Parses a two-float `[min, max]` keyword payload (`LUT_1D_INPUT_RANGE` / `LUT_3D_INPUT_RANGE`).
///
/// # Errors
///
/// Returns [`CubeLutError`] if fewer or more than 2 floats are present, values are non-finite,
/// or `min >= max`.
pub fn parse_input_range_pair(raw: &str, line_number: usize) -> Result<[f32; 2], CubeLutError> {
    let mut parts = raw.split_whitespace();
    let mut next_bound = |label: &str| -> Result<f32, CubeLutError> {
        let tok = parts.next().ok_or_else(|| {
            CubeLutError::InvalidDomain(format!("Missing {label} bound on line {line_number}"))
        })?;
        let val = tok.parse::<f32>().map_err(|e| {
            CubeLutError::InvalidDomain(format!("Invalid {label} float on line {line_number}: {e}"))
        })?;
        if !val.is_finite() {
            return Err(CubeLutError::InvalidDomain(format!(
                "Non-finite {label} bound on line {line_number}"
            )));
        }
        Ok(val)
    };
    let lo = next_bound("min")?;
    let hi = next_bound("max")?;
    if let Some(extra) = parts.next() {
        return Err(CubeLutError::InvalidDomain(format!(
            "Unexpected trailing token '{extra}' on input range line {line_number}"
        )));
    }
    validate_domain_bounds(&[lo; 3], &[hi; 3])?;
    Ok([lo, hi])
}

/// Per-channel 1D shaper lookup table (`LUT_1D_SIZE`) with arbitrary `[domain_min, domain_max]`.
#[derive(Debug, Clone, PartialEq)]
pub struct CubeShaper1D {
    /// Number of RGB entries in [`Self::table`] (`2..=65536`).
    pub size: usize,
    /// Per-channel input domain minimum `[R, G, B]`.
    pub domain_min: [f32; 3],
    /// Per-channel input domain maximum `[R, G, B]`.
    pub domain_max: [f32; 3],
    /// Shaper RGB table of length [`Self::size`].
    pub table: Vec<[f32; 3]>,
}

impl CubeShaper1D {
    /// Constructs a validated [`CubeShaper1D`].
    ///
    /// # Errors
    ///
    /// Returns [`CubeLutError`] if `table.len()` is outside `2..=65536`, domain bounds are
    /// invalid, or any entry is non-finite.
    pub fn new(
        domain_min: [f32; 3],
        domain_max: [f32; 3],
        table: Vec<[f32; 3]>,
    ) -> Result<Self, CubeLutError> {
        let size = table.len();
        if !(MIN_SUPPORTED_SHAPER_1D_SIZE..=MAX_SUPPORTED_SHAPER_1D_SIZE).contains(&size) {
            return Err(CubeLutError::InvalidDimension(format!(
                "LUT_1D_SIZE {size} out of supported range [{MIN_SUPPORTED_SHAPER_1D_SIZE}, {MAX_SUPPORTED_SHAPER_1D_SIZE}]"
            )));
        }
        validate_domain_bounds(&domain_min, &domain_max)?;
        if table
            .iter()
            .any(|row| row.iter().any(|val| !val.is_finite()))
        {
            return Err(CubeLutError::InvalidSyntax(
                "LUT_1D table contains non-finite values".to_owned(),
            ));
        }
        Ok(Self {
            size,
            domain_min,
            domain_max,
            table,
        })
    }

    /// Evaluates the 1D shaper per channel using piecewise-linear interpolation.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "shaper size <= 65536 fits exactly in f32 (24-bit mantissa) and usize"
    )]
    pub fn sample_linear(&self, rgb: [f32; 3]) -> [f32; 3] {
        if self.size < MIN_SUPPORTED_SHAPER_1D_SIZE || self.table.len() != self.size {
            return rgb;
        }
        let max_idx = self.size - 1;
        let scale = max_idx as f32;
        std::array::from_fn(|ch| {
            let u = normalize_channel_in_domain(rgb[ch], self.domain_min[ch], self.domain_max[ch]);
            let pos = u * scale;
            let i0 = (pos.floor() as usize).min(max_idx);
            let i1 = (i0 + 1).min(max_idx);
            let frac = pos - (i0 as f32);
            let v0 = self.table[i0][ch];
            let v1 = self.table[i1][ch];
            let out = v0 + frac * (v1 - v0);
            if out.is_finite() { out } else { 0.0 }
        })
    }

    /// Evaluates the 1D shaper per channel using `C^1` Fritsch-Carlson monotone PCHIP.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "shaper size <= 65536 fits exactly in f32 and usize"
    )]
    pub fn sample_pchip(&self, rgb: [f32; 3]) -> [f32; 3] {
        if self.size < MIN_SUPPORTED_SHAPER_1D_SIZE || self.table.len() != self.size {
            return rgb;
        }
        let max_idx = self.size - 1;
        let max_cell = max_idx.saturating_sub(1);
        let scale = max_idx as f32;
        std::array::from_fn(|ch| {
            let u = normalize_channel_in_domain(rgb[ch], self.domain_min[ch], self.domain_max[ch]);
            let pos = u * scale;
            let base = (pos.floor() as usize).min(max_cell);
            let frac = (pos - (base as f32)).clamp(0.0, 1.0);
            let stencil = [
                self.table[base.saturating_sub(1)][ch],
                self.table[base.min(max_idx)][ch],
                self.table[(base + 1).min(max_idx)][ch],
                self.table[(base + 2).min(max_idx)][ch],
            ];
            let out = pchip_1d_scalar(stencil, frac, base == 0, base >= max_cell);
            if out.is_finite() { out } else { 0.0 }
        })
    }

    /// Returns `true` when the shaper maps `[0.0, 1.0]^3` to itself within `1e-5`.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "shaper indices <= 65536 fit exactly in f32"
    )]
    pub fn is_identity(&self) -> bool {
        if self.size < MIN_SUPPORTED_SHAPER_1D_SIZE || self.table.len() != self.size {
            return false;
        }
        let unit_domain = self.domain_min.iter().all(|&m| m.abs() <= DOMAIN_EPSILON)
            && self
                .domain_max
                .iter()
                .all(|&m| (m - 1.0).abs() <= DOMAIN_EPSILON);
        if !unit_domain {
            return false;
        }
        let denom = (self.size - 1) as f32;
        for (idx, row) in self.table.iter().enumerate() {
            let expected = (idx as f32) / denom;
            if row
                .iter()
                .any(|&v| !v.is_finite() || (v - expected).abs() > IDENTITY_GRID_EPSILON)
            {
                return false;
            }
        }
        true
    }
}

/// Complete Adobe/Iridas & Resolve `.cube` LUT document supporting 1D-only shaper LUTs, 3D-only
/// lattice LUTs, and combined `LUT_1D_SIZE` shaper + `LUT_3D_SIZE` lattice cascades with arbitrary
/// `DOMAIN_MIN` / `DOMAIN_MAX`, `LUT_1D_INPUT_RANGE`, and `LUT_3D_INPUT_RANGE`.
#[derive(Debug, Clone, PartialEq)]
pub struct CubeLut {
    /// Optional `TITLE` from the `.cube` header.
    pub title: Option<String>,
    /// Declared evaluation color space (`# LUT_SPACE:` / `# FILMIC_LUT_SPACE:` or `PostDisplay`).
    pub color_space: LutColorSpace,
    /// Overall input domain minimum `[R, G, B]` accepted by the first stage.
    pub input_min: [f32; 3],
    /// Overall input domain maximum `[R, G, B]` accepted by the first stage.
    pub input_max: [f32; 3],
    /// Explicit `LUT_1D_INPUT_RANGE [min, max]` header if present.
    pub lut_1d_input_range: Option<[f32; 2]>,
    /// Explicit `LUT_3D_INPUT_RANGE [min, max]` header if present.
    pub lut_3d_input_range: Option<[f32; 2]>,
    /// Optional 1D pre-shaper lookup table applied before [`Self::lut_3d`].
    pub shaper_1d: Option<CubeShaper1D>,
    /// Optional 3D lookup lattice applied after [`Self::shaper_1d`].
    pub lut_3d: Option<CubeLut3D>,
}

fn strip_keyword_value<'a>(line: &'a str, keyword: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(keyword)?;
    let first = rest.chars().next()?;
    first.is_whitespace().then(|| rest.trim())
}

#[derive(Default)]
struct CubeHeaderBuilder {
    title: Option<String>,
    size_1d: Option<usize>,
    size_3d: Option<usize>,
    domain_min: Option<[f32; 3]>,
    domain_max: Option<[f32; 3]>,
    range_1d: Option<[f32; 2]>,
    range_3d: Option<[f32; 2]>,
    color_space: LutColorSpace,
}

impl CubeHeaderBuilder {
    fn try_consume_header(
        &mut self,
        line: &str,
        line_no: usize,
        in_data: bool,
    ) -> Result<bool, CubeLutError> {
        if let Some(rest) = strip_keyword_value(line, "TITLE") {
            if in_data {
                return Err(CubeLutError::InvalidSyntax(format!(
                    "Header TITLE after LUT data on line {line_no}"
                )));
            }
            let cleaned = rest.trim_matches('"').to_string();
            if !cleaned.is_empty() {
                self.title = Some(cleaned);
            }
            return Ok(true);
        }
        if let Some(rest) = strip_keyword_value(line, "LUT_1D_SIZE") {
            if in_data || self.size_1d.is_some() {
                return Err(CubeLutError::InvalidSyntax(format!(
                    "Duplicate or misplaced LUT_1D_SIZE on line {line_no}"
                )));
            }
            let n = rest.parse::<usize>().map_err(|e| {
                CubeLutError::InvalidDimension(format!(
                    "Invalid LUT_1D_SIZE on line {line_no}: {e}"
                ))
            })?;
            if !(MIN_SUPPORTED_SHAPER_1D_SIZE..=MAX_SUPPORTED_SHAPER_1D_SIZE).contains(&n) {
                return Err(CubeLutError::InvalidDimension(format!(
                    "LUT_1D_SIZE {n} out of supported range [{MIN_SUPPORTED_SHAPER_1D_SIZE}, {MAX_SUPPORTED_SHAPER_1D_SIZE}]"
                )));
            }
            self.size_1d = Some(n);
            return Ok(true);
        }
        if let Some(rest) = strip_keyword_value(line, "LUT_3D_SIZE") {
            if in_data || self.size_3d.is_some() {
                return Err(CubeLutError::InvalidSyntax(format!(
                    "Duplicate or misplaced LUT_3D_SIZE on line {line_no}"
                )));
            }
            let dim = rest.parse::<usize>().map_err(|e| {
                CubeLutError::InvalidDimension(format!(
                    "Invalid LUT_3D_SIZE on line {line_no}: {e}"
                ))
            })?;
            if !(MIN_SUPPORTED_LUT_DIM..=MAX_SUPPORTED_LUT_DIM).contains(&dim) {
                return Err(CubeLutError::InvalidDimension(format!(
                    "LUT_3D_SIZE {dim} out of supported range [{MIN_SUPPORTED_LUT_DIM}, {MAX_SUPPORTED_LUT_DIM}]"
                )));
            }
            self.size_3d = Some(dim);
            return Ok(true);
        }
        self.try_consume_domain_header(line, line_no, in_data)
    }

    fn try_consume_domain_header(
        &mut self,
        line: &str,
        line_no: usize,
        in_data: bool,
    ) -> Result<bool, CubeLutError> {
        if let Some(rest) = strip_keyword_value(line, "DOMAIN_MIN") {
            if in_data || self.domain_min.is_some() {
                return Err(CubeLutError::InvalidDomain(format!(
                    "Duplicate or misplaced DOMAIN_MIN on line {line_no}"
                )));
            }
            self.domain_min = Some(parse_rgb_triple(rest, line_no)?);
            return Ok(true);
        }
        if let Some(rest) = strip_keyword_value(line, "DOMAIN_MAX") {
            if in_data || self.domain_max.is_some() {
                return Err(CubeLutError::InvalidDomain(format!(
                    "Duplicate or misplaced DOMAIN_MAX on line {line_no}"
                )));
            }
            self.domain_max = Some(parse_rgb_triple(rest, line_no)?);
            return Ok(true);
        }
        if let Some(rest) = strip_keyword_value(line, "LUT_1D_INPUT_RANGE") {
            if in_data || self.range_1d.is_some() {
                return Err(CubeLutError::InvalidDomain(format!(
                    "Duplicate or misplaced LUT_1D_INPUT_RANGE on line {line_no}"
                )));
            }
            self.range_1d = Some(parse_input_range_pair(rest, line_no)?);
            return Ok(true);
        }
        if let Some(rest) = strip_keyword_value(line, "LUT_3D_INPUT_RANGE") {
            if in_data || self.range_3d.is_some() {
                return Err(CubeLutError::InvalidDomain(format!(
                    "Duplicate or misplaced LUT_3D_INPUT_RANGE on line {line_no}"
                )));
            }
            self.range_3d = Some(parse_input_range_pair(rest, line_no)?);
            return Ok(true);
        }
        Ok(strip_keyword_value(line, "LUT_IN_VIDEO_RANGE").is_some()
            || strip_keyword_value(line, "LUT_OUT_VIDEO_RANGE").is_some())
    }
}

#[inline]
fn domains_approx_eq(a: [f32; 3], b: [f32; 3]) -> bool {
    (a[0] - b[0]).abs() <= DOMAIN_EPSILON
        && (a[1] - b[1]).abs() <= DOMAIN_EPSILON
        && (a[2] - b[2]).abs() <= DOMAIN_EPSILON
}

fn write_shaper_header(
    out: &mut String,
    shaper: &CubeShaper1D,
    lut_1d_input_range: Option<[f32; 2]>,
    has_3d: bool,
) -> Result<(), CubeLutError> {
    if shaper.table.len() != shaper.size {
        return Err(CubeLutError::InvalidDimension(
            "CubeShaper1D table length mismatch".to_owned(),
        ));
    }
    writeln!(out, "LUT_1D_SIZE {}", shaper.size)
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
    let uniform_1d = (shaper.domain_min[0] - shaper.domain_min[1]).abs() <= f32::EPSILON
        && (shaper.domain_min[0] - shaper.domain_min[2]).abs() <= f32::EPSILON
        && (shaper.domain_max[0] - shaper.domain_max[1]).abs() <= f32::EPSILON
        && (shaper.domain_max[0] - shaper.domain_max[2]).abs() <= f32::EPSILON;
    if let Some([lo, hi]) = lut_1d_input_range {
        writeln!(out, "LUT_1D_INPUT_RANGE {lo} {hi}")
            .map_err(|e| CubeLutError::Format(e.to_string()))?;
    } else if has_3d && uniform_1d {
        writeln!(
            out,
            "LUT_1D_INPUT_RANGE {} {}",
            shaper.domain_min[0], shaper.domain_max[0]
        )
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
    } else {
        writeln!(
            out,
            "DOMAIN_MIN {} {} {}",
            shaper.domain_min[0], shaper.domain_min[1], shaper.domain_min[2]
        )
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
        writeln!(
            out,
            "DOMAIN_MAX {} {} {}",
            shaper.domain_max[0], shaper.domain_max[1], shaper.domain_max[2]
        )
        .map_err(|e| CubeLutError::Format(e.to_string()))?;
    }
    Ok(())
}

impl CubeLut {
    /// Parses a 1D, 3D, or combined `LUT_1D_SIZE` + `LUT_3D_SIZE` `.cube` document.
    ///
    /// # Errors
    ///
    /// Returns [`CubeLutError`] if neither `LUT_1D_SIZE` nor `LUT_3D_SIZE` is declared, duplicate
    /// headers appear, domain/input ranges are invalid, unknown keywords appear, or row counts
    /// mismatch.
    pub fn parse(cube_text: &str) -> Result<Self, CubeLutError> {
        let mut hdr = CubeHeaderBuilder::default();
        let mut data_rows: Vec<[f32; 3]> = Vec::new();

        for (line_idx, raw_line) in cube_text.lines().enumerate() {
            let line_no = line_idx + 1;
            let line = raw_line.trim().trim_start_matches('\u{FEFF}');
            if line.is_empty() {
                continue;
            }
            if let Some(comment) = line.strip_prefix('#') {
                let trimmed = comment.trim();
                if let Some(val) = trimmed
                    .strip_prefix("LUT_SPACE:")
                    .or_else(|| trimmed.strip_prefix("FILMIC_LUT_SPACE:"))
                    && let Some(parsed) = LutColorSpace::from_header_tag(val)
                {
                    hdr.color_space = parsed;
                }
                continue;
            }
            if hdr.try_consume_header(line, line_no, !data_rows.is_empty())? {
                continue;
            }
            if data_rows.is_empty() {
                data_rows.reserve(
                    hdr.size_1d
                        .unwrap_or(0)
                        .saturating_add(hdr.size_3d.map_or(0, |d| d * d * d)),
                );
            }
            data_rows.push(parse_rgb_triple(line, line_no)?);
        }

        if hdr.size_1d.is_none() && hdr.size_3d.is_none() {
            return Err(CubeLutError::InvalidSyntax(
                "Missing LUT_1D_SIZE or LUT_3D_SIZE header in .cube file".to_owned(),
            ));
        }
        let d_min = hdr.domain_min.unwrap_or([0.0; 3]);
        let d_max = hdr.domain_max.unwrap_or([1.0; 3]);
        validate_domain_bounds(&d_min, &d_max)?;

        let count_1d = hdr.size_1d.unwrap_or(0);
        let count_3d = hdr.size_3d.map_or(0, |d| d * d * d);
        if data_rows.len() != count_1d + count_3d {
            return Err(CubeLutError::InvalidDimension(format!(
                "LUT entry count mismatch: got {} rows, expected {} (1D={count_1d}, 3D={count_3d})",
                data_rows.len(),
                count_1d + count_3d
            )));
        }

        let shaper_1d = if let Some(n1) = hdr.size_1d {
            let (s_min, s_max) = hdr
                .range_1d
                .map_or((d_min, d_max), |[lo, hi]| ([lo; 3], [hi; 3]));
            Some(CubeShaper1D::new(s_min, s_max, data_rows[..n1].to_vec())?)
        } else {
            None
        };

        let lut_3d = hdr.size_3d.map(|dim| {
            let (l_min, l_max) = if let Some([lo, hi]) = hdr.range_3d {
                ([lo; 3], [hi; 3])
            } else if hdr.size_1d.is_some() && hdr.range_1d.is_none() {
                ([0.0; 3], [1.0; 3])
            } else {
                (d_min, d_max)
            };
            let mut rgba_floats = Vec::with_capacity(count_3d * LUT_TEXEL_COMPONENTS);
            for &[r, g, b] in &data_rows[count_1d..] {
                rgba_floats.extend_from_slice(&[r, g, b, OPAQUE_ALPHA]);
            }
            CubeLut3D {
                title: hdr.title.clone(),
                dimension: dim,
                domain_min: l_min,
                domain_max: l_max,
                color_space: hdr.color_space,
                rgba_floats,
            }
        });

        let (input_min, input_max) = shaper_1d.as_ref().map_or_else(
            || {
                lut_3d
                    .as_ref()
                    .map_or((d_min, d_max), |l| (l.domain_min, l.domain_max))
            },
            |s| (s.domain_min, s.domain_max),
        );

        Ok(Self {
            title: hdr.title,
            color_space: hdr.color_space,
            input_min,
            input_max,
            lut_1d_input_range: hdr.range_1d,
            lut_3d_input_range: hdr.range_3d,
            shaper_1d,
            lut_3d,
        })
    }

    /// Evaluates the exact cascade (`shaper_1d` linear -> `lut_3d` tetrahedral) at `rgb`.
    #[must_use]
    pub fn sample_tetrahedral(&self, rgb: [f32; 3]) -> [f32; 3] {
        let shaped = self
            .shaper_1d
            .as_ref()
            .map_or(rgb, |shaper| shaper.sample_linear(rgb));
        self.lut_3d
            .as_ref()
            .map_or(shaped, |lut| lut.sample_tetrahedral(shaped))
    }

    /// Evaluates the exact cascade (`shaper_1d` monotone PCHIP -> `lut_3d` monotone PCHIP).
    #[must_use]
    pub fn sample_pchip(&self, rgb: [f32; 3]) -> [f32; 3] {
        let shaped = self
            .shaper_1d
            .as_ref()
            .map_or(rgb, |shaper| shaper.sample_pchip(rgb));
        self.lut_3d
            .as_ref()
            .map_or(shaped, |lut| lut.sample_pchip(shaped))
    }

    /// Evaluates the cascade with `mode` (`Tetrahedral` or `MonotonePchip`).
    #[must_use]
    pub fn sample_with_mode(&self, rgb: [f32; 3], mode: LutInterpolationMode) -> [f32; 3] {
        match mode {
            LutInterpolationMode::Tetrahedral => self.sample_tetrahedral(rgb),
            LutInterpolationMode::MonotonePchip => self.sample_pchip(rgb),
        }
    }

    /// Evaluates this [`CubeLut`] in its declared [`Self::color_space`] on an OETF-encoded pixel,
    /// preserving arbitrary `DOMAIN_MIN` / `DOMAIN_MAX` and `LUT_1D_INPUT_RANGE` bounds.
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

    /// Returns `true` when both optional stages map `[0.0, 1.0]^3` to identity within `1e-5`.
    #[must_use]
    pub fn is_identity(&self) -> bool {
        let shaper_ok = self
            .shaper_1d
            .as_ref()
            .is_none_or(CubeShaper1D::is_identity);
        let lut3d_ok = self.lut_3d.as_ref().is_none_or(CubeLut3D::is_identity);
        shaper_ok && lut3d_ok && (self.shaper_1d.is_some() || self.lut_3d.is_some())
    }

    /// Bakes this 1D, 3D, or combined 1D+3D LUT into a standalone `target_dim^3` [`CubeLut3D`]
    /// spanning `[self.input_min, self.input_max]`.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        reason = "clamped LUT grid indices (<= 128) fit losslessly in f32"
    )]
    pub fn bake_to_3d(&self, target_dim: usize) -> CubeLut3D {
        let dim = target_dim.clamp(MIN_SUPPORTED_LUT_DIM, MAX_SUPPORTED_LUT_DIM);
        if self.shaper_1d.is_none()
            && let Some(ref lut3d) = self.lut_3d
            && lut3d.dimension == dim
        {
            return lut3d.clone();
        }
        let denom = (dim - 1) as f32;
        let lerp = |ch: usize, idx: usize| {
            let t = (idx as f32) / denom;
            self.input_min[ch] + t * (self.input_max[ch] - self.input_min[ch])
        };
        let mut rgba_floats = Vec::with_capacity(dim * dim * dim * LUT_TEXEL_COMPONENTS);
        for z_idx in 0..dim {
            let blue = lerp(2, z_idx);
            for y_idx in 0..dim {
                let green = lerp(1, y_idx);
                for x_idx in 0..dim {
                    let red = lerp(0, x_idx);
                    let s = self.sample_pchip([red, green, blue]);
                    rgba_floats.extend_from_slice(&[s[0], s[1], s[2], OPAQUE_ALPHA]);
                }
            }
        }
        CubeLut3D {
            title: self.title.clone(),
            dimension: dim,
            domain_min: self.input_min,
            domain_max: self.input_max,
            color_space: self.color_space,
            rgba_floats,
        }
    }

    /// Converts this parsed document into a [`CubeLut3D`], returning the native 3D lattice when no
    /// non-trivial 1D shaper is present or baking the 1D+3D cascade across `[input_min, input_max]`.
    #[must_use]
    pub fn into_cube_lut_3d(self) -> CubeLut3D {
        match (&self.shaper_1d, &self.lut_3d) {
            (None, Some(_)) => {
                if let Some(lut3d) = self.lut_3d {
                    return lut3d;
                }
                self.bake_to_3d(SHADER_BUFFER_LUT_DIM)
            }
            (Some(shaper), Some(lut3d))
                if shaper.is_identity()
                    && domains_approx_eq(lut3d.domain_min, shaper.domain_min)
                    && domains_approx_eq(lut3d.domain_max, shaper.domain_max) =>
            {
                lut3d.clone()
            }
            (_, Some(lut3d)) => self.bake_to_3d(lut3d.dimension),
            (Some(_), None) => self.bake_to_3d(SHADER_BUFFER_LUT_DIM),
            (None, None) => self.bake_to_3d(MIN_SUPPORTED_LUT_DIM),
        }
    }

    /// Serializes this [`CubeLut`] (including optional 1D shaper and input ranges) to `.cube` text.
    ///
    /// # Errors
    ///
    /// Returns [`CubeLutError`] if both stages are `None`, internal buffer lengths are
    /// inconsistent, or formatting fails.
    pub fn to_cube_string(&self, precision: usize) -> Result<String, CubeLutError> {
        if self.shaper_1d.is_none() && self.lut_3d.is_none() {
            return Err(CubeLutError::InvalidDimension(
                "CubeLut contains neither shaper_1d nor lut_3d".to_owned(),
            ));
        }
        let rows_1d = self.shaper_1d.as_ref().map_or(0, |s| s.size);
        let rows_3d = self
            .lut_3d
            .as_ref()
            .map_or(0, |l| l.dimension * l.dimension * l.dimension);
        let mut out = String::with_capacity(
            (rows_1d + rows_3d) * CUBE_LINE_BYTES_ESTIMATE + CUBE_HEADER_BYTES_ESTIMATE,
        );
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
        if let Some(ref shaper) = self.shaper_1d {
            write_shaper_header(
                &mut out,
                shaper,
                self.lut_1d_input_range,
                self.lut_3d.is_some(),
            )?;
        }
        if let Some(ref lut3d) = self.lut_3d {
            let count = lut3d.dimension * lut3d.dimension * lut3d.dimension;
            if lut3d.rgba_floats.len() != count * LUT_TEXEL_COMPONENTS {
                return Err(CubeLutError::InvalidDimension(
                    "CubeLut3D rgba_floats length mismatch".to_owned(),
                ));
            }
            writeln!(out, "LUT_3D_SIZE {}", lut3d.dimension)
                .map_err(|e| CubeLutError::Format(e.to_string()))?;
            if let Some([lo, hi]) = self.lut_3d_input_range {
                writeln!(out, "LUT_3D_INPUT_RANGE {lo} {hi}")
                    .map_err(|e| CubeLutError::Format(e.to_string()))?;
            } else if self.shaper_1d.is_none() || self.lut_1d_input_range.is_some() {
                writeln!(
                    out,
                    "DOMAIN_MIN {} {} {}",
                    lut3d.domain_min[0], lut3d.domain_min[1], lut3d.domain_min[2]
                )
                .map_err(|e| CubeLutError::Format(e.to_string()))?;
                writeln!(
                    out,
                    "DOMAIN_MAX {} {} {}",
                    lut3d.domain_max[0], lut3d.domain_max[1], lut3d.domain_max[2]
                )
                .map_err(|e| CubeLutError::Format(e.to_string()))?;
            }
        }
        if let Some(ref shaper) = self.shaper_1d {
            for px in &shaper.table {
                writeln!(
                    out,
                    "{:.prec$} {:.prec$} {:.prec$}",
                    px[0],
                    px[1],
                    px[2],
                    prec = precision
                )
                .map_err(|e| CubeLutError::Format(e.to_string()))?;
            }
        }
        if let Some(ref lut3d) = self.lut_3d {
            for chunk in lut3d.rgba_floats.as_chunks::<LUT_TEXEL_COMPONENTS>().0 {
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
        }
        Ok(out)
    }
}

pub(crate) fn evaluate_domain_lut_in_space<F>(
    color_enc: [f32; 3],
    working_is_rec2020: bool,
    space: LutColorSpace,
    sample_domain: F,
) -> [f32; 3]
where
    F: Fn([f32; 3]) -> [f32; 3],
{
    match space {
        LutColorSpace::PostDisplay => {
            if working_is_rec2020 {
                let lin_2020 = color_enc.map(iec_61966_2_1_eotf);
                let clamped_srgb = linear_rec2020_to_srgb(lin_2020).map(|v| v.clamp(0.0, 1.0));
                let lut_lin_srgb =
                    sample_domain(clamped_srgb.map(iec_61966_2_1_oetf)).map(iec_61966_2_1_eotf);
                let delta_2020 = linear_srgb_to_rec2020([
                    lut_lin_srgb[0] - clamped_srgb[0],
                    lut_lin_srgb[1] - clamped_srgb[1],
                    lut_lin_srgb[2] - clamped_srgb[2],
                ]);
                std::array::from_fn(|i| iec_61966_2_1_oetf((lin_2020[i] + delta_2020[i]).max(0.0)))
            } else {
                sample_domain(color_enc)
            }
        }
        LutColorSpace::SceneLinearRec2020 => {
            let lin_2020 = if working_is_rec2020 {
                color_enc.map(iec_61966_2_1_eotf)
            } else {
                linear_srgb_to_rec2020(color_enc.map(iec_61966_2_1_eotf))
            };
            let lut_2020 = sample_domain(lin_2020);
            let out_lin = if working_is_rec2020 {
                lut_2020
            } else {
                linear_rec2020_to_srgb(lut_2020)
            };
            out_lin.map(|v| iec_61966_2_1_oetf(v.max(0.0)))
        }
        LutColorSpace::AcesCctAp1 => {
            let lin_srgb = if working_is_rec2020 {
                linear_rec2020_to_srgb(color_enc.map(iec_61966_2_1_eotf))
            } else {
                color_enc.map(iec_61966_2_1_eotf)
            };
            let cct_in = aces_cct_encode_rgb(srgb_linear_to_ap1(lin_srgb));
            let lin_srgb_out = ap1_to_srgb_linear(aces_cct_decode_rgb(sample_domain(cct_in)));
            let out_lin = if working_is_rec2020 {
                linear_srgb_to_rec2020(lin_srgb_out)
            } else {
                lin_srgb_out
            };
            out_lin.map(|v| iec_61966_2_1_oetf(v.max(0.0)))
        }
        LutColorSpace::AppleLogBt2020 => {
            let lin_2020 = if working_is_rec2020 {
                color_enc.map(iec_61966_2_1_eotf)
            } else {
                linear_srgb_to_rec2020(color_enc.map(iec_61966_2_1_eotf))
            };
            let alog_in = lin_2020.map(apple_log_encode);
            let lin_2020_out = sample_domain(alog_in).map(apple_log_decode);
            let out_lin = if working_is_rec2020 {
                lin_2020_out
            } else {
                linear_rec2020_to_srgb(lin_2020_out)
            };
            out_lin.map(|v| iec_61966_2_1_oetf(v.max(0.0)))
        }
    }
}
