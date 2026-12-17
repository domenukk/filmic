//! 8-bit `RGB8` GPU grading dispatch methods (`process_rgb*`) on [`super::FilmicComputePipeline`].

use gpu_compute::{DeviceError, Result};

use super::{
    FilmicComputePipeline, GradeKernelMode,
    scratch::{HalationBlurPass, ScratchGradeDispatch},
};
use crate::{
    color_science::LutInterpolationMode,
    constants::RGB_CHANNELS,
    cpu_reference::wavelet_denoise::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
    },
    gpu_compute_kernels::{FilmSimUniforms, create_push_constants, fill_rgb_plane_floats},
    gpu_frame_transform::plan_gpu_rgb_to_semi_planar_encode,
    native_video_bridge::YuvSampleFormat,
    optics::{backproject_tile_source_roi_with_keystone, required_source_blur_halo_px},
    pipeline::dng_opcode::DngNoiseModel,
    recipe::FilmRecipe,
    tiling::{
        copy_tile_interior_rgb, expand_and_align_roi_for_pyramid_bounded, extract_padded_rgb_tile,
        plan_tiles_for_recipe, requires_tiling,
    },
};

/// Minimum interactive scrubbing LOD edge divisor (`2×`, quarter pixel count).
pub const MIN_INTERACTIVE_LOD_DIVISOR: u32 = 2;
/// Maximum interactive scrubbing LOD edge divisor (`8×`, 1/64 pixel count).
pub const MAX_INTERACTIVE_LOD_DIVISOR: u32 = 8;
/// Default interactive scrubbing LOD edge divisor (`2×`).
pub const DEFAULT_SCRUBBING_LOD_DIVISOR: u32 = 2;

/// Frame dimensions and semi-planar chroma ordering for [`FilmicComputePipeline::grade_rgb_video_fast_to_nv12`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RgbVideoNv12Target {
    /// Upright input `RGB8` dimensions `(width, height)`.
    pub src_dims: (u32, u32),
    /// Encoded `NV12` / `NV21` output dimensions `(width, height)`.
    pub dst_dims: (u32, u32),
    /// Emit `NV21` (`VU`) chroma pair order when `true`, or `NV12` (`UV`) when `false`.
    pub swap_chroma_uv: bool,
}

/// Interactive Level-of-Detail (`lod_interact`) scaling policy for darkroom slider scrubbing vs.
/// release refinement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum InteractiveLodMode {
    /// Full target preview resolution (used on slider release and static review).
    #[default]
    Full,
    /// Coarse preview resolution dividing both dimensions by `divisor` (clamped to `[2, 8]`)
    /// during active user scrubbing before snapping back to [`Self::Full`] on release.
    Scrubbing { divisor: u32 },
}

impl InteractiveLodMode {
    /// Returns the sanitized integer edge divisor (`1` for [`Self::Full`], `[2, 8]` for [`Self::Scrubbing`]).
    #[inline]
    #[must_use]
    pub const fn effective_divisor(self) -> u32 {
        match self {
            Self::Full => 1,
            Self::Scrubbing { divisor } => {
                if divisor < MIN_INTERACTIVE_LOD_DIVISOR {
                    MIN_INTERACTIVE_LOD_DIVISOR
                } else if divisor > MAX_INTERACTIVE_LOD_DIVISOR {
                    MAX_INTERACTIVE_LOD_DIVISOR
                } else {
                    divisor
                }
            }
        }
    }
}

const fn clamp_non_zero_u32(val: u64) -> u32 {
    if val == 0 {
        1
    } else if val >= u32::MAX as u64 {
        u32::MAX
    } else {
        let [b0, b1, b2, b3, ..] = val.to_le_bytes();
        u32::from_le_bytes([b0, b1, b2, b3])
    }
}

