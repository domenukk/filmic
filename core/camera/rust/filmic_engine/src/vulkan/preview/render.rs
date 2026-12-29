//! Swapchain frame synchronization, semaphore/fence recovery, and top-level
//! [`super::PreviewPipeline::render`] orchestration.
//!
//! Per-slot `film_grade` and `ycbcr` `VkDescriptorSet`s are pre-allocated once per pipeline build
//! (see `render_pipeline.rs`) and rewritten in place via `vkUpdateDescriptorSets` after fence wait
//! (see `render_descriptors.rs`), eliminating per-frame `vkAllocateDescriptorSets` /
//! `vkFreeDescriptorSets` churn.

use ash::vk;

use super::{
    MAX_FRAMES_IN_FLIGHT, PREVIEW_FENCE_TIMEOUT_NS, PreviewFrameTransform, PreviewPipeline,
    PreviewRenderOutcome, SWAPCHAIN_ACQUIRE_TIMEOUT_NS,
    ahb_cache::CachedAhbHandles,
    guards::FrameData,
    record::{PresentOutcome, PreviewGradeDispatch, PreviewSubmitError, SubmittedFrame},
};
use crate::vulkan::memory::{GpuBuffer, GpuImage3D};

enum AcquireOutcome {
    Acquired {
        image_index: u32,
        elapsed: std::time::Duration,
    },
    Skipped,
    NeedsRebind,
}

enum SubmitFrameOutcome {
    Submitted {
        frame: SubmittedFrame,
        acquire_elapsed: std::time::Duration,
    },
    Skipped,
    NeedsRebind,
}

pub(super) struct PinnedFrameSubmit<'a> {
    pub(super) ahb: CachedAhbHandles,
    pub(super) external_format: u64,
    pub(super) use_resample_pass: bool,
    pub(super) spec_pipeline: vk::Pipeline,
    pub(super) grade: &'a PreviewGradeDispatch,
    pub(super) blurred_override_view: Option<vk::ImageView>,
    pub(super) lut: Option<&'a GpuImage3D>,
    pub(super) film_sim_vk_buffer: vk::Buffer,
    pub(super) adv_color_vk_buffer: vk::Buffer,
}

impl PreviewPipeline {
    unsafe fn wait_and_recycle_current_frame_slot(&mut self) -> Result<bool, String> {
        let slot = self.current_frame;
        // SAFETY: Fence belongs to `self`. Bounded timeout ensures a stalled GPU never deadlocks
        // the camera callback thread.
        unsafe {
            match self.common.device.wait_for_fences(
                &[self.in_flight_fences[slot]],
                true,
                PREVIEW_FENCE_TIMEOUT_NS,
            ) {
                Ok(()) => {}
                Err(vk::Result::TIMEOUT) => {
                    Self::android_log_warn(
                        "Vulkan: preview fence wait timed out; dropping frame without stalling",
                    );
                    return Ok(false);
                }
                Err(e) => return Err(format!("Failed to wait for preview fence: {e:?}")),
            }
            self.ahb_cache.release_frame_slot(slot);
            for tracked in &mut self.images_in_flight {
                if *tracked == Some(slot) {
                    *tracked = None;
                }
            }
            if let Some(old_data) = self.frame_data[slot].take() {
                self.film_sim_buffers[slot] = Some(old_data.film_sim_buffer);
            }
            Ok(true)
        }
    }

    /// Acquires the next swapchain image signaling `self.image_available_semaphores[slot]`.
    ///
    /// Must only be invoked after every fallible setup step (AHB describe/import, pipeline
    /// specialization, UBO update, blur setup, descriptor writes, push-constant build) has
    /// succeeded so no early return can strand the acquired image or leave the semaphore pending
    /// (`VUID-vkAcquireNextImageKHR-semaphore-01286`).
    unsafe fn acquire_swapchain_image_for_current_slot(&self) -> Result<AcquireOutcome, String> {
        let slot = self.current_frame;
        // SAFETY: Swapchain and semaphore handles belong to `self` and slot's fence has signaled.
        unsafe {
            let acquire_started = std::time::Instant::now();
            let (image_index, is_suboptimal) = match self.swapchain_loader.acquire_next_image(
                self.swapchain,
                SWAPCHAIN_ACQUIRE_TIMEOUT_NS,
                self.image_available_semaphores[slot],
                vk::Fence::null(),
            ) {
                Ok(result) => result,
                Err(e @ (vk::Result::TIMEOUT | vk::Result::NOT_READY)) => {
                    Self::android_log_warn(&format!(
                        "Vulkan: acquire_next_image skipped frame ({e:?})"
                    ));
                    return Ok(AcquireOutcome::Skipped);
                }
                Err(
                    e @ (vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::ERROR_SURFACE_LOST_KHR),
                ) => {
                    Self::android_log_warn(&format!(
                        "Vulkan: acquire_next_image requires swapchain rebind ({e:?})"
                    ));
                    return Ok(AcquireOutcome::NeedsRebind);
                }
                Err(e) => return Err(format!("Vulkan: Failed to acquire swapchain image: {e:?}")),
            };
            let elapsed = acquire_started.elapsed();
            if is_suboptimal {
                Self::android_log_warn("Vulkan: acquire_next_image returned SUBOPTIMAL_KHR");
            }
            Ok(AcquireOutcome::Acquired {
                image_index,
                elapsed,
            })
        }
    }

