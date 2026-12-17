//! Live viewfinder frame rendering, real-time scopes, AWB, physical-sensor `DoF`, AF subject
//! tracker controls, and rangefinder patch FFI helpers.
//!
//! NOTE: Never declare `const` items inside `src/api/**` (`flutter_rust_bridge` 2.8 exports every
//! `const` in `src/api/**` as a broken getter); import constants from domain modules instead.

use serde::{Deserialize, Serialize};

use super::{LiveViewfinderFrame, sanitize_recipe};
use crate::{
    capture::{
        af_tracking::{
            AfTrackingMode, AfTrackingUpdate, lock_global_af_subject, reset_global_af_subject,
            update_global_af_subject,
        },
        error::CaptureError,
        focus_zone::DepthOfFieldZone,
    },
    constants::{RGB_CHANNELS, Stopwatch},
    cpu_reference_overlays::{
        PreclipGamutSource, apply_preview_overlays_with_preclip_gamut_in_place,
    },
    pipeline::grading::{
        grade_bayer_rggb_fused_gpu, grade_float_plane_owned_or_fallback, grade_rgb_or_fallback,
    },
    presets::{FilmStockId, resolve_active_lut},
    recipe::FilmRecipe,
    scopes::{
        AwbAlgorithm, AwbTelemetry, DEFAULT_SCOPE_MAX_DIM, FrameScopes, RangefinderPatchState,
        SyntheticScenePreset, compute_awb_telemetry, compute_central_patch_sharpness,
        compute_frame_scopes, compute_frame_scopes_downscaled_with_awb,
        compute_rangefinder_patch_state,
        compute_spot_meter_exposure_ev as compute_spot_meter_ev_impl, encode_rgb_to_bmp,
        generate_synthetic_bayer_16bit_le, generate_synthetic_rgb_frame,
    },
};

/// Computes auto white balance (`estimated_temperature_k`, `estimated_tint`, and RGB channel gains)
/// from an 8-bit RGB buffer.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn calculate_frame_awb(
    rgb_bytes: Vec<u8>,
    width: u32,
    algorithm: AwbAlgorithm,
) -> AwbTelemetry {
    compute_awb_telemetry(&rgb_bytes, width, algorithm)
}

/// Decodes a 24-bit uncompressed Windows BMP buffer (top-down or bottom-up, `BGR -> RGB`,
/// 4-byte padded row stride) via `img_codecs::decode_bmp_to_rgb8` and computes [`AwbTelemetry`].
///
/// # Errors
///
/// Returns an error string if `bmp_bytes` is truncated, compressed, or not a valid 24-bit BMP.
#[flutter_rust_bridge::frb(sync)]
pub fn calculate_bmp_awb(
    bmp_bytes: Vec<u8>,
    algorithm: AwbAlgorithm,
) -> Result<AwbTelemetry, String> {
    let (rgb, width, _height) =
        img_codecs::decode_bmp_to_rgb8(&bmp_bytes).map_err(|err| err.to_string())?;
    Ok(compute_awb_telemetry(&rgb, width, algorithm))
}

/// Decodes a 24-bit uncompressed Windows BMP buffer (top-down or bottom-up, `BGR -> RGB`,
/// 4-byte padded row stride) via `img_codecs::decode_bmp_to_rgb8` and computes full [`FrameScopes`].
///
/// # Errors
///
/// Returns an error string if `bmp_bytes` is malformed or scope evaluation fails.
#[flutter_rust_bridge::frb(sync)]
pub fn compute_bmp_scopes(
    bmp_bytes: Vec<u8>,
    algorithm: AwbAlgorithm,
) -> Result<FrameScopes, String> {
    let (rgb, width, height) =
        img_codecs::decode_bmp_to_rgb8(&bmp_bytes).map_err(|err| err.to_string())?;
    compute_live_scopes(rgb, width, height, algorithm)
}

