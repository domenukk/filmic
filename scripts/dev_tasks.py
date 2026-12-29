#!/usr/bin/env python3
"""Cross-platform developer helper tasks invoked by `Justfile` recipes."""

from __future__ import annotations

import argparse
from collections.abc import Callable
from functools import partial
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import socketserver
import subprocess
import sys
from typing import Final

if __package__:
    from . import dev_tasks_flutter
    from . import dev_tasks_web_worker
else:
    import dev_tasks_flutter
    import dev_tasks_web_worker

REPO_ROOT: Final[Path] = dev_tasks_web_worker.REPO_ROOT
FLUTTER_APP_DIR: Final[Path] = dev_tasks_web_worker.FLUTTER_APP_DIR
WEB_BUILD_DIR: Final[Path] = FLUTTER_APP_DIR / "build" / "web"
WEB_WORKER_DIR: Final[Path] = dev_tasks_web_worker.WEB_WORKER_DIR
WEB_WORKER_TSCONFIG: Final[Path] = dev_tasks_web_worker.WEB_WORKER_TSCONFIG
WEB_WORKER_JS_FILENAME: Final[str] = dev_tasks_web_worker.WEB_WORKER_JS_FILENAME
WEB_WORKER_JS_OUTPUT: Final[Path] = dev_tasks_web_worker.WEB_WORKER_JS_OUTPUT
WEB_WORKER_TEMP_PREFIX: Final[str] = dev_tasks_web_worker.WEB_WORKER_TEMP_PREFIX
WEB_WORKER_DIFF_MAX_LINES: Final[int] = dev_tasks_web_worker.WEB_WORKER_DIFF_MAX_LINES
WASM_STRETCH_SCRIPT: Final[Path] = dev_tasks_web_worker.WASM_STRETCH_SCRIPT
WASM_PKG_DIR: Final[Path] = dev_tasks_web_worker.WASM_PKG_DIR
FLUTTER_TEST_BATCH_SIZE: Final[int] = dev_tasks_flutter.FLUTTER_TEST_BATCH_SIZE
FLUTTER_TEST_CONCURRENCY: Final[int] = dev_tasks_flutter.FLUTTER_TEST_CONCURRENCY
ISOLATED_HEAVY_FLUTTER_TESTS: Final[frozenset[str]] = (
    dev_tasks_flutter.ISOLATED_HEAVY_FLUTTER_TESTS
)
FLUTTER_TEST_VALUE_OPTIONS: Final[frozenset[str]] = (
    dev_tasks_flutter.FLUTTER_TEST_VALUE_OPTIONS
)

_resolve_tsc_command = dev_tasks_web_worker._resolve_tsc_command
_display_repo_path = dev_tasks_web_worker._display_repo_path
_compile_web_worker_js = dev_tasks_web_worker._compile_web_worker_js
_report_web_worker_drift = dev_tasks_web_worker._report_web_worker_drift
cmd_check_web_worker = dev_tasks_web_worker.cmd_check_web_worker
cmd_check_wasm_time_stretch = dev_tasks_web_worker.cmd_check_wasm_time_stretch
_iter_flutter_test_files = dev_tasks_flutter._iter_flutter_test_files
_is_flutter_test_target = dev_tasks_flutter._is_flutter_test_target
_has_explicit_flutter_test_targets = (
    dev_tasks_flutter._has_explicit_flutter_test_targets
)
cmd_test_flutter = dev_tasks_flutter.cmd_test_flutter

