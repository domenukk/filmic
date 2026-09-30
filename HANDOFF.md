# Engineering Hand-Off & Architecture Blueprint

**Repository:** `filmic`  
**Date:** September 30, 2026  
**Target Hardware:** Apple iPhone (iOS 17+ / 27.0 `kero-keron`), Android (API 31+), macOS, Web  
**Associated Track & Design Docs:**
- [TODO.md](TODO.md) (Track S11)
- [docs/design/pro_camera_refinement.md](docs/design/pro_camera_refinement.md)
- [docs/design/shooting_experience.md](docs/design/shooting_experience.md)
- [flutter_app/assets/icons/filmic_app_icon.svg](flutter_app/assets/icons/filmic_app_icon.svg)

---

## 1. Executive Summary & Problem Diagnosis

During device testing on a connected iPhone running iOS 27.0, several issues were uncovered across the live viewfinder, capture engine, color science, and UI presentation:

1. **Live Viewfinder Frozen on "Waiting for the first frame":** The camera session was active (green dynamic island indicator active), but the Flutter viewfinder displayed the placeholder plate.
2. **Layout Overflow:** A `14px RenderFlex overflow on the right` in `shutter_control_deck.dart:61:14` created a yellow-and-black striped hazard badge across the shutter deck.
3. **Shutter Button & HUD Overstyled:** The shutter button featured cluttered mechanical skeuomorphism (an analog ratchet lever arm, multiple nested brass rings, and burst indicators). The film lab launcher was a dark box with tiny, illegible text (`VIV-400 ASA 400`).
4. **RAW Capture Engine Panic:** Tapping the shutter triggered repetitive Rust thread panics in `rawloader-0.37.1` (`called Result::unwrap() on an Err value: "ljpeg: sof.precision 10"`), causing capture failure (`CaptureError`) and making exports fail (`developed.jpg disappeared while loading`).
5. **Green Color Cast in Vivid Mode:** Demosaiced Bayer captures exhibited a strong green bias due to unnormalized daylight white balance gains and aggressive green saturation curves.
6. **Pinch-to-Zoom & Physical Lens Switching:** Zoom gestures on the viewfinder were disconnected from the hardware lens turret; front and ultra-wide/telephoto lenses were not switching seamlessly.
7. **Camera Roll Export:** Developed JPEG files were not reliably committing to `PHPhotoLibrary` due to missing capture file synchronization.
8. **App Lifecycle / Cold Restart:** Launching the app directly from the iPhone home screen without the Xcode debugger attached stalled during camera session setup.
9. **Film Grain Static:** Film grain lacked dynamic per-frame temporal randomization.

All root causes have been isolated, documented in [docs/design/pro_camera_refinement.md](docs/design/pro_camera_refinement.md), tracked in [TODO.md](TODO.md) under Track S11, and equipped with a new vector App Icon in [flutter_app/assets/icons/filmic_app_icon.svg](flutter_app/assets/icons/filmic_app_icon.svg).

---

## 2. Root Cause Analysis & Detailed Fix Guide

### Bug 1: Viewfinder Stuck on "Waiting for the first frame"

#### Root Cause
- In `flutter_app/ios/Runner/FilmicHardwareCameraPlugin.swift` (line 249):
  The plugin returns `previewRenderMode: "flutterTexture"`.
- In `flutter_app/lib/src/services/camera_feed_io.dart` (lines 248, 975, 984):
  `camera_feed_io` checks `!state.usesFlutterTexture` before starting `_scheduleEngineStreamPump()`.
- Because Flutter does **not** render the live camera via an unadorned `Texture()` widget (frames must pass through `_developLiveFrame` in `filmic_controller_live.dart` to apply active film stock recipes, exposure tools, focus peaking, and real-time scopes), Dart never started polling frames. `_previewFrames` never emitted, and the UI displayed the "Waiting for the first frame" plate indefinitely.

#### Implementation Fix
1. In `flutter_app/ios/Runner/FilmicHardwareCameraPlugin.swift` line 249:
   ```swift
   // Change from Self.previewRenderModeFlutterTexture to:
   FilmicCameraKey.previewRenderMode: "engineFrameStream",
   ```
2. In `flutter_app/lib/src/services/camera_feed_io.dart`:
   Start `_scheduleEngineStreamPump()` whenever `_streaming` is true, ensuring `_previewFrames` always receives frames from `pollPreviewFrame`.

---

