#!/usr/bin/env python3
"""Sinh golden parity cho gate Coder từ `apps/opencut/pipeline/3_gate_coder.py` (`audit_make_visuals`).

Hai golden:
  - `golden.json` (mặc định): chạy gate với `run_tsc=False`. Không phụ thuộc máy (không cần bun/tsc).
  - `golden_tsc.json` (`--tsc`): chạy gate với `run_tsc=True`, kiểm luật `tsc --noEmit` thật.
    Cần `bun install --frozen-lockfile` ở gốc repo; script dừng nếu tsc không chạy được,
    để không ghi lỗi môi trường vào golden.

Mỗi ca ghi exit_code (0 = PASS, 1 = FAIL, như main()) và số lỗi theo mã ổn định.

  python tools/gen_coder_parity_golden.py            # ghi golden.json
  python tools/gen_coder_parity_golden.py --check    # CI: đỏ nếu golden.json lệch gate Python
  python tools/gen_coder_parity_golden.py --tsc      # ghi golden_tsc.json (cần bun + node_modules)
  python tools/gen_coder_parity_golden.py --tsc --check

Không sửa golden bằng tay: sửa fixture hoặc gate Python, rồi chạy lại script này.
Chỉ dùng thư viện chuẩn (quy tắc 6). Gate Python tự cần pyyaml (đọc project.yaml).
"""
from __future__ import annotations

import argparse
import importlib.util
import json
import re
import subprocess
import sys
from pathlib import Path
from types import ModuleType

REPO = Path(__file__).resolve().parent.parent
GATE = REPO / "apps" / "opencut" / "pipeline" / "3_gate_coder.py"
INTRO = REPO / "apps" / "opencut" / "apps" / "intro"
FIXTURES = REPO / "crates" / "izumi-gate" / "tests" / "parity_coder_py"
GOLDEN = FIXTURES / "golden.json"
GOLDEN_TSC = FIXTURES / "golden_tsc.json"

# Thứ tự quan trọng: khớp mẫu đầu tiên thắng. Lỗi Python không khớp mẫu nào thì dừng hẳn,
# để không lặng lẽ bỏ sót luật mới.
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
    ("CHALK_GLYPH", re.compile(r"chalk\('write'")),
    ("HEX_COLOR", re.compile(r"hardcoded hex color")),
)


def classify(message: str) -> str:
    for code, pat in CODE_PATTERNS:
        if pat.search(message):
            return code
    raise SystemExit(
        f"Không phân loại được thông điệp lỗi của gate Python: {message!r}. "
        "Thêm mã vào CODE_PATTERNS rồi chạy lại (không bỏ qua lỗi lạ)."
    )


def load_gate() -> ModuleType:
    """Nạp 3_gate_coder.py trong tiến trình: cùng hàm `audit_make_visuals` mà CLI gọi."""
    spec = importlib.util.spec_from_file_location("gate_coder_3", GATE)
    if spec is None or spec.loader is None:
        raise SystemExit(f"Không nạp được {GATE}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def preflight_tsc(gate: ModuleType) -> None:
    """Dừng nếu `bun x tsc` không chạy được: golden tsc không được ghi khi môi trường thiếu công cụ."""
    proc = subprocess.run(
        [gate._bun_exe(), "x", "tsc", "--version"],
        cwd=str(INTRO),
        capture_output=True,
        text=True,
        check=False,
    )
    if proc.returncode != 0:
        raise SystemExit(
            "Không chạy được `bun x tsc` ở apps/opencut/apps/intro. "
            "Chạy `bun install --frozen-lockfile` ở gốc repo rồi thử lại."
        )


def run_gate(gate: ModuleType, make_visuals: Path, *, run_tsc: bool) -> tuple[int, dict[str, int]]:
    ok, errors, _stats = gate.audit_make_visuals(make_visuals, run_tsc=run_tsc)
    codes: dict[str, int] = {}
    for message in errors:
        code = classify(message)
        codes[code] = codes.get(code, 0) + 1
    return (0 if ok else 1), dict(sorted(codes.items()))


def build_golden(gate: ModuleType, *, run_tsc: bool) -> dict:
    cases: dict[str, dict] = {}
    for case_dir in sorted(p for p in FIXTURES.iterdir() if p.is_dir()):
        mv = case_dir / "make_visuals.py"
        if not mv.is_file():
            continue
        exit_code, codes = run_gate(gate, mv, run_tsc=run_tsc)
        cases[case_dir.name] = {"exit_code": exit_code, "codes": codes}
    return {
        "source": "apps/opencut/pipeline/3_gate_coder.py",
        "generator": "tools/gen_coder_parity_golden.py",
        "run_tsc": run_tsc,
        "cases": cases,
    }


def render(golden: dict) -> str:
    return json.dumps(golden, ensure_ascii=False, indent=2) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--tsc", action="store_true", help="Sinh golden_tsc.json với tsc thật (cần bun + node_modules)")
    parser.add_argument("--check", action="store_true", help="Không ghi; thoát 1 nếu golden lệch gate Python")
    args = parser.parse_args(argv)

    gate = load_gate()
    if args.tsc:
        preflight_tsc(gate)
    target = GOLDEN_TSC if args.tsc else GOLDEN
    text = render(build_golden(gate, run_tsc=args.tsc))

    if args.check:
        current = target.read_text(encoding="utf-8") if target.is_file() else ""
        if current != text:
            print(
                f"{target.relative_to(REPO)} lệch gate Python hiện tại. "
                "Chạy lại script (không --check) rồi commit.",
                file=sys.stderr,
            )
            return 1
        print(f"OK: {target.relative_to(REPO)} khớp gate Python")
        return 0

    target.write_text(text, encoding="utf-8")
    print(f"Đã ghi {target.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
