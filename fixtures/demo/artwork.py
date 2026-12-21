"""Emit original bottle art as SVG; see artwork/README.md for raster preparation."""

import argparse
from math import cos, pi, sin
from pathlib import Path

from generate import BOTTLES, RELEASES


# Studio backdrops, ink and foil, then bottle proportions and label emblem.
# One style per physical bottle, including two editions of the Starlit label.
STYLES = (
    ("10192f", "3c527f", "161e3a", "f4cb88", 73, 26, 49, "stars"),
    ("152436", "266367", "143038", "bce5db", 73, 26, 49, "stars"),
    ("301513", "82402a", "532726", "ffce93", 87, 27, 67, "fire"),
    ("302616", "8b602e", "6b352a", "f7d88a", 80, 31, 40, "wheat"),
    ("221625", "7d4557", "632c40", "ffd3b5", 87, 24, 66, "sun"),
    ("0e252b", "356371", "16424b", "cbe2c6", 72, 23, 78, "waves"),
    ("211914", "836130", "562d22", "f8d4a2", 87, 29, 35, "leaf"),
    ("19232b", "506b79", "27434b", "d9efe5", 81, 28, 56, "peaks"),
    ("2d2036", "694d7d", "f1d7bd", "522e55", 78, 30, 86, "crane"),
    ("2e1c34", "825d83", "eed6dc", "653956", 73, 31, 118, "cloud"),
    ("173039", "337570", "f3d590", "26444b", 60, 26, 139, "beacon"),
    ("2b1d16", "8f5132", "5e2721", "ffd298", 87, 29, 44, "waves"),
    ("28192d", "6d4e73", "463250", "ffd6a6", 63, 24, 109, "sun"),
    ("1e282b", "53644e", "dedbbe", "303b36", 65, 34, 113, "cask"),
)

WIDTH, HEIGHT = 360, 480

# Original geometric display lettering as 5x7 row masks; no font files.
GLYPHS = {
    "A": (14, 17, 17, 31, 17, 17, 17), "B": (30, 17, 17, 30, 17, 17, 30),
    "C": (15, 16, 16, 16, 16, 16, 15), "D": (30, 17, 17, 17, 17, 17, 30),
    "E": (31, 16, 16, 30, 16, 16, 31), "F": (31, 16, 16, 30, 16, 16, 16),
    "G": (15, 16, 16, 19, 17, 17, 15), "H": (17, 17, 17, 31, 17, 17, 17),
    "I": (31, 4, 4, 4, 4, 4, 31), "J": (7, 2, 2, 2, 2, 18, 12),
    "K": (17, 18, 20, 24, 20, 18, 17), "L": (16, 16, 16, 16, 16, 16, 31),
    "M": (17, 27, 21, 21, 17, 17, 17), "N": (17, 25, 21, 19, 17, 17, 17),
    "O": (14, 17, 17, 17, 17, 17, 14), "P": (30, 17, 17, 30, 16, 16, 16),
    "Q": (14, 17, 17, 17, 21, 18, 13), "R": (30, 17, 17, 30, 20, 18, 17),
    "S": (15, 16, 16, 14, 1, 1, 30), "T": (31, 4, 4, 4, 4, 4, 4),
    "U": (17, 17, 17, 17, 17, 17, 14), "V": (17, 17, 17, 17, 17, 10, 4),
    "W": (17, 17, 17, 21, 21, 27, 17), "X": (17, 17, 10, 4, 10, 17, 17),
    "Y": (17, 17, 10, 4, 4, 4, 4), "Z": (31, 1, 2, 4, 8, 16, 31),
    "0": (14, 17, 19, 21, 25, 17, 14), "1": (4, 12, 4, 4, 4, 4, 14),
    "2": (14, 17, 1, 2, 4, 8, 31), "3": (30, 1, 1, 14, 1, 1, 30),
    "4": (2, 6, 10, 18, 31, 2, 2), "5": (31, 16, 16, 30, 1, 1, 30),
    "6": (6, 8, 16, 30, 17, 17, 14), "7": (31, 1, 2, 4, 8, 8, 8),
    "8": (14, 17, 17, 14, 17, 17, 14), "9": (14, 17, 17, 15, 1, 2, 12),
    ".": (0, 0, 0, 0, 0, 4, 4), " ": (0,) * 7,
}


def lettering(text, center, top, size, color):
    x0 = center - (len(text) * 6 - 1) * size / 2
    pixels = [f'M{x0 + (i * 6 + x) * size:g} {top + y * size:g}h{size:g}v{size:g}h-{size:g}z'
              for i, char in enumerate(text.upper()) for y, mask in enumerate(GLYPHS[char])
              for x in range(5) if mask & (16 >> x)]
    return f'<path fill="{color}" d="{"".join(pixels)}"/>'


def rect(x, y, w, h, fill, radius=0, attrs=""):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{radius}" fill="{fill}" {attrs}/>'


def circle(x, y, r, fill, attrs=""):
    return f'<circle cx="{x}" cy="{y}" r="{r}" fill="{fill}" {attrs}/>'


