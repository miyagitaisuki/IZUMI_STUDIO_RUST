"""Reusable board, scene template, and ink (line_cut) builders for OpenCut lessons."""
from .guardrails import check_ink_text
from .timelock import TimePoint


def _chalk_time_fields(t):
    """Support legacy float seconds OR Audio-First TimePoint / utterance_id ('u04' / ('u04', 0.2))."""
    if isinstance(t, TimePoint):
        return {"cue": 0.0, "anchor_ref": t.to_dict()}
    if isinstance(t, str):
        return {"cue": 0.0, "anchor_ref": {"utterance_id": t}}
    if isinstance(t, tuple) and len(t) == 2 and isinstance(t[0], str):
        return {"cue": 0.0, "anchor_ref": {"utterance_id": t[0], "offset_s": float(t[1])}}
    return {"cue": t}


def cards(title, items, tilt=False):
    """Card list board (style: 'cards', max 6 items).
    items: list of (jp, vi, icon, original_cue_at)
    """
    return {
        **({"tilt": True} if tilt else {}),
        "title": title,
        "style": "cards",
        "rows": [
            dict({"jp": jp, "vi": vi, "at": at}, **({"icon": icon} if icon else {}))
            for jp, vi, icon, at in items
        ],
    }


def doc(kind, lines, marks, stamps=None, decision=None):
    """Paper document board (board.document).
    lines: list of (id_or_None, text[, opts_dict]) or plain str. opts_dict: size/align/indent.
    marks: list of (target_id, label, original_cue_at).
    """
    out_lines = []
    for ln in lines:
        if isinstance(ln, str):
            out_lines.append({"text": ln})
            continue
        lid, text, *rest = ln
        d = {"text": text}
        if lid:
            d["id"] = lid
        if rest:
            d.update(rest[0])
        out_lines.append(d)
    d = {
        "kind": kind,
        "lines": out_lines,
        "marks": [{"target": t, "label": l, "at": c} for t, l, c in marks],
    }
    if stamps:
        d["stamps"] = {"id": "stamps", "labels": stamps}
    if decision:
        d["decision"] = {"id": "decision", "labels": decision}
    return {"document": d}


def chalkboard(title, formula, meaning=None, note=None, rows=None):
    """Chalkboard grammar formula board (style: 'chalkboard'). Use [[...]] to highlight in red."""
    b = {"style": "chalkboard", "title": title, "formula": formula}
    if meaning:
        b["meaning"] = meaning
    if note:
        b["note"] = note
    if rows:
        b.update(reveal_rows(title, rows))
    return b


def reveal_rows(title, rows):
    """Plain VN board whose rows stay hidden until their line is spoken; the newest row is lit.
    rows: list of (text, to_or_None, at_cue). With `to`, the row reads `text → to`.
    """
    out = []
    for text, to, at in rows:
        row = {"jp": text, "at": at}
        if to:
            row["to"] = to
        out.append(row)
    return {"title": title, "rows": out, "reveal": True}


def kaiwa(title, turns, reveal=False, photos=None):
    """2-speaker mini-dialogue board inside a VN scene (board.kaiwa).
    turns: list of (who_name, text, vi[, at_cue])
    """
    rows = []
    for item in turns:
        who, text, vi, *rest = item
        row = {"who": who, "text": text, "vi": vi}
        if rest and rest[0] is not None:
            row["at"] = rest[0]
        rows.append(row)
    board = {"title": title, "kaiwa": rows}
    if reveal:
        board["reveal"] = True
    if photos:
        board["photos"] = [{"src": src, "caption": cap, "at": at} for src, cap, at in photos]
    return board


def drills(title, items, mode="attach"):
    """Dynamic drill board (board.drills). mode: 'attach' | 'quiz'.
    items: list of (prompt, answer[, at_cue[, answer_cue]]) or dicts.
    """
    out = []
    for it in items:
        if isinstance(it, dict):
            row = dict(it)
            if "prompt" in row and "word" not in row:
                row["word"] = row["prompt"]
            if "answer" in row and "tail" not in row:
                row["tail"] = row["answer"]
            out.append(row)
            continue
        prompt, answer, *rest = it
        row = {"prompt": prompt, "answer": answer, "word": prompt, "tail": answer, "mode": mode}
        if rest and rest[0] is not None:
            row["at"] = rest[0]
        if len(rest) >= 2 and rest[1] is not None:
            row["answerAt"] = rest[1]
        out.append(row)
    return {"title": title, "drills": out, "mode": mode}


def compare(title, left_title, left_items, right_title, right_items,
            left_tone="sky", right_tone="sun", wrong=None,
            left_style=None, right_style=None):
    """Side-by-side comparison scene (template: 'compare', max 3 items per side).
    Wrap with L.conv(..., cue, until).

    wrong: a wrong sentence shown first with a red cross, then struck through; the columns follow.
    left_style/right_style: "sequence" (numbered cards joined by arrows) or "scatter" (loose tilted cards).
    """
    scene = {
        "template": "compare",
        "title": title,
        "left": {"title": left_title, "items": list(left_items), "tone": left_tone},
        "right": {"title": right_title, "items": list(right_items), "tone": right_tone},
    }
    if wrong:
        scene["wrong"] = wrong
    if left_style:
        scene["left"]["style"] = left_style
    if right_style:
        scene["right"]["style"] = right_style
    return scene


