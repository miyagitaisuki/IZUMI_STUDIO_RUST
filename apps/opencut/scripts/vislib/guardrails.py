"""Python-side Content Guardrails mirroring `apps/intro/src/lesson/validate.ts`."""
import os
import re

TEMPLATES = ("title", "grammar", "compare", "chart", "dialogue", "email", "image", "practice", "examples", "vn", "custom_scene")
TONES = ("pink", "navy", "mint", "sun", "sky")
# Every Lottie file is a valid accent: add one to the folder and it is usable.
# `IZUMI_VISLIB_LOTTIE_DIR` chỉ dùng để kiểm (golden 4.3a cố định danh sách accent); mặc định không đổi.
_LOTTIE_DIR = os.environ.get("IZUMI_VISLIB_LOTTIE_DIR") or os.path.join(
    os.path.dirname(__file__), "..", "..", "apps", "intro", "public", "lottie"
)
ACCENTS = tuple(sorted(f[:-5] for f in os.listdir(_LOTTIE_DIR) if f.endswith(".json")))
ASPECTS = ("16:9", "9:16")
SFX_KINDS = (  # mirrors apps/intro/src/lesson/validate.ts
    "whoosh", "pop", "ting", "click", "chalk",
    "camera_shutter", "sub_bass_drop", "ui_window_snap",
    "anime_speed_whoosh", "ethereal_swell", "impact_flash_hit",
)
OVERLAY_KINDS = (  # mirrors apps/intro/src/lesson/validate.ts (mở rộng được khi thêm preset mới)
    "dust_particles", "progress_pill", "cinema_letterbox", "white_flash", "god_ray",
    "luminous_ribbon", "speedlines", "impact_flash", "camera_viewfinder",
    "magical_transition", "grid_notebook", "washi_paper",
    "next_stop_hud", "line_badge",
    "shutter_flash", "eye_blink_reveal", "chromatic_pulse", "striped_iris_wipe",
)
DEPRECATED_OVERLAY_KINDS = ("sunbeam_diagonal", "light_leak_warm", "sparkle_dust")
_CUSTOM_COMPONENT_RE = re.compile(r"^[A-Z][A-Za-z0-9]*$")

_DEFAULT_PUBLIC_DIR = os.path.abspath(
    os.path.join(os.path.dirname(__file__), "..", "..", "apps", "intro", "public")
)
_FALLBACK_BG_DIR = os.environ.get("IMEJI_BG_DIR") or os.path.abspath(
    os.path.join(os.path.dirname(__file__), "..", "..", "..", "..", "services", "imeji", "raw", "google_flow", "background")
)
_YOMOGI_FORBIDDEN_RE = re.compile(r"[→①②③④⑤⑥⑦⑧⑨⑩\uff66-\uff9f]")


def strip_tags(text):
    return re.sub(r"\{[^}]*\}|\[\[|\]\]", "", str(text or "")).strip()


# DESIGN.md 2.6: explanations on screen are Vietnamese; Japanese terms sit inside 「」.
VI_TITLE_MAX = 42        # headings and title cards (Japanese: 24 / level limit)
VI_COMPARE_ITEM_MAX = 48  # Japanese: 36
VI_MARK_LABEL_MAX = 28    # Japanese: 18
_JP_CHAR_RE = re.compile(r"[\u3041-\u3096\u30a1-\u30fa\u3400-\u4dbf\u4e00-\u9fff\uff66-\uff9d\u3005]")
_QUOTED_RE = re.compile(r"「[^」]*」|『[^』]*』")


def _outside_quotes(text):
    plain = re.sub(r"\{([^{}|]+)\|[^{}]*\}", r"\1", str(text or ""))
    return _QUOTED_RE.sub("", strip_tags(plain))


def japanese_outside_quotes(text):
    return bool(_JP_CHAR_RE.search(_outside_quotes(text)))


def is_vietnamese(text):
    return bool(re.search(r"[A-Za-zÀ-ỹĐđ]", _outside_quotes(text))) and not japanese_outside_quotes(text)


def _dicts(value):
    return [v for v in value if isinstance(v, dict)] if isinstance(value, list) else []


def _dict(value):
    return value if isinstance(value, dict) else {}


