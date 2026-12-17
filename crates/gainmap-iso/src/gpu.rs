//! `gpu-compute` WGSL compute pipeline for ISO 21496-1 gain-map synthesis across Vulkan, Metal,
//! DX12, and WebGPU.

use std::sync::Arc;

use gpu_compute::{
    CommandStream, ComputeDevice, ComputeKernel, Dispatch, KernelId, TypedBuffer,
    layout::ShaderType,
};

use crate::{
    GainMapError, GainMapGamut, ShoulderHeadroomConfig, SynthesizedGainMap,
    shaders::gainmap_shaders,
};

const GAINMAP_KERNEL_ID: KernelId = KernelId::new("gainmap_iso");
const WORKGROUP_SIZE_X: u32 = 64;
/// WebGPU / Vulkan 1.0 universal `maxComputeWorkgroupsPerDimension` limit (`65,535`).
const MAX_WORKGROUPS_PER_DIM: u32 = 65_535;
const MAX_WORDS_PER_DISPATCH: usize =
    (MAX_WORKGROUPS_PER_DIM as usize) * (WORKGROUP_SIZE_X as usize);
const PIXELS_PER_WORD: usize = 4;
const BYTES_PER_WORD: usize = 4;
const RGB_CHANNELS: usize = 3;
const MIN_DOWNSAMPLE_DIM: u32 = 4;
const MIN_STEP: u32 = 1;
const MIN_ALLOC_WORDS: usize = 1;
const SINGLE_WORKGROUP_AXIS: u32 = 1;
const MIN_ONSET_LINEAR: f32 = 0.0;
const MAX_ONSET_LINEAR: f32 = 0.98;
const MIN_SHOULDER_SPAN: f32 = 1.0e-4;
const MIN_PEAK_MIX: f32 = 0.0;
const MAX_PEAK_MIX: f32 = 1.0;

#[cfg(target_arch = "wasm32")]
const ERR_WASM_SYNC_UNSUPPORTED: &str = "synchronous GPU readback is unsupported on wasm32; call GainMapGpuSynthesizer::synthesize_async";

/// 48-byte push constants matching `GainMapPushConstants` in `src/shaders/gainmap_iso.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, bytemuck::Pod, bytemuck::Zeroable, ShaderType)]
struct GainMapPushConstants {
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
    step: u32,
    word_count: u32,
    luma_r: f32,
    luma_g: f32,
    luma_b: f32,
    onset_linear: f32,
    inv_span: f32,
    peak_mix: f32,
}

