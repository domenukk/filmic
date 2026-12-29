use std::path::PathBuf;

use ash::{
    Device, Instance,
    vk::{self, Handle},
};
use gpu_compute::vulkan::pipeline_cache::{
    PipelineCacheKey, default_pipeline_cache_path, init_pipeline_cache, save_pipeline_cache,
};

/// Returns the build-time precomputed combined BLAKE3 digest of all embedded Filmic WGSL shader
/// kernels (`ALL_KERNELS`) in `0.0 ms` with zero runtime template expansion.
#[must_use]
pub const fn filmic_shader_bundle_blake3() -> [u8; 32] {
    crate::shaders::shader_bindings::embedded::PRECOMPUTED_SHADER_BUNDLE_BLAKE3
}

/// Resolves the on-disk path for a Vulkan `VkPipelineCache` blob keyed by [`PipelineCacheKey`].
///
/// The blob lives next to gpu-compute's own pipeline cache, under a Filmic-specific per-device
/// file name, so [`gpu_compute::vulkan::pipeline_cache::set_pipeline_cache_dir`] relocates both.
#[must_use]
pub fn resolve_pipeline_cache_path(key: &PipelineCacheKey) -> PathBuf {
    let filename = format!(
        "filmic_vk_pipeline_cache_{:08x}_{:08x}_{:08x}.bin",
        key.vendor_id, key.device_id, key.driver_version
    );
    default_pipeline_cache_path(key.vendor_id, key.device_id).with_file_name(filename)
}

/// Persistent Vulkan `vk::PipelineCache` wrapper backed by `gpu_compute::vulkan::pipeline_cache`.
#[derive(Debug, Clone)]
pub struct PersistentPipelineCache {
    pub handle: vk::PipelineCache,
    pub key: PipelineCacheKey,
    pub path: PathBuf,
    pub is_warm: bool,
}

impl PersistentPipelineCache {
    /// Initializes a persistent `vk::PipelineCache` keyed by physical device properties and the
    /// combined Filmic shader bundle BLAKE3 hash.
    ///
    /// # Errors
    ///
    /// Returns an error if the underlying `vkCreatePipelineCache` call fails.
    pub fn new(
        instance: &Instance,
        pdevice: vk::PhysicalDevice,
        device: &Device,
    ) -> Result<Self, String> {
        // SAFETY: `pdevice` is a valid physical device handle from `instance`.
        let props = unsafe { instance.get_physical_device_properties(pdevice) };
        let key = PipelineCacheKey::new(
            props.vendor_id,
            props.device_id,
            props.driver_version,
            props.pipeline_cache_uuid,
            filmic_shader_bundle_blake3(),
        );
        let path = resolve_pipeline_cache_path(&key);
        let init = init_pipeline_cache(device, &key, true, Some(path.clone()))
            .map_err(|e| format!("Failed to initialize Vulkan pipeline cache: {e}"))?;
        let resolved_path = init.path.unwrap_or(path);
        Ok(Self {
            handle: init.cache,
            key,
            path: resolved_path,
            is_warm: init.is_warm,
        })
    }

    /// Flushes the current `vk::PipelineCache` binary blob to disk atomically.
    pub fn flush(&self, device: &Device) {
        if !self.handle.is_null()
            && let Err(err) = save_pipeline_cache(device, self.handle, &self.path, &self.key)
        {
            log::debug!(
                "Failed to flush Vulkan pipeline cache to {}: {err}",
                self.path.display()
            );
        }
    }

    /// Flushes the `vk::PipelineCache` binary blob to disk and destroys the Vulkan cache handle.
    pub fn flush_and_destroy(&self, device: &Device) {
        self.flush(device);
        gpu_compute::vulkan::pipeline_cache::forget_pipeline_cache(&self.path, self.handle);
        if !self.handle.is_null() {
            // SAFETY: `self.handle` was created by `device` and is no longer referenced after destroy.
            unsafe {
                device.destroy_pipeline_cache(self.handle, None);
            }
        }
    }
}

