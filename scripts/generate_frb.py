#!/usr/bin/env python3
"""Deterministic `flutter_rust_bridge` codegen with `< 1,100`-line Rust/Dart splitting.

Codegen runs in a throwaway staging copy (failures never touch committed bindings); outputs
then get `// SAFETY:` comments, lint allowances, `#[path]` Rust submodules, Dart `part`-file
class chains, hand-written Dart enum substitution, and legacy barrel re-exports.
Usage: `python3 scripts/generate_frb.py [--check | --if-stale | --self-test]`.
"""

from __future__ import annotations

import argparse
from collections.abc import Callable, Iterable, Mapping
import difflib
import hashlib
import json
import os
from pathlib import Path
import posixpath
import re
import shutil
import subprocess
import sys
import tempfile
from typing import Final
import unittest

REPO_ROOT: Final = Path(__file__).resolve().parent.parent
FRB_CONFIG: Final = "flutter_rust_bridge.yaml"
CRATE_REL: Final = Path("core/camera/rust/filmic_engine")
RUST_SRC_REL: Final = CRATE_REL / "src"
FLUTTER_REL: Final = Path("flutter_app")
DART_SRC_REL: Final = FLUTTER_REL / "lib/src"
DART_OUT_REL: Final = DART_SRC_REL / "rust"
STAMP_REL: Final = Path("target/frb_codegen.stamp.json")
EXPAND_TARGET_REL: Final = Path("target/frb_expand")
ROOT_STAGE_FILES: Final = ("Cargo.toml", "Cargo.lock", FRB_CONFIG)
FLUTTER_STAGE_FILES: Final = tuple(
    "pubspec.yaml pubspec.lock analysis_options.yaml .dart_tool/package_config.json".split()
)
CRATE_STAGE_EXCLUDES: Final = frozenset({"target", "test_data"})
SIBLING_PATH_DEPS: Final[tuple[str, ...]] = ()
SIBLING_PATH_DEP_RE: Final = re.compile(r'path\s*=\s*"\.\./([^/"\\]+)(?:/|")')


def discover_sibling_path_deps(cargo_toml: Path) -> tuple[str, ...]:
    """Returns sorted sibling directory names referenced as `../<dir>` in `Cargo.toml`."""
    discovered = {
        match.group(1)
        for match in SIBLING_PATH_DEP_RE.finditer(
            cargo_toml.read_text(encoding="utf-8")
        )
        if match.group(1) not in {".", ".."}
    }
    return tuple(sorted(set(SIBLING_PATH_DEPS) | discovered))


CARGO_BIN: Final = Path.home() / ".cargo/bin"
FLUTTER_BIN_FALLBACK: Final = Path.home() / ".local/share/flutter/bin"
FRB_CODEGEN_ENV: Final = "FRB_CODEGEN_BIN"
FRB_CODEGEN_BIN_NAME: Final = (
    "flutter_rust_bridge_codegen.exe"
    if os.name == "nt"
    else "flutter_rust_bridge_codegen"
)
FRB_TOOLS_SUBDIR: Final = Path(".local/share/filmic-tools")
FRB_PINNED_VERSION_RE: Final = re.compile(
    r'^\s*flutter_rust_bridge\s*=\s*(?:"=?([^"]+)"|\{[^}]*version\s*=\s*"=?([^"]+)")',
    re.M,
)
FRB_VERSION_TOKEN_RE: Final = re.compile(r"\b(\d+\.\d+\.\d+(?:[-+][\w.-]+)?)\b")


def resolve_flutter_bin() -> Path:
    """Flutter SDK `bin/` directory: `$FLUTTER_ROOT/bin`, `dart` on `PATH`, or fallback."""
    root = os.environ.get("FLUTTER_ROOT")
    if root and (Path(root) / "bin" / "dart").exists():
        return Path(root) / "bin"
    on_path = shutil.which("dart")
    return Path(on_path).resolve().parent if on_path else FLUTTER_BIN_FALLBACK


def parse_pinned_frb_version(cargo_toml: Path) -> str:
    """Parses the workspace-pinned `flutter_rust_bridge` version from `Cargo.toml`."""
    match = FRB_PINNED_VERSION_RE.search(cargo_toml.read_text(encoding="utf-8"))
    if match is None:
        raise GenerationError(
            f"cannot find pinned `flutter_rust_bridge` version in {cargo_toml}"
        )
    return (match.group(1) or match.group(2) or "").strip()


def isolated_frb_codegen_root(version: str, home: Path | None = None) -> Path:
    return (home or Path.home()) / FRB_TOOLS_SUBDIR / f"frb-{version}"


def probe_frb_codegen_version(binary: Path) -> str | None:
    """Returns the version reported by `<binary> --version`, or `None` if unavailable."""
    try:
        proc = subprocess.run(
            [str(binary), "--version"], capture_output=True, text=True, check=False
        )
    except OSError:
        return None
    if proc.returncode != 0:
        return None
    match = FRB_VERSION_TOKEN_RE.search(f"{proc.stdout}\n{proc.stderr}")
    return match.group(1) if match else None


def resolve_frb_codegen(
    expected_version: str,
    *,
    env: Mapping[str, str] | None = None,
    home: Path | None = None,
    cargo_bin: Path = CARGO_BIN,
    which: Callable[[str], str | None] = shutil.which,
    probe_version: Callable[[Path], str | None] = probe_frb_codegen_version,
    binary_name: str = FRB_CODEGEN_BIN_NAME,
) -> Path:
    """Resolves a `flutter_rust_bridge_codegen` matching `expected_version`."""
    env_map = os.environ if env is None else env
    install_cmd = (
        f'cargo install --root "$HOME/{FRB_TOOLS_SUBDIR.as_posix()}/frb-{expected_version}" '
        f"--version {expected_version} --locked flutter_rust_bridge_codegen"
    )
    if override := env_map.get(FRB_CODEGEN_ENV, "").strip():
        candidate = Path(override)
        if not (candidate.is_file() and os.access(candidate, os.X_OK)):
            raise GenerationError(
                f"{FRB_CODEGEN_ENV}={candidate} is not executable; install via:\n  {install_cmd}"
            )
        found = probe_version(candidate)
        if found != expected_version:
            raise GenerationError(
                f"{FRB_CODEGEN_ENV}={candidate} is {found or 'unknown'}, expected {expected_version}; "
                f"install via:\n  {install_cmd}"
            )
        return candidate
    candidates = [
        isolated_frb_codegen_root(expected_version, home) / "bin" / binary_name,
        cargo_bin / binary_name,
        *([Path(p)] if (p := which(binary_name)) else []),
    ]
    seen: set[Path] = set()
    mismatches: list[str] = []
    for candidate in candidates:
        key = candidate.resolve() if candidate.exists() else candidate
        if key in seen or not (candidate.is_file() and os.access(candidate, os.X_OK)):
            continue
        seen.add(key)
        found = probe_version(candidate)
        if found == expected_version:
            return candidate
        mismatches.append(f"{candidate} (found {found or 'unknown'})")
    detail = "; ".join(mismatches) if mismatches else "none found"
    raise GenerationError(
        f"no `flutter_rust_bridge_codegen` matching pinned {expected_version} "
        f"(checked: {detail}). Install an isolated copy via:\n  {install_cmd}"
    )


