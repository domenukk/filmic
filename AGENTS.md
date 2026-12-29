# Engineering Playbook & Agent Instructions (`filmic`)

This document is the binding engineering specification for every contributor — human or AI agent — working in the `filmic` workspace. Its rules apply to every crate, shader, FFI bridge, and Flutter frontend in the repository.

Read `PROJECT.md` and `README.md` alongside this file before touching code. When a rule here conflicts with expediency, **the rule wins**.

---

## 0. The Golden Rules (TL;DR)

1. **Zero warnings, zero `#[allow(...)]`.** Every crate inherits `[lints] workspace = true`. Warnings are errors. If a lint fires, fix the code; in the rare case a lint must be suppressed, use item-scoped `#[expect(lint_name, reason = "...")]` paired with a `// NOLINT:` or `// SAFETY-OF-CAST:` explanation — never `#[allow(...)]`.
2. **Never hardcode values or inline string literals.** Every magic number, threshold, buffer size, workgroup dimension, color-space matrix coefficient, shader key, and user-facing label lives in a named `const` in the crate's `src/constants/mod.rs` (or `AppConstants` / `LayoutConstants` / `FilmicColors` / `StringConstants` in Dart).
3. **Never ignore return values or swallow errors.** `let _ = ...` is banned (`let_underscore = "deny"`). `.ok()`, `.unwrap_or_default()` on fallible I/O, and empty `catch (_) {}` blocks are forbidden. `unwrap()` and `expect()` are denied in library code.
4. **Never use `include!` to stitch hand-written source files.** Use proper `mod` declarations and submodule files (`foo.rs` or `foo/mod.rs`). The only permitted `include!` is for build-script generated artifacts in `OUT_DIR` (such as `filmic_shaders.rs`).
5. **Every GPU kernel has a CPU reference and a parity test.** New or modified `.tmpl.wgsl` shaders must ship with a deterministic Rust CPU reference implementation and a bit/ULP-bounded parity test over edge shapes and exposure extremes.
6. **Zero allocation on hot paths.** Per-frame viewfinder rendering, RAW demosaicing, LUT grading, and scope calculation must not allocate heap memory on the hot loop (`Vec::new`, `Box::new`, `format!`, `String`, `HashMap`, or `vkAllocateMemory` per frame).
7. **Strong types over primitives.** Prefer domain newtypes, `bitflags!`, and exhaustive `enum`s over bare `usize`, `u32`, `bool`, or stringly-typed parameters — in both Rust and Dart/Flutter.
8. **Single Source of Truth (DRY) & Rust Core.** Every concept — color science, film preset catalogs, 3D `.cube` LUT parsing, tone curve evaluation, RAW/DNG decoding & export, Bayer sensor synthesis, and 256-bin RGB/Luma histograms + IRE waveforms + focus peaking — is implemented **once** in `filmic_engine` (Rust). Frontends (`flutter_app/`, Android JNI/Kotlin) are thin presentation shells.
9. **Modular files with a strict `< 1200`-line ceiling.** One primary responsibility per module. All files in the repository (Rust, WGSL, Dart, Kotlin, Markdown) must stay strictly **below 1200 lines** with zero grandfathered exceptions. Split proactively around **400–600 lines**.
10. **Never commit or push without explicit user instruction.** Leave git history untouched unless asked. One-off scratch scripts go in `/tmp`, never in the repo.
11. **Write `.tmpl.wgsl`, never raw `.wgsl`, and use `wgsl-tmpl` exclusively.** Every GPU kernel is authored as a `.tmpl.wgsl` template compiled and reflected at build time (`build.rs`) via `wgsl-tmpl` (`PreCompiledShader`, `test-matrix`, `PRECOMPILED_POINTS`, and generated `@binding` constants). Never inline shader strings in `.rs` files.
12. **Refactor, don't silence.** Structural lints (`clippy::too_many_lines`, `clippy::too_many_arguments`, `clippy::cognitive_complexity`, `clippy::type_complexity`, `clippy::fn_params_excessive_bools`, `clippy::struct_excessive_bools`) are design feedback, not noise. Split long functions into cohesive helpers, bundle related parameters into a typed context/config struct, and replace boolean flags with domain enums.
13. **Minimize `unsafe` and document every invariant.** Prefer safe Rust (`bytemuck::Pod`/`Zeroable`, checked slice indexing, `gpu-compute` safe wrappers) over raw pointers and `transmute`. When `unsafe` is genuinely unavoidable (Vulkan FFI, JNI, `Send`/`Sync` on raw handles), keep the block limited to a single operation and precede it with a `// SAFETY:` comment stating the exact precondition.
14. **Deterministic, hermetic, multi-OS builds & tests.** Every test must pass offline with a fixed RNG seed using synthetic fixtures generated in memory. Never depend on external network calls, wall-clock sleep timing, or machine-specific absolute paths (`/home/...`, `/Users/...`).
15. **Preserve public & FFI contracts and schema backwards compatibility.** `FilmRecipe`, `FilmicApi` (`flutter_rust_bridge`), JNI, and C ABI / WASM signatures are contracts with downstream callers. Wire/config changes must be additive (`#[serde(default)]`) and tested with round-trip serialization tests.
16. **Structured diagnostics (`log` / `tracing`) — never `println!`, `eprintln!`, or `dbg!`.** Library code is completely silent on `stdout`/`stderr`.
17. **Respect host RAM & CPU budgets during builds and tests.** Always check `free -g` and `uptime` before launching heavy jobs, and cap parallelism (`-j 4`, `--test-threads=2`) so the host never OOMs or swaps.
18. **GPU-first execution; never hide broken GPU paths behind silent CPU fallbacks.** Every compute stage (Bayer denoise, Malvar-He-Cutler demosaic, color space / WB, tone curves, HSL, 3D LUT, halation, film grain) runs on the GPU (`gpu-compute` Vulkan / WebGPU). CPU implementations exist as deterministic reference oracles and explicit software fallbacks when no GPU adapter is present — never as a silent catch-all masking a shader compilation or dispatch bug.
19. **Strict compute & execution hierarchy: `.tmpl.wgsl` shader > SIMD (`wide`) > plain Rust > Flutter.** Prefer `.tmpl.wgsl` GPU compute shaders over SIMD (`wide`), prefer SIMD (`wide::f32x4` / `f32x8`) over plain scalar Rust, prefer Rust over Flutter/Dart or Kotlin, keep the code clean, make it work, and test it fully.

