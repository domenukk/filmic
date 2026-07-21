use std::borrow::Cow;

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
const DEFAULT_U16: u16 = 0;
const ZERO_U32: u32 = 0;

const MIN_PIXEL_VALUE_F32: f32 = 0.0;
const MAX_PIXEL_VALUE_F32: f32 = 255.0;
const MIN_PIXEL_VALUE_U16: u16 = 0;

/// Decodes RAW Bayer bytes into RGB pixels.
///
/// # Errors
///
/// Returns an error if the input format is unrecognized or the buffer dimensions
/// don't match the expected Bayer layout.
// Multi-format RAW decoding (DNG/TIFF, JPEG, 8-bit/16-bit Bayer) requires
// handling each variant inline to avoid unnecessary allocations.
#[allow(clippy::too_many_lines)]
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
    if let Ok(mut image) = rawloader::decode(&mut cursor) {
        #[allow(clippy::cast_possible_truncation)] // rawloader image dimensions are bounded
        let w = image.width as u32;
        #[allow(clippy::cast_possible_truncation)]
        let h = image.height as u32;

        // Resize the output buffer to match the actual decoded image dimensions
        *buffer = RgbBuffer::try_new_rgb(w, h)?;

        let bayer_cfa = match image.cfa.name.as_str() {
            CFA_NAME_BGGR_STR => bayer::CFA::BGGR,
            CFA_NAME_GRBG_STR => bayer::CFA::GRBG,
            CFA_NAME_GBRG_STR => bayer::CFA::GBRG,
            // RGGB is the most common Bayer pattern; use it as the default.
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

                let u16_pixels_size = (w as usize)
                    .checked_mul(h as usize)
                    .and_then(|n| n.checked_mul(RGB_CHANNELS as usize))
                    .and_then(|n| n.checked_mul(BYTES_PER_U16_U32 as usize))
                    .ok_or("Buffer size overflow")?;
                let mut u16_pixels = vec![DEFAULT_U8; u16_pixels_size];
                let mut raster = RasterMut::new(
                    w as usize,
                    h as usize,
                    RasterDepth::Depth16,
                    &mut u16_pixels,
                );

                let bytes: &[u8] = bytemuck::cast_slice(data);
                let mut input_cursor = std::io::Cursor::new(bytes);

                bayer::run_demosaic(
                    &mut input_cursor,
                    BayerDepth::Depth16LE,
                    bayer_cfa,
                    Demosaic::Cubic,
                    &mut raster,
                )?;

                // Convert 16-bit to 8-bit by taking high byte
                for (i, chunk) in u16_pixels.chunks_exact(BYTES_PER_U16_USIZE).enumerate() {
                    let val = u16::from_le_bytes([chunk[FIRST_INDEX], chunk[SECOND_INDEX]]);
                    // Right-shift by 8 always produces a value in [0, 255]
                    #[allow(clippy::cast_possible_truncation)]
                    {
                        buffer.pixels[i] = (val >> BITS_PER_BYTE) as u8;
                    }
                }

                return Ok(Cow::Owned(buffer.pixels.clone()));
            }
            rawloader::RawImageData::Float(_) => {
                return Err("Float raw data not supported".into());
            }
        }
    }

    // Direct Bayer CFA data: exactly width*height bytes (8-bit) or width*height*2 (16-bit)
    let expected_8bit = (width as usize)
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow")?;
    let expected_16bit = expected_8bit
        .checked_mul(BYTES_PER_U16_USIZE)
        .ok_or("Buffer size overflow")?;

    if file_bytes.len() == expected_16bit {
        // 16-bit Bayer: demosaic via the bayer crate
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
        let mut input_cursor = std::io::Cursor::new(file_bytes);
        bayer::run_demosaic(
            &mut input_cursor,
            BayerDepth::Depth16LE,
            bayer::CFA::RGGB,
            Demosaic::Cubic,
            &mut raster,
        )?;
        for (i, chunk) in u16_pixels.chunks_exact(BYTES_PER_U16_USIZE).enumerate() {
            let val = u16::from_le_bytes([chunk[FIRST_INDEX], chunk[SECOND_INDEX]]);
            // Right-shift by 8 always produces a value in [0, 255]
            #[allow(clippy::cast_possible_truncation)]
            {
                buffer.pixels[i] = (val >> BITS_PER_BYTE) as u8;
            }
        }
        return Ok(Cow::Owned(buffer.pixels.clone()));
    } else if file_bytes.len() == expected_8bit {
        // 8-bit Bayer: upscale to 16-bit and demosaic
        let data_16: Vec<u16> = file_bytes
            .iter()
            .map(|&b| u16::from(b) << BITS_PER_BYTE)
            .collect();
        let bytes_16: &[u8] = bytemuck::cast_slice(&data_16);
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
        let mut input_cursor = std::io::Cursor::new(bytes_16);
        bayer::run_demosaic(
            &mut input_cursor,
            BayerDepth::Depth16LE,
            bayer::CFA::RGGB,
            Demosaic::Cubic,
            &mut raster,
        )?;
        for (i, chunk) in u16_pixels.chunks_exact(BYTES_PER_U16_USIZE).enumerate() {
            let val = u16::from_le_bytes([chunk[FIRST_INDEX], chunk[SECOND_INDEX]]);
            // Right-shift by 8 always produces a value in [0, 255]
            #[allow(clippy::cast_possible_truncation)]
            {
                buffer.pixels[i] = (val >> BITS_PER_BYTE) as u8;
            }
        }
        return Ok(Cow::Owned(buffer.pixels.clone()));
    }

    let input_len = file_bytes.len();
    Err(format!(
        "Unrecognized raw format: {input_len} bytes (expected DNG/TIFF header, JPEG SOI, or {width}×{height}={expected_8bit} Bayer bytes)"
    )
    .into())
}

