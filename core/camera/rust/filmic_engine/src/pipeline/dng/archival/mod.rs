//! Off-shutter lossless archival DNG recompression (`S41.1` item 2) delegated to [`dng_io`].

use std::{
    borrow::Cow,
    fs::{self, File, OpenOptions},
    io::BufWriter,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use serde::{Deserialize, Serialize};

use crate::capture::{
    error::{CaptureError, CaptureErrorKind},
    exif_xmp::CaptureTimestamp,
    gps::GpsCoordinates,
};

const ATOMIC_STREAM_FALLBACK_FILENAME: &str = "merged.dng";
const ATOMIC_STREAM_TEMP_SUFFIX: &str = ".tmp";
static ATOMIC_STREAM_TMP_SEQ: AtomicU64 = AtomicU64::new(0);

fn sibling_temp_path(target: &Path) -> PathBuf {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new(Component::CurDir.as_os_str()));
    let name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(ATOMIC_STREAM_FALLBACK_FILENAME);
    let seq = ATOMIC_STREAM_TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(
        ".{name}.{}.{seq}{ATOMIC_STREAM_TEMP_SUFFIX}",
        std::process::id()
    ))
}

/// Atomically writes `path` by streaming into a unique sibling `.tmp` file,
/// flushing and syncing the [`BufWriter`] to disk, and renaming into place.
/// Any failure removes the partial temporary file (logging cleanup failures at `debug!`).
///
/// # Errors
///
/// Returns [`CaptureError`] if creating, writing, flushing, syncing, or renaming fails.
pub(crate) fn write_file_atomically_with<F>(path: &Path, write_fn: F) -> Result<(), CaptureError>
where
    F: FnOnce(&mut BufWriter<File>) -> Result<(), CaptureError>,
{
    let tmp_path = sibling_temp_path(path);
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)
        .map_err(|err| {
            CaptureError::new(
                CaptureErrorKind::Io,
                format!("creating '{}' failed: {err}", tmp_path.display()),
            )
        })?;
    let mut writer = BufWriter::new(file);
    let result = write_fn(&mut writer).and_then(|()| {
        {
            let inner = writer.into_inner().map_err(|err| {
                CaptureError::new(
                    CaptureErrorKind::Io,
                    format!("flushing '{}' failed: {err}", tmp_path.display()),
                )
            })?;
            inner.sync_all().map_err(|err| {
                CaptureError::new(
                    CaptureErrorKind::Io,
                    format!("syncing '{}' failed: {err}", tmp_path.display()),
                )
            })?;
        }
        fs::rename(&tmp_path, path).map_err(|err| {
            CaptureError::new(
                CaptureErrorKind::Io,
                format!(
                    "renaming '{}' -> '{}' failed: {err}",
                    tmp_path.display(),
                    path.display()
                ),
            )
        })
    });
    if let Err(err) = result {
        if let Err(cleanup_err) = fs::remove_file(&tmp_path) {
            log::debug!(
                "Failed removing partial temp file '{}': {cleanup_err}",
                tmp_path.display()
            );
        }
        return Err(err);
    }
    Ok(())
}

/// What the archival recompressor did with a DNG.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ArchivalDngOutcome {
    /// The uncompressed CFA mosaic was re-encoded with Deflate + horizontal prediction.
    Compressed,
    /// The mosaic already uses lossless JPEG (`7`) or Deflate (`8`); nothing was rewritten.
    AlreadyCompressed,
    /// The file has no uncompressed Bayer CFA primary image this encoder can handle.
    NotApplicable,
}

impl From<dng_io::ArchivalDngOutcome> for ArchivalDngOutcome {
    fn from(outcome: dng_io::ArchivalDngOutcome) -> Self {
        match outcome {
            dng_io::ArchivalDngOutcome::Compressed => Self::Compressed,
            dng_io::ArchivalDngOutcome::AlreadyCompressed => Self::AlreadyCompressed,
            dng_io::ArchivalDngOutcome::NotApplicable => Self::NotApplicable,
        }
    }
}

/// Result of [`compress_dng_archival_lossless_bytes`] / [`finalize_archival_dng_bytes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArchivalDngBytes<'a> {
    /// Archived bytes (borrowed input when nothing was rewritten).
    pub bytes: Cow<'a, [u8]>,
    /// What happened to the CFA strips.
    pub outcome: ArchivalDngOutcome,
    /// Whether the capture timestamp tags were (re)written.
    pub capture_time_stamped: bool,
}

impl<'a> From<dng_io::ArchivalDngBytes<'a>> for ArchivalDngBytes<'a> {
    fn from(res: dng_io::ArchivalDngBytes<'a>) -> Self {
        Self {
            bytes: res.bytes,
            outcome: res.outcome.into(),
            capture_time_stamped: res.capture_time_stamped,
        }
    }
}

