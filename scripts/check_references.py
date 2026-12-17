#!/usr/bin/env python3
"""Verifies Rust, WGSL, Kotlin, Xcode Swift, and Dart source file reachability."""

from __future__ import annotations

import argparse
from collections import deque
from dataclasses import dataclass
from enum import StrEnum
import io
import os
from pathlib import Path
import posixpath
import re
import sys
import tempfile
from typing import Final
import unittest

SKIP_WALK_DIRS: Final[frozenset[str]] = frozenset(
    {"build", "target", "node_modules", "ephemeral"}
)
RUST_EXTENSION: Final[str] = ".rs"
WGSL_EXTENSION: Final[str] = ".wgsl"
TMPL_WGSL_EXTENSION: Final[str] = ".tmpl.wgsl"
KOTLIN_EXTENSION: Final[str] = ".kt"
XML_EXTENSION: Final[str] = ".xml"
SWIFT_EXTENSION: Final[str] = ".swift"
DART_EXTENSION: Final[str] = ".dart"

RUST_ENTRY_BASENAMES: Final[frozenset[str]] = frozenset({"lib.rs", "main.rs"})
RUST_MOD_BASENAME: Final[str] = "mod.rs"
RUST_BIN_DIRNAME: Final[str] = "bin"
KOTLIN_EXCLUDED_SEGMENTS: Final[tuple[str, ...]] = ("/src/test/", "/src/androidTest/")

APPLE_PLATFORMS: Final[tuple[str, ...]] = ("ios", "macos")
REQUIRED_PBXPROJ_SECTIONS: Final[tuple[str, ...]] = (
    "PBXBuildFile",
    "PBXFileReference",
    "PBXGroup",
    "PBXSourcesBuildPhase",
)

FLUTTER_APP_REL: Final[Path] = Path("flutter_app")
DART_LIB_REL: Final[Path] = FLUTTER_APP_REL / "lib"
PUBSPEC_REL: Final[Path] = FLUTTER_APP_REL / "pubspec.yaml"
DART_PRIMARY_ENTRYPOINT: Final[str] = "main.dart"
DART_IMPORT_KEYWORD: Final[str] = "import"
DART_EXPORT_KEYWORD: Final[str] = "export"
DART_PART_KEYWORD: Final[str] = "part"
DART_OF_KEYWORD: Final[str] = "of"
DART_IF_KEYWORD: Final[str] = "if"
DART_PACKAGE_SCHEME: Final[str] = "package:"
DART_URI_SCHEME_RE: Final[re.Pattern[str]] = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")
PUBSPEC_NAME_RE: Final[re.Pattern[str]] = re.compile(
    r"^name\s*:\s*['\"]?([A-Za-z_][A-Za-z0-9_]*)['\"]?\s*(?:#.*)?$",
    re.MULTILINE,
)


class _DartTokenKind(StrEnum):
    IDENT = "ident"
    STRING = "string"
    INTERPOLATED_STRING = "interpolated_string"
    PUNCT = "punct"


class _DartDirectiveKind(StrEnum):
    IMPORT = "import"
    EXPORT = "export"
    PART = "part"
    PART_OF = "part of"


@dataclass(frozen=True, slots=True)
class _DartToken:
    kind: _DartTokenKind
    value: str


@dataclass(frozen=True, slots=True)
class _DartDirective:
    kind: _DartDirectiveKind
    uri: str


def get_all_files(root_dir: str | Path, extension: str) -> list[str]:
    files: list[str] = []
    for dirpath, dirnames, filenames in os.walk(root_dir):
        # Modify dirnames in-place to skip build and hidden directories
        dirnames[:] = sorted(
            d for d in dirnames if d not in SKIP_WALK_DIRS and not d.startswith(".")
        )
        for filename in sorted(filenames):
            if filename.endswith(extension):
                files.append(os.path.join(dirpath, filename))
    return files


