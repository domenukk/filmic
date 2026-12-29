//! Streaming temporary share-file staging, path-traversal-proof leaf sanitization, confined
//! deletion, and expired-file cleanup for large MP4/MOV video clips on native platforms.
//!
//! If any step (copy, open, header validation, allowlist scrub, or flush) fails, the partial
//! staged file is removed immediately and a typed [`ImgMetaError`] is returned — never leaving an
//! unscrubbed file on disk or returning a fallback path.

use std::{
    fs::{self, File, OpenOptions},
    path::{Path, PathBuf},
    sync::{
        PoisonError, RwLock,
        atomic::{AtomicU64, Ordering},
    },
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
#[cfg(unix)]
const STAGED_FILE_MODE_OWNER_RW: u32 = 0o600;

static STAGE_COUNTER: AtomicU64 = AtomicU64::new(0);
static SHARE_STAGING_BASE_DIR: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Overrides the base directory under which [`SHARE_STAGING_SUBDIR`] is created for staged share
/// files (for example, `context.cacheDir` on Android or the app cache directory on iOS).
///
/// Pass `None` to revert to `std::env::temp_dir()`.
pub fn set_share_staging_base_dir(dir: Option<PathBuf>) {
    let mut guard = SHARE_STAGING_BASE_DIR
        .write()
        .unwrap_or_else(PoisonError::into_inner);
    *guard = dir;
}

/// Returns the active directory used to stage scrubbed share files (`<base>/filmic_share_staging`).
#[must_use]
pub fn share_staging_dir() -> PathBuf {
    default_staging_dir()
}

fn default_staging_dir() -> PathBuf {
    let guard = SHARE_STAGING_BASE_DIR
        .read()
        .unwrap_or_else(PoisonError::into_inner);
    guard.as_ref().map_or_else(
        || std::env::temp_dir().join(SHARE_STAGING_SUBDIR),
        |configured| configured.join(SHARE_STAGING_SUBDIR),
    )
}

fn ensure_non_symlink_dir(dir: &Path, label: &str) -> Result<(), ImgMetaError> {
    match fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(ImgMetaError::Io(format!(
                    "refusing to write into symlink {label} '{}'",
                    dir.display()
                )));
            }
            if !meta.file_type().is_dir() {
                return Err(ImgMetaError::Io(format!(
                    "{label} '{}' is not a directory",
                    dir.display()
                )));
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            fs::create_dir_all(dir).map_err(|e| {
                ImgMetaError::Io(format!("failed creating {label} '{}': {e}", dir.display()))
            })?;
            let meta = fs::symlink_metadata(dir).map_err(|e| {
                ImgMetaError::Io(format!("failed statting {label} '{}': {e}", dir.display()))
            })?;
            if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
                return Err(ImgMetaError::Io(format!(
                    "{label} '{}' is not a regular directory after creation",
                    dir.display()
                )));
            }
            Ok(())
        }
        Err(err) => Err(ImgMetaError::Io(format!(
            "failed statting {label} '{}': {err}",
            dir.display()
        ))),
    }
}

