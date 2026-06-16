//! `filmic` — CLI tool for applying film simulations using the Filmic GPU pipeline.
//!
//! Uses the same Vulkan/MoltenVK compute shaders as the Android camera app,
//! so output is pixel-identical. Useful for batch processing and pipeline testing.
//!
//! # Examples
//!
//! ```bash
//! filmic photo.dng -o graded.jpg
//! filmic photo.dng --preset sunday_morning -o graded.jpg
//! filmic photo.jpg -r my_recipe.json -o graded.jpg
//! filmic --list-presets
//! ```

use std::{fs, path::PathBuf, process};

use clap::Parser;
use filmic_engine::{
    pipeline::{self, RgbBuffer},
    recipe::FilmRecipe,
};

/// Apply Filmic film simulations to DNG or JPEG images via the Vulkan GPU pipeline.
#[derive(Parser, Debug)]
#[command(name = "filmic", version, about)]
struct Cli {
    /// Input image file (DNG or JPEG)
    #[arg(required_unless_present = "list_presets")]
    input: Option<PathBuf>,

    /// Output JPEG path
    #[arg(short, long, default_value = "output.jpg")]
    output: PathBuf,

    /// Path to a recipe JSON file (exported from the app or hand-written)
    #[arg(short, long)]
    recipe: Option<PathBuf>,

    /// Use a built-in film stock preset
    #[arg(long)]
    preset: Option<String>,

    /// JPEG output quality (1-100)
    #[arg(short, long, default_value_t = 95)]
    quality: u8,

    /// List available built-in presets
    #[arg(long)]
    list_presets: bool,
}

// ── Built-in Presets ───────────────────────────────────────────────────────

fn preset_sunday_morning() -> FilmRecipe {
    FilmRecipe {
        name: "Sunday Morning".to_string(),
        description: "Warm skin tones, soft contrast, muted shadows".to_string(),
        smart_awb: false,
        temperature: 5800.0,
        tint: 5.0,
        shadow_lift: 0.15,
        highlight_rolloff: 0.3,
        saturation: 0.85,
        contrast: 0.9,
        grain_amount: 0.15,
        grain_roughness: 0.8,
        grain_color_correlation: 0.9,
        curves_midpoint: 0.52,
        vignette_amount: 0.1,
        ..Default::default()
    }
}

fn preset_vivid_spectrum() -> FilmRecipe {
    FilmRecipe {
        name: "Vivid Spectrum".to_string(),
        description: "Vivid colours, deep blacks, high contrast landscapes".to_string(),
        smart_awb: false,
        temperature: 5600.0,
        tint: 0.0,
        shadow_lift: 0.0,
        highlight_rolloff: 0.1,
        saturation: 1.4,
        contrast: 1.25,
        grain_amount: 0.05,
        grain_roughness: 0.5,
        grain_color_correlation: 0.95,
        curves_midpoint: 0.48,
        vignette_amount: 0.15,
        ..Default::default()
    }
}

fn preset_classic_bw() -> FilmRecipe {
    FilmRecipe {
        name: "Classic B&W".to_string(),
        description: "Classic B&W, punchy midtones, prominent grain".to_string(),
        smart_awb: false,
        temperature: 5500.0,
        tint: 0.0,
        saturation: 0.0, // Full desaturation for B&W
        contrast: 1.15,
        shadow_lift: 0.08,
        highlight_rolloff: 0.2,
        grain_amount: 0.35,
        grain_roughness: 1.2,
        grain_color_correlation: 1.0,
        clarity: 0.3,
        curves_midpoint: 0.45,
        vignette_amount: 0.2,
        ..Default::default()
    }
}

