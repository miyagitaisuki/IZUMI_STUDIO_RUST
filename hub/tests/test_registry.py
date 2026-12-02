import tempfile
import unittest
from pathlib import Path

from izumi.mcp_gateway import public_name
from izumi.registry import DEFAULT_SERVICES, Registry, RegistryError


class RegistryDefaults(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.ws = Path(self.tmp.name)
        for name in ("OPENCUT", "imeji", "textts", "demix"):
            (self.ws / name).mkdir()

    def tearDown(self):
        self.tmp.cleanup()

    def reg(self, **cfg):
        return Registry({"workspace": str(self.ws), **cfg}, hub_root=self.ws / "imeji_izumi")

    def test_repo_detection_is_case_insensitive(self):
        reg = self.reg()
        self.assertEqual(reg.repos["opencut"].path, self.ws / "OPENCUT")
        self.assertIsNone(reg.repos["line_cut"].path)

    def test_repo_override_relative_to_workspace(self):
        (self.ws / "khac").mkdir()
        reg = self.reg(repos={"line_cut": "khac"})
        self.assertEqual(reg.repos["line_cut"].path, self.ws / "khac")

    def test_start_order_puts_dependencies_first(self):
        order = [s.name for s in self.reg().start_order(["lesson_jobs"])]
        self.assertEqual(order[-1], "lesson_jobs")
        self.assertLess(order.index("aivis"), order.index("textts"))
        for dep in ("textts", "imeji_v2"):
            self.assertIn(dep, order)

    def test_dependents(self):
        self.assertEqual(set(self.reg().dependents("textts")), {"lesson_jobs"})
        self.assertEqual(set(self.reg().dependents("aivis")), {"textts", "lesson_jobs"})

    def test_service_override_is_deep_merged(self):
        reg = self.reg(services={"textts": {"port": 9000, "mcp": {"deny": ["*delete*"]}}})
        svc = reg.get("textts")
        self.assertEqual(svc.url, "http://127.0.0.1:9000")
        self.assertEqual(svc.mcp["command"], DEFAULT_SERVICES["textts"]["mcp"]["command"])
        self.assertTrue(reg.mcp_denied(svc, "textts_delete_output"))
        self.assertFalse(reg.mcp_denied(svc, "textts_create_audio"))

    def test_publish_denied_by_default(self):
        reg = self.reg()
        self.assertTrue(reg.mcp_denied(reg.get("opencut"), "publish_youtube"))
        self.assertTrue(reg.mcp_denied(reg.get("opencut"), "Upload_Video"))

    def test_placeholders_and_service_urls_in_env(self):
        reg = self.reg()
        svc = reg.get("textts")
        cmd = reg.command_for(svc)
        self.assertEqual(cmd[-4:], ["--host", "127.0.0.1", "--port", "8000"])
        env = reg.env_for(reg.get("lesson_jobs"))
        self.assertEqual(env["TEXTTS_URL"], "http://127.0.0.1:8000")
        self.assertEqual(env["QBANK_URL"], "http://127.0.0.1:8765")
        self.assertEqual(env["IMEJI_URL"], "http://127.0.0.1:8001")
        self.assertEqual(reg.get("qbank").kind, "external")  # QBank là app ngoài, izumi không bật nó
        aivis = reg.get("aivis")
        self.assertEqual(aivis.kind, "daemon")
        self.assertEqual(reg.command_for(aivis)[-4:], ["--host", "127.0.0.1", "--port", "10101"])
        reg_custom = self.reg(aivis_bin="/custom/aivis/run.exe")
        self.assertEqual(reg_custom.command_for(reg_custom.get("aivis"))[0], "/custom/aivis/run.exe")

    def test_repo_venv_python_is_preferred(self):
        venv = self.ws / "textts" / ".venv" / "bin"
        venv.mkdir(parents=True)
        (venv / "python").write_text("")
        reg = self.reg()
        self.assertEqual(reg.python_for(reg.get("textts")), str(venv / "python"))

    def test_invalid_configs(self):
        with self.assertRaises(RegistryError):
            self.reg(services={"x": {"kind": "daemon"}})  # thiếu command
        with self.assertRaises(RegistryError):
            self.reg(services={"textts": {"unknown_key": 1}})
        with self.assertRaises(RegistryError):
            self.reg(services={"textts": {"depends_on": ["khong_co"]}})
        with self.assertRaises(RegistryError):
            self.reg(services={"aivis": {"depends_on": ["lesson_jobs"]}})  # vòng

    def test_public_name(self):
        self.assertEqual(public_name("textts", "textts_create_audio"), "textts__create_audio")
        self.assertEqual(public_name("qbank", "list_tree"), "qbank__list_tree")
        self.assertEqual(public_name("imeji", "imeji_"), "imeji__imeji_")


if __name__ == "__main__":
    unittest.main()