---

## 1. Repository Map

```text
filmic/
├── Cargo.toml                             # Workspace root, shared dependencies & strict lint table
├── clippy.toml                            # Workspace-wide Clippy thresholds & test-only relaxations
├── flutter_rust_bridge.yaml               # FRB v2.13.0 codegen configuration
├── core/camera/rust/filmic_engine/        # Pure-Rust camera, RAW darkroom & GPU film grading engine
│   ├── build.rs                           # Compiles & reflects .tmpl.wgsl via wgsl-tmpl
│   ├── src/
│   │   ├── api/                           # FRB Single Source of Truth API (mod.rs, develop_helpers.rs, viewfinder, raw_metadata)
│   │   ├── constants/                     # Engine-wide named constants (dimensions, thresholds, matrices, EMBEDDED_LUT_COUNT = 4)
│   │   ├── recipe/                        # FilmRecipe, ToneCurve, HslOffsets, SplitToning domain models
│   │   ├── presets/                       # 12 film stocks (mod.rs, catalog.rs) & 4 embedded 33³ .cube 3D LUTs
│   │   ├── scopes/                        # 256-bin RGB/Luma histograms, 64-col IRE waveform, focus peaking, OLPF scenes
│   │   ├── alignment/                     # Multi-frame pyramid burst alignment
│   │   ├── gpu_compute_kernels/           # Strongly-typed gpu-compute kernel wrappers & push-constant structs
│   │   ├── gpu_compute_pipeline/          # Multi-stage Vulkan & WebGPU compute pipeline
│   │   ├── color_science/                 # AWB (Gray World / White Patch), color matrices, JPEG encoding
│   │   ├── pipeline/                      # RAW/DNG decode, DNG export & XMP updates (dng/mod.rs, dng/xmp_update.rs), burst merge
│   │   ├── shaders/                       # .tmpl.wgsl compute shaders & build-time reflected bindings
│   │   └── vulkan/                        # Native Vulkan preview & zero-copy Android AHardwareBuffer integration
│   ├── luts/                              # 4 bundled 33³ .cube LUTs (chrome_64, classic_bw, golden_200, m_monochrome)
│   └── tests/                             # Parity, regression, overflow stress, and E2E pipeline tests
└── flutter_app/                           # Cross-platform Flutter pro camera & RAW darkroom studio
    ├── android/app/src/main/kotlin/       # Camera2 HAL (ActiveCameraSession + Lifecycle, FilmicHardwareCameraPlugin + VideoAndLibraryHandler, VideoClipDeveloper + RetrieverFallback)
    ├── ios/Runner/                        # iOS AVFoundation/PhotoKit HAL (FilmicHardwareCameraPlugin + Telemetry + VideoAndLibrary, FilmicVideoRecorder + DevelopAndPoster)
    ├── macos/Runner/                      # macOS AVFoundation/PhotoKit HAL (FilmicMacCameraSession + BoundedExposure, FilmicMacCameraDevices)
    ├── lib/src/
    │   ├── core/constants/                # AppConstants, LayoutConstants, FilmicColors, StringConstants
    │   ├── core/models/                   # Enhanced Dart enums & immutable UI view models
    │   ├── features/viewfinder/           # Pro live viewfinder, manual optics HUD, split-screen compare
    │   ├── features/film_lab/             # 6-tab Film Lab (Emulsions, Tone Curves, HSL, Split Toning, Optics, RAW)
    │   ├── features/darkroom/             # 16-bit DNG darkroom, Trash Bin, Contact Sheet (#17+ lazy preview hydration), burst stacker
    │   ├── features/scopes/               # Real-time RGB/Luma histogram & IRE waveform painter
    │   ├── features/settings/             # Camera settings, capture framing, GPS & monitoring workspace
    │   ├── rust/                          # Generated flutter_rust_bridge bindings (split < 1200 lines)
    │   ├── services/                      # Camera feeds (camera_feed_io + io_camera/camera_feed_io_video_and_library, camera_feed_web + web_camera/camera_feed_web_controls) & roll I/O (capture_roll_payload_io + capture_roll_prune_and_delete_io crash-safe softPruneFrameNegatives + negative.pruned.dng cold-boot recovery)
    │   └── state/                         # FilmicController & part modules (filmic_controller_workspace_and_recipe, filmic_controller_af_and_manual_exposure, filmic_controller_manual_exposure, filmic_controller_roll_hydration)
    └── test/                              # Modular <1200-line widget/unit suites, E2E smoke tests, and 18-screenshot visual tour
```

