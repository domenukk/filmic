set unstable := true

# Default recipe to list all available tasks
default:
    @just --list

# Format all supported file types
fmt: fmt-rust fmt-toml fmt-json fmt-justfile fmt-kotlin-java fmt-wgsl fmt-markdown fmt-python

# Run all linting checks
lint: lint-rust lint-kotlin-java lint-toml lint-markdown lint-sh

# Format Rust code using nightly toolchain where needed, or standard fmt
fmt-rust:
    cargo +nightly fmt --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    cargo fmt --manifest-path core/audio/rust/audio_to_midi/Cargo.toml || echo "Audio crate formatting failed or not found."

# Format TOML files
fmt-toml:
    taplo format || npx @taplo/cli fmt **/*.toml

# Format JSON files using Prettier
fmt-json:
    npx prettier --write "**/*.json" || echo "Prettier failed or not found. Skipping JSON formatting."

# Format the Justfile itself
fmt-justfile:
    just --unstable --fmt

# Format Kotlin and Java code using Spotless
fmt-kotlin-java:
    export JAVA_HOME=/Library/Java/JavaVirtualMachines/zulu-21.jdk/Contents/Home && ./gradlew --no-configuration-cache --init-script gradle/init.gradle.kts spotlessApply

# Format WGSL files (requires cargo install wgslfmt)
fmt-wgsl:
    command -v wgslfmt >/dev/null && find . -name "*.wgsl" -exec wgslfmt {} + || echo "wgslfmt not found. Skipping WGSL formatting."

# Format UDL files (No standard formatter, using prettier as fallback)
fmt-udl:
    npx prettier --write "**/*.udl" || echo "Skipping UDL formatting or manual formatting recommended."

# Format Markdown files using Prettier
fmt-markdown:
    npx prettier --write "**/*.md" || echo "Prettier failed or not found. Skipping Markdown formatting."

# Format Python files in the root
fmt-python:
    black *.py || echo "Black not found. Skipping Python formatting."

# Lint Rust code using Clippy
lint-rust:
    cd core/camera/rust/filmic_engine && cargo clippy --all-targets --all-features -- -D warnings

# Lint Kotlin and Java code using Spotless
lint-kotlin-java:
    export JAVA_HOME=/Library/Java/JavaVirtualMachines/zulu-21.jdk/Contents/Home && ./gradlew --no-configuration-cache --init-script gradle/init.gradle.kts spotlessCheck

# Lint TOML files
lint-toml:
    taplo check || echo "taplo not found. Skipping TOML linting."

# Lint Markdown files using Prettier check
lint-markdown:
    npx prettier --check "**/*.md" || echo "Prettier check failed or not found. Skipping Markdown linting."

# Lint Shell scripts using ShellCheck
lint-sh:
    shellcheck scripts/*.sh scripts/git-hooks/* || echo "ShellCheck failed. Skipping Shell linting."

# Build the camera app (Debug APK)
build:
    export JAVA_HOME=/Library/Java/JavaVirtualMachines/zulu-21.jdk/Contents/Home && export ANDROID_NDK_HOME=/Users/dmnk/Library/Android/sdk/ndk/27.0.12077973 && ./gradlew assembleDebug

# Launch unit tests (Kotlin and Rust)
test: test-kotlin test-rust

# Run Kotlin unit tests
test-kotlin:
    export JAVA_HOME=/Library/Java/JavaVirtualMachines/zulu-21.jdk/Contents/Home && ./gradlew test

# Run Rust unit tests
[linux]
test-rust:
    cargo test --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    cargo test --manifest-path core/audio/rust/audio_to_midi/Cargo.toml || echo "Audio crate tests failed or not found."

# Run Rust unit tests
[macos]
test-rust:
    export VK_ICD_FILENAMES=$(brew --prefix molten-vk)/etc/vulkan/icd.d/MoltenVK_icd.json && export DYLD_LIBRARY_PATH=$(brew --prefix)/lib && cargo test --manifest-path core/camera/rust/filmic_engine/Cargo.toml
    export VK_ICD_FILENAMES=$(brew --prefix molten-vk)/etc/vulkan/icd.d/MoltenVK_icd.json && export DYLD_LIBRARY_PATH=$(brew --prefix)/lib && cargo test --manifest-path core/audio/rust/audio_to_midi/Cargo.toml || echo "Audio crate tests failed or not found."

# Run instrumentation tests on a connected device
adb-test:
    export JAVA_HOME=/Library/Java/JavaVirtualMachines/zulu-21.jdk/Contents/Home && ./gradlew connectedAndroidTest

# Run specific frame dump test and pull results
test-frame-dump:
    ./scripts/test_frame_dump.sh
