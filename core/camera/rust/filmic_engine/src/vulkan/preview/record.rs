//! Command-buffer barrier, YCbCr conversion, half-resolution Gaussian blur, film-grade dispatch,
//! and `RGBA16F -> swapchain` blit + present recording for [`super::PreviewPipeline`].

use ash::vk;

use super::{PREVIEW_FENCE_TIMEOUT_NS, PreviewFrameTransform, PreviewPipeline};
use crate::{
    gpu_compute_kernels::BlurPushConstants,
    shaders::shader_bindings::embedded,
    vulkan::{
        memory::SINGLE_COLOR_LAYER_RANGE as COLOR_SUBRESOURCE_RANGE, pipeline::PushConstants,
    },
};

const GRAIN_TIME_MODULO_SECS: f32 = 1000.0;
const COLOR_SUBRESOURCE_LAYERS: vk::ImageSubresourceLayers = vk::ImageSubresourceLayers {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    mip_level: 0,
    base_array_layer: 0,
    layer_count: 1,
};

pub(super) struct PreviewGradeDispatch {
    pub(super) src_width: u32,
    pub(super) src_height: u32,
    pub(super) render_width: u32,
    pub(super) render_height: u32,
    pub(super) push_constants: PushConstants,
    pub(super) blur_active: bool,
    pub(super) transform: PreviewFrameTransform,
}

/// Distinguishes pre-acquire failures (semaphore never acquired), post-acquire pre-reset failures
/// (semaphore signaled/pending, fence still signaled), and post-reset `queue_submit` failures
/// (semaphore signaled/pending and fence unsignaled without GPU submission).
pub(super) enum PreviewSubmitError {
    BeforeAcquire(String),
    AfterAcquireBeforeFenceReset(String),
    AfterAcquireAfterFenceReset { message: String, device_lost: bool },
}

/// Outcome of `vkQueuePresentKHR` after a successful `vkQueueSubmit`.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub(super) enum PresentOutcome {
    /// Image was queued for presentation (`SUCCESS` or tolerated `SUBOPTIMAL_KHR`).
    Presented,
    /// Swapchain returned `ERROR_OUT_OF_DATE_KHR` or `ERROR_SURFACE_LOST_KHR` and needs rebind.
    NeedsRebind,
}

/// Swapchain present result after a successful `vkQueueSubmit` on the current frame slot.
pub(super) struct SubmittedFrame {
    pub(super) image_index: u32,
    pub(super) gpu_elapsed: std::time::Duration,
    pub(super) present_result: Result<PresentOutcome, String>,
}

fn barrier_to_general_write(image: vk::Image) -> vk::ImageMemoryBarrier<'static> {
    build_image_barrier(
        image,
        vk::AccessFlags::empty(),
        vk::AccessFlags::SHADER_WRITE,
        vk::ImageLayout::UNDEFINED,
        vk::ImageLayout::GENERAL,
    )
}

fn barrier_general_to_shader_read(image: vk::Image) -> vk::ImageMemoryBarrier<'static> {
    build_image_barrier(
        image,
        vk::AccessFlags::SHADER_WRITE,
        vk::AccessFlags::SHADER_READ,
        vk::ImageLayout::GENERAL,
        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
    )
}

fn build_image_barrier(
    image: vk::Image,
    src_access: vk::AccessFlags,
    dst_access: vk::AccessFlags,
    old_layout: vk::ImageLayout,
    new_layout: vk::ImageLayout,
) -> vk::ImageMemoryBarrier<'static> {
    vk::ImageMemoryBarrier::default()
        .src_access_mask(src_access)
        .dst_access_mask(dst_access)
        .old_layout(old_layout)
        .new_layout(new_layout)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(COLOR_SUBRESOURCE_RANGE)
}

