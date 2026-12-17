//! 1:1 Darkroom loupe tile-context ROI grading for mosaic, `LinearRaw`, and TIFF planes.

use super::{
    develop_error, even_enclosing_rggb_crop, loupe_payload::develop_scene_linear_roi_tile,
    profile_eval, slice_or_extract_bayer_u16_le_crop,
};
use crate::{
    capture::{
        error::CaptureError,
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    constants::RGB_CHANNELS,
    cpu_reference::{
        CpuTileWindow, cpu_grade_float_window_into_reference, rec2020_science::WorkingSpaceMode,
    },
    gpu_bayer_calibrate::demosaic_rggb_f32_gpu_or_fallback_with_noise,
    pipeline::{
        RgbBuffer,
        dng_opcode::DngNoiseModel,
        grading::ensure_compute_pipeline_ready,
        negative::{AlignedMosaic, DecodedLinearRawDng, RawMosaic},
        raw::demosaic_bayer_u16_phase_aware_f32_for_recipe,
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

/// Full-frame display geometry and backprojected source ROI for 1:1 loupe tile-context grading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LoupeTileContext {
    pub(crate) full_size: PixelSize,
    pub(crate) orientation: TiffOrientation,
    pub(crate) tile: crate::tiling::TileRect,
    pub(crate) src_roi: crate::optics::BackprojectedSourceRoi,
}

impl LoupeTileContext {
    pub(crate) fn from_padded_display(
        full_size: PixelSize,
        orientation: TiffOrientation,
        display_roi: PixelRect,
        padded_display: PixelRect,
        grading_recipe: &FilmRecipe,
        is_bayer: bool,
    ) -> Self {
        let post_recipe = grading_recipe.for_rgb_input();
        let tile = crate::tiling::TileRect {
            interior_x: display_roi.x,
            interior_y: display_roi.y,
            interior_w: display_roi.width,
            interior_h: display_roi.height,
            padded_x: padded_display.x,
            padded_y: padded_display.y,
            padded_w: padded_display.width,
            padded_h: padded_display.height,
        };
        let full_dims = (full_size.width, full_size.height);
        let src_blur_halo = crate::optics::required_source_blur_halo_px(
            full_dims.0,
            full_dims.1,
            &post_recipe,
            false,
        );
        let base_roi = crate::optics::backproject_tile_source_roi(
            &tile,
            full_dims,
            &post_recipe,
            src_blur_halo,
        );
        let src_roi = crate::color_science::expand_source_roi_for_spot_heals(
            crate::tiling::expand_and_align_roi_for_pyramid(
                base_roi,
                full_dims,
                &post_recipe,
                is_bayer,
            ),
            full_dims,
            &grading_recipe.spot_heals,
            is_bayer,
        );
        Self {
            full_size,
            orientation,
            tile,
            src_roi,
        }
    }

    pub(super) const fn src_display_rect(self) -> PixelRect {
        PixelRect {
            x: self.src_roi.src_x,
            y: self.src_roi.src_y,
            width: self.src_roi.src_w,
            height: self.src_roi.src_h,
        }
    }
}

fn try_grade_loupe_window_gpu(
    src_plane: &[[f32; RGB_CHANNELS]],
    ctx: LoupeTileContext,
    effective_recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    dng_noise: Option<DngNoiseModel>,
    working_space: WorkingSpaceMode,
    dst_rgb: &mut [u8],
) -> bool {
    ensure_compute_pipeline_ready();
    let Some((pipeline, backend_name)) = crate::pipeline::grading::try_get_compute_pipeline()
    else {
        return false;
    };
    if !crate::pipeline::grading::is_hardware_gpu_device(pipeline.device()) {
        return false;
    }
    let (out_w, out_h) = (ctx.tile.padded_w, ctx.tile.padded_h);
    let limit = pipeline.effective_max_storage_binding_bytes();
    if crate::tiling::requires_tiling(ctx.src_roi.src_w, ctx.src_roi.src_h, limit)
        || crate::tiling::requires_tiling(out_w, out_h, limit)
    {
        return false;
    }
    let full_dims = (ctx.full_size.width, ctx.full_size.height);
    let gpu_res = match working_space {
        WorkingSpaceMode::SceneLinearRec2020 => pipeline.process_padded_scene_rec2020_tile_into(
            src_plane,
            (ctx.src_roi, &ctx.tile, full_dims),
            effective_recipe,
            lut_slice,
            dng_noise,
            dst_rgb,
        ),
        WorkingSpaceMode::LegacySrgb => pipeline.process_padded_float_tile_into(
            src_plane,
            (ctx.src_roi, &ctx.tile, full_dims),
            effective_recipe,
            lut_slice,
            dng_noise,
            dst_rgb,
        ),
        WorkingSpaceMode::DisplayRec2020 => pipeline.process_padded_display_rec2020_tile_into(
            src_plane,
            (ctx.src_roi, &ctx.tile, full_dims),
            effective_recipe,
            lut_slice,
            dng_noise,
            dst_rgb,
        ),
    };
    match gpu_res {
        Ok(()) => true,
        Err(err) => {
            log::warn!(
                "GPU loupe tile grade failed on {backend_name} ({out_w}x{out_h}), falling back to CPU: {err}"
            );
            false
        }
    }
}

pub(super) fn grade_float_window_with_tile_context(
    src_plane: &[[f32; RGB_CHANNELS]],
    ctx: LoupeTileContext,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    working_space: WorkingSpaceMode,
) -> RgbBuffer {
    let mut effective_recipe = match working_space {
        WorkingSpaceMode::SceneLinearRec2020 => recipe.for_raw_input(),
        WorkingSpaceMode::LegacySrgb | WorkingSpaceMode::DisplayRec2020 => recipe.for_rgb_input(),
    };
    let (resolved_stock_id, resolved_lut) =
        crate::pipeline::grading::extensions::resolve_stock_and_blended_lut(
            &mut effective_recipe,
            stock_id,
            None,
        );
    let lut_slice = resolved_lut.as_slice();
    let full_dims = (ctx.full_size.width, ctx.full_size.height);
    let healed_plane = crate::pipeline::grading::extensions::heal_borrowed_float_window(
        src_plane,
        (ctx.src_roi.src_w, ctx.src_roi.src_h),
        (ctx.src_roi.src_x, ctx.src_roi.src_y),
        full_dims,
        &effective_recipe,
    );
    let src_plane = healed_plane.as_ref();
    let (out_w, out_h) = (ctx.tile.padded_w, ctx.tile.padded_h);
    let out_bytes = (out_w as usize)
        .saturating_mul(out_h as usize)
        .saturating_mul(RGB_CHANNELS);
    let mut dst_rgb = vec![0_u8; out_bytes];

    if !try_grade_loupe_window_gpu(
        src_plane,
        ctx,
        &effective_recipe,
        lut_slice,
        dng_noise,
        working_space,
        &mut dst_rgb,
    ) {
        let window = CpuTileWindow {
            out_dims: (out_w, out_h),
            tile_offset: (ctx.tile.padded_x, ctx.tile.padded_y),
            full_dims,
            src_origin: (ctx.src_roi.src_x, ctx.src_roi.src_y),
            src_dims: (ctx.src_roi.src_w, ctx.src_roi.src_h),
        };
        cpu_grade_float_window_into_reference(
            src_plane,
            &mut dst_rgb,
            window,
            &effective_recipe,
            resolved_stock_id,
            dng_noise,
            working_space,
        );
    }
    crate::pipeline::grading::extensions::finish_advanced_color_in_place(
        &mut dst_rgb,
        (out_w, out_h),
        &effective_recipe,
    );
    RgbBuffer {
        width: out_w,
        height: out_h,
        pixels: dst_rgb,
    }
}

pub(super) fn develop_mosaic_roi_with_tile_context(
    mosaic: &RawMosaic,
    aligned_cache: Option<&AlignedMosaic>,
    ctx: LoupeTileContext,
    meta: profile_eval::SceneLinearRoiGradeMeta<'_>,
    recipe: &FilmRecipe,
) -> Result<RgbBuffer, CaptureError> {
    let sensor_crop = ctx
        .orientation
        .display_to_stored_rect(ctx.src_display_rect(), mosaic.size)?;
    if let Some(aligned) = aligned_cache {
        let region = aligned
            .alignment
            .stored_to_display_rect(sensor_crop, mosaic.size)?;
        let eff_orientation = aligned.alignment.inverse().then(ctx.orientation);
        if let Some(ref sl) = aligned.scene_linear {
            return develop_scene_linear_roi_tile(
                sl,
                (
                    aligned.aligned_size,
                    crate::pipeline::cfa::BayerCfa::Rggb,
                    region,
                    eff_orientation,
                ),
                true,
                ctx,
                meta,
                recipe,
            );
        }
        let size = aligned.aligned_size;
        let even_crop = even_enclosing_rggb_crop(region, size);
        let even_size = even_crop.size();
        let sub_region = PixelRect {
            x: region.x.saturating_sub(even_crop.x),
            y: region.y.saturating_sub(even_crop.y),
            width: region.width,
            height: region.height,
        };
        let cropped_le = slice_or_extract_bayer_u16_le_crop(&aligned.samples_le, size, even_crop)?;
        let demosaiced = demosaic_rggb_f32_gpu_or_fallback_with_noise(
            &cropped_le,
            even_size.width,
            even_size.height,
            recipe,
            meta.dng_noise,
        )
        .map_err(|err| develop_error(&err))?;
        drop(cropped_le);
        let (src_plane, _) = orient_region(&demosaiced, 1, even_size, sub_region, eff_orientation)?;
        return Ok(grade_float_window_with_tile_context(
            &src_plane,
            ctx,
            recipe,
            meta.stock_id,
            meta.dng_noise,
            WorkingSpaceMode::LegacySrgb,
        ));
    }
    if let Some(ref sl) = mosaic.scene_linear {
        return develop_scene_linear_roi_tile(
            sl,
            (mosaic.size, mosaic.cfa, sensor_crop, ctx.orientation),
            false,
            ctx,
            meta,
            recipe,
        );
    }
    let raw_le = mosaic.to_le_bytes();
    let demosaiced = demosaic_bayer_u16_phase_aware_f32_for_recipe(
        &raw_le,
        mosaic.size.width,
        mosaic.size.height,
        mosaic.cfa,
        recipe,
        meta.dng_noise,
    )
    .map_err(|err| develop_error(&err))?;
    let (src_plane, _) = orient_region(&demosaiced, 1, mosaic.size, sensor_crop, ctx.orientation)?;
    Ok(grade_float_window_with_tile_context(
        &src_plane,
        ctx,
        recipe,
        meta.stock_id,
        meta.dng_noise,
        WorkingSpaceMode::LegacySrgb,
    ))
}

pub(super) fn develop_linear_raw_roi_with_tile_context(
    decoded: &DecodedLinearRawDng,
    ctx: LoupeTileContext,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<RgbBuffer, CaptureError> {
    let sensor_crop = ctx
        .orientation
        .display_to_stored_rect(ctx.src_display_rect(), decoded.size)?;
    let (src_plane, _) = orient_region(
        &decoded.plane_rec2020,
        1,
        decoded.size,
        sensor_crop,
        ctx.orientation,
    )?;
    let post_vst_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        chromatic_aberration_amount: if decoded.pre_ca_applied {
            0.0
        } else {
            recipe.chromatic_aberration_amount
        },
        ..recipe.clone()
    };
    let gained_noise = decoded
        .dng_noise
        .map(|nm| nm.with_linear_gain(decoded.calibration.baseline_exposure_gain));
    Ok(grade_float_window_with_tile_context(
        &src_plane,
        ctx,
        &post_vst_recipe,
        stock_id,
        gained_noise,
        WorkingSpaceMode::SceneLinearRec2020,
    ))
}

pub(super) fn develop_tiff_plane_roi_with_tile_context(
    plane: &[[f32; RGB_CHANNELS]],
    stored_size: PixelSize,
    ctx: LoupeTileContext,
    dng_noise: Option<DngNoiseModel>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<RgbBuffer, CaptureError> {
    let sensor_crop = ctx
        .orientation
        .display_to_stored_rect(ctx.src_display_rect(), stored_size)?;
    let (src_plane, _) = orient_region(plane, 1, stored_size, sensor_crop, ctx.orientation)?;
    Ok(grade_float_window_with_tile_context(
        &src_plane,
        ctx,
        recipe,
        stock_id,
        dng_noise,
        WorkingSpaceMode::LegacySrgb,
    ))
}
