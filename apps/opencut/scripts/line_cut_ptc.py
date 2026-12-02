#!/usr/bin/env python3
"""Programmatic Tool Calling (PTC) wrapper for `line_cut` in OpenCut_IMEJI (stdlib only).

Provides a typed Python API and CLI for OpenCut scripts (`opencut_ptc.py`,
`lesson_jobs.py`, etc.) to build, validate, render alpha overlays, inspect
sound events, and attach `ink` annotations to `<lesson>.visuals.json`.

Environment:
  LINE_CUT_DIR     Path to the `line_cut` repository (auto-detected sibling by default).
  LINE_CUT_CHROME  Path to Chrome/Edge executable for Remotion rendering.
  REMOTION_BROWSER Fallback browser executable path.
"""
from __future__ import annotations

import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parent.parent
DEFAULT_LINE_CUT_CANDIDATES = (
    REPO.parent.parent / "packages" / "line_cut",  # merged repo izumi-studio (bun workspace, P1)
    REPO.parent / "line_cut",
    REPO / "apps" / "intro" / "node_modules" / "line_cut",
)
CHROME_CANDIDATES = (
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
)

INK_PRESETS = ("chalk-white", "chalk-yellow")
INK_TOOLS = ("chalk", "marker", "pen")
MARK_KINDS = ("underline", "circle", "arrow", "highlight")
ARROW_FROM = ("left", "right", "top", "bottom")
FORMATS = ("landscape", "shorts")
RENDER_FORMATS = ("webm", "mov", "png")


class LineCutError(RuntimeError):
    """Raised when `line_cut` configuration, validation, or rendering fails."""


@dataclass
class CheckResult:
    ok: bool
    items: int = 0
    frames: int = 0
    fps: int = 30
    warnings: list[str] = field(default_factory=list)
    errors: list[str] = field(default_factory=list)


@dataclass
class SoundEvent:
    index: int
    type: str
    tool: str
    start_sec: float
    duration_sec: float


@dataclass
class RenderResult:
    dry_run: bool
    scene_path: Path
    out_dir: Path
    outputs: dict[str, Path]
    events_path: Path
    events: list[SoundEvent] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)


def find_line_cut_dir() -> Path:
    env = os.environ.get("LINE_CUT_DIR")
    if env:
        p = Path(env).expanduser().resolve()
        if (p / "src" / "cli.ts").exists():
            return p
        raise LineCutError(f"LINE_CUT_DIR does not contain src/cli.ts: {p}")
    for cand in DEFAULT_LINE_CUT_CANDIDATES:
        if (cand / "src" / "cli.ts").exists():
            return cand.resolve()
    raise LineCutError("Cannot locate `line_cut` repo. Set LINE_CUT_DIR or place it next to OpenCut_IMEJI.")


def find_chrome() -> str | None:
    for key in ("LINE_CUT_CHROME", "REMOTION_BROWSER"):
        val = os.environ.get(key)
        if val and Path(val).exists():
            return val
    for exe in ("google-chrome", "chromium", "chromium-browser", "chrome", "msedge"):
        found = shutil.which(exe)
        if found:
            return found
    for cand in CHROME_CANDIDATES:
        if Path(cand).exists():
            return cand
    return None


def _tsx_cmd(line_cut_dir: Path) -> list[str]:
    win_tsx = line_cut_dir / "node_modules" / ".bin" / "tsx.cmd"
    unix_tsx = line_cut_dir / "node_modules" / ".bin" / "tsx"
    if os.name == "nt" and win_tsx.exists():
        return [str(win_tsx)]
    if unix_tsx.exists():
        return [str(unix_tsx)]
    npx = shutil.which("npx")
    if npx:
        return [npx, "tsx"]
    raise LineCutError("Cannot find `tsx` or `npx` to run line_cut CLI.")


# ---------------------------------------------------------------------------
# Builders for `ink` and `scene.json`
# ---------------------------------------------------------------------------

