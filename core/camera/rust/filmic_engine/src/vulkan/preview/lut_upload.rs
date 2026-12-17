//! 3D LUT staging upload and active-stock synchronization for [`super::PreviewPipeline`].

use std::sync::Arc;

use ash::vk;

use super::PreviewPipeline;
use crate::{
    presets::{ActiveCustomLut, SHADER_BUFFER_LUT_DIM},
    vulkan::memory::{GpuBuffer, GpuImage3D, SINGLE_COLOR_LAYER_RANGE as COLOR_SUBRESOURCE_RANGE},
};

const LUT_RGBA_CHANNELS: usize = 4;
const MAX_CACHED_PREVIEW_LUTS: usize = 16;

/// Cached uploaded `33^3` 3D LUT retaining `source` (`Arc<Vec<f32>>`) so pointer-based cache keys
/// can never alias a freed allocation and switching between stocks needs zero GPU wait-idle.
pub(super) struct CachedPreviewLut {
    pub(super) source: ActiveCustomLut,
    pub(super) image: GpuImage3D,
}

fn lut_sources_match(lhs: &ActiveCustomLut, rhs: &ActiveCustomLut) -> bool {
    Arc::ptr_eq(&lhs.floats, &rhs.floats)
        && lhs.dimension == rhs.dimension
        && lhs.color_space == rhs.color_space
}

