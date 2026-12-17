#!/usr/bin/env python3
"""Unit tests for `scripts/dev_tasks.py` and `scripts/dev_tasks_web_worker.py`."""

from __future__ import annotations

from collections.abc import Callable
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

if __package__:
    from . import dev_tasks
    from . import dev_tasks_web_worker
else:
    _SCRIPTS_DIR = str(Path(__file__).resolve().parent)
    if _SCRIPTS_DIR not in sys.path:
        sys.path.insert(0, _SCRIPTS_DIR)
    import dev_tasks
    import dev_tasks_web_worker


class WebWorkerCheckTests(unittest.TestCase):
    """Self-tests verifying fail-closed missing-tsc, stale drift, and clean parity."""

    def _write_fake_tsc(self, directory: Path, emitted_js: str, exit_code: int) -> Path:
        script = directory / "fake_tsc.py"
        script.write_text(
            "import pathlib, sys\n"
            f"if {exit_code} != 0:\n"
            "    sys.stderr.write('simulated tsc failure\\n')\n"
            f"    raise SystemExit({exit_code})\n"
            "out_dir = pathlib.Path(sys.argv[sys.argv.index('--outDir') + 1])\n"
            f"(out_dir / {dev_tasks_web_worker.WEB_WORKER_JS_FILENAME!r}).write_text({emitted_js!r}, encoding='utf-8')\n",
            encoding="utf-8",
        )
        return script

    def _run_captured(
        self,
        tsconfig: Path,
        output_js: Path,
        resolve_tsc: Callable[[], list[str] | None],
    ) -> tuple[int, str, str]:
        out_buf = io.StringIO()
        err_buf = io.StringIO()
        prev_out, prev_err = sys.stdout, sys.stderr
        try:
            sys.stdout, sys.stderr = out_buf, err_buf
            rc = dev_tasks_web_worker.cmd_check_web_worker(
                tsconfig_path=tsconfig,
                expected_js_path=output_js,
                resolve_tsc=resolve_tsc,
            )
        finally:
            sys.stdout, sys.stderr = prev_out, prev_err
        return rc, out_buf.getvalue(), err_buf.getvalue()

    def test_clean_parity_and_stale_drift(self) -> None:
        with tempfile.TemporaryDirectory(
            prefix=dev_tasks_web_worker.WEB_WORKER_TEMP_PREFIX
        ) as tmp:
            root = Path(tmp)
            tsconfig = root / "tsconfig.json"
            output_js = root / dev_tasks_web_worker.WEB_WORKER_JS_FILENAME
            tsconfig.write_text("{}", encoding="utf-8")
            fresh_js = '"use strict";\nconst v = 1;\n'
            output_js.write_text(fresh_js, encoding="utf-8")
            fake_tsc = self._write_fake_tsc(root, fresh_js, exit_code=0)

            rc_ok, stdout_ok, stderr_ok = self._run_captured(
                tsconfig, output_js, lambda: [sys.executable, str(fake_tsc)]
            )
            self.assertEqual(rc_ok, 0)
            self.assertIn("check-web-worker: OK", stdout_ok)
            self.assertEqual(stderr_ok, "")

            output_js.write_text('"use strict";\nconst v = 999;\n', encoding="utf-8")
            rc_stale, _, stderr_stale = self._run_captured(
                tsconfig, output_js, lambda: [sys.executable, str(fake_tsc)]
            )
            self.assertEqual(rc_stale, 1)
            self.assertIn("STALE", stderr_stale)
            self.assertIn("Regenerate with: tsc -p", stderr_stale)

    def test_missing_tsc_and_compile_error_fail_closed(self) -> None:
        with tempfile.TemporaryDirectory(
            prefix=dev_tasks_web_worker.WEB_WORKER_TEMP_PREFIX
        ) as tmp:
            root = Path(tmp)
            tsconfig = root / "tsconfig.json"
            output_js = root / dev_tasks_web_worker.WEB_WORKER_JS_FILENAME
            tsconfig.write_text("{}", encoding="utf-8")
            output_js.write_text('"use strict";\n', encoding="utf-8")

            rc_missing, _, stderr_missing = self._run_captured(
                tsconfig, output_js, lambda: None
            )
            self.assertEqual(rc_missing, 1)
            self.assertIn("is required", stderr_missing)

            bad_tsc = self._write_fake_tsc(root, "", exit_code=2)
            rc_err, _, stderr_err = self._run_captured(
                tsconfig, output_js, lambda: [sys.executable, str(bad_tsc)]
            )
            self.assertEqual(rc_err, 2)
            self.assertIn("simulated tsc failure", stderr_err)