/// Size report of [`compress_dng_archival_lossless_file`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ArchivalDngReport {
    /// What happened.
    pub outcome: ArchivalDngOutcome,
    /// File size before archival.
    pub original_bytes: u64,
    /// File size after archival (equal to `original_bytes` unless [`ArchivalDngOutcome::Compressed`]).
    pub archived_bytes: u64,
}

impl From<dng_io::ArchivalDngReport> for ArchivalDngReport {
    fn from(r: dng_io::ArchivalDngReport) -> Self {
        Self {
            outcome: r.outcome.into(),
            original_bytes: r.original_bytes,
            archived_bytes: r.archived_bytes,
        }
    }
}

/// Losslessly recompresses an uncompressed primary CFA DNG (`Compression = 8`, `Predictor = 2`).
///
/// # Errors
///
/// See [`finalize_archival_dng_bytes`].
pub fn compress_dng_archival_lossless_bytes(
    bytes: &[u8],
) -> Result<ArchivalDngBytes<'_>, CaptureError> {
    dng_io::compress_dng_archival_lossless_bytes(bytes)
        .map(ArchivalDngBytes::from)
        .map_err(CaptureError::from)
}

/// Losslessly recompresses a staged primary CFA DNG and stamps `capture_time` if different.
///
/// # Errors
///
/// Returns [`CaptureError`] on malformed TIFF structures, truncated strips, or Deflate failures.
pub fn finalize_archival_dng_bytes(
    bytes: &[u8],
    capture_time: Option<CaptureTimestamp>,
) -> Result<ArchivalDngBytes<'_>, CaptureError> {
    finalize_archival_dng_bytes_with_gps(bytes, capture_time, None)
}

/// Losslessly recompresses a staged primary CFA DNG and stamps `capture_time` and/or `gps`
/// (`GPSInfoIFD` `0x8825`) in one IFD-tree pass.
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid GPS coordinates, malformed TIFF structures, truncated
/// strips, or Deflate failures.
pub fn finalize_archival_dng_bytes_with_gps(
    bytes: &[u8],
    capture_time: Option<CaptureTimestamp>,
    gps: Option<GpsCoordinates>,
) -> Result<ArchivalDngBytes<'_>, CaptureError> {
    dng_io::finalize_archival_dng_bytes_with_gps(
        bytes,
        capture_time.map(Into::into),
        gps.map(super::dng_gps_from_coords),
    )
    .map(ArchivalDngBytes::from)
    .map_err(CaptureError::from)
}

/// Losslessly writes, replaces, or removes the IFD0 `GPSInfoIFD` (`0x8825`) subtree and
/// optionally stamps `DateTime*` / `OffsetTime*` / `SubSecTimeOriginal` on a DNG without
/// re-encoding Bayer strips (`gps = None` strips `0x8825`; `capture_time = None` preserves
/// existing timestamp tags).
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid GPS coordinates, unrelocatable `MakerNotes`, or malformed
/// TIFF structures.
pub fn stamp_dng_gps_and_timestamp_bytes(
    bytes: &[u8],
    gps: Option<GpsCoordinates>,
    capture_time: Option<CaptureTimestamp>,
) -> Result<Cow<'_, [u8]>, CaptureError> {
    dng_io::stamp_dng_gps_and_timestamp_bytes(
        bytes,
        gps.map(super::dng_gps_from_coords),
        capture_time.map(Into::into),
    )
    .map_err(CaptureError::from)
}

/// Losslessly writes, replaces, or removes the IFD0 `GPSInfoIFD` (`0x8825`) subtree on a DNG
/// without re-encoding Bayer strips (`None` strips `0x8825`, `Some` writes or replaces it).
///
/// # Errors
///
/// Returns [`CaptureError`] on invalid GPS coordinates, unrelocatable `MakerNotes`, or malformed
/// TIFF structures.
pub fn stamp_dng_gps_bytes(
    bytes: &[u8],
    gps: Option<GpsCoordinates>,
) -> Result<Cow<'_, [u8]>, CaptureError> {
    stamp_dng_gps_and_timestamp_bytes(bytes, gps, None)
}

/// Atomically replaces `path` with `bytes` via a sibling temp file, `fsync`, and `rename`.
///
/// # Errors
///
/// Returns [`crate::capture::error::CaptureErrorKind::Io`] if writing, syncing, or renaming fails.
pub fn write_file_atomically(path: &Path, bytes: &[u8]) -> Result<(), CaptureError> {
    dng_io::write_file_atomically(path, bytes).map_err(CaptureError::from)
}

/// Recompresses the DNG file at `path` in place via atomic replacement.
///
/// # Errors
///
/// Returns [`CaptureError`] on I/O errors or corrupt DNG data.
pub fn compress_dng_archival_lossless_file(path: &Path) -> Result<ArchivalDngReport, CaptureError> {
    dng_io::compress_dng_archival_lossless_file(path)
        .map(ArchivalDngReport::from)
        .map_err(CaptureError::from)
}

#[cfg(test)]
mod tests;
