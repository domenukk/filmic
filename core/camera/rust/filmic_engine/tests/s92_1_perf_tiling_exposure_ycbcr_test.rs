//! Track S92.1 performance, tiling, exposure-match, batched cache flush, XMP hygiene, and
//! `ycbcr_convert.spv` aspect-preserving cover-crop verification suite.

#![cfg(not(target_arch = "wasm32"))]

use std::sync::Arc;

use ash::vk;
use filmic_engine::{
    capture::{
        exif_xmp::extract_tiff_ifd0_xmp_slice,
        exposure_match::{PROXY_LONG_EDGE_PX, solve_preview_tone_match},
        finishing::{
            AspectFrame, CaptureFinishing, FramingSpec, OutputResolution, PreviewExposureMatch,
        },
        transform::{PixelSize, TiffOrientation},
    },
    color_science::OpticalMistProfile,
    constants::{
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES, RGB_CHANNELS, RGBA_CHANNELS,
        RGBA_F32_BYTES_PER_PIXEL, SPIRV_WORD_BYTES,
    },
    gpu_compute_kernels::{FilmicComputePipeline, SceneLinearBayerInput},
    pipeline::{
        cfa::BayerCfa,
        dng_opcode::{DngCalibrationInput, solve_dng_color_calibration},
        grading::shared_compute_device,
        negative::{RawMosaic, SceneLinearRawPayload},
    },
    presets::{FilmStockId, preset_for_stock, resolve_active_lut},
    recipe::{FilmRecipe, LocalLaplacianConfig, RecipeInputDomain},
    shaders::{
        compile_wgsl_to_spirv, render_specialized_film_grade_with_mode, shader_bindings::embedded,
        spirv_cache_key,
    },
    tiling::{
        ComputeTargetPlatform, effective_storage_binding_limit_for_platform, plan_tiles_for_recipe,
    },
    vulkan::{engine::VulkanEngine, gpu_image::GpuImage2D, memory::GpuBuffer},
};

const FRAME_12MP_W: u32 = 4_000;
const FRAME_12MP_H: u32 = 3_000;
const LEGACY_32MIB_BINDING_BYTES: u64 = 32 * 1024 * 1024;
const ADAPTER_512MIB_LIMIT: u64 = 512 * 1024 * 1024;
const MAX_S92_12MP_TILES: usize = 6;
const MIN_LEGACY_12MP_MIST_TILES: usize = 16;
const MAX_PARITY_LSB: u8 = 1;
const PARITY_W: u32 = 512;
const PARITY_H: u32 = 384;
const FORCED_PARITY_TILE_BYTES: u64 = 128 * 128 * RGBA_F32_BYTES_PER_PIXEL;
const MAX_PREBAKED_SPIRV_BYTES: usize = 1_000_000;

const CIRCLE_BRIGHT_THRESH: u8 = 160;
const MAX_CIRCLE_ASPECT_ERR: f64 = 0.08;
const MAX_EXPOSURE_MATCH_RELEASE_MS: f64 = 500.0;
const MAX_EXPOSURE_MATCH_DEBUG_MS: f64 = 8_000.0;
const MAX_EXPOSURE_MATCH_MS: f64 = if cfg!(debug_assertions) {
    MAX_EXPOSURE_MATCH_DEBUG_MS
} else {
    MAX_EXPOSURE_MATCH_RELEASE_MS
};
const MAX_EXPOSURE_EV_ERR: f32 = 0.20;
const TARGET_EV_SHIFT: f32 = 1.0;

#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable)]
struct TestYcbcrPushConstants {
    width: u32,
    height: u32,
    rotation_quadrants: u32,
    mirror_x: u32,
    crop_scale: f32,
    src_width: u32,
    src_height: u32,
    pad2: u32,
}

const COLOR_SUBRESOURCE_RANGE: vk::ImageSubresourceRange = vk::ImageSubresourceRange {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    base_mip_level: 0,
    level_count: 1,
    base_array_layer: 0,
    layer_count: 1,
};

const COLOR_SUBRESOURCE_LAYERS: vk::ImageSubresourceLayers = vk::ImageSubresourceLayers {
    aspect_mask: vk::ImageAspectFlags::COLOR,
    mip_level: 0,
    base_array_layer: 0,
    layer_count: 1,
};

struct VkYcbcrHarness {
    engine: VulkanEngine,
    pdevice: vk::PhysicalDevice,
    device: ash::Device,
    queue: vk::Queue,
    cmd_pool: vk::CommandPool,
    sampler: vk::Sampler,
    ds_layout: vk::DescriptorSetLayout,
    pipe_layout: vk::PipelineLayout,
    shader: vk::ShaderModule,
    pipeline: vk::Pipeline,
}

struct YcbcrPassBindings {
    desc_set: vk::DescriptorSet,
    src_image: vk::Image,
    dst_image: vk::Image,
    upload_buffer: vk::Buffer,
    readback_buffer: vk::Buffer,
    src_dims: (u32, u32),
}