const DESCRIPTOR_POOL_STORAGE_BUFFER_COUNT: u32 = 1;
const DESCRIPTOR_POOL_MAX_SETS: u32 = 1;
const PUSH_CONSTANTS_SIZE: u32 = {
    assert!(size_of::<PushConstants>() == 128);
    128
};

/// 5-second timeout for offline GPU fence waits to detect hangs instead of stalling indefinitely.
pub(crate) const GPU_FENCE_TIMEOUT_NS: u64 = 5_000_000_000;

/// Bounded 100 ms timeout for `vkAcquireNextImageKHR` so stalled Android surface consumers never
/// deadlock the camera preview or encoder thread.
#[cfg(target_os = "android")]
pub(crate) const SWAPCHAIN_ACQUIRE_TIMEOUT_NS: u64 = 100_000_000;

/// Bounded 500 ms timeout for real-time swapchain preview frame fences.
#[cfg(target_os = "android")]
pub(crate) const PREVIEW_FENCE_TIMEOUT_NS: u64 = 500_000_000;

pub struct ShaderModuleWrapper<'a> {
    device: &'a Device,
    module: vk::ShaderModule,
}

impl std::fmt::Debug for ShaderModuleWrapper<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShaderModuleWrapper")
            .field("module", &self.module)
            .finish()
    }
}

impl<'a> ShaderModuleWrapper<'a> {
    /// Creates a new RAII wrapper that will destroy the shader module on drop.
    #[must_use]
    pub fn new(device: &'a Device, module: vk::ShaderModule) -> Self {
        Self { device, module }
    }

    /// Returns the underlying Vulkan shader module handle.
    #[must_use]
    pub fn module(&self) -> vk::ShaderModule {
        self.module
    }
}

impl Drop for ShaderModuleWrapper<'_> {
    fn drop(&mut self) {
        // SAFETY: The shader module is owned by this wrapper and is destroyed when the wrapper goes out of scope.
        unsafe {
            self.device.destroy_shader_module(self.module, None);
        }
    }
}

fn create_shader_module_from_spirv<'a>(
    device: &'a Device,
    spirv_words: &[u32],
) -> Result<ShaderModuleWrapper<'a>, Box<dyn std::error::Error>> {
    let shader_info = vk::ShaderModuleCreateInfo::default().code(spirv_words);
    // SAFETY: `spirv_words` is valid SPIR-V bytecode and `device` is a live Vulkan device.
    let shader_module = unsafe { device.create_shader_module(&shader_info, None)? };
    Ok(ShaderModuleWrapper::new(device, shader_module))
}

/// Transpiles our WGSL string into SPIR-V bytes on the fly and creates a Vulkan Shader Module.
///
/// # Errors
///
/// Returns an error if WGSL parsing, validation, SPIR-V generation,
/// or Vulkan shader module creation fails.
pub fn create_compute_shader<'a>(
    device: &'a Device,
    wgsl_source: &str,
) -> Result<ShaderModuleWrapper<'a>, Box<dyn std::error::Error>> {
    let spirv_words = crate::shaders::compile_wgsl_to_spirv(wgsl_source)?;
    create_shader_module_from_spirv(device, &spirv_words)
}

/// Compiles a specialized `film_grade_image` WGSL shader into SPIR-V via the persistent
/// `spirv_cache` (`compile_specialized_film_grade_image`) and creates a Vulkan
/// [`ShaderModuleWrapper`].
///
/// # Errors
///
/// Returns an error if SPIR-V compilation or Vulkan shader module creation fails.
pub fn create_specialized_film_grade_shader(
    device: &Device,
    is_preview: bool,
    log_mode: i32,
    lut_enabled: bool,
    tonemap_mode: i32,
    is_raw: i32,
) -> Result<ShaderModuleWrapper<'_>, Box<dyn std::error::Error>> {
    let spirv_words = crate::shaders::compile_specialized_film_grade_image(
        is_preview,
        log_mode,
        i32::from(lut_enabled),
        tonemap_mode,
        is_raw,
        false,
    )?;
    create_shader_module_from_spirv(device, &spirv_words)
}

pub use crate::gpu_compute_kernels::{FilmSimUniforms, PushConstants};

