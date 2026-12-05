"""
Single-Source Brand Asset Pipeline for MinPlayer (Obsidian Neo-M Ribbon):
Generates and verifies ALL desktop, tray, installer, uninstaller, NSIS bitmap,
and web/WebView assets from `assets/brand/minplayer-master.png` and `assets/brand/minplayer-mark.svg`:

1. Main App Tauri Icons (`src-tauri/icons/`):
   - icon.png (512x512 RGBA), 128x128@2x.png (256x256), 128x128.png (128x128), 32x32.png (32x32)
   - icon.ico (full 6-layer Windows 11 Multi-DPI ICO: 16, 24, 32, 48, 64, 256)
2. Setup Bootstrapper & NSIS Installer/Uninstaller Icons:
   - src-tauri/icons/setup-icon.ico (6-layer ICO with 4x supersampled glass install-arrow badge)
   - src-tauri/icons/uninstall-icon.ico (6-layer ICO Solar-Rose obsidian uninstall variant)
   - setup-bootstrapper/src-tauri/icons/{32x32.png, 128x128.png, 128x128@2x.png, icon.ico}
3. NSIS 24-bit Uncompressed Bitmaps (`src-tauri/icons/`):
   - nsis-sidebar.bmp (164x314)
   - nsis-header.bmp (150x57)
   - nsis-uninstaller-header.bmp (150x57)
4. Frontend & Setup Web/WebView Static Assets:
   - public/app-icon.png (256x256), public/favicon.svg
   - setup-bootstrapper/public/app-icon.png (256x256), setup-bootstrapper/public/favicon.svg
"""

import io
import math
import os
import shutil
import struct
import sys
from PIL import Image, ImageChops, ImageDraw, ImageEnhance, ImageFilter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BRAND_DIR = os.path.join(ROOT, "assets", "brand")
MASTER_PNG = os.path.join(BRAND_DIR, "minplayer-master.png")
MARK_SVG = os.path.join(BRAND_DIR, "minplayer-mark.svg")

MAIN_ICONS = os.path.join(ROOT, "src-tauri", "icons")
BOOT_ICONS = os.path.join(ROOT, "setup-bootstrapper", "src-tauri", "icons")
MAIN_PUBLIC = os.path.join(ROOT, "public")
BOOT_PUBLIC = os.path.join(ROOT, "setup-bootstrapper", "public")

ICO_SIZES = [16, 24, 32, 48, 64, 256]

for d in (BRAND_DIR, MAIN_ICONS, BOOT_ICONS, MAIN_PUBLIC, BOOT_PUBLIC):
    os.makedirs(d, exist_ok=True)


def clamp(v: float) -> int:
    return max(0, min(255, int(round(v))))


def extract_master_from_concept(concept_path: str, out_path: str = MASTER_PNG):
    """
    Extract the centered matte obsidian rounded-square app icon from a 1024x1024 studio render
    with a 4x supersampled sub-pixel rounded-rectangle alpha mask (zero studio bg bleed,
    preserving 100% of the outer metallic-glass rim) onto a clean 1024x1024 RGBA canvas.
    """
    src = Image.open(concept_path).convert("RGBA")
    w, h = src.size
    assert (w, h) == (1024, 1024), f"Expected 1024x1024 concept image, got {(w, h)}"

    # Exact measured outer metallic-glass rim contour of Concept C:
    # center=(511.5, 511.5), half-extent H=338.0 -> box [173.5, 849.5], corner radius R=158.5
    ss = 4
    mask_hi = Image.new("L", (w * ss, h * ss), 0)
    draw_hi = ImageDraw.Draw(mask_hi)
    left = int(round(173.5 * ss))
    top = int(round(173.5 * ss))
    right = int(round(849.5 * ss))
    bottom = int(round(849.5 * ss))
    radius = int(round(158.5 * ss))
    draw_hi.rounded_rectangle([left, top, right, bottom], radius=radius, fill=255)
    mask = mask_hi.resize((w, h), Image.Resampling.LANCZOS)

    cut = src.copy()
    cut.putalpha(mask)

    # Crop tightly to the squircle [173..851] and scale cleanly to fill 92% of 1024x1024 (942px)
    # so Windows 11 Taskbar, Desktop, and Explorer display the icon at full native visual weight.
    cropped = cut.crop((173, 173, 851, 851))
    target_inner = 942
    scaled = cropped.resize((target_inner, target_inner), Image.Resampling.LANCZOS)

    canvas = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    offset = (1024 - target_inner) // 2
    canvas.alpha_composite(scaled, (offset, offset))
    canvas.save(out_path, "PNG", optimize=True)
    return canvas


