#!/usr/bin/env python3
"""Sinh golden cho test parity gate Director (Rust so với Python).

Chạy gate Python `apps/opencut/pipeline/2_gate_director.py` trên từng ca trong
`crates/izumi-gate/tests/parity/<ca>/storyboard.json` (bản sao tạm, gate Python ghi thư mục `build/`)
rồi ghi kết quả vào `crates/izumi-gate/tests/parity/python_golden.json`.

Cần Python có `pydantic` (như gate gốc). Chỉ dùng thư viện chuẩn cho phần còn lại.
Chạy lại khi thêm ca mới hoặc khi luật gate Python đổi, rồi xem diff golden trong PR.

    python tools/gen_gate_parity_golden.py
"""
from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
PARITY = REPO / "crates" / "izumi-gate" / "tests" / "parity"
GATE = REPO / "apps" / "opencut" / "pipeline" / "2_gate_director.py"


def run_python_gate(case_dir: Path) -> dict[str, object]:
    with tempfile.TemporaryDirectory() as tmp:
        lesson = Path(tmp) / "lesson"
        shutil.copytree(case_dir, lesson)
        proc = subprocess.run(
            [sys.executable, "-I", str(GATE), str(lesson / "storyboard.json")],
            cwd=REPO / "apps" / "opencut",
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
        )
    errors = [ln[4:] for ln in proc.stderr.splitlines() if ln.startswith("  - ")]
    return {"ok": proc.returncode == 0, "errors": errors}


def main() -> int:
    golden: dict[str, object] = {}
    for case_dir in sorted(p for p in PARITY.iterdir() if p.is_dir()):
        golden[case_dir.name] = run_python_gate(case_dir)
    out = PARITY / "python_golden.json"
    out.write_text(json.dumps(golden, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {out.relative_to(REPO)} ({len(golden)} cases)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
