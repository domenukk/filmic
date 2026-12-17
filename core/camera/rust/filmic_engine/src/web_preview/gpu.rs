//! `wgpu` pipelines, textures and bind groups of the WebGPU viewfinder (`wasm32` only).

use std::collections::{HashMap, hash_map::Entry};

use super::plan::{
    BLIT_FRAGMENT_ENTRY, BLIT_VERTEX_ENTRY, COMPUTE_ENTRY, GradePipelineKey, LUT_CHANNELS, LUT_DIM,
    ReadbackExtent, VIEWFINDER_BLIT_WGSL, ViewfinderBlitParams, blur_dims, expand_blur_shader,
    expand_live_grade_shader, present_dims, readback_buffer_bytes, readback_dims,
};
use crate::{
    gpu_compute_kernels::{BlurPushConstants, FilmSimUniforms, PushConstants},
    shaders::shader_bindings::{
        embedded::{blur::bindings as blur_binding, viewfinder_blit::bindings as blit_binding},
        film_grade_image_preview as grade_binding,
    },
};

/// Graded working format written by `film_grade_image` and `blur` storage textures.
pub(super) const WORKING_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Camera frame and readback format (`copyExternalImageToTexture` destination).
pub(super) const FRAME_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

/// 3D LUT texel format (`rgba16float`, universally filterable in core WebGPU for 1-cycle TMU trilinear sampling).
const LUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

/// Bytes per `f16` LUT channel.
const LUT_CHANNEL_BYTES: u32 = 2;

/// Label of the live grade shader module and compute pipeline.
const GRADE_LABEL: &str = "film_grade_image_live";

/// Binding of the lowered push-constant uniform in group 1.
const PUSH_CONSTANT_BINDING: u32 = 0;

fn uniform_entry(binding: u32, visibility: wgpu::ShaderStages) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn storage_read_buffer_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Storage { read_only: true },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn texture_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    filterable: bool,
    view_dimension: wgpu::TextureViewDimension,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable },
            view_dimension,
            multisampled: false,
        },
        count: None,
    }
}

fn storage_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::StorageTexture {
            access: wgpu::StorageTextureAccess::WriteOnly,
            format: WORKING_FORMAT,
            view_dimension: wgpu::TextureViewDimension::D2,
        },
        count: None,
    }
}

fn sampler_entry(
    binding: u32,
    visibility: wgpu::ShaderStages,
    kind: wgpu::SamplerBindingType,
) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Sampler(kind),
        count: None,
    }
}

fn compile_wgsl(device: &wgpu::Device, label: &str, source: &str) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn compute_pipeline(
    device: &wgpu::Device,
    label: &str,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
) -> wgpu::ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        module,
        entry_point: Some(COMPUTE_ENTRY),
        compilation_options: wgpu::PipelineCompilationOptions::default(),
        cache: None,
    })
}

/// Expands and compiles the live grade kernel specialized for `key`.
fn grade_pipeline_for(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    key: GradePipelineKey,
) -> Result<wgpu::ComputePipeline, String> {
    let module = compile_wgsl(device, GRADE_LABEL, &expand_live_grade_shader(key)?);
    Ok(compute_pipeline(device, GRADE_LABEL, layout, &module))
}