def resize_icon(master: Image.Image, size: int) -> Image.Image:
    resized = master.resize((size, size), Image.Resampling.LANCZOS)
    # Subtle micro-sharpening for tiny Windows shell sizes (16px System Tray / 24px 150% Taskbar)
    if size <= 24:
        rgb = resized.convert("RGB").filter(
            ImageFilter.UnsharpMask(radius=0.55, percent=85, threshold=2)
        )
        r, g, b = rgb.split()
        _, _, _, a = resized.split()
        resized = Image.merge("RGBA", (r, g, b, a))
    elif size <= 48:
        rgb = resized.convert("RGB").filter(
            ImageFilter.UnsharpMask(radius=0.5, percent=40, threshold=3)
        )
        r, g, b = rgb.split()
        _, _, _, a = resized.split()
        resized = Image.merge("RGBA", (r, g, b, a))
    return resized


def png_bytes(img: Image.Image) -> bytes:
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def write_multi_dpi_ico(path: str, master: Image.Image, sizes=ICO_SIZES):
    """
    Write a standards-compliant 32-bit RGBA PNG-compressed Windows ICO containing
    every Windows 11 DPI layer: [16, 24, 32, 48, 64, 256].
    """
    entries = []
    for sz in sizes:
        layer = resize_icon(master, sz)
        data = png_bytes(layer)
        entries.append((sz, data))

    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    dirs = bytearray()
    body = bytearray()
    for sz, data in entries:
        dim_byte = 0 if sz >= 256 else sz
        dirs.extend(struct.pack("<BBBBHHII", dim_byte, dim_byte, 0, 0, 1, 32, len(data), offset))
        body.extend(data)
        offset += len(data)
    with open(path, "wb") as f:
        f.write(header)
        f.write(dirs)
        f.write(body)