def ink_style(
    tool: str = "chalk",
    preset: str = "chalk-white",
    jitter: float | None = None,
    seed: int | None = None,
) -> dict[str, Any]:
    if tool not in INK_TOOLS:
        raise ValueError(f"tool must be one of {INK_TOOLS}, got {tool!r}")
    if preset not in INK_PRESETS:
        raise ValueError(f"preset must be one of {INK_PRESETS}, got {preset!r}")
    style: dict[str, Any] = {"tool": tool, "preset": preset}
    if jitter is not None:
        style["jitter"] = float(jitter)
    if seed is not None:
        style["seed"] = int(seed)
    return style


def write_ink(
    text: str,
    cue: float,
    x: float,
    y: float,
    *,
    size: float = 0.1,
    duration: float | None = None,
    tool: str = "chalk",
    preset: str = "chalk-white",
    jitter: float | None = None,
    seed: int | None = None,
    sound: bool = False,
) -> dict[str, Any]:
    item: dict[str, Any] = {
        "type": "write",
        "text": text,
        "cue": float(cue),
        "x": float(x),
        "y": float(y),
        "size": float(size),
        "style": ink_style(tool=tool, preset=preset, jitter=jitter, seed=seed),
    }
    if duration is not None:
        item["duration"] = float(duration)
    if sound:
        item["sound"] = True
    return item


def mark_ink(
    kind: str,
    target: dict[str, float],
    cue: float,
    *,
    duration: float | None = None,
    from_side: str | None = None,
    color: str | None = None,
    tool: str = "chalk",
    preset: str = "chalk-white",
    jitter: float | None = None,
    seed: int | None = None,
    sound: bool = False,
) -> dict[str, Any]:
    if kind not in MARK_KINDS:
        raise ValueError(f"mark kind must be one of {MARK_KINDS}, got {kind!r}")
    item: dict[str, Any] = {
        "type": "mark",
        "kind": kind,
        "target": {k: float(target[k]) for k in ("x", "y", "w", "h")},
        "cue": float(cue),
        "style": ink_style(tool=tool, preset=preset, jitter=jitter, seed=seed),
    }
    if duration is not None:
        item["duration"] = float(duration)
    if from_side is not None:
        if from_side not in ARROW_FROM:
            raise ValueError(f"from_side must be one of {ARROW_FROM}, got {from_side!r}")
        item["from"] = from_side
    if color is not None:
        item["color"] = color
    if sound:
        item["sound"] = True
    return item


def kanji_ink(
    text: str,
    cue: float,
    x: float,
    y: float,
    *,
    size: float = 0.18,
    furigana: str | None = None,
    duration: float | None = None,
    tool: str = "chalk",
    preset: str = "chalk-white",
    jitter: float | None = None,
    seed: int | None = None,
    sound: bool = False,
) -> dict[str, Any]:
    item: dict[str, Any] = {
        "type": "kanji",
        "text": text,
        "cue": float(cue),
        "x": float(x),
        "y": float(y),
        "size": float(size),
        "style": ink_style(tool=tool, preset=preset, jitter=jitter, seed=seed),
    }
    if furigana is not None:
        item["furigana"] = furigana
    if duration is not None:
        item["duration"] = float(duration)
    if sound:
        item["sound"] = True
    return item


def draw_ink(
    svg: str,
    cue: float,
    x: float,
    y: float,
    *,
    size: float = 0.3,
    duration: float | None = None,
    tool: str = "chalk",
    preset: str = "chalk-white",
    jitter: float | None = None,
    seed: int | None = None,
    sound: bool = False,
) -> dict[str, Any]:
    item: dict[str, Any] = {
        "type": "draw",
        "svg": svg,
        "cue": float(cue),
        "x": float(x),
        "y": float(y),
        "size": float(size),
        "style": ink_style(tool=tool, preset=preset, jitter=jitter, seed=seed),
    }
    if duration is not None:
        item["duration"] = float(duration)
    if sound:
        item["sound"] = True
    return item


