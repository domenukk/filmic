set unstable
set windows-shell := ["cmd.exe", "/c"]

export PATH := if os() == "windows" { env_var_or_default('USERPROFILE', '') + "\\toolchains\\flutter\\bin;" + env_var_or_default('USERPROFILE', '') + "\\flutter\\bin;" + env_var_or_default('USERPROFILE', '') + "\\toolchains\\cmake\\bin;" + env_var_or_default('USERPROFILE', '') + "\\toolchains\\llvm\\bin;" + env_var_or_default('USERPROFILE', '') + "\\.cargo\\bin;" + env_var_or_default('LOCALAPPDATA', '') + "\\Android\\Sdk\\platform-tools;" + env_var_or_default('USERPROFILE', '') + "\\AppData\\Local\\Android\\Sdk\\platform-tools;" + env_var('PATH') } else { env_var_or_default('HOME', '') + "/.local/share/flutter/bin:" + env_var_or_default('HOME', '') + "/.local/bin:" + env_var_or_default('HOME', '') + "/flutter/bin:" + env_var_or_default('HOME', '') + "/development/flutter/bin:" + env_var_or_default('HOME', '') + "/.cargo/bin:" + env_var_or_default('HOME', '') + "/Library/Android/sdk/platform-tools:" + env_var_or_default('HOME', '') + "/Android/Sdk/platform-tools:/opt/homebrew/bin:/usr/local/bin:" + env_var('PATH') }

# Configuration

APP_ID := "co.dmnk.filmic"
IOS_APP_ID := "co.dmnk.filmic"
PYTHON := if os() == "windows" { "python" } else { "python3" }
MAIN_ACTIVITY := "co.dmnk.filmic.MainActivity"
APK_PATH := "flutter_app/build/app/outputs/flutter-apk/app-debug.apk"
RELEASE_APK_PATH := "flutter_app/build/app/outputs/flutter-apk/app-release.apk"

# Default recipe to list all available tasks
default:
    @just --list

# Format all supported file types
fmt: fmt-rust fmt-flutter fmt-toml fmt-json fmt-justfile fmt-kotlin-java fmt-wgsl fmt-markdown fmt-python

# Verify formatting without modifying files
[windows]
fmt-check:
    python scripts/dev_tasks.py fmt-check

[unix]
fmt-check:
    python3 scripts/dev_tasks.py fmt-check

# Format Flutter/Dart code
fmt-flutter:
    cd flutter_app && dart format lib test integration_test

# Run all linting checks (including stale FRB bindings, file-size hygiene, and dangling files)
lint: gen-check lint-hygiene lint-references lint-rust lint-flutter lint-kotlin-java lint-toml lint-markdown lint-sh lint-wgsl

# Regenerate flutter_rust_bridge bindings (deterministic `< 1,100`-line Rust/Dart split)
[unix]
gen:
    python3 scripts/generate_frb.py

[windows]
gen:
    python scripts/generate_frb.py

# Fail when committed flutter_rust_bridge bindings or Web Worker JS are stale or hand-edited
[unix]
gen-check:
    python3 scripts/generate_frb.py --check
    python3 scripts/dev_tasks.py check-web-worker --self-test
    python3 scripts/dev_tasks.py check-web-worker

[windows]
gen-check:
    python scripts/generate_frb.py --check
    python scripts/dev_tasks.py check-web-worker --self-test
    python scripts/dev_tasks.py check-web-worker

# Fail when flutter_app/web/filmic_wasm_worker.js drifts from TypeScript source
[unix]
check-web-worker:
    python3 scripts/dev_tasks.py check-web-worker --self-test
    python3 scripts/dev_tasks.py check-web-worker

[windows]
check-web-worker:
    python scripts/dev_tasks.py check-web-worker --self-test
    python scripts/dev_tasks.py check-web-worker

# Enforce repository hygiene: `< 1,200`-line files, no `#[allow]`, no `#[rustfmt::skip]`, no `let _ =`, no lint suppressions
[unix]
lint-hygiene:
    python3 scripts/lint_hygiene.py --self-test
    python3 scripts/lint_hygiene.py

[windows]
lint-hygiene:
    python scripts/lint_hygiene.py --self-test
    python scripts/lint_hygiene.py

# Fail on unreferenced Rust, WGSL, Kotlin, Xcode Swift, and Dart source files
[unix]
lint-references:
    python3 scripts/check_references.py --self-test
    python3 scripts/check_references.py

[windows]
lint-references:
    python scripts/check_references.py --self-test
    python scripts/check_references.py

# Lint Flutter/Dart code
lint-flutter:
    cd flutter_app && flutter analyze --no-pub

# Lint Flutter/Dart code - alias
lint-dart: lint-flutter

# Lint WGSL files by running static validation tests
lint-wgsl: test-shaders

# Format Rust code using nightly toolchain where needed, or standard fmt
[windows]
fmt-rust:
    python scripts/dev_tasks.py fmt-rust

[unix]
fmt-rust:
    python3 scripts/dev_tasks.py fmt-rust

