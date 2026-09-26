use ash::{Device, Instance, vk};

#[derive(Debug)]
pub struct GpuBuffer {
    pub buffer: vk::Buffer,
    pub memory: vk::DeviceMemory,
    pub size: u64,
}

impl GpuBuffer {
    /// Allocates a GPU buffer with the given size and usage flags.
    ///
    /// # Errors
    ///
    /// Returns an error if Vulkan buffer creation, memory allocation, or binding fails.
    pub fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        size: u64,
        usage: vk::BufferUsageFlags,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let buffer_info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        // SAFETY: Valid device handle and buffer create info.
        let buffer = unsafe { device.create_buffer(&buffer_info, None) }?;

        // SAFETY: Buffer was just created successfully.
        let mem_requirements = unsafe { device.get_buffer_memory_requirements(buffer) };
        // SAFETY: Physical device handle is valid.
        let mem_properties = unsafe { instance.get_physical_device_memory_properties(p_device) };

        let required_properties =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;

        let Some(memory_type_index) = Self::find_memory_type(
            mem_requirements.memory_type_bits,
            required_properties,
            &mem_properties,
        ) else {
            // SAFETY: Buffer was created above and must be cleaned up; no memory bound yet.
            unsafe { device.destroy_buffer(buffer, None) };
            return Err("Failed to find suitable GPU memory type".into());
        };

        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(mem_requirements.size)
            .memory_type_index(memory_type_index);

        // SAFETY: Valid device handle and allocation info with valid memory type.
        let memory = match unsafe { device.allocate_memory(&alloc_info, None) } {
            Ok(mem) => mem,
            Err(e) => {
                // SAFETY: Buffer must be cleaned up on allocation failure.
                unsafe { device.destroy_buffer(buffer, None) };
                return Err(e.into());
            }
        };

        // SAFETY: Buffer and memory were created from this device.
        if let Err(e) = unsafe { device.bind_buffer_memory(buffer, memory, 0) } {
            // SAFETY: Cleaning up both memory and buffer on bind failure.
            unsafe {
                device.free_memory(memory, None);
                device.destroy_buffer(buffer, None);
            }
            return Err(e.into());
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

    /// Copies `data` into the GPU buffer via a host-visible memory mapping.
    ///
    /// # Errors
    ///
    /// Returns an error if the data exceeds buffer capacity or memory mapping fails.
    pub fn write_data<T: Copy>(
        &self,
        device: &Device,
        data: &[T],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let data_size = size_of_val(data) as u64;
        if data_size > self.size {
            return Err("Input data exceeds capacity of GPU buffer!".into());
        }

        // SAFETY: Memory is host-visible, not currently mapped, and data fits within buffer size.
        unsafe {
            let data_ptr =
                device.map_memory(self.memory, 0, data_size, vk::MemoryMapFlags::empty())?;

            let mut align = ash::util::Align::new(data_ptr, align_of::<T>() as u64, data_size);
            align.copy_from_slice(data);

            device.unmap_memory(self.memory);
        }
        Ok(())
    }

    /// Safely pulls array structs back from the Graphics Card to System RAM.
    ///
    /// # Errors
    ///
    /// Returns an error if size overflows, data exceeds capacity, or memory mapping fails.
    pub fn read_data<T: Copy + Default>(
        &self,
        device: &Device,
        count: usize,
    ) -> Result<Vec<T>, Box<dyn std::error::Error>> {
        let data_size = count
            .checked_mul(size_of::<T>())
            .ok_or("Integer overflow calculating read data size")? as u64;
        if data_size > self.size {
            return Err("Read request exceeds GPU buffer capacity.".into());
        }

        let mut output = vec![T::default(); count];

        // SAFETY: Memory is host-visible, not currently mapped, and read size fits within buffer.
        unsafe {
            let data_ptr =
                device.map_memory(self.memory, 0, data_size, vk::MemoryMapFlags::empty())?;

            let align = align_of::<T>();
            if !(data_ptr as usize).is_multiple_of(align) {
                device.unmap_memory(self.memory);
                return Err("Mapped memory is not properly aligned for type T".into());
            }

            std::ptr::copy_nonoverlapping(data_ptr as *const T, output.as_mut_ptr(), count);

            device.unmap_memory(self.memory);
        }
        Ok(output)
    }

    /// Destroys the Vulkan buffer and frees its backing device memory.
    ///
    /// The struct must not be used after calling this method.
    pub fn destroy(&self, device: &Device) {
        // SAFETY: Buffer and memory were created by this device and are no longer in use.
        unsafe {
            device.destroy_buffer(self.buffer, None);
            device.free_memory(self.memory, None);
        }
    }
}

#[derive(Debug)]
pub struct GpuImage3D {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
}

impl gpu_compute::vulkan::Binding for GpuImage3D {
    fn binding_type(&self) -> gpu_compute::layout::BindingType {
        gpu_compute::layout::BindingType::SampledImage3D
    }

