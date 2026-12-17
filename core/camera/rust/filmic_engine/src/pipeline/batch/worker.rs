//! Per-item decoding, orientation normalization, GPU/CPU grading, and EXIF/XMP preservation
//! for parallel batch processing.

use std::{fs, path::Path};

use super::{
    BatchConfig, BatchErrorKind, BatchItemFailure, BatchItemReport,
    BatchItemSuccess as ItemSuccess, BatchOptions, BatchOutputFormat, MEGAPIXEL_DIVISOR,
    MILLIS_PER_SECOND_F64,
};
use crate::{
    capture::{
        develop::{
            OutputGeometry, RawDevelopOptions, RawPreviewPlaneDomain,
            decode_raw_preview_plane_with_options, develop_linear_raw_decoded,
            develop_raw_or_fallback_with_options, encode_finished_photo_with_gain_map,
            try_decode_linear_raw_or_xtrans_dng_with_options,
        },
        exif_xmp::{
            PhotoEmbedMetadata, PhotoExifMetadata, extract_capture_timestamp_from_photo,
            extract_source_photo_exif, webp::is_webp,
        },
        image_ops::{
            DecodedHighPrecisionRaster, decode_upright_rgb_from_encoded_bytes,
            try_decode_high_precision_raster,
        },
        transform::{PixelRect, TiffOrientation, orient_region},
    },
    color_science::{
        OutputColorSpace, SpectralGlassFilter, filmic_hdr::FilmicIsoGainMap,
        photo_encoder::PhotoDeliveryFormat,
    },
    constants::{JPEG_SOI_MARKER, PNG_MAGIC, RGB_CHANNELS, Stopwatch},
    cpu_reference::{
        cpu_grade_display_rec2020_plane_to_rgb_f32, cpu_grade_float_plane_to_rgb_f32,
        cpu_grade_rgb_to_rgb_f32, cpu_grade_scene_rec2020_plane_to_rgb_f32,
    },
    pipeline::{
        Rgb16Buffer, RgbBuffer,
        grading::{
            grade_display_rec2020_plane_owned_with_noise_or_fallback,
            grade_scene_rec2020_plane_owned_with_noise_or_fallback,
        },
        negative, process_external_raw_bytes_to_rgb,
    },
    presets::{resolve_active_lut, with_scoped_custom_lut},
    recipe::FilmRecipe,
};

enum BatchInputPayload {
    RawFileBytes(Vec<u8>),
    DecodedLinearRawOrXTrans(Box<negative::DecodedLinearRawDng>),
    SceneLinearRec2020(Vec<[f32; RGB_CHANNELS]>),
    RgbBytes(Vec<u8>),
    WideGamutDisplayRec2020(Vec<[f32; RGB_CHANNELS]>),
}

struct DecodedBatchInput {
    payload: BatchInputPayload,
    width: u32,
    height: u32,
    source_exif: PhotoExifMetadata,
    capture_time: Option<crate::capture::exif_xmp::CaptureTimestamp>,
}

fn decode_encoded_batch_payload(
    file_bytes: &[u8],
) -> Result<(BatchInputPayload, u32, u32), crate::capture::error::CaptureError> {
    if let Some(hp) = try_decode_high_precision_raster(file_bytes)? {
        return Ok(match hp {
            DecodedHighPrecisionRaster::SceneLinearRec2020 {
                pixels,
                width,
                height,
            } => (BatchInputPayload::SceneLinearRec2020(pixels), width, height),
            DecodedHighPrecisionRaster::DisplayRec2020 {
                pixels,
                width,
                height,
            } => (
                BatchInputPayload::WideGamutDisplayRec2020(pixels),
                width,
                height,
            ),
        });
    }
    let rgb = decode_upright_rgb_from_encoded_bytes(file_bytes)?;
    Ok((
        BatchInputPayload::RgbBytes(rgb.pixels),
        rgb.width,
        rgb.height,
    ))
}

fn validate_raw_batch_dimensions(
    raw_width: usize,
    raw_height: usize,
) -> Result<(u32, u32), (BatchErrorKind, String)> {
    let width = u32::try_from(raw_width).map_err(|e| {
        (
            BatchErrorKind::InvalidDimensions,
            format!("Width overflow: {e}"),
        )
    })?;
    let height = u32::try_from(raw_height).map_err(|e| {
        (
            BatchErrorKind::InvalidDimensions,
            format!("Height overflow: {e}"),
        )
    })?;
    if width == 0 || height == 0 {
        return Err((
            BatchErrorKind::InvalidDimensions,
            format!("Invalid RAW dimensions {width}×{height}"),
        ));
    }
    Ok((width, height))
}

