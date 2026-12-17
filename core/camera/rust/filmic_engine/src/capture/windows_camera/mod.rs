//! Windows Media Foundation / `DirectShow` camera device discovery and format capability parsing.

use serde::{Deserialize, Serialize};

use crate::capture::orientation::LensFacing;

const DEFAULT_CODEC_FORMAT: &str = "mjpeg";
const DEFAULT_SENSOR_WIDTH: u32 = 1920;
const DEFAULT_SENSOR_HEIGHT: u32 = 1080;
const DEFAULT_MAX_FPS: f32 = 30.0;

/// Discovered Windows Media Foundation / `DirectShow` video capture device descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowsCameraDeviceDescriptor {
    /// Human-readable device friendly name (e.g. `"Integrated Webcam"`).
    pub friendly_name: String,
    /// Optional `PnP` / Media Foundation symbolic link or alternative device identifier.
    pub alternative_name: Option<String>,
    /// Classified physical lens facing (`Front`, `Back`, or `External`).
    pub lens_facing: LensFacing,
}

/// Supported pixel/codec format and resolution on a Windows camera device.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WindowsCameraFormatDescriptor {
    /// Codec or pixel format identifier (e.g. `"mjpeg"`, `"yuyv422"`, `"nv12"`).
    pub codec_or_pixel_format: String,
    /// Frame width in pixels.
    pub width: u32,
    /// Frame height in pixels.
    pub height: u32,
    /// Maximum supported frame rate in frames per second.
    pub max_fps: f32,
}

impl WindowsCameraFormatDescriptor {
    /// Total pixel count (`width * height`).
    #[must_use]
    pub const fn pixel_count(&self) -> u64 {
        (self.width as u64) * (self.height as u64)
    }
}

/// Classifies camera [`LensFacing`] from a Windows camera friendly name.
#[must_use]
pub fn classify_windows_camera_lens_facing(name: &str) -> LensFacing {
    let lower = name.to_ascii_lowercase();
    if lower.contains("front")
        || lower.contains("facetime")
        || lower.contains("integrated")
        || lower.contains("selfie")
        || lower.contains("user")
    {
        LensFacing::Front
    } else if lower.contains("back")
        || lower.contains("rear")
        || lower.contains("world")
        || lower.contains("environment")
    {
        LensFacing::Back
    } else {
        LensFacing::External
    }
}

fn extract_quoted_segment(line: &str) -> Option<(&str, &str, &str)> {
    let start = line.find('"')?;
    let prefix = &line[..start];
    let rest = &line[start + 1..];
    let end = rest.find('"')?;
    Some((prefix, &rest[..end], &rest[end + 1..]))
}

fn is_dshow_pin_descriptor(prefix: &str) -> bool {
    let trimmed_lower = prefix.trim_end().to_ascii_lowercase();
    trimmed_lower.ends_with(" pin") || trimmed_lower.ends_with("]pin")
}

fn build_device_descriptor(
    friendly_name: String,
    alternative_name: Option<String>,
) -> WindowsCameraDeviceDescriptor {
    let lens_facing = classify_windows_camera_lens_facing(&friendly_name);
    WindowsCameraDeviceDescriptor {
        friendly_name,
        alternative_name,
        lens_facing,
    }
}

/// Parses Windows Media Foundation / `DirectShow` (`ffmpeg -list_devices true -f dshow`) device
/// enumeration output into [`WindowsCameraDeviceDescriptor`] records.
#[must_use]
pub fn parse_windows_camera_device_list(output: &str) -> Vec<WindowsCameraDeviceDescriptor> {
    let mut devices = Vec::new();
    let mut in_audio_section = false;
    let mut pending_name: Option<String> = None;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        let lower = line.to_ascii_lowercase();
        if lower.contains("video devices") {
            in_audio_section = false;
            continue;
        }
        if lower.contains("audio devices") {
            if let Some(name) = pending_name.take() {
                devices.push(build_device_descriptor(name, None));
            }
            in_audio_section = true;
            continue;
        }
        if in_audio_section || !lower.starts_with("[dshow") {
            continue;
        }
        if lower.contains("alternative name")
            && let Some((_, alt, _)) = extract_quoted_segment(line)
            && let Some(name) = pending_name.take()
        {
            devices.push(build_device_descriptor(name, Some(alt.to_string())));
            continue;
        }
        if let Some((prefix, quoted_name, trailing)) = extract_quoted_segment(line) {
            if is_dshow_pin_descriptor(prefix) {
                continue;
            }
            if let Some(prev) = pending_name.take() {
                devices.push(build_device_descriptor(prev, None));
            }
            let trimmed = quoted_name.trim();
            let trailing_lower = trailing.to_ascii_lowercase();
            if trimmed.is_empty()
                || trailing_lower.contains("(audio)")
                || trailing_lower.contains("(none)")
            {
                continue;
            }
            pending_name = Some(trimmed.to_string());
        }
    }
    if let Some(name) = pending_name.take() {
        devices.push(build_device_descriptor(name, None));
    }
    devices
}