### Shared External Crates (crates.io)

- `gpu-compute`: Cross-platform Vulkan (`ash`) + WebGPU (`wgpu`) compute abstraction (`ComputeDevice`, `WgpuDevice`, `GpuBuffer`, `Kernel`, `Bindings`, `CommandBatch`).
- `wgsl-tmpl`: Compile-time `.tmpl.wgsl` template engine, `{{#import}}` resolver, Naga AST reflection, `test-matrix` verifier, and SPIR-V / WGSL / GLSL transpiler.
- `tonband`: Pure-Rust audio time-stretching and offline resampling engine (`time-stretch` feature).

---

## 2. Layering & Dependency DAG

Dependencies flow strictly downward:

```text
      ┌─────────────────────────────────────────────────────┐
      │     flutter_app (Dart/Flutter)  &  Android UI       │
      └──────────────────────────┬──────────────────────────┘
                                 │ FFI (flutter_rust_bridge / JNI / C ABI / WASM)
                                 ▼
      ┌─────────────────────────────────────────────────────┐
      │             filmic_engine::api / lib                │
      ├──────────────────────────┬──────────────────────────┤
      │   pipeline / scopes /    │  gpu_compute_pipeline /  │
      │   presets / alignment    │   gpu_compute_kernels    │
      └────────────┬─────────────┴─────────────┬────────────┘
                   │                           │
                   ▼                           ▼
      ┌────────────────────────┐  ┌─────────────────────────┐
      │  recipe / constants /  │  │   shaders (.tmpl.wgsl)  │
      │     color_science      │  │  + wgsl-tmpl + gpu-comp │
      └────────────────────────┘  └─────────────────────────┘
```

### Layering Rules

