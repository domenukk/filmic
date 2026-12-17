//! Input container detection and decoding (RAW/DNG, LinearRaw/X-Trans, OpenEXR/PFM/HDR,
//! float/wide-gamut TIFF & JXL, JPEG, PNG, WebP).

use std::{fs, path::Path};

use super::InputImage;
use crate::{
    capture::{
        develop::try_decode_linear_raw_or_xtrans_dng,
        image_ops::{
            DecodedHighPrecisionRaster, decode_upright_rgb_from_encoded_bytes,
            try_decode_high_precision_raster,
        },
    },
    cli::hdr_io::try_decode_hdr_float_input,
    constants::{JPEG_SOI_MARKER, PNG_MAGIC},
    pipeline,
    recipe::FilmRecipe,
};

fn decode_encoded_input_preserving_wide_gamut(
    file_bytes: &[u8],
) -> Result<InputImage, crate::capture::error::CaptureError> {
    if let Some(hp) = try_decode_high_precision_raster(file_bytes)? {
        return Ok(match hp {
            DecodedHighPrecisionRaster::SceneLinearRec2020 {
                pixels,
                width,
                height,
            } => InputImage::SceneLinearRec2020 {
                linear_rec2020: pixels,
                width,
                height,
            },
            DecodedHighPrecisionRaster::DisplayRec2020 {
                pixels,
                width,
                height,
            } => InputImage::WideGamutRec2020 {
                display_rec2020: pixels,
                width,
                height,
            },
        });
    }
    let rgb = decode_upright_rgb_from_encoded_bytes(file_bytes)?;
    Ok(InputImage::Rgb {
        rgb_pixels: rgb.pixels,
        width: rgb.width,
        height: rgb.height,
    })
}

fn decode_rgb_image(file_bytes: &[u8], format_name: &str) -> Result<InputImage, String> {
    eprintln!("Detected {format_name} input");
    decode_encoded_input_preserving_wide_gamut(file_bytes).map_err(|e| {
        format!(
            "Failed to decode {format_name}: {}",
            crate::cli::sanitize_error(e)
        )
    })
}

fn decode_raw_image(file_bytes: &[u8], path: &Path) -> Result<InputImage, String> {
    if let Some(lr_res) = try_decode_linear_raw_or_xtrans_dng(file_bytes, &FilmRecipe::default()) {
        let lr = lr_res.map_err(|e| {
            format!(
                "LinearRaw/X-Trans RAW decode failed for '{}': {}",
                path.display(),
                crate::cli::sanitize_error(e)
            )
        })?;
        if lr.size.width == 0 || lr.size.height == 0 {
            return Err(format!(
                "Decoded LinearRaw/X-Trans RAW has invalid dimensions {}×{}",
                lr.size.width, lr.size.height
            ));
        }
        eprintln!(
            "Detected LinearRaw/X-Trans RAW input: {}×{}",
            lr.size.width, lr.size.height
        );
        return Ok(InputImage::Dng {
            file_bytes: file_bytes.to_vec(),
            width: lr.size.width,
            height: lr.size.height,
            post_orientation: lr.embedded_orientation,
        });
    }
    match pipeline::negative::decode_raw_image(file_bytes) {
        Ok(raw) => {
            let width = u32::try_from(raw.width).map_err(|e| {
                format!(
                    "RAW width overflow ({}): {}",
                    raw.width,
                    crate::cli::sanitize_error(e)
                )
            })?;
            let height = u32::try_from(raw.height).map_err(|e| {
                format!(
                    "RAW height overflow ({}): {}",
                    raw.height,
                    crate::cli::sanitize_error(e)
                )
            })?;
            if width == 0 || height == 0 {
                return Err(format!(
                    "Decoded RAW has invalid dimensions {width}×{height}"
                ));
            }
            eprintln!(
                "Detected DNG/RAW input: {width}×{height}, CFA: {}",
                raw.cfa.name
            );
            let post_orientation = pipeline::negative::extract_dng_tiff_orientation(file_bytes);
            Ok(InputImage::Dng {
                file_bytes: file_bytes.to_vec(),
                width,
                height,
                post_orientation,
            })
        }
        Err(err) => decode_non_raw_fallback(file_bytes, path, &err),
    }
}

