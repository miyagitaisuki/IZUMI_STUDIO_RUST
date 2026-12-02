"""Writes the 28 ocean-blue Lottie stickers in public/lottie/ (spec: docs/PROMPT-LOTTIE-2026-11-27.md).

Pure shape layers, 60 fps, no assets, no text layers, no expressions. Stdlib only.
Layers and shapes are listed bottom-to-top here and reversed on output (Lottie draws the first item on top).
"""
import json
import math
import random
import re
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "public" / "lottie"
FR = 60

C50, C100, C200, C300, C400 = "#eff6ff", "#dbeafe", "#bfdbfe", "#93c5fd", "#60a5fa"
ACCENT, C700, NAVY, WHITE = "#2e92d6", "#1d4ed8", "#1e3a8a", "#ffffff"
GREEN, GREEN2, GREEN_BG, MINT = "#1f8a4c", "#34d399", "#d0fae5", "#b5f2da"
GOLD, AMBER, GOLD_BG, GOLD_SHINE = "#ffd230", "#f59e0b", "#fef3c6", "#fffbeb"
RED, RED2, RED_BG, PEACH = "#e6353b", "#fb7185", "#ffe4e6", "#fda4af"

EASE = ((0.33, 0.0), (0.25, 1.0))
LINEAR = ((0.0, 0.0), (1.0, 1.0))


# ---------- values ----------

def num(v):
    r = round(float(v), 3)
    return int(r) if r == int(r) else r


def rgb(h):
    return [num(int(h[i:i + 2], 16) / 255) for i in (1, 3, 5)] + [1]


def as_list(v):
    return [num(x) for x in v] if isinstance(v, (list, tuple)) else [num(v)]


class Anim(list):
    """[(frame, value)] keyframes."""

    def __init__(self, keys, ease=EASE):
        super().__init__(keys)
        self.ease = ease


def prop(v):
    if isinstance(v, Anim):
        (ox, oy), (ix, iy) = v.ease
        out = []
        for i, (t, val) in enumerate(v):
            k = {"t": num(t), "s": as_list(val)}
            if i + 1 < len(v):
                k["o"] = {"x": [ox], "y": [oy]}
                k["i"] = {"x": [ix], "y": [iy]}
            out.append(k)
        return {"a": 1, "k": out}
    if isinstance(v, (list, tuple)):
        return {"a": 0, "k": [num(x) for x in v]}
    return {"a": 0, "k": num(v)}


def sampled(fn, end, step=4):
    """Linear keyframes of fn(t) over 0..end; seamless when fn(0) == fn(end)."""
    ts = list(range(0, end, step)) + [end]
    return Anim([(t, fn(t)) for t in ts], LINEAR)


def pop(start=0, peak=112, dur=16):
    return Anim([(start, [0, 0]), (start + dur * 0.65, [peak, peak]), (start + dur, [100, 100])])


# ---------- shapes ----------

def transform(p=(0, 0), a=(0, 0), s=(100, 100), r=0, o=100):
    return {"ty": "tr", "p": prop(p), "a": prop(a), "s": prop(s), "r": prop(r), "o": prop(o),
            "sk": prop(0), "sa": prop(0)}


def ellipse(w, h=None, at=(0, 0)):
    h = w if h is None else h
    size = w if isinstance(w, Anim) else [w, h]
    return {"ty": "el", "d": 1, "p": prop(at), "s": prop(size)}


def rect(w, h, r=0, at=(0, 0)):
    size = h if isinstance(h, Anim) else [w, h]
    return {"ty": "rc", "d": 1, "p": prop(at), "s": prop(size), "r": prop(r)}


def bezier(v, i, o, closed):
    clean = lambda pts: [[num(x), num(y)] for x, y in pts]
    return {"ty": "sh", "ks": {"a": 0, "k": {"v": clean(v), "i": clean(i), "o": clean(o), "c": closed}}}


def svg(d):
    """Absolute M/L/C/Q/Z path data -> list of Lottie paths."""
    tokens = re.findall(r"[MLCQZ]|-?\d*\.?\d+", d)
    paths, v, i, o = [], [], [], []
    cmd, pos = None, 0

    def take(n):
        nonlocal pos
        vals = [float(x) for x in tokens[pos:pos + n]]
        pos += n
        return list(zip(vals[::2], vals[1::2]))

    def flush(closed):
        nonlocal v, i, o
        if not v:
            return
        if closed and len(v) > 1 and math.dist(v[0], v[-1]) < 0.01:
            i[0] = i[-1]
            v, i, o = v[:-1], i[:-1], o[:-1]
        paths.append(bezier(v, i, o, closed))
        v, i, o = [], [], []

    def add(pt, tin=(0, 0)):
        v.append(pt)
        i.append(tin)
        o.append((0, 0))

    while pos < len(tokens):
        if tokens[pos].isalpha():
            cmd = tokens[pos]
            pos += 1
            if cmd == "Z":
                flush(True)
                continue
        if cmd == "M":
            flush(False)
            add(take(2)[0])
            cmd = "L"
        elif cmd == "L":
            add(take(2)[0])
        elif cmd == "C":
            c1, c2, end = take(6)
            o[-1] = (c1[0] - v[-1][0], c1[1] - v[-1][1])
            add(end, (c2[0] - end[0], c2[1] - end[1]))
        elif cmd == "Q":
            q, end = take(4)
            o[-1] = ((q[0] - v[-1][0]) * 2 / 3, (q[1] - v[-1][1]) * 2 / 3)
            add(end, ((q[0] - end[0]) * 2 / 3, (q[1] - end[1]) * 2 / 3))
    flush(False)
    return paths


def sparkle_path(r, k=0.16):
    c = r * k
    return svg(f"M 0 {-r} Q {c} {-c} {r} 0 Q {c} {c} 0 {r} Q {-c} {c} {-r} 0 Q {-c} {-c} 0 {-r} Z")


