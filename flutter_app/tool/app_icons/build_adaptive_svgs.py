"""Derive Android adaptive background, foreground, and round-foreground SVGs from the pristine filmic_app_icon.svg.

Does NOT modify filmic_app_icon.svg.
Geometry:
  - 496-unit visible 72dp viewport centered vertically so the oversized lens,
    F medallion, rangefinder window, and low-profile top dials all sit with
    generous clearance inside Pixel circles, One UI squircles, and iOS masks.
  - Full-bleed mask-agnostic layers (no hardcoded circular bezel rings) so
    Android launcher parallax and non-circular masks stay clean.
"""
import pathlib
import re

ICONS = pathlib.Path(__file__).resolve().parents[2] / "assets" / "icons"
SRC = ICONS / "filmic_app_icon.svg"
OUT = str(ICONS) + "/"

lines = open(SRC).read().splitlines()

def block(start_marker, end_marker):
    s = next(i for i, l in enumerate(lines) if start_marker in l)
    e = next(i for i, l in enumerate(lines) if end_marker in l and i > s)
    return "\n".join(lines[s:e])

# Geometry: 496 units visible 72dp viewport, shifted by dy=16 to balance top
# crown clearance and grounded baseplate inside circular & squircle masks.
V_UNITS = 496.0
DY = 16.0
circle_cx = 256.0
circle_cy = 266.0 - DY
r_vis = V_UNITS / 2.0

k = 72.0 / V_UNITS              # dp per unit (~0.15126)
W = 108.0 / k                   # 714.0 units (full adaptive canvas)
V = 72.0 / k                    # 476.0 units (visible viewport)
x0 = circle_cx - W / 2.0
y0 = circle_cy - W / 2.0
vx0 = circle_cx - V / 2.0
vx1 = circle_cx + V / 2.0
VIEWBOX = f"{x0:.2f} {y0:.2f} {W:.2f} {W:.2f}"

X0, X1 = x0 - 20, x0 + W + 20
Y0, Y1 = y0 - 20, y0 + W + 20

defs = block("<defs>", "</defs>") + "\n"
defs = re.sub(r"\s*<clipPath id=\"canvasClip\">.*?</clipPath>", "", defs, flags=re.S)

S = 0.828125  # slope of the heritage stripes (dx/dy)

def stripe_x(x_top, y):
    return x_top - S * y

def pt(x, y):
    return f"{x:.1f},{y:.1f}"

gold = " ".join([pt(stripe_x(200, Y0), Y0), pt(stripe_x(296, Y0), Y0),
                 pt(stripe_x(296, Y1), Y1), pt(stripe_x(200, Y1), Y1)])
amber = " ".join([pt(stripe_x(296, Y0), Y0), pt(stripe_x(388, Y0), Y0),
                  pt(stripe_x(388, Y1), Y1), pt(stripe_x(296, Y1), Y1)])
crimson = " ".join([pt(stripe_x(388, Y0), Y0), pt(stripe_x(492, Y0), Y0),
                    pt(stripe_x(492, Y1), Y1), pt(stripe_x(388, Y1), Y1)])
ruby = " ".join([pt(stripe_x(492, Y0), Y0), pt(X1, Y0), pt(X1, Y1), pt(stripe_x(492, Y1), Y1)])

def clone(src_id, new_id, tag, attrs):
    m = re.search(rf'<(linear|radial)Gradient id="{src_id}"[^>]*>(.*?)</\1Gradient>', defs, flags=re.S)
    assert m, src_id
    return f'    <{tag} id="{new_id}" gradientUnits="userSpaceOnUse" {attrs}>{m.group(2)}</{tag}>'

