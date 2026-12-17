//! GPU execution and `O(1)` reusable scratch buffer pool (`CachedVstWaveletScratch`) for
//! `src/shaders/denoise_vst_atrous.tmpl.wgsl` (3-channel WB-adaptive Generalized Anscombe VST +
//! 5-scale `Y0U0V0` $B_3$-spline Edge-Avoiding À-Trous Wavelets + unbiased Makitalo-Foi inverse).

use std::sync::{Mutex, PoisonError};

use gpu_compute::{CommandStream, DeviceError, Result, TypedBuffer};

use super::{
    FilmicComputePipeline, scene_linear::rgba_f32_to_rgb_f32_unbounded,
    scratch::InvalidateStreamsOnError,
};
use crate::{
    constants::{RGB_CHANNELS, VST_ATROUS_FULL_SCALES},
    cpu_reference::wavelet_denoise::{WaveletDenoiseConfig, WaveletDenoiseUniforms},
    gpu_compute_kernels::{RgbaPixel, fill_rgb_plane_floats},
    tiling::requires_tiling,
};

/// Packed smooth VST pixel (`Y0` 24-bit float + `U0`/`V0` 20-bit floats in `[u32; 2]`, 8 bytes/pixel).
pub(crate) type PackedVstPixel = [u32; 2];

const VST_FLAGS_LANE: usize = 3;
const VST_FLAG_FIRST_SCALE: u32 = 1 << 1;
const VST_FLAG_FINAL_SCALE: u32 = 1 << 2;
const VST_SCALE_FLAGS_MASK: u32 = VST_FLAG_FIRST_SCALE | VST_FLAG_FINAL_SCALE;

const fn scale_position_flags(scale_idx: usize, active_scales: usize) -> u32 {
    let mut flags = 0_u32;
    if scale_idx == 0 {
        flags |= VST_FLAG_FIRST_SCALE;
    }
    if scale_idx + 1 == active_scales {
        flags |= VST_FLAG_FINAL_SCALE;
    }
    flags
}

/// Uniform slot tracking the last uploaded [`WaveletDenoiseUniforms`] so scale-position flags
/// (`VST_FLAG_FIRST_SCALE` / `VST_FLAG_FINAL_SCALE`) can be kept synchronized without GPU readbacks.
pub(crate) struct VstUniformSlot {
    buf: TypedBuffer<WaveletDenoiseUniforms>,
    last_written: Mutex<WaveletDenoiseUniforms>,
}

impl VstUniformSlot {
    pub(crate) fn write(&self, data: &[WaveletDenoiseUniforms]) -> Result<()> {
        if let Some(&first) = data.first() {
            *self
                .last_written
                .lock()
                .unwrap_or_else(PoisonError::into_inner) = first;
        }
        self.buf.write(data)
    }

    fn ensure_scale_flags(&self, expected_scale_flags: u32) -> Result<()> {
        let mut guard = self
            .last_written
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let desired =
            (guard.dims_step_flags[VST_FLAGS_LANE] & !VST_SCALE_FLAGS_MASK) | expected_scale_flags;
        if guard.dims_step_flags[VST_FLAGS_LANE] != desired {
            guard.dims_step_flags[VST_FLAGS_LANE] = desired;
            let updated = *guard;
            drop(guard);
            self.buf.write(&[updated])?;
        }
        Ok(())
    }

    const fn as_buffer(&self) -> &TypedBuffer<WaveletDenoiseUniforms> {
        &self.buf
    }
}

/// Pooled GPU storage and uniform buffers for `denoise_vst_atrous.tmpl.wgsl`, eliminating
/// per-frame and per-tile `vkAllocateMemory` / `vkFreeMemory` churn.
pub(crate) struct CachedVstWaveletScratch {
    pub(crate) capacity: usize,
    pub(crate) in_buf: TypedBuffer<RgbaPixel>,
    pub(crate) ping_buf: TypedBuffer<PackedVstPixel>,
    pub(crate) pong_buf: TypedBuffer<PackedVstPixel>,
    pub(crate) accum_buf: TypedBuffer<RgbaPixel>,
    pub(crate) out_buf: TypedBuffer<RgbaPixel>,
    pub(crate) scale_uniforms: [VstUniformSlot; VST_ATROUS_FULL_SCALES],
}

/// RAII checkout guard for [`CachedVstWaveletScratch`]: guarantees any error-path drop returns
/// the scratch to the pool or invalidates pooled [`CommandStream`]s if evicted.
pub(crate) struct CheckedOutVstScratch<'a> {
    pipeline: &'a FilmicComputePipeline,
    inner: Option<CachedVstWaveletScratch>,
}

impl<'a> CheckedOutVstScratch<'a> {
    const fn new(pipeline: &'a FilmicComputePipeline, scratch: CachedVstWaveletScratch) -> Self {
        Self {
            pipeline,
            inner: Some(scratch),
        }
    }
}

