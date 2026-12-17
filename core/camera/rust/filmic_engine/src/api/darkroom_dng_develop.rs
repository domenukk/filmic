//! Domain-tagged DNG Darkroom preview/export and bounded WASM Web Worker DNG development.
//!
//! NOTE: Never declare `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8 exports every
//! `const` in `src/api/**` as a broken getter); import constants from domain modules instead.

use std::borrow::Cow;

use super::{
    DevelopedPhotoResult, PhotoPackageTarget, compute_viewfinder_scopes_for_recipe,
    develop_helpers::package_developed_photo_with_delivery, sanitize_recipe,
    stamp_recipe_xmp_into_dng_bytes, viewfinder::apply_preview_overlays_if_enabled,
};
#[cfg(any(target_arch = "wasm32", test))]
use crate::{capture::develop::DevelopedImage, pipeline::RgbBuffer};
use crate::{
    capture::{
        develop::{
            RawPreviewPlaneDomain, develop_raw_with_framing, recipe_framing_spec,
            render_ungraded_raw_preview_rgb,
        },
        image_ops::crop_float_plane_to_recipe_framing,
        transform::PixelSize,
    },
    color_science::photo_encoder::PhotoDeliveryFormat,
    constants::{
        LIVE_PREVIEW_GRADED_ONLY_QUALITY, LIVE_PREVIEW_NO_JPEG_QUALITY, LIVE_PREVIEW_SCOPE_MAX_DIM,
        Stopwatch,
    },
    cpu_reference::{
        WaveletDenoiseConfig, WaveletDenoiseRecipeExt, WaveletScaleMode,
        rec2020_science::WorkingSpaceMode,
    },
    cpu_reference_overlays::PreclipGamutSource,
    pipeline::{
        dng_opcode::DngNoiseModel,
        grading::{
            grade_float_plane_owned_with_noise_or_fallback,
            grade_float_plane_with_noise_or_fallback,
            grade_scene_rec2020_preview_with_vst_or_fallback,
        },
        negative::run_vst_wavelet_denoise_gpu_or_simd_in_place,
    },
    presets::{FilmStockId, resolve_active_lut},
    recipe::{FilmRecipe, GamutWarningSpace},
    scopes::encode_rgb_to_bmp,
};

#[must_use]
fn zero_post_ca_if_pre_applied(recipe: &FilmRecipe, pre_ca_applied: bool) -> Cow<'_, FilmRecipe> {
    if pre_ca_applied && recipe.chromatic_aberration_amount != 0.0 {
        Cow::Owned(FilmRecipe {
            chromatic_aberration_amount: 0.0,
            ..recipe.clone()
        })
    } else {
        Cow::Borrowed(recipe)
    }
}

pub(super) fn grade_display_srgb_dng_preview_plane(
    framed_plane_cow: Cow<'_, [[f32; 3]]>,
    (framed_w, framed_h): (u32, u32),
    grading_recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    pre_ca_applied: bool,
) -> (Vec<u8>, String) {
    let effective_recipe = zero_post_ca_if_pre_applied(grading_recipe, pre_ca_applied);
    let vst_cfg = WaveletDenoiseConfig::from_recipe_and_noise(
        &effective_recipe,
        dng_noise,
        stock_id,
        WaveletScaleMode::Preview3Scale,
    );
    if !vst_cfg.is_active() {
        return grade_float_plane_with_noise_or_fallback(
            &framed_plane_cow,
            framed_w,
            framed_h,
            &effective_recipe,
            lut_slice,
            stock_id,
            dng_noise,
        );
    }
    let mut owned = framed_plane_cow.into_owned();
    run_vst_wavelet_denoise_gpu_or_simd_in_place(&mut owned, framed_w, framed_h, &vst_cfg);
    let post_vst_recipe = FilmRecipe {
        denoise_luma: 0.0,
        denoise_chroma: 0.0,
        ..effective_recipe.into_owned()
    };
    grade_float_plane_owned_with_noise_or_fallback(
        owned,
        framed_w,
        framed_h,
        &post_vst_recipe,
        lut_slice,
        stock_id,
        dng_noise,
    )
}