# Format TOML files
fmt-toml:
    taplo format || npx @taplo/cli fmt **/*.toml

# Format JSON files using Prettier when installed
[windows]
fmt-json:
    python scripts/dev_tasks.py prettier "**/*.json"

[unix]
fmt-json:
    python3 scripts/dev_tasks.py prettier "**/*.json"

# Format the Justfile itself
fmt-justfile:
    just --unstable --fmt

# Format Kotlin code when `ktlint` is available
[windows]
fmt-kotlin-java:
    @where ktlint >nul 2>nul && ktlint --format "flutter_app/android/app/src/**/*.kt" || echo ktlint not installed; skipping Kotlin formatting.

[unix]
fmt-kotlin-java:
    command -v ktlint >/dev/null 2>&1 && ktlint --format "flutter_app/android/app/src/**/*.kt" || echo "ktlint not installed; skipping Kotlin formatting."

# Format WGSL files (requires cargo install wgslfmt)
[windows]
fmt-wgsl:
    @echo "Skipping wgslfmt on Windows."

[unix]
fmt-wgsl:
    command -v wgslfmt >/dev/null && find core crates \( -name "*.wgsl" -o -name "*.tmpl.wgsl" \) -exec wgslfmt {} + || echo "wgslfmt not found. Skipping WGSL formatting."

# Format Markdown files using Prettier when installed
[windows]
fmt-markdown:
    python scripts/dev_tasks.py prettier "**/*.md"

[unix]
fmt-markdown:
    python3 scripts/dev_tasks.py prettier "**/*.md"

# Format Python files in scripts/
[windows]
fmt-python:
    @echo "Skipping python formatting on Windows."

[unix]
fmt-python:
    command -v black >/dev/null && find scripts -name "*.py" -exec black {} + 2>/dev/null || echo "Black not found or no Python files to format."

# Lint Rust code using Clippy
[windows]
lint-rust:
    cargo clippy --workspace --all-targets --all-features -j 4 -- -D warnings

[unix]
lint-rust: rust-clippy
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps -j 4

# Lint Kotlin code using Gradle compilation check
[windows]
lint-kotlin-java:
    @if exist flutter_app\android\gradlew.bat (flutter_app\android\gradlew.bat -p flutter_app\android :app:compileDebugKotlin --max-workers=4) else (echo No gradlew.bat found; skipping Kotlin lint.)

[unix]
lint-kotlin-java:
    test -x flutter_app/android/gradlew || (cd flutter_app && flutter build apk --config-only --no-pub)
    flutter_app/android/gradlew -p flutter_app/android :app:compileDebugKotlin --max-workers=4

# Lint TOML files
lint-toml:
    taplo check || echo "taplo not found. Skipping TOML linting."

# Lint Markdown files using Prettier check when installed
[windows]
lint-markdown:
    python scripts/dev_tasks.py prettier --check "**/*.md"

[unix]
lint-markdown:
    python3 scripts/dev_tasks.py prettier --check "**/*.md"

# Lint Shell scripts using ShellCheck
[windows]
lint-sh:
    @echo "Skipping ShellCheck on Windows."

[unix]
lint-sh:
    shellcheck hooks/pre-commit scripts/git-hooks/pre-push scripts/ios_bundle_id.sh flutter_app/ios/Flutter/embed_rust_framework.sh flutter_app/macos/Flutter/embed_rust_dylib.sh flutter_app/tool/app_icons/generate_app_icons.sh

# Build the Rust camera engine shared library (host Debug)
build-rust:
    cargo build -p filmic_engine -j 4

# Build the Rust camera engine shared library (host Release, path-remapped)
[windows]
build-rust-release:
    python scripts/dev_tasks.py build-rust-release --jobs 4

[unix]
build-rust-release:
    python3 scripts/dev_tasks.py build-rust-release --jobs 4

# Cross-compile the Rust camera engine for Android (`arm64-v8a` or `x86_64`) via `cargo-ndk` (16 KB ELF aligned)
[windows]
build-rust-android ABI="arm64-v8a":
    set "RUSTFLAGS=-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384" && cargo ndk -t {{ ABI }} --platform 29 -o flutter_app\build\app\rustJniLibs build --release --lib -p filmic_engine -j 4

[unix]
build-rust-android ABI="arm64-v8a":
    RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,common-page-size=16384 ${RUSTFLAGS:-}" python3 scripts/dev_tasks.py build-rust-android --abi "{{ ABI }}"

# Cross-compile the Rust camera engine for iOS device (`aarch64-apple-ios`) and simulator (`aarch64-apple-ios-sim`)
[macos]
build-rust-ios TARGET="aarch64-apple-ios":
    cargo build --release --lib --target {{ TARGET }} -p filmic_engine -j 4

# Build the Rust camera engine for macOS (`aarch64-apple-darwin` or `x86_64-apple-darwin`)
[macos]
build-rust-macos:
    cargo build --release --lib -p filmic_engine -j 4

# Build the Rust camera engine for Windows (`x86_64-pc-windows-msvc`)
build-rust-windows:
    cargo build --release -p filmic_engine -j 4