fn blit_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    module: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("viewfinder_blit"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module,
            entry_point: Some(BLIT_VERTEX_ENTRY),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module,
            entry_point: Some(BLIT_FRAGMENT_ENTRY),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

struct BindGroupLayouts {
    grade: wgpu::BindGroupLayout,
    uniform: wgpu::BindGroupLayout,
    blur: wgpu::BindGroupLayout,
    blit: wgpu::BindGroupLayout,
}

fn create_bind_group_layouts(device: &wgpu::Device) -> BindGroupLayouts {
    let compute = wgpu::ShaderStages::COMPUTE;
    let fragment = wgpu::ShaderStages::FRAGMENT;
    let d2 = wgpu::TextureViewDimension::D2;
    let grade_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("live_grade_group0"),
        entries: &[
            texture_entry(grade_binding::INPUT_TEX, compute, true, d2),
            storage_entry(grade_binding::OUTPUT_TEX),
            texture_entry(
                grade_binding::LUT_TEX,
                compute,
                true,
                wgpu::TextureViewDimension::D3,
            ),
            sampler_entry(
                grade_binding::LUT_SAMP,
                compute,
                wgpu::SamplerBindingType::Filtering,
            ),
            texture_entry(grade_binding::BLURRED_TEX, compute, true, d2),
            uniform_entry(grade_binding::FILM_SIM, compute),
            sampler_entry(
                grade_binding::INPUT_SAMP,
                compute,
                wgpu::SamplerBindingType::Filtering,
            ),
            storage_read_buffer_entry(grade_binding::ADV_COLOR_WORDS, compute),
        ],
    });
    let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("push_constants_group1"),
        entries: &[uniform_entry(PUSH_CONSTANT_BINDING, compute)],
    });
    let blur_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("blur_group0"),
        entries: &[
            texture_entry(blur_binding::INPUT_TEXTURE, compute, true, d2),
            storage_entry(blur_binding::OUTPUT_TEXTURE),
        ],
    });
    let blit_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("blit_group0"),
        entries: &[
            texture_entry(blit_binding::GRADED_TEX, fragment, true, d2),
            texture_entry(blit_binding::UNGRADED_TEX, fragment, true, d2),
            sampler_entry(
                blit_binding::LINEAR_SAMP,
                fragment,
                wgpu::SamplerBindingType::Filtering,
            ),
            uniform_entry(blit_binding::PARAMS, fragment),
        ],
    });
    BindGroupLayouts {
        grade: grade_layout,
        uniform: uniform_layout,
        blur: blur_layout,
        blit: blit_layout,
    }
}

/// Shader pipelines, layouts and samplers; created once per device.
#[derive(Debug)]
pub(super) struct Pipelines {
    grade_layout: wgpu::BindGroupLayout,
    uniform_layout: wgpu::BindGroupLayout,
    grade_pipeline_layout: wgpu::PipelineLayout,
    grade_cache: HashMap<GradePipelineKey, wgpu::ComputePipeline>,
    blur_layout: wgpu::BindGroupLayout,
    pub(super) blur: wgpu::ComputePipeline,
    blit_layout: wgpu::BindGroupLayout,
    pub(super) blit_surface: wgpu::RenderPipeline,
    pub(super) blit_frame: wgpu::RenderPipeline,
    linear_sampler: wgpu::Sampler,
}

