//! Offline-capable pipeline smoke-test example for `process_external_raw_bytes`.
//!
//! Accepts an optional input RAW/DNG path via CLI arg 1 or `FILMIC_SAMPLE_DNG` and an optional
//! output directory via CLI arg 2 or `FILMIC_TESTER_OUT_DIR` (defaulting to
//! `<temp_dir>/filmic_tester_out`). When no input RAW file is specified, synthesizes a
//! deterministic in-memory 16-bit Bayer RGGB test frame so `cargo run --example tester` works
//! completely offline without tracked binary assets.

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use filmic_engine::{
    FilmRecipe,
    pipeline::{formats::OutputFormat, negative::decode_dng_mosaic, process_external_raw_bytes},
};

const ENV_SAMPLE_DNG: &str = "FILMIC_SAMPLE_DNG";
const ENV_OUT_DIR: &str = "FILMIC_TESTER_OUT_DIR";
const DEFAULT_OUT_SUBDIR: &str = "filmic_tester_out";

const FALLBACK_DNG_WIDTH: u32 = 320;
const FALLBACK_DNG_HEIGHT: u32 = 240;
const SYNTHETIC_BLACK_DN: u16 = 1_024;
const SYNTHETIC_SPAN_DN: u32 = 52_000;
const SYNTHETIC_PATCH_STEP_PX: u32 = 40;
const SYNTHETIC_PATCH_MODULO: u32 = 6;
const SYNTHETIC_RED_GAIN_NUM: u32 = 5;
const SYNTHETIC_RED_GAIN_DEN: u32 = 4;
const SYNTHETIC_BLUE_GAIN_NUM: u32 = 4;
const SYNTHETIC_BLUE_GAIN_DEN: u32 = 5;

const DEFAULT_JPEG_QUALITY: u8 = 95;
const HALATION_TEST_AMOUNT: f32 = 0.8;
const HALATION_TEST_DENOISE_CHROMA: f32 = 0.5;
const CLARITY_TEST_AMOUNT: f32 = 1.5;
const CLARITY_TEST_GRAIN: f32 = 0.6;
const CLARITY_TEST_VIGNETTE: f32 = 0.5;
const VINTAGE_TEST_LIGHT_LEAK: f32 = 0.7;
const VINTAGE_TEST_TEMPERATURE_K: f32 = 7_500.0;

#[derive(Debug)]
struct PreparedBayerInput {
    source_label: String,
    width: u32,
    height: u32,
    rggb_le_bytes: Vec<u8>,
}

