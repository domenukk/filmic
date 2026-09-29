use std::{borrow::Cow, mem};

#[cfg(not(target_arch = "wasm32"))]
use bayer::{BayerDepth, Demosaic, RasterDepth, RasterMut};
#[cfg(target_arch = "wasm32")]
mod bayer {
    #[derive(Clone, Copy)]
    pub enum BayerDepth {
        Depth16LE,
    }
    #[derive(Clone, Copy)]
    pub enum CFA {
        BGGR,
        GRBG,
        GBRG,
        RGGB,
    }
    #[derive(Clone, Copy)]
    pub enum Demosaic {
        Cubic,
    }
    #[derive(Clone, Copy)]
    pub enum RasterDepth {
        Depth16,
    }
    pub struct RasterMut<'a> {
        pub buf: &'a mut [u8],
    }
    impl<'a> RasterMut<'a> {
        pub fn new(_w: usize, _h: usize, _depth: RasterDepth, buf: &'a mut [u8]) -> Self {
            Self { buf }
        }
    }
    pub fn run_demosaic(
        r: &mut dyn std::io::Read,
        _depth: BayerDepth,
        _cfa: CFA,
        _alg: Demosaic,
        dst: &mut RasterMut<'_>,
    ) -> Result<(), String> {
        let mut src = Vec::new();
        r.read_to_end(&mut src).map_err(|e| e.to_string())?;
        for (i, chunk) in dst.buf.chunks_exact_mut(6).enumerate() {
            let b0 = src.get(i * 2).copied().unwrap_or(0);
            let b1 = src.get(i * 2 + 1).copied().unwrap_or(0);
            chunk.copy_from_slice(&[b0, b1, b0, b1, b0, b1]);
        }
        Ok(())
    }
}
#[cfg(target_arch = "wasm32")]
use bayer::{BayerDepth, Demosaic, RasterDepth, RasterMut};
use rayon::prelude::*;

use super::RgbBuffer;

pub const CFA_CHANNELS: usize = 4;
pub const RGB_CHANNELS: u32 = 3;
pub const RGBA_CHANNELS: usize = 4;
pub const SINGLE_FRAME: usize = 1;

const JPEG_SOI_MARKER: &[u8] = &[0xFF, 0xD8];
const CFA_NAME_BGGR_STR: &str = "BGGR";
const CFA_NAME_GRBG_STR: &str = "GRBG";
const CFA_NAME_GBRG_STR: &str = "GBRG";

const BYTES_PER_U16_U32: u32 = 2;
const BYTES_PER_U16_USIZE: usize = 2;
const BITS_PER_BYTE: usize = 8;
const FIRST_INDEX: usize = 0;
const SECOND_INDEX: usize = 1;
const THIRD_INDEX: usize = 2;
const FOURTH_INDEX: usize = 3;

const DEFAULT_U8: u8 = 0;
const ZERO_U32: u32 = 0;

const MIN_PIXEL_VALUE_F32: f32 = 0.0;
const MAX_PIXEL_VALUE_F32: f32 = 255.0;
const MIN_PIXEL_VALUE_U16: u16 = 0;

/// Converts interleaved 16-bit-LE RGB pixel bytes to 8-bit by taking the high byte.
///
/// The input is raw bytes from a `RasterDepth::Depth16` raster (little-endian u16
/// values packed as `[lo, hi, lo, hi, …]`). Each u16 is right-shifted by 8, which
/// always yields a value in `[0, 255]`.
/// Scales a slice of 16-bit LE bytes down to 8-bit by taking the high byte (`[lo, hi] -> hi`).
fn scale_16bit_to_8bit(u16_bytes: &[u8]) -> Vec<u8> {
    u16_bytes
        .as_chunks::<BYTES_PER_U16_USIZE>()
        .0
        .iter()
        .map(|chunk| chunk[SECOND_INDEX])
        .collect()
}

