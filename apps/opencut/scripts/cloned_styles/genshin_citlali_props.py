#!/usr/bin/env python3
"""Sinh file inputProps.json chuẩn cho GenshinCitlaliComposition (Remotion)."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
from typing import Any

DEFAULT_FPS = 60


def sec_to_frames(seconds: float, fps: int = DEFAULT_FPS) -> int:
    return max(1, int(round(seconds * fps)))


def build_props(raw_items: list[dict[str, Any]], fps: int = DEFAULT_FPS) -> dict[str, Any]:
    """Chuyển danh sách cảnh thô sang GenshinCitlaliProps."""
    scenes: list[dict[str, Any]] = []
    for idx, item in enumerate(raw_items, start=1):
        duration_sec = float(item.get("duration_sec", 2.0))
        scenes.append(
            {
                "id": item.get("id") or f"scene_{idx:03d}",
                "role": item.get("role", "retro_window"),
                "durationInFrames": int(
                    item.get("duration_frames") or sec_to_frames(duration_sec, fps)
                ),
                "imageSrc": item.get("image_src"),
                "title": item.get("title"),
                "subtitle": item.get("subtitle"),
                "noteText": item.get("note_text"),
                "stickyNotes": item.get("sticky_notes", []),
                "irisIn": bool(item.get("iris_in", False)),
                "impactFlash": bool(item.get("impact_flash", False)),
                "speedlines": bool(item.get("speedlines", False)),
            }
        )
    return {"scenes": scenes}


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Build inputProps.json cho Remotion GenshinCitlaliComposition."
    )
    parser.add_argument("input_json", type=Path, help="File JSON danh sách cảnh đầu vào")
    parser.add_argument("output_json", type=Path, help="File inputProps.json đầu ra")
    parser.add_argument("--fps", type=int, default=DEFAULT_FPS, help="FPS mục tiêu (mặc định 60)")
    args = parser.parse_args()

    raw = json.loads(args.input_json.read_text(encoding="utf-8"))
    items = raw if isinstance(raw, list) else raw.get("scenes", [])
    props = build_props(items, fps=args.fps)

    args.output_json.parent.mkdir(parents=True, exist_ok=True)
    args.output_json.write_text(
        json.dumps(props, indent=2, ensure_ascii=False), encoding="utf-8"
    )
    print(f"Wrote {len(props['scenes'])} scenes -> {args.output_json}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
