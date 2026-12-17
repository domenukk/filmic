//! GPU execution and `O(1)` reusable scratch buffer pool (`CachedMultiscalePyramidScratch`) for
//! `src/shaders/multiscale_pyramid.tmpl.wgsl` (shared up-to-7-octave Burt-Adelson pyramid driving
//! linear pre-tonemap 9-exponential `OpticalMistProfile` PSF, 9-band EIGF Tone Equalizer,
//! Wiener-gated Clarity/Texture, multi-bounce scene-linear Halation, and pre-pyramid `Negadoctor`).

use std::sync::PoisonError;

use bytemuck::Zeroable;
use gpu_compute::{CommandStream, ComputeDevice, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline, scene_linear::rgba_f32_to_rgb_f32_unbounded,
    scratch::InvalidateStreamsOnError,
};
use crate::{
    color_science::{
        MultiscalePyramidConfig, MultiscalePyramidUniforms, PyramidExpandStepWeights,
        multiscale_pyramid::mist_octave_count_for_dims, project_mist_for_burt_adelson_pyramid,
    },
    constants::{PYRAMID_MAX_OCTAVES, RGB_CHANNELS},
    gpu_compute_kernels::{OPAQUE_ALPHA, PackedHalfRgba, RgbaPixel},
    tiling::requires_tiling,
};

const MAX_PYRAMID_UNIFORM_SLOTS: usize = 14;
const EXPAND_UNIFORM_BASE_SLOT: usize = 7;
const APPLY_UNIFORM_SLOT: usize = 13;
const MIST_F32_PACKED_STRIDE: usize = 2;

/// Lazily allocated exact-`f32` 7-octave RGB scratch for `SUB_MODE_OPTICAL_MIST` (`None` when
/// optical mist is off, keeping zero VRAM overhead on the default `PackedHalfRgba` pyramid).
pub(crate) struct MistRgbPyramidScratch {
    pub(crate) level_caps: [usize; PYRAMID_MAX_OCTAVES],
    pub(crate) level_bufs: [TypedBuffer<PackedHalfRgba>; PYRAMID_MAX_OCTAVES],
    pub(crate) expand_ping: TypedBuffer<PackedHalfRgba>,
    pub(crate) expand_pong: TypedBuffer<PackedHalfRgba>,
    pub(crate) chained_buf: Option<TypedBuffer<RgbaPixel>>,
    pub(crate) pass_uniforms: [TypedBuffer<MultiscalePyramidUniforms>; MAX_PYRAMID_UNIFORM_SLOTS],
}

/// Pooled GPU storage and uniform buffers for `multiscale_pyramid.tmpl.wgsl`, eliminating
/// per-frame and per-tile `vkAllocateMemory` / `vkFreeMemory` churn while packing internal
/// luma/EIGF/halation pyramid intermediates into core-WGSL `pack2x16float` [`PackedHalfRgba`]
/// (`8 B/px`, 50% VRAM reduction vs [`RgbaPixel`]).
pub(crate) struct CachedMultiscalePyramidScratch {
    pub(crate) capacity: usize,
    pub(crate) level_caps: [usize; PYRAMID_MAX_OCTAVES],
    pub(crate) active_octaves: usize,
    pub(crate) luma_hal_active: bool,
    pub(crate) mist_active: bool,
    pub(crate) mist_octaves: usize,
    pub(crate) neg_scan_applied: bool,
    pub(crate) standalone_in_buf: Option<TypedBuffer<RgbaPixel>>,
    pub(crate) raw_l0_buf: TypedBuffer<PackedHalfRgba>,
    pub(crate) level_bufs: [TypedBuffer<PackedHalfRgba>; PYRAMID_MAX_OCTAVES],
    pub(crate) expand_ping: TypedBuffer<PackedHalfRgba>,
    pub(crate) expand_pong: TypedBuffer<PackedHalfRgba>,
    pub(crate) out_buf: TypedBuffer<RgbaPixel>,
    pub(crate) dummy_read_b: TypedBuffer<PackedHalfRgba>,
    pub(crate) dummy_read_c: TypedBuffer<PackedHalfRgba>,
    pub(crate) dummy_write_b: TypedBuffer<PackedHalfRgba>,
    pub(crate) pass_uniforms: [TypedBuffer<MultiscalePyramidUniforms>; MAX_PYRAMID_UNIFORM_SLOTS],
    pub(crate) mist: Option<MistRgbPyramidScratch>,
}

