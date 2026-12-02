#!/usr/bin/env python3
"""Background music and sound effects for a lesson video (needs ffmpeg).

  python scripts/lesson_audio.py make                       # makes assets/audio/{bgm,sfx}/*.wav (once)
  python scripts/lesson_audio.py mix lesson.mp4 -o out.mp4 [--markers lesson.markers.json] [--bgm FILE]

A music file dropped into assets/audio/bgm/ (mp3, m4a, ogg) is used in place of the generated pad,
looped to the video's length; its licence is yours to check (it is git-ignored, so it never leaves your machine).

`make` synthesises everything with ffmpeg's own generators: a soft looping chord pad
and two short sounds (chapter chime, scene whoosh). Nothing is downloaded or sampled,
so there is no licence to carry: the files are CC0 (public domain) by the author of
this repository. See assets/audio/CREDITS.md. To use a recorded track instead,
pass `--bgm FILE` (check its licence, and add it to CREDITS.md).

`mix` lays the music under the voice and ducks it while someone speaks
(sidechain compression), adds the chime at each chapter marker, then normalises
the result to -16 LUFS. The picture is copied, not re-encoded.
"""
from __future__ import annotations

import os
import argparse
import json
import shutil
import zlib
import subprocess
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
ASSETS = REPO / "assets" / "audio"
BGM = ASSETS / "bgm" / "soft-pad.wav"
CHIME = ASSETS / "sfx" / "chime.wav"
WHOOSH = ASSETS / "sfx" / "whoosh.wav"
CHALK = ASSETS / "sfx" / "chalk.wav"
POP = ASSETS / "sfx" / "pop.wav"
CLICK = ASSETS / "sfx" / "click.wav"
TING = ASSETS / "sfx" / "ting.wav"
CAMERA_SHUTTER = ASSETS / "sfx" / "camera_shutter.wav"
SUB_BASS_DROP = ASSETS / "sfx" / "sub_bass_drop.wav"
UI_WINDOW_SNAP = ASSETS / "sfx" / "ui_window_snap.wav"
ANIME_SPEED_WHOOSH = ASSETS / "sfx" / "anime_speed_whoosh.wav"
ETHEREAL_SWELL = ASSETS / "sfx" / "ethereal_swell.wav"
IMPACT_FLASH_HIT = ASSETS / "sfx" / "impact_flash_hit.wav"
EXTRA_SFX_FILES = {
    "camera_shutter": CAMERA_SHUTTER,
    "sub_bass_drop": SUB_BASS_DROP,
    "ui_window_snap": UI_WINDOW_SNAP,
    "anime_speed_whoosh": ANIME_SPEED_WHOOSH,
    "ethereal_swell": ETHEREAL_SWELL,
    "impact_flash_hit": IMPACT_FLASH_HIT,
}
LUFS = -16.0
# The music chain, shared with scripts/measure_ducking.py: every track lands at the same level, then the voice
# (the key) pulls it down while someone speaks.
MUSIC_FILTER = "loudnorm=I=-30:TP=-3:LRA=7,volume={music_db}dB"
DUCK_FILTER = "sidechaincompress=threshold={threshold}:ratio={ratio}:attack=120:release=1400:makeup=1"
DUCK_RATIO = 3.5  # gentle 6-8 dB ducking with slow attack/release to avoid pumping
DUCK_THRESHOLD = 0.025


class AudioError(RuntimeError):
    pass


def ffmpeg() -> str:
    path = os.environ.get("OPENCUT_FFMPEG") or shutil.which("ffmpeg")
    if not path:
        raise AudioError("ffmpeg not found on PATH")
    return path


def run(cmd: list[str]) -> subprocess.CompletedProcess:
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        raise AudioError(f"{Path(cmd[0]).name} failed:\n{done.stderr.strip()[-800:]}")
    return done


