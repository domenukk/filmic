use ash::{vk, Device};

/// Transpiles our WGSL string into SPIR-V bytes on the fly and creates a Vulkan Shader Module.
#[must_use]
pub fn create_compute_shader(device: &Device, wgsl_source: &str) -> vk::ShaderModule {
    let module = naga::front::wgsl::parse_str(wgsl_source).expect("WGSL parse error!");
    let mut validator = naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    );
    let module_info = validator
        .validate(&module)
        .expect("WGSL validation failed!");

    let spirv_options = naga::back::spv::Options {
        lang_version: (1, 0),
        flags: naga::back::spv::WriterFlags::empty(),
        binding_map: Default::default(),
        capabilities: None,
        bounds_check_policies: naga::proc::BoundsCheckPolicies::default(),
        zero_initialize_workgroup_memory: naga::back::spv::ZeroInitializeWorkgroupMemoryMode::None,
    };

    let spirv_words = naga::back::spv::write_vec(&module, &module_info, &spirv_options, None)
        .expect("Failed to emit SPIR-V!");

    let shader_info = vk::ShaderModuleCreateInfo::builder().code(&spirv_words);
    unsafe {
        device
            .create_shader_module(&shader_info, None)
            .expect("Shader creation failed")
    }
}

#[repr(C)]
#[derive(Copy, Clone)]
pub struct PushConstants {
    pub curves_midpoint: f32,
    pub vignette_amount: f32,
    pub grain_amount: f32,
    pub light_leak_intensity: f32,
    pub hdr_intensity: f32,
    pub shadow_lift: f32,
    pub highlight_rolloff: f32,
    pub width: f32,
    pub height: f32,
    pub peaking_sensitivity: f32,
    pub peaking_color: i32,
    pub zebra_stripes_enabled: i32,
    pub time: f32,
    pub exposure_compensation: f32,
    pub temperature: f32,
    pub tint: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub clarity: f32,
    pub sharpening: f32,
    pub denoise_chroma: f32,
    pub denoise_luma: f32,
    pub halation_amount: f32,
}

pub struct DispatchWorkgroups {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

/// A pre-compiled Vulkan Compute Pipeline ready to dispatch work.
pub struct ComputeDispatcher {
    pub descriptor_pool: vk::DescriptorPool,
    pub descriptor_set_layout: vk::DescriptorSetLayout,
    pub descriptor_set: vk::DescriptorSet,
    pub pipeline_layout: vk::PipelineLayout,
    pub pipeline: vk::Pipeline,
}

impl ComputeDispatcher {
    /// Bootstraps a single-buffer compute pipeline.
    /// Expects exactly ONE storage buffer bound at @group(0) @binding(0).
    pub fn new(
        device: &Device,
        shader_module: vk::ShaderModule,
        buffer: vk::Buffer,
        buffer_size: u64,
    ) -> Result<Self, &'static str> {
        unsafe {
            // 1. Descriptor Pool
            let pool_sizes = [vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .build()];

            let pool_info = vk::DescriptorPoolCreateInfo::builder()
                .pool_sizes(&pool_sizes)
                .max_sets(1);
            let descriptor_pool = device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|_| "Failed to create Descriptor Pool")?;

