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

    python tools/gen_gate_parity_golden.py          # sinh lại golden
    python tools/gen_gate_parity_golden.py --check  # CI: báo lỗi nếu golden đã commit lệch gate Python hiện tại

`--check` chỉ so phần ổn định giữa các phiên bản Pydantic: danh sách ca, kết luận đạt/trượt từng ca và các hằng số.
Nó bỏ qua nội dung câu lỗi (`errors`), vì câu chữ do Pydantic sinh và đổi theo phiên bản.
"""
from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
PARITY = REPO / "crates" / "izumi-gate" / "tests" / "parity"
GATE = REPO / "apps" / "opencut" / "pipeline" / "2_gate_director.py"
WARNING_CODE_RE = re.compile(r"\[cảnh báo\] \[(DIR_[A-Z_]+)\]")


def run_python_gate(case_dir: Path) -> dict[str, object]:
    with tempfile.TemporaryDirectory() as tmp:
        lesson = Path(tmp) / "lesson"
        shutil.copytree(case_dir, lesson)
        proc = subprocess.run(
            [sys.executable, str(GATE), str(lesson / "storyboard.json")],
            cwd=REPO / "apps" / "opencut",
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
        )
    errors = [ln[4:] for ln in proc.stderr.splitlines() if ln.startswith("  - ")]
    # Mã cảnh báo `DIR_*` (luật mềm, không chặn) in dạng `  [cảnh báo] [DIR_...] ...` khi PASS.
    warning_codes = sorted(
        m.group(1)
        for ln in proc.stdout.splitlines()
        if (m := WARNING_CODE_RE.search(ln))
    )
    return {"ok": proc.returncode == 0, "errors": errors, "warning_codes": warning_codes}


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
        [sys.executable, "-c", _CONSTANTS_CODE],
        cwd=REPO / "apps" / "opencut",
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=True,
    )
    return json.loads(proc.stdout)


def run_all_cases() -> dict[str, dict[str, object]]:
    return {
        case_dir.name: run_python_gate(case_dir)
        for case_dir in sorted(p for p in PARITY.iterdir() if p.is_dir())
    }


def check() -> int:
    """So golden và hằng số đã commit với kết quả chạy gate Python ngay lúc này."""
    committed = json.loads((PARITY / "python_golden.json").read_text(encoding="utf-8"))
    fresh = run_all_cases()
    problems: list[str] = []
    for case in sorted(set(committed) | set(fresh)):
        if case not in committed:
            problems.append(f"ca mới chưa có trong golden: {case}")
        elif case not in fresh:
            problems.append(f"golden còn ca không còn thư mục: {case}")
        elif committed[case]["ok"] != fresh[case]["ok"]:
            problems.append(
                f"{case}: golden ghi ok={committed[case]['ok']} nhưng gate Python hiện cho ok={fresh[case]['ok']}"
            )
        elif committed[case].get("warning_codes") != fresh[case]["warning_codes"]:
            problems.append(
                f"{case}: golden ghi cảnh báo {committed[case].get('warning_codes')} "
                f"nhưng gate Python hiện cho {fresh[case]['warning_codes']}"
            )
    committed_consts = json.loads((PARITY / "python_constants.json").read_text(encoding="utf-8"))
    fresh_consts = dump_python_constants()
    for key in sorted(set(committed_consts) | set(fresh_consts)):
        if committed_consts.get(key) != fresh_consts.get(key):
            problems.append(f"hằng số '{key}' đã lệch: golden={committed_consts.get(key)!r} Python={fresh_consts.get(key)!r}")
    if problems:
        print("Golden parity đã cũ so với gate Python:", file=sys.stderr)
        for line in problems:
            print(f"  - {line}", file=sys.stderr)
        print("Chạy `python tools/gen_gate_parity_golden.py`, xem diff rồi cập nhật cả code Rust nếu luật đổi.", file=sys.stderr)
        return 1
    print(f"OK: {len(fresh)} ca và {len(fresh_consts)} nhóm hằng số khớp gate Python.")
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="chỉ kiểm tra, không ghi file")
    if parser.parse_args(argv).check:
        return check()
    golden = run_all_cases()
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