1. **No upward dependencies.** Lower modules (`recipe`, `constants`, `color_science`, `shaders`) must never import FFI glue (`api`, `jni`, `frb_generated`).
2. **FFI boundary is thin.** `api/`, `jni/`, and `lib.rs` validate inputs, delegate immediately to domain modules (`pipeline`, `scopes`, `presets`, `gpu_compute_pipeline`), and convert errors cleanly into `FilmicError` / `Result<_, String>`.
3. **Zero business logic in Dart or Kotlin.** `flutter_app/lib/` must never compute histograms, evaluate splines, parse `.cube` LUTs, or synthesize Bayer frames in Dart. Every pixel and math operation calls into `filmic_engine` over FRB.

---

## 3. Modularity & Code Organization

### 3.1 When to Split a File

- **Target size:** **150–450 lines** per `.rs` or `.dart` file.
- **Soft ceiling:** **600 lines** — look for natural seams to extract submodules.
- **Hard ceiling:** **Strictly `< 1200` lines** for every file in the repository (including generated FRB files, tests, and shaders). Zero exceptions.

### 3.2 Module Layout Conventions

- Every directory module (`color_science/`, `pipeline/`, `shaders/`, `vulkan/`) has a `mod.rs` that acts as a **table of contents**: module declarations, `pub use` re-exports, and top-level trait/type definitions.
- Keep test suites over ~150 lines in dedicated test submodules (`tests.rs`) or `tests/*.rs` integration tests so production code stays scannable.
- When `flutter_rust_bridge_codegen` emits bindings exceeding 1000 lines, keep them split into `< 1200`-line compilation units:
  - Rust: `frb_generated.rs` + submodule files (`frb_generated_decode.rs`, `frb_generated_encode.rs`) — never via `include!` of hand-maintained files; if codegen emits helper blocks, factor them into proper submodules or scoped items.
  - Dart: `frb_generated.dart` + `part 'frb_generated_sse.dart';` + `part 'frb_generated_dco.dart';`.

---

## 4. Single Source of Truth, DRY & No Hardcoding

### 4.1 Where Constants Live

| Category                                                                                                                                                                                                                                                                                                                                                                                                                                                             | Canonical Location                                                                                            |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| Color matrices (XYZ↔sRGB, XYZ↔Display P3, Rec.709 luma weights `LUMA_R`/`LUMA_G`/`LUMA_B`), bit-depth moduli (`U8_MODULUS = 256`, `U8_MAX_MODULUS = 255`, `U16_MODULUS = 65_536`, `BYTE_TO_U16_SCALE = 257`), channel counts (`RGB_CHANNELS`, `RGBA_CHANNELS`, `CFA_CHANNELS`), embedded LUT count (`EMBEDDED_LUT_COUNT = 4`), container headers (`JPEG_SOI_MARKER`, `JPEG_APP2_MARKER`, `ICC_PROFILE_HEADER`, `TIFF_LE_HEADER`, `TIFF_BE_HEADER`), and tolerances | `core/camera/rust/filmic_engine/src/constants/mod.rs`                                                         |
| Shader binding indices (`BINDING_*`), precompiled SPIR-V/WGSL points (`PRECOMPILED_POINTS`), workgroup sizes                                                                                                                                                                                                                                                                                                                                                         | Generated at build time by `wgsl-tmpl` in `OUT_DIR/filmic_shaders.rs` and re-exported by `src/shaders/mod.rs` |
| Film stock definitions (`presets/mod.rs`, `presets/catalog.rs`, `lut_asset_name: None` for purely parametric stocks), LUT grid resolution (`33`), tone curve LUT size (`64`)                                                                                                                                                                                                                                                                                         | `core/camera/rust/filmic_engine/src/presets/` & `src/recipe/`                                                 |
| Scope bin counts (`256` histogram bins, `64` waveform columns), OLPF weights, procedural scene geometry constants                                                                                                                                                                                                                                                                                                                                                    | `core/camera/rust/filmic_engine/src/scopes/` & `src/constants/`                                               |
| Flutter layout dimensions, paddings, radii, typography sizes, aspect ratios                                                                                                                                                                                                                                                                                                                                                                                          | `flutter_app/lib/src/core/constants/layout_constants.dart`                                                    |
| Flutter color palette & semantic theme tokens                                                                                                                                                                                                                                                                                                                                                                                                                        | `flutter_app/lib/src/core/constants/filmic_colors.dart`                                                       |
| Flutter UI copy, labels, tooltips, and deep-link schemes                                                                                                                                                                                                                                                                                                                                                                                                             | `flutter_app/lib/src/core/constants/string_constants.dart`                                                    |
| Flutter engine configuration, relative library search paths, env-var keys, default preview dimensions                                                                                                                                                                                                                                                                                                                                                                | `flutter_app/lib/src/core/constants/app_constants.dart`                                                       |

