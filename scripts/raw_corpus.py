#!/usr/bin/env python3
"""Out-of-tree real-world RAW corpus manager and visual contact-sheet generator.

Downloads curated public-domain (CC0-1.0, raw.pixls.us) and opt-in portrait
(CC-BY-SA-4.0, discuss.pixls.us Play Raw) samples into the gitignored
`captures/raw_corpus/` directory, verifies SHA-256 checksums, runs `filmic develop`
across film stocks, computes color/clipping/magenta-cast metrics, and builds
contact-sheet JPEGs plus a static interactive HTML inspection report.
"""

from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import unittest
from urllib.error import HTTPError, URLError
from urllib.parse import urlparse
from urllib.request import HTTPRedirectHandler, Request, build_opener

from raw_corpus_report import (
    STOCK_DISPLAY_NAMES,
    build_html_report,
    contain_rgb_image,
    has_imaging_backend,
    make_rgb_image,
    open_jpeg_bytes_upright,
    open_jpeg_file_upright,
    render_contact_sheet,
    resize_nearest_rgb,
    save_rgb_jpeg,
    thumbnail_rgb_bytes,
)

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_MANIFEST = REPO_ROOT / "scripts" / "raw_corpus_manifest.json"
DEFAULT_CORPUS_DIR = REPO_ROOT / "captures" / "raw_corpus"
DEFAULT_REPORT_DIR = REPO_ROOT / "captures" / "raw_corpus_report"
DEFAULT_FILMIC_BIN = REPO_ROOT / "target" / "release" / "filmic"
LOCAL_CAPTURE_DIR = REPO_ROOT / "captures"

RAW_EXTENSIONS = frozenset(
    {".dng", ".arw", ".cr2", ".cr3", ".nef", ".orf", ".rw2", ".raf", ".pef", ".srw"}
)
DEFAULT_STOCKS = (
    "standard",
    "golden-200",
    "nostalgic-sun",
    "street-neg",
    "chrome-64",
    "vivid-400",
    "sunday-morning",
    "tungsten-800t",
    "compact-ccd",
    "classic-bw",
)
VALID_TIERS = frozenset({"cc0", "portrait"})
USER_AGENT = "filmic-raw-corpus/1.0 (+https://github.com/pixlsus; regression-qa)"
FETCH_CHUNK_BYTES = 131_072
MIN_VALID_RAW_BYTES = 65_536
DISCUSS_HOST = "discuss.pixls.us"
DISCUSS_POLITE_DELAY_SEC = 0.9
HTML_SNIFF_LIMIT = 512

# Warning thresholds highlighted in contact sheets and HTML report badges.
WARN_MAGENTA_PCT = 0.25
WARN_RED_ONLY_CLIP_PCT = 1.50
WARN_LOW_LUMA = 10.0
WARN_HIGH_LUMA = 238.0
WARN_MONO_CHROMA_DIFF = 3.5

MONO_STOCKS = frozenset({"classic-bw", "iron-and-silver", "faded-newsprint"})

EXIFTOOL_CANDIDATES = (
    "/opt/homebrew/bin/exiftool",
    "/usr/local/bin/exiftool",
    "exiftool",
)


@dataclass(frozen=True)
class CorpusEntry:
    """Single pinned RAW sample entry in `raw_corpus_manifest.json`."""

    id: str
    tier: str
    filename: str
    make: str
    model: str
    category: str
    scene: str
    license: str
    license_url: str
    author: str
    source_url: str
    url: str
    sha256: str
    original_filename: str = ""
    attribution: str = ""
    crop_anchor: tuple[float, float] = (0.5, 0.42)


@dataclass(frozen=True)
class ImageMetrics:
    """Compact per-render RGB / exposure / highlight-clipping / skin-tone metrics."""

    width: int
    height: int
    mean_r: float
    mean_g: float
    mean_b: float
    mean_luma: float
    shadow_clip_pct: float
    highlight_clip_pct: float
    red_only_clip_pct: float
    magenta_spike_pct: float
    warm_skin_pct: float
    skin_rg_ratio: float
    skin_gb_ratio: float
    mean_chroma_diff: float
    elapsed_ms: int
    warnings: list[str]


