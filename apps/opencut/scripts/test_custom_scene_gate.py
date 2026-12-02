"""Tests for Phase 3 custom_scene, Gate 3 (AST + tsc), scene_cache, sync lock, and PNG WCAG / allow_static QC."""
from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest

from PIL import Image, ImageDraw

REPO = Path(__file__).resolve().parent.parent
for p in (REPO, REPO / "scripts", REPO.parent.parent):
    if str(p) not in sys.path:
        sys.path.insert(0, str(p))

from scripts import lesson_qc, scene_cache  # noqa: E402
from scripts.vislib import Lesson  # noqa: E402
from scripts.vislib.guardrails import validate_visuals  # noqa: E402


def _load_mod(name: str, rel_path: str):
    spec = importlib.util.spec_from_file_location(name, REPO / rel_path)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


gate_coder = _load_mod("gate_coder_mod", "pipeline/3_gate_coder.py")
build_mod = _load_mod("build_mod", "pipeline/4_build.py")
if "mcp.server.mcpserver" not in sys.modules:
    import types
    _m_mcp = types.ModuleType("mcp")
    _m_srv = types.ModuleType("mcp.server")
    _m_ms = types.ModuleType("mcp.server.mcpserver")
    class _FakeMCPServer:
        def __init__(self, *_a, **_kw): pass
        def tool(self): return lambda fn: fn
    _m_ms.MCPServer = _FakeMCPServer
    sys.modules.update({"mcp": _m_mcp, "mcp.server": _m_srv, "mcp.server.mcpserver": _m_ms})
qwen_srv = _load_mod("qwen_srv_mod", "../../tools/qwen_mcp_server.py")


def _write_minimal_make_visuals(lesson_dir: Path, body: str) -> Path:
    mv = lesson_dir / "make_visuals.py"
    mv.write_text(
        "from scripts.vislib import *\n"
        "L = Lesson(__file__)\n"
        f"{body}\n"
        "L.save(scenes, check=True, strict=True)\n",
        encoding="utf-8",
    )
    return mv


