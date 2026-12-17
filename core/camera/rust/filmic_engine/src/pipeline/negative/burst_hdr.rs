//! Linear `f32` Bayer CFA streaming burst & exposure-bracket HDR fusion adapter over
//! [`raw_develop`], preserving embedded radiometric exposure, DNG `Orientation`, variance-weighted
//! `NoiseProfile`, and unclipped `> 1.0` radiometric highlight headroom.

use std::{borrow::Cow, io::Cursor, sync::Arc};

use dng_io::{TIFF_COMPRESSION_JPEG_XL, TIFF_COMPRESSION_JPEG_XL_LEGACY};
pub use raw_develop::{
    BurstExposureSchedule, FrameRadiometricExposure, LinearBurstFrame, StreamingLinearBurstMerger,
    WarpedSameColorCfa, merge_linear_cfa_burst, plan_burst_exposure_schedule,
    resample_same_color_cfa_subgrid, resample_same_color_cfa_subgrid_into,
    wiener_ghost_rejection_weight,
};

use super::{
    RawMosaic, SceneLinearRawPayload, decode_dng_mosaic_for_burst_stream,
    extract_dng_tiff_orientation, quantize_linear_cfa_f32_to_u16_simd,
};
use crate::{
    capture::{
        error::{CaptureError, CaptureErrorKind},
        exif_xmp::{PhotoExifMetadata, overlay_tiff_capture_exif},
        transform::{PixelSize, TiffOrientation},
    },
    pipeline::{
        cfa::BayerCfa,
        dng::{
            DngExportOptions, export_dng_with_options, export_hdr_float16_dng,
            export_mosaic_dng_jxl17,
        },
        dng_opcode::{
            DngCalibrationInput, DngColorCalibration, DngNoiseModel, DngRadiometricExposure,
            extract_dng_tiff_metadata, extract_optional_dng_noise_model,
            solve_dng_color_calibration,
        },
    },
};

const DEFAULT_RADIOMETRIC_ISO: f32 = 100.0;
const DEFAULT_RADIOMETRIC_EXPOSURE_S: f32 = 1.0 / 60.0;
const DEFAULT_RADIOMETRIC_F_NUMBER: f32 = 1.8;
const INV_U16_MAX_F32: f32 = 1.0 / 65_535.0;
/// Normalized peak target below the `0.985` Opposed-HLRecon onset so reloaded 16-bit HDR DNGs
/// neither clip `> 1.0` highlights nor trigger synthetic highlight reconstruction on unclipped peaks.
const HDR_U16_TARGET_PEAK: f32 = 0.98;
const SRATIONAL_EV_STEP: f32 = 10_000.0;
/// Radiometric highlight headroom threshold (EV stops above `1.0`) beyond which 16-bit integer
/// `BaselineExposure` scaling loses more than 4 stops of shadow precision and burst archival
/// automatically upgrades to lossless IEEE 754 `f16` (`SampleFormat = 3`, `Predictor = 3`).
pub const HDR_FLOAT16_HEADROOM_THRESHOLD_EV: f32 = 4.0;

const TIFF_TAG_NEW_SUBFILE_TYPE: u16 = 0x00FE;
const TIFF_TAG_COMPRESSION: u16 = 0x0103;
const TIFF_TAG_PHOTOMETRIC: u16 = 0x0106;
const TIFF_TAG_SUB_IFDS: u16 = 0x014A;
const TIFF_PHOTOMETRIC_CFA: u32 = 32_803;
const TIFF_TYPE_SHORT: u16 = 3;
const TIFF_TYPE_LONG: u16 = 4;
const TIFF_TYPE_IFD: u16 = 13;
const MAX_INSPECT_IFDS: usize = 16;

/// Decoded [`RawMosaic`] paired with its [`FrameRadiometricExposure`] for burst / HDR fusion.
#[derive(Debug, Clone)]
pub struct BurstMergeFrame {
    /// Calibrated Bayer mosaic carrying unbounded `f32` `scene_linear` CFA.
    pub mosaic: RawMosaic,
    /// Radiometric `ISO * t / N^2` exposure parameters extracted from DNG EXIF metadata.
    pub exposure: FrameRadiometricExposure,
}

