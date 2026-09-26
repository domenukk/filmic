//! Cross-platform `gpu-compute` + `wgsl-tmpl` compute kernel suite and execution pipeline for `filmic_engine`.
//!
//! Compiles and executes all 6 Filmic compute shaders (`bayer_denoise`, `demosaic`,
//! `passthrough`, `blur`, `blur_buffer`, `film_grade_image`) against both:
//! - [`gpu_compute::vulkan::Context`] (`VulkanFilmicKernels`, using hardware `Image2D`/`Image3D`/`Sampler` bindings), and
//! - Any [`gpu_compute::ComputeDevice`] (`FilmicKernels` / `FilmicComputePipeline`, including `wgpu` on `wasm32-unknown-unknown`).

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
};

use gpu_compute::{
    CommandStream, ComputeDevice, ComputeKernel, DeviceError, KernelId, Result, TypedBuffer,
    layout::ShaderType,
};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use crate::{recipe::FilmRecipe, shaders::shader_bindings::embedded};

/// RGBA 32-bit float pixel (`[R, G, B, A]`) matching `alias RgbaPixel = vec4<f32>` in WGSL shaders.
pub type RgbaPixel = [f32; 4];

/// Cache key identifying a specialized `film_grade_image` pipeline variant.
#[derive(Hash, Eq, PartialEq, Clone, Copy, Debug)]
pub struct PipelineKey {
    pub log_mode: i32,
    pub lut_enabled: bool,
    pub tonemap_mode: i32,
    pub is_raw: i32,
}

/// Shared push constants struct matching `src/shaders/include/push_constants.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable, ShaderType)]
pub struct PushConstants {
    pub curves_midpoint: f32,
    pub vignette_amount: f32,
    pub grain_amount: f32,
    pub light_leak_intensity: f32,
    pub hdr_intensity: f32,
    pub shadow_lift: f32,
    pub highlight_rolloff: f32,
    pub width: f32,
    pub height: f32,
    pub peaking_sensitivity: f32,
    pub packed_flags: u32,
    pub time: f32,
    pub exposure_compensation: f32,
    pub temperature: f32,
    pub tint: f32,
    pub saturation: f32,
    pub contrast: f32,
    pub clarity: f32,
    pub sharpening: f32,
    pub denoise_chroma: f32,
    pub denoise_luma: f32,
    pub halation_amount: f32,
    pub grain_roughness: f32,
    pub grain_color_correlation: f32,
    pub chromatic_aberration_amount: f32,
    pub lens_distortion_amount: f32,
    pub black_level: f32,

    // Per-channel tone curves
    pub curves_toe_r: f32,
    pub curves_toe_g: f32,
    pub curves_toe_b: f32,
    pub curves_shoulder_r: f32,
    pub curves_shoulder_g: f32,
    pub curves_shoulder_b: f32,

    // HSL selective color — saturation adjustments
    pub hsl_sat_reds: f32,
    pub hsl_sat_oranges: f32,
    pub hsl_sat_yellows: f32,
    pub hsl_sat_greens: f32,
    pub hsl_sat_cyans: f32,
    pub hsl_sat_blues: f32,
    pub hsl_sat_purples: f32,
    pub hsl_sat_magentas: f32,

    // HSL selective color — luminance adjustments
    pub hsl_lum_reds: f32,
    pub hsl_lum_oranges: f32,
    pub hsl_lum_yellows: f32,
    pub hsl_lum_greens: f32,
    pub hsl_lum_cyans: f32,
    pub hsl_lum_blues: f32,
    pub hsl_lum_purples: f32,
    pub hsl_lum_magentas: f32,

    // Split toning
    pub split_shadow_hue: f32,
    pub split_shadow_saturation: f32,
    pub split_highlight_hue: f32,
    pub split_highlight_saturation: f32,
    pub split_balance: f32,

    pub dpc_threshold: f32,
    pub gic_threshold: f32,
    pub lens_shading_r: f32,
    pub lens_shading_g: f32,
    pub lens_shading_b: f32,
    pub local_tonemap_strength: f32,
}

impl PushConstants {
    const FLAG_MASK_1BIT: u32 = 0b1;
    const FLAG_MASK_2BIT: u32 = 0b11;

    const FLAG_SHIFT_ZEBRA: u32 = 2;
    const FLAG_SHIFT_LOG_MODE: u32 = 3;
    const FLAG_SHIFT_LUT_ENABLED: u32 = 5;
    const FLAG_SHIFT_TONEMAP_MODE: u32 = 6;
    const FLAG_SHIFT_IS_RAW: u32 = 8;
    const FLAG_SHIFT_FALSE_COLOR: u32 = 9;
    const FLAG_SHIFT_WAVEFORM: u32 = 10;

    /// Packs the 8 integer mode/boolean flags into a single 32-bit word (`packed_flags`)
    /// so that `size_of::<PushConstants>() == 248 <= 256` bytes.
    #[must_use]
    #[allow(
        clippy::fn_params_excessive_bools,
        clippy::too_many_arguments,
        clippy::cast_sign_loss
    )]
    pub const fn pack_flags(
        peaking_color: i32,
        zebra_stripes_enabled: bool,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
        false_color_enabled: bool,
        waveform_enabled: bool,
    ) -> u32 {
        ((peaking_color as u32) & Self::FLAG_MASK_2BIT)
            | ((zebra_stripes_enabled as u32) << Self::FLAG_SHIFT_ZEBRA)
            | (((log_mode as u32) & Self::FLAG_MASK_2BIT) << Self::FLAG_SHIFT_LOG_MODE)
            | ((lut_enabled as u32) << Self::FLAG_SHIFT_LUT_ENABLED)
            | (((tonemap_mode as u32) & Self::FLAG_MASK_2BIT) << Self::FLAG_SHIFT_TONEMAP_MODE)
            | (((is_raw as u32) & Self::FLAG_MASK_1BIT) << Self::FLAG_SHIFT_IS_RAW)
            | ((false_color_enabled as u32) << Self::FLAG_SHIFT_FALSE_COLOR)
            | ((waveform_enabled as u32) << Self::FLAG_SHIFT_WAVEFORM)
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub const fn peaking_color(&self) -> i32 {
        (self.packed_flags & Self::FLAG_MASK_2BIT) as i32
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub const fn zebra_stripes_enabled(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_ZEBRA) & Self::FLAG_MASK_1BIT) as i32
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub const fn log_mode(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_LOG_MODE) & Self::FLAG_MASK_2BIT) as i32
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub const fn lut_enabled(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_LUT_ENABLED) & Self::FLAG_MASK_1BIT) as i32
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub const fn tonemap_mode(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_TONEMAP_MODE) & Self::FLAG_MASK_2BIT) as i32
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub const fn is_raw(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_IS_RAW) & Self::FLAG_MASK_1BIT) as i32
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub const fn false_color_enabled(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_FALSE_COLOR) & Self::FLAG_MASK_1BIT) as i32
    }

    #[must_use]
    #[allow(clippy::cast_possible_wrap)]
    pub const fn waveform_enabled(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_WAVEFORM) & Self::FLAG_MASK_1BIT) as i32
    }
}

