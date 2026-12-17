//! Multi-frame DNG burst merge + develop CLI subcommand (`filmic burst`), 16-bit PNG/TIFF/JXL
//! encoding helpers, and typed JSON output reports (`--json`).

use std::{
    borrow::Cow,
    fs,
    io::Cursor,
    path::{Path, PathBuf},
};

use serde::Serialize;

use crate::{
    capture::{
        develop::{
            OutputGeometry, UngradedPreviewPolicy, develop_mosaic_with_ungraded_policy,
            encode_finished_photo_with_gain_map, linear_raw::demosaic_rggb_scene_linear_gpu_or_cpu,
        },
        exif_xmp::{
            PhotoEmbedMetadata, extract_capture_timestamp_from_photo, extract_source_photo_exif,
        },
        finishing::{FramingSpec, display_crop_rect},
        image_ops::{crop_and_orient, rgb_size},
        photo_frame::{
            PhotoFrameSpec, PhotoFrameStyle,
            cli_framing::{
                FrameAspectArg, ResolvedPresetIdentity, SharedDevelopOptions,
                build_photo_frame_spec, extract_input_exif_telemetry, inject_filmic_border_comment,
                resolve_active_preset_identity, write_output_file_with_parent,
            },
            compose_photo_frame_rgb16, render_photo_frame_for_color_space,
        },
        transform::{PixelRect, PixelSize, TiffOrientation, orient_region},
    },
    cli::{
        args::{MAX_QUALITY, MIN_QUALITY, OutputBitDepthArg},
        dng_ops::load_custom_lut,
        emulsion::{DeferredCliOverrides, apply_emulsion_overrides_deferred},
        hdr_io::synthesize_gain_map_for_f32_sdr_base,
        preset_ops::resolve_recipe,
        sanitize_error,
    },
    color_science::{
        OutputColorSpace,
        filmic_hdr::{FilmicIsoGainMap, GainMapInnerRect, build_filmic_display_gain_map},
        photo_encoder::{
            PhotoDeliveryFormat, PhotoEncodeRequest, PhotoMetadataPayloads, Rgb8Image,
            encode_rgb8_photo_with_gain_map, encode_rgb8_photo_with_headroom,
        },
    },
    constants::{BYTES_PER_KIB, RGB_CHANNELS, Stopwatch},
    cpu_reference::{cpu_grade_float_plane_to_rgb_f32, cpu_grade_scene_rec2020_plane_to_rgb_f32},
    pipeline::{
        Rgb16Buffer, RgbBuffer,
        dng::{DngExportOptions, export_dng_with_options},
        negative::{
            RawMosaic, merge_dng_burst_bytes_streaming,
            transform_camera_rgb_to_linear_rec2020_in_place_simd,
        },
        raw::{demosaic_bayer_u16_phase_aware_f32_for_recipe, estimate_scaled_auto_ca_polynomial},
    },
    presets::{FilmStockId, with_scoped_custom_lut},
    recipe::{FilmRecipe, sanitize_recipe},
};

const MIN_BURST_FRAMES: usize = 2;
const DECIMAL_BASE: usize = 10;
const GAIN_MAP_FRAME_DOWNSAMPLE_FACTOR: u32 = 2;
const NO_LENS_CROP_FACTOR: f32 = 1.0;
const OUTPUT_BIT_DEPTH_8: u8 = 8;
const OUTPUT_BIT_DEPTH_16: u8 = 16;

/// Structured JSON report emitted by `filmic develop --json`.
#[derive(Debug, Clone, Serialize)]
pub struct CliDevelopJsonReport {
    pub input: PathBuf,
    pub output: PathBuf,
    pub width: u32,
    pub height: u32,
    pub bytes_written: usize,
    pub bit_depth: u8,
    pub color_space: String,
    pub elapsed_ms: f32,
}

/// Structured JSON report emitted by `filmic burst --json`.
#[derive(Debug, Clone, Serialize)]
pub struct CliBurstJsonReport {
    pub frame_count: usize,
    pub output: PathBuf,
    pub output_dng: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub bytes_written: usize,
    pub bit_depth: u8,
    pub color_space: String,
    pub elapsed_ms: f32,
}

/// Structured JSON item emitted by `filmic preset list --json`.
#[derive(Debug, Clone, Serialize)]
pub struct CliPresetSummaryJson {
    pub id: &'static str,
    pub name: &'static str,
    pub code: &'static str,
}

/// Controls whether output photo/DNG containers retain EXIF/XMP/COM metadata or strip all
/// identifying metadata via strict allowlist scrubbing (`--strip-metadata`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MetadataPrivacy {
    /// Preserve source camera EXIF, `.filmic` XMP recipe packet, and framed JPEG `COM` comment.
    #[default]
    Preserve,
    /// Skip EXIF/GPS/XMP/COM injection and apply fail-closed `img_meta::scrub_media_metadata_for_share`.
    Strip,
}

impl MetadataPrivacy {
    /// Maps a CLI `--strip-metadata` flag into a strongly-typed [`MetadataPrivacy`] policy.
    #[must_use]
    pub const fn from_strip_flag(strip_metadata: bool) -> Self {
        if strip_metadata {
            Self::Strip
        } else {
            Self::Preserve
        }
    }
}