fn preset_nostalgic_sun() -> FilmRecipe {
    FilmRecipe {
        name: "Nostalgic Sun".to_string(),
        description: "Tungsten-balanced cinema look, halation highlights, teal shadows".to_string(),
        smart_awb: false,
        temperature: 4200.0, // Tungsten balance
        tint: -8.0,
        shadow_lift: 0.1,
        highlight_rolloff: 0.15,
        saturation: 1.1,
        contrast: 1.05,
        halation_amount: 0.6,
        grain_amount: 0.25,
        grain_roughness: 1.0,
        grain_color_correlation: 0.85,
        curves_midpoint: 0.5,
        light_leak_intensity: 0.1,
        ..Default::default()
    }
}

fn preset_gentle_breeze() -> FilmRecipe {
    FilmRecipe {
        name: "Gentle Breeze".to_string(),
        description: "Clean pastels, low contrast, airy highlights".to_string(),
        smart_awb: false,
        temperature: 5700.0,
        tint: 3.0,
        shadow_lift: 0.2,
        highlight_rolloff: 0.4,
        saturation: 0.8,
        contrast: 0.85,
        grain_amount: 0.08,
        grain_roughness: 0.6,
        grain_color_correlation: 0.92,
        curves_midpoint: 0.55,
        ..Default::default()
    }
}

fn preset_daylight_clarity() -> FilmRecipe {
    FilmRecipe {
        name: "Daylight Clarity".to_string(),
        description: "Ultra-vivid, fine grain, deep saturation daylight look".to_string(),
        smart_awb: false,
        temperature: 5500.0,
        tint: 0.0,
        saturation: 1.3,
        contrast: 1.2,
        shadow_lift: 0.0,
        highlight_rolloff: 0.05,
        grain_amount: 0.03,
        grain_roughness: 0.3,
        grain_color_correlation: 0.98,
        curves_midpoint: 0.47,
        vignette_amount: 0.05,
        ..Default::default()
    }
}

struct PresetEntry {
    name: &'static str,
    description: &'static str,
    factory: fn() -> FilmRecipe,
}

const PRESETS: &[PresetEntry] = &[
    PresetEntry {
        name: "sunday_morning",
        description: "Warm skin tones, soft contrast, muted shadows",
        factory: preset_sunday_morning,
    },
    PresetEntry {
        name: "vivid_spectrum",
        description: "Vivid colours, deep blacks, high contrast landscapes",
        factory: preset_vivid_spectrum,
    },
    PresetEntry {
        name: "classic_bw",
        description: "Classic B&W, punchy midtones, prominent grain",
        factory: preset_classic_bw,
    },
    PresetEntry {
        name: "nostalgic_sun",
        description: "Tungsten-balanced cinema look, halation highlights",
        factory: preset_nostalgic_sun,
    },
    PresetEntry {
        name: "gentle_breeze",
        description: "Clean pastels, low contrast, airy highlights",
        factory: preset_gentle_breeze,
    },
    PresetEntry {
        name: "daylight_clarity",
        description: "Ultra-vivid, fine grain, deep saturation daylight look",
        factory: preset_daylight_clarity,
    },
];

fn list_presets() {
    println!("Available built-in presets:\n");
    for p in PRESETS {
        println!("  {:<20} {}", p.name, p.description);
    }
    println!();
    println!("Usage: filmic photo.dng --preset sunday_morning -o graded.jpg");
}

fn resolve_recipe(cli: &Cli) -> FilmRecipe {
    // Preset takes priority over recipe file
    if let Some(preset_name) = &cli.preset {
        let lower = preset_name.to_lowercase();
        for p in PRESETS {
            if p.name == lower {
                let recipe = (p.factory)();
                eprintln!("Using preset: {}", recipe.name);
                return recipe;
            }
        }
        eprintln!(
            "Unknown preset '{}'. Use --list-presets to see available options.",
            preset_name
        );
        process::exit(1);
    }

    if let Some(recipe_path) = &cli.recipe {
        let path_str = recipe_path.to_string_lossy();
        match FilmRecipe::load_from_file(&path_str) {
            Ok(recipe) => {
                eprintln!("Loaded recipe: {} (by {})", recipe.name, recipe.author);
                return recipe;
            }
            Err(e) => {
                eprintln!("Failed to load recipe '{}': {}", path_str, e);
                process::exit(1);
            }
        }
    }

    eprintln!("Using default recipe");
    FilmRecipe::default()
}