fn build_2d_blit_region((src_w, src_h): (u32, u32), (dst_w, dst_h): (u32, u32)) -> vk::ImageBlit {
    vk::ImageBlit::default()
        .src_subresource(COLOR_SUBRESOURCE_LAYERS)
        .src_offsets([
            vk::Offset3D { x: 0, y: 0, z: 0 },
            vk::Offset3D {
                x: src_w.cast_signed(),
                y: src_h.cast_signed(),
                z: 1,
            },
        ])
        .dst_subresource(COLOR_SUBRESOURCE_LAYERS)
        .dst_offsets([
            vk::Offset3D { x: 0, y: 0, z: 0 },
            vk::Offset3D {
                x: dst_w.cast_signed(),
                y: dst_h.cast_signed(),
                z: 1,
            },
        ])
}

type SpecializedPipelineKey = (i32, bool, i32, i32);

const PREVIEW_WARMUP_THREAD_NAME: &str = "filmic-vk-spec";
const TONEMAP_AGX_CODE: i32 = 0;
const LOG_MODE_NONE_CODE: i32 = 0;
const IS_RAW_DISPLAY_CODE: i32 = 0;

unsafe fn compile_and_cache_specialized_pipeline(
    device: &ash::Device,
    pipeline_layout: vk::PipelineLayout,
    persistent_cache: &crate::vulkan::pipeline::PersistentPipelineCache,
    pipeline_map: &std::sync::Mutex<
        std::collections::HashMap<SpecializedPipelineKey, vk::Pipeline>,
    >,
    compile_lock: &std::sync::Mutex<()>,
    key: SpecializedPipelineKey,
) -> Result<vk::Pipeline, String> {
    if let Some(&pipeline) = pipeline_map
        .lock()
        .map_err(|e| format!("Failed to lock pipeline cache: {e:?}"))?
        .get(&key)
    {
        return Ok(pipeline);
    }

    let _vk_preview_compile_guard = crate::workload_priority::VulkanPreviewCompileGuard::enter();
    let (log_mode, lut_enabled, tonemap_mode, is_raw) = key;
    let shader_module = crate::vulkan::pipeline::create_specialized_film_grade_shader(
        device,
        true,
        log_mode,
        lut_enabled,
        tonemap_mode,
        is_raw,
    )
    .map_err(|e| format!("Failed to compile specialized preview shader: {e:?}"))?;

    let _compile_guard = compile_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&pipeline) = pipeline_map
        .lock()
        .map_err(|e| format!("Failed to lock pipeline cache: {e:?}"))?
        .get(&key)
    {
        return Ok(pipeline);
    }

    let shader_stage_info = vk::PipelineShaderStageCreateInfo::default()
        .stage(vk::ShaderStageFlags::COMPUTE)
        .module(shader_module.module())
        .name(c"main");
    let pipeline_info = vk::ComputePipelineCreateInfo::default()
        .stage(shader_stage_info)
        .layout(pipeline_layout);

    // SAFETY: Valid device, pipeline layout, and shader module; `_compile_guard` serializes
    // access to `persistent_cache.handle` across preview and background warmup threads.
    let pipeline = unsafe {
        device
            .create_compute_pipelines(persistent_cache.handle, &[pipeline_info], None)
            .map_err(|e| format!("Failed to create specialized preview compute pipeline: {e:?}"))?
            [0]
    };

    pipeline_map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(key, pipeline);
    persistent_cache.flush(device);
    Ok(pipeline)
}

impl PreviewPipeline {
    pub(super) fn stop_pipeline_warmup(&mut self) {
        self.warmup_cancel
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(handle) = self.warmup_thread.take()
            && let Err(panic_payload) = handle.join()
        {
            Self::android_log_warn(&format!(
                "Vulkan preview specialization warmup thread panicked: {panic_payload:?}"
            ));
        }
        self.warmup_started = false;
        self.last_specialized_pipeline = None;
    }

