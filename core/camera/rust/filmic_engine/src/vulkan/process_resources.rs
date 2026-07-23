use ash::{Device, Instance, vk};

use crate::vulkan::{gpu_image::GpuImage2D, memory::GpuBuffer};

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

/// Computes `width * height * 16` (RGBA f16 = 8 bytes/pixel × 2 for alignment)
/// with overflow checking.
fn pixel_buffer_size(width: u32, height: u32) -> Result<u64, String> {
    u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|n| n.checked_mul(16))
        .ok_or_else(|| "Buffer size overflow".to_string())
}

/// Creates a [`GpuImage2D`] using [`INTERMEDIATE_IMAGE_FORMAT`] with the given
/// usage flags.
fn new_intermediate_image(
    instance: &Instance,
    p_device: vk::PhysicalDevice,
    device: &Device,
    width: u32,
    height: u32,
    usage: vk::ImageUsageFlags,
) -> Result<GpuImage2D, String> {
    GpuImage2D::new(
        instance,
        p_device,
        device,
        width,
        height,
        INTERMEDIATE_IMAGE_FORMAT,
        usage,
    )
    .map_err(|e| e.clone())
}

/// Common usage flags for intermediate images that are sampled, stored, and
/// transferred.
const INTERMEDIATE_IMAGE_USAGE: vk::ImageUsageFlags = vk::ImageUsageFlags::from_raw(
    vk::ImageUsageFlags::STORAGE.as_raw()
        | vk::ImageUsageFlags::SAMPLED.as_raw()
        | vk::ImageUsageFlags::TRANSFER_DST.as_raw()
        | vk::ImageUsageFlags::TRANSFER_SRC.as_raw(),
);

impl ProcessResources {
    /// Allocates all per-frame GPU resources for a processing pass.
    ///
    /// # Errors
    ///
    /// Returns an error if any GPU buffer or image allocation fails.
    pub(super) fn new(
        instance: &Instance,
        p_device: vk::PhysicalDevice,
        device: &Device,
        raw_floats_len: u64,
        width: u32,
        height: u32,
    ) -> Result<Self, String> {
        let raw_byte_len = raw_floats_len
            .checked_mul(4)
            .ok_or_else(|| "Buffer size overflow".to_string())?;
        let pixel_buf_size = pixel_buffer_size(width, height)?;

        let input_bayer_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            raw_byte_len,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let intermediate_rgb_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            pixel_buf_size,
            vk::BufferUsageFlags::STORAGE_BUFFER | vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let intermediate_rgb_image = new_intermediate_image(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_USAGE,
        )?;
        let blurred_rgb_image = new_intermediate_image(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_USAGE,
        )?;
        let temp_blur_image = new_intermediate_image(
            instance,
            p_device,
            device,
            width,
            height,
            INTERMEDIATE_IMAGE_USAGE,
        )?;
        let output_rgb_image = new_intermediate_image(
            instance,
            p_device,
            device,
            width,
            height,
            vk::ImageUsageFlags::STORAGE
                | vk::ImageUsageFlags::TRANSFER_SRC
                | vk::ImageUsageFlags::TRANSFER_DST,
        )?;

        let output_rgb_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            pixel_buf_size,
            vk::BufferUsageFlags::STORAGE_BUFFER
                | vk::BufferUsageFlags::TRANSFER_SRC
                | vk::BufferUsageFlags::TRANSFER_DST,
        )
        .map_err(|e| e.to_string())?;

        let staging_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            raw_byte_len,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .map_err(|e| e.to_string())?;

        let film_sim_buffer = GpuBuffer::new(
            instance,
            p_device,
            device,
            // size_of is well within u64 range
            #[allow(clippy::cast_possible_truncation)]
            {
                size_of::<crate::vulkan::pipeline::FilmSimUniforms>() as u64
            },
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
        // Ensure the GPU has finished all work before destroying resources,
        // preventing use-after-free on error paths.
        // SAFETY: Device handle is valid. Waiting idle prevents use-after-free of resources.
        unsafe {
            if let Err(e) = self.device.device_wait_idle() {
                log::error!("device_wait_idle failed in ProcessResources drop: {e:?}");
            }
        }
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
