//! Development of negatives and encoded images into graded, finished RGB buffers.
//!
//! Negatives go through the shared RGGB alignment ([`RawMosaic::align_to_rggb`]) before the
//! demosaic/grade kernels; calibrated camera DNGs and `cpp == 3` `LinearRaw` DNGs execute the
//! unbounded scene-referred `Linear Rec.2020 (D65)` + `is_raw = 1` `AgX` + `CIE LMS 2006 Yrg`
//! pipeline (`linear_raw`), while uncalibrated archival mosaics preserve bit-exact round-trip parity.

mod delivery;
pub mod downsample;
mod imported_photo;
pub mod linear_raw;
mod loupe_grade;
mod loupe_payload;
mod mosaic_develop;
pub mod preview_and_import;
pub mod profile_eval;
pub mod xtrans_dispatch;

pub(crate) use delivery::finish_developed_regrading_preview;
pub use delivery::{
    encode_finished_jpeg_with_metadata, encode_finished_photo, encode_finished_photo_with_gain_map,
    encode_preview_thumbnail, finish_developed, recipe_framing_spec,
};
pub use downsample::{
    UngradedPreviewPolicy, downsample_rgb_buffer, downsample_rgb_buffer_owned,
    downsample_ui_preview_rgb_buffer, downsample_ui_preview_rgb_buffer_owned,
};
use downsample::{
    crop_orient_and_downsample_float_plane, crop_orient_and_downsample_rgb_buffer,
    downscale_float_plane_to_fit,
};
pub(crate) use linear_raw::develop_linear_raw_decoded;
pub use linear_raw::{
    develop_raw_or_fallback, develop_raw_or_fallback_with_options, develop_raw_with_framing,
};
pub(crate) use loupe_grade::LoupeTileContext;
use loupe_grade::{
    develop_linear_raw_roi_with_tile_context, develop_mosaic_roi_with_tile_context,
    develop_tiff_plane_roi_with_tile_context, grade_float_window_with_tile_context,
};
pub use loupe_payload::enclosing_xtrans_6x6_crop_with_halo;
pub(crate) use loupe_payload::{
    DecodedLoupeDngPayload, decode_loupe_dng_payload, develop_loupe_dng_payload_roi,
};
use mosaic_develop::{
    BAYER_CROP_HALO_PX, develop_aligned_mosaic, develop_fallback_mosaic, even_enclosing_rggb_crop,
    even_enclosing_rggb_crop_with_halo, recipe_is_orientation_invariant,
    slice_or_extract_bayer_u16_le_crop,
};
pub use preview_and_import::{
    DecodedRawPreviewPlane, RawPreviewPlaneDomain, decode_raw_preview_float_plane,
    decode_raw_preview_plane, decode_raw_preview_plane_with_options, develop_imported_photo_bytes,
    develop_imported_photo_with_framing, render_ungraded_raw_preview_rgb,
};
pub use profile_eval::{
    DngHueSatEntry, DngHueSatMap, DngHueSatMapDims, DngProfileTableEncoding,
    DngProfileTableWarning, DngProfileTables, DngProfileToneCurve, evaluate_dng_profile_tone_curve,
    evaluate_dng_profile_tone_curve_rgb, extract_and_log_dng_profile_tables,
    extract_dng_profile_tone_curve,
};
pub use xtrans_dispatch::{
    demosaic_xtrans_scene_linear_gpu_or_cpu, try_decode_linear_raw_or_xtrans_dng,
    try_decode_linear_raw_or_xtrans_dng_with_options, try_decode_xtrans_dng_as_linear_raw,
};

use super::{
    error::{CaptureError, CaptureErrorKind},
    finishing::FinishingPlan,
    image_ops::{crop_and_orient, rgb_size},
    transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
};
use crate::{
    constants::RGB_CHANNELS,
    pipeline::{
        RgbBuffer,
        dng_opcode::DngNoiseModel,
        grading::{
            ensure_compute_pipeline_ready, grade_float_plane_owned_with_noise_or_fallback,
            grade_rgb_or_fallback,
        },
        negative::RawMosaic,
        raw::quantize_rgb_float_plane,
    },
    presets::{FilmStockId, resolve_active_lut},
    recipe::FilmRecipe,
};

