"""P3: nhóm dịch vụ (imeji + imeji_v2), vòng đời lessons/ (lưu trữ, khôi phục)."""
from __future__ import annotations

import json
import os
import tempfile
import time
import unittest
from pathlib import Path

from izumi import lessons
from izumi.registry import Registry


class Groups(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        ws = Path(self.tmp.name)
        for name in ("OPENCUT", "imeji", "textts", "demix"):
            (ws / name).mkdir()
        self.reg = Registry({"workspace": str(ws)}, hub_root=ws / "imeji_izumi")

    def tearDown(self):
        self.tmp.cleanup()

    def test_imeji_group(self):
        # Pha 1B: imeji v1 đã đóng mặc định (enabled=False), nhóm chỉ còn imeji_v2.
        self.assertEqual(self.reg.with_group(["imeji_v2"]), ["imeji_v2"])
        self.assertFalse(self.reg.services["imeji"].enabled)

        self.assertEqual(self.reg.with_group(["textts"]), ["textts"])

    def test_group_member_disabled_is_skipped(self):
        # Khi bật tường minh imeji v1 trong izumi.json, nhóm gồm cả hai; tắt v2 thì chỉ còn v1.
        reg_both = Registry({**self.reg.config, "services": {"imeji": {"enabled": True}}}, hub_root=self.reg.hub_root)
        self.assertEqual(reg_both.with_group(["imeji"]), ["imeji", "imeji_v2"])
        self.assertEqual(reg_both.with_group(["imeji_v2"]), ["imeji_v2", "imeji"])
        reg_v1 = Registry(
            {**self.reg.config, "services": {"imeji": {"enabled": True}, "imeji_v2": {"enabled": False}}},
            hub_root=self.reg.hub_root,
        )
        self.assertEqual(reg_v1.with_group(["imeji"]), ["imeji"])

    def test_lesson_jobs_needs_imeji_v2(self):
        order = [s.name for s in self.reg.start_order(["lesson_jobs"])]
        self.assertLess(order.index("imeji_v2"), order.index("lesson_jobs"))


def _file(p: Path, size: int, age_days: float = 0) -> None:
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(b"x" * size)
    t = time.time() - age_days * 86400
    os.utime(p, (t, t))


class Lessons(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        base = Path(self.tmp.name)
        self.root, self.dest = base / "lessons", base / "kho"
        old = self.root / "bai-cu"
        _file(old / "bai-cu.final.mp4", 10, age_days=30)
        _file(old / "bai-cu.short.final.mp4", 5, age_days=30)
        _file(old / "bai-cu.mp4", 100)
        _file(old / "bai-cu.intro.mp4", 20)
        _file(old / "bai-cu.visuals.json", 3)
        _file(old / "bai-cu.thumb.png", 4)
        _file(old / "textts" / "L001.wav", 7)
        _file(old / "_preview" / "01.png", 8)
        _file(old / "preview_chalk" / "a.png", 9)
        new = self.root / "bai-moi"
        _file(new / "bai-moi.final.mp4", 10, age_days=1)
        _file(new / "bai-moi.mp4", 50)
        _file(self.root / "chua-xong" / "chua-xong.mp4", 40)
        _file(self.root / "_engine" / "x.mp4", 1)  # thư mục bắt đầu bằng "_": không phải bài

    def tearDown(self):
        self.tmp.cleanup()

    def test_plan(self):
        rows = {r["lesson"]: r for r in lessons.plan(self.root, days=14)}
        self.assertNotIn("_engine", rows)
        self.assertTrue(rows["bai-cu"]["eligible"])
        self.assertEqual(set(rows["bai-cu"]["movable"]),
                         {"bai-cu.mp4", "bai-cu.intro.mp4", "_preview", "preview_chalk"})
        self.assertEqual(rows["bai-cu"]["movable_bytes"], 137)
        self.assertFalse(rows["bai-moi"]["eligible"])
        self.assertFalse(rows["chua-xong"]["eligible"])

    def test_dry_run_moves_nothing(self):
        rows = lessons.archive(self.root, self.dest, days=14)
        self.assertEqual([r["lesson"] for r in rows], ["bai-cu"])
        self.assertTrue((self.root / "bai-cu" / "bai-cu.mp4").is_file())
        self.assertFalse(self.dest.exists())

    def test_archive_and_restore(self):
        lessons.archive(self.root, self.dest, days=14, apply=True)
        cu = self.root / "bai-cu"
        for keep in ("bai-cu.final.mp4", "bai-cu.short.final.mp4", "bai-cu.visuals.json", "bai-cu.thumb.png",
                     "textts/L001.wav"):
            self.assertTrue((cu / keep).is_file(), keep)
        self.assertFalse((cu / "bai-cu.mp4").exists())
        self.assertTrue((self.dest / "bai-cu" / "_preview" / "01.png").is_file())
        manifest = json.loads((self.dest / "archive.json").read_text(encoding="utf-8"))
        self.assertIn("bai-cu", manifest["lessons"])
        self.assertTrue((self.root / "bai-moi" / "bai-moi.mp4").is_file())  # bài mới: không đụng

        dry = lessons.restore(self.dest, "bai-cu")
        self.assertFalse((cu / "bai-cu.mp4").exists())
        self.assertEqual(len(dry["would_restore"]), 4)
        lessons.restore(self.dest, "bai-cu", apply=True)
        self.assertEqual((cu / "bai-cu.mp4").stat().st_size, 100)
        self.assertTrue((cu / "preview_chalk" / "a.png").is_file())
        manifest = json.loads((self.dest / "archive.json").read_text(encoding="utf-8"))
        self.assertNotIn("bai-cu", manifest["lessons"])

    def test_relocate(self):
        f = self.root / "bai-cu" / "bai-cu.project.json"
        f.write_text(json.dumps({"path": "D:\\AI\\OPENCUT\\lessons\\bai-cu\\a.wav", "web": "d:/ai/opencut/x.png",
                                 "khac": "D:\\AI\\OPENCUT_cu\\y", "goc": "D:\\AI\\OPENCUT"}), encoding="utf-8")
        backup = Path(self.tmp.name) / "bk"
        dry = lessons.relocate(self.root, r"D:\AI\OPENCUT", r"E:\Studio\apps\opencut", backup=backup)
        self.assertEqual(dry, [{"file": "bai-cu/bai-cu.project.json", "replacements": 3}])
        self.assertIn("OPENCUT\\\\lessons", f.read_text(encoding="utf-8"))  # chưa ghi
        lessons.relocate(self.root, r"D:\AI\OPENCUT", r"E:\Studio\apps\opencut", backup=backup, apply=True)
        data = json.loads(f.read_text(encoding="utf-8"))
        self.assertEqual(data["path"], "E:\\Studio\\apps\\opencut\\lessons\\bai-cu\\a.wav")
        self.assertEqual(data["web"], "E:/Studio/apps/opencut/x.png")
        self.assertEqual(data["khac"], "D:\\AI\\OPENCUT_cu\\y")  # không đụng thư mục khác tên
        self.assertEqual(data["goc"], "E:\\Studio\\apps\\opencut")
        self.assertIn("OPENCUT", (backup / "bai-cu" / "bai-cu.project.json").read_text(encoding="utf-8"))

    def test_relocate_sqlite(self):
        import sqlite3

        db = Path(self.tmp.name) / "opencut.db"
        con = sqlite3.connect(db)
        con.execute("create table jobs (id text, spec text, path text, n integer)")
        spec = json.dumps({"project": "D:\\AI\\OPENCUT\\lessons\\a\\a.project.json", "w": "D:/AI/OPENCUT/x"})
        con.execute("insert into jobs values ('j1', ?, ?, 1)", (spec, "D:\\AI\\OPENCUT\\lessons\\a.mp4"))
        con.execute("insert into jobs values ('j2', ?, ?, 2)", ("{}", "D:\\AI\\OPENCUT_cu\\b"))
        con.commit()
        con.close()
        dry = lessons.relocate_sqlite(db, r"D:\AI\OPENCUT", r"E:\S\opencut")
        self.assertEqual(dry, [{"table": "jobs", "replacements": 3}])
        bk = Path(self.tmp.name) / "bk"
        lessons.relocate_sqlite(db, r"D:\AI\OPENCUT", r"E:\S\opencut", backup=bk, apply=True)
        con = sqlite3.connect(db)
        (spec2, path2), (path3,) = (con.execute("select spec, path from jobs where id='j1'").fetchone(),
                                    con.execute("select path from jobs where id='j2'").fetchone())
        con.close()
        self.assertEqual(json.loads(spec2), {"project": "E:\\S\\opencut\\lessons\\a\\a.project.json", "w": "E:/S/opencut/x"})
        self.assertEqual(path2, "E:\\S\\opencut\\lessons\\a.mp4")
        self.assertEqual(path3, "D:\\AI\\OPENCUT_cu\\b")
        self.assertTrue((bk / "opencut.db").is_file())

    def test_archive_inside_lessons_is_refused(self):
        with self.assertRaises(ValueError):
            lessons.archive(self.root, self.root / "kho", apply=True)


if __name__ == "__main__":
    unittest.main()
