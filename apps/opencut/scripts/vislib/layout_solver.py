"""Dual-Aspect (`16:9` & `9:16`) LayoutSolver with Furigana-aware line metrics.

Handles:
  - Furigana detection (`has_furigana`) and line-height inflation (`1.62x` vs `1.35x`).
  - Stepped font scaling (`1.0 -> 0.88 -> 0.78`) before triggering Auto-Split.
  - Safe-zone transforms for `9:16` Shorts (`compare`, `kaiwa`, `chalkboard`,
    `drills`, `email`, `grammar`, plus `cards`/`dialogue`/`practice`).
"""
from __future__ import annotations

import copy
import math
import re
from typing import Any

RUBY_RE = re.compile(r"([一-鿿々]+)\{([^}]+)\}")
TAG_RE = re.compile(r"\{[^}]*\}|\[\[|\]\]")

LINE_HEIGHT_PLAIN = 1.35
LINE_HEIGHT_FURIGANA = 1.62
FONT_SCALE_STEPS = (1.0, 0.88, 0.78)

# Matches `apps/intro/src/lesson/theme.tsx` (`SAFE`) and `apps/intro/src/lesson/shorts.ts` (`SHORTS`).
SAFE_16X9 = {"left": 60, "top": 36, "width": 1320, "height": 740}
VN_BOARD_16X9 = {"left": 60, "top": 40, "width": 1310, "height": 750}
SHORTS_SAFE_9X16 = {"left": 60, "top": 230, "width": 820, "height": 1050}
# Inside a 9:16 VN scene, the bottom dialogue box + mini-avatar take ~410 px inside the 1050 px safe column.
VN_BOARD_9X16 = {"left": 60, "top": 230, "width": 820, "height": 620}


def has_furigana(text: str | None) -> bool:
    """Return True if `text` contains textts furigana syntax (`漢字{かな}`)."""
    return bool(text and RUBY_RE.search(str(text)))


def any_furigana(obj: Any) -> bool:
    """Recursively check whether any string value in a scene/board dict contains furigana."""
    if isinstance(obj, str):
        return has_furigana(obj)
    if isinstance(obj, dict):
        return any(any_furigana(v) for k, v in obj.items() if k not in ("background", "sprite", "image", "src"))
    if isinstance(obj, (list, tuple)):
        return any(any_furigana(v) for v in obj)
    return False


def strip_markup(text: str | None) -> str:
    return TAG_RE.sub("", str(text or "")).strip()


def visual_char_units(text: str | None) -> float:
    """Estimate horizontal width in em units (CJK/full-width = 1.0, ASCII/half-width = 0.56)."""
    plain = strip_markup(text)
    units = 0.0
    for ch in plain:
        code = ord(ch)
        if code <= 0x007F:
            units += 0.56
        elif 0xFF61 <= code <= 0xFF9F:
            units += 0.62
        else:
            units += 1.0
    return units


def estimate_text_height(
    text: str | None,
    font_px: float,
    max_width_px: float,
    *,
    force_furigana: bool | None = None,
) -> tuple[float, int, bool]:
    """Return `(height_px, wrapped_lines, has_furi)` for a text block."""
    furi = has_furigana(text) if force_furigana is None else bool(force_furigana)
    units = visual_char_units(text)
    if units <= 0:
        return 0.0, 0, furi
    chars_per_line = max(1.0, max_width_px / max(1.0, font_px))
    lines = max(1, math.ceil(units / chars_per_line))
    lh = LINE_HEIGHT_FURIGANA if furi else LINE_HEIGHT_PLAIN
    return lines * font_px * lh, lines, furi


def _allocate_cue_slices(cue: int, until_cue: int, n_parts: int) -> list[tuple[int, int]]:
    """Split `[cue..until_cue]` into `n_parts` contiguous slices."""
    if n_parts <= 1:
        return [(cue, until_cue)]
    total = max(1, until_cue - cue + 1)
    out: list[tuple[int, int]] = []
    for i in range(n_parts):
        a = cue + (i * total) // n_parts
        b = cue + ((i + 1) * total) // n_parts - 1
        a = min(until_cue, max(cue, a))
        b = min(until_cue, max(a, b))
        out.append((a, b))
    return out


