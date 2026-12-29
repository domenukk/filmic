//! Fail-closed, strict-allowlist privacy metadata scrubber for sharing photos, RAW/DNG negatives,
//! and ISO-BMFF/QuickTime videos (`JPEG`, `PNG`, `WebP`, `JPEG XL`, `TIFF`/`DNG`, `MP4`/`MOV`).
//!
//! Every format uses an explicit **allowlist** of structural, pixel/audio/video bitstream, color
//! management (`ICC`/`CICP`/`colr`/`mdcv`/`clli`), HDR gain-map, and DNG sensor-calibration tags
//! or boxes — dropping or zeroing everything else (`GPS`, `EXIF`, `XMP`, `IPTC`, `COM`, `C2PA`/
//! `JUMBF`, `DNGPrivateData`, `MakerNote`, `udta`, `meta`/`keys`/`ilst`, `uuid`, serial numbers,
//! timestamps, and author/device/software strings). All operations fail closed with
//! [`ImgMetaError`] and never silently return unscrubbed input bytes.

mod isobmff;
mod isobmff_location;
mod photo;
#[cfg(not(target_arch = "wasm32"))]
mod staging;
mod tiff_dng;
mod webm;

use std::io::{Read, Seek, SeekFrom, Write};

pub use isobmff::{scrub_isobmff_bytes_for_share, scrub_isobmff_stream_in_place};
pub use isobmff_location::{scrub_isobmff_location_only, scrub_video_location_only_bytes};
pub use photo::{
    scrub_jpeg_for_share, scrub_jxl_for_share, scrub_png_for_share, scrub_webp_for_share,
};
#[cfg(not(target_arch = "wasm32"))]
pub use staging::{
    DEFAULT_STAGED_SHARE_MAX_AGE, SHARE_STAGING_SUBDIR, delete_staged_share_file,
    sanitize_staged_display_name, scrub_video_location_only_file, set_share_staging_base_dir,
    share_staging_dir, stage_scrubbed_video_file_for_share, stage_scrubbed_video_file_in_dir,
    sweep_expired_staged_share_files, sweep_expired_staged_share_files_in_dir,
};
pub use tiff_dng::{
    scrub_dng_bytes_for_share, scrub_tiff_gps_and_rewrite_xmp, scrub_tiff_gps_only,
};
pub use webm::{EBML_MAGIC, scrub_webm_bytes_for_share, scrub_webm_stream_in_place};

use crate::error::ImgMetaError;

const JPEG_SOI: [u8; 2] = [0xFF, 0xD8];
const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
const JXL_CODESTREAM_MAGIC: [u8; 2] = [0xFF, 0x0A];
const JXL_CONTAINER_MAGIC: [u8; 12] = [
    0x00, 0x00, 0x00, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
];
const TIFF_LE_MAGIC: [u8; 4] = [b'I', b'I', 0x2A, 0x00];
const TIFF_BE_MAGIC: [u8; 4] = [b'M', b'M', 0x00, 0x2A];
const BIGTIFF_LE_MAGIC: [u8; 4] = [b'I', b'I', 0x2B, 0x00];
const BIGTIFF_BE_MAGIC: [u8; 4] = [b'M', b'M', 0x00, 0x2B];
const RIFF_HEADER_LEN: usize = 12;

fn is_webp_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= RIFF_HEADER_LEN && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP"
}

fn looks_like_isobmff(bytes: &[u8]) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    matches!(
        &bytes[4..8],
        b"ftyp" | b"styp" | b"moov" | b"mdat" | b"wide" | b"free" | b"skip"
    )
}

/// Scrubs all non-allowlisted metadata from an encoded photo, DNG/TIFF negative, or MP4/MOV video.
///
/// Preserves compressed bitstreams, orientation, color management profiles (`ICC`, `colr`, `cICP`,
/// `mdcv`, `clli`), HDR gain maps, and DNG optical/calibration tags without re-encoding pixels.
///
/// # Errors
///
/// Returns [`ImgMetaError::MalformedContainer`] when the container is empty, truncated, or
/// structurally invalid, or [`ImgMetaError::UnsupportedFeature`] when the format does not support
/// verified lossless metadata scrubbing (such as `BigTIFF` or proprietary non-TIFF RAW formats).
pub fn scrub_media_metadata_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    if bytes.is_empty() {
        return Err(ImgMetaError::MalformedContainer(
            "cannot scrub empty media buffer".to_owned(),
        ));
    }
    if bytes.starts_with(&JPEG_SOI) {
        return scrub_jpeg_for_share(bytes);
    }
    if bytes.starts_with(&PNG_SIGNATURE) {
        return scrub_png_for_share(bytes);
    }
    if is_webp_bytes(bytes) {
        return scrub_webp_for_share(bytes);
    }
    if bytes.starts_with(&JXL_CONTAINER_MAGIC) || bytes.starts_with(&JXL_CODESTREAM_MAGIC) {
        return scrub_jxl_for_share(bytes);
    }
    if bytes.starts_with(&TIFF_LE_MAGIC) || bytes.starts_with(&TIFF_BE_MAGIC) {
        return scrub_dng_bytes_for_share(bytes);
    }
    if bytes.starts_with(&BIGTIFF_LE_MAGIC) || bytes.starts_with(&BIGTIFF_BE_MAGIC) {
        return Err(ImgMetaError::UnsupportedFeature(
            "BigTIFF metadata scrubbing is not supported".to_owned(),
        ));
    }
    if bytes.starts_with(&EBML_MAGIC) {
        return scrub_webm_bytes_for_share(bytes);
    }
    if looks_like_isobmff(bytes) {
        return scrub_isobmff_bytes_for_share(bytes);
    }
    Err(ImgMetaError::UnsupportedFeature(
        "unrecognized or proprietary media container; refusing unscrubbed share".to_owned(),
    ))
}

