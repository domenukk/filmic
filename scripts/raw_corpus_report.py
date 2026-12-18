"""Contact-sheet image & static HTML report rendering for `scripts/raw_corpus.py`."""

from __future__ import annotations

import html
import io
from pathlib import Path
import shutil
import struct
import subprocess
from typing import Protocol

try:
    from PIL import Image, ImageDraw, ImageFont, ImageOps
except (
    ImportError
):  # pragma: no cover - ImageMagick + SimpleRgbImage fallback used when absent
    Image = None  # type: ignore[assignment]
    ImageDraw = None  # type: ignore[assignment]
    ImageFont = None  # type: ignore[assignment]
    ImageOps = None  # type: ignore[assignment]

STOCK_DISPLAY_NAMES = {
    "embedded-ref": "Embedded Preview",
    "standard": "Standard (STD)",
    "golden-200": "Golden 200",
    "nostalgic-sun": "Nostalgic Sun",
    "street-neg": "Street Neg",
    "chrome-64": "Chrome 64",
    "vivid-400": "Vivid 400",
    "sunday-morning": "Sunday Morning",
    "tungsten-800t": "Tungsten 800T",
    "compact-ccd": "Compact CCD",
    "iron-and-silver": "Iron & Silver",
    "classic-bw": "Classic B&W",
    "faded-newsprint": "Faded Newsprint",
}

# Compact 5x7 ASCII bitmap glyphs (each int packs 7 rows x 5 bits, MSB row 0..6, bit 4..0 = col 0..4).
_GLYPH_5X7: dict[str, tuple[int, ...]] = {
    " ": (0, 0, 0, 0, 0, 0, 0),
    "!": (4, 4, 4, 4, 4, 0, 4),
    '"': (10, 10, 4, 0, 0, 0, 0),
    "#": (10, 31, 10, 10, 31, 10, 0),
    "%": (25, 25, 2, 4, 8, 19, 19),
    "&": (12, 18, 20, 8, 21, 18, 13),
    "'": (4, 4, 2, 0, 0, 0, 0),
    "(": (2, 4, 8, 8, 8, 4, 2),
    ")": (8, 4, 2, 2, 2, 4, 8),
    "*": (0, 4, 21, 14, 21, 4, 0),
    "+": (0, 4, 4, 31, 4, 4, 0),
    ",": (0, 0, 0, 0, 4, 4, 8),
    "-": (0, 0, 0, 31, 0, 0, 0),
    ".": (0, 0, 0, 0, 0, 0, 4),
    "/": (1, 1, 2, 4, 8, 16, 16),
    "0": (14, 17, 19, 21, 25, 17, 14),
    "1": (4, 12, 4, 4, 4, 4, 14),
    "2": (14, 17, 1, 6, 8, 16, 31),
    "3": (31, 2, 4, 6, 1, 17, 14),
    "4": (2, 6, 10, 18, 31, 2, 2),
    "5": (31, 16, 30, 1, 1, 17, 14),
    "6": (6, 8, 16, 30, 17, 17, 14),
    "7": (31, 1, 2, 4, 8, 8, 8),
    "8": (14, 17, 17, 14, 17, 17, 14),
    "9": (14, 17, 17, 15, 1, 2, 12),
    ":": (0, 4, 0, 0, 0, 4, 0),
    ";": (0, 4, 0, 0, 4, 4, 8),
    "<": (2, 4, 8, 16, 8, 4, 2),
    "=": (0, 0, 31, 0, 31, 0, 0),
    ">": (8, 4, 2, 1, 2, 4, 8),
    "?": (14, 17, 1, 6, 4, 0, 4),
    "@": (14, 17, 23, 21, 23, 16, 14),
    "A": (14, 17, 17, 31, 17, 17, 17),
    "B": (30, 17, 17, 30, 17, 17, 30),
    "C": (14, 17, 16, 16, 16, 17, 14),
    "D": (30, 17, 17, 17, 17, 17, 30),
    "E": (31, 16, 16, 30, 16, 16, 31),
    "F": (31, 16, 16, 30, 16, 16, 16),
    "G": (14, 17, 16, 23, 17, 17, 15),
    "H": (17, 17, 17, 31, 17, 17, 17),
    "I": (14, 4, 4, 4, 4, 4, 14),
    "J": (7, 2, 2, 2, 2, 18, 12),
    "K": (17, 18, 20, 24, 20, 18, 17),
    "L": (16, 16, 16, 16, 16, 16, 31),
    "M": (17, 27, 21, 21, 17, 17, 17),
    "N": (17, 25, 21, 19, 17, 17, 17),
    "O": (14, 17, 17, 17, 17, 17, 14),
    "P": (30, 17, 17, 30, 16, 16, 16),
    "Q": (14, 17, 17, 17, 21, 18, 13),
    "R": (30, 17, 17, 30, 20, 18, 17),
    "S": (15, 16, 16, 14, 1, 1, 30),
    "T": (31, 4, 4, 4, 4, 4, 4),
    "U": (17, 17, 17, 17, 17, 17, 14),
    "V": (17, 17, 17, 17, 17, 10, 4),
    "W": (17, 17, 17, 21, 21, 27, 17),
    "X": (17, 17, 10, 4, 10, 17, 17),
    "Y": (17, 17, 10, 4, 4, 4, 4),
    "Z": (31, 1, 2, 4, 8, 16, 31),
    "[": (14, 8, 8, 8, 8, 8, 14),
    "]": (14, 2, 2, 2, 2, 2, 14),
    "_": (0, 0, 0, 0, 0, 0, 31),
    "a": (0, 0, 14, 1, 15, 17, 15),
    "b": (16, 16, 30, 17, 17, 17, 30),
    "c": (0, 0, 14, 16, 16, 17, 14),
    "d": (1, 1, 15, 17, 17, 17, 15),
    "e": (0, 0, 14, 17, 31, 16, 14),
    "f": (6, 9, 8, 28, 8, 8, 8),
    "g": (0, 15, 17, 17, 15, 1, 14),
    "h": (16, 16, 30, 17, 17, 17, 17),
    "i": (4, 0, 12, 4, 4, 4, 14),
    "j": (2, 0, 6, 2, 2, 18, 12),
    "k": (16, 16, 18, 20, 24, 20, 18),
    "l": (12, 4, 4, 4, 4, 4, 14),
    "m": (0, 0, 26, 21, 21, 17, 17),
    "n": (0, 0, 30, 17, 17, 17, 17),
    "o": (0, 0, 14, 17, 17, 17, 14),
    "p": (0, 0, 30, 17, 30, 16, 16),
    "q": (0, 0, 15, 17, 15, 1, 1),
    "r": (0, 0, 22, 25, 16, 16, 16),
    "s": (0, 0, 15, 16, 14, 1, 30),
    "t": (8, 8, 28, 8, 8, 9, 6),
    "u": (0, 0, 17, 17, 17, 19, 13),
    "v": (0, 0, 17, 17, 17, 10, 4),
    "w": (0, 0, 17, 17, 21, 21, 10),
    "x": (0, 0, 17, 10, 4, 10, 17),
    "y": (0, 0, 17, 17, 15, 1, 14),
    "z": (0, 0, 31, 2, 4, 8, 31),
    "|": (4, 4, 4, 4, 4, 4, 4),
}


