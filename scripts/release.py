#!/usr/bin/env python3
"""Release verification, packaging, crates.io publishing, and tagging CLI for Filmic."""

from __future__ import annotations

import argparse
from collections.abc import Iterator, Sequence
import contextlib
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib
from typing import Final
import zipfile

sys.dont_write_bytecode = True

SCRIPTS_DIR: Final[Path] = Path(__file__).resolve().parent
REPO_ROOT: Final[Path] = SCRIPTS_DIR.parent
if str(SCRIPTS_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DIR))

import dev_tasks
import release_audit as ra

MIN_FREE_PACK_MIB: Final[int] = 64
WARN_FREE_VERIFY_MIB: Final[int] = 1024
DEFAULT_CARGO_JOBS: Final[int] = 4
DEFAULT_INDEX_TIMEOUT_S: Final[float] = 180.0
DEFAULT_INDEX_POLL_S: Final[float] = 5.0
MAX_RATE_LIMIT_RETRIES: Final[int] = 10
UNPACKED_STAGE_PREFIX: Final[str] = "filmic_unpacked_check_"
PUBLISH_TARGET_PREFIX: Final[str] = "filmic_publish_target_"
RUSTC_VERSION_RE: Final[re.Pattern[str]] = re.compile(r"rustc\s+(\d+)\.(\d+)\.(\d+)")
RATE_LIMIT_MARKER: Final[str] = "429 Too Many Requests"
DEFAULT_DIST_DIR: Final[Path] = REPO_ROOT / "dist"
DEFAULT_SYMBOLS_DIR: Final[Path] = REPO_ROOT / "dist-symbols"
DEFAULT_REMOTE: Final[str] = "origin"
GRADLE_JVM_ARGS: Final[str] = "-Dorg.gradle.jvmargs=-Xmx1536m -XX:MaxMetaspaceSize=512m"
KEY_PROPERTIES_REL: Final[Path] = Path("flutter_app/android/key.properties")
REQUIRED_KEYSTORE_KEYS: Final[tuple[str, ...]] = (
    "storeFile",
    "keyAlias",
    "keyPassword",
    "storePassword",
)
DEBUG_SIGNING_ENV_VAR: Final[str] = "ORG_GRADLE_PROJECT_allowDebugSigningForRelease"
DEBUG_CERT_SUBJECT_MARKER: Final[str] = "CN=Android Debug"
FORBIDDEN_ANDROID_PERMISSIONS: Final[frozenset[str]] = frozenset(
    {
        "android.permission.INTERNET",
        "android.permission.READ_MEDIA_IMAGES",
        "android.permission.READ_MEDIA_VIDEO",
        "android.permission.READ_MEDIA_AUDIO",
        "android.permission.READ_EXTERNAL_STORAGE",
    }
)
AAPT_PERMISSION_NAME_RE: Final[re.Pattern[str]] = re.compile(
    r"uses-permission:\s+name=['\"]([^'\"]+)['\"]"
)
verify_apk_or_aab_16kb_alignment = ra.verify_apk_or_aab_16kb_alignment
SHELLCHECK_FILES: Final[tuple[str, ...]] = (
    "hooks/pre-commit",
    "scripts/git-hooks/pre-push",
    "scripts/ios_bundle_id.sh",
    "flutter_app/ios/Flutter/embed_rust_framework.sh",
    "flutter_app/macos/Flutter/embed_rust_dylib.sh",
    "flutter_app/tool/app_icons/generate_app_icons.sh",
)


def _bounded_cargo_env(target_dir: Path, jobs: int) -> dict[str, str]:
    env = dict(os.environ)
    env["CARGO_TARGET_DIR"] = str(target_dir)
    env["CARGO_BUILD_JOBS"] = str(jobs)
    env["CARGO_INCREMENTAL"] = "0"
    env["CARGO_PROFILE_DEV_DEBUG"] = "0"
    return env


def _git_is_clean(repo_root: Path = REPO_ROOT) -> bool:
    proc = subprocess.run(
        ["git", "status", "--porcelain"],
        cwd=repo_root,
        capture_output=True,
        text=True,
        check=True,
    )
    return not proc.stdout.strip()


def _check_free_disk(path: Path, *, verifying: bool) -> None:
    """Fails only when disk cannot hold packed tarballs; warns when verifying with tight space."""
    probe = path if path.exists() else path.parent
    free_mib = shutil.disk_usage(probe).free / ra.MIB_BYTES
    if free_mib < MIN_FREE_PACK_MIB:
        raise RuntimeError(
            f"Insufficient free disk space at {probe}: "
            f"{free_mib:.0f} MiB < {MIN_FREE_PACK_MIB} MiB required to pack .crate archives"
        )
    if verifying and free_mib < WARN_FREE_VERIFY_MIB:
        print(
            f"warning: only {free_mib:.0f} MiB free disk at {probe}; if `cargo publish` "
            "verification runs low on space, pass `--no-verify` (after `just release-check`) "
            "or `--clean-per-crate`.",
            file=sys.stderr,
            flush=True,
        )


def _resolve_cargo_target_dir(explicit: str | None) -> Path:
    if explicit:
        return Path(explicit).expanduser().resolve()
    env_dir = os.environ.get("CARGO_TARGET_DIR", "").strip()
    if env_dir:
        return Path(env_dir).expanduser().resolve()
    return REPO_ROOT / "target"


@contextlib.contextmanager
def _publish_target_scope(explicit: str | None, *, ephemeral: bool) -> Iterator[Path]:
    """Reuses the repo/env Cargo target dir to avoid duplicating deps, or isolates per crate."""
    if ephemeral:
        with tempfile.TemporaryDirectory(prefix=PUBLISH_TARGET_PREFIX) as tmp_str:
            yield Path(tmp_str)
        return
    target_dir = _resolve_cargo_target_dir(explicit)
    target_dir.mkdir(parents=True, exist_ok=True)
    yield target_dir