FLUTTER_BIN: Final = resolve_flutter_bin()
RUSTFMT_TOOLCHAINS: Final = ("+nightly", "")
RUST_EDITION: Final = "2024"
BUILD_JOBS: Final = "2"
LOG_NOISE: Final = (" INFO ", " WARN ")
LOG_TAIL_LINES: Final = 25
DIFF_PREVIEW_LINES: Final = 30
MAX_GENERATED_LINES: Final = 1_099
CHUNK_LINE_BUDGET: Final = 1_000

RUST_PREFIX: Final = "frb_generated"
RUST_MAIN: Final = f"{RUST_PREFIX}.rs"
RUST_PRELUDE: Final = "use super::*;\n"
RUST_ALLOW_OPEN: Final = "#![allow("
RUST_EXTRA_ALLOWS: Final = tuple(
    "dead_code unused_qualifications unreachable_pub "
    "clippy::all clippy::pedantic clippy::unimplemented".split()
)
RUST_SECTIONS: Final = (
    ("// Section: wire_funcs", "wire"),
    ("// Section: dart2rust", "decode"),
    ("// Section: rust2dart", "encode"),
)
RUST_UNSAFE_BLOCK: Final = re.compile(r"\bunsafe\s*\{")
RUST_SAFETY: Final = "// SAFETY:"
RUST_SAFETY_LOOKAHEAD: Final = 3
RUST_SSE_WIRE: Final = re.compile(r"Dart2RustMessageSse::from_wire\(")
RUST_SSE_WIRE_SAFETY: Final = (
    "ptr_, rust_vec_len_, and data_len_ are valid SSE wire buffer parameters "
    "passed across FFI by flutter_rust_bridge."
)
RUST_TOP_LEVEL_FN: Final = re.compile(r"^fn ", re.M)
RUST_REEXPORT_LOCAL_MOD: Final = re.compile(r"^pub\s+use\s+(io|web)::\*;\s*$")
RUST_MOD_DECL: Final = '#[path = "{0}.rs"]\nmod {0};\npub(crate) use {0}::*;\n'

DART_MAIN: Final = "frb_generated.dart"
DART_SPLIT_CLASSES: Final = {
    DART_MAIN: (("RustLibApiImpl", ""), ("RustLibApi", "_api")),
    "frb_generated.io.dart": (("RustLibApiImplPlatform", ""),),
    "frb_generated.web.dart": (("RustLibApiImplPlatform", ""),),
}
DART_GROUPS: Final = (
    ("dco_decode_", "dco"),
    ("sse_decode_", "sse"),
    ("sse_encode_", "sse_encode"),
)
DART_DEFAULT_GROUP: Final = "wire"
DART_PART_BANNER: Final = "// GENERATED PART FILE - DO NOT EDIT"
DART_CONST_META: Final = re.compile(r"^\s+TaskConstMeta(?: get k\w*ConstMeta\b|\s*$)")
DART_IGNORE: Final = re.compile(r"^// ignore_for_file:")
DART_INDENT: Final = "  "
DART_CLASS_HEAD: Final = (
    r"^((?:abstract )?)class {} extends (\S+)( implements .+)? \{{$"
)
DART_EXTERNAL_ENUMS: Final = {
    "HardwareLogSource": "services/hardware_camera_models.dart"
}
# FRB over-escapes Dart contextual keyword `on`, breaking persisted enum `.name` parity.
DART_ENUM_RENAMES: Final = {("capture/gps.dart", "on_"): "on"}
DART_HAND_VARIANT: Final = re.compile(r"^\s+(\w+)\(")
DART_GEN_VARIANT: Final = re.compile(r"^\s+(\w+)[,;]?$")
# Legacy barrels re-export generated modules so existing `lib/src/rust/*` importers compile.
DART_COMPAT_EXPORTS: Final = {
    barrel: tuple(f"{module}.dart" for module in modules.split())
    for barrel, modules in {
        "api.dart": "api/capture api/framing_and_limits api/gpu_cache api/manifest "
        "api/video api/viewfinder capture/af_tracking capture/error capture/finishing "
        "capture/lens capture/orientation capture/transform",
        "api/framing_and_limits.dart": "capture/exposure_limits capture/photo_frame",
        "presets.dart": "color_science/lut_3d",
    }.items()
}

TOOL_DIRS: Final = (FLUTTER_BIN, CARGO_BIN)
OPENERS: Final = "([{"
CLOSERS: Final = ")]}"
LEXEMES: Final = {
    True: re.compile(r"""(?P<cmt>/\*)|r(?P<raw>#*)"|(?P<q>")|'(?:\\.[^']*|[^'\\])'"""),
    False: re.compile(r"""(?P<cmt>/\*)|(?P<q>'''|\"\"\"|'|")"""),
}


class GenerationError(RuntimeError):
    """Raised when codegen or a post-processing invariant fails."""


def bracket_depths(lines: Iterable[str], rust: bool) -> list[int]:
    """Bracket depth before each line, ignoring strings, char literals, and comments."""
    depth, closer, out = 0, "", []
    for line in lines:
        out.append(depth)
        i = 0
        while i < len(line):
            if closer:
                end = line.find(closer, i)
                while end >= 0 and len(closer) == 1 and is_escaped(line, end):
                    end = line.find(closer, end + 1)
                if end < 0:
                    break
                i, closer = end + len(closer), ""
            elif line.startswith("//", i):
                break
            elif lexeme := LEXEMES[rust].match(line, i):
                raw = lexeme.groupdict().get("raw")
                closer = (
                    "*/" if lexeme["cmt"] else ('"' + raw if raw is not None else "")
                )
                closer = lexeme["q"] or closer
                i = lexeme.end()
            else:
                depth += (line[i] in OPENERS) - (line[i] in CLOSERS)
                i += 1
    return out


def is_escaped(line: str, idx: int) -> bool:
    return (len(line[:idx]) - len(line[:idx].rstrip("\\"))) % 2 == 1


