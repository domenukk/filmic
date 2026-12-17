//! GPU execution and lazy `O(1)` reusable scratch buffer pool (`CachedLocalLaplacianScratch`) for
//! `src/shaders/local_laplacian.tmpl.wgsl` (clean-room Paris–Hasinoff–Kautz / Aubry Fast Local
//! Laplacian Pyramid with `K = 8` streaming reference nodes, multi-band detail sliders, and
//! halo-free shadow/highlight remapping).

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use gpu_compute::{CommandStream, ComputeDevice, ComputeKernel, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline, scene_linear::rgba_f32_to_rgb_f32_unbounded,
    scratch::InvalidateStreamsOnError,
};
use crate::{
    color_science::{
        LLAP_MAX_LEVELS, LLAP_REF_NODES, LocalLaplacianStageConfig, LocalLaplacianUniforms,
        MultiscalePyramidDomain, NegativeScanConfig, compute_llap_level_dims,
    },
    constants::RGB_CHANNELS,
    gpu_compute_kernels::{OPAQUE_ALPHA, RgbaPixel, embedded},
    recipe::LocalLaplacianConfig,
    shaders::compile_tier1_local_laplacian_stage,
    tiling::requires_tiling,
};

const PASS_COUNT: usize = 8;
const LAP_BAND_COUNT: usize = LLAP_MAX_LEVELS - 1;

const _: () = {
    embedded::local_laplacian::assert_push_constants::<LocalLaplacianUniforms>();
};

/// Lazily compiled prebaked SPIR-V kernel table for `local_laplacian.tmpl.wgsl` (`PASS_MODE = 0..=7`).
pub(crate) struct LocalLaplacianKernels {
    slots: [OnceLock<Arc<dyn ComputeKernel>>; PASS_COUNT],
    compile_lock: Mutex<()>,
}

impl std::fmt::Debug for LocalLaplacianKernels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LocalLaplacianKernels")
            .finish_non_exhaustive()
    }
}

impl LocalLaplacianKernels {
    pub(crate) fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| OnceLock::new()),
            compile_lock: Mutex::new(()),
        }
    }

    pub(crate) fn kernel(
        &self,
        device: &dyn ComputeDevice,
        pass_mode: usize,
    ) -> Result<&Arc<dyn ComputeKernel>> {
        let Some(slot) = self.slots.get(pass_mode) else {
            return Err(DeviceError::Backend {
                message: format!("Invalid local_laplacian pass_mode {pass_mode}"),
            });
        };
        if let Some(k) = slot.get() {
            return Ok(k);
        }
        let _guard = self
            .compile_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(k) = slot.get() {
            return Ok(k);
        }
        let mode_i32 = i32::try_from(pass_mode).unwrap_or(0);
        let compiled = compile_tier1_local_laplacian_stage(device, mode_i32)?;
        crate::shaders::mark_pipeline_cache_dirty();
        Ok(slot.get_or_init(|| compiled))
    }
}

fn level_caps_for_dims((width, height): (u32, u32)) -> [usize; LLAP_MAX_LEVELS] {
    let (_, dims) = compute_llap_level_dims(width.max(1), height.max(1));
    std::array::from_fn(|lvl| {
        let (dw, dh) = dims[lvl];
        (dw as usize).saturating_mul(dh as usize).max(1)
    })
}

fn alloc_f32_pyramid(
    device: &Arc<dyn ComputeDevice>,
    caps: [usize; LLAP_MAX_LEVELS],
) -> Result<[TypedBuffer<f32>; LLAP_MAX_LEVELS]> {
    Ok([
        TypedBuffer::<f32>::storage(device, caps[0])?,
        TypedBuffer::<f32>::storage(device, caps[1])?,
        TypedBuffer::<f32>::storage(device, caps[2])?,
        TypedBuffer::<f32>::storage(device, caps[3])?,
        TypedBuffer::<f32>::storage(device, caps[4])?,
        TypedBuffer::<f32>::storage(device, caps[5])?,
    ])
}

fn alloc_f32_bands(
    device: &Arc<dyn ComputeDevice>,
    caps: [usize; LLAP_MAX_LEVELS],
) -> Result<[TypedBuffer<f32>; LAP_BAND_COUNT]> {
    Ok([
        TypedBuffer::<f32>::storage(device, caps[0])?,
        TypedBuffer::<f32>::storage(device, caps[1])?,
        TypedBuffer::<f32>::storage(device, caps[2])?,
        TypedBuffer::<f32>::storage(device, caps[3])?,
        TypedBuffer::<f32>::storage(device, caps[4])?,
    ])
}

