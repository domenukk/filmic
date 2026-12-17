//! Shared CLI argument types, `EXIF` telemetry extraction, and framed `RGB` development / batch
//! execution helpers for `filmic develop` and `filmic batch`.

mod runner;

use std::{fs, path::Path};

pub use runner::{
    execute_framed_batch_summary, execute_framed_batch_summary_with_format,
    run_framed_single_develop, run_framed_single_develop_with_format,
    run_framed_single_develop_with_outcome, write_output_file_with_parent,
};

pub(crate) use super::inject_filmic_border_comment;
use super::{
    PhotoFrameSpec, PhotoFrameStyle, render_photo_frame, render_photo_frame_for_color_space,
};
pub use crate::cli::args::{FrameAspectArg, FrameCliArgs, FrameStyleArg, SharedDevelopOptions};
use crate::{
    capture::{
        develop::{
            OutputGeometry, RawDevelopOptions, UngradedPreviewPolicy, develop_imported_photo_bytes,
            develop_linear_raw_decoded, develop_mosaic_with_options,
            develop_raw_or_fallback_with_options, develop_rgb, extract_and_log_dng_profile_tables,
            profile_eval::resolve_bayer_mosaic_noise_model,
            try_decode_linear_raw_or_xtrans_dng_with_options,
        },
        exif_xmp::{parse_jpeg_exif_metadata, webp::is_webp},
        finishing::{FramingSpec, display_crop_rect},
        image_ops::{
            crop_and_orient, decode_encoded_image_to_rgb8,
            decode_encoded_image_to_wide_gamut_rec2020_stored, extract_exif_orientation, rgb_size,
        },
        transform::TiffOrientation,
    },
    cli::{
        args::{BatchOutputFormatArg, OutputBitDepthArg},
        burst_ops::MetadataPrivacy,
        emulsion::{CliRawDevelopOverrides, DeferredCliOverrides},
        hdr_io::develop_hdr_float_for_framing,
        resolve_preset_by_query,
    },
    color_science::{
        OutputColorSpace, SpectralGlassFilter,
        filmic_hdr::{FilmicIsoGainMap, GainMapInnerRect, jpeg_has_iso21496_gain_map},
        gamut_map_rec2020_plane_to_rgb8_simd,
    },
    constants::{HDR_IMPORT_HEADROOM_THRESHOLD, JPEG_SOI_MARKER, PNG_MAGIC, RGB_CHANNELS},
    pipeline::{
        RgbBuffer,
        negative::{decode_and_normalize_mosaic_with_recipe, extract_dng_tiff_orientation},
    },
    presets::{FilmStockId, preset_for_stock},
    recipe::FilmRecipe,
};

const NANOS_PER_SECOND_U64: u64 = 1_000_000_000;
const NANOS_PER_SECOND_F64: f64 = 1_000_000_000.0;
const NO_LENS_CROP_FACTOR: f32 = 1.0;
const DEFAULT_CUSTOM_STOCK_CODE: &str = "FILMIC";
const DEFAULT_CUSTOM_RECIPE_NAME: &str = "Custom Recipe";
const DEFAULT_STANDARD_NAME: &str = "Standard";
const DEFAULT_STANDARD_CODE: &str = "ST-100";
const NO_DEFERRED_OVERRIDES: DeferredCliOverrides = DeferredCliOverrides {
    glass_filter: None,
    optical_mist: None,
};
const NO_RAW_OVERRIDES: CliRawDevelopOverrides = CliRawDevelopOverrides {
    demosaic: None,
    hlrecon: None,
};

#[derive(Clone, Copy)]
struct FramedExecutionContext<'a> {
    render: &'a FrameRenderContext<'a>,
    deferred: DeferredCliOverrides,
    raw_overrides: CliRawDevelopOverrides,
    explicit_format: Option<BatchOutputFormatArg>,
    privacy: MetadataPrivacy,
}

/// Resolved film stock display title, short code, and optional built-in [`FilmStockId`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedPresetIdentity {
    pub display_name: String,
    pub stock_code: String,
    pub stock_id: Option<FilmStockId>,
}

