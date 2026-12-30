"""Turn Dota's compiled icon textures (.vtex_c) into small PNG files.

Only what the ability icons need: one image in DXT5, plain BGRA or PNG, in Valve's
resource container.
Source2Viewer-CLI decodes every format, but needs its image library next to it.
"""

import struct
import zlib

DXT5, PNG_RGBA, BGRA = 2, 16, 28


def _ycocg(rgb, alpha):
    """Most icons keep their brightness in the alpha channel and their colour in the others,
    which loses less in DXT5; blue says how much the colour was scaled up."""
    scale = (rgb[2] >> 3) + 1
    co, cg = (rgb[0] - 128) / scale, (rgb[1] - 128) / scale
    return bytes(max(0, min(255, round(v))) for v in (alpha + co - cg, alpha + cg, alpha - co - cg))


def _alphas(block):
    a, b = block[0], block[1]
    if a > b:
        steps = [a, b] + [((7 - i) * a + i * b) // 7 for i in range(1, 7)]
    else:
        steps = [a, b] + [((5 - i) * a + i * b) // 5 for i in range(1, 5)] + [0, 255]
    bits = int.from_bytes(block[2:8], "little")
    return [steps[bits >> 3 * i & 7] for i in range(16)]


def _dxt5(data, width, height, ycocg):
    """RGB rows of a DXT5 image. The icons are opaque, so a plain alpha is ignored."""
    rows = [bytearray(3 * width) for _ in range(height)]
    pos = 0
    for by in range(0, height, 4):
        for bx in range(0, width, 4):
            c0, c1, bits = struct.unpack_from("<HHI", data, pos + 8)
            alphas = _alphas(data[pos : pos + 8]) if ycocg else None
            pos += 16
            a, b = (
                ((c >> 11) * 255 // 31, (c >> 5 & 63) * 255 // 63, (c & 31) * 255 // 31) for c in (c0, c1)
            )
            palette = (
                a,
                b,
                tuple((2 * x + y) // 3 for x, y in zip(a, b)),
                tuple((x + 2 * y) // 3 for x, y in zip(a, b)),
            )
            for i in range(16):
                x, y = bx + i % 4, by + i // 4
                if x < width and y < height:
                    rgb = palette[bits >> 2 * i & 3]
                    rows[y][3 * x : 3 * x + 3] = _ycocg(rgb, alphas[i]) if ycocg else bytes(rgb)
    return rows


def _bgra(data, width, height):
    rows = []
    for y in range(height):
        row, line = bytearray(3 * width), data[4 * width * y : 4 * width * (y + 1)]
        row[0::3], row[1::3], row[2::3] = line[2::4], line[1::4], line[0::4]
        rows.append(row)
    return rows


def _shrink(rows, size):
    """The rows averaged down to size x size, when they are a whole number of times that."""
    step = len(rows) // size
    if step <= 1 or len(rows) != size * step or len(rows[0]) != 3 * size * step:
        return rows
    area = step * step
    return [
        bytearray(
            sum(rows[y * step + j][3 * (x * step + i) + c] for j in range(step) for i in range(step)) // area
            for x in range(size)
            for c in range(3)
        )
        for y in range(size)
    ]


def _png(rows):
    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    header = struct.pack(">IIBBBBB", len(rows[0]) // 3, len(rows), 8, 2, 0, 0, 0)
    pixels = b"".join(b"\0" + bytes(row) for row in rows)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header) + chunk(b"IDAT", zlib.compress(pixels, 9)) + chunk(b"IEND", b"")


def to_png(path, size):
    """The icon at `path` as a PNG of at most size x size, or None for another format."""
    data = path.read_bytes()
    resource_size, _, _, blocks, count = struct.unpack_from("<IHHII", data)
    for i in range(count):
        entry = 8 + blocks + 12 * i
        if data[entry : entry + 4] == b"DATA":
            info = entry + 4 + struct.unpack_from("<I", data, entry + 4)[0]
            width, height = struct.unpack_from("<HH", data, info + 20)
            pixels, kind = data[resource_size:], data[info + 26]
            if kind == PNG_RGBA:
                return pixels
            if kind not in (DXT5, BGRA):
                return None
            if kind == DXT5:
                # The compiler notes the conversion among the resource's texts.
                rows = _dxt5(pixels, width, height, b"YCoCg" in data[:resource_size])
            else:
                rows = _bgra(pixels, width, height)
            return _png(_shrink(rows, size))
    return None