### Bug 2: 14px RenderFlex Overflow on Shutter Deck

#### Root Cause
- In `flutter_app/lib/src/features/viewfinder/shutter_control_deck.dart:61:14`:
  The horizontal `Row` contains:
  - `_RollThumbnailButton` (fixed width: `112.0`)
  - `_ShutterReleaseAssembly` (fixed width: `152.0`)
  - `_FilmLabLauncherButton` (fixed width: `112.0`)
  - Total = `112.0 + 152.0 + 112.0 = 376.0 pt`.
  - Available width inside the 393 pt screen with padding is `362.0 pt`.
  - `376.0 - 362.0 = 14.0 pt overflow`.

#### Implementation Fix
- Wrap `_RollThumbnailButton` in `Expanded(child: Align(alignment: Alignment.centerLeft, ...))` and `_FilmLabLauncherButton` in `Expanded(child: Align(alignment: Alignment.centerRight, ...))`.
- Remove the rigid `width: 112.0` constraints from the children so the deck dynamically flexes across all screen sizes (iPhone SE to 16 Pro Max).

---

### Bug 3: Minimalist Leica M / Fujifilm X100 Shutter Redesign

#### Design Specification
- Remove `_AnalogModeLeverArm`, `_AnalogModeRatchetTrack`, and nested brass rings from `_ShutterReleaseAssembly`.
- Implement a timeless, authentic rangefinder shutter release:
  - **Outer Collar:** 72 pt diameter precision-machined satin aluminium bezel with subtle chamfer.
  - **Release Cap:** 58 pt diameter solid matte disc with buttery smooth spring press animation (`scale: 0.94` on touch down).
  - **Concentric Cable Thread Recess:** 12 pt subtle concentric depression at the center.
  - **Video Transition:** Seamless morph to a deep cinema crimson dot (`FilmicColors.safelightRedAccent`) when `captureMode == CaptureMode.video`.
- Replace the dark box on the right (`_FilmLabLauncherButton`) with a clean, high-contrast monospace film stock indicator (`VIVID 400`) and a colored emulsion pip.

---

### Bug 4: RAW Capture Panic (`ljpeg: sof.precision 10`)

#### Root Cause
- In `flutter_app/ios/Runner/FilmicStillCapture.swift:220–229`:
  When `output.isAppleProRAWEnabled` is true, the camera output format is set to Apple ProRAW (`kCVPixelFormatType_Lossless_LinearDNG`).
- `rawloader-0.37.1` (the Rust DNG parsing crate) encounters a 10-bit lossless JPEG compressed stream and calls `.unwrap()` at `dng.rs:224:58`, crashing worker threads with:
  `called Result::unwrap() on an Err value: "ljpeg: sof.precision 10"`.
- This unhandled panic kills the background development pipeline, resulting in missing developed files (`developed.jpg disappeared while loading`).

#### Implementation Fix
1. In `FilmicStillCapture.swift`:
   Prefer true uncompressed/lossless Bayer CFA format:
   ```swift
   if let bayerFormat = output.availableRawPhotoPixelFormatTypes.first(where: {
     AVCapturePhotoOutput.isBayerRAWPixelFormat($0)
   }) {
     settings = AVCapturePhotoSettings(rawPhotoPixelFormatType: bayerFormat)
   }
   ```
2. In `core/camera/rust/filmic_engine/src/pipeline/negative.rs` and `capture/develop.rs`:
   Wrap all `rawloader::decode` invocations in `std::panic::catch_unwind(std::panic::AssertUnwindSafe(...))`:
   ```rust
   let raw_result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
       rawloader::decode(&mut cursor)
   }));
   ```
   If decoding fails, gracefully fall back to linear TIFF decoding rather than aborting the process.

---

### Bug 5: "Green Photos in Vivid Mode" (Color Science & White Balance)

#### Root Cause
- Bayer sensors feature a $2\times2$ matrix with 50% green sensels (RGGB). Sensor quantum efficiency for green is roughly $2\times$ that of red/blue.
- When raw images are demosaiced without applying camera neutral calibration gains (or when gains default to `1.0`), green channel values dominate, turning the image heavily green.
- Additionally, `Vivid 400` in `presets.rs` had `hsl_sat_greens: 0.20` and high contrast ($1.15$), amplifying any slight green tint into prominent casts.

