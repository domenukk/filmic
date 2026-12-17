"""Derived app-icon rasters for Filmic. Invoked by generate_app_icons.sh; not meant to run alone.

  prepare  <tmp>   Write the source PNGs flutter_launcher_icons consumes (assets/icons/*.png).
  finalize <tmp>   After flutter_launcher_icons: Android 12+ splash icons, ic_launcher_round
                   drawables & mipmaps, and web maskable icons.

<tmp> must contain master.png, background.png, foreground.png, and round_foreground.png rasterized at HI px.
"""
import json
import pathlib
import sys

import numpy as np
from PIL import Image, ImageChops, ImageDraw, ImageEnhance, ImageFilter, ImageOps

APP = pathlib.Path(__file__).resolve().parents[2]
ICONS = APP / "assets" / "icons"
IOS_APPICON = APP / "ios" / "Runner" / "Assets.xcassets" / "AppIcon.appiconset"
RES = APP / "android" / "app" / "src" / "main" / "res"
WEB = APP / "web" / "icons"

HI = 2048
LANCZOS = Image.Resampling.LANCZOS


def superellipse_mask(size, n=5.0, ss=2):
    """Continuous-corner squircle (|x|^n + |y|^n <= 1), close to Apple's icon outline."""
    big = size * ss
    half = (big - 1) / 2
    mask = Image.new("L", (big, big), 0)
    draw = ImageDraw.Draw(mask)
    for y in range(big):
        ny = abs((y - half) / half) ** n
        if ny > 1:
            continue
        ext = (1 - ny) ** (1 / n) * half
        draw.line((round(half - ext), y, round(half + ext), y), fill=255)
    return mask.resize((size, size), LANCZOS)


def circle_mask(size, diameter=None, ss=4):
    if diameter is None:
        diameter = size
    big = Image.new("L", (size * ss, size * ss), 0)
    o = (size - diameter) / 2 * ss
    ImageDraw.Draw(big).ellipse((o, o, o + diameter * ss - 1, o + diameter * ss - 1), fill=255)
    return big.resize((size, size), LANCZOS)


def apply_mask(img, mask):
    out = img.copy()
    out.putalpha(ImageChops.multiply(img.getchannel("A"), mask))
    return out


def composite(tmp, fg_name="foreground.png"):
    bg = Image.open(tmp / "background.png").convert("RGBA")
    bg.alpha_composite(Image.open(tmp / fg_name).convert("RGBA"))
    return bg  # full 108dp adaptive canvas at HI px


def macos_icon(master):
    """Apple macOS grid: 824px continuous-corner body centred on a 1024 canvas, soft drop shadow."""
    canvas, body = 1024 * 2, 824 * 2
    art = apply_mask(master.resize((body, body), LANCZOS), superellipse_mask(body))
    shadow = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    silhouette = Image.new("RGBA", (body, body), (0, 0, 0, 255))
    silhouette.putalpha(ImageChops.multiply(art.getchannel("A"), Image.new("L", (body, body), 77)))
    off = (canvas - body) // 2
    shadow.alpha_composite(silhouette, (off, off + 24))
    shadow = shadow.filter(ImageFilter.GaussianBlur(28))
    shadow.alpha_composite(art, (off, off))
    return shadow.resize((1024, 1024), LANCZOS)


def compute_silver_grayscale(img_rgba):
    """Balanced studio silver-halide monochrome conversion.

    Uses an orthochromatic-leaning channel mix (`0.18 R + 0.44 G + 0.38 B`) plus
    smooth filmic toe/shoulder shaping instead of hard linear contrast clipping:
      - Keeps the warm amber-gold sky in rich mid-gray tones (~115–155) so the
        shutter release cap and brushed titanium top plate never clip white-on-white.
      - Preserves blue/emerald multi-coated lens reflections and curved glass
        meniscus highlights instead of crushing the lens cavity to flat black.
    """
    arr = np.array(img_rgba.convert("RGBA"), dtype=np.float32) / 255.0
    r, g, b = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2]

    # Balanced studio monochrome weights: preserves distinct tonal steps across
    # all five heritage sky stripes (cream-gold -> marigold -> tangerine ->
    # crimson -> ruby), keeps neutral silver top plate luminous, and retains
    # cyan/emerald optical lens reflections without crushing the cavity.
    bw = 0.22 * r + 0.44 * g + 0.34 * b

    # Mild warm-yellow highlight restraint so the leftmost cream-gold band
    # stays cleanly darker than the brushed silver top plate and shutter button.
    warm_chroma = np.clip(np.minimum(r, g) - b, 0.0, 1.0)
    bw = np.clip(bw - 0.11 * warm_chroma, 0.0, 1.0)

    # Smooth filmic S-curve (preserves highlight detail and optical glass sheen
    # with zero harsh 0/255 blowout).
    curved = bw * bw * (3.0 - 2.0 * bw)
    toned = np.clip(0.55 * bw + 0.45 * curved, 0.0, 1.0)

    im = Image.fromarray(np.round(toned * 255.0).astype(np.uint8))
    return ImageEnhance.Sharpness(im).enhance(1.25)


