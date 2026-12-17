#!/usr/bin/env python3
"""TypeScript Web Worker compilation and byte-parity checks for `scripts/dev_tasks.py`."""

from __future__ import annotations

from collections.abc import Callable
import difflib
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from typing import Final

REPO_ROOT: Final[Path] = Path(__file__).resolve().parent.parent
FLUTTER_APP_DIR: Final[Path] = REPO_ROOT / "flutter_app"
WEB_WORKER_DIR: Final[Path] = FLUTTER_APP_DIR / "tool" / "web_worker"
WEB_WORKER_TSCONFIG: Final[Path] = WEB_WORKER_DIR / "tsconfig.json"
WEB_WORKER_JS_FILENAME: Final[str] = "filmic_wasm_worker.js"
WEB_WORKER_JS_OUTPUT: Final[Path] = FLUTTER_APP_DIR / "web" / WEB_WORKER_JS_FILENAME
WEB_WORKER_TEMP_PREFIX: Final[str] = "filmic_web_worker_check_"
WEB_WORKER_DIFF_MAX_LINES: Final[int] = 80
WASM_STRETCH_SCRIPT: Final[Path] = REPO_ROOT / "scripts" / "verify_wasm_time_stretch.ts"
WASM_PKG_DIR: Final[Path] = FLUTTER_APP_DIR / "web" / "pkg"
WASM_STRETCH_TEMP_PREFIX: Final[str] = "filmic_wasm_stretch_check_"
WASM_REQUIRED_FILES: Final[tuple[str, ...]] = (
    "filmic_engine.js",
    "filmic_engine_bg.wasm",
)