impl Default for PushConstants {
    fn default() -> Self {
        Self {
            curves_midpoint: 0.5,
            vignette_amount: 0.0,
            grain_amount: 0.0,
            light_leak_intensity: 0.0,
            hdr_intensity: 0.0,
            shadow_lift: 0.0,
            highlight_rolloff: 0.0,
            width: 0.0,
            height: 0.0,
            peaking_sensitivity: 0.0,
            packed_flags: Self::pack_flags(0, false, 0, false, 0, 1, false, false),
            time: 0.0,
            exposure_compensation: 0.0,
            temperature: 5500.0,
            tint: 0.0,
            saturation: 1.0,
            contrast: 1.0,
            clarity: 0.0,
            sharpening: 0.0,
            denoise_chroma: 0.0,
            denoise_luma: 0.0,
            halation_amount: 0.0,
            grain_roughness: 1.0,
            grain_color_correlation: 1.0,
            chromatic_aberration_amount: 0.0,
            lens_distortion_amount: 0.0,
            black_level: 0.0,

            curves_toe_r: 0.0,
            curves_toe_g: 0.0,
            curves_toe_b: 0.0,
            curves_shoulder_r: 0.0,
            curves_shoulder_g: 0.0,
            curves_shoulder_b: 0.0,

            hsl_sat_reds: 0.0,
            hsl_sat_oranges: 0.0,
            hsl_sat_yellows: 0.0,
            hsl_sat_greens: 0.0,
            hsl_sat_cyans: 0.0,
            hsl_sat_blues: 0.0,
            hsl_sat_purples: 0.0,
            hsl_sat_magentas: 0.0,

            hsl_lum_reds: 0.0,
            hsl_lum_oranges: 0.0,
            hsl_lum_yellows: 0.0,
            hsl_lum_greens: 0.0,
            hsl_lum_cyans: 0.0,
            hsl_lum_blues: 0.0,
            hsl_lum_purples: 0.0,
            hsl_lum_magentas: 0.0,

            split_shadow_hue: 0.0,
            split_shadow_saturation: 0.0,
            split_highlight_hue: 0.0,
            split_highlight_saturation: 0.0,
            split_balance: 0.0,

            dpc_threshold: 0.1,
            gic_threshold: 0.1,
            lens_shading_r: 0.0,
            lens_shading_g: 0.0,
            lens_shading_b: 0.0,
            local_tonemap_strength: 0.0,
        }
    }
}

/// Builds a [`PushConstants`] struct from the current image dimensions, recipe, and LUT state.
#[must_use]
pub fn create_push_constants(
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    time: f32,
    lut_enabled: bool,
) -> PushConstants {
    #[allow(clippy::cast_precision_loss)]
    let width_f32 = width as f32;
    #[allow(clippy::cast_precision_loss)]
    let height_f32 = height as f32;
    PushConstants {
        curves_midpoint: recipe.curves_midpoint,
        vignette_amount: recipe.vignette_amount,
        grain_amount: recipe.grain_amount,
        light_leak_intensity: recipe.light_leak_intensity,
        hdr_intensity: recipe.hdr_intensity,
        shadow_lift: recipe.shadow_lift,
        highlight_rolloff: recipe.highlight_rolloff,
        width: width_f32,
        height: height_f32,
        peaking_sensitivity: recipe.peaking_sensitivity,
        packed_flags: PushConstants::pack_flags(
            recipe.peaking_color,
            recipe.zebra_stripes_enabled,
            recipe.log_mode,
            lut_enabled,
            recipe.tonemap_mode,
            recipe.is_raw,
            recipe.false_color_enabled,
            recipe.waveform_enabled,
        ),
        time,
        exposure_compensation: recipe.exposure_compensation,
        temperature: recipe.temperature,
        tint: recipe.tint,
        saturation: recipe.saturation,
        contrast: recipe.contrast,
        clarity: recipe.clarity,
        sharpening: recipe.sharpening,
        denoise_chroma: recipe.denoise_chroma,
        denoise_luma: recipe.denoise_luma,
        halation_amount: recipe.halation_amount,
        grain_roughness: recipe.grain_roughness,
        grain_color_correlation: recipe.grain_color_correlation,
        chromatic_aberration_amount: recipe.chromatic_aberration_amount,
        lens_distortion_amount: recipe.lens_distortion_amount,
        black_level: recipe.black_level,

        curves_toe_r: recipe.curves_toe_r,
        curves_toe_g: recipe.curves_toe_g,
        curves_toe_b: recipe.curves_toe_b,
        curves_shoulder_r: recipe.curves_shoulder_r,
        curves_shoulder_g: recipe.curves_shoulder_g,
        curves_shoulder_b: recipe.curves_shoulder_b,

        hsl_sat_reds: recipe.hsl_sat_reds,
        hsl_sat_oranges: recipe.hsl_sat_oranges,
        hsl_sat_yellows: recipe.hsl_sat_yellows,
        hsl_sat_greens: recipe.hsl_sat_greens,
        hsl_sat_cyans: recipe.hsl_sat_cyans,
        hsl_sat_blues: recipe.hsl_sat_blues,
        hsl_sat_purples: recipe.hsl_sat_purples,
        hsl_sat_magentas: recipe.hsl_sat_magentas,

        hsl_lum_reds: recipe.hsl_lum_reds,
        hsl_lum_oranges: recipe.hsl_lum_oranges,
        hsl_lum_yellows: recipe.hsl_lum_yellows,
        hsl_lum_greens: recipe.hsl_lum_greens,
        hsl_lum_cyans: recipe.hsl_lum_cyans,
        hsl_lum_blues: recipe.hsl_lum_blues,
        hsl_lum_purples: recipe.hsl_lum_purples,
        hsl_lum_magentas: recipe.hsl_lum_magentas,

        split_shadow_hue: recipe.split_shadow_hue,
        split_shadow_saturation: recipe.split_shadow_saturation,
        split_highlight_hue: recipe.split_highlight_hue,
        split_highlight_saturation: recipe.split_highlight_saturation,
        split_balance: recipe.split_balance,

        dpc_threshold: recipe.dpc_threshold,
        gic_threshold: recipe.gic_threshold,
        lens_shading_r: recipe.lens_shading_r,
        lens_shading_g: recipe.lens_shading_g,
        lens_shading_b: recipe.lens_shading_b,
        local_tonemap_strength: recipe.local_tonemap_strength,
    }
}

