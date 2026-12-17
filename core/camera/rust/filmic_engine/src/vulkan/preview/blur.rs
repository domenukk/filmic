//! Instance-owned, per-frame-in-flight double-buffered separable Gaussian blur resources for live
//! Vulkan swapchain preview (dispatched at half resolution via hardware linear blit when supported).

use ash::vk;

use super::{MAX_FRAMES_IN_FLIGHT, PreviewPipeline};
use crate::{
    gpu_compute_kernels::BlurPushConstants,
    shaders::{compile_wgsl_to_spirv, shader_bindings},
    vulkan::gpu_image::GpuImage2D,
};

/// Downsample factor for live-preview halation/bloom/diffusion separable Gaussian blur (`2×` per
/// axis = `4×` fewer compute invocations and `4×` less `RGBA16F` bandwidth).
const PREVIEW_BLUR_DOWNSAMPLE_DIVISOR: u32 = 2;
const MIN_BLUR_DIM: u32 = 1;
const BLUR_SETS_PER_FRAME: usize = 2;
const TOTAL_BLUR_SETS: usize = MAX_FRAMES_IN_FLIGHT * BLUR_SETS_PER_FRAME;
const BLUR_INPUT_BINDING: u32 = 0;
const BLUR_OUTPUT_BINDING: u32 = 1;
const FALLBACK_BLUR_PC_BYTES: u32 = 32;

/// Computes bounded half-resolution `(blur_width, blur_height)` for a preview frame.
#[must_use]
pub(super) const fn half_res_blur_dims(width: u32, height: u32) -> (u32, u32) {
    let half_w = width.div_ceil(PREVIEW_BLUR_DOWNSAMPLE_DIVISOR);
    let half_h = height.div_ceil(PREVIEW_BLUR_DOWNSAMPLE_DIVISOR);
    let bw = if half_w < MIN_BLUR_DIM {
        MIN_BLUR_DIM
    } else {
        half_w
    };
    let bh = if half_h < MIN_BLUR_DIM {
        MIN_BLUR_DIM
    } else {
        half_h
    };
    (bw, bh)
}

/// Per-frame-in-flight intermediate `RGBA16F` images for separable preview blur.
pub(super) struct BlurFrameImages {
    pub(super) downsample: Option<GpuImage2D>,
    pub(super) temp: GpuImage2D,
    pub(super) blurred: GpuImage2D,
}

impl BlurFrameImages {
    fn create(
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
        device: &ash::Device,
        width: u32,
        height: u32,
        with_downsample: bool,
    ) -> Result<Self, String> {
        let fmt = vk::Format::R16G16B16A16_SFLOAT;
        let storage_sampled = vk::ImageUsageFlags::STORAGE | vk::ImageUsageFlags::SAMPLED;
        let downsample = if with_downsample {
            Some(GpuImage2D::new(
                instance,
                pdevice,
                device,
                width,
                height,
                fmt,
                vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_DST,
            )?)
        } else {
            None
        };
        let temp = match GpuImage2D::new(
            instance,
            pdevice,
            device,
            width,
            height,
            fmt,
            storage_sampled,
        ) {
            Ok(img) => img,
            Err(err) => {
                if let Some(ds) = downsample {
                    ds.destroy(device);
                }
                return Err(err);
            }
        };
        let blurred = match GpuImage2D::new(
            instance,
            pdevice,
            device,
            width,
            height,
            fmt,
            storage_sampled,
        ) {
            Ok(img) => img,
            Err(err) => {
                temp.destroy(device);
                if let Some(ds) = downsample {
                    ds.destroy(device);
                }
                return Err(err);
            }
        };
        Ok(Self {
            downsample,
            temp,
            blurred,
        })
    }

    fn destroy(self, device: &ash::Device) {
        if let Some(ds) = self.downsample {
            ds.destroy(device);
        }
        self.temp.destroy(device);
        self.blurred.destroy(device);
    }
}

/// Instance-owned Vulkan compute pipeline, descriptor sets, and double-buffered `RGBA16F` images
/// for live-preview blur. Explicitly destroyed in [`PreviewPipeline::drop`] before `vkDestroyDevice`.
pub(super) struct PreviewBlurResources {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) uses_half_res_blit: bool,
    pub(super) frames: [BlurFrameImages; MAX_FRAMES_IN_FLIGHT],
    pub(super) descriptor_set_layout: vk::DescriptorSetLayout,
    pub(super) pipeline_layout: vk::PipelineLayout,
    pub(super) pipeline: vk::Pipeline,
    pub(super) h_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    pub(super) v_sets: [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
}

pub(super) fn desc_img(layout: vk::ImageLayout, view: vk::ImageView) -> vk::DescriptorImageInfo {
    vk::DescriptorImageInfo::default()
        .image_layout(layout)
        .image_view(view)
}

