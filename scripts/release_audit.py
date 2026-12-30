#!/usr/bin/env python3
"""Manifest auditing, topological wave ordering, and tarball verification for `scripts/release.py`."""

from __future__ import annotations

from collections import defaultdict
from collections.abc import Iterator, Mapping, Sequence
import contextlib
from dataclasses import dataclass
from datetime import datetime, timezone
from email.utils import parsedate_to_datetime
import io
import json
from pathlib import Path
import re
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile
import tomllib
from typing import Any, Final
import unittest
from unittest import mock
import urllib.error
import urllib.request
import zipfile

sys.dont_write_bytecode = True

SCRIPTS_DIR: Final[Path] = Path(__file__).resolve().parent
REPO_ROOT: Final[Path] = SCRIPTS_DIR.parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import dev_tasks

CARGO_TOML_NAME: Final[str] = "Cargo.toml"
CARGO_LOCK_NAME: Final[str] = "Cargo.lock"
FUZZ_MANIFEST_REL: Final[Path] = Path("fuzz") / CARGO_TOML_NAME
PUBSPEC_REL: Final[Path] = Path("flutter_app") / "pubspec.yaml"
PUBSPEC_LOCK_REL: Final[Path] = Path("flutter_app") / "pubspec.lock"
STRING_CONSTANTS_REL: Final[Path] = Path(
    "flutter_app/lib/src/core/constants/string_constants.dart"
)
FUZZ_LOCK_REL: Final[Path] = Path("fuzz") / CARGO_LOCK_NAME
ALLOWED_CARGO_REGISTRY: Final[str] = "registry+https://github.com/rust-lang/crates.io-index"
ALLOWED_PUB_HOST: Final[str] = "https://pub.dev"
CRATES_IO_KEYWORD_RE: Final[re.Pattern[str]] = re.compile(r"^[A-Za-z][A-Za-z0-9_-]{0,19}$")
PUBSPEC_LOCK_URL_RE: Final[re.Pattern[str]] = re.compile(r'^\s*url:\s*"([^"]+)"\s*$', re.MULTILINE)
WORKFLOW_FRB_FILES: Final[tuple[Path, ...]] = (
    Path(".github/workflows/PullRequestWorkflow.yaml"),
    Path(".github/workflows/MergeToMainWorkflow.yaml"),
    Path(".github/workflows/ReleaseWorkflow.yaml"),
)
AAB_DEBUG_SYMBOLS_PREFIX: Final[str] = "BUNDLE-METADATA/com.android.tools.build.debugsymbols/"
PRIVATE_CRATES: Final[frozenset[str]] = frozenset({"filmic_engine", "filmic-fuzz"})
LICENSE_FILENAMES: Final[tuple[str, ...]] = ("LICENSE-MIT", "LICENSE-APACHE")
README_FILENAME: Final[str] = "README.md"
DEPENDENCY_SECTIONS: Final[tuple[str, ...]] = (
    "dependencies",
    "dev-dependencies",
    "build-dependencies",
)
REQUIRED_METADATA_FIELDS: Final[tuple[str, ...]] = (
    "description",
    "license",
    "repository",
    "readme",
    "keywords",
    "categories",
)
TAXONOMY_FIELDS: Final[tuple[str, ...]] = ("keywords", "categories")
MAX_TAXONOMY_ITEMS: Final[int] = 5
MIB_BYTES: Final[int] = 1024 * 1024
MAX_CRATE_ARCHIVE_BYTES: Final[int] = 10 * MIB_BYTES
DEFAULT_RATE_LIMIT_FALLBACK_S: Final[float] = 65.0
RATE_LIMIT_MARGIN_S: Final[float] = 5.0
HTTP_TIMEOUT_S: Final[int] = 10
HTTP_NOT_FOUND: Final[int] = 404
CRATES_IO_INDEX_BASE: Final[str] = "https://index.crates.io"
HTTP_USER_AGENT: Final[str] = "filmic-release/1.0 (+https://github.com/domenukk/filmic)"
REFTABLE_HEAD_MARKER: Final[str] = "ref: refs/heads/.invalid"
REFTABLE_STAGE_PREFIX: Final[str] = "filmic_reftable_pkg_"
SEMVER_RE: Final[re.Pattern[str]] = re.compile(
    r"^[0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?$"
)
PUBSPEC_VERSION_RE: Final[re.Pattern[str]] = re.compile(
    r"^version:\s*([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?)\+([0-9]+)\s*$",
    re.MULTILINE,
)
APP_RELEASE_VERSION_LABEL_RE: Final[re.Pattern[str]] = re.compile(
    r"^(\s*static\s+const\s+String\s+appReleaseVersionLabel\s*=\s*')([^']+)(';\s*)$",
    re.MULTILINE,
)
ELF_MAGIC: Final[bytes] = b"\x7fELF"
ELF_CLASS_64: Final[int] = 2
ELF_DATA_LSB: Final[int] = 1
ELF_DATA_MSB: Final[int] = 2
ELF64_HEADER_SIZE: Final[int] = 64
ELF64_PHOFF_OFFSET: Final[int] = 32
ELF64_PHENTSIZE_OFFSET: Final[int] = 54
ELF64_PHNUM_OFFSET: Final[int] = 56
ELF64_PHDR_MIN_SIZE: Final[int] = 56
ELF64_PHDR_ALIGN_OFFSET: Final[int] = 48
ELF_PT_LOAD: Final[int] = 1
ANDROID_MIN_ELF_ALIGN_BYTES: Final[int] = 16384
PUBSPEC_FRB_RE: Final[re.Pattern[str]] = re.compile(
    r"^\s*flutter_rust_bridge:\s*['\"]?=?([0-9]+\.[0-9]+\.[0-9]+(?:-[0-9A-Za-z.-]+)?)['\"]?\s*$",
    re.MULTILINE,
)
WORKFLOW_FRB_RE: Final[re.Pattern[str]] = re.compile(
    r'^\s*FRB_CODEGEN_VERSION:\s*"([^"]+)"\s*$',
    re.MULTILINE,
)
RETRY_AFTER_RE: Final[re.Pattern[str]] = re.compile(
    r"Please try again after "
    r"([A-Za-z]{3},\s+\d{1,2}\s+[A-Za-z]{3}\s+\d{4}\s+\d{2}:\d{2}:\d{2}\s+GMT)"
)
STAGE_COPY_TOP_ITEMS: Final[tuple[str, ...]] = (
    CARGO_TOML_NAME,
    CARGO_LOCK_NAME,
    "LICENSE",
    *LICENSE_FILENAMES,
    "README.md",
    ".cargo",
    "crates",
    "core",
)
STAGE_IGNORE_NAMES: Final[frozenset[str]] = frozenset(
    {"target", ".git", "__pycache__", ".DS_Store"}
)


