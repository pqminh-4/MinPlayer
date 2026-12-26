"""
Single-Source Brand Asset Pipeline for MinPlayer (MinLogo v2.0 + macOS Sequoia Craft):
Generates and verifies ALL desktop, tray, installer, uninstaller, NSIS bitmap,
and web/WebView assets strictly from the official MinLogo v2.0 master artwork
(`assets/brand/minplayer-master.png`, synced from MinLogo v2.0, with optional
override via CLI arg e.g. `D:\\Antigravity\\MinDesign\\assets\\logos-v2\\minplayer.png`):

1. Main App Tauri Icons (`src-tauri/icons/`):
   - icon.png (512x512 RGBA), 128x128@2x.png (256x256), 128x128.png (128x128), 32x32.png (32x32)
   - icon.ico (full 7-layer Windows 11 Multi-DPI ICO: 16, 24, 32, 48, 64, 128, 256)
2. Setup Bootstrapper & NSIS Installer/Uninstaller Icons:
   - src-tauri/icons/setup-icon.ico (7-layer ICO with Sequoia Emerald install-arrow badge)
   - src-tauri/icons/uninstall-icon.ico (7-layer ICO with Sequoia Muted Rose uninstall badge)
   - setup-bootstrapper/src-tauri/icons/{32x32.png, 128x128.png, 128x128@2x.png, icon.ico}
3. NSIS 24-bit Uncompressed Bitmaps (`src-tauri/icons/`):
   - nsis-sidebar.bmp (164x314) — Neutral Graphite Dark (#111414) + Forest Emerald/Deep Teal wash
   - nsis-header.bmp (150x57) — Neutral Graphite + Forest Emerald/Deep Teal wash
   - nsis-uninstaller-header.bmp (150x57) — Neutral Graphite + Muted Rose accent
4. Frontend & Setup Web/WebView Static Assets:
   - public/app-icon.png (256x256), public/favicon.svg
   - setup-bootstrapper/public/app-icon.png (256x256), setup-bootstrapper/public/favicon.svg
"""

import io
import os
import shutil
import struct
import sys
from PIL import Image, ImageDraw, ImageFilter

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
BRAND_DIR = os.path.join(ROOT, "assets", "brand")
MASTER_PNG = os.path.join(BRAND_DIR, "minplayer-master.png")
MARK_SVG = os.path.join(BRAND_DIR, "minplayer-mark.svg")
DEFAULT_MINLOGO_V2 = r"D:\Antigravity\MinDesign\assets\logos-v2\minplayer.png"

MAIN_ICONS = os.path.join(ROOT, "src-tauri", "icons")
BOOT_ICONS = os.path.join(ROOT, "setup-bootstrapper", "src-tauri", "icons")
MAIN_PUBLIC = os.path.join(ROOT, "public")
BOOT_PUBLIC = os.path.join(ROOT, "setup-bootstrapper", "public")

ICO_SIZES = [16, 24, 32, 48, 64, 128, 256]

for d in (BRAND_DIR, MAIN_ICONS, BOOT_ICONS, MAIN_PUBLIC, BOOT_PUBLIC):
    os.makedirs(d, exist_ok=True)


def clamp(v: float) -> int:
    return max(0, min(255, int(round(v))))


def resize_icon(master: Image.Image, size: int) -> Image.Image:
    if master.size == (size, size):
        return master.copy()
    resized = master.resize((size, size), Image.Resampling.LANCZOS)
    if size <= 24:
        rgb = resized.convert("RGB").filter(
            ImageFilter.UnsharpMask(radius=0.5, percent=70, threshold=2)
        )
        r, g, b = rgb.split()
        _, _, _, a = resized.split()
        resized = Image.merge("RGBA", (r, g, b, a))
    elif size <= 48:
        rgb = resized.convert("RGB").filter(
            ImageFilter.UnsharpMask(radius=0.45, percent=35, threshold=3)
        )
        r, g, b = rgb.split()
        _, _, _, a = resized.split()
        resized = Image.merge("RGBA", (r, g, b, a))
    return resized


