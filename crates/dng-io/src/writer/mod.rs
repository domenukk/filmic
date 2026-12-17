//! DNG 1.4–1.7 IFD0 + Exif `SubIFD` encoder for strided `RAW10`/`RAW12`/`RAW16` sensor streams,
//! 8/16-bit integer Bayer mosaics, IEEE 754 `f16` (`SampleFormat = 3`, `Predictor = 3`) HDR float
//! mosaics, and DNG 1.7 lossless JPEG XL (`Compression = 52546`) archives.

mod ifd;
mod types;

pub use types::{
    CaptureAcquisition, DngExportOptions, DngGps, DngProfileAndCfaSpec, PostRawExposureMetadata,
    SensorDngMetadata, SensorDngOpticalCalibration,
};

use std::io::Write;

use ifd::{HeaderSpec, build_header};

#[cfg(feature = "jxl")]
use crate::codecs::encode_dng_jxl_lossless_gray_u16;
use crate::{
    calibration::invert_mat3,
    codecs::{
        TIFF_PREDICTOR_FLOATING_POINT, TIFF_SAMPLE_FORMAT_IEEEFP, TIFF_SAMPLE_FORMAT_UINT,
        pack_f32_to_f16_le_bytes,
    },
    opcodes::f64_to_f32,
    strip_and_sensor::{
        DngCompressionMode, RAW8_MAX_SAMPLE, RAW16_MAX_SAMPLE, SampleByteOrder, SensorBlackLevels,
        SensorPlaneInput, SensorRawFormat, compress_cfa_strips_deflate,
        compress_float_strips_deflate_pred3, optimal_cfa_rows_per_strip,
        resolve_native_white_and_black_scale, unpack_raw10_row_to_le, unpack_raw12_row_to_le,
        unpack_sensor_raw_to_le_bytes,
    },
    types::{
        DngError, DngErrorKind, DngRect, DngSize, Srational, Urational,
        round_non_negative_f64_to_u32,
    },
};

/// TIFF/DNG `XMP` tag (`0x02BC`, `TYPE_BYTE = 1`).
pub const TAG_XMP: u16 = 0x02BC;
/// DNG `CFARepeatPatternDim` tag (`0x828D`).
pub const CFA_REPEAT_PATTERN_DIM_TAG: u16 = 0x828D;
/// DNG `CFAPattern` tag (`0x828E`).
pub const CFA_PATTERN_TAG: u16 = 0x828E;
/// TIFF IFD0 tag pointing to the EXIF GPS `SubIFD` (`GPSInfoIFDPointer = 0x8825`).
pub const TAG_GPS_IFD_POINTER: u16 = 0x8825;
/// Exif 2.3 `SensitivityType` tag (`0x8830`, `SHORT = 2` for REI).
pub const TAG_SENSITIVITY_TYPE: u16 = 0x8830;
/// Exif 2.3 `RecommendedExposureIndex` tag (`0x8832`, 32-bit `LONG`).
pub const TAG_RECOMMENDED_EXPOSURE_INDEX: u16 = 0x8832;
/// DNG `DNGVersion` tag (`0xC612`).
pub const DNG_VERSION_TAG: u16 = 0xC612;
/// DNG `DNGBackwardVersion` tag (`0xC613`).
pub const DNG_BACKWARD_VERSION_TAG: u16 = 0xC613;
/// DNG `UniqueCameraModel` tag (`0xC614`).
pub const UNIQUE_CAMERA_MODEL_TAG: u16 = 0xC614;
/// DNG `LinearizationTable` tag (`0xC618`).
pub const LINEARIZATION_TABLE_TAG: u16 = 0xC618;
/// DNG `BlackLevel` tag (`0xC61A`).
pub const BLACK_LEVEL_TAG: u16 = 0xC61A;
/// DNG `WhiteLevel` tag (`0xC61D`).
pub const WHITE_LEVEL_TAG: u16 = 0xC61D;
/// DNG `DefaultCropOrigin` tag (`0xC61F`).
pub const DEFAULT_CROP_ORIGIN_TAG: u16 = 0xC61F;
/// DNG `DefaultCropSize` tag (`0xC620`).
pub const DEFAULT_CROP_SIZE_TAG: u16 = 0xC620;
/// DNG `CameraCalibration1` tag (`0xC623`, `SRATIONAL` `3×3` matrix).
pub const CAMERA_CALIBRATION_1_TAG: u16 = 0xC623;
/// DNG `CameraCalibration2` tag (`0xC624`, `SRATIONAL` `3×3` matrix).
pub const CAMERA_CALIBRATION_2_TAG: u16 = 0xC624;
/// DNG `AnalogBalance` tag (`0xC627`, `RATIONAL` 3-element diagonal).
pub const ANALOG_BALANCE_TAG: u16 = 0xC627;
/// DNG `BaselineExposure` tag (`0xC62A`, `SRATIONAL` EV stops).
pub const TAG_BASELINE_EXPOSURE: u16 = 0xC62A;
/// DNG `OpcodeList1` tag (`0xC740`, pre-black defect & LUT opcodes).
pub const TAG_OPCODE_LIST_1: u16 = 0xC740;
/// DNG `OpcodeList2` tag (`0xC741`, linear CFA shading & polynomial opcodes).
pub const TAG_OPCODE_LIST_2: u16 = 0xC741;
/// DNG `OpcodeList3` tag (`0xC74E`, post-demosaic geometric & vignette opcodes).
pub const TAG_OPCODE_LIST_3: u16 = 0xC74E;
/// DNG `NoiseProfile` tag (`0xC761`, `TYPE_DOUBLE` `[S_i, O_i]` pairs).
pub const TAG_NOISE_PROFILE: u16 = 0xC761;