def poly(points, closed=True):
    zero = [(0, 0)] * len(points)
    return [bezier(points, zero, zero, closed)]


def star_poly(r_out, r_in):
    pts = []
    for n in range(10):
        r = r_out if n % 2 == 0 else r_in
        a = -math.pi / 2 + n * math.pi / 5
        pts.append((r * math.cos(a), r * math.sin(a)))
    return poly(pts)


def sh(paths, fill=None, stroke=None, w=0, trim=None, fo=100, so=100, **tr):
    """A group: paths + optional trim, stroke (over) fill + transform."""
    items = list(paths) if isinstance(paths, list) else [paths]
    if trim:
        start, end = trim
        items.append({"ty": "tm", "s": prop(start), "e": prop(end), "o": prop(0), "m": 1})
    if stroke:
        color = stroke if isinstance(stroke, dict) else {"a": 0, "k": rgb(stroke)}
        items.append({"ty": "st", "c": color, "o": prop(so), "w": prop(w), "lc": 2, "lj": 2})
    if fill:
        items.append({"ty": "fl", "c": {"a": 0, "k": rgb(fill)}, "o": prop(fo), "r": 1})
    return {"ty": "gr", "it": items + [transform(**tr)]}


def group(children, **tr):
    return {"ty": "gr", "it": list(reversed(children)) + [transform(**tr)]}


def layer(shapes, p=None, a=(0, 0), s=(100, 100), r=0, o=100, ip=0, op=None):
    return {"shapes": shapes, "p": p, "a": a, "s": s, "r": r, "o": o, "ip": ip, "op": op}


def lottie(name, w, h, op, layers):
    out = []
    for n, l in enumerate(reversed(layers)):
        p = l["p"] if l["p"] is not None else (w / 2, h / 2)
        ks = {"o": prop(l["o"]), "r": prop(l["r"]), "p": prop(p), "a": prop(l["a"]), "s": prop(l["s"])}
        out.append({"ddd": 0, "ind": n + 1, "ty": 4, "nm": f"l{n + 1}", "sr": 1, "ks": ks, "ao": 0,
                    "shapes": list(reversed(l["shapes"])), "ip": l["ip"],
                    "op": op if l["op"] is None else l["op"], "st": 0, "bm": 0})
    return {"v": "5.7.0", "fr": FR, "ip": 0, "op": op, "w": w, "h": h, "nm": name, "ddd": 0,
            "assets": [], "layers": out}


def square(name, op, layers):
    return lottie(name, 240, 240, op, layers)


def halo(d, color=C50, o=100, s=None, op_=100):
    return layer([sh(ellipse(d), fill=color, fo=op_)], s=s or pop(0, 106, 18), o=o)


def twinkle(at, r, color, start, op, p=None, base=(120, 120)):
    """A 4-point sparkle that pops in at `start` and keeps breathing gently."""
    keys = [(start, [0, 0]), (start + 10, [120, 120]), (start + 18, [90, 90]),
            (min(op - 1, start + 30), [104, 104])]
    return layer([sh(sparkle_path(r), fill=color)], p=(base[0] + at[0], base[1] + at[1]),
                 s=Anim(keys), r=Anim([(start, 0), (op, 20)]), ip=start)


# ---------- glyphs (stroked, centred on 0,0) ----------

GLYPHS = {  # 30 x 44 box: x -15..15, y -22..22
    "1": "M -8 -13 L 3 -22 L 3 22",
    "2": "M -13 -11 C -13 -26 14 -27 14 -10 C 14 0 4 6 -14 22 L 15 22",
    "3": "M -12 -17 C -4 -27 14 -23 13 -11 C 12 -3 5 -1 -3 -1 C 6 -1 15 3 14 11 C 13 24 -7 26 -14 17",
    "4": "M 6 22 L 6 -22 L -15 9 L 15 9",
    "5": "M 12 -22 L -10 -22 L -12 -2 C -2 -10 15 -6 15 8 C 15 24 -6 27 -14 17",
    "O": "M 0 -22 C 20 -22 20 22 0 22 C -20 22 -20 -22 0 -22 Z",
    "K": "M -12 -22 L -12 22 M 13 -22 L -12 3 M -3 -5 L 14 22",
    "N": "M -12 22 L -12 -22 L 12 22 L 12 -22",
    "G": "M 13 -15 C 4 -28 -15 -20 -15 0 C -15 22 5 28 14 16 L 14 2 L 2 2",
    "Đ": "M -10 -22 L -10 22 L 0 22 C 21 22 21 -22 0 -22 L -10 -22 M -17 0 L 1 0",
    "Ă": "M -15 22 L 0 -18 L 15 22 M -9 8 L 9 8 M -8 -32 C -6 -25 6 -25 8 -32",
    "Ý": "M -15 -22 L 0 0 L 15 -22 M 0 0 L 0 22 M -1 -28 L 8 -37",
}


def word(text, color, w, scale=100, at=(0, 0), gap=40):
    widths = [18 if ch == " " else gap for ch in text]
    x = -sum(widths) / 2
    glyphs = []
    for ch, adv in zip(text, widths):
        if ch != " ":
            glyphs.append(sh(svg(GLYPHS[ch]), stroke=color, w=w, p=(x + adv / 2, 0)))
        x += adv
    return group(glyphs, p=at, s=(scale, scale))


HAND = ("M -14 12 C -14 -5 14 -5 14 12 L 14 68 C 14 52 38 52 38 70 C 38 56 62 58 62 76 "
        "C 62 64 84 66 84 86 L 84 116 C 84 150 66 168 36 168 L 24 168 C 0 168 -10 158 -22 140 "
        "L -46 104 C -56 86 -36 76 -24 90 L -14 102 Z")