@dataclass(frozen=True)
class CrateNode:
    """Metadata for a single publishable workspace crate."""

    name: str
    version: str
    manifest_dir: Path
    internal_deps: tuple[str, ...]
    internal_dev_deps: tuple[str, ...]


@dataclass(frozen=True)
class PublishGraph:
    """Publishable workspace crates grouped into topological waves."""

    waves: tuple[tuple[CrateNode, ...], ...]
    by_name: Mapping[str, CrateNode]


def parse_version_triple(raw: str) -> tuple[int, int, int]:
    """Parses `MAJOR.MINOR[.PATCH]` into a comparable integer triple."""
    core = raw.strip().split("-", 1)[0].split("+", 1)[0]
    parts = core.split(".")
    if len(parts) < 2 or len(parts) > 3 or not all(p.isdigit() for p in parts):
        raise ValueError(f"invalid version string: {raw!r}")
    return (int(parts[0]), int(parts[1]), int(parts[2]) if len(parts) == 3 else 0)


def sparse_index_relpath(crate_name: str) -> str:
    """Returns the crates.io sparse-index relative path for `crate_name`."""
    low = crate_name.lower()
    if len(low) <= 2:
        return f"{len(low)}/{low}"
    if len(low) == 3:
        return f"3/{low[0]}/{low}"
    return f"{low[:2]}/{low[2:4]}/{low}"


def is_version_published(crate_name: str, version: str) -> bool:
    """Returns True when `crate_name@version` appears in the crates.io sparse index."""
    url = f"{CRATES_IO_INDEX_BASE}/{sparse_index_relpath(crate_name)}"
    req = urllib.request.Request(url, headers={"User-Agent": HTTP_USER_AGENT})
    try:
        with urllib.request.urlopen(req, timeout=HTTP_TIMEOUT_S) as resp:
            for line in resp.read().decode("utf-8").splitlines():
                stripped = line.strip()
                if stripped and json.loads(stripped).get("vers") == version:
                    return True
        return False
    except urllib.error.HTTPError as err:
        if err.code == HTTP_NOT_FOUND:
            return False
        raise


def parse_retry_after_seconds(stderr: str, *, now: datetime | None = None) -> float:
    """Computes sleep seconds for a crates.io HTTP 429 error response."""
    match = RETRY_AFTER_RE.search(stderr)
    if not match:
        return DEFAULT_RATE_LIMIT_FALLBACK_S
    target = parsedate_to_datetime(match.group(1))
    if target.tzinfo is None:
        target = target.replace(tzinfo=timezone.utc)
    ref_now = now if now is not None else datetime.now(timezone.utc)
    return max(RATE_LIMIT_MARGIN_S, (target - ref_now).total_seconds() + RATE_LIMIT_MARGIN_S)


def compute_publish_waves(nodes: Sequence[CrateNode]) -> PublishGraph:
    """Orders publishable crates into deterministic topological waves via Kahn's algorithm."""
    by_name: dict[str, CrateNode] = {node.name: node for node in nodes}
    indegree: dict[str, int] = {}
    dependents: dict[str, list[str]] = defaultdict(list)
    for node in nodes:
        internal = sorted({d for d in node.internal_deps if d in by_name})
        indegree[node.name] = len(internal)
        for dep in internal:
            dependents[dep].append(node.name)

    waves: list[tuple[CrateNode, ...]] = []
    ready = sorted(name for name, deg in indegree.items() if deg == 0)
    visited = 0
    while ready:
        wave = tuple(by_name[name] for name in ready)
        waves.append(wave)
        visited += len(wave)
        next_ready: list[str] = []
        for node in wave:
            for child in dependents.get(node.name, ()):
                indegree[child] -= 1
                if indegree[child] == 0:
                    next_ready.append(child)
        ready = sorted(next_ready)

    if visited != len(nodes):
        stuck = sorted(name for name, deg in indegree.items() if deg > 0)
        raise ValueError(f"cyclic publish dependency graph involving: {stuck}")
    return PublishGraph(waves=tuple(waves), by_name=by_name)


