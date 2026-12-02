"""Verification tests for Phase 3 (`scripts/scene_cache.py`, `apps/intro/scripts/scene-cache.ts`,
and `scripts/factory_state.py`).

Verifies:
  1. Byte-for-byte SHA256 hash parity between Python `scene_cache.compute_scene_hash()`
     and TypeScript `scene-cache.ts:computeSceneHash()` on Japanese + Furigana scenes.
  2. Real FFmpeg silent per-scene MP4 creation -> `SceneCacheStore` -> 1-scene edit cache hit/miss
     -> lossless `ffmpeg -f concat -c copy` -> single continuous `-16 LUFS` audio track mux
     -> `ffprobe` stream & duration check.
  3. `FactoryStateDB` (SQLite WAL) full lifecycle transitions, `render_scenes` telemetry,
     multi-IDE soft lock (`workspace/.locks/<lesson_id>.lock`) contention + stale-lock recovery,
     and YouTube quota-aware alternating Long/Short batch scheduling (`youtube_quota.Ledger`).
"""
from __future__ import annotations

import datetime as dt
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parent.parent
if str(REPO / "scripts") not in sys.path:
    sys.path.insert(0, str(REPO / "scripts"))

import factory_state  # noqa: E402
import scene_cache  # noqa: E402
import youtube_quota  # noqa: E402


def _ffmpeg() -> str:
    path = os.environ.get("OPENCUT_FFMPEG") or shutil.which("ffmpeg")
    if not path:
        raise RuntimeError("ffmpeg required")
    return path


def _make_silent_scene_clip(dest: Path, color: str, duration_s: float = 2.0) -> Path:
    """Create a silent 30fps yuv420p MP4 clip using the first working encoder on this FFmpeg build."""
    exe = _ffmpeg()
    last_err = ""
    for vcodec in ("libx264", "libopenh264", "mpeg4"):
        cmd = [
            exe,
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            f"color=c={color}:s=640x360:r=30:d={duration_s}",
            "-an",
            "-c:v",
            vcodec,
            "-pix_fmt",
            "yuv420p",
            str(dest),
        ]
        done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if done.returncode == 0:
            return dest
        last_err = done.stderr
    raise RuntimeError(f"ffmpeg failed for all encoders: {last_err}")


def _make_continuous_audio_wav(dest: Path, duration_s: float = 8.0) -> Path:
    exe = _ffmpeg()
    cmd = [
        exe,
        "-y",
        "-loglevel",
        "error",
        "-f",
        "lavfi",
        "-i",
        f"sine=frequency=440:sample_rate=48000:duration={duration_s}",
        "-ac",
        "2",
        str(dest),
    ]
    done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if done.returncode != 0:
        raise RuntimeError(f"ffmpeg audio synth failed: {done.stderr}")
    return dest