def build_scene(
    inks: list[dict[str, Any]],
    seconds: float,
    *,
    fmt: str = "landscape",
    fps: int = 30,
) -> dict[str, Any]:
    if fmt not in FORMATS:
        raise ValueError(f"format must be one of {FORMATS}, got {fmt!r}")
    if seconds <= 0:
        raise ValueError("seconds must be > 0")
    return {"format": fmt, "fps": int(fps), "seconds": float(seconds), "inks": list(inks)}


# ---------------------------------------------------------------------------
# Sound event helpers & ffprobe alpha check
# ---------------------------------------------------------------------------

def load_sound_events(events_path: Path) -> list[SoundEvent]:
    if not events_path.exists():
        return []
    data = json.loads(events_path.read_text(encoding="utf-8"))
    out: list[SoundEvent] = []
    for raw in data.get("events", []):
        out.append(
            SoundEvent(
                index=int(raw["index"]),
                type=str(raw["type"]),
                tool=str(raw.get("tool", "chalk")),
                start_sec=float(raw["startSec"]),
                duration_sec=float(raw["durationSec"]),
            )
        )
    return out


def shift_sound_events(events: list[SoundEvent], offset_sec: float) -> list[SoundEvent]:
    return [
        SoundEvent(
            index=e.index,
            type=e.type,
            tool=e.tool,
            start_sec=round(e.start_sec + offset_sec, 4),
            duration_sec=e.duration_sec,
        )
        for e in events
    ]