def load_publish_graph(repo_root: Path = REPO_ROOT) -> PublishGraph:
    """Loads publishable workspace crates and topological waves from `cargo metadata`."""
    proc = subprocess.run(
        ["cargo", "metadata", "--no-deps", "--format-version", "1"],
        cwd=repo_root,
        capture_output=True,
        text=True,
        check=True,
    )
    meta = json.loads(proc.stdout)
    member_ids = set(meta.get("workspace_members", ()))
    publishable_raw = [
        pkg
        for pkg in meta.get("packages", ())
        if pkg.get("id") in member_ids
        and (pkg.get("publish") is None or len(pkg.get("publish")) > 0)
    ]
    pub_names = {pkg["name"] for pkg in publishable_raw}
    nodes: list[CrateNode] = []
    for pkg in publishable_raw:
        normal_or_build: set[str] = set()
        dev_only: set[str] = set()
        for dep in pkg.get("dependencies", ()):
            dep_name = dep.get("name", "")
            if dep_name not in pub_names:
                continue
            if dep.get("kind") == "dev":
                dev_only.add(dep_name)
            else:
                normal_or_build.add(dep_name)
        nodes.append(
            CrateNode(
                name=pkg["name"],
                version=pkg["version"],
                manifest_dir=Path(pkg["manifest_path"]).resolve().parent,
                internal_deps=tuple(sorted(normal_or_build)),
                internal_dev_deps=tuple(sorted(dev_only - normal_or_build)),
            )
        )
    return compute_publish_waves(nodes)


def read_workspace_package(repo_root: Path = REPO_ROOT) -> dict[str, Any]:
    """Parses `[workspace.package]` from the repository root `Cargo.toml`."""
    data = tomllib.loads((repo_root / CARGO_TOML_NAME).read_text(encoding="utf-8"))
    return dict(data.get("workspace", {}).get("package", {}))


def _iter_dep_tables(manifest: Mapping[str, Any]) -> Iterator[tuple[str, Mapping[str, Any]]]:
    ws_deps = manifest.get("workspace", {}).get("dependencies")
    if isinstance(ws_deps, Mapping):
        yield ("workspace.dependencies", ws_deps)
    for section in DEPENDENCY_SECTIONS:
        table = manifest.get(section)
        if isinstance(table, Mapping):
            yield (section, table)
    targets = manifest.get("target")
    if isinstance(targets, Mapping):
        for cfg_key, cfg_val in targets.items():
            if not isinstance(cfg_val, Mapping):
                continue
            for section in DEPENDENCY_SECTIONS:
                table = cfg_val.get(section)
                if isinstance(table, Mapping):
                    yield (f"target.{cfg_key}.{section}", table)


def _path_escapes_root(manifest_dir: Path, rel_path: str, repo_root: Path) -> bool:
    try:
        (manifest_dir / rel_path).resolve().relative_to(repo_root.resolve())
        return False
    except ValueError:
        return True


def _resolve_field(pkg: Mapping[str, Any], ws_pkg: Mapping[str, Any], field: str) -> Any:
    val = pkg.get(field)
    if isinstance(val, Mapping) and val.get("workspace") is True:
        return ws_pkg.get(field)
    return val