def explanation_fields(scene):
    """`(path, text)` of the on-screen text that explains, so must be Vietnamese.

    Japanese teaching content (examples, patterns, quiz question and options, e-mail and
    document text, dialogue, vocabulary) is not listed. Neither are compare items and chart
    labels, which may be either.
    """
    t = scene.get("template")
    out = [("title", scene.get("title"))]
    if t == "title":
        out.append(("subtitle", scene.get("subtitle")))
    elif t == "grammar":
        out += [(f"parts[{i}].label", p.get("label")) for i, p in enumerate(_dicts(scene.get("parts")))]
        out += [("result.label", _dict(scene.get("result")).get("label")), ("note", scene.get("note"))]
    elif t == "compare":
        out += [(f"{side}.title", _dict(scene.get(side)).get("title")) for side in ("left", "right")]
    elif t == "practice":
        out.append(("explain", scene.get("explain")))
    elif t in ("image", "examples"):
        out.append(("note", scene.get("note")))
    elif t == "email":
        out.append(("callout.note", _dict(scene.get("callout")).get("note")))
        out += [(f"badges.{k}", v) for k, v in _dict(scene.get("badges")).items()]
    elif t == "vn":
        for i, line in enumerate(_dicts(scene.get("lines"))):
            out.append((f"lines[{i}].bubble.meaning", _dict(line.get("bubble")).get("meaning")))
            out += [(f"lines[{i}].danmaku[{j}].meaning", d.get("meaning"))
                    for j, d in enumerate(_dicts(line.get("danmaku")))]
        board = _dict(scene.get("board"))
        out += [(f"board.{k}", board.get(k)) for k in ("title", "meaning", "note")]
        out += [(f"board.rows[{i}].vi", r.get("vi")) for i, r in enumerate(_dicts(board.get("rows")))]
        out += [(f"board.kaiwa[{i}].vi", r.get("vi")) for i, r in enumerate(_dicts(board.get("kaiwa")))]
        out += [(f"board.document.marks[{i}].label", m.get("label"))
                for i, m in enumerate(_dicts(_dict(board.get("document")).get("marks")))]
    return [(path, text) for path, text in out if isinstance(text, str) and text.strip()]


def word_count(text):
    plain = strip_tags(text)
    return len(plain.split()) if plain else 0


def _asset_exists(src, public_dir):
    if not src or re.match(r"^https?://", src):
        return True
    p = os.path.join(public_dir, src.replace("/", os.sep))
    if os.path.exists(p):
        return True
    if src.startswith("backgrounds/") and os.path.isdir(_FALLBACK_BG_DIR):
        alt = os.path.join(_FALLBACK_BG_DIR, src[len("backgrounds/"):].replace("/", os.sep))
        return os.path.exists(alt)
    return False


def check_ink_text(text):
    """Return error string if text contains characters missing from Yomogi handwriting font."""
    m = _YOMOGI_FORBIDDEN_RE.findall(str(text or ""))
    if m:
        chars = "".join(sorted(set(m)))
        return f"ink text contains unsupported Yomogi characters ({chars}); use '：' and '1. 2.' and full-width Katakana"
    return None


def check_script_lines(lines):
    """Check parsed script lines (`[{who, text, vi, ...}]`) for VN box length limits before TTS.

    Returns a list of `(cue_index, field, length, limit, message)` tuples.
    """
    issues = []
    for idx, ln in enumerate(lines):
        raw_text = str(ln.get("text", ""))
        bad_furi = re.findall(r"[\u3040-\u30ff]\{[^}]+\}", raw_text)
        if bad_furi:
            issues.append((idx, "text", len(raw_text), 48,
                           f"cue {idx}: broken furigana after kana ({', '.join(bad_furi)}) — place {{reading}} directly after Kanji"))
        jp_plain = strip_tags(raw_text)
        if len(jp_plain) > 48:
            issues.append((idx, "text", len(jp_plain), 48,
                           f"cue {idx}: text is long ({len(jp_plain)} > 48 chars) — consider splitting"))
        if re.search(r"(?<!第)(?:(?<![0-9０-９])[48]|[四八])課", jp_plain):
            issues.append((idx, "text", len(jp_plain), 48,
                           f"cue {idx}: bare lesson number without '第' ('四課'/'八課'/'4課'/'8課') may misread as よっか/ようか in TTS; prefix with '第'"))
        vi = str(ln.get("vi", "")).strip()
        if len(vi) > 82:
            issues.append((idx, "vi", len(vi), 82,
                           f"cue {idx}: vi is long ({len(vi)} > 82 chars) — consider splitting"))
    return issues


