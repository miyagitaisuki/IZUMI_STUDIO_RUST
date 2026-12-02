"""Kiểm tra sức khỏe dịch vụ (như Uptime Kuma / Homepage): gọi health URL song song, đo độ trễ."""
from __future__ import annotations

import json
import socket
import time
import urllib.error
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from dataclasses import asdict, dataclass

from .registry import Registry, Service

# Đừng đi qua proxy hệ thống khi gọi dịch vụ trên máy (localhost).
_OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


@dataclass
class Health:
    name: str
    up: bool
    http_status: int | None = None
    latency_ms: int | None = None
    detail: str = ""
    info: dict | None = None

    def to_dict(self) -> dict:
        return asdict(self)


def http_get(url: str, timeout: float = 2.0) -> tuple[int, bytes]:
    req = urllib.request.Request(url, headers={"Accept": "application/json", "User-Agent": "izumi-hub"})
    try:
        with _OPENER.open(req, timeout=timeout) as resp:
            return resp.status, resp.read(256 * 1024)
    except urllib.error.HTTPError as e:
        return e.code, e.read(64 * 1024) if e.fp else b""


def http_json(method: str, url: str, body: dict | None = None, *, timeout: float = 5.0,
              headers: dict | None = None) -> tuple[int, object]:
    data = json.dumps(body).encode() if body is not None else None
    h = {"Accept": "application/json", "User-Agent": "izumi-hub"}
    if data is not None:
        h["Content-Type"] = "application/json"
    h.update(headers or {})
    req = urllib.request.Request(url, data=data, method=method, headers=h)
    try:
        with _OPENER.open(req, timeout=timeout) as resp:
            raw, status = resp.read(), resp.status
    except urllib.error.HTTPError as e:
        raw, status = (e.read() if e.fp else b""), e.code
    try:
        return status, json.loads(raw.decode("utf-8")) if raw else None
    except (UnicodeDecodeError, json.JSONDecodeError):
        return status, raw.decode("utf-8", "replace")


def port_open(host: str, port: int, timeout: float = 0.5) -> bool:
    try:
        with socket.create_connection((host, port), timeout=timeout):
            return True
    except OSError:
        return False


def check(svc: Service, timeout: float = 2.0) -> Health:
    if svc.port is None:
        return Health(svc.name, up=False, detail="không có cổng (công cụ CLI)")
    t0 = time.perf_counter()
    if not svc.health_url:
        ok = port_open(svc.host, svc.port, timeout)
        return Health(svc.name, ok, latency_ms=int((time.perf_counter() - t0) * 1000),
                      detail="cổng mở" if ok else "cổng đóng")
    try:
        status, body = http_get(svc.health_url, timeout)
    except (urllib.error.URLError, OSError, TimeoutError) as e:
        reason = getattr(e, "reason", e)
        return Health(svc.name, False, detail=f"không kết nối được ({reason})")
    latency = int((time.perf_counter() - t0) * 1000)
    info = None
    try:
        parsed = json.loads(body.decode("utf-8"))
        info = parsed if isinstance(parsed, dict) else {"value": parsed}
    except (UnicodeDecodeError, json.JSONDecodeError):
        pass
    up = status < 500
    return Health(svc.name, up, status, latency, "" if up else f"HTTP {status}", info)


def check_all(reg: Registry, names: list[str] | None = None, timeout: float = 2.0) -> dict[str, Health]:
    svcs = [reg.get(n) for n in names] if names else reg.enabled()
    with ThreadPoolExecutor(max_workers=max(1, len(svcs))) as pool:
        results = list(pool.map(lambda s: check(s, timeout), svcs))
    return {h.name: h for h in results}


def wait_healthy(svc: Service, timeout: float, *, interval: float = 0.5, alive=None) -> Health:
    """Chờ đến khi dịch vụ trả lời. `alive()` trả False nghĩa là tiến trình đã chết: dừng chờ ngay."""
    deadline = time.monotonic() + timeout
    last = Health(svc.name, False, detail="chưa kiểm tra")
    while time.monotonic() < deadline:
        last = check(svc, timeout=min(2.0, interval * 4))
        if last.up:
            return last
        if alive is not None and not alive():
            last.detail = "tiến trình đã thoát trước khi sẵn sàng"
            return last
        time.sleep(interval)
    last.detail = f"quá {timeout:.0f}s chưa sẵn sàng ({last.detail})"
    return last
