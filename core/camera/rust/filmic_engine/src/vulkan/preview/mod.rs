mod ahb_cache;
pub(crate) mod ahb_dl;
mod blur;
mod guards;
mod init;
mod lut_upload;
mod record;
mod render;
mod render_descriptors;
mod render_pipeline;

use ahb_cache::AhbImportCache;
use ash::vk;
use blur::PreviewBlurResources;
use guards::FrameData;
use init::{allocate_frame_image_pair, destroy_compute_pipeline_triple};

use crate::vulkan::{
    gpu_image::GpuImage2D,
    pipeline::{PREVIEW_FENCE_TIMEOUT_NS, SWAPCHAIN_ACQUIRE_TIMEOUT_NS},
};

const MAX_FRAMES_IN_FLIGHT: usize = 2;
const FULL_TURN_DEGREES: i32 = 360;
const DEGREES_90: i32 = 90;
const DEGREES_180: i32 = 180;
const DEGREES_270: i32 = 270;
const ROTATION_QUADRANT_0: u32 = 0;
const ROTATION_QUADRANT_90: u32 = 1;
const ROTATION_QUADRANT_180: u32 = 2;
const ROTATION_QUADRANT_270: u32 = 3;
const MIN_PREVIEW_CROP_SCALE: f32 = 1.0;
const MAX_PREVIEW_CROP_SCALE: f32 = 16.0;
const IDENTITY_CROP_EPSILON: f32 = 1.0e-4;
/// Matches `@group(0) @binding(1) var output_tex: texture_storage_2d<rgba16float, write>` in
/// `film_grade_image.tmpl.wgsl` (strict Vulkan shader storage image format parity).
const PREVIEW_INTERMEDIATE_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;
/// Matches `@group(0) @binding(1) var rgba_output: texture_storage_2d<rgba8unorm, write>` in
/// `ycbcr_convert.tmpl.wgsl`.
const PREVIEW_YCBCR_RGBA_FORMAT: vk::Format = vk::Format::R8G8B8A8_UNORM;

/// Outcome of a single [`PreviewPipeline::render`] invocation, reporting which in-flight slot
/// (`0..MAX_FRAMES_IN_FLIGHT`) took GPU ownership of the submitted `AHardwareBuffer` (after that
/// slot's prior GPU fence signaled), or [`Self::Skipped`] when no GPU work was submitted.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum PreviewRenderOutcome {
    /// Frame was submitted on `slot` (`in_flight_fences[slot]` for the previous frame on `slot`
    /// has already signaled, so any caller-retained buffer for `slot` is now GPU-idle).
    Submitted {
        /// Frame-in-flight slot index (`0..MAX_FRAMES_IN_FLIGHT`).
        slot: usize,
    },
    /// Frame was skipped (e.g. transient swapchain acquire or fence timeout) without GPU submit.
    Skipped,
    /// Swapchain returned `ERROR_OUT_OF_DATE_KHR` or `ERROR_SURFACE_LOST_KHR` and must be rebound.
    NeedsRebind,
}

/// Sensor orientation, horizontal selfie-mirror, and center zoom-crop transform applied by
/// `ycbcr_convert.tmpl.wgsl` during zero-copy Android `AHardwareBuffer` preview grading.
#[derive(Copy, Clone, Debug, PartialEq)]
pub struct PreviewFrameTransform {
    /// Clockwise sensor orientation in degrees (`0`, `90`, `180`, `270`).
    pub sensor_orientation_degrees: i32,
    /// Mirrors horizontally in display space (front-camera selfie preview).
    pub mirror_horizontal: bool,
    /// Center zoom crop scale (`>= 1.0`).
    pub crop_factor: f32,
}

impl Default for PreviewFrameTransform {
    fn default() -> Self {
        Self {
            sensor_orientation_degrees: 0,
            mirror_horizontal: false,
            crop_factor: MIN_PREVIEW_CROP_SCALE,
        }
    }
}

