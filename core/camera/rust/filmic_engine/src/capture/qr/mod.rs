//! Pure-Rust QR code encoding, viewfinder/photo QR scanning, safe payload classification,
//! shareable visual Recipe QR Cards, and fast stock catalog mini-thumbnails.
//!
//! Uses battle-tested off-the-shelf pure-Rust crates (`qrcode` for Reed–Solomon QR encoding and
//! `rqrr` for perspective-invariant finder/alignment detection and decoding), keeping zero C
//! dependencies and 100% parity across Linux, Android, iOS, macOS, Windows, and WebAssembly.

pub mod card;
pub mod thumbnails;

#[cfg(test)]
mod tests;

use qrcode::{Color as QrModuleColor, EcLevel, QrCode};
use rqrr::PreparedImage;
use serde::{Deserialize, Serialize};

pub use self::{
    card::{RecipeQrCardStyle, render_recipe_qr_card_png},
    thumbnails::{StockCatalogThumbnail, render_stock_catalog_thumbnails},
};
use crate::{
    api::decode_recipe_deep_link,
    capture::{
        error::{CaptureError, CaptureErrorKind},
        image_ops::decode_upright_rgb_from_encoded_bytes,
    },
    constants::{CANONICAL_WEB_STUDIO_URL, RGB_CHANNELS},
    presets::preset_for_stock,
    recipe::{FilmRecipe, build_web_share_url, extract_recipe_link_query, sanitize_recipe},
    scopes::RECIPE_DEEP_LINK_PREFIX,
};

/// Maximum image long edge (`1024 px`) fed into `rqrr` during still/viewfinder QR scans so
/// 12–48 MP screenshots decode in `< 15 ms` without sacrificing quiet-zone module sharpness.
const MAX_QR_SCAN_LONG_EDGE_PX: u32 = 1024;
/// Minimum RGB frame dimension (`16 px`) that can physically contain a Version-1 (`21×21`) QR.
const MIN_QR_SCAN_DIM_PX: u32 = 16;
/// Maximum byte length (`4 KiB`) accepted for QR encoding.
const MAX_QR_ENCODE_BYTES: usize = 4096;
/// Maximum byte length (`8 KiB`) accepted from a decoded QR payload.
const MAX_QR_DECODE_BYTES: usize = 8192;
/// Maximum display label character count before appending an ellipsis (`42` chars).
const MAX_DISPLAY_LABEL_CHARS: usize = 42;
/// Integer Rec.709 red weight scaled by `256` (`0.2126 * 256 ≈ 54`).
const LUMA_WEIGHT_R_Q8: u32 = 54;
/// Integer Rec.709 green weight scaled by `256` (`0.7152 * 256 ≈ 183`).
const LUMA_WEIGHT_G_Q8: u32 = 183;
/// Integer Rec.709 blue weight scaled by `256` (`0.0722 * 256 ≈ 19`, sum = `256`).
const LUMA_WEIGHT_B_Q8: u32 = 19;
/// Bit shift (`8`) corresponding to `Q8` fixed-point luma weights.
const LUMA_Q8_SHIFT: u32 = 8;
/// Rounding half-step (`128`) for `Q8` fixed-point luma conversion.
const LUMA_Q8_HALF: u32 = 128;

const SCHEME_FILMIC_PREFIX: &str = "filmic://recipe?";
const SCHEME_HTTPS: &str = "https://";
const SCHEME_HTTP: &str = "http://";
const SCHEME_MAILTO: &str = "mailto:";
const SCHEME_TEL: &str = "tel:";
const SUBTITLE_OPEN_LINK: &str = "Open Link";
const SUBTITLE_SEND_EMAIL: &str = "Send Email";
const SUBTITLE_CALL: &str = "Call";
const SUBTITLE_COPY_TEXT: &str = "Copy Text";
const FILM_SIM_SUBTITLE_PREFIX: &str = "Film Sim";

