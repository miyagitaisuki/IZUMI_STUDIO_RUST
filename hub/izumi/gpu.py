"""Bộ điều phối quyền dùng GPU/VRAM tập trung cho Izumi Hub (thuần stdlib).

Ngăn xung đột CUDA OOM trên RTX 5060 Ti 16GB khi Aoi (Qwen 27B), imeji_v2 (SDXL/LoRA),
ComfyUI và Blender/4_build.py cùng xin dùng GPU.
- Dùng `threading.Lock` + file lock nguyên tử (`O_CREAT | O_EXCL` trên `gpu_lease.lock`) chống TOCTOU race.
- Dùng tên tệp tạm duy nhất theo `pid`/`tid` trước `os.replace` để tránh `PermissionError` trên Windows.
- Khi có chủ khác đang giữ lease, mặc định đợi tối đa `wait_s=120.0` giây trước khi hết hạn.
- Trước khi cấp quyền cho chủ mới, tự động giải phóng VRAM của chủ cũ (Ollama / imeji_v2).
"""
from __future__ import annotations

import contextlib
import ctypes
import json
import logging
import os
import shutil
import subprocess
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any, Iterator

from . import qwen
from .registry import IS_WINDOWS, Registry

DEFAULT_WAIT_S = 120.0
DEFAULT_TTL_S = 600.0
DEFAULT_POLL_S = 0.5
_MUTEX_STALE_S = 15.0
_INPROC_LOCK = threading.Lock()
_LOG = logging.getLogger("izumi.gpu")


def lease_path(reg: Registry) -> Path:
    return reg.state_dir / "gpu_lease.json"


def _lock_path(reg: Registry) -> Path:
    return reg.state_dir / "gpu_lease.lock"


@contextlib.contextmanager
def _atomic_mutex(reg: Registry, timeout_s: float = 10.0) -> Iterator[None]:
    """Khóa loại trừ tương hỗ cả đa luồng (ThreadingHTTPServer) lẫn đa tiến trình (O_EXCL)."""
    lpath = _lock_path(reg)
    lpath.parent.mkdir(parents=True, exist_ok=True)
    with _INPROC_LOCK:
        deadline = time.monotonic() + timeout_s
        while True:
            try:
                fd = os.open(str(lpath), os.O_CREAT | os.O_EXCL | os.O_WRONLY)
                try:
                    os.write(fd, f"{os.getpid()}".encode("ascii"))
                finally:
                    os.close(fd)
                break
            except FileExistsError:
                try:
                    if time.time() - lpath.stat().st_mtime > _MUTEX_STALE_S:
                        lpath.unlink(missing_ok=True)
                        continue
                except OSError as exc:
                    _LOG.debug("Bỏ qua lỗi kiểm tra stale lock %s: %s", lpath, exc)
                if time.monotonic() >= deadline:
                    raise TimeoutError(f"Timeout chờ mutex GPU lease: {lpath}")
                time.sleep(0.01)
        try:
            yield
        finally:
            try:
                lpath.unlink(missing_ok=True)
            except OSError as exc:
                _LOG.debug("Không thể xóa lock %s khi nhả mutex: %s", lpath, exc)


def _pid_alive(pid: int | None) -> bool:
    if not pid or pid <= 0:
        return False
    if IS_WINDOWS:
        try:
            handle = ctypes.windll.kernel32.OpenProcess(0x1000, False, int(pid))
            if not handle:
                return False
            try:
                code = ctypes.c_ulong(0)
                if ctypes.windll.kernel32.GetExitCodeProcess(handle, ctypes.byref(code)):
                    return code.value == 259
                return True
            finally:
                ctypes.windll.kernel32.CloseHandle(handle)
        except Exception:
            return False
    try:
        os.kill(int(pid), 0)
        return True
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    except OSError:
        return False


def _read_lease(path: Path) -> dict[str, Any] | None:
    if not path.is_file():
        return None
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
        return data if isinstance(data, dict) else None
    except (OSError, ValueError):
        return None


