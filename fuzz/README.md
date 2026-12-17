# filmic-fuzz

Standalone [LibAFL](https://github.com/AFLplusplus/LibAFL) + Nautilus fuzzing workspace for Filmic's untrusted-input parsers and privacy scrubbers.

| Target | Strategy | Covers |
| --- | --- | --- |
| `cube` | Nautilus CFG | `.cube` 1D/3D LUT parsing, sampling, and strength blending (`cube-lut`) |
| `xmp` | Nautilus CFG | XMP/RDF XML packets (`dng-io`, `gainmap-iso`) |
| `dng` | Havoc | DNG 1.4–1.7 (`RAW10/12/16`, Deflate, Lossless JPEG, JXL, `OpcodeList1/2/3`) (`dng-io`) |
| `meta` | Havoc | JPEG, WebP, JXL, PNG, BMP, MP4, and WebM headers + scrubber privacy/idempotence oracles (`img-meta`) |
| `codecs` | Havoc | Ultra HDR MPF JPEG, JXL `jhgm`, WebP, and ICC profiles (`img-codecs`, `gainmap-iso`) |

## Run

```bash
# Deterministic regression suite
cargo test --manifest-path fuzz/Cargo.toml -- --test-threads=2

# Extended standalone fuzzing
cargo run --release --manifest-path fuzz/Cargo.toml -- --target all --iters 10000
```