def _resolve_tsc_command() -> list[str] | None:
    tsc_bin = shutil.which("tsc")
    if tsc_bin:
        return [tsc_bin]
    npx_bin = shutil.which("npx")
    if npx_bin:
        probe = subprocess.run(
            [npx_bin, "--no-install", "tsc", "--version"],
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        if probe.returncode == 0:
            return [npx_bin, "--no-install", "tsc"]
    return None


def _display_repo_path(path: Path) -> str:
    resolved = path.resolve()
    try:
        return resolved.relative_to(REPO_ROOT).as_posix()
    except ValueError:
        return resolved.as_posix()


def _compile_web_worker_js(
    tsc_cmd: list[str],
    tsconfig_path: Path,
) -> tuple[int, bytes | None]:
    with tempfile.TemporaryDirectory(prefix=WEB_WORKER_TEMP_PREFIX) as tmp_dir_str:
        compile_cmd = [
            *tsc_cmd,
            "-p",
            str(tsconfig_path),
            "--outDir",
            tmp_dir_str,
        ]
        proc = subprocess.run(
            compile_cmd,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            print(
                f"check-web-worker: TypeScript compilation failed (`{' '.join(compile_cmd)}`):",
                file=sys.stderr,
            )
            if proc.stdout:
                print(proc.stdout.rstrip(), file=sys.stderr)
            if proc.stderr:
                print(proc.stderr.rstrip(), file=sys.stderr)
            return proc.returncode, None

        compiled_js_path = Path(tmp_dir_str) / WEB_WORKER_JS_FILENAME
        if not compiled_js_path.is_file():
            print(
                f"check-web-worker: `tsc` succeeded but did not emit `{WEB_WORKER_JS_FILENAME}` in `{tmp_dir_str}`.",
                file=sys.stderr,
            )
            return 1, None
        return 0, compiled_js_path.read_bytes()


def _report_web_worker_drift(
    tsconfig_path: Path,
    expected_js_path: Path,
    expected_bytes: bytes,
    compiled_bytes: bytes,
) -> None:
    rel_tsconfig = _display_repo_path(tsconfig_path)
    rel_output = _display_repo_path(expected_js_path)
    print(
        f"check-web-worker: STALE `{rel_output}` does not match `tsc` output from `{rel_tsconfig}`.",
        file=sys.stderr,
    )
    expected_text = expected_bytes.decode("utf-8", errors="replace").splitlines(
        keepends=True
    )
    compiled_text = compiled_bytes.decode("utf-8", errors="replace").splitlines(
        keepends=True
    )
    diff_lines = list(
        difflib.unified_diff(
            expected_text,
            compiled_text,
            fromfile=f"committed/{rel_output}",
            tofile=f"tsc/{WEB_WORKER_JS_FILENAME}",
        )
    )
    if diff_lines:
        for line in diff_lines[:WEB_WORKER_DIFF_MAX_LINES]:
            sys.stderr.write(line)
        if len(diff_lines) > WEB_WORKER_DIFF_MAX_LINES:
            remaining = len(diff_lines) - WEB_WORKER_DIFF_MAX_LINES
            print(
                f"... ({remaining} additional diff line(s) omitted)",
                file=sys.stderr,
            )
    else:
        print(
            f"Byte-level mismatch (committed={len(expected_bytes)} bytes, tsc={len(compiled_bytes)} bytes).",
            file=sys.stderr,
        )
    print(f"Regenerate with: tsc -p {rel_tsconfig}", file=sys.stderr)


def cmd_check_web_worker(
    tsconfig_path: Path = WEB_WORKER_TSCONFIG,
    expected_js_path: Path = WEB_WORKER_JS_OUTPUT,
    resolve_tsc: Callable[[], list[str] | None] = _resolve_tsc_command,
) -> int:
    """Compiles the TypeScript Web Worker and enforces exact byte parity (fail-closed)."""
    if not tsconfig_path.is_file():
        print(
            f"check-web-worker: missing tsconfig `{_display_repo_path(tsconfig_path)}`.",
            file=sys.stderr,
        )
        return 1
    if not expected_js_path.is_file():
        print(
            f"check-web-worker: missing compiled worker `{_display_repo_path(expected_js_path)}`.",
            file=sys.stderr,
        )
        return 1

    tsc_cmd = resolve_tsc()
    if tsc_cmd is None:
        print(
            "check-web-worker: `tsc` (or local `npx --no-install tsc`) is required "
            f"to verify `{_display_repo_path(expected_js_path)}`; install TypeScript.",
            file=sys.stderr,
        )
        return 1

    try:
        expected_bytes = expected_js_path.read_bytes()
    except OSError as err:
        print(
            f"check-web-worker: failed to read `{_display_repo_path(expected_js_path)}`: {err}",
            file=sys.stderr,
        )
        return 1

    compile_rc, compiled_bytes = _compile_web_worker_js(tsc_cmd, tsconfig_path)
    if compile_rc != 0 or compiled_bytes is None:
        return compile_rc if compile_rc != 0 else 1

    if compiled_bytes == expected_bytes:
        print(
            f"check-web-worker: OK (`{_display_repo_path(expected_js_path)}` "
            f"matches `tsc` output, {len(compiled_bytes)} bytes)."
        )
        return 0

    _report_web_worker_drift(
        tsconfig_path=tsconfig_path,
        expected_js_path=expected_js_path,
        expected_bytes=expected_bytes,
        compiled_bytes=compiled_bytes,
    )
    return 1


def cmd_check_wasm_time_stretch(
    script_path: Path = WASM_STRETCH_SCRIPT,
    pkg_dir: Path = WASM_PKG_DIR,
    typecheck_only: bool = False,
) -> int:
    """Type-checks `scripts/verify_wasm_time_stretch.ts` and runs it against the WASM pkg."""
    if not script_path.is_file():
        print(
            f"check-wasm-time-stretch: missing `{_display_repo_path(script_path)}`.",
            file=sys.stderr,
        )
        return 1

    tsc_cmd = _resolve_tsc_command()
    if tsc_cmd is None:
        print(
            "check-wasm-time-stretch: `tsc` not found on PATH or via `npx --no-install`.",
            file=sys.stderr,
        )
        return 1

    with tempfile.TemporaryDirectory(prefix=WASM_STRETCH_TEMP_PREFIX) as tmp_dir_str:
        compile_cmd = [
            *tsc_cmd,
            "--target",
            "es2022",
            "--module",
            "commonjs",
            "--skipLibCheck",
            "--outDir",
            tmp_dir_str,
            str(script_path),
        ]
        compile_proc = subprocess.run(
            compile_cmd,
            cwd=REPO_ROOT,
            capture_output=True,
            text=True,
            check=False,
        )
        if compile_proc.returncode != 0:
            print(
                f"check-wasm-time-stretch: TypeScript compilation failed (`{' '.join(compile_cmd)}`):",
                file=sys.stderr,
            )
            if compile_proc.stdout:
                print(compile_proc.stdout.rstrip(), file=sys.stderr)
            if compile_proc.stderr:
                print(compile_proc.stderr.rstrip(), file=sys.stderr)
            return compile_proc.returncode

        if typecheck_only:
            print(
                f"check-wasm-time-stretch: OK (typecheck only, `{_display_repo_path(script_path)}`)."
            )
            return 0

        for name in WASM_REQUIRED_FILES:
            target = pkg_dir / name
            if not target.is_file():
                print(
                    f"check-wasm-time-stretch: missing `{_display_repo_path(target)}` "
                    "(build the wasm32 bundle first or pass --typecheck-only).",
                    file=sys.stderr,
                )
                return 1

        node_bin = shutil.which("node")
        if node_bin is None:
            print("check-wasm-time-stretch: `node` not found on PATH.", file=sys.stderr)
            return 1

        compiled_js = Path(tmp_dir_str) / f"{script_path.stem}.js"
        if not compiled_js.is_file():
            print(
                f"check-wasm-time-stretch: `tsc` did not emit `{compiled_js.name}`.",
                file=sys.stderr,
            )
            return 1

        run_proc = subprocess.run(
            [node_bin, str(compiled_js), str(pkg_dir)],
            cwd=REPO_ROOT,
            check=False,
        )
        return run_proc.returncode