/// Geometry of the developed image.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputGeometry {
    /// Stored sensor geometry: no crop, no rotation (Darkroom byte paths).
    Stored,
    /// Stored sensor geometry rotated by the DNG's embedded TIFF `Orientation` tag (`0x0112`).
    OrientedStored(TiffOrientation),
    /// Framing crop and orientation from a finishing plan (capture paths).
    Finished(FinishingPlan),
}

/// Graded and ungraded developments of the same pixels.
#[derive(Debug)]
pub struct DevelopedImage {
    /// Graded image (`plan.output_size` when developed with [`OutputGeometry::Finished`], else
    /// full cropped/oriented resolution).
    pub graded: RgbBuffer,
    /// Ungraded image for before/after comparison.
    pub ungraded: RgbBuffer,
    /// Backend that graded the image.
    pub execution_backend: String,
    /// Pre-downscaled graded UI preview (`plan.preview_size`) computed directly during
    /// [`OutputGeometry::Finished`] development, when available.
    pub(crate) precomputed_preview: Option<RgbBuffer>,
    /// Planned `display_crop` dimensions recorded when [`OutputGeometry::Finished`] produced
    /// pre-sized output/preview buffers, used to validate [`FinishingPlan`] compatibility.
    pub(crate) finished_display_crop_size: Option<PixelSize>,
    /// Optional pre-tonemap scene-linear ISO/TS 21496-1 highlight-headroom gain map synthesized
    /// directly from unbounded `SceneLinearRec2020` highlights when `recipe.hdr_headroom > 0`.
    pub(crate) scene_gain_map: Option<crate::color_science::filmic_hdr::FilmicIsoGainMap>,
}

impl DevelopedImage {
    /// Constructs a full-resolution [`DevelopedImage`] without pre-downscaled preview metadata.
    #[must_use]
    pub const fn from_full(
        graded: RgbBuffer,
        ungraded: RgbBuffer,
        execution_backend: String,
    ) -> Self {
        Self {
            graded,
            ungraded,
            execution_backend,
            precomputed_preview: None,
            finished_display_crop_size: None,
            scene_gain_map: None,
        }
    }

    /// Returns `true` when pre-tonemap scene-linear ISO/TS 21496-1 gain-map data was synthesized.
    #[must_use]
    pub const fn has_scene_gain_map(&self) -> bool {
        self.scene_gain_map.is_some()
    }
}

pub(super) const fn empty_rgb_buffer() -> RgbBuffer {
    RgbBuffer {
        width: 0,
        height: 0,
        pixels: Vec::new(),
    }
}

/// Finished buffers ready for JPEG / WebP encoding.
#[derive(Debug)]
pub struct FinishedImages {
    /// Full-size output at the plan's output size.
    pub output: RgbBuffer,
    /// Graded UI preview at the plan's preview size.
    pub preview: RgbBuffer,
    /// Ungraded UI preview at the plan's preview size.
    pub ungraded_preview: RgbBuffer,
    /// Backend that graded the image.
    pub execution_backend: String,
    /// Optional pre-tonemap scene-linear ISO/TS 21496-1 gain map carried from RAW/HDR development.
    pub(crate) scene_gain_map: Option<crate::color_science::filmic_hdr::FilmicIsoGainMap>,
}

fn check_plan_matches(plan: &FinishingPlan, stored: PixelSize) -> Result<(), CaptureError> {
    if plan.stored_size == stored {
        return Ok(());
    }
    Err(CaptureError::new(
        CaptureErrorKind::DimensionMismatch,
        format!(
            "finishing plan is for {:?}, the negative is {stored:?}",
            plan.stored_size
        ),
    ))
}

pub(super) fn develop_error(err: &dyn std::fmt::Display) -> CaptureError {
    CaptureError::new(CaptureErrorKind::Develop, err.to_string())
}

pub(super) fn resolve_direct_geometry(
    size: PixelSize,
    geometry: OutputGeometry,
) -> Result<(PixelRect, TiffOrientation), CaptureError> {
    match geometry {
        OutputGeometry::Stored => Ok((PixelRect::full(size), TiffOrientation::TopLeft)),
        OutputGeometry::OrientedStored(embedded_orientation) => {
            Ok((PixelRect::full(size), embedded_orientation))
        }
        OutputGeometry::Finished(plan) => {
            check_plan_matches(&plan, size)?;
            Ok((plan.sensor_crop, plan.orientation))
        }
    }
}

