//! Cross-platform `gpu-compute` + `wgsl-tmpl` compute kernel suite and execution pipeline for `filmic_engine`.
//!
//! Compiles and executes all 6 Filmic compute shaders (`bayer_denoise`, `demosaic`,
//! `passthrough`, `blur`, `blur_buffer`, `film_grade_image`) against both:
//! - [`gpu_compute::vulkan::Context`] (`VulkanFilmicKernels`, using hardware `Image2D`/`Image3D`/`Sampler` bindings), and
//! - Any [`gpu_compute::ComputeDevice`] (`FilmicKernels` / `FilmicComputePipeline`, including `wgpu` on `wasm32-unknown-unknown`).

use std::sync::Arc;

use gpu_compute::{ComputeDevice, ComputeKernel, KernelId, Result, layout::ShaderType};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use crate::recipe::FilmRecipe;
pub(crate) use crate::shaders::shader_bindings::embedded;
pub use crate::{gpu_compute_pipeline::*, tiling::*};

/// Spatial halo radius (`2` pixels) of the 5×5 Malvar-He-Cutler demosaic kernel.
pub const DEMOSAIC_HALO_RADIUS: u32 = 2;

/// Spatial halo radius (`3` pixels) of the NLM / bilateral denoise kernel apron.
pub const DENOISE_HALO_RADIUS: u32 = 3;

/// Spatial halo radius (`4` pixels) of the separable Gaussian halation blur kernel (H + V).
pub const BLUR_HALO_RADIUS: u32 = 4;

/// Spatial halo radius (`2` pixels) of the film grade local tonemapping / clarity / CAS kernel.
pub const GRADE_HALO_RADIUS: u32 = 2;

/// Total cumulative spatial halo radius (`11` pixels) required for seamless tiled development.
pub const TOTAL_PIPELINE_HALO_RADIUS: u32 =
    DEMOSAIC_HALO_RADIUS + DENOISE_HALO_RADIUS + BLUR_HALO_RADIUS + GRADE_HALO_RADIUS;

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
    pub grain_seed: f32,
}

impl PushConstants {
    const FLAG_MASK_1BIT: u32 = 0b1;
    const FLAG_MASK_2BIT: u32 = 0b11;
    const FLAG_MASK_3BIT: u32 = 0b111;

    const FLAG_SHIFT_ZEBRA: u32 = 2;
    const FLAG_SHIFT_LOG_MODE: u32 = 3;
    const FLAG_SHIFT_LUT_ENABLED: u32 = 5;
    const FLAG_SHIFT_TONEMAP_MODE: u32 = 6;
    const FLAG_SHIFT_IS_RAW: u32 = 8;
    const FLAG_SHIFT_FALSE_COLOR: u32 = 9;
    const FLAG_SHIFT_WAVEFORM: u32 = 10;
    const FLAG_SHIFT_MONO_FILTER: u32 = 11;

    /// Packs the mode and diagnostic flags from a [`FilmRecipe`] and `lut_enabled` state
    /// into a single 32-bit word (`packed_flags`) so `size_of::<PushConstants>() == 244 <= 256` bytes.
    #[must_use]
    pub const fn pack_recipe_flags(recipe: &FilmRecipe, lut_enabled: bool) -> u32 {
        (recipe.peaking_color.cast_unsigned() & Self::FLAG_MASK_2BIT)
            | ((recipe.zebra_stripes_enabled as u32) << Self::FLAG_SHIFT_ZEBRA)
            | ((recipe.log_mode.cast_unsigned() & Self::FLAG_MASK_2BIT)
                << Self::FLAG_SHIFT_LOG_MODE)
            | ((lut_enabled as u32) << Self::FLAG_SHIFT_LUT_ENABLED)
            | ((recipe.tonemap_mode.cast_unsigned() & Self::FLAG_MASK_2BIT)
                << Self::FLAG_SHIFT_TONEMAP_MODE)
            | ((recipe.is_raw.cast_unsigned() & Self::FLAG_MASK_1BIT) << Self::FLAG_SHIFT_IS_RAW)
            | ((recipe.false_color_enabled as u32) << Self::FLAG_SHIFT_FALSE_COLOR)
            | ((recipe.waveform_enabled as u32) << Self::FLAG_SHIFT_WAVEFORM)
            | ((recipe.mono_contrast_filter.code().cast_unsigned() & Self::FLAG_MASK_3BIT)
                << Self::FLAG_SHIFT_MONO_FILTER)
    }

    #[must_use]
    pub const fn peaking_color(&self) -> i32 {
        (self.packed_flags & Self::FLAG_MASK_2BIT).cast_signed()
    }