class TestPhase3SceneCacheAndFactoryState(unittest.TestCase):
    def test_python_typescript_sha256_hash_parity(self):
        """Python `scene_cache.compute_scene_hash` must match TS `scene-cache.ts:computeSceneHash` byte-for-byte."""
        node = os.environ.get("OPENCUT_NODE") or shutil.which("node")
        if not node:
            self.skipTest("node not installed")

        scene = {
            "template": "vn",
            "cue": 4,
            "until_cue": 6,
            "background": "backgrounds/Office/meeting-room.jpg",
            "sprite": "izumi-layers:office:smile",
            "board": {
                "title": "ビジネス敬語{けいご}",
                "rows": [
                    {"label": "×", "text": "わかりました"},
                    {"label": "○", "text": "承知{しょうち}いたしました"},
                ],
            },
        }
        cues_slice = [
            {"start": 10.0, "end": 12.5, "text": "承知いたしました。", "translation": "Tôi đã rõ rồi ạ."},
            {"start": 12.5, "end": 15.0, "text": "確認いたします。", "translation": "Tôi sẽ xác nhận ạ."},
        ]
        audio_hash = scene_cache.compute_audio_segment_hash(cues_slice)
        py_hash = scene_cache.compute_scene_hash(
            scene,
            aspect_ratio="9:16",
            duration_frames=150,
            audio_segment_hash=audio_hash,
            beats=[0.0, 2.5],
            next_scene_fingerprint="deadbeef12345678",
            transition_index=2,
            pan_parity=0,
            fps=30,
        )

        ts_module = (REPO / "apps" / "intro" / "scripts" / "scene-cache.ts").resolve().as_uri()
        js_code = (
            f"import {{ computeAudioSegmentHash, computeSceneHash }} from {json.dumps(ts_module)};\n"
            f"const scene = {json.dumps(scene, ensure_ascii=False)};\n"
            f"const cues = {json.dumps(cues_slice, ensure_ascii=False)};\n"
            f"const ah = computeAudioSegmentHash(cues);\n"
            f"const h = computeSceneHash({{\n"
            f"  scene, aspectRatio: '9:16', durationFrames: 150, audioSegmentHash: ah,\n"
            f"  beats: [0.0, 2.5], nextSceneFingerprint: 'deadbeef12345678', transitionIndex: 2, panParity: 0, fps: 30\n"
            f"}});\n"
            f"console.log(JSON.stringify({{ ah, h }}));\n"
        )
        done = subprocess.run(
            [node, "--input-type=module", "-e", js_code],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
        )
        self.assertEqual(done.returncode, 0, msg=done.stderr)
        ts_out = json.loads(done.stdout.strip())
        self.assertEqual(audio_hash, ts_out["ah"])
        self.assertEqual(py_hash, ts_out["h"])

    @unittest.skipUnless(shutil.which("ffmpeg") or os.environ.get("OPENCUT_FFMPEG"), "needs ffmpeg")
    def test_scene_cache_edit_invalidation_lossless_concat_and_continuous_audio_mux(self):
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            store = scene_cache.SceneCacheStore(tdir / "cache" / "scenes")

            cues = [
                {"start": 0.0, "end": 2.0, "text": "シーン1"},
                {"start": 2.0, "end": 4.0, "text": "シーン2"},
                {"start": 4.0, "end": 6.0, "text": "シーン3"},
                {"start": 6.0, "end": 8.0, "text": "シーン4"},
            ]
            visuals = {
                "scenes": [
                    {"template": "title", "cue": 0, "title": "Intro", "background": "bg/a.jpg"},
                    {"template": "vn", "cue": 1, "sprite": "izumi-layers:office:smile", "background": "bg/b.jpg"},
                    {"template": "grammar", "cue": 2, "title": "〜てもいいですか", "background": "bg/c.jpg"},
                    {"template": "practice", "cue": 3, "question": "選べ", "options": ["A", "B"], "answer": 0},
                ]
            }

            plan1 = store.plan_render(visuals, cues=cues, aspect_ratio="16:9", fps=30)
            self.assertEqual(plan1.hits, 0)
            self.assertEqual(plan1.misses, 4)
            self.assertEqual(plan1.total_frames, 240)

            colors = ("#ef4444", "#3b82f6", "#10b981", "#f59e0b")
            for sc, col in zip(plan1.scenes, colors):
                raw = _make_silent_scene_clip(tdir / f"raw_{sc.scene_index}.mp4", col, duration_s=2.0)
                store.put(sc.scene_hash, raw, meta={"scene_index": sc.scene_index, "template": sc.template})

            # Re-plan untouched -> 4/4 HITs
            plan2 = store.plan_render(visuals, cues=cues, aspect_ratio="16:9", fps=30)
            self.assertEqual(plan2.hits, 4)
            self.assertEqual(plan2.misses, 0)
            self.assertEqual(plan2.hit_rate, 1.0)

            # Lossless concat of all 4 cached silent clips
            silent_joined = scene_cache.concat_scene_clips(
                [Path(s.clip_path) for s in plan2.scenes],
                tdir / "joined_silent.mp4",
            )
            self.assertTrue(silent_joined.exists())
            silent_info = scene_cache.probe_media(silent_joined)
            if silent_info:
                self.assertAlmostEqual(silent_info["duration_s"], 8.0, delta=0.25)
                self.assertIsNone(silent_info["audio_codec"])

            # Mux ONE continuous audio track (-16 LUFS, 48kHz) with video stream copy
            wav = _make_continuous_audio_wav(tdir / "master_audio.wav", duration_s=8.0)
            final_mp4 = scene_cache.mux_continuous_audio(
                silent_joined,
                wav,
                tdir / "final_lesson.mp4",
                normalize_lufs=True,
                sample_rate=48000,
            )
            self.assertTrue(final_mp4.exists())
            final_info = scene_cache.probe_media(final_mp4)
            if final_info:
                self.assertAlmostEqual(final_info["duration_s"], 8.0, delta=0.25)
                self.assertEqual(final_info["audio_codec"], "aac")
                self.assertEqual(final_info["sample_rate"], 48000)

            # Edit ONLY scene 3 -> scenes 0 and 1 remain cached (HITs); scene 2 (transition) and scene 3 MISS
            visuals_edited = json.loads(json.dumps(visuals))
            visuals_edited["scenes"][3]["question"] = "正しい敬語を選びましょう"
            plan_edit = store.plan_render(visuals_edited, cues=cues, aspect_ratio="16:9", fps=30)
            self.assertTrue(plan_edit.scenes[0].cached)
            self.assertTrue(plan_edit.scenes[1].cached)
            self.assertFalse(plan_edit.scenes[2].cached)
            self.assertFalse(plan_edit.scenes[3].cached)
            self.assertEqual(plan_edit.hits, 2)
            self.assertEqual(plan_edit.misses, 2)

            # Hard-cut mode (with_transitions=False) -> ONLY scene 3 misses (3/4 hits!)
            plan_hardcut_1 = store.plan_render(visuals, cues=cues, aspect_ratio="16:9", fps=30, with_transitions=False)
            for sc, col in zip(plan_hardcut_1.scenes, colors):
                store.put(sc.scene_hash, tdir / f"raw_{sc.scene_index}.mp4")
            plan_hardcut_edit = store.plan_render(
                visuals_edited, cues=cues, aspect_ratio="16:9", fps=30, with_transitions=False
            )
            self.assertEqual(plan_hardcut_edit.hits, 3)
            self.assertEqual(plan_hardcut_edit.misses, 1)
            self.assertFalse(plan_hardcut_edit.scenes[3].cached)

    def test_factory_state_lifecycle_soft_locks_and_quota_scheduler(self):
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            db = factory_state.FactoryStateDB(tdir / "factory_state.sqlite", tdir / ".locks")

            # Register 2 lessons and walk lesson 1 through full pipeline lifecycle
            db.upsert_lesson("minna-15", title="Bài 15", level="N5", profile="grammar", style_recipe="fast_kenji_style")
            db.upsert_lesson("keigo-01", title="Keigo 01", level="N3", profile="keigo", style_recipe="default")

            for st in ("TTS_DONE", "STORYBOARD_OK", "QC_PASS", "RENDERED"):
                db.transition(
                    "minna-15",
                    st,
                    agent="antigravity",
                    video_path=str(tdir / "minna-15.mp4") if st == "RENDERED" else None,
                    short_path=str(tdir / "minna-15.short.mp4") if st == "RENDERED" else None,
                )
            db.transition("keigo-01", "RENDERED", agent="claude-code", video_path=str(tdir / "keigo-01.mp4"))

            # Record per-scene cache stats
            db.record_render_cache(
                "minna-15",
                {
                    "hits": 18,
                    "misses": 2,
                    "hitRate": 0.9,
                    "savedFrames": 1620,
                    "scenes": [
                        {"sceneIndex": 0, "sceneHash": "aaa111", "template": "title", "cached": True},
                        {"sceneIndex": 1, "sceneHash": "bbb222", "template": "grammar", "cached": False, "render_ms": 2100},
                    ],
                },
                aspect="16:9",
            )
            row = db.get_lesson("minna-15")
            self.assertIsNotNone(row)
            self.assertEqual(row["status"], "RENDERED")
            self.assertEqual(row["cache_stats"]["hits"], 18)
            self.assertEqual(len(db.history("minna-15")), 5)  # register + 4 transitions

            # Multi-IDE soft lock: Agent A claims minna-15 -> Agent B skips locked minna-15 and claims keigo-01
            claimed_a = db.claim_next_lesson("RENDERED", agent="antigravity")
            self.assertIsNotNone(claimed_a)
            lesson_a, lock_a = claimed_a
            self.assertTrue(lock_a.exists())
            with self.assertRaises(factory_state.LessonLockError):
                factory_state.acquire_lesson_lock(lesson_a["lesson_id"], agent="claude-code", locks_dir=tdir / ".locks")

            claimed_b = db.claim_next_lesson("RENDERED", agent="claude-code")
            self.assertIsNotNone(claimed_b)
            lesson_b, _ = claimed_b
            self.assertNotEqual(lesson_a["lesson_id"], lesson_b["lesson_id"])

            # Release locks and test stale-lock recovery (dead PID)
            factory_state.release_lesson_lock(lesson_a["lesson_id"], locks_dir=tdir / ".locks", force=True)
            factory_state.release_lesson_lock(lesson_b["lesson_id"], locks_dir=tdir / ".locks", force=True)
            stale_lock = tdir / ".locks" / "minna-15.lock"
            stale_lock.write_text(
                json.dumps({"lesson_id": "minna-15", "pid": 99999999, "agent": "dead", "acquired_at": "2020-01-01T00:00:00+00:00"}),
                encoding="utf-8",
            )
            self.assertTrue(factory_state.is_lock_stale(stale_lock))
            recovered = factory_state.acquire_lesson_lock("minna-15", agent="antigravity", locks_dir=tdir / ".locks")
            self.assertTrue(recovered.exists())
            factory_state.release_lesson_lock("minna-15", locks_dir=tdir / ".locks", force=True)

            # YouTube quota-aware alternating Long + Short batch schedule
            # Limit 4500 units -> 1 long (2550) + 1 short (1600) = 4150 fit; 2nd long (2550) deferred!
            ledger = youtube_quota.Ledger(path=tdir / "quota.json", limit=4500)
            fixed_now = dt.datetime(2026, 5, 4, 2, 0, tzinfo=dt.timezone.utc)  # Monday
            dry = db.schedule_publish_batch(ledger=ledger, now=fixed_now, dry_run=True)
            self.assertEqual(len(dry["scheduled"]), 2)
            self.assertEqual([x["kind"] for x in dry["scheduled"]], ["long", "short"])
            self.assertEqual(len(dry["deferred"]), 1)
            self.assertEqual(ledger.used(youtube_quota.pacific_day(fixed_now)), 0)

            committed = db.schedule_publish_batch(ledger=ledger, now=fixed_now, dry_run=False)
            self.assertEqual(len(committed["scheduled"]), 2)
            self.assertEqual(ledger.used(youtube_quota.pacific_day(fixed_now)), 4150)


if __name__ == "__main__":
    unittest.main()