class TestRustPhoneDiscoveryTests(unittest.TestCase):
    """Self-tests verifying JSON artifact parsing, build-dir fallback, and ADB selection."""

    def test_parse_cargo_json_executable(self) -> None:
        lines = "\n".join(
            [
                "non-json diagnostic line",
                json.dumps(
                    {
                        "reason": "compiler-artifact",
                        "target": {"name": "other"},
                        "executable": "/tmp/other",
                    }
                ),
                json.dumps(
                    {
                        "reason": "compiler-artifact",
                        "target": {"name": "pipeline_test"},
                        "executable": None,
                    }
                ),
                json.dumps(
                    {
                        "reason": "compiler-artifact",
                        "target": {"name": "pipeline_test"},
                        "executable": "/tmp/target/aarch64-linux-android/debug/build/filmic_engine/abc/out/pipeline_test-abc",
                    }
                ),
            ]
        )
        found = dev_tasks._parse_cargo_test_executable(lines, "pipeline_test")
        self.assertEqual(
            found,
            Path(
                "/tmp/target/aarch64-linux-android/debug/build/filmic_engine/abc/out/pipeline_test-abc"
            ),
        )
        self.assertIsNone(dev_tasks._parse_cargo_test_executable(lines, "missing_test"))

    def test_fallback_finds_deps_and_build_dir_layouts(self) -> None:
        with tempfile.TemporaryDirectory(prefix="filmic_phone_disc_") as tmp:
            target_root = Path(tmp)
            deps_bin = (
                target_root
                / dev_tasks.ANDROID_TEST_TARGET_TRIPLE
                / dev_tasks.ANDROID_TEST_PROFILE_DIR
                / "deps"
                / "pipeline_test-111"
            )
            deps_bin.parent.mkdir(parents=True)
            deps_bin.write_bytes(b"elf")
            deps_bin.chmod(0o755)
            os.utime(deps_bin, (1000, 1000))
            self.assertEqual(
                dev_tasks._find_android_test_binary_fallback(
                    target_root, "pipeline_test"
                ),
                deps_bin,
            )

            out_dir = (
                target_root
                / dev_tasks.ANDROID_TEST_TARGET_TRIPLE
                / dev_tasks.ANDROID_TEST_PROFILE_DIR
                / "build"
                / dev_tasks.ANDROID_TEST_PACKAGE_DIR
                / "222"
                / "out"
            )
            out_dir.mkdir(parents=True)
            depfile = out_dir / "pipeline_test-222.d"
            depfile.write_text("deps", encoding="utf-8")
            depfile.chmod(0o755)
            new_bin = out_dir / "pipeline_test-222"
            new_bin.write_bytes(b"elf2")
            new_bin.chmod(0o755)
            os.utime(new_bin, (2000, 2000))
            self.assertEqual(
                dev_tasks._find_android_test_binary_fallback(
                    target_root, "pipeline_test"
                ),
                new_bin,
            )

    def test_adb_prefix_resolution(self) -> None:
        self.assertEqual(
            dev_tasks._resolve_adb_prefix(serial="dev-explicit", env={}),
            ["adb", "-s", "dev-explicit"],
        )
        self.assertEqual(
            dev_tasks._resolve_adb_prefix(
                env={dev_tasks.ADB_ENV_SERIAL_KEY: "dev-env"}
            ),
            ["adb", "-s", "dev-env"],
        )
        single = "List of devices attached\ndev-only\tdevice\n"
        self.assertEqual(
            dev_tasks._resolve_adb_prefix(env={}, adb_devices_stdout=single),
            ["adb", "-s", "dev-only"],
        )
        multi = "List of devices attached\ndev-offline\toffline\ndev-first\tdevice\ndev-second\tdevice\n"
        self.assertEqual(
            dev_tasks._resolve_adb_prefix(env={}, adb_devices_stdout=multi),
            ["adb", "-s", "dev-first"],
        )
        empty = "List of devices attached\n\n"
        self.assertEqual(
            dev_tasks._resolve_adb_prefix(env={}, adb_devices_stdout=empty), ["adb"]
        )