def validate_visuals(data, cue_count=None, public_dir=None, check_assets=True, lane="creative"):
    """Validate a visuals dict against OpenCut layout and content guardrails.

    Returns `(errors, warnings)`.
    """
    errors, warnings = [], []
    pub = public_dir or _DEFAULT_PUBLIC_DIR
    # IZUMI_VISLIB_SKIP_ASSET_CHECK=1: harness golden tắt kiểm file ảnh để kết quả giống nhau trên mọi máy (mặc định không đổi).
    check_files = check_assets and os.path.isdir(pub) and os.environ.get("IZUMI_VISLIB_SKIP_ASSET_CHECK") != "1"

    if not isinstance(data, dict) or not isinstance(data.get("scenes"), list):
        return ['the file must be {"scenes": [...]}'], warnings

    if data.get("aspect") is not None and data.get("aspect") not in ASPECTS:
        errors.append(f"aspect must be one of {', '.join(ASPECTS)} (got {data.get('aspect')!r})")

    seen_cues = set()
    for n, raw in enumerate(data["scenes"]):
        at = f"scenes[{n}]"
        if not isinstance(raw, dict):
            errors.append(f"{at}: not an object")
            continue
        t = raw.get("template")
        if t not in TEMPLATES:
            errors.append(f"{at}: template must be one of {', '.join(TEMPLATES)} (got {t!r})")
            continue
        here = f"{at} ({t})"
        cue = raw.get("cue")
        if not isinstance(cue, int) or isinstance(cue, bool) or cue < 0 or (cue_count is not None and cue >= cue_count):
            errors.append(f"{here}: invalid cue {cue!r}")
        else:
            if cue in seen_cues:
                warnings.append(f"{here}: another scene already starts at cue {cue}")
            seen_cues.add(cue)
        until = raw.get("until_cue")
        if until is not None and (not isinstance(until, int) or isinstance(until, bool) or (isinstance(cue, int) and until < cue)):
            errors.append(f"{here}: until_cue must be an integer >= cue")
        if raw.get("accent") is not None and raw.get("accent") not in ACCENTS:
            errors.append(f"{here}: accent must be one of {', '.join(ACCENTS)}")
        if raw.get("tone") is not None and raw.get("tone") not in TONES:
            errors.append(f"{here}: scene tone must be one of {', '.join(TONES)}")
        if raw.get("hide_sprite") is not None and not isinstance(raw.get("hide_sprite"), bool):
            errors.append(f"{here}: hide_sprite must be a boolean")

        for path, text in explanation_fields(raw):
            if japanese_outside_quotes(text):
                warnings.append(
                    f"{here}: {path} should be Vietnamese (put Japanese terms in 「」): '{strip_tags(text)[:30]}'")

        if t == "title":
            if not str(raw.get("title", "")).strip():
                errors.append(f"{here}: title is required")
            else:
                limit = VI_TITLE_MAX if is_vietnamese(raw["title"]) else 24
                if len(strip_tags(raw["title"])) > limit:
                    warnings.append(f"{here}: title is long (>{limit} chars): it will shrink to fit")

        elif t == "grammar":
            parts = raw.get("parts")
            if not isinstance(parts, list) or len(parts) < 2:
                errors.append(f"{here}: parts needs at least 2 items")
            else:
                for i, p in enumerate(parts):
                    if not isinstance(p, dict) or not str(p.get("text", "")).strip():
                        errors.append(f"{here}: parts[{i}].text is required")
                    else:
                        if p.get("tone") is not None and p["tone"] not in TONES:
                            errors.append(f"{here}: parts[{i}] tone invalid")
                        if len(strip_tags(p["text"])) > 14:
                            warnings.append(f"{here}: parts[{i}].text is long (>14 chars)")
            if raw.get("join") is not None and raw["join"] not in ("+", "→"):
                errors.append(f"{here}: join must be '+' or '→'")

        elif t == "compare":
            for side in ("left", "right"):
                s = raw.get(side)
                if not isinstance(s, dict) or not str(s.get("title", "")).strip() or not isinstance(s.get("items"), list) or not s["items"]:
                    errors.append(f"{here}: {side} needs a title and items")
                else:
                    if s.get("tone") is not None and s["tone"] not in TONES:
                        errors.append(f"{here}: {side} tone invalid")
                    if len(s["items"]) > 3:
                        warnings.append(f"{here}: {side} has {len(s['items'])} items (>3): prefer board.style 'cards'")
                    for idx, it in enumerate(s["items"]):
                        if not isinstance(it, str) or not it.strip():
                            errors.append(f"{here}: {side}.items[{idx}] must be a non-empty string")
                        elif is_vietnamese(it):
                            if len(strip_tags(it)) > VI_COMPARE_ITEM_MAX:
                                warnings.append(
                                    f"{here}: {side}.items[{idx}] is wordy (>{VI_COMPARE_ITEM_MAX} chars)")
                        elif word_count(it) > 7 or len(strip_tags(it)) > 36:
                            warnings.append(f"{here}: {side}.items[{idx}] is wordy (>7 words or >36 chars)")

        elif t == "chart":
            if raw.get("kind") not in ("bar", "donut"):
                errors.append(f"{here}: kind must be 'bar' or 'donut'")
            items = raw.get("items")
            if not isinstance(items, list) or len(items) < 2:
                errors.append(f"{here}: items needs at least 2 entries")
            else:
                if len(items) > 6:
                    warnings.append(f"{here}: more than 6 items is crowded")
                for i, it in enumerate(items):
                    if not isinstance(it, dict) or not str(it.get("label", "")).strip() or not isinstance(it.get("value"), (int, float)) or it["value"] < 0:
                        errors.append(f"{here}: items[{i}] needs label and numeric value >= 0")

        elif t == "dialogue":
            lines = raw.get("lines")
            if not isinstance(lines, list) or not lines:
                errors.append(f"{here}: lines is required")
            elif len(lines) > 5:
                warnings.append(f"{here}: dialogue has {len(lines)} lines (>5 may crowd)")

        elif t == "email":
            body = raw.get("body")
            if not isinstance(body, list) or not body:
                errors.append(f"{here}: body needs at least 1 line")
            elif len(body) > 8:
                warnings.append(f"{here}: body has {len(body)} lines (>8 may crowd)")

        elif t == "examples":
            items = raw.get("items")
            if not isinstance(items, list) or not (1 <= len(items) <= 4):
                errors.append(f"{here}: items needs 1 to 4 examples")
            else:
                for i, it in enumerate(items):
                    if not isinstance(it, dict) or not str(it.get("text", "")).strip():
                        errors.append(f"{here}: items[{i}].text is required")
                    elif len(strip_tags(it["text"])) > 38:
                        warnings.append(f"{here}: items[{i}].text is long (>38 chars)")

        elif t == "practice":
            if not str(raw.get("question", "")).strip():
                errors.append(f"{here}: question is required")
            opts = raw.get("options")
            if not isinstance(opts, list) or not (2 <= len(opts) <= 4):
                errors.append(f"{here}: options needs 2 to 4 strings")
            else:
                ans = raw.get("answer")
                if not isinstance(ans, int) or isinstance(ans, bool) or not (0 <= ans < len(opts)):
                    errors.append(f"{here}: answer must be an index into options")

        elif t == "vn":
            hide_sprite = raw.get("hide_sprite") is True
            sprite = raw.get("sprite")
            if not hide_sprite:
                if not str(sprite or "").strip():
                    errors.append(f"{here}: sprite is required")
                elif check_files and not _asset_exists(sprite, pub):
                    errors.append(f"{here}: sprite not found: {sprite}")
            elif sprite is not None and (not str(sprite).strip() or (check_files and not _asset_exists(sprite, pub))):
                errors.append(f"{here}: sprite not found: {sprite}")
            bg = raw.get("background")
            if bg and check_files and not _asset_exists(bg, pub):
                errors.append(f"{here}: background not found: {bg}")
            lines = raw.get("lines")
            if not isinstance(lines, list) or not lines:
                errors.append(f"{here}: lines needs at least one line")
            else:
                n_lines = len(lines)
                for i, l in enumerate(lines):
                    if not isinstance(l, dict) or not str(l.get("who", "")).strip() or not str(l.get("text", "")).strip():
                        errors.append(f"{here}: lines[{i}] needs who and text")
                        continue
                    if l.get("sprite") and check_files and not _asset_exists(l["sprite"], pub):
                        errors.append(f"{here}: lines[{i}].sprite not found: {l['sprite']}")
                    jp_plain = strip_tags(l["text"])
                    if len(jp_plain) > 48:
                        warnings.append(f"{here}: lines[{i}].text is long ({len(jp_plain)} > 48 chars)")
                    vi = str(l.get("vi", "")).strip()
                    if len(vi) > 82:
                        warnings.append(f"{here}: lines[{i}].vi is long ({len(vi)} > 82 chars)")
                    bubble = l.get("bubble")
                    if isinstance(bubble, dict) and bubble.get("word") and len(strip_tags(bubble["word"])) > 28:
                        warnings.append(f"{here}: lines[{i}].bubble.word is long (>28 chars)")
                    for di, dm in enumerate(l.get("danmaku") or []):
                        if not isinstance(dm, dict) or not str(dm.get("word", "")).strip() or not str(dm.get("meaning", "")).strip():
                            errors.append(f"{here}: lines[{i}].danmaku[{di}] needs word and meaning")
                        elif word_count(dm["meaning"]) > 6 or len(dm["meaning"].strip()) > 30:
                            warnings.append(f"{here}: lines[{i}].danmaku[{di}].meaning is long (>6 words)")

                b = raw.get("board")
                if isinstance(b, dict):
                    if isinstance(b.get("kaiwa"), list) and len(b["kaiwa"]) > 8:
                        warnings.append(f"{here}: board.kaiwa has >8 lines")
                    if b.get("image") and check_files and not _asset_exists(b["image"], pub):
                        errors.append(f"{here}: board.image not found: {b['image']}")
                    if b.get("style") == "cards" and isinstance(b.get("rows"), list):
                        rows = b["rows"]
                        if len(rows) > 6:
                            warnings.append(f"{here}: board.rows has {len(rows)} cards (>6)")
                        tall = 0
                        for i, r in enumerate(rows):
                            jp_len = len(strip_tags(r.get("jp", "")))
                            vi_len = len(str(r.get("vi", "")))
                            if jp_len > 23:
                                tall += 1
                                warnings.append(f"{here}: board.rows[{i}].jp is long ({jp_len} > 23 chars)")
                            elif vi_len > 30:
                                tall += 1
                                warnings.append(f"{here}: board.rows[{i}].vi is long ({vi_len} > 30 chars)")
                            at_line = r.get("atLine")
                            if at_line is not None and (not isinstance(at_line, int) or not (0 <= at_line < n_lines)):
                                errors.append(f"{here}: board.rows[{i}].atLine out of range (0..{n_lines - 1})")
                        if 110 + len(rows) * 84 + tall * 40 > 750:
                            warnings.append(f"{here}: cards board may overflow dialogue box ({len(rows)} cards, {tall} wrapped)")
                    doc_obj = b.get("document")
                    if isinstance(doc_obj, dict):
                        dlines = doc_obj.get("lines") or []
                        if not dlines:
                            errors.append(f"{here}: board.document.lines is required")
                        ids = {ln.get("id") for ln in dlines if isinstance(ln, dict) and ln.get("id")}
                        if isinstance(doc_obj.get("stamps"), dict) and doc_obj["stamps"].get("id"):
                            ids.add(doc_obj["stamps"]["id"])
                        if isinstance(doc_obj.get("decision"), dict) and doc_obj["decision"].get("id"):
                            ids.add(doc_obj["decision"]["id"])
                        boxes = (90 if isinstance(doc_obj.get("stamps"), dict) else 0) + (90 if isinstance(doc_obj.get("decision"), dict) else 0)
                        if boxes + len(dlines) * 36 > 690:
                            warnings.append(f"{here}: board.document has {len(dlines)} lines and may overflow")
                        for i, ln in enumerate(dlines):
                            if len(strip_tags(ln.get("text", ""))) > 30:
                                warnings.append(f"{here}: board.document.lines[{i}] is long (>30 chars)")
                        for i, m in enumerate(doc_obj.get("marks") or []):
                            if m.get("target") not in ids:
                                errors.append(f"{here}: board.document.marks[{i}].target {m.get('target')!r} not found")
                            at_line = m.get("atLine")
                            if not isinstance(at_line, int) or not (0 <= at_line < n_lines):
                                errors.append(f"{here}: board.document.marks[{i}].atLine out of range (0..{n_lines - 1})")
                            limit = VI_MARK_LABEL_MAX if is_vietnamese(m.get("label", "")) else 18
                            if len(strip_tags(m.get("label", ""))) > limit:
                                warnings.append(f"{here}: board.document.marks[{i}].label is long (>{limit} chars)")

        elif t == "image":
            imgs = raw.get("images")
            if not isinstance(imgs, list) or not (1 <= len(imgs) <= 3):
                errors.append(f"{here}: images needs 1 to 3 entries")
            else:
                for i, im in enumerate(imgs):
                    if not isinstance(im, dict) or not str(im.get("src", "")).strip():
                        errors.append(f"{here}: images[{i}].src is required")
                    elif check_files and not _asset_exists(im["src"], pub):
                        errors.append(f"{here}: picture not found: {im['src']}")

        elif t == "custom_scene" or raw.get("kind") == "custom_scene":
            if lane == "factory":
                errors.append(f"{here}: custom_scene is forbidden when lane='factory'")
            comp = raw.get("custom_component")
            if not isinstance(comp, str) or not _CUSTOM_COMPONENT_RE.match(comp):
                errors.append(f"{here}: custom_component must be PascalCase identifier (got {comp!r})")
            if raw.get("custom_props") is not None and not isinstance(raw.get("custom_props"), dict):
                errors.append(f"{here}: custom_props must be an object")
            if raw.get("caption_safe") is not None and not isinstance(raw.get("caption_safe"), bool):
                errors.append(f"{here}: caption_safe must be a boolean")
            if raw.get("allow_static") is not None and not isinstance(raw.get("allow_static"), bool):
                errors.append(f"{here}: allow_static must be a boolean")

        inks = raw.get("ink")
        if inks is not None:
            ink_list = inks if isinstance(inks, list) else [inks]
            for i, ik in enumerate(ink_list):
                if isinstance(ik, dict) and ik.get("type") == "write":
                    err = check_ink_text(ik.get("text", ""))
                    if err:
                        errors.append(f"{here}: ink[{i}]: {err}")
                    x = ik.get("x")
                    if isinstance(x, (int, float)) and not (0.0 <= x <= 0.62):
                        warnings.append(f"{here}: ink[{i}].x={x} may overflow chalkboard (keep <= 0.62)")

        # Optional v2 schema checks: anchor, layout, overlay, sfx
        anchor = raw.get("anchor")
        if anchor is not None:
            if not isinstance(anchor, dict):
                errors.append(f"{here}: anchor must be an object")
            else:
                if "start_s" in anchor and not isinstance(anchor["start_s"], (int, float)):
                    errors.append(f"{here}: anchor.start_s must be numeric")
                if "end_s" in anchor and not isinstance(anchor["end_s"], (int, float)):
                    errors.append(f"{here}: anchor.end_s must be numeric")

        layout_meta = raw.get("layout")
        if layout_meta is not None and t != "dialogue":
            if not isinstance(layout_meta, dict):
                errors.append(f"{here}: layout must be an object")
            else:
                if layout_meta.get("aspect") is not None and layout_meta["aspect"] not in ASPECTS:
                    errors.append(f"{here}: layout.aspect must be one of {', '.join(ASPECTS)}")
                fs = layout_meta.get("font_scale")
                if fs is not None and (not isinstance(fs, (int, float)) or not (0.5 <= fs <= 1.2)):
                    errors.append(f"{here}: layout.font_scale must be between 0.5 and 1.2")

        overlay = raw.get("overlay")
        if overlay is not None:
            ov_kind = overlay.get("kind") if isinstance(overlay, dict) else None
            if isinstance(ov_kind, str) and (ov_kind.startswith("bokeh_") or ov_kind in DEPRECATED_OVERLAY_KINDS):
                errors.append(f"{here}: overlay.kind {ov_kind!r} is deprecated and forbidden")
            elif not isinstance(overlay, dict) or ov_kind not in OVERLAY_KINDS:
                errors.append(f"{here}: overlay.kind must be one of {', '.join(OVERLAY_KINDS)}")

        sfxs = raw.get("sfx")
        if sfxs is not None:
            if not isinstance(sfxs, list):
                errors.append(f"{here}: sfx must be a list")
            else:
                for si, ev in enumerate(sfxs):
                    if not isinstance(ev, dict) or ev.get("kind") not in SFX_KINDS:
                        errors.append(f"{here}: sfx[{si}].kind must be one of {', '.join(SFX_KINDS)}")
                    elif "at_s" in ev and (not isinstance(ev["at_s"], (int, float)) or ev["at_s"] < 0):
                        errors.append(f"{here}: sfx[{si}].at_s must be >= 0")

    if not data["scenes"]:
        warnings.append("no scenes")
    return errors, warnings