#[inline]
pub(super) const fn to_embedded_exposure(exp: FrameRadiometricExposure) -> DngRadiometricExposure {
    DngRadiometricExposure {
        iso: exp.iso,
        exposure_time_s: exp.exposure_time_s,
        f_number: exp.f_number,
    }
}

/// Resolves the radiometric exposure embedded directly on `mosaic.scene_linear` (zero global caches).
pub(super) fn resolve_mosaic_radiometric_exposure(mosaic: &RawMosaic) -> FrameRadiometricExposure {
    if let Some(ref sl) = mosaic.scene_linear {
        if let Some(exp) = sl.radiometric_exposure() {
            return FrameRadiometricExposure {
                iso: exp.iso,
                exposure_time_s: exp.exposure_time_s,
                f_number: exp.f_number,
                baseline_exposure_gain: sl.calibration.baseline_exposure_gain,
            };
        }
        return FrameRadiometricExposure {
            iso: mosaic
                .dng_noise
                .map_or(DEFAULT_RADIOMETRIC_ISO, |nm| nm.iso_norm * 100.0),
            exposure_time_s: DEFAULT_RADIOMETRIC_EXPOSURE_S,
            f_number: DEFAULT_RADIOMETRIC_F_NUMBER,
            baseline_exposure_gain: sl.calibration.baseline_exposure_gain,
        };
    }
    FrameRadiometricExposure {
        iso: mosaic
            .dng_noise
            .map_or(DEFAULT_RADIOMETRIC_ISO, |nm| nm.iso_norm * 100.0),
        ..FrameRadiometricExposure::default()
    }
}

/// Extracts [`FrameRadiometricExposure`] (`ISO * t / N^2` and `BaselineExposure`) from DNG bytes.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "positive EXIF rational exposure time and f-number fit cleanly in f32"
)]
pub fn extract_dng_radiometric_exposure(
    bytes: &[u8],
    baseline_exposure_gain: f32,
    dng_noise: Option<DngNoiseModel>,
) -> FrameRadiometricExposure {
    let mut meta = PhotoExifMetadata::default();
    let found_exif = overlay_tiff_capture_exif(bytes, &mut meta);
    let exposure_time_s = if found_exif && meta.exposure_time_num > 0 && meta.exposure_time_den > 0
    {
        (f64::from(meta.exposure_time_num) / f64::from(meta.exposure_time_den)) as f32
    } else {
        DEFAULT_RADIOMETRIC_EXPOSURE_S
    };
    let f_number = meta
        .f_number
        .filter(|&(n, d)| n > 0 && d > 0)
        .map_or(DEFAULT_RADIOMETRIC_F_NUMBER, |(n, d)| {
            (f64::from(n) / f64::from(d)) as f32
        });
    let iso = if found_exif && meta.iso_speed > 0 {
        f32::from(meta.iso_speed)
    } else {
        dng_noise.map_or(DEFAULT_RADIOMETRIC_ISO, |nm| nm.iso_norm * 100.0)
    };
    FrameRadiometricExposure {
        iso,
        exposure_time_s,
        f_number,
        baseline_exposure_gain,
    }
}

fn inspect_dng_header_exposure(bytes: &[u8]) -> FrameRadiometricExposure {
    let tiff_meta = extract_dng_tiff_metadata(bytes);
    let cal = solve_dng_color_calibration(&tiff_meta.calibration_input);
    let noise = extract_optional_dng_noise_model(bytes);
    extract_dng_radiometric_exposure(bytes, cal.baseline_exposure_gain, noise)
}

fn extract_linear_cfa_cow(mosaic: &RawMosaic) -> Cow<'_, [f32]> {
    if let Some(ref sl) = mosaic.scene_linear {
        return Cow::Borrowed(&sl.cfa_f32);
    }
    Cow::Owned(
        mosaic
            .samples
            .iter()
            .map(|&s| f32::from(s) * INV_U16_MAX_F32)
            .collect(),
    )
}