/// Default DNG `Make` / `Software` string when left empty.
pub const DEFAULT_DNG_MAKE: &str = "DNG";
/// Default DNG `Model` / `UniqueCameraModel` string when left empty.
pub const DEFAULT_DNG_MODEL: &str = "Digital Negative";
/// Neutral post-RAW sensitivity boost code (`100` = `1.0x`, `0.0 EV`).
pub const NEUTRAL_POST_RAW_SENSITIVITY_BOOST: i32 = 100;
/// Minimum EV magnitude required to emit `BaselineExposure` (`0xC62A`).
pub const BASELINE_EXPOSURE_EPSILON_EV: f32 = 1.0e-4;

#[cfg(feature = "jxl")]
const JXL_COMPRESSION_U16: u16 = 52_546;

fn write_padded<W: Write>(w: &mut W, s: &[u8]) -> Result<(), DngError> {
    w.write_all(s)
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("DNG write failed: {e}")))?;
    if !s.len().is_multiple_of(2) {
        w.write_all(&[0])
            .map_err(|e| DngError::new(DngErrorKind::Encode, format!("DNG pad failed: {e}")))?;
    }
    Ok(())
}

fn validate_size_and_crop(size: DngSize, default_crop: Option<DngRect>) -> Result<usize, DngError> {
    let inv = |m: String| DngError::new(DngErrorKind::InvalidInput, m);
    if size.is_empty() {
        return Err(inv(format!("DNG size {size:?} must be non-empty")));
    }
    if let Some(c) = default_crop
        && !c.fits_within(size)
    {
        return Err(inv(format!(
            "DNG default crop {c:?} does not fit inside {size:?}"
        )));
    }
    usize::try_from(size.pixel_count()).map_err(|_| inv("DNG size overflows".to_owned()))
}