#[derive(Clone, Copy, Debug)]
struct PreparedGainMapJob {
    src_width: u32,
    src_height: u32,
    dst_width: u32,
    dst_height: u32,
    dst_pixels: usize,
    step: u32,
    headroom: f32,
    luma: [f32; RGB_CHANNELS],
    onset_linear: f32,
    inv_span: f32,
    peak_mix: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct GainMapChunk {
    origin_x: u32,
    origin_y: u32,
    width: u32,
    height: u32,
}

fn prepare_gainmap_job(
    rgb8: &[u8],
    width: u32,
    height: u32,
    gamut: GainMapGamut,
    config: ShoulderHeadroomConfig,
) -> Result<Option<PreparedGainMapJob>, GainMapError> {
    let headroom = config.sanitized_headroom();
    if headroom <= 0.0 || width == 0 || height == 0 {
        return Ok(None);
    }
    let expected = (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| {
            GainMapError::InvalidDimensions("gain-map RGB byte length overflow".to_owned())
        })?;
    if rgb8.len() != expected {
        return Err(GainMapError::InvalidDimensions(format!(
            "rgb8 len {} != expected {expected}",
            rgb8.len()
        )));
    }
    let step = if width >= MIN_DOWNSAMPLE_DIM && height >= MIN_DOWNSAMPLE_DIM {
        config.downsample_factor.max(MIN_STEP)
    } else {
        MIN_STEP
    };
    let dst_width = width.div_ceil(step);
    let dst_height = height.div_ceil(step);
    let dst_pixels = (dst_width as usize)
        .checked_mul(dst_height as usize)
        .ok_or_else(|| {
            GainMapError::InvalidDimensions("gain-map destination pixel count overflow".to_owned())
        })?;
    let onset_linear = config
        .onset_linear
        .clamp(MIN_ONSET_LINEAR, MAX_ONSET_LINEAR);
    let inv_span = 1.0 / (config.ceiling_linear - onset_linear).max(MIN_SHOULDER_SPAN);
    Ok(Some(PreparedGainMapJob {
        src_width: width,
        src_height: height,
        dst_width,
        dst_height,
        dst_pixels,
        step,
        headroom,
        luma: gamut.luma_weights(),
        onset_linear,
        inv_span,
        peak_mix: config.peak_channel_mix.clamp(MIN_PEAK_MIX, MAX_PEAK_MIX),
    }))
}

fn plan_gainmap_chunks(
    job: &PreparedGainMapJob,
    max_words_per_dispatch: usize,
    max_binding_bytes: usize,
) -> Result<Vec<GainMapChunk>, GainMapError> {
    let word_cap = max_words_per_dispatch.clamp(MIN_ALLOC_WORDS, MAX_WORDS_PER_DISPATCH);
    let dst_w = job.dst_width as usize;
    let dst_h = job.dst_height as usize;
    let step = job.step as usize;
    let src_row_bytes = (job.src_width as usize)
        .checked_mul(RGB_CHANNELS)
        .ok_or_else(|| {
            GainMapError::InvalidDimensions("gain-map source row byte overflow".to_owned())
        })?;
    let dst_row_src_bytes = src_row_bytes.saturating_mul(step).max(1);

    let max_pixels_by_words = word_cap.saturating_mul(PIXELS_PER_WORD);
    let mut rows_by_words = max_pixels_by_words / dst_w.max(1);
    while rows_by_words > 0
        && rows_by_words
            .saturating_mul(dst_w)
            .div_ceil(PIXELS_PER_WORD)
            > word_cap
    {
        rows_by_words -= 1;
    }
    let rows_by_binding = max_binding_bytes / dst_row_src_bytes;
    let strip_rows = rows_by_words.min(rows_by_binding).min(dst_h);

    let mut chunks = Vec::new();
    if strip_rows >= 1 {
        let step_h = u32::try_from(strip_rows)
            .map_err(|_| GainMapError::Gpu("strip height overflow".to_owned()))?;
        let mut y0 = 0_u32;
        while y0 < job.dst_height {
            let chunk_h = (job.dst_height - y0).min(step_h);
            chunks.push(GainMapChunk {
                origin_x: 0,
                origin_y: y0,
                width: job.dst_width,
                height: chunk_h,
            });
            y0 += chunk_h;
        }
        return Ok(chunks);
    }

    let bytes_per_dst_col = step
        .checked_mul(step)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| {
            GainMapError::InvalidDimensions("gain-map step byte stride overflow".to_owned())
        })?
        .max(1);
    let cols_by_binding = max_binding_bytes / bytes_per_dst_col;
    let tile_cols = max_pixels_by_words.min(cols_by_binding).min(dst_w);
    if tile_cols == 0 {
        return Err(GainMapError::Gpu(
            "device storage buffer limit too small for a single gain-map sample".to_owned(),
        ));
    }
    let step_w = u32::try_from(tile_cols)
        .map_err(|_| GainMapError::Gpu("tile width overflow".to_owned()))?;
    for y0 in 0..job.dst_height {
        let mut x0 = 0_u32;
        while x0 < job.dst_width {
            let chunk_w = (job.dst_width - x0).min(step_w);
            chunks.push(GainMapChunk {
                origin_x: x0,
                origin_y: y0,
                width: chunk_w,
                height: 1,
            });
            x0 += chunk_w;
        }
    }
    Ok(chunks)
}

