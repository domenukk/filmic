use std::borrow::Cow;

use bayer::{BayerDepth, Demosaic, RasterDepth, RasterMut};
use rayon::prelude::*;

use super::RgbBuffer;

/// Decodes RAW Bayer bytes into RGB pixels.
pub fn demosaic_raw<'a>(
    file_bytes: &'a [u8],
    width: u32,
    height: u32,
    buffer: &'a mut RgbBuffer,
) -> Result<Cow<'a, [u8]>, Box<dyn std::error::Error>> {
    if file_bytes.starts_with(&[0xFF, 0xD8]) {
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
        let w = image.width as u32;
        let h = image.height as u32;

        let bayer_cfa = match image.cfa.name.as_str() {
            "RGGB" => bayer::CFA::RGGB,
            "BGGR" => bayer::CFA::BGGR,
            "GRBG" => bayer::CFA::GRBG,
            "GBRG" => bayer::CFA::GBRG,
            _ => bayer::CFA::RGGB,
        };

        match image.data {
            rawloader::RawImageData::Integer(data) => {
                let mut data = data; // Make it mutable

                // Normalize raw data using black/white levels
                for y in 0..h as usize {
                    for x in 0..w as usize {
                        let idx = y * w as usize + x;
                        let val = data[idx];
                        let color = image.cfa.color_at(y, x);
                        let black = image.blacklevels[color];
                        let white = image.whitelevels[color];

                        let normalized = if val <= black {
                            0
                        } else if val >= white {
                            u16::MAX
                        } else {
                            let range = white - black;
                            ((val - black) as u32 * u16::MAX as u32 / range as u32) as u16
                        };
                        data[idx] = normalized;
                    }
                }

                let mut u16_pixels = vec![0u8; (w * h * 3 * 2) as usize];
                let mut raster = RasterMut::new(
                    w as usize,
                    h as usize,
                    RasterDepth::Depth16,
                    &mut u16_pixels,
                );

                let bytes: &[u8] = unsafe {
                    std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2)
                };
                let mut input_cursor = std::io::Cursor::new(bytes);

                bayer::run_demosaic(
                    &mut input_cursor,
                    BayerDepth::Depth16LE,
                    bayer_cfa,
                    Demosaic::Cubic,
                    &mut raster,
                )?;

                // Convert 16-bit to 8-bit by taking high byte
                for (i, chunk) in u16_pixels.chunks_exact(2).enumerate() {
                    let val = u16::from_ne_bytes([chunk[0], chunk[1]]);
                    buffer.pixels[i] = (val >> 8) as u8;
                }

                return Ok(Cow::Owned(buffer.pixels.clone()));
            }
            rawloader::RawImageData::Float(_) => {
                return Err("Float raw data not supported".into());
            }
        }
    }

    // Direct Bayer CFA data: exactly width*height bytes (8-bit) or width*height*2 (16-bit)
    let expected_8bit = (width * height) as usize;
    let expected_16bit = expected_8bit * 2;

    if file_bytes.len() == expected_16bit {
        // 16-bit Bayer: demosaic via the bayer crate
        let mut u16_pixels = vec![0u8; (width * height * 3 * 2) as usize];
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
        for (i, chunk) in u16_pixels.chunks_exact(2).enumerate() {
            let val = u16::from_ne_bytes([chunk[0], chunk[1]]);
            buffer.pixels[i] = (val >> 8) as u8;
        }
        return Ok(Cow::Owned(buffer.pixels.clone()));
    } else if file_bytes.len() == expected_8bit {
        // 8-bit Bayer: upscale to 16-bit and demosaic
        let data_16: Vec<u16> = file_bytes.iter().map(|&b| (b as u16) << 8).collect();
        let bytes_16: &[u8] =
            unsafe { std::slice::from_raw_parts(data_16.as_ptr() as *const u8, data_16.len() * 2) };
        let mut u16_pixels = vec![0u8; (width * height * 3 * 2) as usize];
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
        for (i, chunk) in u16_pixels.chunks_exact(2).enumerate() {
            let val = u16::from_ne_bytes([chunk[0], chunk[1]]);
            buffer.pixels[i] = (val >> 8) as u8;
        }
        return Ok(Cow::Owned(buffer.pixels.clone()));
    }

    Err(format!(
        "Unrecognized raw format: {} bytes (expected DNG/TIFF header, JPEG SOI, or {}×{}={} Bayer bytes)",
        file_bytes.len(), width, height, expected_8bit
    )
    .into())
}

/// Merges multiple Bayer RAW frames into a single high-SNR frame.
#[must_use]
pub fn merge_burst_frames(burst: Vec<&[u8]>, width: u32, height: u32) -> Cow<'_, [u8]> {
    if burst.is_empty() {
        return Cow::Owned(Vec::new());
    }
    if burst.len() == 1 {
        return Cow::Borrowed(burst[0]);
    }

    let base_frame = &burst[0];
    let mut accumulator = vec![0u16; base_frame.len()];

    // Initialize accumulator with the base frame
    for (i, &val) in base_frame.iter().enumerate() {
        accumulator[i] = u16::from(val);
    }

    // Align and accumulate subsequent frames
    for target_frame in burst.iter().skip(1) {
        let offset = crate::alignment::calculate_alignment(base_frame, target_frame, width, height);

        // Multi-threaded accumulation
        accumulator
            .par_chunks_exact_mut(width as usize * 4)
            .enumerate()
            .for_each(|(y, row)| {
                let ty = (y as i32 + offset.dy) as usize;
                if ty < height as usize {
                    for x in 0..width as usize {
                        let tx = (x as i32 + offset.dx) as usize;
                        if tx < width as usize {
                            let idx = x * 4;
                            let target_idx = (ty * width as usize + tx) * 4;

                            row[idx] += u16::from(target_frame[target_idx]);
                            row[idx + 1] += u16::from(target_frame[target_idx + 1]);
                            row[idx + 2] += u16::from(target_frame[target_idx + 2]);
                            row[idx + 3] += u16::from(target_frame[target_idx + 3]);
                        }
                    }
                }
            });
    }

    // Normalize and convert back to u8
    let count = burst.len() as f32;
    let merged: Vec<u8> = accumulator
        .into_par_iter()
        .map(|sum| (f32::from(sum) / count).clamp(0.0, 255.0) as u8)
        .collect();
    Cow::Owned(merged)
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
pub fn export_dng<W: std::io::Write + std::io::Seek>(
    writer: W,
    raw_data: &[u8],
    width: u32,
    height: u32,
) -> Result<(), Box<dyn std::error::Error>> {
    use tiff::encoder::{TiffEncoder, colortype};

    let is_16bit = raw_data.len() == (width * height * 2) as usize;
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

        let u16_data: &[u16] = unsafe {
            std::slice::from_raw_parts(raw_data.as_ptr() as *const u16, raw_data.len() / 2)
        };
        image.write_data(u16_data)?;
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

        image.write_data(raw_data)?;
    }

    Ok(())
}
