#!/usr/bin/env python3
"""Sinh golden vào/ra cho `layout_solver` (Chặng 4 · 4.3c PR 1) từ chính code Python.

Đầu ra: `tests/golden_lessons/fixtures/vislib_layout/expected.json` gồm:
- `constants`: hằng số của `layout_solver.py` (bảng safe-zone, chiều cao dòng, bậc scale, regex);
- `cases`: mỗi ca là đầu vào + kết quả Python (`ok`) hoặc ngoại lệ (`raises`).

Nguồn ca:
- `fixtures/vislib_layout/cases.json`: ca viết tay (tối thiểu, mỗi template một ca);
- bài thật: mọi `*.visuals.json` có sẵn trong repo (scene đã giải, chạy lại qua solver ở cả 16:9 và 9:16);
- fuzz: chuỗi ngẫu nhiên seed cố định (`SEED`), gồm furigana, chữ Nhật/Latin/nửa chiều rộng/emoji, markup, ca biên.

Mỗi ca có thể có `rust_expect`:
- `unsupported:D-A`: đầu vào có giá trị không phải chuỗi ở trường chữ, hoặc cue/thời gian không phải số nguyên/số thực
  (Python ép kiểu được, Rust từ chối, theo quyết định D-A). Ngoại lệ hẹp đã duyệt: `int`/`float`/`bool` ở
  `word`/`prompt`/`tail`/`answer` của mục `board.drills` không thuộc D-A (f-string của Python, Rust dùng `py_str`); và `answer` kiểu int của cảnh `practice` (chỉ số đáp án, layout chỉ đi qua nguyên, đã duyệt); bỏ qua toàn bộ `custom_props` của cảnh `custom_scene` (dữ liệu tự do của component, đã duyệt);
- `unsupported:D-B`: Python tạo cắt cue với `n_parts > max(1, số cue)` (quyết định D-B, Rust trả `Unsupported`).
  Điều kiện ghi nhận bằng cách bọc `_allocate_cue_slices` trong lúc chạy, không suy đoán từ đầu vào.

    python tools/gen_vislib_layout_golden.py           # sinh lại golden
    python tools/gen_vislib_layout_golden.py --check   # CI: thoát 1 nếu golden đã commit lệch kết quả chạy thật

Golden do Python sinh, không sửa tay (quy tắc 13 trong CLAUDE.md). Chỉ dùng thư viện chuẩn.
"""

from __future__ import annotations

import argparse
import copy
import json
import math
import random
import sys
from pathlib import Path
from typing import Any, Callable

TOOLS = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS))

# Import dùng lại mã hoá/ngoại lệ/ghi file của golden lõi (đặt môi trường cố định của vislib ngay khi import).
import gen_vislib_core_golden as core  # noqa: E402

REPO = core.REPO
OPENCUT = core.OPENCUT
sys.path.insert(0, str(OPENCUT))

from scripts.vislib import layout_solver as ls  # noqa: E402

SEED = 4304
FIXTURE_DIR = REPO / "tests" / "golden_lessons" / "fixtures" / "vislib_layout"
EXPECTED = FIXTURE_DIR / "expected.json"
CASES_HAND = FIXTURE_DIR / "cases.json"
SOURCE = "layout_solver.py"
ASPECTS = ("16:9", "9:16")
FUZZ_SCENES = 220

# ---------------------------------------------------------------- dò D-B (cắt cue vượt số cue)

_DB_HITS: list[dict[str, Any]] = []
_orig_allocate = ls._allocate_cue_slices


def _spy_allocate(cue: int, until_cue: int, n_parts: int) -> list[tuple[int, int]]:
    span = max(1, until_cue - cue + 1)
    if n_parts > span:
        _DB_HITS.append({"n_parts": n_parts, "span": span})
    return _orig_allocate(cue, until_cue, n_parts)


ls._allocate_cue_slices = _spy_allocate

# ---------------------------------------------------------------- hàm dưới kiểm

FUNCS: dict[str, Callable[..., Any]] = {
    "solve_scene": lambda scene, aspect: ls.LayoutSolver(aspect).solve_scene(scene),
    "solve_scenes": lambda scenes, aspect: ls.LayoutSolver(aspect).solve_scenes(scenes),
    "has_furigana": ls.has_furigana,
    "any_furigana": ls.any_furigana,
    "strip_markup": ls.strip_markup,
    "visual_char_units": ls.visual_char_units,
    "estimate_text_height": lambda text, font_px, max_width_px, force_furigana=None:
        ls.estimate_text_height(text, font_px, max_width_px, force_furigana=force_furigana),
    "_allocate_cue_slices": ls._allocate_cue_slices,
    "_slice_anchor": ls._slice_anchor,
}

# ---------------------------------------------------------------- ca viết tay + thu từ bài thật

