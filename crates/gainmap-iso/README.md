# gainmap-iso

Shoulder-gated ISO/TS 21496-1 HDR gain-map synthesis and embedding for Ultra HDR `JPEG` (`MPF` + `APP2`) and `JPEG XL` (`jhgm`).

## Features

- **Shoulder-only headroom**: Keeps shadows, midtones, and skin below `onset_linear` (`0.42` ≈ `68 IRE`) at exact `1.000×` (`0.0 EV`) while opening specular highlights up to `2.0 EV`.
- **GPU + SIMD**: Paired `gpu-compute` WGSL shader (`gainmap_iso.tmpl.wgsl`) and `wide::f32x8` + Rayon CPU kernel.
- **Standard containers**: ISO 21496-1 rational metadata for `JPEG XL` `jhgm` and Ultra HDR `JPEG`.

## Usage

```rust
use gainmap_iso::{GainMapGamut, ShoulderHeadroomConfig, synthesize_display_gain_map_simd};

let cfg = ShoulderHeadroomConfig::with_headroom_stops(0.75);
if let Some(gm) = synthesize_display_gain_map_simd(&sdr_rgb8, width, height, GainMapGamut::Srgb, cfg) {
    let ultra_hdr_jpeg = gainmap_iso::embed_iso21496_in_jpeg(&base_jpeg, &gm)?;
    assert!(gainmap_iso::jpeg_has_iso21496_gain_map(&ultra_hdr_jpeg));
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Test

```bash
cargo test -p gainmap-iso -- --test-threads=2
```
