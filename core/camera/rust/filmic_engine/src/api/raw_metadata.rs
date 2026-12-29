//! RAW / DNG / TIFF sensor metadata extraction and `AsShotNeutral` white balance estimation helpers.

use std::{borrow::Cow, fs, io::Cursor, path::Path};

use dng_io::{
    DecodedDngLinearRaw, DecodedDngXTransMosaic, TIFF_SAMPLE_FORMAT_IEEEFP, decode_dng_linear_raw,
    decode_dng_xtrans_mosaic,
};

use super::RawMetadataInfo;
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::{
            CaptureTimestamp, build_recipe_xmp_packet, build_recipe_xmp_packet_with_gps,
            extract_tiff_ifd0_xmp_slice,
        },
        gps::GpsCoordinates,
        transform::PixelSize,
    },
    constants::{
        CFA_U16_MAX_F32, DEFAULT_DAYLIGHT_WB_COEFFS, DNG_EXTENSION_STR, DNG_PHOTOMETRIC_LINEAR_RAW,
        RGB_CHANNELS, WB_EQUALITY_EPSILON, WB_GAIN_MAX, WB_GAIN_MIN,
    },
    pipeline::{
        dng::{
            ArchivalDngReport, DngExportOptions, archival::write_file_atomically,
            embed_or_update_dng_xmp_in_place, export_dng_with_options,
            finalize_archival_dng_bytes_with_gps,
        },
        dng_inspect::{CFA_PATTERN_LINEAR_RAW, CFA_PATTERN_XTRANS_6X6},
        dng_opcode::{extract_dng_tiff_metadata, solve_dng_color_calibration},
    },
    presets::FilmStockId,
    recipe::FilmRecipe,
};

const MAX_UINT_BPS: u16 = 16;
const MIN_POSITIVE_WB_GAIN: f32 = 1.0e-4;
const GENERIC_MAKE_FALLBACK: &str = "Generic";
const LINEAR_RAW_MODEL_FALLBACK: &str = "Linear / ProRAW DNG";
const XTRANS_MODEL_FALLBACK: &str = "X-Trans DNG";

fn default_tiff_metadata(
    make: String,
    model: String,
    width: u32,
    height: u32,
    cfa_pattern: &str,
) -> RawMetadataInfo {
    RawMetadataInfo {
        make,
        model,
        width,
        height,
        cfa_pattern: cfa_pattern.to_string(),
        wb_coeffs: DEFAULT_DAYLIGHT_WB_COEFFS.to_vec(),
        black_levels: vec![0, 0, 0, 0],
        white_levels: vec![u16::MAX, u16::MAX, u16::MAX, u16::MAX],
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 black/white levels fit in u16"
)]
pub(crate) fn try_inspect_linear_raw_dng_metadata(
    bytes: &[u8],
    size_hint: Option<PixelSize>,
) -> Option<RawMetadataInfo> {
    let meta = extract_dng_tiff_metadata(bytes);
    if meta.photometric != Some(DNG_PHOTOMETRIC_LINEAR_RAW) || meta.samples_per_pixel != Some(3) {
        return None;
    }
    let parsed_exif = match img_meta::try_parse_tiff_exif(bytes) {
        Ok(parsed) => Some(parsed),
        Err(err) => {
            log::debug!("try_inspect_linear_raw_dng_metadata EXIF parse skipped: {err}");
            None
        }
    };
    let (width, height) = if let Some(sz) = size_hint {
        (sz.width, sz.height)
    } else if let Some([top, left, bottom, right]) = meta.active_area
        && bottom > top
        && right > left
    {
        (
            u32::try_from(right - left).unwrap_or(0),
            u32::try_from(bottom - top).unwrap_or(0),
        )
    } else {
        match img_meta::try_inspect_container(bytes) {
            Ok(header) if header.kind == img_meta::ContainerKind::Tiff => {
                (header.width, header.height)
            }
            Ok(header) => {
                log::debug!(
                    "try_inspect_linear_raw_dng_metadata unexpected container kind {:?}",
                    header.kind
                );
                (0, 0)
            }
            Err(err) => {
                log::debug!("try_inspect_linear_raw_dng_metadata header inspect skipped: {err}");
                (0, 0)
            }
        }
    };
    if width == 0 || height == 0 {
        return None;
    }
    let calib = solve_dng_color_calibration(&meta.calibration_input);
    let g_gain = calib.wb_gains[1].max(MIN_POSITIVE_WB_GAIN);
    let wb_coeffs = vec![
        (calib.wb_gains[0] / g_gain).clamp(WB_GAIN_MIN, WB_GAIN_MAX),
        1.0,
        (calib.wb_gains[2] / g_gain).clamp(WB_GAIN_MIN, WB_GAIN_MAX),
        1.0,
    ];
    let blacks = meta.black_levels_rgb.unwrap_or([0.0; RGB_CHANNELS]);
    let whites = meta
        .white_levels_rgb
        .unwrap_or([CFA_U16_MAX_F32; RGB_CHANNELS]);
    let to_u16 = |v: f32| v.clamp(0.0, CFA_U16_MAX_F32).round() as u16;
    let trim_exif_str = |raw: Option<&String>, fallback: &str| -> String {
        raw.map(|s| s.trim_matches('"').trim())
            .filter(|s| !s.is_empty())
            .map_or_else(|| fallback.to_string(), str::to_string)
    };
    let make = trim_exif_str(
        parsed_exif.as_ref().and_then(|ex| ex.make.as_ref()),
        GENERIC_MAKE_FALLBACK,
    );
    let model = trim_exif_str(
        parsed_exif.as_ref().and_then(|ex| ex.model.as_ref()),
        LINEAR_RAW_MODEL_FALLBACK,
    );
    Some(RawMetadataInfo {
        make,
        model,
        width,
        height,
        cfa_pattern: CFA_PATTERN_LINEAR_RAW.to_string(),
        wb_coeffs,
        black_levels: vec![
            to_u16(blacks[0]),
            to_u16(blacks[1]),
            to_u16(blacks[1]),
            to_u16(blacks[2]),
        ],
        white_levels: vec![
            to_u16(whites[0]),
            to_u16(whites[1]),
            to_u16(whites[1]),
            to_u16(whites[2]),
        ],
    })
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 level fits in u16"
)]
fn scaled_level_to_u16(val: f32, scale: f32) -> u16 {
    (val * scale).clamp(0.0, CFA_U16_MAX_F32).round() as u16
}