#### Implementation Fix
1. In `core/camera/rust/filmic_engine/src/api/mod.rs` (`sanitize_or_estimate_wb_coeffs`):
   Ensure default daylight multipliers use standard normalized Rec.709 D65 neutral gains:
   `DEFAULT_DAYLIGHT_WB_COEFFS = [2.04, 1.00, 1.62, 1.00]`.
2. In `core/camera/rust/filmic_engine/src/presets.rs`:
   Calibrate `Vivid 400` color matrix rows to sum strictly to $1.0$ and normalize green HSL gains to prevent highlight cast.

---

### Bug 6: Multi-Camera Turret & Pinch-to-Zoom Gesture

#### Implementation Fix
1. In `flutter_app/ios/Runner/FilmicCameraSession.swift`:
   Enumerate all physical camera devices (`.builtInUltraWideCamera` 0.5× / 13mm, `.builtInWideAngleCamera` 1× / 24mm, `.builtInTelephotoCamera` 3× / 77mm or 5× / 120mm, and `.builtInTrueDepthCamera` front camera).
2. In `flutter_app/lib/src/features/viewfinder/focus_exposure_hud_overlay.dart`:
   Wire `onScaleUpdate` pinch gestures to `filmic_controller_focus_exposure.dart::pinchStepFocalLens` and dispatch `selectPhysicalCamera` to the native hardware camera plugin.

---

### Bug 7: Camera Roll Export & Native Share Sheet Repair

#### Implementation Fix
1. In `flutter_app/lib/src/services/native_share_service.dart` and `flutter_app/ios/Runner/AppDelegate.swift`:
   Verify `PHPhotoLibrary.requestAuthorization(for: .addOnly)` permissions and ensure `saveImageToPhotos` calls `PHAssetChangeRequest.creationRequestForAsset(from: image)`.
2. In `filmic_controller_io.dart`:
   Ensure `exportSelectedCaptureBundle` awaits complete background JPEG development before attempting file reads, eliminating the "developed.jpg disappeared" race condition.

---

### Bug 8: Dynamic Randomized Film Grain

#### Implementation Fix
- In `filmic_engine`:
  Pass an incremental 32-bit temporal grain seed per-frame (`grain_seed = (frame_index * 1664525u + 1013904223u) ^ timestamp_hash`) in push constants to `film_grade_image.tmpl.wgsl`.
- In `film_grade_image.tmpl.wgsl`:
  Apply the parabolic tonal distribution function $W(L) = 4 L (1 - L)$ so grain organically breathes at 24–60 fps across midtones and shadows.

---

### Bug 9: Standalone Launch & iOS Lifecycle Hardening

#### Implementation Fix
- In `flutter_app/ios/Runner/AppDelegate.swift`:
  Ensure `FilmicHardwareCameraPlugin.register` and `RustLib.init()` run asynchronously or without blocking `application(_:didFinishLaunchingWithOptions:)`, ensuring the app opens reliably from the iPhone home screen.

---

## 3. App Icon Design

A brand new vector app icon has been authored:
- **Design Spec & Vector Asset:** [flutter_app/assets/icons/filmic_app_icon.svg](flutter_app/assets/icons/filmic_app_icon.svg) and [docs/design/filmic_retro_camera_icon.svg](docs/design/filmic_retro_camera_icon.svg).
- **Aesthetic:**
  - Obsidian matte squircle canvas with subtle chamfered edge glow.
  - Anodized titanium top plate with precision knurled shutter release collar.
  - Multi-coated optical glass lens element with deep emerald, cyan, and warm amber anti-reflective coating glints.
  - Rangefinder viewfinder window with amber brightline frame marks.
  - Iconic Leica-inspired ruby red dot accent with modern minimalist typography.

---

## 5. Track S12: Universal Desktop/Mobile Camera Pipeline, Authentic Halide Grain & Minimalist Rangefinder Aesthetic

Following user feedback on desktop/macOS camera startup, green grain artifacts, golden mode color balance, and HUD visual clutter:

