#!/usr/bin/env python3
"""Sinh `schemas/layout_report.schema.json` — schema của `layout_report.json` (DOM audit, Chặng 5.6).

Nguồn định nghĩa là dict `SCHEMA` trong file này, đối chiếu với kiểu Rust
`crates/izumi-pipeline/src/layout_report.rs` (`LayoutReport`) và báo cáo thật do
`lesson.ts check --audit-mode` sinh (`crates/izumi-pipeline/tests/fixtures/layout/`).
Không sửa file JSON bằng tay; sửa ở đây rồi chạy lại.

    python tools/gen_layout_report_schema.py          # ghi schemas/layout_report.schema.json
    python tools/gen_layout_report_schema.py --check  # CI: báo lỗi nếu file đã commit lệch
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / "schemas" / "layout_report.schema.json"

_INT = {"type": "integer", "minimum": 0}
_RECT = {
    "type": "object",
    "required": ["x", "y", "w", "h"],
    "properties": {k: {"type": "number"} for k in ("x", "y", "w", "h")},
}

SCHEMA = {
    "$schema": "https://json-schema.org/draft/2020-12/schema",
    "title": "LayoutReport",
    "description": "Báo cáo DOM audit (version 1) do lesson.ts check --audit-mode ghi ra.",
    "type": "object",
    "required": ["version", "visuals", "aspect", "viewport", "summary"],
    "properties": {
        "version": {"const": 1},
        "visuals": {"type": "string"},
        "aspect": {"enum": ["16:9", "9:16"]},
        "viewport": {
            "type": "object",
            "required": ["width", "height"],
            "properties": {"width": _INT, "height": _INT},
        },
        "safe_zone": {"type": "object"},
        "summary": {
            "type": "object",
            "required": [
                "ok",
                "total_scenes",
                "passed_scenes",
                "error_count",
                "warning_count",
                "duration_ms",
            ],
            "properties": {
                "ok": {"type": "boolean"},
                "total_scenes": _INT,
                "passed_scenes": _INT,
                "error_count": _INT,
                "warning_count": _INT,
                "duration_ms": _INT,
            },
        },
        "scenes": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["scene_index", "template", "cue", "frame", "ok"],
                "properties": {
                    "scene_index": _INT,
                    "template": {"type": "string"},
                    "cue": _INT,
                    "frame": _INT,
                    "ok": {"type": "boolean"},
                    "violations": {
                        "type": "array",
                        "items": {
                            "type": "object",
                            "required": ["code", "severity", "element_id", "message"],
                            "properties": {
                                "code": {"type": "string"},
                                "severity": {"enum": ["error", "warning"]},
                                "element_id": {"type": "string"},
                                "message": {"type": "string"},
                                "rect": _RECT,
                            },
                        },
                    },
                },
            },
        },
    },
}


def render() -> str:
    return json.dumps(SCHEMA, ensure_ascii=False, indent=2, sort_keys=True) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="không ghi; thoát 1 nếu file lệch")
    args = parser.parse_args()
    text = render()
    if args.check:
        committed = OUT.read_text(encoding="utf-8") if OUT.exists() else ""
        if committed != text:
            print(f"{OUT.relative_to(REPO)} lệch định nghĩa trong gen_layout_report_schema.py; chạy lại không --check", file=sys.stderr)
            return 1
        print("layout_report.schema.json: khớp")
        return 0
    OUT.write_text(text, encoding="utf-8")
    print(f"ghi {OUT.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
