"""
Generate Borealis Obsidian artwork assets for MinPlayer NSIS installer & Aurora Setup Bootstrapper:
- src-tauri/icons/nsis-sidebar.bmp (164x314, 24-bit uncompressed BMP)
- src-tauri/icons/nsis-header.bmp (150x57, 24-bit uncompressed BMP)
- src-tauri/icons/nsis-uninstaller-header.bmp (150x57, 24-bit uncompressed BMP)
- src-tauri/icons/setup-icon.ico & uninstall-icon.ico
- setup-bootstrapper/src-tauri/icons/{32x32.png, 128x128.png, 128x128@2x.png, icon.ico}
"""
import math
import os
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAIN_ICONS = os.path.join(ROOT, "src-tauri", "icons")
BOOT_ICONS = os.path.join(ROOT, "setup-bootstrapper", "src-tauri", "icons")
os.makedirs(MAIN_ICONS, exist_ok=True)
os.makedirs(BOOT_ICONS, exist_ok=True)


def clamp(v: float) -> int:
    return max(0, min(255, int(round(v))))


def write_bmp_24(path: str, width: int, height: int, pixel_fn):
    row_stride = (width * 3 + 3) & ~3
    pad = row_stride - width * 3
    pixels = bytearray()
    # BMP stores rows bottom-up in BGR order
    for y in range(height - 1, -1, -1):
        for x in range(width):
            r, g, b = pixel_fn(x, y, width, height)
            pixels.extend((clamp(b), clamp(g), clamp(r)))
        if pad:
            pixels.extend(b"\x00" * pad)

    file_size = 14 + 40 + len(pixels)
    file_header = struct.pack("<2sIHHI", b"BM", file_size, 0, 0, 54)
    dib_header = struct.pack(
        "<IiiHHIIiiII",
        40,
        width,
        height,
        1,
        24,
        0,
        len(pixels),
        2835,
        2835,
        0,
        0,
    )
    with open(path, "wb") as f:
        f.write(file_header)
        f.write(dib_header)
        f.write(pixels)


def encode_png(size: int, pixel_fn) -> bytes:
    raw = bytearray()
    for y in range(size):
        raw.append(0)
        for x in range(size):
            r, g, b, a = pixel_fn(x, y, size)
            raw.extend((clamp(r), clamp(g), clamp(b), clamp(a)))

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    ihdr = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def write_ico(path: str, p32: bytes, p256: bytes):
    entries = [(32, p32), (0, p256)]
    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = 6 + 16 * len(entries)
    dirs = bytearray()
    body = bytearray()
    for sz, data in entries:
        dirs.extend(struct.pack("<BBBBHHII", sz, sz, 0, 0, 1, 32, len(data), offset))
        body.extend(data)
        offset += len(data)
    with open(path, "wb") as f:
        f.write(header)
        f.write(dirs)
        f.write(body)