/// Optical & exposure telemetry extracted from an input photo container and/or [`FilmRecipe`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InputExifTelemetry {
    pub focal_length_mm: f32,
    pub aperture_f_number: f32,
    pub shutter_speed_s: f64,
    pub iso: u32,
}

/// Immutable rendering context shared across single-image and parallel batch framed development.
#[derive(Debug, Clone, Copy)]
pub struct FrameRenderContext<'a> {
    pub recipe: &'a FilmRecipe,
    pub identity: &'a ResolvedPresetIdentity,
    pub style: PhotoFrameStyle,
    pub caption_opt: Option<&'a str>,
    pub framing: FrameCliArgs,
    pub quality: u8,
    pub bit_depth: OutputBitDepthArg,
}

/// Dimensions, bit depth, color space, and byte count emitted by a single framed CLI develop pass.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FramedDevelopOutcome {
    pub bytes_written: usize,
    pub width: u32,
    pub height: u32,
    pub bit_depth: u8,
    pub color_space: String,
}

/// Resolves the active preset display name, short code, and [`FilmStockId`] for frame imprinting.
#[must_use]
pub fn resolve_active_preset_identity(
    preset_opt: Option<&str>,
    recipe_path_opt: Option<&Path>,
    recipe: &FilmRecipe,
) -> ResolvedPresetIdentity {
    if let Some(query) = preset_opt
        && let Ok(preset) = resolve_preset_by_query(query)
    {
        return ResolvedPresetIdentity {
            display_name: preset.name,
            stock_code: preset.code,
            stock_id: Some(preset.id),
        };
    }
    if let Some(stock_id) = recipe.film_stock {
        let preset = preset_for_stock(stock_id);
        return ResolvedPresetIdentity {
            display_name: preset.name,
            stock_code: preset.code,
            stock_id: Some(preset.id),
        };
    }
    if let Some(recipe_path) = recipe_path_opt {
        let stem = recipe_path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(DEFAULT_CUSTOM_RECIPE_NAME);
        return ResolvedPresetIdentity {
            display_name: stem.replace(['-', '_'], " "),
            stock_code: DEFAULT_CUSTOM_STOCK_CODE.to_string(),
            stock_id: None,
        };
    }
    ResolvedPresetIdentity {
        display_name: DEFAULT_STANDARD_NAME.to_string(),
        stock_code: DEFAULT_STANDARD_CODE.to_string(),
        stock_id: Some(FilmStockId::Standard),
    }
}

// SAFETY-OF-CAST: Optical focal lengths and aperture ratios fit comfortably inside finite f32.
#[expect(
    clippy::cast_possible_truncation,
    reason = "optical focal length and aperture rationals fit well within finite f32 range"
)]
fn rational_to_f32(num: u32, den: u32) -> f32 {
    (f64::from(num) / f64::from(den)) as f32
}

fn nanoseconds_to_seconds_f64(exposure_time_ns: u64) -> f64 {
    let whole_secs = u32::try_from(exposure_time_ns / NANOS_PER_SECOND_U64).unwrap_or(u32::MAX);
    let sub_nanos = u32::try_from(exposure_time_ns % NANOS_PER_SECOND_U64).unwrap_or(0);
    f64::from(whole_secs) + f64::from(sub_nanos) / NANOS_PER_SECOND_F64
}

/// Extracts optical & exposure telemetry from JPEG/WebP/JXL/PNG/TIFF/DNG `EXIF` headers via
/// `img_meta` with fallback to `recipe`.
#[expect(
    clippy::cast_possible_truncation,
    reason = "optical focal lengths and aperture f-numbers fit well within finite f32 range"
)]
#[must_use]
pub fn extract_input_exif_telemetry(file_bytes: &[u8], recipe: &FilmRecipe) -> InputExifTelemetry {
    let mut telemetry = InputExifTelemetry::default();
    let parsed = img_meta::inspect_exif(file_bytes);
    if let Some(mm) = parsed
        .effective_focal_length_mm
        .filter(|&v| v.is_finite() && v > 0.0)
    {
        telemetry.focal_length_mm = mm as f32;
    }
    if let Some(f_num) = parsed
        .aperture_f_number
        .filter(|&v| v.is_finite() && v > 0.0)
    {
        telemetry.aperture_f_number = f_num as f32;
    }
    if let Some(shutter_s) = parsed.shutter_speed_s.filter(|&v| v.is_finite() && v > 0.0) {
        telemetry.shutter_speed_s = shutter_s;
    }
    if let Some(iso_val) = parsed.iso.filter(|&v| v > 0) {
        telemetry.iso = iso_val;
    }
    apply_jpeg_and_recipe_telemetry_fallbacks(&mut telemetry, file_bytes, recipe);
    telemetry
}