fn non_empty_arg_or_env(arg_index: usize, env_key: &str) -> Option<PathBuf> {
    if let Some(arg) = env::args_os().nth(arg_index).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(arg));
    }
    env::var_os(env_key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

fn generate_synthetic_rggb_le_bytes(width: u32, height: u32) -> Vec<u8> {
    let pixel_count = (width as usize).saturating_mul(height as usize);
    let mut out = Vec::with_capacity(pixel_count.saturating_mul(size_of::<u16>()));
    let w_denom = width.saturating_sub(1).max(1);
    let h_denom = height.saturating_sub(1).max(1);

    for y in 0..height {
        for x in 0..width {
            let grad = u32::midpoint(
                (x * SYNTHETIC_SPAN_DN) / w_denom,
                (y * SYNTHETIC_SPAN_DN) / h_denom,
            );
            let patch = ((x / SYNTHETIC_PATCH_STEP_PX) + (y / SYNTHETIC_PATCH_STEP_PX))
                % SYNTHETIC_PATCH_MODULO;
            let is_red = (y & 1) == 0 && (x & 1) == 0;
            let is_blue = (y & 1) == 1 && (x & 1) == 1;
            let channel_scaled = if is_red {
                (grad * (SYNTHETIC_RED_GAIN_NUM + patch % 2)) / SYNTHETIC_RED_GAIN_DEN
            } else if is_blue {
                (grad * SYNTHETIC_BLUE_GAIN_NUM) / (SYNTHETIC_BLUE_GAIN_DEN + patch % 2)
            } else {
                grad
            };
            let sample_u32 = u32::from(SYNTHETIC_BLACK_DN)
                .saturating_add(channel_scaled)
                .min(u32::from(u16::MAX));
            let sample = u16::try_from(sample_u32).unwrap_or(u16::MAX);
            out.extend_from_slice(&sample.to_le_bytes());
        }
    }
    out
}

fn decode_raw_file_to_rggb(path: &Path) -> Result<PreparedBayerInput, Box<dyn Error>> {
    let file_bytes = fs::read(path)?;
    let mut mosaic = decode_dng_mosaic(&file_bytes)?;
    mosaic.scene_linear = None;
    let aligned = mosaic.align_to_rggb()?;
    Ok(PreparedBayerInput {
        source_label: path.display().to_string(),
        width: aligned.aligned_size.width,
        height: aligned.aligned_size.height,
        rggb_le_bytes: aligned.samples_le,
    })
}

fn load_or_synthesize_input() -> Result<PreparedBayerInput, Box<dyn Error>> {
    if let Some(input_path) = non_empty_arg_or_env(1, ENV_SAMPLE_DNG) {
        return decode_raw_file_to_rggb(&input_path);
    }
    Ok(PreparedBayerInput {
        source_label: format!("synthetic Bayer RGGB ({FALLBACK_DNG_WIDTH}x{FALLBACK_DNG_HEIGHT})"),
        width: FALLBACK_DNG_WIDTH,
        height: FALLBACK_DNG_HEIGHT,
        rggb_le_bytes: generate_synthetic_rggb_le_bytes(FALLBACK_DNG_WIDTH, FALLBACK_DNG_HEIGHT),
    })
}

fn render_variant(
    input: &PreparedBayerInput,
    out_dir: &Path,
    filename: &str,
    label: &str,
    recipe: FilmRecipe,
) -> Result<(), Box<dyn Error>> {
    println!("Testing {label}...");
    let output = process_external_raw_bytes(
        input.rggb_le_bytes.clone(),
        recipe,
        input.width,
        input.height,
        DEFAULT_JPEG_QUALITY,
        OutputFormat::Jpeg,
    )?;
    let jpeg = output
        .jpeg
        .ok_or_else(|| format!("{label} produced no JPEG payload"))?;
    fs::write(out_dir.join(filename), jpeg)?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let input = load_or_synthesize_input()?;
    let out_dir = non_empty_arg_or_env(2, ENV_OUT_DIR)
        .unwrap_or_else(|| env::temp_dir().join(DEFAULT_OUT_SUBDIR));
    fs::create_dir_all(&out_dir)?;

    println!(
        "Input: {} ({}x{}) -> {}",
        input.source_label,
        input.width,
        input.height,
        out_dir.display()
    );

    render_variant(
        &input,
        &out_dir,
        "out_default.jpg",
        "Default Recipe",
        FilmRecipe::default(),
    )?;
    render_variant(
        &input,
        &out_dir,
        "out_halation.jpg",
        "Halation & Chroma Denoise",
        FilmRecipe {
            halation_amount: HALATION_TEST_AMOUNT,
            denoise_chroma: HALATION_TEST_DENOISE_CHROMA,
            ..FilmRecipe::default()
        },
    )?;
    render_variant(
        &input,
        &out_dir,
        "out_clarity.jpg",
        "Clarity, Grain & Vignette",
        FilmRecipe {
            clarity: CLARITY_TEST_AMOUNT,
            grain_amount: CLARITY_TEST_GRAIN,
            vignette_amount: CLARITY_TEST_VIGNETTE,
            ..FilmRecipe::default()
        },
    )?;
    render_variant(
        &input,
        &out_dir,
        "out_vintage.jpg",
        "Light Leaks & Warm Tone",
        FilmRecipe {
            light_leak_intensity: VINTAGE_TEST_LIGHT_LEAK,
            temperature: VINTAGE_TEST_TEMPERATURE_K,
            smart_awb: false,
            ..FilmRecipe::default()
        },
    )?;

    println!("Generated 4 test JPEGs in {}", out_dir.display());
    Ok(())
}