fn frame_sample_len(mosaic: &RawMosaic) -> usize {
    mosaic
        .scene_linear
        .as_ref()
        .map_or(mosaic.samples.len(), |sl| sl.cfa_f32.len())
}

fn validate_burst_geometry(
    frames: &[BurstMergeFrame],
) -> Result<(PixelSize, BayerCfa, usize), CaptureError> {
    let first = frames
        .first()
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::InvalidInput, "burst is empty"))?;
    let (target_size, target_cfa) = (first.mosaic.size, first.mosaic.cfa);
    if target_size.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            format!("burst mosaic has empty dimensions {target_size:?}"),
        ));
    }
    for (idx, item) in frames.iter().enumerate().skip(1) {
        if item.mosaic.size != target_size {
            return Err(CaptureError::new(
                CaptureErrorKind::DimensionMismatch,
                format!(
                    "frame {idx} is {:?}, frame 0 is {target_size:?}",
                    item.mosaic.size
                ),
            ));
        }
        if item.mosaic.cfa != target_cfa {
            return Err(CaptureError::new(
                CaptureErrorKind::CfaMismatch,
                format!(
                    "frame {idx} is {:?}, frame 0 is {target_cfa:?}",
                    item.mosaic.cfa
                ),
            ));
        }
    }
    let count = (target_size.width as usize)
        .checked_mul(target_size.height as usize)
        .ok_or_else(|| {
            CaptureError::new(
                CaptureErrorKind::Develop,
                "burst mosaic dimensions overflow",
            )
        })?;
    for (idx, item) in frames.iter().enumerate() {
        let len = frame_sample_len(&item.mosaic);
        if len < count {
            return Err(CaptureError::new(
                CaptureErrorKind::InvalidInput,
                format!("frame {idx} samples len {len} < {count}"),
            ));
        }
    }
    Ok((target_size, target_cfa, count))
}

/// Quantizes `cfa_f32` into 16-bit DNG storage samples while preserving any `> 1.0` HDR highlight
/// headroom via an exact positive `hdr_headroom_ev` (`BaselineExposure`) scale factor.
pub(super) fn quantize_hdr_cfa_f32_to_u16_with_headroom(
    cfa_f32: &[f32],
    baseline_exposure_gain: f32,
) -> (Vec<u16>, f32) {
    let base_gain = if baseline_exposure_gain.is_finite() && baseline_exposure_gain > 0.0 {
        baseline_exposure_gain
    } else {
        1.0
    };
    let peak = cfa_f32
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0_f32, f32::max);
    let eff_peak = peak * base_gain;
    if eff_peak <= 1.0 {
        return (quantize_linear_cfa_f32_to_u16_simd(cfa_f32, base_gain), 0.0);
    }
    let raw_ev = (eff_peak / HDR_U16_TARGET_PEAK).log2().clamp(0.0, 12.0);
    let hdr_headroom_ev = (raw_ev * SRATIONAL_EV_STEP).ceil() / SRATIONAL_EV_STEP;
    let inv_headroom = 2.0_f32.powf(-hdr_headroom_ev);
    let samples = quantize_linear_cfa_f32_to_u16_simd(cfa_f32, base_gain * inv_headroom);
    (samples, hdr_headroom_ev)
}

