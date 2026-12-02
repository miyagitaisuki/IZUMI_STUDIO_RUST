"""Bật/tắt dịch vụ theo thứ tự phụ thuộc (như pm2 / overmind / docker compose up).

Mỗi tiến trình izumi bật được ghi vào `.izumi/run/<tên>.json` (pid, lệnh, giờ bật) và log ra
`.izumi/logs/<tên>.log`, nên `izumi status`, `izumi down` vẫn dùng được sau khi cửa sổ đã đóng.
Dịch vụ đã chạy sẵn (bật tay, hoặc app desktop) được nhận ra qua health check và không bị bật trùng.
"""
from __future__ import annotations

import datetime as dt
import json
import logging
import os
import shutil
import signal
import subprocess
import sys
import threading
import time
from dataclasses import dataclass
from pathlib import Path

from . import health
from .logpump import rotated_path
from .registry import IS_WINDOWS, Registry, RegistryError, Service

LOGPUMP = Path(__file__).with_name("logpump.py")


class SupervisorError(Exception):
    pass


@dataclass
class Result:
    name: str
    ok: bool
    action: str
    detail: str = ""

    def to_dict(self) -> dict:
        return {"name": self.name, "ok": self.ok, "action": self.action, "detail": self.detail}


# Tiến trình do chính phiên izumi này bật: giữ đối tượng Popen để poll() thu dọn khi nó thoát
# (tránh tiến trình zombie và ResourceWarning).
_CHILDREN: dict[int, subprocess.Popen] = {}
_LOG = logging.getLogger("izumi.supervisor")


def pid_alive(pid: int) -> bool:
    if pid <= 0:
        return False
    proc = _CHILDREN.get(pid)
    if proc is not None:
        if proc.poll() is None:
            return True
        _CHILDREN.pop(pid, None)
        return False
    if IS_WINDOWS:
        import ctypes

        kernel32 = ctypes.windll.kernel32  # type: ignore[attr-defined]
        handle = kernel32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
        if not handle:
            return False
        code = ctypes.c_ulong()
        try:
            kernel32.GetExitCodeProcess(handle, ctypes.byref(code))
        finally:
            kernel32.CloseHandle(handle)
        return code.value == 259  # STILL_ACTIVE
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    return not _is_zombie(pid)


def _is_zombie(pid: int) -> bool:
    """Tiến trình đã thoát nhưng cha (ví dụ dashboard `izumi serve` đã bật nó) chưa thu dọn.

    Gặp khi dashboard bật dịch vụ rồi `izumi down` chạy từ cửa sổ khác: tín hiệu đã giết được tiến trình,
    nhưng `kill(pid, 0)` vẫn thành công cho tới khi tiến trình cha thu dọn.
    """
    try:
        with open(f"/proc/{pid}/stat", encoding="ascii", errors="replace") as f:
            return f.read().rsplit(")", 1)[-1].split()[0] == "Z"
    except FileNotFoundError:
        return not os.path.exists("/proc/self") and _ps_zombie(pid)
    except (OSError, IndexError):
        return False


def _ps_zombie(pid: int) -> bool:  # macOS: không có /proc
    try:
        out = subprocess.run(["ps", "-o", "stat=", "-p", str(pid)], capture_output=True, text=True, timeout=5)
    except (OSError, subprocess.TimeoutExpired):
        return False
    return out.stdout.strip().startswith("Z")


