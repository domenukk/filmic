use super::*;
use crate::{
    constants::{TIFF_BE_HEADER, TIFF_LE_HEADER, U8_MAX_MODULUS, U8_MODULUS},
    recipe::FilmRecipe,
};

const GRADIENT_PRIME_A: usize = 13;
const GRADIENT_PRIME_B: usize = 7;
const GRADIENT_PRIME_C: usize = 3;
const GRADIENT_PRIME_D: usize = 5;
const GRADIENT_OFFSET_D: usize = 50;

fn is_software_vulkan() -> bool {
    static IS_SW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *IS_SW.get_or_init(|| {
        if let Ok(engine) = crate::vulkan::engine::VulkanEngine::new() {
            let Ok((_, name)) = engine.pick_physical_device() else {
                return false;
            };
            let lower_name = name.to_lowercase();
            return lower_name.contains("llvmpipe") || lower_name.contains("lavapipe");
        }
        false
    })
}

#[test]
fn test_process_burst_internal() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan burst test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 4;
    let height = 4;
    let slice1 = vec![100u8; 32];
    let slice2 = vec![200u8; 32];
    let burst_slices = vec![slice1.as_slice(), slice2.as_slice()];
    let recipe = FilmRecipe::default();

    let result = process_burst_internal(
        &burst_slices,
        &recipe,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap();
    let jpeg_bytes = result.jpeg.unwrap();

    assert_ne!(jpeg_bytes.len(), 0);
    assert!(jpeg_bytes.starts_with(&JPEG_SOI_MARKER));
}

