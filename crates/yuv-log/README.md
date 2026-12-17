# yuv-log

Pure-Rust (`#![forbid(unsafe_code)]`) SIMD YUV/BGRA/P010 conversion and 10-bit cinema log transfer curves.

## Features

- **Cinema log curves**: `ACEScct`, `HLG10`, `Apple Log`, `S-Log3`, `F-Log2`, `V-Log`, and `ARRI LogC3`, plus ISO BMFF `colr` (`nclx`) box and preview-LUT generation.
- **Oriented YUV & BGRA decode**: Fixed-point `wide::i32x8` SIMD decoding of `I420`/`NV12`/`NV21`/`BGRA8888` with `0°/90°/180°/270°` rotation, mirroring, and zoom crop.
- **10-bit `P010` codec**: `RGB8` ↔ `I420`/`NV12`/`NV21`/`P010` and `P010` → unbounded `Linear Rec.2020` (`wide::f32x8`).

## Usage

```rust
use yuv_log::{
    LogTransferKind, build_mp4_colr_box_10bit, decode_log_frame_10bit_into_linear_rec2020,
    encode_linear_rec2020_to_log_10bit, encode_rgb8_to_nv12, yuv420_to_rgb_cpu_into, YuvPlane,
    YuvToRgbParams,
};

let colr = build_mp4_colr_box_10bit(LogTransferKind::Hlg10Bt2020, 10)?;
assert_eq!(&colr[4..12], b"colrnclx");
let scene = vec![[0.18_f32, 0.18, 0.18], [2.4, 2.2, 2.0]];
let codes = encode_linear_rec2020_to_log_10bit(&scene, LogTransferKind::Hlg10Bt2020);
let mut decoded = Vec::new();
decode_log_frame_10bit_into_linear_rec2020(&codes, 2, 1, LogTransferKind::Hlg10Bt2020, &mut decoded)?;
assert!(decoded[1][0] > 2.3);

let rgb = [180_u8, 120, 70].repeat(4 * 4);
let (y, uv) = encode_rgb8_to_nv12(&rgb, 4, 4)?;
let mut out = vec![0_u8; 4 * 4 * 3];
let ok = yuv420_to_rgb_cpu_into(
    YuvPlane { data: &y, row_stride: 4, pixel_stride: 1 },
    YuvPlane { data: &uv, row_stride: 4, pixel_stride: 2 },
    YuvPlane { data: &uv[1..], row_stride: 4, pixel_stride: 2 },
    &YuvToRgbParams::identity(4, 4),
    &mut out,
);
assert!(ok);
# Ok::<(), String>(())
```

## Test

```bash
cargo test -p yuv-log -- --test-threads=2
```
