//! Cached standalone Bayer demosaicing (`run_bayer_demosaic*`) and 32-bit float-plane grading
//! (`process_float_plane*`, `process_padded_*_tile_into`) on [`super::FilmicComputePipeline`].

use gpu_compute::{DeviceError, Result};

use super::{
    FilmicComputePipeline,
    scratch::{
        BayerDenoisePass, BayerScratchSpec, CheckedOutRgbScratch, GradeKernelMode,
        HalationBlurPass, ScratchGradeDispatch,
    },
};
use crate::{
    constants::RGB_CHANNELS,
    gpu_compute_kernels::{
        FilmSimUniforms, create_push_constants, rgba_f32_to_rgb_f32, rgba_f32_to_srgb8,
        rgba_f32_to_srgb8_into,
    },
    pipeline::dng_opcode::DngNoiseModel,
    recipe::FilmRecipe,
    tiling::{TileRect, requires_tiling},
};

impl FilmicComputePipeline {
    pub(super) fn dispatch_bayer_demosaic_cached(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        full_dims: (u32, u32),
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<(CheckedOutRgbScratch<'_>, usize)> {
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let depth = Self::validate_bayer_input_size(raw_bytes, width, height, pixel_count)?;
        let denoise = BayerDenoisePass::from_recipe(recipe);
        let uniforms = Self::build_uniforms_for_frame_with_noise(recipe, full_dims, dng_noise);
        let scratch = self.acquire_or_create_bayer_scratch(&BayerScratchSpec {
            raw_bytes,
            pixel_count,
            alloc_pixels: pixel_count,
            depth,
            denoise,
            blur: HalationBlurPass::Disabled,
            uniforms,
        })?;
        let pc = create_push_constants(width, height, recipe, recipe.time, false);
        let mut stream = self.acquire_recording_stream()?;
        self.record_bayer_stage_from_scratch(&mut stream, width, height, &pc, denoise, &scratch)?;
        self.submit_and_return_stream(stream)?;
        Ok((scratch, pixel_count))
    }

    pub(crate) fn run_bayer_demosaic_cached(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<u8>> {
        let (scratch, pixel_count) = self.dispatch_bayer_demosaic_cached(
            raw_bytes,
            width,
            height,
            (width, height),
            recipe,
            dng_noise,
        )?;
        let out = scratch
            .intermediate_buf
            .with_slice(|pixels| rgba_f32_to_srgb8(&pixels[..pixel_count]));
        self.return_scratch_buffers(scratch);
        self.trim_scratch_if_oversized(pixel_count);
        out
    }

    pub(crate) fn run_bayer_demosaic_f32_cached(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        self.run_bayer_demosaic_f32_tile_cached(
            raw_bytes,
            (width, height),
            (width, height),
            recipe,
            dng_noise,
        )
    }

    pub(crate) fn run_bayer_demosaic_f32_tile_cached(
        &self,
        raw_bytes: &[u8],
        (width, height): (u32, u32),
        full_dims: (u32, u32),
        recipe: &FilmRecipe,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<[f32; RGB_CHANNELS]>> {
        let (scratch, pixel_count) = self.dispatch_bayer_demosaic_cached(
            raw_bytes, width, height, full_dims, recipe, dng_noise,
        )?;
        let out = scratch
            .intermediate_buf
            .with_slice(|pixels| rgba_f32_to_rgb_f32(&pixels[..pixel_count]));
        self.return_scratch_buffers(scratch);
        out
    }

    pub(crate) fn run_bayer_demosaic_tile_cached_into(
        &self,
        raw_bytes: &[u8],
        (width, height): (u32, u32),
        full_dims: (u32, u32),
        recipe: &FilmRecipe,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let (scratch, pixel_count) =
            self.dispatch_bayer_demosaic_cached(raw_bytes, width, height, full_dims, recipe, None)?;
        let res = scratch
            .intermediate_buf
            .with_slice(|pixels| rgba_f32_to_srgb8_into(&pixels[..pixel_count], dst_rgb));
        self.return_scratch_buffers(scratch);
        res
    }

    pub(super) fn dispatch_float_window_with_uniforms_cached(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (src_w, src_h): (u32, u32),
        (out_w, out_h): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<(CheckedOutRgbScratch<'_>, usize)> {
        let uniforms = lut_floats.map_or(uniforms, |l| uniforms.with_inferred_lut_dim(l));
        let src_pixels = Self::calculate_pixel_count(src_w, src_h)?;
        let out_pixels = Self::calculate_pixel_count(out_w, out_h)?;
        if rgb_plane.len() != src_pixels {
            return Err(DeviceError::Backend {
                message: format!(
                    "Mismatched float plane size: {} pixels for {src_w}x{src_h} (expected {src_pixels})",
                    rgb_plane.len()
                ),
            });
        }
        let blur = HalationBlurPass::from_recipe(recipe);
        let mut scratch = self.acquire_or_create_float_plane_scratch(
            rgb_plane,
            src_pixels,
            src_pixels.max(out_pixels),
            blur,
            uniforms,
        )?;
        self.prepare_pyramid_scratch_if_needed(&mut scratch, (src_w, src_h), recipe)?;
        let pc = create_push_constants(out_w, out_h, recipe, recipe.time, lut_floats.is_some());
        let mut stream = self.acquire_recording_stream()?;
        let custom_lut = self.record_blur_and_grade_from_scratch(
            &mut stream,
            &ScratchGradeDispatch {
                width: out_w,
                height: out_h,
                src_dims: (src_w, src_h),
                recipe,
                lut_floats,
                pc: &pc,
                blur,
                scratch: &scratch,
                kernel_mode: GradeKernelMode::CaptureSpecialized,
            },
        )?;
        self.submit_and_return_stream(stream)?;
        drop(custom_lut);
        Ok((scratch, out_pixels))
    }

    pub(super) fn dispatch_float_plane_with_uniforms_cached(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<(CheckedOutRgbScratch<'_>, usize)> {
        self.dispatch_float_window_with_uniforms_cached(
            rgb_plane,
            (width, height),
            (width, height),
            recipe,
            lut_floats,
            uniforms,
        )
    }

    pub(crate) fn process_padded_float_tile_into(
        &self,
        src_float_plane: &[[f32; RGB_CHANNELS]],
        (roi, tile, full_dims): (crate::optics::BackprojectedSourceRoi, &TileRect, (u32, u32)),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let uniforms = Self::build_uniforms_for_frame_with_noise(recipe, full_dims, dng_noise)
            .with_tile_context(tile.padded_x, tile.padded_y, full_dims.0, full_dims.1)
            .with_roi_source_window(roi.src_x, roi.src_y, roi.src_w, roi.src_h);
        let (scratch, out_pixels) = self.dispatch_float_window_with_uniforms_cached(
            src_float_plane,
            (roi.src_w, roi.src_h),
            (tile.padded_w, tile.padded_h),
            recipe,
            lut_floats,
            uniforms,
        )?;
        self.readback_into_and_return_scratch(scratch, out_pixels, dst_rgb)
    }

    #[cfg(test)]
    pub(crate) fn process_float_plane(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<Vec<u8>> {
        self.process_float_plane_with_noise(rgb_plane, width, height, recipe, lut_floats, None)
    }

    /// Grades a 32-bit `[f32; 3]` float plane on `self.device` using explicit [`FilmSimUniforms`].
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU buffer allocation/dispatch fails.
    pub fn process_float_plane_with_uniforms(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let (scratch, pixel_count) = self.dispatch_float_plane_with_uniforms_cached(
            rgb_plane, width, height, recipe, lut_floats, uniforms,
        )?;
        let out = self.readback_and_return_scratch(scratch, pixel_count);
        self.trim_scratch_buffers();
        out
    }

    pub(crate) fn process_float_plane_with_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.grade_float_plane_tiled_with_noise(
                rgb_plane,
                (width, height),
                recipe,
                lut_floats,
                dng_noise,
                binding_limit,
            );
        }
        let uniforms =
            Self::build_uniforms_for_frame_with_noise(recipe, (width, height), dng_noise);
        let (scratch, pixel_count) = self.dispatch_float_plane_with_uniforms_cached(
            rgb_plane, width, height, recipe, lut_floats, uniforms,
        )?;
        let out = self.readback_and_return_scratch(scratch, pixel_count);
        self.trim_scratch_buffers();
        out
    }

    pub(crate) fn process_padded_rgb_tile_into(
        &self,
        src_rgb_bytes: &[u8],
        (roi, tile): (crate::optics::BackprojectedSourceRoi, &TileRect),
        full_dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        let out_pixels = Self::calculate_pixel_count(tile.padded_w, tile.padded_h)?;
        let uniforms = Self::build_uniforms_for_frame(recipe, full_dims)
            .with_tile_context(tile.padded_x, tile.padded_y, full_dims.0, full_dims.1)
            .with_roi_source_window(roi.src_x, roi.src_y, roi.src_w, roi.src_h);
        let scratch = self.dispatch_rgb_window_with_uniforms_cached(
            src_rgb_bytes,
            ((roi.src_w, roi.src_h), (tile.padded_w, tile.padded_h)),
            recipe,
            lut_floats,
            uniforms,
            GradeKernelMode::CaptureSpecialized,
        )?;
        self.readback_into_and_return_scratch(scratch, out_pixels, dst_rgb)
    }
}
