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
    let mut halation_recipe = FilmRecipe::default();
    halation_recipe.halation_amount = 0.8;
    halation_recipe.denoise_chroma = 0.5; // test chroma preserve
    let halation_jpg =
        process_external_raw_bytes(raw_bytes.clone(), halation_recipe, width, height);
    fs::write("test_data/dngs/out_halation.jpg", halation_jpg).unwrap();

    println!("Testing Clarity & Grain (B&W Analog style)...");
    let mut clarity_recipe = FilmRecipe::default();
    clarity_recipe.clarity = 1.5;
    clarity_recipe.grain_amount = 0.6;
    clarity_recipe.vignette_amount = 0.5;
    // BW emulation via extreme tint drop could be done but we'll just test the spatial effects
    let clarity_jpg = process_external_raw_bytes(raw_bytes.clone(), clarity_recipe, width, height);
    fs::write("test_data/dngs/out_clarity.jpg", clarity_jpg).unwrap();

    println!("Testing Light Leaks & Warm Tone...");
    let mut vintage_recipe = FilmRecipe::default();
    vintage_recipe.light_leak_intensity = 0.7;
    vintage_recipe.temperature = 7500.0; // Warm
    vintage_recipe.smart_awb = false;
    let vintage_jpg = process_external_raw_bytes(raw_bytes, vintage_recipe, width, height);
    fs::write("test_data/dngs/out_vintage.jpg", vintage_jpg).unwrap();

    println!("Tests Generated! Outputs are in test_data/dngs/");
}