def check_rust_references(root_dir: str | Path) -> list[str]:
    rs_files = get_all_files(root_dir, RUST_EXTENSION)
    unreferenced: list[str] = []
    all_contents: dict[str, str] = {}
    for rf in rs_files:
        try:
            with open(rf, "r", encoding="utf-8") as fh:
                all_contents[rf] = fh.read()
        except (UnicodeDecodeError, OSError):
            continue

    for file_path in rs_files:
        basename = os.path.basename(file_path)
        if basename in RUST_ENTRY_BASENAMES:
            continue

        dirname = os.path.dirname(file_path)
        if os.path.basename(dirname) == RUST_BIN_DIRNAME:
            continue

        mod_name = os.path.splitext(basename)[0]

        if basename == RUST_MOD_BASENAME:
            parent_dir = os.path.dirname(dirname)
            parent_mod_file = os.path.join(parent_dir, RUST_MOD_BASENAME)
            if not os.path.exists(parent_mod_file):
                parent_mod_file = os.path.join(parent_dir, "lib.rs")
            if not os.path.exists(parent_mod_file):
                parent_mod_file = os.path.join(parent_dir, "main.rs")
            target_mod_name = os.path.basename(dirname)
        else:
            parent_mod_file = os.path.join(dirname, RUST_MOD_BASENAME)
            if not os.path.exists(parent_mod_file):
                parent_mod_name = os.path.basename(dirname)
                parent_mod_file = os.path.join(dirname, f"{parent_mod_name}.rs")
            if not os.path.exists(parent_mod_file):
                parent_mod_file = os.path.join(str(root_dir), "lib.rs")
            target_mod_name = mod_name

        referenced = False
        if os.path.exists(parent_mod_file) and parent_mod_file in all_contents:
            pattern = rf"mod\s+{re.escape(target_mod_name)}\s*;"
            if re.search(pattern, all_contents[parent_mod_file]):
                referenced = True
        if not referenced:
            for other_file, content in all_contents.items():
                if other_file == file_path:
                    continue
                if basename in content or re.search(
                    rf"mod\s+{re.escape(target_mod_name)}\s*;", content
                ):
                    referenced = True
                    break
        if not referenced:
            unreferenced.append(file_path)

    return unreferenced


def check_file_references(
    root_dir: str | Path,
    files: list[str],
    search_extensions: list[str],
) -> list[str]:
    unreferenced: list[str] = []
    search_files: list[str] = []
    for ext in search_extensions:
        search_files.extend(get_all_files(root_dir, ext))

    for file_path in files:
        basename = os.path.basename(file_path)
        search_terms = [basename]
        if file_path.endswith(KOTLIN_EXTENSION):
            search_terms = [os.path.splitext(basename)[0]]
        elif file_path.endswith(TMPL_WGSL_EXTENSION):
            search_terms.append(basename[: -len(TMPL_WGSL_EXTENSION)])
        elif file_path.endswith(WGSL_EXTENSION):
            search_terms.append(os.path.splitext(basename)[0])

        found = False
        for sf in search_files:
            if file_path == sf:
                continue
            try:
                with open(sf, "r", encoding="utf-8") as sff:
                    text = sff.read()
                    if any(term in text for term in search_terms):
                        found = True
                        break
            except (UnicodeDecodeError, OSError):
                continue

        if not found:
            unreferenced.append(file_path)

    return unreferenced


def extract_pbxproj_section(pbxproj_text: str, section_name: str) -> str:
    begin_marker = f"/* Begin {section_name} section */"
    end_marker = f"/* End {section_name} section */"
    start = pbxproj_text.find(begin_marker)
    if start == -1:
        return ""
    end = pbxproj_text.find(end_marker, start + len(begin_marker))
    if end == -1:
        return pbxproj_text[start:]
    return pbxproj_text[start:end]


def check_xcode_pbxproj_swift_references(
    runner_dir: str | Path,
    pbxproj_path: str | Path,
) -> list[str]:
    if not os.path.isdir(runner_dir):
        return []
    swift_files = sorted(get_all_files(runner_dir, SWIFT_EXTENSION))
    if not os.path.isfile(pbxproj_path):
        return [f"{f} (missing {pbxproj_path})" for f in swift_files]

    with open(pbxproj_path, "r", encoding="utf-8") as fh:
        pbxproj_text = fh.read()

    sections = {
        section: extract_pbxproj_section(pbxproj_text, section)
        for section in REQUIRED_PBXPROJ_SECTIONS
    }
    unreferenced: list[str] = []
    for swift_file in swift_files:
        basename = os.path.basename(swift_file)
        missing_sections = [
            section
            for section, section_body in sections.items()
            if basename not in section_body
        ]
        if missing_sections:
            rel_pbxproj = os.path.relpath(pbxproj_path, os.path.dirname(runner_dir))
            unreferenced.append(
                f"{swift_file} (missing from {', '.join(missing_sections)} in {rel_pbxproj})"
            )
    return unreferenced