fn pack_rgb_bytes_to_u32_words(bytes: &[u8]) -> Vec<u32> {
    let word_len = bytes.len().div_ceil(BYTES_PER_WORD).max(MIN_ALLOC_WORDS);
    let mut words = vec![0_u32; word_len];
    let (full, rem) = bytes.as_chunks::<BYTES_PER_WORD>();
    for (slot, &quad) in words.iter_mut().zip(full) {
        *slot = u32::from_le_bytes(quad);
    }
    if !rem.is_empty() {
        let mut tail = [0_u8; BYTES_PER_WORD];
        tail[..rem.len()].copy_from_slice(rem);
        words[full.len()] = u32::from_le_bytes(tail);
    }
    words
}

fn pack_chunk_source_words(
    rgb8: &[u8],
    job: &PreparedGainMapJob,
    chunk: GainMapChunk,
) -> (Vec<u32>, u32, u32) {
    let col_start = chunk.origin_x.saturating_mul(job.step);
    let row_start = chunk.origin_y.saturating_mul(job.step);
    let col_end = chunk
        .origin_x
        .saturating_add(chunk.width)
        .saturating_mul(job.step)
        .min(job.src_width);
    let row_end = chunk
        .origin_y
        .saturating_add(chunk.height)
        .saturating_mul(job.step)
        .min(job.src_height);
    let sub_w = col_end.saturating_sub(col_start);
    let sub_h = row_end.saturating_sub(row_start);
    let full_row_bytes = (job.src_width as usize) * RGB_CHANNELS;

    if col_start == 0 && sub_w == job.src_width {
        let start = (row_start as usize) * full_row_bytes;
        let end = (row_end as usize) * full_row_bytes;
        return (pack_rgb_bytes_to_u32_words(&rgb8[start..end]), sub_w, sub_h);
    }

    let sub_row_bytes = (sub_w as usize) * RGB_CHANNELS;
    let col_offset = (col_start as usize) * RGB_CHANNELS;
    let mut sub_rgb = Vec::with_capacity(sub_row_bytes * (sub_h as usize));
    for row in (row_start as usize)..(row_end as usize) {
        let start = row * full_row_bytes + col_offset;
        sub_rgb.extend_from_slice(&rgb8[start..start + sub_row_bytes]);
    }
    (pack_rgb_bytes_to_u32_words(&sub_rgb), sub_w, sub_h)
}

fn append_unpacked_gray8(dst: &mut Vec<u8>, words: &[u32], pixel_count: usize) {
    let mut remaining = pixel_count;
    for &word in words {
        let bytes = word.to_le_bytes();
        let take = remaining.min(PIXELS_PER_WORD);
        dst.extend_from_slice(&bytes[..take]);
        remaining -= take;
        if remaining == 0 {
            break;
        }
    }
}

fn device_max_binding_bytes(device: &dyn ComputeDevice) -> usize {
    let caps = device.caps();
    let raw = caps.max_storage_buffer_range.min(caps.max_buffer_size);
    usize::try_from(raw).unwrap_or(usize::MAX)
}

/// Reusable compiled `gpu-compute` WGSL kernel handle for gain-map synthesis.
#[derive(Clone)]
pub struct GainMapGpuSynthesizer {
    device: Arc<dyn ComputeDevice>,
    kernel: Arc<dyn ComputeKernel>,
}

impl std::fmt::Debug for GainMapGpuSynthesizer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GainMapGpuSynthesizer")
            .field("kernel_id", &self.kernel.id())
            .finish_non_exhaustive()
    }
}

impl GainMapGpuSynthesizer {
    /// Compiles `gainmap_iso.tmpl.wgsl` against `device` via `ComputeDevice::compile_template`.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if shader compilation fails.
    pub fn new(device: Arc<dyn ComputeDevice>) -> gpu_compute::Result<Self> {
        let kernel = device.compile_template(
            GAINMAP_KERNEL_ID,
            &gainmap_shaders::gainmap_iso::Params {}.template(),
        )?;
        Ok(Self { device, kernel })
    }

