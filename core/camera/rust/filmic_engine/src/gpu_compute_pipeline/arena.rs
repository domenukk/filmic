//! Cross-platform lifetime-aliased GPU transient buffer arena (`TransientGpuBufferArena`),
//! opt-in per-pass GPU timing telemetry (`GpuPassTimingRecord` / `PipelineTimingSnapshot` with
//! explicit [`TimingSource`] honesty), and `pack2x16float` intermediate VRAM accounting.
//!
//! Eliminates per-frame / per-call `vkAllocateMemory` / `wgpu::Device::create_buffer` churn in
//! untiled and tiled scene-linear RAW pipelines while honoring [`FilmicComputePipeline::retain_scratch`]
//! and `ABA` descriptor-cache invalidation on eviction or error drops.

use std::{
    borrow::Cow,
    ops::Deref,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
};

use gpu_compute::{CommandStream, ComputeDevice, Result, TypedBuffer, layout::ShaderType};

use super::FilmicComputePipeline;
use crate::{
    color_science::MultiscalePyramidConfig,
    constants::{PYRAMID_MAX_OCTAVES, Stopwatch},
    gpu_conversions::{
        PACKED_HALF_RGBA_BYTES, PackedHalfRgba, RgbaPixel, packed_half_rgba_buffer_bytes,
        rgba_f32_buffer_bytes,
    },
};

/// Maximum number of idle transient buffers retained per element kind in `TransientGpuBufferArena`.
const MAX_RETAINED_SLOTS_PER_KIND: usize = 8;
/// Minimum backing Vulkan [`gpu_compute::vulkan::Heap`] slab size (`1 MiB`) to keep tiny test
/// dispatches lightweight while amortizing `vkAllocateMemory` across sibling transient planes.
#[cfg(not(target_arch = "wasm32"))]
const VK_HEAP_MIN_SLAB_BYTES: u64 = 1024 * 1024;
/// Maximum backing Vulkan [`gpu_compute::vulkan::Heap`] slab size (`32 MiB`) to keep Peak RSS bounded.
#[cfg(not(target_arch = "wasm32"))]
const VK_HEAP_MAX_SLAB_BYTES: u64 = 32 * 1024 * 1024;
/// Multiplier sizing a fresh Vulkan heap slab relative to the triggering transient allocation.
#[cfg(not(target_arch = "wasm32"))]
const VK_HEAP_SLAB_GROWTH_FACTOR: u64 = 4;
/// Alignment headroom reserved per suballocation inside a Vulkan heap slab (`256 B`).
#[cfg(not(target_arch = "wasm32"))]
const VK_HEAP_ALIGN_HEADROOM_BYTES: u64 = 256;
/// Number of full-frame `pack2x16float` blur intermediate buffers (`temp_blur_buf` + `blurred_buf`).
const BLUR_INTERMEDIATE_BUFFER_COUNT: u64 = 2;
/// Delimiter separating pass name and start/end marker in `CommandStream::timestamp` labels.
const TIMESTAMP_START_SUFFIX: &str = ":start";
const TIMESTAMP_END_SUFFIX: &str = ":end";

