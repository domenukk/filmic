# Filmic Autonomous Implementation & Optimization Loop Directive (`LOOP.md`)

## Directive

```text
/goal implement TODO.md fully. Keep PROJECT.md, docs/design/*.md (shooting_experience.md, pro_camera_refinement.md), and AGENTS.md in mind at all times. DO NOT do the work yourself! Spawn subagents, you are just the overseer.

Do as follows:
0) On startup or resume, run the `[/]` Liveness & Stall Safeguard: inspect all items currently marked `[/]` in `TODO.md` against `manage_subagents list` and subagent transcript timestamps (`~/.gemini/jetski/brain/<conv_id>/.system_generated/logs/transcript.jsonl`). If an owning subagent is actively running (< 5 min since last step), leave its `[/]` item untouched. If the subagent is dead, errored, throttled, or stalled, inspect disk state: if its code is complete on disk, route directly to an adversarial auditor (`todo_verifier`); otherwise kill the dead subagent husk (`manage_subagents kill`), revert or re-claim the `[/]` item, and assign it to a fresh worker (`todo_worker`).
1) Spawn subagents or resume existing ones in concurrent batches (5+ workers concurrently across disjoint file domains), and assign `[ ]` TODO entries to them. Immediately upon claiming or starting an item, the worker (or supervisor) MUST mark the item `[/]` in `TODO.md` (with worker role/ID and exclusive file ownership) so no two subagents or concurrent sessions ever fight over the same item or file. Workers must write clean, DRY, strongly typed, and fully optimized code: Single Source of Truth in `filmic_engine` (Rust) exposed via `flutter_rust_bridge` (FRB) / UniFFI / JNI to thin `flutter_app` (Dart) and native (Swift/Kotlin) shells, everything on the GPU where possible using `gpu-compute` (Vulkan/WebGPU/Metal) + `.tmpl.wgsl` (`wgsl-tmpl`), and parallel/vectorized CPU reference paths (`rayon`) with deterministic parity tests.
2) After the subagents consider themselves done, spawn adversarial subagents (`todo_verifier`) that rigorously audit the code. The adversarial audit MUST enforce brutal honesty: reject any fabricated data, unmeasured claims, stubbed/hardcoded functions, business logic or pixel math leaked into Dart/Kotlin/Swift, duplications, missing types, ignored returns, and suboptimal formatting or hot-path allocations. Only adversarial subagents can mark `[x]` done. If any check fails, revert to `[ ]` and document concrete blockers.
3) After a phase or wave of `[x]` items is completed, spawn a Re-Verification & Condensation auditor (`todo_condenser` / `todo_verifier`) that double-checks every `[x]` item yet again (verifying symbol existence via `grep -rn`, production call-site wiring across Rust/FRB/Dart/Swift/Kotlin, and passing tests). If any `[x]` item lacks tests, fails a gate, or regressed, immediately de-`[x]` it back to `[ ]` with concrete blockers! Once verified 100% green and tested, condense the completed `[x]` items in `TODO.md` into a concise, high-signal summary block citing the verified modules, symbols, and test targets.
4) When all tracked items reach `[x]` (or at major milestone boundaries), spawn critical-review subagents (`todo_explorer` / `todo_verifier`) to inspect the codebase against `PROJECT.md`, `docs/design/shooting_experience.md`, `docs/design/pro_camera_refinement.md`, and `AGENTS.md` to spot: (a) missing pieces or untracked design gaps, (b) stale/dead/orphaned code, (c) unimplemented or unwired functions across FFI/platform channels, (d) missing realistic tests or GPU/CPU parity tests, or (e) `[x]` todos that were not actually done properly. Uncheck any faulty `[x]` back to `[ ]`, append newly discovered actionable `[ ]` items to `TODO.md` (strictly within the project's existing scope), and continue the loop (Steps 0 – 4) until the critical sweep finds zero remaining issues!

Finally, test everything across Rust (`filmic_engine`), WGSL shaders, Flutter (`flutter_app`), and native host targets.

CRITICAL RESOURCE DIRECTIVES:
- HOST LOAD: Always check system load (`uptime`, `sysctl -n hw.ncpu` / `nproc`, `free -g` / `vm_stat`) before running builds, tests, or spawning subagents. Other agents and heavy background workloads run concurrently on shared hosts. Serialize Cargo builds/tests (`flock /tmp/jetski-build.lock cargo ...` where `flock` is available) and cap concurrency (`cargo build -j 4`, `cargo test -p filmic_engine -j 4 -- --test-threads=2`, `flutter test --concurrency=2`) or pause briefly for load spikes to subside.
- MEMORY: Never write or run tests that use excessive RAM (>1 GB peak RSS is NEVER allowed for standard test suites!). Before running any tests, all subagents must verify memory footprints in code (especially 48 MP DNG tiling and burst buffers). Heavy tests must run serially (`--test-threads=1`) only when actively monitoring host RAM.
- DISK SPACE: Monitor available host disk space (`df -h .`) and `target/` + `flutter_app/build/` directory sizes. Run `cargo clean` (or `just clean-cargo`) periodically between milestone steps and after heavy build/test cycles whenever `target/` swells or host free space drops below ~25 GB.
- SUBAGENT BATCHING: Scale subagent concurrency to 5+ workers across strictly disjoint, non-overlapping file domains to maximize throughput without file or build cache lock contention.
```

