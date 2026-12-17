#!/usr/bin/env python3
"""Assembles the static GitHub Pages bundle in `_site/` (or `--out <dir>`).

Layout:
  <out>/.nojekyll
  <out>/index.html, styles.css, 404.html   <- from site/
  <out>/screenshots/*                       <- from docs/screenshots/
  <out>/icon.png, favicon.png               <- from flutter_app/web/
  <out>/app/*                               <- from flutter_app/build/web/
"""

from __future__ import annotations

import argparse
from pathlib import Path
import shutil
import sys

REPO_ROOT = Path(__file__).resolve().parent.parent
SITE_DIR = REPO_ROOT / "site"
SCREENSHOTS_DIR = REPO_ROOT / "docs" / "screenshots"
WEB_BUILD_DIR = REPO_ROOT / "flutter_app" / "build" / "web"
WEB_ASSETS_DIR = REPO_ROOT / "flutter_app" / "web"


DEFAULT_BASE_PATH = "/filmic"


def normalize_base_path(raw: str) -> str:
    stripped = raw.strip().strip("/")
    return f"/{stripped}" if stripped else ""


def assemble(
    out_dir: Path,
    *,
    require_app: bool = True,
    base_path: str = DEFAULT_BASE_PATH,
) -> None:
    if not SITE_DIR.is_dir():
        raise FileNotFoundError(f"Missing landing page directory: {SITE_DIR}")
    if not SCREENSHOTS_DIR.is_dir():
        raise FileNotFoundError(f"Missing screenshots directory: {SCREENSHOTS_DIR}")
    if require_app and not (WEB_BUILD_DIR / "index.html").is_file():
        raise FileNotFoundError(
            f"Missing Flutter web build at {WEB_BUILD_DIR}; run `flutter build web` first."
        )

    norm_base = normalize_base_path(base_path)

    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)
    (out_dir / ".nojekyll").write_text("", encoding="utf-8")

    for item in SITE_DIR.iterdir():
        dst = out_dir / item.name
        if item.is_dir():
            shutil.copytree(item, dst)
        elif item.name == "404.html" and norm_base != DEFAULT_BASE_PATH:
            content = item.read_text(encoding="utf-8")
            dst.write_text(
                content.replace(f'"{DEFAULT_BASE_PATH}/', f'"{norm_base}/'),
                encoding="utf-8",
            )
        else:
            shutil.copy2(item, dst)

    shutil.copytree(SCREENSHOTS_DIR, out_dir / "screenshots")
    shutil.copy2(WEB_ASSETS_DIR / "icons" / "Icon-192.png", out_dir / "icon.png")
    shutil.copy2(WEB_ASSETS_DIR / "favicon.png", out_dir / "favicon.png")

    if require_app:
        shutil.copytree(WEB_BUILD_DIR, out_dir / "app")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--out", default="_site", help="Output directory (default: _site)"
    )
    parser.add_argument(
        "--base-path",
        default=DEFAULT_BASE_PATH,
        help="Deployed URL base path for root-relative 404.html links (default: /filmic)",
    )
    parser.add_argument(
        "--skip-app",
        action="store_true",
        help="Assemble only the landing page without requiring flutter_app/build/web",
    )
    args = parser.parse_args()
    out_path = Path(args.out)
    if not out_path.is_absolute():
        out_path = REPO_ROOT / out_path
    assemble(out_path, require_app=not args.skip_app, base_path=args.base_path)
    print(f"Assembled GitHub Pages site at {out_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