TEXT_POOL = [
    "Hello", "こんにちは", "漢字{かな}を読む", "私{わたし}は学生{がくせい}です", "ｶﾀｶﾅ", "😀 emoji",
    "{emotion=happy}こんにちは", "[[キー]]", "", " ", "　全角の空白　", "tab\tsep",
    "a" * 180, "日本語のとても長い文章です。" * 8, "\u001cFS", "ＡＢＣ 123", "~ ～ 〜", "々々",
]


def _run(case: dict[str, Any]) -> dict[str, Any]:
    _DB_HITS.clear()
    fn = FUNCS[case["fn"]]
    args = [core.dec(a) for a in case.get("args", [])]
    kwargs = {k: core.dec(v) for k, v in case.get("kwargs", {}).items()}
    try:
        result = fn(*args, **kwargs)
    except Exception as exc:  # noqa: BLE001 - golden ghi mọi ngoại lệ Python
        out = {**case, "raises": core._exc(exc)}
    else:
        out = {**case, "ok": core.enc(result)}
    if _DB_HITS:
        out["rust_expect"] = "unsupported:D-B"
    if _has_non_numeric_or_text(case):
        out["rust_expect"] = "unsupported:D-A"
    return out


TEXT_KEYS = frozenset({
    "title", "text", "label", "note", "word", "tail", "prompt", "answer", "jp", "vi", "badge", "bad", "good",
    "formula", "meaning", "to", "cc", "bcc", "subject", "attachment", "signature", "body", "parts", "items",
    "options", "result",
})
NUM_KEYS = frozenset({"cue", "until_cue", "start_s", "end_s", "duration_s", "at", "accent_at", "think", "delay"})


DRILL_TEXT_KEYS = frozenset({"word", "prompt", "tail", "answer"})


def _has_non_numeric_or_text(case: dict[str, Any]) -> bool:
    """Điều kiện D-A: trường chữ không phải chuỗi (trừ None) hoặc trường số là bool/chuỗi.

    Ngoại lệ hẹp đã duyệt: `int`/`float`/`bool` ở `word`/`prompt`/`tail`/`answer` của mục `board.drills`
    không tính là D-A, vì solver đưa chúng qua f-string `f"{word} {tail}"` (cùng kết quả với `str()`).
    """

    def walk(v: Any, drill_item: bool = False) -> bool:
        if isinstance(v, dict):
            for k, x in v.items():
                # `custom_props` của cảnh `custom_scene`: dữ liệu tự do của component, không quét D-A (đã duyệt).
                if k == "custom_props" and v.get("template") == "custom_scene":
                    continue
                if k in NUM_KEYS and (isinstance(x, bool) or isinstance(x, str)):
                    return True
                if k in TEXT_KEYS and x is not None and not isinstance(x, (str, list, dict)):
                    drill_scalar = drill_item and k in DRILL_TEXT_KEYS and isinstance(x, (int, float, bool))
                    # Chỉ số đáp án của cảnh `practice` (int, không bool): layout chỉ đi qua nguyên (đã duyệt).
                    practice_index = (k == "answer" and isinstance(x, int) and not isinstance(x, bool)
                                      and v.get("template") == "practice")
                    if not drill_scalar and not practice_index:
                        return True
                if k in TEXT_KEYS and isinstance(x, list) and any(
                        y is not None and not isinstance(y, (str, dict)) for y in x):
                    return True
                if k == "drills" and isinstance(x, list):
                    if any(walk(y, drill_item=True) for y in x):
                        return True
                    continue
                if walk(x):
                    return True
        elif isinstance(v, list):
            return any(walk(x) for x in v)
        return False

    return any(walk(core.dec(a)) for a in case.get("args", [])) or any(
        walk(core.dec(v)) for v in case.get("kwargs", {}).values())


def _load_hand_cases() -> list[dict[str, Any]]:
    if not CASES_HAND.is_file():
        return []
    return json.loads(CASES_HAND.read_text(encoding="utf-8"))


def _real_visuals() -> list[Path]:
    roots = [
        REPO / "tests" / "golden_lessons" / "fixtures",
        REPO / "apps" / "opencut" / "apps" / "intro" / "scenes",
    ]
    out: list[Path] = []
    for root in roots:
        out += sorted(p for p in root.rglob("*.visuals.json") if p.is_file())
    return out


def _harvest_real() -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    for path in _real_visuals():
        rel = path.relative_to(REPO).as_posix()
        doc = json.loads(path.read_text(encoding="utf-8-sig"))
        scenes = doc.get("scenes") if isinstance(doc, dict) else doc
        if not isinstance(scenes, list):
            continue
        for aspect in ASPECTS:
            cases.append({"id": f"real:{rel}:{aspect}:all", "fn": "solve_scenes",
                          "args": [core.enc(scenes)], "kwargs": {"aspect": aspect}})
            for i, sc in enumerate(scenes):
                cases.append({"id": f"real:{rel}#{i}:{aspect}", "fn": "solve_scene",
                              "args": [core.enc(sc)], "kwargs": {"aspect": aspect}})
    return cases


