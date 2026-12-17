#!/usr/bin/env python3
"""Builds and embeds the Rust filmic_engine library into iOS and macOS app bundles."""

from __future__ import annotations

import argparse
import io
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

CRATE_NAME = "filmic_engine"
IOS_FRAMEWORK_NAME = "filmic_engine.framework"
IOS_BUNDLE_ID = "co.dmnk.filmic.engine"
MACOS_DYLIB_NAME = "libfilmic_engine.dylib"
DEFAULT_MIN_IOS = "15.0"
DEFAULT_MIN_MACOS = "12.0"
DEFAULT_CARGO_JOBS = "2"
FRB_GENERATOR_REL_PATH = Path("scripts") / "generate_frb.py"
DEFAULT_BUILD_NAME = "1.0.0"
DEFAULT_BUILD_NUMBER = "1"

INFO_PLIST_TEMPLATE = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleDevelopmentRegion</key>
  <string>en</string>
  <key>CFBundleExecutable</key>
  <string>filmic_engine</string>
  <key>CFBundleIdentifier</key>
  <string>{bundle_id}</string>
  <key>CFBundleInfoDictionaryVersion</key>
  <string>6.0</string>
  <key>CFBundleName</key>
  <string>filmic_engine</string>
  <key>CFBundlePackageType</key>
  <string>FMWK</string>
  <key>CFBundleShortVersionString</key>
  <string>{build_name}</string>
  <key>CFBundleVersion</key>
  <string>{build_number}</string>
  <key>MinimumOSVersion</key>
  <string>{min_os}</string>