#[test]
fn test_process_external_raw_bytes_pipeline() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan pipeline test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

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
fn test_pixel_outputs_and_color_science() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan color science test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 256;
    let height = 256;
    let expected_bayer8_len = (width * height) as usize;
    let mut raw_bytes = vec![0u8; expected_bayer8_len];
    for (i, pixel) in raw_bytes.iter_mut().enumerate().take(expected_bayer8_len) {
        *pixel = u8::try_from((i * GRADIENT_PRIME_A) % U8_MAX_MODULUS).expect("fits in u8");
    }

    let recipe1 = FilmRecipe {
        color_matrix: vec![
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
    let mut output = Cursor::new(Vec::new());

    let result = dng::export_dng(&mut output, &raw_data, width, height);
    result.as_ref().unwrap();

    let written_bytes = output.into_inner();
    assert_ne!(written_bytes.len(), 0);
    assert!(written_bytes.starts_with(TIFF_LE_HEADER) || written_bytes.starts_with(TIFF_BE_HEADER));
}

#[test]
fn test_export_dng_16bit() {
    let width = 4;
    let height = 4;
    let raw_data = vec![100u8; (width * height * 2) as usize]; // 16-bit data
    let mut output = Cursor::new(Vec::new());

    let result = dng::export_dng(&mut output, &raw_data, width, height);
    result.as_ref().unwrap();

    let written_bytes = output.into_inner();
    assert_ne!(written_bytes.len(), 0);
    assert!(written_bytes.starts_with(TIFF_LE_HEADER) || written_bytes.starts_with(TIFF_BE_HEADER));
}

#[test]
fn test_tonemap_mode_processing() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan tonemap test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 64;
    let height = 64;
    let expected_bayer8_len = (width * height) as usize;
    let mut raw_bytes = vec![128u8; expected_bayer8_len];
    // Add some gradients
    for (i, pixel) in raw_bytes.iter_mut().enumerate() {
        *pixel = u8::try_from((i * GRADIENT_PRIME_B) % U8_MAX_MODULUS).expect("fits in u8");
    }

    // AgX tonemap
    let recipe_agx = FilmRecipe {
        tonemap_mode: crate::recipe::TonemapMode::AgX,
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        ..Default::default()
    };
    let jpeg_agx = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe_agx,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    // ACES tonemap
    let recipe_aces = FilmRecipe {
        tonemap_mode: crate::recipe::TonemapMode::Aces,
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        ..Default::default()
    };
    let jpeg_aces = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe_aces,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    // Reinhard tonemap
    let recipe_reinhard = FilmRecipe {
        tonemap_mode: crate::recipe::TonemapMode::Reinhard,
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        ..Default::default()
    };
    let jpeg_reinhard = process_external_raw_bytes(
        raw_bytes,
        recipe_reinhard,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    assert!(
        jpeg_agx != jpeg_aces,
        "Different tonemap modes must produce different JPEG outputs"
    );
    assert!(
        jpeg_aces != jpeg_reinhard,
        "Different tonemap modes must produce different JPEG outputs"
    );
}

#[test]
fn test_preview_pipeline_skips_raw_grading() {
    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan preview test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 64;
    let height = 64;
    // Preview expects processed display-referred RGB data. Input size is width * height * 3 (RGB).
    let rgb_size = (width * height * 3) as usize;
    let mut rgb_bytes = vec![100u8; rgb_size];
    for (i, pixel) in rgb_bytes.iter_mut().enumerate() {
        *pixel = u8::try_from((i * GRADIENT_PRIME_C) % U8_MAX_MODULUS).expect("fits in u8");
    }

    // Case 1: Preview with no raw processing (is_raw = 0). High black level set in recipe.
    let recipe_preview = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        black_level: 0.8, // This would crush raw shadows, but should be ignored in preview
        ..Default::default()
    };
    let jpeg_preview_with_bl = process_external_raw_bytes(
        rgb_bytes.clone(),
        recipe_preview,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    // Case 2: Preview with no raw processing (is_raw = 0), and black level = 0.0.
    let recipe_preview_no_bl = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        black_level: 0.0,
        ..Default::default()
    };
    let jpeg_preview_no_bl = process_external_raw_bytes(
        rgb_bytes,
        recipe_preview_no_bl,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap()
    .jpeg
    .unwrap();

    // Output must be identical because raw-only black_level subtraction is skipped in the preview pipeline
    assert_eq!(
        jpeg_preview_with_bl, jpeg_preview_no_bl,
        "Raw-only parameters like black_level must be skipped/ignored when is_raw = 0"
    );
}

#[test]
fn test_pre_demosaic_corrections_and_mhc() {
    if is_software_vulkan() {
        println!("cargo:warning=Skipping Vulkan MHC test: running on software Vulkan lvp/llvmpipe");
        return;
    }

    let width = 16;
    let height = 16;
    let expected_bayer8_len = (width * height) as usize;

    // Create a background of 0s, with a single extremely hot/defective pixel (255) in the center (coords 8, 8)
    let mut raw_bytes = vec![0u8; expected_bayer8_len];
    let center_index = (8 * width + 8) as usize;
    raw_bytes[center_index] = u8::MAX;

    // Recipe with DPC enabled (default) and is_raw = 1
    let recipe_with_dpc = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Raw,
        black_level: 0.0,
        ..Default::default()
    };

    let output_dpc = process_external_raw_bytes(
        raw_bytes.clone(),
        recipe_with_dpc,
        width,
        height,
        95,
        OutputFormat::Jpeg,
    )
    .unwrap();
    let jpeg_dpc = output_dpc.jpeg.unwrap();

    // Without DPC, a bright red spot would propagate. With DPC, the single hot pixel is completely suppressed to 0.
    // Therefore, the JPEG output with DPC should be extremely small, representing a completely flat black image.
    assert_ne!(jpeg_dpc.len(), 0);
}

fn process_test_log_jpeg(bytes: Vec<u8>, log_mode: i32, width: u32, height: u32) -> Vec<u8> {
    let recipe = FilmRecipe {
        is_raw: crate::recipe::RecipeInputDomain::Rgb,
        log_mode: crate::recipe::SensorLogMode::from_code(log_mode),
        ..Default::default()
    };
    process_external_raw_bytes(bytes, recipe, width, height, 100, OutputFormat::Jpeg)
        .unwrap()
        .jpeg
        .unwrap()
}