/// Fallback pass label when host timing wraps a submission with no per-pass markers.
pub(super) const PASS_NAME_GPU_SUBMIT_WAIT: &str = "gpu_submit_wait";
/// Pass label for pre-demosaic lateral chromatic aberration correction (`auto_ca`).
pub(super) const PASS_NAME_AUTO_CA: &str = "auto_ca";
/// Pass label for Bayer Ratio-Corrected Demosaicing (`demosaic_rcd`).
pub(super) const PASS_NAME_DEMOSAIC_RCD: &str = "demosaic_rcd";
/// Pass label for capture Richardson-Lucy optical PSF deconvolution (`deconv_rl`).
pub(super) const PASS_NAME_DECONV_RL: &str = "deconv_rl";
/// Pass label for fused Bayer denoise + demosaic stage (`bayer_stage`).
pub(super) const PASS_NAME_BAYER_STAGE: &str = "bayer_stage";
/// Pass label for separable halation blur + film grading stage (`blur_and_grade`).
pub(super) const PASS_NAME_BLUR_AND_GRADE: &str = "blur_and_grade";
/// Pass label for packed `RGB8` unpack stage (`rgb8_unpack`).
pub(super) const PASS_NAME_RGB8_UNPACK: &str = "rgb8_unpack";
/// Pass label for single-pass GPU-fused Bayer tile pre-grade + grade (`fused_bayer_tile`).
pub(super) const PASS_NAME_FUSED_BAYER_TILE: &str = "fused_bayer_tile";
/// Pass label for GPU-fused X-Trans tile pre-grade (`fused_xtrans_tile`).
pub(super) const PASS_NAME_FUSED_XTRANS_TILE: &str = "fused_xtrans_tile";
/// Pass label for X-Trans demosaicing (`demosaic_xtrans`).
pub(super) const PASS_NAME_DEMOSAIC_XTRANS: &str = "demosaic_xtrans";

const KNOWN_GPU_PASS_NAMES: [&str; 10] = [
    PASS_NAME_GPU_SUBMIT_WAIT,
    PASS_NAME_AUTO_CA,
    PASS_NAME_DEMOSAIC_RCD,
    PASS_NAME_DECONV_RL,
    PASS_NAME_BAYER_STAGE,
    PASS_NAME_BLUR_AND_GRADE,
    PASS_NAME_RGB8_UNPACK,
    PASS_NAME_FUSED_BAYER_TILE,
    PASS_NAME_FUSED_XTRANS_TILE,
    PASS_NAME_DEMOSAIC_XTRANS,
];

fn intern_pass_name(pass_name: &str) -> Cow<'static, str> {
    KNOWN_GPU_PASS_NAMES
        .iter()
        .copied()
        .find(|&known| known == pass_name)
        .map_or_else(|| Cow::Owned(pass_name.to_owned()), Cow::Borrowed)
}

/// Element layout class stored inside `TransientGpuBufferArena`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArenaBufferKind {
    /// 4 B/element (`f32`) CFA photosite or Richardson-Lucy working plane.
    F32,
    /// 8 B/element (`PackedHalfRgba`) core-WGSL `pack2x16float` RGBA intermediate plane.
    PackedHalfRgba,
    /// 16 B/element (`RgbaPixel`) full-precision RGBA float plane.
    RgbaF32,
}

impl ArenaBufferKind {
    /// Returns the stride in bytes of one element of this buffer kind.
    #[inline]
    #[must_use]
    pub const fn element_bytes(self) -> usize {
        match self {
            Self::F32 => size_of::<f32>(),
            Self::PackedHalfRgba => PACKED_HALF_RGBA_BYTES,
            Self::RgbaF32 => size_of::<RgbaPixel>(),
        }
    }
}

/// Summary of `pack2x16float` (`8 B/px`) vs `RgbaPixel` (`16 B/px`) blur + multiscale pyramid
/// intermediate VRAM footprints for a frame of dimensions `(width, height)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PackedIntermediateVramReport {
    pub blur_packed_bytes: u64,
    pub blur_unpacked_bytes: u64,
    pub pyramid_packed_bytes: u64,
    pub pyramid_unpacked_bytes: u64,
    pub total_packed_bytes: u64,
    pub total_unpacked_bytes: u64,
}

/// Total `pack2x16float` (`8 B/px`) intermediate VRAM bytes for blur (`temp_blur` + `blurred`)
/// and multiscale pyramid (`raw_l0` + `level_bufs[0..7]` + `expand_ping` + `expand_pong`) buffers
/// at `(width, height)`.
#[must_use]
pub fn packed_intermediate_bytes_for_dims(width: u32, height: u32) -> u64 {
    packed_intermediate_vram_report(width, height).total_packed_bytes
}

/// Baseline `RgbaPixel` (`16 B/px`) intermediate VRAM bytes for the exact same blur + multiscale
/// pyramid intermediate buffers at `(width, height)` (`2×` [`packed_intermediate_bytes_for_dims`]).
#[must_use]
pub fn unpacked_intermediate_bytes_for_dims(width: u32, height: u32) -> u64 {
    packed_intermediate_vram_report(width, height).total_unpacked_bytes
}