/// Converts raw Bayer CFA image data to RGB pixels via demosaicing.
///
/// Accepts JPEG, DNG/TIFF, or raw 8/16-bit Bayer buffers and writes the
/// decoded RGB result into `buffer`.
///
/// # Errors
///
/// Returns an error if the input format is unrecognized or buffer dimensions
/// don't match the expected Bayer layout.
pub fn demosaic_raw<'a>(
    file_bytes: &'a [u8],
    width: u32,
    height: u32,
    buffer: &'a mut RgbBuffer,
) -> Result<Cow<'a, [u8]>, Box<dyn std::error::Error>> {
    if file_bytes.starts_with(JPEG_SOI_MARKER) {
        let img = image::load_from_memory(file_bytes).map_err(|e| e.to_string())?;
        let rgb = img.to_rgb8();
        let (w, h) = (rgb.width(), rgb.height());
        buffer.width = w;
        buffer.height = h;
        buffer.pixels = rgb.into_raw();
        return Ok(Cow::Borrowed(&buffer.pixels));
    }

    let mut cursor = std::io::Cursor::new(file_bytes);
    if let Ok(image) = rawloader::decode(&mut cursor) {
        return demosaic_decoded_raw_image(image, buffer);
    }

    // Direct Bayer CFA data: exactly width*height bytes (8-bit) or width*height*2 (16-bit)
    let expected_8bit = (width as usize)
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow")?;
    let expected_16bit = expected_8bit
        .checked_mul(BYTES_PER_U16_USIZE)
        .ok_or("Buffer size overflow")?;

    if file_bytes.len() == expected_16bit {
        buffer.pixels = demosaic_bayer_u16_le(file_bytes, width, height, bayer::CFA::RGGB)?;
        return Ok(Cow::Owned(mem::take(&mut buffer.pixels)));
    } else if file_bytes.len() == expected_8bit {
        let mut data_16: Vec<u16> = Vec::with_capacity(expected_8bit);
        data_16.extend(file_bytes.iter().map(|&b| u16::from(b) << BITS_PER_BYTE));
        let bytes_16: &[u8] = bytemuck::cast_slice(&data_16);
        buffer.pixels = demosaic_bayer_u16_le(bytes_16, width, height, bayer::CFA::RGGB)?;
        return Ok(Cow::Owned(mem::take(&mut buffer.pixels)));
    }

    let input_len = file_bytes.len();
    Err(format!(
        "Unrecognized raw format: {input_len} bytes (expected DNG/TIFF header, JPEG SOI, or {width}×{height}={expected_8bit} Bayer bytes)"
    )
    .into())
}

fn demosaic_decoded_raw_image(
    mut image: rawloader::RawImage,
    buffer: &mut RgbBuffer,
) -> Result<Cow<'static, [u8]>, Box<dyn std::error::Error>> {
    let w = u32::try_from(image.width).map_err(|_| "RAW width overflows u32")?;
    let h = u32::try_from(image.height).map_err(|_| "RAW height overflows u32")?;
    *buffer = RgbBuffer::try_new_rgb(w, h)?;

    let bayer_cfa = match image.cfa.name.as_str() {
        CFA_NAME_BGGR_STR => bayer::CFA::BGGR,
        CFA_NAME_GRBG_STR => bayer::CFA::GRBG,
        CFA_NAME_GBRG_STR => bayer::CFA::GBRG,
        _ => bayer::CFA::RGGB,
    };

    match image.data {
        rawloader::RawImageData::Integer(ref mut data) => {
            normalize_raw_image(
                image.width,
                image.height,
                &image.cfa,
                &image.blacklevels,
                &image.whitelevels,
                data,
            );
            let bytes: &[u8] = bytemuck::cast_slice(data);
            buffer.pixels = demosaic_bayer_u16_le(bytes, w, h, bayer_cfa)?;
            Ok(Cow::Owned(mem::take(&mut buffer.pixels)))
        }
        rawloader::RawImageData::Float(_) => Err("Float raw data not supported".into()),
    }
}

fn demosaic_bayer_u16_le(
    u16_le_bytes: &[u8],
    width: u32,
    height: u32,
    bayer_cfa: bayer::CFA,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let u16_pixels_size = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(RGB_CHANNELS as usize))
        .and_then(|n| n.checked_mul(BYTES_PER_U16_U32 as usize))
        .ok_or("Buffer size overflow")?;
    let mut u16_pixels = vec![DEFAULT_U8; u16_pixels_size];
    let mut raster = RasterMut::new(
        width as usize,
        height as usize,
        RasterDepth::Depth16,
        &mut u16_pixels,
    );
    let mut input_cursor = std::io::Cursor::new(u16_le_bytes);
    bayer::run_demosaic(
        &mut input_cursor,
        BayerDepth::Depth16LE,
        bayer_cfa,
        Demosaic::Cubic,
        &mut raster,
    )?;
    Ok(scale_16bit_to_8bit(&u16_pixels))
}

