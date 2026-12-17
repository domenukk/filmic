//! Re-exports 4-phase sensor linearization, `OpcodeList2` evaluation, noise-profiled top-2
//! trimmed hot-pixel filtering, and 3-pass cube-root Opposed Highlight Reconstruction from
//! [`raw_develop`], plus noise-parameterized GPU/CPU dispatch helpers.

#[cfg(target_arch = "wasm32")]
use gpu_compute::DeviceError;
pub use raw_develop::{
    BayerPrepareHlreconConfig, BayerPrepareHlreconUniforms, cpu_prepare_and_hlrecon_bayer,
    rawloader_rgbg_to_phase_slots,
};

use crate::gpu_compute_pipeline::FilmicComputePipeline;

/// Executes [`cpu_prepare_and_hlrecon_bayer`] with explicit `(noise_a, noise_b)` sensor noise
/// parameters for Pass-0 hot-pixel outlier scaling.
#[must_use]
pub fn cpu_prepare_and_hlrecon_bayer_with_noise(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    noise_ab: (f32, f32),
) -> Vec<f32> {
    cfg.prepare_cpu_with_noise(samples, noise_ab)
}

/// Executes [`cpu_prepare_and_hlrecon_bayer`] with explicit `(noise_a, noise_b)` sensor noise
/// parameters and Pass-0 defective-pixel threshold multiplier `dpc_scale`.
#[must_use]
pub fn cpu_prepare_and_hlrecon_bayer_with_noise_and_dpc(
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    noise_ab: (f32, f32),
    dpc_scale: f32,
) -> Vec<f32> {
    cfg.prepare_cpu_with_noise_and_dpc(samples, noise_ab, dpc_scale)
}

/// Dispatches 3-pass `bayer_prepare_and_hlrecon.tmpl.wgsl` on `pipeline` with explicit
/// `(noise_a, noise_b)` sensor noise parameters for Pass-0 hot-pixel outlier scaling (including
/// strip-tiled execution when `cfa_f32` exceeds `effective_max_storage_binding_bytes`).
///
/// # Errors
///
/// Returns [`gpu_compute::DeviceError`] if dimensions are invalid, synchronous readback is
/// unsupported (`wasm32`), or GPU buffer allocation/dispatch fails.
pub fn gpu_prepare_and_hlrecon_bayer_with_noise(
    pipeline: &FilmicComputePipeline,
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    noise_ab: (f32, f32),
) -> gpu_compute::Result<Vec<f32>> {
    gpu_prepare_and_hlrecon_bayer_with_noise_and_dpc(pipeline, cfg, samples, Some(noise_ab), 1.0)
}

/// Dispatches 3-pass `bayer_prepare_and_hlrecon.tmpl.wgsl` on `pipeline` with optional explicit
/// `(noise_a, noise_b)` and Pass-0 defective-pixel threshold multiplier `dpc_scale`.
///
/// # Errors
///
/// Returns [`gpu_compute::DeviceError`] if dimensions are invalid, synchronous readback is
/// unsupported (`wasm32`), or GPU buffer allocation/dispatch fails.
pub fn gpu_prepare_and_hlrecon_bayer_with_noise_and_dpc(
    pipeline: &FilmicComputePipeline,
    cfg: &BayerPrepareHlreconConfig<'_>,
    samples: &[u16],
    noise_ab: Option<(f32, f32)>,
    dpc_scale: f32,
) -> gpu_compute::Result<Vec<f32>> {
    #[cfg(target_arch = "wasm32")]
    {
        let (w, h) = (cfg.width, cfg.height);
        let noise_bad = noise_ab.is_some_and(|(a, b)| !a.is_finite() && !b.is_finite());
        if w == 0
            || h == 0
            || samples.len() < w.saturating_mul(h)
            || noise_bad
            || !dpc_scale.is_finite()
            || pipeline.effective_max_storage_binding_bytes() == 0
        {
            return Err(DeviceError::Backend {
                message: format!("Invalid Bayer dimensions or sample length: {w}x{h}"),
            });
        }
        Err(DeviceError::Unsupported(
            "synchronous GPU readback is unavailable on wasm32".to_owned(),
        ))
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        pipeline.prepare_and_hlrecon_bayer_with_noise_dpc_and_limit(
            cfg,
            samples,
            noise_ab,
            dpc_scale,
            pipeline.effective_max_storage_binding_bytes(),
        )
    }
}