impl Pipelines {
    /// Builds every layout, the blur / blit pipelines for a `surface_format` canvas and the
    /// grade pipeline for `first_key`, so one validation scope covers all of them.
    ///
    /// # Errors
    ///
    /// Returns the WGSL template expansion error message.
    pub(super) fn new(
        device: &wgpu::Device,
        surface_format: wgpu::TextureFormat,
        first_key: GradePipelineKey,
    ) -> Result<Self, String> {
        let bgls = create_bind_group_layouts(device);
        let pipeline_layout = |label: &str, layouts: &[Option<&wgpu::BindGroupLayout>]| {
            device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: layouts,
                immediate_size: 0,
            })
        };
        let grade_pipeline_layout = pipeline_layout(
            "live_grade_layout",
            &[Some(&bgls.grade), Some(&bgls.uniform)],
        );
        let blur_pipeline_layout =
            pipeline_layout("blur_layout", &[Some(&bgls.blur), Some(&bgls.uniform)]);
        let blit_pipeline_layout = pipeline_layout("blit_layout", &[Some(&bgls.blit)]);
        let blur_module = compile_wgsl(device, "blur", &expand_blur_shader()?);
        let blit_module = compile_wgsl(device, "viewfinder_blit", VIEWFINDER_BLIT_WGSL);
        let sampler = |label: &str, filter: wgpu::FilterMode| {
            device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some(label),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: filter,
                min_filter: filter,
                ..wgpu::SamplerDescriptor::default()
            })
        };
        let first_grade = grade_pipeline_for(device, &grade_pipeline_layout, first_key)?;
        Ok(Self {
            blur: compute_pipeline(device, "blur", &blur_pipeline_layout, &blur_module),
            blit_surface: blit_pipeline(
                device,
                &blit_pipeline_layout,
                &blit_module,
                surface_format,
            ),
            blit_frame: blit_pipeline(device, &blit_pipeline_layout, &blit_module, FRAME_FORMAT),
            linear_sampler: sampler("linear", wgpu::FilterMode::Linear),
            grade_layout: bgls.grade,
            uniform_layout: bgls.uniform,
            grade_pipeline_layout,
            grade_cache: HashMap::from([(first_key, first_grade)]),
            blur_layout: bgls.blur,
            blit_layout: bgls.blit,
        })
    }

    /// Returns the live grade pipeline for `key`, compiling it on first use.
    ///
    /// # Errors
    ///
    /// Returns the WGSL template expansion error message.
    pub(super) fn grade_pipeline(
        &mut self,
        device: &wgpu::Device,
        key: GradePipelineKey,
    ) -> Result<&wgpu::ComputePipeline, String> {
        Ok(match self.grade_cache.entry(key) {
            Entry::Occupied(cached) => cached.into_mut(),
            Entry::Vacant(slot) => slot.insert(grade_pipeline_for(
                device,
                &self.grade_pipeline_layout,
                key,
            )?),
        })
    }

    pub(super) fn uniform_group(
        &self,
        device: &wgpu::Device,
        buffer: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("push_constants"),
            layout: &self.uniform_layout,
            entries: &[buf_bind_entry(PUSH_CONSTANT_BINDING, buffer)],
        })
    }

    pub(super) fn blit_group(
        &self,
        device: &wgpu::Device,
        graded: &wgpu::TextureView,
        ungraded: &wgpu::TextureView,
        params: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("viewfinder_blit"),
            layout: &self.blit_layout,
            entries: &[
                tex_bind_entry(blit_binding::GRADED_TEX, graded),
                tex_bind_entry(blit_binding::UNGRADED_TEX, ungraded),
                samp_bind_entry(blit_binding::LINEAR_SAMP, &self.linear_sampler),
                buf_bind_entry(blit_binding::PARAMS, params),
            ],
        })
    }

    pub(super) fn blur_group(
        &self,
        device: &wgpu::Device,
        input: &wgpu::TextureView,
        output: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("blur"),
            layout: &self.blur_layout,
            entries: &[
                tex_bind_entry(blur_binding::INPUT_TEXTURE, input),
                tex_bind_entry(blur_binding::OUTPUT_TEXTURE, output),
            ],
        })
    }

    pub(super) fn grade_group(
        &self,
        device: &wgpu::Device,
        views: GradeViews<'_>,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("live_grade"),
            layout: &self.grade_layout,
            entries: &[
                tex_bind_entry(grade_binding::INPUT_TEX, views.input),
                tex_bind_entry(grade_binding::OUTPUT_TEX, views.output),
                tex_bind_entry(grade_binding::LUT_TEX, views.lut),
                samp_bind_entry(grade_binding::LUT_SAMP, &self.linear_sampler),
                tex_bind_entry(grade_binding::BLURRED_TEX, views.blurred),
                buf_bind_entry(grade_binding::FILM_SIM, views.film_sim),
                samp_bind_entry(grade_binding::INPUT_SAMP, &self.linear_sampler),
                buf_bind_entry(grade_binding::ADV_COLOR_WORDS, views.adv_color_words),
            ],
        })
    }
}

const fn tex_bind_entry(binding: u32, view: &wgpu::TextureView) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::TextureView(view),
    }
}

const fn samp_bind_entry(binding: u32, sampler: &wgpu::Sampler) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: wgpu::BindingResource::Sampler(sampler),
    }
}