/// Parameters for [`encode_cli_photo_bytes_with_privacy`].
pub(crate) struct CliPhotoEncodeRequest<'a> {
    pub(crate) rgb: &'a RgbBuffer,
    pub(crate) rgb16: Option<&'a Rgb16Buffer>,
    pub(crate) output_path: &'a Path,
    pub(crate) bit_depth: OutputBitDepthArg,
    pub(crate) quality: u8,
    pub(crate) target_space: OutputColorSpace,
    pub(crate) hdr_headroom: f32,
    pub(crate) metadata: Option<&'a PhotoEmbedMetadata<'a>>,
    pub(crate) gain_map: Option<&'a FilmicIsoGainMap>,
    pub(crate) frame_spec: Option<&'a PhotoFrameSpec>,
    pub(crate) privacy: MetadataPrivacy,
}

fn to_img_codecs_space(space: OutputColorSpace) -> img_codecs::OutputColorSpace {
    space.into_codec()
}

fn finalize_photo_privacy_bytes(
    raw_bytes: Vec<u8>,
    privacy: MetadataPrivacy,
) -> Result<Vec<u8>, String> {
    match privacy {
        MetadataPrivacy::Preserve => Ok(raw_bytes),
        MetadataPrivacy::Strip => img_meta::scrub_media_metadata_for_share(&raw_bytes)
            .map_err(|e| format!("Metadata scrubbing failed: {}", sanitize_error(e))),
    }
}

fn encode_16bit_cli_photo_bytes(
    req: &CliPhotoEncodeRequest<'_>,
    ext: &str,
) -> Result<Vec<u8>, String> {
    let blobs = match (req.privacy, req.metadata) {
        (MetadataPrivacy::Preserve, Some(meta)) => Some(
            meta.to_blobs()
                .map_err(|e| format!("EXIF/XMP metadata error: {}", sanitize_error(e)))?,
        ),
        _ => None,
    };
    let icc_profile = req.target_space.icc_profile_bytes();
    let (width, height, samples_16) = if let Some(buf16) = req.rgb16 {
        let expected = (buf16.width as usize)
            .checked_mul(buf16.height as usize)
            .and_then(|n| n.checked_mul(RGB_CHANNELS))
            .ok_or_else(|| "16-bit buffer dimensions overflow".to_string())?;
        if buf16.width == 0 || buf16.height == 0 || buf16.samples.len() != expected {
            return Err("Invalid 16-bit RGB buffer dimensions".to_string());
        }
        (
            buf16.width,
            buf16.height,
            Cow::Borrowed(buf16.samples.as_slice()),
        )
    } else {
        (
            req.rgb.width,
            req.rgb.height,
            Cow::Owned(img_codecs::widen_rgb8_to_rgb16(&req.rgb.pixels)),
        )
    };
    let img16 = img_codecs::Rgb16Image {
        samples: &samples_16,
        width,
        height,
    };
    let meta_payload = PhotoMetadataPayloads {
        exif_tiff: blobs.as_ref().map(|b| b.exif_tiff.as_slice()),
        xmp_packet: blobs.as_ref().map(|b| b.xmp_packet.as_bytes()),
        icc_profile: Some(icc_profile),
    };
    let codec_space = to_img_codecs_space(req.target_space);
    let encoded = match ext {
        "png" => img_codecs::encode_rgb16_png(img16, codec_space, &meta_payload)
            .map_err(|e| format!("16-bit PNG encoding failed: {e}"))?,
        "tif" | "tiff" => img_codecs::encode_rgb16_tiff(img16, codec_space, &meta_payload)
            .map_err(|e| format!("16-bit TIFF encoding failed: {e}"))?,
        "jxl" => img_codecs::encode_rgb16_jxl_slice(
            &samples_16,
            width,
            height,
            req.quality,
            codec_space,
            img_codecs::JxlMetadata {
                icc_profile: Some(icc_profile),
                exif_tiff: blobs.as_ref().map(|b| b.exif_tiff.as_slice()),
                xmp: blobs.as_ref().map(|b| b.xmp_packet.as_bytes()),
                gain_map: req.gain_map,
            },
        )
        .map_err(|e| format!("16-bit JXL encoding failed: {e}"))?,
        _ => {
            return Err(format!(
                "16-bit output requires a .png, .tif/.tiff, or .jxl path (got '{}')",
                req.output_path.display()
            ));
        }
    };
    finalize_photo_privacy_bytes(encoded, req.privacy)
}

fn encode_8bit_delivery_cli_photo_bytes(
    req: &CliPhotoEncodeRequest<'_>,
    delivery_format: PhotoDeliveryFormat,
) -> Result<Vec<u8>, String> {
    if req.privacy == MetadataPrivacy::Strip {
        let icc_profile = req.target_space.icc_profile_bytes();
        let encode_req = PhotoEncodeRequest {
            format: delivery_format,
            quality: req.quality,
            metadata: PhotoMetadataPayloads {
                exif_tiff: None,
                xmp_packet: None,
                icc_profile: Some(icc_profile),
            },
        };
        let view = Rgb8Image {
            pixels: req.rgb.pixels.as_slice(),
            width: req.rgb.width,
            height: req.rgb.height,
        };
        let encoded = if let Some(gm) = req.gain_map {
            encode_rgb8_photo_with_gain_map(view, &encode_req, Some(gm))
        } else {
            encode_rgb8_photo_with_headroom(view, &encode_req, req.target_space, req.hdr_headroom)
        }
        .map_err(|e| format!("Photo encoding failed: {}", sanitize_error(e)))?;
        return finalize_photo_privacy_bytes(encoded, MetadataPrivacy::Strip);
    }
    let metadata = req
        .metadata
        .ok_or_else(|| "Missing PhotoEmbedMetadata for preserved photo output".to_string())?;
    let encoded = encode_finished_photo_with_gain_map(
        req.rgb,
        delivery_format,
        req.quality,
        metadata,
        req.gain_map,
    )
    .map_err(|e| format!("Photo encoding failed: {}", sanitize_error(e)))?;
    match (delivery_format, req.frame_spec) {
        (PhotoDeliveryFormat::Jpeg, Some(spec)) => Ok(inject_filmic_border_comment(&encoded, spec)),
        _ => Ok(encoded),
    }
}

