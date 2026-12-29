//! YCbCr/film-grade compute pipeline reconstruction, persistent per-slot `VkDescriptorSet`
//! allocation/cleanup, and bounded LRU `AHardwareBuffer` Vulkan import for
//! [`super::PreviewPipeline`].

use ash::{Device, vk};

use super::{
    MAX_FRAMES_IN_FLIGHT, PreviewPipeline,
    ahb_cache::{AhbImportKey, CachedAhbHandles},
    guards::AhbResourceGuard,
};
use crate::vulkan::memory::SINGLE_COLOR_LAYER_RANGE as COLOR_SUBRESOURCE_RANGE;

pub(super) struct AhbProperties {
    pub(super) memory_type_bits: u32,
    pub(super) allocation_size: u64,
    pub(super) external_format: u64,
    pub(super) format: vk::Format,
    pub(super) supports_blit_src: bool,
}

const fn is_single_plane_rgb_vk_format(format: vk::Format) -> bool {
    matches!(
        format,
        vk::Format::R8G8B8A8_UNORM
            | vk::Format::R8G8B8A8_SRGB
            | vk::Format::B8G8R8A8_UNORM
            | vk::Format::B8G8R8A8_SRGB
            | vk::Format::R8G8B8_UNORM
            | vk::Format::R5G6B5_UNORM_PACK16
            | vk::Format::A2B10G10R10_UNORM_PACK32
            | vk::Format::A2R10G10B10_UNORM_PACK32
            | vk::Format::R16G16B16A16_SFLOAT
    )
}

impl PreviewPipeline {
    pub(super) fn android_log_warn(msg: &str) {
        crate::vulkan::android_log::write_android_log(
            ndk_sys::android_LogPriority::ANDROID_LOG_WARN,
            msg,
        );
    }

    pub(super) unsafe fn allocate_persistent_descriptor_sets(
        device: &Device,
        pool: vk::DescriptorPool,
        layout: vk::DescriptorSetLayout,
        label: &str,
    ) -> Result<[vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT], String> {
        let layouts = [layout; MAX_FRAMES_IN_FLIGHT];
        let alloc_info = vk::DescriptorSetAllocateInfo::default()
            .descriptor_pool(pool)
            .set_layouts(&layouts);
        // SAFETY: Descriptor pool and layout handles are valid and live.
        let sets = unsafe {
            device.allocate_descriptor_sets(&alloc_info).map_err(|e| {
                format!("Failed to allocate persistent {label} descriptor sets: {e:?}")
            })?
        };
        sets.try_into()
            .map_err(|_| format!("Expected {MAX_FRAMES_IN_FLIGHT} persistent {label} sets"))
    }

    pub(super) unsafe fn free_persistent_descriptor_sets(
        device: &Device,
        pool: vk::DescriptorPool,
        sets: &mut [vk::DescriptorSet; MAX_FRAMES_IN_FLIGHT],
        label: &str,
    ) {
        let mut non_null = [vk::DescriptorSet::null(); MAX_FRAMES_IN_FLIGHT];
        let mut count = 0_usize;
        for set in sets.iter_mut() {
            if *set != vk::DescriptorSet::null() {
                non_null[count] = *set;
                *set = vk::DescriptorSet::null();
                count += 1;
            }
        }
        if count > 0 {
            // SAFETY: Caller waited for device idle so none of these sets are referenced in flight.
            unsafe {
                if let Err(e) = device.free_descriptor_sets(pool, &non_null[..count]) {
                    Self::android_log_error(&format!(
                        "Vulkan: free_descriptor_sets failed for persistent {label} sets: {e:?}"
                    ));
                }
            }
        }
    }

