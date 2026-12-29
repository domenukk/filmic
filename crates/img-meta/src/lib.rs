//! Zero-pixel-decode image container sniffer, header pixel-dimension reader, EXIF/TIFF/GPS/civil
//! timestamp parser, and lightweight JPEG/MP4 container utilities.
//!
//! Supports JPEG (`APP1`), WebP (`RIFF`/`VP8`/`VP8L`/`VP8X`/`EXIF`), JPEG XL (`.jxl` codestream and
//! ISOBMFF `Exif`/`brob`), PNG (`IHDR`/`eXIf`), BMP (`BITMAPINFOHEADER`), and Little/Big-Endian
//! TIFF/DNG (`IFD0`, `SubIFDs`, `ExifIFD`, `GPSInfoIFD`).
//!
//! # Example
//!
//! ```rust
//! use img_meta::{ContainerKind, inspect_container, inspect_exif};
//!
//! // Minimal 2x1 24-bit BMP header + 1 padded row
//! let mut bmp = vec![0u8; 58];
//! bmp[0..2].copy_from_slice(b"BM");
//! bmp[2..6].copy_from_slice(&58u32.to_le_bytes());
//! bmp[10..14].copy_from_slice(&54u32.to_le_bytes());
//! bmp[14..18].copy_from_slice(&40u32.to_le_bytes());
//! bmp[18..22].copy_from_slice(&2i32.to_le_bytes());
//! bmp[22..26].copy_from_slice(&1i32.to_le_bytes());
//! bmp[26..28].copy_from_slice(&1u16.to_le_bytes());
//! bmp[28..30].copy_from_slice(&24u16.to_le_bytes());
//!
//! let info = inspect_container(&bmp);
//! assert_eq!(info.kind, ContainerKind::Bmp);
//! assert_eq!((info.width, info.height), (2, 1));
//! assert!(inspect_exif(&bmp).iso.is_none());
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod containers;
mod error;
mod exif;
mod header;
mod mp4_muxer;
mod scrub;
mod tiff_capture_exif;
mod tiff_tags;
mod timestamp;

pub use containers::{
    MinimalMp4Spec, Mp4BoxSummary, build_minimal_mp4, extract_jpeg_comments, find_jpeg_primary_end,
    inject_jpeg_comment, inspect_mp4_boxes, recompute_jpeg_mpf_offsets_in_place,
    try_find_jpeg_primary_end, try_inject_jpeg_comment,
};
pub use error::ImgMetaError;
pub use exif::{
    ExifGps, ParsedExif, extract_container_exif_tiff, inspect_exif,
    try_extract_container_exif_tiff, try_parse_tiff_exif,
};
pub use header::{ContainerHeader, ContainerKind, inspect_container, try_inspect_container};
pub use mp4_muxer::{
    DEFAULT_OPUS_PRE_SKIP_SAMPLES, Mp4AudioCodec, Mp4AudioTrackConfig, Mp4Muxer,
    Mp4OpusTrackConfig, Mp4VideoTrackConfig, OPUS_MP4_TIMESCALE_HZ,
    build_aac_lc_audio_specific_config, build_opus_specific_box_payload,
};
#[cfg(not(target_arch = "wasm32"))]
pub use scrub::{
    DEFAULT_STAGED_SHARE_MAX_AGE, SHARE_STAGING_SUBDIR, delete_staged_share_file,
    sanitize_staged_display_name, scrub_video_location_only_file, set_share_staging_base_dir,
    share_staging_dir, stage_scrubbed_video_file_for_share, stage_scrubbed_video_file_in_dir,
    sweep_expired_staged_share_files, sweep_expired_staged_share_files_in_dir,
};
pub use scrub::{
    EBML_MAGIC, scrub_dng_bytes_for_share, scrub_isobmff_bytes_for_share,
    scrub_isobmff_location_only, scrub_isobmff_stream_in_place, scrub_jpeg_for_share,
    scrub_jxl_for_share, scrub_media_metadata_for_share, scrub_png_for_share,
    scrub_tiff_gps_and_rewrite_xmp, scrub_tiff_gps_only, scrub_video_bytes_for_share,
    scrub_video_location_only_bytes, scrub_video_stream_in_place, scrub_webm_bytes_for_share,
    scrub_webm_stream_in_place, scrub_webp_for_share,
};
pub use tiff_capture_exif::{
    TiffCaptureExifFields, extract_tiff_ifd0_tag_bytes, parse_tiff_capture_exif_fields,
};
pub use tiff_tags::{
    MAX_TIFF_IFD_ENTRIES, MAX_TIFF_IFDS, TiffEndian, TiffIfdScope, TiffParsedTag, TiffTagValue,
    parse_tiff_ifd_tags,
};
pub use timestamp::ExifTimestamp;
