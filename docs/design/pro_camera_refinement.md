# Pro Camera Refinement & Leica/Fuji Minimalist Architecture

> **Engineering & UI Specification for Track S11**  
> *Target: Clean rangefinder aesthetics, zero-crash RAW capture, instant preview streaming, dynamic grain simulation, and multi-camera optics.*

---

## 1. Executive Summary & Design Vision

Filmic turns high-end mobile sensors into a contemplative, tactile, and visually stunning photographic instrument. Where conventional smartphone camera apps suffer from cognitive overload — hyper-processed computational HDR, flashing mode switches, tiny illegible readouts, and cluttered skeuomorphic knobs — Filmic adopts the design ethos of **Leica M-series rangefinders** and **Fujifilm X100-series cameras**:

1. **Quiet, Confident Minimalism:** Every visual element has a singular purpose. Zero decorative chrome, zero fake mechanical levers or faux ratchet tracks, and zero illegible micro-text.
2. **Tactile Optical Honesty:** The user interacts with clear optical controls: focal length, aperture, shutter speed, ISO, and manual focus.
3. **Rust Color Science Core:** Sensor Bayer data is preserved uncompressed; film simulation curves, 3D LUTs, and dynamic film grain run strictly on the GPU via `filmic_engine` with bit-identical CPU reference validation.
4. **Resilient Hardware HAL:** No camera operation ever panics, swallows errors, or stalls the UI thread.

---

## 2. Technical Root Causes & Architectural Solutions

### 2.1 Live Viewfinder "Waiting for the first frame" Stall

#### Root Cause Analysis
- **Location:** `flutter_app/ios/Runner/FilmicHardwareCameraPlugin.swift` (line 249) and `flutter_app/lib/src/services/camera_feed_io.dart` (lines 248, 975, 984).
- In `FilmicHardwareCameraPlugin.swift`:
  ```swift
  return [
    FilmicCameraKey.started: true,
    FilmicCameraKey.previewTextureId: previewTextureId,
    FilmicCameraKey.previewRenderMode: Self.previewRenderModeFlutterTexture, // "flutterTexture"
  ]
  ```
- In `camera_feed_io.dart`:
  ```dart
  if (_streaming && !state.usesFlutterTexture) {
    _scheduleEngineStreamPump();
  }
  ```
  And inside `_pumpEngineFrameStream()`:
  ```dart
  while (_streaming && !_liveStreamState.usesFlutterTexture) { ... }
  ```
- Because `state.usesFlutterTexture` evaluates to `true`, the Dart layer assumes a native zero-copy `Texture(textureId: ...)` widget is consuming frames. However, Filmic's live viewfinder does **not** bind a raw texture widget. Instead, the viewfinder runs through `_developLiveFrame(frame)` in `filmic_controller_live.dart` to apply active film recipes, exposure overlays, focus peaking, and real-time scopes on CPU/GPU.
- Consequently, `_scheduleEngineStreamPump()` is never scheduled, `pollPreviewFrame` is never called, `_previewFrames` never emits, `liveFrame` remains `null`, and `ViewfinderWorkspace` permanently displays `ViewfinderPlate.forLiveState` ("Waiting for the first frame").

#### Architectural Solution
1. In `FilmicHardwareCameraPlugin.swift`, return:
   ```swift
   FilmicCameraKey.previewRenderMode: PreviewRenderMode.engineFrameStream.wire, // "engineFrameStream"
   ```
2. In `camera_feed_io.dart`, ensure that frame polling pump is started whenever `_streaming` is active and the client listens to `previewFrames`, regardless of texture metadata.
3. In `FilmicPreviewFrameStore.swift`, verify that the vImage scaling and BGRA-to-RGB888 conversion pipeline maintains a zero-allocation ping-pong buffer with thread-safe atomic access.

---

### 2.2 Shutter Deck 14px Overflow & Shutter Button Redesign

#### Root Cause Analysis
- **Location:** `flutter_app/lib/src/features/viewfinder/shutter_control_deck.dart` (lines 61–120).
- The `ShutterControlDeck` row contains three fixed-width elements:
  - `_RollThumbnailButton`: fixed width `112.0`
  - `_ShutterReleaseAssembly`: fixed width `152.0`
  - `_FilmLabLauncherButton`: fixed width `112.0`
  - Total content width = `112.0 + 152.0 + 112.0 = 376.0 pt`.
  - Available width on standard iPhone viewport (e.g. 393 pt screen with 20 pt horizontal margin on each side) = `393.0 - 40.0 = 353.0` to `362.0 pt`.
  - This results in `RenderFlex overflowed by 14 pixels on the right`.
- **Aesthetic Flaws:**
  - The shutter assembly includes `_AnalogModeLeverArm`, `_AnalogModeRatchetTrack`, and nested brass rings that look busy, cartoonish, and cluttered.
  - The film lab launcher button on the right is a dark rectangular box with tiny, illegible text (`VIV-400 ASA 400`).

