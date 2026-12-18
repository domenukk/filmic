#!/usr/bin/env python3
"""Repository-wide lint, suppression, error-handling, and file-size hygiene gate."""

from __future__ import annotations

import argparse
from collections.abc import Iterator
from dataclasses import dataclass
from enum import StrEnum
import io
import os
from pathlib import Path
import re
import sys
import tempfile
from typing import Final
import unittest

MAX_FILE_LINES: Final[int] = 1_199
MAX_CHAR_ESCAPE_SPAN: Final[int] = 16

SCANNED_SUBDIRS: Final[tuple[str, ...]] = (
    ".gemini",
    ".github",
    "crates",
    "core",
    "docs",
    "flutter_app",
    "fuzz",
    "hooks",
    "scripts",
)
SKIP_DIR_NAMES: Final[frozenset[str]] = frozenset(
    {
        ".dart_tool",
        ".git",
        ".gradle",
        "Pods",
        "__pycache__",
        "build",
        "ephemeral",
        "node_modules",
        "target",
    }
)
SKIP_REL_DIRS: Final[frozenset[str]] = frozenset({"flutter_app/web/pkg"})
SKIP_MACHINE_LOCAL_FILENAMES: Final[frozenset[str]] = frozenset(
    {
        "Flutter-Generated.xcconfig",
        "Generated.xcconfig",
        "Signing.local.xcconfig",
        "flutter_export_environment.sh",
        "local.properties",
    }
)
DART_LIB_PREFIX: Final[str] = "flutter_app/lib/"
DART_CONSTANTS_PREFIX: Final[str] = "flutter_app/lib/src/core/constants/"
GENERATED_DART_PREFIX: Final[str] = "flutter_app/lib/src/rust/"
GENERATED_RUST_PREFIX: Final[str] = "frb_generated"
OUT_DIR_TOKEN: Final[str] = "OUT_DIR"

LINE_COUNT_EXTENSIONS: Final[frozenset[str]] = frozenset(
    {
        ".c",
        ".cc",
        ".cmake",
        ".cpp",
        ".dart",
        ".gradle",
        ".h",
        ".hpp",
        ".json",
        ".kt",
        ".kts",
        ".md",
        ".plist",
        ".py",
        ".rs",
        ".sh",
        ".swift",
        ".toml",
        ".wgsl",
        ".xcconfig",
        ".xml",
        ".yaml",
        ".yml",
    }
)
LINE_COUNT_BASENAMES: Final[frozenset[str]] = frozenset({"Justfile"})
CLIPPY_CONFIG_BASENAMES: Final[frozenset[str]] = frozenset(
    {"clippy.toml", ".clippy.toml"}
)

BANNED_RUST_EXPECT_LINTS: Final[frozenset[str]] = frozenset(
    {
        "cognitive_complexity",
        "dead_code",
        "expect_used",
        "float_cmp",
        "fn_params_excessive_bools",
        "panic",
        "struct_excessive_bools",
        "too_many_arguments",
        "too_many_lines",
        "type_complexity",
        "unused_must_use",
        "unwrap_used",
    }
)

RAW_STRING_TWO_CHAR_PREFIXES: Final[frozenset[str]] = frozenset(
    {"br", "rb", "cr", "rc"}
)
CLOSING_DELIM_FOR: Final[dict[str, str]] = {"(": ")", "[": "]", "{": "}"}

RUST_ATTR_START_RE: Final[re.Pattern[str]] = re.compile(r"#\s*(?P<inner>!)?\s*\[")
RUST_LET_UNDERSCORE_RE: Final[re.Pattern[str]] = re.compile(
    r"\blet\s+_\s*(?::[^=;]+)?=(?!=)"
)
RUST_INCLUDE_START_RE: Final[re.Pattern[str]] = re.compile(
    r"\binclude!\s*(?P<open>[(\[{])"
)
RUST_LINT_IDENT_RE: Final[re.Pattern[str]] = re.compile(
    r"(?:clippy::)?([a-z][a-z0-9_]*)"
)
DART_IGNORE_RE: Final[re.Pattern[str]] = re.compile(r"//\s*ignore(?:_for_file)?\s*:")
DART_INLINE_WIDGET_KEY_RE: Final[re.Pattern[str]] = re.compile(
    r"(?<![A-Za-z0-9_$])(?:Value)?Key(?:\s*<\s*String\s*>)?\s*\(\s*r?['\"]"
)
KOTLIN_SUPPRESS_RE: Final[re.Pattern[str]] = re.compile(
    r"@(?:file\s*:\s*)?Suppress(?:Warnings)?\b"
)
PYTHON_NOQA_RE: Final[re.Pattern[str]] = re.compile(r"#\s*noqa\b", re.IGNORECASE)
SWIFT_LINT_DISABLE_RE: Final[re.Pattern[str]] = re.compile(
    r"//\s*swiftlint\s*:\s*disable\b"
)
NOLINT_COMMENT_RE: Final[re.Pattern[str]] = re.compile(r"(?://|#)\s*NOLINT\b")
NOLINT_CODE_EXTENSIONS: Final[frozenset[str]] = frozenset(
    {".c", ".cc", ".cpp", ".dart", ".h", ".hpp", ".kt", ".py", ".rs", ".sh", ".swift"}
)
CLIPPY_MAX_STRUCT_BOOLS_RE: Final[re.Pattern[str]] = re.compile(
    r"(?:^|[{\s,])[\"']?max-struct-bools[\"']?\s*="
)
WGSL_RAW_SELECT_RE: Final[re.Pattern[str]] = re.compile(r"(?<![A-Za-z0-9_])select\s*\(")