fn encode_8bit_png_with_metadata(req: &CliPhotoEncodeRequest<'_>) -> Result<Vec<u8>, String> {
    let blobs = match (req.privacy, req.metadata) {
        (MetadataPrivacy::Preserve, Some(meta)) => Some(
            meta.to_blobs()
                .map_err(|e| format!("EXIF/XMP metadata error: {}", sanitize_error(e)))?,
        ),
        _ => None,
    };
    let icc_profile = req.target_space.icc_profile_bytes();
    let img = Rgb8Image {
        pixels: &req.rgb.pixels,
        width: req.rgb.width,
        height: req.rgb.height,
    };
    let meta = PhotoMetadataPayloads {
        exif_tiff: blobs.as_ref().map(|b| b.exif_tiff.as_slice()),
        xmp_packet: blobs.as_ref().map(|b| b.xmp_packet.as_bytes()),
        icc_profile: Some(icc_profile),
    };
    let encoded = img_codecs::encode_rgb8_png(img, to_img_codecs_space(req.target_space), &meta)
        .map_err(|e| format!("PNG encoding failed: {}", sanitize_error(e)))?;
    finalize_photo_privacy_bytes(encoded, req.privacy)
}

/// Encodes `req.rgb` into 8-bit or genuine 16-bit (`JPEG`/`WebP`/`PNG`/`TIFF`/`JXL`) bytes,
/// honoring [`MetadataPrivacy::Strip`] by skipping EXIF/GPS/XMP/JPEG `COM` injection and applying
/// fail-closed [`img_meta::scrub_media_metadata_for_share`].
///
/// # Errors
///
/// Returns an error description if encoding or metadata scrubbing fails.
pub(crate) fn encode_cli_photo_bytes_with_privacy(
    req: &CliPhotoEncodeRequest<'_>,
) -> Result<Vec<u8>, String> {
    let ext = req
        .output_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    let want_16bit =
        req.bit_depth == OutputBitDepthArg::Bits16 || matches!(ext.as_str(), "tif" | "tiff");
    if want_16bit {
        return encode_16bit_cli_photo_bytes(req, &ext);
    }
    if ext == "png" {
        return encode_8bit_png_with_metadata(req);
    }
    let delivery_format =
        PhotoDeliveryFormat::from_file_extension(&ext).unwrap_or(PhotoDeliveryFormat::Jpeg);
    encode_8bit_delivery_cli_photo_bytes(req, delivery_format)
}

/// Encodes a genuine unquantized [`Rgb16Buffer`] directly into 16-bit (`PNG`/`TIFF`/`JXL`)
/// container bytes without intermediate 8-bit rounding or `widen_rgb8_to_rgb16`.
///
/// # Errors
///
/// Returns an error description if dimensions are invalid, encoding fails, or the container does
/// not support 16-bit output.
pub fn encode_cli_photo_bytes_16bit(
    rgb16: &Rgb16Buffer,
    output_path: &Path,
    quality: u8,
    metadata: &PhotoEmbedMetadata<'_>,
    gain_map: Option<&FilmicIsoGainMap>,
    frame_spec: Option<&PhotoFrameSpec>,
) -> Result<Vec<u8>, String> {
    let empty_rgb = RgbBuffer {
        width: rgb16.width,
        height: rgb16.height,
        pixels: Vec::new(),
    };
    encode_cli_photo_bytes_with_privacy(&CliPhotoEncodeRequest {
        rgb: &empty_rgb,
        rgb16: Some(rgb16),
        output_path,
        bit_depth: OutputBitDepthArg::Bits16,
        quality,
        target_space: metadata.recipe.color_space,
        hdr_headroom: metadata.recipe.hdr_headroom,
        metadata: Some(metadata),
        gain_map,
        frame_spec,
        privacy: MetadataPrivacy::Preserve,
    })
}

fn write_merged_burst_dng(
    dng_out: &Path,
    merged: &RawMosaic,
    ref_orientation: TiffOrientation,
    sanitized: &FilmRecipe,
    effective_stock: Option<FilmStockId>,
    privacy: MetadataPrivacy,
) -> Result<(), String> {
    let xmp_packet = match privacy {
        MetadataPrivacy::Preserve => {
            let xmp = crate::capture::exif_xmp::build_recipe_xmp_packet(sanitized, effective_stock)
                .map_err(|e| format!("Burst DNG XMP error: {}", sanitize_error(e)))?;
            Some(xmp.into_bytes())
        }
        MetadataPrivacy::Strip => None,
    };
    let mut cursor = Cursor::new(Vec::new());
    let options = DngExportOptions {
        cfa: merged.cfa,
        orientation: ref_orientation,
        xmp_packet,
        ..DngExportOptions::default()
    }
    .with_mosaic_calibration(merged);
    export_dng_with_options(&mut cursor, &merged.to_le_bytes(), merged.size, &options)
        .map_err(|e| format!("Failed encoding merged DNG: {}", sanitize_error(e)))?;
    let final_bytes = finalize_photo_privacy_bytes(cursor.into_inner(), privacy)?;
    write_output_file_with_parent(dng_out, &final_bytes)
}