// ── Input Detection ────────────────────────────────────────────────────────

enum InputImage {
    /// Raw DNG/Bayer data: we pass the raw file bytes and decoded dimensions
    Dng {
        file_bytes: Vec<u8>,
        width: u32,
        height: u32,
    },
    /// Already-decoded RGB pixels from a JPEG
    Jpeg {
        rgb_pixels: Vec<u8>,
        width: u32,
        height: u32,
    },
}

fn load_input(path: &std::path::Path) -> InputImage {
    let file_bytes = fs::read(path).unwrap_or_else(|e| {
        eprintln!("Failed to read '{}': {}", path.display(), e);
        process::exit(1);
    });

    // Check for JPEG SOI marker
    if file_bytes.len() >= 2 && file_bytes[0] == 0xFF && file_bytes[1] == 0xD8 {
        eprintln!("Detected JPEG input");
        let img = image::load_from_memory(&file_bytes).unwrap_or_else(|e| {
            eprintln!("Failed to decode JPEG: {}", e);
            process::exit(1);
        });
        let rgb = img.to_rgb8();
        let (w, h) = (rgb.width(), rgb.height());
        return InputImage::Jpeg {
            rgb_pixels: rgb.into_raw(),
            width: w,
            height: h,
        };
    }

    // Try rawloader for DNG/TIFF
    let mut cursor = std::io::Cursor::new(&file_bytes);
    if let Ok(mut raw) = rawloader::decode(&mut cursor) {
        let width = raw.width as u32;
        let height = raw.height as u32;
        eprintln!(
            "Detected DNG/RAW input: {}×{}, CFA: {}",
            width, height, raw.cfa.name
        );
        if let rawloader::RawImageData::Integer(data) = &mut raw.data {
            filmic_engine::pipeline::raw::normalize_raw_image(
                raw.width,
                raw.height,
                &raw.cfa,
                &raw.blacklevels,
                &raw.whitelevels,
                data,
            );
            let byte_slice = bytemuck::cast_slice(data);
            return InputImage::Dng {
                file_bytes: byte_slice.to_vec(),
                width,
                height,
            };
        }
    }

    eprintln!(
        "Unrecognized file format for '{}'. Supported: JPEG, DNG/RAW",
        path.display()
    );
    process::exit(1);
}

// ── GPU Processing ─────────────────────────────────────────────────────────

