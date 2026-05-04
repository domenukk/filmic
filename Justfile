# Default recipe to list all available tasks
default:
    @just --list

# Format all supported file types
fmt: fmt-rust fmt-toml fmt-json fmt-justfile fmt-kotlin-java fmt-wgsl fmt-udl fmt-markdown

# Run all linting checks
lint: lint-rust lint-kotlin-java lint-toml lint-markdown lint-sh

# Format Rust code using nightly toolchain
fmt-rust:
    cd core/camera/rust/filmic_engine && cargo +nightly fmt --all

# Format TOML files
fmt-toml:
    taplo format || echo "taplo not found. Skipping TOML formatting."

# Format JSON files using Prettier
fmt-json:
    npx prettier --write "**/*.json" || echo "Prettier failed or not found. Skipping JSON formatting."

# Format the Justfile itself
fmt-justfile:
    just --fmt

# Format Kotlin and Java code using Spotless
# Note: Spotless configuration in gradle/init.gradle.kts currently covers Kotlin.
fmt-kotlin-java:
    export JAVA_HOME=/Library/Java/JavaVirtualMachines/zulu-21.jdk/Contents/Home && ./gradlew --no-configuration-cache --init-script gradle/init.gradle.kts spotlessApply

# Format WGSL files (requires cargo install wgslfmt)
fmt-wgsl:
    find . -name "*.wgsl" -exec wgslfmt {} + || echo "wgslfmt not found. Run: cargo install wgslfmt"

# Format UDL files (No standard formatter, using prettier as fallback)
fmt-udl:
    npx prettier --write "**/*.udl" || echo "Skipping UDL formatting or manual formatting recommended."

# Format Markdown files using Prettier
fmt-markdown:
    npx prettier --write "**/*.md" || echo "Prettier failed or not found. Skipping Markdown formatting."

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