def make() -> list[Path]:
    """Chord pad (C - Am - F - G, 8 s each, 32 s loop), chime and whoosh."""
    exe = ffmpeg()
    for d in (BGM.parent, CHIME.parent):
        d.mkdir(parents=True, exist_ok=True)
    chords = [(261.63, 329.63, 392.00), (220.00, 261.63, 329.63), (174.61, 220.00, 261.63), (196.00, 246.94, 293.66)]
    inputs: list[str] = []
    filters: list[str] = []
    for i, chord in enumerate(chords):
        for j, f in enumerate(chord):
            inputs += ["-f", "lavfi", "-t", "8.5", "-i", f"sine=frequency={f}:sample_rate=44100"]
        n = len(chord)
        base = i * n
        filters.append(
            "".join(f"[{base + k}:a]" for k in range(n))
            + f"amix=inputs={n}:normalize=0,afade=t=in:d=1.5,afade=t=out:st=7:d=1.5,volume=0.5[c{i}]"
        )
    filters.append("".join(f"[c{i}]" for i in range(len(chords))) + f"concat=n={len(chords)}:v=0:a=1,"
                   "lowpass=f=1800,tremolo=f=0.25:d=0.3,aecho=0.8:0.6:420:0.3,volume=5.2,alimiter=limit=0.8[out]")
    run([exe, "-y", "-loglevel", "error", *inputs, "-filter_complex", ";".join(filters), "-map", "[out]", "-ar", "44100", "-ac", "2", str(BGM)])
    # Chime: two soft bells (C6, E6) with a quick decay.
    run([exe, "-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=1046.5:sample_rate=44100:duration=0.9",
         "-f", "lavfi", "-i", "sine=frequency=1318.5:sample_rate=44100:duration=0.9",
         "-filter_complex", "[0:a][1:a]amix=inputs=2:normalize=0,afade=t=in:d=0.01,afade=t=out:st=0.05:d=0.85,volume=0.5[o]",
         "-map", "[o]", "-ac", "2", str(CHIME)])
    # Whoosh: a short burst of noise swept upward.
    run([exe, "-y", "-loglevel", "error", "-f", "lavfi", "-i", "anoisesrc=d=0.6:c=pink:r=44100:a=0.5",
         "-af", "highpass=f=400,lowpass=f=5000,afade=t=in:d=0.25,afade=t=out:st=0.25:d=0.35,volume=0.4", "-ac", "2", str(WHOOSH)])
    # Pop: soft UI bubble pop for accents/cards (CC0).
    run([exe, "-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=520:sample_rate=44100:duration=0.11",
         "-af", "afade=t=in:d=0.008,afade=t=out:st=0.02:d=0.09,volume=0.35", "-ac", "2", str(POP)])
    # Click: crisp subtle UI tick (CC0).
    run([exe, "-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=1400:sample_rate=44100:duration=0.045",
         "-af", "afade=t=in:d=0.003,afade=t=out:st=0.008:d=0.037,volume=0.28", "-ac", "2", str(CLICK)])
    # Ting: bright two-note bell for a right answer (CC0).
    run([exe, "-y", "-loglevel", "error", "-f", "lavfi", "-i", "sine=frequency=1568:sample_rate=44100:duration=0.5",
         "-f", "lavfi", "-i", "sine=frequency=2093:sample_rate=44100:duration=0.6",
         "-filter_complex", "[1:a]adelay=90|90[b];[0:a][b]amix=inputs=2:normalize=0,afade=t=in:d=0.005,afade=t=out:st=0.08:d=0.5,volume=0.4[o]",
         "-map", "[o]", "-ac", "2", str(TING)])
    credits = ASSETS / "CREDITS.md"
    marker = "A recorded track passed with `--bgm` is not covered by this: add its source and licence below.\n"
    # Keep every credit added below the marker (Lyria BGM, recorded tracks): only the generated part is rewritten.
    tail = ""
    if credits.is_file():
        old_text = credits.read_text(encoding="utf-8")
        if marker in old_text:
            tail = old_text.split(marker, 1)[1]
    credits.write_text(
        "# Audio credits\n\n"
        "Generated by `scripts/lesson_audio.py make` with ffmpeg's built-in generators (sine, noise);\n"
        "no recording or third-party sample is used. Released as **CC0 1.0** (public domain).\n\n"
        "- `bgm/soft-pad.wav`: chord pad loop, 34 s.\n- `sfx/chime.wav`: chapter chime.\n- `sfx/whoosh.wav`: scene whoosh.\n- `sfx/pop.wav`: UI pop.\n- `sfx/click.wav`: UI click.\n\n"
        + marker + tail,
        encoding="utf-8",
    )
    return [BGM, CHIME, WHOOSH, POP, CLICK]


def chapter_times(markers: Path | None) -> list[float]:
    if not markers or not markers.exists():
        return []
    data = json.loads(markers.read_text(encoding="utf-8"))
    items = data.get("markers", data) if isinstance(data, dict) else data
    return sorted(float(m.get("time", m.get("at", 0))) for m in items if m.get("kind") == "chapter")