/// Parses line-delimited Windows `Win32_PnPEntity` camera friendly names into deduplicated
/// [`WindowsCameraDeviceDescriptor`] records preserving discovery order.
#[must_use]
pub fn parse_windows_pnp_camera_list(output: &str) -> Vec<WindowsCameraDeviceDescriptor> {
    let mut devices: Vec<WindowsCameraDeviceDescriptor> = Vec::new();
    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if devices
            .iter()
            .any(|existing| existing.friendly_name == trimmed)
        {
            continue;
        }
        devices.push(build_device_descriptor(trimmed.to_string(), None));
    }
    devices
}

fn parse_format_token(line: &str) -> Option<String> {
    for prefix in ["vcodec=", "pixel_format="] {
        if let Some(pos) = line.find(prefix) {
            let after = &line[pos + prefix.len()..];
            let token: String = after
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !token.is_empty() {
                return Some(token.to_ascii_lowercase());
            }
        }
    }
    None
}

fn parse_max_size_and_fps(line: &str) -> Option<(u32, u32, f32)> {
    let max_idx = line.find("max s=")?;
    let after_max = &line[max_idx + "max s=".len()..];
    let mut parts = after_max.split_whitespace();
    let dims_str = parts.next()?;
    let (w_str, h_str) = dims_str.split_once('x')?;
    let Ok(width) = w_str.parse::<u32>() else {
        return None;
    };
    let Ok(height) = h_str.parse::<u32>() else {
        return None;
    };
    let mut max_fps = DEFAULT_MAX_FPS;
    for part in parts {
        if let Some(fps_str) = part.strip_prefix("fps=")
            && let Ok(parsed_fps) = fps_str.parse::<f32>()
        {
            max_fps = parsed_fps;
            break;
        }
    }
    if width > 0 && height > 0 {
        Some((width, height, max_fps))
    } else {
        None
    }
}

/// Parses Windows camera format/resolution options into [`WindowsCameraFormatDescriptor`] records.
#[must_use]
pub fn parse_windows_camera_format_options(output: &str) -> Vec<WindowsCameraFormatDescriptor> {
    let mut options = Vec::new();
    let mut current_format: Option<String> = None;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if let Some(fmt) = parse_format_token(line) {
            current_format = Some(fmt);
        }
        if let Some((width, height, max_fps)) = parse_max_size_and_fps(line) {
            let codec = current_format
                .clone()
                .unwrap_or_else(|| DEFAULT_CODEC_FORMAT.to_string());
            options.push(WindowsCameraFormatDescriptor {
                codec_or_pixel_format: codec,
                width,
                height,
                max_fps,
            });
        }
    }
    options
}

/// Selects the highest-resolution format option (preferring `mjpeg` on ties).
#[must_use]
pub fn select_best_windows_camera_format(
    options: &[WindowsCameraFormatDescriptor],
) -> WindowsCameraFormatDescriptor {
    let Some(first) = options.first() else {
        return WindowsCameraFormatDescriptor {
            codec_or_pixel_format: DEFAULT_CODEC_FORMAT.to_string(),
            width: DEFAULT_SENSOR_WIDTH,
            height: DEFAULT_SENSOR_HEIGHT,
            max_fps: DEFAULT_MAX_FPS,
        };
    };
    let mut best = first.clone();
    for candidate in options.iter().skip(1) {
        let cand_mjpeg = candidate.codec_or_pixel_format == DEFAULT_CODEC_FORMAT;
        let best_mjpeg = best.codec_or_pixel_format == DEFAULT_CODEC_FORMAT;
        if candidate.pixel_count() > best.pixel_count()
            || (candidate.pixel_count() == best.pixel_count() && cand_mjpeg && !best_mjpeg)
        {
            best = candidate.clone();
        }
    }
    best
}

#[cfg(test)]
mod tests;
