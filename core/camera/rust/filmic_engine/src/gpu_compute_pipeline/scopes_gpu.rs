//! GPU execution of `scopes_accumulate.tmpl.wgsl` (`64×64` `OKab` vectorscope + `3×64×64` RGB parade)
//! with `O(1)` reusable `CachedScopesScratch` storage buffers.

use std::sync::PoisonError;

use gpu_compute::{DeviceError, Dispatch, Result, TypedBuffer, layout::ShaderType};

use super::{
    FilmicComputePipeline,
    scratch::{InvalidateStreamsOnError, MAX_RETAINED_SCRATCH_PIXELS},
};
use crate::{
    constants::RGB_CHANNELS,
    gpu_compute_kernels::embedded,
    scopes::vectorscope::{
        NormalizedScopes2dBins, RGB_PARADE_BIN_COUNT, RawScopes2dCounts, VECTORSCOPE_BIN_COUNT,
        normalize_2d_scopes_counts,
    },
};

const BYTES_PER_U32: usize = 4;
const MIN_ALLOC_WORDS: usize = 1;
const MAX_WORKGROUPS_X: u32 = 1024;
const MIN_WORKGROUPS: u32 = 1;
const WG_X: u32 = embedded::scopes_accumulate::WORKGROUP_SIZE_X;
const WG_Y: u32 = embedded::scopes_accumulate::WORKGROUP_SIZE_Y;
const THREADS_PER_WG: u32 = WG_X * WG_Y;

/// 16-byte push constants matching `ScopesAccumulatePushConstants` in `scopes_accumulate.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, bytemuck::Pod, bytemuck::Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub struct ScopesAccumulatePushConstants {
    pub width: u32,
    pub height: u32,
    pub pixel_count: u32,
    pub grid_stride_x: u32,
}

const _: () = {
    embedded::scopes_accumulate::assert_push_constants::<ScopesAccumulatePushConstants>();
};

impl ScopesAccumulatePushConstants {
    /// Builds validated push constants and 2D dispatch grid for `width × height` pixels.
    ///
    /// # Errors
    ///
    /// Returns [`DeviceError::Backend`] when `width == 0`, `height == 0`, or pixel count overflows `u32`.
    pub fn for_dims(width: u32, height: u32) -> Result<(Self, Dispatch, usize)> {
        if width == 0 || height == 0 {
            return Err(DeviceError::Backend {
                message: format!("Scope dimensions must be positive: {width}x{height}"),
            });
        }
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| DeviceError::Backend {
                message: format!("Scope dimensions overflow usize: {width}x{height}"),
            })?;
        let px_u32 = u32::try_from(pixel_count).map_err(|err| DeviceError::Backend {
            message: format!("Scope pixel count overflows u32: {err}"),
        })?;
        let total_wgs = px_u32.div_ceil(THREADS_PER_WG).max(MIN_WORKGROUPS);
        let groups_x = total_wgs.min(MAX_WORKGROUPS_X);
        let groups_y = total_wgs.div_ceil(groups_x).max(MIN_WORKGROUPS);
        let grid_stride_x = groups_x.saturating_mul(WG_X);
        Ok((
            Self {
                width,
                height,
                pixel_count: px_u32,
                grid_stride_x,
            },
            Dispatch::new(groups_x, groups_y, MIN_WORKGROUPS),
            pixel_count,
        ))
    }
}

/// Reusable GPU storage buffers for `scopes_accumulate.tmpl.wgsl`.
pub(crate) struct CachedScopesScratch {
    pub(crate) src_words: TypedBuffer<u32>,
    pub(crate) vectorscope_counts: TypedBuffer<u32>,
    pub(crate) parade_counts: TypedBuffer<u32>,
}

/// RAII checkout guard for [`CachedScopesScratch`]: guarantees any error-path drop returns
/// the scratch to the pool or invalidates pooled [`CommandStream`]s if evicted.
struct CheckedOutScopesScratch<'a> {
    pipeline: &'a FilmicComputePipeline,
    inner: Option<CachedScopesScratch>,
}

impl std::ops::Deref for CheckedOutScopesScratch<'_> {
    type Target = CachedScopesScratch;

    #[inline]
    fn deref(&self) -> &Self::Target {
        match &self.inner {
            Some(inner) => inner,
            None => unreachable!("CheckedOutScopesScratch accessed after drop"),
        }
    }
}

impl Drop for CheckedOutScopesScratch<'_> {
    fn drop(&mut self) {
        if let Some(scratch) = self.inner.take() {
            self.pipeline.return_scopes_scratch_inner(scratch);
        }
    }
}

