//! FFI bindings for QR code encoding/scanning, clickable Film Sim share URLs, visual Recipe QR
//! Cards, and fast batched Film Lab stock catalog mini-thumbnails.

pub use crate::capture::qr::{
    QrMatrix, QrPayloadKind, QrScanDetection, RecipeQrCardStyle, StockCatalogThumbnail,
};
use crate::{
    capture::{error::CaptureError, qr},
    constants::CANONICAL_WEB_STUDIO_URL,
    recipe::FilmRecipe,
};

/// Returns Filmic's canonical hosted Web Studio URL (`https://domenukk.github.io/filmic/app/`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn canonical_web_studio_url() -> String {
    CANONICAL_WEB_STUDIO_URL.to_owned()
}

/// Builds the preferred clickable `https://` Film Sim share URL (using `web_base_url` when on Web
/// or [`CANONICAL_WEB_STUDIO_URL`] on native platforms).
///
/// # Errors
///
/// Returns an error string if serialization fails.
#[flutter_rust_bridge::frb(sync)]
pub fn preferred_recipe_share_url(
    recipe: FilmRecipe,
    web_base_url: Option<String>,
) -> Result<String, String> {
    qr::preferred_recipe_share_url(&recipe, web_base_url.as_deref())
}

/// Encodes `payload` into a deterministic boolean QR module matrix for crisp UI or PNG rendering.
///
/// # Errors
///
/// Returns an error string when `payload` is empty or exceeds QR capacity.
#[flutter_rust_bridge::frb(sync)]
pub fn encode_qr_matrix(payload: String) -> Result<QrMatrix, String> {
    qr::encode_qr_matrix(&payload)
}

/// Scans an upright `RGB8` camera viewfinder buffer for QR codes and classifies the payload safely.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn scan_qr_from_rgb8(rgb_bytes: Vec<u8>, width: u32, height: u32) -> Option<QrScanDetection> {
    qr::scan_qr_from_rgb8(&rgb_bytes, width, height)
}

/// Decodes a BMP/JPEG/PNG/WebP/JXL image and scans it for QR codes (used for viewfinder preview
/// BMPs and shared Recipe Card screenshots).
///
/// # Errors
///
/// Returns [`CaptureError`] if `image_bytes` cannot be decoded.
#[flutter_rust_bridge::frb(sync)]
pub fn scan_qr_from_encoded_image(
    image_bytes: Vec<u8>,
) -> Result<Option<QrScanDetection>, CaptureError> {
    qr::scan_qr_from_encoded_image(&image_bytes)
}

/// Renders a shareable `1080×1350` PNG Film Sim Recipe Card with sample photo preview, SDF
/// typography, scannable QR code, and embedded Filmic XMP metadata.
///
/// # Errors
///
/// Returns [`CaptureError`] if QR encoding or PNG output fails.
#[flutter_rust_bridge::frb(sync)]
pub fn render_recipe_qr_card_png(
    recipe: FilmRecipe,
    sample_photo_bytes: Option<Vec<u8>>,
    share_url: String,
    style: RecipeQrCardStyle,
) -> Result<Vec<u8>, CaptureError> {
    qr::render_recipe_qr_card_png(&recipe, sample_photo_bytes.as_deref(), &share_url, style)
}

/// Grades a single source preview image across all 12 built-in film stocks plus `custom_recipes`
/// into compact BMP mini-thumbnails for the Film Lab `Stocks` grid.
///
/// # Errors
///
/// Returns [`CaptureError`] if `source_image_bytes` cannot be decoded.
#[flutter_rust_bridge::frb(sync)]
pub fn render_stock_catalog_thumbnails(
    source_image_bytes: Vec<u8>,
    custom_recipes: Vec<FilmRecipe>,
    max_edge_px: u32,
) -> Result<Vec<StockCatalogThumbnail>, CaptureError> {
    qr::render_stock_catalog_thumbnails(&source_image_bytes, &custom_recipes, max_edge_px)
}