fn default_zero_uniform() -> MultiscalePyramidUniforms {
    let mut u = MultiscalePyramidUniforms::zeroed();
    u.dims = [1, 1, 1, 1];
    u
}

fn octave_capacities_for_dims((width, height): (u32, u32)) -> [usize; PYRAMID_MAX_OCTAVES] {
    let oct_dims = MultiscalePyramidConfig::compute_octave_dims(
        width.max(1),
        height.max(1),
        PYRAMID_MAX_OCTAVES,
    );
    std::array::from_fn(|lvl| {
        let (dw, dh) = oct_dims[lvl];
        (dw as usize).saturating_mul(dh as usize).max(1)
    })
}

fn allocate_level_buffers(
    device: &std::sync::Arc<dyn ComputeDevice>,
    caps: [usize; PYRAMID_MAX_OCTAVES],
) -> Result<[TypedBuffer<PackedHalfRgba>; PYRAMID_MAX_OCTAVES]> {
    Ok([
        TypedBuffer::<PackedHalfRgba>::storage(device, caps[0])?,
        TypedBuffer::<PackedHalfRgba>::storage(device, caps[1])?,
        TypedBuffer::<PackedHalfRgba>::storage(device, caps[2])?,
        TypedBuffer::<PackedHalfRgba>::storage(device, caps[3])?,
        TypedBuffer::<PackedHalfRgba>::storage(device, caps[4])?,
        TypedBuffer::<PackedHalfRgba>::storage(device, caps[5])?,
        TypedBuffer::<PackedHalfRgba>::storage(device, caps[6])?,
    ])
}

fn allocate_uniform_slots(
    device: &std::sync::Arc<dyn ComputeDevice>,
    init: MultiscalePyramidUniforms,
) -> Result<[TypedBuffer<MultiscalePyramidUniforms>; MAX_PYRAMID_UNIFORM_SLOTS]> {
    Ok([
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
        TypedBuffer::uniform_from(device, &[init])?,
    ])
}

impl MistRgbPyramidScratch {
    fn allocate(
        device: &std::sync::Arc<dyn ComputeDevice>,
        level_caps: [usize; PYRAMID_MAX_OCTAVES],
        need_chained: bool,
    ) -> Result<Self> {
        let f32_caps = level_caps.map(|c| c.saturating_mul(MIST_F32_PACKED_STRIDE).max(2));
        let chained_buf = if need_chained {
            Some(TypedBuffer::<RgbaPixel>::storage(device, level_caps[0])?)
        } else {
            None
        };
        Ok(Self {
            level_caps,
            level_bufs: allocate_level_buffers(device, f32_caps)?,
            expand_ping: TypedBuffer::<PackedHalfRgba>::storage(device, f32_caps[0])?,
            expand_pong: TypedBuffer::<PackedHalfRgba>::storage(device, f32_caps[1])?,
            chained_buf,
            pass_uniforms: allocate_uniform_slots(device, default_zero_uniform())?,
        })
    }

    fn ensure_capacity(
        &mut self,
        device: &std::sync::Arc<dyn ComputeDevice>,
        req_caps: [usize; PYRAMID_MAX_OCTAVES],
        need_chained: bool,
    ) -> Result<bool> {
        let grow = self
            .level_caps
            .iter()
            .zip(&req_caps)
            .any(|(&cur, &req)| cur < req);
        if grow {
            let next_caps: [usize; PYRAMID_MAX_OCTAVES] =
                std::array::from_fn(|lvl| self.level_caps[lvl].max(req_caps[lvl]));
            let f32_caps = next_caps.map(|c| c.saturating_mul(MIST_F32_PACKED_STRIDE).max(2));
            self.level_bufs = allocate_level_buffers(device, f32_caps)?;
            self.expand_ping = TypedBuffer::<PackedHalfRgba>::storage(device, f32_caps[0])?;
            self.expand_pong = TypedBuffer::<PackedHalfRgba>::storage(device, f32_caps[1])?;
            self.chained_buf = if need_chained {
                Some(TypedBuffer::<RgbaPixel>::storage(device, next_caps[0])?)
            } else {
                None
            };
            self.level_caps = next_caps;
            return Ok(true);
        }
        if need_chained && self.chained_buf.is_none() {
            self.chained_buf = Some(TypedBuffer::<RgbaPixel>::storage(
                device,
                self.level_caps[0],
            )?);
            return Ok(true);
        }
        Ok(false)
    }
}

