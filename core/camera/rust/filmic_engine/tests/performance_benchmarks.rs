use std::time::Instant;

use filmic_engine::{
    color_science::lut::FilmPreset,
    pipeline::{RgbBuffer, encode_jpeg},
    recipe::FilmRecipe,
};

const MAX_BUFFER_ALLOC_SECS: u64 = 1;
const MAX_JPEG_ENCODE_SECS: u64 = 5;
const MAX_RECIPE_CREATE_MILLIS: u128 = 100;
const MAX_LUT_PARSE_MILLIS: u128 = 500;

const HD_WIDTH: u32 = 1920;
const HD_HEIGHT: u32 = 1080;

const SMALL_WIDTH: u32 = 64;
const SMALL_HEIGHT: u32 = 64;
const JPEG_QUALITY: u8 = 90;

const SAMPLE_CUBE: &str = "\
# Timing_Test_LUT\n\
TITLE \"Bench LUT\"\n\
LUT_3D_SIZE 2\n\
0 0 0\n\
1 0 0\n\
0 1 0\n\
1 1 0\n\
0 0 1\n\
1 0 1\n\
0 1 1\n\
1 1 1\n";

#[test]
fn rgb_buffer_allocation_completes_within_one_second() {
    let start = Instant::now();
    let buffer =
        RgbBuffer::try_new_rgb(HD_WIDTH, HD_HEIGHT).expect("HD buffer allocation should succeed");
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_secs() < MAX_BUFFER_ALLOC_SECS,
        "HD buffer allocation took {elapsed:?}, expected < {MAX_BUFFER_ALLOC_SECS}s"
    );

    let expected_pixels = HD_WIDTH as usize * HD_HEIGHT as usize * 3;
    assert_eq!(buffer.pixels.len(), expected_pixels);
}

#[test]
fn encode_jpeg_small_buffer_completes_within_five_seconds() {
    let buffer = RgbBuffer::try_new_rgb(SMALL_WIDTH, SMALL_HEIGHT)
        .expect("small buffer allocation should succeed");

    let start = Instant::now();
    let jpeg = encode_jpeg(&buffer, JPEG_QUALITY).expect("JPEG encoding should succeed");
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_secs() < MAX_JPEG_ENCODE_SECS,
        "JPEG encoding took {elapsed:?}, expected < {MAX_JPEG_ENCODE_SECS}s"
    );
    assert!(!jpeg.is_empty(), "encoded JPEG must not be empty");
}

#[test]
fn film_recipe_default_creation_is_nearly_instant() {
    let start = Instant::now();
    let recipe = FilmRecipe::default();
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_millis() < MAX_RECIPE_CREATE_MILLIS,
        "FilmRecipe::default() took {elapsed:?}, expected < {MAX_RECIPE_CREATE_MILLIS}ms"
    );
    assert_eq!(recipe.name, "Default Pro");
}

#[test]
fn film_preset_cube_parsing_is_fast() {
    let start = Instant::now();
    let preset = FilmPreset::from_cube(SAMPLE_CUBE).expect(".cube parsing should succeed");
    let elapsed = start.elapsed();

    assert!(
        elapsed.as_millis() < MAX_LUT_PARSE_MILLIS,
        "FilmPreset::from_cube() took {elapsed:?}, expected < {MAX_LUT_PARSE_MILLIS}ms"
    );
    assert_eq!(preset.size, 2);
    assert_eq!(preset.raw_floats.len(), 2 * 2 * 2 * 4);
}
