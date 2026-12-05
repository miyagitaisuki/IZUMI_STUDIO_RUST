#!/usr/bin/env python3
"""Sinh golden cho `izumi-media::brand` (Chặng 2 · Mục 2.4) từ `apps/opencut/scripts/brand_intro.py`.

Gọi thẳng `concat` và `apply` của Python, nhưng thay ba thứ phụ thuộc môi trường:
  - `_has_audio` và `_duration` (ffprobe) → trả theo bảng probe giả trong script này;
  - `_ffmpeg` (ffmpeg) → ghi lại danh sách đối số thay vì chạy;
  - `ensure` → không làm gì; đường dẫn logo và intro dọc đổi thành tên tương đối.
Không chạy ffmpeg, không cần máy.

    python3 tools/gen_brand_golden.py                  # ghi crates/izumi-media/tests/golden/brand_args.json
    python3 tools/gen_brand_golden.py --check          # đỏ nếu file đã commit lệch Python

Không sửa tay file golden; nếu Python đổi thì sinh lại.
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parents[1]
SCRIPTS = REPO / "apps" / "opencut" / "scripts"
GOLDEN = REPO / "crates" / "izumi-media" / "tests" / "golden" / "brand_args.json"

# Nạp brand_intro.py theo đường dẫn (không dùng `import`): tools/ chỉ được import thư viện chuẩn
# (quy tắc 6, tools/test_architecture.py). brand_intro.py chỉ import thư viện chuẩn.
_spec = importlib.util.spec_from_file_location("brand_intro", SCRIPTS / "brand_intro.py")
bi = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(bi)

# Probe giả: tên file -> (có tiếng?, độ dài giây). Rust nhận đúng các giá trị này qua golden.
PROBES: dict[str, tuple[bool, float]] = {
    "clip_av.mp4": (True, 42.5),
    "clip_silent.mp4": (False, 12.25),
    "intro_av.mp4": (True, 6.0),
    "intro_9x16.mp4": (True, 6.0),
    "short_silent.mp4": (False, 3.0),
    "video_av.mp4": (True, 30.0),
    "video_silent.mp4": (False, 20.0),
}

CASES: list[dict] = [
    {"name": "concat_both_audio", "fn": "concat", "first": "intro_av.mp4", "second": "clip_av.mp4"},
    {"name": "concat_second_silent", "fn": "concat", "first": "intro_av.mp4", "second": "clip_silent.mp4"},
    {"name": "concat_both_silent", "fn": "concat", "first": "short_silent.mp4", "second": "clip_silent.mp4"},
    {"name": "apply_long", "fn": "apply_long", "video": "video_av.mp4"},
    {"name": "apply_short_audio", "fn": "apply_short", "video": "video_av.mp4"},
    {"name": "apply_short_silent", "fn": "apply_short", "video": "video_silent.mp4"},
]

_captured: list[list[str]] = []


def _fake_has_audio(path: Path) -> bool:
    return PROBES[path.name][0]


def _fake_duration(path: Path) -> float:
    return PROBES[path.name][1]


def _fake_ffmpeg(args: list[str]) -> None:
    _captured.append(list(args))


def _install_fakes() -> None:
    bi._has_audio = _fake_has_audio
    bi._duration = _fake_duration
    bi._ffmpeg = _fake_ffmpeg
    bi.ensure = lambda force=False: {}  # noqa: ARG005
    # Đường dẫn logo và intro dọc: tên tương đối, để golden không phụ thuộc máy.
    bi.CORNER = Path("corner.png")
    bi.INTRO_9x16 = Path("intro_9x16.mp4")


def build() -> dict:
    _install_fakes()
    out_cases = []
    for case in CASES:
        _captured.clear()
        if case["fn"] == "concat":
            bi.concat(Path(case["first"]), Path(case["second"]), Path("out.mp4"))
        elif case["fn"] == "apply_long":
            bi.apply(Path(case["video"]), Path("out.mp4"), short=False)
        elif case["fn"] == "apply_short":
            bi.apply(Path(case["video"]), Path("out.mp4"), short=True)
        else:  # pragma: no cover - bảng CASES là cố định
            raise ValueError(case["fn"])
        assert len(_captured) == 1, f"{case['name']}: phải gọi ffmpeg đúng 1 lần"
        entry = dict(case)
        entry["args"] = _captured[0]
        out_cases.append(entry)
    return {
        "source": "apps/opencut/scripts/brand_intro.py",
        "probes": {k: {"has_audio": v[0], "duration_s": v[1]} for k, v in PROBES.items()},
        "cases": out_cases,
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--check", action="store_true", help="không ghi; đỏ nếu golden đã commit lệch Python")
    args = ap.parse_args(argv)
    text = json.dumps(build(), ensure_ascii=False, indent=2) + "\n"
    if args.check:
        current = GOLDEN.read_text(encoding="utf-8") if GOLDEN.exists() else ""
        if current != text:
            print(f"LỆCH: {GOLDEN} không khớp brand_intro.py; chạy lại không kèm --check", file=sys.stderr)
            return 1
        print("OK: brand golden khớp brand_intro.py")
        return 0
    GOLDEN.parent.mkdir(parents=True, exist_ok=True)
    GOLDEN.write_text(text, encoding="utf-8")
    print(f"đã ghi {GOLDEN.relative_to(REPO)} ({len(CASES)} ca)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
