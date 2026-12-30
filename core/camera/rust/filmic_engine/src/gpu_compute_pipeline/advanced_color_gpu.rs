//! GPU execution and reusable `O(1)` uniform/slice buffer pool (`CachedAdvancedColorScratch`)
//! for `src/shaders/advanced_color_apply.tmpl.wgsl` and texture-mode `film_grade_image.tmpl.wgsl`
//! (post-grade 3-way `OKab` color balance wheels and targeted `OKLCH` point-color slices directly
//! on unquantized `RGBA32F` pixels before R2-TPDF dithering).

use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use bytemuck::{Pod, Zeroable};
use gpu_compute::{
    CommandStream, ComputeDevice, ComputeKernel, DeviceError, Result, TypedBuffer,
    layout::ShaderType,
};

use super::FilmicComputePipeline;
use crate::{
    color_science::{OutputColorSpace, advanced_color::AdvancedColorContext},
    gpu_compute_kernels::{RgbaPixel, embedded},
    recipe::FilmRecipe,
    shaders::compile_tier1_advanced_color,
};

const ADV_FLAG_THREE_WAY: u32 = 1;
const ADV_FLAG_ANY_ISOLATE: u32 = 2;
const ADV_FLAG_DISPLAY_P3: u32 = 4;
const VARIANT_COUNT: usize = 2;

/// Number of `vec4<f32>` words in the packed `AdvancedColorGpuParams` header (`48 B / 16 B = 3`).
pub const ADVANCED_COLOR_HEADER_VEC4S: usize = 3;

/// Number of `vec4<f32>` words per packed `AdvancedColorSliceGpu` entry (`48 B / 16 B = 3`).
pub const ADVANCED_COLOR_SLICE_VEC4S: usize = 3;

/// Zeroed 3-`vec4<f32>` (`48 B`) inactive payload (`slice_count == 0 && flags == 0`) bound to
/// `adv_color_words` in texture-mode `film_grade_image.tmpl.wgsl` when no 3-way color balance or
/// targeted `OKLCH` slices are active.
pub const INACTIVE_ADVANCED_COLOR_WORDS: [[f32; 4]; ADVANCED_COLOR_HEADER_VEC4S] =
    [[0.0; 4]; ADVANCED_COLOR_HEADER_VEC4S];

/// 48-byte (`3 × vec4`) uniform payload matching `AdvancedColorGpuParams` in
/// `advanced_color_core.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub(crate) struct AdvancedColorGpuParams {
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) slice_count: u32,
    pub(crate) flags: u32,
    pub(crate) midpoint: f32,
    pub(crate) shadow_luma: f32,
    pub(crate) midtone_luma: f32,
    pub(crate) highlight_luma: f32,
    pub(crate) midtone_dir_a: f32,
    pub(crate) midtone_dir_b: f32,
    pub(crate) midtone_chroma_amp: f32,
    pub(crate) pad0: f32,
}

/// 48-byte (`3 × vec4`) storage element matching `AdvancedColorSliceGpu` in
/// `advanced_color_core.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, Pod, Zeroable)]
#[cfg_attr(not(frb_expand), derive(ShaderType))]
pub(crate) struct AdvancedColorSliceGpu {
    pub(crate) target_hue_deg: f32,
    pub(crate) target_chroma: f32,
    pub(crate) target_lightness: f32,
    pub(crate) smoothness_deg: f32,
    pub(crate) hue_shift_deg: f32,
    pub(crate) saturation_delta: f32,
    pub(crate) lightness_delta: f32,
    pub(crate) uniformity: f32,
    pub(crate) isolate_flag: u32,
    pub(crate) pad0: u32,
    pub(crate) pad1: u32,
    pub(crate) pad2: u32,
}

/// Byte size of one `AdvancedColorSliceGpu` entry in `advanced_color_core.tmpl.wgsl` (12 × 4B).
const ADVANCED_COLOR_SLICE_GPU_BYTES: usize = 48;