fn reject_batch_raw_overrides_on_non_raw(
    path: &Path,
    options: BatchOptions<'_>,
) -> Result<(), (BatchErrorKind, String)> {
    if options.raw_options.demosaic_method.is_some() || options.hlrecon_override.is_some() {
        return Err((
            BatchErrorKind::Decode,
            format!(
                "RAW-only flags (--demosaic / --hilite-*) cannot be used on non-RAW input '{}'",
                path.display()
            ),
        ));
    }
    Ok(())
}

fn decode_batch_file(
    path: &Path,
    recipe: &FilmRecipe,
    options: BatchOptions<'_>,
) -> Result<DecodedBatchInput, (BatchErrorKind, String)> {
    let file_bytes =
        fs::read(path).map_err(|e| (BatchErrorKind::Io, format!("Read error: {e}")))?;
    let source_exif = extract_source_photo_exif(&file_bytes, recipe);
    let capture_time = extract_capture_timestamp_from_photo(&file_bytes);
    if let Some(hdr) = crate::cli::hdr_io::try_decode_hdr_float_input(&file_bytes)
        .map_err(|err| (BatchErrorKind::Decode, err))?
    {
        reject_batch_raw_overrides_on_non_raw(path, options)?;
        return Ok(DecodedBatchInput {
            payload: BatchInputPayload::SceneLinearRec2020(hdr.linear_rec2020),
            width: hdr.width,
            height: hdr.height,
            source_exif,
            capture_time,
        });
    }
    if file_bytes.starts_with(&JPEG_SOI_MARKER)
        || file_bytes.starts_with(&PNG_MAGIC)
        || is_webp(&file_bytes)
        || crate::pipeline::jxl::is_jxl(&file_bytes)
    {
        reject_batch_raw_overrides_on_non_raw(path, options)?;
        let (payload, width, height) = decode_encoded_batch_payload(&file_bytes)
            .map_err(|e| (BatchErrorKind::Decode, format!("Decode error: {e}")))?;
        return Ok(DecodedBatchInput {
            payload,
            width,
            height,
            source_exif,
            capture_time,
        });
    }

    let decode_recipe: std::borrow::Cow<'_, FilmRecipe> = match options.hlrecon_override {
        Some(hl) => std::borrow::Cow::Owned(FilmRecipe {
            highlight_reconstruct: crate::recipe::HighlightReconstructConfig::from_raw_develop(hl),
            ..recipe.clone()
        }),
        None => std::borrow::Cow::Borrowed(recipe),
    };
    if let Some(lr_res) = try_decode_linear_raw_or_xtrans_dng_with_options(
        &file_bytes,
        &decode_recipe,
        options.raw_options,
    ) {
        let lr = lr_res.map_err(|err| {
            (
                BatchErrorKind::Decode,
                format!("LinearRaw/X-Trans decode failed: {err}"),
            )
        })?;
        if lr.size.width == 0 || lr.size.height == 0 {
            return Err((
                BatchErrorKind::InvalidDimensions,
                format!(
                    "Invalid LinearRaw/X-Trans dimensions {}×{}",
                    lr.size.width, lr.size.height
                ),
            ));
        }
        let (width, height) = (lr.size.width, lr.size.height);
        return Ok(DecodedBatchInput {
            payload: BatchInputPayload::DecodedLinearRawOrXTrans(Box::new(lr)),
            width,
            height,
            source_exif,
            capture_time,
        });
    }

    match negative::decode_raw_image(&file_bytes) {
        Ok(raw_img) => {
            let (width, height) = validate_raw_batch_dimensions(raw_img.width, raw_img.height)?;
            Ok(DecodedBatchInput {
                payload: BatchInputPayload::RawFileBytes(file_bytes),
                width,
                height,
                source_exif,
                capture_time,
            })
        }
        Err(err) => {
            if let Ok((payload, width, height)) = decode_encoded_batch_payload(&file_bytes) {
                reject_batch_raw_overrides_on_non_raw(path, options)?;
                return Ok(DecodedBatchInput {
                    payload,
                    width,
                    height,
                    source_exif,
                    capture_time,
                });
            }
            reject_batch_raw_overrides_on_non_raw(path, options)?;
            Err((BatchErrorKind::Decode, format!("RAW decode failed: {err}")))
        }
    }
}

