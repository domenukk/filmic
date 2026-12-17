use std::io::Cursor;

pub use crate::color_science::photo_encoder::PhotoDeliveryFormat;
use crate::color_science::{
    OutputColorSpace,
    photo_encoder::{PhotoMetadataPayloads, Rgb8Image, encode_rgb8_jpeg},
};

#[cfg(feature = "cli")]
pub mod batch;
pub mod cfa;
pub mod dng;
pub mod dng_inspect;
pub mod dng_opcode;
pub mod formats;
pub mod grading;
pub mod jxl;
pub mod multi_exposure;
pub mod negative;
pub mod raw;
pub mod webp;

use formats::{OutputFormat, PipelineOutput};

pub mod gpu;

#[cfg(test)]
pub mod tests;

#[cfg(test)]
mod color_matrix_tests;

// Re-export canonical luma constants from crate::constants for backwards compatibility.
pub use crate::constants::{
    ICC_MAX_CHUNK_DATA, ICC_PROFILE_HEADER, ICC_SEGMENT_OVERHEAD, JPEG_APP2_MARKER,
    JPEG_SOI_MARKER, LUMA_B, LUMA_G, LUMA_R, LUMINANCE_MAX, RGB_CHANNELS,
};

/// Maximum buffer allocation in bytes (1 GiB). Prevents OOM-induced SIGABRT
/// for dimensions that pass arithmetic checks but request impractical memory.
const MAX_BUFFER_BYTES: usize = 1_073_741_824;

#[derive(Debug)]
pub enum EngineError {
    ProcessingError(String),
}

impl std::fmt::Display for EngineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            EngineError::ProcessingError(msg) => write!(f, "Processing error: {msg}"),
        }
    }
}

impl std::error::Error for EngineError {}

#[derive(Debug, Clone)]
pub struct RgbBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Packed interleaved 16-bit unsigned RGB buffer (`width * height * 3` samples) produced from
/// unquantized 32-bit floating-point grading without intermediate 8-bit rounding.
#[derive(Debug, Clone)]
pub struct Rgb16Buffer {
    pub width: u32,
    pub height: u32,
    pub samples: Vec<u16>,
}

const fn checked_rgb_byte_len(width: u32, height: u32) -> Option<usize> {
    match (width as usize).checked_mul(height as usize) {
        Some(px) => px.checked_mul(RGB_CHANNELS),
        None => None,
    }
}

impl Rgb16Buffer {
    /// Allocates a zeroed 16-bit RGB buffer of the given dimensions.
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if dimensions overflow or exceed `MAX_BUFFER_BYTES`.
    pub fn try_new_rgb16(width: u32, height: u32) -> Result<Self, EngineError> {
        let sample_count = checked_rgb_byte_len(width, height)
            .ok_or_else(|| EngineError::ProcessingError("RGB16 buffer size overflow".into()))?;
        let byte_len = sample_count
            .checked_mul(size_of::<u16>())
            .ok_or_else(|| EngineError::ProcessingError("RGB16 byte size overflow".into()))?;
        if byte_len > MAX_BUFFER_BYTES {
            return Err(EngineError::ProcessingError(format!(
                "RGB16 buffer too large: {byte_len} bytes exceeds {MAX_BUFFER_BYTES} byte limit"
            )));
        }
        Ok(Self {
            width,
            height,
            samples: vec![0_u16; sample_count],
        })
    }

    /// Quantizes an unquantized `[0.0, 1.0]` `f32` RGB plane directly into an [`Rgb16Buffer`].
    ///
    /// # Errors
    ///
    /// Returns [`EngineError`] if `plane.len()` does not match `width * height` or overflows.
    pub fn from_rgb_f32_plane(
        width: u32,
        height: u32,
        plane: &[[f32; RGB_CHANNELS]],
    ) -> Result<Self, EngineError> {
        let expected_pixels = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| EngineError::ProcessingError("RGB16 dimensions overflow".into()))?;
        if expected_pixels == 0 || plane.len() != expected_pixels {
            return Err(EngineError::ProcessingError(format!(
                "RGB16 plane length mismatch for {width}x{height}: got {}, expected {expected_pixels}",
                plane.len()
            )));
        }
        let byte_len = expected_pixels
            .checked_mul(RGB_CHANNELS)
            .and_then(|n| n.checked_mul(size_of::<u16>()))
            .ok_or_else(|| EngineError::ProcessingError("RGB16 byte size overflow".into()))?;
        if byte_len > MAX_BUFFER_BYTES {
            return Err(EngineError::ProcessingError(format!(
                "RGB16 buffer too large: {byte_len} bytes exceeds {MAX_BUFFER_BYTES} byte limit"
            )));
        }
        Ok(Self {
            width,
            height,
            samples: crate::color_science::quantize_rgb_f32_to_rgb16(plane),
        })
    }
}