def _audit_member(
    rel: str,
    repo_root: Path,
    ws_pkg: Mapping[str, Any],
    ws_version: str,
    root_licenses: Mapping[str, bytes],
) -> tuple[str, list[str]]:
    errors: list[str] = []
    m_dir = repo_root / rel
    m_path = m_dir / CARGO_TOML_NAME
    if not m_path.is_file():
        return ("", [f"Missing workspace member manifest `{rel}/Cargo.toml`"])
    doc = tomllib.loads(m_path.read_text(encoding="utf-8"))
    pkg = doc.get("package", {})
    name = str(pkg.get("name", ""))
    is_private = pkg.get("publish") is False or (
        isinstance(pkg.get("publish"), list) and len(pkg["publish"]) == 0
    )
    if name in PRIVATE_CRATES and not is_private:
        errors.append(f"{rel}/Cargo.toml: `{name}` must set `publish = false`")
    resolved_ver = str(_resolve_field(pkg, ws_pkg, "version") or "")
    if resolved_ver != ws_version:
        errors.append(f"{rel}/Cargo.toml: version {resolved_ver!r} != workspace {ws_version!r}")

    for sec_name, table in _iter_dep_tables(doc):
        for dep_key, spec in table.items():
            if isinstance(spec, str):
                if spec.strip() == "*":
                    errors.append(f"{rel}/Cargo.toml [{sec_name}].{dep_key}: wildcard `*`")
                continue
            if not isinstance(spec, Mapping):
                continue
            if "git" in spec:
                errors.append(f"{rel}/Cargo.toml [{sec_name}].{dep_key}: git dependency")
            if "path" in spec and _path_escapes_root(m_dir, str(spec["path"]), repo_root):
                errors.append(
                    f"{rel}/Cargo.toml [{sec_name}].{dep_key}: path escapes repo ({spec['path']!r})"
                )
            if str(spec.get("version", "")).strip() == "*":
                errors.append(f"{rel}/Cargo.toml [{sec_name}].{dep_key}: wildcard `*`")

    if not is_private:
        for field in REQUIRED_METADATA_FIELDS:
            if not _resolve_field(pkg, ws_pkg, field):
                errors.append(f"{rel}/Cargo.toml: missing required `{field}` metadata")
        for tax in TAXONOMY_FIELDS:
            val = _resolve_field(pkg, ws_pkg, tax)
            if isinstance(val, list) and not (1 <= len(val) <= MAX_TAXONOMY_ITEMS):
                errors.append(
                    f"{rel}/Cargo.toml: `{tax}` must have 1..={MAX_TAXONOMY_ITEMS} items (got {len(val)})"
                )
            if tax == "keywords" and isinstance(val, list):
                for kw in val:
                    if not isinstance(kw, str) or not CRATES_IO_KEYWORD_RE.match(kw):
                        errors.append(
                            f"{rel}/Cargo.toml: invalid crates.io keyword {kw!r}"
                        )
        repo_url = _resolve_field(pkg, ws_pkg, "repository")
        homepage = _resolve_field(pkg, ws_pkg, "homepage")
        if homepage and repo_url and str(homepage).rstrip("/") == str(repo_url).rstrip("/"):
            errors.append(f"{rel}/Cargo.toml: redundant `homepage` duplicates `repository`")
        if not (m_dir / README_FILENAME).is_file():
            errors.append(f"{rel}: missing crate-local `{README_FILENAME}`")
        for lic, expected in root_licenses.items():
            mirror = m_dir / lic
            if not mirror.is_file():
                errors.append(f"{rel}: missing `{lic}` (run `just sync-licenses`)")
            elif mirror.read_bytes() != expected:
                errors.append(f"{rel}: `{lic}` drifted from root (run `just sync-licenses`)")
    return (name, errors)


def audit_lockfile_registries(repo_root: Path = REPO_ROOT) -> list[str]:
    """Ensures Cargo and Pub lockfiles reference only canonical public registries."""
    errors: list[str] = []
    for lock_rel in (Path(CARGO_LOCK_NAME), FUZZ_LOCK_REL):
        lock_path = repo_root / lock_rel
        if not lock_path.is_file():
            continue
        doc = tomllib.loads(lock_path.read_text(encoding="utf-8"))
        for pkg in doc.get("package", ()):
            src = pkg.get("source")
            if src is not None and src != ALLOWED_CARGO_REGISTRY:
                errors.append(
                    f"{lock_rel}: package `{pkg.get('name')}` uses non-crates.io source {src!r}"
                )
    pub_lock = repo_root / PUBSPEC_LOCK_REL
    if pub_lock.is_file():
        for match in PUBSPEC_LOCK_URL_RE.finditer(pub_lock.read_text(encoding="utf-8")):
            url = match.group(1)
            if url != ALLOWED_PUB_HOST:
                errors.append(
                    f"{PUBSPEC_LOCK_REL}: hosted package uses non-pub.dev URL {url!r}"
                )
    return errors