pub(super) fn grade_scene_linear_dng_preview_plane(
    preview_plane: &[[f32; 3]],
    (framed_w, framed_h): (u32, u32),
    grading_recipe: &FilmRecipe,
    lut_slice: Option<&[f32]>,
    stock_id: Option<FilmStockId>,
    dng_noise: Option<DngNoiseModel>,
    pre_ca_applied: bool,
) -> (Vec<u8>, String) {
    let effective_recipe = zero_post_ca_if_pre_applied(grading_recipe, pre_ca_applied);
    #[cfg(target_arch = "wasm32")]
    let skip_vst_for_light_chroma =
        crate::cpu_reference_spatial::use_wasm_light_chroma_fast_denoise(&effective_recipe);
    #[cfg(not(target_arch = "wasm32"))]
    let skip_vst_for_light_chroma = false;
    let dispatch_recipe = if skip_vst_for_light_chroma {
        Cow::Owned(FilmRecipe {
            denoise_luma: 0.0,
            denoise_chroma: 0.0,
            ..effective_recipe.into_owned()
        })
    } else {
        effective_recipe
    };
    grade_scene_rec2020_preview_with_vst_or_fallback(
        preview_plane,
        (framed_w, framed_h),
        &dispatch_recipe,
        lut_slice,
        stock_id,
        dng_noise,
        WaveletScaleMode::Preview3Scale,
    )
}

struct LivePreviewGradeOut<'a> {
    pixels: Vec<u8>,
    backend: String,
    retained_plane: Option<Cow<'a, [[f32; crate::constants::RGB_CHANNELS]]>>,
}

fn grade_dng_live_preview_plane<'a>(
    framed_plane_cow: Cow<'a, [[f32; crate::constants::RGB_CHANNELS]]>,
    dims: (u32, u32),
    domain: RawPreviewPlaneDomain,
    grading_recipe: &FilmRecipe,
    (lut_slice, stock_id): (Option<&[f32]>, Option<FilmStockId>),
    (dng_noise, pre_ca_applied, retain_plane): (Option<DngNoiseModel>, bool, bool),
) -> LivePreviewGradeOut<'a> {
    let (pixels, backend, retained_plane) = match domain {
        RawPreviewPlaneDomain::SceneLinearRec2020 => {
            let (px, backend) = grade_scene_linear_dng_preview_plane(
                &framed_plane_cow,
                dims,
                grading_recipe,
                lut_slice,
                stock_id,
                dng_noise,
                pre_ca_applied,
            );
            (px, backend, retain_plane.then_some(framed_plane_cow))
        }
        RawPreviewPlaneDomain::DisplaySrgb if retain_plane => {
            let (px, backend) = grade_display_srgb_dng_preview_plane(
                Cow::Borrowed(framed_plane_cow.as_ref()),
                dims,
                grading_recipe,
                lut_slice,
                stock_id,
                dng_noise,
                pre_ca_applied,
            );
            (px, backend, Some(framed_plane_cow))
        }
        RawPreviewPlaneDomain::DisplaySrgb => {
            let (px, backend) = grade_display_srgb_dng_preview_plane(
                framed_plane_cow,
                dims,
                grading_recipe,
                lut_slice,
                stock_id,
                dng_noise,
                pre_ca_applied,
            );
            (px, backend, None)
        }
    };
    LivePreviewGradeOut {
        pixels,
        backend,
        retained_plane,
    }
}