fn default_white_and_u16_scale(
    bits_per_sample: u16,
    sample_format: u16,
    max_white_opt: Option<f32>,
) -> (f32, f32) {
    if u32::from(sample_format) == TIFF_SAMPLE_FORMAT_IEEEFP && max_white_opt.unwrap_or(1.0) <= 1.0
    {
        return (1.0, CFA_U16_MAX_F32);
    }
    let clamped_bps = bits_per_sample.clamp(1, MAX_UINT_BPS);
    let max_code = (1_u32 << u32::from(clamped_bps)) - 1;
    let default_wl = u16::try_from(max_code).map_or(CFA_U16_MAX_F32, f32::from);
    (default_wl, 1.0)
}

fn calibrated_wb_coeffs(wb_gains: [f32; RGB_CHANNELS]) -> Vec<f32> {
    let g_gain = wb_gains[1].max(MIN_POSITIVE_WB_GAIN);
    vec![
        (wb_gains[0] / g_gain).clamp(WB_GAIN_MIN, WB_GAIN_MAX),
        1.0,
        (wb_gains[2] / g_gain).clamp(WB_GAIN_MIN, WB_GAIN_MAX),
        1.0,
    ]
}

fn clean_meta_str(opt: Option<&str>, fallback: &str) -> String {
    opt.map(|s| s.trim_matches('"').trim())
        .filter(|s| !s.is_empty())
        .map_or_else(|| fallback.to_string(), str::to_string)
}

fn raw_metadata_from_xtrans_dng(xt: &DecodedDngXTransMosaic) -> RawMetadataInfo {
    let max_wl = xt
        .metadata
        .white_levels_f32
        .map(|w| w[0].max(w[1]).max(w[2]).max(w[3]));
    let (def_wl, scale) = default_white_and_u16_scale(xt.bits_per_sample, xt.sample_format, max_wl);
    let blacks_f32 = xt.metadata.black_levels_f32.unwrap_or_else(|| {
        let first = xt.metadata.black_level_grid.first().copied().unwrap_or(0.0);
        [first; 4]
    });
    let whites_f32 = xt.metadata.white_levels_f32.unwrap_or([def_wl; 4]);
    RawMetadataInfo {
        make: clean_meta_str(xt.metadata.make.as_deref(), GENERIC_MAKE_FALLBACK),
        model: clean_meta_str(xt.metadata.model.as_deref(), XTRANS_MODEL_FALLBACK),
        width: xt.size.width,
        height: xt.size.height,
        cfa_pattern: CFA_PATTERN_XTRANS_6X6.to_string(),
        wb_coeffs: calibrated_wb_coeffs(xt.calibration.wb_gains),
        black_levels: blacks_f32.map(|v| scaled_level_to_u16(v, scale)).to_vec(),
        white_levels: whites_f32.map(|v| scaled_level_to_u16(v, scale)).to_vec(),
    }
}