### 4.2 What Is Considered Hardcoding (Forbidden in Both Production & Test Code)

- **Bare numeric literals ("magic numbers") in expressions — in both production code AND tests:**
  - Color/luma weights (`0.2126`, `0.7152`, `0.0722`), bit-depth ceilings and moduli (`65536`, `65535`, `65535.0`, `256`, `255`, `255.0`, `257`, `32768`, `128`), buffer/LUT sizes (`33`, `64`, `1024`), hash multipliers (`137`, `97`, `37`, `73`, `17`, `13`), tolerances (`1e-4`, `1e-6`), quality levels (`95`, `90`, `10`), and test image dimensions MUST be named `const` items (imported from `filmic_engine::constants` or declared as module-level `const`s).
  - _Permitted without a named constant:_ mathematical identities `0`, `1`, `2`, `0.0`, `0.5`, `1.0`, `2.0` when used in self-evident arithmetic (e.g., midpoint `(a + b) * 0.5`).
- **Inline string literals** for preset IDs, shader parameter names, error codes, or UI labels scattered across functions or widgets.
- **Machine-specific absolute paths** (`/home/...`, `/Users/...`, `/opt/local/...`) anywhere in source or test files. Always resolve paths relative to `CARGO_MANIFEST_DIR`, `Directory.current`, or an explicit environment variable (`FILMIC_ENGINE_LIB_PATH`, `FLUTTER_ROOT`).

### 4.3 `include!` Is Not a Module System

Using `include!("some_file.rs")` to paste source files into another module is **strictly forbidden** because it defeats `rustfmt`, IDE navigation, and module privacy boundaries.

- **The only permitted `include!` target** is build-script output under `OUT_DIR`: `include!(concat!(env!("OUT_DIR"), "/filmic_shaders.rs"));` (and similar build-script generated artifacts in `OUT_DIR`).

---

## 5. Lints, Warnings & `#[expect]` Policy

### 5.1 Workspace Lint Baseline

Every crate in the workspace must declare:

```toml
[lints]
workspace = true
```

And `[workspace.lints]` in the root `Cargo.toml` enforces `unused_must_use = "deny"`, `let_underscore = "deny"`, `clippy::all = "deny"`, `clippy::pedantic = "deny"`, `clippy::todo = "deny"`, `clippy::unimplemented = "deny"`, `clippy::dbg_macro = "deny"`, and `clippy::undocumented_unsafe_blocks = "deny"`. In addition, `fuzz/Cargo.toml` enforces `unsafe_code = "forbid"`, `clippy::unwrap_used = "deny"`, `clippy::expect_used = "deny"`, and `clippy::panic = "deny"`, while `scripts/lint_hygiene.py` bans `#[allow(...)]`, inner `#![expect(...)]`, `let _ =`, hand-written `include!`, and `#[expect(...)]` on `unwrap_used`, `expect_used`, `panic`, and complexity lints (library code also avoids `.unwrap()`, `.expect()`, `panic!`, `println!`, and `eprintln!`).

### 5.2 `#[allow(...)]` Is Banned

- **Never write `#[allow(...)]` or `#![allow(...)]`** in hand-written code at any scope (crate, module, impl, function, or statement).
  - _Exception for third-party codegen:_ Auto-generated FFI glue (`frb_generated*.rs`) may carry module-scoped suppression for codegen artifacts only where `flutter_rust_bridge` macros require it.
- **Fix the code first.**
  - Unused variable/import/dead code → delete it or wire it into tests.
  - `too_many_arguments` → group related parameters into a domain struct (`DemosaicParams`, `BurstMergeContext`, `ComputeDispatchConfig`).
  - `too_many_lines` → extract logical phases into well-named helper functions.
  - `struct_excessive_bools` / `fn_params_excessive_bools` → use an `enum` or `bitflags!` / packed flags struct.
  - `needless_pass_by_value` → borrow (`&T` / `&[T]`) unless required by an external FFI macro or ABI signature (`#[frb]` / JNI / `extern "C"`).
  - Cast lints (`cast_possible_truncation`, `cast_sign_loss`, `cast_precision_loss`, `cast_possible_wrap`) → prefer `try_from`, `from`, `.clamp(...)`, or lossless conversions where possible.

