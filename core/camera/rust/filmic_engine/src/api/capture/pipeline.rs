//! Non-FFI internal single-capture loading, scene-linear RAW (`decode_dng_mosaic` & `cpp == 3`
//! `LinearRaw`) and wide-gamut `Display P3` encoded development, and archival delivery helpers.
//!
//! NOTE: Never declare `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8 exports every
//! `const` in `src/api/**` as a broken getter); import constants from domain modules instead.

use std::path::Path;

use image::ImageFormat;

use super::{
    CaptureTier, DeliveredCaptureFile, DevelopedCaptureFile,
    exif_preserve::{
        extract_source_exif_for_recipe, merged_dng_acquisition_and_camera,
        resolve_developed_capture_exif,
    },
    plan_capture_framing,
};
use crate::{
    api::{
        RawMetadataInfo, StagedDngStamp, finalize_staged_dng_file,
        manifest::build_developed_frame_manifest, raw_metadata_from_image,
        try_inspect_linear_raw_dng_metadata,
    },
    capture::{
        develop::{
            FinishedImages, OutputGeometry, develop_imported_photo_bytes,
            develop_linear_raw_decoded, develop_mosaic, develop_rgb, encode_finished_photo,
            encode_finished_photo_with_gain_map, encode_preview_thumbnail,
            finish_developed_regrading_preview,
        },
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::{CaptureTimestamp, PhotoEmbedMetadata},
        exposure_match::{
            PreviewToneMatch, solve_preview_tone_match, solve_preview_tone_match_linear_raw,
        },
        finishing::{CaptureFinishing, FinishingPlan, JpegQuality},
        gps::GpsCoordinates,
        image_ops::probe_encoded_image_raw_size,
        transform::{PixelSize, TiffOrientation},
    },
    color_science::photo_encoder::PhotoDeliveryFormat,
    constants::{
        DNG_EXIF_HEADER_READ_BYTES, PREVIEW_THUMBNAIL_JPEG_QUALITY, Stopwatch, TIFF_BE_HEADER,
        TIFF_LE_HEADER,
    },
    pipeline::{
        RgbBuffer,
        dng::{CaptureAcquisition, DngExportOptions, export_dng_with_options},
        negative::{
            DecodedLinearRawDng, RawMosaic, extract_dng_tiff_orientation, resolve_dng_noise_model,
        },
    },
    presets::FilmStockId,
    recipe::{FilmRecipe, sanitize_recipe},
    scopes::{DEFAULT_SCOPE_MAX_DIM, compute_frame_scopes_downscaled},
};

/// Encoded image payload carried by [`CaptureSource::Encoded`].
pub(super) enum EncodedCapturePayload {
    /// Original container bytes (`JPEG`, `PNG`, `WebP`, etc.) developed through
    /// [`develop_imported_photo_bytes`] so embedded `Display P3` ICC profiles retain wide-gamut chroma.
    ContainerBytes {
        bytes: Vec<u8>,
        stored_size: PixelSize,
    },
    /// Pre-composited sRGB buffer (from heterogeneous multi-exposure RGB fallback).
    Rgb(RgbBuffer),
}

/// Decoded capture ready for development.
pub(super) enum CaptureSource {
    /// Bayer/Quad-Bayer negative decoded via [`decode_dng_mosaic`] (`SceneLinearRawPayload`).
    Raw {
        mosaic: RawMosaic,
        metadata: Option<RawMetadataInfo>,
        embedded_orientation: TiffOrientation,
        exif_bytes: Option<Vec<u8>>,
    },
    /// 3-channel `LinearRaw` (`cpp == 3`, `PhotometricInterpretation = 34892`, `ProRAW` / `ExpertRAW`) DNG.
    LinearRaw {
        decoded: DecodedLinearRawDng,
        metadata: Option<RawMetadataInfo>,
        raw_header: Vec<u8>,
        exif_bytes: Option<Vec<u8>>,
    },
    /// Hardware JPEG/PNG/WebP (wide-gamut `Display P3`-preserving) or composited RGB buffer.
    Encoded {
        payload: EncodedCapturePayload,
        exif_bytes: Option<Vec<u8>>,
    },
}