# ---------------------------------------------------------------- fuzz

def _text(rng: random.Random) -> str:
    return rng.choice(TEXT_POOL)


def _items(rng: random.Random, n: int) -> list[str]:
    return [_text(rng) for _ in range(n)]


def _anchor(rng: random.Random, cue: int, until: int) -> dict[str, Any]:
    start = round(rng.uniform(0.0, 30.0), 3)
    dur = round(rng.uniform(0.0, 12.0), 3)
    anchor: dict[str, Any] = {"cue": cue, "until_cue": until, "start_s": start, "end_s": round(start + dur, 3),
                              "duration_s": dur}
    if rng.random() < 0.5:
        anchor["beats"] = [round(rng.uniform(0.0, 5.0), 3) for _ in range(rng.randint(0, 6))]
    return anchor


def _scene(rng: random.Random) -> dict[str, Any]:
    cue = rng.randint(0, 40)
    until = cue + rng.randint(0, 12)
    if rng.random() < 0.05:
        until = cue - rng.randint(1, 3)  # ca biên: until < cue
    sc: dict[str, Any] = {"cue": cue, "until_cue": until}
    if rng.random() < 0.7:
        sc["title"] = _text(rng)
    if rng.random() < 0.3:
        sc["anchor"] = _anchor(rng, cue, until)
    kind = rng.choice(["compare", "grammar", "email", "vn", "vn", "generic"])
    if kind == "compare":
        sc["template"] = "compare"
        sc["left"] = {"title": _text(rng), "items": _items(rng, rng.randint(0, 9))}
        sc["right"] = {"title": _text(rng), "items": _items(rng, rng.randint(0, 9))}
    elif kind == "grammar":
        sc["template"] = "grammar"
        parts = []
        for _ in range(rng.randint(0, 8)):
            p: dict[str, Any] = {"text": _text(rng)}
            if rng.random() < 0.4:
                p["label"] = _text(rng)
            parts.append(p)
        sc["parts"] = parts
        if rng.random() < 0.6:
            sc["result"] = {"text": _text(rng)}
        if rng.random() < 0.5:
            sc["note"] = _text(rng)
    elif kind == "email":
        sc["template"] = "email"
        for k in ("to", "cc", "bcc", "subject", "attachment"):
            if rng.random() < 0.5:
                sc[k] = _text(rng)
        body = []
        for i in range(rng.randint(0, 11)):
            row: dict[str, Any] = {"tag": rng.choice(["greeting", "body", "close", "ask"]), "text": _text(rng)}
            if rng.random() < 0.4:
                row["atLine"] = rng.randint(0, 12)
            body.append(row)
        sc["body"] = body
        if rng.random() < 0.5:
            sc["signature"] = _items(rng, rng.randint(0, 3))
        if rng.random() < 0.5:
            sc["callout"] = {k: _text(rng) for k in rng.sample(["badge", "bad", "good", "note"], rng.randint(1, 4))}
        if rng.random() < 0.3:
            sc["focus"] = rng.choice(["body", "callout", "greeting"])
    elif kind == "vn":
        sc["template"] = "vn"
        sc["lines"] = _items(rng, rng.randint(0, 12))
        board: dict[str, Any] = {}
        pick = rng.choice(["none", "chalkboard", "drills", "kaiwa", "cards", "email"])
        if pick == "chalkboard":
            board = {"style": "chalkboard", "title": _text(rng), "formula": _text(rng), "meaning": _text(rng)}
        elif pick == "drills":
            board["drills"] = [{"word": _text(rng), "tail": _text(rng), "atLine": rng.randint(0, 11),
                                **({"answerLine": rng.randint(0, 11), "mode": "quiz"} if rng.random() < 0.4 else {})}
                               for _ in range(rng.randint(0, 11))]
        elif pick == "kaiwa":
            board["kaiwa"] = [{"text": _text(rng)} for _ in range(rng.randint(0, 6))]
        elif pick == "cards":
            board["style"] = "cards"
            board["rows"] = [{"jp": _text(rng), "vi": _text(rng), "atLine": rng.randint(0, 11)}
                             for _ in range(rng.randint(0, 11))]
        elif pick == "email":
            board["email"] = {"subject": _text(rng), "body": [{"text": _text(rng)} for _ in range(rng.randint(0, 6))]}
        if rng.random() < 0.5 and board:
            board["title"] = _text(rng)
        if pick != "none" or rng.random() < 0.5:
            sc["board"] = board
    else:
        sc["template"] = rng.choice(["dialogue", "practice", "title", "chart", "examples"])
        if rng.random() < 0.5:
            sc["options"] = _items(rng, rng.randint(0, 5))
        if rng.random() < 0.5:
            sc["think"] = rng.randint(0, 9)
            sc["delay"] = rng.randint(0, 3)
    if rng.random() < 0.2:
        sc["accent"] = True
        sc["accent_at"] = round(rng.uniform(0.0, 3.0), 3)
    return sc