fn raw_metadata_from_linear_raw_dng(lr: &DecodedDngLinearRaw) -> RawMetadataInfo {
    let max_wl = lr
        .metadata
        .white_levels_rgb
        .map(|w| w[0].max(w[1]).max(w[2]));
    let (def_wl, scale) = default_white_and_u16_scale(lr.bits_per_sample, lr.sample_format, max_wl);
    let bl = lr.metadata.black_levels_rgb.unwrap_or([0.0; RGB_CHANNELS]);
    let wl = lr
        .metadata
        .white_levels_rgb
        .unwrap_or([def_wl; RGB_CHANNELS]);
    let conv = |v: f32| scaled_level_to_u16(v, scale);
    RawMetadataInfo {
        make: clean_meta_str(lr.metadata.make.as_deref(), GENERIC_MAKE_FALLBACK),
        model: clean_meta_str(lr.metadata.model.as_deref(), LINEAR_RAW_MODEL_FALLBACK),
        width: lr.size.width,
        height: lr.size.height,
        cfa_pattern: CFA_PATTERN_LINEAR_RAW.to_string(),
        wb_coeffs: calibrated_wb_coeffs(lr.calibration.wb_gains),
        black_levels: vec![conv(bl[0]), conv(bl[1]), conv(bl[1]), conv(bl[2])],
        white_levels: vec![conv(wl[0]), conv(wl[1]), conv(wl[1]), conv(wl[2])],
    }
}

/// Inspects EXIF/sensor metadata of a borrowed DNG or camera RAW byte slice without cloning.
///
/// # Errors
///
/// Returns an error string if neither `dng_io`, `rawloader`, nor fallback TIFF decoders can parse the buffer.
pub(crate) fn inspect_raw_dng_slice(dng_bytes: &[u8]) -> Result<RawMetadataInfo, String> {
    match decode_dng_xtrans_mosaic(dng_bytes) {
        Ok(Some(xt)) => return Ok(raw_metadata_from_xtrans_dng(&xt)),
        Ok(None) => {}
        Err(err) => return Err(format!("Failed to decode X-Trans DNG metadata: {err}")),
    }
    match decode_dng_linear_raw(dng_bytes) {
        Ok(Some(lr)) => return Ok(raw_metadata_from_linear_raw_dng(&lr)),
        Ok(None) => {}
        Err(err) => return Err(format!("Failed to decode LinearRaw DNG metadata: {err}")),
    }
    if let Some(linear_meta) = try_inspect_linear_raw_dng_metadata(dng_bytes, None) {
        return Ok(linear_meta);
    }
    match crate::pipeline::negative::decode_raw_image(dng_bytes) {
        Ok(raw_image) => raw_metadata_from_image(&raw_image).map_err(|e| e.to_string()),
        Err(raw_err) => {
            log::warn!(
                "inspect_raw_dng_bytes rawloader decode failed ({raw_err}); attempting fallback TIFF inspection"
            );
            inspect_tiff_metadata(dng_bytes).map_err(|tiff_err| {
                format!(
                    "Failed to parse RAW/DNG metadata: {raw_err}; fallback TIFF inspection failed: {tiff_err}"
                )
            })
        }
    }
}