/// Writes an 8-bit or 16-bit little-endian Bayer mosaic as a DNG 1.4 stream.
///
/// # Errors
///
/// Returns [`DngError`] if dimensions, crop, buffer size, Deflate compression, or I/O fail.
pub fn write_mosaic_dng<W: Write>(
    writer: W,
    raw_le_bytes: &[u8],
    size: DngSize,
    metadata: &SensorDngMetadata<'_>,
) -> Result<(), DngError> {
    write_mosaic_dng_with_calibration(
        writer,
        raw_le_bytes,
        size,
        metadata,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
}

/// Writes an 8-bit or 16-bit LE Bayer mosaic with post-RAW exposure metadata.
///
/// # Errors
///
/// See [`write_mosaic_dng`].
pub fn write_mosaic_dng_with_post_raw_exposure<W: Write>(
    writer: W,
    raw_le_bytes: &[u8],
    size: DngSize,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
) -> Result<(), DngError> {
    write_mosaic_dng_with_calibration(
        writer,
        raw_le_bytes,
        size,
        metadata,
        post_raw,
        SensorDngOpticalCalibration::default(),
    )
}

/// Writes an 8-bit or 16-bit LE Bayer mosaic with full post-RAW exposure, `NoiseProfile`, and
/// `OpcodeList1/2/3` hardware calibration payloads.
///
/// # Errors
///
/// See [`write_mosaic_dng`].
pub fn write_mosaic_dng_with_calibration<W: Write>(
    writer: W,
    raw_le_bytes: &[u8],
    size: DngSize,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
) -> Result<(), DngError> {
    write_mosaic_dng_with_profile_and_cfa(
        writer,
        raw_le_bytes,
        size,
        metadata,
        post_raw,
        extra,
        DngProfileAndCfaSpec::default(),
    )
}

/// Writes an 8-bit or 16-bit LE CFA mosaic (standard `2×2` Bayer or `6×6` Fujifilm X-Trans) with
/// full post-RAW exposure, `NoiseProfile`, `OpcodeList1/2/3`, and optional DNG 1.4/1.7 camera
/// profile tables (`ProfileHueSatMap`, `ProfileLookTable`, `ProfileToneCurve`).
///
/// # Errors
///
/// See [`write_mosaic_dng`].
pub fn write_mosaic_dng_with_profile_and_cfa<W: Write>(
    mut writer: W,
    raw_le_bytes: &[u8],
    size: DngSize,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
    profile_and_cfa: DngProfileAndCfaSpec<'_>,
) -> Result<(), DngError> {
    let inv = |m: String| DngError::new(DngErrorKind::InvalidInput, m);
    let px = validate_size_and_crop(size, metadata.default_crop)?;
    let b16 = px
        .checked_mul(2)
        .ok_or_else(|| inv("DNG 16-bit byte length overflows".to_owned()))?;
    let (bps, def_wl) = if raw_le_bytes.len() == b16 {
        (16_u16, RAW16_MAX_SAMPLE)
    } else if raw_le_bytes.len() == px {
        (8_u16, RAW8_MAX_SAMPLE)
    } else {
        return Err(inv(format!(
            "raw byte length {} matches neither 8-bit ({px}) nor 16-bit ({b16})",
            raw_le_bytes.len()
        )));
    };
    let wl = metadata
        .camera_white_level
        .filter(|&w| w > 0)
        .map_or(def_wl, |w| w.min(def_wl));
    let bl_scale = metadata
        .camera_white_level
        .filter(|&w| w > wl)
        .map_or(1.0_f32, |w| {
            f64_to_f32((f64::from(wl) / f64::from(w)).clamp(0.0, 1.0))
        });
    let sample_format = u16::try_from(TIFF_SAMPLE_FORMAT_UINT).unwrap_or(1);
    match metadata.compression {
        DngCompressionMode::FastCaptureStaging => {
            let sl = u32::try_from(raw_le_bytes.len())
                .map_err(|_| DngError::new(DngErrorKind::Encode, "DNG exceeds 4 GiB"))?;
            let spec = HeaderSpec {
                size,
                bps,
                sample_format,
                comp: 1,
                pred: 1,
                dng_17: false,
                wl,
                bl_scale,
                rps: size.height,
                strip_lens: &[sl],
                profile_and_cfa,
            };
            let hdr = build_header(&spec, metadata, post_raw, extra)?;
            writer
                .write_all(&hdr)
                .map_err(|e| DngError::new(DngErrorKind::Encode, format!("header write: {e}")))?;
            write_padded(&mut writer, raw_le_bytes)?;
        }
        DngCompressionMode::ArchivalLossless => {
            let rps = optimal_cfa_rows_per_strip(size.width, size.height, u32::from(bps / 8));
            let strips =
                compress_cfa_strips_deflate(raw_le_bytes, size, bps, rps, SampleByteOrder::Little)?;
            let strip_lens = collect_strip_lens(&strips)?;
            let spec = HeaderSpec {
                size,
                bps,
                sample_format,
                comp: 8,
                pred: 2,
                dng_17: false,
                wl,
                bl_scale,
                rps,
                strip_lens: &strip_lens,
                profile_and_cfa,
            };
            let hdr = build_header(&spec, metadata, post_raw, extra)?;
            writer
                .write_all(&hdr)
                .map_err(|e| DngError::new(DngErrorKind::Encode, format!("header write: {e}")))?;
            for s in &strips {
                write_padded(&mut writer, s)?;
            }
        }
    }
    writer
        .flush()
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("DNG flush: {e}")))
}