/// Separable Gaussian blur push constants matching `src/shaders/include/blur_common.tmpl.wgsl`.
#[repr(C)]
#[derive(Copy, Clone, Debug, bytemuck::Pod, bytemuck::Zeroable, ShaderType)]
pub struct BlurPushConstants {
    pub width: f32,
    pub height: f32,
    pub direction_x: i32,
    pub direction_y: i32,
}

/// Film simulation uniform buffer matching `struct FilmSimUniforms` in `film_grade_image.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable, ShaderType)]
pub struct FilmSimUniforms {
    pub color_matrix: [f32; 16],
    pub saturation: f32,
    _pad: [f32; 3],
}

impl FilmSimUniforms {
    /// Constructs [`FilmSimUniforms`] from a flat 16-element column-major 4×4 matrix and saturation.
    #[must_use]
    pub const fn from_matrix(color_matrix: [f32; 16], saturation: f32) -> Self {
        Self {
            color_matrix,
            saturation,
            _pad: [0.0; 3],
        }
    }
}

impl Default for FilmSimUniforms {
    fn default() -> Self {
        Self::from_matrix(
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
            1.0,
        )
    }
}

const _: () = {
    embedded::bayer_denoise::assert_push_constants::<PushConstants>();
    embedded::demosaic::assert_push_constants::<PushConstants>();
    embedded::passthrough::assert_push_constants::<PushConstants>();
    embedded::blur::assert_push_constants::<BlurPushConstants>();
    embedded::blur_buffer::assert_push_constants::<BlurPushConstants>();
    embedded::film_grade_image::assert_push_constants::<PushConstants>();
};

const U8_MAX_F32: f32 = 255.0;
const U16_MAX_F32: f32 = 65535.0;
const OPAQUE_ALPHA: f32 = 1.0;
const RGB_CHANNELS: usize = 3;
const RGBA_CHANNELS: usize = 4;

const F16_SIGN_MASK: u16 = 0x8000;
const F16_SIGN_SHIFT: u32 = 16;
const F16_EXP_SHIFT: u16 = 10;
const F16_EXP_MASK: u16 = 0x1F;
const F16_MANTISSA_MASK: u16 = 0x03FF;
const F16_MANTISSA_MASK_U32: u32 = 0x03FF;
const F16_SUBNORMAL_SHIFT_OFFSET: u32 = 21;
const F16_EXP_BIAS_DIFF: u32 = 112; // 127 - 15
const F32_EXP_SHIFT: u32 = 23;
const F32_MANTISSA_SHIFT: u32 = 13;
const F32_INF_EXP_BITS: u32 = 0x7F80_0000;

/// Populates a slice of `f32` Bayer pixels in-place from 8-bit or 16-bit LE raw bytes.
pub fn fill_bayer_floats(dst: &mut [f32], raw_bytes: &[u8], is_16bit: bool) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if is_16bit {
            dst.par_iter_mut()
                .zip(raw_bytes.par_chunks_exact(2))
                .for_each(|(out, c)| {
                    *out = f32::from(u16::from_le_bytes([c[0], c[1]])) / U16_MAX_F32;
                });
        } else {
            dst.par_iter_mut()
                .zip(raw_bytes.par_iter())
                .for_each(|(out, &b)| {
                    *out = f32::from(b) / U8_MAX_F32;
                });
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        if is_16bit {
            for (out, c) in dst.iter_mut().zip(raw_bytes.chunks_exact(2)) {
                *out = f32::from(u16::from_le_bytes([c[0], c[1]])) / U16_MAX_F32;
            }
        } else {
            for (out, &b) in dst.iter_mut().zip(raw_bytes.iter()) {
                *out = f32::from(b) / U8_MAX_F32;
            }
        }
    }
}

/// Populates a slice of [`RgbaPixel`] (`[f32; 4]`) pixels in-place from 8-bit RGB bytes.
pub fn fill_rgb_floats(dst: &mut [RgbaPixel], rgb_bytes: &[u8]) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        dst.par_iter_mut()
            .zip(rgb_bytes.par_chunks_exact(RGB_CHANNELS))
            .for_each(|(out, rgb)| {
                *out = [
                    f32::from(rgb[0]) / U8_MAX_F32,
                    f32::from(rgb[1]) / U8_MAX_F32,
                    f32::from(rgb[2]) / U8_MAX_F32,
                    OPAQUE_ALPHA,
                ];
            });
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (out, rgb) in dst.iter_mut().zip(rgb_bytes.chunks_exact(RGB_CHANNELS)) {
            *out = [
                f32::from(rgb[0]) / U8_MAX_F32,
                f32::from(rgb[1]) / U8_MAX_F32,
                f32::from(rgb[2]) / U8_MAX_F32,
                OPAQUE_ALPHA,
            ];
        }
    }
}

