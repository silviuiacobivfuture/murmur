#!/usr/bin/env python3
"""Makes the page's font and icons from the ones the window uses.

    python3 tools/assets.py <folder of egui-phosphor>

Writes page/sans.woff, with only the Latin letters and signs, and
page/icons.js. Needs nothing but Python. Run it again after adding an icon to
the window; the results are committed.
"""

import re
import struct
import sys
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent.parent
WINDOW = HERE.parent / "murmur-window"
# Latin, punctuation, currency, arrows and common signs. Anything else is
# shown in the reader's own fonts.
KEEP = [(0x20, 0x24F), (0x2B0, 0x2FF), (0x1E00, 0x1EFF), (0x2010, 0x2027), (0x2030, 0x205E),
        (0x2070, 0x209F), (0x20A0, 0x20BF), (0x2100, 0x214F), (0x2190, 0x21FF), (0x2200, 0x22FF),
        (0x25A0, 0x25FF), (0x2713, 0x2717)]


class Font:
    def __init__(self, path):
        self.data = data = path.read_bytes()
        count = struct.unpack_from(">H", data, 4)[0]
        self.tables = {}
        for index in range(count):
            tag, _, offset, length = struct.unpack_from(">4sIII", data, 12 + 16 * index)
            self.tables[tag.decode()] = data[offset:offset + length]
        head, count = self.tables["head"], struct.unpack_from(">H", self.tables["maxp"], 4)[0]
        self.em = struct.unpack_from(">H", head, 18)[0]
        long = struct.unpack_from(">h", head, 50)[0]
        loca = struct.unpack_from(f">{count + 1}{'I' if long else 'H'}", self.tables["loca"])
        self.loca = loca if long else [2 * place for place in loca]
        self.count = count

    def characters(self):
        """The glyph of each character, from the first Unicode table."""
        cmap = self.tables["cmap"]
        found = {}
        for index in range(struct.unpack_from(">H", cmap, 2)[0]):
            offset = struct.unpack_from(">I", cmap, 8 + 8 * index)[0]
            form = struct.unpack_from(">H", cmap, offset)[0]
            if form == 12:
                groups = struct.unpack_from(">I", cmap, offset + 12)[0]
                for group in range(groups):
                    first, last, glyph = struct.unpack_from(">III", cmap, offset + 16 + 12 * group)
                    found.update({c: glyph + c - first for c in range(first, last + 1)})
            elif form == 4:
                half = struct.unpack_from(">H", cmap, offset + 6)[0] // 2
                read = lambda place: struct.unpack_from(f">{half}H", cmap, offset + place)
                ends, starts = read(14), read(16 + 2 * half)
                deltas, ranges = read(16 + 4 * half), read(16 + 6 * half)
                for s, (end, start, delta, jump) in enumerate(zip(ends, starts, deltas, ranges)):
                    for c in range(start, min(end, 0xFFFE) + 1):
                        glyph = c
                        if jump:
                            place = offset + 16 + 6 * half + 2 * s + jump + 2 * (c - start)
                            glyph = struct.unpack_from(">H", cmap, place)[0]
                        if glyph or not jump:
                            found.setdefault(c, (glyph + delta) & 0xFFFF)
        return found

    def glyph(self, index):
        return self.tables["glyf"][self.loca[index]:self.loca[index + 1]]

    def parts(self, index):
        """The glyphs that a composite glyph is made of."""
        glyph, place, parts = self.glyph(index), 10, []
        if not glyph or struct.unpack_from(">h", glyph)[0] >= 0:
            return parts
        while True:
            flags, part = struct.unpack_from(">HH", glyph, place)
            parts.append(part)
            place += 4 + (4 if flags & 1 else 2)
            place += 2 if flags & 8 else 4 if flags & 0x40 else 8 if flags & 0x80 else 0
            if not flags & 0x20:
                return parts


def character_table(characters):
    groups = []
    for c, glyph in sorted(characters.items()):
        if groups and groups[-1][1] == c - 1 and groups[-1][2] + c - groups[-1][0] == glyph:
            groups[-1][1] = c
        else:
            groups.append([c, c, glyph])
    body = b"".join(struct.pack(">III", *group) for group in groups)
    head = struct.pack(">HHHHI", 0, 1, 3, 10, 12)
    return head + struct.pack(">HHIII", 12, 0, 16 + len(body), 0, len(groups)) + body