def path(d, fill, attrs=""):
    return f'<path d="{d}" fill="{fill}" {attrs}/>'


def emblem(name, foil):
    # Motifs are drawn by hand in a 64 x 54 box around the origin.
    stroke = f'stroke="{foil}" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"'
    trace = lambda d: path(d, "none", stroke)
    if name == "stars":
        return (trace("M-21 10Q-5 20 23 -12M-24 8Q-18 -5 -6 -11")
                + path("M4 -23L7 -8 21 -5 7 -2 4 13 0 -2 -14 -5 0 -8Z", foil)
                + circle(-21, -14, 2, foil) + circle(23, 9, 2, foil))
    if name == "fire":
        return path("M-21 13Q-22 1 -10 -9Q-12 1 -5 2Q-4 -3 6 -23Q8 -9 17 -2Q25 6 17 13Q7 24 -9 19Q1 14 1 6Q-6 17 -16 16Z", foil)
    if name == "wheat":
        return trace("M-15 19L11 -16M-8 11Q-24 0 -16 -12Q-6 -4 -8 11M0 0Q27 3 21 -10Q7 -9 0 0M6 -8Q-4 -17 3 -24Q13 -20 6 -8M12 -16Q16 -25 23 -23Q23 -15 12 -16")
    if name == "sun":
        return (path("M-18 2a18 18 0 0 1 36 0Z", foil)
                + trace("M-27 2H27M-21 8H21M-16 14H16M-7 20H7M0 -20V-25M-18 -13L-24 -17M18 -13L24 -17"))
    if name == "waves":
        return trace("M-29 3Q-21 -8 -12 0T5 0T22 0L29 -5M-29 13Q-21 2 -12 10T5 10T22 10L29 5M-29 -7Q-21 -18 -12 -10T5 -10T22 -10L29 -15")
    if name == "leaf":
        return trace("M-2 20L2 5M1 11L-22 2 -18 -4 -26 -13 -13 -12 -10 -20 -2 -10 4 -25 10 -13 18 -17 17 -7 27 -8 20 1 22 5 1 11Z")
    if name == "peaks":
        return trace("M-30 15L-14 -7 -7 1 5 -20 29 15ZM-1 -9L6 -5 12 -10M-18 -2L-13 2 -10 -1M-23 20H20")
    if name == "crane":
        return (path("M-29 -10L-6 1 9 -24 10 4 20 -5 28 0 20 0 12 11 -4 16 -14 12Z", foil)
                + trace("M-2 16L-15 24M5 14L-5 24"))
    if name == "cloud":
        return trace("M-29 11Q-30 3 -21 2Q-20 -8 -8 -7Q-1 -19 9 -14Q15 -12 16 -4Q29 -3 28 6Q28 11 20 11ZM-20 17H22M-12 23H11")
    if name == "beacon":
        return trace("M-9 19L-6 -8H6L10 19ZM-9 -8V-15L0 -22 9 -15V-8ZM-24 -18L-15 -15M-25 -7L-15 -10M15 -15L24 -18M15 -10L25 -7M-16 19H16")
    if name == "cask":
        return trace("M-16 -16H16Q24 0 16 16H-16Q-24 0 -16 -16ZM-19 -9H19M-19 9H19M-6 -16Q-10 0 -6 16M6 -16Q10 0 6 16")
    raise ValueError(name)