def _cleanup_packaged_crate(target_dir: Path, name: str, version: str) -> None:
    pkg_dir = target_dir / "package"
    crate_archive = pkg_dir / f"{name}-{version}.crate"
    unpacked_dir = pkg_dir / f"{name}-{version}"
    if crate_archive.is_file():
        crate_archive.unlink()
    if unpacked_dir.is_dir():
        shutil.rmtree(unpacked_dir)


def _run_step(
    cmd: Sequence[str], *, cwd: Path = REPO_ROOT, env: dict[str, str] | None = None
) -> None:
    print(f"$ {' '.join(cmd)}", flush=True)
    subprocess.run(list(cmd), cwd=cwd, env=env, check=True)


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(ra.MIB_BYTES), b""):
            digest.update(chunk)
    return digest.hexdigest()


@contextlib.contextmanager
def _portable_dart_plugin_registrant_uri(flutter_app_dir: Path) -> Iterator[None]:
    """Maps `.dart_tool/flutter_build` to a `package:` URI so Flutter AOT never embeds host paths."""
    pkg_cfg_path = flutter_app_dir / ".dart_tool" / "package_config.json"
    if not pkg_cfg_path.is_file():
        yield
        return
    original = pkg_cfg_path.read_bytes()
    data = json.loads(original.decode("utf-8"))
    packages = data.get("packages")
    if not isinstance(packages, list):
        yield
        return
    synth_name = "_filmic_flutter_build"
    if not any(isinstance(p, dict) and p.get("name") == synth_name for p in packages):
        packages.append(
            {
                "name": synth_name,
                "rootUri": "flutter_build",
                "packageUri": ".",
                "languageVersion": "3.5",
            }
        )
        pkg_cfg_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")
        # Clear cached kernel snapshots that may have recorded an unmapped file:// URI.
        build_cache = flutter_app_dir / ".dart_tool" / "flutter_build"
        if build_cache.is_dir():
            for stamp in build_cache.glob("*/kernel_snapshot_program.stamp"):
                stamp.unlink()
            for dill in build_cache.glob("*/app.dill"):
                dill.unlink()
    try:
        yield
    finally:
        pkg_cfg_path.write_bytes(original)


def _has_valid_key_properties(repo_root: Path = REPO_ROOT) -> bool:
    """Returns True when `flutter_app/android/key.properties` defines a complete, existing keystore."""
    props_path = repo_root / KEY_PROPERTIES_REL
    if not props_path.is_file():
        return False
    values: dict[str, str] = {}
    for raw_line in props_path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith(("#", "!")) or "=" not in line:
            continue
        key, val = line.split("=", 1)
        values[key.strip()] = val.strip()
    if any(not values.get(req) for req in REQUIRED_KEYSTORE_KEYS):
        return False
    store_path = Path(values["storeFile"])
    if not store_path.is_absolute():
        store_path = props_path.parent / store_path
    return store_path.is_file()


def _find_android_build_tool(tool_name: str, env: dict[str, str] | None = None) -> str | None:
    """Locates an Android SDK build-tool binary on PATH or under SDK `build-tools/`."""
    found = shutil.which(tool_name)
    if found:
        return found
    source_env = env if env is not None else os.environ
    for env_key in ("ANDROID_HOME", "ANDROID_SDK_ROOT"):
        sdk_root = source_env.get(env_key, "").strip()
        if not sdk_root:
            continue
        bt_root = Path(sdk_root) / "build-tools"
        if not bt_root.is_dir():
            continue
        for version_dir in sorted(bt_root.iterdir(), reverse=True):
            candidate = version_dir / tool_name
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return str(candidate)
    return None


def verify_android_signing(
    archive_path: Path, *, allow_debug: bool, env: dict[str, str] | None = None
) -> list[str]:
    """Verifies APK/AAB signature validity and rejects `CN=Android Debug` unless allowed."""
    errors: list[str] = []
    cmd: list[str] | None = None
    if archive_path.suffix == ".apk":
        apksigner = _find_android_build_tool("apksigner", env)
        if apksigner:
            cmd = [apksigner, "verify", "--print-certs", "--verbose", str(archive_path)]
    if cmd is None:
        jarsigner = shutil.which("jarsigner")
        if jarsigner:
            cmd = [jarsigner, "-verify", "-verbose", "-certs", str(archive_path)]
    if cmd is None:
        print(
            f"warning: neither `apksigner` nor `jarsigner` found; skipping signature check on {archive_path.name}",
            file=sys.stderr,
        )
        return errors
    proc = subprocess.run(cmd, capture_output=True, text=True, check=False)
    combined = f"{proc.stdout}\n{proc.stderr}"
    if proc.returncode != 0:
        errors.append(f"{archive_path.name}: signature verification failed:\n{combined.strip()}")
    elif not allow_debug and DEBUG_CERT_SUBJECT_MARKER in combined:
        errors.append(
            f"{archive_path.name}: signed with debug certificate (`{DEBUG_CERT_SUBJECT_MARKER}`); "
            "configure `key.properties` or pass `--allow-debug-signing`"
        )
    return errors


def verify_android_manifest_permissions(
    archive_path: Path, *, env: dict[str, str] | None = None
) -> list[str]:
    """Rejects forbidden Android permissions inside a built APK or AAB."""
    found: set[str] = set()
    if archive_path.suffix == ".apk":
        aapt2 = _find_android_build_tool("aapt2", env)
        if aapt2 is None:
            print(
                f"warning: `aapt2` not found; skipping permission dump on {archive_path.name}",
                file=sys.stderr,
            )
            return []
        proc = subprocess.run(
            [aapt2, "dump", "permissions", str(archive_path)],
            capture_output=True,
            text=True,
            check=False,
        )
        if proc.returncode != 0:
            return [f"{archive_path.name}: `aapt2 dump permissions` failed: {proc.stderr.strip()}"]
        for match in AAPT_PERMISSION_NAME_RE.finditer(proc.stdout):
            found.add(match.group(1))
    else:
        with zipfile.ZipFile(archive_path) as zf:
            manifest_member = "base/manifest/AndroidManifest.xml"
            if manifest_member not in zf.namelist():
                return [f"{archive_path.name}: missing `{manifest_member}`"]
            blob = zf.read(manifest_member)
            for perm in FORBIDDEN_ANDROID_PERMISSIONS:
                if perm.encode("utf-8") in blob:
                    found.add(perm)
    blocked = sorted(found & FORBIDDEN_ANDROID_PERMISSIONS)
    if blocked:
        return [f"{archive_path.name}: forbidden permission(s) declared: {', '.join(blocked)}"]
    return []