/// Validated delivery format, quality, and capture timestamp of a developed photo.
#[derive(Debug, Clone, Copy)]
pub(super) struct DeliverySettings {
    pub(super) format: PhotoDeliveryFormat,
    pub(super) quality: JpegQuality,
    pub(super) capture_timestamp: Option<CaptureTimestamp>,
}

/// Where and how the developed frame is written.
pub(super) struct OutputTarget {
    pub(super) jpeg_path: String,
    pub(super) dng_path: Option<String>,
    pub(super) source_dng_path: Option<String>,
    pub(super) delivery: DeliverySettings,
}

/// DNG and TIFF-based camera RAW files start with a TIFF byte-order header.
pub(super) fn is_tiff_container(bytes: &[u8]) -> bool {
    bytes.starts_with(TIFF_LE_HEADER) || bytes.starts_with(TIFF_BE_HEADER)
}

/// Snapshots the leading EXIF/IFD header prefix (`<= DNG_EXIF_HEADER_READ_BYTES` for TIFF/DNG or
/// full header for JPEGs/WebPs) without retaining multi-megabyte raw pixel strips in memory.
pub(super) fn extract_exif_prefix_bytes(bytes: &[u8]) -> Vec<u8> {
    let max_prefix = usize::try_from(DNG_EXIF_HEADER_READ_BYTES).unwrap_or(bytes.len());
    if is_tiff_container(bytes) && bytes.len() > max_prefix {
        bytes[..max_prefix].to_vec()
    } else {
        bytes.to_vec()
    }
}

/// Decodes a Bayer/Quad-Bayer DNG or camera RAW alongside its sensor [`RawMetadataInfo`] in a
/// single `rawloader` / strip-inflate pass (preserving fractional 4-phase `BlackLevel[4]`,
/// `ActiveArea` crop, separated `OpcodeList1/2/3`, direct `XYZ -> Rec.2020` calibration, and
/// `NoiseProfile`).
pub(super) fn decode_mosaic_and_metadata(
    bytes: &[u8],
) -> Result<(RawMosaic, Option<RawMetadataInfo>), CaptureError> {
    decode_mosaic_and_metadata_with_options(bytes, true, None)
}

pub(super) fn decode_mosaic_and_metadata_with_options(
    bytes: &[u8],
    populate_u16_samples: bool,
    recipe: Option<&FilmRecipe>,
) -> Result<(RawMosaic, Option<RawMetadataInfo>), CaptureError> {
    crate::pipeline::negative::decode_dng_mosaic_with_inspector_options(
        bytes,
        populate_u16_samples,
        recipe,
        |raw_img| match raw_metadata_from_image(raw_img) {
            Ok(meta) => Some(meta),
            Err(err) => {
                log::debug!("raw_metadata_from_image skipped during decode_dng_mosaic: {err}");
                None
            }
        },
    )
}

fn io_error(path: &str, action: &str, err: &dyn std::fmt::Display) -> CaptureError {
    CaptureError::new(
        CaptureErrorKind::Io,
        format!("{action} '{path}' failed: {err}"),
    )
}

pub(super) fn read_file(path: &str) -> Result<Vec<u8>, CaptureError> {
    std::fs::read(Path::new(path)).map_err(|err| io_error(path, "reading", &err))
}

/// Loads a capture container (`DNG` Bayer/Quad-Bayer, `cpp == 3` `LinearRaw` `ProRAW`/`ExpertRAW` DNG,
/// camera RAW, or wide-gamut `Display P3` / `sRGB` encoded image) without losing scene-linear
/// headroom or clamping wide-gamut colors.
pub(super) fn load_capture(bytes: &[u8]) -> Result<CaptureSource, CaptureError> {
    load_capture_with_options(bytes, true, None)
}

