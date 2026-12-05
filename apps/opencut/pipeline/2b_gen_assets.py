#!/usr/bin/env python3
"""Stage 2b — IMEJI v2 Local Asset Generation (`pipeline/2b_gen_assets.py`).

Runs after Stage 2 (`2_gate_director.py` PASS) and before Stage 3 (`make_visuals.py`).
Reads `<lesson_dir>/storyboard.json`, generates any declared `image_prompt` /
`image_prompts` and `sfx_prompts` via IMEJI v2 (`http://127.0.0.1:8002`), writes
`<lesson_dir>/build/imeji_assets.json`, and appends an asset summary to
`<lesson_dir>/build/filtered_api_docs.md` so the Stage 3 Coder can reference them.
(Official BGM uses Google Lyria in `assets/audio/bgm/lyria_*.mp3`, never IMEJI v2.)

Usage:
  python pipeline/2b_gen_assets.py lessons/minna-15
  python pipeline/2b_gen_assets.py lessons/minna-15 --dry-run
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
from pathlib import Path
import sys
from typing import Any

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))

from scripts import imeji_v2  # noqa: E402

_DOCS_MARKER = "## 4. Assets từ IMEJI v2 (`build/imeji_assets.json`)"


def _verify_approved(lesson_dir: Path) -> tuple[bool, str]:
    sb_path = lesson_dir / "storyboard.json"
    hash_path = lesson_dir / "build" / ".approved_hash"
    if not sb_path.exists():
        return False, f"missing {sb_path}"
    if not hash_path.exists():
        return False, f"missing {hash_path} — run `python pipeline/2_gate_director.py {sb_path}` first"
    try:
        approved = json.loads(hash_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return False, f"corrupt .approved_hash: {exc}"
    actual = hashlib.sha256(sb_path.read_bytes()).hexdigest()
    if actual != approved.get("storyboard_sha256"):
        return False, f"storyboard.json modified since approval — re-run `python pipeline/2_gate_director.py {sb_path}`"
    return True, "ok"


def _append_assets_to_filtered_docs(lesson_dir: Path, manifest: dict[str, Any]) -> None:
    docs_path = lesson_dir / "build" / "filtered_api_docs.md"
    if not docs_path.exists():
        return
    raw = docs_path.read_text(encoding="utf-8")
    if _DOCS_MARKER in raw:
        raw = raw.split(_DOCS_MARKER)[0].rstrip() + "\n"

    lines = [
        "",
        _DOCS_MARKER,
        "- Không cần tự tạo lại đường dẫn — dùng trực tiếp `remotion_src` dưới đây trong `image_scene(...)` hoặc `background`:",
    ]
    for sid, imgs in (manifest.get("images") or {}).items():
        for idx, im in enumerate(imgs):
            if im.get("remotion_src"):
                cap = f" ({im['caption']})" if im.get("caption") else ""
                lines.append(f"- **Image `{sid}`[{idx}]{cap}:** `src=\"{im['remotion_src']}\"`")
    for sid, sfxs in (manifest.get("sfx") or {}).items():
        for s in sfxs:
            if s.get("disk_path"):
                lines.append(f"- **SFX `{sid}` (`{s.get('key')}`):** `{s['disk_path']}`")

    if len(lines) > 3:
        docs_path.write_text(raw + "\n".join(lines) + "\n", encoding="utf-8")


def _run_rust_engine(lesson_dir: Path, *, dry_run: bool, keep_vram: bool) -> int:
    """Gọi bản Rust `izumi pipeline assets2b`. Cổng duyệt và ghi file do Rust làm; Python chỉ chuyển tiếp mã thoát."""
    binary = os.environ.get("IZUMI_RUST_BIN", "izumi")
    cmd = [binary, "pipeline", "assets2b", str(lesson_dir)]
    if dry_run:
        cmd.append("--dry-run")
    if keep_vram:
        cmd.append("--keep-vram")
    try:
        return subprocess.run(cmd, cwd=REPO, check=False).returncode
    except FileNotFoundError:
        print(f"[2b_gen_assets] FAIL: không tìm thấy '{binary}' (đặt IZUMI_RUST_BIN)", file=sys.stderr)
        return 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("target", help="Path to <lesson_dir> or <lesson_dir>/storyboard.json")
    parser.add_argument("--dry-run", action="store_true", help="Inspect asset requests without calling GPU generation")
    parser.add_argument("--keep-vram", action="store_true", help="Do not call /system/unload after batch completion")
    parser.add_argument(
        "--engine",
        choices=("python", "rust"),
        default="python",
        help="python: đường cũ (mặc định). rust: gọi `izumi pipeline assets2b` (Chặng 3 · 3.3), cùng đầu ra.",
    )
    args = parser.parse_args(argv)

    target = Path(args.target).resolve()
    lesson_dir = target.parent if target.name == "storyboard.json" else target

    if args.engine == "rust":
        return _run_rust_engine(lesson_dir, dry_run=args.dry_run, keep_vram=args.keep_vram)

    ok, msg = _verify_approved(lesson_dir)
    if not ok:
        print(f"[2b_gen_assets] FAIL: {msg}", file=sys.stderr)
        return 1

    res = imeji_v2.resolve_storyboard_assets(
        lesson_dir,
        dry_run=args.dry_run,
        unload=not args.keep_vram,
    )
    if not args.dry_run and res["has_requests"]:
        _append_assets_to_filtered_docs(lesson_dir, res["manifest"])

    print(
        f"[2b_gen_assets] OK: {lesson_dir.name} "
        f"(has_requests={res['has_requests']}, manifest={res['manifest_path']})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