#[derive(Clone, Copy)]
enum BatchFormat16 {
    Png,
    Tiff,
    Jxl,
}

fn encode_batch_delivery_format(
    buf: &RgbBuffer,
    delivery: PhotoDeliveryFormat,
    label: &str,
    quality: u8,
    embed: &PhotoEmbedMetadata<'_>,
    gain_map: Option<&FilmicIsoGainMap>,
) -> Result<Vec<u8>, (BatchErrorKind, String)> {
    encode_finished_photo_with_gain_map(buf, delivery, quality, embed, gain_map).map_err(|err| {
        (
            BatchErrorKind::EncodeJpeg,
            format!("{label} encoding failed: {err}"),
        )
    })
}

fn encode_batch_png8(
    buf: &RgbBuffer,
    embed: &PhotoEmbedMetadata<'_>,
) -> Result<Vec<u8>, (BatchErrorKind, String)> {
    let target_space = embed.recipe.color_space;
    let codec_space = match target_space {
        OutputColorSpace::Srgb => img_codecs::OutputColorSpace::Srgb,
        OutputColorSpace::DisplayP3 => img_codecs::OutputColorSpace::DisplayP3,
    };
    let blobs = embed.to_blobs().map_err(|err| {
        (
            BatchErrorKind::EncodeJpeg,
            format!("EXIF/XMP failed: {err}"),
        )
    })?;
    let img = img_codecs::Rgb8Image {
        pixels: &buf.pixels,
        width: buf.width,
        height: buf.height,
    };
    let meta = img_codecs::PhotoMetadataPayloads {
        exif_tiff: Some(&blobs.exif_tiff),
        xmp_packet: Some(blobs.xmp_packet.as_bytes()),
        icc_profile: Some(target_space.icc_profile_bytes()),
    };
    img_codecs::encode_rgb8_png(img, codec_space, &meta).map_err(|err| {
        (
            BatchErrorKind::EncodeJpeg,
            format!("PNG encoding failed: {err}"),
        )
    })
}

const fn batch_format_16(output_format: BatchOutputFormat) -> Option<BatchFormat16> {
    match output_format {
        BatchOutputFormat::Png16 => Some(BatchFormat16::Png),
        BatchOutputFormat::Tiff16 => Some(BatchFormat16::Tiff),
        BatchOutputFormat::Jxl16 => Some(BatchFormat16::Jxl),
        BatchOutputFormat::Jpeg
        | BatchOutputFormat::Webp
        | BatchOutputFormat::Jxl
        | BatchOutputFormat::Png => None,
    }
}

struct GradedPlaneF32 {
    width: u32,
    height: u32,
    pixels: Vec<[f32; RGB_CHANNELS]>,
    scene_rec2020: Option<Vec<[f32; RGB_CHANNELS]>>,
}

fn render_linear_raw_plane_f32(
    lr: negative::DecodedLinearRawDng,
    export_recipe: &FilmRecipe,
    stock_id: Option<crate::presets::FilmStockId>,
    keep_scene_copy: bool,
) -> Result<GradedPlaneF32, (BatchErrorKind, String)> {
    let size = lr.size;
    let orient = lr.embedded_orientation;
    let pre_ca_applied = lr.pre_ca_applied;
    let ev_gain = lr.calibration.baseline_exposure_gain;
    let dng_noise = lr.dng_noise.map(|nm| nm.with_linear_gain(ev_gain));
    let plane = lr.into_plane_rec2020_for_recipe(export_recipe);
    let (oriented_plane, oriented_size) = if orient == TiffOrientation::TopLeft {
        (plane, size)
    } else {
        orient_region(&plane, 1, size, PixelRect::full(size), orient).map_err(|err| {
            (
                BatchErrorKind::RenderGpu,
                format!("LinearRaw orientation failed: {err}"),
            )
        })?
    };
    let scene_rec2020 = keep_scene_copy.then(|| oriented_plane.clone());
    let effective = if pre_ca_applied {
        FilmRecipe {
            chromatic_aberration_amount: 0.0,
            ..export_recipe.clone()
        }
    } else {
        export_recipe.clone()
    };
    let pixels = cpu_grade_scene_rec2020_plane_to_rgb_f32(
        oriented_plane,
        oriented_size.width,
        oriented_size.height,
        &effective,
        stock_id,
        dng_noise,
    );
    Ok(GradedPlaneF32 {
        width: oriented_size.width,
        height: oriented_size.height,
        pixels,
        scene_rec2020,
    })
}