def hand(width=5):
    return [sh(svg(HAND), fill=WHITE, stroke=NAVY, w=width),
            sh(svg("M 14 68 L 14 92 M 38 70 L 38 92 M 62 76 L 62 94"), stroke=NAVY, w=width),
            sh(svg("M -4 24 L -4 94"), stroke=C100, w=7)]


# ---------- 01-10 remakes ----------

def audio_wave():
    bars = []
    colors = [C100, C200, C300, C400, ACCENT, ACCENT, ACCENT, C400, C300, C200, C100]
    amps = [18, 26, 34, 42, 46, 48, 46, 42, 34, 26, 18]
    for n, (color, amp) in enumerate(zip(colors, amps)):
        phase, k = n * 1.7, 1 + n % 2

        def height(t, amp=amp, phase=phase, k=k):
            return [18, 22 + amp * (0.5 + 0.5 * math.sin(2 * math.pi * k * t / 60 + phase)) * 1.5]

        x = (n - 5) * 29
        bars.append(sh(rect(18, sampled(height, 60, 3), 9, at=(x, 0)), fill=color))
        if 3 <= n <= 7:
            bars.append(sh(ellipse(5, at=(x - 3, 0)), fill=WHITE, fo=75))
    return lottie("audio_wave", 360, 120, 60, [layer(bars)])


def badge_question():
    q = "M -42 -42 C -42 -100 52 -100 48 -42 C 46 -12 4 -12 2 28"
    mark = [sh(svg(q), stroke=NAVY, w=46), sh(svg(q), stroke=C400, w=30),
            sh(svg("M -37 -52 C -32 -72 -10 -80 8 -76"), stroke=WHITE, w=8)]
    dot = [sh(ellipse(40), fill=C400, stroke=NAVY, w=8), sh(ellipse(10, at=(-7, -7)), fill=WHITE)]
    wiggle = Anim([(0, 0), (16, 0), (24, -8), (34, 6), (44, 0)])
    return square("badge_question", 60, [
        halo(208, C50), halo(168, C100),
        layer(mark, s=pop(), r=wiggle),
        layer(dot, p=Anim([(0, [120, 190]), (22, [120, 190]), (30, [120, 178]), (38, [120, 193]), (46, [120, 190])]),
              s=pop(4)),
        twinkle((-80, -48), 18, C200, 14, 60), twinkle((82, -30), 14, C400, 20, 60),
        twinkle((70, 58), 12, WHITE, 26, 60),
    ])


def badge_sparkle():
    def star(at, r, fill, edge, start):
        keys = [(start, [0, 0]), (start + 12, [118, 118]), (start + 20, [100, 100]),
                (start + 34, [92, 92]), (start + 48, [104, 104]), (89, [100, 100])]
        return layer([sh(sparkle_path(r), fill=fill, stroke=edge, w=4),
                      sh(sparkle_path(r * 0.4), fill=WHITE)],
                     p=(120 + at[0], 120 + at[1]), s=Anim(keys),
                     r=Anim([(start, -15), (start + 30, 15), (89, 0)]), ip=start)

    dots = [sh(ellipse(d, at=at), fill=c) for d, at, c in
            [(12, (-72, -50), C400), (9, (80, 12), C200), (10, (-40, 78), C200), (7, (36, -84), C400)]]
    return square("badge_sparkle", 90, [
        halo(206, C50), halo(160, C100, op_=70),
        layer(dots, o=Anim([(10, 0), (24, 100), (46, 45), (68, 100), (89, 90)])),
        star((-8, 4), 80, GOLD, AMBER, 0),
        star((62, -58), 34, C400, ACCENT, 8),
        star((54, 60), 28, C200, C400, 16),
    ])


def tap_hand():
    tip = (88, 54)

    def ring(color, w, start, size):
        return layer([sh(ellipse(Anim([(start, [20, 20]), (start + 32, [size, size])])), stroke=color, w=w)],
                     p=tip, o=Anim([(start, 100), (start + 32, 0)]), ip=start)

    return square("tap_hand", 72, [
        layer([sh(ellipse(44), fill=C50, stroke=C100, w=3)], p=tip, s=pop(22, 130, 12),
              o=Anim([(22, 100), (52, 0)]), ip=22),
        ring(C200, 5, 28, 124), ring(C400, 6, 24, 88),
        layer(hand(), p=Anim([(0, [170, 186]), (16, [100, 68]), (22, [88, 54]), (26, [88, 54]),
                              (36, [98, 64]), (71, [96, 62])]),
              r=-20, s=Anim([(18, [100, 100]), (23, [92, 92]), (32, [100, 100])]),
              o=Anim([(0, 0), (10, 100)])),
    ])


def second_pulses(radius, color, width):
    out = []
    for start in range(0, 300, 60):
        out.append(layer([sh(ellipse(radius * 2), stroke=color, w=width)],
                         s=Anim([(start, [100, 100]), (start + 30, [110, 110])]),
                         o=Anim([(start, 80), (start + 30, 0)]), ip=start, op=start + 31))
    return out


def ring_colors():
    return prop(Anim([(0, rgb(C400)[:3] + [1]), (236, rgb(ACCENT)[:3] + [1]), (252, rgb(AMBER)[:3] + [1])], LINEAR))


def progress_ring(radius, width):
    return [sh(ellipse(radius * 2), stroke=ring_colors(), w=width,
               trim=(0, Anim([(0, 100), (300, 0)], LINEAR)))]


def timer_ring():
    tip = [sh(ellipse(24, at=(0, -98)), fill=C100, fo=80), sh(ellipse(10, at=(0, -98)), fill=WHITE)]
    return square("timer_ring", 300, [
        layer([sh(ellipse(196), fill=C50, fo=70)]),
        *second_pulses(98, C200, 5),
        layer([sh(ellipse(196), stroke=C100, w=18)]),
        layer(progress_ring(98, 18)),
        layer(tip, r=Anim([(0, 360), (300, 0)], LINEAR)),
    ])


