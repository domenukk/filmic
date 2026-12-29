# dng-io

Pure-Rust (`#![forbid(unsafe_code)]`) reader, writer, archival recompressor, and color calibration library for Adobe DNG 1.4–1.7 RAW negatives (native and `wasm32`).

## Features

- **CFA & packing**: `RGGB`/`BGGR`/`GRBG`/`GBRG` alignment, 8-state TIFF orientation, and arbitrary-stride MIPI `RAW10`/`RAW12`/`RAW16` packing.
- **Read, write & recompress**: Uncompressed (`Compression = 1`) and lossless Deflate (`Compression = 8`, `Predictor = 2`) Bayer DNGs, `6×6` X-Trans and DNG 1.7 JXL `LinearRaw`, plus in-memory Deflate normalization (`default-features = false` drops optional `jxl`, `lossy-jpeg`, and `rayon`).
- **In-place XMP**: Updates `TAG_XMP` (`0x02BC`) at word-aligned EOF without rewriting pixel strips or growing on repeated edits.
- **Opcodes & color**: `OpcodeList1/2/3` SIMD evaluation, dual-illuminant CIE `CAT16` calibration, narrowband LED spectral-locus RBF guard, `ProfileGainTableMap`/`ProfileHueSatMap`, and Poisson-Gaussian `NoiseProfile`.

## Usage

```rust
use dng_io::{
    BayerCfa, DngCompressionMode, DngOrientation, DngSize, SensorBlackLevels, SensorDngMetadata,
    decode_dng_mosaic, embed_or_update_dng_xmp_in_place, extract_dng_xmp_slice, write_mosaic_dng,
};

let size = DngSize { width: 16, height: 12 };
let samples: Vec<u16> = (0..(size.width * size.height))
    .map(|i| 64 + ((i * 13) % 900) as u16)
    .collect();
let raw_le: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();

let meta = SensorDngMetadata {
    make: "Example",
    model: "RefCam",
    unique_camera_model: "Example RefCam",
    cfa: BayerCfa::Rggb,
    orientation: DngOrientation::TopLeft,
    black_levels: SensorBlackLevels::CfaQuad([64.0; 4]),
    camera_white_level: Some(1023),
    compression: DngCompressionMode::ArchivalLossless,
    ..SensorDngMetadata::default()
};

let mut dng = Vec::new();
write_mosaic_dng(&mut dng, &raw_le, size, &meta).unwrap();

let xmp = br#"<x:xmpmeta xmlns:x="adobe:ns:meta/"/>"#;
embed_or_update_dng_xmp_in_place(&mut dng, xmp).unwrap();
assert_eq!(extract_dng_xmp_slice(&dng), Some(xmp.as_slice()));

let decoded = decode_dng_mosaic(&dng).unwrap();
assert_eq!(decoded.samples, samples);
assert_eq!(decoded.cfa, BayerCfa::Rggb);
```

## Test

```bash
cargo test -p dng-io -- --test-threads=2
```