CAPTURES_DIR: Final[Path] = REPO_ROOT / "captures"
RUST_EDITION: Final[str] = "2024"
RUSTFMT_BATCH_SIZE: Final[int] = 128
VERSION_SPLIT_RE: Final[re.Pattern[str]] = re.compile(r"(\d+)")
SANITIZED_INCLUDE_VARS: Final[tuple[str, ...]] = (
    "C_INCLUDE_PATH",
    "CPLUS_INCLUDE_PATH",
    "OBJC_INCLUDE_PATH",
)
ANDROID_TEST_TARGET_TRIPLE: Final[str] = "aarch64-linux-android"
ANDROID_TEST_PROFILE_DIR: Final[str] = "debug"
ANDROID_TEST_PACKAGE_DIR: Final[str] = "filmic_engine"
ANDROID_TEST_REMOTE_DIR: Final[str] = "/data/local/tmp"
ANDROID_TEST_THREADS_ARG: Final[str] = "--test-threads=2"
ADB_ENV_SERIAL_KEY: Final[str] = "ANDROID_SERIAL"
ADB_DEVICES_HEADER: Final[str] = "list of devices attached"
ADB_ONLINE_STATE: Final[str] = "device"
ANDROID_APP_PACKAGE_ID: Final[str] = "co.dmnk.filmic"
ANDROID_COOLDOWN_SCREEN_TIMEOUT_MS: Final[str] = "30000"
ANDROID_COOLDOWN_CMD_TIMEOUT_SECONDS: Final[float] = 5.0
ANDROID_COOLDOWN_SHELL_STEPS: Final[tuple[tuple[str, ...], ...]] = (
    ("am", "force-stop", ANDROID_APP_PACKAGE_ID),
    ("svc", "power", "stayon", "false"),
    ("settings", "put", "global", "stay_on_while_plugged_in", "0"),
    (
        "settings",
        "put",
        "system",
        "screen_off_timeout",
        ANDROID_COOLDOWN_SCREEN_TIMEOUT_MS,
    ),
    ("input", "keyevent", "KEYCODE_SLEEP"),
)
PULL_PHOTOS_LS_SHELL_CMD: Final[str] = (
    "ls -t /sdcard/DCIM/Filmic/*.jpg /sdcard/DCIM/Filmic/*.webp "
    "/sdcard/DCIM/Filmic/*.jxl /sdcard/DCIM/Filmic/*.dng "
    "/sdcard/Download/Filmic/*.jxl 2>/dev/null"
)


def _version_key(path: Path) -> list[int | str]:
    return [
        int(tok) if tok.isdigit() else tok for tok in VERSION_SPLIT_RE.split(path.name)
    ]


def resolve_android_ndk_env() -> dict[str, str]:
    """Builds a clean subprocess env with `ANDROID_NDK_HOME` auto-discovered if unset."""
    env = dict(os.environ)
    for key in SANITIZED_INCLUDE_VARS:
        env.pop(key, None)
    if not env.get("ANDROID_NDK_HOME") and env.get("ANDROID_NDK_ROOT"):
        env["ANDROID_NDK_HOME"] = env["ANDROID_NDK_ROOT"]
    if env.get("ANDROID_NDK_HOME"):
        return env
    home = Path.home()
    roots = [
        Path(env["ANDROID_HOME"]) / "ndk" if env.get("ANDROID_HOME") else None,
        Path(env["ANDROID_SDK_ROOT"]) / "ndk" if env.get("ANDROID_SDK_ROOT") else None,
        home / "Library" / "Android" / "sdk" / "ndk",
        home / "Android" / "Sdk" / "ndk",
        home / "android-sdk" / "ndk",
    ]
    for root in roots:
        if root is None or not root.is_dir():
            continue
        versions = sorted(
            (entry for entry in root.iterdir() if entry.is_dir()),
            key=_version_key,
        )
        if versions:
            env["ANDROID_NDK_HOME"] = str(versions[-1])
            break
    return env


def _installed_rust_targets() -> set[str]:
    result = subprocess.run(
        ["rustup", "target", "list", "--installed"],
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        return set()
    return {line.strip() for line in result.stdout.splitlines() if line.strip()}


def with_release_path_remap(
    base_env: dict[str, str],
    *,
    extra_flags: tuple[str, ...] = (),
) -> dict[str, str]:
    """Appends portable `--remap-path-prefix` flags so release binaries contain no builder paths."""
    env = dict(base_env)
    flags: list[str] = []
    existing_encoded = env.get("CARGO_ENCODED_RUSTFLAGS", "")
    existing_plain = env.pop("RUSTFLAGS", "")
    if existing_encoded:
        flags.extend(f for f in existing_encoded.split("\x1f") if f)
    elif existing_plain:
        flags.extend(existing_plain.split())
    flags.extend(extra_flags)

    cargo_home = Path(env.get("CARGO_HOME") or (Path.home() / ".cargo")).resolve()
    repo_root = REPO_ROOT.resolve()
    remap_pairs: list[tuple[Path, str]] = [
        (cargo_home, "/cargo"),
        (repo_root, "."),
        (repo_root.parent, ".."),
    ]
    seen_sources: set[str] = set()
    for src, dst in remap_pairs:
        src_str = str(src)
        if not src_str or src_str in seen_sources or src_str == dst:
            continue
        seen_sources.add(src_str)
        flag = f"--remap-path-prefix={src_str}={dst}"
        if flag not in flags:
            flags.append(flag)
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)
    return env


