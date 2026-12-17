use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{
    capture::develop::{OutputGeometry, develop_raw_or_fallback},
    cli::io::{InputImage, load_input},
    color_science::{OutputColorSpace, gamut_map_rec2020_plane_to_rgb8_simd, iec_61966_2_1_eotf},
    constants::PERCENT_SCALE,
    recipe::FilmRecipe,
    scopes::{AwbAlgorithm, AwbTelemetry, compute_awb_telemetry, compute_frame_scopes},
};

/// Structured AWB telemetry emitted inside [`CliScopesJsonReport`].
#[derive(Debug, Clone, Copy, Serialize)]
pub struct CliAwbTelemetryJson {
    pub estimated_temperature_k: f32,
    pub estimated_tint: f32,
    pub r_gain: f32,
    pub g_gain: f32,
    pub b_gain: f32,
}

impl From<&AwbTelemetry> for CliAwbTelemetryJson {
    fn from(awb: &AwbTelemetry) -> Self {
        Self {
            estimated_temperature_k: awb.estimated_temperature_k,
            estimated_tint: awb.estimated_tint,
            r_gain: awb.r_gain,
            g_gain: awb.g_gain,
            b_gain: awb.b_gain,
        }
    }
}

/// Structured JSON report emitted by `filmic scopes --json`.
#[derive(Debug, Clone, Serialize)]
pub struct CliScopesJsonReport {
    pub path: PathBuf,
    pub width: u32,
    pub height: u32,
    pub focus_sharpness_score: f32,
    pub dynamic_range_stops: f32,
    pub mean_luma_ire: f32,
    pub shadow_clipping_percent: f32,
    pub highlight_clipping_percent: f32,
    pub awb_gray_world: CliAwbTelemetryJson,
    pub awb_white_patch: CliAwbTelemetryJson,
}

fn unpack_input_to_rgb(input: InputImage) -> Result<(Vec<u8>, u32, u32), String> {
    match input {
        InputImage::Rgb {
            rgb_pixels,
            width,
            height,
        } => Ok((rgb_pixels, width, height)),
        InputImage::WideGamutRec2020 {
            display_rec2020,
            width,
            height,
        } => {
            let lin_2020: Vec<[f32; 3]> = display_rec2020
                .into_iter()
                .map(|px| px.map(iec_61966_2_1_eotf))
                .collect();
            let srgb_pixels =
                gamut_map_rec2020_plane_to_rgb8_simd(&lin_2020, OutputColorSpace::Srgb);
            Ok((srgb_pixels, width, height))
        }
        InputImage::SceneLinearRec2020 {
            linear_rec2020,
            width,
            height,
        } => {
            let srgb_pixels =
                gamut_map_rec2020_plane_to_rgb8_simd(&linear_rec2020, OutputColorSpace::Srgb);
            Ok((srgb_pixels, width, height))
        }
        InputImage::Dng { file_bytes, .. } => {
            let dev = develop_raw_or_fallback(
                &file_bytes,
                &FilmRecipe::default(),
                None,
                OutputGeometry::Stored,
            )
            .map_err(|e| {
                format!(
                    "RAW scopes decode failed: {}",
                    crate::cli::sanitize_error(e)
                )
            })?;
            let buf = if dev.ungraded.pixels.is_empty() {
                dev.graded
            } else {
                dev.ungraded
            };
            Ok((buf.pixels, buf.width, buf.height))
        }
    }
}

fn print_awb_row(label: &str, awb: &AwbTelemetry) {
    println!(
        "{label:<22} {:.0}K (Tint: {:+.1}) | Gains [R:{:.2}, G:{:.2}, B:{:.2}]",
        awb.estimated_temperature_k, awb.estimated_tint, awb.r_gain, awb.g_gain, awb.b_gain
    );
}