pub(super) fn load_capture_with_options(
    bytes: &[u8],
    populate_u16_samples: bool,
    recipe: Option<&FilmRecipe>,
) -> Result<CaptureSource, CaptureError> {
    match image::guess_format(bytes) {
        Ok(format) if format != ImageFormat::Tiff => {
            let stored_size = probe_encoded_image_raw_size(bytes)?;
            Ok(CaptureSource::Encoded {
                payload: EncodedCapturePayload::ContainerBytes {
                    bytes: bytes.to_vec(),
                    stored_size,
                },
                exif_bytes: Some(extract_exif_prefix_bytes(bytes)),
            })
        }
        _ => {
            let default_recipe = FilmRecipe::default();
            let effective_recipe = recipe.unwrap_or(&default_recipe);
            if let Some(lr_res) = crate::capture::develop::try_decode_linear_raw_or_xtrans_dng(
                bytes,
                effective_recipe,
            ) {
                let decoded = lr_res?;
                let metadata = match crate::api::raw_metadata::inspect_raw_dng_slice(bytes) {
                    Ok(info) => Some(info),
                    Err(_) => try_inspect_linear_raw_dng_metadata(bytes, Some(decoded.size)),
                };
                let prefix = extract_exif_prefix_bytes(bytes);
                return Ok(CaptureSource::LinearRaw {
                    decoded,
                    metadata,
                    raw_header: prefix.clone(),
                    exif_bytes: Some(prefix),
                });
            }
            let embedded_orientation = extract_dng_tiff_orientation(bytes);
            let exif_bytes = Some(extract_exif_prefix_bytes(bytes));
            match decode_mosaic_and_metadata_with_options(bytes, populate_u16_samples, recipe) {
                Ok((mosaic, metadata)) => Ok(CaptureSource::Raw {
                    mosaic,
                    metadata,
                    embedded_orientation,
                    exif_bytes,
                }),
                Err(raw_err) => {
                    if matches!(image::guess_format(bytes), Ok(ImageFormat::Tiff))
                        && let Ok(stored_size) = probe_encoded_image_raw_size(bytes)
                    {
                        return Ok(CaptureSource::Encoded {
                            payload: EncodedCapturePayload::ContainerBytes {
                                bytes: bytes.to_vec(),
                                stored_size,
                            },
                            exif_bytes,
                        });
                    }
                    Err(raw_err)
                }
            }
        }
    }
}

/// Metadata of a merged negative written by [`write_negative_dng`].
struct NegativeDngMetadata<'a> {
    recipe: &'a FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<&'a GpsCoordinates>,
    capture_time: Option<CaptureTimestamp>,
    acquisition: CaptureAcquisition,
    make: Option<String>,
    model: Option<String>,
}

fn write_negative_dng(
    path: &str,
    mosaic: &RawMosaic,
    plan: &FinishingPlan,
    metadata: &NegativeDngMetadata<'_>,
) -> Result<(), CaptureError> {
    let NegativeDngMetadata {
        recipe,
        stock_id,
        gps,
        capture_time,
        acquisition,
        ref make,
        ref model,
    } = *metadata;
    let effective_stock = stock_id.or(recipe.film_stock);
    let xmp =
        crate::capture::exif_xmp::build_recipe_xmp_packet_with_gps(recipe, effective_stock, gps)?;
    let options = DngExportOptions {
        cfa: mosaic.cfa,
        orientation: plan.orientation,
        default_crop: Some(plan.sensor_crop),
        xmp_packet: Some(xmp.into_bytes()),
        gps: gps.copied(),
        capture_time,
        acquisition,
        make: make.clone(),
        model: model.clone(),
        ..DngExportOptions::default()
    }
    .with_mosaic_calibration(mosaic);
    let raw_bytes = mosaic.to_le_bytes();
    crate::pipeline::dng::archival::write_file_atomically_with(Path::new(path), |writer| {
        export_dng_with_options(writer, &raw_bytes, mosaic.size, &options)
    })
}