---

## Protocol & Rules

### 1. Role Division

- **Supervisor (Overseer)**: Coordinates workstreams, runs the `[/]` Liveness & Stall Safeguard on resume, assigns exclusive file ownership across Rust (`core/camera/rust/filmic_engine/`), Flutter (`flutter_app/`), and native bridges (`flutter_app/ios/`, `flutter_app/android/`, `app/`), enforces repository rules, monitors host resources (RAM, CPU load, and disk space), runs `cargo clean` between milestones, and schedules adversarial verification and `TODO.md` condensation. Never implements code directly.
- **Worker Subagents (`todo_worker`)**: Claim assigned `[ ]` items from `TODO.md` by marking them `[/]` immediately (`- [/] **Item** <!-- claimed: <role>, files: <paths> -->`) so no other worker fights over them. Keep modules small (target 150–450 lines, soft ceiling 600 lines, strictly `< 1200` lines), strictly zero `#[allow(...)]`, zero inline string literals or magic numbers, zero unhandled errors/panics, Single Source of Truth in `filmic_engine` (Rust), and real GPU (`gpu-compute` + `.tmpl.wgsl`) + parallel CPU reference execution paths (no stubs, mocks, or silent CPU fallbacks hiding broken shaders).
- **Adversarial Auditors (`todo_verifier`)**: Audits worker implementations with brutal honesty (`AGENTS.md` §0–§12). Operates from the premise that the worker took shortcuts until proven otherwise. Inspects actual function bodies across Rust, WGSL, Dart, Swift, and Kotlin, ensures no discarded parameters, tests GPU execution and CPU parity paths, and enforces layering and lint gates. Systematically audits and rejects:
  - **Fabricated data & unmeasured claims**: any fps, shutter latency, memory, or benchmark stats not generated by real execution, or synthetic test scenes substituted for live camera feeds.
  - **Stubs, mocks, and hardcoded returns**: fake test passes, empty functions, mocked FFI/channel execution paths, or silent fallback paths masking GPU/decoder bugs.
  - **Single Source of Truth & DRY violations**: business logic, color science, histogram/waveform math, spline evaluation, LUT parsing, or Bayer synthesis duplicated in Dart, Swift, or Kotlin instead of living once in `filmic_engine` (Rust).
  - **Missing types**: loose primitives (`u32`, `usize`, `bool`, raw strings) instead of domain newtypes and exhaustive enums in both Rust (`WhiteBalanceMode`, `ColorSpace`, `OutputBitDepth`, `SensorCfaPattern`, `MonoContrastFilter`) and Dart (`CameraFeedSourceMode`, `WorkspaceTab`, `LabSection`, `CaptureMode`, `RecordingState`, `CapturedNegative`, `RollItem`).
  - **Discarded returns & swallowed errors**: `let _ = ...`, `.map(|_| ())`, `.ok()`, `.unwrap_or_default()` on fallible I/O, `.unwrap()`/`.expect()` in library code, unguarded third-party C/Rust decoder panics (`rawloader`), or empty `catch (_) {}` blocks in Dart/Swift/Kotlin.
  - **Suboptimal code & hot-path allocations**: per-frame heap allocations (`Vec::new`, `Box::new`, `format!`, `String`, `vkAllocateMemory` per frame) inside viewfinder rendering, RAW demosaicing, LUT grading, or scope computation; intermediate PNG/JPEG re-encoding on live preview paths instead of zero-copy buffers/textures; or `write!(f, "{CONST}")` instead of `f.write_str(...)`.
    Only the adversarial auditor can promote an item to `[x]`, or revert it to `[ ]` with concrete remediation notes.