/// Computes the exact byte breakdown comparing `pack2x16float` (`8 B/px`) intermediates against
/// full `RgbaPixel` (`16 B/px`) intermediates for blur + multiscale pyramid scratch at `(width, height)`.
#[must_use]
pub fn packed_intermediate_vram_report(width: u32, height: u32) -> PackedIntermediateVramReport {
    let safe_w = width.max(1);
    let safe_h = height.max(1);
    let blur_packed_bytes = packed_half_rgba_buffer_bytes(safe_w, safe_h)
        .saturating_mul(BLUR_INTERMEDIATE_BUFFER_COUNT);
    let blur_unpacked_bytes =
        rgba_f32_buffer_bytes(safe_w, safe_h).saturating_mul(BLUR_INTERMEDIATE_BUFFER_COUNT);

    let oct_dims =
        MultiscalePyramidConfig::compute_octave_dims(safe_w, safe_h, PYRAMID_MAX_OCTAVES);
    let mut pyramid_pixels: u64 = 0;
    for &(dw, dh) in &oct_dims {
        pyramid_pixels =
            pyramid_pixels.saturating_add(u64::from(dw).saturating_mul(u64::from(dh)).max(1));
    }
    let l0_px = u64::from(oct_dims[0].0)
        .saturating_mul(u64::from(oct_dims[0].1))
        .max(1);
    let l1_px = u64::from(oct_dims[1].0)
        .saturating_mul(u64::from(oct_dims[1].1))
        .max(1);
    // `raw_l0_buf` (L0) + `expand_ping` (L0) + `expand_pong` (L1) + `level_bufs[0..7]`.
    let total_pyr_intermediate_px = pyramid_pixels
        .saturating_add(l0_px)
        .saturating_add(l0_px)
        .saturating_add(l1_px);

    let pyramid_packed_bytes =
        total_pyr_intermediate_px.saturating_mul(PACKED_HALF_RGBA_BYTES as u64);
    let pyramid_unpacked_bytes =
        total_pyr_intermediate_px.saturating_mul(size_of::<RgbaPixel>() as u64);

    PackedIntermediateVramReport {
        blur_packed_bytes,
        blur_unpacked_bytes,
        pyramid_packed_bytes,
        pyramid_unpacked_bytes,
        total_packed_bytes: blur_packed_bytes.saturating_add(pyramid_packed_bytes),
        total_unpacked_bytes: blur_unpacked_bytes.saturating_add(pyramid_unpacked_bytes),
    }
}

pub(crate) struct ArenaPoolState {
    scalar_f32: Vec<TypedBuffer<f32>>,
    packed_half_rgba: Vec<TypedBuffer<PackedHalfRgba>>,
    rgba_pixels: Vec<TypedBuffer<RgbaPixel>>,
    #[cfg(not(target_arch = "wasm32"))]
    vk_heap: Option<gpu_compute::vulkan::Heap>,
}

impl ArenaPoolState {
    fn new() -> Self {
        Self {
            scalar_f32: Vec::with_capacity(MAX_RETAINED_SLOTS_PER_KIND),
            packed_half_rgba: Vec::with_capacity(MAX_RETAINED_SLOTS_PER_KIND),
            rgba_pixels: Vec::with_capacity(MAX_RETAINED_SLOTS_PER_KIND),
            #[cfg(not(target_arch = "wasm32"))]
            vk_heap: None,
        }
    }
}

/// Internal trait mapping strongly-typed GPU buffer element types to their pool in [`ArenaPoolState`].
pub(crate) trait ArenaElement: ShaderType + Send + Sync + 'static {
    fn pool_mut(state: &mut ArenaPoolState) -> &mut Vec<TypedBuffer<Self>>;
}

impl ArenaElement for f32 {
    fn pool_mut(state: &mut ArenaPoolState) -> &mut Vec<TypedBuffer<Self>> {
        &mut state.scalar_f32
    }
}