impl CachedMultiscalePyramidScratch {
    pub(crate) fn allocate_for_dims(
        device: &std::sync::Arc<dyn ComputeDevice>,
        dims: (u32, u32),
    ) -> Result<Self> {
        let level_caps = octave_capacities_for_dims(dims);
        let cap = level_caps[0];
        let pong_cap = level_caps[1];
        let zero_u = default_zero_uniform();
        Ok(Self {
            capacity: cap,
            level_caps,
            active_octaves: crate::constants::PYRAMID_STANDARD_OCTAVES,
            luma_hal_active: true,
            mist_active: false,
            mist_octaves: 0,
            neg_scan_applied: false,
            standalone_in_buf: None,
            raw_l0_buf: TypedBuffer::<PackedHalfRgba>::storage(device, cap)?,
            level_bufs: allocate_level_buffers(device, level_caps)?,
            expand_ping: TypedBuffer::<PackedHalfRgba>::storage(device, cap)?,
            expand_pong: TypedBuffer::<PackedHalfRgba>::storage(device, pong_cap)?,
            out_buf: TypedBuffer::<RgbaPixel>::storage(device, cap)?,
            dummy_read_b: TypedBuffer::<PackedHalfRgba>::storage(device, 1)?,
            dummy_read_c: TypedBuffer::<PackedHalfRgba>::storage(device, 1)?,
            dummy_write_b: TypedBuffer::<PackedHalfRgba>::storage(device, 1)?,
            pass_uniforms: allocate_uniform_slots(device, zero_u)?,
            mist: None,
        })
    }

    #[must_use]
    pub(crate) fn needs_growth_for_dims(&self, dims: (u32, u32)) -> bool {
        let req_caps = octave_capacities_for_dims(dims);
        self.level_caps
            .iter()
            .zip(&req_caps)
            .any(|(&cur, &req)| cur < req)
    }

    pub(crate) fn ensure_dims_capacity(
        &mut self,
        device: &std::sync::Arc<dyn ComputeDevice>,
        dims: (u32, u32),
    ) -> Result<bool> {
        let req_caps = octave_capacities_for_dims(dims);
        if !self.needs_growth_for_dims(dims) {
            return Ok(false);
        }
        let next_caps: [usize; PYRAMID_MAX_OCTAVES] =
            std::array::from_fn(|lvl| self.level_caps[lvl].max(req_caps[lvl]));
        let cap = next_caps[0];
        let pong_cap = next_caps[1];
        self.standalone_in_buf = None;
        self.raw_l0_buf = TypedBuffer::<PackedHalfRgba>::storage(device, cap)?;
        self.level_bufs = allocate_level_buffers(device, next_caps)?;
        self.expand_ping = TypedBuffer::<PackedHalfRgba>::storage(device, cap)?;
        self.expand_pong = TypedBuffer::<PackedHalfRgba>::storage(device, pong_cap)?;
        self.out_buf = TypedBuffer::<RgbaPixel>::storage(device, cap)?;
        self.mist = None;
        self.capacity = cap;
        self.level_caps = next_caps;
        Ok(true)
    }