fn emit_burst_report(report: &CliBurstJsonReport, as_json: bool) -> Result<(), String> {
    if as_json {
        let json = serde_json::to_string_pretty(report)
            .map_err(|e| format!("JSON serialization failed: {e}"))?;
        println!("{json}");
    } else {
        let whole_kb = report.bytes_written / BYTES_PER_KIB;
        let frac_kb = (report.bytes_written % BYTES_PER_KIB) * DECIMAL_BASE / BYTES_PER_KIB;
        eprintln!(
            "✓ Merged {} DNG frames -> {} ({}x{}, {whole_kb}.{frac_kb} KB)",
            report.frame_count,
            report.output.display(),
            report.width,
            report.height
        );
    }
    Ok(())
}

fn validate_burst_inputs(inputs: &[PathBuf], shared: &SharedDevelopOptions) -> Result<(), String> {
    if inputs.len() < MIN_BURST_FRAMES {
        return Err(format!(
            "Burst merge requires at least {MIN_BURST_FRAMES} DNG/RAW files, got {}",
            inputs.len()
        ));
    }
    if !(MIN_QUALITY..=MAX_QUALITY).contains(&shared.quality) {
        return Err(format!(
            "Quality must be between {MIN_QUALITY} and {MAX_QUALITY}, got {}",
            shared.quality
        ));
    }
    if shared.preset.is_some() && shared.recipe.is_some() {
        return Err(crate::cli::args::ERR_PRESET_RECIPE_MUTUALLY_EXCLUSIVE.to_string());
    }
    crate::cli::emulsion::reject_raw_develop_overrides_if_active(
        &shared.emulsion.raw_develop,
        "multi-frame burst merge (export --output-dng and run `filmic develop` with --demosaic/--hilite-* instead)",
    )?;
    Ok(())
}

fn read_burst_frame_bytes(inputs: &[PathBuf]) -> Result<Vec<Vec<u8>>, String> {
    inputs
        .iter()
        .map(|path| {
            fs::read(path).map_err(|e| {
                format!(
                    "Failed to read burst frame '{}': {}",
                    path.display(),
                    sanitize_error(e)
                )
            })
        })
        .collect()
}

struct BurstFinishArgs<'a> {
    graded: RgbBuffer,
    scene_gain_map: Option<FilmicIsoGainMap>,
    first_bytes: &'a [u8],
    sanitized: &'a FilmRecipe,
    identity: &'a ResolvedPresetIdentity,
    effective_stock: Option<FilmStockId>,
    style: PhotoFrameStyle,
    shared: &'a SharedDevelopOptions,
    output_path: &'a Path,
}

struct BurstWrittenOutput {
    width: u32,
    height: u32,
    bytes_written: usize,
    bit_depth: u8,
}

fn finish_and_write_burst_output(args: BurstFinishArgs<'_>) -> Result<BurstWrittenOutput, String> {
    let privacy = MetadataPrivacy::from_strip_flag(args.shared.emulsion.strip_metadata);
    let target_space = args.sanitized.color_space;
    let frame_spec = build_photo_frame_spec(
        args.style,
        args.identity,
        extract_input_exif_telemetry(args.first_bytes, args.sanitized),
        args.shared.emulsion.frame_caption.as_deref(),
        args.shared.framing,
    );
    let cropped = apply_burst_aspect_crop(args.graded, args.shared.framing.frame_aspect)?;
    let (final_rgb, inner_rect) =
        render_photo_frame_for_color_space(&cropped, &frame_spec, target_space)
            .map_err(|e| format!("Burst frame render failed: {e}"))?;
    let gain_map = resolve_framed_gain_map(FramedGainMapArgs {
        inner_rgb: &cropped,
        framed_rgb: &final_rgb,
        inner_rect,
        scene_gm: args.scene_gain_map.as_ref(),
        recipe: args.sanitized,
        target_space,
        style: args.style,
        preserve_scene_gm: args.shared.framing.frame_aspect == FrameAspectArg::Original,
    });
    let bit_depth = args
        .shared
        .emulsion
        .bit_depth
        .unwrap_or(OutputBitDepthArg::Bits8);
    let source_exif = (privacy == MetadataPrivacy::Preserve)
        .then(|| extract_source_photo_exif(args.first_bytes, args.sanitized));
    let capture_time = (privacy == MetadataPrivacy::Preserve)
        .then(|| extract_capture_timestamp_from_photo(args.first_bytes))
        .flatten();
    let user_caption = (privacy == MetadataPrivacy::Preserve)
        .then(|| crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(args.first_bytes))
        .flatten();
    let metadata = source_exif.as_ref().map(|exif| PhotoEmbedMetadata {
        exif,
        capture_time,
        recipe: args.sanitized,
        stock_id: args.effective_stock,
        user_caption: user_caption.as_deref(),
    });
    let encoded = encode_cli_photo_bytes_with_privacy(&CliPhotoEncodeRequest {
        rgb: &final_rgb,
        rgb16: None,
        output_path: args.output_path,
        bit_depth,
        quality: args.shared.quality,
        target_space,
        hdr_headroom: args.sanitized.hdr_headroom,
        metadata: metadata.as_ref(),
        gain_map: gain_map.as_ref(),
        frame_spec: (args.style != PhotoFrameStyle::None).then_some(&frame_spec),
        privacy,
    })?;
    write_output_file_with_parent(args.output_path, &encoded)?;

    let eff_bits = if bit_depth == OutputBitDepthArg::Bits16
        || args
            .output_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("tif") || e.eq_ignore_ascii_case("tiff"))
    {
        OUTPUT_BIT_DEPTH_16
    } else {
        OUTPUT_BIT_DEPTH_8
    };
    Ok(BurstWrittenOutput {
        width: final_rgb.width,
        height: final_rgb.height,
        bytes_written: encoded.len(),
        bit_depth: eff_bits,
    })
}