/// Semantic classification of a decoded QR code payload.
///
/// Only strictly safe URI schemes (`https`, `http`, `mailto`, `tel`) and validated Filmic recipes
/// are classified as actionable launch targets; dangerous schemes (`javascript:`, `file:`,
/// `intent:`, `data:`) always fall back to [`Self::PlainText`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum QrPayloadKind {
    /// A Filmic Film Simulation link (`filmic://recipe?...`, `https://.../?recipe=...`) or `.filmic` JSON.
    FilmicRecipe,
    /// A safe `http://` or `https://` web URL.
    WebUrl,
    /// A `mailto:` email address link.
    Mailto,
    /// A `tel:` phone number link.
    Tel,
    /// Any other text payload (safe to copy to clipboard, never auto-launched as a URI).
    PlainText,
}

/// Compact QR code boolean module grid without quiet zone (`width × width` row-major bytes: `1` = dark, `0` = light).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QrMatrix {
    /// Number of modules per side (e.g. `21`, `25`, `29`, ...).
    pub width: u32,
    /// Row-major `width * width` module flags (`1` = dark module, `0` = light module).
    pub modules: Vec<u8>,
}

/// Decoded QR code detection with safe classification, human-readable HUD labels, and normalized
/// bounding box `[min_x, min_y, max_x, max_y]` in `[0.0, 1.0]`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QrScanDetection {
    /// Raw UTF-8 payload string decoded from the QR symbol.
    pub payload: String,
    /// Strongly-typed safe classification governing viewfinder HUD behavior.
    pub kind: QrPayloadKind,
    /// Concise primary label rendered on the viewfinder pill (e.g. `"Golden 200 · Warm"` or `"example.com"`).
    pub display_label: String,
    /// Short secondary badge label (e.g. `"Film Sim · GD-200"` or `"Open Link"`).
    pub subtitle: String,
    /// Canonical sanitized [`FilmRecipe`] JSON when `kind == QrPayloadKind::FilmicRecipe`.
    pub recipe_json: Option<String>,
    /// Normalized axis-aligned bounding box `[min_x, min_y, max_x, max_y]` in `[0.0, 1.0]`.
    pub bounds_norm: [f32; 4],
}

/// Builds the preferred clickable `https://` Film Sim share URL anchored at `web_base_url`
/// (falling back to [`CANONICAL_WEB_STUDIO_URL`] on native platforms).
///
/// # Errors
///
/// Returns a descriptive error string if URL encoding or sparse-delta JSON serialization fails.
pub fn preferred_recipe_share_url(
    recipe: &FilmRecipe,
    web_base_url: Option<&str>,
) -> Result<String, String> {
    let base = web_base_url
        .map(str::trim)
        .filter(|s| s.starts_with(SCHEME_HTTPS) || s.starts_with(SCHEME_HTTP))
        .unwrap_or(CANONICAL_WEB_STUDIO_URL);
    build_web_share_url(base, recipe)
}

/// Encodes `payload` into a deterministic [`QrMatrix`] (Error Correction Level `M`, falling back
/// to `L` for longer payloads).
///
/// # Errors
///
/// Returns an error string when `payload` is empty, exceeds `MAX_QR_ENCODE_BYTES`, or exceeds
/// maximum QR capacity.
pub fn encode_qr_matrix(payload: &str) -> Result<QrMatrix, String> {
    let trimmed = payload.trim();
    if trimmed.is_empty() {
        return Err("QR payload must not be empty".to_owned());
    }
    if trimmed.len() > MAX_QR_ENCODE_BYTES {
        return Err(format!(
            "QR payload exceeds maximum length ({} > {MAX_QR_ENCODE_BYTES} bytes)",
            trimmed.len()
        ));
    }
    let code = QrCode::with_error_correction_level(trimmed.as_bytes(), EcLevel::M)
        .or_else(|_| QrCode::with_error_correction_level(trimmed.as_bytes(), EcLevel::L))
        .map_err(|err| format!("QR encode failed: {err}"))?;
    let width =
        u32::try_from(code.width()).map_err(|err| format!("QR width exceeds u32 range: {err}"))?;
    let modules = code
        .into_colors()
        .into_iter()
        .map(|c| u8::from(c == QrModuleColor::Dark))
        .collect();
    Ok(QrMatrix { width, modules })
}

