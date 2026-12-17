//! GPU-first grading with the CPU reference pipeline as the reference implementation, shared by
//! every development entry point.
//!
//! This module hosts process-wide [`FilmicComputePipeline`] lifecycle, device-lost recovery,
//! and warm-up coordination; per-format GPU/CPU dispatch entrypoints live in `dispatch`.

mod dispatch;
pub(crate) mod extensions;

#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::AtomicBool;
use std::sync::{
    Arc, Mutex, PoisonError, RwLock,
    atomic::{AtomicU32, AtomicUsize, Ordering},
};

#[cfg(test)]
pub(crate) use dispatch::grade_rgb_into_or_fallback;
pub(crate) use dispatch::{
    downsample_rgb8_gpu_or_simd, grade_bayer_rggb_finished_gpu_with_noise,
    grade_bayer_rggb_fused_gpu, grade_display_rec2020_plane_into_or_fallback,
    grade_display_rec2020_plane_owned_with_noise_or_fallback, grade_float_plane_owned_or_fallback,
    grade_float_plane_owned_with_noise_or_fallback, grade_float_plane_with_noise_or_fallback,
    grade_p010_frame_to_rgb8_gpu, grade_rgb_cpu_only_into, grade_rgb_in_place_or_fallback,
    grade_rgb_live_preview_into_or_fallback, grade_rgb_or_fallback,
    grade_rgb_video_fast_in_place_or_fallback, grade_scene_rec2020_preview_with_vst_or_fallback,
};
pub use dispatch::{
    grade_scene_rec2020_plane_into_or_fallback,
    grade_scene_rec2020_plane_owned_with_noise_or_fallback,
};

use crate::{
    constants::TONEMAP_MODE_AGX,
    gpu_compute_kernels::{FilmicComputePipeline, PipelineKey},
    pipeline::dng_opcode::DngNoiseModel,
    recipe::{FilmRecipe, RECIPE_INPUT_RGB},
};

/// Pure target-class selector for still-image 3D LUT interpolation: returns
/// [`crate::color_science::LutInterpolationMode::Tetrahedral`] (`4` LUT reads, `0` divisions —
/// `16×` fewer reads than `4×4×4` cubic Hermite) on mobile/web targets and $C^1$ Fritsch-Carlson
/// [`crate::color_science::LutInterpolationMode::MonotonePchip`] on desktop targets.
#[must_use]
pub const fn default_still_lut_interp_for_target(
    is_mobile_or_wasm: bool,
) -> crate::color_science::LutInterpolationMode {
    if is_mobile_or_wasm {
        crate::color_science::LutInterpolationMode::Tetrahedral
    } else {
        crate::color_science::LutInterpolationMode::MonotonePchip
    }
}

/// Shared default 3D LUT interpolation mode for still-image development used by both the GPU
/// (`build_film_sim_uniforms_for_frame`) and CPU reference (`cpu_reference::context`) pipelines
/// so GPU↔CPU parity stays exact (`0 LSB`).
pub(crate) const DEFAULT_STILL_LUT_INTERP: crate::color_science::LutInterpolationMode =
    default_still_lut_interp_for_target(cfg!(any(
        target_os = "android",
        target_os = "ios",
        target_arch = "wasm32"
    )));

/// Builds [`crate::gpu_compute_kernels::FilmSimUniforms`] from `recipe`, `full_dims`, and optional
/// calibrated [`DngNoiseModel`] with zero global state or lock contention, applying
/// [`DEFAULT_STILL_LUT_INTERP`] (`Tetrahedral` on mobile/`wasm32`, $C^1$ Fritsch-Carlson
/// `MonotonePchip` on desktop) for still-image development.
#[must_use]
pub(crate) fn build_film_sim_uniforms_for_frame(
    recipe: &FilmRecipe,
    full_dims: (u32, u32),
    dng_noise: Option<DngNoiseModel>,
) -> crate::gpu_compute_kernels::FilmSimUniforms {
    use crate::{color_science::LutColorSpace, constants::DEFAULT_LUT_DIM};
    #[expect(
        clippy::cast_possible_truncation,
        reason = "DEFAULT_LUT_DIM (33) fits losslessly in u32"
    )]
    const DEFAULT_DIM_U32: u32 = DEFAULT_LUT_DIM as u32;

    let (lut_dim, lut_space) = crate::presets::resolve_recipe_active_lut(recipe, None)
        .map_or((DEFAULT_DIM_U32, LutColorSpace::PostDisplay), |lut| {
            (lut.dimension, lut.color_space)
        });
    let mut uniforms =
        crate::gpu_compute_kernels::FilmSimUniforms::from_recipe(recipe, full_dims, None)
            .with_lut_config(lut_dim, lut_space, DEFAULT_STILL_LUT_INTERP);
    if let Some(noise_model) = dng_noise {
        uniforms = uniforms.with_noise_profile(
            noise_model.noise_a,
            noise_model.noise_b,
            noise_model.iso_norm,
        );
    }
    uniforms
}

