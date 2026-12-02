"""`izumi lessons`: vòng đời thư mục `lessons/` của OpenCut (22 GB, ngoài git).

Mỗi bài giữ lại: file nguồn (kịch bản, json, py...), bản `*.final.mp4` (video dài và Short), thumbnail, giọng (textts/).
Chuyển sang kho lưu trữ: mp4 trung gian (render nền, intro/outro, bản nháp) và thư mục xem thử (`_preview`, `preview*`,
`_frames`, `_check`, `_prev*`), chỉ với bài đã xong (có `*.final.mp4`) và bản final cũ hơn `--days` ngày.

Không bao giờ xóa: `archive --apply` chuyển file sang kho (giữ đường dẫn tương đối) và ghi `archive.json` trong kho;
`restore <bài>` chuyển ngược lại. Không có `--apply` thì chỉ báo cáo.
"""
from __future__ import annotations

import json
import os
import re
import shutil
import time
from pathlib import Path

from .registry import Registry

PREVIEW_DIRS = ("_preview", "preview", "_frames", "_check", "_prev")
MANIFEST = "archive.json"


def lessons_dir(reg: Registry, override: str | None = None) -> Path | None:
    if override:
        return Path(override)
    repo = reg.repos.get("opencut")
    return repo.path / "lessons" if repo and repo.path else None


def _is_final(name: str) -> bool:
    return name.endswith(".final.mp4")


def _size(p: Path) -> int:
    if p.is_file():
        return p.stat().st_size
    total = 0
    for root, _dirs, files in os.walk(p):
        for f in files:
            try:
                total += (Path(root) / f).stat().st_size
            except OSError:
                pass
    return total


def plan(root: Path, *, days: float = 14.0, now: float | None = None) -> list[dict]:
    """Mỗi bài: dung lượng, có final không, đủ điều kiện lưu trữ không, danh sách mục sẽ chuyển."""
    now = now or time.time()
    rows = []
    for d in sorted(p for p in root.iterdir() if p.is_dir() and not p.name.startswith(("_", "."))):
        finals = [f for f in d.iterdir() if f.is_file() and _is_final(f.name)]
        movable: list[Path] = []
        for e in d.iterdir():
            if e.is_file() and e.suffix.lower() == ".mp4" and not _is_final(e.name):
                movable.append(e)
            elif e.is_dir() and e.name.startswith(PREVIEW_DIRS):
                movable.append(e)
        newest_final = max((f.stat().st_mtime for f in finals), default=None)
        age_days = (now - newest_final) / 86400 if newest_final else None
        if not finals:
            reason, ok = "chưa có bản final", False
        elif age_days is not None and age_days < days:
            reason, ok = f"final mới {age_days:.0f} ngày (< {days:g})", False
        elif not movable:
            reason, ok = "không còn file trung gian", False
        else:
            reason, ok = "đủ điều kiện", True
        rows.append({
            "lesson": d.name,
            "total": _size(d),
            "movable": [m.name for m in movable],
            "movable_bytes": sum(_size(m) for m in movable),
            "finals": len(finals),
            "eligible": ok,
            "reason": reason,
        })
    return rows


def _load_manifest(archive: Path) -> dict:
    f = archive / MANIFEST
    if f.is_file():
        return json.loads(f.read_text(encoding="utf-8"))
    return {"lessons": {}}


def _save_manifest(archive: Path, data: dict) -> None:
    archive.mkdir(parents=True, exist_ok=True)
    tmp = archive / (MANIFEST + ".tmp")
    tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp, archive / MANIFEST)


def archive(root: Path, dest: Path, *, days: float = 14.0, only: list[str] | None = None,
            apply: bool = False) -> list[dict]:
    """Chuyển file trung gian của bài đủ điều kiện sang `dest/<bài>/`. `apply=False`: chỉ trả kế hoạch."""
    if dest.resolve() == root.resolve() or root.resolve() in dest.resolve().parents:
        raise ValueError("kho lưu trữ phải nằm ngoài thư mục lessons")
    rows = [r for r in plan(root, days=days) if r["eligible"] and (not only or r["lesson"] in only)]
    if not apply:
        return [{**r, "action": "sẽ chuyển"} for r in rows]
    manifest = _load_manifest(dest)
    out = []
    for r in rows:
        moved = []
        for name in r["movable"]:
            src, dst = root / r["lesson"] / name, dest / r["lesson"] / name
            if dst.exists():
                continue  # đã có trong kho: không ghi đè
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.move(str(src), str(dst))
            moved.append(name)
        entry = manifest["lessons"].setdefault(r["lesson"], {"items": [], "source": str(root / r["lesson"])})
        entry["items"] = sorted(set(entry["items"]) | set(moved))
        entry["archived_at"] = time.strftime("%Y-%m-%d %H:%M:%S")
        _save_manifest(dest, manifest)  # ghi sau từng bài: dừng giữa chừng vẫn hoàn tác được
        out.append({**r, "action": "đã chuyển", "moved": moved})
    return out


