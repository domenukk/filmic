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

pub fn process_external_raw_bytes(
    file_bytes: Vec<u8>,
    recipe: crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, EngineError> {
    process_external_raw_bytes_slice(&file_bytes, recipe, width, height, quality, format)
        .map_err(|e| EngineError::ProcessingError(e.to_string()))
}

pub fn process_external_raw_bytes_slice(
    file_bytes: &[u8],
    recipe: crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    // GPU acceleration check
    // GPU processing disabled to test CPU fallback
    /*
    #[cfg(any(target_os = "android", target_os = "macos"))]
    {
        if let Some(jpeg) = gpu::try_gpu_processing(file_bytes, &recipe, width, height) {
            return Ok(PipelineOutput {
                jpeg: Some(jpeg),
                raw: None,
                jxl: None,
            });
        }
    }
    */

    let mut buffer = RgbBuffer::new(width, height);

    // Demosaic
    raw::demosaic_raw(file_bytes, width, height, &mut buffer)?;

    // Build LUTs
    let gamma_lut = color::build_gamma_lut(recipe.curves_midpoint);
    let leak_lut = color::build_light_leak_lut(width, recipe.light_leak_intensity);

    // AWB
    let awb_gains = if recipe.smart_awb {
        crate::color_science::awb::calculate_awb_gains(
            &buffer.pixels,
            width,
            height,
            crate::color_science::awb::AwbMethod::GrayWorld,
            None,
            1.0,
        )
    } else {
        let offset_factor = recipe.temperature / 5500.0;
        let tint_factor = recipe.tint / 100.0;
        crate::color_science::awb::AwbGains {
            r: (1.0f32 / offset_factor).clamp(0.5f32, 2.0f32),
            g: (1.0f32 - tint_factor).clamp(0.5f32, 2.0f32),
            b: offset_factor.clamp(0.5f32, 2.0f32),
        }
    };

    let ctx = color::TransformContext {
        recipe: &recipe,
        gamma_lut: &gamma_lut,
        leak_lut: &leak_lut,
        awb_gains,
        width,
        height,
    };

    // Stage 1: Per-pixel transforms
    color::apply_per_pixel_transforms(&mut buffer.pixels, ctx);

    // Stage 2: Spatial convolutions
    if requires_spatial_pass(&recipe) {
        spatial::apply_spatial_convolutions(&mut buffer.pixels, width, height, &recipe);
    }

    let jpeg_res = encode_jpeg(&buffer, quality)?;

    let mut output = PipelineOutput {
        jpeg: None,
        raw: None,
        jxl: None,
    };

    match format {
        OutputFormat::Jpeg => {
            output.jpeg = Some(jpeg_res.clone());
        }
        OutputFormat::JpegPlusRaw => {
            output.jpeg = Some(jpeg_res.clone());
            output.raw = Some(file_bytes.to_vec());
        }
        OutputFormat::JpegXl => {
            return Err("JPEG XL not supported yet".into());
        }
    }

    #[cfg(feature = "testing")]
    {
        let path = "/data/data/com.google.jetpackcamera/cache/frame_dump_0.jpeg";
        if let Err(e) = std::fs::write(path, &jpeg_res) {
            eprintln!("Failed to dump frame to {}: {}", path, e);
        }
    }

    Ok(output)
}

pub fn process_burst_internal(
    slices: Vec<&[u8]>,
    recipe: crate::recipe::FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
    format: OutputFormat,
) -> Result<PipelineOutput, Box<dyn std::error::Error>> {
    let merged_raw = raw::merge_burst_frames(slices, width, height);
    process_external_raw_bytes_slice(merged_raw.as_ref(), recipe, width, height, quality, format)
}

#[inline]
pub fn requires_spatial_pass(recipe: &crate::recipe::FilmRecipe) -> bool {
    recipe.clarity > 0.0
        || recipe.sharpening > 0.0
        || recipe.denoise_chroma > 0.0
        || recipe.denoise_luma > 0.0
        || recipe.halation_amount > 0.0
}
