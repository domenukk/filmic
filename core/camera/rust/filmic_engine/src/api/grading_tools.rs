//! Flutter Rust Bridge entrypoints for direct-on-photo color / white-balance sampling,
//! non-destructive spot-heal auto-source suggestion, reference-photo look extraction, and
//! Before/After regularized RBF `.cube` 3D LUT fitting.
//!
//! NOTE: Never declare module-level `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8
//! exports module-level `const` items in `src/api/**` as broken getters).

use crate::{
    capture::image_ops::decode_upright_rgb_from_encoded_bytes,
    color_science::{
        AutoGeometrySuggestion, ExtractedPhotoLook, SampledPhotoColor, SpotHealOffsetSuggestion,
        detect_sensor_dust_spots_rgb8, estimate_auto_horizon_and_keystone_rgb8,
        extract_look_from_reference_photo_bytes, fit_cube_lut_from_before_after_bytes,
        sample_rgb8_color_and_wb, solve_two_point_horizon_roll_deg,
        suggest_spot_heal_source_offset_rgb8,
    },
    recipe::{FilmRecipe, SpotHealMode, SpotHealStroke},
};

fn with_decoded_photo_or_dng_for_sampling<T>(
    photo_bytes: &[u8],
    f: impl FnOnce(&[u8], u32, u32) -> Result<T, String>,
) -> Result<T, String> {
    if photo_bytes.is_empty() {
        return Err("Photo buffer cannot be empty".to_string());
    }
    match crate::preview_buffer::decode_or_reuse_cached_photo(photo_bytes) {
        Ok(cached) => f(cached.srgb_pixels.as_slice(), cached.width, cached.height),
        Err(encoded_err) => {
            // Try developing as DNG/RAW preview when standard image decoders reject the container.
            let neutral = FilmRecipe::default();
            match super::develop_dng_bytes(photo_bytes.to_vec(), neutral, None, 85) {
                Ok(dev) => {
                    let decoded = decode_upright_rgb_from_encoded_bytes(&dev.ungraded_bmp_bytes)
                        .or_else(|_| decode_upright_rgb_from_encoded_bytes(&dev.preview_bmp_bytes))
                        .map_err(|bmp_err| {
                            format!("{encoded_err}; DNG preview decode failed: {bmp_err}")
                        })?;
                    f(&decoded.pixels, decoded.width, decoded.height)
                }
                Err(_) => Err(encoded_err.to_string()),
            }
        }
    }
}

/// Samples a circular patch at normalized `(norm_x, norm_y)` on any encoded photo (`JPEG`, `PNG`,
/// `WebP`, `JPEG XL`, `BMP`, `TIFF`, or `DNG`) in linear light, returning its sRGB swatch, hex,
/// `OKLCH` `(L, C, h_deg)` coordinates, and neutralizing manual `(temperature_k, tint)` values.
///
/// # Errors
///
/// Returns an error string when `photo_bytes` is empty or cannot be decoded.
#[flutter_rust_bridge::frb(sync)]
pub fn sample_photo_color_and_wb(
    photo_bytes: Vec<u8>,
    norm_x: f32,
    norm_y: f32,
    sample_radius_norm: f32,
) -> Result<SampledPhotoColor, String> {
    with_decoded_photo_or_dng_for_sampling(&photo_bytes, |pixels, width, height| {
        sample_rgb8_color_and_wb(pixels, width, height, norm_x, norm_y, sample_radius_norm)
    })
}

/// Suggests the cleanest nearby source patch offset `(source_dx, source_dy)` for a non-destructive
/// object/spot removal capsule painted on `photo_bytes`.
///
/// # Errors
///
/// Returns an error string when `photo_bytes` is empty or cannot be decoded.
#[flutter_rust_bridge::frb(sync)]
pub fn suggest_spot_heal_source(
    photo_bytes: Vec<u8>,
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    radius: f32,
) -> Result<SpotHealOffsetSuggestion, String> {
    let stroke = SpotHealStroke {
        start_x,
        start_y,
        end_x,
        end_y,
        radius,
        feather: crate::recipe::DEFAULT_SPOT_HEAL_FEATHER,
        source_dx: 0.0,
        source_dy: 0.0,
        opacity: crate::recipe::DEFAULT_SPOT_HEAL_OPACITY,
        mode: SpotHealMode::Heal,
    };
    with_decoded_photo_or_dng_for_sampling(&photo_bytes, |pixels, width, height| {
        suggest_spot_heal_source_offset_rgb8(pixels, width, height, &stroke)
    })
}

