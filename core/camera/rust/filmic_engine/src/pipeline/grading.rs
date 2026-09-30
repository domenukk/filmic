//! GPU-first grading with the CPU reference pipeline as the reference implementation, shared by
//! every development entry point.

use std::sync::{Arc, OnceLock};

use crate::{
    cpu_reference::cpu_grade_rgb_reference, gpu_compute_kernels::FilmicComputePipeline,
    presets::FilmStockId, recipe::FilmRecipe,
};

/// Backend name reported when the CPU reference pipeline graded the image.
pub const CPU_REFERENCE_BACKEND: &str = "CPU Reference Pipeline";

static COMPUTE_PIPELINE_CACHE: OnceLock<Result<(FilmicComputePipeline, String), String>> =
    OnceLock::new();

/// Lazily initialized GPU compute pipeline (Vulkan first, then wgpu) and its backend name.
///
/// # Errors
///
/// Returns the reason when no GPU compute device is available.
pub(crate) fn get_or_init_compute_pipeline()
-> Result<&'static (FilmicComputePipeline, String), String> {
    COMPUTE_PIPELINE_CACHE
        .get_or_init(|| {
            #[cfg(not(target_arch = "wasm32"))]
            {
                match gpu_compute::vulkan::Context::new() {
                    Ok(vk_ctx) => {
                        let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(vk_ctx);
                        match FilmicComputePipeline::new(device) {
                            Ok(pipeline) => {
                                return Ok((pipeline, "Vulkan ComputeDevice (WGSL)".to_string()));
                            }
                            Err(err) => {
                                log::warn!(
                                    "FilmicComputePipeline init on Vulkan ComputeDevice failed: {err}"
                                );
                            }
                        }
                    }
                    Err(err) => {
                        log::debug!("Vulkan ComputeDevice unavailable: {err}");
                    }
                }
                match gpu_compute::wgpu::WgpuDevice::new() {
                    Ok(wgpu_dev) => {
                        let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(wgpu_dev);
                        match FilmicComputePipeline::new(device) {
                            Ok(pipeline) => {
                                return Ok((pipeline, "WebGPU / wgpu ComputeDevice".to_string()));
                            }
                            Err(err) => {
                                log::warn!(
                                    "FilmicComputePipeline init on wgpu ComputeDevice failed: {err}"
                                );
                            }
                        }
                    }
                    Err(err) => {
                        log::debug!("wgpu ComputeDevice unavailable: {err}");
                    }
                }
            }
            Err(
                "No synchronous GPU ComputeDevice available; using CPU reference pipeline"
                    .to_string(),
            )
        })
        .as_ref()
        .map_err(String::clone)
}

/// Grades 8-bit RGB on the GPU pipeline, or with the CPU reference when no GPU is available
/// or the GPU dispatch fails (logged). Returns the graded pixels and the backend name.
pub(crate) fn grade_rgb_or_fallback(
    rgb_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> (Vec<u8>, String) {
    if let Ok((pipeline, backend_name)) = get_or_init_compute_pipeline() {
        match pipeline.process_rgb(rgb_bytes, width, height, recipe, lut_floats) {
            Ok(out) => return (out, backend_name.clone()),
            Err(err) => {
                log::warn!(
                    "GPU process_rgb failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    let graded = cpu_grade_rgb_reference(rgb_bytes, width, height, recipe, stock_id);
    (graded, CPU_REFERENCE_BACKEND.to_string())
}

/// Grades an RGGB 16-bit little-endian mosaic on the GPU pipeline, or grades the CPU
/// demosaiced RGB with the CPU reference when no GPU is available or the dispatch fails (logged).
pub(crate) fn grade_bayer_or_fallback(
    raw_bytes: &[u8],
    demosaiced_rgb: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    lut_floats: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> (Vec<u8>, String) {
    if let Ok((pipeline, backend_name)) = get_or_init_compute_pipeline() {
        match pipeline.process(raw_bytes, width, height, recipe, lut_floats) {
            Ok(out) => return (out, backend_name.clone()),
            Err(err) => {
                log::warn!(
                    "GPU Bayer process failed on {backend_name} ({width}x{height}), falling back to CPU reference: {err}"
                );
            }
        }
    }
    let graded = cpu_grade_rgb_reference(demosaiced_rgb, width, height, recipe, stock_id);
    (graded, CPU_REFERENCE_BACKEND.to_string())
}
