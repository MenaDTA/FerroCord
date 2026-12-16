#!/usr/bin/env python3
"""Draws FerroCord's icon and writes assets/icon.ico and assets/icon-64.rgba.

Needs only the Python standard library. Run it again after changing the design.
"""
import pathlib
import struct
import zlib

OUT = pathlib.Path(__file__).parent
SAMPLES = 4  # supersampling per axis, for smooth edges


def shape(x, y):
    """Colour at a point of the unit square as (r, g, b, a), a in 0..1."""
    # Rounded tile.
    px, py = abs(x - 0.5) - (0.46 - 0.22), abs(y - 0.5) - (0.46 - 0.22)
    inside = (max(px, 0) ** 2 + max(py, 0) ** 2) ** 0.5 - 0.22 <= 0
    if not inside:
        return (0, 0, 0, 0)
    # The letter F.
    bars = ((0.33, 0.25, 0.45, 0.76), (0.33, 0.25, 0.70, 0.37), (0.33, 0.46, 0.62, 0.57))
    if any(x0 <= x <= x1 and y0 <= y <= y1 for x0, y0, x1, y1 in bars):
        return (255, 255, 255, 1)
    # Tile gradient, Discord blurple.
    t = y
    return (0x6B + (0x4A - 0x6B) * t, 0x77 + (0x56 - 0x77) * t, 0xF5 + (0xDC - 0xF5) * t, 1)


def render(size):
    """size x size straight-alpha RGBA bytes."""
    out = bytearray()
    for j in range(size):
        for i in range(size):
            r = g = b = a = 0.0
            for sj in range(SAMPLES):
                for si in range(SAMPLES):
                    cr, cg, cb, ca = shape((i + (si + 0.5) / SAMPLES) / size, (j + (sj + 0.5) / SAMPLES) / size)
                    r, g, b, a = r + cr * ca, g + cg * ca, b + cb * ca, a + ca
            n = SAMPLES * SAMPLES
            if a:
                out += bytes((round(r / a), round(g / a), round(b / a), round(255 * a / n)))
            else:
                out += bytes(4)
    return bytes(out)


def png(size, rgba):
    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    rows = b"".join(b"\x00" + rgba[y * size * 4:(y + 1) * size * 4] for y in range(size))
    header = struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(rows, 9)) + chunk(b"IEND", b"")


def dib(size, rgba):
    """An icon image stored as a bottom-up 32-bit bitmap plus an (unused) AND mask."""
    header = struct.pack("<IiiHHIIiiII", 40, size, size * 2, 1, 32, 0, 0, 0, 0, 0, 0)
    rows = b""
    for y in reversed(range(size)):
        row = rgba[y * size * 4:(y + 1) * size * 4]
        rows += b"".join(bytes((row[k + 2], row[k + 1], row[k], row[k + 3])) for k in range(0, len(row), 4))
    mask = bytes(((size + 31) // 32 * 4) * size)
    return header + rows + mask


def ico(images):
    """images: list of (size, payload bytes)."""
    head = struct.pack("<HHH", 0, 1, len(images))
    offset = 6 + 16 * len(images)
    entries, data = b"", b""
    for size, payload in images:
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(payload), offset)
        data += payload
        offset += len(payload)
    return head + entries + data


images = []
for size in (16, 32, 48, 64, 256):
    rgba = render(size)
    images.append((size, png(size, rgba) if size == 256 else dib(size, rgba)))
    if size == 64:
        (OUT / "icon-64.rgba").write_bytes(rgba)
(OUT / "icon.ico").write_bytes(ico(images))
print("wrote icon.ico and icon-64.rgba")