/// Decodes a 24-bit uncompressed Windows BMP buffer (top-down or bottom-up, `BGR -> RGB`,
/// 4-byte padded row stride) via `img_codecs::decode_bmp_to_rgb8` and computes the optical
/// rangefinder split-image [`RangefinderPatchState`].
///
/// # Errors
///
/// Returns an error string if `bmp_bytes` is truncated, compressed, or not a valid 24-bit BMP.
#[flutter_rust_bridge::frb(sync)]
pub fn compute_bmp_rangefinder_patch(
    bmp_bytes: Vec<u8>,
    prev_peak_sharpness: f32,
    prev_sharpness: f32,
    dial_delta_m: f32,
) -> Result<RangefinderPatchState, String> {
    let (rgb, width, height) =
        img_codecs::decode_bmp_to_rgb8(&bmp_bytes).map_err(|err| err.to_string())?;
    Ok(compute_rangefinder_patch_state(
        &rgb,
        width,
        height,
        prev_peak_sharpness,
        prev_sharpness,
        dial_delta_m,
    ))
}

pub(super) fn checked_rgb_byte_len(width: u32, height: u32) -> Result<usize, String> {
    (width as usize)
        .checked_mul(height as usize)
        .and_then(|px| px.checked_mul(RGB_CHANNELS))
        .ok_or_else(|| "RGB byte length overflow".to_string())
}

/// Computes full [`FrameScopes`] (256-bin RGB/Luma histograms, 64-column IRE waveform,
/// clipping ratios, focus sharpness, and AWB telemetry) for an 8-bit RGB buffer.
///
/// # Errors
///
/// Returns an error string if dimensions are zero or the buffer is smaller than `width * height * 3`.
#[flutter_rust_bridge::frb(sync)]
pub fn compute_live_scopes(
    rgb_bytes: Vec<u8>,
    width: u32,
    height: u32,
    awb_algorithm: AwbAlgorithm,
) -> Result<FrameScopes, String> {
    if width <= DEFAULT_SCOPE_MAX_DIM && height <= DEFAULT_SCOPE_MAX_DIM {
        return compute_frame_scopes(&rgb_bytes, width, height, awb_algorithm);
    }
    let expected_len = checked_rgb_byte_len(width, height)?;
    if rgb_bytes.len() < expected_len {
        return Err(format!(
            "RGB buffer too small: got {} bytes, expected at least {expected_len}",
            rgb_bytes.len()
        ));
    }
    Ok(compute_frame_scopes_downscaled_with_awb(
        &rgb_bytes,
        width,
        height,
        DEFAULT_SCOPE_MAX_DIM,
        awb_algorithm,
    ))
}

/// Computes the Rec. 709 luminance standard deviation (IRE, `0.0..=50.0`) from a 256-bin
/// [`FrameScopes::luma_histogram`] for preview-matched RAW contrast solving.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn compute_histogram_luma_std_ire(luma_histogram: Vec<u32>) -> Option<f32> {
    crate::capture::exposure_match::histogram_luma_std_ire(&luma_histogram)
}

struct LiveViewfinderFrameParams<'a> {
    scene: SyntheticScenePreset,
    width: u32,
    height: u32,
    iso: u32,
    shutter_speed_s: f32,
    focus_distance_m: f32,
    time_sec: f32,
    use_bayer_raw: bool,
    grade_recipe: &'a FilmRecipe,
    ungraded_rgb: &'a [u8],
    lut_slice: Option<&'a [f32]>,
    stock_id: Option<FilmStockId>,
}

