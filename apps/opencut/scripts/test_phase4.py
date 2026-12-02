"""Verification tests for Phase 4 (`pipeline/` Gatekeepers + Claude Code Hook + Dual-IDE configs).

Verifies:
  1. `pipeline/1_get_brief.py`: generates `build/brief.md` combining `project.yaml`, `style_recipe`,
     historical least-used component hints, and audio/script summary.
  2. `pipeline/2_gate_director.py` (Pydantic v2):
     - Rejects invalid `storyboard.json` collecting ALL cross-scene errors in one pass
       (back-to-back repeated component, missing overlay, hardcoded `duration_s`, N5 > 25 chars, bare Kanji).
     - Accepts valid `storyboard.json`, writes `build/.approved_hash` (SHA256) and
       `build/filtered_api_docs.md` containing ONLY used components (omitting unused ones).
  3. `pipeline/3_gate_coder.py` (Python AST):
     - Rejects hardcoded hex colors, hardcoded numeric `duration=4.5` / `start=1.2`, banned `chalk("write")`
       glyphs, missing approved components, and insufficient scene count.
     - Accepts clean Audio-First `make_visuals.py` matching approved `storyboard.json`.
  4. `pipeline/hook_guard.py` (Claude Code PreToolUse & PostToolUse stdin JSON protocol):
     - `PreToolUse` on `make_visuals.py` without `.approved_hash` -> exit code 2 (BLOCKED).
     - `PreToolUse` on `make_visuals.py` after stale `storyboard.json` edit -> exit code 2 (BLOCKED).
     - `PreToolUse` on `make_visuals.py` with matching `.approved_hash` -> exit code 0 (ALLOWED).
     - `PostToolUse` on invalid `storyboard.json` -> exit code 2 + Pydantic errors on stderr.
     - `PostToolUse` on valid `storyboard.json` -> exit code 0 + auto-writes `.approved_hash`.
     - `PostToolUse` on invalid `make_visuals.py` -> exit code 2 + AST errors on stderr.
  5. `.claude/settings.json`, `.agent/rules/video-pipeline.md`, `.agent/workflows/make-video.md` exist & valid.
"""
from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

REPO = Path(__file__).resolve().parent.parent
PIPELINE = REPO / "pipeline"
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))  # `from scripts import ...` works whatever the cwd


def _run_py(script: Path, *args: str, stdin_json: dict | None = None) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, str(script), *args],
        input=json.dumps(stdin_json, ensure_ascii=False) if stdin_json is not None else None,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        cwd=str(REPO),
    )


def _valid_storyboard(lesson_id: str = "demo-n5") -> dict:
    return {
        "lesson_id": lesson_id,
        "level": "N5",
        "profile": "grammar",
        "aspect": "16:9",
        "style_recipe": "fast_kenji_style",
        "scenes": [
            {
                "scene_id": "s01_hook",
                "background": "BG.CLASS",
                "main_component": "title_card",
                "overlay": "sfx:whoosh",
                "anchor": "u00",
                "text_lines": ["第{だい}15課{か} 〜てもいいですか"],
            },
            {
                "scene_id": "s02_formula",
                "background": "BG.CLASS",
                "main_component": "chalkboard",
                "overlay": ["dust_particles", "sfx:chalk"],
                "anchor": "u01..u02",
                "text_lines": ["写真{しゃしん}を撮{と}ってもいいですか"],
            },
            {
                "scene_id": "s03_compare",
                "background": "BG.OFFICE",
                "main_component": "compare",
                "overlay": "danmaku",
                "anchor": "u03..u04",
                "text_lines": ["ここに入{はい}ってもいいです"],
            },
            {
                "scene_id": "s04_quiz",
                "background": "BG.CLASS",
                "main_component": "practice",
                "overlay": ["progress_pill", "sfx:ting"],
                "anchor": "u05",
                "text_lines": ["どれが正{ただ}しいですか"],
            },
        ],
    }