class _HttpsOnlyRedirectHandler(HTTPRedirectHandler):
    """Rejects HTTP redirects targeting any non-HTTPS scheme."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):  # type: ignore[override]
        parsed = urlparse(newurl)
        if parsed.scheme.lower() != "https":
            raise ValueError(f"Refusing redirect to non-HTTPS URL: {newurl}")
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def validate_https_url(url: str) -> str:
    """Validates that `url` uses HTTPS and has a non-empty host."""
    parsed = urlparse(url)
    if parsed.scheme.lower() != "https" or not parsed.netloc:
        raise ValueError(f"Only HTTPS URLs with a valid host are allowed: {url!r}")
    return url


def validate_safe_filename(filename: str) -> str:
    """Ensures `filename` is a plain single-segment basename (no traversal)."""
    cleaned = filename.strip()
    if (
        not cleaned
        or cleaned in {".", ".."}
        or "/" in cleaned
        or "\\" in cleaned
        or Path(cleaned).name != cleaned
    ):
        raise ValueError(f"Unsafe manifest filename: {filename!r}")
    return cleaned


def load_manifest(manifest_path: Path) -> list[CorpusEntry]:
    """Loads and validates `raw_corpus_manifest.json`."""
    raw = json.loads(manifest_path.read_text(encoding="utf-8"))
    if raw.get("schema_version") != 1:
        raise ValueError(f"Unsupported manifest schema_version in {manifest_path}")
    entries: list[CorpusEntry] = []
    seen_ids: set[str] = set()
    seen_names: set[str] = set()
    for item in raw.get("entries", []):
        entry_id = str(item["id"]).strip()
        tier = str(item["tier"]).strip().lower()
        if tier not in VALID_TIERS:
            raise ValueError(f"Invalid tier {tier!r} for entry {entry_id!r}")
        if entry_id in seen_ids:
            raise ValueError(f"Duplicate manifest id: {entry_id!r}")
        seen_ids.add(entry_id)
        filename = validate_safe_filename(str(item["filename"]))
        if filename in seen_names:
            raise ValueError(f"Duplicate manifest filename: {filename!r}")
        seen_names.add(filename)
        url = validate_https_url(str(item["url"]))
        sha = str(item.get("sha256", "")).strip().lower()
        if sha and (len(sha) != 64 or any(c not in "0123456789abcdef" for c in sha)):
            raise ValueError(f"Invalid SHA-256 hex digest for {entry_id!r}: {sha!r}")
        anchor_raw = item.get("crop_anchor", [0.5, 0.42])
        anchor = (
            max(0.0, min(1.0, float(anchor_raw[0]))),
            max(0.0, min(1.0, float(anchor_raw[1]))),
        )
        entries.append(
            CorpusEntry(
                id=entry_id,
                tier=tier,
                filename=filename,
                make=str(item["make"]),
                model=str(item["model"]),
                category=str(item["category"]),
                scene=str(item["scene"]),
                license=str(item["license"]),
                license_url=validate_https_url(str(item["license_url"])),
                author=str(item["author"]),
                source_url=validate_https_url(str(item["source_url"])),
                url=url,
                sha256=sha,
                original_filename=str(item.get("original_filename", filename)),
                attribution=str(item.get("attribution", "")),
                crop_anchor=anchor,
            )
        )
    return entries


def sha256_file(path: Path) -> str:
    """Computes streaming lowercase SHA-256 hex digest for `path`."""
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        while chunk := handle.read(FETCH_CHUNK_BYTES):
            digest.update(chunk)
    return digest.hexdigest()


def looks_like_html_error_page(head: bytes) -> bool:
    """Detects HTML error/rate-limit bodies masquerading as RAW files."""
    trimmed = head.lstrip().lower()
    return trimmed.startswith(b"<!doctype html") or trimmed.startswith(b"<html")


def download_entry(
    entry: CorpusEntry,
    dest_dir: Path,
    *,
    timeout: float,
    force: bool,
    verify_only: bool,
) -> tuple[str, str]:
    """Downloads (or verifies) a single entry into `dest_dir`.

    Returns `(status, actual_sha256)`.
    """
    dest = dest_dir / entry.filename
    if dest.exists() and not force:
        actual = sha256_file(dest)
        size_mb = dest.stat().st_size / (1024.0 * 1024.0)
        if entry.sha256:
            if actual == entry.sha256:
                return (f"cached OK ({size_mb:.1f} MB)", actual)
            if verify_only:
                raise ValueError(
                    f"SHA-256 mismatch for {entry.filename}: "
                    f"expected {entry.sha256}, got {actual}"
                )
            print(
                f"  ! re-fetching {entry.filename}: checksum mismatch ({actual[:12]}...)"
            )
        else:
            return (f"cached unpinned ({size_mb:.1f} MB)", actual)

    if verify_only:
        raise FileNotFoundError(f"Missing corpus file: {dest}")

    dest_dir.mkdir(parents=True, exist_ok=True)
    part_path = dest_dir / f".{entry.filename}.part"
    if part_path.exists():
        part_path.unlink()

    req = Request(entry.url, headers={"User-Agent": USER_AGENT, "Accept": "*/*"})
    opener = build_opener(_HttpsOnlyRedirectHandler())
    digest = hashlib.sha256()
    total_bytes = 0
    head_bytes = b""

    try:
        with opener.open(req, timeout=timeout) as resp, part_path.open("wb") as out:
            content_type = str(resp.headers.get("Content-Type", "")).lower()
            while chunk := resp.read(FETCH_CHUNK_BYTES):
                if len(head_bytes) < HTML_SNIFF_LIMIT:
                    head_bytes += chunk[: HTML_SNIFF_LIMIT - len(head_bytes)]
                out.write(chunk)
                digest.update(chunk)
                total_bytes += len(chunk)
        if "text/html" in content_type or looks_like_html_error_page(head_bytes):
            raise ValueError(
                f"Server returned HTML instead of RAW bytes for {entry.id} ({content_type})"
            )
        if total_bytes < MIN_VALID_RAW_BYTES:
            raise ValueError(
                f"Downloaded payload too small ({total_bytes} bytes) for {entry.id}"
            )
        actual = digest.hexdigest()
        if entry.sha256 and actual != entry.sha256:
            raise ValueError(
                f"SHA-256 mismatch for {entry.filename}: "
                f"expected {entry.sha256}, got {actual}"
            )
        os.replace(part_path, dest)
        size_mb = total_bytes / (1024.0 * 1024.0)
        tag = "verified" if entry.sha256 else "downloaded (unpinned)"
        return (f"{tag} ({size_mb:.1f} MB)", actual)
    except Exception:
        if part_path.exists():
            part_path.unlink()
        raise


def write_licenses_file(dest_dir: Path, entries: list[CorpusEntry]) -> Path:
    """Writes `LICENSES.txt` attribution summary inside `dest_dir`."""
    lines = [
        "Filmic Real-World RAW Test Corpus — Attribution & Licensing",
        "===========================================================",
        "",
        "Files in this directory are out-of-tree (gitignored) test assets.",
        "Keep CC0-1.0 and CC-BY-SA-4.0 materials attributed per license terms:",
        "",
    ]
    for entry in entries:
        target = dest_dir / entry.filename
        present = "present" if target.exists() else "not downloaded"
        lines.extend(
            [
                f"- {entry.filename} [{entry.tier}] ({present})",
                f"  Original:    {entry.original_filename}",
                f"  Camera:      {entry.make} {entry.model}",
                f"  Scene:       {entry.scene}",
                f"  License:     {entry.license} ({entry.license_url})",
                f"  Author:      {entry.author}",
                f"  Source URL:  {entry.source_url}",
                f"  Download:    {entry.url}",
                f"  Attribution: {entry.attribution or entry.author}",
                f"  SHA-256:     {entry.sha256 or 'UNPINNED'}",
                "",
            ]
        )
    out_path = dest_dir / "LICENSES.txt"
    out_path.write_text("\n".join(lines), encoding="utf-8")
    return out_path


def update_manifest_pins(manifest_path: Path, pins: dict[str, str]) -> int:
    """Fills empty `sha256` fields inside `manifest_path` using verified digests."""
    if not pins:
        return 0
    raw = json.loads(manifest_path.read_text(encoding="utf-8"))
    updated = 0
    for item in raw.get("entries", []):
        entry_id = item.get("id")
        if entry_id in pins and not str(item.get("sha256", "")).strip():
            item["sha256"] = pins[entry_id]
            updated += 1
    if updated:
        manifest_path.write_text(json.dumps(raw, indent=2) + "\n", encoding="utf-8")
    return updated


def find_exiftool() -> str | None:
    """Locates an installed `exiftool` executable if available."""
    for candidate in EXIFTOOL_CANDIDATES:
        resolved = shutil.which(candidate)
        if resolved:
            return resolved
        if Path(candidate).is_file():
            return candidate
    return None


def _parse_raw_tiff_ifd0_orientation(data: bytes) -> int | None:
    if len(data) < 16:
        return None
    if data[:4] in (b"II*\x00", b"IIRS", b"IIRO", b"IIU\x00"):
        le = "<"
    elif data[:4] == b"MM\x00*":
        le = ">"
    else:
        return None
    ifd0 = struct.unpack_from(le + "I", data, 4)[0]
    if ifd0 < 8 or ifd0 + 2 > len(data):
        return None
    cnt = min(256, struct.unpack_from(le + "H", data, ifd0)[0])
    for i in range(cnt):
        ep = ifd0 + 2 + i * 12
        if ep + 12 > len(data):
            break
        tag, ft = struct.unpack_from(le + "HH", data, ep)
        if tag == 0x0112 and ft in (3, 4):
            fmt = "H" if ft == 3 else "I"
            return int(struct.unpack_from(le + fmt, data, ep + 8)[0])
    return None


def _parse_baseline_jpeg_slice(data: bytes, soi: int) -> bytes | None:
    """Extracts one complete 8-bit SOF0/SOF2 JPEG starting at `soi`, skipping SOF3 RAW tiles."""
    n = len(data)
    cur = soi + 2
    has_sof0_or_2 = False
    while cur + 2 <= n:
        if data[cur] != 0xFF:
            return None
        while cur < n and data[cur] == 0xFF:
            cur += 1
        if cur >= n:
            return None
        marker = data[cur]
        cur += 1
        if marker == 0xD9:
            return data[soi:cur] if has_sof0_or_2 else None
        if marker in (0xD8, 0x01) or (0xD0 <= marker <= 0xD7):
            continue
        if cur + 2 > n:
            return None
        seg_len = struct.unpack_from(">H", data, cur)[0]
        if seg_len < 2 or cur + seg_len > n:
            return None
        if marker in (0xC0, 0xC2):
            has_sof0_or_2 = True
        elif marker == 0xC3:
            return None
        cur += seg_len
        if marker == 0xDA:
            while cur < n:
                ff = data.find(b"\xff", cur, n)
                if ff == -1 or ff + 1 >= n:
                    return None
                nxt = data[ff + 1]
                if nxt == 0x00 or (0xD0 <= nxt <= 0xD7) or nxt == 0xFF:
                    cur = ff + (1 if nxt == 0xFF else 2)
                    continue
                if nxt == 0xD9:
                    return data[soi : ff + 2] if has_sof0_or_2 else None
                cur = ff
                break
    return None


def _extract_embedded_jpeg_bytes_native(
    raw_path: Path,
) -> tuple[bytes, int | None] | None:
    data = raw_path.read_bytes()
    tiff_orient = _parse_raw_tiff_ifd0_orientation(data)
    best = b""
    pos = 0
    while True:
        soi = data.find(b"\xff\xd8\xff", pos)
        if soi == -1:
            break
        jpg = _parse_baseline_jpeg_slice(data, soi)
        if jpg is not None and len(jpg) > len(best):
            best = jpg
            pos = soi + len(jpg)
        else:
            pos = soi + 2
    return (best, tiff_orient) if len(best) > 4096 else None


def extract_embedded_preview(raw_path: Path, exiftool_bin: str | None):
    """Extracts the camera's embedded preview JPEG (upright) via `exiftool` or native parser."""
    if not has_imaging_backend():
        return None
    if exiftool_bin:
        ori_proc = subprocess.run(
            [exiftool_bin, "-n", "-s3", "-Orientation", str(raw_path)],
            capture_output=True,
            text=True,
            check=False,
            timeout=10,
        )
        ori_str = ori_proc.stdout.strip()
        raw_ori = int(ori_str) if ori_str.isdigit() else None
        for tag in ("-PreviewImage", "-JpgFromRaw", "-OtherImage", "-ThumbnailImage"):
            proc = subprocess.run(
                [exiftool_bin, "-b", tag, str(raw_path)],
                capture_output=True,
                check=False,
                timeout=20,
            )
            if (
                proc.returncode == 0
                and proc.stdout[:2] == b"\xff\xd8"
                and len(proc.stdout) > 4096
            ):
                try:
                    img = open_jpeg_bytes_upright(proc.stdout, raw_ori)
                    if img is not None and img.width >= 160 and img.height >= 160:
                        return img
                except (OSError, ValueError):
                    continue
    native = _extract_embedded_jpeg_bytes_native(raw_path)
    if native is not None:
        jpg_bytes, tiff_orient = native
        try:
            img = open_jpeg_bytes_upright(jpg_bytes, tiff_orient)
            if img is not None and img.width >= 160 and img.height >= 160:
                return img
        except (OSError, ValueError):
            return None
    return None


