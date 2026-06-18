use ash::{Device, Instance, vk};

use crate::vulkan::{
    gpu_image::GpuImage2D,
    memory::GpuBuffer,
};

// R16G16B16A16_SFLOAT provides sufficient precision for HDR intermediates
// (16-bit float range: ±65504, 10-bit mantissa) while halving memory bandwidth.
// This is the standard format for mobile GPU compute pipelines.
const INTERMEDIATE_IMAGE_FORMAT: vk::Format = vk::Format::R16G16B16A16_SFLOAT;

pub(super) struct ProcessResources {
    device: Device,
    pub(super) input_bayer_buffer: GpuBuffer,
    pub(super) intermediate_rgb_buffer: GpuBuffer,
    pub(super) intermediate_rgb_image: GpuImage2D,
    pub(super) blurred_rgb_image: GpuImage2D,
    pub(super) temp_blur_image: GpuImage2D,
    pub(super) output_rgb_image: GpuImage2D,
    pub(super) output_rgb_buffer: GpuBuffer,
    pub(super) staging_buffer: GpuBuffer,
    pub(super) film_sim_buffer: GpuBuffer,
}

impl ProcessResources {
    pub(super) fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        raw_floats_len: u64,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let input_bayer_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            raw_floats_len
                .checked_mul(4)
                .ok_or_else(|| "Buffer size overflow".to_string())?,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let intermediate_size = (width as u64)
            .checked_mul(height as u64)
            .and_then(|n| n.checked_mul(16))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        let intermediate_rgb_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            intermediate_size,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let intermediate_rgb_image = GpuImage2D::new(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let blurred_rgb_image = GpuImage2D::new(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let temp_blur_image = GpuImage2D::new(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::SAMPLED
                | vk::ImageUsageFlags::TRANSFER_DST
                | vk::ImageUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let output_rgb_image = GpuImage2D::new(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_FORMAT,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let output_size = (width as u64)
            .checked_mul(height as u64)
            .and_then(|n| n.checked_mul(16))
            .ok_or_else(|| "Buffer size overflow".to_string())?;

        let output_rgb_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            output_size,
            vk::BufferUsageFlags::STORAGE_BUFFER
                | vk::BufferUsageFlags::TRANSFER_SRC
                | vk::BufferUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let staging_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            raw_floats_len
                .checked_mul(4)
                .ok_or_else(|| "Buffer size overflow".to_string())?,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let film_sim_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            std::mem::size_of::<crate::vulkan::pipeline::FilmSimUniforms>() as u64,
            vk::BufferUsageFlags::UNIFORM_BUFFER,
        )
        .map_err(|e| e.to_string())?;

        Ok(Self {
            device: device.clone(),
            input_bayer_buffer,
            intermediate_rgb_buffer,
            intermediate_rgb_image,
            blurred_rgb_image,
            temp_blur_image,
            output_rgb_image,
            output_rgb_buffer,
            staging_buffer,
            film_sim_buffer,
        })
    }
}

impl Drop for ProcessResources {
    fn drop(&mut self) {
        self.input_bayer_buffer.destroy(&self.device);
        self.intermediate_rgb_buffer.destroy(&self.device);
        self.intermediate_rgb_image.destroy(&self.device);
        self.blurred_rgb_image.destroy(&self.device);
        self.temp_blur_image.destroy(&self.device);
        self.output_rgb_image.destroy(&self.device);
        self.output_rgb_buffer.destroy(&self.device);
        self.staging_buffer.destroy(&self.device);
        self.film_sim_buffer.destroy(&self.device);
    }
}
