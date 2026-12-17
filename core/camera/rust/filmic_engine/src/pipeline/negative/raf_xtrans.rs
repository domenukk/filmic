//! Camera-native Fujifilm `.RAF` (`b"FUJIFILMCCD-RAW "`) and `6×6` X-Trans decoder,
//! preserving pre-crop optical-black read-noise variance, modulo-6 active-area CFA phase shifts,
//! embedded RAF JPEG EXIF ISO/orientation, `AsShot` white balance, and `Rec.2020 (D65)` matrices.

use dng_io::{RawImage, RawImageData};
#[cfg(not(target_arch = "wasm32"))]
use rayon::prelude::*;

use super::scene_linear::crop_raw_image_to_active_area_with_noise_policy;
use crate::{
    capture::error::{CaptureError, CaptureErrorKind},
    constants::RGB_CHANNELS,
    pipeline::{
        cfa::{CfaColor, xtrans_pattern_from_rawloader},
        dng_opcode::{DngNoiseModel, enrich_dng_calibration_full},
    },
    recipe::FilmRecipe,
};

/// 16-byte Fujifilm `.RAF` container magic signature at file offset `0`.
pub const FUJI_RAF_MAGIC: &[u8; 16] = b"FUJIFILMCCD-RAW ";
const RAF_JPEG_OFFSET_POS: usize = 84;
const RAF_JPEG_LEN_POS: usize = 88;
const RAF_DEFAULT_BITS_PER_SAMPLE: u16 = 14;
const TIFF_UINT_SAMPLE_FORMAT: u16 = 1;
const MIN_PEDESTAL_DENOM: f32 = 1.0e-4;

/// Returns `true` when any of the 3 `Bayer Calibration` controls (`black_level`, `dpc_threshold`,
/// `gic_threshold`) deviates from its default recipe setting.
#[must_use]
pub fn has_custom_raw_sensor_calibration(recipe: &FilmRecipe) -> bool {
    use raw_develop::constants::{
        DEFAULT_RAW_BLACK_PEDESTAL, DEFAULT_RAW_DPC_THRESHOLD, DEFAULT_RAW_GIC_THRESHOLD,
        RAW_SENSOR_CAL_EPSILON,
    };
    let bl = if recipe.black_level.is_finite() {
        recipe.black_level.max(0.0)
    } else {
        DEFAULT_RAW_BLACK_PEDESTAL
    };
    let dpc = if recipe.dpc_threshold.is_finite() {
        recipe.dpc_threshold
    } else {
        DEFAULT_RAW_DPC_THRESHOLD
    };
    let gic = if recipe.gic_threshold.is_finite() {
        recipe.gic_threshold
    } else {
        DEFAULT_RAW_GIC_THRESHOLD
    };
    bl > RAW_SENSOR_CAL_EPSILON
        || (dpc - DEFAULT_RAW_DPC_THRESHOLD).abs() > RAW_SENSOR_CAL_EPSILON
        || (gic - DEFAULT_RAW_GIC_THRESHOLD).abs() > RAW_SENSOR_CAL_EPSILON
}

/// Applies a fine pre-WB sensor black-level pedestal offset (`0.0..=MAX_RAW_BLACK_PEDESTAL`) in
/// place to a white-balanced linear `f32` X-Trans CFA buffer. Strict `0-ULP` no-op at `<= 0.0`.
pub fn apply_xtrans_black_pedestal_in_place(
    cfa_f32: &mut [f32],
    (width, height): (usize, usize),
    cfa: dng_io::XTransCfaPattern,
    wb_gains: [f32; RGB_CHANNELS],
    black_pedestal: f32,
) {
    if !black_pedestal.is_finite() || black_pedestal <= 0.0 || width == 0 || height == 0 {
        return;
    }
    let ped = black_pedestal.min(raw_develop::constants::MAX_RAW_BLACK_PEDESTAL);
    let inv_span = 1.0 / (1.0 - ped).max(MIN_PEDESTAL_DENOM);
    let wb_ped = wb_gains.map(|w| ped * w);
    for (row_idx, row) in cfa_f32.chunks_exact_mut(width).take(height).enumerate() {
        let ry = u32::try_from(row_idx).unwrap_or(0);
        for (col_idx, sample) in row.iter_mut().enumerate() {
            let rx = u32::try_from(col_idx).unwrap_or(0);
            let ch = match cfa.color_at(ry, rx) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            *sample = (*sample - wb_ped[ch]) * inv_span;
        }
    }
}

/// Applies a fine pre-WB sensor black-level pedestal offset (`0.0..=MAX_RAW_BLACK_PEDESTAL`) in
/// place to a pre-normalized (`[0, 1]` before WB) `f32` Bayer CFA buffer. Strict `0-ULP` no-op at `<= 0.0`.
pub(super) fn apply_prenorm_bayer_black_pedestal_in_place(
    cfa_f32: &mut [f32],
    black_pedestal: f32,
) {
    if !black_pedestal.is_finite() || black_pedestal <= 0.0 {
        return;
    }
    let ped = black_pedestal.min(raw_develop::constants::MAX_RAW_BLACK_PEDESTAL);
    let inv_span = 1.0 / (1.0 - ped).max(MIN_PEDESTAL_DENOM);
    for sample in cfa_f32.iter_mut() {
        *sample = (*sample - ped) * inv_span;
    }
}