def confetti_burst():
    rng = random.Random(7)
    colors = [C400, C200, C100, ACCENT, GOLD, MINT, C400, GOLD, ACCENT, WHITE]
    layers = []
    for n in range(24):
        color, kind = colors[n % len(colors)], n % 5
        if kind == 0:
            shape = sh(rect(14, 30, 5), fill=color)
        elif kind == 1:
            shape = sh(star_poly(16, 7), fill=color, stroke=color, w=4)
        elif kind == 2:
            shape = sh(ellipse(17), fill=color)
        elif kind == 3:
            shape = sh(poly([(0, -13), (13, 10), (-13, 10)]), fill=color, stroke=color, w=4)
        else:
            shape = sh(svg("M -16 4 Q -8 -12 0 0 Q 8 12 16 -4"), stroke=color, w=7)
        edge = {C100: C400, WHITE: C300}.get(color)
        if edge and kind != 4:
            shape = group([shape, sh(ellipse(7), fill=edge)])
        angle = math.radians(-90 + (n - 11.5) * 11 + rng.uniform(-8, 8))
        dist = rng.uniform(110, 215)
        apex = (250 + math.cos(angle) * dist, 260 + math.sin(angle) * dist)
        mid = (apex[0] + math.cos(angle) * 22, apex[1] + 45)
        end = (mid[0] + rng.uniform(-30, 30), min(478, mid[1] + rng.uniform(80, 140)))
        spin = rng.choice([-1, 1]) * rng.uniform(220, 520)
        flip = Anim([(t, [100 if i % 2 == 0 else 35, 100]) for i, t in enumerate(range(0, 151, 25))])
        layers.append(layer([group([shape], s=flip)],
                            p=Anim([(0, (250, 260)), (22, apex), (60, mid), (150, end)]),
                            r=Anim([(0, 0), (150, spin)], LINEAR),
                            s=Anim([(0, [30, 30]), (12, [150, 150])]),
                            o=Anim([(0, 100), (115, 100), (146, 0)])))
    return lottie("confetti_burst", 500, 500, 150, layers)


def check():
    dots = [sh(ellipse(d, at=at), fill=c) for d, at, c in
            [(14, (-84, -66), C400), (10, (90, -40), C400), (12, (70, 78), C200)]]
    return square("check", 60, [
        layer([sh(ellipse(186), stroke=C200, w=8)], s=Anim([(8, [86, 86]), (24, [111, 111]), (36, [106, 106])]),
              o=Anim([(8, 0), (14, 100), (36, 75)])),
        halo(192, C100, s=pop(0, 108, 20), op_=80),
        layer([sh(ellipse(168), fill=GREEN), sh(ellipse(148), stroke=GREEN2, w=6)], s=pop(0, 114, 18)),
        layer([sh(svg("M -40 4 L -12 32 L 44 -28"), stroke=WHITE, w=21, trim=(0, Anim([(10, 0), (30, 100)])))],
              ip=10),
        layer(dots, s=pop(24, 110, 16), ip=24),
    ])


def cross():
    shake = Anim([(0, [120, 120]), (28, [120, 120]), (32, [114, 120]), (36, [126, 120]),
                  (41, [117, 120]), (46, [120, 120])])

    def stroke_x(d, start):
        return layer([sh(svg(d), stroke=WHITE, w=21, trim=(0, Anim([(start, 0), (start + 12, 100)])))],
                     p=shake, ip=start)

    return square("cross", 60, [
        layer([sh(ellipse(194), stroke=RED_BG, w=11), sh(ellipse(172), fill=RED), sh(ellipse(152), stroke=RED2, w=5)],
              p=shake, s=pop(0, 112, 14)),
        stroke_x("M -32 -32 L 32 32", 10),
        stroke_x("M 32 -32 L -32 32", 18),
    ])


def star():
    body = [sh(star_poly(86, 43), stroke=AMBER, w=24), sh(star_poly(86, 43), fill=GOLD, stroke=GOLD, w=12),
            sh(svg("M -34 -13 Q -16 -18 -9 -44"), stroke=GOLD_SHINE, w=10)]

    def spark(at, r, color, start):
        return layer([sh(sparkle_path(r), fill=color)],
                     p=Anim([(start, (120 + at[0] * 0.8, 120 + at[1] * 0.8)), (56, (120 + at[0], 120 + at[1]))]),
                     s=Anim([(start, [0, 0]), (start + 14, [120, 120]), (start + 26, [85, 85]), (66, [100, 100])]),
                     ip=start)

    return square("star", 72, [
        halo(206, C50), halo(180, C100, op_=60),
        layer(body, p=(120, 126), s=pop(0, 120, 24), r=Anim([(0, -45), (20, 0)])),
        spark((-88, -62), 20, C400, 18), spark((90, -48), 15, C200, 24), spark((78, 74), 17, C400, 30),
    ])


def badge_sweat():
    drop = "M 0 -82 C 14 -48 54 -6 54 30 C 54 62 30 82 0 82 C -30 82 -54 62 -54 30 C -54 -6 -14 -48 0 -82 Z"
    body = [sh(svg(drop), fill=C400),
            sh(svg(drop), fill=C200, p=(-6, 3), s=(72, 74)),
            sh(svg(drop), fill=C100, p=(-12, 5), s=(42, 46)),
            sh(svg(drop), stroke=NAVY, w=7),
            sh(ellipse(17, 32), fill=WHITE, p=(-24, 24), r=22),
            sh(ellipse(9), fill=WHITE, p=(-14, 52))]
    fade = Anim([(0, 0), (6, 100), (58, 100), (72, 0)])
    return square("badge_sweat", 72, [
        layer([sh(ellipse(188), fill=C50, fo=90)], s=pop(0, 106, 14), o=fade),
        layer(body, p=Anim([(0, (120, 100)), (12, (120, 100)), (56, (120, 136)), (72, (120, 139))]),
              s=Anim([(0, [20, 20]), (6, [88, 116]), (10, [110, 90]), (15, [100, 100])]),
              r=Anim([(12, -4), (34, 2), (45, -2), (56, 1)]), o=fade),
    ])