struct DevelopedCaptureOutcome {
    developed: crate::capture::develop::DevelopedImage,
    plan: FinishingPlan,
    tier: CaptureTier,
    raw_metadata: Option<RawMetadataInfo>,
    exif_bytes: Option<Vec<u8>>,
    exposure_match_ev: f32,
    contrast_match_delta: f32,
}

fn resolve_raw_capture_finishing(
    finishing: CaptureFinishing,
    embedded_orientation: TiffOrientation,
) -> CaptureFinishing {
    if finishing.orientation == TiffOrientation::TopLeft
        && embedded_orientation != TiffOrientation::TopLeft
    {
        CaptureFinishing {
            orientation: embedded_orientation,
            ..finishing
        }
    } else {
        finishing
    }
}

struct RawMosaicCaptureInput {
    mosaic: RawMosaic,
    metadata: Option<RawMetadataInfo>,
    embedded_orientation: TiffOrientation,
    exif_bytes: Option<Vec<u8>>,
}

fn apply_preview_tone_match(recipe: &mut FilmRecipe, tone_match: PreviewToneMatch) -> (f32, f32) {
    let exposure_match_ev = tone_match.exposure_ev;
    let contrast_match_delta = tone_match.contrast_delta;
    let changed_ev = exposure_match_ev.abs() > f32::EPSILON;
    let changed_contrast = contrast_match_delta.abs() > f32::EPSILON;
    if changed_ev || changed_contrast {
        recipe.exposure_compensation += exposure_match_ev;
        recipe.contrast += contrast_match_delta;
        *recipe = sanitize_recipe(recipe.clone());
    }
    (exposure_match_ev, contrast_match_delta)
}

fn develop_raw_mosaic_source(
    input: RawMosaicCaptureInput,
    recipe: &mut FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    target: &OutputTarget,
) -> Result<DevelopedCaptureOutcome, CaptureError> {
    let RawMosaicCaptureInput {
        mut mosaic,
        metadata,
        embedded_orientation,
        exif_bytes,
    } = input;
    if mosaic.dng_noise.is_none() {
        let header = exif_bytes.as_deref().unwrap_or(&[]);
        mosaic.dng_noise = Some(resolve_dng_noise_model(header, recipe.iso));
    }
    let effective_finishing = resolve_raw_capture_finishing(finishing, embedded_orientation);
    let plan = plan_capture_framing(mosaic.size.width, mosaic.size.height, effective_finishing)?;
    let (exposure_match_ev, contrast_match_delta) =
        if let Some(reference) = effective_finishing.preview_exposure_match {
            let mut stage = Stopwatch::start();
            let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
            let tone_match = solve_preview_tone_match(
                &mosaic,
                &recipe.without_framing_matte(),
                stock_id,
                effective_finishing,
                reference,
            )?;
            let deltas = apply_preview_tone_match(recipe, tone_match);
            log_stage("exposure-match", &mut stage);
            deltas
        } else {
            (0.0, 0.0)
        };
    if let Some(path) = target.dng_path.as_deref() {
        let src_exif = exif_bytes
            .as_deref()
            .and_then(|bytes| extract_source_exif_for_recipe(bytes, recipe, metadata.as_ref()));
        let (acquisition, make, model) =
            merged_dng_acquisition_and_camera(src_exif.as_ref(), metadata.as_ref());
        write_negative_dng(
            path,
            &mosaic,
            &plan,
            &NegativeDngMetadata {
                recipe,
                stock_id,
                gps: effective_finishing.gps.as_ref(),
                capture_time: target.delivery.capture_timestamp,
                acquisition,
                make,
                model,
            },
        )?;
    }
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let mut stage = Stopwatch::start();
    let grading_recipe = recipe.without_framing_matte();
    let developed = develop_mosaic(
        &mosaic,
        &grading_recipe,
        stock_id,
        OutputGeometry::Finished(plan),
    )?;
    let reconciled_plan = developed
        .finished_display_crop_size
        .and_then(|crop| {
            crate::capture::develop::linear_raw::reconcile_plan_with_recorded_crop(&plan, crop)
        })
        .unwrap_or(plan);
    log_stage("develop-mosaic", &mut stage);
    Ok(DevelopedCaptureOutcome {
        developed,
        plan: reconciled_plan,
        tier: CaptureTier::Raw,
        raw_metadata: metadata,
        exif_bytes,
        exposure_match_ev,
        contrast_match_delta,
    })
}