/// Merges multiple RGBA or Bayer RAW frames into a single high-SNR frame via temporal averaging.
///
/// # Input Format
///
/// Supports:
/// - RGBA frames (`width * height * 4` bytes) with spatial alignment
/// - 16-bit LE Bayer frames (`width * height * 2` bytes)
/// - 8-bit Bayer frames (`width * height` bytes)
///
/// # Errors
///
/// Returns an error if any frame is shorter than the expected dimensions.
// NOLINT: JNI and FFI callers construct an owned Vec<&[u8]> at the boundary.
#[expect(
    clippy::needless_pass_by_value,
    reason = "JNI and FFI callers pass an owned Vec of frame slices at the boundary"
)]
pub fn merge_burst_frames(
    burst: Vec<&[u8]>,
    width: u32,
    height: u32,
) -> Result<Cow<'_, [u8]>, Box<dyn std::error::Error>> {
    if burst.is_empty() {
        return Ok(Cow::Owned(Vec::new()));
    }

    let pixel_count = (width as usize)
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow")?;
    let expected_16bit = pixel_count
        .checked_mul(BYTES_PER_U16_USIZE)
        .ok_or("Buffer size overflow")?;

    let mut first_cursor = std::io::Cursor::new(burst[FIRST_INDEX]);
    if rawloader::decode(&mut first_cursor).is_ok() {
        return merge_dng_burst_frames(&burst, pixel_count, expected_16bit).map(Cow::Owned);
    }

    if burst.len() == SINGLE_FRAME {
        return Ok(Cow::Borrowed(burst[FIRST_INDEX]));
    }

    let base_len = burst[FIRST_INDEX].len();
    if base_len == expected_16bit && burst.iter().all(|f| f.len() == expected_16bit) {
        return Ok(Cow::Owned(merge_bayer_16bit_burst(
            &burst,
            pixel_count,
            expected_16bit,
        )));
    }
    if base_len == pixel_count && burst.iter().all(|f| f.len() == pixel_count) {
        return Ok(Cow::Owned(merge_bayer_8bit_burst(&burst, pixel_count)));
    }

    merge_aligned_rgba_burst(&burst, width, height).map(Cow::Owned)
}

// SAFETY-OF-CAST: Averaged u32 sum divided by frame count is clamped to u16::MAX.
#[expect(
    clippy::cast_possible_truncation,
    reason = "averaged u32 sum is clamped to u16::MAX before casting to u16"
)]
fn merge_dng_burst_frames(
    burst: &[&[u8]],
    pixel_count: usize,
    expected_16bit: usize,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let count = u32::try_from(burst.len()).unwrap_or(1).max(1);
    let mut accum = vec![0u32; pixel_count];
    for frame in burst {
        let mut cursor = std::io::Cursor::new(*frame);
        let mut decoded = rawloader::decode(&mut cursor)?;
        let rawloader::RawImageData::Integer(ref mut data) = decoded.data else {
            return Err("Floating-point DNG data not supported in burst merge".into());
        };
        if data.len() != pixel_count {
            return Err(format!(
                "DNG burst frame pixel count {} does not match expected {}",
                data.len(),
                pixel_count
            )
            .into());
        }
        normalize_raw_image(
            decoded.width,
            decoded.height,
            &decoded.cfa,
            &decoded.blacklevels,
            &decoded.whitelevels,
            data,
        );
        for (acc, &sample) in accum.iter_mut().zip(data.iter()) {
            *acc += u32::from(sample);
        }
    }
    let mut merged = Vec::with_capacity(expected_16bit);
    for sum in accum {
        let avg = (sum / count).min(u32::from(u16::MAX)) as u16;
        merged.extend_from_slice(&avg.to_le_bytes());
    }
    Ok(merged)
}

// SAFETY-OF-CAST: Averaged u32 sum divided by frame count is clamped to u16::MAX.
#[expect(
    clippy::cast_possible_truncation,
    reason = "averaged u32 sum is clamped to u16::MAX before casting to u16"
)]
fn merge_bayer_16bit_burst(burst: &[&[u8]], pixel_count: usize, expected_16bit: usize) -> Vec<u8> {
    let count = u32::try_from(burst.len()).unwrap_or(1).max(1);
    let mut accum = vec![0u32; pixel_count];
    for frame in burst {
        for (acc, chunk) in accum
            .iter_mut()
            .zip(frame.as_chunks::<BYTES_PER_U16_USIZE>().0)
        {
            *acc += u32::from(u16::from_le_bytes([
                chunk[FIRST_INDEX],
                chunk[SECOND_INDEX],
            ]));
        }
    }
    let mut merged = Vec::with_capacity(expected_16bit);
    for sum in accum {
        let avg = (sum / count).min(u32::from(u16::MAX)) as u16;
        merged.extend_from_slice(&avg.to_le_bytes());
    }
    merged
}