def audit_repository(repo_root: Path = REPO_ROOT) -> list[str]:
    """Audits version parity, license mirrors, zero external paths/patches, and crate metadata."""
    errors: list[str] = []
    root_doc = tomllib.loads((repo_root / CARGO_TOML_NAME).read_text(encoding="utf-8"))
    ws = root_doc.get("workspace", {})
    ws_pkg = ws.get("package", {})
    ws_version = str(ws_pkg.get("version", "")).strip()
    if not SEMVER_RE.match(ws_version):
        errors.append(f"Cargo.toml: invalid [workspace.package].version {ws_version!r}")
    if "patch" in root_doc:
        errors.append("Cargo.toml: forbidden [patch] table present in release manifest")

    root_licenses: dict[str, bytes] = {}
    for lic in LICENSE_FILENAMES:
        lic_path = repo_root / lic
        if not lic_path.is_file():
            errors.append(f"Missing root license file `{lic}`")
        else:
            root_licenses[lic] = lic_path.read_bytes()

    member_names: set[str] = set()
    for rel in ws.get("members", ()):
        name, m_errs = _audit_member(rel, repo_root, ws_pkg, ws_version, root_licenses)
        if name:
            member_names.add(name)
        errors.extend(m_errs)

    ws_deps = ws.get("dependencies", {})
    for dep_key, spec in ws_deps.items():
        if not isinstance(spec, Mapping):
            continue
        if "git" in spec:
            errors.append(f"Cargo.toml [workspace.dependencies].{dep_key}: git dependency")
        if "path" in spec:
            if _path_escapes_root(repo_root, str(spec["path"]), repo_root):
                errors.append(
                    f"Cargo.toml [workspace.dependencies].{dep_key}: path escapes repo ({spec['path']!r})"
                )
            if dep_key in member_names and str(spec.get("version", "")) != ws_version:
                errors.append(
                    f"Cargo.toml [workspace.dependencies].{dep_key}: version "
                    f"{spec.get('version')!r} != workspace {ws_version!r}"
                )

    fuzz_path = repo_root / FUZZ_MANIFEST_REL
    if fuzz_path.is_file():
        fuzz_doc = tomllib.loads(fuzz_path.read_text(encoding="utf-8"))
        if "patch" in fuzz_doc:
            errors.append("fuzz/Cargo.toml: forbidden [patch] table present")
        f_pkg = fuzz_doc.get("package", {})
        if str(f_pkg.get("version", "")) != ws_version:
            errors.append(
                f"fuzz/Cargo.toml: version {f_pkg.get('version')!r} != workspace {ws_version!r}"
            )
        if f_pkg.get("publish") is not False:
            errors.append("fuzz/Cargo.toml: must set `publish = false`")

    pubspec_path = repo_root / PUBSPEC_REL
    if pubspec_path.is_file():
        pub_text = pubspec_path.read_text(encoding="utf-8")
        m_ver = PUBSPEC_VERSION_RE.search(pub_text)
        if not m_ver:
            errors.append("flutter_app/pubspec.yaml: missing `version: X.Y.Z+N`")
        elif m_ver.group(1) != ws_version:
            errors.append(
                f"flutter_app/pubspec.yaml: version {m_ver.group(1)!r} != workspace {ws_version!r}"
            )
        frb_ws = ws_deps.get("flutter_rust_bridge")
        frb_ver = (
            str(frb_ws.get("version", "")).lstrip("=")
            if isinstance(frb_ws, Mapping)
            else str(frb_ws or "").lstrip("=")
        )
        m_frb = PUBSPEC_FRB_RE.search(pub_text)
        if frb_ver and m_frb and m_frb.group(1) != frb_ver:
            errors.append(
                f"flutter_app/pubspec.yaml: flutter_rust_bridge {m_frb.group(1)!r} != Cargo.toml {frb_ver!r}"
            )
        for wf_rel in WORKFLOW_FRB_FILES:
            wf_path = repo_root / wf_rel
            if wf_path.is_file():
                m_wf = WORKFLOW_FRB_RE.search(wf_path.read_text(encoding="utf-8"))
                if frb_ver and m_wf and m_wf.group(1) != frb_ver:
                    errors.append(
                        f"{wf_rel}: FRB_CODEGEN_VERSION {m_wf.group(1)!r} != Cargo.toml {frb_ver!r}"
                    )

    strings_path = repo_root / STRING_CONSTANTS_REL
    if strings_path.is_file():
        m_label = APP_RELEASE_VERSION_LABEL_RE.search(strings_path.read_text(encoding="utf-8"))
        if not m_label:
            errors.append(
                f"{STRING_CONSTANTS_REL.as_posix()}: missing `appReleaseVersionLabel`"
            )
        elif m_label.group(2) != ws_version:
            errors.append(
                f"{STRING_CONSTANTS_REL.as_posix()}: appReleaseVersionLabel "
                f"{m_label.group(2)!r} != workspace {ws_version!r}"
            )

    errors.extend(audit_lockfile_registries(repo_root))
    return errors


def is_reftable_repo(repo_root: Path = REPO_ROOT) -> bool:
    """Detects Git 2.45+ reftable layout where libgit2 cannot inspect `.git/HEAD`."""
    head_file = repo_root / ".git" / "HEAD"
    if not head_file.is_file():
        return False
    return head_file.read_text(encoding="utf-8", errors="replace").strip() == REFTABLE_HEAD_MARKER


@contextlib.contextmanager
def packaging_workspace(repo_root: Path = REPO_ROOT) -> Iterator[Path]:
    """Yields a workspace root safe for `cargo package`/`publish` even on Git reftable repos."""
    if not is_reftable_repo(repo_root):
        yield repo_root
        return
    with tempfile.TemporaryDirectory(prefix=REFTABLE_STAGE_PREFIX) as tmp_str:
        stage = Path(tmp_str) / "ws"
        stage.mkdir()
        ignore = shutil.ignore_patterns(*STAGE_IGNORE_NAMES)
        for item in STAGE_COPY_TOP_ITEMS:
            src = repo_root / item
            dst = stage / item
            if src.is_dir():
                shutil.copytree(src, dst, ignore=ignore, symlinks=True)
            elif src.is_file():
                shutil.copy2(src, dst)
        yield stage