# ---------- 11-15 conversation ----------

CLOUD = ("M -62 52 C -106 52 -112 -6 -74 -16 C -82 -58 -30 -78 -6 -52 C 18 -80 72 -66 70 -26 "
         "C 108 -26 108 52 62 52 Z")


def badge_thinking():
    def bob(t):
        return (120, 112 + 5 * math.sin(2 * math.pi * t / 90))

    layers = [
        layer([sh(svg(CLOUD), stroke=C50, w=20)], p=sampled(bob, 90, 5)),
        layer([sh(ellipse(24, at=(-64, 74)), fill=WHITE, stroke=C400, w=5),
               sh(ellipse(13, at=(-86, 96)), fill=WHITE, stroke=C400, w=4)], p=sampled(bob, 90, 5)),
        layer([sh(svg(CLOUD), fill=WHITE, stroke=C400, w=5)], p=sampled(bob, 90, 5)),
    ]
    for n, x in enumerate((-34, 0, 34)):
        def hop(t, n=n, x=x):
            phase = ((t - n * 12) % 90) / 36
            lift = math.sin(math.pi * phase) * 14 if phase < 1 else 0
            return (bob(t)[0] + x, bob(t)[1] + 6 - lift)

        layers.append(layer([sh(ellipse(20), fill=NAVY)], p=sampled(hop, 90, 3)))
    return square("badge_thinking", 90, layers)


HEART = ("M 0 74 C -26 56 -88 18 -88 -26 C -88 -76 -24 -88 0 -44 C 24 -88 88 -76 88 -26 "
         "C 88 18 26 56 0 74 Z")


def badge_heart():
    body = [sh(svg(HEART), fill=C400),
            sh(svg(HEART), fill=C200, p=(-8, -6), s=(62, 62), o=75),
            sh(svg(HEART), stroke=NAVY, w=8),
            sh(svg("M -66 -28 C -66 -48 -52 -58 -36 -56"), stroke=WHITE, w=11),
            sh(ellipse(10, at=(-66, -8)), fill=WHITE)]
    beat = Anim([(0, [0, 0]), (12, [115, 115]), (18, [100, 100]), (28, [100, 100]), (32, [110, 110]),
                 (37, [100, 100]), (42, [108, 108]), (48, [100, 100])])

    def mini(shape, at, start):
        return layer([shape], p=Anim([(start, (120 + at[0], 120 + at[1])), (71, (120 + at[0], 96 + at[1]))]),
                     s=pop(start, 120, 14), ip=start)

    return square("badge_heart", 72, [
        halo(210, C50),
        layer(body, p=(120, 130), s=beat),
        mini(sh(svg(HEART), fill=C100, stroke=C400, w=14, s=(22, 22)), (82, -60), 22),
        mini(sh(sparkle_path(17), fill=GOLD), (-88, -50), 30),
    ])


def badge_shy():
    body = [sh(rect(184, 168, 70), fill=C50), sh(rect(150, 136, 58), fill=C100, fo=80)]
    wave = [sh(svg("M -52 -34 Q -39 -56 -26 -38 Q -13 -20 0 -38 Q 13 -56 26 -38 Q 39 -20 52 -38"),
               stroke=C400, w=9),
            sh(svg("M 40 -60 C 66 -72 78 -46 60 -40 C 48 -36 44 -52 56 -54"), stroke=C200, w=7)]
    blush = [sh(svg(f"M {x} 40 L {x + 14} 14"), stroke=PEACH, w=9) for x in (-36, -7, 22)]
    fade = Anim([(62, 100), (72, 70)])
    wiggle = Anim([(0, -14), (6, 10), (11, -8), (16, 6), (22, 0), (38, -3), (52, 2), (60, 0)])
    return square("badge_shy", 72, [
        layer(body, s=pop(0, 112, 18), r=wiggle, o=fade),
        layer(wave + blush, s=pop(4, 112, 18), r=wiggle, o=fade),
        twinkle((-82, -66), 17, C400, 18, 72), twinkle((84, 58), 14, C400, 26, 72),
    ])


def badge_sigh():
    puff = ("M -48 38 C -86 36 -82 -12 -46 -10 C -50 -48 6 -60 18 -28 C 46 -52 86 -22 66 4 "
            "C 94 20 70 58 38 44 C 24 66 -14 64 -22 46 C -30 52 -42 48 -48 38 Z")
    body = [sh(svg(puff), fill=C100, stroke=C400, w=4),
            sh(svg("M -34 -4 C -34 -30 -8 -38 4 -24"), stroke=WHITE, w=8),
            sh(svg("M 18 -6 C 40 -14 48 14 30 18 C 18 20 16 4 28 6"), stroke=C400, w=4)]
    curls = [sh(svg("M -100 62 C -80 74 -62 68 -56 54 C -52 44 -66 40 -68 50"), stroke=C400, w=5),
             sh(svg("M -92 86 C -66 96 -34 90 -24 70"), stroke=C200, w=5)]
    move = Anim([(0, (88, 156)), (48, (132, 110)), (72, (142, 100))])
    fade = Anim([(0, 0), (6, 100), (48, 100), (72, 0)])
    return square("badge_sigh", 72, [
        layer(curls, p=Anim([(0, (110, 128)), (48, (126, 112))]), o=fade),
        layer(body, p=move, s=Anim([(0, [35, 35]), (20, [96, 96]), (48, [106, 106]), (72, [114, 114])]),
              r=Anim([(0, 0), (48, -8)]), o=fade),
    ])