impl PreviewFrameTransform {
    /// Quantizes [`Self::sensor_orientation_degrees`] into `[0, 3]` clockwise 90° quadrants.
    #[must_use]
    pub const fn rotation_quadrants(self) -> u32 {
        match self
            .sensor_orientation_degrees
            .rem_euclid(FULL_TURN_DEGREES)
        {
            DEGREES_90 => ROTATION_QUADRANT_90,
            DEGREES_180 => ROTATION_QUADRANT_180,
            DEGREES_270 => ROTATION_QUADRANT_270,
            _ => ROTATION_QUADRANT_0,
        }
    }

    /// Returns a finite zoom crop scale clamped to `[1.0, 16.0]`.
    #[must_use]
    pub fn clamped_crop_scale(self) -> f32 {
        if self.crop_factor.is_finite() {
            self.crop_factor
                .clamp(MIN_PREVIEW_CROP_SCALE, MAX_PREVIEW_CROP_SCALE)
        } else {
            MIN_PREVIEW_CROP_SCALE
        }
    }

    /// Returns `true` when rotation, horizontal mirroring, and zoom crop are all identity.
    #[must_use]
    pub fn is_identity(self) -> bool {
        self.rotation_quadrants() == ROTATION_QUADRANT_0
            && !self.mirror_horizontal
            && (self.clamped_crop_scale() - MIN_PREVIEW_CROP_SCALE).abs() <= IDENTITY_CROP_EPSILON
    }
}

/// Push constants for the YCbCr-to-RGBA conversion compute shader (`ycbcr_convert.tmpl.wgsl`).
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
pub(super) struct YcbcrPushConstants {
    pub width: u32,
    pub height: u32,
    pub rotation_quadrants: u32,
    pub mirror_x: u32,
    pub crop_scale: f32,
    pub src_width: u32,
    pub src_height: u32,
    pub pad2: u32,
}

const _: () = assert!(
    size_of::<YcbcrPushConstants>()
        == size_of::<crate::shaders::shader_bindings::embedded::ycbcr_convert::YcbcrPushConstants>(
        )
);

pub struct SwapchainBundle {
    pub swapchain: vk::SwapchainKHR,
    pub loader: ash::khr::swapchain::Device,
    pub surface_format: vk::SurfaceFormatKHR,
    pub extent: vk::Extent2D,
    pub ahb_fn: ash::android::external_memory_android_hardware_buffer::DeviceFn,
}

impl std::fmt::Debug for SwapchainBundle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SwapchainBundle")
            .field("swapchain", &self.swapchain)
            .field("surface_format", &self.surface_format)
            .field("extent", &self.extent)
            .finish_non_exhaustive()
    }
}

pub(super) struct CachedLiveRecipeState {
    pub(super) recipe_gen: u64,
    pub(super) lut_gen: u64,
    pub(super) thermal_throttled: bool,
    pub(super) recipe: std::sync::Arc<crate::recipe::FilmRecipe>,
    pub(super) resolved_lut: Option<crate::presets::ActiveCustomLut>,
}

#[derive(Default)]
pub(super) struct PreviewPerfStats {
    pub(super) window_start: Option<std::time::Instant>,
    pub(super) frames: u32,
    pub(super) acquire_sum_us: u64,
    pub(super) gpu_sum_us: u64,
    pub(super) gpu_max_us: u64,
}

pub struct PreviewPipeline {
    pub common: crate::vulkan::common::VulkanCommon,
    instance: ash::Instance,
    pdevice: vk::PhysicalDevice,