# Generic structural patterns preventing absolute local paths, corporate subdomains,
# internal tracker shortlinks, and physical device serials/UDIDs from being committed.
_MACHINE_OR_INTERNAL_PATTERNS: Final[tuple[str, ...]] = (
    r"(?:/Users/|/home/|/usr/local/[a-z][a-z0-9_-]*/home/|[A-Za-z]:\\Users\\)[A-Za-z0-9_][A-Za-z0-9._-]*",
    r"(?<![A-Za-z0-9_-])[a-z0-9-]+\.corp\.[a-z0-9.-]+",
    r"\b(?:b|cl|xid)/\d{6,}\b",
    r"\b[0-9]{5}[A-Z]{4}[0-9A-Z]{5}\b",
    r"\b[0-9A-Fa-f]{8}-[0-9A-Fa-f]{16}\b",
)
BANNED_HOST_OR_INTERNAL_RE: Final[re.Pattern[str]] = re.compile(
    "|".join(_MACHINE_OR_INTERNAL_PATTERNS)
)


def _runtime_local_path_needles(repo_root: Path) -> tuple[str, ...]:
    """Returns non-trivial host home/workspace prefixes dynamically (zero hardcoded paths)."""
    candidates = (str(Path.home().resolve()), str(repo_root.resolve()))
    needles: list[str] = []
    for raw in candidates:
        normalized = raw.rstrip("/\\")
        if len(normalized) >= 6 and normalized not in needles:
            needles.append(normalized)
        posix = normalized.replace("\\", "/")
        if len(posix) >= 6 and posix not in needles:
            needles.append(posix)
    return tuple(needles)


class RuleId(StrEnum):
    """Hygiene rule identifiers reported on failure."""

    UNREADABLE_SOURCE = "unreadable-utf8-source"
    FILE_TOO_LONG = "file-too-long"
    CLIPPY_BANNED_CONFIG = "clippy-banned-config"
    RUST_ALLOW_ATTR = "rust-allow-attr"
    RUST_INNER_EXPECT = "rust-inner-expect"
    RUST_BANNED_EXPECT = "rust-banned-expect"
    RUST_LET_UNDERSCORE = "rust-let-underscore"
    RUST_INCLUDE_MACRO = "rust-include-outside-out-dir"
    RUST_RUSTFMT_SKIP = "rust-rustfmt-skip"
    DART_IGNORE = "dart-ignore-comment"
    DART_INLINE_WIDGET_KEY = "dart-inline-widget-key"
    KOTLIN_SUPPRESS = "kotlin-suppress-annotation"
    PYTHON_NOQA = "python-noqa"
    SWIFT_LINT_DISABLE = "swift-lint-disable"
    NOLINT_COMMENT = "nolint-comment"
    WGSL_RAW_SELECT = "wgsl-raw-select"
    INTERNAL_OR_HOST_LEAK = "internal-or-host-leak"


@dataclass(frozen=True, slots=True)
class Violation:
    """Single hygiene rule violation anchored to a repository-relative path and line."""

    rel_path: str
    line: int
    rule: RuleId
    detail: str

    def format_line(self) -> str:
        return f"{self.rel_path}:{self.line}: [{self.rule}] {self.detail}"


def _is_ident_char(ch: str) -> bool:
    return ch == "_" or ch.isalnum()


def _append_blank(out: list[str], source: str, start: int, end: int) -> int:
    for idx in range(start, end):
        out.append("\n" if source[idx] == "\n" else " ")
    return end


def _find_quoted_string_end(source: str, open_quote_idx: int) -> int:
    n = len(source)
    idx = open_quote_idx + 1
    while idx < n:
        if source[idx] == "\\":
            idx = min(idx + 2, n)
        elif source[idx] == '"':
            return idx + 1
        else:
            idx += 1
    return n


def _try_raw_string_end(source: str, start: int) -> int | None:
    n = len(source)
    if source[start : start + 2] in RAW_STRING_TWO_CHAR_PREFIXES:
        prefix_end = start + 2
    elif source[start] == "r":
        prefix_end = start + 1
    else:
        return None
    j = prefix_end
    while j < n and source[j] == "#":
        j += 1
    if j >= n or source[j] != '"':
        return None
    closing = '"' + ("#" * (j - prefix_end))
    end = source.find(closing, j + 1)
    return n if end == -1 else end + len(closing)


def _try_char_literal_end(source: str, quote_idx: int) -> int | None:
    """Returns end index past closing `'` if `source[quote_idx:]` is a Rust char literal."""
    n = len(source)
    if quote_idx + 2 >= n:
        return None
    first = source[quote_idx + 1]
    if first == "\\":
        # Skip opening `'`, `\`, and the immediately escaped character (`\'`, `\"`, `\\`, `\x..`, `\u{..}`).
        k = quote_idx + 3
        limit = min(n, quote_idx + MAX_CHAR_ESCAPE_SPAN)
        while k < limit and source[k] not in ("'", "\n", "\r"):
            k += 1
        return (k + 1) if (k < n and source[k] == "'") else None
    if first not in ("'", "\n", "\r") and source[quote_idx + 2] == "'":
        return quote_idx + 3
    return None


