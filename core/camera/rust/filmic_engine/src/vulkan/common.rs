use ash::{Device, vk};

use crate::vulkan::memory::GpuImage3D;

pub struct VulkanCommon {
    pub device: Device,
    pub descriptor_pool: vk::DescriptorPool,
    pub dummy_lut: GpuImage3D,
    pub lut_sampler: vk::Sampler,
}

impl std::fmt::Debug for VulkanCommon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VulkanCommon")
            .field("descriptor_pool", &self.descriptor_pool)
            .field("dummy_lut", &self.dummy_lut)
            .field("lut_sampler", &self.lut_sampler)
            .finish()
    }
}

impl VulkanCommon {
    pub fn new(
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
        device: &Device,
    ) -> Result<Self, String> {
        // Create a descriptor pool that is large enough for both pipelines
        let pool_sizes = [
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::STORAGE_BUFFER)
                .descriptor_count(20)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(10)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::SAMPLED_IMAGE)
                .descriptor_count(10)
                .build(),
            vk::DescriptorPoolSize::builder()
                .ty(vk::DescriptorType::SAMPLER)
                .descriptor_count(10)
                .build(),
        ];
        let pool_info = vk::DescriptorPoolCreateInfo::builder()
            .pool_sizes(&pool_sizes)
            .max_sets(10)
            .flags(vk::DescriptorPoolCreateFlags::FREE_DESCRIPTOR_SET);

        let descriptor_pool = unsafe {
            device
                .create_descriptor_pool(&pool_info, None)
                .map_err(|e| format!("Failed to create descriptor pool: {:?}", e))?
        };

        let dummy_lut = GpuImage3D::new(instance, pdevice, device, 1)
            .map_err(|e| format!("Failed to create dummy LUT: {}", e))?;

        let sampler_info = vk::SamplerCreateInfo::builder()
            .mag_filter(vk::Filter::LINEAR)
            .min_filter(vk::Filter::LINEAR)
            .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
            .anisotropy_enable(false)
            .mipmap_mode(vk::SamplerMipmapMode::LINEAR);

        let lut_sampler = unsafe {
            device
                .create_sampler(&sampler_info, None)
                .map_err(|e| format!("Failed to create LUT sampler: {:?}", e))?
        };

        Ok(Self {
            device: device.clone(),
            descriptor_pool,
            dummy_lut,
            lut_sampler,
        })
    }

    pub fn destroy(&self) {
        unsafe {
            self.device.destroy_sampler(self.lut_sampler, None);
            self.dummy_lut.destroy(&self.device);
            self.device
                .destroy_descriptor_pool(self.descriptor_pool, None);
        }
    }
}