impl VkYcbcrHarness {
    fn try_new(ycbcr_words: &[u32]) -> Option<Self> {
        let Ok(engine) = VulkanEngine::new() else {
            return None;
        };
        let (pdevice, _name) = engine.pick_physical_device().expect("pick physical device");
        let queue_priorities = [1.0_f32];
        let queue_info = vk::DeviceQueueCreateInfo::default()
            .queue_family_index(0)
            .queue_priorities(&queue_priorities);
        // SAFETY: `pdevice` is valid for creating a logical device and child compute resources.
        unsafe {
            let device = engine
                .instance
                .create_device(
                    pdevice,
                    &vk::DeviceCreateInfo::default()
                        .queue_create_infos(std::slice::from_ref(&queue_info)),
                    None,
                )
                .expect("create logical device");
            let queue = device.get_device_queue(0, 0);
            let cmd_pool = device
                .create_command_pool(
                    &vk::CommandPoolCreateInfo::default()
                        .queue_family_index(0)
                        .flags(vk::CommandPoolCreateFlags::RESET_COMMAND_BUFFER),
                    None,
                )
                .expect("create command pool");
            let sampler = device
                .create_sampler(
                    &vk::SamplerCreateInfo::default()
                        .mag_filter(vk::Filter::LINEAR)
                        .min_filter(vk::Filter::LINEAR)
                        .address_mode_u(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                        .address_mode_v(vk::SamplerAddressMode::CLAMP_TO_EDGE)
                        .address_mode_w(vk::SamplerAddressMode::CLAMP_TO_EDGE),
                    None,
                )
                .expect("create linear sampler");
            let (ds_layout, pipe_layout, shader, pipeline) =
                create_ycbcr_compute_pipeline(&device, ycbcr_words);
            Some(Self {
                engine,
                pdevice,
                device,
                queue,
                cmd_pool,
                sampler,
                ds_layout,
                pipe_layout,
                shader,
                pipeline,
            })
        }
    }

    fn run_case(&self, case: &YcbcrTestCase) -> Vec<u8> {
        let (src_w, src_h) = case.src_dims;
        let (dst_w, dst_h) = case.dst_dims;
        let src_rgba =
            build_centered_circle_rgba8(src_w, src_h, f64::from(src_w.min(src_h)) * 0.25);
        let src_img = GpuImage2D::new(
            &self.engine.instance,
            self.pdevice,
            &self.device,
            src_w,
            src_h,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::SAMPLED,
        )
        .expect("create src GpuImage2D");
        let dst_img = GpuImage2D::new(
            &self.engine.instance,
            self.pdevice,
            &self.device,
            dst_w,
            dst_h,
            vk::Format::R8G8B8A8_UNORM,
            vk::ImageUsageFlags::STORAGE,
        )
        .expect("create dst GpuImage2D");
        let upload_buf = GpuBuffer::new(
            &self.engine.instance,
            self.pdevice,
            &self.device,
            src_rgba.len() as u64,
            vk::BufferUsageFlags::TRANSFER_SRC,
        )
        .expect("create upload staging buffer");
        upload_buf
            .write_data(&self.device, &src_rgba)
            .expect("upload src circle");
        let dst_bytes = (dst_w as usize) * (dst_h as usize) * RGBA_CHANNELS;
        let readback_buf = GpuBuffer::new(
            &self.engine.instance,
            self.pdevice,
            &self.device,
            dst_bytes as u64,
            vk::BufferUsageFlags::TRANSFER_DST,
        )
        .expect("create readback staging buffer");

        let out = self.dispatch_and_readback(
            case,
            &src_img,
            &dst_img,
            &upload_buf,
            &readback_buf,
            dst_bytes,
        );
        readback_buf.destroy(&self.device);
        upload_buf.destroy(&self.device);
        dst_img.destroy(&self.device);
        src_img.destroy(&self.device);
        out
    }

    fn dispatch_and_readback(
        &self,
        case: &YcbcrTestCase,
        src_img: &GpuImage2D,
        dst_img: &GpuImage2D,
        upload_buf: &GpuBuffer,
        readback_buf: &GpuBuffer,
        dst_bytes: usize,
    ) -> Vec<u8> {
        let (src_w, src_h) = case.src_dims;
        let (dst_w, dst_h) = case.dst_dims;
        let pc = TestYcbcrPushConstants {
            width: dst_w,
            height: dst_h,
            rotation_quadrants: case.rotation_quadrants,
            mirror_x: 0,
            crop_scale: 1.0,
            src_width: if case.pass_explicit_src_dims {
                src_w
            } else {
                0
            },
            src_height: if case.pass_explicit_src_dims {
                src_h
            } else {
                0
            },
            pad2: 0,
        };
        // SAFETY: All Vulkan resources belong to `self.device` and synchronize via `queue_wait_idle`.
        unsafe {
            let (desc_pool, desc_set) = self.allocate_descriptors(src_img.view, dst_img.view);
            let cmd = self
                .device
                .allocate_command_buffers(
                    &vk::CommandBufferAllocateInfo::default()
                        .command_pool(self.cmd_pool)
                        .level(vk::CommandBufferLevel::PRIMARY)
                        .command_buffer_count(1),
                )
                .expect("allocate cmd buffer")[0];
            self.record_ycbcr_commands(
                cmd,
                &YcbcrPassBindings {
                    desc_set,
                    src_image: src_img.image,
                    dst_image: dst_img.image,
                    upload_buffer: upload_buf.buffer,
                    readback_buffer: readback_buf.buffer,
                    src_dims: (src_w, src_h),
                },
                &pc,
            );
            let submit = vk::SubmitInfo::default().command_buffers(std::slice::from_ref(&cmd));
            self.device
                .queue_submit(self.queue, std::slice::from_ref(&submit), vk::Fence::null())
                .expect("submit ycbcr_convert");
            self.device
                .queue_wait_idle(self.queue)
                .expect("wait ycbcr_convert");
            let out: Vec<u8> = readback_buf
                .read_data(&self.device, dst_bytes)
                .expect("readback ycbcr_convert");
            self.device
                .free_command_buffers(self.cmd_pool, std::slice::from_ref(&cmd));
            self.device.destroy_descriptor_pool(desc_pool, None);
            out
        }
    }

    unsafe fn allocate_descriptors(
        &self,
        src_view: vk::ImageView,
        dst_view: vk::ImageView,
    ) -> (vk::DescriptorPool, vk::DescriptorSet) {
        let pool_sizes = [
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                .descriptor_count(1),
            vk::DescriptorPoolSize::default()
                .ty(vk::DescriptorType::STORAGE_IMAGE)
                .descriptor_count(1),
        ];
        // SAFETY: Caller upholds valid Vulkan device and image views.
        unsafe {
            let desc_pool = self
                .device
                .create_descriptor_pool(
                    &vk::DescriptorPoolCreateInfo::default()
                        .max_sets(1)
                        .pool_sizes(&pool_sizes),
                    None,
                )
                .expect("create descriptor pool");
            let desc_set = self
                .device
                .allocate_descriptor_sets(
                    &vk::DescriptorSetAllocateInfo::default()
                        .descriptor_pool(desc_pool)
                        .set_layouts(std::slice::from_ref(&self.ds_layout)),
                )
                .expect("allocate descriptor set")[0];
            let src_info = [vk::DescriptorImageInfo::default()
                .sampler(self.sampler)
                .image_view(src_view)
                .image_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL)];
            let dst_info = [vk::DescriptorImageInfo::default()
                .image_view(dst_view)
                .image_layout(vk::ImageLayout::GENERAL)];
            self.device.update_descriptor_sets(
                &[
                    vk::WriteDescriptorSet::default()
                        .dst_set(desc_set)
                        .dst_binding(0)
                        .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
                        .image_info(&src_info),
                    vk::WriteDescriptorSet::default()
                        .dst_set(desc_set)
                        .dst_binding(1)
                        .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
                        .image_info(&dst_info),
                ],
                &[],
            );
            (desc_pool, desc_set)
        }
    }