def _slice_anchor(anchor: dict[str, Any] | None, part_idx: int, total_parts: int, c_start: int, c_end: int) -> dict[str, Any] | None:
    if not isinstance(anchor, dict):
        return None
    out = copy.deepcopy(anchor)
    out["cue"] = c_start
    out["until_cue"] = c_end
    start_s = float(anchor.get("start_s", 0.0))
    end_s = float(anchor.get("end_s", start_s))
    dur = max(0.0, end_s - start_s)
    if total_parts > 1 and dur > 0:
        seg_start = start_s + (dur * part_idx) / total_parts
        seg_end = start_s + (dur * (part_idx + 1)) / total_parts
        out["start_s"] = round(seg_start, 3)
        out["end_s"] = round(seg_end, 3)
        out["duration_s"] = round(seg_end - seg_start, 3)
    return out


def _pick_scale(estimator, safe_height: float) -> tuple[float, float, bool]:
    """Try `FONT_SCALE_STEPS`; return `(scale, estimated_height, fits)`."""
    last_h = 0.0
    for scale in FONT_SCALE_STEPS:
        h = estimator(scale)
        last_h = h
        if h <= safe_height:
            return scale, round(h, 1), True
    return FONT_SCALE_STEPS[-1], round(last_h, 1), False


def _layout_meta(
    *,
    aspect: str,
    strategy: str,
    font_scale: float,
    furi: bool,
    est_h: float,
    safe_h: float,
    split_index: int = 0,
    split_total: int = 1,
    extra: dict[str, Any] | None = None,
) -> dict[str, Any]:
    meta: dict[str, Any] = {
        "aspect": aspect,
        "strategy": strategy,
        "font_scale": font_scale,
        "has_furigana": furi,
        "line_height_factor": LINE_HEIGHT_FURIGANA if furi else LINE_HEIGHT_PLAIN,
        "estimated_height_px": round(est_h, 1),
        "safe_height_px": round(safe_h, 1),
        "split_index": split_index,
        "split_total": split_total,
    }
    if extra:
        meta.update(extra)
    return meta


def _solve_compare(scene: dict[str, Any], aspect: str) -> list[dict[str, Any]]:
    furi = any_furigana(scene)
    left = scene.get("left") or {"title": "", "items": []}
    right = scene.get("right") or {"title": "", "items": []}
    l_items = list(left.get("items") or [])
    r_items = list(right.get("items") or [])

    if aspect == "16:9":
        col_w = (SAFE_16X9["width"] - 148) / 2.0 - 72
        def est_16x9(scale: float) -> float:
            title_h = 82 if scene.get("title") else 0
            def col_h(side_title: str, items: list[str]) -> float:
                h = 44 + estimate_text_height(side_title, 62 * scale, col_w)[0]
                for it in items:
                    h += 18 + estimate_text_height(it, 54 * scale, col_w - 64)[0]
                return h + 52
            return title_h + max(col_h(left.get("title", ""), l_items), col_h(right.get("title", ""), r_items))

        scale, est_h, _ = _pick_scale(est_16x9, SAFE_16X9["height"])
        sc = copy.deepcopy(scene)
        sc["layout"] = _layout_meta(
            aspect="16:9",
            strategy="side_by_side",
            font_scale=scale,
            furi=furi,
            est_h=est_h,
            safe_h=SAFE_16X9["height"],
        )
        return [sc]

    # 9:16 Shorts: Vertical Stack or Auto-Split into spotlight pairs
    col_w = SHORTS_SAFE_9X16["width"] - 56
    safe_h = SHORTS_SAFE_9X16["height"]

    def est_9x16_chunk(li: list[str], ri: list[str], scale: float) -> float:
        title_h = (estimate_text_height(scene.get("title", ""), 48 * scale, col_w)[0] + 24) if scene.get("title") else 0
        def card_h(side_title: str, items: list[str]) -> float:
            h = 30 + estimate_text_height(side_title, 44 * scale, col_w - 32)[0]
            for it in items:
                h += 14 + estimate_text_height(it, 38 * scale, col_w - 72)[0]
            return h + 36
        vs_h = 68
        return title_h + card_h(left.get("title", ""), li) + vs_h + card_h(right.get("title", ""), ri) + 28

    scale, est_h, fits = _pick_scale(lambda s: est_9x16_chunk(l_items, r_items, s), safe_h)
    max_side = max(len(l_items), len(r_items))
    if fits and (len(l_items) + len(r_items)) <= 4:
        sc = copy.deepcopy(scene)
        sc["layout"] = _layout_meta(
            aspect="9:16",
            strategy="vertical_stack",
            font_scale=scale,
            furi=furi,
            est_h=est_h,
            safe_h=safe_h,
        )
        return [sc]

    # Auto-Split: pair items into chunks of at most 2 per side (or 1 per side if still tall)
    chunk_size = 2 if max_side > 2 else 1
    if chunk_size == 2:
        _, _, pair_fits = _pick_scale(lambda s: est_9x16_chunk(l_items[:2], r_items[:2], s), safe_h)
        if not pair_fits:
            chunk_size = 1
    n_parts = max(1, math.ceil(max_side / chunk_size))
    cue = int(scene.get("cue", 0))
    until_cue = int(scene.get("until_cue", cue))
    slices = _allocate_cue_slices(cue, until_cue, n_parts)
    out: list[dict[str, Any]] = []
    for idx in range(n_parts):
        li = l_items[idx * chunk_size : (idx + 1) * chunk_size] or l_items[-1:]
        ri = r_items[idx * chunk_size : (idx + 1) * chunk_size] or r_items[-1:]
        sc = copy.deepcopy(scene)
        sc["cue"], sc["until_cue"] = slices[idx]
        if "anchor" in sc:
            sc["anchor"] = _slice_anchor(sc.get("anchor"), idx, n_parts, slices[idx][0], slices[idx][1])
        sc["left"] = {**left, "items": li}
        sc["right"] = {**right, "items": ri}
        p_scale, p_h, _ = _pick_scale(lambda s: est_9x16_chunk(li, ri, s), safe_h)
        sc["layout"] = _layout_meta(
            aspect="9:16",
            strategy="auto_split",
            font_scale=p_scale,
            furi=any_furigana(sc),
            est_h=p_h,
            safe_h=safe_h,
            split_index=idx,
            split_total=n_parts,
            extra={"render_mode": "vertical_stack"},
        )
        out.append(sc)
    return out


