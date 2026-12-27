#!/usr/bin/env python3
"""Make a MeoOS app icon (.c3icon, format 3) from PNG pictures. Standard library only.

  c3icon.py PICTURE.png -o app.c3icon                       a square picture, cut to the tile
  c3icon.py --glyph GLYPH.png --colours '#5FB4F7' '#2C6BE0' -o app.c3icon
                                                            a white glyph on a two-colour tile
  add --preview out.png to look at the five sizes

A picture is square (96 px or more, scaled down), or a strip of 216x96 px that holds one drawing for each size:
16, 24, 32, 48 and 96 px, side by side from the left, top aligned. The strip gives control over the small sizes.

File layout, 14408 bytes, little-endian:
     0  "C3IC", version (3), three zero bytes
     8  256 colours, 4 bytes each: blue, green, red, alpha (not premultiplied); colour 0 is transparent
  1032  one byte per pixel (a colour number), rows from the top: 16x16, 24x24, 32x32, 48x48, 96x96
Pixels outside the tile must use colour 0; the installer refuses an icon that breaks this.
"""
import argparse
import struct
import zlib

MAGIC, VERSION = b'C3IC', 3
SIZES = (16, 24, 32, 48, 96)
STRIP = (sum(SIZES), max(SIZES))
ICON_BYTES = 8 + 1024 + sum(s * s for s in SIZES)
CLEAR = (0, 0, 0, 0)


class IconError(ValueError):
    pass


# ---- PNG -------------------------------------------------------------------------------------------------------------