def build_setup_badge_variant(master: Image.Image) -> Image.Image:
    """
    Create the MinPlayer Aurora Setup icon (1024x1024 RGBA):
    Master obsidian icon + 4x supersampled frosted-obsidian circular install-arrow badge.
    """
    base = master.copy()
    ss = 2
    W = 1024 * ss
    badge_layer = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    draw = ImageDraw.Draw(badge_layer)

    cx, cy = int(W * 0.745), int(W * 0.745)
    rad = int(W * 0.215)

    # Soft dark backdrop shadow ring around badge for instant separation
    shadow_layer = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    sdraw = ImageDraw.Draw(shadow_layer)
    sdraw.ellipse(
        [cx - rad - 18, cy - rad - 18, cx + rad + 18, cy + rad + 18],
        fill=(4, 8, 18, 220),
    )
    shadow_layer = shadow_layer.filter(ImageFilter.GaussianBlur(radius=22))
    badge_layer.alpha_composite(shadow_layer)

    # Glowing cyan-sky border circle + deep obsidian core
    draw.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], fill=(45, 212, 191, 255))
    inner_r = rad - int(W * 0.022)
    draw.ellipse(
        [cx - inner_r, cy - inner_r, cx + inner_r, cy + inner_r],
        fill=(10, 17, 32, 255),
    )
    # Subtle top inner highlight arc
    draw.arc(
        [cx - inner_r + 6, cy - inner_r + 6, cx + inner_r - 6, cy + inner_r - 6],
        start=205,
        end=335,
        fill=(148, 245, 240, 140),
        width=8,
    )

    # Crisp geometric downward install arrow + tray bar
    stem_w = int(rad * 0.24)
    stem_top = cy - int(rad * 0.44)
    stem_bot = cy + int(rad * 0.08)
    draw.rounded_rectangle(
        [cx - stem_w // 2, stem_top, cx + stem_w // 2, stem_bot],
        radius=stem_w // 3,
        fill=(240, 252, 255, 255),
    )
    head_w = int(rad * 0.46)
    head_y = cy - int(rad * 0.02)
    tip_y = cy + int(rad * 0.42)
    draw.polygon(
        [(cx - head_w, head_y), (cx + head_w, head_y), (cx, tip_y)],
        fill=(240, 252, 255, 255),
    )
    # Sleek glowing cyan accent base bar under arrow
    bar_w = int(rad * 0.48)
    bar_y = cy + int(rad * 0.52)
    draw.rounded_rectangle(
        [cx - bar_w, bar_y - 10, cx + bar_w, bar_y + 10],
        radius=10,
        fill=(56, 189, 248, 255),
    )

    badge_down = badge_layer.resize((1024, 1024), Image.Resampling.LANCZOS)
    base.alpha_composite(badge_down)
    return base


def build_uninstall_variant(master: Image.Image) -> Image.Image:
    """
    Create the Solar-Rose Uninstall icon (1024x1024 RGBA):
    Re-maps the cyan/violet ribbon glow toward Solar Rose / Amber while preserving obsidian glass depth,
    plus a crisp 4x supersampled rose-obsidian uninstall badge.
    """
    r, g, b, a = master.split()
    # Map cyan/blue ribbon channels cleanly to warm Solar Rose / Coral while keeping neutral obsidian dark
    # New R gets boost from original G + B; new G muted; new B gets subtle violet-rose tail
    px_src = master.load()
    tinted = Image.new("RGBA", master.size, (0, 0, 0, 0))
    px_dst = tinted.load()
    w, h = master.size
    for y in range(h):
        for x in range(w):
            rv, gv, bv, av = px_src[x, y]
            if av == 0:
                continue
            chroma = max(rv, gv, bv) - min(rv, gv, bv)
            if chroma > 18:
                lum = 0.299 * rv + 0.587 * gv + 0.114 * bv
                nr = clamp(lum * 1.35 + chroma * 0.65)
                ng = clamp(lum * 0.42 + rv * 0.18)
                nb = clamp(lum * 0.62 + bv * 0.35)
                px_dst[x, y] = (nr, ng, nb, av)
            else:
                px_dst[x, y] = (rv, gv, bv, av)

    # Add 4x supersampled Solar-Rose uninstall badge
    ss = 2
    W = 1024 * ss
    badge_layer = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    draw = ImageDraw.Draw(badge_layer)
    cx, cy = int(W * 0.745), int(W * 0.745)
    rad = int(W * 0.215)

    draw.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], fill=(251, 113, 133, 255))
    inner_r = rad - int(W * 0.022)
    draw.ellipse(
        [cx - inner_r, cy - inner_r, cx + inner_r, cy + inner_r],
        fill=(24, 10, 20, 255),
    )
    # Clean crisp X mark inside badge
    arm = int(rad * 0.36)
    stroke = int(rad * 0.17)
    draw.line([(cx - arm, cy - arm), (cx + arm, cy + arm)], fill=(255, 241, 242, 255), width=stroke)
    draw.line([(cx + arm, cy - arm), (cx - arm, cy + arm)], fill=(255, 241, 242, 255), width=stroke)
    # Round caps at ends of X
    cap_r = stroke // 2
    for px_c, py_c in [
        (cx - arm, cy - arm),
        (cx + arm, cy + arm),
        (cx + arm, cy - arm),
        (cx - arm, cy + arm),
    ]:
        draw.ellipse([px_c - cap_r, py_c - cap_r, px_c + cap_r, py_c + cap_r], fill=(255, 241, 242, 255))

    tinted.alpha_composite(badge_layer.resize((1024, 1024), Image.Resampling.LANCZOS))
    return tinted


def save_bmp_24(img: Image.Image, path: str):
    """Save uncompressed 24-bit Windows BMP (required by NSIS MUI2)."""
    rgb = img.convert("RGB")
    rgb.save(path, format="BMP")


