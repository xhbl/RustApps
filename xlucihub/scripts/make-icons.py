#!/usr/bin/env python3
"""Generate every XLuciHub app icon from one full-bleed master PNG.

Adapted from xgview's scripts/make-icons.py, retargeted at a Tauri layout:

    Windows (.ico)          rounded corners - Windows draws the bitmap as-is
    Linux / desktop PNG     same rounded corners as Windows
    Windows Store logos     same rounded corners
    macOS (.icns/iconset)   artwork scaled into a margin, then clipped to a squircle
    Android legacy mipmap   rounded corners; shown below API 26
    Android adaptive fg     full-bleed and square: the launcher masks it, and a
                            corner drawn here would survive as a second curve
    Android adaptive bg     the master's own edge colour, so the two layers meet
                            without a seam

The master is authored once and full-bleed: a square that fills its canvas edge
to edge, with no rounded corners and no transparent margin. Corner radius, the
macOS margin and the squircle exponent are parameters (see --help), so the shape
is tuned without touching the artwork.

The sources are fixed, so a plain `python scripts/make-icons.py` regenerates
every icon:

    assets/logo-1024.png    1024x1024 (or larger) full-bleed square master

`--source` overrides the fixed path for a one-off run.

Requirements: Python 3 with Pillow (`pip install pillow`); numpy optional but
makes the macOS squircle exact.

    python scripts/make-icons.py
    python scripts/make-icons.py --corner-radius 0.2 --macos-margin 0.09
    python scripts/make-icons.py --source artwork/draft.png
"""

from __future__ import annotations

import argparse
import functools
import io
import struct
import sys
from dataclasses import dataclass
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw

try:
    import numpy as np
except ImportError:  # the macOS squircle falls back to a rounded rectangle
    np = None

APP_NAME = "xlucihub"

# Icon set the Tauri bundle config points at, plus the extra sizes the bundler
# looks for on Linux. Only `src-tauri/icons/` and the Android res tree are
# generated; the master below is the input.
DEFAULT_SOURCE = Path("assets") / "logo-1024.png"
ICON_DIR = Path("src-tauri") / "icons"
ANDROID_RES = Path("src-tauri") / "gen" / "android" / "app" / "src" / "main" / "res"

# Sizes are pixels.
WINDOWS_ICO_SIZES = (16, 24, 32, 48, 64, 128, 256)

# Desktop PNG set. These names are what tauri.conf.json and the bundlers expect.
DESKTOP_PNGS = {
    "32x32.png": 32,
    "64x64.png": 64,
    "128x128.png": 128,
    "128x128@2x.png": 256,
    "icon.png": 512,
}

# Windows Store / AppX tile logos. Unused by the MSI and NSIS targets, but
# `tauri icon` writes them and an AppX build would look for them.
STORE_LOGOS = {
    "Square30x30Logo.png": 30,
    "Square44x44Logo.png": 44,
    "Square71x71Logo.png": 71,
    "Square89x89Logo.png": 89,
    "Square107x107Logo.png": 107,
    "Square142x142Logo.png": 142,
    "Square150x150Logo.png": 150,
    "Square284x284Logo.png": 284,
    "Square310x310Logo.png": 310,
    "StoreLogo.png": 50,
}

# Icon Composer type code -> pixel size. The modern PNG-carrying codes are used
# throughout; the duplicated sizes are the 1x and 2x entries macOS registers
# under different logical scales, and both are expected.
MACOS_ICNS_ENTRIES = (
    ("ic11", 32),    # 16pt @2x
    ("ic12", 64),    # 32pt @2x
    ("ic07", 128),
    ("ic13", 256),   # 128pt @2x
    ("ic08", 256),
    ("ic14", 512),   # 256pt @2x
    ("ic09", 512),
    ("ic10", 1024),  # 512pt @2x
)

# The names `iconutil` expects in a .iconset directory, by pixel size.
MACOS_ICONSET = {
    16: ("icon_16x16.png",),
    32: ("icon_16x16@2x.png", "icon_32x32.png"),
    64: ("icon_32x32@2x.png",),
    128: ("icon_128x128.png",),
    256: ("icon_128x128@2x.png", "icon_256x256.png"),
    512: ("icon_256x256@2x.png", "icon_512x512.png"),
    1024: ("icon_512x512@2x.png",),
}