def _fuzz_cases(rng: random.Random) -> list[dict[str, Any]]:
    cases: list[dict[str, Any]] = []
    for n in range(FUZZ_SCENES):
        sc = _scene(rng)
        for aspect in ASPECTS:
            cases.append({"id": f"fuzz:{n}:{aspect}", "fn": "solve_scene", "args": [sc], "kwargs": {"aspect": aspect}})
    for n in range(120):
        text = _text(rng) if rng.random() < 0.7 else "".join(rng.choice("ab 漢字{かな}ｱ😀\t") for _ in range(rng.randint(0, 40)))
        cases.append({"id": f"fuzz:est:{n}", "fn": "estimate_text_height",
                      "args": [text, round(rng.uniform(1.0, 80.0), 2), round(rng.uniform(0.0, 1400.0), 2)],
                      "kwargs": {"force_furigana": rng.choice([None, True, False])}})
    for n in range(60):
        cases.append({"id": f"fuzz:strip:{n}", "fn": "strip_markup", "args": [_text(rng)]})
        cases.append({"id": f"fuzz:units:{n}", "fn": "visual_char_units", "args": [_text(rng)]})
        cases.append({"id": f"fuzz:furi:{n}", "fn": "has_furigana", "args": [_text(rng)]})
        cases.append({"id": f"fuzz:slices:{n}", "fn": "_allocate_cue_slices",
                      "args": [rng.randint(-2, 40), rng.randint(-2, 50), rng.randint(0, 7)]})
    return cases


def _hand_and_const() -> dict[str, Any]:
    return {
        "SAFE_16X9": ls.SAFE_16X9, "VN_BOARD_16X9": ls.VN_BOARD_16X9, "SHORTS_SAFE_9X16": ls.SHORTS_SAFE_9X16,
        "VN_BOARD_9X16": ls.VN_BOARD_9X16, "LINE_HEIGHT_PLAIN": ls.LINE_HEIGHT_PLAIN,
        "LINE_HEIGHT_FURIGANA": ls.LINE_HEIGHT_FURIGANA, "FONT_SCALE_STEPS": list(ls.FONT_SCALE_STEPS),
        "RUBY_RE": ls.RUBY_RE.pattern, "TAG_RE": ls.TAG_RE.pattern,
    }


def _check_finite(value: Any, where: str) -> None:
    if isinstance(value, float) and not math.isfinite(value):
        raise SystemExit(f"{where}: golden chứa số không hữu hạn (Rust không đọc được NaN/Infinity)")
    if isinstance(value, dict):
        for v in value.values():
            _check_finite(v, where)
    elif isinstance(value, list):
        for v in value:
            _check_finite(v, where)


def build() -> dict[Path, bytes]:
    rng = random.Random(f"{SEED}:layout")
    cases = _load_hand_cases() + _harvest_real() + _fuzz_cases(rng)
    results = [_run(c) for c in cases]
    ids = [c["id"] for c in results]
    dup = sorted({i for i in ids if ids.count(i) > 1})
    if dup:
        raise SystemExit(f"id ca trùng: {dup[:5]}")
    for c in results:
        _check_finite(c, c["id"])
    header = {
        "generator": "tools/gen_vislib_layout_golden.py",
        "source_sha256": {SOURCE: core._sha(OPENCUT / "scripts" / "vislib" / SOURCE)},
        "seed": SEED,
        "constants": _hand_and_const(),
    }
    return {EXPECTED: core._dump({**header, "cases": results})}


def main(argv: list[str]) -> int:
    if hasattr(sys.stdout, "reconfigure"):  # console Windows (cp1252) không in được tiếng Việt
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")
        sys.stderr.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="chỉ so với golden đã commit, không ghi")
    args = parser.parse_args(argv)
    files = build()
    drift: list[str] = []
    for path, data in files.items():
        rel = path.relative_to(REPO).as_posix()
        if args.check:
            old = path.read_bytes().replace(b"\r\n", b"\n") if path.is_file() else b""
            if old != data:
                print(f"LỆCH {rel}", file=sys.stderr)
                drift.append(rel)
            continue
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(data)
        n_cases = len(json.loads(data.decode("utf-8"))["cases"])
        print(f"OK {rel}: {n_cases} ca")
    if drift:
        print("LỆCH golden layout_solver. Chạy `python tools/gen_vislib_layout_golden.py` rồi commit.", file=sys.stderr)
        return 1
    print("OK: golden khớp." if args.check else "Đã ghi golden.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