pub(crate) fn apply_rgb16_aspect_crop(
    rgb16: Rgb16Buffer,
    frame_aspect: FrameAspectArg,
) -> Result<Rgb16Buffer, String> {
    if frame_aspect == FrameAspectArg::Original {
        return Ok(rgb16);
    }
    let size = PixelSize {
        width: rgb16.width,
        height: rgb16.height,
    };
    let crop_rect = display_crop_rect(
        size,
        FramingSpec {
            crop_factor: NO_LENS_CROP_FACTOR,
            aspect: frame_aspect.to_aspect_frame(),
        },
    )
    .map_err(|e| format!("16-bit aspect crop failed: {e}"))?;
    let (cropped, out_size) = orient_region(
        &rgb16.samples,
        RGB_CHANNELS,
        size,
        crop_rect,
        TiffOrientation::TopLeft,
    )
    .map_err(|e| format!("16-bit aspect orient failed: {e}"))?;
    Ok(Rgb16Buffer {
        width: out_size.width,
        height: out_size.height,
        samples: cropped,
    })
}

type SceneLinearBurstPlane = (
    Vec<[f32; RGB_CHANNELS]>,
    PixelSize,
    Option<Vec<[f32; RGB_CHANNELS]>>,
);

fn develop_scene_linear_merged_mosaic_f32(
    merged: &RawMosaic,
    sl: &crate::pipeline::negative::SceneLinearRawPayload,
    ref_orientation: TiffOrientation,
    sdr_recipe: &FilmRecipe,
    effective_stock: Option<FilmStockId>,
    need_gm: bool,
) -> Result<SceneLinearBurstPlane, String> {
    let ca_poly = estimate_scaled_auto_ca_polynomial(
        &sl.cfa_f32,
        merged.size.width,
        merged.size.height,
        merged.cfa,
        sdr_recipe.effective_raw_auto_ca_amount(),
    );
    let pre_ca_applied = ca_poly.is_some();
    let mut cam_rgb = demosaic_rggb_scene_linear_gpu_or_cpu(
        &sl.cfa_f32,
        (merged.size.width, merged.size.height),
        merged.cfa,
        sdr_recipe,
        merged.dng_noise,
        ca_poly,
    )
    .map_err(|e| {
        format!(
            "Burst 16-bit scene-linear demosaic failed: {}",
            sanitize_error(e)
        )
    })?;
    transform_camera_rgb_to_linear_rec2020_in_place_simd(
        &mut cam_rgb,
        &sl.calibration.cam_to_rec2020_d65,
        sl.calibration.baseline_exposure_gain,
    );
    dng_io::guard_out_of_locus_rec2020_in_place_simd(&mut cam_rgb);
    let (oriented, osize) = if ref_orientation == TiffOrientation::TopLeft {
        (cam_rgb, merged.size)
    } else {
        orient_region(
            &cam_rgb,
            1,
            merged.size,
            PixelRect::full(merged.size),
            ref_orientation,
        )
        .map_err(|e| format!("Burst 16-bit orient failed: {}", sanitize_error(e)))?
    };
    let scene_copy = need_gm.then(|| oriented.clone());
    let mut grade_recipe = sdr_recipe.for_raw_input();
    if pre_ca_applied {
        grade_recipe.chromatic_aberration_amount = 0.0;
    }
    let gained_noise = merged
        .dng_noise
        .map(|nm| nm.with_linear_gain(sl.calibration.baseline_exposure_gain));
    let graded = cpu_grade_scene_rec2020_plane_to_rgb_f32(
        oriented,
        osize.width,
        osize.height,
        &grade_recipe,
        effective_stock,
        gained_noise,
    );
    Ok((graded, osize, scene_copy))
}

fn develop_merged_mosaic_to_rgb16_direct(
    merged: &RawMosaic,
    ref_orientation: TiffOrientation,
    recipe: &FilmRecipe,
    effective_stock: Option<FilmStockId>,
) -> Result<(Rgb16Buffer, Option<FilmicIsoGainMap>), String> {
    let sdr_recipe = FilmRecipe {
        hdr_headroom: 0.0,
        ..recipe.without_range_isolation_preview()
    };
    let need_gm =
        crate::color_science::filmic_hdr::sanitize_filmic_hdr_headroom(recipe.hdr_headroom)
            >= crate::color_science::filmic_hdr::FILMIC_HDR_HEADROOM_EPSILON;
    let (plane_f32, out_size, scene_gm_plane) = if let Some(ref sl) = merged.scene_linear {
        develop_scene_linear_merged_mosaic_f32(
            merged,
            sl,
            ref_orientation,
            &sdr_recipe,
            effective_stock,
            need_gm,
        )?
    } else {
        let raw_le = merged.to_le_bytes();
        let demosaiced = demosaic_bayer_u16_phase_aware_f32_for_recipe(
            &raw_le,
            merged.size.width,
            merged.size.height,
            merged.cfa,
            &sdr_recipe,
            merged.dng_noise,
        )
        .map_err(|e| format!("Burst 16-bit demosaic failed: {}", sanitize_error(e)))?;
        let (oriented, osize) = if ref_orientation == TiffOrientation::TopLeft {
            (demosaiced, merged.size)
        } else {
            orient_region(
                &demosaiced,
                1,
                merged.size,
                PixelRect::full(merged.size),
                ref_orientation,
            )
            .map_err(|e| format!("Burst 16-bit orient failed: {}", sanitize_error(e)))?
        };
        let graded = cpu_grade_float_plane_to_rgb_f32(
            oriented,
            osize.width,
            osize.height,
            &sdr_recipe,
            effective_stock,
            merged.dng_noise,
        );
        (graded, osize, None)
    };
    let gain_map = if need_gm {
        synthesize_gain_map_for_f32_sdr_base(
            scene_gm_plane.as_deref(),
            &plane_f32,
            (out_size.width, out_size.height),
            recipe,
        )
    } else {
        None
    };
    let rgb16 = Rgb16Buffer::from_rgb_f32_plane(out_size.width, out_size.height, &plane_f32)
        .map_err(|e| e.to_string())?;
    Ok((rgb16, gain_map))
}

