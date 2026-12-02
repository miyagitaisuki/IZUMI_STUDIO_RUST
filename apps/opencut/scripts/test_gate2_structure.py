"""Cổng 2 kiểm cấu trúc bài (cảnh báo, chưa chặn): hook <= 15 s, có quiz, có CTA, cảnh kiến thức có `source`."""
from __future__ import annotations

import importlib.util
import json
import sys
import tempfile
import unittest
from pathlib import Path

PIPELINE = Path(__file__).resolve().parents[1] / "pipeline"
spec = importlib.util.spec_from_file_location("gate2", PIPELINE / "2_gate_director.py")
gate2 = importlib.util.module_from_spec(spec)
sys.modules["gate2"] = gate2  # pydantic cần module có tên để giải annotation
spec.loader.exec_module(gate2)


def scene(sid, comp, anchor, **kw):
    return {"scene_id": sid, "background": "BG.CLASS", "main_component": comp, "overlay": "danmaku",
            "anchor": anchor, **kw}


def good_storyboard():
    return {"lesson_id": "bai-1", "level": "N3", "scenes": [
        scene("s1", "title_card", "u00", role="hook"),
        scene("s2", "grammar", "u01", role="content", source="MNN-L12-p3"),
        scene("s3", "drills", "u02", role="quiz", source="MNN-L12-p4"),
        scene("s4", "title_card", "u03", role="cta"),
    ]}


class Structure(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.lesson = Path(self.tmp.name) / "bai-1"
        self.lesson.mkdir()

    def tearDown(self):
        self.tmp.cleanup()

    def write(self, sb, script_lines=()):
        (self.lesson / "storyboard.json").write_text(json.dumps(sb, ensure_ascii=False), encoding="utf-8")
        if script_lines:
            (self.lesson / "bai-1.script.vi.txt").write_text("\n".join(script_lines), encoding="utf-8")
        ok, errors, approval = gate2.validate_storyboard_file(self.lesson / "storyboard.json")
        return ok, errors, [w for w in (approval or {}).get("warnings", []) if w.startswith(("cấu trúc", "nguồn"))]

    def test_complete_lesson_has_no_structure_warning(self):
        ok, errors, warns = self.write(good_storyboard(), ["[1] Chào các bạn! // hi", "[1] a", "[1] b", "[1] c"])
        self.assertTrue(ok, errors)
        self.assertEqual(warns, [])

    def test_missing_quiz_cta_and_source_are_warnings_not_failures(self):
        sb = good_storyboard()
        sb["scenes"][2]["main_component"] = "compare"
        del sb["scenes"][2]["role"], sb["scenes"][3]["role"], sb["scenes"][1]["source"]
        ok, _, warns = self.write(sb)
        self.assertTrue(ok)  # chưa chặn
        text = "\n".join(warns)
        self.assertIn("chưa có cảnh quiz", text)
        self.assertIn("chưa có cảnh CTA", text)
        self.assertIn("1 cảnh kiến thức chưa có `source`", text)
        self.assertIn("s2", text)

    def test_long_hook_is_flagged_from_the_script(self):
        long_line = "[1] " + " ".join(["tiếng"] * 70) + " // ~17 s"
        sb = good_storyboard()
        sb["scenes"][0]["anchor"] = "u00..u01"
        _, _, warns = self.write(sb, [long_line, "[1] ngắn", "[1] b", "[1] c"])
        self.assertTrue(any("hook (u00..u01)" in w for w in warns), warns)

    def test_bad_source_format_fails(self):
        sb = good_storyboard()
        sb["scenes"][1]["source"] = "minna bài 12"
        ok, errors, _ = self.write(sb)
        self.assertFalse(ok)
        self.assertIn("sai định dạng", "\n".join(errors))

    def test_unknown_role_fails(self):
        sb = good_storyboard()
        sb["scenes"][0]["role"] = "intro"
        ok, _, _ = self.write(sb)
        self.assertFalse(ok)

    def test_speech_estimate(self):
        self.assertAlmostEqual(gate2.estimate_speech_s("một hai ba bốn"), 1.0)
        self.assertAlmostEqual(gate2.estimate_speech_s("「たべます」"), 4 / 7)


if __name__ == "__main__":
    unittest.main()
