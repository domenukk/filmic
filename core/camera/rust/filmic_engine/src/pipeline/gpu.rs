use std::borrow::Cow;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;

use super::{RgbBuffer, encode_jpeg};
use crate::recipe::FilmRecipe;

const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];

pub(crate) enum DecodedGpuInput<'a> {
    Rgb {
        bytes: Cow<'a, [u8]>,
        width: u32,
        height: u32,
        #[cfg(not(target_arch = "wasm32"))]
        label: &'static str,
    },
    RawBayer {
        bytes: &'a [u8],
        width: u32,
        height: u32,
    },
}

pub(crate) fn classify_gpu_input(
    file_bytes: &[u8],
    width: u32,
    height: u32,
) -> Result<DecodedGpuInput<'_>, String> {
    if file_bytes.starts_with(&JPEG_SOI) {
        let rgb = crate::capture::image_ops::decode_upright_rgb_from_encoded_bytes(file_bytes)
            .map_err(|e| format!("Failed to decode input JPEG: {e}"))?;
        return Ok(DecodedGpuInput::Rgb {
            bytes: Cow::Owned(rgb.pixels),
            width: rgb.width,
            height: rgb.height,
            #[cfg(not(target_arch = "wasm32"))]
            label: "RGB",
        });
    }

    let w_usize = width as usize;
    let h_usize = height as usize;
    let expected_8bit = w_usize.checked_mul(h_usize).ok_or("Buffer size overflow")?;
    let expected_16bit = expected_8bit.checked_mul(2).ok_or("Buffer size overflow")?;
    let expected_rgb = expected_8bit.checked_mul(3).ok_or("Buffer size overflow")?;
    let expected_rgba = expected_8bit.checked_mul(4).ok_or("Buffer size overflow")?;

    if file_bytes.len() == expected_rgb {
        Ok(DecodedGpuInput::Rgb {
            bytes: Cow::Borrowed(file_bytes),
            width,
            height,
            #[cfg(not(target_arch = "wasm32"))]
            label: "RGB",
        })
    } else if file_bytes.len() == expected_rgba {
        let rgb: Vec<u8> = file_bytes
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|rgba| [rgba[0], rgba[1], rgba[2]])
            .collect();
        Ok(DecodedGpuInput::Rgb {
            bytes: Cow::Owned(rgb),
            width,
            height,
            #[cfg(not(target_arch = "wasm32"))]
            label: "RGBA",
        })
    } else if file_bytes.len() == expected_8bit || file_bytes.len() == expected_16bit {
        Ok(DecodedGpuInput::RawBayer {
            bytes: file_bytes,
            width,
            height,
        })
    } else {
        Err(format!(
            "Mismatched Bayer buffer size: {} bytes (expected {} or {})",
            file_bytes.len(),
            expected_8bit,
            expected_16bit
        ))
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_recipe_lut_floats(recipe: &FilmRecipe) -> Option<Arc<Vec<f32>>> {
    let stock_id = recipe.film_stock;
    crate::presets::resolve_active_lut(stock_id).map(|lut| lut.floats)
}

#[cfg(not(target_arch = "wasm32"))]
fn encode_rgb_pixels_to_jpeg(
    pixels: Vec<u8>,
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let buffer = RgbBuffer {
        width,
        height,
        pixels,
    };
    encode_jpeg(&buffer, quality).map_err(|e| format!("JPEG encoding failed: {e}"))
}

/// Synchronous fallback entry point on `wasm32` returning lossless graded [`RgbBuffer`] pixels.
///
/// # Errors
///
/// Returns an error string if input classification or RAW demosaicing fails.
#[cfg(target_arch = "wasm32")]
pub fn gpu_processing_rgb(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    width: u32,
    height: u32,
) -> Result<RgbBuffer, String> {
    let stock_id = recipe.film_stock;
    let (graded_pixels, actual_width, actual_height) =
        match classify_gpu_input(file_bytes, width, height)? {
            DecodedGpuInput::Rgb {
                bytes,
                width: w,
                height: h,
                ..
            } => (
                crate::cpu_reference::cpu_grade_rgb_reference(
                    &bytes,
                    w,
                    h,
                    &recipe.for_rgb_input(),
                    stock_id,
                ),
                w,
                h,
            ),
            DecodedGpuInput::RawBayer {
                bytes,
                width: w,
                height: h,
            } => {
                let (float_plane, out_w, out_h) = super::raw::demosaic_raw_f32_with_recipe(
                    bytes,
                    w,
                    h,
                    recipe.black_level,
                    recipe.dpc_threshold,
                    recipe.gic_threshold,
                )
                .map_err(|e| format!("RAW demosaic failed: {e}"))?;
                (
                    crate::cpu_reference::cpu_grade_float_plane_owned_reference(
                        float_plane,
                        out_w,
                        out_h,
                        recipe,
                        stock_id,
                    ),
                    out_w,
                    out_h,
                )
            }
        };
    Ok(RgbBuffer {
        width: actual_width,
        height: actual_height,
        pixels: graded_pixels,
    })
}

/// Synchronous fallback entry point on `wasm32` where `WgpuDevice::new_async` requires an async context.
///
/// # Errors
///
/// Returns an error if input classification, RAW demosaicing, or JPEG encoding fails.
#[cfg(target_arch = "wasm32")]
pub fn gpu_processing(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let rgb = gpu_processing_rgb(file_bytes, recipe, width, height)?;
    Ok(encode_jpeg(&rgb, quality)?)
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::{gpu_processing, gpu_processing_rgb};

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{
        DecodedGpuInput, FilmRecipe, RgbBuffer, classify_gpu_input, encode_rgb_pixels_to_jpeg,
        resolve_recipe_lut_floats,
    };

    fn execute_native_gpu_grade(
        file_bytes: &[u8],
        recipe: &FilmRecipe,
        width: u32,
        height: u32,
    ) -> Result<(Vec<u8>, u32, u32), String> {
        let lut_floats = resolve_recipe_lut_floats(recipe);
        let decoded_input = classify_gpu_input(file_bytes, width, height)?;
        let (compute_pipeline, _backend_name) =
            crate::pipeline::grading::get_or_init_compute_pipeline()
                .map_err(|err| format!("Vulkan context init failed: {err}"))?;
        let lut_slice = lut_floats.as_deref().map(Vec::as_slice);
        match decoded_input {
            DecodedGpuInput::Rgb {
                bytes,
                width: w,
                height: h,
                label,
            } => compute_pipeline
                .process_rgb(&bytes, w, h, &recipe.for_rgb_input(), lut_slice)
                .map(|pixels| (pixels, w, h))
                .map_err(|e| format!("GPU {label} processing failed: {e}")),
            DecodedGpuInput::RawBayer {
                bytes,
                width: w,
                height: h,
            } => compute_pipeline
                .process(bytes, w, h, recipe, lut_slice)
                .map(|pixels| (pixels, w, h))
                .map_err(|e| format!("GPU RAW processing failed: {e}")),
        }
    }

    /// Runs the full GPU-accelerated image processing pipeline and returns lossless packed
    /// 3-channel [`RgbBuffer`] pixels (without lossy JPEG compression).
    ///
    /// # Errors
    ///
    /// Returns a `String` description if `gpu-compute` initialization or GPU processing fails.
    pub fn gpu_processing_rgb(
        file_bytes: &[u8],
        recipe: &FilmRecipe,
        width: u32,
        height: u32,
    ) -> Result<RgbBuffer, String> {
        let (result, actual_width, actual_height) =
            execute_native_gpu_grade(file_bytes, recipe, width, height)?;
        let expected_rgba = (actual_width as usize)
            .saturating_mul(actual_height as usize)
            .saturating_mul(crate::constants::RGBA_CHANNELS);
        let pixels = if result.len() == expected_rgba && expected_rgba > 0 {
            result
                .as_chunks::<{ crate::constants::RGBA_CHANNELS }>()
                .0
                .iter()
                .flat_map(|rgba| [rgba[0], rgba[1], rgba[2]])
                .collect()
        } else {
            result
        };
        Ok(RgbBuffer {
            width: actual_width,
            height: actual_height,
            pixels,
        })
    }

    /// Runs the full GPU-accelerated image processing pipeline on a single image
    /// via `gpu-compute` and encodes the result as a JPEG at the requested `quality`.
    ///
    /// # Errors
    ///
    /// Returns a `String` description if `gpu-compute` initialization, GPU processing,
    /// or JPEG encoding fails.
    pub fn gpu_processing(
        file_bytes: &[u8],
        recipe: &FilmRecipe,
        width: u32,
        height: u32,
        quality: u8,
    ) -> Result<Vec<u8>, String> {
        let (result, actual_width, actual_height) =
            execute_native_gpu_grade(file_bytes, recipe, width, height)?;
        let expected_rgba = (actual_width as usize)
            .saturating_mul(actual_height as usize)
            .saturating_mul(crate::constants::RGBA_CHANNELS);
        if result.len() == expected_rgba && expected_rgba > 0 {
            return crate::color_science::jpeg::encode_to_jpeg(
                actual_width,
                actual_height,
                &result,
                quality,
            );
        }
        encode_rgb_pixels_to_jpeg(result, actual_width, actual_height, quality)
    }
}