fn apply_jpeg_and_recipe_telemetry_fallbacks(
    telemetry: &mut InputExifTelemetry,
    file_bytes: &[u8],
    recipe: &FilmRecipe,
) {
    if let Ok(jpeg_meta) = parse_jpeg_exif_metadata(file_bytes) {
        if telemetry.focal_length_mm <= 0.0 {
            telemetry.focal_length_mm = if jpeg_meta.focal_length_35mm_equiv > 0 {
                f32::from(jpeg_meta.focal_length_35mm_equiv)
            } else {
                jpeg_meta.focal_length_mm
            };
        }
        if telemetry.aperture_f_number <= 0.0
            && let Some((num, den)) = jpeg_meta.f_number.filter(|&(n, d)| n > 0 && d > 0)
        {
            telemetry.aperture_f_number = rational_to_f32(num, den);
        }
        if telemetry.shutter_speed_s <= 0.0
            && jpeg_meta.exposure_time_num > 0
            && jpeg_meta.exposure_time_den > 0
        {
            telemetry.shutter_speed_s =
                f64::from(jpeg_meta.exposure_time_num) / f64::from(jpeg_meta.exposure_time_den);
        }
        if telemetry.iso == 0 && jpeg_meta.iso_speed > 0 {
            telemetry.iso = u32::from(jpeg_meta.iso_speed);
        }
    }
    if telemetry.shutter_speed_s <= 0.0 && recipe.exposure_time_ns > 0 {
        telemetry.shutter_speed_s = nanoseconds_to_seconds_f64(recipe.exposure_time_ns);
    }
    if telemetry.iso == 0 && recipe.iso > 0 {
        telemetry.iso = recipe.iso;
    }
}

/// Builds a [`PhotoFrameSpec`] populated with the active preset display name, `EXIF` telemetry,
/// custom caption, and `--hide-frame-sim` / `--hide-frame-exif` flags.
#[must_use]
pub fn build_photo_frame_spec(
    style: PhotoFrameStyle,
    identity: &ResolvedPresetIdentity,
    telemetry: InputExifTelemetry,
    caption_opt: Option<&str>,
    framing: FrameCliArgs,
) -> PhotoFrameSpec {
    let caption_label = caption_opt.map_or("", str::trim).to_string();
    let has_caption = !caption_label.is_empty();
    PhotoFrameSpec {
        style,
        film_simulation: identity.display_name.clone(),
        stock_code: identity.stock_code.clone(),
        focal_length_mm: telemetry.focal_length_mm,
        aperture_f_number: telemetry.aperture_f_number,
        shutter_speed_s: telemetry.shutter_speed_s,
        iso: telemetry.iso,
        caption_label,
        show_film_simulation: !framing.hide_frame_sim,
        show_exposure_metadata: !framing.hide_frame_exif,
        show_caption_label: has_caption,
    }
}

/// Applies the requested inner [`FrameAspectArg`] crop to `developed_rgb` and renders `spec`
/// via [`render_photo_frame`] when `spec.style != PhotoFrameStyle::None`.
///
/// # Errors
///
/// Returns an error description if aspect cropping or border rendering fails.
pub fn apply_aspect_and_photo_frame(
    developed_rgb: RgbBuffer,
    aspect: FrameAspectArg,
    spec: &PhotoFrameSpec,
) -> Result<RgbBuffer, String> {
    let cropped_rgb = if aspect == FrameAspectArg::Original {
        developed_rgb
    } else {
        let crop_rect = display_crop_rect(
            rgb_size(&developed_rgb),
            FramingSpec {
                crop_factor: NO_LENS_CROP_FACTOR,
                aspect: aspect.to_aspect_frame(),
            },
        )
        .map_err(|e| format!("Frame aspect crop failed: {e}"))?;
        crop_and_orient(developed_rgb, crop_rect, TiffOrientation::TopLeft)
            .map_err(|e| format!("Frame aspect orient failed: {e}"))?
    };
    if spec.style == PhotoFrameStyle::None {
        return Ok(cropped_rgb);
    }
    render_photo_frame(&cropped_rgb, spec).map_err(|e| format!("Photo frame render failed: {e}"))
}