def png_bytes(img: Image.Image) -> bytes:
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def write_multi_dpi_ico(path: str, master: Image.Image, exact_128: Image.Image | None = None):
    """
    Write a standards-compliant 32-bit RGBA PNG-compressed Windows ICO containing
    every Windows 11 DPI layer: [16, 24, 32, 48, 64, 128, 256].
    """
    entries = []
    for sz in ICO_SIZES:
        layer = exact_128.copy() if (sz == 128 and exact_128 is not None) else resize_icon(master, sz)
        entries.append((sz, png_bytes(layer)))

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
    Create the MinPlayer Setup icon (512x512 RGBA):
    Official MinLogo v2.0 + 2x supersampled Sequoia Forest Emerald install-arrow badge.
    """
    base = resize_icon(master, 512)
    ss = 2
    W = 512 * ss
    badge_layer = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    draw = ImageDraw.Draw(badge_layer)

    cx, cy = int(W * 0.75), int(W * 0.75)
    rad = int(W * 0.21)

    shadow_layer = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    sdraw = ImageDraw.Draw(shadow_layer)
    sdraw.ellipse(
        [cx - rad - 14, cy - rad - 14, cx + rad + 14, cy + rad + 14],
        fill=(10, 14, 14, 210),
    )
    shadow_layer = shadow_layer.filter(ImageFilter.GaussianBlur(radius=18))
    badge_layer.alpha_composite(shadow_layer)

    # Forest Emerald (#22A06B) rim + Neutral Graphite (#111414) core
    draw.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], fill=(34, 160, 107, 255))
    inner_r = rad - int(W * 0.022)
    draw.ellipse(
        [cx - inner_r, cy - inner_r, cx + inner_r, cy + inner_r],
        fill=(17, 20, 20, 255),
    )

    stem_w = int(rad * 0.24)
    stem_top = cy - int(rad * 0.44)
    stem_bot = cy + int(rad * 0.08)
    draw.rounded_rectangle(
        [cx - stem_w // 2, stem_top, cx + stem_w // 2, stem_bot],
        radius=stem_w // 3,
        fill=(243, 245, 244, 255),
    )
    head_w = int(rad * 0.44)
    head_y = cy - int(rad * 0.02)
    tip_y = cy + int(rad * 0.40)
    draw.polygon(
        [(cx - head_w, head_y), (cx + head_w, head_y), (cx, tip_y)],
        fill=(243, 245, 244, 255),
    )
    bar_w = int(rad * 0.46)
    bar_y = cy + int(rad * 0.50)
    draw.rounded_rectangle(
        [cx - bar_w, bar_y - 9, cx + bar_w, bar_y + 9],
        radius=9,
        fill=(52, 199, 137, 255),
    )

    base.alpha_composite(badge_layer.resize((512, 512), Image.Resampling.LANCZOS))
    return base


def build_uninstall_variant(master: Image.Image) -> Image.Image:
    """
    Create the MinPlayer Uninstaller icon (512x512 RGBA):
    Official MinLogo v2.0 + 2x supersampled Sequoia Muted Rose uninstall badge.
    """
    base = resize_icon(master, 512)
    ss = 2
    W = 512 * ss
    badge_layer = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    draw = ImageDraw.Draw(badge_layer)

    cx, cy = int(W * 0.75), int(W * 0.75)
    rad = int(W * 0.21)

    shadow_layer = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    sdraw = ImageDraw.Draw(shadow_layer)
    sdraw.ellipse(
        [cx - rad - 14, cy - rad - 14, cx + rad + 14, cy + rad + 14],
        fill=(14, 10, 12, 210),
    )
    shadow_layer = shadow_layer.filter(ImageFilter.GaussianBlur(radius=18))
    badge_layer.alpha_composite(shadow_layer)

    # Muted Rose (#D96B82) rim + Neutral Graphite core
    draw.ellipse([cx - rad, cy - rad, cx + rad, cy + rad], fill=(217, 107, 130, 255))
    inner_r = rad - int(W * 0.022)
    draw.ellipse(
        [cx - inner_r, cy - inner_r, cx + inner_r, cy + inner_r],
        fill=(24, 16, 18, 255),
    )
    arm = int(rad * 0.34)
    stroke = int(rad * 0.16)
    draw.line([(cx - arm, cy - arm), (cx + arm, cy + arm)], fill=(255, 241, 242, 255), width=stroke)
    draw.line([(cx + arm, cy - arm), (cx - arm, cy + arm)], fill=(255, 241, 242, 255), width=stroke)
    cap_r = stroke // 2
    for px_c, py_c in [
        (cx - arm, cy - arm),
        (cx + arm, cy + arm),
        (cx + arm, cy - arm),
        (cx - arm, cy + arm),
    ]:
        draw.ellipse([px_c - cap_r, py_c - cap_r, px_c + cap_r, py_c + cap_r], fill=(255, 241, 242, 255))

    base.alpha_composite(badge_layer.resize((512, 512), Image.Resampling.LANCZOS))
    return base


def save_bmp_24(img: Image.Image, path: str):
    """Save uncompressed 24-bit Windows BMP (required by NSIS MUI2)."""
    img.convert("RGB").save(path, format="BMP")


def build_nsis_sidebar(master: Image.Image) -> Image.Image:
    """
    Render 164x314 Sequoia Neutral Graphite (#111414) + Forest Emerald & Deep Teal
    2-tone diagonal wash NSIS sidebar compositing the real MinLogo v2.0 mark.
    """
    w, h = 164, 314
    bg = Image.new("RGBA", (w, h), (17, 20, 20, 255))
    px = bg.load()
    for y in range(h):
        v = y / max(1, h - 1)
        for x in range(w):
            u = x / max(1, w - 1)
            # Calm 142-degree diagonal 2-tone wash: Forest Emerald -> Deep Teal -> Graphite
            diag = 0.62 * u + 0.38 * v
            em = max(0.0, 1.0 - diag * 1.45)
            tl = max(0.0, 1.0 - abs(diag - 0.55) * 2.1)
            r = 17.0 + em * (34 - 17) * 0.22 + tl * (26 - 17) * 0.18
            g = 20.0 + em * (160 - 20) * 0.16 + tl * (127 - 20) * 0.14
            b = 20.0 + em * (107 - 20) * 0.16 + tl * (142 - 20) * 0.15

            # Subtle airy translucent Sequoia card frame with 1px top specular hairline
            if 14 <= x <= w - 15 and 24 <= y <= h - 25:
                r = r * 0.80 + 26 * 0.20
                g = g * 0.80 + 30 * 0.20
                b = b * 0.80 + 31 * 0.20
                if y == 24:
                    r += 24
                    g += 28
                    b += 26
                elif x in (14, w - 15) or y == h - 25:
                    r += 14
                    g += 16
                    b += 16

            # Satin Forest Emerald -> Deep Teal hairline bar near bottom
            if 34 <= x <= w - 35 and h - 48 <= y <= h - 46:
                t = (x - 34) / max(1, (w - 69))
                r = 34 + (26 - 34) * t
                g = 160 + (127 - 160) * t
                b = 107 + (142 - 107) * t

            px[x, y] = (clamp(r), clamp(g), clamp(b), 255)

    emblem = resize_icon(master, 88)
    bg.alpha_composite(emblem, ((w - 88) // 2, 74))
    return bg


def build_nsis_header(emblem_src: Image.Image, uninstall: bool = False) -> Image.Image:
    """
    Render 150x57 Sequoia Neutral Graphite NSIS header with subtle Forest Emerald / Deep Teal
    (or Muted Rose for uninstaller) wash and crisp MinLogo v2.0 mark.
    """
    w, h = 150, 57
    bg = Image.new("RGBA", (w, h), (17, 20, 20, 255))
    px = bg.load()
    for y in range(h):
        v = y / max(1, h - 1)
        for x in range(w):
            u = x / max(1, w - 1)
            diag = 0.7 * u + 0.3 * v
            r, g, b = 17.0, 20.0, 20.0
            if uninstall:
                accent_w = max(0.0, 1.0 - diag * 1.1)
                r += accent_w * 42
                g += accent_w * 12
                b += accent_w * 18
            else:
                em = max(0.0, 1.0 - diag * 1.3)
                tl = max(0.0, 1.0 - abs(diag - 0.6) * 2.0)
                r += em * 8 + tl * 6
                g += em * 26 + tl * 18
                b += em * 16 + tl * 22
            if y == h - 1:
                r += 24
                g += 28
                b += 26
            px[x, y] = (clamp(r), clamp(g), clamp(b), 255)

    emblem = resize_icon(emblem_src, 42)
    bg.alpha_composite(emblem, (w - 48, (h - 42) // 2))
    return bg


def verify_all_outputs():
    """Strict automated verification of every generated ICO, PNG, BMP, and SVG file."""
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
            w_b, _h_b = struct.unpack("<BB", raw[6 + i * 16 : 8 + i * 16])
            found_sizes.append(256 if w_b == 0 else w_b)
        assert found_sizes == ICO_SIZES, f"Expected sizes {ICO_SIZES} in {p}, got {found_sizes}"

    png_checks = [
        (MASTER_PNG, 512),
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

    for p in [
        MARK_SVG,
        os.path.join(MAIN_PUBLIC, "favicon.svg"),
        os.path.join(BOOT_PUBLIC, "favicon.svg"),
    ]:
        assert os.path.exists(p) and os.path.getsize(p) > 200, f"Missing SVG {p}"


def generate_all(source_override: str | None = None):
    """
    Generate all MinPlayer brand assets strictly from MinLogo v2.0.
    If `source_override` is passed (e.g. a 512px/1024px PNG or logos-v2/minplayer.png),
    use it cleanly while preserving the crisp 128x128 MinLogo v2.0 reference when available.
    """
    if source_override:
        src_img = Image.open(source_override).convert("RGBA")
        master = resize_icon(src_img, 512)
        master.save(MASTER_PNG, "PNG", optimize=True)
    else:
        if os.path.exists(MASTER_PNG):
            master = resize_icon(Image.open(MASTER_PNG).convert("RGBA"), 512)
        elif os.path.exists(DEFAULT_MINLOGO_V2):
            master = resize_icon(Image.open(DEFAULT_MINLOGO_V2).convert("RGBA"), 512)
            master.save(MASTER_PNG, "PNG", optimize=True)
        else:
            raise FileNotFoundError(f"MinLogo v2.0 source not found: {MASTER_PNG}")

    exact_128: Image.Image | None = None
    if os.path.exists(DEFAULT_MINLOGO_V2):
        ref = Image.open(DEFAULT_MINLOGO_V2).convert("RGBA")
        if ref.size == (128, 128):
            exact_128 = ref

    # 1. Main App Tauri Icons
    master.save(os.path.join(MAIN_ICONS, "icon.png"), "PNG", optimize=True)
    resize_icon(master, 256).save(os.path.join(MAIN_ICONS, "128x128@2x.png"), "PNG", optimize=True)
    if exact_128 is not None and not source_override:
        shutil.copyfile(DEFAULT_MINLOGO_V2, os.path.join(MAIN_ICONS, "128x128.png"))
    else:
        resize_icon(master, 128).save(os.path.join(MAIN_ICONS, "128x128.png"), "PNG", optimize=True)
    resize_icon(master, 32).save(os.path.join(MAIN_ICONS, "32x32.png"), "PNG", optimize=True)
    write_multi_dpi_ico(os.path.join(MAIN_ICONS, "icon.ico"), master, exact_128=exact_128)

    # 2. Setup Bootstrapper & NSIS Installer Icon (MinLogo v2.0 + Emerald badge)
    setup_master = build_setup_badge_variant(master)
    write_multi_dpi_ico(os.path.join(MAIN_ICONS, "setup-icon.ico"), setup_master)
    resize_icon(master, 256).save(os.path.join(BOOT_ICONS, "128x128@2x.png"), "PNG", optimize=True)
    if exact_128 is not None and not source_override:
        shutil.copyfile(DEFAULT_MINLOGO_V2, os.path.join(BOOT_ICONS, "128x128.png"))
    else:
        resize_icon(master, 128).save(os.path.join(BOOT_ICONS, "128x128.png"), "PNG", optimize=True)
    resize_icon(master, 32).save(os.path.join(BOOT_ICONS, "32x32.png"), "PNG", optimize=True)
    write_multi_dpi_ico(os.path.join(BOOT_ICONS, "icon.ico"), setup_master)

    # 3. Uninstaller Icon (MinLogo v2.0 + Muted Rose badge)
    uninstall_master = build_uninstall_variant(master)
    write_multi_dpi_ico(os.path.join(MAIN_ICONS, "uninstall-icon.ico"), uninstall_master)

    # 4. NSIS 24-bit Bitmaps (Sequoia Neutral Graphite + Emerald/Teal + MinLogo v2.0)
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
    print("Generated & verified ALL MinPlayer MinLogo v2.0 + Sequoia brand assets!")


if __name__ == "__main__":
    override = sys.argv[1] if len(sys.argv) > 1 else None
    generate_all(override)