impl PreviewPipeline {
    unsafe fn record_and_submit_lut_copy(
        &self,
        cmd: vk::CommandBuffer,
        staging_buffer: vk::Buffer,
        lut_image: vk::Image,
        dim: u32,
    ) -> Result<(), String> {
        let begin_info = vk::CommandBufferBeginInfo::default()
            .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT);
        let to_dst = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::UNDEFINED)
            .new_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(lut_image)
            .subresource_range(COLOR_SUBRESOURCE_RANGE)
            .src_access_mask(vk::AccessFlags::empty())
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE);
        let copy_region = vk::BufferImageCopy::default()
            .image_subresource(vk::ImageSubresourceLayers {
                aspect_mask: vk::ImageAspectFlags::COLOR,
                mip_level: 0,
                base_array_layer: 0,
                layer_count: 1,
            })
            .image_extent(vk::Extent3D {
                width: dim,
                height: dim,
                depth: dim,
            });
        let to_read = vk::ImageMemoryBarrier::default()
            .old_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL)
            .new_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)
            .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
            .image(lut_image)
            .subresource_range(COLOR_SUBRESOURCE_RANGE)
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ);
        let cmd_buffers = [cmd];
        let submit_info = vk::SubmitInfo::default().command_buffers(&cmd_buffers);
        // SAFETY: Command buffer, staging buffer, 3D image, and queue belong to `self`.
        unsafe {
            self.common
                .device
                .begin_command_buffer(cmd, &begin_info)
                .map_err(|e| format!("Failed beginning LUT upload cmdbuf: {e:?}"))?;
            self.common.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&to_dst),
            );
            self.common.device.cmd_copy_buffer_to_image(
                cmd,
                staging_buffer,
                lut_image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&copy_region),
            );
            self.common.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                std::slice::from_ref(&to_read),
            );
            self.common
                .device
                .end_command_buffer(cmd)
                .map_err(|e| format!("Failed ending LUT upload cmdbuf: {e:?}"))?;
            self.common
                .device
                .queue_submit(
                    self.queue,
                    std::slice::from_ref(&submit_info),
                    vk::Fence::null(),
                )
                .map_err(|e| format!("Failed submitting LUT upload: {e:?}"))?;
            self.common
                .device
                .queue_wait_idle(self.queue)
                .map_err(|e| format!("Failed waiting for LUT upload: {e:?}"))?;
        }
        Ok(())
    }

    fn upload_lut_into_image_33(
        &mut self,
        lut_image: vk::Image,
        floats: &[f32],
    ) -> Result<(), String> {
        let dim = u32::try_from(SHADER_BUFFER_LUT_DIM)
            .map_err(|e| format!("Invalid preview 3D LUT dimension: {e}"))?;
        let expected_floats = SHADER_BUFFER_LUT_DIM
            .saturating_mul(SHADER_BUFFER_LUT_DIM)
            .saturating_mul(SHADER_BUFFER_LUT_DIM)
            .saturating_mul(LUT_RGBA_CHANNELS);
        if floats.len() != expected_floats {
            return Err(format!(
                "Invalid 33^3 preview LUT length {} (expected {expected_floats})",
                floats.len()
            ));
        }
        let byte_len = u64::try_from(size_of_val(floats))
            .map_err(|e| format!("Preview LUT byte length overflowed u64: {e}"))?;
        if self
            .lut_staging_buffer
            .as_ref()
            .is_none_or(|(cap, _)| *cap < byte_len)
        {
            if let Some((_, old_staging)) = self.lut_staging_buffer.take() {
                old_staging.destroy(&self.common.device);
            }
            let created = GpuBuffer::new(
                &self.instance,
                self.pdevice,
                &self.common.device,
                byte_len,
                vk::BufferUsageFlags::TRANSFER_SRC,
            )
            .map_err(|e| format!("Failed allocating preview LUT staging buffer: {e}"))?;
            self.lut_staging_buffer = Some((byte_len, created));
        }
        let staging_buffer = {
            let (_, staging) = self
                .lut_staging_buffer
                .as_ref()
                .ok_or_else(|| "Preview LUT staging buffer missing after init".to_string())?;
            staging
                .write_data(&self.common.device, floats)
                .map_err(|err| format!("Failed writing preview LUT staging buffer: {err}"))?;
            staging.buffer
        };
        let alloc_info = vk::CommandBufferAllocateInfo::default()
            .command_pool(self.command_pool)
            .level(vk::CommandBufferLevel::PRIMARY)
            .command_buffer_count(1);
        // SAFETY: Valid device and command pool owned by `self`.
        let cmd = unsafe {
            self.common
                .device
                .allocate_command_buffers(&alloc_info)
                .map_err(|err| format!("Failed allocating preview LUT upload cmdbuf: {err:?}"))?[0]
        };
        // SAFETY: Command buffer, staging buffer, and `lut_image` belong to `self`.
        let upload_res =
            unsafe { self.record_and_submit_lut_copy(cmd, staging_buffer, lut_image, dim) };
        // SAFETY: Queue wait completed (or submit failed before GPU read); free one-shot cmdbuf.
        unsafe {
            self.common
                .device
                .free_command_buffers(self.command_pool, &[cmd]);
        }
        upload_res
    }

    pub(super) fn active_cached_lut_image(&self) -> Option<&GpuImage3D> {
        let idx = self.active_lut_cache_index?;
        self.lut_image_cache.get(idx).map(|entry| &entry.image)
    }

    /// Synchronizes the active uploaded 3D LUT with the pre-resolved `current` LUT from
    /// [`PreviewPipeline::cached_or_refresh_live_recipe`].
    ///
    /// Callers gate this method on `(recipe_gen, lut_gen)` changes so steady-state 60 FPS preview
    /// frames execute zero locks, zero hashing, and zero Vulkan calls. Cache hits reuse resident
    /// `GpuImage3D` entries without waiting; only unseen LUTs or cache evictions beyond
    /// `MAX_CACHED_PREVIEW_LUTS` perform a spec-valid synchronous Mali-G710 transfer/eviction wait.
    pub(super) fn sync_active_lut(
        &mut self,
        current: Option<ActiveCustomLut>,
    ) -> Result<(), String> {
        let unchanged = match (&current, &self.active_lut_source) {
            (Some(next), Some(previous)) => lut_sources_match(next, previous),
            (None, None) => true,
            _ => false,
        };
        if unchanged {
            return Ok(());
        }
        let Some(lut) = current else {
            self.active_lut_source = None;
            self.active_lut_cache_index = None;
            return Ok(());
        };
        if let Some(hit_idx) = self
            .lut_image_cache
            .iter()
            .position(|entry| lut_sources_match(&entry.source, &lut))
        {
            self.active_lut_source = Some(lut);
            self.active_lut_cache_index = Some(hit_idx);
            return Ok(());
        }
        let dim = u32::try_from(SHADER_BUFFER_LUT_DIM)
            .map_err(|e| format!("Invalid preview 3D LUT dimension: {e}"))?;
        let floats_33 = lut.floats_33();
        let mut target_image = if self.lut_image_cache.len() >= MAX_CACHED_PREVIEW_LUTS {
            // Wait only when recycling an evicted cached LUT slot that an in-flight frame may read.
            // SAFETY: Device handle is valid and owned by `self`.
            unsafe {
                self.common
                    .device
                    .device_wait_idle()
                    .map_err(|e| format!("Failed waiting idle before LUT cache eviction: {e:?}"))?;
            }
            self.cached_slot_fg_descs.fill(None);
            let evicted_img = self
                .lut_image_cache
                .pop_front()
                .map(|evicted| evicted.image)
                .ok_or_else(|| {
                    "Preview LUT cache unexpectedly empty during eviction".to_string()
                })?;
            match self.active_lut_cache_index {
                Some(0) => {
                    self.active_lut_cache_index = None;
                    self.active_lut_source = None;
                }
                Some(idx) => self.active_lut_cache_index = Some(idx - 1),
                None => {}
            }
            evicted_img
        } else {
            GpuImage3D::new(&self.instance, self.pdevice, &self.common.device, dim)
                .map_err(|e| format!("Failed creating preview 3D LUT image: {e}"))?
        };
        if let Err(err) = self.upload_lut_into_image_33(target_image.image, &floats_33) {
            target_image.destroy(&self.common.device);
            return Err(err);
        }
        target_image.layout = vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL;
        self.lut_image_cache.push_back(CachedPreviewLut {
            source: lut.clone(),
            image: target_image,
        });
        self.active_lut_source = Some(lut);
        self.active_lut_cache_index = Some(self.lut_image_cache.len() - 1);
        Ok(())
    }
}