impl FilmicComputePipeline {
    fn acquire_or_grow_scopes_scratch(
        &self,
        needed_src_words: usize,
    ) -> Result<CheckedOutScopesScratch<'_>> {
        let mut err_inv = InvalidateStreamsOnError::armed(self);
        let alloc_words = needed_src_words.max(MIN_ALLOC_WORDS);
        let cached = self
            .scopes_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let scratch = if let Some(mut existing) = cached {
            if existing.src_words.len() < alloc_words {
                self.invalidate_command_streams();
                existing.src_words = TypedBuffer::<u32>::storage(&self.device, alloc_words)?;
                self.invalidate_command_streams();
            }
            existing
        } else {
            CachedScopesScratch {
                src_words: TypedBuffer::<u32>::storage(&self.device, alloc_words)?,
                vectorscope_counts: TypedBuffer::<u32>::storage(
                    &self.device,
                    VECTORSCOPE_BIN_COUNT,
                )?,
                parade_counts: TypedBuffer::<u32>::storage(&self.device, RGB_PARADE_BIN_COUNT)?,
            }
        };
        err_inv.disarm();
        Ok(CheckedOutScopesScratch {
            pipeline: self,
            inner: Some(scratch),
        })
    }

    fn max_retained_scopes_words(&self) -> usize {
        self.max_retained_scratch_pixels()
            .max(MAX_RETAINED_SCRATCH_PIXELS)
            .saturating_mul(RGB_CHANNELS)
            .div_ceil(BYTES_PER_U32)
    }

    pub(crate) fn trim_scopes_scratch(&self) -> bool {
        let max_words = self.max_retained_scopes_words();
        let mut guard = self
            .scopes_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if guard
            .as_ref()
            .is_some_and(|s| s.src_words.len() > max_words)
        {
            *guard = None;
            return true;
        }
        false
    }

    fn return_scopes_scratch(&self, mut scratch: CheckedOutScopesScratch<'_>) {
        if let Some(inner) = scratch.inner.take() {
            self.return_scopes_scratch_inner(inner);
        }
    }

    fn return_scopes_scratch_inner(&self, scratch: CachedScopesScratch) {
        let max_words = self.max_retained_scopes_words();
        if scratch.src_words.len() <= max_words || self.is_scratch_retention_active() {
            let replaced = self
                .scopes_scratch
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .replace(scratch);
            if let Some(evicted) = replaced {
                drop(evicted);
                self.invalidate_command_streams();
            }
        } else {
            drop(scratch);
            self.invalidate_command_streams();
        }
    }

    /// Accumulates raw `u32` counts for the `64×64` `OKab` vectorscope and `3×64×64` RGB parade on the GPU.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice lengths are invalid or GPU dispatch fails.
    pub fn accumulate_2d_scope_counts_rgb8(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
    ) -> Result<RawScopes2dCounts> {
        let (pc, grid, pixel_count) = ScopesAccumulatePushConstants::for_dims(width, height)?;
        let needed_bytes =
            pixel_count
                .checked_mul(RGB_CHANNELS)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("Scope RGB byte length overflow for {pixel_count} pixels"),
                })?;
        if rgb_bytes.len() < needed_bytes {
            return Err(DeviceError::Backend {
                message: format!(
                    "Scope RGB8 slice too small: got {} B, need {needed_bytes} B",
                    rgb_bytes.len()
                ),
            });
        }
        let needed_words = needed_bytes.div_ceil(BYTES_PER_U32).max(MIN_ALLOC_WORDS);
        let scratch = self.acquire_or_grow_scopes_scratch(needed_words)?;
        scratch.src_words.with_mut_slice(|words| {
            words[needed_words - 1] = 0;
            let dst: &mut [u8] = bytemuck::cast_slice_mut(&mut words[..needed_words]);
            dst[..needed_bytes].copy_from_slice(&rgb_bytes[..needed_bytes]);
        })?;
        scratch
            .vectorscope_counts
            .with_mut_slice(|bins| bins.fill(0))?;
        scratch.parade_counts.with_mut_slice(|bins| bins.fill(0))?;

        let kernel = self.kernels.scopes_accumulate.kernel()?;
        let mut stream = self.acquire_recording_stream()?;
        stream.dispatch_pushed(
            kernel.as_ref(),
            grid,
            &[
                &scratch.src_words,
                &scratch.vectorscope_counts,
                &scratch.parade_counts,
            ],
            &pc,
        )?;
        self.submit_and_return_stream(stream)?;

        let vec_res = scratch.vectorscope_counts.read();
        let par_res = scratch.parade_counts.read();
        self.return_scopes_scratch(scratch);
        Ok(RawScopes2dCounts {
            vectorscope_counts: vec_res?,
            rgb_parade_counts: par_res?,
        })
    }

    /// Accumulates and logarithmically normalizes `[0.0..1.0]` `vectorscope_bins` (`4,096`) and
    /// `rgb_parade_bins` (`12,288`) on the GPU (`scopes_accumulate.tmpl.wgsl`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice lengths are invalid or GPU dispatch fails.
    pub fn accumulate_2d_scopes_rgb8(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
    ) -> Result<NormalizedScopes2dBins> {
        let raw = self.accumulate_2d_scope_counts_rgb8(rgb_bytes, width, height)?;
        Ok(normalize_2d_scopes_counts(&raw))
    }
}