    unsafe fn record_upload_stage(&self, cmd: vk::CommandBuffer, b: &YcbcrPassBindings) {
        let copy_in = vk::BufferImageCopy::default()
            .image_subresource(COLOR_SUBRESOURCE_LAYERS)
            .image_extent(vk::Extent3D {
                width: b.src_dims.0,
                height: b.src_dims.1,
                depth: 1,
            });
        // SAFETY: Caller upholds valid command buffer and resources belonging to `self.device`.
        unsafe {
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TOP_OF_PIPE,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[
                    img_barrier(
                        b.src_image,
                        vk::AccessFlags::empty(),
                        vk::AccessFlags::TRANSFER_WRITE,
                        vk::ImageLayout::UNDEFINED,
                        vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    ),
                    img_barrier(
                        b.dst_image,
                        vk::AccessFlags::empty(),
                        vk::AccessFlags::SHADER_WRITE,
                        vk::ImageLayout::UNDEFINED,
                        vk::ImageLayout::GENERAL,
                    ),
                ],
            );
            self.device.cmd_copy_buffer_to_image(
                cmd,
                b.upload_buffer,
                b.src_image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                std::slice::from_ref(&copy_in),
            );
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::TRANSFER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[img_barrier(
                    b.src_image,
                    vk::AccessFlags::TRANSFER_WRITE,
                    vk::AccessFlags::SHADER_READ,
                    vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                    vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
                )],
            );
        }
    }

    unsafe fn record_ycbcr_commands(
        &self,
        cmd: vk::CommandBuffer,
        b: &YcbcrPassBindings,
        pc: &TestYcbcrPushConstants,
    ) {
        let copy_out = vk::BufferImageCopy::default()
            .image_subresource(COLOR_SUBRESOURCE_LAYERS)
            .image_extent(vk::Extent3D {
                width: pc.width,
                height: pc.height,
                depth: 1,
            });
        // SAFETY: Caller upholds valid command buffer, images, and buffers belonging to `self.device`.
        unsafe {
            self.device
                .begin_command_buffer(
                    cmd,
                    &vk::CommandBufferBeginInfo::default()
                        .flags(vk::CommandBufferUsageFlags::ONE_TIME_SUBMIT),
                )
                .expect("begin cmd");
            self.record_upload_stage(cmd, b);
            self.device
                .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::COMPUTE, self.pipeline);
            self.device.cmd_bind_descriptor_sets(
                cmd,
                vk::PipelineBindPoint::COMPUTE,
                self.pipe_layout,
                0,
                std::slice::from_ref(&b.desc_set),
                &[],
            );
            self.device.cmd_push_constants(
                cmd,
                self.pipe_layout,
                vk::ShaderStageFlags::COMPUTE,
                0,
                bytemuck::bytes_of(pc),
            );
            self.device
                .cmd_dispatch(cmd, pc.width.div_ceil(16), pc.height.div_ceil(16), 1);
            self.device.cmd_pipeline_barrier(
                cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::TRANSFER,
                vk::DependencyFlags::empty(),
                &[],
                &[],
                &[img_barrier(
                    b.dst_image,
                    vk::AccessFlags::SHADER_WRITE,
                    vk::AccessFlags::TRANSFER_READ,
                    vk::ImageLayout::GENERAL,
                    vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                )],
            );
            self.device.cmd_copy_image_to_buffer(
                cmd,
                b.dst_image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                b.readback_buffer,
                std::slice::from_ref(&copy_out),
            );
            self.device.end_command_buffer(cmd).expect("end cmd");
        }
    }
}

impl Drop for VkYcbcrHarness {
    fn drop(&mut self) {
        // SAFETY: All child handles were created by `self.device` and are idle.
        unsafe {
            self.device.destroy_pipeline(self.pipeline, None);
            self.device.destroy_shader_module(self.shader, None);
            self.device.destroy_pipeline_layout(self.pipe_layout, None);
            self.device
                .destroy_descriptor_set_layout(self.ds_layout, None);
            self.device.destroy_sampler(self.sampler, None);
            self.device.destroy_command_pool(self.cmd_pool, None);
            self.device.destroy_device(None);
        }
    }
}

