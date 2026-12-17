# img-meta

Pure-Rust (`#![forbid(unsafe_code)]`) container/EXIF inspector and fail-closed strict-allowlist privacy metadata scrubber for native and `wasm32`.

## Features

- **Zero-decode inspection**: Reads dimensions, MIME, orientation, EXIF, timestamps, and GPS from `JPEG`, `WebP`, `JPEG XL` (including Brotli `brob`), `PNG`, `BMP`, and LE/BE `TIFF`/`DNG`.
- **Photo scrubbing**: Strips non-allowlisted metadata from `JPEG` (progressive + `MPF` gain maps), `PNG`, `WebP`, `JPEG XL`, and classic `TIFF`/`DNG` (keeping geometry/calibration while wiping GPS, XMP, IPTC, `MakerNote`, serials, and timestamps).
- **Streaming `O(1)`-RAM video scrubbing**: Scrubs `MP4`/`MOV`/`M4V`/`3GP` and `WebM`/`Matroska` in place (zeroing boxes/EBML elements to `free`/`Void`, clearing timestamps, `compressorname`, and timed metadata tracks).
- **Fail-closed & safe**: Rejects `BigTIFF`, truncated streams, and malformed offsets with `Err` instead of leaking unscrubbed bytes. See [`docs/privacy-scrubbing.md`](../../docs/privacy-scrubbing.md).

## Usage

```rust
use img_meta::{inspect_container, inspect_exif, scrub_media_metadata_for_share};

let header = inspect_container(&image_bytes);
println!("{} ({}x{})", header.mime_type, header.width, header.height);

let exif = inspect_exif(&image_bytes);
if let (Some(iso), Some(focal_mm)) = (exif.iso, exif.effective_focal_length_mm) {
    println!("ISO {iso} at {focal_mm:.1} mm");
}

let clean = scrub_media_metadata_for_share(&image_bytes)?;
# Ok::<(), img_meta::ImgMetaError>(())
```

## Test

```bash
cargo test -p img-meta -- --test-threads=2
```
