import urllib.request
import json
import os

url = 'http://localhost:6461/enqueue'
headers = {
    'Content-Type': 'application/json',
    'Authorization': 'Bearer jetski_admin_123'
}

cwd = '/usr/local/google/home/dmnk/tmp/camera_zero/jetpack-camera-app'

prompt1 = """CRITICAL FIRST STEP: Open the corresponding TODO file and verify these exact tasks are still unchecked. If they have already been completed, checked off, or removed while you were waiting in the queue, skip them and exit immediately!

Your tasks (Ensure you follow all detailed instructions attached to these items):
File: /usr/local/google/home/dmnk/tmp/camera_zero/jetpack-camera-app/TODO.md
Fix and complete Phase 1: Build System & Project Scaffold (Rust + Kotlin).
Currently cargo tests and gradle tests are failing. You need to fix these issues and ensure all tests pass so these can be marked as validated.

- [ ] **1.2 Scaffold Cargo Workspace (`/core/camera/rust/filmic_engine`)**
    - Note: cargo test fails to compile with log module and bayer errors
  - [ ] Create `filmic_engine` library
  - [ ] Configure `Cargo.toml` with `cdylib` and dependencies (`uniffi`, `ash`, `ndk`, `jni`).
- [ ] **1.3 Integrate Cargo-NDK & Java Toolchains via Gradle**
    - Note: gradlew test fails with Exception: 26 (JavaVersion parsing)
  - [ ] Hook `cargo-ndk` into `app/build.gradle.kts`
  - [ ] Globally enforce JDK 21 (Migrate from JDK 17 to fix `compileDebugAndroidTest` Gradle errors).
- [ ] **1.4 Generate Kotlin Bindings via UniFFI**
    - Note: Proper tests are missing/unchecked and builds fail
  - [ ] Define `filmic_engine.udl`.
  - [ ] Run UniFFI Kotlin generator during Gradle build and bundle `.so` into APK perfectly.
  - [ ] **Actionable:** Write robust Unit Tests validating the UniFFI layer loads without `UnsatisfiedLinkError`.
"""

prompt2 = """CRITICAL FIRST STEP: Open the corresponding TODO file and verify these exact tasks are still unchecked. If they have already been completed, checked off, or removed while you were waiting in the queue, skip them and exit immediately!

Your tasks (Ensure you follow all detailed instructions attached to these items):
File: /usr/local/google/home/dmnk/tmp/camera_zero/jetpack-camera-app/TODO.md
Fix and complete the initial parts of Phase 2: Live Viewfinder & Graphics Memory Bridging.
Ensure proper tests are added and all tests pass.

- [ ] **2.1 Hooking into CameraX `CameraEffect`**
    - Note: Integration tests are missing and gradle test fails
  - [ ] Inject custom `SurfaceProcessor` in JCA codebase.
  - [ ] Plumb the `SurfaceOutput` to the JNI layer.
  - [ ] **Actionable:** Write integration tests in `CameraXCameraSystemTest.kt` verifying custom SurfaceProcessor activation.
- [ ] **2.2 Passing the Surface to Rust via JNI**
    - Note: Code compiles but tests are missing or failing
  - [ ] Implement `Java_com_google_jetpackcamera_core_camera_FilmicEngine_bindSurface`.
  - [ ] Extract `ndk::native_window::NativeWindow`.
"""

for p in [prompt1, prompt2]:
    data = json.dumps({
        "prompt": p,
        "priority": "medium",
        "cwd": cwd
    }).encode('utf-8')
    req = urllib.request.Request(url, data=data, headers=headers, method='POST')
    try:
        response = urllib.request.urlopen(req)
        print("Success:", response.read().decode('utf-8'))
    except Exception as e:
        print("Error:", e)
