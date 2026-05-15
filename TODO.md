# Filmic Pipeline Overhaul — Actionable TODOs

This list contains **every** next step required to ship. Nothing is deferred. Nothing is skipped.

---

## 🔴 P0: Critical Blockers

### 1. Fix Release Build Failure

- [x] **Issue**: `:core:camera:kaptStableReleaseKotlin` fails — `SettingsRepository` unresolved. (validated)
- [x] **Action**: Debug Hilt/Kapt dependency graph in multi-module setup. Ensure `data:settings` is correctly wired as a dependency of `core:camera` in Gradle. (validated)
- [x] **Verify**: `./gradlew :core:camera:kaptStableReleaseKotlin` passes. (validated)

### 2. Fix Hanging Test: CameraXCameraSystemTest

- [x] **Issue**: `CameraXCameraSystemTest` hangs in Robolectric because `takePicture` sends to a zero-capacity channel without `runCamera` consuming it. (validated)
- [x] **Action**: Update the test to either start the camera loop via `runCamera` or mock the consumer channel. (validated)
- [x] **Verify**: `./gradlew :core:camera:testStableDebugUnitTest --tests "*.CameraXCameraSystemTest"` completes. (validated)
  - test no longer hangs and is properly validated.

### 3. Fix ZSL Capture: Dual-Stream Architecture

- [ ] **Root Cause**: `VulkanSurfaceProcessor` creates an `ImageReader` with `YUV_420_888` format (ISP-processed). `dispatchPreviewFrame` pushes these YUV frames into the ZSL ring buffer. But `captureRetroactiveFrameNative` then feeds them into `process_external_raw_bytes_slice` which expects **Bayer CFA data** — producing corrupted output.
  - needs proper tests added
- [ ] **Fix — Kotlin side** (`VulkanSurfaceProcessor.kt`):
  - Keep the existing `YUV_420_888` `ImageReader` for preview rendering (`dispatchPreviewFrame`).
  - Add a **second** `ImageReader` with `ImageFormat.RAW_SENSOR` format for ZSL capture.
  - Wire the RAW `ImageReader` to `dispatchRawFrame` in a separate `onImageAvailableListener`.
  - Gate the RAW `ImageReader` behind `CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES` containing `RAW` — fall back to YUV ZSL on devices without RAW support.
  - needs proper tests added
- [ ] **Fix — Rust side** (`jni.rs` line 371):
  - Replace `Err(_) => {}` in `dispatchPreviewFrame`'s ZSL push with proper error logging via `__android_log_print`. Silent error swallowing is forbidden.
  - needs proper tests added
- [ ] **Fix — CameraX binding** (`SingleSurfaceForcingEffect.kt` or `CameraSession.kt`):
  - Attach the RAW `ImageReader` surface as a secondary `UseCase` via `Camera2Interop`, ensuring it doesn't conflict with the preview use case.
  - needs proper tests added
- [ ] **Verify**: Preview renders correctly. ZSL buffer contains actual RAW Bayer frames. `captureRetroactiveFrame` produces a valid JPEG.
  - needs proper tests added

---

## 🟠 P1: JNI Bridge & Core Pipeline

### 4. Update Kotlin JNI Bridge for `tonemap_mode`

- [x] **File**: `core/camera/src/main/java/co/dmnk/filmic/core/camera/FilmicEngine.kt` (validated)
- [x] **Action**: Update `updateRecipeNative` signature (line 260) and call site (line 164) to include `tonemapMode: Int`. (validated)
- [x] **Detail**: Pass `recipe.tonemap_mode` (default 0 = AgX). On Rust side in `jni.rs`, accept the new `jint` and assign to `recipe.tonemap_mode`. (validated)

### 5. Fix Pre-existing Test Failure

- [x] **File**: `core/camera/rust/filmic_engine/src/pipeline/tests.rs:382` (validated)
- [x] **Action**: Investigate why `test_pixel_outputs_and_color_science` fails. (validated)
  - fixed via shader alignment fix (vec3 -> vec4 in shared memory).
- [x] **Diagnostic**: Check if `process_external_raw_bytes` falls back to CPU ignoring the matrix. Verify `color_matrix` in WGSL shader transforms pixels. (validated)

### 6. Replace Identity Color Matrix with Real DNG ForwardMatrix

