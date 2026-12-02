#!/usr/bin/env python3
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import line_cut_ptc as lc


class LineCutPtcTests(unittest.TestCase):
    def test_builders_produce_valid_schema(self):
        inks = [
            lc.write_ink("食べる", cue=0.1, x=0.1, y=0.3, size=0.12, preset="chalk-yellow", sound=True),
            lc.mark_ink("arrow", {"x": 0.4, "y": 0.2, "w": 0.2, "h": 0.1}, cue=0.5, from_side="left"),
            lc.kanji_ink("食", cue=0.8, x=0.7, y=0.2, furigana="た"),
            lc.draw_ink("arrow.svg", cue=1.2, x=0.5, y=0.6, size=0.25),
        ]
        scene = lc.build_scene(inks, seconds=3.0)
        self.assertEqual(scene["format"], "landscape")
        self.assertEqual(len(scene["inks"]), 4)
        self.assertTrue(scene["inks"][0]["sound"])
        self.assertEqual(scene["inks"][1]["from"], "left")

    def test_check_and_dry_run_render_real_cli(self):
        client = lc.LineCutClient()
        scene = lc.build_scene(
            [lc.write_ink("食べる", cue=0.0, x=0.1, y=0.3, size=0.12, sound=True)],
            seconds=1.5,
        )
        chk = client.check(scene)
        self.assertTrue(chk.ok, chk.errors)
        self.assertEqual(chk.items, 1)
        self.assertEqual(chk.frames, 45)

        with tempfile.TemporaryDirectory() as td:
            res = client.render_overlay(scene["inks"], td, "demo", seconds=1.5, dry_run=True)
            self.assertTrue(res.dry_run)
            self.assertFalse(res.outputs["webm"].exists())

    def test_attach_inks_to_visuals_dry_run_and_execute(self):
        client = lc.LineCutClient()
        inks = [lc.write_ink("食べる", cue=0.2, x=0.1, y=0.25, preset="chalk-yellow", sound=True)]
        with tempfile.TemporaryDirectory() as td:
            vpath = Path(td) / "lesson.visuals.json"
            vpath.write_text(json.dumps({"scenes": [{"template": "title", "cue": 0, "title": "Test"}]}), encoding="utf-8")

            dry = client.attach_inks_to_visuals(vpath, cue=0, inks=inks, dry_run=True)
            self.assertTrue(dry["dry_run"])
            self.assertNotIn("ink", json.loads(vpath.read_text(encoding="utf-8"))["scenes"][0])

            written = client.attach_inks_to_visuals(vpath, cue=0, inks=inks, dry_run=False)
            self.assertFalse(written["dry_run"])
            saved = json.loads(vpath.read_text(encoding="utf-8"))
            self.assertEqual(len(saved["scenes"][0]["ink"]), 1)

    def test_shift_sound_events(self):
        ev = [lc.SoundEvent(index=0, type="write", tool="chalk", start_sec=0.5, duration_sec=0.8)]
        shifted = lc.shift_sound_events(ev, 12.25)
        self.assertEqual(shifted[0].start_sec, 12.75)


if __name__ == "__main__":
    unittest.main()
