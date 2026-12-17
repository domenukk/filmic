//! Photo frame & border rendering engine (`GalleryWhite`, `ObsidianMatte`, `InstantCaption`,
//! `FilmRebate35mm`) with anti-aliased SDF vector typography imprinting Film Simulation,
//! focal length, aperture, shutter speed, ISO, and frame/date metadata.

#[cfg(feature = "cli")]
pub mod cli_framing;
pub(crate) mod glyphs;
mod render;
mod render_16bit;

use serde::{Deserialize, Serialize};

pub use self::{
    render::{render_photo_frame, render_photo_frame_for_color_space},
    render_16bit::compose_photo_frame_rgb16,
};

const BORDER_COMMENT_PREFIX: &str = "FILMIC-BORDER:";

/// Injects a `FILMIC-BORDER:` JPEG `COM` (`0xFFFE`) marker right after `SOI` (`0xFFD8`)
/// for metadata consumers while keeping `APP1`/`APP2` segments intact.
#[must_use]
pub(crate) fn inject_filmic_border_comment(jpeg_bytes: &[u8], spec: &PhotoFrameSpec) -> Vec<u8> {
    const JPEG_MARKER_PREFIX: u8 = 0xFF;
    const JPEG_COM_MARKER_CODE: u8 = 0xFE;
    use crate::{
        color_science::filmic_hdr::{jpeg_has_iso21496_gain_map, recompute_mpf_offsets_in_place},
        constants::JPEG_SOI_MARKER,
    };
    if spec.style == PhotoFrameStyle::None
        || jpeg_bytes.len() < JPEG_SOI_MARKER.len()
        || !jpeg_bytes.starts_with(&JPEG_SOI_MARKER)
    {
        return jpeg_bytes.to_vec();
    }
    let sim = if spec.film_simulation.trim().is_empty() {
        spec.stock_code.trim()
    } else {
        spec.film_simulation.trim()
    };
    let comment = format!(
        "{BORDER_COMMENT_PREFIX}{sim}|{}|{}",
        spec.caption_label.trim(),
        spec.style.slug()
    );
    let payload = comment.as_bytes();
    let Ok(seg_len) = u16::try_from(payload.len().saturating_add(2)) else {
        return jpeg_bytes.to_vec();
    };
    let mut out = Vec::with_capacity(jpeg_bytes.len() + payload.len() + 4);
    out.extend_from_slice(&JPEG_SOI_MARKER);
    out.push(JPEG_MARKER_PREFIX);
    out.push(JPEG_COM_MARKER_CODE);
    out.extend_from_slice(&seg_len.to_be_bytes());
    out.extend_from_slice(payload);
    out.extend_from_slice(&jpeg_bytes[JPEG_SOI_MARKER.len()..]);
    if jpeg_has_iso21496_gain_map(&out) && !recompute_mpf_offsets_in_place(&mut out) {
        log::warn!("MPF offset recomputation after COM border comment did not find MPF directory");
    }
    out
}

const CAPTION_SEPARATOR: &str = " · ";
const MAX_FRAME_TOKEN_LEN: usize = 5;
const MIN_YEAR_TOKEN_VALUE: u32 = 1900;
const MAX_YEAR_TOKEN_VALUE: u32 = 2199;

/// Available photographic print & film border styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum PhotoFrameStyle {
    /// Full-bleed borderless output.
    #[default]
    None,
    /// Warm museum-rag white gallery border with Film Simulation & EXIF caption plate.
    GalleryWhite,
    /// Deep darkroom obsidian matte border with silver-halide & brass typography.
    ObsidianMatte,
    /// Classic asymmetric instant-film print with wide bottom caption chin.
    InstantCaption,
    /// Solid-black 35mm sprocketed film rebate with amber-gold latent edge markings.
    FilmRebate35mm,
}

impl PhotoFrameStyle {
    /// Parses a CLI/config slug (`none`, `gallery-white`, `obsidian-matte`, `instant-caption`, `film-rebate`).
    ///
    /// # Errors
    ///
    /// Returns a descriptive error string if `raw` does not match a known frame style.
    pub fn parse_slug(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "none" | "off" => Ok(Self::None),
            "gallery" | "gallery-white" | "white" => Ok(Self::GalleryWhite),
            "obsidian" | "obsidian-matte" | "dark" | "matte" => Ok(Self::ObsidianMatte),
            "instant" | "instant-caption" | "polaroid" => Ok(Self::InstantCaption),
            "rebate" | "film-rebate" | "film-rebate-35mm" | "35mm" | "rebate-35mm" => {
                Ok(Self::FilmRebate35mm)
            }
            other => Err(format!(
                "Unknown --frame style '{other}'. Expected: none, gallery-white, obsidian-matte, instant-caption, or film-rebate"
            )),
        }
    }

    /// Canonical hyphenated CLI/metadata slug.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::GalleryWhite => "gallery-white",
            Self::ObsidianMatte => "obsidian-matte",
            Self::InstantCaption => "instant-caption",
            Self::FilmRebate35mm => "film-rebate",
        }
    }
}