impl ArenaElement for PackedHalfRgba {
    fn pool_mut(state: &mut ArenaPoolState) -> &mut Vec<TypedBuffer<Self>> {
        &mut state.packed_half_rgba
    }
}

impl ArenaElement for RgbaPixel {
    fn pool_mut(state: &mut ArenaPoolState) -> &mut Vec<TypedBuffer<Self>> {
        &mut state.rgba_pixels
    }
}

/// Cross-platform lifetime-aliased GPU transient buffer pool / suballocator.
///
/// Reuses grow-on-demand [`TypedBuffer`] slots keyed by `(element_kind, min_capacity)` across
/// consecutive untiled and tiled frames. On Vulkan (`not(target_arch = "wasm32")`), suballocates
/// eligible transient slabs from a shared [`gpu_compute::vulkan::Heap`] (`MemoryPolicy::UnifiedDeviceLocal`)
/// so sibling stages share a single backing `VkDeviceMemory` allocation while remaining 100% safe
/// and portable across WebGPU / `wgpu` / Metal / `wasm32`.
pub(crate) struct TransientGpuBufferArena {
    pool: Mutex<ArenaPoolState>,
    alloc_count: AtomicU64,
    reuse_count: AtomicU64,
    vk_heap_suballoc_count: AtomicU64,
}

impl TransientGpuBufferArena {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            pool: Mutex::new(ArenaPoolState::new()),
            alloc_count: AtomicU64::new(0),
            reuse_count: AtomicU64::new(0),
            vk_heap_suballoc_count: AtomicU64::new(0),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn try_suballocate_from_vk_heap<T: ArenaElement>(
        &self,
        device: &Arc<dyn ComputeDevice>,
        heap_slot: &mut Option<gpu_compute::vulkan::Heap>,
        len: usize,
    ) -> Option<TypedBuffer<T>> {
        let vk_ctx = device
            .as_any()
            .downcast_ref::<gpu_compute::vulkan::Context>()?;
        let needed_usize = len.checked_mul(size_of::<T>())?;
        let needed_bytes = match u64::try_from(needed_usize) {
            Ok(bytes) => bytes.max(1),
            Err(err) => {
                log::debug!("Transient arena byte count overflow for {len} elems: {err}");
                return None;
            }
        };
        let max_slab = device
            .caps()
            .max_storage_buffer_range
            .min(VK_HEAP_MAX_SLAB_BYTES);
        let needed_with_align = needed_bytes.saturating_add(VK_HEAP_ALIGN_HEADROOM_BYTES);
        if needed_with_align > max_slab {
            return None;
        }
        let min_align = device.caps().min_storage_buffer_offset_alignment;
        if min_align < (align_of::<T>() as u64) {
            return None;
        }
        if let Some(existing_heap) = heap_slot.as_ref()
            && existing_heap.available_bytes() >= needed_with_align
        {
            match TypedBuffer::<T>::storage(existing_heap, len) {
                Ok(buf) => {
                    self.vk_heap_suballoc_count.fetch_add(1, Ordering::Relaxed);
                    return Some(buf);
                }
                Err(err) => {
                    log::debug!("Existing Vulkan transient heap exhausted, rolling slab: {err}");
                }
            }
        }
        let slab_bytes = needed_with_align
            .saturating_mul(VK_HEAP_SLAB_GROWTH_FACTOR)
            .clamp(VK_HEAP_MIN_SLAB_BYTES.min(max_slab), max_slab);
        let fresh_heap = match vk_ctx.heap(
            gpu_compute::vulkan::MemoryPolicy::UnifiedDeviceLocal,
            slab_bytes,
        ) {
            Ok(heap) => heap,
            Err(err) => {
                log::debug!("Vulkan transient heap allocation fallback ({slab_bytes} B): {err}");
                return None;
            }
        };
        match TypedBuffer::<T>::storage(&fresh_heap, len) {
            Ok(buf) => {
                *heap_slot = Some(fresh_heap);
                self.vk_heap_suballoc_count.fetch_add(1, Ordering::Relaxed);
                Some(buf)
            }
            Err(err) => {
                log::debug!("Vulkan transient heap suballocation fallback ({len} elems): {err}");
                None
            }
        }
    }