- **Re-Verification & Condensation Auditors (`todo_condenser`)**: Re-audits `[x]` items after waves complete to ensure no concurrent edit or refactor broke or disconnected them and that every `[x]` item has a passing test. If any check fails, de-`[x]`s the item back to `[ ]`. Once confirmed 100% green, condenses verbose `[x]` sub-bullets into compact, single-line verified records (`- [x] **Feature (`path/to/mod.rs`)**: Verified symbols `A`, `B` via `test_name` (exit 0)`).

---

### 1.1 `[/]` Claiming, Resume Safeguard & `[x]` Condensation Protocol

1. **Atomic `[/]` Claiming (No Subagent Contention)**:
   - Before any `todo_worker` edits source files, its assigned `[ ]` entries in `TODO.md` MUST be transitioned to `[/]` with an ownership marker (`<!-- claimed: worker-id, files: core/camera/rust/filmic_engine/src/foo.rs, flutter_app/lib/src/bar.dart -->`).
   - Two active subagents in the same wave must NEVER share ownership of the same source file (including shared coordinator files like `api/mod.rs`, `filmic_controller.dart`, or `FilmicHardwareCameraPlugin.swift`).
2. **Resume & Stall Safeguard (`[/]` Health Check)**:
   - Whenever the Supervisor starts or resumes a turn, it MUST inspect every `[/]` entry in `TODO.md`:
     1. Run `manage_subagents` (`Action: "list"`) to check active subagent states (`running`, `idle`, `errored`, `canceling`).
     2. Check the last step timestamp in `~/.gemini/jetski/brain/<conv_id>/.system_generated/logs/transcript.jsonl` for any subagent holding a `[/]` lock.
     3. **Active (`running`, mtime < 5 min)**: Keep `[/]` locked and wait for notification.
     4. **Stalled / Errored / Dead (429 throttle, prefill queue preemption, or server restart)**:
        - Immediately run `manage_subagents` (`Action: "kill"`) on the dead/errored subagent ID to free model quota slots.
        - Inspect the owned files on disk (`wc -l`, `git status --porcelain`): if the worker finished writing the implementation before dying, hand the `[/]` item directly to `todo_verifier`. If the implementation is incomplete, re-issue the full brief to a replacement `todo_worker` (or revert `[/]` to `[ ]`).
3. **Double-Check & Condense Done `[x]` Items (Or De-`[x]` on Failure)**:
   - A `[x]` checkbox in a shared tree is never trusted blindly. Before condensing a completed section of `TODO.md`:
     1. Re-run `grep -rn` on every claimed symbol and its production call site across `core/camera/rust/filmic_engine/src/` and `flutter_app/lib/src/`.
     2. Re-run the Rust and/or Flutter test target covering each `[x]` item.
     3. **De-`[x]` Rule**: If any symbol is missing, disconnected from production, contains `#[allow(...)]`/`.ok()`/`let _ =`, violates `< 1200` lines, or lacks a passing test, **immediately demote `[x]` -> `[ ]`** and append a `REGRESSION BLOCKER:` note.
     4. **Condensation Rule**: If all checks pass, collapse verbose multi-line sub-checklists and intermediate audit prose into a single crisp `[x]` line per deliverable (`- [x] **<Feature>** (\`<file>\`): Verified \`<symbols>\` & \`<test_target>\` (0 warnings, RSS < 1 GB)`).

---

### 2. Mandatory Rules (from `AGENTS.md` & `PROJECT.md`)

