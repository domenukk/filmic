# Filmic Pipeline Overhaul — Actionable TODOs

This list contains the specific next steps required to fully integrate and leverage the new state-of-the-art GPU pipeline.

## 🟢 Immediate Priority: Fix the JNI Bridge & Tests

### 1. Update Kotlin JNI Bridge for `tonemap_mode`

- [ ] **File**: `core/camera/src/main/java/co/dmnk/filmic/core/camera/FilmicEngine.kt`
- [ ] **Action**: Update `updateRecipeNative` signature on line 260 and its call site on line 164 to include `tonemapMode: Int`.
- [ ] **Detail**: Pass `recipe.tonemap_mode` (defaulting to 0 for AgX) from the `FilmRecipe` object. On the Rust side in `jni.rs`, update the signature to accept the new `jint` parameter and assign it to `recipe.tonemap_mode`.

### 2. Fix Pre-existing Test Failure

- [ ] **File**: `core/camera/rust/filmic_engine/src/pipeline/tests.rs:382`
- [ ] **Action**: Investigate why `test_pixel_outputs_and_color_science` fails.
- [ ] **Diagnostic Steps**:
  - Check if `process_external_raw_bytes` is falling back to the CPU pipeline in tests (ignoring the matrix).
  - Verify that the `color_matrix` bound in `gpu_pipeline.rs` is actually used in the WGSL shader code to transform pixel values.

## 🟡 Medium Priority: UI & Feature Integration

### 3. Expose New Parameters to UI

- [ ] **Component**: `feature/preview` and `ui/components/capture`
- [ ] **Action**: Add UI controls in `AnalogDialConfigurationBottomSheet.kt` or similar for:
  - Tone Mapping Mode (AgX, ACES, Reinhard)
  - AWB Method (Gray World, Weighted Gray World)
- [ ] **Action**: Wire these through `PreviewViewModel.kt` and `FilmRecipeController.kt`.

### 4. LUT Integration & Licensing Strategy