struct Burst16BitWriteArgs<'a> {
    merged: &'a RawMosaic,
    ref_orientation: TiffOrientation,
    first_bytes: &'a [u8],
    sanitized: &'a FilmRecipe,
    identity: &'a ResolvedPresetIdentity,
    effective_stock: Option<FilmStockId>,
    custom_lut: Option<&'a crate::presets::ActiveCustomLut>,
    style: PhotoFrameStyle,
    shared: &'a SharedDevelopOptions,
    output_path: &'a Path,
    privacy: MetadataPrivacy,
}

fn write_burst_16bit(args: &Burst16BitWriteArgs<'_>) -> Result<BurstWrittenOutput, String> {
    let (rgb16, scene_gm) = with_scoped_custom_lut(args.custom_lut, || {
        develop_merged_mosaic_to_rgb16_direct(
            args.merged,
            args.ref_orientation,
            args.sanitized,
            args.effective_stock,
        )
    })?;
    let target_space = args.sanitized.color_space;
    let frame_spec = build_photo_frame_spec(
        args.style,
        args.identity,
        extract_input_exif_telemetry(args.first_bytes, args.sanitized),
        args.shared.emulsion.frame_caption.as_deref(),
        args.shared.framing,
    );
    let cropped = apply_rgb16_aspect_crop(rgb16, args.shared.framing.frame_aspect)?;
    let (final_rgb16, inner_rect) = compose_photo_frame_rgb16(&cropped, &frame_spec, target_space)
        .map_err(|e| format!("Burst 16-bit frame compose failed: {e}"))?;
    let gain_map = if args.shared.framing.frame_aspect == FrameAspectArg::Original {
        scene_gm.and_then(|gm| {
            if args.style == PhotoFrameStyle::None {
                Some(gm)
            } else {
                gm.embed_in_framed_canvas(
                    final_rgb16.width,
                    final_rgb16.height,
                    inner_rect,
                    GAIN_MAP_FRAME_DOWNSAMPLE_FACTOR,
                )
            }
        })
    } else {
        None
    };
    let source_exif = (args.privacy == MetadataPrivacy::Preserve)
        .then(|| extract_source_photo_exif(args.first_bytes, args.sanitized));
    let capture_time = (args.privacy == MetadataPrivacy::Preserve)
        .then(|| extract_capture_timestamp_from_photo(args.first_bytes))
        .flatten();
    let user_caption = (args.privacy == MetadataPrivacy::Preserve)
        .then(|| crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(args.first_bytes))
        .flatten();
    let metadata = source_exif.as_ref().map(|exif| PhotoEmbedMetadata {
        exif,
        capture_time,
        recipe: args.sanitized,
        stock_id: args.effective_stock,
        user_caption: user_caption.as_deref(),
    });
    let empty_rgb = RgbBuffer {
        width: final_rgb16.width,
        height: final_rgb16.height,
        pixels: Vec::new(),
    };
    let encoded = encode_cli_photo_bytes_with_privacy(&CliPhotoEncodeRequest {
        rgb: &empty_rgb,
        rgb16: Some(&final_rgb16),
        output_path: args.output_path,
        bit_depth: OutputBitDepthArg::Bits16,
        quality: args.shared.quality,
        target_space,
        hdr_headroom: args.sanitized.hdr_headroom,
        metadata: metadata.as_ref(),
        gain_map: gain_map.as_ref(),
        frame_spec: (args.style != PhotoFrameStyle::None).then_some(&frame_spec),
        privacy: args.privacy,
    })?;
    write_output_file_with_parent(args.output_path, &encoded)?;
    Ok(BurstWrittenOutput {
        width: final_rgb16.width,
        height: final_rgb16.height,
        bytes_written: encoded.len(),
        bit_depth: OUTPUT_BIT_DEPTH_16,
    })
}

fn resolve_burst_sanitized_recipe(shared: &SharedDevelopOptions) -> Result<FilmRecipe, String> {
    let mut recipe = resolve_recipe(shared.preset.as_deref(), shared.recipe.as_deref())?;
    let DeferredCliOverrides {
        glass_filter,
        optical_mist,
    } = apply_emulsion_overrides_deferred(&mut recipe, &shared.emulsion)?;
    if let Some((mist_profile, mist_strength)) = optical_mist {
        recipe = recipe.with_optical_mist(mist_profile, mist_strength);
    }
    if let Some(flt) = glass_filter {
        recipe = recipe.for_raw_input();
        if flt == crate::color_science::SpectralGlassFilter::DidymiumSodiumNotch {
            recipe.spectral_glass_filter = flt;
        } else {
            recipe.spectral_glass_filter = crate::color_science::SpectralGlassFilter::None;
            flt.apply_to_recipe_matrix(&mut recipe);
        }
    }
    Ok(sanitize_recipe(recipe))
}

