#[cfg(any(target_os = "android", target_os = "macos"))]
use super::*;
use super::{
    color::{TransformContext, apply_per_pixel_transforms, build_gamma_lut},
    spatial::apply_spatial_convolutions,
};
use crate::recipe::FilmRecipe;

#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_process_burst_internal() {
    let width = 2;
    let height = 2;
    let slice1 = vec![100u8; 16];
    let slice2 = vec![200u8; 16];
    let slices = vec![slice1.as_slice(), slice2.as_slice()];
    let recipe = FilmRecipe::default();

    let result =
        process_burst_internal(slices, &recipe, width, height, 95, OutputFormat::Jpeg).unwrap();
    let jpeg_bytes = result.jpeg.unwrap();

    assert!(!jpeg_bytes.is_empty());
    assert!(jpeg_bytes.starts_with(&[0xFF, 0xD8])); // JPEG SOI
}

#[test]
fn test_bilateral_chroma_denoise_preserves_edges() {
    let width = 5;
    let height = 5;
    let mut data = vec![0u8; (width * height * 3) as usize];

    for y in 0..height {
        for x in 0..width {
            let idx = ((y * width + x) * 3) as usize;
            if x < 2 {
                data[idx] = 100;
                data[idx + 1] = 100;
                data[idx + 2] = 100;
            } else {
                data[idx] = 200;
                data[idx + 1] = 200;
                data[idx + 2] = 200;
            }
        }
    }

    let noise_idx1 = ((2 * width + 1) * 3) as usize;
    data[noise_idx1] = 110;
    data[noise_idx1 + 2] = 74;

    let noise_idx2 = ((2 * width + 2) * 3) as usize;
    data[noise_idx2] = 210;
    data[noise_idx2 + 2] = 174;

    let recipe = FilmRecipe {
        denoise_chroma: 1.0,
        ..Default::default()
    };

    apply_spatial_convolutions(&mut data, width, height, &recipe);

    let out_idx1 = ((2 * width + 1) * 3) as usize;
    let out_idx2 = ((2 * width + 2) * 3) as usize;

    assert!(
        data[out_idx1 + 1] < 120,
        "Dark pixel got too bright: {}",
        data[out_idx1 + 1]
    );
    assert!(
        data[out_idx2 + 1] > 180,
        "Bright pixel got too dark: {}",
        data[out_idx2 + 1]
    );

    assert!(
        data[out_idx1] < 110,
        "R noise not reduced: {}",
        data[out_idx1]
    );
    assert!(
        data[out_idx2] < 210,
        "R noise not reduced: {}",
        data[out_idx2]
    );
}

#[test]
fn test_gray_world_awb() {
    let width = 2;
    let height = 2;
    let data = vec![200, 50, 50, 200, 50, 50, 200, 50, 50, 200, 50, 50];

    let gains = crate::color_science::awb::calculate_awb_gains(
        &data,
        width,
        height,
        crate::color_science::awb::AwbMethod::GrayWorld,
        None,
        1.0,
    );

    assert!((gains.r - 0.5).abs() < 0.01);
    assert!((gains.g - 2.0).abs() < 0.01);
    assert!((gains.b - 2.0).abs() < 0.01);
}

#[test]
fn test_aces_curve_applies_correctly() {
    let width = 1;
    let height = 1;
    let mut rgb_data = vec![100, 100, 100];
    let recipe = FilmRecipe {
        curves_midpoint: 0.5,
        ..Default::default()
    };
    let gamma_lut = build_gamma_lut(recipe.curves_midpoint);
    let leak_lut = vec![0.0];
    let awb_gains = crate::color_science::awb::AwbGains {
        r: 1.0,
        g: 1.0,
        b: 1.0,
    };

    let ctx = TransformContext {
        recipe: &recipe,
        gamma_lut: &gamma_lut,
        leak_lut: &leak_lut,
        awb_gains,
        width,
        height,
    };
    apply_per_pixel_transforms(&mut rgb_data, ctx);

    println!("RGB: {:?}", rgb_data);
    assert!(rgb_data[0] > 100);
    assert!((rgb_data[0] as i32 - 136).abs() < 5);
}