fn render_batch_raw_bytes_to_f32(
    raw_bytes: &[u8],
    export_recipe: &FilmRecipe,
    stock_id: Option<crate::presets::FilmStockId>,
    need_gm: bool,
    raw_options: RawDevelopOptions,
) -> Result<GradedPlaneF32, (BatchErrorKind, String)> {
    let decoded =
        decode_raw_preview_plane_with_options(raw_bytes, export_recipe, u32::MAX, raw_options)
            .map_err(|err| {
                (
                    BatchErrorKind::RenderGpu,
                    format!("RAW 16-bit decode failed: {err}"),
                )
            })?;
    let effective = if decoded.pre_ca_applied {
        FilmRecipe {
            chromatic_aberration_amount: 0.0,
            ..export_recipe.clone()
        }
    } else {
        export_recipe.clone()
    };
    let (pixels, scene_rec2020) = match decoded.domain {
        RawPreviewPlaneDomain::SceneLinearRec2020 => {
            let sc = need_gm.then(|| decoded.plane.clone());
            let graded = cpu_grade_scene_rec2020_plane_to_rgb_f32(
                decoded.plane,
                decoded.size.width,
                decoded.size.height,
                &effective,
                stock_id,
                decoded.dng_noise,
            );
            (graded, sc)
        }
        RawPreviewPlaneDomain::DisplaySrgb => (
            cpu_grade_float_plane_to_rgb_f32(
                decoded.plane,
                decoded.size.width,
                decoded.size.height,
                &effective,
                stock_id,
                decoded.dng_noise,
            ),
            None,
        ),
    };
    Ok(GradedPlaneF32 {
        width: decoded.size.width,
        height: decoded.size.height,
        pixels,
        scene_rec2020,
    })
}

fn render_batch_item_rgb16(
    payload: BatchInputPayload,
    (width, height): (u32, u32),
    item_recipe: &FilmRecipe,
    stock_id: Option<crate::presets::FilmStockId>,
    want_gain_map: bool,
    raw_options: RawDevelopOptions,
) -> Result<(Rgb16Buffer, Option<FilmicIsoGainMap>), (BatchErrorKind, String)> {
    let need_gm = want_gain_map
        && crate::color_science::filmic_hdr::sanitize_filmic_hdr_headroom(item_recipe.hdr_headroom)
            >= crate::color_science::filmic_hdr::FILMIC_HDR_HEADROOM_EPSILON;
    let export_recipe = FilmRecipe {
        hdr_headroom: 0.0,
        ..item_recipe.without_range_isolation_preview()
    };
    let (out_w, out_h, plane_f32, scene_copy) = match payload {
        BatchInputPayload::DecodedLinearRawOrXTrans(lr) => {
            let graded = render_linear_raw_plane_f32(*lr, &export_recipe, stock_id, need_gm)?;
            (
                graded.width,
                graded.height,
                graded.pixels,
                graded.scene_rec2020,
            )
        }
        BatchInputPayload::RawFileBytes(raw_bytes) => {
            let graded = render_batch_raw_bytes_to_f32(
                &raw_bytes,
                &export_recipe,
                stock_id,
                need_gm,
                raw_options,
            )?;
            (
                graded.width,
                graded.height,
                graded.pixels,
                graded.scene_rec2020,
            )
        }
        BatchInputPayload::SceneLinearRec2020(plane) => {
            let sc = need_gm.then(|| plane.clone());
            let raw_recipe = export_recipe.for_raw_input();
            let graded = cpu_grade_scene_rec2020_plane_to_rgb_f32(
                plane,
                width,
                height,
                &raw_recipe,
                stock_id,
                None,
            );
            (width, height, graded, sc)
        }
        BatchInputPayload::WideGamutDisplayRec2020(plane) => (
            width,
            height,
            cpu_grade_display_rec2020_plane_to_rgb_f32(
                plane,
                width,
                height,
                &export_recipe,
                stock_id,
                None,
            ),
            None,
        ),
        BatchInputPayload::RgbBytes(rgb_bytes) => {
            let rgb_recipe = export_recipe.for_rgb_input();
            (
                width,
                height,
                cpu_grade_rgb_to_rgb_f32(&rgb_bytes, width, height, &rgb_recipe, stock_id),
                None,
            )
        }
    };
    let gain_map = if need_gm {
        crate::cli::hdr_io::synthesize_gain_map_for_f32_sdr_base(
            scene_copy.as_deref(),
            &plane_f32,
            (out_w, out_h),
            item_recipe,
        )
    } else {
        None
    };
    let rgb16 = Rgb16Buffer::from_rgb_f32_plane(out_w, out_h, &plane_f32)
        .map_err(|err| (BatchErrorKind::RenderGpu, err.to_string()))?;
    Ok((rgb16, gain_map))
}

