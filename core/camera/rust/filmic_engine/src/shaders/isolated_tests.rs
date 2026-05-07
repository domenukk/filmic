#[cfg(test)]
mod tests {
    use ash::vk;

    use crate::{
        shaders::LUT_SHADER_WGSL,
        vulkan::{engine::VulkanEngine, pipeline::create_compute_shader},
    };

    #[test]
    fn test_vulkan_initialization() {
        let engine = VulkanEngine::new();
        assert!(
            engine.is_ok(),
            "Failed to initialize VulkanEngine: {:?}",
            engine.err()
        );
        let engine = engine.unwrap();

        let pdevice = engine.pick_physical_device();
        assert!(
            pdevice.is_ok(),
            "Failed to pick physical device: {:?}",
            pdevice.err()
        );
        let (pdevice, name) = pdevice.unwrap();
        println!("Picked physical device: {}", name);

        let queue_priorities = [1.0];
        let queue_create_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(0)
            .queue_priorities(&queue_priorities);

        let device_create_info = vk::DeviceCreateInfo::builder()
            .queue_create_infos(std::slice::from_ref(&queue_create_info));

        let device = unsafe {
            engine
                .instance
                .create_device(pdevice, &device_create_info, None)
        };

        assert!(
            device.is_ok(),
            "Failed to create logical device: {:?}",
            device.err()
        );
        let device = device.unwrap();

        unsafe {
            device.destroy_device(None);
        }
    }

    #[test]
    fn test_lut_pipeline_creation() {
        let engine = VulkanEngine::new().expect("No vulkan instance");
        let (p_device, _) = engine.pick_physical_device().unwrap();

        let queue_family_index = 0;
        let queue_info = vk::DeviceQueueCreateInfo::builder()
            .queue_family_index(queue_family_index)
            .queue_priorities(&[1.0])
            .build();
        let create_info =
            vk::DeviceCreateInfo::builder().queue_create_infos(std::slice::from_ref(&queue_info));
        let device =
            unsafe { engine.instance.create_device(p_device, &create_info, None) }.unwrap();

        let shader_source = LUT_SHADER_WGSL
            .replace("__BINDING_INPUT__", "0")
            .replace("__BINDING_LUT_TEX__", "1")
            .replace("__BINDING_OUTPUT__", "2")
            .replace("__BINDING_LUT_SAMP__", "3");
        let shader_module =
            create_compute_shader(&device, &shader_source).expect("Failed to create shader");

        // Create Descriptor Set Layout for LUT shader
        // Bindings:
        // 0: input_texture: texture_2d<f32>
        // 1: lut_texture: texture_3d<f32>
        // 2: output_texture: texture_storage_2d<rgba8unorm, write>
        // 3: lut_sampler: sampler
        let bindings = [
            vk::DescriptorSetLayoutBinding::builder()
                .binding(0)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(1)
                .descriptor_type(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(2)
                .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
            vk::DescriptorSetLayoutBinding::builder()
                .binding(3)
                .descriptor_type(vk::DescriptorType::SAMPLER)
                .descriptor_count(1)
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .build(),
        ];

        let layout_info = vk::DescriptorSetLayoutCreateInfo::builder().bindings(&bindings);
        let layout = unsafe { device.create_descriptor_set_layout(&layout_info, None) }.unwrap();

        let pipeline_layout_info =
            vk::PipelineLayoutCreateInfo::builder().set_layouts(std::slice::from_ref(&layout));
        let pipeline_layout =
            unsafe { device.create_pipeline_layout(&pipeline_layout_info, None) }.unwrap();

        let main_name = c"main";
        let shader_stage_info = vk::PipelineShaderStageCreateInfo::builder()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_module.module())
            .name(main_name);

        let pipeline_info = vk::ComputePipelineCreateInfo::builder()
            .stage(shader_stage_info.build())
            .layout(pipeline_layout);

        let pipelines = unsafe {
            device.create_compute_pipelines(
                vk::PipelineCache::null(),
                &[pipeline_info.build()],
                None,
            )
        };

        assert!(
            pipelines.is_ok(),
            "Failed to create compute pipeline: {:?}",
            pipelines.err()
        );
        let pipeline = pipelines.unwrap()[0];

        // Cleanup
        unsafe {
            device.destroy_pipeline(pipeline, None);
            device.destroy_pipeline_layout(pipeline_layout, None);
            device.destroy_descriptor_set_layout(layout, None);
            device.destroy_device(None);
        }
    }
}