1. **Zero `#[allow(...)]`**: At any scope in hand-written code. Item-scoped `#[expect(lint_name, reason = "...")]` paired with `// NOLINT:` or `// SAFETY-OF-CAST:` only when mechanically unavoidable. Never use `#[expect]` to silence `too_many_lines`, `too_many_arguments`, `cognitive_complexity`, `dead_code`, or `unused_must_use`.
2. **Single Source of Truth in Rust & Zero Hardcoding**:
   - All color science, film presets, `.cube` 3D LUT parsing, tetrahedral interpolation, tone curves, Bayer demosaicing, burst alignment, DNG/EXIF/XMP I/O, lens routing, orientation hysteresis, and 256-bin histograms / IRE waveforms / focus peaking live **once** in `core/camera/rust/filmic_engine`.
   - `flutter_app/` (Dart) and native camera plugins (Swift/Kotlin) are thin UI and hardware-capture shells.
   - All numeric constants, matrices, moduli, and tolerances live in `core/camera/rust/filmic_engine/src/constants.rs`; all Dart layout/color/string/app tokens live in `flutter_app/lib/src/core/constants/{layout_constants,filmic_colors,string_constants,app_constants}.dart`. Zero machine-specific paths (`/Users/...`, `/home/...`, `/tmp/jetski/filmic_*`).
3. **Zero unwraps/panics in library code & NEVER ignore returns**: Strongly typed `FilmicError` (`thiserror`). Never use `let _ = ...` (`let_underscore = "deny"`), `.map(|_| ())`, `.ok()`, or empty `catch (_) {}` to discard return values or errors. Wrap third-party C/Rust decoders that may panic on malformed sensor streams (e.g., `rawloader::decode`) in `std::panic::catch_unwind` and return a typed error or fallback parser. In tests, assert on return values explicitly.
4. **Strong typing & domain models across Rust and Dart**:
   - **Rust**: Domain enums and parameter structs (`DemosaicConfig`, `ScopeRenderConfig`, `FramingSpec`, `LensRoute`, `RollCharacter`) over bare primitives or 6+ loose arguments. `#[must_use]` on all pure functions, constructors, and builders.
   - **Dart**: Enhanced `enum`s with `const` properties and sealed classes (`CapturedNegative`, `RecordingState`, `RollItem`) with exhaustive `switch` expressions (no `default:` catch-alls on enums/sealed types) and immutable state models with `copyWith`.
5. **Shaders via `wgsl-tmpl` (`.tmpl.wgsl`) & GPU/CPU Parity**:
   - Write `.tmpl.wgsl` templates under `core/camera/rust/filmic_engine/src/shaders/` compiled and reflected at build time via `wgsl-tmpl` (`PreCompiledShader`, `test-matrix`, `PRECOMPILED_POINTS`, generated `bindings::BINDING_*`). Never inline raw WGSL strings or hardcode `@binding(N)`.
   - Use explicit `if / else` helpers (`select_f32`, `select_vec3`) instead of WGSL `select()` for bit-exact SPIR-V/WGSL/GLSL behavior.
   - Every GPU compute kernel must ship with a deterministic Rust CPU reference implementation (`cpu_reference.rs`) and a bit/ULP-bounded parity test.
6. **Zero hot-path allocations & zero-copy media transport**:
   - No heap allocations (`Vec::new`, `Box::new`, `format!`, `String`, `HashMap`, `vkAllocateMemory`) per frame inside viewfinder rendering, demosaicing, LUT grading, or scope calculation. Reuse persistent GPU buffers (`FilmicComputePipeline`, `VulkanEngine`).
   - Full-resolution RAW/DNG and JPEG captures pass across native/FFI boundaries as file paths or native hardware handles (`SurfaceProducer`, `CVPixelBuffer`, `AHardwareBuffer`) — never copy multi-megabyte RAW byte arrays through Dart heap memory.
7. **Strict `< 1200`-line file ceiling & no `include!`**:
   - Every file in the repository (Rust, WGSL, Dart, Swift, Kotlin, Markdown) must stay strictly **below 1200 lines** (split proactively at 400–600 lines).
   - Never use `include!("some_file.rs")` on hand-written files; only `OUT_DIR` build-script outputs (`filmic_shaders.rs`, UniFFI scaffolding) may use `include!`.
8. **Calm, minimalist Leica/Fuji pro-camera UI**:
   - High-contrast tabular monospace readouts (`1/250 · f/2.8 · ISO 400`), authentic tactile controls (knurled aluminium shutter release, physical dial detents), zero `RenderFlex` overflows, zero random nested boxes or micro-text clutter, and minimum 44×44 pt touch targets.