class Supervisor:
    def __init__(self, reg: Registry):
        self.reg = reg
        self.run_dir = reg.state_dir / "run"
        self.log_dir = reg.state_dir / "logs"
        self._wd_history: dict[str, list[float]] = {}
        self._desired: dict[str, str] = {}
        self._lock = threading.RLock()

    # ---- state files ---------------------------------------------------------------------------
    def _state_path(self, name: str) -> Path:
        return self.run_dir / f"{name}.json"

    def log_path(self, name: str) -> Path:
        return self.log_dir / f"{name}.log"

    def state(self, name: str) -> dict | None:
        p = self._state_path(name)
        if not p.is_file():
            return None
        try:
            st = json.loads(p.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            return None
        if not pid_alive(int(st.get("pid", 0))):
            p.unlink(missing_ok=True)
            return None
        return st

    def managed_pid(self, name: str) -> int | None:
        st = self.state(name)
        return int(st["pid"]) if st else None

    # ---- status --------------------------------------------------------------------------------
    def status(self, names: list[str] | None = None) -> list[dict]:
        checks = health.check_all(self.reg, names)
        rows = []
        for svc in ([self.reg.get(n) for n in names] if names else self.reg.enabled()):
            h = checks[svc.name]
            pid = self.managed_pid(svc.name)
            if svc.kind == "tool":
                state = "tool"
            elif h.up:
                state = "up"
            elif pid:
                state = "starting"
            else:
                state = "down"
            rows.append({
                "name": svc.name, "title": svc.title, "kind": svc.kind, "state": state,
                "url": svc.url, "pid": pid, "managed": pid is not None,
                "latency_ms": h.latency_ms, "detail": h.detail if svc.kind != "tool" else "",
                "depends_on": svc.depends_on, "description": svc.description,
                "repo": svc.repo, "links": svc.links, "info": h.info,
            })
        return rows

    # ---- start ---------------------------------------------------------------------------------
    def start(self, names: list[str] | None = None, *, with_deps: bool = True,
              wait: bool = True, log=print) -> list[Result]:
        names = self.reg.with_group(names) if names else names
        targets = self.reg.start_order(names) if with_deps else [self.reg.get(n) for n in names or []]
        results: list[Result] = []
        failed: set[str] = set()
        for svc in targets:
            r = self._start_one(svc, wait=wait, log=log)
            # Phụ thuộc là "mềm" (như `required: false` của Docker Compose): bật trước để đúng thứ tự, nhưng
            # dịch vụ vẫn bật khi phụ thuộc lỗi (lesson_jobs vẫn nhận job, chỉ bước TTS mới cần textts).
            broken = [d for d in svc.depends_on if d in failed]
            if broken and r.ok:
                r.detail += f" · cảnh báo: phụ thuộc chưa chạy: {', '.join(broken)}"
            results.append(r)
            if not r.ok:
                failed.add(svc.name)
        return results

    def _start_one(self, svc: Service, *, wait: bool, log) -> Result:
        if svc.kind == "tool":
            return Result(svc.name, True, "tool", "công cụ CLI, không có tiến trình nền")
        h = health.check(svc, timeout=1.5)
        if h.up:
            return Result(svc.name, True, "running", f"đã chạy ở {svc.url}")
        if svc.kind == "external":
            return Result(svc.name, False, "external",
                          f"chưa chạy ở {svc.url}: hãy mở {svc.title} (izumi không tự bật app này)")
        if self.managed_pid(svc.name):
            if not wait:
                return Result(svc.name, True, "starting", "đang khởi động")
            pid = self.managed_pid(svc.name) or 0
            h = health.wait_healthy(svc, svc.start_timeout, alive=lambda: pid_alive(pid))
            return Result(svc.name, h.up, "started" if h.up else "failed", h.detail)
        repo = self.reg.repo_path(svc)
        if svc.repo and repo is None:
            return Result(svc.name, False, "missing",
                          f"không tìm thấy repo '{svc.repo}' trong {self.reg.workspace} (khai báo trong izumi.json)")
        cwd = self.reg.workdir(svc)
        if not cwd.is_dir():
            return Result(svc.name, False, "missing", f"không có thư mục {cwd}")
        if svc.port and health.port_open(svc.host, svc.port):
            return Result(svc.name, False, "port_busy",
                          f"cổng {svc.port} đang bị chương trình khác chiếm nhưng health check không đạt")
        cmd = self.reg.command_for(svc)
        log(f"▶ {svc.name}: {' '.join(cmd)}  (cwd {cwd})")
        try:
            pid = self._spawn(svc, cmd, cwd)
        except SupervisorError as e:
            return Result(svc.name, False, "failed", str(e))
        if not wait:
            return Result(svc.name, True, "starting", f"pid {pid}")
        h = health.wait_healthy(svc, svc.start_timeout, alive=lambda: pid_alive(pid))
        if h.up:
            return Result(svc.name, True, "started", f"pid {pid}, {svc.url} ({h.latency_ms} ms)")
        tail = "\n".join(self.tail(svc.name, 15))
        if not pid_alive(pid):
            self._state_path(svc.name).unlink(missing_ok=True)
        return Result(svc.name, False, "failed", f"{h.detail}\n--- log cuối ---\n{tail}")

    def _spawn(self, svc: Service, cmd: list[str], cwd: Path) -> int:
        """Bật dịch vụ qua log pump (izumi/logpump.py): log pump giữ file log và xoay vòng theo dung lượng."""
        self.run_dir.mkdir(parents=True, exist_ok=True)
        self.log_dir.mkdir(parents=True, exist_ok=True)
        log = self.log_path(svc.name)
        stamp = dt.datetime.now().isoformat(timespec="seconds")
        with open(log, "ab") as logf:
            logf.write(f"\n===== izumi start {stamp}: {' '.join(cmd)}\n".encode())
        pump = [sys.executable, str(LOGPUMP), "--log", str(log),
                "--max-bytes", str(self.reg.log_max_bytes), "--keep", str(self.reg.log_keep), "--", *cmd]
        kwargs: dict = {}
        if IS_WINDOWS:
            kwargs["creationflags"] = (subprocess.CREATE_NEW_PROCESS_GROUP  # type: ignore[attr-defined]
                                       | getattr(subprocess, "CREATE_NO_WINDOW", 0))
        else:
            kwargs["start_new_session"] = True
        if not (shutil.which(cmd[0]) or Path(cmd[0]).is_file() or (cwd / cmd[0]).is_file()):
            raise SupervisorError(f"{svc.name}: không tìm thấy chương trình {cmd[0]}")
        try:
            proc = subprocess.Popen(pump, cwd=str(cwd), env=self.reg.env_for(svc), stdout=subprocess.DEVNULL,
                                    stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL, **kwargs)
        except OSError as e:
            raise SupervisorError(f"{svc.name}: không chạy được log pump: {e}") from e
        _CHILDREN[proc.pid] = proc
        with self._lock:
            self._desired[svc.name] = "running"
            self._state_path(svc.name).write_text(json.dumps({
                "pid": proc.pid, "command": cmd, "cwd": str(cwd), "started_at": stamp,
                "desired_state": "running",
            }, ensure_ascii=False), encoding="utf-8")
        return proc.pid

    # ---- stop ----------------------------------------------------------------------------------
    def stop(self, names: list[str] | None = None, *, with_dependents: bool = True,
             timeout: float = 8.0) -> list[Result]:
        if names:
            wanted: list[str] = []
            for n in self.reg.with_group(names):
                self.reg.get(n)
                if with_dependents:
                    wanted += [d for d in self.reg.dependents(n) if d not in wanted]
                if n not in wanted:
                    wanted.append(n)
            order = [s for s in reversed(self.reg.start_order(wanted)) if s.name in wanted]
        else:
            order = list(reversed(self.reg.start_order()))
        results = []
        for svc in order:
            st = self.state(svc.name)
            if st is None:
                if names and svc.name in names and svc.kind == "daemon" and health.check(svc, 1.0).up:
                    results.append(Result(svc.name, False, "unmanaged",
                                          "đang chạy nhưng không do izumi bật; hãy tắt ở nơi đã bật"))
                elif names and svc.name in names:
                    results.append(Result(svc.name, True, "stopped", "không chạy"))
                continue
            pid = int(st["pid"])
            self._terminate(pid, timeout)
            alive = pid_alive(pid)
            with self._lock:
                self._wd_history.pop(svc.name, None)
                self._desired[svc.name] = "stopped"
                if not alive:
                    self._state_path(svc.name).unlink(missing_ok=True)
                else:
                    st["desired_state"] = "stopped"
                    self._state_path(svc.name).write_text(json.dumps(st, ensure_ascii=False), encoding="utf-8")
            results.append(Result(svc.name, not alive, "stopped" if not alive else "failed",
                                  f"pid {pid}" + ("" if not alive else " vẫn còn chạy")))
        return results

    @staticmethod
    def _terminate(pid: int, timeout: float) -> None:
        if IS_WINDOWS:
            subprocess.run(["taskkill", "/PID", str(pid), "/T"], capture_output=True)
            # Tiến trình console không cửa sổ thường không nhận WM_CLOSE: chờ ngắn rồi /F (cả cây tiến trình).
            deadline = time.monotonic() + min(timeout, 3.0)
            while time.monotonic() < deadline and pid_alive(pid):
                time.sleep(0.2)
            if pid_alive(pid):
                subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], capture_output=True)
            return
        try:
            os.killpg(pid, signal.SIGTERM)
        except (ProcessLookupError, PermissionError):
            try:
                os.kill(pid, signal.SIGTERM)
            except ProcessLookupError:
                return
        deadline = time.monotonic() + timeout
        while time.monotonic() < deadline and pid_alive(pid):
            time.sleep(0.1)
        if pid_alive(pid):
            try:
                os.killpg(pid, signal.SIGKILL)
            except (ProcessLookupError, PermissionError):
                pass
            time.sleep(0.2)
            pid_alive(pid)

    def restart(self, names: list[str], log=print) -> list[Result]:
        stopped = self.stop(names, with_dependents=False)
        return stopped + self.start(names, with_deps=True, log=log)

    # ---- logs ----------------------------------------------------------------------------------
    def tail(self, name: str, lines: int = 50) -> list[str]:
        """Các dòng cuối, đọc ngược từ cuối file (không phụ thuộc kích thước log); thiếu thì đọc sang `.1`."""
        p = self.log_path(name)
        out = tail_file(p, lines)
        if len(out) < lines:
            out = tail_file(rotated_path(p, 1), lines - len(out)) + out
        return out

    def follow(self, name: str, lines: int = 20, out=print) -> None:
        p = self.log_path(name)
        if not p.exists():
            raise SupervisorError(f"chưa có log cho {name}")
        for ln in self.tail(name, lines):
            out(ln)
        f = p.open("rb")
        f.seek(0, os.SEEK_END)
        buf = b""
        try:
            while True:
                chunk = f.readline()
                if chunk:
                    buf += chunk
                    if buf.endswith(b"\n"):
                        out(buf.decode("utf-8", "replace").rstrip("\r\n"))
                        buf = b""
                    continue
                time.sleep(0.3)
                try:  # file bị xoay vòng (nhỏ đi hoặc là file mới): mở lại từ đầu
                    if p.stat().st_size < f.tell() or not os.path.samestat(os.fstat(f.fileno()), p.stat()):
                        f.close()
                        f = p.open("rb")
                except FileNotFoundError:
                    pass
        finally:
            f.close()


    def _read_raw_state(self, name: str) -> dict | None:
        p = self._state_path(name)
        if not p.is_file():
            return None
        try:
            data = json.loads(p.read_text(encoding="utf-8"))
            return data if isinstance(data, dict) else None
        except (OSError, json.JSONDecodeError):
            return None

    # ---- watchdog ------------------------------------------------------------------------------
    def watchdog_tick(
        self,
        *,
        now: float | None = None,
        max_retries: int = 3,
        window_s: float = 300.0,
        backoffs: tuple[float, ...] = (2.0, 5.0, 15.0),
    ) -> list[Result]:
        """Kiểm tra dịch vụ managed có desired_state='running' bị crash và tự khởi động lại có backoff."""
        ts = time.time() if now is None else float(now)
        actions: list[Result] = []
        with self._lock:
            for svc in self.reg.enabled():
                if svc.kind in ("tool", "external"):
                    continue
                st = self._read_raw_state(svc.name)
                desired = (st or {}).get("desired_state") or self._desired.get(svc.name)
                if desired != "running":
                    continue
                pid = (st or {}).get("pid")
                if pid and pid_alive(int(pid)):
                    hist = [t for t in self._wd_history.get(svc.name, []) if ts - t <= window_s]
                    if hist:
                        self._wd_history[svc.name] = hist
                    else:
                        self._wd_history.pop(svc.name, None)
                    continue
                hist = [t for t in self._wd_history.get(svc.name, []) if ts - t <= window_s]
                if len(hist) >= max_retries:
                    self._desired[svc.name] = "watchdog_exhausted"
                    out_st = dict(st or {})
                    out_st["desired_state"] = "watchdog_exhausted"
                    self._state_path(svc.name).parent.mkdir(parents=True, exist_ok=True)
                    self._state_path(svc.name).write_text(json.dumps(out_st, ensure_ascii=False), encoding="utf-8")
                    _LOG.warning("Watchdog dừng tự khởi động lại %s sau %d lần lỗi trong %.0fs", svc.name, max_retries, window_s)
                    actions.append(Result(svc.name, False, "watchdog_exhausted",
                                          f"đã thử khởi động lại {max_retries} lần trong {int(window_s)}s"))
                    continue
                delay = backoffs[min(len(hist), len(backoffs) - 1)]
                if hist and (ts - hist[-1]) < delay:
                    continue
                hist.append(ts)
                self._wd_history[svc.name] = hist
                _LOG.warning("Watchdog phát hiện %s (pid %s) đã tắt bất ngờ — khởi động lại lần %d/%d",
                             svc.name, pid, len(hist), max_retries)
                res = self._start_one(svc, wait=False, log=lambda *_: None)
                actions.append(res)
        return actions


def tail_file(path: Path, lines: int, block: int = 64 * 1024) -> list[str]:
    if lines <= 0 or not path.is_file():
        return []
    with path.open("rb") as f:
        f.seek(0, os.SEEK_END)
        pos = f.tell()
        data = b""
        while pos > 0 and data.count(b"\n") <= lines:
            step = min(block, pos)
            pos -= step
            f.seek(pos)
            data = f.read(step) + data
    text = data.decode("utf-8", "replace").splitlines()
    return text[-lines:]


__all__ = ["Supervisor", "SupervisorError", "Result", "pid_alive", "RegistryError"]
