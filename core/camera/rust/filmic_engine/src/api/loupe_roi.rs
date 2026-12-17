//! True 1:1 full-resolution Region-of-Interest (ROI) loupe crop renderers for encoded photos
//! (`JPEG`, `PNG`, `WebP`, `JPEG XL`, `TIFF`, `BMP`) and RAW/DNG negatives.
//!
//! Avoids developing pixels outside the inspected loupe window by cropping the DNG negative to a
//! halo-padded sensor rectangle before demosaicing and grading while threading full-frame
//! `TileContext` so grain scale/phase, halation, and radial vignette/distortion match full-frame
//! export 1:1.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8
//! exports module-level `const` items in `src/api/**` as broken getters).

#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde::{Deserialize, Serialize};

use super::sanitize_recipe;
use crate::{
    capture::{
        develop::{
            DecodedLoupeDngPayload, LoupeTileContext, decode_loupe_dng_payload,
            develop_loupe_dng_payload_roi,
        },
        image_ops::decode_upright_rgb_from_encoded_bytes,
        transform::{PixelRect, PixelSize},
    },
    constants::{
        LOUPE_MAX_OUTPUT_EDGE_PX, LOUPE_MIN_GRADING_HALO_PX, RGB_CHANNELS,
        TOTAL_PIPELINE_HALO_RADIUS,
    },
    optics::required_spatial_halo_px,
    pipeline::RgbBuffer,
    presets::FilmStockId,
    recipe::FilmRecipe,
};

const fn max_loupe_output_edge_px() -> u32 {
    LOUPE_MAX_OUTPUT_EDGE_PX
}

const fn min_loupe_grading_halo_px() -> u32 {
    LOUPE_MIN_GRADING_HALO_PX
}

const fn loupe_grading_halo_px() -> u32 {
    if TOTAL_PIPELINE_HALO_RADIUS > min_loupe_grading_halo_px() {
        TOTAL_PIPELINE_HALO_RADIUS
    } else {
        min_loupe_grading_halo_px()
    }
}

/// 1:1 native-resolution ROI loupe crop result encoded as a 24-bit BMP.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoupeRoiCropResult {
    /// Width of the extracted 1:1 ROI window in pixels (`<= out_width`, `<= full_width`).
    pub width: u32,
    /// Height of the extracted 1:1 ROI window in pixels (`<= out_height`, `<= full_height`).
    pub height: u32,
    /// Full upright width of the source photo or DNG negative in pixels.
    pub full_width: u32,
    /// Full upright height of the source photo or DNG negative in pixels.
    pub full_height: u32,
    /// Uncompressed 24-bit top-down BMP bytes for instant zero-decode UI display.
    pub bmp_bytes: Vec<u8>,
}

struct CachedDecodedLoupeSource {
    byte_len: usize,
    hash: [u8; blake3::OUT_LEN],
    buffer: Arc<RgbBuffer>,
}

static LOUPE_ENCODED_SOURCE_CACHE: OnceLock<Mutex<Option<CachedDecodedLoupeSource>>> =
    OnceLock::new();

#[cfg(test)]
static LOUPE_DNG_DECODE_COUNT: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
pub(crate) static LOUPE_DNG_TEST_LOCK: Mutex<()> = Mutex::new(());