def smaller(font):
    """The font with empty outlines for everything that is not needed."""
    characters = {c: g for c, g in font.characters().items()
                  if any(first <= c <= last for first, last in KEEP)}
    keep, left = {0}, list(characters.values())
    while left:
        glyph = left.pop()
        if glyph not in keep:
            keep.add(glyph)
            left.extend(font.parts(glyph))

    glyf, loca = b"", [0]
    for index in range(font.count):
        glyf += font.glyph(index) if index in keep else b""
        glyf += b"\0" * (-len(glyf) % 4)
        loca.append(len(glyf))

    gvar = font.tables["gvar"]
    flags, start = struct.unpack_from(">HI", gvar, 14)
    offsets = struct.unpack_from(f">{font.count + 1}{'I' if flags & 1 else 'H'}", gvar, 20)
    offsets = [offset * (1 if flags & 1 else 2) for offset in offsets]
    shared_at, shared_count = struct.unpack_from(">I", gvar, 8)[0], struct.unpack_from(">H", gvar, 6)[0]
    axes = struct.unpack_from(">H", gvar, 4)[0]
    shared = gvar[shared_at:shared_at + 2 * axes * shared_count]
    changes, places = b"", [0]
    for index in range(font.count):
        if index in keep:
            changes += gvar[start + offsets[index]:start + offsets[index + 1]]
            changes += b"\0" * (-len(changes) % 4)
        places.append(len(changes))
    first = 20 + 4 * (font.count + 1)
    table = struct.pack(">HHHHIHHI", 1, 0, axes, shared_count, first, font.count, 1, first + len(shared))
    table += struct.pack(f">{font.count + 1}I", *places) + shared + changes

    tables = dict(font.tables)
    # The window does not use the first of these either.
    for unused in ["GSUB", "GDEF", "GPOS"]:
        tables.pop(unused, None)
    head = bytearray(tables["head"])
    struct.pack_into(">h", head, 50, 1)
    post = struct.pack(">I", 0x30000) + tables["post"][4:32]
    tables.update(glyf=glyf, loca=struct.pack(f">{font.count + 1}I", *loca), gvar=table,
                  head=bytes(head), post=post, cmap=character_table(characters))
    return tables


def checksum(data):
    data += b"\0" * (-len(data) % 4)
    return sum(struct.unpack(f">{len(data) // 4}I", data)) & 0xFFFFFFFF


def woff(tables):
    head = bytearray(tables["head"])
    struct.pack_into(">I", head, 8, 0)
    tables["head"] = bytes(head)
    names, place = sorted(tables), 12 + 16 * len(tables)
    power = 1 << (len(names).bit_length() - 1)
    font = struct.pack(">IHHHH", 0x10000, len(names), power * 16, power.bit_length() - 1,
                       (len(names) - power) * 16)
    for name in names:
        font += struct.pack(">4sIII", name.encode(), checksum(tables[name]), place, len(tables[name]))
        place += len(tables[name]) + -len(tables[name]) % 4
    whole = (checksum(font) + sum(checksum(tables[name]) for name in names)) & 0xFFFFFFFF
    sums = {name: checksum(tables[name]) for name in names}
    struct.pack_into(">I", head, 8, (0xB1B0AFBA - whole) & 0xFFFFFFFF)
    tables["head"] = bytes(head)

    at, entries, body = 44 + 20 * len(names), b"", b""
    for name in names:
        packed = zlib.compress(tables[name], 9)
        packed = packed if len(packed) < len(tables[name]) else tables[name]
        entries += struct.pack(">4sIIII", name.encode(), at + len(body), len(packed),
                               len(tables[name]), sums[name])
        body += packed + b"\0" * (-len(packed) % 4)
    return struct.pack(">4sIIHHIHHIIIII", b"wOFF", 0x10000, at + len(body), len(names), 0, place,
                       1, 0, 0, 0, 0, 0, 0) + entries + body