unsafe fn create_ycbcr_compute_pipeline(
    device: &ash::Device,
    ycbcr_words: &[u32],
) -> (
    vk::DescriptorSetLayout,
    vk::PipelineLayout,
    vk::ShaderModule,
    vk::Pipeline,
) {
    let bindings = [
        vk::DescriptorSetLayoutBinding::default()
            .binding(0)
            .descriptor_type(vk::DescriptorType::COMBINED_IMAGE_SAMPLER)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::COMPUTE),
        vk::DescriptorSetLayoutBinding::default()
            .binding(1)
            .descriptor_type(vk::DescriptorType::STORAGE_IMAGE)
            .descriptor_count(1)
            .stage_flags(vk::ShaderStageFlags::COMPUTE),
    ];
    let pc_range = vk::PushConstantRange::default()
        .stage_flags(vk::ShaderStageFlags::COMPUTE)
        .offset(0)
        .size(u32::try_from(size_of::<TestYcbcrPushConstants>()).expect("pc size"));
    // SAFETY: Caller passes a valid logical `device` and SPIR-V code slice.
    unsafe {
        let ds_layout = device
            .create_descriptor_set_layout(
                &vk::DescriptorSetLayoutCreateInfo::default().bindings(&bindings),
                None,
            )
            .expect("create descriptor set layout");
        let pipe_layout = device
            .create_pipeline_layout(
                &vk::PipelineLayoutCreateInfo::default()
                    .set_layouts(std::slice::from_ref(&ds_layout))
                    .push_constant_ranges(std::slice::from_ref(&pc_range)),
                None,
            )
            .expect("create pipeline layout");
        let shader = device
            .create_shader_module(
                &vk::ShaderModuleCreateInfo::default().code(ycbcr_words),
                None,
            )
            .expect("create ycbcr shader module");
        let stage = vk::PipelineShaderStageCreateInfo::default()
            .stage(vk::ShaderStageFlags::COMPUTE)
            .module(shader)
            .name(c"main");
        let pipeline = device
            .create_compute_pipelines(
                vk::PipelineCache::null(),
                &[vk::ComputePipelineCreateInfo::default()
                    .stage(stage)
                    .layout(pipe_layout)],
                None,
            )
            .expect("create ycbcr compute pipeline")[0];
        (ds_layout, pipe_layout, shader, pipeline)
    }
}

fn build_centered_circle_rgba8(width: u32, height: u32, radius_px: f64) -> Vec<u8> {
    let mut pixels = vec![0_u8; (width as usize) * (height as usize) * RGBA_CHANNELS];
    let cx = f64::from(width) * 0.5;
    let cy = f64::from(height) * 0.5;
    let r2 = radius_px * radius_px;
    for y in 0..height {
        let dy = (f64::from(y) + 0.5) - cy;
        for x in 0..width {
            let dx = (f64::from(x) + 0.5) - cx;
            let off = ((y as usize) * (width as usize) + (x as usize)) * RGBA_CHANNELS;
            if dx * dx + dy * dy <= r2 {
                pixels[off] = 255;
                pixels[off + 1] = 255;
                pixels[off + 2] = 255;
                pixels[off + 3] = 255;
            } else {
                pixels[off + 3] = 255;
            }
        }
    }
    pixels
}

fn measure_bright_bbox(rgba: &[u8], width: u32, height: u32) -> (u32, u32) {
    let (mut min_x, mut max_x) = (width, 0_u32);
    let (mut min_y, mut max_y) = (height, 0_u32);
    for y in 0..height {
        for x in 0..width {
            let off = ((y as usize) * (width as usize) + (x as usize)) * RGBA_CHANNELS;
            if rgba[off] >= CIRCLE_BRIGHT_THRESH {
                min_x = min_x.min(x);
                max_x = max_x.max(x);
                min_y = min_y.min(y);
                max_y = max_y.max(y);
            }
        }
    }
    assert!(
        min_x <= max_x && min_y <= max_y,
        "rendered circle disappeared in {width}x{height} output"
    );
    (max_x - min_x + 1, max_y - min_y + 1)
}

fn img_barrier(
    image: vk::Image,
    src_access: vk::AccessFlags,
    dst_access: vk::AccessFlags,
    old_layout: vk::ImageLayout,
    new_layout: vk::ImageLayout,
) -> vk::ImageMemoryBarrier<'static> {
    vk::ImageMemoryBarrier::default()
        .src_access_mask(src_access)
        .dst_access_mask(dst_access)
        .old_layout(old_layout)
        .new_layout(new_layout)
        .src_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .dst_queue_family_index(vk::QUEUE_FAMILY_IGNORED)
        .image(image)
        .subresource_range(COLOR_SUBRESOURCE_RANGE)
}

struct YcbcrTestCase {
    label: &'static str,
    src_dims: (u32, u32),
    dst_dims: (u32, u32),
    rotation_quadrants: u32,
    pass_explicit_src_dims: bool,
}

fn mist_halation_rgb_recipe(grain_amount: f32) -> FilmRecipe {
    FilmRecipe {
        is_raw: RecipeInputDomain::Rgb,
        clarity: 0.25,
        halation_amount: 0.35,
        halation_bounces: 5,
        optical_mist_profile: OpticalMistProfile::WarmHalo,
        optical_mist_strength: 0.40,
        grain_amount,
        ..FilmRecipe::default()
    }
}