fn decode_or_reuse_upright_rgb_for_loupe(encoded_bytes: &[u8]) -> Result<Arc<RgbBuffer>, String> {
    if encoded_bytes.is_empty() {
        return Err("Encoded image buffer cannot be empty".to_string());
    }
    let hash = *blake3::hash(encoded_bytes).as_bytes();
    let cache = LOUPE_ENCODED_SOURCE_CACHE.get_or_init(|| Mutex::new(None));
    {
        let guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(cached) = guard.as_ref()
            && cached.byte_len == encoded_bytes.len()
            && cached.hash == hash
        {
            return Ok(Arc::clone(&cached.buffer));
        }
    }
    let decoded = Arc::new(
        decode_upright_rgb_from_encoded_bytes(encoded_bytes).map_err(|err| err.to_string())?,
    );
    let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
    *guard = Some(CachedDecodedLoupeSource {
        byte_len: encoded_bytes.len(),
        hash,
        buffer: Arc::clone(&decoded),
    });
    Ok(decoded)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "clamped normalized coordinate times u32 dimension fits cleanly in i64"
)]
fn compute_clamped_roi_rect(
    full_size: PixelSize,
    norm_x: f32,
    norm_y: f32,
    out_width: u32,
    out_height: u32,
) -> Result<PixelRect, String> {
    if full_size.is_empty() {
        return Err("Source image has zero width or height".to_string());
    }
    if out_width == 0 || out_height == 0 {
        return Err("Loupe output width and height must be positive".to_string());
    }
    let crop_w = out_width
        .min(max_loupe_output_edge_px())
        .min(full_size.width);
    let crop_h = out_height
        .min(max_loupe_output_edge_px())
        .min(full_size.height);
    let norm = |c: f32| {
        if c.is_finite() {
            f64::from(c.clamp(0.0, 1.0))
        } else {
            0.5
        }
    };
    let center_x = (norm(norm_x) * f64::from(full_size.width)).round() as i64;
    let center_y = (norm(norm_y) * f64::from(full_size.height)).round() as i64;
    let max_x = i64::from(full_size.width.saturating_sub(crop_w));
    let max_y = i64::from(full_size.height.saturating_sub(crop_h));
    Ok(PixelRect {
        x: u32::try_from((center_x - i64::from(crop_w) / 2).clamp(0, max_x)).unwrap_or(0),
        y: u32::try_from((center_y - i64::from(crop_h) / 2).clamp(0, max_y)).unwrap_or(0),
        width: crop_w,
        height: crop_h,
    })
}

fn expand_rect_with_halo(roi: PixelRect, bounds: PixelSize, halo: u32) -> PixelRect {
    let x0 = roi.x.saturating_sub(halo) & !1;
    let y0 = roi.y.saturating_sub(halo) & !1;
    let x1 = roi
        .x
        .saturating_add(roi.width)
        .saturating_add(halo)
        .min(bounds.width);
    let y1 = roi
        .y
        .saturating_add(roi.height)
        .saturating_add(halo)
        .min(bounds.height);
    PixelRect {
        x: x0,
        y: y0,
        width: x1.saturating_sub(x0).max(1),
        height: y1.saturating_sub(y0).max(1),
    }
}

fn extract_rgb8_subrect(
    pixels: &[u8],
    full_size: PixelSize,
    rect: PixelRect,
) -> Result<Vec<u8>, String> {
    let full_row_bytes = (full_size.width as usize)
        .checked_mul(RGB_CHANNELS)
        .ok_or_else(|| "Source row stride overflow".to_string())?;
    let expected_len = full_row_bytes
        .checked_mul(full_size.height as usize)
        .ok_or_else(|| "Source RGB buffer size overflow".to_string())?;
    if pixels.len() < expected_len {
        return Err(format!(
            "Source RGB buffer too short: got {}, expected {expected_len}",
            pixels.len()
        ));
    }
    if !rect.fits_within(full_size) {
        return Err(format!("ROI {rect:?} does not fit inside {full_size:?}"));
    }
    let crop_row_bytes = (rect.width as usize)
        .checked_mul(RGB_CHANNELS)
        .ok_or_else(|| "ROI row stride overflow".to_string())?;
    let mut out = Vec::with_capacity(crop_row_bytes.saturating_mul(rect.height as usize));
    let x_byte = (rect.x as usize).saturating_mul(RGB_CHANNELS);
    for row in 0..(rect.height as usize) {
        let src_start = ((rect.y as usize) + row) * full_row_bytes + x_byte;
        out.extend_from_slice(&pixels[src_start..src_start + crop_row_bytes]);
    }
    Ok(out)
}

fn package_roi_crop_bmp(
    pixels: &[u8],
    buf_size: PixelSize,
    inner_rect: PixelRect,
    full_size: PixelSize,
) -> Result<LoupeRoiCropResult, String> {
    let roi_rgb = extract_rgb8_subrect(pixels, buf_size, inner_rect)?;
    let bmp_bytes = img_codecs::encode_rgb8_to_bmp(&roi_rgb, inner_rect.width, inner_rect.height)
        .map_err(|err| err.to_string())?;
    Ok(LoupeRoiCropResult {
        width: inner_rect.width,
        height: inner_rect.height,
        full_width: full_size.width,
        full_height: full_size.height,
        bmp_bytes,
    })
}

