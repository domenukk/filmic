# State-of-the-Art GPU Image Processing Pipeline

## Overview

This document describes the full architecture and algorithmic choices for the Filmic Engine's GPU-based image processing pipeline. The goal is to create a state-of-the-art, fully configurable system for processing RAW photos on mobile GPUs (via Vulkan/WGSL), eliminating all CPU fallbacks and delivering a professional, analog-inspired aesthetic.

---

## Pipeline Architecture (The Processing Chain)

The pipeline operates strictly in a scene-referred, linear light workflow until the final display transform. This preserves dynamic range and ensures physically accurate color mixing.

There is **one unified pipeline** with multiple entry points depending on the source material. The core grading stages (steps 4–10) are shared across all modes.

### Full Pipeline (RAW Capture → Final JPEG)

This is the canonical path for a shutter press that captures a RAW frame from the sensor and develops it into a finished JPEG.

```mermaid
graph TD
    A["RAW Input (Bayer from sensor)"] --> B["Pre-Demosaic Corrections"]
    B --> C["Demosaic (MHC)"]
    C --> D["Lens Corrections"]
    D --> E["Color Space Transform (Sensor → Working Space)"]
    E --> F["White Balance & Basic Adjustments"]
    F --> G["Denoise (NLM-Inspired)"]
    G --> H["Clarity & Halation"]
    H --> I["Sharpening (AMD CAS)"]
    I --> J["Local Tone Mapping"]
    J --> K["Tone Mapping (AgX)"]
    K --> L["Film Simulation (3D LUT)"]
    L --> M["Film Grain"]
    M --> N["Display Transform (sRGB Gamma)"]
    N --> O["JPEG Encode"]
```

### RAW Import (DNG/RAW file → JPEG)

When loading an external `.dng` or `.raw` file, the pipeline is identical to capture. The only difference is the source: a file on disk instead of a live sensor buffer. The same `process_external_raw_bytes()` entry point is used.

### ZSL Capture Architecture (Dual-Stream)

Zero Shutter Lag requires buffering the most recent N frames so the capture can retroactively select the frame closest to the shutter press. The critical design constraint is that the **preview stream** and the **ZSL buffer** require different frame formats.

```mermaid
graph TD
    subgraph "Kotlin / CameraX"
        CAM["Camera Sensor"] --> ISP["Android ISP"]
        ISP --> YUV["ImageReader (YUV_420_888)"]
        ISP --> RAW["ImageReader (RAW_SENSOR)"]
    end

    subgraph "Rust / FilmicEngine (JNI)"
        YUV --> |"dispatchPreviewFrame"| PREV["Vulkan Preview Renderer"]
        PREV --> SURF["ANativeWindow (Viewfinder Surface)"]
        RAW --> |"dispatchRawFrame"| ZSL["ZSL Ring Buffer (10 frames)"]
        ZSL --> |"captureRetroactiveFrame"| PROC["process_external_raw_bytes_slice"]
        PROC --> JPEG["JPEG Output"]
    end

    style RAW fill:#4a2d2d,stroke:#7c4a4a
    style YUV fill:#2d4a2d,stroke:#4a7c4a
```

**Why two ImageReaders:**

- The **preview** `ImageReader` uses `YUV_420_888` — ISP-processed frames suitable for real-time viewfinder rendering via Vulkan. These frames are already demosaiced, white-balanced, and gamma-encoded by the ISP.
- The **ZSL** `ImageReader` uses `RAW_SENSOR` — raw Bayer CFA data direct from the sensor. These frames are what `process_external_raw_bytes_slice` expects: unprocessed mosaic data that goes through our full pipeline (demosaic → WB → denoise → tonemap → LUT → grain).

**The previous bug:** A single `YUV_420_888` `ImageReader` was used for both preview _and_ ZSL buffer population. `captureRetroactiveFrameNative` then passed these ISP-processed YUV frames into `process_external_raw_bytes_slice`, which interpreted them as raw Bayer data — producing garbled output.

**Device capability gating:** Not all devices support `RAW_SENSOR` output. The `RAW` `ImageReader` must be gated behind `CameraCharacteristics.REQUEST_AVAILABLE_CAPABILITIES` containing `REQUEST_AVAILABLE_CAPABILITIES_RAW`. On devices without RAW support, fall back to processing YUV frames through a simplified grading path (skip demosaic, skip pre-demosaic corrections).

### Preview (Viewfinder)

The viewfinder preview receives **ISP-processed frames** from CameraX (already demosaiced, white-balanced, and tone-mapped by the Android ISP). It enters the pipeline _after_ the RAW-specific stages and applies only the creative grading stages. This is critical for real-time performance (~30fps).

