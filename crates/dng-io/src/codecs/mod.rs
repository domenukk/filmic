//! DNG 1.4–1.7 tile/strip sample codecs: ITU-T T.81 `SOF3` lossless JPEG (`Compression = 7`),
//! TIFF Technical Note 3 floating-point horizontal `Predictor = 3` (`f16`/`fp24`/`f32`),
//! MSB-first packed `10/12/14`-bit integer unpacking, ISO/IEC 18181 JPEG XL (`Compression = 52546`),
//! and lossy JPEG (`Compression = 34892`).

pub mod ljpeg;
mod ljpeg_encode;

use half::f16;
pub use ljpeg::{DecodedLosslessJpeg, decode_lossless_jpeg};
pub use ljpeg_encode::encode_lossless_jpeg;

use crate::{
    strip_and_sensor::SampleByteOrder,
    types::{DngError, DngErrorKind},
};

/// TIFF `Compression = 1` (uncompressed).
pub const TIFF_COMPRESSION_NONE: u32 = 1;
/// TIFF/DNG `Compression = 7` (ITU-T T.81 `SOF3` lossless JPEG).
pub const TIFF_COMPRESSION_LOSSLESS_JPEG: u32 = 7;
/// TIFF/DNG `Compression = 8` (Adobe Deflate).
pub const TIFF_COMPRESSION_ADOBE_DEFLATE: u32 = 8;
/// TIFF `Compression = 32946` (legacy Deflate).
pub const TIFF_COMPRESSION_DEFLATE_LEGACY: u32 = 32_946;
/// DNG `Compression = 34892` (lossy baseline/extended JPEG).
pub const TIFF_COMPRESSION_LOSSY_JPEG: u32 = 34_892;
/// DNG 1.7 `Compression = 52546` (ISO/IEC 18181 JPEG XL).
pub const TIFF_COMPRESSION_JPEG_XL: u32 = 52_546;
/// Legacy DNG pre-1.7 JPEG XL compression code (`50000`).
pub const TIFF_COMPRESSION_JPEG_XL_LEGACY: u32 = 50_000;

/// TIFF `SampleFormat = 1` (unsigned integer).
pub const TIFF_SAMPLE_FORMAT_UINT: u32 = 1;
/// TIFF `SampleFormat = 3` (IEEE 754 floating point: `16`, `24`, or `32` bits).
pub const TIFF_SAMPLE_FORMAT_IEEEFP: u32 = 3;

/// TIFF `Predictor = 1` (no prediction).
pub const TIFF_PREDICTOR_NONE: u32 = 1;
/// TIFF `Predictor = 2` (horizontal integer differencing).
pub const TIFF_PREDICTOR_HORIZONTAL: u32 = 2;
/// TIFF Technical Note 3 `Predictor = 3` (floating-point byte-plane shuffle + horizontal delta).
pub const TIFF_PREDICTOR_FLOATING_POINT: u32 = 3;

#[cfg(all(feature = "jxl", target_os = "android"))]
const MAX_JXL_TILE_SAMPLES: usize = 64 * 1024 * 1024;
#[cfg(all(feature = "jxl", not(target_os = "android")))]
const MAX_JXL_TILE_SAMPLES: usize = 256 * 1024 * 1024;

/// Decodes TIFF Technical Note 3 floating-point horizontal `Predictor = 3` rows in place.
///
/// Each row contains `row_samples = width * spp` floating-point samples of `bytes_per_sample`
/// bytes (`2` for `f16`, `3` for `fp24`, `4` for `f32`), stored as MSB-first byte planes with
/// horizontal byte delta of stride `spp`.
pub fn undo_predictor3_rows(
    buf: &mut [u8],
    order: SampleByteOrder,
    row_samples: usize,
    spp: usize,
    bytes_per_sample: usize,
) {
    if row_samples == 0 || spp == 0 || !matches!(bytes_per_sample, 2..=4) {
        return;
    }
    let Some(row_bytes) = row_samples.checked_mul(bytes_per_sample) else {
        return;
    };
    let mut tmp = vec![0_u8; row_bytes];
    for row in buf.chunks_exact_mut(row_bytes) {
        for i in spp..row_bytes {
            row[i] = row[i].wrapping_add(row[i - spp]);
        }
        tmp.copy_from_slice(row);
        match order {
            SampleByteOrder::Little => {
                for s in 0..row_samples {
                    for b in 0..bytes_per_sample {
                        row[s * bytes_per_sample + (bytes_per_sample - 1 - b)] =
                            tmp[b * row_samples + s];
                    }
                }
            }
            SampleByteOrder::Big => {
                for s in 0..row_samples {
                    for b in 0..bytes_per_sample {
                        row[s * bytes_per_sample + b] = tmp[b * row_samples + s];
                    }
                }
            }
        }
    }
}