#[derive(Debug)]
pub struct DispatchWorkgroups {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

/// A pre-compiled Vulkan Compute Pipeline ready to dispatch work.
#[derive(Debug)]
pub struct ComputeDispatcher {
    pub descriptor_pool: vk::DescriptorPool,
    pub descriptor_set_layout: vk::DescriptorSetLayout,
    pub descriptor_set: vk::DescriptorSet,
    pub pipeline_layout: vk::PipelineLayout,
    pub pipeline: vk::Pipeline,
    pub pipeline_cache: PersistentPipelineCache,
}

impl ComputeDispatcher {
    fn create_descriptor_pool(
        device: &Device,
    ) -> Result<vk::DescriptorPool, Box<dyn std::error::Error>> {
        let pool_sizes = [vk::DescriptorPoolSize::default()
            .ty(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(DESCRIPTOR_POOL_STORAGE_BUFFER_COUNT)];

        let pool_info = vk::DescriptorPoolCreateInfo::default()
            .pool_sizes(&pool_sizes)
            .max_sets(DESCRIPTOR_POOL_MAX_SETS);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        unsafe { Ok(device.create_descriptor_pool(&pool_info, None)?) }
    }

    fn create_descriptor_set_layout(
        device: &Device,
    ) -> Result<vk::DescriptorSetLayout, Box<dyn std::error::Error>> {
        let layout_bindings = [vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::COMPUTE)];

        let layout_info = vk::DescriptorSetLayoutCreateInfo::default().bindings(&layout_bindings);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        unsafe { Ok(device.create_descriptor_set_layout(&layout_info, None)?) }
    }

    fn create_pipeline_layout(
        device: &Device,
        layouts: &[vk::DescriptorSetLayout],
    ) -> Result<vk::PipelineLayout, Box<dyn std::error::Error>> {
        let push_constant_ranges = [vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(PUSH_CONSTANTS_SIZE)];

        let pipeline_layout_info = vk::PipelineLayoutCreateInfo::default()
            .set_layouts(layouts)
            .push_constant_ranges(&push_constant_ranges);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        unsafe { Ok(device.create_pipeline_layout(&pipeline_layout_info, None)?) }
    }

    fn create_compute_pipeline(
        device: &Device,
        pipeline_cache: vk::PipelineCache,
        pipeline_layout: vk::PipelineLayout,
        shader_module: vk::ShaderModule,
    ) -> Result<vk::Pipeline, Box<dyn std::error::Error>> {
        let main_name = c"main";
        let shader_stage_info = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module)
            .name(main_name);

        let pipeline_info = vk::ComputePipelineCreateInfo::default()
            .stage(shader_stage_info)
            .layout(pipeline_layout);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        unsafe {
            let pipelines = device
                .create_compute_pipelines(pipeline_cache, &[pipeline_info], None)
                .map_err(|(_, err)| format!("Failed to create Compute Pipeline: {err:?}"))?;
            Ok(pipelines[0])
        }
    }

    /// Validates that `PushConstants` fits within the device's reported
    /// `maxPushConstantsSize` limit.
    ///
    /// # Errors
    ///
    /// Returns an error if the struct exceeds the device limit.
    pub fn validate_push_constants_size(
        instance: &Instance,
        pdevice: vk::PhysicalDevice,
    ) -> Result<(), String> {
        // SAFETY: The physical device handle is valid.
        let props = unsafe { instance.get_physical_device_properties(pdevice) };
        let max_size = props.limits.max_push_constants_size;
        if PUSH_CONSTANTS_SIZE > max_size {
            return Err(format!(
                "PushConstants size ({PUSH_CONSTANTS_SIZE} bytes) exceeds device \
                 maxPushConstantsSize ({max_size} bytes)"
            ));
        }
        Ok(())
    }