/// Converts [`RgbaPixel`] (`[f32; 4]`) pixels in `[0.0, 1.0]` into 8-bit sRGB `Vec<u8>`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn rgba_f32_to_srgb8(pixels: &[RgbaPixel]) -> Vec<u8> {
    let mut srgb = vec![0u8; pixels.len() * RGB_CHANNELS];
    #[cfg(not(target_arch = "wasm32"))]
    {
        srgb.par_chunks_exact_mut(RGB_CHANNELS)
            .zip(pixels.par_iter())
            .for_each(|(dst, rgba)| {
                dst[0] = (rgba[0].clamp(0.0, 1.0) * U8_MAX_F32) as u8;
                dst[1] = (rgba[1].clamp(0.0, 1.0) * U8_MAX_F32) as u8;
                dst[2] = (rgba[2].clamp(0.0, 1.0) * U8_MAX_F32) as u8;
            });
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (dst, rgba) in srgb.chunks_exact_mut(RGB_CHANNELS).zip(pixels.iter()) {
            dst[0] = (rgba[0].clamp(0.0, 1.0) * U8_MAX_F32) as u8;
            dst[1] = (rgba[1].clamp(0.0, 1.0) * U8_MAX_F32) as u8;
            dst[2] = (rgba[2].clamp(0.0, 1.0) * U8_MAX_F32) as u8;
        }
    }
    srgb
}

#[inline]
#[must_use]
pub fn f16_to_f32(h: u16) -> f32 {
    let s = u32::from(h & F16_SIGN_MASK) << F16_SIGN_SHIFT;
    let e = u32::from((h >> F16_EXP_SHIFT) & F16_EXP_MASK);
    let m = u32::from(h & F16_MANTISSA_MASK);
    let bits = if e == 0 {
        if m == 0 {
            s
        } else {
            let shift = m.leading_zeros() - F16_SUBNORMAL_SHIFT_OFFSET;
            let m_norm = (m << shift) & F16_MANTISSA_MASK_U32;
            let e_norm = F16_EXP_BIAS_DIFF + 1 - shift;
            s | (e_norm << F32_EXP_SHIFT) | (m_norm << F32_MANTISSA_SHIFT)
        }
    } else if e == u32::from(F16_EXP_MASK) {
        s | F32_INF_EXP_BITS | (m << F32_MANTISSA_SHIFT)
    } else {
        s | ((e + F16_EXP_BIAS_DIFF) << F32_EXP_SHIFT) | (m << F32_MANTISSA_SHIFT)
    };
    f32::from_bits(bits)
}