def _try_comment_end(source: str, start: int) -> int | None:
    """Returns end index of a `//` line comment or nested `/* ... */` block comment."""
    n = len(source)
    if source[start : start + 2] == "//":
        nl = source.find("\n", start + 2)
        return n if nl == -1 else nl
    if source[start : start + 2] == "/*":
        depth = 1
        j = start + 2
        while j < n and depth > 0:
            if source[j : j + 2] == "/*":
                depth += 1
                j += 2
            elif source[j : j + 2] == "*/":
                depth -= 1
                j += 2
            else:
                j += 1
        return j
    return None


def strip_rust_comments_and_strings(source: str) -> str:
    """Replaces Rust comments, string literals, and char/byte literals with spaces (1:1 length)."""
    out: list[str] = []
    n = len(source)
    i = 0
    while i < n:
        ch = source[i]
        at_boundary = i == 0 or not _is_ident_char(source[i - 1])
        if (comment_end := _try_comment_end(source, i)) is not None:
            i = _append_blank(out, source, i, comment_end)
        elif at_boundary and (raw_end := _try_raw_string_end(source, i)) is not None:
            i = _append_blank(out, source, i, raw_end)
        elif (
            at_boundary
            and ch == "b"
            and i + 1 < n
            and source[i + 1] == "'"
            and (char_end := _try_char_literal_end(source, i + 1)) is not None
        ):
            i = _append_blank(out, source, i, char_end)
        elif at_boundary and ch in ("b", "c") and i + 1 < n and source[i + 1] == '"':
            i = _append_blank(out, source, i, _find_quoted_string_end(source, i + 1))
        elif ch == '"':
            i = _append_blank(out, source, i, _find_quoted_string_end(source, i))
        elif ch == "'":
            if (char_end := _try_char_literal_end(source, i)) is not None:
                i = _append_blank(out, source, i, char_end)
            elif (
                source[i + 1 : i + 3] == "r#"
                and i + 3 < n
                and _is_ident_char(source[i + 3])
            ):
                j = i + 4
                while j < n and _is_ident_char(source[j]):
                    j += 1
                out.extend(source[i:j])
                i = j
            elif i + 1 < n and (source[i + 1] == "_" or source[i + 1].isalpha()):
                j = i + 2
                while j < n and _is_ident_char(source[j]):
                    j += 1
                out.extend(source[i:j])
                i = j
            else:
                out.append(ch)
                i += 1
        else:
            out.append(ch)
            i += 1
    return "".join(out)


