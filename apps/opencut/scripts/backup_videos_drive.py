#!/usr/bin/env python3
"""Backup video thành phẩm (`*.final.mp4`) lên Google Drive theo từng giáo trình và phân loại Long / Short.

Mặc định dùng thư mục Drive `youtube` (`1J9YwznWigSZeSr0MB71R_JxvvTrGSyKl`):
  <youtube_root>/<Giao_Trinh>/<Long|Short>/<file>.mp4

Quy tắc phân loại giáo trình:
  - `try-n2-*` -> `tryn2`
  - `minna-*`, `*minna*` -> `MINNA`
  - `biz-*` -> `THUONG-MAI`
  - Khác -> `KHAC`

Cách dùng:
  python scripts/backup_videos_drive.py                       # backup tất cả lessons/*.final.mp4
  python scripts/backup_videos_drive.py lessons/try-n2-66-70  # backup riêng 1 bài (bắt buộc trước khi đăng YT/FB)
"""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import shutil
import subprocess
import sys
import time
from typing import Any

REPO = Path(__file__).resolve().parent.parent
LESSONS_DIR = REPO / "lessons"
DEFAULT_YOUTUBE_DRIVE_ID = "1J9YwznWigSZeSr0MB71R_JxvvTrGSyKl"


def _gdrive_cmd() -> list[str]:
    exe = shutil.which("gdrive") or shutil.which("gdrive.exe") or shutil.which("gdrive.cmd")
    if exe:
        return ["cmd", "/c", exe] if exe.lower().endswith((".cmd", ".bat")) else [exe]
    fallback = Path.home() / ".gemini" / "config" / "plugins" / "gdrive" / "skills" / "gdrive" / "scripts" / "gdrive.cmd"
    if fallback.is_file():
        return ["cmd", "/c", str(fallback)]
    return ["gdrive"]


def _run_gdrive(args: list[str], *, retries: int = 5) -> str:
    delay = 5.0
    base_cmd = _gdrive_cmd()
    for attempt in range(retries):
        proc = subprocess.run([*base_cmd, *args], capture_output=True, text=True, encoding="utf-8", errors="replace")
        if proc.returncode == 0:
            return proc.stdout
        err = (proc.stderr or proc.stdout).lower()
        if ("403" in err or "ratelimit" in err or "quota" in err or "503" in err or "500" in err) and attempt < retries - 1:
            time.sleep(delay)
            delay = min(60.0, delay * 2)
            continue
        raise RuntimeError(f"gdrive {' '.join(args)} failed (exit {proc.returncode}): {proc.stderr or proc.stdout}")
    raise RuntimeError("gdrive retry exhausted")


def _drive_ls(folder_id: str) -> list[dict[str, Any]]:
    out = _run_gdrive(["readonly", "ls", folder_id, "--max", "500", "--json"])
    return json.loads(out) if out.strip() else []


def _is_folder(item: dict[str, Any]) -> bool:
    mt = str(item.get("mimeType") or item.get("type") or "").lower()
    return "folder" in mt


def _ensure_folder(parent_id: str, name: str, cache: dict[tuple[str, str], str]) -> str:
    key = (parent_id, name)
    if key in cache:
        return cache[key]
    for item in _drive_ls(parent_id):
        if item.get("name") == name and _is_folder(item):
            cache[key] = item["id"]
            return item["id"]
    _run_gdrive(["mutate", "mkdir", name, "--parent", parent_id])
    for item in _drive_ls(parent_id):
        if item.get("name") == name and _is_folder(item):
            cache[key] = item["id"]
            return item["id"]
    raise RuntimeError(f"Created folder '{name}' under {parent_id} but could not resolve its ID")


def detect_course(lesson_name: str) -> str:
    low = lesson_name.lower()
    if low.startswith("try-n2-") or low.startswith("tryn2"):
        return "tryn2"
    if "minna" in low:
        return "MINNA"
    if low.startswith("biz-"):
        return "THUONG-MAI"
    return "KHAC"


def detect_kind(filename: str) -> str:
    return "Short" if ".short" in filename.lower() else "Long"


def collect_videos(target: Path | None) -> list[tuple[str, Path]]:
    roots = [target.resolve()] if target else sorted(p for p in LESSONS_DIR.iterdir() if p.is_dir())
    items: list[tuple[str, Path]] = []
    for ldir in roots:
        for mp4 in sorted(ldir.glob("*.final.mp4")):
            if mp4.is_file():
                items.append((ldir.name, mp4))
    return items


def backup_videos(target: Path | None = None, *, root_id: str = DEFAULT_YOUTUBE_DRIVE_ID, dry_run: bool = False) -> tuple[int, int, int]:
    videos = collect_videos(target)
    if not videos:
        print("[backup_videos_drive] Không tìm thấy file *.final.mp4 nào.")
        return 0, 0, 0

    folder_cache: dict[tuple[str, str], str] = {}
    remote_files_cache: dict[str, set[str]] = {}
    uploaded = 0
    skipped = 0
    failed = 0

    for lesson_name, mp4 in videos:
        course = detect_course(lesson_name)
        kind = detect_kind(mp4.name)
        size_mb = mp4.stat().st_size / (1024 * 1024)
        if dry_run:
            print(f"[dry-run] {mp4.name} ({size_mb:.1f} MB) -> {course}/{kind}/")
            continue

        try:
            course_id = _ensure_folder(root_id, course, folder_cache)
            kind_id = _ensure_folder(course_id, kind, folder_cache)
            if kind_id not in remote_files_cache:
                remote_files_cache[kind_id] = {
                    it["name"] for it in _drive_ls(kind_id) if not _is_folder(it)
                }
            if mp4.name in remote_files_cache[kind_id]:
                print(f"[skip] {course}/{kind}/{mp4.name} (đã có trên Drive)")
                skipped += 1
                continue

            print(f"[upload] {course}/{kind}/{mp4.name} ({size_mb:.1f} MB)...", flush=True)
            _run_gdrive(["mutate", "upload", str(mp4), "--parent", kind_id])
            remote_files_cache[kind_id].add(mp4.name)
            uploaded += 1
            time.sleep(1.0)
        except Exception as exc:
            print(f"[FAIL] {course}/{kind}/{mp4.name}: {exc}", file=sys.stderr, flush=True)
            failed += 1

    print(f"[backup_videos_drive] xong: uploaded={uploaded}, skipped={skipped}, failed={failed}")
    return uploaded, skipped, failed


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("lesson_dir", nargs="?", type=Path, help="Đường dẫn 1 bài (bỏ trống để backup tất cả)")
    parser.add_argument("--drive-root", default=DEFAULT_YOUTUBE_DRIVE_ID)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)

    _, _, failed = backup_videos(args.lesson_dir, root_id=args.drive_root, dry_run=args.dry_run)
    return 1 if failed > 0 else 0


if __name__ == "__main__":
    raise SystemExit(main())