/// Aligns, merges, develops, and writes a multi-frame DNG burst.
///
/// # Errors
///
/// Returns an error message if fewer than 2 frames are given, inputs fail to read/merge, or
/// development/encoding fails.
pub fn execute_burst_develop(
    inputs: &[PathBuf],
    output_path: &Path,
    output_dng_path: Option<&Path>,
    shared: &SharedDevelopOptions,
    as_json: bool,
) -> Result<(), String> {
    validate_burst_inputs(inputs, shared)?;
    let stopwatch = Stopwatch::start();
    let style = shared.framing.resolve_effective_style();
    let sanitized = resolve_burst_sanitized_recipe(shared)?;
    let identity = resolve_active_preset_identity(
        shared.preset.as_deref(),
        shared.recipe.as_deref(),
        &sanitized,
    );
    let custom_lut = load_custom_lut(shared.lut.as_deref())?;
    let frame_bytes = read_burst_frame_bytes(inputs)?;
    let (merged, ref_orientation) = merge_dng_burst_bytes_streaming(&frame_bytes)
        .map_err(|e| format!("Burst DNG merge failed: {}", sanitize_error(e)))?;

    let effective_stock = identity.stock_id.or(sanitized.film_stock);
    let privacy = MetadataPrivacy::from_strip_flag(shared.emulsion.strip_metadata);
    if let Some(dng_out) = output_dng_path {
        write_merged_burst_dng(
            dng_out,
            &merged,
            ref_orientation,
            &sanitized,
            effective_stock,
            privacy,
        )?;
    }

    let bit_depth = shared
        .emulsion
        .bit_depth
        .unwrap_or(OutputBitDepthArg::Bits8);
    let want_16bit_output = bit_depth == OutputBitDepthArg::Bits16
        || output_path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("tif") || e.eq_ignore_ascii_case("tiff"));
    let written = if want_16bit_output {
        write_burst_16bit(&Burst16BitWriteArgs {
            merged: &merged,
            ref_orientation,
            first_bytes: &frame_bytes[0],
            sanitized: &sanitized,
            identity: &identity,
            effective_stock,
            custom_lut: custom_lut.as_ref(),
            style,
            shared,
            output_path,
            privacy,
        })?
    } else {
        let developed = with_scoped_custom_lut(custom_lut.as_ref(), || {
            develop_mosaic_with_ungraded_policy(
                &merged,
                &sanitized,
                effective_stock,
                OutputGeometry::OrientedStored(ref_orientation),
                UngradedPreviewPolicy::Omit,
            )
        })
        .map_err(|e| format!("Burst development failed: {}", sanitize_error(e)))?;

        finish_and_write_burst_output(BurstFinishArgs {
            graded: developed.graded,
            scene_gain_map: developed.scene_gain_map,
            first_bytes: &frame_bytes[0],
            sanitized: &sanitized,
            identity: &identity,
            effective_stock,
            style,
            shared,
            output_path,
        })?
    };
    emit_burst_report(
        &CliBurstJsonReport {
            frame_count: inputs.len(),
            output: output_path.to_path_buf(),
            output_dng: output_dng_path.map(Path::to_path_buf),
            width: written.width,
            height: written.height,
            bytes_written: written.bytes_written,
            bit_depth: written.bit_depth,
            color_space: sanitized.color_space.canonical_label().to_string(),
            elapsed_ms: stopwatch.elapsed_ms(),
        },
        as_json,
    )
}

fn apply_burst_aspect_crop(
    graded: RgbBuffer,
    frame_aspect: FrameAspectArg,
) -> Result<RgbBuffer, String> {
    if frame_aspect == FrameAspectArg::Original {
        return Ok(graded);
    }
    let crop_rect = display_crop_rect(
        rgb_size(&graded),
        FramingSpec {
            crop_factor: NO_LENS_CROP_FACTOR,
            aspect: frame_aspect.to_aspect_frame(),
        },
    )
    .map_err(|e| format!("Burst aspect crop failed: {e}"))?;
    crop_and_orient(graded, crop_rect, TiffOrientation::TopLeft)
        .map_err(|e| format!("Burst aspect orient failed: {e}"))
}

#[derive(Clone, Copy)]
struct FramedGainMapArgs<'a> {
    inner_rgb: &'a RgbBuffer,
    framed_rgb: &'a RgbBuffer,
    inner_rect: GainMapInnerRect,
    scene_gm: Option<&'a FilmicIsoGainMap>,
    recipe: &'a FilmRecipe,
    target_space: OutputColorSpace,
    style: PhotoFrameStyle,
    preserve_scene_gm: bool,
}

fn resolve_framed_gain_map(args: FramedGainMapArgs<'_>) -> Option<FilmicIsoGainMap> {
    if crate::color_science::filmic_hdr::sanitize_filmic_hdr_headroom(args.recipe.hdr_headroom)
        <= 0.0
    {
        return None;
    }
    if args.preserve_scene_gm
        && let Some(gm) = args.scene_gm
    {
        return if args.style == PhotoFrameStyle::None {
            Some(gm.clone())
        } else {
            gm.embed_in_framed_canvas(
                args.framed_rgb.width,
                args.framed_rgb.height,
                args.inner_rect,
                GAIN_MAP_FRAME_DOWNSAMPLE_FACTOR,
            )
        };
    }
    let inner_gm = build_filmic_display_gain_map(
        &args.inner_rgb.pixels,
        args.inner_rgb.width,
        args.inner_rgb.height,
        args.target_space,
        args.recipe.hdr_headroom,
    )?;
    if args.style == PhotoFrameStyle::None {
        Some(inner_gm)
    } else {
        inner_gm.embed_in_framed_canvas(
            args.framed_rgb.width,
            args.framed_rgb.height,
            args.inner_rect,
            GAIN_MAP_FRAME_DOWNSAMPLE_FACTOR,
        )
    }
}