pub(super) fn write_img_desc(
    dst_set: vk::DescriptorSet,
    binding: u32,
    ty: vk::DescriptorType,
    info: &[vk::DescriptorImageInfo],
) -> vk::WriteDescriptorSet<'_> {
    vk::WriteDescriptorSet::default()
        .dst_set(dst_set)
        .dst_binding(binding)
        .descriptor_type(ty)
        .image_info(info)
}

fn cs_binding(binding: u32, ty: vk::DescriptorType) -> vk::DescriptorSetLayoutBinding<'static> {
    vk::DescriptorSetLayoutBinding::default()
        .binding(binding)
        .descriptor_type(ty)
        .descriptor_count(1)
        .stage_flags(vk::ShaderStageFlags::COMPUTE)
}

unsafe fn compile_blur_pipeline_and_layouts(
    device: &ash::Device,
    pipeline_cache: vk::PipelineCache,
) -> Result<(vk::DescriptorSetLayout, vk::PipelineLayout, vk::Pipeline), String> {
    let bindings = [
        cs_binding(BLUR_INPUT_BINDING, vk::DescriptorType::SAMPLED_IMAGE),
        cs_binding(BLUR_OUTPUT_BINDING, vk::DescriptorType::STORAGE_IMAGE),
    ];
    // SAFETY: Valid device handle and descriptor/pipeline creation structs; partial resources are
    // destroyed cleanly on any early failure.
    unsafe {
        let dsl = device
            .create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )
            .map_err(|e| format!("Failed to create preview blur DSL: {e:?}"))?;
        let pc_range = vk::PushConstantRange::default()
            .stage_flags(vk::ShaderStageFlags::COMPUTE)
            .offset(0)
            .size(u32::try_from(size_of::<BlurPushConstants>()).unwrap_or(FALLBACK_BLUR_PC_BYTES));
        let layout = match device.create_pipeline_layout(
            &vk::PipelineLayoutCreateInfo::default()
                .set_layouts(std::slice::from_ref(&dsl))
                .push_constant_ranges(std::slice::from_ref(&pc_range)),
            None,
        ) {
            Ok(layout) => layout,
            Err(e) => {
                device.destroy_descriptor_set_layout(dsl, None);
                return Err(format!("Failed to create preview blur layout: {e:?}"));
            }
        };
        let blur_wgsl = match shader_bindings::blur::expand_source() {
            Ok(src) => src,
            Err(e) => {
                device.destroy_pipeline_layout(layout, None);
                device.destroy_descriptor_set_layout(dsl, None);
                return Err(format!("Failed to expand preview blur WGSL: {e}"));
            }
        };
        let spirv = match compile_wgsl_to_spirv(&blur_wgsl) {
            Ok(code) => code,
            Err(e) => {
                device.destroy_pipeline_layout(layout, None);
                device.destroy_descriptor_set_layout(dsl, None);
                return Err(format!("Failed to compile preview blur WGSL: {e}"));
            }
        };
        let shader_mod = match device
            .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&spirv), None)
        {
            Ok(module) => module,
            Err(e) => {
                device.destroy_pipeline_layout(layout, None);
                device.destroy_descriptor_set_layout(dsl, None);
                return Err(format!(
                    "Failed to create preview blur shader module: {e:?}"
                ));
            }
        };
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader_mod)
            .name(c"main");
        let pipe_res = device.create_compute_pipelines(
            pipeline_cache,
            &[vk::ComputePipelineCreateInfo::default()
                .stage(stage)
                .layout(layout)],
            None,
        );
        device.destroy_shader_module(shader_mod, None);
        match pipe_res {
            Ok(pipes) => Ok((dsl, layout, pipes[0])),
            Err((_, e)) => {
                device.destroy_pipeline_layout(layout, None);
                device.destroy_descriptor_set_layout(dsl, None);
                Err(format!("Failed to create preview blur pipeline: {e:?}"))
            }
        }
    }
}

