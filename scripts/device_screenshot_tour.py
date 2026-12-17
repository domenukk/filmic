#!/usr/bin/env python3
"""Photograph every stop of the on-device Filmic screenshot tour.

Runs `integration_test/device_screenshot_tour_test.dart` on a connected iPhone
and captures one device screenshot for each `DEVICE_E2E INFO [shot] <name>`
line the tour prints (the tour holds every screen still for a few seconds).

Usage: python3 scripts/device_screenshot_tour.py <device-id> <output-dir>

The device must be unlocked and show no system prompt. The tour is sandboxed:
it uses a temporary roll and settings, so no existing photo is shown.
"""

from __future__ import annotations

import pathlib
import re
import subprocess
import sys
import time

SHOT_PATTERN = re.compile(r"DEVICE_E2E INFO \[shot\] (\d\d_[a-z0-9_]+)\s*$")
TOUR_TEST = "integration_test/device_screenshot_tour_test.dart"
SETTLE_SECONDS = 1.0
CAPTURE_TIMEOUT_SECONDS = 20


def capture(device_id: str, destination: pathlib.Path) -> bool:
    """Saves one device screenshot to `destination`; returns whether it worked."""
    result = subprocess.run(
        [
            "xcrun",
            "devicectl",
            "device",
            "capture",
            "screenshot",
            "--device",
            device_id,
            "--destination",
            str(destination),
        ],
        capture_output=True,
        text=True,
        timeout=CAPTURE_TIMEOUT_SECONDS,
        check=False,
    )
    if result.returncode != 0:
        print(f"capture failed for {destination.name}: {result.stderr.strip()}")
    return result.returncode == 0


def main() -> int:
    if len(sys.argv) != 3:
        print(__doc__)
        return 2
    device_id = sys.argv[1]
    out_dir = pathlib.Path(sys.argv[2])
    out_dir.mkdir(parents=True, exist_ok=True)
    app_dir = pathlib.Path(__file__).resolve().parent.parent / "flutter_app"

    # `--no-uninstall` keeps the installed app, and with it the user's roll and
    # permissions, when the tour finishes.
    tour = subprocess.Popen(
        ["flutter", "test", "--no-pub", "--no-uninstall", TOUR_TEST, "-d", device_id],
        cwd=app_dir,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    captured = 0
    exit_code = 1
    try:
        assert tour.stdout is not None
        for line in tour.stdout:
            sys.stdout.write(line)
            match = SHOT_PATTERN.search(line)
            if match is None:
                continue
            time.sleep(SETTLE_SECONDS)
            if capture(device_id, out_dir / f"{match.group(1)}.png"):
                captured += 1
        exit_code = tour.wait()
    finally:
        if tour.poll() is None:
            tour.terminate()
            try:
                tour.wait(timeout=5)
            except subprocess.TimeoutExpired:
                tour.kill()
                tour.wait()
    print(f"captured {captured} screenshot(s) into {out_dir}; tour exit={exit_code}")
    return exit_code


if __name__ == "__main__":
    sys.exit(main())
