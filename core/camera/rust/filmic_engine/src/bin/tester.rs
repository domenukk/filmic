use std::fs;

use filmic_engine::{process_external_raw_bytes, FilmRecipe};

fn main() {
    let width = 1012;
    let height = 759;

    // Read raw RGBA buffer
    let raw_bytes = fs::read("test_data/dngs/sample1.dng").expect("Failed to read dng file");

    println!("Testing Default Recipe...");
    let default_recipe = FilmRecipe::default();
    let default_jpg = process_external_raw_bytes(raw_bytes.clone(), default_recipe, width, height);
    fs::write("test_data/dngs/out_default.jpg", default_jpg).unwrap();

    println!("Testing Cinematic Halation...");
    let halation_recipe = FilmRecipe {
        halation_amount: 0.8,
        denoise_chroma: 0.5, // test chroma preserve
        ..Default::default()
    };
    let halation_jpg =
        process_external_raw_bytes(raw_bytes.clone(), halation_recipe, width, height);
    fs::write("test_data/dngs/out_halation.jpg", halation_jpg).unwrap();

    println!("Testing Clarity & Grain (B&W Analog style)...");
    let clarity_recipe = FilmRecipe {
        clarity: 1.5,
        grain_amount: 0.6,
        vignette_amount: 0.5,
        ..Default::default()
    };
    // BW emulation via extreme tint drop could be done but we'll just test the spatial effects
    let clarity_jpg = process_external_raw_bytes(raw_bytes.clone(), clarity_recipe, width, height);
    fs::write("test_data/dngs/out_clarity.jpg", clarity_jpg).unwrap();

    println!("Testing Light Leaks & Warm Tone...");
    let vintage_recipe = FilmRecipe {
        light_leak_intensity: 0.7,
        temperature: 7500.0, // Warm
        smart_awb: false,
        ..Default::default()
    };
    let vintage_jpg = process_external_raw_bytes(raw_bytes, vintage_recipe, width, height);
    fs::write("test_data/dngs/out_vintage.jpg", vintage_jpg).unwrap();

    println!("Tests Generated! Outputs are in test_data/dngs/");
}
