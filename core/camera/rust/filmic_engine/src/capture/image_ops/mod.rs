//! RGB image finishing steps: Display-P3 ICC-aware decode to sRGB, crop + orient in one pass,
//! and Lanczos3 downscaling via `fast_image_resize`.

pub mod icc_p3;

use std::io::Cursor;

use fast_image_resize::{
    FilterType, ResizeAlg, ResizeOptions, Resizer,
    images::{TypedImage, TypedImageRef},
    pixels::U8x3,
};
pub use icc_p3::{
    DisplayP3TransferCurve, convert_display_p3_rgb8_to_srgb_in_place,
    decode_display_p3_rgb8_to_display_rec2020, decode_display_p3_rgb8_to_linear_rec2020,
    detect_embedded_display_p3_profile,
};
use wide::f32x8;

use super::{
    error::{CaptureError, CaptureErrorKind},
    exif_xmp::parse_jpeg_exif_metadata,
    finishing::{AspectFrame, FramingSpec, MIN_CROP_FACTOR, display_crop_rect},
    transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
};
use crate::{
    constants::{RGB_CHANNELS, U8_MAX_F32},
    optics::{FramingAspectRatio, FramingMaskOpacity},
    pipeline::RgbBuffer,
    recipe::FilmRecipe,
};

const SIMD_LANES: usize = 8;
#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_COLOR_PIXELS: usize = 65_536;
#[cfg(not(target_arch = "wasm32"))]
const PARALLEL_COLOR_CHUNK_PIXELS: usize = 4_096;

#[inline]
fn srgb_rgb8_block_to_linear_rec2020_simd(
    src_px: &[[u8; RGB_CHANNELS]],
    dst: &mut [[f32; RGB_CHANNELS]],
    lut: &[f32; 256],
) {
    let mat = &img_codecs::SRGB_TO_REC2020;
    let m00 = f32x8::splat(mat[0][0]);
    let m01 = f32x8::splat(mat[0][1]);
    let m02 = f32x8::splat(mat[0][2]);
    let m10 = f32x8::splat(mat[1][0]);
    let m11 = f32x8::splat(mat[1][1]);
    let m12 = f32x8::splat(mat[1][2]);
    let m20 = f32x8::splat(mat[2][0]);
    let m21 = f32x8::splat(mat[2][1]);
    let m22 = f32x8::splat(mat[2][2]);

    let full = (src_px.len() / SIMD_LANES) * SIMD_LANES;
    for base in (0..full).step_by(SIMD_LANES) {
        let block = &src_px[base..base + SIMD_LANES];
        let red = f32x8::from(std::array::from_fn(|k| lut[usize::from(block[k][0])]));
        let green = f32x8::from(std::array::from_fn(|k| lut[usize::from(block[k][1])]));
        let blue = f32x8::from(std::array::from_fn(|k| lut[usize::from(block[k][2])]));
        let o0 = (m00 * red + m01 * green + m02 * blue).to_array();
        let o1 = (m10 * red + m11 * green + m12 * blue).to_array();
        let o2 = (m20 * red + m21 * green + m22 * blue).to_array();
        for k in 0..SIMD_LANES {
            dst[base + k] = [o0[k], o1[k], o2[k]];
        }
    }
    for (slot, &[red, green, blue]) in dst[full..].iter_mut().zip(&src_px[full..]) {
        *slot = crate::color_science::linear_srgb_to_rec2020([
            lut[usize::from(red)],
            lut[usize::from(green)],
            lut[usize::from(blue)],
        ]);
    }
}

pub(crate) fn srgb_rgb8_to_linear_rec2020_simd(rgb_bytes: &[u8]) -> Vec<[f32; RGB_CHANNELS]> {
    let lut = crate::color_science::srgb_u8_to_linear_lut();
    let src_px = rgb_bytes.as_chunks::<RGB_CHANNELS>().0;
    let mut plane = vec![[0.0_f32; RGB_CHANNELS]; src_px.len()];
    #[cfg(not(target_arch = "wasm32"))]
    if src_px.len() >= MIN_PARALLEL_COLOR_PIXELS {
        use rayon::prelude::*;
        plane
            .par_chunks_mut(PARALLEL_COLOR_CHUNK_PIXELS)
            .zip(src_px.par_chunks(PARALLEL_COLOR_CHUNK_PIXELS))
            .for_each(|(dst_chunk, src_chunk)| {
                srgb_rgb8_block_to_linear_rec2020_simd(src_chunk, dst_chunk, lut);
            });
        return plane;
    }
    srgb_rgb8_block_to_linear_rec2020_simd(src_px, &mut plane, lut);
    plane
}

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "OETF output clamped to [0, 255] fits in u8"
)]
fn quantize_fast_srgb_u8(linear: f32) -> u8 {
    (crate::cpu_reference::fast_transfer::fast_srgb_oetf_unit_f32(linear) * U8_MAX_F32)
        .clamp(0.0, U8_MAX_F32)
        .round() as u8
}

