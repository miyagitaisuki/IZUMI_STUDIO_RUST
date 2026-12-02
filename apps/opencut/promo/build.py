#!/usr/bin/env python3
"""Dựng video quảng bá / kỷ niệm từ `promo/<tên>/video.json` (xem promo/README.md). Không dùng cho bài giảng.

    python promo/build.py <tên> --stage stills   ảnh tĩnh từng cảnh để duyệt   -> promo/<tên>/stills/
    python promo/build.py <tên> --stage draft    nháp 960x540 có giọng và nhạc -> promo/<tên>/out/nhap.mp4
    python promo/build.py <tên> --stage final    bản 1920x1080, kiểm QC        -> promo/<tên>/out/<tên>.mp4

Chỉ dùng thư viện chuẩn.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import wave
from pathlib import Path

APP = Path(__file__).resolve().parents[1]
PROMO = APP / "promo"
INTRO = APP / "apps" / "intro"
PUBLIC = INTRO / "public"
LEAK_CLIP = PUBLIC / "illustrations" / "overlays" / "light_leak_warm.mp4"
LEAK_DIR = "_promo/leak"
LEAK_SECONDS = 3.2  # same as LEAK_SECONDS in _kit/src/parts.tsx
FPS = 30
FADE_OUT = 2.0

sys.path.insert(0, str(APP))


def load_spec(name: str) -> dict:
    path = PROMO / name / "video.json"
    if not path.is_file():
        raise SystemExit(f"[promo] thiếu {path}")
    return json.loads(path.read_text(encoding="utf-8"))


def spoken_text(jp: str) -> str:
    """The line as the voice reads it: no surrounding quote marks."""
    return jp.strip().strip("「」『』")


def total_seconds(spec: dict) -> float:
    return sum(shot["seconds"] for shot in spec["shots"])


def validate(spec: dict, public: Path = PUBLIC) -> list[str]:
    errors: list[str] = []
    people = spec.get("people", {})
    art = spec.get("art", "")
    seen: set[str] = set()
    if not spec.get("shots"):
        return ["thiếu `shots`"]
    for i, shot in enumerate(spec["shots"]):
        where = f"shots[{i}] {shot.get('id', '?')}"
        if not re.fullmatch(r"[a-z0-9-]+", str(shot.get("id", ""))) or shot.get("id") in seen:
            errors.append(f"{where}: `id` phải duy nhất, chỉ chữ thường, số, gạch nối")
        seen.add(shot.get("id"))
        if not shot.get("seconds", 0) > 0:
            errors.append(f"{where}: `seconds` phải lớn hơn 0")
        files = []
        if shot.get("type") == "art":
            files = [shot.get("file")]
            if not shot.get("camera") or shot["camera"][0].get("t") != 0:
                errors.append(f"{where}: `camera` cần mốc đầu ở t = 0")
            who = (shot.get("text") or {}).get("who")
            if who and who not in people:
                errors.append(f"{where}: không có người '{who}' trong `people`")
            for sprite in (shot.get("chibi") or {}).get("sprites", []):
                if not (public / sprite).is_file():
                    errors.append(f"{where}: thiếu sprite {sprite}")
        elif shot.get("type") == "quote":
            files = [shot.get("back"), shot.get("cutout")]
            if shot.get("who") not in people:
                errors.append(f"{where}: không có người '{shot.get('who')}' trong `people`")
            if not str(shot.get("jp", "")).strip() or not str(shot.get("vi", "")).strip():
                errors.append(f"{where}: cần `jp` và `vi`")
        else:
            errors.append(f"{where}: `type` phải là art hoặc quote")
        for name in files:
            if not name or not (public / art / name).is_file():
                errors.append(f"{where}: thiếu ảnh {art}/{name}")
    return errors


def sfx_events(spec: dict) -> list[dict]:
    """A whoosh just before every change of shot (where the white flash is)."""
    kind = spec.get("transition_sfx", "whoosh")
    events, start = [], 0.0
    for shot in spec["shots"][:-1]:
        start += shot["seconds"]
        events.append({"kind": kind, "atSec": round(start - 0.15, 3)})
    return events if kind else []


def prepare_leak() -> str:
    """Light-leak frames as pictures: decoding the clip inside Remotion failed at random."""
    target = PUBLIC / LEAK_DIR
    count = round(LEAK_SECONDS * FPS) + 1
    if not (target / f"f{count:04d}.jpg").is_file():
        target.mkdir(parents=True, exist_ok=True)
        subprocess.run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(LEAK_CLIP), "-vf", f"fps={FPS},scale=960:-2",
                        "-frames:v", str(count), "-q:v", "3", str(target / "f%04d.jpg")], check=True)
    return LEAK_DIR


def synthesize(name: str, spec: dict) -> dict[str, str]:
    """One voice file per quote shot, through the Izumi command catalogue (AivisSpeech)."""
    from scripts import izumi_client  # noqa: PLC0415

    voices: dict[str, str] = {}
    folder = PUBLIC / "_promo" / name
    folder.mkdir(parents=True, exist_ok=True)
    for shot in spec["shots"]:
        if shot["type"] != "quote":
            continue
        speaker = spec["people"][shot["who"]].get("voice")
        if not speaker:
            continue
        text = spoken_text(shot["jp"])
        target = folder / f"{shot['id']}.wav"
        stamp = target.with_suffix(".txt")
        key = f"{speaker}\n{text}"
        if not (target.is_file() and stamp.is_file() and stamp.read_text(encoding="utf-8") == key):
            output = f"promo_{name}_{shot['id']}".replace("-", "_")
            result = izumi_client.call("textts.assemble", {
                "filename": output, "engine": "aivis", "format": "wav",
                "segments": [{"type": "speech", "voice": speaker, "text": text}],
            })
            shutil.copyfile(result["files"]["audio"], target)
            stamp.write_text(key, encoding="utf-8")
            izumi_client.call("textts.delete_output", {"name": result["filename"]})  # keep the user's list clean
        with wave.open(str(target)) as audio:
            length = audio.getnframes() / audio.getframerate()
        spare = shot["seconds"] - shot.get("voiceAt", 1.5) - length
        print(f"[promo] giọng {shot['id']}: {length:.1f} s, còn dư {spare:.1f} s")
        if spare < 0.3:
            raise SystemExit(f"[promo] {shot['id']}: giọng dài {length:.1f} s không vừa cảnh {shot['seconds']} s")
        voices[shot["id"]] = f"_promo/{name}/{shot['id']}.wav"
    return voices


def run(command: list[str], cwd: Path) -> None:
    if subprocess.run(command, cwd=cwd, check=False).returncode != 0:
        raise SystemExit(f"[promo] lệnh lỗi: {' '.join(command[:3])} ...")


def build(name: str, stage: str) -> Path:
    spec = load_spec(name)
    errors = validate(spec)
    if errors:
        raise SystemExit("[promo] video.json chưa đúng:\n  " + "\n  ".join(errors))
    folder = PROMO / name
    out = folder / "out"
    out.mkdir(parents=True, exist_ok=True)
    voices = synthesize(name, spec) if stage != "stills" else {}
    props = out / "props.json"
    props.write_text(json.dumps({"spec": spec, "voices": voices, "leak": prepare_leak()}, ensure_ascii=False), encoding="utf-8")
    node = os.environ.get("OPENCUT_NODE") or shutil.which("node")  # same runtime as the lesson render
    if not node:
        raise SystemExit("[promo] cần Node.js 22+ trên PATH (hoặc biến OPENCUT_NODE)")
    render = [node, str(PROMO / "_kit" / "render.ts"), str(props), stage]
    if stage == "stills":
        run([*render, str(folder / "stills")], INTRO)
        return folder / "stills"

    raw = out / f"{stage}.raw.mp4"
    run([*render, str(raw)], INTRO)
    events = out / "sfx-events.json"
    events.write_text(json.dumps(sfx_events(spec)), encoding="utf-8")
    mixed = out / f"{stage}.mixed.mp4"
    music = spec.get("music", {})
    mix = [sys.executable, str(APP / "scripts" / "lesson_audio.py"), "mix", str(raw), "-o", str(mixed),
           "--sfx-events", str(events)]
    if music.get("file"):
        mix += ["--bgm", str(APP / music["file"]), "--music-db", str(music.get("db", -7))]
    run(mix, APP)

    final = out / ("nhap.mp4" if stage == "draft" else f"{name}.mp4")
    start = max(0.0, total_seconds(spec) - FADE_OUT)
    # The second AAC pass overshoots the mix's peak ceiling, so limit to -2 dBFS (QC wants <= -1 dBTP).
    audio = f"aresample=48000,afade=t=out:st={start}:d={FADE_OUT},alimiter=limit=0.79:level=false"
    run(["ffmpeg", "-loglevel", "error", "-y", "-i", str(mixed), "-c:v", "copy", "-af", audio,
         "-c:a", "aac", "-b:a", "192k", "-movflags", "+faststart", str(final)], APP)
    raw.unlink()
    mixed.unlink()
    if stage == "final":
        run([sys.executable, str(APP / "scripts" / "lesson_qc.py"), "video", str(final)], APP)
    return final


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("name", help="thư mục trong promo/, ví dụ trailer-kenh")
    parser.add_argument("--stage", choices=("stills", "draft", "final"), default="stills")
    args = parser.parse_args(argv)
    print(build(args.name, args.stage))
    return 0


if __name__ == "__main__":
    sys.exit(main())