def _line_at(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def _find_matching_delimiter(text: str, open_idx: int) -> int:
    open_ch = text[open_idx]
    close_ch = CLOSING_DELIM_FOR[open_ch]
    depth = 1
    idx = open_idx + 1
    n = len(text)
    while idx < n and depth > 0:
        if text[idx] == open_ch:
            depth += 1
        elif text[idx] == close_ch:
            depth -= 1
            if depth == 0:
                return idx
        idx += 1
    return n


def _split_top_level_commas(text: str, start: int, end: int) -> list[tuple[int, int]]:
    segments: list[tuple[int, int]] = []
    depth = 0
    seg_start = start
    for idx in range(start, end):
        ch = text[idx]
        if ch in "([{":
            depth += 1
        elif ch in ")]}":
            depth = max(0, depth - 1)
        elif ch == "," and depth == 0:
            segments.append((seg_start, idx))
            seg_start = idx + 1
    segments.append((seg_start, end))
    return segments


def _parse_meta_call(
    text: str, start: int, end: int
) -> tuple[int, str, int, int] | None:
    s = start
    while s < end and text[s].isspace():
        s += 1
    e = end
    while e > s and text[e - 1].isspace():
        e -= 1
    if s >= e or text[e - 1] != ")":
        return None
    paren_open = text.find("(", s, e)
    if paren_open == -1 or _find_matching_delimiter(text, paren_open) != e - 1:
        return None
    head = "".join(text[s:paren_open].split())
    return (s, head, paren_open + 1, e - 1)


def _iter_lint_directives(
    stripped: str, start: int, end: int
) -> Iterator[tuple[int, str, int, int]]:
    s = start
    while s < end and stripped[s].isspace():
        s += 1
    e = end
    while e > s and stripped[e - 1].isspace():
        e -= 1
    if "".join(stripped[s:e].split()) == "rustfmt::skip":
        yield (s, "rustfmt_skip", s, e)
        return
    parsed = _parse_meta_call(stripped, start, end)
    if parsed is None:
        return
    item_offset, head, body_start, body_end = parsed
    if head in ("allow", "expect"):
        yield (item_offset, head, body_start, body_end)
    elif head == "cfg_attr":
        parts = _split_top_level_commas(stripped, body_start, body_end)
        for sub_start, sub_end in parts[1:]:
            yield from _iter_lint_directives(stripped, sub_start, sub_end)


def _iter_repo_files(root: Path) -> list[Path]:
    collected = [entry for entry in sorted(root.iterdir()) if entry.is_file()]
    for subdir in SCANNED_SUBDIRS:
        base = root / subdir
        if not base.is_dir():
            continue
        for dirpath, dirnames, filenames in os.walk(base):
            rel_dir = Path(dirpath).relative_to(root).as_posix()
            dirnames[:] = sorted(
                d
                for d in dirnames
                if d not in SKIP_DIR_NAMES and f"{rel_dir}/{d}" not in SKIP_REL_DIRS
            )
            collected.extend(
                Path(dirpath) / fn
                for fn in sorted(filenames)
                if fn not in SKIP_MACHINE_LOCAL_FILENAMES
            )
    return collected


def _check_rust_file(rel_path: str, raw_text: str) -> list[Violation]:
    if Path(rel_path).name.startswith(GENERATED_RUST_PREFIX):
        return []
    violations: list[Violation] = []
    stripped = strip_rust_comments_and_strings(raw_text)

    pos = 0
    while (attr_match := RUST_ATTR_START_RE.search(stripped, pos)) is not None:
        is_inner = attr_match.group("inner") == "!"
        open_bracket = attr_match.end() - 1
        close_bracket = _find_matching_delimiter(stripped, open_bracket)
        pos = min(len(stripped), close_bracket + 1)

        for directive_offset, kind, body_start, body_end in _iter_lint_directives(
            stripped, open_bracket + 1, close_bracket
        ):
            line_no = _line_at(raw_text, directive_offset)
            if kind == "rustfmt_skip":
                attr = "#![rustfmt::skip]" if is_inner else "#[rustfmt::skip]"
                violations.append(
                    Violation(
                        rel_path,
                        line_no,
                        RuleId.RUST_RUSTFMT_SKIP,
                        f"banned formatter suppression {attr}; format with rustfmt",
                    )
                )
                continue
            if kind == "allow":
                attr = "#![allow(...)]" if is_inner else "#[allow(...)]"
                violations.append(
                    Violation(
                        rel_path, line_no, RuleId.RUST_ALLOW_ATTR, f"banned {attr}"
                    )
                )
                continue
            if is_inner:
                violations.append(
                    Violation(
                        rel_path,
                        line_no,
                        RuleId.RUST_INNER_EXPECT,
                        "module-wide #![expect(...)] is banned; scope #[expect] to a narrow item",
                    )
                )
                continue
            lints = [
                ident
                for ident in RUST_LINT_IDENT_RE.findall(stripped[body_start:body_end])
                if ident != "reason"
            ]
            for lint in lints:
                if lint in BANNED_RUST_EXPECT_LINTS:
                    violations.append(
                        Violation(
                            rel_path,
                            line_no,
                            RuleId.RUST_BANNED_EXPECT,
                            f"#[expect({lint})] is banned; refactor the code instead",
                        )
                    )

    for match in RUST_LET_UNDERSCORE_RE.finditer(stripped):
        violations.append(
            Violation(
                rel_path,
                _line_at(raw_text, match.start()),
                RuleId.RUST_LET_UNDERSCORE,
                "discarding value via `let _ =` is forbidden",
            )
        )

    inc_pos = 0
    while (inc_match := RUST_INCLUDE_START_RE.search(stripped, inc_pos)) is not None:
        open_delim = inc_match.start("open")
        close_delim = _find_matching_delimiter(stripped, open_delim)
        inc_pos = min(len(stripped), close_delim + 1)
        if OUT_DIR_TOKEN not in raw_text[open_delim + 1 : close_delim]:
            violations.append(
                Violation(
                    rel_path,
                    _line_at(raw_text, inc_match.start()),
                    RuleId.RUST_INCLUDE_MACRO,
                    "include!(...) outside OUT_DIR is forbidden; use `mod` declarations",
                )
            )
    return violations


def strip_wgsl_comments(source: str) -> str:
    """Replaces WGSL `//` line comments and nested `/* ... */` block comments with spaces."""
    out: list[str] = []
    n = len(source)
    i = 0
    while i < n:
        if (comment_end := _try_comment_end(source, i)) is not None:
            i = _append_blank(out, source, i, comment_end)
        else:
            out.append(source[i])
            i += 1
    return "".join(out)


def _check_wgsl_file(rel_path: str, raw_text: str) -> list[Violation]:
    stripped = strip_wgsl_comments(raw_text)
    return [
        Violation(
            rel_path,
            _line_at(raw_text, match.start()),
            RuleId.WGSL_RAW_SELECT,
            "raw WGSL `select(...)` is banned (transpiles to `mix` in GLSL); use explicit `if / else` or `select_*` helper",
        )
        for match in WGSL_RAW_SELECT_RE.finditer(stripped)
    ]


def _scan_dart_string(source: str, out: list[str], quote_idx: int, is_raw: bool) -> int:
    n = len(source)
    quote = source[quote_idx]
    delim = quote * 3 if source[quote_idx : quote_idx + 3] == quote * 3 else quote
    out.append(delim)
    i = quote_idx + len(delim)
    while i < n:
        if not is_raw and source[i] == "\\":
            end = min(i + 2, n)
            out.append(source[i:end])
            i = end
        elif not is_raw and source[i : i + 2] == "${":
            out.append("${")
            i = _scan_dart_code(source, out, i + 2, stop_on_brace=True)
        elif source.startswith(delim, i):
            out.append(delim)
            return i + len(delim)
        else:
            out.append(source[i])
            i += 1
    return n


def _scan_dart_code(
    source: str, out: list[str], start: int, *, stop_on_brace: bool
) -> int:
    n = len(source)
    i = start
    brace_depth = 1 if stop_on_brace else 0
    while i < n:
        ch = source[i]
        at_boundary = i == 0 or (
            not _is_ident_char(source[i - 1]) and source[i - 1] != "$"
        )
        if (comment_end := _try_comment_end(source, i)) is not None:
            i = _append_blank(out, source, i, comment_end)
        elif at_boundary and ch == "r" and i + 1 < n and source[i + 1] in ("'", '"'):
            out.append("r")
            i = _scan_dart_string(source, out, i + 1, is_raw=True)
        elif ch in ("'", '"'):
            i = _scan_dart_string(source, out, i, is_raw=False)
        elif stop_on_brace and ch == "{":
            brace_depth += 1
            out.append(ch)
            i += 1
        elif stop_on_brace and ch == "}":
            brace_depth -= 1
            out.append(ch)
            i += 1
            if brace_depth == 0:
                return i
        else:
            out.append(ch)
            i += 1
    return n


def strip_dart_comments(source: str) -> str:
    """Replaces Dart `//` line comments and nested `/* ... */` block comments with spaces."""
    out: list[str] = []
    _scan_dart_code(source, out, 0, stop_on_brace=False)
    return "".join(out)


def _check_dart_widget_keys(rel_path: str, raw_text: str) -> list[Violation]:
    stripped = strip_dart_comments(raw_text)
    return [
        Violation(
            rel_path,
            _line_at(raw_text, match.start()),
            RuleId.DART_INLINE_WIDGET_KEY,
            "inline widget Key/ValueKey string literal is forbidden outside core/constants/; use FilmicWidgetKeys",
        )
        for match in DART_INLINE_WIDGET_KEY_RE.finditer(stripped)
    ]


def scan_repository(root: Path) -> list[Violation]:
    """Scans `root` and returns all lint-hygiene violations in deterministic path order."""
    violations: list[Violation] = []
    local_needles = _runtime_local_path_needles(root)
    for path in _iter_repo_files(root):
        rel_path = path.relative_to(root).as_posix()
        suffix = path.suffix.lower()
        check_length = (
            suffix in LINE_COUNT_EXTENSIONS or path.name in LINE_COUNT_BASENAMES
        )
        if not check_length and suffix not in (".rs", ".dart", ".kt", ".wgsl"):
            continue
        try:
            raw_text = path.read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as err:
            violations.append(
                Violation(
                    rel_path,
                    1,
                    RuleId.UNREADABLE_SOURCE,
                    f"failed to read UTF-8 source: {err}",
                )
            )
            continue

        if check_length:
            line_count = max(raw_text.count("\n"), len(raw_text.splitlines()))
            if line_count > MAX_FILE_LINES:
                violations.append(
                    Violation(
                        rel_path,
                        line_count,
                        RuleId.FILE_TOO_LONG,
                        f"file has {line_count} lines (must be <= {MAX_FILE_LINES})",
                    )
                )

        if (
            not rel_path.startswith(GENERATED_DART_PREFIX)
            and not Path(rel_path).name.startswith(GENERATED_RUST_PREFIX)
            and rel_path != "scripts/lint_hygiene.py"
        ):
            for idx, line in enumerate(raw_text.splitlines(), start=1):
                if leak_match := BANNED_HOST_OR_INTERNAL_RE.search(line):
                    violations.append(
                        Violation(
                            rel_path,
                            idx,
                            RuleId.INTERNAL_OR_HOST_LEAK,
                            f"machine-specific or internal token `{leak_match.group(0)}` is forbidden",
                        )
                    )
                elif local_hit := next((n for n in local_needles if n in line), None):
                    violations.append(
                        Violation(
                            rel_path,
                            idx,
                            RuleId.INTERNAL_OR_HOST_LEAK,
                            f"local host path `{local_hit}` is forbidden",
                        )
                    )

        if (
            suffix in NOLINT_CODE_EXTENSIONS
            and not rel_path.startswith(GENERATED_DART_PREFIX)
            and not Path(rel_path).name.startswith(GENERATED_RUST_PREFIX)
            and rel_path != "scripts/lint_hygiene.py"
        ):
            for idx, line in enumerate(raw_text.splitlines(), start=1):
                if NOLINT_COMMENT_RE.search(line):
                    violations.append(
                        Violation(
                            rel_path,
                            idx,
                            RuleId.NOLINT_COMMENT,
                            f"banned NOLINT comment: {line.strip()}",
                        )
                    )

        if suffix == ".rs":
            violations.extend(_check_rust_file(rel_path, raw_text))
        elif suffix == ".wgsl":
            violations.extend(_check_wgsl_file(rel_path, raw_text))
        elif suffix == ".py" and rel_path != "scripts/lint_hygiene.py":
            for idx, line in enumerate(raw_text.splitlines(), start=1):
                if PYTHON_NOQA_RE.search(line):
                    violations.append(
                        Violation(
                            rel_path,
                            idx,
                            RuleId.PYTHON_NOQA,
                            f"banned Python lint suppression: {line.strip()}",
                        )
                    )
        elif suffix == ".swift":
            for idx, line in enumerate(raw_text.splitlines(), start=1):
                if SWIFT_LINT_DISABLE_RE.search(line):
                    violations.append(
                        Violation(
                            rel_path,
                            idx,
                            RuleId.SWIFT_LINT_DISABLE,
                            f"banned SwiftLint suppression: {line.strip()}",
                        )
                    )
        elif suffix == ".dart" and not rel_path.startswith(GENERATED_DART_PREFIX):
            for idx, line in enumerate(raw_text.splitlines(), start=1):
                if DART_IGNORE_RE.search(line):
                    violations.append(
                        Violation(
                            rel_path,
                            idx,
                            RuleId.DART_IGNORE,
                            f"banned analyzer suppression: {line.strip()}",
                        )
                    )
            if rel_path.startswith(DART_LIB_PREFIX) and not rel_path.startswith(
                DART_CONSTANTS_PREFIX
            ):
                violations.extend(_check_dart_widget_keys(rel_path, raw_text))
        elif suffix == ".kt":
            for idx, line in enumerate(raw_text.splitlines(), start=1):
                if KOTLIN_SUPPRESS_RE.search(line):
                    violations.append(
                        Violation(
                            rel_path,
                            idx,
                            RuleId.KOTLIN_SUPPRESS,
                            f"banned @Suppress annotation: {line.strip()}",
                        )
                    )
        elif path.name in CLIPPY_CONFIG_BASENAMES:
            for idx, line in enumerate(raw_text.splitlines(), start=1):
                if CLIPPY_MAX_STRUCT_BOOLS_RE.search(line.split("#", 1)[0]):
                    violations.append(
                        Violation(
                            rel_path,
                            idx,
                            RuleId.CLIPPY_BANNED_CONFIG,
                            "max-struct-bools override in clippy.toml is banned; refactor structs instead",
                        )
                    )
    return violations


class LintHygieneTests(unittest.TestCase):
    """Deterministic unit tests for Rust lexing, cfg_attr parsing, and repository rules."""

    QUOTE_CHAR_ENGINE_FILES: Final[tuple[str, ...]] = (
        "core/camera/rust/filmic_engine/build.rs",
        "core/camera/rust/filmic_engine/src/api/raw_metadata.rs",
        "core/camera/rust/filmic_engine/src/capture/exif_xmp/mod.rs",
        "core/camera/rust/filmic_engine/src/capture/exif_xmp/parser.rs",
        "core/camera/rust/filmic_engine/src/capture/photo_frame/glyphs.rs",
        "core/camera/rust/filmic_engine/src/capture/windows_camera/mod.rs",
        "core/camera/rust/filmic_engine/src/color_science/aces_cct/mod.rs",
        "crates/cube-lut/src/cube.rs",
        "core/camera/rust/filmic_engine/src/native_video_bridge/c_abi.rs",
        "core/camera/rust/filmic_engine/src/native_video_bridge/container.rs",
    )

    def test_char_and_byte_literals_preserve_quote_parity_with_lifetimes(self) -> None:
        snippet = (
            "pub fn lex<'a, 'static_lt>(s: &'a str, b: &'_ [u8]) -> bool {\n"
            "    let chars = ['a', '\"', '\\\"', '\\'', '\\\\', '\\x7f', '\\u{10ffff}'];\n"
            "    let bytes = [b'a', b'\"', b'\\\"', b'\\'', b'\\\\', b'\\x7f'];\n"
            '    let raw_bytes = br#"#[allow(dead_code)] let _ = 1;"#;\n'
            "    !s.is_empty() && !b.is_empty() && !chars.is_empty() && !bytes.is_empty()"
            " && !raw_bytes.is_empty()\n"
            "}\n"
        )
        stripped = strip_rust_comments_and_strings(snippet)
        self.assertEqual(len(stripped), len(snippet))
        self.assertEqual(_check_rust_file("src/lex.rs", snippet), [])

        with_allow = snippet + "#[allow(dead_code)]\nfn hidden() {}\n"
        allow_violations = _check_rust_file("src/lex.rs", with_allow)
        self.assertEqual([v.rule for v in allow_violations], [RuleId.RUST_ALLOW_ATTR])
        self.assertEqual(allow_violations[0].line, 7)

        with_let = snippet + "fn discard() { let _ = 1; }\n"
        let_violations = _check_rust_file("src/lex.rs", with_let)
        self.assertEqual([v.rule for v in let_violations], [RuleId.RUST_LET_UNDERSCORE])

    def test_cfg_attr_and_unconditional_struct_excessive_bools_detection(self) -> None:
        bad_rust = (
            "#[cfg_attr(test, allow(dead_code))]\n"
            "fn a() {}\n"
            '#![cfg_attr(unix, expect(clippy::cast_lossless, reason = "inner"))]\n'
            '#[cfg_attr(not(target_arch = "wasm32"), derive(serde::Serialize))]\n'
            '#[expect(clippy::struct_excessive_bools, reason = "banned everywhere")]\n'
            "pub struct Flags { a: bool, b: bool, c: bool, d: bool }\n"
            '#[cfg_attr(unix, cfg_attr(test, expect(clippy::float_cmp, reason = "x")))]\n'
            "fn b() {}\n"
        )
        rules = [v.rule for v in _check_rust_file("src/flags.rs", bad_rust)]
        self.assertEqual(
            rules,
            [
                RuleId.RUST_ALLOW_ATTR,
                RuleId.RUST_INNER_EXPECT,
                RuleId.RUST_BANNED_EXPECT,
                RuleId.RUST_BANNED_EXPECT,
            ],
        )

        clean_rust = (
            '#[should_panic(expected = "#[allow(dead_code)] let _ = 1;")]\n'
            '#[expect(clippy::cast_lossless, reason = " mentions dead_code in string ")]\n'
            'fn ok() { include!(concat!(env!("OUT_DIR"), "/gen.rs")); }\n'
        )
        self.assertEqual(_check_rust_file("src/ok.rs", clean_rust), [])

        bad_inc = 'fn bad() { include!("handwritten.rs"); }\n'
        self.assertEqual(
            [v.rule for v in _check_rust_file("src/bad_inc.rs", bad_inc)],
            [RuleId.RUST_INCLUDE_MACRO],
        )

    def test_real_engine_quote_char_files_catch_injected_violations(self) -> None:
        repo_root = Path(__file__).resolve().parent.parent
        probe = "\n#[allow(dead_code)]\nfn __probe() { let _ = 1; }\n"
        checked = 0
        for rel in self.QUOTE_CHAR_ENGINE_FILES:
            full = repo_root / rel
            if not full.is_file():
                continue
            checked += 1
            raw = full.read_text(encoding="utf-8")
            self.assertEqual(
                _check_rust_file(rel, raw), [], f"unexpected violation in {rel}"
            )

            first_quote_pos = raw.find("'\"'")
            self.assertNotEqual(
                first_quote_pos, -1, f"expected quote char literal in {rel}"
            )
            after_line_nl = raw.find("\n", first_quote_pos)
            insert_at = len(raw) if after_line_nl == -1 else after_line_nl + 1
            mid_injected = raw[:insert_at] + probe + raw[insert_at:]
            mid_rules = {v.rule for v in _check_rust_file(rel, mid_injected)}
            self.assertIn(
                RuleId.RUST_ALLOW_ATTR, mid_rules, f"missed mid #[allow] in {rel}"
            )
            self.assertIn(
                RuleId.RUST_LET_UNDERSCORE, mid_rules, f"missed mid let _ in {rel}"
            )

            eof_injected = raw + probe
            eof_rules = {v.rule for v in _check_rust_file(rel, eof_injected)}
            self.assertIn(
                RuleId.RUST_ALLOW_ATTR, eof_rules, f"missed EOF #[allow] in {rel}"
            )
            self.assertIn(
                RuleId.RUST_LET_UNDERSCORE, eof_rules, f"missed EOF let _ in {rel}"
            )
        self.assertGreater(checked, 0)

    def test_scan_repository_line_limits_and_multi_language_rules(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for subdir in (
                "core",
                "flutter_app/lib/src/rust",
                "flutter_app/android",
                "flutter_app/ios",
                "scripts",
            ):
                (root / subdir).mkdir(parents=True)
            fixtures = {
                "core/frb_generated.rs": "#[allow(dead_code)]\n",
                "flutter_app/lib/src/rust/gen.dart": "// ignore_for_file: type=lint\n",
                "core/ok.rs": "pub const X: u32 = 1;\n" * MAX_FILE_LINES,
                "core/long.rs": "pub const X: u32 = 1;\n" * (MAX_FILE_LINES + 1),
                "core/skip.rs": "#[rustfmt::skip]\nfn a() {}\n#[cfg_attr(test, rustfmt::skip)]\nfn b() {}\n",
                "flutter_app/lib/bad.dart": "// ignore: unused_field\n",
                "flutter_app/android/Bad.kt": '@Suppress("UNCHECKED_CAST")\n',
                "flutter_app/ios/Bad.swift": "// swiftlint:disable force_cast\nlet x = 1 // NOLINT\n",
                "scripts/bad_helper.py": "x = 1  # noqa: E731\n",
                "clippy.toml": "# max-struct-bools = 5 in comments\nmax-struct-bools = 5\n",
                "core/clean.tmpl.wgsl": "// select(a, b, c)\nfn f() -> f32 { return select_f32(0.0, 1.0, true); }\n",
                "core/bad.tmpl.wgsl": "fn f(c: bool) -> f32 { return select(0.0, 1.0, c); }\n",
            }
            for rel, body in fixtures.items():
                (root / rel).write_text(body, encoding="utf-8")
            violations = scan_repository(root)
            rules = {(v.rel_path, v.rule) for v in violations}
            self.assertEqual(
                rules,
                {
                    ("clippy.toml", RuleId.CLIPPY_BANNED_CONFIG),
                    ("core/bad.tmpl.wgsl", RuleId.WGSL_RAW_SELECT),
                    ("core/long.rs", RuleId.FILE_TOO_LONG),
                    ("core/skip.rs", RuleId.RUST_RUSTFMT_SKIP),
                    ("flutter_app/lib/bad.dart", RuleId.DART_IGNORE),
                    ("flutter_app/android/Bad.kt", RuleId.KOTLIN_SUPPRESS),
                    ("flutter_app/ios/Bad.swift", RuleId.SWIFT_LINT_DISABLE),
                    ("flutter_app/ios/Bad.swift", RuleId.NOLINT_COMMENT),
                    ("scripts/bad_helper.py", RuleId.PYTHON_NOQA),
                },
            )
            skip_lines = [v.line for v in violations if v.rel_path == "core/skip.rs"]
            self.assertEqual(skip_lines, [1, 3])
            clippy_violation = next(
                v for v in violations if v.rel_path == "clippy.toml"
            )
            self.assertEqual(clippy_violation.line, 2)

    def test_wgsl_raw_select_detection_and_comment_stripping(self) -> None:
        clean_wgsl = """/*! ---
description: "avoid select(a, b, cond) in shaders"
--- */
// select(a, b, cond)
/* outer /* nested select(x, y, z) */ select(a, b, cond) */
fn select_f32(f_val: f32, t_val: f32, cond: bool) -> f32 {
    if (cond) { return t_val; } else { return f_val; }
}
fn eval(a: f32, b: f32, c: bool) -> f32 { return select_f32(a, b, c); }
"""
        self.assertEqual(_check_wgsl_file("src/clean.tmpl.wgsl", clean_wgsl), [])
        bad_wgsl = (
            f"{clean_wgsl}fn bad(c: bool) -> f32 {{ return select(0.0, 1.0, c); }}\n"
        )
        violations = _check_wgsl_file("src/bad.tmpl.wgsl", bad_wgsl)
        self.assertEqual(
            [(v.line, v.rule) for v in violations], [(10, RuleId.WGSL_RAW_SELECT)]
        )

    def test_dart_inline_widget_key_detection_and_constants_exemption(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for subdir in (
                "flutter_app/lib/src/core/constants",
                "flutter_app/lib/src/features",
                "flutter_app/lib/src/rust",
                "flutter_app/test",
            ):
                (root / subdir).mkdir(parents=True)
            fixtures = {
                "flutter_app/lib/src/core/constants/filmic_widget_keys.dart": (
                    "import 'package:flutter/foundation.dart';\n"
                    "abstract final class FilmicWidgetKeys {\n"
                    "  static const Key fooBar = Key('foo_bar');\n"
                    "  static const ValueKey<String> v = ValueKey<String>('v');\n"
                    "}\n"
                ),
                "flutter_app/lib/src/features/x.dart": (
                    "// const Key('commented_out')\n"
                    "/* ValueKey<String>('in_block_comment') */\n"
                    "const String url = 'https://example.com /* not comment';\n"
                    "const k1 = const Key('foo_bar');\n"
                    'final k2 = ValueKey<String>("baz_${1 + 1}");\n'
                ),
                "flutter_app/lib/src/rust/gen.dart": "const k = Key('gen');\n",
                "flutter_app/test/widget_test.dart": "const k = Key('foo_bar');\n",
            }
            for rel, body in fixtures.items():
                (root / rel).write_text(body, encoding="utf-8")
            violations = scan_repository(root)
            self.assertEqual(
                [(v.rel_path, v.line, v.rule) for v in violations],
                [
                    (
                        "flutter_app/lib/src/features/x.dart",
                        4,
                        RuleId.DART_INLINE_WIDGET_KEY,
                    ),
                    (
                        "flutter_app/lib/src/features/x.dart",
                        5,
                        RuleId.DART_INLINE_WIDGET_KEY,
                    ),
                ],
            )

    def test_internal_and_machine_specific_leak_detection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "flutter_app/test").mkdir(parents=True)
            host_leak = "http://demo.corp.invalid:8765/\n"
            path_leak = "export ROOT=/home/alice/work\n"
            serial_leak = "adb -s 12345ABCD67890 shell ls\n"
            udid_leak = "device = 00001111-2222333344445555\n"
            (root / "flutter_app/test/leak_test.dart").write_text(
                host_leak, encoding="utf-8"
            )
            (root / "README.md").write_text(
                "Clean intro\n" + path_leak + serial_leak + udid_leak,
                encoding="utf-8",
            )
            violations = scan_repository(root)
            self.assertEqual(
                [(v.rel_path, v.line, v.rule) for v in violations],
                [
                    ("README.md", 2, RuleId.INTERNAL_OR_HOST_LEAK),
                    ("README.md", 3, RuleId.INTERNAL_OR_HOST_LEAK),
                    ("README.md", 4, RuleId.INTERNAL_OR_HOST_LEAK),
                    (
                        "flutter_app/test/leak_test.dart",
                        1,
                        RuleId.INTERNAL_OR_HOST_LEAK,
                    ),
                ],
            )


def run_self_tests(verbose: bool = False) -> bool:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(LintHygieneTests)
    buf = sys.stderr if verbose else io.StringIO()
    result = unittest.TextTestRunner(stream=buf, verbosity=2 if verbose else 0).run(
        suite
    )
    if not result.wasSuccessful():
        if not verbose and isinstance(buf, io.StringIO):
            sys.stderr.write(buf.getvalue())
        return False
    if verbose:
        print(f"lint_hygiene self-tests: OK ({result.testsRun} passed).")
    return True


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Run Filmic lint hygiene checks.")
    parser.add_argument(
        "--root",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="Repository root directory to scan.",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run built-in unit tests verbosely and exit.",
    )
    args = parser.parse_args(argv)
    if args.self_test:
        return 0 if run_self_tests(verbose=True) else 1
    violations = scan_repository(args.root.resolve())
    if violations:
        for violation in violations:
            print(violation.format_line(), file=sys.stderr)
        print(
            f"lint_hygiene: FAILED with {len(violations)} violation(s).",
            file=sys.stderr,
        )
        return 1
    if not run_self_tests(verbose=False):
        return 1
    print("lint_hygiene: OK (0 violations).")
    return 0


if __name__ == "__main__":
    sys.exit(main())
