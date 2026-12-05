#!/usr/bin/env python3
"""Sinh kho golden ops (Chặng 4 · 4.2) cho các ca trong `tests/golden_lessons/fixtures/vislib_ops/`.

Mỗi ca là một thư mục bài (có `make_visuals.py`). Với mỗi ca, chạy 3 bước trên bản sao (xem `vislib_ops.py`),
rồi ghi:
- `<ca>/<ca>.visuals.ops.json`: ops đầu vào của 4.4;
- `<ca>/expected/*.json`: đầu ra của `make_visuals.py` thường (chuẩn để so byte).

    python tools/gen_vislib_ops_golden.py           # sinh lại golden
    python tools/gen_vislib_ops_golden.py --check   # CI: thoát 1 nếu golden đã commit lệch kết quả chạy thật

Golden do Python sinh, không sửa tay (quy tắc 13 trong CLAUDE.md). Chỉ dùng thư viện chuẩn.
"""

from __future__ import annotations

import argparse
import json
import shutil
import sys
import tempfile
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import vislib_ops  # noqa: E402


def _comparable(path: Path) -> dict:
    """Nội dung ops để so với golden. Bỏ `recorder.python` (phiên bản Python đang chạy, khác giữa Windows và CI)."""
    doc = json.loads(path.read_text(encoding="utf-8"))
    doc.get("recorder", {}).pop("python", None)
    return doc


def _first_diff(a: object, b: object, where: str = "") -> str:
    """Vị trí khác đầu tiên giữa hai giá trị JSON (để báo lỗi CI đọc được)."""
    if type(a) is not type(b):
        return f"{where or '/'}: kiểu {type(a).__name__} ≠ {type(b).__name__}"
    if isinstance(a, dict):
        for key in sorted(set(a) | set(b)):
            if key not in a or key not in b:
                return f"{where}/{key}: chỉ có ở một bên"
            if a[key] != b[key]:
                return _first_diff(a[key], b[key], f"{where}/{key}")
    elif isinstance(a, list):
        if len(a) != len(b):
            return f"{where}: độ dài {len(a)} ≠ {len(b)}"
        for i, (x, y) in enumerate(zip(a, b)):
            if x != y:
                return _first_diff(x, y, f"{where}[{i}]")
    return f"{where or '/'}: {str(a)[:120]!r} ≠ {str(b)[:120]!r}"


def _committed_ops_equal(committed: Path, fresh: Path) -> bool:
    if not committed.is_file():
        return False
    return _comparable(committed) == _comparable(fresh)


def _expected_matches(case: Path, plain_dir: Path, outputs: dict[str, str]) -> bool:
    expected = case / "expected"
    if not expected.is_dir():
        return not outputs
    have = {p.name for p in expected.iterdir() if p.is_file()}
    if have != set(outputs):
        return False
    return all(_lf(expected / name) == _lf(plain_dir / name) for name in outputs)


def _lf(path: Path) -> bytes:
    return path.read_bytes().replace(b"\r\n", b"\n")


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--check", action="store_true", help="chỉ so với golden đã commit, không ghi")
    args = parser.parse_args(argv)

    cases = sorted(p for p in vislib_ops.FIXTURES.iterdir() if p.is_dir() and (p / "make_visuals.py").is_file())
    if not cases:
        print("không có ca nào trong", vislib_ops.FIXTURES, file=sys.stderr)
        return 1
    failed: list[str] = []
    drift: list[str] = []
    with tempfile.TemporaryDirectory(prefix="vislib-ops-") as tmp:
        for case in cases:
            res = vislib_ops.check_lesson(case, Path(tmp) / case.name)
            if not res["ok"]:
                failed.append(case.name)
                print(f"LỖI {case.name}: " + " | ".join(res["problems"]), file=sys.stderr)
                continue
            fresh_ops = Path(res["ops_path"])
            target_ops = case / f"{case.name}.visuals.ops.json"
            plain_dir = Path(res["plain_dir"])
            if args.check:
                if not _committed_ops_equal(target_ops, fresh_ops):
                    why = _first_diff(_comparable(target_ops), _comparable(fresh_ops)) if target_ops.is_file() else "thiếu file golden"
                    print(f"LỆCH ops {case.name}: {why}", file=sys.stderr)
                    fresh_doc = _comparable(fresh_ops)
                    tail = [(o.get("id"), o.get("kind"), o.get("fn"), o.get("raises")) for o in fresh_doc["ops"][-3:]]
                    print(f"  chạy thường rc={res['plain_rc']} ghi rc={res['rec_rc']} raised={fresh_doc.get('raised')} "
                          f"complete={fresh_doc.get('complete')} issues={fresh_doc.get('issues')}", file=sys.stderr)
                    print(f"  3 op cuối (id, kind, fn, raises): {tail}", file=sys.stderr)
                    print(f"  stderr: {res['stderr_tail']!r}", file=sys.stderr)
                    drift.append(case.name)
                elif not _expected_matches(case, plain_dir, res["outputs"]):
                    print(f"LỆCH expected {case.name}: đầu ra {sorted(res['outputs'])} khác golden", file=sys.stderr)
                    drift.append(case.name)
                continue
            shutil.copy2(fresh_ops, target_ops)
            expected = case / "expected"
            if expected.exists():
                shutil.rmtree(expected)
            if res["outputs"]:
                expected.mkdir()
                for name in res["outputs"]:
                    shutil.copy2(plain_dir / name, expected / name)
            print(f"OK {case.name}: {res['ops']} op, đầu ra {len(res['outputs'])} file")

    if failed:
        print(f"{len(failed)} ca không khớp byte: {', '.join(failed)}", file=sys.stderr)
        return 1
    if drift:
        print("LỆCH golden: " + ", ".join(drift) + ". Chạy `python tools/gen_vislib_ops_golden.py` rồi commit.",
              file=sys.stderr)
        return 1
    print("OK: golden khớp." if args.check else "Đã ghi golden.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
