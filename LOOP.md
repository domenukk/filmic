# Filmic Autonomous Implementation & Optimization Loop Directive (`LOOP.md`)

## Directive

```text
/goal implement TODO.md fully. Keep PROJECT.md and AGENTS.md in mind at all times. DO NOT do the work yourself! Spawn subagents, you are just the overseer.

Do as follows:
0) On startup or resume, run the `[/]` Liveness & Stall Safeguard: inspect all items currently marked `[/]` in `TODO.md` against active subagent status and recent progress timestamps. If an owning subagent is actively running (< 5 min since last step), leave its `[/]` item untouched. If the subagent is dead, errored, throttled, or stalled, inspect disk state: if its code is complete on disk, route directly to an adversarial auditor (`filmic-verifier`); otherwise terminate the stalled subagent, revert or re-claim the `[/]` item, and assign it to a fresh worker (`filmic-worker`).
1) Spawn subagents or resume existing ones in bounded batches (strictly <= 2 concurrent workers with staggered starts across strictly disjoint file domains), and assign `[ ]` TODO entries to them. Immediately upon claiming or starting an item, the worker (or supervisor) MUST mark the item `[/]` in `TODO.md` (with worker role/ID and exclusive file ownership) so no two subagents or concurrent sessions ever fight over the same item or file. Workers must write clean, DRY, strongly typed, and fully optimized code: Single Source of Truth in `filmic_engine` (Rust) exposed via `flutter_rust_bridge` (FRB) / JNI / C ABI / WASM to thin `flutter_app` (Dart) and native (Swift/Kotlin) shells, everything on the GPU where possible using `gpu-compute` (Vulkan/WebGPU/Metal) + `.tmpl.wgsl` (`wgsl-tmpl`), and parallel/vectorized CPU reference paths (`rayon`) with deterministic parity tests.
2) After the subagents consider themselves done, spawn adversarial subagents (`filmic-verifier`) that rigorously audit the code. The adversarial audit MUST enforce brutal honesty: reject any fabricated data, unmeasured claims, stubbed/hardcoded functions, business logic or pixel math leaked into Dart/Kotlin/Swift, duplications, missing types, ignored returns, and suboptimal formatting or hot-path allocations. Only adversarial subagents can mark `[x]` done. If any check fails, revert to `[ ]` and document concrete blockers.
3) After a phase or wave of `[x]` items is completed, spawn a Re-Verification & Condensation auditor (`filmic-verifier`) that double-checks every `[x]` item yet again (verifying symbol existence via `grep -rn`, production call-site wiring across Rust/FRB/Dart/Swift/Kotlin, and passing tests). If any `[x]` item lacks tests, fails a gate, or regressed, immediately de-`[x]` it back to `[ ]` with concrete blockers! Once verified 100% green and tested, condense the completed `[x]` items in `TODO.md` into a concise, high-signal summary block citing the verified modules, symbols, and test targets.
4) When all tracked items reach `[x]` (or at major milestone boundaries), spawn critical-review subagents (`filmic-explorer` / `filmic-verifier`) to inspect the codebase against `PROJECT.md` and `AGENTS.md` to spot: (a) missing pieces or untracked design gaps, (b) stale/dead/orphaned code, (c) unimplemented or unwired functions across FFI/platform channels, (d) missing realistic tests or GPU/CPU parity tests, or (e) `[x]` todos that were not actually done properly. Uncheck any faulty `[x]` back to `[ ]`, append newly discovered actionable `[ ]` items to `TODO.md` (strictly within the project's existing scope), and continue the loop (Steps 0 – 4) until the critical sweep finds zero remaining issues!

Finally, test everything across Rust (`filmic_engine`), WGSL shaders, Flutter (`flutter_app`), and native host/device targets.

CRITICAL RESOURCE DIRECTIVES:
- HOST LOAD: Always check system load (`uptime`, `free -g`) before running builds, tests, or spawning subagents. Cap concurrency (`cargo build -j 4`, `cargo test -p filmic_engine -j 4 -- --test-threads=2`, `flutter test --concurrency=2`) or pause briefly for load spikes to subside.
- MEMORY: Keep standard test suites under `< 1 GB` peak RSS.
- DISK SPACE: Monitor available host disk space (`df -h .`) and keep scratch scripts in `${TMPDIR:-/tmp}/filmic-scratch/` (never in the repo root).
- SUBAGENT BATCHING: Strictly batch subagent spawns (`<= 2` concurrent subagents at any time with staggered starts across 100% disjoint file domains) using `filmic-worker`, `filmic-verifier`, and `filmic-explorer` (`Model: "inherit"`).
```

