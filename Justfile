set unstable

# Configuration
APP_ID := "co.dmnk.filmic"
MAIN_ACTIVITY := "co.dmnk.filmic.MainActivity"
APK_PATH := "app/build/outputs/apk/stable/debug/app-stable-debug.apk"
RELEASE_APK_PATH := "app/build/outputs/apk/stable/release/app-stable-release-unsigned.apk"

# Default recipe to list all available tasks
default:
    @just --list

# Format all supported file types
fmt: fmt-rust fmt-flutter fmt-toml fmt-json fmt-justfile fmt-kotlin-java fmt-wgsl fmt-markdown fmt-python

# Format Flutter/Dart code
fmt-flutter:
    cd flutter_app && dart format .

# Run all linting checks
lint: lint-rust lint-flutter lint-kotlin-java lint-toml lint-markdown lint-sh lint-wgsl

# Lint Flutter/Dart code
lint-flutter:
    cd flutter_app && flutter analyze

# Lint WGSL files by running static validation tests
lint-wgsl: test-shaders

# Format Rust code using nightly toolchain where needed, or standard fmt
fmt-rust:
    cargo +nightly fmt --manifest-path core/camera/rust/filmic_engine/Cargo.toml

# Format TOML files
fmt-toml:
    taplo format || npx @taplo/cli fmt **/*.toml

# Format JSON files using Prettier (exclude build dirs for speed)
fmt-json:
    npx prettier --write --no-error-on-unmatched-pattern --ignore-path .gitignore "**/*.json" || echo "Prettier failed or not found. Skipping JSON formatting."

# Format the Justfile itself
fmt-justfile:
    just --unstable --fmt

# Format Kotlin and Java code using Spotless
fmt-kotlin-java:
    ./gradlew --no-configuration-cache --init-script gradle/init.gradle.kts spotlessApply

# Format WGSL files (requires cargo install wgslfmt)
fmt-wgsl:
    command -v wgslfmt >/dev/null && find . \( -name "*.wgsl" -o -name "*.tmpl.wgsl" \) -exec wgslfmt {} + || echo "wgslfmt not found. Skipping WGSL formatting."

# Format UDL files (No standard formatter, using prettier as fallback)
fmt-udl:
    npx prettier --write "**/*.udl" || echo "Skipping UDL formatting or manual formatting recommended."

# Format Markdown files using Prettier (exclude build dirs for speed)
fmt-markdown:
    npx prettier --write --no-error-on-unmatched-pattern --ignore-path .gitignore "**/*.md" || echo "Prettier failed or not found. Skipping Markdown formatting."

# Format Python files in the root
fmt-python:
    black *.py || echo "Black not found. Skipping Python formatting."

# Lint Rust code using Clippy
lint-rust:
    cd core/camera/rust/filmic_engine && cargo clippy --all-targets --all-features -- -D warnings

# Lint Kotlin and Java code using Spotless
lint-kotlin-java:
    ./gradlew --no-configuration-cache --init-script gradle/init.gradle.kts spotlessCheck

# Lint TOML files
lint-toml:
    taplo check || echo "taplo not found. Skipping TOML linting."

# Lint Markdown files using Prettier check
lint-markdown:
    npx prettier --check --no-error-on-unmatched-pattern --ignore-path .gitignore "**/*.md" || echo "Prettier check failed or not found. Skipping Markdown linting."

