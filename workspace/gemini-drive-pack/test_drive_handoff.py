"""Pha 3: Kiểm thử khóa lạc quan (`rev` + `updated_by`) trong `drive_handoff.py`."""
from __future__ import annotations

import io
import json
import tempfile
import unittest
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

import drive_handoff


class DriveHandoffOptimisticLockTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.orig_lessons = drive_handoff.LESSONS_DIR
        drive_handoff.LESSONS_DIR = Path(self.tmp.name) / "lessons"

    def tearDown(self):
        drive_handoff.LESSONS_DIR = self.orig_lessons
        self.tmp.cleanup()

    def test_pull_increments_rev_from_zero_to_one(self):
        uploaded = []
        with mock.patch.object(drive_handoff, "_find_lesson_folder", return_value={"id": "fld1", "name": "bai-1"}),              mock.patch.object(drive_handoff, "_read_remote_handoff", side_effect=[
                 ({"lesson_id": "bai-1", "status": "READY_FOR_GATE"}, "ho1"),
                 ({"lesson_id": "bai-1", "status": "READY_FOR_GATE"}, "ho1"),
             ]),              mock.patch.object(drive_handoff, "_download_folder_recursive", return_value=[]),              mock.patch.object(drive_handoff, "_drive_upsert", side_effect=lambda p, f, i: uploaded.append(p.read_text(encoding="utf-8"))):
            rc = drive_handoff.cmd_pull("bai-1", "bai_moi")
        self.assertEqual(rc, 0)
        self.assertIn('"rev": 1', uploaded[0])
        self.assertIn('"updated_by": "izumi-local"', uploaded[0])

    def test_done_raises_conflict_when_remote_rev_changed(self):
        with mock.patch.object(drive_handoff, "_find_lesson_folder", return_value={"id": "fld1", "name": "bai-1"}),              mock.patch.object(drive_handoff, "_read_remote_handoff", side_effect=[
                 ({"lesson_id": "bai-1", "status": "IN_LOCAL_BUILD", "rev": 2}, "ho1"),
                 ({"lesson_id": "bai-1", "status": "NEEDS_CLOUD_FIX", "rev": 3, "updated_by": "nagi-cloud"}, "ho1"),
             ]):
            with self.assertRaises(drive_handoff.HandoffConflictError):
                drive_handoff.cmd_done("bai-1", "bai_moi")

    def test_done_force_overrides_conflict(self):
        uploaded = []
        with mock.patch.object(drive_handoff, "_find_lesson_folder", return_value={"id": "fld1", "name": "bai-1"}),              mock.patch.object(drive_handoff, "_read_remote_handoff", return_value=(
                 {"lesson_id": "bai-1", "status": "IN_LOCAL_BUILD", "rev": 2}, "ho1"
             )),              mock.patch.object(drive_handoff, "_drive_upsert", side_effect=lambda p, f, i: uploaded.append(p.read_text(encoding="utf-8"))):
            rc = drive_handoff.cmd_done("bai-1", "bai_moi", force=True)
        self.assertEqual(rc, 0)
        self.assertIn('"rev": 3', uploaded[0])


class DriveHandoffHistoryTests(unittest.TestCase):
    """Nhật ký `history`: chỉ thêm dòng, ghi ai/làm gì/lúc nào và hash của bản đang duyệt."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.orig_lessons = drive_handoff.LESSONS_DIR
        drive_handoff.LESSONS_DIR = Path(self.tmp.name) / "lessons"
        self.lesson = drive_handoff.LESSONS_DIR / "bai-1"
        self.lesson.mkdir(parents=True)
        (self.lesson / "storyboard.json").write_text('{"v": 1}', encoding="utf-8")

    def tearDown(self):
        drive_handoff.LESSONS_DIR = self.orig_lessons
        self.tmp.cleanup()

    def run_cmd(self, fn, remote, *args, **kw):
        uploaded = []
        with mock.patch.object(drive_handoff, "_find_lesson_folder", return_value={"id": "fld1", "name": "bai-1"}), \
             mock.patch.object(drive_handoff, "_read_remote_handoff", return_value=(remote, "ho1")), \
             mock.patch.object(drive_handoff, "_drive_upsert",
                               side_effect=lambda p, f, i: uploaded.append(json.loads(p.read_text(encoding="utf-8")))):
            self.assertEqual(fn(*args, **kw), 0)
        return uploaded[-1]

    def test_approve_appends_without_changing_status_and_keeps_old_events(self):
        old = {"at": "2026-12-01T00:00:00+00:00", "by": "nagi-cloud", "action": "ready", "from": "TODO",
               "to": "READY_FOR_GATE"}
        remote = {"lesson_id": "bai-1", "status": "IN_LOCAL_BUILD", "rev": 4, "history": [old]}
        ho = self.run_cmd(drive_handoff.cmd_approve, remote, "bai-1", "kich-ban", "thay", "ok, sửa câu 3", "bai_moi")
        self.assertEqual(ho["status"], "IN_LOCAL_BUILD")
        self.assertEqual(ho["rev"], 5)
        self.assertEqual(ho["history"][0], old)
        ev = ho["history"][1]
        self.assertEqual((ev["by"], ev["action"], ev["note"]), ("thay", "approve:kich-ban", "ok, sửa câu 3"))
        self.assertEqual(set(ev["files"]), {"storyboard.json"})

    def test_done_records_the_transition(self):
        ho = self.run_cmd(drive_handoff.cmd_done, {"lesson_id": "bai-1", "status": "IN_LOCAL_BUILD", "rev": 1},
                          "bai-1", "bai_moi")
        ev = ho["history"][-1]
        self.assertEqual((ev["action"], ev["from"], ev["to"], ev["by"]), ("done", "IN_LOCAL_BUILD", "DONE", "izumi-local"))

    def test_hash_changes_when_the_reviewed_file_changes(self):
        first = drive_handoff._file_hashes(self.lesson)["storyboard.json"]
        (self.lesson / "storyboard.json").write_text('{"v": 2}', encoding="utf-8")
        self.assertNotEqual(drive_handoff._file_hashes(self.lesson)["storyboard.json"], first)

    def test_unknown_step_is_refused(self):
        with self.assertRaises(ValueError):
            drive_handoff.cmd_approve("bai-1", "tu-duyet", "thay", "", "bai_moi")

    def test_log_prints_history(self):
        (self.lesson / "handoff.json").write_text(json.dumps({"history": [
            {"at": "t1", "by": "thay", "action": "approve:video", "from": "IN_LOCAL_BUILD", "to": "IN_LOCAL_BUILD"}]}),
            encoding="utf-8")
        buf = io.StringIO()
        with redirect_stdout(buf):
            self.assertEqual(drive_handoff.cmd_log("bai-1"), 0)
        self.assertIn("approve:video", buf.getvalue())


if __name__ == "__main__":
    unittest.main()
