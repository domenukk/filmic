//! Host-side (CPU-only) pipeline tests.
//!
//! Validates JPEG encoding with ICC profile embedding, DNG export for
//! both 8-bit and 16-bit data, `FilmRecipe` serialization roundtrip,
//! and host-safe operations that must not depend on Android/Vulkan.

use filmic_engine::{
    pipeline::{RgbBuffer, encode_jpeg, export_dng},
    recipe::FilmRecipe,
};

// JPEG marker constants
const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
const JPEG_APP2_MARKER: [u8; 2] = [0xFF, 0xE2];
const ICC_PROFILE_SIGNATURE: &[u8] = b"ICC_PROFILE\0";

// TIFF little-endian header: "II" + magic 42
const TIFF_LE_HEADER: &[u8; 4] = b"II\x2A\x00";

/// `encode_jpeg` must embed an sRGB ICC profile in APP2 segments
/// immediately after the SOI marker.
#[test]
fn test_encode_jpeg_embeds_icc_profile() {
    const WIDTH: u32 = 4;
    const HEIGHT: u32 = 4;
    const QUALITY: u8 = 95;

    let mut buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("allocation must succeed");
    for byte in &mut buffer.pixels {
        *byte = 180;
    }

    let jpeg = encode_jpeg(&buffer, QUALITY).expect("JPEG encoding must succeed");

    // SOI marker
    assert!(
        jpeg.starts_with(&JPEG_SOI),
        "JPEG must start with SOI marker"
    );

    // APP2 marker immediately after SOI
    assert_eq!(
        &jpeg[2..4],
        &JPEG_APP2_MARKER,
        "APP2 segment must follow SOI for ICC embedding"
    );

    // ICC_PROFILE signature inside the APP2 segment (after marker + length)
    let app2_payload_start = 4 + 2; // skip marker(2) + length(2) from SOI end
    let icc_sig_range = &jpeg[app2_payload_start..app2_payload_start + ICC_PROFILE_SIGNATURE.len()];
    assert_eq!(
        icc_sig_range, ICC_PROFILE_SIGNATURE,
        "APP2 payload must contain ICC_PROFILE signature"
    );
}

/// Different quality values must produce different-sized JPEG outputs —
/// lower quality = smaller file, higher quality = larger file.
#[test]
#[allow(clippy::cast_possible_truncation)] // (i * 37 + 73) % 256 always fits in u8.
fn test_encode_jpeg_quality_affects_output_size() {
    const WIDTH: u32 = 32;
    const HEIGHT: u32 = 32;

    let mut buffer = RgbBuffer::try_new_rgb(WIDTH, HEIGHT).expect("alloc");
    // Non-trivial content so compression differences are visible
    for (i, byte) in buffer.pixels.iter_mut().enumerate() {
        *byte = ((i * 37 + 73) % 256) as u8;
    }

    let jpeg_low = encode_jpeg(&buffer, 10).expect("low quality encode");
    let jpeg_high = encode_jpeg(&buffer, 100).expect("high quality encode");

    assert!(
        jpeg_high.len() > jpeg_low.len(),
        "quality 100 ({} bytes) must produce larger JPEG than quality 10 ({} bytes)",
        jpeg_high.len(),
        jpeg_low.len()
    );
}

/// 8-bit DNG export must produce a valid TIFF/DNG file with the little-endian
/// header and at least 100 bytes of structured data.
#[test]
fn test_export_dng_8bit() {
    const WIDTH: u32 = 8;
    const HEIGHT: u32 = 8;
    let raw_data = vec![128u8; (WIDTH * HEIGHT) as usize];

    let dng = export_dng(raw_data, WIDTH, HEIGHT).expect("8-bit DNG export must succeed");

    assert!(
        dng.starts_with(TIFF_LE_HEADER),
        "DNG must start with TIFF LE header"
    );
    assert!(dng.len() > 100, "DNG file must contain IFD and image data");
}

/// 16-bit DNG export (`raw_data.len()` == width * height * 2) must also produce
/// a valid TIFF file.
#[test]
fn test_export_dng_16bit() {
    const WIDTH: u32 = 8;
    const HEIGHT: u32 = 8;
    let raw_data = vec![0xABu8; (WIDTH * HEIGHT * 2) as usize];

    let dng = export_dng(raw_data, WIDTH, HEIGHT).expect("16-bit DNG export must succeed");

    assert!(
        dng.starts_with(TIFF_LE_HEADER),
        "16-bit DNG must start with TIFF LE header"
    );
    assert!(
        dng.len() > (WIDTH * HEIGHT * 2) as usize,
        "DNG must include IFD overhead beyond raw pixels"
    );
}

/// `FilmRecipe` must survive a full JSON serialization roundtrip with all
/// fields preserved exactly, including strings, integers, and floats.
#[test]
// Exact bit-pattern comparison is intentional.
#[allow(clippy::float_cmp)]
fn test_film_recipe_json_roundtrip() {
    let original = FilmRecipe {
        name: "Sunday Morning".to_string(),
        author: "Camera Zero".to_string(),
        description: "Classic film emulation".to_string(),
        iso: 400,
        temperature: 5600.0,
        tint: -3.5,
        saturation: 0.95,
        contrast: 1.1,
        grain_amount: 0.3,
        grain_roughness: 0.8,
        tonemap_mode: 1, // ACES
        ..Default::default()
    };

    let json = original.to_json().expect("serialization must succeed");
    let restored = FilmRecipe::from_json(&json).expect("deserialization must succeed");

    assert_eq!(restored.name, "Sunday Morning");
    assert_eq!(restored.author, "Camera Zero");
    assert_eq!(restored.description, "Classic film emulation");
    assert_eq!(restored.iso, 400);
    assert_eq!(restored.temperature, 5600.0);
    assert_eq!(restored.tint, -3.5);
    assert_eq!(restored.saturation, 0.95);
    assert_eq!(restored.contrast, 1.1);
    assert_eq!(restored.grain_amount, 0.3);
    assert_eq!(restored.tonemap_mode, 1);
}

/// Deserializing invalid JSON must return an error, not panic or produce
/// a default recipe.
#[test]
fn test_film_recipe_from_invalid_json_returns_error() {
    let bad_json = "{this is not valid json}}}";
    let result = FilmRecipe::from_json(bad_json);
    let err = result.expect_err("invalid JSON must produce an error");
    // serde_json errors are descriptive
    assert!(
        !format!("{err}").is_empty(),
        "error message must be non-empty"
    );
}

/// `load_lut` on a non-Android host is a no-op — verify it doesn't panic
/// with arbitrary data.
#[test]
fn test_load_lut_noop_on_host() {
    // Smoke test: on non-Android hosts, load_lut is a no-op.
    // The test passes if none of these calls panic.
    filmic_engine::load_lut(vec![0u8; 2048]);
    filmic_engine::load_lut(vec![]);
    filmic_engine::load_lut(vec![0xFF; 1]);
}