/// Converts RGBA `f16` (`u16` bit-pattern) pixels in `[0.0, 1.0]` into 8-bit sRGB `Vec<u8>`.
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn rgba_f16_to_srgb8(raw_halves: &[u16], pixel_count: usize) -> Vec<u8> {
    let mut srgb = vec![0u8; pixel_count * RGB_CHANNELS];
    #[cfg(not(target_arch = "wasm32"))]
    {
        srgb.par_chunks_exact_mut(RGB_CHANNELS)
            .zip(raw_halves.par_chunks_exact(RGBA_CHANNELS))
            .for_each(|(dst, chunk)| {
                let r = f16_to_f32(chunk[0]);
                let g = f16_to_f32(chunk[1]);
                let b = f16_to_f32(chunk[2]);
                dst[0] = (r.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
                dst[1] = (g.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
                dst[2] = (b.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
            });
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (dst, chunk) in srgb
            .chunks_exact_mut(RGB_CHANNELS)
            .zip(raw_halves.chunks_exact(RGBA_CHANNELS))
        {
            let r = f16_to_f32(chunk[0]);
            let g = f16_to_f32(chunk[1]);
            let b = f16_to_f32(chunk[2]);
            dst[0] = (r.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
            dst[1] = (g.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
            dst[2] = (b.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
        }
    }
    srgb
}

/// Returns the active [`wgsl_tmpl::TargetDialect`] for `device`.
#[must_use]
pub fn dialect_for_device(device: &dyn ComputeDevice) -> wgsl_tmpl::TargetDialect {
    device.target_dialect()
}

/// Expands a standalone `.tmpl.wgsl` source with all shared `include/` fragments for `dialect`.
///
/// # Errors
///
/// Returns a [`wgsl_tmpl::Error`] if template expansion fails.
pub fn expand_shader_for_dialect(
    source: &'static str,
    dialect: wgsl_tmpl::TargetDialect,
) -> wgsl_tmpl::Result<wgsl_tmpl::ExpandedShader> {
    wgsl_tmpl::Template::new(source)
        .include_all(embedded::FRAGMENTS.iter().copied())
        .expand_for(dialect)
}

/// Pre-compiled `gpu-compute` kernels for the entire Filmic image processing pipeline.
#[derive(Debug, Clone)]
pub struct FilmicKernels {
    /// Bilateral 5×5 (9×9 span) same-phase Bayer denoiser (`bayer_denoise.tmpl.wgsl`).
    pub bayer_denoise: Arc<dyn ComputeKernel>,
    /// Malvar-He-Cutler 5×5 gradient-corrected demosaicing (`demosaic.tmpl.wgsl`).
    pub demosaic: Arc<dyn ComputeKernel>,
    /// Linear float buffer to storage image/buffer passthrough (`passthrough.tmpl.wgsl`).
    pub passthrough: Arc<dyn ComputeKernel>,
    /// Separable 5-tap Gaussian blur for storage textures (`blur.tmpl.wgsl`).
    pub blur: Arc<dyn ComputeKernel>,
    /// Separable 5-tap Gaussian blur for float4 storage buffers (`blur_buffer.tmpl.wgsl`).
    pub blur_buffer: Arc<dyn ComputeKernel>,
    /// Main film grading compute pipeline (`film_grade_image.tmpl.wgsl`, capture variant).
    pub film_grade_capture: Arc<dyn ComputeKernel>,
    /// Main film grading compute pipeline (`film_grade_image.tmpl.wgsl`, preview variant).
    pub film_grade_preview: Arc<dyn ComputeKernel>,
}

impl FilmicKernels {
    /// Compiles all 6 Filmic compute kernels (including both capture and preview grading variants)
    /// against `device` using the target-appropriate [`wgsl_tmpl::TargetDialect`].
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if shader expansion or pipeline compilation fails.
    pub fn compile(device: &dyn ComputeDevice) -> Result<Self> {
        Self::compile_with_mode(device, false)
    }

    /// Compiles all Filmic compute kernels in storage-buffer mode (`BUFFER_MODE = true`)
    /// so they can execute on any [`ComputeDevice`] (including `WgpuDevice` on `wasm32`)
    /// without requiring backend-specific image/sampler handles.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if shader expansion or pipeline compilation fails.
    pub fn compile_buffer_mode(device: &dyn ComputeDevice) -> Result<Self> {
        Self::compile_with_mode(device, true)
    }

    fn compile_with_mode(device: &dyn ComputeDevice, buffer_mode: bool) -> Result<Self> {
        let bayer_denoise = device.compile_template(
            KernelId("bayer_denoise"),
            &embedded::bayer_denoise::Params {}.template(),
        )?;
        let demosaic = device.compile_template(
            KernelId("demosaic"),
            &embedded::demosaic::Params { buffer_mode }.template(),
        )?;
        let passthrough = device.compile_template(
            KernelId("passthrough"),
            &embedded::passthrough::Params { buffer_mode }.template(),
        )?;
        let blur_buffer = device.compile_template(
            KernelId("blur_buffer"),
            &embedded::blur_buffer::Params {}.template(),
        )?;
        let blur = if buffer_mode {
            Arc::clone(&blur_buffer)
        } else {
            device.compile_template(KernelId("blur"), &embedded::blur::Params {}.template())?
        };
        let capture_params = embedded::film_grade_image::Params::builder()
            .preview(false)
            .buffer_mode(buffer_mode)
            .build();
        let preview_params = embedded::film_grade_image::Params::builder()
            .preview(true)
            .buffer_mode(buffer_mode)
            .build();

        Ok(Self {
            bayer_denoise,
            demosaic,
            passthrough,
            blur,
            blur_buffer,
            film_grade_capture: device
                .compile_template(KernelId("film_grade_capture"), &capture_params.template())?,
            film_grade_preview: device
                .compile_template(KernelId("film_grade_preview"), &preview_params.template())?,
        })
    }

    /// Compiles a dead-branch-eliminated (`SPECIALIZED = true`) `film_grade_image` kernel for `device`.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if shader compilation fails.
    pub fn compile_specialized_film_grade(
        device: &dyn ComputeDevice,
        is_preview: bool,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<Arc<dyn ComputeKernel>> {
        let params = embedded::film_grade_image::Params::builder()
            .preview(is_preview)
            .specialized(true)
            .spec_log_mode(log_mode)
            .spec_lut_enabled(i32::from(lut_enabled))
            .spec_tonemap_mode(tonemap_mode)
            .spec_is_raw(is_raw)
            .buffer_mode(false)
            .build();
        device.compile_template(KernelId("film_grade_specialized"), &params.template())
    }

    /// Compiles a dead-branch-eliminated (`SPECIALIZED = true`) `film_grade_image` kernel in
    /// `BUFFER_MODE = true` for `ComputeDevice` execution.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::DeviceError`] if shader compilation fails.
    pub fn compile_specialized_film_grade_buffer_mode(
        device: &dyn ComputeDevice,
        is_preview: bool,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<Arc<dyn ComputeKernel>> {
        let params = embedded::film_grade_image::Params::builder()
            .preview(is_preview)
            .specialized(true)
            .spec_log_mode(log_mode)
            .spec_lut_enabled(i32::from(lut_enabled))
            .spec_tonemap_mode(tonemap_mode)
            .spec_is_raw(is_raw)
            .buffer_mode(true)
            .build();
        device.compile_template(KernelId("film_grade_specialized_buf"), &params.template())
    }
}

/// Cross-platform GPU image processing pipeline executing on any [`gpu_compute::ComputeDevice`]
/// (`Vulkan`, `WgpuDevice` on `wasm32-unknown-unknown`, etc.) via `BUFFER_MODE = true` shaders.
pub struct FilmicComputePipeline {
    device: Arc<dyn ComputeDevice>,
    kernels: FilmicKernels,
    fallback_lut_buf: TypedBuffer<RgbaPixel>,
    specialized_kernels: RwLock<HashMap<PipelineKey, Arc<dyn ComputeKernel>>>,
}

impl std::fmt::Debug for FilmicComputePipeline {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FilmicComputePipeline")
            .field("device", &self.device)
            .field("kernels", &self.kernels)
            .field("fallback_lut_buf", &self.fallback_lut_buf)
            .finish_non_exhaustive()
    }
}

impl FilmicComputePipeline {
    /// Creates and compiles a new [`FilmicComputePipeline`] on `device`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if shader compilation or fallback LUT allocation fails on `device`.
    pub fn new(device: Arc<dyn ComputeDevice>) -> Result<Self> {
        let kernels = FilmicKernels::compile_buffer_mode(device.as_ref())?;
        let fallback_lut_buf =
            TypedBuffer::<RgbaPixel>::storage_from(&device, &[[0.0, 0.0, 0.0, OPAQUE_ALPHA]])?;
        Ok(Self {
            device,
            kernels,
            fallback_lut_buf,
            specialized_kernels: RwLock::new(HashMap::new()),
        })
    }

    /// Retrieves a cached specialized `film_grade_image` (`BUFFER_MODE = true`) kernel or compiles and caches one.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if shader compilation or cache locking fails.
    pub fn get_or_create_specialized_kernel(
        &self,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> Result<Arc<dyn ComputeKernel>> {
        let key = PipelineKey {
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        };
        if let Ok(cache) = self.specialized_kernels.read()
            && let Some(kernel) = cache.get(&key)
        {
            return Ok(Arc::clone(kernel));
        }

        let mut cache = self
            .specialized_kernels
            .write()
            .map_err(|e| DeviceError::Backend {
                message: format!("specialized kernel cache lock poisoned: {e}"),
            })?;
        if let Some(kernel) = cache.get(&key) {
            return Ok(Arc::clone(kernel));
        }

        let compiled = FilmicKernels::compile_specialized_film_grade_buffer_mode(
            self.device.as_ref(),
            false,
            log_mode,
            lut_enabled,
            tonemap_mode,
            is_raw,
        )?;
        cache.insert(key, Arc::clone(&compiled));
        Ok(compiled)
    }

    fn alloc_bayer_input(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
    ) -> Result<TypedBuffer<f32>> {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let is_16bit = raw_bytes.len() == pixel_count.saturating_mul(2);
        TypedBuffer::<f32>::storage_with(&self.device, pixel_count, |dst| {
            fill_bayer_floats(dst, raw_bytes, is_16bit);
        })
    }

    fn alloc_rgb_input(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
    ) -> Result<TypedBuffer<RgbaPixel>> {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        TypedBuffer::<RgbaPixel>::storage_with(&self.device, pixel_count, |dst| {
            fill_rgb_floats(dst, rgb_bytes);
        })
    }

    #[allow(clippy::type_complexity)]
    fn record_bayer_stage(
        &self,
        stream: &mut CommandStream,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<(
        TypedBuffer<f32>,
        Option<TypedBuffer<f32>>,
        TypedBuffer<RgbaPixel>,
        PushConstants,
    )> {
        let in_buf = self.alloc_bayer_input(raw_bytes, width, height)?;
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let intermediate_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
        let pc = create_push_constants(width, height, recipe, recipe.time, lut_floats.is_some());

        let denoised_buf = if recipe.denoise_luma > 0.0 {
            let denoised = TypedBuffer::<f32>::storage(&self.device, pixel_count)?;
            stream.dispatch_pushed(
                self.kernels.bayer_denoise.as_ref(),
                self.kernels.bayer_denoise.grid(width, height),
                &[&in_buf, &denoised],
                &pc,
            )?;
            stream.barrier_compute()?;
            stream.dispatch_pushed(
                self.kernels.demosaic.as_ref(),
                self.kernels.demosaic.grid(width, height),
                &[&denoised, &intermediate_buf],
                &pc,
            )?;
            Some(denoised)
        } else {
            stream.dispatch_pushed(
                self.kernels.demosaic.as_ref(),
                self.kernels.demosaic.grid(width, height),
                &[&in_buf, &intermediate_buf],
                &pc,
            )?;
            None
        };
        stream.barrier_compute()?;
        Ok((in_buf, denoised_buf, intermediate_buf, pc))
    }

    #[allow(clippy::type_complexity)]
    fn record_rgb_stage(
        &self,
        stream: &mut CommandStream,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<(
        TypedBuffer<RgbaPixel>,
        TypedBuffer<RgbaPixel>,
        PushConstants,
    )> {
        let in_buf = self.alloc_rgb_input(rgb_bytes, width, height)?;
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let intermediate_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
        let pc = create_push_constants(width, height, recipe, recipe.time, lut_floats.is_some());
        stream.dispatch_pushed(
            self.kernels.passthrough.as_ref(),
            self.kernels.passthrough.grid(width, height),
            &[&in_buf, &intermediate_buf],
            &pc,
        )?;
        stream.barrier_compute()?;
        Ok((in_buf, intermediate_buf, pc))
    }

    #[allow(
        clippy::too_many_arguments,
        clippy::cast_precision_loss,
        clippy::type_complexity
    )]
    fn record_blur_and_grade_commands(
        &self,
        stream: &mut CommandStream,
        intermediate_buf: &TypedBuffer<RgbaPixel>,
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        pc: &PushConstants,
    ) -> Result<(
        TypedBuffer<RgbaPixel>,
        TypedBuffer<RgbaPixel>,
        TypedBuffer<RgbaPixel>,
        Option<TypedBuffer<RgbaPixel>>,
        TypedBuffer<FilmSimUniforms>,
    )> {
        let pixel_count = (width as usize).saturating_mul(height as usize);
        let temp_blur_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
        let blurred_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;
        let output_buf = TypedBuffer::<RgbaPixel>::storage(&self.device, pixel_count)?;

        let blur_pc_h = BlurPushConstants {
            width: width as f32,
            height: height as f32,
            direction_x: 1,
            direction_y: 0,
        };
        stream.dispatch_pushed(
            self.kernels.blur_buffer.as_ref(),
            self.kernels.blur_buffer.grid(width, height),
            &[intermediate_buf, &temp_blur_buf],
            &blur_pc_h,
        )?;
        stream.barrier_compute()?;

        let blur_pc_v = BlurPushConstants {
            width: width as f32,
            height: height as f32,
            direction_x: 0,
            direction_y: 1,
        };
        stream.dispatch_pushed(
            self.kernels.blur_buffer.as_ref(),
            self.kernels.blur_buffer.grid(width, height),
            &[&temp_blur_buf, &blurred_buf],
            &blur_pc_v,
        )?;
        stream.barrier_compute()?;

        let custom_lut_buf = if let Some(data) = lut_floats {
            let vec4_slice: &[RgbaPixel] = bytemuck::cast_slice(data);
            Some(TypedBuffer::<RgbaPixel>::storage_from(
                &self.device,
                vec4_slice,
            )?)
        } else {
            None
        };
        let active_lut = custom_lut_buf.as_ref().unwrap_or(&self.fallback_lut_buf);

        let uniforms = FilmSimUniforms::from_matrix(recipe.color_matrix_array(), recipe.saturation);
        let film_sim_buf = TypedBuffer::<FilmSimUniforms>::uniform_from(&self.device, &[uniforms])?;

        let spec_kernel = self.get_or_create_specialized_kernel(
            recipe.log_mode,
            lut_floats.is_some(),
            recipe.tonemap_mode,
            recipe.is_raw,
        )?;

        stream.dispatch_pushed(
            spec_kernel.as_ref(),
            spec_kernel.grid(width, height),
            &[
                intermediate_buf,
                &output_buf,
                active_lut,
                &blurred_buf,
                &film_sim_buf,
            ],
            pc,
        )?;

        Ok((
            temp_blur_buf,
            blurred_buf,
            output_buf,
            custom_lut_buf,
            film_sim_buf,
        ))
    }

    /// Processes raw Bayer data (`8-bit` or `16-bit LE`) through `bayer_denoise`, `demosaic`,
    /// `blur_buffer` (H+V), and `film_grade_image` on `self.device`, returning 8-bit sRGB `Vec<u8>`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let (_in_buf, _denoised, intermediate_buf, pc) =
            self.record_bayer_stage(&mut stream, raw_bytes, width, height, recipe, lut_floats)?;
        let (_temp_blur, _blurred, output_buf, _lut, _uniforms) = self
            .record_blur_and_grade_commands(
                &mut stream,
                &intermediate_buf,
                width,
                height,
                recipe,
                lut_floats,
                &pc,
            )?;
        stream.submit_and_wait()?;
        output_buf.with_slice(rgba_f32_to_srgb8)
    }

    /// Processes raw Bayer data asynchronously (compatible with `wasm32-unknown-unknown` WebGPU).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or async readback fails.
    pub async fn process_async(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let (_in_buf, _denoised, intermediate_buf, pc) =
            self.record_bayer_stage(&mut stream, raw_bytes, width, height, recipe, lut_floats)?;
        let (_temp_blur, _blurred, output_buf, _lut, _uniforms) = self
            .record_blur_and_grade_commands(
                &mut stream,
                &intermediate_buf,
                width,
                height,
                recipe,
                lut_floats,
                &pc,
            )?;
        stream.submit_async()?;
        let out_pixels = output_buf.read_async(self.device.as_ref()).await?;
        Ok(rgba_f32_to_srgb8(&out_pixels))
    }

    /// Processes pre-demosaiced 8-bit RGB data through `passthrough`, `blur_buffer` (H+V),
    /// and `film_grade_image` on `self.device`, returning 8-bit sRGB `Vec<u8>`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process_rgb(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let (_in_buf, intermediate_buf, pc) =
            self.record_rgb_stage(&mut stream, rgb_bytes, width, height, recipe, lut_floats)?;
        let (_temp_blur, _blurred, output_buf, _lut, _uniforms) = self
            .record_blur_and_grade_commands(
                &mut stream,
                &intermediate_buf,
                width,
                height,
                recipe,
                lut_floats,
                &pc,
            )?;
        stream.submit_and_wait()?;
        output_buf.with_slice(rgba_f32_to_srgb8)
    }

    /// Processes pre-demosaiced 8-bit RGB data asynchronously (compatible with `wasm32-unknown-unknown` WebGPU).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or async readback fails.
    pub async fn process_rgb_async(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        let mut stream = CommandStream::recording(Arc::clone(&self.device))?;
        let (_in_buf, intermediate_buf, pc) =
            self.record_rgb_stage(&mut stream, rgb_bytes, width, height, recipe, lut_floats)?;
        let (_temp_blur, _blurred, output_buf, _lut, _uniforms) = self
            .record_blur_and_grade_commands(
                &mut stream,
                &intermediate_buf,
                width,
                height,
                recipe,
                lut_floats,
                &pc,
            )?;
        stream.submit_async()?;
        let out_pixels = output_buf.read_async(self.device.as_ref()).await?;
        Ok(rgba_f32_to_srgb8(&out_pixels))
    }
}

/// Pre-compiled concrete [`gpu_compute::vulkan::Kernel`] suite for native Vulkan execution
/// with hardware `Image2D` (`rgba16float`), `Image3D` (`rgba32float`), and `Sampler` bindings.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
pub struct VulkanFilmicKernels {
    /// Bilateral 5×5 (9×9 span) same-phase Bayer denoiser (`bayer_denoise.tmpl.wgsl`).
    pub bayer_denoise: gpu_compute::vulkan::Kernel,
    /// Malvar-He-Cutler 5×5 gradient-corrected demosaicing (`demosaic.tmpl.wgsl`).
    pub demosaic: gpu_compute::vulkan::Kernel,
    /// Linear float buffer to `rgba16float` storage image passthrough (`passthrough.tmpl.wgsl`).
    pub passthrough: gpu_compute::vulkan::Kernel,
    /// Separable 5-tap Gaussian blur for storage textures (`blur.tmpl.wgsl`).
    pub blur: gpu_compute::vulkan::Kernel,
    /// Separable 5-tap Gaussian blur for float4 storage buffers (`blur_buffer.tmpl.wgsl`).
    pub blur_buffer: gpu_compute::vulkan::Kernel,
    /// Main film grading compute pipeline (`film_grade_image.tmpl.wgsl`, capture variant).
    pub film_grade_capture: gpu_compute::vulkan::Kernel,
    /// Main film grading compute pipeline (`film_grade_image.tmpl.wgsl`, preview variant).
    pub film_grade_preview: gpu_compute::vulkan::Kernel,
}

#[cfg(not(target_arch = "wasm32"))]
impl VulkanFilmicKernels {
    /// Compiles all 6 Filmic compute kernels (including both capture and preview grading variants)
    /// against `ctx` using `gpu_compute::vulkan::KernelBuilder::template`.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::vulkan::Error`] if shader expansion or pipeline compilation fails.
    pub fn compile(ctx: &gpu_compute::vulkan::Context) -> gpu_compute::vulkan::Result<Self> {
        let capture_params = embedded::film_grade_image::Params::builder()
            .preview(false)
            .build();
        let preview_params = embedded::film_grade_image::Params::builder()
            .preview(true)
            .build();

        Ok(Self {
            bayer_denoise: ctx
                .kernel_builder()
                .id(KernelId("bayer_denoise"))
                .template(&embedded::bayer_denoise::Params {}.template())
                .build()?,
            demosaic: ctx
                .kernel_builder()
                .id(KernelId("demosaic"))
                .template(&embedded::demosaic::Params::builder().build().template())
                .build()?,
            passthrough: ctx
                .kernel_builder()
                .id(KernelId("passthrough"))
                .template(&embedded::passthrough::Params::builder().build().template())
                .build()?,
            blur: ctx
                .kernel_builder()
                .id(KernelId("blur"))
                .template(&embedded::blur::Params {}.template())
                .build()?,
            blur_buffer: ctx
                .kernel_builder()
                .id(KernelId("blur_buffer"))
                .template(&embedded::blur_buffer::Params {}.template())
                .build()?,
            film_grade_capture: ctx
                .kernel_builder()
                .id(KernelId("film_grade_capture"))
                .template(&capture_params.template())
                .build()?,
            film_grade_preview: ctx
                .kernel_builder()
                .id(KernelId("film_grade_preview"))
                .template(&preview_params.template())
                .build()?,
        })
    }

    /// Compiles a dead-branch-eliminated (`SPECIALIZED = true`) `film_grade_image`
    /// [`gpu_compute::vulkan::Kernel`] for `ctx`.
    ///
    /// # Errors
    ///
    /// Returns a [`gpu_compute::vulkan::Error`] if shader compilation fails.
    pub fn compile_specialized_film_grade(
        ctx: &gpu_compute::vulkan::Context,
        is_preview: bool,
        log_mode: i32,
        lut_enabled: bool,
        tonemap_mode: i32,
        is_raw: i32,
    ) -> gpu_compute::vulkan::Result<gpu_compute::vulkan::Kernel> {
        let params = embedded::film_grade_image::Params::builder()
            .preview(is_preview)
            .specialized(true)
            .spec_log_mode(log_mode)
            .spec_lut_enabled(i32::from(lut_enabled))
            .spec_tonemap_mode(tonemap_mode)
            .spec_is_raw(is_raw)
            .buffer_mode(false)
            .build();
        ctx.kernel_builder()
            .id(KernelId("film_grade_specialized"))
            .template(&params.template())
            .build()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_filmic_kernels_compile_and_specialize_with_gpu_compute() {
        let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
            return;
        };
        let kernels = FilmicKernels::compile(&ctx)
            .expect("FilmicKernels::compile should succeed on ComputeDevice");

        assert_eq!(kernels.bayer_denoise.id(), KernelId("bayer_denoise"));
        assert_eq!(kernels.demosaic.id(), KernelId("demosaic"));
        assert_eq!(kernels.passthrough.id(), KernelId("passthrough"));
        assert_eq!(kernels.blur.id(), KernelId("blur"));
        assert_eq!(kernels.blur_buffer.id(), KernelId("blur_buffer"));
        assert_eq!(
            kernels.film_grade_capture.id(),
            KernelId("film_grade_capture")
        );
        assert_eq!(
            kernels.film_grade_preview.id(),
            KernelId("film_grade_preview")
        );

        let specialized = FilmicKernels::compile_specialized_film_grade(&ctx, true, 0, true, 1, 1)
            .expect("compile_specialized_film_grade should succeed");
        assert_eq!(specialized.id(), KernelId("film_grade_specialized"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_vulkan_filmic_kernels_and_compute_pipeline_real_gpu() {
        let Ok(ctx) = gpu_compute::vulkan::Context::new() else {
            return;
        };
        let vk_kernels =
            VulkanFilmicKernels::compile(&ctx).expect("VulkanFilmicKernels should compile on GPU");
        assert_eq!(vk_kernels.bayer_denoise.name(), "bayer_denoise");
        assert_eq!(vk_kernels.demosaic.name(), "demosaic");
        assert_eq!(vk_kernels.passthrough.name(), "passthrough");
        assert_eq!(vk_kernels.blur.name(), "blur");

        let device: Arc<dyn ComputeDevice> = Arc::new(ctx);
        let pipeline = FilmicComputePipeline::new(device)
            .expect("FilmicComputePipeline::new should succeed on Vulkan ComputeDevice");
        let rgb_in = vec![128u8; 16 * 16 * 3];
        let recipe = FilmRecipe {
            is_raw: 0,
            ..FilmRecipe::default()
        };
        let out = pipeline
            .process_rgb(&rgb_in, 16, 16, &recipe, None)
            .expect("FilmicComputePipeline::process_rgb should execute on GPU");
        assert_eq!(out.len(), 16 * 16 * 3);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_wgpu_filmic_compute_pipeline_real_gpu() {
        let Ok(wgpu_device) = gpu_compute::wgpu::WgpuDevice::new() else {
            return;
        };
        let device: Arc<dyn ComputeDevice> = Arc::new(wgpu_device);
        let pipeline = FilmicComputePipeline::new(device)
            .expect("FilmicComputePipeline::new should succeed on WgpuDevice (WebGPU backend)");
        let rgb_in = vec![128u8; 16 * 16 * 3];
        let recipe = FilmRecipe {
            is_raw: 0,
            ..FilmRecipe::default()
        };
        let out = pipeline
            .process_rgb(&rgb_in, 16, 16, &recipe, None)
            .expect("FilmicComputePipeline::process_rgb should execute on WgpuDevice");
        assert_eq!(out.len(), 16 * 16 * 3);
    }
}
