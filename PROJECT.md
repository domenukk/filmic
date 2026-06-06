# Project: Pro-Imaging Extensions for Filmic Camera

## Architecture

The Filmic Camera App contains:

- **Jetpack Compose UI layer**: Provides user settings and toggles.
- **Kotlin Repository / Data layer**: Exposes and persists user preferences via Proto Datastore.
- **Rust Engine core (JNI/UniFFI)**: Manages the Vulkan rendering pipeline, compiles WGSL shaders, and processes frames from the camera sensor.
- **GPU Vulkan Compute Pipelines**: Executes the demosaicking, grain, halation, and final color grading compute passes.
- **CPU Pipeline**: Performs JPEG compression and tags metadata (EXIF/APP2 profile segments).

We are implementing:

1. **Wide-Color-Gamut (Display P3) Image Export (R1)**: Color converts linear Rec.709 to Display P3, and embeds a Display P3 ICC profile in JPEG APP2.
2. **Bayer-Domain Raw Bilateral Denoising (R2)**: Runs a bilateral spatial filter on matching Bayer channels before demosaicking.
3. **Settings UI (R3)**: Exposes wide-color-gamut toggle and persists it in Proto Datastore.

## Milestones

| #   | Name                                                   | Scope                                                                                                                                                                                       | Dependencies | Status   |
| --- | ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------ | -------- |
| 1   | Wide-Color-Gamut (Display P3) Image Export (R1)        | Place Display P3 ICC profile, modify JNI/Rust JPEG compression to embed APP2 Display P3 profile when active, update WGSL color grading compute shader with Rec.709-to-P3 matrix conversion. | None         | Complete |
| 2   | Bayer-Domain Pre-Demosaic Raw Bilateral Denoising (R2) | Create `bayer_denoise.wgsl` compute shader, allocate intermediate GPU buffer, create bilateral compute pipeline, and integrate pass execution right before the demosaicking pass.           | None         | Complete |
| 3   | Settings UI Integration (R3)                           | Modify protobuf settings schema, implement data layer repository update functions, add setting toggle in Compose Settings UI.                                                               | None         | Complete |
| 4   | E2E Test & Validation (Dual Track)                     | Execute Rust isolated tests, verify shader syntax via `just lint-wgsl`, verify datastore JVM unit tests, and compile/build via `./gradlew assembleStableDebug`.                             | M1, M2, M3   | Complete |

## Code Layout

- **Shaders**: `core/camera/rust/filmic_engine/src/shaders/`
- **GPU Pipeline & Vulkan**: `core/camera/rust/filmic_engine/src/vulkan/`
- **JPEG / Metadata Pipeline**: `core/camera/rust/filmic_engine/src/pipeline/`
- **Proto Settings**: `data/settings/src/main/proto/co/dmnk/filmic/settings/jca_settings.proto`
- **Settings Repository**: `data/settings/src/main/java/co/dmnk/filmic/settings/`
- **Compose Settings UI**: `feature/settings/src/main/java/co/dmnk/filmic/settings/`
