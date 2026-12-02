import unittest

from izumi import health
from izumi.registry import Registry
from izumi.supervisor import Supervisor, pid_alive
from tests.helpers import config, free_port, http_service, make_workspace


class SupervisorTest(unittest.TestCase):
    def setUp(self):
        self.tmp, self.root = make_workspace()
        self.p1, self.p2 = free_port(), free_port()
        self.reg = Registry(config(
            self.root,
            base=http_service(self.p1),
            app=http_service(self.p2, depends_on=["base"], env={"DEP_URL": "{url}"}),
        ))
        self.sup = Supervisor(self.reg)

    def tearDown(self):
        self.sup.stop()
        self.tmp.cleanup()

    def test_up_status_down(self):
        res = self.sup.start(["app"], log=lambda m: None)
        self.assertEqual([r.name for r in res], ["base", "app"])
        self.assertTrue(all(r.ok and r.action == "started" for r in res), res)
        rows = {r["name"]: r for r in self.sup.status()}
        self.assertEqual(rows["app"]["state"], "up")
        self.assertTrue(rows["app"]["managed"])
        # biến {url} trong env được thay bằng URL của chính dịch vụ
        self.assertEqual(rows["app"]["info"]["dep"], f"http://127.0.0.1:{self.p2}")
        pid = rows["base"]["pid"]

        again = self.sup.start(["base"], log=lambda m: None)
        self.assertEqual(again[0].action, "running")  # không bật trùng

        stopped = self.sup.stop(["base"])  # tắt base kéo theo app (phụ thuộc vào base)
        self.assertEqual([r.name for r in stopped], ["app", "base"])
        self.assertFalse(pid_alive(pid))
        self.assertFalse(health.check(self.reg.get("base")).up)

    def test_stop_only(self):
        self.sup.start(["app"], log=lambda m: None)
        res = self.sup.stop(["base"], with_dependents=False)
        self.assertEqual([r.name for r in res], ["base"])
        self.assertTrue(health.check(self.reg.get("app")).up)

    def test_crash_reports_log_tail_and_soft_dependency(self):
        reg = Registry(config(
            self.root,
            base=http_service(self.p1, env={"FAKE_CRASH": "1"}),
            app=http_service(self.p2, depends_on=["base"]),
        ))
        sup = Supervisor(reg)
        try:
            res = {r.name: r for r in sup.start(["app"], log=lambda m: None)}
            self.assertFalse(res["base"].ok)
            self.assertIn("boom: cấu hình hỏng", res["base"].detail)
            self.assertTrue(res["app"].ok)  # phụ thuộc mềm: app vẫn bật
            self.assertIn("phụ thuộc chưa chạy: base", res["app"].detail)
            self.assertIsNone(sup.managed_pid("base"))
        finally:
            sup.stop()

    def test_stop_service_started_by_another_live_process(self):
        """Dashboard (tiến trình khác, vẫn sống) bật dịch vụ; `izumi down` ở cửa sổ khác phải tắt được."""
        import json
        import subprocess
        import sys
        import time

        cfg = self.root / "cfg.json"
        cfg.write_text(json.dumps(self.reg.config), encoding="utf-8")
        code = ("import sys,time,json; from pathlib import Path;"
                "from izumi.registry import Registry; from izumi.supervisor import Supervisor;"
                "r=Registry.load(Path(sys.argv[1])); res=Supervisor(r).start(['base'], log=lambda m: None);"
                "print('ok' if res[-1].ok else res[-1].detail, flush=True); time.sleep(60)")
        hub = subprocess.Popen([sys.executable, "-c", code, str(cfg)], stdout=subprocess.PIPE, text=True)
        try:
            self.assertEqual(hub.stdout.readline().strip(), "ok")
            res = self.sup.stop(["base"])
            self.assertTrue(res[0].ok, res[0].detail)
            time.sleep(0.2)
            self.assertFalse(health.check(self.reg.get("base")).up)
            self.assertIsNone(self.sup.managed_pid("base"))
        finally:
            hub.kill()
            hub.wait()
            hub.stdout.close()

    def test_missing_repo(self):
        reg = Registry(config(self.root, ghost=http_service(self.p1, repo="ghost")) |
                       {"repos": {"ghost": {"path": str(self.root / "khong_co")}}})
        res = Supervisor(reg).start(["ghost"], log=lambda m: None)
        self.assertFalse(res[0].ok)
        self.assertEqual(res[0].action, "missing")

    def test_external_service_is_never_spawned(self):
        reg = Registry(config(self.root, ext={"title": "Ext", "kind": "external", "port": self.p1, "health": "/health"}))
        res = Supervisor(reg).start(["ext"], log=lambda m: None)
        self.assertEqual(res[0].action, "external")
        self.assertFalse(res[0].ok)


if __name__ == "__main__":
    unittest.main()
