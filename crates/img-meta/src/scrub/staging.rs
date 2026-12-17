//! Streaming temporary share-file staging, path-traversal-proof leaf sanitization, confined
//! deletion, and expired-file cleanup for large MP4/MOV video clips on native platforms.
//!
//! If any step (copy, open, header validation, allowlist scrub, or flush) fails, the partial
//! staged file is removed immediately and a typed [`ImgMetaError`] is returned — never leaving an
//! unscrubbed file on disk or returning a fallback path.

use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use super::{scrub_isobmff_location_only, scrub_video_stream_in_place};
use crate::error::ImgMetaError;

/// Canonical subdirectory inside the OS temporary folder holding scrubbed share files.
pub const SHARE_STAGING_SUBDIR: &str = "filmic_share_staging";

/// Default maximum age (`5 minutes`) before background cleanup deletes staged share files.
pub const DEFAULT_STAGED_SHARE_MAX_AGE: Duration = Duration::from_mins(5);

const STAGED_PREFIX: &str = "scrub_";
const LOCATION_TMP_PREFIX: &str = ".loc_scrub_";
const FALLBACK_DISPLAY_NAME: &str = "clip.mp4";
const MAX_DISPLAY_NAME_BYTES: usize = 120;

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);

fn default_staging_dir() -> PathBuf {
    std::env::temp_dir().join(SHARE_STAGING_SUBDIR)
}

/// Sanitizes an arbitrary caller-supplied display filename into a single safe leaf filename with
/// zero directory separators, traversal tokens (`..`), NUL/control bytes, or leading dots.
#[must_use]
pub fn sanitize_staged_display_name(raw_name: &str) -> String {
    let normalized = raw_name.trim().replace('\\', "/");
    let leaf = normalized
        .rsplit('/')
        .find(|seg| !seg.is_empty())
        .unwrap_or("")
        .trim();
    if leaf.is_empty() || leaf == "." || leaf == ".." {
        return FALLBACK_DISPLAY_NAME.to_owned();
    }
    let filtered: String = leaf
        .chars()
        .filter(|c| !c.is_control() && *c != '/' && *c != '\\')
        .collect::<String>()
        .replace("..", "_")
        .trim_start_matches('.')
        .trim()
        .to_owned();
    if filtered.is_empty() || filtered == "." || filtered == ".." {
        return FALLBACK_DISPLAY_NAME.to_owned();
    }
    if filtered.len() <= MAX_DISPLAY_NAME_BYTES {
        return filtered;
    }
    // Preserve extension while truncating overlong stems on a valid UTF-8 boundary.
    if let Some(dot_idx) = filtered.rfind('.')
        && dot_idx > 0
        && dot_idx + 1 < filtered.len()
    {
        let ext = &filtered[dot_idx..];
        if ext.len() < MAX_DISPLAY_NAME_BYTES && ext.len() <= 16 {
            let mut stem_end = MAX_DISPLAY_NAME_BYTES - ext.len();
            while stem_end > 0 && !filtered.is_char_boundary(stem_end) {
                stem_end -= 1;
            }
            if stem_end > 0 {
                return format!("{}{ext}", &filtered[..stem_end]);
            }
        }
    }
    let mut end = MAX_DISPLAY_NAME_BYTES;
    while !filtered.is_char_boundary(end) {
        end -= 1;
    }
    filtered[..end].to_owned()
}

fn is_direct_child_of_dir(candidate: &Path, dir: &Path) -> bool {
    let Some(parent) = candidate.parent() else {
        return false;
    };
    let Some(file_name) = candidate.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    if file_name.is_empty() || file_name == "." || file_name == ".." {
        return false;
    }
    if parent == dir {
        return true;
    }
    match (fs::canonicalize(parent), fs::canonicalize(dir)) {
        (Ok(cp), Ok(cd)) => cp == cd,
        _ => false,
    }
}

