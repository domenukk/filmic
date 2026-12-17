use std::time::Instant;

use filmic_engine::{
    pipeline::{RgbBuffer, encode_jpeg},
    recipe::FilmRecipe,
};

const MAX_BUFFER_ALLOC_SECS: u64 = 1;
const MAX_JPEG_ENCODE_SECS: u64 = 5;
const MAX_RECIPE_CREATE_MILLIS: u128 = 100;

const HD_WIDTH: u32 = 1920;
const HD_HEIGHT: u32 = 1080;

const SMALL_WIDTH: u32 = 64;
const SMALL_HEIGHT: u32 = 64;
const JPEG_QUALITY: u8 = 90;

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
