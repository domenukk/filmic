# img-codecs

SIMD image encoding/decoding, ICC color management, ISO 21496-1 gain-map muxing, and lossless metadata stamping across `JPEG`, `WebP`, `JPEG XL`, and `BMP` (native and `wasm32`).

## Features

All format modules are Cargo feature-gated (enabled by default):

- `icc`: Embedded `sRGB`/`Display P3` ICC profiles, container extraction, and `wide::f32x8` gamut transforms.
- `jpeg`: Baseline JPEG encoding (`4:4:4` at quality `>= 95`) and lossless `EXIF`/`XMP`/`ICC` stamping.
- `webp`: `libwebp` (native) / `image-webp` (`wasm32`) encoding and `VP8X` metadata stamping.
- `jxl`: 8/16-bit JPEG XL encoding/decoding (`jixel` / `jxl`), `PQ`/`HLG` transfer curves, and ISOBMFF box editing.
- `gainmap`: Ultra HDR `JPEG` (`MPF`) and `JPEG XL` (`jhgm`) embedding via `gainmap-iso`.
- **BMP** *(always enabled)*: Zero-dependency 24/32-bit `BI_RGB` and `BI_BITFIELDS` codec.

## Usage

```rust
use img_codecs::{
    DISPLAY_P3_ICC_PROFILE, PhotoDeliveryFormat, PhotoEncodeRequest, PhotoMetadataPayloads,
    Rgb8Image, encode_rgb8_photo, extract_webp_xmp_packet,
};

let pixels = [180_u8, 120, 70].repeat(16 * 12);
let image = Rgb8Image { pixels: &pixels, width: 16, height: 12 };
let xmp = b"<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"/>";
let req = PhotoEncodeRequest {
    format: PhotoDeliveryFormat::Webp,
    quality: 92,
    metadata: PhotoMetadataPayloads {
        exif_tiff: None,
        xmp_packet: Some(xmp),
        icc_profile: Some(DISPLAY_P3_ICC_PROFILE),
    },
};
let webp = encode_rgb8_photo(image, &req)?;
assert_eq!(extract_webp_xmp_packet(&webp).as_deref(), Some(xmp.as_slice()));
# Ok::<(), img_codecs::PhotoEncodeError>(())
```

## Test

```bash
cargo test -p img-codecs -- --test-threads=2
```