def split_units(
    lines: list[str],
    rust: bool,
    starts: Callable[[str], bool],
    is_prefix: Callable[[str], bool],
    attach: Callable[[str], bool] = lambda _: False,
    unit_complete: Callable[[list[str]], bool] = lambda _: True,
) -> list[list[str]]:
    """Splits depth-0 items; leading attributes/comments and `attach` lines stay grouped."""
    units: list[list[str]] = []
    depths = bracket_depths(lines, rust)
    # Explicit check instead of `zip(strict=True)`: Xcode build phases run this
    # script with the system Python 3.9, which predates the `strict` keyword.
    if len(depths) != len(lines):
        raise ValueError(
            f"bracket depth count {len(depths)} != line count {len(lines)}"
        )
    for line, depth in zip(lines, depths):
        new = depth == 0 and starts(line) and not attach(line)
        if not units or (
            new
            and not all(is_prefix(ln) for ln in units[-1])
            and unit_complete(units[-1])
        ):
            units.append([])
        units[-1].append(line)
    return units


def pack_units(units: list[list[str]], budget: int, label: str) -> list[list[str]]:
    """Greedily packs units into chunks of at most `budget` lines."""
    chunks: list[list[str]] = []
    for unit in units:
        if len(unit) > budget:
            raise GenerationError(f"{label}: {len(unit)}-line item exceeds {budget}")
        if not chunks or len(chunks[-1]) + len(unit) > budget:
            chunks.append([])
        chunks[-1].extend(unit)
    return chunks


def suffix(index: int) -> str:
    return f"_{index + 1}" if index else ""


def line_count(text: str) -> int:
    return max(text.count("\n"), len(text.splitlines()))


def inject_safety_comments(text: str) -> str:
    """Prefixes every generated `unsafe {` block with its documented invariant."""
    lines, out = text.splitlines(), []
    for idx, line in enumerate(lines):
        is_code = not line.lstrip().startswith("//")
        needs = is_code and RUST_UNSAFE_BLOCK.search(line)
        if needs and (not out or RUST_SAFETY not in out[-1]):
            window = "".join(lines[idx : idx + RUST_SAFETY_LOOKAHEAD])
            if not RUST_SSE_WIRE.search(window):
                raise GenerationError(f"undocumented generated unsafe: {line.strip()}")
            indent = line[: len(line) - len(line.lstrip())]
            out.append(f"{indent}{RUST_SAFETY} {RUST_SSE_WIRE_SAFETY}")
        out.append(line)
    return "\n".join(out) + "\n"


def extend_allows(header: str) -> str:
    """Adds workspace lints that generated code cannot satisfy to `#![allow(...)]`."""
    if RUST_ALLOW_OPEN not in header:
        raise GenerationError(f"generated Rust lacks `{RUST_ALLOW_OPEN}`")
    listed = header.split(RUST_ALLOW_OPEN, 1)[1].split(")]")[0]
    have = set(re.findall(r"[\w:]+", listed))
    extra = "".join(f"\n    {x}," for x in RUST_EXTRA_ALLOWS if x not in have)
    return header.replace(RUST_ALLOW_OPEN, RUST_ALLOW_OPEN + extra, 1)


def split_rust(text: str, budget: int = CHUNK_LINE_BUDGET) -> dict[str, str]:
    """Splits the generated Rust file into a root module plus `#[path]` submodules."""
    lines = text.splitlines()
    missing = [marker for marker, _ in RUST_SECTIONS if marker not in lines]
    if missing:
        raise GenerationError(f"generated Rust lacks section markers {missing}")
    starts = [lines.index(marker) for marker, _ in RUST_SECTIONS] + [len(lines)]
    files: dict[str, str] = {}
    decls: list[str] = []
    for (_, group), start, end in zip(RUST_SECTIONS, starts, starts[1:]):
        units = split_units(
            lines[start:end],
            rust=True,
            starts=lambda ln: bool(ln.strip())
            and ln[0] not in " \t" + OPENERS + CLOSERS,
            is_prefix=lambda ln: not ln.strip() or ln.startswith(("#[", "#![", "//")),
            attach=lambda ln: ln.startswith("where"),
        )
        merged_units: list[list[str]] = []
        for unit in units:
            if merged_units and any(RUST_REEXPORT_LOCAL_MOD.match(ln) for ln in unit):
                merged_units[-1].extend(unit)
            else:
                merged_units.append(unit)
        for idx, chunk in enumerate(pack_units(merged_units, budget, f"rust {group}")):
            name = f"{RUST_PREFIX}_{group}{suffix(idx)}"
            body = RUST_TOP_LEVEL_FN.sub("pub(crate) fn ", "\n".join(chunk).strip("\n"))
            files[f"{name}.rs"] = f"{RUST_PRELUDE}\n{body}\n"
            decls.append(RUST_MOD_DECL.format(name))
    header = extend_allows("\n".join(lines[: starts[0]]).rstrip() + "\n")
    files[RUST_MAIN] = header + "\n" + "\n".join(decls)
    return files


def insert_directives(text: str, directives: list[str]) -> str:
    """Inserts directives after the last `import`/`export`/`part` (multi-line aware)."""
    lines, at, idx = text.splitlines(), 0, 0
    while idx < len(lines):
        if lines[idx].startswith(("import ", "export ", "part ")):
            while not lines[idx].rstrip().endswith(";"):
                idx += 1
            at = idx + 1
        idx += 1
    return "\n".join(lines[:at] + directives + lines[at:]) + "\n"


def relative_import(target: str, importer: str) -> str:
    return posixpath.relpath(target, Path(importer).parent.as_posix())


def dart_group(unit: list[str]) -> str:
    header: list[str] = []
    for ln in unit:
        stripped = ln.lstrip()
        if not stripped or stripped.startswith(("@", "//")):
            continue
        header.append(stripped)
        if any(tok in stripped for tok in ("(", "{", "=>", ";")):
            break
    decl = " ".join(header)
    return next((g for prefix, g in DART_GROUPS if prefix in decl), DART_DEFAULT_GROUP)


def dart_member_complete(unit: list[str]) -> bool:
    """True when the last non-empty line in `unit` ends a Dart member (`;` or `}`)."""
    for ln in reversed(unit):
        stripped = ln.rstrip()
        if stripped:
            return stripped.endswith((";", "}"))
    return False