/// Copies `source_path` into a newly created destination file at `dst_path` using `create_new`
/// (refusing to follow pre-existing symlinks or overwrite existing files) with `0o600` mode on
/// Unix, returning the open read/write file handle and setting `created = true` once created.
fn copy_to_new_private_file(
    source_path: &Path,
    dst_path: &Path,
    created: &mut bool,
) -> Result<File, ImgMetaError> {
    let mut src = File::open(source_path).map_err(|e| {
        ImgMetaError::Io(format!(
            "failed opening source video '{}': {e}",
            source_path.display()
        ))
    })?;
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(STAGED_FILE_MODE_OWNER_RW);
    }
    let mut dst = opts.open(dst_path).map_err(|e| {
        ImgMetaError::Io(format!(
            "failed creating exclusive staging file '{}': {e}",
            dst_path.display()
        ))
    })?;
    *created = true;
    std::io::copy(&mut src, &mut dst).map_err(|e| {
        ImgMetaError::Io(format!(
            "failed copying '{}' to staging '{}': {e}",
            source_path.display(),
            dst_path.display()
        ))
    })?;
    Ok(dst)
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
    ensure_non_symlink_dir(staging_dir, "share staging dir")?;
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

    let mut created = false;
    let scrub_result = (|| -> Result<(), ImgMetaError> {
        let mut file = copy_to_new_private_file(source_path, &staged_path, &mut created)?;
        scrub_video_stream_in_place(&mut file)?;
        file.sync_data()
            .map_err(|e| ImgMetaError::Io(format!("failed flushing scrubbed video: {e}")))
    })();

    if let Err(err) = scrub_result {
        if created
            && let Err(rm_err) = fs::remove_file(&staged_path)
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
    ensure_non_symlink_dir(out_dir, "output dir")?;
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

    let mut created = false;
    let result = (|| -> Result<(), ImgMetaError> {
        {
            let mut file = copy_to_new_private_file(input_path, &tmp_path, &mut created)?;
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
        if created
            && let Err(rm_err) = fs::remove_file(&tmp_path)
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

#[cfg(test)]
mod tests {
    use super::*;

    struct StagingBaseResetGuard;
    impl Drop for StagingBaseResetGuard {
        fn drop(&mut self) {
            set_share_staging_base_dir(None);
        }
    }

    fn minimal_valid_mp4() -> Vec<u8> {
        let mut out = Vec::new();
        let ftyp_payload = b"isom\x00\x00\x02\x00isom";
        let ftyp_len = u32::try_from(8 + ftyp_payload.len()).expect("ftyp len");
        out.extend_from_slice(&ftyp_len.to_be_bytes());
        out.extend_from_slice(b"ftyp");
        out.extend_from_slice(ftyp_payload);
        out
    }

    #[test]
    fn share_staging_base_dir_redirection_create_new_and_permissions() {
        let _guard = StagingBaseResetGuard;
        let root =
            std::env::temp_dir().join(format!("img_meta_staging_unit_{}", std::process::id()));
        drop(fs::remove_dir_all(&root));
        fs::create_dir_all(&root).expect("create test root");

        let custom_base = root.join("app_cache");
        set_share_staging_base_dir(Some(custom_base.clone()));
        assert_eq!(share_staging_dir(), custom_base.join(SHARE_STAGING_SUBDIR));

        let src = root.join("clip.mp4");
        fs::write(&src, minimal_valid_mp4()).expect("write src mp4");
        let staged = stage_scrubbed_video_file_for_share(&src, "clip.mp4").expect("stage mp4");
        assert_eq!(
            staged.parent(),
            Some(custom_base.join(SHARE_STAGING_SUBDIR).as_path())
        );

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::symlink_metadata(&staged)
                .expect("stat staged")
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, STAGED_FILE_MODE_OWNER_RW);
        }

        // `create_new` collision safety: existing target must fail and remain untouched.
        let existing = root.join("existing_target.mp4");
        fs::write(&existing, b"SENTINEL").expect("write sentinel");
        let mut created = false;
        assert!(copy_to_new_private_file(&src, &existing, &mut created).is_err());
        assert!(!created);
        assert_eq!(fs::read(&existing).expect("read sentinel"), b"SENTINEL");

        #[cfg(unix)]
        {
            let link_dir = root.join("symlink_stage_dir");
            let real_dir = root.join("real_dir");
            fs::create_dir_all(&real_dir).expect("mkdir real_dir");
            std::os::unix::fs::symlink(&real_dir, &link_dir).expect("symlink dir");
            assert!(stage_scrubbed_video_file_in_dir(&src, "clip.mp4", &link_dir).is_err());
        }

        set_share_staging_base_dir(None);
        assert_eq!(
            share_staging_dir(),
            std::env::temp_dir().join(SHARE_STAGING_SUBDIR)
        );
        drop(fs::remove_dir_all(&root));
    }
}