WASM_TARGET_TRIPLE: Final[str] = "wasm32-unknown-unknown"
WASM_SIMD_RUSTFLAGS: Final[tuple[str, ...]] = ("-C", "target-feature=+simd128")
ANDROID_MIN_SDK_LEVEL: Final[str] = "29"
ANDROID_16KB_RUSTFLAGS: Final[tuple[str, ...]] = (
    "-C",
    "link-arg=-Wl,-z,max-page-size=16384",
    "-C",
    "link-arg=-Wl,-z,common-page-size=16384",
)
WASM_OPT_FLAGS: Final[tuple[str, ...]] = (
    "-O3",
    "--enable-simd",
    "--enable-bulk-memory",
    "--enable-nontrapping-float-to-int",
    "--enable-sign-ext",
    "--enable-mutable-globals",
    "--strip-debug",
    "--strip-producers",
)
WASM_OUTPUT_BASENAME: Final[str] = "filmic_engine"
WASM_BG_FILENAME: Final[str] = "filmic_engine_bg.wasm"
ENGINE_CRATE_NAME: Final[str] = "filmic_engine"
CLI_BINARY_NAME: Final[str] = "filmic"
CLI_FEATURE_NAME: Final[str] = "cli"
MIN_PATH_NEEDLE_LEN: Final[int] = 6


def find_builder_path_leaks(
    artifact_path: Path,
    *,
    env: dict[str, str] | None = None,
    repo_root: Path = REPO_ROOT,
) -> list[str]:
    """Scans a compiled artifact for unremapped home, workspace, or CARGO_HOME path prefixes."""
    source_env = env if env is not None else os.environ
    cargo_home = Path(source_env.get("CARGO_HOME") or (Path.home() / ".cargo")).resolve()
    resolved_repo = repo_root.resolve()
    candidates = (
        str(resolved_repo),
        str(resolved_repo.parent),
        str(cargo_home),
        str(Path.home().resolve()),
    )
    needles: list[str] = []
    for raw in candidates:
        normalized = raw.rstrip("/\\")
        if len(normalized) >= MIN_PATH_NEEDLE_LEN and normalized not in needles:
            needles.append(normalized)
        posix = normalized.replace("\\", "/")
        if len(posix) >= MIN_PATH_NEEDLE_LEN and posix not in needles:
            needles.append(posix)
    blob = artifact_path.read_bytes()
    return [needle for needle in needles if needle.encode("utf-8") in blob]


def _host_shared_lib_filename() -> str:
    if sys.platform == "win32":
        return f"{ENGINE_CRATE_NAME}.dll"
    if sys.platform == "darwin":
        return f"lib{ENGINE_CRATE_NAME}.dylib"
    return f"lib{ENGINE_CRATE_NAME}.so"


def _host_cli_filename() -> str:
    return f"{CLI_BINARY_NAME}.exe" if sys.platform == "win32" else CLI_BINARY_NAME


def _verify_artifact_clean(artifact_path: Path, env: dict[str, str]) -> int:
    if not artifact_path.is_file():
        return 0
    leaks = find_builder_path_leaks(artifact_path, env=env)
    if leaks:
        print(
            f"Builder path leak(s) detected in `{_display_repo_path(artifact_path)}`: {leaks}",
            file=sys.stderr,
        )
        return 1
    return 0


def cmd_build_rust_release(jobs: int, locked: bool = False) -> int:
    env = with_release_path_remap(dict(os.environ))
    cmd = ["cargo", "build", "--release"]
    if locked:
        cmd.append("--locked")
    cmd.extend(["--lib", "-p", ENGINE_CRATE_NAME, "-j", str(jobs)])
    rc = subprocess.run(cmd, cwd=REPO_ROOT, env=env, check=False).returncode
    if rc != 0:
        return rc
    return _verify_artifact_clean(
        REPO_ROOT / "target" / "release" / _host_shared_lib_filename(), env
    )


def cmd_build_rust_cli(jobs: int, locked: bool = False) -> int:
    env = with_release_path_remap(dict(os.environ))
    cmd = ["cargo", "build", "--release"]
    if locked:
        cmd.append("--locked")
    cmd.extend(
        [
            "-p",
            ENGINE_CRATE_NAME,
            "--bin",
            CLI_BINARY_NAME,
            "--features",
            CLI_FEATURE_NAME,
            "-j",
            str(jobs),
        ]
    )
    rc = subprocess.run(cmd, cwd=REPO_ROOT, env=env, check=False).returncode
    if rc != 0:
        return rc
    return _verify_artifact_clean(
        REPO_ROOT / "target" / "release" / _host_cli_filename(), env
    )


