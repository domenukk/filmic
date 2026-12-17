# cube-lut

Pure-Rust (`#![forbid(unsafe_code)]`) Adobe/Iridas `.cube` 1D/3D LUT parser, writer, resampler, and SIMD evaluator (`2³..=128³`).

## Features

- **Interpolation**: Fast 4-tap tetrahedral (previews) and separable 3D Fritsch-Carlson monotone `PCHIP` (overshoot-free grading).
- **Color spaces**: Evaluates in `sRGB`, `Linear Rec.2020`, `ACEScct` (`AP1`), and `Apple Log` (`BT.2020`), plus `ACEScc` helpers.
- **Blending & resampling**: Custom `DOMAIN_MIN`/`DOMAIN_MAX`, `wide::f64x4` strength blending, identity detection, and GPU-ready `RGBA32F` resampling.

## Usage

```rust
use cube_lut::{
    CubeLut3D, LutColorSpace, LutInterpolationMode, apply_lut_pchip_plane_in_place_simd,
    format_cube_lut,
};

let mut nodes = Vec::with_capacity(5 * 5 * 5);
for b in 0..5 {
    for g in 0..5 {
        for r in 0..5 {
            nodes.push([r as f32 / 4.0, g as f32 / 4.0, b as f32 / 4.0]);
        }
    }
}
let text = format_cube_lut(&nodes, 5, "Identity", LutColorSpace::PostDisplay, 6)?;
let lut = CubeLut3D::parse(&text)?;
assert!(lut.is_identity());

let out = lut.sample_with_mode([0.25, 0.5, 0.75], LutInterpolationMode::MonotonePchip);
assert!((out[1] - 0.5).abs() < 1.0e-5);

let mut plane = vec![[0.2, 0.4, 0.8]; 16];
apply_lut_pchip_plane_in_place_simd(&mut plane, &lut.rgba_floats, lut.dimension);
# Ok::<(), cube_lut::CubeLutError>(())
```

## Test

```bash
cargo test -p cube-lut -- --test-threads=2
```