# density -> (legacy launcher px, adaptive foreground canvas px). The adaptive
# canvas is 108dp; the visible artwork is only the middle 72dp of it.
ANDROID_DENSITIES = {
    "mdpi": (48, 108),
    "hdpi": (72, 162),
    "xhdpi": (96, 216),
    "xxhdpi": (144, 288),
    "xxxhdpi": (192, 432),
}
ADAPTIVE_CONTENT_RATIO = 72 / 108

# The in-app toolbar shows the same mark at 36 CSS px; 144 covers a 4x screen,
# and the toolbar clips it to its own rounded square.
UI_LOGO = Path("src") / "assets" / "logo.png"
UI_LOGO_SIZE = 144

# iOS hands the artwork to the OS, which applies its own mask, so these stay
# full-bleed and opaque - no corner of our own and no transparency, which the
# App Store rejects. The duplicated names are the entries Xcode registers twice.
IOS_ICONS = {
    "AppIcon-20x20@1x.png": 20,
    "AppIcon-20x20@2x.png": 40,
    "AppIcon-20x20@2x-1.png": 40,
    "AppIcon-20x20@3x.png": 60,
    "AppIcon-29x29@1x.png": 29,
    "AppIcon-29x29@2x.png": 58,
    "AppIcon-29x29@2x-1.png": 58,
    "AppIcon-29x29@3x.png": 87,
    "AppIcon-40x40@1x.png": 40,
    "AppIcon-40x40@2x.png": 80,
    "AppIcon-40x40@2x-1.png": 80,
    "AppIcon-40x40@3x.png": 120,
    "AppIcon-60x60@2x.png": 120,
    "AppIcon-60x60@3x.png": 180,
    "AppIcon-76x76@1x.png": 76,
    "AppIcon-76x76@2x.png": 152,
    "AppIcon-83.5x83.5@2x.png": 167,
    "AppIcon-512@2x.png": 1024,
}

# Above this the master is assumed to be detailed enough for every size; below
# it the 1024 (and possibly 512) output is upscaled and looks soft.
RECOMMENDED_MASTER = 1024

# Shape defaults, all as a fraction of the side. 18% is the modern desktop
# rounded rectangle; a 10% margin fills 80% of the canvas the way macOS icons
# do; exponent 5 is close to the continuous-curvature squircle Apple uses (2
# would be a plain ellipse, larger tends toward a square).
DEFAULT_CORNER_RADIUS = 0.18
DEFAULT_MACOS_MARGIN = 0.10
DEFAULT_MACOS_SQUIRCLE = 5.0

# Masks are drawn at this multiple and downsampled, PIL drawing no
# anti-aliased shape of its own; hard corners are visible at 128px and above.
SUPERSAMPLE = 4

# How a rounded rectangle approximates the squircle when numpy is unavailable:
# the corner radius macOS uses for the same shape, relative to the side.
ROUNDED_RECT_SQUIRCLE_RATIO = 0.222


@dataclass(frozen=True)
class Style:
    """How the full-bleed master is re-shaped for each platform."""

    corner_radius: float
    macos_margin: float
    macos_squircle: float


def log(message: str) -> None:
    print(f"  {message}")


def step(message: str) -> None:
    print(f"==> {message}")


def load_square(path: Path) -> Image.Image:
    """Open `path` as a square RGBA image, refusing anything else.

    A non-square master would either be cropped or stretched silently, and both
    are decisions the artwork's author should make, not this script.
    """
    try:
        image = Image.open(path)
    except FileNotFoundError:
        raise SystemExit(f"source image not found: {path}") from None
    image = image.convert("RGBA")
    width, height = image.size
    if width != height:
        raise SystemExit(
            f"source image must be square, got {width}x{height}: {path}\n"
            "export it square (full-bleed) and run again"
        )
    if width < RECOMMENDED_MASTER:
        print(
            f"warning: source is {width}x{width}, below the recommended "
            f"{RECOMMENDED_MASTER}x{RECOMMENDED_MASTER}; large icons will be upscaled",
            file=sys.stderr,
        )
    return image