/// Resolves target preview dimensions `(dst_w, dst_h)` for `full_dims` under `mode` and an
/// optional `target_max_edge` ceiling (`0` = no extra long-edge clamp), preserving aspect ratio
/// and guaranteeing positive dimensions `>= (1, 1)`.
#[must_use]
pub const fn resolve_interactive_preview_dims(
    (full_w, full_h): (u32, u32),
    mode: InteractiveLodMode,
    target_max_edge: u32,
) -> (u32, u32) {
    let safe_w = if full_w == 0 { 1 } else { full_w };
    let safe_h = if full_h == 0 { 1 } else { full_h };
    let long_edge = if safe_w >= safe_h { safe_w } else { safe_h };
    let (base_w, base_h) = if target_max_edge > 0 && long_edge > target_max_edge {
        let scaled_w = ((safe_w as u64) * (target_max_edge as u64) + (long_edge as u64 / 2))
            / (long_edge as u64);
        let scaled_h = ((safe_h as u64) * (target_max_edge as u64) + (long_edge as u64 / 2))
            / (long_edge as u64);
        (clamp_non_zero_u32(scaled_w), clamp_non_zero_u32(scaled_h))
    } else {
        (safe_w, safe_h)
    };
    let div = mode.effective_divisor();
    let dst_w = base_w / div;
    let dst_h = base_h / div;
    (
        if dst_w == 0 { 1 } else { dst_w },
        if dst_h == 0 { 1 } else { dst_h },
    )
}