### 5.3 When Suppression Is Unavoidable: `#[expect(..., reason = "...")]`

In the rare case where a lint is a provable false positive or structurally required by FFI or bounded pixel math:

1. Use **`#[expect(lint_name, reason = "...")]`**, never `#[allow(lint_name)]`. Because `#[expect]` warns as soon as the underlying lint stops firing, stale suppressions cannot accumulate.
2. Attach `#[expect]` to the **narrowest possible item** (the specific expression, statement, or function — never an entire module or file).
3. Include a concrete `reason = "..."` explaining why the operation is sound (e.g., `reason = "clamped to [0.0, 65535.0] on the preceding line"` or `reason = "flutter_rust_bridge requires owned arguments on exported FFI functions"`).
4. **Never** use `#[expect]` to silence `clippy::too_many_lines`, `clippy::too_many_arguments`, `clippy::cognitive_complexity`, `dead_code`, or `unused_must_use`.

### 5.4 Test-Only Relaxations Belong in `clippy.toml`

Do not place `#![allow(clippy::unwrap_used)]` at the top of test files. Workspace-wide test relaxations (`allow-unwrap-in-tests = true`, `allow-expect-in-tests = true`, `allow-panic-in-tests = true`, `allow-indexing-slicing-in-tests = true`) are configured once in the workspace root `clippy.toml`.

---

## 6. Error Handling & No-Panic Discipline

### 6.1 Typed `thiserror` Domains

Every fallible subsystem defines a typed error enum deriving `Debug, thiserror::Error` (`EngineError` in `src/lib.rs` and `CaptureError` in `src/capture/error.rs`). Variants must carry structured context (expected vs. actual buffer sizes, stage name, Vulkan status code, or invalid parameter details).

### 6.2 Forbidden Error Patterns

```rust
// FORBIDDEN — discards the error silently
let _ = write!(buf, "{val}");
let _ = device.wait_idle();
file.flush().ok();

// FORBIDDEN — panics on untrusted input in library code
let header = parse_dng(bytes).unwrap();
let first = slice[0];
```

```rust
// REQUIRED — propagate, handle, or log explicitly
write!(buf, "{val}").map_err(|e| FilmicError::InvalidInput(e.to_string()))?;
if let Err(err) = device.wait_idle() {
    log::warn!("GPU wait_idle failed during teardown: {err}");
}
let first = slice.first().copied().ok_or(FilmicError::InvalidDimensions)?;
```

### 6.3 Poisoned Locks

When acquiring a `Mutex` or `RwLock`, either propagate poisoning via `.map_err(|_| FilmicError::LockPoisoned)?` or recover intentionally via `.unwrap_or_else( PoisonError::into_inner)` when the guarded state remains valid. Never call `.lock().unwrap()` in library code.

---

## 7. Strong Typing Across Every Language

### 7.1 Rust

- **Domain enums over booleans and integers:** Use `WhiteBalanceMode`, `ColorSpace`, `OutputBitDepth`, `SensorCfaPattern`, `ViewfinderScene`, and `FilmPresetId` instead of raw `u8`/`u32`/`bool` codes.
- **Parameter structs over long argument lists:** Functions taking more than 5–6 arguments should accept a dedicated context/config struct (`DemosaicConfig`, `ScopeRenderConfig`, `BurstAlignParams`).
- **`#[must_use]` on pure functions and builders:** Every pure computation, constructor, and builder method should be marked `#[must_use]`.

### 7.2 Dart / Flutter (`flutter_app`)

- **Enhanced `enum`s with `const` properties** for all finite domains (`WorkspaceTab`, `LabSection`, `ExposureOverlayMode`, `AspectGuide`, `SensorPreviewScene`, `FilmPresetCategory`). Never branch on raw strings.
- **Exhaustive `switch` expressions** (Dart 3 pattern matching) with no `default:` catch-alls over enums and sealed classes, so adding a variant is a compile-time error until handled everywhere.
- **Immutable state models** with explicit `copyWith` methods and value equality.
- **Strict analysis:** `flutter analyze` must pass with **0 issues** (`strict-casts: true`, `strict-inference: true`, `strict-raw-types: true`).
- **Calm, understated pro-camera UI:** Avoid nested boxes, loud colored borders, and emoji clutter; use flat divider lists, crisp tabular monospace readouts, and high-contrast cinema darkroom typography.