def resize(image: Image.Image, size: int) -> Image.Image:
    if image.size == (size, size):
        return image
    return image.resize((size, size), Image.LANCZOS)


def png_bytes(image: Image.Image) -> bytes:
    buffer = io.BytesIO()
    image.save(buffer, format="PNG", optimize=True)
    return buffer.getvalue()


def save_png(image: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path, format="PNG", optimize=True)


def apply_mask(image: Image.Image, mask: Image.Image) -> Image.Image:
    """Intersect the image's own alpha with `mask`, keeping the smaller of the two.

    Multiplying rather than replacing keeps any transparency the artwork already
    has - a soft edge stays soft instead of being cut to a hard shape.
    """
    out = image.copy()
    out.putalpha(ImageChops.multiply(out.getchannel("A"), mask))
    return out


def rounded_mask(size: int, radius_ratio: float) -> Image.Image:
    supersampled = size * SUPERSAMPLE
    radius = max(0.0, min(radius_ratio * supersampled, supersampled / 2))
    mask = Image.new("L", (supersampled, supersampled), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        (0, 0, supersampled - 1, supersampled - 1), radius=radius, fill=255
    )
    return mask.resize((size, size), Image.LANCZOS)


def squircle_mask(size: int, exponent: float) -> Image.Image:
    """A superellipse |x|^n + |y|^n <= 1, the shape macOS icons are cut to."""
    supersampled = size * SUPERSAMPLE
    if np is not None:
        coords = np.linspace(-1.0, 1.0, supersampled, dtype=np.float32)
        powers = np.abs(coords) ** exponent
        inside = (powers[:, None] + powers[None, :]) <= 1.0
        mask = Image.fromarray(np.where(inside, 255, 0).astype("uint8"), "L")
    else:
        print(
            "warning: numpy not installed; approximating the macOS squircle "
            "with a rounded rectangle",
            file=sys.stderr,
        )
        radius = ROUNDED_RECT_SQUIRCLE_RATIO * supersampled
        mask = Image.new("L", (supersampled, supersampled), 0)
        ImageDraw.Draw(mask).rounded_rectangle(
            (0, 0, supersampled - 1, supersampled - 1), radius=radius, fill=255
        )
    return mask.resize((size, size), Image.LANCZOS)


def ellipse_mask(size: int) -> Image.Image:
    supersampled = size * SUPERSAMPLE
    mask = Image.new("L", (supersampled, supersampled), 0)
    ImageDraw.Draw(mask).ellipse((0, 0, supersampled - 1, supersampled - 1), fill=255)
    return mask.resize((size, size), Image.LANCZOS)


def rounded(image: Image.Image, radius_ratio: float) -> Image.Image:
    """`image` with rounded corners, sized to its own square canvas."""
    return apply_mask(image, rounded_mask(image.size[0], radius_ratio))


def circular(image: Image.Image) -> Image.Image:
    """Clip `image` to a circle, the shape a round launcher icon draws."""
    return apply_mask(image, ellipse_mask(image.size[0]))


def macos_icon(master: Image.Image, size: int, style: Style) -> Image.Image:
    """One macOS icon: squircle-clipped artwork on a transparent canvas.

    macOS leaves its icons sitting on a transparent margin rather than filling
    the frame, so the artwork is scaled into the middle and the rest stays
    empty - a full-bleed square would read as oversized among system icons.
    """
    content = max(1, round(size * (1 - 2 * style.macos_margin)))
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    artwork = apply_mask(
        resize(master, content), squircle_mask(content, style.macos_squircle)
    )
    offset = (size - content) // 2
    canvas.alpha_composite(artwork, (offset, offset))
    return canvas