fn resolve_viewfinder_frame_rgb(
    params: &LiveViewfinderFrameParams<'_>,
) -> Result<(Vec<u8>, String), String> {
    let rgb_recipe = params.grade_recipe.for_rgb_input();
    if params.use_bayer_raw {
        let raw_16 = generate_synthetic_bayer_16bit_le(
            params.scene,
            params.width,
            params.height,
            params.iso,
            params.shutter_speed_s,
            params.focus_distance_m,
            params.time_sec,
        );
        if let Some((graded, _ungraded, execution_backend)) = grade_bayer_rggb_fused_gpu(
            &raw_16,
            params.width,
            params.height,
            params.grade_recipe,
            params.lut_slice,
            params.stock_id,
        ) {
            return Ok((graded, execution_backend));
        }
        let demosaiced_f32 = crate::gpu_bayer_calibrate::demosaic_rggb_f32_gpu_or_fallback(
            &raw_16,
            params.width,
            params.height,
            params.grade_recipe,
        )
        .map_err(|e| e.to_string())?;
        Ok(grade_float_plane_owned_or_fallback(
            demosaiced_f32,
            params.width,
            params.height,
            &rgb_recipe,
            params.lut_slice,
            params.stock_id,
        ))
    } else {
        Ok(grade_rgb_or_fallback(
            params.ungraded_rgb,
            params.width,
            params.height,
            &rgb_recipe,
            params.lut_slice,
            params.stock_id,
        ))
    }
}

/// Strongly-typed request for rendering a graded live viewfinder frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveViewfinderFrameRequest {
    /// Synthetic camera scene preset to render.
    pub scene: SyntheticScenePreset,
    /// Output viewfinder frame width in pixels.
    pub width: u32,
    /// Output viewfinder frame height in pixels.
    pub height: u32,
    /// Film recipe parameters for live grading.
    pub recipe: FilmRecipe,
    /// Optional active film stock ID for 3D LUT resolution.
    pub stock_id: Option<FilmStockId>,
    /// Exposure sensitivity in ISO (`50..=6400`).
    pub iso: u32,
    /// Exposure time in seconds.
    pub shutter_speed_s: f32,
    /// Lens focus distance in meters.
    pub focus_distance_m: f32,
    /// Monotonic animation time in seconds.
    pub time_sec: f32,
    /// Whether to run the 16-bit Bayer RAW demosaic + grade path instead of 8-bit RGB.
    pub use_bayer_raw_pipeline: bool,
}

pub(super) fn apply_preview_overlays_with_clean_source(
    graded_rgb: &mut [u8],
    clean_pre_grain_rgb: Option<&[u8]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    if !recipe.has_any_monitoring_overlay() {
        return;
    }
    let preclip = clean_pre_grain_rgb.map_or(PreclipGamutSource::None, PreclipGamutSource::Rgb8);
    apply_preview_overlays_with_preclip_gamut_in_place(
        graded_rgb,
        preclip,
        clean_pre_grain_rgb,
        width,
        height,
        recipe,
    );
}

pub(super) fn apply_preview_overlays_if_enabled(
    graded_rgb: &mut [u8],
    preclip: PreclipGamutSource<'_>,
    clean_peaking_rgb: Option<&[u8]>,
    width: u32,
    height: u32,
    recipe: &FilmRecipe,
) {
    if !recipe.has_any_monitoring_overlay() {
        return;
    }
    apply_preview_overlays_with_preclip_gamut_in_place(
        graded_rgb,
        preclip,
        clean_peaking_rgb,
        width,
        height,
        recipe,
    );
}

