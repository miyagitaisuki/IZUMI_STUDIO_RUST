"""Bức tranh toàn dây chuyền trong một lần gọi: hàng đợi video, việc chờ người, quota YouTube, ngân sách ảnh.

Mỗi nguồn gọi với timeout ngắn và lỗi riêng lẻ không làm hỏng cả bản tổng hợp (dịch vụ tắt chỉ hiện
`available: false`). Chỉ đọc: không submit, không duyệt, không đăng.
"""
from __future__ import annotations

import threading
import time
from collections import Counter
from typing import Any, Callable

from .health import http_json
from .registry import Registry

# Trạng thái job của lesson_jobs cần một người xử lý.
NEEDS_HUMAN = {
    "awaiting_approval": "chờ duyệt đăng (xem video rồi bấm Publish trong dashboard OpenCut)",
    "quarantine": "bị cách ly sau QC (nghe đoạn lỗi, sửa cách đọc, accept hoặc retry)",
    "failed": "lỗi (xem log, retry)",
}
ACTIVE = {"queued", "running", "queued_finish", "queued_publish", "publishing", "waiting_quota"}


def _get(url: str, timeout: float = 3.0):
    try:
        status, body = http_json("GET", url, timeout=timeout)
    except OSError as e:
        return None, str(getattr(e, "reason", e))
    if status >= 400:
        return None, f"HTTP {status}"
    return body, None


# `GET /jobs/summary` là API tóm tắt đề xuất cho OpenCut (docs/SCALING.md, giai đoạn 1). Chưa có thì lùi về
# `GET /jobs` (tải cả danh sách) và chỉ thử lại sau SUMMARY_RETRY giây, để không gọi thừa mỗi lần.
SUMMARY_RETRY = 300.0
_no_summary: dict[str, float] = {}


def _job_row(j: dict) -> dict:
    spec = j.get("spec") or {}
    return {"id": j.get("id"), "status": j.get("status"), "name": spec.get("name") or j.get("name"),
            "title": spec.get("title") or (spec.get("publish") or {}).get("title") or j.get("title"),
            "error": (j.get("error") or "")[:300], "updated": j.get("updated")}


def _from_summary(data: dict, recent: int) -> dict:
    counts = {str(k): int(v) for k, v in (data.get("counts") or {}).items()}
    attention = [dict(_job_row(j), what=NEEDS_HUMAN.get(j.get("status"), "")) for j in data.get("attention") or []
                 if isinstance(j, dict)]
    return {"total": int(data.get("total", sum(counts.values()))), "counts": counts,
            "attention": attention[:20], "recent": [_job_row(j) for j in (data.get("recent") or [])[:recent]],
            "source": "summary"}


def _from_full_list(jobs: list, recent: int) -> dict:
    counts = Counter(j.get("status", "?") for j in jobs if isinstance(j, dict))
    attention = [dict(_job_row(j), what=NEEDS_HUMAN[j["status"]]) for j in jobs
                 if isinstance(j, dict) and j.get("status") in NEEDS_HUMAN]
    return {"total": len(jobs), "counts": dict(counts), "attention": attention[:20],
            "recent": [_job_row(j) for j in jobs[:recent]], "source": "full_list"}


def lesson_jobs(reg: Registry, recent: int = 8) -> dict:
    svc = reg.services.get("lesson_jobs")
    if not svc or not svc.url or not svc.enabled:
        return {"available": False, "error": "chưa khai báo hoặc đã tắt trong izumi.json"}
    body = None
    if time.monotonic() >= _no_summary.get(svc.url, 0.0):
        data, err = _get(svc.url + "/jobs/summary")
        if isinstance(data, dict) and "counts" in data:
            body = _from_summary(data, recent)
        elif err and not err.startswith("HTTP 404"):
            return {"available": False, "error": err}
        else:
            _no_summary[svc.url] = time.monotonic() + SUMMARY_RETRY
    if body is None:
        jobs, err = _get(svc.url + "/jobs", timeout=60.0)
        if err or not isinstance(jobs, list):
            return {"available": False, "error": err or "dữ liệu lạ"}
        body = _from_full_list(jobs, recent)
    out = {"available": True, **body, "active": sum(body["counts"].get(s, 0) for s in ACTIVE),
           "dashboard": svc.url + "/dashboard"}
    quota, qerr = _get(svc.url + "/quota")
    out["youtube_quota"] = quota if isinstance(quota, dict) else {"error": qerr}
    return out


def imeji_budget(reg: Registry) -> dict:
    svc = reg.services.get("imeji")
    if not svc or not svc.url or not svc.enabled:
        return {"available": False, "error": "chưa khai báo hoặc đã tắt trong izumi.json"}
    data, err = _get(svc.url + "/v1/budget/status")
    if err or not isinstance(data, dict):
        return {"available": False, "error": err or "dữ liệu lạ"}
    keys = ("billing_month", "hard_cap_vnd", "used_vnd", "remaining_vnd", "percent_used", "blocked")
    return {"available": True, **{k: data.get(k) for k in keys}}


def textts(reg: Registry) -> dict:
    svc = reg.services.get("textts")
    if not svc or not svc.health_url or not svc.enabled:
        return {"available": False, "error": "chưa khai báo hoặc đã tắt trong izumi.json"}
    data, err = _get(svc.health_url)
    if err:
        return {"available": False, "error": err}
    return {"available": True, "health": data}


def overview(reg: Registry) -> dict:
    from concurrent.futures import ThreadPoolExecutor

    with ThreadPoolExecutor(max_workers=3) as pool:
        fj, fb, ft = pool.submit(lesson_jobs, reg), pool.submit(imeji_budget, reg), pool.submit(textts, reg)
        return {"lesson_jobs": fj.result(), "imeji_budget": fb.result(), "textts": ft.result()}


class SharedCache:
    """Kết quả dùng chung cho mọi tab dashboard và mọi lời gọi MCP.

    - Một lúc chỉ một lần tính (single-flight): 3 tab hỏi cùng lúc thì 2 tab chờ và nhận cùng kết quả.
    - Thời gian giữ tự co giãn: `ttl = max(min_ttl, factor × thời gian tính)`, tối đa `max_ttl`. Lần tính mất
      1,7 giây thì giữ 17 giây, nên dịch vụ nguồn chỉ bận khoảng 1/factor thời gian, dù có bao nhiêu tab.
    """

    def __init__(self, fn: Callable[[], Any], min_ttl: float = 4.0, factor: float = 10.0, max_ttl: float = 60.0):
        self.fn, self.min_ttl, self.factor, self.max_ttl = fn, min_ttl, factor, max_ttl
        self._lock = threading.Lock()
        self._value: Any = None
        self._at = 0.0
        self._expires = 0.0
        self._took = 0.0

    def get(self, *, force: bool = False) -> tuple[Any, dict]:
        with self._lock:
            now = time.monotonic()
            if force or self._value is None or now >= self._expires:
                t0 = time.monotonic()
                self._value = self.fn()
                self._took = time.monotonic() - t0
                self._at = time.monotonic()
                ttl = min(self.max_ttl, max(self.min_ttl, self.factor * self._took))
                self._expires = self._at + ttl
            meta = {"age_s": round(time.monotonic() - self._at, 1), "ttl_s": round(self._expires - self._at, 1),
                    "took_ms": round(self._took * 1000)}
            return self._value, meta