def compute_rgb_metrics(
    img,
    *,
    stock: str,
    elapsed_ms: int,
    sample_max_side: int = 360,
) -> ImageMetrics:
    """Computes compact color, clipping, magenta-spike, and warm skin statistics."""
    orig_w, orig_h = img.size
    sample_w, sample_h, raw_bytes = thumbnail_rgb_bytes(img, sample_max_side)
    total_px = max(1, sample_w * sample_h)
    mean_r = sum(raw_bytes[0::3]) / total_px
    mean_g = sum(raw_bytes[1::3]) / total_px
    mean_b = sum(raw_bytes[2::3]) / total_px
    mean_luma = 0.2126 * mean_r + 0.7152 * mean_g + 0.0722 * mean_b

    shadow_clip = 0
    hi_clip = 0
    red_only_clip = 0
    magenta_spike = 0
    warm_skin = 0
    skin_r_sum = 0
    skin_g_sum = 0
    skin_b_sum = 0
    chroma_diff_sum = 0

    for i in range(0, len(raw_bytes), 3):
        r = raw_bytes[i]
        g = raw_bytes[i + 1]
        b = raw_bytes[i + 2]
        if r <= 2 and g <= 2 and b <= 2:
            shadow_clip += 1
        if r >= 253 and g >= 253 and b >= 253:
            hi_clip += 1
        elif r >= 252 and g < 225 and b < 225:
            red_only_clip += 1
        # Highlight-clip magenta/pink cast signature (high R & B with depressed G).
        if r >= 220 and b >= 180 and (min(r, b) - g) >= 55:
            magenta_spike += 1
        # Broad peer-style skin-manifold region (covers light -> deep complexions).
        mx = r if r >= g and r >= b else (g if g >= b else b)
        mn = r if r <= g and r <= b else (g if g <= b else b)
        chroma_diff_sum += mx - mn
        if (
            r >= 45
            and g >= 28
            and b >= 18
            and r > g > b
            and (r - b) >= 12
            and (r - g) >= 4
            and r < 252
            and (r - g) <= 95
        ):
            warm_skin += 1
            skin_r_sum += r
            skin_g_sum += g
            skin_b_sum += b

    shadow_pct = 100.0 * shadow_clip / total_px
    hi_pct = 100.0 * hi_clip / total_px
    red_only_pct = 100.0 * red_only_clip / total_px
    mag_pct = 100.0 * magenta_spike / total_px
    skin_pct = 100.0 * warm_skin / total_px
    skin_rg = (skin_r_sum / skin_g_sum) if skin_g_sum > 0 else 0.0
    skin_gb = (skin_g_sum / skin_b_sum) if skin_b_sum > 0 else 0.0
    mean_chroma_diff = chroma_diff_sum / total_px

    warnings: list[str] = []
    if mean_luma < WARN_LOW_LUMA:
        warnings.append(f"LOW_LUMA({mean_luma:.1f})")
    if mean_luma > WARN_HIGH_LUMA:
        warnings.append(f"HIGH_LUMA({mean_luma:.1f})")
    if mag_pct >= WARN_MAGENTA_PCT:
        warnings.append(f"MAGENTA({mag_pct:.2f}%)")
    if red_only_pct >= WARN_RED_ONLY_CLIP_PCT:
        warnings.append(f"RED_CLIP({red_only_pct:.2f}%)")
    if stock in MONO_STOCKS and mean_chroma_diff > WARN_MONO_CHROMA_DIFF:
        warnings.append(f"MONO_CAST({mean_chroma_diff:.1f})")

    return ImageMetrics(
        width=orig_w,
        height=orig_h,
        mean_r=round(mean_r, 1),
        mean_g=round(mean_g, 1),
        mean_b=round(mean_b, 1),
        mean_luma=round(mean_luma, 1),
        shadow_clip_pct=round(shadow_pct, 2),
        highlight_clip_pct=round(hi_pct, 2),
        red_only_clip_pct=round(red_only_pct, 2),
        magenta_spike_pct=round(mag_pct, 3),
        warm_skin_pct=round(skin_pct, 1),
        skin_rg_ratio=round(skin_rg, 3),
        skin_gb_ratio=round(skin_gb, 3),
        mean_chroma_diff=round(mean_chroma_diff, 1),
        elapsed_ms=elapsed_ms,
        warnings=warnings,
    )


