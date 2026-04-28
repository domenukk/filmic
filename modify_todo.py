import re

with open('TODO.md', 'r') as f:
    content = f.read()

# 1.1 is validated
content = re.sub(r'- \[x\] \*\*1\.1 Install system dependencies\*\*', r'- [x] **1.1 Install system dependencies** (validated)', content)
content = re.sub(r'- \[x\] Install `cargo`, `rustup`, target `x86_64-linux-android`', r'- [x] Install `cargo`, `rustup`, target `x86_64-linux-android` (validated)', content)
content = re.sub(r'- \[x\] Install `cargo-ndk`', r'- [x] Install `cargo-ndk` (validated)', content)

# 1.2 Uncheck
content = re.sub(r'- \[x\] \*\*1\.2 Scaffold Cargo Workspace \(\`/core/camera/rust/filmic_engine\`\)\*\*', r'- [ ] **1.2 Scaffold Cargo Workspace (`/core/camera/rust/filmic_engine`)**\n    - Note: cargo test fails to compile with log module and bayer errors', content)
content = re.sub(r'- \[x\] Create `filmic_engine` library', r'- [ ] Create `filmic_engine` library', content)
content = re.sub(r'- \[x\] Configure `Cargo\.toml` with `cdylib` and dependencies \(`uniffi`, `ash`, `ndk`, `jni`\)\.', r'- [ ] Configure `Cargo.toml` with `cdylib` and dependencies (`uniffi`, `ash`, `ndk`, `jni`).', content)

# 1.3 Uncheck
content = re.sub(r'- \[x\] \*\*1\.3 Integrate Cargo-NDK & Java Toolchains via Gradle\*\*', r'- [ ] **1.3 Integrate Cargo-NDK & Java Toolchains via Gradle**\n    - Note: gradlew test fails with Exception: 26 (JavaVersion parsing)', content)
content = re.sub(r'- \[x\] Hook `cargo-ndk` into `app/build\.gradle\.kts`', r'- [ ] Hook `cargo-ndk` into `app/build.gradle.kts`', content)
content = re.sub(r'- \[x\] Globally enforce JDK 21 \(Migrate from JDK 17 to fix `compileDebugAndroidTest` Gradle errors\)\.', r'- [ ] Globally enforce JDK 21 (Migrate from JDK 17 to fix `compileDebugAndroidTest` Gradle errors).', content)

# 1.4 Uncheck
content = re.sub(r'- \[x\] \*\*1\.4 Generate Kotlin Bindings via UniFFI\*\*', r'- [ ] **1.4 Generate Kotlin Bindings via UniFFI**\n    - Note: Proper tests are missing/unchecked and builds fail', content)
content = re.sub(r'- \[x\] Define `filmic_engine\.udl`\.', r'- [ ] Define `filmic_engine.udl`.', content)
content = re.sub(r'- \[x\] Run UniFFI Kotlin generator during Gradle build and bundle `\.so` into APK perfectly\.', r'- [ ] Run UniFFI Kotlin generator during Gradle build and bundle `.so` into APK perfectly.', content)

# 2.1 Uncheck
content = re.sub(r'- \[x\] \*\*2\.1 Hooking into CameraX `CameraEffect`\*\*', r'- [ ] **2.1 Hooking into CameraX `CameraEffect`**\n    - Note: Integration tests are missing and gradle test fails', content)
content = re.sub(r'- \[x\] Inject custom `SurfaceProcessor` in JCA codebase\.', r'- [ ] Inject custom `SurfaceProcessor` in JCA codebase.', content)
content = re.sub(r'- \[x\] Plumb the `SurfaceOutput` to the JNI layer\.', r'- [ ] Plumb the `SurfaceOutput` to the JNI layer.', content)

# 2.2 Uncheck
content = re.sub(r'- \[x\] \*\*2\.2 Passing the Surface to Rust via JNI\*\*', r'- [ ] **2.2 Passing the Surface to Rust via JNI**\n    - Note: Code compiles but tests are missing or failing', content)
content = re.sub(r'- \[x\] Implement `Java_com_google_jetpackcamera_core_camera_FilmicEngine_bindSurface`\.', r'- [ ] Implement `Java_com_google_jetpackcamera_core_camera_FilmicEngine_bindSurface`.', content)
content = re.sub(r'- \[x\] Extract `ndk::native_window::NativeWindow`\.', r'- [ ] Extract `ndk::native_window::NativeWindow`.', content)

with open('TODO.md', 'w') as f:
    f.write(content)
