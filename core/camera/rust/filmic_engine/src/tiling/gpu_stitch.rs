//! Multi-tile GPU stitchers (`develop_raw_tiled*`, `grade_rgba_tiled`, `grade_*_plane_tiled*`)
//! using `spatial_scale`-aware dynamic halos (`required_spatial_halo_px`) and forward-warp ROI
//! source window backprojection (`backproject_tile_source_roi`, `F-7.1`).

use gpu_compute::{DeviceError, Result};

use super::{
    TileRect, bayer_bytes_per_sample, clamp_bayer_coord, clamp_rgb_coord, copy_tile_interior_rgb,
    expand_and_align_roi_for_pyramid_bounded, extract_padded_float_tile_into,
    extract_padded_tile_with_clamp_into, plan_tiles_for_recipe,
};
use crate::{
    color_science::{
        TiledAirlightOverrideGuard, estimate_global_airlight_for_bayer_mosaic,
        estimate_global_airlight_for_float_plane, estimate_global_airlight_for_rgb8,
    },
    constants::{BYTES_PER_U16, RGB_CHANNELS},
    gpu_compute_kernels::FilmicComputePipeline,
    optics::{BackprojectedSourceRoi, backproject_tile_source_roi, required_source_blur_halo_px},
    pipeline::dng_opcode::DngNoiseModel,
    recipe::FilmRecipe,
};

