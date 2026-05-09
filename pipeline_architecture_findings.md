# State-of-the-Art GPU Image Processing Pipeline

## Overview

This document describes the full architecture and algorithmic choices for the Filmic Engine's GPU-based image processing pipeline. The goal is to create a state-of-the-art, fully configurable system for processing RAW photos on mobile GPUs (via Vulkan/WGSL), eliminating all CPU fallbacks and delivering a professional, analog-inspired aesthetic.

---

## Pipeline Architecture (The Processing Chain)

The pipeline operates strictly in a scene-referred, linear light workflow until the final display transform. This preserves dynamic range and ensures physically accurate color mixing.

```mermaid
graph TD
    A["RAW Input (Bayer)"] --> B["Pre-Demosaic Corrections"]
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
```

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
