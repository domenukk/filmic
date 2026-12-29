#!/usr/bin/env python3
"""Generates `THIRD_PARTY_LICENSES.txt` and enforces permissive-only Rust dependencies."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import difflib
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
from typing import Final
import unittest

sys.dont_write_bytecode = True

REPO_ROOT: Final[Path] = Path(__file__).resolve().parent.parent
DEFAULT_OUT_REL: Final[Path] = Path("flutter_app/assets/licenses/THIRD_PARTY_LICENSES.txt")
MAX_OUTPUT_LINES: Final[int] = 1199
WARN_OUTPUT_LINES: Final[int] = 1000
DIFF_PREVIEW_LINES: Final[int] = 40
LICENSE_FILE_READ_BYTES: Final[int] = 8192

SPDX_TOKEN_RE: Final[re.Pattern[str]] = re.compile(r"\(|\)|/|[A-Za-z0-9.+-]+")
DISALLOWED_LICENSE_PREFIXES: Final[tuple[str, ...]] = (
    "LGPL", "GPL", "AGPL", "MPL", "EUPL", "SSPL", "CPL", "EPL", "CDDL", "CC-BY-SA", "BSL",
)
DISALLOWED_LICENSE_EXACT: Final[frozenset[str]] = frozenset({"NONE", "UNLICENSED"})
LICENSE_FILE_SIGNATURES: Final[tuple[tuple[str, tuple[str, ...]], ...]] = (
    ("Apache-2.0", ("apache license", "version 2.0")),
    ("MIT", ("mit license", "permission is hereby granted, free of charge")),
    ("MIT", ("permission is hereby granted, free of charge", "without restriction")),
    ("BSD-3-Clause", ("redistribution and use in source and binary forms", "neither the name")),
    ("BSD-2-Clause", ("redistribution and use in source and binary forms",)),
    ("Zlib", ("this software is provided 'as-is'", "altered source versions must be plainly marked")),
    ("ISC", ("isc license", "permission to use, copy, modify")),
    ("Unicode-3.0", ("unicode license v3",)),
    ("MPL-2.0", ("mozilla public license", "version 2.0")),
    ("AGPL-3.0", ("gnu affero general public license",)),
    ("LGPL-2.1", ("gnu lesser general public license",)),
    ("GPL-3.0", ("gnu general public license",)),
)

_BSD_DISCLAIMER: Final[str] = """THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS" AND ANY EXPRESS OR
IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS FOR A PARTICULAR PURPOSE ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR
CONTRIBUTORS BE LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES; LOSS OF USE,
DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER
IN CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT
OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE."""

BSD_3_CLAUSE_TEXT: Final[str] = f"""BSD 3-Clause License (SPDX: BSD-3-Clause)
Copyright (c) Respective Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted
provided that the following conditions are met:
1. Redistributions of source code must retain the above copyright notice, this list of conditions
   and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of
   conditions and the following disclaimer in the documentation and/or other materials provided
   with the distribution.
3. Neither the name of the copyright holder nor the names of its contributors may be used to
   endorse or promote products derived from this software without specific prior written permission.

{_BSD_DISCLAIMER}"""

BSD_2_CLAUSE_TEXT: Final[str] = f"""BSD 2-Clause License (SPDX: BSD-2-Clause)
Copyright (c) Respective Authors. All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted
provided that the following conditions are met:
1. Redistributions of source code must retain the above copyright notice, this list of conditions
   and the following disclaimer.
2. Redistributions in binary form must reproduce the above copyright notice, this list of
   conditions and the following disclaimer in the documentation and/or other materials provided
   with the distribution.

{_BSD_DISCLAIMER}"""

ZLIB_TEXT: Final[str] = """zlib License (SPDX: Zlib)
Copyright (c) Respective Authors.

This software is provided 'as-is', without any express or implied warranty. In
no event will the authors be held liable for any damages arising from the use of
this software. Permission is granted to anyone to use this software for any
purpose, including commercial applications, and to alter it and redistribute it
freely, subject to the following restrictions:
1. The origin of this software must not be misrepresented; you must not claim
   that you wrote the original software. If you use this software in a product,
   an acknowledgment in the product documentation would be appreciated.
2. Altered source versions must be plainly marked as such, and must not be
   misrepresented as being the original software.
3. This notice may not be removed or altered from any source distribution."""

ISC_TEXT: Final[str] = """ISC License (SPDX: ISC)
Copyright (c) Respective Authors.

Permission to use, copy, modify, and/or distribute this software for any purpose
with or without fee is hereby granted, provided that the above copyright notice
and this permission notice appear in all copies.

THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES WITH
REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF MERCHANTABILITY AND
FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR ANY SPECIAL, DIRECT, INDIRECT,
OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE,
DATA OR PROFITS, WHETHER IN AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS
ACTION, ARISING OUT OF OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS
SOFTWARE."""

UNICODE_3_0_TEXT: Final[str] = """Unicode License v3 (SPDX: Unicode-3.0)
Copyright (c) 1991-2026 Unicode, Inc. All rights reserved.

Permission is hereby granted, free of charge, to any person obtaining a copy of
data files and any associated documentation (the "Data Files") or software and
any associated documentation (the "Software") to deal in the Data Files or
Software without restriction, including without limitation the rights to use,
copy, modify, merge, publish, distribute, and/or sell copies of the Data Files
or Software, and to permit persons to whom the Data Files or Software are
furnished to do so, provided that either (a) this copyright and permission
notice appear with all copies of the Data Files or Software, or (b) this
copyright and permission notice appear in associated Documentation.

THE DATA FILES AND SOFTWARE ARE PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF THIRD
PARTY RIGHTS. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR HOLDERS INCLUDED IN THIS
NOTICE BE LIABLE FOR ANY CLAIM, OR ANY SPECIAL INDIRECT OR CONSEQUENTIAL DAMAGES,
OR ANY DAMAGES WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN
AN ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF OR IN
CONNECTION WITH THE USE OR PERFORMANCE OF THE DATA FILES OR SOFTWARE."""

HEADER_NOTICE: Final[str] = """Filmic — Third-Party Software & Asset Licenses
==============================================

Generated deterministically by `scripts/generate_licenses.py`.
For multi-licensed dependencies, Filmic elects the permissive branch(es) shown
below (no copyleft-only crates are permitted).

Additional Bundled & Platform Components
----------------------------------------
- androidx.media3 (media3-muxer, media3-container) | Apache-2.0 | https://github.com/androidx/media
- Filmic bundled 33^3 .cube LUTs (original works) | Apache-2.0 | https://github.com/domenukk/filmic
- Flutter SDK & Dart packages | See Flutter runtime license registry entries

Rust & Native Dependencies (Cargo.lock)
---------------------------------------"""


@dataclass(frozen=True)
class CrateLicense:
    """Resolved third-party crate license record."""

    name: str
    version: str
    elected_license: str
    repository: str


class _SpdxParser:
    """Minimal recursive-descent parser evaluating permissive SPDX branches."""

    def __init__(self, tokens: list[str]) -> None:
        self._tokens = tokens
        self._pos = 0

    def parse(self) -> tuple[str, bool] | None:
        if not self._tokens:
            return None
        result = self._parse_or()
        if self._pos != len(self._tokens):
            return None
        return result

    def _peek(self) -> str | None:
        return self._tokens[self._pos] if self._pos < len(self._tokens) else None

    def _is_op(self, op: str) -> bool:
        tok = self._peek()
        return tok is not None and ((op == "OR" and tok == "/") or tok.upper() == op)

    def _parse_or(self) -> tuple[str, bool] | None:
        branches = [self._parse_and()]
        while self._is_op("OR"):
            self._pos += 1
            branches.append(self._parse_and())
        elected = list(dict.fromkeys(text for b in branches if b is not None for text, _ in (b,)))
        if not elected:
            return None
        return (elected[0], False) if len(elected) == 1 else (" OR ".join(elected), True)

    def _parse_and(self) -> tuple[str, bool] | None:
        terms = [self._parse_primary()]
        while self._is_op("AND"):
            self._pos += 1
            terms.append(self._parse_primary())
        if any(term is None for term in terms):
            return None
        formatted: list[str] = []
        for term in terms:
            assert term is not None
            text, is_or = term
            formatted.append(f"({text})" if is_or and len(terms) > 1 else text)
        return (" AND ".join(formatted), False)

    def _parse_primary(self) -> tuple[str, bool] | None:
        tok = self._peek()
        if tok is None:
            return None
        if tok == "(":
            self._pos += 1
            inner = self._parse_or()
            if self._peek() != ")":
                raise ValueError("unclosed parenthesis in SPDX expression")
            self._pos += 1
            return inner
        if tok in {")", "/"} or tok.upper() in {"OR", "AND", "WITH"}:
            raise ValueError(f"unexpected token {tok!r} in SPDX expression")
        self._pos += 1
        base = tok
        label = base
        if self._is_op("WITH"):
            self._pos += 1
            exc = self._peek()
            if exc is None or exc in {"(", ")", "/"}:
                raise ValueError("missing exception after WITH")
            self._pos += 1
            label = f"{base} WITH {exc}"
        if is_disallowed_license_id(base):
            return None
        return (label, False)


def is_disallowed_license_id(license_id: str) -> bool:
    """Returns True when a single SPDX license identifier is disallowed."""
    upper = license_id.strip().upper()
    if not upper or upper in DISALLOWED_LICENSE_EXACT:
        return True
    return any(upper.startswith(prefix) for prefix in DISALLOWED_LICENSE_PREFIXES)


def elect_permissive_license(expr: str) -> str | None:
    """Returns the elected permissive SPDX expression, or None if none satisfies policy."""
    tokens = SPDX_TOKEN_RE.findall(expr)
    if not tokens:
        return None
    try:
        parsed = _SpdxParser(tokens).parse()
    except ValueError:
        return None
    return parsed[0] if parsed is not None else None


def detect_license_from_file(path: Path) -> str | None:
    """Infers a standard SPDX identifier from a crate's declared `license_file`."""
    try:
        snippet = path.read_bytes()[:LICENSE_FILE_READ_BYTES].decode("utf-8", errors="replace")
    except OSError:
        return None
    normalized = " ".join(snippet.lower().split())
    for spdx_id, needles in LICENSE_FILE_SIGNATURES:
        if all(needle in normalized for needle in needles):
            return spdx_id
    return None