def _archive_android_symbols(
    flutter_dir: Path,
    symbols_out_dir: Path,
    version: str,
    *,
    aab_path: Path | None = None,
) -> list[Path]:
    """Copies native debug symbols, ProGuard/R8 mapping, and Dart symbols outside `dist/`."""
    outputs_dir = flutter_dir / "build" / "app" / "outputs"
    symbols_out_dir.mkdir(parents=True, exist_ok=True)
    archived: list[Path] = []
    native_sym_dst = symbols_out_dir / f"filmic-{version}-android-native-debug-symbols.zip"
    if aab_path is not None and ra.extract_aab_debug_symbols_zip(aab_path, native_sym_dst):
        archived.append(native_sym_dst)
    else:
        apk_sym_src = outputs_dir / "native-debug-symbols" / "release" / "native-debug-symbols.zip"
        if apk_sym_src.is_file():
            shutil.copy2(apk_sym_src, native_sym_dst)
            archived.append(native_sym_dst)
    mapping_src = outputs_dir / "mapping" / "release" / "mapping.txt"
    if mapping_src.is_file():
        mapping_dst = symbols_out_dir / f"filmic-{version}-android-mapping.txt"
        shutil.copy2(mapping_src, mapping_dst)
        archived.append(mapping_dst)
    dart_symbols_src = outputs_dir / "symbols"
    if dart_symbols_src.is_dir():
        dart_symbols_dst = symbols_out_dir / "symbols"
        shutil.copytree(dart_symbols_src, dart_symbols_dst, dirs_exist_ok=True)
        archived.extend(sorted(p for p in dart_symbols_dst.rglob("*") if p.is_file()))
    return archived


def _find_archive_path_leaks(
    archive_path: Path, env: dict[str, str]
) -> dict[str, list[str]]:
    """Scans native libs, DEX, and Flutter assets inside an APK/AAB for builder-path leaks."""
    leaks_by_member: dict[str, list[str]] = {}
    with zipfile.ZipFile(archive_path) as zf, tempfile.TemporaryDirectory() as tmp_str:
        tmp_dir = Path(tmp_str)
        for info in zf.infolist():
            name = info.filename
            if info.is_dir():
                continue
            is_flutter_asset = "/flutter_assets/" in f"/{name}" and not name.endswith("NOTICES")
            if not (name.endswith((".so", ".dex")) or is_flutter_asset):
                continue
            extracted = tmp_dir / "member.bin"
            extracted.write_bytes(zf.read(name))
            leaks = dev_tasks.find_builder_path_leaks(extracted, env=env)
            if leaks:
                leaks_by_member[name] = leaks
    return leaks_by_member


def cmd_version() -> int:
    print(ra.read_workspace_package()["version"])
    return 0


def cmd_check_msrv() -> int:
    msrv_raw = str(ra.read_workspace_package()["rust-version"])
    msrv = ra.parse_version_triple(msrv_raw)
    out = subprocess.check_output(["rustc", "--version"], text=True).strip()
    match = RUSTC_VERSION_RE.search(out)
    if not match:
        print(f"check-msrv: failed to parse `{out}`", file=sys.stderr)
        return 1
    actual = (int(match.group(1)), int(match.group(2)), int(match.group(3)))
    if actual < msrv:
        print(f"check-msrv: `{out}` is older than required MSRV {msrv_raw}", file=sys.stderr)
        return 1
    print(f"check-msrv: OK ({out} >= MSRV {msrv_raw})")
    return 0


def cmd_sync_licenses() -> int:
    graph = ra.load_publish_graph(REPO_ROOT)
    copied = 0
    for wave in graph.waves:
        for node in wave:
            for lic in ra.LICENSE_FILENAMES:
                src = REPO_ROOT / lic
                if not src.is_file():
                    print(f"sync-licenses: missing root `{lic}`", file=sys.stderr)
                    return 1
                dst = node.manifest_dir / lic
                src_bytes = src.read_bytes()
                if not dst.is_file() or dst.read_bytes() != src_bytes:
                    dst.write_bytes(src_bytes)
                    copied += 1
    print(
        f"sync-licenses: OK ({len(graph.by_name)} publishable crates checked, {copied} file(s) updated)."
    )
    return 0


def cmd_check_versions() -> int:
    errors = ra.audit_repository(REPO_ROOT)
    if errors:
        print(f"check-versions: FAILED ({len(errors)} issue(s)):", file=sys.stderr)
        for err in errors:
            print(f"  - {err}", file=sys.stderr)
        return 1
    ver = ra.read_workspace_package()["version"]
    print(f"check-versions: OK (version={ver}, licenses/metadata/FRB pins aligned, 0 leaks).")
    return 0


def cmd_plan(check_crates_io: bool) -> int:
    graph = ra.load_publish_graph(REPO_ROOT)
    print(f"Publish plan: {len(graph.by_name)} crate(s) across {len(graph.waves)} topological wave(s)")
    for idx, wave in enumerate(graph.waves):
        print(f"  Wave {idx}:")
        for node in wave:
            deps = f" (deps: {', '.join(node.internal_deps)})" if node.internal_deps else ""
            status = ""
            if check_crates_io:
                status = " [LIVE]" if ra.is_version_published(node.name, node.version) else " [pending]"
            print(f"    - {node.name} {node.version}{deps}{status}")
    return 0


