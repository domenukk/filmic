# camera-metering

Pure-Rust (`#![forbid(unsafe_code)]`) real-time exposure, color, white-balance, and focus scopes with paired WGSL compute shaders and `wide::f32x8` SIMD kernels.

## Features

- **Histograms & waveform**: 256-bin Luma/RGB histograms, 64-column IRE percentile waveform, clipping ratios, and `P1..P99` dynamic range.
- **2D scopes**: `64×64` `OKab` polar vectorscope and `3×64×64` logarithmic RGB parade (GPU or SIMD).
- **Spot meter & AWB**: Zone V (`18%`) spot exposure meter (`1/3`-stop detents) plus `GrayWorld`, `WeightedGrayWorld`, and `WhitePatch` AWB with ROI/face weighting.
- **Overlays**: Grain-immune dual-scale Sobel focus peaking, IRE false color, and zebras.

## Usage

```rust
use camera_metering::{
    AwbMethod, compute_frame_metering, compute_spot_meter_exposure_ev,
};

let rgb = vec![117_u8; 32 * 24 * 3];
let ev = compute_spot_meter_exposure_ev(&rgb, 32, 24, 0.5, 0.5, 0.08);
assert!(ev.abs() < 0.01);

let report = compute_frame_metering(&rgb, 32, 24, AwbMethod::WeightedGrayWorld)?;
assert_eq!(report.luma_histogram[117], 32 * 24);
assert!((report.estimated_temperature_k - 5500.0).abs() < 10.0);
# Ok::<(), String>(())
```

## Test

```bash
cargo test -p camera-metering -- --test-threads=2
```