    /// Ensures optional RGB optical-mist scratch buffers are allocated when `cfg.has_optical_mist()`.
    /// Returns `true` if any storage buffer was newly allocated or grown.
    pub(crate) fn ensure_mist_capacity_if_needed(
        &mut self,
        device: &std::sync::Arc<dyn ComputeDevice>,
        cfg: &MultiscalePyramidConfig,
    ) -> Result<bool> {
        if !cfg.has_optical_mist() {
            return Ok(false);
        }
        let need_chained = cfg.has_luma_or_halation();
        if let Some(ref mut existing) = self.mist {
            existing.ensure_capacity(device, self.level_caps, need_chained)
        } else {
            self.mist = Some(MistRgbPyramidScratch::allocate(
                device,
                self.level_caps,
                need_chained,
            )?);
            Ok(true)
        }
    }

    fn write_mist_uniforms_if_active(
        &mut self,
        (width, height): (u32, u32),
        cfg: &MultiscalePyramidConfig,
    ) -> Result<bool> {
        self.mist_active = false;
        self.mist_octaves = 0;
        if !cfg.has_optical_mist() {
            return Ok(false);
        }
        let Some(ref mut mist) = self.mist else {
            return Ok(false);
        };
        let m_oct = mist_octave_count_for_dims(width, height);
        let long_edge = cfg.resolved_mist_long_edge_px(width, height);
        let proj = project_mist_for_burt_adelson_pyramid(cfg.optical_mist, long_edge, m_oct);
        if proj.scatter_fraction <= 0.0 {
            return Ok(false);
        }
        let m_dims = MultiscalePyramidConfig::compute_octave_dims(width, height, m_oct);
        let zero_rgb = [0.0_f32; RGB_CHANNELS];
        let m0 = cfg.to_mist_gpu_uniforms(
            m_dims[0],
            m_dims[0],
            false,
            zero_rgb,
            zero_rgb,
            proj.scatter_fraction,
        );
        mist.pass_uniforms[0].write(&[m0])?;
        for lvl in 1..m_oct {
            let mr = cfg.to_mist_gpu_uniforms(
                m_dims[lvl - 1],
                m_dims[lvl],
                false,
                zero_rgb,
                zero_rgb,
                0.0,
            );
            mist.pass_uniforms[lvl].write(&[mr])?;
        }
        let m_top = m_oct - 1;
        for (step_idx, dst_lvl) in (0..m_top).rev().enumerate() {
            let is_top = dst_lvl == m_top - 1;
            let top_w = if is_top {
                proj.octave_weights_rgb[m_top]
            } else {
                zero_rgb
            };
            let me = cfg.to_mist_gpu_uniforms(
                m_dims[dst_lvl + 1],
                m_dims[dst_lvl],
                is_top,
                proj.octave_weights_rgb[dst_lvl],
                top_w,
                0.0,
            );
            mist.pass_uniforms[EXPAND_UNIFORM_BASE_SLOT + step_idx].write(&[me])?;
        }
        mist.pass_uniforms[APPLY_UNIFORM_SLOT].write(&[m0])?;
        self.mist_active = true;
        self.mist_octaves = m_oct;
        Ok(true)
    }

    pub(crate) fn write_pass_uniforms(
        &mut self,
        (width, height): (u32, u32),
        cfg: &MultiscalePyramidConfig,
    ) -> Result<()> {
        let mist_ran = self.write_mist_uniforms_if_active((width, height), cfg)?;

        let do_luma_hal = cfg.has_luma_or_halation();
        self.luma_hal_active = do_luma_hal;
        self.neg_scan_applied = cfg.negative_scan.enabled && (mist_ran || do_luma_hal);
        if !do_luma_hal {
            return Ok(());
        }

        let apply_neg_here = !mist_ran;
        let num_octaves = cfg.active_octave_count(width, height);
        self.active_octaves = num_octaves;
        let oct_dims = MultiscalePyramidConfig::compute_octave_dims(width, height, num_octaves);
        let zero_step = PyramidExpandStepWeights {
            eigf_blend_w: 0.0,
            hal_bounce_w: 0.0,
            detail_band_w: 0.0,
            top_hal_seed_w: 0.0,
        };
        let u0 = cfg.to_gpu_uniforms_with_neg(
            oct_dims[0],
            oct_dims[0],
            false,
            zero_step,
            apply_neg_here,
        );
        self.pass_uniforms[0].write(&[u0])?;
        for lvl in 1..num_octaves {
            let ur = cfg.to_gpu_uniforms_with_neg(
                oct_dims[lvl - 1],
                oct_dims[lvl],
                false,
                zero_step,
                false,
            );
            self.pass_uniforms[lvl].write(&[ur])?;
        }
        let top = num_octaves - 1;
        for (step_idx, dst_lvl) in (0..top).rev().enumerate() {
            let is_top = dst_lvl == top - 1;
            let step = cfg.scaled_expand_step_weights(num_octaves, dst_lvl);
            let ue = cfg.to_gpu_uniforms_with_neg(
                oct_dims[dst_lvl + 1],
                oct_dims[dst_lvl],
                is_top,
                step,
                false,
            );
            self.pass_uniforms[EXPAND_UNIFORM_BASE_SLOT + step_idx].write(&[ue])?;
        }
        self.pass_uniforms[APPLY_UNIFORM_SLOT].write(&[u0])
    }
}