/// Copies `source_path` into `staging_dir` and scrubs ISO-BMFF/QuickTime metadata boxes in place
/// without buffering `mdat` media frames into memory. Deletes the temporary file on any error.
///
/// # Errors
///
/// Returns [`ImgMetaError::Io`] if `source_path` is missing or unreadable, or [`ImgMetaError`] if
/// the container is malformed or cannot be verified clean.
pub fn stage_scrubbed_video_file_in_dir(
    source_path: &Path,
    display_file_name: &str,
    staging_dir: &Path,
) -> Result<PathBuf, ImgMetaError> {
    let meta = fs::metadata(source_path).map_err(|e| {
        ImgMetaError::Io(format!(
            "source video '{}' unavailable: {e}",
            source_path.display()
        ))
    })?;
    if !meta.is_file() {
        return Err(ImgMetaError::Io(format!(
            "source video '{}' is not a regular file",
            source_path.display()
        )));
    }
    fs::create_dir_all(staging_dir).map_err(|e| {
        ImgMetaError::Io(format!(
            "failed creating share staging dir '{}': {e}",
            staging_dir.display()
        ))
    })?;
    let safe_leaf = sanitize_staged_display_name(display_file_name);
    let micros = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_micros(),
        Err(err) => {
            log::debug!("stage_scrubbed_video_file: system clock precedes UNIX_EPOCH: {err}");
            0
        }
    };
    let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let staged_name = format!("{STAGED_PREFIX}{micros}_{seq}_{safe_leaf}");
    let staged_path = staging_dir.join(staged_name);

    let scrub_result = (|| -> Result<(), ImgMetaError> {
        fs::copy(source_path, &staged_path).map_err(|e| {
            ImgMetaError::Io(format!(
                "failed copying '{}' to staging: {e}",
                source_path.display()
            ))
        })?;
        let mut file: File = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&staged_path)
            .map_err(|e| ImgMetaError::Io(format!("failed opening staged video: {e}")))?;
        scrub_video_stream_in_place(&mut file)?;
        file.sync_data()
            .map_err(|e| ImgMetaError::Io(format!("failed flushing scrubbed video: {e}")))
    })();

    if let Err(err) = scrub_result {
        if let Err(rm_err) = fs::remove_file(&staged_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(ImgMetaError::Io(format!(
                "{err} (and cleanup of '{}' failed: {rm_err})",
                staged_path.display()
            )));
        }
        return Err(err);
    }
    Ok(staged_path)
}

/// Copies `source_path` into the OS temporary `filmic_share_staging` directory and scrubs all
/// non-allowlisted ISO-BMFF/QuickTime metadata boxes in place.
///
/// # Errors
///
/// Returns [`ImgMetaError`] if staging I/O fails or if the video container is malformed.
pub fn stage_scrubbed_video_file_for_share(
    source_path: &Path,
    display_file_name: &str,
) -> Result<PathBuf, ImgMetaError> {
    stage_scrubbed_video_file_in_dir(source_path, display_file_name, &default_staging_dir())
}

/// Deletes a previously staged share file strictly confined to `filmic_share_staging`.
///
/// Returns `Ok(true)` when deleted, `Ok(false)` when outside `filmic_share_staging` or already
/// removed, and `Err` on unexpected filesystem failure.
///
/// # Errors
///
/// Returns [`ImgMetaError::Io`] if deletion fails for a reason other than `NotFound`.
pub fn delete_staged_share_file(staged_path: &Path) -> Result<bool, ImgMetaError> {
    let dir = default_staging_dir();
    if !is_direct_child_of_dir(staged_path, &dir) {
        return Ok(false);
    }
    match fs::remove_file(staged_path) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(err) => Err(ImgMetaError::Io(format!(
            "failed removing staged file '{}': {err}",
            staged_path.display()
        ))),
    }
}

/// Removes regular files in `staging_dir` whose last-modified timestamp is older than `max_age`,
/// returning the count of removed files.
///
/// # Errors
///
/// Returns [`ImgMetaError::Io`] if reading the staging directory fails.
pub fn sweep_expired_staged_share_files_in_dir(
    staging_dir: &Path,
    max_age: Duration,
) -> Result<usize, ImgMetaError> {
    if !staging_dir.exists() {
        return Ok(0);
    }
    let cutoff = SystemTime::now().checked_sub(max_age).unwrap_or(UNIX_EPOCH);
    let entries = fs::read_dir(staging_dir).map_err(|e| {
        ImgMetaError::Io(format!(
            "failed listing share staging dir '{}': {e}",
            staging_dir.display()
        ))
    })?;
    let mut removed = 0_usize;
    for entry_res in entries {
        let entry =
            entry_res.map_err(|e| ImgMetaError::Io(format!("staging dir entry error: {e}")))?;
        let path = entry.path();
        let meta = match fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => {
                return Err(ImgMetaError::Io(format!(
                    "failed statting staged file '{}': {err}",
                    path.display()
                )));
            }
        };
        if !meta.file_type().is_file() {
            continue;
        }
        let modified = meta.modified().map_err(|e| {
            ImgMetaError::Io(format!(
                "failed reading mtime for '{}': {e}",
                path.display()
            ))
        })?;
        if modified < cutoff {
            match fs::remove_file(&path) {
                Ok(()) => removed += 1,
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => {
                    return Err(ImgMetaError::Io(format!(
                        "failed removing expired staged file '{}': {err}",
                        path.display()
                    )));
                }
            }
        }
    }
    Ok(removed)
}