    fn checkout_raw<T: ArenaElement>(
        &self,
        device: &Arc<dyn ComputeDevice>,
        min_capacity: usize,
    ) -> Result<(TypedBuffer<T>, bool)> {
        let target_len = min_capacity.max(1);
        let mut evicted_any = false;
        {
            let mut state = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
            let slots = T::pool_mut(&mut state);
            if let Some(best_idx) = slots
                .iter()
                .enumerate()
                .filter(|(_, buf)| buf.len() >= target_len)
                .min_by_key(|(_, buf)| buf.len())
                .map(|(idx, _)| idx)
            {
                let reused = slots.swap_remove(best_idx);
                self.reuse_count.fetch_add(1, Ordering::Relaxed);
                return Ok((reused, false));
            }
            if slots.len() >= MAX_RETAINED_SLOTS_PER_KIND
                && let Some(smallest_idx) = slots
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, buf)| buf.len())
                    .map(|(idx, _)| idx)
            {
                drop(slots.swap_remove(smallest_idx));
                evicted_any = true;
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(suballocated) =
                self.try_suballocate_from_vk_heap::<T>(device, &mut state.vk_heap, target_len)
            {
                self.alloc_count.fetch_add(1, Ordering::Relaxed);
                return Ok((suballocated, evicted_any));
            }
        }
        let fresh = TypedBuffer::<T>::storage(device, target_len)?;
        self.alloc_count.fetch_add(1, Ordering::Relaxed);
        Ok((fresh, evicted_any))
    }

    fn return_raw<T: ArenaElement>(&self, buf: TypedBuffer<T>) -> bool {
        let mut state = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        let slots = T::pool_mut(&mut state);
        if slots.len() < MAX_RETAINED_SLOTS_PER_KIND {
            slots.push(buf);
            return false;
        }
        if let Some(min_slot) = slots.iter_mut().min_by_key(|s| s.len())
            && buf.len() > min_slot.len()
        {
            *min_slot = buf;
            return true;
        }
        drop(buf);
        true
    }

    /// Trims any idle pooled buffers exceeding `max_retained_elements`, returning `true` if any
    /// GPU allocation was released (signaling [`FilmicComputePipeline::invalidate_command_streams`]).
    pub(crate) fn trim_oversized(&self, max_retained_elements: usize) -> bool {
        let mut state = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        let f32_before = state.scalar_f32.len();
        state
            .scalar_f32
            .retain(|b| b.len() <= max_retained_elements);
        let half_before = state.packed_half_rgba.len();
        state
            .packed_half_rgba
            .retain(|b| b.len() <= max_retained_elements);
        let rgba_before = state.rgba_pixels.len();
        state
            .rgba_pixels
            .retain(|b| b.len() <= max_retained_elements);
        let trimmed_slots = state.scalar_f32.len() < f32_before
            || state.packed_half_rgba.len() < half_before
            || state.rgba_pixels.len() < rgba_before;
        #[cfg(not(target_arch = "wasm32"))]
        if trimmed_slots {
            state.vk_heap = None;
        }
        trimmed_slots
    }

    #[must_use]
    pub(crate) fn reuse_count(&self) -> u64 {
        self.reuse_count.load(Ordering::Acquire)
    }

    #[must_use]
    pub(crate) fn alloc_count(&self) -> u64 {
        self.alloc_count.load(Ordering::Acquire)
    }

    #[must_use]
    pub(crate) fn vk_heap_suballoc_count(&self) -> u64 {
        self.vk_heap_suballoc_count.load(Ordering::Acquire)
    }

    #[must_use]
    pub(crate) fn retained_bytes(&self) -> u64 {
        let state = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        let f32_b: u64 = state.scalar_f32.iter().map(TypedBuffer::size_bytes).sum();
        let half_b: u64 = state
            .packed_half_rgba
            .iter()
            .map(TypedBuffer::size_bytes)
            .sum();
        let rgba_b: u64 = state.rgba_pixels.iter().map(TypedBuffer::size_bytes).sum();
        f32_b.saturating_add(half_b).saturating_add(rgba_b)
    }

    #[must_use]
    pub(crate) fn retained_slot_count(&self) -> usize {
        let state = self.pool.lock().unwrap_or_else(PoisonError::into_inner);
        state.scalar_f32.len() + state.packed_half_rgba.len() + state.rgba_pixels.len()
    }
}

