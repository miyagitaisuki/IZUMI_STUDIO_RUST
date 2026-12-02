"""What media is on disk right now, so nobody has to remember asset names. Stdlib only.

Scans folders; nothing to register. Used by `pipeline/1_get_brief.py` (build/assets.md) and
`python -m scripts.vislib assets`.
"""
from __future__ import annotations

import os
from pathlib import Path

OPENCUT = Path(__file__).resolve().parents[2]
PUBLIC = OPENCUT / "apps/intro/public"
IMAGES = (".webp", ".png", ".jpg", ".jpeg", ".svg")
AUDIO = (".mp3", ".m4a", ".ogg", ".wav")

# (title, folder, extensions, how to use it)
GROUPS = (
    ("Ảnh nền", PUBLIC / "scenes/background", IMAGES, 'background="scenes/background/<file>"'),
    ("Ảnh nền anime (SD)", PUBLIC / "illustrations/anime_bg_sd15_v1", IMAGES, 'background="illustrations/anime_bg_sd15_v1/<file>"'),
    ("B-roll / loop / hook", PUBLIC / "video", (".mp4", ".webm"), 'background="video/<đường dẫn>"'),
    ("Video intro", PUBLIC / "scenes/intro", (".mp4",), 'video_bg="scenes/intro/<file>"'),
    ("Video outro", PUBLIC / "scenes/outro", (".mp4",), 'video_bg="scenes/outro/<file>"'),
    ("Nhân vật Izumi (trang phục/pose)", PUBLIC / "izumi-vn", IMAGES, 'outfit="<thư mục>", sprite="<pose>.png" (bỏ tiền tố O01_)'),
    ("Nhân vật phụ", PUBLIC / "cast", IMAGES, 'sprite="cast/<đường dẫn>"'),
    ("Minh họa khác", PUBLIC / "illustrations", IMAGES, '"illustrations/<đường dẫn>"'),
    ("Nhạc nền", OPENCUT / "assets/audio/bgm", AUDIO, '"bgm": "<mood hoặc tên file>" trong storyboard.json (chỉ lyria_*)'),
    ("Đồ vật 3D", OPENCUT.parents[1] / "packages/izumi_blender/assets/props", (".glb", ".gltf", ".obj"),
     "props trong blender_shots/*.json (đường dẫn file)"),
)
_LISTED_ELSEWHERE = ("anime_bg_sd15_v1",)  # has its own group above


def scan_group(folder: Path, extensions: tuple[str, ...]) -> list[tuple[str, float]]:
    """`(relative path, mtime)`, one entry per name: webp wins over png/jpg of the same picture."""
    best: dict[str, tuple[int, str, float]] = {}
    for base, dirs, files in os.walk(folder, followlinks=True):
        if folder == PUBLIC / "illustrations":
            dirs[:] = [d for d in dirs if d not in _LISTED_ELSEWHERE]
        for name in files:
            ext = os.path.splitext(name)[1].lower()
            if ext not in extensions:
                continue
            path = Path(base) / name
            rel = path.relative_to(folder).as_posix()
            key, rank = os.path.splitext(rel)[0], extensions.index(ext)
            if key not in best or rank < best[key][0]:
                best[key] = (rank, rel, path.stat().st_mtime)
    return sorted((rel, mtime) for _, rel, mtime in best.values())


def scan() -> list[tuple[str, str, list[tuple[str, float]]]]:
    return [(title, usage, scan_group(folder, ext)) for title, folder, ext, usage in GROUPS]


def newest(groups: list[tuple[str, str, list[tuple[str, float]]]], limit: int = 15) -> list[str]:
    items = [(mtime, title, rel) for title, _, files in groups for rel, mtime in files]
    return [f"{title}: `{rel}`" for _, title, rel in sorted(items, reverse=True)[:limit]]


def _compact(files: list[tuple[str, float]]) -> list[str]:
    """One line per folder so hundreds of files stay readable."""
    folders: dict[str, list[str]] = {}
    for rel, _ in files:
        folder, _, name = rel.rpartition("/")
        folders.setdefault(folder, []).append(name)
    return [f"- {f'`{folder}/`: ' if folder else ''}{', '.join(names)}" for folder, names in folders.items()]


def markdown() -> str:
    groups = scan()
    lines = ["# Asset đang có trên máy (tự quét, không cần khai báo)", "", "## Mới thêm gần đây",
             *[f"- {item}" for item in newest(groups)], ""]
    for title, usage, files in groups:
        lines += [f"## {title} ({len(files)})", f"Dùng: `{usage}`", *_compact(files), ""]
    return "\n".join(lines)