impl std::ops::Deref for CheckedOutVstScratch<'_> {
    type Target = CachedVstWaveletScratch;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match &self.inner {
            Some(inner) => inner,
            None => unreachable!("CheckedOutVstScratch accessed after drop"),
        }
    }
}

impl std::ops::DerefMut for CheckedOutVstScratch<'_> {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        match &mut self.inner {
            Some(inner) => inner,
            None => unreachable!("CheckedOutVstScratch accessed after drop"),
        }
    }
}

impl Drop for CheckedOutVstScratch<'_> {
    fn drop(&mut self) {
        if let Some(scratch) = self.inner.take() {
            self.pipeline.return_vst_scratch_inner(scratch);
        }
    }
}

impl FilmicComputePipeline {
    fn new_vst_uniform_slot(&self, init: WaveletDenoiseUniforms) -> Result<VstUniformSlot> {
        Ok(VstUniformSlot {
            buf: TypedBuffer::uniform_from(&self.device, &[init])?,
            last_written: Mutex::new(init),
        })
    }

    fn allocate_vst_uniform_slots(
        &self,
        init: WaveletDenoiseUniforms,
    ) -> Result<[VstUniformSlot; VST_ATROUS_FULL_SCALES]> {
        Ok([
            self.new_vst_uniform_slot(init)?,
            self.new_vst_uniform_slot(init)?,
            self.new_vst_uniform_slot(init)?,
            self.new_vst_uniform_slot(init)?,
            self.new_vst_uniform_slot(init)?,
        ])
    }

    pub(crate) fn acquire_or_grow_vst_scratch(
        &self,
        pixel_count: usize,
        cfg: &WaveletDenoiseConfig,
        (width, height): (u32, u32),
        rec2020_transform: Option<(&[[f32; 3]; 3], f32)>,
    ) -> Result<CheckedOutVstScratch<'_>> {
        let mut err_inv = InvalidateStreamsOnError::armed(self);
        let taken = self
            .vst_wavelet_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();

        let alloc_len = pixel_count.max(1);
        let u0 = cfg.to_gpu_uniforms(width, height, 0, rec2020_transform);