fn extract_raf_or_tiff_iso(bytes: &[u8]) -> Option<u32> {
    let (_, iso) = dng_io::extract_dng_noise_and_iso(bytes);
    if iso.is_some() {
        return iso;
    }
    if bytes.starts_with(FUJI_RAF_MAGIC)
        && let (Some(off_b), Some(len_b)) = (
            bytes.get(RAF_JPEG_OFFSET_POS..RAF_JPEG_OFFSET_POS + 4),
            bytes.get(RAF_JPEG_LEN_POS..RAF_JPEG_LEN_POS + 4),
        )
    {
        let off = u32::from_be_bytes([off_b[0], off_b[1], off_b[2], off_b[3]]) as usize;
        let len = u32::from_be_bytes([len_b[0], len_b[1], len_b[2], len_b[3]]) as usize;
        if let Some(jpg) = off.checked_add(len).and_then(|end| bytes.get(off..end)) {
            return img_meta::inspect_exif(jpg).iso.filter(|&v| v > 0);
        }
    }
    None
}

/// Converts a `rawloader::RawImage` carrying a `6×6` Fujifilm X-Trans CFA (such as a camera-native
/// `.RAF` file) into a scene-linear white-balanced [`dng_io::DecodedDngXTransMosaic`] plus its
/// pre-crop empirical [`DngNoiseModel`] (optical-black margin variance + intra-block shot fit).
fn linearize_xtrans_u16_samples(
    samples: &[u16],
    (width, count): (usize, usize),
    cfa: dng_io::XTransCfaPattern,
    (blacks_rgb, whites_rgb): ([f32; RGB_CHANNELS], [f32; RGB_CHANNELS]),
    wb_gains: [f32; RGB_CHANNELS],
) -> Vec<f32> {
    let scales: [f32; RGB_CHANNELS] =
        std::array::from_fn(|c| wb_gains[c] / (whites_rgb[c] - blacks_rgb[c]).max(1.0));
    let mut cfa_f32 = vec![0.0_f32; count];
    let fill_row = |(y, row): (usize, &mut [f32])| {
        let ry = u32::try_from(y).unwrap_or(0);
        let src = &samples[y * width..(y + 1) * width];
        for (x, (dst, &raw_u16)) in row.iter_mut().zip(src).enumerate() {
            let rx = u32::try_from(x).unwrap_or(0);
            let ch = match cfa.color_at(ry, rx) {
                CfaColor::Red => 0,
                CfaColor::Green => 1,
                CfaColor::Blue => 2,
            };
            *dst = (f32::from(raw_u16) - blacks_rgb[ch]) * scales[ch];
        }
    };
    #[cfg(not(target_arch = "wasm32"))]
    cfa_f32
        .par_chunks_exact_mut(width)
        .enumerate()
        .for_each(fill_row);
    #[cfg(target_arch = "wasm32")]
    cfa_f32
        .chunks_exact_mut(width)
        .enumerate()
        .for_each(fill_row);
    cfa_f32
}

struct PreCropXTransLevels {
    blacks: [f32; RGB_CHANNELS],
    whites: [f32; RGB_CHANNELS],
    optical_black: Option<[f32; RGB_CHANNELS]>,
}

fn measure_pre_crop_xtrans_levels_and_ob(
    image: &RawImage,
    pre_crop_cfa: dng_io::XTransCfaPattern,
) -> Result<PreCropXTransLevels, CaptureError> {
    let blacks = [
        f32::from(image.blacklevels[0]),
        f32::from(image.blacklevels[1]),
        f32::from(image.blacklevels[2]),
    ];
    let whites = [
        f32::from(image.whitelevels[0]),
        f32::from(image.whitelevels[1]),
        f32::from(image.whitelevels[2]),
    ];
    let RawImageData::Integer(ref uncropped) = image.data else {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            "floating-point rawloader X-Trans images are not supported",
        ));
    };
    let optical_black = DngNoiseModel::measure_xtrans_optical_black_u16(
        uncropped,
        (image.width, image.height),
        image.crops,
        pre_crop_cfa,
        (blacks, whites),
    );
    Ok(PreCropXTransLevels {
        blacks,
        whites,
        optical_black,
    })
}

fn resolve_raf_xtrans_noise(
    bytes: &[u8],
    (cfa_f32, dims, cfa): (&[f32], (usize, usize), dng_io::XTransCfaPattern),
    wb_gains: [f32; RGB_CHANNELS],
    (make, model, ob_b_rgb, fallback_iso): (&str, &str, Option<[f32; RGB_CHANNELS]>, u32),
) -> DngNoiseModel {
    let eff_iso = extract_raf_or_tiff_iso(bytes).unwrap_or(fallback_iso);
    super::lookup_cached_camera_noise_profile_logged(make, model, eff_iso).map_or_else(
        || {
            DngNoiseModel::estimate_from_unprofiled_xtrans_f32_with_ob(
                cfa_f32, dims, cfa, wb_gains, ob_b_rgb, eff_iso,
            )
        },
        |profile| profile.to_noise_model().with_wb_gains(wb_gains),
    )
}

