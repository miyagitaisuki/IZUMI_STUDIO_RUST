"""Generate reusable B-roll & dynamic Hooks for OpenCut IMEJI using Gemini Omni 1.2 Flash.

Outputs silent MP4 clips (audio stream stripped after generation) into:
  assets/video/hooks/{16x9,9x16}/
  assets/video/broll/{16x9,9x16}/

Usage:
  python tools/media_gen/gen_broll.py --dry-run --all --aspect both
  python tools/media_gen/gen_broll.py --id hook_tokyo_morning_commute --aspect 9:16
  python tools/media_gen/gen_broll.py --kind broll --aspect 16:9 --resolution 1080p
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

from _common import ROOT, load_env_if_needed

CATALOG_PATH = Path(__file__).resolve().parent / "catalog.json"
VIDEO_DIR = ROOT / "assets" / "video"
CREDITS_PATH = VIDEO_DIR / "CREDITS.md"
OMNI_MODEL = "gemini-omni-1.2-flash"


def strip_audio_inplace(mp4_path: Path) -> None:
    """Losslessly remove audio stream from generated clip so it never clashes with OpenCut audio."""
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        print("[WARN] ffmpeg not found; keeping original audio stream.", file=sys.stderr)
        return
    tmp_path = mp4_path.with_suffix(".silent.mp4")
    subprocess.run(
        [ffmpeg, "-y", "-loglevel", "error", "-i", str(mp4_path), "-an", "-c:v", "copy", str(tmp_path)],
        check=True,
    )
    tmp_path.replace(mp4_path)


def update_video_credits(generated: list[tuple[dict[str, object], str, Path]]) -> None:
    """Append newly generated Omni Flash video entries to assets/video/CREDITS.md idempotently."""
    if not generated:
        return
    existing = CREDITS_PATH.read_text(encoding="utf-8") if CREDITS_PATH.exists() else "# Video credits\n\n"
    lines_to_add: list[str] = []
    for item, aspect, out_path in generated:
        rel = out_path.relative_to(VIDEO_DIR).as_posix()
        marker = f"`{rel}`"
        if marker not in existing:
            lines_to_add.append(
                f"- {marker}: {item['topic']} ({aspect}, {item['duration']}s, generated via `gemini-omni-1.2-flash`, audio stripped)."
            )
    if lines_to_add:
        CREDITS_PATH.write_text(
            existing.rstrip() + "\n" + "\n".join(lines_to_add) + "\n",
            encoding="utf-8",
        )


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate B-roll & Hooks for OpenCut via Omni Flash.")
    parser.add_argument("--id", action="append", help="Catalog video ID (repeatable).")
    parser.add_argument("--kind", choices=["hooks", "broll"], help="Filter by asset kind.")
    parser.add_argument("--all", action="store_true", help="Generate all video items in catalog.json.")
    parser.add_argument("--aspect", choices=["16:9", "9:16", "both"], default="both", help="Target aspect ratio.")
    parser.add_argument("--resolution", choices=["360p", "720p", "1080p", "4k"], default="720p")
    parser.add_argument("--overwrite", action="store_true", help="Regenerate even if output exists.")
    parser.add_argument("--dry-run", action="store_true", help="Print planned actions without calling API.")
    args = parser.parse_args()

    catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    items = catalog["video"]

    if not args.all and not args.id and not args.kind:
        parser.error("Specify --all, --kind hooks|broll, or --id <id>.")

    selected = items
    if args.kind:
        selected = [x for x in selected if x["kind"] == args.kind]
    if args.id:
        wanted = set(args.id)
        selected = [x for x in selected if x["id"] in wanted]

    if not selected:
        print("No matching video items found in catalog.json.", file=sys.stderr)
        return 1

    aspects = ["16:9", "9:16"] if args.aspect == "both" else [args.aspect]

    if args.dry_run:
        for item in selected:
            for aspect in aspects:
                aspect_dir = aspect.replace(":", "x")
                out_path = VIDEO_DIR / str(item["kind"]) / aspect_dir / f"{item['id']}.mp4"
                status = "SKIP (exists)" if out_path.exists() and not args.overwrite else "WOULD_GENERATE"
                print(
                    f"[DRY-RUN] {status} | {item['id']} | {aspect} {args.resolution} {item['duration']}s -> {out_path}"
                )
        return 0

    load_env_if_needed()
    if not os.environ.get("GEMINI_API_KEY"):
        print("Error: GEMINI_API_KEY is not set (checked environment and .env).", file=sys.stderr)
        return 1

    from google import genai
    from google.genai import types

    client = genai.Client(http_options=types.HttpOptions(api_version="v1beta", timeout=600_000))

    generated: list[tuple[dict[str, object], str, Path]] = []
    for item in selected:
        for aspect in aspects:
            aspect_dir = aspect.replace(":", "x")
            out_path = VIDEO_DIR / str(item["kind"]) / aspect_dir / f"{item['id']}.mp4"
            out_path.parent.mkdir(parents=True, exist_ok=True)
            if out_path.exists() and not args.overwrite:
                print(f"[SKIP] {out_path} already exists (use --overwrite to regenerate).")
                continue

            print(f"[GEN] {item['id']} ({aspect}, {args.resolution}, {item['duration']}s) ...")
            interaction = client.interactions.create(
                model=OMNI_MODEL,
                input=[{"type": "text", "text": str(item["prompt"])}],
                response_format={
                    "type": "video",
                    "delivery": "uri",
                    "aspect_ratio": aspect,
                    "duration": f"{int(item['duration'])}s",
                    "resolution": args.resolution,
                },
            )
            output_video = getattr(interaction, "output_video", None)
            if not output_video or not getattr(output_video, "uri", None):
                print(f"[ERR] No video returned for {item['id']} ({aspect}).", file=sys.stderr)
                continue

            video_bytes = client.files.download(file=output_video.uri)
            out_path.write_bytes(video_bytes)
            strip_audio_inplace(out_path)
            print(f"[OK] Saved silent clip -> {out_path} ({out_path.stat().st_size // 1024} KB)")
            generated.append((item, aspect, out_path))

    update_video_credits(generated)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
