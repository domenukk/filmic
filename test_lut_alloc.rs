use ash::{vk, Device, Instance};

pub struct GpuImage3D {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
}

impl GpuImage3D {
    pub fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        size: u32,
    ) -> Result<Self, &'static str> {
        let image_info = vk::ImageCreateInfo::builder()
            .image_type(vk::ImageType::TYPE_3D)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .extent(vk::Extent3D {
                width: size,
                height: size,
                depth: size,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::LINEAR)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        let image = unsafe { device.create_image(&image_info, None) }
            .map_err(|_| "Failed to create Vulkan 3D Image")?;

        let mem_requirements = unsafe { device.get_image_memory_requirements(image) };
        let mem_properties = unsafe { instance.get_physical_device_memory_properties(p_device) };

        let required_properties =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;

        let mut memory_type_index = None;
        for i in 0..mem_properties.memory_type_count {
            if (mem_requirements.memory_type_bits & (1 << i)) != 0
                && mem_properties.memory_types[i as usize]
                    .property_flags
                    .contains(required_properties)
            {
                memory_type_index = Some(i);
                break;
            }
        }
        let memory_type_index =
            memory_type_index.ok_or("Failed to find suitable GPU memory type")?;

        let alloc_info = vk::MemoryAllocateInfo::builder()
            .allocation_size(mem_requirements.size)
            .memory_type_index(memory_type_index);

        let memory = unsafe { device.allocate_memory(&alloc_info, None) }
            .map_err(|_| "Failed to allocate GPU memory for image")?;

        unsafe {
            device
                .bind_image_memory(image, memory, 0)
                .map_err(|_| "Failed to bind image memory")?;
        }

        let view_info = vk::ImageViewCreateInfo::builder()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_3D)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .subresource_range(vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            });

        let view = unsafe { device.create_image_view(&view_info, None) }
            .map_err(|_| "Failed to create Vulkan 3D Image View")?;

        Ok(Self {
            image,
            memory,
            view,
        })
    }

    pub fn write_data(
        &self,
        device: &Device,
        data: &[f32],
        data_size: u64,
    ) -> Result<(), &'static str> {
        unsafe {
            let data_ptr = device
                .map_memory(self.memory, 0, data_size, vk::MemoryMapFlags::empty())
                .map_err(|_| "Failed to map VRAM to CPU")?;

            let mut align =
                ash::util::Align::new(data_ptr, std::mem::align_of::<f32>() as u64, data_size);
            align.copy_from_slice(data);

            device.unmap_memory(self.memory);
        }
        Ok(())
    }

    pub fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}
