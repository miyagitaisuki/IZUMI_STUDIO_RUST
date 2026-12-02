"""P2: hợp đồng registry ↔ code, `.mcp.json` sinh từ registry."""
from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

from izumi import contracts, machine
from izumi.registry import HUB_ROOT, MONO_PATHS, Registry, is_mono


def _write(p: Path, text: str) -> None:
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_text(text, encoding="utf-8")


class FakeTree(unittest.TestCase):
    """Repo gộp giả có đủ bằng chứng cho textts; các dịch vụ khác tắt."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        root = Path(self.tmp.name)
        self.studio = root / "studio"
        for rel in MONO_PATHS.values():
            (self.studio / rel).mkdir(parents=True)
        (self.studio / "hub").mkdir()
        self.textts = self.studio / "services/textts"
        _write(self.textts / "server.py",
               '@app.get("/api/v1/health", summary="x")\n'
               'parser.add_argument("--port", type=int, default=8000, help="x")\n')
        _write(self.textts / "ai_tools/mcp_server.py", "# mcp\n")
        off = {n: {"enabled": False} for n in ("qbank", "imeji", "imeji_v2", "lesson_jobs", "opencut", "line_cut", "blender")}
        self.cfg = {"services": off}

    def tearDown(self):
        self.tmp.cleanup()

    def reg(self, **extra):
        cfg = json.loads(json.dumps(self.cfg))
        for k, v in extra.items():
            cfg["services"].setdefault(k, {}).update(v)
        return Registry(cfg, hub_root=self.studio / "hub")

    def by_kind(self, found, service):
        return {f.kind: f.level for f in found if f.service == service}

    def test_matching_code_is_ok(self):
        found = contracts.check(self.reg())
        kinds = self.by_kind(found, "textts")
        self.assertEqual({k: kinds[k] for k in ("health", "port", "mcp")}, {"health": "ok", "port": "ok", "mcp": "ok"})
        self.assertEqual(kinds["commands"], "warn")  # chưa có bản nhớ danh mục lệnh
        self.assertEqual(contracts.summary(found)["fail"], 0)

    def test_registry_drift_is_fail(self):
        found = contracts.check(self.reg(textts={"port": 8100, "health": "/healthz"}))
        self.assertEqual(self.by_kind(found, "textts")["port"], "fail")
        self.assertEqual(self.by_kind(found, "textts")["health"], "fail")

    def test_missing_mcp_file_is_fail(self):
        (self.textts / "ai_tools/mcp_server.py").unlink()
        self.assertEqual(self.by_kind(contracts.check(self.reg()), "textts")["mcp"], "fail")

    def test_hardcoded_address_and_unknown_env(self):
        _write(self.textts / "core/client.py",
               'URL = "http://127.0.0.1:8000/api"\n'
               'OK = os.environ.get("TEXTTS_URL", "http://127.0.0.1:8000")\n'
               'X = os.environ.get("BI_AN_URL")\n'
               'Y = os.environ.get("SD_WEBUI_URL")\n')
        _write(self.textts / "tests/test_x.py", 'URL = "http://127.0.0.1:8000"\n')  # test: bỏ qua
        found = contracts.check(self.reg())
        hard = [f for f in found if f.kind == "hardcoded"]
        self.assertEqual(len(hard), 1)
        self.assertIn("core/client.py", hard[0].where)
        self.assertNotIn("test_x.py", hard[0].where)
        envs = {f.kind for f in found if f.service == "env"}
        self.assertEqual(envs, {"BI_AN_URL"})  # SD_WEBUI_URL là dịch vụ ngoài, TEXTTS_URL registry cấp

    def test_quick_mode_skips_code_scan(self):
        _write(self.textts / "core/client.py", 'URL = "http://127.0.0.1:8000/api"\n')
        self.assertFalse([f for f in contracts.check(self.reg(), scan_code=False) if f.kind == "hardcoded"])


class McpJson(unittest.TestCase):
    def test_project_mcp_json(self):
        with tempfile.TemporaryDirectory() as t:
            reg = Registry({}, hub_root=Path(t) / "hub")
            full = machine.project_mcp_json(reg)["mcpServers"]["izumi"]
            self.assertEqual(full["args"], ["-m", "izumi", "mcp"])
            self.assertEqual(full["env"]["PYTHONPATH"], str(Path(t) / "hub"))
            video = machine.project_mcp_json(reg, profile="video")["mcpServers"]["izumi"]
            self.assertEqual(video["args"][-2:], ["--profile", "video"])
            with self.assertRaises(Exception):
                machine.project_mcp_json(reg, profile="khong-co")


@unittest.skipUnless(is_mono(HUB_ROOT.parent), "chỉ chạy trong repo gộp izumi-studio")
class RealTree(unittest.TestCase):
    """Hợp đồng với code thật: lỗi ở đây nghĩa là registry và một dịch vụ đã lệch nhau."""

    def test_no_contract_drift(self):
        reg = Registry({}, hub_root=HUB_ROOT)
        bad = [f.to_dict() for f in contracts.check(reg, scan_code=False) if f.level == "fail"]
        self.assertEqual(bad, [])


if __name__ == "__main__":
    unittest.main()