def user_music(mood: str | None = None, seed: str | None = None) -> Path | None:
    """Pick an official Google Lyria BGM file from assets/audio/bgm/."""
    found = sorted(p for ext in ("mp3", "m4a", "ogg") for p in BGM.parent.glob(f"*.{ext}"))
    if not found:
        return None
    lyria = [p for p in found if p.name.startswith("lyria_")]
    pool = lyria or found
    if mood:
        key = mood.strip().lower()
        for ext in (".mp3", ".m4a", ".ogg", ".wav"):
            if key.endswith(ext):
                key = key[:-len(ext)]
                break
        if key == "shorts":
            matched = [p for p in pool if "_30s" in p.stem.lower()]
        elif key == "long":
            matched = [p for p in pool if "_30s" not in p.stem.lower()]
        else:
            matched = [p for p in pool if key in p.stem.lower()]
        if matched:
            pool = matched
    if seed and len(pool) > 1:
        return pool[zlib.crc32(seed.encode("utf-8")) % len(pool)]
    return pool[0]


def chalk_events(path: Path | None) -> list[tuple[float, float]]:
    if not path or not path.exists():
        return []
    data = json.loads(path.read_text(encoding="utf-8"))
    items = data.get("events", []) if isinstance(data, dict) else data if isinstance(data, list) else []
    out: list[tuple[float, float]] = []
    for it in items:
        if not isinstance(it, dict):
            continue
        start = float(it.get("startSec", 0.0))
        dur = float(it.get("durationSec", 0.0))
        if start >= 0 and dur > 0.05:
            out.append((start, min(dur, 10.0)))
    return out


def sfx_events(path: Path | None) -> list[tuple[float, str, str | None]]:
    if not path or not path.exists():
        return []
    data = json.loads(path.read_text(encoding="utf-8"))
    items = data.get("events", []) if isinstance(data, dict) else data if isinstance(data, list) else []
    out: list[tuple[float, str, str | None]] = []
    for it in items:
        if not isinstance(it, dict):
            continue
        start = float(it.get("startSec", it.get("atSec", -1.0)))
        kind = str(it.get("kind", "pop")).lower()
        custom_file = it.get("file") or it.get("path")
        if start >= 0 and (kind in ("pop", "click", "whoosh", "ting", *EXTRA_SFX_FILES) or (custom_file and Path(str(custom_file)).is_file())):
            out.append((start, kind, str(custom_file) if custom_file else None))
    return out