def cmd_build_rust_web(
    jobs: int,
    locked: bool = False,
    verify_stretch: bool = True,
) -> int:
    env = with_release_path_remap(dict(os.environ), extra_flags=WASM_SIMD_RUSTFLAGS)
    env["CARGO_PROFILE_RELEASE_STRIP"] = "none"
    cmd = ["cargo", "build", "--release"]
    if locked:
        cmd.append("--locked")
    cmd.extend(
        [
            "--lib",
            "--target",
            WASM_TARGET_TRIPLE,
            "-p",
            ENGINE_CRATE_NAME,
            "-j",
            str(jobs),
        ]
    )
    rc = subprocess.run(cmd, cwd=REPO_ROOT, env=env, check=False).returncode
    if rc != 0:
        return rc
    raw_wasm = (
        REPO_ROOT
        / "target"
        / WASM_TARGET_TRIPLE
        / "release"
        / f"{ENGINE_CRATE_NAME}.wasm"
    )
    rc = subprocess.run(
        [
            "wasm-bindgen",
            "--target",
            "no-modules",
            "--out-dir",
            str(WASM_PKG_DIR),
            "--out-name",
            WASM_OUTPUT_BASENAME,
            str(raw_wasm),
        ],
        cwd=REPO_ROOT,
        check=False,
    ).returncode
    if rc != 0:
        return rc
    bg_wasm = WASM_PKG_DIR / WASM_BG_FILENAME
    wasm_opt_bin = shutil.which("wasm-opt")
    if wasm_opt_bin:
        rc = subprocess.run(
            [wasm_opt_bin, *WASM_OPT_FLAGS, str(bg_wasm), "-o", str(bg_wasm)],
            cwd=REPO_ROOT,
            check=False,
        ).returncode
        if rc != 0:
            return rc
    else:
        print("wasm-opt not found; skipping post-link optimization.")
    rc = _verify_artifact_clean(bg_wasm, env)
    if rc != 0:
        return rc
    if verify_stretch and shutil.which("node") and _resolve_tsc_command() is not None:
        return cmd_check_wasm_time_stretch()
    return 0


def cmd_build_rust_android(abi: str, jobs: int) -> int:
    env = resolve_android_ndk_env()
    existing_encoded = env.get("CARGO_ENCODED_RUSTFLAGS", "")
    existing_plain = env.get("RUSTFLAGS", "")
    existing_tokens = (
        [tok for tok in existing_encoded.split("\x1f") if tok]
        if existing_encoded
        else existing_plain.split()
    )
    missing_page_flags: list[str] = []
    for idx in range(0, len(ANDROID_16KB_RUSTFLAGS), 2):
        flag_pair = ANDROID_16KB_RUSTFLAGS[idx : idx + 2]
        if flag_pair[1] not in existing_tokens:
            missing_page_flags.extend(flag_pair)
    env = with_release_path_remap(env, extra_flags=tuple(missing_page_flags))
    return subprocess.run(
        [
            "cargo",
            "ndk",
            "-t",
            abi,
            "--platform",
            ANDROID_MIN_SDK_LEVEL,
            "-o",
            str(REPO_ROOT / "flutter_app" / "build" / "app" / "rustJniLibs"),
            "build",
            "--release",
            "--lib",
            "-p",
            "filmic_engine",
            "-j",
            str(jobs),
        ],
        cwd=REPO_ROOT,
        env=env,
        check=False,
    ).returncode


def cmd_rust_clippy(jobs: int) -> int:
    rc = subprocess.run(
        [
            "cargo",
            "clippy",
            "--workspace",
            "--all-targets",
            "--all-features",
            "-j",
            str(jobs),
            "--",
            "-D",
            "warnings",
        ],
        cwd=REPO_ROOT,
        check=False,
    ).returncode
    if rc != 0:
        return rc
    targets = _installed_rust_targets()
    if "wasm32-unknown-unknown" in targets:
        rc = subprocess.run(
            [
                "cargo",
                "clippy",
                "--workspace",
                "--lib",
                "--target",
                "wasm32-unknown-unknown",
                "-j",
                str(jobs),
                "--",
                "-D",
                "warnings",
            ],
            cwd=REPO_ROOT,
            check=False,
        ).returncode
        if rc != 0:
            return rc
    env = resolve_android_ndk_env()
    has_ndk = bool(env.get("ANDROID_NDK_HOME")) and shutil.which("cargo-ndk")
    for rust_target, ndk_abi in (
        ("aarch64-linux-android", "arm64-v8a"),
        ("x86_64-linux-android", "x86_64"),
    ):
        if has_ndk and rust_target in targets:
            rc = subprocess.run(
                [
                    "cargo",
                    "ndk",
                    "-t",
                    ndk_abi,
                    "clippy",
                    "--workspace",
                    "--lib",
                    "-j",
                    str(jobs),
                    "--",
                    "-D",
                    "warnings",
                ],
                cwd=REPO_ROOT,
                env=env,
                check=False,
            ).returncode
            if rc != 0:
                return rc
    return 0