#[inline]
fn encode_rec2020_block_to_display_p3_rgb8_simd(
    src: &[[f32; RGB_CHANNELS]],
    dst: &mut [[u8; RGB_CHANNELS]],
) {
    let mat = &img_codecs::REC2020_TO_DISPLAY_P3;
    let m00 = f32x8::splat(mat[0][0]);
    let m01 = f32x8::splat(mat[0][1]);
    let m02 = f32x8::splat(mat[0][2]);
    let m10 = f32x8::splat(mat[1][0]);
    let m11 = f32x8::splat(mat[1][1]);
    let m12 = f32x8::splat(mat[1][2]);
    let m20 = f32x8::splat(mat[2][0]);
    let m21 = f32x8::splat(mat[2][1]);
    let m22 = f32x8::splat(mat[2][2]);

    let full = (src.len() / SIMD_LANES) * SIMD_LANES;
    for base in (0..full).step_by(SIMD_LANES) {
        let block = &src[base..base + SIMD_LANES];
        let red = f32x8::from(std::array::from_fn(|k| block[k][0]));
        let green = f32x8::from(std::array::from_fn(|k| block[k][1]));
        let blue = f32x8::from(std::array::from_fn(|k| block[k][2]));
        let o0 = (m00 * red + m01 * green + m02 * blue).to_array();
        let o1 = (m10 * red + m11 * green + m12 * blue).to_array();
        let o2 = (m20 * red + m21 * green + m22 * blue).to_array();
        for k in 0..SIMD_LANES {
            dst[base + k] = [
                quantize_fast_srgb_u8(o0[k]),
                quantize_fast_srgb_u8(o1[k]),
                quantize_fast_srgb_u8(o2[k]),
            ];
        }
    }
    for (slot, &lin20) in dst[full..].iter_mut().zip(&src[full..]) {
        let p3_lin = crate::color_science::linear_rec2020_to_display_p3(lin20);
        *slot = p3_lin.map(quantize_fast_srgb_u8);
    }
}

pub(crate) fn encode_linear_rec2020_to_display_p3_rgb8_simd(
    rec2020: &[[f32; RGB_CHANNELS]],
    dst_rgb: &mut [u8],
) {
    let dst_px = dst_rgb.as_chunks_mut::<RGB_CHANNELS>().0;
    let count = rec2020.len().min(dst_px.len());
    #[cfg(not(target_arch = "wasm32"))]
    if count >= MIN_PARALLEL_COLOR_PIXELS {
        use rayon::prelude::*;
        dst_px[..count]
            .par_chunks_mut(PARALLEL_COLOR_CHUNK_PIXELS)
            .zip(rec2020[..count].par_chunks(PARALLEL_COLOR_CHUNK_PIXELS))
            .for_each(|(dst_chunk, src_chunk)| {
                encode_rec2020_block_to_display_p3_rgb8_simd(src_chunk, dst_chunk);
            });
        return;
    }
    encode_rec2020_block_to_display_p3_rgb8_simd(&rec2020[..count], &mut dst_px[..count]);
}

/// Extracts the EXIF `Orientation` (`0x0112`) tag from an encoded JPEG/TIFF/WebP/PNG/JXL
/// container, defaulting to [`TiffOrientation::TopLeft`] (`1`) when absent or unrecognized.
#[must_use]
pub fn extract_exif_orientation(encoded_bytes: &[u8]) -> TiffOrientation {
    const JPEG_SOI_MARKER: [u8; 2] = [0xFF, 0xD8];
    if encoded_bytes.starts_with(&JPEG_SOI_MARKER)
        && let Ok(meta) = parse_jpeg_exif_metadata(encoded_bytes)
        && let Ok(orientation) = TiffOrientation::from_tag_value(meta.orientation)
    {
        return orientation;
    }
    if crate::pipeline::jxl::is_jxl(encoded_bytes) {
        return crate::pipeline::jxl::extract_jxl_orientation(encoded_bytes);
    }
    if let Some(tag_u16) = img_meta::inspect_exif(encoded_bytes).orientation
        && let Ok(orientation) = TiffOrientation::from_tag_value(tag_u16)
    {
        return orientation;
    }
    if let Some(tiff_bytes) = crate::capture::exif_xmp::webp::extract_webp_exif_tiff(encoded_bytes)
        && let Some(orientation) =
            crate::pipeline::dng_opcode::parse_raw_tiff_ifd0_orientation(&tiff_bytes)
    {
        return orientation;
    }
    TiffOrientation::TopLeft
}

/// Probes stored-orientation pixel dimensions from an encoded image container header without
/// decoding the full pixel buffer, falling back to full decode only for formats without a
/// lightweight header reader.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if the header cannot be parsed or
/// [`CaptureErrorKind::InvalidInput`] if dimensions are zero.
pub fn probe_encoded_image_raw_size(encoded_bytes: &[u8]) -> Result<PixelSize, CaptureError> {
    if crate::pipeline::jxl::is_jxl(encoded_bytes) {
        let (buf, _) = crate::pipeline::jxl::decode_jxl_raw_rgb8(encoded_bytes)?;
        return Ok(rgb_size(&buf));
    }
    let reader = image::ImageReader::new(Cursor::new(encoded_bytes))
        .with_guessed_format()
        .map_err(|err| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("Failed to inspect image header: {err}"),
            )
        })?;
    let (width, height) = reader.into_dimensions().map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("Failed to decode image dimensions: {err}"),
        )
    })?;
    if width == 0 || height == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("Decoded image has invalid dimensions {width}×{height}"),
        ));
    }
    Ok(PixelSize { width, height })
}