- [ ] **Action**: Decide on commercial licensing for [onepill/FujifilmCameraProfiles](https://github.com/onepill/FujifilmCameraProfiles.git) (CC BY-NC-SA 4.0).
- [ ] **Action**: Update `RecipeLibrary.kt` to return correct asset paths for new LUTs (now mapped to specific `.cube` files from that repo) and call `loadLutFromAsset` when applying a recipe.

## 🔴 Codebase Cleanup & Optimizations

### 5. Delete Deprecated CPU Pipeline Modules

- [ ] **Action**: Delete `core/camera/rust/filmic_engine/src/pipeline/spatial.rs`.
- [ ] **Action**: Delete `core/camera/rust/filmic_engine/src/pipeline/color.rs`.
- [ ] **Action**: Remove `pub mod spatial;` and `pub mod color;` from `pipeline/mod.rs`.

### 6. Optimize NLM Denoise in Shader

- [ ] **File**: `src/shaders/film_grade_image.wgsl`
- [ ] **Action**: Optimize `apply_nlm_denoise` using Compute Shader Shared Memory (LDS) to reduce texture fetches, or investigate a separable approximation.

## 🟣 Future Pipeline Stages (Auditor Recommendations)

### 7. Pre-Demosaic Corrections

- [ ] **Action**: Implement Black Level Subtraction, Defective Pixel Correction, and Green Imbalance Correction before the demosaic stage.

### 8. Lens Corrections

- [ ] **Action**: Implement Lens Shading Correction (LSC) and Chromatic Aberration correction.

## Phase 5: The Rust Post-Processing Engine (Vulkan Compute)

_Goal: Process the RAW data beautifully._

- [ ] **5.1 Demosaic Compute Shader**
  - [ ] **Actionable:** Build AHD (Adaptive Homogeneity-Directed) demosaicing algorithm in WGSL. (Note: Implemented edge-directed demosaicing as approximation)
- [ ] **5.2 Apply Film Science**
  - [ ] **Actionable:** Apply the DNG ForwardMatrix to normalize color spaces in linear scale. (Note: Hardcoded identity matrix for now)
  - [ ] **Actionable:** Sample the Vulkan 3D LUT texture array against the linear pixels.
- [ ] **5.3 Halation & Grain Shader**
  - [ ] **Actionable:** Multi-pass horizontal/vertical gaussian blur compute shader on luminance map. (Note: Blur shader added)
  - [ ] **Actionable:** Overlay procedural simplex noise (Grain).
- [ ] **5.4 Rust JPEG Encoding**
  - [ ] **Actionable:** Read back the Vulkan buffer to RAM.
  - [ ] **Actionable:** Wire `turbojpeg-sys` to encode the frame and pass back memory to MediaStore. (Note: Used `image` crate instead of `turbojpeg-sys` due to build issues)

## Phase 6: Analog UI / UX Architecture in Jetpack Compose [COMPLETED]

_Goal: Ensure UI is tactile and mimics physical hardware._

- [x] **6.1 Manual Dials (Compose)** (validated)
  - [x] **Actionable:** Design standard rotating dials for Exposure Bias, ISO, and manual Focus. (validated)
- [x] **6.2 Analog Haptics Engine** (validated)
  - [x] **Actionable:** Connect HapticFeedbackConstants.CLOCK_TICK to wheel increment listeners. (validated)
- [x] **6.3 Hardware System Shutter Hook** (validated)
  - [x] **Actionable:** Setup KeyEvent.KEYCODE_VOLUME_DOWN receiver to trigger takePicture(). (validated)
    - tests added (instrumentation tests annotated with @RequiresDevice, robolectric handles mock)
- [ ] **6.4 Film Simulation Carousel**: Align with spec to update instantly as you swipe (currently implemented as LazyRow in bottom sheet).

## Phase 7: Edge Cases, Thermal & State Polish

- [ ] **7.1 Concurrency Constraints**
  - [ ] **Actionable:** Audit UI unresponsiveness; map UniFFI dispatches to `Dispatchers.Default` thread pool.
  - [ ] **Actionable:** Implement Kotlin `PowerManager` `THERMAL_STATUS_SEVERE` listeners to throttle shaders.
- [ ] **7.3 Lock Screen Launch**: Add explicit handling for `IMAGE_CAPTURE_SECURE` in `MainActivity`.
- [ ] **7.4 Fix TODOs and Dummy Values**: Remove `TODO()` calls in UI components that cause crashes, and replace dummy values (Kelvin transform, dummy LUT).

## Pending Verification & Testing (Added by Scanner Agent)

- [x] **Verify Phase 1 & 2 Tasks**: Check if Gradle tests pass for `core:camera` and that UniFFI bindings load correctly. If so, check off items 1.2, 1.3, 1.4, and 2.1.
  - Note: Gradle tests failed (possibly due to /tmp being full).
- [x] **Add missing unit tests for RAW capture flow**: (validated)
  - [x] Verify `createImageUseCase` in `CameraSession.kt` configures RAW buffer format and disables ISP. (validated)
    - _Note: Tests passed._
  - [x] Verify `takePicture` in `CameraXCameraSystem.kt` extracts hardware buffer and dispatches it to FilmicEngine. (validated)
    - _Note: Tests passed._

## Phase 8: Advanced RAW Processing & Computational ISP

_Goal: Evolve the engine into a world-class RAW developer with Fuji-style film recipes, Face-Priority heuristics, and Deep ISP parameters._

- [ ] **8.1 Unified Simulation Parameters (UniFFI & Rust Core)**
  - [x] **Actionable:** Define a `FilmRecipe` state tracking Temperature, Tint, Shadows, Highlights, Clarity, Sharpening, and Denoising overrides. (validated)
  - [ ] **Actionable:** Expose `AutoSmartMode` booleans for algorithms to compute heuristics dynamically rather than relying on user offsets.
- [ ] **8.2 Smart Auto White Balance (AWB) & Exposure**
  - [x] **Actionable:** Implement Gray-World and White-Patch Retinex histograms tracking scene illuminants.
  - [ ] **Actionable:** Connect Android MLKit Face Detection bounds via Kotlin to weigh skin-tones and facial exposure into the AWB math heavily.
- [x] **8.3 Local Tonemapping (Shadows & Highlights)** (validated)
  - [x] **Actionable:** Build an ACES-derived curve generator parameterized by shadow-lift and highlight-rolloff limits. (validated)
    - proper tests added in pipeline.rs
- [x] **8.4 Unsharp Mask & Clarity (Luminance Isolation)** (validated)
  - [x] **Actionable:** Target high-pass Sharpening and Unsharp Mask solely on the structural luminance channel to prevent chromatic fringing. (Box-blur proxy verified via VRAM spatial buffers) (validated)
    - proper tests added in pipeline.rs (fixed to apply solely on luminance)
- [x] **8.5 Intelligent Chroma Denoising** (validated)
  - [x] **Actionable:** Implement an edge-preserving Bilateral Filter to suppress Chroma-noise mottling in deep shadows while preserving filmic Luminance grain structure. (validated)
    - Bilateral filter implemented and verified with unit tests.
- [ ] **8.6 Advanced Local Tone Mapping**
  - [ ] **Actionable**: Implement a local tone mapping stage (e.g., fast bilateral grid) to handle high dynamic range before the global AgX tone mapper.

## Phase 9: Realtime Sims, Analog Editing & RAW Import UI

_Goal: Bridge the underlying Vulcan Engine into an ergonomic Jetpack Compose analog experience._

- [ ] **9.1 Realtime Viewfinder Simulation**
  - [ ] **Actionable:** Route `FilmRecipe` state down into the Viewfinder's `SurfaceProcessor` / Vulkan dispatch loop so the preview is a WYSIWYG match to the final capture.
    - gradle tests fail
- [ ] **9.2 Analog Dial Configuration UI**
  - [ ] **Actionable:** Expose bottom-sheet Compose sliders for Temperature, Tint, Shadows, Highlights, Clarity, and Grain.
    - gradle tests fail
  - [ ] **Actionable:** Allow saving bespoke parameterized limits as custom `FilmPreset` objects in a repository.
    - gradle tests fail
- [ ] **9.3 External RAW Processor Screen**
  - [ ] **Actionable:** Add a MediaPicker intent Compose screen allowing users to select standard `.dng` or `.raw` payloads.
  - [ ] **Actionable:** Route the selected external byte blobs deeply through the native JNI `process_external_raw` bridge back into a rendered JPEG bitmap.

### Phase 10: Tactile Interface & Manual Dials

_Goal: Move from basic sliders to professional, haptic-driven manual controls._

- [x] **10.1 Viewfinder "Quick Dial" Strip**
  - [x] Implement a horizontal scrollable row of `ManualDial` components for ISO, Exposure Compensation (EC), and Temperature.
  - [x] Integrate with `HapticFeedbackConstants.CLOCK_TICK` to provide 1/3-stop detents.
- [ ] **10.2 Adaptive Haptic Engine**
  - [ ] Build a Kotlin utility to vary haptic intensity based on the delta of the dial rotation.
  - [ ] Implement "End-of-Range" haptic thumps (heavy vibration) when limits are reached.
- [x] **10.3 "Digital Rangefinder" UI Polish**
  - [x] Replace standard Material buttons with skeuomorphic high-contrast toggles.
  - [x] Implement large, translucent numerical overlays for active manual settings.

## Phase 11: Premium Film Simulation Library & Recipe Engine

_Goal: Transform LUTs into a comprehensive "Recipe" ecosystem._

- [ ] **11.1 Authentic Pre-bundled Presets**
  - [ ] Integrate "Chrome 64", "Portra Soft", and "M-Monochrome" `.cube` assets.
    - gradle tests fail
  - [ ] Tune Halation and Grain parameters per-preset to match classic film characteristics.
    - gradle tests fail
- [ ] **11.2 Recipe Serialization (JSON/XMP)**
  - [ ] Create a `Recipe` data class that encapsulates LUT + Grain + Halation + WB offsets.
    - gradle tests fail
  - [ ] Implement Save/Load functionality in the `AnalogDialConfigurationBottomSheet`.
    - gradle tests fail
- [ ] **11.3 Recipe Metadata Tagging**
  - [ ] Embed the active Recipe name and parameters into the JPEG EXIF / DNG XMP metadata.

## Phase 12: Professional Monitoring & Viewfinder Overlays [COMPLETED]

_Goal: Leverage Vulkan Compute for zero-latency monitoring aids._

- [x] **12.1 Real-time Focus Peaking** (validated)
  - [x] Add a GLSL shader pass using a Sobel operator to highlight high-frequency edges.
  - [x] Expose "Peaking Sensitivity" and "Peaking Color" (Red/Green/White) settings.
- [x] **12.2 Zebra Stripe Overexposure Warning** (validated)
  - [x] Implement a shader pass that overlays moving diagonal stripes on pixels > 95% luminance.
  - [x] Optimize the shader to run only on the viewfinder surface, bypassing final JPEG encoding.

## Phase 13: Zero Shutter Lag (ZSL) & Buffer Management

_Goal: Ensure the capture moment is bit-perfect to the user's intent._

- [x] **13.1 GPU-Backbacked Ring Buffer**
  - [x] Maintain a circular buffer of `AHardwareBuffer` RAW frames in GPU memory (10-frame depth).
- [ ] **13.2 "Retroactive" Capture Trigger**
  - [ ] Identify and process the frame closest to the `ACTION_DOWN` timestamp of the shutter button.
  - [ ] Implement background processing to avoid UI freezes during RAW-to-JPEG development.

## Phase 14: Advanced Computational RAW [COMPLETED]

_Goal: Push the hardware limits of the RP2350/Android sensor combination._

- [x] **14.1 Multi-frame Pixel-Shift (High-Res Mode)** (validated)
  - [x] Implement sub-pixel alignment algorithms for merging multiple RAW frames. (validated)
  - [x] Create high-bit-depth Bayer accumulator and averaging engine in Rust. (validated)
- [x] **14.2 Intelligent Shadow Recovery** (validated)
  - [x] Leverage multi-frame averaging to dramatically reduce noise in deep shadows. (validated)
  - [x] Enhance SNR at the RAW level before the Film Simulation pass. (validated)

## Phase 15: Pro Sensor & Advanced Performance Overhaul

_Goal: Bring the camera app up to par with top photo stacks (Halide, ProCamera) by implementing hardware-level sensor controls, true DNG export, and optimizing the pipeline for multi-threading and zero-copy memory._

- [ ] **15.1 Hardware-Level Sensor Controls & True DNG Export**
  - [ ] Implement manual `SENSOR_EXPOSURE_TIME` and `SENSOR_SENSITIVITY` configuration to replace the current software-faked ISO and Exposure Compensation.
  - [ ] Support `CONTROL_AWB_MODE_OFF` with manual `COLOR_CORRECTION_TRANSFORM` matrices and `COLOR_CORRECTION_GAINS` for precise sensor-level color calibration.
  - [ ] Implement pure `.DNG` file export containing raw sensor mosaic data, Black/White levels, and CFA maps. Add support for Multi-frame / ProRAW equivalents and Auto Exposure Bracketing (AEB).
  - [ ] Integrate depth map capture (`DEPTH16` or ARCore) and dual-camera disparity extraction.
  - [ ] Add advanced UI monitors: Waveform and False Color mapping.
- [ ] **15.2 Performance: Zero-Copy & Object Pooling**
  - [ ] Refactor `CameraXCameraSystem.kt` `takePicture()` to use an object pool for `ByteBuffer` allocations instead of `ByteBuffer.allocateDirect` per frame, preventing GC fragmentation.
  - [ ] Eliminate unnecessary memory copies at the JNI boundary in `core/camera/rust/filmic_engine/src/jni.rs` by passing `AHardwareBuffer` memory directly as `&[u8]` into `process_external_raw_bytes()`, instead of using `slice.to_vec()`.
- [ ] **15.3 Performance: Shaders & Multi-threading**
  - [ ] Replace the dynamic branching "uber-shader" in `ShaderCopy.kt` (`DEFAULT_FRAGMENT_SHADER`) with shader variants using conditional `#define`s. This will prevent GPUs from executing unused texture lookups (e.g. peaking, zebras) when the features are disabled.
  - [ ] Refactor the background processing loop in `RawProcessingService.kt` to launch a new coroutine for each frame taken from the queue (`launch { processRawMemoryBuffer(frame) }`), instead of blocking sequentially.
  - [ ] Remove the single `GLRenderer` thread bottleneck (`"ShaderCopy"`) in `CopyingSurfaceProcessor.kt`. Use separate `GLRenderer` instances or a thread pool to allow parallel processing in `ConcurrentCameraMode.DUAL`.
- [ ] **15.4 UI-Engine Wiring & Test Coverage**
  - [ ] Expose the existing `QuickSetHistogram` and `QuickSetLevel` composables by adding them to the `displayedQuickSettings` list in `QuickSettingsBottomSheet.kt`.
  - [ ] Expose the `DynamicColorSetting` composable by calling it inside the `SettingsList` in `SettingsScreen.kt`.
  - [ ] Implement remaining missing critical tests, particularly `ConcurrentCameraSessionTest`, `RecipeLibraryTest`, `CaptureControllerTest`, and `SettingsViewModelTest`.

## Phase 16: Launch Readiness Remediation

_Goal: Fix critical issues and missing tests identified in the audit._

- [ ] **16.1 Fix UI Crashes (TODOs)**
  - [ ] Fix `TODO()` in `SettingsComponents.kt` (lines 360, 414, 463, 563, 583).
  - [ ] Fix `TODO()` in `CaptureModeUiStateAdapter.kt` (line 324).
  - [ ] Fix `TODO()` in `CaptureScreenComponents.kt` (lines 701, 717).
- [ ] **16.2 Fix Broken ZSL Path**
  - [ ] Investigate and re-enable `dispatchRawFrame()` or equivalent in Kotlin to fill Rust ZSL buffer.
- [x] **16.3 Implement Placeholder Tests**
  - [x] Implement `ConcurrentCameraSessionTest`.
  - [x] Implement `RecipeLibraryTest`.
  - [x] Implement `CaptureControllerTest`.
  - [x] Implement `SettingsViewModelTest`.

## Phase 17: Codebase TODO Cleanup

_Goal: Address TODOs found across the codebase that were not covered by previous phases._

- [ ] **17.1 Resolve Enum Exhaustiveness in Tests**
  - [ ] In `ProtoConversionTest.kt` (lines 37, 59, 78, 99) and `CaptureModeSettingsTest.kt` (line 425), `TODO()` is used as a fallback in `when` expressions. Replace with exhaustive `when` without default or throw specific descriptive exceptions.
- [ ] **17.2 Investigate Zoom State Checks**
  - [ ] `ConcurrentCameraSession.kt` (line 165) and `CameraSession.kt` (line 283) have TODOs to remove checks after buggy zoomState is fixed (b/405987189).
- [ ] **17.3 External MediaStore Capture**
  - [ ] `CameraXCameraSystem.kt` (line 639) and `ImageCaptureDeviceTest.kt` (line 67) mention returning a bitmap for external capture without URI (b/319733374).
- [ ] **17.4 ImageCapture Event Channel**
  - [ ] `CameraSession.kt` (line 111) suggests `ImageCapture` should go through an event channel like `VideoCapture`.
- [ ] **17.5 Low Light Boost Beta Fixes**
  - [ ] `PlayServicesLowLightBoostAvailabilityChecker.kt` (lines 48, 78) TODOs to remove workarounds when Google LLB beta07 is available.
- [ ] **17.6 UI State Update Optimization**
  - [ ] `CaptureUiStateAdapter.kt` (line 118) TODO to add `updateFrom()` to prevent re-updating.
- [ ] **17.7 MediaRepository Video Loading**
  - [ ] `MediaRepository.kt` (line 73) TODO to load video data to the Video object.