def _is_dart_ident_start(ch: str) -> bool:
    return ch.isalpha() or ch in ("_", "$")


def _is_dart_ident_part(ch: str) -> bool:
    return ch.isalnum() or ch in ("_", "$")


def _skip_dart_comment(source: str, start: int) -> int | None:
    n = len(source)
    if source[start : start + 2] == "//":
        newline_idx = source.find("\n", start + 2)
        return n if newline_idx == -1 else newline_idx + 1
    if source[start : start + 2] == "/*":
        depth = 1
        idx = start + 2
        while idx < n and depth > 0:
            if source[idx : idx + 2] == "/*":
                depth += 1
                idx += 2
            elif source[idx : idx + 2] == "*/":
                depth -= 1
                idx += 2
            else:
                idx += 1
        return idx
    return None


def _scan_dart_string_token(
    source: str,
    quote_idx: int,
    *,
    is_raw: bool,
) -> tuple[int, _DartToken]:
    n = len(source)
    quote = source[quote_idx]
    is_multiline = source[quote_idx : quote_idx + 3] == quote * 3
    delim = quote * 3 if is_multiline else quote
    idx = quote_idx + len(delim)
    if is_multiline:
        if source.startswith("\r\n", idx):
            idx += 2
        elif idx < n and source[idx] in ("\n", "\r"):
            idx += 1
    if is_raw:
        end = source.find(delim, idx)
        if end == -1:
            return n, _DartToken(_DartTokenKind.STRING, source[idx:])
        return end + len(delim), _DartToken(_DartTokenKind.STRING, source[idx:end])

    chars: list[str] = []
    has_interpolation = False
    while idx < n:
        if source[idx] == "\\":
            if idx + 1 < n:
                chars.append(source[idx + 1])
                idx += 2
            else:
                idx = n
        elif source[idx : idx + 2] == "${":
            has_interpolation = True
            idx = _scan_dart_tokens(source, idx + 2, [], stop_on_brace=True)
        elif source.startswith(delim, idx):
            idx += len(delim)
            break
        else:
            if source[idx] == "$":
                has_interpolation = True
            chars.append(source[idx])
            idx += 1
    if has_interpolation:
        return idx, _DartToken(_DartTokenKind.INTERPOLATED_STRING, "")
    return idx, _DartToken(_DartTokenKind.STRING, "".join(chars))


def _scan_dart_tokens(
    source: str,
    start: int,
    out: list[_DartToken],
    *,
    stop_on_brace: bool,
) -> int:
    n = len(source)
    idx = start
    brace_depth = 1 if stop_on_brace else 0
    while idx < n:
        ch = source[idx]
        if ch.isspace():
            idx += 1
            continue
        comment_end = _skip_dart_comment(source, idx)
        if comment_end is not None:
            idx = comment_end
            continue
        at_boundary = idx == 0 or not _is_dart_ident_part(source[idx - 1])
        if at_boundary and ch == "r" and idx + 1 < n and source[idx + 1] in ("'", '"'):
            idx, token = _scan_dart_string_token(source, idx + 1, is_raw=True)
            out.append(token)
            continue
        if ch in ("'", '"'):
            idx, token = _scan_dart_string_token(source, idx, is_raw=False)
            out.append(token)
            continue
        if _is_dart_ident_start(ch):
            end = idx + 1
            while end < n and _is_dart_ident_part(source[end]):
                end += 1
            out.append(_DartToken(_DartTokenKind.IDENT, source[idx:end]))
            idx = end
            continue
        if stop_on_brace:
            if ch == "{":
                brace_depth += 1
            elif ch == "}":
                brace_depth -= 1
                idx += 1
                if brace_depth == 0:
                    return idx
                continue
        out.append(_DartToken(_DartTokenKind.PUNCT, ch))
        idx += 1
    return n


def _collect_adjacent_string(
    tokens: list[_DartToken],
    start: int,
) -> tuple[int, str]:
    parts: list[str] = []
    idx = start
    while idx < len(tokens) and tokens[idx].kind == _DartTokenKind.STRING:
        parts.append(tokens[idx].value)
        idx += 1
    return idx, "".join(parts)


