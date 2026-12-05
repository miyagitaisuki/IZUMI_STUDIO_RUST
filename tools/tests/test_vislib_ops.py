#!/usr/bin/env python3
"""Kiểm ghi/phát lại `visuals.ops.json` (Chặng 4 · 4.2) trên các ca trong `fixtures/vislib_ops/`.

Với mỗi ca: (1) tắt/bật ghi ra đúng byte, (2) phát lại ops khớp byte, (3) golden đã commit khớp kết quả chạy thật.
Chạy: `python -m unittest discover -s tools/tests -p "test_vislib_ops.py"` (từ gốc repo).
"""

from __future__ import annotations

import importlib.util
import json
import shutil
import sys
import tempfile
import unittest
from pathlib import Path

_TOOLS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(_TOOLS))
import vislib_ops  # noqa: E402

_GEN_SPEC = importlib.util.spec_from_file_location("gen_vislib_ops_golden", _TOOLS / "gen_vislib_ops_golden.py")
assert _GEN_SPEC and _GEN_SPEC.loader
gen = importlib.util.module_from_spec(_GEN_SPEC)
_GEN_SPEC.loader.exec_module(gen)

CASES = sorted(p for p in vislib_ops.FIXTURES.iterdir() if p.is_dir() and (p / "make_visuals.py").is_file())


class VislibOpsRecorderTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.tmp = Path(tempfile.mkdtemp(prefix="vislib-ops-test-"))
        cls.results = {case.name: vislib_ops.check_lesson(case, cls.tmp / case.name) for case in CASES}

    @classmethod
    def tearDownClass(cls) -> None:
        shutil.rmtree(cls.tmp, ignore_errors=True)

    def test_fixtures_exist(self) -> None:
        self.assertGreaterEqual(len(CASES), 5)

    def test_every_case_is_byte_identical_off_on_and_replay(self) -> None:
        for name, res in self.results.items():
            with self.subTest(case=name):
                self.assertTrue(res["ok"], "; ".join(res["problems"]))

    def test_every_case_records_complete_ops(self) -> None:
        for name, res in self.results.items():
            with self.subTest(case=name):
                self.assertTrue(res["complete"])

    def test_committed_golden_matches_fresh_run(self) -> None:
        for case in CASES:
            res = self.results[case.name]
            with self.subTest(case=case.name):
                committed = case / f"{case.name}.visuals.ops.json"
                self.assertTrue(gen._committed_ops_equal(committed, Path(res["ops_path"])))
                self.assertTrue(gen._expected_matches(case, Path(res["plain_dir"]), res["outputs"]))

    def test_patch_and_global_patch_are_emitted(self) -> None:
        doc = json.loads(Path(self.results["synth-02-patch-global-conv"]["ops_path"]).read_text(encoding="utf-8"))
        kinds = [op["kind"] for op in doc["ops"]]
        self.assertIn("global_patch", kinds)
        self.assertIn("patch", kinds)

    def test_raising_script_records_the_error_and_replays_it(self) -> None:
        res = self.results["synth-05-raises"]
        self.assertEqual(res["raised"], "KeyError")
        self.assertEqual(res["plain_rc"], 1)
        self.assertTrue(res["ok"], "; ".join(res["problems"]))

    def test_replay_detects_a_tampered_result(self) -> None:
        res = self.results["synth-01-basic"]
        ops_path = self.tmp / "tampered.visuals.ops.json"
        doc = json.loads(Path(res["ops_path"]).read_text(encoding="utf-8"))
        tampered = False
        for op in doc["ops"]:
            if op["kind"] == "call" and op["fn"].endswith("Lesson.vn") and isinstance(op.get("result"), dict):
                op["result"]["cue"] = 999  # kết quả bị sửa: phát lại phải báo lệch đúng op này
                tampered = True
                break
        self.assertTrue(tampered)
        ops_path.write_text(json.dumps(doc, ensure_ascii=False), encoding="utf-8")
        report = vislib_ops.run_replay(ops_path, self.tmp / "tampered-work")
        self.assertFalse(report["ok"])
        self.assertIn("op 2", report["mismatch"] or "")  # báo đúng op bị sửa, không nuốt lỗi

    def test_recorder_keeps_arguments_unchanged(self) -> None:
        # Ghi không được sửa đối số: ops ghi lại phải phản ánh đúng giá trị truyền vào `vn` (cue 0..2).
        doc = json.loads(Path(self.results["synth-01-basic"]["ops_path"]).read_text(encoding="utf-8"))
        vn_ops = [op for op in doc["ops"] if op.get("fn", "").endswith("Lesson.vn")]
        self.assertEqual(vn_ops[0]["args"][1:3], [0, 2])


if __name__ == "__main__":
    unittest.main()
