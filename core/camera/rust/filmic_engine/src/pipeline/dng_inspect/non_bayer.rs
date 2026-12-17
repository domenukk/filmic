//! Inspection helpers for `6×6` Fujifilm X-Trans CFA and 3-channel `LinearRaw` DNG containers.

use dng_io::{
    DecodedDngLinearRaw, DecodedDngXTransMosaic, DngColorCalibration, DngError, DngErrorKind,
    DngRect, DngTiffMetadata, TIFF_SAMPLE_FORMAT_IEEEFP, decode_dng_linear_raw,
    decode_dng_xtrans_mosaic,
};

use super::{
    CFA_PATTERN_LINEAR_RAW, CFA_PATTERN_XTRANS_6X6, CFA_QUAD_LEN, DNG_CAMERA_MAKE,
    DNG_CAMERA_MODEL, DNG_DEFAULT_BIT_DEPTH, DNG_LINEAR_RAW_REPEAT_DIM, DNG_XTRANS_REPEAT_DIM,
    DngMetadataReport, ParsedTiffTags, RAW_CHANNEL_B, RAW_CHANNEL_G1, RAW_CHANNEL_G2,
    RAW_CHANNEL_R, RGB_CHANNELS, extract_known_tags, min_bits_for_white_levels,
    parse_exif_dng_fields, parse_tiff_tags,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::extract_recipe_from_photo_xmp,
        transform::{PixelRect, PixelSize, TiffOrientation},
    },
    constants::{CFA_U16_MAX_F32, WB_EQUALITY_EPSILON, WB_GAIN_MAX, WB_GAIN_MIN},
    pipeline::cfa::BayerCfa,
};

const MAX_UINT_BPS: u16 = 16;
const MIN_POSITIVE_GAIN: f32 = 1.0e-4;

fn map_dng_inspect_error(context: &str, err: &DngError) -> CaptureError {
    let kind = match err.kind {
        DngErrorKind::UnsupportedCfa => CaptureErrorKind::UnsupportedCfa,
        DngErrorKind::UnsupportedFormat => CaptureErrorKind::UnsupportedFormat,
        DngErrorKind::InvalidInput => CaptureErrorKind::InvalidInput,
        DngErrorKind::Io => CaptureErrorKind::Io,
        DngErrorKind::Decode | DngErrorKind::Encode => CaptureErrorKind::Decode,
    };
    CaptureError::new(kind, format!("{context}: {}", err.detail))
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "clamped [0.0, 65535.0] rounded f32 level fits in u16"
)]
fn f32_level_to_u16(val: f32, scale: f32) -> u16 {
    (val * scale).clamp(0.0, CFA_U16_MAX_F32).round() as u16
}