fn decode_non_raw_fallback(
    file_bytes: &[u8],
    path: &Path,
    raw_err: &dyn std::fmt::Display,
) -> Result<InputImage, String> {
    match decode_encoded_input_preserving_wide_gamut(file_bytes) {
        Ok(decoded_img) => {
            let (label, w, h) = match &decoded_img {
                InputImage::SceneLinearRec2020 { width, height, .. } => {
                    ("linear/float TIFF", *width, *height)
                }
                InputImage::WideGamutRec2020 { width, height, .. } => {
                    ("high-bit-depth/wide-gamut TIFF/raster", *width, *height)
                }
                InputImage::Dng { width, height, .. } | InputImage::Rgb { width, height, .. } => {
                    ("non-RAW image fallback (TIFF/raster)", *width, *height)
                }
            };
            eprintln!("Detected {label}: {w}×{h}");
            return Ok(decoded_img);
        }
        Err(fallback_err) => {
            log::debug!(
                "Non-RAW raster fallback probe failed for '{}': {fallback_err}",
                path.display()
            );
        }
    }
    Err(format!(
        "Unrecognized file format for '{}' (RAW decode failed: {}). Supported: JPEG, PNG, DNG/RAW, TIFF, WebP, JXL, EXR, PFM, HDR",
        path.display(),
        crate::cli::sanitize_error(raw_err)
    ))
}

pub(crate) fn load_input_from_bytes(file_bytes: &[u8], path: &Path) -> Result<InputImage, String> {
    if let Some(hdr) = try_decode_hdr_float_input(file_bytes)? {
        eprintln!(
            "Detected {} input: {}×{}",
            hdr.format_label, hdr.width, hdr.height
        );
        return Ok(InputImage::SceneLinearRec2020 {
            linear_rec2020: hdr.linear_rec2020,
            width: hdr.width,
            height: hdr.height,
        });
    }
    if file_bytes.starts_with(&JPEG_SOI_MARKER) {
        return decode_rgb_image(file_bytes, "JPEG");
    }
    if file_bytes.starts_with(&PNG_MAGIC) {
        return decode_rgb_image(file_bytes, "PNG");
    }
    if crate::capture::exif_xmp::webp::is_webp(file_bytes) {
        return decode_rgb_image(file_bytes, "WebP");
    }
    if pipeline::jxl::is_jxl(file_bytes) {
        match img_codecs::decode_jxl_to_linear_rec2020(file_bytes) {
            Ok(decoded_jxl) if decoded_jxl.is_wide_gamut => {
                eprintln!(
                    "Detected HDR/wide-gamut JPEG XL input: {}×{}",
                    decoded_jxl.width, decoded_jxl.height
                );
                return Ok(InputImage::SceneLinearRec2020 {
                    linear_rec2020: decoded_jxl.pixels,
                    width: decoded_jxl.width,
                    height: decoded_jxl.height,
                });
            }
            Ok(_) => {}
            Err(jxl_err) => {
                log::debug!(
                    "HDR/wide-gamut JXL probe fell back to standard RGB decode for '{}': {jxl_err}",
                    path.display()
                );
            }
        }
        return decode_rgb_image(file_bytes, "JPEG XL");
    }
    decode_raw_image(file_bytes, path)
}

/// Loads and identifies an input image file from disk.
///
/// # Errors
///
/// Returns an error message if the file cannot be read, or if image decoding fails.
pub fn load_input(path: &Path) -> Result<InputImage, String> {
    let file_bytes = fs::read(path).map_err(|e| {
        format!(
            "Failed to read '{}': {}",
            path.display(),
            crate::cli::sanitize_error(e)
        )
    })?;
    load_input_from_bytes(&file_bytes, path)
}