def _cargo_env() -> dict[str, str]:
    env = dict(os.environ)
    cargo_bin = str(Path.home() / ".cargo" / "bin")
    extra = [cargo_bin] if os.name == "nt" else [cargo_bin, "/opt/homebrew/bin", "/usr/local/bin"]
    existing = env.get("PATH", "")
    parts = [p for p in (*extra, *existing.split(os.pathsep)) if p]
    env["PATH"] = os.pathsep.join(dict.fromkeys(parts))
    return env


def load_third_party_crates(repo_root: Path) -> tuple[list[CrateLicense], list[str]]:
    """Collects non-workspace Cargo packages and verifies permissive license compliance."""
    proc = subprocess.run(
        ["cargo", "metadata", "--format-version", "1", "--locked"],
        cwd=repo_root,
        env=_cargo_env(),
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"`cargo metadata --locked` failed ({proc.returncode}):\n{proc.stderr}")
    meta = json.loads(proc.stdout)
    workspace_ids = set(meta.get("workspace_members", ()))
    records: dict[tuple[str, str], CrateLicense] = {}
    violations: list[str] = []
    for pkg in meta.get("packages", ()):
        if pkg.get("id") in workspace_ids or pkg.get("source") is None:
            continue
        name = str(pkg["name"])
        version = str(pkg["version"])
        key = (name, version)
        if key in records:
            continue
        raw_expr = pkg.get("license")
        if not raw_expr and pkg.get("license_file"):
            lic_path = Path(pkg["manifest_path"]).parent / str(pkg["license_file"])
            raw_expr = detect_license_from_file(lic_path)
            if not raw_expr:
                violations.append(
                    f"{name} {version}: unrecognized license_file `{pkg['license_file']}`"
                )
                continue
        if not raw_expr:
            violations.append(f"{name} {version}: missing `license` and `license_file`")
            continue
        elected = elect_permissive_license(str(raw_expr))
        if elected is None:
            violations.append(f"{name} {version}: non-permissive license `{raw_expr}`")
            continue
        repo = str(pkg.get("repository") or pkg.get("homepage") or "-")
        records[key] = CrateLicense(name=name, version=version, elected_license=elected, repository=repo)
    ordered = sorted(records.values(), key=lambda c: (c.name.lower(), c.name, c.version))
    return (ordered, sorted(violations))


def render_licenses(repo_root: Path, crates: list[CrateLicense]) -> str:
    """Formats the deterministic third-party licenses document."""
    mit_text = (repo_root / "LICENSE-MIT").read_text(encoding="utf-8").strip()
    apache_text = (repo_root / "LICENSE-APACHE").read_text(encoding="utf-8").strip()
    rows = [f"{c.name} {c.version} | {c.elected_license} | {c.repository}" for c in crates]
    sections = [
        HEADER_NOTICE,
        "\n".join(rows),
        "Canonical License Texts\n=======================",
        f"--- MIT ---\n{mit_text}",
        f"--- Apache-2.0 ---\n{apache_text}",
        f"--- BSD-3-Clause ---\n{BSD_3_CLAUSE_TEXT}",
        f"--- BSD-2-Clause ---\n{BSD_2_CLAUSE_TEXT}",
        f"--- Zlib ---\n{ZLIB_TEXT}",
        f"--- ISC ---\n{ISC_TEXT}",
        f"--- Unicode-3.0 ---\n{UNICODE_3_0_TEXT}",
    ]
    return "\n\n".join(sections).rstrip() + "\n"


