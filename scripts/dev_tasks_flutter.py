#!/usr/bin/env python3
"""Bounded-RSS batched `flutter test` runner for `scripts/dev_tasks.py`."""

from __future__ import annotations

from pathlib import Path
import shutil
import subprocess
import sys
from typing import Final

REPO_ROOT: Final[Path] = Path(__file__).resolve().parent.parent
FLUTTER_APP_DIR: Final[Path] = REPO_ROOT / "flutter_app"
FLUTTER_TEST_BATCH_SIZE: Final[int] = 30
FLUTTER_TEST_CONCURRENCY: Final[int] = 2
ISOLATED_HEAVY_FLUTTER_TESTS: Final[frozenset[str]] = frozenset(
    {
        "test/raw_editor_perspective_and_export_test.dart",
    }
)
FLUTTER_TEST_VALUE_OPTIONS: Final[frozenset[str]] = frozenset(
    {
        "-d",
        "--device-id",
        "-D",
        "--dart-define",
        "--dart-define-from-file",
        "--device-user",
        "--flavor",
        "-n",
        "--name",
        "-N",
        "--plain-name",
        "-t",
        "--tags",
        "-x",
        "--exclude-tags",
        "-P",
        "--preset",
        "--coverage-path",
        "--coverage-package",
        "-j",
        "--concurrency",
        "--test-randomize-ordering-seed",
        "--total-shards",
        "--shard-index",
        "-r",
        "--reporter",
        "--file-reporter",
        "--timeout",
        "--dds-port",
        "-p",
        "--platform",
    }
)


def _iter_flutter_test_files() -> list[str]:
    test_root = FLUTTER_APP_DIR / "test"
    if not test_root.is_dir():
        return []
    files = [
        path.relative_to(FLUTTER_APP_DIR).as_posix()
        for path in test_root.rglob("*_test.dart")
        if path.is_file()
    ]
    files.sort()
    return files


def _is_flutter_test_target(arg: str) -> bool:
    """Returns True when `arg` looks like a `.dart` test file or existing path under `flutter_app/`."""
    if not arg:
        return False
    if arg.endswith(".dart"):
        return True
    candidate = Path(arg)
    if candidate.is_absolute():
        return candidate.exists()
    return (FLUTTER_APP_DIR / candidate).exists()


def _has_explicit_flutter_test_targets(extra_args: list[str]) -> bool:
    """Parses `flutter test` flags, skipping option values, to detect explicit file/dir targets."""
    idx = 0
    positional_only = False
    while idx < len(extra_args):
        arg = extra_args[idx]
        if positional_only:
            if _is_flutter_test_target(arg):
                return True
            idx += 1
            continue
        if arg == "--":
            positional_only = True
            idx += 1
            continue
        if arg.startswith("-"):
            if "=" not in arg and arg in FLUTTER_TEST_VALUE_OPTIONS:
                idx += 2
            else:
                idx += 1
            continue
        if _is_flutter_test_target(arg):
            return True
        idx += 1
    return False


def cmd_test_flutter(
    batch_size: int,
    concurrency: int,
    extra_args: list[str],
) -> int:
    """Runs `flutter test --no-pub` in bounded disjoint batches (< 1 GB Peak RSS)."""
    effective_batch_size = max(1, batch_size)
    effective_concurrency = max(1, concurrency)
    flutter_bin = shutil.which("flutter") or "flutter"
    base_cmd = [
        flutter_bin,
        "test",
        "--no-pub",
        f"--concurrency={effective_concurrency}",
    ]
    has_explicit_targets = _has_explicit_flutter_test_targets(extra_args)
    if has_explicit_targets:
        return subprocess.run(
            base_cmd + extra_args,
            cwd=FLUTTER_APP_DIR,
            check=False,
        ).returncode

    test_files = _iter_flutter_test_files()
    if not test_files:
        print("No Flutter test files found under `flutter_app/test`.", file=sys.stderr)
        return 1

    regular_files = [
        path for path in test_files if path not in ISOLATED_HEAVY_FLUTTER_TESTS
    ]
    isolated_files = [
        path for path in test_files if path in ISOLATED_HEAVY_FLUTTER_TESTS
    ]
    batches: list[tuple[int, list[str]]] = [
        (
            effective_concurrency,
            regular_files[offset : offset + effective_batch_size],
        )
        for offset in range(0, len(regular_files), effective_batch_size)
    ]
    for heavy_file in isolated_files:
        batches.append((1, [heavy_file]))

    total_batches = len(batches)
    for idx, (batch_concurrency, batch) in enumerate(batches, start=1):
        print(
            f"[test-flutter] Batch {idx}/{total_batches} "
            f"({len(batch)} files, concurrency={batch_concurrency}: "
            f"{batch[0]} .. {batch[-1]})",
            flush=True,
        )
        batch_cmd = [
            flutter_bin,
            "test",
            "--no-pub",
            f"--concurrency={batch_concurrency}",
            *extra_args,
            *batch,
        ]
        rc = subprocess.run(
            batch_cmd,
            cwd=FLUTTER_APP_DIR,
            check=False,
        ).returncode
        if rc != 0:
            print(
                f"[test-flutter] Batch {idx}/{total_batches} failed with exit {rc}.",
                file=sys.stderr,
                flush=True,
            )
            return rc
    print(
        f"[test-flutter] All {total_batches} batches ({len(test_files)} files) passed.",
        flush=True,
    )
    return 0
