use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Mutex, OnceLock};

use super::{RgbBuffer, encode_jpeg};
use crate::{gpu_compute_kernels::FilmicComputePipeline, recipe::FilmRecipe};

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
    let mut actual_width = width;
    let mut actual_height = height;

    let result = if file_bytes.starts_with(&[0xFF, 0xD8]) {
        let img = image::load_from_memory(file_bytes)
            .map_err(|e| format!("Failed to decode input JPEG: {e}"))?;
        let rgb = img.to_rgb8();
        actual_width = rgb.width();
        actual_height = rgb.height();

        pipeline
            .process_rgb_async(&rgb, actual_width, actual_height, recipe, None)
            .await
            .map_err(|e| format!("GPU RGB processing failed: {e}"))?
    } else {
        let w_usize = width as usize;
        let h_usize = height as usize;
        let expected_8bit = w_usize.checked_mul(h_usize).ok_or("Buffer size overflow")?;
        let expected_16bit = expected_8bit.checked_mul(2).ok_or("Buffer size overflow")?;
        let expected_rgb = expected_8bit.checked_mul(3).ok_or("Buffer size overflow")?;
        let expected_rgba = expected_8bit.checked_mul(4).ok_or("Buffer size overflow")?;

        if file_bytes.len() == expected_rgb {
            pipeline
                .process_rgb_async(file_bytes, width, height, recipe, None)
                .await
                .map_err(|e| format!("GPU RGB processing failed: {e}"))?
        } else if file_bytes.len() == expected_rgba {
            let rgb: Vec<u8> = file_bytes
                .as_chunks::<4>()
                .0
                .iter()
                .flat_map(|rgba| [rgba[0], rgba[1], rgba[2]])
                .collect();
            pipeline
                .process_rgb_async(&rgb, width, height, recipe, None)
                .await
                .map_err(|e| format!("GPU RGBA processing failed: {e}"))?
        } else if file_bytes.len() == expected_8bit || file_bytes.len() == expected_16bit {
            pipeline
                .process_async(file_bytes, width, height, recipe, None)
                .await
                .map_err(|e| format!("GPU RAW processing failed: {e}"))?
        } else {
            return Err(format!(
                "Mismatched Bayer buffer size: {} bytes (expected {} or {})",
                file_bytes.len(),
                expected_8bit,
                expected_16bit
            ));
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
    use super::{FilmRecipe, Mutex, OnceLock, RgbBuffer, encode_jpeg};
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

        let mut actual_width = width;
        let mut actual_height = height;

        let result = if file_bytes.starts_with(&[0xFF, 0xD8]) {
            let img = image::load_from_memory(file_bytes)
                .map_err(|e| format!("Failed to decode input JPEG: {e}"))?;
            let rgb = img.to_rgb8();
            actual_width = rgb.width();
            actual_height = rgb.height();

            pipeline
                .process_rgb_with_lut_binding(&rgb, actual_width, actual_height, recipe, None)
                .map_err(|e| format!("GPU RGB processing failed: {e}"))?
        } else {
            let w_usize = width as usize;
            let h_usize = height as usize;
            let expected_8bit = w_usize.checked_mul(h_usize).ok_or("Buffer size overflow")?;
            let expected_16bit = expected_8bit.checked_mul(2).ok_or("Buffer size overflow")?;
            let expected_rgb = expected_8bit.checked_mul(3).ok_or("Buffer size overflow")?;
            let expected_rgba = expected_8bit.checked_mul(4).ok_or("Buffer size overflow")?;

            if file_bytes.len() == expected_rgb {
                pipeline
                    .process_rgb_with_lut_binding(file_bytes, width, height, recipe, None)
                    .map_err(|e| format!("GPU RGB processing failed: {e}"))?
            } else if file_bytes.len() == expected_rgba {
                let rgb: Vec<u8> = file_bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .flat_map(|rgba| [rgba[0], rgba[1], rgba[2]])
                    .collect();
                pipeline
                    .process_rgb_with_lut_binding(&rgb, width, height, recipe, None)
                    .map_err(|e| format!("GPU RGBA processing failed: {e}"))?
            } else if file_bytes.len() == expected_8bit || file_bytes.len() == expected_16bit {
                pipeline
                    .process_with_lut_binding(file_bytes, width, height, recipe, None)
                    .map_err(|e| format!("GPU RAW processing failed: {e}"))?
            } else {
                return Err(format!(
                    "Mismatched Bayer buffer size: {} bytes (expected {} or {})",
                    file_bytes.len(),
                    expected_8bit,
                    expected_16bit
                ));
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