impl FilmicComputePipeline {
    /// Processes pre-demosaiced 8-bit `RGB8` data across ROI-backprojected multi-tile windows
    /// using an explicit [`FilmSimUniforms`] block (including $3\times 3$ `HorizonKeystoneConfig`
    /// `H^{-1}` backprojection so tile seams never tear under horizon/keystone warps).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are invalid or GPU tile dispatch fails.
    #[expect(
        clippy::cast_precision_loss,
        reason = "bounded image dimensions (< 65536) fit losslessly in f32"
    )]
    pub fn process_rgb_tiled_with_uniforms(
        &self,
        rgb_bytes: &[u8],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        Self::validate_rgb_input_size(rgb_bytes, width, height, pixel_count)?;
        let total_rgb_bytes = pixel_count.saturating_mul(RGB_CHANNELS);
        let retain = self.retain_scratch();
        let _air_guard = crate::color_science::estimate_global_airlight_for_rgb8(
            rgb_bytes,
            width,
            height,
            recipe,
            uniforms.negative_scan_config(),
        )
        .map(crate::color_science::TiledAirlightOverrideGuard::install);
        let plan = plan_tiles_for_recipe(width, height, max_storage_buffer_binding_size, recipe);
        let src_blur_halo = required_source_blur_halo_px(width, height, recipe, false);
        let aspect = (width.max(1) as f32) / (height.max(1) as f32);
        let keystone_opt = uniforms.keystone_inv_matrix_for_aspect(aspect);
        let mut full_out = vec![0u8; total_rgb_bytes];
        let mut graded_tile_buf = Vec::new();

        for (idx, tile) in plan.tiles.iter().enumerate() {
            if idx > 0 {
                crate::workload_priority::yield_to_live_preview_if_active();
            }
            let base_roi = backproject_tile_source_roi_with_keystone(
                tile,
                (width, height),
                recipe,
                src_blur_halo,
                keystone_opt.as_ref(),
            );
            let roi = expand_and_align_roi_for_pyramid_bounded(
                base_roi,
                (width, height),
                recipe,
                false,
                max_storage_buffer_binding_size,
            );
            let roi_rect = roi.as_extraction_tile_rect();
            let src_rgb =
                extract_padded_rgb_tile(&rgb_bytes[..total_rgb_bytes], width, height, &roi_rect);
            let tile_uniforms = uniforms
                .with_tile_context(tile.padded_x, tile.padded_y, width, height)
                .with_roi_source_window(roi.src_x, roi.src_y, roi.src_w, roi.src_h);
            let scratch = self.dispatch_rgb_window_with_uniforms_cached(
                &src_rgb,
                ((roi.src_w, roi.src_h), (tile.padded_w, tile.padded_h)),
                recipe,
                lut_floats,
                tile_uniforms,
                GradeKernelMode::CaptureSpecialized,
            )?;
            let out_pixels = (tile.padded_w as usize).saturating_mul(tile.padded_h as usize);
            graded_tile_buf.resize(out_pixels.saturating_mul(RGB_CHANNELS), 0);
            self.readback_into_and_return_scratch(scratch, out_pixels, &mut graded_tile_buf)?;
            copy_tile_interior_rgb(&mut full_out, width, &graded_tile_buf, tile);
        }
        drop(retain);
        Ok(full_out)
    }

    /// Processes pre-demosaiced 8-bit `RGB8` data using an explicit [`FilmSimUniforms`] block
    /// (supporting 8-band `OKLCH` hue shifts, dynamic $17^3\text{–}65^3$ `LutColorSpace` +
    /// `LutInterpolationMode`, `FilmFormatGauge`, DIR coupler, `NegativeScanConfig`, and
    /// $3\times 3$ `HorizonKeystoneConfig`).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process_rgb_with_uniforms(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        uniforms: FilmSimUniforms,
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.process_rgb_tiled_with_uniforms(
                rgb_bytes,
                (width, height),
                recipe,
                lut_floats,
                uniforms,
                binding_limit,
            );
        }
        let out = self.process_rgb_with_uniforms_cached(
            rgb_bytes, width, height, recipe, lut_floats, uniforms,
        );
        self.trim_scratch_buffers();
        out
    }

    /// Processes pre-demosaiced 8-bit RGB data through `passthrough`, `blur_buffer` (H+V),
    /// and `film_grade_image` on `self.device`, returning 8-bit `RGB8` `Vec<u8>`.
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
        Self::ensure_positive_dimensions(width, height)?;
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return self.grade_rgba_tiled(
                rgb_bytes,
                width,
                height,
                recipe,
                lut_floats,
                binding_limit,
            );
        }
        let uniforms = Self::build_uniforms_for_frame(recipe, (width, height));
        let out = self.process_rgb_with_uniforms_cached(
            rgb_bytes, width, height, recipe, lut_floats, uniforms,
        );
        self.trim_scratch_buffers();
        out
    }

    /// Processes pre-demosaiced 8-bit RGB data on `self.device`, writing the graded 8-bit output
    /// directly into `dst_rgb` without allocating a new `Vec<u8>`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process_rgb_into(
        &self,
        rgb_bytes: &[u8],
        dst_rgb: &mut [u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<()> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let rgb_len = pixel_count.saturating_mul(RGB_CHANNELS);
        if rgb_bytes.len() < rgb_len || dst_rgb.len() < rgb_len {
            return Err(DeviceError::Backend {
                message: format!(
                    "process_rgb_into buffers too small for {width}x{height}: src {} B, dst {} B, need {rgb_len} B",
                    rgb_bytes.len(),
                    dst_rgb.len()
                ),
            });
        }
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            let graded =
                self.grade_rgba_tiled(rgb_bytes, width, height, recipe, lut_floats, binding_limit)?;
            let copy_len = graded.len().min(dst_rgb.len());
            dst_rgb[..copy_len].copy_from_slice(&graded[..copy_len]);
            return Ok(());
        }
        let uniforms = Self::build_uniforms_for_frame(recipe, (width, height));
        let scratch = self.dispatch_rgb_with_uniforms_cached(
            rgb_bytes, width, height, recipe, lut_floats, uniforms,
        )?;
        let res = self.readback_into_and_return_scratch(scratch, pixel_count, dst_rgb);
        self.trim_scratch_buffers();
        res
    }

    /// Processes pre-demosaiced 8-bit RGB live viewfinder frames into `dst_rgb` using
    /// `GradeKernelMode::VideoFast` (`PREVIEW = true`: 3×3 bilateral, 2-octave grain,
    /// 0-`pow()` Selwyn curve) + [`LutInterpolationMode::Tetrahedral`], keeping still captures
    /// on `CaptureSpecialized` + `MonotonePchip`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/buffers are invalid or GPU execution fails.
    pub fn process_rgb_live_preview_into(
        &self,
        rgb_bytes: &[u8],
        dst_rgb: &mut [u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<()> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let rgb_len = pixel_count.saturating_mul(RGB_CHANNELS);
        if rgb_bytes.len() < rgb_len || dst_rgb.len() < rgb_len {
            return Err(DeviceError::Backend {
                message: format!(
                    "process_rgb_live_preview_into buffers too small for {width}x{height}: src {} B, dst {} B, need {rgb_len} B",
                    rgb_bytes.len(),
                    dst_rgb.len()
                ),
            });
        }
        let clean_recipe = recipe.without_preview_overlays();
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            let graded = self.grade_rgba_tiled(
                rgb_bytes,
                width,
                height,
                &clean_recipe,
                lut_floats,
                binding_limit,
            )?;
            let copy_len = graded.len().min(dst_rgb.len());
            dst_rgb[..copy_len].copy_from_slice(&graded[..copy_len]);
            return Ok(());
        }
        let uniforms = Self::build_uniforms_for_frame(&clean_recipe, (width, height))
            .with_lut_interpolation(LutInterpolationMode::Tetrahedral);
        let scratch = self.dispatch_rgb_window_with_uniforms_cached(
            &rgb_bytes[..rgb_len],
            ((width, height), (width, height)),
            &clean_recipe,
            lut_floats,
            uniforms,
            GradeKernelMode::VideoFast,
        )?;
        let res =
            self.readback_into_and_return_scratch(scratch, pixel_count, &mut dst_rgb[..rgb_len]);
        self.trim_scratch_if_oversized(pixel_count);
        res
    }

    fn dispatch_scene_rec2020_fused_vst_cached(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        raw_recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        vst_cfg: &WaveletDenoiseConfig,
    ) -> Result<Vec<u8>> {
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let mut grade_recipe = raw_recipe.clone();
        grade_recipe.denoise_luma = 0.0;
        grade_recipe.denoise_chroma = 0.0;
        let base_u =
            Self::build_uniforms_for_frame_with_noise(&grade_recipe, (width, height), dng_noise)
                .with_scene_linear_rec2020(
                    grade_recipe.effective_temperature_k(),
                    grade_recipe.effective_tint(),
                );
        let uniforms = lut_floats.map_or(base_u, |l| base_u.with_inferred_lut_dim(l));
        let blur = HalationBlurPass::from_recipe(&grade_recipe);
        let mut scratch = self.acquire_or_grow_scratch(pixel_count, blur, uniforms)?;
        self.prepare_pyramid_scratch_if_needed(&mut scratch, (width, height), &grade_recipe)?;
        let vst = self.acquire_or_grow_vst_scratch(pixel_count, vst_cfg, (width, height), None)?;
        vst.in_buf.with_mut_slice(|dst| {
            fill_rgb_plane_floats(&mut dst[..pixel_count], &rgb_plane[..pixel_count]);
        })?;
        let pc = create_push_constants(
            width,
            height,
            &grade_recipe,
            grade_recipe.time,
            lut_floats.is_some(),
        );
        let mut stream = self.acquire_recording_stream()?;
        self.record_denoise_vst_atrous(
            &mut stream,
            (width, height),
            &vst.in_buf,
            &scratch.intermediate_buf,
            &vst,
            vst_cfg.scale_mode.num_scales(),
        )?;
        stream.barrier_compute()?;
        let custom_lut = self.record_blur_and_grade_from_scratch(
            &mut stream,
            &ScratchGradeDispatch {
                width,
                height,
                src_dims: (width, height),
                recipe: &grade_recipe,
                lut_floats,
                pc: &pc,
                blur,
                scratch: &scratch,
                kernel_mode: GradeKernelMode::CaptureSpecialized,
            },
        )?;
        self.submit_and_return_stream(stream)?;
        drop(custom_lut);
        self.return_vst_scratch(vst);
        let out = self.readback_and_return_scratch(scratch, pixel_count);
        self.trim_scratch_if_oversized(pixel_count);
        out
    }

    /// Grades a borrowed unbounded `Linear Rec.2020 (D65)` scene-referred float plane on
    /// `self.device` with single-submission fused Generalized Anscombe VST (using `scale_mode`,
    /// e.g. [`WaveletScaleMode::Preview3Scale`] for Darkroom scrubbing) + blur/pyramid +
    /// `film_grade_image` + `pack_rgb8`, avoiding host clones and intermediate GPU readbacks.
    ///
    /// Automatically switches to multi-submission GPU tiling when `width × height × 16` exceeds
    /// the platform dispatch budget (`32 MiB` on mobile, up to `256 MiB` on desktop).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU execution fails.
    pub fn process_scene_rec2020_with_vst_and_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        scale_mode: WaveletScaleMode,
    ) -> Result<Vec<u8>> {
        self.process_scene_rec2020_with_vst_and_noise_with_limit(
            rgb_plane,
            dims,
            recipe,
            lut_floats,
            dng_noise,
            (scale_mode, self.effective_max_storage_binding_bytes()),
        )
    }

    /// Variant of [`Self::process_scene_rec2020_with_vst_and_noise`] accepting an explicit
    /// `(scale_mode, binding_limit)` pair for deterministic mobile vs desktop tiling parity tests.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/slice length are invalid or GPU execution fails.
    pub fn process_scene_rec2020_with_vst_and_noise_with_limit(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        (scale_mode, binding_limit): (WaveletScaleMode, u64),
    ) -> Result<Vec<u8>> {
        Self::ensure_positive_dimensions(width, height)?;
        let raw_recipe = recipe.for_raw_input();
        if requires_tiling(width, height, binding_limit) {
            return self.grade_scene_rec2020_plane_tiled_with_vst_and_noise(
                rgb_plane,
                (width, height),
                &raw_recipe,
                lut_floats,
                dng_noise,
                (scale_mode, binding_limit),
            );
        }
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        if rgb_plane.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Scene Rec.2020 plane too short: {} pixels for {width}x{height} (need {pixel_count})",
                    rgb_plane.len()
                ),
            });
        }
        let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
            &raw_recipe,
            dng_noise,
            raw_recipe.film_stock,
            scale_mode,
        );
        if !vst_cfg.is_active() {
            let uniforms =
                Self::build_uniforms_for_frame_with_noise(&raw_recipe, (width, height), dng_noise)
                    .with_scene_linear_rec2020(
                        raw_recipe.effective_temperature_k(),
                        raw_recipe.effective_tint(),
                    );
            let (scratch, out_pixels) = self.dispatch_float_plane_with_uniforms_cached(
                &rgb_plane[..pixel_count],
                width,
                height,
                &raw_recipe,
                lut_floats,
                uniforms,
            )?;
            let out = self.readback_and_return_scratch(scratch, out_pixels);
            self.trim_scratch_if_oversized(out_pixels);
            return out;
        }
        self.dispatch_scene_rec2020_fused_vst_cached(
            rgb_plane,
            (width, height),
            &raw_recipe,
            lut_floats,
            dng_noise,
            &vst_cfg,
        )
    }

    /// Zero-allocation variant of [`Self::process_display_rec2020_plane_with_noise`] that borrows
    /// `rgb_plane` and writes graded `RGB8` bytes directly into `dst_rgb`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/buffers are invalid or GPU execution fails.
    pub fn process_display_rec2020_plane_into_with_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        dst_rgb: &mut [u8],
    ) -> Result<()> {
        Self::ensure_positive_dimensions(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let rgb_len = pixel_count.saturating_mul(RGB_CHANNELS);
        if rgb_plane.len() < pixel_count || dst_rgb.len() < rgb_len {
            return Err(DeviceError::Backend {
                message: format!(
                    "process_display_rec2020_plane_into buffers too small for {width}x{height}: plane {} px, dst {} B",
                    rgb_plane.len(),
                    dst_rgb.len()
                ),
            });
        }
        let rgb_recipe = recipe.for_rgb_input();
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            let out = self.grade_display_rec2020_plane_tiled_with_noise(
                &rgb_plane[..pixel_count],
                (width, height),
                &rgb_recipe,
                lut_floats,
                dng_noise,
                binding_limit,
            )?;
            dst_rgb[..rgb_len].copy_from_slice(&out[..rgb_len]);
            return Ok(());
        }
        let uniforms =
            Self::build_uniforms_for_frame_with_noise(&rgb_recipe, (width, height), dng_noise)
                .with_display_rec2020();
        let (scratch, out_pixels) = self.dispatch_float_plane_with_uniforms_cached(
            &rgb_plane[..pixel_count],
            width,
            height,
            &rgb_recipe,
            lut_floats,
            uniforms,
        )?;
        let res =
            self.readback_into_and_return_scratch(scratch, out_pixels, &mut dst_rgb[..rgb_len]);
        self.trim_scratch_if_oversized(out_pixels);
        res
    }

    /// Processes pre-demosaiced 8-bit RGB video frames in place using the fast video grading kernel
    /// (live-viewfinder-matched 3×3 bilateral + 2-octave integer-hash grain + tetrahedral LUT).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process_rgb_video_in_place(
        &self,
        rgb_bytes: &mut [u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<()> {
        Self::ensure_positive_dimensions(width, height)?;
        let mut clean_recipe = recipe.without_preview_overlays();
        clean_recipe.denoise_luma = 0.0;
        clean_recipe.denoise_chroma = 0.0;
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            let graded = self.grade_rgba_tiled(
                rgb_bytes,
                width,
                height,
                &clean_recipe,
                lut_floats,
                binding_limit,
            )?;
            rgb_bytes.copy_from_slice(&graded);
            return Ok(());
        }
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let uniforms = Self::build_uniforms_for_frame(&clean_recipe, (width, height))
            .with_lut_interpolation(LutInterpolationMode::Tetrahedral);
        let scratch = self.dispatch_rgb_window_with_uniforms_cached(
            rgb_bytes,
            ((width, height), (width, height)),
            &clean_recipe,
            lut_floats,
            uniforms,
            GradeKernelMode::VideoFast,
        )?;
        let res = self.readback_into_and_return_scratch(scratch, pixel_count, rgb_bytes);
        self.trim_scratch_if_oversized(pixel_count);
        res
    }

    /// Grades an untiled 8-bit `RGB8` video frame with `GradeKernelMode::VideoFast` and chains
    /// `OP_RGB_TO_NV12` / `NV21` directly from `packed_rgb8_buf` inside the same GPU submission,
    /// reading back only `1.5 B/px` (`Y` + `UV`/`VU`) into `consume` with zero CPU `RGB8` readback.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if the frame requires tiling, `target.dst_dims` is not
    /// `4×2`-aligned, `rgb_bytes` is too short, or GPU execution fails.
    pub fn grade_rgb_video_fast_to_nv12<F>(
        &self,
        rgb_bytes: &[u8],
        target: RgbVideoNv12Target,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        consume: F,
    ) -> Result<()>
    where
        F: FnOnce(&[u8]),
    {
        let src_dims = target.src_dims;
        let (width, height) = src_dims;
        Self::ensure_positive_dimensions(width, height)?;
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            return Err(DeviceError::Backend {
                message: "grade_rgb_video_fast_to_nv12 requires untiled frame".to_owned(),
            });
        }
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        Self::validate_rgb_input_size(rgb_bytes, width, height, pixel_count)?;
        let nv12_plan = plan_gpu_rgb_to_semi_planar_encode(
            src_dims,
            target.dst_dims,
            YuvSampleFormat::Sdr8,
            target.swap_chroma_uv,
        )?;
        let mut clean_recipe = recipe.without_preview_overlays();
        clean_recipe.denoise_luma = 0.0;
        clean_recipe.denoise_chroma = 0.0;
        let base_u = Self::build_uniforms_for_frame(&clean_recipe, src_dims)
            .with_lut_interpolation(LutInterpolationMode::Tetrahedral);
        let uniforms = lut_floats.map_or(base_u, |l| base_u.with_inferred_lut_dim(l));
        let blur = HalationBlurPass::from_recipe(&clean_recipe);
        let mut scratch = self.acquire_or_create_rgb_scratch(
            rgb_bytes,
            pixel_count,
            pixel_count,
            blur,
            uniforms,
        )?;
        let nv12_sc = match self.acquire_or_grow_transform_scratch(1, nv12_plan.dst_words) {
            Ok(sc) => sc,
            Err(err) => {
                self.return_scratch_buffers(scratch);
                return Err(err);
            }
        };
        let run_res = (|| -> Result<()> {
            self.prepare_pyramid_scratch_if_needed(&mut scratch, src_dims, &clean_recipe)?;
            let pc = create_push_constants(
                width,
                height,
                &clean_recipe,
                clean_recipe.time,
                lut_floats.is_some(),
            );
            let mut stream = self.acquire_recording_stream()?;
            self.record_rgb8_unpack(&mut stream, pixel_count, &scratch)?;
            let custom_lut = self.record_blur_and_grade_from_scratch(
                &mut stream,
                &ScratchGradeDispatch {
                    width,
                    height,
                    src_dims,
                    recipe: &clean_recipe,
                    lut_floats,
                    pc: &pc,
                    blur,
                    scratch: &scratch,
                    kernel_mode: GradeKernelMode::VideoFast,
                },
            )?;
            stream.barrier_compute()?;
            self.record_frame_transform_pass(
                &mut stream,
                &scratch.packed_rgb8_buf,
                &nv12_sc.dst_words,
                nv12_plan.pc,
            )?;
            self.submit_and_return_stream(stream)?;
            drop(custom_lut);
            nv12_sc.dst_words.with_slice(|words| {
                let bytes: &[u8] = bytemuck::cast_slice(&words[..nv12_plan.dst_words]);
                consume(&bytes[..nv12_plan.frame_bytes]);
            })
        })();
        self.return_transform_scratch(nv12_sc);
        self.return_scratch_buffers(scratch);
        self.trim_scratch_if_oversized(pixel_count);
        run_res
    }

    /// Processes pre-demosaiced 8-bit RGB data in place on `self.device`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if buffer allocation, dispatch, or readback fails.
    pub fn process_rgb_in_place(
        &self,
        rgb_bytes: &mut [u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
    ) -> Result<()> {
        Self::ensure_positive_dimensions(width, height)?;
        let binding_limit = self.effective_max_storage_binding_bytes();
        if requires_tiling(width, height, binding_limit) {
            let graded =
                self.grade_rgba_tiled(rgb_bytes, width, height, recipe, lut_floats, binding_limit)?;
            rgb_bytes.copy_from_slice(&graded);
            return Ok(());
        }
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let uniforms = Self::build_uniforms_for_frame(recipe, (width, height));
        let scratch = self.dispatch_rgb_with_uniforms_cached(
            rgb_bytes, width, height, recipe, lut_floats, uniforms,
        )?;
        let res = self.readback_into_and_return_scratch(scratch, pixel_count, rgb_bytes);
        self.trim_scratch_buffers();
        res
    }

    /// Processes pre-demosaiced 8-bit RGB data asynchronously (`wasm32-unknown-unknown` WebGPU).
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
        self.ensure_non_tiled_for_async(width, height)?;
        let pixel_count = Self::calculate_pixel_count(width, height)?;
        let uniforms = Self::build_uniforms_for_frame(recipe, (width, height));
        let scratch = self.dispatch_rgb_with_uniforms_cached(
            rgb_bytes, width, height, recipe, lut_floats, uniforms,
        )?;
        let out = self
            .readback_async_and_return_scratch(scratch, pixel_count)
            .await;
        self.trim_scratch_if_oversized(pixel_count);
        out
    }
}