def sidebar_pixel(x: int, y: int, w: int, h: int):
    u = x / w
    v = y / h
    # Deep obsidian base
    r, g, b = 6.0, 9.0, 18.0

    # Flowing Borealis Cyan + Sky + Indigo aurora curtains
    wave1 = math.exp(-(((v - (0.28 + 0.12 * math.sin(u * 3.8 + 0.6))) / 0.22) ** 2))
    wave2 = math.exp(-(((v - (0.58 + 0.14 * math.cos(u * 3.1 - 0.5))) / 0.26) ** 2))
    wave3 = math.exp(-(((v - (0.84 + 0.08 * math.sin(u * 4.2))) / 0.18) ** 2))

    r += wave1 * 28 + wave2 * 48 + wave3 * 92
    g += wave1 * 168 + wave2 * 135 + wave3 * 72
    b += wave1 * 156 + wave2 * 215 + wave3 * 225

    # Frosted glass central card silhouette
    if 16 <= x <= w - 16 and 28 <= y <= h - 28:
        r = r * 0.72 + 16
        g = g * 0.72 + 22
        b = b * 0.72 + 38
        # Specular hairline border
        if x in (16, w - 16) or y in (28, h - 28):
            boost = 75 if (y == 28 or x == 16) else 32
            r += boost
            g += boost + 8
            b += boost + 16

    # Glowing Aurora Prism emblem at upper-center (cx=82, cy=110)
    cx, cy = w * 0.5, h * 0.34
    rad = 34.0
    dx = (x - cx) / rad
    dy = (y - cy) / rad
    sq = (abs(dx) ** 4 + abs(dy) ** 4) ** 0.25
    # Ambient halo around emblem
    halo = math.exp(-((dx * dx + dy * dy) * 0.55)) * 0.55
    r += halo * 38
    g += halo * 165
    b += halo * 195
    if sq <= 1.0:
        r = 18 + 62 * (1 - dx * 0.5)
        g = 178 + 50 * (0.5 - dy * 0.5)
        b = 205 + 40 * (0.5 + dy * 0.5)
        if sq >= 0.88:
            r += 65
            g += 75
            b += 80
        # Glass play triangle
        px = dx * 1.35
        py = dy * 1.35
        if -0.45 <= px <= 0.72 and abs(py) <= (0.72 - px) * 0.66:
            r, g, b = 242, 250, 255

    # Subtle bottom progress bar ornament
    if 32 <= x <= w - 32 and h - 54 <= y <= h - 50:
        t = (x - 32) / max(1, (w - 64))
        r = 45 + 85 * t
        g = 212 - 70 * t
        b = 191 + 57 * t

    return r, g, b


def header_pixel(x: int, y: int, w: int, h: int, uninstall: bool = False):
    u = x / w
    v = y / h
    r, g, b = 7.0, 10.0, 20.0
    ribbon = math.exp(-(((v - (0.45 + 0.25 * math.sin(u * 4.4))) / 0.36) ** 2))
    if uninstall:
        r += ribbon * 175 + u * 35
        g += ribbon * 52
        b += ribbon * 118 + (1 - u) * 35
    else:
        r += ribbon * 34 + u * 55
        g += ribbon * 175 * (1 - u * 0.35)
        b += ribbon * 210

    # Specular bottom border
    if y == h - 1:
        r += 48
        g += 70
        b += 85

    # Mini Prism Emblem at right side
    cx, cy = w - 28.0, h * 0.5
    rad = 16.0
    dx = (x - cx) / rad
    dy = (y - cy) / rad
    sq = (abs(dx) ** 4 + abs(dy) ** 4) ** 0.25
    if sq <= 1.0:
        if uninstall:
            r, g, b = 220, 72, 118
        else:
            r = 35 + 60 * (0.5 + dy * 0.5)
            g = 195 + 30 * (0.5 - dx * 0.5)
            b = 225
        px = dx * 1.4
        py = dy * 1.4
        if -0.45 <= px <= 0.72 and abs(py) <= (0.72 - px) * 0.66:
            r, g, b = 245, 252, 255

    return r, g, b