fn build_synthetic_uniform_raw_mosaic(width: u32, height: u32, level: f32) -> RawMosaic {
    let calib = solve_dng_color_calibration(&DngCalibrationInput::default());
    let sl = Arc::new(SceneLinearRawPayload {
        cfa_f32: vec![level; (width as usize) * (height as usize)],
        calibration: calib,
        opcode_list_3: Vec::new(),
    });
    RawMosaic {
        size: PixelSize { width, height },
        cfa: BayerCfa::Rggb,
        samples: Vec::new(),
        dng_noise: None,
        scene_linear: Some(sl),
    }
}

fn assert_balanced_tiled_vs_untiled_parity(recipe: &FilmRecipe) {
    let Some((device, backend)) = shared_compute_device() else {
        return;
    };
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");
    let mut rgb = vec![0_u8; (PARITY_W as usize) * (PARITY_H as usize) * RGB_CHANNELS];
    for y in 0..PARITY_H {
        for x in 0..PARITY_W {
            let off = ((y as usize) * (PARITY_W as usize) + (x as usize)) * RGB_CHANNELS;
            rgb[off] = u8::try_from((x * 255) / PARITY_W).unwrap_or(0);
            rgb[off + 1] = u8::try_from((y * 255) / PARITY_H).unwrap_or(0);
            rgb[off + 2] = u8::try_from(((x + y) * 127) / (PARITY_W + PARITY_H)).unwrap_or(0);
        }
    }
    let untiled = pipeline
        .process_rgb(&rgb, PARITY_W, PARITY_H, recipe, None)
        .expect("untiled process_rgb");
    let tiled = pipeline
        .grade_rgba_tiled(
            &rgb,
            PARITY_W,
            PARITY_H,
            recipe,
            None,
            FORCED_PARITY_TILE_BYTES,
        )
        .expect("tiled grade_rgba_tiled");
    let max_diff = untiled
        .iter()
        .zip(&tiled)
        .map(|(&a, &b)| a.abs_diff(b))
        .max()
        .unwrap_or(0);
    assert!(
        max_diff <= MAX_PARITY_LSB,
        "{backend} balanced tiled vs untiled diff {max_diff} > {MAX_PARITY_LSB} LSB"
    );
}

#[test]
fn s92_1_ycbcr_convert_gpu_aspect_mismatch_cover_crop_preserves_circle_roundness() {
    let ycbcr_spv = include_bytes!(concat!(env!("OUT_DIR"), "/ycbcr_convert.spv"));
    let ycbcr_words: Vec<u32> = ycbcr_spv
        .as_chunks::<SPIRV_WORD_BYTES>()
        .0
        .iter()
        .copied()
        .map(u32::from_le_bytes)
        .collect();
    let Some(harness) = VkYcbcrHarness::try_new(&ycbcr_words) else {
        eprintln!("SKIPPED: Vulkan ICD not available");
        return;
    };

    let cases = [
        YcbcrTestCase {
            label: "4:3 -> 1.453:1 tele rot0 (textureDimensions)",
            src_dims: (192, 144),
            dst_dims: (232, 160),
            rotation_quadrants: 0,
            pass_explicit_src_dims: false,
        },
        YcbcrTestCase {
            label: "4:3 -> 1.453:1 tele rot90 portrait (explicit src_dims)",
            src_dims: (192, 144),
            dst_dims: (160, 232),
            rotation_quadrants: 1,
            pass_explicit_src_dims: true,
        },
        YcbcrTestCase {
            label: "16:9 -> 4:3 rot180 (textureDimensions)",
            src_dims: (320, 180),
            dst_dims: (160, 120),
            rotation_quadrants: 2,
            pass_explicit_src_dims: false,
        },
        YcbcrTestCase {
            label: "16:9 -> 3:4 portrait rot270 (explicit src_dims)",
            src_dims: (320, 180),
            dst_dims: (120, 160),
            rotation_quadrants: 3,
            pass_explicit_src_dims: true,
        },
        YcbcrTestCase {
            label: "4:3 landscape -> 3:4 portrait rot0 (textureDimensions)",
            src_dims: (192, 144),
            dst_dims: (120, 160),
            rotation_quadrants: 0,
            pass_explicit_src_dims: false,
        },
    ];

    for case in &cases {
        let out = harness.run_case(case);
        let (bw, bh) = measure_bright_bbox(&out, case.dst_dims.0, case.dst_dims.1);
        let ratio = f64::from(bw) / f64::from(bh);
        assert!(
            (ratio - 1.0).abs() <= MAX_CIRCLE_ASPECT_ERR,
            "{}: circle stretched! bbox={bw}x{bh} (ratio={ratio:.4}, expected 1.0 +/- {MAX_CIRCLE_ASPECT_ERR})",
            case.label
        );
    }
}