def outline(font, index):
    """The glyph as an SVG path on a grid of 256."""
    glyph = font.glyph(index)
    contours = struct.unpack_from(">h", glyph)[0]
    assert contours >= 0, "a composite icon"
    ends = struct.unpack_from(f">{contours}H", glyph, 10)
    place = 10 + 2 * contours
    place += 2 + struct.unpack_from(">H", glyph, place)[0]
    flags = []
    while len(flags) <= ends[-1]:
        flag = glyph[place]
        place += 1
        flags.append(flag)
        if flag & 8:
            flags += [flag] * glyph[place]
            place += 1
    axes = []
    for short, same in [(2, 16), (4, 32)]:
        value, values = 0, []
        for flag in flags:
            if flag & short:
                value += glyph[place] if flag & same else -glyph[place]
                place += 1
            elif not flag & same:
                value += struct.unpack_from(">h", glyph, place)[0]
                place += 2
            values.append(value)
        axes.append(values)
    ascent, descent = struct.unpack_from(">hh", font.tables["hhea"], 4)
    middle, scale = (ascent + descent) / 2, 256 / font.em
    # Whole steps, which are less than a tenth of a pixel for the largest icon, but
    # counted in tenths, because the middle of two points can be a half.
    grid = lambda x, y: (10 * round(x * scale), 10 * round(128 - (y - middle) * scale))
    path, start = Path2D(), 0
    for end in ends:
        points = [(*grid(axes[0][i], axes[1][i]), flags[i] & 1) for i in range(start, end + 1)]
        start = end + 1
        while not points[0][2]:
            points = points[1:] + points[:1]
        path.move(points[0][:2])
        points.append(points[0])
        curve = None
        for x, y, on in points[1:]:
            if curve and on:
                path.curve(curve, (x, y))
                curve = None
            elif curve:
                path.curve(curve, ((curve[0] + x) // 2, (curve[1] + y) // 2))
                curve = (x, y)
            elif on:
                path.line((x, y))
            else:
                curve = (x, y)
        path.close()
    return path.text


class Path2D:
    """An SVG path in few letters. All places are in tenths."""

    def __init__(self):
        self.text, self.at, self.first, self.control, self.last = "", (0, 0), (0, 0), None, ""

    def add(self, letter, *values):
        """Leaves out a repeated letter, and spaces that change nothing."""
        numbers = ""
        for value in values:
            number = f"{value / 10:g}".replace("0.", ".", 1) if abs(value) < 10 else f"{value / 10:g}"
            before = (numbers or ("" if letter != self.last else self.text))
            part = re.search(r"[\d.]*$", before).group()
            glued = not part or number[0] == "-" or number[0] == "." and "." in part
            numbers += number if glued else " " + number
        self.text += numbers if letter == self.last else letter + numbers
        self.last = letter

    def move(self, to):
        self.add("m", to[0] - self.at[0], to[1] - self.at[1])
        self.at = self.first = to
        self.control = None

    def line(self, to):
        x, y = to[0] - self.at[0], to[1] - self.at[1]
        if x and y:
            self.add("l", x, y)
        elif x:
            self.add("h", x)
        elif y:
            self.add("v", y)
        if x or y:
            self.at, self.control = to, None

    def curve(self, control, to):
        x, y = self.at
        ahead = self.control and (2 * x - self.control[0], 2 * y - self.control[1])
        if ahead == control:
            self.add("t", to[0] - x, to[1] - y)
        else:
            self.add("q", control[0] - x, control[1] - y, to[0] - x, to[1] - y)
        self.at, self.control = to, control

    def close(self):
        self.text += "z"
        self.last, self.at, self.control = "z", self.first, None


def icons(source):
    font = Font(source / "res" / "Phosphor.ttf")
    characters = font.characters()
    codes = (source / "src" / "variants" / "codepoints.rs").read_text()
    codes = dict(re.findall(r'const (\w+): &str = "\\u\{(\w+)\}"', codes))
    used = (WINDOW / "src" / "icons.rs").read_text().split("::{")[1].split("}")[0]
    lines = ["// The window's icons, so that one thing has the same icon everywhere. Made by",
             "// tools/assets.py from Phosphor Icons (MIT License, Phosphor Icons contributors).", "",
             "const ICONS = {"]
    for name in re.findall(r"\w+", used):
        lines.append(f"  {name}: '{outline(font, characters[int(codes[name], 16)])}',")
    return "\n".join(lines + ["};", ""])


if len(sys.argv) != 2:
    sys.exit(__doc__)
sans = smaller(Font(WINDOW / "assets" / "AdwaitaSans-Regular.ttf"))
(HERE / "page" / "sans.woff").write_bytes(woff(sans))
(HERE / "page" / "icons.js").write_text(icons(Path(sys.argv[1])))