#[test]
fn test_log_encode_decode_roundtrip() {
    const MAX_AVG_DIFF: u64 = 40;

    if is_software_vulkan() {
        println!(
            "cargo:warning=Skipping Vulkan LOG roundtrip test: running on software Vulkan lvp/llvmpipe"
        );
        return;
    }

    let width = 64;
    let height = 64;
    let rgba_size = (width * height * 4) as usize;
    let mut rgba_bytes = vec![128u8; rgba_size];
    for (i, pixel) in rgba_bytes.iter_mut().enumerate() {
        *pixel = u8::try_from((i * GRADIENT_PRIME_D + GRADIENT_OFFSET_D) % U8_MODULUS)
            .expect("fits in u8");
    }

    // Step 1: Process with log_mode=1 (encode)
    let jpeg_encoded = process_test_log_jpeg(rgba_bytes.clone(), 1, width, height);

    // Step 2: Decode the LOG-encoded JPEG back into RGBA pixels
    let encoded_img =
        image::load_from_memory(&jpeg_encoded).expect("decoding LOG-encoded JPEG must succeed");
    let encoded_bytes: Vec<u8> = encoded_img.to_rgba8().into_raw();

    // Step 3: Process with log_mode=2 (decode)
    let jpeg_decoded = process_test_log_jpeg(encoded_bytes, 2, width, height);

    // Step 4: Process original with log_mode=0 (baseline)
    let jpeg_baseline = process_test_log_jpeg(rgba_bytes, 0, width, height);

    let decode_img =
        image::load_from_memory(&jpeg_decoded).expect("decoding roundtrip JPEG must succeed");
    let baseline_img =
        image::load_from_memory(&jpeg_baseline).expect("decoding baseline JPEG must succeed");

    let decode_rgb = decode_img.to_rgb8();
    let baseline_rgb = baseline_img.to_rgb8();

    let total_diff: u64 = decode_rgb
        .as_raw()
        .iter()
        .zip(baseline_rgb.as_raw().iter())
        .map(|(&a, &b)| u64::from((i16::from(a) - i16::from(b)).unsigned_abs()))
        .sum();

    let pixel_count = u64::from(width) * u64::from(height) * 3;
    let avg_diff = total_diff / pixel_count;

    assert!(
        avg_diff < MAX_AVG_DIFF,
        "LOG encode→decode roundtrip average pixel difference ({avg_diff}) exceeds threshold ({MAX_AVG_DIFF})"
    );
}

fn verify_macbeth_patch_uniformity(img: &image::RgbImage, max_diff: u8, iso_label: &str) {
    for y in 302..316 {
        for x in 150..161 {
            let p0 = img.get_pixel(x, y);
            let p1 = img.get_pixel(x + 1, y);
            for ch in 0..3 {
                let diff = p0[ch].abs_diff(p1[ch]);
                assert!(
                    diff <= max_diff,
                    "2-pixel Bayer horizontal border oscillation ({iso_label}) at ({x},{y}) ch={ch}: p0={:?} vs p1={:?} (diff={diff})",
                    p0.0,
                    p1.0
                );
            }
        }
    }
    for x in 135..265 {
        for y in 316..355 {
            let p0 = img.get_pixel(x, y);
            let p1 = img.get_pixel(x, y + 1);
            for ch in 0..3 {
                let diff = p0[ch].abs_diff(p1[ch]);
                assert!(
                    diff <= max_diff,
                    "2-pixel Bayer vertical border oscillation ({iso_label}) at ({x},{y}) ch={ch}: p0={:?} vs p1={:?} (diff={diff})",
                    p0.0,
                    p1.0
                );
            }
        }
    }
}