/// Inputs for [`encode_framed_photo_output`] shared by framed `develop` and framed `batch`.
pub(crate) struct FramedPhotoEncodeInput<'a> {
    pub(crate) framed_rgb: &'a RgbBuffer,
    pub(crate) framed_rgb16: Option<&'a Rgb16Buffer>,
    pub(crate) inner_rect: GainMapInnerRect,
    pub(crate) inner_gain_map: Option<&'a FilmicIsoGainMap>,
    pub(crate) output_path: &'a Path,
    pub(crate) explicit_format: Option<crate::cli::args::BatchOutputFormatArg>,
    pub(crate) source_bytes: &'a [u8],
    pub(crate) recipe: &'a FilmRecipe,
    pub(crate) stock_id: Option<FilmStockId>,
    pub(crate) quality: u8,
    pub(crate) bit_depth: OutputBitDepthArg,
    pub(crate) spec: &'a PhotoFrameSpec,
    pub(crate) privacy: MetadataPrivacy,
}

/// Encodes a framed RGB buffer into the requested CLI container format (`--format` or path
/// extension), embedding optional ISO 21496-1 gain map, EXIF/XMP metadata, and border `COM`.
///
/// # Errors
///
/// Returns an error string when quality validation, metadata serialization, encoding, or privacy
/// scrubbing fails.
pub(crate) fn encode_framed_photo_output(
    input: &FramedPhotoEncodeInput<'_>,
) -> Result<Vec<u8>, String> {
    use crate::cli::args::BatchOutputFormatArg;
    let validated_quality =
        crate::capture::finishing::JpegQuality::new(input.quality).map_err(|e| e.to_string())?;
    let encode_path: Cow<'_, Path> = match input.explicit_format {
        Some(fmt) => Cow::Owned(input.output_path.with_extension(fmt.file_extension())),
        None => Cow::Borrowed(input.output_path),
    };
    let effective_bit_depth = match input.explicit_format {
        Some(
            BatchOutputFormatArg::Png16
            | BatchOutputFormatArg::Tiff16
            | BatchOutputFormatArg::Jxl16,
        ) => OutputBitDepthArg::Bits16,
        _ => input.bit_depth,
    };
    let ext_lower = encode_path
        .extension()
        .and_then(|ext| ext.to_str())
        .map_or_else(String::new, str::to_ascii_lowercase);
    let target_space = input.recipe.color_space;
    let sanitized = sanitize_recipe(input.recipe.clone());
    let delivery_format =
        PhotoDeliveryFormat::from_file_extension(&ext_lower).unwrap_or(PhotoDeliveryFormat::Jpeg);
    let (canvas_w, canvas_h) = input
        .framed_rgb16
        .map_or((input.framed_rgb.width, input.framed_rgb.height), |b| {
            (b.width, b.height)
        });
    let framed_gm =
        if crate::color_science::filmic_hdr::sanitize_filmic_hdr_headroom(sanitized.hdr_headroom)
            > 0.0
            && matches!(
                delivery_format,
                PhotoDeliveryFormat::Jpeg | PhotoDeliveryFormat::Jxl
            )
        {
            if let Some(gm) = input.inner_gain_map {
                if input.spec.style == PhotoFrameStyle::None {
                    Some(gm.clone())
                } else {
                    gm.embed_in_framed_canvas(
                        canvas_w,
                        canvas_h,
                        input.inner_rect,
                        GAIN_MAP_FRAME_DOWNSAMPLE_FACTOR,
                    )
                }
            } else if !input.framed_rgb.pixels.is_empty() {
                let mut gm = build_filmic_display_gain_map(
                    &input.framed_rgb.pixels,
                    input.framed_rgb.width,
                    input.framed_rgb.height,
                    target_space,
                    sanitized.hdr_headroom,
                );
                if let Some(ref mut g) = gm
                    && input.spec.style != PhotoFrameStyle::None
                {
                    g.mask_outside_inner_rect(
                        input.framed_rgb.width,
                        input.framed_rgb.height,
                        input.inner_rect,
                    );
                }
                gm
            } else {
                None
            }
        } else {
            None
        };
    let exif_meta = (input.privacy == MetadataPrivacy::Preserve)
        .then(|| extract_source_photo_exif(input.source_bytes, &sanitized));
    let capture_time = (input.privacy == MetadataPrivacy::Preserve)
        .then(|| extract_capture_timestamp_from_photo(input.source_bytes))
        .flatten();
    let user_caption = (input.privacy == MetadataPrivacy::Preserve)
        .then(|| crate::capture::exif_xmp::extract_user_caption_from_photo_xmp(input.source_bytes))
        .flatten();
    let metadata = exif_meta.as_ref().map(|exif| PhotoEmbedMetadata {
        exif,
        capture_time,
        recipe: &sanitized,
        stock_id: input.stock_id,
        user_caption: user_caption.as_deref(),
    });
    encode_cli_photo_bytes_with_privacy(&CliPhotoEncodeRequest {
        rgb: input.framed_rgb,
        rgb16: input.framed_rgb16,
        output_path: &encode_path,
        bit_depth: effective_bit_depth,
        quality: validated_quality.get(),
        target_space,
        hdr_headroom: sanitized.hdr_headroom,
        metadata: metadata.as_ref(),
        gain_map: framed_gm.as_ref(),
        frame_spec: (input.spec.style != PhotoFrameStyle::None).then_some(input.spec),
        privacy: input.privacy,
    })
}