const _: () = assert!(
    size_of::<AdvancedColorGpuParams>()
        == size_of::<embedded::advanced_color_apply::AdvancedColorGpuParams>(),
    "AdvancedColorGpuParams size must match wgsl-tmpl reflection"
);
const _: () = assert!(
    size_of::<AdvancedColorGpuParams>() == ADVANCED_COLOR_HEADER_VEC4S * size_of::<[f32; 4]>(),
    "AdvancedColorGpuParams must pack losslessly into ADVANCED_COLOR_HEADER_VEC4S vec4<f32> words"
);
const _: () = assert!(
    size_of::<AdvancedColorSliceGpu>() == ADVANCED_COLOR_SLICE_GPU_BYTES,
    "AdvancedColorSliceGpu size must match 48-byte WGSL storage element layout"
);
const _: () = assert!(
    size_of::<AdvancedColorSliceGpu>() == ADVANCED_COLOR_SLICE_VEC4S * size_of::<[f32; 4]>(),
    "AdvancedColorSliceGpu must pack losslessly into ADVANCED_COLOR_SLICE_VEC4S vec4<f32> words"
);

/// Lazily compiled prebaked SPIR-V kernel slots for `advanced_color_apply.tmpl.wgsl`
/// (`HAS_SLICES = 0` for 3-way wheels only, `HAS_SLICES = 1` when targeted slices are active).
pub(crate) struct AdvancedColorKernels {
    slots: [OnceLock<Arc<dyn ComputeKernel>>; VARIANT_COUNT],
    compile_lock: Mutex<()>,
}

impl std::fmt::Debug for AdvancedColorKernels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdvancedColorKernels")
            .finish_non_exhaustive()
    }
}

impl AdvancedColorKernels {
    pub(crate) fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| OnceLock::new()),
            compile_lock: Mutex::new(()),
        }
    }

    pub(crate) fn kernel(
        &self,
        device: &dyn ComputeDevice,
        has_slices: bool,
    ) -> Result<&Arc<dyn ComputeKernel>> {
        let slot = &self.slots[usize::from(has_slices)];
        if let Some(k) = slot.get() {
            return Ok(k);
        }
        let _guard = self
            .compile_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(k) = slot.get() {
            return Ok(k);
        }
        let compiled = compile_tier1_advanced_color(device, has_slices)?;
        crate::shaders::mark_pipeline_cache_dirty();
        Ok(slot.get_or_init(|| compiled))
    }
}

/// Persistent GPU uniform + slice buffers attached to each pooled `CachedRgbScratchBuffers`.
pub(super) struct CachedAdvancedColorScratch {
    pub(super) active: bool,
    pub(super) params: AdvancedColorGpuParams,
    pub(super) params_buf: TypedBuffer<AdvancedColorGpuParams>,
    pub(super) slices_buf: Option<(usize, TypedBuffer<AdvancedColorSliceGpu>)>,
}

fn pack_advanced_color_payload(
    recipe: &FilmRecipe,
    (width, height): (u32, u32),
) -> Option<(AdvancedColorGpuParams, Vec<AdvancedColorSliceGpu>)> {
    let ctx = AdvancedColorContext::from_recipe_if_active(recipe)?;
    let mut flags = 0_u32;
    if ctx.three_way.active {
        flags |= ADV_FLAG_THREE_WAY;
    }
    if ctx.any_isolate {
        flags |= ADV_FLAG_ANY_ISOLATE;
    }
    if ctx.output_space == OutputColorSpace::DisplayP3 {
        flags |= ADV_FLAG_DISPLAY_P3;
    }
    let slice_count = u32::try_from(ctx.slices.len()).unwrap_or(u32::MAX);
    let params = AdvancedColorGpuParams {
        width,
        height,
        slice_count,
        flags,
        midpoint: ctx.three_way.midpoint,
        shadow_luma: ctx.three_way.shadow_luma,
        midtone_luma: ctx.three_way.midtone_luma,
        highlight_luma: ctx.three_way.highlight_luma,
        midtone_dir_a: ctx.three_way.midtone_dir[0],
        midtone_dir_b: ctx.three_way.midtone_dir[1],
        midtone_chroma_amp: ctx.three_way.midtone_chroma_amp,
        pad0: 0.0,
    };
    let slices: Vec<AdvancedColorSliceGpu> = ctx
        .slices
        .iter()
        .map(|s| AdvancedColorSliceGpu {
            target_hue_deg: s.target_hue_deg,
            target_chroma: s.target_chroma,
            target_lightness: s.target_lightness,
            smoothness_deg: s.smoothness_deg,
            hue_shift_deg: s.hue_shift_deg,
            saturation_delta: s.saturation_delta,
            lightness_delta: s.lightness_delta,
            uniformity: s.uniformity,
            isolate_flag: u32::from(s.isolate_range_preview),
            pad0: 0,
            pad1: 0,
            pad2: 0,
        })
        .collect();
    Some((params, slices))
}