def cmd_bump(new_version: str, build_number: int | None, no_lock: bool) -> int:
    if not ra.SEMVER_RE.match(new_version):
        print(f"bump: invalid semver {new_version!r}", file=sys.stderr)
        return 1
    root_path = REPO_ROOT / ra.CARGO_TOML_NAME
    root_text = root_path.read_text(encoding="utf-8")
    root_doc = tomllib.loads(root_text)
    old_version = str(root_doc["workspace"]["package"]["version"])
    member_names = frozenset(
        str(tomllib.loads((REPO_ROOT / rel / ra.CARGO_TOML_NAME).read_text(encoding="utf-8"))["package"]["name"])
        for rel in root_doc["workspace"]["members"]
    )
    root_path.write_text(
        ra.bump_cargo_versions_text(root_text, old_version, new_version, member_names),
        encoding="utf-8",
    )

    fuzz_path = REPO_ROOT / ra.FUZZ_MANIFEST_REL
    if fuzz_path.is_file():
        fuzz_text = fuzz_path.read_text(encoding="utf-8")
        fuzz_path.write_text(
            re.sub(
                rf'^(version\s*=\s*")({re.escape(old_version)})(")',
                rf"\g<1>{new_version}\g<3>",
                fuzz_text,
                count=1,
                flags=re.MULTILINE,
            ),
            encoding="utf-8",
        )

    pubspec_path = REPO_ROOT / ra.PUBSPEC_REL
    if pubspec_path.is_file():
        pub_text = pubspec_path.read_text(encoding="utf-8")
        m_pub = ra.PUBSPEC_VERSION_RE.search(pub_text)
        if not m_pub:
            print("bump: missing version line in flutter_app/pubspec.yaml", file=sys.stderr)
            return 1
        next_build = build_number if build_number is not None else (int(m_pub.group(2)) + 1)
        pubspec_path.write_text(
            ra.PUBSPEC_VERSION_RE.sub(f"version: {new_version}+{next_build}", pub_text, count=1),
            encoding="utf-8",
        )
        print(f"bump: flutter_app/pubspec.yaml -> {new_version}+{next_build}")

    strings_path = REPO_ROOT / ra.STRING_CONSTANTS_REL
    if strings_path.is_file():
        strings_text = strings_path.read_text(encoding="utf-8")
        if not ra.APP_RELEASE_VERSION_LABEL_RE.search(strings_text):
            print(
                f"bump: missing `appReleaseVersionLabel` in {ra.STRING_CONSTANTS_REL.as_posix()}",
                file=sys.stderr,
            )
            return 1
        strings_path.write_text(
            ra.APP_RELEASE_VERSION_LABEL_RE.sub(
                rf"\g<1>{new_version}\g<3>", strings_text, count=1
            ),
            encoding="utf-8",
        )
        print(f"bump: {ra.STRING_CONSTANTS_REL.as_posix()} -> {new_version}")

    if not no_lock:
        _run_step(["cargo", "update", "--workspace"])
        if fuzz_path.is_file():
            _run_step(["cargo", "update", "--manifest-path", str(fuzz_path), "--workspace"])

    print(f"bump: updated workspace {old_version} -> {new_version}")
    return cmd_check_versions()


def cmd_publish_dry_run(
    jobs: int, check_unpacked: bool, target_dir_arg: str | None = None
) -> int:
    if cmd_check_msrv() != 0 or cmd_check_versions() != 0:
        return 1
    graph = ra.load_publish_graph(REPO_ROOT)
    lock_before = (REPO_ROOT / ra.CARGO_LOCK_NAME).read_bytes()
    total_bytes = 0
    errors: list[str] = []

    with (
        ra.packaging_workspace(REPO_ROOT) as pkg_root,
        _publish_target_scope(target_dir_arg, ephemeral=False) as target_dir,
        tempfile.TemporaryDirectory(prefix=UNPACKED_STAGE_PREFIX) as unpack_str,
    ):
        _check_free_disk(target_dir, verifying=check_unpacked)
        unpack_root = Path(unpack_str)
        env = _bounded_cargo_env(target_dir, jobs)
        unpacked_dirs: dict[str, Path] = {}

        all_nodes = [node for wave in graph.waves for node in wave]
        pkg_cmd = ["cargo", "package", "--no-verify", "--allow-dirty", "--offline"]
        for node in all_nodes:
            pkg_cmd.extend(["-p", node.name])
        print(
            f"[publish-dry-run] Packaging {len(all_nodes)} crate(s) across "
            f"{len(graph.waves)} wave(s)...",
            flush=True,
        )
        _run_step(pkg_cmd, cwd=pkg_root, env=env)

        for wave_idx, wave in enumerate(graph.waves):
            print(f"[publish-dry-run] Verifying wave {wave_idx}: {[n.name for n in wave]}", flush=True)
            for node in wave:
                crate_file = target_dir / "package" / f"{node.name}-{node.version}.crate"
                if not crate_file.is_file():
                    errors.append(f"Missing packaged archive `{crate_file.name}`")
                    continue
                size = crate_file.stat().st_size
                total_bytes += size
                crate_errs = ra.verify_crate_tarball(crate_file, node.name, node.version)
                errors.extend(crate_errs)
                tag = "OK" if not crate_errs else f"FAIL ({len(crate_errs)})"
                print(f"  - {crate_file.name}: {size / 1024:.1f} KiB [{tag}]", flush=True)
                if check_unpacked and not crate_errs:
                    with tarfile.open(crate_file, "r:gz") as tf:
                        tf.extractall(unpack_root, filter="data")
                    unpacked_dirs[node.name] = unpack_root / f"{node.name}-{node.version}"
                _cleanup_packaged_crate(target_dir, node.name, node.version)

        if errors:
            print("publish-dry-run: FAILED:", file=sys.stderr)
            for err in errors:
                print(f"  - {err}", file=sys.stderr)
            return 1

        if check_unpacked:
            print(
                f"[publish-dry-run] Checking all {len(unpacked_dirs)} unpacked .crate tarballs offline...",
                flush=True,
            )
            members_toml = ",\n".join(f'  "{p.name}"' for _, p in sorted(unpacked_dirs.items()))
            patches_toml = "\n".join(
                f'{name} = {{ path = "{p.name}" }}' for name, p in sorted(unpacked_dirs.items())
            )
            (unpack_root / ra.CARGO_TOML_NAME).write_text(
                f'[workspace]\nresolver = "3"\nmembers = [\n{members_toml}\n]\n\n'
                f"[patch.crates-io]\n{patches_toml}\n",
                encoding="utf-8",
            )
            shutil.copy2(REPO_ROOT / ra.CARGO_LOCK_NAME, unpack_root / ra.CARGO_LOCK_NAME)
            _run_step(
                ["cargo", "check", "--workspace", "--lib", "--offline", "-j", str(jobs)],
                cwd=unpack_root,
                env=env,
            )

    if (REPO_ROOT / ra.CARGO_LOCK_NAME).read_bytes() != lock_before:
        (REPO_ROOT / ra.CARGO_LOCK_NAME).write_bytes(lock_before)
    print(
        f"publish-dry-run: OK ({len(graph.by_name)} crates, "
        f"{total_bytes / ra.MIB_BYTES:.2f} MiB total, unpacked_check={check_unpacked})."
    )
    return 0


