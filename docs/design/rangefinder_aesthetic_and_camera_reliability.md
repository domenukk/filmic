# Rangefinder Aesthetic & Desktop/Mobile Camera Reliability Specification (Track S12)

> **Engineering & UI Specification for Track S12**  
> *Target: Universal Mac/Desktop & Mobile camera startup, authentic silver-halide grain without green chroma noise, calibrated Kodak Gold 200 color matrix, and bespoke handcrafted SVG/vector Leica M / Fuji X100 rangefinder HUD.*

---

## 1. Executive Summary & Design Vision

This specification addresses user feedback regarding camera startup failures on macOS/desktop, chromatic green artifacts in film grain, green-yellow color casts in golden mode, and visual clutter in the viewfinder HUD.

Following the design ethos of **Leica M-series rangefinders** and **Fujifilm X100-series cameras**, Filmic requires:
1. **Universal Hardware Camera Hal**: Zero crashes or "No camera connected" states on any Mac, desktop, or mobile device. Automatic fallback from Continuity Camera to built-in FaceTime HD / USB webcams.
2. **Physical Silver-Halide Grain Model**: Film grain is made of opaque metallic silver crystals that scatter light monochromatically. Green digital chrominance speckling from uncorrelated RGB noise is eliminated in favor of luminance crystal density with organic warm dye dispersion.
3. **Calibrated Color Matrices (Unity Sum)**: Presets like Kodak Gold 200 must strictly preserve neutral white and gray points. All color matrix rows must sum to 1.00. Golden warmth is achieved through tone curve toe lift and spectral split-toning, never by boosting raw green gain.
4. **Bespoke Handcrafted Vector Iconography & Decluttered HUD**: Elimination of noisy UI elements (nested dark boxes, random pill borders, illegible micro-text). Replacement with bespoke 60fps vector graphics (mechanical 7-blade aperture iris, vintage 35mm film canister, precision optical brightlines) and crisp tabular monospace typography.

---

## 2. Technical Architecture & Implementation Details

### 2.1 Universal Mac/Desktop Camera Startup (S12.1)
- **Problem**: `FilmicMacCameraSession.swift` hardcodes `.back` to look only for Continuity Camera (`isContinuity($0)`). When running on a Mac without a tethered iPhone, it throws `FilmicCameraError.noCamera("No back camera attached to this Mac")`, preventing the camera from starting.
- **Solution**:
  - When `.back` or `.unspecified` is requested, search for Continuity Camera first; if none is present or connected, gracefully fall back to the built-in FaceTime HD camera or external USB video devices.
  - In `FilmicHardwareCameraPlugin.swift` (macOS), negotiate `engineFrameStream` and pump live frames into the vImage buffer.
  - In `camera_feed_io.dart`, ensure `_scheduleEngineStreamPump()` starts whenever live streaming is requested.

### 2.2 Authentic Silver-Halide Monochromatic Grain (S12.2)
- **Problem**: `grain_common.tmpl.wgsl` synthesizes independent random noise across R, G, and B when `color_correlation < 1.0`. Because human eye luminance sensitivity is 71.5% green, uncorrelated green noise produces digital green chrominance speckles.
- **Solution**:
  - Film grain is physical metallic silver, not digital RGB sensor noise.
  - Calculate a single Gaussian crystal density `mono_noise` per pixel.
  - Modulate channels using physical dye cloud scatter: warm halide dispersion where red/amber has subtle organic variance (`vec3(1.02, 1.0, 0.98)`), strictly eliminating independent green noise generation.
  - Update `cpu_reference.rs` to maintain deterministic parity.

### 2.3 Kodak Gold 200 & Warm Stock Calibration (S12.3)
- **Problem**: In `presets.rs`, `Golden 200` has row 1 `[0.0, 1.05, 0.0]` (sum = 1.05) and row 2 `[0.0, 0.0, 0.85]` (sum = 0.85). This amplifies green by 5% and suppresses blue, tinting neutrals green-yellow.
- **Solution**:
  - All color matrix rows must sum strictly to 1.00:
    ```rust
    color_matrix: color_matrix_3x3_to_vec16([
        [ 1.08, -0.04, -0.04],
        [-0.02,  1.04, -0.02],
        [-0.04, -0.04,  1.08],
    ]),
    ```
  - Golden warmth is rendered via warm highlight tint (`[1.02, 1.00, 0.96]`) and warm shadow toe lift in `split_toning` and `tone_curve`.

### 2.4 Bespoke Vector Iconography & Decluttered HUD (S12.4)
- **Bespoke Vector Graphics (`filmic_vector_icons.dart`)**:
  - `ApertureIrisPainter`: Handcrafted 7-blade mechanical aperture diaphragm with curved overlapping blades and central aperture opening.
  - `FilmCanisterPainter`: Vintage 35mm film metal cassette silhouette with knurled spool spindle, film tongue/leader, and gold/enamel accent bands.
  - `RangefinderFramelinesPainter`: Precision optical brightline corners (`⌜ ⌝ ⌞ ⌟`) with 3:2 and 16:9 framing guides.
- **Viewfinder HUD Decluttering**:
  - `TopTelemetryPlate`: Flat, transparent layout. Left: Aperture Iris vector icon + tabular monospace readouts (`ƒ/2.8 · 1/250s · ISO 400 · 24mm`). Center: minimal aspect ratio (`3:2`). Right: Quiet battery/exposure status. Zero nested dark boxes.
  - `ShutterControlDeck`: Left: Vintage 35mm Film Canister vector badge with frame counter (`EXP 14/36`). Center: 72pt satin aluminium knurled shutter release with tactile spring action. Right: Film stock indicator with enamel color pip.
