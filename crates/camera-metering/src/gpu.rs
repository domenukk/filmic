//! `gpu-compute` WGSL compute pipeline for atomic 2D `OKab` vectorscope (`64×64`) and 2D RGB
//! parade (`3×64×64`) histogram accumulation across Vulkan, Metal, DX12, and WebGPU.

use std::sync::Arc;

use gpu_compute::{
    CommandStream, ComputeDevice, ComputeKernel, Dispatch, KernelId, TypedBuffer,
    layout::ShaderType,
};

use crate::{
    error::CameraMeteringError,
    shaders::metering_shaders,
    vectorscope::{
        NormalizedScopes2dBins, RGB_PARADE_BIN_COUNT, RGB_PARADE_COLS, RawScopes2dCounts,
        VECTORSCOPE_BIN_COUNT, normalize_2d_scopes_counts,
    },
};

const SCOPES_KERNEL_ID: KernelId = KernelId::new("scopes_accumulate");
const WG_SIZE: u32 = 16;
const THREADS_PER_WG: u32 = WG_SIZE * WG_SIZE;
/// Balanced horizontal workgroup cap (`1024 <= 65_535`) avoiding idle trailing threads while
/// keeping `wg_y <= 65_535` up to `1024 * 65_535 * 256` (`> 17 GP`, beyond `u32::MAX` pixels).
const PREFERRED_MAX_WG_X: u32 = 1024;
/// WebGPU / Vulkan 1.0 universal `maxComputeWorkgroupsPerDimension` limit (`65,535`).
const MAX_WG_PER_DIM: u32 = 65_535;
const MIN_WG_COUNT: u32 = 1;
const RGB_CHANNELS: usize = 3;
const BYTES_PER_WORD: usize = 4;
const MIN_ALLOC_WORDS: usize = 1;

#[cfg(target_arch = "wasm32")]
const ERR_WASM_SYNC_UNSUPPORTED: &str = "synchronous GPU readback is unsupported on wasm32; call MeteringGpuAccumulator::accumulate_counts_async";

/// 16-byte push constants matching `ScopesAccumulatePushConstants` in `scopes_accumulate.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable, ShaderType)]
pub struct ScopesAccumulatePushConstants {
    /// Image width in pixels.
    pub width: u32,
    /// Image height in pixels.
    pub height: u32,
    /// Total pixel count (`width * height`).
    pub pixel_count: u32,
    /// Horizontal thread grid stride (`wg_x * 16`).
    pub grid_stride_x: u32,
}

fn validate_scopes_frame(
    rgb8: &[u8],
    width: u32,
    height: u32,
) -> Result<usize, CameraMeteringError> {
    if width == 0 || height == 0 {
        return Err(CameraMeteringError::InvalidDimensions { width, height });
    }
    let parade_cols_u32 = u32::try_from(RGB_PARADE_COLS).unwrap_or(64);
    if width.checked_mul(parade_cols_u32).is_none() {
        return Err(CameraMeteringError::LengthOverflow { width, height });
    }
    let pixels = (width as usize)
        .checked_mul(height as usize)
        .ok_or(CameraMeteringError::LengthOverflow { width, height })?;
    let byte_len = pixels
        .checked_mul(RGB_CHANNELS)
        .ok_or(CameraMeteringError::LengthOverflow { width, height })?;
    if rgb8.len() < byte_len {
        return Err(CameraMeteringError::BufferTooSmall {
            actual: rgb8.len(),
            expected: byte_len,
        });
    }
    Ok(byte_len)
}