def restore(dest: Path, lesson: str, *, apply: bool = False) -> dict:
    manifest = _load_manifest(dest)
    entry = manifest["lessons"].get(lesson)
    if not entry:
        raise KeyError(f"kho {dest} không có bài {lesson}")
    target = Path(entry["source"])
    back, skipped = [], []
    for name in entry["items"]:
        src, dst = dest / lesson / name, target / name
        if not src.exists() or dst.exists():
            skipped.append(name)
            continue
        if apply:
            shutil.move(str(src), str(dst))
        back.append(name)
    if apply:
        entry["items"] = [n for n in entry["items"] if n not in back]
        if not entry["items"]:
            manifest["lessons"].pop(lesson)
        _save_manifest(dest, manifest)
    return {"lesson": lesson, "to": str(target), "restored" if apply else "would_restore": back, "skipped": skipped}


def _prefix_patterns(old_root: str) -> list[tuple[re.Pattern, str]]:
    r"""Mẫu tìm thư mục gốc cũ trong văn bản JSON: dạng `D:\\AI\\OPENCUT` (JSON thoát `\`) và `D:/AI/OPENCUT`."""
    parts = _split(old_root)
    esc = [re.escape(p) for p in parts]
    out = []
    for sep_re, sep_out in ((r"\\\\", "\\\\"), (r"/", "/")):
        pat = re.compile(sep_re.join(esc) + r'(?=' + sep_re + r'|")', re.IGNORECASE)
        out.append((pat, sep_out))
    return out


def relocate(root: Path, old_root: str, new_root: str, *, backup: Path | None = None,
             apply: bool = False) -> list[dict]:
    r"""Đổi đường dẫn tuyệt đối `old_root` thành `new_root` trong mọi file .json dưới `root` (lessons/).

    Chỉ thay khi theo sau là dấu phân cách hoặc dấu ngoặc kép (không đụng `D:\AI\OPENCUT_cu`). `apply=True` chép bản
    gốc vào `backup` (giữ đường dẫn tương đối) trước khi ghi.
    """
    new_parts = _split(new_root)
    pats = _prefix_patterns(old_root)
    rows = []
    for f in sorted(root.rglob("*.json")):
        text = _read_text(f)
        if text is None:
            continue
        new_text, count = text, 0
        for pat, sep in pats:
            repl = sep.join(new_parts) if sep == "/" else "\\\\".join(new_parts)
            new_text, n = pat.subn(lambda _m, r=repl: r, new_text)
            count += n
        if not count:
            continue
        rel = f.relative_to(root)
        rows.append({"file": rel.as_posix(), "replacements": count})
        if apply:
            json.loads(new_text)  # không ghi nếu kết quả không còn là JSON hợp lệ
            if backup is not None:
                b = backup / rel
                b.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(f, b)
            f.write_text(new_text, encoding="utf-8")
    return rows


def relocate_sqlite(db: Path, old_root: str, new_root: str, *, backup: Path | None = None,
                    apply: bool = False) -> list[dict]:
    r"""Đổi `old_root` → `new_root` trong mọi ô chữ của DB SQLite (ví dụ `workspace/opencut.db` của lesson_jobs).

    Ô có thể là JSON (`D:\\AI\\OPENCUT`), đường dẫn thường (`D:\AI\OPENCUT`) hoặc dạng `/`. Cần tắt dịch vụ đang mở DB.
    `apply=True`: checkpoint WAL, chép DB vào `backup`, rồi sửa trong một giao dịch.
    """
    import sqlite3

    old_parts, new_parts = _split(old_root), _split(new_root)
    esc = [re.escape(p) for p in old_parts]
    forms = [  # (mẫu, dấu phân cách khi ghi)
        (re.compile(r"\\\\".join(esc) + r'(?=\\\\|"|$)', re.I), "\\\\"),
        (re.compile(r"\\".join(esc) + r'(?=\\(?!\\)|"|$|[^\\\w])', re.I), "\\"),
        (re.compile("/".join(esc) + r'(?=/|"|$|[^/\w])', re.I), "/"),
    ]

    def fix(text: str) -> tuple[str, int]:
        total = 0
        for pat, sep in forms:
            text, n = pat.subn(lambda _m, r=sep.join(new_parts): r, text)
            total += n
        return text, total

    con = sqlite3.connect(str(db), timeout=30.0)
    try:
        tables = [r[0] for r in con.execute("select name from sqlite_master where type='table' and name not like 'sqlite_%'")]
        changes: list[tuple[str, str, object, str]] = []  # bảng, cột, rowid, giá trị mới
        rows = []
        for t in tables:
            cols = [r[1] for r in con.execute(f'pragma table_info("{t}")')]
            count = 0
            for row in con.execute(f'select rowid, * from "{t}"'):
                rowid, values = row[0], row[1:]
                for col, val in zip(cols, values):
                    if isinstance(val, str):
                        new, n = fix(val)
                        if n:
                            changes.append((t, col, rowid, new))
                            count += n
            if count:
                rows.append({"table": t, "replacements": count})
        if apply and changes:
            con.execute("pragma wal_checkpoint(TRUNCATE)")
            if backup is not None:
                backup.mkdir(parents=True, exist_ok=True)
                shutil.copy2(db, backup / db.name)
            with con:
                for t, col, rowid, new in changes:
                    con.execute(f'update "{t}" set "{col}" = ? where rowid = ?', (new, rowid))
            con.execute("pragma wal_checkpoint(TRUNCATE)")
        return rows
    finally:
        con.close()


def _split(path: str) -> list[str]:
    return [p for p in re.split(r"[\\/]+", path.strip()) if p]


def _read_text(p: Path) -> str | None:
    try:
        return p.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None
