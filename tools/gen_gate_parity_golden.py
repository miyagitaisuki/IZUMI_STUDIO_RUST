#!/usr/bin/env python3
"""Sinh golden cho test parity gate Director (Rust so với Python).

Chạy gate Python `apps/opencut/pipeline/2_gate_director.py` trên từng ca trong
`crates/izumi-gate/tests/parity/<ca>/storyboard.json` (bản sao tạm, gate Python ghi thư mục `build/`)
rồi ghi kết quả vào `crates/izumi-gate/tests/parity/python_golden.json`.

Ngoài ra xuất các hằng số của gate Python (danh sách component, overlay bị cấm, khoá thời gian cấm, vai cảnh,
bảng cấp độ JLPT, regex `source`...) vào `python_constants.json`; test trong `storyboard.rs` so chúng với hằng
số Rust chép tay để bắt trôi lệch khi một bên đổi mà bên kia chưa đổi.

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


_CONSTANTS_CODE = r"""
import importlib.util, json, sys, typing
sys.path.insert(0, ".")
spec = importlib.util.spec_from_file_location("gate_director", "pipeline/2_gate_director.py")
mod = importlib.util.module_from_spec(spec)
sys.modules["gate_director"] = mod
spec.loader.exec_module(mod)
from scripts.vislib import guardrails
from scripts.vislib.profiles import LEVEL_PRESETS
args = typing.get_args
print(json.dumps({
    "allowed_components": list(mod.ALLOWED_COMPONENTS),
    "component_literal": list(args(mod.ComponentName)),
    "deprecated_overlay_kinds": list(guardrails.DEPRECATED_OVERLAY_KINDS),
    "forbidden_time_keys": list(mod.FORBIDDEN_TIME_KEYS),
    "roles": list(args(mod.SceneRole)),
    "lanes": list(args(mod.LaneName)),
    "levels": list(args(mod.LevelName)),
    "aspects": list(args(mod.AspectName)),
    "vi_title_max": guardrails.VI_TITLE_MAX,
    "source_re": mod.SOURCE_RE.pattern,
    "level_presets": {
        k: {"max_chars_per_line": int(v.get("max_chars_per_line", 25)), "furigana_required": v.get("furigana") is True}
        for k, v in LEVEL_PRESETS.items()
    },
}, ensure_ascii=False, indent=2, sort_keys=True))
"""


def dump_python_constants() -> dict[str, object]:
    proc = subprocess.run(
        [sys.executable, "-I", "-c", _CONSTANTS_CODE],
        cwd=REPO / "apps" / "opencut",
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=True,
    )
    return json.loads(proc.stdout)


def main() -> int:
    golden: dict[str, object] = {}
    for case_dir in sorted(p for p in PARITY.iterdir() if p.is_dir()):
        golden[case_dir.name] = run_python_gate(case_dir)
    out = PARITY / "python_golden.json"
    out.write_text(json.dumps(golden, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(f"wrote {out.relative_to(REPO)} ({len(golden)} cases)")
    consts = PARITY / "python_constants.json"
    consts.write_text(
        json.dumps(dump_python_constants(), ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    print(f"wrote {consts.relative_to(REPO)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