fn default_white_and_scale(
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

fn wb_quad_and_neutral(
    calib: &DngColorCalibration,
    meta: &DngTiffMetadata,
) -> ([f32; CFA_QUAD_LEN], Option<[f32; RGB_CHANNELS]>) {
    let g_gain = calib.wb_gains[1].max(MIN_POSITIVE_GAIN);
    let r_mul = (calib.wb_gains[0] / g_gain).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
    let b_mul = (calib.wb_gains[2] / g_gain).clamp(WB_GAIN_MIN, WB_GAIN_MAX);
    let mut quad = [1.0_f32; CFA_QUAD_LEN];
    quad[RAW_CHANNEL_R] = r_mul;
    quad[RAW_CHANNEL_G1] = 1.0;
    quad[RAW_CHANNEL_B] = b_mul;
    quad[RAW_CHANNEL_G2] = 1.0;
    let asn = meta.calibration_input.as_shot_neutral.or_else(|| {
        let non_unit =
            (r_mul - 1.0).abs() > WB_EQUALITY_EPSILON || (b_mul - 1.0).abs() > WB_EQUALITY_EPSILON;
        non_unit.then_some([1.0 / r_mul, 1.0, 1.0 / b_mul])
    });
    (quad, asn)
}

fn convert_dng_crop(crop: Option<DngRect>, size: PixelSize) -> Option<PixelRect> {
    let r = crop?;
    let rect = PixelRect {
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    };
    (rect.fits_within(size) && rect.width > 0 && rect.height > 0).then_some(rect)
}

fn resolve_make_model(meta: &DngTiffMetadata) -> (String, String) {
    let clean = |opt: Option<&str>, fallback: &str| {
        opt.map(str::trim)
            .filter(|s| !s.is_empty())
            .map_or_else(|| fallback.to_string(), str::to_string)
    };
    (
        clean(meta.make.as_deref(), DNG_CAMERA_MAKE),
        clean(meta.model.as_deref(), DNG_CAMERA_MODEL),
    )
}

fn extract_embedded_recipe_name(bytes: &[u8]) -> Option<String> {
    match extract_recipe_from_photo_xmp(bytes) {
        Ok(recipe) => Some(recipe.name),
        Err(err) => {
            log::debug!("No embedded Filmic XMP recipe found in DNG: {err}");
            None
        }
    }
}

fn build_xtrans_report(
    xt: &DecodedDngXTransMosaic,
    bytes: &[u8],
    exif_parsed: Option<&ParsedTiffTags>,
) -> DngMetadataReport {
    let (width, height) = (xt.size.width, xt.size.height);
    let (_, _, dng_version, exif_crop) = parse_exif_dng_fields(exif_parsed, (width, height));
    let max_wl = xt
        .metadata
        .white_levels_f32
        .map(|w| w[0].max(w[1]).max(w[2]).max(w[3]));
    let (def_wl, scale) = default_white_and_scale(xt.bits_per_sample, xt.sample_format, max_wl);
    let blacks_f32 = xt.metadata.black_levels_f32.unwrap_or_else(|| {
        let first = xt.metadata.black_level_grid.first().copied().unwrap_or(0.0);
        [first; CFA_QUAD_LEN]
    });
    let whites_f32 = xt
        .metadata
        .white_levels_f32
        .unwrap_or([def_wl; CFA_QUAD_LEN]);
    let black_levels = blacks_f32.map(|v| f32_level_to_u16(v, scale));
    let white_levels = whites_f32.map(|v| f32_level_to_u16(v, scale));
    let bit_depth = if u32::from(xt.sample_format) == TIFF_SAMPLE_FORMAT_IEEEFP {
        xt.bits_per_sample.max(DNG_DEFAULT_BIT_DEPTH)
    } else {
        xt.bits_per_sample
            .max(min_bits_for_white_levels(white_levels))
    };
    let (make, model) = resolve_make_model(&xt.metadata);
    let (white_balance_gains, as_shot_neutral) = wb_quad_and_neutral(&xt.calibration, &xt.metadata);
    let default_crop = convert_dng_crop(xt.default_crop, PixelSize { width, height }).or(exif_crop);

    DngMetadataReport {
        make,
        model,
        dng_version,
        width,
        height,
        bit_depth,
        orientation: TiffOrientation::from(xt.orientation),
        cfa_layout: BayerCfa::Rggb,
        cfa_pattern: CFA_PATTERN_XTRANS_6X6.to_string(),
        cfa_repeat_dim: DNG_XTRANS_REPEAT_DIM,
        black_levels,
        white_levels,
        default_crop,
        as_shot_neutral,
        white_balance_gains,
        ifd_tags: extract_known_tags(exif_parsed),
        embedded_recipe_name: extract_embedded_recipe_name(bytes),
    }
}

fn build_linear_raw_report(
    lr: &DecodedDngLinearRaw,
    bytes: &[u8],
    exif_parsed: Option<&ParsedTiffTags>,
) -> DngMetadataReport {
    let (width, height) = (lr.size.width, lr.size.height);
    let (_, _, dng_version, exif_crop) = parse_exif_dng_fields(exif_parsed, (width, height));
    let max_wl = lr
        .metadata
        .white_levels_rgb
        .map(|w| w[0].max(w[1]).max(w[2]));
    let (def_wl, scale) = default_white_and_scale(lr.bits_per_sample, lr.sample_format, max_wl);
    let bl_rgb = lr.metadata.black_levels_rgb.unwrap_or([0.0; RGB_CHANNELS]);
    let wl_rgb = lr
        .metadata
        .white_levels_rgb
        .unwrap_or([def_wl; RGB_CHANNELS]);
    let mut black_levels = [0_u16; CFA_QUAD_LEN];
    black_levels[RAW_CHANNEL_R] = f32_level_to_u16(bl_rgb[0], scale);
    black_levels[RAW_CHANNEL_G1] = f32_level_to_u16(bl_rgb[1], scale);
    black_levels[RAW_CHANNEL_B] = f32_level_to_u16(bl_rgb[2], scale);
    black_levels[RAW_CHANNEL_G2] = f32_level_to_u16(bl_rgb[1], scale);
    let mut white_levels = [0_u16; CFA_QUAD_LEN];
    white_levels[RAW_CHANNEL_R] = f32_level_to_u16(wl_rgb[0], scale);
    white_levels[RAW_CHANNEL_G1] = f32_level_to_u16(wl_rgb[1], scale);
    white_levels[RAW_CHANNEL_B] = f32_level_to_u16(wl_rgb[2], scale);
    white_levels[RAW_CHANNEL_G2] = f32_level_to_u16(wl_rgb[1], scale);
    let bit_depth = if u32::from(lr.sample_format) == TIFF_SAMPLE_FORMAT_IEEEFP {
        lr.bits_per_sample.max(DNG_DEFAULT_BIT_DEPTH)
    } else {
        lr.bits_per_sample
            .max(min_bits_for_white_levels(white_levels))
    };
    let (make, model) = resolve_make_model(&lr.metadata);
    let (white_balance_gains, as_shot_neutral) = wb_quad_and_neutral(&lr.calibration, &lr.metadata);
    let default_crop = convert_dng_crop(lr.default_crop, PixelSize { width, height }).or(exif_crop);

    DngMetadataReport {
        make,
        model,
        dng_version,
        width,
        height,
        bit_depth,
        orientation: TiffOrientation::from(lr.orientation),
        cfa_layout: BayerCfa::Rggb,
        cfa_pattern: CFA_PATTERN_LINEAR_RAW.to_string(),
        cfa_repeat_dim: DNG_LINEAR_RAW_REPEAT_DIM,
        black_levels,
        white_levels,
        default_crop,
        as_shot_neutral,
        white_balance_gains,
        ifd_tags: extract_known_tags(exif_parsed),
        embedded_recipe_name: extract_embedded_recipe_name(bytes),
    }
}

pub(super) fn try_inspect_non_bayer_dng(
    bytes: &[u8],
) -> Result<Option<DngMetadataReport>, CaptureError> {
    if let Some(xt) = decode_dng_xtrans_mosaic(bytes)
        .map_err(|err| map_dng_inspect_error("DNG X-Trans decode failed", &err))?
    {
        let exif_parsed = parse_tiff_tags(bytes);
        return Ok(Some(build_xtrans_report(&xt, bytes, exif_parsed.as_ref())));
    }
    if let Some(lr) = decode_dng_linear_raw(bytes)
        .map_err(|err| map_dng_inspect_error("DNG LinearRaw decode failed", &err))?
    {
        let exif_parsed = parse_tiff_tags(bytes);
        return Ok(Some(build_linear_raw_report(
            &lr,
            bytes,
            exif_parsed.as_ref(),
        )));
    }
    Ok(None)
}