# Build the Rust camera engine for Linux (`x86_64-unknown-linux-gnu`)
build-rust-linux:
    cargo build --release -p filmic_engine -j 4

# Build the Rust camera engine for Web (`wasm32-unknown-unknown` + SIMD128 + path remap + `wasm-bindgen` + `wasm-opt`)
[unix]
build-rust-web:
    python3 scripts/dev_tasks.py build-rust-web --jobs 4

[windows]
build-rust-web:
    python scripts/dev_tasks.py build-rust-web --jobs 4

# Build the Flutter camera app (Debug APK; auto-detects connected device ABI or defaults to android-arm64)
[windows]
build TARGET_PLATFORM="":
    cd flutter_app && flutter build apk --debug --no-pub --target-platform {{ if TARGET_PLATFORM == "" { "android-arm64" } else { TARGET_PLATFORM } }}

[unix]
build TARGET_PLATFORM="":
    #!/bin/sh
    set -eu
    TP="{{ TARGET_PLATFORM }}"
    if [ -z "$TP" ]; then
        ABI=$(adb shell getprop ro.product.cpu.abi 2>/dev/null | tr -d '\r\n' || true)
        case "$ABI" in
            x86_64) TP="android-x64" ;;
            *)      TP="android-arm64" ;;
        esac
    fi
    echo "Building Debug APK for target-platform: $TP"
    cd flutter_app && flutter build apk --debug --no-pub --target-platform "$TP"

# Build the Flutter camera app (Debug APK) - alias
build-android TARGET_PLATFORM="": (build TARGET_PLATFORM)

# Build Release APK (auto-detects connected device ABI or defaults to android-arm64)
[windows]
build-release TARGET_PLATFORM="":
    cd flutter_app && flutter build apk --release --target-platform {{ if TARGET_PLATFORM == "" { "android-arm64" } else { TARGET_PLATFORM } }}

[unix]
build-release TARGET_PLATFORM="":
    #!/bin/sh
    set -eu
    TP="{{ TARGET_PLATFORM }}"
    if [ -z "$TP" ]; then
        ABI=$(adb shell getprop ro.product.cpu.abi 2>/dev/null | tr -d '\r\n' || true)
        case "$ABI" in
            x86_64) TP="android-x64" ;;
            *)      TP="android-arm64" ;;
        esac
    fi
    echo "Building Release APK for target-platform: $TP"
    cd flutter_app && flutter build apk --release --target-platform "$TP"

# Build Release APK - alias
build-android-release TARGET_PLATFORM="": (build-release TARGET_PLATFORM)

# Build the Flutter camera app for iOS (Debug, unsigned)
build-ios:
    cd flutter_app && flutter build ios --no-codesign --no-pub

# Build the Flutter camera app for iOS (Release, unsigned)
build-ios-release:
    cd flutter_app && flutter build ios --release --no-codesign --no-pub

# Build and run the Flutter camera app on macOS desktop
run-macos: build-rust
    cd flutter_app && flutter run -d macos

# Build and run the Flutter camera app on Windows desktop
run-windows: build-rust
    cd flutter_app && flutter run -d windows

# Build and run the Flutter camera app on Linux desktop
run-linux: build-rust
    cd flutter_app && flutter run -d linux

# Build the WASM engine and run the Flutter camera app in Google Chrome (Web)
run-web: build-rust-web
    cd flutter_app && flutter run -d chrome

# List connected physical and simulator devices (iOS and Android)
devices:
    @echo "=== Flutter Devices ==="
    @flutter devices || true
    @echo "\n=== iOS Devices (CoreDevice) ==="
    @xcrun devicectl list devices 2>/dev/null || true
    @echo "\n=== Android Devices (adb) ==="
    @adb devices 2>/dev/null || true