fn buf_bind_entry(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

/// Views bound to one `film_grade_image` dispatch.
#[derive(Debug, Clone, Copy)]
pub(super) struct GradeViews<'a> {
    pub(super) input: &'a wgpu::TextureView,
    pub(super) output: &'a wgpu::TextureView,
    pub(super) lut: &'a wgpu::TextureView,
    pub(super) blurred: &'a wgpu::TextureView,
    pub(super) film_sim: &'a wgpu::Buffer,
    pub(super) adv_color_words: &'a wgpu::Buffer,
}

fn uniform_buffer<T: bytemuck::Pod>(device: &wgpu::Device, label: &str) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size_of::<T>() as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Read-only storage buffer holding packed `adv_color_words` (`3 × vec4<f32>` header plus
/// `3 × vec4<f32>` per active `OKLCH` slice); rewritten in place on `setRecipe` and grown only
/// when the active slice count exceeds prior capacity.
#[derive(Debug)]
pub(super) struct AdvColorStorageBuffer {
    pub(super) buffer: wgpu::Buffer,
    capacity_words: usize,
    label: &'static str,
}

impl AdvColorStorageBuffer {
    fn new(device: &wgpu::Device, queue: &wgpu::Queue, label: &'static str) -> Self {
        let initial = crate::gpu_compute_pipeline::INACTIVE_ADVANCED_COLOR_WORDS;
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(label),
            size: size_of_val(&initial) as u64,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&buffer, 0, bytemuck::cast_slice(&initial));
        Self {
            buffer,
            capacity_words: initial.len(),
            label,
        }
    }

    /// Uploads `recipe`'s packed advanced-color payload; returns `true` only when the backing
    /// `wgpu::Buffer` had to grow so callers can rebuild grade bind groups.
    pub(super) fn write_recipe(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        recipe: &crate::recipe::FilmRecipe,
    ) -> bool {
        let words = super::plan::pack_live_preview_adv_color_words(recipe, true);
        let bytes: &[u8] = bytemuck::cast_slice(&words);
        if words.len() > self.capacity_words {
            self.buffer = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(self.label),
                size: bytes.len() as u64,
                usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            self.capacity_words = words.len();
            queue.write_buffer(&self.buffer, 0, bytes);
            return true;
        }
        queue.write_buffer(&self.buffer, 0, bytes);
        false
    }
}

/// Uniform buffers rewritten with `queue.write_buffer` (never mapped).
#[derive(Debug)]
pub(super) struct Uniforms {
    pub(super) push_constants: wgpu::Buffer,
    pub(super) readback_push_constants: wgpu::Buffer,
    pub(super) film_sim: wgpu::Buffer,
    pub(super) readback_film_sim: wgpu::Buffer,
    pub(super) adv_color: AdvColorStorageBuffer,
    pub(super) readback_adv_color: AdvColorStorageBuffer,
    pub(super) blur_horizontal: wgpu::Buffer,
    pub(super) blur_vertical: wgpu::Buffer,
    pub(super) blit: wgpu::Buffer,
    pub(super) identity_blit: wgpu::Buffer,
}

impl Uniforms {
    pub(super) fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let uniforms = Self {
            push_constants: uniform_buffer::<PushConstants>(device, "push_constants"),
            readback_push_constants: uniform_buffer::<PushConstants>(
                device,
                "readback_push_constants",
            ),
            film_sim: uniform_buffer::<FilmSimUniforms>(device, "film_sim"),
            readback_film_sim: uniform_buffer::<FilmSimUniforms>(device, "readback_film_sim"),
            adv_color: AdvColorStorageBuffer::new(device, queue, "adv_color_words"),
            readback_adv_color: AdvColorStorageBuffer::new(
                device,
                queue,
                "readback_adv_color_words",
            ),
            blur_horizontal: uniform_buffer::<BlurPushConstants>(device, "blur_horizontal"),
            blur_vertical: uniform_buffer::<BlurPushConstants>(device, "blur_vertical"),
            blit: uniform_buffer::<ViewfinderBlitParams>(device, "blit"),
            identity_blit: uniform_buffer::<ViewfinderBlitParams>(device, "identity_blit"),
        };
        queue.write_buffer(
            &uniforms.identity_blit,
            0,
            bytemuck::bytes_of(&ViewfinderBlitParams::IDENTITY),
        );
        queue.write_buffer(
            &uniforms.blit,
            0,
            bytemuck::bytes_of(&ViewfinderBlitParams::IDENTITY),
        );
        uniforms
    }
}

