use std::fs;

use filmic_engine::{
    FilmRecipe,
    pipeline::{formats::OutputFormat, process_external_raw_bytes},
};

const FALLBACK_DNG_WIDTH: u32 = 1012;
const FALLBACK_DNG_HEIGHT: u32 = 759;
const DEFAULT_JPEG_QUALITY: u8 = 95;
const HALATION_TEST_AMOUNT: f32 = 0.8;
const HALATION_TEST_DENOISE_CHROMA: f32 = 0.5;
const CLARITY_TEST_AMOUNT: f32 = 1.5;
const CLARITY_TEST_GRAIN: f32 = 0.6;
const CLARITY_TEST_VIGNETTE: f32 = 0.5;
const VINTAGE_TEST_LIGHT_LEAK: f32 = 0.7;
const VINTAGE_TEST_TEMPERATURE_K: f32 = 7500.0;

struct DecodedRaw {
    width: u32,
    height: u32,
    bytes: Vec<u8>,
}

fn decode_dng(file_bytes: &[u8]) -> DecodedRaw {
    let mut width: u32 = FALLBACK_DNG_WIDTH;
    let mut height: u32 = FALLBACK_DNG_HEIGHT;
    let mut raw_bytes = file_bytes.to_vec();

    let mut cursor = std::io::Cursor::new(file_bytes);
    match rawloader::decode(&mut cursor) {
        Ok(mut raw) => {
            width = u32::try_from(raw.width).unwrap_or(FALLBACK_DNG_WIDTH);
            height = u32::try_from(raw.height).unwrap_or(FALLBACK_DNG_HEIGHT);
            match &mut raw.data {
                rawloader::RawImageData::Integer(data) => {
                    filmic_engine::pipeline::raw::normalize_raw_image(
                        raw.width,
                        raw.height,
                        &raw.cfa,
                        &raw.blacklevels,
                        &raw.whitelevels,
                        data,
                    );
                    raw_bytes = bytemuck::cast_slice::<u16, u8>(data).to_vec();
                }
                other @ rawloader::RawImageData::Float(_) => {
                    eprintln!("Warning: Expected Integer raw image data, got {other:?}");
                }
            }
        }
        Err(e) => {
            eprintln!("Warning: Failed to decode DNG with rawloader: {e:?}");
        }
    }

    DecodedRaw {
        width,
        height,
        bytes: raw_bytes,
    }
}

fn main() {
    // Read raw RGBA buffer
    let file_bytes = fs::read("test_data/dngs/sample1.dng").expect("Failed to read dng file");
    let decoded = decode_dng(&file_bytes);
    let raw_bytes = decoded.bytes;
    let width = decoded.width;
    let height = decoded.height;

    println!("Testing Default Recipe...");
    let default_recipe = FilmRecipe::default();
    let default_jpg = process_external_raw_bytes(
        raw_bytes.clone(),
        default_recipe,
        width,
        height,
        DEFAULT_JPEG_QUALITY,
        OutputFormat::Jpeg,
    )
    .expect("default recipe processing failed")
    .jpeg
    .expect("default recipe JPEG output missing");
    fs::write("test_data/dngs/out_default.jpg", default_jpg)
        .expect("failed to write default output");

    println!("Testing Cinematic Halation...");
    let halation_recipe = FilmRecipe {
        halation_amount: HALATION_TEST_AMOUNT,
        denoise_chroma: HALATION_TEST_DENOISE_CHROMA, // test chroma preserve
        ..Default::default()
    };
    let halation_jpg = process_external_raw_bytes(
        raw_bytes.clone(),
        halation_recipe,
        width,
        height,
        DEFAULT_JPEG_QUALITY,
        OutputFormat::Jpeg,
    )
    .expect("halation recipe processing failed")
    .jpeg
    .expect("halation recipe JPEG output missing");
    fs::write("test_data/dngs/out_halation.jpg", halation_jpg)
        .expect("failed to write halation output");

    println!("Testing Clarity & Grain (B&W Analog style)...");
    let clarity_recipe = FilmRecipe {
        clarity: CLARITY_TEST_AMOUNT,
        grain_amount: CLARITY_TEST_GRAIN,
        vignette_amount: CLARITY_TEST_VIGNETTE,
        ..Default::default()
    };
    let clarity_jpg = process_external_raw_bytes(
        raw_bytes.clone(),
        clarity_recipe,
        width,
        height,
        DEFAULT_JPEG_QUALITY,
        OutputFormat::Jpeg,
    )
    .expect("clarity recipe processing failed")
    .jpeg
    .expect("clarity recipe JPEG output missing");
    fs::write("test_data/dngs/out_clarity.jpg", clarity_jpg)
        .expect("failed to write clarity output");

    println!("Testing Light Leaks & Warm Tone...");
    let vintage_recipe = FilmRecipe {
        light_leak_intensity: VINTAGE_TEST_LIGHT_LEAK,
        temperature: VINTAGE_TEST_TEMPERATURE_K,
        smart_awb: false,
        ..Default::default()
    };
    let vintage_jpg = process_external_raw_bytes(
        raw_bytes,
        vintage_recipe,
        width,
        height,
        DEFAULT_JPEG_QUALITY,
        OutputFormat::Jpeg,
    )
    .expect("vintage recipe processing failed")
    .jpeg
    .expect("vintage recipe JPEG output missing");
    fs::write("test_data/dngs/out_vintage.jpg", vintage_jpg)
        .expect("failed to write vintage output");

    println!("Tests Generated! Outputs are in test_data/dngs/");
}