fn finalize_merged_mosaic(
    (target_size, target_cfa): (PixelSize, BayerCfa),
    merged: raw_develop::MergedLinearBurst,
    ref_mosaic: &RawMosaic,
    ref_exposure: FrameRadiometricExposure,
) -> RawMosaic {
    let mut calib: DngColorCalibration = ref_mosaic.scene_linear.as_ref().map_or_else(
        || solve_dng_color_calibration(&DngCalibrationInput::default()),
        |sl| sl.calibration,
    );
    calib.radiometric_exposure = Some(to_embedded_exposure(ref_exposure));
    let (samples, hdr_headroom_ev) =
        quantize_hdr_cfa_f32_to_u16_with_headroom(&merged.cfa_f32, calib.baseline_exposure_gain);
    calib.hdr_headroom_ev = hdr_headroom_ev;
    let opcode_list_3 = ref_mosaic
        .scene_linear
        .as_ref()
        .map_or_else(Vec::new, |sl| sl.opcode_list_3.clone());
    let attach_sl =
        ref_mosaic.scene_linear.is_some() || merged.is_hdr_bracket || hdr_headroom_ev > 0.0;
    RawMosaic {
        size: target_size,
        cfa: target_cfa,
        samples,
        dng_noise: merged.merged_noise,
        scene_linear: if attach_sl {
            Some(Arc::new(SceneLinearRawPayload {
                cfa_f32: merged.cfa_f32,
                calibration: calib,
                opcode_list_3,
            }))
        } else {
            None
        },
    }
}

/// Merges `frames` in linear `f32` CFA space via [`raw_develop::merge_linear_cfa_burst`].
///
/// # Errors
///
/// Returns [`CaptureErrorKind::InvalidInput`] for an empty burst and
/// [`CaptureErrorKind::DimensionMismatch`] / [`CaptureErrorKind::CfaMismatch`] on inhomogeneous frames.
pub fn merge_linear_cfa_burst_wiener_hdr(
    frames: &[BurstMergeFrame],
) -> Result<RawMosaic, CaptureError> {
    let (target_size, target_cfa, count) = validate_burst_geometry(frames)?;
    if frames.len() == 1 {
        let mut single = frames[0].mosaic.clone();
        if single.samples.len() < count
            && let Some(ref sl) = single.scene_linear
        {
            let (s, hr_ev) = quantize_hdr_cfa_f32_to_u16_with_headroom(
                &sl.cfa_f32,
                sl.calibration.baseline_exposure_gain,
            );
            single.samples = s;
            if hr_ev > 0.0 {
                let mut cal = sl.calibration;
                cal.hdr_headroom_ev = hr_ev;
                single.scene_linear = Some(Arc::new(SceneLinearRawPayload {
                    cfa_f32: sl.cfa_f32.clone(),
                    calibration: cal,
                    opcode_list_3: sl.opcode_list_3.clone(),
                }));
            }
        }
        return Ok(single);
    }
    let cfa_cows: Vec<Cow<'_, [f32]>> = frames
        .iter()
        .map(|f| extract_linear_cfa_cow(&f.mosaic))
        .collect();
    let linear_frames: Vec<LinearBurstFrame<'_>> = frames
        .iter()
        .zip(&cfa_cows)
        .map(|(item, cfa)| LinearBurstFrame {
            cfa_f32: &cfa[..count],
            wb_gains_rgb: item
                .mosaic
                .scene_linear
                .as_ref()
                .map_or([1.0, 1.0, 1.0], |sl| sl.calibration.wb_gains),
            noise_model: item.mosaic.dng_noise,
            exposure: item.exposure,
        })
        .collect();

    let merged = merge_linear_cfa_burst(
        &linear_frames,
        target_size.width,
        target_size.height,
        target_cfa,
    )
    .map_err(|err| CaptureError::new(CaptureErrorKind::InvalidInput, err.to_string()))?;

    let ref_item = &frames[merged.reference_index];
    Ok(finalize_merged_mosaic(
        (target_size, target_cfa),
        merged,
        &ref_item.mosaic,
        ref_item.exposure,
    ))
}

