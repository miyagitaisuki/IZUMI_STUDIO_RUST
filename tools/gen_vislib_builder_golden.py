#!/usr/bin/env python3
"""Sinh golden cho `izumi-vislib::builder` (Chặng 4 · mục 4.4, PR 1) từ chính `scripts/vislib/builder.py`.

Mỗi ca là một chuỗi lời gọi `Lesson` (N, E, vn, practice, dialogue, conv, intro, outro, compile) trên một bài
dựng tạm. Đầu ra `expected` là `json.dumps(kết_quả, ensure_ascii=False, indent=2)` của Python; Rust phải
khớp từng byte (D3, LF). Lỗi Python được ghi là `{"raises": "<tên ngoại lệ>"}`.

    python tools/gen_vislib_builder_golden.py           # sinh lại golden
    python tools/gen_vislib_builder_golden.py --check   # CI: thoát 1 nếu golden lệch

Đầu vào mã hoá (JSON thuần):
- `{"$result": k}`: kết quả của lời gọi thứ k trong cùng ca;
- `{"$at": [uid, offset]}`: `L.audio.at(uid, offset)` (TimePoint);
- `{"$span": [a, b]}`: `L.audio.span(a, b)` (TimeAnchor);
- `{"$tuple": [...]}`: tuple; `{"$pairs": [[k, v], ...]}`: dict với khoá không phải chuỗi (vd int cue).
Chỉ dùng thư viện chuẩn.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import sys
import tempfile
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[1]
OPENCUT = REPO / "apps" / "opencut"
FIXTURES = REPO / "tests" / "golden_lessons" / "fixtures"
CASES_DIR = FIXTURES / "vislib_builder"
PUBLIC = FIXTURES / "vislib_core" / "_public"
CASES_FILE = CASES_DIR / "cases.json"

os.environ["IZUMI_VISLIB_PUBLIC_DIR"] = str(PUBLIC)
os.environ["IZUMI_VISLIB_LOTTIE_DIR"] = str(PUBLIC / "lottie")
os.environ.pop("IZUMI_VISLIB_SKIP_ASSET_CHECK", None)
sys.path.insert(0, str(OPENCUT))

from scripts.vislib import builder as B  # noqa: E402
from scripts.vislib.timelock import AudioManifest, Utterance  # noqa: E402

SCRIPT_6 = (
    "[1] こんにちは。 // Xin chào.\n"
    "[2] はじめまして。 // Rất vui được gặp.\n"
    "[1] 今日は天気がいいですね。 // Hôm nay trời đẹp nhỉ.\n"
    "[3] そうですね。 // Đúng vậy.\n"
    "[1] 一緒に勉強しましょう。 // Cùng học nào.\n"
    "[1] ありがとうございました。 // Cảm ơn.\n"
)


def _utterances(script_lines: list[tuple[str, str, str]]) -> list[dict[str, Any]]:
    out = []
    for i, (role, text, vi) in enumerate(script_lines):
        out.append({
            "id": f"u{i + 1:02d}", "line_id": f"L{i + 1:03d}", "cue": i, "orig_cue": i,
            "role": role, "start_s": round(i * 2.0, 3), "end_s": round(i * 2.0 + 1.8, 3),
            "text": text, "vi": vi,
        })
    return out


_SCRIPT_6_LINES = [("1", "こんにちは。", "Xin chào."), ("2", "はじめまして。", "Rất vui được gặp."),
                   ("1", "今日は天気がいいですね。", "Hôm nay trời đẹp nhỉ."), ("3", "そうですね。", "Đúng vậy."),
                   ("1", "一緒に勉強しましょう。", "Cùng học nào."), ("1", "ありがとうございました。", "Cảm ơn.")]

CASES: list[dict[str, Any]] = [
    {
        "name": "int-cues-vn",
        "script": SCRIPT_6,
        "splits": None,
        "outfit": "izumi_teacher",
        "utterances": _utterances(_SCRIPT_6_LINES),
        "calls": [
            {"m": "N", "args": [0]},
            {"m": "E", "args": [2]},
            {"m": "vn", "args": [0, 2], "kwargs": {"sprite": "explaining.png"}},
            {"m": "vn", "args": [3, 5], "kwargs": {
                "danmaku": {"$pairs": [[4, {"$tuple": ["ありがとう", "cảm ơn"]}]]},
                "bubbles": {"$pairs": [[3, {"$tuple": ["そう", "vậy"]}]]},
                "accent": "pink", "hide_sprite": False}},
            {"m": "practice", "args": [1, 1], "kwargs": {
                "question": "Chọn đáp án", "options": ["a", "b", "c"], "answer": 1,
                "explain": "giải thích", "delay": 2, "title": "Thử", "think": 4}},
            {"m": "dialogue", "args": [0, 1], "kwargs": {"background": "bg_office.webp", "title": "Hội thoại"}},
            {"m": "conv", "args": [{"template": "custom", "id": "x"}, 2, 4], "kwargs": {"hide_sprite": True}},
            {"m": "intro", "args": ["Tiêu đề", "Phụ đề", "text", "translation"]},
            {"m": "outro", "args": ["Kết", "Phụ", "text", "translation"]},
            {"m": "compile", "args": [[{"$result": 2}, {"$result": 3}, {"$result": 4}]]},
        ],
    },
    {
        "name": "audio-anchor",
        "script": SCRIPT_6,
        "splits": None,
        "outfit": "izumi_teacher",
        "utterances": _utterances(_SCRIPT_6_LINES),
        "calls": [
            {"m": "vn", "args": ["u01", "u03"], "kwargs": {
                "sprite": "explaining.png", "trigger_line_cut": {"$at": ["u02", 0.5]}}},
            {"m": "vn", "args": [], "kwargs": {
                "anchor": {"$span": ["u04", "u05"]},
                "ink": [{"text": "chữ", "anchor_ref": {"utterance_id": "u04", "offset_s": 0.2}}]}},
            {"m": "practice", "args": [], "kwargs": {"anchor": {"$span": ["u02", "u02"]},
                                                     "question": "Q", "options": ["x"], "answer": 0}},
            {"m": "conv", "args": [{"template": "custom", "id": "y"}], "kwargs": {
                "anchor": {"$span": ["u05", "u06"]}, "accent_at": {"$at": ["u05", 0.25]}}},
            {"m": "compile", "args": [[{"$result": 0}, {"$result": 1}, {"$result": 2}, {"$result": 3}]]},
        ],
    },
    {
        "name": "errors",
        "script": SCRIPT_6,
        "splits": None,
        "outfit": "izumi_teacher",
        "utterances": _utterances(_SCRIPT_6_LINES),
        "calls": [
            {"m": "N", "args": [99]},
            {"m": "E", "args": [7]},
            {"m": "vn", "args": [None]},
            {"m": "vn", "args": [5, 2]},
            {"m": "intro", "args": ["a", "b", "c", "d"], "kwargs": {"sprite": "nope.png"}},
        ],
    },
    {
        "name": "splits-no-audio",
        "script": SCRIPT_6,
        "splits": [0],
        "outfit": "izumi_teacher",
        "utterances": [],
        "calls": [
            {"m": "N", "args": [0]},
            {"m": "E", "args": [0]},
            {"m": "vn", "args": [0, 1]},
            {"m": "dialogue", "args": [2], "kwargs": {"hide_sprite": True}},
            {"m": "compile", "args": [[{"$result": 2}, {"$result": 3}]]},
        ],
    },
    {
        "name": "board-ink-compile",
        "script": SCRIPT_6,
        "splits": None,
        "outfit": "izumi_teacher",
        "utterances": _utterances(_SCRIPT_6_LINES),
        "calls": [
            {"m": "vn", "args": [0, 3], "kwargs": {
                "board": {"rows": [{"at": 1, "text": "dòng"}, {"answerAt": "u03", "text": "đáp"}],
                          "document": {"marks": [{"at": 2, "label": "mốc"}]}},
                "ink": [{"text": "ghi", "anchor_ref": {"abs_s": 1.5}}]}},
            {"m": "compile", "args": [[{"$result": 0}]], "kwargs": {"aspect": "9:16"}},
        ],
    },
]


def _decode(value: Any, lesson: Any, results: list[Any]) -> Any:
    if isinstance(value, list):
        return [_decode(x, lesson, results) for x in value]
    if isinstance(value, dict):
        if len(value) == 1:
            (key, body), = value.items()
            if key == "$result":
                return results[body]
            if key == "$at":
                return lesson.audio.at(body[0], float(body[1]))
            if key == "$span":
                return lesson.audio.span(body[0], body[1])
            if key == "$tuple":
                return tuple(_decode(x, lesson, results) for x in body)
            if key == "$pairs":
                return {_decode(k, lesson, results): _decode(v, lesson, results) for k, v in body}
        return {k: _decode(v, lesson, results) for k, v in value.items()}
    return value


def _run_case(case: dict[str, Any], work: Path) -> dict[str, Any]:
    bdir = work / case["name"]
    bdir.mkdir(parents=True)
    (bdir / f"{case['name']}.script.vi.txt").write_text(case["script"], encoding="utf-8")
    if case["splits"] is not None:
        (bdir / "splits.json").write_text(json.dumps(case["splits"]), encoding="utf-8")
    (bdir / "make_visuals.py").write_text("", encoding="utf-8")
    manifest = AudioManifest(
        [Utterance(
            id=u["id"], line_id=u["line_id"], cue=u["cue"], orig_cue=u["orig_cue"], role=u["role"],
            start_s=u["start_s"], end_s=u["end_s"], text=u["text"], vi=u["vi"],
        ) for u in case["utterances"]],
        lesson=case["name"],
        by_old={u["orig_cue"]: [u["cue"]] for u in case["utterances"]},
    )
    lesson = B.Lesson(str(bdir / "make_visuals.py"), outfit=case["outfit"], audio_manifest=manifest)
    results: list[Any] = []
    expected: list[dict[str, Any]] = []
    for call in case["calls"]:
        fn = getattr(lesson, call["m"])
        args = [_decode(a, lesson, results) for a in call.get("args", [])]
        kwargs = {k: _decode(v, lesson, results) for k, v in call.get("kwargs", {}).items()}
        try:
            res = fn(*args, **kwargs)
        except Exception as exc:  # noqa: BLE001 - ghi đúng kiểu lỗi
            results.append(None)
            expected.append({"raises": type(exc).__name__})
            continue
        results.append(res)
        expected.append({"json": json.dumps(res, ensure_ascii=False, indent=2)})
    return {**case, "expected": expected}


def generate() -> dict[str, Any]:
    work = Path(tempfile.mkdtemp(prefix="vislib_builder_"))
    try:
        cases = [_run_case(c, work) for c in CASES]
    finally:
        shutil.rmtree(work, ignore_errors=True)
    return {"schema": "izumi.vislib.builder_golden/1", "cases": cases}


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args(argv)
    doc = generate()
    text = json.dumps(doc, ensure_ascii=False, indent=2) + "\n"
    if args.check:
        if not CASES_FILE.exists() or CASES_FILE.read_text(encoding="utf-8") != text:
            print(f"lệch golden: {CASES_FILE}", file=sys.stderr)
            return 1
        print("golden builder khớp")
        return 0
    CASES_DIR.mkdir(parents=True, exist_ok=True)
    CASES_FILE.write_text(text, encoding="utf-8", newline="\n")
    print(f"ghi {CASES_FILE} ({len(doc['cases'])} ca)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
