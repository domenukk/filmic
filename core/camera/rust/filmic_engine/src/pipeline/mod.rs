use std::io::Cursor;

use image::{ColorType, codecs::jpeg::JpegEncoder};

pub mod formats;
pub mod raw;

use formats::{OutputFormat, PipelineOutput};

pub mod gpu;

#[cfg(test)]
pub mod tests;

// Shared constants
pub const LUMA_R: f32 = 0.2126;
pub const LUMA_G: f32 = 0.7152;
pub const LUMA_B: f32 = 0.0722;
pub const LUMINANCE_MAX: f32 = 255.0;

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
            EngineError::ProcessingError(msg) => write!(f, "Processing error: {}", msg),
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
    pub fn try_new_rgb(width: u32, height: u32) -> Result<Self, EngineError> {
        let size = (width as usize)
            .checked_mul(height as usize)
            .and_then(|px| px.checked_mul(3))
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
    // ICC spec: each APP2 chunk payload max is 65533 - 14 (header) = 65519
    const ICC_HEADER: &[u8] = b"ICC_PROFILE\0";
    const MAX_CHUNK_DATA: usize = 65519;

    let num_chunks = profile.len().div_ceil(MAX_CHUNK_DATA);
    let mut segments = Vec::with_capacity(profile.len() + num_chunks * 18);

    for (i, chunk) in profile.chunks(MAX_CHUNK_DATA).enumerate() {
        let segment_len = (2 + ICC_HEADER.len() + 2 + chunk.len()) as u16;
        segments.extend_from_slice(&[0xFF, 0xE2]); // APP2 marker
        segments.extend_from_slice(&segment_len.to_be_bytes());
        segments.extend_from_slice(ICC_HEADER);
        segments.push((i + 1) as u8); // chunk number (1-based)
        segments.push(num_chunks as u8); // total chunks
        segments.extend_from_slice(chunk);
    }
    segments
}

pub fn encode_jpeg(buffer: &RgbBuffer, quality: u8) -> Result<Vec<u8>, String> {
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
    let icc_segment = build_icc_app2_segments(srgb_icc_profile());
    let mut tagged = Vec::with_capacity(jpeg_bytes.len() + icc_segment.len());
    tagged.extend_from_slice(&jpeg_bytes[..2]); // SOI
    tagged.extend_from_slice(&icc_segment);
    tagged.extend_from_slice(&jpeg_bytes[2..]); // rest of JPEG

    Ok(tagged)
}

/// Processes raw bytes into a graded JPEG. Takes ownership of `file_bytes` to
/// enable zero-copy raw attachment for `JpegPlusRaw` format.
/// Takes `recipe` by value for UniFFI compatibility — borrows internally.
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

/// GPU-only processing pipeline. Returns an error if Vulkan is unavailable.
pub fn process_external_raw_bytes_slice(
    file_bytes: &[u8],
    recipe: &crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    if width == 0 || height == 0 {
        return Err(format!(
            "Invalid image dimensions: {}×{} (must be non-zero)",
            width, height
        )
        .into());
    }

    // JPEG inputs are compressed and self-describing — skip the raw buffer
    // size check for them.  The JPEG decoder validates internally.
    const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
    let is_jpeg = file_bytes.starts_with(&JPEG_SOI);

    if !is_jpeg {
        let pixel_count = (width as u64) * (height as u64);
        if (file_bytes.len() as u64) < pixel_count {
            return Err(format!(
                "Input buffer too small: {} bytes for {}×{} image (need at least {} bytes)",
                file_bytes.len(),
                width,
                height,
                pixel_count,
            )
            .into());
        }
    }

    if format == OutputFormat::JpegXl {
        return Err("JPEG XL not supported yet".into());
    }

    let jpeg = gpu::gpu_processing(file_bytes, recipe, width, height, quality)
        .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

    Ok(PipelineOutput {
        jpeg: Some(jpeg),
        raw: None,
        jxl: None,
    })
}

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

pub fn export_dng(
    raw_data: Vec<u8>,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, crate::EngineError> {
    let mut out_buffer = std::io::Cursor::new(Vec::new());
    raw::export_dng(&mut out_buffer, &raw_data, width, height).map_err(|e| {
        log::error!("Processing error: {:?}", e);
        crate::EngineError::ProcessingError
    })?;
    Ok(out_buffer.into_inner())
}