---

## 8. Performance, Memory & Zero-Allocation Hot Paths

1. **Compute & Execution Hierarchy (`.tmpl.wgsl` > `wide` SIMD > plain Rust > Flutter):**
   - **First choice — `.tmpl.wgsl` GPU compute shaders:** Every pixel and math stage — DNG black/white-level normalization, lens-shading gain maps, Bayer denoising, Malvar-He-Cutler demosaicing, highlight reconstruction, sensor-to-working-space color matrices, tone curves, chrominance-preserving highlight shoulder, HSL, 3D LUTs, halation, grain, and Log (`ACEScct` / `HLG10`) / YUV conversion — belongs in `.tmpl.wgsl` shaders on the GPU.
   - **Second choice — `wide` SIMD in Rust (`wide::f32x4` / `f32x8`):** Mandatory deterministic CPU reference / software fallback kernels (`cpu_reference/`, `pipeline/negative/`, `native_video_bridge/`) and host-side buffer marshaling must use portable `wide` SIMD vectorization rather than scalar loops.
   - **Third choice — plain scalar Rust:** Only for control flow, TIFF/DNG/EXIF header parsing, and scalar FFI orchestration that cannot be expressed in shaders or SIMD.
   - **Never in Flutter/Dart or Kotlin:** Never run pixel math, exposure calibration solvers, luma matching, or color transforms in Flutter/Dart or Kotlin.
2. **Hot-path allocation ban:** Inside per-frame viewfinder rendering, RAW demosaicing, LUT evaluation, and scope computation:
   - Do not allocate temporary `Vec`s per pixel or per scanline; pre-allocate output buffers with `vec![0; total_len]` or `Vec::with_capacity(total_len)` once per frame.
   - Reuse persistent GPU buffers (`FilmicComputePipeline`, `VulkanEngine`) across frames whenever dimensions match.
3. **Parallel CPU paths:** Use `rayon` (`par_chunks_exact_mut`) combined with `wide` SIMD for multi-core CPU reference demosaicing and grading on desktop/mobile when running software comparisons, while keeping per-pixel math branch-light.
4. **Zero-copy FFI transfers:** Pass frame buffers across `flutter_rust_bridge` as `Vec<u8>` (`Uint8List` in Dart) and decode RGBA8 frames directly via `ui.decodeImageFromPixels` without intermediate PNG/JPEG compression on the live viewfinder path.

---

## 9. Shaders & `.tmpl.wgsl` Conventions

1. **All shaders are `.tmpl.wgsl` templates** under `core/camera/rust/filmic_engine/src/shaders/` compiled at build time via `wgsl-tmpl` in `build.rs`.
2. **Every shader declares a complete front-matter header:**
   - `name`, `entry`, `workgroup_size`, `params` (with defaults), `imports`, `requires`, and `test-matrix`.
   - Every point in `test-matrix` is validated through Naga (`wgsl-in` + `spv-out`) at `cargo build` time, catching syntax, type, and layout bugs at compile time.
3. **Zero-allocation precompiled lookup:** `filmic_engine/src/shaders/mod.rs` includes `OUT_DIR/filmic_shaders.rs` generated by `wgsl_tmpl::reflect::codegen::generate_crate_module` and uses `Params::precompiled_for(dialect)` (`Cow::Borrowed`) so known specialization points perform zero heap allocation at runtime.
4. **GLSL / SPIR-V cross-dialect safety:** Because `wgsl-tmpl` GLSL transpilation maps WGSL `select(false_val, true_val, cond)` to `mix`, use explicit `if / else` helper functions in `.tmpl.wgsl` kernels (`select_f32`, `select_vec3`) whenever branching on conditions that must remain bit-exact across WGSL, SPIR-V, and GLSL.
5. **Bounded high-frequency reconstruction:** In Malvar-He-Cutler demosaicing (`demosaic.tmpl.wgsl`), always bound the cross-channel high-frequency gradient correction to the local 3×3 neighborhood range (`[min_n - MHC_OVERSHOOT_LIMIT, max_n + MHC_OVERSHOOT_LIMIT]`) to prevent false-color zipper overshoot on anti-aliased edges.