def split_dart_class(
    library: str,
    text: str,
    name: str,
    budget: int = CHUNK_LINE_BUDGET,
    file_tag: str = "",
) -> dict[str, str]:
    """Turns class `name` into an abstract class chain spread over `part` files."""
    lines = text.splitlines()
    head_re = re.compile(DART_CLASS_HEAD.format(name))
    start = next((i for i, ln in enumerate(lines) if head_re.match(ln)), -1)
    head = head_re.match(lines[start]) if start >= 0 else None
    if head is None:
        raise GenerationError(f"{library}: class `{name}` header not found")
    end = lines.index("}", start)
    units = split_units(
        lines[start + 1 : end],
        rust=False,
        starts=lambda ln: ln.startswith(DART_INDENT) and ln[2:3].strip() != "",
        is_prefix=lambda ln: not ln.strip() or ln.lstrip().startswith(("@", "//")),
        attach=lambda ln: bool(DART_CONST_META.match(ln)),
        unit_complete=dart_member_complete,
    )
    abstract, parent, implements = head.group(1), head.group(2), head.group(3) or ""
    has_ctor = bool(units) and units[0][0].strip().startswith(f"{name}(")
    if not has_ctor and not abstract:
        raise GenerationError(f"{library}: `{name}` must start with its constructor")
    ctor, members = (units[0], units[1:]) if has_ctor else ([], units)
    stem = library.removesuffix(".dart").replace(".", "_") + file_tag
    ignores = [line for line in lines if DART_IGNORE.match(line)]
    banner = [DART_PART_BANNER, *ignores, f"\npart of '{library}';"]
    files, parts = {}, []
    for group in [g for _, g in DART_GROUPS] + [DART_DEFAULT_GROUP]:
        grouped = [unit for unit in members if dart_group(unit) == group]
        camel = "".join(word.capitalize() for word in group.split("_"))
        for idx, chunk in enumerate(pack_units(grouped, budget, f"{library} {group}")):
            part = f"{name}{camel}{idx + 1 if idx else ''}"
            part_ctor = [ln.replace(f"{name}(", f"{part}(", 1) for ln in ctor]
            body = "\n".join((part_ctor + [""] if part_ctor else []) + chunk).rstrip()
            head_line = f"abstract class {part} extends {parent}{implements} {{"
            part_file = f"{stem}_{group}{suffix(idx)}.dart"
            files[part_file] = "\n".join([*banner, "", head_line, body, "}", ""])
            parts.append(f"part '{part_file}';")
            parent = part
    final = [f"{abstract}class {name} extends {parent}{implements} {{", *ctor, "}"]
    rebuilt = "\n".join(lines[:start] + final + lines[end + 1 :])
    files[library] = insert_directives(rebuilt, parts)
    return files


def enum_variants(lines: list[str], header: str, pattern: re.Pattern[str]) -> list[str]:
    """Variant names of the Dart enum declared by `header`, up to its `;` or closing `}`."""
    if header not in lines:
        raise GenerationError(f"Dart `{header}` not found")
    variants = []
    for line in lines[lines.index(header) + 1 :]:
        stripped = line.strip()
        if stripped == "}":
            return variants
        if (match := pattern.match(line)) and not stripped.startswith("//"):
            variants.append(match.group(1))
        if stripped.endswith(";"):
            return variants
    raise GenerationError(f"Dart `{header}` is unterminated")


def substitute_external_enum(
    files: dict[str, str], enum: str, target: str, hand_written: str
) -> dict[str, str]:
    """Drops a generated enum in favour of an identical hand-written Dart enum."""
    header = f"enum {enum} {{"
    owner = next((r for r, t in files.items() if header in t.splitlines()), None)
    if owner is None:
        raise GenerationError(f"generated Dart enum `{enum}` not found")
    lines = files[owner].splitlines()
    generated = enum_variants(lines, header, DART_GEN_VARIANT)
    if generated != enum_variants(hand_written.splitlines(), header, DART_HAND_VARIANT):
        raise GenerationError(f"`{enum}` variants {generated} differ from {target}")
    start = lines.index(header)
    end = lines.index("}", start)
    while start and lines[start - 1].startswith("///"):
        start -= 1
    out = {**files, owner: "\n".join(lines[:start] + lines[end + 1 :]).rstrip() + "\n"}
    for rel, text in out.items():
        if re.search(rf"\b{enum}\b", text) and not text.lstrip().startswith("part of"):
            path = relative_import(target, rel)
            directives = [f"import '{path}' show {enum};"]
            directives += [f"export '{path}' show {enum};"] if rel == owner else []
            out[rel] = insert_directives(text, directives)
    return out


def add_compat_exports(files: dict[str, str]) -> dict[str, str]:
    out = dict(files)
    for barrel, targets in DART_COMPAT_EXPORTS.items():
        missing = [rel for rel in (barrel, *targets) if rel not in out]
        if missing:
            raise GenerationError(f"compat exports miss Dart files {missing}")
        exports = [f"export '{relative_import(t, barrel)}';" for t in targets]
        out[barrel] = insert_directives(out[barrel], exports)
    return out


def fix_dart_enum_variants(files: dict[str, str]) -> dict[str, str]:
    out = dict(files)
    for (rel, old), new in DART_ENUM_RENAMES.items():
        if rel not in out:
            raise GenerationError(f"enum rename target `{rel}` missing")
        out[rel], hits = re.subn(rf"(?m)^(\s+){old}([,;]?)$", rf"\1{new}\2", out[rel])
        if hits != 1:
            raise GenerationError(f"`{rel}` expected 1 `{old}` variant, got {hits}")
    return out


def postprocess_dart(files: dict[str, str], hand: dict[str, str]) -> dict[str, str]:
    for enum, target in DART_EXTERNAL_ENUMS.items():
        files = substitute_external_enum(files, enum, f"../{target}", hand[enum])
    files = normalize_dart_trait_ignore_comments(files)
    files = add_compat_exports(fix_dart_enum_variants(files))
    for library, targets in DART_SPLIT_CLASSES.items():
        for name, file_tag in targets:
            if line_count(files.get(library, "")) > MAX_GENERATED_LINES:
                files = {
                    **files,
                    **split_dart_class(
                        library, files[library], name, file_tag=file_tag
                    ),
                }
    return files


DART_CODEGEN_ERROR_MARKER: Final = "error during generation"
DART_TRAIT_IGNORE_PREFIX: Final = (
    "// These function are ignored because they are on traits"
)
RUSTC_INTERNAL_DERIVE_METHODS: Final = frozenset(
    {"`assert_fields_are_eq`", "`assert_receiver_is_total_eq`"}
)


def normalize_dart_trait_ignore_comments(files: dict[str, str]) -> dict[str, str]:
    """Strips compiler-version-dependent `#[derive(Eq)]` helper methods from FRB comments."""
    out: dict[str, str] = {}
    for rel, text in files.items():
        lines = []
        for line in text.splitlines():
            if line.startswith(DART_TRAIT_IGNORE_PREFIX) and ":" in line:
                head, tail = line.split(":", 1)
                kept = [
                    tok.strip()
                    for tok in tail.split(",")
                    if tok.strip() and tok.strip() not in RUSTC_INTERNAL_DERIVE_METHODS
                ]
                if kept:
                    lines.append(f"{head}: {', '.join(kept)}")
            else:
                lines.append(line)
        out[rel] = "\n".join(lines) + ("\n" if lines and text.endswith("\n") else "")
    return out


def run_tool(cmd: list[str], cwd: Path, label: str) -> None:
    path = os.pathsep.join([os.environ.get("PATH", ""), *map(str, TOOL_DIRS)])
    env = {**os.environ, "PATH": path, "CARGO_BUILD_JOBS": BUILD_JOBS}
    env["CARGO_TARGET_DIR"] = str(REPO_ROOT / EXPAND_TARGET_REL)
    proc = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True)
    if proc.returncode != 0:
        lines = (proc.stdout + proc.stderr).splitlines()
        tail = [ln for ln in lines if not any(noise in ln for noise in LOG_NOISE)]
        detail = "\n".join(tail[-LOG_TAIL_LINES:])
        raise GenerationError(f"{label} failed (exit {proc.returncode}):\n{detail}")


