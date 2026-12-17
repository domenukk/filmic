//! Fast batched mini-thumbnail generator for the Film Lab `Stocks` catalog and saved custom
//! Film Sims, reusing the single-pass `17³` CPU scope LUT fast path (`< 0.5 ms` per stock).

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        image_ops::decode_upright_rgb_from_encoded_bytes,
    },
    constants::RGB_CHANNELS,
    pipeline::{RgbBuffer, grading::grade_rgb_cpu_only_into},
    presets::{FilmStockId, all_film_stock_presets},
    recipe::{FilmRecipe, sanitize_recipe},
    scopes::encode_rgb_to_bmp,
};

/// Minimum allowed thumbnail long edge (`32 px`).
const MIN_THUMB_LONG_EDGE_PX: u32 = 32;
/// Maximum allowed thumbnail long edge (`160 px`) so the entire 12+ stock strip renders in `< 8 ms`.
const MAX_THUMB_LONG_EDGE_PX: u32 = 160;
/// Default thumbnail long edge (`112 px`) when the caller passes `0`.
const DEFAULT_THUMB_LONG_EDGE_PX: u32 = 112;
/// Maximum number of custom saved recipes included in a single catalog thumbnail batch.
const MAX_CUSTOM_THUMBNAILS_PER_BATCH: usize = 32;

/// One rendered stock or custom Film Sim mini-thumbnail returned to the Film Lab `Stocks` catalog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockCatalogThumbnail {
    /// Built-in [`FilmStockId`] when this thumbnail represents a built-in stock (`None` for custom).
    pub stock_id: Option<FilmStockId>,
    /// Stable lookup key (`stock.slug` for built-ins, or custom recipe name for saved Film Sims).
    pub key: String,
    /// Uncompressed 24-bit BMP bytes ready for zero-decode `Image.memory` display.
    pub bmp_bytes: Vec<u8>,
}

// SAFETY-OF-CAST: Clamped box-downscale indices fit within [0, src_w - 1] × [0, src_h - 1].
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped positive dimensions and RGB averages fit in u32/usize/u8"
)]
fn downscale_rgb_box(src: &RgbBuffer, max_edge_px: u32) -> RgbBuffer {
    let long_edge = src.width.max(src.height);
    if long_edge <= max_edge_px || src.width == 0 || src.height == 0 {
        return src.clone();
    }
    let scale = (max_edge_px as f32) / (long_edge as f32);
    let dst_w = ((src.width as f32) * scale).round().max(1.0) as u32;
    let dst_h = ((src.height as f32) * scale).round().max(1.0) as u32;
    let mut dst = vec![0u8; (dst_w as usize) * (dst_h as usize) * RGB_CHANNELS];
    let sw = src.width as usize;
    let sh = src.height as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    for dy in 0..dh {
        let sy0 = (dy * sh) / dh;
        let sy1 = (((dy + 1) * sh) / dh).max(sy0 + 1).min(sh);
        for dx in 0..dw {
            let sx0 = (dx * sw) / dw;
            let sx1 = (((dx + 1) * sw) / dw).max(sx0 + 1).min(sw);
            let mut sum_r = 0u64;
            let mut sum_g = 0u64;
            let mut sum_b = 0u64;
            let mut count = 0u64;
            for sy in sy0..sy1 {
                let row = sy * sw * RGB_CHANNELS;
                for sx in sx0..sx1 {
                    let idx = row + sx * RGB_CHANNELS;
                    sum_r += u64::from(src.pixels[idx]);
                    sum_g += u64::from(src.pixels[idx + 1]);
                    sum_b += u64::from(src.pixels[idx + 2]);
                    count += 1;
                }
            }
            let d_idx = (dy * dw + dx) * RGB_CHANNELS;
            if count > 0 {
                let half = count / 2;
                dst[d_idx] = ((sum_r + half) / count) as u8;
                dst[d_idx + 1] = ((sum_g + half) / count) as u8;
                dst[d_idx + 2] = ((sum_b + half) / count) as u8;
            }
        }
    }
    RgbBuffer {
        width: dst_w,
        height: dst_h,
        pixels: dst,
    }
}

/// Decodes and downscales `source_image_bytes` once, then grades all 12 built-in film stocks plus
/// up to `MAX_CUSTOM_THUMBNAILS_PER_BATCH` custom saved recipes into compact BMP thumbnails.
///
/// # Errors
///
/// Returns [`CaptureError`] if `source_image_bytes` is empty or cannot be decoded as an image.
pub fn render_stock_catalog_thumbnails(
    source_image_bytes: &[u8],
    custom_recipes: &[FilmRecipe],
    max_edge_px: u32,
) -> Result<Vec<StockCatalogThumbnail>, CaptureError> {
    if source_image_bytes.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "Stock thumbnail source image bytes are empty",
        ));
    }
    let clamped_edge = if max_edge_px == 0 {
        DEFAULT_THUMB_LONG_EDGE_PX
    } else {
        max_edge_px.clamp(MIN_THUMB_LONG_EDGE_PX, MAX_THUMB_LONG_EDGE_PX)
    };
    let decoded = decode_upright_rgb_from_encoded_bytes(source_image_bytes)?;
    let small = downscale_rgb_box(&decoded, clamped_edge);
    let mut graded_rgb = vec![0u8; small.pixels.len()];

    let presets = all_film_stock_presets();
    let mut seen_keys: HashSet<String> = HashSet::with_capacity(
        presets.len() + custom_recipes.len().min(MAX_CUSTOM_THUMBNAILS_PER_BATCH),
    );
    let mut out = Vec::with_capacity(
        presets.len() + custom_recipes.len().min(MAX_CUSTOM_THUMBNAILS_PER_BATCH),
    );

    for preset in presets {
        let thumb_recipe = sanitize_recipe(preset.recipe).for_live_scope_thumbnail();
        drop(grade_rgb_cpu_only_into(
            &small.pixels,
            &mut graded_rgb,
            (small.width, small.height),
            &thumb_recipe,
            None,
            Some(preset.id),
        ));
        seen_keys.insert(preset.slug.clone());
        out.push(StockCatalogThumbnail {
            stock_id: Some(preset.id),
            key: preset.slug,
            bmp_bytes: encode_rgb_to_bmp(&graded_rgb, small.width, small.height),
        });
    }

    let mut custom_emitted = 0usize;
    for custom in custom_recipes {
        if custom_emitted >= MAX_CUSTOM_THUMBNAILS_PER_BATCH {
            break;
        }
        let trimmed_name = custom.name.trim();
        if trimmed_name.is_empty() || !seen_keys.insert(trimmed_name.to_owned()) {
            continue;
        }
        let clean = sanitize_recipe(custom.clone()).for_live_scope_thumbnail();
        drop(grade_rgb_cpu_only_into(
            &small.pixels,
            &mut graded_rgb,
            (small.width, small.height),
            &clean,
            None,
            clean.film_stock,
        ));
        out.push(StockCatalogThumbnail {
            stock_id: None,
            key: trimmed_name.to_owned(),
            bmp_bytes: encode_rgb_to_bmp(&graded_rgb, small.width, small.height),
        });
        custom_emitted += 1;
    }

    Ok(out)
}