#[test]
fn s92_1_tiling_12mp_balanced_budget_and_seam_free_parity() {
    assert_eq!(
        effective_storage_binding_limit_for_platform(
            ADAPTER_512MIB_LIMIT,
            ADAPTER_512MIB_LIMIT,
            ComputeTargetPlatform::Mobile,
        ),
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES
    );

    let mist_hal_recipe = mist_halation_rgb_recipe(0.0);
    let legacy_plan = plan_tiles_for_recipe(
        FRAME_12MP_W,
        FRAME_12MP_H,
        LEGACY_32MIB_BINDING_BYTES,
        &mist_hal_recipe,
    );
    let s92_plan = plan_tiles_for_recipe(
        FRAME_12MP_W,
        FRAME_12MP_H,
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
        &mist_hal_recipe,
    );
    eprintln!(
        "[s92.1 tiling 4000x3000 7-oct mist+halation] legacy 32MiB={} tiles -> s92 128MiB={} tiles",
        legacy_plan.tiles.len(),
        s92_plan.tiles.len()
    );
    assert!(legacy_plan.tiles.len() >= MIN_LEGACY_12MP_MIST_TILES);
    assert!(s92_plan.tiles.len() <= MAX_S92_12MP_TILES);
    let min_iw = s92_plan
        .tiles
        .iter()
        .map(|t| t.interior_w)
        .min()
        .unwrap_or(0);
    let max_iw = s92_plan
        .tiles
        .iter()
        .map(|t| t.interior_w)
        .max()
        .unwrap_or(0);
    assert!(
        max_iw.saturating_sub(min_iw) <= 2,
        "balanced 12 MP tiles should have uniform interior widths, got min={min_iw}, max={max_iw}"
    );

    let newsprint = preset_for_stock(FilmStockId::FadedNewsprint).recipe;
    let newsprint_plan = plan_tiles_for_recipe(
        FRAME_12MP_W,
        FRAME_12MP_H,
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
        &newsprint,
    );
    assert_eq!(newsprint_plan.tiles.len(), 4);
    assert_balanced_tiled_vs_untiled_parity(&mist_hal_recipe);
}

#[test]
fn s92_1_exposure_match_12mp_fast_convergence_and_accuracy() {
    assert_eq!(PROXY_LONG_EDGE_PX, 256);
    let mosaic = build_synthetic_uniform_raw_mosaic(FRAME_12MP_W, FRAME_12MP_H, 0.05);
    let small_mosaic = build_synthetic_uniform_raw_mosaic(64, 48, 0.05);

    let mut heavy_recipe = preset_for_stock(FilmStockId::Golden200).recipe;
    heavy_recipe.optical_mist_profile = OpticalMistProfile::WarmHalo;
    heavy_recipe.optical_mist_strength = 0.45;
    heavy_recipe.halation_amount = 0.35;
    heavy_recipe.clarity = 0.25;
    heavy_recipe.local_laplacian_config = Some(LocalLaplacianConfig::default());

    let finishing = CaptureFinishing {
        framing: FramingSpec {
            crop_factor: 1.0,
            aspect: AspectFrame::Native,
        },
        orientation: TiffOrientation::TopLeft,
        output: OutputResolution::Native,
        gps: None,
        preview_exposure_match: None,
    };

    let mut ref_recipe = heavy_recipe.clone();
    ref_recipe.exposure_compensation = TARGET_EV_SHIFT;
    let ref_dev = filmic_engine::capture::develop::develop_mosaic(
        &small_mosaic,
        &ref_recipe,
        Some(FilmStockId::Golden200),
        filmic_engine::capture::develop::OutputGeometry::Stored,
    )
    .expect("develop target reference");
    let target_ire = filmic_engine::scopes::compute_frame_scopes(
        &ref_dev.graded.pixels,
        ref_dev.graded.width,
        ref_dev.graded.height,
        filmic_engine::scopes::AwbAlgorithm::WeightedGrayWorld,
    )
    .expect("target scopes")
    .mean_luma_ire;
    let match_spec = PreviewExposureMatch {
        target_mean_luma_ire: target_ire,
        preview_recipe_offset_ev: 0.0,
        target_luma_std_ire: None,
    };

    let _warm = solve_preview_tone_match(
        &small_mosaic,
        &heavy_recipe,
        Some(FilmStockId::Golden200),
        finishing,
        match_spec,
    )
    .expect("warmup tone match");

    let started = std::time::Instant::now();
    let solved = solve_preview_tone_match(
        &mosaic,
        &heavy_recipe,
        Some(FilmStockId::Golden200),
        finishing,
        match_spec,
    )
    .expect("12 MP exposure match");
    let elapsed_ms = started.elapsed().as_secs_f64() * 1_000.0;
    eprintln!(
        "[s92.1 12MP exposure-match] elapsed={elapsed_ms:.1} ms, solved_ev={:+.3} (target={:+.3})",
        solved.exposure_ev, TARGET_EV_SHIFT
    );
    assert!(elapsed_ms <= MAX_EXPOSURE_MATCH_MS);
    assert!((solved.exposure_ev - TARGET_EV_SHIFT).abs() <= MAX_EXPOSURE_EV_ERR);
}