/// Merges multiple RGBA frames into a single high-SNR frame via temporal averaging.
///
/// # Input Format
///
/// Each frame in `burst` must contain RGBA data (4 bytes per pixel) as produced by
/// the camera hardware buffer. Raw Bayer data must be demosaiced to RGBA before
/// calling this function.
///
/// # Errors
///
/// Returns an error if any frame is shorter than the expected dimensions.
#[allow(clippy::needless_pass_by_value)] // JNI caller constructs Vec at the boundary
pub fn merge_burst_frames(
    burst: Vec<&[u8]>,
    width: u32,
    height: u32,
) -> Result<Cow<'_, [u8]>, Box<dyn std::error::Error>> {
    if burst.is_empty() {
        return Ok(Cow::Owned(Vec::new()));
    }
    if burst.len() == SINGLE_FRAME {
        return Ok(Cow::Borrowed(burst[FIRST_INDEX]));
    }

    let chunk_size = (width as usize)
        .checked_mul(RGBA_CHANNELS)
        .ok_or("Buffer size overflow")?;
    let expected_len = chunk_size
        .checked_mul(height as usize)
        .ok_or("Buffer size overflow")?;

    for (idx, frame) in burst.iter().enumerate() {
        if frame.len() < expected_len {
            let frame_len = frame.len();
            return Err(format!(
                "Burst frame at index {idx} length {frame_len} is shorter than expected bounds {expected_len}"
            )
            .into());
        }
    }

    let base_frame = &burst[FIRST_INDEX];

    let mut accumulator = vec![DEFAULT_U16; expected_len];

    // Initialize accumulator with the base frame
    for (i, &val) in base_frame.iter().take(expected_len).enumerate() {
        accumulator[i] = u16::from(val);
    }

    // Align and accumulate subsequent frames
    for target_frame in burst.iter().skip(SINGLE_FRAME) {
        let offset = crate::alignment::calculate_alignment(base_frame, target_frame, width, height);

        // Multi-threaded accumulation
        accumulator
            .par_chunks_exact_mut(chunk_size)
            .enumerate()
            .for_each(|(y, row)| {
                // Image dimensions are bounded by u32, so y fits in i32
                #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
                let ty = y as i32 + offset.dy;
                // ty was just checked >= 0
                #[allow(clippy::cast_sign_loss)]
                if ty >= 0 && (ty as usize) < height as usize {
                    for x in 0..width as usize {
                        #[allow(clippy::cast_possible_wrap, clippy::cast_possible_truncation)]
                        let tx = x as i32 + offset.dx;
                        #[allow(clippy::cast_sign_loss)]
                        if tx >= 0 && (tx as usize) < width as usize {
                            let idx = x * RGBA_CHANNELS;
                            // ty and tx verified non-negative above
                            #[allow(clippy::cast_sign_loss)]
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

    // Normalize and convert back to u8
    #[allow(clippy::cast_precision_loss)] // burst count is always small (< 20 frames)
    let count = burst.len() as f32;
    let merged: Vec<u8> = accumulator
        .into_par_iter()
        .map(|sum| {
            // clamp guarantees value is in [0.0, 255.0]
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            {
                (f32::from(sum) / count).clamp(MIN_PIXEL_VALUE_F32, MAX_PIXEL_VALUE_F32) as u8
            }
        })
        .collect();
    Ok(Cow::Owned(merged))
}

const DNG_VERSION_TAG: u16 = 0xC612;
const CFA_PATTERN_TAG: u16 = 0x828E;
const WHITE_LEVEL_TAG: u16 = 0xC61D;
const CFA_PHOTOMETRIC_INTERPRETATION: u16 = 32803;
const DNG_VERSION_VALUE: &[u8] = &[1, 4, 0, 0];
const CFA_PATTERN_RGGB: &[u8] = &[0, 1, 1, 2];
const WHITE_LEVEL_16BIT: u32 = 65535;
const WHITE_LEVEL_8BIT: u32 = 255;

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

        // DNG specific tags
        dir.write_tag(tiff::tags::Tag::Unknown(DNG_VERSION_TAG), DNG_VERSION_VALUE)?;
        dir.write_tag(tiff::tags::Tag::Unknown(CFA_PATTERN_TAG), CFA_PATTERN_RGGB)?;
        dir.write_tag(tiff::tags::Tag::Unknown(WHITE_LEVEL_TAG), WHITE_LEVEL_16BIT)?;

        // Override PhotometricInterpretation to CFA
        dir.write_tag(
            tiff::tags::Tag::PhotometricInterpretation,
            CFA_PHOTOMETRIC_INTERPRETATION,
        )?;

        let u16_data: Vec<u16> = raw_data
            .chunks_exact(BYTES_PER_U16_USIZE)
            .map(|chunk| u16::from_le_bytes([chunk[FIRST_INDEX], chunk[SECOND_INDEX]]))
            .collect();
        image.write_data(&u16_data)?;
    } else {
        let mut image = encoder.new_image::<colortype::Gray8>(width, height)?;
        let dir = image.encoder();

        // DNG specific tags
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
pub fn normalize_raw_image(
    width: usize,
    height: usize,
    cfa: &rawloader::CFA,
    blacklevels: &[u16; CFA_CHANNELS],
    whitelevels: &[u16; CFA_CHANNELS],
    data: &mut [u16],
) {
    for y in 0..height {
        for x in 0..width {
            let idx = y * width + x;
            if idx < data.len() {
                let val = u32::from(data[idx]);
                let color = cfa.color_at(y, x);
                if color >= CFA_CHANNELS {
                    continue;
                }
                let black = u32::from(blacklevels[color]);
                let white = u32::from(whitelevels[color]);

                let normalized = if val <= black {
                    MIN_PIXEL_VALUE_U16
                } else if val >= white {
                    u16::MAX
                } else {
                    let range = white - black;
                    if range > ZERO_U32 {
                        // Normalized value is in [0, u16::MAX] by construction
                        #[allow(clippy::cast_possible_truncation)]
                        {
                            ((val - black) * u32::from(u16::MAX) / range) as u16
                        }
                    } else {
                        MIN_PIXEL_VALUE_U16
                    }
                };
                data[idx] = normalized;
            }
        }
    }
}