fn encode_batch_16bit_output(
    buf: &Rgb16Buffer,
    gain_map: Option<&FilmicIsoGainMap>,
    embed: &PhotoEmbedMetadata<'_>,
    quality: u8,
    format: BatchFormat16,
) -> Result<Vec<u8>, (BatchErrorKind, String)> {
    let target_space = embed.recipe.color_space;
    let codec_space = match target_space {
        OutputColorSpace::Srgb => img_codecs::OutputColorSpace::Srgb,
        OutputColorSpace::DisplayP3 => img_codecs::OutputColorSpace::DisplayP3,
    };
    let blobs = embed.to_blobs().map_err(|err| {
        (
            BatchErrorKind::EncodeJpeg,
            format!("EXIF/XMP failed: {err}"),
        )
    })?;
    let icc = target_space.icc_profile_bytes();
    let img16 = img_codecs::Rgb16Image {
        samples: &buf.samples,
        width: buf.width,
        height: buf.height,
    };
    let meta = img_codecs::PhotoMetadataPayloads {
        exif_tiff: Some(&blobs.exif_tiff),
        xmp_packet: Some(blobs.xmp_packet.as_bytes()),
        icc_profile: Some(icc),
    };
    match format {
        BatchFormat16::Png => {
            img_codecs::encode_rgb16_png(img16, codec_space, &meta).map_err(|err| {
                (
                    BatchErrorKind::EncodeJpeg,
                    format!("16-bit PNG failed: {err}"),
                )
            })
        }
        BatchFormat16::Tiff => {
            img_codecs::encode_rgb16_tiff(img16, codec_space, &meta).map_err(|err| {
                (
                    BatchErrorKind::EncodeJpeg,
                    format!("16-bit TIFF failed: {err}"),
                )
            })
        }
        BatchFormat16::Jxl => img_codecs::encode_rgb16_jxl_slice(
            &buf.samples,
            buf.width,
            buf.height,
            quality,
            codec_space,
            img_codecs::JxlMetadata {
                icc_profile: Some(icc),
                exif_tiff: Some(&blobs.exif_tiff),
                xmp: Some(blobs.xmp_packet.as_bytes()),
                gain_map,
            },
        )
        .map_err(|err| {
            (
                BatchErrorKind::EncodeJpeg,
                format!("16-bit JXL failed: {err}"),
            )
        }),
    }
}

fn encode_batch_output(
    buf: &RgbBuffer,
    gain_map: Option<&FilmicIsoGainMap>,
    embed: &PhotoEmbedMetadata<'_>,
    quality: u8,
    output_format: BatchOutputFormat,
) -> Result<(Vec<u8>, u32, u32), (BatchErrorKind, String)> {
    let encoded = match output_format {
        BatchOutputFormat::Jpeg => encode_batch_delivery_format(
            buf,
            PhotoDeliveryFormat::Jpeg,
            "JPEG",
            quality,
            embed,
            gain_map,
        )?,
        BatchOutputFormat::Webp => encode_batch_delivery_format(
            buf,
            PhotoDeliveryFormat::Webp,
            "WebP",
            quality,
            embed,
            gain_map,
        )?,
        BatchOutputFormat::Jxl => encode_batch_delivery_format(
            buf,
            PhotoDeliveryFormat::Jxl,
            "JXL",
            quality,
            embed,
            gain_map,
        )?,
        BatchOutputFormat::Png => encode_batch_png8(buf, embed)?,
        BatchOutputFormat::Png16 | BatchOutputFormat::Tiff16 | BatchOutputFormat::Jxl16 => {
            return Err((
                BatchErrorKind::EncodeJpeg,
                "16-bit batch output must use render_batch_item_rgb16".to_string(),
            ));
        }
    };
    Ok((encoded, buf.width, buf.height))
}

