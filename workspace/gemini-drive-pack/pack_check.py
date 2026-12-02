#!/usr/bin/env python3
"""So gói Drive trên máy (`workspace/gemini-drive-pack/`) với bản thật trên Drive `IZUMI-STUDIO-GEMINI`.

    python workspace/gemini-drive-pack/pack_check.py            # hoặc: upload_pack.ps1 -Check

Mỗi file: OK (trùng md5), DIFF (khác nội dung), MISSING (chưa có trên Drive), UNVERIFIED (Drive không trả md5/size
để so). File chỉ có trên Drive được liệt kê là EXTRA (không tính lỗi). Exit 1 khi có DIFF hoặc MISSING:
chạy `build_pack.ps1` rồi `upload_pack.ps1 -Update`. Chỉ dùng thư viện chuẩn + CLI `gdrive` (như drive_handoff).
"""
from __future__ import annotations

import argparse
import hashlib
import sys
from pathlib import Path
from typing import Any

import drive_handoff

PACK = Path(__file__).resolve().parent
ROOT_ID = "1l24TWC0q-xIQ7bRejEO3pDaBRs7HsVHk"  # giống upload_pack.ps1
# Không đưa lên Drive (giống danh sách loại trừ của upload_pack.ps1).
SKIP_FILES = {"build_pack.ps1", "upload_pack.ps1", "drive_handoff.py", "pack_check.py"}
SKIP_DIRS = {"__pycache__"}


def compare(local_dir: Path, drive_id: str | None, ls=drive_handoff._drive_ls, prefix: str = "") -> list[tuple[str, str]]:
    """[(trạng thái, đường dẫn tương đối)] cho mọi file dưới `local_dir`, so với thư mục Drive `drive_id`."""
    remote: dict[str, dict[str, Any]] = {it.get("name", ""): it for it in ls(drive_id)} if drive_id else {}
    out: list[tuple[str, str]] = []
    local_names = set()
    for p in sorted(local_dir.iterdir()):
        local_names.add(p.name)
        rel = f"{prefix}{p.name}"
        if p.is_dir():
            if p.name in SKIP_DIRS or p.name.startswith("."):
                continue
            r = remote.get(p.name)
            out += compare(p, r.get("id") if r and drive_handoff._is_folder(r) else None, ls, rel + "/")
            continue
        if p.name in SKIP_FILES:
            continue
        r = remote.get(p.name)
        if r is None:
            out.append(("MISSING", rel))
            continue
        data = p.read_bytes()
        md5 = r.get("md5Checksum") or r.get("md5")
        size = r.get("size")
        if md5:
            out.append(("OK" if md5 == hashlib.md5(data).hexdigest() else "DIFF", rel))
        elif size is not None:
            out.append(("OK" if int(size) == len(data) else "DIFF", rel))
        else:
            out.append(("UNVERIFIED", rel))
    for name, r in remote.items():
        if name and name not in local_names and not drive_handoff._is_folder(r):
            out.append(("EXTRA", f"{prefix}{name}"))
    return out


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--root-id", default=ROOT_ID)
    ap.add_argument("--all", action="store_true", help="in cả file OK")
    args = ap.parse_args(argv)
    rows = compare(PACK, args.root_id)
    counts: dict[str, int] = {}
    for status, rel in rows:
        counts[status] = counts.get(status, 0) + 1
        if args.all or status != "OK":
            print(f"{status:<10} {rel}")
    print("  ".join(f"{k}={v}" for k, v in sorted(counts.items())))
    bad = counts.get("DIFF", 0) + counts.get("MISSING", 0)
    if bad:
        print("gói Drive lệch repo: chạy build_pack.ps1 rồi upload_pack.ps1 -Update", file=sys.stderr)
    return 1 if bad else 0


if __name__ == "__main__":
    raise SystemExit(main())
