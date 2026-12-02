"""Unit tests cho Pha 5A: Brief Guard, Director pacing/Blender warnings, Aoi Hard Gate và cleanup."""
from __future__ import annotations

import importlib.util
import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

REPO = Path(__file__).resolve().parents[3]
HAS_PYDANTIC = importlib.util.find_spec("pydantic") is not None
OPENCUT = REPO / "apps" / "opencut"
if str(OPENCUT) not in sys.path:
    sys.path.insert(0, str(OPENCUT))


def _load(rel_path: str, name: str):
    spec = importlib.util.spec_from_file_location(name, REPO / rel_path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


class Phase5ATests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_dead_tools_removed(self):
        self.assertFalse((REPO / "tools" / "inkling_mcp_server.py").exists())
        self.assertFalse((REPO / "tools" / "ollama_mcp_agent.py").exists())

    def test_brief_creative_choices_and_suggest_avoids_last_mood(self):
        b1 = _load("apps/opencut/pipeline/1_get_brief.py", "_test_1_get_brief")
        lessons = self.root / "lessons"
        old_l = lessons / "bai-cu"
        new_l = lessons / "bai-moi"
        old_l.mkdir(parents=True)
        new_l.mkdir(parents=True)
        (old_l / "y-tuong.md").write_text("- mood_pack: classroom_warm\n- creative_level: standard\n", encoding="utf-8")
        os.utime(old_l, (time.time() - 10, time.time() - 10))
        (new_l / "y-tuong.md").write_text("# Ý tưởng mới chưa chọn mood\n", encoding="utf-8")

        suggested, recent = b1.suggest_mood_packs(lessons, exclude_lesson="bai-moi")
        self.assertEqual(recent, ["classroom_warm"])
        self.assertNotEqual(suggested[0], "classroom_warm")

        # --require-creative thoát mã 3 khi thiếu mood_pack / creative_level
        rc = b1.main([str(new_l), "--lessons-root", str(lessons), "--require-creative"])
        self.assertEqual(rc, 3)

        # Điền đủ -> đọc chuẩn
        (new_l / "y-tuong.md").write_text(
            "- mood_pack: anime_dynamic\n- creative_level: showcase\n- blender_preset: hook_drama\n",
            encoding="utf-8",
        )
        ch = b1.parse_creative_choices(new_l)
        self.assertEqual(ch["mood_pack"], "anime_dynamic")
        self.assertEqual(ch["creative_level"], "showcase")
        self.assertEqual(ch["blender_preset"], "hook_drama")

    @unittest.skipUnless(HAS_PYDANTIC, "requires pydantic")
    def test_director_pacing_and_blender_warnings(self):
        g2 = _load("apps/opencut/pipeline/2_gate_director.py", "_test_2_gate_director")
        ldir = self.root / "bai-test"
        ldir.mkdir()
        raw = {
            "aspect": "16:9",
            "scenes": [
                {"component": "vn_scene"},
                {"component": "vn_scene"},
                {"component": "vn_scene"},
                {"component": "vn_scene"},
            ],
        }
        with mock.patch("shutil.which", return_value="/usr/bin/blender"):
            warns = g2.pacing_and_blender_warnings(raw, ldir, {})
        self.assertTrue(any("lặp 4 cảnh liên tiếp" in w for w in warns))
        self.assertTrue(any("izumi_blender" in w for w in warns))

        # Miễn trừ cho micro-lesson (< 90s)
        with mock.patch("shutil.which", return_value="/usr/bin/blender"):
            warns_micro = g2.pacing_and_blender_warnings(raw, ldir, {"target_duration_s": 60})
        self.assertFalse(any("izumi_blender" in w for w in warns_micro))

        # Miễn trừ khi máy chưa cài Blender
        with mock.patch("shutil.which", return_value=None):
            warns_nobl = g2.pacing_and_blender_warnings(raw, ldir, {})
        self.assertFalse(any("izumi_blender" in w for w in warns_nobl))

    def test_4_build_aoi_hard_gate_hash_and_override(self):
        b4 = _load("apps/opencut/pipeline/4_build.py", "_test_4_build_p5a")
        ldir = self.root / "bai-qc"
        (ldir / "_preview").mkdir(parents=True)
        (ldir / "make_visuals.py").write_text("# v1\n", encoding="utf-8")
        (ldir / "storyboard.json").write_text('{"scenes": []}\n', encoding="utf-8")
        (ldir / "_preview" / "01.png").write_bytes(b"\x89PNG\r\n\x1a\n")

        # Chưa có aoi_preview_qc.json -> khóa cứng
        ok, msg = b4._verify_aoi_preview_gate(ldir)
        self.assertFalse(ok)
        self.assertIn("aoi_preview_qc.json", msg)

        # Chạy Aoi QC PASS -> mở khóa
        with mock.patch.object(b4, "_inspect_preview_image_with_aoi", return_value=(True, "")):
            rep = b4._run_aoi_preview_qc(ldir)
        self.assertEqual(rep["status"], "PASS")
        ok2, _ = b4._verify_aoi_preview_gate(ldir)
        self.assertTrue(ok2)

        # Sửa make_visuals.py sau khi preview PASS -> tự khóa cứng lại do lệch SHA-256
        (ldir / "make_visuals.py").write_text("# v2 modified\n", encoding="utf-8")
        ok3, msg3 = b4._verify_aoi_preview_gate(ldir)
        self.assertFalse(ok3)
        self.assertIn("make_visuals_sha256", msg3)

        # Override có lý do -> cho qua
        ok4, msg4 = b4._verify_aoi_preview_gate(ldir, override_reason="Ollama bảo trì")
        self.assertTrue(ok4)
        self.assertIn("overridden", msg4)


if __name__ == "__main__":
    unittest.main()