def adaptive_foreground(image: Image.Image, canvas: int) -> Image.Image:
    """Center the full-bleed artwork on a transparent adaptive-icon canvas.

    A launcher may mask the outer 18dp of the 108dp canvas, so the artwork only
    fills the inner 72dp. No corner of our own is drawn: the launcher's mask is
    the only edge, and anything drawn here would end up as a second curve
    wherever that mask cuts across it.
    """
    content = max(1, round(canvas * ADAPTIVE_CONTENT_RATIO))
    layer = Image.new("RGBA", (canvas, canvas), (0, 0, 0, 0))
    offset = (canvas - content) // 2
    layer.alpha_composite(resize(image, content), (offset, offset))
    return layer


def write_icns(render, path: Path) -> None:
    """Write an .icns wrapping PNG data for each registered size.

    `render(size)` supplies one already-shaped icon. The container is assembled
    by hand rather than through Pillow's ICNS writer, which only emits a fixed
    subset of the type codes and would drop the 1024 entry the Retina instance
    needs.
    """
    body = bytearray()
    for type_code, size in MACOS_ICNS_ENTRIES:
        data = png_bytes(render(size))
        body += type_code.encode("ascii")
        body += struct.pack(">I", len(data) + 8)  # length includes this header
        body += data

    container = bytearray(b"icns")
    container += struct.pack(">I", len(body) + 8)
    container += body

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(container)


def write_ico(image: Image.Image, path: Path) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    image.save(path, format="ICO", sizes=[(s, s) for s in WINDOWS_ICO_SIZES])


def write_windows(master: Image.Image, repo: Path, style: Style) -> None:
    step(f"Windows (ico: 16..256, corner radius {style.corner_radius:.0%})")
    path = repo / ICON_DIR / "icon.ico"
    write_ico(rounded(master, style.corner_radius), path)
    log(str(path.relative_to(repo)))


def write_desktop_pngs(master: Image.Image, repo: Path, style: Style) -> None:
    step(f"Desktop PNG (Linux hicolor + Windows Store, radius {style.corner_radius:.0%})")
    artwork = rounded(master, style.corner_radius)
    targets = {**DESKTOP_PNGS, **STORE_LOGOS}
    for name, size in targets.items():
        save_png(resize(artwork, size), repo / ICON_DIR / name)
    log(f"{ICON_DIR}/ ({len(targets)} files)")


def write_macos(master: Image.Image, repo: Path, style: Style) -> None:
    step(
        f"macOS (icns + iconset, content {1 - 2 * style.macos_margin:.0%}, "
        f"squircle n={style.macos_squircle:g})"
    )

    # Each entry is rendered at its own size so the squircle is rasterised at
    # full resolution instead of being downsampled from one large master; the
    # cache keeps the duplicated 256 / 512 entries from being drawn twice.
    @functools.lru_cache(maxsize=None)
    def render(size: int) -> Image.Image:
        return macos_icon(master, size, style)

    icns = repo / ICON_DIR / "icon.icns"
    write_icns(render, icns)
    log(str(icns.relative_to(repo)))

    iconset = repo / ICON_DIR / "icon.iconset"
    for size, names in MACOS_ICONSET.items():
        for name in names:
            save_png(render(size), iconset / name)
    log(f"{iconset.relative_to(repo)}/ ({len(MACOS_ICONSET)} sizes)")


def write_ios(master: Image.Image, repo: Path) -> None:
    step("iOS (full-bleed, opaque, no corner of our own)")
    flat = master.convert("RGB")
    for name, size in IOS_ICONS.items():
        save_png(resize(flat, size), repo / ICON_DIR / "ios" / name)
    log(f"{ICON_DIR}/ios/ ({len(IOS_ICONS)} files)")


def write_ui_logo(master: Image.Image, repo: Path) -> None:
    step(f"In-app toolbar logo ({UI_LOGO_SIZE}px, full-bleed)")
    save_png(resize(master, UI_LOGO_SIZE), repo / UI_LOGO)
    log(str(UI_LOGO))


def edge_colour(master: Image.Image) -> str:
    """The master's own corner colour, as #RRGGBB.

    Used as the adaptive icon's background layer so the opaque foreground square
    meets a matching backdrop and the two never read as separate shapes.
    """
    r, g, b, _ = master.getpixel((2, 2))
    return f"#{r:02X}{g:02X}{b:02X}"