vx = f'x1="{vx0:.1f}" y1="0" x2="{vx1:.1f}" y2="0"'
adaptive_defs = "\n".join([
    "",
    "    <!-- Adaptive-layer gradients -->",
    clone("amberGoldSky", "skyA", "linearGradient", 'x1="0" y1="0" x2="512" y2="512"'),
    clone("warmSunGlow", "sunA", "radialGradient", 'cx="102.4" cy="61.4" r="368.6"'),
    clone("cinemaGoldStripe", "goldA", "linearGradient", 'x1="-224" y1="0" x2="296" y2="512"'),
    clone("cinemaAmberStripe", "amberA", "linearGradient", 'x1="-128" y1="0" x2="388" y2="512"'),
    clone("cinemaCrimsonStripe", "crimsonA", "linearGradient", 'x1="-36" y1="0" x2="492" y2="512"'),
    clone("cinemaRubyDeep", "rubyA", "linearGradient", 'x1="68" y1="0" x2="512" y2="512"'),
    clone("chassisSideContour", "contourA", "linearGradient", vx),
    clone("topPlateSatinLight", "satinA", "linearGradient", vx),
    clone("topPlateBevelMatte", "bevelA", "linearGradient", vx),
    clone("horizonGoldBand", "goldBandA", "linearGradient", vx),
    clone("horizonCrimsonBand", "crimsonBandA", "linearGradient", vx),
    clone(
        "backdropEdgeVignette",
        "vignetteA",
        "radialGradient",
        f'cx="{circle_cx:.1f}" cy="{circle_cy:.1f}" r="{V * 0.56:.1f}"',
    ),
    "  </defs>",
])

header = (f'<svg xmlns="http://www.w3.org/2000/svg" '
          f'viewBox="{VIEWBOX}" width="1024" height="1024">')

f = lambda v: f"{v:.1f}"

# Extract Section 2 (chassis) from master SVG and adapt horizontal spans
chassis = f"""  <g filter="url(#shadowChassisVertical)">
    <rect x="{f(X0)}" y="172" width="{f(X1 - X0)}" height="254" fill="url(#leatheretteGradient)"/>
    <rect x="{f(X0)}" y="172" width="{f(X1 - X0)}" height="254" fill="url(#knurlPattern)" fill-opacity="0.32"/>
    <rect x="{f(X0)}" y="172" width="{f(X1 - X0)}" height="254" fill="url(#contourA)"/>
    <line x1="66" y1="182" x2="66" y2="424" stroke="#0E0703" stroke-width="2" stroke-opacity="0.55"/>
    <line x1="68" y1="182" x2="68" y2="424" stroke="#FFFFFF" stroke-width="0.8" stroke-opacity="0.06"/>
    <line x1="446" y1="182" x2="446" y2="424" stroke="#0E0703" stroke-width="2" stroke-opacity="0.55"/>

    <path d="M {f(X0)} 424 L {f(X1)} 424 L {f(X1)} 450 L 520 450 C 468 450 448 460 416 460 L 96 460 C 64 460 44 450 -8 450 L {f(X0)} 450 Z"
          fill="url(#basePlateGradient)"/>
    <path d="M {f(X0)} 424 L {f(X1)} 424 L {f(X1)} 450 L 520 450 C 468 450 448 460 416 460 L 96 460 C 64 460 44 450 -8 450 L {f(X0)} 450 Z"
          fill="url(#contourA)" opacity="0.60"/>
    <line x1="{f(X0)}" y1="424" x2="{f(X1)}" y2="424" stroke="#0E1015" stroke-width="2.5"/>
    <line x1="{f(X0)}" y1="426" x2="{f(X1)}" y2="426" stroke="#FFFFFF" stroke-width="1" stroke-opacity="0.18"/>
    <line x1="48" y1="442" x2="464" y2="442" stroke="#1B1E26" stroke-width="2"/>
    <line x1="48" y1="444" x2="464" y2="444" stroke="#FFFFFF" stroke-width="0.8" stroke-opacity="0.12"/>
    <path d="M {f(X0)} 449.5 L -8 449.5 C 44 449.5 64 459.5 96 459.5 L 416 459.5 C 448 459.5 468 449.5 520 449.5 L {f(X1)} 449.5"
          fill="none" stroke="#14171F" stroke-width="2"/>

    <g filter="url(#shadowPlateDrop)">
      <path d="M {f(X0)} 76 L 56 76 C 72 76 82 66 100 66 L 412 66 C 430 66 440 76 456 76 L {f(X1)} 76 L {f(X1)} 170 L {f(X0)} 170 Z"
            fill="url(#topPlateGradient)"/>
      <path d="M {f(X0)} 76 L 56 76 C 72 76 82 66 100 66 L 412 66 C 430 66 440 76 456 76 L {f(X1)} 76 L {f(X1)} 170 L {f(X0)} 170 Z"
            fill="url(#satinA)"/>
      <path d="M {f(X0)} 77.5 L 56 77.5 C 72 77.5 82 67.5 100 67.5 L 412 67.5 C 430 67.5 440 77.5 456 77.5 L {f(X1)} 77.5"
            fill="none" stroke="url(#bevelA)" stroke-width="2"/>
      <line x1="66" y1="76" x2="66" y2="170" stroke="#5A6270" stroke-width="1" stroke-opacity="0.45"/>
      <line x1="446" y1="76" x2="446" y2="170" stroke="#5A6270" stroke-width="1" stroke-opacity="0.45"/>
    </g>

    <rect x="{f(X0)}" y="167.5" width="{f(X1 - X0)}" height="2.5" fill="#0B0C10"/>
    <rect x="{f(X0)}" y="170" width="{f(X1 - X0)}" height="5.8" fill="url(#goldBandA)"/>
    <rect x="{f(X0)}" y="175.8" width="{f(X1 - X0)}" height="5.2" fill="url(#crimsonBandA)"/>
    <rect x="{f(X0)}" y="181" width="{f(X1 - X0)}" height="2.2" fill="#090A0D"/>
    <line x1="{f(X0)}" y1="183.5" x2="{f(X1)}" y2="183.5" stroke="#FFFFFF" stroke-width="0.7" stroke-opacity="0.10"/>
  </g>"""