def setup_icon_pixel(x: int, y: int, size: int, uninstall: bool = False):
    cx = cy = (size - 1) / 2.0
    r_max = size * 0.46
    nx = (x - cx) / r_max
    ny = (y - cy) / r_max
    d = (abs(nx) ** 4 + abs(ny) ** 4) ** 0.25

    # Optional bottom-right install badge circle (for setup-icon)
    bx = (x - size * 0.74) / (size * 0.22)
    by = (y - size * 0.74) / (size * 0.22)
    bd = math.hypot(bx, by)
    if not uninstall and bd <= 1.0:
        aa = min(1.0, max(0.0, (1.0 - bd) * size * 0.16))
        r, g, b = 15, 24, 46
        if bd >= 0.84:
            r, g, b = 95, 232, 224
        # Crisp downward install arrow inside badge
        in_stem = abs(bx) <= 0.15 and -0.46 <= by <= 0.15
        in_head = 0.0 <= by <= 0.48 and abs(bx) <= (0.48 - by) * 0.95
        if in_stem or in_head:
            r, g, b = 240, 252, 255
        return r, g, b, 255 * aa

    if d > 1.0:
        return 0, 0, 0, 0

    aa = min(1.0, max(0.0, (1.0 - d) * size * 0.18))
    u = x / size
    v = y / size
    wave = math.sin(u * 4.5 + v * 2.2) * 0.5 + 0.5
    if uninstall:
        r = 38 + 165 * (1 - u * 0.4) + 30 * wave
        g = 18 + 38 * (1 - v)
        b = 58 + 110 * v
    else:
        r = 12 + 48 * (1 - u) * v + 95 * (v * u) * wave
        g = 22 + 190 * (1 - v * 0.62) * (0.4 + 0.6 * u) + 28 * wave
        b = 42 + 195 * (0.55 + 0.45 * v)

    rim = max(0.0, 1.0 - abs(d - 0.93) * 14.0) * (1.0 - v * 0.45)
    r = min(255, r + 125 * rim)
    g = min(255, g + 145 * rim)
    b = min(255, b + 155 * rim)

    px = (x - cx) / (size * 0.27)
    py = (y - cy) / (size * 0.27)
    if -0.45 <= px <= 0.72 and abs(py) <= (0.72 - px) * 0.66:
        r = min(255, r * 0.18 + 235)
        g = min(255, g * 0.18 + 248)
        b = min(255, b * 0.18 + 255)

    return r, g, b, 255 * aa


def main():
    sidebar = os.path.join(MAIN_ICONS, "nsis-sidebar.bmp")
    header = os.path.join(MAIN_ICONS, "nsis-header.bmp")
    un_header = os.path.join(MAIN_ICONS, "nsis-uninstaller-header.bmp")

    write_bmp_24(sidebar, 164, 314, sidebar_pixel)
    write_bmp_24(header, 150, 57, lambda x, y, w, h: header_pixel(x, y, w, h, False))
    write_bmp_24(un_header, 150, 57, lambda x, y, w, h: header_pixel(x, y, w, h, True))

    p32 = encode_png(32, lambda x, y, s: setup_icon_pixel(x, y, s, False))
    p128 = encode_png(128, lambda x, y, s: setup_icon_pixel(x, y, s, False))
    p256 = encode_png(256, lambda x, y, s: setup_icon_pixel(x, y, s, False))

    write_ico(os.path.join(MAIN_ICONS, "setup-icon.ico"), p32, p256)
    open(os.path.join(BOOT_ICONS, "32x32.png"), "wb").write(p32)
    open(os.path.join(BOOT_ICONS, "128x128.png"), "wb").write(p128)
    open(os.path.join(BOOT_ICONS, "128x128@2x.png"), "wb").write(p256)
    write_ico(os.path.join(BOOT_ICONS, "icon.ico"), p32, p256)

    u32 = encode_png(32, lambda x, y, s: setup_icon_pixel(x, y, s, True))
    u256 = encode_png(256, lambda x, y, s: setup_icon_pixel(x, y, s, True))
    write_ico(os.path.join(MAIN_ICONS, "uninstall-icon.ico"), u32, u256)

    # Verify generated BMP headers
    for path, ew, eh in [(sidebar, 164, 314), (header, 150, 57), (un_header, 150, 57)]:
        data = open(path, "rb").read(30)
        sig, _, _, _, _, _, w, h, _, bpp = struct.unpack("<2sIHHI IiiHH", data)
        assert sig == b"BM" and w == ew and h == eh and bpp == 24, f"Invalid BMP {path}"

    print("Generated & verified all Borealis Obsidian setup bitmaps and icons successfully!")


if __name__ == "__main__":
    main()