/// Encodes native/file-ordered floating-point rows into TIFF Technical Note 3 `Predictor = 3`
/// byte-shuffled horizontal-delta form.
#[must_use]
pub fn encode_predictor3_row(
    src_row: &[u8],
    order: SampleByteOrder,
    row_samples: usize,
    spp: usize,
    bytes_per_sample: usize,
) -> Vec<u8> {
    let row_bytes = row_samples * bytes_per_sample;
    let mut out = vec![0_u8; row_bytes];
    match order {
        SampleByteOrder::Little => {
            for s in 0..row_samples {
                for b in 0..bytes_per_sample {
                    out[b * row_samples + s] =
                        src_row[s * bytes_per_sample + (bytes_per_sample - 1 - b)];
                }
            }
        }
        SampleByteOrder::Big => {
            for s in 0..row_samples {
                for b in 0..bytes_per_sample {
                    out[b * row_samples + s] = src_row[s * bytes_per_sample + b];
                }
            }
        }
    }
    for i in (spp..row_bytes).rev() {
        out[i] = out[i].wrapping_sub(out[i - spp]);
    }
    out
}

/// Converts a DNG 1.4 24-bit floating-point (`fp24`: 1 sign, 7 exponent bias 63, 16 mantissa)
/// big-endian 3-byte representation to IEEE 754 `f32`.
#[inline]
#[must_use]
pub fn dng_fp24_be_to_f32(msb: u8, mid: u8, lsb: u8) -> f32 {
    let sign = u32::from(msb >> 7) << 31;
    let exp7 = u32::from(msb & 0x7F);
    let mant16 = (u32::from(mid) << 8) | u32::from(lsb);
    if exp7 == 0 {
        if mant16 == 0 {
            return f32::from_bits(sign);
        }
        let mag = f32::from(u16::from_be_bytes([mid, lsb])) * 2.0_f32.powi(-78);
        return if sign != 0 { -mag } else { mag };
    }
    if exp7 == 0x7F {
        return f32::from_bits(sign | (0xFF_u32 << 23) | (mant16 << 7));
    }
    let exp8 = exp7 + 64;
    f32::from_bits(sign | (exp8 << 23) | (mant16 << 7))
}

/// Unpacks IEEE 754 `SampleFormat = 3` (`16`, `24`, or `32`-bit) raw bytes into `f32` samples.
///
/// # Errors
///
/// Returns [`DngErrorKind::UnsupportedFormat`] for unsupported bit depths or short buffers.
pub fn unpack_ieee_float_samples(
    raw: &[u8],
    bps: u16,
    order: SampleByteOrder,
    expected_samples: usize,
) -> Result<Vec<f32>, DngError> {
    let bps_bytes = usize::from(bps / 8);
    let need = expected_samples
        .checked_mul(bps_bytes)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "float sample byte overflow"))?;
    if raw.len() < need {
        return Err(DngError::new(
            DngErrorKind::Decode,
            "float strip/tile shorter than expected",
        ));
    }
    let slice = &raw[..need];
    let sanitize = |v: f32| if v.is_finite() { v } else { 0.0 };
    match bps {
        16 => Ok(slice
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&p| {
                let bits = match order {
                    SampleByteOrder::Little => u16::from_le_bytes(p),
                    SampleByteOrder::Big => u16::from_be_bytes(p),
                };
                sanitize(f16::from_bits(bits).to_f32())
            })
            .collect()),
        24 => Ok(slice
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[b0, b1, b2]| {
                let val = match order {
                    SampleByteOrder::Little => dng_fp24_be_to_f32(b2, b1, b0),
                    SampleByteOrder::Big => dng_fp24_be_to_f32(b0, b1, b2),
                };
                sanitize(val)
            })
            .collect()),
        32 => Ok(slice
            .as_chunks::<4>()
            .0
            .iter()
            .map(|&p| {
                let bits = match order {
                    SampleByteOrder::Little => u32::from_le_bytes(p),
                    SampleByteOrder::Big => u32::from_be_bytes(p),
                };
                sanitize(f32::from_bits(bits))
            })
            .collect()),
        other => Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            format!("unsupported IEEE float BitsPerSample {other}"),
        )),
    }
}