    unsafe fn recreate_ycbcr_conversion_and_sampler(
        &mut self,
        spec: &YcbcrConversionSpec,
    ) -> Result<(), String> {
        let actual_model = if spec.ycbcr_model == vk::SamplerYcbcrModelConversion::RGB_IDENTITY {
            vk::SamplerYcbcrModelConversion::YCBCR_601
        } else {
            spec.ycbcr_model
        };
        let chroma_filter = if spec
            .format_features
            .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_YCBCR_CONVERSION_LINEAR_FILTER)
        {
            vk::Filter::LINEAR
        } else {
            vk::Filter::NEAREST
        };
        let sample_filter = if spec
            .format_features
            .contains(vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR)
        {
            vk::Filter::LINEAR
        } else {
            vk::Filter::NEAREST
        };
        // SAFETY: Valid device handle and Android external format conversion chain.
        unsafe {
            let mut external_format_info =
                vk::ExternalFormatANDROID::default().external_format(spec.external_format);
            let conversion_info = vk::SamplerYcbcrConversionCreateInfo::default()
                .format(vk::Format::UNDEFINED)
                .ycbcr_model(actual_model)
                .ycbcr_range(spec.ycbcr_range)
                .components(spec.components)
                .chroma_filter(chroma_filter)
                .x_chroma_offset(spec.x_chroma_offset)
                .y_chroma_offset(spec.y_chroma_offset)
                .force_explicit_reconstruction(false)
                .push_next(&mut external_format_info);
            self.ycbcr_conversion = self
                .common
                .device
                .create_sampler_ycbcr_conversion(&conversion_info, None)
                .map_err(|e| format!("Failed to create YCbCr conversion: {e:?}"))?;

            let mut conversion_holder =
                vk::SamplerYcbcrConversionInfo::default().conversion(self.ycbcr_conversion);
            let sampler_info = vk::SamplerCreateInfo::default()
                .mag_filter(sample_filter)
                .min_filter(sample_filter)
                .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                .push_next(&mut conversion_holder);
            self.ycbcr_sampler = self
                .common
                .device
                .create_sampler(&sampler_info, None)
                .map_err(|e| format!("Failed to create YCbCr sampler: {e:?}"))?;
        }
        Ok(())
    }

    unsafe fn recreate_ycbcr_compute_pipeline(
        &mut self,
        use_external_ycbcr_sampler: bool,
    ) -> Result<(), String> {
        const SPIRV_WORD_BYTES: usize = 4;
        let _vk_preview_compile_guard =
            crate::workload_priority::VulkanPreviewCompileGuard::enter();
        // SAFETY: Valid device and immutable YCbCr sampler handles (when external YCbCr is active).
        unsafe {
            let ycbcr_immutable_samplers = [self.ycbcr_sampler];
            let ycbcr_bindings = [
                {
                    let mut b = vk::DescriptorSetLayoutBinding::default()
                        .binding(0)
                        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                        .descriptor_count(1)
                        .stage_flags(vk::ShaderStageFlags::COMPUTE);
                    if use_external_ycbcr_sampler {
                        b.p_immutable_samplers = ycbcr_immutable_samplers.as_ptr();
                    }
                    b
                },
                vk::DescriptorSetLayoutBinding::default()
                    .binding(1)
                    .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                    .descriptor_count(1)
                    .stage_flags(vk::ShaderStageFlags::COMPUTE),
            ];
            self.ycbcr_descriptor_set_layout = self
                .common
                .device
                .create_descriptor_set_layout(
                    &vk::DescriptorSetLayoutCreateInfo::default().bindings(&ycbcr_bindings),
                    None,
                )
                .map_err(|e| format!("Failed to create YCbCr descriptor set layout: {e:?}"))?;
            self.ycbcr_descriptor_sets = Self::allocate_persistent_descriptor_sets(
                &self.common.device,
                self.common.descriptor_pool,
                self.ycbcr_descriptor_set_layout,
                "YCbCr",
            )?;

            let ycbcr_push_size = u32::try_from(size_of::<super::YcbcrPushConstants>())
                .map_err(|e| format!("YcbcrPushConstants size overflowed u32: {e}"))?;
            let ycbcr_push_ranges = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::COMPUTE)
                .offset(0)
                .size(ycbcr_push_size)];
            let ycbcr_layouts = [self.ycbcr_descriptor_set_layout];
            self.ycbcr_pipeline_layout = self
                .common
                .device
                .create_pipeline_layout(
                    &vk::PipelineLayoutCreateInfo::default()
                        .set_layouts(&ycbcr_layouts)
                        .push_constant_ranges(&ycbcr_push_ranges),
                    None,
                )
                .map_err(|e| format!("Failed to create YCbCr pipeline layout: {e:?}"))?;

            let ycbcr_spv = include_bytes!(concat!(env!("OUT_DIR"), "/ycbcr_convert.spv"));
            let ycbcr_spv_words: Vec<u32> = ycbcr_spv
                .as_chunks::<SPIRV_WORD_BYTES>()
                .0
                .iter()
                .copied()
                .map(u32::from_le_bytes)
                .collect();
            let ycbcr_shader_module = self
                .common
                .device
                .create_shader_module(
                    &vk::ShaderModuleCreateInfo::default().code(&ycbcr_spv_words),
                    None,
                )
                .map_err(|e| format!("Failed to create YCbCr shader module: {e:?}"))?;

            let ycbcr_stage_info = vk::PipelineShaderStageCreateInfo::default()
                .stage(vk::ShaderStageFlags::COMPUTE)
                .module(ycbcr_shader_module)
                .name(c"main");
            let ycbcr_pipeline_info = vk::ComputePipelineCreateInfo::default()
                .stage(ycbcr_stage_info)
                .layout(self.ycbcr_pipeline_layout);
            let compile_guard = self
                .pipeline_compile_lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let pipe_res = self.common.device.create_compute_pipelines(
                self.common.pipeline_cache.handle,
                &[ycbcr_pipeline_info],
                None,
            );
            drop(compile_guard);
            self.common
                .device
                .destroy_shader_module(ycbcr_shader_module, None);
            self.ycbcr_pipeline =
                pipe_res.map_err(|e| format!("Failed to create YCbCr pipeline: {e:?}"))?[0];
        }
        Ok(())
    }

    fn recreate_film_grade_pipeline(&mut self) -> Result<(), String> {
        let (descriptor_set_layout, pipeline_layout, pipeline) =
            Self::create_preview_pipeline(&self.common.device)?;
        self.descriptor_set_layout = descriptor_set_layout;
        self.pipeline_layout = pipeline_layout;
        self.pipeline = pipeline;
        // SAFETY: `self.descriptor_set_layout` was created above on `self.common.device`.
        self.film_grade_descriptor_sets = unsafe {
            Self::allocate_persistent_descriptor_sets(
                &self.common.device,
                self.common.descriptor_pool,
                self.descriptor_set_layout,
                "film_grade",
            )?
        };
        self.cached_slot_fg_descs.fill(None);
        Ok(())
    }

    fn recreate_pipeline(&mut self, spec: &YcbcrConversionSpec) -> Result<(), String> {
        let external_format = spec.external_format;
        let needs_film_grade_init = self.pipeline_layout == vk::PipelineLayout::null()
            || self.descriptor_set_layout == vk::DescriptorSetLayout::null()
            || self
                .film_grade_descriptor_sets
                .contains(&vk::DescriptorSet::null());
        // SAFETY: Device is waited idle before tearing down old YCbCr/film-grade resources.
        unsafe {
            self.common
                .device
                .device_wait_idle()
                .map_err(|e| format!("Failed to wait for device idle: {e:?}"))?;
            if needs_film_grade_init {
                self.destroy_old_pipeline_resources();
            } else {
                // `film_grade` layouts, persistent sets, and specialized pipelines do not depend on
                // `external_format` / `ycbcr_sampler`; keep them intact across YCbCr setup.
                self.destroy_ycbcr_only_resources();
            }
            let init_res = (|| -> Result<(), String> {
                let use_external_ycbcr = external_format != 0;
                if use_external_ycbcr {
                    self.recreate_ycbcr_conversion_and_sampler(spec)?;
                }
                self.recreate_ycbcr_compute_pipeline(use_external_ycbcr)?;
                if needs_film_grade_init {
                    self.recreate_film_grade_pipeline()?;
                }
                Ok(())
            })();
            if let Err(err) = init_res {
                // Clean up any partial handles so `current_external_format` remains `None` and
                // null handles are never cached or dispatched on subsequent frames.
                self.destroy_old_pipeline_resources();
                return Err(err);
            }
            {
                let _compile_guard = self
                    .pipeline_compile_lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                self.common.flush_pipeline_cache();
            }
            self.current_external_format = Some(external_format);
        }
        Ok(())
    }

    pub(super) unsafe fn query_ahb_properties_and_ensure_pipeline(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
    ) -> Result<AhbProperties, String> {
        if ahb_ptr.is_null() {
            return Err("Vulkan: preview AHardwareBuffer pointer is null".to_string());
        }
        // SAFETY: Caller guarantees `ahb_ptr` is a valid non-null `AHardwareBuffer`.
        unsafe {
            let mut format_props = vk::AndroidHardwareBufferFormatPropertiesANDROID::default();
            let mut ahb_props =
                vk::AndroidHardwareBufferPropertiesANDROID::default().push_next(&mut format_props);
            let fn_ptr = self.ahb_fn.get_android_hardware_buffer_properties_android as *const ();
            if fn_ptr.is_null() {
                return Err(
                    "Vulkan: get_android_hardware_buffer_properties_android is null".to_string(),
                );
            }
            let result = (self.ahb_fn.get_android_hardware_buffer_properties_android)(
                self.common.device.handle(),
                ahb_ptr.cast_const().cast(),
                &raw mut ahb_props,
            );
            if result != vk::Result::SUCCESS {
                return Err(format!(
                    "Failed to get AHardwareBuffer properties: {result:?}"
                ));
            }
            let memory_type_bits = ahb_props.memory_type_bits;
            let allocation_size = ahb_props.allocation_size;
            // ARM Mali and Qualcomm Vulkan drivers report a multi-planar `vk::Format` (such as
            // `G8_B8R8_2PLANE_420_UNORM`) alongside a non-zero `external_format` for Camera2
            // `YUV_420_888` / `P010` `AHardwareBuffer`s whose gralloc row stride and chroma plane
            // offsets require `VkExternalFormatANDROID` + `VkSamplerYcbcrConversion`. Only single-
            // plane RGB formats may bypass external YCbCr conversion.
            let use_external_format = format_props.external_format != 0
                && (format_props.format == vk::Format::UNDEFINED
                    || format_props.suggested_ycbcr_model
                        != vk::SamplerYcbcrModelConversion::RGB_IDENTITY
                    || !is_single_plane_rgb_vk_format(format_props.format));
            let external_format = if use_external_format {
                format_props.external_format
            } else {
                0
            };
            let needs_recreate = self.current_external_format != Some(external_format)
                || self.pipeline_layout == vk::PipelineLayout::null()
                || self.descriptor_set_layout == vk::DescriptorSetLayout::null()
                || self.ycbcr_pipeline == vk::Pipeline::null()
                || self
                    .film_grade_descriptor_sets
                    .contains(&vk::DescriptorSet::null())
                || self
                    .ycbcr_descriptor_sets
                    .contains(&vk::DescriptorSet::null());
            if needs_recreate {
                crate::vulkan::android_log::write_android_log(
                    ndk_sys::android_LogPriority::ANDROID_LOG_INFO,
                    &format!(
                        "AHB props: vk_fmt={:?} ext_fmt={:#x} chosen_ext={:#x} model={:?} range={:?}",
                        format_props.format,
                        format_props.external_format,
                        external_format,
                        format_props.suggested_ycbcr_model,
                        format_props.suggested_ycbcr_range,
                    ),
                );
                self.recreate_pipeline(&YcbcrConversionSpec {
                    external_format,
                    ycbcr_model: format_props.suggested_ycbcr_model,
                    ycbcr_range: format_props.suggested_ycbcr_range,
                    components: format_props.sampler_ycbcr_conversion_components,
                    x_chroma_offset: format_props.suggested_x_chroma_offset,
                    y_chroma_offset: format_props.suggested_y_chroma_offset,
                    format_features: format_props.format_features,
                })?;
            }
            // `record_half_res_blur_downsample_blit` invokes `vkCmdBlitImage` with `VK_FILTER_LINEAR`,
            // which requires both `BLIT_SRC` and `SAMPLED_IMAGE_FILTER_LINEAR` (`VUID-vkCmdBlitImage-filter-02001`).
            let supports_blit_src = external_format == 0
                && format_props.format_features.contains(
                    vk::FormatFeatureFlags::BLIT_SRC
                        | vk::FormatFeatureFlags::SAMPLED_IMAGE_FILTER_LINEAR,
                );
            Ok(AhbProperties {
                memory_type_bits,
                allocation_size,
                external_format,
                format: format_props.format,
                supports_blit_src,
            })
        }
    }

    unsafe fn import_ahb_vulkan_handles(
        &self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        desc: &ndk_sys::AHardwareBuffer_Desc,
        props: &AhbProperties,
    ) -> Result<(vk::Image, vk::DeviceMemory, vk::ImageView), String> {
        // SAFETY: Valid non-null `AHardwareBuffer` pointer and device handles; `AhbResourceGuard`
        // releases partially created resources on any failure.
        unsafe {
            let mut ext_mem = vk::ExternalMemoryImageCreateInfo::default()
                .handle_types(vk::ExternalMemoryHandleTypeFlags::ANDROID_HARDWARE_BUFFER_ANDROID);
            let mut ext_fmt =
                vk::ExternalFormatANDROID::default().external_format(props.external_format);
            let image_format = if props.external_format == 0 {
                props.format
            } else {
                vk::Format::UNDEFINED
            };
            let usage = if props.supports_blit_src {
                vk::ImageUsageFlags::SAMPLED | vk::ImageUsageFlags::TRANSFER_SRC
            } else {
                vk::ImageUsageFlags::SAMPLED
            };
            let mut img_info = vk::ImageCreateInfo::default()
                .image_type(vk::ImageType::TYPE_2D)
                .format(image_format)
                .extent(vk::Extent3D {
                    width: desc.width,
                    height: desc.height,
                    depth: 1,
                })
                .mip_levels(1)
                .array_layers(1)
                .samples(vk::SampleCountFlags::TYPE_1)
                .tiling(vk::ImageTiling::OPTIMAL)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE)
                .push_next(&mut ext_mem);
            if props.external_format != 0 {
                img_info = img_info.push_next(&mut ext_fmt);
            }
            let ahb_image = self
                .common
                .device
                .create_image(&img_info, None)
                .map_err(|e| format!("Failed to create AHB VkImage: {e:?}"))?;
            let mem_props = self
                .instance
                .get_physical_device_memory_properties(self.pdevice);
            let mem_type = (0..mem_props.memory_type_count)
                .find(|&i| (props.memory_type_bits & (1_u32 << i)) != 0)
                .ok_or_else(|| {
                    self.common.device.destroy_image(ahb_image, None);
                    format!(
                        "No Vulkan memory type for AHB mask {:#x}",
                        props.memory_type_bits
                    )
                })?;
            let mut dedicated_info = vk::MemoryDedicatedAllocateInfo::default().image(ahb_image);
            let mut import_info =
                vk::ImportAndroidHardwareBufferInfoANDROID::default().buffer(ahb_ptr.cast());
            let alloc_info = vk::MemoryAllocateInfo::default()
                .allocation_size(props.allocation_size)
                .memory_type_index(mem_type)
                .push_next(&mut dedicated_info)
                .push_next(&mut import_info);
            let ahb_memory = self
                .common
                .device
                .allocate_memory(&alloc_info, None)
                .map_err(|e| {
                    self.common.device.destroy_image(ahb_image, None);
                    format!("Failed to import AHB VkDeviceMemory: {e:?}")
                })?;
            let mut guard = AhbResourceGuard::new(&self.common.device, ahb_image, ahb_memory);
            self.common
                .device
                .bind_image_memory(ahb_image, ahb_memory, 0)
                .map_err(|e| format!("Failed to bind AHB image memory: {e:?}"))?;
            let mut ycbcr_info =
                vk::SamplerYcbcrConversionInfo::default().conversion(self.ycbcr_conversion);
            let mut view_info = vk::ImageViewCreateInfo::default()
                .image(ahb_image)
                .view_type(vk::ImageViewType::TYPE_2D)
                .format(image_format)
                .subresource_range(COLOR_SUBRESOURCE_RANGE);
            if props.external_format != 0 {
                view_info = view_info.push_next(&mut ycbcr_info);
            }
            let ahb_view = self
                .common
                .device
                .create_image_view(&view_info, None)
                .map_err(|e| format!("Failed to create AHB image view: {e:?}"))?;
            guard.set_ahb_view(ahb_view);
            Ok(guard.commit())
        }
    }

    pub(super) unsafe fn get_or_import_cached_ahb(
        &mut self,
        ahb_ptr: *mut ndk_sys::AHardwareBuffer,
        desc: &ndk_sys::AHardwareBuffer_Desc,
        props: &AhbProperties,
    ) -> Result<CachedAhbHandles, String> {
        let slot = self.current_frame;
        let key = AhbImportKey {
            ahb_addr: ahb_ptr.addr(),
            width: desc.width,
            height: desc.height,
            format: desc.format,
            stride: desc.stride,
            usage: desc.usage,
            allocation_size: props.allocation_size,
            external_format: props.external_format,
        };
        if let Some(cached) = self.ahb_cache.get_and_pin(&key, slot) {
            return Ok(cached);
        }
        // SAFETY: Valid non-null `ahb_ptr`; committed handles transferred directly into LRU cache.
        unsafe {
            let committed = self.import_ahb_vulkan_handles(ahb_ptr, desc, props)?;
            Ok(self.ahb_cache.insert_and_pin(
                &self.common.device,
                key,
                ahb_ptr,
                committed,
                props.supports_blit_src,
                slot,
            ))
        }
    }
}

struct YcbcrConversionSpec {
    external_format: u64,
    ycbcr_model: vk::SamplerYcbcrModelConversion,
    ycbcr_range: vk::SamplerYcbcrRange,
    components: vk::ComponentMapping,
    x_chroma_offset: vk::ChromaLocation,
    y_chroma_offset: vk::ChromaLocation,
    format_features: vk::FormatFeatureFlags,
}

pub(super) unsafe fn destroy_partial_swapchain(
    device: &Device,
    loader: &ash::khr::swapchain::Device,
    swapchain: vk::SwapchainKHR,
    views: &[vk::ImageView],
    sems: &[vk::Semaphore],
) {
    // SAFETY: Caller owns all newly created handles and none are in flight on any queue.
    unsafe {
        for &s in sems {
            device.destroy_semaphore(s, None);
        }
        for &v in views {
            device.destroy_image_view(v, None);
        }
        loader.destroy_swapchain(swapchain, None);
    }
}