struct LinearRawCaptureInput {
    decoded: DecodedLinearRawDng,
    metadata: Option<RawMetadataInfo>,
    raw_header: Vec<u8>,
    exif_bytes: Option<Vec<u8>>,
}

fn develop_linear_raw_source(
    input: LinearRawCaptureInput,
    recipe: &mut FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
) -> Result<DevelopedCaptureOutcome, CaptureError> {
    let LinearRawCaptureInput {
        mut decoded,
        metadata,
        raw_header,
        exif_bytes,
    } = input;
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    decoded.dng_noise = Some(resolve_dng_noise_model(&raw_header, recipe.iso));
    let effective_finishing =
        resolve_raw_capture_finishing(finishing, decoded.embedded_orientation);
    let plan = plan_capture_framing(decoded.size.width, decoded.size.height, effective_finishing)?;
    let (exposure_match_ev, contrast_match_delta) =
        if let Some(reference) = effective_finishing.preview_exposure_match {
            let mut match_stage = Stopwatch::start();
            let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
            let tone_match = solve_preview_tone_match_linear_raw(
                &decoded,
                &recipe.without_framing_matte(),
                stock_id,
                effective_finishing,
                reference,
            )?;
            let deltas = apply_preview_tone_match(recipe, tone_match);
            log_stage("exposure-match-linear-raw", &mut match_stage);
            deltas
        } else {
            (0.0, 0.0)
        };
    let mut stage = Stopwatch::start();
    let grading_recipe = recipe.without_framing_matte();
    let developed = develop_linear_raw_decoded(
        decoded,
        &grading_recipe,
        stock_id,
        Some(effective_finishing),
        OutputGeometry::Stored,
    )?;
    log_stage("develop-linear-raw", &mut stage);
    Ok(DevelopedCaptureOutcome {
        developed,
        plan,
        tier: CaptureTier::Raw,
        raw_metadata: metadata,
        exif_bytes,
        exposure_match_ev,
        contrast_match_delta,
    })
}

fn develop_capture_source(
    source: CaptureSource,
    recipe: &mut FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    target: &OutputTarget,
) -> Result<DevelopedCaptureOutcome, CaptureError> {
    match source {
        CaptureSource::Raw {
            mosaic,
            metadata,
            embedded_orientation,
            exif_bytes,
        } => develop_raw_mosaic_source(
            RawMosaicCaptureInput {
                mosaic,
                metadata,
                embedded_orientation,
                exif_bytes,
            },
            recipe,
            stock_id,
            finishing,
            target,
        ),
        CaptureSource::LinearRaw {
            decoded,
            metadata,
            raw_header,
            exif_bytes,
        } => develop_linear_raw_source(
            LinearRawCaptureInput {
                decoded,
                metadata,
                raw_header,
                exif_bytes,
            },
            recipe,
            stock_id,
            finishing,
        ),
        CaptureSource::Encoded {
            payload,
            exif_bytes,
        } => {
            let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
            let grading_recipe = recipe.without_framing_matte();
            let (developed, plan) = match payload {
                EncodedCapturePayload::ContainerBytes { bytes, stored_size } => {
                    let plan =
                        plan_capture_framing(stored_size.width, stored_size.height, finishing)?;
                    let dev = develop_imported_photo_bytes(
                        &bytes,
                        &grading_recipe,
                        stock_id,
                        OutputGeometry::Finished(plan),
                    )?;
                    (dev, plan)
                }
                EncodedCapturePayload::Rgb(image) => {
                    let plan = plan_capture_framing(image.width, image.height, finishing)?;
                    let dev = develop_rgb(
                        image,
                        &grading_recipe,
                        stock_id,
                        OutputGeometry::Finished(plan),
                    )?;
                    (dev, plan)
                }
            };
            Ok(DevelopedCaptureOutcome {
                developed,
                plan,
                tier: CaptureTier::HardwareJpeg,
                raw_metadata: None,
                exif_bytes,
                exposure_match_ev: 0.0,
                contrast_match_delta: 0.0,
            })
        }
    }
}

