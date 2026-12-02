#!/usr/bin/env python3
"""Đồng bộ khóa trạng thái `handoff.json` giữa Drive `05_BAI-MOI/[<Ten_Sach>/]<Ma_Bai>/` và `apps/opencut/lessons/<Ma_Bai>/`.

Hỗ trợ cả cấu trúc 2 cấp theo đầu sách (`05_BAI-MOI/<Ten_Sach>/<Ma_Bai>/`) lẫn cấu trúc phẳng 1 cấp
(`05_BAI-MOI/<Ma_Bai>/`), bỏ qua các thư mục bắt đầu bằng `_` (như `_archive_factory`).
Chỉ dùng thư viện chuẩn Python + CLI `gdrive`. Không tạo pipeline render mới:
mọi bước build vẫn chạy qua `pipeline/2_gate_director.py`, `3_gate_coder.py`, `2b_gen_assets.py`, `4_build.py`.
"""
from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
from pathlib import Path
import shutil
import subprocess
import sys
import time
from typing import Any

REPO = Path(__file__).resolve().parents[2]
LESSONS_DIR = REPO / "apps" / "opencut" / "lessons"
DEFAULT_BAI_MOI_ID = "1COkDnL_obTYQDgguuIGoPrupQK7Fdxa_"
VALID_STATUSES = ("TODO", "READY_FOR_CODER", "READY_FOR_GATE", "IN_LOCAL_BUILD", "DONE", "NEEDS_CLOUD_FIX")
MAX_LOCAL_FIX_ROUNDS = 2
LESSON_MARKERS = ("handoff.json", "project.yaml", "storyboard.json")
# Bản đang được duyệt/dựng, ghi kèm mỗi sự kiện của nhật ký để biết duyệt đúng bản nào.
TRACKED_FILES = ("y-tuong.md", "storyboard.json", "make_visuals.py")
APPROVAL_STEPS = ("y-tuong", "kich-ban", "video", "dang-bai")


def _gdrive_cmd() -> list[str]:
    exe = shutil.which("gdrive") or shutil.which("gdrive.exe") or shutil.which("gdrive.cmd")
    if exe:
        return ["cmd", "/c", exe] if exe.lower().endswith((".cmd", ".bat")) else [exe]
    fallback = Path.home() / ".gemini" / "config" / "plugins" / "gdrive" / "skills" / "gdrive" / "scripts" / "gdrive.cmd"
    if fallback.is_file():
        return ["cmd", "/c", str(fallback)]
    return ["gdrive"]


def _run_gdrive(args: list[str], *, retries: int = 4) -> str:
    delay = 5.0
    base_cmd = _gdrive_cmd()
    for attempt in range(retries):
        proc = subprocess.run([*base_cmd, *args], capture_output=True, text=True, encoding="utf-8", errors="replace")
        if proc.returncode == 0:
            return proc.stdout
        err = (proc.stderr or proc.stdout).lower()
        if ("403" in err or "ratelimit" in err or "quota" in err) and attempt < retries - 1:
            time.sleep(delay)
            delay *= 2
            continue
        raise RuntimeError(f"gdrive {' '.join(args)} failed (exit {proc.returncode}): {proc.stderr or proc.stdout}")
    raise RuntimeError("gdrive retry exhausted")


def _drive_ls(folder_id: str) -> list[dict[str, Any]]:
    out = _run_gdrive(["readonly", "ls", folder_id, "--max", "200", "--json"])
    return json.loads(out) if out.strip() else []


