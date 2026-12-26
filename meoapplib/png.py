"""PPM (what QEMU's screendump writes) to PNG, with the standard library only."""
import struct
import zlib


def ppm_to_png(ppm_path, png_path):
    """Convert a binary PPM (P6, 8 bits per channel) to an RGB PNG. Returns (width, height)."""
    with open(ppm_path, "rb") as f:
        data = f.read()
    fields, pos = [], 0
    while len(fields) < 4:                              # "P6", width, height, maximum: separated by white space
        while data[pos:pos + 1].isspace():
            pos += 1
        if data[pos:pos + 1] == b"#":
            pos = data.index(b"\n", pos) + 1
            continue
        end = pos
        while not data[end:end + 1].isspace():
            end += 1
        fields.append(data[pos:end])
        pos = end
    width, height = int(fields[1]), int(fields[2])
    if fields[0] != b"P6" or fields[3] != b"255" or len(data) < pos + 1 + width * height * 3:
        raise ValueError("not an 8-bit binary PPM: %s" % ppm_path)
    pixels, row = data[pos + 1:], width * 3
    raw = b"".join(b"\0" + pixels[y * row:(y + 1) * row] for y in range(height))      # filter 0 on every line

    def chunk(kind, body):
        return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body))

    with open(png_path, "wb") as f:
        f.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) +
                chunk(b"IDAT", zlib.compress(raw, 6)) + chunk(b"IEND", b""))
    return width, height