fn compute_2d_scopes_grid(pixel_count: u32) -> Result<(u32, u32, u32), CameraMeteringError> {
    let total_wgs = pixel_count.div_ceil(THREADS_PER_WG).max(MIN_WG_COUNT);
    let wg_x = if total_wgs <= PREFERRED_MAX_WG_X.saturating_mul(MAX_WG_PER_DIM) {
        total_wgs.min(PREFERRED_MAX_WG_X)
    } else {
        total_wgs.min(MAX_WG_PER_DIM)
    };
    let wg_y = total_wgs.div_ceil(wg_x).max(MIN_WG_COUNT);
    if wg_x > MAX_WG_PER_DIM || wg_y > MAX_WG_PER_DIM {
        return Err(CameraMeteringError::Gpu(format!(
            "scopes dispatch grid ({wg_x}x{wg_y}) exceeds maxComputeWorkgroupsPerDimension ({MAX_WG_PER_DIM})"
        )));
    }
    let grid_stride_x = wg_x
        .checked_mul(WG_SIZE)
        .ok_or_else(|| CameraMeteringError::Gpu("scopes grid_stride_x overflow".to_owned()))?;
    Ok((wg_x, wg_y, grid_stride_x))
}

fn plan_row_bands(
    width: u32,
    height: u32,
    max_binding_bytes: usize,
) -> Result<Vec<(u32, u32)>, CameraMeteringError> {
    let row_bytes = (width as usize)
        .checked_mul(RGB_CHANNELS)
        .ok_or(CameraMeteringError::LengthOverflow { width, height })?;
    let max_bytes_per_band = max_binding_bytes.min(u32::MAX as usize);
    let rows_per_band = (max_bytes_per_band / row_bytes.max(1)).min(height as usize);
    if rows_per_band == 0 {
        return Err(CameraMeteringError::Gpu(format!(
            "frame row ({row_bytes} bytes) exceeds storage buffer binding limit ({max_bytes_per_band} bytes)"
        )));
    }
    let step_rows = u32::try_from(rows_per_band)
        .map_err(|_| CameraMeteringError::Gpu("band height overflows u32".to_owned()))?;
    let mut bands = Vec::new();
    let mut y0 = 0_u32;
    while y0 < height {
        let band_h = (height - y0).min(step_rows);
        bands.push((y0, band_h));
        y0 += band_h;
    }
    Ok(bands)
}

fn pack_rgb_slice_to_words(rgb_slice: &[u8]) -> Vec<u32> {
    let word_len = rgb_slice
        .len()
        .div_ceil(BYTES_PER_WORD)
        .max(MIN_ALLOC_WORDS);
    let mut src_words = vec![0_u32; word_len];
    let (full, rem) = rgb_slice.as_chunks::<BYTES_PER_WORD>();
    for (slot, &quad) in src_words.iter_mut().zip(full) {
        *slot = u32::from_le_bytes(quad);
    }
    if !rem.is_empty() {
        let mut tail = [0_u8; BYTES_PER_WORD];
        tail[..rem.len()].copy_from_slice(rem);
        src_words[full.len()] = u32::from_le_bytes(tail);
    }
    src_words
}

fn device_max_binding_bytes(device: &dyn ComputeDevice) -> usize {
    let caps = device.caps();
    let raw = caps.max_storage_buffer_range.min(caps.max_buffer_size);
    usize::try_from(raw).unwrap_or(usize::MAX)
}

/// Reusable compiled `gpu-compute` WGSL kernel handle for 2D vectorscope & RGB parade metering.
#[derive(Clone)]
pub struct MeteringGpuAccumulator {
    device: Arc<dyn ComputeDevice>,
    kernel: Arc<dyn ComputeKernel>,
}

impl std::fmt::Debug for MeteringGpuAccumulator {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MeteringGpuAccumulator")
            .field("kernel_id", &self.kernel.id())
            .finish_non_exhaustive()
    }
}

impl MeteringGpuAccumulator {
    /// Compiles `scopes_accumulate.tmpl.wgsl` against `device` via `ComputeDevice::compile_template`.
    ///
    /// # Errors
    ///
    /// Returns [`gpu_compute::DeviceError`] if shader compilation fails.
    pub fn new(device: Arc<dyn ComputeDevice>) -> gpu_compute::Result<Self> {
        let kernel = device.compile_template(
            SCOPES_KERNEL_ID,
            &metering_shaders::scopes_accumulate::Params {}.template(),
        )?;
        Ok(Self { device, kernel })
    }