def _wait_for_crates_io(names_and_versions: Sequence[tuple[str, str]], timeout_s: float) -> None:
    pending = list(names_and_versions)
    deadline = time.monotonic() + timeout_s
    while pending:
        still_waiting = [
            (n, v) for n, v in pending if not ra.is_version_published(n, v)
        ]
        if not still_waiting:
            return
        if time.monotonic() >= deadline:
            raise TimeoutError(
                f"Timed out waiting for crates.io sparse index visibility: {still_waiting}"
            )
        print(
            f"  waiting {DEFAULT_INDEX_POLL_S:.0f}s for crates.io index: "
            f"{[f'{n}@{v}' for n, v in still_waiting]}",
            flush=True,
        )
        time.sleep(DEFAULT_INDEX_POLL_S)
        pending = still_waiting


def _publish_single_crate(
    node: ra.CrateNode,
    pkg_root: Path,
    env: dict[str, str],
    *,
    jobs: int,
    no_verify: bool,
    allow_dirty: bool,
) -> None:
    cmd = ["cargo", "publish", "-p", node.name, "-j", str(jobs)]
    if no_verify:
        cmd.append("--no-verify")
    if allow_dirty or pkg_root != REPO_ROOT:
        cmd.append("--allow-dirty")
    for attempt in range(1, MAX_RATE_LIMIT_RETRIES + 1):
        print(f"$ {' '.join(cmd)} (attempt {attempt})", flush=True)
        proc = subprocess.run(
            cmd, cwd=pkg_root, env=env, capture_output=True, text=True, check=False
        )
        if proc.returncode == 0:
            return
        combined = f"{proc.stdout}\n{proc.stderr}"
        if RATE_LIMIT_MARKER in combined and attempt < MAX_RATE_LIMIT_RETRIES:
            wait_s = ra.parse_retry_after_seconds(combined)
            print(f"  rate-limited by crates.io; sleeping {wait_s:.0f}s...", flush=True)
            time.sleep(wait_s)
            continue
        if proc.stdout:
            sys.stdout.write(proc.stdout)
        if proc.stderr:
            sys.stderr.write(proc.stderr)
        raise RuntimeError(
            f"cargo publish failed for {node.name}@{node.version} (exit {proc.returncode})"
        )


def cmd_publish(args: argparse.Namespace) -> int:
    if args.dry_run:
        return cmd_publish_dry_run(
            jobs=args.jobs,
            check_unpacked=not args.no_verify,
            target_dir_arg=args.target_dir,
        )
    if cmd_check_msrv() != 0 or cmd_check_versions() != 0:
        return 1
    if not args.allow_dirty and not _git_is_clean(REPO_ROOT):
        print("publish: working tree is dirty (commit changes or pass --allow-dirty)", file=sys.stderr)
        return 1
    graph = ra.load_publish_graph(REPO_ROOT)
    with ra.packaging_workspace(REPO_ROOT) as pkg_root:
        for wave_idx, wave in enumerate(graph.waves):
            if args.wave is not None and wave_idx != args.wave:
                continue
            if args.from_wave is not None and wave_idx < args.from_wave:
                continue
            targets = [n for n in wave if args.crate is None or n.name == args.crate]
            if not targets:
                continue
            pending: list[ra.CrateNode] = []
            for node in targets:
                if ra.is_version_published(node.name, node.version):
                    print(f"[wave {wave_idx}] SKIP {node.name}@{node.version} (already live)")
                else:
                    pending.append(node)
            if not pending:
                continue
            newly_published: list[tuple[str, str]] = []
            for node in pending:
                with _publish_target_scope(
                    args.target_dir, ephemeral=args.clean_per_crate
                ) as target_dir:
                    _check_free_disk(target_dir, verifying=not args.no_verify)
                    env = _bounded_cargo_env(target_dir, args.jobs)
                    print(f"[wave {wave_idx}] Publishing {node.name}@{node.version}...", flush=True)
                    try:
                        _publish_single_crate(
                            node,
                            pkg_root,
                            env,
                            jobs=args.jobs,
                            no_verify=args.no_verify,
                            allow_dirty=args.allow_dirty,
                        )
                    finally:
                        if not args.clean_per_crate:
                            _cleanup_packaged_crate(target_dir, node.name, node.version)
                newly_published.append((node.name, node.version))
            has_later = wave_idx + 1 < len(graph.waves) and args.wave is None and args.crate is None
            if newly_published and has_later:
                _wait_for_crates_io(newly_published, args.index_timeout)
    print("publish: OK (all selected crates published).")
    return 0