---

## Protocol & Rules

### 1. Role Division

- **Supervisor (Overseer)**: Coordinates workstreams, runs the `[/]` Liveness & Stall Safeguard on resume, assigns exclusive file ownership across Rust (`core/camera/rust/filmic_engine/`), Flutter (`flutter_app/`), and native bridges (`flutter_app/ios/`, `flutter_app/android/`), enforces repository rules, monitors host resources (RAM, CPU load, and disk space), and schedules adversarial verification and `TODO.md` condensation. Never implements production code directly.
- **Worker Subagents (`filmic-worker` / `todo_worker`)**: Claim assigned `[ ]` items from `TODO.md` by marking them `[/]` immediately (`- [/] **Item** <!-- claimed: <role>, files: <paths> -->`) so no other worker fights over them. Keep modules small (target 150–450 lines, soft ceiling 600 lines, strictly `< 1200` lines), strictly zero `#[allow(...)]`, zero inline string literals or magic numbers, zero unhandled errors/panics, Single Source of Truth in `filmic_engine` (Rust), and real GPU (`gpu-compute` + `.tmpl.wgsl`) + parallel CPU reference execution paths.
- **Adversarial Auditors (`filmic-verifier` / `todo_verifier`)**: Audits worker implementations with brutal honesty (`AGENTS.md` §0–§12). Operates from the premise that the worker took shortcuts until proven otherwise. Inspects actual function bodies across Rust, WGSL, Dart, Swift, and Kotlin, ensures no discarded parameters, tests GPU execution and CPU parity paths, and enforces layering and lint gates. Only the adversarial auditor can promote an item to `[x]`, or revert it to `[ ]` with concrete remediation notes.
- **Critical Discovery & Condensation Auditors (`filmic-explorer` / `filmic-verifier`)**: Re-audits `[x]` items after waves complete to ensure no concurrent edit or refactor broke or disconnected them and that every `[x]` item has a passing test. Condenses verified `[x]` blocks into compact single-line receipts and audits the codebase against `PROJECT.md` and `AGENTS.md`.

---

### 2. Mandatory 6-Clause Implementer Brief Preamble

Include all 6 clauses verbatim in every worker prompt:

1. **No time budget**: `"there is no time budget; DEFERRED only with an exact path:line reason"`.
2. **No out-of-scope editing destruction**: `"no deleting, stubbing, commenting-out, or 'temporarily simplifying' code outside your assignment"`.
3. **Full VCS ban list**: Forbid `git merge --abort`, `git rebase --abort`, `git reset` (any mode), `git checkout -- <path>`, `git checkout <rev> -- <path>`, `git restore`, `git clean`, `git stash`, `git commit`, `git push`.
4. **Scratch directory rule**: Explicitly require placing all one-off scripts and scratch files in `${TMPDIR:-/tmp}/filmic-scratch/` (never in the repo root).
5. **Throttled build, memory bounds & test flags**: Check `uptime` and `free -g` before heavy work; set `CARGO_BUILD_JOBS=4` and `RUST_TEST_THREADS=2`; keep jobs bounded (`-j 2` or `-j 4`); and run tests with bounded concurrency (`--test-threads=2` or `4`, `flutter test --concurrency=2 <dir>`, never unbounded `nproc`).
6. **Strict subagent concurrency cap**: Strictly `<= 2` concurrent subagents at any time with staggered starts (never spawn 4–5 simultaneously, to prevent burst 429 quota exhaustion and host lockups).

---