1. **Universal Mac/Desktop Camera HAL (S12.1)**:
   - In [FilmicMacCameraSession.swift](file:///Users/atrafimchuk/tmp/filmic/flutter_app/macos/Runner/FilmicMacCameraSession.swift), implemented `fallbackDevice()`: when Continuity Camera is unavailable on `.back` or `.unspecified`, gracefully falls back to built-in FaceTime HD camera or external USB video devices.
   - In [FilmicHardwareCameraPlugin.swift](file:///Users/atrafimchuk/tmp/filmic/flutter_app/macos/Runner/FilmicHardwareCameraPlugin.swift), configured `engineFrameStream` preview render mode to continuously stream vImage RGB888 frames into the Flutter viewfinder.
2. **Authentic Silver-Halide Monochromatic Grain & Warm Dye Dispersion (S12.2)**:
   - In [grain_common.tmpl.wgsl](file:///Users/atrafimchuk/tmp/filmic/core/camera/rust/filmic_engine/src/shaders/include/grain_common.tmpl.wgsl), eliminated uncorrelated RGB chrominance noise (which produced digital green/magenta speckles due to 71.5% green human eye luminance sensitivity).
   - Modeled physical metallic silver crystal density (`mono_noise`) with organic warm dye cloud dispersion (`vec3(1.02, 1.0, 0.98)`), strictly eliminating independent green noise.
   - Updated [cpu_reference.rs](file:///Users/atrafimchuk/tmp/filmic/core/camera/rust/filmic_engine/src/cpu_reference.rs) to match with bit/ULP parity.
3. **Kodak Gold 200 & Warm Stock Calibration (S12.3)**:
   - In [presets.rs](file:///Users/atrafimchuk/tmp/filmic/core/camera/rust/filmic_engine/src/presets.rs), re-calibrated `Golden 200` color matrix (`COLOR_MATRIX_3X3_GOLDEN_200`) so all rows sum strictly to 1.00 (`[1.08, -0.04, -0.04]`, `[-0.02, 1.04, -0.02]`, `[-0.04, -0.04, 1.08]`), eliminating the previous +5% green boost and -15% blue suppression.
   - Preserves neutral white points and grays, rendering golden hour warmth authentically through warm split toning and toe lift.
4. **Bespoke Handcrafted Vector Rangefinder Iconography & Decluttered HUD (S12.4)**:
   - Created [filmic_vector_icons.dart](file:///Users/atrafimchuk/tmp/filmic/flutter_app/lib/src/core/widgets/filmic_vector_icons.dart) with 60fps GPU-accelerated canvas vector painters:
     - `ApertureIrisIcon`: 7-blade mechanical camera lens aperture diaphragm with overlapping curved blades.
     - `FilmCanisterIcon`: Vintage 35mm film metal cassette silhouette with knurled spool spindle, metal cassette rim, and golden emulsion stripe.
     - `RangefinderFramelinesPainter`: Optical brightlines with corner brackets (`⌜ ⌝ ⌞ ⌟`).
     - `RangefinderBatteryIcon`: Mechanical watchmaker-inspired battery indicator.
   - Decluttered [top_telemetry_plate.dart](file:///Users/atrafimchuk/tmp/filmic/flutter_app/lib/src/features/viewfinder/top_telemetry_plate.dart) and [shutter_control_deck.dart](file:///Users/atrafimchuk/tmp/filmic/flutter_app/lib/src/features/viewfinder/shutter_control_deck.dart): removed messy borders, nested dark boxes, and micro-text (<10 pt), presenting an authentic, understated Leica M / Fujifilm X100 rangefinder layout.
5. **Cross-Platform Verification (S12.5)**:
   - `Space` key shutter triggering with `HapticPattern.shutterThump` verified via `flutter test test/shooting_optics_orientation_tactile_test.dart` (4/4 pass).
   - Cross-platform builds verified: macOS (`flutter build macos --debug`), Web (`flutter build web`), and Android (`./gradlew :app:compileDebugKotlin` / `:app:compileStableDebugKotlin`).

---

## 6. Verification & Validation Commands

To verify the codebase across all targets:

```bash
# 1. Rust engine lint & test suite (0 warnings, 100% pass)
cargo clippy -p filmic_engine --all-targets -j 4 -- -D warnings
cargo test -p filmic_engine -j 4 -- --test-threads=2

# 2. Flutter analyzer & test suite (0 issues, 100% pass)
cd flutter_app
flutter analyze
flutter test --concurrency=2

# 3. macOS Desktop Build
flutter build macos --debug

# 4. Web Build
flutter build web --release

# 5. Android Gradle Build
cd android && JAVA_HOME="/opt/homebrew/opt/openjdk@21/libexec/openjdk.jdk/Contents/Home" ANDROID_HOME="/opt/homebrew/share/android-commandlinetools" ./gradlew :app:compileStableDebugKotlin --max-workers=4
```