    swapchain_loader: ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    swapchain_images: Vec<vk::Image>,
    swapchain_image_views: Vec<vk::ImageView>,
    swapchain_extent: vk::Extent2D,
    pipeline_layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    descriptor_set_layout: vk::DescriptorSetLayout,
    film_grade_descriptor_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    command_pool: vk::CommandPool,
    command_buffers: Vec<vk::CommandBuffer>,
    image_available_semaphores: Vec<vk::Semaphore>,
    render_finished_semaphores: Vec<vk::Semaphore>,
    in_flight_fences: Vec<vk::Fence>,
    images_in_flight: Vec<Option<usize>>,
    current_frame: usize,
    queue: vk::Queue,
    queue_family_index: u32,
    ahb_fn: ash::android::external_memory_android_hardware_buffer::DeviceFn,

    intermediate_images: [GpuImage2D; MAX_FRAMES_IN_FLIGHT],
    ycbcr_rgba_images: [GpuImage2D; MAX_FRAMES_IN_FLIGHT],
    blur_resources: Option<PreviewBlurResources>,
    ahb_cache: AhbImportCache,
    active_lut_source: Option<crate::presets::ActiveCustomLut>,
    active_lut_cache_index: Option<usize>,
    last_synced_lut_gens: Option<(u64, u64)>,
    lut_image_cache: std::collections::VecDeque<lut_upload::CachedPreviewLut>,
    lut_staging_buffer: Option<(u64, crate::vulkan::memory::GpuBuffer)>,
    cached_live_recipe: Option<CachedLiveRecipeState>,
    cached_packed_adv_color: Option<(u64, Vec<[f32; 4]>)>,
    cached_slot_ubo_keys: [Option<render_descriptors::SlotUboCacheKey>; MAX_FRAMES_IN_FLIGHT],
    cached_slot_adv_color_gens: [Option<u64>; MAX_FRAMES_IN_FLIGHT],
    cached_slot_fg_descs: [Option<render_descriptors::SlotFilmGradeDescKey>; MAX_FRAMES_IN_FLIGHT],
    cached_slot_ycbcr_descs: [Option<render_descriptors::SlotYcbcrDescKey>; MAX_FRAMES_IN_FLIGHT],
    cached_slot_blur_h_descs: [Option<render_descriptors::SlotBlurHDescKey>; MAX_FRAMES_IN_FLIGHT],
    ycbcr_pipeline: vk::Pipeline,
    ycbcr_pipeline_layout: vk::PipelineLayout,
    ycbcr_descriptor_set_layout: vk::DescriptorSetLayout,
    ycbcr_descriptor_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    frame_data: [Option<FrameData>; MAX_FRAMES_IN_FLIGHT],
    film_sim_buffers: [Option<crate::vulkan::memory::GpuBuffer>; MAX_FRAMES_IN_FLIGHT],
    adv_color_buffers: [Option<crate::vulkan::memory::GpuBuffer>; MAX_FRAMES_IN_FLIGHT],
    current_external_format: Option<u64>,
    ycbcr_conversion: vk::SamplerYcbcrConversion,
    ycbcr_sampler: vk::Sampler,
    pipeline_cache: SharedSpecPipelineCache,
    pipeline_compile_lock: std::sync::Arc<std::sync::Mutex<()>>,
    last_specialized_pipeline: Option<(SpecPipelineKey, vk::Pipeline)>,
    warmup_cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
    warmup_started: bool,
    warmup_thread: Option<std::thread::JoinHandle<()>>,
    perf_stats: PreviewPerfStats,
    _surface_guard: crate::workload_priority::VulkanPreviewSurfaceGuard,
}

type SpecPipelineKey = (i32, bool, i32, i32);
type SharedSpecPipelineCache =
    std::sync::Arc<std::sync::Mutex<std::collections::HashMap<SpecPipelineKey, vk::Pipeline>>>;

impl std::fmt::Debug for PreviewPipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreviewPipeline")
            .field("pdevice", &self.pdevice)
            .field("swapchain_extent", &self.swapchain_extent)
            .field("current_frame", &self.current_frame)
            .finish_non_exhaustive()
    }
}

