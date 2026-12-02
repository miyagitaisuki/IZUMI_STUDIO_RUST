"""Generate royalty-free BGM tracks for OpenCut IMEJI using Lyria 3.5 / Lyria 3 Clip.

Usage:
  python tools/media_gen/gen_bgm.py --dry-run --all
  python tools/media_gen/gen_bgm.py --track lofi_study_warm
  python tools/media_gen/gen_bgm.py --all
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import sys
from pathlib import Path

from _common import ROOT, load_env_if_needed

CATALOG_PATH = Path(__file__).resolve().parent / "catalog.json"
BGM_DIR = ROOT / "assets" / "audio" / "bgm"
CREDITS_PATH = ROOT / "assets" / "audio" / "CREDITS.md"


def update_audio_credits(generated: list[dict[str, str]]) -> None:
    """Append newly generated Lyria BGM entries to assets/audio/CREDITS.md idempotently."""
    if not generated:
        return
    existing = CREDITS_PATH.read_text(encoding="utf-8") if CREDITS_PATH.exists() else "# Audio credits\n\n"
    section_header = "## Lyria AI-generated BGM (royalty-free)"
    if section_header not in existing:
        existing = existing.rstrip() + f"\n\n{section_header}\n\n"

    lines_to_add: list[str] = []
    for item in generated:
        marker = f"`bgm/{item['filename']}`"
        if marker not in existing:
            lines_to_add.append(
                f"- {marker}: {item['mood']} (generated via `{item['model']}`, instrumental)."
            )
    if lines_to_add:
        CREDITS_PATH.write_text(
            existing.rstrip() + "\n" + "\n".join(lines_to_add) + "\n",
            encoding="utf-8",
        )


def main() -> int:
    parser = argparse.ArgumentParser(description="Generate BGM library for OpenCut via Lyria 3.5.")
    parser.add_argument("--track", action="append", help="Track ID from catalog.json (repeatable).")
    parser.add_argument("--all", action="store_true", help="Generate all BGM tracks in catalog.json.")
    parser.add_argument("--overwrite", action="store_true", help="Regenerate even if output file exists.")
    parser.add_argument("--dry-run", action="store_true", help="Print planned actions without calling API.")
    args = parser.parse_args()

    catalog = json.loads(CATALOG_PATH.read_text(encoding="utf-8"))
    tracks = catalog["bgm"]
    if not args.all and not args.track:
        parser.error("Specify --all or at least one --track <id>.")

    selected = tracks if args.all else [t for t in tracks if t["id"] in set(args.track or [])]
    if not selected:
        print("No matching track IDs found in catalog.json.", file=sys.stderr)
        return 1

    BGM_DIR.mkdir(parents=True, exist_ok=True)

    if args.dry_run:
        for item in selected:
            out_path = BGM_DIR / item["filename"]
            status = "SKIP (exists)" if out_path.exists() and not args.overwrite else "WOULD_GENERATE"
            print(f"[DRY-RUN] {status} | {item['id']} | model={item['model']} -> {out_path}")
        return 0

    load_env_if_needed()
    if not os.environ.get("GEMINI_API_KEY"):
        print("Error: GEMINI_API_KEY is not set (checked environment and .env).", file=sys.stderr)
        return 1

    from google import genai  # lazy import so --dry-run stays fast

    client = genai.Client(http_options={"api_version": "v1beta"})
    generated: list[dict[str, str]] = []

    for item in selected:
        out_path = BGM_DIR / item["filename"]
        if out_path.exists() and not args.overwrite:
            print(f"[SKIP] {out_path} already exists (use --overwrite to regenerate).")
            continue

        print(f"[GEN] {item['id']} ({item['model']}) -> {out_path.name} ...")
        interaction = client.interactions.create(
            model=item["model"],
            input=item["prompt"],
        )
        audio = getattr(interaction, "output_audio", None)
        if not audio or not getattr(audio, "data", None):
            print(f"[ERR] No audio returned for {item['id']}.", file=sys.stderr)
            continue

        raw_bytes = audio.data if isinstance(audio.data, bytes) else base64.b64decode(audio.data)
        out_path.write_bytes(raw_bytes)
        print(f"[OK] Saved {out_path} ({len(raw_bytes) // 1024} KB)")
        generated.append(item)

    update_audio_credits(generated)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