        let scratch = if let Some(mut existing) = taken {
            if existing.capacity < alloc_len {
                self.invalidate_command_streams();
                existing.in_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, alloc_len)?;
                existing.ping_buf =
                    TypedBuffer::<PackedVstPixel>::storage(&self.device, alloc_len)?;
                existing.pong_buf =
                    TypedBuffer::<PackedVstPixel>::storage(&self.device, alloc_len)?;
                existing.accum_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, alloc_len)?;
                existing.out_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, alloc_len)?;
                existing.capacity = alloc_len;
                self.invalidate_command_streams();
            }
            existing
        } else {
            CachedVstWaveletScratch {
                capacity: alloc_len,
                in_buf: TypedBuffer::<RgbaPixel>::storage(&self.device, alloc_len)?,
                ping_buf: TypedBuffer::<PackedVstPixel>::storage(&self.device, alloc_len)?,
                pong_buf: TypedBuffer::<PackedVstPixel>::storage(&self.device, alloc_len)?,
                accum_buf: TypedBuffer::<RgbaPixel>::storage(&self.device, alloc_len)?,
                out_buf: TypedBuffer::<RgbaPixel>::storage(&self.device, alloc_len)?,
                scale_uniforms: self.allocate_vst_uniform_slots(u0)?,
            }
        };

        let active_scales = cfg.scale_mode.num_scales().clamp(1, VST_ATROUS_FULL_SCALES);
        for (s, slot) in scratch
            .scale_uniforms
            .iter()
            .enumerate()
            .take(active_scales)
        {
            let mut u = cfg.to_gpu_uniforms(width, height, s, rec2020_transform);
            u.dims_step_flags[VST_FLAGS_LANE] = (u.dims_step_flags[VST_FLAGS_LANE]
                & !VST_SCALE_FLAGS_MASK)
                | scale_position_flags(s, active_scales);
            slot.write(&[u])?;
        }
        err_inv.disarm();
        Ok(CheckedOutVstScratch::new(self, scratch))
    }

    pub(crate) fn return_vst_scratch(&self, mut scratch: CheckedOutVstScratch<'_>) {
        if let Some(inner) = scratch.inner.take() {
            self.return_vst_scratch_inner(inner);
        }
    }

    fn return_vst_scratch_inner(&self, scratch: CachedVstWaveletScratch) {
        let mut guard = self
            .vst_wavelet_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let replaced = guard.is_some();
        *guard = Some(scratch);
        drop(guard);
        if replaced {
            self.invalidate_command_streams();
        }
    }

    pub(crate) fn trim_vst_scratch(&self) -> bool {
        let max_retained = self.max_retained_scratch_pixels();
        let mut guard = self
            .vst_wavelet_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if guard.as_ref().is_some_and(|s| s.capacity > max_retained) {
            *guard = None;
            return true;
        }
        false
    }

    /// Records Stage A (`PASS_MODE = 0`) -> `S`× Stage B (`PASS_MODE = 1`, with the unbiased
    /// inverse VST fused into the final scale via `VST_FLAG_FINAL_SCALE`) of
    /// `denoise_vst_atrous.tmpl.wgsl` into `stream`, reading from `src_rgba` and writing the
    /// denoised output directly into `dst_rgba`.
    pub(crate) fn record_denoise_vst_atrous(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        src_rgba: &TypedBuffer<RgbaPixel>,
        dst_rgba: &TypedBuffer<RgbaPixel>,
        vst: &CachedVstWaveletScratch,
        num_scales: usize,
    ) -> Result<()> {
        let k0 = self.kernels.denoise_vst_atrous_p0.kernel()?;
        let k1 = self.kernels.denoise_vst_atrous_p1.kernel()?;

        let active_scales = num_scales.clamp(1, VST_ATROUS_FULL_SCALES);
        for (s, slot) in vst.scale_uniforms.iter().enumerate().take(active_scales) {
            slot.ensure_scale_flags(scale_position_flags(s, active_scales))?;
        }

        stream.dispatch(
            k0.as_ref(),
            k0.grid(width, height),
            &[
                src_rgba,
                &vst.ping_buf,
                &vst.pong_buf,
                &vst.accum_buf,
                dst_rgba,
                vst.scale_uniforms[0].as_buffer(),
            ],
        )?;

        for s in 0..active_scales {
            stream.barrier_compute()?;
            let (cur_src, cur_dst) = if s % 2 == 0 {
                (&vst.ping_buf, &vst.pong_buf)
            } else {
                (&vst.pong_buf, &vst.ping_buf)
            };
            stream.dispatch(
                k1.as_ref(),
                k1.grid(width, height),
                &[
                    src_rgba,
                    cur_src,
                    cur_dst,
                    &vst.accum_buf,
                    dst_rgba,
                    vst.scale_uniforms[s].as_buffer(),
                ],
            )?;
        }

        Ok(())
    }

    /// Executes 3-channel WB-adaptive Generalized Anscombe VST + `Y0U0V0` $B_3$-spline
    /// Edge-Avoiding À-Trous Wavelets + exact unbiased Makitalo-Foi algebraic inverse VST on a
    /// linear `[f32; 3]` plane on `self.device` (`denoise_vst_atrous.tmpl.wgsl`).
    ///
    /// Automatically tiles across `64 px`-halo GPU submissions when `width * height * 16` exceeds
    /// the device storage binding limit.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU dispatch fails.
    pub fn denoise_vst_atrous_f32(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        cfg: &WaveletDenoiseConfig,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        self.denoise_vst_atrous_f32_with_limit(
            rgb_plane,
            width,
            height,
            cfg,
            self.effective_max_storage_binding_bytes(),
        )
    }

    /// Variant of [`Self::denoise_vst_atrous_f32`] with an explicit per-binding byte limit.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU dispatch fails.
    pub fn denoise_vst_atrous_f32_with_limit(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        cfg: &WaveletDenoiseConfig,
        max_binding_bytes: u64,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if rgb_plane.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "VST wavelet input plane too short: {} pixels for {width}x{height} (need {pixel_count})",
                    rgb_plane.len()
                ),
            });
        }
        if !cfg.is_active() {
            return Ok(rgb_plane[..pixel_count].to_vec());
        }
        if requires_tiling(width, height, max_binding_bytes) {
            return self.denoise_vst_atrous_f32_tiled(
                &rgb_plane[..pixel_count],
                (width, height),
                cfg,
                max_binding_bytes,
            );
        }

        let vst = self.acquire_or_grow_vst_scratch(pixel_count, cfg, (width, height), None)?;
        vst.in_buf.with_mut_slice(|dst| {
            fill_rgb_plane_floats(&mut dst[..pixel_count], &rgb_plane[..pixel_count]);
        })?;

        let mut stream = self.acquire_recording_stream()?;
        self.record_denoise_vst_atrous(
            &mut stream,
            (width, height),
            &vst.in_buf,
            &vst.out_buf,
            &vst,
            cfg.scale_mode.num_scales(),
        )?;
        self.submit_and_return_stream(stream)?;
        let out = vst
            .out_buf
            .with_slice(|pixels| rgba_f32_to_rgb_f32_unbounded(&pixels[..pixel_count]));
        self.return_vst_scratch(vst);
        self.trim_scratch_buffers();
        out
    }
}