```mermaid
graph TD
    A["ISP-Processed Frame (YUV/RGB from CameraX)"] --> F["White Balance & Basic Adjustments"]
    F --> G["Denoise (lightweight / skip)"]
    G --> H["Clarity & Halation"]
    H --> I["Sharpening (AMD CAS)"]
    I --> K["Tone Mapping (AgX)"]
    K --> L["Film Simulation (3D LUT)"]
    L --> M["Film Grain"]
    M --> N["Display to Surface"]

    style A fill:#2d4a2d,stroke:#4a7c4a
    style N fill:#2d4a2d,stroke:#4a7c4a
```

**Key differences from full pipeline:**

- **No demosaic**: The ISP has already converted Bayer → RGB.
- **No pre-demosaic corrections**: Black level, defective pixels handled by ISP.
- **No lens corrections**: ISP applies its own LSC and CA correction.
- **Lighter denoise**: The ISP applies its own NR; we only apply creative chroma smoothing if requested. Default should be minimal or off for preview.
- **Skip local tone mapping**: Too expensive per-frame at 30fps; rely on ISP's AE.
- **ACES/AgX must be gated**: ISP frames are already display-referred (gamma-encoded). Applying AgX on top would double-tonemap. The shader uses a `log_mode` / `is_raw` flag to skip tone mapping on ISP frames.

### Video Pipeline

Video uses the same core pipeline but with three distinct strategies depending on the desired workflow:

```mermaid
graph TD
    subgraph "Strategy A: Live Graded (Default)"
        VA["Sensor (ISP Preview Stream)"] --> VB["Grading Pipeline (same as Preview)"]
        VB --> VC["H.264/H.265 Encode"]
    end

    subgraph "Strategy B: RAW Log Capture"
        VD["Sensor (RAW Stream)"] --> VE["Minimal Processing (Black Level, Demosaic)"]
        VE --> VF["Log Curve Encode (e.g. S-Log / Flat)"]
        VF --> VG["ProRes/H.265 Encode"]
    end

    subgraph "Strategy C: Post-Capture Log Grading"
        VH["Log-Encoded Video File"] --> VI["Inverse Log → Linear"]
        VI --> VJ["Full Grading Pipeline (steps 4–10)"]
        VJ --> VK["Display Transform + Encode"]
    end
```

**Strategy A — Live Graded (default for most users):**

- Identical to the preview pipeline but the output goes to a `MediaCodec` encoder surface instead of the display.
- Film simulation, grain, and all creative effects are baked into the video.
- Advantage: ready-to-share video. Disadvantage: destructive, cannot re-grade later.

**Strategy B — RAW Log Capture (pro workflow):**

- Captures the RAW sensor stream with minimal processing (black level subtraction, demosaic, basic exposure normalization).
- Encodes with a flat/log transfer curve to preserve maximum dynamic range.
- No film simulation, grain, or creative effects are applied.
- Advantage: maximum flexibility for post-production grading. Disadvantage: requires color grading software.

**Strategy C — Post-Capture Log Grading:**

- Takes a previously captured log video and runs it through the full grading pipeline.
- The log curve is first inverted to recover linear light values, then the standard pipeline (denoise → tonemap → LUT → grain) is applied.
- This is essentially the same as RAW import for photos, but operating frame-by-frame on video.

---

## Detailed Component Breakdown

### 1. Pre-Demosaic Corrections (Missing/To Be Implemented)

- **Black Level Subtraction**: RAW sensors have a dark current offset. Failing to subtract this at the very beginning will lead to incorrect contrast and severe color shifts in the shadows.
- **Defective Pixel Correction**: Mobile sensors frequently have dead or hot pixels. These need to be identified and interpolated before demosaicing to avoid artifacts.
- **Green Imbalance Correction**: The two green channels in a Bayer pattern often have slightly different sensitivities. Equalizing them prevents maze-like artifacts in the demosaiced image.

### 2. Demosaicing: Malvar-He-Cutler (MHC)