- [ ] **File**: `core/camera/rust/filmic_engine/src/recipe.rs` (line 87-89)
- [ ] **Issue**: `color_matrix` defaults to identity `[1,0,0,0, 0,1,0,0, 0,0,1,0, 0,0,0,1]` — this is a no-op placeholder.
- [ ] **Action**: Extract the DNG ForwardMatrix from camera metadata (`CameraCharacteristics.SENSOR_COLOR_TRANSFORM1`) at runtime and pass it through JNI to the recipe.
- [ ] **Verify**: Non-identity matrix visible in push constants during processing.

### 7. Rename `dummy_lut` to `fallback_lut`

- [x] **Files**: `vulkan/common.rs` (lines 23, 31, 83, 84, 104, 112), `vulkan/gpu_pipeline.rs` (line 696), `vulkan/preview.rs` (line 1106) (validated)
- [x] **Issue**: "dummy" is unprofessional naming. This is a valid fallback for when no LUT is loaded. (validated)
- [x] **Action**: Rename `dummy_lut` → `fallback_lut` everywhere. (validated)

### 8. Remove "Dummy comment to force rebuild"

- [ ] **File**: `vulkan/preview.rs` (line 845)
- [x] **Action**: Delete the line `// Dummy comment to force rebuild`. (validated)

---

## 🟡 P2: Image Pipeline — Make It Ideal & Versatile

> Per `pipeline_architecture_findings.md`, the pipeline must support three entry points
> (RAW Capture, Preview, RAW Import) sharing a unified grading core (steps 4–10).

### 9. Preview Pipeline: Prevent Double Tone Mapping

- [x] **Issue**: ISP frames are already display-referred (gamma-encoded). Applying AgX on top would double-tonemap.
- [x] **Action**: Ensure the shader's `log_mode` / `is_raw` flag correctly gates tone mapping. Preview path must skip demosaic, pre-demosaic corrections, lens corrections, and aggressive denoise.
- [x] **Verify**: Preview output matches "before/after" expectations — no washed out or crushed highlights.
  - needs proper tests added

### 10. Pre-Demosaic Corrections

- [x] **Black Level Subtraction**: RAW sensors have dark current offset. Must subtract before demosaic or shadows will be crushed and colors shifted.
- [x] **Defective Pixel Correction**: Identify dead/hot pixels and interpolate before demosaic to prevent color artifacts.
- [x] **Green Imbalance Correction**: Equalize the two green Bayer channels to prevent maze artifacts.

### 11. Upgrade Demosaic to Full MHC

- [x] **Current**: Edge-directed approximation.
- [x] **Target**: Full Malvar-He-Cutler (MHC) 5×5 gradient-corrected demosaicing as described in architecture doc.
- [x] **File**: `demosaic.wgsl`

### 12. Lens Corrections

- [ ] **Lens Shading Correction (LSC)**: Per-channel gain map to correct vignetting and color shading.
- [ ] **Chromatic Aberration Correction**: Suppress purple/green fringes on high-contrast edges.

### 13. DNG ForwardMatrix Color Space Transform

- [ ] **Action**: Apply DNG ForwardMatrix to normalize from sensor color space to working color space in linear scale.
- [ ] **Action**: Sample the Vulkan 3D LUT texture array against linear pixels post-transform.

### 14. Optimize NLM Denoise in Shader

- [ ] **File**: `film_grade_image.wgsl`
- [ ] **Action**: Use Compute Shader Shared Memory (LDS) to reduce texture fetches in `apply_nlm_denoise`.
- [ ] **Action**: Make denoise luma-adaptive — stronger smoothing in dark areas where SNR is lowest.

### 15. Local Tone Mapping (Before Global AgX)

- [ ] **Action**: Implement fast bilateral grid for HDR scene handling before the global AgX tone mapper.
- [ ] **Rationale**: AgX is excellent for global tone mapping but cannot preserve local detail in extreme HDR without a local pass.

### 16. Expose Tone Mapping Mode Selection

- [ ] **Component**: `feature/preview` and `ui/components/capture`
- [ ] **Action**: Add UI controls in `AnalogDialConfigurationBottomSheet.kt` for:
  - Tone Mapping Mode (AgX, ACES, Reinhard)
  - AWB Method (Gray World, Weighted Gray World)
- [ ] **Action**: Wire through `PreviewViewModel.kt` and `FilmRecipeController.kt`.

### 17. LUT Integration & Licensing Strategy