/// RAII checkout guard for a buffer leased from `TransientGpuBufferArena`.
///
/// Normal drop returns the buffer to the arena for zero-allocation reuse on subsequent frames/tiles.
/// Calling [`Self::discard_on_error`] (or marking poisoned) drops the buffer and invalidates pooled
/// [`CommandStream`]s so stale descriptors can never reference freed handles.
pub(crate) struct CheckedOutArenaSlot<'a, T: ArenaElement> {
    pipeline: &'a FilmicComputePipeline,
    buf: Option<TypedBuffer<T>>,
    discard: bool,
}

impl<'a, T: ArenaElement> CheckedOutArenaSlot<'a, T> {
    const fn new(pipeline: &'a FilmicComputePipeline, buf: TypedBuffer<T>) -> Self {
        Self {
            pipeline,
            buf: Some(buf),
            discard: false,
        }
    }

    /// Marks this slot for drop + stream invalidation instead of returning it to the arena.
    pub(crate) fn discard_on_error(mut self) {
        self.discard = true;
        drop(self);
    }
}

impl<T: ArenaElement> Deref for CheckedOutArenaSlot<'_, T> {
    type Target = TypedBuffer<T>;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match &self.buf {
            Some(buf) => buf,
            None => unreachable!("CheckedOutArenaSlot accessed after drop"),
        }
    }
}

impl<T: ArenaElement> Drop for CheckedOutArenaSlot<'_, T> {
    fn drop(&mut self) {
        if let Some(buf) = self.buf.take() {
            if self.discard {
                drop(buf);
                self.pipeline.invalidate_command_streams();
            } else if self.pipeline.transient_arena.return_raw(buf) {
                self.pipeline.invalidate_command_streams();
            }
        }
    }
}

/// Provenance of a [`GpuPassTimingRecord`] measurement (`Gate H` honesty contract).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TimingSource {
    /// Hardware/driver compute-shader timestamps from `VkQueryPool` (`CommandStream::timestamp`).
    GpuTimestampQuery,
    /// Host monotonic clock (`Stopwatch`) around submission/wait when hardware timestamp queries
    /// are unsupported by the active backend (e.g. `wgpu` / `wasm32`).
    HostStageClock,
}

/// Single timed GPU compute pass or stage entry inside a [`PipelineTimingSnapshot`].
#[derive(Debug, Clone, PartialEq)]
pub struct GpuPassTimingRecord {
    pub pass_name: String,
    pub duration_ms: f64,
    pub source: TimingSource,
}

/// Structured per-pass timing telemetry captured from the most recent instrumented dispatch.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PipelineTimingSnapshot {
    pub total_ms: f64,
    pub source: Option<TimingSource>,
    pub passes: Vec<GpuPassTimingRecord>,
}

/// Opt-in per-pass GPU timestamp / host-stage clock recorder with zero overhead when disabled.
pub(crate) struct PassTimerRecorder {
    enabled: bool,
    gpu_queries_ok: bool,
    pass_names: Vec<Cow<'static, str>>,
    host_started: Option<Stopwatch>,
}

impl PassTimerRecorder {
    #[must_use]
    pub(crate) fn new(enabled: bool) -> Self {
        Self {
            enabled,
            gpu_queries_ok: enabled,
            pass_names: Vec::new(),
            host_started: enabled.then(Stopwatch::start),
        }
    }

