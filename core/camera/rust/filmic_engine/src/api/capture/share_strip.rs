//! Thin delegation bridge to [`img_meta`]'s fail-closed, strict-allowlist metadata scrubbers
//! across JPEG (including MPF gain maps), PNG, `WebP`, `JPEG XL`, Classic TIFF/DNG, and streaming
//! ISO-BMFF/`QuickTime` (`MP4`/`MOV`).

#[cfg(not(target_arch = "wasm32"))]
use std::{path::Path, time::Duration};

pub(super) fn strip_metadata_for_share_impl(encoded_bytes: &[u8]) -> Result<Vec<u8>, String> {
    img_meta::scrub_media_metadata_for_share(encoded_bytes).map_err(|err| err.to_string())
}

pub(super) fn strip_photo_location_for_share_impl(photo_bytes: &[u8]) -> Result<Vec<u8>, String> {
    crate::capture::exif_xmp::strip_photo_location_bytes(photo_bytes).map_err(|err| err.to_string())
}

pub(super) fn scrub_dng_metadata_for_share_impl(dng_bytes: &[u8]) -> Result<Vec<u8>, String> {
    img_meta::scrub_dng_bytes_for_share(dng_bytes).map_err(|err| err.to_string())
}

pub(super) fn scrub_video_metadata_for_share_impl(video_bytes: &[u8]) -> Result<Vec<u8>, String> {
    img_meta::scrub_video_bytes_for_share(video_bytes).map_err(|err| err.to_string())
}

pub(super) fn scrub_video_location_for_share_impl(video_bytes: &[u8]) -> Result<Vec<u8>, String> {
    img_meta::scrub_video_location_only_bytes(video_bytes).map_err(|err| err.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn scrub_video_location_file_for_share_impl(
    input_path: &str,
    output_path: &str,
) -> Result<(), String> {
    let trimmed_in = input_path.trim();
    if trimmed_in.is_empty() {
        return Err("source video path is empty".to_owned());
    }
    let trimmed_out = output_path.trim();
    if trimmed_out.is_empty() {
        return Err("output video path is empty".to_owned());
    }
    img_meta::scrub_video_location_only_file(Path::new(trimmed_in), Path::new(trimmed_out))
        .map_err(|err| err.to_string())
}

#[cfg(target_arch = "wasm32")]
pub(super) fn scrub_video_location_file_for_share_impl(
    input_path: &str,
    output_path: &str,
) -> Result<(), String> {
    if input_path.trim().is_empty() || output_path.trim().is_empty() {
        return Err("video path is empty".to_owned());
    }
    Err(
        "filesystem video location scrubbing is unsupported on Web; use scrub_video_location_for_share"
            .to_owned(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn stage_scrubbed_video_file_impl(
    source_path: String,
    display_file_name: String,
) -> Result<String, String> {
    let trimmed = source_path.trim();
    if trimmed.is_empty() {
        return Err("source video path is empty".to_owned());
    }
    let staged =
        img_meta::stage_scrubbed_video_file_for_share(Path::new(trimmed), &display_file_name)
            .map_err(|err| err.to_string())?;
    drop((source_path, display_file_name));
    staged
        .into_os_string()
        .into_string()
        .map_err(|_| "staged share path is not valid UTF-8".to_owned())
}

#[cfg(target_arch = "wasm32")]
pub(super) fn stage_scrubbed_video_file_impl(
    source_path: String,
    display_file_name: String,
) -> Result<String, String> {
    drop((source_path, display_file_name));
    Err(
        "filesystem video staging is unsupported on Web; use scrub_video_metadata_for_share"
            .to_owned(),
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn delete_staged_share_file_impl(staged_path: &str) -> Result<bool, String> {
    let trimmed = staged_path.trim();
    if trimmed.is_empty() {
        return Ok(false);
    }
    img_meta::delete_staged_share_file(Path::new(trimmed)).map_err(|err| err.to_string())
}

#[cfg(target_arch = "wasm32")]
pub(super) fn delete_staged_share_file_impl(staged_path: &str) -> Result<bool, String> {
    if staged_path.trim().is_empty() {
        return Ok(false);
    }
    Err("filesystem share staging is unsupported on Web".to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
pub(super) fn sweep_expired_staged_share_files_impl(max_age_secs: u64) -> Result<u64, String> {
    let removed = img_meta::sweep_expired_staged_share_files(Duration::from_secs(max_age_secs))
        .map_err(|err| err.to_string())?;
    Ok(u64::try_from(removed).unwrap_or(u64::MAX))
}

#[cfg(target_arch = "wasm32")]
pub(super) fn sweep_expired_staged_share_files_impl(max_age_secs: u64) -> Result<u64, String> {
    if max_age_secs == u64::MAX {
        return Ok(0);
    }
    Err("filesystem share staging sweep is unsupported on Web".to_owned())
}
