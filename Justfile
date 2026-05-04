# Default recipe
default:
    @just --list

# Format all files in the repo
fmt: fmt-kotlin fmt-rust fmt-python fmt-justfile fmt-json fmt-toml

# Format Kotlin and KTS files using Spotless
fmt-kotlin:
    ./gradlew spotlessApply --init-script gradle/init.gradle.kts

# Format Rust files in core/camera and core/audio, and root tests
fmt-rust:
    cargo fmt --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    cargo fmt --manifest-path core/audio/rust/audio_to_midi/Cargo.toml
    rustfmt test_lut_alloc.rs test_vulkan.rs

# Format Python files in the root
fmt-python:
    black *.py

# Format Justfile
fmt-justfile:
    just --unstable --fmt -f Justfile

# Format JSON files (using prettier via npx)
fmt-json:
    npx prettier --write "**/*.json" || true

# Format TOML files (using taplo via npx)
fmt-toml:
    npx @taplo/cli fmt **/*.toml || true

# Build the camera app (Debug APK)
build:
    ./gradlew assembleDebug

# Launch unit tests (Kotlin and Rust)
test: test-kotlin test-rust

# Run Kotlin unit tests
test-kotlin:
    ./gradlew test

# Run Rust unit tests
test-rust:
    cargo test --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    cargo test --manifest-path core/audio/rust/audio_to_midi/Cargo.toml

# Run instrumentation tests on a connected device
adb-test:
    ./gradlew connectedAndroidTest

# Run specific frame dump test and pull results
test-frame-dump:
    ./scripts/test_frame_dump.sh