pub(crate) fn inspect_tiff_metadata(bytes: &[u8]) -> Result<RawMetadataInfo, String> {
    if let Some(linear_meta) = try_inspect_linear_raw_dng_metadata(bytes, None) {
        return Ok(linear_meta);
    }
    if let Ok(mut decoder) = tiff::decoder::Decoder::new(Cursor::new(bytes))
        && let Ok((width, height)) = decoder.dimensions()
    {
        let make = decoder
            .get_tag_ascii_string(tiff::tags::Tag::Make)
            .unwrap_or_else(|_| "Generic".to_string());
        let model = decoder
            .get_tag_ascii_string(tiff::tags::Tag::Model)
            .unwrap_or_else(|_| "Linear / ProRAW DNG".to_string());

        return Ok(default_tiff_metadata(
            make,
            model,
            width,
            height,
            "Linear / RGB",
        ));
    }

    match img_meta::try_inspect_container(bytes) {
        Ok(header)
            if header.kind == img_meta::ContainerKind::Tiff
                && header.width > 0
                && header.height > 0 =>
        {
            let parsed_exif = match img_meta::try_parse_tiff_exif(bytes) {
                Ok(parsed) => Some(parsed),
                Err(err) => {
                    log::debug!("inspect_tiff_metadata EXIF parse skipped: {err}");
                    None
                }
            };
            let make = parsed_exif
                .as_ref()
                .and_then(|ex| ex.make.as_deref())
                .map(|s| s.trim_matches('"').trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("")
                .to_string();
            let model = parsed_exif
                .as_ref()
                .and_then(|ex| ex.model.as_deref())
                .map(|s| s.trim_matches('"').trim())
                .filter(|s| !s.is_empty())
                .unwrap_or("")
                .to_string();
            let tiff_meta = extract_dng_tiff_metadata(bytes);
            let detected_cfa = if tiff_meta.photometric == Some(DNG_PHOTOMETRIC_LINEAR_RAW) {
                CFA_PATTERN_LINEAR_RAW
            } else {
                ""
            };
            return Ok(default_tiff_metadata(
                make,
                model,
                header.width,
                header.height,
                detected_cfa,
            ));
        }
        Ok(header) => {
            log::debug!("inspect_tiff_metadata non-TIFF or zero-dim container skipped: {header:?}");
        }
        Err(err) => {
            log::debug!("inspect_tiff_metadata container header inspect skipped: {err}");
        }
    }

    let img = crate::capture::image_ops::load_image_from_memory_with_format_bounded(
        bytes,
        image::ImageFormat::Tiff,
    )
    .map_err(|e| format!("TIFF decode error: {e}"))?;
    Ok(default_tiff_metadata(
        "Generic".to_string(),
        "Linear / ProRAW DNG".to_string(),
        img.width(),
        img.height(),
        "Linear / RGB",
    ))
}

/// Sensor metadata of a decoded RAW image (white balance estimated when the file has none).
///
/// `width` / `height` are the DNG `ActiveArea` (the masked `crops` borders removed), i.e. the
/// mosaic the capture pipeline actually develops, so inspecting a negative reports the same size
/// as the metadata recorded when it was captured.
///
/// # Errors
///
/// Returns [`CaptureErrorKind::Decode`] if a dimension overflows `u32`.
pub(crate) fn raw_metadata_from_image(
    raw_image: &dng_io::RawImage,
) -> Result<RawMetadataInfo, CaptureError> {
    let to_u32 = |value: usize| {
        u32::try_from(value).map_err(|_| {
            CaptureError::new(
                CaptureErrorKind::Decode,
                format!("RAW dimension {value} overflows u32"),
            )
        })
    };
    let (active_width, active_height) = active_area_size(raw_image);
    let cfa_pattern = if crate::pipeline::cfa::xtrans_cfa_from_rawloader(&raw_image.cfa).is_some() {
        CFA_PATTERN_XTRANS_6X6.to_string()
    } else {
        raw_image.cfa.name.clone()
    };
    Ok(RawMetadataInfo {
        make: raw_image.make.clone(),
        model: raw_image.model.clone(),
        width: to_u32(active_width)?,
        height: to_u32(active_height)?,
        cfa_pattern,
        wb_coeffs: sanitize_or_estimate_wb_coeffs(raw_image),
        black_levels: raw_image.blacklevels.to_vec(),
        white_levels: raw_image.whitelevels.to_vec(),
    })
}

/// `ActiveArea` size of `raw_image`: its stored size minus the masked `crops`
/// (`[top, right, bottom, left]`) borders, falling back to the stored size when the borders are
/// absent or inconsistent (mirroring `crop_raw_image_to_active_area`).
fn active_area_size(raw_image: &dng_io::RawImage) -> (usize, usize) {
    let [top, right, bottom, left] = raw_image.crops;
    let width = raw_image
        .width
        .checked_sub(left)
        .and_then(|w| w.checked_sub(right))
        .filter(|&w| w > 0);
    let height = raw_image
        .height
        .checked_sub(top)
        .and_then(|h| h.checked_sub(bottom))
        .filter(|&h| h > 0);
    match (width, height) {
        (Some(w), Some(h)) => (w, h),
        _ => (raw_image.width, raw_image.height),
    }
}

// SAFETY-OF-CAST: u64 channel accumulator counts and sums are converted to f32 for WB ratio estimation.
#[expect(
    clippy::cast_precision_loss,
    reason = "u64 channel sums and pixel counts are converted to f32 for WB ratio estimation"
)]
pub(crate) fn sanitize_or_estimate_wb_coeffs(raw_image: &dng_io::RawImage) -> Vec<f32> {
    if raw_image.wb_coeffs.len() >= 3 {
        let r = raw_image.wb_coeffs[0];
        let g = raw_image.wb_coeffs[1];
        let b = raw_image.wb_coeffs[2];

        let is_finite_positive =
            r.is_finite() && g.is_finite() && b.is_finite() && r > 0.0 && g > 0.0 && b > 0.0;

        let is_uncalibrated = (r - 1.0).abs() < WB_EQUALITY_EPSILON
            && (g - 1.0).abs() < WB_EQUALITY_EPSILON
            && (b - 1.0).abs() < WB_EQUALITY_EPSILON
            || ((r - g).abs() < WB_EQUALITY_EPSILON && (b - g).abs() < WB_EQUALITY_EPSILON);

        if !is_finite_positive || is_uncalibrated {
            return DEFAULT_DAYLIGHT_WB_COEFFS.to_vec();
        }

        let r_mul = (r / g).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
        let b_mul = (b / g).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
        return vec![r_mul, 1.00, b_mul, 1.00];
    }

    if let dng_io::RawImageData::Integer(ref data) = raw_image.data
        && data.len() == raw_image.width * raw_image.height
        && !data.is_empty()
    {
        let mut sum_c = [0u64; 4];
        let mut cnt_c = [0u64; 4];
        for (idx, &sample) in data.iter().enumerate() {
            let y = idx / raw_image.width;
            let x = idx % raw_image.width;
            let ch = raw_image.cfa.color_at(y, x).min(3);
            sum_c[ch] += u64::from(sample);
            cnt_c[ch] += 1;
        }
        let r_mean = (sum_c[0] as f32 / (cnt_c[0].max(1) as f32)).max(1.0);
        let g_mean = (sum_c[1] as f32 / (cnt_c[1].max(1) as f32)).max(1.0);
        let b_mean = (sum_c[2] as f32 / (cnt_c[2].max(1) as f32)).max(1.0);
        let r_mul = (g_mean / r_mean).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
        let b_mul = (g_mean / b_mean).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
        let est_uncalibrated =
            (r_mul - 1.0).abs() < WB_EQUALITY_EPSILON && (b_mul - 1.0).abs() < WB_EQUALITY_EPSILON;
        if !est_uncalibrated {
            return vec![r_mul, 1.00, b_mul, 1.00];
        }
    }
    DEFAULT_DAYLIGHT_WB_COEFFS.to_vec()
}