fn alloc_vec2_pyramid(
    device: &Arc<dyn ComputeDevice>,
    caps: [usize; LLAP_MAX_LEVELS],
) -> Result<[TypedBuffer<[f32; 2]>; LLAP_MAX_LEVELS]> {
    Ok([
        TypedBuffer::<[f32; 2]>::storage(device, caps[0])?,
        TypedBuffer::<[f32; 2]>::storage(device, caps[1])?,
        TypedBuffer::<[f32; 2]>::storage(device, caps[2])?,
        TypedBuffer::<[f32; 2]>::storage(device, caps[3])?,
        TypedBuffer::<[f32; 2]>::storage(device, caps[4])?,
        TypedBuffer::<[f32; 2]>::storage(device, caps[5])?,
    ])
}

fn default_stage_config() -> LocalLaplacianStageConfig {
    LocalLaplacianStageConfig {
        domain: MultiscalePyramidDomain::Linear,
        luma_weights: [0.0; RGB_CHANNELS],
        params: LocalLaplacianConfig::default(),
        negative_scan: NegativeScanConfig::DISABLED,
    }
}

/// Reusable GPU storage scratch for `local_laplacian.tmpl.wgsl` (`0 B` when off, zero UBOs).
pub(crate) struct CachedLocalLaplacianScratch {
    pub(crate) capacity: usize,
    pub(crate) level_caps: [usize; LLAP_MAX_LEVELS],
    pub(crate) active: bool,
    pub(crate) active_levels: usize,
    pub(crate) has_tone: bool,
    pub(crate) neg_scan_applied: bool,
    stage_cfg: LocalLaplacianStageConfig,
    pub(crate) standalone_in_buf: Option<TypedBuffer<RgbaPixel>>,
    pub(crate) out_buf: TypedBuffer<RgbaPixel>,
    lin_buf: TypedBuffer<RgbaPixel>,
    g_raw_buf: TypedBuffer<[f32; 2]>,
    g_pyr: [TypedBuffer<f32>; LLAP_MAX_LEVELS],
    g_base_pyr: Option<[TypedBuffer<f32>; LLAP_MAX_LEVELS]>,
    l_out: [TypedBuffer<f32>; LAP_BAND_COUNT],
    rem_pyr: [TypedBuffer<[f32; 2]>; LLAP_MAX_LEVELS],
    collapse_ping: TypedBuffer<f32>,
    collapse_pong: TypedBuffer<f32>,
    dummy_f32: TypedBuffer<f32>,
}

impl CachedLocalLaplacianScratch {
    pub(crate) fn allocate_for_dims(
        device: &Arc<dyn ComputeDevice>,
        dims: (u32, u32),
        need_tone: bool,
    ) -> Result<Self> {
        let caps = level_caps_for_dims(dims);
        let g_base_pyr = if need_tone {
            Some(alloc_f32_pyramid(device, caps)?)
        } else {
            None
        };
        Ok(Self {
            capacity: caps[0],
            level_caps: caps,
            active: false,
            active_levels: 1,
            has_tone: false,
            neg_scan_applied: false,
            stage_cfg: default_stage_config(),
            standalone_in_buf: None,
            out_buf: TypedBuffer::<RgbaPixel>::storage(device, caps[0])?,
            lin_buf: TypedBuffer::<RgbaPixel>::storage(device, caps[0])?,
            g_raw_buf: TypedBuffer::<[f32; 2]>::storage(device, caps[0])?,
            g_pyr: alloc_f32_pyramid(device, caps)?,
            g_base_pyr,
            l_out: alloc_f32_bands(device, caps)?,
            rem_pyr: alloc_vec2_pyramid(device, caps)?,
            collapse_ping: TypedBuffer::<f32>::storage(device, caps[0])?,
            collapse_pong: TypedBuffer::<f32>::storage(device, caps[1])?,
            dummy_f32: TypedBuffer::<f32>::storage(device, 1)?,
        })
    }

