#!/usr/bin/env python3
"""Chạy kiểm ghi/phát lại `visuals.ops.json` trên kho bài thật (Chặng 4 · 4.2). Chỉ đọc kho bài, không ghi vào đó.

    python tools/record_vislib_ops.py <thư_mục_lessons> --out <thư_mục_báo_cáo>

Với mỗi bài có `make_visuals.py`: chạy `vislib_ops.check_lesson` trên bản sao (ghi STRICT, phát lại, so byte).
Phân loại: OK (ba bước khớp byte, ops đầy đủ), RAISED (script tự lỗi, lỗi đã được ghi và phát lại đúng),
LECH (không khớp byte hoặc ops không đầy đủ), NO_SCRIPT (không có make_visuals.py).
Ghi `report.json`, `report.md` và, với bài OK, `<bài>/<bài>.visuals.ops.json` vào `--out`.
Không sửa bài nguồn; không tự sửa bài lỗi (chỉ báo cáo). Chỉ dùng thư viện chuẩn (quy tắc 6 trong CLAUDE.md).
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import vislib_ops  # noqa: E402

SKIP_PREFIX = ("_", ".")
SKIP_NAMES = {"backup", "demo-visuals"}


def _sha(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _lesson_dirs(root: Path) -> list[Path]:
    dirs = sorted(p for p in root.iterdir() if p.is_dir() and not p.name.startswith(SKIP_PREFIX) and p.name not in SKIP_NAMES)
    return dirs


def _classify(src: Path, res: dict) -> str:
    if res["ok"]:
        return "RAISED" if res["raised"] else "OK"
    return "LECH"


def _matches_old(src: Path, outputs: dict[str, str]) -> dict[str, bool]:
    """So đầu ra mới với file đang có trong bài nguồn (cùng tên). True khi giống byte."""
    out: dict[str, bool] = {}
    for name, sha in outputs.items():
        old = src / name
        out[name] = old.is_file() and _sha(old) == sha
    return out


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("lessons", type=Path, help="thư mục chứa các bài (vd. apps/opencut/lessons cũ)")
    parser.add_argument("--out", type=Path, required=True, help="nơi ghi báo cáo và ops (không ghi vào bài nguồn)")
    args = parser.parse_args(argv)

    root = args.lessons.resolve()
    if not root.is_dir():
        print(f"không thấy thư mục bài: {root}", file=sys.stderr)
        return 2
    out = args.out.resolve()
    if root == out or root in out.parents:
        print("--out không được nằm trong kho bài nguồn", file=sys.stderr)
        return 2
    out.mkdir(parents=True, exist_ok=True)

    rows: list[dict] = []
    with tempfile.TemporaryDirectory(prefix="vislib-survey-") as tmp:
        for src in _lesson_dirs(root):
            if not (src / "make_visuals.py").is_file():
                rows.append({"lesson": src.name, "status": "NO_SCRIPT"})
                print(f"NO_SCRIPT {src.name}")
                continue
            res = vislib_ops.check_lesson(src, Path(tmp) / src.name)
            status = _classify(src, res)
            row = {
                "lesson": src.name,
                "status": status,
                "plain_rc": res["plain_rc"],
                "rec_rc": res["rec_rc"],
                "ops": res["ops"],
                "raised": res["raised"],
                "outputs": sorted(res["outputs"]),
                "matches_old_file": _matches_old(src, res["outputs"]),
                "problems": res["problems"],
                "stderr_tail": res["stderr_tail"],
            }
            rows.append(row)
            if status in ("OK", "RAISED"):
                dest = out / src.name
                dest.mkdir(parents=True, exist_ok=True)
                shutil.copy2(res["ops_path"], dest / f"{src.name}.visuals.ops.json")
            print(f"{status} {src.name}: ops {res['ops']}" + (f" | {res['problems'][0]}" if res["problems"] else ""))

    counts: dict[str, int] = {}
    for r in rows:
        counts[r["status"]] = counts.get(r["status"], 0) + 1
    summary = {"lessons_root": str(root), "total": len(rows), "counts": counts, "rows": rows}
    (out / "report.json").write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")

    lines = [f"# Khảo sát ghi ops ({len(rows)} thư mục)", "", "| Trạng thái | Số |", "|---|---|"]
    lines += [f"| {k} | {v} |" for k, v in sorted(counts.items())]
    lines += ["", "| Bài | Trạng thái | ops | Lỗi/ghi chú |", "|---|---|---|---|"]
    for r in rows:
        note = (r.get("problems") or [""])[0] if r["status"] != "NO_SCRIPT" else ""
        if r.get("raised"):
            note = f"script lỗi {r['raised']} (đã ghi & phát lại)"
        lines.append(f"| {r['lesson']} | {r['status']} | {r.get('ops', '')} | {note} |")
    (out / "report.md").write_text("\n".join(lines) + "\n", encoding="utf-8")

    print("tổng:", counts)
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