const MAX_BOUNDED_IMAGE_DIMENSION: u32 = 32_768;
#[cfg(target_os = "android")]
const MAX_BOUNDED_IMAGE_ALLOC_BYTES: u64 = 256 * 1024 * 1024;
#[cfg(not(target_os = "android"))]
const MAX_BOUNDED_IMAGE_ALLOC_BYTES: u64 = 512 * 1024 * 1024;

fn bounded_image_limits() -> image::Limits {
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_BOUNDED_IMAGE_DIMENSION);
    limits.max_image_height = Some(MAX_BOUNDED_IMAGE_DIMENSION);
    limits.max_alloc = Some(MAX_BOUNDED_IMAGE_ALLOC_BYTES);
    limits
}

/// Decodes an encoded image from `bytes` with guessed format and explicit dimension/allocation
/// ceilings (`32_768` px max edge; `256 MiB` Android / `512 MiB` desktop allocation cap).
pub(crate) fn load_image_from_memory_bounded(
    bytes: &[u8],
) -> Result<image::DynamicImage, image::ImageError> {
    let mut reader = image::ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(image::ImageError::IoError)?;
    reader.limits(bounded_image_limits());
    reader.decode()
}

/// Decodes an encoded image from `bytes` with an explicit [`image::ImageFormat`] and bounded
/// dimension/allocation ceilings.
pub(crate) fn load_image_from_memory_with_format_bounded(
    bytes: &[u8],
    format: image::ImageFormat,
) -> Result<image::DynamicImage, image::ImageError> {
    let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
    reader.limits(bounded_image_limits());
    reader.decode()
}

/// Decodes an encoded image container into stored-orientation raw 8-bit RGB pixels alongside its
/// detected embedded Display-P3 transfer curve (if any), compositing straight RGBA over black so
/// zero-alpha pixels in transparent PNG/WebP inputs never leak uninitialized RGB channels.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if image decoding fails or [`CaptureErrorKind::InvalidInput`]
/// if decoded dimensions are empty.
pub fn decode_encoded_image_raw_rgb8(
    encoded_bytes: &[u8],
) -> Result<(RgbBuffer, Option<DisplayP3TransferCurve>), CaptureError> {
    if crate::pipeline::jxl::is_jxl(encoded_bytes) {
        return crate::pipeline::jxl::decode_jxl_raw_rgb8(encoded_bytes);
    }
    let img = load_image_from_memory_bounded(encoded_bytes).map_err(|err| {
        CaptureError::new(
            CaptureErrorKind::Decode,
            format!("Failed to decode image bytes: {err}"),
        )
    })?;
    let (width, height, pixels) = if img.color().has_alpha() {
        let rgba = img.to_rgba8();
        let (w, h) = (rgba.width(), rgba.height());
        let raw = rgba.into_raw();
        let out = img_codecs::composite_rgba8_straight_in_linear(&raw, [0.0, 0.0, 0.0]);
        (w, h, out)
    } else {
        let rgb = img.to_rgb8();
        (rgb.width(), rgb.height(), rgb.into_raw())
    };
    if width == 0 || height == 0 {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("Decoded image has invalid dimensions {width}×{height}"),
        ));
    }
    let p3_trc = detect_embedded_display_p3_profile(encoded_bytes);
    Ok((
        RgbBuffer {
            width,
            height,
            pixels,
        },
        p3_trc,
    ))
}

/// Decodes an encoded image container (JPEG, PNG, WebP, TIFF, BMP) into a stored-orientation
/// 8-bit sRGB [`RgbBuffer`], converting embedded Display-P3 / Apple Wide Color ICC profiles
/// (`APP2` `ICC_PROFILE` in JPEG, `iCCP` in PNG, `ICCP` in WebP) to IEC 61966-2-1 sRGB while
/// keeping standard sRGB or untagged images bit-identical.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if image decoding fails or [`CaptureErrorKind::InvalidInput`]
/// if decoded dimensions are empty.
pub fn decode_encoded_image_to_rgb8(encoded_bytes: &[u8]) -> Result<RgbBuffer, CaptureError> {
    let (mut buf, p3_trc) = decode_encoded_image_raw_rgb8(encoded_bytes)?;
    if let Some(icc) = img_codecs::extract_container_icc_profile(encoded_bytes) {
        match img_codecs::classify_icc_color_space(&icc, None) {
            Ok(space) if space != img_codecs::DetectedIccColorSpace::Srgb => {
                if let Err(err) =
                    img_codecs::transform_icc_rgb8_to_srgb_in_place(&mut buf.pixels, &icc)
                {
                    log::warn!(
                        "moxcms ICC->sRGB transform failed ({space:?}), falling back: {err}"
                    );
                    if let Some(trc) = p3_trc {
                        convert_display_p3_rgb8_to_srgb_in_place(&mut buf.pixels, trc);
                    }
                }
                return Ok(buf);
            }
            Ok(_) => {}
            Err(err) => log::debug!("ICC profile classification skipped: {err}"),
        }
    }
    if let Some(trc) = p3_trc {
        convert_display_p3_rgb8_to_srgb_in_place(&mut buf.pixels, trc);
    }
    Ok(buf)
}

/// Decodes an encoded image container (JPEG, PNG, WebP, TIFF, BMP) into an upright 8-bit
/// sRGB [`RgbBuffer`] by converting any embedded Display-P3 ICC profile to sRGB and applying its
/// embedded EXIF `Orientation` (`1..=8`) transform when present.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if image decoding fails or dimensions are empty.
pub fn decode_upright_rgb_from_encoded_bytes(
    encoded_bytes: &[u8],
) -> Result<RgbBuffer, CaptureError> {
    decode_upright_rgb_for_color_space(encoded_bytes, crate::color_science::OutputColorSpace::Srgb)
}

