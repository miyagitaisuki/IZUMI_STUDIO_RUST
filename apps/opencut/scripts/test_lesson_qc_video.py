"""`lesson_qc.py video`: khung đen giữa video bị bắt, fade đầu/cuối thì không, và kết quả đo ghi ra JSON."""
from __future__ import annotations

import json
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import lesson_qc  # noqa: E402

FFMPEG = shutil.which("ffmpeg")


def make_clip(out: Path, black: str) -> None:
    """Clip trắng 6 s, có khung đen trong khoảng `black` (biểu thức thời gian của ffmpeg)."""
    subprocess.run([FFMPEG, "-loglevel", "error", "-y",
                    "-f", "lavfi", "-i", f"color=c=white:s=320x180:d=6,drawbox=c=black:t=fill:enable='{black}'",
                    "-f", "lavfi", "-i", "sine=f=440:d=6",
                    "-c:v", "libx264", "-pix_fmt", "yuv420p", "-c:a", "aac", "-shortest", str(out)], check=True)


@unittest.skipUnless(FFMPEG and shutil.which("ffprobe"), "cần ffmpeg/ffprobe")
class VideoQc(unittest.TestCase):
    def setUp(self):
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def test_black_gap_in_the_middle_fails_and_is_reported(self):
        clip = self.tmp / "bai.final.mp4"
        make_clip(clip, "between(t,2.5,3.5)")
        self.assertEqual(lesson_qc.video(clip, size=(320, 180)), 1)
        rep = json.loads((self.tmp / "bai.final.qc-video.json").read_text(encoding="utf-8"))
        self.assertEqual(rep["status"], "FAILED")
        self.assertFalse(rep["checks"]["no black frames >= 0.5 s"])
        [seg] = rep["measured"]["black_segments"]
        self.assertAlmostEqual(seg["start_s"], 2.5, delta=0.1)
        self.assertAlmostEqual(seg["duration_s"], 1.0, delta=0.1)
        self.assertIsNotNone(rep["measured"]["lufs"])

    def test_fade_at_start_and_end_or_a_short_cut_is_not_a_black_gap(self):
        clip = self.tmp / "ok.mp4"
        make_clip(clip, "lt(t,0.8)+gt(t,5.3)+between(t,3,3.2)")
        self.assertEqual(lesson_qc.black_segments(FFMPEG, clip, 6.0), [])
        out = self.tmp / "report.json"
        lesson_qc.video(clip, size=(320, 180), json_out=out)
        rep = json.loads(out.read_text(encoding="utf-8"))
        self.assertTrue(rep["checks"]["no black frames >= 0.5 s"])
        self.assertTrue(rep["checks"]["320x180"])


if __name__ == "__main__":
    unittest.main()