    fn allocate_zeroed_histograms(
        &self,
    ) -> Result<(TypedBuffer<u32>, TypedBuffer<u32>), CameraMeteringError> {
        let zero_vec = vec![0_u32; VECTORSCOPE_BIN_COUNT];
        let zero_par = vec![0_u32; RGB_PARADE_BIN_COUNT];
        let vec_buf = TypedBuffer::<u32>::storage_from(&self.device, &zero_vec)
            .map_err(|e| CameraMeteringError::Gpu(format!("vectorscope buffer alloc: {e}")))?;
        let par_buf = TypedBuffer::<u32>::storage_from(&self.device, &zero_par)
            .map_err(|e| CameraMeteringError::Gpu(format!("parade buffer alloc: {e}")))?;
        Ok((vec_buf, par_buf))
    }

    fn dispatch_band(
        &self,
        rgb8: &[u8],
        width: u32,
        (y0, band_h): (u32, u32),
        vec_buf: &TypedBuffer<u32>,
        par_buf: &TypedBuffer<u32>,
    ) -> Result<(CommandStream, TypedBuffer<u32>), CameraMeteringError> {
        let row_bytes = (width as usize) * RGB_CHANNELS;
        let start = (y0 as usize) * row_bytes;
        let band_bytes = (band_h as usize) * row_bytes;
        let band_pixels = (width as usize) * (band_h as usize);
        let pixel_count = u32::try_from(band_pixels)
            .map_err(|_| CameraMeteringError::Gpu("band pixel count exceeds u32".to_owned()))?;
        let (wg_x, wg_y, grid_stride_x) = compute_2d_scopes_grid(pixel_count)?;

        let src_words = pack_rgb_slice_to_words(&rgb8[start..start + band_bytes]);
        let src_buf = TypedBuffer::<u32>::storage_from(&self.device, &src_words)
            .map_err(|e| CameraMeteringError::Gpu(format!("src buffer alloc: {e}")))?;
        let pc = ScopesAccumulatePushConstants {
            width,
            height: band_h,
            pixel_count,
            grid_stride_x,
        };
        let mut stream = CommandStream::recording(Arc::clone(&self.device))
            .map_err(|e| CameraMeteringError::Gpu(format!("scopes stream: {e}")))?;
        stream
            .dispatch_pushed(
                self.kernel.as_ref(),
                Dispatch::xy(wg_x, wg_y),
                &[&src_buf, vec_buf, par_buf],
                &pc,
            )
            .map_err(|e| CameraMeteringError::Gpu(format!("scopes dispatch: {e}")))?;
        Ok((stream, src_buf))
    }

    /// Dispatches the atomic WGSL kernel synchronously on native targets on packed `RGB8` bytes
    /// and reads back exact integer counts.
    ///
    /// On `wasm32-unknown-unknown`, synchronous buffer mapping is unsupported by browser WebGPU;
    /// this method returns an error directing callers to [`Self::accumulate_counts_async`].
    ///
    /// # Errors
    ///
    /// Returns [`CameraMeteringError`] if buffer validation, allocation, dispatch, or readback
    /// fails, or on `wasm32`.
    pub fn accumulate_counts(
        &self,
        rgb8: &[u8],
        width: u32,
        height: u32,
    ) -> Result<RawScopes2dCounts, CameraMeteringError> {
        let _validated_bytes = validate_scopes_frame(rgb8, width, height)?;
        #[cfg(target_arch = "wasm32")]
        {
            Err(CameraMeteringError::Gpu(format!(
                "{ERR_WASM_SYNC_UNSUPPORTED} ({width}x{height}, kernel {})",
                self.kernel.id()
            )))
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let bands = plan_row_bands(
                width,
                height,
                device_max_binding_bytes(self.device.as_ref()),
            )?;
            let (vec_buf, par_buf) = self.allocate_zeroed_histograms()?;
            for band in bands {
                let (mut stream, _src_buf) =
                    self.dispatch_band(rgb8, width, band, &vec_buf, &par_buf)?;
                stream
                    .submit_and_wait()
                    .map_err(|e| CameraMeteringError::Gpu(format!("scopes submit: {e}")))?;
            }
            let vectorscope_counts = vec_buf
                .read()
                .map_err(|e| CameraMeteringError::Gpu(format!("vectorscope readback: {e}")))?;
            let rgb_parade_counts = par_buf
                .read()
                .map_err(|e| CameraMeteringError::Gpu(format!("parade readback: {e}")))?;
            Ok(RawScopes2dCounts {
                vectorscope_counts,
                rgb_parade_counts,
            })
        }
    }

