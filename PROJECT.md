# Filmic Project Architecture

Filmic is a cross-platform analog film camera and 16-bit RAW darkroom built around a single Rust and Vulkan compute engine (`filmic_engine`).

## Core Principles

1. **Single Source of Truth in Rust**: All color science, film stock definitions, `.cube` 3D LUT parsing, tetrahedral interpolation, tone curves, Bayer demosaicing, burst alignment, recipe validation/serialization, and cinema scopes live in `core/camera/rust/filmic_engine`. Frontends (`flutter_app` and the Android CameraX app) are thin UI and hardware-capture shells.
2. **Scene-Referred Linear Pipeline**: Raw sensor data is demosaiced and graded in linear light before AgX tone mapping, 3D LUT film emulation, and sRGB display encoding.
3. **Parameterized WGSL Shaders**: Compute shaders live in `core/camera/rust/filmic_engine/src/shaders/*.tmpl.wgsl` and are compiled at build time with `wgsl-tmpl` and validated via `naga`.

## Subsystems

### 1. Rust Engine (`core/camera/rust/filmic_engine`)

- **`api.rs`**: Synchronous and asynchronous entrypoints exposed to Dart/Flutter via `flutter_rust_bridge`. Dispatches grading through the thread-local `FilmicComputePipeline` (Vulkan/WGSL) and logs any hardware fallback to `cpu_reference.rs`.
- **`gpu_compute_pipeline.rs` & `gpu_compute_kernels.rs`**: Portable GPU compute pipeline built on `gpu-compute` and `gpu-compute-derive`, executing `demosaic.tmpl.wgsl`, `alignment.tmpl.wgsl`, `temporal_merge.tmpl.wgsl`, `blur.tmpl.wgsl`, `film_grade_image.tmpl.wgsl`, and `waveform.tmpl.wgsl`.
- **`vulkan/`**: Low-latency Android `ANativeWindow` / `AHardwareBuffer` zero-copy Vulkan preview renderer and offline capture pipeline (`gpu_pipeline.rs`, `context.rs`, `preview/`).
- **`presets.rs` & `recipe.rs`**: Defines the 10 canonical film stocks (`Standard`, `Daylight 50`, `Portra 400`, `Chrome 64`, `Classic Neg`, `Eterna 250D`, `Nostalgic Neg`, `Tungsten 800T`, `Silver 400`, `Acros 100`), embedded `.cube` LUT parsing, and `FilmRecipe` parameter clamping/serialization.
- **`scopes.rs` & `synthetic_scenes.rs`**: Computes 256-bin RGB+Luma histograms, 64x48 RGB parade waveforms, and 6-band IRE false-color overlays, plus deterministic 16-bit RGGB Bayer and RGB test scenes. The synthetic scenes are a test/calibration bench only; live capture never substitutes them for camera data.

### 2. Flutter Studio (`flutter_app`)

- **`lib/src/state/filmic_controller.dart` & `filmic_controller_io.dart`**: Reactive studio controller managing viewfinder state, film presets, manual dials, tone curves, 8-band HSL mixer, split toning, `.filmic` recipe I/O, and `.cube` LUT import.
- **`lib/src/services/`**: FFI bridge service (`filmic_bridge_service.dart`), cross-platform camera feed (`cross_platform_camera_service.dart`), and `.filmic` recipe file persistence.
- **`lib/src/features/`**: Viewfinder canvas, cinema scopes dock, film stock carousel, manual dials strip, tone curves & HSL lab, and darkroom gallery.

### 3. Android CameraX Host (`app`, `core`, `feature`, `data`, `ui`)

- Uses CameraX (`CameraXCameraSystem.kt`, `CameraSession.kt`, `CameraSessionVideo.kt`) with dual `ImageReader` streams (`YUV_420_888` for real-time Vulkan preview and `RAW_SENSOR` for 10-frame Zero-Shutter-Lag RAW ring buffering) bridged to `libfilmic_engine.so` via JNI and UniFFI.

## Shooting Experience

Live camera, full-resolution RAW capture, lens routing and non-destructive crop, orientation, focus and exposure, camera-roll persistence, graded video, log recording with grade-in-post, and the tactile/fun layer are specified in [docs/design/shooting_experience.md](docs/design/shooting_experience.md) and tracked as S1–S10 in [TODO.md](TODO.md).