def _parse_cargo_test_executable(json_stdout: str, test_name: str) -> Path | None:
    """Extracts the compiled test binary path from Cargo `--message-format=json*` output."""
    matched: Path | None = None
    for raw_line in json_stdout.splitlines():
        line = raw_line.strip()
        if not line.startswith("{"):
            continue
        try:
            payload = json.loads(line)
        except json.JSONDecodeError:
            continue
        if (
            not isinstance(payload, dict)
            or payload.get("reason") != "compiler-artifact"
        ):
            continue
        target = payload.get("target")
        executable = payload.get("executable")
        if (
            isinstance(target, dict)
            and target.get("name") == test_name
            and isinstance(executable, str)
            and executable.strip()
        ):
            matched = Path(executable)
    return matched


def _find_android_test_binary_fallback(
    target_root: Path, test_name: str
) -> Path | None:
    """Finds the newest executable Android test binary across legacy `deps/` and build-dir layouts."""
    profile_root = target_root / ANDROID_TEST_TARGET_TRIPLE / ANDROID_TEST_PROFILE_DIR
    deps_dir = profile_root / "deps"
    pkg_build_dir = profile_root / "build" / ANDROID_TEST_PACKAGE_DIR
    matches: list[Path] = []
    if deps_dir.is_dir():
        matches.extend(deps_dir.glob(f"{test_name}-*"))
    if pkg_build_dir.is_dir():
        matches.extend(pkg_build_dir.glob(f"*/out/{test_name}-*"))
    candidates = sorted(
        (
            path
            for path in matches
            if path.is_file() and os.access(path, os.X_OK) and not path.suffix
        ),
        key=lambda path: path.stat().st_mtime,
        reverse=True,
    )
    return candidates[0] if candidates else None


def _parse_online_adb_serials(adb_devices_stdout: str) -> list[str]:
    serials: list[str] = []
    for raw_line in adb_devices_stdout.splitlines():
        line = raw_line.strip()
        if not line or line.lower().startswith(ADB_DEVICES_HEADER):
            continue
        parts = line.split()
        if len(parts) >= 2 and parts[1] == ADB_ONLINE_STATE:
            serials.append(parts[0])
    return serials


def _resolve_adb_prefix(
    serial: str | None = None,
    env: dict[str, str] | None = None,
    adb_devices_stdout: str | None = None,
    caller: str = "test-rust-phone",
) -> list[str]:
    """Resolves `adb [-s <serial>]` cleanly when explicit, env-pinned, single, or multi-device."""
    explicit = serial.strip() if serial else ""
    if explicit:
        return ["adb", "-s", explicit]
    source_env = env if env is not None else os.environ
    env_serial = source_env.get(ADB_ENV_SERIAL_KEY, "").strip()
    if env_serial:
        return ["adb", "-s", env_serial]
    listing = adb_devices_stdout
    if listing is None:
        probe = subprocess.run(
            ["adb", "devices"],
            capture_output=True,
            text=True,
            check=False,
        )
        if probe.returncode != 0:
            return ["adb"]
        listing = probe.stdout
    online = _parse_online_adb_serials(listing)
    if not online:
        return ["adb"]
    if len(online) > 1:
        print(
            f"{caller}: {len(online)} ADB devices online; "
            f"selecting `{online[0]}` (override via --serial or {ADB_ENV_SERIAL_KEY}).",
            file=sys.stderr,
        )
    return ["adb", "-s", online[0]]


def cooldown_android_device(
    adb_prefix: list[str],
    *,
    runner: Callable[..., subprocess.CompletedProcess[str]] = subprocess.run,
    timeout_seconds: float = ANDROID_COOLDOWN_CMD_TIMEOUT_SECONDS,
) -> None:
    """Force-stops Filmic, restores short display timeout, and sleeps a physical Android device."""
    for step in ANDROID_COOLDOWN_SHELL_STEPS:
        cmd = [*adb_prefix, "shell", *step]
        try:
            runner(cmd, timeout=timeout_seconds, check=False)
        except (subprocess.TimeoutExpired, OSError) as err:
            print(
                f"cooldown-phone: step `{' '.join(step)}` failed: {err}",
                file=sys.stderr,
            )


def _execute_android_test_binary(
    adb_prefix: list[str],
    binary: Path,
    *,
    runner: Callable[..., subprocess.CompletedProcess[str]] = subprocess.run,
) -> int:
    remote_path = f"{ANDROID_TEST_REMOTE_DIR}/{binary.name}"
    try:
        runner([*adb_prefix, "push", str(binary), remote_path], check=True)
        return runner(
            [*adb_prefix, "shell", remote_path, ANDROID_TEST_THREADS_ARG],
            check=False,
        ).returncode
    finally:
        try:
            runner(
                [*adb_prefix, "shell", "rm", "-f", remote_path],
                timeout=ANDROID_COOLDOWN_CMD_TIMEOUT_SECONDS,
                check=False,
            )
        except (subprocess.TimeoutExpired, OSError) as err:
            print(
                f"test-rust-phone: cleanup `rm -f {remote_path}` failed: {err}",
                file=sys.stderr,
            )
        cooldown_android_device(adb_prefix, runner=runner)