#[test]
fn test_color_matrix_applies_correctly() {
    let width = 1;
    let height = 1;
    let mut rgb_data = vec![200, 100, 50];
    let recipe = FilmRecipe {
        color_matrix: [
            0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        ..Default::default()
    };
    let gamma_lut = build_gamma_lut(recipe.curves_midpoint);
    let leak_lut = vec![0.0];
    let awb_gains = crate::color_science::awb::AwbGains {
        r: 1.0,
        g: 1.0,
        b: 1.0,
    };

    let ctx = TransformContext {
        recipe: &recipe,
        gamma_lut: &gamma_lut,
        leak_lut: &leak_lut,
        awb_gains,
        width,
        height,
    };

    apply_per_pixel_transforms(&mut rgb_data, ctx);

    println!("RGB after matrix: {:?}", rgb_data);

    assert_eq!(rgb_data[0], 112);
    assert_eq!(rgb_data[1], 224);
    assert_eq!(rgb_data[2], 56);
}

#[test]
fn test_sharpening_preserves_chroma() {
    let width = 3;
    let height = 3;
    let mut data = vec![
        50, 70, 90, 50, 70, 90, 50, 70, 90, 50, 70, 90, 100, 120, 140, 50, 70, 90, 50, 70, 90, 50,
        70, 90, 50, 70, 90,
    ];

    let recipe = FilmRecipe {
        sharpening: 1.0,
        ..Default::default()
    };

    let center_idx = (4 * 3) as usize;
    let orig_r = data[center_idx] as f32;
    let orig_g = data[center_idx + 1] as f32;
    let orig_b = data[center_idx + 2] as f32;
    let orig_luma = 0.299 * orig_r + 0.587 * orig_g + 0.114 * orig_b;
    let orig_cr = orig_r - orig_luma;
    let orig_cb = orig_b - orig_luma;

    apply_spatial_convolutions(&mut data, width, height, &recipe);

    let new_r = data[center_idx] as f32;
    let new_g = data[center_idx + 1] as f32;
    let new_b = data[center_idx + 2] as f32;
    let new_luma = 0.299 * new_r + 0.587 * new_g + 0.114 * new_b;
    let new_cr = new_r - new_luma;
    let new_cb = new_b - new_luma;

    assert!(
        (orig_cr - new_cr).abs() < 1.0,
        "Cr changed: {} -> {}",
        orig_cr,
        new_cr
    );
    assert!(
        (orig_cb - new_cb).abs() < 1.0,
        "Cb changed: {} -> {}",
        orig_cb,
        new_cb
    );
    assert!(
        new_luma > orig_luma,
        "Center pixel not sharpened: {} <= {}",
        new_luma,
        orig_luma
    );
}

#[test]
fn test_cinematic_halation_applies_warm_spread() {
    let width = 3;
    let height = 3;
    let mut data = vec![200; 27];
    data[12] = 255;
    data[13] = 255;
    data[14] = 255;
    let recipe = FilmRecipe {
        halation_amount: 1.0,
        denoise_chroma: 0.0,
        ..Default::default()
    };

    let neighbor_idx = 3_usize;
    let orig_r = data[neighbor_idx];
    let orig_g = data[neighbor_idx + 1];

    apply_spatial_convolutions(&mut data, width, height, &recipe);

    let new_r = data[neighbor_idx];
    let new_g = data[neighbor_idx + 1];

    assert!(new_r > orig_r + 10, "R did not bloom: {}", new_r);
    assert!(new_g > orig_g, "G did not bloom warmly: {}", new_g);
    assert!(
        new_r > new_g,
        "Halation isn't red-dominant: R={}, G={}",
        new_r,
        new_g
    );
}

#[test]
fn test_edge_pixels_are_processed() {
    let width = 2;
    let height = 2;
    let mut data = vec![50, 70, 90, 100, 120, 140, 50, 70, 90, 100, 120, 140];
    let recipe = FilmRecipe {
        sharpening: 1.0,
        denoise_chroma: 1.0,
        ..Default::default()
    };
    apply_spatial_convolutions(&mut data, width, height, &recipe);
    assert!(data[0] != 0);
}

#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_process_external_raw_bytes_pipeline() {
    let width = 4;
    let height = 4;
    let expected_bayer8_len = (width * height) as usize;
    let mut raw_bytes = vec![0u8; expected_bayer8_len];
    raw_bytes[0] = 100; // R
    raw_bytes[1] = 120; // G1
    raw_bytes[2] = 130; // G2
    raw_bytes[3] = 150; // B

    let recipe = FilmRecipe {
        temperature: 5500.0,
        tint: 100.0,
        curves_midpoint: 0.5,
        exposure_compensation: 0.0,
        contrast: 1.0,
        saturation: 1.0,
        ..Default::default()
    };

    let output =
        process_external_raw_bytes(raw_bytes, recipe, width, height, 95, OutputFormat::Jpeg)
            .unwrap();
    let out_jpeg = output.jpeg.unwrap();
    assert!(!out_jpeg.is_empty(), "JPEG output should not be empty");
}