RUSTFMT_BIN_NAME: Final = "rustfmt.exe" if os.name == "nt" else "rustfmt"
RUSTFMT_FALLBACK_DIRS: Final = (
    Path("/opt/homebrew/opt/rustup/bin"),
    Path("/opt/homebrew/bin"),
    Path("/usr/local/bin"),
)


def resolve_rustfmt(
    *,
    env: Mapping[str, str] | None = None,
    cargo_bin: Path = CARGO_BIN,
    which: Callable[[str], str | None] = shutil.which,
    fallback_dirs: tuple[Path, ...] = RUSTFMT_FALLBACK_DIRS,
    binary_name: str = RUSTFMT_BIN_NAME,
) -> Path:
    """Resolves `rustfmt` from `CARGO_HOME/bin`, `~/.cargo/bin`, `PATH`, or Homebrew."""
    env_map = os.environ if env is None else env
    cargo_home = env_map.get("CARGO_HOME", "").strip()
    candidates = [
        *([Path(cargo_home) / "bin" / binary_name] if cargo_home else []),
        cargo_bin / binary_name,
        *([Path(p)] if (p := which(binary_name)) else []),
        *(folder / binary_name for folder in fallback_dirs),
    ]
    for candidate in candidates:
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return candidate
    raise GenerationError(
        f"cannot find executable `{binary_name}` in CARGO_HOME, {cargo_bin}, or PATH"
    )


def format_rust(paths: list[Path], crate: Path) -> None:
    """Formats with nightly rustfmt (as `just fmt-rust`), falling back to stable."""
    rustfmt = str(resolve_rustfmt())
    errors = []
    for toolchain in RUSTFMT_TOOLCHAINS:
        cmd = [rustfmt, *filter(None, [toolchain]), "--edition"]
        cmd += [RUST_EDITION, "--config-path", str(crate / "rustfmt.toml")]
        try:
            return run_tool(cmd + list(map(str, paths)), crate, f"rustfmt {toolchain}")
        except GenerationError as err:
            errors.append(str(err))
    raise GenerationError("\n".join(errors))


def format_dart(dart_dir: Path, flutter_dir: Path) -> None:
    """Formats with the app's pinned Dart language version (as `just fmt-flutter`)."""
    pubspec = (flutter_dir / "pubspec.yaml").read_text()
    package = re.search(r"^name:\s*(\S+)", pubspec, re.M)
    name = package[1] if package else None
    config = json.loads((flutter_dir / ".dart_tool/package_config.json").read_text())
    versions = [p["languageVersion"] for p in config["packages"] if p["name"] == name]
    if not versions:
        raise GenerationError("cannot resolve the Flutter package language version")
    cmd = [str(FLUTTER_BIN / "dart"), "format", f"--language-version={versions[0]}"]
    run_tool(cmd + [str(dart_dir)], flutter_dir, "dart format")


def ensure_flutter_package_config() -> None:
    """Bootstraps `.dart_tool/package_config.json` on fresh clones before staging."""
    pkg_cfg = REPO_ROOT / FLUTTER_REL / ".dart_tool/package_config.json"
    if not pkg_cfg.is_file():
        run_tool(
            [str(FLUTTER_BIN / "flutter"), "pub", "get"],
            REPO_ROOT / FLUTTER_REL,
            "flutter pub get",
        )


def stage_repository(stage: Path) -> Path:
    ensure_flutter_package_config()
    repo = stage / "repo"
    copies = [(rel, rel) for rel in ROOT_STAGE_FILES]
    copies += [(FLUTTER_REL / rel, FLUTTER_REL / rel) for rel in FLUTTER_STAGE_FILES]
    for src, dst in copies:
        (repo / dst).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(REPO_ROOT / src, repo / dst)

    def skipped(_dir: str, names: list[str]) -> list[str]:
        return [
            n for n in names if n in CRATE_STAGE_EXCLUDES or n.startswith(RUST_PREFIX)
        ]

    shutil.copytree(REPO_ROOT / CRATE_REL, repo / CRATE_REL, ignore=skipped)
    if (REPO_ROOT / "crates").is_dir():
        shutil.copytree(REPO_ROOT / "crates", repo / "crates", ignore=skipped)
    (repo / DART_OUT_REL).mkdir(parents=True)
    for dep in discover_sibling_path_deps(REPO_ROOT / "Cargo.toml"):
        if not (REPO_ROOT.parent / dep).is_dir():
            raise GenerationError(f"sibling path dependency `../{dep}` is missing")
        (stage / dep).symlink_to(REPO_ROOT.parent / dep, target_is_directory=True)
    return repo


def build_outputs() -> dict[str, bytes]:
    """Runs codegen in a staging copy and returns `{repo-relative path: bytes}`."""
    expected_version = parse_pinned_frb_version(REPO_ROOT / "Cargo.toml")
    codegen = resolve_frb_codegen(expected_version)
    with tempfile.TemporaryDirectory(prefix="filmic_frb_") as tmp:
        repo = stage_repository(Path(tmp))
        run_tool([str(codegen), "generate"], repo, "flutter_rust_bridge_codegen")
        return postprocess_stage(repo)


def postprocess_stage(repo: Path) -> dict[str, bytes]:
    """Formats, splits, and collects the raw codegen outputs of a staging repository."""
    crate, src = repo / CRATE_REL, repo / RUST_SRC_REL
    dart_dir, flutter_dir = repo / DART_OUT_REL, repo / FLUTTER_REL
    format_rust([src / RUST_MAIN], crate)
    rust = split_rust(inject_safety_comments((src / RUST_MAIN).read_text()))
    for name, text in rust.items():
        (src / name).write_text(text)
    format_rust([src / name for name in rust], crate)
    format_dart(dart_dir, flutter_dir)
    raw = {
        p.relative_to(dart_dir).as_posix(): p.read_text()
        for p in dart_dir.rglob("*.dart")
    }
    hand_dir = REPO_ROOT / DART_SRC_REL
    hand = {e: (hand_dir / t).read_text() for e, t in DART_EXTERNAL_ENUMS.items()}
    for rel, text in postprocess_dart(raw, hand).items():
        (dart_dir / rel).write_text(text)
    format_dart(dart_dir, flutter_dir)
    outputs = {(RUST_SRC_REL / n).as_posix(): (src / n).read_bytes() for n in rust}
    for path in sorted(p for p in dart_dir.rglob("*") if p.is_file()):
        rel = (DART_OUT_REL / path.relative_to(dart_dir)).as_posix()
        outputs[rel] = path.read_bytes()
    enforce_line_limits(outputs)
    enforce_no_codegen_errors(outputs)
    return outputs


