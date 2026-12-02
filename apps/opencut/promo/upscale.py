#!/usr/bin/env python3
"""Phóng ảnh anime 4 lần để cận cảnh còn nét (Real-ESRGAN `realesrgan-x4plus-anime`, chạy trên GPU).

    python promo/upscale.py <ảnh> [<ảnh> ...] --out <thư mục>

Tìm `realesrgan-ncnn-vulkan.exe` theo thứ tự: biến REALESRGAN_EXE, rồi `services/imeji/tools/realesrgan/`.
Chỉ dùng thư viện chuẩn.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

STUDIO = Path(__file__).resolve().parents[3]
MODEL = "realesrgan-x4plus-anime"


def find_exe() -> Path:
    candidates = [Path(os.environ["REALESRGAN_EXE"])] if os.environ.get("REALESRGAN_EXE") else []
    candidates += [STUDIO / "services" / "imeji" / "tools" / "realesrgan" / "realesrgan-ncnn-vulkan.exe"]
    for exe in candidates:
        if exe.is_file():
            return exe
    raise SystemExit(
        "[upscale] không thấy realesrgan-ncnn-vulkan.exe; đặt biến REALESRGAN_EXE "
        "hoặc chép vào services/imeji/tools/realesrgan/"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("images", nargs="+")
    parser.add_argument("--out", required=True, help="thư mục ghi ảnh đã phóng (không ghi đè ảnh gốc)")
    args = parser.parse_args(argv)
    exe = find_exe()
    out = Path(args.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    for name in args.images:
        source = Path(name).resolve()
        # Cut-outs keep their transparency in PNG; full pictures become JPEG.
        target = out / f"{source.stem}{'.png' if source.suffix.lower() == '.png' else '.jpg'}"
        if target == source:
            raise SystemExit(f"[upscale] đích trùng ảnh gốc: {target}")
        subprocess.run([str(exe), "-i", str(source), "-o", str(target), "-n", MODEL, "-s", "4"], cwd=exe.parent,
                       check=True, capture_output=True)
        print(target)
    return 0


if __name__ == "__main__":
    sys.exit(main())