    fn raw_buffer(&self) -> vk::Buffer {
        vk::Buffer::null()
    }

    fn raw_image_view(&self) -> vk::ImageView {
        self.view
    }

    fn image_layout(&self) -> vk::ImageLayout {
        vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL
    }

    fn size_bytes(&self) -> u64 {
        0
    }

    fn element_count(&self) -> usize {
        1
    }

    fn element_type_name(&self) -> &'static str {
        "Image3D"
    }
}

pub struct UploadContext<'a> {
    pub instance: &'a Instance,
    pub p_device: vk::PhysicalDevice,
    pub device: &'a Device,
    pub queue: vk::Queue,
    pub command_pool: vk::CommandPool,
}

impl std::fmt::Debug for UploadContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UploadContext")
            .field("p_device", &self.p_device)
            .field("queue", &self.queue)
            .field("command_pool", &self.command_pool)
            .finish_non_exhaustive()
    }
}

impl GpuImage3D {
    /// Creates a 3D GPU image with the given dimensions and tiling mode.
    ///
    /// # Errors
    ///
    /// Returns an error if Vulkan image/memory/view creation fails.
    pub fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        size: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let tiling = if cfg!(target_vendor = "apple") {
            vk::ImageTiling::OPTIMAL
        } else {
            vk::ImageTiling::LINEAR
        };

        // Use PREINITIALIZED for LINEAR-tiled images so write_data() can safely
        // map memory without requiring a layout transition first.
        let initial_layout = if tiling == vk::ImageTiling::LINEAR {
            vk::ImageLayout::PREINITIALIZED
        } else {
            vk::ImageLayout::UNDEFINED
        };

        let image_info = vk::ImageCreateInfo::default()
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
            .initial_layout(initial_layout);

        // SAFETY: Valid device handle and image create info.
        let image = unsafe { device.create_image(&image_info, None) }?;

        // SAFETY: Image was just created successfully.
        let mem_requirements = unsafe { device.get_image_memory_requirements(image) };
        // SAFETY: Physical device handle is valid.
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
        let Some(memory_type_index) = memory_type_index else {
            // SAFETY: Image was created above; no memory bound yet.
            unsafe { device.destroy_image(image, None) };
            return Err("Failed to find suitable GPU memory type".into());
        };

        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(mem_requirements.size)
            .memory_type_index(memory_type_index);

        // SAFETY: Valid device handle and allocation info with valid memory type.
        let memory = match unsafe { device.allocate_memory(&alloc_info, None) } {
            Ok(mem) => mem,
            Err(e) => {
                // SAFETY: Image must be cleaned up on allocation failure.
                unsafe { device.destroy_image(image, None) };
                return Err(e.into());
            }
        };

        // SAFETY: Image and memory were created from this device.
        if let Err(e) = unsafe { device.bind_image_memory(image, memory, 0) } {
            // SAFETY: Cleaning up both memory and image on bind failure.
            unsafe {
                device.free_memory(memory, None);
                device.destroy_image(image, None);
            }
            return Err(e.into());
        }

        let view_info = vk::ImageViewCreateInfo::default()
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

        // SAFETY: Valid device, image handle, and view create info.
        let view = match unsafe { device.create_image_view(&view_info, None) } {
            Ok(v) => v,
            Err(e) => {
                // SAFETY: Cleaning up image and memory on view creation failure.
                unsafe {
                    device.destroy_image(image, None);
                    device.free_memory(memory, None);
                }
                return Err(e.into());
            }
        };

