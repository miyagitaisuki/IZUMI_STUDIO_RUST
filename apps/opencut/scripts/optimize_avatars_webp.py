#!/usr/bin/env python3
"""Pha 3: Công cụ tối ưu ảnh PNG (>1 MB) sang WebP an toàn (chế độ dry-run mặc định).

Chạy xem trước dung lượng tiết kiệm:
    python scripts/optimize_avatars_webp.py
Chạy chuyển đổi thật (giữ bản .png gốc để tương thích ngược):
    python scripts/optimize_avatars_webp.py --apply --keep-png
"""
from __future__ import annotations

import argparse
from pathlib import Path

DEFAULT_ROOT = Path(__file__).resolve().parents[1] / "apps" / "intro" / "public"


def find_heavy_pngs(root: Path, min_bytes: int = 1_000_000) -> list[Path]:
    if not root.is_dir():
        return []
    return sorted(p for p in root.rglob("*.png") if p.is_file() and p.stat().st_size >= min_bytes)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", default=str(DEFAULT_ROOT))
    parser.add_argument("--min-kb", type=int, default=1000)
    parser.add_argument("--quality", type=int, default=92)
    parser.add_argument("--apply", action="store_true", help="Thực sự ghi file .webp")
    parser.add_argument("--keep-png", action="store_true", default=True, help="Giữ lại file .png gốc để tương thích ngược")
    args = parser.parse_args(argv)

    targets = find_heavy_pngs(Path(args.root), min_bytes=args.min_kb * 1024)
    total_mb = sum(p.stat().st_size for p in targets) / (1024 * 1024)
    print(f"[optimize_webp] Tìm thấy {len(targets)} tệp PNG >= {args.min_kb} KB (tổng {total_mb:.2f} MB)")
    if not args.apply or not targets:
        return 0

    from PIL import Image
    saved = 0
    for png in targets:
        webp = png.with_suffix(".webp")
        with Image.open(png) as img:
            img.save(webp, format="WEBP", quality=args.quality, method=6)
        saved += max(0, png.stat().st_size - webp.stat().st_size)
    print(f"[optimize_webp] Đã xuất {len(targets)} tệp .webp, tiết kiệm {saved / (1024 * 1024):.2f} MB")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