- [ ] **Action**: Decide on commercial licensing for `onepill/FujifilmCameraProfiles` (CC BY-NC-SA 4.0).
- [ ] **Action**: Update `RecipeLibrary.kt` to return correct `.cube` asset paths and call `loadLutFromAsset`.

### 18. Procedural Film Grain

- [ ] **Action**: Overlay procedural simplex noise for authentic grain structure.
- [ ] **Action**: Implement Digital Noise vs. Film Grain synergy: use NLM to aggressively clean chroma noise but blend native luminance noise with procedural grain for organic texture.

---

## 🟤 P3: Video Pipeline

> Three strategies per architecture doc. All must be supported.

### 19. Strategy A: Live Graded Video (Default)

- [ ] **Action**: Identical to preview pipeline but output to `MediaCodec` encoder surface.
- [ ] **Action**: Ensure film simulation, grain, and all creative effects are baked in.

### 20. Strategy B: RAW Log Video Capture (Pro Workflow)

- [ ] **Action**: Capture RAW sensor stream with minimal processing (black level, demosaic, exposure normalization).
- [ ] **Action**: Encode with flat/log transfer curve to preserve maximum dynamic range (S-Log style).
- [ ] **Action**: No film simulation, grain, or creative effects applied.

### 21. Strategy C: Post-Capture Log Grading

- [ ] **Action**: Import previously captured log video and run through full grading pipeline.
- [ ] **Action**: Invert log curve to recover linear light values first, then apply standard pipeline.

---

## 🟣 P4: Advanced Film Simulation (Road to Perfection)

> Per architecture doc section 8: moving from "great" to "indistinguishable from real analog film."

### 22. Subtractive Color Emulation (Density)

- [ ] **Issue**: Digital sensors are additive (RGB → brighter with saturation). Film is subtractive (CMY → denser/darker).
- [ ] **Action**: Shader pass that procedurally darkens pixels as saturation increases, mimicking dense film look.

### 23. Tetrahedral LUT Interpolation

- [ ] **Issue**: Hardware trilinear interpolation causes banding in smooth gradients (skies) with 33³ LUTs.
- [ ] **Action**: Implement software-based tetrahedral interpolation in shader for superior smooth transitions.

### 24. Physically Accurate Halation

- [ ] **Issue**: Current bloom is generic. Real halation is a red glow from light reflecting off the film base.
- [ ] **Action**: Refine current bloom to target high-contrast edges with a specifically red-leaning scatter profile.

### 25. Film Simulation Carousel

- [ ] **Action**: Carousel must update instantly as you swipe (currently LazyRow in bottom sheet).

### 26. Authentic Pre-bundled Presets

- [ ] Integrate "Chrome 64", "Portra Soft", "M-Monochrome" `.cube` assets.
- [ ] Tune Halation and Grain per-preset to match classic film characteristics.

### 27. Recipe Serialization (JSON/XMP)

- [ ] Create `Recipe` data class with LUT + Grain + Halation + WB offsets.
- [ ] Implement Save/Load in `AnalogDialConfigurationBottomSheet`.

### 28. Recipe Metadata Tagging

- [ ] Embed active Recipe name and parameters into JPEG EXIF / DNG XMP metadata.

---

## ⚪ P5: UI & Feature Completeness

### 29. Add `updateFrom()` for All UI States

- [ ] **File**: `CaptureUiStateAdapter.kt` (line 128)
- [ ] **Action**: Implement `updateFrom()` for `CaptureModeUiState`, `StabilizationUiState`, `AudioUiState`, `ElapsedTimeUiState`, `CaptureButtonUiState`, `ZoomUiState`, `ZoomControlUiState`, `CaptureModeToggleUiState`, `ImageWellUiState`, `ScreenFlashUiState`, `QuickSettingsUiState`.

### 30. Load Video Data in MediaRepository

- [ ] **File**: `MediaRepository.kt` (line 75)
- [ ] **Action**: Implement `Media.Video` to contain loaded video metadata (duration, resolution, codec) from `MediaMetadataRetriever`.

### 31. ImageCapture Event Channel

- [ ] **File**: `CameraSession.kt`
- [ ] **Action**: Refactor `ImageCapture` to use a `Channel<ImageCaptureEvent>` pattern consistent with `VideoCaptureControlEvent`.

### 32. External MediaStore Capture (b/319733374)