def _solve_grammar(scene: dict[str, Any], aspect: str) -> list[dict[str, Any]]:
    furi = any_furigana(scene)
    parts = scene.get("parts") or []
    result = scene.get("result")
    note = scene.get("note")
    safe = SAFE_16X9 if aspect == "16:9" else SHORTS_SAFE_9X16
    box_w = safe["width"] - 40

    def est(scale: float) -> float:
        base_pill_font = 74 if aspect == "16:9" else 48
        title_h = (estimate_text_height(scene.get("title", ""), (52 if aspect == "16:9" else 48) * scale, box_w)[0] + 24) if scene.get("title") else 0
        # Estimate wrapping of formula pills
        row_w = 0.0
        rows = 1
        pill_h = 0.0
        for p in parts:
            txt = p.get("text", "") if isinstance(p, dict) else str(p)
            w = visual_char_units(txt) * base_pill_font * scale + 76
            ph = estimate_text_height(txt, base_pill_font * scale, box_w - 60)[0] + 44
            if isinstance(p, dict) and p.get("label"):
                ph += estimate_text_height(p["label"], 26 * scale, max(180, w))[0] + 10
            pill_h = max(pill_h, ph)
            if row_w > 0 and row_w + w + 48 > box_w:
                rows += 1
                row_w = w
            else:
                row_w += w + 48
        total = title_h + rows * (pill_h + 18)
        if isinstance(result, dict) and result.get("text"):
            total += estimate_text_height(result["text"], (76 if aspect == "16:9" else 52) * scale, box_w - 80)[0] + 64
        if note:
            total += estimate_text_height(note, (38 if aspect == "16:9" else 32) * scale, box_w - 40)[0] + 34
        return total

    scale, est_h, _ = _pick_scale(est, safe["height"])
    sc = copy.deepcopy(scene)
    sc["layout"] = _layout_meta(
        aspect=aspect,
        strategy="pinned_top" if aspect == "9:16" else "horizontal_formula",
        font_scale=scale,
        furi=furi,
        est_h=est_h,
        safe_h=safe["height"],
    )
    return [sc]


def _email_body_text(item: Any) -> str:
    return item.get("text", "") if isinstance(item, dict) else str(item or "")