/// Decodes an encoded photo (`JPEG`, `PNG`, `WebP`, `JPEG XL`, `TIFF`, or `BMP`), applies its
/// embedded EXIF orientation and color-profile transform to upright `sRGB`, extracts the exact
/// 1:1 native-pixel window centered at `(norm_x, norm_y)` clamped to frame bounds, and returns
/// 24-bit BMP bytes.
///
/// # Errors
///
/// Returns an error string if `encoded_bytes` is empty/corrupt or `out_width`/`out_height` is zero.
#[flutter_rust_bridge::frb(sync)]
pub fn render_encoded_photo_roi_crop_bmp(
    encoded_bytes: Vec<u8>,
    norm_x: f32,
    norm_y: f32,
    out_width: u32,
    out_height: u32,
) -> Result<LoupeRoiCropResult, String> {
    let upright = decode_or_reuse_upright_rgb_for_loupe(&encoded_bytes)?;
    let full_size = PixelSize {
        width: upright.width,
        height: upright.height,
    };
    let roi = compute_clamped_roi_rect(full_size, norm_x, norm_y, out_width, out_height)?;
    package_roi_crop_bmp(&upright.pixels, full_size, roi, full_size)
}

fn crop_developed_padded_roi(
    developed: &RgbBuffer,
    padded_display: PixelRect,
    display_roi: PixelRect,
    full_size: PixelSize,
) -> Result<LoupeRoiCropResult, String> {
    let buf_size = PixelSize {
        width: developed.width,
        height: developed.height,
    };
    let clamped_w = display_roi.width.min(buf_size.width);
    let clamped_h = display_roi.height.min(buf_size.height);
    let inner_x = display_roi
        .x
        .saturating_sub(padded_display.x)
        .min(buf_size.width.saturating_sub(clamped_w));
    let inner_y = display_roi
        .y
        .saturating_sub(padded_display.y)
        .min(buf_size.height.saturating_sub(clamped_h));
    let inner_rect = PixelRect {
        x: inner_x,
        y: inner_y,
        width: clamped_w,
        height: clamped_h,
    };
    package_roi_crop_bmp(&developed.pixels, buf_size, inner_rect, full_size)
}

