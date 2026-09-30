# Filmic

Cross-platform camera and RAW darkroom processor powered by a Rust and Vulkan compute engine (`filmic_engine`) with a Flutter studio UI (`flutter_app`) and an Android CameraX host (`app`).

## Overview

- **`core/camera/rust/filmic_engine`**: Pure-Rust and Vulkan/WGSL image processing engine (`gpu-compute`, `ash`, `naga`). Handles 16-bit Bayer demosaicing (Malvar-He-Cutler), exposure, white balance, patch-based NLM denoising, clarity, halation, AMD CAS sharpening, AgX tone mapping, 33x33x33 tetrahedral 3D `.cube` LUT film emulation, procedural film grain, multi-frame burst alignment, and cinema scopes (256-bin RGB+Luma histogram, 64x48 RGB parade waveform, and 6-band IRE false color).
- **`flutter_app`**: Cross-platform Flutter camera and darkroom application connected to `filmic_engine` via `flutter_rust_bridge` v2 (`lib/src/rust/`). Runs on Linux, macOS, Windows, Android, iOS, and Web (WASM).
- **`app`, `core`, `feature`, `data`, `ui`**: Android CameraX application and Jetpack Compose UI modules bound to `filmic_engine` via JNI and UniFFI.

## Repository Layout

```text
filmic/
├── Cargo.toml                          # Rust workspace root
├── clippy.toml                         # Clippy MSRV and lint configuration
├── Justfile                            # Task runner for Rust, WGSL, and Flutter gates
├── core/camera/rust/filmic_engine/     # Rust + Vulkan/WGSL color science and RAW engine
│   ├── src/
│   │   ├── api.rs                      # Flutter Rust Bridge (FRB) public entrypoints
│   │   ├── cpu_reference.rs            # Reference CPU grading pipeline (GPU parity)
│   │   ├── gpu_compute_kernels.rs      # Strongly-typed WGSL kernel structs (gpu-compute)
│   │   ├── gpu_compute_pipeline.rs     # Portable gpu-compute pipeline orchestration
│   │   ├── presets.rs                  # 10 film stock presets & embedded .cube LUTs
│   │   ├── recipe.rs                   # FilmRecipe parameters, sanitization, JSON I/O
│   │   ├── scopes.rs                   # Histogram, RGB parade waveform, IRE false color
│   │   ├── synthetic_scenes.rs         # Deterministic 16-bit Bayer & RGBA8 test scenes
│   │   ├── shaders/                    # Parameterized .tmpl.wgsl compute shaders
│   │   └── vulkan/                     # Native Vulkan preview & AHardwareBuffer pipeline
│   └── luts/                           # Embedded 33^3 .cube film lookup tables
├── flutter_app/                        # Flutter cross-platform camera & darkroom UI
└── scripts/                            # Reference & repository hygiene verification scripts
```

## Building and Testing

### Rust Engine (`filmic_engine`)

```bash
cargo fmt --all -- --check
cargo clippy -p filmic_engine --all-targets -- -D warnings
cargo test -p filmic_engine
```

### Flutter Studio (`flutter_app`)

```bash
cd flutter_app
flutter analyze
flutter test
```

### Android Host

```bash
./gradlew testDebugUnitTest
```

## LUT Licensing (CC BY-NC-SA 4.0)

The bundled `.cube` film simulation LUTs in `core/camera/rust/filmic_engine/luts/` are sourced from [onepill/FujifilmCameraProfiles](https://github.com/onepill/FujifilmCameraProfiles) under the **Creative Commons Attribution-NonCommercial-ShareAlike 4.0 International (CC BY-NC-SA 4.0)** license. Source code is licensed under Apache 2.0.
