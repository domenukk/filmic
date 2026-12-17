//! GPU execution and lazy `O(1)` reusable scratch buffer pool (`CachedGuidedDehazeScratch`) for
//! `src/shaders/guided_dehaze.tmpl.wgsl` (Dark-Channel Patch-Min + He–Sun–Tang `O(N)` Guided-Filter
//! Dehaze, atmospheric fog synthesis, and oriented Beer–Lambert graduated ND filter).

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bytemuck::Zeroable;
use gpu_compute::{
    CommandStream, ComputeDevice, ComputeKernel, DeviceError, Dispatch, Result, TypedBuffer,
};

use super::{
    FilmicComputePipeline, scene_linear::rgba_f32_to_rgb_f32_unbounded,
    scratch::InvalidateStreamsOnError,
};
use crate::{
    color_science::{GuidedDehazeStageConfig, GuidedDehazeUniforms},
    constants::RGB_CHANNELS,
    gpu_compute_kernels::{OPAQUE_ALPHA, RgbaPixel, embedded},
    shaders::compile_tier1_guided_dehaze_stage,
    tiling::requires_tiling,
};

const PASS_COUNT: usize = 8;
const UBO_SLOT_COUNT: usize = 5;
const AIRLIGHT_TOTAL_WORDS: usize = 3080;
const AIRLIGHT_CLEAR_WG_COUNT: u32 = 25; // ceil(3080 / 128)
const F32_EXPONENT_BIAS: u32 = 127;
const F32_MANTISSA_BITS: u32 = 23;
const F32_MANTISSA_MASK: u32 = (1 << F32_MANTISSA_BITS) - 1;
const F32_IMPLICIT_BIT: u32 = 1 << F32_MANTISSA_BITS;
const PACKED_DIM_MASK: u32 = 0xFFFF;
const PACKED_DIM_HEIGHT_SHIFT: u32 = 16;

#[inline]
pub(super) fn round_nonneg_f32_to_u32(val: f32) -> u32 {
    if !val.is_finite() || val < 0.5 {
        return 0;
    }
    let bits = val.round().to_bits();
    let biased_exp = (bits >> F32_MANTISSA_BITS) & 0xFF;
    if biased_exp < F32_EXPONENT_BIAS {
        return 0;
    }
    let exp = biased_exp - F32_EXPONENT_BIAS;
    if exp >= u32::BITS {
        return u32::MAX;
    }
    let sig = (bits & F32_MANTISSA_MASK) | F32_IMPLICIT_BIT;
    if exp >= F32_MANTISSA_BITS {
        sig.checked_shl(exp - F32_MANTISSA_BITS).unwrap_or(u32::MAX)
    } else {
        sig >> (F32_MANTISSA_BITS - exp)
    }
}

/// Extracts `(src_origin, full_dims)` from `FilmSimUniforms` for pre-grade scene-linear stages.
#[inline]
#[must_use]
pub(super) fn extract_stage_geometry(
    u: &crate::gpu_compute_kernels::FilmSimUniforms,
    src_dims: (u32, u32),
) -> ((u32, u32), (u32, u32)) {
    let origin = if u.packed_src_dims != 0 {
        (
            round_nonneg_f32_to_u32(u.src_origin_x),
            round_nonneg_f32_to_u32(u.src_origin_y),
        )
    } else {
        (
            round_nonneg_f32_to_u32(u.tile_offset_x),
            round_nonneg_f32_to_u32(u.tile_offset_y),
        )
    };
    let full_dims = if u.packed_full_dims != 0 {
        let fw = u.packed_full_dims & PACKED_DIM_MASK;
        let fh = (u.packed_full_dims >> PACKED_DIM_HEIGHT_SHIFT) & PACKED_DIM_MASK;
        if fw > 0 && fh > 0 { (fw, fh) } else { src_dims }
    } else {
        src_dims
    };
    (origin, full_dims)
}

const _: () = assert!(
    size_of::<GuidedDehazeUniforms>() == size_of::<embedded::guided_dehaze::GuidedDehazeUniforms>(),
    "GuidedDehazeUniforms size must match wgsl-tmpl reflection"
);