def enforce_line_limits(outputs: dict[str, bytes]) -> None:
    oversized = [
        f"{rel} ({count} lines)"
        for rel, data in outputs.items()
        if (count := line_count(data.decode())) > MAX_GENERATED_LINES
    ]
    if oversized:
        raise GenerationError(f"files exceed {MAX_GENERATED_LINES} lines: {oversized}")


def enforce_no_codegen_errors(outputs: dict[str, bytes]) -> None:
    """Fails loudly if any generated Dart file reports an FRB codegen error."""
    dart_prefix = f"{DART_OUT_REL.as_posix()}/"
    findings: list[str] = []
    for rel, data in sorted(outputs.items()):
        if not (rel.startswith(dart_prefix) and rel.endswith(".dart")):
            continue
        for lineno, line in enumerate(data.decode().splitlines(), start=1):
            if DART_CODEGEN_ERROR_MARKER in line.lower():
                findings.append(f"{rel}:{lineno}: {line.strip()}")
    if findings:
        detail = "\n".join(f"  {item}" for item in findings)
        raise GenerationError(
            f"FRB codegen reported `{DART_CODEGEN_ERROR_MARKER}` in generated Dart:\n{detail}"
        )


def current_outputs() -> dict[str, bytes]:
    paths = list((REPO_ROOT / RUST_SRC_REL).glob(f"{RUST_PREFIX}*.rs"))
    paths += [p for p in (REPO_ROOT / DART_OUT_REL).rglob("*") if p.is_file()]
    return {p.relative_to(REPO_ROOT).as_posix(): p.read_bytes() for p in sorted(paths)}


def write_outputs(outputs: dict[str, bytes]) -> list[str]:
    """Atomically replaces changed files, deletes stale ones, and lists touched paths."""
    touched = []
    for rel, data in sorted(outputs.items()):
        target = REPO_ROOT / rel
        if not target.is_file() or target.read_bytes() != data:
            target.parent.mkdir(parents=True, exist_ok=True)
            tmp = target.with_name(f".{target.name}.frbgen.tmp")
            tmp.write_bytes(data)
            os.replace(tmp, target)
            touched.append(rel)
    for rel in sorted(set(current_outputs()) - set(outputs)):
        (REPO_ROOT / rel).unlink()
        touched.append(f"{rel} (deleted)")
    for directory in sorted((REPO_ROOT / DART_OUT_REL).rglob("*"), reverse=True):
        if directory.is_dir() and not any(directory.iterdir()):
            directory.rmdir()
    return touched


def stamp_payload() -> dict[str, str]:
    """Digests of every codegen input (`src/**` minus outputs) and of the outputs."""
    src = REPO_ROOT / RUST_SRC_REL
    inputs = [REPO_ROOT / rel for rel in ROOT_STAGE_FILES] + [Path(__file__).resolve()]
    inputs += [REPO_ROOT / FLUTTER_REL / rel for rel in FLUTTER_STAGE_FILES[:2]]
    inputs += [REPO_ROOT / DART_SRC_REL / rel for rel in DART_EXTERNAL_ENUMS.values()]
    inputs += [REPO_ROOT / CRATE_REL / name for name in ("Cargo.toml", "build.rs")]
    inputs += [p for p in src.rglob("*") if p.is_file() and RUST_PREFIX not in p.name]
    if (REPO_ROOT / "crates").is_dir():
        inputs += [
            p
            for p in (REPO_ROOT / "crates").rglob("*")
            if p.is_file() and "target" not in p.parts
        ]
    entries = {p.relative_to(REPO_ROOT).as_posix(): p.read_bytes() for p in inputs}
    return {"inputs": digest(entries), "outputs": digest(current_outputs())}


def digest(entries: dict[str, bytes]) -> str:
    hasher = hashlib.sha256()
    for rel, data in sorted(entries.items()):
        hasher.update(rel.encode() + b"\0" + data + b"\0")
    return hasher.hexdigest()


def report_drift(expected: dict[str, bytes], actual: dict[str, bytes]) -> list[str]:
    report = []
    for rel in sorted(set(expected) | set(actual)):
        if rel not in actual or rel not in expected:
            report.append(f"{'MISSING' if rel not in actual else 'STALE  '}  {rel}")
        elif expected[rel] != actual[rel]:
            diff = difflib.unified_diff(
                actual[rel].decode().splitlines(),
                expected[rel].decode().splitlines(),
                f"committed/{rel}",
                f"generated/{rel}",
                lineterm="",
            )
            report.append(f"CHANGED  {rel}")
            report.extend(f"    {ln}" for ln in list(diff)[:DIFF_PREVIEW_LINES])
    return report


def read_stamp(path: Path) -> object:
    try:
        return json.loads(path.read_text()) if path.is_file() else None
    except (OSError, json.JSONDecodeError) as err:
        print(f"generate_frb: ignoring unreadable stamp ({err}).", file=sys.stderr)
        return None


def command_generate(only_if_stale: bool) -> int:
    stamp = REPO_ROOT / STAMP_REL
    if only_if_stale and read_stamp(stamp) == stamp_payload():
        enforce_no_codegen_errors(current_outputs())
        print("generate_frb: bindings up to date (stamp matches).")
        return 0
    touched = write_outputs(build_outputs())
    stamp.parent.mkdir(parents=True, exist_ok=True)
    stamp.write_text(json.dumps(stamp_payload(), indent=2) + "\n")
    print(f"generate_frb: OK ({len(touched)} file(s) updated).")
    print("".join(f"  {rel}\n" for rel in touched), end="")
    return 0


def command_check() -> int:
    actual = current_outputs()
    enforce_no_codegen_errors(actual)
    report = report_drift(build_outputs(), actual)
    if not report:
        print("generate_frb --check: OK (bindings match a fresh codegen run).")
        return 0
    msg = "generate_frb --check: FAILED: bindings are stale or hand-edited; run `just gen`."
    print("\n".join([*report, msg]), file=sys.stderr)
    return 1