class MetricsLike(Protocol):
    mean_luma: float
    shadow_clip_pct: float
    highlight_clip_pct: float
    magenta_spike_pct: float
    skin_rg_ratio: float
    warnings: list[str]


def find_magick_cmd() -> list[str] | None:
    """Returns an ImageMagick CLI prefix (`['magick']` or `['convert']`) when installed."""
    for name in ("magick", "convert"):
        resolved = shutil.which(name)
        if resolved:
            return [resolved]
    return None


def has_imaging_backend() -> bool:
    """Returns `True` when either Pillow (`PIL`) or ImageMagick (`magick`/`convert`) is available."""
    return Image is not None or find_magick_cmd() is not None


def _parse_ppm_p6(ppm: bytes) -> tuple[int, int, bytearray]:
    if not ppm.startswith(b"P6"):
        raise ValueError("Expected binary P6 PPM stream")
    idx = 2
    n = len(ppm)
    tokens: list[int] = []
    while len(tokens) < 3 and idx < n:
        while idx < n and ppm[idx] in b" \t\r\n":
            idx += 1
        if idx < n and ppm[idx] == ord("#"):
            nl = ppm.find(b"\n", idx)
            idx = n if nl == -1 else nl + 1
            continue
        start = idx
        while idx < n and ppm[idx] not in b" \t\r\n#":
            idx += 1
        if start < idx:
            tokens.append(int(ppm[start:idx]))
    if len(tokens) != 3 or tokens[2] != 255 or idx >= n:
        raise ValueError("Malformed P6 PPM header")
    idx += 1  # single whitespace byte after maxval 255
    w, h = tokens[0], tokens[1]
    need = w * h * 3
    if len(ppm) - idx < need:
        raise ValueError("Truncated P6 PPM payload")
    return (w, h, bytearray(ppm[idx : idx + need]))


def _jpeg_exif_orientation(jpg: bytes) -> int | None:
    """Inspects a JPEG stream's APP1 Exif header for IFD0 `Orientation` (`0x0112`)."""
    if len(jpg) < 16 or jpg[:2] != b"\xff\xd8":
        return None
    cur = 2
    n = len(jpg)
    while cur + 4 <= n and jpg[cur] == 0xFF:
        while cur < n and jpg[cur] == 0xFF:
            cur += 1
        if cur >= n:
            break
        marker = jpg[cur]
        cur += 1
        if marker in (0xD9, 0xDA):
            break
        if marker in (0xD8, 0x01) or (0xD0 <= marker <= 0xD7):
            continue
        if cur + 2 > n:
            break
        seg_len = struct.unpack_from(">H", jpg, cur)[0]
        if seg_len < 2 or cur + seg_len > n:
            break
        if (
            marker == 0xE1
            and seg_len >= 16
            and jpg[cur + 2 : cur + 8] == b"Exif\x00\x00"
        ):
            tiff = jpg[cur + 8 : cur + seg_len]
            if len(tiff) >= 8 and tiff[:4] in (b"II*\x00", b"MM\x00*"):
                le = "<" if tiff[:2] == b"II" else ">"
                ifd0 = struct.unpack_from(le + "I", tiff, 4)[0]
                if ifd0 + 2 <= len(tiff):
                    cnt = struct.unpack_from(le + "H", tiff, ifd0)[0]
                    for i in range(min(cnt, 128)):
                        ep = ifd0 + 2 + i * 12
                        if ep + 12 > len(tiff):
                            break
                        tag, ft = struct.unpack_from(le + "HH", tiff, ep)
                        if tag == 0x0112 and ft in (3, 4):
                            fmt = "H" if ft == 3 else "I"
                            return int(struct.unpack_from(le + fmt, tiff, ep + 8)[0])
        cur += seg_len
    return None


