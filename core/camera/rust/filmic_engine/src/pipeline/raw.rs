use std::borrow::Cow;

use bayer::{BayerDepth, CFA, Demosaic, RasterDepth, RasterMut};
use rayon::prelude::*;

use super::RgbBuffer;

/// Decodes RAW Bayer bytes into RGB pixels.
pub fn demosaic_raw<'a>(
    file_bytes: &'a [u8],
    width: u32,
    height: u32,
    buffer: &'a mut RgbBuffer,
) -> Result<Cow<'a, [u8]>, Box<dyn std::error::Error>> {
    let expected_rgba_len = (width * height * 3) as usize;
    let expected_bayer16_len = (width * height * 2) as usize;
    let expected_bayer8_len = (width * height) as usize;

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
                return Err("Float raw data not supported yet".into());
            }
        }
    }

    // Fallback for raw bytes without headers
    let mut raw_bytes: Cow<[u8]> = Cow::Borrowed(file_bytes);

    if raw_bytes.len() == expected_bayer8_len {
        let mut cursor = std::io::Cursor::new(raw_bytes.as_ref());
        let mut raster = RasterMut::new(
            width as usize,
            height as usize,
            RasterDepth::Depth8,
            &mut buffer.pixels,
        );
        bayer::run_demosaic(
            &mut cursor,
            BayerDepth::Depth8,
            CFA::RGGB,
            Demosaic::Cubic,
            &mut raster,
        )?;
        raw_bytes = Cow::Owned(buffer.pixels.clone());
    } else if raw_bytes.len() == expected_bayer16_len {
        let mut cursor = std::io::Cursor::new(raw_bytes.as_ref());
        let mut u16_pixels = vec![0u8; (width * height * 3 * 2) as usize];
        let mut raster = RasterMut::new(
            width as usize,
            height as usize,
            RasterDepth::Depth16,
            &mut u16_pixels,
        );
        bayer::run_demosaic(
            &mut cursor,
            BayerDepth::Depth16LE,
            CFA::RGGB,
            Demosaic::Cubic,
            &mut raster,
        )?;

        let mut max_val = 0u16;
        for chunk in u16_pixels.chunks_exact(2) {
            let val = u16::from_le_bytes([chunk[0], chunk[1]]);
            if val > max_val {
                max_val = val;
            }
        }

        if max_val > 0 {
            let scale = 255.0 / f64::from(max_val);
            for (i, chunk) in u16_pixels.chunks_exact(2).enumerate() {
                let val = u16::from_le_bytes([chunk[0], chunk[1]]);
                buffer.pixels[i] = (f64::from(val) * scale).clamp(0.0, 255.0) as u8;
            }
        } else {
            buffer.pixels.fill(0);
        }
        raw_bytes = Cow::Owned(buffer.pixels.clone());
    } else {
        if raw_bytes.len() < expected_rgba_len {
            let mut owned = raw_bytes.into_owned();
            owned.resize(expected_rgba_len, 128);
            raw_bytes = Cow::Owned(owned);
        }
    }

    // Use bayer crate to demosaic
    // Assuming RGGB pattern.
    let mut cursor = std::io::Cursor::new(raw_bytes.as_ref());
    let mut raster = RasterMut::new(
        width as usize,
        height as usize,
        RasterDepth::Depth8,
        &mut buffer.pixels,
    );

    bayer::demosaic::linear::run(
        &mut cursor,
        bayer::BayerDepth::Depth8,
        CFA::RGGB,
        &mut raster,
    )?;

    Ok(raw_bytes)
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
        dir.write_tag(tiff::tags::Tag::Unknown(0xC612), &[1u8, 4, 0, 0][..])?; // DNGVersion
        dir.write_tag(tiff::tags::Tag::Unknown(0x828E), &[0u8, 1, 1, 2][..])?; // CFAPattern (RGGB)
        dir.write_tag(tiff::tags::Tag::Unknown(0xC61D), 65535u32)?; // WhiteLevel

        // Override PhotometricInterpretation to CFA
        dir.write_tag(tiff::tags::Tag::PhotometricInterpretation, 32803u16)?;

        let u16_data: &[u16] = unsafe {
            std::slice::from_raw_parts(raw_data.as_ptr() as *const u16, raw_data.len() / 2)
        };
        image.write_data(u16_data)?;
    } else {
        let mut image = encoder.new_image::<colortype::Gray8>(width, height)?;
        let dir = image.encoder();

        // DNG specific tags
        dir.write_tag(tiff::tags::Tag::Unknown(0xC612), &[1u8, 4, 0, 0][..])?; // DNGVersion
        dir.write_tag(tiff::tags::Tag::Unknown(0x828E), &[0u8, 1, 1, 2][..])?; // CFAPattern (RGGB)
        dir.write_tag(tiff::tags::Tag::Unknown(0xC61D), 255u32)?; // WhiteLevel

        // Override PhotometricInterpretation to CFA
        dir.write_tag(tiff::tags::Tag::PhotometricInterpretation, 32803u16)?;

        image.write_data(raw_data)?;
    }

    Ok(())
}