# Lint Shell scripts using ShellCheck
lint-sh:
    shellcheck scripts/*.sh hooks/pre-commit

# Build the camera app (Debug APK)
build:
    ./gradlew :app:assembleStableDebug

# Build Release APK
build-release:
    ./gradlew :app:assembleStableRelease

# Build the Flutter camera app for iOS (Debug, unsigned)
build-ios:
    cd flutter_app && flutter build ios --no-codesign

# Build the Flutter camera app for iOS (Release, unsigned)
build-ios-release:
    cd flutter_app && flutter build ios --release --no-codesign

# Run the Flutter camera app on connected iOS device
run-ios:
    cd flutter_app && flutter run -d 00008150-001A195E0AF0401C

# Build and install the debug APK to the connected device
install: build
    adb install -r -d {{ APK_PATH }}
    @just grant-permissions

# Grant required runtime permissions (Camera and Audio)
grant-permissions:
    adb shell pm grant {{ APP_ID }} android.permission.CAMERA
    adb shell pm grant {{ APP_ID }} android.permission.RECORD_AUDIO

# Launch the app on the connected device
launch:
    adb shell am start -n {{ APP_ID }}/{{ MAIN_ACTIVITY }}

# Stop the app on the connected device
stop:
    adb shell am force-stop {{ APP_ID }}

# Restart the app on the connected device
restart: stop launch

# Build, install, grant permissions, and run the app on the connected device
run: install launch

# Follow filtered logcat output for the app and rendering pipeline
logs:
    adb logcat -v color -s filmic_engine Filmic VulkanContext GpuPipeline RawProcessingService AndroidRuntime System.err

# Trigger camera shutter / photo capture on the connected device
shutter:
    adb shell input keyevent KEYCODE_VOLUME_DOWN

# Capture a screenshot from the connected device into captures/
screenshot:
    @mkdir -p captures
    adb exec-out screencap -p > "captures/screenshot_$(date +%Y%m%d_%H%M%S).png"
    @echo "Saved screenshot to captures/"

# Pull captured photos from device DCIM directory into captures/
pull-photos:
    @mkdir -p captures
    adb shell "ls -t /sdcard/DCIM/Camera/JCA-*.jpg /sdcard/DCIM/Filmic/*.jpg 2>/dev/null | head -n 10" | tr -d '\r' | while read -r f; do [ -n "$f" ] && adb pull "$f" captures/; done || true

# Clean all build artifacts (Cargo, Gradle, Android/NDK, UniFFI, and caches)
clean: clean-cargo clean-gradle clean-artifacts

# Clean Cargo build artifacts
clean-cargo:
    cargo clean
    rm -rf target core/camera/rust/filmic_engine/target

# Stop running Gradle daemons
clean-gradle:
    ./gradlew --stop >/dev/null 2>&1 || true

# Remove all generated build artifacts, native binaries, and caches
clean-artifacts:
    find . -name ".git" -prune -o -type d \( -name "build" -o -name ".cxx" -o -name ".externalNativeBuild" -o -name ".gradle" -o -name ".kotlin" -o -name "target" -o -name "captures" -o -name "jniLibs" \) -prune -exec rm -rf {} +
    find . -name ".git" -prune -o -type f \( -name "*.so" -o -name "*.wgsl.processed" -o -name "*.iml" -o -name "diff.jpeg" \) -exec rm -f {} +

# Launch unit tests (Rust, Flutter, Shaders)
test: test-rust test-flutter test-shaders

# Run Flutter unit and widget tests
test-flutter:
    cd flutter_app && flutter test

# Run Kotlin unit tests
test-kotlin:
    ./gradlew test

# Run Rust unit tests
[linux]
test-rust:
    cargo test --manifest-path core/camera/rust/filmic_engine/Cargo.toml

# Run static shader validation
[linux]
test-shaders:
    cargo test test_static_shader_validation --lib --manifest-path core/camera/rust/filmic_engine/Cargo.toml

[macos]
test-shaders:
    export VK_ICD_FILENAMES=$(brew --prefix molten-vk)/etc/vulkan/icd.d/MoltenVK_icd.json && export DYLD_LIBRARY_PATH=$(brew --prefix)/lib && cargo test test_static_shader_validation --lib --manifest-path core/camera/rust/filmic_engine/Cargo.toml

# Run Rust unit tests
[macos]
test-rust:
    export VK_ICD_FILENAMES=$(brew --prefix molten-vk)/etc/vulkan/icd.d/MoltenVK_icd.json && export DYLD_LIBRARY_PATH=$(brew --prefix)/lib && cargo test --manifest-path core/camera/rust/filmic_engine/Cargo.toml

# Run instrumentation tests on a connected device
adb-test:
    ./gradlew connectedAndroidTest

# Run specific frame dump test and pull results
test-frame-dump:
    ./scripts/test_frame_dump.sh

# Run Rust tests on a connected Android device
test-rust-phone:
    #!/bin/sh
    export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -td "$HOME/Library/Android/sdk/ndk"/* 2>/dev/null | head -n 1)}"
    cargo ndk -t arm64-v8a test --no-run --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    BINARY=$(find target/aarch64-linux-android/debug/deps -name "pipeline_test-*" -type f -exec ls -t {} + | while read -r file; do [ -x "$file" ] && echo "$file" && break; done)
    echo "Pushing $BINARY to device..."
    adb push "$BINARY" /data/local/tmp/
    echo "Running tests on device..."
    adb shell /data/local/tmp/$(basename "$BINARY")

# Run a specific Rust test on a connected Android device by name
test-rust-phone-name name:
    #!/bin/sh
    export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -td "$HOME/Library/Android/sdk/ndk"/* 2>/dev/null | head -n 1)}"
    cargo ndk -t arm64-v8a test --no-run --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    BINARY=$(find target/aarch64-linux-android/debug/deps -name "{{ name }}-*" -type f -exec ls -t {} + | while read -r file; do [ -x "$file" ] && echo "$file" && break; done)
    echo "Pushing $BINARY to device..."
    adb push "$BINARY" /data/local/tmp/
    echo "Running tests on device..."
    adb shell /data/local/tmp/$(basename "$BINARY")
