"""Log pump: chạy một dịch vụ và ghi output của nó ra file log có xoay vòng theo dung lượng.

    python -m izumi.logpump --log <file> --max-bytes 10485760 --keep 5 -- <lệnh> <tham số>...

Vì sao cần một tiến trình chen giữa (cách pm2 làm): dịch vụ chạy lâu ngày, log của nó tăng mãi. Muốn xoay
vòng thì phải đổi tên file log, nhưng Windows không cho đổi tên file đang mở; còn kiểu "chép rồi cắt ngắn"
(copytruncate của logrotate) làm hỏng file trên Windows vì tiến trình con vẫn ghi tiếp ở vị trí cũ. Ở đây
log pump là tiến trình duy nhất mở file log, nên nó đóng, đổi tên và mở file mới an toàn trên mọi hệ điều hành.

Log pump thoát với đúng mã thoát của dịch vụ. Khi bị tắt (Ctrl+C, SIGTERM, taskkill /T), cả hai cùng dừng.
"""
from __future__ import annotations

import argparse
import os
import signal
import subprocess
import threading
from pathlib import Path

DEFAULT_MAX_BYTES = 10 * 1024 * 1024
DEFAULT_KEEP = 5


class RotatingWriter:
    """Ghi theo dòng; vượt `max_bytes` thì đổi `log` -> `log.1` -> ... -> `log.<keep>` (bản cũ nhất bị xóa)."""

    def __init__(self, path: Path, max_bytes: int = DEFAULT_MAX_BYTES, keep: int = DEFAULT_KEEP):
        self.path, self.max_bytes, self.keep = path, max(1024, max_bytes), max(1, keep)
        path.parent.mkdir(parents=True, exist_ok=True)
        self.f = open(path, "ab")
        self.size = self.f.tell()

    def write(self, data: bytes) -> None:
        if self.size + len(data) > self.max_bytes and self.size > 0:
            self.rotate()
        self.f.write(data)
        self.f.flush()
        self.size += len(data)

    def rotate(self) -> None:
        self.f.close()
        oldest = rotated_path(self.path, self.keep)
        if oldest.exists():
            oldest.unlink()
        for i in range(self.keep - 1, 0, -1):
            src = rotated_path(self.path, i)
            if src.exists():
                os.replace(src, rotated_path(self.path, i + 1))
        os.replace(self.path, rotated_path(self.path, 1))
        self.f = open(self.path, "ab")
        self.size = 0

    def close(self) -> None:
        self.f.close()


def rotated_path(path: Path, i: int) -> Path:
    return path.with_name(f"{path.name}.{i}")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="izumi.logpump")
    ap.add_argument("--log", required=True)
    ap.add_argument("--max-bytes", type=int, default=DEFAULT_MAX_BYTES)
    ap.add_argument("--keep", type=int, default=DEFAULT_KEEP)
    ap.add_argument("cmd", nargs=argparse.REMAINDER)
    a = ap.parse_args(argv)
    cmd = a.cmd[1:] if a.cmd[:1] == ["--"] else a.cmd
    if not cmd:
        ap.error("thiếu lệnh sau --")
    out = RotatingWriter(Path(a.log), a.max_bytes, a.keep)
    kwargs: dict = {}
    if os.name == "nt":
        kwargs["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    try:
        proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                                **kwargs)
    except OSError as e:
        out.write(f"izumi.logpump: không chạy được {cmd[0]}: {e}\n".encode())
        out.close()
        return 127

    def forward(signum, _frame):  # bị tắt riêng log pump thì tắt cả dịch vụ, không để mồ côi
        try:
            proc.terminate()
        except OSError:
            pass

    for sig in (signal.SIGTERM, signal.SIGINT) + ((signal.SIGBREAK,) if hasattr(signal, "SIGBREAK") else ()):
        try:
            signal.signal(sig, forward)
        except (ValueError, OSError):
            pass

    def pump() -> None:
        assert proc.stdout
        for line in iter(proc.stdout.readline, b""):
            out.write(line)

    t = threading.Thread(target=pump, daemon=True)
    t.start()
    code = proc.wait()
    t.join(timeout=5)
    out.close()
    return code


if __name__ == "__main__":
    raise SystemExit(main())