/// Writes an unbounded scene-linear `f32` Bayer CFA mosaic as a lossless IEEE 754 half-precision
/// (`SampleFormat = 3`, `BitsPerSample = 16`, `Compression = 8` Deflate, TIFF Tech Note 3
/// `Predictor = 3`) HDR DNG preserving `< 0.0` shadow noise and `> 1.0` highlight headroom.
///
/// # Errors
///
/// Returns [`DngError`] if dimensions/sample count mismatch or Deflate/I/O fails.
pub fn write_float16_mosaic_dng<W: Write>(
    mut writer: W,
    cfa_f32: &[f32],
    size: DngSize,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
) -> Result<(), DngError> {
    let px = validate_size_and_crop(size, metadata.default_crop)?;
    if cfa_f32.len() != px {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            format!("float CFA length {} != {px}", cfa_f32.len()),
        ));
    }
    let f16_le = pack_f32_to_f16_le_bytes(cfa_f32);
    let rps = optimal_cfa_rows_per_strip(size.width, size.height, 2);
    let strips =
        compress_float_strips_deflate_pred3(&f16_le, size, 1, 16, rps, SampleByteOrder::Little)?;
    let strip_lens = collect_strip_lens(&strips)?;
    let spec = HeaderSpec {
        size,
        bps: 16,
        sample_format: u16::try_from(TIFF_SAMPLE_FORMAT_IEEEFP).unwrap_or(3),
        comp: 8,
        pred: u16::try_from(TIFF_PREDICTOR_FLOATING_POINT).unwrap_or(3),
        dng_17: false,
        wl: 1,
        bl_scale: 1.0,
        rps,
        strip_lens: &strip_lens,
        profile_and_cfa: DngProfileAndCfaSpec::default(),
    };
    let hdr = build_header(&spec, metadata, post_raw, extra)?;
    writer
        .write_all(&hdr)
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("header write: {e}")))?;
    for s in &strips {
        write_padded(&mut writer, s)?;
    }
    writer
        .flush()
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("DNG flush: {e}")))
}

