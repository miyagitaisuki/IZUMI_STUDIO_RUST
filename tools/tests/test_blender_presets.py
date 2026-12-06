"""Kiểm tra preset Blender (packages/izumi_blender/presets) khớp schema của blender/shot.py.

Không import bpy: đọc bảng ATMOSPHERE_PRESETS, CAMERA_PRESETS, PROP_GLBS của shot.py bằng ast,
nên chạy được bằng Python thuần trong CI.
"""

from __future__ import annotations

import ast
import importlib.util
import json
import unittest
from pathlib import Path

REPO = Path(__file__).resolve().parents[2]
PRESETS_DIR = REPO / "packages" / "izumi_blender" / "presets"
SHOT_PY = REPO / "packages" / "izumi_blender" / "blender" / "shot.py"

REGISTRY_KEYS = {"name", "title", "safe_zone", "mood_packs", "duration", "camera_preset", "template"}
NEW_PRESETS = ("business_desk_mail", "daily_japan_props")
PROCEDURAL_KINDS = {"mug", "book", "clock", "sign", "box"}

_GEN_SPEC = importlib.util.spec_from_file_location("gen_blender_presets_md", REPO / "tools" / "gen_blender_presets_md.py")
gen_blender_presets_md = importlib.util.module_from_spec(_GEN_SPEC)
_GEN_SPEC.loader.exec_module(gen_blender_presets_md)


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

    def test_every_template_is_registered(self) -> None:
        registered = {entry["name"] for entry in self.registry}
        on_disk = {p.stem for p in PRESETS_DIR.glob("*.json") if p.name != "presets.json"}
        self.assertEqual(on_disk - registered, set(), "file mẫu chưa đăng ký trong presets.json")

    def test_every_spec_uses_valid_camera_atmosphere_and_props(self) -> None:
        shot_src = SHOT_PY.read_text(encoding="utf-8")
        for entry in self.registry:
            with self.subTest(preset=entry["name"]):
                spec = json.loads((REPO / entry["template"]).read_text(encoding="utf-8"))
                # camera và atmosphere là tùy chọn trong shot.py; chỉ kiểm khi có khai báo.
                cam = (spec.get("camera") or {}).get("preset")
                if cam:
                    self.assertIn(cam, self.cameras)
                atmos = (spec.get("atmosphere") or {}).get("preset")
                if atmos:
                    self.assertIn(atmos, self.atmospheres)
                for prop in spec.get("props", []):
                    kind = prop["kind"]
                    if kind in PROCEDURAL_KINDS:
                        self.assertIn(f'kind == "{kind}"', shot_src, f"{kind}: không có nhánh vẽ trong shot.py")
                    else:
                        self.assertIn(kind, self.prop_glbs, f"{kind}: không có trong PROP_GLBS")

    def test_generated_blender_presets_md_is_in_sync(self) -> None:
        self.assertEqual(
            gen_blender_presets_md.DEFAULT_OUT.read_text(encoding="utf-8"),
            gen_blender_presets_md.render(REPO),
            "blender-presets.md lệch presets.json: chạy tools/gen_blender_presets_md.py",
        )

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
