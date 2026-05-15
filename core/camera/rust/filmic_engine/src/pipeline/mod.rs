use std::io::Cursor;

use image::{ColorType, codecs::jpeg::JpegEncoder};

pub mod color;
pub mod formats;
pub mod raw;
pub mod spatial;

use formats::{OutputFormat, PipelineOutput};

#[cfg(any(target_os = "android", target_os = "macos"))]
pub mod gpu;

#[cfg(test)]
pub mod tests;

// Shared constants
pub const LUMA_R: f32 = 0.299;
pub const LUMA_G: f32 = 0.587;
pub const LUMA_B: f32 = 0.114;
pub const LUMINANCE_MAX: f32 = 255.0;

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
    #[must_use]
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0u8; (width * height * 3) as usize],
        }
    }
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

    Ok(jpeg_bytes)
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
#[allow(unused_variables)]
pub fn process_external_raw_bytes_slice(
    file_bytes: &[u8],
    recipe: &crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    if format == OutputFormat::JpegXl {
        return Err("JPEG XL not supported yet".into());
    }

    #[cfg(any(target_os = "android", target_os = "macos"))]
    {
        let jpeg = gpu::gpu_processing(file_bytes, recipe, width, height, quality)
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;

        Ok(PipelineOutput {
            jpeg: Some(jpeg),
            raw: None, // Callers attach raw bytes from owned data when needed
            jxl: None,
        })
    }

    #[cfg(not(any(target_os = "android", target_os = "macos")))]
    {
        let mut rgb_buffer = RgbBuffer::new(width, height);

        // 1. Demosaic RAW Bayer bytes into RGB using CPU raw demosaic
        raw::demosaic_raw(file_bytes, width, height, &mut rgb_buffer)?;

        // 2. Build color/light tables
        let gamma_lut = color::build_gamma_lut(recipe.curves_midpoint);
        let leak_lut = color::build_light_leak_lut(width, recipe.light_leak_intensity);

        let awb_gains = crate::color_science::awb::calculate_awb_gains(
            &rgb_buffer.pixels,
            width,
            height,
            crate::color_science::awb::AwbMethod::GrayWorld,
            None,
            1.0,
        );

        let ctx = color::TransformContext {
            recipe,
            gamma_lut: &gamma_lut,
            leak_lut: &leak_lut,
            awb_gains,
            width,
            height,
        };

        // 3. Apply per-pixel color transforms (ACES curves, stock matrix, saturation, contrast, vignette, grain, light leaks)
        color::apply_per_pixel_transforms(&mut rgb_buffer.pixels, ctx);

        // 4. Apply spatial convolutions (NLM denoise, sharpening, halation spread)
        spatial::apply_spatial_convolutions(&mut rgb_buffer.pixels, width, height, recipe);

        // 5. Encode RGB buffer to final JPEG bytes
        let jpeg = encode_jpeg(&rgb_buffer, quality)?;

        Ok(PipelineOutput {
            jpeg: Some(jpeg),
            raw: None,
            jxl: None,
        })
    }
}

pub fn process_burst_internal(
    slices: Vec<&[u8]>,
    recipe: &crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    let merged_raw = raw::merge_burst_frames(slices, width, height);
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