/// # Errors
///
/// Returns [`CaptureError`] if `image` is not single-component `u16` `6×6` X-Trans or has invalid geometry.
pub fn decode_rawloader_xtrans_image(
    bytes: &[u8],
    mut image: RawImage,
    fallback_iso: u32,
) -> Result<(dng_io::DecodedDngXTransMosaic, DngNoiseModel), CaptureError> {
    if image.cpp != 1 {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            format!("X-Trans RAW expected cpp=1, got {}", image.cpp),
        ));
    }
    let pre_crop_cfa = xtrans_pattern_from_rawloader(&image.cfa).ok_or_else(|| {
        CaptureError::new(
            CaptureErrorKind::UnsupportedCfa,
            format!(
                "CFA '{}' ({}x{}) is not a valid 6x6 Fujifilm X-Trans pattern",
                image.cfa.name, image.cfa.width, image.cfa.height
            ),
        )
    })?;
    let PreCropXTransLevels {
        blacks: blacks_rgb,
        whites: whites_rgb,
        optical_black: ob_b_rgb,
    } = measure_pre_crop_xtrans_levels_and_ob(&image, pre_crop_cfa)?;

    let (mut metadata, calibration) = enrich_dng_calibration_full(bytes, &mut image);
    crop_raw_image_to_active_area_with_noise_policy(&mut image, &mut metadata.opcodes, false);
    let cfa = xtrans_pattern_from_rawloader(&image.cfa).unwrap_or(pre_crop_cfa);
    let (Ok(w_u32), Ok(h_u32)) = (u32::try_from(image.width), u32::try_from(image.height)) else {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "X-Trans RAW dimensions overflow u32",
        ));
    };
    let count = image
        .width
        .checked_mul(image.height)
        .filter(|&n| n > 0)
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::InvalidInput,
                "empty X-Trans RAW active area",
            )
        })?;
    let RawImageData::Integer(samples) = image.data else {
        return Err(CaptureError::new(
            CaptureErrorKind::UnsupportedFormat,
            "expected integer X-Trans RAW samples",
        ));
    };
    if samples.len() < count {
        return Err(CaptureError::new(
            CaptureErrorKind::Decode,
            format!(
                "X-Trans sample buffer shorter than active area ({} < {count})",
                samples.len()
            ),
        ));
    }

    let cfa_f32 = linearize_xtrans_u16_samples(
        &samples,
        (image.width, count),
        cfa,
        (blacks_rgb, whites_rgb),
        calibration.wb_gains,
    );
    let make = metadata
        .make
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&image.clean_make);
    let model = metadata
        .model
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&image.clean_model);
    let resolved_noise = resolve_raf_xtrans_noise(
        bytes,
        (&cfa_f32, (image.width, image.height), cfa),
        calibration.wb_gains,
        (make, model, ob_b_rgb, fallback_iso),
    );
    let decoded = dng_io::DecodedDngXTransMosaic {
        size: dng_io::DngSize {
            width: w_u32,
            height: h_u32,
        },
        bits_per_sample: RAF_DEFAULT_BITS_PER_SAMPLE,
        sample_format: TIFF_UINT_SAMPLE_FORMAT,
        cfa,
        orientation: calibration.source_orientation,
        default_crop: None,
        samples: Vec::new(),
        cfa_f32,
        calibration,
        metadata,
        noise_model: Some(resolved_noise),
        masked_read_var_rgb: ob_b_rgb,
    };
    Ok((decoded, resolved_noise))
}

/// Decodes camera-native Fujifilm `.RAF` (`b"FUJIFILMCCD-RAW "`) `6×6` X-Trans files via
/// native `rawler` (or `rawloader` on `wasm32`), returning `None` for non-RAF containers or
/// Bayer-sensor Fujifilm `.RAF` files (such as GFX medium-format and X-A cameras, which route
/// through the Bayer scene-linear path).
#[must_use]
pub fn try_decode_rawloader_xtrans_bytes(
    bytes: &[u8],
    fallback_iso: u32,
) -> Option<Result<(dng_io::DecodedDngXTransMosaic, DngNoiseModel), CaptureError>> {
    if !bytes.starts_with(FUJI_RAF_MAGIC) {
        return None;
    }
    let raw = match super::decode_raw_image(bytes) {
        Ok(img) => img,
        Err(err) => return Some(Err(err)),
    };
    if raw.cpp != 1 || xtrans_pattern_from_rawloader(&raw.cfa).is_none() {
        return None;
    }
    Some(decode_rawloader_xtrans_image(bytes, raw, fallback_iso))
}
