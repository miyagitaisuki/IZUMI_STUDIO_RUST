"""`izumi repos`: trạng thái git của mọi repo trong hệ sinh thái (như `gita`, `mani`, `meta`).

Chỉ đọc: nhánh, số file sửa, ahead/behind so với upstream, commit cuối. `pull` chỉ chạy `--ff-only`
trên repo sạch, không bao giờ merge hay rebase thay người dùng.
"""
from __future__ import annotations

import subprocess
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from .registry import Registry, Repo


def _git(path: Path, *args: str, timeout: float = 30) -> tuple[int, str]:
    try:
        done = subprocess.run(["git", "-C", str(path), *args], capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=timeout)
    except (OSError, subprocess.TimeoutExpired) as e:
        return 1, str(e)
    return done.returncode, (done.stdout if done.returncode == 0 else done.stderr).strip()


def status_one(repo: Repo, fetch: bool = False) -> dict:
    row: dict = {"key": repo.key, "title": repo.title, "path": str(repo.path) if repo.path else None}
    if repo.path is None or not (repo.path / ".git").exists():
        row["state"] = "missing" if repo.path is None else "not_git"
        return row
    if fetch:
        _git(repo.path, "fetch", "--quiet", timeout=120)
    _, branch = _git(repo.path, "rev-parse", "--abbrev-ref", "HEAD")
    _, porcelain = _git(repo.path, "status", "--porcelain")
    dirty = [ln for ln in porcelain.splitlines() if ln.strip()]
    code, counts = _git(repo.path, "rev-list", "--left-right", "--count", "@{upstream}...HEAD")
    behind = ahead = None
    if code == 0 and counts:
        b, a = counts.split()
        behind, ahead = int(b), int(a)
    _, last = _git(repo.path, "log", "-1", "--format=%h|%cs|%s")
    h, date, subject = (last.split("|", 2) + ["", "", ""])[:3]
    row.update({
        "state": "dirty" if dirty else "clean", "branch": branch, "changed": len(dirty),
        "ahead": ahead, "behind": behind, "upstream": code == 0,
        "last_commit": {"hash": h, "date": date, "subject": subject},
    })
    return row


def status_all(reg: Registry, fetch: bool = False) -> list[dict]:
    repos = reg.git_repos()
    with ThreadPoolExecutor(max_workers=max(1, len(repos))) as pool:
        return list(pool.map(lambda r: status_one(r, fetch), repos))


def pull_all(reg: Registry) -> list[dict]:
    out = []
    for row in status_all(reg, fetch=True):
        if row["state"] != "clean":
            out.append({"key": row["key"], "ok": False, "detail": f"bỏ qua ({row['state']})"})
            continue
        if not row.get("behind"):
            out.append({"key": row["key"], "ok": True, "detail": "đã mới nhất"})
            continue
        code, msg = _git(Path(row["path"]), "pull", "--ff-only", timeout=180)
        out.append({"key": row["key"], "ok": code == 0, "detail": msg.splitlines()[-1] if msg else ""})
    return out
