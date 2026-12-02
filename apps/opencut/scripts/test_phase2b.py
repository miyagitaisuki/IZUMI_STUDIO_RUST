"""Verification tests for Phase 2B (`scripts/style_miner.py` & `style_recipes/`).

Synthesizes a real multi-shot reference `.mp4` with FFmpeg (fast hook cuts in 0-6s,
slower body shots after 6s, and percussive SFX-like audio bursts), then runs
`style_miner.mine_style()` end-to-end with `PySceneDetect AdaptiveDetector` and `librosa`.
"""
from __future__ import annotations

import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))
if str(REPO / "scripts") not in sys.path:
    sys.path.insert(0, str(REPO / "scripts"))

import yaml  # noqa: E402

import style_miner  # noqa: E402
from scripts.vislib import Lesson, load_style_recipe  # noqa: E402
from scripts.vislib.__main__ import main as vislib_cli  # noqa: E402


def _make_synthetic_reference_mp4(dest: Path) -> Path:
    """Create a 14-second 640x360 MP4 with 5 distinct visual shots (2s, 2s, 2s hook + 4s, 4s body)
    and percussive sine-burst SFX events every 2 seconds."""
    ffmpeg = os.environ.get("OPENCUT_FFMPEG") or shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("ffmpeg required for synthetic reference video test")

    # 5 starkly contrasting shots: red (2s), blue (2s), yellow (2s), green (4s), purple (4s)
    # Audio: soft low background tone + bright 1kHz bursts at t = 1s, 3s, 5s, 7s, 9s, 11s, 13s
    last_err = ""
    for vcodec in ("libx264", "libopenh264", "mpeg4"):
        cmd = [
            ffmpeg,
            "-y",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=#e11d48:s=640x360:r=30:d=2",
            "-f",
            "lavfi",
            "-i",
            "color=c=#2563eb:s=640x360:r=30:d=2",
            "-f",
            "lavfi",
            "-i",
            "color=c=#facc15:s=640x360:r=30:d=2",
            "-f",
            "lavfi",
            "-i",
            "color=c=#10b981:s=640x360:r=30:d=4",
            "-f",
            "lavfi",
            "-i",
            "color=c=#7c3aed:s=640x360:r=30:d=4",
            "-f",
            "lavfi",
            "-i",
            "aevalsrc='0.03*sin(2*PI*220*t)+0.75*sin(2*PI*1200*t)*lt(mod(t,2),0.12)':s=22050:d=14",
            "-filter_complex",
            "[0:v][1:v][2:v][3:v][4:v]concat=n=5:v=1:a=0[v]",
            "-map",
            "[v]",
            "-map",
            "5:a",
            "-c:v",
            vcodec,
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            str(dest),
        ]
        done = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
        if done.returncode == 0:
            return dest
        last_err = done.stderr
    raise RuntimeError(f"ffmpeg failed with all encoders: {last_err}")


class TestPhase2BStyleMiner(unittest.TestCase):
    @unittest.skipUnless(shutil.which("ffmpeg") or os.environ.get("OPENCUT_FFMPEG"), "needs ffmpeg")
    def test_mine_style_end_to_end_with_pyscenedetect_and_librosa(self):
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            ref_mp4 = _make_synthetic_reference_mp4(tdir / "ref_kenji.mp4")
            kf_dir = tdir / "keyframes"
            recipes_dir = tdir / "recipes"

            recipe, out_yaml = style_miner.mine_style(
                ref_mp4,
                "mined_kenji_test",
                out_dir=recipes_dir,
                keyframes_dir=kf_dir,
                max_keyframes=10,
                use_vlm=False,
            )

            self.assertTrue(out_yaml.exists())
            reloaded = yaml.safe_load(out_yaml.read_text(encoding="utf-8"))
            self.assertEqual(reloaded["recipe_id"], "mined_kenji_test")

            metrics = reloaded["measured_metrics"]
            self.assertEqual(metrics["aspect_ratio"], "16:9")
            self.assertIn(metrics["shot_detector"], ("pyscenedetect_adaptive", "ffmpeg_scene"))
            self.assertIn(metrics["audio_analyzer"], ("librosa", "numpy_rms_flux"))
            # 5 distinct color shots (2s, 2s, 2s, 4s, 4s) -> AdaptiveDetector finds 5 shots
            self.assertGreaterEqual(metrics["shot_count"], 4)
            self.assertLess(metrics["hook_asl_sec"], metrics["body_asl_sec"])
            self.assertEqual(reloaded["pacing"]["hook_energy"], "high")
            # Audio has 7 sharp bursts over 14s (~30/min) -> high sfx density
            self.assertGreater(metrics["sfx_onsets_per_min"], 10.0)
            self.assertEqual(reloaded["audio_rhythm"]["sfx_density"], "high")

            # Keyframes extracted as real PNGs
            kfs = sorted(kf_dir.glob("kf_*.png"))
            self.assertGreaterEqual(len(kfs), 4)

            # `load_style_recipe` can load both the newly mined recipe and built-in `fast_kenji_style`
            self.assertEqual(load_style_recipe(out_yaml)["recipe_id"], "mined_kenji_test")
            builtin = load_style_recipe("fast_kenji_style")
            self.assertIsNotNone(builtin)
            self.assertEqual(builtin["pacing"]["hook_energy"], "high")

    def test_lesson_loads_style_recipe_from_project_yaml(self):
        with tempfile.TemporaryDirectory() as tmp:
            rc = vislib_cli([
                "init",
                "styled-lesson",
                "--profile",
                "keigo",
                "--level",
                "N3",
                "--style",
                "fast_kenji_style",
                "--lessons-dir",
                tmp,
            ])
            self.assertEqual(rc, 0)
            L = Lesson(str(Path(tmp) / "styled-lesson" / "make_visuals.py"))
            self.assertIsNotNone(L.style_recipe)
            self.assertEqual(L.style_recipe["recipe_id"], "fast_kenji_style")
            self.assertEqual(L.style_recipe["audio_rhythm"]["sfx_density"], "high")


if __name__ == "__main__":
    unittest.main()