#[test]
fn test_histogram_characteristics() {
    const WIDTH: u32 = 4;
    const HEIGHT: u32 = 1;
    const INITIAL_RGB_DATA: [u8; 12] = [10, 10, 10, 128, 128, 128, 240, 240, 240, 250, 250, 250];
    let mut rgb_data = INITIAL_RGB_DATA;

    let recipe = FilmRecipe {
        highlight_rolloff: 1.0,
        shadow_lift: 0.0,
        curves_midpoint: 0.5,
        contrast: 1.0,
        saturation: 1.0,
        exposure_compensation: 0.0,
        ..Default::default()
    };

    let gamma_lut = build_gamma_lut(recipe.curves_midpoint);
    const LEAK_LUT: [f32; 4] = [0.0; 4];
    const AWB_GAINS: crate::color_science::awb::AwbGains = crate::color_science::awb::AwbGains {
        r: 1.0,
        g: 1.0,
        b: 1.0,
    };

    let ctx = TransformContext {
        recipe: &recipe,
        gamma_lut: &gamma_lut,
        leak_lut: &LEAK_LUT,
        awb_gains: AWB_GAINS,
        width: WIDTH,
        height: HEIGHT,
    };

    apply_per_pixel_transforms(&mut rgb_data, ctx);

    assert!(rgb_data[9] < 255, "Extreme highlight not rolled off");
    assert!(rgb_data[9] >= rgb_data[6], "Monotonicity broken");
}

#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_pixel_outputs_and_color_science() {
    let width = 256;
    let height = 256;
    let expected_bayer8_len = (width * height) as usize;
    let mut raw_bytes = vec![0u8; expected_bayer8_len];
    for (i, pixel) in raw_bytes.iter_mut().enumerate().take(expected_bayer8_len) {
        *pixel = ((i * 13) % 255) as u8;
    }

    let recipe1 = FilmRecipe {
        color_matrix: [
            0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        ..Default::default()
    };

    let jpeg1 = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe1,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap();

    let recipe2 = FilmRecipe::default(); // Uses identity matrix
    let jpeg2 =
        process_external_raw_bytes(raw_bytes, recipe2, width, height, 95, OutputFormat::Jpeg)
            .unwrap();

    assert!(
        jpeg1 != jpeg2,
        "Color science with different matrices should alter pixel outputs"
    );
}

#[test]
fn test_export_dng_produces_valid_file() {
    let width = 4;
    let height = 4;
    let raw_data = vec![100u8; (width * height) as usize]; // 8-bit data
    let mut output = std::io::Cursor::new(Vec::new());

    let result = super::raw::export_dng(&mut output, &raw_data, width, height);
    assert!(result.is_ok());

    let written_bytes = output.into_inner();
    assert!(!written_bytes.is_empty());
    // Check for TIFF header (II or MM)
    assert!(written_bytes.starts_with(b"II\x2A\x00") || written_bytes.starts_with(b"MM\x00\x2A"));
}

#[test]
fn test_export_dng_16bit() {
    let width = 4;
    let height = 4;
    let raw_data = vec![100u8; (width * height * 2) as usize]; // 16-bit data
    let mut output = std::io::Cursor::new(Vec::new());

    let result = super::raw::export_dng(&mut output, &raw_data, width, height);
    assert!(result.is_ok());

    let written_bytes = output.into_inner();
    assert!(!written_bytes.is_empty());
    assert!(written_bytes.starts_with(b"II\x2A\x00") || written_bytes.starts_with(b"MM\x00\x2A"));
}