fn log_stage(stage: &str, since: &mut Stopwatch) {
    let line = format!("capture stage {stage}: {:.1} ms", since.elapsed_ms_f64());
    log::debug!("{line}");
    crate::perf_trace::write_log(&line);
    *since = Stopwatch::start();
}

fn encode_optional_ungraded_thumbnail(
    ungraded_preview: &RgbBuffer,
) -> Result<Vec<u8>, CaptureError> {
    if ungraded_preview.pixels.is_empty() {
        return Ok(Vec::new());
    }
    encode_preview_thumbnail(
        &ungraded_preview.pixels,
        ungraded_preview.width,
        ungraded_preview.height,
    )
}

fn maybe_archive_staged_source_dng(
    tier: CaptureTier,
    source_dng_path: Option<&str>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<&GpsCoordinates>,
    capture_time: Option<CaptureTimestamp>,
    stage: &mut Stopwatch,
) -> Option<crate::pipeline::dng::ArchivalDngReport> {
    let (CaptureTier::Raw, Some(src_dng)) = (tier, source_dng_path) else {
        return None;
    };
    let report = finalize_staged_dng_file(
        Path::new(src_dng),
        &StagedDngStamp {
            recipe,
            stock_id,
            gps,
            capture_time,
        },
    );
    log_stage("dng-finalize", stage);
    report
}

fn write_encoded_capture_and_preview(
    output: &RgbBuffer,
    preview: &RgbBuffer,
    embed: &PhotoEmbedMetadata<'_>,
    scene_gain_map: Option<&crate::color_science::filmic_hdr::FilmicIsoGainMap>,
    target: &OutputTarget,
    stage: &mut Stopwatch,
) -> Result<Vec<u8>, CaptureError> {
    let photo = encode_finished_photo_with_gain_map(
        output,
        target.delivery.format,
        target.delivery.quality.get(),
        embed,
        scene_gain_map,
    )?;
    log_stage("encode", stage);
    crate::pipeline::dng::archival::write_file_atomically(Path::new(&target.jpeg_path), &photo)?;
    log_stage("write", stage);
    encode_finished_photo(
        preview,
        PhotoDeliveryFormat::Jpeg,
        PREVIEW_THUMBNAIL_JPEG_QUALITY,
        embed,
    )
}

struct FinishedCaptureOutcome {
    finished: FinishedImages,
    plan: FinishingPlan,
    tier: CaptureTier,
    raw_metadata: Option<RawMetadataInfo>,
    exif_bytes: Option<Vec<u8>>,
    exposure_match_ev: f32,
    contrast_match_delta: f32,
}

fn develop_and_finish_with_retained_scratch(
    source: CaptureSource,
    recipe: &mut FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    target: &OutputTarget,
) -> Result<FinishedCaptureOutcome, CaptureError> {
    let retained_gpu_pipeline = crate::pipeline::grading::try_get_compute_pipeline()
        .filter(|(pipeline, _)| crate::pipeline::grading::is_hardware_gpu_device(pipeline.device()))
        .map(|(pipeline, _)| pipeline);
    let scratch_guard = retained_gpu_pipeline
        .as_deref()
        .map(crate::gpu_compute_pipeline::FilmicComputePipeline::retain_scratch);
    let outcome = develop_capture_source(source, recipe, stock_id, finishing, target)?;
    let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
    let finished =
        finish_developed_regrading_preview(outcome.developed, &outcome.plan, recipe, stock_id)?;
    drop(scratch_guard);
    if let Some(pipeline) = retained_gpu_pipeline.as_deref() {
        let _flushed = pipeline.flush_pipeline_cache_if_dirty();
    } else if let Some((pipeline, _)) = crate::pipeline::grading::try_get_compute_pipeline() {
        let _flushed = pipeline.flush_pipeline_cache_if_dirty();
    }
    Ok(FinishedCaptureOutcome {
        finished,
        plan: outcome.plan,
        tier: outcome.tier,
        raw_metadata: outcome.raw_metadata,
        exif_bytes: outcome.exif_bytes,
        exposure_match_ev: outcome.exposure_match_ev,
        contrast_match_delta: outcome.contrast_match_delta,
    })
}