/// Packs `f32` samples into little-endian IEEE 754 `f16` bytes (`2 * samples.len()`).
#[must_use]
pub fn pack_f32_to_f16_le_bytes(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 2);
    for &v in samples {
        let clean = if v.is_finite() {
            v.clamp(-65_504.0, 65_504.0)
        } else {
            0.0
        };
        out.extend_from_slice(&f16::from_f32(clean).to_le_bytes());
    }
    out
}

/// Unpacks row-padded MSB-first unsigned integer samples (`8..=16` bits per sample).
///
/// Per TIFF 6.0 / DNG 1.7.1.0 §4, sub-16-bit uncompressed integer rows (`10`, `12`, `14` bps) pack
/// samples MSB-first and byte-align the end of each row (`(row_samples * bps).div_ceil(8)` bytes).
///
/// # Errors
///
/// Returns [`DngErrorKind::Decode`] if `raw` is shorter than `rows * packed_row_bytes`.
pub fn unpack_uint_rows(
    raw: &[u8],
    (row_samples, rows): (usize, usize),
    bps: u16,
    order: SampleByteOrder,
) -> Result<Vec<u16>, DngError> {
    let total = row_samples
        .checked_mul(rows)
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "sample count overflow"))?;
    match bps {
        8 => {
            if raw.len() < total {
                return Err(DngError::new(DngErrorKind::Decode, "truncated 8-bit block"));
            }
            Ok(raw[..total].iter().map(|&b| u16::from(b)).collect())
        }
        16 => {
            let need = total
                .checked_mul(2)
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "16-bit byte overflow"))?;
            if raw.len() < need {
                return Err(DngError::new(
                    DngErrorKind::Decode,
                    "truncated 16-bit block",
                ));
            }
            Ok(raw[..need]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&p| match order {
                    SampleByteOrder::Little => u16::from_le_bytes(p),
                    SampleByteOrder::Big => u16::from_be_bytes(p),
                })
                .collect())
        }
        9..=15 => {
            let bps_u = usize::from(bps);
            let row_bytes = row_samples
                .checked_mul(bps_u)
                .map(|bits| bits.div_ceil(8))
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "packed row overflow"))?;
            let need = row_bytes
                .checked_mul(rows)
                .ok_or_else(|| DngError::new(DngErrorKind::Decode, "packed block overflow"))?;
            if raw.len() < need {
                return Err(DngError::new(
                    DngErrorKind::Decode,
                    "truncated packed integer block",
                ));
            }
            let mask = (1_u64 << bps_u) - 1;
            let mut out = Vec::with_capacity(total);
            for r in 0..rows {
                let row = &raw[r * row_bytes..(r + 1) * row_bytes];
                let (mut acc, mut bits, mut pos) = (0_u64, 0_usize, 0_usize);
                for _ in 0..row_samples {
                    while bits < bps_u {
                        acc = (acc << 8) | u64::from(row[pos]);
                        pos += 1;
                        bits += 8;
                    }
                    bits -= bps_u;
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "bps_u <= 15 so masked sample fits in u16"
                    )]
                    out.push(((acc >> bits) & mask) as u16);
                }
            }
            Ok(out)
        }
        other => Err(DngError::new(
            DngErrorKind::UnsupportedFormat,
            format!("unsupported integer BitsPerSample {other}"),
        )),
    }
}