- **Algorithm**: 5×5 gradient-corrected linear interpolation.
- **Why**: Traditional bilinear demosaicing produces soft edges and color moiré. MHC exploits cross-channel correlation (using green channel gradients to correct red and blue channels).
- **Feasibility**: Highly efficient in compute shaders as it only requires access to a 5×5 neighborhood of the single-channel Bayer input.
- **File**: [demosaic.wgsl](file:///Users/dmnk/tmp/filmic/core/camera/rust/filmic_engine/src/shaders/demosaic.wgsl)

### 3. Lens Corrections (Missing/To Be Implemented)

- **Lens Shading Correction (LSC)**: Small mobile lenses produce significant vignetting and color shading towards the edges. A per-channel gain map is needed to correct this.
- **Chromatic Aberration Correction**: Suppressing purple/green fringes on high-contrast edges caused by lens refraction limits.

### 4. Noise Reduction: NLM-Inspired Patch-Based

- **Algorithm**: Non-Local Means (NLM) inspired search comparing 3×3 patches in a 5×5 window.
- **Why**: Simple bilateral filters only compare single pixels, often destroying fine texture. By comparing patches (small neighborhoods), we can distinguish between noise and real texture.
- **Implementation**:
  - **Chroma Denoise**: Uses color distance between patches to smooth color noise in dark areas.
  - **Luma Denoise**: Uses luminance distance between patches to preserve edge contrast.
  - **Luma-Adaptive Sigma**: Stronger smoothing in dark areas where SNR is lowest.
- **Optimization Target**: Use Compute Shader Shared Memory (LDS) to reduce texture fetches.
- **File**: `apply_nlm_denoise` in [film_grade_image.wgsl](file:///Users/dmnk/tmp/filmic/core/camera/rust/filmic_engine/src/shaders/film_grade_image.wgsl)

### 5. Tone Mapping: AgX + Local Tone Mapping

- **Algorithm**: Logarithmic encoding followed by a custom contrast approximation curve (AgX).
- **Why**: ACES suffers from hue shifts in highly saturated highlights (e.g., blue skies turning cyan). AgX avoids this by handling highlight desaturation gracefully.
- **Local Tone Mapping (Missing)**: While AgX is an excellent _global_ tone mapper, a local tone mapping stage (e.g., using a fast bilateral grid) is needed before it to handle extreme high-dynamic-range scenes without losing detail in shadows or highlights.
- **File**: `agx_tonemap` in [film_grade_image.wgsl](file:///Users/dmnk/tmp/filmic/core/camera/rust/filmic_engine/src/shaders/film_grade_image.wgsl)

### 6. Sharpening: AMD CAS (Contrast Adaptive Sharpening)

- **Algorithm**: A 4-tap cross-kernel filter that adapts sharpening strength based on local contrast.
- **Why**: Traditional unsharp masks produce halos around edges. CAS sharpens without creating halos, making the image look naturally detailed rather than "digitally processed."
- **File**: `apply_cas_sharpening` in [film_grade_image.wgsl](file:///Users/dmnk/tmp/filmic/core/camera/rust/filmic_engine/src/shaders/film_grade_image.wgsl)

### 7. Film Simulation: 3D LUTs

- **Algorithm**: 3D Lookup Table sampling with hardware trilinear interpolation.
- **Why**: Complex color shifts (like those in Fujifilm simulations) cannot be modeled with simple color matrices or parametric curves.
- **Format**: Standard 32³ or 33³ `.cube` files mapped to a Vulkan 3D Texture.
- **File**: `apply_lut` in [film_grade_image.wgsl](file:///Users/dmnk/tmp/filmic/core/camera/rust/filmic_engine/src/shaders/film_grade_image.wgsl)

### 8. Advanced Film Simulation (The Road to Perfection)

To move from a "great" simulation to one that is indistinguishable from real analog film, the following advanced concepts should be considered for future implementation:

- **Subtractive Color Emulation (Density)**:
  - _Concept_: Digital sensors are additive (RGB); as colors saturate, they get brighter. Film is subtractive (CMY); as dyes saturate, they become _denser_ and darker.
  - _Implementation_: A shader pass that procedurally darkens pixels as their saturation increases, mimicking the rich, dense look of saturated film.
- **Tetrahedral Interpolation for LUTs**:
  - _Concept_: Hardware trilinear interpolation can cause banding in smooth gradients (like skies) with 33³ LUTs.
  - _Implementation_: Software-based tetrahedral interpolation in the shader. It yields superior smooth transitions at the cost of higher compute complexity.
- **Physically Accurate Halation**:
  - _Concept_: Real halation is a red glow caused by light reflecting off the film base back into the red-sensitive emulsion layer.
  - _Implementation_: Refining the current bloom to target high-contrast edges with a specifically red-leaning scatter profile.
- **Digital Noise vs. Film Grain Synergy**:
  - _Concept_: High digital ISO naturally introduces noise. However, digital noise is usually ugly "chroma noise" (color speckles).
  - _Implementation_: The pipeline should use the NLM denoise pass to aggressively clean up chroma noise, but leave some native luminance noise intact. This natural sensor noise can then be blended with procedural grain to create a more organic, less synthetic texture.

---

## Design Principles

1. **No CPU Fallbacks**: Every stage from demosaic to final JPEG export must run on the GPU.
2. **Scene-Referred Processing**: Keep values in linear scale for as long as possible.
3. **Aesthetic Priority**: We select algorithms that prioritize the _look_ and emotional resonance of the image over clinical measurement accuracy.