def build_nsis_sidebar(master: Image.Image) -> Image.Image:
    """Render 164x314 Borealis Obsidian frosted-glass NSIS sidebar compositing the real new master logo."""
    w, h = 164, 314
    bg = Image.new("RGBA", (w, h), (6, 9, 18, 255))
    px = bg.load()
    for y in range(h):
        v = y / h
        for x in range(w):
            u = x / w
            r, g, b = 6.0, 9.0, 18.0
            wave1 = math.exp(-(((v - (0.24 + 0.11 * math.sin(u * 3.6 + 0.5))) / 0.22) ** 2))
            wave2 = math.exp(-(((v - (0.56 + 0.13 * math.cos(u * 3.0 - 0.5))) / 0.25) ** 2))
            wave3 = math.exp(-(((v - (0.85 + 0.08 * math.sin(u * 4.0))) / 0.18) ** 2))
            r += wave1 * 24 + wave2 * 44 + wave3 * 96
            g += wave1 * 150 + wave2 * 124 + wave3 * 68
            b += wave1 * 146 + wave2 * 205 + wave3 * 225

            # Frosted obsidian glass inner card silhouette
            if 14 <= x <= w - 15 and 24 <= y <= h - 25:
                r = r * 0.68 + 12
                g = g * 0.68 + 16
                b = b * 0.68 + 28
                if x in (14, w - 15) or y in (24, h - 25):
                    boost = 68 if (y == 24 or x == 14) else 28
                    r += boost
                    g += boost + 10
                    b += boost + 18

            # Sleek Aurora progress accent bar near bottom
            if 30 <= x <= w - 31 and h - 50 <= y <= h - 47:
                t = (x - 30) / max(1, (w - 61))
                r = 45 + 84 * t
                g = 212 - 72 * t
                b = 191 + 57 * t

            px[x, y] = (clamp(r), clamp(g), clamp(b), 255)

    # Ambient cyan-violet halo behind centered emblem
    halo = Image.new("RGBA", (w, h), (0, 0, 0, 0))
    hdraw = ImageDraw.Draw(halo)
    hdraw.ellipse([22, 54, 142, 174], fill=(56, 189, 248, 125))
    halo = halo.filter(ImageFilter.GaussianBlur(radius=22))
    bg.alpha_composite(halo)

    # Composite crisp anti-aliased new master logo (88x88)
    emblem = resize_icon(master, 88)
    bg.alpha_composite(emblem, ((w - 88) // 2, 70))
    return bg


def build_nsis_header(emblem_src: Image.Image, uninstall: bool = False) -> Image.Image:
    """Render 150x57 Borealis Obsidian / Solar Rose NSIS header compositing the real anti-aliased logo."""
    w, h = 150, 57
    bg = Image.new("RGBA", (w, h), (7, 10, 20, 255))
    px = bg.load()
    for y in range(h):
        v = y / h
        for x in range(w):
            u = x / w
            r, g, b = 7.0, 10.0, 20.0
            ribbon = math.exp(-(((v - (0.46 + 0.22 * math.sin(u * 4.2))) / 0.36) ** 2))
            if uninstall:
                r += ribbon * 168 + u * 30
                g += ribbon * 46
                b += ribbon * 108 + (1 - u) * 32
            else:
                r += ribbon * 30 + u * 56
                g += ribbon * 165 * (1 - u * 0.35)
                b += ribbon * 205
            if y == h - 1:
                r += 48
                g += 68
                b += 84
            px[x, y] = (clamp(r), clamp(g), clamp(b), 255)

    emblem = resize_icon(emblem_src, 42)
    bg.alpha_composite(emblem, (w - 48, (h - 42) // 2))
    return bg


def verify_all_outputs():
    """Strict automated verification of every generated ICO, PNG, and BMP file."""
    # 1. Verify all 4 ICO files have exact 6 Windows 11 DPI layers [16, 24, 32, 48, 64, 256]
    ico_paths = [
        os.path.join(MAIN_ICONS, "icon.ico"),
        os.path.join(MAIN_ICONS, "setup-icon.ico"),
        os.path.join(MAIN_ICONS, "uninstall-icon.ico"),
        os.path.join(BOOT_ICONS, "icon.ico"),
    ]
    for p in ico_paths:
        raw = open(p, "rb").read()
        _, ico_type, count = struct.unpack("<HHH", raw[:6])
        assert ico_type == 1 and count == len(ICO_SIZES), f"Invalid ICO header in {p}: count={count}"
        found_sizes = []
        for i in range(count):
            w_b, h_b = struct.unpack("<BB", raw[6 + i * 16 : 8 + i * 16])
            found_sizes.append(256 if w_b == 0 else w_b)
        assert found_sizes == ICO_SIZES, f"Expected sizes {ICO_SIZES} in {p}, got {found_sizes}"

    # 2. Verify all PNGs are RGBA with transparent corners (alpha == 0 at all 4 corners)
    png_checks = [
        (MASTER_PNG, 1024),
        (os.path.join(MAIN_ICONS, "icon.png"), 512),
        (os.path.join(MAIN_ICONS, "128x128@2x.png"), 256),
        (os.path.join(MAIN_ICONS, "128x128.png"), 128),
        (os.path.join(MAIN_ICONS, "32x32.png"), 32),
        (os.path.join(BOOT_ICONS, "128x128@2x.png"), 256),
        (os.path.join(BOOT_ICONS, "128x128.png"), 128),
        (os.path.join(BOOT_ICONS, "32x32.png"), 32),
        (os.path.join(MAIN_PUBLIC, "app-icon.png"), 256),
        (os.path.join(BOOT_PUBLIC, "app-icon.png"), 256),
    ]
    for p, expected_sz in png_checks:
        im = Image.open(p)
        assert im.mode == "RGBA" and im.size == (expected_sz, expected_sz), (
            f"Invalid PNG {p}: mode={im.mode} size={im.size}"
        )
        for cx, cy in [(0, 0), (expected_sz - 1, 0), (0, expected_sz - 1), (expected_sz - 1, expected_sz - 1)]:
            assert im.getpixel((cx, cy))[3] == 0, f"Non-transparent corner {(cx, cy)} in {p}"

    # 3. Verify all 3 NSIS 24-bit uncompressed BMP headers
    bmp_checks = [
        (os.path.join(MAIN_ICONS, "nsis-sidebar.bmp"), 164, 314),
        (os.path.join(MAIN_ICONS, "nsis-header.bmp"), 150, 57),
        (os.path.join(MAIN_ICONS, "nsis-uninstaller-header.bmp"), 150, 57),
    ]
    for p, ew, eh in bmp_checks:
        data = open(p, "rb").read(30)
        sig, _, _, _, _, _, w, h, _, bpp = struct.unpack("<2sIHHI IiiHH", data)
        assert sig == b"BM" and w == ew and abs(h) == eh and bpp == 24, (
            f"Invalid 24-bit BMP {p}: {(sig, w, h, bpp)}"
        )

    # 4. Verify SVG favicons exist
    for p in [
        MARK_SVG,
        os.path.join(MAIN_PUBLIC, "favicon.svg"),
        os.path.join(BOOT_PUBLIC, "favicon.svg"),
    ]:
        assert os.path.exists(p) and os.path.getsize(p) > 200, f"Missing SVG {p}"


def generate_all(concept_override: str | None = None):
    if concept_override:
        master = extract_master_from_concept(concept_override, MASTER_PNG)
    else:
        assert os.path.exists(MASTER_PNG), f"Master logo not found: {MASTER_PNG}"
        master = Image.open(MASTER_PNG).convert("RGBA")

    # 1. Main App Tauri Icons
    resize_icon(master, 512).save(os.path.join(MAIN_ICONS, "icon.png"), "PNG", optimize=True)
    resize_icon(master, 256).save(os.path.join(MAIN_ICONS, "128x128@2x.png"), "PNG", optimize=True)
    resize_icon(master, 128).save(os.path.join(MAIN_ICONS, "128x128.png"), "PNG", optimize=True)
    resize_icon(master, 32).save(os.path.join(MAIN_ICONS, "32x32.png"), "PNG", optimize=True)
    write_multi_dpi_ico(os.path.join(MAIN_ICONS, "icon.ico"), master)

    # 2. Setup Bootstrapper & NSIS Installer Icon (with glass install badge)
    setup_master = build_setup_badge_variant(master)
    write_multi_dpi_ico(os.path.join(MAIN_ICONS, "setup-icon.ico"), setup_master)
    resize_icon(setup_master, 256).save(os.path.join(BOOT_ICONS, "128x128@2x.png"), "PNG", optimize=True)
    resize_icon(setup_master, 128).save(os.path.join(BOOT_ICONS, "128x128.png"), "PNG", optimize=True)
    resize_icon(setup_master, 32).save(os.path.join(BOOT_ICONS, "32x32.png"), "PNG", optimize=True)
    write_multi_dpi_ico(os.path.join(BOOT_ICONS, "icon.ico"), setup_master)

    # 3. Solar-Rose Uninstaller Icon
    uninstall_master = build_uninstall_variant(master)
    write_multi_dpi_ico(os.path.join(MAIN_ICONS, "uninstall-icon.ico"), uninstall_master)

    # 4. NSIS 24-bit Bitmaps
    save_bmp_24(build_nsis_sidebar(master), os.path.join(MAIN_ICONS, "nsis-sidebar.bmp"))
    save_bmp_24(build_nsis_header(master, False), os.path.join(MAIN_ICONS, "nsis-header.bmp"))
    save_bmp_24(build_nsis_header(uninstall_master, True), os.path.join(MAIN_ICONS, "nsis-uninstaller-header.bmp"))

    # 5. Frontend & Setup Public WebView Assets
    app_256 = resize_icon(master, 256)
    app_256.save(os.path.join(MAIN_PUBLIC, "app-icon.png"), "PNG", optimize=True)
    app_256.save(os.path.join(BOOT_PUBLIC, "app-icon.png"), "PNG", optimize=True)
    shutil.copyfile(MARK_SVG, os.path.join(MAIN_PUBLIC, "favicon.svg"))
    shutil.copyfile(MARK_SVG, os.path.join(BOOT_PUBLIC, "favicon.svg"))

    verify_all_outputs()
    print("Generated & verified ALL 18 MinPlayer Obsidian Neo-M brand assets (6-layer ICO, PNG, BMP, SVG)!")


if __name__ == "__main__":
    override = sys.argv[1] if len(sys.argv) > 1 else None
    generate_all(override)