/// Decodes an encoded image container into an upright 8-bit [`RgbBuffer`] encoded directly in
/// `target_space` (`sRGB` or `Display P3`), preserving full Display-P3 chroma on P3->P3 framed
/// exports and converting sRGB->P3 cleanly when framing into Display P3.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if image decoding fails or dimensions are empty.
pub fn decode_upright_rgb_for_color_space(
    encoded_bytes: &[u8],
    target_space: crate::color_science::OutputColorSpace,
) -> Result<RgbBuffer, CaptureError> {
    let (mut buf, p3_trc) = decode_encoded_image_raw_rgb8(encoded_bytes)?;
    let handled_via_cmm = if let Some(icc) =
        img_codecs::extract_container_icc_profile(encoded_bytes)
        && let Ok(space) = img_codecs::classify_icc_color_space(&icc, None)
        && !matches!(
            space,
            img_codecs::DetectedIccColorSpace::Srgb | img_codecs::DetectedIccColorSpace::DisplayP3
        ) {
        let res = match target_space {
            crate::color_science::OutputColorSpace::Srgb => {
                img_codecs::transform_icc_rgb8_to_srgb_in_place(&mut buf.pixels, &icc)
            }
            crate::color_science::OutputColorSpace::DisplayP3 => {
                img_codecs::transform_icc_rgb8_to_display_p3_in_place(&mut buf.pixels, &icc)
            }
        };
        if let Err(err) = res {
            log::warn!("moxcms ICC->{target_space:?} transform failed ({space:?}): {err}");
            false
        } else {
            true
        }
    } else {
        false
    };
    if !handled_via_cmm {
        match (target_space, p3_trc) {
            (crate::color_science::OutputColorSpace::Srgb, Some(trc)) => {
                convert_display_p3_rgb8_to_srgb_in_place(&mut buf.pixels, trc);
            }
            (crate::color_science::OutputColorSpace::Srgb, None)
            | (
                crate::color_science::OutputColorSpace::DisplayP3,
                Some(DisplayP3TransferCurve::SrgbPiecewise),
            ) => {}
            (
                crate::color_science::OutputColorSpace::DisplayP3,
                Some(trc @ DisplayP3TransferCurve::PureGamma(_)),
            ) => {
                let rec2020 = decode_display_p3_rgb8_to_linear_rec2020(&buf.pixels, trc);
                encode_linear_rec2020_to_display_p3_rgb8_simd(&rec2020, &mut buf.pixels);
            }
            (crate::color_science::OutputColorSpace::DisplayP3, None) => {
                icc_p3::convert_srgb_rgb8_to_display_p3_in_place(&mut buf.pixels);
            }
        }
    }
    let orientation = extract_exif_orientation(encoded_bytes);
    let full_region = PixelRect::full(rgb_size(&buf));
    crop_and_orient(buf, full_region, orientation)
}

fn try_decode_hdr_or_high_bit_depth_rec2020(
    encoded_bytes: &[u8],
) -> Option<(Vec<[f32; RGB_CHANNELS]>, PixelSize, bool)> {
    if encoded_bytes.starts_with(&crate::constants::JPEG_SOI_MARKER)
        && gainmap_iso::jpeg_has_iso21496_gain_map(encoded_bytes)
    {
        match img_codecs::decode_ultrahdr_jpeg_to_linear_rec2020(encoded_bytes) {
            Ok(Some(uhdr)) => {
                return Some((
                    uhdr.pixels,
                    PixelSize {
                        width: uhdr.width,
                        height: uhdr.height,
                    },
                    true,
                ));
            }
            Ok(None) => {}
            Err(err) => {
                log::warn!(
                    "Ultra HDR JPEG gain-map decode failed, falling back to base SDR: {err}"
                );
            }
        }
    }
    if encoded_bytes.starts_with(&crate::constants::PNG_MAGIC) {
        match img_codecs::decode_png_to_linear_rec2020(encoded_bytes) {
            Ok(decoded) => {
                return Some((
                    decoded.pixels,
                    PixelSize {
                        width: decoded.width,
                        height: decoded.height,
                    },
                    decoded.is_wide_gamut || decoded.is_hdr,
                ));
            }
            Err(err) => {
                log::warn!(
                    "16-bit/ICC PNG linear decode failed, falling back to standard decoder: {err}"
                );
            }
        }
    }
    if encoded_bytes.starts_with(crate::constants::TIFF_LE_HEADER)
        || encoded_bytes.starts_with(crate::constants::TIFF_BE_HEADER)
    {
        match img_codecs::decode_tiff_to_linear_rec2020(encoded_bytes) {
            Ok(decoded) => {
                return Some((
                    decoded.pixels,
                    PixelSize {
                        width: decoded.width,
                        height: decoded.height,
                    },
                    decoded.is_wide_gamut || decoded.is_hdr,
                ));
            }
            Err(err) => {
                log::warn!(
                    "16/32-bit TIFF linear decode failed, falling back to standard decoder: {err}"
                );
            }
        }
    }
    None
}