/// Writes an `8`, `10`, `12`, or `16`-bit Bayer CFA mosaic as a bit-exact lossless DNG 1.7
/// JPEG XL (`DNGVersion = 1.7.0.0`, `Compression = 52546`) file using `jixel`.
///
/// # Errors
///
/// Returns [`DngError`] if dimensions/sample count/bit depth are invalid or JXL/I/O fails.
#[cfg(feature = "jxl")]
pub fn write_mosaic_dng_jxl17<W: Write>(
    mut writer: W,
    samples: &[u16],
    size: DngSize,
    bits_per_sample: u16,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
) -> Result<(), DngError> {
    let px = validate_size_and_crop(size, metadata.default_crop)?;
    if samples.len() != px {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            format!("JXL DNG sample length {} != {px}", samples.len()),
        ));
    }
    let jxl_strip =
        encode_dng_jxl_lossless_gray_u16(samples, size.width, size.height, bits_per_sample)?;
    let sl = u32::try_from(jxl_strip.len())
        .map_err(|_| DngError::new(DngErrorKind::Encode, "JXL strip overflows u32"))?;
    let def_wl = (1_u32 << u32::from(bits_per_sample)) - 1;
    let wl = metadata
        .camera_white_level
        .filter(|&w| w > 0)
        .map_or(def_wl, |w| w.min(def_wl));
    let spec = HeaderSpec {
        size,
        bps: bits_per_sample,
        sample_format: u16::try_from(TIFF_SAMPLE_FORMAT_UINT).unwrap_or(1),
        comp: JXL_COMPRESSION_U16,
        pred: 1,
        dng_17: true,
        wl,
        bl_scale: 1.0,
        rps: size.height,
        strip_lens: &[sl],
        profile_and_cfa: DngProfileAndCfaSpec::default(),
    };
    let hdr = build_header(&spec, metadata, post_raw, extra)?;
    writer
        .write_all(&hdr)
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("header write: {e}")))?;
    write_padded(&mut writer, &jxl_strip)?;
    writer
        .flush()
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("DNG flush: {e}")))
}

fn collect_strip_lens(strips: &[Vec<u8>]) -> Result<Vec<u32>, DngError> {
    strips
        .iter()
        .map(|s| {
            u32::try_from(s.len())
                .map_err(|_| DngError::new(DngErrorKind::Encode, "strip overflows u32"))
        })
        .collect()
}

fn write_streaming_raw<W: Write>(
    mut writer: W,
    input: SensorPlaneInput<'_>,
    wl: u32,
    meta: &SensorDngMetadata<'_>,
    post: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
) -> Result<(), DngError> {
    let inv = |m: String| DngError::new(DngErrorKind::InvalidInput, m);
    if input.size.is_empty() {
        return Err(inv("sensor RAW dimensions must be non-empty".to_owned()));
    }
    let prb = input.format.packed_row_bytes(input.size.width)?;
    if input.row_stride < prb {
        return Err(inv("sensor row_stride < packed row bytes".to_owned()));
    }
    let (w, h) = (input.size.width as usize, input.size.height as usize);
    let need = h
        .saturating_sub(1)
        .checked_mul(input.row_stride)
        .and_then(|o| o.checked_add(prb))
        .ok_or_else(|| inv("sensor plane overflows".to_owned()))?;
    if input.plane_bytes.len() < need {
        return Err(inv("sensor plane buffer shorter than required".to_owned()));
    }
    let drb = w
        .checked_mul(2)
        .ok_or_else(|| inv("row overflows".to_owned()))?;
    let total = u32::try_from(
        drb.checked_mul(h)
            .ok_or_else(|| inv("frame overflows".to_owned()))?,
    )
    .map_err(|_| DngError::new(DngErrorKind::Encode, "DNG frame exceeds 4 GiB"))?;
    let spec = HeaderSpec {
        size: input.size,
        bps: 16,
        sample_format: u16::try_from(TIFF_SAMPLE_FORMAT_UINT).unwrap_or(1),
        comp: 1,
        pred: 1,
        dng_17: false,
        wl,
        bl_scale: 1.0,
        rps: input.size.height,
        strip_lens: &[total],
        profile_and_cfa: DngProfileAndCfaSpec::default(),
    };
    let hdr = build_header(&spec, meta, post, extra)?;
    writer
        .write_all(&hdr)
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("header write: {e}")))?;
    let mut row_buf = vec![0_u8; drb];
    for row in 0..h {
        let src = &input.plane_bytes[row * input.row_stride..row * input.row_stride + prb];
        match input.format {
            SensorRawFormat::Raw10 => unpack_raw10_row_to_le(src, &mut row_buf),
            SensorRawFormat::Raw12 => unpack_raw12_row_to_le(src, &mut row_buf),
            SensorRawFormat::Raw16 => row_buf.copy_from_slice(src),
        }
        writer
            .write_all(&row_buf)
            .map_err(|e| DngError::new(DngErrorKind::Encode, format!("row write: {e}")))?;
    }
    writer
        .flush()
        .map_err(|e| DngError::new(DngErrorKind::Encode, format!("flush: {e}")))
}

