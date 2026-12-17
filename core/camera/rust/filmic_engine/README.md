# filmic_engine

Core application engine combining the nine `crates/*` libraries into a single scene-referred `Linear Rec.2020 (D65)` photo and video pipeline with FRB, JNI, and WebAssembly (`wasm32-unknown-unknown`) bindings plus the `filmic` CLI.

![Filmic Film Lab](../../../../docs/screenshots/web_filmlab_stocks.webp)

<sub>Sample photo: [raw.pixls.us](https://raw.pixls.us/) [sample #1955](https://raw.pixls.us/getfile.php/1955/nice/Ricoh%20-%20GR%20II%20-%2012bit%20%283%3A2%29.DNG) ([CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/) public domain).</sub>

## Modules

| Module | Purpose |
| --- | --- |
| `api/` | `flutter_rust_bridge` entrypoints consumed by `flutter_app` |
| `bin/filmic.rs`, `cli/` | Standalone `filmic` CLI (`--features cli`). See [`docs/cli.md`](../../../../docs/cli.md) |
| `capture/` | Finishing, EXIF/XMP stamping, bounded AE, photo frames, AF tracking |
| `color_science/`, `optics/` | `Linear Rec.2020` grading, `Yrg` gamut mapping, spectral filters, mist, chemistry, perspective |
| `shaders/`, `gpu_compute_pipeline/`, `cpu_reference/` | Paired `.tmpl.wgsl` compute shaders (SPIR-V pre-baked via `wgsl-tmpl` + `naga`) and `wide::f32x8` SIMD CPU kernels |
| `native_video_bridge/`, `video_pipeline/` | YUV420 / 10-bit `P010` grading, keyframe timelines, trim/speed, and `tonband` audio time-stretching |
| `web_preview/` | Browser WebGPU viewfinder, Web Worker API, and `wasm_bindgen` video/audio bridge |
| `vulkan/`, `jni/` | Android zero-copy `AHardwareBuffer` Vulkan preview bridge and JNI bindings (`--features host-jni` on host JVM) |
| `presets/`, `recipe/` | 12 built-in film stocks, 4 embedded `33³` `.cube` LUTs, and `.filmic` JSON validation/diffing |

## Build & Test

```bash
cargo build --release -j 4 -p filmic_engine --bin filmic --features cli
cargo build --release -j 4 -p filmic_engine --lib
cargo clippy -p filmic_engine --all-targets --all-features -j 4 -- -D warnings
cargo clippy -p filmic_engine --target wasm32-unknown-unknown --lib -j 4 -- -D warnings
cargo test -p filmic_engine --all-features -j 4 -- --test-threads=2
```
