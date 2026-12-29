//! Persistent GPU cache location for sandboxed apps (`S25.1`).
//!
//! gpu-compute derives its default cache directory from `XDG_CACHE_HOME`, `HOME` or the temp
//! dir, none of which point at a writable app folder on Android or iOS. The Flutter shell passes
//! the platform application cache directory here once at startup.

use std::path::{Path, PathBuf};

use crate::constants::EMPTY_GPU_CACHE_DIR_ERROR;

/// Points every persistent GPU cache at `dir`: gpu-compute's Vulkan pipeline cache, its SPIR-V
/// cache (`<dir>/spirv`) and Filmic's raw-Vulkan preview pipeline cache.
///
/// Call once at startup, before the first GPU context is created; contexts created earlier keep
/// the directory they already resolved.
///
/// # Errors
///
/// Returns an error when `dir` is empty, is not an absolute path, or cannot be created.
#[flutter_rust_bridge::frb(sync)]
pub fn configure_gpu_cache_dir(dir: String) -> Result<(), String> {
    crate::perf_trace::install_panic_location_logger();
    if dir.trim().is_empty() {
        return Err(EMPTY_GPU_CACHE_DIR_ERROR.to_owned());
    }
    let cache_dir = PathBuf::from(dir);
    if !cache_dir.is_absolute() {
        return Err(format!(
            "GPU cache directory must be an absolute path: {}",
            cache_dir.display()
        ));
    }
    install_gpu_cache_dir(&cache_dir)
}

/// Creates `cache_dir` up front so a read-only location fails here instead of on every save,
/// installs it as gpu-compute's cache root (relocating `vk_pipeline_cache.bin`, `<dir>/spirv`,
/// and Filmic's raw-Vulkan preview pipeline cache), and triggers background capture-pipeline
/// warm-up when a hardware GPU adapter is present.
#[cfg(not(target_arch = "wasm32"))]
fn install_gpu_cache_dir(cache_dir: &Path) -> Result<(), String> {
    std::fs::create_dir_all(cache_dir).map_err(|err| {
        format!(
            "Failed to create GPU cache directory {}: {err}",
            cache_dir.display()
        )
    })?;
    let started = crate::constants::Stopwatch::start();
    gpu_compute::vulkan::pipeline_cache::set_pipeline_cache_dir(Some(cache_dir.to_path_buf()));
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if let Some(parent) = cache_dir.parent() {
        img_meta::set_share_staging_base_dir(Some(parent.to_path_buf()));
    }
    crate::pipeline::grading::spawn_gpu_capture_pipelines_warmup_if_hardware();
    crate::perf_trace::write_log(&format!(
        "configure_gpu_cache_dir returned after {:.1} ms",
        started.elapsed_ms_f64()
    ));
    Ok(())
}

/// wasm32 has no file system; the browser owns WebGPU shader caching.
#[cfg(target_arch = "wasm32")]
fn install_gpu_cache_dir(cache_dir: &Path) -> Result<(), String> {
    Err(format!(
        "wasm32 keeps no persistent GPU cache; cannot use {}",
        cache_dir.display()
    ))
}