/// Renders a live viewfinder frame from a strongly-typed [`LiveViewfinderFrameRequest`].
///
/// # Errors
///
/// Returns an error when `width` or `height` is zero or frame resolution fails.
#[flutter_rust_bridge::frb(sync)]
pub fn render_live_viewfinder_frame(
    request: LiveViewfinderFrameRequest,
) -> Result<LiveViewfinderFrame, String> {
    let LiveViewfinderFrameRequest {
        scene,
        width,
        height,
        recipe,
        stock_id,
        iso,
        shutter_speed_s,
        focus_distance_m,
        time_sec,
        use_bayer_raw_pipeline,
    } = request;
    if width == 0 || height == 0 {
        return Err("Viewfinder width and height must be positive".to_string());
    }
    let start = Stopwatch::start();
    let mut sanitized = sanitize_recipe(recipe);
    let safe_time = if time_sec.is_finite() && time_sec >= 0.0 {
        time_sec
    } else {
        0.0
    };
    sanitized.time = safe_time;

    let ungraded_rgb = generate_synthetic_rgb_frame(
        scene,
        width,
        height,
        iso,
        shutter_speed_s,
        focus_distance_m,
        time_sec,
    );
    let ungraded_bmp_bytes = encode_rgb_to_bmp(&ungraded_rgb, width, height);

    let lut_arc = resolve_active_lut(stock_id).map(|l| l.floats);
    let lut_slice = lut_arc.as_deref().map(Vec::as_slice);

    let grade_recipe = sanitized.for_live_preview();

    let (mut graded_rgb, execution_backend) =
        resolve_viewfinder_frame_rgb(&LiveViewfinderFrameParams {
            scene,
            width,
            height,
            iso,
            shutter_speed_s,
            focus_distance_m,
            time_sec,
            use_bayer_raw: use_bayer_raw_pipeline,
            grade_recipe: &grade_recipe,
            ungraded_rgb: &ungraded_rgb,
            lut_slice,
            stock_id,
        })?;

    let mut scopes = super::compute_viewfinder_scopes_for_recipe(
        &graded_rgb,
        width,
        height,
        &sanitized,
        DEFAULT_SCOPE_MAX_DIM,
    );
    // Evaluate focus sharpness on the clean pre-grain luminance buffer so synthetic film grain
    // (`grain_amount > 0`) never inflates focus sharpness scores on defocused frames (`AF-11`).
    scopes.focus_sharpness_score = compute_central_patch_sharpness(&ungraded_rgb, width, height);

    apply_preview_overlays_with_clean_source(
        &mut graded_rgb,
        Some(&ungraded_rgb),
        width,
        height,
        &sanitized,
    );

    let graded_bmp_bytes = encode_rgb_to_bmp(&graded_rgb, width, height);
    let processing_time_ms = start.elapsed_ms();

    Ok(LiveViewfinderFrame {
        width,
        height,
        graded_bmp_bytes,
        ungraded_bmp_bytes,
        scopes,
        execution_backend,
        processing_time_ms,
    })
}

/// Computes physical thin-lens depth of field and hyperfocal distance for a physical sensor
/// (`coc_mm = sqrt(sensor_width_mm² + sensor_height_mm²) / 1500.0`) (`B8`).
///
/// # Errors
///
/// Returns [`CaptureError`] (`InvalidInput`) if `focal_length_mm`, `aperture_f_number`, or
/// `focus_distance_m` is non-finite or non-positive.
#[flutter_rust_bridge::frb(sync)]
pub fn calculate_depth_of_field_zone_for_sensor(
    focus_distance_m: f32,
    aperture_f_number: f32,
    focal_length_mm: f32,
    sensor_width_mm: f32,
    sensor_height_mm: f32,
) -> Result<DepthOfFieldZone, CaptureError> {
    crate::capture::focus_zone::calculate_depth_of_field_zone_for_sensor(
        focus_distance_m,
        aperture_f_number,
        focal_length_mm,
        sensor_width_mm,
        sensor_height_mm,
    )
}

/// Request parameters for latching a tracked autofocus subject in [`lock_af_subject_tracker`] (`AF-09`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct AfSubjectLockRequest {
    /// Preview frame width in pixels.
    pub width: u32,
    /// Preview frame height in pixels.
    pub height: u32,
    /// Active autofocus tracking mode.
    pub mode: AfTrackingMode,
    /// Normalized horizontal subject center in `[0.0, 1.0]`.
    pub center_x_norm: f32,
    /// Normalized vertical subject center in `[0.0, 1.0]`.
    pub center_y_norm: f32,
    /// Initial normalized bounding-box width in `[0.08, 0.75]`.
    pub width_norm: f32,
    /// Initial normalized bounding-box height in `[0.08, 0.75]`.
    pub height_norm: f32,
}