        Ok(Self {
            image,
            memory,
            view,
        })
    }

    /// Writes float data directly into the image's host-visible memory.
    ///
    /// # Errors
    ///
    /// Returns an error if the data exceeds the mapping size or memory mapping fails.
    pub fn write_data(
        &self,
        device: &Device,
        data: &[f32],
        data_size: u64,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let actual_data_size = size_of_val(data) as u64;
        if actual_data_size > data_size {
            return Err("Input data exceeds specified mapping size for GpuImage3D".into());
        }

        // SAFETY: Memory is host-visible, not currently mapped, and data fits within the specified size.
        unsafe {
            let data_ptr =
                device.map_memory(self.memory, 0, data_size, vk::MemoryMapFlags::empty())?;

            let mut align = ash::util::Align::new(data_ptr, align_of::<f32>() as u64, data_size);
            align.copy_from_slice(data);

            device.unmap_memory(self.memory);
        }
        Ok(())
    }

    /// Writes data to the image via a staging buffer and GPU-side copy.
    ///
    /// # Errors
    ///
    /// Returns an error if staging buffer creation, data upload, or GPU copy fails.
    pub fn write_data_staged(
        &self,
        ctx: &UploadContext,
        data: &[f32],
        size: u32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let data_size = size_of_val(data) as u64;
        let staging_buffer = GpuBuffer::new(
            ctx.instance,
            ctx.p_device,
            ctx.device,
            data_size,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )?;

        staging_buffer.write_data(ctx.device, data)?;

        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(ctx.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);

        // SAFETY: Valid device and command pool.
        let command_buffers = unsafe { ctx.device.allocate_command_buffers(&alloc_info) }?;
        let command_buffer = command_buffers[0];

        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);

        // SAFETY: Records Vulkan barriers and buffer-to-image copy into command_buffer.
        // All handles are valid for the duration of this recording.
        unsafe {
            ctx.device
                .begin_command_buffer(command_buffer, &begin_info)?;
            self.record_staged_copy_commands(ctx.device, command_buffer, &staging_buffer, size);
            ctx.device.end_command_buffer(command_buffer)?;
        }

        let submit_info =
            vk::SubmitInfo::default().command_buffers(std::slice::from_ref(&command_buffer));

        // SAFETY: Submits the recorded command buffer, waits for completion, then frees it.
        // The fence-less submit is safe because we immediately wait for the queue to drain.
        unsafe {
            ctx.device.queue_submit(
                ctx.queue,
                std::slice::from_ref(&submit_info),
                vk::Fence::null(),
            )?;
            ctx.device.queue_wait_idle(ctx.queue)?;

            ctx.device
                .free_command_buffers(ctx.command_pool, std::slice::from_ref(&command_buffer));
        }

        staging_buffer.destroy(ctx.device);

        Ok(())
    }

    /// Records pipeline barriers and a buffer-to-image copy into `cmd`.
    ///
    /// Transitions the image from `UNDEFINED` → `TRANSFER_DST_OPTIMAL`, copies
    /// from `staging`, then transitions to `SHADER_READ_ONLY_OPTIMAL`.
    ///
    /// # Safety
    ///
    /// `cmd` must be in the recording state. All Vulkan handles must be valid.
    unsafe fn record_staged_copy_commands(
        &self,
        device: &Device,
        cmd: vk::CommandBuffer,
        staging: &GpuBuffer,
        size: u32,
    ) {
        // SAFETY: cmd is in recording state. All image and buffer handles are valid for the copy.
        unsafe {
            let color_subresource = vk::ImageSubresourceRange {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                base_mip_level: 0,
                level_count: 1,
                base_array_layer: 0,
                layer_count: 1,
            };

            let barrier_to_dst = vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::UNDEFINED)
                .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.image)
                .subresource_range(color_subresource)
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);

            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier_to_dst),
            );

            let copy_region = vk::BufferImageCopy::default()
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

            device.cmd_copy_buffer_to_image(
                cmd,
                staging.buffer,
                self.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&copy_region),
            );

            let barrier_to_shader = vk::ImageMemoryBarrier::default()
                .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.image)
                .subresource_range(color_subresource)
                .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
                .dst_access_mask(vk::AccessFlags::SHADER_READ);

            device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&barrier_to_shader),
            );
        }
    }

    /// Destroys the Vulkan image view, image, and frees the backing device memory.
    ///
    /// The struct must not be used after calling this method.
    pub fn destroy(&self, device: &Device) {
        // SAFETY: View, image, and memory were created by this device and are no longer in use.
        unsafe {
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}