fn develop_dng_live_preview(
    dng_bytes: &[u8],
    sanitized: &FilmRecipe,
    grading_recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    edit_crop: f32,
    skip_ungraded_bmp: bool,
    start: Stopwatch,
) -> Result<DevelopedPhotoResult, String> {
    let cached = crate::preview_buffer::decode_or_reuse_cached_dng_preview(
        dng_bytes,
        grading_recipe,
        !skip_ungraded_bmp,
    )
    .map_err(|e| e.to_string())?;
    let (framed_w, framed_h, framed_plane_cow) = crop_float_plane_to_recipe_framing(
        &cached.plane,
        cached.width,
        cached.height,
        sanitized,
        edit_crop,
    );
    let ungraded_bmp_bytes = if skip_ungraded_bmp {
        Vec::new()
    } else if framed_w == cached.width && framed_h == cached.height {
        cached.ungraded_thumbnail_bytes
    } else {
        let ungraded_pixels = render_ungraded_raw_preview_rgb(
            &framed_plane_cow,
            PixelSize {
                width: framed_w,
                height: framed_h,
            },
            cached.domain,
        );
        encode_rgb_to_bmp(&ungraded_pixels, framed_w, framed_h)
    };
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let needs_preclip_gamut = sanitized.has_any_monitoring_overlay()
        && sanitized.gamut_warning_space != GamutWarningSpace::Off;
    let working_space = match cached.domain {
        RawPreviewPlaneDomain::SceneLinearRec2020 => WorkingSpaceMode::SceneLinearRec2020,
        RawPreviewPlaneDomain::DisplaySrgb => WorkingSpaceMode::LegacySrgb,
    };
    let LivePreviewGradeOut {
        pixels: mut graded_pixels,
        backend: execution_backend,
        retained_plane,
    } = grade_dng_live_preview_plane(
        framed_plane_cow,
        (framed_w, framed_h),
        cached.domain,
        grading_recipe,
        (lut_slice, stock_id),
        (cached.dng_noise, cached.pre_ca_applied, needs_preclip_gamut),
    );
    let scopes = compute_viewfinder_scopes_for_recipe(
        &graded_pixels,
        framed_w,
        framed_h,
        sanitized,
        LIVE_PREVIEW_SCOPE_MAX_DIM,
    );
    let preclip_source = match retained_plane.as_deref() {
        Some(plane) => PreclipGamutSource::FloatPlane {
            plane,
            working_space,
        },
        None => PreclipGamutSource::None,
    };
    apply_preview_overlays_if_enabled(
        &mut graded_pixels,
        preclip_source,
        None,
        framed_w,
        framed_h,
        sanitized,
    );
    let preview_bmp_bytes = encode_rgb_to_bmp(&graded_pixels, framed_w, framed_h);
    Ok(DevelopedPhotoResult {
        width: framed_w,
        height: framed_h,
        jpeg_bytes: Vec::new(),
        preview_bmp_bytes,
        ungraded_bmp_bytes,
        dng_bytes: None,
        scopes,
        execution_backend,
        processing_time_ms: start.elapsed_ms(),
    })
}

pub(super) fn develop_dng_bytes_impl(
    dng_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
) -> Result<DevelopedPhotoResult, String> {
    let start = Stopwatch::start();
    let sanitized = sanitize_recipe(recipe);
    let edit_crop = crate::preview_buffer::active_edit_crop_factor();
    let is_live_preview =
        quality == LIVE_PREVIEW_NO_JPEG_QUALITY || quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;
    let skip_ungraded_bmp = quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;
    let grading_recipe = if is_live_preview {
        sanitized.for_live_preview()
    } else {
        sanitized.without_framing_matte()
    };
    if is_live_preview {
        return develop_dng_live_preview(
            &dng_bytes,
            &sanitized,
            &grading_recipe,
            stock_id,
            edit_crop,
            skip_ungraded_bmp,
            start,
        );
    }
    let _photo_guard = crate::workload_priority::PhotoDevelopmentGuard::enter();
    let developed = develop_raw_with_framing(
        &dng_bytes,
        &grading_recipe,
        stock_id,
        recipe_framing_spec(&sanitized, edit_crop),
    )
    .map_err(|e| e.to_string())?;
    crate::workload_priority::yield_photo_development_if_foreground_active();
    let capture_time = crate::capture::exif_xmp::extract_capture_timestamp_from_photo(&dng_bytes);
    let user_caption = crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(&dng_bytes);
    let stamped_dng = stamp_recipe_xmp_into_dng_bytes(dng_bytes, &sanitized, stock_id);
    package_developed_photo_with_delivery(
        developed,
        PhotoPackageTarget {
            recipe: &sanitized,
            stock_id,
            format,
            quality,
            dng_bytes: Some(stamped_dng),
            capture_time,
            user_caption: user_caption.as_deref(),
            crop_factor: edit_crop,
        },
        start,
    )
}