    pub(crate) fn begin_pass(&mut self, stream: &mut CommandStream, pass_name: &str) {
        if !self.enabled {
            return;
        }
        self.pass_names.push(intern_pass_name(pass_name));
        if self.gpu_queries_ok {
            let label = format!("{pass_name}{TIMESTAMP_START_SUFFIX}");
            if let Err(err) = stream.timestamp(&label) {
                log::debug!("GPU timestamp start query unavailable for {pass_name}: {err}");
                self.gpu_queries_ok = false;
            }
        }
    }

    pub(crate) fn end_pass(&mut self, stream: &mut CommandStream, pass_name: &str) {
        if !self.enabled || !self.gpu_queries_ok {
            return;
        }
        let label = format!("{pass_name}{TIMESTAMP_END_SUFFIX}");
        if let Err(err) = stream.timestamp(&label) {
            log::debug!("GPU timestamp end query unavailable for {pass_name}: {err}");
            self.gpu_queries_ok = false;
        }
    }

    /// Finalizes the snapshot after `stream.wait()` completes and publishes it onto `pipeline`.
    pub(crate) fn finish_into(self, pipeline: &FilmicComputePipeline, stream: &CommandStream) {
        if !self.enabled {
            return;
        }
        let host_ms = self
            .host_started
            .map_or(0.0, |sw| sw.elapsed_ms_f64().max(0.0));
        let timestamp_results = if self.gpu_queries_ok {
            match stream.timestamp_results_ms() {
                Ok(results) => Some(results),
                Err(err) => {
                    log::debug!(
                        "GPU timestamp readback unavailable, using host stage clock: {err}"
                    );
                    None
                }
            }
        } else {
            None
        };
        let snapshot = if let Some(results) = timestamp_results
            && !results.is_empty()
        {
            let mut passes = Vec::with_capacity(self.pass_names.len());
            let mut total_ms = 0.0_f64;
            for name in &self.pass_names {
                let start_key = format!("{name}{TIMESTAMP_START_SUFFIX}");
                let end_key = format!("{name}{TIMESTAMP_END_SUFFIX}");
                if let (Some((_, s_ms)), Some((_, e_ms))) = (
                    results.iter().find(|(lbl, _)| lbl == &start_key),
                    results.iter().find(|(lbl, _)| lbl == &end_key),
                ) {
                    let dur = (e_ms - s_ms).max(0.0);
                    total_ms += dur;
                    passes.push(GpuPassTimingRecord {
                        pass_name: name.as_ref().to_owned(),
                        duration_ms: dur,
                        source: TimingSource::GpuTimestampQuery,
                    });
                }
            }
            if passes.is_empty() {
                Self::host_fallback_snapshot(&self.pass_names, host_ms)
            } else {
                PipelineTimingSnapshot {
                    total_ms,
                    source: Some(TimingSource::GpuTimestampQuery),
                    passes,
                }
            }
        } else {
            Self::host_fallback_snapshot(&self.pass_names, host_ms)
        };
        *pipeline
            .last_timing_snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = snapshot;
    }

    fn host_fallback_snapshot(
        pass_names: &[Cow<'static, str>],
        host_ms: f64,
    ) -> PipelineTimingSnapshot {
        let label = if pass_names.is_empty() {
            PASS_NAME_GPU_SUBMIT_WAIT.to_owned()
        } else {
            pass_names.join("+")
        };
        PipelineTimingSnapshot {
            total_ms: host_ms,
            source: Some(TimingSource::HostStageClock),
            passes: vec![GpuPassTimingRecord {
                pass_name: label,
                duration_ms: host_ms,
                source: TimingSource::HostStageClock,
            }],
        }
    }
}

impl FilmicComputePipeline {
    /// Checks out a reusable `f32` storage buffer of at least `min_capacity` elements from the
    /// lifetime-aliased GPU transient arena.
    pub(crate) fn arena_checkout_f32(
        &self,
        min_capacity: usize,
    ) -> Result<CheckedOutArenaSlot<'_, f32>> {
        let (buf, evicted) = self
            .transient_arena
            .checkout_raw::<f32>(&self.device, min_capacity)?;
        if evicted {
            self.invalidate_command_streams();
        }
        Ok(CheckedOutArenaSlot::new(self, buf))
    }