/// Streams a slice of raw DNG byte buffers through cached-pyramid alignment and single-buffer
/// Wiener/HDR fusion without holding all decoded `f32`/`u16` or warped frames in RAM concurrently,
/// returning `(merged_mosaic, reference_orientation)`.
///
/// # Errors
///
/// Returns [`CaptureError`] on empty input, decode failure, or dimension/CFA mismatch.
pub fn merge_dng_burst_bytes_streaming(
    dng_frames: &[Vec<u8>],
) -> Result<(RawMosaic, TiffOrientation), CaptureError> {
    if dng_frames.is_empty() {
        return Err(CaptureError::new(
            CaptureErrorKind::InvalidInput,
            "burst is empty",
        ));
    }
    if dng_frames.len() == 1 {
        let _waited = crate::workload_priority::wait_for_photo_development_slot();
        let orient = extract_dng_tiff_orientation(&dng_frames[0]);
        let mosaic = super::decode_dng_mosaic(&dng_frames[0])?;
        return Ok((mosaic, orient));
    }
    let exposures: Vec<FrameRadiometricExposure> = dng_frames
        .iter()
        .map(|b| inspect_dng_header_exposure(b))
        .collect();
    let schedule = plan_burst_exposure_schedule(&exposures);
    let ref_idx = schedule.reference_index;

    let _waited = crate::workload_priority::wait_for_photo_development_slot();
    let ref_orient = extract_dng_tiff_orientation(&dng_frames[ref_idx]);
    let mut ref_mosaic = decode_dng_mosaic_for_burst_stream(&dng_frames[ref_idx])?;
    let (target_size, target_cfa) = (ref_mosaic.size, ref_mosaic.cfa);
    let count = (target_size.width as usize)
        .checked_mul(target_size.height as usize)
        .ok_or_else(|| CaptureError::new(CaptureErrorKind::Develop, "burst size overflow"))?;
    let ref_wb = ref_mosaic
        .scene_linear
        .as_ref()
        .map_or([1.0, 1.0, 1.0], |sl| sl.calibration.wb_gains);
    let ref_exposure = exposures[ref_idx];
    let ref_cfa_vec: Vec<f32> = if let Some(ref sl) = ref_mosaic.scene_linear {
        sl.cfa_f32[..count].to_vec()
    } else {
        extract_linear_cfa_cow(&ref_mosaic).into_owned()
    };
    // Drop the duplicate reference sample vectors during the frame-by-frame accumulation loop while
    // retaining the lightweight calibration + `OpcodeList3` metadata.
    ref_mosaic.samples = Vec::new();
    if let Some(sl) = ref_mosaic.scene_linear.take() {
        let mut cal = sl.calibration;
        cal.source_orientation = dng_io::DngOrientation::from(ref_orient);
        ref_mosaic.scene_linear = Some(Arc::new(SceneLinearRawPayload {
            cfa_f32: Vec::new(),
            calibration: cal,
            opcode_list_3: sl.opcode_list_3.clone(),
        }));
    }

    let mut merger = StreamingLinearBurstMerger::new(
        target_size.width,
        target_size.height,
        target_cfa,
        schedule,
        ref_cfa_vec,
        ref_wb,
        ref_mosaic.dng_noise,
    )
    .map_err(|err| CaptureError::new(CaptureErrorKind::InvalidInput, err.to_string()))?;

    for (idx, raw_bytes) in dng_frames.iter().enumerate() {
        if idx == ref_idx {
            continue;
        }
        let _waited = crate::workload_priority::wait_for_photo_development_slot();
        let frm_mosaic = decode_dng_mosaic_for_burst_stream(raw_bytes)?;
        if frm_mosaic.size != target_size {
            return Err(CaptureError::new(
                CaptureErrorKind::DimensionMismatch,
                format!(
                    "frame {idx} is {:?}, reference frame {ref_idx} is {target_size:?}",
                    frm_mosaic.size
                ),
            ));
        }
        if frm_mosaic.cfa != target_cfa {
            return Err(CaptureError::new(
                CaptureErrorKind::CfaMismatch,
                format!(
                    "frame {idx} is {:?}, reference frame {ref_idx} is {target_cfa:?}",
                    frm_mosaic.cfa
                ),
            ));
        }
        let cfa_cow = extract_linear_cfa_cow(&frm_mosaic);
        let wb = frm_mosaic
            .scene_linear
            .as_ref()
            .map_or([1.0, 1.0, 1.0], |sl| sl.calibration.wb_gains);
        let lin_frame = LinearBurstFrame {
            cfa_f32: &cfa_cow[..count],
            wb_gains_rgb: wb,
            noise_model: frm_mosaic.dng_noise,
            exposure: exposures[idx],
        };
        merger
            .push_frame(idx, &lin_frame)
            .map_err(|err| CaptureError::new(CaptureErrorKind::InvalidInput, err.to_string()))?;
        // `frm_mosaic` and `cfa_cow` drop immediately here before the next frame is decoded.
    }

    let fused = merger.finish();
    let out = finalize_merged_mosaic((target_size, target_cfa), fused, &ref_mosaic, ref_exposure);
    Ok((out, ref_orient))
}

