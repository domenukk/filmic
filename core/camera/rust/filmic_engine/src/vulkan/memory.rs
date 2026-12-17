use std::ptr::NonNull;

use ash::{Device, Instance, vk};

pub(super) const SINGLE_COLOR_LAYER_RANGE: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};

pub(super) fn find_memory_type(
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

fn find_memory_type_index(
    instance: &Instance,
    p_device: vk::PhysicalDevice,
    mem_requirements: vk::MemoryRequirements,
    required_properties: vk::MemoryPropertyFlags,
) -> Result<u32, Box<dyn std::error::Error>> {
    // SAFETY: Physical device handle is valid.
    let mem_properties = unsafe { instance.get_physical_device_memory_properties(p_device) };
    find_memory_type(
        mem_requirements.memory_type_bits,
        required_properties,
        &mem_properties,
    )
    .ok_or_else(|| "Failed to find suitable GPU memory type".into())
}

#[derive(Debug)]
pub struct GpuBuffer {
    pub buffer: vk::Buffer,
    pub memory: vk::DeviceMemory,
    pub size: u64,
    mapped_ptr: Option<NonNull<u8>>,
}

// SAFETY: `buffer` and `memory` are Vulkan non-dispatchable handles, and `mapped_ptr` (when
// present) points to a host-coherent `VkDeviceMemory` region owned exclusively by this `GpuBuffer`
// until `Self::destroy` unmaps and frees it. Host access is externally synchronized by callers.
unsafe impl Send for GpuBuffer {}

// SAFETY: Shared `&GpuBuffer` access never mutates `mapped_ptr` concurrently across threads without
// caller synchronization (matching `vk::Buffer` / `vk::DeviceMemory` ownership rules).
unsafe impl Sync for GpuBuffer {}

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
        Self::allocate_internal(instance, p_device, device, size, usage, false)
    }

    /// Allocates a host-coherent GPU buffer and keeps its backing memory persistently mapped for
    /// zero-syscall per-frame uniform updates until [`Self::destroy`] is called.
    ///
    /// # Errors
    ///
    /// Returns an error if buffer creation, memory allocation, binding, or initial mapping fails.
    pub fn new_persistently_mapped(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        size: u64,
        usage: vk::BufferUsageFlags,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        Self::allocate_internal(instance, p_device, device, size, usage, true)
    }

    fn allocate_internal(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        size: u64,
        usage: vk::BufferUsageFlags,
        persistently_mapped: bool,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let buffer_info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(usage)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);

        // SAFETY: Valid device handle and buffer create info.
        let buffer = unsafe { device.create_buffer(&buffer_info, None) }?;

        // SAFETY: Buffer was just created successfully.
        let mem_requirements = unsafe { device.get_buffer_memory_requirements(buffer) };
        let required_properties =
            vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;

        let memory_type_index =
            match find_memory_type_index(instance, p_device, mem_requirements, required_properties)
            {
                Ok(idx) => idx,
                Err(e) => {
                    // SAFETY: Buffer was created above and must be cleaned up; no memory bound yet.
                    unsafe { device.destroy_buffer(buffer, None) };
                    return Err(e);
                }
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

        let mapped_ptr = if persistently_mapped && size > 0 {
            // SAFETY: `memory` is freshly allocated `HOST_VISIBLE | HOST_COHERENT` memory of at
            // least `size` bytes and not yet mapped; cleaned up on failure.
            let raw_ptr =
                match unsafe { device.map_memory(memory, 0, size, vk::MemoryMapFlags::empty()) } {
                    Ok(ptr) => ptr,
                    Err(e) => {
                        // SAFETY: Buffer and memory were created above and are not in use.
                        unsafe {
                            device.destroy_buffer(buffer, None);
                            device.free_memory(memory, None);
                        }
                        return Err(e.into());
                    }
                };
            let Some(non_null) = NonNull::new(raw_ptr.cast::<u8>()) else {
                // SAFETY: Unmap and release buffer/memory if driver returned a null mapping.
                unsafe {
                    device.unmap_memory(memory);
                    device.destroy_buffer(buffer, None);
                    device.free_memory(memory, None);
                }
                return Err("Vulkan map_memory returned null pointer".into());
            };
            Some(non_null)
        } else {
            None
        };

        Ok(Self {
            buffer,
            memory,
            size,
            mapped_ptr,
        })
    }

    /// Returns `true` when this buffer maintains a persistent host-coherent mapping.
    #[must_use]
    pub const fn is_persistently_mapped(&self) -> bool {
        self.mapped_ptr.is_some()
    }

    /// Copies `data` into the GPU buffer, reusing the persistent host-coherent mapping when
    /// available to eliminate per-frame `vkMapMemory`/`vkUnmapMemory` calls.
    ///
    /// # Errors
    ///
    /// Returns an error if the data exceeds buffer capacity or memory mapping fails.
    pub fn write_data<T: Copy>(
        &self,
        device: &Device,
        data: &[T],
    ) -> Result<(), Box<dyn std::error::Error>> {
        let byte_len = size_of_val(data);
        let data_size = byte_len as u64;
        if data_size > self.size {
            return Err("Input data exceeds capacity of GPU buffer!".into());
        }
        if byte_len == 0 {
            return Ok(());
        }

        if let Some(mapped) = self.mapped_ptr {
            // SAFETY: `mapped` points to at least `self.size >= data_size` host-coherent bytes
            // disjoint from the Rust slice `data`, and frame-fence synchronization ensures the GPU
            // is not concurrently reading this buffer slot.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    data.as_ptr().cast::<u8>(),
                    mapped.as_ptr(),
                    byte_len,
                );
            }
            return Ok(());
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

    /// Safely pulls array structs back from the GPU to system RAM.
    ///
    /// # Errors
    ///
    /// Returns an error if size overflows, data exceeds capacity, or memory mapping fails.
    pub fn read_data<T: Copy + Default>(
        &self,
        device: &Device,
        count: usize,
    ) -> Result<Vec<T>, Box<dyn std::error::Error>> {
        let byte_len = count
            .checked_mul(size_of::<T>())
            .ok_or("Integer overflow calculating read data size")?;
        let data_size = byte_len as u64;
        if data_size > self.size {
            return Err("Read request exceeds GPU buffer capacity.".into());
        }
        if count == 0 {
            return Ok(Vec::new());
        }

        let mut output = vec![T::default(); count];

        if let Some(mapped) = self.mapped_ptr {
            // SAFETY: `mapped` holds at least `byte_len` readable host-coherent bytes, and copying
            // raw bytes into `output` (same byte length `count * size_of::<T>()`) is alignment-safe.
            unsafe {
                std::ptr::copy_nonoverlapping(
                    mapped.as_ptr(),
                    output.as_mut_ptr().cast::<u8>(),
                    byte_len,
                );
            }
            return Ok(output);
        }

        // SAFETY: Memory is host-visible, not currently mapped, and read size fits within buffer.
        unsafe {
            let data_ptr =
                device.map_memory(self.memory, 0, data_size, vk::MemoryMapFlags::empty())?;

            let align = align_of::<T>();
            if !(data_ptr as usize).is_multiple_of(align) {
                device.unmap_memory(self.memory);
                return Err("Mapped memory is not properly aligned for type T".into());
            }

            std::ptr::copy_nonoverlapping(data_ptr.cast::<T>(), output.as_mut_ptr(), count);

            device.unmap_memory(self.memory);
        }
        Ok(output)
    }

    /// Unmaps (if persistently mapped), destroys the Vulkan buffer, and frees its device memory.
    ///
    /// The struct must not be used after calling this method.
    pub fn destroy(&self, device: &Device) {
        // SAFETY: Buffer and memory were created by this device and are no longer in use.
        unsafe {
            if self.mapped_ptr.is_some() {
                device.unmap_memory(self.memory);
            }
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
    pub layout: vk::ImageLayout,
}

impl GpuImage3D {
    /// Creates an optimally-tiled 3D GPU image and transitions it to `SHADER_READ_ONLY_OPTIMAL`.
    ///
    /// # Errors
    ///
    /// Returns an error if Vulkan image/memory/view creation or layout transition fails.
    pub fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        size: u32,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let (image, mem_requirements) = Self::create_raw_image(device, size)?;

        let memory_type_index = match find_memory_type_index(
            instance,
            p_device,
            mem_requirements,
            vk::MemoryPropertyFlags::DEVICE_LOCAL,
        )
        .or_else(|_| {
            find_memory_type_index(
                instance,
                p_device,
                mem_requirements,
                vk::MemoryPropertyFlags::empty(),
            )
        }) {
            Ok(idx) => idx,
            Err(e) => {
                // SAFETY: Image was created above and has no memory bound yet.
                unsafe { device.destroy_image(image, None) };
                return Err(e);
            }
        };

        let memory = Self::allocate_and_bind_memory(
            device,
            image,
            mem_requirements.size,
            memory_type_index,
        )?;
        let view = Self::create_image_view_3d(device, image, memory)?;
        let mut gpu_image = Self {
            image,
            memory,
            view,
            layout: vk::ImageLayout::UNDEFINED,
        };
        if let Err(e) = Self::transition_new_image(instance, p_device, device, &mut gpu_image) {
            gpu_image.destroy(device);
            return Err(e);
        }

        Ok(gpu_image)
    }

    fn create_raw_image(
        device: &Device,
        size: u32,
    ) -> Result<(vk::Image, vk::MemoryRequirements), Box<dyn std::error::Error>> {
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
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        // SAFETY: Valid device handle and image create info.
        let image = unsafe { device.create_image(&image_info, None) }?;
        // SAFETY: Image was just created successfully.
        let mem_requirements = unsafe { device.get_image_memory_requirements(image) };
        Ok((image, mem_requirements))
    }

    fn transition_new_image(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        gpu_image: &mut Self,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let queue_family_index =
            crate::vulkan::engine::find_compute_queue_family(instance, p_device)?;
        let pool_info = vk::CommandPoolCreateInfo::default()
            .queue_family_index(queue_family_index)
            .flags(vk::CommandPoolCreateFlags::TRANSIENT);
        // SAFETY: Valid device handle and dynamically queried compute queue family index.
        let pool = unsafe { device.create_command_pool(&pool_info, None) }?;
        // SAFETY: `queue_family_index` was dynamically verified on `p_device`.
        let queue = unsafe { device.get_device_queue(queue_family_index, 0) };
        let result = gpu_image.transition_to_shader_read_only(device, pool, queue);
        // SAFETY: `transition_to_shader_read_only` waits for `queue` idle before returning.
        unsafe { device.destroy_command_pool(pool, None) };
        result
    }

    /// Transitions `self.image` to `SHADER_READ_ONLY_OPTIMAL` using the caller-supplied
    /// `command_pool` and `queue`.
    ///
    /// # Errors
    ///
    /// Returns an error if command buffer allocation, recording, or queue submission fails.
    pub fn transition_to_shader_read_only(
        &mut self,
        device: &Device,
        command_pool: vk::CommandPool,
        queue: vk::Queue,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        // SAFETY: `command_pool` is a valid pool on `device`.
        let cmd = unsafe { device.allocate_command_buffers(&alloc_info) }?[0];
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let begin_info = vk::CommandBufferBeginInfo::default()
                .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
            // SAFETY: Command buffer is newly allocated and not yet recording.
            unsafe { device.begin_command_buffer(cmd, &begin_info) }?;
            let barrier = vk::ImageMemoryBarrier::default()
                .old_layout(self.layout)
                .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
                .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
                .image(self.image)
                .subresource_range(SINGLE_COLOR_LAYER_RANGE)
                .src_access_mask(vk::AccessFlags::empty())
                .dst_access_mask(vk::AccessFlags::SHADER_READ);
            // SAFETY: Command buffer is recording and image handle is valid.
            unsafe {
                device.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::COMPUTE_SHADER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &[],
                    std::slice::from_ref(&barrier),
                );
                device.end_command_buffer(cmd)?;
            }
            let cmd_buffers = [cmd];
            let submit_info = vk::SubmitInfo::default().command_buffers(&cmd_buffers);
            // SAFETY: `queue` and `cmd` belong to `device`.
            unsafe {
                device.queue_submit(
                    queue,
                    std::slice::from_ref(&submit_info),
                    vk::Fence::null(),
                )?;
                device.queue_wait_idle(queue)?;
            }
            self.layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
            Ok(())
        })();
        // SAFETY: Queue is idle above; `cmd` was allocated from `command_pool`.
        unsafe { device.free_command_buffers(command_pool, &[cmd]) };
        result
    }

    fn allocate_and_bind_memory(
        device: &Device,
        image: vk::Image,
        allocation_size: vk::DeviceSize,
        memory_type_index: u32,
    ) -> Result<vk::DeviceMemory, Box<dyn std::error::Error>> {
        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(allocation_size)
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

        Ok(memory)
    }

    fn create_image_view_3d(
        device: &Device,
        image: vk::Image,
        memory: vk::DeviceMemory,
    ) -> Result<vk::ImageView, Box<dyn std::error::Error>> {
        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_3D)
            .format(vk::Format::R32G32B32A32_SFLOAT)
            .subresource_range(SINGLE_COLOR_LAYER_RANGE);

        // SAFETY: Valid device, image handle, and view create info.
        match unsafe { device.create_image_view(&view_info, None) } {
            Ok(v) => Ok(v),
            Err(e) => {
                // SAFETY: Cleaning up image and memory on view creation failure.
                unsafe {
                    device.destroy_image(image, None);
                    device.free_memory(memory, None);
                }
                Err(e.into())
            }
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