fn crop_orient_and_grade_rgb(
    image: RgbBuffer,
    region: PixelRect,
    orientation: TiffOrientation,
    finished_plan: Option<FinishingPlan>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<DevelopedImage, CaptureError> {
    let cropped_ungraded = crop_and_orient(image, region, orientation)?;
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    if let Some(plan) = finished_plan {
        let ungraded_preview =
            downsample_ui_preview_rgb_buffer(&cropped_ungraded, plan.preview_size)?;
        let output_source = downsample_rgb_buffer_owned(cropped_ungraded, plan.output_size)?;
        let (graded, execution_backend) = grade_rgb_or_fallback(
            &output_source.pixels,
            output_source.width,
            output_source.height,
            recipe,
            lut.as_deref().map(Vec::as_slice),
            stock_id,
        );
        let output = RgbBuffer {
            width: output_source.width,
            height: output_source.height,
            pixels: graded,
        };
        let preview = downsample_ui_preview_rgb_buffer(&output, plan.preview_size)?;
        return Ok(DevelopedImage {
            graded: output,
            ungraded: ungraded_preview,
            execution_backend,
            precomputed_preview: Some(preview),
            finished_display_crop_size: Some(plan.display_crop.size()),
            scene_gain_map: None,
        });
    }
    let (graded, execution_backend) = grade_rgb_or_fallback(
        &cropped_ungraded.pixels,
        cropped_ungraded.width,
        cropped_ungraded.height,
        recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
    );
    Ok(DevelopedImage::from_full(
        RgbBuffer {
            width: cropped_ungraded.width,
            height: cropped_ungraded.height,
            pixels: graded,
        },
        cropped_ungraded,
        execution_backend,
    ))
}

#[derive(Clone, Copy)]
pub(super) struct FloatPlaneGradeSpec {
    pub(super) size: PixelSize,
    pub(super) region: PixelRect,
    pub(super) orientation: TiffOrientation,
    pub(super) finished_plan: Option<FinishingPlan>,
    pub(super) ungraded_policy: UngradedPreviewPolicy,
    pub(super) dng_noise: Option<DngNoiseModel>,
}

fn build_ungraded_preview_from_float_plane(
    plane: &[[f32; RGB_CHANNELS]],
    spec: FloatPlaneGradeSpec,
    preview_size: PixelSize,
) -> Result<RgbBuffer, CaptureError> {
    if !spec.ungraded_policy.includes_ungraded() {
        return Ok(empty_rgb_buffer());
    }
    if spec.orientation == TiffOrientation::TopLeft {
        return crop_orient_and_downsample_float_plane(
            plane,
            spec.size,
            spec.region,
            TiffOrientation::TopLeft,
            preview_size,
        );
    }
    let stored_preview_size = spec.orientation.inverse().display_size(preview_size);
    let stored_preview = crop_orient_and_downsample_float_plane(
        plane,
        spec.size,
        spec.region,
        TiffOrientation::TopLeft,
        stored_preview_size,
    )?;
    crop_and_orient(
        stored_preview,
        PixelRect::full(stored_preview_size),
        spec.orientation,
    )
}

fn finish_float_plane_for_plan(
    plane: Vec<[f32; RGB_CHANNELS]>,
    spec: FloatPlaneGradeSpec,
    plan: FinishingPlan,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<DevelopedImage, CaptureError> {
    let ungraded = build_ungraded_preview_from_float_plane(&plane, spec, plan.preview_size)?;

    let len_matches =
        usize::try_from(spec.size.pixel_count()).is_ok_and(|pixels| pixels == plane.len());
    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    if len_matches
        && spec.region == PixelRect::full(spec.size)
        && plan.output_size == plan.display_crop.size()
        && recipe_is_orientation_invariant(recipe)
    {
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let (graded_raw, execution_backend) = grade_float_plane_owned_with_noise_or_fallback(
            plane,
            spec.size.width,
            spec.size.height,
            recipe,
            lut.as_deref().map(Vec::as_slice),
            stock_id,
            spec.dng_noise,
        );
        let raw_buf = RgbBuffer {
            width: spec.size.width,
            height: spec.size.height,
            pixels: graded_raw,
        };
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let output = if spec.orientation == TiffOrientation::TopLeft {
            raw_buf
        } else {
            crop_orient_and_downsample_rgb_buffer(
                &raw_buf,
                spec.region,
                spec.orientation,
                plan.output_size,
            )?
        };
        let preview = downsample_ui_preview_rgb_buffer(&output, plan.preview_size)?;
        return Ok(DevelopedImage {
            graded: output,
            ungraded,
            execution_backend,
            precomputed_preview: Some(preview),
            finished_display_crop_size: Some(plan.display_crop.size()),
            scene_gain_map: None,
        });
    }

    let (oriented_plane, oriented_size) = if spec.region == PixelRect::full(spec.size)
        && spec.orientation == TiffOrientation::TopLeft
        && len_matches
    {
        (plane, spec.size)
    } else {
        orient_region(&plane, 1, spec.size, spec.region, spec.orientation)?
    };
    let (target_plane, target_size) = if plan.output_size == oriented_size {
        (oriented_plane, oriented_size)
    } else {
        downscale_float_plane_to_fit(
            oriented_plane,
            oriented_size,
            plan.output_size.width.max(plan.output_size.height),
        )
    };
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let (graded, execution_backend) = grade_float_plane_owned_with_noise_or_fallback(
        target_plane,
        target_size.width,
        target_size.height,
        recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
        spec.dng_noise,
    );
    let graded_buf = RgbBuffer {
        width: target_size.width,
        height: target_size.height,
        pixels: graded,
    };
    let output = downsample_rgb_buffer_owned(graded_buf, plan.output_size)?;
    let preview = downsample_ui_preview_rgb_buffer(&output, plan.preview_size)?;
    Ok(DevelopedImage {
        graded: output,
        ungraded,
        execution_backend,
        precomputed_preview: Some(preview),
        finished_display_crop_size: Some(plan.display_crop.size()),
        scene_gain_map: None,
    })
}

pub(super) fn crop_orient_and_grade_float_plane(
    plane: Vec<[f32; RGB_CHANNELS]>,
    spec: FloatPlaneGradeSpec,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<DevelopedImage, CaptureError> {
    if let Some(plan) = spec.finished_plan {
        return finish_float_plane_for_plan(plane, spec, plan, recipe, stock_id);
    }
    let len_matches =
        usize::try_from(spec.size.pixel_count()).is_ok_and(|pixels| pixels == plane.len());
    let (oriented_plane, oriented_size) = if spec.region == PixelRect::full(spec.size)
        && spec.orientation == TiffOrientation::TopLeft
        && len_matches
    {
        (plane, spec.size)
    } else {
        orient_region(&plane, 1, spec.size, spec.region, spec.orientation)?
    };
    let ungraded = if spec.ungraded_policy.includes_ungraded() {
        RgbBuffer {
            width: oriented_size.width,
            height: oriented_size.height,
            pixels: quantize_rgb_float_plane(&oriented_plane),
        }
    } else {
        empty_rgb_buffer()
    };
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let lut = resolve_active_lut(stock_id).map(|l| l.floats);
    let (graded, execution_backend) = grade_float_plane_owned_with_noise_or_fallback(
        oriented_plane,
        oriented_size.width,
        oriented_size.height,
        recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
        spec.dng_noise,
    );
    Ok(DevelopedImage::from_full(
        RgbBuffer {
            width: oriented_size.width,
            height: oriented_size.height,
            pixels: graded,
        },
        ungraded,
        execution_backend,
    ))
}

/// Internal Rust RAW development options (not exposed over FRB) controlling selectable `2×2`
/// Bayer [`raw_develop::DemosaicMethod`] inside the production scene-linear pipeline while
/// preserving full `OpcodeList1/2/3`, Stage-3 lens warp/vignette/`TrimBounds`,
/// `ProfileGainTableMap`, `ProfileHueSatMap`/`ProfileLookTable`, lateral `auto_ca`, and
/// ISO/TS 21496-1 `scene_gain_map` synthesis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RawDevelopOptions {
    /// Optional explicit Bayer demosaic algorithm (`None` or `Some(Rcd)` takes the default GPU RCD
    /// fast path bit-identically; `Some(Mhc | NeuralJoint | HalfSize)` selects that algorithm).
    pub demosaic_method: Option<raw_develop::DemosaicMethod>,
}

impl RawDevelopOptions {
    /// Constructs [`Self`] with an optional explicit [`raw_develop::DemosaicMethod`].
    #[must_use]
    pub const fn with_demosaic(demosaic_method: Option<raw_develop::DemosaicMethod>) -> Self {
        Self { demosaic_method }
    }

    /// Returns `Some(method)` only for non-default Bayer demosaic algorithms (`Mhc`,
    /// `NeuralJoint`, `HalfSize`); returns `None` for `None` or `Some(DemosaicMethod::Rcd)`.
    #[must_use]
    pub const fn non_default_bayer_demosaic(self) -> Option<raw_develop::DemosaicMethod> {
        match self.demosaic_method {
            Some(
                method @ (raw_develop::DemosaicMethod::Mhc
                | raw_develop::DemosaicMethod::NeuralJoint
                | raw_develop::DemosaicMethod::HalfSize),
            ) => Some(method),
            None | Some(raw_develop::DemosaicMethod::Rcd) => None,
        }
    }

    /// Canonical CLI flag label for a [`raw_develop::DemosaicMethod`].
    #[must_use]
    pub const fn demosaic_flag_name(method: raw_develop::DemosaicMethod) -> &'static str {
        match method {
            raw_develop::DemosaicMethod::Rcd => "rcd",
            raw_develop::DemosaicMethod::Mhc => "mhc",
            raw_develop::DemosaicMethod::NeuralJoint => "neural",
            raw_develop::DemosaicMethod::HalfSize => "half-size",
        }
    }
}

/// Develops a Bayer negative of any 2×2 layout.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::UnsupportedCfa`] when the mosaic cannot be aligned to RGGB
/// pixel-exactly, [`CaptureErrorKind::DimensionMismatch`] when a finishing plan was made for a
/// different sensor size, and [`CaptureErrorKind::Develop`] when demosaicing fails.
pub fn develop_mosaic(
    mosaic: &RawMosaic,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    develop_mosaic_with_ungraded_policy(
        mosaic,
        recipe,
        stock_id,
        geometry,
        UngradedPreviewPolicy::Include,
    )
}

/// Develops a Bayer negative with explicit [`UngradedPreviewPolicy`] control.
///
/// # Errors
///
/// See [`develop_mosaic`].
pub fn develop_mosaic_with_ungraded_policy(
    mosaic: &RawMosaic,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
    ungraded_policy: UngradedPreviewPolicy,
) -> Result<DevelopedImage, CaptureError> {
    develop_mosaic_with_options(
        mosaic,
        recipe,
        stock_id,
        geometry,
        ungraded_policy,
        RawDevelopOptions::default(),
    )
}

/// Develops a Bayer negative with explicit [`UngradedPreviewPolicy`] and [`RawDevelopOptions`].
///
/// # Errors
///
/// See [`develop_mosaic`].
pub fn develop_mosaic_with_options(
    mosaic: &RawMosaic,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
    ungraded_policy: UngradedPreviewPolicy,
    options: RawDevelopOptions,
) -> Result<DevelopedImage, CaptureError> {
    crate::workload_priority::run_in_background_photo_pool(|| {
        if let Ok(aligned) = mosaic.align_to_rggb() {
            return develop_aligned_mosaic(
                aligned,
                mosaic.size,
                recipe,
                stock_id,
                (geometry, ungraded_policy, options),
            );
        }
        develop_fallback_mosaic(
            mosaic,
            recipe,
            stock_id,
            (geometry, ungraded_policy, options),
        )
    })
}

/// Develops a decoded 8-bit RGB image (hardware JPEG tier or imported photo).
///
/// # Errors
///
/// Returns [`CaptureErrorKind::DimensionMismatch`] when a finishing plan was made for a
/// different image size, or [`CaptureErrorKind::InvalidInput`] for an inconsistent buffer.
pub fn develop_rgb(
    image: RgbBuffer,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    crate::workload_priority::run_in_background_photo_pool(move || {
        ensure_compute_pipeline_ready();
        let (region, orientation) = resolve_direct_geometry(rgb_size(&image), geometry)?;
        let finished_plan = match geometry {
            OutputGeometry::Finished(plan) => Some(plan),
            OutputGeometry::Stored | OutputGeometry::OrientedStored(_) => None,
        };
        crop_orient_and_grade_rgb(image, region, orientation, finished_plan, recipe, stock_id)
    })
}

#[cfg(test)]
mod tests;