    fn record_chunk_dispatch(
        &self,
        rgb8: &[u8],
        job: &PreparedGainMapJob,
        chunk: GainMapChunk,
    ) -> Result<(CommandStream, TypedBuffer<u32>, TypedBuffer<u32>, usize), GainMapError> {
        let chunk_pixels = (chunk.width as usize)
            .checked_mul(chunk.height as usize)
            .ok_or_else(|| {
                GainMapError::InvalidDimensions("gain-map chunk pixel overflow".to_owned())
            })?;
        let dst_words = chunk_pixels.div_ceil(PIXELS_PER_WORD).max(MIN_ALLOC_WORDS);
        let word_count = u32::try_from(dst_words)
            .map_err(|_| GainMapError::Gpu("gain-map dst_words overflow".to_owned()))?;
        let groups_x = word_count
            .div_ceil(WORKGROUP_SIZE_X)
            .max(SINGLE_WORKGROUP_AXIS);
        if groups_x > MAX_WORKGROUPS_PER_DIM {
            return Err(GainMapError::Gpu(format!(
                "gain-map chunk workgroup count {groups_x} exceeds limit {MAX_WORKGROUPS_PER_DIM}"
            )));
        }

        let (src_words, sub_src_w, sub_src_h) = pack_chunk_source_words(rgb8, job, chunk);
        let src_buf = TypedBuffer::<u32>::storage_from(&self.device, &src_words)
            .map_err(|e| GainMapError::Gpu(format!("src buffer alloc: {e}")))?;
        let dst_buf = TypedBuffer::<u32>::storage(&self.device, dst_words)
            .map_err(|e| GainMapError::Gpu(format!("dst buffer alloc: {e}")))?;

        let [luma_r, luma_g, luma_b] = job.luma;
        let pc = GainMapPushConstants {
            src_width: sub_src_w,
            src_height: sub_src_h,
            dst_width: chunk.width,
            dst_height: chunk.height,
            step: job.step,
            word_count,
            luma_r,
            luma_g,
            luma_b,
            onset_linear: job.onset_linear,
            inv_span: job.inv_span,
            peak_mix: job.peak_mix,
        };

        let mut stream = CommandStream::recording(Arc::clone(&self.device))
            .map_err(|e| GainMapError::Gpu(format!("gainmap stream: {e}")))?;
        stream
            .dispatch_pushed(
                self.kernel.as_ref(),
                Dispatch::new(groups_x, SINGLE_WORKGROUP_AXIS, SINGLE_WORKGROUP_AXIS),
                &[&src_buf, &dst_buf],
                &pc,
            )
            .map_err(|e| GainMapError::Gpu(format!("gainmap dispatch: {e}")))?;
        Ok((stream, src_buf, dst_buf, chunk_pixels))
    }

