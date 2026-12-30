"""Zeichnet alle Symbole der Oberfläche nach ui/bild. Eigene Entwürfe, nichts davon stammt aus dem alten Programm.

Aufruf: python3 werkzeuge/symbole.py   (braucht Pillow)
"""
import math
import pathlib

from PIL import Image, ImageDraw, ImageFont

ZIEL = pathlib.Path(__file__).parent.parent / "ui" / "bild"
K, W, G, L = "#000000", "#ffffff", "#808080", "#c0c0c0"
BLAU, NAVY, ROT, GRUEN, DGRUEN = "#0000ff", "#000080", "#e00000", "#00a000", "#006000"
PETROL, LILA, MAGENTA, GELB, GOLD, HAUT = "#008080", "#800080", "#e000e0", "#ffff80", "#c0a000", "#ffd8b0"
FONT = ImageFont.load_default_imagefont()


def bild(name, w, h, grund=None):
    im = Image.new("RGBA", (w, h), grund or (0, 0, 0, 0))
    return im, ImageDraw.Draw(im), lambda: im.save(ZIEL / f"{name}.png", optimize=True)


def blatt(d, x0=8, y0=0, x1=31, y1=22, farbe=W):
    """Blatt mit umgeknickter Ecke und Schatten."""
    d.rectangle((x0 + 2, y0 + 5, x1 + 2, y1 + 2), fill=G)
    d.polygon([(x0, y0), (x1 - 5, y0), (x1, y0 + 5), (x1, y1), (x0, y1)], fill=farbe, outline=K)
    d.line([(x1 - 5, y0), (x1 - 5, y0 + 5), (x1, y0 + 5)], fill=K)


def lupe(d, x, y, r=6, glas="#d0ffff"):
    d.line((x + r - 1, y + r - 1, x + r + 5, y + r + 5), fill=K, width=3)
    d.ellipse((x - r, y - r, x + r, y + r), fill=glas, outline=K)


def striche(d, y0, laengen, x, farbe, abstand=3):
    for i, n in enumerate(laengen):
        d.line((x, y0 + i * abstand, x + n, y0 + i * abstand), fill=farbe)


def figur(d, x, y, h, farbe, rock=False):
    """Stehende Person, y ist der Scheitel."""
    d.ellipse((x - 2, y, x + 2, y + 4), fill=HAUT, outline=K)
    if rock:
        d.polygon([(x - 1, y + 5), (x + 1, y + 5), (x + 4, y + h - 3), (x - 4, y + h - 3)], fill=farbe, outline=K)
    else:
        d.rectangle((x - 3, y + 5, x + 3, y + h - 5), fill=farbe, outline=K)
    d.line((x - 1, y + h - 3, x - 1, y + h), fill=K)
    d.line((x + 1, y + h - 3, x + 1, y + h), fill=K)