#[test]
fn s92_1_batched_pipeline_cache_flush_rgb_prebaked_spirv_and_xmp_header_guard() {
    let index = embedded::PREBAKED_SPIRV_INDEX;
    let blob_len = embedded::PREBAKED_SPIRV_COMPRESSED_BYTES.len();
    eprintln!(
        "[s92.1 prebaked_spirv.bin] entries={}, compressed_bytes={blob_len}",
        index.len()
    );
    assert!(blob_len > 0 && blob_len < MAX_PREBAKED_SPIRV_BYTES);
    for lut_enabled in [0_i32, 1_i32] {
        let wgsl = render_specialized_film_grade_with_mode(
            false,
            0,
            lut_enabled,
            0,
            0,
            true,
            wgsl_tmpl::TargetDialect::Vulkan,
        )
        .expect("expand RGB capture specialized WGSL");
        let key = spirv_cache_key(&wgsl);
        assert!(
            index
                .binary_search_by_key(&key, |entry| (entry.fingerprint, entry.digest))
                .is_ok(),
            "RGB capture variant (SPEC_IS_RAW=0, SPEC_LUT_ENABLED={lut_enabled}, BUFFER_MODE=true) missing from PREBAKED_SPIRV_INDEX"
        );
        let spv = compile_wgsl_to_spirv(&wgsl).expect("inflate prebaked RGB capture SPIR-V");
        assert_ne!(spv.len(), 0);
    }

    let temp_dir = tempfile::tempdir().expect("tempdir");
    let cache_path = temp_dir.path().join("s92_batched_vk_cache.bin");
    if let Ok(ctx) = gpu_compute::vulkan::Context::builder()
        .pipeline_cache_path(&cache_path)
        .shader_bundle_blake3(filmic_engine::vulkan::pipeline::filmic_shader_bundle_blake3())
        .build()
    {
        let pipeline = FilmicComputePipeline::new(Arc::new(ctx)).expect("init pipeline");
        let _initial = pipeline.flush_pipeline_cache_if_dirty();
        assert!(!pipeline.is_pipeline_cache_dirty());
        let _kernel = pipeline
            .kernels()
            .blur_buffer
            .kernel()
            .expect("lazy compile blur_buffer");
        assert!(pipeline.is_pipeline_cache_dirty());
        assert!(pipeline.flush_pipeline_cache_if_dirty());
        assert!(!pipeline.flush_pipeline_cache_if_dirty());
    }

    assert!(extract_tiff_ifd0_xmp_slice(&[]).is_none());
    assert!(extract_tiff_ifd0_xmp_slice(&[0xFF, 0xD8, 0xFF, 0xE1, 0x00, 0x10]).is_none());
    assert!(extract_tiff_ifd0_xmp_slice(b"\x89PNG\r\n\x1a\n").is_none());
    assert!(extract_tiff_ifd0_xmp_slice(b"RIFF\x00\x00\x00\x00WEBP").is_none());
}

fn time_tiled_rgb_12mp(
    pipeline: &FilmicComputePipeline,
    rgb: &[u8],
    recipe: &FilmRecipe,
    lut: Option<&[f32]>,
    limit_bytes: u64,
) -> (usize, f64) {
    let tiles = plan_tiles_for_recipe(FRAME_12MP_W, FRAME_12MP_H, limit_bytes, recipe)
        .tiles
        .len();
    let started = std::time::Instant::now();
    let _out = pipeline
        .grade_rgba_tiled(rgb, FRAME_12MP_W, FRAME_12MP_H, recipe, lut, limit_bytes)
        .expect("grade_rgba_tiled 12MP");
    (tiles, started.elapsed().as_secs_f64() * 1_000.0)
}

fn time_fused_bayer_12mp(
    pipeline: &FilmicComputePipeline,
    bayer_in: &SceneLinearBayerInput<'_>,
    recipe: &FilmRecipe,
    lut: Option<&[f32]>,
    limit_bytes: u64,
) -> f64 {
    let started = std::time::Instant::now();
    let _out = pipeline
        .process_scene_linear_bayer_with_noise_and_limit(bayer_in, recipe, lut, None, limit_bytes)
        .expect("fused Bayer 12MP");
    started.elapsed().as_secs_f64() * 1_000.0
}

#[test]
#[ignore = "12 MP desktop --release latency benchmark (run with --release -- --ignored --nocapture)"]
fn s92_1_benchmark_12mp_before_vs_after_gpu_develop_and_exposure_match() {
    let (device, backend) = shared_compute_device().expect("Vulkan GPU device");
    let pipeline = FilmicComputePipeline::new(device).expect("FilmicComputePipeline::new");

    let px_count = (FRAME_12MP_W as usize) * (FRAME_12MP_H as usize);
    let rgb = vec![110_u8; px_count * RGB_CHANNELS];
    let newsprint = preset_for_stock(FilmStockId::FadedNewsprint).recipe;
    let np_lut = resolve_active_lut(Some(FilmStockId::FadedNewsprint)).map(|l| l.floats);
    let mist_hal = mist_halation_rgb_recipe(0.12);

    let (warm_np_tiles, _) = time_tiled_rgb_12mp(
        &pipeline,
        &rgb,
        &newsprint,
        np_lut.as_deref().map(Vec::as_slice),
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
    );
    let (warm_mh_tiles, _) = time_tiled_rgb_12mp(
        &pipeline,
        &rgb,
        &mist_hal,
        None,
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
    );
    assert!(warm_np_tiles > 0 && warm_mh_tiles > 0);

    let (np_before_tiles, np_before_ms) = time_tiled_rgb_12mp(
        &pipeline,
        &rgb,
        &newsprint,
        np_lut.as_deref().map(Vec::as_slice),
        LEGACY_32MIB_BINDING_BYTES,
    );
    let (np_after_tiles, np_after_ms) = time_tiled_rgb_12mp(
        &pipeline,
        &rgb,
        &newsprint,
        np_lut.as_deref().map(Vec::as_slice),
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
    );
    let (mh_before_tiles, mh_before_ms) =
        time_tiled_rgb_12mp(&pipeline, &rgb, &mist_hal, None, LEGACY_32MIB_BINDING_BYTES);
    let (mh_after_tiles, mh_after_ms) = time_tiled_rgb_12mp(
        &pipeline,
        &rgb,
        &mist_hal,
        None,
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
    );

    let cfa_f32 = vec![0.12_f32; px_count];
    let calib = solve_dng_color_calibration(&DngCalibrationInput::default());
    let raw_recipe = preset_for_stock(FilmStockId::Golden200)
        .recipe
        .for_raw_input();
    let g200_lut = resolve_active_lut(Some(FilmStockId::Golden200)).map(|l| l.floats);
    let bayer_in = SceneLinearBayerInput {
        cfa_f32: &cfa_f32,
        width: FRAME_12MP_W,
        height: FRAME_12MP_H,
        cfa: BayerCfa::Rggb,
        cam_to_rec2020: &calib.cam_to_rec2020_d65,
        baseline_exposure_gain: calib.baseline_exposure_gain,
    };
    let warm_bayer_ms = time_fused_bayer_12mp(
        &pipeline,
        &bayer_in,
        &raw_recipe,
        g200_lut.as_deref().map(Vec::as_slice),
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
    );
    assert!(warm_bayer_ms >= 0.0);
    let bayer_before_ms = time_fused_bayer_12mp(
        &pipeline,
        &bayer_in,
        &raw_recipe,
        g200_lut.as_deref().map(Vec::as_slice),
        LEGACY_32MIB_BINDING_BYTES,
    );
    let bayer_after_ms = time_fused_bayer_12mp(
        &pipeline,
        &bayer_in,
        &raw_recipe,
        g200_lut.as_deref().map(Vec::as_slice),
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
    );

    eprintln!(
        "[s92.1 12MP bench on {backend}]\n  \
         FadedNewsprint RGB 4000x3000:  32MiB ({np_before_tiles} tiles) = {np_before_ms:.1} ms  ->  128MiB ({np_after_tiles} tiles) = {np_after_ms:.1} ms\n  \
         7-oct Mist+Hal RGB 4000x3000:  32MiB ({mh_before_tiles} tiles) = {mh_before_ms:.1} ms  ->  128MiB ({mh_after_tiles} tiles) = {mh_after_ms:.1} ms\n  \
         Golden200 RAW Bayer 4000x3000: 32MiB = {bayer_before_ms:.1} ms  ->  128MiB = {bayer_after_ms:.1} ms"
    );
    assert!(mh_after_ms < mh_before_ms);
    assert!(bayer_after_ms < bayer_before_ms);
}

