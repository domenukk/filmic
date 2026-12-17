//! RAII GPU scratch-pool retention guards for multi-frame clip sessions (`VideoDevelopSession`)
//! and pooled `CommandStream` invalidation observability on [`super::FilmicComputePipeline`].

use std::sync::{
    PoisonError,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use super::FilmicComputePipeline;

/// Number of active process-wide video-development sessions keeping full-frame (e.g. 4K `3840×2160`)
/// GPU scratch storage buffers resident across frames instead of reallocating per frame.
static ACTIVE_SESSION_RETENTION_COUNT: AtomicUsize = AtomicUsize::new(0);

/// Records whether any `FilmicComputePipeline::trim_scratch_buffers` call deferred trimming while
/// a process-wide [`ScratchRetentionGuard`] was active, so CPU-only sessions never touch Vulkan on drop.
static DEFERRED_SHARED_PIPELINE_TRIM: AtomicBool = AtomicBool::new(false);

/// Process-wide RAII guard keeping GPU scratch storage buffers resident for the duration of a
/// multi-frame `VideoDevelopSession` and trimming once when the last active session drops.
///
/// Intentionally holds no `Arc<FilmicComputePipeline>` so transient `VK_ERROR_DEVICE_LOST` eviction
/// in `crate::pipeline::grading` immediately frees poisoned devices and continues retaining scratch
/// on the warm-cache replacement pipeline.
#[derive(Debug)]
pub struct ScratchRetentionGuard {
    active: bool,
}

impl ScratchRetentionGuard {
    /// Enters a multi-frame GPU scratch-retention scope until dropped.
    #[must_use]
    pub fn enter() -> Self {
        ACTIVE_SESSION_RETENTION_COUNT.fetch_add(1, Ordering::AcqRel);
        Self { active: true }
    }

    /// Returns `true` while this guard is actively retaining GPU scratch buffers.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }
}

impl Drop for ScratchRetentionGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        let prev = ACTIVE_SESSION_RETENTION_COUNT.fetch_sub(1, Ordering::AcqRel);
        if prev == 1
            && DEFERRED_SHARED_PIPELINE_TRIM.swap(false, Ordering::AcqRel)
            && let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline()
        {
            pipeline.trim_scratch_buffers();
        }
    }
}

/// Returns the number of currently active process-wide [`ScratchRetentionGuard`] sessions.
#[must_use]
pub fn active_scratch_retention_sessions() -> usize {
    ACTIVE_SESSION_RETENTION_COUNT.load(Ordering::Acquire)
}

/// Ref-counted FFI/JNI toggle keeping full-frame GPU scratch buffers resident across a multi-frame
/// clip development session and trimming deterministically as soon as the final session exits.
pub fn set_external_scratch_retention_active(active: bool) {
    if active {
        ACTIVE_SESSION_RETENTION_COUNT.fetch_add(1, Ordering::AcqRel);
        return;
    }
    let mut cur = ACTIVE_SESSION_RETENTION_COUNT.load(Ordering::Acquire);
    let prev = loop {
        match ACTIVE_SESSION_RETENTION_COUNT.compare_exchange_weak(
            cur,
            cur.saturating_sub(1),
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(p) => break p,
            Err(actual) => cur = actual,
        }
    };
    if prev == 1 {
        DEFERRED_SHARED_PIPELINE_TRIM.store(false, Ordering::Release);
        if let Some((pipeline, _backend)) = crate::pipeline::grading::try_get_compute_pipeline() {
            pipeline.trim_scratch_buffers();
        }
    }
}

/// Per-pipeline RAII guard keeping a specific [`FilmicComputePipeline`]'s RGB, VST wavelet, and
/// multiscale pyramid scratch pools resident across frames and trimming deterministically on drop.
#[derive(Debug)]
pub struct PipelineScratchRetentionGuard<'a> {
    pipeline: &'a FilmicComputePipeline,
}

impl Drop for PipelineScratchRetentionGuard<'_> {
    fn drop(&mut self) {
        let prev = self
            .pipeline
            .active_scratch_retention
            .fetch_sub(1, Ordering::AcqRel);
        if prev == 1 {
            self.pipeline.trim_scratch_buffers();
        }
    }
}

impl FilmicComputePipeline {
    /// Retains oversized GPU scratch buffers (such as 4K `3840×2160` RGB, VST wavelet, and
    /// multiscale pyramid buffers) on `self` across frame dispatches until the returned guard drops.
    #[must_use]
    pub fn retain_scratch(&self) -> PipelineScratchRetentionGuard<'_> {
        self.active_scratch_retention.fetch_add(1, Ordering::AcqRel);
        PipelineScratchRetentionGuard { pipeline: self }
    }

    /// Returns `true` when scratch trimming is currently suppressed by an active session guard.
    #[must_use]
    pub fn is_scratch_retention_active(&self) -> bool {
        self.active_scratch_retention.load(Ordering::Acquire) > 0
            || ACTIVE_SESSION_RETENTION_COUNT.load(Ordering::Acquire) > 0
    }

    /// Checks whether [`Self::trim_scratch_buffers`] should defer trimming, marking
    /// `DEFERRED_SHARED_PIPELINE_TRIM` when blocked by a process-wide [`ScratchRetentionGuard`].
    pub(super) fn should_defer_scratch_trim(&self) -> bool {
        if self.active_scratch_retention.load(Ordering::Acquire) > 0 {
            return true;
        }
        if ACTIVE_SESSION_RETENTION_COUNT.load(Ordering::Acquire) > 0 {
            DEFERRED_SHARED_PIPELINE_TRIM.store(true, Ordering::Release);
            return true;
        }
        false
    }

    /// Largest retained RGB scratch slot capacity (in pixels) currently pooled on `self`.
    #[must_use]
    pub fn retained_rgb_scratch_max_capacity(&self) -> usize {
        self.rgb_scratch_buffers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .map(|s| s.capacity)
            .max()
            .unwrap_or(0)
    }

    /// Retained VST wavelet scratch capacity (in pixels) currently pooled on `self`, or `0`.
    #[must_use]
    pub fn retained_vst_scratch_capacity(&self) -> usize {
        self.vst_wavelet_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map_or(0, |s| s.capacity)
    }

    /// Retained stage-aliased scene-linear pre-grade tile scratch capacity (in pixels), or `0`.
    #[must_use]
    pub fn retained_pregrade_tile_scratch_capacity(&self) -> usize {
        self.pregrade_tile_scratch
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map_or(0, |s| s.capacity)
    }

    /// Cumulative cross-capture buffer-pool reuse hits for tiled scene-linear RAW pre-grading.
    #[must_use]
    pub fn pregrade_tile_scratch_reuse_count(&self) -> u64 {
        self.pregrade_tile_reuses.load(Ordering::Acquire)
    }

    /// Cumulative count of pooled [`gpu_compute::CommandStream`] invalidations triggered on `self`
    /// when temporary or resized GPU buffers were released.
    #[must_use]
    pub fn stream_invalidation_count(&self) -> u64 {
        self.stream_invalidations.load(Ordering::Acquire)
    }

    /// Current number of pooled [`gpu_compute::CommandStream`]s held by `self`.
    #[must_use]
    pub fn pooled_command_stream_count(&self) -> usize {
        self.command_streams
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}