fn resolve_batch_item_recipe(
    recipe: &FilmRecipe,
    payload: &BatchInputPayload,
    glass_filter: Option<SpectralGlassFilter>,
) -> FilmRecipe {
    let Some(flt) = glass_filter else {
        return recipe.clone();
    };
    if flt == SpectralGlassFilter::DidymiumSodiumNotch {
        let mut out = recipe.clone();
        out.spectral_glass_filter = flt;
        return out;
    }
    match payload {
        BatchInputPayload::DecodedLinearRawOrXTrans(_)
        | BatchInputPayload::RawFileBytes(_)
        | BatchInputPayload::SceneLinearRec2020(_) => {
            let mut out = recipe.for_raw_input();
            out.spectral_glass_filter = SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut out);
            out
        }
        BatchInputPayload::WideGamutDisplayRec2020(_) => {
            let mut out = recipe.for_raw_input();
            out.spectral_glass_filter = SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut out);
            out.for_rgb_input()
        }
        BatchInputPayload::RgbBytes(_) => {
            let mut out = recipe.for_rgb_input();
            out.spectral_glass_filter = SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut out);
            out
        }
    }
}

fn render_batch_item_rgb8(
    payload: BatchInputPayload,
    (width, height): (u32, u32),
    item_recipe: &FilmRecipe,
    stock_id: Option<crate::presets::FilmStockId>,
    raw_options: RawDevelopOptions,
) -> Result<(RgbBuffer, Option<FilmicIsoGainMap>), (BatchErrorKind, String)> {
    match payload {
        BatchInputPayload::DecodedLinearRawOrXTrans(lr) => {
            let geom = OutputGeometry::OrientedStored(lr.embedded_orientation);
            let dev = develop_linear_raw_decoded(*lr, item_recipe, stock_id, None, geom).map_err(
                |err| {
                    (
                        BatchErrorKind::RenderGpu,
                        format!("LinearRaw/X-Trans development failed: {err}"),
                    )
                },
            )?;
            Ok((dev.graded, dev.scene_gain_map))
        }
        BatchInputPayload::RawFileBytes(raw_bytes) => {
            let dev = develop_raw_or_fallback_with_options(
                &raw_bytes,
                item_recipe,
                stock_id,
                OutputGeometry::Stored,
                raw_options,
            )
            .map_err(|err| {
                (
                    BatchErrorKind::RenderGpu,
                    format!("RAW development failed: {err}"),
                )
            })?;
            Ok((dev.graded, dev.scene_gain_map))
        }
        BatchInputPayload::SceneLinearRec2020(plane) => {
            let raw_recipe = item_recipe.for_raw_input();
            let lut = resolve_active_lut(stock_id).map(|l| l.floats);
            let (pixels, _) = grade_scene_rec2020_plane_owned_with_noise_or_fallback(
                plane,
                width,
                height,
                &raw_recipe,
                lut.as_deref().map(Vec::as_slice),
                stock_id,
                None,
            );
            Ok((
                RgbBuffer {
                    width,
                    height,
                    pixels,
                },
                None,
            ))
        }
        BatchInputPayload::WideGamutDisplayRec2020(plane) => {
            let lut = resolve_active_lut(stock_id).map(|l| l.floats);
            let (pixels, _) = grade_display_rec2020_plane_owned_with_noise_or_fallback(
                plane,
                width,
                height,
                item_recipe,
                lut.as_deref().map(Vec::as_slice),
                stock_id,
                None,
            );
            Ok((
                RgbBuffer {
                    width,
                    height,
                    pixels,
                },
                None,
            ))
        }
        BatchInputPayload::RgbBytes(rgb_bytes) => {
            let rgb_recipe = item_recipe.for_rgb_input();
            let buf = process_external_raw_bytes_to_rgb(&rgb_bytes, &rgb_recipe, width, height)
                .map_err(|err| {
                    (
                        BatchErrorKind::RenderGpu,
                        format!("GPU processing failed: {err}"),
                    )
                })?;
            Ok((buf, None))
        }
    }
}