/// Complete specification for rendering a photographic border and metadata imprint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoFrameSpec {
    /// Visual border template.
    pub style: PhotoFrameStyle,
    /// Film simulation or custom recipe name (e.g. `"Chrome 64"`).
    pub film_simulation: String,
    /// Short stock code (e.g. `"CH-64"`).
    pub stock_code: String,
    /// 35mm-equivalent focal length in millimeters (`<= 0.0` omits focal length).
    pub focal_length_mm: f32,
    /// Lens aperture f-number (`<= 0.0` omits aperture).
    pub aperture_f_number: f32,
    /// Exposure duration in seconds (`<= 0.0` omits shutter speed).
    pub shutter_speed_s: f64,
    /// Sensor ISO sensitivity (`0` omits ISO).
    pub iso: u32,
    /// Optional roll/frame or date label (e.g. `"ROLL #1 · 2A"` or `"2026-11-04"`).
    pub caption_label: String,
    /// Whether to imprint the film simulation name on the frame.
    pub show_film_simulation: bool,
    /// Whether to imprint focal length, aperture, shutter speed, and ISO on the frame.
    pub show_exposure_metadata: bool,
    /// Whether to imprint `caption_label` on the frame.
    pub show_caption_label: bool,
}

impl Default for PhotoFrameSpec {
    fn default() -> Self {
        Self {
            style: PhotoFrameStyle::None,
            film_simulation: String::new(),
            stock_code: String::new(),
            focal_length_mm: 0.0,
            aperture_f_number: 0.0,
            shutter_speed_s: 0.0,
            iso: 0,
            caption_label: String::new(),
            show_film_simulation: true,
            show_exposure_metadata: true,
            show_caption_label: true,
        }
    }
}

/// Formats a shutter duration in seconds as a compact photographic shutter string (`1/250s`, `0.5s`, `2s`).
#[must_use]
// SAFETY-OF-CAST: Clamped reciprocal denominators in [2.0, 64_000.0] fit losslessly in u32.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped reciprocal shutter denominators in [2, 64000] fit in u32"
)]
pub fn format_frame_shutter_speed(seconds: f64) -> String {
    if !seconds.is_finite() || seconds <= 0.0 {
        return String::new();
    }
    if seconds >= 1.0 {
        if (seconds - seconds.round()).abs() < 0.05 {
            return format!("{:.0}s", seconds.round());
        }
        return format!("{seconds:.1}s");
    }
    if seconds >= 0.3 {
        return format!("{seconds:.1}s");
    }
    let denom = (1.0 / seconds).round().clamp(2.0, 64_000.0) as u32;
    format!("1/{denom}s")
}

/// Formats a lens aperture f-number preserving hundredths precision when non-zero (`f/1.68`,
/// `f/1.05`, `f/2.8`, `f/2.0`, `f/1.8`) instead of rounding `1.68` blindly to `1.7` (`B10`).
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped positive aperture hundredths in 1..=640_000 fit losslessly in u32"
)]
pub fn format_frame_aperture(f_number: f32) -> String {
    if !f_number.is_finite() || f_number <= 0.0 {
        return String::new();
    }
    let hundredths = (f64::from(f_number) * 100.0).round().clamp(1.0, 640_000.0) as u32;
    let whole = hundredths / 100;
    let frac = hundredths % 100;
    if frac.is_multiple_of(10) {
        format!("f/{whole}.{}", frac / 10)
    } else {
        format!("f/{whole}.{frac:02}")
    }
}

/// Uppercases free-form caption words while preserving SI/optical unit tokens (`24mm`, `1/125s`, `f/1.68`, `ƒ/1.68`, `2x`).
fn format_word_preserving_si_units(word: &str) -> String {
    if let Some(rest) = word.strip_prefix("ƒ/")
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return format!("ƒ/{rest}");
    }
    let lower = word.to_ascii_lowercase();
    if let Some(rest) = lower.strip_prefix("f/")
        && !rest.is_empty()
        && rest.chars().all(|c| c.is_ascii_digit() || c == '.')
    {
        return format!("f/{rest}");
    }
    for suffix in ["mm", "s", "x"] {
        if let Some(num) = lower.strip_suffix(suffix)
            && !num.is_empty()
            && num.chars().any(|c| c.is_ascii_digit())
            && num
                .chars()
                .all(|c| c.is_ascii_digit() || c == '.' || c == '/')
        {
            return format!("{num}{suffix}");
        }
    }
    word.to_ascii_uppercase()
}