/// Lazily compiled prebaked SPIR-V kernel table for `guided_dehaze.tmpl.wgsl` (`PASS_MODE = 0..=7`).
pub(crate) struct GuidedDehazeKernels {
    slots: [OnceLock<Arc<dyn ComputeKernel>>; PASS_COUNT],
    compile_lock: Mutex<()>,
}

impl std::fmt::Debug for GuidedDehazeKernels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GuidedDehazeKernels")
            .finish_non_exhaustive()
    }
}

impl GuidedDehazeKernels {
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
                message: format!("Invalid guided_dehaze pass_mode {pass_mode}"),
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
        let compiled = compile_tier1_guided_dehaze_stage(device, mode_i32)?;
        crate::shaders::mark_pipeline_cache_dirty();
        Ok(slot.get_or_init(|| compiled))
    }
}

struct DehazeWorkBuffers {
    sub_capacity: usize,
    sub_lin: TypedBuffer<RgbaPixel>,
    work_a: TypedBuffer<RgbaPixel>,
    work_b: TypedBuffer<RgbaPixel>,
    scalar_buf: TypedBuffer<f32>,
    airlight_buf: TypedBuffer<u32>,
}

impl DehazeWorkBuffers {
    fn allocate(device: &Arc<dyn ComputeDevice>, sub_capacity: usize) -> Result<Self> {
        let cap = sub_capacity.max(1);
        Ok(Self {
            sub_capacity: cap,
            sub_lin: TypedBuffer::<RgbaPixel>::storage(device, cap)?,
            work_a: TypedBuffer::<RgbaPixel>::storage(device, cap)?,
            work_b: TypedBuffer::<RgbaPixel>::storage(device, cap)?,
            scalar_buf: TypedBuffer::<f32>::storage(device, cap)?,
            airlight_buf: TypedBuffer::<u32>::storage(device, AIRLIGHT_TOTAL_WORDS)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GuidedDehazeRunMode {
    GradNdOnly,
    Fog { estimate_airlight: bool },
    PositiveDehaze { estimate_airlight: bool },
}

impl GuidedDehazeRunMode {
    const fn has_dehaze(self) -> bool {
        !matches!(self, Self::GradNdOnly)
    }

    const fn needs_airlight_estimation(self) -> bool {
        matches!(
            self,
            Self::Fog {
                estimate_airlight: true
            } | Self::PositiveDehaze {
                estimate_airlight: true
            }
        )
    }

    const fn is_positive_dehaze(self) -> bool {
        matches!(self, Self::PositiveDehaze { .. })
    }
}

/// Reusable GPU storage and uniform scratch for `guided_dehaze.tmpl.wgsl`.
///
/// Allocates only `out_buf` when solely `grad_nd` is active and sizes `dehaze_work` to the
/// subsampled `ceil(w/4) × ceil(h/4)` Fast Guided Filter grid (`16×` smaller per buffer on
/// frames `>= 64 px`, `0 B` VRAM when inactive).
pub(crate) struct CachedGuidedDehazeScratch {
    pub(crate) capacity: usize,
    pub(crate) active: bool,
    run_mode: GuidedDehazeRunMode,
    sub_dims: (u32, u32),
    sub_guided_radius: u32,
    pub(crate) num_reduce_wgs: u32,
    pub(crate) neg_scan_applied: bool,
    pub(crate) standalone_in_buf: Option<TypedBuffer<RgbaPixel>>,
    pub(crate) out_buf: TypedBuffer<RgbaPixel>,
    dummy_rgba: TypedBuffer<RgbaPixel>,
    dummy_scalar: TypedBuffer<f32>,
    dummy_airlight: TypedBuffer<u32>,
    dehaze_work: Option<DehazeWorkBuffers>,
    ubo_slots: [TypedBuffer<GuidedDehazeUniforms>; UBO_SLOT_COUNT],
}

fn default_zero_ubo() -> GuidedDehazeUniforms {
    let mut u = GuidedDehazeUniforms::zeroed();
    u.dims_and_flags = [1, 1, 0, 0];
    u
}

impl CachedGuidedDehazeScratch {
    pub(crate) fn allocate_for_pixels(
        device: &Arc<dyn ComputeDevice>,
        pixel_count: usize,
        sub_pixel_count: Option<usize>,
    ) -> Result<Self> {
        let cap = pixel_count.max(1);
        let init = default_zero_ubo();
        let ubo_slots = [
            TypedBuffer::uniform_from(device, &[init])?,
            TypedBuffer::uniform_from(device, &[init])?,
            TypedBuffer::uniform_from(device, &[init])?,
            TypedBuffer::uniform_from(device, &[init])?,
            TypedBuffer::uniform_from(device, &[init])?,
        ];
        let dehaze_work = match sub_pixel_count {
            Some(sub_cap) => Some(DehazeWorkBuffers::allocate(device, sub_cap)?),
            None => None,
        };
        Ok(Self {
            capacity: cap,
            active: false,
            run_mode: GuidedDehazeRunMode::GradNdOnly,
            sub_dims: (1, 1),
            sub_guided_radius: 0,
            num_reduce_wgs: 1,
            neg_scan_applied: false,
            standalone_in_buf: None,
            out_buf: TypedBuffer::<RgbaPixel>::storage(device, cap)?,
            dummy_rgba: TypedBuffer::<RgbaPixel>::storage(device, 1)?,
            dummy_scalar: TypedBuffer::<f32>::storage(device, 1)?,
            dummy_airlight: TypedBuffer::<u32>::storage(device, 1)?,
            dehaze_work,
            ubo_slots,
        })
    }

    pub(crate) fn ensure_capacity(
        &mut self,
        device: &Arc<dyn ComputeDevice>,
        pixel_count: usize,
        sub_pixel_count: Option<usize>,
    ) -> Result<bool> {
        let req = pixel_count.max(1);
        let mut reallocated = false;
        if self.capacity < req {
            self.standalone_in_buf = None;
            self.out_buf = TypedBuffer::<RgbaPixel>::storage(device, req)?;
            self.capacity = req;
            reallocated = true;
        }
        if let Some(req_sub) = sub_pixel_count {
            let need_sub = req_sub.max(1);
            let grow_sub = self
                .dehaze_work
                .as_ref()
                .is_none_or(|w| w.sub_capacity < need_sub);
            if grow_sub {
                self.dehaze_work = Some(DehazeWorkBuffers::allocate(device, need_sub)?);
                reallocated = true;
            }
        }
        Ok(reallocated)
    }

    pub(crate) fn write_uniforms(
        &mut self,
        (width, height): (u32, u32),
        cfg: &GuidedDehazeStageConfig,
    ) -> Result<()> {
        self.active = cfg.is_active();
        let estimate_airlight = cfg.dehaze.is_some_and(|d| d.airlight_override.is_none());
        self.run_mode = if !cfg.has_dehaze() {
            GuidedDehazeRunMode::GradNdOnly
        } else if cfg.is_positive_dehaze() {
            GuidedDehazeRunMode::PositiveDehaze { estimate_airlight }
        } else {
            GuidedDehazeRunMode::Fog { estimate_airlight }
        };
        self.neg_scan_applied = self.active && cfg.negative_scan.enabled;
        if !self.active {
            return Ok(());
        }
        let grid = cfg.sub_grid(width, height);
        self.sub_dims = (
            u32::try_from(grid.sub_width).unwrap_or(width).max(1),
            u32::try_from(grid.sub_height).unwrap_or(height).max(1),
        );
        let u0 = cfg.to_gpu_uniforms(width, height, 0);
        self.sub_guided_radius = u0.filter_radii[1];
        self.num_reduce_wgs = u0.filter_radii[3].max(1);
        self.ubo_slots[0].write(&[u0])?;
        if self.run_mode.has_dehaze() {
            for (sub, slot) in self.ubo_slots.iter().enumerate().skip(1) {
                let sub_u32 = u32::try_from(sub).unwrap_or(0);
                let us = cfg.to_gpu_uniforms(width, height, sub_u32);
                slot.write(&[us])?;
            }
        }
        Ok(())
    }
}

impl FilmicComputePipeline {
    pub(crate) fn trim_guided_dehaze_scratch(&self) -> bool {
        let max_retained = self.max_retained_scratch_pixels();
        let mut guard = self
            .guided_dehaze_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if guard.as_ref().is_some_and(|s| s.capacity > max_retained) {
            *guard = None;
            return true;
        }
        false
    }

    pub(super) fn prepare_guided_dehaze_scratch_slot(
        &self,
        slot: &mut Option<CachedGuidedDehazeScratch>,
        src_dims: (u32, u32),
        cfg: &GuidedDehazeStageConfig,
    ) -> Result<bool> {
        if !cfg.is_active() {
            if let Some(sc) = slot.as_mut() {
                sc.active = false;
                sc.neg_scan_applied = false;
            }
            return Ok(false);
        }
        let pixel_count = Self::calculate_pixel_count(src_dims.0, src_dims.1)?;
        let sub_pixel_count = cfg.has_dehaze().then(|| {
            let g = cfg.sub_grid(src_dims.0, src_dims.1);
            g.sub_width.saturating_mul(g.sub_height).max(1)
        });
        if let Some(sc) = slot.as_mut() {
            if sc.ensure_capacity(&self.device, pixel_count, sub_pixel_count)? {
                self.invalidate_command_streams();
            }
        } else {
            *slot = Some(CachedGuidedDehazeScratch::allocate_for_pixels(
                &self.device,
                pixel_count,
                sub_pixel_count,
            )?);
        }
        if let Some(sc) = slot.as_mut() {
            sc.write_uniforms(src_dims, cfg)?;
            return Ok(sc.neg_scan_applied);
        }
        Ok(false)
    }

    fn record_airlight_estimation(
        &self,
        stream: &mut CommandStream,
        src_rgba: &TypedBuffer<RgbaPixel>,
        work: &DehazeWorkBuffers,
        sc: &CachedGuidedDehazeScratch,
    ) -> Result<()> {
        let dev = self.device.as_ref();
        let k0 = self.guided_dehaze_kernels.kernel(dev, 0)?;
        let k1 = self.guided_dehaze_kernels.kernel(dev, 1)?;
        let k2 = self.guided_dehaze_kernels.kernel(dev, 2)?;
        let (sw, sh) = sc.sub_dims;
        let sub_grid = k1.grid(sw, sh);

        // P0: decode + subsample src_rgba -> sub_lin (avg_rgb, block_min_dc)
        stream.dispatch(
            k0.as_ref(),
            k0.grid(sw, sh),
            &[
                src_rgba,
                &sc.dummy_rgba,
                &work.sub_lin,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[0],
            ],
        )?;
        stream.barrier_compute()?;

        // Initial dark channel patch-min: sub_lin.w -> scalar_buf -> work_a.w
        stream.dispatch(
            k1.as_ref(),
            sub_grid,
            &[
                &work.sub_lin,
                &sc.dummy_rgba,
                &work.work_a,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[0],
            ],
        )?;
        stream.barrier_compute()?;
        stream.dispatch(
            k1.as_ref(),
            sub_grid,
            &[
                &work.sub_lin,
                &sc.dummy_rgba,
                &work.work_a,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[1],
            ],
        )?;
        stream.barrier_compute()?;

        let dispatch_airlight =
            |stream: &mut CommandStream, grid: Dispatch, ubo_idx: usize| -> Result<()> {
                stream.dispatch(
                    k2.as_ref(),
                    grid,
                    &[
                        &work.work_a,
                        &work.sub_lin,
                        &sc.dummy_rgba,
                        &work.scalar_buf,
                        &work.airlight_buf,
                        &sc.ubo_slots[ubo_idx],
                    ],
                )?;
                stream.barrier_compute()
            };
        // Submodes 0..4: clear -> 1024-bin dark-channel histogram -> top-0.1% threshold ->
        // workgroup RGB sum reduction -> finalize clamped atmospheric airlight A.
        dispatch_airlight(stream, Dispatch::new(AIRLIGHT_CLEAR_WG_COUNT, 1, 1), 0)?;
        dispatch_airlight(stream, k2.grid(sw, sh), 1)?;
        dispatch_airlight(stream, Dispatch::new(1, 1, 1), 2)?;
        dispatch_airlight(stream, Dispatch::new(sc.num_reduce_wgs, 1, 1), 3)?;
        dispatch_airlight(stream, Dispatch::new(1, 1, 1), 4)
    }

    fn record_separable_box_mean_rgba(
        &self,
        stream: &mut CommandStream,
        grid_2d: Dispatch,
        (src, mid, dst): (
            &TypedBuffer<RgbaPixel>,
            &TypedBuffer<RgbaPixel>,
            &TypedBuffer<RgbaPixel>,
        ),
        work: &DehazeWorkBuffers,
        sc: &CachedGuidedDehazeScratch,
    ) -> Result<()> {
        let k5 = self.guided_dehaze_kernels.kernel(self.device.as_ref(), 5)?;
        stream.dispatch(
            k5.as_ref(),
            grid_2d,
            &[
                src,
                &sc.dummy_rgba,
                mid,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[0],
            ],
        )?;
        stream.barrier_compute()?;
        stream.dispatch(
            k5.as_ref(),
            grid_2d,
            &[
                mid,
                &sc.dummy_rgba,
                dst,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[1],
            ],
        )?;
        stream.barrier_compute()
    }

    fn record_guided_transmission_refinement<'a>(
        &self,
        stream: &mut CommandStream,
        src_rgba: &TypedBuffer<RgbaPixel>,
        work: &'a DehazeWorkBuffers,
        sc: &CachedGuidedDehazeScratch,
    ) -> Result<&'a TypedBuffer<RgbaPixel>> {
        let dev = self.device.as_ref();
        let k1 = self.guided_dehaze_kernels.kernel(dev, 1)?;
        let k3 = self.guided_dehaze_kernels.kernel(dev, 3)?;
        let k4 = self.guided_dehaze_kernels.kernel(dev, 4)?;
        let k6 = self.guided_dehaze_kernels.kernel(dev, 6)?;
        let (sw, sh) = sc.sub_dims;
        let sub_grid = k3.grid(sw, sh);

        // P3 (sw x sh): block-min normalized dark channel + block-mean guide -> work_a
        stream.dispatch(
            k3.as_ref(),
            sub_grid,
            &[
                src_rgba,
                &sc.dummy_rgba,
                &work.work_a,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[0],
            ],
        )?;
        stream.barrier_compute()?;

        // P1 H+V (sw x sh): normalized dark channel patch-min: work_a.w -> scalar_buf -> work_b.w
        for slot_idx in 0..=1 {
            stream.dispatch(
                k1.as_ref(),
                sub_grid,
                &[
                    &work.work_a,
                    &sc.dummy_rgba,
                    &work.work_b,
                    &work.scalar_buf,
                    &work.airlight_buf,
                    &sc.ubo_slots[slot_idx],
                ],
            )?;
            stream.barrier_compute()?;
        }

        // P4 (sw x sh): raw transmission + moments (I, p, I^2, I*p) -> sub_lin
        stream.dispatch(
            k4.as_ref(),
            sub_grid,
            &[
                &work.work_a,
                &work.work_b,
                &work.sub_lin,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[0],
            ],
        )?;
        stream.barrier_compute()?;
        if sc.sub_guided_radius == 0 {
            return Ok(&work.sub_lin);
        }

        // P5 H+V (sw x sh): box_mean(I, p, I^2, I*p): sub_lin -> work_a -> work_b
        self.record_separable_box_mean_rgba(
            stream,
            sub_grid,
            (&work.sub_lin, &work.work_a, &work.work_b),
            work,
            sc,
        )?;

        // P6 (sw x sh): solve linear (a, b): work_b -> work_a
        stream.dispatch(
            k6.as_ref(),
            sub_grid,
            &[
                &work.work_b,
                &sc.dummy_rgba,
                &work.work_a,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[0],
            ],
        )?;
        stream.barrier_compute()?;

        // P5 H+V (sw x sh): box_mean(a, b): work_a -> work_b -> work_a
        self.record_separable_box_mean_rgba(
            stream,
            sub_grid,
            (&work.work_a, &work.work_b, &work.work_a),
            work,
            sc,
        )?;
        Ok(&work.work_a)
    }

    /// Records all active `guided_dehaze.tmpl.wgsl` passes (`DarkChannelGuided` dehaze/fog and/or
    /// Beer–Lambert `grad_nd`) into `stream`, reading `src_rgba` and writing `sc.out_buf`.
    pub(crate) fn record_guided_dehaze_and_grad_nd(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        src_rgba: &TypedBuffer<RgbaPixel>,
        sc: &CachedGuidedDehazeScratch,
    ) -> Result<()> {
        if !sc.active {
            return Ok(());
        }
        let dev = self.device.as_ref();
        let k7 = self.guided_dehaze_kernels.kernel(dev, 7)?;
        let grid_2d = k7.grid(width, height);

        if !sc.run_mode.has_dehaze() {
            // Single-pass Beer–Lambert graduated ND filter (`0` extra work buffers).
            stream.dispatch(
                k7.as_ref(),
                grid_2d,
                &[
                    src_rgba,
                    &sc.dummy_rgba,
                    &sc.out_buf,
                    &sc.dummy_scalar,
                    &sc.dummy_airlight,
                    &sc.ubo_slots[0],
                ],
            )?;
            return stream.barrier_compute();
        }

        let Some(ref work) = sc.dehaze_work else {
            return Err(DeviceError::Backend {
                message: "dehaze_work buffers missing in CachedGuidedDehazeScratch".to_owned(),
            });
        };

        if sc.run_mode.needs_airlight_estimation() {
            self.record_airlight_estimation(stream, src_rgba, work, sc)?;
        }
        let ab_buf = if sc.run_mode.is_positive_dehaze() {
            self.record_guided_transmission_refinement(stream, src_rgba, work, sc)?
        } else {
            &work.work_a
        };

        // P7 (full res): bilinear (a_up, b_up) * I_full + b_up radiance recovery / fog + grad_nd
        stream.dispatch(
            k7.as_ref(),
            grid_2d,
            &[
                src_rgba,
                ab_buf,
                &sc.out_buf,
                &work.scalar_buf,
                &work.airlight_buf,
                &sc.ubo_slots[0],
            ],
        )?;
        stream.barrier_compute()
    }

    /// Standalone GPU execution of `guided_dehaze.tmpl.wgsl` (`DarkChannelGuided` dehaze/fog
    /// and/or Beer–Lambert `grad_nd`) on an unquantized `[f32; 3]` plane (`0-ULP` pass-through
    /// when inactive).
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError`] if dimensions/slice lengths are invalid or GPU execution fails.
    pub fn apply_guided_dehaze_and_grad_nd_f32(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        cfg: &GuidedDehazeStageConfig,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if rgb_plane.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Guided dehaze plane too short: {} pixels for {width}x{height} (need {pixel_count})",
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
                    "Guided dehaze plane {width}x{height} exceeds single binding limit"
                ),
            });
        }

        let mut err_inv = InvalidateStreamsOnError::armed(self);
        let taken = self
            .guided_dehaze_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let sub_pixel_count = cfg.has_dehaze().then(|| {
            let g = cfg.sub_grid(width, height);
            g.sub_width.saturating_mul(g.sub_height).max(1)
        });
        let mut sc = match taken {
            Some(mut existing) => {
                if existing.ensure_capacity(&self.device, pixel_count, sub_pixel_count)? {
                    self.invalidate_command_streams();
                }
                existing
            }
            None => CachedGuidedDehazeScratch::allocate_for_pixels(
                &self.device,
                pixel_count,
                sub_pixel_count,
            )?,
        };
        if sc.standalone_in_buf.is_none() {
            sc.standalone_in_buf = Some(TypedBuffer::<RgbaPixel>::storage(
                &self.device,
                sc.capacity,
            )?);
        }
        sc.write_uniforms((width, height), cfg)?;
        err_inv.disarm();

        let exec_res = (|| -> Result<Vec<[f32; RGB_CHANNELS]>> {
            let Some(ref in_buf) = sc.standalone_in_buf else {
                return Err(DeviceError::Backend {
                    message: "standalone_in_buf missing in guided dehaze scratch".to_owned(),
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
            self.record_guided_dehaze_and_grad_nd(&mut stream, (width, height), in_buf, &sc)?;
            self.submit_and_return_stream(stream)?;
            sc.out_buf
                .with_slice(|px| rgba_f32_to_rgb_f32_unbounded(&px[..pixel_count]))
        })();

        let evicted = self
            .guided_dehaze_scratch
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