/// Computes full frame scopes and AWB telemetry for an image into a structured [`CliScopesJsonReport`].
///
/// # Errors
///
/// Returns an error message if loading the image fails or frame scopes calculation fails.
pub fn compute_scopes_report(path: &Path) -> Result<CliScopesJsonReport, String> {
    let input = load_input(path)?;
    let (rgb_bytes, width, height) = unpack_input_to_rgb(input)?;

    let scopes =
        compute_frame_scopes(&rgb_bytes, width, height, AwbAlgorithm::GrayWorld).map_err(|e| {
            format!(
                "Frame scopes computation failed: {}",
                crate::cli::sanitize_error(e)
            )
        })?;
    let awb_gray = compute_awb_telemetry(&rgb_bytes, width, AwbAlgorithm::GrayWorld);
    let awb_patch = compute_awb_telemetry(&rgb_bytes, width, AwbAlgorithm::WhitePatch);

    Ok(CliScopesJsonReport {
        path: path.to_path_buf(),
        width,
        height,
        focus_sharpness_score: scopes.focus_sharpness_score,
        dynamic_range_stops: scopes.dynamic_range_stops,
        mean_luma_ire: scopes.mean_luma_ire,
        shadow_clipping_percent: scopes.shadow_clipping_ratio * PERCENT_SCALE,
        highlight_clipping_percent: scopes.highlight_clipping_ratio * PERCENT_SCALE,
        awb_gray_world: CliAwbTelemetryJson::from(&awb_gray),
        awb_white_patch: CliAwbTelemetryJson::from(&awb_patch),
    })
}

/// Computes and prints full frame scopes and AWB telemetry for an image.
///
/// # Errors
///
/// Returns an error message if loading the image fails or frame scopes calculation fails.
pub fn analyze_scopes(path: &Path) -> Result<(), String> {
    analyze_scopes_with_json(path, false)
}

/// Computes and prints full frame scopes and AWB telemetry, emitting JSON to stdout when `as_json` is set.
///
/// # Errors
///
/// Returns an error message if loading the image, computing scopes, or serializing JSON fails.
pub fn analyze_scopes_with_json(path: &Path, as_json: bool) -> Result<(), String> {
    let report = compute_scopes_report(path)?;
    if as_json {
        let json = serde_json::to_string_pretty(&report)
            .map_err(|e| format!("Failed to serialize scopes JSON: {e}"))?;
        println!("{json}");
        return Ok(());
    }

    let awb_gray = AwbTelemetry {
        estimated_temperature_k: report.awb_gray_world.estimated_temperature_k,
        estimated_tint: report.awb_gray_world.estimated_tint,
        r_gain: report.awb_gray_world.r_gain,
        g_gain: report.awb_gray_world.g_gain,
        b_gain: report.awb_gray_world.b_gain,
    };
    let awb_patch = AwbTelemetry {
        estimated_temperature_k: report.awb_white_patch.estimated_temperature_k,
        estimated_tint: report.awb_white_patch.estimated_tint,
        r_gain: report.awb_white_patch.r_gain,
        g_gain: report.awb_white_patch.g_gain,
        b_gain: report.awb_white_patch.b_gain,
    };

    println!("{}", crate::constants::BOX_DIVIDER);
    println!(
        "Frame Scopes Analysis: {} ({}×{})",
        report.path.display(),
        report.width,
        report.height
    );
    println!("{}", crate::constants::BOX_DIVIDER);
    println!("Focus Sharpness Score: {:.1}", report.focus_sharpness_score);
    println!(
        "Dynamic Range:         {:.1} EV stops",
        report.dynamic_range_stops
    );
    println!("Mean Scene Luma:       {:.1} IRE", report.mean_luma_ire);
    println!(
        "Shadow Crush (<2%):    {:.2}%",
        report.shadow_clipping_percent
    );
    println!(
        "Highlight Clip (>98%): {:.2}%",
        report.highlight_clipping_percent
    );
    print_awb_row("AWB (Gray-World):", &awb_gray);
    print_awb_row("AWB (White-Patch):", &awb_patch);
    println!("{}", crate::constants::BOX_DIVIDER);
    Ok(())
}