fn process_gpu(input: InputImage, recipe: &FilmRecipe, quality: u8) -> Vec<u8> {
    match input {
        InputImage::Dng {
            file_bytes,
            width,
            height,
        } => {
            eprintln!("Processing DNG via GPU (demosaic → blur → film grade)...");
            pipeline::gpu::gpu_processing(&file_bytes, recipe, width, height, quality)
                .unwrap_or_else(|e| {
                    eprintln!("GPU processing failed: {}", e);
                    process::exit(1);
                })
        }
        InputImage::Jpeg {
            rgb_pixels,
            width,
            height,
        } => {
            eprintln!("Processing JPEG via GPU (passthrough → blur → film grade)...");

            // Set up standalone Vulkan context (same as gpu_processing does)
            let engine = filmic_engine::vulkan::engine::VulkanEngine::new().unwrap_or_else(|e| {
                eprintln!("VulkanEngine init failed: {}", e);
                process::exit(1);
            });
            let (pdevice, dev_name) = engine.pick_physical_device().unwrap_or_else(|e| {
                eprintln!("No suitable GPU: {}", e);
                process::exit(1);
            });
            eprintln!("Using GPU: {}", dev_name);

            let queue_family_index = 0;
            let queue_priorities = [1.0];
            let queue_create_info = ash::vk::DeviceQueueCreateInfo::builder()
                .queue_family_index(queue_family_index)
                .queue_priorities(&queue_priorities);

            let device_create_info = ash::vk::DeviceCreateInfo::builder()
                .queue_create_infos(std::slice::from_ref(&queue_create_info));

            // SAFETY: `pdevice` is a valid physical device obtained from `pick_physical_device`,
            // and `device_create_info` is a properly initialized DeviceCreateInfo struct.
            let device = unsafe {
                engine
                    .instance
                    .create_device(pdevice, &device_create_info, None)
            }
            .unwrap_or_else(|e| {
                eprintln!("Vulkan device creation failed: {:?}", e);
                process::exit(1);
            });

            // SAFETY: `device` is a valid logical device and queue family index 0 was requested
            // during device creation with at least one queue.
            let queue = unsafe { device.get_device_queue(queue_family_index, 0) };

            let pool_info = ash::vk::CommandPoolCreateInfo::builder()
                .queue_family_index(queue_family_index)
                .flags(ash::vk::CommandPoolCreateFlags::TRANSIENT);
            // SAFETY: `device` is a valid logical device and `pool_info` references a valid queue family.
            let command_pool = unsafe { device.create_command_pool(&pool_info, None) }
                .unwrap_or_else(|e| {
                    eprintln!("Command pool creation failed: {:?}", e);
                    process::exit(1);
                });

            let gpu_pipeline = filmic_engine::vulkan::gpu_pipeline::GpuPipeline::new(
                &engine.instance,
                pdevice,
                &device,
            )
            .unwrap_or_else(|e| {
                eprintln!("GPU pipeline creation failed: {}", e);
                process::exit(1);
            });

            let ctx = filmic_engine::vulkan::memory::UploadContext {
                instance: &engine.instance,
                p_device: pdevice,
                device: &device,
                queue,
                command_pool,
            };

            let rgba_result = gpu_pipeline
                .process_rgb(&ctx, &rgb_pixels, width, height, recipe, None)
                .unwrap_or_else(|e| {
                    gpu_pipeline.destroy();
                    eprintln!("GPU processing failed: {}", e);
                    process::exit(1);
                });

            gpu_pipeline.destroy();

            // RGBA → RGB, then JPEG encode
            let pixel_count = (width as usize)
                .checked_mul(height as usize)
                .unwrap_or_else(|| {
                    eprintln!("Buffer size overflow");
                    process::exit(1);
                });
            let cap = pixel_count.checked_mul(3).unwrap_or_else(|| {
                eprintln!("Buffer size overflow");
                process::exit(1);
            });
            let mut rgb_out = Vec::with_capacity(cap);
            for rgba in rgba_result.chunks_exact(4) {
                rgb_out.extend_from_slice(&rgba[..3]);
            }

            let buffer = RgbBuffer {
                width,
                height,
                pixels: rgb_out,
            };

            let jpeg = pipeline::encode_jpeg(&buffer, quality).unwrap_or_else(|e| {
                eprintln!("JPEG encoding failed: {}", e);
                process::exit(1);
            });

            // SAFETY: `command_pool` and `device` are valid handles created earlier in this function.
            // All GPU work using them has completed before reaching this point.
            unsafe {
                device.destroy_command_pool(command_pool, None);
                device.destroy_device(None);
            }

            jpeg
        }
    }
}

// ── Main ───────────────────────────────────────────────────────────────────

fn main() {
    let cli = Cli::parse();

    if cli.list_presets {
        list_presets();
        return;
    }

    let input_path = cli.input.as_ref().unwrap_or_else(|| {
        eprintln!("No input file specified. Use --help for usage.");
        process::exit(1);
    });

    let recipe = resolve_recipe(&cli);
    let input = load_input(input_path);

    let jpeg_bytes = process_gpu(input, &recipe, cli.quality);

    fs::write(&cli.output, &jpeg_bytes).unwrap_or_else(|e| {
        eprintln!("Failed to write '{}': {}", cli.output.display(), e);
        process::exit(1);
    });

    eprintln!(
        "✓ Wrote {} ({:.1} KB)",
        cli.output.display(),
        jpeg_bytes.len() as f64 / 1024.0
    );
}