            // 2. Descriptor Set Layout
            let layout_bindings = [vk::DescriptorSetLayoutBinding::builder()
                .binding(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build()];

            let layout_info =
                vk::DescriptorSetLayoutCreateInfo::builder().bindings(&layout_bindings);
            let descriptor_set_layout = device
                .create_descriptor_set_layout(&layout_info, None)
                .map_err(|_| "Failed to create Descriptor Set Layout")?;

            // 3. Allocate Descriptor Set
            let layouts = [descriptor_set_layout];
            let alloc_info = vk::DescriptorSetAllocateInfo::builder()
                .descriptor_pool(descriptor_pool)
                .set_layouts(&layouts);
            let descriptor_set = device
                .allocate_descriptor_sets(&alloc_info)
                .map_err(|_| "Failed to allocate Descriptor Set")?[0];

            // 4. Bind the actual GPU Buffer to the Descriptor Set
            let buffer_info = [vk::DescriptorBufferInfo::builder()
                .buffer(buffer)
                .offset(0)
                .range(buffer_size)
                .build()];

            let write_descriptor_set = vk::WriteDescriptorSet::builder()
                .dst_set(descriptor_set)
                .dst_binding(0)
                .dst_array_element(0)
                .descriptor_type(vk::DescriptorType::STORAGE_BUFFER)
                .buffer_info(&buffer_info);
            device.update_descriptor_sets(&[write_descriptor_set.build()], &[]);

            // 5. Pipeline Layout
            let push_constant_ranges = [vk::PushConstantRange::builder()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .offset(0)
                .size(std::mem::size_of::<PushConstants>() as u32)
                .build()];

            let pipeline_layout_info = vk::PipelineLayoutCreateInfo::builder()
                .set_layouts(&layouts)
                .push_constant_ranges(&push_constant_ranges);
            let pipeline_layout = device
                .create_pipeline_layout(&pipeline_layout_info, None)
                .map_err(|_| "Failed to create Pipeline Layout")?;

            // 6. Compute Pipeline
            let main_name = c"main";
            let shader_stage_info = vk::PipelineShaderStageCreateInfo::builder()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(shader_module)
                .name(main_name);

            let pipeline_info = vk::ComputePipelineCreateInfo::builder()
                .stage(shader_stage_info.build())
                .layout(pipeline_layout);

            let pipeline = device
                .create_compute_pipelines(vk::PipelineCache::null(), &[pipeline_info.build()], None)
                .map_err(|_| "Failed to create Compute Pipeline")?[0];

            Ok(Self {
                descriptor_pool,
                descriptor_set_layout,
                descriptor_set,
                pipeline_layout,
                pipeline,
            })
        }
    }

    /// Dispatches the pipeline to the queue and hard-blocks the CPU until done.
    pub fn dispatch(
        &self,
        device: &Device,
        queue: vk::Queue,
        queue_family: u32,
        workgroups: DispatchWorkgroups,
        push_constants: &PushConstants,
    ) -> Result<(), &'static str> {
        unsafe {
            let pool_info = vk::CommandPoolCreateInfo::builder()
                .queue_family_index(queue_family)
                .flags(vk::CommandPoolCreateFlags::TRANSIENT);
            let command_pool = device
                .create_command_pool(&pool_info, None)
                .map_err(|_| "Failed to create command pool")?;

            let alloc_info = vk::CommandBufferAllocateInfo::builder()
                .command_pool(command_pool)
                .level(vk::CommandBufferLevel::PRIMARY)
                .command_buffer_count(1);
            let command_buffer = device
                .allocate_command_buffers(&alloc_info)
                .map_err(|_| "Failed to allocate command buffer")?[0];

            let begin_info = vk::CommandBufferBeginInfo::builder()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            device
                .begin_command_buffer(command_buffer, &begin_info)
                .map_err(|_| "Failed to begin command buffer")?;

            device.cmd_bind_pipeline(
                command_buffer,
                vk::PipelineBindPoint::COMPUTE,
                self.pipeline,
            );

            let push_constants_ptr =
                std::ptr::from_ref::<PushConstants>(push_constants).cast::<u8>();
            let push_constants_slice = std::slice::from_raw_parts(
                push_constants_ptr,
                std::mem::size_of::<PushConstants>(),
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
            device
                .end_command_buffer(command_buffer)
                .map_err(|_| "Failed to end command buffer")?;

            let submit_info = [vk::SubmitInfo::builder()
                .command_buffers(&[command_buffer])
                .build()];

            let fence_info = vk::FenceCreateInfo::builder();
            let fence = device
                .create_fence(&fence_info, None)
                .map_err(|_| "Failed to create fence")?;

            device
                .queue_submit(queue, &submit_info, fence)
                .map_err(|_| "Failed to submit queue")?;
            device
                .wait_for_fences(&[fence], true, u64::MAX)
                .map_err(|_| "Compute hang!")?;

            device.destroy_fence(fence, None);
            device.destroy_command_pool(command_pool, None);
        }
        Ok(())
    }

    pub fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_pool(self.descriptor_pool, None);
            device.destroy_descriptor_set_layout(self.descriptor_set_layout, None);
        }
    }
}