def leiste():
    def neu(name, w=41):
        im, d, ende = bild(name, w, 25)
        return d, ende

    d, ende = neu("index")
    for i, f in enumerate((MAGENTA, BLAU, GRUEN)):
        x, y = 13 - i * 4, 1 + i * 5
        d.polygon([(x, y + 2), (x + 2 + i * 6, y + 2), (x + 3 + i * 6, y), (x + 9 + i * 6, y), (x + 10 + i * 6, y + 2), (x + 25, y + 2), (x + 25, y + 12), (x, y + 12)], fill=W, outline=K)
        d.line((x + 2, y + 5, x + 22, y + 5), fill=f)
    striche(d, 19, (15, 9), 7, G, 2)
    ende()

    d, ende = neu("family")
    d.rectangle((3, 2, 39, 24), fill=G)
    d.rectangle((1, 0, 37, 22), fill=GELB, outline=K)
    figur(d, 8, 2, 19, NAVY)
    figur(d, 30, 3, 18, ROT, True)
    figur(d, 15, 9, 12, GRUEN)
    figur(d, 22, 10, 11, MAGENTA, True)
    ende()

    d, ende = neu("album")
    d.rectangle((7, 3, 36, 24), fill=G)
    d.rectangle((4, 0, 34, 22), fill=PETROL, outline=K)
    d.line((8, 1, 8, 21), fill=K)
    for y in (4, 11, 18):
        d.line((6, y, 9, y), fill=W)
    d.rectangle((12, 3, 31, 19), fill=W, outline=K)
    d.rectangle((14, 5, 29, 17), fill="#a0d8ff")
    d.ellipse((24, 6, 27, 9), fill=GELB)
    d.ellipse((17, 7, 22, 12), fill=HAUT, outline=K)
    d.pieslice((14, 13, 25, 24), 180, 360, fill=ROT, outline=K)
    d.rectangle((13, 18, 30, 18), fill=W)
    d.line((12, 19, 31, 19), fill=K)
    ende()

    def baum(d, quer, farbe):
        if quer:
            kn = [[(11, 11)], [(17, 6), (17, 16)], [(24, 4), (24, 9), (24, 14), (24, 19)]]
            for a, b in ((0, 1), (1, 2)):
                for i, (x, y) in enumerate(kn[b]):
                    px, py = kn[a][i // 2]
                    d.line([(px + 4, py), (px + 4, y), (x, y)], fill=G)
        else:
            kn = [[(18, 4)], [(12, 11), (24, 11)], [(10, 18), (16, 18), (22, 18), (28, 18)]]
            for a, b in ((0, 1), (1, 2)):
                for i, (x, y) in enumerate(kn[b]):
                    px, py = kn[a][i // 2]
                    d.line([(px + 1, py), (px + 1, y - 3), (x + 1, y - 3), (x + 1, y)], fill=G)
        for reihe in kn:
            for x, y in reihe:
                d.rectangle((x - 1, y - 1, x + 3, y + 1), fill=farbe)

    d, ende = neu("anc")
    blatt(d)
    baum(d, True, BLAU)
    ende()
    d, ende = neu("desc")
    blatt(d)
    baum(d, False, ROT)
    ende()

    d, ende = neu("baum")
    d.polygon([(13, 24), (17, 20), (18, 11), (23, 11), (24, 20), (28, 24)], fill="#905020", outline=K)
    for x, y, r in ((10, 11, 6), (31, 11, 6), (15, 6, 6), (26, 6, 6), (20, 9, 6)):
        d.ellipse((x - r, y - r, x + r, y + r), fill=GRUEN, outline=DGRUEN)
    for x, y in ((9, 9), (14, 4), (21, 7), (28, 4), (32, 10), (16, 12), (25, 12)):
        d.rectangle((x - 1, y, x + 2, y + 1), fill=GELB)
    ende()

    d, ende = neu("odt")
    blatt(d)
    for i, (x, n, f) in enumerate(((11, 11, NAVY), (13, 13, LILA), (15, 11, LILA), (17, 11, LILA), (13, 12, LILA), (15, 9, LILA))):
        d.line((x + 2, 4 + i * 3, x + n, 4 + i * 3), fill=f)
        d.point((x, 4 + i * 3), fill=ROT)
    ende()

    d, ende = neu("kin")
    d.rectangle((4, 3, 38, 24), fill=G)
    d.rectangle((2, 0, 36, 22), fill=W, outline=K)
    d.text((5, 0), "Tante", font=FONT, fill=NAVY)
    d.text((5, 10), "Onkel", font=FONT, fill=NAVY)
    ende()

    d, ende = neu("cal")
    d.rectangle((9, 5, 34, 24), fill=G)
    d.rectangle((7, 2, 32, 22), fill=W, outline=K)
    d.rectangle((8, 3, 31, 7), fill=GRUEN)
    for x in (12, 19, 26):
        d.line((x, 0, x, 4), fill=K, width=2)
    for y in range(4):
        for x in range(6):
            if (x, y) not in ((0, 0), (1, 0), (5, 3)):
                d.rectangle((10 + x * 4 - 1, 10 + y * 3, 11 + x * 4 - 1, 11 + y * 3), fill=ROT if x == 5 else DGRUEN)
    ende()

    d, ende = neu("fgs")
    blatt(d)
    d.rectangle((11, 4, 18, 9), outline=ROT)
    d.rectangle((20, 7, 28, 9), outline=ROT)
    d.line((13, 6, 16, 6), fill=K)
    d.line((11, 12, 28, 12), fill=ROT)
    for y in (14, 17, 20):
        d.point((11, y), fill=K)
        d.line((13, y, 20, y), fill=K)
        d.line((22, y, 28, y), fill=G)
    ende()

    d, ende = neu("list")
    blatt(d)
    d.line((11, 4, 21, 4), fill=NAVY, width=2)
    for y in range(8, 21, 2):
        d.line((11, y, 17, y), fill=BLAU)
        d.line((19, y, 22, y), fill=BLAU)
        d.line((24, y, 28, y), fill=BLAU)
    ende()

    d, ende = neu("lab")
    d.rectangle((10, 2, 33, 24), fill=G)
    d.rectangle((8, 0, 31, 22), fill=L, outline=K)
    for y in (2, 9, 16):
        for x in (10, 20):
            d.rectangle((x, y, x + 9, y + 5), fill=W, outline=PETROL)
            d.line((x + 2, y + 2, x + 6, y + 2), fill=K)
            d.line((x + 2, y + 4, x + 5, y + 4), fill=PETROL)
            d.line((x, y + 5, x + 9, y + 5), fill=PETROL)
    ende()

    for name, plus in (("groesser", True), ("kleiner", False)):
        d, ende = neu(name, 43)
        blatt(d, 5, 0, 28, 22)
        striche(d, 4, (10, 7, 9, 6, 8, 5), 8, MAGENTA)
        lupe(d, 27, 11, 8, W)
        d.rectangle((23, 10, 31, 12), fill=BLAU)
        if plus:
            d.rectangle((26, 7, 28, 15), fill=BLAU)
        ende()

    d, ende = neu("find")
    for x in (10, 24):
        d.rectangle((x + 1, 1, x + 6, 5), fill=G, outline=K)
        d.polygon([(x, 6), (x + 7, 6), (x + 10 if x == 24 else x + 8, 17), (x if x == 24 else x - 3, 17)], fill=K)
    d.rectangle((18, 7, 23, 12), fill=G, outline=K)
    d.ellipse((5, 13, 18, 24), fill=K)
    d.ellipse((23, 13, 36, 24), fill=K)
    d.ellipse((7, 15, 16, 22), fill="#a0e0ff")
    d.ellipse((25, 15, 34, 22), fill="#a0e0ff")
    d.line((9, 19, 12, 16), fill=W)
    d.line((27, 19, 30, 16), fill=W)
    ende()

    def drucker(d, x, y):
        d.polygon([(x + 2, y + 17), (x + 29, y + 17), (x + 29, y + 10), (x + 27, y + 10)], fill=G)
        d.rectangle((x + 6, y, x + 20, y + 9), fill=W, outline=K)
        striche(d, y + 2, (9, 7, 10), x + 8, BLAU, 2)
        d.rectangle((x, y + 8, x + 26, y + 15), fill=L, outline=K)
        d.line((x + 1, y + 9, x + 25, y + 9), fill=W)
        d.rectangle((x + 21, y + 11, x + 23, y + 12), fill=GRUEN)
        d.polygon([(x + 5, y + 13), (x + 21, y + 13), (x + 23, y + 20), (x + 3, y + 20)], fill=W, outline=K)
        d.line((x + 6, y + 16, x + 18, y + 16), fill=G)
        d.line((x + 6, y + 18, x + 14, y + 18), fill=G)

    d, ende = neu("print")
    drucker(d, 7, 2)
    ende()
    d, ende = neu("preview")
    drucker(d, 3, 2)
    lupe(d, 28, 9, 6)
    ende()

    d, ende = neu("safe")
    d.rectangle((11, 3, 32, 24), fill=G)
    d.polygon([(9, 0), (27, 0), (30, 3), (30, 22), (9, 22)], fill=NAVY, outline=K)
    d.rectangle((13, 0, 25, 7), fill=L, outline=K)
    d.rectangle((21, 2, 23, 5), fill=K)
    d.rectangle((12, 11, 27, 22), fill=W, outline=K)
    d.line((12, 12, 27, 12), fill=ROT, width=3)
    striche(d, 16, (9, 6), 15, G)
    ende()

    d, ende = neu("hist")
    d.rectangle((10, 3, 33, 21), fill=G)
    d.rectangle((9, 2, 30, 20), fill=GELB, outline=K)
    for y in (0, 18):
        d.rounded_rectangle((6, y, 33, y + 5), 2, fill="#e8d860", outline=K)
    striche(d, 8, (7, 5, 7), 12, K)
    d.ellipse((20, 6, 29, 15), fill=W, outline=K)
    d.line([(24, 8), (24, 11), (27, 11)], fill=ROT)
    ende()

    d, ende = neu("fakten")
    blatt(d)
    for i, f in enumerate((GRUEN, GRUEN, ROT)):
        y = 6 + i * 6
        d.rectangle((11, y - 1, 15, y + 3), outline=K)
        d.line([(12, y + 1), (13, y + 2), (16, y - 2)], fill=f)
        d.line((18, y + 1, 28, y + 1), fill=BLAU)
    ende()

    d, ende = neu("adresse")
    d.rectangle((6, 6, 37, 24), fill=G)
    d.rectangle((4, 3, 35, 21), fill=W, outline=K)
    d.rectangle((27, 5, 33, 11), fill=ROT, outline=K)
    d.point([(30, 8), (29, 8), (30, 7)], fill=W)
    d.arc((19, 4, 28, 12), 300, 90, fill=G)
    striche(d, 6, (6, 4), 7, G, 2)
    striche(d, 13, (12, 9, 11), 15, BLAU, 2)
    ende()

    d, ende = neu("medizin")
    d.polygon([(19, 24), (6, 11), (6, 5), (10, 1), (15, 1), (19, 5), (23, 1), (28, 1), (32, 5), (32, 11)], fill=ROT, outline=K)
    d.line([(3, 12), (12, 12), (15, 6), (19, 18), (22, 9), (24, 12), (36, 12)], fill=W, width=2)
    d.line((0, 12, 5, 12), fill=K)
    d.line((33, 12, 38, 12), fill=K)
    ende()

    d, ende = neu("notizen")
    d.rectangle((8, 4, 29, 24), fill=G)
    d.rectangle((6, 1, 27, 22), fill=GELB, outline=K)
    d.rectangle((7, 2, 26, 4), fill=BLAU)
    striche(d, 8, (14, 11, 13, 8), 9, GOLD)
    d.polygon([(35, 1), (38, 4), (24, 18), (20, 19), (21, 15)], fill=GRUEN, outline=K)
    d.line((20, 19, 22, 17), fill=K, width=2)
    d.line((33, 3, 36, 6), fill=ROT, width=2)
    ende()


def kleine():
    def kopf(d, x, frau, haar, kleid):
        d.pieslice((x - 5, 8, x + 5, 20), 180, 360, fill=kleid, outline=K)
        if frau:
            d.ellipse((x - 4, 0, x + 4, 9), fill=haar)
            d.ellipse((x - 2, 2, x + 2, 8), fill=W)
        else:
            d.ellipse((x - 3, 1, x + 3, 8), fill=W, outline=K)
            d.chord((x - 3, 0, x + 3, 6), 180, 360, fill=haar)
            d.line((x, 9, x, 13), fill=W)

    for name, frau in (("mann", False), ("frau", True)):
        im, d, ende = bild(f"{name}-leer", 15, 14)
        kopf(d, 7, frau, K, G)
        ende()
        im, d, ende = bild(f"{name}-voll", 15, 14)
        kopf(d, 11, frau, G, L)
        kopf(d, 4, frau, K, G)
        ende()
    im, d, ende = bild("mehr-leer", 15, 14)
    d.polygon([(5, 2), (9, 2), (9, 6), (12, 6), (7, 11), (2, 6), (5, 6)], fill=L, outline=K)
    ende()
    im, d, ende = bild("mehr-voll", 15, 14)
    d.polygon([(5, 0), (9, 0), (9, 3), (12, 3), (7, 8), (2, 3), (5, 3)], fill=K)
    d.line((2, 10, 12, 10), fill=K)
    d.line((2, 12, 12, 12), fill=K)
    ende()
    for voll in (False, True):
        im, d, ende = bild(f"album-{'voll' if voll else 'leer'}", 15, 14)
        d.rectangle((1, 1, 12, 12), fill=G if not voll else W, outline=K)
        d.line((3, 1, 3, 12), fill=K)
        if voll:
            d.rectangle((5, 3, 13, 10), fill=W, outline=K)
            d.polygon([(6, 9), (8, 6), (10, 8), (11, 7), (12, 9)], fill=K)
            d.point((11, 5), fill=K)
        else:
            d.rectangle((5, 4, 10, 7), fill=W, outline=K)
        ende()
    for name, p in {"ab": [(4, 6), (10, 6), (7, 9)], "auf": [(4, 9), (10, 9), (7, 6)], "links": [(9, 4), (9, 10), (6, 7)], "rechts": [(6, 4), (6, 10), (9, 7)]}.items():
        im, d, ende = bild(f"pfeil-{name}", 16, 16)
        d.polygon(p, fill=K)
        ende()


def zierecken():
    """Ranke aus zwei Spiralen mit Blättern, gezeichnet mit vierfacher Feinheit."""
    f = 12
    im = Image.new("L", (54 * f, 26 * f), 0)
    d = ImageDraw.Draw(im)

    def zug(punkte, dick, spitz=0.4):
        n = len(punkte)
        for i, (x, y) in enumerate(punkte):
            r = dick * (spitz + (1 - spitz) * math.sin(math.pi * i / (n - 1))) * f / 2
            d.ellipse((x * f - r, y * f - r, x * f + r, y * f + r), fill=255)

    def bogen(a, b, c, e, n=400):
        return [tuple((1 - t) ** 3 * a[k] + 3 * (1 - t) ** 2 * t * b[k] + 3 * (1 - t) * t * t * c[k] + t ** 3 * e[k] for k in (0, 1)) for t in (i / n for i in range(n + 1))]

    def spirale(cx, cy, r, start, runden, n=500):
        return [(cx + r * (1 - i / n * 0.85) * math.cos(start + runden * 2 * math.pi * i / n), cy + r * (1 - i / n * 0.85) * math.sin(start + runden * 2 * math.pi * i / n)) for i in range(n + 1)]

    zug(bogen((53, 5), (40, 5), (32, 2), (22, 6)), 1.8, 0.7)
    zug(bogen((22, 6), (12, 10), (12, 20), (5, 24)), 2.6)
    zug(spirale(27, 12, 6, -2.2, 1.35), 1.8, 0.6)
    zug(spirale(9, 9, 6, 0.6, -1.3), 1.8, 0.6)
    for a, b, c, e in (((20, 7), (18, 2), (12, 1), (8, 1)), ((14, 13), (19, 15), (20, 20), (18, 24)), ((38, 4), (42, 8), (44, 10), (48, 10))):
        zug(bogen(a, b, c, e), 2.8, 0.15)
    d.ellipse((26 * f, 11 * f, 29 * f, 14 * f), fill=255)
    d.ellipse((8 * f, 8 * f, 11 * f, 11 * f), fill=255)
    maske = im.resize((216, 104), Image.LANCZOS)
    fertig = Image.new("RGBA", maske.size, (0, 0, 0, 0))
    fertig.putalpha(maske)
    for name, drehen in (("ol", None), ("or", (Image.FLIP_LEFT_RIGHT,)), ("ul", (Image.FLIP_TOP_BOTTOM,)), ("ur", (Image.FLIP_LEFT_RIGHT, Image.FLIP_TOP_BOTTOM))):
        e = fertig
        for t in drehen or ():
            e = e.transpose(t)
        e.save(ZIEL / f"ecke-{name}.png", optimize=True)


def muster():
    """Kleine Schaubilder in den Auswahlfenstern."""
    for name, w, h, reihen in (("2u1", 52, 38, (2, 1)), ("2x2", 52, 38, (2, 2)), ("2x3", 52, 37, (2, 2, 2)), ("3x2", 52, 34, (3, 3)), ("3x3", 52, 37, (3, 3, 3))):
        im, d, ende = bild(f"a-{name}", w, h)
        hoch, breit = h // len(reihen), w // max(reihen)
        for y, n in enumerate(reihen):
            links = (w - n * breit) // 2
            for x in range(n):
                d.rectangle((links + x * breit, y * hoch, links + (x + 1) * breit - 3, (y + 1) * hoch - 3), fill=W, outline=BLAU)
        ende()

    for art in ("kein", "rechteck", "karte", "doppelt", "ecken", "schatten"):
        w, h = {"kein": (38, 11), "doppelt": (50, 22)}.get(art, (48, 22 if art in ("ecken", "schatten") else 20))
        im, d, ende = bild(f"k-{art}", w, h)
        if art != "kein":
            r, b = (w - 1, h - 1) if art not in ("ecken", "schatten") else (w - 3, h - 3)
            ecke = [(3, 0), (r - 3, 0), (r, 3), (r, b - 3), (r - 3, b), (3, b), (0, b - 3), (0, 3)]
            if art == "schatten":
                d.rectangle((2, 2, w - 1, h - 1), fill=K)
            if art == "ecken":
                d.polygon([(x + 2, y + 2) for x, y in ecke], fill=K)
            if art in ("karte", "ecken"):
                d.polygon(ecke, fill=W, outline=K)
            else:
                d.rectangle((0, 0, r, b), fill=W, outline=K)
            if art == "doppelt":
                d.rectangle((2, 2, r - 2, b - 2), outline=K)
            d.text(((r + 1 - 36) // 2, (b + 1 - 11) // 2), "Muster", font=FONT, fill=K)
        else:
            d.text((1, 0), "Muster", font=FONT, fill=K)
        ende()

    def ahnen(d, x, y, dx, dy, bw, bh, farbe, linie=G, dick=1, fuell=None):
        """Drei Generationen nach rechts. dy: halbe Abstände je Generation."""
        orte = [[y], [y - dy[0], y + dy[0]], [y - dy[0] - dy[1], y - dy[0] + dy[1], y + dy[0] - dy[1], y + dy[0] + dy[1]]]
        for g in (1, 2):
            for i, yy in enumerate(orte[g]):
                xa = x + (g - 1) * dx + bw // 2
                d.line([(xa, orte[g - 1][i // 2]), (xa, yy), (x + g * dx, yy)], fill=linie, width=dick)
        for g, reihe in enumerate(orte):
            for yy in reihe:
                d.rectangle((x + g * dx, yy - bh // 2, x + g * dx + bw, yy + bh // 2), fill=fuell or W, outline=farbe)

    for name, dick in (("duenn", 1), ("mittel", 2), ("dick", 3)):
        im, d, ende = bild(f"l-{name}", 158, 44, W)
        ahnen(d, 8, 21, 22, (10, 5), 14, 4, L, K, dick, L)
        ende()

    for name, w, h, dx, dy, bw, farbe in (
        ("abgetrennt", 60, 69, 17, (18, 10), 23, MAGENTA), ("angrenzend", 67, 52, 21, (16, 5), 21, MAGENTA), ("ueberlappend", 58, 57, 17, (15, 7), 22, MAGENTA),
        ("enger", 56, 64, 17, (16, 8), 16, BLAU), ("gedraengt", 56, 54, 14, (13, 6), 16, BLAU), ("perfekt", 56, 73, 17, (18, 9), 16, BLAU)):
        im, d, ende = bild(f"t-{name}", w, h)
        ahnen(d, 1, h // 2, dx, dy, bw, 6, farbe)
        ende()

    def kasten(d, x, y, farbe):
        d.rectangle((x, y, x + 12, y + 6), fill=W, outline=farbe)

    for name, w, h in (("horizontal", 85, 39), ("einspaltig", 85, 59), ("automatisch", 73, 67)):
        im, d, ende = bild(f"t-{name}", w, h)
        mitte = w // 2
        d.line((mitte, 6, mitte, 12), fill=G)
        spalten = (6, w // 2, w - 7)
        d.line((spalten[0], 12, spalten[2], 12), fill=G)
        for i, x in enumerate(spalten):
            f = {"horizontal": ROT, "einspaltig": BLAU}.get(name, ROT if i == 0 else BLAU)
            d.line((x, 12, x, 16), fill=G)
            if name == "horizontal" and i != 1:
                d.line((x, 22, x, 28), fill=G)
                a, b = (x, x + 16) if i == 0 else (x - 16, x)
                d.line((a, 28, b, 28), fill=G)
                for xx in (a, b):
                    d.line((xx, 28, xx, 31), fill=G)
                    kasten(d, xx - 6, 31, f)
            elif i != 1:
                unten = 3 if name == "einspaltig" or i == 2 else 1
                for n in range(unten):
                    yy = 26 + n * (11 if name == "einspaltig" else 13)
                    links = x - 4 if i == 0 else x - 8
                    d.line([(links, 19), (links, yy + 3), (links + 4, yy + 3)], fill=G)
                    kasten(d, links + 2, yy, f)
            kasten(d, x - 6, 16, f)
        kasten(d, mitte - 6, 0, BLAU if name == "einspaltig" else ROT)
        if name == "automatisch":
            for y in range(0, h, 6):
                d.line((mitte + 12, y, mitte + 12, y + 3), fill=K)
        ende()

    for art in ("kein", "einfach", "ecken", "doppelt", "zierecken", "zier"):
        im, d, ende = bild(f"u-{art}", 86, 50, W)
        x0, y0, x1, y1 = 2, 2, 42, 47

        def rahmen(e, kerbe):
            a, b, c, f = x0 + e, y0 + e, x1 - e, y1 - e
            k = 5
            if kerbe:
                d.line([(a + k, b), (c - k, b), (c - k, b + k), (c, b + k), (c, f - k), (c - k, f - k), (c - k, f), (a + k, f), (a + k, f - k), (a, f - k), (a, b + k), (a + k, b + k), (a + k, b)], fill=K)
            else:
                d.rectangle((a, b, c, f), outline=K)

        if art != "kein":
            rahmen(0, art in ("ecken", "zierecken"))
        if art in ("doppelt", "zierecken", "zier"):
            rahmen(3, art == "zierecken")
        if art in ("zierecken", "zier"):
            for y in (y0 + 1, y1 - 1):
                m = (x0 + x1) // 2
                d.polygon([(m - 4, y), (m, y - 3), (m + 4, y), (m, y + 3)], fill=W, outline=K)
        ahnen(d, 9, 24, 10, (9, 4), 6, 2, L, L, 1, L)
        ende()


if __name__ == "__main__":
    ZIEL.mkdir(exist_ok=True)
    leiste()
    kleine()
    zierecken()
    muster()
