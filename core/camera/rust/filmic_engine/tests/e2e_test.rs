#![cfg(any(target_os = "android", target_os = "macos"))]
use filmic_engine::{FilmRecipe, pipeline::formats::OutputFormat, process_external_raw_bytes};

const JPEG_SOI_0: u8 = 0xFF;
const JPEG_SOI_1: u8 = 0xD8;
const TEST_E2E_WIDTH: u32 = 256;
const TEST_E2E_HEIGHT: u32 = 256;

#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_e2e_raw_to_jpeg_gradient() {
    let width = TEST_E2E_WIDTH as usize;
    let height = TEST_E2E_HEIGHT as usize;
    let mut img = image::RgbImage::new(width as u32, height as u32);
    for (x, _y, pixel) in img.enumerate_pixels_mut() {
        let val = (x % 256) as u8;
        *pixel = image::Rgb([val, val, val]);
    }
    let mut jpeg_bytes = Vec::new();
    let mut cursor = std::io::Cursor::new(&mut jpeg_bytes);
    img.write_to(&mut cursor, image::ImageFormat::Jpeg).unwrap();
    let raw_bytes = jpeg_bytes;

    let recipe = FilmRecipe::default();
    let output = process_external_raw_bytes(
        raw_bytes,
        recipe,
        width as u32,
        height as u32,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap();
    let jpeg_bytes = output.jpeg.unwrap();

    assert!(!jpeg_bytes.is_empty(), "JPEG output is empty");
    assert_eq!(jpeg_bytes[0], JPEG_SOI_0);
    assert_eq!(jpeg_bytes[1], JPEG_SOI_1);

    // Decode JPEG back to RGB using image crate
    let img = image::load_from_memory(&jpeg_bytes).expect("Failed to decode JPEG");

    let rgb = img.to_rgb8();
    assert_eq!(rgb.width(), width as u32);
    assert_eq!(rgb.height(), height as u32);

    // Verify that the output image has variance (is not a flat blob)
    let mut min_val = 255;
    let mut max_val = 0;
    for pixel in rgb.pixels() {
        let r = pixel[0];
        if r < min_val {
            min_val = r;
        }
        if r > max_val {
            max_val = r;
        }
    }
    println!("Min Red: {}, Max Red: {}", min_val, max_val);
    assert!(
        max_val - min_val > 50,
        "Image has low variance (likely a gray blob): {}",
        max_val - min_val
    );
}

#[test]
#[cfg(any(target_os = "android", target_os = "macos"))]
fn test_e2e_recipe_changes() {
    let width = TEST_E2E_WIDTH as usize;
    let height = TEST_E2E_HEIGHT as usize;
    let raw_bytes = vec![128u8; width * height];

    let recipe_default = FilmRecipe::default();
    let output_default = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe_default,
        width as u32,
        height as u32,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap();
    let jpeg_default = output_default.jpeg.unwrap();

    let recipe_high_temp = FilmRecipe {
        temperature: 8000.0,
        ..FilmRecipe::default()
    };
    let output_high_temp = process_external_raw_bytes(
        raw_bytes,
        recipe_high_temp,
        width as u32,
        height as u32,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap();
    let jpeg_high_temp = output_high_temp.jpeg.unwrap();

    let img_default = image::load_from_memory(&jpeg_default).unwrap().to_rgb8();
    let img_high_temp = image::load_from_memory(&jpeg_high_temp).unwrap().to_rgb8();

    let p_default = img_default.get_pixel(width as u32 / 2, height as u32 / 2);
    let p_high_temp = img_high_temp.get_pixel(width as u32 / 2, height as u32 / 2);

    println!("Default pixel: {:?}", p_default);
    println!("High temp pixel: {:?}", p_high_temp);

    // Higher temperature in our pipeline increases Blue and decreases Red.
    assert!(
        p_high_temp[2] >= p_default[2],
        "Blue channel did not increase with higher temperature"
    );
    assert!(
        p_high_temp[0] <= p_default[0],
        "Red channel did not decrease with higher temperature"
    );
}