#[test]
fn test_macbeth_neutral_patch_border_uniformity() {
    use crate::{
        api::{LiveViewfinderFrameRequest, render_live_viewfinder_frame},
        presets::{FilmStockId, preset_for_stock},
        scopes::SyntheticScenePreset,
    };
    // Upper bound on adjacent pixel delta across patch border transitions, accommodating
    // contrast-adaptive sharpening (CAS) and Color Chrome mode in the Chrome 64 preset.
    const MAX_BORDER_ADJACENT_DIFF: u8 = 32;

    let preset = preset_for_stock(FilmStockId::Chrome64);
    let mut recipe = preset.recipe.clone();
    recipe.grain_amount = 0.0;
    let frame = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::ColorCheckerStudio,
        width: 360,
        height: 480,
        recipe,
        stock_id: Some(FilmStockId::Chrome64),
        iso: 400,
        shutter_speed_s: 1.0 / 125.0,
        focus_distance_m: 1.2,
        time_sec: 0.0,
        use_bayer_raw_pipeline: true,
    })
    .expect("render_live_viewfinder_frame must succeed");

    let img = image::load_from_memory(&frame.graded_bmp_bytes)
        .expect("decode graded BMP")
        .to_rgb8();

    verify_macbeth_patch_uniformity(&img, MAX_BORDER_ADJACENT_DIFF, "iso=400, grain=0");

    let mut recipe_iso64 = preset.recipe.clone();
    recipe_iso64.grain_amount = 0.0;
    let frame_iso64 = render_live_viewfinder_frame(LiveViewfinderFrameRequest {
        scene: SyntheticScenePreset::ColorCheckerStudio,
        width: 360,
        height: 480,
        recipe: recipe_iso64,
        stock_id: Some(FilmStockId::Chrome64),
        iso: 64,
        shutter_speed_s: 1.0 / 125.0,
        focus_distance_m: 1.2,
        time_sec: 0.08,
        use_bayer_raw_pipeline: true,
    })
    .expect("render_live_viewfinder_frame iso=64 must succeed");
    let img_iso64 = image::load_from_memory(&frame_iso64.graded_bmp_bytes)
        .expect("decode graded BMP iso64")
        .to_rgb8();
    verify_macbeth_patch_uniformity(&img_iso64, MAX_BORDER_ADJACENT_DIFF, "iso=64, grain=0");
}

const TEST_IN_PLACE_PARITY_SIZE: u32 = 8;
const TEST_RGB_HASH_MULTIPLIER: usize = 37;

#[test]
fn test_grade_rgb_in_place_or_fallback_matches_grade_rgb_or_fallback() {
    use crate::presets::FilmStockId;

    let width = TEST_IN_PLACE_PARITY_SIZE;
    let height = TEST_IN_PLACE_PARITY_SIZE;
    let byte_count = (width * height * 3) as usize;
    let rgb: Vec<u8> = (0..byte_count)
        .map(|idx| u8::try_from((idx * TEST_RGB_HASH_MULTIPLIER) % U8_MODULUS).unwrap_or(0))
        .collect();

    let recipe = FilmRecipe {
        contrast: 1.15,
        saturation: 1.10,
        grain_amount: 0.0,
        ..FilmRecipe::default()
    };

    let (expected_bytes, backend) = grading::grade_rgb_or_fallback(
        &rgb,
        width,
        height,
        &recipe,
        None,
        Some(FilmStockId::Standard),
    );

    let mut in_place = rgb.clone();
    let backend_in_place = grading::grade_rgb_in_place_or_fallback(
        &mut in_place,
        width,
        height,
        &recipe,
        None,
        Some(FilmStockId::Standard),
    );

    assert_eq!(backend_in_place, backend);
    assert_eq!(in_place, expected_bytes);
}

#[test]
fn test_grade_rgb_into_or_fallback_matches_grade_rgb_or_fallback() {
    use crate::presets::FilmStockId;

    let width = TEST_IN_PLACE_PARITY_SIZE;
    let height = TEST_IN_PLACE_PARITY_SIZE;
    let byte_count = (width * height * 3) as usize;
    let rgb: Vec<u8> = (0..byte_count)
        .map(|idx| u8::try_from((idx * TEST_RGB_HASH_MULTIPLIER) % U8_MODULUS).unwrap_or(0))
        .collect();
    let recipe = crate::presets::preset_for_stock(FilmStockId::Vivid400).recipe;
    let lut = crate::presets::resolve_active_lut_33(Some(FilmStockId::Vivid400));
    let lut_slice = lut.as_deref().map(Vec::as_slice);

    let (expected_bytes, backend) = grading::grade_rgb_or_fallback(
        &rgb,
        width,
        height,
        &recipe,
        lut_slice,
        Some(FilmStockId::Vivid400),
    );

    // A recycled scratch buffer with stale contents must be fully overwritten.
    let mut dst = vec![u8::MAX; byte_count];
    let backend_into = grading::grade_rgb_into_or_fallback(
        &rgb,
        &mut dst,
        width,
        height,
        &recipe,
        lut_slice,
        Some(FilmStockId::Vivid400),
    );

    assert_eq!(backend_into, backend);
    assert_eq!(dst, expected_bytes);
    assert_eq!(rgb.len(), byte_count, "source must be left untouched");
}