    unsafe fn record_and_present_preview_slot(
        &self,
        ahb_image: vk::Image,
        use_resample_pass: bool,
        spec_pipeline: vk::Pipeline,
        grade: &PreviewGradeDispatch,
        image_index: u32,
    ) -> Result<SubmittedFrame, PreviewSubmitError> {
        let slot = self.current_frame;
        let cmdbuf = self.command_buffers[slot];
        // SAFETY: Caller waited on slot's fence and acquired `image_index`; all handles belong to `self`.
        unsafe {
            self.common
                .device
                .begin_command_buffer(
                    cmdbuf,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .map_err(|e| {
                    PreviewSubmitError::AfterAcquireBeforeFenceReset(format!(
                        "Failed to begin command buffer: {e:?}"
                    ))
                })?;
            self.record_ycbcr_and_film_grade_passes(
                cmdbuf,
                ahb_image,
                use_resample_pass,
                spec_pipeline,
                grade,
            );
            self.record_blit_and_present_frame(
                cmdbuf,
                image_index,
                grade.render_width,
                grade.render_height,
            )
        }
    }

    unsafe fn recover_acquired_semaphore_for_slot(&mut self, slot: usize) {
        // SAFETY: Wait for device idle so any pending presentation-engine signal operation on
        // `image_available_semaphores[slot]` has completed before replacing it, preventing
        // `VUID-vkAcquireNextImageKHR-semaphore-01286` on subsequent frames.
        unsafe {
            if let Err(err) = self.common.device.device_wait_idle() {
                Self::android_log_warn(&format!(
                    "Vulkan: device_wait_idle failed before semaphore recovery: {err:?}"
                ));
                return;
            }
            let sem_info = vk::SemaphoreCreateInfo::default();
            match self.common.device.create_semaphore(&sem_info, None) {
                Ok(new_sem) => {
                    let old_sem =
                        std::mem::replace(&mut self.image_available_semaphores[slot], new_sem);
                    self.common.device.destroy_semaphore(old_sem, None);
                }
                Err(err) => {
                    Self::android_log_warn(&format!(
                        "Vulkan: failed to recreate image_available_semaphore after submit error: {err:?}"
                    ));
                }
            }
        }
    }

    unsafe fn restore_signaled_fence_for_slot(&mut self, slot: usize) {
        let fence_info = vk::FenceCreateInfo::default().flags(vk::FenceCreateFlags::SIGNALED);
        // SAFETY: `queue_submit` failed before executing on the GPU, so the unsignaled fence is
        // not referenced by any in-flight command buffer. Allocate replacement before destroying old.
        unsafe {
            match self.common.device.create_fence(&fence_info, None) {
                Ok(new_fence) => {
                    let old_fence = std::mem::replace(&mut self.in_flight_fences[slot], new_fence);
                    self.common.device.destroy_fence(old_fence, None);
                }
                Err(err) => {
                    Self::android_log_warn(&format!(
                        "Vulkan: failed to recreate signaled preview fence after submit error: {err:?}"
                    ));
                }
            }
        }
    }

    fn commit_preview_frame_slot(&mut self, film_sim_buffer: GpuBuffer, image_index: u32) {
        let slot = self.current_frame;
        if let Some(tracked) = self.images_in_flight.get_mut(image_index as usize) {
            *tracked = Some(slot);
        }
        self.frame_data[slot] = Some(FrameData { film_sim_buffer });
        self.current_frame = (slot + 1) % MAX_FRAMES_IN_FLIGHT;
    }

    unsafe fn update_acquire_and_submit_frame(
        &mut self,
        submit: &PinnedFrameSubmit<'_>,
    ) -> Result<SubmitFrameOutcome, PreviewSubmitError> {
        let lut_view = submit
            .lut
            .or_else(|| self.active_cached_lut_image())
            .map_or(self.common.fallback_lut.view, |l| l.view);
        // SAFETY: All Vulkan handles belong to `self` and slot's fence has signaled.
        unsafe {
            self.write_frame_descriptors(submit, lut_view)
                .map_err(PreviewSubmitError::BeforeAcquire)?;

            // Acquire swapchain image strictly after all setup/descriptor work succeeds; any error
            // after this point triggers `recover_acquired_semaphore_for_slot`.
            let (image_index, acquire_elapsed) = match self
                .acquire_swapchain_image_for_current_slot()
                .map_err(PreviewSubmitError::BeforeAcquire)?
            {
                AcquireOutcome::Acquired {
                    image_index,
                    elapsed,
                } => (image_index, elapsed),
                AcquireOutcome::Skipped => return Ok(SubmitFrameOutcome::Skipped),
                AcquireOutcome::NeedsRebind => return Ok(SubmitFrameOutcome::NeedsRebind),
            };

            // When Flutter's `ImageReaderSurfaceProducer` calls `acquireLatestImage()`, an older
            // queued swapchain buffer can return to `BufferQueue` before its prior GPU submission
            // (`prev_slot`) finishes signaling `render_finished_semaphores[image_index]`. Wait on
            // `in_flight_fences[prev_slot]` so neither `swapchain_images[image_index]` nor its
            // per-image render-finished semaphore is re-submitted while still in flight on Mali.
            let slot = self.current_frame;
            if let Some(&Some(prev_slot)) = self.images_in_flight.get(image_index as usize)
                && prev_slot != slot
            {
                self.common
                    .device
                    .wait_for_fences(
                        &[self.in_flight_fences[prev_slot]],
                        true,
                        PREVIEW_FENCE_TIMEOUT_NS,
                    )
                    .map_err(|e| {
                        PreviewSubmitError::AfterAcquireBeforeFenceReset(format!(
                            "Failed waiting on prior swapchain image fence (slot {prev_slot}, image {image_index}): {e:?}"
                        ))
                    })?;
            }

            let submitted = self.record_and_present_preview_slot(
                submit.ahb.image,
                submit.use_resample_pass,
                submit.spec_pipeline,
                submit.grade,
                image_index,
            )?;
            Ok(SubmitFrameOutcome::Submitted {
                frame: submitted,
                acquire_elapsed,
            })
        }
    }

    unsafe fn submit_pinned_preview_frame(
        &mut self,
        submit: &PinnedFrameSubmit<'_>,
    ) -> Result<
        (
            PreviewRenderOutcome,
            Option<(std::time::Duration, std::time::Duration)>,
        ),
        String,
    > {
        let slot = self.current_frame;
        let Some(film_sim_buffer) = self.film_sim_buffers[slot].take() else {
            self.ahb_cache.release_frame_slot(slot);
            return Err("Missing persistent film_sim_buffer before frame submit".to_string());
        };
        // SAFETY: Caller waited on `slot`'s fence and all Vulkan handles belong to `self`.
        match unsafe { self.update_acquire_and_submit_frame(submit) } {
            Ok(SubmitFrameOutcome::Submitted {
                frame,
                acquire_elapsed,
            }) => {
                self.commit_preview_frame_slot(film_sim_buffer, frame.image_index);
                let timings = (acquire_elapsed, frame.gpu_elapsed);
                frame.present_result.map(|present| match present {
                    PresentOutcome::Presented => {
                        (PreviewRenderOutcome::Submitted { slot }, Some(timings))
                    }
                    PresentOutcome::NeedsRebind => {
                        (PreviewRenderOutcome::NeedsRebind, Some(timings))
                    }
                })
            }
            Ok(SubmitFrameOutcome::Skipped) => {
                self.film_sim_buffers[slot] = Some(film_sim_buffer);
                self.ahb_cache.release_frame_slot(slot);
                Ok((PreviewRenderOutcome::Skipped, None))
            }
            Ok(SubmitFrameOutcome::NeedsRebind) => {
                self.film_sim_buffers[slot] = Some(film_sim_buffer);
                self.ahb_cache.release_frame_slot(slot);
                Ok((PreviewRenderOutcome::NeedsRebind, None))
            }
            Err(submit_err) => {
                self.film_sim_buffers[slot] = Some(film_sim_buffer);
                self.ahb_cache.release_frame_slot(slot);
                match submit_err {
                    PreviewSubmitError::BeforeAcquire(msg) => Err(msg),
                    PreviewSubmitError::AfterAcquireBeforeFenceReset(msg) => {
                        // SAFETY: `acquire_next_image` succeeded before recording/reset failed.
                        unsafe { self.recover_acquired_semaphore_for_slot(slot) };
                        Err(msg)
                    }
                    PreviewSubmitError::AfterAcquireAfterFenceReset {
                        message,
                        device_lost,
                    } => {
                        if !device_lost {
                            // SAFETY: `queue_submit` failed before GPU execution.
                            unsafe {
                                self.recover_acquired_semaphore_for_slot(slot);
                                self.restore_signaled_fence_for_slot(slot);
                            }
                        }
                        Err(message)
                    }
                }
            }
        }
    }

    /// Renders a live preview frame from `ahb_ptr` onto the Vulkan swapchain.
    ///
    /// # Safety
    /// `ahb_ptr` must be a valid non-null pointer to an `AHardwareBuffer`.
    ///
    /// # Errors
    /// Returns an error if AHB import, descriptor binding, command recording, or submission fails.
    fn cached_or_refresh_live_recipe(
        &mut self,
        thermal_throttled: bool,
    ) -> (u64, u64, std::sync::Arc<crate::recipe::FilmRecipe>) {
        let recipe_gen = crate::recipe::active_recipe_generation();
        let lut_gen = crate::presets::active_custom_lut_generation();
        if let Some(cached) = &self.cached_live_recipe
            && cached.recipe_gen == recipe_gen
            && cached.lut_gen == lut_gen
            && cached.thermal_throttled == thermal_throttled
        {
            return (recipe_gen, lut_gen, std::sync::Arc::clone(&cached.recipe));
        }
        let mut prepared = crate::recipe::get_active_recipe()
            .for_rgb_input()
            .for_live_preview();
        let stock_id = prepared.film_stock;
        if crate::presets::is_sub_full_stock_intensity(&prepared) {
            crate::presets::blend_recipe_stock_character_in_place(&mut prepared);
        }
        let prepared = prepared.for_realtime_vulkan_preview(thermal_throttled);
        let resolved_lut = crate::presets::resolve_recipe_active_lut(&prepared, stock_id);
        let prepared = std::sync::Arc::new(prepared);
        self.cached_live_recipe = Some(super::CachedLiveRecipeState {
            recipe_gen,
            lut_gen,
            thermal_throttled,
            recipe: std::sync::Arc::clone(&prepared),
            resolved_lut,
        });
        (recipe_gen, lut_gen, prepared)
    }

    fn is_pipeline_ready_for_fast_ahb(&self) -> Option<u64> {
        let ext = self.current_external_format?;
        if self.pipeline_layout == vk::PipelineLayout::null()
            || self.descriptor_set_layout == vk::DescriptorSetLayout::null()
            || self.ycbcr_pipeline == vk::Pipeline::null()
            || self
                .film_grade_descriptor_sets
                .contains(&vk::DescriptorSet::null())
            || self
                .ycbcr_descriptor_sets
                .contains(&vk::DescriptorSet::null())
        {
            return None;
        }
        Some(ext)
    }

    unsafe fn acquire_and_pin_ahb_for_slot(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        slot: usize,
    ) -> Result<Option<(CachedAhbHandles, u32, u32, u64)>, String> {
        let (ahb, src_w, src_h, external_format) = if let Some(expected_ext) =
            self.is_pipeline_ready_for_fast_ahb()
            && let Some(hit) =
                self.ahb_cache
                    .get_by_addr_and_pin(ahb_ptr.addr(), expected_ext, slot)
        {
            (hit.handles, hit.width, hit.height, hit.external_format)
        } else {
            // SAFETY: Caller guarantees `ahb_ptr` points to a live `AHardwareBuffer`.
            let (props, desc) = unsafe {
                let p = self.query_ahb_properties_and_ensure_pipeline(ahb_ptr)?;
                let d = super::ahb_dl::describe(ahb_ptr.cast_const())?;
                (p, d)
            };
            if desc.width == 0
                || desc.height == 0
                || self.swapchain_extent.width == 0
                || self.swapchain_extent.height == 0
            {
                return Ok(None);
            }
            // SAFETY: Caller guarantees `ahb_ptr` is valid for Vulkan import.
            let imported = unsafe { self.get_or_import_cached_ahb(ahb_ptr, &desc, &props)? };
            (imported, desc.width, desc.height, props.external_format)
        };
        if src_w == 0
            || src_h == 0
            || self.swapchain_extent.width == 0
            || self.swapchain_extent.height == 0
        {
            self.ahb_cache.release_frame_slot(slot);
            return Ok(None);
        }
        Ok(Some((ahb, src_w, src_h, external_format)))
    }

    fn sync_cached_preview_lut_if_needed(
        &mut self,
        lut: Option<&GpuImage3D>,
        gens: (u64, u64),
    ) -> Result<bool, String> {
        if lut.is_none() && self.last_synced_lut_gens != Some(gens) {
            let resolved_lut = self
                .cached_live_recipe
                .as_ref()
                .and_then(|cached| cached.resolved_lut.clone());
            self.sync_active_lut(resolved_lut)?;
            self.last_synced_lut_gens = Some(gens);
        }
        Ok(lut.is_some()
            || (self.active_lut_source.is_some() && self.active_cached_lut_image().is_some()))
    }

    /// Grades and presents a live Camera2 `AHardwareBuffer` frame to the Vulkan swapchain.
    ///
    /// # Safety
    /// `ahb_ptr` must be either null or a valid, live `AHardwareBuffer` pointer for the duration
    /// of this call, and `self` must not be accessed concurrently.
    ///
    /// # Errors
    /// Returns an error if `ahb_ptr` is null or Vulkan AHB import, pipeline creation, descriptor
    /// binding, or queue submission fails.
    pub unsafe fn render(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        lut: Option<&GpuImage3D>,
        thermal_throttled: bool,
        transform: PreviewFrameTransform,
    ) -> Result<PreviewRenderOutcome, String> {
        if ahb_ptr.is_null() {
            return Err("Vulkan: preview AHardwareBuffer pointer is null".to_string());
        }
        crate::workload_priority::note_live_preview_frame();
        // SAFETY: Caller guarantees `ahb_ptr` is valid; all Vulkan handles belong to `self`.
        unsafe {
            if self.swapchain == vk::SwapchainKHR::null()
                || !self.wait_and_recycle_current_frame_slot()?
            {
                return Ok(PreviewRenderOutcome::Skipped);
            }
            let slot = self.current_frame;
            let Some((ahb, src_w, src_h, external_format)) =
                self.acquire_and_pin_ahb_for_slot(ahb_ptr, slot)?
            else {
                return Ok(PreviewRenderOutcome::Skipped);
            };

            // Dispatch at the oriented `swapchain_extent` so rotated landscape Camera2 AHBs
            // fill portrait viewfinders without clipping along the swapped axis.
            let (render_width, render_height) =
                (self.swapchain_extent.width, self.swapchain_extent.height);
            let (recipe_gen, lut_gen, recipe) =
                self.cached_or_refresh_live_recipe(thermal_throttled);
            let lut_active = self
                .sync_cached_preview_lut_if_needed(lut, (recipe_gen, lut_gen))
                .inspect_err(|_| self.ahb_cache.release_frame_slot(slot))?;
            let spec_key = (
                recipe.log_mode.code(),
                lut_active,
                recipe.tonemap_mode.code(),
                recipe.is_raw.code(),
            );
            let spec_pipeline = self
                .get_or_create_specialized_pipeline(spec_key.0, spec_key.1, spec_key.2, spec_key.3)
                .inspect_err(|_| self.ahb_cache.release_frame_slot(slot))?;
            let film_sim_vk_buffer = self
                .update_current_film_sim_uniform_buffer(
                    &recipe,
                    (recipe_gen, lut_gen),
                    (render_width, render_height),
                    thermal_throttled,
                )
                .inspect_err(|_| self.ahb_cache.release_frame_slot(slot))?;
            let adv_color_vk_buffer = self
                .update_current_adv_color_buffer(&recipe, recipe_gen, thermal_throttled)
                .inspect_err(|_| self.ahb_cache.release_frame_slot(slot))?;
            let push_constants = Self::build_preview_push_constants(
                &recipe,
                render_width,
                render_height,
                lut_active,
                thermal_throttled,
            );
            let use_resample_pass = external_format != 0
                || !transform.is_identity()
                || src_w != render_width
                || src_h != render_height;
            let (blur_active, blurred_override_view) = match self.prepare_blur_for_current_frame(
                &recipe,
                use_resample_pass,
                ahb,
                (render_width, render_height),
                thermal_throttled,
            ) {
                Ok(blur) => blur,
                Err(err) => {
                    self.ahb_cache.release_frame_slot(slot);
                    return Err(err);
                }
            };
            let grade = PreviewGradeDispatch {
                src_width: src_w,
                src_height: src_h,
                render_width,
                render_height,
                push_constants,
                blur_active,
                transform,
            };
            let (outcome, perf_timings) = self.submit_pinned_preview_frame(&PinnedFrameSubmit {
                ahb,
                external_format,
                use_resample_pass,
                spec_pipeline,
                grade: &grade,
                blurred_override_view,
                lut,
                film_sim_vk_buffer,
                adv_color_vk_buffer,
            })?;
            if let Some((acquire_elapsed, gpu_elapsed)) = perf_timings {
                self.record_preview_perf_frame(
                    (acquire_elapsed, gpu_elapsed),
                    (render_width, render_height),
                    blur_active,
                    thermal_throttled,
                );
            }
            Ok(self.finalize_preview_outcome(outcome, spec_key))
        }
    }

    fn record_preview_perf_frame(
        &mut self,
        (acquire_elapsed, gpu_elapsed): (std::time::Duration, std::time::Duration),
        (render_width, render_height): (u32, u32),
        blur_active: bool,
        thermal_throttled: bool,
    ) {
        const PERF_LOG_INTERVAL_FRAMES: u32 = 120;
        const MS_PER_SECOND: f64 = 1_000.0;

        let now = std::time::Instant::now();
        let window_start = *self.perf_stats.window_start.get_or_insert(now);
        let acquire_us = u64::try_from(acquire_elapsed.as_micros()).unwrap_or(u64::MAX);
        let gpu_us = u64::try_from(gpu_elapsed.as_micros()).unwrap_or(u64::MAX);
        self.perf_stats.frames = self.perf_stats.frames.saturating_add(1);
        self.perf_stats.acquire_sum_us = self.perf_stats.acquire_sum_us.saturating_add(acquire_us);
        self.perf_stats.gpu_sum_us = self.perf_stats.gpu_sum_us.saturating_add(gpu_us);
        self.perf_stats.gpu_max_us = self.perf_stats.gpu_max_us.max(gpu_us);
        if self.perf_stats.frames < PERF_LOG_INTERVAL_FRAMES {
            return;
        }
        let elapsed = now.saturating_duration_since(window_start);
        let elapsed_ms = elapsed.as_millis();
        let window_secs = elapsed.as_secs_f64();
        let frames = self.perf_stats.frames;
        let fps = if window_secs > 0.0 {
            f64::from(frames) / window_secs
        } else {
            0.0
        };
        let acquire_avg_ms = (std::time::Duration::from_micros(self.perf_stats.acquire_sum_us)
            .as_secs_f64()
            * MS_PER_SECOND)
            / f64::from(frames);
        let gpu_avg_ms = (std::time::Duration::from_micros(self.perf_stats.gpu_sum_us)
            .as_secs_f64()
            * MS_PER_SECOND)
            / f64::from(frames);
        let gpu_max_ms = std::time::Duration::from_micros(self.perf_stats.gpu_max_us).as_secs_f64()
            * MS_PER_SECOND;
        Self::android_log_info(&format!(
            "FilmicPerfVulkan: {frames}f in {elapsed_ms}ms ({fps:.1} fps), acquire avg={acquire_avg_ms:.1}ms, gpu avg={gpu_avg_ms:.1}ms max={gpu_max_ms:.1}ms, extent={render_width}x{render_height}, blur={blur_active}, thermal={thermal_throttled}"
        ));
        self.perf_stats = super::PreviewPerfStats {
            window_start: Some(now),
            frames: 0,
            acquire_sum_us: 0,
            gpu_sum_us: 0,
            gpu_max_us: 0,
        };
    }

    fn finalize_preview_outcome(
        &mut self,
        outcome: PreviewRenderOutcome,
        spec_key: (i32, bool, i32, i32),
    ) -> PreviewRenderOutcome {
        if matches!(outcome, PreviewRenderOutcome::Submitted { .. }) {
            crate::workload_priority::note_vulkan_preview_frame_presented();
        }
        self.maybe_spawn_pipeline_warmup(spec_key);
        outcome
    }
}