#[cfg(any(target_arch = "wasm32", test))]
fn build_ungraded_wasm_preview_rgb(
    framed_plane: &[[f32; 3]],
    framed_size: PixelSize,
    domain: RawPreviewPlaneDomain,
) -> Result<RgbBuffer, String> {
    use crate::capture::{
        develop::downsample::downsample_float_plane_to_size,
        finishing::{PREVIEW_LONG_EDGE_PX, fit_long_edge},
    };
    let ungraded_size = fit_long_edge(framed_size, PREVIEW_LONG_EDGE_PX);
    if ungraded_size == framed_size {
        return Ok(RgbBuffer {
            width: framed_size.width,
            height: framed_size.height,
            pixels: render_ungraded_raw_preview_rgb(framed_plane, framed_size, domain),
        });
    }
    let down_plane = downsample_float_plane_to_size(framed_plane, framed_size, ungraded_size)
        .map_err(|e| e.to_string())?;
    Ok(RgbBuffer {
        width: ungraded_size.width,
        height: ungraded_size.height,
        pixels: render_ungraded_raw_preview_rgb(&down_plane, ungraded_size, domain),
    })
}

#[cfg(any(target_arch = "wasm32", test))]
pub(crate) fn develop_dng_bytes_wasm_worker(
    dng_bytes: Vec<u8>,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    format: PhotoDeliveryFormat,
    quality: u8,
    max_long_edge: u32,
) -> Result<DevelopedPhotoResult, String> {
    use crate::capture::develop::decode_raw_preview_plane;
    let is_live_preview =
        quality == LIVE_PREVIEW_NO_JPEG_QUALITY || quality == LIVE_PREVIEW_GRADED_ONLY_QUALITY;
    if is_live_preview {
        return develop_dng_bytes_impl(dng_bytes, recipe, stock_id, format, quality);
    }
    let hdr = crate::capture::inspect_encoded_image_header(&dng_bytes);
    if hdr.width > 0 && hdr.height > 0 && hdr.width.max(hdr.height) <= max_long_edge {
        return develop_dng_bytes_impl(dng_bytes, recipe, stock_id, format, quality);
    }
    let start = Stopwatch::start();
    let sanitized = sanitize_recipe(recipe);
    let edit_crop = crate::preview_buffer::active_edit_crop_factor();
    let decode_recipe = sanitized.without_framing_matte();
    let grading_recipe = sanitized.without_preview_overlays().without_framing_matte();
    let decoded = decode_raw_preview_plane(&dng_bytes, &decode_recipe, max_long_edge)
        .map_err(|e| e.to_string())?;
    let (framed_w, framed_h, framed_plane_cow) = crop_float_plane_to_recipe_framing(
        &decoded.plane,
        decoded.size.width,
        decoded.size.height,
        &sanitized,
        edit_crop,
    );
    let framed_size = PixelSize {
        width: framed_w,
        height: framed_h,
    };
    let ungraded = build_ungraded_wasm_preview_rgb(&framed_plane_cow, framed_size, decoded.domain)?;
    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);
    let (graded_pixels, execution_backend) = match decoded.domain {
        RawPreviewPlaneDomain::SceneLinearRec2020 => grade_scene_linear_dng_preview_plane(
            &framed_plane_cow,
            (framed_w, framed_h),
            &grading_recipe,
            lut_slice,
            stock_id,
            decoded.dng_noise,
            decoded.pre_ca_applied,
        ),
        RawPreviewPlaneDomain::DisplaySrgb => grade_display_srgb_dng_preview_plane(
            framed_plane_cow,
            (framed_w, framed_h),
            &grading_recipe,
            lut_slice,
            stock_id,
            decoded.dng_noise,
            decoded.pre_ca_applied,
        ),
    };
    let capture_time = crate::capture::exif_xmp::extract_capture_timestamp_from_photo(&dng_bytes);
    let user_caption = crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(&dng_bytes);
    let stamped_dng = stamp_recipe_xmp_into_dng_bytes(dng_bytes, &sanitized, stock_id);
    let developed = DevelopedImage::from_full(
        RgbBuffer {
            width: framed_w,
            height: framed_h,
            pixels: graded_pixels,
        },
        ungraded,
        execution_backend,
    );
    package_developed_photo_with_delivery(
        developed,
        PhotoPackageTarget {
            recipe: &sanitized,
            stock_id,
            format,
            quality,
            dng_bytes: Some(stamped_dng),
            capture_time,
            user_caption: user_caption.as_deref(),
            crop_factor: edit_crop,
        },
        start,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::export_synthetic_raw_dng,
        capture::exif_xmp::extract_recipe_from_photo_xmp,
        color_science::{DISPLAY_P3_ICC_PROFILE, OutputColorSpace},
        optics::FramingAspectRatio,
        preview_buffer::ActiveEditCropGuard,
        recipe::MonitoringOverlays,
        scopes::SyntheticScenePreset,
    };

    const TEST_SRC_W: u32 = 128;
    const TEST_SRC_H: u32 = 96;
    const TEST_MAX_EDGE: u32 = 64;
    const TEST_EXPECTED_H: u32 = 48;
    const TEST_ISO: u32 = 200;
    const TEST_SHUTTER_DENOM: f32 = 125.0;
    const TEST_FOCUS_M: f32 = 2.0;
    const TEST_QUALITY: u8 = 90;
    const TEST_HIGH_QUALITY: u8 = 100;
    const TEST_ROLL_DEG: f32 = 2.5;
    const TEST_CROP_2X: f32 = 2.0;
    const TEST_GRAIN_AMOUNT: f32 = 0.55;
    const MIN_GRAIN_DIFF_SUM: u64 = 128;
    const MIN_P3_VS_SRGB_DIFF_SUM: u64 = 128;

    fn decode_jpeg_rgb8(bytes: &[u8]) -> Vec<u8> {
        image::load_from_memory_with_format(bytes, image::ImageFormat::Jpeg)
            .expect("decode JPEG bytes")
            .to_rgb8()
            .into_raw()
    }

    fn rgb_abs_diff_sum(a: &[u8], b: &[u8]) -> u64 {
        assert_eq!(a.len(), b.len());
        a.iter()
            .zip(b.iter())
            .map(|(&lhs, &rhs)| u64::from(lhs.abs_diff(rhs)))
            .sum()
    }

    fn assert_wasm_display_p3_and_grain_preserved(dng: &[u8]) {
        // P0.1: Display P3 pixel match & non-zero grain must be preserved even when
        // `overlays.false_color_enabled = true` (never stripped via `for_live_preview()`).
        let p3_clean_recipe = FilmRecipe {
            film_stock: Some(FilmStockId::Golden200),
            color_space: OutputColorSpace::DisplayP3,
            grain_amount: TEST_GRAIN_AMOUNT,
            overlays: MonitoringOverlays::NONE,
            ..FilmRecipe::default()
        };
        let p3_false_color_recipe = FilmRecipe {
            overlays: MonitoringOverlays {
                false_color_enabled: true,
                ..MonitoringOverlays::NONE
            },
            ..p3_clean_recipe.clone()
        };
        let p3_no_grain_recipe = FilmRecipe {
            grain_amount: 0.0,
            ..p3_clean_recipe.clone()
        };
        let srgb_grain_recipe = FilmRecipe {
            color_space: OutputColorSpace::Srgb,
            ..p3_clean_recipe.clone()
        };

        let p3_fc_out = develop_dng_bytes_wasm_worker(
            dng.to_vec(),
            p3_false_color_recipe,
            Some(FilmStockId::Golden200),
            PhotoDeliveryFormat::Jpeg,
            TEST_HIGH_QUALITY,
            TEST_MAX_EDGE,
        )
        .expect("wasm worker DisplayP3 + false_color develop");
        let p3_clean_out = develop_dng_bytes_wasm_worker(
            dng.to_vec(),
            p3_clean_recipe,
            Some(FilmStockId::Golden200),
            PhotoDeliveryFormat::Jpeg,
            TEST_HIGH_QUALITY,
            TEST_MAX_EDGE,
        )
        .expect("wasm worker DisplayP3 clean develop");
        let p3_no_grain_out = develop_dng_bytes_wasm_worker(
            dng.to_vec(),
            p3_no_grain_recipe,
            Some(FilmStockId::Golden200),
            PhotoDeliveryFormat::Jpeg,
            TEST_HIGH_QUALITY,
            TEST_MAX_EDGE,
        )
        .expect("wasm worker DisplayP3 no-grain develop");
        let srgb_out = develop_dng_bytes_wasm_worker(
            dng.to_vec(),
            srgb_grain_recipe,
            Some(FilmStockId::Golden200),
            PhotoDeliveryFormat::Jpeg,
            TEST_HIGH_QUALITY,
            TEST_MAX_EDGE,
        )
        .expect("wasm worker sRGB develop");

        assert!(
            p3_fc_out
                .jpeg_bytes
                .windows(DISPLAY_P3_ICC_PROFILE.len())
                .any(|chunk| chunk == DISPLAY_P3_ICC_PROFILE),
            "DisplayP3 WASM export must embed DISPLAY_P3_ICC_PROFILE"
        );
        let p3_fc_rgb = decode_jpeg_rgb8(&p3_fc_out.jpeg_bytes);
        let p3_clean_rgb = decode_jpeg_rgb8(&p3_clean_out.jpeg_bytes);
        let p3_no_grain_rgb = decode_jpeg_rgb8(&p3_no_grain_out.jpeg_bytes);
        let srgb_rgb = decode_jpeg_rgb8(&srgb_out.jpeg_bytes);

        assert_eq!(
            p3_fc_rgb, p3_clean_rgb,
            "false_color_enabled must not alter DisplayP3 pixels or suppress film grain"
        );
        assert_eq!(p3_fc_out.scopes, p3_clean_out.scopes);
        assert!(
            rgb_abs_diff_sum(&p3_fc_rgb, &p3_no_grain_rgb) >= MIN_GRAIN_DIFF_SUM,
            "non-zero grain must be preserved when false_color_enabled = true"
        );
        assert!(
            rgb_abs_diff_sum(&p3_fc_rgb, &srgb_rgb) >= MIN_P3_VS_SRGB_DIFF_SUM,
            "DisplayP3 output pixels must be encoded in DisplayP3 gamut, not downgraded to sRGB"
        );
    }

    #[test]
    fn wasm_worker_dng_develop_caps_long_edge_and_stamps_recipe_xmp() {
        let dng = export_synthetic_raw_dng(
            SyntheticScenePreset::ColorCheckerStudio,
            TEST_SRC_W,
            TEST_SRC_H,
            TEST_ISO,
            1.0_f32 / TEST_SHUTTER_DENOM,
            TEST_FOCUS_M,
        )
        .expect("synthetic DNG export");

        let recipe = FilmRecipe {
            film_stock: Some(FilmStockId::Golden200),
            horizon_roll_deg: TEST_ROLL_DEG,
            ..FilmRecipe::default()
        };

        let out = develop_dng_bytes_wasm_worker(
            dng.clone(),
            recipe.clone(),
            Some(FilmStockId::Golden200),
            PhotoDeliveryFormat::Jpeg,
            TEST_QUALITY,
            TEST_MAX_EDGE,
        )
        .expect("wasm worker DNG develop");

        assert_eq!((out.width, out.height), (TEST_MAX_EDGE, TEST_EXPECTED_H));
        assert_ne!(out.jpeg_bytes.len(), 0);
        assert_ne!(out.preview_bmp_bytes.len(), 0);
        assert_ne!(out.ungraded_bmp_bytes.len(), 0);
        let stamped = out.dng_bytes.expect("stamped DNG archived");
        let extracted = extract_recipe_from_photo_xmp(&stamped).expect("embedded XMP recipe");
        assert_eq!(extracted.film_stock, Some(FilmStockId::Golden200));

        assert_wasm_display_p3_and_grain_preserved(&dng);

        // Verify ActiveEditCropGuard + 1:1 framing produces square bounded output.
        let _crop_guard = ActiveEditCropGuard::enter(TEST_CROP_2X);
        let mut square_recipe = recipe;
        square_recipe.framing_mask = FramingAspectRatio::Ratio1x1;
        let cropped = develop_dng_bytes_wasm_worker(
            dng,
            square_recipe,
            Some(FilmStockId::Golden200),
            PhotoDeliveryFormat::Jpeg,
            TEST_QUALITY,
            TEST_MAX_EDGE,
        )
        .expect("cropped wasm worker DNG develop");
        assert_eq!(cropped.width, cropped.height);
        assert!(cropped.width < TEST_EXPECTED_H);
    }
}
