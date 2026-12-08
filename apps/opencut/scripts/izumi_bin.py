#!/usr/bin/env python3
"""Tìm và gọi binary Rust `izumi` cho các script còn bằng Python.

  python scripts/izumi_bin.py media mix lesson.mp4 --out out.mp4

Thứ tự: IZUMI_BIN, IZUMI_RUST_BIN, bản mới dựng nhất trong target/{release,debug}, rồi `izumi` trên PATH.
Gọi với cwd = apps/opencut để `izumi media` tìm thấy assets/.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]
EXE = "izumi.exe" if os.name == "nt" else "izumi"


def find() -> str:
    for key in ("IZUMI_BIN", "IZUMI_RUST_BIN"):
        if os.environ.get(key):
            return os.environ[key]
    # Lấy bản mới nhất: một bản release cũ có thể chưa có lệnh con đang gọi.
    built = [p for profile in ("release", "debug") if (p := ROOT / "target" / profile / EXE).is_file()]
    if built:
        return str(max(built, key=lambda p: p.stat().st_mtime))
    # Không lấy hub\izumi.cmd (CLI Python) khi nó nằm trên PATH.
    return shutil.which(EXE) or EXE


def command(*args: str) -> list[str]:
    return [find(), *args]


def main(argv: list[str] | None = None) -> int:
    cmd = command(*(sys.argv[1:] if argv is None else argv))
    try:
        return subprocess.run(cmd, check=False).returncode
    except FileNotFoundError:
        print(f"không tìm thấy '{cmd[0]}': chạy `cargo build --release -p izumi-cli` hoặc đặt IZUMI_BIN", file=sys.stderr)
        return 127


if __name__ == "__main__":
    raise SystemExit(main())
