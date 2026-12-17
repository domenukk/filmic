//! Wide-gamut `Display P3` / ICC and unbounded scene-referred HDR imported photo development
//! (`develop_imported_photo_bytes`, `develop_imported_photo_with_framing`).

#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::{
    DevelopedImage, FloatPlaneGradeSpec, OutputGeometry, UngradedPreviewPolicy, develop_rgb,
    downsample::{
        downsample_rgb_buffer_owned, downsample_ui_preview_rgb_buffer,
        downsample_ui_preview_rgb_buffer_owned, downscale_float_plane_to_fit,
    },
    linear_raw::crop_orient_and_grade_scene_rec2020_plane,
    resolve_direct_geometry,
};
use crate::{
    capture::{
        error::CaptureError,
        finishing::{
            AspectFrame, CaptureFinishing, FinishingPlan, FramingSpec, MIN_CROP_FACTOR,
            OutputResolution, plan_finishing,
        },
        image_ops::{
            decode_encoded_image_to_rgb8, decode_encoded_image_to_wide_gamut_rec2020_stored,
            extract_exif_orientation,
        },
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    color_science::{OutputColorSpace, gamut_map_rec2020_plane_to_rgb8_simd},
    constants::{
        ACTIVE_FRAMING_CROP_EPSILON, HDR_IMPORT_HEADROOM_THRESHOLD, OETF_LUT_4096_LEN,
        OETF_LUT_4096_MAX_IDX_F32, RGB_CHANNELS, SRGB_LINEAR_CUT, SRGB_LINEAR_SLOPE,
    },
    pipeline::{RgbBuffer, grading::grade_display_rec2020_plane_owned_with_noise_or_fallback},
    presets::{FilmStockId, resolve_active_lut},
    recipe::FilmRecipe,
};

#[cfg(not(target_arch = "wasm32"))]
const MIN_PARALLEL_OETF_PIXELS: usize = 4_096;
#[cfg(not(target_arch = "wasm32"))]
const OETF_PAR_CHUNK_PIXELS: usize = 1_024;

#[inline]
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "clamped [0.0, 4095.0] OETF LUT index fits losslessly in usize and f32"
)]
fn eval_srgb_oetf_lut_4096(lin: f32, oetf_lut: &[f32; OETF_LUT_4096_LEN]) -> f32 {
    let clamped = lin.clamp(0.0, 1.0);
    if clamped <= SRGB_LINEAR_CUT {
        return (clamped * SRGB_LINEAR_SLOPE).clamp(0.0, 1.0);
    }
    let scaled = clamped * OETF_LUT_4096_MAX_IDX_F32;
    let i0 = (scaled.floor() as usize).min(OETF_LUT_4096_LEN - 2);
    let t = scaled - (i0 as f32);
    let a = oetf_lut[i0];
    let b = oetf_lut[i0 + 1];
    a + (b - a) * t
}

