#!/usr/bin/env python3
"""Sinh golden khóa cache bước tts (Chặng 3 · 3.2) từ `apps/opencut/scripts/tts_cache_key.py`.

    python tools/gen_tts_key_golden.py           # ghi fixture + expected/key.json
    python tools/gen_tts_key_golden.py --check   # không ghi; exit 1 nếu fixture đã commit lệch Python hiện tại

Mỗi ca gồm `body.json` (thân POST /api/v1/dialogue đúng như opencut_ptc.py dựng), `readings.json`
(`readings` và `aivis_dict` như GET /api/v1/readings trả về) và `expected/key.json`.
Rust (`crates/izumi-pipeline/tests/tts_key_parity.rs`) phải tính đúng khóa này. Không sửa golden tay.
Chỉ dùng thư viện chuẩn.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
KEY_PY = REPO / "apps" / "opencut" / "scripts" / "tts_cache_key.py"
CASES_DIR = REPO / "crates" / "izumi-pipeline" / "tests" / "parity_tts"

_OPTIONS = {"srt": True, "slow": False, "worksheet": False, "format": "mp3"}
_TIMING = {"same_speaker_gap_ms": 1300, "turn_gap_ms": 1800}


def _body(script: str, **extra) -> dict:
    body = {"title": "hoi_thoai", "filename": "1-02", "script": script, "options": dict(_OPTIONS)}
    body["timing"] = dict(_TIMING)
    body.update(extra)
    return body


CASES: dict[str, dict] = {
    "basic": {
        "body": _body("[1] こんにちは\n"),
        "readings": {"readings": {"日本": "にほん"}, "aivis_dict": []},
    },
    "roles": {
        "body": _body("[1] こんにちは\n[2] はい\n", roles={"1": {"name": "Giáo viên"}, "2": {"name": "Học viên"}}),
        "readings": {"readings": {"日本": "にほん"}, "aivis_dict": []},
    },
    "level_no_timing": {
        "body": {
            "title": "bai-2",
            "filename": "bai-2",
            "script": "[1] いい天気ですね。\n",
            "options": {**_OPTIONS, "level": "N3"},
        },
        "readings": {"readings": {}, "aivis_dict": []},
    },
    "readings_changed": {
        "body": _body("[1] こんにちは\n"),
        "readings": {"readings": {"日本": "にほん", "生": "せい"}, "aivis_dict": []},
    },
    "aivis_dict_present": {
        "body": _body("[1] こんにちは\n"),
        "readings": {
            "readings": {"日本": "にほん"},
            "aivis_dict": [{"word": "日本", "reading": "ニホン", "accent": 0}],
        },
    },
    "quotes_and_spaces": {
        "body": _body("[1] \"いい\"　と\tいう \\ 意味です。\n", filename="1-03"),
        "readings": {"readings": {"家": "いえ"}, "aivis_dict": []},
    },
}


def _load_key_module():
    spec = importlib.util.spec_from_file_location("tts_cache_key", KEY_PY)
    assert spec and spec.loader
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def _generate(out_root: Path, keymod) -> dict[str, str]:
    """Ghi (hoặc dựng trong thư mục tạm) các fixture; trả về {đường dẫn tương đối: nội dung}."""
    produced: dict[str, str] = {}
    for name, case in CASES.items():
        case_dir = out_root / name
        (case_dir / "expected").mkdir(parents=True, exist_ok=True)
        body_text = json.dumps(case["body"], ensure_ascii=False, indent=2) + "\n"
        readings_text = json.dumps(case["readings"], ensure_ascii=False, indent=2) + "\n"
        key = keymod.tts_key(case["body"], case["readings"]["readings"], case["readings"]["aivis_dict"])
        key_text = json.dumps({"key": key}, indent=2) + "\n"
        files = {
            "body.json": body_text,
            "readings.json": readings_text,
            "expected/key.json": key_text,
        }
        for rel, text in files.items():
            (case_dir / rel).write_text(text, encoding="utf-8", newline="\n")
            produced[f"{name}/{rel}"] = text
    return produced


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="so với fixture đã commit, không ghi file")
    args = parser.parse_args(argv)
    keymod = _load_key_module()

    if not args.check:
        CASES_DIR.mkdir(parents=True, exist_ok=True)
        import shutil

        for stale in CASES_DIR.iterdir():
            if stale.is_dir() and stale.name not in CASES:
                shutil.rmtree(stale)
        _generate(CASES_DIR, keymod)
        print(f"[gen_tts_key_golden] đã ghi {len(CASES)} ca vào {CASES_DIR}")
        return 0

    with tempfile.TemporaryDirectory() as tmp:
        produced = _generate(Path(tmp), keymod)
    drift = []
    for rel, text in produced.items():
        committed = CASES_DIR / rel
        if not committed.is_file() or committed.read_text(encoding="utf-8") != text:
            drift.append(rel)
    if drift:
        print("[gen_tts_key_golden] LỆCH golden (chạy không --check để sinh lại):", file=sys.stderr)
        for rel in drift:
            print(f"  - {rel}", file=sys.stderr)
        return 1
    print(f"[gen_tts_key_golden] khớp: {len(CASES)} ca")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
