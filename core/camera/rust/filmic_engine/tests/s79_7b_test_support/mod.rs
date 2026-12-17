//! Shared synthetic fixture generators for Wave `S79.7b` CLI & FRB integration tests.

use std::{fs, path::Path};

use filmic_engine::{
    capture::transform::PixelSize,
    pipeline::dng::{SensorDngMetadata, Srational, Urational, write_mosaic_dng},
};

pub const IMG_W: u32 = 16;
pub const IMG_H: u32 = 12;
pub const BGRA_CHANNELS: usize = 4;
pub const VIDEO_W: u32 = 8;
pub const VIDEO_H: u32 = 8;
pub const VIDEO_FRAMES: u64 = 2;

const RGB_CHANNELS: usize = 3;
const P010_SHIFT: u32 = 6;

pub fn write_test_png(path: &Path, width: u32, height: u32) {
    let mut img = image::RgbImage::new(width, height);
    for y in 0..height {
        for x in 0..width {
            let r = u8::try_from(40 + (x * 180) / width.max(1)).unwrap_or(200);
            let g = u8::try_from(60 + (y * 150) / height.max(1)).unwrap_or(180);
            let b = u8::try_from(90 + ((x + y) * 90) / (width + height).max(1)).unwrap_or(160);
            img.put_pixel(x, y, image::Rgb([r, g, b]));
        }
    }
    img.save(path).expect("save synthetic test PNG");
}

pub fn write_synthetic_bayer_dng(path: &Path, width: u32, height: u32) {
    let mut raw_bytes = Vec::with_capacity((width * height * 2) as usize);
    for y in 0..height {
        for x in 0..width {
            let base = 4_000_u32 + (x * 48_000) / width.max(1) + (y * 8_000) / height.max(1);
            let sample = u16::try_from(base.min(u32::from(u16::MAX))).unwrap_or(u16::MAX);
            raw_bytes.extend_from_slice(&sample.to_le_bytes());
        }
    }
    let identity_cm = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0].map(Srational::from_f32);
    let meta = SensorDngMetadata {
        color_matrix_1: Some(identity_cm),
        as_shot_neutral: Some([Urational::from_f32(1.0); RGB_CHANNELS]),
        ..SensorDngMetadata::default()
    };
    let mut dng_bytes = Vec::new();
    write_mosaic_dng(
        &mut dng_bytes,
        &raw_bytes,
        PixelSize { width, height },
        &meta,
    )
    .expect("write synthetic DNG");
    fs::write(path, &dng_bytes).expect("persist synthetic DNG");
}

pub fn write_synthetic_p010_stream(path: &Path, width: u32, height: u32, frames: u64) {
    let w = width as usize;
    let h = height as usize;
    let mut out = Vec::new();
    for f in 0..frames {
        let luma_offset = u16::try_from(f * 32).unwrap_or(0);
        for y in 0..h {
            for x in 0..w {
                let y10 =
                    (320_u16 + u16::try_from(x * 24 + y * 16).unwrap_or(0) + luma_offset).min(900);
                out.extend_from_slice(&(y10 << P010_SHIFT).to_le_bytes());
            }
        }
        for _uv_y in 0..h.div_ceil(2) {
            for uv_x in 0..w.div_ceil(2) {
                let blue_diff = (480_u16 + u16::try_from(uv_x * 12).unwrap_or(0)).min(700);
                let red_diff = (540_u16 + u16::try_from(uv_x * 8).unwrap_or(0)).min(700);
                out.extend_from_slice(&(blue_diff << P010_SHIFT).to_le_bytes());
                out.extend_from_slice(&(red_diff << P010_SHIFT).to_le_bytes());
            }
        }
    }
    fs::write(path, &out).expect("write synthetic P010 stream");
}