// SAFETY-OF-CAST: Averaged u16 sum of u8 samples divided by frame count is in [0, 255].
#[expect(
    clippy::cast_possible_truncation,
    reason = "averaged u16 sum of u8 samples divided by frame count is in [0, 255]"
)]
fn merge_bayer_8bit_burst(burst: &[&[u8]], pixel_count: usize) -> Vec<u8> {
    let count = u16::try_from(burst.len()).unwrap_or(1).max(1);
    let mut accum = vec![0u16; pixel_count];
    for frame in burst {
        for (acc, &val) in accum.iter_mut().zip(frame.iter()) {
            *acc += u16::from(val);
        }
    }
    accum.into_iter().map(|sum| (sum / count) as u8).collect()
}

// SAFETY-OF-CAST: Bounded image coordinates and clamped [0.0, 255.0] pixel averages fit in i32/usize/u8.
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    reason = "bounded image coordinates and clamped [0.0, 255.0] pixel averages fit in i32/usize/u8"
)]
fn merge_aligned_rgba_burst(
    burst: &[&[u8]],
    width: u32,
    height: u32,
) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let chunk_size = (width as usize)
        .checked_mul(RGBA_CHANNELS)
        .ok_or("Buffer size overflow")?;
    let expected_rgba = chunk_size
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow")?;

    for (idx, frame) in burst.iter().enumerate() {
        if frame.len() < expected_rgba {
            let frame_len = frame.len();
            return Err(format!(
                "Burst frame at index {idx} length {frame_len} is shorter than expected bounds {expected_rgba}"
            )
            .into());
        }
    }

    let base_frame = &burst[FIRST_INDEX];
    let mut accumulator: Vec<u16> = base_frame
        .iter()
        .take(expected_rgba)
        .map(|&v| u16::from(v))
        .collect();

    for target_frame in burst.iter().skip(SINGLE_FRAME) {
        let offset = crate::alignment::calculate_alignment(base_frame, target_frame, width, height);

        accumulator
            .par_chunks_exact_mut(chunk_size)
            .enumerate()
            .for_each(|(y, row)| {
                let ty = y as i32 + offset.dy;
                if ty >= 0 && (ty as usize) < height as usize {
                    for x in 0..width as usize {
                        let tx = x as i32 + offset.dx;
                        if tx >= 0 && (tx as usize) < width as usize {
                            let idx = x * RGBA_CHANNELS;
                            let target_idx =
                                (ty as usize * width as usize + tx as usize) * RGBA_CHANNELS;

                            row[idx] += u16::from(target_frame[target_idx]);
                            row[idx + SECOND_INDEX] +=
                                u16::from(target_frame[target_idx + SECOND_INDEX]);
                            row[idx + THIRD_INDEX] +=
                                u16::from(target_frame[target_idx + THIRD_INDEX]);
                            row[idx + FOURTH_INDEX] +=
                                u16::from(target_frame[target_idx + FOURTH_INDEX]);
                        }
                    }
                }
            });
    }

    let inv_count = 1.0 / burst.len() as f32;
    let merged: Vec<u8> = accumulator
        .into_par_iter()
        .map(|sum| {
            (f32::from(sum) * inv_count).clamp(MIN_PIXEL_VALUE_F32, MAX_PIXEL_VALUE_F32) as u8
        })
        .collect();
    Ok(merged)
}

const DNG_VERSION_TAG: u16 = 0xC612;
const CFA_PATTERN_TAG: u16 = 0x828E;
const WHITE_LEVEL_TAG: u16 = 0xC61D;
const CFA_PHOTOMETRIC_INTERPRETATION: u16 = 32803;
const DNG_VERSION_VALUE: &[u8] = &[1, 4, 0, 0];
const CFA_PATTERN_RGGB: &[u8] = &[0, 1, 1, 2];
const WHITE_LEVEL_16BIT: u32 = 65535;
const WHITE_LEVEL_8BIT: u32 = 255;
const DNG_CAMERA_MAKE: &str = "Filmic";
const DNG_CAMERA_MODEL: &str = "Filmic Digital Negative";