#[test]
fn realtime_vulkan_preview_strips_micro_filters_and_tiny_diffusion_preserving_grade() {
    let base = preset_for_stock(FilmStockId::FadedNewsprint).recipe;
    assert!(base.diffusion_amount > 0.0 && base.diffusion_amount < 0.05);
    assert!(base.defringe_amount > 0.0);
    assert!(base.denoise_chroma > 0.0);
    assert!(base.sharpening > 0.0);

    let live = base.for_realtime_vulkan_preview(false);
    assert_eq!(live.denoise_luma, 0.0);
    assert_eq!(live.denoise_chroma, 0.0);
    assert_eq!(live.defringe_amount, 0.0);
    assert_eq!(live.moire_suppression, 0.0);
    assert_eq!(live.capture_sharpening, 0.0);
    assert_eq!(live.sharpening, 0.0);
    assert_eq!(live.diffusion_amount, 0.0);
    assert!(!filmic_engine::web_preview::plan::recipe_needs_blur(&live));
    // Stock color, LUT, curves, monochrome filter/toner, vignette, and grain stay 100% intact.
    assert_eq!(live.film_stock, base.film_stock);
    assert_eq!(live.color_matrix, base.color_matrix);
    assert_eq!(live.curves_midpoint, base.curves_midpoint);
    assert_eq!(live.hd_toe, base.hd_toe);
    assert_eq!(live.saturation, base.saturation);
    assert_eq!(live.contrast, base.contrast);
    assert_eq!(live.vignette_amount, base.vignette_amount);
    assert_eq!(live.grain_amount, base.grain_amount);
    assert_eq!(live.darkroom_toner, base.darkroom_toner);

    // Stronger diffusion (>= 0.05) stays active when cool, and clears when thermal-throttled
    // with modest halation/mist (< 0.25) so the pipeline drops to 2 passes.
    let mut hazy = base;
    hazy.diffusion_amount = 0.12;
    hazy.halation_amount = 0.15;
    hazy.optical_mist_strength = 0.10;
    let cool_hazy = hazy.for_realtime_vulkan_preview(false);
    assert_eq!(cool_hazy.diffusion_amount, 0.12);
    assert!(filmic_engine::web_preview::plan::recipe_needs_blur(
        &cool_hazy
    ));
    let hot_hazy = hazy.for_realtime_vulkan_preview(true);
    assert_eq!(hot_hazy.diffusion_amount, 0.0);
    assert_eq!(hot_hazy.halation_amount, 0.0);
    assert_eq!(hot_hazy.optical_mist_strength, 0.0);
    assert!(!filmic_engine::web_preview::plan::recipe_needs_blur(
        &hot_hazy
    ));
}

#[test]
fn still_lut_interp_and_live_viewfinder_tile_cap_match_platform_policy() {
    use filmic_engine::{
        color_science::LutInterpolationMode,
        constants::MOBILE_LIVE_VIEWFINDER_MAX_DISPATCH_BINDING_BYTES,
        pipeline::grading::default_still_lut_interp_for_target,
        tiling::cap_binding_limit_for_live_viewfinder,
    };
    assert_eq!(
        default_still_lut_interp_for_target(true),
        LutInterpolationMode::Tetrahedral
    );
    assert_eq!(
        default_still_lut_interp_for_target(false),
        LutInterpolationMode::MonotonePchip
    );
    assert_eq!(
        cap_binding_limit_for_live_viewfinder(
            MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
            ComputeTargetPlatform::Mobile,
            true,
        ),
        MOBILE_LIVE_VIEWFINDER_MAX_DISPATCH_BINDING_BYTES,
    );
    assert_eq!(
        cap_binding_limit_for_live_viewfinder(
            MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
            ComputeTargetPlatform::Mobile,
            false,
        ),
        MOBILE_MAX_SINGLE_DISPATCH_BINDING_BYTES,
    );
    assert_eq!(
        cap_binding_limit_for_live_viewfinder(
            ADAPTER_512MIB_LIMIT,
            ComputeTargetPlatform::Desktop,
            true,
        ),
        ADAPTER_512MIB_LIMIT,
    );
}