/// The `33³` 3D LUT texture; its contents are rewritten in place when the LUT changes.
#[derive(Debug)]
pub(super) struct LutTexture {
    texture: wgpu::Texture,
    pub(super) view: wgpu::TextureView,
}

impl LutTexture {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("lut_33"),
            size: Self::extent(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D3,
            format: LUT_FORMAT,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view }
    }

    const fn extent() -> wgpu::Extent3d {
        wgpu::Extent3d {
            width: LUT_DIM,
            height: LUT_DIM,
            depth_or_array_layers: LUT_DIM,
        }
    }

    /// Uploads a `33³` RGBA `f32` lattice (red fastest, then green, then blue).
    ///
    /// # Errors
    ///
    /// Returns a message when `floats` is not exactly `33³ * 4` values.
    pub(super) fn upload(&self, queue: &wgpu::Queue, floats: &[f32]) -> Result<(), String> {
        let lattice = usize::try_from(LUT_DIM * LUT_DIM * LUT_DIM).map_err(|e| e.to_string())?;
        let expected = lattice * LUT_CHANNELS;
        if floats.len() != expected {
            return Err(format!(
                "3D LUT has {} floats, expected {expected}",
                floats.len()
            ));
        }
        let half_words: Vec<u16> = floats
            .iter()
            .map(|&val| half::f16::from_f32(val).to_bits())
            .collect();
        let row_bytes =
            LUT_DIM * LUT_CHANNEL_BYTES * u32::try_from(LUT_CHANNELS).map_err(|e| e.to_string())?;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self.texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            bytemuck::cast_slice(&half_words),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes),
                rows_per_image: Some(LUT_DIM),
            },
            Self::extent(),
        );
        Ok(())
    }
}

pub(super) fn frame_texture(
    device: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    format: wgpu::TextureFormat,
    usage: wgpu::TextureUsages,
) -> wgpu::TextureView {
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// Half-resolution `Rgba16Float` blur textures and bind groups allocated lazily only when a
/// recipe activates halation, anamorphic streak, local tone mapping, diffusion, or dehaze.
#[derive(Debug)]
pub(super) struct BlurTargets {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) blurred: wgpu::TextureView,
    pub(super) horizontal_group: wgpu::BindGroup,
    pub(super) vertical_group: wgpu::BindGroup,
    pub(super) horizontal_uniform_group: wgpu::BindGroup,
    pub(super) vertical_uniform_group: wgpu::BindGroup,
}

/// Size-dependent textures and bind groups, rebuilt only when the camera resolution changes.
#[derive(Debug)]
pub(super) struct FrameTargets {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) input: wgpu::TextureView,
    pub(super) graded: wgpu::TextureView,
    pub(super) blur: Option<BlurTargets>,
    pub(super) grade_group: wgpu::BindGroup,
    pub(super) push_constant_group: wgpu::BindGroup,
    pub(super) blit_group: wgpu::BindGroup,
    pub(super) readback: ReadbackTargets,
}