- [ ] **Files**: `CameraXCameraSystem.kt` (line 683), `ImageCaptureDeviceTest.kt` (line 67)
- [ ] **Action**: Implement bitmap return path for external capture mode without URI.

### 33. Lock Screen Launch

- [ ] **Action**: Add explicit handling for `IMAGE_CAPTURE_SECURE` in `MainActivity`.

### 34. Analog Dial Configuration UI

- [ ] Expose bottom-sheet sliders for Temperature, Tint, Shadows, Highlights, Clarity, Grain.
- [ ] Allow saving bespoke parameterized limits as custom `FilmPreset` objects.

### 35. External RAW Processor Screen

- [ ] Add MediaPicker intent Compose screen for `.dng` / `.raw` files.
- [ ] Route selected blobs through JNI `process_external_raw` bridge.

### 36. Adaptive Haptic Engine

- [ ] Vary haptic intensity based on dial rotation delta.
- [ ] Implement "End-of-Range" haptic thumps at limits.

### 37. Expose Hidden UI Composables

- [ ] Add `QuickSetHistogram` and `QuickSetLevel` to `displayedQuickSettings` list.
- [ ] Add `DynamicColorSetting` to `SettingsList` in `SettingsScreen.kt`.

### 38. "Retroactive" ZSL Capture Trigger

- [ ] Identify and process frame closest to `ACTION_DOWN` timestamp.
- [ ] Background processing to avoid UI freezes.

---

## 🔵 P6: Codebase Cleanup

### 39. Delete Deprecated CPU Pipeline Modules

- [x] Delete `pipeline/spatial.rs` and `pipeline/color.rs` (validated)
- [x] Remove `pub mod spatial;` and `pub mod color;` from `pipeline/mod.rs` (validated)

### 40. Remove Low Light Boost Beta Workarounds

- [ ] **File**: `PlayServicesLowLightBoostAvailabilityChecker.kt` (lines 48, 78)
- [ ] **Action**: Check if LLB beta07 is released. If yes, remove `isGooglePlayServicesWithVideoTimestampFixAvailable`. If not, replace magic number `253300000` with named constant and clear log message.

### 41. Remove Zoom State Bug Workarounds (b/405987189)

- [ ] **Files**: `ConcurrentCameraSession.kt` (line 165), `CameraSession.kt` (line 300)
- [ ] **Action**: Check if b/405987189 is fixed. If yes, remove. If not, wrap in `applyZoomStateWorkaround()` with KDoc referencing bug.

### 42. Fix 30fps Device Resolution (b/328223562)

- [ ] **File**: `SettingsComponents.kt` (line 712)
- [ ] **Action**: Investigate and fix fps resolution. If CameraX limitation, document with KDoc replacing TODO.

### 43. Fix Video Duration Timestamp Check

- [ ] **File**: `ComposeTestRuleExt.kt` (line 187)
- [ ] **Action**: Implement proper video duration timestamp check in test helper.

### 44. Fix DataStore Coroutine Scope Injection (b/286245619)

- [ ] **File**: `DataStoreModule.kt` (line 44)
- [ ] **Action**: Create proper coroutine scope provider and inject it.

---

## 🟢 P7: Test Coverage — Replace ALL 125 Placeholder Tests

Every `placeholderTest()` must be replaced with real tests. No exceptions.

### 45. Feature Tests

- [ ] `SettingsScreenTest`, `SettingsUiStateTest`, `SettingsComponentsTest`, `TestTagsTest` (settings), `ThemeTest`
- [ ] `PreviewOverlaysTest`, `FilmRecipeControlsTest`, `ContentScreenTest`, `DebugSettingsNavTypeTest`, `PreviewNavigationTest`
- [ ] `PostCaptureScreenTest`, `PostCaptureLayoutTest`, `PostCaptureScreenComponentsTest`, `PostCaptureTestTagsTest`

### 46. Permissions Tests

- [ ] `PermissionsEnumsTest`, `PermissionsViewModelTest`, `PermissionsUiStateTest`, `PermissionsScreenTest`
- [ ] `PermissionsScreenComponentsTest`, `PermissionsNavigationTest`, `PermissionsTestTagsTest`

### 47. Core Camera Tests

- [ ] `FocusMeteringTest`, `CameraSessionTest`, `Camera2OptionsBuilderTest`, `CameraExtTest`
- [ ] `CameraSessionSettingsTest`, `CameraSystemTest`, `CameraEventTest`, `VideoCaptureControlEventTest`
- [ ] `CoroutineCameraProviderTest`, `CameraCoreUtilTest`, `CameraModuleTest`