    /// Dispatches the WGSL gain-map synthesis kernel synchronously on native targets and reads
    /// back [`SynthesizedGainMap`]. Images exceeding `65,535 * 64 * 4` (`16,776,960`) output
    /// pixels or the device's `max_storage_buffer_range` are automatically chunked into bounded
    /// dispatches.
    ///
    /// On `wasm32-unknown-unknown`, synchronous buffer mapping is unsupported by browser WebGPU;
    /// this method returns an error directing callers to [`Self::synthesize_async`].
    ///
    /// # Errors
    ///
    /// Returns [`GainMapError`] if validation, buffer allocation, dispatch, or readback fails, or
    /// on `wasm32`.
    pub fn synthesize(
        &self,
        rgb8: &[u8],
        width: u32,
        height: u32,
        gamut: GainMapGamut,
        config: ShoulderHeadroomConfig,
    ) -> Result<Option<SynthesizedGainMap>, GainMapError> {
        let Some(job) = prepare_gainmap_job(rgb8, width, height, gamut, config)? else {
            return Ok(None);
        };
        #[cfg(target_arch = "wasm32")]
        {
            Err(GainMapError::Gpu(format!(
                "{ERR_WASM_SYNC_UNSUPPORTED} ({}x{}, kernel {})",
                job.dst_width,
                job.dst_height,
                self.kernel.id()
            )))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let max_binding = device_max_binding_bytes(self.device.as_ref());
            let chunks = plan_gainmap_chunks(&job, MAX_WORDS_PER_DISPATCH, max_binding)?;
            let mut gray8 = Vec::with_capacity(job.dst_pixels);
            for chunk in chunks {
                let (mut stream, _src_buf, dst_buf, chunk_pixels) =
                    self.record_chunk_dispatch(rgb8, &job, chunk)?;
                stream
                    .submit_and_wait()
                    .map_err(|e| GainMapError::Gpu(format!("gainmap submit: {e}")))?;
                let out_words = dst_buf
                    .read()
                    .map_err(|e| GainMapError::Gpu(format!("gainmap readback: {e}")))?;
                append_unpacked_gray8(&mut gray8, &out_words, chunk_pixels);
            }
            Ok(Some(SynthesizedGainMap {
                width: job.dst_width,
                height: job.dst_height,
                headroom_stops: job.headroom,
                gray8,
            }))
        }
    }

    /// Asynchronously dispatches the WGSL gain-map synthesis kernel and awaits GPU staging buffer
    /// readback across both `wasm32-unknown-unknown` (WebGPU `mapAsync`) and native backends.
    ///
    /// # Errors
    ///
    /// Returns [`GainMapError`] if validation, buffer allocation, dispatch, or async readback
    /// fails.
    pub async fn synthesize_async(
        &self,
        rgb8: &[u8],
        width: u32,
        height: u32,
        gamut: GainMapGamut,
        config: ShoulderHeadroomConfig,
    ) -> Result<Option<SynthesizedGainMap>, GainMapError> {
        let Some(job) = prepare_gainmap_job(rgb8, width, height, gamut, config)? else {
            return Ok(None);
        };
        let max_binding = device_max_binding_bytes(self.device.as_ref());
        let chunks = plan_gainmap_chunks(&job, MAX_WORDS_PER_DISPATCH, max_binding)?;
        let mut gray8 = Vec::with_capacity(job.dst_pixels);
        for chunk in chunks {
            let (mut stream, src_buf, dst_buf, chunk_pixels) =
                self.record_chunk_dispatch(rgb8, &job, chunk)?;
            #[cfg(not(target_arch = "wasm32"))]
            stream
                .submit_and_wait()
                .map_err(|e| GainMapError::Gpu(format!("gainmap submit: {e}")))?;
            #[cfg(target_arch = "wasm32")]
            stream
                .submit_async()
                .map_err(|e| GainMapError::Gpu(format!("gainmap submit_async: {e}")))?;
            let out_words = dst_buf
                .read_async(self.device.as_ref())
                .await
                .map_err(|e| GainMapError::Gpu(format!("gainmap async readback: {e}")))?;
            drop((stream, src_buf));
            append_unpacked_gray8(&mut gray8, &out_words, chunk_pixels);
        }
        Ok(Some(SynthesizedGainMap {
            width: job.dst_width,
            height: job.dst_height,
            headroom_stops: job.headroom,
            gray8,
        }))
    }
}