/// Latches a tracked autofocus subject template in the live viewfinder [`crate::capture::af_tracking::AfSubjectTracker`] (`AF-09`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn lock_af_subject_tracker(
    rgb_bytes: Vec<u8>,
    request: AfSubjectLockRequest,
) -> AfTrackingUpdate {
    let (eff_w, eff_h, native_arc) = crate::preview_buffer::resolve_native_preview_or_dims(
        &rgb_bytes,
        request.width,
        request.height,
    );
    let effective_rgb = native_arc
        .as_deref()
        .map_or(rgb_bytes.as_slice(), Vec::as_slice);
    lock_global_af_subject(
        effective_rgb,
        eff_w,
        eff_h,
        request.mode,
        (request.center_x_norm, request.center_y_norm),
        (request.width_norm, request.height_norm),
    )
}

/// Advances the latched live-viewfinder [`crate::capture::af_tracking::AfSubjectTracker`] onto the current frame (`AF-09`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn update_af_subject_tracker(rgb_bytes: Vec<u8>, width: u32, height: u32) -> AfTrackingUpdate {
    let (eff_w, eff_h, native_arc) =
        crate::preview_buffer::resolve_native_preview_or_dims(&rgb_bytes, width, height);
    let effective_rgb = native_arc
        .as_deref()
        .map_or(rgb_bytes.as_slice(), Vec::as_slice);
    update_global_af_subject(effective_rgb, eff_w, eff_h)
}

/// Resets the live-viewfinder [`crate::capture::af_tracking::AfSubjectTracker`] (`AF-09`).
#[flutter_rust_bridge::frb(sync)]
pub fn reset_af_subject_tracker() {
    reset_global_af_subject();
}

/// Computes the optical rangefinder split-image patch state (`S5`, `AF-10`, `AF-11`) from the live viewfinder frame.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn compute_rangefinder_patch(
    rgb: Vec<u8>,
    width: u32,
    height: u32,
    prev_peak_sharpness: f32,
    prev_sharpness: f32,
    dial_delta_m: f32,
) -> RangefinderPatchState {
    let (eff_w, eff_h, native_arc) =
        crate::preview_buffer::resolve_native_preview_or_dims(&rgb, width, height);
    let effective_rgb = native_arc.as_deref().map_or(rgb.as_slice(), Vec::as_slice);
    compute_rangefinder_patch_state(
        effective_rgb,
        eff_w,
        eff_h,
        prev_peak_sharpness,
        prev_sharpness,
        dial_delta_m,
    )
}

/// Evaluates Zone V (`18%` linear middle-grey) spot-exposure metering EV (`1/3`-stop quantized)
/// at normalized coordinates `(norm_x, norm_y)` with patch radius `radius_norm` on an ungraded
/// RGB8 or 24-bit BMP viewfinder frame.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn compute_spot_meter_exposure_ev(
    rgb_bytes: Vec<u8>,
    width: u32,
    height: u32,
    norm_x: f32,
    norm_y: f32,
    radius_norm: f32,
) -> f32 {
    let (eff_w, eff_h, native_arc) =
        crate::preview_buffer::resolve_native_preview_or_dims(&rgb_bytes, width, height);
    let effective_rgb = native_arc
        .as_deref()
        .map_or(rgb_bytes.as_slice(), Vec::as_slice);
    compute_spot_meter_ev_impl(effective_rgb, eff_w, eff_h, norm_x, norm_y, radius_norm)
}

/// Decodes any encoded preview/photo buffer (24-bit BMP, JPEG, WebP, JPEG XL, PNG, TIFF) in Rust
/// and computes full SIMD [`FrameScopes`] (`256`-bin histograms, `64`-col IRE waveform, vectorscope,
/// sharpness, and AWB telemetry) without pixel unpacking in Dart.
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn compute_scopes_from_encoded_bytes(
    encoded_bytes: Vec<u8>,
    awb_algorithm: AwbAlgorithm,
) -> Option<FrameScopes> {
    if encoded_bytes.is_empty() {
        return None;
    }
    let decoded = crate::capture::image_ops::decode_upright_rgb_from_encoded_bytes(&encoded_bytes)
        .map_err(|err| log::debug!("compute_scopes_from_encoded_bytes decode failed: {err}"))
        .ok()?;
    compute_live_scopes(decoded.pixels, decoded.width, decoded.height, awb_algorithm)
        .map_err(|err| log::debug!("compute_scopes_from_encoded_bytes scopes failed: {err}"))
        .ok()
}