/// Decodes an encoded image container (JPEG, Ultra HDR JPEG, JPEG XL + `jhgm`, 8/16-bit PNG,
/// WebP, 8/16/32-bit TIFF, BMP) into a stored-orientation wide-gamut `Linear Rec.2020 (D65)`
/// float plane (`Vec<[f32; 3]>`, `PixelSize`, `is_wide_gamut_or_hdr`), preserving out-of-sRGB
/// Display P3 / Adobe RGB / `ProPhoto` / Rec.2020 / DCI-P3 ICC chroma and unbounded `[1.0..64.0]`
/// HDR specular headroom without clamping.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if image decoding fails or dimensions are empty.
pub fn decode_encoded_image_to_wide_gamut_rec2020_stored(
    encoded_bytes: &[u8],
) -> Result<(Vec<[f32; RGB_CHANNELS]>, PixelSize, bool), CaptureError> {
    if crate::pipeline::jxl::is_jxl(encoded_bytes) {
        return crate::pipeline::jxl::decode_jxl_to_linear_rec2020_stored(encoded_bytes);
    }
    if let Some(decoded) = try_decode_hdr_or_high_bit_depth_rec2020(encoded_bytes) {
        return Ok(decoded);
    }
    let (raw_buf, p3_trc) = decode_encoded_image_raw_rgb8(encoded_bytes)?;
    let stored_size = rgb_size(&raw_buf);
    if let Some(icc) = img_codecs::extract_container_icc_profile(encoded_bytes)
        && let Ok(space) = img_codecs::classify_icc_color_space(&icc, None)
        && space != img_codecs::DetectedIccColorSpace::Srgb
    {
        match img_codecs::transform_icc_rgb8_to_linear_rec2020(&raw_buf.pixels, &icc) {
            Ok((plane, detected)) => {
                return Ok((plane, stored_size, detected.is_wide_gamut()));
            }
            Err(err) => {
                log::warn!(
                    "moxcms ICC->Rec.2020 transform failed ({space:?}), falling back: {err}"
                );
            }
        }
    }
    let (stored_plane, is_p3) = if let Some(trc) = p3_trc {
        (
            decode_display_p3_rgb8_to_linear_rec2020(&raw_buf.pixels, trc),
            true,
        )
    } else {
        (srgb_rgb8_to_linear_rec2020_simd(&raw_buf.pixels), false)
    };
    Ok((stored_plane, stored_size, is_p3))
}

/// Decodes an encoded image container (JPEG, PNG, WebP, TIFF, BMP) into an upright wide-gamut
/// `Linear Rec.2020 (D65)` float plane (`Vec<[f32; 3]>`, `PixelSize`, `is_display_p3`), preserving
/// out-of-sRGB Display-P3 chroma without clamping to `[0.0, 1.0]` sRGB.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if image decoding fails or dimensions are empty.
pub fn decode_encoded_image_to_wide_gamut_rec2020(
    encoded_bytes: &[u8],
) -> Result<(Vec<[f32; RGB_CHANNELS]>, PixelSize, bool), CaptureError> {
    let (stored_plane, stored_size, is_p3) =
        decode_encoded_image_to_wide_gamut_rec2020_stored(encoded_bytes)?;
    let orientation = extract_exif_orientation(encoded_bytes);
    if orientation == TiffOrientation::TopLeft {
        return Ok((stored_plane, stored_size, is_p3));
    }
    let (oriented_plane, oriented_size) = orient_region(
        &stored_plane,
        1,
        stored_size,
        PixelRect::full(stored_size),
        orientation,
    )?;
    Ok((oriented_plane, oriented_size, is_p3))
}

/// High-precision decoded raster payload preserving 16-bit integer, 32-bit float, HDR (`cICP`
/// PQ/HLG), and wide-gamut ICC containers without 8-bit truncation.
#[derive(Debug)]
pub enum DecodedHighPrecisionRaster {
    /// Unbounded scene-linear `Linear Rec.2020 (D65)` (32-bit float TIFF, HDR `cICP` PQ/HLG PNG).
    SceneLinearRec2020 {
        pixels: Vec<[f32; RGB_CHANNELS]>,
        width: u32,
        height: u32,
    },
    /// Upright display-referred `Display Rec.2020 (D65)` float plane (16-bit sRGB/wide-gamut
    /// PNG/TIFF, or Display P3 / wide-gamut ICC containers).
    DisplayRec2020 {
        pixels: Vec<[f32; RGB_CHANNELS]>,
        width: u32,
        height: u32,
    },
}

const PNG_IHDR_TAG_START: usize = 12;
const PNG_IHDR_TAG_END: usize = 16;
const PNG_IHDR_BIT_DEPTH_OFFSET: usize = 24;
const HIGH_BIT_DEPTH_MIN_BITS: u8 = 16;
const FLOAT32_TIFF_BIT_DEPTH: u8 = 32;

fn is_16bit_png_header(bytes: &[u8]) -> bool {
    bytes.starts_with(&crate::constants::PNG_MAGIC)
        && bytes.get(PNG_IHDR_TAG_START..PNG_IHDR_TAG_END) == Some(b"IHDR".as_slice())
        && bytes
            .get(PNG_IHDR_BIT_DEPTH_OFFSET)
            .is_some_and(|&depth| depth >= HIGH_BIT_DEPTH_MIN_BITS)
}