/// Downscaled frames copied into the mappable readback buffer.
#[derive(Debug)]
pub(super) struct ReadbackTargets {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) present_width: u32,
    pub(super) present_height: u32,
    pub(super) ungraded: wgpu::TextureView,
    pub(super) graded: wgpu::TextureView,
    pub(super) graded8: wgpu::TextureView,
    pub(super) present8: wgpu::TextureView,
    pub(super) buffer: wgpu::Buffer,
    pub(super) downscale_group: wgpu::BindGroup,
    pub(super) live_graded_downscale_group: wgpu::BindGroup,
    pub(super) grade_group: wgpu::BindGroup,
    pub(super) push_constant_group: wgpu::BindGroup,
    pub(super) graded8_blit_group: wgpu::BindGroup,
}

impl FrameTargets {
    /// Allocates the working textures for `camera` frames (blur targets are deferred lazily at half
    /// resolution until a blur-dependent effect is enabled).
    pub(super) fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        uniforms: &Uniforms,
        lut: &LutTexture,
        camera: ReadbackExtent,
        offscreen_2d: bool,
    ) -> Self {
        use wgpu::TextureUsages as U;
        let width = camera.width;
        let height = camera.height;
        let dims = (width, height);
        let input = frame_texture(
            device,
            "camera_frame",
            dims,
            FRAME_FORMAT,
            U::COPY_DST | U::TEXTURE_BINDING | U::RENDER_ATTACHMENT,
        );
        let working = U::STORAGE_BINDING | U::TEXTURE_BINDING;
        let graded = frame_texture(device, "graded", dims, WORKING_FORMAT, working);
        let grade_group = pipelines.grade_group(
            device,
            GradeViews {
                input: &input,
                output: &graded,
                lut: &lut.view,
                blurred: &input,
                film_sim: &uniforms.film_sim,
                adv_color_words: &uniforms.adv_color.buffer,
            },
        );
        let readback = ReadbackTargets::new(
            device,
            pipelines,
            uniforms,
            lut,
            ReadbackSourceViews {
                camera: &input,
                live_graded: &graded,
                blurred: &input,
            },
            camera,
            offscreen_2d,
        );
        Self {
            width,
            height,
            blur: None,
            grade_group,
            push_constant_group: pipelines.uniform_group(device, &uniforms.push_constants),
            blit_group: pipelines.blit_group(device, &graded, &input, &uniforms.blit),
            readback,
            input,
            graded,
        }
    }

    /// Rebuilds the live and scope-readback grade bind groups after an `adv_color_words` buffer
    /// growth while preserving any lazily allocated half-res blur target.
    pub(super) fn rebind_grade_groups(
        &mut self,
        device: &wgpu::Device,
        pipelines: &Pipelines,
        uniforms: &Uniforms,
        lut: &LutTexture,
    ) {
        let blurred_view = self.blur.as_ref().map_or(&self.input, |b| &b.blurred);
        self.grade_group = pipelines.grade_group(
            device,
            GradeViews {
                input: &self.input,
                output: &self.graded,
                lut: &lut.view,
                blurred: blurred_view,
                film_sim: &uniforms.film_sim,
                adv_color_words: &uniforms.adv_color.buffer,
            },
        );
        self.readback.grade_group = pipelines.grade_group(
            device,
            GradeViews {
                input: &self.readback.ungraded,
                output: &self.readback.graded,
                lut: &lut.view,
                blurred: blurred_view,
                film_sim: &uniforms.readback_film_sim,
                adv_color_words: &uniforms.readback_adv_color.buffer,
            },
        );
    }

    /// Lazily allocates half-resolution (`W/2 × H/2`) `Rgba16Float` blur targets on first use and
    /// rebinds `grade_group` / `readback.grade_group` to sample the half-res blurred texture.
    pub(super) fn ensure_blur_targets(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        pipelines: &Pipelines,
        uniforms: &Uniforms,
        lut: &LutTexture,
    ) {
        if self.blur.is_none() {
            use wgpu::TextureUsages as U;
            let (bw, bh) = blur_dims(self.width, self.height);
            let working = U::STORAGE_BINDING | U::TEXTURE_BINDING;
            let blur_tmp =
                frame_texture(device, "blur_tmp_half", (bw, bh), WORKING_FORMAT, working);
            let blurred = frame_texture(device, "blurred_half", (bw, bh), WORKING_FORMAT, working);
            let horizontal = BlurPushConstants::horizontal(bw, bh);
            let vertical = BlurPushConstants::vertical(bw, bh);
            queue.write_buffer(
                &uniforms.blur_horizontal,
                0,
                bytemuck::bytes_of(&horizontal),
            );
            queue.write_buffer(&uniforms.blur_vertical, 0, bytemuck::bytes_of(&vertical));
            let horizontal_group = pipelines.blur_group(device, &self.input, &blur_tmp);
            let vertical_group = pipelines.blur_group(device, &blur_tmp, &blurred);
            self.blur = Some(BlurTargets {
                width: bw,
                height: bh,
                blurred,
                horizontal_group,
                vertical_group,
                horizontal_uniform_group: pipelines
                    .uniform_group(device, &uniforms.blur_horizontal),
                vertical_uniform_group: pipelines.uniform_group(device, &uniforms.blur_vertical),
            });
            self.rebind_grade_groups(device, pipelines, uniforms, lut);
        }
    }
}

