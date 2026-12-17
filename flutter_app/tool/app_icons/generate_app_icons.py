#!/usr/bin/env python3
"""Regenerates all Filmic app icons from `assets/icons/filmic_app_icon.svg` (macOS host)."""

from __future__ import annotations

import argparse
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Final

MASTER_RASTER_PX: Final[int] = 2048
SVG_TO_PNG_LAYERS: Final[tuple[tuple[str, str], ...]] = (
    ("filmic_app_icon.svg", "master.png"),
    ("filmic_app_icon_background.svg", "background.png"),
    ("filmic_app_icon_foreground.svg", "foreground.png"),
    ("filmic_app_icon_round_foreground.svg", "round_foreground.png"),
)


def parse_args(argv: list[str] | None = None) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description=(
            "Regenerate all Filmic app icons from assets/icons/filmic_app_icon.svg "
            "(requires macOS swiftc and flutter_launcher_icons)."
        )
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    parse_args(argv)
    tool_dir = Path(__file__).resolve().parent
    app_dir = tool_dir.parent.parent
    icons_dir = app_dir / "assets" / "icons"

    with tempfile.TemporaryDirectory(prefix="filmic_icons_") as raw_tmp:
        tmp_dir = Path(raw_tmp)
        rasterizer = tmp_dir / "rasterize"
        subprocess.run(
            [sys.executable, str(tool_dir / "build_adaptive_svgs.py")],
            check=True,
        )
        subprocess.run(
            ["swiftc", "-O", "-o", str(rasterizer), str(tool_dir / "rasterize.swift")],
            check=True,
        )
        for svg_name, png_name in SVG_TO_PNG_LAYERS:
            subprocess.run(
                [
                    str(rasterizer),
                    str(icons_dir / svg_name),
                    str(tmp_dir / png_name),
                    str(MASTER_RASTER_PX),
                ],
                check=True,
            )
        subprocess.run(
            [sys.executable, str(tool_dir / "derive_icons.py"), "prepare", str(tmp_dir)],
            check=True,
        )
        subprocess.run(
            ["dart", "run", "flutter_launcher_icons"],
            cwd=app_dir,
            check=True,
        )
        subprocess.run(
            [
                sys.executable,
                str(tool_dir / "derive_icons.py"),
                "finalize",
                str(tmp_dir),
            ],
            check=True,
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