class SplitterTests(unittest.TestCase):
    """Invariants of the deterministic Rust and Dart splitters."""

    def test_rust_split_budget_items_and_safety(self) -> None:
        item = "fn wire__f{0}_impl() {{\n    let s = \"{{\";\n    let c = '}}';\n}}\n"
        wires = "".join(f"/// doc {i}\n" + item.format(i) for i in range(9))
        src = (
            f"// gen\n{RUST_ALLOW_OPEN}\n    unused,\n)]\n// Section: wire_funcs\n{wires}"
            "// Section: dart2rust\nimpl SseDecode\n    for X\n{\n    fn f() {}\n}\n"
            '// Section: rust2dart\n#[cfg(not(target_family = "wasm"))]\nmod io {}\n'
        )
        files = split_rust(src, budget=12)
        chunks = {k: v for k, v in files.items() if k != RUST_MAIN}
        self.assertGreater(sum("_wire" in k for k in chunks), 1)
        for name, text in chunks.items():
            self.assertTrue(text.startswith(RUST_PRELUDE) and line_count(text) <= 14)
            self.assertNotRegex(text, r"(?m)^fn ")
            self.assertIn(f'#[path = "{name}"]', files[RUST_MAIN])
        joined = "".join(chunks.values())
        self.assertEqual(joined.count("/// doc"), joined.count("pub(crate) fn wire__"))
        self.assertEqual(joined.count("/// doc"), 9)
        self.assertIn("#[cfg(not", files[f"{RUST_PREFIX}_encode.rs"])
        self.assertTrue(all(f"    {x}," in files[RUST_MAIN] for x in RUST_EXTRA_ALLOWS))
        wire = "fn f() {\n    let m = unsafe {\n        Dart2RustMessageSse::from_wire(p)\n"
        once = inject_safety_comments(wire)
        self.assertIn(f"    {RUST_SAFETY} ptr_", once)
        self.assertEqual(inject_safety_comments(once), once)
        for bad in (
            lambda: inject_safety_comments("fn f() {\n unsafe { abort() }\n}\n"),
            lambda: pack_units([["x"] * 3], 2, "big"),
        ):
            with self.assertRaises(GenerationError):
                bad()

    def test_dart_class_chain_split(self) -> None:
        members = [
            "  RustLibApiImpl({required super.handler});",
            "  @protected\n  int dco_decode_i32(dynamic raw) => 0;",
            "  @protected\n  LongReturnType\n  dco_decode_wrapped(dynamic raw) => 0;",
        ]
        for i in range(6):
            sep = "\n  " if i % 2 else " "
            members += [
                f"  @override\n  LongReturnType\n  crateApiF{i}() => '{{'.length;",
                f"  TaskConstMeta{sep}get kCrateApiF{i}ConstMeta => const X();",
            ]
        head = "class RustLibApiImpl extends RustLibApiImplPlatform implements RustLibApi {"
        body = "\n\n".join(members)
        text = f"// ignore_for_file: x\n\nimport 'a.dart';\n\n{head}\n{body}\n}}\n"
        files = split_dart_class(DART_MAIN, text, "RustLibApiImpl", budget=10)
        library = files.pop(DART_MAIN)
        self.assertIn("part 'frb_generated_dco.dart';", library)
        self.assertRegex(library, r"class RustLibApiImpl extends RustLibApiImplWire\d")
        chain = re.findall(
            r"abstract class (\w+) extends (\w+)", "".join(files.values())
        )
        self.assertEqual(chain[0], ("RustLibApiImplDco", "RustLibApiImplPlatform"))
        self.assertTrue(all(c == p for (c, _), (_, p) in zip(chain, chain[1:])))
        for part in files.values():
            self.assertIn(f"part of '{DART_MAIN}';", part)
            self.assertLessEqual(line_count(part), 22)
            for i in range(6):
                self.assertEqual(
                    f"crateApiF{i}()" in part, f"kCrateApiF{i}ConstMeta" in part
                )

    def test_external_enum_compat_exports_and_line_limits(self) -> None:
        enum = "enum HardwareLogSource {\n  /// None.\n  none,\n  hlg10,\n  ;\n}\n"
        enum_no_semi = "enum HardwareLogSource {\n  /// None.\n  none,\n  hlg10,\n}\n"
        files = {
            "api/video.dart": f"import 'x.dart';\n\nint f(HardwareLogSource s) => 0;\n\n{enum}",
            DART_MAIN: "import 'x.dart';\n\nHardwareLogSource? s;\n",
        }
        hand = "enum HardwareLogSource {\n  none('none'),\n  hlg10('hlg10');\n}\n"
        target = "../services/hardware_camera_models.dart"
        out = substitute_external_enum(files, "HardwareLogSource", target, hand)
        self.assertNotIn("enum HardwareLogSource", out["api/video.dart"])
        self.assertIn(f"export '../{target}' show", out["api/video.dart"])
        self.assertIn(f"import '{target}' show HardwareLogSource;", out[DART_MAIN])
        out_no_semi = substitute_external_enum(
            {**files, "api/video.dart": f"import 'x.dart';\n\nint f(HardwareLogSource s) => 0;\n\n{enum_no_semi}"},
            "HardwareLogSource",
            target,
            hand,
        )
        self.assertEqual(out_no_semi, out)
        with self.assertRaises(GenerationError):
            substitute_external_enum(
                files, "HardwareLogSource", target, hand.replace("g1", "g")
            )
        barrels = {rel: "import 'b.dart';\n" for rel in DART_COMPAT_EXPORTS}
        barrels |= {t: "" for targets in DART_COMPAT_EXPORTS.values() for t in targets}
        exp = add_compat_exports(barrels)
        self.assertIn("export 'api/viewfinder.dart';", exp["api.dart"])
        self.assertIn(
            "export '../capture/photo_frame.dart';", exp["api/framing_and_limits.dart"]
        )
        ren = fix_dart_enum_variants(
            {"capture/gps.dart": "enum G {\n  off,\n  on_,\n}\n"}
        )
        self.assertIn("  on,\n", ren["capture/gps.dart"])
        enforce_line_limits({"ok.rs": b"x\n" * MAX_GENERATED_LINES})
        with self.assertRaises(GenerationError):
            enforce_line_limits({"big.rs": b"x\n" * (MAX_GENERATED_LINES + 1)})

    def test_normalize_dart_trait_ignore_comments_across_rustc_versions(self) -> None:
        prefix = f"{DART_TRAIT_IGNORE_PREFIX} that is not defined in current crate"
        rustc_197 = (
            f"{prefix}: `assert_fields_are_eq`, `assert_fields_are_eq`, `clone`, `eq`\n"
        )
        rustc_1100 = f"{prefix}: `assert_fields_are_eq`, `clone`, `eq`\n"
        rustc_none = f"{prefix}: `clone`, `eq`\n"
        only_internal = (
            f"{prefix}: `assert_fields_are_eq`, `assert_receiver_is_total_eq`\n"
        )
        self.assertEqual(
            normalize_dart_trait_ignore_comments({"a.dart": rustc_197}),
            normalize_dart_trait_ignore_comments({"a.dart": rustc_1100}),
        )
        self.assertEqual(
            normalize_dart_trait_ignore_comments({"a.dart": rustc_197}),
            normalize_dart_trait_ignore_comments({"a.dart": rustc_none}),
        )
        self.assertEqual(
            normalize_dart_trait_ignore_comments({"a.dart": only_internal})["a.dart"],
            "",
        )

    def test_rust_split_keeps_platform_mod_and_reexport_together(self) -> None:
        text = (
            "#![allow(\n    dead_code,\n)]\n"
            "// Section: wire_funcs\nfn w() {}\n"
            "// Section: dart2rust\nfn d() {}\n"
            "// Section: rust2dart\n"
            "fn e0() {}\n"
            '#[cfg(not(target_family = "wasm"))]\n'
            "mod io {\n    fn inner() {}\n}\n"
            '#[cfg(not(target_family = "wasm"))]\n'
            "pub use io::*;\n"
            '#[cfg(target_family = "wasm")]\n'
            "mod web {\n    fn inner() {}\n}\n"
            '#[cfg(target_family = "wasm")]\n'
            "pub use web::*;\n"
        )
        files = split_rust(text, budget=8)
        for content in files.values():
            self.assertEqual("mod io {" in content, "pub use io::*;" in content)
            self.assertEqual("mod web {" in content, "pub use web::*;" in content)

    def test_enforce_no_codegen_errors(self) -> None:
        video_dart = f"{DART_OUT_REL.as_posix()}/api/video.dart"
        clean = {
            video_dart: b"// generated\nUint8List build10BitMp4ColrBox() => Uint8List(19);\n",
            f"{RUST_SRC_REL.as_posix()}/frb_generated.rs": b"// error during generation\n",
        }
        enforce_no_codegen_errors(clean)
        broken = {
            video_dart: (
                b"// generated\n"
                b"// These functions have error during generation (see debug logs): "
                b"`build_10bit_mp4_colr_box`\n"
            ),
        }
        with self.assertRaises(GenerationError) as ctx:
            enforce_no_codegen_errors(broken)
        self.assertIn(f"{video_dart}:2:", str(ctx.exception))
        mixed_case = {
            video_dart: b"// line 1\n// line 2\n// Function had ERROR During Generation: `foo`\n",
        }
        with self.assertRaises(GenerationError) as mixed_ctx:
            enforce_no_codegen_errors(mixed_case)
        self.assertIn(f"{video_dart}:3:", str(mixed_ctx.exception))

    def test_frb_codegen_resolution_prefers_isolated_and_rejects_mismatch(self) -> None:
        self.assertEqual(parse_pinned_frb_version(REPO_ROOT / "Cargo.toml"), "2.13.0")
        with tempfile.TemporaryDirectory(prefix="filmic_frb_test_") as tmp:
            root = Path(tmp)
            cargo_bin, custom_dir = root / "cargo_bin", root / "override"
            isolated_bin = isolated_frb_codegen_root("2.8.0", root) / "bin"
            for folder in (cargo_bin, isolated_bin, custom_dir):
                folder.mkdir(parents=True)
            wrong = cargo_bin / FRB_CODEGEN_BIN_NAME
            right = isolated_bin / FRB_CODEGEN_BIN_NAME
            custom = custom_dir / FRB_CODEGEN_BIN_NAME
            for exe in (wrong, right, custom):
                exe.write_text("#!/bin/sh\n", encoding="utf-8")
                exe.chmod(0o755)
            versions = {wrong: "2.13.0", right: "2.8.0", custom: "2.8.0"}
            kw = dict(home=root, cargo_bin=cargo_bin, probe_version=versions.get)
            self.assertEqual(
                resolve_frb_codegen("2.8.0", env={}, which=lambda _: str(wrong), **kw),
                right,
            )
            right.unlink()
            with self.assertRaises(GenerationError) as ctx:
                resolve_frb_codegen("2.8.0", env={}, which=lambda _: str(wrong), **kw)
            for needle in ("2.8.0", "2.13.0", "cargo install --root"):
                self.assertIn(needle, str(ctx.exception))
            self.assertEqual(
                resolve_frb_codegen(
                    "2.8.0",
                    env={FRB_CODEGEN_ENV: str(custom)},
                    which=lambda _: None,
                    **kw,
                ),
                custom,
            )
            with self.assertRaises(GenerationError):
                resolve_frb_codegen(
                    "2.8.0",
                    env={FRB_CODEGEN_ENV: str(wrong)},
                    which=lambda _: None,
                    **kw,
                )

    def test_resolve_rustfmt_falls_back_to_path_and_homebrew(self) -> None:
        with tempfile.TemporaryDirectory(prefix="filmic_rustfmt_test_") as tmp:
            root = Path(tmp)
            missing_cargo_bin = root / "missing_cargo_bin"
            brew_bin = root / "homebrew_bin"
            brew_bin.mkdir(parents=True)
            brew_rustfmt = brew_bin / RUSTFMT_BIN_NAME
            brew_rustfmt.write_text("#!/bin/sh\n", encoding="utf-8")
            brew_rustfmt.chmod(0o755)
            self.assertEqual(
                resolve_rustfmt(
                    env={},
                    cargo_bin=missing_cargo_bin,
                    which=lambda _: str(brew_rustfmt),
                    fallback_dirs=(),
                ),
                brew_rustfmt,
            )
            self.assertEqual(
                resolve_rustfmt(
                    env={},
                    cargo_bin=missing_cargo_bin,
                    which=lambda _: None,
                    fallback_dirs=(brew_bin,),
                ),
                brew_rustfmt,
            )
            with self.assertRaises(GenerationError):
                resolve_rustfmt(
                    env={},
                    cargo_bin=missing_cargo_bin,
                    which=lambda _: None,
                    fallback_dirs=(),
                )

    def test_sibling_path_deps_cover_cargo_toml_paths(self) -> None:
        cargo_toml = REPO_ROOT / "Cargo.toml"
        cargo_text = cargo_toml.read_text(encoding="utf-8")
        referenced = set(re.findall(r'path\s*=\s*"\.\./([^/"]+)/', cargo_text))
        discovered = set(discover_sibling_path_deps(cargo_toml))
        self.assertEqual(
            referenced,
            discovered,
            f"sibling path dep drift (cargo={sorted(referenced)}, discovered={sorted(discovered)})",
        )
        with tempfile.TemporaryDirectory(prefix="filmic_frb_deps_") as tmp:
            sample = Path(tmp) / "Cargo.toml"
            sample.write_text(
                '[patch.crates-io]\nalpha = { path = "../peer_repo/crates/alpha" }\n'
                'beta = { path = "../other_repo" }\n',
                encoding="utf-8",
            )
            self.assertEqual(
                discover_sibling_path_deps(sample),
                ("other_repo", "peer_repo"),
            )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--check", action="store_true", help="fail on stale bindings")
    mode.add_argument("--if-stale", action="store_true", help="regenerate if stale")
    mode.add_argument("--self-test", action="store_true", help="run unit tests")
    args = parser.parse_args(argv)
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(SplitterTests)
        result = unittest.TextTestRunner(stream=sys.stderr, verbosity=2).run(suite)
        return 0 if result.wasSuccessful() else 1
    try:
        return command_check() if args.check else command_generate(args.if_stale)
    except GenerationError as err:
        print(f"generate_frb: ERROR: {err}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
