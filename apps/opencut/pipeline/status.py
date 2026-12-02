#!/usr/bin/env python3
"""Trạng thái bài và vai làm tiếp (`pipeline/status.py`).

Đọc các file đã có trong `lessons/<ten>/` để in: bước nào xong, bước hiện tại, vai phụ trách
(DIRECTOR / CODER) và lệnh tiếp theo. Không sửa gì, trừ khi có `--init`.

Các bước:
  1. y-tuong.md          DIRECTOR  ý tưởng riêng, coder không đọc
  2. build/brief.md      DIRECTOR  python pipeline/1_get_brief.py
  3. storyboard.json     DIRECTOR  kịch bản, qua python pipeline/2_gate_director.py
  4. make_visuals.py     CODER     chỉ đọc storyboard.json + build/filtered_api_docs.md, qua 3_gate_coder.py
  5. doi-chieu.md        DIRECTOR  so bản dựng với y-tuong.md

Usage:
  python pipeline/status.py lessons/<ten>
  python pipeline/status.py lessons/<ten> --init   # chép mẫu y-tuong.md nếu chưa có
  python pipeline/status.py lessons/<ten> --json
"""
from __future__ import annotations

import argparse
import importlib.util
import json
from pathlib import Path
import shutil
import sys

PIPELINE_DIR = Path(__file__).resolve().parent
TEMPLATES = PIPELINE_DIR / "templates"


def _load(name: str, filename: str):
    spec = importlib.util.spec_from_file_location(name, PIPELINE_DIR / filename)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


def _filled(path: Path, template: Path) -> bool:
    """File có và đã khác mẫu (director đã viết gì đó)."""
    if not path.exists():
        return False
    if template.exists():
        return path.read_text(encoding="utf-8").strip() != template.read_text(encoding="utf-8").strip()
    return True


def lesson_status(lesson_dir: Path) -> dict:
    d = lesson_dir
    sb = d / "storyboard.json"
    mv = d / "make_visuals.py"
    steps: list[dict] = []

    def add(key: str, role: str, ok: bool, detail: str, nxt: str) -> None:
        steps.append({"step": key, "role": role, "ok": ok, "detail": detail, "next": nxt})

    add("y-tuong", "DIRECTOR", _filled(d / "y-tuong.md", TEMPLATES / "y-tuong.md"),
        "y-tuong.md đã viết" if (d / "y-tuong.md").exists() else "chưa có y-tuong.md",
        f"python pipeline/status.py {d} --init, rồi viết {d / 'y-tuong.md'}")
    add("brief", "DIRECTOR", (d / "build" / "brief.md").exists(), "build/brief.md",
        f"python pipeline/1_get_brief.py {d}")

    gate_ok, gate_detail = False, "chưa có storyboard.json"
    if sb.exists():
        coder = _load("gate_coder", "3_gate_coder.py")
        gate_ok, reason, _ = coder.check_approved_hash(d, sb)
        gate_detail = "storyboard.json đã duyệt" if gate_ok else reason
    add("storyboard", "DIRECTOR", gate_ok, gate_detail,
        f"viết {sb}, rồi python pipeline/2_gate_director.py {sb}")

    mv_ok, mv_detail = False, "chưa có make_visuals.py"
    if mv.exists():
        coder = _load("gate_coder", "3_gate_coder.py")
        mv_ok, errors, _ = coder.audit_make_visuals(mv, require_approval=True)
        mv_detail = "qua 3_gate_coder" if mv_ok else f"{len(errors)} lỗi 3_gate_coder"
    add("make_visuals", "CODER", mv_ok, mv_detail,
        "subagent video-coder: chỉ đọc storyboard.json + build/filtered_api_docs.md, "
        f"viết {mv}, rồi python pipeline/3_gate_coder.py {mv}; dựng và render như cũ")
    add("doi-chieu", "DIRECTOR", _filled(d / "doi-chieu.md", TEMPLATES / "doi-chieu.md"),
        "doi-chieu.md", f"xem bản dựng, chép {TEMPLATES / 'doi-chieu.md'} vào {d} và ghi điểm lệch")

    current = next((s for s in steps if not s["ok"]), None)
    return {"lesson": str(d), "steps": steps, "current": current}


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("lesson_dir", help="thư mục bài, ví dụ lessons/<ten>")
    p.add_argument("--init", action="store_true", help="chép mẫu y-tuong.md nếu chưa có")
    p.add_argument("--json", action="store_true", help="in JSON")
    a = p.parse_args(argv)

    d = Path(a.lesson_dir)
    if not d.is_dir():
        print(f"[status] không thấy thư mục {d}", file=sys.stderr)
        return 1
    if a.init and not (d / "y-tuong.md").exists():
        shutil.copyfile(TEMPLATES / "y-tuong.md", d / "y-tuong.md")
        print(f"[status] đã tạo {d / 'y-tuong.md'} từ mẫu")

    st = lesson_status(d)
    if a.json:
        print(json.dumps(st, ensure_ascii=False, indent=1))
        return 0
    for s in st["steps"]:
        print(f"{'✔' if s['ok'] else '✘'} {s['step']:<13} {s['role']:<9} {s['detail']}")
    cur = st["current"]
    if cur:
        print(f"→ Tiếp theo: {cur['role']} — {cur['next']}")
    else:
        print("→ Xong cả 5 bước.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
