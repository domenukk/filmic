# lens-optics

Pure-Rust (`#![forbid(unsafe_code)]`) SIMD optical finishing kernels and distortion crop solving matched to WGSL compute shaders.

## Features

- **Moiré & axial `LoCA`**: `3×3` luminance-preserving moiré suppression and edge-gated `12`-tap purple/green defringing (`wide::f32x8`).
- **Diffusion & dehaze**: Flux-conserving 2-scale glass diffusion and `O(N)` dark-channel guided-filter dehaze / atmospheric fog (`0-ULP` identity at `0.0`).
- **Graduated ND & color**: Rotated Beer–Lambert graduated filter with per-channel spectral tint (`wide::f32x8`).
- **Distortion crop**: Closed-form inscribed Brown-Conrady scale keeping warped UVs strictly inside `[0, 1]²`.

## Usage

```rust
use lens_optics::{
    GraduatedNdConfig, GuidedDehazeConfig, apply_axial_defringe_12tap_simd,
    apply_graduated_nd_pixel, apply_guided_dehaze_plane_simd,
    compute_brown_conrady_inscribed_scale,
};

let scale = compute_brown_conrady_inscribed_scale(4.0 / 3.0, -0.18, 0.04);
assert!(scale > 0.0 && scale <= 1.0);

let uniform_patch = [0.55_f32, 0.22, 0.52];
let out = apply_axial_defringe_12tap_simd(uniform_patch, &[uniform_patch; 12], 1.0);
assert_eq!(out, uniform_patch);

let nd = GraduatedNdConfig::neutral(2.0, 0.5, 0.0, 0.2);
let attenuated_sky = apply_graduated_nd_pixel([0.8, 0.8, 0.8], 0.5, 0.05, &nd);
assert!((attenuated_sky[0] - 0.2).abs() < 1.0e-5);

let mut frame = vec![[0.45_f32, 0.48, 0.52]; 16 * 16];
let report = apply_guided_dehaze_plane_simd(
    &mut frame,
    16,
    16,
    &GuidedDehazeConfig::with_strength(0.0),
)
.unwrap();
assert_eq!(report.mean_refined_transmission, 1.0);
```

## Test

```bash
cargo test -p lens-optics -- --test-threads=2
```