9. **Host load, RAM & Disk limits**: Check `uptime` and free memory before heavy jobs; cap Cargo (`-j 4`, `--test-threads=2`) and Flutter (`--concurrency=2`); keep test peak RSS `< 1 GB`; scale subagent concurrency to 5+ workers across strictly disjoint domains; monitor `df -h .` and run `cargo clean` periodically.
10. **Be brutally honest — ZERO FABRICATED DATA**: Never mark completed unless end-to-end verified on real execution graphs. Strictly zero fabricated, hallucinated, or projected metrics (fps, ms latency, RSS, EV/delta-E), zero fake golden data or dummy hardcoded test passes, and never substitute synthetic calibration scenes for live camera streams in production mode.

---

### 3. Adversarial Audit Gate (Mandatory Checklist Before Promoting to `[x]`)

Before any TODO item is marked `[x]`, the adversarial auditor MUST review the diff and verify every gate:

1. **Gate 1: Brutal Honesty & Zero Fabricated Data**
   - **Are any metrics or benchmark claims unverified?** Reject any projected, estimated, or invented frame rates, shutter latencies, or memory figures. All numbers must be accompanied by the exact command that measured them and the raw terminal output.
   - **Are test fixtures or assertions asserting on hardcoded fake data?** Reject tests that mock outputs or assert on pre-cooked literals instead of running the actual Rust/GPU/Flutter pipeline.
   - **Are capability claims completely accurate?** Reject claims of "GPU grading" when shaders are not dispatched, or claims of "live camera stream" when `calibrationBench` synthetic scenes are silently substituted.
2. **Gate 2: No Stubs, Mocks, or Disconnected Code**
   - **Is any function a stub or mock?** Reject `todo!()`, `unimplemented!()`, dummy return values, or functions with unused/discarded parameters (`_param`).
   - **Is the code wired into the real execution graph?** Verify that call sites actually reach the new implementation across `filmic_engine` -> FRB (`api/`) -> `FilmicStudioController` -> Flutter widget / native `MethodChannel` (`FilmicHardwareCameraPlugin.swift` / `FilmicHardwareCameraPlugin.kt`).
   - **Does every GPU kernel ship a deterministic CPU reference and parity test?**
3. **Gate 3: Single Source of Truth & DRY Audit**
   - **Did any pixel math or domain logic leak into Dart, Swift, or Kotlin?** Reject any color matrix math,WB gain calculation, LUT trilinear/tetrahedral interpolation, histogram/waveform binning, or orientation hysteresis implemented outside `filmic_engine`.
   - **Is there duplicate logic or magic numbers?** Verify that constants live in `constants.rs` or `lib/src/core/constants/*.dart` and are not copy-pasted across modules or tests.
4. **Gate 4: Typing & Domain Modeling Audit**
   - **Are identifiers and states strongly typed?** Reject bare primitives (`u32`, `usize`, `bool`, `String`) where domain enums, newtypes, or sealed classes belong.
   - **Are Dart switches exhaustive?** Reject `default:` branches on enums or sealed classes in `flutter_app/lib/`.
   - **Are parameter lists cohesive?** Reject 6+ loose arguments; enforce dedicated parameter structs.
   - **Are query methods annotated?** Enforce `#[must_use]` on Rust constructors, getters, and pure transforms.
5. **Gate 5: Return Value, Panic Safety & Error Audit**
   - **Are there any discarded return values?** Reject any `let _ = ...`, `let _val = ...`, `.map(|_| ())`, `.ok()`, `.unwrap()`, `.expect()`, or silent `catch (_) {}` handlers.
   - **Are third-party decoders and native calls panic/crash-safe?** Verify `catch_unwind` around `rawloader` and non-blocking main-thread initialization on iOS/Android.
   - **Are test return values properly validated?** Enforce explicit assertions on all fallible operations in tests.
6. **Gate 6: Optimization, Hot-Path Allocation & File Size Audit**
   - **Is the hot path zero-allocation?** Reject `.to_vec()`, `.clone()`, `Vec::new()`, or `format!()` inside per-frame viewfinder, demosaic, LUT, or scope loops.
   - **Is string formatting optimal?** Reject `write!(f, "{CONST}")` or `write!(f, "{}", static_str)` in `Display` and string serialization; enforce `f.write_str(...)`.
   - **Are all touched files strictly `< 1200` lines with zero `include!` of source files?** Verify with `wc -l`.