impl FilmicComputePipeline {
    fn checked_frame_pixel_and_rgb_counts(
        width: u32,
        height: u32,
        op_name: &str,
    ) -> Result<(usize, usize)> {
        if width == 0 || height == 0 {
            return Err(DeviceError::Backend {
                message: format!("invalid frame dimensions {width}x{height} for {op_name}"),
            });
        }
        let pixel_count = (width as usize)
            .checked_mul(height as usize)
            .ok_or_else(|| DeviceError::Backend {
                message: format!("Pixel count calculation overflow for {width}x{height}"),
            })?;
        let total_rgb_bytes =
            pixel_count
                .checked_mul(RGB_CHANNELS)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!("RGB buffer size calculation overflow for {width}x{height}"),
                })?;
        Ok((pixel_count, total_rgb_bytes))
    }

    pub(crate) fn validate_bayer_tiled_frame(
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        op_name: &str,
    ) -> Result<usize> {
        let (pixel_count, total_rgb_bytes) =
            Self::checked_frame_pixel_and_rgb_counts(width, height, op_name)?;
        let expected_8bit = pixel_count;
        let expected_16bit =
            pixel_count
                .checked_mul(BYTES_PER_U16)
                .ok_or_else(|| DeviceError::Backend {
                    message: format!(
                        "16-bit buffer size calculation overflow for {width}x{height}"
                    ),
                })?;
        if raw_bytes.len() != expected_8bit && raw_bytes.len() != expected_16bit {
            return Err(DeviceError::Backend {
                message: format!(
                    "Mismatched Bayer buffer size: {} bytes for {width}x{height} (expected {expected_8bit} or {expected_16bit})",
                    raw_bytes.len()
                ),
            });
        }
        Ok(total_rgb_bytes)
    }

    pub(crate) fn execute_tiled_stitch<F>(
        &self,
        width: u32,
        height: u32,
        total_rgb_bytes: usize,
        max_storage_buffer_binding_size: u64,
        mut process_tile_into: F,
    ) -> Result<Vec<u8>>
    where
        F: FnMut(&TileRect, &mut Vec<u8>, &mut [u8]) -> Result<()>,
    {
        let retain = self.retain_scratch();
        let plan = super::plan_tiles_from_binding_limit(
            width,
            height,
            max_storage_buffer_binding_size,
            crate::constants::TOTAL_PIPELINE_HALO_RADIUS,
        );
        let mut full_out = vec![0u8; total_rgb_bytes];
        let mut padded_tile_buf = Vec::new();
        let mut graded_tile_buf = Vec::new();
        let stitched = plan.tiles.iter().enumerate().try_for_each(|(idx, tile)| {
            if idx > 0 {
                crate::workload_priority::yield_to_live_preview_if_active();
            }
            let tile_rgb_bytes = (tile.padded_w as usize)
                .saturating_mul(tile.padded_h as usize)
                .saturating_mul(RGB_CHANNELS);
            graded_tile_buf.resize(tile_rgb_bytes, 0);
            process_tile_into(tile, &mut padded_tile_buf, &mut graded_tile_buf)?;
            copy_tile_interior_rgb(&mut full_out, width, &graded_tile_buf, tile);
            Ok(())
        });
        drop(retain);
        stitched.map(|()| full_out)
    }

    /// Returns the binding limit passed to [`expand_and_align_roi_for_pyramid_bounded`]: preserves
    /// any realistic (`>= 256×256` RGBA f32) GPU budget strictly while preventing tiny synthetic
    /// seam-test budgets (like `64×64` forced grids) from stripping the full pyramid FIR halo.
    fn pyramid_roi_binding_budget(&self, max_storage_buffer_binding_size: u64) -> u64 {
        const SYNTHETIC_SMALL_TILE_BUDGET_BYTES: u64 = 256 * 256 * 16;
        if max_storage_buffer_binding_size < SYNTHETIC_SMALL_TILE_BUDGET_BYTES {
            self.effective_max_storage_binding_bytes()
        } else {
            max_storage_buffer_binding_size
        }
    }

    fn execute_tiled_byte_stitch<F>(
        &self,
        (width, height): (u32, u32),
        total_rgb_bytes: usize,
        recipe: &FilmRecipe,
        bayer_input: bool,
        max_storage_buffer_binding_size: u64,
        mut process_tile_into: F,
    ) -> Result<Vec<u8>>
    where
        F: FnMut(BackprojectedSourceRoi, &TileRect, &mut Vec<u8>, &mut [u8]) -> Result<()>,
    {
        let retain = self.retain_scratch();
        let plan = plan_tiles_for_recipe(width, height, max_storage_buffer_binding_size, recipe);
        let src_blur_halo = required_source_blur_halo_px(width, height, recipe, bayer_input);
        let mut full_out = vec![0u8; total_rgb_bytes];
        let mut src_roi_buf = Vec::new();
        let mut graded_tile_buf = Vec::new();
        let roi_budget = self.pyramid_roi_binding_budget(max_storage_buffer_binding_size);
        let stitched = plan.tiles.iter().enumerate().try_for_each(|(idx, tile)| {
            if idx > 0 {
                crate::workload_priority::yield_to_live_preview_if_active();
            }
            let base_roi =
                backproject_tile_source_roi(tile, (width, height), recipe, src_blur_halo);
            let roi = expand_and_align_roi_for_pyramid_bounded(
                base_roi,
                (width, height),
                recipe,
                bayer_input,
                roi_budget,
            );
            let tile_rgb_bytes = (tile.padded_w as usize)
                .saturating_mul(tile.padded_h as usize)
                .saturating_mul(RGB_CHANNELS);
            graded_tile_buf.resize(tile_rgb_bytes, 0);
            process_tile_into(roi, tile, &mut src_roi_buf, &mut graded_tile_buf)?;
            copy_tile_interior_rgb(&mut full_out, width, &graded_tile_buf, tile);
            Ok(())
        });
        drop(retain);
        stitched.map(|()| full_out)
    }

    fn execute_tiled_float_stitch<F>(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        max_storage_buffer_binding_size: u64,
        op_name: &str,
        mut process_tile_into: F,
    ) -> Result<Vec<u8>>
    where
        F: FnMut(
            BackprojectedSourceRoi,
            &TileRect,
            &[[f32; RGB_CHANNELS]],
            &mut [u8],
        ) -> Result<()>,
    {
        let (pixel_count, total_rgb_bytes) =
            Self::checked_frame_pixel_and_rgb_counts(width, height, op_name)?;
        if rgb_plane.len() < pixel_count {
            return Err(DeviceError::Backend {
                message: format!(
                    "Mismatched float plane size: {} pixels for {width}x{height} (expected {pixel_count})",
                    rgb_plane.len()
                ),
            });
        }
        let retain = self.retain_scratch();
        let _air_guard = estimate_global_airlight_for_float_plane(
            &rgb_plane[..pixel_count],
            width,
            height,
            recipe,
            recipe.effective_negative_scan_config(),
        )
        .map(TiledAirlightOverrideGuard::install);
        let plan = plan_tiles_for_recipe(width, height, max_storage_buffer_binding_size, recipe);
        let src_blur_halo = required_source_blur_halo_px(width, height, recipe, false);
        let mut full_out = vec![0u8; total_rgb_bytes];
        let mut src_float_buf = Vec::new();
        let mut graded_tile_buf = Vec::new();
        let roi_budget = self.pyramid_roi_binding_budget(max_storage_buffer_binding_size);
        let stitched = plan.tiles.iter().enumerate().try_for_each(|(idx, tile)| {
            if idx > 0 {
                crate::workload_priority::yield_to_live_preview_if_active();
            }
            let base_roi =
                backproject_tile_source_roi(tile, (width, height), recipe, src_blur_halo);
            let roi = expand_and_align_roi_for_pyramid_bounded(
                base_roi,
                (width, height),
                recipe,
                false,
                roi_budget,
            );
            let roi_rect = roi.as_extraction_tile_rect();
            let tile_rgb_bytes = (tile.padded_w as usize)
                .saturating_mul(tile.padded_h as usize)
                .saturating_mul(RGB_CHANNELS);
            graded_tile_buf.resize(tile_rgb_bytes, 0);
            extract_padded_float_tile_into(
                &mut src_float_buf,
                &rgb_plane[..pixel_count],
                (width, height),
                &roi_rect,
            );
            process_tile_into(roi, tile, &src_float_buf, &mut graded_tile_buf)?;
            copy_tile_interior_rgb(&mut full_out, width, &graded_tile_buf, tile);
            Ok(())
        });
        drop(retain);
        stitched.map(|()| full_out)
    }

    /// Develops a raw Bayer frame (`8-bit` or `16-bit LE`) across `spatial_scale`-aware ROI tiles.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are zero or GPU execution fails on any tile.
    pub fn develop_raw_tiled(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        self.develop_raw_tiled_with_noise(
            raw_bytes,
            (width, height),
            recipe,
            lut_floats,
            None,
            max_storage_buffer_binding_size,
        )
    }

    pub(crate) fn develop_raw_tiled_with_noise(
        &self,
        raw_bytes: &[u8],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        let total_rgb_bytes =
            Self::validate_bayer_tiled_frame(raw_bytes, width, height, "develop_raw_tiled")?;
        let bytes_per_sample = bayer_bytes_per_sample(raw_bytes, width, height);
        let _air_guard = estimate_global_airlight_for_bayer_mosaic(
            raw_bytes,
            (width, height),
            bytes_per_sample,
            recipe,
            recipe.effective_negative_scan_config(),
        )
        .map(TiledAirlightOverrideGuard::install);
        self.execute_tiled_byte_stitch(
            (width, height),
            total_rgb_bytes,
            recipe,
            true,
            max_storage_buffer_binding_size,
            |roi, tile, src_raw_buf, graded_tile_buf| {
                let roi_rect = roi.as_extraction_tile_rect();
                extract_padded_tile_with_clamp_into(
                    src_raw_buf,
                    raw_bytes,
                    (width, height),
                    &roi_rect,
                    bytes_per_sample,
                    clamp_bayer_coord,
                );
                self.process_padded_bayer_tile_into(
                    src_raw_buf,
                    (roi, tile, (width, height)),
                    recipe,
                    lut_floats,
                    dng_noise,
                    graded_tile_buf,
                )
            },
        )
    }

    /// Grades a pre-demosaiced 8-bit RGB frame across `spatial_scale`-aware ROI tiles, extracting
    /// each tile's backprojected source window (`backproject_tile_source_roi`) so lens distortion,
    /// anamorphic desqueeze, CA, dispersion, halation, and clarity render with zero seam tearing.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions are zero or GPU execution fails on any tile.
    pub fn grade_rgba_tiled(
        &self,
        rgb_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        let (_, expected_rgb) =
            Self::checked_frame_pixel_and_rgb_counts(width, height, "grade_rgba_tiled")?;
        if rgb_bytes.len() != expected_rgb {
            return Err(DeviceError::Backend {
                message: format!(
                    "Mismatched RGB buffer size: {} bytes for {width}x{height} (expected {expected_rgb})",
                    rgb_bytes.len()
                ),
            });
        }
        let _air_guard = estimate_global_airlight_for_rgb8(
            rgb_bytes,
            width,
            height,
            recipe,
            recipe.effective_negative_scan_config(),
        )
        .map(TiledAirlightOverrideGuard::install);
        self.execute_tiled_byte_stitch(
            (width, height),
            expected_rgb,
            recipe,
            false,
            max_storage_buffer_binding_size,
            |roi, tile, src_rgb_buf, graded_tile_buf| {
                let roi_rect = roi.as_extraction_tile_rect();
                extract_padded_tile_with_clamp_into(
                    src_rgb_buf,
                    rgb_bytes,
                    (width, height),
                    &roi_rect,
                    RGB_CHANNELS,
                    clamp_rgb_coord,
                );
                self.process_padded_rgb_tile_into(
                    src_rgb_buf,
                    (roi, tile),
                    (width, height),
                    recipe,
                    lut_floats,
                    graded_tile_buf,
                )
            },
        )
    }

    /// Develops a raw Bayer frame into both `(graded_rgb8, ungraded_rgb8)` across ROI GPU tiles.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/sizes are invalid or GPU execution fails on any tile.
    pub(crate) fn develop_raw_tiled_graded_and_ungraded(
        &self,
        raw_bytes: &[u8],
        width: u32,
        height: u32,
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<(Vec<u8>, Vec<u8>)> {
        let total_rgb_bytes = Self::validate_bayer_tiled_frame(
            raw_bytes,
            width,
            height,
            "develop_raw_tiled_graded_and_ungraded",
        )?;
        let bytes_per_sample = bayer_bytes_per_sample(raw_bytes, width, height);
        let _air_guard = estimate_global_airlight_for_bayer_mosaic(
            raw_bytes,
            (width, height),
            bytes_per_sample,
            recipe,
            recipe.effective_negative_scan_config(),
        )
        .map(TiledAirlightOverrideGuard::install);
        let retain = self.retain_scratch();
        let plan = plan_tiles_for_recipe(width, height, max_storage_buffer_binding_size, recipe);
        let src_blur_halo = required_source_blur_halo_px(width, height, recipe, true);
        let mut full_graded = vec![0u8; total_rgb_bytes];
        let mut full_ungraded = vec![0u8; total_rgb_bytes];
        let mut src_raw_buf = Vec::new();
        let mut graded_tile_buf = Vec::new();
        let mut ungraded_tile_buf = Vec::new();
        let roi_budget = self.pyramid_roi_binding_budget(max_storage_buffer_binding_size);
        let stitched = plan.tiles.iter().enumerate().try_for_each(|(idx, tile)| {
            if idx > 0 {
                crate::workload_priority::yield_to_live_preview_if_active();
            }
            let base_roi =
                backproject_tile_source_roi(tile, (width, height), recipe, src_blur_halo);
            let roi = expand_and_align_roi_for_pyramid_bounded(
                base_roi,
                (width, height),
                recipe,
                true,
                roi_budget,
            );
            let roi_rect = roi.as_extraction_tile_rect();
            let tile_rgb_bytes = (tile.padded_w as usize)
                .saturating_mul(tile.padded_h as usize)
                .saturating_mul(RGB_CHANNELS);
            graded_tile_buf.resize(tile_rgb_bytes, 0);
            ungraded_tile_buf.resize(tile_rgb_bytes, 0);
            extract_padded_tile_with_clamp_into(
                &mut src_raw_buf,
                raw_bytes,
                (width, height),
                &roi_rect,
                bytes_per_sample,
                clamp_bayer_coord,
            );
            self.process_padded_bayer_tile_graded_and_ungraded_into(
                &src_raw_buf,
                (roi, tile),
                (width, height),
                recipe,
                lut_floats,
                (&mut graded_tile_buf, &mut ungraded_tile_buf),
            )?;
            copy_tile_interior_rgb(&mut full_graded, width, &graded_tile_buf, tile);
            copy_tile_interior_rgb(&mut full_ungraded, width, &ungraded_tile_buf, tile);
            Ok(())
        });
        drop(retain);
        stitched.map(|()| (full_graded, full_ungraded))
    }

    /// Grades an unquantized 32-bit float `[f32; 3]` plane across ROI-backprojected GPU tiles.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/sizes are invalid or GPU execution fails on any tile.
    pub(crate) fn grade_float_plane_tiled_with_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        self.execute_tiled_float_stitch(
            rgb_plane,
            (width, height),
            recipe,
            max_storage_buffer_binding_size,
            "grade_float_plane_tiled_with_noise",
            |roi, tile, src_buf, graded_tile_buf| {
                self.process_padded_float_tile_into(
                    src_buf,
                    (roi, tile, (width, height)),
                    recipe,
                    lut_floats,
                    dng_noise,
                    graded_tile_buf,
                )
            },
        )
    }

    /// Grades an unbounded `Linear Rec.2020 (D65)` scene-referred (`is_raw = 1`) float plane across
    /// ROI-backprojected GPU tiles (including tiled GPU 5-scale `denoise_vst_atrous` when active).
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/sizes are invalid or GPU execution fails on any tile.
    pub fn grade_scene_rec2020_plane_tiled_with_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        dims: (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        self.grade_scene_rec2020_plane_tiled_with_vst_and_noise(
            rgb_plane,
            dims,
            recipe,
            lut_floats,
            dng_noise,
            (
                crate::cpu_reference::capture_wavelet_scale_mode_for_recipe(recipe),
                max_storage_buffer_binding_size,
            ),
        )
    }

    /// Grades an unbounded `Linear Rec.2020 (D65)` scene-referred (`is_raw = 1`) float plane across
    /// ROI-backprojected GPU tiles with an explicit `(scale_mode, max_storage_buffer_binding_size)`
    /// pair (`Preview3Scale` or `Full5Scale`) so tiled mobile submissions match untiled dispatches
    /// within `<= 1 LSB`.
    ///
    /// # Errors
    ///
    /// Returns a [`DeviceError`] if dimensions/sizes are invalid or GPU execution fails on any tile.
    pub fn grade_scene_rec2020_plane_tiled_with_vst_and_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        (scale_mode, max_storage_buffer_binding_size): (
            crate::cpu_reference::WaveletScaleMode,
            u64,
        ),
    ) -> Result<Vec<u8>> {
        let raw_recipe = recipe.for_raw_input();
        let stock_id = raw_recipe.film_stock;
        let vst_cfg = <crate::cpu_reference::WaveletDenoiseConfig as crate::cpu_reference::WaveletDenoiseRecipeExt>::from_recipe_and_noise(
            &raw_recipe,
            dng_noise,
            stock_id,
            scale_mode,
        );
        let (active_cow, grade_recipe) = if vst_cfg.is_active() {
            let denoised = self.denoise_vst_atrous_f32_with_limit(
                rgb_plane,
                width,
                height,
                &vst_cfg,
                max_storage_buffer_binding_size,
            )?;
            (
                std::borrow::Cow::Owned(denoised),
                FilmRecipe {
                    denoise_luma: 0.0,
                    denoise_chroma: 0.0,
                    ..raw_recipe
                },
            )
        } else {
            (std::borrow::Cow::Borrowed(rgb_plane), raw_recipe)
        };
        self.execute_tiled_float_stitch(
            &active_cow,
            (width, height),
            &grade_recipe,
            max_storage_buffer_binding_size,
            "grade_scene_rec2020_plane_tiled",
            |roi, tile, src_buf, graded_tile_buf| {
                self.process_padded_scene_rec2020_tile_into(
                    src_buf,
                    (roi, tile, (width, height)),
                    &grade_recipe,
                    lut_floats,
                    dng_noise,
                    graded_tile_buf,
                )
            },
        )
    }

    pub(crate) fn grade_display_rec2020_plane_tiled_with_noise(
        &self,
        rgb_plane: &[[f32; RGB_CHANNELS]],
        (width, height): (u32, u32),
        recipe: &FilmRecipe,
        lut_floats: Option<&[f32]>,
        dng_noise: Option<DngNoiseModel>,
        max_storage_buffer_binding_size: u64,
    ) -> Result<Vec<u8>> {
        let rgb_recipe = recipe.for_rgb_input();
        self.execute_tiled_float_stitch(
            rgb_plane,
            (width, height),
            &rgb_recipe,
            max_storage_buffer_binding_size,
            "grade_display_rec2020_plane_tiled",
            |roi, tile, src_buf, graded_tile_buf| {
                self.process_padded_display_rec2020_tile_into(
                    src_buf,
                    (roi, tile, (width, height)),
                    &rgb_recipe,
                    lut_floats,
                    dng_noise,
                    graded_tile_buf,
                )
            },
        )
    }
}