---

## 10. Testing Discipline & Resource Safety

### 10.1 Host Resource Protection (Mandatory)

Before running `cargo build`, `cargo clippy`, `cargo test`, or `flutter test`:

1. Check `free -g` and `uptime`.
2. Cap Cargo parallelism:
   ```bash
   cargo clippy -p filmic_engine --all-targets -j 4 -- -D warnings
   cargo test -p filmic_engine -j 4 -- --test-threads=2
   ```
   _(Note: if your shell already runs inside a `systemd-run` cgroup wrapper, do not nest `systemd-run --scope` inside it.)_
3. Keep `ash::Entry` cached in a process-wide `OnceLock<ash::Entry>` (`VulkanEngine::load_entry`) so `libvulkan.so.1` is never `dlclose`d while another test thread is initializing Mesa Lavapipe (`WgpuDevice`).

### 10.2 Required Test Coverage

- **Shader & Pipeline Parity Tests:** Every GPU compute stage (`bayer_denoise`, `demosaic`, `color_space`, `film_grade_image`, `film_grain`, `halation`, `lut3d`, `split_toning`) must have deterministic CPU vs. GPU parity tests.
- **DNG Round-Trip Tests:** 8-bit and 16-bit exported DNG files must round-trip cleanly through `inspect_raw_dng_bytes` (with finite, non-`NaN` WB multipliers) and `develop_dng_bytes`.
- **Flutter Widget & Visual Screenshot Tour:** `flutter test` must pass all unit/widget suites plus the 18-stage visual screenshot tour (`flutter_app/test/filmic_screenshots_tour_test.dart`) exercising every workspace, all 6 Film Lab tabs, scopes, zebra/IRE/peaking overlays, darkroom A/B split, and mobile portrait layout.

---

## 11. Workflow & Definition of Done

A change is **not done** until every item below passes with zero warnings and zero errors:

1. `cargo fmt --all -- --check` passes cleanly.
2. `cargo clippy -p filmic_engine --all-targets -j 4 -- -D warnings` passes with **zero warnings**.
3. `cargo test -p filmic_engine -j 4 -- --test-threads=2` passes 100% of unit and integration tests.
4. `flutter analyze` in `flutter_app/` reports **No issues found!**.
5. `flutter test` in `flutter_app/` passes 100% of tests (including the 18-screenshot tour).
6. Every file in the repository is verified to be strictly **< 1200 lines**.
7. Zero `#[allow(...)]` (outside third-party codegen), zero `let _ =`, zero `unwrap()`/`expect()` in library code, zero `include!` of hand-written source files, and zero hardcoded machine paths remain.

---

## 12. Quick Reference: Anti-Patterns vs. Required Patterns

| Anti-Pattern (Banned)                                     | Required Pattern                                                                                               |
| --------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------- |
| `#[allow(clippy::...)]`                                   | Fix the code; or item-scoped `#[expect(clippy::..., reason = "...")]` with `// SAFETY-OF-CAST:` / `// NOLINT:` |
| `#[allow(clippy::too_many_lines)]` / `too_many_arguments` | Extract cohesive helper functions and parameter structs                                                        |
| `let _ = write!(s, ...)` / `.ok()`                        | Propagate error or handle/log explicitly                                                                       |
| `.unwrap()` / `.expect(...)` in `src/` library code       | Return `Result<T, FilmicError>` or handle fallback cleanly                                                     |
| `include!("other_source_file.rs")`                        | `mod other_source_file;`                                                                                       |
| `/home/<user>/...` in source or tests                     | Relative paths from `Directory.current` / `CARGO_MANIFEST_DIR` or env var                                      |
| Raw `.wgsl` strings or manual `@binding(N)` numbers       | `.tmpl.wgsl` compiled via `wgsl-tmpl` + generated `bindings::BINDING_*`                                        |
| `select(a, b, cond)` in `.tmpl.wgsl`                      | Explicit `if (cond) { return b; } else { return a; }` helper                                                   |
| Business logic / pixel math in Dart or Kotlin             | Single Source of Truth in `filmic_engine` (Rust) exposed via FRB                                               |
| Any file `>= 1200` lines                                  | Split proactively at 400–600 lines along domain responsibilities                                               |
