#!/usr/bin/env python3
"""Đồng bộ quy tắc từ CLAUDE.md sang AGENTS.md để mọi agent (Claude, Antigravity, Codex...) theo cùng một bộ luật.

CLAUDE.md là nguồn sự thật. Phần giữa hai dấu `BEGIN:CLAUDE-RULES` và `END:CLAUDE-RULES` trong AGENTS.md
được sinh ra từ CLAUDE.md (bỏ dòng tiêu đề), không sửa tay.

    python tools/sync_agent_rules.py           # ghi lại AGENTS.md
    python tools/sync_agent_rules.py --check   # CI: thoát 1 nếu AGENTS.md lệch CLAUDE.md

Chỉ dùng thư viện chuẩn (quy tắc 6 trong CLAUDE.md).
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "CLAUDE.md"
TARGET = ROOT / "AGENTS.md"
BEGIN = "<!-- BEGIN:CLAUDE-RULES (sinh từ CLAUDE.md bằng tools/sync_agent_rules.py, không sửa tay) -->"
END = "<!-- END:CLAUDE-RULES -->"


def rules_body(source_text: str) -> str:
    """Nội dung CLAUDE.md không kể tiêu đề `# ...` đầu tiên."""
    lines = source_text.replace("\r\n", "\n").split("\n")
    if not lines or not lines[0].startswith("# "):
        raise SystemExit("CLAUDE.md phải bắt đầu bằng một dòng tiêu đề `# ...`")
    return "\n".join(lines[1:]).strip("\n")


def render(target_text: str, body: str) -> str:
    text = target_text.replace("\r\n", "\n")
    if text.count(BEGIN) != 1 or text.count(END) != 1:
        raise SystemExit("AGENTS.md thiếu cặp dấu BEGIN:CLAUDE-RULES / END:CLAUDE-RULES (đúng một cặp)")
    head, rest = text.split(BEGIN, 1)
    _, tail = rest.split(END, 1)
    return f"{head}{BEGIN}\n\n{body}\n\n{END}{tail}"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="chỉ kiểm tra, không ghi")
    args = parser.parse_args()

    body = rules_body(SOURCE.read_text(encoding="utf-8"))
    current = TARGET.read_text(encoding="utf-8")
    expected = render(current, body)

    if current.replace("\r\n", "\n") == expected:
        print("OK: AGENTS.md khớp CLAUDE.md.")
        return 0
    if args.check:
        print("LỆCH: AGENTS.md không khớp CLAUDE.md. Chạy `python tools/sync_agent_rules.py` rồi commit.")
        return 1
    TARGET.write_text(expected, encoding="utf-8", newline="\n")
    print("Đã cập nhật AGENTS.md từ CLAUDE.md.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