def _solve_email(scene: dict[str, Any], aspect: str) -> list[dict[str, Any]]:
    furi = any_furigana(scene)
    body = list(scene.get("body") or [])
    sig = list(scene.get("signature") or [])
    callout = scene.get("callout")
    header_count = sum(1 for k in ("to", "cc", "bcc", "subject", "attachment") if scene.get(k))

    if aspect == "16:9":
        def est_16(b_chunk: list[Any], include_sig: bool, scale: float) -> float:
            h_rows = math.ceil(header_count / 2) if header_count > 2 else header_count
            h = 64 + h_rows * 48
            body_w = 780 if callout else 1140
            for b in b_chunk:
                h += 12 + estimate_text_height(_email_body_text(b), 36 * scale, body_w)[0]
            if include_sig and sig:
                h += 24 + sum(estimate_text_height(s, 28 * scale, body_w)[0] + 4 for s in sig)
            return h + 56

        scale, est_h, fits = _pick_scale(lambda s: est_16(body, True, s), SAFE_16X9["height"])
        if len(body) <= 5:
            first_tag = body[0].get("tag") if body and isinstance(body[0], dict) else None
            focus_sec = scene.get("focus") or first_tag or "body"
            sc = copy.deepcopy(scene)
            sc["focus"] = focus_sec
            sc["layout"] = _layout_meta(
                aspect="16:9",
                strategy="focus_zoom",
                font_scale=scale,
                furi=furi,
                est_h=est_h,
                safe_h=SAFE_16X9["height"],
                extra={"focus_section": focus_sec},
            )
            return [sc]

        # Long email on 16:9 (> 5 body lines): auto-split into 2 scenes so body text stays >= 34 px
        chunk_size = math.ceil(len(body) / 2)
        chunks = [body[i : i + chunk_size] for i in range(0, len(body), chunk_size)]
        cue = int(scene.get("cue", 0))
        until_cue = int(scene.get("until_cue", cue))
        slices = _allocate_cue_slices(cue, until_cue, len(chunks))
        # Prefer splitting at the first body row's atLine boundary when available
        if len(chunks) == 2 and chunks[1] and isinstance(chunks[1][0], dict) and isinstance(chunks[1][0].get("atLine"), int):
            split_at = int(chunks[1][0]["atLine"])
            split_cue = split_at if split_at >= cue else (cue + split_at)
            if cue < split_cue <= until_cue:
                slices = [(cue, split_cue - 1), (split_cue, until_cue)]
        out_16: list[dict[str, Any]] = []
        for idx, ch in enumerate(chunks):
            sc = copy.deepcopy(scene)
            sc["cue"], sc["until_cue"] = slices[idx]
            if "anchor" in sc:
                sc["anchor"] = _slice_anchor(sc.get("anchor"), idx, len(chunks), slices[idx][0], slices[idx][1])
            sc["body"] = ch
            is_last = idx == len(chunks) - 1
            if not is_last:
                sc.pop("signature", None)
                sc.pop("callout", None)
            first_tag = ch[0].get("tag") if ch and isinstance(ch[0], dict) else None
            focus_section = scene.get("focus") if idx == 0 and scene.get("focus") else (first_tag or "body")
            sc["focus"] = focus_section
            p_scale, p_h, _ = _pick_scale(lambda s: est_16(ch, is_last, s), SAFE_16X9["height"])
            sc["layout"] = _layout_meta(
                aspect="16:9",
                strategy="focus_zoom",
                font_scale=p_scale,
                furi=any_furigana(sc),
                est_h=p_h,
                safe_h=SAFE_16X9["height"],
                split_index=idx,
                split_total=len(chunks),
                extra={"focus_section": focus_section},
            )
            out_16.append(sc)
        return out_16

    # 9:16 Shorts: Focus-Zoom (stack callout vertically or Auto-Split into focused beats)
    safe_h = SHORTS_SAFE_9X16["height"]
    box_w = SHORTS_SAFE_9X16["width"] - 48

    def est_9x16(b_chunk: list[Any], include_headers: bool, include_sig: bool, include_callout: bool, scale: float) -> float:
        h = 56
        if scene.get("title"):
            h += estimate_text_height(scene["title"], 42 * scale, box_w)[0] + 18
        if include_headers:
            h += header_count * (36 * scale + 14)
        for b in b_chunk:
            h += 10 + estimate_text_height(_email_body_text(b), 28 * scale, box_w - 76)[0]
        if include_sig and sig:
            h += 24 + sum(estimate_text_height(s, 22 * scale, box_w - 32)[0] + 4 for s in sig)
        if include_callout and isinstance(callout, dict):
            h += 40
            for k in ("badge", "bad", "good", "note"):
                if callout.get(k):
                    h += 26 + estimate_text_height(str(callout[k]), 26 * scale, box_w - 48)[0]
        return h + 44

    scale, est_h, fits = _pick_scale(lambda s: est_9x16(body, True, True, bool(callout), s), safe_h)
    if fits and len(body) <= 5:
        sc = copy.deepcopy(scene)
        sc["layout"] = _layout_meta(
            aspect="9:16",
            strategy="focus_zoom",
            font_scale=scale,
            furi=furi,
            est_h=est_h,
            safe_h=safe_h,
            extra={"callout_position": "bottom", "focus_section": scene.get("focus") or "body"},
        )
        return [sc]

    # Focus-Zoom Auto-Split: chunk body into <= 4 lines per beat; move callout/signature to last beat
    chunk_size = 3 if furi else 4
    chunks = [body[i : i + chunk_size] for i in range(0, max(1, len(body)), chunk_size)]
    cue = int(scene.get("cue", 0))
    until_cue = int(scene.get("until_cue", cue))
    slices = _allocate_cue_slices(cue, until_cue, len(chunks))
    out: list[dict[str, Any]] = []
    for idx, ch in enumerate(chunks):
        sc = copy.deepcopy(scene)
        sc["cue"], sc["until_cue"] = slices[idx]
        if "anchor" in sc:
            sc["anchor"] = _slice_anchor(sc.get("anchor"), idx, len(chunks), slices[idx][0], slices[idx][1])
        sc["body"] = ch
        is_first = idx == 0
        is_last = idx == len(chunks) - 1
        if not is_last:
            sc.pop("signature", None)
            sc.pop("callout", None)
        if not is_first:
            # Keep only subject for context on continuation slides
            for hk in ("cc", "bcc", "attachment"):
                sc.pop(hk, None)
        first_tag = ch[0].get("tag") if ch and isinstance(ch[0], dict) else None
        focus_section = scene.get("focus") if is_first and scene.get("focus") else (first_tag or ("callout" if is_last and callout else "body"))
        sc["focus"] = focus_section
        p_scale, p_h, _ = _pick_scale(
            lambda s: est_9x16(ch, is_first, is_last and bool(sig), is_last and bool(callout), s),
            safe_h,
        )
        sc["layout"] = _layout_meta(
            aspect="9:16",
            strategy="focus_zoom",
            font_scale=p_scale,
            furi=any_furigana(sc),
            est_h=p_h,
            safe_h=safe_h,
            split_index=idx,
            split_total=len(chunks),
            extra={"callout_position": "bottom", "focus_section": focus_section},
        )
        out.append(sc)
    return out