# Run the Flutter camera app on a connected iOS device or simulator
run-ios DEVICE="":
    #!/bin/sh
    set -eu
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE=$(xcrun devicectl list devices 2>/dev/null | grep -i "physical" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}" | head -n 1 || true)
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(xcrun simctl list devices 2>/dev/null | grep -E "\(Booted\)" | grep -oE "[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(flutter devices 2>/dev/null | grep -E "(iPhone|iPad|iOS).*ios" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}|[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE="ios"
        fi
    fi
    echo "Running on iOS target: $TARGET_DEVICE"
    cd flutter_app && flutter run -d "$TARGET_DEVICE"

# Build, install, and launch the Release Flutter camera app on a connected iOS device
run-ios-release DEVICE="":
    #!/bin/sh
    set -eu
    IOS_BUNDLE_ID=$(scripts/ios_bundle_id.sh "{{ IOS_APP_ID }}")
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE=$(xcrun devicectl list devices 2>/dev/null | grep -i "physical" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}" | head -n 1 || true)
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(xcrun simctl list devices 2>/dev/null | grep -E "\(Booted\)" | grep -oE "[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(flutter devices 2>/dev/null | grep -E "(iPhone|iPad|iOS).*ios" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}|[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE="ios"
        fi
    fi
    echo "Deploying Release build to iOS target: $TARGET_DEVICE"
    (cd flutter_app && flutter build ios --release)
    if xcrun simctl list devices 2>/dev/null | grep -q "$TARGET_DEVICE"; then
        echo "Installing on iOS Simulator $TARGET_DEVICE..."
        xcrun simctl install "$TARGET_DEVICE" flutter_app/build/ios/iphonesimulator/Runner.app 2>/dev/null || (cd flutter_app && flutter install -d "$TARGET_DEVICE" --release)
        xcrun simctl launch "$TARGET_DEVICE" "$IOS_BUNDLE_ID"
    else
        echo "Installing on iOS physical device $TARGET_DEVICE..."
        if ! xcrun devicectl device install app --device "$TARGET_DEVICE" flutter_app/build/ios/iphoneos/Runner.app 2>/dev/null; then
            echo "devicectl install failed or unassisted, falling back to flutter install..."
            (cd flutter_app && flutter install -d "$TARGET_DEVICE" --release)
        fi
        xcrun devicectl device process launch --device "$TARGET_DEVICE" "$IOS_BUNDLE_ID" 2>/dev/null || (cd flutter_app && flutter run --release -d "$TARGET_DEVICE")
    fi

# Run the Flutter camera app on a connected Android device or emulator
[windows]
run-android DEVICE="":
    cd flutter_app && flutter run -d {{ if DEVICE == "" { "android" } else { DEVICE } }}

[unix]
run-android DEVICE="":
    #!/bin/sh
    set -eu
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE="android"
    fi
    echo "Running on Android target: $TARGET_DEVICE"
    cd flutter_app && flutter run -d "$TARGET_DEVICE"

# Build the Flutter camera app for macOS (Release)
build-macos:
    cd flutter_app && flutter build macos --release --no-pub

# Build the Flutter camera app for Linux desktop (Release)
build-linux: build-rust-linux
    cd flutter_app && flutter build linux --release --no-pub

# Build the Flutter camera app for Windows desktop (Release)
build-windows: build-rust-windows
    cd flutter_app && flutter build windows --release --no-pub

# Build the Flutter camera app for Web (Release, including Rust WASM + wasm-bindgen)
build-web: build-rust-web
    cd flutter_app && flutter build web --release --no-pub --no-wasm-dry-run

# Serve the pre-built Flutter web release with COOP/COEP isolation headers
[windows]
serve-web PORT="8080":
    python scripts/dev_tasks.py serve-web --port {{ PORT }}

[unix]
serve-web PORT="8080":
    python3 scripts/dev_tasks.py serve-web --port {{ PORT }}

# Build and install the debug APK to the connected Android device (preserving app data and permissions)
install-android: build
    adb install -r -d -g {{ APK_PATH }}

# Build and install the release APK to the connected Android device (preserving app data and permissions)
install-android-release: build-release
    adb install -r -d -g {{ RELEASE_APK_PATH }}

# Build and install the debug Flutter camera app on a connected iOS device
install-ios DEVICE="":
    #!/bin/sh
    set -eu
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE=$(xcrun devicectl list devices 2>/dev/null | grep -i "physical" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}" | head -n 1 || true)
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(xcrun simctl list devices 2>/dev/null | grep -E "\(Booted\)" | grep -oE "[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(flutter devices 2>/dev/null | grep -E "(iPhone|iPad|iOS).*ios" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}|[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE="ios"
        fi
    fi
    echo "Building and installing Debug build to iOS target: $TARGET_DEVICE"
    (cd flutter_app && flutter build ios --debug)
    if xcrun simctl list devices 2>/dev/null | grep -q "$TARGET_DEVICE"; then
        xcrun simctl install "$TARGET_DEVICE" flutter_app/build/ios/iphonesimulator/Runner.app 2>/dev/null || (cd flutter_app && flutter install -d "$TARGET_DEVICE" --debug)
    else
        xcrun devicectl device install app --device "$TARGET_DEVICE" flutter_app/build/ios/iphoneos/Runner.app 2>/dev/null || (cd flutter_app && flutter install -d "$TARGET_DEVICE" --debug)
    fi

# Build and install the Release Flutter camera app on a connected iOS device
install-ios-release DEVICE="":
    #!/bin/sh
    set -eu
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE=$(xcrun devicectl list devices 2>/dev/null | grep -i "physical" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}" | head -n 1 || true)
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(xcrun simctl list devices 2>/dev/null | grep -E "\(Booted\)" | grep -oE "[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(flutter devices 2>/dev/null | grep -E "(iPhone|iPad|iOS).*ios" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}|[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE="ios"
        fi
    fi
    echo "Building and installing Release build to iOS target: $TARGET_DEVICE"
    (cd flutter_app && flutter build ios --release)
    if xcrun simctl list devices 2>/dev/null | grep -q "$TARGET_DEVICE"; then
        xcrun simctl install "$TARGET_DEVICE" flutter_app/build/ios/iphonesimulator/Runner.app 2>/dev/null || (cd flutter_app && flutter install -d "$TARGET_DEVICE" --release)
    else
        xcrun devicectl device install app --device "$TARGET_DEVICE" flutter_app/build/ios/iphoneos/Runner.app 2>/dev/null || (cd flutter_app && flutter install -d "$TARGET_DEVICE" --release)
    fi

# Build and install the debug app on the connected device (auto-detects Android or iOS)
install DEVICE="":
    #!/bin/sh
    if [ -n "{{ DEVICE }}" ]; then
        if adb devices 2>/dev/null | grep -v "List" | grep -q "{{ DEVICE }}"; then
            just install-android
        else
            just install-ios "{{ DEVICE }}"
        fi
    elif adb get-state 2>/dev/null | grep -q "device"; then
        just install-android
    else
        just install-ios
    fi

# Grant required runtime permissions (Camera and Audio)
grant-permissions:
    adb shell pm grant {{ APP_ID }} android.permission.CAMERA
    adb shell pm grant {{ APP_ID }} android.permission.RECORD_AUDIO

# Launch the app on the connected Android device
launch-android:
    adb shell am start -n {{ APP_ID }}/{{ MAIN_ACTIVITY }}

# Launch the app on the connected iOS device or simulator
launch-ios DEVICE="":
    #!/bin/sh
    set -eu
    IOS_BUNDLE_ID=$(scripts/ios_bundle_id.sh "{{ IOS_APP_ID }}")
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE=$(xcrun devicectl list devices 2>/dev/null | grep -i "physical" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}" | head -n 1 || true)
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(xcrun simctl list devices 2>/dev/null | grep -E "\(Booted\)" | grep -oE "[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(flutter devices 2>/dev/null | grep -E "(iPhone|iPad|iOS).*ios" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}|[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE="ios"
        fi
    fi
    echo "Launching $IOS_BUNDLE_ID on iOS target: $TARGET_DEVICE"
    if xcrun simctl list devices 2>/dev/null | grep -q "$TARGET_DEVICE"; then
        xcrun simctl launch "$TARGET_DEVICE" "$IOS_BUNDLE_ID"
    else
        xcrun devicectl device process launch --device "$TARGET_DEVICE" "$IOS_BUNDLE_ID" 2>/dev/null || (cd flutter_app && flutter run -d "$TARGET_DEVICE")
    fi

# Launch the app on the connected device (auto-detects Android or iOS)
launch DEVICE="":
    #!/bin/sh
    if [ -n "{{ DEVICE }}" ]; then
        if adb devices 2>/dev/null | grep -v "List" | grep -q "{{ DEVICE }}"; then
            just launch-android
        else
            just launch-ios "{{ DEVICE }}"
        fi
    elif adb get-state 2>/dev/null | grep -q "device"; then
        just launch-android
    else
        just launch-ios
    fi

# Stop the app on the connected Android device
stop-android:
    adb shell am force-stop {{ APP_ID }}

# Stop the app on the connected iOS device or simulator
stop-ios DEVICE="":
    #!/bin/sh
    set -eu
    IOS_BUNDLE_ID=$(scripts/ios_bundle_id.sh "{{ IOS_APP_ID }}")
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE=$(xcrun devicectl list devices 2>/dev/null | grep -i "physical" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}" | head -n 1 || true)
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(xcrun simctl list devices 2>/dev/null | grep -E "\(Booted\)" | grep -oE "[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE="ios"
        fi
    fi
    echo "Stopping $IOS_BUNDLE_ID on iOS target: $TARGET_DEVICE"
    if xcrun simctl list devices 2>/dev/null | grep -q "$TARGET_DEVICE"; then
        xcrun simctl terminate "$TARGET_DEVICE" "$IOS_BUNDLE_ID" 2>/dev/null || true
    fi

# Stop the app on the connected device (auto-detects Android or iOS)
stop DEVICE="":
    #!/bin/sh
    if [ -n "{{ DEVICE }}" ]; then
        if adb devices 2>/dev/null | grep -v "List" | grep -q "{{ DEVICE }}"; then
            just stop-android
        else
            just stop-ios "{{ DEVICE }}"
        fi
    elif adb get-state 2>/dev/null | grep -q "device"; then
        just stop-android
    else
        just stop-ios
    fi

# Restart the app on the connected device (auto-detects Android or iOS)
restart DEVICE="":
    just stop "{{ DEVICE }}"
    just launch "{{ DEVICE }}"

# Build, install, and run the app on the connected device (auto-detects Android or iOS)
run DEVICE="":
    #!/bin/sh
    if [ -n "{{ DEVICE }}" ]; then
        if adb devices 2>/dev/null | grep -v "List" | grep -q "{{ DEVICE }}"; then
            just run-android "{{ DEVICE }}"
        else
            just run-ios "{{ DEVICE }}"
        fi
    elif adb get-state 2>/dev/null | grep -q "device"; then
        just run-android
    else
        just run-ios
    fi

# Follow filtered logcat output for Android devices
logs-android:
    adb logcat -v color -s filmic_engine Filmic VulkanContext RustFilmic FilmicPerfRust RawProcessingService AndroidRuntime System.err

# Follow logs from connected iOS device or simulator
logs-ios DEVICE="":
    #!/bin/sh
    set -eu
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE=$(xcrun devicectl list devices 2>/dev/null | grep -i "physical" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}" | head -n 1 || true)
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(xcrun simctl list devices 2>/dev/null | grep -E "\(Booted\)" | grep -oE "[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(flutter devices 2>/dev/null | grep -E "(iPhone|iPad|iOS).*ios" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}|[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE="ios"
        fi
    fi
    echo "Streaming logs from iOS target: $TARGET_DEVICE"
    cd flutter_app && flutter logs -d "$TARGET_DEVICE"

# Follow logs from the active connected device (auto-detects Android or iOS)
logs DEVICE="":
    #!/bin/sh
    if [ -n "{{ DEVICE }}" ]; then
        if adb devices 2>/dev/null | grep -v "List" | grep -q "{{ DEVICE }}"; then
            adb -s "{{ DEVICE }}" logcat -v color -s filmic_engine Filmic VulkanContext RustFilmic FilmicPerfRust RawProcessingService AndroidRuntime System.err
        else
            just logs-ios "{{ DEVICE }}"
        fi
    elif adb get-state 2>/dev/null | grep -q "device"; then
        just logs-android
    else
        just logs-ios
    fi

# Trigger camera shutter / photo capture on the connected Android device
shutter:
    adb shell input keyevent KEYCODE_VOLUME_DOWN 2>/dev/null || echo "Note: Remote shutter keyevent is currently supported on Android via ADB."

# Capture a screenshot from a connected Android device into captures/
screenshot-android:
    @mkdir -p captures
    adb exec-out screencap -p > "captures/screenshot_android_$(date +%Y%m%d_%H%M%S).png"
    @echo "Saved Android screenshot to captures/"

# Capture a screenshot from a connected iOS device or simulator into captures/
screenshot-ios DEVICE="":
    #!/bin/sh
    set -eu
    mkdir -p captures
    TARGET_DEVICE="{{ DEVICE }}"
    if [ -z "$TARGET_DEVICE" ]; then
        TARGET_DEVICE=$(xcrun devicectl list devices 2>/dev/null | grep -i "physical" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}" | head -n 1 || true)
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(xcrun simctl list devices 2>/dev/null | grep -E "\(Booted\)" | grep -oE "[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
        if [ -z "$TARGET_DEVICE" ]; then
            TARGET_DEVICE=$(flutter devices 2>/dev/null | grep -E "(iPhone|iPad|iOS).*ios" | grep -oE "[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}|[0-9A-Fa-f-]{36}" | head -n 1 || true)
        fi
    fi
    OUT="captures/screenshot_ios_$(date +%Y%m%d_%H%M%S).png"
    if [ -n "$TARGET_DEVICE" ] && xcrun simctl list devices 2>/dev/null | grep -q "$TARGET_DEVICE"; then
        xcrun simctl io "$TARGET_DEVICE" screenshot "$OUT"
    elif [ -n "$TARGET_DEVICE" ]; then
        xcrun devicectl device capture screenshot --device "$TARGET_DEVICE" --destination "$OUT"
    else
        echo "No iOS device or simulator found."
        exit 1
    fi
    echo "Saved iOS screenshot to $OUT"

# Capture a screenshot from the connected device (auto-detects Android or iOS)
screenshot DEVICE="":
    #!/bin/sh
    if [ -n "{{ DEVICE }}" ]; then
        if adb devices 2>/dev/null | grep -v "List" | grep -q "{{ DEVICE }}"; then
            just screenshot-android
        else
            just screenshot-ios "{{ DEVICE }}"
        fi
    elif adb get-state 2>/dev/null | grep -q "device"; then
        just screenshot-android
    else
        just screenshot-ios
    fi

# Pull recent captured photos (JPG/WebP/JXL/DNG) from device into captures/
pull-photos:
    python3 scripts/dev_tasks.py pull-photos

# Clean all build artifacts (Cargo, Gradle, Flutter, Android/NDK, and caches)
clean: clean-cargo clean-gradle clean-flutter clean-artifacts

# Clean Cargo build artifacts
[windows]
clean-cargo:
    cargo clean

[unix]
clean-cargo:
    cargo clean
    rm -rf target core/camera/rust/filmic_engine/target

# Stop running Gradle daemons
[windows]
clean-gradle:
    @if exist flutter_app\android\gradlew.bat (flutter_app\android\gradlew.bat -p flutter_app\android --stop >nul 2>nul) else (echo No Gradle wrapper found.)

[unix]
clean-gradle:
    flutter_app/android/gradlew -p flutter_app/android --stop >/dev/null 2>&1 || true

# Clean Flutter build artifacts and caches
clean-flutter:
    cd flutter_app && flutter clean

# Remove all generated build artifacts, native binaries, and caches
[windows]
clean-artifacts:
    @echo "Artifact cleaning via cargo clean and flutter clean."

[unix]
clean-artifacts:
    find . -name ".git" -prune -o -type d \( -name "build" -o -name ".cxx" -o -name ".externalNativeBuild" -o -name ".gradle" -o -name ".kotlin" -o -name "target" -o -name "captures" -o -name "jniLibs" \) -prune -exec rm -rf {} +
    find . -name ".git" -prune -o -type f \( -name "*.so" -o -name "*.wgsl.processed" -o -name "*.iml" -o -name "diff.jpeg" \) -exec rm -f {} +

# Launch unit tests (Rust, Flutter, Shaders)
test: test-rust test-flutter test-shaders

# Run Flutter unit and widget tests in bounded `< 1 GB` Peak RSS disjoint batches
[windows]
test-flutter *ARGS: build-rust
    python scripts/dev_tasks.py test-flutter -- {{ ARGS }}

[unix]
test-flutter *ARGS: build-rust
    python3 scripts/dev_tasks.py test-flutter -- {{ ARGS }}

# Run Flutter static analyzer (`flutter analyze --no-pub`)
flutter-analyze:
    cd flutter_app && flutter analyze --no-pub

# Run Flutter unit and widget tests (`test-flutter` batched `< 1 GB` Peak RSS alias)
[windows]
flutter-test *ARGS: build-rust
    python scripts/dev_tasks.py test-flutter -- {{ ARGS }}

[unix]
flutter-test *ARGS: build-rust
    python3 scripts/dev_tasks.py test-flutter -- {{ ARGS }}

# Build Flutter Web Studio (`wasm32-unknown-unknown` + `wasm-bindgen --target no-modules` + `flutter build web --release`)
flutter-web: build-web

# Run Rust Clippy linter with `-D warnings`
[windows]
rust-clippy:
    cargo clippy --workspace --all-targets --all-features -j 4 -- -D warnings

[unix]
rust-clippy:
    python3 scripts/dev_tasks.py rust-clippy

# Run Rust unit and integration tests with bounded threads (Release)
[linux]
rust-test:
    cargo test --release --workspace -j 4 -- --test-threads=2

[windows]
rust-test:
    cargo test --release --workspace -j 4 -- --test-threads=2

[macos]
rust-test:
    export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/opt/homebrew/opt/molten-vk/etc/vulkan/icd.d/MoltenVK_icd.json}" && export DYLD_LIBRARY_PATH="${DYLD_LIBRARY_PATH:-/opt/homebrew/lib}" && cargo test --release --workspace -j 4 -- --test-threads=2

# Run the `filmic` command-line darkroom tool
cli *ARGS:
    cargo run --release -p filmic_engine --bin filmic --features cli -- {{ ARGS }}

# Build the standalone `filmic` CLI executable (path-remapped)
[windows]
build-cli:
    python scripts/dev_tasks.py build-rust-cli --jobs 4

[unix]
build-cli:
    python3 scripts/dev_tasks.py build-rust-cli --jobs 4

# Run Android Kotlin Debug & Release unit tests
[windows]
test-kotlin:
    @if exist flutter_app\android\gradlew.bat (flutter_app\android\gradlew.bat -p flutter_app\android --no-daemon :app:testDebugUnitTest :app:testReleaseUnitTest --max-workers=4) else (echo No gradlew.bat found; skipping Kotlin tests.)

[unix]
test-kotlin:
    test -x flutter_app/android/gradlew || (cd flutter_app && flutter build apk --config-only --no-pub)
    flutter_app/android/gradlew -p flutter_app/android --no-daemon :app:testDebugUnitTest :app:testReleaseUnitTest --max-workers=4

# Run Rust unit tests
[linux]
test-rust:
    cargo test --workspace -j 4 -- --test-threads=2

[windows]
test-rust:
    cargo test --workspace -j 4 -- --test-threads=2

# Run static shader validation
[linux]
test-shaders:
    cargo test test_static_shader_validation --lib -p filmic_engine -j 4 -- --test-threads=2

[windows]
test-shaders:
    cargo test test_static_shader_validation --lib -p filmic_engine -j 4 -- --test-threads=2

[macos]
test-shaders:
    export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/opt/homebrew/opt/molten-vk/etc/vulkan/icd.d/MoltenVK_icd.json}" && export DYLD_LIBRARY_PATH="${DYLD_LIBRARY_PATH:-/opt/homebrew/lib}" && cargo test test_static_shader_validation --lib -p filmic_engine -j 4 -- --test-threads=2

# Run Rust unit tests
[macos]
test-rust:
    export VK_ICD_FILENAMES="${VK_ICD_FILENAMES:-/opt/homebrew/opt/molten-vk/etc/vulkan/icd.d/MoltenVK_icd.json}" && export DYLD_LIBRARY_PATH="${DYLD_LIBRARY_PATH:-/opt/homebrew/lib}" && cargo test --workspace -j 4 -- --test-threads=2

# Run instrumentation tests on a connected device
adb-test:
    cd flutter_app && flutter test integration_test

# Run live hardware camera capture & exposure-match integration test on a connected device
# On-device camera + video checks (keeps the app installed so granted permissions persist)
test-device DEVICE="":
    cd flutter_app && flutter test integration_test/live_camera_capture_test.dart integration_test/video_recording_flow_test.dart --no-pub --no-test-assets --no-uninstall {{ if DEVICE == "" { "" } else { "-d " + DEVICE } }}

# Run Rust tests on a connected Android device
test-rust-phone:
    python3 scripts/dev_tasks.py test-rust-phone --test pipeline_test

# Run a specific Rust test on a connected Android device by name
test-rust-phone-name name:
    python3 scripts/dev_tasks.py test-rust-phone --test "{{ name }}"

# Fetch and SHA-256 verify the out-of-tree real-world RAW corpus (`cc0`, `portrait`, or `all`)
raw-corpus-fetch tier="all":
    python3 scripts/raw_corpus.py fetch --tier "{{ tier }}"

# Render multi-stock RAW corpus contact sheets and HTML report into `captures/raw_corpus_report`
raw-corpus-sheet:
    python3 scripts/raw_corpus.py sheet --dir captures/raw_corpus --out captures/raw_corpus_report

# Run the opt-in real-world RAW corpus IQ & GPU/CPU parity test against `captures/raw_corpus`
test-raw-corpus:
    FILMIC_REAL_RAW_CORPUS="{{ justfile_directory() }}/captures/raw_corpus" cargo test -p filmic_engine --release --test real_raw_corpus_test -j 4 -- --nocapture --test-threads=1

# ---- Release Automation ----------------------------------------------------

# Print the current workspace release version from `Cargo.toml`
[group('release')]
release-version:
    @{{ PYTHON }} -B scripts/release.py version

# Verify installed `rustc` satisfies the workspace MSRV in `Cargo.toml`
[group('release')]
check-msrv:
    {{ PYTHON }} -B scripts/release.py check-msrv

# Verify version parity, dual-license mirrors, FRB pins, zero `[patch]`, and crate metadata
[group('release')]
check-versions:
    {{ PYTHON }} -B scripts/release.py check-versions

# Mirror root `LICENSE-MIT` and `LICENSE-APACHE` into all publishable `crates/*`
[group('release')]
sync-licenses:
    {{ PYTHON }} -B scripts/release.py sync-licenses

# Regenerate `flutter_app/assets/licenses/THIRD_PARTY_LICENSES.txt` and enforce permissive-only crates
[group('release')]
generate-licenses:
    {{ PYTHON }} -B scripts/generate_licenses.py

# Verify `flutter_app/assets/licenses/THIRD_PARTY_LICENSES.txt` is up to date and copyleft-free
[group('release')]
licenses-check:
    {{ PYTHON }} -B scripts/generate_licenses.py --self-test
    {{ PYTHON }} -B scripts/generate_licenses.py --check

# Print topological crates.io publish waves (pass `--check-crates-io` to query live registry status)
[group('release')]
release-plan *ARGS:
    {{ PYTHON }} -B scripts/release.py plan {{ ARGS }}

# Bump version across Cargo manifests, `flutter_app/pubspec.yaml`, and lockfiles
[group('release')]
bump NEW_VERSION *ARGS:
    {{ PYTHON }} -B scripts/release.py bump "{{ NEW_VERSION }}" {{ ARGS }}

# Package all publishable crates offline, audit tarballs, and verify unpacked compilation
[group('release')]
publish-dry-run *ARGS:
    {{ PYTHON }} -B scripts/release.py publish-dry-run {{ ARGS }}

# Publish publishable workspace crates to crates.io in topological wave order (resumable, 429-safe)
[group('release')]
publish *ARGS:
    {{ PYTHON }} -B scripts/release.py publish {{ ARGS }}

# Build path-remapped release binaries + WASM + APK (pass `--aab` for Play Store bundle) into `dist/` with SHA-256 sums
[group('release')]
release-artifacts *ARGS:
    {{ PYTHON }} -B scripts/release.py build-artifacts {{ ARGS }}

# Full local pre-release verification gate (hygiene, fmt, clippy, doc, Rust/Kotlin/Flutter tests, unpacked crate check)
[group('release')]
release-check *ARGS:
    {{ PYTHON }} -B scripts/release.py check {{ ARGS }}

# Create annotated git tag `v<version>` from a clean working tree (does not push)
[group('release')]
release-tag *ARGS:
    {{ PYTHON }} -B scripts/release.py tag {{ ARGS }}

# Create annotated git tag `v<version>` (if absent) and push branch + tag to `origin`
[group('release')]
release-push *ARGS:
    {{ PYTHON }} -B scripts/release.py tag --push {{ ARGS }}

# End-to-end release: verify (`release-check`), build `dist/` artifacts, publish crates in wave order, tag & push (pass `--dry-run`, `--skip-publish`, `--skip-push`, `--skip-artifacts`, or `--aab`)
[group('release')]
release *ARGS:
    {{ PYTHON }} -B scripts/release.py release {{ ARGS }}