/// Applies the IEC 61966-2-1 sRGB OETF in place over `plane` via the cached 4096-entry
/// interpolated LUT (with Rayon chunking on native targets), avoiding a second full-frame
/// allocation and per-pixel scalar `powf` calls.
pub(crate) fn apply_srgb_oetf_lut_in_place(plane: &mut [[f32; RGB_CHANNELS]]) {
    let oetf_lut = img_codecs::srgb_linear_to_f32_lut_4096();
    let transform_chunk = |chunk: &mut [[f32; RGB_CHANNELS]]| {
        for px in chunk {
            px[0] = eval_srgb_oetf_lut_4096(px[0], oetf_lut);
            px[1] = eval_srgb_oetf_lut_4096(px[1], oetf_lut);
            px[2] = eval_srgb_oetf_lut_4096(px[2], oetf_lut);
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    if plane.len() >= MIN_PARALLEL_OETF_PIXELS {
        plane
            .par_chunks_mut(OETF_PAR_CHUNK_PIXELS)
            .for_each(transform_chunk);
        return;
    }
    transform_chunk(plane);
}

fn finish_wide_gamut_plan(
    display_2020: Vec<[f32; RGB_CHANNELS]>,
    oriented_size: PixelSize,
    ungraded_full: RgbBuffer,
    plan: FinishingPlan,
    recipe: &FilmRecipe,
    lut: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
) -> Result<DevelopedImage, CaptureError> {
    let ungraded = downsample_ui_preview_rgb_buffer_owned(ungraded_full, plan.preview_size)?;
    let (target_plane, target_size) = if plan.output_size == oriented_size {
        (display_2020, oriented_size)
    } else {
        downscale_float_plane_to_fit(
            display_2020,
            oriented_size,
            plan.output_size.width.max(plan.output_size.height),
        )
    };
    let (graded, execution_backend) = grade_display_rec2020_plane_owned_with_noise_or_fallback(
        target_plane,
        target_size.width,
        target_size.height,
        recipe,
        lut,
        stock_id,
        None,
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

#[must_use]
fn is_plain_8bit_srgb_import(encoded_bytes: &[u8]) -> bool {
    let header = img_meta::inspect_container(encoded_bytes);
    if matches!(
        header.kind,
        img_meta::ContainerKind::Jxl
            | img_meta::ContainerKind::Png
            | img_meta::ContainerKind::Tiff
            | img_meta::ContainerKind::Unknown
    ) {
        return false;
    }
    if header.kind == img_meta::ContainerKind::Jpeg
        && gainmap_iso::jpeg_has_iso21496_gain_map(encoded_bytes)
    {
        return false;
    }
    if let Some(icc) = img_codecs::extract_container_icc_profile(encoded_bytes) {
        return match img_codecs::classify_icc_color_space(&icc, None) {
            Ok(space) => space == img_codecs::DetectedIccColorSpace::Srgb,
            Err(err) => {
                log::debug!("ICC classification failed on import probe: {err}");
                false
            }
        };
    }
    true
}

#[must_use]
fn plane_has_hdr_headroom(plane: &[[f32; RGB_CHANNELS]]) -> bool {
    plane.iter().any(|&[r, g, b]| {
        r > HDR_IMPORT_HEADROOM_THRESHOLD
            || g > HDR_IMPORT_HEADROOM_THRESHOLD
            || b > HDR_IMPORT_HEADROOM_THRESHOLD
    })
}

/// Develops an encoded photo container (JPEG, Ultra HDR JPEG, JPEG XL + `jhgm`, 8/16-bit PNG,
/// WebP, 8/16/32-bit TIFF) while preserving full wide-gamut ICC chroma (`Display P3`, `Adobe RGB`,
/// `ProPhoto`, `Rec.2020`, `DCI-P3`) and unbounded `[1.0..64.0]` HDR headroom end-to-end.
///
/// # Errors
///
/// Returns [`CaptureError`] if image decoding, cropping, or grading fails.
pub fn develop_imported_photo_bytes(
    encoded_bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    geometry: OutputGeometry,
) -> Result<DevelopedImage, CaptureError> {
    let effective_geometry = match geometry {
        OutputGeometry::Stored => {
            OutputGeometry::OrientedStored(extract_exif_orientation(encoded_bytes))
        }
        other => other,
    };
    let output_space = recipe.color_space;
    if output_space == OutputColorSpace::Srgb && is_plain_8bit_srgb_import(encoded_bytes) {
        let srgb_buf = decode_encoded_image_to_rgb8(encoded_bytes)?;
        return develop_rgb(srgb_buf, recipe, stock_id, effective_geometry);
    }
    let (linear_2020, stored_size, is_wide_or_hdr) =
        decode_encoded_image_to_wide_gamut_rec2020_stored(encoded_bytes)?;
    let has_hdr = plane_has_hdr_headroom(&linear_2020);
    if !is_wide_or_hdr && !has_hdr && output_space == OutputColorSpace::Srgb {
        let pixels = gamut_map_rec2020_plane_to_rgb8_simd(&linear_2020, OutputColorSpace::Srgb);
        drop(linear_2020);
        let srgb_buf = RgbBuffer {
            width: stored_size.width,
            height: stored_size.height,
            pixels,
        };
        return develop_rgb(srgb_buf, recipe, stock_id, effective_geometry);
    }

    let (region, orientation) = resolve_direct_geometry(stored_size, effective_geometry)?;
    let finished_plan = match effective_geometry {
        OutputGeometry::Finished(plan) => Some(plan),
        OutputGeometry::Stored | OutputGeometry::OrientedStored(_) => None,
    };
    if has_hdr {
        return crop_orient_and_grade_scene_rec2020_plane(
            linear_2020,
            FloatPlaneGradeSpec {
                size: stored_size,
                region,
                orientation,
                finished_plan,
                ungraded_policy: UngradedPreviewPolicy::Include,
                dng_noise: None,
            },
            recipe,
            stock_id,
        );
    }
    let (mut oriented_lin, oriented_size) =
        if region == PixelRect::full(stored_size) && orientation == TiffOrientation::TopLeft {
            (linear_2020, stored_size)
        } else {
            let (cropped, os) = orient_region(&linear_2020, 1, stored_size, region, orientation)?;
            drop(linear_2020);
            (cropped, os)
        };

    let ungraded_full = RgbBuffer {
        width: oriented_size.width,
        height: oriented_size.height,
        pixels: gamut_map_rec2020_plane_to_rgb8_simd(&oriented_lin, output_space),
    };
    apply_srgb_oetf_lut_in_place(&mut oriented_lin);
    let display_2020 = oriented_lin;
    let lut = resolve_active_lut(stock_id).map(|l| l.floats);

    if let Some(plan) = finished_plan {
        return finish_wide_gamut_plan(
            display_2020,
            oriented_size,
            ungraded_full,
            plan,
            recipe,
            lut.as_deref().map(Vec::as_slice),
            stock_id,
        );
    }

    let (graded, execution_backend) = grade_display_rec2020_plane_owned_with_noise_or_fallback(
        display_2020,
        oriented_size.width,
        oriented_size.height,
        recipe,
        lut.as_deref().map(Vec::as_slice),
        stock_id,
        None,
    );
    Ok(DevelopedImage::from_full(
        RgbBuffer {
            width: oriented_size.width,
            height: oriented_size.height,
            pixels: graded,
        },
        ungraded_full,
        execution_backend,
    ))
}

/// Develops an encoded photo container in upright orientation while applying `framing` (`crop_factor`
/// + `aspect`) before grading, preserving wide-gamut `Display P3` / ICC and HDR colors end-to-end.
///
/// # Errors
///
/// Returns [`CaptureError`] if decoding, framing, or grading fails.
pub fn develop_imported_photo_with_framing(
    encoded_bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    framing: FramingSpec,
) -> Result<DevelopedImage, CaptureError> {
    if framing.aspect == AspectFrame::Native
        && framing.crop_factor <= MIN_CROP_FACTOR + ACTIVE_FRAMING_CROP_EPSILON
    {
        return develop_imported_photo_bytes(
            encoded_bytes,
            recipe,
            stock_id,
            OutputGeometry::Stored,
        );
    }
    let orientation = extract_exif_orientation(encoded_bytes);
    let header = img_meta::inspect_container(encoded_bytes);
    let stored_size = if header.width > 0 && header.height > 0 {
        PixelSize {
            width: header.width,
            height: header.height,
        }
    } else {
        let (_, size, _) = decode_encoded_image_to_wide_gamut_rec2020_stored(encoded_bytes)?;
        size
    };
    let plan = plan_finishing(
        stored_size,
        CaptureFinishing {
            framing,
            orientation,
            output: OutputResolution::Native,
            gps: None,
            preview_exposure_match: None,
        },
    )?;
    develop_imported_photo_bytes(
        encoded_bytes,
        recipe,
        stock_id,
        OutputGeometry::Finished(plan),
    )
}