### 48. Camera Effects Tests

- [ ] `SingleSurfaceForcingEffectTest`, `EGLSpecV14ES3Test`, `SurfaceRequestScopeTest`
- [ ] `SurfaceOutputScopeTest`, `GLDebugTest`, `RenderCallbacksTest`

### 49. Low Light Boost Tests

- [ ] All 9 `PlayServicesLowLightBoost*Test` and `LowLightBoost*Test` files

### 50. Post-Process & Common Tests

- [ ] `PostProcessModuleTest`, `ImagePostProcessorFeatureKeyTest`, `ImagePostProcessorTest`, `TraceManagerTest`

---

## ⚫ P8: Performance & Pro Hardware

### 51. Hardware-Level Sensor Controls

- [ ] Manual `SENSOR_EXPOSURE_TIME` and `SENSOR_SENSITIVITY` (replace software-faked ISO/EC).
- [ ] `CONTROL_AWB_MODE_OFF` with manual `COLOR_CORRECTION_TRANSFORM` / `COLOR_CORRECTION_GAINS`.

### 52. True DNG Export

- [ ] Pure `.DNG` export with raw sensor mosaic, Black/White levels, CFA maps.
- [ ] Multi-frame / ProRAW equivalents and AEB.

### 53. Depth Map & Dual Camera

- [ ] Integrate `DEPTH16` or ARCore depth capture.
- [ ] Dual-camera disparity extraction.

### 54. Advanced Monitors

- [ ] Waveform display
- [ ] False Color mapping

### 55. Zero-Copy & Object Pooling

- [ ] Object pool for `ByteBuffer` in `CameraXCameraSystem.kt` `takePicture()`.
- [ ] Pass `AHardwareBuffer` directly in `jni.rs` — eliminate `slice.to_vec()`.

### 56. Shader Variant Specialization

- [ ] Replace uber-shader branching in `ShaderCopy.kt` with `#define` variants.

### 57. Multi-threaded Frame Processing

- [ ] Refactor `RawProcessingService.kt` to `launch` per frame instead of sequential blocking.
- [ ] Remove single `GLRenderer` thread bottleneck in `CopyingSurfaceProcessor.kt`.

### 58. Concurrency & Thermal

- [ ] Audit UI unresponsiveness — map UniFFI dispatches to `Dispatchers.Default`.
  - tests fail (ConcurrencyAndThermalTest.kt:89)
- [ ] Implement `PowerManager.THERMAL_STATUS_SEVERE` listeners to throttle shaders.
  - tests fail (ConcurrencyAndThermalTest.kt:89)

### 59. Face-Priority AWB

- [ ] Connect MLKit Face Detection bounds to weigh skin-tones and facial exposure into AWB.

### 60. AutoSmartMode Booleans

- [ ] Expose `AutoSmartMode` in `FilmRecipe` for algorithms to compute heuristics dynamically.

---

## ✅ Completed

- [ ] **Phase 6**: Analog UI / UX Architecture (Manual Dials, Haptics, Shutter Hook)
  - needs proper tests added
- [ ] **Phase 10.1**: Viewfinder Quick Dial Strip
  - needs proper tests added
- [ ] **Phase 10.3**: Digital Rangefinder UI Polish
  - needs proper tests added
- [ ] **Phase 12**: Real-time Focus Peaking & Zebra Stripes
  - needs proper tests added
- [ ] **Phase 13.1**: GPU-Backed Ring Buffer (10-frame ZSL)
  - needs proper tests added
- [ ] **Phase 14**: Multi-frame Pixel-Shift & Shadow Recovery
  - needs proper tests added
- [ ] **Phase 8.1**: FilmRecipe state definition (UniFFI)
  - needs proper tests added
- [ ] **Phase 8.3**: Local Tonemapping (ACES curves)
  - needs proper tests added
- [ ] **Phase 8.4**: Unsharp Mask & Clarity
  - needs proper tests added
- [ ] **Phase 8.5**: Bilateral Filter Chroma Denoising
  - needs proper tests added
- [ ] **Phase 8.2** (partial): Gray-World AWB implemented
  - needs proper tests added
- [ ] **Phase 16.3**: Placeholder tests implemented (ConcurrentCameraSessionTest, RecipeLibraryTest, CaptureControllerTest, Setting