/// One-shot convenience wrapper compiling and running `gainmap_iso.tmpl.wgsl` on `device`.
///
/// For `wasm32-unknown-unknown` WebGPU callers, use [`GainMapGpuSynthesizer::synthesize_async`].
///
/// # Errors
///
/// Returns [`GainMapError`] if compilation, validation, dispatch, or readback fails.
pub fn synthesize_display_gain_map_gpu(
    device: Arc<dyn ComputeDevice>,
    rgb8: &[u8],
    width: u32,
    height: u32,
    gamut: GainMapGamut,
    config: ShoulderHeadroomConfig,
) -> Result<Option<SynthesizedGainMap>, GainMapError> {
    GainMapGpuSynthesizer::new(device)
        .map_err(|e| GainMapError::Gpu(format!("gainmap shader compile: {e}")))?
        .synthesize(rgb8, width, height, gamut, config)
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use super::*;
    use crate::synthesize_display_gain_map_simd;

    fn open_test_device() -> Option<Arc<dyn ComputeDevice>> {
        if let Ok(ctx) = gpu_compute::vulkan::Context::new() {
            return Some(Arc::new(ctx));
        }
        #[cfg(any(target_os = "macos", target_os = "ios", target_os = "windows"))]
        if let Ok(dev) = gpu_compute::wgpu::WgpuDevice::new() {
            return Some(Arc::new(dev));
        }
        None
    }

    fn block_on_ready<F: Future>(fut: F) -> F::Output {
        let mut pinned = pin!(fut);
        let mut cx = Context::from_waker(Waker::noop());
        loop {
            match pinned.as_mut().poll(&mut cx) {
                Poll::Ready(out) => return out,
                Poll::Pending => std::thread::yield_now(),
            }
        }
    }

    #[test]
    fn chunk_planner_bounds_workgroups_for_tall_and_ultrawide_frames() {
        let tall = PreparedGainMapJob {
            src_width: 4096,
            src_height: 4100,
            dst_width: 4096,
            dst_height: 4100,
            dst_pixels: 4096 * 4100,
            step: 1,
            headroom: 1.0,
            luma: GainMapGamut::Srgb.luma_weights(),
            onset_linear: 0.42,
            inv_span: 1.0 / 0.58,
            peak_mix: 0.15,
        };
        let tall_chunks = plan_gainmap_chunks(&tall, MAX_WORDS_PER_DISPATCH, usize::MAX).unwrap();
        assert_eq!(tall_chunks.len(), 2);
        let covered_rows: u32 = tall_chunks.iter().map(|c| c.height).sum();
        assert_eq!(covered_rows, 4100);
        for c in &tall_chunks {
            let words = ((c.width as usize) * (c.height as usize)).div_ceil(PIXELS_PER_WORD);
            assert!(words.div_ceil(WORKGROUP_SIZE_X as usize) <= MAX_WORKGROUPS_PER_DIM as usize);
        }

        let wide_px = MAX_WORDS_PER_DISPATCH * PIXELS_PER_WORD + 37;
        let wide_w = u32::try_from(wide_px).unwrap();
        let ultrawide = PreparedGainMapJob {
            src_width: wide_w,
            src_height: 2,
            dst_width: wide_w,
            dst_height: 2,
            dst_pixels: wide_px * 2,
            step: 1,
            headroom: 1.0,
            luma: GainMapGamut::Srgb.luma_weights(),
            onset_linear: 0.42,
            inv_span: 1.0 / 0.58,
            peak_mix: 0.15,
        };
        let wide_chunks =
            plan_gainmap_chunks(&ultrawide, MAX_WORDS_PER_DISPATCH, usize::MAX).unwrap();
        assert_eq!(wide_chunks.len(), 4);
        for c in &wide_chunks {
            let words = ((c.width as usize) * (c.height as usize)).div_ceil(PIXELS_PER_WORD);
            assert!(words.div_ceil(WORKGROUP_SIZE_X as usize) <= MAX_WORKGROUPS_PER_DIM as usize);
        }
    }

    #[test]
    fn gpu_async_and_over_65535_workgroups_match_cpu_simd_oracle() {
        let Some(device) = open_test_device() else {
            return;
        };
        let synth = GainMapGpuSynthesizer::new(device).expect("compile gainmap_iso");

        // 1. Verify async readback parity on an odd-dimension step=3 frame.
        let (small_w, small_h) = (73_u32, 41_u32);
        let mut small_rgb = Vec::with_capacity((small_w * small_h * 3) as usize);
        for idx in 0..(small_w * small_h) {
            let r = u8::try_from((idx * 13) & 0xFF).unwrap();
            let g = u8::try_from((idx * 7 + 90) & 0xFF).unwrap();
            let b = u8::try_from((idx * 29 + 180) & 0xFF).unwrap();
            small_rgb.extend_from_slice(&[r, g, b]);
        }
        let step3_cfg = ShoulderHeadroomConfig {
            downsample_factor: 3,
            ..ShoulderHeadroomConfig::with_headroom_stops(1.25)
        };
        let async_gm = block_on_ready(synth.synthesize_async(
            &small_rgb,
            small_w,
            small_h,
            GainMapGamut::DisplayP3,
            step3_cfg,
        ))
        .expect("synthesize_async")
        .expect("active gain map");
        let sync_gm = synth
            .synthesize(
                &small_rgb,
                small_w,
                small_h,
                GainMapGamut::DisplayP3,
                step3_cfg,
            )
            .expect("synthesize")
            .expect("active gain map");
        assert_eq!(async_gm.gray8, sync_gm.gray8);

        // 2. Real > 65,535-workgroup dispatch: 4096 x 4098 = 16,785,408 px = 4,196,352 words
        //    = 65,568 workgroups (> MAX_WORKGROUPS_PER_DIM = 65,535) at downsample_factor = 1.
        let (big_w, big_h) = (4096_u32, 4098_u32);
        let big_pixels = (big_w as usize) * (big_h as usize);
        assert!(
            big_pixels
                .div_ceil(PIXELS_PER_WORD)
                .div_ceil(WORKGROUP_SIZE_X as usize)
                > MAX_WORKGROUPS_PER_DIM as usize
        );
        let mut big_rgb = vec![0_u8; big_pixels * RGB_CHANNELS];
        // Populate diverse midtone + bright specular patches across both chunk bands (including
        // across the y = 4095 -> y = 4096 chunk boundary).
        let row_bytes = (big_w as usize) * RGB_CHANNELS;
        for row in [0_usize, 1, 2048, 4094, 4095, 4096, 4097] {
            let base = row * row_bytes;
            for x in 0..(big_w as usize) {
                let off = base + x * RGB_CHANNELS;
                let v = u8::try_from((x + row * 31) & 0xFF).unwrap();
                big_rgb[off] = v;
                big_rgb[off + 1] = v.saturating_add(15);
                big_rgb[off + 2] = v.saturating_sub(20);
            }
        }
        let step1_cfg = ShoulderHeadroomConfig {
            downsample_factor: 1,
            ..ShoulderHeadroomConfig::with_headroom_stops(1.5)
        };
        let gpu_big = synth
            .synthesize(&big_rgb, big_w, big_h, GainMapGamut::Srgb, step1_cfg)
            .expect("chunked high-MP GPU gain map")
            .expect("non-empty gain map");
        let cpu_big =
            synthesize_display_gain_map_simd(&big_rgb, big_w, big_h, GainMapGamut::Srgb, step1_cfg)
                .expect("CPU SIMD gain map");
        assert_eq!(gpu_big.width, big_w);
        assert_eq!(gpu_big.height, big_h);
        assert_eq!(gpu_big.gray8.len(), cpu_big.gray8.len());
        for row in [0_usize, 1, 2048, 4094, 4095, 4096, 4097] {
            let start = row * (big_w as usize);
            let end = start + (big_w as usize);
            let max_diff = gpu_big.gray8[start..end]
                .iter()
                .zip(&cpu_big.gray8[start..end])
                .map(|(&a, &b)| a.abs_diff(b))
                .max()
                .unwrap_or(0);
            assert!(
                max_diff <= 1,
                "row {row} chunked GPU vs CPU SIMD max diff {max_diff} > 1"
            );
        }
    }
}