/// RAII checkout guard for [`CachedMultiscalePyramidScratch`]: frees buffers and invalidates
/// pooled [`CommandStream`]s if dropped without explicit return.
pub(crate) struct CheckedOutMultiscalePyramidScratch<'a> {
    pipeline: &'a FilmicComputePipeline,
    inner: Option<CachedMultiscalePyramidScratch>,
}

impl<'a> CheckedOutMultiscalePyramidScratch<'a> {
    const fn new(
        pipeline: &'a FilmicComputePipeline,
        scratch: CachedMultiscalePyramidScratch,
    ) -> Self {
        Self {
            pipeline,
            inner: Some(scratch),
        }
    }
}

impl std::ops::Deref for CheckedOutMultiscalePyramidScratch<'_> {
    type Target = CachedMultiscalePyramidScratch;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match &self.inner {
            Some(inner) => inner,
            None => unreachable!("CheckedOutMultiscalePyramidScratch accessed after drop"),
        }
    }
}

impl std::ops::DerefMut for CheckedOutMultiscalePyramidScratch<'_> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        match &mut self.inner {
            Some(inner) => inner,
            None => unreachable!("CheckedOutMultiscalePyramidScratch accessed after drop"),
        }
    }
}

impl Drop for CheckedOutMultiscalePyramidScratch<'_> {
    fn drop(&mut self) {
        if let Some(scratch) = self.inner.take() {
            drop(scratch);
            self.pipeline.invalidate_command_streams();
        }
    }
}