fn png_has_cicp_chunk(bytes: &[u8]) -> bool {
    if !bytes.starts_with(&crate::constants::PNG_MAGIC) {
        return false;
    }
    let mut cur = crate::constants::PNG_MAGIC.len();
    while cur.saturating_add(12) <= bytes.len() {
        let len = u32::from_be_bytes([bytes[cur], bytes[cur + 1], bytes[cur + 2], bytes[cur + 3]])
            as usize;
        let ctype = &bytes[cur + 4..cur + 8];
        let Some(chunk_end) = cur.checked_add(12).and_then(|v| v.checked_add(len)) else {
            break;
        };
        if chunk_end > bytes.len() {
            break;
        }
        if ctype == b"cICP" && len == 4 {
            return true;
        }
        if ctype == b"IDAT" || ctype == b"IEND" {
            break;
        }
        cur = chunk_end;
    }
    false
}

fn has_non_srgb_embedded_icc(bytes: &[u8]) -> bool {
    let Some(icc) = img_codecs::extract_container_icc_profile(bytes) else {
        return false;
    };
    match img_codecs::classify_icc_color_space(&icc, None) {
        Ok(space) => space.is_wide_gamut(),
        Err(err) => {
            log::debug!("Embedded ICC classification skipped during precision probe: {err}");
            false
        }
    }
}

fn orient_linear_rec2020_plane(
    pixels: Vec<[f32; RGB_CHANNELS]>,
    width: u32,
    height: u32,
    encoded_bytes: &[u8],
) -> Result<(Vec<[f32; RGB_CHANNELS]>, u32, u32), CaptureError> {
    let orientation = extract_exif_orientation(encoded_bytes);
    if orientation == TiffOrientation::TopLeft {
        return Ok((pixels, width, height));
    }
    let size = PixelSize { width, height };
    let (oriented, oriented_size) =
        orient_region(&pixels, 1, size, PixelRect::full(size), orientation)?;
    Ok((oriented, oriented_size.width, oriented_size.height))
}

fn linear_rec2020_to_display_rec2020(pixels: Vec<[f32; RGB_CHANNELS]>) -> Vec<[f32; RGB_CHANNELS]> {
    pixels
        .into_iter()
        .map(|px| px.map(crate::color_science::iec_61966_2_1_oetf))
        .collect()
}

/// Decodes 16-bit PNG/TIFF, 32-bit float TIFF, HDR `cICP` PQ/HLG PNG, or wide-gamut Display-P3 /
/// ICC containers directly into an upright 32-bit float `Rec.2020` plane without 8-bit truncation.
///
/// Returns `Ok(None)` for standard 8-bit sRGB rasters so callers take the fast 8-bit path without
/// decoding pixel payloads twice.
///
/// # Errors
///
/// Returns [`CaptureError`] if a detected high-bit-depth PNG or Display-P3 container fails decode
/// or EXIF orientation fails.
pub fn try_decode_high_precision_raster(
    file_bytes: &[u8],
) -> Result<Option<DecodedHighPrecisionRaster>, CaptureError> {
    if file_bytes.starts_with(&crate::constants::PNG_MAGIC) {
        if !(is_16bit_png_header(file_bytes)
            || png_has_cicp_chunk(file_bytes)
            || detect_embedded_display_p3_profile(file_bytes).is_some()
            || has_non_srgb_embedded_icc(file_bytes))
        {
            return Ok(None);
        }
        let decoded = img_codecs::decode_png_to_linear_rec2020(file_bytes).map_err(|err| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("High-precision PNG decode failed: {err}"),
            )
        })?;
        let (oriented, width, height) =
            orient_linear_rec2020_plane(decoded.pixels, decoded.width, decoded.height, file_bytes)?;
        if decoded.is_hdr {
            return Ok(Some(DecodedHighPrecisionRaster::SceneLinearRec2020 {
                pixels: oriented,
                width,
                height,
            }));
        }
        if decoded.bit_depth >= HIGH_BIT_DEPTH_MIN_BITS || decoded.is_wide_gamut {
            return Ok(Some(DecodedHighPrecisionRaster::DisplayRec2020 {
                pixels: linear_rec2020_to_display_rec2020(oriented),
                width,
                height,
            }));
        }
        return Ok(None);
    }

    if file_bytes.starts_with(crate::constants::TIFF_LE_HEADER)
        || file_bytes.starts_with(crate::constants::TIFF_BE_HEADER)
    {
        match img_codecs::decode_tiff_to_linear_rec2020(file_bytes) {
            Ok(decoded) => {
                let (oriented, width, height) = orient_linear_rec2020_plane(
                    decoded.pixels,
                    decoded.width,
                    decoded.height,
                    file_bytes,
                )?;
                if decoded.bit_depth == FLOAT32_TIFF_BIT_DEPTH || decoded.is_hdr {
                    return Ok(Some(DecodedHighPrecisionRaster::SceneLinearRec2020 {
                        pixels: oriented,
                        width,
                        height,
                    }));
                }
                if decoded.bit_depth >= HIGH_BIT_DEPTH_MIN_BITS || decoded.is_wide_gamut {
                    return Ok(Some(DecodedHighPrecisionRaster::DisplayRec2020 {
                        pixels: linear_rec2020_to_display_rec2020(oriented),
                        width,
                        height,
                    }));
                }
                return Ok(None);
            }
            Err(err) => {
                log::debug!(
                    "High-precision TIFF probe skipped, falling back to standard decoder: {err}"
                );
            }
        }
    }

    if detect_embedded_display_p3_profile(file_bytes).is_some()
        || has_non_srgb_embedded_icc(file_bytes)
    {
        let (lin_2020, size, _) = decode_encoded_image_to_wide_gamut_rec2020(file_bytes)?;
        return Ok(Some(DecodedHighPrecisionRaster::DisplayRec2020 {
            pixels: linear_rec2020_to_display_rec2020(lin_2020),
            width: size.width,
            height: size.height,
        }));
    }
    Ok(None)
}

