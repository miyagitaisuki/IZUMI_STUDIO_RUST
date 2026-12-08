#!/usr/bin/env python3
"""Sinh golden cho `izumi-media::mix` từ `apps/opencut/scripts/lesson_audio.py`.

Gọi thẳng `mix` của Python trong một thư mục tạm có file giả, thay `run` bằng hàm ghi lại đối số
nên không chạy ffmpeg. Đường dẫn trong golden là tương đối và dùng `/`.

    python3 tools/gen_mix_golden.py            # ghi crates/izumi-media/tests/golden/mix_args.json
    python3 tools/gen_mix_golden.py --check    # đỏ nếu file đã commit lệch Python

Không sửa tay file golden; nếu Python đổi thì sinh lại.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import os
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
SCRIPT = REPO / "apps" / "opencut" / "scripts" / "lesson_audio.py"
GOLDEN = REPO / "crates" / "izumi-media" / "tests" / "golden" / "mix_args.json"

# Nạp theo đường dẫn: tools/ chỉ được import thư viện chuẩn (quy tắc 6).
_spec = importlib.util.spec_from_file_location("lesson_audio", SCRIPT)
la = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(la)

SFX = ["pop", "click", "whoosh", "ting", "chime", "chalk", "camera_shutter", "impact_flash_hit"]
MUSIC = [
    "Sakura Girl.mp3", "liria_x.mp3", "lyria_upbeat_quiz_30s.mp3", "lyria_upbeat_school.mp3",
    "lyria_vn_school_clubroom.mp3", "lyria_vn_school_shorts_30s.mp3", "lyria_starry_night.mp3",
]

CASES: list[dict] = [
    {"name": "plain", "video": "demo.mp4"},
    {"name": "mood_long_delay", "video": "try-n2-1-8.mp4", "mood": "long", "bgm_delay_s": 6.0},
    {"name": "mood_shorts", "video": "demo.short.mp4", "mood": "shorts"},
    {"name": "mood_unknown", "video": "bai-3.mp4", "mood": "khong-co"},
    {"name": "mood_word", "video": "bai-4.mp4", "mood": "Upbeat.mp3", "music_db": -4.0, "duck_ratio": 4.0},
    {"name": "chapters", "video": "demo.mp4",
     "markers": {"markers": [{"kind": "chapter", "time": 0.2}, {"kind": "chapter", "time": 31.2509},
                             {"kind": "scene", "time": 9}, {"kind": "chapter", "at": 12}]}},
    {"name": "chalk", "video": "demo.mp4",
     "ink": {"events": [{"startSec": 1.5, "durationSec": 0.02}, {"startSec": 2.0015, "durationSec": 12},
                        {"startSec": 4, "durationSec": 0.06}, "rác"]}},
    {"name": "sfx", "video": "demo.mp4",
     "sfx": {"events": [{"startSec": 1, "kind": "whoosh"}, {"atSec": 2.5, "kind": "POP"}, {"startSec": 3},
                        {"startSec": 4, "kind": "sub_bass_drop"}, {"startSec": 5, "kind": "camera_shutter"},
                        {"startSec": 6, "kind": "lạ"}, {"startSec": -1, "kind": "pop"},
                        {"startSec": 7, "file": "extra/boom.wav"}, {"startSec": 8, "path": "extra/boom.wav"},
                        {"startSec": 9, "file": "extra/missing.wav", "kind": "pop"},
                        {"startSec": 10, "kind": "ting"}]}},
    {"name": "everything", "video": "demo.mp4", "mood": "long", "bgm_delay_s": 6.0,
     "markers": [{"kind": "chapter", "time": 10}],
     "ink": [{"startSec": 1, "durationSec": 2}],
     "sfx": [{"startSec": 2, "kind": "click"}, {"startSec": 3, "file": "extra/boom.wav"}]},
]


def build() -> dict:
    captured: list[list[str]] = []
    la.run = lambda cmd: captured.append(cmd)
    la.ffmpeg = lambda: "ffmpeg"
    previous = Path.cwd()
    with tempfile.TemporaryDirectory() as temp:
        os.chdir(temp)
        try:
            for name in SFX:
                path = Path("audio/sfx") / f"{name}.wav"
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_bytes(b"x")
            Path("audio/bgm").mkdir(parents=True)
            for name in [*MUSIC, "soft-pad.wav"]:
                (Path("audio/bgm") / name).write_bytes(b"x")
            Path("extra").mkdir()
            Path("extra/boom.wav").write_bytes(b"x")

            sfx = Path("audio/sfx")
            la.BGM = Path("audio/bgm/soft-pad.wav")
            for constant in ("CHIME", "WHOOSH", "CHALK", "POP", "CLICK", "TING"):
                setattr(la, constant, sfx / f"{constant.lower()}.wav")
            la.EXTRA_SFX_FILES = {key: sfx / f"{key}.wav" for key in la.EXTRA_SFX_FILES}

            out_cases = []
            for case in CASES:
                captured.clear()
                paths = {}
                for key in ("markers", "ink", "sfx"):
                    if key in case:
                        paths[key] = Path(f"{case['name']}.{key}.json")
                        paths[key].write_text(json.dumps(case[key], ensure_ascii=False), encoding="utf-8")
                la.mix(
                    Path(case["video"]), Path("out.mp4"), None, paths.get("markers"),
                    music_db=case.get("music_db", -7.0), duck_ratio=case.get("duck_ratio", la.DUCK_RATIO),
                    mood=case.get("mood"), ink_events=paths.get("ink"), sfx_events_path=paths.get("sfx"),
                    bgm_delay_s=case.get("bgm_delay_s", 0.0),
                )
                assert len(captured) == 1, f"{case['name']}: phải gọi ffmpeg đúng 1 lần"
                assert captured[0][:4] == ["ffmpeg", "-y", "-loglevel", "error"]
                out_cases.append({**case, "args": [a.replace("\\", "/") for a in captured[0][4:]]})
        finally:
            os.chdir(previous)
    return {"source": "apps/opencut/scripts/lesson_audio.py", "sfx_files": SFX, "music_files": MUSIC,
            "cases": out_cases}


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="không ghi; đỏ nếu golden đã commit lệch Python")
    args = ap.parse_args(argv)
    text = json.dumps(build(), ensure_ascii=False, indent=2) + "\n"
    if args.check:
        current = GOLDEN.read_text(encoding="utf-8") if GOLDEN.exists() else ""
        if current != text:
            print(f"LỆCH: {GOLDEN} không khớp lesson_audio.py; chạy lại không kèm --check", file=sys.stderr)
            return 1
        print("OK: mix golden khớp lesson_audio.py")
        return 0
    GOLDEN.parent.mkdir(parents=True, exist_ok=True)
    GOLDEN.write_text(text, encoding="utf-8", newline="\n")
    print(f"đã ghi {GOLDEN.relative_to(REPO)} ({len(CASES)} ca)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