/// Removes staged share files older than `max_age` from the default `filmic_share_staging` folder.
///
/// # Errors
///
/// Returns [`ImgMetaError::Io`] if directory traversal or file deletion fails.
pub fn sweep_expired_staged_share_files(max_age: Duration) -> Result<usize, ImgMetaError> {
    sweep_expired_staged_share_files_in_dir(&default_staging_dir(), max_age)
}

/// Copies `input_path` into a sibling temporary file in `output_path`'s parent directory, strips
/// ONLY location-bearing ISO-BMFF/`QuickTime` metadata boxes (`©xyz`, `loci`, `xyz `, `GPS `,
/// `gps `, `meta`/`keys`/`ilst` location items, and timed GPS tracks `gpmd`/`rtmd`/`camm`/`nmea`)
/// in `O(1)` memory, `sync_data`s, and atomically renames into `output_path`.
///
/// Supports both distinct destination paths (`input_path != output_path`) and crash-safe in-place
/// replacement (`input_path == output_path`). Deletes any temporary file on error.
///
/// # Errors
///
/// Returns [`ImgMetaError::Io`] if `input_path` is unavailable or filesystem operations fail, or
/// [`ImgMetaError`] if the container is malformed or cannot be verified clean.
pub fn scrub_video_location_only_file(
    input_path: &Path,
    output_path: &Path,
) -> Result<(), ImgMetaError> {
    let meta = fs::metadata(input_path).map_err(|e| {
        ImgMetaError::Io(format!(
            "source video '{}' unavailable: {e}",
            input_path.display()
        ))
    })?;
    if !meta.is_file() {
        return Err(ImgMetaError::Io(format!(
            "source video '{}' is not a regular file",
            input_path.display()
        )));
    }
    let out_dir = output_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(out_dir).map_err(|e| {
        ImgMetaError::Io(format!(
            "failed creating output dir '{}': {e}",
            out_dir.display()
        ))
    })?;
    let raw_leaf = output_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(FALLBACK_DISPLAY_NAME);
    let safe_leaf = sanitize_staged_display_name(raw_leaf);
    let micros = match SystemTime::now().duration_since(UNIX_EPOCH) {
        Ok(duration) => duration.as_micros(),
        Err(err) => {
            log::debug!("scrub_video_location_only_file: system clock precedes UNIX_EPOCH: {err}");
            0
        }
    };
    let seq = STAGE_COUNTER.fetch_add(1, Ordering::Relaxed);
    let tmp_name = format!(
        "{LOCATION_TMP_PREFIX}{}_{micros}_{seq}_{safe_leaf}",
        std::process::id()
    );
    let tmp_path = out_dir.join(tmp_name);

    let result = (|| -> Result<(), ImgMetaError> {
        fs::copy(input_path, &tmp_path).map_err(|e| {
            ImgMetaError::Io(format!(
                "failed copying '{}' to temp '{}': {e}",
                input_path.display(),
                tmp_path.display()
            ))
        })?;
        {
            let mut file: File = OpenOptions::new()
                .read(true)
                .write(true)
                .open(&tmp_path)
                .map_err(|e| ImgMetaError::Io(format!("failed opening temp video: {e}")))?;
            scrub_isobmff_location_only(&mut file)?;
            file.sync_data()
                .map_err(|e| ImgMetaError::Io(format!("failed flushing scrubbed video: {e}")))?;
        }
        fs::rename(&tmp_path, output_path).map_err(|e| {
            ImgMetaError::Io(format!(
                "failed atomically replacing '{}': {e}",
                output_path.display()
            ))
        })
    })();

    if let Err(err) = result {
        if let Err(rm_err) = fs::remove_file(&tmp_path)
            && rm_err.kind() != std::io::ErrorKind::NotFound
        {
            return Err(ImgMetaError::Io(format!(
                "{err} (and cleanup of '{}' failed: {rm_err})",
                tmp_path.display()
            )));
        }
        return Err(err);
    }
    Ok(())
}