def speech_typing():
    pill = ("M -64 -42 L 64 -42 C 120 -42 120 40 64 40 L -50 40 C -62 52 -80 54 -92 52 "
            "C -82 46 -80 38 -82 32 C -114 14 -108 -42 -64 -42 Z")
    layers = [layer([sh(svg(pill), fill=C50, stroke=C400, w=4)], p=(120, 56))]
    for n, (x, color) in enumerate(zip((-34, 0, 34), (ACCENT, C400, C700))):
        def phase(t, n=n):
            u = ((t - n * 12) % 72) / 30
            return math.sin(math.pi * u) if u < 1 else 0

        layers.append(layer(
            [sh(ellipse(20), fill=color)],
            p=sampled(lambda t, x=x, f=phase: (120 + x, 58 - 16 * f(t)), 72, 3),
            s=sampled(lambda t, f=phase: [100 - 8 * f(t), 100 + 12 * f(t)], 72, 3),
            o=sampled(lambda t, f=phase: 65 + 35 * f(t), 72, 3)))
    return lottie("speech_typing", 240, 120, 72, layers)


# ---------- 16-21 board annotations ----------

def arrow_handdrawn_blue():
    body = "M -122 66 C -84 76 -30 62 6 28 C 38 -2 64 -36 112 -62"
    head = "M 62 -68 Q 90 -62 116 -64 Q 108 -38 104 -14"

    def stroke(d, start, end):
        return [sh(svg(d), stroke=C200, w=17, trim=(0, Anim([(start, 0), (end, 100)])), p=(3, 4)),
                sh(svg(d), stroke=C700, w=9, trim=(0, Anim([(start, 0), (end, 100)])))]

    wiggle = Anim([(30, (150, 100)), (34, (152, 98)), (39, (148, 101)), (44, (151, 100)), (48, (150, 100))])
    return lottie("arrow_handdrawn_blue", 300, 200, 48, [
        layer(stroke(body, 0, 22), p=wiggle),
        layer(stroke(head, 18, 30), p=wiggle, ip=18),
    ])


def underline_draw_blue():
    return lottie("underline_draw_blue", 320, 80, 42, [
        layer([sh(svg("M -135 -2 C -70 -16 50 -18 135 -8"), stroke=C400, w=8,
                  trim=(0, Anim([(0, 0), (22, 100)])))],
              s=Anim([(32, [100, 100]), (36, [101, 112]), (42, [100, 100])])),
        layer([sh(svg("M -112 18 C -50 6 36 4 118 12"), stroke=C200, w=4,
                  trim=(0, Anim([(10, 0), (32, 100)])))], ip=10),
    ])


def circle_highlight_blue():
    # Starts top-right, runs counterclockwise, overshoots past the start.
    loop = ("M 54 -64 C 30 -88 -62 -90 -86 -36 C -108 18 -62 82 6 80 C 70 78 100 40 90 -10 "
            "C 80 -58 26 -84 -26 -72")
    return square("circle_highlight_blue", 60, [
        layer([sh(svg(loop), stroke=C400, w=8, trim=(0, Anim([(0, 0), (34, 100)])))]),
        twinkle((86, -74), 17, GOLD, 32, 60),
        twinkle((100, -46), 11, C200, 36, 60),
        twinkle((62, -92), 10, C400, 40, 60),
    ])


def ripple(path_fn, start, end, color=C100, width=10, grow=(88, 118)):
    return layer([path_fn(color, width)], s=Anim([(start, [grow[0]] * 2), (end, [grow[1]] * 2)]),
                 o=Anim([(start, 100), (end, 0)]), ip=start, op=end)


def stamp_ok():
    slam = Anim([(0, [160, 160]), (8, [92, 92]), (13, [104, 104]), (18, [100, 100])])
    body = [sh(ellipse(196), stroke=C200, w=5), sh(ellipse(178), fill=GREEN_BG, fo=90),
            sh(ellipse(178), stroke=GREEN, w=8), sh(ellipse(154), stroke=GREEN, w=3),
            sh(ellipse(44, at=(0, -34)), stroke=GREEN, w=9),
            word("OK", GREEN, 10, 98, at=(0, 31), gap=44)]
    return square("stamp_ok", 60, [
        ripple(lambda c, w: sh(ellipse(186), stroke=c, w=w), 12, 40),
        layer(body, s=slam, r=-6, o=Anim([(0, 0), (6, 100)])),
    ])


def stamp_ng():
    shake = Anim([(18, (120, 120)), (21, (111, 120)), (24, (129, 120)), (27, (112, 120)),
                  (30, (128, 120)), (33, (116, 120)), (36, (120, 120))])
    body = [sh(rect(180, 180, 28), fill=RED_BG, stroke=RED, w=8),
            sh(svg("M -22 -60 L 22 -16 M 22 -60 L -22 -16"), stroke=RED, w=12),
            word("NG", RED, 11, 112, at=(0, 36))]
    return square("stamp_ng", 60, [
        layer(body, p=shake, s=Anim([(0, [155, 155]), (10, [95, 95]), (16, [100, 100])]), r=6,
              o=Anim([(0, 0), (6, 100)])),
    ])


def swap_arrows():
    # Arc of radius 70 over the top, drawn right -> left, with an arrowhead at the left end.
    arc = "M 66 -24 C 55 -52 30 -70 0 -70 C -36 -70 -64 -45 -69 -10"
    head = "M -88 -24 L -69 -3 L -48 -21"

    def arrow(color, rotation):
        return group([sh(svg(arc), stroke=color, w=19), sh(svg(head), stroke=color, w=17),
                      sh(svg("M 40 -57 C 26 -68 4 -72 -14 -68"), stroke=C100, w=5)], r=rotation)

    return square("swap_arrows", 72, [
        layer([sh(ellipse(196), fill=C50), sh(ellipse(80), fill=C100, fo=70)], s=pop(0, 106, 14)),
        layer([arrow(C400, 0), arrow(NAVY, 180)], s=pop(0, 112, 14),
              r=Anim([(16, 0), (42, 190), (50, 176), (60, 180)])),
    ])


