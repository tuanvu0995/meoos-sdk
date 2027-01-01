#!/usr/bin/env python3
"""Pre-render the anti-aliased glyph atlases of the MeoOS GUI (gui/gfx_fontdata.c).
Usage: tools/genfont.py Regular.ttf Bold.ttf SemiBold.ttf > gui/gfx_fontdata.c
       tools/genfont.py --scaled Regular.ttf Bold.ttf SemiBold.ttf > gui/gfx_fontdata_scaled.inc
with the JetBrainsMono-*.ttf files. The second form renders the same faces and characters for the interface
sizes 90, 125 and 150 % (docs/ui-scale.md), packed (tools/atlaspack.py); gui/atlas_data.c includes it.
The three files are from one release: 2.305, fonts/ttf of github.com/JetBrains/JetBrainsMono.
JetBrains Mono is licensed under the SIL Open Font License 1.1 (https://www.jetbrains.com/lp/mono/).
The generated file contains only 8-bit coverage bitmaps of the glyphs, no font program.

The whole interface uses this one fixed-width family, so text that changes (a clock, a counter) never moves
what is next to it. JetBrains Mono advances 0.6 em; each face is rendered at the size that makes the advance
a whole number of pixels, and that advance is stored once per face (struct gfx_font.advance).

The body face also holds the box drawing characters and block elements (U+2500-259F). They are not taken from
the font but drawn by tools/boxglyphs.py into the face's character cell (advance x line height), so that
the lines of neighbouring cells meet. The bold face has none of its own: gfx.c shows the body face's there.
Needs Pillow."""
import os
import struct
import sys
from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import atlaspack    # noqa: E402
import boxglyphs    # noqa: E402

args = sys.argv[1:]
SCALED = args[:1] == ['--scaled']
regular, bold, semibold = args[SCALED:][:3]
PERCENTS = (90, 125, 150)                   # the order of gfx_fonts_scaled
LATIN = [(0x20, 0x7e), (0xa0, 0x24f), (0x1ea0, 0x1ef9), (0x2013, 0x2014), (0x2018, 0x201d), (0x2022, 0x2022),
         (0x2026, 0x2026), (0x2190, 0x2193), (0x2713, 0x2713), (0x2212, 0x2212), (0x25cf, 0x25cf)]
# The large face, for headings and for subtitles in Video: its glyphs are four times the size, so only ASCII, Latin-1,
# Latin Extended-A, Vietnamese and the punctuation of running text (107 KB more than ASCII alone)
LARGE = [(0x20, 0x7e), (0xa0, 0x17f), (0x1a0, 0x1b0), (0x1ea0, 0x1ef9), (0x2013, 0x2014), (0x2018, 0x201d),
         (0x2022, 0x2022), (0x2026, 0x2026)]
# For terminals (shell prompts, full-screen programs), in the faces a terminal uses: heavy right angle bracket,
# ballot x, heavy round-tipped arrow, all from the font; and the range that boxglyphs.py draws.
TERM = LATIN + [(0x276f, 0x276f), (0x2717, 0x2717), (0x279c, 0x279c)]
DRAWN = [(0x2500, 0x259f)]
# (name, font file, advance in pixels, ranges from the font, ranges drawn by code); the order is the GFX_* enum
# in include/gfx.h
FACES = [("body", regular, 8, TERM, DRAWN), ("bold", bold, 8, TERM, []), ("small", regular, 7, LATIN, []),
         ("large", bold, 16, LARGE, []),
         ("semibold", semibold, 7, LATIN, [])]   # the small face's cell and characters, heavier

def render(name, f, ranges, drawn, box=None, narrow=0):
    """The atlas of one face: its glyphs as (code, w, h, x, y, offset of the coverage) and the coverage.
    box: (cell width, cell height) of a scaled face, whose drawn characters are placed from the cell's top left.
    narrow: not 0 for a face rendered wider than its cell (fit): a font glyph whose ink reaches beyond narrow px is
    moved left and, where that is not enough, condensed to that width. Its rows stay as hinted."""
    asc, desc = f.getmetrics()
    missing = bytes(f.getmask('\uffff'))        # what the font draws for a character it does not have
    glyphs, blob = [], bytearray()
    for lo, hi in sorted(ranges + drawn):
        for cp in range(lo, hi + 1):
            ch = chr(cp)
            cw, chh = box if box else (round(f.size * 0.6), asc + desc + 2)     # the line box of gfx_text
            cell = boxglyphs.cell(cp, cw, chh) if (lo, hi) in drawn else None
            if cell is None and bytes(f.getmask(ch)) == missing:
                continue                        # not in the font: gfx.c draws '?' in its place
            if cell:
                l, t = (0, 0) if box else (0, -(asc + 1))
                w, h = cw, chh
            else:
                l, t, r, b = f.getbbox(ch, anchor='ls')
                w, h = max(r - l, 0), max(b - t, 0)
            data = b''
            if cell:
                im = Image.frombytes('L', (w, h), cell)
                bb = im.getbbox()               # as below: only the inked part is stored
                if bb:
                    im = im.crop(bb)
                    l, t, w, h = l + bb[0], t + bb[1], im.width, im.height
                    data = im.tobytes()
                else:
                    w = h = 0
            elif w and h:
                im = Image.new('L', (w, h), 0)
                ImageDraw.Draw(im).text((-l, -t), ch, font=f, fill=255, anchor='ls')
                bb = im.getbbox()               # store only the inked part of the cell
                if bb:
                    im = im.crop(bb)
                    l, t, w, h = l + bb[0], t + bb[1], im.width, im.height
                    if narrow and l + w > narrow:
                        if w > narrow:
                            im = im.resize((narrow, h), Image.LANCZOS)
                            w = narrow
                        l = narrow - w
                    data = im.tobytes()
                else:
                    w = h = 0
            glyphs.append((cp, w, h, l, t, len(blob)))
            blob += data
    # gfx.c finds ASCII by index: the printable ASCII characters are the first glyphs of every face, in order
    assert [g[0] for g in glyphs[:95]] == list(range(0x20, 0x7f)), name
    return glyphs, bytes(blob)


