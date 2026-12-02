"""Sức chứa: dung lượng dữ liệu, ổ đĩa và các chỉ số tăng theo quy mô, so với ngưỡng trong docs/SCALING.md.

Giống đồng hồ nước của tòa nhà: không sửa gì, chỉ cho biết lúc nào sắp chạm mức cần nâng cấp, trước khi tràn.
Mỗi chỉ số có mức `ok`, `warn` (đã tới 80% ngưỡng) hoặc `over` (vượt ngưỡng: đến lúc sang giai đoạn tiếp theo).

Quét thư mục không đi theo symlink hay directory junction của Windows (imeji nối thư mục vào OpenCut bằng
junction; đi theo sẽ đếm trùng hoặc quét vòng), và dừng khi quá `SCAN_BUDGET_S` giây (đánh dấu `approx`).
"""
from __future__ import annotations

import os
import shutil
import stat
import time
from dataclasses import asdict, dataclass
from pathlib import Path

from .pipeline import SharedCache
from .registry import Registry

MB = 1024 * 1024
GB = 1024 * MB
SCAN_BUDGET_S = 20.0

# Ngưỡng mặc định (docs/SCALING.md, mục 5). Ghi đè trong izumi.json > "limits".
DEFAULT_LIMITS = {
    "jobs_total": 2000,       # số job trong lesson_jobs -> giai đoạn 1 (API theo lượng)
    "overview_ms": 300,       # thời gian tổng hợp dây chuyền -> giai đoạn 1
    "mcp_tools": 120,         # số công cụ MCP một phiên agent thấy -> dùng hồ sơ (--profile)
    "git_mb": 1024,           # dung lượng .git của một repo -> giai đoạn 2 (kho theo nội dung)
    "data_gb": 200,           # một thư mục dữ liệu (lessons, assets, cache) -> giai đoạn 2 (izumi gc)
    "disk_free_pct": 15,      # ổ đĩa còn trống dưới mức này -> giai đoạn 2
}

NEXT_STEP = {
    "jobs_total": "Giai đoạn 1: API tóm tắt + phân trang trong lesson_jobs (docs/SCALING.md mục 4)",
    "overview_ms": "Giai đoạn 1: API tóm tắt + phân trang trong lesson_jobs",
    "mcp_tools": "Dùng `izumi mcp --profile <tên>` cho từng loại việc",
    "git_mb": "Giai đoạn 2: chuyển file nhị phân ra kho theo nội dung, git chỉ giữ danh mục",
    "data_gb": "Giai đoạn 2: chính sách giữ lại nóng/ấm/lạnh (izumi gc)",
    "disk_free_pct": "Giai đoạn 2: dọn dữ liệu trung gian hoặc chuyển bản lạnh sang ổ khác",
}


@dataclass
class Metric:
    name: str
    label: str
    value: float | None
    limit: float
    unit: str
    level: str  # ok | warn | over | unknown
    detail: str = ""
    next_step: str = ""
    path: str | None = None
    approx: bool = False

    def to_dict(self) -> dict:
        return asdict(self)


def limits(reg: Registry) -> dict[str, float]:
    out = dict(DEFAULT_LIMITS)
    out.update({k: float(v) for k, v in (reg.config.get("limits") or {}).items() if k in DEFAULT_LIMITS})
    return out


def _level(value: float | None, limit: float, *, lower_is_bad: bool = False) -> str:
    if value is None:
        return "unknown"
    if lower_is_bad:
        return "over" if value < limit else ("warn" if value < limit * 1.25 else "ok")
    return "over" if value >= limit else ("warn" if value >= limit * 0.8 else "ok")


def _is_link(entry: os.DirEntry) -> bool:
    if entry.is_symlink():
        return True
    is_junction = getattr(entry, "is_junction", None)  # Python 3.12+
    if is_junction is not None:
        return is_junction()
    try:
        attrs = getattr(entry.stat(follow_symlinks=False), "st_file_attributes", 0)
    except OSError:
        return False
    return bool(attrs & getattr(stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400))


def dir_size(path: Path, budget_s: float = SCAN_BUDGET_S) -> tuple[int, int, bool]:
    """(số byte, số file, có phải ước lượng do hết thời gian không). Không đi theo symlink/junction."""
    total = files = 0
    deadline = time.monotonic() + budget_s
    stack = [path]
    while stack:
        if time.monotonic() > deadline:
            return total, files, True
        cur = stack.pop()
        try:
            with os.scandir(cur) as it:
                for e in it:
                    try:
                        if _is_link(e):
                            continue
                        if e.is_dir(follow_symlinks=False):
                            stack.append(Path(e.path))
                        elif e.is_file(follow_symlinks=False):
                            total += e.stat(follow_symlinks=False).st_size
                            files += 1
                    except OSError:
                        continue
        except OSError:
            continue
    return total, files, False


def _fmt(n: float, unit: str) -> str:
    if unit == "bytes":
        return f"{n / GB:.1f} GB" if n >= GB else f"{n / MB:.0f} MB"
    if unit == "%":
        return f"{n:.0f}%"
    if unit == "ms":
        return f"{n:.0f} ms"
    return f"{n:.0f}"


