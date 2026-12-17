# How to Contribute

Patches, bug reports, and feature contributions to Filmic are welcome.

## Environment Setup

1. Install Rust (`>= 1.93.1`, plus `wasm32-unknown-unknown` if touching Web/FFI code) and the Flutter SDK.
2. For Android Gradle builds and tests, install OpenJDK 21 and set `JAVA_HOME`.
3. Install `ffmpeg` and `ffprobe` for CLI video transcoding and video metadata-scrubber tests.

## Required Checks Before Opening a Pull Request

```bash
# Repository hygiene, file references, and FRB binding parity
python3 scripts/lint_hygiene.py
python3 scripts/check_references.py
python3 scripts/generate_frb.py --check

# Rust formatting, Clippy (-D warnings), rustdoc, and tests
cargo +nightly fmt --all -- --check
cargo clippy --workspace --all-targets -j 4 -- -D warnings
cargo clippy -p raw-develop --no-default-features --features rayon --all-targets -j 4 -- -D warnings
cargo clippy -p filmic_engine --target wasm32-unknown-unknown --lib -j 4 -- -D warnings
RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps -j 4
cargo test --workspace -j 4 -- --test-threads=2
cargo test --manifest-path fuzz/Cargo.toml -j 4 -- --test-threads=2

# Flutter formatting, static analysis, and batched test suite
(cd flutter_app && dart format --output=none --set-exit-if-changed lib test integration_test && flutter analyze --no-pub)
python3 scripts/dev_tasks.py test-flutter
```

When modifying public Rust FFI items under `core/camera/rust/filmic_engine/src/api/`, regenerate bindings with `python3 scripts/generate_frb.py` and rebuild `target/release/libfilmic_engine.so` before running Flutter tests.

## Code Conventions

- Keep core image, color, codec, metadata, and LUT logic in Rust (`crates/*` or `filmic_engine`); keep Flutter/Dart a thin presentation and HAL layer.
- Do not add lint suppressions (`#[allow(...)]`, `NOLINT`), silent error fallbacks, or files over `1,200` lines.
- Include unit or widget tests verifying every bug fix or new behavior.

## Licensing

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in this repository is dual-licensed under `MIT OR Apache-2.0`, without additional terms or conditions.