impl PreviewPipeline {
    unsafe fn destroy_film_grade_pipeline_resources(&mut self) {
        self.stop_pipeline_warmup();
        // SAFETY: Warmup thread is joined, device is idle, and all handles belong to `self.common.device`.
        unsafe {
            for (_, pipe) in self
                .pipeline_cache
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .drain()
            {
                self.common.device.destroy_pipeline(pipe, None);
            }
            Self::free_persistent_descriptor_sets(
                &self.common.device,
                self.common.descriptor_pool,
                &mut self.film_grade_descriptor_sets,
                "film_grade",
            );
            destroy_compute_pipeline_triple(
                &self.common.device,
                self.descriptor_set_layout,
                self.pipeline_layout,
                self.pipeline,
            );
            self.pipeline = vk::Pipeline::null();
            self.pipeline_layout = vk::PipelineLayout::null();
            self.descriptor_set_layout = vk::DescriptorSetLayout::null();
        }
    }

    unsafe fn destroy_ycbcr_pipeline_and_sampler(&mut self) {
        // SAFETY: Caller waited for device idle and all handles belong to `self.common.device`.
        unsafe {
            Self::free_persistent_descriptor_sets(
                &self.common.device,
                self.common.descriptor_pool,
                &mut self.ycbcr_descriptor_sets,
                "YCbCr",
            );
            if self.ycbcr_pipeline != vk::Pipeline::null() {
                self.common
                    .device
                    .destroy_pipeline(self.ycbcr_pipeline, None);
                self.ycbcr_pipeline = vk::Pipeline::null();
            }
            if self.ycbcr_pipeline_layout != vk::PipelineLayout::null() {
                self.common
                    .device
                    .destroy_pipeline_layout(self.ycbcr_pipeline_layout, None);
                self.ycbcr_pipeline_layout = vk::PipelineLayout::null();
            }
            if self.ycbcr_descriptor_set_layout != vk::DescriptorSetLayout::null() {
                self.common
                    .device
                    .destroy_descriptor_set_layout(self.ycbcr_descriptor_set_layout, None);
                self.ycbcr_descriptor_set_layout = vk::DescriptorSetLayout::null();
            }
            if self.ycbcr_sampler != vk::Sampler::null() {
                self.common.device.destroy_sampler(self.ycbcr_sampler, None);
                self.ycbcr_sampler = vk::Sampler::null();
            }
            if self.ycbcr_conversion != vk::SamplerYcbcrConversion::null() {
                self.common
                    .device
                    .destroy_sampler_ycbcr_conversion(self.ycbcr_conversion, None);
                self.ycbcr_conversion = vk::SamplerYcbcrConversion::null();
            }
        }
    }

    pub(super) unsafe fn destroy_old_pipeline_resources(&mut self) {
        // SAFETY: Caller waited for device idle and all handles belong to `self.common.device`.
        unsafe {
            self.current_external_format = None;
            self.cached_slot_fg_descs.fill(None);
            self.cached_slot_ycbcr_descs.fill(None);
            self.cached_slot_blur_h_descs.fill(None);
            self.destroy_frame_data();
            // Flush cached AHB views because `VkSamplerYcbcrConversion` is being replaced.
            self.ahb_cache.clear(&self.common.device);
            self.destroy_film_grade_pipeline_resources();
            self.destroy_ycbcr_pipeline_and_sampler();
        }
    }

    pub(super) unsafe fn destroy_ycbcr_only_resources(&mut self) {
        // SAFETY: Caller waited for device idle and all handles belong to `self.common.device`.
        unsafe {
            self.current_external_format = None;
            self.cached_slot_ycbcr_descs.fill(None);
            self.cached_slot_fg_descs.fill(None);
            self.cached_slot_blur_h_descs.fill(None);
            self.destroy_frame_data();
            self.ahb_cache.clear(&self.common.device);
            self.destroy_ycbcr_pipeline_and_sampler();
        }
    }