def extract_dart_directives(source: str) -> list[_DartDirective]:
    """Extracts Dart `import`, `export`, `part`, and `part of` directives."""
    tokens: list[_DartToken] = []
    _scan_dart_tokens(source, 0, tokens, stop_on_brace=False)
    directives: list[_DartDirective] = []
    n = len(tokens)
    idx = 0
    brace_depth = 0
    paren_depth = 0
    bracket_depth = 0
    while idx < n:
        token = tokens[idx]
        if token.kind == _DartTokenKind.PUNCT:
            if token.value == "{":
                brace_depth += 1
            elif token.value == "}":
                brace_depth = max(0, brace_depth - 1)
            elif token.value == "(":
                paren_depth += 1
            elif token.value == ")":
                paren_depth = max(0, paren_depth - 1)
            elif token.value == "[":
                bracket_depth += 1
            elif token.value == "]":
                bracket_depth = max(0, bracket_depth - 1)
            idx += 1
            continue

        at_top_level = brace_depth == 0 and paren_depth == 0 and bracket_depth == 0
        prev_disallows = (
            idx > 0
            and tokens[idx - 1].kind == _DartTokenKind.PUNCT
            and tokens[idx - 1].value in (".", "@")
        )
        if at_top_level and not prev_disallows and token.kind == _DartTokenKind.IDENT:
            if (
                token.value in (DART_IMPORT_KEYWORD, DART_EXPORT_KEYWORD)
                and idx + 1 < n
                and tokens[idx + 1].kind == _DartTokenKind.STRING
            ):
                directive_kind = (
                    _DartDirectiveKind.IMPORT
                    if token.value == DART_IMPORT_KEYWORD
                    else _DartDirectiveKind.EXPORT
                )
                idx, primary_uri = _collect_adjacent_string(tokens, idx + 1)
                directives.append(_DartDirective(directive_kind, primary_uri))
                while idx < n and not (
                    tokens[idx].kind == _DartTokenKind.PUNCT
                    and tokens[idx].value == ";"
                ):
                    if (
                        tokens[idx].kind == _DartTokenKind.IDENT
                        and tokens[idx].value == DART_IF_KEYWORD
                        and idx + 1 < n
                        and tokens[idx + 1].kind == _DartTokenKind.PUNCT
                        and tokens[idx + 1].value == "("
                    ):
                        idx += 2
                        cond_depth = 1
                        while idx < n and cond_depth > 0:
                            if tokens[idx].kind == _DartTokenKind.PUNCT:
                                if tokens[idx].value == "(":
                                    cond_depth += 1
                                elif tokens[idx].value == ")":
                                    cond_depth -= 1
                            idx += 1
                        if idx < n and tokens[idx].kind == _DartTokenKind.STRING:
                            idx, cond_uri = _collect_adjacent_string(tokens, idx)
                            directives.append(_DartDirective(directive_kind, cond_uri))
                    else:
                        idx += 1
                continue

            if token.value == DART_PART_KEYWORD:
                if idx + 1 < n and tokens[idx + 1].kind == _DartTokenKind.STRING:
                    idx, part_uri = _collect_adjacent_string(tokens, idx + 1)
                    directives.append(_DartDirective(_DartDirectiveKind.PART, part_uri))
                    continue
                if (
                    idx + 2 < n
                    and tokens[idx + 1].kind == _DartTokenKind.IDENT
                    and tokens[idx + 1].value == DART_OF_KEYWORD
                    and tokens[idx + 2].kind == _DartTokenKind.STRING
                ):
                    idx, part_of_uri = _collect_adjacent_string(tokens, idx + 2)
                    directives.append(
                        _DartDirective(_DartDirectiveKind.PART_OF, part_of_uri)
                    )
                    continue
        idx += 1
    return directives


def _read_dart_package_name(pubspec_path: Path) -> str:
    if not pubspec_path.is_file():
        raise ValueError(f"missing pubspec.yaml at {pubspec_path}")
    text = pubspec_path.read_text(encoding="utf-8")
    match = PUBSPEC_NAME_RE.search(text)
    if match is None:
        raise ValueError(f"missing valid package `name:` in {pubspec_path}")
    return match.group(1)


def _resolve_dart_uri(
    source_file: Path,
    uri: str,
    lib_dir: Path,
    package_name: str,
) -> Path | None:
    package_prefix = f"{DART_PACKAGE_SCHEME}{package_name}/"
    if uri.startswith(package_prefix):
        rel = posixpath.normpath(uri[len(package_prefix) :])
        return (lib_dir / rel).resolve()
    if DART_URI_SCHEME_RE.match(uri):
        return None
    return (source_file.parent / posixpath.normpath(uri)).resolve()