unsafe fn write_blur_frame_descriptor_sets(
    device: &ash::Device,
    frames: &[BlurFrameImages; MAX_FRAMES_IN_FLIGHT],
    h_sets: &[vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
    v_sets: &[vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
) {
    // SAFETY: Caller guarantees `h_sets`, `v_sets`, and `frames` image views belong to `device`.
    unsafe {
        for slot in 0..MAX_FRAMES_IN_FLIGHT {
            let temp_read = [desc_img(
                vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                frames[slot].temp.view,
            )];
            let blur_write = [desc_img(
                vk::ImageLayout::GENERAL,
                frames[slot].blurred.view,
            )];
            device.update_descriptor_sets(
                &[
                    write_img_desc(
                        v_sets[slot],
                        BLUR_INPUT_BINDING,
                        vk::DescriptorType::SAMPLED_IMAGE,
                        &temp_read,
                    ),
                    write_img_desc(
                        v_sets[slot],
                        BLUR_OUTPUT_BINDING,
                        vk::DescriptorType::STORAGE_IMAGE,
                        &blur_write,
                    ),
                ],
                &[],
            );
            if let Some(ref ds) = frames[slot].downsample {
                let ds_read = [desc_img(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL, ds.view)];
                let temp_write = [desc_img(vk::ImageLayout::GENERAL, frames[slot].temp.view)];
                device.update_descriptor_sets(
                    &[
                        write_img_desc(
                            h_sets[slot],
                            BLUR_INPUT_BINDING,
                            vk::DescriptorType::SAMPLED_IMAGE,
                            &ds_read,
                        ),
                        write_img_desc(
                            h_sets[slot],
                            BLUR_OUTPUT_BINDING,
                            vk::DescriptorType::STORAGE_IMAGE,
                            &temp_write,
                        ),
                    ],
                    &[],
                );
            }
        }
    }
}

impl PreviewBlurResources {
    pub(super) unsafe fn create(
        instance: &ash::Instance,
        pdevice: vk::PhysicalDevice,
        common: &crate::vulkan::common::VulkanCommon,
        width: u32,
        height: u32,
        uses_half_res_blit: bool,
    ) -> Result<Self, String> {
        let device = &common.device;
        let first_slot =
            BlurFrameImages::create(instance, pdevice, device, width, height, uses_half_res_blit)?;
        let second_slot = match BlurFrameImages::create(
            instance,
            pdevice,
            device,
            width,
            height,
            uses_half_res_blit,
        ) {
            Ok(img) => img,
            Err(err) => {
                first_slot.destroy(device);
                return Err(err);
            }
        };
        let frames = [first_slot, second_slot];
        // SAFETY: Valid device and descriptor pool/set creation structs; all created handles are
        // cleaned up if descriptor allocation fails.
        unsafe {
            let (dsl, pipe_layout, pipeline) =
                match compile_blur_pipeline_and_layouts(device, common.pipeline_cache.handle) {
                    Ok(triple) => triple,
                    Err(err) => {
                        for f in frames {
                            f.destroy(device);
                        }
                        return Err(err);
                    }
                };
            let alloc_layouts = [dsl; TOTAL_BLUR_SETS];
            let allocated = match device.allocate_descriptor_sets(
                &vk::DescriptorSetAllocateInfo::default()
                    .descriptor_pool(common.descriptor_pool)
                    .set_layouts(&alloc_layouts),
            ) {
                Ok(sets) => sets,
                Err(e) => {
                    device.destroy_pipeline(pipeline, None);
                    device.destroy_pipeline_layout(pipe_layout, None);
                    device.destroy_descriptor_set_layout(dsl, None);
                    for f in frames {
                        f.destroy(device);
                    }
                    return Err(format!("Failed to allocate preview blur sets: {e:?}"));
                }
            };
            let h_sets = [allocated[0], allocated[1]];
            let v_sets = [allocated[2], allocated[3]];
            write_blur_frame_descriptor_sets(device, &frames, &h_sets, &v_sets);
            common.flush_pipeline_cache();
            Ok(Self {
                width,
                height,
                uses_half_res_blit,
                frames,
                descriptor_set_layout: dsl,
                pipeline_layout: pipe_layout,
                pipeline,
                h_sets,
                v_sets,
            })
        }
    }

    /// Destroys descriptor sets, compute pipeline, layouts, and all double-buffered `RGBA16F`
    /// blur images before the owning `descriptor_pool` and `VkDevice` are destroyed.
    ///
    /// # Safety
    /// Caller must have waited for `device` idle and `pool` must still be valid.
    pub(super) unsafe fn destroy(self, device: &ash::Device, pool: vk::DescriptorPool) {
        // SAFETY: Caller guarantees `device` is idle and `pool` is valid on `device`.
        unsafe {
            let sets = [
                self.h_sets[0],
                self.h_sets[1],
                self.v_sets[0],
                self.v_sets[1],
            ];
            if let Err(e) = device.free_descriptor_sets(pool, &sets) {
                PreviewPipeline::android_log_warn(&format!("Vulkan: free blur sets: {e:?}"));
            }
            device.destroy_pipeline(self.pipeline, None);
            device.destroy_pipeline_layout(self.pipeline_layout, None);
            device.destroy_descriptor_set_layout(self.descriptor_set_layout, None);
            for frame in self.frames {
                frame.destroy(device);
            }
        }
    }
}
