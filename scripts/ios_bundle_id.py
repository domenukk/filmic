#!/usr/bin/env python3
"""Resolves the iOS bundle identifier for the Filmic Runner target."""

from __future__ import annotations

from pathlib import Path
import re
import sys
from typing import Final

BUNDLE_ID_KEY: Final[str] = "FILMIC_IOS_BUNDLE_ID"
SIGNING_XCCONFIG_REL: Final[Path] = Path(
    "flutter_app/ios/Flutter/Signing.local.xcconfig"
)
ASSIGNMENT_RE: Final[re.Pattern[str]] = re.compile(
    rf"^\s*{re.escape(BUNDLE_ID_KEY)}\s*=\s*(\S+)"
)


def resolve_ios_bundle_id(repo_root: Path, default_id: str) -> str:
    """Returns the local xcconfig bundle-ID override when set, else `default_id`."""
    config_path = repo_root / SIGNING_XCCONFIG_REL
    if not config_path.is_file():
        return default_id
    override = ""
    for line in config_path.read_text(encoding="utf-8").splitlines():
        if match := ASSIGNMENT_RE.match(line):
            override = match.group(1).strip()
    return override or default_id


def main(argv: list[str]) -> int:
    if len(argv) < 2 or not argv[1].strip():
        print("usage: ios_bundle_id.py <default-bundle-id>", file=sys.stderr)
        return 2
    repo_root = Path(__file__).resolve().parent.parent
    print(resolve_ios_bundle_id(repo_root, argv[1].strip()))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