def _validate_dart_directive(
    source_file: Path,
    directive: _DartDirective,
    lib_dir: Path,
    package_name: str,
) -> tuple[Path | None, str | None]:
    if not directive.uri:
        return None, f"{source_file} (broken empty `{directive.kind}` directive URI)"
    target = _resolve_dart_uri(source_file, directive.uri, lib_dir, package_name)
    if target is None:
        return None, None
    if not target.is_relative_to(lib_dir):
        return (
            None,
            f"{source_file} (local `{directive.kind}` directive `{directive.uri}` resolves outside {lib_dir})",
        )
    if not target.is_file():
        return (
            None,
            f"{source_file} (broken local `{directive.kind}` directive `{directive.uri}` -> missing {target})",
        )
    return target, None


def check_dart_references(root_dir: str | Path) -> list[str]:
    """Checks that every `.dart` file under `flutter_app/lib/` is transitively reachable."""
    root = Path(root_dir).resolve()
    lib_dir = (root / DART_LIB_REL).resolve()
    if not lib_dir.is_dir():
        return [f"{lib_dir} (missing Dart lib directory)"]

    pubspec_path = root / PUBSPEC_REL
    try:
        package_name = _read_dart_package_name(pubspec_path)
    except (OSError, UnicodeDecodeError, ValueError) as err:
        return [f"{pubspec_path} ({err})"]

    all_dart_files = sorted(
        Path(p).resolve() for p in get_all_files(lib_dir, DART_EXTENSION)
    )
    primary_entry = (lib_dir / DART_PRIMARY_ENTRYPOINT).resolve()
    if not primary_entry.is_file():
        return [f"{primary_entry} (missing Dart primary entrypoint)"]

    entrypoints: list[Path] = [primary_entry]
    package_barrel = (lib_dir / f"{package_name}{DART_EXTENSION}").resolve()
    if package_barrel.is_file() and package_barrel != primary_entry:
        entrypoints.append(package_barrel)

    issues: list[str] = []
    visited: set[Path] = set()
    queue: deque[Path] = deque(entrypoints)
    while queue:
        current = queue.popleft()
        if current in visited:
            continue
        visited.add(current)
        try:
            source = current.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as err:
            issues.append(f"{current} (failed to read UTF-8 Dart source: {err})")
            continue

        for directive in extract_dart_directives(source):
            target, issue = _validate_dart_directive(
                current, directive, lib_dir, package_name
            )
            if issue is not None:
                issues.append(issue)
                continue
            if (
                target is not None
                and directive.kind != _DartDirectiveKind.PART_OF
                and target not in visited
            ):
                queue.append(target)

    for dart_file in all_dart_files:
        if dart_file not in visited:
            issues.append(str(dart_file))
    return issues