/// Size of an [`RgbBuffer`].
#[must_use]
pub const fn rgb_size(image: &RgbBuffer) -> PixelSize {
    PixelSize {
        width: image.width,
        height: image.height,
    }
}

/// Crops `region` from `image` and applies `orientation`. The buffer is returned unchanged
/// (no copy) when the region is the whole image and the orientation is the identity.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if the buffer or region is inconsistent.
pub fn crop_and_orient(
    image: RgbBuffer,
    region: PixelRect,
    orientation: TiffOrientation,
) -> Result<RgbBuffer, CaptureError> {
    let size = rgb_size(&image);
    let len_matches = usize::try_from(size.pixel_count())
        .is_ok_and(|pixels| pixels.checked_mul(RGB_CHANNELS) == Some(image.pixels.len()));
    let is_identity =
        region == PixelRect::full(size) && orientation == TiffOrientation::TopLeft && len_matches;
    if is_identity {
        return Ok(image);
    }
    let (pixels, oriented) = orient_region(&image.pixels, RGB_CHANNELS, size, region, orientation)?;
    Ok(RgbBuffer {
        width: oriented.width,
        height: oriented.height,
        pixels,
    })
}

/// Tolerance above `1.0` before a digital crop factor trims pixels.
const ACTIVE_CROP_EPSILON: f32 = 1e-4;

/// Resolves the centered upright crop rectangle (`display_crop_rect`) for `recipe` and
/// `crop_factor`, returning `None` when no crop trims any pixel (i.e. `crop_factor <= 1.0` and
/// either `OpenGate` or `LinesOnly`).
#[must_use]
pub fn active_recipe_crop_rect(
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    crop_factor: f32,
) -> Option<PixelRect> {
    if width == 0 || height == 0 {
        return None;
    }
    let clamped_crop = if crop_factor.is_finite() {
        crop_factor.max(MIN_CROP_FACTOR)
    } else {
        MIN_CROP_FACTOR
    };
    let aspect = if recipe.framing_mask_mode == FramingMaskOpacity::LinesOnly {
        AspectFrame::Native
    } else {
        AspectFrame::from_framing_aspect_ratio(recipe.framing_mask)
    };
    if aspect == AspectFrame::Native && clamped_crop <= MIN_CROP_FACTOR + ACTIVE_CROP_EPSILON {
        return None;
    }
    let display = PixelSize { width, height };
    let rect = match display_crop_rect(
        display,
        FramingSpec {
            crop_factor: clamped_crop,
            aspect,
        },
    ) {
        Ok(rect) => rect,
        Err(err) => {
            log::debug!("active_recipe_crop_rect skipped invalid framing spec: {err}");
            return None;
        }
    };
    (rect != PixelRect::full(display)).then_some(rect)
}

/// Crops `image` to the upright framing window defined by `recipe.framing_mask` and `crop_factor`
/// (matching [`display_crop_rect`]), returning `image` unchanged when no crop is active.
#[must_use]
pub fn crop_rgb_to_recipe_framing(
    image: RgbBuffer,
    recipe: &FilmRecipe,
    crop_factor: f32,
) -> RgbBuffer {
    let Some(rect) = active_recipe_crop_rect(image.width, image.height, recipe, crop_factor) else {
        return image;
    };
    let width = image.width;
    let height = image.height;
    let pixels = image.pixels;
    match orient_region(
        &pixels,
        RGB_CHANNELS,
        PixelSize { width, height },
        rect,
        TiffOrientation::TopLeft,
    ) {
        Ok((cropped_pixels, oriented)) => RgbBuffer {
            width: oriented.width,
            height: oriented.height,
            pixels: cropped_pixels,
        },
        Err(err) => {
            log::warn!("crop_rgb_to_recipe_framing fallback to uncropped buffer: {err}");
            RgbBuffer {
                width,
                height,
                pixels,
            }
        }
    }
}

/// Crops a 32-bit float RGB plane to the upright framing window defined by `recipe.framing_mask`
/// and `crop_factor`, borrowing `plane` with zero allocation when no crop is active.
#[must_use]
pub fn crop_float_plane_to_recipe_framing<'a>(
    plane: &'a [[f32; RGB_CHANNELS]],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    crop_factor: f32,
) -> (u32, u32, std::borrow::Cow<'a, [[f32; RGB_CHANNELS]]>) {
    let Some(rect) = active_recipe_crop_rect(width, height, recipe, crop_factor) else {
        return (width, height, std::borrow::Cow::Borrowed(plane));
    };
    match orient_region(
        plane,
        1,
        PixelSize { width, height },
        rect,
        TiffOrientation::TopLeft,
    ) {
        Ok((cropped, oriented)) => (
            oriented.width,
            oriented.height,
            std::borrow::Cow::Owned(cropped),
        ),
        Err(err) => {
            log::warn!("crop_float_plane_to_recipe_framing fallback to uncropped plane: {err}");
            (width, height, std::borrow::Cow::Borrowed(plane))
        }
    }
}