#### Leica / Fuji Design Specification
1. **Layout Grid:**
   - Wrap left (`_RollThumbnailButton`) and right (`_FilmLabLauncherButton`) in `Expanded` with alignment `Alignment.centerLeft` and `Alignment.centerRight`.
   - Remove hardcoded `112.0` outer widths.
   - Center the shutter release assembly with standard `LayoutConstants.space12` padding.
2. **Minimalist Shutter Release Button:**
   - **Outer Bezel:** 72 pt diameter machined satin aluminium ring (subtle 1 pt chamfer, deep anthracite / silver finish).
   - **Tactile Center Cap:** 58 pt diameter solid matte disc with buttery smooth spring animation on touch down (`scale: 0.94`, 80 ms ease-out).
   - **Concentric Cable Thread Recess:** Subtle 12 pt concentric concave center depression inspired by traditional mechanical threaded cable releases.
   - **Video Mode State:** Center cap transitions smoothly to a deep cinema crimson dot (`FilmicColors.safelightRedAccent`) with an elegant pulsing recording halo.
3. **Film Stock & Roll Indicators:**
   - Left: Rounded 44×44 pt square roll counter showing the thumbnail of the latest shot or darkroom icon with crisp monospace frame number (`#01`).
   - Right: Clean pill badge for Film Lab (`VIVID 400` / `TRI-X 400`) in crisp tabular monospace, with an authentic colored emulsion pip (emerald green, warm amber, scarlet, or silver monochrome).

---

### 2.3 Bayer RAW Capture Panic & Zero-Crash DNG Pipeline

#### Root Cause Analysis
- **Location:** `flutter_app/ios/Runner/FilmicStillCapture.swift` (lines 220–229) and `core/camera/rust/filmic_engine/src/pipeline/negative.rs`.
- In `FilmicStillCapture.swift`:
  ```swift
  if output.isAppleProRAWEnabled,
     let format = output.availableRawPhotoPixelFormatTypes.first(where: {
       AVCapturePhotoOutput.isAppleProRAWPixelFormat($0)
     }) {
    settings = AVCapturePhotoSettings(rawPhotoPixelFormatType: format)
  }
  ```
- Apple ProRAW produces a 10-bit/12-bit Lossless JPEG compressed Linear DNG (`kCVPixelFormatType_Lossless_LinearDNG`).
- When `filmic_engine` parses the captured file via `rawloader::decode()`, the `rawloader` crate encounters `ljpeg: sof.precision 10` and calls `unwrap()` at `dng.rs:224:58`, triggering an unhandled Rust panic across worker threads:
  ```text
  thread '<unnamed>' panicked at rawloader-0.37.1/src/decoders/dng.rs:224:58:
  called `Result::unwrap()` on an `Err` value: "ljpeg: sof.precision 10"
  ```
- Because the panic crashes the development thread, `FRM-0001/developed.jpg` is never written. Subsequent export attempts immediately fail with:
  ```text
  exportSelectedCaptureBundle failed: Bad state: Roll file .../developed.jpg disappeared while loading
  ```

#### Architectural Solution
1. **Format Selection in `FilmicStillCapture.swift`:**
   - For true optical analog darkroom processing, Filmic requires uncompressed Bayer CFA sensor data.
   - Query `output.availableRawPhotoPixelFormatTypes` and prefer `AVCapturePhotoOutput.isBayerRAWPixelFormat(format)` (`kCVPixelFormatType_14Bayer_RGGB`, `kCVPixelFormatType_14Bayer_BGGR`, etc.).
   - Only select ProRAW when explicitly requested for 12-bit tone-mapped computational captures.
2. **Defensive Decoding in Rust Core:**
   - In `filmic_engine/src/pipeline/negative.rs` and `capture/develop.rs`, wrap calls to `rawloader::decode` inside `std::panic::catch_unwind(std::panic::AssertUnwindSafe(...))`.
   - If `rawloader` panics or fails on linear/ProRAW DNG, catch the panic cleanly, log a structured warning, and fall back to our TIFF linear DNG decoder or standard image reader rather than crashing.

---

### 2.4 Color Science & Eliminating "Green Photos in Vivid Mode"

#### Root Cause Analysis
1. **Bayer CFA Quantum Imbalance:**
   - Silicon image sensors have roughly 2× higher quantum efficiency in the green spectrum, and Bayer color filter arrays have twice as many green sensels (RGGB).
   - In raw uncalibrated sensor data, raw green values are significantly higher than red and blue.
   - If white balance multipliers (camera neutral gains) are missing, default to `[1.0, 1.0, 1.0]`, or if the black level (typically 512 in 14-bit DNG) is not subtracted before demosaicing, the demosaiced image is overwhelmed by a heavy green tint.
2. **Preset Matrix Calibration in Vivid 400:**
   - In `filmic_engine/src/presets.rs`:
     `Vivid 400` uses `hsl_sat_greens: 0.20`, steep S-curve contrast (`1.15`), and a saturation multiplier of `1.22`.
     When combined with unnormalized daylight WB coefficients, green highlights blow out and cast green across neutral tones.