    /// Checks out a reusable `RgbaPixel` (`[f32; 4]`) storage buffer of at least `min_capacity`
    /// elements from the lifetime-aliased GPU transient arena.
    pub(crate) fn arena_checkout_rgba(
        &self,
        min_capacity: usize,
    ) -> Result<CheckedOutArenaSlot<'_, RgbaPixel>> {
        let (buf, evicted) = self
            .transient_arena
            .checkout_raw::<RgbaPixel>(&self.device, min_capacity)?;
        if evicted {
            self.invalidate_command_streams();
        }
        Ok(CheckedOutArenaSlot::new(self, buf))
    }

    /// Trims oversized idle buffers from `TransientGpuBufferArena` beyond
    /// [`Self::max_retained_scratch_pixels`].
    pub(crate) fn trim_transient_arena(&self) -> bool {
        self.transient_arena
            .trim_oversized(self.max_retained_scratch_pixels())
    }

    /// Cumulative transient arena buffer reuse hits across all untiled & tiled dispatches.
    #[must_use]
    pub fn arena_reuse_count(&self) -> u64 {
        self.transient_arena.reuse_count()
    }

    /// Cumulative fresh GPU buffer allocations made by `TransientGpuBufferArena`.
    #[must_use]
    pub fn arena_alloc_count(&self) -> u64 {
        self.transient_arena.alloc_count()
    }

    /// Cumulative suballocations served from backing Vulkan [`gpu_compute::vulkan::Heap`] slabs.
    #[must_use]
    pub fn arena_vk_heap_suballoc_count(&self) -> u64 {
        self.transient_arena.vk_heap_suballoc_count()
    }

    /// Total idle VRAM bytes currently retained inside `TransientGpuBufferArena`.
    #[must_use]
    pub fn arena_retained_bytes(&self) -> u64 {
        self.transient_arena.retained_bytes()
    }

    /// Total idle buffer slots currently pooled inside `TransientGpuBufferArena`.
    #[must_use]
    pub fn arena_retained_slot_count(&self) -> usize {
        self.transient_arena.retained_slot_count()
    }

    /// Enables or disables opt-in per-pass GPU timing telemetry (`VkQueryPool` timestamps when
    /// available, honestly falling back to [`TimingSource::HostStageClock`] otherwise).
    pub fn set_gpu_pass_timings_enabled(&self, enabled: bool) {
        self.gpu_timing_enabled.store(enabled, Ordering::Release);
    }

    /// Returns `true` when opt-in per-pass GPU timing telemetry is enabled on `self`.
    #[must_use]
    pub fn is_gpu_pass_timings_enabled(&self) -> bool {
        self.gpu_timing_enabled.load(Ordering::Acquire)
    }

    /// Returns the most recently captured [`PipelineTimingSnapshot`].
    #[must_use]
    pub fn last_gpu_timing_snapshot(&self) -> PipelineTimingSnapshot {
        self.last_timing_snapshot
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Cumulative count of double-buffered async tile overlaps executed on `self`.
    #[must_use]
    pub fn async_tile_overlap_count(&self) -> u64 {
        self.async_tile_overlaps.load(Ordering::Acquire)
    }

    /// Cumulative count of fused Bayer tiled pre-grade + grade dispatches executed without a
    /// full-frame intermediate `rec2020_plane` host allocation.
    #[must_use]
    pub fn fused_bayer_tiled_dispatch_count(&self) -> u64 {
        self.fused_bayer_tiled_dispatches.load(Ordering::Acquire)
    }

    /// Cumulative count of fused X-Trans tiled pre-grade dispatches (`auto_ca` + `demosaic_xtrans`
    /// + `VST` + `RL deconv` per tile on GPU with zero full-frame intermediate host round-trips).
    #[must_use]
    pub fn fused_xtrans_tiled_dispatch_count(&self) -> u64 {
        self.fused_xtrans_tiled_dispatches.load(Ordering::Acquire)
    }
}