    pub(super) fn android_log_info(msg: &str) {
        crate::vulkan::android_log::write_android_log(
            ndk_sys::android_LogPriority::ANDROID_LOG_INFO,
            msg,
        );
    }

    pub(super) fn android_log_error(msg: &str) {
        crate::vulkan::android_log::write_android_log(
            ndk_sys::android_LogPriority::ANDROID_LOG_ERROR,
            msg,
        );
    }

    fn destroy_frame_data(&mut self) {
        for (slot, frame_slot) in self.frame_data.iter_mut().enumerate() {
            self.ahb_cache.release_frame_slot(slot);
            if let Some(old_data) = frame_slot.take() {
                self.film_sim_buffers[slot] = Some(old_data.film_sim_buffer);
            }
        }
    }

    /// Detaches only the swapchain and swapchain-sized presentation resources before
    /// `SurfaceProducer.setSize(width, height)` so `VkInstance`, `VkDevice`, specialized Mali
    /// pipelines, `lut_image_cache`, `ycbcr_pipeline`, and `VulkanCommon` stay warm across resizes.
    ///
    /// Returns `true` when the swapchain was cleanly destroyed (or was already null), or `false`
    /// if `device_wait_idle()` failed and the swapchain was left intact.
    pub fn suspend_swapchain(&mut self) -> bool {
        // SAFETY: `self.common.device` is live and externally synchronized via `&mut self`.
        unsafe {
            if let Err(err) = self.common.device.device_wait_idle() {
                Self::android_log_warn(&format!(
                    "Vulkan: device_wait_idle failed during suspend_swapchain: {err:?}"
                ));
                return false;
            }
            self.destroy_frame_data();
            self.images_in_flight.clear();
            self.cached_slot_ycbcr_descs.fill(None);
            self.cached_slot_fg_descs.fill(None);
            self.cached_slot_blur_h_descs.fill(None);
            self.cached_slot_ubo_keys.fill(None);
            self.cached_slot_adv_color_gens.fill(None);
            for sem in self.render_finished_semaphores.drain(..) {
                self.common.device.destroy_semaphore(sem, None);
            }
            for view in self.swapchain_image_views.drain(..) {
                self.common.device.destroy_image_view(view, None);
            }
            self.swapchain_images.clear();
            if self.swapchain != vk::SwapchainKHR::null() {
                self.swapchain_loader
                    .destroy_swapchain(self.swapchain, None);
                self.swapchain = vk::SwapchainKHR::null();
            }
            self.swapchain_extent = vk::Extent2D {
                width: 0,
                height: 0,
            };
        }
        true
    }