/// Decoded DNG 1.7 JPEG XL (`Compression = 52546`) strip or tile frame.
#[cfg(feature = "jxl")]
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedDngJxlFrame {
    /// Decoded frame width in pixels.
    pub width: usize,
    /// Decoded frame height in pixels.
    pub height: usize,
    /// Interleaved channels per pixel (`1`, `3`, or `4`).
    pub channels: usize,
    /// Native codestream bit depth (`8..=32`).
    pub bit_depth: u32,
    /// `true` when the codestream declared IEEE floating-point samples.
    pub is_float: bool,
    /// Decoded un-color-managed linear-domain `f32` samples (`[0, 1]` for int, unbounded for float).
    pub samples_f32: Vec<f32>,
    /// Exact native-range integer samples when `!is_float` (`[0, (1 << bit_depth) - 1]`).
    pub samples_u16: Option<Vec<u16>>,
}

#[cfg(feature = "jxl")]
fn finalize_jxl_frame(
    (w, h, main_ch, extras): (usize, usize, usize, usize),
    bit_depth: u32,
    is_float: bool,
    main_f32: Vec<f32>,
    extra_f32: &[Vec<f32>],
) -> DecodedDngJxlFrame {
    let total_ch = main_ch + extras;
    let float_out = if extras == 0 {
        main_f32
    } else {
        let px = w * h;
        let mut interleaved = Vec::with_capacity(px * total_ch);
        for i in 0..px {
            interleaved.extend_from_slice(&main_f32[i * main_ch..(i + 1) * main_ch]);
            for ex in extra_f32 {
                interleaved.push(ex[i]);
            }
        }
        interleaved
    };
    let int_out = if !is_float && (1..=16).contains(&bit_depth) {
        let max_code = (1_u32 << bit_depth) - 1;
        #[expect(
            clippy::cast_precision_loss,
            reason = "max_code <= 65535 fits losslessly in f32 (24-bit mantissa)"
        )]
        let scale = max_code as f32;
        Some(
            float_out
                .iter()
                .map(|&v| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "clamped to [0.0, max_code] where max_code <= 65535"
                    )]
                    let q = (v * scale).round().clamp(0.0, scale) as u16;
                    q
                })
                .collect(),
        )
    } else {
        None
    };
    DecodedDngJxlFrame {
        width: w,
        height: h,
        channels: total_ch,
        bit_depth,
        is_float,
        samples_f32: float_out,
        samples_u16: int_out,
    }
}

#[cfg(feature = "jxl")]
fn step_jxl_decoder(
    dec: &mut jxl::api::JxlDecoder,
    input: &mut &[u8],
    (w, h, main_ch): (usize, usize, usize),
    main_f32: &mut [f32],
    extra_f32: &mut [Vec<f32>],
    want_px: bool,
) -> Result<jxl::api::Event, DngError> {
    use jxl::api::JxlOutputBuffer;
    let res = if want_px {
        let main_rb = w * main_ch * size_of::<f32>();
        let ext_rb = w * size_of::<f32>();
        let mut bufs = Vec::with_capacity(1 + extra_f32.len());
        bufs.push(JxlOutputBuffer::new_with_stride(
            bytemuck::cast_slice_mut(main_f32),
            h,
            main_rb,
            main_rb,
        ));
        for ex in extra_f32 {
            bufs.push(JxlOutputBuffer::new_with_stride(
                bytemuck::cast_slice_mut(ex),
                h,
                ext_rb,
                ext_rb,
            ));
        }
        dec.process(input, Some(&mut bufs), None)
    } else {
        dec.process(input, None, None)
    };
    res.map_err(|e| DngError::new(DngErrorKind::Decode, format!("DNG JXL decode failed: {e}")))
}