def _valid_make_visuals() -> str:
    return '''import os, sys
sys.path.insert(0, os.path.abspath(os.path.join(os.path.dirname(__file__), "..", "..")))
from scripts.vislib import *

L = Lesson(__file__, outfit="izumi_teacher")
scenes = [
    L.conv(title_card("第15課", subtitle="N5"), 0, 0),
    L.vn(1, 2, L.default_bg, L.izumi + "explaining.png", board=chalkboard("〜てもいいですか", "Vて + [[もいいですか]]")),
    L.conv(compare("比較", "OK", ["撮ってもいい"], "NG", ["撮ってはいけません"]), 3, 4),
    L.practice(5, 5, "どれが正しい？", ["A", "B"], 0, "Aです"),
]
L.save(scenes, check=True, strict=True)
'''


class TestPhase4PipelineGatekeepers(unittest.TestCase):
    def test_stage1_brief_stage2_director_stage3_coder_end_to_end(self):
        with tempfile.TemporaryDirectory() as tmp:
            tdir = Path(tmp)
            lesson_dir = tdir / "demo-n5"
            lesson_dir.mkdir(parents=True)
            (lesson_dir / "project.yaml").write_text(
                "lesson_id: demo-n5\nprofile: grammar\nlevel: N5\nstyle_recipe: fast_kenji_style\naspect: '16:9'\n",
                encoding="utf-8",
            )
            (lesson_dir / "demo-n5.script.vi.txt").write_text(
                "[1] 写真{しゃしん}を撮{と}ってもいいですか。 // Em chụp ảnh được không?\n",
                encoding="utf-8",
            )

            # --- Stage 1: 1_get_brief.py ---
            res1 = _run_py(PIPELINE / "1_get_brief.py", str(lesson_dir), "--lessons-root", str(tdir))
            self.assertEqual(res1.returncode, 0, msg=res1.stderr)
            brief_path = lesson_dir / "build" / "brief.md"
            self.assertTrue(brief_path.exists())
            brief_text = brief_path.read_text(encoding="utf-8")
            self.assertIn("fast_kenji_style", brief_text)
            self.assertIn("grammar", brief_text)
            self.assertIn("Ít dùng nhất gần đây", brief_text)

            # --- Stage 2 FAIL: invalid storyboard collects ALL violations in one pass ---
            bad_sb = {
                "lesson_id": "demo-n5",
                "level": "N5",
                "scenes": [
                    {
                        "scene_id": "s1",
                        "background": "BG.CLASS",
                        "main_component": "compare",
                        "overlay": "",  # missing overlay
                        "duration_s": 5.0,  # forbidden hardcoded seconds
                        "anchor": "u00",
                        "text_lines": ["これは日本語のテストで二十五文字を確実に超えてしまう長い文章です"],  # >25 chars + bare Kanji
                    },
                    {
                        "scene_id": "s2",
                        "background": "BG.CLASS",
                        "main_component": "compare",  # back-to-back repeat!
                        "overlay": "danmaku",
                        "anchor": "u01",
                    },
                ],
            }
            sb_path = lesson_dir / "storyboard.json"
            sb_path.write_text(json.dumps(bad_sb, ensure_ascii=False, indent=2), encoding="utf-8")
            res2_bad = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertNotEqual(res2_bad.returncode, 0)
            self.assertIn("duration_s", res2_bad.stderr)
            self.assertIn("overlay", res2_bad.stderr)
            self.assertFalse((lesson_dir / "build" / ".approved_hash").exists())

            # Test cross-scene back-to-back repeat + N5 text rules when scene fields are valid
            # Back-to-back repeats are a hard fail only in lane='factory' (default lane is 'creative' since 2026-12-01).
            bad_cross = _valid_storyboard("demo-n5")
            bad_cross["lane"] = "factory"
            bad_cross["scenes"][1]["main_component"] = "title_card"  # repeats scene 0
            bad_cross["scenes"][2]["text_lines"] = ["日本語の漢字がふりがななしで二十五文字を超えるとても長いテスト文"]
            sb_path.write_text(json.dumps(bad_cross, ensure_ascii=False, indent=2), encoding="utf-8")
            res2_cross = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertNotEqual(res2_cross.returncode, 0)
            self.assertIn("repeats main_component 'title_card'", res2_cross.stderr)
            self.assertIn("exceeds N5 limit", res2_cross.stderr)
            self.assertIn("requires furigana", res2_cross.stderr)

            creative_cross = dict(bad_cross, lane="creative")
            sb_path.write_text(json.dumps(creative_cross, ensure_ascii=False, indent=2), encoding="utf-8")
            res2_creative = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertNotIn("repeats main_component", res2_creative.stderr)

            # --- Stage 2 PASS: valid storyboard -> .approved_hash + filtered_api_docs.md ---
            sb_path.write_text(json.dumps(_valid_storyboard("demo-n5"), ensure_ascii=False, indent=2), encoding="utf-8")
            res2_ok = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertEqual(res2_ok.returncode, 0, msg=res2_ok.stderr)
            self.assertTrue((lesson_dir / "build" / ".approved_hash").exists())
            api_docs = (lesson_dir / "build" / "filtered_api_docs.md").read_text(encoding="utf-8")
            # Contains ONLY the 4 chosen components, NOT unused ones like `email` or `chart`
            self.assertIn("### `chalkboard`", api_docs)
            self.assertIn("### `compare`", api_docs)
            self.assertIn("### `practice`", api_docs)
            self.assertNotIn("### `email`", api_docs)
            self.assertNotIn("### `chart`", api_docs)

            # --- Stage 3 FAIL: bad AST make_visuals.py ---
            mv_path = lesson_dir / "make_visuals.py"
            mv_path.write_text(
                'from scripts.vislib import *\n'
                'L = Lesson(__file__)\n'
                'scenes = [\n'
                '    L.conv(title_card("A", color="#FF0000"), 0, 0, duration=4.5),\n'
                '    L.vn(1, 2, L.default_bg, L.izumi + "a.png", ink=chalk(("write", "A→B", 0.5))),\n'
                ']\n'
                'L.save(scenes)\n',
                encoding="utf-8",
            )
            res3_bad = _run_py(PIPELINE / "3_gate_coder.py", str(mv_path))
            self.assertNotEqual(res3_bad.returncode, 0)
            self.assertIn("hardcoded hex color", res3_bad.stderr)
            self.assertIn("hardcoded numeric timing", res3_bad.stderr)
            self.assertIn("banned glyph", res3_bad.stderr)
            self.assertIn("approved component `compare` is never called", res3_bad.stderr)

            # --- Stage 3 PASS: clean make_visuals.py ---
            mv_path.write_text(_valid_make_visuals(), encoding="utf-8")
            res3_ok = _run_py(PIPELINE / "3_gate_coder.py", str(mv_path))
            self.assertEqual(res3_ok.returncode, 0, msg=res3_ok.stderr)

    def test_claude_code_hook_guard_pre_and_post_tool_use(self):
        with tempfile.TemporaryDirectory() as tmp:
            lesson_dir = Path(tmp) / "hook-demo"
            lesson_dir.mkdir(parents=True)
            sb_path = lesson_dir / "storyboard.json"
            mv_path = lesson_dir / "make_visuals.py"

            # 1. PreToolUse on make_visuals.py WITHOUT approved storyboard -> exit code 2 (BLOCKED)
            pre_blocked = _run_py(
                PIPELINE / "hook_guard.py",
                stdin_json={
                    "hook_event_name": "PreToolUse",
                    "tool_name": "Write",
                    "tool_input": {"file_path": str(mv_path)},
                },
            )
            self.assertEqual(pre_blocked.returncode, 2)
            self.assertIn("BLOCKED", pre_blocked.stderr)

            # 2. PostToolUse on invalid storyboard.json -> exit code 2 with errors on stderr
            bad_sb = _valid_storyboard("hook-demo")
            bad_sb["lane"] = "factory"
            bad_sb["scenes"][1]["main_component"] = "title_card"
            sb_path.write_text(json.dumps(bad_sb, ensure_ascii=False), encoding="utf-8")
            post_sb_bad = _run_py(
                PIPELINE / "hook_guard.py",
                stdin_json={
                    "hook_event_name": "PostToolUse",
                    "tool_name": "Write",
                    "tool_input": {"file_path": str(sb_path)},
                },
            )
            self.assertEqual(post_sb_bad.returncode, 2)
            self.assertIn("repeats main_component", post_sb_bad.stderr)

            # 3. PostToolUse on valid storyboard.json -> exit code 0 & auto-generates .approved_hash
            sb_path.write_text(json.dumps(_valid_storyboard("hook-demo"), ensure_ascii=False), encoding="utf-8")
            post_sb_ok = _run_py(
                PIPELINE / "hook_guard.py",
                stdin_json={
                    "hook_event_name": "PostToolUse",
                    "tool_name": "Write",
                    "tool_input": {"file_path": str(sb_path)},
                },
            )
            self.assertEqual(post_sb_ok.returncode, 0, msg=post_sb_ok.stderr)
            self.assertTrue((lesson_dir / "build" / ".approved_hash").exists())

            # 4. PreToolUse on make_visuals.py NOW ALLOWED (exit code 0)
            pre_ok = _run_py(
                PIPELINE / "hook_guard.py",
                stdin_json={
                    "hook_event_name": "PreToolUse",
                    "tool_name": "Edit",
                    "tool_input": {"file_path": str(mv_path)},
                },
            )
            self.assertEqual(pre_ok.returncode, 0, msg=pre_ok.stderr)

            # 5. Tamper with storyboard.json without re-validating -> PreToolUse BLOCKS again (exit 2)
            sb_path.write_text(sb_path.read_text(encoding="utf-8") + " ", encoding="utf-8")
            pre_stale = _run_py(
                PIPELINE / "hook_guard.py",
                stdin_json={
                    "hook_event_name": "PreToolUse",
                    "tool_name": "Write",
                    "tool_input": {"file_path": str(mv_path)},
                },
            )
            self.assertEqual(pre_stale.returncode, 2)
            self.assertIn("changed since approval", pre_stale.stderr)

            # Re-approve & check PostToolUse on bad vs good make_visuals.py
            _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            mv_path.write_text("x = {'c': '#AABBCC'}\n", encoding="utf-8")
            post_mv_bad = _run_py(
                PIPELINE / "hook_guard.py",
                stdin_json={
                    "hook_event_name": "PostToolUse",
                    "tool_name": "Write",
                    "tool_input": {"file_path": str(mv_path)},
                },
            )
            self.assertEqual(post_mv_bad.returncode, 2)
            self.assertIn("3_gate_coder", post_mv_bad.stderr)

            mv_path.write_text(_valid_make_visuals(), encoding="utf-8")
            post_mv_ok = _run_py(
                PIPELINE / "hook_guard.py",
                stdin_json={
                    "hook_event_name": "PostToolUse",
                    "tool_name": "Write",
                    "tool_input": {"file_path": str(mv_path)},
                },
            )
            self.assertEqual(post_mv_ok.returncode, 0, msg=post_mv_ok.stderr)

    def test_hook_guard_blocks_video_coder_subagent_from_director_files(self):
        def run(tool, tool_input, agent="video-coder"):
            payload = {"hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": tool_input,
                       "cwd": str(PIPELINE.parent), "agent_type": agent}
            return subprocess.run([sys.executable, str(PIPELINE / "hook_guard.py")], input=json.dumps(payload),
                                  text=True, capture_output=True, encoding="utf-8").returncode

        for command in ("cat lessons/x/y-tuong.md", "cat lessons/x/*.md", "cat lessons/x/*",
                        "grep -r NG lessons/x", "rg NG docs"):
            self.assertEqual(run("Bash", {"command": command}), 2, command)
        for command in ("python lessons/x/make_visuals.py", "ls lessons/x/_preview/*.png",
                        "cat scripts/vislib/CATALOG.md"):
            self.assertEqual(run("Bash", {"command": command}), 0, command)
        self.assertEqual(run("Read", {"file_path": "lessons/x/y-tuong.md"}), 2)
        self.assertEqual(run("Read", {"file_path": "lessons/x/y-tuong.md"}, agent="general-purpose"), 0)

    def test_dual_ide_configuration_files_present_and_valid(self):
        claude_settings = REPO / ".claude" / "settings.json"
        self.assertTrue(claude_settings.exists())
        cfg = json.loads(claude_settings.read_text(encoding="utf-8"))
        self.assertIn("PreToolUse", cfg["hooks"])
        self.assertIn("PostToolUse", cfg["hooks"])
        self.assertTrue((REPO / ".agent" / "rules" / "video-pipeline.md").exists())
        self.assertTrue((REPO / ".agent" / "workflows" / "make-video.md").exists())
        for pointer in (REPO / "AGENTS.md", REPO.parent.parent / "AGENTS.md",
                        REPO / ".agent" / "workflows" / "make-video.md"):
            self.assertIn("video-pipeline.md", pointer.read_text(encoding="utf-8"))
        self.assertFalse((REPO / "pipeline" / "WORKFLOW.md").exists())

    def test_build_runs_imeji_for_scene_prompts_and_puts_shots_in_public(self):
        spec = importlib.util.spec_from_file_location("build4", PIPELINE / "4_build.py")
        build = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(build)
        with tempfile.TemporaryDirectory() as tmp:
            lesson = Path(tmp) / "demo"
            (lesson / "blender_shots").mkdir(parents=True)
            shot = lesson / "blender_shots" / "hook.json"
            shot.write_text("{}", encoding="utf-8")
            (lesson / "storyboard.json").write_text(
                json.dumps({"scenes": [{"image_prompt": "a desk"}]}), encoding="utf-8")
            steps = {label: command for label, command, _ in build.build_steps(lesson)}
            self.assertIn("imeji assets", steps)
            out = Path(steps["blender hook"][-1])
            self.assertEqual(out.parts[-4:], ("public", "blender-shots", "demo", "hook.mp4"))
            self.assertFalse(build._shot_is_current(lesson, shot))
            (lesson / "storyboard.json").write_text(json.dumps({"scenes": [{}]}), encoding="utf-8")
            self.assertNotIn("imeji assets", [label for label, _, _ in build.build_steps(lesson)])

    def test_single_build_command_always_brands_the_video(self):
        spec = importlib.util.spec_from_file_location("build4", PIPELINE / "4_build.py")
        build = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(build)
        labels = [label for label, _, _ in build.build_steps(REPO / "lessons" / "demo")]
        self.assertLess(labels.index("brand intro"), labels.index("scenes"))
        self.assertLess(labels.index("mix"), labels.index("corner logo"))
        preview = [label for label, _, _ in build.build_steps(REPO / "lessons" / "demo", "preview")]
        self.assertNotIn("render", preview)

    def test_official_lyria_bgm_policy_and_sfx_only_imeji(self):
        from scripts import imeji_v2, lesson_audio

        # The real Lyria tracks (assets/audio/bgm/lyria_*.mp3) live outside git: use two generated stand-ins.
        bgm_tmp = tempfile.TemporaryDirectory()
        self.addCleanup(bgm_tmp.cleanup)
        bgm_dir = Path(bgm_tmp.name)
        for stem in ("lyria_test_upbeat", "lyria_test_upbeat_30s"):
            subprocess.run(
                [lesson_audio.ffmpeg(), "-y", "-v", "error", "-f", "lavfi", "-i", "sine=frequency=440:duration=6",
                 "-ac", "2", "-ar", "48000", str(bgm_dir / f"{stem}.mp3")],
                check=True,
            )
        patcher = mock.patch.object(lesson_audio, "BGM", bgm_dir / "soft-pad.wav")
        patcher.start()
        self.addCleanup(patcher.stop)

        with tempfile.TemporaryDirectory() as tmp:
            lesson = Path(tmp) / "demo-bgm"
            lesson.mkdir(parents=True)
            sb = _valid_storyboard("demo-bgm")

            # 1) Dict prompt bgm is rejected by 2_gate_director
            sb_dict = dict(sb, bgm={"prompt": "cheerful piano", "style_preset": "bgm_ambient"})
            sb_path = lesson / "storyboard.json"
            sb_path.write_text(json.dumps(sb_dict, ensure_ascii=False, indent=2), encoding="utf-8")
            res_dict = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertNotEqual(res_dict.returncode, 0)
            self.assertIn("Google Lyria", res_dict.stderr)

            # 2) Short Lyria mood string passes 2_gate_director and flows to 4_build mix --mood
            sb_mood = dict(sb, bgm="upbeat")
            sb_path.write_text(json.dumps(sb_mood, ensure_ascii=False, indent=2), encoding="utf-8")
            res_mood = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertEqual(res_mood.returncode, 0, msg=res_mood.stderr)

            spec = importlib.util.spec_from_file_location("build4", PIPELINE / "4_build.py")
            build = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(build)
            steps = {label: command for label, command, _ in build.build_steps(lesson)}
            self.assertNotIn("imeji assets", steps)
            self.assertIn("upbeat", steps["mix"])
            self.assertIn("--bgm-delay", steps["mix"])
            self.assertEqual(steps["mix"][steps["mix"].index("--bgm-delay") + 1], "6")

            # 2b) Short mix must NOT delay BGM because Short prepends INTRO_9x16 in short logo after mix
            (lesson / "demo-bgm.short.visuals.json").write_text(
                json.dumps({"scenes": [{"template": "grammar", "cue": 0, "parts": [{"text": "A"}, {"text": "B"}]}]}),
                encoding="utf-8",
            )
            steps_with_short = {label: command for label, command, _ in build.build_steps(lesson)}
            self.assertNotIn("--bgm-delay", steps_with_short["short mix"])

            # 2c) Actual ffmpeg mix with bgm_delay_s keeps intro silent and starts BGM afterwards
            picked_for_mix = lesson_audio.user_music(mood="long", seed="minna-19")
            exe = lesson_audio.ffmpeg()
            silent_vid = lesson / "silent.mp4"
            mixed_vid = lesson / "mixed.mp4"
            subprocess.run(
                [
                    exe, "-y", "-v", "error",
                    "-f", "lavfi", "-i", "color=c=white:s=320x180:d=4",
                    "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo:d=4",
                    "-c:v", "mpeg4", "-c:a", "aac", "-shortest", str(silent_vid),
                ],
                check=True,
            )
            lesson_audio.mix(silent_vid, mixed_vid, picked_for_mix, None, bgm_delay_s=2.0)
            self.assertTrue(mixed_vid.is_file())

            def _max_db(start_s: float, dur_s: float) -> float:
                proc = subprocess.run(
                    [exe, "-v", "info", "-ss", str(start_s), "-t", str(dur_s), "-i", str(mixed_vid), "-af", "volumedetect", "-f", "null", "-"],
                    capture_output=True, text=True, encoding="utf-8", errors="replace",
                )
                for line in proc.stderr.splitlines():
                    if "max_volume:" in line:
                        return float(line.split("max_volume:")[1].split("dB")[0].strip())
                raise AssertionError(f"volumedetect missing max_volume:\n{proc.stderr}")

            self.assertLess(_max_db(0.0, 1.8), -70.0)
            self.assertGreater(_max_db(2.5, 1.4), -50.0)

            # 3) imeji_v2 never generates BGM even if storyboard has bgm
            res_assets = imeji_v2.resolve_storyboard_assets(lesson, dry_run=True)
            self.assertFalse(res_assets["has_requests"])
            self.assertIsNone(res_assets["manifest"]["bgm"])
            with self.assertRaises(imeji_v2.ImejiV2Error):
                imeji_v2.generate_music("cheerful piano")

        # 4) Lyria tracks are preferred and split long / _30s by user_music
        picked_long = lesson_audio.user_music(mood="long", seed="minna-19")
        picked_short = lesson_audio.user_music(mood="shorts", seed="minna-19")
        self.assertIsNotNone(picked_long)
        self.assertTrue(picked_long.name.startswith("lyria_"))
        self.assertNotIn("_30s", picked_long.stem)
        self.assertIsNotNone(picked_short)
        self.assertTrue(picked_short.name.startswith("lyria_"))
        self.assertIn("_30s", picked_short.stem)

    def test_make_default_audio_keeps_lyria_credits(self):
        from scripts import lesson_audio

        with tempfile.TemporaryDirectory() as tmp:
            assets = Path(tmp)
            (assets / "bgm").mkdir()
            (assets / "sfx").mkdir()
            credits = assets / "CREDITS.md"
            credits.write_text(
                "# Audio credits\n\nold header\n\n"
                "A recorded track passed with `--bgm` is not covered by this: add its source and licence below.\n"
                "\n## Lyria AI-generated BGM\n\n- `bgm/lyria_demo.mp3`: demo.\n",
                encoding="utf-8",
            )
            paths = {name: assets / getattr(lesson_audio, name).relative_to(lesson_audio.ASSETS)
                     for name in ("BGM", "CHIME", "WHOOSH", "POP", "CLICK", "TING")}
            with mock.patch.multiple(lesson_audio, ASSETS=assets, **paths):
                lesson_audio.make()
            text = credits.read_text(encoding="utf-8")
            self.assertIn("Generated by `scripts/lesson_audio.py make`", text)
            self.assertNotIn("old header", text)
            self.assertIn("## Lyria AI-generated BGM", text)
            self.assertIn("bgm/lyria_demo.mp3", text)
            self.assertTrue(paths["BGM"].is_file())

    def test_director_gate_pointer_accent_pos_and_bare_lesson_number(self):
        with tempfile.TemporaryDirectory() as tmp:
            ldir = Path(tmp) / "demo-n5"
            ldir.mkdir()
            sb_path = ldir / "storyboard.json"

            sb_missing_pos = _valid_storyboard("demo-n5")
            sb_missing_pos["scenes"][1]["accent"] = "arrow_handdrawn"
            sb_path.write_text(json.dumps(sb_missing_pos, ensure_ascii=False), encoding="utf-8")
            bad1 = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertNotEqual(bad1.returncode, 0)
            self.assertIn("accent_pos", bad1.stdout + bad1.stderr)

            sb_bare_lesson = _valid_storyboard("demo-n5")
            sb_bare_lesson["scenes"][1]["text_lines"] = ["四{よん}課{か}の復習{ふくしゅう}"]
            sb_path.write_text(json.dumps(sb_bare_lesson, ensure_ascii=False), encoding="utf-8")
            bad2 = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertNotEqual(bad2.returncode, 0)
            self.assertIn("よっか/ようか", bad2.stdout + bad2.stderr)

            sb_ok = _valid_storyboard("demo-n5")
            sb_ok["scenes"][1]["accent"] = "arrow_handdrawn"
            sb_ok["scenes"][1]["accent_pos"] = {"left": 380, "top": 240}
            sb_ok["scenes"][1]["accent_duration"] = 2.8
            sb_path.write_text(json.dumps(sb_ok, ensure_ascii=False), encoding="utf-8")
            ok = _run_py(PIPELINE / "2_gate_director.py", str(sb_path))
            self.assertEqual(ok.returncode, 0, msg=ok.stdout + ok.stderr)


if __name__ == "__main__":
    unittest.main()