/// Packs `recipe`'s 3-way `OKab` color balance wheels and unbounded targeted `OKLCH` slices into
/// contiguous `vec4<f32>` words matching `adv_color_words` in texture-mode `film_grade_image.tmpl.wgsl`.
///
/// Returns [`INACTIVE_ADVANCED_COLOR_WORDS`] (`3 × vec4<f32> = 48 B`, `flags == 0 && slice_count == 0`)
/// when `recipe` has no active advanced-color edits.
#[must_use]
pub fn pack_advanced_color_words(recipe: &FilmRecipe) -> Vec<[f32; 4]> {
    let Some((params, slices)) = pack_advanced_color_payload(recipe, (0, 0)) else {
        return INACTIVE_ADVANCED_COLOR_WORDS.to_vec();
    };
    let mut words = Vec::with_capacity(
        ADVANCED_COLOR_HEADER_VEC4S + slices.len().saturating_mul(ADVANCED_COLOR_SLICE_VEC4S),
    );
    words.extend_from_slice(bytemuck::cast_slice(std::slice::from_ref(&params)));
    if !slices.is_empty() {
        words.extend_from_slice(bytemuck::cast_slice(&slices));
    }
    words
}

impl FilmicComputePipeline {
    /// Updates or allocates `slot` for `advanced_color_apply.tmpl.wgsl`. Returns `Ok(true)` when a
    /// buffer handle was newly allocated or grown so pooled command streams can be invalidated.
    pub(super) fn prepare_advanced_color_scratch_slot(
        &self,
        slot: &mut Option<CachedAdvancedColorScratch>,
        dims: (u32, u32),
        recipe: &FilmRecipe,
    ) -> Result<bool> {
        let Some((params, slices)) = pack_advanced_color_payload(recipe, dims) else {
            if let Some(existing) = slot.as_mut() {
                existing.active = false;
            }
            return Ok(false);
        };
        let mut buffers_changed = false;
        if let Some(existing) = slot.as_mut() {
            existing.active = true;
            existing.params = params;
            existing.params_buf.write(&[params])?;
        } else {
            let params_buf =
                TypedBuffer::<AdvancedColorGpuParams>::uniform_from(&self.device, &[params])?;
            *slot = Some(CachedAdvancedColorScratch {
                active: true,
                params,
                params_buf,
                slices_buf: None,
            });
            buffers_changed = true;
        }
        if !slices.is_empty()
            && let Some(existing) = slot.as_mut()
        {
            let need = slices.len();
            if existing
                .slices_buf
                .as_ref()
                .is_none_or(|(cap, _)| *cap < need)
            {
                let buf =
                    TypedBuffer::<AdvancedColorSliceGpu>::storage_from(&self.device, &slices)?;
                existing.slices_buf = Some((need, buf));
                buffers_changed = true;
            } else if let Some((_, ref buf)) = existing.slices_buf {
                buf.write_with(|dst| dst[..need].copy_from_slice(&slices))?;
            }
        }
        Ok(buffers_changed)
    }

    pub(super) fn record_advanced_color_in_place(
        &self,
        stream: &mut CommandStream,
        (width, height): (u32, u32),
        output_buf: &TypedBuffer<RgbaPixel>,
        adv: &CachedAdvancedColorScratch,
    ) -> Result<()> {
        if !adv.active || width == 0 || height == 0 {
            return Ok(());
        }
        if adv.params.width != width || adv.params.height != height {
            let updated = AdvancedColorGpuParams {
                width,
                height,
                ..adv.params
            };
            adv.params_buf.write(&[updated])?;
        }
        stream.barrier_compute()?;
        let has_slices = adv.params.slice_count > 0;
        let kernel = self
            .advanced_color_kernels
            .kernel(self.device.as_ref(), has_slices)?;
        let grid = kernel.grid(width, height);
        if has_slices {
            let Some((_, ref slices_buf)) = adv.slices_buf else {
                return Err(DeviceError::Backend {
                    message: "advanced_color_apply slices_buf missing when slice_count > 0"
                        .to_owned(),
                });
            };
            stream.dispatch(
                kernel.as_ref(),
                grid,
                &[output_buf, &adv.params_buf, slices_buf],
            )
        } else {
            stream.dispatch(kernel.as_ref(), grid, &[output_buf, &adv.params_buf])
        }
    }