    /// Asynchronously dispatches the atomic WGSL kernel on packed `RGB8` bytes and awaits GPU
    /// staging readback across both `wasm32-unknown-unknown` (WebGPU `mapAsync`) and native
    /// backends.
    ///
    /// # Errors
    ///
    /// Returns [`CameraMeteringError`] if validation, buffer allocation, dispatch, or async
    /// readback fails.
    pub async fn accumulate_counts_async(
        &self,
        rgb8: &[u8],
        width: u32,
        height: u32,
    ) -> Result<RawScopes2dCounts, CameraMeteringError> {
        let _validated_bytes = validate_scopes_frame(rgb8, width, height)?;
        let bands = plan_row_bands(
            width,
            height,
            device_max_binding_bytes(self.device.as_ref()),
        )?;
        let (vec_buf, par_buf) = self.allocate_zeroed_histograms()?;
        let mut live_submissions = Vec::with_capacity(bands.len());
        for band in bands {
            let (mut stream, src_buf) =
                self.dispatch_band(rgb8, width, band, &vec_buf, &par_buf)?;
            #[cfg(not(target_arch = "wasm32"))]
            stream
                .submit_and_wait()
                .map_err(|e| CameraMeteringError::Gpu(format!("scopes submit: {e}")))?;
            #[cfg(target_arch = "wasm32")]
            stream
                .submit_async()
                .map_err(|e| CameraMeteringError::Gpu(format!("scopes submit_async: {e}")))?;
            live_submissions.push((stream, src_buf));
        }
        let vectorscope_counts = vec_buf
            .read_async(self.device.as_ref())
            .await
            .map_err(|e| CameraMeteringError::Gpu(format!("vectorscope async readback: {e}")))?;
        let rgb_parade_counts = par_buf
            .read_async(self.device.as_ref())
            .await
            .map_err(|e| CameraMeteringError::Gpu(format!("parade async readback: {e}")))?;
        drop(live_submissions);
        Ok(RawScopes2dCounts {
            vectorscope_counts,
            rgb_parade_counts,
        })
    }

    /// Dispatches the WGSL kernel synchronously on native targets and returns logarithmically
    /// normalized `[0.0..=1.0]` 2D grids.
    ///
    /// # Errors
    ///
    /// Returns [`CameraMeteringError`] if dispatch or readback fails, or on `wasm32`.
    pub fn accumulate_normalized(
        &self,
        rgb8: &[u8],
        width: u32,
        height: u32,
    ) -> Result<NormalizedScopes2dBins, CameraMeteringError> {
        let counts = self.accumulate_counts(rgb8, width, height)?;
        Ok(normalize_2d_scopes_counts(&counts))
    }

    /// Asynchronously dispatches the WGSL kernel and returns logarithmically normalized
    /// `[0.0..=1.0]` 2D grids across `wasm32-unknown-unknown` WebGPU and native backends.
    ///
    /// # Errors
    ///
    /// Returns [`CameraMeteringError`] if validation, dispatch, or async readback fails.
    pub async fn accumulate_normalized_async(
        &self,
        rgb8: &[u8],
        width: u32,
        height: u32,
    ) -> Result<NormalizedScopes2dBins, CameraMeteringError> {
        let counts = self.accumulate_counts_async(rgb8, width, height).await?;
        Ok(normalize_2d_scopes_counts(&counts))
    }
}