def _remap_vn_lines(scene: dict[str, Any], cue_start: int, cue_end: int) -> dict[str, Any]:
    """Slice `scene["lines"]` to match `[cue_start..cue_end]` when auto-splitting a VN scene."""
    sc = copy.deepcopy(scene)
    orig_cue = int(scene.get("cue", 0))
    lines = list(scene.get("lines") or [])
    if lines:
        lo = max(0, min(len(lines) - 1, cue_start - orig_cue))
        hi = max(lo, min(len(lines) - 1, cue_end - orig_cue))
        sc["lines"] = lines[lo : hi + 1]
    sc["cue"] = cue_start
    sc["until_cue"] = cue_end
    return sc


def _scale_chalk_inks_for_short(scene: dict[str, Any]) -> None:
    """Keep `chalk` (`ink`) positions safely inside `SHORT_BOARD_RECT` on 9:16."""
    raw = scene.get("ink")
    if raw is None:
        return
    inks = raw if isinstance(raw, list) else [raw]
    y_cursor = 0.22
    for ik in inks:
        if not isinstance(ik, dict):
            continue
        if ik.get("type") == "write":
            ik["x"] = min(float(ik.get("x", 0.14)), 0.14)
            ik["y"] = round(min(y_cursor, 0.56), 3)
            ik["size"] = round(min(float(ik.get("size", 0.048)), 0.046), 3)
            y_cursor += 0.11
        elif ik.get("type") == "kanji":
            ik["x"] = min(float(ik.get("x", 0.12)), 0.18)
            ik["y"] = min(float(ik.get("y", 0.18)), 0.24)
            ik["size"] = round(min(float(ik.get("size", 0.12)), 0.12), 3)