def _drive_download(file_id: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    _run_gdrive(["readonly", "download", file_id, "-o", str(dest)])


def _drive_upsert(local_path: Path, parent_id: str, existing_id: str | None = None) -> None:
    if existing_id:
        _run_gdrive(["mutate", "update", existing_id, str(local_path)])
    else:
        _run_gdrive(["mutate", "upload", str(local_path), "--parent", parent_id])


def _is_folder(item: dict[str, Any]) -> bool:
    mt = str(item.get("mimeType") or item.get("type") or "").lower()
    return "folder" in mt


def _has_lesson_marker(items: list[dict[str, Any]]) -> bool:
    return any(not _is_folder(it) and it.get("name") in LESSON_MARKERS for it in items)


def _iter_lesson_folders(bai_moi_id: str):
    """Yield (folder_item, book_name, prefetched_children) cho cả bài cấp 1 và cấp 2 theo đầu sách."""
    for item in _drive_ls(bai_moi_id):
        name = item.get("name", "")
        if not name or name.startswith("_") or not _is_folder(item):
            continue
        children = _drive_ls(item["id"])
        if _has_lesson_marker(children):
            yield item, None, children
        else:
            for sub in children:
                sub_name = sub.get("name", "")
                if not sub_name or sub_name.startswith("_") or not _is_folder(sub):
                    continue
                yield sub, name, None


def _find_lesson_folder(lesson_id: str, bai_moi_id: str) -> dict[str, Any]:
    for folder, _, _ in _iter_lesson_folders(bai_moi_id):
        if folder.get("name") == lesson_id:
            return folder
    raise FileNotFoundError(f"Lesson folder '{lesson_id}' not found in Drive 05_BAI-MOI ({bai_moi_id})")


def _read_remote_handoff(
    folder_id: str, items: list[dict[str, Any]] | None = None
) -> tuple[dict[str, Any] | None, str | None]:
    for item in items if items is not None else _drive_ls(folder_id):
        if item.get("name") == "handoff.json":
            tmp = Path.home() / ".cache" / f"handoff_{folder_id}.json"
            _drive_download(item["id"], tmp)
            data = json.loads(tmp.read_text(encoding="utf-8-sig"))
            tmp.unlink(missing_ok=True)
            return data, item["id"]
    return None, None


def _file_hashes(local_lesson: Path) -> dict[str, str]:
    out = {}
    for name in TRACKED_FILES:
        fp = local_lesson / name
        if fp.is_file():
            out[name] = hashlib.sha256(fp.read_bytes()).hexdigest()[:16]
    return out


def record_event(handoff: dict[str, Any], local_lesson: Path, action: str, *, prev_status: str | None,
                 by: str, note: str = "") -> dict[str, Any]:
    """Ghi một dòng vào `history` của handoff.json (chỉ thêm, không sửa dòng cũ): ai, làm gì, lúc nào, trên bản nào."""
    event = {
        "at": dt.datetime.now(dt.timezone.utc).isoformat(timespec="seconds"),
        "by": by,
        "action": action,
        "from": prev_status,
        "to": handoff.get("status"),
        "files": _file_hashes(local_lesson),
    }
    if note:
        event["note"] = note
    history = handoff.get("history")
    if not isinstance(history, list):
        history = []
    history.append(event)
    handoff["history"] = history
    return event


class HandoffConflictError(RuntimeError):
    """Raised when Drive handoff.json rev changed between read and write."""


def _write_handoff(
    local_lesson: Path,
    folder_id: str,
    handoff: dict[str, Any],
    file_id: str | None,
    *,
    expected_rev: int | None = None,
    force: bool = False,
) -> Path:
    if expected_rev is not None and not force:
        latest, latest_id = _read_remote_handoff(folder_id)
        remote_rev = int((latest or {}).get("rev") or 0)
        if remote_rev != expected_rev:
            raise HandoffConflictError(
                f"{handoff.get('lesson_id', folder_id)}: handoff.json conflict "
                f"(expected rev={expected_rev}, remote rev={remote_rev} by {(latest or {}).get('updated_by')!r})"
            )
        if latest_id and not file_id:
            file_id = latest_id
    base_rev = expected_rev if expected_rev is not None else int(handoff.get("rev") or 0)
    handoff["rev"] = base_rev + 1
    handoff["updated_at"] = dt.datetime.now(dt.timezone.utc).isoformat()
    local_file = local_lesson / "handoff.json"
    local_lesson.mkdir(parents=True, exist_ok=True)
    local_file.write_text(json.dumps(handoff, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    _drive_upsert(local_file, folder_id, file_id)
    return local_file


def _download_folder_recursive(folder_id: str, dest_dir: Path) -> list[Path]:
    downloaded: list[Path] = []
    for item in _drive_ls(folder_id):
        name = item.get("name", "")
        if not name:
            continue
        if _is_folder(item):
            if name == "_archive_factory":
                continue
            downloaded.extend(_download_folder_recursive(item["id"], dest_dir / name))
        else:
            mt = str(item.get("mimeType") or "").lower()
            out = dest_dir / name
            if mt == "application/vnd.google-apps.document":
                if not out.suffix:
                    out = out.with_suffix(".txt")
                out.parent.mkdir(parents=True, exist_ok=True)
                _run_gdrive(["readonly", "export", item["id"], str(out), "--format", "txt"])
                downloaded.append(out)
            elif mt.startswith("application/vnd.google-apps."):
                continue
            else:
                _drive_download(item["id"], out)
                downloaded.append(out)
    return downloaded


def cmd_scan(bai_moi_id: str) -> int:
    results = []
    for folder, book, children in _iter_lesson_folders(bai_moi_id):
        ho, _ = _read_remote_handoff(folder["id"], children)
        results.append({
            "lesson_id": folder["name"],
            "book": book,
            "folder_id": folder["id"],
            "status": (ho or {}).get("status", "NO_HANDOFF"),
            "local_fix_rounds": (ho or {}).get("local_fix_rounds", 0),
        })
    print(json.dumps(results, ensure_ascii=False, indent=2))
    return 0


def cmd_pull(lesson_id: str, bai_moi_id: str, *, force: bool = False) -> int:
    folder = _find_lesson_folder(lesson_id, bai_moi_id)
    ho, ho_id = _read_remote_handoff(folder["id"])
    if not ho or ho.get("status") != "READY_FOR_GATE":
        raise RuntimeError(f"{lesson_id}: handoff.json status is {(ho or {}).get('status')!r}, expected 'READY_FOR_GATE'")
    expected_rev = int(ho.get("rev") or 0)
    dest = LESSONS_DIR / lesson_id
    files = _download_folder_recursive(folder["id"], dest)
    prev = ho.get("status")
    ho["status"] = "IN_LOCAL_BUILD"
    ho.setdefault("local_fix_rounds", 0)
    ho["updated_by"] = "izumi-local"
    record_event(ho, dest, "pull", prev_status=prev, by="izumi-local", note=f"{len(files)} file")
    _write_handoff(dest, folder["id"], ho, ho_id, expected_rev=expected_rev, force=force)
    print(f"[drive_handoff] pulled {len(files)} file(s) to {dest}; status -> IN_LOCAL_BUILD")
    return 0


def cmd_push_fix(lesson_id: str, rel_files: list[str], bai_moi_id: str, *, force: bool = False) -> int:
    """Chống Split-Brain: copy ngược file đã sửa lên Drive trước khi đổi trạng thái."""
    folder = _find_lesson_folder(lesson_id, bai_moi_id)
    ho, ho_id = _read_remote_handoff(folder["id"])
    expected_rev = int((ho or {}).get("rev") or 0)
    ho = ho or {"lesson_id": lesson_id, "status": "IN_LOCAL_BUILD", "local_fix_rounds": 0}
    rounds = int(ho.get("local_fix_rounds", 0)) + 1
    if rounds > MAX_LOCAL_FIX_ROUNDS:
        print(
            f"[drive_handoff] local_fix_rounds={rounds} > {MAX_LOCAL_FIX_ROUNDS}: "
            "run `fail` to upload loi-gate.md and set NEEDS_CLOUD_FIX.",
            file=sys.stderr,
        )
        return 2
    local_dir = LESSONS_DIR / lesson_id
    remote_items = {it["name"]: it["id"] for it in _drive_ls(folder["id"])}
    for rel in rel_files:
        fp = local_dir / rel
        if not fp.is_file():
            raise FileNotFoundError(f"Missing local fixed file: {fp}")
        _drive_upsert(fp, folder["id"], remote_items.get(fp.name))
    ho["local_fix_rounds"] = rounds
    ho["updated_by"] = "izumi-local"
    record_event(ho, local_dir, "push-fix", prev_status=ho.get("status"), by="izumi-local",
                 note=f"vòng {rounds}: {', '.join(rel_files)}")
    _write_handoff(local_dir, folder["id"], ho, ho_id, expected_rev=expected_rev, force=force)
    print(f"[drive_handoff] pushed {len(rel_files)} fix(es) to Drive; local_fix_rounds={rounds}")
    return 0


def cmd_fail(lesson_id: str, reason_file: Path, bai_moi_id: str, *, force: bool = False) -> int:
    folder = _find_lesson_folder(lesson_id, bai_moi_id)
    ho, ho_id = _read_remote_handoff(folder["id"])
    expected_rev = int((ho or {}).get("rev") or 0)
    ho = ho or {"lesson_id": lesson_id}
    remote_items = {it["name"]: it["id"] for it in _drive_ls(folder["id"])}
    _drive_upsert(reason_file, folder["id"], remote_items.get("loi-gate.md"))
    prev = ho.get("status")
    ho["status"] = "NEEDS_CLOUD_FIX"
    ho["updated_by"] = "izumi-local"
    record_event(ho, LESSONS_DIR / lesson_id, "fail", prev_status=prev, by="izumi-local", note=reason_file.name)
    _write_handoff(LESSONS_DIR / lesson_id, folder["id"], ho, ho_id, expected_rev=expected_rev, force=force)
    print(f"[drive_handoff] uploaded loi-gate.md; {lesson_id} status -> NEEDS_CLOUD_FIX")
    return 0


def cmd_done(lesson_id: str, bai_moi_id: str, *, force: bool = False) -> int:
    folder = _find_lesson_folder(lesson_id, bai_moi_id)
    ho, ho_id = _read_remote_handoff(folder["id"])
    expected_rev = int((ho or {}).get("rev") or 0)
    ho = ho or {"lesson_id": lesson_id}
    prev = ho.get("status")
    ho["status"] = "DONE"
    ho["updated_by"] = "izumi-local"
    record_event(ho, LESSONS_DIR / lesson_id, "done", prev_status=prev, by="izumi-local")
    _write_handoff(LESSONS_DIR / lesson_id, folder["id"], ho, ho_id, expected_rev=expected_rev, force=force)
    print(f"[drive_handoff] {lesson_id} status -> DONE")
    return 0


def cmd_approve(lesson_id: str, step: str, by: str, note: str, bai_moi_id: str, *, force: bool = False) -> int:
    """Ghi lượt duyệt của người (ý tưởng, kịch bản, video, đăng bài) vào nhật ký; không đổi trạng thái."""
    if step not in APPROVAL_STEPS:
        raise ValueError(f"step phải là một trong {APPROVAL_STEPS}")
    folder = _find_lesson_folder(lesson_id, bai_moi_id)
    ho, ho_id = _read_remote_handoff(folder["id"])
    expected_rev = int((ho or {}).get("rev") or 0)
    ho = ho or {"lesson_id": lesson_id}
    ho["updated_by"] = by
    record_event(ho, LESSONS_DIR / lesson_id, f"approve:{step}", prev_status=ho.get("status"), by=by, note=note)
    _write_handoff(LESSONS_DIR / lesson_id, folder["id"], ho, ho_id, expected_rev=expected_rev, force=force)
    print(f"[drive_handoff] {lesson_id}: {by} duyệt {step}")
    return 0


def cmd_log(lesson_id: str) -> int:
    """In nhật ký từ handoff.json bản cục bộ (không gọi Drive)."""
    fp = LESSONS_DIR / lesson_id / "handoff.json"
    if not fp.is_file():
        print(f"[drive_handoff] chưa có {fp}", file=sys.stderr)
        return 1
    for ev in json.loads(fp.read_text(encoding="utf-8-sig")).get("history") or []:
        files = " ".join(f"{k}={v}" for k, v in (ev.get("files") or {}).items())
        print(f"{ev.get('at')}  {ev.get('by'):<12} {ev.get('action'):<18} {ev.get('from')} -> {ev.get('to')}  "
              f"{ev.get('note', '')}  {files}".rstrip())
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bai-moi-id", default=DEFAULT_BAI_MOI_ID)
    parser.add_argument("--force", action="store_true", help="Bỏ qua kiểm tra xung đột rev")
    sub = parser.add_subparsers(dest="cmd", required=True)
    sub.add_parser("scan")
    p_pull = sub.add_parser("pull")
    p_pull.add_argument("lesson_id")
    p_fix = sub.add_parser("push-fix")
    p_fix.add_argument("lesson_id")
    p_fix.add_argument("files", nargs="+")
    p_fail = sub.add_parser("fail")
    p_fail.add_argument("lesson_id")
    p_fail.add_argument("--reason", type=Path, required=True)
    p_done = sub.add_parser("done")
    p_done.add_argument("lesson_id")
    p_ok = sub.add_parser("approve", help="ghi lượt duyệt của thầy vào nhật ký (không đổi trạng thái)")
    p_ok.add_argument("lesson_id")
    p_ok.add_argument("--step", required=True, choices=APPROVAL_STEPS)
    p_ok.add_argument("--by", default="thay")
    p_ok.add_argument("--note", default="")
    p_log = sub.add_parser("log", help="in nhật ký duyệt/đổi trạng thái của bài (bản cục bộ)")
    p_log.add_argument("lesson_id")

    args = parser.parse_args(argv)
    if args.cmd == "scan":
        return cmd_scan(args.bai_moi_id)
    if args.cmd == "pull":
        return cmd_pull(args.lesson_id, args.bai_moi_id, force=args.force)
    if args.cmd == "push-fix":
        return cmd_push_fix(args.lesson_id, args.files, args.bai_moi_id, force=args.force)
    if args.cmd == "fail":
        return cmd_fail(args.lesson_id, args.reason, args.bai_moi_id, force=args.force)
    if args.cmd == "approve":
        return cmd_approve(args.lesson_id, args.step, args.by, args.note, args.bai_moi_id, force=args.force)
    if args.cmd == "log":
        return cmd_log(args.lesson_id)
    if args.cmd == "done":
        return cmd_done(args.lesson_id, args.bai_moi_id, force=args.force)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