    #[must_use]
    pub const fn zebra_stripes_enabled(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_ZEBRA) & Self::FLAG_MASK_1BIT).cast_signed()
    }

    #[must_use]
    pub const fn log_mode(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_LOG_MODE) & Self::FLAG_MASK_2BIT).cast_signed()
    }

    #[must_use]
    pub const fn lut_enabled(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_LUT_ENABLED) & Self::FLAG_MASK_1BIT).cast_signed()
    }

    #[must_use]
    pub const fn tonemap_mode(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_TONEMAP_MODE) & Self::FLAG_MASK_2BIT).cast_signed()
    }

    #[must_use]
    pub const fn is_raw(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_IS_RAW) & Self::FLAG_MASK_1BIT).cast_signed()
    }

    #[must_use]
    pub const fn false_color_enabled(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_FALSE_COLOR) & Self::FLAG_MASK_1BIT).cast_signed()
    }

    #[must_use]
    pub const fn waveform_enabled(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_WAVEFORM) & Self::FLAG_MASK_1BIT).cast_signed()
    }

    #[must_use]
    pub const fn mono_contrast_filter(&self) -> i32 {
        ((self.packed_flags >> Self::FLAG_SHIFT_MONO_FILTER) & Self::FLAG_MASK_3BIT).cast_signed()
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
            packed_flags: 1 << Self::FLAG_SHIFT_IS_RAW,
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
            grain_seed: 0.0,
        }
    }
}

/// Builds a [`PushConstants`] struct from the current image dimensions, recipe, and LUT state.
#[must_use]
// SAFETY-OF-CAST: Image width and height (< 65536) fit losslessly in 24-bit f32 mantissa.
#[expect(
    clippy::cast_precision_loss,
    reason = "image width and height (< 65536) fit losslessly in 24-bit f32 mantissa"
)]
pub fn create_push_constants(
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    time: f32,
    lut_enabled: bool,
) -> PushConstants {
    let width_f32 = width as f32;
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
        packed_flags: PushConstants::pack_recipe_flags(recipe, lut_enabled),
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
        grain_seed: if time == 0.0 { recipe.time } else { time },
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

impl BlurPushConstants {
    /// Horizontal Gaussian blur pass (`direction = (1, 0)`).
    #[must_use]
    // SAFETY-OF-CAST: Image width and height (< 65536) fit losslessly in 24-bit f32 mantissa.
    #[expect(
        clippy::cast_precision_loss,
        reason = "image width and height (< 65536) fit losslessly in 24-bit f32 mantissa"
    )]
    pub const fn horizontal(width: u32, height: u32) -> Self {
        Self {
            width: width as f32,
            height: height as f32,
            direction_x: 1,
            direction_y: 0,
        }
    }

    /// Vertical Gaussian blur pass (`direction = (0, 1)`).
    #[must_use]
    // SAFETY-OF-CAST: Image width and height (< 65536) fit losslessly in 24-bit f32 mantissa.
    #[expect(
        clippy::cast_precision_loss,
        reason = "image width and height (< 65536) fit losslessly in 24-bit f32 mantissa"
    )]
    pub const fn vertical(width: u32, height: u32) -> Self {
        Self {
            width: width as f32,
            height: height as f32,
            direction_x: 0,
            direction_y: 1,
        }
    }
}

/// Film simulation uniform buffer matching `struct FilmSimUniforms` in `film_grade_image.tmpl.wgsl`.
#[repr(C)]
#[derive(Debug, Copy, Clone, bytemuck::Pod, bytemuck::Zeroable, ShaderType)]
pub struct FilmSimUniforms {
    pub color_matrix: [f32; 16],
    pub saturation: f32,
    pub tile_offset_x: f32,
    pub tile_offset_y: f32,
    pub packed_full_dims: u32,
}

impl FilmSimUniforms {
    const FULL_DIM_MASK: u32 = 0xFFFF;
    const FULL_DIM_HEIGHT_SHIFT: u32 = 16;

    /// Constructs [`FilmSimUniforms`] from a flat 16-element column-major 4×4 matrix and saturation.
    #[must_use]
    pub const fn from_matrix(color_matrix: [f32; 16], saturation: f32) -> Self {
        Self {
            color_matrix,
            saturation,
            tile_offset_x: 0.0,
            tile_offset_y: 0.0,
            packed_full_dims: 0,
        }
    }

