#!/usr/bin/env python3
"""Unit & real-FFmpeg integration tests for tools/capture_lesson_golden.py."""

from __future__ import annotations

import importlib.util
import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

_CLG_PATH = Path(__file__).resolve().parents[1] / "capture_lesson_golden.py"
_CLG_SPEC = importlib.util.spec_from_file_location("capture_lesson_golden", _CLG_PATH)
assert _CLG_SPEC and _CLG_SPEC.loader
clg = importlib.util.module_from_spec(_CLG_SPEC)
sys.modules["capture_lesson_golden"] = clg
_CLG_SPEC.loader.exec_module(clg)


class TestCanonicalJson(unittest.TestCase):
    def test_key_order_and_float_normalization_match(self) -> None:
        a = {"b": 1.0000004, "a": -0.0, "text": "line1\r\nline2"}
        b = {"a": 0.0, "b": 1.0000001, "text": "line1\nline2"}
        self.assertEqual(clg.canonical_json_bytes(a), clg.canonical_json_bytes(b))

    def test_nan_raises_capture_error(self) -> None:
        with self.assertRaises(clg.CaptureError):
            clg.canonical_json_bytes({"x": float("nan")})

    def test_parse_ebur128_summary(self) -> None:
        sample = """
[Parsed_ebur128_0 @ 0x1] t: 2.0 TARGET:-23 LUFS
  Summary:

    Integrated loudness:
      I:         -16.2 LUFS
      Threshold: -26.5 LUFS

    Loudness range:
      LRA:         3.4 LU
      Threshold: -36.5 LUFS

    True peak:
      Peak:       -1.1 dBFS
"""
        parsed = clg.parse_ebur128_stderr(sample)
        self.assertEqual(parsed["integrated_lufs"], -16.2)
        self.assertEqual(parsed["lra_lu"], 3.4)
        self.assertEqual(parsed["true_peak_dbtp"], -1.1)


@unittest.skipUnless(
    shutil.which("ffmpeg") and shutil.which("ffprobe"),
    "ffmpeg/ffprobe required for integration test",
)
class TestCaptureIntegration(unittest.TestCase):
    def test_end_to_end_real_mp4_capture(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            lesson_dir = Path(tmp) / "try-n2-demo"
            (lesson_dir / "outputs").mkdir(parents=True)

            # Create canonical JSON inputs
            (lesson_dir / "try-n2-demo.visuals.json").write_text(
                json.dumps({"scenes": [{"id": "s01", "dur": 2.0}]}), encoding="utf-8"
            )
            (lesson_dir / "project.json").write_text(
                json.dumps({"fps": 30, "width": 320, "height": 180}), encoding="utf-8"
            )
            (lesson_dir / "markers.json").write_text(
                json.dumps({"cues": [{"id": 0, "t": 0.0}]}), encoding="utf-8"
            )
            (lesson_dir / "outputs" / "lesson_qc.json").write_text(
                json.dumps({"verdict": "PASSED", "errors": [], "warnings": []}),
                encoding="utf-8",
            )

            # Synthesize a real 2-second 30fps MP4 with sine wave audio
            mp4 = lesson_dir / "outputs" / "try-n2-demo.mp4"
            subprocess.run(
                [
                    "ffmpeg",
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc=duration=2:size=320x180:rate=30",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=440:duration=2:sample_rate=48000",
                    "-c:v",
                    "libx264",
                    "-pix_fmt",
                    "yuv420p",
                    "-c:a",
                    "aac",
                    str(mp4),
                ],
                check=True,
            )

            out_file = Path(tmp) / "metrics.json"
            exit_code = clg.main([str(lesson_dir), "--out", str(out_file)])
            self.assertEqual(exit_code, 0)

            metrics = json.loads(out_file.read_text(encoding="utf-8"))
            self.assertEqual(metrics["lesson_id"], "try-n2-demo")
            self.assertEqual(metrics["missing_optional"], [])
            self.assertEqual(metrics["media"]["width"], 320)
            self.assertEqual(metrics["media"]["height"], 180)
            self.assertAlmostEqual(metrics["media"]["fps"], 30.0, places=2)
            self.assertTrue(metrics["media"]["has_audio"])
            self.assertIsNotNone(metrics["loudness"]["integrated_lufs"])
            self.assertEqual(len(metrics["frame_samples"]), 3)
            self.assertEqual(
                [s["percent"] for s in metrics["frame_samples"]], [10, 50, 90]
            )
            self.assertEqual(metrics["lesson_qc"]["verdict"], "PASSED")

    def test_missing_required_artifacts_returns_exit_1(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            empty_dir = Path(tmp) / "empty-lesson"
            empty_dir.mkdir()
            exit_code = clg.main([str(empty_dir)])
            self.assertEqual(exit_code, 1)


if __name__ == "__main__":
    unittest.main()
