"""Unit tests cho Pha 5B: Thư viện 6 Blender presets, tích hợp 1_get_brief.py và CLI preset."""
from __future__ import annotations

import importlib.util
import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[3]
OPENCUT = REPO / "apps" / "opencut"
if str(OPENCUT) not in sys.path:
    sys.path.insert(0, str(OPENCUT))

VALID_CAMERAS = {"dolly_in", "low_angle", "top_down", "dutch_tilt", "whip_pan", "dolly_zoom"}
def _shot_prop_kinds() -> set[str]:
    """Kind hợp lệ = các kind vẽ procedural + khóa của PROP_GLBS trong shot.py (đọc bằng ast, không cần bpy)."""
    import ast

    tree = ast.parse((REPO / "packages" / "izumi_blender" / "blender" / "shot.py").read_text(encoding="utf-8"))
    kinds = {"mug", "book", "clock", "sign", "box"}
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == "PROP_GLBS" for t in node.targets):
            kinds |= set(ast.literal_eval(node.value))
    return kinds


VALID_PROPS = _shot_prop_kinds()
VALID_PARTICLES = {"sakura", "rain", "snow", "sparkle", "confetti"}


class Phase5BTests(unittest.TestCase):
    def test_presets_catalog_and_specs_match_shot_schema(self):
        cat_path = REPO / "packages" / "izumi_blender" / "presets" / "presets.json"
        self.assertTrue(cat_path.is_file(), "Thiếu presets.json")
        catalog = json.loads(cat_path.read_text(encoding="utf-8"))
        self.assertIsInstance(catalog, list)
        self.assertGreaterEqual(len(catalog), 6)

        for entry in catalog:
            self.assertIn("name", entry)
            self.assertIn("title", entry)
            self.assertIn("safe_zone", entry)
            tpl = REPO / entry["template"]
            self.assertTrue(tpl.is_file(), f"Thiếu file spec {tpl}")
            spec = json.loads(tpl.read_text(encoding="utf-8"))
            cam = spec.get("camera", {}).get("preset")
            if cam:
                self.assertIn(cam, VALID_CAMERAS, f"{entry['name']}: camera.preset không hợp lệ: {cam}")
            for prop in spec.get("props") or []:
                self.assertIn(prop.get("kind"), VALID_PROPS, f"{entry['name']}: prop kind không hợp lệ")
            part = (spec.get("atmosphere") or {}).get("particles")
            if part:
                self.assertIn(part, VALID_PARTICLES, f"{entry['name']}: particle không hợp lệ")

    def test_1_get_brief_loads_blender_presets_into_section_10(self):
        spec = importlib.util.spec_from_file_location("_test_b1_5b", OPENCUT / "pipeline" / "1_get_brief.py")
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)
        with tempfile.TemporaryDirectory() as tmp:
            ldir = Path(tmp) / "bai-demo"
            ldir.mkdir()
            md, _ = mod.generate_brief(ldir, lessons_root=Path(tmp), write_file=False)
            self.assertIn("office_dialogue", md)
            self.assertIn("hook_drama", md)
            self.assertIn("emotional_story_zoom", md)

    def test_izumi_blender_cli_preset_list_and_materialize(self):
        cli = REPO / "packages" / "izumi_blender" / "cli.py"
        r1 = subprocess.run([sys.executable, str(cli), "preset", "--list"], capture_output=True, text=True, check=True)
        d1 = json.loads(r1.stdout.strip().removeprefix("IZUMI_RESULT "))
        self.assertTrue(d1["ok"])
        self.assertIn("hook_drama", d1["presets"])

        with tempfile.TemporaryDirectory() as tmp:
            out_json = Path(tmp) / "shot_01.json"
            r2 = subprocess.run(
                [sys.executable, str(cli), "preset", "cafe_morning_props", "--out", str(out_json), "--duration", "3.2"],
                capture_output=True, text=True, check=True,
            )
            d2 = json.loads(r2.stdout.strip().removeprefix("IZUMI_RESULT "))
            self.assertTrue(d2["ok"])
            written = json.loads(out_json.read_text(encoding="utf-8"))
            self.assertAlmostEqual(written["duration"], 3.2)
            # Chặn path traversal và duration <= 0
            r_bad = subprocess.run([sys.executable, str(cli), "preset", "../examples/b0_office"], capture_output=True, text=True)
            self.assertNotEqual(r_bad.returncode, 0)
            r_dur = subprocess.run([sys.executable, str(cli), "preset", "hook_drama", "--duration", "0"], capture_output=True, text=True)
            self.assertNotEqual(r_dur.returncode, 0)


if __name__ == "__main__":
    unittest.main()
