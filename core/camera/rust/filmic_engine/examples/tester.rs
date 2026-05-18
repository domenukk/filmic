use std::fs;

use filmic_engine::{FilmRecipe, pipeline::formats::OutputFormat, process_external_raw_bytes};

fn main() {
    let mut width = 1012;
    let mut height = 759;

    // Read raw RGBA buffer
    let file_bytes = fs::read("test_data/dngs/sample1.dng").expect("Failed to read dng file");

    let mut raw_bytes = file_bytes.clone();
    let mut cursor = std::io::Cursor::new(&file_bytes);
    match rawloader::decode(&mut cursor) {
        Ok(mut raw) => {
            width = raw.width as u32;
            height = raw.height as u32;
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
                    let byte_slice = unsafe {
                        std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2)
                    };
                    raw_bytes = byte_slice.to_vec();
                }
                other => {
                    eprintln!("Warning: Expected Integer raw image data, got {:?}", other);
                }
            }
        }
        Err(e) => {
            eprintln!("Warning: Failed to decode DNG with rawloader: {:?}", e);
        }
    }

    println!("Testing Default Recipe...");
    let default_recipe = FilmRecipe::default();
    let default_jpg = process_external_raw_bytes(
        raw_bytes.clone(),
        default_recipe,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();
    fs::write("test_data/dngs/out_default.jpg", default_jpg).unwrap();

    println!("Testing Cinematic Halation...");
    let halation_recipe = FilmRecipe {
        halation_amount: 0.8,
        denoise_chroma: 0.5, // test chroma preserve
        ..Default::default()
    };
    let halation_jpg = process_external_raw_bytes(
        raw_bytes.clone(),
        halation_recipe,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();
    fs::write("test_data/dngs/out_halation.jpg", halation_jpg).unwrap();

    println!("Testing Clarity & Grain (B&W Analog style)...");
    let clarity_recipe = FilmRecipe {
        clarity: 1.5,
        grain_amount: 0.6,
        vignette_amount: 0.5,
        ..Default::default()
    };
    // BW emulation via extreme tint drop could be done but we'll just test the spatial effects
    let clarity_jpg = process_external_raw_bytes(
        raw_bytes.clone(),
        clarity_recipe,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();
    fs::write("test_data/dngs/out_clarity.jpg", clarity_jpg).unwrap();

    println!("Testing Light Leaks & Warm Tone...");
    let vintage_recipe = FilmRecipe {
        light_leak_intensity: 0.7,
        temperature: 7500.0, // Warm
        smart_awb: false,
        ..Default::default()
    };
    let vintage_jpg = process_external_raw_bytes(
        raw_bytes,
        vintage_recipe,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();
    fs::write("test_data/dngs/out_vintage.jpg", vintage_jpg).unwrap();

    println!("Tests Generated! Outputs are in test_data/dngs/");
}