impl FilmicComputePipeline {
    pub(crate) fn acquire_or_grow_multiscale_pyramid_scratch(
        &self,
        dims: (u32, u32),
    ) -> Result<CheckedOutMultiscalePyramidScratch<'_>> {
        let mut err_inv = InvalidateStreamsOnError::armed(self);
        let taken = self
            .multiscale_pyramid_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let mut pyr = match taken {
            Some(mut existing) => {
                let req_caps = octave_capacities_for_dims(dims);
                if existing
                    .level_caps
                    .iter()
                    .zip(&req_caps)
                    .any(|(&cur, &req)| cur < req)
                {
                    self.invalidate_command_streams();
                    if existing.ensure_dims_capacity(&self.device, dims)? {
                        self.invalidate_command_streams();
                    }
                }
                existing
            }
            None => CachedMultiscalePyramidScratch::allocate_for_dims(&self.device, dims)?,
        };
        if pyr.standalone_in_buf.is_none() {
            pyr.standalone_in_buf = Some(TypedBuffer::<RgbaPixel>::storage(
                &self.device,
                pyr.capacity,
            )?);
        }
        err_inv.disarm();
        Ok(CheckedOutMultiscalePyramidScratch::new(self, pyr))
    }

    pub(crate) fn return_multiscale_pyramid_scratch(
        &self,
        mut scratch: CheckedOutMultiscalePyramidScratch<'_>,
    ) {
        if let Some(inner) = scratch.inner.take() {
            let evicted = self
                .multiscale_pyramid_scratch
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .replace(inner);
            if let Some(old_scratch) = evicted {
                drop(old_scratch);
                self.invalidate_command_streams();
            }
        }
    }

    pub(crate) fn trim_pyramid_scratch(&self) -> bool {
        let max_retained = self.max_retained_scratch_pixels();
        let mut guard = self
            .multiscale_pyramid_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if guard.as_ref().is_some_and(|s| s.capacity > max_retained) {
            *guard = None;
            return true;
        }
        false
    }

    fn record_mist_rgb_subpasses<'b>(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        src_rgba: &TypedBuffer<RgbaPixel>,
        pyr: &'b CachedMultiscalePyramidScratch,
        mist: &'b MistRgbPyramidScratch,
    ) -> Result<&'b TypedBuffer<RgbaPixel>> {
        let k0 = self.kernels.multiscale_pyramid_p0.kernel()?;
        let k1 = self.kernels.multiscale_pyramid_p1.kernel()?;
        let k2 = self.kernels.multiscale_pyramid_p2.kernel()?;
        let k3 = self.kernels.multiscale_pyramid_p3.kernel()?;
        let m_oct = pyr.mist_octaves;
        let m_dims = MultiscalePyramidConfig::compute_octave_dims(width, height, m_oct);

        stream.dispatch(
            k0.as_ref(),
            k0.grid(m_dims[0].0, m_dims[0].1),
            &[
                src_rgba,
                &pyr.dummy_read_b,
                &pyr.dummy_read_c,
                &pyr.dummy_write_b,
                &mist.level_bufs[0],
                &mist.pass_uniforms[0],
            ],
        )?;
        for (lvl, &(dw, dh)) in m_dims.iter().enumerate().take(m_oct).skip(1) {
            stream.barrier_compute()?;
            stream.dispatch(
                k1.as_ref(),
                k1.grid(dw, dh),
                &[
                    &mist.level_bufs[lvl - 1],
                    &pyr.dummy_read_b,
                    &pyr.dummy_read_c,
                    &mist.level_bufs[lvl],
                    &pyr.dummy_write_b,
                    &mist.pass_uniforms[lvl],
                ],
            )?;
        }
        let m_top = m_oct - 1;
        for (step_idx, dst_lvl) in (0..m_top).rev().enumerate() {
            stream.barrier_compute()?;
            let is_top = dst_lvl == m_top - 1;
            let coarse = if is_top {
                &mist.level_bufs[m_top]
            } else if (dst_lvl + 1).is_multiple_of(2) {
                &mist.expand_ping
            } else {
                &mist.expand_pong
            };
            let dst = if dst_lvl.is_multiple_of(2) {
                &mist.expand_ping
            } else {
                &mist.expand_pong
            };
            let (dw, dh) = m_dims[dst_lvl];
            stream.dispatch(
                k2.as_ref(),
                k2.grid(dw, dh),
                &[
                    coarse,
                    &mist.level_bufs[dst_lvl],
                    &pyr.dummy_read_c,
                    dst,
                    &pyr.dummy_write_b,
                    &mist.pass_uniforms[EXPAND_UNIFORM_BASE_SLOT + step_idx],
                ],
            )?;
        }
        let mist_dst = match (pyr.luma_hal_active, mist.chained_buf.as_ref()) {
            (true, Some(chained)) => chained,
            _ => &pyr.out_buf,
        };
        stream.barrier_compute()?;
        stream.dispatch(
            k3.as_ref(),
            k3.grid(m_dims[0].0, m_dims[0].1),
            &[
                src_rgba,
                &pyr.dummy_read_b,
                &mist.expand_ping,
                mist_dst,
                &pyr.dummy_write_b,
                &mist.pass_uniforms[APPLY_UNIFORM_SLOT],
            ],
        )?;
        stream.barrier_compute()?;
        Ok(mist_dst)
    }

    /// Records all active `multiscale_pyramid.tmpl.wgsl` passes (optional 7-octave RGB
    /// `OpticalMistProfile` PSF + log2-luminance EIGF + Wiener Clarity + multi-bounce Halation)
    /// into `stream`, reading from `src_rgba` (`width × height`) and writing into `pyr.out_buf`.
    pub(crate) fn record_multiscale_pyramid(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        src_rgba: &TypedBuffer<RgbaPixel>,
        pyr: &CachedMultiscalePyramidScratch,
    ) -> Result<()> {
        let luma_src = if pyr.mist_active
            && let Some(ref mist) = pyr.mist
        {
            self.record_mist_rgb_subpasses(stream, (width, height), src_rgba, pyr, mist)?
        } else {
            src_rgba
        };
        if !pyr.luma_hal_active {
            return Ok(());
        }

        let k0 = self.kernels.multiscale_pyramid_p0.kernel()?;
        let k1 = self.kernels.multiscale_pyramid_p1.kernel()?;
        let k2 = self.kernels.multiscale_pyramid_p2.kernel()?;
        let k3 = self.kernels.multiscale_pyramid_p3.kernel()?;

        let num_octaves = pyr.active_octaves;
        let oct_dims = MultiscalePyramidConfig::compute_octave_dims(width, height, num_octaves);

        stream.dispatch(
            k0.as_ref(),
            k0.grid(oct_dims[0].0, oct_dims[0].1),
            &[
                luma_src,
                &pyr.dummy_read_b,
                &pyr.dummy_read_c,
                &pyr.raw_l0_buf,
                &pyr.level_bufs[0],
                &pyr.pass_uniforms[0],
            ],
        )?;

        for (lvl, &(dw, dh)) in oct_dims.iter().enumerate().take(num_octaves).skip(1) {
            stream.barrier_compute()?;
            stream.dispatch(
                k1.as_ref(),
                k1.grid(dw, dh),
                &[
                    &pyr.level_bufs[lvl - 1],
                    &pyr.dummy_read_b,
                    &pyr.dummy_read_c,
                    &pyr.level_bufs[lvl],
                    &pyr.dummy_write_b,
                    &pyr.pass_uniforms[lvl],
                ],
            )?;
        }

        let top = num_octaves - 1;
        for (step_idx, dst_lvl) in (0..top).rev().enumerate() {
            stream.barrier_compute()?;
            let is_top = dst_lvl == top - 1;
            let coarse_state = if is_top {
                &pyr.level_bufs[top]
            } else if (dst_lvl + 1).is_multiple_of(2) {
                &pyr.expand_ping
            } else {
                &pyr.expand_pong
            };
            let coarse_luma = if is_top {
                &pyr.dummy_read_c
            } else {
                &pyr.level_bufs[dst_lvl + 1]
            };
            let dst_state = if dst_lvl.is_multiple_of(2) {
                &pyr.expand_ping
            } else {
                &pyr.expand_pong
            };
            let (dw, dh) = oct_dims[dst_lvl];
            stream.dispatch(
                k2.as_ref(),
                k2.grid(dw, dh),
                &[
                    coarse_state,
                    &pyr.level_bufs[dst_lvl],
                    coarse_luma,
                    dst_state,
                    &pyr.dummy_write_b,
                    &pyr.pass_uniforms[EXPAND_UNIFORM_BASE_SLOT + step_idx],
                ],
            )?;
        }

        stream.barrier_compute()?;
        stream.dispatch(
            k3.as_ref(),
            k3.grid(oct_dims[0].0, oct_dims[0].1),
            &[
                luma_src,
                &pyr.raw_l0_buf,
                &pyr.expand_ping,
                &pyr.out_buf,
                &pyr.dummy_write_b,
                &pyr.pass_uniforms[APPLY_UNIFORM_SLOT],
            ],
        )?;
        stream.barrier_compute()
    }

    /// Executes `multiscale_pyramid.tmpl.wgsl` directly on a `[f32; 3]` plane on `self.device`,
    /// returning the unquantized `[f32; 3]` output plane (`0-ULP` pass-through when inactive).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU dispatch fails.
    pub fn apply_multiscale_pyramid_f32(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        cfg: &MultiscalePyramidConfig,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if rgb_plane.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Multiscale pyramid plane too short: {} pixels for {width}x{height} (need {pixel_count})",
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
                    "Multiscale pyramid plane {width}x{height} exceeds single binding limit"
                ),
            });
        }

        let mut pyr = self.acquire_or_grow_multiscale_pyramid_scratch((width, height))?;
        if pyr.ensure_mist_capacity_if_needed(&self.device, cfg)? {
            self.invalidate_command_streams();
        }
        pyr.write_pass_uniforms((width, height), cfg)?;
        if !pyr.mist_active && !pyr.luma_hal_active {
            self.return_multiscale_pyramid_scratch(pyr);
            return Ok(rgb_plane[..pixel_count].to_vec());
        }
        let Some(ref in_buf) = pyr.standalone_in_buf else {
            return Err(DeviceError::Backend {
                message: "standalone_in_buf missing in pyramid scratch".to_owned(),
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
        self.record_multiscale_pyramid(&mut stream, (width, height), in_buf, &pyr)?;
        self.submit_and_return_stream(stream)?;
        let out = pyr
            .out_buf
            .with_slice(|pixels| rgba_f32_to_rgb_f32_unbounded(&pixels[..pixel_count]))?;
        self.return_multiscale_pyramid_scratch(pyr);
        self.trim_scratch_buffers();
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_PYRAMID_PIXELS: usize = 64 * 64;
    const TEST_PYRAMID_W: u32 = 64;
    const TEST_PYRAMID_H: u32 = 64;
    const TEST_HALATION_AMOUNT: f32 = 0.5;
    const TEST_MID_PIXEL: [f32; RGB_CHANNELS] = [0.25, 0.25, 0.25];

    #[test]
    fn checked_out_multiscale_pyramid_scratch_invalidates_streams_on_unreturned_drop() {
        crate::pipeline::grading::ensure_compute_pipeline_ready();
        let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline()
        else {
            return;
        };
        let recipe = crate::recipe::FilmRecipe {
            halation_amount: TEST_HALATION_AMOUNT,
            ..crate::recipe::FilmRecipe::default()
        };
        let cfg = MultiscalePyramidConfig::from_recipe(
            &recipe,
            (TEST_PYRAMID_W, TEST_PYRAMID_H),
            None,
            None,
            false,
        );
        let plane = vec![TEST_MID_PIXEL; TEST_PYRAMID_PIXELS];
        let out = pipeline
            .apply_multiscale_pyramid_f32(&plane, TEST_PYRAMID_W, TEST_PYRAMID_H, &cfg)
            .expect("multiscale pyramid execution");
        assert_eq!(out.len(), TEST_PYRAMID_PIXELS);

        let streams_before_clean = pipeline
            .command_streams
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        assert!(
            streams_before_clean > 0,
            "successful pyramid dispatch should leave a pooled command stream"
        );
        let checked_clean = pipeline
            .acquire_or_grow_multiscale_pyramid_scratch((TEST_PYRAMID_W, TEST_PYRAMID_H))
            .expect("clean checkout");
        pipeline.return_multiscale_pyramid_scratch(checked_clean);
        let streams_after_clean = pipeline
            .command_streams
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        assert_eq!(
            streams_after_clean, streams_before_clean,
            "clean return must not unnecessarily invalidate pooled command streams"
        );

        {
            let _leaked_guard = pipeline
                .acquire_or_grow_multiscale_pyramid_scratch((TEST_PYRAMID_W, TEST_PYRAMID_H))
                .expect("checkout before simulated error");
        }
        let streams_after_drop = pipeline
            .command_streams
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len();
        assert_eq!(
            streams_after_drop, 0,
            "dropping CheckedOutMultiscalePyramidScratch without return must invalidate pooled streams"
        );
        let scratch_slot_empty = pipeline
            .multiscale_pyramid_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none();
        assert!(
            scratch_slot_empty,
            "unreturned drop must free scratch rather than returning unverified buffers"
        );

        let out_after = pipeline
            .apply_multiscale_pyramid_f32(&plane, TEST_PYRAMID_W, TEST_PYRAMID_H, &cfg)
            .expect("recovery multiscale pyramid execution");
        assert_eq!(out, out_after);
    }
}