#[cfg(feature = "jxl")]
fn allocate_dng_jxl_planes(
    w: usize,
    h: usize,
    main_ch: usize,
    extras: usize,
) -> Result<(Vec<f32>, Vec<Vec<f32>>), DngError> {
    let dec_err = |m: String| DngError::new(DngErrorKind::Decode, m);
    let px = w
        .checked_mul(h)
        .ok_or_else(|| dec_err("DNG JXL pixel count overflow".to_owned()))?;
    let total_ch = main_ch
        .checked_add(extras)
        .ok_or_else(|| dec_err("DNG JXL channel count overflow".to_owned()))?;
    let total_samples = px
        .checked_mul(total_ch)
        .ok_or_else(|| dec_err("DNG JXL sample count overflow".to_owned()))?;
    if total_samples > MAX_JXL_TILE_SAMPLES {
        return Err(dec_err(format!(
            "DNG JXL sample count {total_samples} exceeds limit {MAX_JXL_TILE_SAMPLES}"
        )));
    }
    let main_len = px
        .checked_mul(main_ch)
        .ok_or_else(|| dec_err("DNG JXL main plane length overflow".to_owned()))?;
    let mut main_f32 = Vec::new();
    main_f32
        .try_reserve_exact(main_len)
        .map_err(|err| dec_err(format!("DNG JXL main plane allocation failed: {err}")))?;
    main_f32.resize(main_len, 0.0_f32);
    let mut extra_f32 = Vec::new();
    extra_f32.try_reserve_exact(extras).map_err(|err| {
        dec_err(format!(
            "DNG JXL extra buffer list allocation failed: {err}"
        ))
    })?;
    for _ in 0..extras {
        let mut plane = Vec::new();
        plane
            .try_reserve_exact(px)
            .map_err(|err| dec_err(format!("DNG JXL extra plane allocation failed: {err}")))?;
        plane.resize(px, 0.0_f32);
        extra_f32.push(plane);
    }
    Ok((main_f32, extra_f32))
}

/// Decodes a DNG 1.7 JPEG XL (`Compression = 52546`) tile or strip codestream/container without
/// applying display color conversions or orientation transforms.
///
/// Supports 1-channel Bayer CFA, 4-channel sub-plane Bayer CFA (`Grayscale` + 3 extra channels or
/// `RGB` + 1 extra channel), and 3-channel `LinearRaw` in `8..=16`-bit integer and `f16`/`f32` float.
///
/// # Errors
///
/// Returns [`DngErrorKind::Decode`] if the JPEG XL stream is malformed or exceeds sample limits.
#[cfg(feature = "jxl")]
pub fn decode_dng_jxl_frame(jxl_bytes: &[u8]) -> Result<DecodedDngJxlFrame, DngError> {
    use jxl::api::{
        AlphaMode, Endianness, Event, JxlBitDepth, JxlColorType, JxlDataFormat, JxlDecoder,
        JxlDecoderOptions, JxlPixelFormat, ProfileLevel,
    };

    let dec_err = |m: String| DngError::new(DngErrorKind::Decode, m);
    let mut opts = JxlDecoderOptions::default();
    opts.adjust_orientation = false;
    opts.alpha_mode = AlphaMode::Unpremultiplied;
    opts.sample_limit = Some(MAX_JXL_TILE_SAMPLES);
    opts.max_profile_level = ProfileLevel::Main10;
    let mut dec = JxlDecoder::new(opts);
    let mut input = jxl_bytes;
    let (mut w, mut h, mut main_ch, mut extras) = (0_usize, 0_usize, 1_usize, 0_usize);
    let (mut bit_depth, mut is_float) = (16_u32, false);
    let mut main_f32 = Vec::<f32>::new();
    let mut extra_f32 = Vec::<Vec<f32>>::new();
    let mut want_px = false;

    loop {
        let ev = step_jxl_decoder(
            &mut dec,
            &mut input,
            (w, h, main_ch),
            &mut main_f32,
            &mut extra_f32,
            want_px,
        )?;

        match ev {
            Event::NeedMoreInput { .. } => {
                if input.is_empty() {
                    dec.close_input();
                    return Err(dec_err("truncated DNG JXL tile/strip".to_owned()));
                }
            }
            Event::BasicInfo => {
                let info = dec
                    .basic_info()
                    .ok_or_else(|| dec_err("missing DNG JXL BasicInfo".to_owned()))?;
                (w, h) = info.size;
                if w == 0 || h == 0 {
                    return Err(dec_err("zero-sized DNG JXL tile/strip".to_owned()));
                }
                bit_depth = info.bit_depth.bits_per_sample();
                is_float = matches!(info.bit_depth, JxlBitDepth::Float { .. });
                extras = info.extra_channels.len();
                let is_gray = dec.embedded_color_profile().is_some_and(|p| {
                    matches!(
                        p,
                        jxl::api::JxlColorProfile::Simple(
                            jxl::api::JxlColorEncoding::GrayscaleColorSpace { .. }
                        )
                    )
                });
                let color_type = if is_gray {
                    main_ch = 1;
                    JxlColorType::Grayscale
                } else {
                    main_ch = 3;
                    JxlColorType::Rgb
                };
                let f32_fmt = Some(JxlDataFormat::F32 {
                    endianness: Endianness::native(),
                });
                let fmt = JxlPixelFormat {
                    color_type,
                    color_data_format: f32_fmt,
                    extra_channel_format: vec![f32_fmt; extras],
                };
                dec.set_pixel_format(fmt)
                    .map_err(|e| dec_err(format!("DNG JXL pixel format error: {e}")))?;
            }
            Event::FrameHeader => {
                (main_f32, extra_f32) = allocate_dng_jxl_planes(w, h, main_ch, extras)?;
                want_px = true;
            }
            Event::FrameComplete { .. } => {
                return Ok(finalize_jxl_frame(
                    (w, h, main_ch, extras),
                    bit_depth,
                    is_float,
                    main_f32,
                    &extra_f32,
                ));
            }
            Event::Complete => return Err(dec_err("empty DNG JXL stream".to_owned())),
        }
    }
}