    /// Runs `advanced_color_apply.tmpl.wgsl` directly on an unquantized 32-bit `f32` RGB plane
    /// (`width × height`) in `recipe.color_space`, preserving extended HDR values (`> 1.0`) and
    /// sanitizing non-finite samples identically to `apply_advanced_color_to_rgb_f32_in_place`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/buffer length are invalid or GPU execution fails.
    pub fn apply_advanced_color_f32_gpu(
        &self,
        pixels: &[[f32; crate::constants::RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
    ) -> Result<Vec<[f32; crate::constants::RGB_CHANNELS]>> {
        Self::ensure_positive_dimensions(width, height)?;
        let count = Self::calculate_pixel_count(width, height)?;
        if pixels.len() < count {
            return Err(DeviceError::Backend {
                message: format!(
                    "apply_advanced_color_f32_gpu plane too short: {} px for {width}x{height} (need {count})",
                    pixels.len()
                ),
            });
        }
        let mut slot = None;
        let _changed =
            self.prepare_advanced_color_scratch_slot(&mut slot, (width, height), recipe)?;
        let Some(adv) = slot.as_ref().filter(|s| s.active) else {
            return Ok(pixels[..count].to_vec());
        };
        let rgba: Vec<RgbaPixel> = pixels[..count]
            .iter()
            .map(|&[r, g, b]| [r, g, b, 1.0])
            .collect();
        let buf = TypedBuffer::<RgbaPixel>::storage_from(&self.device, &rgba)?;
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        self.record_advanced_color_in_place(&mut stream, (width, height), &buf, adv)?;
        self.submit_ephemeral_stream(stream)?;
        let mut out = Vec::with_capacity(count);
        buf.with_slice(|src| {
            for px in &src[..count] {
                out.push([px[0], px[1], px[2]]);
            }
        })?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        color_science::apply_advanced_color_to_rgb_f32_in_place,
        constants::RGB_CHANNELS,
        cpu_reference::cpu_grade_rgb_reference,
        recipe::{ColorBalanceThreeWay, TargetedColorSlice},
    };

    const PARITY_W: u32 = 32;
    const PARITY_H: u32 = 24;
    /// Sub-0.2-LSB float parity tolerance (`0.0005 * 255 ≈ 0.13` LSB) accounting for
    /// 16-iteration `OKLab` gamut-ray bisection (`2^-16 ≈ 1.53e-5`) and `fast_srgb_oetf_unit_f32`.
    const MAX_GPU_CPU_F32_DIFF: f32 = 5.0e-4;
    const MAX_GPU_CPU_U8_DIFF: u8 = 1;

    fn build_wheels_only_recipe(space: OutputColorSpace) -> FilmRecipe {
        FilmRecipe {
            color_space: space,
            grain_amount: 0.0,
            color_balance_three_way: ColorBalanceThreeWay {
                midtone_hue_deg: 38.0,
                midtone_saturation: 0.34,
                shadow_luma: -0.07,
                midtone_luma: 0.05,
                highlight_luma: 0.04,
            },
            ..FilmRecipe::default()
        }
    }

    fn build_wheels_and_slices_recipe(space: OutputColorSpace, isolate: bool) -> FilmRecipe {
        let mut recipe = build_wheels_only_recipe(space);
        recipe.color_slices.push(TargetedColorSlice {
            target_hue_deg: 42.0,
            target_chroma: 0.10,
            target_lightness: 0.55,
            smoothness_deg: 60.0,
            hue_shift_deg: 14.0,
            saturation_delta: 0.25,
            lightness_delta: 0.08,
            uniformity: 0.20,
            isolate_range_preview: isolate,
        });
        recipe
    }

    fn run_gpu_advanced_color_on_f32(
        pipeline: &FilmicComputePipeline,
        pixels: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
    ) -> Vec<[f32; RGB_CHANNELS]> {
        let rgba: Vec<RgbaPixel> = pixels.iter().map(|&[r, g, b]| [r, g, b, 1.0]).collect();
        let buf = TypedBuffer::<RgbaPixel>::storage_from(&pipeline.device, &rgba)
            .expect("allocate test RGBA buffer");
        let mut slot = None;
        let _changed = pipeline
            .prepare_advanced_color_scratch_slot(&mut slot, (width, height), recipe)
            .expect("prepare advanced color scratch");
        let adv = slot.as_ref().expect("active advanced color scratch");
        let mut stream = pipeline.acquire_recording_stream().expect("stream");
        pipeline
            .record_advanced_color_in_place(&mut stream, (width, height), &buf, adv)
            .expect("record advanced color");
        pipeline.submit_and_return_stream(stream).expect("submit");
        let mut out = Vec::with_capacity(pixels.len());
        buf.with_slice(|src| {
            for px in src {
                out.push([px[0], px[1], px[2]]);
            }
        })
        .expect("readback");
        out
    }

    #[test]
    fn advanced_color_gpu_matches_cpu_f32_across_srgb_p3_wheels_slices_and_isolate() {
        let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
            return;
        };
        let count = (PARITY_W * PARITY_H) as usize;
        let base: Vec<[f32; RGB_CHANNELS]> = (0..count)
            .map(|i| {
                let x = f32::from(u16::try_from(i % (PARITY_W as usize)).expect("x"))
                    / f32::from(u16::try_from(PARITY_W - 1).expect("w"));
                let y = f32::from(u16::try_from(i / (PARITY_W as usize)).expect("y"))
                    / f32::from(u16::try_from(PARITY_H - 1).expect("h"));
                [
                    (0.04 + 0.90 * x).clamp(0.0, 1.0),
                    (0.06 + 0.84 * y).clamp(0.0, 1.0),
                    (0.08 + 0.80 * (1.0 - x * 0.5 - y * 0.5)).clamp(0.0, 1.0),
                ]
            })
            .collect();

        let cases = [
            build_wheels_only_recipe(OutputColorSpace::Srgb),
            build_wheels_only_recipe(OutputColorSpace::DisplayP3),
            build_wheels_and_slices_recipe(OutputColorSpace::Srgb, false),
            build_wheels_and_slices_recipe(OutputColorSpace::DisplayP3, false),
            build_wheels_and_slices_recipe(OutputColorSpace::Srgb, true),
        ];

        for recipe in &cases {
            let mut cpu = base.clone();
            apply_advanced_color_to_rgb_f32_in_place(&mut cpu, recipe);
            let gpu = run_gpu_advanced_color_on_f32(&pipeline, &base, PARITY_W, PARITY_H, recipe);
            let mut max_diff = 0.0_f32;
            for (c, g) in cpu.iter().zip(gpu.iter()) {
                for ch in 0..RGB_CHANNELS {
                    max_diff = max_diff.max((c[ch] - g[ch]).abs());
                }
            }
            assert!(
                max_diff <= MAX_GPU_CPU_F32_DIFF,
                "GPU advanced_color_apply diverged from CPU (space={:?}, slices={}): max_diff={max_diff:.6}",
                recipe.color_space,
                recipe.color_slices.len()
            );
        }
    }

    #[test]
    fn gpu_and_cpu_rgb_pipeline_apply_advanced_color_before_single_tpdf_dither() {
        let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() else {
            return;
        };
        let recipe = build_wheels_and_slices_recipe(OutputColorSpace::Srgb, false);
        let mut src_rgb = Vec::with_capacity((PARITY_W * PARITY_H) as usize * RGB_CHANNELS);
        for y in 0..PARITY_H {
            for x in 0..PARITY_W {
                let r = u8::try_from((x * 240) / (PARITY_W - 1)).expect("r");
                let g = u8::try_from((y * 230) / (PARITY_H - 1)).expect("g");
                let b = u8::try_from(((x + y) * 180) / (PARITY_W + PARITY_H - 2)).expect("b");
                src_rgb.extend_from_slice(&[r, g, b]);
            }
        }
        let gpu_out = pipeline
            .process_rgb(&src_rgb, PARITY_W, PARITY_H, &recipe.for_rgb_input(), None)
            .expect("GPU process_rgb with advanced color");
        let cpu_out =
            cpu_grade_rgb_reference(&src_rgb, PARITY_W, PARITY_H, &recipe.for_rgb_input(), None);
        let max_u8_diff = gpu_out
            .iter()
            .zip(cpu_out.iter())
            .map(|(&g, &c)| g.abs_diff(c))
            .max()
            .unwrap_or(0);
        assert!(
            max_u8_diff <= MAX_GPU_CPU_U8_DIFF,
            "GPU vs CPU single-dither advanced_color parity exceeded {MAX_GPU_CPU_U8_DIFF} LSB: got {max_u8_diff}"
        );
    }
}
