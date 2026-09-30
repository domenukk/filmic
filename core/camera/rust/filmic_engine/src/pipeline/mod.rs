use std::{io::Cursor, sync::LazyLock};

use image::{ColorType, codecs::jpeg::JpegEncoder};

pub mod cfa;
pub mod dng;
pub mod formats;
pub mod grading;
pub mod negative;
pub mod raw;

use formats::{OutputFormat, PipelineOutput};

pub mod gpu;

#[cfg(test)]
pub mod tests;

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

#[derive(Debug)]
pub struct RgbBuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbBuffer {
    /// Allocates an RGB pixel buffer of the given dimensions.
    ///
    /// # Errors
    ///
    /// Returns an [`EngineError`] if the allocation would exceed the maximum buffer size
    /// or if the dimensions overflow on multiplication.
    pub fn try_new_rgb(width: u32, height: u32) -> Result<Self, EngineError> {
        let size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(RGB_CHANNELS))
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

/// Minimal sRGB v2 ICC profile for JPEG embedding.
/// Built once from hard-coded bytes matching the IEC 61966-2-1 sRGB profile.
fn srgb_icc_profile() -> &'static [u8] {
    // This is a minimal, valid sRGB ICC profile (v2.1, ~3144 bytes).
    // In production this would be loaded from a resource, but for a
    // self-contained library we inline it.
    include_bytes!("srgb_icc_v2.icc")
}

/// Wraps raw ICC profile bytes into one or more JPEG APP2 marker segments
/// following the ICC specification for JPEG embedding.
fn build_icc_app2_segments(profile: &[u8]) -> Vec<u8> {
    let num_chunks = profile.len().div_ceil(ICC_MAX_CHUNK_DATA);
    let Ok(total_chunks) = u8::try_from(num_chunks) else {
        log::error!("ICC profile too large: {num_chunks} chunks exceeds the 255-chunk APP2 limit");
        return Vec::new();
    };
    let mut segments = Vec::with_capacity(profile.len() + num_chunks * ICC_SEGMENT_OVERHEAD);

    for (i, chunk) in profile.chunks(ICC_MAX_CHUNK_DATA).enumerate() {
        let Ok(segment_len) = u16::try_from(2 + ICC_PROFILE_HEADER.len() + 2 + chunk.len()) else {
            return Vec::new();
        };
        let Ok(chunk_num) = u8::try_from(i + 1) else {
            return Vec::new();
        };
        segments.extend_from_slice(&JPEG_APP2_MARKER);
        segments.extend_from_slice(&segment_len.to_be_bytes());
        segments.extend_from_slice(ICC_PROFILE_HEADER);
        segments.push(chunk_num);
        segments.push(total_chunks);
        segments.extend_from_slice(chunk);
    }
    segments
}

/// Encodes an [`RgbBuffer`] as a JPEG with an embedded sRGB ICC profile.
///
/// # Errors
///
/// Returns a `String` description if JPEG encoding fails.
pub fn encode_jpeg(buffer: &RgbBuffer, quality: u8) -> Result<Vec<u8>, String> {
    let expected_len = (buffer.width as usize)
        .checked_mul(buffer.height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS));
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
    let mut jpeg_bytes = Vec::new();
    let mut cursor = Cursor::new(&mut jpeg_bytes);
    let mut encoder = JpegEncoder::new_with_quality(&mut cursor, quality);

    encoder
        .encode(
            &buffer.pixels,
            buffer.width,
            buffer.height,
            ColorType::Rgb8.into(),
        )
        .map_err(|e| e.to_string())?;

    // Embed sRGB ICC profile: insert APP2 segment right after SOI (0xFF 0xD8)
    let icc_segment = &*ICC_SEGMENTS;
    let mut tagged = Vec::with_capacity(jpeg_bytes.len() + icc_segment.len());
    tagged.extend_from_slice(&jpeg_bytes[..2]); // SOI
    tagged.extend_from_slice(icc_segment);
    tagged.extend_from_slice(&jpeg_bytes[2..]); // rest of JPEG

    Ok(tagged)
}

/// Pre-computed ICC APP2 segments for the embedded sRGB profile.
/// Built once on first access; subsequent JPEG encodes reuse the cached result.
static ICC_SEGMENTS: LazyLock<Vec<u8>> =
    LazyLock::new(|| build_icc_app2_segments(srgb_icc_profile()));

/// Processes raw bytes into a graded JPEG. Takes ownership of `file_bytes` to
/// enable zero-copy raw attachment for `JpegPlusRaw` format.
/// Takes `recipe` by value for `UniFFI` compatibility — borrows internally.
///
/// # Errors
///
/// Returns an [`EngineError`] if GPU processing or JPEG encoding fails.
// NOLINT: UniFFI requires owned values at the FFI boundary.
#[expect(
    clippy::needless_pass_by_value,
    reason = "UniFFI requires owned values at the FFI boundary"
)]
pub fn process_external_raw_bytes(
    file_bytes: Vec<u8>,
    recipe: crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, EngineError> {
    let mut output =
        process_external_raw_bytes_slice(&file_bytes, &recipe, width, height, quality, format)
            .map_err(|e| EngineError::ProcessingError(e.to_string()))?;

    // Move owned bytes for JpegPlusRaw — no clone needed
    if format == OutputFormat::JpegPlusRaw {
        output.raw = Some(file_bytes);
    }
    Ok(output)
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
    format: OutputFormat,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];

    if width == 0 || height == 0 {
        return Err(
            format!("Invalid image dimensions: {width}×{height} (must be non-zero)").into(),
        );
    }

    // JPEG inputs are compressed and self-describing — skip the raw buffer
    // size check for them.  The JPEG decoder validates internally.
    let is_jpeg = file_bytes.starts_with(&JPEG_SOI);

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

    if format == OutputFormat::JpegXl {
        return Err("JPEG XL not supported yet".into());
    }

    let jpeg = gpu::gpu_processing(file_bytes, recipe, width, height, quality)?;

    Ok(PipelineOutput {
        jpeg: Some(jpeg),
        raw: None,
        jxl: None,
    })
}

/// Processes a burst of aligned frames into a single graded output.
///
/// # Errors
///
/// Returns an error if burst merging, GPU processing, or encoding fails.
pub fn process_burst_internal(
    slices: Vec<&[u8]>,
    recipe: &crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    let merged_raw = raw::merge_burst_frames(slices, width, height)?;
    let mut output = process_external_raw_bytes_slice(
        merged_raw.as_ref(),
        recipe,
        width,
        height,
        quality,
        format,
    )?;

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
#[cfg_attr(not(target_arch = "wasm32"), uniffi::export)]
// NOLINT: UniFFI requires owned Vec<u8> at the FFI boundary.
#[expect(
    clippy::needless_pass_by_value,
    reason = "UniFFI requires owned Vec<u8> at the FFI boundary"
)]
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
    Ok(out_buffer.into_inner())
}