    pub(crate) fn ensure_capacity(
        &mut self,
        device: &Arc<dyn ComputeDevice>,
        dims: (u32, u32),
        need_tone: bool,
    ) -> Result<bool> {
        let req = level_caps_for_dims(dims);
        let need_grow = self.level_caps.iter().zip(&req).any(|(&cur, &r)| cur < r);
        if need_grow {
            let next: [usize; LLAP_MAX_LEVELS] =
                std::array::from_fn(|lvl| self.level_caps[lvl].max(req[lvl]));
            self.standalone_in_buf = None;
            self.out_buf = TypedBuffer::<RgbaPixel>::storage(device, next[0])?;
            self.lin_buf = TypedBuffer::<RgbaPixel>::storage(device, next[0])?;
            self.g_raw_buf = TypedBuffer::<[f32; 2]>::storage(device, next[0])?;
            self.g_pyr = alloc_f32_pyramid(device, next)?;
            self.g_base_pyr = if need_tone {
                Some(alloc_f32_pyramid(device, next)?)
            } else {
                None
            };
            self.l_out = alloc_f32_bands(device, next)?;
            self.rem_pyr = alloc_vec2_pyramid(device, next)?;
            self.collapse_ping = TypedBuffer::<f32>::storage(device, next[0])?;
            self.collapse_pong = TypedBuffer::<f32>::storage(device, next[1])?;
            self.capacity = next[0];
            self.level_caps = next;
            return Ok(true);
        }
        if need_tone && self.g_base_pyr.is_none() {
            self.g_base_pyr = Some(alloc_f32_pyramid(device, self.level_caps)?);
            return Ok(true);
        }
        Ok(false)
    }

    pub(crate) fn write_uniforms(
        &mut self,
        (width, height): (u32, u32),
        cfg: &LocalLaplacianStageConfig,
    ) {
        self.active = cfg.is_active();
        self.has_tone = cfg.has_tone_remap();
        self.neg_scan_applied = self.active && cfg.negative_scan.enabled;
        self.stage_cfg = *cfg;
        if !self.active {
            self.active_levels = 1;
            return;
        }
        let (num_levels, _) = compute_llap_level_dims(width, height);
        self.active_levels = num_levels;
    }
}

impl FilmicComputePipeline {
    pub(crate) fn trim_local_laplacian_scratch(&self) -> bool {
        let max_retained = self.max_retained_scratch_pixels();
        let mut guard = self
            .local_laplacian_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if guard.as_ref().is_some_and(|s| s.capacity > max_retained) {
            *guard = None;
            return true;
        }
        false
    }

    pub(super) fn prepare_local_laplacian_scratch_slot(
        &self,
        slot: &mut Option<CachedLocalLaplacianScratch>,
        src_dims: (u32, u32),
        cfg: &LocalLaplacianStageConfig,
    ) -> Result<bool> {
        if !cfg.is_active() {
            if let Some(sc) = slot.as_mut() {
                sc.active = false;
                sc.neg_scan_applied = false;
            }
            return Ok(false);
        }
        let _validated = Self::calculate_pixel_count(src_dims.0, src_dims.1)?;
        if let Some(sc) = slot.as_mut() {
            if sc.ensure_capacity(&self.device, src_dims, cfg.has_tone_remap())? {
                self.invalidate_command_streams();
            }
        } else {
            *slot = Some(CachedLocalLaplacianScratch::allocate_for_dims(
                &self.device,
                src_dims,
                cfg.has_tone_remap(),
            )?);
        }
        if let Some(sc) = slot.as_mut() {
            sc.write_uniforms(src_dims, cfg);
            return Ok(sc.neg_scan_applied);
        }
        Ok(false)
    }

    fn record_llap_node_streaming(
        &self,
        stream: &mut CommandStream,
        dims: [(u32, u32); LLAP_MAX_LEVELS],
        num_levels: usize,
        sc: &CachedLocalLaplacianScratch,
    ) -> Result<()> {
        let dev = self.device.as_ref();
        let k3 = self.local_laplacian_kernels.kernel(dev, 3)?;
        let k4 = self.local_laplacian_kernels.kernel(dev, 4)?;
        let k5 = self.local_laplacian_kernels.kernel(dev, 5)?;
        let num_bands = num_levels.saturating_sub(1);
        let cfg = &sc.stage_cfg;

        for node_k in 0..LLAP_REF_NODES {
            let k_u32 = u32::try_from(node_k).unwrap_or(0);
            let remap_pc = cfg.to_gpu_uniforms(dims[0], dims[0], k_u32, 0);
            stream.dispatch_pushed(
                k3.as_ref(),
                k3.grid(dims[0].0, dims[0].1),
                &[&sc.g_pyr[0], &sc.rem_pyr[0]],
                &remap_pc,
            )?;
            stream.barrier_compute()?;
            for lvl in 1..num_levels {
                let (dw, dh) = dims[lvl];
                let ds_pc = cfg.to_gpu_uniforms(dims[lvl - 1], dims[lvl], 0, lvl);
                stream.dispatch_pushed(
                    k4.as_ref(),
                    k4.grid(dw, dh),
                    &[&sc.rem_pyr[lvl - 1], &sc.rem_pyr[lvl]],
                    &ds_pc,
                )?;
                stream.barrier_compute()?;
            }
            for lvl in 0..num_bands {
                let (dw, dh) = dims[lvl];
                let acc_pc = cfg.to_gpu_uniforms(dims[lvl + 1], dims[lvl], k_u32, lvl);
                stream.dispatch_pushed(
                    k5.as_ref(),
                    k5.grid(dw, dh),
                    &[
                        &sc.g_pyr[lvl],
                        &sc.rem_pyr[lvl],
                        &sc.rem_pyr[lvl + 1],
                        &sc.l_out[lvl],
                    ],
                    &acc_pc,
                )?;
            }
            stream.barrier_compute()?;
        }
        Ok(())
    }