/// Backend name reported when the CPU reference pipeline graded the image.
pub const CPU_REFERENCE_BACKEND: &str = "CPU Reference Pipeline";
#[cfg(not(target_arch = "wasm32"))]
const VULKAN_COMPUTE_BACKEND: &str = "Vulkan ComputeDevice (WGSL)";
#[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
const WGPU_COMPUTE_BACKEND: &str = "WebGPU / wgpu ComputeDevice";
const MAX_DEVICE_LOST_RECOVERIES: u32 = 4;

type CachedComputePipeline = (Arc<FilmicComputePipeline>, &'static str);

struct ComputePipelineCache {
    slot: Option<Result<CachedComputePipeline, String>>,
    device_lost_recoveries: u32,
}

impl ComputePipelineCache {
    const fn new() -> Self {
        Self {
            slot: None,
            device_lost_recoveries: 0,
        }
    }
}

static COMPUTE_PIPELINE_CACHE: RwLock<ComputePipelineCache> =
    RwLock::new(ComputePipelineCache::new());
static COMPUTE_PIPELINE_INIT_LOCK: Mutex<()> = Mutex::new(());
#[cfg(not(target_arch = "wasm32"))]
static BACKGROUND_GPU_WARMUP_STARTED: AtomicBool = AtomicBool::new(false);
static WARMUP_EXECUTION_LOCK: Mutex<()> = Mutex::new(());
static ACTIVE_GPU_WARMUP_COUNT: AtomicUsize = AtomicUsize::new(0);
static ACTIVE_LIVE_PREVIEW_KEY: AtomicU32 = AtomicU32::new(0);

const LIVE_PREVIEW_KEY_SET_BIT: u32 = 1 << 24;
const LIVE_PREVIEW_LOG_SHIFT: u32 = 16;
const LIVE_PREVIEW_TONEMAP_SHIFT: u32 = 8;
const LIVE_PREVIEW_NIBBLE_MASK: u32 = 0x0F;
const LIVE_PREVIEW_MAX_NIBBLE_I32: i32 = 15;

struct GpuWarmupActiveGuard;

impl GpuWarmupActiveGuard {
    fn enter() -> Self {
        ACTIVE_GPU_WARMUP_COUNT.fetch_add(1, Ordering::AcqRel);
        Self
    }
}

impl Drop for GpuWarmupActiveGuard {
    fn drop(&mut self) {
        ACTIVE_GPU_WARMUP_COUNT.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Returns `true` while background or synchronous GPU capture-pipeline warm-up is executing.
#[inline]
#[must_use]
pub fn is_gpu_warmup_in_progress() -> bool {
    ACTIVE_GPU_WARMUP_COUNT.load(Ordering::Acquire) > 0
}

pub(crate) fn note_active_live_preview_pipeline_key(
    log_mode: i32,
    lut_enabled: bool,
    tonemap_mode: i32,
) {
    let log_nibble = u8::try_from(log_mode.clamp(0, LIVE_PREVIEW_MAX_NIBBLE_I32)).unwrap_or(0);
    let tm_nibble = u8::try_from(tonemap_mode.clamp(0, LIVE_PREVIEW_MAX_NIBBLE_I32)).unwrap_or(0);
    let lut_bit = u32::from(lut_enabled);
    let packed = LIVE_PREVIEW_KEY_SET_BIT
        | (u32::from(log_nibble) << LIVE_PREVIEW_LOG_SHIFT)
        | (u32::from(tm_nibble) << LIVE_PREVIEW_TONEMAP_SHIFT)
        | lut_bit;
    ACTIVE_LIVE_PREVIEW_KEY.store(packed, Ordering::Release);
}

#[must_use]
pub(crate) fn active_live_preview_pipeline_key() -> PipelineKey {
    let packed = ACTIVE_LIVE_PREVIEW_KEY.load(Ordering::Acquire);
    if (packed & LIVE_PREVIEW_KEY_SET_BIT) == 0 {
        return PipelineKey {
            log_mode: 0,
            lut_enabled: false,
            tonemap_mode: TONEMAP_MODE_AGX,
            is_raw: RECIPE_INPUT_RGB,
        };
    }
    let log_mode =
        i32::try_from((packed >> LIVE_PREVIEW_LOG_SHIFT) & LIVE_PREVIEW_NIBBLE_MASK).unwrap_or(0);
    let tonemap_mode =
        i32::try_from((packed >> LIVE_PREVIEW_TONEMAP_SHIFT) & LIVE_PREVIEW_NIBBLE_MASK)
            .unwrap_or(TONEMAP_MODE_AGX);
    let lut_enabled = (packed & 1) != 0;
    PipelineKey {
        log_mode,
        lut_enabled,
        tonemap_mode,
        is_raw: RECIPE_INPUT_RGB,
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn is_cargo_test_process() -> bool {
    if cfg!(test) || std::env::var_os("NEXTEST").is_some() {
        return true;
    }
    let exe = match std::env::current_exe() {
        Ok(path) => path,
        Err(err) => {
            log::debug!("is_cargo_test_process current_exe query failed: {err}");
            return false;
        }
    };
    exe.parent()
        .and_then(std::path::Path::file_name)
        .is_some_and(|dir| dir == "deps")
}

/// Returns `true` when at least one non-software hardware GPU adapter is available, without
/// creating a logical `VkDevice` or touching on-disk pipeline caches.
#[cfg(not(target_arch = "wasm32"))]
#[must_use]
pub(crate) fn has_hardware_gpu_adapter() -> bool {
    {
        let guard = COMPUTE_PIPELINE_CACHE
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        match &guard.slot {
            Some(Ok((pipeline, _))) if !pipeline.device().is_lost() => {
                return is_hardware_gpu_device(pipeline.device());
            }
            Some(Err(_)) => return false,
            _ => {}
        }
    }
    if let Ok(devices) = gpu_compute::vulkan::Context::available_devices()
        && devices.iter().any(|info| {
            !matches!(info.kind, gpu_compute::vulkan::DeviceKind::Cpu)
                && !crate::web_preview::plan::is_software_adapter_architecture(&info.name)
        })
    {
        return true;
    }
    // Apple targets (`iOS` / `macOS`) ship native Metal hardware exposed via
    // `gpu_compute::wgpu::WgpuDevice` even when no Vulkan/MoltenVK loader is installed.
    // Any software adapter is still rejected inside `create_compute_pipeline_instance`.
    cfg!(any(target_os = "ios", target_os = "macos"))
}

/// Synchronously initializes the shared GPU compute pipeline, compiles the active live-preview
/// specialized kernel first, and paces through all primary still-capture compute kernels while
/// incrementally flushing `vk_pipeline_cache.bin` every 3 newly compiled pipelines.
///
/// # Errors
///
/// Returns the initialization error reason when no GPU compute device is available.
pub fn warm_gpu_capture_pipelines() -> Result<usize, String> {
    let started = crate::constants::Stopwatch::start();
    #[cfg(not(target_arch = "wasm32"))]
    if !has_hardware_gpu_adapter() {
        return Err("No hardware GPU adapter; skipping capture pipeline warm-up".to_owned());
    }
    let _active_guard = GpuWarmupActiveGuard::enter();
    let _serialize_guard = WARMUP_EXECUTION_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if !is_cargo_test_process() {
        let presented = crate::workload_priority::wait_for_vulkan_preview_first_frame_or_timeout(
            crate::workload_priority::VK_PREVIEW_IDLE_HEADSTART_TIMEOUT_MS,
            crate::workload_priority::VK_PREVIEW_ACTIVE_FRAME0_TIMEOUT_MS,
        );
        log::debug!(
            "warm_gpu_capture_pipelines: preview Frame-0 gate released at {:.1} ms (presented={presented})",
            started.elapsed_ms_f64()
        );
    }
    let (pipeline, backend_name) = get_or_init_compute_pipeline()?;
    let init_ms = started.elapsed_ms_f64();
    let warmed = pipeline.warmup_capture_pipelines();
    let total_ms = started.elapsed_ms_f64();
    log::info!(
        "GPU capture pipeline warm-up ready on {backend_name}: Tier-0 {init_ms:.1} ms, {warmed} pipelines warm at {total_ms:.1} ms"
    );
    crate::perf_trace::write_log(&format!(
        "gpu warm-up: device+core kernels {init_ms:.0} ms, {warmed} capture kernels by {total_ms:.0} ms"
    ));
    Ok(warmed)
}

/// Spawns a background thread to run [`warm_gpu_capture_pipelines`], returning the join handle
/// when a new thread was spawned.
///
/// # Errors
///
/// Returns an error string if the OS thread cannot be spawned.
#[cfg(not(target_arch = "wasm32"))]
pub fn spawn_warm_gpu_capture_pipelines()
-> Result<std::thread::JoinHandle<Result<usize, String>>, String> {
    std::thread::Builder::new()
        .name("filmic-gpu-warm".to_string())
        .spawn(warm_gpu_capture_pipelines)
        .map_err(|err| format!("Failed to spawn filmic-gpu-warm thread: {err}"))
}

/// Triggers a single deduplicated non-blocking background warm-up thread across both
/// `configure_gpu_cache_dir` and `prewarm_compute_pipeline_async` when a physical hardware GPU
/// adapter is present (skipping Cargo test binaries so unit tests stay deterministic and `< 1 GB` RSS).
pub(crate) fn spawn_gpu_capture_pipelines_warmup_if_hardware() {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if is_cargo_test_process() {
            return;
        }
        if BACKGROUND_GPU_WARMUP_STARTED
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_ok()
            && let Err(err) = spawn_warm_gpu_capture_pipelines()
        {
            BACKGROUND_GPU_WARMUP_STARTED.store(false, Ordering::Release);
            log::warn!("{err}");
        }
    }
}

#[cfg(any(target_os = "android", target_os = "ios"))]
pub(super) fn spawn_live_preview_variant_compile(
    log_mode: i32,
    lut_enabled: bool,
    tonemap_mode: i32,
    is_raw: i32,
) {
    static IN_FLIGHT: AtomicBool = AtomicBool::new(false);
    if is_gpu_warmup_in_progress()
        || IN_FLIGHT
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
    {
        return;
    }
    if let Err(err) = std::thread::Builder::new()
        .name("filmic-gpu-spec".to_string())
        .spawn(move || {
            struct ClearInFlight;
            impl Drop for ClearInFlight {
                fn drop(&mut self) {
                    IN_FLIGHT.store(false, Ordering::Release);
                }
            }
            let _guard = ClearInFlight;
            if let Some((pipeline, _)) = peek_cached_compute_pipeline()
                && let Err(compile_err) = pipeline.get_or_create_specialized_kernel(
                    log_mode,
                    lut_enabled,
                    tonemap_mode,
                    is_raw,
                )
            {
                log::warn!("Background live-preview variant compile failed: {compile_err}");
            }
        })
    {
        IN_FLIGHT.store(false, Ordering::Release);
        log::warn!("Failed to spawn filmic-gpu-spec thread: {err}");
    }
}

/// Triggers the single deduplicated background GPU pipeline + capture warm-up thread so cold
/// startup renders the first live viewfinder frames immediately on the multi-core SIMD CPU
/// pipeline while Vulkan/Metal shaders compile in the background.
pub(crate) fn prewarm_compute_pipeline_async() {
    spawn_gpu_capture_pipelines_warmup_if_hardware();
}

#[cfg(any(target_os = "android", target_os = "ios"))]
fn peek_cached_compute_pipeline() -> Option<CachedComputePipeline> {
    let guard = COMPUTE_PIPELINE_CACHE
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    match &guard.slot {
        Some(Ok((pipeline, name))) if !pipeline.device().is_lost() => {
            Some((Arc::clone(pipeline), *name))
        }
        _ => None,
    }
}

/// Evicts a lost [`FilmicComputePipeline`] from [`COMPUTE_PIPELINE_CACHE`] (bounded to
/// [`MAX_DEVICE_LOST_RECOVERIES`]) and schedules a warm-cache re-initialization so a transient
/// mobile driver reset never strands the session permanently on the CPU reference pipeline.
fn evict_lost_compute_pipeline(lost: &Arc<FilmicComputePipeline>) -> bool {
    let mut guard = COMPUTE_PIPELINE_CACHE
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    let Some(Ok((cached, backend_name))) = &guard.slot else {
        return false;
    };
    if !Arc::ptr_eq(cached, lost) || !cached.device().is_lost() {
        return false;
    }
    let backend = *backend_name;
    if guard.device_lost_recoveries >= MAX_DEVICE_LOST_RECOVERIES {
        let exhausted = format!(
            "{backend} exceeded device-lost recovery budget ({MAX_DEVICE_LOST_RECOVERIES}); staying on CPU reference pipeline"
        );
        log::warn!("{exhausted}");
        guard.slot = Some(Err(exhausted));
        return false;
    }
    guard.device_lost_recoveries += 1;
    let attempt = guard.device_lost_recoveries;
    guard.slot = None;
    drop(guard);
    #[cfg(not(target_arch = "wasm32"))]
    BACKGROUND_GPU_WARMUP_STARTED.store(false, Ordering::Release);
    log::warn!(
        "{backend} reported VK_ERROR_DEVICE_LOST; evicted poisoned device for warm-cache recovery ({attempt}/{MAX_DEVICE_LOST_RECOVERIES})"
    );
    true
}

/// Non-blocking cross-platform lookup for interactive preview paths (live camera, Film Lab
/// preview scrubbing, loupe drags): never waits on cold GPU device initialization or shader
/// compilation. When cold or recovering from a lost device, triggers
/// [`prewarm_compute_pipeline_async`] in the background and returns `None` immediately so the
/// caller can serve a SIMD/Rayon CPU preview frame with zero frame drop.
#[must_use]
pub(crate) fn try_get_ready_pipeline_or_prewarm_async() -> Option<CachedComputePipeline> {
    let cached = {
        let guard = COMPUTE_PIPELINE_CACHE
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        guard.slot.clone()
    };
    match cached {
        Some(Ok((pipeline, name))) => {
            if pipeline.device().is_lost() {
                if evict_lost_compute_pipeline(&pipeline) {
                    prewarm_compute_pipeline_async();
                }
                None
            } else {
                Some((pipeline, name))
            }
        }
        Some(Err(reason)) => {
            log::debug!("try_get_ready_pipeline_or_prewarm_async using CPU reference: {reason}");
            None
        }
        None => {
            prewarm_compute_pipeline_async();
            None
        }
    }
}

/// Returns the already-initialized GPU compute pipeline without blocking on mobile app startups,
/// or initializes synchronously in tests and on desktop targets.
pub(crate) fn try_get_compute_pipeline() -> Option<CachedComputePipeline> {
    #[cfg(any(target_os = "android", target_os = "ios"))]
    if !is_cargo_test_process() {
        return try_get_ready_pipeline_or_prewarm_async();
    }
    match get_or_init_compute_pipeline() {
        Ok(pair) => Some(pair),
        Err(reason) => {
            log::debug!("try_get_compute_pipeline using CPU reference: {reason}");
            None
        }
    }
}

/// Ensures the shared GPU compute pipeline has finished initializing before executing a still
/// photo capture or Film Lab development job, avoiding cold-start fallback to the CPU reference
/// pipeline while keeping live viewfinder startup non-blocking via [`try_get_compute_pipeline`].
pub(crate) fn ensure_compute_pipeline_ready() {
    if let Err(reason) = get_or_init_compute_pipeline() {
        log::debug!("ensure_compute_pipeline_ready using CPU reference: {reason}");
    }
}

/// Returns the process-wide shared [`gpu_compute::ComputeDevice`] and its backend label so
/// integration benchmarks and multi-pipeline tests reuse the single process-wide Vulkan /
/// `wgpu` device instead of creating a duplicate `VkDevice` in the same process.
#[must_use]
pub fn shared_compute_device() -> Option<(Arc<dyn gpu_compute::ComputeDevice>, &'static str)> {
    match get_or_init_compute_pipeline() {
        Ok((pipeline, name)) => Some((pipeline.device_arc(), name)),
        Err(reason) => {
            log::debug!("shared_compute_device unavailable: {reason}");
            None
        }
    }
}

pub(crate) fn is_hardware_gpu_device(device: &dyn gpu_compute::ComputeDevice) -> bool {
    !matches!(device.caps().kind_hint, gpu_compute::DeviceKindHint::Cpu)
        && !crate::web_preview::plan::is_software_adapter_architecture(device.name())
}

fn create_compute_pipeline_instance() -> Result<CachedComputePipeline, String> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let context_started = crate::constants::Stopwatch::start();
        match gpu_compute::vulkan::Context::builder()
            .shader_bundle_blake3(crate::vulkan::pipeline::filmic_shader_bundle_blake3())
            .build()
        {
            Ok(vk_ctx) => {
                crate::perf_trace::write_log(&format!(
                    "vulkan compute context ready in {:.0} ms (pipeline cache seed: {:?})",
                    context_started.elapsed_ms_f64(),
                    vk_ctx.pipeline_cache_seeded_from()
                ));
                let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(vk_ctx);
                #[cfg(any(target_os = "android", target_os = "ios"))]
                if !is_hardware_gpu_device(device.as_ref()) {
                    let adapter_name = device.name().to_string();
                    return Err(format!(
                        "Skipping software Vulkan adapter '{adapter_name}' on mobile; using CPU reference pipeline"
                    ));
                }
                let kernels_started = crate::constants::Stopwatch::start();
                match FilmicComputePipeline::new(device) {
                    Ok(pipeline) => {
                        let tier0_ms = kernels_started.elapsed_ms_f64();
                        log::info!(
                            "GPU Tier-0 pipeline ready on {VULKAN_COMPUTE_BACKEND} in {tier0_ms:.1} ms ({} shaders)",
                            pipeline.tier0_compiled_shader_count()
                        );
                        crate::perf_trace::write_log(&format!(
                            "core compute kernels ready in {tier0_ms:.0} ms"
                        ));
                        return Ok((Arc::new(pipeline), VULKAN_COMPUTE_BACKEND));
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
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
        {
            let mut wgpu_options = gpu_compute::wgpu::WgpuDeviceOptions::default();
            if let Some(cache_dir) =
                gpu_compute::vulkan::pipeline_cache::pipeline_cache_dir_override()
            {
                wgpu_options = wgpu_options.cache_dir(cache_dir);
            }
            match gpu_compute::wgpu::WgpuDevice::new_with_options(wgpu_options) {
                Ok(wgpu_dev) => {
                    let device: Arc<dyn gpu_compute::ComputeDevice> = Arc::new(wgpu_dev);
                    #[cfg(target_os = "ios")]
                    if !is_hardware_gpu_device(device.as_ref()) {
                        let adapter_name = device.name().to_string();
                        return Err(format!(
                            "Skipping software wgpu adapter '{adapter_name}' on mobile; using CPU reference pipeline"
                        ));
                    }
                    let kernels_started = crate::constants::Stopwatch::start();
                    match FilmicComputePipeline::new(device) {
                        Ok(pipeline) => {
                            let tier0_ms = kernels_started.elapsed_ms_f64();
                            log::info!(
                                "GPU Tier-0 pipeline ready on {WGPU_COMPUTE_BACKEND} in {tier0_ms:.1} ms ({} shaders)",
                                pipeline.tier0_compiled_shader_count()
                            );
                            crate::perf_trace::write_log(&format!(
                                "wgpu core compute kernels ready in {tier0_ms:.0} ms"
                            ));
                            return Ok((Arc::new(pipeline), WGPU_COMPUTE_BACKEND));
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
    }
    Err("No synchronous GPU ComputeDevice available; using CPU reference pipeline".to_string())
}

/// Lazily initialized GPU compute pipeline (Vulkan first, then wgpu) and its backend name,
/// automatically recovering from transient `VK_ERROR_DEVICE_LOST` up to
/// [`MAX_DEVICE_LOST_RECOVERIES`] times.
///
/// # Errors
///
/// Returns the reason when no GPU compute device is available.
pub(crate) fn get_or_init_compute_pipeline() -> Result<CachedComputePipeline, String> {
    {
        let guard = COMPUTE_PIPELINE_CACHE
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        match &guard.slot {
            Some(Ok((pipeline, name))) if !pipeline.device().is_lost() => {
                return Ok((Arc::clone(pipeline), *name));
            }
            Some(Err(reason)) => return Err(reason.clone()),
            Some(Ok(_)) | None => {}
        }
    }
    let _init_guard = COMPUTE_PIPELINE_INIT_LOCK
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let existing_lost = {
        let guard = COMPUTE_PIPELINE_CACHE
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        match &guard.slot {
            Some(Ok((pipeline, name))) => {
                if !pipeline.device().is_lost() {
                    return Ok((Arc::clone(pipeline), *name));
                }
                Some(Arc::clone(pipeline))
            }
            Some(Err(reason)) => return Err(reason.clone()),
            None => None,
        }
    };
    if let Some(lost) = existing_lost
        && !evict_lost_compute_pipeline(&lost)
    {
        let guard = COMPUTE_PIPELINE_CACHE
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(Err(reason)) = &guard.slot {
            return Err(reason.clone());
        }
    }
    let initialized = create_compute_pipeline_instance();
    let mut guard = COMPUTE_PIPELINE_CACHE
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    guard.slot = Some(initialized.clone());
    initialized
}