impl RgbBuffer {
    /// Allocates an RGB pixel buffer of the given dimensions.
    ///
    /// # Errors
    ///
    /// Returns an [`EngineError`] if the allocation would exceed the maximum buffer size
    /// or if the dimensions overflow on multiplication.
    pub fn try_new_rgb(width: u32, height: u32) -> Result<Self, EngineError> {
        let size = checked_rgb_byte_len(width, height)
            .ok_or_else(|| EngineError::ProcessingError("Buffer size overflow".into()))?;
        if size > MAX_BUFFER_BYTES {
            return Err(EngineError::ProcessingError(format!(
                "Buffer too large: {size} bytes exceeds {MAX_BUFFER_BYTES} byte limit"
            )));
        }
        Ok(Self {
            width,
            height,
            pixels: vec![0u8; size],
        })
    }
}

/// Encodes an [`RgbBuffer`] as an optimized-Huffman JPEG (`4:4:4` at archival quality `>= 95`,
/// progressive `4:2:0` below `95`) with an embedded IEC 61966-2-1 sRGB v2 ICC profile.
///
/// # Errors
///
/// Returns a `String` description if buffer dimensions do not match `buffer.pixels.len()` or
/// JPEG encoding fails.
pub fn encode_jpeg(buffer: &RgbBuffer, quality: u8) -> Result<Vec<u8>, String> {
    encode_jpeg_with_color_space(buffer, quality, OutputColorSpace::Srgb)
}

/// Encodes an [`RgbBuffer`] as an optimized-Huffman JPEG embedding either [`SRGB_ICC_PROFILE`](crate::color_science::SRGB_ICC_PROFILE)
/// or [`DISPLAY_P3_ICC_PROFILE`](crate::color_science::DISPLAY_P3_ICC_PROFILE) according to `color_space`.
///
/// # Errors
///
/// Returns a `String` description if buffer dimensions do not match `buffer.pixels.len()` or
/// JPEG encoding fails.
pub fn encode_jpeg_with_color_space(
    buffer: &RgbBuffer,
    quality: u8,
    color_space: OutputColorSpace,
) -> Result<Vec<u8>, String> {
    let expected_len = checked_rgb_byte_len(buffer.width, buffer.height);
    if expected_len != Some(buffer.pixels.len()) {
        let message = format!(
            "RgbBuffer pixel count does not match width × height × 3: {} bytes for {}x{}",
            buffer.pixels.len(),
            buffer.width,
            buffer.height
        );
        log::error!("{message}");
        return Err(message);
    }
    let clamped_quality = quality.clamp(
        crate::constants::MIN_JPEG_QUALITY,
        crate::constants::MAX_JPEG_QUALITY,
    );
    encode_rgb8_jpeg(
        Rgb8Image {
            pixels: &buffer.pixels,
            width: buffer.width,
            height: buffer.height,
        },
        clamped_quality,
        &PhotoMetadataPayloads {
            icc_profile: Some(color_space.icc_profile_bytes()),
            ..PhotoMetadataPayloads::default()
        },
    )
    .map_err(|err| err.to_string())
}