#### Architectural Solution
1. **White Balance Sanitization & Normalization:**
   - In `filmic_engine/src/api/mod.rs` (`sanitize_or_estimate_wb_coeffs`):
     - Ensure red and blue gains are normalized relative to green (`gain_r = wb_r / wb_g`, `gain_g = 1.0`, `gain_b = wb_b / wb_g`).
     - Default daylight fallback must strictly enforce `[2.04, 1.00, 1.62]` (Rec.709 D65 neutral response).
2. **Vivid 400 Color Matrix Tuning:**
   - Re-balance the `Vivid 400` color matrix rows to ensure unity luma sum and neutral gray preservation:
     ```rust
     color_matrix: color_matrix_3x3_to_vec16([
         [ 1.15, -0.10, -0.05],
         [-0.05,  1.10, -0.05],
         [-0.05, -0.10,  1.15],
     ])
     ```
   - Bound green HSL luminance and saturation to preserve skin tones and neutral whites while providing rich, authentic Velvia-style foliage.

---

### 2.5 Multi-Camera Hardware Switching & Smooth Pinch-to-Zoom

#### Implementation Blueprint
1. **Physical Camera Discovery on iOS:**
   - In `FilmicCameraSession.swift`, use `AVCaptureDevice.DiscoverySession` with device types:
     - `.builtInUltraWideCamera` (13 mm equivalent, 0.5×)
     - `.builtInWideAngleCamera` (24 mm / 28 mm equivalent, 1×)
     - `.builtInTelephotoCamera` (77 mm / 120 mm equivalent, 3× / 5×)
     - `.builtInTrueDepthCamera` (Front selfie camera)
2. **Lens Turret HUD & Pinch Gesture:**
   - In `viewfinder_canvas.dart`, display clean circular lens selectors: `0.5×`, `1×`, `2×`, `3×` (or equivalent mm: `13mm`, `24mm`, `48mm`, `77mm`).
   - In `focus_exposure_hud_overlay.dart`, handle `onScaleUpdate` with hysteresis:
     - Scale gesture smoothly calculates continuous digital zoom or steps between physical camera switches.
     - On switching cameras, reconfigure `AVCaptureSession` smoothly without tearing or stuttering the live stream.

---

### 2.6 Dynamic Film Grain & Filter Randomization

#### Monte Carlo Film Grain Model
- Film grain is physical silver halide crystals suspended in gelatin. It does not stay static between frames; it moves dynamically at 24–60 fps.
- **Fast PRNG Seeding:**
  - Pass a 32-bit temporal grain seed `grain_seed = (frame_index * 1664525u + 1013904223u) ^ timestamp_hash` in push constants to `film_grade_image.tmpl.wgsl`.
  - Inside the shader, use a high-performance hash (e.g. PCG or Bob Jenkins hash) to generate Gaussian distributed noise per pixel.
- **Tonal Grain Weighting:**
  - Real film has maximum grain visibility in midtones and shadow roll-off, but soft, dissolved grain in specular highlights.
  - Implement the parabolic tonal weight curve:
    $$W(L) = 4.0 \cdot L \cdot (1.0 - L)$$
    where $L$ is linear luminance, scaling grain intensity organically.

---

### 2.7 Native Photo Library Export & iOS Lifecycle Hardening

#### Native Share & Photos Bridge
- In `FilmicHardwareCameraPlugin.swift` and `FilmicPhotoLibraryWriter.swift`:
  - Request `PHPhotoLibrary.requestAuthorization(for: .addOnly)` gracefully.
  - Save developed JPEG using `PHAssetCreationRequest.forAsset()` with EXIF and creation date preserved.
  - Add DNG as `.alternatePhoto` when RAW tier is enabled.
  - Handle background cold-start from iOS home screen: ensure `RustLib.init()` and camera session configuration execute asynchronously without blocking the main RunLoop or triggering the iOS watchdog (0x8badf00d).

---

## 3. Visual & Aesthetic Architecture

### 3.1 Design Philosophy: Leica M & Fujifilm X100
- **Color Palette:**
  - Background: Deep matte obsidian (`#0D0E11`).
  - Metal Accents: Machined satin titanium (`#D1D5DB`) and dark gunmetal (`#1F242D`).
  - Essential Accents: Pure Leica ruby red (`#DC2626`) for recording / active status; Fuji warm brass (`#D97706`) for manual focus / dial highlights.
- **Typography:**
  - High-contrast tabular monospace for technical readouts (`1/250`, `f/2.8`, `ISO 400`, `24mm`).
  - Clean sans-serif for secondary tags. No micro-text below 10 pt.
- **HUD Geometry:**
  - Replace random pill-shaped floating containers with an integrated, ultra-thin rangefinder brightline frame.
  - Generous tap targets (minimum 44×44 pt) with haptic feedback.

---

## 4. Verification & Quality Gates

Every implementation must satisfy:
1. **Parity Tests:** GPU shaders match CPU reference implementations with max error $< 10^{-4}$.
2. **Offline Hermetic Tests:** `cargo test` and `flutter test` run with 100% pass rate.
3. **Zero Lint Errors:** `cargo clippy` (0 warnings) and `flutter analyze` (0 issues).
4. **Physical Device Verification:** Viewfinder achieves smooth 60 fps on iPhone 15/16 Pro with film recipes active.