    pub(super) fn maybe_spawn_pipeline_warmup(&mut self, initial_key: SpecializedPipelineKey) {
        if self.warmup_started
            || self.descriptor_set_layout == vk::DescriptorSetLayout::null()
            || self.pipeline_layout == vk::PipelineLayout::null()
        {
            return;
        }
        self.warmup_started = true;
        self.warmup_cancel
            .store(false, std::sync::atomic::Ordering::Release);
        let candidates = [(
            LOG_MODE_NONE_CODE,
            !initial_key.1,
            TONEMAP_AGX_CODE,
            IS_RAW_DISPLAY_CODE,
        )];
        let device = self.common.device.clone();
        let pipeline_layout = self.pipeline_layout;
        let persistent_cache = self.common.pipeline_cache.clone();
        let pipeline_map = std::sync::Arc::clone(&self.pipeline_cache);
        let compile_lock = std::sync::Arc::clone(&self.pipeline_compile_lock);
        let cancel = std::sync::Arc::clone(&self.warmup_cancel);
        match std::thread::Builder::new()
            .name(PREVIEW_WARMUP_THREAD_NAME.to_string())
            .spawn(move || {
                for key in candidates {
                    if cancel.load(std::sync::atomic::Ordering::Acquire) {
                        break;
                    }
                    if key == initial_key {
                        continue;
                    }
                    // SAFETY: `PreviewPipeline::stop_pipeline_warmup` joins this thread strictly
                    // before destroying `pipeline_layout`, `persistent_cache`, or `device`.
                    if let Err(err) = unsafe {
                        compile_and_cache_specialized_pipeline(
                            &device,
                            pipeline_layout,
                            &persistent_cache,
                            &pipeline_map,
                            &compile_lock,
                            key,
                        )
                    } {
                        Self::android_log_warn(&format!(
                            "Vulkan preview background specialization warmup skipped {key:?}: {err}"
                        ));
                        break;
                    }
                }
            }) {
            Ok(handle) => {
                self.warmup_thread = Some(handle);
            }
            Err(err) => {
                Self::android_log_warn(&format!(
                    "Failed to spawn Vulkan preview specialization warmup thread: {err}"
                ));
            }
        }
    }

