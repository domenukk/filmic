//! Fast SIMD (`wide::f64x4`) linear strength blending for Adobe/Iridas `.cube` 1D, 3D, and
//! combined 1D+3D LUT text files.
//!
//! Replaces per-line Dart `RegExp` + `String` splitting with a single-allocation Rust/SIMD pass
//! while preserving exact `.cube` header directives, comments, `DOMAIN_MIN`/`DOMAIN_MAX`,
//! `LUT_1D_INPUT_RANGE`, `LUT_3D_INPUT_RANGE`, and 6-decimal formatting.

use std::fmt::Write as _;

use wide::f64x4;

const MIN_LUT_BLEND_STRENGTH: f64 = 0.0;
const MAX_LUT_BLEND_STRENGTH: f64 = 1.0;
const IDENTITY_PASSTHROUGH_THRESHOLD: f64 = 0.999;
const MIN_SUPPORTED_LUT_SIZE: usize = 2;

struct ScannedLine<'a> {
    raw: &'a str,
    stripped: &'a str,
    is_comment_only: bool,
    had_inline_comment: bool,
}

fn strip_inline_cube_comment(raw_line: &str) -> ScannedLine<'_> {
    if raw_line.trim_start().starts_with('#') {
        return ScannedLine {
            raw: raw_line,
            stripped: raw_line,
            is_comment_only: true,
            had_inline_comment: false,
        };
    }
    let mut in_quotes = false;
    for (idx, byte) in raw_line.bytes().enumerate() {
        if byte == b'"' {
            in_quotes = !in_quotes;
        } else if byte == b'#' && !in_quotes {
            return ScannedLine {
                raw: raw_line,
                stripped: raw_line[..idx].trim_end(),
                is_comment_only: false,
                had_inline_comment: true,
            };
        }
    }
    ScannedLine {
        raw: raw_line,
        stripped: raw_line,
        is_comment_only: false,
        had_inline_comment: false,
    }
}

fn starts_with_keyword_char(s: &str) -> bool {
    s.as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
}

fn try_parse_triple(tokens: &[&str]) -> Option<[f64; 3]> {
    if tokens.len() != 3 {
        return None;
    }
    let r = tokens[0].parse::<f64>().ok()?;
    let g = tokens[1].parse::<f64>().ok()?;
    let b = tokens[2].parse::<f64>().ok()?;
    (r.is_finite() && g.is_finite() && b.is_finite()).then_some([r, g, b])
}

fn try_parse_input_range(tokens: &[&str]) -> Option<(f64, f64)> {
    if tokens.len() != 3 {
        return None;
    }
    let lo = tokens[1].parse::<f64>().ok()?;
    let hi = tokens[2].parse::<f64>().ok()?;
    (lo.is_finite() && hi.is_finite() && lo < hi).then_some((lo, hi))
}

fn is_valid_domain_pair(min_vals: [f64; 3], max_vals: [f64; 3]) -> bool {
    min_vals[0] < max_vals[0] && min_vals[1] < max_vals[1] && min_vals[2] < max_vals[2]
}

#[inline]
fn blend_rgb_simd(id: [f64; 3], rgb: [f64; 3], strength: f64x4) -> [f64; 3] {
    let id_v = f64x4::from_array([id[0], id[1], id[2], 0.0]);
    let rgb_v = f64x4::from_array([rgb[0], rgb[1], rgb[2], 0.0]);
    let blended = (id_v + (rgb_v - id_v) * strength).to_array();
    [blended[0], blended[1], blended[2]]
}

#[inline]
fn u_to_f64(value: usize) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}

struct ParsedCubeHeader {
    dim3d: usize,
    expected1d_rows: usize,
    total_expected_rows: usize,
    inv_max1d: f64,
    inv_max3d: f64,
    dim3d_sq: usize,
    min1d: [f64; 3],
    span1d: [f64; 3],
    min3d: [f64; 3],
    span3d: [f64; 3],
}