class _SelfTests(unittest.TestCase):
    """Self-tests covering SPDX election, license-file detection, and rendering."""

    def test_accepts_permissive_and_elects_branch(self) -> None:
        for expr, expected in (
            ("MIT OR Apache-2.0", "MIT OR Apache-2.0"),
            ("MIT OR Apache-2.0 OR LGPL-2.1-or-later", "MIT OR Apache-2.0"),
            ("(MIT OR Apache-2.0) AND Unicode-3.0", "(MIT OR Apache-2.0) AND Unicode-3.0"),
            ("Apache-2.0 WITH LLVM-exception", "Apache-2.0 WITH LLVM-exception"),
            ("MIT/Apache-2.0", "MIT OR Apache-2.0"),
            ("BSD-3-Clause", "BSD-3-Clause"),
        ):
            self.assertEqual(elect_permissive_license(expr), expected)

    def test_rejects_copyleft_only_and_malformed(self) -> None:
        for bad in (
            "LGPL-2.1", "GPL-3.0-only", "MIT AND LGPL-2.1", "AGPL-3.0",
            "MPL-2.0", "BSL-1.0", "CC-BY-SA-4.0", "UNLICENSED", "(MIT OR Apache-2.0", "",
        ):
            self.assertIsNone(elect_permissive_license(bad), msg=f"expected rejection for {bad!r}")

    def test_detect_license_from_file_and_render(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            apache = root / "LICENSE-APACHE"
            mit = root / "LICENSE-MIT"
            lgpl = root / "LICENSE-LGPL"
            apache.write_text("\n  Apache License\n  Version 2.0, January 2004\n", encoding="utf-8")
            mit.write_text("MIT License\nPermission is hereby granted, free of charge.\n", encoding="utf-8")
            lgpl.write_text("GNU LESSER GENERAL PUBLIC LICENSE\nVersion 2.1\n", encoding="utf-8")
            self.assertEqual(detect_license_from_file(apache), "Apache-2.0")
            self.assertEqual(detect_license_from_file(mit), "MIT")
            self.assertEqual(detect_license_from_file(lgpl), "LGPL-2.1")
            rendered = render_licenses(root, [CrateLicense("demo", "1.0.0", "MIT", "https://example.org")])
            self.assertIn("demo 1.0.0 | MIT | https://example.org", rendered)
            self.assertLess(len(rendered.splitlines()), WARN_OUTPUT_LINES)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=str(REPO_ROOT), help="Cargo workspace root.")
    parser.add_argument("--out", default=None, help="Output file path.")
    parser.add_argument("--check", action="store_true", help="Exit 1 if output differs from disk.")
    parser.add_argument("--self-test", action="store_true", help="Run unit self-tests and exit.")
    args = parser.parse_args(argv)
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(_SelfTests)
        result = unittest.TextTestRunner(verbosity=2).run(suite)
        return 0 if result.wasSuccessful() else 1

    root = Path(args.root).resolve()
    out_path = Path(args.out).resolve() if args.out else (root / DEFAULT_OUT_REL)
    crates, violations = load_third_party_crates(root)
    if violations:
        print(f"generate_licenses: FAILED ({len(violations)} license violation(s)):", file=sys.stderr)
        for item in violations:
            print(f"  - {item}", file=sys.stderr)
        return 1

    rendered = render_licenses(root, crates)
    line_count = len(rendered.splitlines())
    if line_count >= MAX_OUTPUT_LINES:
        print(f"generate_licenses: output has {line_count} lines (>= {MAX_OUTPUT_LINES})", file=sys.stderr)
        return 1
    if line_count >= WARN_OUTPUT_LINES:
        print(f"warning: generated license file has {line_count} lines", file=sys.stderr)

    if args.check:
        if not out_path.is_file():
            print(f"generate_licenses: missing `{out_path}` (run `python3 scripts/generate_licenses.py`).", file=sys.stderr)
            return 1
        existing = out_path.read_text(encoding="utf-8")
        if existing != rendered:
            diff = list(difflib.unified_diff(existing.splitlines(keepends=True), rendered.splitlines(keepends=True), fromfile=str(out_path), tofile="generated"))
            print("generate_licenses: STALE license file (run `python3 scripts/generate_licenses.py`):", file=sys.stderr)
            sys.stderr.writelines(diff[:DIFF_PREVIEW_LINES])
            if len(diff) > DIFF_PREVIEW_LINES:
                print(f"... ({len(diff) - DIFF_PREVIEW_LINES} more diff lines)", file=sys.stderr)
            return 1
        print(f"generate_licenses: OK ({len(crates)} crates, {line_count} lines).")
        return 0

    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(rendered, encoding="utf-8")
    print(f"generate_licenses: wrote {out_path} ({len(crates)} crates, {line_count} lines).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