def _solve_vn(scene: dict[str, Any], aspect: str) -> list[dict[str, Any]]:
    board = scene.get("board") if isinstance(scene.get("board"), dict) else None
    furi = any_furigana(scene)
    safe = VN_BOARD_16X9 if aspect == "16:9" else VN_BOARD_9X16
    box_w = safe["width"] - 56

    if not board:
        sc = copy.deepcopy(scene)
        if aspect == "9:16":
            _scale_chalk_inks_for_short(sc)
        sc["layout"] = _layout_meta(
            aspect=aspect,
            strategy="vertical_stack" if aspect == "9:16" else "vn_standard",
            font_scale=1.0,
            furi=furi,
            est_h=320.0,
            safe_h=safe["height"],
        )
        return [sc]

    # 1. Chalkboard
    if board.get("style") == "chalkboard":
        def est_chalk(scale: float) -> float:
            h = 44
            if board.get("title"):
                h += estimate_text_height(board["title"], (42 if aspect == "16:9" else 38) * scale, box_w)[0] + 18
            if board.get("formula"):
                h += estimate_text_height(board["formula"], (54 if aspect == "16:9" else 44) * scale, box_w - 40)[0] + 44
            if board.get("meaning"):
                h += estimate_text_height(board["meaning"], (34 if aspect == "16:9" else 30) * scale, box_w - 20)[0] + 20
            if board.get("note"):
                h += estimate_text_height(board["note"], (32 if aspect == "16:9" else 28) * scale, box_w - 20)[0] + 20
            return h + 32

        scale, est_h, _ = _pick_scale(est_chalk, safe["height"])
        sc = copy.deepcopy(scene)
        if aspect == "9:16":
            _scale_chalk_inks_for_short(sc)
        sc["layout"] = _layout_meta(
            aspect=aspect,
            strategy="pinned_top" if aspect == "9:16" else "chalkboard",
            font_scale=scale,
            furi=furi,
            est_h=est_h,
            safe_h=safe["height"],
        )
        return [sc]

    # 2. Drills
    if isinstance(board.get("drills"), list) and board["drills"]:
        drills = list(board["drills"])
        if aspect == "16:9":
            rows_n = math.ceil(len(drills) / 2)
            col_w = (box_w - 16) / 2.0 - 44
            def est_d16(scale: float) -> float:
                h = 90 if board.get("title") else 24
                for i in range(0, len(drills), 2):
                    pair = drills[i : i + 2]
                    rh = max(
                        estimate_text_height(
                            f"{d.get('word', d.get('prompt', ''))} {d.get('tail', d.get('answer', ''))}",
                            34 * scale,
                            col_w,
                        )[0] + 36
                        for d in pair
                    )
                    h += rh + 16
                return h + 36

            scale, est_h, _ = _pick_scale(est_d16, safe["height"])
            sc = copy.deepcopy(scene)
            sc["layout"] = _layout_meta(
                aspect="16:9",
                strategy="grid_2col",
                font_scale=scale,
                furi=furi,
                est_h=est_h,
                safe_h=safe["height"],
                extra={"columns": 2},
            )
            return [sc]

        # 9:16: 1-column Vertical Stack + Auto-Split if overflowing
        def est_d9(chunk: list[dict[str, Any]], scale: float) -> float:
            h = 74 if board.get("title") else 24
            for d in chunk:
                txt = f"{d.get('word', d.get('prompt', ''))} {d.get('tail', d.get('answer', ''))}"
                h += estimate_text_height(txt, 32 * scale, box_w - 84)[0] + 36
            return h + 36

        scale, est_h, fits = _pick_scale(lambda s: est_d9(drills, s), safe["height"])
        max_per_page = 3 if furi and any(len(strip_markup(f"{d.get('word', d.get('prompt', ''))}{d.get('tail', d.get('answer', ''))}")) > 16 for d in drills) else 4
        if fits and len(drills) <= max_per_page:
            sc = copy.deepcopy(scene)
            sc["layout"] = _layout_meta(
                aspect="9:16",
                strategy="vertical_stack",
                font_scale=scale,
                furi=furi,
                est_h=est_h,
                safe_h=safe["height"],
                extra={"columns": 1},
            )
            return [sc]

        chunks = [drills[i : i + max_per_page] for i in range(0, len(drills), max_per_page)]
        cue = int(scene.get("cue", 0))
        until_cue = int(scene.get("until_cue", cue))
        slices = _allocate_cue_slices(cue, until_cue, len(chunks))
        out: list[dict[str, Any]] = []
        for idx, ch in enumerate(chunks):
            sc = _remap_vn_lines(scene, slices[idx][0], slices[idx][1])
            n_lines = max(1, len(sc.get("lines") or []))
            fixed_ch = []
            for di, item in enumerate(ch):
                cp = copy.deepcopy(item)
                if "atLine" in cp:
                    cp["atLine"] = min(n_lines - 1, max(0, int(cp["atLine"]) - (slices[idx][0] - cue)))
                if "answerLine" in cp:
                    cp["answerLine"] = min(n_lines - 1, max(0, int(cp["answerLine"]) - (slices[idx][0] - cue)))
                fixed_ch.append(cp)
            sc["board"]["drills"] = fixed_ch
            if "anchor" in sc:
                sc["anchor"] = _slice_anchor(sc.get("anchor"), idx, len(chunks), slices[idx][0], slices[idx][1])
            p_scale, p_h, _ = _pick_scale(lambda s: est_d9(fixed_ch, s), safe["height"])
            sc["layout"] = _layout_meta(
                aspect="9:16",
                strategy="auto_split",
                font_scale=p_scale,
                furi=any_furigana(sc),
                est_h=p_h,
                safe_h=safe["height"],
                split_index=idx,
                split_total=len(chunks),
                extra={"columns": 1, "render_mode": "vertical_stack"},
            )
            out.append(sc)
        return out

    # 3. Kaiwa
    if isinstance(board.get("kaiwa"), list) and board["kaiwa"]:
        turns = list(board["kaiwa"])
        def est_kaiwa(scale: float) -> float:
            h = 74 if board.get("title") else 24
            # Sliding window shows at most 2 turns simultaneously
            sample = turns[:2]
            av_w = 126 if aspect == "16:9" else 88
            for k in sample:
                h += max(av_w, estimate_text_height(k.get("text", ""), (36 if aspect == "16:9" else 30) * scale, box_w - av_w - 44)[0] + 30) + 16
            return h + 32

        scale, est_h, _ = _pick_scale(est_kaiwa, safe["height"])
        sc = copy.deepcopy(scene)
        sc["layout"] = _layout_meta(
            aspect=aspect,
            strategy="vertical_stack" if aspect == "9:16" else "kaiwa_window",
            font_scale=scale,
            furi=furi,
            est_h=est_h,
            safe_h=safe["height"],
            extra={"max_visible": 2},
        )
        return [sc]

    # 4. Embedded email inside VN board
    if isinstance(board.get("email"), dict):
        sub_email = _solve_email({"template": "email", "cue": scene.get("cue", 0), "until_cue": scene.get("until_cue", scene.get("cue", 0)), **board["email"]}, aspect)
        sc = copy.deepcopy(scene)
        sc["layout"] = sub_email[0]["layout"]
        return [sc]

    # 5. Cards board
    if board.get("style") == "cards" and isinstance(board.get("rows"), list):
        rows = list(board["rows"])
        def est_cards(chunk: list[dict[str, Any]], scale: float) -> float:
            h = 84 if board.get("title") else 24
            for r in chunk:
                jp_h = estimate_text_height(r.get("jp", ""), (46 if aspect == "16:9" else 32) * scale, box_w - 110)[0]
                vi_h = estimate_text_height(r.get("vi", ""), (32 if aspect == "16:9" else 24) * scale, box_w - 110)[0] if (aspect == "9:16" and r.get("vi")) else 0.0
                h += max(66, jp_h + vi_h + 26) + 12
            return h + 32

        scale, est_h, fits = _pick_scale(lambda s: est_cards(rows, s), safe["height"])
        if aspect == "16:9" or (fits and len(rows) <= 4):
            sc = copy.deepcopy(scene)
            sc["layout"] = _layout_meta(
                aspect=aspect,
                strategy="vertical_stack" if aspect == "9:16" else "cards",
                font_scale=scale,
                furi=furi,
                est_h=est_h,
                safe_h=safe["height"],
            )
            return [sc]

        page_size = 3 if furi else 4
        chunks = [rows[i : i + page_size] for i in range(0, len(rows), page_size)]
        cue = int(scene.get("cue", 0))
        until_cue = int(scene.get("until_cue", cue))
        slices = _allocate_cue_slices(cue, until_cue, len(chunks))
        out = []
        for idx, ch in enumerate(chunks):
            sc = _remap_vn_lines(scene, slices[idx][0], slices[idx][1])
            n_lines = max(1, len(sc.get("lines") or []))
            fixed = []
            for r in ch:
                cp = copy.deepcopy(r)
                if "atLine" in cp:
                    cp["atLine"] = min(n_lines - 1, max(0, int(cp["atLine"]) - (slices[idx][0] - cue)))
                fixed.append(cp)
            sc["board"]["rows"] = fixed
            if "anchor" in sc:
                sc["anchor"] = _slice_anchor(sc.get("anchor"), idx, len(chunks), slices[idx][0], slices[idx][1])
            p_scale, p_h, _ = _pick_scale(lambda s: est_cards(fixed, s), safe["height"])
            sc["layout"] = _layout_meta(
                aspect="9:16",
                strategy="auto_split",
                font_scale=p_scale,
                furi=any_furigana(sc),
                est_h=p_h,
                safe_h=safe["height"],
                split_index=idx,
                split_total=len(chunks),
                extra={"render_mode": "vertical_stack"},
            )
            out.append(sc)
        return out

    # Default VN board fallback
    sc = copy.deepcopy(scene)
    if aspect == "9:16":
        _scale_chalk_inks_for_short(sc)
    sc["layout"] = _layout_meta(
        aspect=aspect,
        strategy="vertical_stack" if aspect == "9:16" else "vn_board",
        font_scale=0.88 if (aspect == "9:16" and furi) else 1.0,
        furi=furi,
        est_h=480.0,
        safe_h=safe["height"],
    )
    return [sc]


