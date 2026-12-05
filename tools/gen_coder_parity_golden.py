#!/usr/bin/env python3
"""Sinh golden parity cho gate Coder: chạy đúng `apps/opencut/pipeline/3_gate_coder.py` trên từng ca.

Golden (`crates/izumi-gate/tests/parity_coder_py/golden.json`) ghi, cho mỗi ca:
  - exit_code: mã thoát của gate Python (0 = PASS, 1 = FAIL; giống `main()` khi không có --hook);
  - codes: số lượng lỗi theo mã ổn định (CODER_* phía Rust sẽ so với các mã này).

Không sửa golden bằng tay: sửa fixture hoặc gate Python, rồi chạy lại script này.
  python tools/gen_coder_parity_golden.py          # ghi golden
  python tools/gen_coder_parity_golden.py --check  # CI: đỏ nếu golden đã commit lệch gate Python

Chỉ dùng thư viện chuẩn (quy tắc 6). Gate Python tự cần pyyaml (đọc project.yaml).
"""
from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
GATE = REPO / "apps" / "opencut" / "pipeline" / "3_gate_coder.py"
FIXTURES = REPO / "crates" / "izumi-gate" / "tests" / "parity_coder_py"
GOLDEN = FIXTURES / "golden.json"

# Thứ tự quan trọng: khớp mẫu đầu tiên thắng. Mỗi dòng lỗi Python phải rơi vào một mã,
# nếu không script dừng hẳn để không lặng lẽ bỏ sót luật mới.
CODE_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("FILE_NOT_FOUND", re.compile(r"^file not found")),
    ("SYNTAX", re.compile(r"SyntaxError")),
    ("DIRECTOR_REF", re.compile(r"director-only")),
    ("VISLIB_IMPORT", re.compile(r"^missing mandatory import from `scripts\.vislib`")),
    ("LESSON_INIT", re.compile(r"^missing `Lesson")),
    ("SAVE_CALL", re.compile(r"^missing `L\.save")),
    ("APPROVAL_HASH", re.compile(r"^approval gate:")),
    ("COVERAGE_COMPONENT", re.compile(r"^storyboard coverage: approved component")),
    ("COVERAGE_COUNT", re.compile(r"^storyboard coverage: found")),
    ("LANE_FACTORY", re.compile(r"forbidden when project\.yaml sets lane")),
    ("TSX_IMPORT", re.compile(r"forbidden import")),
    ("TSX_API", re.compile(r"forbidden API/pattern")),
    ("TSX_STRUCTURE", re.compile(r"must call `useVideoConfig|must include at least one `data-audit-role=")),
    ("TSX_TSC", re.compile(r"tsc --noEmit failed")),
    ("TIMING", re.compile(r"hardcoded numeric timing")),
    ("HEX_COLOR", re.compile(r"hardcoded hex color")),
)

# Dòng lỗi Python có dạng "  - <thông điệp>" sau dòng tiêu đề "[3_gate_coder] FAIL ...".
ERROR_LINE = re.compile(r"^  - (.*)$")


def classify(message: str) -> str:
    for code, pat in CODE_PATTERNS:
        if pat.search(message):
            return code
    raise SystemExit(
        f"Không phân loại được thông điệp lỗi của gate Python: {message!r}. "
        "Thêm mã vào CODE_PATTERNS rồi chạy lại (không bỏ qua lỗi lạ)."
    )


def run_gate(make_visuals: Path) -> tuple[int, dict[str, int]]:
    env = dict(os.environ, PYTHONUTF8="1")
    proc = subprocess.run(
        [sys.executable, str(GATE), str(make_visuals)],
        capture_output=True,
        text=True,
        encoding="utf-8",
        env=env,
        check=False,
    )
    codes: dict[str, int] = {}
    for line in proc.stderr.splitlines():
        m = ERROR_LINE.match(line)
        if m:
            code = classify(m.group(1))
            codes[code] = codes.get(code, 0) + 1
    return proc.returncode, dict(sorted(codes.items()))


def build_golden() -> dict:
    cases: dict[str, dict] = {}
    for case_dir in sorted(p for p in FIXTURES.iterdir() if p.is_dir()):
        mv = case_dir / "make_visuals.py"
        if not mv.is_file():
            continue
        exit_code, codes = run_gate(mv)
        cases[case_dir.name] = {"exit_code": exit_code, "codes": codes}
    return {
        "source": "apps/opencut/pipeline/3_gate_coder.py",
        "generator": "tools/gen_coder_parity_golden.py",
        "cases": cases,
    }


def render(golden: dict) -> str:
    return json.dumps(golden, ensure_ascii=False, indent=2) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="Không ghi; thoát 1 nếu golden lệch gate Python")
    args = parser.parse_args(argv)

    text = render(build_golden())
    if args.check:
        current = GOLDEN.read_text(encoding="utf-8") if GOLDEN.is_file() else ""
        if current != text:
            print(
                f"{GOLDEN.relative_to(REPO)} lệch gate Python hiện tại. "
                "Chạy `python tools/gen_coder_parity_golden.py` rồi commit.",
                file=sys.stderr,
            )
            return 1
        print(f"OK: {GOLDEN.relative_to(REPO)} khớp gate Python")
        return 0

    GOLDEN.write_text(text, encoding="utf-8")
    print(f"Đã ghi {GOLDEN.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