fn read_tiff_u16(bytes: &[u8], off: usize, le: bool) -> Option<u16> {
    let pair: [u8; 2] = bytes.get(off..off.checked_add(2)?)?.try_into().ok()?;
    Some(if le {
        u16::from_le_bytes(pair)
    } else {
        u16::from_be_bytes(pair)
    })
}

fn read_tiff_u32(bytes: &[u8], off: usize, le: bool) -> Option<u32> {
    let quad: [u8; 4] = bytes.get(off..off.checked_add(4)?)?.try_into().ok()?;
    Some(if le {
        u32::from_le_bytes(quad)
    } else {
        u32::from_be_bytes(quad)
    })
}

fn read_ifd_entry_scalar_u32(
    bytes: &[u8],
    ep: usize,
    ft: u16,
    count: u32,
    le: bool,
) -> Option<u32> {
    if count == 0 {
        return None;
    }
    match ft {
        TIFF_TYPE_SHORT if count <= 2 => read_tiff_u16(bytes, ep + 8, le).map(u32::from),
        TIFF_TYPE_SHORT => {
            let ool = usize::try_from(read_tiff_u32(bytes, ep + 8, le)?).ok()?;
            read_tiff_u16(bytes, ool, le).map(u32::from)
        }
        TIFF_TYPE_LONG | TIFF_TYPE_IFD if count == 1 => read_tiff_u32(bytes, ep + 8, le),
        TIFF_TYPE_LONG | TIFF_TYPE_IFD => {
            let ool = usize::try_from(read_tiff_u32(bytes, ep + 8, le)?).ok()?;
            read_tiff_u32(bytes, ool, le)
        }
        _ => None,
    }
}

fn push_sub_ifd_offsets(bytes: &[u8], ep: usize, count: u32, le: bool, queue: &mut Vec<usize>) {
    let n = usize::try_from(count).unwrap_or(0).min(MAX_INSPECT_IFDS);
    if n == 1 {
        if let Some(v) = read_tiff_u32(bytes, ep + 8, le).and_then(|u| usize::try_from(u).ok()) {
            queue.push(v);
        }
    } else if let Some(base) =
        read_tiff_u32(bytes, ep + 8, le).and_then(|u| usize::try_from(u).ok())
    {
        for k in 0..n {
            if let Some(v) = base
                .checked_add(k * 4)
                .and_then(|p| read_tiff_u32(bytes, p, le))
                .and_then(|u| usize::try_from(u).ok())
            {
                queue.push(v);
            }
        }
    }
}

