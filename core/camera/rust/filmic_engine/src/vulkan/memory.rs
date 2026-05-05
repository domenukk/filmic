use ash::{vk, Device, Instance};

/// Represents a contiguous block of VRAM accessible by the GPU.
pub struct GpuBuffer {
    pub buffer: vk::Buffer,
    pub memory: vk::DeviceMemory,
    pub size: u64,
}

impl GpuBuffer {
    /// Allocates buffer memory on the graphics card and binds it.
    /// We specifically request `HOST_VISIBLE | HOST_COHERENT` so our CPU can memory-read/write it without manual cache flushing.
    pub fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        size: u64,
        usage: vk::BufferUsageFlags,
    ) -> Result<Self, &'static str> {
        let buffer_info = vk::BufferCreateInfo::builder()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        let buffer = unsafe { device.create_buffer(&buffer_info, None) }
            .map_err(|_| "Failed to create Vulkan Buffer")?;

        let mem_requirements = unsafe { device.get_buffer_memory_requirements(buffer) };
        let mem_properties = unsafe { instance.get_physical_device_memory_properties(p_device) };

        let required_properties =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;

        // Ensure the GPU has a memory heap that supports our required properties
        let memory_type_index = Self::find_memory_type(
            mem_requirements.memory_type_bits,
            required_properties,
            &mem_properties,
        )
        .ok_or("Failed to find suitable GPU memory type")?;

        let alloc_info = vk::MemoryAllocateInfo::builder()
            .allocation_size(mem_requirements.size)
            .memory_type_index(memory_type_index);

        let memory = unsafe { device.allocate_memory(&alloc_info, None) }
            .map_err(|_| "Failed to allocate GPU memory")?;

        unsafe {
            device
                .bind_buffer_memory(buffer, memory, 0)
                .map_err(|_| "Failed to bind buffer to VRAM")?;
        }

        Ok(Self {
            buffer,
            memory,
            size,
        })
    }

    fn find_memory_type(
        type_filter: u32,
        properties: vk::MemoryPropertyFlags,
        mem_properties: &vk::PhysicalDeviceMemoryProperties,
    ) -> Option<u32> {
        (0..mem_properties.memory_type_count).find(|&i| {
            (type_filter & (1 << i)) != 0
                && mem_properties.memory_types[i as usize]
                    .property_flags
                    .contains(properties)
        })
    }

    /// Safely pushes an arbitrary slice of data structures to the GPU.
    pub fn write_data<T: Copy>(&self, device: &Device, data: &[T]) -> Result<(), &'static str> {
        let data_size = std::mem::size_of_val(data) as u64;
        if data_size > self.size {
            return Err("Input data exceeds capacity of GPU buffer!");
        }

        unsafe {
            let data_ptr = device
                .map_memory(self.memory, 0, data_size, vk::MemoryMapFlags::empty())
                .map_err(|_| "Failed to map VRAM to CPU")?;

            let mut align =
                ash::util::Align::new(data_ptr, std::mem::align_of::<T>() as u64, data_size);
            align.copy_from_slice(data);

            device.unmap_memory(self.memory);
        }
        Ok(())
    }

    /// Safely pulls array structs back from the Graphics Card to System RAM.
    pub fn read_data<T: Copy + Default>(
        &self,
        device: &Device,
        count: usize,
    ) -> Result<Vec<T>, &'static str> {
        let data_size = (count * std::mem::size_of::<T>()) as u64;
        if data_size > self.size {
            return Err("Read request exceeds GPU buffer capacity.");
        }

        let mut output = vec![T::default(); count];

        unsafe {
            let data_ptr = device
                .map_memory(self.memory, 0, data_size, vk::MemoryMapFlags::empty())
                .map_err(|_| "Failed to map VRAM to CPU")?;

            std::ptr::copy_nonoverlapping(data_ptr as *const T, output.as_mut_ptr(), count);

            device.unmap_memory(self.memory);
        }
        Ok(output)
    }

    /// Freeing the underlying Vulkan memory allocations.
    pub fn destroy(&self, device: &Device) {
        unsafe {
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
        }
    }
}

