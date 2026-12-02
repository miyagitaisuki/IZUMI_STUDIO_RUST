#!/usr/bin/env python3
"""Regression & contract tests for Audit Plan Lock (R1, R2, R4, R5, R6, R7).

Run:
    python -m unittest scripts/test_audit_fixes.py
"""
from __future__ import annotations

import json
import os
import re
import sqlite3
import sys
import tempfile
import tomllib
import unittest
import warnings
from pathlib import Path
from unittest import mock

REPO = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(REPO))
sys.path.insert(0, str(REPO / "scripts"))

import lesson_qc  # noqa: E402
import opencut_db  # noqa: E402
import opencut_scenes  # noqa: E402
import python_env  # noqa: E402
import scene_cache  # noqa: E402
from scripts import vislib  # noqa: E402


class TestR1KanaPronunciationQC(unittest.TestCase):
    def test_kana_cer_exact_and_mismatch(self):
        self.assertEqual(lesson_qc.kana_cer("としょかんへいきます", "トショカンエイキマス"), 0.0)
        self.assertGreater(lesson_qc.kana_cer("としょかんへいきます", "たしょうかえいく"), 0.3)
        self.assertEqual(lesson_qc.kana_cer("あいう", ""), 1.0)

    def test_pron_data_kana_cer_and_homograph_threshold(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            proj = root / "demo.project.json"
            words = root / "demo.words.json"
            proj.write_text(
                json.dumps(
                    {
                        "audio": [{"path": "demo.mp3", "start": 0.0, "duration": 6.0}],
                        "subtitles": [
                            {"start": 0.0, "end": 2.0, "text": "図書館{としょかん}へ行{い}きます。"},
                            {"start": 2.0, "end": 4.0, "text": "今日{きょう}は雨{あめ}です。"},
                        ],
                    },
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )
            words.write_text(
                json.dumps(
                    [
                        {"text": "トショカンエイキマス", "start": 0.1, "end": 1.8},
                        {"text": "キョウワアメデス", "start": 2.1, "end": 3.8},
                    ],
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )
            res = lesson_qc.pron_data(proj, words, fix=False)
            self.assertTrue(res["ok"], res)
            self.assertEqual(res["engine"], "faster-whisper")
            self.assertEqual(res["suspects"], [])

    def test_mora_length_sensitivity_and_non_ja_filtering(self):
        self.assertEqual(lesson_qc.count_moras("キョウ"), 2)
        self.assertEqual(lesson_qc.count_moras("トショカン"), 4)
        ja_only, mixed = lesson_qc.extract_japanese_only("Xin chào các bạn! 日本語です")
        self.assertTrue(mixed)
        self.assertEqual(ja_only, "日本語です")

        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            proj = root / "len.project.json"
            words = root / "len.words.json"
            # 1) Short 4-mora phrase off by 1 char (CER = 0.25) -> NOT flagged because <=5 mora allows 1-mora tolerance
            # 2) Pure Vietnamese cue -> skipped_non_ja
            # 3) Long >=25 mora sentence with 4-mora mismatch (~0.16 CER > 0.15) -> flagged with mora_count
            long_exp = "キョウワトショカンエイッテニホンゴノベンキョウオシマスデス"  # 26 moras
            long_hrd = "キョウワトショカンエイッテイタリアゴノレンシュウオシマスデス"  # ~0.21 CER (>0.15, <0.25)
            proj.write_text(
                json.dumps(
                    {
                        "audio": [{"path": "len.mp3", "start": 0.0, "duration": 10.0}],
                        "subtitles": [
                            {"start": 0.0, "end": 2.0, "text": "ありがとう"},  # 5 moras
                            {"start": 2.0, "end": 4.0, "text": "Chào các bạn hôm nay học bài mới"},
                            {"start": 4.0, "end": 9.0, "text": long_exp},
                        ],
                    },
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )
            words.write_text(
                json.dumps(
                    [
                        {"text": "アリガト", "start": 0.2, "end": 1.8},  # 1/5 = 0.20 CER
                        {"text": "チャオカクバン", "start": 2.2, "end": 3.8},
                        {"text": long_hrd, "start": 4.2, "end": 8.8},
                    ],
                    ensure_ascii=False,
                ),
                encoding="utf-8",
            )
            res = lesson_qc.pron_data(proj, words, fix=False)
            self.assertEqual(res["skipped_non_ja"], 1)
            self.assertEqual(len(res["suspects"]), 1)
            self.assertEqual(res["suspects"][0]["line"], 2)
            self.assertGreaterEqual(res["suspects"][0]["mora_count"], 25)

    def test_transcribe_faster_whisper_requires_package(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_audio = Path(tmp) / "a.wav"
            fake_audio.write_bytes(b"RIFF0000WAVE")
            fake_done = mock.Mock(returncode=42, stdout="", stderr="MISSING_FASTER_WHISPER: No module named faster_whisper")
            with mock.patch("lesson_qc.subprocess.run", return_value=fake_done):
                with self.assertRaises(RuntimeError) as ctx:
                    lesson_qc.transcribe_faster_whisper(fake_audio)
            self.assertIn("uv sync --python 3.12 --extra nlp", str(ctx.exception))


class TestR2SceneCacheAtomicAndLRU(unittest.TestCase):
    def test_atomic_put_orphan_cleanup_and_lru_eviction(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            db_path = root / "opencut.db"
            store = scene_cache.SceneCacheStore(root / "cache", max_bytes=250, db_path=db_path)

            # Orphan temp file from crashed render
            orphan = store.cache_dir / "deadbeef.9999.tmp.mp4"
            orphan.write_bytes(b"partial")
            self.assertEqual(store.cleanup_orphan_temps(), 1)
            self.assertFalse(orphan.exists())

            c1 = root / "c1.mp4"
            c2 = root / "c2.mp4"
            c3 = root / "c3.mp4"
            c1.write_bytes(b"A" * 100)
            c2.write_bytes(b"B" * 100)
            c3.write_bytes(b"C" * 100)

            p1 = store.put("hash1", c1)
            os.utime(p1, (1000, 1000))
            p2 = store.put("hash2", c2)
            os.utime(p2, (2000, 2000))
            self.assertTrue(store.has("hash1"))
            self.assertTrue(store.has("hash2"))

            # Third put pushes total to 300 > max_bytes=250 -> hash1 (oldest) evicted, hash3 protected
            store.put("hash3", c3)
            self.assertFalse(store.has("hash1"))
            self.assertTrue(store.has("hash2"))
            self.assertTrue(store.has("hash3"))

            # Telemetry recording in job_steps
            plan = scene_cache.SceneRenderPlan(
                aspect_ratio="16:9",
                fps=30,
                total_frames=300,
                cache_dir=str(store.cache_dir),
                scenes=[
                    scene_cache.PlannedScene(0, "vn", 0, 149, 150, "hash2", True, str(p2)),
                    scene_cache.PlannedScene(1, "vn", 150, 299, 150, "hash3", False, str(store.clip_path("hash3"))),
                ],
            )
            step_id = scene_cache.record_render_metrics("job-1", duration_ms=1234, plan=plan, db_path=db_path)
            self.assertGreater(step_id, 0)
            steps = opencut_db.list_job_steps("job-1", db_path=db_path)
            self.assertEqual(len(steps), 1)
            self.assertEqual(steps[0]["duration_ms"], 1234)
            self.assertAlmostEqual(steps[0]["cache_hit_rate"], 0.5)


class TestR4OpencutScenesDeprecation(unittest.TestCase):
    def test_shared_asset_helpers_work_without_deprecation(self):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            clips = opencut_scenes.list_video_assets("hooks", "16:9")
            self.assertIsInstance(clips, list)
            _ = opencut_scenes.pick_video_asset("hooks", aspect="16:9")
        dep = [w for w in caught if issubclass(w.category, DeprecationWarning)]
        self.assertEqual(dep, [])

    def test_legacy_prompt_emits_deprecation_warning(self):
        with warnings.catch_warnings(record=True) as caught:
            warnings.simplefilter("always")
            with mock.patch("opencut_scenes._lesson", return_value=mock.Mock(stdout="BASE")):
                out = opencut_scenes.build_prompt(Path("dummy.project.json"))
            self.assertIn("BASE", out)
        dep = [w for w in caught if issubclass(w.category, DeprecationWarning)]
        self.assertGreaterEqual(len(dep), 1)


class TestR5VislibTypesSchemaContract(unittest.TestCase):
    """Verify that every template & board style produced by `scripts/vislib/` matches `apps/intro/src/lesson/types.ts`."""

    @classmethod
    def setUpClass(cls):
        cls.types_ts = (REPO / "apps" / "intro" / "src" / "lesson" / "types.ts").read_text(encoding="utf-8")
        cls.ts_templates = set(re.findall(r'template:\s*"([a-z0-9_-]+)"', cls.types_ts))
        cls.ts_board_styles = set(re.findall(r'style\?:\s*([^;]+);', cls.types_ts))

    def test_all_vislib_scene_templates_exist_in_types_ts(self):
        samples = [
            vislib.compare("So sánh", "A", ["a1"], "B", ["b1"]),
            vislib.email("Email", to="a@b.jp", subject="件名", body=[("A", "本文", "navy")]),
            vislib.grammar("Mẫu", [("V", "Động từ", "navy")]),
            vislib.chart("Biểu đồ", [("A", 10), ("B", 20)]),
            vislib.title_card("Tiêu đề"),
            vislib.image_scene("Ảnh", [("scenes/a.png", "chú thích")]),
        ]
        for sc in samples:
            tpl = sc["template"]
            self.assertIn(tpl, self.ts_templates, f"vislib template '{tpl}' missing from types.ts")

        # Verify TitleScene.tone, ChartScene.items[].tone, DialogueScene.{background, lines[].vi, lines[].cue}
        self.assertRegex(self.types_ts, r"export type TitleScene[\s\S]*?tone\?:\s*Tone;")
        self.assertRegex(self.types_ts, r"export type ChartScene[\s\S]*?items:\s*\{[^}]*tone\?:\s*Tone")
        self.assertRegex(self.types_ts, r"export type DialogueScene[\s\S]*?background\?:\s*string;")
        self.assertRegex(self.types_ts, r"export type DialogueScene[\s\S]*?lines:\s*\{[^}]*vi\?:\s*string;\s*cue\?:\s*number;")

        # Verify chalk() produces valid ink entries
        ink_items = vislib.chalk(("kanji", "食", "た", 0.5), ("write", "食べる", 1.0))
        self.assertEqual(len(ink_items), 2)
        self.assertEqual(ink_items[0]["type"], "kanji")
        self.assertEqual(ink_items[1]["type"], "write")

    def test_all_vislib_board_fields_and_styles_exist_in_types_ts(self):
        boards = [
            vislib.cards("Thẻ", [("日本語", "Tiếng Nhật", "📌", 0)]),
            vislib.doc("稟議書", [("d1", "件名")], [("d1", "Chủ đề", 0)]),
            vislib.chalkboard("Bảng", "A + [[B]]", meaning="Nghĩa", note="Chú ý"),
            vislib.kaiwa("Hội thoại", [("fumi", "こんにちは", "Xin chào")]),
            vislib.drills("Luyện tập", [("食べます", "食べて")]),
        ]
        board_block_match = re.search(r"board\?:\s*\{(.*?)\n  \};", self.types_ts, re.S)
        self.assertIsNotNone(board_block_match, "Could not locate VnScene.board in types.ts")
        board_block = board_block_match.group(1)
        ts_board_keys = set(re.findall(r"^\s{4}([a-zA-Z0-9_]+)\??:", board_block, re.M))
        style_union = set(re.findall(r'"([a-z]+)"', re.search(r"style\?:\s*([^;]+);", board_block).group(1)))

        for b in boards:
            for key in b:
                if key == "_meta":
                    continue
                self.assertIn(key, ts_board_keys, f"vislib board key '{key}' missing from VnScene.board in types.ts")
            if "style" in b:
                self.assertIn(b["style"], style_union, f"board.style '{b['style']}' missing from types.ts")


class TestR6PyprojectAndPythonEnv(unittest.TestCase):
    def test_pyproject_has_uv_groups_and_stdlib_core(self):
        data = tomllib.loads((REPO / "pyproject.toml").read_text(encoding="utf-8"))
        self.assertEqual(data["project"]["dependencies"], [])
        extras = data["project"]["optional-dependencies"]
        for group in ("nlp", "pipeline", "media-gen", "all"):
            self.assertIn(group, extras)
        self.assertTrue(any("faster-whisper" in dep for dep in extras["nlp"]))

    def test_resolve_nlp_python_precedence(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            venv_py = root / ".venv" / ("Scripts" if os.name == "nt" else "bin") / ("python.exe" if os.name == "nt" else "python")
            venv_py.parent.mkdir(parents=True, exist_ok=True)
            venv_py.write_text("", encoding="utf-8")

            override_py = root / "custom_py.exe"
            override_py.write_text("", encoding="utf-8")

            with mock.patch.dict(os.environ, {"OPENCUT_NLP_PYTHON": "", "OPENCUT_TAGGER_PYTHON": ""}, clear=False):
                self.assertEqual(python_env.resolve_nlp_python(root).resolve(), venv_py.resolve())

            with mock.patch.dict(os.environ, {"OPENCUT_NLP_PYTHON": "", "OPENCUT_TAGGER_PYTHON": str(override_py)}, clear=False):
                self.assertEqual(python_env.resolve_nlp_python(root).resolve(), override_py.resolve())


class TestR7UnifiedOpencutDB(unittest.TestCase):
    def test_migrations_wal_and_idempotent_legacy_migration(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            target_db = root / "opencut.db"

            # 1. Seed legacy jobs.db
            legacy_jobs = root / "jobs.db"
            c = sqlite3.connect(str(legacy_jobs))
            c.executescript(
                """
                CREATE TABLE jobs (id TEXT PRIMARY KEY, status TEXT, spec TEXT, outputs TEXT, error TEXT, created REAL, updated REAL);
                CREATE TABLE stages (job_id TEXT, stage TEXT, status TEXT, input_hash TEXT, info TEXT, PRIMARY KEY (job_id, stage));
                INSERT INTO jobs VALUES ('j1', 'done', '{"name":"demo"}', '{}', NULL, 1.0, 2.0);
                INSERT INTO stages VALUES ('j1', 'tts', 'done', 'abc', '{}');
                """
            )
            c.close()

            # 2. Seed legacy factory_state.sqlite
            legacy_factory = root / "factory_state.sqlite"
            c = sqlite3.connect(str(legacy_factory))
            c.executescript(
                """
                CREATE TABLE lessons (
                    lesson_id TEXT PRIMARY KEY, title TEXT, level TEXT, profile TEXT, style_recipe TEXT,
                    aspect TEXT, status TEXT, source_path TEXT, lesson_dir TEXT, video_path TEXT,
                    short_path TEXT, qc_summary_json TEXT, cache_stats_json TEXT, review_note_path TEXT,
                    scheduled_publish_at TEXT, youtube_video_id TEXT, error_message TEXT,
                    created_at TEXT, updated_at TEXT
                );
                CREATE TABLE stage_events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT, lesson_id TEXT, from_status TEXT,
                    to_status TEXT, agent TEXT, details_json TEXT, created_at TEXT
                );
                CREATE TABLE render_scenes (
                    lesson_id TEXT, scene_index INTEGER, scene_hash TEXT, template TEXT,
                    aspect TEXT, cache_hit INTEGER, render_ms INTEGER, updated_at TEXT,
                    PRIMARY KEY (lesson_id, scene_index, aspect)
                );
                INSERT INTO lessons VALUES ('minna-01','Bài 1','N5','grammar','default','16:9','RENDERED','','','','','{}','{}','','','','','2026-01-01','2026-01-01');
                INSERT INTO stage_events (lesson_id, from_status, to_status, agent, details_json, created_at) VALUES ('minna-01','','RENDERED','antigravity','{}','2026-01-01');
                INSERT INTO render_scenes VALUES ('minna-01', 0, 'h0', 'vn', '16:9', 1, 200, '2026-01-01');
                """
            )
            c.close()

            # 3. Seed legacy weekly_plans.json
            legacy_plans = root / "weekly_plans.json"
            legacy_plans.write_text(
                json.dumps([{"start_date": "2026-11-23", "week_label": "W48", "items": []}]),
                encoding="utf-8",
            )

            # First migration
            res1 = opencut_db.migrate_legacy_files(
                target_db,
                legacy_jobs_db=legacy_jobs,
                legacy_factory_db=legacy_factory,
                legacy_weekly_plans=legacy_plans,
            )
            self.assertEqual(res1["migrated"]["jobs"], 1)
            self.assertEqual(res1["migrated"]["stages"], 1)
            self.assertEqual(res1["migrated"]["lessons"], 1)
            self.assertEqual(res1["migrated"]["stage_events"], 1)
            self.assertEqual(res1["migrated"]["render_scenes"], 1)
            self.assertEqual(res1["migrated"]["weekly_plans"], 1)
            self.assertEqual(len(res1["backups"]), 3)
            # Originals preserved
            self.assertTrue(legacy_jobs.is_file())
            self.assertTrue(legacy_factory.is_file())
            self.assertTrue(legacy_plans.is_file())

            # Second migration must be idempotent (0 new rows), AND deleting a migrated job must NOT resurrect on restart
            c_del = opencut_db.connect(target_db)
            try:
                with c_del:
                    c_del.execute("DELETE FROM jobs WHERE id = 'j1'")
            finally:
                c_del.close()
            res2 = opencut_db.migrate_legacy_files(
                target_db,
                legacy_jobs_db=legacy_jobs,
                legacy_factory_db=legacy_factory,
                legacy_weekly_plans=legacy_plans,
            )
            self.assertEqual(sum(res2["migrated"].values()), 0)
            c_chk = opencut_db.connect(target_db)
            try:
                self.assertIsNone(c_chk.execute("SELECT id FROM jobs WHERE id = 'j1'").fetchone())
            finally:
                c_chk.close()

            # Check WAL & busy_timeout & pron_overrides
            conn = opencut_db.connect(target_db)
            try:
                mode = conn.execute("PRAGMA journal_mode;").fetchone()[0]
                timeout = conn.execute("PRAGMA busy_timeout;").fetchone()[0]
                self.assertEqual(str(mode).lower(), "wal")
                self.assertGreaterEqual(int(timeout), 5000)
            finally:
                conn.close()

            opencut_db.upsert_pron_override("貴行", "きこう", source="review", db_path=target_db)
            self.assertEqual(opencut_db.list_pron_overrides(db_path=target_db), {"貴行": "きこう"})


if __name__ == "__main__":
    unittest.main()