pub(crate) fn uppercase_preserving_si_units(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut token = String::new();
    for ch in text.chars() {
        if ch.is_whitespace() || ch == '·' || ch == '|' || ch == ',' || ch == '(' || ch == ')' {
            if !token.is_empty() {
                out.push_str(&format_word_preserving_si_units(&token));
                token.clear();
            }
            out.push(ch);
        } else {
            token.push(ch);
        }
    }
    if !token.is_empty() {
        out.push_str(&format_word_preserving_si_units(&token));
    }
    out
}

fn is_frame_marker_token(token: &str) -> bool {
    let t = token.trim();
    if t.is_empty() || t.len() > MAX_FRAME_TOKEN_LEN {
        return false;
    }
    if let Ok(year) = t.parse::<u32>()
        && (MIN_YEAR_TOKEN_VALUE..=MAX_YEAR_TOKEN_VALUE).contains(&year)
    {
        return false;
    }
    t.chars().any(|c| c.is_ascii_digit())
        && t.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '#' || c == '-')
}

impl PhotoFrameSpec {
    /// Builds the primary film-simulation title string (uppercase engraved style).
    #[must_use]
    pub fn formatted_title(&self) -> String {
        if !self.show_film_simulation {
            return String::new();
        }
        let sim = self.film_simulation.trim();
        let code = self.stock_code.trim();
        if sim.is_empty() && code.is_empty() {
            String::new()
        } else if sim.is_empty() {
            code.to_ascii_uppercase()
        } else {
            sim.to_ascii_uppercase()
        }
    }

    pub(crate) fn push_optical_exposure_parts(&self, parts: &mut Vec<String>) {
        if !self.show_exposure_metadata {
            return;
        }
        if self.focal_length_mm.is_finite() && self.focal_length_mm > 0.0 {
            parts.push(format!("{:.0}mm", self.focal_length_mm.round()));
        }
        let f_str = format_frame_aperture(self.aperture_f_number);
        if !f_str.is_empty() {
            parts.push(f_str);
        }
        let ss = format_frame_shutter_speed(self.shutter_speed_s);
        if !ss.is_empty() {
            parts.push(ss);
        }
        if self.iso > 0 {
            parts.push(format!("ISO {}", self.iso));
        }
    }

    /// Builds the formatted optical & exposure metadata line (`35mm · f/1.8 · 1/250s · ISO 400`).
    #[must_use]
    pub fn formatted_exposure_line(&self) -> String {
        let mut parts: Vec<String> = Vec::with_capacity(5);
        self.push_optical_exposure_parts(&mut parts);
        if self.show_caption_label {
            let cap = self.caption_label.trim();
            if !cap.is_empty() {
                parts.push(uppercase_preserving_si_units(cap));
            }
        }
        parts.join(CAPTION_SEPARATOR)
    }

    /// Splits `caption_label` into `(top_frame_marker, bottom_date_or_roll)` for 35mm rebates so
    /// no token is ever printed twice across top and bottom edges.
    pub(crate) fn split_rebate_caption(&self) -> (Option<String>, Option<String>) {
        if !self.show_caption_label {
            return (None, None);
        }
        let formatted = uppercase_preserving_si_units(self.caption_label.trim());
        if formatted.is_empty() {
            return (None, None);
        }
        let segments: Vec<&str> = formatted
            .split(CAPTION_SEPARATOR)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if segments.len() >= 2 {
            if let Some(&last) = segments.last()
                && is_frame_marker_token(last)
            {
                let rest = segments[..segments.len() - 1].join(CAPTION_SEPARATOR);
                return (Some(last.to_string()), Some(rest));
            }
            if let Some(&first) = segments.first()
                && is_frame_marker_token(first)
            {
                let rest = segments[1..].join(CAPTION_SEPARATOR);
                return (Some(first.to_string()), Some(rest));
            }
            return (None, Some(segments.join(CAPTION_SEPARATOR)));
        }
        if is_frame_marker_token(&formatted) {
            (Some(formatted), None)
        } else {
            (None, Some(formatted))
        }
    }
}

#[cfg(test)]
mod tests;