/// Unpacks a strided `RAW10`, `RAW12`, or `RAW16` sensor plane and writes a DNG 1.4 stream.
///
/// # Errors
///
/// Returns [`DngError`] if dimensions, stride, alignment, compression, or I/O fail.
pub fn write_sensor_raw_dng<W: Write>(
    writer: W,
    plane_bytes: &[u8],
    size: DngSize,
    row_stride: usize,
    format: SensorRawFormat,
    metadata: &SensorDngMetadata<'_>,
) -> Result<(), DngError> {
    write_sensor_raw_dng_with_calibration(
        writer,
        SensorPlaneInput {
            plane_bytes,
            size,
            row_stride,
            format,
        },
        metadata,
        PostRawExposureMetadata::default(),
        SensorDngOpticalCalibration::default(),
    )
}

/// Unpacks a strided sensor plane and writes a DNG 1.4 stream with post-RAW exposure tags.
///
/// # Errors
///
/// See [`write_sensor_raw_dng`].
pub fn write_sensor_raw_dng_with_post_raw_exposure<W: Write>(
    writer: W,
    plane_bytes: &[u8],
    size: DngSize,
    row_stride: usize,
    format: SensorRawFormat,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
) -> Result<(), DngError> {
    write_sensor_raw_dng_with_calibration(
        writer,
        SensorPlaneInput {
            plane_bytes,
            size,
            row_stride,
            format,
        },
        metadata,
        post_raw,
        SensorDngOpticalCalibration::default(),
    )
}

/// Unpacks a strided sensor plane and writes a DNG 1.4 stream with post-RAW exposure,
/// `NoiseProfile`, and `OpcodeList1/2/3` payloads.
///
/// # Errors
///
/// See [`write_sensor_raw_dng`].
pub fn write_sensor_raw_dng_with_calibration<W: Write>(
    writer: W,
    input: SensorPlaneInput<'_>,
    metadata: &SensorDngMetadata<'_>,
    post_raw: PostRawExposureMetadata,
    extra: SensorDngOpticalCalibration<'_>,
) -> Result<(), DngError> {
    if let Some(c) = metadata.default_crop
        && !c.fits_within(input.size)
    {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            format!(
                "DNG default crop {c:?} does not fit inside {:?}",
                input.size
            ),
        ));
    }
    let (wl, bl_scale) =
        resolve_native_white_and_black_scale(input.format, metadata.camera_white_level);
    let mut norm = metadata.clone();
    norm.camera_white_level = Some(wl);
    norm.black_levels = match metadata.black_levels {
        SensorBlackLevels::Scalar(s) => {
            if (bl_scale - 1.0).abs() > 1.0e-5 {
                let exact = f32::from(s) * bl_scale;
                if (exact - exact.round()).abs() > 1.0e-4 {
                    SensorBlackLevels::CfaQuad([exact; 4])
                } else {
                    let q = round_non_negative_f64_to_u32(
                        f64::from(exact).clamp(0.0, f64::from(u16::MAX)),
                    );
                    SensorBlackLevels::Scalar(u16::try_from(q).unwrap_or(u16::MAX))
                }
            } else {
                SensorBlackLevels::Scalar(s)
            }
        }
        SensorBlackLevels::CfaQuad(q) => SensorBlackLevels::CfaQuad(q.map(|v| v * bl_scale)),
        SensorBlackLevels::RggbChannels(r) => {
            SensorBlackLevels::RggbChannels(r.map(|v| v * bl_scale))
        }
    };
    if metadata.compression == DngCompressionMode::FastCaptureStaging {
        return write_streaming_raw(writer, input, wl, &norm, post_raw, extra);
    }
    let unpacked = unpack_sensor_raw_to_le_bytes(
        input.plane_bytes,
        input.size,
        input.row_stride,
        input.format,
    )?;
    write_mosaic_dng_with_calibration(writer, &unpacked, input.size, &norm, post_raw, extra)
}