# ---------- 22-25 quiz / shorts ----------

def countdown_5s():
    layers = [layer([sh(ellipse(190), fill=C50)]), *second_pulses(97, C200, 6),
              layer([sh(ellipse(190), stroke=C100, w=14)]), layer(progress_ring(95, 14))]
    for n, digit in enumerate("54321"):
        start = n * 60
        layers.append(layer([sh(svg(GLYPHS[digit]), stroke=NAVY, w=7.5)], s=Anim(
            [(start, [230, 230]), (start + 12, [200, 200])]), ip=start, op=start + 60))
    return square("countdown_5s", 300, layers)


def mic_speak():
    layers = [layer([sh(ellipse(196), fill=C50)])]
    for offset, color in ((0, C400), (36, C200)):
        for side in (1, -1):
            def u(t, offset=offset):
                return ((t + offset) % 72) / 72

            layers.append(layer(
                [sh(svg("M 0 -32 C 18 -14 18 14 0 32"), stroke=color, w=8)],
                p=sampled(lambda t, side=side, u=u: (120 + side * (56 + 38 * u(t)), 106), 72, 3),
                s=sampled(lambda t, side=side, u=u: [side * (80 + 45 * u(t)), 80 + 45 * u(t)], 72, 3),
                o=sampled(lambda t, u=u: 100 * math.sin(math.pi * u(t)), 72, 3)))
    mic = [sh(svg("M -50 -14 C -50 56 50 56 50 -14"), stroke=NAVY, w=10),
           sh(svg("M 0 38 L 0 66 M -30 68 L 30 68"), stroke=NAVY, w=11),
           sh(rect(66, 106, 33, at=(0, -28)), fill=C400, stroke=NAVY, w=6),
           sh(svg("M -17 -58 L -17 -20"), stroke=WHITE, w=9),
           sh(svg("M 8 -46 L 30 -46 M 8 -28 L 30 -28 M 8 -10 L 30 -10"), stroke=C100, w=5)]
    layers.append(layer(mic, p=(120, 116), s=sampled(
        lambda t: [103 - 3 * math.cos(2 * math.pi * t / 36)] * 2, 72, 3)))
    return square("mic_speak", 72, layers)


def crown_perfect():
    crown = "M -76 48 L -90 -42 L -40 -4 L 0 -62 L 40 -4 L 90 -42 L 76 48 Z"
    body = [sh(svg(crown), fill=GOLD, stroke=AMBER, w=10),
            sh(rect(158, 30, 10, at=(0, 56)), fill=GOLD, stroke=AMBER, w=8),
            sh(svg("M -62 30 L -68 -8"), stroke=GOLD_BG, w=9)]
    for at, d in (((-90, -46), 24), ((0, -66), 28), ((90, -46), 24)):
        body += [sh(ellipse(d, at=at), fill=C400, stroke=ACCENT, w=4),
                 sh(ellipse(d * 0.3, at=(at[0] - d * 0.16, at[1] - d * 0.16)), fill=C100)]
    for x in (-42, 0, 42):
        body += [sh(ellipse(18, at=(x, 56)), fill=C400, stroke=ACCENT, w=3),
                 sh(ellipse(5, at=(x - 3, 53)), fill=WHITE)]
    gleam = layer([sh(sparkle_path(20), fill=WHITE)], p=(120, 62), s=Anim(
        [(34, [0, 0]), (42, [100, 100]), (52, [0, 0])]), ip=34, op=53)
    return square("crown_perfect", 84, [
        halo(206, C50), halo(166, C100, op_=60),
        layer(body, p=Anim([(0, (120, 100)), (14, (120, 136)), (20, (120, 126)), (28, (120, 130))]),
              r=Anim([(0, -10), (14, 5), (28, 0)]), o=Anim([(0, 0), (8, 100)])),
        gleam,
        twinkle((-90, -76), 18, C200, 24, 84), twinkle((86, -80), 14, WHITE, 34, 84),
        twinkle((-100, 40), 12, WHITE, 44, 84), twinkle((100, 46), 17, C200, 54, 84),
    ])


def swipe_up():
    move = Anim([(0, (112, 140)), (10, (112, 140)), (42, (112, 95)), (58, (112, 95)), (60, (112, 140)),
                 (72, (112, 140))])
    fade = Anim([(0, 0), (9, 100), (48, 100), (58, 0), (72, 0)])

    def chevron(y, color, start):
        return layer([sh(svg("M -36 16 L 0 -16 L 36 16"), stroke=color, w=13)], p=(112, y),
                     o=Anim([(0, 30), (start, 30), (start + 12, 100), (start + 36, 30), (72, 30)]))

    trail = layer([sh(svg("M 0 0 L 0 -52"), stroke=C200, w=16, so=70,
                      trim=(0, Anim([(10, 0), (42, 100)])))], p=(112, 130),
                  o=Anim([(0, 0), (10, 0), (14, 100), (44, 100), (58, 0), (72, 0)]))
    return square("swipe_up", 72, [
        trail, chevron(56, C200, 26), chevron(26, C400, 36),
        layer(hand(7), p=move, s=(58, 58), r=-10, o=fade),
    ])


# ---------- 26-28 overlays / CTA ----------