/// Encodes a single-channel (`8`, `10`, `12`, or `16`-bit) Bayer CFA tile or strip into a
/// bit-exact lossless DNG 1.7 JPEG XL (`Compression = 52546`) codestream via `jixel`.
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] for unsupported bit depths/lengths or
/// [`DngErrorKind::Encode`] if JPEG XL encoding fails.
#[cfg(feature = "jxl")]
pub fn encode_dng_jxl_lossless_gray_u16(
    samples: &[u16],
    width: u32,
    height: u32,
    bits_per_sample: u16,
) -> Result<Vec<u8>, DngError> {
    use jixel::{
        EncodeConfig, Speed, encode_image_gray, encode_image_gray_10bit, encode_image_gray_12bit,
        encode_image_gray_16bit,
    };

    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || w.checked_mul(h) != Some(samples.len()) {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "DNG JXL gray sample buffer length does not match width * height",
        ));
    }
    let cfg = EncodeConfig::default()
        .with_lossless(true)
        .with_speed(Speed::Fastest)
        .with_num_threads(1);
    let res = match bits_per_sample {
        8 => {
            let bytes: Vec<u8> = samples
                .iter()
                .map(|&s| u8::try_from(s.min(255)).unwrap_or(255))
                .collect();
            encode_image_gray(&bytes, w, h, &cfg)
        }
        10 => encode_image_gray_10bit(samples, w, h, &cfg),
        12 => encode_image_gray_12bit(samples, w, h, &cfg),
        16 => encode_image_gray_16bit(samples, w, h, &cfg),
        other => {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                format!(
                    "unsupported DNG JXL grayscale BitsPerSample {other} (expected 8/10/12/16)"
                ),
            ));
        }
    };
    res.map_err(|e| DngError::new(DngErrorKind::Encode, format!("DNG JXL encode failed: {e}")))
}