    fn record_llap_collapse<'a>(
        &self,
        stream: &mut CommandStream,
        dims: [(u32, u32); LLAP_MAX_LEVELS],
        num_levels: usize,
        sc: &'a CachedLocalLaplacianScratch,
    ) -> Result<&'a TypedBuffer<f32>> {
        let num_bands = num_levels.saturating_sub(1);
        if num_bands == 0 {
            return Ok(match (sc.has_tone, sc.g_base_pyr.as_ref()) {
                (true, Some(arr)) => &arr[0],
                _ => &sc.g_pyr[0],
            });
        }
        let k6 = self
            .local_laplacian_kernels
            .kernel(self.device.as_ref(), 6)?;
        let top = num_levels - 1;
        let top_base = match (sc.has_tone, sc.g_base_pyr.as_ref()) {
            (true, Some(arr)) => &arr[top],
            _ => &sc.g_pyr[top],
        };
        for lvl in (0..top).rev() {
            let coarse = if lvl == top - 1 {
                top_base
            } else if (lvl + 1).is_multiple_of(2) {
                &sc.collapse_ping
            } else {
                &sc.collapse_pong
            };
            let dst = if lvl.is_multiple_of(2) {
                &sc.collapse_ping
            } else {
                &sc.collapse_pong
            };
            let (dw, dh) = dims[lvl];
            let lap_pc = sc
                .stage_cfg
                .to_gpu_uniforms(dims[lvl + 1], dims[lvl], 0, lvl);
            stream.dispatch_pushed(
                k6.as_ref(),
                k6.grid(dw, dh),
                &[coarse, &sc.l_out[lvl], dst],
                &lap_pc,
            )?;
            stream.barrier_compute()?;
        }
        Ok(&sc.collapse_ping)
    }

    /// Records all Fast Local Laplacian Pyramid passes into a single [`CommandStream`], reading
    /// `src_rgba` (`width × height`) and writing the reconstructed plane into `sc.out_buf`.
    pub(crate) fn record_local_laplacian(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        src_rgba: &TypedBuffer<RgbaPixel>,
        sc: &CachedLocalLaplacianScratch,
    ) -> Result<()> {
        if !sc.active {
            return Ok(());
        }
        let dev = self.device.as_ref();
        let k0 = self.local_laplacian_kernels.kernel(dev, 0)?;
        let k1 = self.local_laplacian_kernels.kernel(dev, 1)?;
        let k2 = self.local_laplacian_kernels.kernel(dev, 2)?;
        let k7 = self.local_laplacian_kernels.kernel(dev, 7)?;

        let cfg = &sc.stage_cfg;
        let (num_levels, dims) = compute_llap_level_dims(width, height);
        let extract_pc = cfg.to_gpu_uniforms(dims[0], dims[0], 0, 0);
        let g_base0 = match (sc.has_tone, sc.g_base_pyr.as_ref()) {
            (true, Some(arr)) => &arr[0],
            _ => &sc.dummy_f32,
        };

        stream.dispatch_pushed(
            k0.as_ref(),
            k0.grid(dims[0].0, dims[0].1),
            &[src_rgba, &sc.g_pyr[0], g_base0, &sc.g_raw_buf, &sc.lin_buf],
            &extract_pc,
        )?;
        stream.barrier_compute()?;

        for lvl in 1..num_levels {
            let (dw, dh) = dims[lvl];
            let ds_pc = cfg.to_gpu_uniforms(dims[lvl - 1], dims[lvl], 0, lvl);
            stream.dispatch_pushed(
                k1.as_ref(),
                k1.grid(dw, dh),
                &[&sc.g_pyr[lvl - 1], &sc.g_pyr[lvl]],
                &ds_pc,
            )?;
            if sc.has_tone
                && let Some(ref base_pyr) = sc.g_base_pyr
            {
                stream.dispatch_pushed(
                    k1.as_ref(),
                    k1.grid(dw, dh),
                    &[&base_pyr[lvl - 1], &base_pyr[lvl]],
                    &ds_pc,
                )?;
            }
            stream.barrier_compute()?;
        }

        let num_bands = num_levels.saturating_sub(1);
        if num_bands > 0 {
            for lvl in 0..num_bands {
                let (dw, dh) = dims[lvl];
                let lap_pc = cfg.to_gpu_uniforms(dims[lvl + 1], dims[lvl], 0, lvl);
                stream.dispatch_pushed(
                    k2.as_ref(),
                    k2.grid(dw, dh),
                    &[&sc.g_pyr[lvl], &sc.g_pyr[lvl + 1], &sc.l_out[lvl]],
                    &lap_pc,
                )?;
            }
            stream.barrier_compute()?;
            self.record_llap_node_streaming(stream, dims, num_levels, sc)?;
        }

        let g_rec = self.record_llap_collapse(stream, dims, num_levels, sc)?;
        stream.dispatch_pushed(
            k7.as_ref(),
            k7.grid(dims[0].0, dims[0].1),
            &[&sc.lin_buf, &sc.g_raw_buf, &sc.g_pyr[0], g_rec, &sc.out_buf],
            &extract_pc,
        )?;
        stream.barrier_compute()
    }

    /// Standalone GPU execution of `local_laplacian.tmpl.wgsl` on an unquantized `[f32; 3]` plane
    /// (`0-ULP` pass-through when inactive).
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if dimensions/slice lengths are invalid or GPU execution fails.
    pub fn apply_local_laplacian_f32(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        cfg: &LocalLaplacianStageConfig,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if rgb_plane.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Local Laplacian plane too short: {} pixels for {width}x{height} (need {pixel_count})",
                    rgb_plane.len()
                ),
            });
        }
        if !cfg.is_active() {
            return Ok(rgb_plane[..pixel_count].to_vec());
        }
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return Err(DeviceError::Backend {
                message: format!(
                    "Local Laplacian plane {width}x{height} exceeds single binding limit"
                ),
            });
        }

        let mut err_inv = InvalidateStreamsOnError::armed(self);
        let taken = self
            .local_laplacian_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let mut sc = match taken {
            Some(mut existing) => {
                if existing.ensure_capacity(&self.device, (width, height), cfg.has_tone_remap())? {
                    self.invalidate_command_streams();
                }
                existing
            }
            None => CachedLocalLaplacianScratch::allocate_for_dims(
                &self.device,
                (width, height),
                cfg.has_tone_remap(),
            )?,
        };
        if sc.standalone_in_buf.is_none() {
            sc.standalone_in_buf = Some(TypedBuffer::<RgbaPixel>::storage(
                &self.device,
                sc.capacity,
            )?);
        }
        sc.write_uniforms((width, height), cfg);
        err_inv.disarm();

        let exec_res = (|| -> Result<Vec<[f32; RGB_CHANNELS]>> {
            let Some(ref in_buf) = sc.standalone_in_buf else {
                return Err(DeviceError::Backend {
                    message: "standalone_in_buf missing in local laplacian scratch".to_owned(),
                });
            };
            in_buf.with_mut_slice(|dst| {
                for (d, &[r, g, b]) in dst[..pixel_count]
                    .iter_mut()
                    .zip(rgb_plane[..pixel_count].iter())
                {
                    *d = [r, g, b, OPAQUE_ALPHA];
                }
            })?;
            let mut stream = self.acquire_recording_stream()?;
            self.record_local_laplacian(&mut stream, (width, height), in_buf, &sc)?;
            self.submit_and_return_stream(stream)?;
            sc.out_buf
                .with_slice(|px| rgba_f32_to_rgb_f32_unbounded(&px[..pixel_count]))
        })();

        let evicted = self
            .local_laplacian_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(sc);
        if evicted.is_some() {
            self.invalidate_command_streams();
        }
        self.trim_scratch_buffers();
        exec_res
    }
}