fn execute_item_render(
    decoded: DecodedBatchInput,
    recipe: &FilmRecipe,
    quality: u8,
    options: BatchOptions<'_>,
) -> Result<(Vec<u8>, u32, u32), (BatchErrorKind, String)> {
    let DecodedBatchInput {
        payload,
        width,
        height,
        source_exif,
        capture_time,
    } = decoded;
    let base_item_recipe = resolve_batch_item_recipe(recipe, &payload, options.glass_filter);
    let mist_recipe = match options.optical_mist {
        Some((mist_profile, mist_strength)) => {
            base_item_recipe.with_optical_mist(mist_profile, mist_strength)
        }
        None => base_item_recipe,
    };
    let item_recipe = match options.hlrecon_override {
        Some(hl) => FilmRecipe {
            highlight_reconstruct: crate::recipe::HighlightReconstructConfig::from_raw_develop(hl),
            ..mist_recipe
        },
        None => mist_recipe,
    };
    let stock_id = item_recipe.film_stock;
    let embed = PhotoEmbedMetadata {
        exif: &source_exif,
        capture_time,
        recipe: &item_recipe,
        stock_id,
        user_caption: None,
    };
    let (encoded, out_w, out_h) = if let Some(fmt16) = batch_format_16(options.output_format) {
        let want_gm = matches!(fmt16, BatchFormat16::Jxl);
        let (rgb16, scene_gm) = render_batch_item_rgb16(
            payload,
            (width, height),
            &item_recipe,
            stock_id,
            want_gm,
            options.raw_options,
        )?;
        let bytes = encode_batch_16bit_output(&rgb16, scene_gm.as_ref(), &embed, quality, fmt16)?;
        (bytes, rgb16.width, rgb16.height)
    } else {
        let (graded, scene_gm) = render_batch_item_rgb8(
            payload,
            (width, height),
            &item_recipe,
            stock_id,
            options.raw_options,
        )?;
        encode_batch_output(
            &graded,
            scene_gm.as_ref(),
            &embed,
            quality,
            options.output_format,
        )?
    };
    if options.strip_metadata {
        let scrubbed = img_meta::scrub_media_metadata_for_share(&encoded).map_err(|err| {
            (
                BatchErrorKind::EncodeJpeg,
                format!("Metadata scrubbing failed: {err}"),
            )
        })?;
        return Ok((scrubbed, out_w, out_h));
    }
    Ok((encoded, out_w, out_h))
}

fn process_single_item_unwound(
    input_path: &Path,
    config: &BatchConfig,
    output_path: &Path,
    options: BatchOptions<'_>,
    stopwatch: &Stopwatch,
) -> Result<BatchItemReport, BatchItemFailure> {
    let map_failure = |(kind, err)| {
        BatchItemFailure::new(input_path.to_path_buf(), kind, err, stopwatch.elapsed_ms())
    };
    let decoded = decode_batch_file(input_path, &config.recipe, options).map_err(map_failure)?;
    let (encoded_bytes, width, height) = with_scoped_custom_lut(options.custom_lut, || {
        execute_item_render(decoded, &config.recipe, config.quality, options)
    })
    .map_err(map_failure)?;

    if let Some(parent) = output_path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
        && let Err(err) = fs::create_dir_all(parent)
    {
        return Err(map_failure((
            BatchErrorKind::Io,
            format!(
                "Failed to create output parent dir '{}': {err}",
                parent.display()
            ),
        )));
    }

    if let Err(err) = fs::write(output_path, &encoded_bytes) {
        return Err(map_failure((
            BatchErrorKind::WriteOutput,
            format!(
                "Failed to write output file '{}': {err}",
                output_path.display()
            ),
        )));
    }

    let elapsed_ms = stopwatch.elapsed_ms();
    let mp = (f64::from(width) * f64::from(height)) / MEGAPIXEL_DIVISOR;
    let seconds = (f64::from(elapsed_ms)) / MILLIS_PER_SECOND_F64;
    let throughput = if seconds > 0.0 { mp / seconds } else { 0.0 };

    Ok(BatchItemReport::Success(ItemSuccess {
        input_path: input_path.to_path_buf(),
        output_path: output_path.to_path_buf(),
        width,
        height,
        megapixels: mp,
        bytes_written: encoded_bytes.len(),
        elapsed_ms,
        throughput_mp_s: throughput,
    }))
}

#[must_use]
pub(super) fn extract_panic_message(payload: &(dyn std::any::Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "Unspecified panic payload".to_string()
    }
}