/// One-shot convenience helper returning raw integer 2D vectorscope and parade counts on `device`.
///
/// For `wasm32-unknown-unknown` WebGPU callers, use
/// [`MeteringGpuAccumulator::accumulate_counts_async`].
///
/// # Errors
///
/// Returns [`CameraMeteringError`] if shader compilation, dispatch, or readback fails.
pub fn accumulate_2d_scopes_counts_gpu(
    device: Arc<dyn ComputeDevice>,
    rgb8: &[u8],
    width: u32,
    height: u32,
) -> Result<RawScopes2dCounts, CameraMeteringError> {
    let acc = MeteringGpuAccumulator::new(device)
        .map_err(|e| CameraMeteringError::Gpu(format!("compile failed: {e}")))?;
    acc.accumulate_counts(rgb8, width, height)
}

/// One-shot convenience helper returning normalized `[0.0..=1.0]` 2D vectorscope and parade bins.
///
/// For `wasm32-unknown-unknown` WebGPU callers, use
/// [`MeteringGpuAccumulator::accumulate_normalized_async`].
///
/// # Errors
///
/// Returns [`CameraMeteringError`] if shader compilation, dispatch, or readback fails.
pub fn accumulate_2d_scopes_gpu(
    device: Arc<dyn ComputeDevice>,
    rgb8: &[u8],
    width: u32,
    height: u32,
) -> Result<NormalizedScopes2dBins, CameraMeteringError> {
    let counts = accumulate_2d_scopes_counts_gpu(device, rgb8, width, height)?;
    Ok(normalize_2d_scopes_counts(&counts))
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::{
        future::Future,
        pin::pin,
        task::{Context, Poll, Waker},
    };

    use super::*;
    use crate::compute_2d_scopes_counts_rgb8_simd;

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
    fn grid_and_band_planners_stay_within_workgroup_and_binding_limits() {
        for pixels in [1_u32, 256, 16_777_216, 50_331_648, u32::MAX / 3] {
            let (wg_x, wg_y, stride_x) = compute_2d_scopes_grid(pixels).unwrap();
            assert!(wg_x <= MAX_WG_PER_DIM && wg_y <= MAX_WG_PER_DIM);
            assert_eq!(stride_x, wg_x * WG_SIZE);
            assert!(
                u64::from(wg_x) * u64::from(wg_y) * u64::from(THREADS_PER_WG) >= u64::from(pixels)
            );
        }
        let bands = plan_row_bands(100, 10, 1200).unwrap();
        assert_eq!(bands, vec![(0, 4), (4, 4), (8, 2)]);
    }

    #[test]
    fn accumulate_counts_and_normalized_async_match_sync_and_simd() {
        let Some(device) = open_test_device() else {
            return;
        };
        let acc = MeteringGpuAccumulator::new(device).expect("compile scopes_accumulate");
        let (w, h) = (96_u32, 54_u32);
        let mut rgb = Vec::with_capacity((w * h * 3) as usize);
        for i in 0..(w * h) {
            rgb.push(u8::try_from((i * 5) & 0xFF).unwrap());
            rgb.push(u8::try_from((i * 11 + 40) & 0xFF).unwrap());
            rgb.push(u8::try_from((i * 17 + 120) & 0xFF).unwrap());
        }
        let sync_counts = acc.accumulate_counts(&rgb, w, h).expect("sync counts");
        let async_counts =
            block_on_ready(acc.accumulate_counts_async(&rgb, w, h)).expect("async counts");
        let cpu_counts = compute_2d_scopes_counts_rgb8_simd(&rgb, w, h);
        assert_eq!(
            async_counts.vectorscope_counts,
            sync_counts.vectorscope_counts
        );
        assert_eq!(
            async_counts.rgb_parade_counts,
            sync_counts.rgb_parade_counts
        );
        assert_eq!(async_counts.rgb_parade_counts, cpu_counts.rgb_parade_counts);

        let sync_norm = acc.accumulate_normalized(&rgb, w, h).expect("sync norm");
        let async_norm =
            block_on_ready(acc.accumulate_normalized_async(&rgb, w, h)).expect("async norm");
        assert_eq!(async_norm.vectorscope_bins, sync_norm.vectorscope_bins);
        assert_eq!(async_norm.rgb_parade_bins, sync_norm.rgb_parade_bins);
    }
}