7. **Gate 7: Resource, Toolchain & Lint Gates**
   - **`cargo fmt --all -- --check`** passes with 0 diff.
   - **`cargo clippy -p filmic_engine --all-targets -j 4 -- -D warnings`** passes with **0 warnings**.
   - **`cargo test -p filmic_engine -j 4 -- --test-threads=2`** passes 100% of unit, shader validation (`test_static_shader_validation`), and parity tests within `< 1 GB` peak RSS.
   - **`cd flutter_app && flutter analyze`** reports **No issues found!**.
   - **`cd flutter_app && flutter test --concurrency=2`** passes all unit, widget, and visual tour tests with zero `RenderFlex` overflow errors.
   - **Platform compilation gates**: Android (`./gradlew :app:compileDebugKotlin --max-workers=4`) and/or iOS (`cd flutter_app && flutter build ios --no-codesign` on macOS) compile cleanly when native code is touched.

### 4. Promotion, Reversion & Condensation Protocol

- **Promoting to `[x]`**: Permitted ONLY by an Adversarial Auditor subagent (`todo_verifier`). The promotion comment in `TODO.md` MUST cite the exact files/symbols, the test commands executed with exit codes (`<!-- verified: <verifier-role>, <commands> -->`), and confirm that all 7 audit gates and the Evidence Protocol (§5) passed.
- **Reverting to `[ ]` (De-`[x]`)**: If ANY gate fails during initial audit OR during the post-wave condensation re-audit, the auditor MUST immediately unmark the item (`[ ]`), append an explicit `AUDIT BLOCKER:` or `REGRESSION BLOCKER:` note detailing the exact file names, line numbers, and anti-patterns encountered, and assign remediation to the next worker.

---

## 5. The Evidence Protocol (Mandatory Command-Output Verification)

> [!CAUTION]
> Sections 1–4 must never be treated as subjective questions an auditor merely answers in prose. A gate phrased as a question tests the auditor's diligence; a gate phrased as **a command whose literal output must be pasted** tests the code. Every audit report is governed by the mechanical evidence rules below.

### 5.1 Inadmissible without evidence

A claim is **inadmissible** — treated as false, item stays `[ ]` — unless the report contains the
literal command line and its raw output. This applies to _every_ assertion of the form "I added X",
"X is wired", "X is faster", "X is covered", "X passes".

| Claim shape                      | Mandatory evidence                                                                                                          |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------------- |
| "I added type/function `X`"      | `grep -rn "X" core/camera/rust/filmic_engine/src/ flutter_app/lib/ flutter_app/ios/ flutter_app/android/` showing definition **and** call sites |
| "X is wired into the real path"  | `grep -rn` showing a production (non-test) caller across Rust/FRB/Dart/Swift/Kotlin, with `file:line`                       |
| "X is faster / uses less memory" | before **and** after numbers, same host, same command, both pasted                                                          |
| "the test covers X"              | the test observed **failing** first (§5.3 Gate R), then passing                                                             |
| "all checks pass"                | each command (`cargo clippy`, `cargo test`, `flutter analyze`, `flutter test`) and its exit code, individually              |
| "all files are < 1200 lines"     | `wc -l <touched_files>` pasted in the report                                                                                |

### 5.2 Gate P — Phantom Symbol (one command, catches the worst class)

**Every symbol a worker claims to have created or wired must be proven to exist.**

```bash
grep -rn "<ClaimedSymbol>" core/camera/rust/filmic_engine/src/ flutter_app/lib/ flutter_app/ios/ flutter_app/android/
```

Empty output (or definition with zero non-test callers) ⇒ the claim is fabricated or dead code ⇒ revert to `[ ]` immediately and record it.

### 5.3 Gate R — Red Before Green (a test never seen failing is not evidence)

For any new or modified test (Rust `#[test]` or Flutter `testWidgets` / `test`), the worker or verifier MUST:

1. Perturb the production code the test claims to protect (revert the fix, perturb a constant/matrix/layout constraint, or return a wrong enum variant).
2. Run the test and **paste the failure**.
3. Restore the production code, re-run, and **paste the pass**.

No red output ⇒ the test is inadmissible as evidence.

### 5.4 Gate F — Fabricated Constants & Silent Stand-Ins (mechanical)

Reject any value that is a **known constant or synthetic stand-in masquerading as a live measurement or camera input**:

- Placeholder paths and strings: `/tmp/jetski/filmic_*` in production code, `example.com`, `TODO`, `PLACEHOLDER`, `CHANGEME`, unresolved template markers.
- Synthetic calibration scenes (`synthetic_scenes.rs` / `CameraFeedSourceMode.calibrationBench`) silently invoked when `CameraFeedSourceMode.webOrDeviceCamera` is active.
- Hardcoded fake sensor metadata (`ISO 100`, `1/60`, `[1.0, 1.0, 1.0]` WB, or fixed `zoomFactor` multipliers) overriding real HAL/AVFoundation/Camera2 capabilities or neutral tags.
- Suspiciously exact literals assigned to fields of `*Report` / `*Telemetry` / `*Manifest` structs instead of computed values.

A capability or metric that a device does not support or cannot measure must be `Option::None` (Rust) or null/hidden UI control (Dart) — **never** a plausible-looking fake number.

### 5.5 Gate H — Hardware Honesty

Always distinguish the **actual execution environment** from unattached physical hardware:

- On a **Linux VM with Mesa Lavapipe** (no physical phone, no Apple toolchain, no discrete GPU): Lavapipe timings are measurements **of software Lavapipe** and must be labelled as such — never presented as mobile Adreno/Mali or Apple GPU performance.
- On a **macOS host**: distinguish headless Flutter/Rust host tests and unsigned `flutter build ios --no-codesign` compilation checks from physical iPhone (`flutter run -d <device_id>`) camera/sensor runs.
- Any part of a track's **Done when** that requires unattached physical hardware (e.g., physical multi-lens iPhone/Android sensor switching, hardware shutter remote, DaVinci Resolve grading check, or real-world 60 fps thermal sustain) MUST be tracked in the **📱 Device Verification Checklist** at the bottom of `TODO.md` rather than falsified on the host.

### 5.6 Gate S — Surface Validity (the test must run on the real target)

Evidence must come from the surface the feature ships on:

| Feature surface        | Valid evidence                                                                                     | **Not** valid                                                        |
| ---------------------- | -------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| WGSL compute shader    | Naga validation + `gpu-compute` dispatch recorded & submitted + CPU reference parity test          | a CPU-only reference test that never compiles or dispatches the WGSL |
| Rust engine / RAW DNG  | `cargo test -p filmic_engine` round-tripping real TIFF/DNG/EXIF/XMP bytes through `filmic_engine`  | a test asserting on an in-memory struct without encoding/decoding    |
| Flutter UI & Layout    | `flutter test` widget/layout test pumping the real widget tree at target viewport sizes            | a Rust unit test of the FFI struct or a unit test of an enum         |
| Native iOS / Android   | `flutter build ios --no-codesign` / `./gradlew :app:compileDebugKotlin` + platform channel test (+ device run when connected) | an untested Swift/Kotlin edit assumed to compile                     |
| Crash / Panic resilience | a test feeding malformed 10-bit LJPEG / Linear DNG bytes and proving `Result::Err` or fallback without panic | assuming `rawloader` will not panic on unsupported compression       |

### 5.7 Gate A — Auditor Independence (auditors fabricate too)

Auditors are subject to the same evidence rules as workers:

- An auditor given a list of _historical_ findings MUST re-verify each against the current working tree and paste its own `grep -rn`, `wc -l`, and test outputs. Reporting a stale finding as current — or rubber-stamping a worker's summary without opening `file:line` — is itself an audit failure.
- Every auditor verdict must cite the exact `file:line` ranges it opened and inspected.

### 5.8 Gate W — Prose Register (a reliable fabrication tell)

Reports padded with **"flawlessly", "perfectly", "cleanly", "seamlessly", "natively", "explicitly", "buttery"**
have consistently accompanied unverified claims. Reports state commands, `file:line` references, raw outputs,
and exit codes. If three revision rounds do not fix an agent's register, replace the agent rather than
iterating with it.

### 5.9 `TODO.md` bookkeeping is not truth

`grep -c '\[ \]' TODO.md == 0` means **"nothing is currently tracked as open"**. It does not mean the
design is realized. Before declaring a milestone complete, audit **`PROJECT.md`, `docs/design/shooting_experience.md`, `docs/design/pro_camera_refinement.md`, and `AGENTS.md` against the source tree**, not `TODO.md` against itself. Closing the last checkbox is the moment to start looking, not to stop.