/// Returns `true` when `bytes` is a DNG whose primary Bayer CFA IFD uses DNG 1.7 JPEG XL
/// compression (`Compression = 52546` or legacy `50000`).
#[must_use]
pub fn is_dng17_jxl_compressed(bytes: &[u8]) -> bool {
    let le = match bytes.get(..4) {
        Some(b"II*\0") => true,
        Some(b"MM\0*") => false,
        _ => return false,
    };
    let Some(first_ifd) = read_tiff_u32(bytes, 4, le).and_then(|v| usize::try_from(v).ok()) else {
        return false;
    };
    let mut queue = vec![first_ifd];
    let mut visited = Vec::new();
    while let Some(off) = queue.pop() {
        if off < 8 || visited.contains(&off) || visited.len() >= MAX_INSPECT_IFDS {
            continue;
        }
        visited.push(off);
        let Some(cnt) = read_tiff_u16(bytes, off, le).map(usize::from) else {
            continue;
        };
        let Some(tbl_end) = off
            .checked_add(2)
            .and_then(|p| p.checked_add(cnt.checked_mul(12)?))
        else {
            continue;
        };
        let (mut subfile, mut photo, mut comp) = (0_u32, None, None);
        for i in 0..cnt {
            let ep = off + 2 + i * 12;
            let (Some(tag), Some(ft), Some(count)) = (
                read_tiff_u16(bytes, ep, le),
                read_tiff_u16(bytes, ep + 2, le),
                read_tiff_u32(bytes, ep + 4, le),
            ) else {
                break;
            };
            match tag {
                TIFF_TAG_NEW_SUBFILE_TYPE => {
                    subfile = read_ifd_entry_scalar_u32(bytes, ep, ft, count, le).unwrap_or(0);
                }
                TIFF_TAG_PHOTOMETRIC => photo = read_ifd_entry_scalar_u32(bytes, ep, ft, count, le),
                TIFF_TAG_COMPRESSION => comp = read_ifd_entry_scalar_u32(bytes, ep, ft, count, le),
                TIFF_TAG_SUB_IFDS if matches!(ft, TIFF_TYPE_LONG | TIFF_TYPE_IFD) => {
                    push_sub_ifd_offsets(bytes, ep, count, le, &mut queue);
                }
                _ => {}
            }
        }
        if subfile == 0 && photo == Some(TIFF_PHOTOMETRIC_CFA) {
            return matches!(
                comp,
                Some(TIFF_COMPRESSION_JPEG_XL | TIFF_COMPRESSION_JPEG_XL_LEGACY)
            );
        }
        if let Some(next) = read_tiff_u32(bytes, tbl_end, le)
            .filter(|&v| v > 0)
            .and_then(|v| usize::try_from(v).ok())
        {
            queue.push(next);
        }
    }
    false
}

/// Exports a merged burst [`RawMosaic`] to archival DNG bytes:
/// - upgrades automatically to lossless IEEE 754 `f16` (`SampleFormat = 3`, `Predictor = 3`) via
///   [`export_hdr_float16_dng`] when scene-linear highlight headroom exceeds
///   [`HDR_FLOAT16_HEADROOM_THRESHOLD_EV`] (`> 4.0 EV`) so both deep shadows and super-white
///   speculars retain full precision;
/// - preserves lossless DNG 1.7 JPEG XL (`Compression = 52546`) via [`export_mosaic_dng_jxl17`]
///   when `prefer_jxl17` is `true` and headroom fits cleanly within 16-bit integer precision;
/// - otherwise emits standard lossless DNG 1.4 Deflate (`Compression = 8`, `Predictor = 2`).
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid dimensions or encoding failure.
pub fn export_merged_burst_dng(
    mosaic: &RawMosaic,
    options: &DngExportOptions,
    prefer_jxl17: bool,
) -> Result<Vec<u8>, CaptureError> {
    let use_float16 = mosaic.scene_linear.as_ref().is_some_and(|sl| {
        sl.calibration.hdr_headroom_ev.is_finite()
            && sl.calibration.hdr_headroom_ev > HDR_FLOAT16_HEADROOM_THRESHOLD_EV
    });
    if use_float16 {
        let mut out = Vec::new();
        export_hdr_float16_dng(&mut out, mosaic, options)?;
        return Ok(out);
    }
    let expected_px = (mosaic.size.width as usize).checked_mul(mosaic.size.height as usize);
    if prefer_jxl17 && expected_px == Some(mosaic.samples.len()) {
        let mut out = Vec::new();
        export_mosaic_dng_jxl17(&mut out, mosaic, options)?;
        return Ok(out);
    }
    let mut cursor = Cursor::new(Vec::new());
    export_dng_with_options(&mut cursor, &mosaic.to_le_bytes(), mosaic.size, options)?;
    Ok(cursor.into_inner())
}