def write_android(master: Image.Image, repo: Path, style: Style) -> None:
    step("Android (legacy rounded; adaptive full-bleed, masked by the launcher)")
    legacy_art = rounded(master, style.corner_radius)
    res = repo / ANDROID_RES
    for density, (legacy, canvas) in ANDROID_DENSITIES.items():
        directory = res / f"mipmap-{density}"
        save_png(resize(legacy_art, legacy), directory / "ic_launcher.png")
        save_png(circular(resize(master, legacy)), directory / "ic_launcher_round.png")
        save_png(
            adaptive_foreground(master, canvas), directory / "ic_launcher_foreground.png"
        )
    log(f"{ANDROID_RES}/mipmap-* ({len(ANDROID_DENSITIES)} densities)")

    colour = edge_colour(master)
    background = res / "values" / "ic_launcher_background.xml"
    background.write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n'
        "<resources>\n"
        f'  <color name="ic_launcher_background">{colour}</color>\n'
        "</resources>\n",
        encoding="utf-8",
    )
    log(f"adaptive icon background -> {colour}")


def parse_args(argv: list[str]) -> argparse.Namespace:
    parser = argparse.ArgumentParser(
        description="Generate every XLuciHub app icon from one full-bleed master PNG.",
    )
    parser.add_argument(
        "--source",
        type=Path,
        help="full-bleed square master PNG (1024x1024 or larger recommended). "
        f"Default: {DEFAULT_SOURCE} (relative to --repo).",
    )
    parser.add_argument(
        "--corner-radius",
        type=float,
        default=DEFAULT_CORNER_RADIUS,
        metavar="RATIO",
        help="corner radius of the Windows / Linux icons and Android's legacy "
        "launcher, as a fraction of the side (0 is square). "
        f"Default: {DEFAULT_CORNER_RADIUS}.",
    )
    parser.add_argument(
        "--macos-margin",
        type=float,
        default=DEFAULT_MACOS_MARGIN,
        metavar="RATIO",
        help="transparent margin around the macOS artwork, per side, as a "
        f"fraction of the side. Default: {DEFAULT_MACOS_MARGIN}.",
    )
    parser.add_argument(
        "--macos-squircle",
        type=float,
        default=DEFAULT_MACOS_SQUIRCLE,
        metavar="N",
        help="exponent of the macOS squircle superellipse: 2 is an ellipse, "
        f"larger tends toward a square. Default: {DEFAULT_MACOS_SQUIRCLE:g}.",
    )
    parser.add_argument(
        "--repo",
        type=Path,
        default=Path(__file__).resolve().parent.parent,
        help="repository root (default: the script's grandparent directory)",
    )
    return parser.parse_args(argv)


def style_from_args(args: argparse.Namespace) -> Style:
    if not 0.0 <= args.corner_radius <= 0.5:
        raise SystemExit("--corner-radius must be between 0 and 0.5")
    if not 0.0 <= args.macos_margin < 0.5:
        raise SystemExit("--macos-margin must be between 0 (inclusive) and 0.5")
    if args.macos_squircle <= 0:
        raise SystemExit("--macos-squircle must be positive")
    return Style(
        corner_radius=args.corner_radius,
        macos_margin=args.macos_margin,
        macos_squircle=args.macos_squircle,
    )


def main(argv: list[str] | None = None) -> int:
    args = parse_args(argv if argv is not None else sys.argv[1:])
    repo = args.repo.resolve()
    style = style_from_args(args)

    source = args.source if args.source is not None else repo / DEFAULT_SOURCE
    master = load_square(source)
    print(f"master: {source} ({master.size[0]}x{master.size[1]})")

    write_windows(master, repo, style)
    write_desktop_pngs(master, repo, style)
    write_macos(master, repo, style)
    write_ios(master, repo)
    write_ui_logo(master, repo)
    write_android(master, repo, style)

    print()
    step("Done - rebuild to pick the icons up (an incremental build is enough)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