def mix(video: Path, out: Path, bgm: Path | None, markers: Path | None, music_db: float = -7.0, duck_ratio: float = DUCK_RATIO, duck_threshold: float = DUCK_THRESHOLD, mood: str | None = None, ink_events: Path | None = None, sfx_events_path: Path | None = None, bgm_delay_s: float = 0.0) -> Path:
    exe = ffmpeg()
    bgm = bgm or user_music(mood=mood, seed=video.stem) or BGM
    if bgm == BGM and not bgm.exists():
        make()
    times = [t for t in chapter_times(markers) if t > 0.5]
    chalks = chalk_events(ink_events) if CHALK.exists() else []
    sfxs = sfx_events(sfx_events_path)
    if sfxs and (not POP.exists() or not CLICK.exists() or not WHOOSH.exists()):
        make()
    cmd = [exe, "-y", "-loglevel", "error", "-i", str(video), "-stream_loop", "-1", "-i", str(bgm)]
    next_idx = 2
    music_chain = MUSIC_FILTER.format(music_db=music_db)
    if bgm_delay_s > 0:
        delay_ms = int(round(bgm_delay_s * 1000))
        music_chain += f",aformat=channel_layouts=stereo,afade=t=in:st=0:d=0.4,adelay={delay_ms}|{delay_ms}"
    parts = [
        # voice twice: one copy goes to the mix, one steers the compressor
        "[0:a]asplit=2[voice][key]",
        f"[1:a]{music_chain}[music]",
        f"[music][key]{DUCK_FILTER.format(ratio=duck_ratio, threshold=duck_threshold)}[ducked]",
    ]
    layers = ["[voice]", "[ducked]"]
    if times:
        cmd += ["-i", str(CHIME if CHIME.exists() else make()[1])]
        chime_idx = next_idx
        next_idx += 1
        n = len(times)
        parts.append(f"[{chime_idx}:a]volume=-12dB,asplit={n}" + "".join(f"[s{i}]" for i in range(n)))
        for i, t in enumerate(times):
            parts.append(f"[s{i}]adelay={int(t * 1000)}|{int(t * 1000)}[d{i}]")
            layers.append(f"[d{i}]")
    if chalks:
        cmd += ["-stream_loop", "-1", "-i", str(CHALK)]
        chalk_idx = next_idx
        next_idx += 1
        m = len(chalks)
        parts.append(f"[{chalk_idx}:a]volume=-14dB,asplit={m}" + "".join(f"[c{i}]" for i in range(m)))
        for i, (start, dur) in enumerate(chalks):
            offset = (i * 3) % 30
            fade_out_st = max(0.0, dur - 0.03)
            delay_ms = int(start * 1000)
            parts.append(
                f"[c{i}]atrim=start={offset}:duration={dur:.3f},asetpts=PTS-STARTPTS,"
                f"afade=t=in:st=0:d=0.03,afade=t=out:st={fade_out_st:.3f}:d=0.03,"
                f"adelay={delay_ms}|{delay_ms}[cd{i}]"
            )
            layers.append(f"[cd{i}]")
    if sfxs:
        sfx_files = {"pop": POP, "click": CLICK, "whoosh": WHOOSH, "ting": TING, **EXTRA_SFX_FILES}
        for kind, sfx_file in sfx_files.items():
            kind_times = [t for t, k, f in sfxs if k == kind and not f]
            if not kind_times or not sfx_file.exists():
                continue
            cmd += ["-i", str(sfx_file)]
            sfx_idx = next_idx
            next_idx += 1
            k_len = len(kind_times)
            vol = "-16dB" if kind == "whoosh" else "-14dB"
            parts.append(f"[{sfx_idx}:a]volume={vol},asplit={k_len}" + "".join(f"[x{kind}{i}]" for i in range(k_len)))
            for i, t in enumerate(kind_times):
                parts.append(f"[x{kind}{i}]adelay={int(t * 1000)}|{int(t * 1000)}[xd{kind}{i}]")
                layers.append(f"[xd{kind}{i}]")
        # Custom SFX files (e.g. generated by IMEJI v2)
        custom_groups: dict[str, list[float]] = {}
        for t, _k, f in sfxs:
            if f and Path(f).is_file():
                custom_groups.setdefault(f, []).append(t)
        for c_idx, (c_path, c_times) in enumerate(custom_groups.items()):
            cmd += ["-i", c_path]
            sfx_idx = next_idx
            next_idx += 1
            c_len = len(c_times)
            parts.append(f"[{sfx_idx}:a]volume=-14dB,asplit={c_len}" + "".join(f"[xc{c_idx}_{i}]" for i in range(c_len)))
            for i, t in enumerate(c_times):
                parts.append(f"[xc{c_idx}_{i}]adelay={int(t * 1000)}|{int(t * 1000)}[xcd{c_idx}_{i}]")
                layers.append(f"[xcd{c_idx}_{i}]")
    parts.append("".join(layers) + f"amix=inputs={len(layers)}:duration=first:normalize=0,"
                 f"loudnorm=I={LUFS}:TP=-1.0:LRA=11[a]")
    cmd += ["-filter_complex", ";".join(parts), "-map", "0:v", "-map", "[a]", "-c:v", "copy", "-c:a", "aac", "-b:a", "192k", "-shortest", str(out)]
    run(cmd)
    return out


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("make", help="Synthesise the music and sound effects (once)")
    m = sub.add_parser("mix", help="Music under the voice (ducked), chapter chimes, -16 LUFS")
    m.add_argument("video")
    m.add_argument("-o", "--out", required=True)
    m.add_argument("--markers", help="<name>.markers.json: a chime at each chapter")
    m.add_argument("--bgm", help="A music file to use instead of the generated pad")
    m.add_argument("--mood", help="Auto-pick Lyria BGM by mood (e.g. long, shorts, upbeat, vn, clubroom)")
    m.add_argument("--music-db", type=float, default=-7.0, help="Music level before ducking, relative to -30 LUFS (default -7.0)")
    m.add_argument("--duck-threshold", type=float, default=DUCK_THRESHOLD, help="Sidechain threshold, linear 0-1 (default 0.025)")
    m.add_argument("--duck-ratio", type=float, default=DUCK_RATIO, help="Compressor ratio of the ducking (default 3.5; lower ducks less)")
    m.add_argument("--ink-events", help="<name>.ink-events.json: chalk SFX at each ink stroke")
    m.add_argument("--sfx-events", help="<name>.sfx-events.json: pop/click/whoosh SFX at keyframes")
    m.add_argument("--bgm-delay", type=float, default=0.0, help="Delay BGM start in seconds (e.g. 6.0 to skip brand intro)")
    args = parser.parse_args(argv)
    try:
        if args.command == "make":
            for p in make():
                print(p)
        else:
            print(mix(Path(args.video), Path(args.out), Path(args.bgm) if args.bgm else None,
                      Path(args.markers) if args.markers else None, args.music_db, args.duck_ratio, args.duck_threshold,
                      mood=args.mood, ink_events=Path(args.ink_events) if args.ink_events else None,
                      sfx_events_path=Path(args.sfx_events) if args.sfx_events else None,
                      bgm_delay_s=args.bgm_delay))
        return 0
    except AudioError as error:
        print(f"error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