class PullPhotosAdbTests(unittest.TestCase):
    """Self-tests verifying `cmd_pull_photos` targets the resolved ADB serial on multi-device hosts."""

    def test_pull_photos_uses_resolved_adb_prefix_across_multi_device_and_explicit_serial(
        self,
    ) -> None:
        multi_devices = (
            "List of devices attached\n"
            "dev-offline\toffline\n"
            "pixel-fold-01\tdevice\n"
            "pixel-9-02\tdevice\n"
        )
        remote_listing = (
            "/sdcard/DCIM/Filmic/IMG_001.jpg\n"
            "/sdcard/DCIM/Filmic/IMG_002.dng\n"
            "/sdcard/DCIM/Filmic/IMG_003.webp\n"
        )

        def make_recording_runner(
            recorded: list[list[str]],
        ) -> Callable[..., subprocess.CompletedProcess[str]]:
            def _run(
                cmd: list[str], **_kwargs: object
            ) -> subprocess.CompletedProcess[str]:
                recorded.append(list(cmd))
                if "shell" in cmd:
                    return subprocess.CompletedProcess(
                        cmd, 0, stdout=remote_listing, stderr=""
                    )
                return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

            return _run

        with tempfile.TemporaryDirectory(prefix="filmic_pull_photos_") as tmp:
            captures_dir = Path(tmp) / "captures"

            # 1. Multiple online ADB devices auto-select the first online serial via `-s`.
            multi_cmds: list[list[str]] = []
            rc_multi = dev_tasks.cmd_pull_photos(
                limit=2,
                captures_dir=captures_dir,
                env={},
                adb_devices_stdout=multi_devices,
                runner=make_recording_runner(multi_cmds),
            )
            self.assertEqual(rc_multi, 0)
            self.assertEqual(len(multi_cmds), 3)
            self.assertEqual(
                multi_cmds[0],
                [
                    "adb",
                    "-s",
                    "pixel-fold-01",
                    "shell",
                    dev_tasks.PULL_PHOTOS_LS_SHELL_CMD,
                ],
            )
            self.assertEqual(
                multi_cmds[1],
                [
                    "adb",
                    "-s",
                    "pixel-fold-01",
                    "pull",
                    "/sdcard/DCIM/Filmic/IMG_001.jpg",
                    str(captures_dir),
                ],
            )
            self.assertEqual(
                multi_cmds[2],
                [
                    "adb",
                    "-s",
                    "pixel-fold-01",
                    "pull",
                    "/sdcard/DCIM/Filmic/IMG_002.dng",
                    str(captures_dir),
                ],
            )

            # 2. Explicit `--serial` overrides `ANDROID_SERIAL` and multi-device default.
            explicit_cmds: list[list[str]] = []
            rc_explicit = dev_tasks.cmd_pull_photos(
                limit=1,
                serial="pixel-9-02",
                captures_dir=captures_dir,
                env={dev_tasks.ADB_ENV_SERIAL_KEY: "pixel-env-99"},
                adb_devices_stdout=multi_devices,
                runner=make_recording_runner(explicit_cmds),
            )
            self.assertEqual(rc_explicit, 0)
            self.assertEqual(
                explicit_cmds[0][:3],
                ["adb", "-s", "pixel-9-02"],
            )
            self.assertEqual(
                explicit_cmds[1][:4],
                ["adb", "-s", "pixel-9-02", "pull"],
            )

            # 3. `ANDROID_SERIAL` env variable pins the target device without calling `adb devices`.
            env_cmds: list[list[str]] = []
            rc_env = dev_tasks.cmd_pull_photos(
                limit=1,
                captures_dir=captures_dir,
                env={dev_tasks.ADB_ENV_SERIAL_KEY: "pixel-env-99"},
                runner=make_recording_runner(env_cmds),
            )
            self.assertEqual(rc_env, 0)
            self.assertEqual(env_cmds[0][:3], ["adb", "-s", "pixel-env-99"])
            self.assertEqual(env_cmds[1][:4], ["adb", "-s", "pixel-env-99", "pull"])

    def test_android_cooldown_runs_in_finally_and_survives_step_timeout(self) -> None:
        recorded_cmds: list[list[str]] = []
        recorded_timeouts: list[float | None] = []

        def fake_runner(
            cmd: list[str], **kwargs: object
        ) -> subprocess.CompletedProcess[str]:
            recorded_cmds.append(cmd)
            timeout = kwargs.get("timeout")
            recorded_timeouts.append(
                timeout if isinstance(timeout, (int, float)) else None
            )
            if "push" in cmd:
                return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")
            if "pipeline_test" in " ".join(cmd) and "rm" not in cmd:
                return subprocess.CompletedProcess(cmd, 1, stdout="", stderr="failed")
            if "svc" in cmd:
                raise subprocess.TimeoutExpired(
                    cmd, dev_tasks.ANDROID_COOLDOWN_CMD_TIMEOUT_SECONDS
                )
            return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

        rc = dev_tasks._execute_android_test_binary(
            ["adb", "-s", "device-test-01"],
            Path("/tmp/pipeline_test"),
            runner=fake_runner,
        )
        self.assertEqual(rc, 1)
        shell_suffixes = [
            cmd[4:] for cmd in recorded_cmds if len(cmd) >= 4 and cmd[3] == "shell"
        ]
        self.assertIn(
            ["am", "force-stop", dev_tasks.ANDROID_APP_PACKAGE_ID], shell_suffixes
        )
        self.assertIn(["svc", "power", "stayon", "false"], shell_suffixes)
        self.assertIn(
            ["settings", "put", "global", "stay_on_while_plugged_in", "0"],
            shell_suffixes,
        )
        self.assertIn(
            [
                "settings",
                "put",
                "system",
                "screen_off_timeout",
                dev_tasks.ANDROID_COOLDOWN_SCREEN_TIMEOUT_MS,
            ],
            shell_suffixes,
        )
        self.assertIn(["input", "keyevent", "KEYCODE_SLEEP"], shell_suffixes)
        cooldown_timeouts = recorded_timeouts[
            -len(dev_tasks.ANDROID_COOLDOWN_SHELL_STEPS) :
        ]
        self.assertTrue(
            all(
                t == dev_tasks.ANDROID_COOLDOWN_CMD_TIMEOUT_SECONDS
                for t in cooldown_timeouts
            ),
            cooldown_timeouts,
        )


def _run_suite(test_cases: tuple[type[unittest.TestCase], ...], label: str) -> int:
    loader = unittest.defaultTestLoader
    suite = unittest.TestSuite(
        [loader.loadTestsFromTestCase(case) for case in test_cases]
    )
    result = unittest.TextTestRunner(stream=sys.stderr, verbosity=2).run(suite)
    if not result.wasSuccessful():
        return 1
    print(f"{label} self-tests: OK ({result.testsRun} passed).")
    return 0


def run_web_worker_self_tests() -> int:
    return _run_suite((WebWorkerCheckTests,), "check-web-worker")


def run_test_rust_phone_self_tests() -> int:
    return _run_suite((TestRustPhoneDiscoveryTests,), "test-rust-phone")


def run_pull_photos_self_tests() -> int:
    return _run_suite((PullPhotosAdbTests,), "pull-photos")


def run_all_self_tests() -> int:
    return _run_suite(
        (WebWorkerCheckTests, TestRustPhoneDiscoveryTests, PullPhotosAdbTests),
        "dev_tasks",
    )


if __name__ == "__main__":
    raise SystemExit(run_all_self_tests())