fn truncate_display_label(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let trimmed = cleaned.trim();
    let char_count = trimmed.chars().count();
    if char_count <= MAX_DISPLAY_LABEL_CHARS {
        return trimmed.to_owned();
    }
    let prefix: String = trimmed
        .chars()
        .take(MAX_DISPLAY_LABEL_CHARS.saturating_sub(1))
        .collect();
    format!("{prefix}…")
}

fn format_web_url_label(url: &str) -> String {
    let without_scheme = url
        .strip_prefix(SCHEME_HTTPS)
        .or_else(|| url.strip_prefix(SCHEME_HTTP))
        .unwrap_or(url);
    let trimmed = without_scheme.trim_end_matches('/');
    truncate_display_label(trimmed)
}

fn is_safe_http_url(candidate: &str) -> bool {
    let lower = candidate.to_ascii_lowercase();
    let rest = if let Some(s) = lower.strip_prefix(SCHEME_HTTPS) {
        s
    } else if let Some(s) = lower.strip_prefix(SCHEME_HTTP) {
        s
    } else {
        return false;
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .split('@')
        .next_back()
        .unwrap_or("");
    let host_no_port = host.split(':').next().unwrap_or("");
    !host_no_port.is_empty()
        && !candidate.chars().any(char::is_whitespace)
        && host_no_port
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
}

fn is_safe_mailto_url(candidate: &str) -> bool {
    let lower = candidate.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix(SCHEME_MAILTO) else {
        return false;
    };
    let addr = rest.split('?').next().unwrap_or("").trim();
    let Some((local, domain)) = addr.split_once('@') else {
        return false;
    };
    !local.is_empty() && domain.contains('.') && !candidate.chars().any(char::is_whitespace)
}

fn is_safe_tel_url(candidate: &str) -> bool {
    let lower = candidate.to_ascii_lowercase();
    let Some(rest) = lower.strip_prefix(SCHEME_TEL) else {
        return false;
    };
    let digits_only = rest.trim();
    !digits_only.is_empty()
        && digits_only.chars().any(|c| c.is_ascii_digit())
        && digits_only
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '+' | '-' | '(' | ')' | '.'))
}

fn try_decode_filmic_recipe_payload(payload: &str) -> Option<FilmRecipe> {
    if extract_recipe_link_query(payload, SCHEME_FILMIC_PREFIX).is_some()
        || extract_recipe_link_query(payload, RECIPE_DEEP_LINK_PREFIX).is_some()
    {
        return match decode_recipe_deep_link(payload.to_owned()) {
            Ok(recipe) => Some(recipe),
            Err(err) => {
                log::debug!("QR deep-link recipe decode skipped: {err}");
                None
            }
        };
    }
    if payload.starts_with('{') && payload.ends_with('}') {
        return match FilmRecipe::from_json(payload) {
            Ok(recipe) => Some(sanitize_recipe(recipe)),
            Err(err) => {
                log::debug!("QR JSON payload is not a Filmic recipe: {err}");
                None
            }
        };
    }
    None
}

