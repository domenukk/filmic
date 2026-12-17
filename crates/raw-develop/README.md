# raw-develop

Pure-Rust (`#![forbid(unsafe_code)]`) Bayer, Quad-Bayer, and `6×6` X-Trans RAW development with paired `gpu-compute` WGSL shaders and `wide::f32x8` SIMD + Rayon CPU kernels.

## Features

- **Linearization & highlights**: Per-phase black/white levels, `OpcodeList2` shading, hot-pixel filtering, Opposed Highlight Reconstruction, and an `L0..L8` push-pull chrominance pyramid for wide clipped regions.
- **Remosaic & auto CA**: Quad-Bayer (`4×4`) remosaicing and radial cubic lateral CA correction on same-color Red/Blue subgrids.
- **Demosaicing**: `RCD`, high-ISO Dual Wiener `LMMSE`, `5×5 MHC`, and directional `6×6` Fujifilm X-Trans.
- **Denoise & sharpen**: Generalized Anscombe VST `Y0U0V0` à-trous wavelet denoising and noise-gated Richardson-Lucy deconvolution.
- **Burst & HDR**: RANSAC homography + subpixel optical-flow alignment with ghost-rejected Poisson-Gaussian Wiener fusion.

## Usage

```rust
use dng_io::BayerCfa;
use raw_develop::{
    BayerPrepareHlreconConfig, DemosaicRcdConfig, cpu_prepare_and_hlrecon_bayer,
    cpu_rcd_demosaic_bayer_f32,
};

let (width, height) = (16_usize, 12_usize);
let raw_u16: Vec<u16> = (0..(width * height))
    .map(|i| 64 + ((i % width) * 32) as u16)
    .collect();

let prep_cfg = BayerPrepareHlreconConfig {
    width,
    height,
    cfa: BayerCfa::Rggb,
    phase_black_levels: [64.0; 4],
    phase_white_levels: [1023.0; 4],
    wb_gains_rgb: [1.8, 1.0, 1.5],
    kappa_rgb: [1.0; 3],
    opcode_list_2: &[],
    hot_pixel_filter: true,
    highlight_recon: true,
};
let linear_cfa = cpu_prepare_and_hlrecon_bayer(&prep_cfg, &raw_u16);

let rcd_cfg = DemosaicRcdConfig::new(width as u32, height as u32, BayerCfa::Rggb);
let linear_rgb = cpu_rcd_demosaic_bayer_f32(&linear_cfa, &rcd_cfg).unwrap();
assert_eq!(linear_rgb.len(), width * height);
```

## Test

```bash
cargo test -p raw-develop -- --test-threads=2
```
