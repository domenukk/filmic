# Privacy Metadata Scrubbing (`img-meta`)

When **Strip Metadata on Share** is enabled in the app (or `--strip-metadata` is passed to the `filmic` CLI across `develop`, `batch`, and `video develop`), Filmic runs a single pure-Rust (`#![forbid(unsafe_code)]`), **strict-allowlist**, **fail-closed** scrubber in [`crates/img-meta/src/scrub/`](../crates/img-meta/src/scrub/mod.rs).

## Core Guarantees

1. **Allowlist, not denylist**: Only structural, bitstream, color-management, HDR gain-map, and radiometric calibration segments/tags/boxes required for faithful decoding and rendering are retained. Unrecognized vendor or application metadata is dropped or zero-filled by default.
2. **Fail-closed (`Result<_, ImgMetaError>`)**: Empty, truncated, corrupt, `BigTIFF`, or unrecognized/proprietary RAW containers return an error and abort the share. Unscrubbed input bytes are never returned as a fallback, and any partial temporary staged file is deleted immediately.
3. **Zero pixel re-encoding**: Compressed image and video bitstreams stay bit-identical, preserving exact `mdat` chunk offsets (`MP4`/`MOV`) and `Cluster`/`SeekHead`/`Cues` byte offsets (`WebM`/`Matroska`) in `O(1)` heap memory.

## Per-Format Policy

| Format | Kept (Allowlist) | Removed / Zeroed |
| --- | --- | --- |
| **JPEG** (`photo.rs`) | Frame/Huffman/quantization/restart markers (`0xC0..=0xDF`) across all progressive scans, `APP0 JFIF\0` header (`14` bytes), `APP2 ICC_PROFILE\0`, recursively scrubbed `APP2 MPF\0` secondary gain-map JPEG (with recomputed offsets), `APP14 Adobe`. | `APP1` (EXIF, GPS, XMP, ExtendedXMP), `APP3`–`APP13` (IPTC, Photoshop, C2PA/JUMBF, Ducky, vendor), `APP15`, `COM` (including inter-scan comments in progressive JPEGs), `JFXX`, embedded uncompressed `JFIF` RGB thumbnails, and trailing non-MPF payloads (e.g., MotionPhoto clips). Malformed `MPF` directories fail closed. |
| **PNG** (`photo.rs`) | `IHDR`, `PLTE`, `IDAT`, `IEND`, `tRNS`, `cHRM`, `gAMA`, `iCCP`, `sBIT`, `sRGB`, `cICP`, `mDCV`, `cLLI`, `pHYs`, `acTL`, `fcTL`, `fdAT`. | `eXIf`, `tEXt`, `iTXt`, `zTXt`, `tIME`, `caBX` (C2PA), and all unknown ancillary chunks. |
| **WebP** (`photo.rs`) | `VP8 `, `VP8L`, `VP8X` (with EXIF `0x08` and XMP `0x04` flags cleared), `ICCP`, `ALPH`, `ANIM`, `ANMF`. | `EXIF`, `XMP `, `C2PA`, and all unknown RIFF chunks. |
| **JPEG XL** (`photo.rs`) | Bare codestream (`0xFF 0x0A`) or ISOBMFF boxes `JXL `, `ftyp`, `jxll`, `jxlc`, `jxlp`, `colr`, `jhgm`, `hrgm`, `jxli`. | `Exif`, `xml `, `jumb` (C2PA/JUMBF), `brob` compressed metadata wrappers, `uuid`, and unknown boxes. |
| **Classic TIFF / Adobe DNG 1.4–1.7** (`tiff_dng.rs`) | Little- and Big-Endian geometry, strip/tile offsets, orientation, CFA, ICC (`0x8773`), DNG color/profile/opcode calibration tags, numeric ISO/sensitivity inside `ExifIFD`, and recursively scrubbed embedded JPEG previews (`0x0201`/`0x0202`). | `GPSInfo` (`0x8825`) + full sub-IFD, `InteroperabilityIFD` (`0xA005`) + full sub-IFD, `XMP` (`0x02BC`), `IPTC`, `Photoshop`, `DNGPrivateData` (`0xC634`), `MakerNote`, `Make`/`Model`/`UniqueCameraModel`, `LensMake`/`LensModel`, serial numbers, timestamps, owner/author/software, and unknown vendor tags. Out-of-line payloads are zeroed while protecting pixel/strip/tile/IFD spans. Malformed offsets fail closed. |
| **ISO-BMFF / QuickTime** (`MP4`, `MOV`, `M4V`, `3GP`, `isobmff.rs`) | Structural containers (`moov`, `moof`, `trak` for `vide`/`soun`/`auxv`, `mdia`, `minf`, `edts`, `dinf`, `mvex`, `traf`, `mfra`), timing/sample tables, `stsd` codec config and HDR/color boxes (`colr`, `mdcv`, `clli`, `pasp`, `clap`), and media `mdat` payloads. | `udta`, `meta` (`keys`/`ilst`/`xml `/`iinf`), `uuid`, `XMP_`, `ID32`, `loci`, `cprt`, `prft`, and unknown boxes rewritten in place to zero-filled `free`; pre-existing `free`/`skip`/`wide` slack space zeroed; v0/v1 `creation_time`/`modification_time` in `mvhd`/`tkhd`/`mdhd` zeroed; `hdlr` manufacturer and trailing handler name strings zeroed; `stbl/stsd` `VisualSampleEntry.compressorname` (`32` bytes, e.g., `Lavc libx264`) zeroed; timed metadata/telemetry tracks (`gpmd`, `meta`, `tmcd`, `text`, `rtmd`, `camm`, etc.) converted to `free` with their non-overlapping `mdat` sample payloads zeroed. |
| **WebM / Matroska** (`webm.rs`) | Fixed-size and unknown-size streaming `Segment`, `SeekHead`, `Cluster`, `Cues`, `Info` (`TimestampScale`, `Duration`), and structural/codec/color `TrackEntry` fields. | `Tags`, `Attachments`, `Chapters`, `DateUTC`, `Title`, `SegmentUID`, `*Filename`, track `Name`, stale `CRC-32`, and unknown elements overwritten in place with exact-length zero-filled EBML `Void` (`0xEC`); pre-existing `Void` slack zeroed; mandatory RFC 9559 `MuxingApp` and `WritingApp` emptied in place to `""` + trailing `Void`; `TrackUID` neutralized to deterministic track ordinals. |

*Note on JPEG orientation*: Filmic bakes orientation into pixels on developed captures before export. External JPEGs that rely on EXIF `Orientation` (`0x0112`) should have orientation baked into pixels before calling `scrub_jpeg_for_share`, because `APP1` is stripped unconditionally.

## Temporary Share Staging (`staging.rs`)

On native platforms, large video files are never buffered in RAM:

1. `stage_scrubbed_video_file_for_share` copies the source clip into `<temp>/filmic_share_staging/`, sanitizing the leaf display name (stripping `/`, `\`, `..`, control chars, and leading dots while preserving the file extension when stems exceed `120` bytes).
2. `scrub_video_stream_in_place` scrubs the copy in `O(1)` memory and calls `sync_data()`. Any error removes the partial staged file before returning `Err`.
3. `delete_staged_share_file` enforces canonical parent-directory confinement inside `filmic_share_staging`.
4. `sweep_expired_staged_share_files` deletes regular files older than `5 minutes` (never removing active in-flight shares).