def cmd_build_artifacts(args: argparse.Namespace) -> int:
    ver = str(ra.read_workspace_package()["version"])
    out_dir = Path(args.out_dir).resolve()
    symbols_out_dir = (
        Path(args.symbols_dir).resolve()
        if args.symbols_dir
        else (out_dir.parent / DEFAULT_SYMBOLS_DIR.name)
    )
    if symbols_out_dir == out_dir or out_dir in symbols_out_dir.parents:
        print(
            f"build-artifacts: --symbols-dir ({symbols_out_dir}) must sit outside --out-dir ({out_dir})",
            file=sys.stderr,
        )
        return 1
    out_dir.mkdir(parents=True, exist_ok=True)
    staged: list[Path] = []
    if not args.skip_android and not args.allow_debug_signing and not _has_valid_key_properties(REPO_ROOT):
        print(
            f"build-artifacts: missing valid `{KEY_PROPERTIES_REL.as_posix()}` for signed Android release "
            "(pass `--allow-debug-signing` for unsigned/local test builds).",
            file=sys.stderr,
        )
        return 1

    if dev_tasks.cmd_build_rust_cli(args.jobs, locked=True) != 0:
        return 1
    if dev_tasks.cmd_build_rust_release(args.jobs, locked=True) != 0:
        return 1

    cli_src = REPO_ROOT / "target" / "release" / dev_tasks._host_cli_filename()
    lib_src = REPO_ROOT / "target" / "release" / dev_tasks._host_shared_lib_filename()
    for src, dst_name in (
        (cli_src, f"filmic-{ver}-{sys.platform}-{cli_src.name}"),
        (lib_src, f"filmic-{ver}-{sys.platform}-{lib_src.name}"),
    ):
        dst = out_dir / dst_name
        shutil.copy2(src, dst)
        staged.append(dst)

    if not args.skip_web:
        if dev_tasks.cmd_build_rust_web(args.jobs, locked=True) != 0:
            return 1
        _run_step(
            [
                "flutter", "build", "web", "--release", "--no-pub",
                "--no-wasm-dry-run", "--base-href", "/filmic/app/",
            ],
            cwd=REPO_ROOT / "flutter_app",
        )
        site_dir = REPO_ROOT / "_site"
        if site_dir.exists():
            shutil.rmtree(site_dir)
        _run_step([sys.executable, "scripts/assemble_pages.py", "--out", "_site", "--base-path", "/filmic"])
        _run_step(
            [
                "flutter", "build", "web", "--release", "--no-pub",
                "--no-wasm-dry-run", "--base-href", "/",
            ],
            cwd=REPO_ROOT / "flutter_app",
        )
        web_js = REPO_ROOT / "flutter_app" / "build" / "web" / "main.dart.js"
        if web_js.is_file() and dev_tasks._verify_artifact_clean(web_js, dict(os.environ)) != 0:
            return 1
        wasm_dst = out_dir / f"filmic-{ver}-wasm-engine.wasm"
        shutil.copy2(dev_tasks.WASM_PKG_DIR / dev_tasks.WASM_BG_FILENAME, wasm_dst)
        staged.append(wasm_dst)

    if not args.skip_android:
        android_env = dev_tasks.resolve_android_ndk_env()
        android_env["CARGO_BUILD_JOBS"] = str(args.jobs)
        if args.allow_debug_signing:
            android_env[DEBUG_SIGNING_ENV_VAR] = "true"
        else:
            android_env.pop(DEBUG_SIGNING_ENV_VAR, None)
        apk_symbols_dir = "build/app/outputs/symbols/android-arm64"
        aab_symbols_dir = "build/app/outputs/symbols/android-aab"
        flutter_dir = REPO_ROOT / "flutter_app"
        with _portable_dart_plugin_registrant_uri(flutter_dir):
            _run_step(
                [
                    "flutter", "build", "apk", "--release", "--no-pub",
                    "--target-platform", "android-arm64",
                    f"--split-debug-info={apk_symbols_dir}",
                ],
                cwd=flutter_dir,
                env=android_env,
            )
        apk_src = REPO_ROOT / "flutter_app/build/app/outputs/flutter-apk/app-release.apk"
        apk_leaks = _find_archive_path_leaks(apk_src, android_env)
        if apk_leaks:
            print(f"Builder path leak(s) in APK: {apk_leaks}", file=sys.stderr)
            return 1
        apk_errs = [
            *verify_apk_or_aab_16kb_alignment(apk_src),
            *verify_android_signing(apk_src, allow_debug=args.allow_debug_signing, env=android_env),
            *verify_android_manifest_permissions(apk_src, env=android_env),
        ]
        if apk_errs:
            print("APK verification failed:\n  - " + "\n  - ".join(apk_errs), file=sys.stderr)
            return 1
        apk_dst = out_dir / f"filmic-{ver}-android-arm64.apk"
        shutil.copy2(apk_src, apk_dst)
        staged.append(apk_dst)
        aab_built: Path | None = None
        if args.aab:
            with _portable_dart_plugin_registrant_uri(flutter_dir):
                _run_step(
                    [
                        "flutter", "build", "appbundle", "--release", "--no-pub",
                        "--target-platform", "android-arm64,android-x64",
                        f"--split-debug-info={aab_symbols_dir}",
                    ],
                    cwd=flutter_dir,
                    env=android_env,
                )
            aab_src = REPO_ROOT / "flutter_app/build/app/outputs/bundle/release/app-release.aab"
            aab_leaks = _find_archive_path_leaks(aab_src, android_env)
            if aab_leaks:
                print(f"Builder path leak(s) in AAB: {aab_leaks}", file=sys.stderr)
                return 1
            aab_errs = [
                *verify_apk_or_aab_16kb_alignment(aab_src),
                *verify_android_signing(
                    aab_src, allow_debug=args.allow_debug_signing, env=android_env
                ),
                *verify_android_manifest_permissions(aab_src, env=android_env),
            ]
            if aab_errs:
                print("AAB verification failed:\n  - " + "\n  - ".join(aab_errs), file=sys.stderr)
                return 1
            aab_dst = out_dir / f"filmic-{ver}-android.aab"
            shutil.copy2(aab_src, aab_dst)
            staged.append(aab_dst)
            aab_built = aab_src
        archived_symbols = _archive_android_symbols(
            flutter_dir, symbols_out_dir, ver, aab_path=aab_built
        )
        print(
            f"build-artifacts: archived {len(archived_symbols)} debug symbol file(s) to {symbols_out_dir}"
        )

    checksum_lines = [f"{_sha256_file(p)}  {p.name}" for p in staged]
    (out_dir / "SHA256SUMS.txt").write_text("\n".join(checksum_lines) + "\n", encoding="utf-8")
    print(f"build-artifacts: OK ({len(staged)} artifact(s) written to {out_dir}):")
    for line in checksum_lines:
        print(f"  {line}")
    return 0