pub(super) fn develop_and_write(
    source: CaptureSource,
    recipe: FilmRecipe,
    stock_id: Option<FilmStockId>,
    finishing: CaptureFinishing,
    target: OutputTarget,
    started: Stopwatch,
) -> Result<DeliveredCaptureFile, CaptureError> {
    crate::workload_priority::run_in_background_photo_pool(move || {
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let mut stage = Stopwatch::start();
        let mut recipe = sanitize_recipe(recipe);
        let outcome = develop_and_finish_with_retained_scratch(
            source,
            &mut recipe,
            stock_id,
            finishing,
            &target,
        )?;
        log_stage("finish+preview", &mut stage);
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let mut exif = resolve_developed_capture_exif(
            &recipe,
            outcome.raw_metadata.as_ref(),
            outcome.exif_bytes.as_deref(),
            target.source_dng_path.as_deref(),
            finishing.gps,
        );
        exif.apply_digital_crop(finishing.framing.crop_factor);
        exif.set_pixel_dimensions(
            outcome.finished.output.width,
            outcome.finished.output.height,
        );
        let source_caption = outcome
            .exif_bytes
            .as_deref()
            .and_then(crate::capture::exif_xmp::extract_user_caption_from_photo_xmp);
        log_stage("exif", &mut stage);
        let embed = PhotoEmbedMetadata {
            exif: &exif,
            capture_time: target.delivery.capture_timestamp,
            recipe: &recipe,
            stock_id,
            user_caption: source_caption.as_deref(),
        };
        let preview_jpeg_bytes = write_encoded_capture_and_preview(
            &outcome.finished.output,
            &outcome.finished.preview,
            &embed,
            outcome.finished.scene_gain_map.as_ref(),
            &target,
            &mut stage,
        )?;
        let source_dng_archival = maybe_archive_staged_source_dng(
            outcome.tier,
            target.source_dng_path.as_deref(),
            &recipe,
            stock_id,
            finishing.gps.as_ref(),
            target.delivery.capture_timestamp,
            &mut stage,
        );
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        let scopes = compute_frame_scopes_downscaled(
            &outcome.finished.preview.pixels,
            outcome.finished.preview.width,
            outcome.finished.preview.height,
            DEFAULT_SCOPE_MAX_DIM,
        );
        let manifest = build_developed_frame_manifest(
            outcome.finished.output.width,
            outcome.finished.output.height,
            outcome.finished.execution_backend,
            started.elapsed_ms(),
            scopes,
            outcome.raw_metadata,
            finishing.gps,
        );
        log_stage("scopes+preview-jpeg", &mut stage);
        let _waited_ms = crate::workload_priority::wait_for_photo_development_slot();
        Ok(DeliveredCaptureFile {
            developed: DevelopedCaptureFile {
                output_jpeg_path: target.jpeg_path,
                output_dng_path: target.dng_path,
                preview_jpeg_bytes,
                ungraded_preview_jpeg_bytes: encode_optional_ungraded_thumbnail(
                    &outcome.finished.ungraded_preview,
                )?,
                tier: outcome.tier,
                plan: outcome.plan,
                manifest,
                exposure_match_ev: outcome.exposure_match_ev,
                contrast_match_delta: outcome.contrast_match_delta,
            },
            delivery_format: target.delivery.format,
            capture_timestamp: target.delivery.capture_timestamp,
            source_dng_archival,
        })
    })
}
