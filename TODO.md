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

### 9. Local Tone Mapping

- [ ] **Action**: Implement a local tone mapping stage (e.g., fast bilateral grid) to handle high dynamic range before the global AgX tone mapper.