class SimpleRgbImage:
    """Lightweight 8-bit RGB image backed by `bytearray` + ImageMagick PPM/JPEG I/O."""

    def __init__(self, width: int, height: int, pixels: bytearray) -> None:
        self.width = width
        self.height = height
        self.mode = "RGB"
        self._pixels = pixels

    @property
    def size(self) -> tuple[int, int]:
        return (self.width, self.height)

    @classmethod
    def solid(
        cls, width: int, height: int, color: tuple[int, int, int]
    ) -> "SimpleRgbImage":
        r, g, b = color
        return cls(width, height, bytearray([r, g, b]) * (width * height))

    def to_ppm(self) -> bytes:
        header = f"P6\n{self.width} {self.height}\n255\n".encode("ascii")
        return header + bytes(self._pixels)

    def tobytes(self) -> bytes:
        return bytes(self._pixels)

    def copy(self) -> "SimpleRgbImage":
        return SimpleRgbImage(self.width, self.height, bytearray(self._pixels))

    def close(self) -> None:
        return None

    def crop(self, box: tuple[int, int, int, int]) -> "SimpleRgbImage":
        x0, y0, x1, y1 = box
        cw = max(1, x1 - x0)
        ch = max(1, y1 - y0)
        out = bytearray(cw * ch * 3)
        src_stride = self.width * 3
        dst_stride = cw * 3
        for r in range(ch):
            s0 = (y0 + r) * src_stride + x0 * 3
            d0 = r * dst_stride
            out[d0 : d0 + dst_stride] = self._pixels[s0 : s0 + dst_stride]
        return SimpleRgbImage(cw, ch, out)

    def resize_nearest(self, target_w: int, target_h: int) -> "SimpleRgbImage":
        if (target_w, target_h) == (self.width, self.height):
            return self.copy()
        out = bytearray(target_w * target_h * 3)
        w, h = self.width, self.height
        src = self._pixels
        for y in range(target_h):
            sy = min(h - 1, (y * h) // target_h)
            row_off = sy * w * 3
            d_row = y * target_w * 3
            for x in range(target_w):
                sx = min(w - 1, (x * w) // target_w)
                s0 = row_off + sx * 3
                d0 = d_row + x * 3
                out[d0 : d0 + 3] = src[s0 : s0 + 3]
        return SimpleRgbImage(target_w, target_h, out)

    def contain(self, max_w: int, max_h: int) -> "SimpleRgbImage":
        if self.width <= max_w and self.height <= max_h:
            return self.copy()
        scale = min(max_w / max(1, self.width), max_h / max(1, self.height))
        tw = max(1, int(round(self.width * scale)))
        th = max(1, int(round(self.height * scale)))
        cmd = find_magick_cmd()
        if cmd is not None:
            proc = subprocess.run(
                [
                    *cmd,
                    "ppm:-",
                    "-filter",
                    "Lanczos",
                    "-resize",
                    f"{tw}x{th}!",
                    "-depth",
                    "8",
                    "ppm:-",
                ],
                input=self.to_ppm(),
                capture_output=True,
                check=True,
                timeout=30,
            )
            rw, rh, rpx = _parse_ppm_p6(proc.stdout)
            return SimpleRgbImage(rw, rh, rpx)
        return self.resize_nearest(tw, th)

    def transpose_tiff_orient(self, orient: int) -> "SimpleRgbImage":
        w, h, src = self.width, self.height, self._pixels
        if orient == 3:
            out = bytearray(len(src))
            for i in range(w * h):
                j = (w * h - 1 - i) * 3
                out[i * 3 : i * 3 + 3] = src[j : j + 3]
            return SimpleRgbImage(w, h, out)
        if orient == 6:  # 90 deg CW -> new size (h, w)
            out = bytearray(len(src))
            for y in range(h):
                for x in range(w):
                    nx, ny = h - 1 - y, x
                    d0 = (ny * h + nx) * 3
                    s0 = (y * w + x) * 3
                    out[d0 : d0 + 3] = src[s0 : s0 + 3]
            return SimpleRgbImage(h, w, out)
        if orient == 8:  # 270 deg CW -> new size (h, w)
            out = bytearray(len(src))
            for y in range(h):
                for x in range(w):
                    nx, ny = y, w - 1 - x
                    d0 = (ny * h + nx) * 3
                    s0 = (y * w + x) * 3
                    out[d0 : d0 + 3] = src[s0 : s0 + 3]
            return SimpleRgbImage(h, w, out)
        return self

    def fill_rect(
        self,
        box: tuple[int, int, int, int],
        fill: tuple[int, int, int],
        outline: tuple[int, int, int] | None = None,
    ) -> None:
        x0 = max(0, min(self.width, box[0]))
        y0 = max(0, min(self.height, box[1]))
        x1 = max(0, min(self.width - 1, box[2]))
        y1 = max(0, min(self.height - 1, box[3]))
        if x1 < x0 or y1 < y0:
            return
        span = x1 - x0 + 1
        fill_row = bytes(fill) * span
        stride = self.width * 3
        for y in range(y0, y1 + 1):
            off = y * stride + x0 * 3
            self._pixels[off : off + span * 3] = fill_row
        if outline is not None:
            out_row = bytes(outline) * span
            for y in (y0, y1):
                off = y * stride + x0 * 3
                self._pixels[off : off + span * 3] = out_row
            ob = bytes(outline)
            for y in range(y0, y1 + 1):
                l_off = y * stride + x0 * 3
                r_off = y * stride + x1 * 3
                self._pixels[l_off : l_off + 3] = ob
                self._pixels[r_off : r_off + 3] = ob

    def paste(self, src: "SimpleRgbImage", pos: tuple[int, int]) -> None:
        px, py = pos
        cw = min(src.width, self.width - px)
        ch = min(src.height, self.height - py)
        if cw <= 0 or ch <= 0 or px < 0 or py < 0:
            return
        s_stride = src.width * 3
        d_stride = self.width * 3
        row_bytes = cw * 3
        for r in range(ch):
            s0 = r * s_stride
            d0 = (py + r) * d_stride + px * 3
            self._pixels[d0 : d0 + row_bytes] = src._pixels[s0 : s0 + row_bytes]

    def draw_text(
        self,
        pos: tuple[int, int],
        text: str,
        color: tuple[int, int, int],
        scale: int = 1,
    ) -> None:
        x_cur, y0 = pos
        normalized = (
            text.replace("\u2014", "-").replace("\u2013", "-").replace("\u00b7", "|")
        )
        cb = bytes(color)
        stride = self.width * 3
        for ch in normalized:
            rows = _GLYPH_5X7.get(ch) or _GLYPH_5X7.get(ch.upper()) or _GLYPH_5X7["?"]
            if x_cur + 5 * scale >= self.width:
                break
            for gr, mask in enumerate(rows):
                if mask == 0:
                    continue
                for gc in range(5):
                    if mask & (1 << (4 - gc)):
                        for sy in range(scale):
                            py = y0 + gr * scale + sy
                            if 0 <= py < self.height:
                                for sx in range(scale):
                                    px = x_cur + gc * scale + sx
                                    if 0 <= px < self.width:
                                        off = py * stride + px * 3
                                        self._pixels[off : off + 3] = cb
            x_cur += 6 * scale

    def save_jpeg(
        self, out_path: Path, *, quality: int = 88, subsampling_444: bool = False
    ) -> None:
        cmd = find_magick_cmd()
        if cmd is None:
            raise RuntimeError("Neither Pillow nor ImageMagick (`magick`) is installed")
        extra = ["-sampling-factor", "4:4:4"] if subsampling_444 else []
        subprocess.run(
            [*cmd, "ppm:-", *extra, "-quality", str(quality), str(out_path)],
            input=self.to_ppm(),
            capture_output=True,
            check=True,
            timeout=30,
        )


def make_rgb_image(width: int, height: int, color: tuple[int, int, int]):
    """Creates an in-memory solid-color RGB image (`PIL.Image` or `SimpleRgbImage`)."""
    if Image is not None:
        return Image.new("RGB", (width, height), color)
    return SimpleRgbImage.solid(width, height, color)


def open_jpeg_bytes_upright(jpg_bytes: bytes, fallback_tiff_orient: int | None = None):
    """Decodes JPEG bytes to an upright RGB image, honoring `fallback_tiff_orient` when needed."""
    jpg_orient = _jpeg_exif_orientation(jpg_bytes)
    if Image is not None:
        img = Image.open(io.BytesIO(jpg_bytes))
        img.load()
        img = ImageOps.exif_transpose(img).convert("RGB")
        if jpg_orient in (None, 1) and fallback_tiff_orient in (3, 6, 8):
            rot_map = {
                3: Image.Transpose.ROTATE_180,
                6: Image.Transpose.ROTATE_270,
                8: Image.Transpose.ROTATE_90,
            }
            img = img.transpose(rot_map[fallback_tiff_orient])
        return img
    cmd = find_magick_cmd()
    if cmd is None:
        return None
    proc = subprocess.run(
        [*cmd, "jpeg:-", "-auto-orient", "-colorspace", "sRGB", "-depth", "8", "ppm:-"],
        input=jpg_bytes,
        capture_output=True,
        check=False,
        timeout=30,
    )
    if proc.returncode != 0:
        return None
    w, h, px = _parse_ppm_p6(proc.stdout)
    out = SimpleRgbImage(w, h, px)
    if jpg_orient in (None, 1) and fallback_tiff_orient in (3, 6, 8):
        out = out.transpose_tiff_orient(fallback_tiff_orient)
    return out


def open_jpeg_file_upright(jpg_path: Path):
    """Loads a rendered JPEG file from disk into an upright RGB image."""
    if Image is not None:
        with Image.open(jpg_path) as rendered:
            rendered.load()
            return ImageOps.exif_transpose(rendered).convert("RGB")
    cmd = find_magick_cmd()
    if cmd is None:
        raise RuntimeError("Neither Pillow nor ImageMagick (`magick`) is installed")
    proc = subprocess.run(
        [
            *cmd,
            str(jpg_path),
            "-auto-orient",
            "-colorspace",
            "sRGB",
            "-depth",
            "8",
            "ppm:-",
        ],
        capture_output=True,
        check=True,
        timeout=30,
    )
    w, h, px = _parse_ppm_p6(proc.stdout)
    return SimpleRgbImage(w, h, px)


def contain_rgb_image(img, max_w: int, max_h: int):
    """Aspect-preserving downscale into `(max_w, max_h)`."""
    if Image is not None and not isinstance(img, SimpleRgbImage):
        return ImageOps.contain(img, (max_w, max_h), Image.Resampling.LANCZOS)
    return img.contain(max_w, max_h)


def thumbnail_rgb_bytes(img, max_side: int) -> tuple[int, int, bytes]:
    """Returns `(sample_w, sample_h, rgb_bytes)` downscaled to `max_side` for metric evaluation."""
    if Image is not None and not isinstance(img, SimpleRgbImage):
        rgb = img if img.mode == "RGB" else img.convert("RGB")
        sample = rgb.copy()
        sample.thumbnail((max_side, max_side), Image.Resampling.BILINEAR)
        return (sample.width, sample.height, sample.tobytes())
    contained = img.contain(max_side, max_side)
    return (contained.width, contained.height, contained.tobytes())


def resize_nearest_rgb(img, target_w: int, target_h: int):
    """Nearest-neighbor resize for undersized 1:1 crop strips."""
    if Image is not None and not isinstance(img, SimpleRgbImage):
        return img.resize((target_w, target_h), Image.Resampling.NEAREST)
    return img.resize_nearest(target_w, target_h)


def save_rgb_jpeg(img, out_path: Path, *, quality: int = 88) -> None:
    """Writes `img` to `out_path` as an sRGB JPEG."""
    if Image is not None and not isinstance(img, SimpleRgbImage):
        img.save(out_path, format="JPEG", quality=quality)
    else:
        img.save_jpeg(out_path, quality=quality)


def _load_ui_font(size: int) -> "ImageFont.ImageFont | ImageFont.FreeTypeFont":
    """Loads a crisp sans/mono font when installed, else Pillow default."""
    for path in (
        "/System/Library/Fonts/SFNSMono.ttf",
        "/System/Library/Fonts/Menlo.ttc",
        "/System/Library/Fonts/Helvetica.ttc",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
    ):
        if Path(path).exists():
            try:
                return ImageFont.truetype(path, size=size)
            except OSError:
                continue
    return ImageFont.load_default()


def _render_contact_sheet_simple(
    *,
    out_path: Path,
    title: str,
    subtitle: str,
    panels: list[dict[str, object]],
    thumb_width: int,
    crop_height: int,
) -> None:
    cols = 5 if len(panels) >= 5 else max(1, len(panels))
    rows = (len(panels) + cols - 1) // cols
    pad = 14
    header_h = 68
    thumb_h = max(180, int(thumb_width * 0.72))
    caption_h = 46
    card_w = thumb_width
    card_h = thumb_h + crop_height + caption_h + 6
    canvas_w = pad + cols * (card_w + pad)
    canvas_h = header_h + pad + rows * (card_h + pad)

    canvas = SimpleRgbImage.solid(canvas_w, canvas_h, (18, 19, 22))
    canvas.draw_text((pad, 14), title, (242, 238, 230), scale=2)
    canvas.draw_text((pad, 44), subtitle, (166, 170, 178), scale=1)

    badge_text = "1:1 CROP"
    badge_w = len(badge_text) * 6 + 10
    badge_h = 15

    for idx, panel in enumerate(panels):
        col = idx % cols
        row = idx // cols
        x = pad + col * (card_w + pad)
        y = header_h + pad + row * (card_h + pad)
        canvas.fill_rect(
            (x - 1, y - 1, x + card_w, y + card_h), (28, 30, 34), (58, 60, 68)
        )

        thumb: SimpleRgbImage | None = panel.get("thumb")  # type: ignore[assignment]
        crop: SimpleRgbImage | None = panel.get("crop")  # type: ignore[assignment]
        label = str(panel["label"])
        metrics: MetricsLike | None = panel.get("metrics")  # type: ignore[assignment]
        error_text = panel.get("error")

        if thumb is not None:
            fitted = thumb.contain(card_w, thumb_h)
            tx = x + (card_w - fitted.width) // 2
            ty = y + (thumb_h - fitted.height) // 2
            canvas.paste(fitted, (tx, ty))
        else:
            msg = str(error_text or "unavailable")[:46]
            canvas.draw_text(
                (x + 12, y + thumb_h // 2 - 4), msg, (235, 110, 110), scale=1
            )

        crop_y = y + thumb_h + 2
        canvas.fill_rect(
            (x, crop_y, x + card_w - 1, crop_y + crop_height - 1), (15, 16, 18)
        )
        if crop is not None:
            canvas.paste(crop, (x, crop_y))
            canvas.fill_rect(
                (x + 4, crop_y + 4, x + 4 + badge_w, crop_y + 4 + badge_h), (0, 0, 0)
            )
            canvas.draw_text((x + 9, crop_y + 8), badge_text, (215, 192, 130), scale=1)

        cap_y = crop_y + crop_height + 6
        has_warn = bool(metrics and metrics.warnings) or bool(error_text)
        label_color = (248, 176, 86) if has_warn else (238, 234, 224)
        canvas.draw_text((x + 8, cap_y), label, label_color, scale=1)
        if metrics is not None:
            stat_line = (
                f"L:{metrics.mean_luma:5.1f}  S:{metrics.shadow_clip_pct:.1f}% "
                f"H:{metrics.highlight_clip_pct:.1f}%  M:{metrics.magenta_spike_pct:.2f}% "
                f"R/G:{metrics.skin_rg_ratio:.2f}"
            )
            canvas.draw_text((x + 8, cap_y + 18), stat_line, (165, 170, 178), scale=1)
        elif error_text:
            canvas.draw_text(
                (x + 8, cap_y + 18), str(error_text)[:52], (235, 110, 110), scale=1
            )

    canvas.save_jpeg(out_path, quality=92, subsampling_444=True)


def render_contact_sheet(
    *,
    out_path: Path,
    title: str,
    subtitle: str,
    panels: list[dict[str, object]],
    thumb_width: int,
    crop_height: int,
) -> None:
    """Renders a darkroom-styled multi-stock contact sheet JPEG with 1:1 crop strips."""
    if Image is None:
        _render_contact_sheet_simple(
            out_path=out_path,
            title=title,
            subtitle=subtitle,
            panels=panels,
            thumb_width=thumb_width,
            crop_height=crop_height,
        )
        return

    cols = 5 if len(panels) >= 5 else max(1, len(panels))
    rows = (len(panels) + cols - 1) // cols
    pad = 14
    header_h = 68
    thumb_h = max(180, int(thumb_width * 0.72))
    caption_h = 46
    card_w = thumb_width
    card_h = thumb_h + crop_height + caption_h + 6
    canvas_w = pad + cols * (card_w + pad)
    canvas_h = header_h + pad + rows * (card_h + pad)

    canvas = Image.new("RGB", (canvas_w, canvas_h), (18, 19, 22))
    draw = ImageDraw.Draw(canvas)
    f_title = _load_ui_font(20)
    f_sub = _load_ui_font(12)
    f_card = _load_ui_font(13)
    f_meta = _load_ui_font(11)

    draw.text((pad, 14), title, fill=(242, 238, 230), font=f_title)
    draw.text((pad, 42), subtitle, fill=(166, 170, 178), font=f_sub)

    badge_text = "1:1 CROP"
    bb = draw.textbbox((0, 0), badge_text, font=f_meta)
    badge_w = (bb[2] - bb[0]) + 10
    badge_h = (bb[3] - bb[1]) + 6

    for idx, panel in enumerate(panels):
        col = idx % cols
        row = idx // cols
        x = pad + col * (card_w + pad)
        y = header_h + pad + row * (card_h + pad)
        draw.rectangle(
            (x - 1, y - 1, x + card_w, y + card_h),
            fill=(28, 30, 34),
            outline=(58, 60, 68),
        )

        thumb: Image.Image | None = panel.get("thumb")  # type: ignore[assignment]
        crop: Image.Image | None = panel.get("crop")  # type: ignore[assignment]
        label = str(panel["label"])
        metrics: MetricsLike | None = panel.get("metrics")  # type: ignore[assignment]
        error_text = panel.get("error")

        if thumb is not None:
            fitted = ImageOps.contain(
                thumb, (card_w, thumb_h), Image.Resampling.LANCZOS
            )
            tx = x + (card_w - fitted.width) // 2
            ty = y + (thumb_h - fitted.height) // 2
            canvas.paste(fitted, (tx, ty))
        else:
            msg = str(error_text or "unavailable")[:46]
            draw.text(
                (x + 12, y + thumb_h // 2 - 8), msg, fill=(235, 110, 110), font=f_meta
            )

        crop_y = y + thumb_h + 2
        draw.rectangle((x, crop_y, x + card_w, crop_y + crop_height), fill=(15, 16, 18))
        if crop is not None:
            canvas.paste(crop, (x, crop_y))
            draw.rectangle(
                (x + 4, crop_y + 4, x + 4 + badge_w, crop_y + 4 + badge_h),
                fill=(0, 0, 0),
            )
            draw.text(
                (x + 9, crop_y + 6), badge_text, fill=(215, 192, 130), font=f_meta
            )

        cap_y = crop_y + crop_height + 4
        has_warn = bool(metrics and metrics.warnings) or bool(error_text)
        label_color = (248, 176, 86) if has_warn else (238, 234, 224)
        draw.text((x + 8, cap_y + 2), label, fill=label_color, font=f_card)
        if metrics is not None:
            stat_line = (
                f"L:{metrics.mean_luma:5.1f}  S:{metrics.shadow_clip_pct:.1f}% "
                f"H:{metrics.highlight_clip_pct:.1f}%  M:{metrics.magenta_spike_pct:.2f}% "
                f"R/G:{metrics.skin_rg_ratio:.2f}"
            )
            draw.text((x + 8, cap_y + 22), stat_line, fill=(165, 170, 178), font=f_meta)
        elif error_text:
            draw.text(
                (x + 8, cap_y + 22),
                str(error_text)[:52],
                fill=(235, 110, 110),
                font=f_meta,
            )

    canvas.save(out_path, format="JPEG", quality=92, subsampling=0)


def _render_entry_card(
    entry: dict[str, object], stocks: list[str]
) -> tuple[str, str, int, int]:
    stem = str(entry["stem"])
    title = html.escape(str(entry["title"]), quote=True)
    tier = str(entry["tier"])
    category = str(entry["category"])
    lic = html.escape(str(entry["license"]), quote=True)
    author = html.escape(str(entry["author"]), quote=True)
    scene = html.escape(str(entry["scene"]), quote=True)
    source_url = html.escape(str(entry["source_url"]), quote=True)
    license_url = html.escape(str(entry["license_url"]), quote=True)
    sheet_rel = html.escape(str(entry["sheet_rel"]), quote=True)
    size_mb = float(entry["size_mb"])  # type: ignore[arg-type]
    renders: dict[str, dict[str, object]] = entry["renders"]  # type: ignore[assignment]

    entry_warns = sum(len(r.get("warnings", [])) for r in renders.values())  # type: ignore[arg-type]
    entry_errs = sum(1 for r in renders.values() if r.get("error"))

    rows_html: list[str] = []
    btn_html: list[str] = []
    default_img = ""
    for key in ["embedded-ref", *stocks]:
        info = renders.get(key)
        if not info:
            continue
        disp = html.escape(STOCK_DISPLAY_NAMES.get(key, key), quote=True)
        preview_rel = info.get("preview_rel")
        err = info.get("error")
        m = info.get("metrics")
        if preview_rel and not default_img:
            default_img = html.escape(str(preview_rel), quote=True)
        if preview_rel:
            p_esc = html.escape(str(preview_rel), quote=True)
            is_active = key == "standard" or (
                not renders.get("standard") and p_esc == default_img
            )
            if key == "standard":
                default_img = p_esc
            cls = " active" if is_active else ""
            btn_html.append(
                f'<button type="button" class="stock-btn{cls}" '
                f'data-card="{html.escape(stem, quote=True)}" data-src="{p_esc}">{disp}</button>'
            )
        if err:
            rows_html.append(
                f'<tr class="row-err"><td>{disp}</td>'
                f'<td colspan="8">{html.escape(str(err), quote=True)}</td></tr>'
            )
        elif isinstance(m, dict):
            warns = [str(w) for w in m.get("warnings", [])]
            warn_badge = (
                f'<span class="badge warn">{html.escape(", ".join(warns), quote=True)}</span>'
                if warns
                else '<span class="badge ok">OK</span>'
            )
            rows_html.append(
                f"<tr><td>{disp}</td><td>{m['mean_luma']:.1f}</td>"
                f"<td>{m['mean_r']:.0f}/{m['mean_g']:.0f}/{m['mean_b']:.0f}</td>"
                f"<td>{m['shadow_clip_pct']:.2f}%</td><td>{m['highlight_clip_pct']:.2f}%</td>"
                f"<td>{m['red_only_clip_pct']:.2f}%</td><td>{m['magenta_spike_pct']:.3f}%</td>"
                f"<td>{m['skin_rg_ratio']:.2f} / {m['skin_gb_ratio']:.2f}</td>"
                f"<td>{m['elapsed_ms']}ms {warn_badge}</td></tr>"
            )

    flag_filter = "warn" if (entry_warns or entry_errs) else "ok"
    badge_tier = html.escape(tier.upper(), quote=True)
    src_link = (
        f' &middot; <a href="{source_url}" target="_blank" rel="noopener">source</a>'
        if source_url.startswith("https://")
        else ""
    )
    switcher = (
        f'<details class="ab-box"><summary>Interactive stock switcher ({len(btn_html)} views)</summary>'
        f'<div class="btn-bar">{"".join(btn_html)}</div>'
        f'<img id="stage-{html.escape(stem, quote=True)}" class="stage-img" '
        f'src="{default_img}" loading="lazy" alt="Preview"></details>'
        if btn_html
        else ""
    )
    card = (
        f'<section class="card" data-tier="{html.escape(tier, quote=True)}" '
        f'data-category="{html.escape(category, quote=True)}" data-status="{flag_filter}">'
        f'<div class="card-head"><div><h2>{title}</h2><p class="sub">{scene} &middot; '
        f'{size_mb:.1f} MB &middot; <span class="pill">{badge_tier}</span> '
        f'<span class="pill">{lic}</span></p></div>'
        f'<div class="credit">Credit: {author}{src_link}</div></div>'
        f'<div class="sheet-wrap"><a href="{sheet_rel}" target="_blank" rel="noopener">'
        f'<img src="{sheet_rel}" loading="lazy" alt="Contact sheet for {title}"></a></div>'
        f"{switcher}"
        f'<details class="tbl-box"><summary>Metrics table ({entry_warns} warn, {entry_errs} err)</summary>'
        f"<table><thead><tr><th>Stock</th><th>Luma</th><th>Mean RGB</th><th>Shadow&le;2</th>"
        f"<th>Hi&ge;253</th><th>R-only Clip</th><th>Magenta</th>"
        f"<th>Skin R:G / G:B</th><th>Status</th></tr></thead>"
        f"<tbody>{''.join(rows_html)}</tbody></table></details></section>"
    )
    src_cell = (
        f'<td><a href="{source_url}" target="_blank" rel="noopener">{source_url}</a></td>'
        if source_url.startswith("https://")
        else f"<td>{source_url}</td>"
    )
    orig_name = html.escape(
        str(entry.get("original_filename", entry["filename"])), quote=True
    )
    attr_note = html.escape(str(entry.get("attribution", "")), quote=True)
    attr_row = (
        f"<tr><td>{html.escape(str(entry['filename']), quote=True)}<br><small>{orig_name}</small></td>"
        f"<td>{badge_tier}</td>"
        f'<td><a href="{license_url}" target="_blank" rel="noopener">{lic}</a></td>'
        f"<td>{author}</td><td>{attr_note}</td>{src_cell}</tr>"
    )
    return (card, attr_row, entry_warns, entry_errs)


def build_html_report(report_dir: Path, report_data: dict[str, object]) -> Path:
    """Writes a self-contained darkroom HTML viewer with properly escaped content."""
    entries: list[dict[str, object]] = report_data["entries"]  # type: ignore[assignment]
    stocks: list[str] = report_data["stocks"]  # type: ignore[assignment]
    generated_at = html.escape(str(report_data["generated_at"]), quote=True)

    cards_html: list[str] = []
    attr_rows: list[str] = []
    total_warnings = 0
    total_errors = 0
    warn_card_count = 0
    for entry in entries:
        card, attr_row, warns, errs = _render_entry_card(entry, stocks)
        cards_html.append(card)
        attr_rows.append(attr_row)
        total_warnings += warns
        total_errors += errs
        if warns or errs:
            warn_card_count += 1

    doc = f"""<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Filmic RAW Corpus Inspection Report</title>
<style>
  :root {{ color-scheme: dark; --bg: #111215; --card: #191b20; --line: #2d3038;
    --ink: #ece8de; --muted: #9da3ae; --accent: #d8b56c; --err: #d65555; }}
  body {{ margin: 0; padding: 24px; background: var(--bg); color: var(--ink);
    font: 14px/1.45 -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif; }}
  h1 {{ margin: 0 0 6px; font-size: 22px; }}
  .sub {{ color: var(--muted); margin: 2px 0 0; font-size: 12.5px; }}
  .topbar {{ border-bottom: 1px solid var(--line); padding-bottom: 12px; margin-bottom: 18px; }}
  .filters, .btn-bar {{ display: flex; flex-wrap: wrap; gap: 8px; margin-bottom: 14px; }}
  .f-btn, .stock-btn {{ background: #23262d; color: var(--ink); border: 1px solid var(--line);
    padding: 6px 12px; border-radius: 6px; cursor: pointer; font-size: 12px; }}
  .f-btn.active, .stock-btn.active {{ border-color: var(--accent); color: var(--accent); }}
  .card {{ background: var(--card); border: 1px solid var(--line); border-radius: 10px;
    padding: 16px; margin-bottom: 22px; }}
  .card.hidden {{ display: none; }}
  .card-head {{ display: flex; justify-content: space-between; gap: 12px; flex-wrap: wrap;
    margin-bottom: 10px; }}
  .card-head h2 {{ margin: 0; font-size: 17px; }}
  .credit {{ color: var(--muted); font-size: 12px; }}
  .credit a, table a {{ color: var(--accent); text-decoration: none; }}
  .pill {{ display: inline-block; padding: 1px 6px; border-radius: 4px; font-size: 11px;
    border: 1px solid var(--line); color: var(--accent); }}
  .sheet-wrap img {{ width: 100%; height: auto; border-radius: 6px; display: block;
    border: 1px solid var(--line); }}
  details {{ margin-top: 10px; }}
  summary {{ cursor: pointer; color: var(--accent); font-size: 12.5px; user-select: none; }}
  .stage-img {{ max-width: 100%; max-height: 75vh; border-radius: 6px; border: 1px solid var(--line); }}
  table {{ width: 100%; border-collapse: collapse; margin-top: 8px; font-size: 12px; }}
  th, td {{ padding: 6px 8px; text-align: left; border-bottom: 1px solid var(--line); }}
  th {{ color: var(--muted); font-weight: 600; }}
  .row-err td {{ color: var(--err); }}
  .badge {{ padding: 1px 6px; border-radius: 4px; font-size: 11px; font-weight: 600; }}
  .badge.ok {{ background: #1e3326; color: #7be0a7; }}
  .badge.warn {{ background: #3b2d17; color: #f6c46d; }}
</style></head><body>
<header class="topbar"><h1>Filmic Real-World RAW Corpus Report</h1>
<p class="sub">Generated {generated_at} &middot; {len(entries)} RAW files &middot; {len(stocks)} film stocks &middot; {total_warnings} warnings &middot; {total_errors} errors</p>
</header>
<div class="filters">
  <button type="button" class="f-btn active" data-filter="all">All ({len(entries)})</button>
  <button type="button" class="f-btn" data-filter="portrait">Portraits / Skin</button>
  <button type="button" class="f-btn" data-filter="cc0">CC0 Cameras</button>
  <button type="button" class="f-btn" data-filter="local">Local Captures</button>
  <button type="button" class="f-btn" data-filter="warn">Warnings ({warn_card_count})</button>
</div>
{"".join(cards_html)}
<section class="card"><h2>Attribution &amp; Licensing</h2>
<table><thead><tr><th>File / Original</th><th>Tier</th><th>License</th><th>Author</th><th>Attribution Notice</th><th>Source</th></tr></thead>
<tbody>{"".join(attr_rows)}</tbody></table></section>
<script>
document.querySelectorAll('.f-btn').forEach(b=>b.addEventListener('click',()=>{{
  document.querySelectorAll('.f-btn').forEach(x=>x.classList.remove('active'));
  b.classList.add('active'); const m=b.dataset.filter;
  document.querySelectorAll('section.card[data-tier]').forEach(c=>{{
    c.classList.toggle('hidden',!(m==='all'||(m==='warn'&&c.dataset.status==='warn')||c.dataset.tier===m));
  }});
}}));
document.querySelectorAll('.stock-btn').forEach(b=>b.addEventListener('click',()=>{{
  const img=document.getElementById('stage-'+b.dataset.card); if(img) img.src=b.dataset.src;
  b.parentElement.querySelectorAll('.stock-btn').forEach(x=>x.classList.remove('active'));
  b.classList.add('active');
}}));
</script></body></html>
"""
    out_path = report_dir / "index.html"
    out_path.write_text(doc, encoding="utf-8")
    return out_path