/// Crops `image` to its centered `1:1` square (`side = min(width, height)`) when
/// `recipe.framing_mask` is [`FramingAspectRatio::Ratio1x1`] and `recipe.framing_mask_mode`
/// is not [`FramingMaskOpacity::LinesOnly`], returning `image` unchanged otherwise.
#[must_use]
pub fn crop_center_square_if_ratio1x1(image: RgbBuffer, recipe: &FilmRecipe) -> RgbBuffer {
    if recipe.framing_mask != FramingAspectRatio::Ratio1x1
        || recipe.framing_mask_mode == FramingMaskOpacity::LinesOnly
        || image.width == image.height
        || image.width == 0
        || image.height == 0
    {
        return image;
    }
    let side = image.width.min(image.height);
    let x = (image.width - side) / 2;
    let y = (image.height - side) / 2;
    let rect = PixelRect {
        x,
        y,
        width: side,
        height: side,
    };
    let width = image.width;
    let height = image.height;
    let pixels = image.pixels;
    match orient_region(
        &pixels,
        RGB_CHANNELS,
        PixelSize { width, height },
        rect,
        TiffOrientation::TopLeft,
    ) {
        Ok((cropped_pixels, oriented)) => RgbBuffer {
            width: oriented.width,
            height: oriented.height,
            pixels: cropped_pixels,
        },
        Err(err) => {
            log::warn!("crop_center_square_if_ratio1x1 fallback to uncropped buffer: {err}");
            RgbBuffer {
                width,
                height,
                pixels,
            }
        }
    }
}

/// Downscales `image` to `target` with a Lanczos3 filter, returning `image` unchanged when the
/// size already matches.
///
/// # Errors
///
/// See [`downscaled_lanczos3`].
pub fn downscale_lanczos3(image: RgbBuffer, target: PixelSize) -> Result<RgbBuffer, CaptureError> {
    if rgb_size(&image) == target {
        return Ok(image);
    }
    downscaled_lanczos3(&image, target)
}

fn resize_rgb_with_filter(
    image: &RgbBuffer,
    target: PixelSize,
    filter: FilterType,
    label: &str,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(image);
    let develop_error = |err: &dyn std::fmt::Display| {
        CaptureError::new(
            CaptureErrorKind::Develop,
            format!("{label} resize {source:?} -> {target:?} failed: {err}"),
        )
    };
    let src = TypedImageRef::<U8x3>::from_buffer(source.width, source.height, &image.pixels)
        .map_err(|err| develop_error(&err))?;
    let dst_bytes = (target.width as usize)
        .checked_mul(target.height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::Develop,
                format!("{label} resize target {target:?} overflows usize"),
            )
        })?;
    let mut dst_pixels = vec![0_u8; dst_bytes];
    let mut dst = TypedImage::<U8x3>::from_buffer(target.width, target.height, &mut dst_pixels)
        .map_err(|err| develop_error(&err))?;
    let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(filter));
    Resizer::new()
        .resize_typed(&src, &mut dst, &options)
        .map_err(|err| develop_error(&err))?;
    Ok(RgbBuffer {
        width: target.width,
        height: target.height,
        pixels: dst_pixels,
    })
}

fn validate_downscale_target(source: PixelSize, target: PixelSize) -> Result<(), CaptureError> {
    if target.is_empty() || target.width > source.width || target.height > source.height {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("refusing to resize {source:?} to {target:?} (empty or upscaling)"),
        ));
    }
    Ok(())
}

/// Returns a Lanczos3-downscaled copy of `image` at `target` (a plain copy at equal size).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when `target` would upscale or is empty, and
/// [`CaptureErrorKind::Develop`] if resizing fails.
pub fn downscaled_lanczos3(
    image: &RgbBuffer,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(image);
    validate_downscale_target(source, target)?;
    resize_rgb_with_filter(image, target, FilterType::Lanczos3, "Lanczos3")
}

/// Returns a fractional area-weighted sRGB box-downscaled copy of `image` at `target` (a plain
/// copy at equal size).
///
/// Because `FilterType::Box` has strictly non-negative exact area weights in display-referred sRGB,
/// it preserves per-channel mean color and brightness identically without linear-light Jensen lift
/// on noisy high-ISO shadows or Lanczos negative-lobe clipping bias near black.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] when `target` would upscale or is empty, and
/// [`CaptureErrorKind::Develop`] if resizing fails.
pub fn downscaled_srgb_box(
    image: &RgbBuffer,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(image);
    validate_downscale_target(source, target)?;
    if source == target {
        return Ok(image.clone());
    }
    resize_rgb_with_filter(image, target, FilterType::Box, "sRGB Box")
}

/// Resizes `image` (either up or down) to `target` using bilinear/Lanczos3 resampling so
/// heterogeneous frames from different lenses or formats can be composited together.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] if `image` or `target` is empty, or
/// [`CaptureErrorKind::Develop`] if resampling fails.
pub fn resize_rgb_buffer_to_match(
    image: RgbBuffer,
    target: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    let source = rgb_size(&image);
    if source == target {
        return Ok(image);
    }
    if source.is_empty() || target.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("cannot resize empty buffer {source:?} -> {target:?}"),
        ));
    }
    resize_rgb_with_filter(&image, target, FilterType::Bilinear, "RGB")
}

#[cfg(test)]
mod tests;