def c_face(out, name, glyphs, blob):
    """Append one face as the C arrays <name>_bits and <name>_glyphs."""
    out.append(f'static const uint8_t {name}_bits[{len(blob)}] = {{')
    for i in range(0, len(blob), 24):
        out.append('  ' + ','.join(str(x) for x in blob[i:i + 24]) + ',')
    out.append('};')
    out.append(f'static const struct gfx_glyph {name}_glyphs[{len(glyphs)}] = {{')
    for g in glyphs:
        out.append('  {%d,%d,%d,%d,%d,%d},' % g)
    out.append('};')


CAP_HEIGHT = 0.730                          # of the em, in JetBrains Mono


def fit(path, adv, percent):
    """The font for a face whose logical cell is adv px, at percent %. Returns the font, the narrowest real cell
    and the advance rendered for. It is the largest advance, in steps of 1/8 px up to the true adv * percent /
    100, at which every letter and digit fits that cell. Where that makes capitals more than half a pixel lower
    than true, the next whole pixel above the true advance is taken instead: only the small faces at 125 %
    (9 for 8.75), whose widest letters are then condensed to the narrowest cell (render)."""
    cell = adv * percent // 100
    true = adv * percent / 100
    size = true
    while True:
        f = ImageFont.truetype(path, size / 0.6)
        widths = [f.getbbox(c, anchor='ls') for c in 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789']
        if max(r - l for l, _, r, _ in widths) <= cell or size <= cell:
            break
        size -= 0.125
    if (true - size) / 0.6 * CAP_HEIGHT > 0.5:
        size = -(-adv * percent // 100)
        f = ImageFont.truetype(path, size / 0.6)
    return f, cell, size


def main_base():
    out = ['/* Generated by tools/genfont.py from JetBrains Mono (SIL OFL 1.1). Do not edit. */',
           '#include "gfx.h"', '']
    tables = []
    for name, path, adv, ranges, drawn in FACES:
        f = ImageFont.truetype(path, adv / 0.6)
        asc, desc = f.getmetrics()
        glyphs, blob = render(name, f, ranges, drawn)
        c_face(out, name, glyphs, blob)
        tables.append((name, asc, desc, adv, len(glyphs)))
    out.append('')
    out.append('const struct gfx_font gfx_fonts[GFX_FONT_COUNT] = {')
    for name, asc, desc, adv, count in tables:
        out.append('  { %s_glyphs, %d, %s_bits, %d, %d, %d },' % (name, count, name, asc, desc, adv))
    out.append('};')
    print('\n'.join(out))


def main_scaled():
    """Each size as one block: for every face its glyph table, as struct gfx_glyph lies in memory, and its
    coverage. The blocks are packed; the places of the faces in a block are not."""
    out = ['/* Generated by tools/genfont.py --scaled from JetBrains Mono (SIL OFL 1.1). Do not edit.',
           ' * Included by atlas_data.c. */', '']
    sets = []
    for percent in PERCENTS:
        block, faces = bytearray(), []
        for name, path, adv, ranges, drawn in FACES:
            f, cell, size = fit(path, adv, percent)
            asc, desc = f.getmetrics()
            base = ImageFont.truetype(path, adv / 0.6).getmetrics()
            height = -(-(sum(base) + 2) * percent // 100)
            glyphs, blob = render(f'{name}{percent}', f, ranges, drawn, box=(-(-adv * percent // 100), height),
                                  narrow=cell if size > adv * percent / 100 else 0)
            block += bytes(-len(block) % 4)
            table = len(block)
            for g in glyphs:
                block += struct.pack('<HBBbbxxI', *g)
            faces.append((table, len(block), len(glyphs), asc, desc, cell))
            block += blob
            sys.stderr.write(f'{percent:4} {name:9} cell {adv * percent / 100:6.2f} glyphs for advance {size}\n')
        out += atlaspack.c_array(f'atlas{percent}', bytes(block))
        sets.append((percent, len(block), atlaspack.checksum(block), faces))
    out.append('const struct gfx_packed gfx_packed_fonts[GFX_SCALED_COUNT] = {')
    for percent, raw, total, faces in sets:
        out.append('  { atlas%d, sizeof(atlas%d), %d, 0x%08x, {' % (percent, percent, raw, total))
        out += ['    { %d, %d, %d, %d, %d, %d },' % face for face in faces]
        out.append('  } },')
    out.append('};')
    print('\n'.join(out))


main_scaled() if SCALED else main_base()