def cmd_cooldown_phone(
    serial: str | None = None,
    *,
    env: dict[str, str] | None = None,
    adb_devices_stdout: str | None = None,
    runner: Callable[..., subprocess.CompletedProcess[str]] = subprocess.run,
) -> int:
    adb_prefix = _resolve_adb_prefix(
        serial=serial,
        env=env,
        adb_devices_stdout=adb_devices_stdout,
        caller="cooldown-phone",
    )
    cooldown_android_device(adb_prefix, runner=runner)
    return 0


def cmd_test_rust_phone(
    test_name: str,
    jobs: int,
    serial: str | None = None,
) -> int:
    env = resolve_android_ndk_env()
    proc = subprocess.run(
        [
            "cargo",
            "ndk",
            "-t",
            "arm64-v8a",
            "test",
            "--no-run",
            "--message-format=json-render-diagnostics",
            "--manifest-path",
            str(
                REPO_ROOT / "core" / "camera" / "rust" / "filmic_engine" / "Cargo.toml"
            ),
            "--test",
            test_name,
            "-j",
            str(jobs),
        ],
        cwd=REPO_ROOT,
        env=env,
        stdout=subprocess.PIPE,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        return proc.returncode
    binary = _parse_cargo_test_executable(proc.stdout, test_name)
    if binary is None or not binary.is_file():
        binary = _find_android_test_binary_fallback(REPO_ROOT / "target", test_name)
    if binary is None or not binary.is_file():
        print(
            f"No compiled Android test binary found for `{test_name}`", file=sys.stderr
        )
        return 1
    adb_prefix = _resolve_adb_prefix(serial=serial, env=env, caller="test-rust-phone")
    return _execute_android_test_binary(adb_prefix, binary)


class _IsolatedWebHandler(http.server.SimpleHTTPRequestHandler):
    def end_headers(self) -> None:
        self.send_header("Cross-Origin-Opener-Policy", "same-origin")
        self.send_header("Cross-Origin-Embedder-Policy", "credentialless")
        self.send_header("Access-Control-Allow-Origin", "*")
        super().end_headers()


class _ReusableTcpServer(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True


def cmd_serve_web(port: int) -> int:
    if not WEB_BUILD_DIR.is_dir():
        print(
            f"Missing `{WEB_BUILD_DIR}`; run `just build-web` first.", file=sys.stderr
        )
        return 1
    handler = partial(_IsolatedWebHandler, directory=str(WEB_BUILD_DIR))
    with _ReusableTcpServer(("", port), handler) as server:
        print(f"Serving Filmic Web on http://localhost:{port}")
        server.serve_forever()
    return 0


def cmd_pull_photos(
    limit: int,
    serial: str | None = None,
    *,
    captures_dir: Path = CAPTURES_DIR,
    env: dict[str, str] | None = None,
    adb_devices_stdout: str | None = None,
    runner: Callable[..., subprocess.CompletedProcess[str]] = subprocess.run,
) -> int:
    captures_dir.mkdir(parents=True, exist_ok=True)
    adb_prefix = _resolve_adb_prefix(
        serial=serial,
        env=env,
        adb_devices_stdout=adb_devices_stdout,
        caller="pull-photos",
    )
    listing = runner(
        [*adb_prefix, "shell", PULL_PHOTOS_LS_SHELL_CMD],
        capture_output=True,
        text=True,
        check=False,
    )
    paths = [p.strip() for p in listing.stdout.splitlines() if p.strip()][:limit]
    for remote in paths:
        runner([*adb_prefix, "pull", remote, str(captures_dir)], check=False)
    print(f"Pulled {len(paths)} photo(s) into {captures_dir}")
    return 0


def _has_nightly_rustfmt() -> bool:
    return (
        subprocess.run(
            ["rustfmt", "+nightly", "--version"],
            capture_output=True,
            check=False,
        ).returncode
        == 0
    )


def _iter_repo_rust_files() -> list[Path]:
    listed = subprocess.run(
        ["git", "ls-files", "--cached", "--others", "--exclude-standard", "*.rs"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if listed.returncode != 0:
        return []
    files = [
        REPO_ROOT / rel.strip()
        for rel in listed.stdout.splitlines()
        if rel.strip() and (REPO_ROOT / rel.strip()).is_file()
    ]
    files.sort()
    return files


def _run_direct_rustfmt(check: bool, nightly: bool) -> int:
    files = _iter_repo_rust_files()
    if not files:
        return 0
    base_cmd = ["rustfmt"]
    if nightly:
        base_cmd.append("+nightly")
    base_cmd.extend(["--edition", RUST_EDITION])
    if check:
        base_cmd.append("--check")
    for offset in range(0, len(files), RUSTFMT_BATCH_SIZE):
        batch = [str(p) for p in files[offset : offset + RUSTFMT_BATCH_SIZE]]
        rc = subprocess.run(base_cmd + batch, cwd=REPO_ROOT, check=False).returncode
        if rc != 0:
            return rc
    return 0


def cmd_fmt_rust(check: bool) -> int:
    nightly = _has_nightly_rustfmt()
    meta_ok = (
        subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=REPO_ROOT,
            capture_output=True,
            check=False,
        ).returncode
        == 0
    )
    if not meta_ok:
        return _run_direct_rustfmt(check=check, nightly=nightly)

    for manifest in (REPO_ROOT / "Cargo.toml", REPO_ROOT / "fuzz" / "Cargo.toml"):
        if not manifest.is_file():
            continue
        cmd = ["cargo"]
        if nightly:
            cmd.append("+nightly")
        cmd.extend(["fmt", "--manifest-path", str(manifest)])
        if check:
            cmd.extend(["--", "--check"])
        rc = subprocess.run(cmd, cwd=REPO_ROOT, check=False).returncode
        if rc != 0:
            return rc
    return 0


def _validate_tracked_json_files() -> int:
    listed = subprocess.run(
        ["git", "ls-files", "*.json"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if listed.returncode != 0:
        return 0
    for rel in listed.stdout.splitlines():
        path = REPO_ROOT / rel.strip()
        if not path.is_file():
            continue
        try:
            json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as exc:
            print(f"Invalid JSON in `{rel}`: {exc}", file=sys.stderr)
            return 1
    return 0


def cmd_prettier(patterns: list[str], check: bool) -> int:
    prettier_bin = shutil.which("prettier")
    if prettier_bin:
        mode_flag = "--check" if check else "--write"
        return subprocess.run(
            [
                prettier_bin,
                mode_flag,
                "--no-error-on-unmatched-pattern",
                "--ignore-path",
                ".gitignore",
                *patterns,
            ],
            cwd=REPO_ROOT,
            check=False,
        ).returncode
    if check and any(pat.endswith(".json") for pat in patterns):
        rc = _validate_tracked_json_files()
        if rc != 0:
            return rc
    print("prettier not installed; skipping Prettier pass.")
    return 0


def cmd_fmt_check() -> int:
    rc = cmd_fmt_rust(check=True)
    if rc != 0:
        return rc
    rc = subprocess.run(
        [
            "dart",
            "format",
            "--output=none",
            "--set-exit-if-changed",
            "lib",
            "test",
            "integration_test",
        ],
        cwd=REPO_ROOT / "flutter_app",
        check=False,
    ).returncode
    if rc != 0:
        return rc
    if shutil.which("taplo"):
        rc = subprocess.run(["taplo", "check"], cwd=REPO_ROOT, check=False).returncode
        if rc != 0:
            return rc
    if shutil.which("just"):
        rc = subprocess.run(
            ["just", "--unstable", "--fmt", "--check"],
            cwd=REPO_ROOT,
            check=False,
        ).returncode
        if rc != 0:
            return rc
    return cmd_prettier(["**/*.json", "**/*.md"], check=True)


def _load_self_tests_module():
    if __package__:
        from . import dev_tasks_tests

        return dev_tasks_tests
    import dev_tasks_tests

    return dev_tasks_tests


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Filmic Justfile helper commands.")
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run all dev_tasks self-tests and exit.",
    )
    sub = parser.add_subparsers(dest="command", required=False)

    p_rel = sub.add_parser("build-rust-release")
    p_rel.add_argument("--jobs", type=int, default=4)
    p_rel.add_argument("--locked", action="store_true")

    p_cli = sub.add_parser("build-rust-cli")
    p_cli.add_argument("--jobs", type=int, default=4)
    p_cli.add_argument("--locked", action="store_true")

    p_web_wasm = sub.add_parser("build-rust-web")
    p_web_wasm.add_argument("--jobs", type=int, default=4)
    p_web_wasm.add_argument("--locked", action="store_true")
    p_web_wasm.add_argument("--skip-stretch-check", action="store_true")

    p_ndk = sub.add_parser("build-rust-android")
    p_ndk.add_argument("--abi", default="arm64-v8a")
    p_ndk.add_argument("--jobs", type=int, default=4)

    p_clippy = sub.add_parser("rust-clippy")
    p_clippy.add_argument("--jobs", type=int, default=4)

    p_phone = sub.add_parser("test-rust-phone")
    p_phone.add_argument("--test", default="pipeline_test")
    p_phone.add_argument("--jobs", type=int, default=4)
    p_phone.add_argument("--serial", default=None)
    p_phone.add_argument("--self-test", action="store_true")

    p_web = sub.add_parser("serve-web")
    p_web.add_argument("--port", type=int, default=8080)

    p_pull = sub.add_parser("pull-photos")
    p_pull.add_argument("--limit", type=int, default=10)
    p_pull.add_argument("--serial", default=None)
    p_pull.add_argument("--self-test", action="store_true")

    p_cool = sub.add_parser("cooldown-phone")
    p_cool.add_argument("--serial", default=None)

    p_fmt_rust = sub.add_parser("fmt-rust")
    p_fmt_rust.add_argument("--check", action="store_true")

    p_prettier = sub.add_parser("prettier")
    p_prettier.add_argument("--check", action="store_true")
    p_prettier.add_argument("patterns", nargs="+")

    sub.add_parser("fmt-check")

    p_web_worker = sub.add_parser("check-web-worker")
    p_web_worker.add_argument(
        "--tsconfig",
        type=Path,
        default=WEB_WORKER_TSCONFIG,
    )
    p_web_worker.add_argument(
        "--output",
        type=Path,
        default=WEB_WORKER_JS_OUTPUT,
    )
    p_web_worker.add_argument("--self-test", action="store_true")

    p_wasm_stretch = sub.add_parser("check-wasm-time-stretch")
    p_wasm_stretch.add_argument(
        "--script",
        type=Path,
        default=WASM_STRETCH_SCRIPT,
    )
    p_wasm_stretch.add_argument(
        "--pkg-dir",
        type=Path,
        default=WASM_PKG_DIR,
    )
    p_wasm_stretch.add_argument("--typecheck-only", action="store_true")

    p_flutter_test = sub.add_parser("test-flutter")
    p_flutter_test.add_argument(
        "--batch-size",
        type=int,
        default=FLUTTER_TEST_BATCH_SIZE,
    )
    p_flutter_test.add_argument(
        "--concurrency",
        type=int,
        default=FLUTTER_TEST_CONCURRENCY,
    )
    p_flutter_test.add_argument("extra_args", nargs=argparse.REMAINDER)

    args = parser.parse_args(argv)
    if args.self_test and args.command is None:
        return _load_self_tests_module().run_all_self_tests()
    if args.command is None:
        parser.error("the following arguments are required: command")
    if args.command == "build-rust-release":
        return cmd_build_rust_release(args.jobs, locked=args.locked)
    if args.command == "build-rust-cli":
        return cmd_build_rust_cli(args.jobs, locked=args.locked)
    if args.command == "build-rust-web":
        return cmd_build_rust_web(
            args.jobs,
            locked=args.locked,
            verify_stretch=not args.skip_stretch_check,
        )
    if args.command == "build-rust-android":
        return cmd_build_rust_android(args.abi, args.jobs)
    if args.command == "rust-clippy":
        return cmd_rust_clippy(args.jobs)
    if args.command == "test-rust-phone":
        if args.self_test:
            return _load_self_tests_module().run_test_rust_phone_self_tests()
        return cmd_test_rust_phone(args.test, args.jobs, serial=args.serial)
    if args.command == "serve-web":
        return cmd_serve_web(args.port)
    if args.command == "pull-photos":
        if args.self_test:
            return _load_self_tests_module().run_pull_photos_self_tests()
        return cmd_pull_photos(args.limit, serial=args.serial)
    if args.command == "cooldown-phone":
        return cmd_cooldown_phone(serial=args.serial)
    if args.command == "fmt-rust":
        return cmd_fmt_rust(args.check)
    if args.command == "prettier":
        return cmd_prettier(args.patterns, args.check)
    if args.command == "fmt-check":
        return cmd_fmt_check()
    if args.command == "check-web-worker":
        if args.self_test:
            return _load_self_tests_module().run_web_worker_self_tests()
        return cmd_check_web_worker(
            tsconfig_path=args.tsconfig,
            expected_js_path=args.output,
        )
    if args.command == "check-wasm-time-stretch":
        return cmd_check_wasm_time_stretch(
            script_path=args.script,
            pkg_dir=args.pkg_dir,
            typecheck_only=args.typecheck_only,
        )
    if args.command == "test-flutter":
        extra = list(args.extra_args)
        if extra and extra[0] == "--":
            extra = extra[1:]
        return cmd_test_flutter(args.batch_size, args.concurrency, extra)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