def prepare(tmp):
    # Derive the squircle master from the grounded full-bleed adaptive composite (matching One UI)
    adaptive_comp = composite(tmp, "foreground.png")
    v_side = round(HI * 72 / 108)
    o = (HI - v_side) // 2
    master = adaptive_comp.crop((o, o, o + v_side, o + v_side))

    # iOS masks the icon itself and rejects alpha, so it gets the full-bleed square.
    master.resize((1024, 1024), LANCZOS).save(ICONS / "filmic_app_icon.png")
    # Pre-shaped variant for surfaces that show the bitmap verbatim (legacy Android, Windows, web).
    rounded = apply_mask(master, superellipse_mask(master.width))
    rounded.resize((1024, 1024), LANCZOS).save(ICONS / "filmic_app_icon_rounded.png")
    macos_icon(master).save(ICONS / "filmic_app_icon_macos.png")

    # Save approved Silver Panchromatic high-contrast grayscale companion icons
    bw_full = compute_silver_grayscale(adaptive_comp)
    bw_master = bw_full.crop((o, o, o + v_side, o + v_side)).resize((1024, 1024), LANCZOS)
    bw_master.save(ICONS / "filmic_app_icon_grayscale.png")
    apply_mask(bw_master.convert("RGBA"), superellipse_mask(1024)).save(ICONS / "filmic_app_icon_grayscale_rounded.png")
    apply_mask(bw_master.convert("RGBA"), circle_mask(1024)).save(ICONS / "filmic_app_icon_grayscale_round.png")
    
    for name in ("background", "foreground", "round_foreground"):
        src_file = tmp / f"{name}.png"
        if src_file.exists():
            Image.open(src_file).convert("RGBA").resize((1024, 1024), LANCZOS).save(
                ICONS / f"filmic_app_icon_{name}.png")



