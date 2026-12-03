#!/usr/bin/env python3
"""Xuất JSON Schema của `storyboard.json` từ mô hình Pydantic của gate Python (nguồn sự thật).

Gate Python (`apps/opencut/pipeline/2_gate_director.py`, `Storyboard` / `StoryboardScene`) là nơi định nghĩa cấu
trúc `storyboard.json`. Script này xuất cấu trúc đó thành `schemas/storyboard.schema.json` để các stack khác
(Rust, TypeScript/Remotion, Drive pack cho Nagi) dùng chung một định nghĩa thay vì chép tay.

Schema chỉ diễn đạt phần CẤU TRÚC (kiểu, enum, bắt buộc, giới hạn số, `minItems`). Các luật liên trường nằm trong
`model_validator` (neo thời gian, overlay bị cấm, độ dài dòng theo cấp JLPT, furigana...) không xuất được sang JSON
Schema; phần đó vẫn do test parity giữ đồng bộ.

Lưu ý: gate Python điền sẵn `lesson_id`, `level`, `profile`, `aspect`, `lane` từ `project.yaml` hoặc tên thư mục
trước khi kiểm, nên bên dùng schema phải làm cùng bước đó (ít nhất đặt `lesson_id`) trước khi kiểm theo schema.

    python tools/gen_storyboard_schema.py          # ghi schemas/storyboard.schema.json
    python tools/gen_storyboard_schema.py --check  # CI: báo lỗi nếu file đã commit lệch mô hình Pydantic hiện tại

Cần Python có `pydantic` (như gate gốc); phần còn lại chỉ dùng thư viện chuẩn. Trường `title` (nhiễu, đổi theo phiên
bản Pydantic) bị bỏ và khoá được sắp xếp để đầu ra ổn định.
"""
from __future__ import annotations

import argparse
import json
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
OUT = REPO / "schemas" / "storyboard.schema.json"

_EXPORT_CODE = r"""
import importlib.util, json, sys
sys.path.insert(0, ".")
spec = importlib.util.spec_from_file_location("gate_director", "pipeline/2_gate_director.py")
mod = importlib.util.module_from_spec(spec)
sys.modules["gate_director"] = mod
spec.loader.exec_module(mod)


def strip_titles(node):
    if isinstance(node, dict):
        return {k: strip_titles(v) for k, v in node.items() if k != "title" or not isinstance(v, str)}
    if isinstance(node, list):
        return [strip_titles(v) for v in node]
    return node


schema = strip_titles(mod.Storyboard.model_json_schema(mode="validation"))
schema["$schema"] = "https://json-schema.org/draft/2020-12/schema"
schema["$id"] = "https://izumi-studio.local/schemas/storyboard.schema.json"
print(json.dumps(schema, ensure_ascii=False, indent=2, sort_keys=True))
"""


def export_schema() -> str:
    proc = subprocess.run(
        [sys.executable, "-I", "-c", _EXPORT_CODE],
        cwd=REPO / "apps" / "opencut",
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=True,
    )
    return proc.stdout.rstrip("\n") + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="chỉ kiểm tra, không ghi file")
    args = parser.parse_args(argv)
    fresh = export_schema()
    if args.check:
        committed = OUT.read_text(encoding="utf-8") if OUT.is_file() else ""
        if json.loads(committed or "null") != json.loads(fresh):
            print(
                f"{OUT.relative_to(REPO)} đã cũ so với mô hình Pydantic hiện tại. "
                "Chạy `python tools/gen_storyboard_schema.py`, xem diff rồi cập nhật code Rust nếu cấu trúc đổi.",
                file=sys.stderr,
            )
            return 1
        print(f"OK: {OUT.relative_to(REPO)} khớp mô hình Pydantic.")
        return 0
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(fresh, encoding="utf-8", newline="\n")
    print(f"wrote {OUT.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