fn mat3_to_srats(m: &[[f32; 3]; 3]) -> [Srational; 9] {
    std::array::from_fn(|i| Srational::from_f32(m[i / 3][i % 3]))
}

/// Exports an 8-bit or 16-bit LE Bayer mosaic as a lossless Deflate archival DNG with `options`.
///
/// # Errors
///
/// See [`write_mosaic_dng`].
pub fn export_dng_with_options<W: Write>(
    writer: W,
    raw_data: &[u8],
    size: DngSize,
    options: &DngExportOptions,
) -> Result<(), DngError> {
    let make = options
        .make
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_DNG_MAKE);
    let model = options
        .model
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(DEFAULT_DNG_MODEL);
    let software = options.software.as_deref().unwrap_or("");
    let (cm1, fm1, il1, asn) = options
        .scene_calibration
        .filter(|c| c.has_camera_matrix)
        .map_or((None, None, None, None), |c| {
            (
                invert_mat3(&c.cam_to_xyz_d50).map(|inv| mat3_to_srats(&inv)),
                Some(mat3_to_srats(&c.cam_to_xyz_d50)),
                Some(23_u16),
                Some([Urational(10_000, 10_000); 3]),
            )
        });
    let black_levels = options.black_levels_f32.map_or(
        SensorBlackLevels::Scalar(options.black_level),
        SensorBlackLevels::CfaQuad,
    );
    let baseline_exposure_ev = options.baseline_exposure_ev.or_else(|| {
        options.scene_calibration.and_then(|c| {
            (c.hdr_headroom_ev.is_finite()
                && c.hdr_headroom_ev.abs() > BASELINE_EXPOSURE_EPSILON_EV)
                .then_some(c.hdr_headroom_ev)
        })
    });
    let meta = SensorDngMetadata {
        make,
        model,
        unique_camera_model: model,
        software,
        capture_time: options.capture_time,
        acquisition: options.acquisition,
        cfa: options.cfa,
        orientation: options.orientation,
        black_levels,
        camera_white_level: None,
        default_crop: options.default_crop,
        color_matrix_1: cm1,
        color_matrix_2: None,
        camera_calibration_1: options.camera_calibration_1,
        camera_calibration_2: options.camera_calibration_2,
        analog_balance: options.analog_balance,
        forward_matrix_1: fm1,
        forward_matrix_2: None,
        calibration_illuminant_1: il1,
        calibration_illuminant_2: None,
        as_shot_neutral: asn,
        lens_shading: None,
        xmp_packet: options.xmp_packet.as_deref(),
        gps: options.gps,
        compression: DngCompressionMode::ArchivalLossless,
    };
    let post = PostRawExposureMetadata {
        recommended_exposure_index: None,
        baseline_exposure_ev,
    };
    let extra = SensorDngOpticalCalibration {
        noise_profile: options.noise_profile.as_deref(),
        opcode_list_1: None,
        opcode_list_3: options.opcode_list_3.as_deref(),
    };
    write_mosaic_dng_with_calibration(writer, raw_data, size, &meta, post, extra)
}

/// Exports an upright uncropped `RGGB` mosaic as a lossless Deflate DNG 1.4 stream.
///
/// # Errors
///
/// See [`write_mosaic_dng`].
pub fn export_dng<W: Write>(
    writer: W,
    raw_data: &[u8],
    width: u32,
    height: u32,
) -> Result<(), DngError> {
    export_dng_with_options(
        writer,
        raw_data,
        DngSize { width, height },
        &DngExportOptions::default(),
    )
}