/// Scrubs any supported video container stream (`MP4`/`MOV`/`M4V`/`3GP` ISO-BMFF or `WebM`/`MKV`
/// EBML) in place using `O(1)` heap memory and preserving exact media byte offsets.
///
/// # Errors
///
/// Returns [`ImgMetaError`] if the stream header is unrecognized, truncated, or structurally
/// malformed, or if an I/O failure occurs.
pub fn scrub_video_stream_in_place<S: Read + Write + Seek>(
    stream: &mut S,
) -> Result<(), ImgMetaError> {
    let total_len = stream
        .seek(SeekFrom::End(0))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    if total_len < 8 {
        return Err(ImgMetaError::MalformedContainer(
            "video stream shorter than 8-byte container header".to_owned(),
        ));
    }
    let mut probe = [0_u8; 8];
    read_exact_at(stream, 0, &mut probe)?;
    if probe.starts_with(&EBML_MAGIC) {
        return scrub_webm_stream_in_place(stream);
    }
    if looks_like_isobmff(&probe) {
        return scrub_isobmff_stream_in_place(stream);
    }
    Err(ImgMetaError::UnsupportedFeature(
        "unsupported video container; only ISO-BMFF (MP4/MOV) and WebM/Matroska are scrubbable"
            .to_owned(),
    ))
}

/// In-memory counterpart to [`scrub_video_stream_in_place`] across `MP4`/`MOV`/`M4V`/`3GP` and
/// `WebM`/`Matroska` buffers.
///
/// # Errors
///
/// Returns [`ImgMetaError`] if `bytes` is malformed, truncated, or an unsupported video container.
pub fn scrub_video_bytes_for_share(bytes: &[u8]) -> Result<Vec<u8>, ImgMetaError> {
    if bytes.starts_with(&EBML_MAGIC) {
        return scrub_webm_bytes_for_share(bytes);
    }
    if looks_like_isobmff(bytes) {
        return scrub_isobmff_bytes_for_share(bytes);
    }
    Err(ImgMetaError::UnsupportedFeature(
        "unsupported video container; only ISO-BMFF (MP4/MOV) and WebM/Matroska are scrubbable"
            .to_owned(),
    ))
}

/// Shared helper to write exact zero bytes to any `Write` target in bounded 64 KiB chunks.
pub(super) fn write_zeroes_chunked<W: Write>(
    writer: &mut W,
    mut count: u64,
) -> Result<(), ImgMetaError> {
    const ZERO_CHUNK_BYTES: usize = 64 * 1024;
    static ZERO_BUF: [u8; ZERO_CHUNK_BYTES] = [0_u8; ZERO_CHUNK_BYTES];
    while count > 0 {
        let step_u64 = count.min(ZERO_CHUNK_BYTES as u64);
        let step = usize::try_from(step_u64).unwrap_or(ZERO_CHUNK_BYTES);
        writer
            .write_all(&ZERO_BUF[..step])
            .map_err(|e| ImgMetaError::Io(e.to_string()))?;
        count -= step as u64;
    }
    Ok(())
}

/// Seeks to `offset` and reads exactly `buf.len()` bytes.
pub(super) fn read_exact_at<S: Read + Seek>(
    stream: &mut S,
    offset: u64,
    buf: &mut [u8],
) -> Result<(), ImgMetaError> {
    stream
        .seek(SeekFrom::Start(offset))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    stream
        .read_exact(buf)
        .map_err(|e| ImgMetaError::MalformedContainer(format!("truncated read at {offset}: {e}")))
}

/// Seeks to `offset` and writes all of `buf`.
pub(super) fn write_all_at<S: Write + Seek>(
    stream: &mut S,
    offset: u64,
    buf: &[u8],
) -> Result<(), ImgMetaError> {
    stream
        .seek(SeekFrom::Start(offset))
        .map_err(|e| ImgMetaError::Io(e.to_string()))?;
    stream
        .write_all(buf)
        .map_err(|e| ImgMetaError::Io(e.to_string()))
}
