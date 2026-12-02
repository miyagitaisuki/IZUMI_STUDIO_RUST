#!/usr/bin/env python3
"""Scene-Level SHA256 Render Cache & Lossless FFmpeg Concat (`scripts/scene_cache.py`).

Inspired by Manim's `SceneFileWriter` partial movie hashing + FFmpeg concat demuxer:
  - Every scene segment in `<name>.visuals.json` is hashed deterministically via SHA256
    from its canonical component props, duration in frames, outfit/background ids,
    aspect ratio, audio segment digest, captions slice, and (when TransitionSeries
    overlaps are active) the next scene's visual fingerprint.
  - Rendered silent per-scene MP4 clips (fixed 30fps, yuv420p) are stored in
    `cache/scenes/<SceneHash>.mp4`.
  - Editing 1 scene in a 20-scene lesson only invalidates that scene (and its
    immediate predecessor's 0.5s transition overlap when transitions are enabled);
    all other scenes are reused instantly and joined via `ffmpeg -f concat -c copy`.
  - Audio (`TTS + BGM + SFX -16 LUFS`) is muxed as ONE continuous track afterwards
    so scene boundaries never suffer audio pops.

CLI examples:
  python scripts/scene_cache.py plan lessons/demo/demo.visuals.json --project lessons/demo/demo.project.json
  python scripts/scene_cache.py stats
  python scripts/scene_cache.py prune --max-age-days 30 --max-gb 10
"""
from __future__ import annotations

import argparse
from dataclasses import asdict, dataclass, field
import datetime as dt
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from typing import Any

REPO = Path(__file__).resolve().parent.parent
DEFAULT_CACHE_DIR = REPO / "cache" / "scenes"
RENDERER_VERSION = "v1"
DEFAULT_FPS = 30
TRANSITION_SEC = 0.5


class SceneCacheError(RuntimeError):
    pass


def _ffmpeg() -> str:
    path = os.environ.get("OPENCUT_FFMPEG") or shutil.which("ffmpeg")
    if not path:
        raise SceneCacheError("ffmpeg not found on PATH (or OPENCUT_FFMPEG)")
    return path


def _ffprobe() -> str | None:
    return os.environ.get("OPENCUT_FFPROBE") or shutil.which("ffprobe")


def _normalize_for_json(value: Any) -> Any:
    """Normalize integer-valued floats (e.g. `2.0` -> `2`) so Python and JS JSON.stringify match byte-for-byte."""
    if isinstance(value, float) and value.is_integer():
        return int(value)
    if isinstance(value, list):
        return [_normalize_for_json(v) for v in value]
    if isinstance(value, dict):
        return {k: _normalize_for_json(v) for k, v in value.items()}
    return value