class ReferenceCheckTests(unittest.TestCase):
    """Self-tests verifying Dart reachability traversal and directive edge cases."""

    def _write_tree(self, root: Path, files: dict[str, str]) -> None:
        for rel_path, content in files.items():
            full_path = root / rel_path
            full_path.parent.mkdir(parents=True, exist_ok=True)
            full_path.write_text(content, encoding="utf-8")

    def test_transitive_imports_exports_parts_conditionals_and_package_uris(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory(prefix="filmic_ref_test_") as tmp:
            root = Path(tmp)
            self._write_tree(
                root,
                {
                    "flutter_app/pubspec.yaml": "name: filmic\n",
                    "flutter_app/lib/main.dart": (
                        "import 'package:flutter/widgets.dart';\n"
                        "import 'package:filmic/src/app.dart';\n"
                        "import 'src/platform_stub.dart'\n"
                        "    if (dart.library.io == 'true') 'src/platform_io.dart'\n"
                        "    if (dart.library.js_interop) 'src/platform_web.dart';\n"
                        "void main() {}\n"
                    ),
                    "flutter_app/lib/src/app.dart": (
                        "export 'feature/barrel.dart';\n" "part 'app_part.dart';\n"
                    ),
                    "flutter_app/lib/src/app_part.dart": "part of 'app.dart';\n",
                    "flutter_app/lib/src/feature/barrel.dart": (
                        "import '../shared.dart';\n"
                    ),
                    "flutter_app/lib/src/shared.dart": "const int value = 1;\n",
                    "flutter_app/lib/src/platform_stub.dart": "const int s = 0;\n",
                    "flutter_app/lib/src/platform_io.dart": "const int io = 1;\n",
                    "flutter_app/lib/src/platform_web.dart": "const int w = 2;\n",
                },
            )
            self.assertEqual(check_dart_references(root), [])

    def test_detects_unreachable_and_ignores_comments_strings_and_orphaned_part_of(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory(prefix="filmic_ref_test_") as tmp:
            root = Path(tmp)
            self._write_tree(
                root,
                {
                    "flutter_app/pubspec.yaml": "name: filmic\n",
                    "flutter_app/lib/main.dart": (
                        "// import 'src/commented_out.dart';\n"
                        "/* /* nested */ import 'src/commented_out.dart'; */\n"
                        "const a = \"import 'src/in_string.dart';\";\n"
                        "String f(String x) => 'hi ${x == 'import' ? \"import 'src/in_string.dart';\" : ''}';\n"
                        "void main() {}\n"
                    ),
                    "flutter_app/lib/src/commented_out.dart": "const int x = 1;\n",
                    "flutter_app/lib/src/in_string.dart": "const int y = 2;\n",
                    "flutter_app/lib/src/orphan_part.dart": "part of '../main.dart';\n",
                },
            )
            issues = check_dart_references(root)
            rel_issues = sorted(
                Path(p).relative_to(root.resolve()).as_posix() for p in issues
            )
            self.assertEqual(
                rel_issues,
                [
                    "flutter_app/lib/src/commented_out.dart",
                    "flutter_app/lib/src/in_string.dart",
                    "flutter_app/lib/src/orphan_part.dart",
                ],
            )

    def test_supports_optional_package_barrel_and_flags_broken_import(self) -> None:
        with tempfile.TemporaryDirectory(prefix="filmic_ref_test_") as tmp:
            root = Path(tmp)
            self._write_tree(
                root,
                {
                    "flutter_app/pubspec.yaml": "name: filmic\n",
                    "flutter_app/lib/main.dart": "void main() {}\n",
                    "flutter_app/lib/filmic.dart": "export 'src/public_api.dart';\n",
                    "flutter_app/lib/src/public_api.dart": "const int api = 1;\n",
                },
            )
            self.assertEqual(check_dart_references(root), [])

            (root / "flutter_app/lib/src/public_api.dart").write_text(
                "import 'missing_target.dart';\n",
                encoding="utf-8",
            )
            broken = check_dart_references(root)
            self.assertEqual(len(broken), 1)
            self.assertIn(
                "broken local `import` directive `missing_target.dart`", broken[0]
            )

    def test_flags_empty_directive_uris_and_mismatched_part_of_targets(self) -> None:
        with tempfile.TemporaryDirectory(prefix="filmic_ref_test_") as tmp:
            root = Path(tmp)
            self._write_tree(
                root,
                {
                    "flutter_app/pubspec.yaml": "name: filmic\n",
                    "flutter_app/lib/main.dart": (
                        "import '';\n"
                        "export '';\n"
                        "part 'src/child_part.dart';\n"
                        "void main() {}\n"
                    ),
                    "flutter_app/lib/src/child_part.dart": (
                        "part of 'dead.dart';\n" "part of 'missing_parent.dart';\n"
                    ),
                    "flutter_app/lib/src/dead.dart": "const int dead = 1;\n",
                },
            )
            issues = check_dart_references(root)
            self.assertTrue(
                any("broken empty `import` directive URI" in i for i in issues),
                issues,
            )
            self.assertTrue(
                any("broken empty `export` directive URI" in i for i in issues),
                issues,
            )
            self.assertTrue(
                any(
                    "broken local `part of` directive `missing_parent.dart`" in i
                    for i in issues
                ),
                issues,
            )
            self.assertTrue(
                any(i.endswith("flutter_app/lib/src/dead.dart") for i in issues),
                issues,
            )

    def test_pubspec_top_level_name_and_multiline_triple_quoted_strings(self) -> None:
        with tempfile.TemporaryDirectory(prefix="filmic_ref_test_") as tmp:
            root = Path(tmp)
            self._write_tree(
                root,
                {
                    "flutter_app/pubspec.yaml": (
                        "dependencies:\n"
                        "  nested:\n"
                        "    name: wrong_nested_pkg\n"
                        "name: filmic\n"
                    ),
                    "flutter_app/lib/main.dart": (
                        "import '''\npackage:filmic/src/lf_target.dart''';\n"
                        'import r"""\r\nsrc/crlf_target.dart""";\n'
                        "void main() {}\n"
                    ),
                    "flutter_app/lib/src/lf_target.dart": "const int a = 1;\n",
                    "flutter_app/lib/src/crlf_target.dart": "const int b = 2;\n",
                },
            )
            self.assertEqual(check_dart_references(root), [])

            (root / "flutter_app/pubspec.yaml").write_text(
                "dependencies:\n  name: indented_only\n",
                encoding="utf-8",
            )
            issues = check_dart_references(root)
            self.assertEqual(len(issues), 1)
            self.assertIn("missing valid package `name:`", issues[0])


def run_self_tests(verbose: bool = False) -> bool:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(ReferenceCheckTests)
    stream = sys.stderr if verbose else io.StringIO()
    result = unittest.TextTestRunner(
        stream=stream,
        verbosity=2 if verbose else 0,
    ).run(suite)
    if not result.wasSuccessful():
        if not verbose and isinstance(stream, io.StringIO):
            sys.stderr.write(stream.getvalue())
        return False
    if verbose:
        print(f"check_references self-tests: OK ({result.testsRun} passed).")
    return True


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Check source file references and reachability across the repo.",
    )
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository root directory to inspect.",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run built-in unit tests verbosely and exit.",
    )
    args = parser.parse_args(argv)
    if args.self_test:
        return 0 if run_self_tests(verbose=True) else 1

    root = str(args.root.resolve())
    rust_roots: list[str] = []
    engine_src = os.path.join(root, "core/camera/rust/filmic_engine/src")
    if os.path.isdir(engine_src):
        rust_roots.append(engine_src)
    crates_dir = os.path.join(root, "crates")
    if os.path.isdir(crates_dir):
        for entry in sorted(os.listdir(crates_dir)):
            crate_src = os.path.join(crates_dir, entry, "src")
            if os.path.isdir(crate_src):
                rust_roots.append(crate_src)

    print("Checking Rust references...")
    unref_rs: list[str] = []
    for rust_root in rust_roots:
        unref_rs.extend(check_rust_references(rust_root))
    print(f"Unreferenced Rust files ({len(unref_rs)}):")
    for f in unref_rs:
        print(f"  {f}")

    print("\nChecking WGSL references...")
    wgsl_files = get_all_files(root, WGSL_EXTENSION)
    unref_wgsl = check_file_references(
        root, wgsl_files, [RUST_EXTENSION, WGSL_EXTENSION]
    )
    print(f"Unreferenced WGSL files ({len(unref_wgsl)}):")
    for f in unref_wgsl:
        print(f"  {f}")

    print("\nChecking Kotlin references...")
    kt_files = [
        f
        for f in get_all_files(root, KOTLIN_EXTENSION)
        if not any(seg in f.replace("\\", "/") for seg in KOTLIN_EXCLUDED_SEGMENTS)
    ]
    unref_kt = check_file_references(root, kt_files, [KOTLIN_EXTENSION, XML_EXTENSION])
    print(f"Unreferenced Kotlin files ({len(unref_kt)}):")
    for f in unref_kt:
        print(f"  {f}")

    print("\nChecking Xcode pbxproj Swift references...")
    unref_swift: list[str] = []
    for apple_platform in APPLE_PLATFORMS:
        runner_dir = os.path.join(root, "flutter_app", apple_platform, "Runner")
        pbxproj_path = os.path.join(
            root, "flutter_app", apple_platform, "Runner.xcodeproj", "project.pbxproj"
        )
        unref_swift.extend(
            check_xcode_pbxproj_swift_references(runner_dir, pbxproj_path)
        )
    print(f"Unreferenced Xcode Swift files ({len(unref_swift)}):")
    for f in unref_swift:
        print(f"  {f}")

    print("\nChecking Dart reachability under flutter_app/lib/...")
    unref_dart = check_dart_references(root)
    print(f"Unreachable or broken Dart files ({len(unref_dart)}):")
    for f in unref_dart:
        print(f"  {f}")

    if unref_rs or unref_wgsl or unref_kt or unref_swift or unref_dart:
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
