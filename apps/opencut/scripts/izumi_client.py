#!/usr/bin/env python3
"""Gọi lệnh trong danh mục Izumi (P4) từ script OpenCut, thay cho client HTTP viết tay cho từng dịch vụ.

    from scripts import izumi_client          # hoặc `import izumi_client` khi chạy trong scripts/
    izumi_client.call("imeji_v2.generate_sfx", {"prompt": "door knock", "wait": True})

Tên lệnh và tham số xem bằng `hub\\izumi.cmd commands` (hoặc `izumi commands imeji_v2.generate_sfx` để xem
schema). Dịch vụ đang tắt thì Izumi tự bật (đúng python, đúng biến môi trường), không cần script tự bật.

Cách gọi, theo thứ tự:
  1. Trong cùng tiến trình: nạp gói `izumi` của hub (repo gộp: `<studio>/hub`, hoặc biến IZUMI_HUB). Không
     cần hub đang chạy, không mở thêm cổng.
  2. Không có hub: báo `IzumiUnavailable` để code cũ dùng đường dự phòng của nó.

`call_or(name, args, fallback)`: gọi qua danh mục khi đi được; không thì chạy `fallback()` (HTTP thẳng tới
`*_URL` như trước). Đi đường dự phòng khi: không có hub; danh mục chưa có lệnh này (dịch vụ chưa chạy lần nào
nên chưa đọc được OpenAPI, ví dụ máy mới hoặc CI); hoặc đặt `IZUMI_CLIENT=off` (unit test cô lập, chạy script lẻ
không muốn Izumi tự bật dịch vụ). Lệnh đã chạy mà lỗi thì báo `IzumiError`, không gọi lại bằng HTTP (tránh gửi
hai lần một yêu cầu tốn kém như sinh hội thoại).

Chỉ dùng thư viện chuẩn.
"""
from __future__ import annotations

import os
import sys
from pathlib import Path
from typing import Any, Callable

_HERE = Path(__file__).resolve()


class IzumiError(RuntimeError):
    """Lệnh chạy nhưng lỗi (tham số sai, dịch vụ báo lỗi, lệnh bị chặn...)."""


class IzumiUnavailable(IzumiError):
    """Không tìm thấy hub Izumi trên máy này (hoặc đã tắt bằng `IZUMI_CLIENT=off`)."""


OFF_ENV = "IZUMI_CLIENT"


def disabled() -> bool:
    """`IZUMI_CLIENT=off` (hoặc 0/false/no): script gọi thẳng `*_URL`, không qua danh mục, không tự bật dịch vụ."""
    return os.environ.get(OFF_ENV, "").strip().lower() in ("off", "0", "false", "no")


def hub_dir() -> Path | None:
    env = os.environ.get("IZUMI_HUB")
    cands = [Path(env)] if env else []
    cands += [p / "hub" for p in _HERE.parents]  # <studio>/apps/opencut/scripts -> <studio>/hub
    for c in cands:
        if (c / "izumi" / "commands.py").is_file():
            return c
    return None


_catalog = None


def _get_catalog():
    global _catalog
    if disabled():
        raise IzumiUnavailable(f"{OFF_ENV}=off: không gọi qua danh mục Izumi")
    if _catalog is not None:
        return _catalog
    hub = hub_dir()
    if hub is None:
        raise IzumiUnavailable("không tìm thấy hub Izumi (đặt IZUMI_HUB=<repo gộp>\\hub)")
    if str(hub) not in sys.path:
        sys.path.insert(0, str(hub))
    try:
        from izumi.commands import Catalog  # type: ignore
        from izumi.registry import Registry  # type: ignore
    except ImportError as e:
        raise IzumiUnavailable(f"không nạp được izumi từ {hub}: {e}") from e
    _catalog = Catalog(Registry.load())
    return _catalog


def available() -> bool:
    try:
        _get_catalog()
        return True
    except IzumiUnavailable:
        return False


def call(name: str, args: dict[str, Any] | None = None, *, timeout: float = 600.0, autostart: bool = True) -> Any:
    """Chạy lệnh `name` (ví dụ `imeji_v2.generate_sfx`) với tham số `args`, trả kết quả JSON đã giải mã."""
    cat = _get_catalog()
    from izumi.commands import CommandError  # type: ignore

    try:
        try:
            cat.get(name)
        except CommandError:
            cat.load(refresh=True)  # lệnh mới thêm ở dịch vụ: đọc lại danh mục rồi thử lại
        return cat.call(name, dict(args or {}), autostart=autostart, timeout=timeout)
    except CommandError as e:
        raise IzumiError(str(e)) from None


_no_route: set[str] = set()  # lệnh đã đọc lại danh mục mà vẫn không có (trong tiến trình này): khỏi đọc lại


def routable(name: str) -> bool:
    """Lệnh `name` gọi được qua danh mục chưa. Không có thì đọc lại danh mục của riêng dịch vụ đó một lần."""
    if name in _no_route:
        return False
    try:
        cat = _get_catalog()
    except IzumiUnavailable:
        return False
    from izumi.commands import CommandError  # type: ignore

    try:
        cat.get(name)
        return True
    except CommandError:
        pass
    svc_name, _, func = name.partition(".")
    svc = cat.reg.services.get(svc_name)
    if svc is not None and svc.commands and cat.reg.mcp_denied(svc, func):
        return True  # lệnh bị chặn: để `call` báo lỗi chặn, không lách qua HTTP
    try:
        cat.load(refresh=True, only=[svc_name])
        cat.get(name)
        return True
    except CommandError:
        _no_route.add(name)
        return False


def call_or(name: str, args: dict[str, Any] | None, fallback: Callable[[], Any], *, timeout: float = 600.0,
            autostart: bool = True) -> Any:
    """`call(name, args)` nếu lệnh đi được qua danh mục, không thì `fallback()` (đường HTTP cũ của script)."""
    if not routable(name):
        return fallback()
    return call(name, args, timeout=timeout, autostart=autostart)


def env(name: str, default: str | None = None) -> str | None:
    """Biến dùng chung theo bố cục máy này (IMEJI_ROOT, TEXTTS_OUTPUT_DIR, *_URL...): biến môi trường đã đặt
    thắng; không có thì hỏi registry của Izumi; không có hub thì `default`."""
    val = os.environ.get(name)
    if val:
        return val
    try:
        reg = _get_catalog().reg
    except IzumiUnavailable:
        return default
    shared = reg.shared_env()
    if name in shared:
        return shared[name]
    for svc in reg.services.values():
        if svc.url_env == name and svc.url:
            return svc.url
    return default


def commands(service: str | None = None) -> list[str]:
    """Tên các lệnh hiện có (để kiểm trước khi gọi)."""
    return [c.name for c in _get_catalog().list(service)]