def cmd_tag(push: bool, allow_dirty: bool, remote: str) -> int:
    if cmd_check_versions() != 0:
        return 1
    if not allow_dirty and not _git_is_clean(REPO_ROOT):
        print("tag: working tree is dirty (commit changes or pass --allow-dirty)", file=sys.stderr)
        return 1
    ver = str(ra.read_workspace_package()["version"])
    tag_name = f"v{ver}"
    head_sha = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=REPO_ROOT, text=True).strip()
    existing = subprocess.run(
        ["git", "rev-parse", "-q", "--verify", f"refs/tags/{tag_name}^{{commit}}"],
        cwd=REPO_ROOT,
        capture_output=True,
        text=True,
        check=False,
    )
    if existing.returncode == 0:
        tag_sha = existing.stdout.strip()
        if tag_sha != head_sha:
            print(
                f"tag: `{tag_name}` already exists at {tag_sha[:12]} != HEAD {head_sha[:12]}",
                file=sys.stderr,
            )
            return 1
        print(f"tag: `{tag_name}` already points to HEAD ({head_sha[:12]}).")
    else:
        _run_step(["git", "tag", "-a", tag_name, "-m", f"Filmic {tag_name}"])
    if push:
        branch = subprocess.check_output(
            ["git", "rev-parse", "--abbrev-ref", "HEAD"], cwd=REPO_ROOT, text=True
        ).strip()
        _run_step(["git", "push", remote, branch, tag_name])
    return 0


def cmd_check(args: argparse.Namespace) -> int:
    if cmd_check_msrv() != 0 or cmd_check_versions() != 0:
        return 1
    for script_cmd in (
        [sys.executable, "scripts/lint_hygiene.py", "--self-test"],
        [sys.executable, "scripts/lint_hygiene.py"],
        [sys.executable, "scripts/check_references.py", "--self-test"],
        [sys.executable, "scripts/check_references.py"],
        [sys.executable, "scripts/dev_tasks.py", "--self-test"],
        [sys.executable, "scripts/dev_tasks.py", "check-web-worker"],
        [sys.executable, "scripts/embed_apple_rust.py", "--self-test"],
        [sys.executable, "scripts/generate_frb.py", "--check"],
        [sys.executable, "scripts/dev_tasks.py", "fmt-check"],
    ):
        _run_step(script_cmd)
    if shutil.which("shellcheck"):
        _run_step(["shellcheck", *SHELLCHECK_FILES])
    if dev_tasks.cmd_rust_clippy(args.jobs) != 0:
        return 1
    _run_step(
        ["cargo", "doc", "--workspace", "--no-deps", "--all-features", "-j", str(args.jobs)],
        env={**os.environ, "RUSTDOCFLAGS": "-D warnings"},
    )
    _run_step(
        [
            "cargo", "clippy", "--manifest-path", str(ra.FUZZ_MANIFEST_REL),
            "--all-targets", "-j", str(args.jobs), "--", "-D", "warnings",
        ]
    )
    _run_step(
        [
            "cargo", "test", "--manifest-path", str(ra.FUZZ_MANIFEST_REL),
            "-j", str(args.jobs), "--", "--test-threads=2",
        ]
    )
    _run_step(
        [
            "cargo", "test", "--workspace", "--all-features",
            "-j", str(args.jobs), "--", "--test-threads=2",
        ]
    )
    if not args.skip_kotlin:
        gradlew = REPO_ROOT / "flutter_app" / "android" / "gradlew"
        if not gradlew.is_file():
            _run_step(
                ["flutter", "build", "apk", "--config-only", "--no-pub"],
                cwd=REPO_ROOT / "flutter_app",
            )
        _run_step(
            [
                str(gradlew), "-p", "android", "--no-daemon",
                f"--max-workers={args.jobs}", GRADLE_JVM_ARGS,
                ":app:testDebugUnitTest", ":app:testReleaseUnitTest",
            ],
            cwd=REPO_ROOT / "flutter_app",
        )
    if not args.skip_flutter:
        if dev_tasks.cmd_build_rust_release(args.jobs, locked=True) != 0:
            return 1
        _run_step(["flutter", "analyze", "--no-pub"], cwd=REPO_ROOT / "flutter_app")
        _run_step([sys.executable, "scripts/dev_tasks.py", "test-flutter"])
    return cmd_publish_dry_run(jobs=args.jobs, check_unpacked=not args.skip_unpacked)