### 3. Adversarial Audit Gate (7 Mandatory Gates Before Promoting to `[x]`)

1. **Gate 1 (Brutal Honesty & Zero Fabricated Data)**: Reject any projected, estimated, or hardcoded metrics, benchmarks, or test fixtures asserting on pre-populated literals instead of running the real engine.
2. **Gate 2 (No Stubs, Mocks, or Disconnected Code + `Gate P` Phantom Symbol Check)**: Reject `todo!()`, `unimplemented!()`, dummy returns, or unused `_param` arguments. Run `grep -rn "<Symbol>"` to prove both definition and non-test production caller.
3. **Gate 3 (Single Source of Truth & DRY Audit)**: Reject any pixel math, color science, or exposure/histogram logic leaked into Dart, Swift, or Kotlin, and verify constants live in `constants/` or `core/constants/*.dart`.
4. **Gate 4 (Strong Typing & Domain Modeling Audit)**: Reject bare primitives where domain enums, newtypes, or parameter structs belong. Enforce exhaustive `switch` expressions in Dart and `#[must_use]` on pure functions in Rust.
5. **Gate 5 (Return Value, Panic Safety & Error Audit)**: Reject `let _ = ...`, `.map(|_| ())`, `.ok()`, `.unwrap_or_default()` on fallible I/O, `.unwrap()` / `.expect()` in library code, and empty `catch (_) {}` blocks.
6. **Gate 6 (Optimization, Hot-Path Allocation & File Size Audit)**: Reject hot-path heap allocations, `write!(f, "{CONST}")` in `Display`, and any file `>= 1,200` lines (`wc -l`).
7. **Gate 7 (Resource, Toolchain, Hygiene Linter & `Gate R` Red-Before-Green)**:
   - `python3 scripts/lint_hygiene.py` exits `0` with `0` violations and all files strictly `< 1,200` lines (`wc -l`).
   - `cargo fmt --all -- --check` exits `0`.
   - `cargo clippy -p filmic_engine --all-targets -j 4 -- -D warnings` exits `0` with `0` warnings.
   - `cargo test -p filmic_engine -j 4 -- --test-threads=2` passes within `< 1 GB` peak RSS.
   - `cd flutter_app && dart analyze lib test integration_test` reports `No issues found!`.
   - `cd flutter_app && flutter test --concurrency=2` passes covering unit, widget, and visual tour tests.
   - `Gate R` (Red-Before-Green) is proven with pasted failure (`exit != 0`) and pass (`exit 0`) outputs.

---

## 4. The 8-Gate Evidence Protocol (Carry the Receipts)

| Gate                              | Requirement                                                                                                                                                                              |
| --------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Gate P (Phantom Symbol)**       | `grep -rn "<Symbol>" core/camera/rust/filmic_engine/src/ flutter_app/lib/ flutter_app/ios/ flutter_app/android/` showing definition and non-test production call sites.                  |
| **Gate R (Red Before Green)**     | Backup file to `${TMPDIR:-/tmp}/filmic-scratch/*.orig`, perturb production logic, run test and paste failure (`exit != 0`), restore via `cp` + `diff`, re-run and paste pass (`exit 0`). |
| **Gate F (No Fabricated Data)**   | Zero placeholder strings, fake golden arrays, or hardcoded telemetry constants.                                                                                                          |
| **Gate H (Hardware Honesty)**     | Label Mesa Lavapipe vs. Android emulator VM vs. physical device runs accurately.                                                                                                         |
| **Gate S (Surface Validity)**     | Run tests on the real shipping surface (`cargo test`, `flutter test`, `./gradlew :app:testDebugUnitTest`, emulator `flutter test integration_test/...`).                                 |
| **Gate A (Auditor Independence)** | Auditors run their own `grep -rn`, `wc -l`, `git status --porcelain`, and test commands and cite exact `file:line` ranges.                                                               |
| **Gate W (Prose Register)**       | Zero superlatives (`flawlessly`, `perfectly`, `seamlessly`, `cleanly`); paste raw commands, `file:line` references, and exit codes.                                                      |