def water_ripple_loop():
    layers = []
    for n, (color, w) in enumerate(((C400, 4), (C200, 3), (C100, 3))):
        def u(t, n=n):
            return ((t + n * 60) % 180) / 180

        layers.append(layer(
            [sh(ellipse(340, 190), stroke=color, w=w)], p=(200, 225),
            s=sampled(lambda t, u=u: [8 + 92 * u(t)] * 2, 180, 10),
            o=sampled(lambda t, u=u: 65 * min(1, u(t) * 8) * (1 - u(t)), 180, 10)))
    for n, (x, d) in enumerate(((-58, 18), (34, 12), (-8, 14), (70, 20))):
        def u(t, n=n):
            return ((t + n * 50) % 180) / 180

        layers.append(layer(
            [sh(ellipse(d), fill=C100, fo=55, stroke=C400, w=2), sh(ellipse(d * 0.25, at=(-d * 0.18, -d * 0.18)), fill=WHITE)],
            p=sampled(lambda t, x=x, u=u: (200 + x + 7 * math.sin(4 * math.pi * u(t)), 250 - 170 * u(t)), 180, 10),
            o=sampled(lambda t, u=u: 65 * math.sin(math.pi * u(t)), 180, 10)))
    return lottie("water_ripple_loop", 400, 400, 180, layers)


def sparkle_ambient(name, w, h, spots):
    layers = []
    colors = [C400, C200, C100, WHITE, C200, C400, C50]
    for n, (fx, fy, size) in enumerate(spots):
        color, phase = colors[n % len(colors)], n * 2.4
        if n % 2 == 0:
            shapes = [sh(sparkle_path(size / 2, 0.12), fill=color)]
        else:
            shapes = [sh(ellipse(size), fill=color, fo=45), sh(ellipse(size * 0.5), fill=color)]
        layers.append(layer(
            shapes,
            p=sampled(lambda t, x=fx * w, y=fy * h, ph=phase: (
                x + 9 * math.sin(2 * math.pi * t / 240 + ph * 1.3), y - 13 * math.sin(2 * math.pi * t / 240 + ph)),
                240, 16),
            o=sampled(lambda t, ph=phase, k=1 + n % 2: 50 + 25 * math.sin(2 * math.pi * k * t / 240 + ph), 240, 16)))
    return lottie(name, w, h, 240, layers)


def sparkle_ambient_loop():
    return sparkle_ambient("sparkle_ambient_loop", 1920, 1080, [
        (0.05, 0.10, 36), (0.13, 0.22, 18), (0.22, 0.08, 26), (0.31, 0.15, 12), (0.07, 0.48, 22),
        (0.04, 0.82, 30), (0.16, 0.91, 14), (0.70, 0.11, 22), (0.80, 0.19, 36), (0.91, 0.07, 18),
        (0.95, 0.30, 28), (0.93, 0.60, 14), (0.86, 0.88, 32), (0.96, 0.90, 10)])


BELL = "M -26 18 C -20 10 -22 -4 -20 -12 C -17 -34 17 -34 20 -12 C 22 -4 20 10 26 18 Z"
CURSOR = "M 0 0 L 0 38 L 9 30 L 16 44 L 24 40 L 17 27 L 29 26 Z"


def subscribe_cta_vi():
    bell_at = (494, 90)

    def pill(fill, border=True):
        return sh(rect(540, 124, 62), fill=fill, stroke=C400 if border else None, w=5)

    bell = [sh(svg(BELL), fill=GOLD, stroke=NAVY, w=5, p=(0, 28)),
            sh(ellipse(12, at=(0, 53)), fill=NAVY),
            sh(ellipse(9, at=(0, -1)), fill=NAVY)]
    layers = [
        layer([pill(C50)], s=pop(0, 106, 20)),
        layer([pill(C100)], o=Anim([(52, 0), (58, 100)]), ip=52),
        layer([sh(ellipse(88), fill=ACCENT),
               sh(svg("M -12 -19 L 21 0 L -12 19 Z"), fill=WHITE, stroke=WHITE, w=7)],
              p=(92, 90), s=pop(6, 115, 18), ip=6),
        layer([word("ĐĂNG KÝ", NAVY, 7.5, 112, gap=42)], p=(290, 95), s=pop(8, 106, 18), ip=8),
        layer([sh(ellipse(84), fill=WHITE, stroke=C200, w=4)], p=bell_at, s=pop(10, 112, 18), ip=10),
        layer(bell, p=(494, 62), s=pop(12, 112, 18), ip=12,
              r=Anim([(54, 0), (59, -15), (65, 15), (71, -11), (77, 8), (84, 0)])),
    ]
    for n, (at, color) in enumerate((((-52, -42), C400), ((52, -40), GOLD), ((54, 36), ACCENT), ((-50, 40), GOLD))):
        start = 56 + n * 4
        layers.append(layer([sh(sparkle_path(15), fill=color)],
                            p=Anim([(start, (494 + at[0] * 0.5, 90 + at[1] * 0.5)),
                                    (start + 30, (494 + at[0], 90 + at[1]))]),
                            s=Anim([(start, [0, 0]), (start + 14, [115, 115]), (110, [0, 0])]),
                            ip=start, op=111))
    layers.append(layer([sh(svg(CURSOR), fill=WHITE, stroke=NAVY, w=4)],
                        p=Anim([(20, (576, 168)), (38, (500, 94)), (60, (500, 94)), (86, (530, 122))]),
                        s=Anim([(40, [100, 100]), (46, [78, 78]), (54, [100, 100])]),
                        o=Anim([(20, 0), (30, 100)]), ip=20))
    return lottie("subscribe_cta_vi", 600, 180, 150, layers)


BUILDERS = [
    audio_wave, badge_question, badge_sparkle, tap_hand, timer_ring, confetti_burst, check, cross, star,
    badge_sweat, badge_thinking, badge_heart, badge_shy, badge_sigh, speech_typing, arrow_handdrawn_blue,
    underline_draw_blue, circle_highlight_blue, stamp_ok, stamp_ng, swap_arrows, countdown_5s, mic_speak,
    crown_perfect, swipe_up, water_ripple_loop, sparkle_ambient_loop, subscribe_cta_vi,
]

if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    for build in BUILDERS:
        name = build.__name__
        data = json.dumps(build(), separators=(",", ":"), ensure_ascii=False)
        (OUT / f"{name}.json").write_text(data, encoding="utf-8")
        print(f"{name}.json {len(data) / 1024:.1f} KB")