def artwork(index):
    release, capacity, remaining, *_ = BOTTLES[index - 1]
    title, brand, _, abv, _ = RELEASES[release - 1]
    dark, glow, paper, foil, wide, neck, top, motif = STYLES[index - 1]
    dark, glow, paper, foil = ("#" + c for c in (dark, glow, paper, foil))
    accent = paper if index in (9, 10, 11, 14) else foil
    l, r, n, m = 180 - wide, 180 + wide, 180 - neck, 180 + neck
    shoulder = top + (83 if capacity >= 375 else 60)
    # The label is deliberately portrait-like; thumbnails can use the whole image.
    label_y = max(shoulder + 28, 208)
    label_w = 2 * wide - 25
    label_x = 180 - label_w / 2
    bottle = (f'M{n} {top + 12}H{m}V{shoulder - 37}'
              f'Q{m} {shoulder - 25} {r - 19} {shoulder - 12}Q{r} {shoulder} {r} {shoulder + 25}'
              f'V382Q{r} 414 {r - 19} 416H{l + 19}Q{l} 414 {l} 382V{shoulder + 25}'
              f'Q{l} {shoulder} {l + 19} {shoulder - 12}Q{n} {shoulder - 25} {n} {shoulder - 37}Z')
    liquid_y = shoulder + (12 if capacity >= 375 else 8)
    liquid_y = round(397 - (397 - liquid_y) * remaining / capacity)
    s = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{HEIGHT}" viewBox="0 0 360 480">',
         f'''<defs>
    <radialGradient id="back" cx="49%" cy="43%" r="68%">
      <stop stop-color="{glow}"/><stop offset="1" stop-color="{dark}"/>
    </radialGradient>
    <radialGradient id="shadow"><stop stop-opacity=".8"/><stop offset="1" stop-opacity="0"/></radialGradient>
    <linearGradient id="glass">
      <stop stop-color="#141419"/><stop offset=".06" stop-color="#b9b0a5"/>
      <stop offset=".19" stop-color="#61525a"/><stop offset=".52" stop-color="{dark}"/>
      <stop offset=".89" stop-color="{glow}"/><stop offset=".97" stop-color="#a79b8f"/>
      <stop offset="1" stop-color="#242024"/>
    </linearGradient>
    <linearGradient id="liquid">
      <stop stop-color="#54220f"/><stop offset=".13" stop-color="#c07830"/>
      <stop offset=".31" stop-color="#a24d21"/><stop offset=".73" stop-color="#7d381a"/>
      <stop offset=".94" stop-color="#d08a41"/><stop offset="1" stop-color="#602f1d"/>
    </linearGradient>
    <linearGradient id="foil" x2="1" y2="0">
      <stop stop-color="{glow}"/><stop offset=".25" stop-color="{foil}"/>
      <stop offset=".74" stop-color="{paper}"/><stop offset="1" stop-color="{glow}"/>
    </linearGradient>
    <clipPath id="bottle"><path d="{bottle}"/></clipPath>
    </defs>''',
         rect(0, 0, 360, 480, "url(#back)"), rect(12, 12, 336, 456, "none", 9, f'stroke="{accent}" opacity=".28"'),
         '<g opacity=".15">']
    for radius in (93, 120, 147):
        s.append(circle(180, 226, radius, "none", f'stroke="{accent}"'))
    for step in range(32):
        angle = step * pi / 16
        s.append(circle(round(180 + 154 * cos(angle), 2), round(226 + 154 * sin(angle), 2),
                        2 if step % 4 == 0 else 1, accent))
    s += ['</g>', lettering(brand, 180, 29, 1, accent),
          f'<ellipse cx="180" cy="421" rx="{wide + 44}" ry="24" fill="url(#shadow)"/>',
          path(bottle, "url(#glass)", f'stroke="{accent}" stroke-opacity=".35"'), '<g clip-path="url(#bottle)">']
    if remaining:
        s += [rect(l + 4, liquid_y, 2 * wide - 8, 403 - liquid_y, "url(#liquid)", 4),
              path(f'M{l + 5} {liquid_y + 2}Q180 {liquid_y + 11} {r - 5} {liquid_y + 2}', "none",
                   'stroke="#ffca72" stroke-opacity=".72" stroke-width="2"')]
    s += [path(f'M{n + 5} {top + 29}V{shoulder - 31}Q{n + 5} {shoulder - 17} {l + 16} {shoulder + 10}V382',
               "none", 'stroke="#fff2dc" stroke-opacity=".33" stroke-width="4" stroke-linecap="round"'),
          path(f'M{r - 10} {shoulder + 27}V376', "none", 'stroke="#fff2dc" stroke-opacity=".18" stroke-width="2"'),
          path(f'M{l + 16} 399Q180 410 {r - 16} 399', "none", 'stroke="#fff2dc" stroke-opacity=".31" stroke-width="3"'),
          '</g>', rect(n - 4, top, 2 * neck + 8, 27, "url(#foil)", 5),
          rect(n - 4, top + 20, 2 * neck + 8, 6, paper, 1),
          rect(n - 3, top + 26, 2 * neck + 6, 2, foil)]
    for x in range(n + 2, m, 5):
        s.append(rect(x, top + 4, 1, 14, dark, 0, 'opacity=".40"'))
    s += [rect(label_x - 1, label_y + 4, label_w + 2, 146, dark, 8, 'opacity=".7"'),
          rect(label_x, label_y, label_w, 146, paper, 8),
          rect(label_x + 5, label_y + 5, label_w - 10, 136, "none", 5, f'stroke="{foil}"'),
          circle(180, label_y + 38, 29, "none", f'stroke="{foil}" opacity=".6"'),
          f'<g transform="translate(180 {label_y + 38})">{emblem(motif, foil)}</g>']
    words = title.split()
    if len(words) == 3:
        words = [words[0], " ".join(words[1:])]
    for line, word in enumerate(words):
        scale = min(2.5, round((label_w - 22) / (len(word) * 6 - 1), 2))
        s.append(lettering(word, 180, label_y + (87 if len(words) == 1 else 77) + line * 20, scale, foil))
    s += [path(f'M{label_x + 14} {label_y + 119}H{360 - label_x - 14}', "none", f'stroke="{foil}" opacity=".5"'),
          lettering(f"{capacity} ML", 180, label_y + 128, 1, foil),
          lettering(f"DEMO CELLAR     {index:02d}     {abv / 100:.2f} ABV", 180, 443, 1, accent), '</svg>']
    return "\n".join(s)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="new artwork directory")
    args = parser.parse_args()
    args.output.mkdir(mode=0o700)
    for index in range(1, len(BOTTLES) + 1):
        (args.output / f"{index:02d}.svg").write_text(artwork(index), encoding="utf-8")


if __name__ == "__main__":
    main()