/// Evaluates Calibration Bench synthetic scene depth in meters (`1.2 m` foreground, `2.5 m`
/// midground, `4.5 m` background) at `(u_norm, v_norm)` in Rust (`synthetic_scenes`).
#[flutter_rust_bridge::frb(sync)]
#[must_use]
pub fn sample_synthetic_scene_depth_m(
    scene: SyntheticScenePreset,
    u_norm: f32,
    v_norm: f32,
) -> f32 {
    crate::synthetic_scenes::sample_synthetic_focus_target_depth_meters(scene, u_norm, v_norm)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_bottom_up_bmp_24(rgb: &[u8], width: u32, height: u32) -> Vec<u8> {
        let mut bmp = img_codecs::encode_rgb8_to_bmp(rgb, width, height).expect("encode bmp");
        // Flip DIB height from negative (top-down) to positive (bottom-up) and reverse rows.
        bmp[22..26].copy_from_slice(&i32::try_from(height).expect("h").to_le_bytes());
        let row_stride = ((width as usize) * RGB_CHANNELS).next_multiple_of(4);
        let pixel_data = &mut bmp[54..];
        let h = height as usize;
        for y in 0..(h / 2) {
            let top = y * row_stride;
            let bot = (h - 1 - y) * row_stride;
            for x in 0..row_stride {
                pixel_data.swap(top + x, bot + x);
            }
        }
        bmp
    }

    #[test]
    fn bmp_awb_scopes_and_rangefinder_match_rgb8_for_top_down_and_bottom_up_padded_strides() {
        // Non-multiple-of-4 width (17 px -> 51 B raw -> 52 B padded row stride) catches stride bugs.
        const W: u32 = 17;
        const H: u32 = 13;
        let rgb = generate_synthetic_rgb_frame(
            SyntheticScenePreset::ColorCheckerStudio,
            W,
            H,
            200,
            1.0 / 125.0,
            1.2,
            0.0,
        );
        let top_down_bmp = img_codecs::encode_rgb8_to_bmp(&rgb, W, H).expect("top-down bmp");
        let bottom_up_bmp = build_bottom_up_bmp_24(&rgb, W, H);

        let ref_awb = calculate_frame_awb(rgb.clone(), W, AwbAlgorithm::WeightedGrayWorld);
        let ref_scopes =
            compute_live_scopes(rgb.clone(), W, H, AwbAlgorithm::WeightedGrayWorld).expect("ref");
        let ref_patch = compute_rangefinder_patch(rgb, W, H, 10.0, 9.0, 0.05);

        for (label, bmp) in [("top-down", top_down_bmp), ("bottom-up", bottom_up_bmp)] {
            let awb =
                calculate_bmp_awb(bmp.clone(), AwbAlgorithm::WeightedGrayWorld).expect("bmp awb");
            assert_eq!(awb, ref_awb, "{label} AWB must match RGB8 bit-for-bit");

            let scopes = compute_bmp_scopes(bmp.clone(), AwbAlgorithm::WeightedGrayWorld)
                .expect("bmp scopes");
            assert_eq!(
                scopes, ref_scopes,
                "{label} scopes must match RGB8 bit-for-bit"
            );

            let patch = compute_bmp_rangefinder_patch(bmp, 10.0, 9.0, 0.05).expect("bmp patch");
            assert_eq!(
                patch, ref_patch,
                "{label} rangefinder patch must match RGB8 bit-for-bit"
            );
        }

        assert!(calculate_bmp_awb(b"NOT_A_BMP".to_vec(), AwbAlgorithm::GrayWorld).is_err());
        assert!(compute_bmp_scopes(Vec::new(), AwbAlgorithm::WhitePatch).is_err());
        assert!(compute_bmp_rangefinder_patch(vec![0; 12], 0.0, 0.0, 0.0).is_err());
    }
}