def probe_alpha(video_path: Path) -> dict[str, Any]:
    ffprobe = shutil.which("ffprobe")
    if not ffprobe:
        raise LineCutError("ffprobe not found on PATH")
    done = subprocess.run(
        [ffprobe, "-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name,pix_fmt,width,height", "-of", "json", str(video_path)],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    if done.returncode != 0:
        raise LineCutError(f"ffprobe failed: {done.stderr.strip()}")
    info = json.loads(done.stdout or "{}").get("streams", [{}])[0]
    pix_fmt = str(info.get("pix_fmt", ""))
    return {**info, "has_alpha": "a" in pix_fmt}


# ---------------------------------------------------------------------------
# Client wrapping line_cut CLI
# ---------------------------------------------------------------------------

class LineCutClient:
    """Programmatic client for `line_cut` CLI (`check` & `render`)."""

    def __init__(self, line_cut_dir: Path | None = None, chrome: str | None = None):
        self.dir = line_cut_dir.resolve() if line_cut_dir else find_line_cut_dir()
        self.chrome = chrome or find_chrome()
        self._tsx = _tsx_cmd(self.dir)

    def _run_cli(self, args: list[str]) -> subprocess.CompletedProcess:
        cmd = [*self._tsx, str(self.dir / "src" / "cli.ts"), *args]
        return subprocess.run(
            cmd,
            cwd=str(self.dir),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )

    def _materialize_scene(self, scene_or_path: dict[str, Any] | Path | str, tmp_dir: Path | None = None) -> tuple[Path, bool]:
        if isinstance(scene_or_path, (str, Path)):
            return Path(scene_or_path).resolve(), False
        folder = tmp_dir or Path(tempfile.mkdtemp(prefix="line_cut_ptc_"))
        p = folder / "scene.json"
        p.write_text(json.dumps(scene_or_path, ensure_ascii=False, indent=2), encoding="utf-8")
        return p, tmp_dir is None

    def check(self, scene_or_path: dict[str, Any] | Path | str) -> CheckResult:
        scene_path, cleanup = self._materialize_scene(scene_or_path)
        try:
            done = self._run_cli(["check", str(scene_path)])
            warnings = [
                line.removeprefix("cảnh báo:").strip()
                for line in done.stderr.splitlines()
                if line.strip().startswith("cảnh báo:")
            ]
            if done.returncode != 0:
                errs = [l.strip() for l in done.stderr.splitlines() if l.strip() and not l.strip().startswith("cảnh báo:")]
                return CheckResult(ok=False, warnings=warnings, errors=errs or [done.stdout.strip()])
            # Expected stdout: "hợp lệ: N ink, M frame @ Ffps"
            items = frames = 0
            fps = 30
            out = done.stdout.strip()
            parts = out.replace("hợp lệ:", "").strip().split(",")
            if len(parts) >= 2:
                items = int(parts[0].strip().split()[0])
                right = parts[1].strip().split("@")
                frames = int(right[0].strip().split()[0])
                if len(right) > 1:
                    fps = int(right[1].strip().replace("fps", ""))
            return CheckResult(ok=True, items=items, frames=frames, fps=fps, warnings=warnings)
        finally:
            if cleanup:
                shutil.rmtree(scene_path.parent, ignore_errors=True)

    def render(
        self,
        scene_or_path: dict[str, Any] | Path | str,
        out_dir: Path | str,
        *,
        name: str | None = None,
        formats: tuple[str, ...] | list[str] = ("webm", "png"),
        dry_run: bool = True,
    ) -> RenderResult:
        for f in formats:
            if f not in RENDER_FORMATS:
                raise ValueError(f"unsupported render format {f!r}, expected one of {RENDER_FORMATS}")
        out = Path(out_dir).resolve()
        with tempfile.TemporaryDirectory(prefix="line_cut_ptc_") as td:
            scene_path, _ = self._materialize_scene(scene_or_path, tmp_dir=Path(td) if isinstance(scene_or_path, dict) else None)
            chk = self.check(scene_path)
            if not chk.ok:
                raise LineCutError("line-cut check failed:\n" + "\n".join(chk.errors))
            base = name or scene_path.stem
            outputs = {f: out / f"{base}.{f}" for f in formats}
            events_path = out / f"{base}.events.json"
            if dry_run:
                return RenderResult(
                    dry_run=True,
                    scene_path=scene_path,
                    out_dir=out,
                    outputs=outputs,
                    events_path=events_path,
                    warnings=chk.warnings,
                )
            if not self.chrome:
                raise LineCutError("No Chrome/Edge executable found. Set LINE_CUT_CHROME or pass chrome=...")
            out.mkdir(parents=True, exist_ok=True)
            args = [
                "render",
                str(scene_path),
                "--out",
                str(out),
                "--name",
                base,
                "--formats",
                ",".join(formats),
                "--chrome",
                self.chrome,
            ]
            done = self._run_cli(args)
            if done.returncode != 0:
                raise LineCutError(f"line-cut render failed:\n{done.stderr or done.stdout}")
            return RenderResult(
                dry_run=False,
                scene_path=scene_path,
                out_dir=out,
                outputs=outputs,
                events_path=events_path,
                events=load_sound_events(events_path),
                warnings=chk.warnings,
            )

    def render_overlay(
        self,
        inks: list[dict[str, Any]],
        out_dir: Path | str,
        name: str,
        seconds: float,
        *,
        fmt: str = "landscape",
        fps: int = 30,
        formats: tuple[str, ...] | list[str] = ("webm", "png"),
        dry_run: bool = True,
    ) -> RenderResult:
        scene = build_scene(inks, seconds, fmt=fmt, fps=fps)
        out = Path(out_dir).resolve()
        if not dry_run:
            out.mkdir(parents=True, exist_ok=True)
            scene_file = out / f"{name}.scene.json"
            scene_file.write_text(json.dumps(scene, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            return self.render(scene_file, out, name=name, formats=formats, dry_run=False)
        return self.render(scene, out, name=name, formats=formats, dry_run=True)

    def attach_inks_to_visuals(
        self,
        visuals_path: Path | str,
        cue: int,
        inks: list[dict[str, Any]],
        *,
        out_path: Path | str | None = None,
        replace: bool = False,
        dry_run: bool = True,
    ) -> dict[str, Any]:
        """Validate `inks` via `line-cut check` and attach them to the scene at `cue` in `visuals.json`."""
        chk = self.check(build_scene(inks, seconds=10.0))
        if not chk.ok:
            raise LineCutError("Invalid ink items:\n" + "\n".join(chk.errors))
        vpath = Path(visuals_path).resolve()
        data = json.loads(vpath.read_text(encoding="utf-8"))
        scenes = data.get("scenes", [])
        target = next((s for s in scenes if s.get("cue") == cue), None)
        if target is None:
            raise LineCutError(f"No scene with cue={cue} in {vpath}")
        if replace or "ink" not in target:
            target["ink"] = list(inks)
        else:
            target["ink"] = [*target["ink"], *inks]
        dest = Path(out_path).resolve() if out_path else vpath
        if not dry_run:
            dest.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        return {"dry_run": dry_run, "visuals_path": str(dest), "cue": cue, "ink_count": len(target["ink"]), "warnings": chk.warnings}


# ---------------------------------------------------------------------------
# CLI
# ---------------------------------------------------------------------------

def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)

    sub.add_parser("env", help="Inspect line_cut repo, tsx, browser, and ffprobe availability")

    p_chk = sub.add_parser("check", help="Validate a line_cut scene JSON")
    p_chk.add_argument("scene")

    p_ren = sub.add_parser("render", help="Render alpha video/PNG overlay from a scene JSON (dry-run by default)")
    p_ren.add_argument("scene")
    p_ren.add_argument("--out", default="out")
    p_ren.add_argument("--name")
    p_ren.add_argument("--formats", default="webm,png")
    p_ren.add_argument("--chrome")
    p_ren.add_argument("--execute", action="store_true", help="Actually render (default is dry_run=True)")

    p_att = sub.add_parser("attach", help="Attach validated ink items to a scene cue in <lesson>.visuals.json")
    p_att.add_argument("visuals")
    p_att.add_argument("--cue", type=int, required=True)
    p_att.add_argument("--inks", required=True, help="Path to JSON file containing ink array, or inline JSON array")
    p_att.add_argument("--out")
    p_att.add_argument("--replace", action="store_true")
    p_att.add_argument("--execute", action="store_true", help="Write changes to disk (default is dry_run=True)")

    args = parser.parse_args(argv)
    try:
        if args.command == "env":
            lc = find_line_cut_dir()
            print(json.dumps({
                "line_cut_dir": str(lc),
                "tsx": _tsx_cmd(lc),
                "chrome": find_chrome(),
                "ffprobe": shutil.which("ffprobe"),
            }, ensure_ascii=False, indent=2))
            return 0
        client = LineCutClient(chrome=getattr(args, "chrome", None))
        if args.command == "check":
            res = client.check(args.scene)
            print(json.dumps(res.__dict__, ensure_ascii=False, indent=2))
            return 0 if res.ok else 1
        if args.command == "render":
            fmts = [s.strip() for s in args.formats.split(",") if s.strip()]
            res = client.render(args.scene, args.out, name=args.name, formats=fmts, dry_run=not args.execute)
            print(json.dumps({
                "dry_run": res.dry_run,
                "out_dir": str(res.out_dir),
                "outputs": {k: str(v) for k, v in res.outputs.items()},
                "events_path": str(res.events_path),
                "events": [e.__dict__ for e in res.events],
                "warnings": res.warnings,
            }, ensure_ascii=False, indent=2))
            return 0
        if args.command == "attach":
            raw = args.inks.strip()
            inks = json.loads(raw) if raw.startswith("[") else json.loads(Path(raw).read_text(encoding="utf-8"))
            res = client.attach_inks_to_visuals(
                args.visuals,
                args.cue,
                inks,
                out_path=args.out,
                replace=args.replace,
                dry_run=not args.execute,
            )
            print(json.dumps(res, ensure_ascii=False, indent=2))
            return 0
    except (LineCutError, ValueError, json.JSONDecodeError) as err:
        print(f"error: {err}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
