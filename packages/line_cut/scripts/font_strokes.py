#!/usr/bin/env python3
"""Chuyển chữ thành JSON các nét (stroke) từ font SVG nét đơn (Hershey/EMS).

Dùng:  python scripts/font_strokes.py FONT.svg "Xin chào" -o out.json

Chỉ dùng thư viện chuẩn. Ký tự thiếu dấu (à, á, ...) được ghép từ chữ gốc +
nét dấu (grave/acute...), và dấu được vẽ sau cùng của từ, như người viết thật.
"""
import argparse
import json
import math
import re
import sys
import unicodedata

# dấu Unicode kết hợp -> ký tự dấu rời có trong font, và độ dịch (x, y)
ACCENTS = {"̀": "`", "́": "´"}
ACCENT_SHIFT = (90.0, 0.0)


def load_glyphs(path):
    text = open(path, encoding="utf-8").read()
    em = re.search(r'units-per-em="(\d+)"', text)
    asc = re.search(r'ascent="(\d+)"', text)
    desc = re.search(r'descent="(-?\d+)"', text)
    meta = {"em": int(em.group(1)), "ascent": int(asc.group(1)), "descent": int(desc.group(1))}
    glyphs = {}
    for m in re.finditer(r"<glyph\b([^>]*)/>", text):
        attrs = dict(re.findall(r'([\w-]+)="([^"]*)"', m.group(1)))
        u = attrs.get("unicode")
        if not u:
            continue
        u = re.sub(r"&#x([0-9a-fA-F]+);", lambda x: chr(int(x.group(1), 16)), u)
        u = u.replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">")
        glyphs[u] = (float(attrs.get("horiz-adv-x", 0)), attrs.get("d", ""))
    return meta, glyphs


def parse_strokes(d):
    """'M x y L x y ... M ...' -> [[(x, y), ...], ...]"""
    strokes = []
    for part in re.split(r"(?=M)", d):
        nums = [float(v) for v in re.findall(r"-?\d+(?:\.\d+)?", part)]
        pts = list(zip(nums[0::2], nums[1::2]))
        if len(pts) >= 1:
            strokes.append(pts)
    return strokes


def decompose(ch):
    nfd = unicodedata.normalize("NFD", ch)
    base, marks = nfd[0], [m for m in nfd[1:] if m in ACCENTS]
    return base, marks


def build(glyphs, meta, text):
    x = 0.0
    out = []
    pending = []  # nét dấu của từ hiện tại
    flat = lambda: out.extend(pending) or pending.clear()
    for ch in text:
        if ch == " ":
            flat()
            x += glyphs.get(" ", (300, ""))[0]
            continue
        if ch in glyphs:
            base, marks = ch, []
        else:
            base, marks = decompose(ch)
        if base not in glyphs:
            print(f"thiếu ký tự: {ch!r}", file=sys.stderr)
            continue
        adv, d = glyphs[base]
        for s in parse_strokes(d):
            out.append([(px + x, py) for px, py in s])
        for m in marks:
            acc = ACCENTS[m]
            if acc not in glyphs:
                print(f"thiếu dấu: {m!r}", file=sys.stderr)
                continue
            for s in parse_strokes(glyphs[acc][1]):
                pending.append([(px + x + ACCENT_SHIFT[0], py + ACCENT_SHIFT[1]) for px, py in s])
        x += adv
    flat()
    return out, x


def smooth(pts):
    """Catmull-Rom -> Bezier để nét mượt thay vì gấp khúc."""
    d = f"M {pts[0][0]:.1f} {pts[0][1]:.1f}"
    for i in range(len(pts) - 1):
        p0 = pts[max(i - 1, 0)]
        p1, p2 = pts[i], pts[i + 1]
        p3 = pts[min(i + 2, len(pts) - 1)]
        c1 = (p1[0] + (p2[0] - p0[0]) / 6, p1[1] + (p2[1] - p0[1]) / 6)
        c2 = (p2[0] - (p3[0] - p1[0]) / 6, p2[1] - (p3[1] - p1[1]) / 6)
        d += f" C {c1[0]:.1f} {c1[1]:.1f} {c2[0]:.1f} {c2[1]:.1f} {p2[0]:.1f} {p2[1]:.1f}"
    return d


def to_json(strokes, width, meta, pad=60):
    top = meta["ascent"] + 80
    bottom = meta["descent"] - 40
    allx = [p[0] for s in strokes for p in s]
    minx = min(allx) - pad
    maxx = max(allx) + pad
    h = top - bottom
    res = []
    for s in strokes:
        pts = [(px - minx, top - py) for px, py in s]
        if len(pts) == 1:
            pts = [pts[0], (pts[0][0] + 0.1, pts[0][1])]
        d = smooth(pts)
        n = sum(math.dist(pts[i], pts[i + 1]) for i in range(len(pts) - 1))
        res.append({"d": d, "length": round(n, 1)})
    return {"width": round(maxx - minx, 1), "height": h, "strokes": res}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("font")
    ap.add_argument("text")
    ap.add_argument("-o", "--out", required=True)
    a = ap.parse_args()
    meta, glyphs = load_glyphs(a.font)
    strokes, width = build(glyphs, meta, a.text)
    data = to_json(strokes, width, meta)
    data["text"] = a.text
    with open(a.out, "w", encoding="utf-8") as f:
        json.dump(data, f, ensure_ascii=False)
    print(f"{len(data['strokes'])} nét -> {a.out}")


if __name__ == "__main__":
    main()