pub(crate) fn export_dng_to_bytes_with_recipe(
    raw_bytes: &[u8],
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Result<Vec<u8>, String> {
    let effective_stock = stock_id.or(recipe.film_stock);
    let xmp = build_recipe_xmp_packet(recipe, effective_stock).map_err(|e| e.to_string())?;
    let options = DngExportOptions {
        xmp_packet: Some(xmp.into_bytes()),
        ..DngExportOptions::default()
    };
    let mut cursor = Cursor::new(Vec::new());
    export_dng_with_options(
        &mut cursor,
        raw_bytes,
        PixelSize { width, height },
        &options,
    )
    .map_err(|e| e.to_string())?;
    Ok(cursor.into_inner())
}

pub(crate) fn stamp_recipe_xmp_into_dng_bytes(
    mut dng_bytes: Vec<u8>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
) -> Vec<u8> {
    if !crate::pipeline::dng::xmp_update::is_true_adobe_dng(&dng_bytes) {
        return dng_bytes;
    }
    let effective_stock = stock_id.or(recipe.film_stock);
    let xmp = match build_recipe_xmp_packet(recipe, effective_stock) {
        Ok(packet) => packet,
        Err(err) => {
            log::warn!("Failed building DNG XMP packet: {err}");
            return dng_bytes;
        }
    };
    if extract_tiff_ifd0_xmp_slice(&dng_bytes) == Some(xmp.as_bytes()) {
        return dng_bytes;
    }
    if let Err(err) = embed_or_update_dng_xmp_in_place(&mut dng_bytes, xmp.as_bytes()) {
        log::debug!("Skipping DNG XMP update on non-updatable RAW container: {err}");
    }
    dng_bytes
}

/// Recipe, GPS, and capture timestamp stamped into a staged source DNG.
pub(crate) struct StagedDngStamp<'a> {
    pub(crate) recipe: &'a FilmRecipe,
    pub(crate) stock_id: Option<FilmStockId>,
    pub(crate) gps: Option<&'a GpsCoordinates>,
    pub(crate) capture_time: Option<CaptureTimestamp>,
}