</dict>
</plist>
"""


def augmented_env() -> dict[str, str]:
    env = dict(os.environ)
    home = env.get("HOME", str(Path.home()))
    extra_paths = [
        f"{home}/.cargo/bin",
        "/opt/homebrew/bin",
        "/usr/local/bin",
    ]
    current_path = env.get("PATH", "")
    env["PATH"] = ":".join(extra_paths + ([current_path] if current_path else []))
    return env


def parse_requested_archs(default_arch: str) -> list[str]:
    raw_archs = os.environ.get("ARCHS", default_arch)
    tokens = [token.strip().lower() for token in raw_archs.split() if token.strip()]
    return tokens if tokens else [default_arch.lower()]


def resolve_ios_targets() -> list[str]:
    platform_name = os.environ.get("PLATFORM_NAME", "iphonesimulator")
    archs = parse_requested_archs("arm64")
    if platform_name == "iphonesimulator":
        targets: list[str] = []
        for arch in archs:
            target = (
                "aarch64-apple-ios-sim"
                if arch in ("arm64", "aarch64")
                else "x86_64-apple-ios"
            )
            if target not in targets:
                targets.append(target)
        return targets
    return ["aarch64-apple-ios"]


def resolve_macos_targets() -> list[str]:
    archs = parse_requested_archs(platform.machine())
    targets: list[str] = []
    for arch in archs:
        target = (
            "aarch64-apple-darwin"
            if arch in ("arm64", "aarch64")
            else "x86_64-apple-darwin"
        )
        if target not in targets:
            targets.append(target)
    return targets


def resolve_sdkroot(rust_target: str, env: dict[str, str]) -> str | None:
    if "darwin" in rust_target:
        sdk = "macosx"
    elif "ios-sim" in rust_target or rust_target == "x86_64-apple-ios":
        sdk = "iphonesimulator"
    else:
        sdk = "iphoneos"
    try:
        res = subprocess.run(
            ["xcrun", "--sdk", sdk, "--show-sdk-path"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        path = res.stdout.strip()
        return path if path else None
    except (OSError, subprocess.CalledProcessError):
        return None


def deployment_target_env(rust_target: str) -> dict[str, str]:
    """Pins one minimum OS for both `rustc` and `cc`-built C dependencies.

    Without it, Xcode-invoked `cc` crates (e.g. vendored libwebp) compile for the
    SDK version while `rustc` links for its own default (iOS 10.0), so newer
    runtime symbols such as `___chkstk_darwin` fail to resolve at link time.
    """
    if "darwin" in rust_target:
        return {"MACOSX_DEPLOYMENT_TARGET": DEFAULT_MIN_MACOS}
    return {"IPHONEOS_DEPLOYMENT_TARGET": DEFAULT_MIN_IOS}


def is_native_macos_target(rust_target: str) -> bool:
    machine = platform.machine().lower()
    return (
        rust_target == "aarch64-apple-darwin" and machine in ("arm64", "aarch64")
    ) or (rust_target == "x86_64-apple-darwin" and machine == "x86_64")


def is_rust_target_installed(rust_target: str, env: dict[str, str]) -> bool:
    if is_native_macos_target(rust_target):
        return True
    rustup_bin = shutil.which("rustup", path=env.get("PATH"))
    if not rustup_bin:
        return True
    try:
        res = subprocess.run(
            [rustup_bin, "target", "list", "--installed"],
            env=env,
            capture_output=True,
            text=True,
            check=True,
        )
        installed = {line.strip() for line in res.stdout.splitlines() if line.strip()}
        return rust_target in installed
    except (OSError, subprocess.CalledProcessError) as exc:
        print(
            f"Warning: failed to query installed rustup targets ({exc}); proceeding to cargo build",
            file=sys.stderr,
        )
        return True


_CROSS_STRIP_ENV_PREFIXES = (
    "SDKROOT",
    "IPHONEOS_",
    "MACOSX_",
    "CC",
    "CXX",
    "AR",
    "LD",
    "CFLAGS",
    "CXXFLAGS",
    "LDFLAGS",
)
_HOST_STRIP_ENV_PREFIXES = (
    "SDKROOT",
    "IPHONEOS_",
    "MACOSX_",
)
_HOST_EMPTY_STRIP_VARS = frozenset(
    ("CC", "CXX", "AR", "LD", "CFLAGS", "CXXFLAGS", "LDFLAGS")
)
_XCODE_TOOLCHAIN_BIN_SUFFIX = ".xctoolchain/usr/bin"


def without_xcode_toolchain_bins(path_value: str) -> str:
    """Drops Xcode toolchain `usr/bin` entries from a `PATH` value.

    Xcode build phases put `XcodeDefault.xctoolchain/usr/bin` first, so `cc` resolves to the
    raw toolchain clang, which has no default SDK and cannot find `<assert.h>` once `SDKROOT`
    is stripped. Without those entries `cc` falls through to the `/usr/bin` shim that a plain
    host shell uses, which locates the macOS SDK through `xcrun` on its own.
    """
    return os.pathsep.join(
        entry
        for entry in path_value.split(os.pathsep)
        if not entry.rstrip("/").endswith(_XCODE_TOOLCHAIN_BIN_SUFFIX)
    )


def _apply_release_path_remap(
    cargo_env: dict[str, str], workspace_root: Path
) -> None:
    """Appends portable `--remap-path-prefix` flags so Apple release slices omit builder paths."""
    flags: list[str] = []
    existing_encoded = cargo_env.get("CARGO_ENCODED_RUSTFLAGS", "")
    existing_plain = cargo_env.pop("RUSTFLAGS", "")
    if existing_encoded:
        flags.extend(f for f in existing_encoded.split("\x1f") if f)
    elif existing_plain:
        flags.extend(existing_plain.split())
    cargo_home = Path(cargo_env.get("CARGO_HOME") or (Path.home() / ".cargo")).resolve()
    repo_root = workspace_root.resolve()
    seen_sources: set[str] = set()
    for src, dst in ((cargo_home, "/cargo"), (repo_root, "."), (repo_root.parent, "..")):
        src_str = str(src)
        if not src_str or src_str in seen_sources or src_str == dst:
            continue
        seen_sources.add(src_str)
        flag = f"--remap-path-prefix={src_str}={dst}"
        if flag not in flags:
            flags.append(flag)
    cargo_env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(flags)


def prepare_cargo_env(
    env: dict[str, str],
    rust_target: str,
    native_host: bool,
    workspace_root: Path | None = None,
) -> dict[str, str]:
    """Builds the sanitized `cargo` environment for one Apple Rust slice.

    Cross-compilation strips host compiler/linker flags (`CFLAGS`, `LDFLAGS`, `CC`, ...)
    and injects an explicit `SDKROOT` from `xcrun` so host Homebrew headers never leak into
    iOS or foreign-arch slices.

    The native macOS host slice shares `target/release` with plain host `cargo build`, so
    it preserves non-empty caller `CFLAGS`/`CXXFLAGS`/`LDFLAGS`/`CC`/`CXX`/`AR`/`LD` while
    dropping Xcode's empty `CC=` and `SDKROOT=macosx` overrides—preventing `cc::Build`
    (`blake3`, `dart-sys`, `libwebp-sys`) from invalidating `filmic_engine` (~5 min each
    way) whenever host and Xcode builds alternate. Because `SDKROOT` is gone, the slice also
    resolves `cc` like a host shell does (see `without_xcode_toolchain_bins`), so a C
    dependency that does need compiling inside Xcode still finds the SDK headers.
    """
    if native_host:
        cargo_env = {
            k: v
            for k, v in env.items()
            if not k.startswith(_HOST_STRIP_ENV_PREFIXES)
            and not (k in _HOST_EMPTY_STRIP_VARS and not v.strip())
        }
        if "PATH" in cargo_env:
            cargo_env["PATH"] = without_xcode_toolchain_bins(cargo_env["PATH"])
        is_release_archive = (
            env.get("CONFIGURATION", "").strip() == "Release"
            or env.get("FILMIC_RELEASE_PATH_REMAP", "").strip() == "1"
        )
        if is_release_archive and workspace_root is not None:
            _apply_release_path_remap(cargo_env, workspace_root)
    else:
        cargo_env = {
            k: v for k, v in env.items() if not k.startswith(_CROSS_STRIP_ENV_PREFIXES)
        }
        sdkroot = resolve_sdkroot(rust_target, cargo_env)
        if sdkroot:
            cargo_env["SDKROOT"] = sdkroot
        if workspace_root is not None:
            _apply_release_path_remap(cargo_env, workspace_root)
    cargo_env.update(deployment_target_env(rust_target))
    return cargo_env


def build_rust_target(
    workspace_root: Path, rust_target: str, env: dict[str, str]
) -> Path:
    """Builds one Rust slice and returns its dylib path.

    The native macOS host slice always builds without `--target`, reusing the shared
    `target/release` tree that host `cargo build --release`, FFI tests, and FRB tooling
    already populate. A `--target <host-triple>` build would compile an entire duplicate
    release tree (~3.4 GB, several minutes) for a byte-identical architecture slice.
    """
    crate_dir = workspace_root / "core" / "camera" / "rust" / CRATE_NAME
    manifest_path = crate_dir / "Cargo.toml"
    native_host = is_native_macos_target(rust_target)
    host_dylib = workspace_root / "target" / "release" / MACOS_DYLIB_NAME
    target_dylib = (
        host_dylib
        if native_host
        else workspace_root / "target" / rust_target / "release" / MACOS_DYLIB_NAME
    )
    cargo_bin = shutil.which("cargo", path=env.get("PATH"))
    if not cargo_bin and not target_dylib.is_file():
        raise RuntimeError(
            f"cargo executable not found in PATH and prebuilt {target_dylib} does not exist"
        )
    if cargo_bin:
        cargo_env = prepare_cargo_env(
            env, rust_target, native_host, workspace_root=workspace_root
        )
        cargo_jobs = (
            env.get("CARGO_BUILD_JOBS", "").strip()
            or os.environ.get("CARGO_BUILD_JOBS", "").strip()
            or DEFAULT_CARGO_JOBS
        )
        cmd = [
            cargo_bin,
            "build",
            "--lib",
            "-p",
            CRATE_NAME,
            "--manifest-path",
            str(manifest_path),
            "--release",
            "-j",
            cargo_jobs,
        ]
        if not native_host:
            cmd.extend(["--target", rust_target])
        subprocess.run(
            cmd,
            env=cargo_env,
            check=True,
        )
    if target_dylib.is_file():
        return target_dylib
    deps_dylib = (
        workspace_root / "target" / rust_target / "release" / "deps" / MACOS_DYLIB_NAME
    )
    if deps_dylib.is_file():
        return deps_dylib
    if native_host and host_dylib.is_file():
        return host_dylib
    raise FileNotFoundError(
        f"Missing Rust library for target '{rust_target}' at {target_dylib}"
    )


def ensure_frb_bindings_up_to_date(
    workspace_root: Path,
    env: dict[str, str],
) -> None:
    """Runs `scripts/generate_frb.py --if-stale` before compiling Rust slices when present."""
    gen_script = workspace_root / FRB_GENERATOR_REL_PATH
    if not gen_script.is_file():
        return
    subprocess.run(
        [sys.executable, str(gen_script), "--if-stale"],
        cwd=str(workspace_root),
        env=env,
        check=True,
    )


def missing_rust_targets(rust_targets: list[str], env: dict[str, str]) -> list[str]:
    """Returns every requested target that is not installed, preserving request order."""
    return [
        target for target in rust_targets if not is_rust_target_installed(target, env)
    ]


def build_or_lipo_targets(
    workspace_root: Path,
    rust_targets: list[str],
    dest_binary: Path,
    env: dict[str, str],
) -> None:
    missing = missing_rust_targets(rust_targets, env)
    if missing:
        raise RuntimeError(
            f"Rust target(s) {missing} not installed (requested {rust_targets}). "
            f"Run: rustup target add {' '.join(missing)}"
        )
    ensure_frb_bindings_up_to_date(workspace_root, env)
    built_slices = [
        build_rust_target(workspace_root, rust_target, env)
        for rust_target in rust_targets
    ]
    dest_binary.parent.mkdir(parents=True, exist_ok=True)
    if len(built_slices) == 1:
        shutil.copy2(built_slices[0], dest_binary)
    else:
        subprocess.run(
            [
                "lipo",
                "-create",
                *[str(p) for p in built_slices],
                "-output",
                str(dest_binary),
            ],
            env=env,
            check=True,
        )
    dest_binary.chmod(0o755)


def codesign_target(target_path: Path) -> None:
    sign_identity = os.environ.get("EXPANDED_CODE_SIGN_IDENTITY", "-").strip() or "-"
    configuration = os.environ.get("CONFIGURATION", "").strip()
    cmd = [
        "codesign",
        "--force",
        "--sign",
        sign_identity,
    ]
    if sign_identity == "-" or configuration == "Debug":
        cmd.append("--timestamp=none")
    cmd.append(str(target_path))
    subprocess.run(cmd, check=True)


def embed_ios(workspace_root: Path, env: dict[str, str]) -> None:
    rust_targets = resolve_ios_targets()
    target_build_dir = Path(os.environ["TARGET_BUILD_DIR"])
    frameworks_folder = os.environ["FRAMEWORKS_FOLDER_PATH"]
    framework_dir = target_build_dir / frameworks_folder / IOS_FRAMEWORK_NAME
    binary_dest = framework_dir / CRATE_NAME
    build_or_lipo_targets(workspace_root, rust_targets, binary_dest, env)
    subprocess.run(
        [
            "install_name_tool",
            "-id",
            f"@rpath/{IOS_FRAMEWORK_NAME}/{CRATE_NAME}",
            str(binary_dest),
        ],
        check=True,
    )
    min_os = os.environ.get("IPHONEOS_DEPLOYMENT_TARGET", DEFAULT_MIN_IOS)
    build_name = (
        os.environ.get("FLUTTER_BUILD_NAME", DEFAULT_BUILD_NAME).strip()
        or DEFAULT_BUILD_NAME
    )
    build_number = (
        os.environ.get("FLUTTER_BUILD_NUMBER", DEFAULT_BUILD_NUMBER).strip()
        or DEFAULT_BUILD_NUMBER
    )
    info_plist = framework_dir / "Info.plist"
    info_plist.write_text(
        INFO_PLIST_TEMPLATE.format(
            bundle_id=IOS_BUNDLE_ID,
            build_name=build_name,
            build_number=build_number,
            min_os=min_os,
        ),
        encoding="utf-8",
    )
    codesign_target(framework_dir)


def embed_macos(workspace_root: Path, env: dict[str, str]) -> None:
    rust_targets = resolve_macos_targets()
    target_build_dir = Path(os.environ["TARGET_BUILD_DIR"])
    frameworks_folder = os.environ["FRAMEWORKS_FOLDER_PATH"]
    frameworks_dir = target_build_dir / frameworks_folder
    dylib_dest = frameworks_dir / MACOS_DYLIB_NAME
    build_or_lipo_targets(workspace_root, rust_targets, dylib_dest, env)
    subprocess.run(
        [
            "install_name_tool",
            "-id",
            f"@rpath/{MACOS_DYLIB_NAME}",
            str(dylib_dest),
        ],
        check=True,
    )
    codesign_target(dylib_dest)


PBXPROJ_IOS_TARGET_RE = re.compile(
    r"IPHONEOS_DEPLOYMENT_TARGET\s*=\s*([0-9]+\.[0-9]+)\s*;"
)
PBXPROJ_MACOS_TARGET_RE = re.compile(
    r"MACOSX_DEPLOYMENT_TARGET\s*=\s*([0-9]+\.[0-9]+)\s*;"
)


class EmbedAppleRustTests(unittest.TestCase):
    """Deterministic unit tests for iOS deployment target parity and rustup target checks."""

    @staticmethod
    def _write_executable(path: Path, body: str) -> None:
        path.write_text(body, encoding="utf-8")
        path.chmod(0o755)

    def _make_fake_toolchain_env(
        self,
        tmp_dir: Path,
        installed_targets: list[str],
        cargo_sentinel: Path,
        workspace_root: Path,
    ) -> dict[str, str]:
        bin_dir = tmp_dir / "bin"
        bin_dir.mkdir(parents=True, exist_ok=True)
        installed_repr = repr(installed_targets)
        self._write_executable(
            bin_dir / "rustup",
            (
                f"#!{sys.executable}\n"
                f"for item in {installed_repr}:\n"
                "    print(item)\n"
            ),
        )
        self._write_executable(
            bin_dir / "xcrun",
            f"#!{sys.executable}\nprint('/fake/sdks/MacOSX.sdk')\n",
        )
        self._write_executable(
            bin_dir / "cargo",
            (
                f"#!{sys.executable}\n"
                "import os, pathlib, sys\n"
                "args = sys.argv[1:]\n"
                "sdk = os.environ.get('SDKROOT', '-')\n"
                "mdt = os.environ.get('MACOSX_DEPLOYMENT_TARGET', '-')\n"
                f"with open({str(cargo_sentinel)!r}, 'a', encoding='utf-8') as log:\n"
                "    log.write(' '.join(args) + f' |SDKROOT={sdk}|MDT={mdt}' + '\\n')\n"
                "target = args[args.index('--target') + 1] if '--target' in args else ''\n"
                f"ws = pathlib.Path({str(workspace_root)!r})\n"
                f"out = (ws / 'target' / target / 'release' / {MACOS_DYLIB_NAME!r}) if target else (ws / 'target' / 'release' / {MACOS_DYLIB_NAME!r})\n"
                "out.parent.mkdir(parents=True, exist_ok=True)\n"
                "out.write_bytes(b'FAKE_DYLIB')\n"
            ),
        )
        lipo_log = tmp_dir / "lipo_args"
        self._write_executable(
            bin_dir / "lipo",
            (
                f"#!{sys.executable}\n"
                "import pathlib, sys\n"
                "args = sys.argv[1:]\n"
                f"pathlib.Path({str(lipo_log)!r}).write_text('\\n'.join(args))\n"
                "out = pathlib.Path(args[args.index('-output') + 1])\n"
                "out.write_bytes(b'FAKE_UNIVERSAL')\n"
            ),
        )
        return {"PATH": str(bin_dir), "HOME": str(tmp_dir)}

    def test_default_min_ios_matches_xcode_deployment_target(self) -> None:
        self.assertEqual(DEFAULT_MIN_IOS, "15.0")
        repo_root = Path(__file__).resolve().parent.parent
        pbxproj = (
            repo_root / "flutter_app" / "ios" / "Runner.xcodeproj" / "project.pbxproj"
        )
        if pbxproj.is_file():
            explicit_targets = set(
                PBXPROJ_IOS_TARGET_RE.findall(pbxproj.read_text(encoding="utf-8"))
            )
            self.assertEqual(explicit_targets, {DEFAULT_MIN_IOS})

    def test_default_min_macos_matches_xcode_deployment_target(self) -> None:
        repo_root = Path(__file__).resolve().parent.parent
        pbxproj = (
            repo_root / "flutter_app" / "macos" / "Runner.xcodeproj" / "project.pbxproj"
        )
        if pbxproj.is_file():
            explicit_targets = set(
                PBXPROJ_MACOS_TARGET_RE.findall(pbxproj.read_text(encoding="utf-8"))
            )
            self.assertEqual(explicit_targets, {DEFAULT_MIN_MACOS})

    def test_cargo_config_env_pins_same_macos_minimum_for_host_builds(self) -> None:
        repo_root = Path(__file__).resolve().parent.parent
        cargo_config = repo_root / ".cargo" / "config.toml"
        self.assertTrue(cargo_config.is_file())
        text = cargo_config.read_text(encoding="utf-8")
        env_section = re.search(r"^\[env\]\s*$(.*?)(?=^\[|\Z)", text, re.M | re.S)
        self.assertIsNotNone(
            env_section, ".cargo/config.toml must declare an [env] table"
        )
        pinned = re.search(
            r'^\s*MACOSX_DEPLOYMENT_TARGET\s*=\s*"([0-9]+\.[0-9]+)"',
            env_section.group(1) if env_section else "",
            re.M,
        )
        self.assertIsNotNone(pinned)
        self.assertEqual(pinned.group(1) if pinned else None, DEFAULT_MIN_MACOS)

    def test_deployment_target_pinned_for_rustc_and_cc(self) -> None:
        for target in (
            "aarch64-apple-ios",
            "aarch64-apple-ios-sim",
            "x86_64-apple-ios",
        ):
            self.assertEqual(
                deployment_target_env(target),
                {"IPHONEOS_DEPLOYMENT_TARGET": DEFAULT_MIN_IOS},
            )
        for target in ("aarch64-apple-darwin", "x86_64-apple-darwin"):
            self.assertEqual(
                deployment_target_env(target),
                {"MACOSX_DEPLOYMENT_TARGET": DEFAULT_MIN_MACOS},
            )

    def test_single_missing_target_fails_with_actionable_rustup_hint(self) -> None:
        with tempfile.TemporaryDirectory() as raw_tmp:
            tmp = Path(raw_tmp)
            ws = tmp / "ws"
            (ws / "core" / "camera" / "rust" / CRATE_NAME).mkdir(parents=True)
            sentinel = tmp / "cargo_ran"
            env = self._make_fake_toolchain_env(
                tmp, ["x86_64-unknown-linux-gnu"], sentinel, ws
            )
            dest = tmp / "out" / CRATE_NAME
            with self.assertRaises(RuntimeError) as ctx:
                build_or_lipo_targets(ws, ["aarch64-apple-ios"], dest, env)
            self.assertIn("rustup target add aarch64-apple-ios", str(ctx.exception))
            self.assertFalse(sentinel.exists())

    def test_first_target_of_universal_build_checked_unconditionally(self) -> None:
        with tempfile.TemporaryDirectory() as raw_tmp:
            tmp = Path(raw_tmp)
            ws = tmp / "ws"
            (ws / "core" / "camera" / "rust" / CRATE_NAME).mkdir(parents=True)
            sentinel = tmp / "cargo_ran"
            env = self._make_fake_toolchain_env(
                tmp, ["aarch64-apple-ios-sim"], sentinel, ws
            )
            dest = tmp / "out" / CRATE_NAME
            with self.assertRaises(RuntimeError) as ctx:
                build_or_lipo_targets(
                    ws, ["aarch64-apple-ios", "aarch64-apple-ios-sim"], dest, env
                )
            self.assertIn("rustup target add", str(ctx.exception))
            self.assertIn("aarch64-apple-ios", str(ctx.exception))
            self.assertFalse(sentinel.exists())

    def test_universal_preflight_rejects_missing_later_target_before_any_build(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as raw_tmp:
            tmp = Path(raw_tmp)
            ws = tmp / "ws"
            (ws / "core" / "camera" / "rust" / CRATE_NAME).mkdir(parents=True)
            sentinel = tmp / "cargo_ran"
            env = self._make_fake_toolchain_env(
                tmp, ["aarch64-apple-ios-sim"], sentinel, ws
            )
            dest = tmp / "out" / CRATE_NAME
            with self.assertRaises(RuntimeError) as ctx:
                build_or_lipo_targets(
                    ws, ["aarch64-apple-ios-sim", "x86_64-apple-ios"], dest, env
                )
            self.assertIn("rustup target add x86_64-apple-ios", str(ctx.exception))
            self.assertFalse(
                sentinel.exists(),
                "no slice may compile before every requested target is verified",
            )

    def test_universal_macos_reuses_native_host_release_tree(self) -> None:
        with tempfile.TemporaryDirectory() as raw_tmp:
            tmp = Path(raw_tmp)
            ws = tmp / "ws"
            (ws / "core" / "camera" / "rust" / CRATE_NAME).mkdir(parents=True)
            sentinel = tmp / "cargo_ran"
            env = self._make_fake_toolchain_env(
                tmp, ["x86_64-apple-darwin"], sentinel, ws
            )
            dest = tmp / "out" / MACOS_DYLIB_NAME
            with mock.patch.object(platform, "machine", return_value="arm64"):
                build_or_lipo_targets(
                    ws, ["aarch64-apple-darwin", "x86_64-apple-darwin"], dest, env
                )
            invocations = sentinel.read_text(encoding="utf-8").strip().splitlines()
            self.assertEqual(len(invocations), 2)
            self.assertNotIn("--target", invocations[0].split())
            self.assertIn("--target x86_64-apple-darwin", invocations[1])
            # Host slice env must mirror plain host `cargo build` (no SDKROOT, same pinned MDT)
            # so both share fingerprints; the cross slice still pins its SDK explicitly.
            self.assertIn("|SDKROOT=-|", invocations[0])
            self.assertIn(f"|MDT={DEFAULT_MIN_MACOS}", invocations[0])
            self.assertIn("|SDKROOT=/fake/sdks/MacOSX.sdk|", invocations[1])
            self.assertIn(f"|MDT={DEFAULT_MIN_MACOS}", invocations[1])
            self.assertFalse(
                (ws / "target" / "aarch64-apple-darwin").exists(),
                "native host slice must reuse target/release, not a duplicate tree",
            )
            lipo_args = (tmp / "lipo_args").read_text(encoding="utf-8").splitlines()
            self.assertIn(str(ws / "target" / "release" / MACOS_DYLIB_NAME), lipo_args)
            self.assertIn(
                str(
                    ws / "target" / "x86_64-apple-darwin" / "release" / MACOS_DYLIB_NAME
                ),
                lipo_args,
            )
            self.assertEqual(dest.read_bytes(), b"FAKE_UNIVERSAL")

    def test_native_host_preserves_caller_c_flags_and_drops_empty_xcode_cc(
        self,
    ) -> None:
        base_env = {
            "PATH": "/usr/bin:/bin",
            "CFLAGS": " -I/opt/homebrew/opt/llvm/include -I/opt/homebrew/include",
            "LDFLAGS": "-L/opt/homebrew/opt/llvm/lib/c++",
            "CC": "",
            "CXX": "   ",
            "SDKROOT": "macosx",
            "IPHONEOS_DEPLOYMENT_TARGET": "17.0",
            "MACOSX_DEPLOYMENT_TARGET": "15.0",
        }
        host_env = prepare_cargo_env(base_env, "aarch64-apple-darwin", native_host=True)
        self.assertEqual(host_env["CFLAGS"], base_env["CFLAGS"])
        self.assertEqual(host_env["LDFLAGS"], base_env["LDFLAGS"])
        self.assertNotIn("CC", host_env)
        self.assertNotIn("CXX", host_env)
        self.assertNotIn("SDKROOT", host_env)
        self.assertNotIn("IPHONEOS_DEPLOYMENT_TARGET", host_env)
        self.assertEqual(host_env["MACOSX_DEPLOYMENT_TARGET"], DEFAULT_MIN_MACOS)

        with mock.patch(
            __name__ + ".resolve_sdkroot", return_value="/fake/iPhoneOS.sdk"
        ):
            ios_env = prepare_cargo_env(
                base_env, "aarch64-apple-ios", native_host=False
            )
        self.assertNotIn("CFLAGS", ios_env)
        self.assertNotIn("LDFLAGS", ios_env)
        self.assertNotIn("CC", ios_env)
        self.assertEqual(ios_env["SDKROOT"], "/fake/iPhoneOS.sdk")
        self.assertEqual(ios_env["IPHONEOS_DEPLOYMENT_TARGET"], DEFAULT_MIN_IOS)

    def test_native_host_resolves_cc_like_a_host_shell_inside_xcode(self) -> None:
        toolchain_bin = (
            "/Applications/Xcode.app/Contents/Developer/Toolchains/"
            "XcodeDefault.xctoolchain/usr/bin"
        )
        toolchain_libexec = (
            "/Applications/Xcode.app/Contents/Developer/Toolchains/"
            "XcodeDefault.xctoolchain/usr/libexec"
        )
        xcode_path = os.pathsep.join(
            (toolchain_bin, toolchain_libexec, "/opt/homebrew/bin", "/usr/bin", "/bin")
        )
        base_env = {"PATH": xcode_path, "SDKROOT": "macosx"}

        host_env = prepare_cargo_env(base_env, "aarch64-apple-darwin", native_host=True)
        self.assertNotIn("SDKROOT", host_env)
        self.assertEqual(
            host_env["PATH"].split(os.pathsep),
            [toolchain_libexec, "/opt/homebrew/bin", "/usr/bin", "/bin"],
        )

        with mock.patch(
            __name__ + ".resolve_sdkroot", return_value="/fake/iPhoneOS.sdk"
        ):
            ios_env = prepare_cargo_env(
                base_env, "aarch64-apple-ios", native_host=False
            )
        self.assertEqual(ios_env["PATH"], xcode_path)
        self.assertEqual(ios_env["SDKROOT"], "/fake/iPhoneOS.sdk")

    def test_installed_single_target_builds_and_copies_slice(self) -> None:
        with tempfile.TemporaryDirectory() as raw_tmp:
            tmp = Path(raw_tmp)
            ws = tmp / "ws"
            (ws / "core" / "camera" / "rust" / CRATE_NAME).mkdir(parents=True)
            sentinel = tmp / "cargo_ran"
            env = self._make_fake_toolchain_env(
                tmp, ["aarch64-apple-ios"], sentinel, ws
            )
            dest = tmp / "out" / CRATE_NAME
            build_or_lipo_targets(ws, ["aarch64-apple-ios"], dest, env)
            self.assertTrue(sentinel.exists())
            invoked_args = sentinel.read_text(encoding="utf-8").split()
            self.assertIn("--lib", invoked_args)
            self.assertIn("--release", invoked_args)
            self.assertEqual(dest.read_bytes(), b"FAKE_DYLIB")

    def test_build_invokes_generate_frb_if_stale_before_cargo(self) -> None:
        with tempfile.TemporaryDirectory() as raw_tmp:
            tmp = Path(raw_tmp)
            ws = tmp / "ws"
            (ws / "core" / "camera" / "rust" / CRATE_NAME).mkdir(parents=True)
            (ws / "scripts").mkdir(parents=True)
            cargo_sentinel = tmp / "cargo_ran"
            frb_sentinel = tmp / "frb_ran"
            (ws / "scripts" / "generate_frb.py").write_text(
                (
                    "import pathlib, sys\n"
                    f"assert not pathlib.Path({str(cargo_sentinel)!r}).exists(), 'frb must run before cargo'\n"
                    f"pathlib.Path({str(frb_sentinel)!r}).write_text(' '.join(sys.argv[1:]))\n"
                ),
                encoding="utf-8",
            )
            env = self._make_fake_toolchain_env(
                tmp, ["aarch64-apple-ios"], cargo_sentinel, ws
            )
            dest = tmp / "out" / CRATE_NAME
            build_or_lipo_targets(ws, ["aarch64-apple-ios"], dest, env)
            self.assertTrue(frb_sentinel.exists())
            self.assertEqual(
                frb_sentinel.read_text(encoding="utf-8").strip(), "--if-stale"
            )
            self.assertTrue(cargo_sentinel.exists())
            self.assertEqual(dest.read_bytes(), b"FAKE_DYLIB")

    def test_failed_generate_frb_if_stale_aborts_before_cargo(self) -> None:
        with tempfile.TemporaryDirectory() as raw_tmp:
            tmp = Path(raw_tmp)
            ws = tmp / "ws"
            (ws / "core" / "camera" / "rust" / CRATE_NAME).mkdir(parents=True)
            (ws / "scripts").mkdir(parents=True)
            cargo_sentinel = tmp / "cargo_ran"
            (ws / "scripts" / "generate_frb.py").write_text(
                "import sys\nsys.exit(3)\n",
                encoding="utf-8",
            )
            env = self._make_fake_toolchain_env(
                tmp, ["aarch64-apple-ios"], cargo_sentinel, ws
            )
            dest = tmp / "out" / CRATE_NAME
            with self.assertRaises(subprocess.CalledProcessError):
                build_or_lipo_targets(ws, ["aarch64-apple-ios"], dest, env)
            self.assertFalse(cargo_sentinel.exists())

    def test_cross_slice_remaps_builder_paths_while_native_host_keeps_shared_fingerprint(
        self,
    ) -> None:
        with tempfile.TemporaryDirectory() as raw_tmp:
            tmp = Path(raw_tmp).resolve()
            ws = tmp / "filmic"
            cargo_home = tmp / "cargo_home"
            ws.mkdir()
            cargo_home.mkdir()
            base_env = {
                "PATH": "/usr/bin:/bin",
                "CARGO_HOME": str(cargo_home),
                "RUSTFLAGS": "-C debuginfo=0",
            }
            with mock.patch(f"{__name__}.resolve_sdkroot", return_value=None):
                cross_env = prepare_cargo_env(
                    base_env, "aarch64-apple-ios", native_host=False, workspace_root=ws
                )
                host_env = prepare_cargo_env(
                    base_env, "aarch64-apple-darwin", native_host=True, workspace_root=ws
                )
                release_host_env = prepare_cargo_env(
                    {**base_env, "CONFIGURATION": "Release"},
                    "aarch64-apple-darwin",
                    native_host=True,
                    workspace_root=ws,
                )
            self.assertNotIn("RUSTFLAGS", cross_env)
            flags = cross_env["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
            self.assertIn(f"--remap-path-prefix={cargo_home}=/cargo", flags)
            self.assertIn(f"--remap-path-prefix={ws}=.", flags)
            self.assertIn(f"--remap-path-prefix={ws.parent}=..", flags)
            self.assertNotIn("CARGO_ENCODED_RUSTFLAGS", host_env)
            rel_flags = release_host_env["CARGO_ENCODED_RUSTFLAGS"].split("\x1f")
            self.assertIn(f"--remap-path-prefix={cargo_home}=/cargo", rel_flags)
            self.assertIn(f"--remap-path-prefix={ws}=.", rel_flags)
            self.assertIn(f"--remap-path-prefix={ws.parent}=..", rel_flags)


def run_self_tests(verbose: bool = True) -> bool:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(EmbedAppleRustTests)
    buf = sys.stderr if verbose else io.StringIO()
    result = unittest.TextTestRunner(stream=buf, verbosity=2 if verbose else 0).run(
        suite
    )
    if not result.wasSuccessful():
        if not verbose and isinstance(buf, io.StringIO):
            sys.stderr.write(buf.getvalue())
        return False
    if verbose:
        print(f"embed_apple_rust self-tests: OK ({result.testsRun} passed).")
    return True


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Build and embed Rust filmic_engine into iOS/macOS bundles."
    )
    parser.add_argument(
        "platform",
        nargs="?",
        choices=("ios", "macos"),
        default="ios",
        help="Target Apple platform bundle ('ios' or 'macos').",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run deterministic unit tests and exit.",
    )
    parsed = parser.parse_args(argv)
    if parsed.self_test:
        return 0 if run_self_tests(verbose=True) else 1

    project_dir = Path(
        os.environ.get("PROJECT_DIR", Path(__file__).resolve().parent.parent)
    )
    workspace_root = (
        project_dir.parent.parent
        if (project_dir.parent.parent / "Cargo.toml").is_file()
        else Path(__file__).resolve().parent.parent
    )
    env = augmented_env()
    if parsed.platform == "macos":
        embed_macos(workspace_root, env)
    else:
        embed_ios(workspace_root, env)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