def _solve_generic(scene: dict[str, Any], aspect: str) -> list[dict[str, Any]]:
    furi = any_furigana(scene)
    safe = SAFE_16X9 if aspect == "16:9" else SHORTS_SAFE_9X16
    template = scene.get("template")
    sc = copy.deepcopy(scene)
    scale = 0.88 if (aspect == "9:16" and furi) else 1.0
    strategy = "vertical_stack" if aspect == "9:16" else "standard"
    if template == "practice" and aspect == "9:16":
        strategy = "vertical_stack"
    meta = _layout_meta(
        aspect=aspect,
        strategy=strategy,
        font_scale=scale,
        furi=furi,
        est_h=safe["height"] * 0.72,
        safe_h=safe["height"],
    )
    # `dialogue` already uses `layout` for `"bubbles" | "timeline"`, so store solver metadata under `layout_meta`.
    if template == "dialogue":
        sc["layout_meta"] = meta
    else:
        sc["layout"] = meta
    return [sc]


class LayoutSolver:
    """Dual-Aspect LayoutSolver for `16:9` and `9:16` scenes."""

    def __init__(self, aspect: str = "16:9"):
        if aspect not in ("16:9", "9:16"):
            raise ValueError(f"Unsupported aspect {aspect!r}; expected '16:9' or '9:16'")
        self.aspect = aspect

    def solve_scene(self, scene: dict[str, Any]) -> list[dict[str, Any]]:
        t = scene.get("template")
        if t == "compare":
            return _solve_compare(scene, self.aspect)
        if t == "grammar":
            return _solve_grammar(scene, self.aspect)
        if t == "email":
            return _solve_email(scene, self.aspect)
        if t == "vn":
            return _solve_vn(scene, self.aspect)
        return _solve_generic(scene, self.aspect)

    def solve_scenes(self, scenes: list[dict[str, Any]]) -> list[dict[str, Any]]:
        out: list[dict[str, Any]] = []
        for sc in scenes:
            out.extend(self.solve_scene(sc))
        return out
