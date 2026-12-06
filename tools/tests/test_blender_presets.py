"""Kiểm tra preset Blender (packages/izumi_blender/presets) khớp schema của blender/shot.py.

Không import bpy: đọc bảng ATMOSPHERE_PRESETS, CAMERA_PRESETS, PROP_GLBS của shot.py bằng ast,
nên chạy được bằng Python thuần trong CI.
"""

from __future__ import annotations

import ast
import json
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
PRESETS_DIR = REPO / "packages" / "izumi_blender" / "presets"
SHOT_PY = REPO / "packages" / "izumi_blender" / "blender" / "shot.py"

REGISTRY_KEYS = {"name", "title", "safe_zone", "mood_packs", "duration", "camera_preset", "template"}
NEW_PRESETS = ("business_desk_mail", "daily_japan_props")
PROCEDURAL_KINDS = {"mug", "book", "clock", "sign", "box"}


def _shot_table(name: str) -> dict:
    tree = ast.parse(SHOT_PY.read_text(encoding="utf-8"))
    for node in tree.body:
        if isinstance(node, ast.Assign) and any(isinstance(t, ast.Name) and t.id == name for t in node.targets):
            return ast.literal_eval(node.value)
    raise AssertionError(f"shot.py không có bảng {name}")


class BlenderPresetSchemaTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.atmospheres = _shot_table("ATMOSPHERE_PRESETS")
        cls.cameras = _shot_table("CAMERA_PRESETS")
        cls.prop_glbs = _shot_table("PROP_GLBS")
        cls.registry = json.loads((PRESETS_DIR / "presets.json").read_text(encoding="utf-8"))

    def test_registry_entries_have_required_keys_and_template_exists(self) -> None:
        names = set()
        for entry in self.registry:
            self.assertEqual(set(entry), REGISTRY_KEYS, entry.get("name"))
            self.assertNotIn(entry["name"], names, "trùng tên preset")
            names.add(entry["name"])
            self.assertTrue((REPO / entry["template"]).is_file(), entry["template"])
            self.assertEqual(Path(entry["template"]).stem, entry["name"])

    def test_new_presets_are_registered(self) -> None:
        names = {entry["name"] for entry in self.registry}
        for name in NEW_PRESETS:
            self.assertIn(name, names)

    def test_new_preset_files_match_shot_schema(self) -> None:
        registry = {entry["name"]: entry for entry in self.registry}
        for name in NEW_PRESETS:
            with self.subTest(preset=name):
                spec = json.loads((PRESETS_DIR / f"{name}.json").read_text(encoding="utf-8"))
                entry = registry[name]

                self.assertEqual(spec["resolution"], [1920, 1080])
                self.assertEqual(spec["format"], "mp4")
                self.assertEqual(float(spec["duration"]), float(entry["duration"]))

                self.assertEqual(spec["camera"]["preset"], entry["camera_preset"])
                self.assertIn(spec["camera"]["preset"], self.cameras)

                self.assertIn(spec["atmosphere"]["preset"], self.atmospheres)
                self.assertIsInstance(spec["props"], list)
                self.assertTrue(spec["props"], "preset phải có ít nhất một prop")
                for prop in spec["props"]:
                    kind = prop["kind"]
                    self.assertTrue(
                        kind in self.prop_glbs or kind in PROCEDURAL_KINDS,
                        f"prop {prop['name']!r}: kind {kind!r} không có trong PROP_GLBS và không phải procedural",
                    )
                    self.assertEqual(len(prop["rotation"]), 3)

    def test_business_preset_uses_requested_props_and_lighting(self) -> None:
        spec = json.loads((PRESETS_DIR / "business_desk_mail.json").read_text(encoding="utf-8"))
        self.assertEqual({p["kind"] for p in spec["props"]}, {"desk", "phone", "mug"})
        self.assertEqual(spec["atmosphere"]["preset"], "business")

    def test_daily_preset_uses_requested_props_and_lighting(self) -> None:
        spec = json.loads((PRESETS_DIR / "daily_japan_props.json").read_text(encoding="utf-8"))
        self.assertEqual({p["kind"] for p in spec["props"]}, {"bento", "ic_card", "torii"})
        self.assertEqual(spec["atmosphere"]["preset"], "morning")


if __name__ == "__main__":
    unittest.main()