def _write_lease(path: Path, payload: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_name(f"{path.name}.{os.getpid()}.{threading.get_ident()}.tmp")
    tmp.write_text(json.dumps(payload, ensure_ascii=False, indent=2), encoding="utf-8")
    os.replace(tmp, path)


def _clear_lease(path: Path) -> None:
    try:
        path.unlink(missing_ok=True)
    except OSError as exc:
        _LOG.debug("Không thể xóa lease file %s: %s", path, exc)


def _is_active_lease(lease: dict[str, Any] | None, now: float) -> tuple[bool, str]:
    if not lease:
        return False, "free"
    expires_at = float(lease.get("expires_at") or 0)
    if expires_at <= now:
        return False, "expired"
    pid = lease.get("pid")
    if pid is not None and not _pid_alive(int(pid)):
        return False, "stale_pid"
    return True, "active"


def _query_free_vram_gb() -> float | None:
    """Đọc VRAM trống hiện tại (GB) từ nvidia-smi; trả None nếu không có GPU NVIDIA / CI."""
    exe = shutil.which("nvidia-smi")
    if not exe:
        return None
    try:
        done = subprocess.run(
            [exe, "--query-gpu=memory.free", "--format=csv,noheader,nounits"],
            capture_output=True, text=True, timeout=5,
        )
    except (OSError, subprocess.TimeoutExpired) as exc:
        _LOG.debug("Không chạy được nvidia-smi: %s", exc)
        return None
    if done.returncode != 0:
        return None
    first = next((ln.strip() for ln in done.stdout.splitlines() if ln.strip()), "")
    try:
        return float(first) / 1024.0
    except ValueError:
        return None


def _imeji_v2_url(reg: Registry) -> str:
    env = reg.env_exports()
    return (os.environ.get("IMEJI_V2_URL") or env.get("IMEJI_V2_URL") or "http://127.0.0.1:8002").rstrip("/")


def _release_vram_for(reg: Registry, owner: str) -> dict[str, Any]:
    """Best-effort giải phóng VRAM của các tiến trình khác trước khi bàn giao GPU cho `owner`."""
    report: dict[str, Any] = {"ollama": "skipped", "imeji_v2": "skipped"}
    if owner != "qwen":
        try:
            report["ollama"] = qwen.unload()
        except Exception as exc:
            report["ollama"] = {"ok": False, "error": str(exc)}
    if owner != "imeji_v2":
        url = f"{_imeji_v2_url(reg)}/system/unload"
        try:
            req = urllib.request.Request(
                url,
                data=b"{}",
                headers={"Content-Type": "application/json"},
                method="POST",
            )
            with urllib.request.urlopen(req, timeout=5.0) as resp:
                report["imeji_v2"] = {"ok": 200 <= resp.status < 300, "status": resp.status}
        except (urllib.error.URLError, TimeoutError, OSError):
            report["imeji_v2"] = {"ok": True, "note": "imeji_v2 chưa chạy"}
    return report


def status(reg: Registry, *, include_ollama: bool = True) -> dict[str, Any]:
    path = lease_path(reg)
    with _atomic_mutex(reg):
        now = time.time()
        lease = _read_lease(path)
        active, reason = _is_active_lease(lease, now)
        recovered = False
        if lease and not active:
            _clear_lease(path)
            lease = None
            recovered = True
    out: dict[str, Any] = {
        "busy": active,
        "state": "busy" if active else "free",
        "lease": lease,
        "recovered_stale": recovered,
        "stale_reason": reason if recovered else None,
    }
    if include_ollama:
        try:
            st = qwen.status()
            out["ollama_loaded"] = st.get("loaded", []) if st.get("ok") else []
        except Exception:
            out["ollama_loaded"] = []
    return out


def acquire(
    reg: Registry,
    owner: str,
    *,
    pid: int | None = None,
    ttl_s: float = DEFAULT_TTL_S,
    wait_s: float = DEFAULT_WAIT_S,
    force: bool = False,
    poll_s: float = DEFAULT_POLL_S,
    unload_others: bool = True,
    min_free_gb: float = 0.0,
) -> dict[str, Any]:
    owner = (owner or "").strip()
    if not owner:
        return {"ok": False, "error": "thiếu owner"}
    ttl_s = max(5.0, float(ttl_s))
    wait_s = max(0.0, float(wait_s))
    poll_s = max(0.05, float(poll_s))
    path = lease_path(reg)
    started = time.monotonic()
    deadline = started + wait_s
    recovered_from: str | None = None

    while True:
        should_unload = False
        lease: dict[str, Any] | None = None
        holder: dict[str, Any] | None = None

        with _atomic_mutex(reg):
            now = time.time()
            cur = _read_lease(path)
            active, reason = _is_active_lease(cur, now)
            if cur and not active:
                recovered_from = f"{cur.get('owner')} ({reason})"
                _clear_lease(path)
                cur = None
                active = False

            if not active or force or (cur and cur.get("owner") == owner):
                lease = {
                    "owner": owner,
                    "pid": int(pid) if pid else None,
                    "acquired_at": round(now, 3),
                    "expires_at": round(now + ttl_s, 3),
                    "ttl_s": ttl_s,
                }
                _write_lease(path, lease)
                should_unload = bool(unload_others)
            else:
                holder = cur

        if lease is not None:
            released = _release_vram_for(reg, owner) if should_unload else {}
            req_gb = max(0.0, float(min_free_gb))
            free_gb: float | None = None
            if req_gb > 0:
                free_gb = _query_free_vram_gb()
                if free_gb is None:
                    _LOG.debug("Bỏ qua kiểm tra min_free_gb=%.2f vì không đọc được nvidia-smi", req_gb)
                elif free_gb < req_gb:
                    release(reg, owner=owner)
                    return {
                        "ok": False,
                        "error": "insufficient_vram",
                        "free_vram_gb": round(free_gb, 2),
                        "required_vram_gb": round(req_gb, 2),
                        "waited_s": round(time.monotonic() - started, 3),
                        "released_vram": released,
                    }
            return {
                "ok": True,
                "lease": lease,
                "waited_s": round(time.monotonic() - started, 3),
                "recovered": recovered_from,
                "released_vram": released,
                "free_vram_gb": round(free_gb, 2) if free_gb is not None else None,
            }

        remaining = deadline - time.monotonic()
        if remaining <= 0:
            return {
                "ok": False,
                "error": "gpu_busy_timeout",
                "holder": holder,
                "waited_s": round(time.monotonic() - started, 3),
            }
        time.sleep(min(poll_s, remaining))


def release(reg: Registry, owner: str | None = None, *, force: bool = False) -> dict[str, Any]:
    path = lease_path(reg)
    with _atomic_mutex(reg):
        cur = _read_lease(path)
        if not cur:
            return {"ok": True, "released": False, "detail": "GPU đang trống"}
        if not force and owner and cur.get("owner") != owner:
            return {
                "ok": False,
                "released": False,
                "error": f"GPU đang do {cur.get('owner')!r} giữ, không khớp {owner!r}",
                "holder": cur,
            }
        _clear_lease(path)
        return {"ok": True, "released": True, "previous_owner": cur.get("owner")}