    /// Bootstraps a single-buffer compute pipeline.
    /// Expects exactly ONE storage buffer bound at @group(0) @binding(0).
    ///
    /// # Errors
    ///
    /// Returns an error if push constants exceed device limits, or if descriptor
    /// pool/set/layout/pipeline creation fails.
    pub fn new(
        instance: &Instance,
        pdevice: vk::PhysicalDevice,
        device: &Device,
        shader_module: &ShaderModuleWrapper,
        buffer: vk::Buffer,
        buffer_size: u64,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        struct PipelineInitGuard<'a> {
            device: &'a Device,
            descriptor_pool: vk::DescriptorPool,
            descriptor_set_layout: vk::DescriptorSetLayout,
            pipeline_cache: Option<PersistentPipelineCache>,
            pipeline_layout: vk::PipelineLayout,
        }
        impl Drop for PipelineInitGuard<'_> {
            fn drop(&mut self) {
                if let Some(cache) = self.pipeline_cache.take() {
                    cache.flush_and_destroy(self.device);
                }
                // SAFETY: Partial handles were created on `self.device` and never submitted.
                unsafe {
                    if self.pipeline_layout != vk::PipelineLayout::null() {
                        self.device
                            .destroy_pipeline_layout(self.pipeline_layout, None);
                    }
                    if self.descriptor_set_layout != vk::DescriptorSetLayout::null() {
                        self.device
                            .destroy_descriptor_set_layout(self.descriptor_set_layout, None);
                    }
                    if self.descriptor_pool != vk::DescriptorPool::null() {
                        self.device
                            .destroy_descriptor_pool(self.descriptor_pool, None);
                    }
                }
            }
        }

        Self::validate_push_constants_size(instance, pdevice)?;
        let mut guard = PipelineInitGuard {
            device,
            descriptor_pool: vk::DescriptorPool::null(),
            descriptor_set_layout: vk::DescriptorSetLayout::null(),
            pipeline_cache: None,
            pipeline_layout: vk::PipelineLayout::null(),
        };
        guard.descriptor_pool = Self::create_descriptor_pool(device)?;
        guard.descriptor_set_layout = Self::create_descriptor_set_layout(device)?;

        // Allocate Descriptor Set
        let layouts = [guard.descriptor_set_layout];
        let alloc_info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(guard.descriptor_pool)
            .set_layouts(&layouts);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let descriptor_set = unsafe { device.allocate_descriptor_sets(&alloc_info)?[0] };

        // Bind the actual GPU Buffer to the Descriptor Set
        let buffer_info = [vk::DescriptorBufferInfo::default()
            .buffer(buffer)
            .offset(0)
            .range(buffer_size)];

        let write_descriptor_set = vk::WriteDescriptorSet::default()
            .dst_set(descriptor_set)
            .dst_binding(0)
            .dst_array_element(0)
            .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
            .buffer_info(&buffer_info);

        // SAFETY: The parameters are valid.
        unsafe {
            device.update_descriptor_sets(&[write_descriptor_set], &[]);
        }

        let cache = PersistentPipelineCache::new(instance, pdevice, device)?;
        let cache_handle = cache.handle;
        guard.pipeline_cache = Some(cache);
        guard.pipeline_layout = Self::create_pipeline_layout(device, &layouts)?;
        let pipeline = Self::create_compute_pipeline(
            device,
            cache_handle,
            guard.pipeline_layout,
            shader_module.module(),
        )?;
        let Some(pipeline_cache) = guard.pipeline_cache.take() else {
            // SAFETY: `pipeline` was just created on `device` and never submitted.
            unsafe { device.destroy_pipeline(pipeline, None) };
            return Err("ComputePipeline init guard missing pipeline cache".into());
        };
        pipeline_cache.flush(device);
        let descriptor_pool =
            std::mem::replace(&mut guard.descriptor_pool, vk::DescriptorPool::null());
        let descriptor_set_layout = std::mem::replace(
            &mut guard.descriptor_set_layout,
            vk::DescriptorSetLayout::null(),
        );
        let pipeline_layout =
            std::mem::replace(&mut guard.pipeline_layout, vk::PipelineLayout::null());

        Ok(Self {
            descriptor_pool,
            descriptor_set_layout,
            descriptor_set,
            pipeline_layout,
            pipeline,
            pipeline_cache,
        })
    }

    /// Dispatches the pipeline to the queue and hard-blocks the CPU until done.
    ///
    /// # Errors
    ///
    /// Returns an error if command pool/buffer creation, recording,
    /// submission, or fence wait fails.
    pub fn dispatch(
        &self,
        device: &Device,
        queue: vk::Queue,
        queue_family: u32,
        workgroups: &DispatchWorkgroups,
        push_constants: &PushConstants,
    ) -> Result<(), Box<dyn std::error::Error>> {
        struct DispatchGuard<'a> {
            device: &'a Device,
            command_pool: vk::CommandPool,
            fence: vk::Fence,
        }
        impl Drop for DispatchGuard<'_> {
            fn drop(&mut self) {
                // SAFETY: Caller only leaves handles populated when they are not in flight on GPU.
                unsafe {
                    if self.fence != vk::Fence::null() {
                        self.device.destroy_fence(self.fence, None);
                    }
                    if self.command_pool != vk::CommandPool::null() {
                        self.device.destroy_command_pool(self.command_pool, None);
                    }
                }
            }
        }

        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family)
            .flags(vk::CommandPoolCreateFlags::TRANSIENT);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let command_pool = unsafe { device.create_command_pool(&pool_info, None)? };
        let mut guard = DispatchGuard {
            device,
            command_pool,
            fence: vk::Fence::null(),
        };

        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(guard.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let command_buffer = unsafe { device.allocate_command_buffers(&alloc_info)?[0] };

        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);

        let push_constants_slice = bytemuck::bytes_of(push_constants);

        // SAFETY: All Vulkan command buffer operations are provided valid handles and parameters.
        unsafe {
            device.begin_command_buffer(command_buffer, &begin_info)?;

            device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline,
            );

            device.cmd_push_constants(
                command_buffer,
                self.pipeline_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                push_constants_slice,
            );

            device.cmd_bind_descriptor_sets(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline_layout,
                0,
                &[self.descriptor_set],
                &[],
            );
            device.cmd_dispatch(command_buffer, workgroups.x, workgroups.y, workgroups.z);
            device.end_command_buffer(command_buffer)?;
        }

        let submit_info =
            [vk::SubmitInfo::default().command_buffers(std::slice::from_ref(&command_buffer))];

        let fence_info = vk::FenceCreateInfo::default();
        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        guard.fence = unsafe { device.create_fence(&fence_info, None)? };

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let wait_res = unsafe {
            if let Err(err) = device.queue_submit(queue, &submit_info, guard.fence) {
                if err == vk::Result::ERROR_DEVICE_LOST {
                    guard.fence = vk::Fence::null();
                    guard.command_pool = vk::CommandPool::null();
                }
                return Err(err.into());
            }
            let res = device.wait_for_fences(&[guard.fence], true, GPU_FENCE_TIMEOUT_NS);
            if res.is_err()
                && let Err(idle_err) = device.device_wait_idle()
            {
                // Avoid destroying a fence/command pool that may still be in flight
                // (`VUID-vkDestroyFence-fence-01120`); leak handles instead of UB.
                log::error!(
                    "Vulkan dispatch wait failed ({res:?}) and device_wait_idle failed ({idle_err:?}); leaking transient fence and command pool"
                );
                guard.fence = vk::Fence::null();
                guard.command_pool = vk::CommandPool::null();
            }
            res
        };
        match wait_res {
            Ok(()) => Ok(()),
            Err(vk::Result::TIMEOUT) => Err("GPU processing timed out after 5s".into()),
            Err(e) => Err(format!("GPU fence wait failed: {e:?}").into()),
        }
    }

    /// Destroys all Vulkan objects owned by this dispatcher (pipeline, layout,
    /// descriptor pool, and descriptor set layout).
    ///
    /// The struct must not be used after calling this method.
    pub fn destroy(&self, device: &Device) {
        self.pipeline_cache.flush_and_destroy(device);
        // SAFETY: We ensure that the handles being destroyed are valid and owned by this instance.
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_pool(self.descriptor_pool, None);
            device.destroy_descriptor_set_layout(self.descriptor_set_layout, None);
        }
    }
}