/// Processes raw bytes into a graded JPEG. Takes ownership of `file_bytes` to
/// enable zero-copy raw attachment for `JpegPlusRaw` format.
/// Takes `recipe` by value for FFI convenience — borrows internally.
///
/// # Errors
///
/// Returns an [`EngineError`] if GPU processing or JPEG encoding fails.
pub fn process_external_raw_bytes(
    file_bytes: Vec<u8>,
    recipe: crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, EngineError> {
    let mut output = process_external_raw_bytes_slice(&file_bytes, &recipe, width, height, quality)
        .map_err(|e| EngineError::ProcessingError(e.to_string()))?;
    drop(recipe);

    // Move owned bytes for JpegPlusRaw — no clone needed
    if format == OutputFormat::JpegPlusRaw {
        output.raw = Some(file_bytes);
    }
    Ok(output)
}

fn cpu_grade_external_raw_bytes_to_rgb(
    file_bytes: &[u8],
    recipe: &crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
) -> Result<RgbBuffer, Box<dyn std::error::Error>> {
    let stock_id = recipe.film_stock;
    let lut = crate::presets::resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut.as_deref().map(Vec::as_slice);
    let (graded_pixels, actual_w, actual_h) =
        match gpu::classify_gpu_input(file_bytes, width, height)? {
            gpu::DecodedGpuInput::Rgb {
                bytes,
                width: w,
                height: h,
                ..
            } => {
                let (graded, _) =
                    grading::grade_rgb_or_fallback(&bytes, w, h, recipe, lut_slice, stock_id);
                (graded, w, h)
            }
            gpu::DecodedGpuInput::RawBayer {
                bytes,
                width: w,
                height: h,
            } => {
                let (float_plane, out_w, out_h) = raw::demosaic_raw_f32_with_recipe(
                    bytes,
                    w,
                    h,
                    recipe.black_level,
                    recipe.dpc_threshold,
                    recipe.gic_threshold,
                )?;
                let graded = crate::cpu_reference::cpu_grade_float_plane_owned_reference(
                    float_plane,
                    out_w,
                    out_h,
                    recipe,
                    stock_id,
                );
                (graded, out_w, out_h)
            }
        };
    Ok(RgbBuffer {
        width: actual_w,
        height: actual_h,
        pixels: graded_pixels,
    })
}

#[cfg(feature = "cli")]
#[cfg(feature = "cli")]
pub(crate) fn process_external_raw_bytes_to_rgb(
    file_bytes: &[u8],
    recipe: &crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
) -> Result<RgbBuffer, Box<dyn std::error::Error>> {
    if width == 0 || height == 0 {
        return Err(
            format!("Invalid image dimensions: {width}×{height} (must be non-zero)").into(),
        );
    }
    if !file_bytes.starts_with(&JPEG_SOI_MARKER) {
        let pixel_count = u64::from(width) * u64::from(height);
        if (file_bytes.len() as u64) < pixel_count {
            let input_len = file_bytes.len();
            return Err(format!(
                "Input buffer too small: {input_len} bytes for {width}×{height} image (need at least {pixel_count} bytes)",
            )
            .into());
        }
    }
    match gpu::gpu_processing_rgb(file_bytes, recipe, width, height) {
        Ok(rgb) => Ok(rgb),
        Err(gpu_err) => {
            log::debug!(
                "gpu::gpu_processing_rgb unavailable ({gpu_err}), falling back to CPU reference grading"
            );
            cpu_grade_external_raw_bytes_to_rgb(file_bytes, recipe, width, height)
        }
    }
}

/// Processes raw bytes through the GPU pipeline.
///
/// # Errors
///
/// Returns an error if image dimensions are invalid, the input buffer is too
/// small, or GPU processing fails.
pub fn process_external_raw_bytes_slice(
    file_bytes: &[u8],
    recipe: &crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    if width == 0 || height == 0 {
        return Err(
            format!("Invalid image dimensions: {width}×{height} (must be non-zero)").into(),
        );
    }

    // JPEG inputs are compressed and self-describing — skip the raw buffer
    // size check for them.  The JPEG decoder validates internally.
    let is_jpeg = file_bytes.starts_with(&JPEG_SOI_MARKER);

    if !is_jpeg {
        let pixel_count = u64::from(width) * u64::from(height);
        if (file_bytes.len() as u64) < pixel_count {
            let input_len = file_bytes.len();
            return Err(format!(
                "Input buffer too small: {input_len} bytes for {width}×{height} image (need at least {pixel_count} bytes)",
            )
            .into());
        }
    }

    let jpeg = match gpu::gpu_processing(file_bytes, recipe, width, height, quality) {
        Ok(bytes) => bytes,
        Err(gpu_err) => {
            log::debug!(
                "gpu::gpu_processing unavailable ({gpu_err}), falling back to CPU reference grading"
            );
            let buffer = cpu_grade_external_raw_bytes_to_rgb(file_bytes, recipe, width, height)?;
            encode_jpeg(&buffer, quality)?
        }
    };

    Ok(PipelineOutput {
        jpeg: Some(jpeg),
        raw: None,
    })
}

/// Processes a burst of aligned frames into a single graded output.
///
/// # Errors
///
/// Returns an error if burst merging, GPU processing, or encoding fails.
pub fn process_burst_internal(
    slices: &[&[u8]],
    recipe: &crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    let merged_raw = raw::merge_burst_frames(slices, width, height)?;
    let mut output =
        process_external_raw_bytes_slice(merged_raw.as_ref(), recipe, width, height, quality)?;

    // Use Cow::into_owned — avoids clone when already owned (which burst merge always is)
    if format == OutputFormat::JpegPlusRaw {
        output.raw = Some(merged_raw.into_owned());
    }
    Ok(output)
}

/// Exports raw image data as a DNG container.
///
/// # Errors
///
/// Returns an [`EngineError`](crate::EngineError) if DNG encoding fails.
pub fn export_dng(
    raw_data: Vec<u8>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, crate::EngineError> {
    let mut out_buffer = Cursor::new(Vec::new());
    dng::export_dng(&mut out_buffer, &raw_data, width, height).map_err(|e| {
        log::error!("Processing error: {e:?}");
        crate::EngineError::ProcessingError
    })?;
    drop(raw_data);
    Ok(out_buffer.into_inner())
}
