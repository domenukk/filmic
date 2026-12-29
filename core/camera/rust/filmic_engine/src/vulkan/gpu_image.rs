use ash::{Device, Instance, vk};

use super::memory::{SINGLE_COLOR_LAYER_RANGE, find_memory_type};

#[derive(Debug)]
pub struct GpuImage2D {
    pub image: vk::Image,
    pub memory: vk::DeviceMemory,
    pub view: vk::ImageView,
    pub width: u32,
    pub height: u32,
    pub format: vk::Format,
}

fn find_device_local_memory_type(
    instance: &Instance,
    p_device: vk::PhysicalDevice,
    memory_type_bits: u32,
) -> Result<u32, String> {
    // SAFETY: The physical device is valid.
    let mem_properties = unsafe { instance.get_physical_device_memory_properties(p_device) };
    find_memory_type(
        memory_type_bits,
        vk::MemoryPropertyFlags::DEVICE_LOCAL,
        &mem_properties,
    )
    .ok_or_else(|| "Failed to find suitable GPU memory type".to_string())
}

impl GpuImage2D {
    /// Creates a new GPU-backed 2D image with the given dimensions and format.
    ///
    /// # Errors
    ///
    /// Returns an error string if Vulkan image creation, memory allocation,
    /// memory binding, or image view creation fails.
    pub fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        width: u32,
        height: u32,
        format: vk::Format,
        usage: vk::ImageUsageFlags,
    ) -> Result<Self, String> {
        let image_info = vk::ImageCreateInfo::default()
            .image_type(vk::ImageType::TYPE_2D)
            .format(format)
            .extent(vk::Extent3D {
                width,
                height,
                depth: 1,
            })
            .mip_levels(1)
            .array_layers(1)
            .samples(vk::SampleCountFlags::TYPE_1)
            .tiling(vk::ImageTiling::OPTIMAL)
            .usage(usage | vk::ImageUsageFlags::TRANSFER_SRC | vk::ImageUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE)
            .initial_layout(vk::ImageLayout::UNDEFINED);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let image = unsafe { device.create_image(&image_info, None) }
            .map_err(|e| format!("Failed to create Vulkan 2D Image: {e:?}"))?;

        // SAFETY: The image was just created and is valid.
        let mem_requirements = unsafe { device.get_image_memory_requirements(image) };
        let memory_type_index = match find_device_local_memory_type(
            instance,
            p_device,
            mem_requirements.memory_type_bits,
        ) {
            Ok(index) => index,
            Err(err) => {
                // SAFETY: `image` was created on `device` above and is not bound or in use.
                unsafe { device.destroy_image(image, None) };
                return Err(err);
            }
        };

        let alloc_info = vk::MemoryAllocateInfo::default()
            .allocation_size(mem_requirements.size)
            .memory_type_index(memory_type_index);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let memory = match unsafe { device.allocate_memory(&alloc_info, None) } {
            Ok(mem) => mem,
            Err(e) => {
                // SAFETY: `image` was created on `device` above and is not yet bound or in use.
                unsafe { device.destroy_image(image, None) };
                return Err(format!("Failed to allocate GPU memory for 2D image: {e:?}"));
            }
        };

        // SAFETY: The image and memory were just created and are valid.
        if let Err(e) = unsafe { device.bind_image_memory(image, memory, 0) } {
            // SAFETY: `memory` and `image` were allocated on `device` above and are not in use.
            unsafe {
                device.free_memory(memory, None);
                device.destroy_image(image, None);
            }
            return Err(format!("Failed to bind 2D image memory: {e:?}"));
        }

        let view_info = vk::ImageViewCreateInfo::default()
            .image(image)
            .view_type(vk::ImageViewType::TYPE_2D)
            .format(format)
            .subresource_range(SINGLE_COLOR_LAYER_RANGE);

        // SAFETY: The parameters are valid and we handle the error returned by Vulkan.
        let view = match unsafe { device.create_image_view(&view_info, None) } {
            Ok(v) => v,
            Err(e) => {
                // SAFETY: `image` and `memory` were created on `device` above and are not in use.
                unsafe {
                    device.destroy_image(image, None);
                    device.free_memory(memory, None);
                }
                return Err(format!("Failed to create Vulkan 2D Image View: {e:?}"));
            }
        };

        Ok(Self {
            image,
            memory,
            view,
            width,
            height,
            format,
        })
    }

    /// Destroys the Vulkan image view, image, and frees the backing device memory.
    ///
    /// The struct must not be used after calling this method.
    pub fn destroy(&self, device: &Device) {
        // SAFETY: `self.view`, `self.image`, and `self.memory` were allocated from `device` and are no longer in use.
        unsafe {
            device.destroy_image_view(self.view, None);
            device.destroy_image(self.image, None);
            device.free_memory(self.memory, None);
        }
    }
}