    /// Rebuilds the Vulkan swapchain and swapchain-sized intermediate images for a resized
    /// `surface` while preserving compiled specialized pipelines, 3D LUT cache, and YCbCr setup.
    ///
    /// # Errors
    /// Returns an error if swapchain, image-view, intermediate image, or semaphore creation fails.
    pub fn rebind_swapchain(
        &mut self,
        entry: &ash::Entry,
        surface: vk::SurfaceKHR,
    ) -> Result<(), String> {
        if self.swapchain != vk::SwapchainKHR::null() && !self.suspend_swapchain() {
            return Err("Failed waiting device idle to suspend previous swapchain".to_string());
        }
        let SwapchainBundle {
            loader: swapchain_loader,
            swapchain,
            surface_format,
            extent,
            ahb_fn: _,
        } = Self::create_swapchain(
            entry,
            &self.instance,
            &self.common.device,
            self.pdevice,
            surface,
        )?;
        let (swapchain_images, swapchain_image_views) = match Self::create_image_views(
            &self.common.device,
            &swapchain_loader,
            swapchain,
            surface_format,
        ) {
            Ok(pair) => pair,
            Err(err) => {
                // SAFETY: Newly created swapchain was never presented.
                unsafe { swapchain_loader.destroy_swapchain(swapchain, None) };
                return Err(err);
            }
        };
        let render_sem_count = swapchain_images.len().max(MAX_FRAMES_IN_FLIGHT);
        let mut new_render_sems = Vec::with_capacity(render_sem_count);
        let sem_info = vk::SemaphoreCreateInfo::default();
        for _ in 0..render_sem_count {
            // SAFETY: Valid logical device.
            match unsafe { self.common.device.create_semaphore(&sem_info, None) } {
                Ok(sem) => new_render_sems.push(sem),
                Err(err) => {
                    // SAFETY: Cleanup partially created swapchain handles on failure.
                    unsafe {
                        render_pipeline::destroy_partial_swapchain(
                            &self.common.device,
                            &swapchain_loader,
                            swapchain,
                            &swapchain_image_views,
                            &new_render_sems,
                        );
                    }
                    return Err(format!(
                        "Failed to create render semaphore on rebind: {err:?}"
                    ));
                }
            }
        }
        let (intermediate_images, ycbcr_rgba_images) =
            match self.allocate_rebind_frame_images(extent) {
                Ok(pair) => pair,
                Err(err) => {
                    // SAFETY: Cleanup newly created swapchain handles on allocation failure.
                    unsafe {
                        render_pipeline::destroy_partial_swapchain(
                            &self.common.device,
                            &swapchain_loader,
                            swapchain,
                            &swapchain_image_views,
                            &new_render_sems,
                        );
                    }
                    return Err(err);
                }
            };
        for img in &std::mem::replace(&mut self.intermediate_images, intermediate_images) {
            img.destroy(&self.common.device);
        }
        for img in &std::mem::replace(&mut self.ycbcr_rgba_images, ycbcr_rgba_images) {
            img.destroy(&self.common.device);
        }
        self.images_in_flight = vec![None; swapchain_images.len()];
        self.swapchain_loader = swapchain_loader;
        self.swapchain = swapchain;
        self.swapchain_images = swapchain_images;
        self.swapchain_image_views = swapchain_image_views;
        self.swapchain_extent = extent;
        self.render_finished_semaphores = new_render_sems;
        self.cached_slot_ycbcr_descs.fill(None);
        self.cached_slot_fg_descs.fill(None);
        self.cached_slot_blur_h_descs.fill(None);
        self.cached_slot_ubo_keys.fill(None);
        self.cached_slot_adv_color_gens.fill(None);
        Ok(())
    }

    fn allocate_rebind_frame_images(
        &self,
        extent: vk::Extent2D,
    ) -> Result<
        (
            [GpuImage2D; MAX_FRAMES_IN_FLIGHT],
            [GpuImage2D; MAX_FRAMES_IN_FLIGHT],
        ),
        String,
    > {
        let inter = allocate_frame_image_pair(
            &self.instance,
            self.pdevice,
            &self.common.device,
            extent,
            PREVIEW_INTERMEDIATE_FORMAT,
            vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::TRANSFER_SRC,
        );
        let ycbcr = allocate_frame_image_pair(
            &self.instance,
            self.pdevice,
            &self.common.device,
            extent,
            PREVIEW_YCBCR_RGBA_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_SRC,
        );
        match (inter, ycbcr) {
            (Ok(a), Ok(b)) => Ok((a, b)),
            (Ok(imgs), Err(err)) | (Err(err), Ok(imgs)) => {
                for img in &imgs {
                    img.destroy(&self.common.device);
                }
                Err(format!("Failed allocating resized preview image: {err}"))
            }
            (Err(err), Err(_)) => Err(format!("Failed allocating resized preview image: {err}")),
        }
    }