/// Classifies a decoded QR string into a safe [`QrScanDetection`] with HUD labels.
#[must_use]
pub fn classify_qr_payload(raw_payload: &str, bounds_norm: [f32; 4]) -> QrScanDetection {
    let trimmed = raw_payload.trim();
    if let Some(recipe) = try_decode_filmic_recipe_payload(trimmed) {
        let stock_meta = recipe.film_stock.map(preset_for_stock);
        let name = if recipe.name.trim().is_empty() {
            stock_meta
                .as_ref()
                .map_or_else(|| FILM_SIM_SUBTITLE_PREFIX.to_owned(), |p| p.name.clone())
        } else {
            recipe.name.trim().to_owned()
        };
        let subtitle = match stock_meta {
            Some(preset) => format!("{FILM_SIM_SUBTITLE_PREFIX} · {}", preset.code),
            None => FILM_SIM_SUBTITLE_PREFIX.to_owned(),
        };
        let recipe_json = match recipe.to_json() {
            Ok(json) => Some(json),
            Err(err) => {
                log::warn!("QR recipe serialization failed: {err}");
                None
            }
        };
        return QrScanDetection {
            payload: trimmed.to_owned(),
            kind: QrPayloadKind::FilmicRecipe,
            display_label: truncate_display_label(&name),
            subtitle,
            recipe_json,
            bounds_norm,
        };
    }

    if is_safe_http_url(trimmed) {
        return QrScanDetection {
            payload: trimmed.to_owned(),
            kind: QrPayloadKind::WebUrl,
            display_label: format_web_url_label(trimmed),
            subtitle: SUBTITLE_OPEN_LINK.to_owned(),
            recipe_json: None,
            bounds_norm,
        };
    }

    if is_safe_mailto_url(trimmed) {
        let email = trimmed
            .get(SCHEME_MAILTO.len()..)
            .unwrap_or(trimmed)
            .split('?')
            .next()
            .unwrap_or(trimmed);
        return QrScanDetection {
            payload: trimmed.to_owned(),
            kind: QrPayloadKind::Mailto,
            display_label: truncate_display_label(email),
            subtitle: SUBTITLE_SEND_EMAIL.to_owned(),
            recipe_json: None,
            bounds_norm,
        };
    }

    if is_safe_tel_url(trimmed) {
        let phone = trimmed.get(SCHEME_TEL.len()..).unwrap_or(trimmed);
        return QrScanDetection {
            payload: trimmed.to_owned(),
            kind: QrPayloadKind::Tel,
            display_label: truncate_display_label(phone),
            subtitle: SUBTITLE_CALL.to_owned(),
            recipe_json: None,
            bounds_norm,
        };
    }

    QrScanDetection {
        payload: trimmed.to_owned(),
        kind: QrPayloadKind::PlainText,
        display_label: truncate_display_label(trimmed),
        subtitle: SUBTITLE_COPY_TEXT.to_owned(),
        recipe_json: None,
        bounds_norm,
    }
}

struct GrayscaleScanGrid {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
}

fn build_grayscale_scan_grid(rgb: &[u8], width: u32, height: u32) -> Option<GrayscaleScanGrid> {
    if width < MIN_QR_SCAN_DIM_PX || height < MIN_QR_SCAN_DIM_PX {
        return None;
    }
    let expected = (width as usize)
        .checked_mul(height as usize)?
        .checked_mul(RGB_CHANNELS)?;
    if rgb.len() < expected {
        return None;
    }
    let long_edge = width.max(height);
    let step = long_edge.div_ceil(MAX_QR_SCAN_LONG_EDGE_PX).max(1) as usize;
    let src_w = width as usize;
    let src_h = height as usize;
    let dst_w = src_w.div_ceil(step);
    let dst_h = src_h.div_ceil(step);
    let mut luma = Vec::with_capacity(dst_w.checked_mul(dst_h)?);
    for dy in 0..dst_h {
        let sy = (dy * step).min(src_h - 1);
        let row_base = sy * src_w * RGB_CHANNELS;
        for dx in 0..dst_w {
            let sx = (dx * step).min(src_w - 1);
            let idx = row_base + sx * RGB_CHANNELS;
            let luma_q8 = u32::from(rgb[idx]) * LUMA_WEIGHT_R_Q8
                + u32::from(rgb[idx + 1]) * LUMA_WEIGHT_G_Q8
                + u32::from(rgb[idx + 2]) * LUMA_WEIGHT_B_Q8
                + LUMA_Q8_HALF;
            let luma_byte =
                u8::try_from((luma_q8 >> LUMA_Q8_SHIFT).min(u32::from(u8::MAX))).unwrap_or(255);
            luma.push(luma_byte);
        }
    }
    Some(GrayscaleScanGrid {
        width: dst_w,
        height: dst_h,
        pixels: luma,
    })
}