/// Analyzes any non-Filmic reference photo (`JPEG`, `PNG`, `WebP`, `JPEG XL`, `BMP`, `TIFF`) and
/// returns an editable [`FilmRecipe`], an exact `33³` `.cube` 3D LUT, tonal swatches, and a
/// plain-English summary.
///
/// # Errors
///
/// Returns an error string when `photo_bytes` is empty or cannot be decoded.
#[flutter_rust_bridge::frb]
pub fn extract_look_from_reference_photo(
    photo_bytes: Vec<u8>,
) -> Result<ExtractedPhotoLook, String> {
    extract_look_from_reference_photo_bytes(&photo_bytes)
}

/// Fits a smooth `33³` `.cube` 3D LUT transforming `before_bytes` into `after_bytes` via
/// regularized Tikhonov Gaussian RBF interpolation over farthest-point RGB anchors.
///
/// # Errors
///
/// Returns an error string when either buffer fails to decode or the solver encounters a singular system.
#[flutter_rust_bridge::frb]
pub fn fit_cube_lut_from_before_after_photos(
    before_bytes: Vec<u8>,
    after_bytes: Vec<u8>,
    title: String,
) -> Result<String, String> {
    fit_cube_lut_from_before_after_bytes(&before_bytes, &after_bytes, &title)
}

/// Computes the exact `horizon_roll_deg` (`[-15°, +15°]`) needed to level a user-drawn 2-point
/// reference line (`(start_x, start_y) -> (end_x, end_y)` in normalized `[0, 1]` coordinates)
/// to either true horizontal (`<= 45°` tilt) or true vertical plumb (`> 45°` tilt).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn solve_two_point_horizon_roll(
    start_x: f32,
    start_y: f32,
    end_x: f32,
    end_y: f32,
    aspect_ratio: f32,
) -> f32 {
    solve_two_point_horizon_roll_deg((start_x, start_y), (end_x, end_y), aspect_ratio)
}

/// Estimates automatic `horizon_roll_deg` and vertical `keystone_pitch` convergence from any
/// encoded photo or DNG negative using sub-bin Sobel orientation histograms.
///
/// # Errors
///
/// Returns an error string when `photo_bytes` is empty or cannot be decoded.
#[flutter_rust_bridge::frb]
pub fn estimate_auto_horizon_and_keystone(
    photo_bytes: Vec<u8>,
) -> Result<AutoGeometrySuggestion, String> {
    with_decoded_photo_or_dng_for_sampling(&photo_bytes, |pixels, width, height| {
        estimate_auto_horizon_and_keystone_rgb8(pixels, width, height)
    })
}

/// Automatically detects circular sensor dust spots in smooth regions (skies, studio backdrops,
/// water) and returns ready-to-apply non-destructive [`SpotHealStroke`]s with matched clean
/// source offsets.
///
/// # Errors
///
/// Returns an error string when `photo_bytes` is empty or cannot be decoded.
#[flutter_rust_bridge::frb]
pub fn detect_sensor_dust_spots(
    photo_bytes: Vec<u8>,
    existing_strokes: Vec<SpotHealStroke>,
    max_new_spots: u32,
) -> Result<Vec<SpotHealStroke>, String> {
    with_decoded_photo_or_dng_for_sampling(&photo_bytes, |pixels, width, height| {
        detect_sensor_dust_spots_rgb8(
            pixels,
            width,
            height,
            &existing_strokes,
            max_new_spots as usize,
        )
    })
}