impl ParsedCubeHeader {
    #[inline]
    fn identity_at(&self, row_index: usize) -> [f64; 3] {
        if row_index < self.expected1d_rows {
            let t = u_to_f64(row_index) * self.inv_max1d;
            return [
                self.min1d[0] + t * self.span1d[0],
                self.min1d[1] + t * self.span1d[1],
                self.min1d[2] + t * self.span1d[2],
            ];
        }
        let pt = row_index - self.expected1d_rows;
        let ri = pt % self.dim3d;
        let gi = (pt / self.dim3d) % self.dim3d;
        let bi = pt / self.dim3d_sq;
        [
            self.min3d[0] + (u_to_f64(ri) * self.inv_max3d) * self.span3d[0],
            self.min3d[1] + (u_to_f64(gi) * self.inv_max3d) * self.span3d[1],
            self.min3d[2] + (u_to_f64(bi) * self.inv_max3d) * self.span3d[2],
        ]
    }
}

fn parse_cube_header<'a>(
    scanned_lines: &[ScannedLine<'a>],
    parts_buf: &mut Vec<&'a str>,
) -> Option<ParsedCubeHeader> {
    let mut dim1d = 0_usize;
    let mut dim3d = 0_usize;
    let mut parsed_domain_min: Option<[f64; 3]> = None;
    let mut parsed_domain_max: Option<[f64; 3]> = None;
    let mut range1d: Option<(f64, f64)> = None;
    let mut range3d: Option<(f64, f64)> = None;

    for line in scanned_lines {
        if line.is_comment_only {
            continue;
        }
        let trimmed = line.stripped.trim().trim_start_matches('\u{FEFF}');
        if trimmed.is_empty() || !starts_with_keyword_char(trimmed) {
            continue;
        }
        parts_buf.clear();
        parts_buf.extend(trimmed.split_whitespace());
        match parts_buf.first().copied().unwrap_or("") {
            "LUT_1D_SIZE" if parts_buf.len() == 2 => {
                dim1d = parts_buf[1].parse::<usize>().unwrap_or(0);
            }
            "LUT_3D_SIZE" if parts_buf.len() == 2 => {
                dim3d = parts_buf[1].parse::<usize>().unwrap_or(0);
            }
            "DOMAIN_MIN" => parsed_domain_min = try_parse_triple(&parts_buf[1..]),
            "DOMAIN_MAX" => parsed_domain_max = try_parse_triple(&parts_buf[1..]),
            "LUT_1D_INPUT_RANGE" => range1d = try_parse_input_range(parts_buf),
            "LUT_3D_INPUT_RANGE" => range3d = try_parse_input_range(parts_buf),
            _ => {}
        }
    }

    let has1d = dim1d >= MIN_SUPPORTED_LUT_SIZE;
    let has3d = dim3d >= MIN_SUPPORTED_LUT_SIZE;
    if !has1d && !has3d {
        return None;
    }
    let cand_min = parsed_domain_min.unwrap_or([0.0, 0.0, 0.0]);
    let cand_max = parsed_domain_max.unwrap_or([1.0, 1.0, 1.0]);
    let (base_min, base_max) = if is_valid_domain_pair(cand_min, cand_max) {
        (cand_min, cand_max)
    } else {
        ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0])
    };
    let (min1d, max1d) = range1d.map_or((base_min, base_max), |(lo, hi)| ([lo; 3], [hi; 3]));
    let (min3d, max3d) = range3d.map_or((base_min, base_max), |(lo, hi)| ([lo; 3], [hi; 3]));
    let expected1d_rows = if has1d { dim1d } else { 0 };
    let expected3d_rows = if has3d {
        dim3d.saturating_mul(dim3d).saturating_mul(dim3d)
    } else {
        0
    };
    Some(ParsedCubeHeader {
        dim3d,
        expected1d_rows,
        total_expected_rows: expected1d_rows.saturating_add(expected3d_rows),
        inv_max1d: if has1d {
            1.0 / u_to_f64(dim1d - 1)
        } else {
            1.0
        },
        inv_max3d: if has3d {
            1.0 / u_to_f64(dim3d - 1)
        } else {
            1.0
        },
        dim3d_sq: dim3d.saturating_mul(dim3d),
        min1d,
        span1d: [
            max1d[0] - min1d[0],
            max1d[1] - min1d[1],
            max1d[2] - min1d[2],
        ],
        min3d,
        span3d: [
            max3d[0] - min3d[0],
            max3d[1] - min3d[1],
            max3d[2] - min3d[2],
        ],
    })
}