def crop_1to1_strip(
    img,
    anchor: tuple[float, float],
    target_w: int,
    target_h: int,
):
    """Extracts a 1:1 sensor-pixel crop centered around `anchor` `(fx, fy)`."""
    w, h = img.size
    crop_w = min(w, target_w)
    crop_h = min(h, target_h)
    cx = int(w * anchor[0])
    cy = int(h * anchor[1])
    x0 = max(0, min(w - crop_w, cx - crop_w // 2))
    y0 = max(0, min(h - crop_h, cy - crop_h // 2))
    cropped = img.crop((x0, y0, x0 + crop_w, y0 + crop_h))
    if cropped.size != (target_w, target_h):
        cropped = resize_nearest_rgb(cropped, target_w, target_h)
    return cropped


def develop_raw_with_cli(
    filmic_bin: Path,
    raw_path: Path,
    stock: str,
    tmp_out: Path,
    timeout: float,
) -> tuple[bool, int, str]:
    """Invokes `filmic develop` sequentially on one RAW file & stock."""
    t0 = time.perf_counter()
    proc = subprocess.run(
        [
            str(filmic_bin),
            "develop",
            str(raw_path),
            "-o",
            str(tmp_out),
            "--preset",
            stock,
            "--quality",
            "92",
        ],
        capture_output=True,
        text=True,
        check=False,
        timeout=timeout,
    )
    elapsed_ms = int((time.perf_counter() - t0) * 1000.0)
    if proc.returncode != 0 or not tmp_out.is_file():
        err = (proc.stderr or proc.stdout or f"exit={proc.returncode}").strip()
        first_line = err.splitlines()[-1] if err else f"exit={proc.returncode}"
        return (False, elapsed_ms, first_line)
    return (True, elapsed_ms, "")


def cmd_list(args: argparse.Namespace) -> int:
    entries = load_manifest(Path(args.manifest))
    out_dir = Path(args.dir)
    print(f"Manifest: {args.manifest} ({len(entries)} entries)")
    print(f"Cache dir: {out_dir}")
    print(f"{'ID':30} {'TIER':9} {'LICENSE':13} {'PIN':6} {'STATUS':14} MODEL")
    print("-" * 98)
    for entry in entries:
        cached = out_dir / entry.filename
        if cached.exists():
            mb = cached.stat().st_size / (1024.0 * 1024.0)
            status = f"{mb:5.1f} MB"
        else:
            status = "missing"
        pin = "SHA256" if entry.sha256 else "none"
        print(
            f"{entry.id:30} {entry.tier:9} {entry.license:13} {pin:6} "
            f"{status:14} {entry.make} {entry.model}"
        )
    return 0


def cmd_fetch(args: argparse.Namespace) -> int:
    manifest_path = Path(args.manifest)
    all_entries = load_manifest(manifest_path)
    out_dir = Path(args.out)
    only_ids = (
        {s.strip() for s in args.only.split(",") if s.strip()} if args.only else set()
    )

    selected = [
        e
        for e in all_entries
        if (args.tier == "all" or e.tier == args.tier)
        and (not only_ids or e.id in only_ids)
    ]
    if not selected:
        print("No manifest entries matched the selection.", file=sys.stderr)
        return 2

    computed_pins: dict[str, str] = {}
    failures: list[str] = []
    saw_discuss = False

    for entry in selected:
        host = urlparse(entry.url).netloc.lower()
        if DISCUSS_HOST in host and saw_discuss and not args.verify_only:
            time.sleep(DISCUSS_POLITE_DELAY_SEC)
        if DISCUSS_HOST in host:
            saw_discuss = True
        print(f"[{entry.tier}] {entry.id} -> {entry.filename} ({entry.license})")
        try:
            note, actual_sha = download_entry(
                entry,
                out_dir,
                timeout=args.timeout,
                force=args.force,
                verify_only=args.verify_only,
            )
            print(f"  OK: {note} | sha256={actual_sha[:16]}...")
            if not entry.sha256:
                computed_pins[entry.id] = actual_sha
        except (HTTPError, URLError, OSError, ValueError) as exc:
            print(f"  FAIL: {exc}", file=sys.stderr)
            failures.append(f"{entry.id}: {exc}")

    if args.pin_missing_sha and computed_pins:
        pinned = update_manifest_pins(manifest_path, computed_pins)
        print(f"Pinned {pinned} SHA-256 digest(s) in {manifest_path}")
        all_entries = load_manifest(manifest_path)

    licenses_path = write_licenses_file(out_dir, all_entries)
    print(f"Wrote attribution log: {licenses_path}")

    if failures:
        print(f"\nCompleted with {len(failures)} error(s):", file=sys.stderr)
        for msg in failures:
            print(f"  - {msg}", file=sys.stderr)
        return 1
    return 0


def _collect_raw_inputs(
    corpus_dir: Path,
    manifest_map: dict[str, CorpusEntry],
    include_local: bool,
    only_filter: set[str],
) -> list[tuple[Path, CorpusEntry | None, str]]:
    found: list[tuple[Path, CorpusEntry | None, str]] = []
    if corpus_dir.is_dir():
        for path in sorted(corpus_dir.iterdir()):
            if not path.is_file() or path.name.startswith("."):
                continue
            if path.suffix.lower() not in RAW_EXTENSIONS:
                continue
            entry = manifest_map.get(path.name)
            tier = entry.tier if entry else "local"
            stem = entry.id if entry else path.stem
            if only_filter and stem not in only_filter and path.name not in only_filter:
                continue
            found.append((path, entry, tier))
    if include_local and LOCAL_CAPTURE_DIR.is_dir():
        for dng_path in sorted(LOCAL_CAPTURE_DIR.glob("*/*.dng")):
            if corpus_dir in dng_path.parents:
                continue
            tag = f"local_{dng_path.parent.name.lower()}"
            if only_filter and tag not in only_filter:
                continue
            found.append((dng_path, None, "local"))
    return found


def cmd_sheet(args: argparse.Namespace) -> int:
    if not has_imaging_backend():
        print(
            "Pillow (`pip install pillow`) or ImageMagick (`magick`) is required for `sheet`.",
            file=sys.stderr,
        )
        return 2

    filmic_bin = Path(args.filmic_bin)
    if not filmic_bin.is_file():
        print(
            f"Missing filmic binary at {filmic_bin}. Build it first with:\n"
            "  cargo build --release --bin filmic -p filmic_engine",
            file=sys.stderr,
        )
        return 2

    corpus_dir = Path(args.dir)
    report_dir = Path(args.out)
    thumbs_dir = report_dir / "thumbs"
    report_dir.mkdir(parents=True, exist_ok=True)
    thumbs_dir.mkdir(parents=True, exist_ok=True)

    manifest_entries = load_manifest(Path(args.manifest))
    manifest_map = {e.filename: e for e in manifest_entries}
    stocks = [s.strip() for s in args.stocks.split(",") if s.strip()]
    only_filter = (
        {s.strip() for s in args.only.split(",") if s.strip()} if args.only else set()
    )
    inputs = _collect_raw_inputs(
        corpus_dir, manifest_map, args.include_local_dng, only_filter
    )
    if not inputs:
        print(
            f"No RAW files found in {corpus_dir}. Run `fetch` first.", file=sys.stderr
        )
        return 2

    exiftool_bin = find_exiftool()
    print(
        f"Processing {len(inputs)} RAW file(s) x {len(stocks)} stock(s) -> {report_dir}"
    )
    if exiftool_bin:
        print(f"Using exiftool for embedded previews: {exiftool_bin}")

    report_entries: list[dict[str, object]] = []
    with tempfile.TemporaryDirectory(prefix="filmic_corpus_") as tmp_root:
        tmp_dir = Path(tmp_root)
        for raw_path, entry, tier in inputs:
            stem = (
                entry.id
                if entry
                else f"local_{raw_path.parent.name.lower()}_{raw_path.stem}"
            )
            size_mb = raw_path.stat().st_size / (1024.0 * 1024.0)
            title = (
                f"{entry.make} {entry.model} ({raw_path.name})"
                if entry
                else f"Local RAW ({raw_path.parent.name}/{raw_path.name})"
            )
            anchor = entry.crop_anchor if entry else (0.5, 0.45)
            crop_h = max(80, int(args.crop_height))
            print(f"\n==> {title} [{size_mb:.1f} MB]")

            panels: list[dict[str, object]] = []
            renders_meta: dict[str, dict[str, object]] = {}

            ref_img = extract_embedded_preview(raw_path, exiftool_bin)
            if ref_img is not None:
                ref_metrics = compute_rgb_metrics(
                    ref_img, stock="embedded-ref", elapsed_ms=0
                )
                ref_preview = contain_rgb_image(ref_img, 960, 960)
                ref_rel = f"thumbs/{stem}_embedded-ref.jpg"
                save_rgb_jpeg(ref_preview, report_dir / ref_rel, quality=88)
                panels.append(
                    {
                        "label": "Embedded Ref (Camera)",
                        "thumb": ref_preview.copy(),
                        "crop": crop_1to1_strip(
                            ref_img, anchor, args.thumb_width, crop_h
                        ),
                        "metrics": ref_metrics,
                    }
                )
                renders_meta["embedded-ref"] = {
                    "preview_rel": ref_rel,
                    "metrics": asdict(ref_metrics),
                    "warnings": ref_metrics.warnings,
                }
                ref_img.close()
            else:
                panels.append(
                    {
                        "label": "Embedded Ref (Camera)",
                        "thumb": None,
                        "crop": None,
                        "error": "No embedded JPEG preview",
                    }
                )

            for stock in stocks:
                tmp_jpg = tmp_dir / f"{stem}_{stock}.jpg"
                ok, elapsed_ms, err = develop_raw_with_cli(
                    filmic_bin, raw_path, stock, tmp_jpg, args.timeout
                )
                disp = STOCK_DISPLAY_NAMES.get(stock, stock)
                if not ok:
                    print(f"  [{stock:14}] ERROR ({elapsed_ms}ms): {err}")
                    panels.append(
                        {"label": disp, "thumb": None, "crop": None, "error": err}
                    )
                    renders_meta[stock] = {"error": err, "warnings": ["DECODE_FAIL"]}
                    continue
                try:
                    upright = open_jpeg_file_upright(tmp_jpg)
                    metrics = compute_rgb_metrics(
                        upright, stock=stock, elapsed_ms=elapsed_ms
                    )
                    preview = contain_rgb_image(upright, 960, 960)
                    crop = crop_1to1_strip(upright, anchor, args.thumb_width, crop_h)
                    upright.close()
                    preview_rel = f"thumbs/{stem}_{stock}.jpg"
                    save_rgb_jpeg(preview, report_dir / preview_rel, quality=88)
                    panels.append(
                        {
                            "label": disp,
                            "thumb": preview,
                            "crop": crop,
                            "metrics": metrics,
                        }
                    )
                    renders_meta[stock] = {
                        "preview_rel": preview_rel,
                        "metrics": asdict(metrics),
                        "warnings": metrics.warnings,
                    }
                    warn_txt = (
                        f" WARN={','.join(metrics.warnings)}"
                        if metrics.warnings
                        else ""
                    )
                    print(
                        f"  [{stock:14}] {metrics.width}x{metrics.height} "
                        f"L={metrics.mean_luma:5.1f} RGB=({metrics.mean_r:5.1f},"
                        f"{metrics.mean_g:5.1f},{metrics.mean_b:5.1f}) "
                        f"M={metrics.magenta_spike_pct:.3f}% Rclip={metrics.red_only_clip_pct:.2f}% "
                        f"{elapsed_ms}ms{warn_txt}"
                    )
                finally:
                    if tmp_jpg.exists():
                        tmp_jpg.unlink()

            sheet_rel = f"sheet_{stem}.jpg"
            subtitle = (
                f"{entry.license} | {entry.attribution or entry.author} | {entry.source_url}"
                if entry
                else f"Local workspace capture | {raw_path.name}"
            )
            render_contact_sheet(
                out_path=report_dir / sheet_rel,
                title=title,
                subtitle=subtitle,
                panels=panels,
                thumb_width=args.thumb_width,
                crop_height=crop_h,
            )
            report_entries.append(
                {
                    "stem": stem,
                    "filename": raw_path.name,
                    "original_filename": (
                        entry.original_filename if entry else raw_path.name
                    ),
                    "title": title,
                    "tier": tier,
                    "category": entry.category if entry else "local_capture",
                    "scene": entry.scene if entry else "Local capture DNG",
                    "license": entry.license if entry else "LOCAL",
                    "license_url": entry.license_url if entry else "local",
                    "author": entry.author if entry else "local capture",
                    "attribution": (
                        entry.attribution
                        if entry
                        else "Local capture (do not redistribute)"
                    ),
                    "source_url": entry.source_url if entry else str(raw_path.name),
                    "size_mb": round(size_mb, 2),
                    "sheet_rel": sheet_rel,
                    "renders": renders_meta,
                }
            )

    payload: dict[str, object] = {
        "generated_at": datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M UTC"),
        "stocks": stocks,
        "entries": report_entries,
    }
    metrics_path = report_dir / "metrics.json"
    metrics_path.write_text(json.dumps(payload, indent=2) + "\n", encoding="utf-8")
    index_path = build_html_report(report_dir, payload)
    print(f"\nReport ready:\n  HTML:    {index_path}\n  Metrics: {metrics_path}")
    return 0


class _SelfTest(unittest.TestCase):
    """Offline regression unit tests (`--self-test`)."""

    def test_manifest_is_valid_and_https(self) -> None:
        entries = load_manifest(DEFAULT_MANIFEST)
        self.assertGreaterEqual(len(entries), 8)
        self.assertTrue(any(e.tier == "cc0" for e in entries))
        self.assertTrue(any(e.tier == "portrait" for e in entries))
        self.assertIn("street-neg", DEFAULT_STOCKS)
        for stock in DEFAULT_STOCKS:
            self.assertIn(stock, STOCK_DISPLAY_NAMES)

    def test_rejects_unsafe_url_and_filename(self) -> None:
        with self.assertRaises(ValueError):
            validate_https_url("http://example.com/raw.dng")
        with self.assertRaises(ValueError):
            validate_https_url("file:///etc/passwd")
        with self.assertRaises(ValueError):
            validate_safe_filename("../escape.dng")
        with self.assertRaises(ValueError):
            validate_safe_filename("nested/file.dng")

    def test_html_sniff_detects_error_pages(self) -> None:
        self.assertTrue(
            looks_like_html_error_page(b"  <!DOCTYPE html><html>429</html>")
        )
        self.assertFalse(looks_like_html_error_page(b"II*\x00\x08\x00\x00\x00"))

    def test_metrics_flags_magenta_and_mono_cast(self) -> None:
        mag_img = make_rgb_image(32, 32, (248, 90, 232))
        m = compute_rgb_metrics(mag_img, stock="standard", elapsed_ms=12)
        self.assertGreater(m.magenta_spike_pct, 99.0)
        self.assertTrue(any(w.startswith("MAGENTA") for w in m.warnings))

        gray_img = make_rgb_image(32, 32, (128, 128, 128))
        mg = compute_rgb_metrics(gray_img, stock="classic-bw", elapsed_ms=8)
        self.assertEqual(mg.warnings, [])

        skin_img = make_rgb_image(32, 32, (195, 146, 118))
        ms = compute_rgb_metrics(skin_img, stock="standard", elapsed_ms=5)
        self.assertGreater(ms.warm_skin_pct, 99.0)
        self.assertGreater(ms.skin_rg_ratio, 1.2)

    def test_html_report_escapes_untrusted_text(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            payload = {
                "generated_at": "2026-01-01",
                "stocks": ["standard"],
                "entries": [
                    {
                        "stem": "xss",
                        "filename": "a.dng",
                        "title": '<script>alert("x")</script>',
                        "tier": "cc0",
                        "category": "test",
                        "scene": "<b>scene</b>",
                        "license": "CC0-1.0",
                        "license_url": "https://example.com/",
                        "author": "alice<script>",
                        "source_url": "https://example.com/",
                        "size_mb": 1.0,
                        "sheet_rel": "sheet_a.jpg",
                        "renders": {},
                    }
                ],
            }
            out = build_html_report(root, payload)
            text = out.read_text(encoding="utf-8")
            self.assertNotIn("<script>alert", text)
            self.assertIn("&lt;script&gt;alert", text)


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Manage Filmic's out-of-tree real-world RAW corpus & contact sheets."
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run offline unit tests for manifest parsing, URL guards, and metric math.",
    )
    sub = parser.add_subparsers(dest="cmd")

    p_list = sub.add_parser("list", help="Show manifest entries and cache status.")
    p_list.add_argument("--manifest", default=str(DEFAULT_MANIFEST))
    p_list.add_argument("--dir", default=str(DEFAULT_CORPUS_DIR))

    p_fetch = sub.add_parser("fetch", help="Download and SHA-256 verify RAW entries.")
    p_fetch.add_argument("--manifest", default=str(DEFAULT_MANIFEST))
    p_fetch.add_argument("--tier", choices=("cc0", "portrait", "all"), default="cc0")
    p_fetch.add_argument("--out", default=str(DEFAULT_CORPUS_DIR))
    p_fetch.add_argument(
        "--only", default="", help="Comma-separated entry IDs to fetch."
    )
    p_fetch.add_argument("--timeout", type=float, default=120.0)
    p_fetch.add_argument(
        "--force", action="store_true", help="Re-download cached files."
    )
    p_fetch.add_argument(
        "--verify-only",
        action="store_true",
        help="Check local files against pinned SHA-256 without downloading.",
    )
    p_fetch.add_argument(
        "--pin-missing-sha",
        action="store_true",
        help="Write computed SHA-256 digests back to empty manifest entries.",
    )

    p_sheet = sub.add_parser(
        "sheet", help="Develop RAW files across stocks into contact sheets."
    )
    p_sheet.add_argument("--manifest", default=str(DEFAULT_MANIFEST))
    p_sheet.add_argument("--dir", default=str(DEFAULT_CORPUS_DIR))
    p_sheet.add_argument("--out", default=str(DEFAULT_REPORT_DIR))
    p_sheet.add_argument("--filmic-bin", default=str(DEFAULT_FILMIC_BIN))
    p_sheet.add_argument("--stocks", default=",".join(DEFAULT_STOCKS))
    p_sheet.add_argument(
        "--only", default="", help="Comma-separated entry IDs / filenames."
    )
    p_sheet.add_argument("--thumb-width", type=int, default=380)
    p_sheet.add_argument("--crop-height", type=int, default=120)
    p_sheet.add_argument("--timeout", type=float, default=120.0)
    p_sheet.add_argument(
        "--include-local-dng",
        action="store_true",
        help="Also inspect local captures/*/*.dng files alongside the corpus.",
    )
    return parser.parse_args(argv)


def main(argv: list[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    if args.self_test:
        suite = unittest.defaultTestLoader.loadTestsFromTestCase(_SelfTest)
        res = unittest.TextTestRunner(verbosity=2).run(suite)
        return 0 if res.wasSuccessful() else 1
    if args.cmd == "list":
        return cmd_list(args)
    if args.cmd == "fetch":
        return cmd_fetch(args)
    if args.cmd == "sheet":
        return cmd_sheet(args)
    parse_args(["--help"])
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