    pub(super) unsafe fn get_or_create_specialized_pipeline(
        &mut self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<vk::Pipeline, String> {
        if self.descriptor_set_layout == vk::DescriptorSetLayout::null()
            || self.pipeline_layout == vk::PipelineLayout::null()
        {
            return Err(
                "Vulkan preview pipeline is uninitialized after pipeline recreation".to_string(),
            );
        }
        let key = (log_mode, lut_enabled, tonemap_mode, is_raw);
        if let Some((cached_key, cached_pipe)) = self.last_specialized_pipeline
            && cached_key == key
        {
            return Ok(cached_pipe);
        }
        // SAFETY: Valid device, pipeline layout, and live persistent cache.
        let pipeline = unsafe {
            compile_and_cache_specialized_pipeline(
                &self.common.device,
                self.pipeline_layout,
                &self.common.pipeline_cache,
                &self.pipeline_cache,
                &self.pipeline_compile_lock,
                key,
            )?
        };
        self.last_specialized_pipeline = Some((key, pipeline));
        Ok(pipeline)
    }

    unsafe fn record_image_barriers(
        &self,
        cmdbuf: vk::CommandBuffer,
        src_stage: vk::PipelineStageFlags,
        dst_stage: vk::PipelineStageFlags,
        barriers: &[vk::ImageMemoryBarrier<'_>],
    ) {
        // SAFETY: Command buffer is recording and image barrier handles are valid.
        unsafe {
            self.common.device.cmd_pipeline_barrier(
                cmdbuf,
                src_stage,
                dst_stage,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                barriers,
            );
        }
    }

    unsafe fn dispatch_single_blur_pass(
        &self,
        cmdbuf: vk::CommandBuffer,
        layout: vk::PipelineLayout,
        set: vk::DescriptorSet,
        pc: &BlurPushConstants,
        (wg_x, wg_y): (u32, u32),
    ) {
        // SAFETY: Command buffer is recording with blur compute pipeline bound.
        unsafe {
            self.common.device.cmd_bind_descriptor_sets(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                layout,
                0,
                &[set],
                &[],
            );
            self.common.device.cmd_push_constants(
                cmdbuf,
                layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(pc),
            );
            self.common.device.cmd_dispatch(cmdbuf, wg_x, wg_y, 1);
        }
    }

    unsafe fn record_half_res_blur_downsample_blit(
        &self,
        cmdbuf: vk::CommandBuffer,
        src_image: vk::Image,
        ds_image: vk::Image,
        (temp_image, blurred_image): (vk::Image, vk::Image),
        src_dims: (u32, u32),
        blur_dims: (u32, u32),
    ) {
        // SAFETY: Command buffer is recording and all images belong to `self.common.device`.
        unsafe {
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                &[
                    build_image_barrier(
                        src_image,
                        vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE,
                        vk::AccessFlags::TRANSFER_READ,
                        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    ),
                    build_image_barrier(
                        ds_image,
                        vk::AccessFlags::empty(),
                        vk::AccessFlags::TRANSFER_WRITE,
                        vk::ImageLayout::UNDEFINED,
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    ),
                ],
            );
            let blit = build_2d_blit_region(src_dims, blur_dims);
            self.common.device.cmd_blit_image(
                cmdbuf,
                src_image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                ds_image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&blit),
                vk::Filter::LINEAR,
            );
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                &[
                    build_image_barrier(
                        src_image,
                        vk::AccessFlags::TRANSFER_READ,
                        vk::AccessFlags::SHADER_READ,
                        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    ),
                    build_image_barrier(
                        ds_image,
                        vk::AccessFlags::TRANSFER_WRITE,
                        vk::AccessFlags::SHADER_READ,
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                    ),
                    barrier_to_general_write(temp_image),
                    barrier_to_general_write(blurred_image),
                ],
            );
        }
    }

    unsafe fn record_preview_blur_passes(
        &self,
        cmdbuf: vk::CommandBuffer,
        src_image: vk::Image,
        (render_width, render_height): (u32, u32),
    ) {
        let Some(ref res) = self.blur_resources else {
            return;
        };
        let slot = self.current_frame;
        let frame_imgs = &res.frames[slot];
        let (bw, bh) = (res.width, res.height);
        let grid = (
            bw.div_ceil(embedded::blur::WORKGROUP_SIZE_X),
            bh.div_ceil(embedded::blur::WORKGROUP_SIZE_Y),
        );
        let pc_h = BlurPushConstants::horizontal(bw, bh);
        let pc_v = BlurPushConstants::vertical(bw, bh);

        // SAFETY: Command buffer is recording; per-slot images prevent cross-frame hazards.
        unsafe {
            if let Some(ref ds_img) = frame_imgs.downsample {
                self.record_half_res_blur_downsample_blit(
                    cmdbuf,
                    src_image,
                    ds_img.image,
                    (frame_imgs.temp.image, frame_imgs.blurred.image),
                    (render_width, render_height),
                    (bw, bh),
                );
            } else {
                self.record_image_barriers(
                    cmdbuf,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    &[
                        barrier_to_general_write(frame_imgs.temp.image),
                        barrier_to_general_write(frame_imgs.blurred.image),
                    ],
                );
            }
            self.common.device.cmd_bind_pipeline(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                res.pipeline,
            );
            self.dispatch_single_blur_pass(
                cmdbuf,
                res.pipeline_layout,
                res.h_sets[slot],
                &pc_h,
                grid,
            );
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                &[barrier_general_to_shader_read(frame_imgs.temp.image)],
            );
            self.dispatch_single_blur_pass(
                cmdbuf,
                res.pipeline_layout,
                res.v_sets[slot],
                &pc_v,
                grid,
            );
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                &[barrier_general_to_shader_read(frame_imgs.blurred.image)],
            );
        }
    }

    unsafe fn record_ycbcr_conversion_pass(
        &self,
        cmdbuf: vk::CommandBuffer,
        src_dims: (u32, u32),
        render_width: u32,
        render_height: u32,
        transform: PreviewFrameTransform,
    ) {
        let slot = self.current_frame;
        let ycbcr_image = self.ycbcr_rgba_images[slot].image;
        // SAFETY: Command buffer is recording and per-frame YCbCr pipeline/image handles are valid.
        unsafe {
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                &[barrier_to_general_write(ycbcr_image)],
            );
            self.common.device.cmd_bind_pipeline(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                self.ycbcr_pipeline,
            );
            self.common.device.cmd_bind_descriptor_sets(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                self.ycbcr_pipeline_layout,
                0,
                &[self.ycbcr_descriptor_sets[slot]],
                &[],
            );
            let ycbcr_pc = super::YcbcrPushConstants {
                width: render_width,
                height: render_height,
                rotation_quadrants: transform.rotation_quadrants(),
                mirror_x: u32::from(transform.mirror_horizontal),
                crop_scale: transform.clamped_crop_scale(),
                src_width: src_dims.0,
                src_height: src_dims.1,
                pad2: 0,
            };
            self.common.device.cmd_push_constants(
                cmdbuf,
                self.ycbcr_pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(&ycbcr_pc),
            );
            self.common.device.cmd_dispatch(
                cmdbuf,
                render_width.div_ceil(embedded::ycbcr_convert::WORKGROUP_SIZE_X),
                render_height.div_ceil(embedded::ycbcr_convert::WORKGROUP_SIZE_Y),
                1,
            );
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                &[barrier_general_to_shader_read(ycbcr_image)],
            );
        }
    }

    pub(super) fn build_preview_push_constants(
        recipe: &crate::recipe::FilmRecipe,
        render_width: u32,
        render_height: u32,
        lut_present: bool,
        thermal_throttled: bool,
    ) -> PushConstants {
        static GRAIN_TIME_EPOCH: std::sync::OnceLock<std::time::Instant> =
            std::sync::OnceLock::new();
        let elapsed_secs = GRAIN_TIME_EPOCH
            .get_or_init(std::time::Instant::now)
            .elapsed()
            .as_secs_f64();
        #[expect(
            clippy::cast_possible_truncation,
            reason = "modulo remainder is bounded in [0.0, GRAIN_TIME_MODULO_SECS) and fits f32"
        )]
        let time = (elapsed_secs % f64::from(GRAIN_TIME_MODULO_SECS)) as f32;
        let throttled;
        let recipe_ref = if thermal_throttled {
            throttled = crate::recipe::FilmRecipe {
                denoise_chroma: 0.0,
                denoise_luma: 0.0,
                chromatic_aberration_amount: 0.0,
                clarity: 0.0,
                sharpening: 0.0,
                grain_amount: 0.0,
                ..recipe.clone()
            };
            &throttled
        } else {
            recipe
        };
        crate::gpu_compute_kernels::create_push_constants(
            render_width,
            render_height,
            recipe_ref,
            time,
            lut_present,
        )
    }

    pub(super) unsafe fn record_ycbcr_and_film_grade_passes(
        &self,
        cmdbuf: vk::CommandBuffer,
        ahb_image: vk::Image,
        use_resample_pass: bool,
        spec_pipeline: vk::Pipeline,
        grade: &PreviewGradeDispatch,
    ) {
        let (rw, rh) = (grade.render_width, grade.render_height);
        let slot = self.current_frame;
        // SAFETY: Command buffer is recording and all per-slot handles are valid.
        // `VK_EXT_queue_family_foreign` is required and enabled on the preview logical device, so
        // acquire ownership of the imported `AHardwareBuffer` image from `QUEUE_FAMILY_FOREIGN_EXT`.
        unsafe {
            let ahb_acquire_barrier = build_image_barrier(
                ahb_image,
                vk::AccessFlags::empty(),
                vk::AccessFlags::SHADER_READ,
                vk::ImageLayout::UNDEFINED,
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
            )
            .src_queue_family_index(vk::QUEUE_FAMILY_FOREIGN_EXT)
            .dst_queue_family_index(self.queue_family_index);
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                &[ahb_acquire_barrier],
            );
            if use_resample_pass {
                self.record_ycbcr_conversion_pass(
                    cmdbuf,
                    (grade.src_width, grade.src_height),
                    rw,
                    rh,
                    grade.transform,
                );
            }
            if grade.blur_active {
                let blur_src_img = if use_resample_pass {
                    self.ycbcr_rgba_images[slot].image
                } else {
                    ahb_image
                };
                self.record_preview_blur_passes(cmdbuf, blur_src_img, (rw, rh));
            }
            self.common.device.cmd_bind_pipeline(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                spec_pipeline,
            );
            self.common.device.cmd_bind_descriptor_sets(
                cmdbuf,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[self.film_grade_descriptor_sets[slot]],
                &[],
            );
            self.common.device.cmd_push_constants(
                cmdbuf,
                self.pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(&grade.push_constants),
            );
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                &[barrier_to_general_write(
                    self.intermediate_images[slot].image,
                )],
            );
            self.common.device.cmd_dispatch(
                cmdbuf,
                rw.div_ceil(embedded::film_grade_image::WORKGROUP_SIZE_X),
                rh.div_ceil(embedded::film_grade_image::WORKGROUP_SIZE_Y),
                1,
            );
        }
    }

    unsafe fn submit_and_present_frame(
        &self,
        cmdbuf: vk::CommandBuffer,
        image_index: u32,
    ) -> Result<SubmittedFrame, PreviewSubmitError> {
        let slot = self.current_frame;
        // SAFETY: Command buffer is ended; fence reset precedes `queue_submit`, and persistent
        // per-slot descriptor sets remain live until device idle on teardown/recreate.
        unsafe {
            // Reset frame fence immediately before `queue_submit` so any earlier failure leaves the
            // fence signaled for the next frame.
            self.common
                .device
                .reset_fences(&[self.in_flight_fences[slot]])
                .map_err(|e| {
                    PreviewSubmitError::AfterAcquireBeforeFenceReset(format!(
                        "Failed to reset preview fence: {e:?}"
                    ))
                })?;

            let wait_semaphores = [self.image_available_semaphores[slot]];
            let wait_stages = [vk::PipelineStageFlags::TRANSFER];
            let render_finished_sem = self
                .render_finished_semaphores
                .get(image_index as usize)
                .copied()
                .unwrap_or_else(|| {
                    self.render_finished_semaphores[slot % self.render_finished_semaphores.len()]
                });
            let signal_semaphores = [render_finished_sem];
            let cmdbufs = [cmdbuf];
            let submit_info = vk::SubmitInfo::default()
                .wait_semaphores(&wait_semaphores)
                .wait_dst_stage_mask(&wait_stages)
                .command_buffers(&cmdbufs)
                .signal_semaphores(&signal_semaphores);
            let gpu_started = std::time::Instant::now();
            self.common
                .device
                .queue_submit(self.queue, &[submit_info], self.in_flight_fences[slot])
                .map_err(|e| PreviewSubmitError::AfterAcquireAfterFenceReset {
                    message: format!("Vulkan: Failed to submit preview queue: {e:?}"),
                    device_lost: e == vk::Result::ERROR_DEVICE_LOST,
                })?;

            // Wait on the dedicated `FilmicVulkanPreview` background thread before `queue_present`
            // so Flutter's `ImageReaderSurfaceProducer` (`BufferItemConsumer::acquireBuffer`) on
            // Android's Main/UI Looper receives an already-signaled fence and never blocks UI
            // frames or MethodChannel polling inside `Fence::waitForever`.
            match self.common.device.wait_for_fences(
                &[self.in_flight_fences[slot]],
                true,
                PREVIEW_FENCE_TIMEOUT_NS,
            ) {
                Ok(()) => {}
                Err(vk::Result::TIMEOUT) => {
                    Self::android_log_warn(
                        "Vulkan: preview fence wait before present hit timeout; presenting with GPU sync",
                    );
                }
                Err(err) => {
                    Self::android_log_warn(&format!(
                        "Vulkan: preview fence wait before present failed ({err:?}); presenting to release swapchain image"
                    ));
                }
            }
            let gpu_elapsed = gpu_started.elapsed();

            let swapchains = [self.swapchain];
            let image_indices = [image_index];
            let present_info = vk::PresentInfoKHR::default()
                .wait_semaphores(&signal_semaphores)
                .swapchains(&swapchains)
                .image_indices(&image_indices);
            let present_result = match self
                .swapchain_loader
                .queue_present(self.queue, &present_info)
            {
                Ok(_) | Err(vk::Result::SUBOPTIMAL_KHR) => Ok(PresentOutcome::Presented),
                Err(
                    e @ (vk::Result::ERROR_OUT_OF_DATE_KHR | vk::Result::ERROR_SURFACE_LOST_KHR),
                ) => {
                    Self::android_log_warn(&format!(
                        "Vulkan: queue_present requires swapchain rebind ({e:?})"
                    ));
                    Ok(PresentOutcome::NeedsRebind)
                }
                Err(e) => Err(format!("Vulkan: Failed to present swapchain image: {e:?}")),
            };
            Ok(SubmittedFrame {
                image_index,
                gpu_elapsed,
                present_result,
            })
        }
    }

    pub(super) unsafe fn record_blit_and_present_frame(
        &self,
        cmdbuf: vk::CommandBuffer,
        image_index: u32,
        render_width: u32,
        render_height: u32,
    ) -> Result<SubmittedFrame, PreviewSubmitError> {
        let slot = self.current_frame;
        let intermediate = self.intermediate_images[slot].image;
        // SAFETY: Command buffer is recording; `cmd_blit_image` performs spec-compliant format
        // conversion from `R16G16B16A16_SFLOAT` intermediate storage to `R8G8B8A8_UNORM` swapchain.
        unsafe {
            let swap_image = self.swapchain_images[image_index as usize];
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                &[
                    build_image_barrier(
                        intermediate,
                        vk::AccessFlags::SHADER_WRITE,
                        vk::AccessFlags::TRANSFER_READ,
                        vk::ImageLayout::GENERAL,
                        vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                    ),
                    build_image_barrier(
                        swap_image,
                        vk::AccessFlags::empty(),
                        vk::AccessFlags::TRANSFER_WRITE,
                        vk::ImageLayout::UNDEFINED,
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    ),
                ],
            );
            let blit_region =
                build_2d_blit_region((render_width, render_height), (render_width, render_height));
            self.common.device.cmd_blit_image(
                cmdbuf,
                intermediate,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                swap_image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&blit_region),
                vk::Filter::NEAREST,
            );
            self.record_image_barriers(
                cmdbuf,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::BOTTOM_OF_PIPE,
                &[build_image_barrier(
                    swap_image,
                    vk::AccessFlags::TRANSFER_WRITE,
                    vk::AccessFlags::MEMORY_READ,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    vk::ImageLayout::PRESENT_SRC_KHR,
                )],
            );
            self.common.device.end_command_buffer(cmdbuf).map_err(|e| {
                PreviewSubmitError::AfterAcquireBeforeFenceReset(format!(
                    "Failed to end command buffer: {e:?}"
                ))
            })?;
            self.submit_and_present_frame(cmdbuf, image_index)
        }
    }
}
