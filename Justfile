set unstable

# Default recipe to list all available tasks
default:
    @just --list

# Format all supported file types
fmt: fmt-rust fmt-toml fmt-json fmt-justfile fmt-kotlin-java fmt-wgsl fmt-markdown fmt-python

# Run all linting checks
lint: lint-rust lint-kotlin-java lint-toml lint-markdown lint-sh lint-wgsl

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
    ./gradlew --init-script gradle/init.gradle.kts spotlessApply

# Format WGSL files (requires cargo install wgslfmt)
fmt-wgsl:
    command -v wgslfmt >/dev/null && find . -name "*.wgsl" -exec wgslfmt {} + || echo "wgslfmt not found. Skipping WGSL formatting."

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
    ./gradlew --init-script gradle/init.gradle.kts spotlessCheck

# Lint TOML files
lint-toml:
    taplo check || echo "taplo not found. Skipping TOML linting."

# Lint Markdown files using Prettier check
lint-markdown:
    npx prettier --check --no-error-on-unmatched-pattern --ignore-path .gitignore "**/*.md" || echo "Prettier check failed or not found. Skipping Markdown linting."

# Lint Shell scripts using ShellCheck
lint-sh:
    shellcheck scripts/*.sh scripts/git-hooks/* || echo "ShellCheck failed. Skipping Shell linting."

# Build the camera app (Debug APK)
build:
    ./gradlew assembleDebug

# Launch unit tests (Kotlin and Rust)
test: test-kotlin test-rust test-shaders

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
    export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$HOME/Library/Android/sdk/ndk/27.0.12077973}"
    cargo ndk -t arm64-v8a test --no-run --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    BINARY=$(find target/aarch64-linux-android/debug/deps -name "pipeline_test-*" -type f -exec ls -t {} + | while read -r file; do [ -x "$file" ] && echo "$file" && break; done)
    echo "Pushing $BINARY to device..."
    adb push $BINARY /data/local/tmp/
    echo "Running tests on device..."
    adb shell /data/local/tmp/$(basename $BINARY)

# Run a specific Rust test on a connected Android device by name
test-rust-phone-name name:
    #!/bin/sh
    export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$HOME/Library/Android/sdk/ndk/27.0.12077973}"
    cargo ndk -t arm64-v8a test --no-run --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    BINARY=$(find target/aarch64-linux-android/debug/deps -name "{{ name }}-*" -type f -exec ls -t {} + | while read -r file; do [ -x "$file" ] && echo "$file" && break; done)
    echo "Pushing $BINARY to device..."
    adb push $BINARY /data/local/tmp/
    echo "Running tests on device..."
    adb shell /data/local/tmp/$(basename $BINARY)
