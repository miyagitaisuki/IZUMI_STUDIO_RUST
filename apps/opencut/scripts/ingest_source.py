#!/usr/bin/env python3
"""Semantic Document Parser (`scripts/ingest_source.py`) -> `lesson_ir.json`.

Preserves pedagogical annotations from Word (`.docx`) and PDF (`.pdf`) teaching materials:
  - Furigana (`<w:ruby>` in Word; small kana spans above kanji in PDF) -> `ruby_dictionary` & `漢字{かな}`
  - Underlines (`<w:u>` in Word; horizontal vector strokes under text in PDF) -> `tag: "focus_underline"`
  - Red circles (`①..⑩, ◯, ⭕, Ⓐ..Ⓓ`, red RGB text, DrawingML `<w:drawing>` / `<wps:wsp>` / VML `<v:oval>`
    red strokes in Word; red vector ellipses/boxes with +12px horizontal padding in PDF; optional HSV Red Mask
    for rasterized PNGs) -> `tag: "red_circled"`
  - Hierarchical document blocks (`heading`, `paragraph`, `table`, `question`) modelled on `DoclingDocument`
    with `provenance` (`page`, `bbox`).
  - Auto-Chapter Splitter: splits exam-drill sources with > 5 questions into `lesson_ir_part01.json..partNN.json`
    and ranks the top 3 annotation-rich questions as `short_candidates`.

Usage:
  python scripts/ingest_source.py input.docx [-o lesson_ir.json] [--split 5] [--out-dir dir]
  python scripts/ingest_source.py input.pdf  [-o lesson_ir.json] [--split 5] [--out-dir dir]
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
import re
from typing import Any

# OpenXML namespaces for python-docx + lxml XPath
DOCX_NS = {
    "w": "http://schemas.openxmlformats.org/wordprocessingml/2006/main",
    "v": "urn:schemas-microsoft-com:vml",
    "wps": "http://schemas.microsoft.com/office/word/2010/wordprocessingShape",
    "a": "http://schemas.openxmlformats.org/drawingml/2006/main",
    "mc": "http://schemas.openxmlformats.org/markup-compatibility/2006",
    "wp": "http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing",
    "pic": "http://schemas.openxmlformats.org/drawingml/2006/picture",
}
_W = f"{{{DOCX_NS['w']}}}"


def _xpath(elem, expr: str):
    """Run lxml XPath with full `DOCX_NS` even on `python-docx` `BaseOxmlElement` subclasses."""
    from lxml import etree

    return etree.ElementBase.xpath(elem, expr, namespaces=DOCX_NS)

_CIRCLED_CHARS_RE = re.compile(r"[①②③④⑤⑥⑦⑧⑨⑩⑪⑫◯〇⭕ⒶⒷⒸⒹ]")
_QUESTION_START_RE = re.compile(
    r"^\s*(?:問\s*\d+|問題\s*\d+|Q\s*\d+|第\s*\d+\s*問|\(\s*\d+\s*\)|\d+\s*[\.．\)）])"
)
_KANA_ONLY_RE = re.compile(r"^[ぁ-ゖァ-ヺー・\s]+$")
_KANJI_RE = re.compile(r"[一-鿿々]")
_HEX_RGB_RE = re.compile(r"^#?([0-9a-fA-F]{6})$")


def is_red_hex(color: str | None) -> bool:
    """Return True if a Word/VML color string is in the red band (R > 180, G < 80, B < 80)."""
    if not color:
        return False
    c = color.strip().lower()
    if c in ("red", "crimson", "darkred", "firebrick"):
        return True
    m = _HEX_RGB_RE.match(c)
    if not m:
        return False
    raw = m.group(1)
    r, g, b = int(raw[0:2], 16), int(raw[2:4], 16), int(raw[4:6], 16)
    return r > 180 and g < 80 and b < 80


def is_red_rgb_int(color_int: int | None) -> bool:
    """Return True if a PyMuPDF 24-bit RGB integer is in the red band."""
    if color_int is None:
        return False
    r = (color_int >> 16) & 0xFF
    g = (color_int >> 8) & 0xFF
    b = color_int & 0xFF
    return r > 180 and g < 80 and b < 80


def is_red_float_rgb(rgb: tuple[float, ...] | list[float] | None) -> bool:
    """Return True if a PyMuPDF float RGB tuple (0..1) is in the red band."""
    if not rgb or len(rgb) < 3:
        return False
    return float(rgb[0]) > 0.70 and float(rgb[1]) < 0.32 and float(rgb[2]) < 0.32


def _bbox_intersects(a: tuple[float, float, float, float], b: tuple[float, float, float, float]) -> bool:
    return a[0] <= b[2] and a[2] >= b[0] and a[1] <= b[3] and a[3] >= b[1]


def _horiz_overlap_ratio(a: tuple[float, float, float, float], b: tuple[float, float, float, float]) -> float:
    inter = max(0.0, min(a[2], b[2]) - max(a[0], b[0]))
    width = max(1e-6, a[2] - a[0])
    return inter / width


# ---- HSV Red Mask fallback for rasterized pages ----------------------------


def detect_red_circles_in_image(
    image_path: str | Path,
    word_bboxes: list[dict[str, Any]],
    *,
    pad_x: int = 12,
    pad_y: int = 4,
    min_pixels: int = 24,
) -> list[dict[str, Any]]:
    """Detect red hand-drawn/floating ovals in a PNG via HSV red mask and intersect with word bboxes.

    Expands each detected red bbox horizontally by `pad_x` (default 12px per Masterplan edge-case matrix)
    so slightly off-center teacher ovals still capture the intended target word.
    """
    from PIL import Image
    import numpy as np

    im = Image.open(image_path).convert("RGB")
    arr = np.asarray(im, dtype=np.float32) / 255.0
    r, g, b = arr[:, :, 0], arr[:, :, 1], arr[:, :, 2]
    cmax = np.maximum(np.maximum(r, g), b)
    cmin = np.minimum(np.minimum(r, g), b)
    delta = cmax - cmin

    sat = np.where(cmax > 1e-6, delta / np.maximum(cmax, 1e-6), 0.0)
    val = cmax
    # Hue in degrees [0..360)
    hue = np.zeros_like(cmax)
    mask_d = delta > 1e-6
    r_max = mask_d & (cmax == r)
    g_max = mask_d & (cmax == g) & (~r_max)
    b_max = mask_d & (~r_max) & (~g_max)
    hue[r_max] = (60.0 * (((g[r_max] - b[r_max]) / delta[r_max]) % 6.0))
    hue[g_max] = 60.0 * (((b[g_max] - r[g_max]) / delta[g_max]) + 2.0)
    hue[b_max] = 60.0 * (((r[b_max] - g[b_max]) / delta[b_max]) + 4.0)

    red_mask = ((hue <= 16.0) | (hue >= 344.0)) & (sat >= 0.45) & (val >= 0.45)

    # Simple grid-connected component extraction (pure numpy/python, no cv2 required)
    ys, xs = np.nonzero(red_mask)
    if len(xs) < min_pixels:
        return []

    # Bucket red pixels into coarse 8x8 tiles to group nearby strokes of an oval quickly
    tile = 8
    tiles: dict[tuple[int, int], list[tuple[int, int]]] = {}
    for y, x in zip(ys.tolist(), xs.tolist()):
        tiles.setdefault((x // tile, y // tile), []).append((x, y))

    visited: set[tuple[int, int]] = set()
    red_boxes: list[tuple[float, float, float, float]] = []
    for key in tiles:
        if key in visited:
            continue
        stack = [key]
        visited.add(key)
        pts: list[tuple[int, int]] = []
        while stack:
            tx, ty = stack.pop()
            pts.extend(tiles[(tx, ty)])
            for dx in (-1, 0, 1):
                for dy in (-1, 0, 1):
                    nb = (tx + dx, ty + dy)
                    if nb in tiles and nb not in visited:
                        visited.add(nb)
                        stack.append(nb)
        if len(pts) < min_pixels:
            continue
        pxs = [p[0] for p in pts]
        pys = [p[1] for p in pts]
        x0, x1 = float(min(pxs)), float(max(pxs))
        y0, y1 = float(min(pys)), float(max(pys))
        if (x1 - x0) >= 8.0 and (y1 - y0) >= 8.0:
            red_boxes.append((x0 - pad_x, y0 - pad_y, x1 + pad_x, y1 + pad_y))

    matches: list[dict[str, Any]] = []
    for wb in word_bboxes:
        bb = wb.get("bbox")
        if not bb or len(bb) < 4:
            continue
        wrect = (float(bb[0]), float(bb[1]), float(bb[2]), float(bb[3]))
        for rbox in red_boxes:
            if _bbox_intersects(wrect, rbox):
                matches.append({
                    "tag": "red_circled",
                    "text": wb.get("text", ""),
                    "bbox": list(wrect),
                    "circle_bbox": [round(v, 1) for v in rbox],
                    "source": "hsv_red_mask",
                })
                break
    return matches


# ---- Word (.docx) Semantic Parser ------------------------------------------


def _run_format_info(r_elem) -> tuple[str | None, bool, bool]:
    """Return `(underline_val, underline_is_red, text_is_red)` for a `<w:r>` element."""
    rpr = r_elem.find(f"{_W}rPr")
    if rpr is None:
        return None, False, False
    u_el = rpr.find(f"{_W}u")
    u_val: str | None = None
    u_red = False
    if u_el is not None:
        val = u_el.attrib.get(f"{_W}val", "single")
        if val and val.lower() != "none":
            u_val = val
            u_color = u_el.attrib.get(f"{_W}color")
            if is_red_hex(u_color):
                u_red = True
    color_el = rpr.find(f"{_W}color")
    t_red = False
    if color_el is not None:
        t_red = is_red_hex(color_el.attrib.get(f"{_W}val"))
    return u_val, u_red, t_red


def _detect_red_shapes_in_paragraph(p_elem) -> list[dict[str, Any]]:
    """Detect floating red ovals/shapes inside a `<w:p>` (DrawingML `w:drawing`/`wps:wsp` and VML `v:oval`)."""
    found: list[dict[str, Any]] = []
    # 1. DrawingML shapes (`wps:wsp` or `w:drawing` containing a red stroke `a:ln//a:srgbClr`)
    for wsp in _xpath(p_elem, ".//wps:wsp"):
        stroke_colors = _xpath(wsp, ".//a:ln//a:srgbClr/@val")
        geom = _xpath(wsp, ".//a:prstGeom/@prst")
        if any(is_red_hex(c) for c in stroke_colors):
            inner_t = "".join(t for t in _xpath(wsp, ".//w:txbxContent//w:t/text()") if t).strip()
            found.append({
                "source": "xml_shape_oval",
                "geom": geom[0] if geom else "shape",
                "inner_text": inner_t,
            })

    # 2. Legacy VML `<v:oval>` (also inside `<mc:AlternateContent>`)
    for oval in _xpath(p_elem, ".//v:oval"):
        sc = oval.attrib.get("strokecolor")
        stroke_sub = _xpath(oval, "./v:stroke/@color")
        if is_red_hex(sc) or any(is_red_hex(c) for c in stroke_sub):
            inner_t = "".join(t for t in _xpath(oval, ".//w:t/text()") if t).strip()
            found.append({
                "source": "xml_shape_oval",
                "geom": "v:oval",
                "inner_text": inner_t,
            })
    return found


def _parse_docx_paragraph_elem(p_elem, block_id: str, ruby_dict: dict[str, str]) -> dict[str, Any] | None:
    """Parse one `<w:p>` element preserving `<w:ruby>`, `<w:u>`, red colors, and floating red shapes."""
    style_vals = _xpath(p_elem, "./w:pPr/w:pStyle/@w:val")
    style_name = style_vals[0] if style_vals else ""
    heading_level = 0
    m_head = re.match(r"^(?:Heading|見出し)\s*(\d+)$", style_name, re.IGNORECASE)
    if m_head:
        heading_level = int(m_head.group(1))

    spans: list[dict[str, Any]] = []
    annotations: list[dict[str, Any]] = []
    text_parts: list[str] = []
    plain_parts: list[str] = []

    def process_run(r_elem) -> None:
        # Check for `<w:ruby>` inside this run
        rubies = _xpath(r_elem, "./w:ruby")
        if rubies:
            for rb in rubies:
                base_runs = _xpath(rb, "./w:rubyBase//w:r")
                base_str = "".join(t for t in _xpath(rb, "./w:rubyBase//w:t/text()") if t)
                rt_str = "".join(t for t in _xpath(rb, "./w:rt//w:t/text()") if t)
                if not base_str:
                    continue
                if rt_str:
                    ruby_dict[base_str] = rt_str
                u_val, u_red, t_red = (None, False, False)
                for br in base_runs:
                    uv, ur, tr = _run_format_info(br)
                    u_val = u_val or uv
                    u_red = u_red or ur
                    t_red = t_red or tr
                tags: list[str] = []
                if u_val:
                    tags.append("focus_underline")
                    annotations.append({
                        "tag": "focus_underline",
                        "text": base_str,
                        "is_red": bool(u_red or t_red),
                        "source": "xml_underline",
                    })
                if t_red:
                    tags.append("red_circled")
                    annotations.append({
                        "tag": "red_circled",
                        "text": base_str,
                        "is_red": True,
                        "source": "xml_red_color",
                    })
                formatted = f"{base_str}{{{rt_str}}}" if rt_str else base_str
                text_parts.append(formatted)
                plain_parts.append(base_str)
                spans.append({
                    "text": formatted,
                    "plain_text": base_str,
                    "reading": rt_str or None,
                    "tags": tags,
                    "is_red": bool(t_red or u_red),
                    "underline": u_val,
                })
            return

        # Skip text that lives inside floating shape textboxes (handled separately by shape detector)
        if _xpath(r_elem, "ancestor::w:txbxContent"):
            return

        txt = "".join(t for t in _xpath(r_elem, "./w:t/text()") if t)
        if not txt:
            return
        u_val, u_red, t_red = _run_format_info(r_elem)
        tags: list[str] = []
        if u_val:
            tags.append("focus_underline")
            annotations.append({
                "tag": "focus_underline",
                "text": txt.strip(),
                "is_red": bool(u_red or t_red),
                "source": "xml_underline",
            })
        has_circled_unicode = bool(_CIRCLED_CHARS_RE.search(txt))
        if has_circled_unicode or t_red:
            tags.append("red_circled")
            annotations.append({
                "tag": "red_circled",
                "text": txt.strip(),
                "is_red": bool(t_red),
                "source": "unicode_circle" if has_circled_unicode else "xml_red_color",
            })
        text_parts.append(txt)
        plain_parts.append(txt)
        spans.append({
            "text": txt,
            "plain_text": txt,
            "tags": tags,
            "is_red": bool(t_red or u_red),
            "underline": u_val,
        })

    # Walk direct children (and hyperlink/ins wrappers) in document order
    for child in p_elem:
        tag = child.tag
        if tag == f"{_W}r":
            process_run(child)
        elif tag in (f"{_W}hyperlink", f"{_W}ins", f"{_W}smartTag", f"{_W}sdt"):
            for r_sub in _xpath(child, ".//w:r"):
                process_run(r_sub)

    # Check floating red oval/circle shapes anchored to this paragraph
    red_shapes = _detect_red_shapes_in_paragraph(p_elem)
    full_text = "".join(text_parts).strip()
    full_plain = "".join(plain_parts).strip()

    for sh in red_shapes:
        target = sh.get("inner_text") or full_plain
        if target:
            annotations.append({
                "tag": "red_circled",
                "text": target,
                "is_red": True,
                "source": sh["source"],
                "geom": sh.get("geom"),
            })
            if spans and not any("red_circled" in s["tags"] for s in spans):
                spans[0]["tags"].append("red_circled")

    if not full_plain and not annotations:
        return None

    kind = "heading" if heading_level > 0 else ("question" if _QUESTION_START_RE.match(full_plain) else "paragraph")
    block: dict[str, Any] = {
        "id": block_id,
        "kind": kind,
        "text": full_text,
        "plain_text": full_plain,
        "spans": spans,
        "annotations": annotations,
        "provenance": {"source": "docx", "style": style_name or None},
    }
    if heading_level > 0:
        block["level"] = heading_level
    return block


def parse_docx(path: str | Path) -> dict[str, Any]:
    """Parse a `.docx` file via `python-docx` + `lxml` XPath into semantic `lesson_ir`."""
    from docx import Document

    p = Path(path)
    doc = Document(str(p))
    ruby_dict: dict[str, str] = {}
    blocks: list[dict[str, Any]] = []
    idx = 0

    for child in doc.element.body:
        if child.tag == f"{_W}p":
            idx += 1
            blk = _parse_docx_paragraph_elem(child, f"b{idx:03d}", ruby_dict)
            if blk is not None:
                blocks.append(blk)
        elif child.tag == f"{_W}tbl":
            idx += 1
            rows: list[list[str]] = []
            plain_rows: list[list[str]] = []
            tbl_annots: list[dict[str, Any]] = []
            for r_i, tr in enumerate(_xpath(child, "./w:tr")):
                row_txt: list[str] = []
                row_plain: list[str] = []
                for c_i, tc in enumerate(_xpath(tr, "./w:tc")):
                    cell_txts: list[str] = []
                    cell_plains: list[str] = []
                    for p_sub in _xpath(tc, "./w:p"):
                        sub_blk = _parse_docx_paragraph_elem(p_sub, f"b{idx:03d}_r{r_i}_c{c_i}", ruby_dict)
                        if sub_blk:
                            cell_txts.append(sub_blk["text"])
                            cell_plains.append(sub_blk["plain_text"])
                            for an in sub_blk["annotations"]:
                                tbl_annots.append({**an, "cell": [r_i, c_i]})
                    row_txt.append("\n".join(cell_txts))
                    row_plain.append("\n".join(cell_plains))
                rows.append(row_txt)
                plain_rows.append(row_plain)
            blocks.append({
                "id": f"b{idx:03d}",
                "kind": "table",
                "text": "\n".join(" | ".join(r) for r in rows),
                "plain_text": "\n".join(" | ".join(r) for r in plain_rows),
                "rows": rows,
                "annotations": tbl_annots,
                "provenance": {"source": "docx"},
            })

    return _finalize_ir(p, "docx", blocks, ruby_dict)


# ---- PDF (.pdf) Semantic Parser (PyMuPDF / fitz) ---------------------------


def parse_pdf(path: str | Path, *, red_circle_pad_x: float = 12.0) -> dict[str, Any]:
    """Parse a `.pdf` file via PyMuPDF (`get_text('dict')` + `get_drawings()`) into `lesson_ir`."""
    import pymupdf

    p = Path(path)
    doc = pymupdf.open(str(p))
    ruby_dict: dict[str, str] = {}
    blocks: list[dict[str, Any]] = []
    idx = 0

    try:
        for page_num in range(len(doc)):
            page = doc[page_num]
            drawings = page.get_drawings()
            underline_rects: list[tuple[tuple[float, float, float, float], bool]] = []
            red_circle_rects: list[tuple[float, float, float, float]] = []

            for d in drawings:
                rect = d.get("rect")
                if rect is None:
                    continue
                r = (float(rect.x0), float(rect.y0), float(rect.x1), float(rect.y1))
                w = r[2] - r[0]
                h = r[3] - r[1]
                stroke_red = is_red_float_rgb(d.get("color"))
                fill_red = is_red_float_rgb(d.get("fill"))
                if h <= 6.0 and w >= 10.0:
                    underline_rects.append((r, stroke_red or fill_red))
                elif (stroke_red or fill_red) and w >= 10.0 and h >= 10.0:
                    # Expand red circle/oval bbox horizontally by +12px per Masterplan edge-case matrix
                    red_circle_rects.append((r[0] - red_circle_pad_x, r[1] - 4.0, r[2] + red_circle_pad_x, r[3] + 4.0))

            text_dict = page.get_text("dict")
            raw_lines: list[dict[str, Any]] = []
            for blk in text_dict.get("blocks") or []:
                if blk.get("type") != 0:
                    continue
                for ln in blk.get("lines") or []:
                    spans = [sp for sp in (ln.get("spans") or []) if str(sp.get("text", "")).strip()]
                    if not spans:
                        continue
                    avg_size = sum(float(sp.get("size", 12.0)) for sp in spans) / len(spans)
                    raw_lines.append({
                        "bbox": tuple(float(v) for v in ln["bbox"]),
                        "spans": spans,
                        "avg_size": avg_size,
                        "text": "".join(str(sp.get("text", "")) for sp in spans).strip(),
                    })

            # Detect small kana ruby lines immediately above kanji lines
            ruby_line_indices: set[int] = set()
            for i, cand in enumerate(raw_lines):
                if not _KANA_ONLY_RE.match(cand["text"]):
                    continue
                cb = cand["bbox"]
                for j, main_ln in enumerate(raw_lines):
                    if i == j or not _KANJI_RE.search(main_ln["text"]):
                        continue
                    mb = main_ln["bbox"]
                    gap = mb[1] - cb[3]
                    if cand["avg_size"] <= main_ln["avg_size"] * 0.68 and -3.0 <= gap <= main_ln["avg_size"] * 0.75:
                        if _horiz_overlap_ratio(cb, mb) >= 0.4:
                            ruby_line_indices.add(i)
                            # Match closest kanji span inside main_ln
                            for sp in main_ln["spans"]:
                                sb = tuple(float(v) for v in sp["bbox"])
                                if _KANJI_RE.search(sp["text"]) and _horiz_overlap_ratio(cb, sb) >= 0.35:
                                    k_runs = _KANJI_RE.findall(sp["text"])
                                    k_word = "".join(k_runs)
                                    if k_word:
                                        ruby_dict[k_word] = cand["text"]
                                    break
                            break

            for i, ln in enumerate(raw_lines):
                if i in ruby_line_indices:
                    continue
                idx += 1
                out_spans: list[dict[str, Any]] = []
                annots: list[dict[str, Any]] = []
                for sp in ln["spans"]:
                    txt = str(sp.get("text", "")).strip()
                    if not txt:
                        continue
                    sb = tuple(float(v) for v in sp["bbox"])
                    t_red = is_red_rgb_int(sp.get("color"))
                    tags: list[str] = []
                    u_red = False
                    has_u = False
                    for ur, is_ur_red in underline_rects:
                        if abs(ur[1] - sb[3]) <= 7.0 and _horiz_overlap_ratio(sb, ur) >= 0.35:
                            has_u = True
                            u_red = u_red or is_ur_red
                    if has_u:
                        tags.append("focus_underline")
                        annots.append({
                            "tag": "focus_underline",
                            "text": txt,
                            "is_red": bool(u_red or t_red),
                            "bbox": [round(v, 1) for v in sb],
                            "source": "pdf_drawing",
                        })

                    in_red_circle = any(_bbox_intersects(sb, rc) for rc in red_circle_rects)
                    has_circled_unicode = bool(_CIRCLED_CHARS_RE.search(txt))
                    if in_red_circle or has_circled_unicode or t_red:
                        tags.append("red_circled")
                        annots.append({
                            "tag": "red_circled",
                            "text": txt,
                            "is_red": bool(in_red_circle or t_red),
                            "bbox": [round(v, 1) for v in sb],
                            "source": "pdf_drawing_oval" if in_red_circle else ("unicode_circle" if has_circled_unicode else "pdf_red_text"),
                        })

                    out_spans.append({
                        "text": txt,
                        "plain_text": txt,
                        "tags": tags,
                        "is_red": bool(t_red or u_red or in_red_circle),
                        "font_size": round(float(sp.get("size", 12.0)), 1),
                        "bbox": [round(v, 1) for v in sb],
                    })

                full_plain = ln["text"]
                kind = "heading" if ln["avg_size"] >= 15.5 else ("question" if _QUESTION_START_RE.match(full_plain) else "paragraph")
                blocks.append({
                    "id": f"b{idx:03d}",
                    "kind": kind,
                    "text": full_plain,
                    "plain_text": full_plain,
                    "spans": out_spans,
                    "annotations": annots,
                    "provenance": {"source": "pdf", "page": page_num + 1, "bbox": [round(v, 1) for v in ln["bbox"]]},
                })
    finally:
        doc.close()

    return _finalize_ir(p, "pdf", blocks, ruby_dict)


# ---- Finalization & Auto-Chapter Splitter ----------------------------------


def _finalize_ir(source_path: Path, source_kind: str, blocks: list[dict[str, Any]], ruby_dict: dict[str, str]) -> dict[str, Any]:
    title = next((b["plain_text"] for b in blocks if b["kind"] == "heading"), source_path.stem)
    underline_count = sum(1 for b in blocks for a in b.get("annotations", []) if a.get("tag") == "focus_underline")
    red_circled_count = sum(1 for b in blocks for a in b.get("annotations", []) if a.get("tag") == "red_circled")
    question_indices = [i for i, b in enumerate(blocks) if b["kind"] == "question"]

    # Rank question blocks (and their following option lines) by annotation density for Shorts candidates
    short_candidates = _rank_short_candidates(blocks, question_indices, top_n=3)

    return {
        "schema_version": 1,
        "source_file": str(source_path),
        "source_kind": source_kind,
        "title": title,
        "blocks": blocks,
        "ruby_dictionary": ruby_dict,
        "summary": {
            "total_blocks": len(blocks),
            "underline_count": underline_count,
            "red_circled_count": red_circled_count,
            "ruby_count": len(ruby_dict),
            "question_count": len(question_indices),
        },
        "short_candidates": short_candidates,
    }


def _group_questions(blocks: list[dict[str, Any]], q_indices: list[int]) -> list[list[dict[str, Any]]]:
    if not q_indices:
        return []
    groups: list[list[dict[str, Any]]] = []
    for k, start in enumerate(q_indices):
        end = q_indices[k + 1] if k + 1 < len(q_indices) else len(blocks)
        groups.append(blocks[start:end])
    return groups


def _rank_short_candidates(blocks: list[dict[str, Any]], q_indices: list[int], top_n: int = 3) -> list[dict[str, Any]]:
    groups = _group_questions(blocks, q_indices)
    scored: list[tuple[int, int, dict[str, Any]]] = []
    for qi, grp in enumerate(groups, start=1):
        ann_count = sum(len(b.get("annotations", [])) for b in grp)
        scored.append((ann_count, -qi, {
            "question_number": qi,
            "block_id": grp[0]["id"],
            "preview": grp[0]["plain_text"][:60],
            "annotation_score": ann_count,
        }))
    scored.sort(reverse=True)
    return [item for score, _, item in scored[:top_n] if score > 0]


def split_exam_chapters(ir: dict[str, Any], *, per_part: int = 5, top_shorts: int = 3) -> list[dict[str, Any]]:
    """Auto-Chapter Splitter: if an exam source has > `per_part` questions, split into
    `part01..partNN` IR packages (default 5 questions/video) and flag top `top_shorts` questions."""
    blocks = ir.get("blocks") or []
    q_indices = [i for i, b in enumerate(blocks) if b.get("kind") == "question"]
    if len(q_indices) <= per_part:
        return [ir]

    preamble = blocks[: q_indices[0]]
    groups = _group_questions(blocks, q_indices)
    total_parts = math.ceil(len(groups) / per_part)
    parts: list[dict[str, Any]] = []

    for part_idx in range(total_parts):
        chunk_groups = groups[part_idx * per_part : (part_idx + 1) * per_part]
        part_blocks = list(preamble) + [b for g in chunk_groups for b in g]
        sub_q = [i for i, b in enumerate(part_blocks) if b.get("kind") == "question"]
        parts.append({
            "schema_version": 1,
            "source_file": ir["source_file"],
            "source_kind": ir["source_kind"],
            "title": f"{ir['title']} (Part {part_idx + 1}/{total_parts})",
            "part_index": part_idx + 1,
            "part_total": total_parts,
            "blocks": part_blocks,
            "ruby_dictionary": ir.get("ruby_dictionary", {}),
            "summary": {
                "total_blocks": len(part_blocks),
                "underline_count": sum(1 for b in part_blocks for a in b.get("annotations", []) if a.get("tag") == "focus_underline"),
                "red_circled_count": sum(1 for b in part_blocks for a in b.get("annotations", []) if a.get("tag") == "red_circled"),
                "ruby_count": len(ir.get("ruby_dictionary", {})),
                "question_count": len(chunk_groups),
            },
            "short_candidates": _rank_short_candidates(part_blocks, sub_q, top_n=min(top_shorts, len(chunk_groups))),
        })
    return parts


def ingest_file(path: str | Path, *, red_circle_pad_x: float = 12.0) -> dict[str, Any]:
    p = Path(path)
    if not p.exists():
        raise FileNotFoundError(f"Source file not found: {p}")
    ext = p.suffix.lower()
    if ext == ".docx":
        return parse_docx(p)
    if ext == ".pdf":
        return parse_pdf(p, red_circle_pad_x=red_circle_pad_x)
    raise ValueError(f"Unsupported source extension {ext!r}; expected '.docx' or '.pdf'")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("source", help="Path to .docx or .pdf lesson/exam file")
    parser.add_argument("-o", "--out", help="Output path for lesson_ir.json")
    parser.add_argument("--out-dir", help="Directory for auto-split parts (lesson_ir_part01.json...)")
    parser.add_argument("--split", type=int, default=5, help="Questions per chapter when auto-splitting (0 to disable, default 5)")
    args = parser.parse_args(argv)

    ir = ingest_file(args.source)
    out_path = Path(args.out) if args.out else Path(args.source).with_name("lesson_ir.json")
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(ir, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(f"[ingest] {out_path}: {ir['summary']}")

    if args.split > 0 and ir["summary"]["question_count"] > args.split:
        parts = split_exam_chapters(ir, per_part=args.split)
        dest_dir = Path(args.out_dir) if args.out_dir else out_path.parent
        dest_dir.mkdir(parents=True, exist_ok=True)
        for p_ir in parts:
            p_file = dest_dir / f"lesson_ir_part{p_ir['part_index']:02d}.json"
            p_file.write_text(json.dumps(p_ir, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            print(f"[ingest] split -> {p_file} ({p_ir['summary']['question_count']} questions)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
