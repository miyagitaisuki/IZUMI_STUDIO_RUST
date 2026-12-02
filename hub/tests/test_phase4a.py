"""Unit tests cho Pha 4A: contracts (IZUMI_HUB_URL + docstring/comment skip) và doctor (realesrgan + nvidia-gpu)."""
from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from unittest import mock

from izumi import contracts, doctor
from izumi.registry import IS_WINDOWS, MONO_PATHS, Registry


def _write(p: Path, text: str) -> None:
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


class Phase4ATests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.studio = Path(self.tmp.name) / "studio"
        for rel in MONO_PATHS.values():
            (self.studio / rel).mkdir(parents=True)
        (self.studio / "hub").mkdir()
        self.textts = self.studio / "services/textts"
        _write(
            self.textts / "server.py",
            '@app.get("/api/v1/health", summary="x")\n'
            'parser.add_argument("--port", type=int, default=8000, help="x")\n',
        )
        _write(self.textts / "ai_tools/mcp_server.py", "# mcp\n")
        off = {n: {"enabled": False} for n in ("qbank", "imeji", "imeji_v2", "lesson_jobs", "opencut", "line_cut", "blender")}
        self.reg = Registry({"services": off}, hub_root=self.studio / "hub")

    def tearDown(self):
        self.tmp.cleanup()

    def test_contracts_allows_izumi_hub_url_and_ignores_docstrings(self):
        _write(
            self.studio / "apps/opencut/pipeline/sample.py",
            '"""Gọi http://127.0.0.1:8000 khi chạy local."""\n'
            '# Ghi chú: mặc định http://127.0.0.1:8000\n'
            'import os\n'
            'HUB = os.environ.get("IZUMI_HUB_URL", "http://127.0.0.1:7777")\n',
        )
        found = contracts.check(self.reg, scan_code=True)
        hub_warns = [f for f in found if f.service == "env" and f.kind == "IZUMI_HUB_URL"]
        hard_warns = [f for f in found if f.kind == "hardcoded"]
        self.assertEqual(hub_warns, [])
        self.assertEqual(hard_warns, [])

    def test_contracts_still_flags_real_hardcoded_port_in_code(self):
        _write(
            self.studio / "apps/opencut/pipeline/bad_hardcode.py",
            'URL = "http://127.0.0.1:8000/api"\n',
        )
        found = contracts.check(self.reg, scan_code=True)
        hard_warns = [f for f in found if f.kind == "hardcoded" and f.service == "textts"]
        self.assertEqual(len(hard_warns), 1)
        self.assertIn("bad_hardcode.py", hard_warns[0].where)

    def test_doctor_realesrgan_and_nvidia_gpu_checks(self):
        exe_name = "realesrgan-ncnn-vulkan.exe" if IS_WINDOWS else "realesrgan-ncnn-vulkan"
        esrgan_file = self.studio / "services/imeji/tools/realesrgan" / exe_name
        _write(esrgan_file, "bin")

        with mock.patch.object(doctor, "_query_nvidia_gpu", return_value=("RTX 5060 Ti", 14200, 16384)):
            checks = doctor.run(self.reg, check_modules=False, check_capacity=False)
        by_name = {(c.group, c.name): c for c in checks}
        self.assertEqual(by_name[("tools", "realesrgan")].level, "ok")
        self.assertEqual(by_name[("tools", "nvidia-gpu")].level, "ok")
        self.assertIn("RTX 5060 Ti", by_name[("tools", "nvidia-gpu")].detail)

        esrgan_file.unlink()
        with mock.patch.object(doctor, "_query_nvidia_gpu", return_value=("RTX 5060 Ti", 2048, 16384)):
            checks_low = doctor.run(self.reg, check_modules=False, check_capacity=False)
        by_name_low = {(c.group, c.name): c for c in checks_low}
        self.assertEqual(by_name_low[("tools", "realesrgan")].level, "warn")
        self.assertEqual(by_name_low[("tools", "nvidia-gpu")].level, "warn")

        with mock.patch.object(doctor, "_query_nvidia_gpu", return_value=None):
            checks_none = doctor.run(self.reg, check_modules=False, check_capacity=False)
        by_name_none = {(c.group, c.name): c for c in checks_none}
        self.assertEqual(by_name_none[("tools", "nvidia-gpu")].level, "warn")


if __name__ == "__main__":
    unittest.main()
