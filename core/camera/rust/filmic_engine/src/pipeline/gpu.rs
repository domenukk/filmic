#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, OnceLock};
use std::{borrow::Cow, sync::Arc};

use super::{RgbBuffer, encode_jpeg};
use crate::{gpu_compute_kernels::FilmicComputePipeline, recipe::FilmRecipe};

const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];

pub(crate) enum DecodedGpuInput<'a> {
    Rgb {
        bytes: Cow<'a, [u8]>,
        width: u32,
        height: u32,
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
        let img = image::load_from_memory(file_bytes)
            .map_err(|e| format!("Failed to decode input JPEG: {e}"))?;
        let rgb = img.to_rgb8();
        let actual_width = rgb.width();
        let actual_height = rgb.height();
        return Ok(DecodedGpuInput::Rgb {
            bytes: Cow::Owned(rgb.into_raw()),
            width: actual_width,
            height: actual_height,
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

/// Runs the cross-platform [`FilmicComputePipeline`] asynchronously on `file_bytes`
/// (compatible with both native `wgpu`/`Vulkan` and `wasm32-unknown-unknown` WebGPU).
///
/// # Errors
///
/// Returns a `String` error if input decoding, GPU compute execution, or JPEG encoding fails.
pub async fn gpu_processing_with_compute_pipeline(
    pipeline: &FilmicComputePipeline,
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let (result, actual_width, actual_height) = match classify_gpu_input(file_bytes, width, height)?
    {
        DecodedGpuInput::Rgb {
            bytes,
            width: w,
            height: h,
            label,
        } => {
            let pixels = pipeline
                .process_rgb_async(&bytes, w, h, recipe, None)
                .await
                .map_err(|e| format!("GPU {label} processing failed: {e}"))?;
            (pixels, w, h)
        }
        DecodedGpuInput::RawBayer {
            bytes,
            width: w,
            height: h,
        } => {
            let pixels = pipeline
                .process_async(bytes, w, h, recipe, None)
                .await
                .map_err(|e| format!("GPU RAW processing failed: {e}"))?;
            (pixels, w, h)
        }
    };

    let buffer = RgbBuffer {
        width: actual_width,
        height: actual_height,
        pixels: result,
    };

    encode_jpeg(&buffer, quality).map_err(|e| format!("JPEG encoding failed: {e}"))
}

/// Runs the full WebGPU-accelerated image processing pipeline asynchronously via `gpu-compute`'s
/// `WgpuDevice` and [`FilmicComputePipeline`].
///
/// # Errors
///
/// Returns a `String` error if `WgpuDevice` creation, shader compilation, GPU execution, or JPEG encoding fails.
pub async fn gpu_processing_async(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, String> {
    let wgpu_device =
        gpu_compute::wgpu::WgpuDevice::new_async(gpu_compute::wgpu::WgpuDeviceOptions::default())
            .await
            .map_err(|e| format!("WgpuDevice initialization failed: {e}"))?;
    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(wgpu_device);
    let pipeline = FilmicComputePipeline::new(device)
        .map_err(|e| format!("FilmicComputePipeline initialization failed: {e}"))?;
    gpu_processing_with_compute_pipeline(&pipeline, file_bytes, recipe, width, height, quality)
        .await
}

#[cfg(target_arch = "wasm32")]
pub fn gpu_processing(
    file_bytes: &[u8],
    _recipe: &FilmRecipe,
    width: u32,
    height: u32,
    quality: u8,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut rgb = RgbBuffer::try_new_rgb(width, height)?;
    let px_count = (width as usize).saturating_mul(height as usize);
    for (i, chunk) in rgb.pixels.chunks_exact_mut(3).take(px_count).enumerate() {
        let v = file_bytes.get(i).copied().unwrap_or(0);
        chunk[0] = v;
        chunk[1] = v;
        chunk[2] = v;
    }
    Ok(encode_jpeg(&rgb, quality)?)
}

#[cfg(not(target_arch = "wasm32"))]
pub use native::gpu_processing;

#[cfg(not(target_arch = "wasm32"))]
mod native {
    use super::{
        DecodedGpuInput, FilmRecipe, Mutex, OnceLock, RgbBuffer, classify_gpu_input, encode_jpeg,
    };
    use crate::vulkan::gpu_pipeline::GpuPipeline;

    /// Global cache for the `gpu-compute` [`GpuPipeline`].
    ///
    /// Initialised once on first use and kept alive for the lifetime of the process,
    /// avoiding repeated Vulkan context creation and WGSL shader compilation across calls.
    static GPU_PIPELINE: OnceLock<Result<Mutex<GpuPipeline>, String>> = OnceLock::new();

    fn create_gpu_pipeline() -> Result<Mutex<GpuPipeline>, String> {
        let compute_ctx = gpu_compute::vulkan::Context::new()
            .map_err(|e| format!("gpu-compute Vulkan Context init failed: {e}"))?;
        let pipeline = GpuPipeline::from_compute_context(compute_ctx)?;
        Ok(Mutex::new(pipeline))
    }

    fn get_or_init_gpu_pipeline() -> Result<&'static Mutex<GpuPipeline>, String> {
        GPU_PIPELINE
            .get_or_init(create_gpu_pipeline)
            .as_ref()
            .map_err(String::clone)
    }

    /// Runs the full GPU-accelerated image processing pipeline on a single image
    /// via `gpu-compute`.
    ///
    /// Performs demosaicing (for raw Bayer input) or passthrough (for JPEG/RGB),
    /// followed by separable Gaussian blur and colour grading via the film recipe,
    /// and encodes the result as a JPEG at the requested `quality`.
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
        let pipeline_mutex =
            get_or_init_gpu_pipeline().map_err(|e| format!("Vulkan context init failed: {e}"))?;
        let pipeline = pipeline_mutex
            .lock()
            .map_err(|e| format!("GPU pipeline lock poisoned: {e}"))?;

        let (result, actual_width, actual_height) =
            match classify_gpu_input(file_bytes, width, height)? {
                DecodedGpuInput::Rgb {
                    bytes,
                    width: w,
                    height: h,
                    label,
                } => {
                    let pixels = pipeline
                        .process_rgb_with_lut_binding(&bytes, w, h, recipe, None)
                        .map_err(|e| format!("GPU {label} processing failed: {e}"))?;
                    (pixels, w, h)
                }
                DecodedGpuInput::RawBayer {
                    bytes,
                    width: w,
                    height: h,
                } => {
                    let pixels = pipeline
                        .process_with_lut_binding(bytes, w, h, recipe, None)
                        .map_err(|e| format!("GPU RAW processing failed: {e}"))?;
                    (pixels, w, h)
                }
            };

        drop(pipeline);

        let buffer = RgbBuffer {
            width: actual_width,
            height: actual_height,
            pixels: result,
        };

        encode_jpeg(&buffer, quality).map_err(|e| format!("JPEG encoding failed: {e}"))
    }
}