/// Exports raw Bayer data as a DNG file.
///
/// # Errors
///
/// Returns an error if the raw data length doesn't match the expected dimensions
/// or if TIFF encoding fails.
pub fn export_dng<W: std::io::Write + std::io::Seek>(
    writer: W,
    raw_data: &[u8],
    width: u32,
    height: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    use tiff::encoder::{TiffEncoder, colortype};

    let length = (width as usize)
        .checked_mul(height as usize)
        .and_then(|n| n.checked_mul(BYTES_PER_U16_U32 as usize));
    let is_16bit = match length {
        Some(len) => raw_data.len() == len,
        None => return Err("Buffer size overflow".into()),
    };
    let mut encoder = TiffEncoder::new(writer)?;

    if is_16bit {
        let mut image = encoder.new_image::<colortype::Gray16>(width, height)?;
        let dir = image.encoder();

        // DNG specific & required TIFF/DNG camera identification tags
        dir.write_tag(tiff::tags::Tag::Make, DNG_CAMERA_MAKE)?;
        dir.write_tag(tiff::tags::Tag::Model, DNG_CAMERA_MODEL)?;
        dir.write_tag(tiff::tags::Tag::Unknown(DNG_VERSION_TAG), DNG_VERSION_VALUE)?;
        dir.write_tag(tiff::tags::Tag::Unknown(CFA_PATTERN_TAG), CFA_PATTERN_RGGB)?;
        dir.write_tag(tiff::tags::Tag::Unknown(WHITE_LEVEL_TAG), WHITE_LEVEL_16BIT)?;

        // Override PhotometricInterpretation to CFA
        dir.write_tag(
            tiff::tags::Tag::PhotometricInterpretation,
            CFA_PHOTOMETRIC_INTERPRETATION,
        )?;

        let u16_data: Vec<u16> = raw_data
            .as_chunks::<BYTES_PER_U16_USIZE>()
            .0
            .iter()
            .map(|chunk| u16::from_le_bytes([chunk[FIRST_INDEX], chunk[SECOND_INDEX]]))
            .collect();
        image.write_data(&u16_data)?;
    } else {
        let mut image = encoder.new_image::<colortype::Gray8>(width, height)?;
        let dir = image.encoder();

        // DNG specific & required TIFF/DNG camera identification tags
        dir.write_tag(tiff::tags::Tag::Make, DNG_CAMERA_MAKE)?;
        dir.write_tag(tiff::tags::Tag::Model, DNG_CAMERA_MODEL)?;
        dir.write_tag(tiff::tags::Tag::Unknown(DNG_VERSION_TAG), DNG_VERSION_VALUE)?;
        dir.write_tag(tiff::tags::Tag::Unknown(CFA_PATTERN_TAG), CFA_PATTERN_RGGB)?;
        dir.write_tag(tiff::tags::Tag::Unknown(WHITE_LEVEL_TAG), WHITE_LEVEL_8BIT)?;

        // Override PhotometricInterpretation to CFA
        dir.write_tag(
            tiff::tags::Tag::PhotometricInterpretation,
            CFA_PHOTOMETRIC_INTERPRETATION,
        )?;

        let expected_8bit_len = (width as usize)
            .checked_mul(height as usize)
            .ok_or("Buffer size overflow")?;
        if raw_data.len() != expected_8bit_len {
            let data_len = raw_data.len();
            return Err(format!(
                "8-bit raw data length {data_len} does not match expected {width}×{height}={expected_8bit_len}"
            ).into());
        }
        image.write_data(raw_data)?;
    }

    Ok(())
}

/// Normalizes raw uncompressed integer Bayer data from sensor black/white levels to full 16-bit range [0, 65535].
///
/// # Panics
///
/// Panics if `data.len() != width * height`.
pub fn normalize_raw_image(
    width: usize,
    height: usize,
    cfa: &rawloader::CFA,
    blacklevels: &[u16; CFA_CHANNELS],
    whitelevels: &[u16; CFA_CHANNELS],
    data: &mut [u16],
) {
    assert_eq!(
        data.len(),
        width * height,
        "raw data length must match width × height"
    );

    if data.is_empty() {
        return;
    }

    data.par_chunks_exact_mut(width)
        .enumerate()
        .for_each(|(y, row)| {
            for (x, pixel) in row.iter_mut().enumerate() {
                let color = cfa.color_at(y, x);
                if color >= CFA_CHANNELS {
                    continue;
                }
                let val = u32::from(*pixel);
                let black = u32::from(blacklevels[color]);
                let white = u32::from(whitelevels[color]);

                *pixel = if val <= black {
                    MIN_PIXEL_VALUE_U16
                } else if val >= white {
                    u16::MAX
                } else {
                    let range = white - black;
                    if range > ZERO_U32 {
                        u16::try_from((val - black) * u32::from(u16::MAX) / range)
                            .unwrap_or(u16::MAX)
                    } else {
                        MIN_PIXEL_VALUE_U16
                    }
                };
            }
        });
}
