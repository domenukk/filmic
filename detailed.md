# Filmic Android Camera App: Product & Architecture Design

## 1. Product Vision & Goals

**Concept**: A state-of-the-art Android camera application built for photography purists. It entirely bypasses the standard smartphone "computational photography" pipeline—eliminating the flat, over-sharpened, over-HDR look. Instead, it captures raw sensor data and routes it through a custom pipeline designed to emulate the timeless, organic color science of classic film stocks (similar to Fuji's film simulations and Leica's aesthetic).

**Core Tenants**:
1.  **Pure RAW Foundation:** Capture unmodified Bayer (`RAW_SENSOR`) data. Minimal algorithmic noise reduction, zero artificial sharpening, and no multi-frame HDR ghosting.
2.  **Film Emulation First:** Built-in profiles that act as actual color-science engines (e.g., Classic Chrome, Portra, Tri-X).
3.  **Live WYSIWYG Preview:** A real-time GPU-accelerated viewfinder preview applying 3D LUTs and procedural grain with zero lag during shooting.
4.  **Analog UX:** Tactile, minimalist controls emphasizing manual operations with satisfying haptic feedback.

## 2. Technical Stack & Architecture (Kotlin + Rust)

To achieve zero-latency rendering and memory safety across the heavy graphics pipeline, the application employs a split architecture using idiomatic **Kotlin (Jetpack Compose)** for the frontend UI/Intents, and safe **Rust (cargo-ndk)** for the heavy math, image bridging, and Vulkan GPU computation.

### 2.1 Camera Capture Layer (Kotlin/CameraX)
*   **API:** Direct utilization of Android's `Camera2Interop` wrapping `CameraX`. This is essential to bypass the default ISP enhancements and explicitly request formats of `ImageFormat.RAW_SENSOR` (DNG bits).
*   **Live Preview:** `SurfaceRequest` from CameraX fed directly into a custom CameraX `SurfaceProcessor` effect, bridging into the Rust backend for real-time shader injection.

### 2.2 Foreign Function Interface (UniFFI & JNI)
Bridging the JVM and native Vulkan queues securely without leaking memory.
*   **UniFFI:** Generates automatic Kotlin bindings directly from a Rust `.udl` IDL file. Used for all business logic (e.g., configuring Film LUTs, UI callbacks).
*   **Raw JNI & NDK:** Manual Rust JNI implementations utilizing the `ndk` and `ndk-sys` crates to lock and extract zero-copy raw memory from Android `HardwareBuffer` inputs directly into Vulkan.

### 2.3 The Core Image Processing Engine (Rust & Vulkan)
Since standard Android processing is bypassed, actual image generation occurs inside a heavily optimized Rust compute queue via the `ash` crate (low-overhead Vulkan).
1.  **Raw Extraction:** Extract the 10/12-bit Bayer pattern data via zero-copy HardwareBuffer mapping.
2.  **Demosaicing:** Convert the raw sensor data into a full linear RGB image space mathematically within a custom Vulkan compute shader.
3.  **Optical Corrections:** Apply DNG Forward Matrix metadata and basic lens shading.
4.  **Color Space Conversion & LUT:** Apply the core Film Simulation via a high-precision 3D Look-Up Table on the raw RGB data.
5.  **Halation & Bloom Rendering:** Utilize GPU compute to identify high-luminance edges (especially in red channels) and apply a localized Gaussian blur mimicking light scattering in physical film emulsion.
6.  **Grain Overlay:** Render the procedural simplex noise texture based on luminance masking.
7.  **Encoding:** Compress the final processed buffer to a maximum-quality JPEG using the Rust `turbojpeg` crate and fire it back to Kotlin.

## 3. UI and User Experience (UX)

### 3.1 Interaction & Feel
*   **Viewfinder Dominance:** 90% of the screen is dedicated to the high-quality, LUT-applied preview.
*   **Haptic Feedback:** Mechanical, satisfying clicks when turning Exposure, ISO, or Shutter dials via Android's `performHapticFeedback` APIs, mimicking physical brass dials.
*   **Film Simulation Selector:** A tactile Compose carousel to instantly switch between "Film Stocks". The viewfinder updates instantly as you swipe.
*   **Non-Interruptive Capture:** Taking a photo plays a shutter sound and subtly flashes the screen, but never freezes the viewfinder. The Rust service handles heavy demosaicing in the background.

### 3.2 Android System Integration & Intents
To feel like a true native replacement:
*   **Hardware Shutter Support:** Intercept hardware Volume Keys (`KEYCODE_VOLUME_DOWN`, `KEYCODE_VOLUME_UP`) for physical shutter triggers.
*   **Lock Screen Launch:** Handle the `android.media.action.IMAGE_CAPTURE_SECURE` intent, allowing the app to open via a power-button double-tap without unlocking the phone.
*   **MediaStore Integration:** Save processed JPEGs and unmodified DNG files directly into `MediaStore.Images.Media.EXTERNAL_CONTENT_URI` cleanly.

## 4. Key Engineering Challenges & Feasibility

### 4.1 Is this realistic?
Yes, but highly highly demanding. Projects like *Motion Cam* have successfully proven it is technically feasible to capture 10/12-bit RAW data on Android via Camera2 while bypassing system processing. 

By leveraging **Rust** coupled with the **`ash`** Vulkan crate, we sidestep the memory leaks common in C++ implementations while heavily optimizing the latency. What takes 10 seconds sequentially on a JVM thread will take milliseconds when efficiently bound to an Adreno/Mali GPU via Vulkan.

### 4.2 Constraints & Mitigations
*   **Android OEM Fragmentation:** Every OEM outputs RAW data subtly differently with wild variances in color matrix calibration defaults. *Mitigation:* Heavy profiling limits compatibility initially, strictly matching AsShotNeutral calibration bytes.
*   **Thermal Constraints:** Running a complex shader (LUT + Grain + Halation) at 60fps on a live viewfinder causes rapid heat generation and CPU throttling. *Mitigation:* Monitor device state via `PowerManager` thermal status. If the chip overheats, gracefully downgrade the live Viewfinder rendering to a basic 1D LUT, preserving the heavy halation passes entirely for the background offline rendering thread.