/// Extracts and develops the exact 1:1 native-pixel ROI of a DNG negative centered at
/// `(norm_x, norm_y)` with `recipe` and optional `stock_id`, leveraging a halo-padded sensor crop
/// around the ROI so pixels outside the loupe are not demosaiced or graded.
///
/// # Errors
///
/// Returns an error string if `dng_bytes` is empty/malformed, `out_width`/`out_height` is zero,
/// or RAW development fails.
#[flutter_rust_bridge::frb(sync)]
pub fn render_dng_full_res_roi_crop_bmp(
    dng_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    norm_x: f32,
    norm_y: f32,
    out_width: u32,
    out_height: u32,
) -> Result<LoupeRoiCropResult, String> {
    struct CachedDecodedDngSource {
        byte_len: usize,
        hash: [u8; blake3::OUT_LEN],
        payload: DecodedLoupeDngPayload,
    }
    static LOUPE_DNG_SOURCE_CACHE: OnceLock<Mutex<Option<CachedDecodedDngSource>>> =
        OnceLock::new();

    if dng_bytes.is_empty() {
        return Err("DNG buffer cannot be empty".to_string());
    }
    if out_width == 0 || out_height == 0 {
        return Err("Loupe output width and height must be positive".to_string());
    }
    let mut grading_recipe = sanitize_recipe(recipe)
        .without_preview_overlays()
        .without_range_isolation_preview()
        .for_live_preview();
    if stock_id.is_some() {
        grading_recipe.film_stock = stock_id;
    }

    let hash = *blake3::hash(&dng_bytes).as_bytes();
    let cache = LOUPE_DNG_SOURCE_CACHE.get_or_init(|| Mutex::new(None));
    let cached_hit = {
        let guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
        guard
            .as_ref()
            .filter(|c| {
                c.byte_len == dng_bytes.len()
                    && c.hash == hash
                    && c.payload.matches_recipe(&grading_recipe)
            })
            .map(|c| c.payload.clone())
    };
    let payload = match cached_hit {
        Some(hit) => hit,
        None => {
            #[cfg(test)]
            LOUPE_DNG_DECODE_COUNT.fetch_add(1, Ordering::Relaxed);
            let fresh = decode_loupe_dng_payload(&dng_bytes, &grading_recipe)
                .map_err(|err| err.to_string())?;
            let mut guard = cache.lock().unwrap_or_else(PoisonError::into_inner);
            *guard = Some(CachedDecodedDngSource {
                byte_len: dng_bytes.len(),
                hash,
                payload: fresh.clone(),
            });
            fresh
        }
    };

    let (stored_size, orientation, is_bayer) = payload.geometry();
    let display_size = orientation.display_size(stored_size);
    let display_roi =
        compute_clamped_roi_rect(display_size, norm_x, norm_y, out_width, out_height)?;
    let halo = required_spatial_halo_px(
        display_size.width,
        display_size.height,
        &grading_recipe.for_rgb_input(),
    )
    .max(loupe_grading_halo_px());
    let padded_display = expand_rect_with_halo(display_roi, display_size, halo);
    let tile_ctx = LoupeTileContext::from_padded_display(
        display_size,
        orientation,
        display_roi,
        padded_display,
        &grading_recipe,
        is_bayer,
    );
    let developed =
        develop_loupe_dng_payload_roi(&payload, &dng_bytes, tile_ctx, &grading_recipe, stock_id)
            .map_err(|err| err.to_string())?;
    crop_developed_padded_roi(&developed, padded_display, display_roi, display_size)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::{
        api::export_synthetic_raw_dng,
        pipeline::{
            encode_jpeg,
            webp::{WebpMetadata, encode_webp_lossy},
        },
        scopes::SyntheticScenePreset,
    };

    const ENC_W: u32 = 32;
    const ENC_H: u32 = 24;
    const ENC_ROI: u32 = 8;
    const ENC_QUALITY: u8 = 100;
    const HI_CH: u8 = 240;
    const LO_CH: u8 = 20;
    const RED_MIN: u8 = 180;
    const OTHER_MAX: u8 = 80;
    const DNG_W: u32 = 128;
    const DNG_H: u32 = 96;
    const DNG_ROI_W: u32 = 32;
    const DNG_ROI_H: u32 = 24;
    const DNG_ISO: u32 = 200;
    const DNG_SHUTTER_S: f32 = 1.0 / 125.0;
    const DNG_FOCUS_M: f32 = 1.2;
    const BRIGHT_EV: f32 = 1.5;

    const LR_DNG_W: u32 = 64;
    const LR_DNG_H: u32 = 64;
    const LR_ROI_W: u32 = 32;
    const LR_ROI_H: u32 = 32;
    const LR_CHECKER_CELL_PX: u32 = 4;
    const LR_SAMPLE_DARK_U16: u16 = 14_000;
    const LR_SAMPLE_BRIGHT_U16: u16 = 44_000;
    const LR_GRADIENT_STEP_G_U32: u32 = 320;
    const LR_GRADIENT_STEP_B_U32: u32 = 240;
    const LR_CAPTURE_SHARP_FULL: f32 = 1.0;

    const DNG_PHOTOMETRIC_LINEAR_RAW: u16 = 34_892;
    const DNG_BITS_PER_SAMPLE_U16: u16 = 16;
    const DNG_WHITE_LEVEL_U16: u32 = 65_535;
    const RATIONAL_SCALE_DENOM: u32 = 10_000;
    const SRATIONAL_SCALE_DENOM: i32 = 10_000;
    const ILLUM_STD_A_CODE: u16 = 17;
    const ILLUM_D65_CODE: u16 = 21;
    const TIFF_MAGIC_LE: u16 = 42;
    const TIFF_HEADER_BYTES: usize = 8;
    const TIFF_IFD_COUNT_BYTES: usize = 2;
    const TIFF_ENTRY_BYTES: usize = 12;
    const TIFF_IFD_NEXT_BYTES: usize = 4;
    const TIFF_INLINE_MAX_BYTES: usize = 4;
    const TIFF_TYPE_BYTE: u16 = 1;
    const TIFF_TYPE_SHORT: u16 = 3;
    const TIFF_TYPE_LONG: u16 = 4;
    const TIFF_TYPE_RATIONAL: u16 = 5;
    const TIFF_TYPE_SRATIONAL: u16 = 10;
    const TIFF_TAG_SUBFILE_TYPE: u16 = 0x00FE;
    const TIFF_TAG_IMAGE_WIDTH: u16 = 0x0100;
    const TIFF_TAG_IMAGE_LENGTH: u16 = 0x0101;
    const TIFF_TAG_BITS_PER_SAMPLE: u16 = 0x0102;
    const TIFF_TAG_COMPRESSION: u16 = 0x0103;
    const TIFF_TAG_PHOTOMETRIC: u16 = 0x0106;
    const TIFF_TAG_STRIP_OFFSETS: u16 = 0x0111;
    const TIFF_TAG_ORIENTATION: u16 = 0x0112;
    const TIFF_TAG_SAMPLES_PER_PIXEL: u16 = 0x0115;
    const TIFF_TAG_ROWS_PER_STRIP: u16 = 0x0116;
    const TIFF_TAG_STRIP_BYTE_COUNTS: u16 = 0x0117;
    const TIFF_TAG_PLANAR_CONFIG: u16 = 0x011C;
    const TIFF_TAG_DNG_VERSION: u16 = 0xC612;
    const TIFF_TAG_BLACK_LEVEL: u16 = 0xC61A;
    const TIFF_TAG_WHITE_LEVEL: u16 = 0xC61D;
    const TIFF_TAG_COLOR_MATRIX_1: u16 = 0xC621;
    const TIFF_TAG_COLOR_MATRIX_2: u16 = 0xC622;
    const TIFF_TAG_AS_SHOT_NEUTRAL: u16 = 0xC628;
    const TIFF_TAG_CALIBRATION_ILLUM_1: u16 = 0xC65A;
    const TIFF_TAG_CALIBRATION_ILLUM_2: u16 = 0xC65B;

    fn build_linear_raw_ifd_entries(
        width: u32,
        height: u32,
        strip_len: usize,
    ) -> Vec<(u16, u16, u32, Vec<u8>)> {
        let u32_e = |t: u16, v: u32| (t, TIFF_TYPE_LONG, 1_u32, v.to_le_bytes().to_vec());
        let u16_e = |t: u16, vs: &[u16]| {
            let b: Vec<u8> = vs.iter().flat_map(|v| v.to_le_bytes()).collect();
            (
                t,
                TIFF_TYPE_SHORT,
                u32::try_from(vs.len()).expect("u16 count"),
                b,
            )
        };
        let identity_cm: Vec<u8> = [
            SRATIONAL_SCALE_DENOM,
            0,
            0,
            0,
            SRATIONAL_SCALE_DENOM,
            0,
            0,
            0,
            SRATIONAL_SCALE_DENOM,
        ]
        .into_iter()
        .flat_map(|num| [num.to_le_bytes(), SRATIONAL_SCALE_DENOM.to_le_bytes()].concat())
        .collect();
        let neutral_rgb: Vec<u8> = [RATIONAL_SCALE_DENOM; RGB_CHANNELS]
            .into_iter()
            .flat_map(|num| [num.to_le_bytes(), RATIONAL_SCALE_DENOM.to_le_bytes()].concat())
            .collect();
        let spp = u16::try_from(RGB_CHANNELS).expect("rgb channels");
        let mut entries = vec![
            u32_e(TIFF_TAG_SUBFILE_TYPE, 0),
            u32_e(TIFF_TAG_IMAGE_WIDTH, width),
            u32_e(TIFF_TAG_IMAGE_LENGTH, height),
            u16_e(
                TIFF_TAG_BITS_PER_SAMPLE,
                &[DNG_BITS_PER_SAMPLE_U16; RGB_CHANNELS],
            ),
            u16_e(TIFF_TAG_COMPRESSION, &[1]),
            u16_e(TIFF_TAG_PHOTOMETRIC, &[DNG_PHOTOMETRIC_LINEAR_RAW]),
            u32_e(TIFF_TAG_STRIP_OFFSETS, 0),
            u16_e(TIFF_TAG_ORIENTATION, &[1]),
            u16_e(TIFF_TAG_SAMPLES_PER_PIXEL, &[spp]),
            u32_e(TIFF_TAG_ROWS_PER_STRIP, height),
            u32_e(
                TIFF_TAG_STRIP_BYTE_COUNTS,
                u32::try_from(strip_len).expect("strip len"),
            ),
            u16_e(TIFF_TAG_PLANAR_CONFIG, &[1]),
            (TIFF_TAG_DNG_VERSION, TIFF_TYPE_BYTE, 4, vec![1, 4, 0, 0]),
            (
                TIFF_TAG_BLACK_LEVEL,
                TIFF_TYPE_RATIONAL,
                1,
                [0_u32.to_le_bytes(), 1_u32.to_le_bytes()].concat(),
            ),
            u32_e(TIFF_TAG_WHITE_LEVEL, DNG_WHITE_LEVEL_U16),
            (
                TIFF_TAG_COLOR_MATRIX_1,
                TIFF_TYPE_SRATIONAL,
                9,
                identity_cm.clone(),
            ),
            (TIFF_TAG_COLOR_MATRIX_2, TIFF_TYPE_SRATIONAL, 9, identity_cm),
            (
                TIFF_TAG_AS_SHOT_NEUTRAL,
                TIFF_TYPE_RATIONAL,
                u32::try_from(RGB_CHANNELS).expect("rgb count"),
                neutral_rgb,
            ),
            u16_e(TIFF_TAG_CALIBRATION_ILLUM_1, &[ILLUM_STD_A_CODE]),
            u16_e(TIFF_TAG_CALIBRATION_ILLUM_2, &[ILLUM_D65_CODE]),
        ];
        entries.sort_by_key(|e| e.0);
        entries
    }

    pub(in crate::api) fn build_synthetic_linear_raw_dng(width: u32, height: u32) -> Vec<u8> {
        let mut samples = Vec::with_capacity((width * height) as usize * RGB_CHANNELS);
        for y in 0..height {
            for x in 0..width {
                let bright =
                    ((x / LR_CHECKER_CELL_PX) + (y / LR_CHECKER_CELL_PX)).is_multiple_of(2);
                let base = if bright {
                    LR_SAMPLE_BRIGHT_U16
                } else {
                    LR_SAMPLE_DARK_U16
                };
                samples.push(base);
                samples.push(base.saturating_sub(
                    u16::try_from((x % LR_CHECKER_CELL_PX) * LR_GRADIENT_STEP_G_U32).unwrap_or(0),
                ));
                samples.push(base.saturating_add(
                    u16::try_from((y % LR_CHECKER_CELL_PX) * LR_GRADIENT_STEP_B_U32).unwrap_or(0),
                ));
            }
        }
        let strip_bytes: Vec<u8> = samples.iter().flat_map(|w| w.to_le_bytes()).collect();
        let entries = build_linear_raw_ifd_entries(width, height, strip_bytes.len());
        let entry_count = u16::try_from(entries.len()).expect("ifd entries");
        let payload_base = TIFF_HEADER_BYTES
            + TIFF_IFD_COUNT_BYTES
            + entries.len() * TIFF_ENTRY_BYTES
            + TIFF_IFD_NEXT_BYTES;
        let mut payload = Vec::new();
        let mut raw_entries: Vec<(u16, u16, u32, [u8; 4])> = Vec::with_capacity(entries.len());
        for (tag, ty, count, data) in entries {
            if tag == TIFF_TAG_STRIP_OFFSETS {
                raw_entries.push((tag, ty, count, [0; 4]));
            } else if data.len() <= TIFF_INLINE_MAX_BYTES {
                let mut inline = [0_u8; 4];
                inline[..data.len()].copy_from_slice(&data);
                raw_entries.push((tag, ty, count, inline));
            } else {
                let offset = u32::try_from(payload_base + payload.len()).expect("payload offset");
                payload.extend_from_slice(&data);
                if !payload.len().is_multiple_of(2) {
                    payload.push(0);
                }
                raw_entries.push((tag, ty, count, offset.to_le_bytes()));
            }
        }
        let strip_offset = u32::try_from(payload_base + payload.len()).expect("strip offset");
        for entry in &mut raw_entries {
            if entry.0 == TIFF_TAG_STRIP_OFFSETS {
                entry.3 = strip_offset.to_le_bytes();
            }
        }
        let mut out = Vec::with_capacity(payload_base + payload.len() + strip_bytes.len());
        out.extend_from_slice(b"II");
        out.extend_from_slice(&TIFF_MAGIC_LE.to_le_bytes());
        out.extend_from_slice(
            &u32::try_from(TIFF_HEADER_BYTES)
                .expect("ifd0 offset")
                .to_le_bytes(),
        );
        out.extend_from_slice(&entry_count.to_le_bytes());
        for (tag, ty, count, val) in raw_entries {
            out.extend_from_slice(&tag.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&count.to_le_bytes());
            out.extend_from_slice(&val);
        }
        out.extend_from_slice(&0_u32.to_le_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&strip_bytes);
        out
    }

    #[test]
    fn encoded_photo_roi_crop_extracts_exact_pixels_across_jpeg_png_and_webp() {
        let mut pixels = vec![0_u8; (ENC_W * ENC_H) as usize * RGB_CHANNELS];
        for y in 0..ENC_H {
            for x in 0..ENC_W {
                let idx = ((y * ENC_W + x) as usize) * RGB_CHANNELS;
                let rgb = match (x >= ENC_W / 2, y >= ENC_H / 2) {
                    (false, false) => [HI_CH, LO_CH, LO_CH],
                    (true, false) => [LO_CH, HI_CH, LO_CH],
                    (false, true) => [LO_CH, LO_CH, HI_CH],
                    (true, true) => [HI_CH, HI_CH, HI_CH],
                };
                pixels[idx..idx + RGB_CHANNELS].copy_from_slice(&rgb);
            }
        }
        let img = RgbBuffer {
            width: ENC_W,
            height: ENC_H,
            pixels: pixels.clone(),
        };
        let jpeg = encode_jpeg(&img, ENC_QUALITY).expect("jpeg");
        let webp = encode_webp_lossy(&img, ENC_QUALITY, WebpMetadata::default()).expect("webp");
        let mut png_bytes = Vec::new();
        let mut enc = png::Encoder::new(&mut png_bytes, ENC_W, ENC_H);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        enc.write_header()
            .expect("png header")
            .write_image_data(&pixels)
            .expect("png data");

        for (label, bytes) in [("jpeg", jpeg), ("webp", webp), ("png", png_bytes)] {
            let tl = render_encoded_photo_roi_crop_bmp(bytes.clone(), 0.0, 0.0, ENC_ROI, ENC_ROI)
                .expect("tl crop");
            assert_eq!(
                (tl.width, tl.height, tl.full_width, tl.full_height),
                (ENC_ROI, ENC_ROI, ENC_W, ENC_H),
                "{label}"
            );
            let (tl_rgb, dw, dh) = img_codecs::decode_bmp_to_rgb8(&tl.bmp_bytes).expect("bmp");
            assert_eq!((dw, dh), (ENC_ROI, ENC_ROI), "{label}");
            assert!(
                tl_rgb[0] > RED_MIN && tl_rgb[1] < OTHER_MAX && tl_rgb[2] < OTHER_MAX,
                "{label}"
            );
            let br = render_encoded_photo_roi_crop_bmp(bytes, 1.0, 1.0, ENC_ROI, ENC_ROI)
                .expect("br crop");
            let (br_rgb, _, _) = img_codecs::decode_bmp_to_rgb8(&br.bmp_bytes).expect("br bmp");
            assert!(
                br_rgb[0] > RED_MIN && br_rgb[1] > RED_MIN && br_rgb[2] > RED_MIN,
                "{label}"
            );
        }
    }

    #[test]
    fn dng_full_res_roi_crop_develops_clamped_window_and_reuses_decode_cache() {
        let _test_guard = LOUPE_DNG_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let dng = export_synthetic_raw_dng(
            SyntheticScenePreset::ColorCheckerStudio,
            DNG_W,
            DNG_H,
            DNG_ISO,
            DNG_SHUTTER_S,
            DNG_FOCUS_M,
        )
        .expect("synthetic dng");
        let before = LOUPE_DNG_DECODE_COUNT.load(Ordering::Relaxed);
        let center = render_dng_full_res_roi_crop_bmp(
            dng.clone(),
            FilmRecipe::default(),
            Some(FilmStockId::Standard),
            0.5,
            0.5,
            DNG_ROI_W,
            DNG_ROI_H,
        )
        .expect("center dng roi");
        let after_first = LOUPE_DNG_DECODE_COUNT.load(Ordering::Relaxed);
        assert_eq!(
            (
                center.width,
                center.height,
                center.full_width,
                center.full_height
            ),
            (DNG_ROI_W, DNG_ROI_H, DNG_W, DNG_H)
        );
        let (rgb, w, h) = img_codecs::decode_bmp_to_rgb8(&center.bmp_bytes).expect("roi bmp");
        assert_eq!(
            (w, h, rgb.len()),
            (
                DNG_ROI_W,
                DNG_ROI_H,
                (DNG_ROI_W * DNG_ROI_H) as usize * RGB_CHANNELS
            )
        );

        let bright_bw = FilmRecipe {
            exposure_compensation: BRIGHT_EV,
            saturation: 0.0,
            ..FilmRecipe::default()
        };
        let corner = render_dng_full_res_roi_crop_bmp(
            dng,
            bright_bw,
            Some(FilmStockId::ClassicBw),
            1.0,
            1.0,
            DNG_ROI_W,
            DNG_ROI_H,
        )
        .expect("corner dng roi");
        assert_eq!(after_first, before + 1);
        assert_eq!(LOUPE_DNG_DECODE_COUNT.load(Ordering::Relaxed), after_first);
        assert_eq!((corner.width, corner.height), (DNG_ROI_W, DNG_ROI_H));
        assert_ne!(center.bmp_bytes, corner.bmp_bytes);
        assert!(
            render_encoded_photo_roi_crop_bmp(Vec::new(), 0.5, 0.5, DNG_ROI_W, DNG_ROI_H).is_err()
        );
        assert!(
            render_dng_full_res_roi_crop_bmp(
                Vec::new(),
                FilmRecipe::default(),
                None,
                0.5,
                0.5,
                DNG_ROI_W,
                DNG_ROI_H
            )
            .is_err()
        );
    }

    #[test]
    fn linear_raw_loupe_cache_invalidates_on_capture_sharpening_change() {
        let _test_guard = LOUPE_DNG_TEST_LOCK
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let lr_dng = build_synthetic_linear_raw_dng(LR_DNG_W, LR_DNG_H);
        let base_recipe = FilmRecipe {
            film_stock: Some(FilmStockId::Standard),
            denoise_luma: 0.0,
            denoise_chroma: 0.0,
            sharpening: 0.0,
            capture_sharpening: 0.0,
            grain_amount: 0.0,
            ..FilmRecipe::default()
        };
        let neg_zero_recipe = FilmRecipe {
            capture_sharpening: -0.0,
            ..base_recipe.clone()
        };
        let sharp_recipe = FilmRecipe {
            capture_sharpening: LR_CAPTURE_SHARP_FULL,
            ..base_recipe.clone()
        };

        let payload = decode_loupe_dng_payload(&lr_dng, &base_recipe).expect("decode linear raw");
        assert!(
            matches!(payload, DecodedLoupeDngPayload::LinearRaw { .. }),
            "synthetic 34892 DNG must decode through the LinearRaw loupe path"
        );
        assert!(payload.matches_recipe(&base_recipe));
        assert!(
            payload.matches_recipe(&neg_zero_recipe),
            "-0.0 and +0.0 capture_sharpening must canonicalize to the same cache key"
        );
        assert!(
            !payload.matches_recipe(&sharp_recipe),
            "changing only capture_sharpening must invalidate LinearRaw loupe cache key"
        );

        let before = LOUPE_DNG_DECODE_COUNT.load(Ordering::Relaxed);
        let roi_base = render_dng_full_res_roi_crop_bmp(
            lr_dng.clone(),
            base_recipe,
            Some(FilmStockId::Standard),
            0.5,
            0.5,
            LR_ROI_W,
            LR_ROI_H,
        )
        .expect("base linear raw loupe ROI");
        let after_base = LOUPE_DNG_DECODE_COUNT.load(Ordering::Relaxed);
        assert_eq!(after_base, before + 1);

        let roi_cached = render_dng_full_res_roi_crop_bmp(
            lr_dng.clone(),
            neg_zero_recipe,
            Some(FilmStockId::Standard),
            0.5,
            0.5,
            LR_ROI_W,
            LR_ROI_H,
        )
        .expect("cached linear raw loupe ROI");
        assert_eq!(LOUPE_DNG_DECODE_COUNT.load(Ordering::Relaxed), after_base);
        assert_eq!(roi_cached.bmp_bytes, roi_base.bmp_bytes);

        let roi_sharp = render_dng_full_res_roi_crop_bmp(
            lr_dng,
            sharp_recipe,
            Some(FilmStockId::Standard),
            0.5,
            0.5,
            LR_ROI_W,
            LR_ROI_H,
        )
        .expect("sharpened linear raw loupe ROI");
        assert_eq!(
            LOUPE_DNG_DECODE_COUNT.load(Ordering::Relaxed),
            after_base + 1,
            "LinearRaw loupe cache must re-decode when capture_sharpening changes from 0.0 to 1.0"
        );
        let (base_rgb, bw, bh) =
            img_codecs::decode_bmp_to_rgb8(&roi_base.bmp_bytes).expect("base roi bmp");
        let (sharp_rgb, sw, sh) =
            img_codecs::decode_bmp_to_rgb8(&roi_sharp.bmp_bytes).expect("sharp roi bmp");
        assert_eq!((bw, bh), (LR_ROI_W, LR_ROI_H));
        assert_eq!((sw, sh), (LR_ROI_W, LR_ROI_H));
        assert_ne!(
            sharp_rgb, base_rgb,
            "capture_sharpening = 1.0 must produce measurably different LinearRaw loupe ROI pixels"
        );
        assert_ne!(roi_sharp.bmp_bytes, roi_base.bmp_bytes);
    }
}