pub struct GpuImage3D {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
}

pub struct UploadContext<'a> {
    pub instance: &'a Instance,
    pub p_device: vk::PhysicalDevice,
    pub device: &'a Device,
    pub queue: vk::Queue,
    pub command_pool: vk::CommandPool,
}
impl GpuImage3D {
    pub fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        size: u32,
    ) -> Result<Self, &'static str> {
        let tiling = if cfg!(target_vendor = "apple") {
            vk::ImageTiling::OPTIMAL
        } else {
            vk::ImageTiling::LINEAR
        };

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
            .tiling(tiling)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        let image = unsafe { device.create_image(&image_info, None) }
            .map_err(|_| "Failed to create Vulkan 3D Image")?;

        let mem_requirements = unsafe { device.get_image_memory_requirements(image) };
        let mem_properties = unsafe { instance.get_physical_device_memory_properties(p_device) };

        let required_properties = if cfg!(target_vendor = "apple") {
            vk::MemoryPropertyFlags::DEVICE_LOCAL
        } else {
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT
        };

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

    pub fn write_data_staged(
        &self,
        ctx: &UploadContext,
        data: &[f32],
        size: u32,
    ) -> Result<(), &'static str> {
        let data_size = std::mem::size_of_val(data) as u64;
        let staging_buffer = GpuBuffer::new(
            ctx.instance,
            ctx.p_device,
            ctx.device,
            data_size,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;

        staging_buffer.write_data(ctx.device, data)?;

        let alloc_info = vk::CommandBufferAllocateInfo::builder()
            .command_pool(ctx.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);

        let command_buffers = unsafe { ctx.device.allocate_command_buffers(&alloc_info) }
            .map_err(|_| "Failed to allocate command buffer")?;
        let command_buffer = command_buffers[0];

        let begin_info = vk::CommandBufferBeginInfo::builder()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);

        unsafe {
            ctx.device
                .begin_command_buffer(command_buffer, &begin_info)
                .map_err(|_| "Failed to begin command buffer")?;

            let barrier1 = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);

            ctx.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier1),
            );

            let copy_region = vk::BufferImageCopy::builder()
                .buffer_offset(0)
                .buffer_row_length(0)
                .buffer_image_height(0)
                .image_subresource(vk::ImageSubresourceLayers {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    mip_level: 0,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .image_offset(vk::Offset3D { x: 0, y: 0, z: 0 })
                .image_extent(vk::Extent3D {
                    width: size,
                    height: size,
                    depth: size,
                });

            ctx.device.cmd_copy_buffer_to_image(
                command_buffer,
                staging_buffer.buffer,
                self.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&copy_region),
            );

            let barrier2 = vk::ImageMemoryBarrier::builder()
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.image)
                .subresource_range(vk::ImageSubresourceRange {
                    aspect_mask: vk::ImageAspectFlags::COLOR,
                    base_mip_level: 0,
                    level_count: 1,
                    base_array_layer: 0,
                    layer_count: 1,
                })
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);

            ctx.device.cmd_pipeline_barrier(
                command_buffer,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier2),
            );

            ctx.device
                .end_command_buffer(command_buffer)
                .map_err(|_| "Failed to end command buffer")?;
        }

        let submit_info =
            vk::SubmitInfo::builder().command_buffers(std::slice::from_ref(&command_buffer));

        unsafe {
            ctx.device
                .queue_submit(
                    ctx.queue,
                    std::slice::from_ref(&submit_info),
                    vk::Fence::null(),
                )
                .map_err(|_| "Failed to submit queue")?;
            ctx.device
                .queue_wait_idle(ctx.queue)
                .map_err(|_| "Failed to wait for queue idle")?;

            ctx.device
                .free_command_buffers(ctx.command_pool, std::slice::from_ref(&command_buffer));
        }

        staging_buffer.destroy(ctx.device);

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