def email(title, to, subject, body, window_title="新規メール", cc=None, bcc=None,
          attachment=None, signature=None, focus=None, badges=None, callout=None):
    """Business email scene (template: 'email'). Wrap with L.conv(..., cue, until).
    body: list of dicts or (tag, text, tone[, atLine]) tuples.
    """
    parsed_body = []
    for item in body:
        if isinstance(item, dict):
            parsed_body.append(dict(item))
        else:
            tag, text, tone, *rest = item
            row = {"tag": tag, "text": text, "tone": tone}
            if rest and rest[0] is not None:
                row["atLine"] = rest[0]
            parsed_body.append(row)
    scene = {
        "template": "email",
        "title": title,
        "windowTitle": window_title,
        "to": to,
        "subject": subject,
        "body": parsed_body,
    }
    if cc:
        scene["cc"] = cc
    if bcc:
        scene["bcc"] = bcc
    if attachment:
        scene["attachment"] = attachment
    if signature:
        scene["signature"] = signature
    if focus:
        scene["focus"] = focus
    if badges:
        scene["badges"] = badges
    if callout:
        scene["callout"] = callout
    return scene


def grammar(title, parts, join="+", result=None, note=None, background=None):
    """Grammar breakdown scene (template: 'grammar'). Wrap with L.conv(..., cue, until).
    parts: list of (text, label, tone) or dicts.
    result: (text, label) or dict.
    """
    parsed_parts = [
        p if isinstance(p, dict) else {"text": p[0], "label": p[1], "tone": p[2]}
        for p in parts
    ]
    scene = {
        "template": "grammar",
        "title": title,
        "parts": parsed_parts,
        "join": join,
    }
    if result:
        scene["result"] = result if isinstance(result, dict) else {"text": result[0], "label": result[1]}
    if note:
        scene["note"] = note
    if background:
        scene["background"] = background
    return scene


def chart(title, items, kind="bar", highlight=None, unit=None):
    """Bar or donut chart scene (template: 'chart', max 6 items).
    items: list of (label, value[, tone]) or dicts. Wrap with L.conv(..., cue, until).
    """
    parsed = []
    for it in items:
        if isinstance(it, dict):
            parsed.append(dict(it))
        else:
            label, value, *rest = it
            row = {"label": label, "value": value}
            if rest and rest[0]:
                row["tone"] = rest[0]
            parsed.append(row)
    scene = {"template": "chart", "title": title, "kind": kind, "items": parsed}
    if highlight is not None:
        scene["highlight"] = highlight
    if unit:
        scene["unit"] = unit
    return scene


def title_card(title, subtitle=None, tone=None):
    """Section title card scene (template: 'title'). Wrap with L.conv(..., cue, until)."""
    scene = {"template": "title", "title": title}
    if subtitle:
        scene["subtitle"] = subtitle
    if tone:
        scene["tone"] = tone
    return scene


def image_scene(title, images):
    """Picture showcase scene (template: 'image', 1..3 entries).
    images: list of (src[, caption]) or dicts. Wrap with L.conv(..., cue, until).
    """
    parsed = []
    for im in images:
        if isinstance(im, dict):
            parsed.append(dict(im))
        elif isinstance(im, str):
            parsed.append({"src": im})
        else:
            src, *rest = im
            row = {"src": src}
            if rest and rest[0]:
                row["caption"] = rest[0]
            parsed.append(row)
    return {"template": "image", "title": title, "images": parsed}


def chalk(*items):
    """Chalk writing on the blackboard (line_cut ink).
    items: ("kanji", text, furigana, cue_or_anchor) or ("write", text, cue_or_anchor).
    `cue_or_anchor` accepts legacy float seconds OR TimePoint / utterance_id (`"u04"`).
    Laid out top-to-bottom inside the safe board area (x <= 0.62, no '→' or '①').
    """
    out, y = [], 0.2
    for it in items:
        if it[0] == "kanji":
            _, text, furi, t = it
            entry = {
                "type": "kanji", "text": text, "furigana": furi,
                "x": 0.11, "y": 0.24, "size": 0.16, "duration": 1.6, "sound": True,
            }
            entry.update(_chalk_time_fields(t))
            out.append(entry)
        else:
            _, text, t = it
            err = check_ink_text(text)
            if err:
                raise ValueError(err)
            size = round(min(0.062, 0.6 / max(1, len(text))), 3)
            entry = {
                "type": "write", "text": text, "x": 0.24, "y": y,
                "size": size, "duration": 1.8, "sound": True,
            }
            entry.update(_chalk_time_fields(t))
            out.append(entry)
            y += 0.17
    return out