#[derive(Clone, Copy)]
struct ReadbackSourceViews<'a> {
    camera: &'a wgpu::TextureView,
    live_graded: &'a wgpu::TextureView,
    blurred: &'a wgpu::TextureView,
}

impl ReadbackTargets {
    fn new(
        device: &wgpu::Device,
        pipelines: &Pipelines,
        uniforms: &Uniforms,
        lut: &LutTexture,
        sources: ReadbackSourceViews<'_>,
        camera: ReadbackExtent,
        offscreen_2d: bool,
    ) -> Self {
        use wgpu::TextureUsages as U;
        let (width, height) = readback_dims(camera.width, camera.height);
        let (present_width, present_height) = if offscreen_2d {
            present_dims(camera.width, camera.height)
        } else {
            (1, 1)
        };
        let dims = (width, height);
        let ungraded = frame_texture(
            device,
            "readback_ungraded",
            dims,
            FRAME_FORMAT,
            U::RENDER_ATTACHMENT | U::TEXTURE_BINDING | U::COPY_SRC,
        );
        let graded = frame_texture(
            device,
            "readback_graded",
            dims,
            WORKING_FORMAT,
            U::STORAGE_BINDING | U::TEXTURE_BINDING,
        );
        let graded8 = frame_texture(
            device,
            "readback_graded8",
            dims,
            FRAME_FORMAT,
            U::RENDER_ATTACHMENT | U::COPY_SRC,
        );
        let present8 = frame_texture(
            device,
            "readback_present8",
            (present_width, present_height),
            FRAME_FORMAT,
            U::RENDER_ATTACHMENT | U::COPY_SRC,
        );
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("scope_readback"),
            size: readback_buffer_bytes(
                ReadbackExtent::new(width, height),
                ReadbackExtent::new(present_width, present_height),
            ),
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let grade_group = pipelines.grade_group(
            device,
            GradeViews {
                input: &ungraded,
                output: &graded,
                lut: &lut.view,
                blurred: sources.blurred,
                film_sim: &uniforms.readback_film_sim,
                adv_color_words: &uniforms.readback_adv_color.buffer,
            },
        );
        Self {
            width,
            height,
            present_width,
            present_height,
            downscale_group: pipelines.blit_group(
                device,
                sources.camera,
                sources.camera,
                &uniforms.identity_blit,
            ),
            live_graded_downscale_group: pipelines.blit_group(
                device,
                sources.live_graded,
                sources.live_graded,
                &uniforms.identity_blit,
            ),
            grade_group,
            push_constant_group: pipelines.uniform_group(device, &uniforms.readback_push_constants),
            graded8_blit_group: pipelines.blit_group(
                device,
                &graded,
                &graded,
                &uniforms.identity_blit,
            ),
            ungraded,
            graded,
            graded8,
            present8,
            buffer,
        }
    }
}