def finalize(tmp):
    full_round = composite(tmp, "round_foreground.png")
    full_squircle = composite(tmp, "foreground.png")

    # Visible 72dp viewport inside the 108dp canvas (matching One UI, iOS, and Round C)
    v_side = round(HI * 72 / 108)
    o = (HI - v_side) // 2
    visible_round = full_round.crop((o, o, o + v_side, o + v_side))

    # Android 12+ splash (no icon background): 288dp canvas, visible inside a 192dp circle.
    for bucket, px in {"mdpi": 288, "hdpi": 432, "xhdpi": 576, "xxhdpi": 864, "xxxhdpi": 1152}.items():
        icon = full_round.resize((px, px), LANCZOS)
        apply_mask(icon, circle_mask(px, px * 192 / 288)).save(RES / f"drawable-{bucket}" / "splash_icon.png")

    # Generate ic_launcher_round resources for Android round launchers (Google Pixel):
    # 1. Foreground layer in drawable-<bucket>/ic_launcher_round_foreground.png
    round_fg_img = Image.open(tmp / "round_foreground.png").convert("RGBA")
    for bucket, dp_px in {"mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432}.items():
        drawable_dir = RES / f"drawable-{bucket}"
        drawable_dir.mkdir(parents=True, exist_ok=True)
        round_fg_img.resize((dp_px, dp_px), LANCZOS).save(drawable_dir / "ic_launcher_round_foreground.png")
    # 2. Material You Monochrome / Themed icons (Android 13+):
    # Using the approved Silver Panchromatic high-contrast photographic camera artwork:
    bw_full = compute_silver_grayscale(full_squircle)
    bw_arr = np.array(bw_full).astype(np.float32)

    # Light mode monochrome drawable (drawable-<bucket>/ic_launcher_monochrome.png):
    # Dark camera elements (leatherette, lens aperture) have high alpha to receive dark theme tint.
    # Highlights and sky have low alpha to reveal the light theme container.
    mono_light = Image.new("RGBA", (HI, HI), (255, 255, 255, 0))
    alpha_light = Image.fromarray(np.clip(255.0 - bw_arr, 0, 255).astype(np.uint8))
    mono_light.putalpha(alpha_light)
    mono_light.resize((1024, 1024), LANCZOS).save(ICONS / "filmic_app_icon_monochrome.png")

    for bucket, dp_px in {"mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432}.items():
        drawable_dir = RES / f"drawable-{bucket}"
        drawable_dir.mkdir(parents=True, exist_ok=True)
        mono_light.resize((dp_px, dp_px), LANCZOS).save(drawable_dir / "ic_launcher_monochrome.png")

    # Dark mode monochrome drawable (drawable-night-<bucket>/ic_launcher_monochrome.png):
    # Bright camera elements (satin plate, dial knurls, lens rim) have high alpha to receive bright theme tint.
    # Dark camera elements (leatherette, lens aperture) have low alpha to blend into the dark theme container.
    mono_dark = Image.new("RGBA", (HI, HI), (255, 255, 255, 0))
    alpha_dark = Image.fromarray(np.clip(bw_arr, 0, 255).astype(np.uint8))
    mono_dark.putalpha(alpha_dark)

    for bucket, dp_px in {"mdpi": 108, "hdpi": 162, "xhdpi": 216, "xxhdpi": 324, "xxxhdpi": 432}.items():
        drawable_night_dir = RES / f"drawable-night-{bucket}"
        drawable_night_dir.mkdir(parents=True, exist_ok=True)
        mono_dark.resize((dp_px, dp_px), LANCZOS).save(drawable_night_dir / "ic_launcher_monochrome.png")

    # 3. Pre-shaped circular mipmaps for legacy round launchers: mipmap-<bucket>/ic_launcher_round.png
    for bucket, px in {"mdpi": 48, "hdpi": 72, "xhdpi": 96, "xxhdpi": 144, "xxxhdpi": 192}.items():
        mipmap_dir = RES / f"mipmap-{bucket}"
        mipmap_dir.mkdir(parents=True, exist_ok=True)
        circ_icon = visible_round.resize((px, px), LANCZOS)
        apply_mask(circ_icon, circle_mask(px)).save(mipmap_dir / "ic_launcher_round.png")

    # 4. XML adaptive icon definitions with monochrome support:
    anydpi_dir = RES / "mipmap-anydpi-v26"
    anydpi_dir.mkdir(parents=True, exist_ok=True)

    std_xml = """<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
  <background android:drawable="@drawable/ic_launcher_background"/>
  <foreground>
      <inset
          android:drawable="@drawable/ic_launcher_foreground"
          android:inset="0%" />
  </foreground>
  <monochrome android:drawable="@drawable/ic_launcher_monochrome"/>
</adaptive-icon>
"""
    (anydpi_dir / "ic_launcher.xml").write_text(std_xml)

    round_xml = """<?xml version="1.0" encoding="utf-8"?>
<adaptive-icon xmlns:android="http://schemas.android.com/apk/res/android">
  <background android:drawable="@drawable/ic_launcher_background"/>
  <foreground>
      <inset
          android:drawable="@drawable/ic_launcher_round_foreground"
          android:inset="0%" />
  </foreground>
  <monochrome android:drawable="@drawable/ic_launcher_monochrome"/>
</adaptive-icon>
"""
    (anydpi_dir / "ic_launcher_round.xml").write_text(round_xml)

    # Web maskable: safe zone is centred circle radius 40%.
    side = round(HI * 82.5 / 108)
    o_web = (HI - side) // 2
    maskable = full_round.crop((o_web, o_web, o_web + side, o_web + side))
    for px in (192, 512):
        maskable.resize((px, px), LANCZOS).save(WEB / f"Icon-maskable-{px}.png")

    # iOS 18+ universal AppIcon set (Any, Dark, and Tinted grayscale).
    # Opaque RGB PNGs satisfy App Store Connect's no-alpha requirement and allow
    # actool to synthesize all iOS 15+ sizes plus iOS 18+ tinted icons cleanly.
    IOS_APPICON.mkdir(parents=True, exist_ok=True)
    keep_ios_pngs = {"Icon-App-1024x1024@1x.png", "Icon-App-1024x1024-Tinted.png"}
    for stale_png in IOS_APPICON.glob("*.png"):
        if stale_png.name not in keep_ios_pngs:
            stale_png.unlink()
    tinted_rgb = Image.open(ICONS / "filmic_app_icon_grayscale.png").convert("RGB")
    tinted_rgb.resize((1024, 1024), LANCZOS).save(
        IOS_APPICON / "Icon-App-1024x1024-Tinted.png"
    )
    ios_contents = {
        "images": [
            {
                "filename": "Icon-App-1024x1024@1x.png",
                "idiom": "universal",
                "platform": "ios",
                "size": "1024x1024",
            },
            {
                "appearances": [{"appearance": "luminosity", "value": "dark"}],
                "filename": "Icon-App-1024x1024@1x.png",
                "idiom": "universal",
                "platform": "ios",
                "size": "1024x1024",
            },
            {
                "appearances": [{"appearance": "luminosity", "value": "tinted"}],
                "filename": "Icon-App-1024x1024-Tinted.png",
                "idiom": "universal",
                "platform": "ios",
                "size": "1024x1024",
            },
        ],
        "info": {"author": "xcode", "version": 1},
    }
    (IOS_APPICON / "Contents.json").write_text(
        json.dumps(ios_contents, indent=2) + "\n"
    )


if __name__ == "__main__":
    cmd, tmp = sys.argv[1], pathlib.Path(sys.argv[2])
    {"prepare": prepare, "finalize": finalize}[cmd](tmp)
    print(f"app icons: {cmd} done")