background = f"""{header}
  <!-- Android adaptive icon BACKGROUND layer (108dp canvas) -->
{defs}{adaptive_defs}
  <rect x="{f(X0)}" y="{f(Y0)}" width="{f(X1 - X0)}" height="{f(Y1 - Y0)}" fill="url(#skyA)"/>
  <rect x="{f(X0)}" y="{f(Y0)}" width="{f(X1 - X0)}" height="{f(Y1 - Y0)}" fill="url(#sunA)"/>
  <g opacity="0.94">
    <polygon points="{gold}" fill="url(#goldA)"/>
    <polygon points="{amber}" fill="url(#amberA)"/>
    <polygon points="{crimson}" fill="url(#crimsonA)"/>
    <polygon points="{ruby}" fill="url(#rubyA)" opacity="0.72"/>
  </g>
  <rect x="{f(X0)}" y="{f(Y0)}" width="{f(X1 - X0)}" height="{f(Y1 - Y0)}" fill="url(#contourA)" opacity="0.35"/>
  <rect x="{f(X0)}" y="{f(Y0)}" width="{f(X1 - X0)}" height="{f(Y1 - Y0)}" fill="url(#vignetteA)"/>
{chassis}
</svg>
"""

# Extract Sections 3, 4, 5 (dials, emblem, viewfinder, lens)
fg_body = block("<!-- ================= 3. TOP MECHANICAL DIALS", "</svg>").rstrip()
if fg_body.endswith("</g>\n  </g>"):
    fg_body = fg_body[:-7].rstrip()
elif fg_body.endswith("</g>"):
    fg_body = fg_body[:fg_body.rfind("</g>")].rstrip()

foreground = f"""{header}
  <!-- Android adaptive icon FOREGROUND layer (108dp canvas) -->
{defs}  </defs>
  <g>
{fg_body}
  </g>
</svg>
"""

round_foreground = f"""{header}
  <!-- Android adaptive icon ROUND FOREGROUND layer (108dp canvas) -->
{defs}  </defs>
  <g>
{fg_body}
  </g>
</svg>
"""

open(OUT + "filmic_app_icon_background.svg", "w").write(background)
open(OUT + "filmic_app_icon_foreground.svg", "w").write(foreground)
open(OUT + "filmic_app_icon_round_foreground.svg", "w").write(round_foreground)
print(f"k={k:.5f} dp/unit  viewBox={VIEWBOX}  visible x {vx0:.1f}..{vx1:.1f}")
print("Generated adaptive SVGs successfully!")