/// Blends an Adobe/Iridas `.cube` 1D, 3D, or combined 1D+3D LUT text linearly toward its domain
/// identity lattice by `strength` clamped to `[0.0, 1.0]`, stripping inline `#` comments outside
/// quoted strings.
#[must_use]
pub fn blend_cube_lut_text_strength(cube_text: &str, strength: f64) -> String {
    let clamped = if strength.is_nan() {
        MIN_LUT_BLEND_STRENGTH
    } else {
        strength.clamp(MIN_LUT_BLEND_STRENGTH, MAX_LUT_BLEND_STRENGTH)
    };
    if cube_text.trim().is_empty() {
        return cube_text.to_owned();
    }

    let raw_lines: Vec<&str> = cube_text
        .split('\n')
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let scanned_lines: Vec<ScannedLine<'_>> = raw_lines
        .iter()
        .map(|line| strip_inline_cube_comment(line))
        .collect();
    if clamped >= IDENTITY_PASSTHROUGH_THRESHOLD
        && !scanned_lines.iter().any(|l| l.had_inline_comment)
    {
        return cube_text.to_owned();
    }

    let mut parts_buf: Vec<&str> = Vec::with_capacity(8);
    let Some(hdr) = parse_cube_header(&scanned_lines, &mut parts_buf) else {
        return cube_text.to_owned();
    };
    let strength_v = f64x4::splat(clamped);
    let has_trailing_newline =
        raw_lines.len() > 1 && raw_lines.last().is_some_and(|l| l.is_empty());
    let effective_count = if has_trailing_newline {
        raw_lines.len() - 1
    } else {
        raw_lines.len()
    };

    let mut out = String::with_capacity(cube_text.len().saturating_add(64));
    let mut row_index = 0_usize;
    for scanned in &scanned_lines[..effective_count] {
        if scanned.is_comment_only {
            out.push_str(scanned.raw);
            out.push('\n');
            continue;
        }
        let trimmed = scanned.stripped.trim();
        if trimmed.is_empty() {
            if !scanned.had_inline_comment {
                out.push_str(scanned.raw);
                out.push('\n');
            }
            continue;
        }
        if starts_with_keyword_char(trimmed) {
            out.push_str(if scanned.had_inline_comment {
                scanned.stripped
            } else {
                scanned.raw
            });
            out.push('\n');
            continue;
        }
        parts_buf.clear();
        parts_buf.extend(trimmed.split_whitespace());
        if row_index < hdr.total_expected_rows
            && let Some(rgb) = try_parse_triple(&parts_buf)
        {
            let [br, bg, bb] = blend_rgb_simd(hdr.identity_at(row_index), rgb, strength_v);
            let _write_ok = writeln!(out, "{br:.6} {bg:.6} {bb:.6}");
            row_index += 1;
            continue;
        }
        out.push_str(if scanned.had_inline_comment {
            scanned.stripped
        } else {
            scanned.raw
        });
        out.push('\n');
    }
    out
}

#[cfg(test)]
mod tests {
    use super::blend_cube_lut_text_strength;

    #[test]
    fn blends_1d_3d_combined_domains_and_strips_inline_comments() {
        let cube = "TITLE \"Test #kept\"\nLUT_1D_SIZE 2\nLUT_3D_SIZE 2\n\
                    LUT_1D_INPUT_RANGE -1.0 1.0\nDOMAIN_MIN 0.0 0.0 0.0\nDOMAIN_MAX 2.0 2.0 2.0\n\
                    0.0 0.0 0.0 # inline\n0.0 0.0 0.0\n\
                    2.0 2.0 2.0\n2.0 2.0 2.0\n2.0 2.0 2.0\n2.0 2.0 2.0\n\
                    2.0 2.0 2.0\n2.0 2.0 2.0\n2.0 2.0 2.0\n2.0 2.0 2.0\n";
        let at_zero = blend_cube_lut_text_strength(cube, 0.0);
        assert!(at_zero.contains("TITLE \"Test #kept\""));
        assert!(!at_zero.contains("# inline"));
        assert!(at_zero.contains("-1.000000 -1.000000 -1.000000"));
        assert!(at_zero.contains("1.000000 1.000000 1.000000"));
        assert!(at_zero.contains("0.000000 0.000000 0.000000"));
        assert!(at_zero.contains("2.000000 2.000000 2.000000"));
        let at_half = blend_cube_lut_text_strength(cube, 0.5);
        assert!(at_half.contains("-0.500000 -0.500000 -0.500000"));
    }
}
