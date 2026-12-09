#!/usr/bin/env python3
"""So sánh kế hoạch build (plan) của Rust và Python cho cùng một bài (Chặng 1 · Mục 1.6, bước chuẩn bị).

Không render, không chạy bước nào. Hai đầu vào là JSON sinh bằng:
    izumi pipeline build <bai> --plan-json --repo-dir apps/opencut > rust.json
    # đối chiếu với golden lịch sử trong tests/golden_lessons/<bai>/plan.full.json

Lưu ý: `--repo-dir` bắt buộc khi bài nằm ngoài repo này (vd `D:\\AI\\izumi-studio\\apps\\opencut\\lessons\\...`), nếu không
Rust tự suy ra `apps/opencut` từ đường dẫn bài và cwd của mọi bước lệch.

Chỉ chuẩn hoá: tiền tố UNC `\\\\?\\`, dấu phân cách, chữ hoa/thường, và tên chương trình (`python` ↔ đường dẫn tuyệt đối
tới python.exe, `bun` ↔ `bun.EXE`). KHÔNG ánh xạ thư mục gốc repo: nếu cwd khác nhau thì đó là lệch thật
(thường do chạy Python và Rust từ hai repo khác nhau).

    python tools/compare_build_plans.py rust.json python.json   # thoát 1 nếu có lệch

Chỉ dùng thư viện chuẩn (quy tắc 6 trong CLAUDE.md).
"""

from __future__ import annotations

import json
import os
import re
import sys
from pathlib import Path


def norm_path(value: object) -> str:
    text = str(value).replace("\\", "/")
    text = re.sub(r"^//\?/", "", text)
    return os.path.normpath(text).replace("\\", "/").lower()


def program_name(value: object) -> str:
    base = os.path.basename(norm_path(value))
    return base[: -len(".exe")] if base.endswith(".exe") else base


def step_issues(rust: dict, py: dict) -> list[str]:
    issues: list[str] = []
    if rust.get("label") != py.get("label"):
        issues.append(f"label: {rust.get('label')!r} | {py.get('label')!r}")
    if bool(rust.get("needs_gpu")) != bool(py.get("needs_gpu")):
        issues.append("needs_gpu")
    if norm_path(rust.get("cwd")) != norm_path(py.get("cwd")):
        issues.append(f"cwd: {rust.get('cwd')} | {py.get('cwd')}")
    rust_cmd = [str(rust.get("program", ""))] + [str(a) for a in rust.get("args", [])]
    py_cmd = py.get("cmd")
    py_cmd = py_cmd if isinstance(py_cmd, list) else str(py_cmd or "").split()
    py_cmd = [str(a) for a in py_cmd]
    if program_name(rust_cmd[0]) != program_name(py_cmd[0] if py_cmd else ""):
        issues.append(f"program: {rust_cmd[0]} | {py_cmd[0] if py_cmd else ''}")
    if [norm_path(a) for a in rust_cmd[1:]] != [norm_path(a) for a in py_cmd[1:]]:
        issues.append("args")
    return issues


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        print("Cách dùng: python tools/compare_build_plans.py <rust.json> <python.json>", file=sys.stderr)
        return 2
    rust = json.loads(Path(argv[1]).read_text(encoding="utf-8"))
    py = json.loads(Path(argv[2]).read_text(encoding="utf-8"))
    rust_steps = rust.get("steps", [])
    py_steps = py.get("steps", [])
    if len(rust_steps) != len(py_steps):
        print(f"LỆCH số bước: rust={len(rust_steps)} python={len(py_steps)}")
        return 1
    bad = 0
    for index, (r, p) in enumerate(zip(rust_steps, py_steps)):
        issues = step_issues(r, p)
        if issues:
            bad += 1
            print(f"bước {index} ({p.get('label')}): " + "; ".join(issues))
    print(f"{len(rust_steps) - bad}/{len(rust_steps)} bước khớp")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