def verify_apk_or_aab_16kb_alignment(archive_path: Path | io.BytesIO) -> list[str]:
    """Verifies every `.so` inside an APK/AAB is ELF64 with PT_LOAD `p_align >= 16384`."""
    errors: list[str] = []
    so_count = 0
    with zipfile.ZipFile(archive_path) as zf:
        for info in zf.infolist():
            if info.is_dir() or not info.filename.endswith(".so"):
                continue
            so_count += 1
            member = info.filename
            with zf.open(info) as stream:
                ehdr = stream.read(ELF64_HEADER_SIZE)
                if len(ehdr) < ELF64_HEADER_SIZE or ehdr[:4] != ELF_MAGIC:
                    errors.append(f"{member}: invalid or truncated ELF header")
                    continue
                if ehdr[4] != ELF_CLASS_64:
                    errors.append(f"{member}: expected 64-bit ELF (class 2), got class {ehdr[4]}")
                    continue
                if ehdr[5] == ELF_DATA_LSB:
                    endian = "<"
                elif ehdr[5] == ELF_DATA_MSB:
                    endian = ">"
                else:
                    errors.append(f"{member}: unknown ELF endianness {ehdr[5]}")
                    continue
                (e_phoff,) = struct.unpack_from(f"{endian}Q", ehdr, ELF64_PHOFF_OFFSET)
                (e_phentsize,) = struct.unpack_from(f"{endian}H", ehdr, ELF64_PHENTSIZE_OFFSET)
                (e_phnum,) = struct.unpack_from(f"{endian}H", ehdr, ELF64_PHNUM_OFFSET)
                if e_phnum == 0 or e_phentsize < ELF64_PHDR_MIN_SIZE:
                    errors.append(
                        f"{member}: invalid program header table (phnum={e_phnum}, phentsize={e_phentsize})"
                    )
                    continue
                if e_phoff < ELF64_HEADER_SIZE:
                    errors.append(f"{member}: invalid e_phoff {e_phoff}")
                    continue
                stream.seek(e_phoff)
                phdr_bytes = stream.read(e_phentsize * e_phnum)
                if len(phdr_bytes) < e_phentsize * e_phnum:
                    errors.append(f"{member}: truncated ELF program header table")
                    continue
                load_count = 0
                for idx in range(e_phnum):
                    off = idx * e_phentsize
                    (p_type,) = struct.unpack_from(f"{endian}I", phdr_bytes, off)
                    if p_type != ELF_PT_LOAD:
                        continue
                    load_count += 1
                    (p_align,) = struct.unpack_from(
                        f"{endian}Q", phdr_bytes, off + ELF64_PHDR_ALIGN_OFFSET
                    )
                    if p_align < ANDROID_MIN_ELF_ALIGN_BYTES:
                        errors.append(
                            f"{member}: PT_LOAD[{idx}] p_align={p_align} < {ANDROID_MIN_ELF_ALIGN_BYTES}"
                        )
                if load_count == 0:
                    errors.append(f"{member}: ELF contains no PT_LOAD segments")
    if so_count == 0:
        errors.append("archive contains no `.so` native libraries")
    return errors


def extract_aab_debug_symbols_zip(aab_path: Path, dst_zip: Path) -> bool:
    """Packs every ABI's `.so.sym` from an AAB's debugsymbols metadata into Play Console zip format."""
    if not aab_path.is_file():
        return False
    with zipfile.ZipFile(aab_path) as src_zf:
        symbol_entries = [
            info
            for info in src_zf.infolist()
            if not info.is_dir() and info.filename.startswith(AAB_DEBUG_SYMBOLS_PREFIX)
        ]
        if not symbol_entries:
            return False
        dst_zip.parent.mkdir(parents=True, exist_ok=True)
        with zipfile.ZipFile(dst_zip, "w", compression=zipfile.ZIP_DEFLATED) as dst_zf:
            for info in sorted(symbol_entries, key=lambda i: i.filename):
                rel_name = info.filename.removeprefix(AAB_DEBUG_SYMBOLS_PREFIX)
                if rel_name:
                    dst_zf.writestr(rel_name, src_zf.read(info))
    return True


def verify_crate_tarball(crate_file: Path, expected_name: str, expected_version: str) -> list[str]:
    """Validates size cap, license/README bundling, and zero path/git deps in a `.crate` file."""
    errors: list[str] = []
    size = crate_file.stat().st_size
    if size > MAX_CRATE_ARCHIVE_BYTES:
        errors.append(
            f"{crate_file.name}: size {size:,} B exceeds {MAX_CRATE_ARCHIVE_BYTES:,} B limit"
        )
    prefix = f"{expected_name}-{expected_version}/"
    with tarfile.open(crate_file, "r:gz") as tf:
        names = set(tf.getnames())
        for req in (*LICENSE_FILENAMES, README_FILENAME, CARGO_TOML_NAME):
            if f"{prefix}{req}" not in names:
                errors.append(f"{crate_file.name}: missing `{req}` in archive")
        cargo_member = tf.extractfile(f"{prefix}{CARGO_TOML_NAME}")
        if cargo_member is not None:
            doc = tomllib.loads(cargo_member.read().decode("utf-8"))
            for sec_name, table in _iter_dep_tables(doc):
                for dep_key, spec in table.items():
                    if isinstance(spec, Mapping):
                        if "path" in spec:
                            errors.append(
                                f"{crate_file.name}: generated [{sec_name}].{dep_key} retains `path`"
                            )
                        if "git" in spec:
                            errors.append(
                                f"{crate_file.name}: generated [{sec_name}].{dep_key} retains `git`"
                            )
    return errors