    /// Attaches padded tile origin `(tile_offset_x, tile_offset_y)` and full-frame dimensions
    /// `(full_width, full_height)` for seamless tiled `film_grade_image` execution.
    #[must_use]
    // SAFETY-OF-CAST: Tile offsets (< 65536) fit losslessly in 24-bit f32 mantissa.
    #[expect(
        clippy::cast_precision_loss,
        reason = "tile offsets (< 65536) fit losslessly in 24-bit f32 mantissa"
    )]
    pub const fn with_tile_context(
        mut self,
        tile_offset_x: u32,
        tile_offset_y: u32,
        full_width: u32,
        full_height: u32,
    ) -> Self {
        self.tile_offset_x = tile_offset_x as f32;
        self.tile_offset_y = tile_offset_y as f32;
        self.packed_full_dims = (full_width & Self::FULL_DIM_MASK)
            | ((full_height & Self::FULL_DIM_MASK) << Self::FULL_DIM_HEIGHT_SHIFT);
        self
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
pub(crate) const OPAQUE_ALPHA: f32 = 1.0;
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

#[inline]
fn bayer_u16_le_to_f32(chunk: &[u8]) -> f32 {
    f32::from(u16::from_le_bytes([chunk[0], chunk[1]])) / U16_MAX_F32
}

#[inline]
fn bayer_u8_to_f32(byte: u8) -> f32 {
    f32::from(byte) / U8_MAX_F32
}

#[inline]
fn rgb8_to_rgba_f32(rgb: &[u8]) -> RgbaPixel {
    [
        f32::from(rgb[0]) / U8_MAX_F32,
        f32::from(rgb[1]) / U8_MAX_F32,
        f32::from(rgb[2]) / U8_MAX_F32,
        OPAQUE_ALPHA,
    ]
}

#[inline]
// SAFETY-OF-CAST: r, g, b are explicitly clamped to [0.0, 1.0] before scaling by 255.0.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "r, g, b are explicitly clamped to [0.0, 1.0] before scaling by 255.0"
)]
fn write_srgb8_rgb(dst: &mut [u8], r: f32, g: f32, b: f32) {
    dst[0] = (r.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
    dst[1] = (g.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
    dst[2] = (b.clamp(0.0, 1.0) * U8_MAX_F32) as u8;
}

/// Populates a slice of `f32` Bayer pixels in-place from 8-bit or 16-bit LE raw bytes.
pub fn fill_bayer_floats(dst: &mut [f32], raw_bytes: &[u8], is_16bit: bool) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        if is_16bit {
            dst.par_iter_mut()
                .zip(raw_bytes.par_chunks_exact(2))
                .for_each(|(out, c)| *out = bayer_u16_le_to_f32(c));
        } else {
            dst.par_iter_mut()
                .zip(raw_bytes.par_iter())
                .for_each(|(out, &b)| *out = bayer_u8_to_f32(b));
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        if is_16bit {
            for (out, c) in dst.iter_mut().zip(raw_bytes.chunks_exact(2)) {
                *out = bayer_u16_le_to_f32(c);
            }
        } else {
            for (out, &b) in dst.iter_mut().zip(raw_bytes.iter()) {
                *out = bayer_u8_to_f32(b);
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
            .for_each(|(out, rgb)| *out = rgb8_to_rgba_f32(rgb));
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (out, rgb) in dst.iter_mut().zip(rgb_bytes.chunks_exact(RGB_CHANNELS)) {
            *out = rgb8_to_rgba_f32(rgb);
        }
    }
}

/// Converts [`RgbaPixel`] (`[f32; 4]`) pixels in `[0.0, 1.0]` into 8-bit sRGB `Vec<u8>`.
#[must_use]
pub fn rgba_f32_to_srgb8(pixels: &[RgbaPixel]) -> Vec<u8> {
    let mut srgb = vec![0u8; pixels.len() * RGB_CHANNELS];
    #[cfg(not(target_arch = "wasm32"))]
    {
        srgb.par_chunks_exact_mut(RGB_CHANNELS)
            .zip(pixels.par_iter())
            .for_each(|(dst, rgba)| write_srgb8_rgb(dst, rgba[0], rgba[1], rgba[2]));
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (dst, rgba) in srgb.chunks_exact_mut(RGB_CHANNELS).zip(pixels.iter()) {
            write_srgb8_rgb(dst, rgba[0], rgba[1], rgba[2]);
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
pub fn rgba_f16_to_srgb8(raw_halves: &[u16], pixel_count: usize) -> Vec<u8> {
    let mut srgb = vec![0u8; pixel_count * RGB_CHANNELS];
    #[cfg(not(target_arch = "wasm32"))]
    {
        srgb.par_chunks_exact_mut(RGB_CHANNELS)
            .zip(raw_halves.par_chunks_exact(RGBA_CHANNELS))
            .for_each(|(dst, chunk)| {
                write_srgb8_rgb(
                    dst,
                    f16_to_f32(chunk[0]),
                    f16_to_f32(chunk[1]),
                    f16_to_f32(chunk[2]),
                );
            });
    }
    #[cfg(target_arch = "wasm32")]
    {
        for (dst, chunk) in srgb
            .chunks_exact_mut(RGB_CHANNELS)
            .zip(raw_halves.chunks_exact(RGBA_CHANNELS))
        {
            write_srgb8_rgb(
                dst,
                f16_to_f32(chunk[0]),
                f16_to_f32(chunk[1]),
                f16_to_f32(chunk[2]),
            );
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
        let params = crate::shaders::specialized_film_grade_params(
            is_preview,
            log_mode,
            i32::from(lut_enabled),
            tonemap_mode,
            is_raw,
            false,
        );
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
        let params = crate::shaders::specialized_film_grade_params(
            is_preview,
            log_mode,
            i32::from(lut_enabled),
            tonemap_mode,
            is_raw,
            true,
        );
        device.compile_template(KernelId("film_grade_specialized_buf"), &params.template())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_DIM_W: u32 = 32;
    const TEST_DIM_H: u32 = 16;
    const TEST_TIME_SEC: f32 = 1.25;
    const FLOAT_EPSILON: f32 = 1e-5;
    const F16_POS_ZERO: u16 = 0x0000;
    const F16_NEG_ZERO: u16 = 0x8000;
    const F16_MIN_SUBNORMAL: u16 = 0x0001;
    const F16_ONE: u16 = 0x3C00;
    const F16_HALF: u16 = 0x3800;
    const F16_NEG_TWO: u16 = 0xC000;
    const F16_POS_INF: u16 = 0x7C00;
    const F16_NEG_INF: u16 = 0xFC00;
    const F16_NAN: u16 = 0x7E00;
    const EXPECTED_F16_MIN_SUBNORMAL: f32 = 5.960_464_5e-8;
    const EXPECTED_PUSH_CONSTANTS_BYTES: usize = 244;

    #[test]
    fn test_push_constants_bitfield_packing_and_layout() {
        assert_eq!(size_of::<PushConstants>(), EXPECTED_PUSH_CONSTANTS_BYTES);
        let default_pc = PushConstants::default();
        assert_eq!(default_pc.is_raw(), 1);
        assert_eq!(default_pc.lut_enabled(), 0);
        assert_eq!(default_pc.grain_seed.to_bits(), 0.0_f32.to_bits());

        for peaking_color in 0..=3 {
            for log_mode in 0..=2 {
                for tonemap_mode in 0..=2 {
                    for bool_mask in 0..32_u8 {
                        let zebra = (bool_mask & 1) != 0;
                        let lut = (bool_mask & 2) != 0;
                        let is_raw = i32::from((bool_mask & 4) != 0);
                        let false_color = (bool_mask & 8) != 0;
                        let waveform = (bool_mask & 16) != 0;
                        for &mono_filter in crate::recipe::MonoContrastFilter::all() {
                            let recipe = FilmRecipe {
                                peaking_color,
                                zebra_stripes_enabled: zebra,
                                log_mode,
                                tonemap_mode,
                                is_raw,
                                false_color_enabled: false_color,
                                waveform_enabled: waveform,
                                mono_contrast_filter: mono_filter,
                                ..FilmRecipe::default()
                            };
                            let pc = create_push_constants(
                                TEST_DIM_W,
                                TEST_DIM_H,
                                &recipe,
                                TEST_TIME_SEC,
                                lut,
                            );
                            assert_eq!(pc.peaking_color(), peaking_color);
                            assert_eq!(pc.zebra_stripes_enabled(), i32::from(zebra));
                            assert_eq!(pc.log_mode(), log_mode);
                            assert_eq!(pc.lut_enabled(), i32::from(lut));
                            assert_eq!(pc.tonemap_mode(), tonemap_mode);
                            assert_eq!(pc.is_raw(), is_raw);
                            assert_eq!(pc.false_color_enabled(), i32::from(false_color));
                            assert_eq!(pc.waveform_enabled(), i32::from(waveform));
                            assert_eq!(pc.mono_contrast_filter(), mono_filter.code());
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn test_blur_push_constants_and_film_sim_uniforms() {
        let horiz = BlurPushConstants::horizontal(TEST_DIM_W, TEST_DIM_H);
        assert_eq!(horiz.direction_x, 1);
        assert_eq!(horiz.direction_y, 0);

        let vert = BlurPushConstants::vertical(TEST_DIM_W, TEST_DIM_H);
        assert_eq!(vert.direction_x, 0);
        assert_eq!(vert.direction_y, 1);

        let def_uniforms = FilmSimUniforms::default();
        assert!((def_uniforms.saturation - 1.0).abs() < FLOAT_EPSILON);
        assert!((def_uniforms.color_matrix[0] - 1.0).abs() < FLOAT_EPSILON);
        assert!((def_uniforms.color_matrix[5] - 1.0).abs() < FLOAT_EPSILON);
        assert!((def_uniforms.color_matrix[10] - 1.0).abs() < FLOAT_EPSILON);
    }

    #[test]
    fn test_bayer_and_rgb_float_conversions() {
        let raw_u8 = [0u8, u8::MAX];
        let mut dst_u8 = [0.0_f32; 2];
        fill_bayer_floats(&mut dst_u8, &raw_u8, false);
        assert!(dst_u8[0].abs() < FLOAT_EPSILON);
        assert!((dst_u8[1] - 1.0).abs() < FLOAT_EPSILON);

        let mut raw_u16 = Vec::new();
        raw_u16.extend_from_slice(&0u16.to_le_bytes());
        raw_u16.extend_from_slice(&u16::MAX.to_le_bytes());
        let mut dst_u16 = [0.0_f32; 2];
        fill_bayer_floats(&mut dst_u16, &raw_u16, true);
        assert!(dst_u16[0].abs() < FLOAT_EPSILON);
        assert!((dst_u16[1] - 1.0).abs() < FLOAT_EPSILON);

        let rgb_in = [0u8, 128, u8::MAX, u8::MAX, 0, 64];
        let mut rgba_pixels = [[0.0_f32; 4]; 2];
        fill_rgb_floats(&mut rgba_pixels, &rgb_in);
        assert!((rgba_pixels[0][3] - OPAQUE_ALPHA).abs() < FLOAT_EPSILON);
        assert!((rgba_pixels[1][0] - 1.0).abs() < FLOAT_EPSILON);

        let srgb_out = rgba_f32_to_srgb8(&[[-0.5, 0.0, 1.0, 1.0], [1.5, 0.5, 0.0, 1.0]]);
        assert_eq!(srgb_out[0], 0);
        assert_eq!(srgb_out[1], 0);
        assert_eq!(srgb_out[2], u8::MAX);
        assert_eq!(srgb_out[3], u8::MAX);
    }

    #[test]
    fn test_f16_to_f32_and_rgba_f16_to_srgb8() {
        assert_eq!(f16_to_f32(F16_POS_ZERO).to_bits(), 0.0_f32.to_bits());
        assert_eq!(f16_to_f32(F16_NEG_ZERO).to_bits(), (-0.0_f32).to_bits());
        assert!(
            (f16_to_f32(F16_MIN_SUBNORMAL) - EXPECTED_F16_MIN_SUBNORMAL).abs() < 1e-12,
            "subnormal f16 conversion mismatch"
        );
        assert!((f16_to_f32(F16_ONE) - 1.0).abs() < FLOAT_EPSILON);
        assert!((f16_to_f32(F16_HALF) - 0.5).abs() < FLOAT_EPSILON);
        assert!((f16_to_f32(F16_NEG_TWO) - (-2.0)).abs() < FLOAT_EPSILON);
        assert!(
            f16_to_f32(F16_POS_INF).is_infinite() && f16_to_f32(F16_POS_INF).is_sign_positive()
        );
        assert!(
            f16_to_f32(F16_NEG_INF).is_infinite() && f16_to_f32(F16_NEG_INF).is_sign_negative()
        );
        assert!(f16_to_f32(F16_NAN).is_nan());

        let halves = [F16_ONE, F16_HALF, F16_POS_ZERO, F16_ONE];
        let srgb = rgba_f16_to_srgb8(&halves, 1);
        assert_eq!(srgb, vec![u8::MAX, 127, 0]);
    }

    #[test]
    fn test_expand_shader_for_all_dialects() {
        let source = embedded::bayer_denoise::PRECOMPILED_POINTS[0].vulkan_source;
        for dialect in [
            wgsl_tmpl::TargetDialect::Vulkan,
            wgsl_tmpl::TargetDialect::WebGpu,
        ] {
            let expanded = expand_shader_for_dialect(source, dialect)
                .expect("bayer_denoise source should expand for dialect");
            assert!(!expanded.source.is_empty());
        }
    }
}