def data_dirs(reg: Registry) -> list[tuple[str, Path, str]]:
    """(nhãn, đường dẫn, loại) của mọi thư mục cần theo dõi: dữ liệu dịch vụ, .git từng repo, log của izumi."""
    out: list[tuple[str, Path, str]] = []
    for svc in reg.enabled():
        base = reg.repo_path(svc)
        for label, rel in (svc.data_dirs or {}).items():
            p = Path(rel).expanduser()
            if not p.is_absolute():
                if base is None:
                    continue
                p = base / p
            out.append((f"{svc.name}/{label}", p, "data"))
    for key, repo in reg.repos.items():
        if repo.path and (repo.path / ".git").is_dir():
            out.append((f"{key}/.git", repo.path / ".git", "git"))
    out.append(("izumi/state", reg.state_dir, "data"))
    return out


def scan(reg: Registry, *, budget_s: float = SCAN_BUDGET_S) -> list[Metric]:
    lim = limits(reg)
    metrics: list[Metric] = []
    devices: dict[int, Path] = {}
    for label, path, kind in data_dirs(reg):
        if not path.is_dir():
            continue
        try:
            devices.setdefault(path.stat().st_dev, path)
        except OSError:
            pass
        size, files, approx = dir_size(path, budget_s)
        key = "git_mb" if kind == "git" else "data_gb"
        limit_bytes = lim[key] * (MB if key == "git_mb" else GB)
        lvl = _level(size, limit_bytes)
        metrics.append(Metric(key, label, size, limit_bytes, "bytes", lvl,
                              f"{_fmt(size, 'bytes')} / {_fmt(limit_bytes, 'bytes')} · {files} file"
                              + (" (chưa quét hết)" if approx else ""),
                              NEXT_STEP[key] if lvl != "ok" else "", str(path), approx))
    if reg.workspace.is_dir():
        try:
            devices.setdefault(reg.workspace.stat().st_dev, reg.workspace)
        except OSError:
            pass
    for path in devices.values():
        try:
            du = shutil.disk_usage(path)
        except OSError:
            continue
        pct = 100.0 * du.free / du.total if du.total else 0.0
        lvl = _level(pct, lim["disk_free_pct"], lower_is_bad=True)
        drive = Path(path.anchor) if path.anchor else path
        metrics.append(Metric("disk_free_pct", f"ổ {drive}", round(pct, 1), lim["disk_free_pct"], "%", lvl,
                              f"còn trống {_fmt(du.free, 'bytes')} / {_fmt(du.total, 'bytes')} ({pct:.0f}%)",
                              NEXT_STEP["disk_free_pct"] if lvl != "ok" else "", str(drive)))
    return metrics


def pipeline_metrics(reg: Registry, overview: dict | None, took_ms: float | None,
                     mcp_tools: int | None = None) -> list[Metric]:
    lim = limits(reg)
    out: list[Metric] = []
    jobs = (overview or {}).get("lesson_jobs") or {}
    total = jobs.get("total") if jobs.get("available") else None
    lvl = _level(total, lim["jobs_total"])
    src = " (API tóm tắt)" if jobs.get("source") == "summary" else " (tải cả danh sách)" if total is not None else ""
    out.append(Metric("jobs_total", "Số job trong lesson_jobs", total, lim["jobs_total"], "", lvl,
                      ("lesson_jobs chưa chạy" if total is None else f"{total} / {lim['jobs_total']:.0f}{src}"),
                      NEXT_STEP["jobs_total"] if lvl in ("warn", "over") and jobs.get("source") != "summary" else ""))
    if took_ms is not None:
        lvl = _level(took_ms, lim["overview_ms"])
        out.append(Metric("overview_ms", "Thời gian tổng hợp dây chuyền", took_ms, lim["overview_ms"], "ms", lvl,
                          f"{took_ms:.0f} ms / {lim['overview_ms']:.0f} ms",
                          NEXT_STEP["overview_ms"] if lvl in ("warn", "over") else ""))
    if mcp_tools is not None:
        lvl = _level(mcp_tools, lim["mcp_tools"])
        out.append(Metric("mcp_tools", "Số công cụ MCP agent thấy", mcp_tools, lim["mcp_tools"], "", lvl,
                          f"{mcp_tools} / {lim['mcp_tools']:.0f}", NEXT_STEP["mcp_tools"] if lvl != "ok" else ""))
    return out


_SCAN_CACHE: dict[str, SharedCache] = {}


def cached_scan(reg: Registry) -> tuple[list[Metric], dict]:
    """Quét đĩa tốn thời gian khi dữ liệu lớn: giữ kết quả 10 phút, dùng chung trong cùng tiến trình."""
    key = str(reg.state_dir)
    if key not in _SCAN_CACHE:
        _SCAN_CACHE[key] = SharedCache(lambda: scan(reg), min_ttl=600.0, factor=20.0, max_ttl=3600.0)
    return _SCAN_CACHE[key].get()


def report(reg: Registry, overview: dict | None, took_ms: float | None, mcp_tools: int | None = None,
           *, fresh: bool = False) -> dict:
    if fresh:
        _SCAN_CACHE.pop(str(reg.state_dir), None)
    storage, meta = cached_scan(reg)
    metrics = pipeline_metrics(reg, overview, took_ms, mcp_tools) + storage
    worst = "over" if any(m.level == "over" for m in metrics) else (
        "warn" if any(m.level == "warn" for m in metrics) else "ok")
    return {"level": worst, "metrics": [m.to_dict() for m in metrics], "limits": limits(reg),
            "scan": meta}