/// Encodes a 3-channel interleaved (`8`, `10`, `12`, or `16`-bit) `LinearRaw` RGB tile or strip
/// into a lossless DNG 1.7 JPEG XL (`Compression = 52546`) codestream via `jixel`.
///
/// # Errors
///
/// Returns [`DngErrorKind::InvalidInput`] for unsupported bit depths/lengths or
/// [`DngErrorKind::Encode`] if JPEG XL encoding fails.
#[cfg(feature = "jxl")]
pub fn encode_dng_jxl_lossless_rgb_u16(
    samples: &[u16],
    width: u32,
    height: u32,
    bits_per_sample: u16,
) -> Result<Vec<u8>, DngError> {
    use jixel::{
        EncodeConfig, Speed, encode_image, encode_image_10bit, encode_image_12bit,
        encode_image_16bit,
    };

    let (w, h) = (width as usize, height as usize);
    if w == 0 || h == 0 || w.checked_mul(h).and_then(|p| p.checked_mul(3)) != Some(samples.len()) {
        return Err(DngError::new(
            DngErrorKind::InvalidInput,
            "DNG JXL RGB sample buffer length does not match width * height * 3",
        ));
    }
    let cfg = EncodeConfig::default()
        .with_lossless(true)
        .with_speed(Speed::Fastest)
        .with_num_threads(1);
    let res = match bits_per_sample {
        8 => {
            let bytes: Vec<u8> = samples
                .iter()
                .map(|&s| u8::try_from(s.min(255)).unwrap_or(255))
                .collect();
            encode_image(&bytes, w, h, &cfg)
        }
        10 => encode_image_10bit(samples, w, h, &cfg),
        12 => encode_image_12bit(samples, w, h, &cfg),
        16 => encode_image_16bit(samples, w, h, &cfg),
        other => {
            return Err(DngError::new(
                DngErrorKind::InvalidInput,
                format!("unsupported DNG JXL RGB BitsPerSample {other} (expected 8/10/12/16)"),
            ));
        }
    };
    res.map_err(|e| {
        DngError::new(
            DngErrorKind::Encode,
            format!("DNG JXL RGB encode failed: {e}"),
        )
    })
}

/// Decodes a DNG `Compression = 34892` lossy JPEG strip or tile into `(width, height, channels, samples_u16)`.
///
/// # Errors
///
/// Returns [`DngErrorKind::Decode`] if JPEG decoding fails.
#[cfg(feature = "lossy-jpeg")]
pub fn decode_dng_lossy_jpeg_u16(
    jpeg_bytes: &[u8],
) -> Result<(usize, usize, usize, u8, Vec<u16>), DngError> {
    use zune_jpeg::{
        JpegDecoder,
        zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions},
    };

    // Transparently accept SOF3 streams when a hybrid DNG stores lossless tiles.
    if let Ok(lj) = decode_lossless_jpeg(jpeg_bytes) {
        return Ok((lj.width, lj.height, lj.components, lj.precision, lj.samples));
    }
    let opts = DecoderOptions::default();
    let mut dec = JpegDecoder::new_with_options(ZCursor::new(jpeg_bytes), opts);
    dec.decode_headers()
        .map_err(|e| DngError::new(DngErrorKind::Decode, format!("Lossy JPEG header: {e:?}")))?;
    let is_luma = dec.input_colorspace() == Some(ColorSpace::Luma);
    let mut opts2 = DecoderOptions::default().jpeg_set_out_colorspace(if is_luma {
        ColorSpace::Luma
    } else {
        ColorSpace::RGB
    });
    opts2 = opts2.set_max_width(65_535).set_max_height(65_535);
    let mut dec2 = JpegDecoder::new_with_options(ZCursor::new(jpeg_bytes), opts2);
    let raw = dec2
        .decode()
        .map_err(|e| DngError::new(DngErrorKind::Decode, format!("Lossy JPEG decode: {e:?}")))?;
    let (w, h) = dec2
        .dimensions()
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "missing Lossy JPEG dimensions"))?;
    let ch = if is_luma { 1 } else { 3 };
    let expected = w
        .checked_mul(h)
        .and_then(|p| p.checked_mul(ch))
        .ok_or_else(|| DngError::new(DngErrorKind::Decode, "Lossy JPEG size overflow"))?;
    if raw.len() == expected {
        Ok((w, h, ch, 8, raw.into_iter().map(u16::from).collect()))
    } else if raw.len() == expected * 2 {
        let s16 = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&p| u16::from_ne_bytes(p))
            .collect();
        Ok((w, h, ch, 12, s16))
    } else {
        Err(DngError::new(
            DngErrorKind::Decode,
            "unexpected Lossy JPEG decoded channel length",
        ))
    }
}