def canonical_json(value: Any) -> str:
    """Deterministic UTF-8 JSON matching `canonicalJson()` in `apps/intro/scripts/scene-cache.ts`."""
    return json.dumps(_normalize_for_json(value), sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def _ms(sec: float) -> int:
    return int(round(float(sec) * 1000))


def extract_outfit_id(scene: dict[str, Any]) -> str:
    """Extract Izumi outfit identifier from `scene.sprite` (e.g. `izumi-layers:office:smile` -> `office`)."""
    sprite = scene.get("sprite")
    if not isinstance(sprite, str) or not sprite.strip():
        return ""
    s = sprite.strip()
    if s.startswith("izumi-layers:"):
        parts = s.split(":")
        return parts[1] if len(parts) >= 2 else ""
    m = re.search(r"izumi[-_/]([a-z0-9_-]+)", s, re.IGNORECASE)
    return m.group(1) if m else s


def extract_bg_id(scene: dict[str, Any]) -> str:
    bg = scene.get("background")
    return bg.strip() if isinstance(bg, str) else ""


def _custom_scene_source_hashes(scene: dict[str, Any], lesson_dir: Path | None = None) -> dict[str, str]:
    """Return SHA-256 hashes of the custom_scene TSX component and shared custom-kit.ts."""
    hashes: dict[str, str] = {}
    repo_root = Path(__file__).resolve().parent.parent
    kit_path = repo_root / "apps" / "intro" / "src" / "lesson" / "custom-kit.ts"
    if kit_path.is_file():
        hashes["_custom_kit_sha256"] = hashlib.sha256(kit_path.read_bytes()).hexdigest()
    comp = scene.get("custom_component")
    if isinstance(comp, str) and comp:
        candidates: list[Path] = []
        if lesson_dir is not None:
            candidates.append(Path(lesson_dir) / "custom_scenes" / f"{comp}.tsx")
        lesson_id = scene.get("lesson_id")
        if isinstance(lesson_id, str) and lesson_id:
            candidates.append(repo_root / "lessons" / lesson_id / "custom_scenes" / f"{comp}.tsx")
        for cand in candidates:
            if cand.is_file():
                hashes["_custom_tsx_sha256"] = hashlib.sha256(cand.read_bytes()).hexdigest()
                break
    return hashes


def scene_visual_payload(scene: dict[str, Any], *, lesson_dir: Path | None = None) -> dict[str, Any]:
    """Strip non-visual authoring metadata (like absolute cue index or audio anchors)
    while preserving every visual/timing/layout property that affects rendered pixels."""
    ignored = {"cue", "until_cue", "anchor", "anchor_end", "sfx"}
    payload = {k: v for k, v in scene.items() if k not in ignored and v is not None}
    if scene.get("kind") == "custom_scene" or scene.get("template") == "custom_scene":
        payload.update(_custom_scene_source_hashes(scene, lesson_dir=lesson_dir))
    return payload


def compute_audio_segment_hash(
    cues_slice: list[dict[str, Any]] | None = None,
    utterances_slice: list[dict[str, Any]] | None = None,
) -> str:
    """Compute a deterministic digest for the spoken timing slice belonging to a scene."""
    if utterances_slice:
        payload = [
            {
                "id": u.get("utterance_id") or u.get("id") or "",
                "dur_ms": _ms(float(u.get("duration_s", 0.0))),
                "text": str(u.get("text", "")),
            }
            for u in utterances_slice
        ]
    elif cues_slice:
        base_start = float(cues_slice[0].get("start", 0.0)) if cues_slice else 0.0
        payload = [
            {
                "rel_start_ms": _ms(float(c.get("start", 0.0)) - base_start),
                "rel_end_ms": _ms(float(c.get("end", 0.0)) - base_start),
                "text": str(c.get("text", "")),
                "translation": str(c.get("translation", "") or ""),
            }
            for c in cues_slice
        ]
    else:
        payload = []
    return hashlib.sha256(canonical_json(payload).encode("utf-8")).hexdigest()[:16]


def compute_scene_fingerprint(scene: dict[str, Any], *, lesson_dir: Path | None = None) -> str:
    """Compact SHA256 fingerprint of a single scene's visual content (used for transition overlap dependency)."""
    return hashlib.sha256(canonical_json(scene_visual_payload(scene, lesson_dir=lesson_dir)).encode("utf-8")).hexdigest()[:16]


def compute_scene_hash(
    scene: dict[str, Any],
    *,
    aspect_ratio: str = "16:9",
    duration_frames: int,
    audio_segment_hash: str = "",
    beats: list[float] | None = None,
    captions_slice: list[dict[str, Any]] | None = None,
    next_scene_fingerprint: str = "",
    transition_index: int = -1,
    pan_parity: int = 0,
    fps: int = DEFAULT_FPS,
    renderer_version: str = RENDERER_VERSION,
    lesson_dir: Path | None = None,
) -> str:
    """Compute the canonical SHA256 `SceneHash` for one rendered segment.

    Mirrors `computeSceneHash()` in `apps/intro/scripts/scene-cache.ts` byte-for-byte.
    """
    payload = {
        "aspect_ratio": aspect_ratio,
        "audio_segment_hash": audio_segment_hash,
        "beats_ms": [_ms(b) for b in (beats or [])],
        "bg_id": extract_bg_id(scene),
        "captions": captions_slice or [],
        "component_props": scene_visual_payload(scene, lesson_dir=lesson_dir),
        "duration_frames": int(duration_frames),
        "fps": int(fps),
        "next_scene_fingerprint": next_scene_fingerprint,
        "outfit_id": extract_outfit_id(scene),
        "pan_parity": int(pan_parity),
        "renderer_version": renderer_version,
        "transition_index": int(transition_index),
    }
    return hashlib.sha256(canonical_json(payload).encode("utf-8")).hexdigest()


def partition_frames(
    segments: list[tuple[float, float]],
    total_frames: int,
    fps: int = DEFAULT_FPS,
) -> list[tuple[int, int]]:
    """Partition `[0, total_frames - 1]` into contiguous inclusive `[start_frame, end_frame]` ranges."""
    if not segments or total_frames <= 0:
        return []
    n = len(segments)
    starts = [max(0, min(total_frames - 1, round(s * fps))) for s, _ in segments]
    starts[0] = 0
    ranges: list[tuple[int, int]] = []
    for i in range(n):
        sf = starts[i] if i == 0 else max(ranges[-1][1] + 1, starts[i])
        if sf >= total_frames:
            sf = total_frames - 1
        if i + 1 < n:
            ef = max(sf, min(total_frames - 1, starts[i + 1] - 1))
        else:
            ef = total_frames - 1
        ranges.append((sf, ef))
    return ranges


@dataclass
class PlannedScene:
    scene_index: int
    template: str
    start_frame: int
    end_frame: int
    duration_frames: int
    scene_hash: str
    cached: bool
    clip_path: str
    outfit_id: str = ""
    bg_id: str = ""


@dataclass
class SceneRenderPlan:
    aspect_ratio: str
    fps: int
    total_frames: int
    cache_dir: str
    scenes: list[PlannedScene] = field(default_factory=list)

    @property
    def hits(self) -> int:
        return sum(1 for s in self.scenes if s.cached)

    @property
    def misses(self) -> int:
        return sum(1 for s in self.scenes if not s.cached)

    @property
    def hit_rate(self) -> float:
        return round(self.hits / len(self.scenes), 4) if self.scenes else 0.0

    @property
    def saved_frames(self) -> int:
        return sum(s.duration_frames for s in self.scenes if s.cached)

    def to_dict(self) -> dict[str, Any]:
        return {
            "aspect_ratio": self.aspect_ratio,
            "fps": self.fps,
            "total_frames": self.total_frames,
            "cache_dir": self.cache_dir,
            "hits": self.hits,
            "misses": self.misses,
            "hit_rate": self.hit_rate,
            "saved_frames": self.saved_frames,
            "scenes": [asdict(s) for s in self.scenes],
        }


class SceneCacheStore:
    """Content-addressed store for rendered silent per-scene MP4 chunks (`cache/scenes/<hash>.mp4`)."""

    def __init__(
        self,
        cache_dir: Path | str = DEFAULT_CACHE_DIR,
        *,
        max_bytes: int | None = None,
        db_path: Path | str | None = None,
    ):
        self.cache_dir = Path(cache_dir)
        self.cache_dir.mkdir(parents=True, exist_ok=True)
        self.max_bytes = max_bytes
        self.db_path = Path(db_path) if db_path is not None else None

    def clip_path(self, scene_hash: str) -> Path:
        return self.cache_dir / f"{scene_hash}.mp4"

    def meta_path(self, scene_hash: str) -> Path:
        return self.cache_dir / f"{scene_hash}.json"

    def _is_temp_file(self, path: Path) -> bool:
        return ".tmp." in path.name or path.name.endswith(".tmp")

    def cleanup_orphan_temps(self) -> int:
        """Remove half-written `*.tmp.*` files left behind by interrupted/OOM renders."""
        removed = 0
        for p in self.cache_dir.glob("*.tmp*"):
            try:
                p.unlink(missing_ok=True)
                removed += 1
            except OSError:
                continue
        return removed

    def has(self, scene_hash: str) -> bool:
        p = self.clip_path(scene_hash)
        return p.exists() and p.is_file() and p.stat().st_size > 0

    def put(self, scene_hash: str, src_mp4: Path | str, meta: dict[str, Any] | None = None) -> Path:
        src = Path(src_mp4)
        if not src.exists() or src.stat().st_size <= 0:
            raise SceneCacheError(f"cannot cache missing/empty clip: {src}")
        dest = self.clip_path(scene_hash)
        tmp = self.cache_dir / f"{scene_hash}.{os.getpid()}.tmp.mp4"
        try:
            shutil.copy2(src, tmp)
            os.replace(tmp, dest)
        except Exception:
            tmp.unlink(missing_ok=True)
            raise
        size_bytes = dest.stat().st_size
        now_iso = dt.datetime.now(dt.timezone.utc).isoformat()
        record = {
            "scene_hash": scene_hash,
            "size_bytes": size_bytes,
            "updated_at": now_iso,
            **(meta or {}),
        }
        mpath = self.meta_path(scene_hash)
        mtmp = self.cache_dir / f"{scene_hash}.{os.getpid()}.tmp.json"
        try:
            mtmp.write_text(json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            os.replace(mtmp, mpath)
        except Exception:
            mtmp.unlink(missing_ok=True)
            raise
        if self.db_path is not None:
            self._sync_db_entry(scene_hash, dest, size_bytes, aspect=str((meta or {}).get("aspect", "16:9")))
        if self.max_bytes is not None and self.max_bytes > 0:
            self.prune_lru(max_bytes=self.max_bytes, protect={scene_hash})
        return dest

    def _sync_db_entry(self, scene_hash: str, clip: Path, size_bytes: int, *, aspect: str = "16:9") -> None:
        if self.db_path is None:
            return
        if str(Path(__file__).resolve().parent) not in sys.path:
            sys.path.insert(0, str(Path(__file__).resolve().parent))
        import opencut_db  # noqa: PLC0415

        opencut_db.apply_migrations(self.db_path)
        conn = opencut_db.connect(self.db_path)
        try:
            now_ts = dt.datetime.now(dt.timezone.utc).timestamp()
            now_iso = dt.datetime.now(dt.timezone.utc).isoformat()
            with conn:
                conn.execute(
                    """
                    INSERT INTO scene_cache (scene_hash, clip_path, size_bytes, aspect, last_used_at, updated_at)
                    VALUES (?, ?, ?, ?, ?, ?)
                    ON CONFLICT(scene_hash) DO UPDATE SET
                        clip_path = excluded.clip_path,
                        size_bytes = excluded.size_bytes,
                        aspect = excluded.aspect,
                        last_used_at = excluded.last_used_at,
                        updated_at = excluded.updated_at
                    """,
                    (scene_hash, str(clip), int(size_bytes), aspect, now_ts, now_iso),
                )
        finally:
            conn.close()

    def touch(self, scene_hash: str) -> None:
        p = self.clip_path(scene_hash)
        if p.exists():
            os.utime(p, None)

    def stats(self) -> dict[str, Any]:
        clips = [c for c in self.cache_dir.glob("*.mp4") if not self._is_temp_file(c)]
        total_bytes = sum(c.stat().st_size for c in clips)
        return {
            "cache_dir": str(self.cache_dir),
            "clip_count": len(clips),
            "total_bytes": total_bytes,
            "total_mb": round(total_bytes / (1024 * 1024), 2),
        }

    def prune_lru(self, *, max_bytes: int, protect: set[str] | None = None) -> dict[str, int]:
        """Evict least-recently-used clips (oldest mtime) until total size <= `max_bytes`."""
        protected = protect or set()
        clips = sorted(
            (c for c in self.cache_dir.glob("*.mp4") if not self._is_temp_file(c)),
            key=lambda p: p.stat().st_mtime,
        )
        total = sum(c.stat().st_size for c in clips)
        removed = 0
        freed_bytes = 0
        for c in clips:
            if total <= max_bytes:
                break
            if c.stem in protected:
                continue
            sz = c.stat().st_size
            c.unlink(missing_ok=True)
            self.meta_path(c.stem).unlink(missing_ok=True)
            total -= sz
            freed_bytes += sz
            removed += 1
        return {"removed": removed, "freed_bytes": freed_bytes, "remaining_bytes": total}

    def prune(self, *, max_age_days: float = 30.0, max_gb: float = 10.0) -> dict[str, int]:
        """Evict orphan temps, clips older than `max_age_days`, then oldest clips until total size <= `max_gb`."""
        self.cleanup_orphan_temps()
        now = dt.datetime.now(dt.timezone.utc).timestamp()
        cutoff = now - max_age_days * 86400.0
        removed = 0
        freed_bytes = 0
        clips = sorted(
            (c for c in self.cache_dir.glob("*.mp4") if not self._is_temp_file(c)),
            key=lambda p: p.stat().st_mtime,
        )

        for c in clips:
            st = c.stat()
            if st.st_mtime < cutoff:
                freed_bytes += st.st_size
                c.unlink(missing_ok=True)
                self.meta_path(c.stem).unlink(missing_ok=True)
                removed += 1

        max_bytes = int(max_gb * 1024 * 1024 * 1024)
        lru = self.prune_lru(max_bytes=max_bytes)
        return {"removed": removed + lru["removed"], "freed_bytes": freed_bytes + lru["freed_bytes"]}

    def plan_render(
        self,
        visuals_data: dict[str, Any],
        *,
        cues: list[dict[str, Any]],
        aspect_ratio: str = "16:9",
        fps: int = DEFAULT_FPS,
        with_transitions: bool = True,
        renderer_version: str = RENDERER_VERSION,
    ) -> SceneRenderPlan:
        """Build a per-scene cache hit/miss plan from `visuals_data` + timed `cues`."""
        scenes = sorted(visuals_data.get("scenes") or [], key=lambda s: int(s.get("cue", 0)))
        if not scenes or not cues:
            return SceneRenderPlan(aspect_ratio=aspect_ratio, fps=fps, total_frames=0, cache_dir=str(self.cache_dir))

        base_start = float(cues[0].get("start", 0.0))
        total_dur = max(0.1, float(cues[-1].get("end", 0.0)) - base_start)
        total_frames = max(1, round(total_dur * fps))

        seg_times: list[tuple[float, float]] = []
        seg_cue_slices: list[list[dict[str, Any]]] = []
        for i, sc in enumerate(scenes):
            c0 = max(0, min(len(cues) - 1, int(sc.get("cue", 0))))
            if sc.get("until_cue") is not None:
                c1 = max(c0, min(len(cues) - 1, int(sc["until_cue"])))
            elif i + 1 < len(scenes):
                c1 = max(c0, min(len(cues) - 1, int(scenes[i + 1].get("cue", len(cues))) - 1))
            else:
                c1 = len(cues) - 1
            s_t = max(0.0, float(cues[c0].get("start", base_start)) - base_start)
            e_t = max(s_t + 1.0 / fps, float(cues[c1].get("end", base_start + total_dur)) - base_start)
            seg_times.append((s_t, e_t))
            seg_cue_slices.append(cues[c0 : c1 + 1])

        frame_ranges = partition_frames(seg_times, total_frames, fps=fps)
        fingerprints = [compute_scene_fingerprint(sc) for sc in scenes]
        trans_frames = round(TRANSITION_SEC * fps)

        planned: list[PlannedScene] = []
        for i, sc in enumerate(scenes):
            sf, ef = frame_ranges[i]
            dur_frames = max(1, ef - sf + 1)
            next_frames = (frame_ranges[i + 1][1] - frame_ranges[i + 1][0] + 1) if i + 1 < len(scenes) else 0
            has_overlap = with_transitions and (i + 1 < len(scenes)) and min(trans_frames, dur_frames, next_frames) > 0
            audio_hash = compute_audio_segment_hash(seg_cue_slices[i])
            sc_hash = compute_scene_hash(
                sc,
                aspect_ratio=aspect_ratio,
                duration_frames=dur_frames,
                audio_segment_hash=audio_hash,
                next_scene_fingerprint=fingerprints[i + 1] if has_overlap else "",
                transition_index=(i % 6) if has_overlap else -1,
                pan_parity=0 if aspect_ratio == "9:16" else (i % 2),
                fps=fps,
                renderer_version=renderer_version,
            )
            cached = self.has(sc_hash)
            planned.append(
                PlannedScene(
                    scene_index=i,
                    template=str(sc.get("template", "")),
                    start_frame=sf,
                    end_frame=ef,
                    duration_frames=dur_frames,
                    scene_hash=sc_hash,
                    cached=cached,
                    clip_path=str(self.clip_path(sc_hash)),
                    outfit_id=extract_outfit_id(sc),
                    bg_id=extract_bg_id(sc),
                )
            )

        return SceneRenderPlan(
            aspect_ratio=aspect_ratio,
            fps=fps,
            total_frames=total_frames,
            cache_dir=str(self.cache_dir),
            scenes=planned,
        )


def _concat_line(clip: Path) -> str:
    """Format one safe FFmpeg concat demuxer entry (`file '...'`)."""
    posix = clip.resolve().as_posix().replace("'", r"'\''")
    return f"file '{posix}'"


def concat_scene_clips(
    clips: list[Path | str],
    output_mp4: Path | str,
    *,
    ffmpeg_bin: str | None = None,
) -> Path:
    """Losslessly join silent same-spec per-scene MP4 chunks via `ffmpeg -f concat -c copy`."""
    if not clips:
        raise SceneCacheError("concat_scene_clips requires at least one clip")
    resolved = [Path(c).resolve() for c in clips]
    for c in resolved:
        if not c.exists() or c.stat().st_size <= 0:
            raise SceneCacheError(f"missing or empty scene clip: {c}")

    out = Path(output_mp4).resolve()
    out.parent.mkdir(parents=True, exist_ok=True)
    tmp_out = out.with_name(f"{out.stem}.{os.getpid()}.tmp{out.suffix}")
    if len(resolved) == 1:
        try:
            shutil.copy2(resolved[0], tmp_out)
            os.replace(tmp_out, out)
        except Exception:
            tmp_out.unlink(missing_ok=True)
            raise
        return out

    exe = ffmpeg_bin or _ffmpeg()
    with tempfile.NamedTemporaryFile(
        mode="w", suffix=".concat.txt", encoding="utf-8", delete=False, dir=str(out.parent)
    ) as tf:
        list_path = Path(tf.name)
        tf.write("\n".join(_concat_line(c) for c in resolved) + "\n")

    try:
        cmd = [
            exe,
            "-y",
            "-loglevel",
            "error",
            "-f",
            "concat",
            "-safe",
            "0",
            "-i",
            str(list_path),
            "-c",
            "copy",
            "-movflags",
            "+faststart",
            str(tmp_out),
        ]
        done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if done.returncode != 0 or not tmp_out.exists() or tmp_out.stat().st_size <= 0:
            tmp_out.unlink(missing_ok=True)
            raise SceneCacheError(f"ffmpeg concat failed:\n{done.stderr.strip()}")
        os.replace(tmp_out, out)
    except Exception:
        tmp_out.unlink(missing_ok=True)
        raise
    finally:
        list_path.unlink(missing_ok=True)

    return out


def mux_continuous_audio(
    silent_video: Path | str,
    audio_track: Path | str,
    output_mp4: Path | str,
    *,
    normalize_lufs: bool = True,
    target_lufs: float = -16.0,
    sample_rate: int = 48000,
    ffmpeg_bin: str | None = None,
) -> Path:
    """Mux ONE continuous audio track onto a silent concatenated video without re-encoding video.

    Eliminates audio clicks/pops at scene boundaries (Masterplan §9 Edge Case #4).
    """
    vid = Path(silent_video).resolve()
    aud = Path(audio_track).resolve()
    out = Path(output_mp4).resolve()
    if not vid.exists():
        raise SceneCacheError(f"silent video not found: {vid}")
    if not aud.exists():
        raise SceneCacheError(f"audio track not found: {aud}")
    out.parent.mkdir(parents=True, exist_ok=True)
    tmp_out = out.with_name(f"{out.stem}.{os.getpid()}.tmp{out.suffix}")

    exe = ffmpeg_bin or _ffmpeg()
    cmd = [
        exe,
        "-y",
        "-loglevel",
        "error",
        "-i",
        str(vid),
        "-i",
        str(aud),
        "-map",
        "0:v:0",
        "-map",
        "1:a:0",
        "-c:v",
        "copy",
    ]
    if normalize_lufs:
        cmd += ["-af", f"loudnorm=I={target_lufs}:TP=-1.0:LRA=11"]
    cmd += [
        "-ar",
        str(sample_rate),
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-shortest",
        "-movflags",
        "+faststart",
        str(tmp_out),
    ]
    try:
        done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if done.returncode != 0 or not tmp_out.exists() or tmp_out.stat().st_size <= 0:
            tmp_out.unlink(missing_ok=True)
            raise SceneCacheError(f"ffmpeg mux failed:\n{done.stderr.strip()}")
        os.replace(tmp_out, out)
    except Exception:
        tmp_out.unlink(missing_ok=True)
        raise
    return out


def record_render_metrics(
    job_id: str,
    *,
    duration_ms: int,
    plan: SceneRenderPlan,
    status: str = "done",
    db_path: Path | str | None = None,
) -> int:
    """Record render telemetry (`duration_ms`, `cache_hit_rate`) into unified `opencut.db` (`job_steps`)."""
    if str(Path(__file__).resolve().parent) not in sys.path:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
    import opencut_db  # noqa: PLC0415

    target_db = db_path if db_path is not None else opencut_db.DEFAULT_DB
    return opencut_db.record_job_step(
        job_id,
        "render",
        status=status,
        duration_ms=int(duration_ms),
        cache_hit_rate=float(plan.hit_rate),
        details={
            "hits": plan.hits,
            "misses": plan.misses,
            "saved_frames": plan.saved_frames,
            "total_frames": plan.total_frames,
            "aspect_ratio": plan.aspect_ratio,
        },
        db_path=target_db,
    )


def probe_media(path: Path | str) -> dict[str, Any]:
    """Return compact stream summary (video codec, pix_fmt, width, height, duration, audio codec)."""
    ffprobe = _ffprobe()
    if not ffprobe:
        return {}
    cmd = [
        ffprobe,
        "-v",
        "error",
        "-show_entries",
        "format=duration:stream=codec_type,codec_name,pix_fmt,width,height,r_frame_rate,sample_rate",
        "-of",
        "json",
        str(Path(path).resolve()),
    ]
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        return {}
    data = json.loads(done.stdout or "{}")
    streams = data.get("streams") or []
    video = next((s for s in streams if s.get("codec_type") == "video"), {})
    audio = next((s for s in streams if s.get("codec_type") == "audio"), {})
    return {
        "duration_s": round(float((data.get("format") or {}).get("duration", 0.0)), 3),
        "video_codec": video.get("codec_name"),
        "pix_fmt": video.get("pix_fmt"),
        "width": video.get("width"),
        "height": video.get("height"),
        "r_frame_rate": video.get("r_frame_rate"),
        "audio_codec": audio.get("codec_name"),
        "sample_rate": int(audio["sample_rate"]) if audio.get("sample_rate") else None,
    }


def _main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cache-dir", default=str(DEFAULT_CACHE_DIR))
    sub = parser.add_subparsers(dest="command", required=True)

    p_plan = sub.add_parser("plan", help="Inspect scene SHA256 hashes and cache hit/miss plan")
    p_plan.add_argument("visuals", help="Path to <name>.visuals.json")
    p_plan.add_argument("--project", required=True, help="Path to <name>.project.json")
    p_plan.add_argument("--aspect", choices=["16:9", "9:16"], default="16:9")

    sub.add_parser("stats", help="Show cache size and clip count")

    p_prune = sub.add_parser("prune", help="Evict stale/excess cached scene clips")
    p_prune.add_argument("--max-age-days", type=float, default=30.0)
    p_prune.add_argument("--max-gb", type=float, default=10.0)

    args = parser.parse_args(argv)
    store = SceneCacheStore(args.cache_dir)

    if args.command == "stats":
        print(json.dumps(store.stats(), ensure_ascii=False, indent=2))
        return 0
    if args.command == "prune":
        print(json.dumps(store.prune(max_age_days=args.max_age_days, max_gb=args.max_gb), ensure_ascii=False, indent=2))
        return 0
    if args.command == "plan":
        vis = json.loads(Path(args.visuals).read_text(encoding="utf-8"))
        proj = json.loads(Path(args.project).read_text(encoding="utf-8"))
        plan = store.plan_render(vis, cues=proj.get("subtitles") or [], aspect_ratio=args.aspect)
        print(json.dumps(plan.to_dict(), ensure_ascii=False, indent=2))
        return 0
    return 1


if __name__ == "__main__":
    raise SystemExit(_main())