def cmd_release(args: argparse.Namespace) -> int:
    if not args.allow_dirty and not args.dry_run and not _git_is_clean(REPO_ROOT):
        print("release: working tree is dirty (commit changes or pass --allow-dirty)", file=sys.stderr)
        return 1
    if not args.skip_check and cmd_check(args) != 0:
        return 1
    if not args.skip_artifacts and cmd_build_artifacts(args) != 0:
        return 1
    if not args.skip_publish and not (args.dry_run and not args.skip_check):
        already_verified = not args.skip_check and not args.skip_unpacked
        pub_ns = argparse.Namespace(
            dry_run=args.dry_run,
            wave=None,
            from_wave=None,
            crate=None,
            jobs=args.jobs,
            no_verify=args.skip_unpacked or already_verified,
            allow_dirty=args.allow_dirty,
            index_timeout=DEFAULT_INDEX_TIMEOUT_S,
            target_dir=args.target_dir,
            clean_per_crate=args.clean_per_crate,
        )
        if cmd_publish(pub_ns) != 0:
            return 1
    if not args.dry_run and not args.skip_tag:
        if cmd_tag(push=not args.skip_push, allow_dirty=args.allow_dirty, remote=args.remote) != 0:
            return 1
    print(f"release: OK ({'dry-run' if args.dry_run else 'full release'} completed cleanly).")
    return 0


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description="Filmic release automation helper.")
    parser.add_argument("--self-test", action="store_true", help="Run self-tests and exit.")
    sub = parser.add_subparsers(dest="command", required=False)

    sub.add_parser("version", help="Print workspace version.")
    sub.add_parser("check-msrv", help="Verify rustc satisfies workspace MSRV.")
    sub.add_parser("check-versions", help="Audit version parity, licenses, metadata, and pins.")
    sub.add_parser("sync-licenses", help="Mirror root LICENSE-MIT/APACHE into publishable crates.")

    p_plan = sub.add_parser("plan", help="Print topological crates.io publish waves.")
    p_plan.add_argument("--check-crates-io", action="store_true")

    p_bump = sub.add_parser("bump", help="Bump version across Cargo and Flutter manifests.")
    p_bump.add_argument("new_version")
    p_bump.add_argument("--build-number", type=int, default=None)
    p_bump.add_argument("--no-lock", action="store_true")

    p_dry = sub.add_parser("publish-dry-run", help="Package and verify all crates offline.")
    p_dry.add_argument("--jobs", type=int, default=DEFAULT_CARGO_JOBS)
    p_dry.add_argument("--no-check-unpacked", action="store_true")
    p_dry.add_argument("--target-dir", default=None)

    p_pub = sub.add_parser("publish", help="Publish crates to crates.io in wave order.")
    p_pub.add_argument("--dry-run", action="store_true")
    p_pub.add_argument("--wave", type=int, default=None)
    p_pub.add_argument("--from-wave", type=int, default=None)
    p_pub.add_argument("--crate", default=None)
    p_pub.add_argument("--jobs", type=int, default=DEFAULT_CARGO_JOBS)
    p_pub.add_argument("--no-verify", action="store_true")
    p_pub.add_argument("--allow-dirty", action="store_true")
    p_pub.add_argument("--index-timeout", type=float, default=DEFAULT_INDEX_TIMEOUT_S)
    p_pub.add_argument("--target-dir", default=None)
    p_pub.add_argument(
        "--clean-per-crate",
        action="store_true",
        help="Use a fresh temporary CARGO_TARGET_DIR per crate and wipe it right after upload.",
    )

    p_art = sub.add_parser("build-artifacts", help="Build path-remapped release artifacts + SHA256SUMS.")
    p_art.add_argument("--jobs", type=int, default=DEFAULT_CARGO_JOBS)
    p_art.add_argument("--out-dir", default=str(DEFAULT_DIST_DIR))
    p_art.add_argument("--symbols-dir", default=None)
    p_art.add_argument("--skip-web", action="store_true")
    p_art.add_argument("--skip-android", action="store_true")
    p_art.add_argument("--allow-debug-signing", action="store_true")
    p_art.add_argument("--aab", action="store_true")

    p_tag = sub.add_parser("tag", help="Create annotated v<version> git tag (optionally push).")
    p_tag.add_argument("--push", action="store_true")
    p_tag.add_argument("--allow-dirty", action="store_true")
    p_tag.add_argument("--remote", default=DEFAULT_REMOTE)

    p_chk = sub.add_parser("check", help="Run full local pre-release verification gate.")
    p_chk.add_argument("--jobs", type=int, default=DEFAULT_CARGO_JOBS)
    p_chk.add_argument("--skip-flutter", action="store_true")
    p_chk.add_argument("--skip-kotlin", action="store_true")
    p_chk.add_argument("--skip-unpacked", action="store_true")

    p_rel = sub.add_parser("release", help="Full release: check -> artifacts -> publish -> tag/push.")
    p_rel.add_argument("--dry-run", action="store_true")
    p_rel.add_argument("--jobs", type=int, default=DEFAULT_CARGO_JOBS)
    p_rel.add_argument("--out-dir", default=str(DEFAULT_DIST_DIR))
    p_rel.add_argument("--symbols-dir", default=None)
    p_rel.add_argument("--skip-check", action="store_true")
    p_rel.add_argument("--skip-artifacts", action="store_true")
    p_rel.add_argument("--skip-web", action="store_true")
    p_rel.add_argument("--skip-android", action="store_true")
    p_rel.add_argument("--allow-debug-signing", action="store_true")
    p_rel.add_argument("--aab", action="store_true")
    p_rel.add_argument("--skip-flutter", action="store_true")
    p_rel.add_argument("--skip-kotlin", action="store_true")
    p_rel.add_argument("--skip-unpacked", action="store_true")
    p_rel.add_argument("--skip-publish", action="store_true")
    p_rel.add_argument("--skip-tag", action="store_true")
    p_rel.add_argument("--skip-push", action="store_true")
    p_rel.add_argument("--allow-dirty", action="store_true")
    p_rel.add_argument("--remote", default=DEFAULT_REMOTE)
    p_rel.add_argument("--target-dir", default=None)
    p_rel.add_argument("--clean-per-crate", action="store_true")

    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    if args.self_test:
        return ra.run_self_tests()
    dispatch = {
        "version": cmd_version,
        "check-msrv": cmd_check_msrv,
        "check-versions": cmd_check_versions,
        "sync-licenses": cmd_sync_licenses,
        "plan": lambda: cmd_plan(check_crates_io=args.check_crates_io),
        "bump": lambda: cmd_bump(args.new_version, args.build_number, args.no_lock),
        "publish-dry-run": lambda: cmd_publish_dry_run(
            jobs=args.jobs,
            check_unpacked=not args.no_check_unpacked,
            target_dir_arg=args.target_dir,
        ),
        "publish": lambda: cmd_publish(args),
        "build-artifacts": lambda: cmd_build_artifacts(args),
        "tag": lambda: cmd_tag(
            push=args.push, allow_dirty=args.allow_dirty, remote=args.remote
        ),
        "check": lambda: cmd_check(args),
        "release": lambda: cmd_release(args),
    }
    handler = dispatch.get(args.command)
    if handler is None:
        parser.error("a subcommand or --self-test is required")
        return 2
    return handler()


if __name__ == "__main__":
    raise SystemExit(main())