pub(super) fn process_single_item(
    input_path: &Path,
    output_path: &Path,
    config: &BatchConfig,
    options: BatchOptions<'_>,
) -> Result<BatchItemReport, BatchItemFailure> {
    let stopwatch = Stopwatch::start();

    let unwind_res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        if output_path.exists() && !config.overwrite {
            return Ok(BatchItemReport::Skipped {
                input_path: input_path.to_path_buf(),
                output_path: output_path.to_path_buf(),
            });
        }

        process_single_item_unwound(input_path, config, output_path, options, &stopwatch)
    }));

    match unwind_res {
        Ok(res) => res,
        Err(payload) => {
            let panic_msg = extract_panic_message(&*payload);
            Err(BatchItemFailure::new(
                input_path.to_path_buf(),
                BatchErrorKind::Panic,
                format!("Caught unexpected panic during image processing: {panic_msg}"),
                stopwatch.elapsed_ms(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        capture::transform::{PixelSize, TiffOrientation},
        color_science::right_mul_color_matrix_4x4_by_mat3,
        pipeline::dng_opcode::{DngCalibrationInput, solve_dng_color_calibration},
        recipe::RecipeInputDomain,
    };

    const TEST_LR_SIDE: u32 = 2;

    fn sample_decoded_linear_raw() -> negative::DecodedLinearRawDng {
        negative::DecodedLinearRawDng {
            plane_rec2020: Vec::new(),
            size: PixelSize {
                width: TEST_LR_SIDE,
                height: TEST_LR_SIDE,
            },
            embedded_orientation: TiffOrientation::TopLeft,
            dng_noise: None,
            calibration: Box::new(solve_dng_color_calibration(&DngCalibrationInput::default())),
            vst_denoise_applied: false,
            deconv_applied: false,
            pre_ca_applied: false,
        }
    }

    #[test]
    fn resolve_batch_item_recipe_clears_stale_sodium_notch_across_all_payload_arms() {
        let base = FilmRecipe::default();
        let sodium = FilmRecipe {
            spectral_glass_filter: SpectralGlassFilter::DidymiumSodiumNotch,
            ..base.clone()
        };
        let expected_2020 = right_mul_color_matrix_4x4_by_mat3(
            base.color_matrix_array(),
            SpectralGlassFilter::Wratten8Yellow.spectral_filter_matrix_rec2020(),
        )
        .to_vec();
        let expected_709 = right_mul_color_matrix_4x4_by_mat3(
            base.color_matrix_array(),
            SpectralGlassFilter::Wratten8Yellow.spectral_filter_matrix_rec709(),
        )
        .to_vec();
        assert_ne!(expected_2020, expected_709);

        let payloads: [(BatchInputPayload, RecipeInputDomain, &[f32]); 5] = [
            (
                BatchInputPayload::RawFileBytes(Vec::new()),
                RecipeInputDomain::Raw,
                &expected_2020,
            ),
            (
                BatchInputPayload::DecodedLinearRawOrXTrans(Box::new(sample_decoded_linear_raw())),
                RecipeInputDomain::Raw,
                &expected_2020,
            ),
            (
                BatchInputPayload::SceneLinearRec2020(Vec::new()),
                RecipeInputDomain::Raw,
                &expected_2020,
            ),
            (
                BatchInputPayload::WideGamutDisplayRec2020(Vec::new()),
                RecipeInputDomain::Rgb,
                &expected_2020,
            ),
            (
                BatchInputPayload::RgbBytes(Vec::new()),
                RecipeInputDomain::Rgb,
                &expected_709,
            ),
        ];

        for (payload, expected_domain, expected_yellow_matrix) in &payloads {
            let kept = resolve_batch_item_recipe(&sodium, payload, None);
            assert_eq!(
                kept.spectral_glass_filter,
                SpectralGlassFilter::DidymiumSodiumNotch
            );
            assert_eq!(kept.color_matrix, base.color_matrix);

            let cleared_none =
                resolve_batch_item_recipe(&sodium, payload, Some(SpectralGlassFilter::None));
            assert_eq!(
                cleared_none.spectral_glass_filter,
                SpectralGlassFilter::None
            );
            assert_eq!(cleared_none.is_raw, *expected_domain);
            assert_eq!(cleared_none.color_matrix, base.color_matrix);

            let cleared_yellow = resolve_batch_item_recipe(
                &sodium,
                payload,
                Some(SpectralGlassFilter::Wratten8Yellow),
            );
            assert_eq!(
                cleared_yellow.spectral_glass_filter,
                SpectralGlassFilter::None
            );
            assert_eq!(cleared_yellow.is_raw, *expected_domain);
            assert_eq!(cleared_yellow.color_matrix, *expected_yellow_matrix);

            let kept_sodium = resolve_batch_item_recipe(
                &sodium,
                payload,
                Some(SpectralGlassFilter::DidymiumSodiumNotch),
            );
            assert_eq!(
                kept_sodium.spectral_glass_filter,
                SpectralGlassFilter::DidymiumSodiumNotch
            );
            assert_eq!(kept_sodium.color_matrix, base.color_matrix);
        }
    }
}