class TestCustomScenePhase3(unittest.TestCase):
    def test_1_factory_lane_forbids_custom_scene(self):
        with tempfile.TemporaryDirectory() as tmp:
            ldir = Path(tmp) / "lesson_factory"
            (ldir / "custom_scenes").mkdir(parents=True)
            (ldir / "custom_scenes" / "DemoCard.tsx").write_text(
                'import { useVideoConfig } from "remotion";\n'
                'export default function DemoCard(){ useVideoConfig(); return <div data-audit-role="text">Hi</div>; }\n',
                encoding="utf-8",
            )
            (ldir / "project.yaml").write_text("lane: factory\n", encoding="utf-8")
            (ldir / "lesson_factory.script.vi.txt").write_text("[1] テスト // Test\n", encoding="utf-8")
            mv = _write_minimal_make_visuals(
                ldir,
                'scenes = [L.custom_scene("s1", "DemoCard", 0)]',
            )
            ok, errors, _ = gate_coder.audit_make_visuals(mv, require_approval=False, run_tsc=False)
            self.assertFalse(ok)
            self.assertTrue(any("factory" in e for e in errors), errors)

            with self.assertRaises(ValueError):
                L = Lesson(str(mv))
                L.custom_scene("s1", "DemoCard", 0)

    def test_2_bad_import_and_blacklist_fail_gate3(self):
        with tempfile.TemporaryDirectory() as tmp:
            ldir = Path(tmp) / "lesson_bad"
            (ldir / "custom_scenes").mkdir(parents=True)
            (ldir / "project.yaml").write_text("lane: creative\n", encoding="utf-8")
            (ldir / "custom_scenes" / "BadImport.tsx").write_text(
                'import fs from "fs";\n'
                'import { useVideoConfig } from "remotion";\n'
                "export default function BadImport() {\n"
                "  useVideoConfig();\n"
                "  const r = Math.random();\n"
                '  setTimeout(() => fetch("https://example.com"), 10);\n'
                '  return <div data-audit-role="text">{String(r)}</div>;\n'
                "}\n",
                encoding="utf-8",
            )
            mv = _write_minimal_make_visuals(ldir, 'scenes = [L.custom_scene("s1", "BadImport", 0)]')
            ok, errors, _ = gate_coder.audit_make_visuals(mv, require_approval=False, run_tsc=False)
            self.assertFalse(ok)
            joined = "\n".join(errors)
            for token in ("forbidden import 'fs'", "Math.random(", "setTimeout(", "fetch("):
                self.assertIn(token, joined)

    def test_3_typescript_error_fails_gate3_tsc(self):
        with tempfile.TemporaryDirectory() as tmp:
            ldir = Path(tmp) / "lesson_tsc"
            (ldir / "custom_scenes").mkdir(parents=True)
            (ldir / "project.yaml").write_text("lane: creative\n", encoding="utf-8")
            (ldir / "custom_scenes" / "TypeErrorScene.tsx").write_text(
                'import React from "react";\n'
                'import { useVideoConfig } from "remotion";\n'
                "export default function TypeErrorScene() {\n"
                "  const { width } = useVideoConfig();\n"
                '  const bad: number = "not-a-number";\n'
                '  return <div data-audit-role="text">{width + bad}</div>;\n'
                "}\n",
                encoding="utf-8",
            )
            mv = _write_minimal_make_visuals(ldir, 'scenes = [L.custom_scene("s1", "TypeErrorScene", 0)]')
            ok, errors, _ = gate_coder.audit_make_visuals(mv, require_approval=False, run_tsc=True)
            self.assertFalse(ok)
            self.assertTrue(any("tsc --noEmit failed" in e for e in errors), errors)

    def test_4_scene_cache_changes_when_tsx_changes(self):
        with tempfile.TemporaryDirectory() as tmp:
            ldir = Path(tmp) / "lesson_cache"
            (ldir / "custom_scenes").mkdir(parents=True)
            tsx = ldir / "custom_scenes" / "ValidMetaphor.tsx"
            tsx.write_text("export default function ValidMetaphor(){ return null; }\n", encoding="utf-8")
            scene = {
                "template": "custom_scene",
                "kind": "custom_scene",
                "id": "s1",
                "lesson_id": "lesson_cache",
                "custom_component": "ValidMetaphor",
                "custom_props": {"title": "Test"},
                "caption_safe": True,
                "allow_static": False,
            }
            h1 = scene_cache.compute_scene_hash(scene, duration_frames=90, lesson_dir=ldir)
            tsx.write_text("export default function ValidMetaphor(){ return null; } // v2\n", encoding="utf-8")
            h2 = scene_cache.compute_scene_hash(scene, duration_frames=90, lesson_dir=ldir)
            self.assertNotEqual(h1, h2)

    def test_5_sync_custom_scenes_namespaced_no_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp:
            troot = Path(tmp)
            l1 = troot / "lessons" / "bai-a"
            l2 = troot / "lessons" / "bai-b"
            (l1 / "custom_scenes").mkdir(parents=True)
            (l2 / "custom_scenes").mkdir(parents=True)
            (l1 / "custom_scenes" / "CardA.tsx").write_text("export default function CardA(){return null;}\n", encoding="utf-8")
            (l2 / "custom_scenes" / "CardB.tsx").write_text("export default function CardB(){return null;}\n", encoding="utf-8")

            custom_root = troot / "_custom_scenes"
            reg_file = troot / "_custom_registry.generated.ts"
            lock_file = troot / ".sync.lock"

            build_mod.sync_custom_scenes(l1, custom_root=custom_root, registry_file=reg_file, lock_path=lock_file)
            build_mod.sync_custom_scenes(l2, custom_root=custom_root, registry_file=reg_file, lock_path=lock_file)

            self.assertTrue((custom_root / "bai-a" / "CardA.tsx").is_file())
            self.assertTrue((custom_root / "bai-b" / "CardB.tsx").is_file())
            reg_src = reg_file.read_text(encoding="utf-8")
            self.assertIn('"bai-a/CardA"', reg_src)
            self.assertIn('"bai-b/CardB"', reg_src)

    def test_8_png_wcag_contrast_and_allow_static_exemption(self):
        with tempfile.TemporaryDirectory() as tmp:
            png = Path(tmp) / "bright_bg.png"
            img = Image.new("RGB", (400, 200), (245, 245, 245))
            draw = ImageDraw.Draw(img)
            # Light yellow text on near-white background -> low contrast
            draw.rectangle([50, 50, 250, 110], fill=(245, 245, 245))
            draw.text((70, 70), "LOW CONTRAST", fill=(230, 230, 190))
            img.save(png)

            boxes = [{"id": "txt1", "rect": {"x": 50, "y": 50, "w": 200, "h": 60}, "fontSizePx": 20}]
            issues = lesson_qc.check_png_contrast(png, boxes, composition="16x9", scene_id="s1")
            self.assertTrue(any(i["error_type"] == "LOW_WCAG_CONTRAST" for i in issues), issues)

            frozen = [
                {"scene_id": "s_static", "start_s": 0.0, "duration_s": 12.0},
                {"scene_id": "s_bad", "start_s": 15.0, "duration_s": 10.0},
            ]
            scenes = [
                {"id": "s_static", "allow_static": True},
                {"id": "s_bad", "allow_static": False},
            ]
            f_issues = lesson_qc.filter_frozen_segments(frozen, scenes)
            self.assertEqual(len(f_issues), 1)
            self.assertEqual(f_issues[0]["scene_id"], "s_bad")

    def test_deprecated_overlay_and_qwen_unload_safe(self):
        errs, _ = validate_visuals({
            "scenes": [{
                "template": "custom_scene",
                "cue": 0,
                "custom_component": "DemoCard",
                "overlay": {"kind": "bokeh_warm"},
            }]
        }, check_assets=False)
        self.assertTrue(any("deprecated" in e for e in errs), errs)

        old_host = qwen_srv.OLLAMA_BASE
        try:
            qwen_srv.OLLAMA_BASE = "http://127.0.0.1:59999"
            res = json.loads(qwen_srv.qwen_unload())
            self.assertFalse(res["ok"])
            self.assertIn("error", res)
        finally:
            qwen_srv.OLLAMA_BASE = old_host


if __name__ == "__main__":
    unittest.main()