def bump_cargo_versions_text(
    root_text: str,
    old_version: str,
    new_version: str,
    member_names: frozenset[str],
) -> str:
    """Rewrites `[workspace.package].version` and internal `[workspace.dependencies]` versions."""
    out_lines: list[str] = []
    section = ""
    for line in root_text.splitlines(keepends=True):
        stripped = line.strip()
        if stripped.startswith("[") and stripped.endswith("]"):
            section = stripped[1:-1].strip()
        elif section == "workspace.package" and re.match(r"^version\s*=", stripped):
            line = re.sub(
                rf'^(\s*version\s*=\s*")({re.escape(old_version)})(")',
                rf"\g<1>{new_version}\g<3>",
                line,
                count=1,
            )
        elif section == "workspace.dependencies":
            m_dep = re.match(r"^([A-Za-z0-9_-]+)\s*=", stripped)
            if m_dep and m_dep.group(1) in member_names and "path =" in line:
                line = re.sub(
                    rf'(version\s*=\s*")({re.escape(old_version)})(")',
                    rf"\g<1>{new_version}\g<3>",
                    line,
                    count=1,
                )
        out_lines.append(line)
    return "".join(out_lines)


class ReleaseHelperTests(unittest.TestCase):
    """Self-tests covering wave ordering, sparse paths, retry parsing, tarballs, and bumps."""

    def test_topological_waves_and_cycle_detection(self) -> None:
        nodes = [
            CrateNode("raw-develop", "1.0.0", Path("c"), ("dng-io",), ()),
            CrateNode("dng-io", "1.0.0", Path("b"), ("img-meta",), ()),
            CrateNode("img-meta", "1.0.0", Path("a"), (), ()),
            CrateNode("cube-lut", "1.0.0", Path("d"), (), ()),
        ]
        graph = compute_publish_waves(nodes)
        self.assertEqual(
            [[n.name for n in w] for w in graph.waves],
            [["cube-lut", "img-meta"], ["dng-io"], ["raw-develop"]],
        )
        cyclic = [
            CrateNode("a", "1.0.0", Path("a"), ("b",), ()),
            CrateNode("b", "1.0.0", Path("b"), ("a",), ()),
        ]
        with self.assertRaises(ValueError):
            compute_publish_waves(cyclic)

    def test_sparse_index_relpath(self) -> None:
        self.assertEqual(sparse_index_relpath("a"), "1/a")
        self.assertEqual(sparse_index_relpath("ab"), "2/ab")
        self.assertEqual(sparse_index_relpath("exr"), "3/e/exr")
        self.assertEqual(sparse_index_relpath("Img-Meta"), "im/g-/img-meta")

    def test_parse_retry_after_seconds(self) -> None:
        now = datetime(2026, 12, 17, 18, 0, 0, tzinfo=timezone.utc)
        msg = "error: 429 Too Many Requests; Please try again after Thu, 17 Dec 2026 18:01:30 GMT"
        self.assertAlmostEqual(parse_retry_after_seconds(msg, now=now), 95.0)
        self.assertAlmostEqual(
            parse_retry_after_seconds("429 without date", now=now),
            DEFAULT_RATE_LIMIT_FALLBACK_S,
        )

    def test_reftable_detection_and_bump_text(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / ".git").mkdir()
            (root / ".git" / "HEAD").write_text(f"{REFTABLE_HEAD_MARKER}\n", encoding="utf-8")
            self.assertTrue(is_reftable_repo(root))
            (root / ".git" / "HEAD").write_text("ref: refs/heads/main\n", encoding="utf-8")
            self.assertFalse(is_reftable_repo(root))

        src = (
            '[workspace.package]\nversion = "1.0.0"\n'
            "[workspace.dependencies]\n"
            'img-meta = { version = "1.0.0", path = "crates/img-meta" }\n'
            'other = { version = "1.0.0" }\n'
        )
        bumped = bump_cargo_versions_text(src, "1.0.0", "1.1.0", frozenset({"img-meta"}))
        self.assertIn('[workspace.package]\nversion = "1.1.0"', bumped)
        self.assertIn('img-meta = { version = "1.1.0", path = "crates/img-meta" }', bumped)
        self.assertIn('other = { version = "1.0.0" }', bumped)

    def test_verify_crate_tarball_catches_missing_license_and_path_dep(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            crate_path = Path(tmp) / "demo-1.0.0.crate"
            bad_toml = (
                b'[package]\nname = "demo"\nversion = "1.0.0"\n'
                b'[dependencies]\nfoo = { path = "../foo" }\n'
            )
            with tarfile.open(crate_path, "w:gz") as tf:
                for rel, payload in (
                    ("demo-1.0.0/Cargo.toml", bad_toml),
                    ("demo-1.0.0/README.md", b"# demo\n"),
                ):
                    info = tarfile.TarInfo(name=rel)
                    info.size = len(payload)
                    tf.addfile(info, io.BytesIO(payload))
            errs = verify_crate_tarball(crate_path, "demo", "1.0.0")
            self.assertTrue(any("LICENSE-MIT" in e for e in errs))
            self.assertTrue(any("LICENSE-APACHE" in e for e in errs))
            self.assertTrue(any("retains `path`" in e for e in errs))

    def test_find_builder_path_leaks_helper(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "repo"
            root.mkdir()
            clean = root / "clean.bin"
            dirty = root / "dirty.bin"
            clean.write_bytes(b"ok ./crates/img-meta/src/lib.rs /cargo/registry")
            dirty.write_bytes(f"panic at {root}/src/lib.rs".encode("utf-8"))
            with mock.patch("pathlib.Path.home", return_value=Path(tmp) / "home"):
                self.assertEqual(dev_tasks.find_builder_path_leaks(clean, env={}, repo_root=root), [])
                self.assertTrue(dev_tasks.find_builder_path_leaks(dirty, env={}, repo_root=root))

    def test_audit_lockfile_registries_rejects_proxy_and_git_sources(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "flutter_app").mkdir()
            (root / CARGO_LOCK_NAME).write_text(
                '[[package]]\nname = "ok"\nversion = "1.0.0"\n'
                f'source = "{ALLOWED_CARGO_REGISTRY}"\n'
                '[[package]]\nname = "bad"\nversion = "0.1.0"\n'
                'source = "git+https://example.invalid/bad.git"\n',
                encoding="utf-8",
            )
            (root / PUBSPEC_LOCK_REL).write_text(
                'packages:\n  a:\n    description:\n      url: "https://pub.dev"\n'
                '  b:\n    description:\n      url: "http://proxy.example.invalid/pub"\n',
                encoding="utf-8",
            )
            errs = audit_lockfile_registries(root)
            self.assertEqual(len(errs), 2)
            self.assertTrue(any("non-crates.io" in e for e in errs))
            self.assertTrue(any("non-pub.dev" in e for e in errs))

    @staticmethod
    def _make_elf64_bytes(
        segments: Sequence[tuple[int, int]], *, elf_class: int = ELF_CLASS_64
    ) -> bytes:
        ehdr = bytearray(ELF64_HEADER_SIZE)
        ehdr[0:4] = ELF_MAGIC
        ehdr[4] = elf_class
        ehdr[5] = ELF_DATA_LSB
        ehdr[6] = 1
        struct.pack_into("<Q", ehdr, ELF64_PHOFF_OFFSET, ELF64_HEADER_SIZE)
        struct.pack_into("<H", ehdr, ELF64_PHENTSIZE_OFFSET, ELF64_PHDR_MIN_SIZE)
        struct.pack_into("<H", ehdr, ELF64_PHNUM_OFFSET, len(segments))
        phdrs = bytearray(ELF64_PHDR_MIN_SIZE * len(segments))
        for idx, (p_type, p_align) in enumerate(segments):
            off = idx * ELF64_PHDR_MIN_SIZE
            struct.pack_into("<I", phdrs, off, p_type)
            struct.pack_into("<Q", phdrs, off + ELF64_PHDR_ALIGN_OFFSET, p_align)
        return bytes(ehdr + phdrs)

    def test_verify_apk_or_aab_16kb_alignment(self) -> None:
        legacy_align = ANDROID_MIN_ELF_ALIGN_BYTES // 4
        pt_note = 4
        elf_class_32 = 1

        good_buf = io.BytesIO()
        with zipfile.ZipFile(good_buf, "w") as zf:
            zf.writestr(
                "lib/arm64-v8a/libok.so",
                self._make_elf64_bytes(
                    [(ELF_PT_LOAD, ANDROID_MIN_ELF_ALIGN_BYTES), (pt_note, 4)]
                ),
            )
        good_buf.seek(0)
        self.assertEqual(verify_apk_or_aab_16kb_alignment(good_buf), [])

        bad_buf = io.BytesIO()
        with zipfile.ZipFile(bad_buf, "w") as zf:
            zf.writestr(
                "base/lib/arm64-v8a/lib4k.so",
                self._make_elf64_bytes([(ELF_PT_LOAD, legacy_align)]),
            )
            zf.writestr(
                "base/lib/armeabi-v7a/lib32.so",
                self._make_elf64_bytes(
                    [(ELF_PT_LOAD, ANDROID_MIN_ELF_ALIGN_BYTES)], elf_class=elf_class_32
                ),
            )
        bad_buf.seek(0)
        errs = verify_apk_or_aab_16kb_alignment(bad_buf)
        self.assertTrue(any("lib4k.so" in e and str(legacy_align) in e for e in errs))
        self.assertTrue(any("lib32.so" in e and "64-bit" in e for e in errs))

    def test_extract_aab_debug_symbols_zip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp_str:
            tmp = Path(tmp_str)
            aab = tmp / "app-release.aab"
            out_zip = tmp / "native-debug-symbols.zip"
            with zipfile.ZipFile(aab, "w") as zf:
                zf.writestr(
                    f"{AAB_DEBUG_SYMBOLS_PREFIX}arm64-v8a/libfilmic_engine.so.sym",
                    b"arm64-sym",
                )
                zf.writestr(
                    f"{AAB_DEBUG_SYMBOLS_PREFIX}x86_64/libfilmic_engine.so.sym",
                    b"x64-sym",
                )
                zf.writestr("base/dex/classes.dex", b"dex")
            self.assertTrue(extract_aab_debug_symbols_zip(aab, out_zip))
            with zipfile.ZipFile(out_zip) as zf:
                self.assertEqual(
                    sorted(zf.namelist()),
                    [
                        "arm64-v8a/libfilmic_engine.so.sym",
                        "x86_64/libfilmic_engine.so.sym",
                    ],
                )
                self.assertEqual(zf.read("x86_64/libfilmic_engine.so.sym"), b"x64-sym")


def run_self_tests() -> int:
    """Executes all release helper self-tests."""
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(ReleaseHelperTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    if result.wasSuccessful():
        print(f"release self-tests: OK ({result.testsRun} passed).")
        return 0
    return 1