fn apply_glass_filter_rec2020(
    recipe: &FilmRecipe,
    glass_filter: Option<SpectralGlassFilter>,
) -> FilmRecipe {
    let Some(flt) = glass_filter else {
        return recipe.clone();
    };
    let mut out = recipe.for_raw_input();
    if flt == SpectralGlassFilter::DidymiumSodiumNotch {
        out.spectral_glass_filter = flt;
    } else {
        out.spectral_glass_filter = SpectralGlassFilter::None;
        flt.apply_to_recipe_matrix(&mut out);
    }
    out
}

fn apply_glass_filter_rec709(
    recipe: &FilmRecipe,
    glass_filter: Option<SpectralGlassFilter>,
) -> FilmRecipe {
    let Some(flt) = glass_filter else {
        return recipe.for_rgb_input();
    };
    let mut out = recipe.for_rgb_input();
    if flt == SpectralGlassFilter::DidymiumSodiumNotch {
        out.spectral_glass_filter = flt;
    } else {
        out.spectral_glass_filter = SpectralGlassFilter::None;
        flt.apply_to_recipe_matrix(&mut out);
    }
    out
}

#[must_use]
fn is_plain_8bit_srgb_container(encoded_bytes: &[u8]) -> bool {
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
    if header.kind == img_meta::ContainerKind::Jpeg && jpeg_has_iso21496_gain_map(encoded_bytes) {
        return false;
    }
    if let Some(icc) = img_codecs::extract_container_icc_profile(encoded_bytes) {
        return match img_codecs::classify_icc_color_space(&icc, None) {
            Ok(space) => space == img_codecs::DetectedIccColorSpace::Srgb,
            Err(err) => {
                log::debug!("ICC classification failed on framed import probe: {err}");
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

fn develop_imported_photo_for_framing(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    glass_filter: Option<SpectralGlassFilter>,
) -> Result<(RgbBuffer, Option<FilmicIsoGainMap>, FilmRecipe), crate::capture::error::CaptureError>
{
    let Some(flt) = glass_filter else {
        let developed =
            develop_imported_photo_bytes(file_bytes, recipe, stock_id, OutputGeometry::Stored)?;
        return Ok((developed.graded, developed.scene_gain_map, recipe.clone()));
    };
    if recipe.color_space == OutputColorSpace::DisplayP3 {
        let rec2020_recipe = apply_glass_filter_rec2020(recipe, Some(flt));
        let developed = develop_imported_photo_bytes(
            file_bytes,
            &rec2020_recipe,
            stock_id,
            OutputGeometry::Stored,
        )?;
        return Ok((developed.graded, developed.scene_gain_map, rec2020_recipe));
    }
    if is_plain_8bit_srgb_container(file_bytes) {
        let rec709_recipe = apply_glass_filter_rec709(recipe, Some(flt));
        let developed = develop_imported_photo_bytes(
            file_bytes,
            &rec709_recipe,
            stock_id,
            OutputGeometry::Stored,
        )?;
        return Ok((developed.graded, developed.scene_gain_map, rec709_recipe));
    }
    let (linear_2020, stored_size, is_wide_or_hdr) =
        decode_encoded_image_to_wide_gamut_rec2020_stored(file_bytes)?;
    let has_hdr = plane_has_hdr_headroom(&linear_2020);
    if !is_wide_or_hdr && !has_hdr {
        let srgb_buf = if !crate::pipeline::jxl::is_jxl(file_bytes)
            && let Ok(exact_srgb) = decode_encoded_image_to_rgb8(file_bytes)
        {
            drop(linear_2020);
            exact_srgb
        } else {
            let pixels = gamut_map_rec2020_plane_to_rgb8_simd(&linear_2020, OutputColorSpace::Srgb);
            drop(linear_2020);
            RgbBuffer {
                width: stored_size.width,
                height: stored_size.height,
                pixels,
            }
        };
        let rec709_recipe = apply_glass_filter_rec709(recipe, Some(flt));
        let orientation = extract_exif_orientation(file_bytes);
        let developed = develop_rgb(
            srgb_buf,
            &rec709_recipe,
            stock_id,
            OutputGeometry::OrientedStored(orientation),
        )?;
        return Ok((developed.graded, developed.scene_gain_map, rec709_recipe));
    }
    drop(linear_2020);
    let rec2020_recipe = apply_glass_filter_rec2020(recipe, Some(flt));
    let developed = develop_imported_photo_bytes(
        file_bytes,
        &rec2020_recipe,
        stock_id,
        OutputGeometry::Stored,
    )?;
    let effective_recipe = if has_hdr {
        rec2020_recipe
    } else {
        rec2020_recipe.for_rgb_input()
    };
    Ok((developed.graded, developed.scene_gain_map, effective_recipe))
}

/// Develops genuine RAW/DNG inputs (`LinearRaw`, `6×6` X-Trans DNG/`.RAF`, Bayer DNG, and
/// vendor RAWs) in `Rec.2020` without silently falling back to the display-RGB TIFF decoder, so
/// non-RAW 8/16/32-bit RGB `.tif`/`.tiff` files route cleanly to [`develop_imported_photo_for_framing`].
fn has_dng_profile_or_gain_tables(file_bytes: &[u8]) -> bool {
    if extract_and_log_dng_profile_tables(file_bytes).has_color_tables() {
        return true;
    }
    dng_io::is_true_adobe_dng(file_bytes)
        && crate::pipeline::dng_opcode::extract_dng_tiff_metadata(file_bytes)
            .profile_gain_table_map
            .is_some()
}

fn try_develop_raw_for_framing(
    file_bytes: &[u8],
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    glass_filter: Option<SpectralGlassFilter>,
    raw_opts: RawDevelopOptions,
) -> Result<(RgbBuffer, Option<FilmicIsoGainMap>, FilmRecipe), crate::capture::error::CaptureError>
{
    let raw_recipe = apply_glass_filter_rec2020(recipe, glass_filter);
    let resolved_geometry =
        OutputGeometry::OrientedStored(extract_dng_tiff_orientation(file_bytes));
    let developed = crate::workload_priority::run_in_background_photo_pool(|| {
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        if let Some(lr_res) =
            try_decode_linear_raw_or_xtrans_dng_with_options(file_bytes, &raw_recipe, raw_opts)
        {
            let decoded = lr_res?;
            let geom = OutputGeometry::OrientedStored(decoded.embedded_orientation);
            return develop_linear_raw_decoded(decoded, &raw_recipe, stock_id, None, geom);
        }
        if has_dng_profile_or_gain_tables(file_bytes) {
            return develop_raw_or_fallback_with_options(
                file_bytes,
                &raw_recipe,
                stock_id,
                OutputGeometry::Stored,
                raw_opts,
            );
        }
        let mosaic = decode_and_normalize_mosaic_with_recipe(file_bytes, &raw_recipe)?;
        let noise = resolve_bayer_mosaic_noise_model(file_bytes, &mosaic, raw_recipe.iso);
        let mosaic = mosaic.with_dng_noise(Some(noise));
        develop_mosaic_with_options(
            &mosaic,
            &raw_recipe,
            stock_id,
            resolved_geometry,
            UngradedPreviewPolicy::Include,
            raw_opts,
        )
    })?;
    Ok((developed.graded, developed.scene_gain_map, raw_recipe))
}

fn decode_and_develop_with_gain_map(
    file_bytes: &[u8],
    path: &Path,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    glass_filter: Option<SpectralGlassFilter>,
    raw_overrides: CliRawDevelopOverrides,
) -> Result<(RgbBuffer, Option<FilmicIsoGainMap>, FilmRecipe), String> {
    if let Some((rgb, eff)) =
        develop_hdr_float_for_framing(file_bytes, recipe, stock_id, glass_filter, raw_overrides)?
    {
        return Ok((rgb, None, eff));
    }
    if file_bytes.starts_with(&JPEG_SOI_MARKER)
        || file_bytes.starts_with(&PNG_MAGIC)
        || is_webp(file_bytes)
        || crate::pipeline::jxl::is_jxl(file_bytes)
    {
        raw_overrides.reject_if_active(&format!("non-RAW input '{}'", path.display()))?;
        return develop_imported_photo_for_framing(file_bytes, recipe, stock_id, glass_filter)
            .map_err(|e| format!("Photo development failed for '{}': {e}", path.display()));
    }
    let effective_recipe = match raw_overrides.hlrecon {
        Some(hl) => std::borrow::Cow::Owned(FilmRecipe {
            highlight_reconstruct: crate::recipe::HighlightReconstructConfig::from_raw_develop(hl),
            ..recipe.clone()
        }),
        None => std::borrow::Cow::Borrowed(recipe),
    };
    let raw_opts = RawDevelopOptions::with_demosaic(raw_overrides.demosaic);
    match try_develop_raw_for_framing(
        file_bytes,
        &effective_recipe,
        stock_id,
        glass_filter,
        raw_opts,
    ) {
        Ok(result) => Ok(result),
        Err(raw_err)
            if raw_opts.demosaic_method.is_some()
                && raw_err.kind == crate::capture::error::CaptureErrorKind::UnsupportedFormat =>
        {
            Err(format!(
                "RAW development failed for '{}': {raw_err}",
                path.display()
            ))
        }
        Err(raw_err) => {
            if let Ok(result) =
                develop_imported_photo_for_framing(file_bytes, recipe, stock_id, glass_filter)
            {
                raw_overrides.reject_if_active(&format!("non-RAW input '{}'", path.display()))?;
                return Ok(result);
            }
            if let Ok(img) = image::load_from_memory(file_bytes) {
                raw_overrides.reject_if_active(&format!("non-RAW input '{}'", path.display()))?;
                let rgb = img.to_rgb8();
                let (width, height) = (rgb.width(), rgb.height());
                if width > 0 && height > 0 {
                    let buffer = RgbBuffer {
                        width,
                        height,
                        pixels: rgb.into_raw(),
                    };
                    let rgb_recipe = apply_glass_filter_rec709(recipe, glass_filter);
                    let developed =
                        develop_rgb(buffer, &rgb_recipe, stock_id, OutputGeometry::Stored)
                            .map_err(|e| format!("Raster development failed: {e}"))?;
                    return Ok((developed.graded, None, rgb_recipe));
                }
            }
            Err(format!(
                "Unrecognized file format for '{}' ({raw_err})",
                path.display()
            ))
        }
    }
}

fn encode_framed_output_bytes(
    framed_rgb: &RgbBuffer,
    (inner_rect, inner_gain_map): (GainMapInnerRect, Option<&FilmicIsoGainMap>),
    output_path: &Path,
    source_bytes: &[u8],
    exec: &FramedExecutionContext<'_>,
    spec: &PhotoFrameSpec,
) -> Result<Vec<u8>, String> {
    crate::cli::burst_ops::encode_framed_photo_output(
        &crate::cli::burst_ops::FramedPhotoEncodeInput {
            framed_rgb,
            framed_rgb16: None,
            inner_rect,
            inner_gain_map,
            output_path,
            explicit_format: exec.explicit_format,
            source_bytes,
            recipe: exec.render.recipe,
            stock_id: exec.render.identity.stock_id,
            quality: exec.render.quality,
            bit_depth: exec.render.bit_depth,
            spec,
            privacy: exec.privacy,
        },
    )
}

fn develop_and_frame_single_file_with_overrides(
    input_path: &Path,
    output_path: &Path,
    exec: &FramedExecutionContext<'_>,
) -> Result<(Vec<u8>, u32, u32), String> {
    let ctx = exec.render;
    let source_bytes = fs::read(input_path)
        .map_err(|e| format!("Failed to read '{}': {e}", input_path.display()))?;
    let telemetry = extract_input_exif_telemetry(&source_bytes, ctx.recipe);
    let mist_recipe = match exec.deferred.optical_mist {
        Some((mist_profile, mist_strength)) => std::borrow::Cow::Owned(
            ctx.recipe
                .clone()
                .with_optical_mist(mist_profile, mist_strength),
        ),
        None => std::borrow::Cow::Borrowed(ctx.recipe),
    };
    let spec = build_photo_frame_spec(
        ctx.style,
        ctx.identity,
        telemetry,
        ctx.caption_opt,
        ctx.framing,
    );
    if super::render_16bit::wants_16bit_framed_output(
        output_path,
        exec.explicit_format,
        ctx.bit_depth,
    ) {
        return super::render_16bit::develop_and_frame_single_file_16bit(
            &super::render_16bit::Framed16BitSingleRequest {
                input_path,
                output_path,
                source_bytes: &source_bytes,
                base_recipe: &mist_recipe,
                glass_filter: exec.deferred.glass_filter,
                raw_overrides: exec.raw_overrides,
                explicit_format: exec.explicit_format,
                frame_aspect: ctx.framing.frame_aspect,
                spec: &spec,
                stock_id: ctx.identity.stock_id,
                quality: ctx.quality,
                privacy: exec.privacy,
            },
        );
    }
    let (developed_rgb, scene_gm, effective_recipe) = decode_and_develop_with_gain_map(
        &source_bytes,
        input_path,
        &mist_recipe,
        ctx.identity.stock_id,
        exec.deferred.glass_filter,
        exec.raw_overrides,
    )?;
    let target_space = effective_recipe.color_space;
    let cropped_rgb = if ctx.framing.frame_aspect == FrameAspectArg::Original {
        developed_rgb
    } else {
        let crop_rect = display_crop_rect(
            rgb_size(&developed_rgb),
            FramingSpec {
                crop_factor: NO_LENS_CROP_FACTOR,
                aspect: ctx.framing.frame_aspect.to_aspect_frame(),
            },
        )
        .map_err(|e| format!("Frame aspect crop failed: {e}"))?;
        crop_and_orient(developed_rgb, crop_rect, TiffOrientation::TopLeft)
            .map_err(|e| format!("Frame aspect orient failed: {e}"))?
    };
    let inner_gm = if ctx.framing.frame_aspect == FrameAspectArg::Original {
        scene_gm
    } else {
        None
    };
    let (final_rgb, inner_rect) =
        render_photo_frame_for_color_space(&cropped_rgb, &spec, target_space)
            .map_err(|e| format!("Photo frame render failed: {e}"))?;
    let (out_w, out_h) = (final_rgb.width, final_rgb.height);
    let effective_ctx = FrameRenderContext {
        recipe: &effective_recipe,
        ..*ctx
    };
    let effective_exec = FramedExecutionContext {
        render: &effective_ctx,
        ..*exec
    };
    let encoded_bytes = encode_framed_output_bytes(
        &final_rgb,
        (inner_rect, inner_gm.as_ref()),
        output_path,
        &source_bytes,
        &effective_exec,
        &spec,
    )?;
    Ok((encoded_bytes, out_w, out_h))
}

/// Develops `input_path` into an `RGB` buffer, applies `ctx.framing` aspect crop & border, and
/// encodes the final JPEG/PNG/WebP/JXL bytes without intermediate lossy re-compression.
///
/// # Errors
///
/// Returns an error if reading, decoding, grading, framing, or encoding fails.
pub fn develop_and_frame_single_file(
    input_path: &Path,
    output_path: &Path,
    ctx: &FrameRenderContext<'_>,
) -> Result<(Vec<u8>, u32, u32), String> {
    let exec = FramedExecutionContext {
        render: ctx,
        deferred: NO_DEFERRED_OVERRIDES,
        raw_overrides: NO_RAW_OVERRIDES,
        explicit_format: None,
        privacy: MetadataPrivacy::Preserve,
    };
    develop_and_frame_single_file_with_overrides(input_path, output_path, &exec)
}

#[cfg(test)]
mod tests;