/// Finalizes a staged source DNG after development: stamps the recipe XMP (in place when it
/// fits), aligns the capture timestamp tags with the delivered photo, and losslessly archives an
/// uncompressed (`Compression = 1`) negative with DNG 1.4 Deflate + horizontal prediction,
/// writing the result atomically. Failures are logged and leave the original file untouched.
pub(crate) fn finalize_staged_dng_file(
    input_path: &Path,
    stamp: &StagedDngStamp<'_>,
) -> Option<ArchivalDngReport> {
    let is_dng_ext = input_path
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case(DNG_EXTENSION_STR));
    let writable = fs::metadata(input_path).map_or_else(
        |err| {
            log::debug!("staged DNG finalize skipped (metadata read failed): {err}");
            false
        },
        |meta| meta.is_file() && !meta.permissions().readonly(),
    );
    if !is_dng_ext || !writable {
        return None;
    }
    let mut dng_bytes = match fs::read(input_path) {
        Ok(bytes) => bytes,
        Err(err) => {
            log::debug!("staged DNG finalize skipped (file read failed): {err}");
            return None;
        }
    };
    if !crate::pipeline::dng::xmp_update::is_true_adobe_dng(&dng_bytes) {
        return None;
    }
    let original_len = dng_bytes.len();
    let xmp_changed =
        stamp_recipe_xmp_in_place(&mut dng_bytes, stamp.recipe, stamp.stock_id, stamp.gps);
    let archived = match finalize_archival_dng_bytes_with_gps(
        &dng_bytes,
        stamp.capture_time,
        stamp.gps.copied(),
    ) {
        Ok(archived) => archived,
        Err(err) => {
            log::warn!("staged DNG archival compression skipped: {err}");
            return None;
        }
    };
    let report = ArchivalDngReport {
        outcome: archived.outcome,
        original_bytes: u64::try_from(original_len).unwrap_or(u64::MAX),
        archived_bytes: u64::try_from(archived.bytes.len()).unwrap_or(u64::MAX),
    };
    if (xmp_changed || matches!(archived.bytes, Cow::Owned(_)))
        && let Err(err) = write_file_atomically(input_path, &archived.bytes)
    {
        log::warn!("staged DNG finalize write skipped: {err}");
        return None;
    }
    Some(report)
}

/// Writes the recipe XMP into IFD0 of `dng_bytes`, returning `true` when the bytes changed.
fn stamp_recipe_xmp_in_place(
    dng_bytes: &mut Vec<u8>,
    recipe: &FilmRecipe,
    stock_id: Option<FilmStockId>,
    gps: Option<&GpsCoordinates>,
) -> bool {
    let effective_stock = stock_id.or(recipe.film_stock);
    let xmp = match build_recipe_xmp_packet_with_gps(recipe, effective_stock, gps) {
        Ok(packet) => packet,
        Err(err) => {
            log::warn!("DNG XMP packet serialization failed: {err}");
            return false;
        }
    };
    if extract_tiff_ifd0_xmp_slice(dng_bytes) == Some(xmp.as_bytes()) {
        return false;
    }
    match embed_or_update_dng_xmp_in_place(dng_bytes, xmp.as_bytes()) {
        Ok(()) => true,
        Err(err) => {
            log::debug!("DNG XMP IFD0 update skipped: {err}");
            false
        }
    }
}