def read_png(path):
    """Return (width, height, rows of (r, g, b, a)). Reads 8-bit PNGs that are not interlaced."""
    with open(path, 'rb') as f:
        data = f.read()
    if data[:8] != b'\x89PNG\r\n\x1a\n':
        raise IconError(f'{path}: not a PNG file')
    pos, body, plte, trns, head = 8, b'', b'', b'', None
    while pos + 8 <= len(data):
        length, kind = struct.unpack('>I4s', data[pos:pos + 8])
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if kind == b'IHDR':
            head = struct.unpack('>IIBBBBB', chunk)
        elif kind == b'PLTE':
            plte = chunk
        elif kind == b'tRNS':
            trns = chunk
        elif kind == b'IDAT':
            body += chunk
    if head is None:
        raise IconError(f'{path}: damaged PNG file')
    w, h, depth, colour, _, _, interlace = head
    step = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}.get(colour)
    if depth != 8 or interlace or step is None:
        raise IconError(f'{path}: save it as an 8-bit PNG without interlacing')
    if not 1 <= w <= 4096 or not 1 <= h <= 4096:
        raise IconError(f'{path}: too large')
    try:
        raw = zlib.decompress(body)
    except zlib.error as e:
        raise IconError(f'{path}: damaged PNG file') from e
    stride = w * step
    if len(raw) < h * (stride + 1):
        raise IconError(f'{path}: damaged PNG file')
    if colour == 3:
        table = [tuple(plte[i:i + 3]) + (trns[i // 3] if i // 3 < len(trns) else 255,) for i in range(0, len(plte), 3)]
    rows, prev = [], bytearray(stride)
    for y in range(h):
        start = y * (stride + 1)
        line = _unfilter(raw[start], bytearray(raw[start + 1:start + 1 + stride]), prev, step)
        prev = line
        if colour == 0:
            rows.append([(v, v, v, 255) for v in line])
        elif colour == 2:
            rows.append([(line[i], line[i + 1], line[i + 2], 255) for i in range(0, stride, 3)])
        elif colour == 3:
            rows.append([table[v] for v in line])
        elif colour == 4:
            rows.append([(line[i], line[i], line[i], line[i + 1]) for i in range(0, stride, 2)])
        else:
            rows.append([tuple(line[i:i + 4]) for i in range(0, stride, 4)])
    return w, h, rows


def _unfilter(kind, line, prev, step):
    for i in range(len(line)):
        a = line[i - step] if i >= step else 0
        b = prev[i]
        if kind == 1:
            line[i] = (line[i] + a) & 255
        elif kind == 2:
            line[i] = (line[i] + b) & 255
        elif kind == 3:
            line[i] = (line[i] + (a + b) // 2) & 255
        elif kind == 4:
            c = prev[i - step] if i >= step else 0
            pa, pb, pc = abs(b - c), abs(a - c), abs(a + b - 2 * c)
            line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
    return line


def write_png(path, rows):
    raw = b''.join(b'\0' + bytes(v for p in row for v in p) for row in rows)

    def chunk(kind, body):
        return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))
    with open(path, 'wb') as f:
        f.write(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', len(rows[0]), len(rows), 8, 6, 0, 0, 0))
                + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b''))


# ---- drawing ---------------------------------------------------------------------------------------------------------

def tile_mask(size, power=4.6, fine=16):
    """Coverage (0-255) of the app tile, a superellipse over the whole square, as rows."""
    half, n = size / 2, size * fine
    ends = []                                           # first covered sample of each fine row, from the left
    for y in range(n):
        v = abs((y + .5) / fine - half) / half
        ends.append(round((half - half * (1 - v ** power) ** (1 / power)) * fine))
    mask = []
    for y in range(size):
        row = [0] * size
        for e in ends[y * fine:(y + 1) * fine]:
            for x in range(size):
                left, right = max(x * fine, e), min((x + 1) * fine, n - e)
                row[x] += max(0, right - left)
        mask.append([round(v * 255 / (fine * fine)) for v in row])
    return mask


def scale(rows, size):
    """Area-average a square picture to size x size."""
    n = len(rows)
    if n == size:
        return [list(r) for r in rows]
    spans = []
    for i in range(size):
        a, b = i * n / size, (i + 1) * n / size
        spans.append([(k, min(b, k + 1) - max(a, k)) for k in range(int(a), min(n, int(b) + 1)) if min(b, k + 1) > max(a, k)])
    out = []
    for ys in spans:
        line = []
        for xs in spans:
            r = g = b = a = area = 0.0
            for y, wy in ys:
                for x, wx in xs:
                    p, w = rows[y][x], wy * wx
                    area += w
                    w *= p[3]
                    a += w
                    r += w * p[0]
                    g += w * p[1]
                    b += w * p[2]
            line.append((round(r / a), round(g / a), round(b / a), round(a / area)) if a else CLEAR)
        out.append(line)
    return out


def drawings(path):
    """Read a square picture or a 216x96 strip as one drawing per size."""
    w, h, rows = read_png(path)
    if (w, h) == STRIP:
        out, x = [], 0
        for s in SIZES:
            out.append([row[x:x + s] for row in rows[:s]])
            x += s
        return out
    if w != h or w < max(SIZES):
        raise IconError(f'{path}: use a square picture of at least 96x96 px, or a strip of {STRIP[0]}x{STRIP[1]} px')
    return [scale(rows, s) for s in SIZES]


def cut_to_tile(pictures):
    """Cut every picture to the tile. A picture that does not fill the tile stays transparent there."""
    out = []
    for rows in pictures:
        mask = tile_mask(len(rows))
        out.append([[(*p[:3], a) if (a := min(p[3], m)) else CLEAR for p, m in zip(row, ms)]
                    for row, ms in zip(rows, mask)])
    return out


def glyph_on_tile(glyphs, start, end):
    """Put a glyph (its colours and transparency) on a tile with a gradient from the top left to the bottom right."""
    out = []
    for rows in glyphs:
        size = len(rows)
        out.append([])
        for y, row in enumerate(rows):
            line = []
            for x, p in enumerate(row):
                t = (x + y + 1) / (2 * size)
                line.append(tuple(round(p[i] * p[3] / 255 + (a + (b - a) * t) * (1 - p[3] / 255))
                                  for i, (a, b) in enumerate(zip(start, end))) + (255,))
            out[-1].append(line)
    return cut_to_tile(out)


# ---- format 2 --------------------------------------------------------------------------------------------------------

# the accents of format 2 and its two glyph colours, as include/uitheme.h has them
V2_ACCENTS = ((0xC9, 0x8F, 0xB0), (0x81, 0xA1, 0xC1), (0x8F, 0xBC, 0xBB), (0xA3, 0xBE, 0x8C), (0xEB, 0xCB, 0x8B), (0xBF, 0x61, 0x6A))
V2_DARK, V2_LIGHT = (0x2B, 0x30, 0x3B), (0xF7, 0xF4, 0xEC)


def from_v2(data):
    """The five pictures of a format 2 icon (include/appicon.h), so that packages are written in format 3 only."""
    def mix(a, b, k):
        return tuple((a[i] * (5 - k) + b[i] * k + 2) // 5 for i in range(3))
    tile = V2_ACCENTS[data[5]]
    values = [tile] + [mix(tile, V2_DARK, k) for k in range(1, 6)] + [mix(tile, V2_LIGHT, k) for k in range(1, 6)]
    values += [mix(V2_DARK, V2_LIGHT, k) for k in range(1, 5)] + [V2_DARK]
    masks, at = {}, 8
    for size in (16, 32, 64):
        flat = [values[v] + (255,) for byte in data[at:at + size * size // 2] for v in (byte >> 4, byte & 15)]
        masks[size] = [flat[y * size:(y + 1) * size] for y in range(size)]
        at += size * size // 2
    return cut_to_tile([masks[16], scale(masks[32], 24), masks[32], scale(masks[64], 48), scale(masks[64], 96)])


# ---- colours and file ------------------------------------------------------------------------------------------------

def quantise(counts, limit):
    """Reduce {(r, g, b, a): count} to at most `limit` colours. Returns (palette, {colour: index}).

    Splits the group with the largest squared error at its mean, along its widest channel. Colours are compared
    premultiplied, so nearly transparent pixels weigh little."""
    def group(items):
        n = sum(c for _, c in items)
        mean = [sum(p[i] * c for p, c in items) / n for i in range(4)]
        err = [sum((p[i] - mean[i]) ** 2 * c for p, c in items) for i in range(4)]
        return sum(err), err.index(max(err)), mean, items
    source = {tuple(v * p[3] / 255 for v in p[:3]) + (p[3],): p for p in counts}
    groups = [group([(q, counts[p]) for q, p in source.items()])]
    while len(groups) < limit:
        k = max(range(len(groups)), key=lambda i: groups[i][0])
        error, axis, mean, items = groups[k]
        if error < 1e-6:
            break
        groups[k] = group([e for e in items if e[0][axis] <= mean[axis]])
        groups.append(group([e for e in items if e[0][axis] > mean[axis]]))
    palette, index = [], {}
    for i, (_, _, mean, items) in enumerate(groups):
        a = max(mean[3], 1)
        palette.append(tuple(min(255, round(v * 255 / a)) for v in mean[:3]) + (max(1, round(a)),))
        index.update((source[q], i) for q, _ in items)
    return palette, index


def pack(pictures):
    """Five pictures of RGBA rows -> the bytes of a .c3icon file."""
    if [len(p) for p in pictures] != list(SIZES):
        raise IconError('an icon has five sizes')
    pixels = [p if p[3] else CLEAR for rows in pictures for row in rows for p in row]
    counts = {}
    for p in pixels:
        if p[3]:
            counts[p] = counts.get(p, 0) + 1
    if not counts:
        raise IconError('the picture is empty')
    palette, index = quantise(counts, 255)
    index = {p: i + 1 for p, i in index.items()}
    index[CLEAR] = 0
    table = [CLEAR] + palette + [CLEAR] * (255 - len(palette))
    return (MAGIC + bytes((VERSION, 0, 0, 0)) + b''.join(bytes((b, g, r, a)) for r, g, b, a in table)
            + bytes(index[p] for p in pixels))


def unpack(data):
    """The reverse of pack()."""
    if len(data) != ICON_BYTES or data[:5] != MAGIC + bytes((VERSION,)):
        raise IconError('not a version 3 icon')
    table = [(data[i + 2], data[i + 1], data[i], data[i + 3]) for i in range(8, 1032, 4)]
    out, pos = [], 1032
    for s in SIZES:
        out.append([[table[v] for v in data[pos + y * s:pos + (y + 1) * s]] for y in range(s)])
        pos += s * s
    return out


def strip(pictures):
    """Five pictures side by side, as one 216x96 picture."""
    return [[p for rows in pictures for p in (rows[y] if y < len(rows) else [CLEAR] * len(rows))] for y in range(STRIP[1])]


def colour(text):
    value = text.lstrip('#')
    try:
        if len(value) != 6:
            raise ValueError
        return tuple(int(value[i:i + 2], 16) for i in (0, 2, 4))
    except ValueError:
        raise argparse.ArgumentTypeError(f'{text}: write a colour as #RRGGBB') from None


def main():
    p = argparse.ArgumentParser(description='Make a MeoOS app icon.')
    p.add_argument('picture', nargs='?', help='square PNG, or a 216x96 strip')
    p.add_argument('--glyph', help='white glyph on a transparent background, square PNG or strip')
    p.add_argument('--colours', nargs=2, type=colour, metavar=('FROM', 'TO'), help='tile colours, top left and bottom right')
    p.add_argument('-o', '--output', required=True)
    p.add_argument('--preview', help='also write the five sizes as a PNG')
    a = p.parse_args()
    if bool(a.picture) == bool(a.glyph) or bool(a.glyph) != bool(a.colours):
        p.error('give a picture, or --glyph with --colours')
    try:
        data = pack(glyph_on_tile(drawings(a.glyph), *a.colours) if a.glyph else cut_to_tile(drawings(a.picture)))
    except (IconError, OSError) as e:
        p.exit(1, f'c3icon: {e}\n')
    with open(a.output, 'wb') as f:
        f.write(data)
    if a.preview:
        write_png(a.preview, strip(unpack(data)))


if __name__ == '__main__':
    main()