    /// Waits for all in-flight preview submissions on `self.common.device` to complete and clears
    /// cached `AHardwareBuffer` imports so a retiring Camera2 `ImageReader` can safely close its
    /// `Image` buffers while preserving the live Vulkan swapchain across physical lens switches.
    pub fn flush_imported_inputs(&mut self) {
        // SAFETY: `self.common.device` is live and externally synchronized via `&mut self`.
        unsafe {
            if let Err(err) = self.common.device.device_wait_idle() {
                Self::android_log_warn(&format!(
                    "Vulkan: device_wait_idle failed during flush_imported_inputs: {err:?}"
                ));
                return;
            }
            self.destroy_frame_data();
            self.images_in_flight.fill(None);
            self.cached_slot_ycbcr_descs.fill(None);
            self.cached_slot_fg_descs.fill(None);
            self.cached_slot_blur_h_descs.fill(None);
            self.ahb_cache.clear(&self.common.device);
        }
    }

    unsafe fn destroy_intermediate_and_blur_resources(&mut self) {
        // SAFETY: Caller guarantees device is idle and `common.descriptor_pool` is still live.
        unsafe {
            if let Some(blur) = self.blur_resources.take() {
                blur.destroy(&self.common.device, self.common.descriptor_pool);
            }
            while let Some(cached_lut) = self.lut_image_cache.pop_front() {
                cached_lut.image.destroy(&self.common.device);
            }
            if let Some((_, staging)) = self.lut_staging_buffer.take() {
                staging.destroy(&self.common.device);
            }
            self.active_lut_cache_index = None;
            self.active_lut_source = None;
            self.last_synced_lut_gens = None;
            self.cached_slot_blur_h_descs.fill(None);
            self.ahb_cache.clear(&self.common.device);
            for img in &self.intermediate_images {
                img.destroy(&self.common.device);
            }
            for img in &self.ycbcr_rgba_images {
                img.destroy(&self.common.device);
            }
            self.destroy_ycbcr_pipeline_and_sampler();
        }
    }

    unsafe fn destroy_swapchain_and_sync_primitives(&mut self) {
        // SAFETY: Caller guarantees device is idle and all child descriptors/buffers are freed
        // before destroying `self.common` and returning to `VulkanContext::drop`.
        unsafe {
            for film_sim_buffer in self.film_sim_buffers.iter_mut().filter_map(Option::take) {
                film_sim_buffer.destroy(&self.common.device);
            }
            for adv_color_buffer in self.adv_color_buffers.iter_mut().filter_map(Option::take) {
                adv_color_buffer.destroy(&self.common.device);
            }
            for &fence in &self.in_flight_fences {
                self.common.device.destroy_fence(fence, None);
            }
            for &sem in &self.image_available_semaphores {
                self.common.device.destroy_semaphore(sem, None);
            }
            for &sem in &self.render_finished_semaphores {
                self.common.device.destroy_semaphore(sem, None);
            }
            self.common
                .device
                .destroy_command_pool(self.command_pool, None);
            self.destroy_film_grade_pipeline_resources();
            for &view in &self.swapchain_image_views {
                self.common.device.destroy_image_view(view, None);
            }
            if self.swapchain != vk::SwapchainKHR::null() {
                self.swapchain_loader
                    .destroy_swapchain(self.swapchain, None);
            }
            self.common.destroy();
        }
    }
}

impl Drop for PreviewPipeline {
    fn drop(&mut self) {
        self.stop_pipeline_warmup();
        // SAFETY: Background warmup thread is joined and device is waited idle first; all
        // instance-owned descriptor sets, blur pipelines, LRU-cached AHB imports, persistently
        // mapped UBOs, and double-buffered images are freed strictly before `common.destroy()`
        // and `vkDestroyDevice`.
        unsafe {
            if let Err(e) = self.common.device.device_wait_idle() {
                Self::android_log_error(&format!("Vulkan: device_wait_idle failed in drop: {e:?}"));
            }
            self.destroy_frame_data();
            self.destroy_intermediate_and_blur_resources();
            self.destroy_swapchain_and_sync_primitives();
        }
    }
}
