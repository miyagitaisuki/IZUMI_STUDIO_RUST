"""pack_check: so gói Drive cục bộ với Drive (Drive giả lập, không gọi mạng)."""
from __future__ import annotations

import hashlib
import tempfile
import unittest
from pathlib import Path

import pack_check

FOLDER = "application/vnd.google-apps.folder"


class PackCheck(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.pack = Path(self.tmp.name)
        (self.pack / "01_QUY-TAC").mkdir()
        (self.pack / "01_QUY-TAC" / "DESIGN.md").write_bytes(b"design v2")
        (self.pack / "01_QUY-TAC" / "CATALOG.md").write_bytes(b"catalog")
        (self.pack / "README.md").write_bytes(b"readme")
        (self.pack / "build_pack.ps1").write_bytes(b"skip me")
        (self.pack / "03_MOI").mkdir()
        (self.pack / "03_MOI" / "new.md").write_bytes(b"new")

    def tearDown(self):
        self.tmp.cleanup()

    def drive(self, folder_id):
        md5 = lambda b: hashlib.md5(b).hexdigest()  # noqa: E731
        return {
            "root": [{"name": "01_QUY-TAC", "id": "q", "mimeType": FOLDER},
                     {"name": "README.md", "id": "r", "size": "6"},
                     {"name": "old.md", "id": "o", "md5Checksum": md5(b"x")}],
            "q": [{"name": "DESIGN.md", "id": "d", "md5Checksum": md5(b"design v1")},
                  {"name": "CATALOG.md", "id": "c", "md5Checksum": md5(b"catalog")}],
        }[folder_id]

    def test_statuses(self):
        rows = dict((rel, st) for st, rel in pack_check.compare(self.pack, "root", self.drive))
        self.assertEqual(rows["01_QUY-TAC/DESIGN.md"], "DIFF")
        self.assertEqual(rows["01_QUY-TAC/CATALOG.md"], "OK")
        self.assertEqual(rows["README.md"], "OK")            # không có md5 thì so size
        self.assertEqual(rows["03_MOI/new.md"], "MISSING")   # thư mục chưa có trên Drive
        self.assertEqual(rows["old.md"], "EXTRA")
        self.assertNotIn("build_pack.ps1", rows)


if __name__ == "__main__":
    unittest.main()