// SAFETY-OF-CAST: Grid dimensions are capped at <= 1024 px, fitting losslessly in f32.
#[expect(
    clippy::cast_precision_loss,
    reason = "QR scan grid dimensions are capped at <= 1024 px and fit losslessly in f32"
)]
fn normalized_bounds_from_grid_points(
    points: [rqrr::Point; 4],
    grid_w: usize,
    grid_h: usize,
) -> [f32; 4] {
    let inv_w = 1.0 / (grid_w.max(1) as f32);
    let inv_h = 1.0 / (grid_h.max(1) as f32);
    let mut min_x = 1.0_f32;
    let mut min_y = 1.0_f32;
    let mut max_x = 0.0_f32;
    let mut max_y = 0.0_f32;
    for pt in points {
        let nx = (pt.x as f32 * inv_w).clamp(0.0, 1.0);
        let ny = (pt.y as f32 * inv_h).clamp(0.0, 1.0);
        min_x = min_x.min(nx);
        min_y = min_y.min(ny);
        max_x = max_x.max(nx);
        max_y = max_y.max(ny);
    }
    [min_x, min_y, max_x, max_y]
}

fn scan_prepared_grid(grid: &GrayscaleScanGrid, invert: bool) -> Option<QrScanDetection> {
    let mut img = PreparedImage::prepare_from_greyscale(grid.width, grid.height, |x, y| {
        let val = grid.pixels[y * grid.width + x];
        if invert { u8::MAX - val } else { val }
    });
    let grids = img.detect_grids();
    let mut best_non_filmic: Option<QrScanDetection> = None;
    for candidate in grids {
        let bounds_norm =
            normalized_bounds_from_grid_points(candidate.bounds, grid.width, grid.height);
        let decoded = match candidate.decode() {
            Ok((_meta, content)) => content,
            Err(err) => {
                log::trace!("rqrr candidate decode skipped: {err}");
                continue;
            }
        };
        if decoded.trim().is_empty() || decoded.len() > MAX_QR_DECODE_BYTES {
            continue;
        }
        let detection = classify_qr_payload(&decoded, bounds_norm);
        if detection.kind == QrPayloadKind::FilmicRecipe {
            return Some(detection);
        }
        if best_non_filmic.is_none() {
            best_non_filmic = Some(detection);
        }
    }
    best_non_filmic
}

fn rotate_norm_point_cw(nx: f32, ny: f32, rotation_degrees: i32) -> (f32, f32) {
    match rotation_degrees.rem_euclid(360) {
        90 => (1.0 - ny, nx),
        180 => (1.0 - nx, 1.0 - ny),
        270 => (ny, 1.0 - nx),
        _ => (nx, ny),
    }
}

fn transform_norm_bounds_cw(bounds: [f32; 4], rotation_degrees: i32) -> [f32; 4] {
    if rotation_degrees.rem_euclid(360) == 0 {
        return bounds;
    }
    let corners = [
        (bounds[0], bounds[1]),
        (bounds[2], bounds[1]),
        (bounds[2], bounds[3]),
        (bounds[0], bounds[3]),
    ];
    let mut min_x = 1.0_f32;
    let mut min_y = 1.0_f32;
    let mut max_x = 0.0_f32;
    let mut max_y = 0.0_f32;
    for (cx, cy) in corners {
        let (rx, ry) = rotate_norm_point_cw(cx, cy, rotation_degrees);
        let clamped_x = rx.clamp(0.0, 1.0);
        let clamped_y = ry.clamp(0.0, 1.0);
        min_x = min_x.min(clamped_x);
        min_y = min_y.min(clamped_y);
        max_x = max_x.max(clamped_x);
        max_y = max_y.max(clamped_y);
    }
    [min_x, min_y, max_x, max_y]
}

