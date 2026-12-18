<p align="center">
  <img src="flutter_app/assets/icons/filmic_app_icon_rounded.png" alt="Filmic" width="80" height="80">
</p>

<h1 align="center">Filmic</h1>

<p align="center">
  Film camera, RAW darkroom, video grader, and CLI.<br>
  One Rust + Vulkan/WebGPU pipeline across Android, iOS, macOS, Linux, Windows, and Web.
</p>

<p align="center">
  <a href="https://domenukk.github.io/filmic/">Website</a> ·
  <a href="https://domenukk.github.io/filmic/app/">Web Studio</a> ·
  <a href="#quick-start">Quick Start</a> ·
  <a href="#components">Components</a> ·
  <a href="docs/cli.md">CLI</a> ·
  <a href="docs/privacy-scrubbing.md">Privacy</a>
</p>

![Filmic Film Lab grading a RAW photo in Chrome 64](docs/screenshots/web_filmlab_stocks.webp)

| Video Timeline, Trim & Speed | Built-in Film Stocks |
| :---: | :---: |
| ![Video timeline with trim, speed presets, and tone curve](docs/screenshots/web_video_editor.webp) | ![Comparison contact sheet of six built-in Filmic film stocks](docs/screenshots/stocks_contact_sheet.jpg) |

<p align="center"><sub>Sample photo: <a href="https://raw.pixls.us/">raw.pixls.us</a> <a href="https://raw.pixls.us/getfile.php/1955/nice/Ricoh%20-%20GR%20II%20-%2012bit%20%283%3A2%29.DNG">sample #1955</a> (<a href="https://creativecommons.org/publicdomain/zero/1.0/">CC0 1.0</a> public domain, 12-bit APS-C DNG), developed with <code>filmic --strip-metadata</code>.</sub></p>

## Features

One deterministic `Linear Rec.2020` engine shared across mobile, desktop, browser, and CLI so captures, interactive edits, and batch exports match everywhere.

- **Camera**: Live GPU viewfinder (Camera2/Vulkan, AVFoundation, V4L2, WebGPU), manual exposure, AF tracking, and real-time scopes (histogram, waveform, vectorscope, parade, peaking, zebras, false color).
- **RAW Darkroom & Grading**: Bayer, Quad-Bayer, X-Trans, and DNG 1.4–1.7 development; burst/HDR merge; ISO 21496-1 HDR gain maps; `AgX`/`ACES`/`Sigmoid`/`Reinhard` tonemapping; tone & `OKLCH` curves; color wheels; local masks; perspective correction; spot heal; `.cube` LUTs; and 12 built-in film stocks (`filmic preset list`).
- **Video & Audio**: Record, import (`.mp4`, `.mov`, `.m4v`, `.webm`), trim, reframe, keyframe grades, and export 8-bit SDR or 10-bit Log (`ACEScct`, `HLG10`, `Apple Log`) with pitch-preserving audio time-stretching (`0.25×–4.0×` via `tonband` on every platform).
- **Frames & Privacy**: Resolution-independent photo borders with embedded `.filmic` XMP recipes, plus a fail-closed, allowlist-based metadata scrubber for images and streaming video ([`docs/privacy-scrubbing.md`](docs/privacy-scrubbing.md)).
- **CLI**: Standalone `filmic` binary for single-file, batch, burst, and video development ([`docs/cli.md`](docs/cli.md)).

## Quick Start

```bash
# CLI
just build-cli
./target/release/filmic develop photo.dng -p chrome-64 --strip-metadata -o out.jxl
./target/release/filmic batch ./raw_roll -o ./developed -p golden-200 -j 4
./target/release/filmic video develop clip.mp4 -o out.mp4 -p tungsten-800t --speed 0.5 --strip-metadata

# Web Studio (WASM + Flutter Web)
just build-web && just serve-web

# Android (requires JDK 21 in JAVA_HOME)
just build-android
```

Requires Rust `>= 1.93.1`, Flutter SDK, OpenJDK 21 (Android), and `ffmpeg`/`ffprobe` (CLI video). Run `just lint` and `just test` to verify changes (see [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md)).

## Components

Built on [`filmic_engine`](core/camera/rust/filmic_engine/README.md) (core engine, FRB/JNI/C-ABI/WASM bindings, Vulkan preview, `filmic` CLI), [`flutter_app`](flutter_app/README.md) (Flutter UI + platform shells), and nine `#![forbid(unsafe_code)]`, `#![deny(missing_docs)]` crates under `crates/`.

<details>
<summary>Workspace crates & tools</summary>

| Component | Purpose |
| --- | --- |
| [`dng-io`](crates/dng-io/README.md) | DNG 1.4–1.7 I/O, MIPI `RAW10`/`12`/`16`, Deflate, opcodes, `CAT16` calibration |
| [`raw-develop`](crates/raw-develop/README.md) | Demosaicing, highlight reconstruction, auto CA, wavelet denoise, burst/HDR merge |
| [`lens-optics`](crates/lens-optics/README.md) | Moiré suppression, defringe, diffusion, dehaze, graduated ND, distortion crop |
| [`cube-lut`](crates/cube-lut/README.md) | `.cube` 1D/3D LUT parsing, writing, resampling, tetrahedral & PCHIP evaluation |
| [`img-codecs`](crates/img-codecs/README.md) | SIMD `JPEG`, `WebP`, `JPEG XL`, `PNG`, `TIFF`, `BMP`, ICC profiles, metadata stamping |
| [`gainmap-iso`](crates/gainmap-iso/README.md) | ISO/TS 21496-1 HDR gain maps for `JPEG` and `JPEG XL` |
| [`img-meta`](crates/img-meta/README.md) | Zero-decode header inspection and fail-closed metadata scrubbing |
| [`yuv-log`](crates/yuv-log/README.md) | SIMD YUV/BGRA conversion and 10-bit cinema log curves (`ACEScct`, `HLG10`, `Apple Log`) |
| [`camera-metering`](crates/camera-metering/README.md) | Histograms, waveform, vectorscope, RGB parade, spot meter, AWB, focus peaking |
| [`filmic-fuzz`](fuzz/README.md) | LibAFL + Nautilus fuzzing suite for parsers, codecs, and scrubber invariants |

</details>

## Docs & License

- [`PROJECT.md`](PROJECT.md) · [`docs/cli.md`](docs/cli.md) · [`docs/privacy-scrubbing.md`](docs/privacy-scrubbing.md) · [`docs/CONTRIBUTING.md`](docs/CONTRIBUTING.md) · [`docs/code-of-conduct.md`](docs/code-of-conduct.md) · [Pages workflow](.github/workflows/PagesWorkflow.yaml) · [Release workflow](.github/workflows/ReleaseWorkflow.yaml)
- Release automation: `just release-check`, `just publish-dry-run`, `just publish`, `just release-artifacts`, and `just release`.
- Dual-licensed under [`MIT`](LICENSE-MIT) OR [`Apache-2.0`](LICENSE-APACHE). Bundled `.cube` LUTs and `Roboto` / `Roboto Mono` fonts are `Apache-2.0`. App icons are original project artwork; all screenshots under `docs/screenshots/` use the public-domain [raw.pixls.us](https://raw.pixls.us/) [sample #1955](https://raw.pixls.us/getfile.php/1955/nice/Ricoh%20-%20GR%20II%20-%2012bit%20%283%3A2%29.DNG) ([CC0 1.0](https://creativecommons.org/publicdomain/zero/1.0/)).