// SAFETY-OF-CAST: Clamped ROI width/height fit cleanly in usize within [MIN_QR_SCAN_DIM_PX, src_dim].
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped crop ROI pixel dimensions are bounded inside [16, src_dim]"
)]
fn build_grayscale_scan_grid_from_y_plane(
    y_plane: &[u8],
    width: u32,
    height: u32,
    row_stride: usize,
    pixel_stride: usize,
    crop_factor: f32,
) -> Option<GrayscaleScanGrid> {
    if width < MIN_QR_SCAN_DIM_PX || height < MIN_QR_SCAN_DIM_PX || y_plane.is_empty() {
        return None;
    }
    let src_w = width as usize;
    let src_h = height as usize;
    let safe_pixel_stride = pixel_stride.max(1);
    let min_row_bytes = (src_w - 1).checked_mul(safe_pixel_stride)?.checked_add(1)?;
    if row_stride < min_row_bytes {
        return None;
    }
    let required_bytes = (src_h - 1)
        .checked_mul(row_stride)?
        .checked_add(min_row_bytes)?;
    if y_plane.len() < required_bytes {
        return None;
    }
    let safe_crop = if crop_factor.is_finite() && crop_factor > 1.0 {
        crop_factor
    } else {
        1.0
    };
    let min_dim = MIN_QR_SCAN_DIM_PX as usize;
    let roi_w = ((src_w as f32) / safe_crop)
        .round()
        .clamp(min_dim as f32, src_w as f32) as usize;
    let roi_h = ((src_h as f32) / safe_crop)
        .round()
        .clamp(min_dim as f32, src_h as f32) as usize;
    let roi_left = (src_w - roi_w) / 2;
    let roi_top = (src_h - roi_h) / 2;

    let long_edge = u32::try_from(roi_w.max(roi_h)).ok()?;
    let step = long_edge.div_ceil(MAX_QR_SCAN_LONG_EDGE_PX).max(1) as usize;
    let dst_w = roi_w.div_ceil(step);
    let dst_h = roi_h.div_ceil(step);
    let mut luma = Vec::with_capacity(dst_w.checked_mul(dst_h)?);
    for dy in 0..dst_h {
        let sy = roi_top + (dy * step).min(roi_h - 1);
        let row_base = sy * row_stride;
        for dx in 0..dst_w {
            let sx = roi_left + (dx * step).min(roi_w - 1);
            luma.push(y_plane[row_base + sx * safe_pixel_stride]);
        }
    }
    Some(GrayscaleScanGrid {
        width: dst_w,
        height: dst_h,
        pixels: luma,
    })
}

/// Detects and decodes the highest-priority QR code directly from a Camera2 / NV12 / YUV `Y`-plane
/// (skipping YUV→RGB conversion entirely), optionally honoring `crop_factor` digital zoom and
/// rotating `bounds_norm` clockwise by `rotation_degrees` (`0`, `90`, `180`, `270`) into upright
/// unmirrored viewfinder coordinates.
#[must_use]
pub fn scan_qr_from_y_plane(
    y_plane: &[u8],
    width: u32,
    height: u32,
    row_stride: usize,
    pixel_stride: usize,
    rotation_degrees: i32,
    crop_factor: f32,
) -> Option<QrScanDetection> {
    let grid = build_grayscale_scan_grid_from_y_plane(
        y_plane,
        width,
        height,
        row_stride,
        pixel_stride,
        crop_factor,
    )?;
    let mut detection =
        scan_prepared_grid(&grid, false).or_else(|| scan_prepared_grid(&grid, true))?;
    detection.bounds_norm = transform_norm_bounds_cw(detection.bounds_norm, rotation_degrees);
    Some(detection)
}

/// Detects and decodes the highest-priority QR code in an upright `RGB8` image buffer
/// (prioritizing Filmic recipe links over generic URLs or text, with automatic inverted-polarity retry).
#[must_use]
pub fn scan_qr_from_rgb8(rgb: &[u8], width: u32, height: u32) -> Option<QrScanDetection> {
    let grid = build_grayscale_scan_grid(rgb, width, height)?;
    scan_prepared_grid(&grid, false).or_else(|| scan_prepared_grid(&grid, true))
}

/// Decodes an encoded image (`PNG`, `JPEG`, `WebP`, `BMP`, `JPEG XL`) and scans it for QR codes.
///
/// # Errors
///
/// Returns [`CaptureError`] if `image_bytes` cannot be decoded as a supported image format.
pub fn scan_qr_from_encoded_image(
    image_bytes: &[u8],
) -> Result<Option<QrScanDetection>, CaptureError> {
    if image_bytes.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "QR scan image bytes are empty",
        ));
    }
    let decoded = decode_upright_rgb_from_encoded_bytes(image_bytes)?;
    Ok(scan_qr_from_rgb8(
        &decoded.pixels,
        decoded.width,
        decoded.height,
    ))
}
