import json
import threading
import unittest
import urllib.error
import urllib.request
from http.server import ThreadingHTTPServer

from izumi import pipeline
from izumi.registry import Registry
from izumi.server import is_loopback, make_handler, mcp_config, serve
from izumi.supervisor import Supervisor
from tests.helpers import config, free_port, http_service, make_workspace

NO_PROXY = urllib.request.build_opener(urllib.request.ProxyHandler({}))


class HubServerTest(unittest.TestCase):
    token = None

    @classmethod
    def setUpClass(cls):
        cls.tmp, root = make_workspace()
        cls.svc_port = free_port()
        cls.reg = Registry(config(root, lesson_jobs=http_service(cls.svc_port, title="Jobs")))
        cls.sup = Supervisor(cls.reg)
        cls.port = free_port()
        allowed = {f"127.0.0.1:{cls.port}", f"localhost:{cls.port}"}
        cls.httpd = ThreadingHTTPServer(("127.0.0.1", cls.port), make_handler(cls.reg, cls.sup, cls.token, allowed))
        threading.Thread(target=cls.httpd.serve_forever, daemon=True).start()

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()
        cls.httpd.server_close()
        cls.sup.stop()
        cls.tmp.cleanup()

    def call(self, method, path, body=None, headers=None):
        h = {"X-Izumi": "1"} if method != "GET" else {}
        h.update(headers or {})
        data = json.dumps(body).encode() if body is not None else None
        req = urllib.request.Request(f"http://127.0.0.1:{self.port}{path}", data=data, method=method, headers=h)
        try:
            with NO_PROXY.open(req, timeout=30) as r:
                raw, code = r.read(), r.status
        except urllib.error.HTTPError as e:
            raw, code = e.read(), e.code
        try:
            return code, json.loads(raw)
        except json.JSONDecodeError:
            return code, raw.decode()


class OpenHub(HubServerTest):
    def test_dashboard_and_health(self):
        code, page = self.call("GET", "/")
        self.assertEqual(code, 200)
        self.assertIn("Izumi", page)
        self.assertEqual(self.call("GET", "/api/health")[1]["ok"], True)

    def test_lifecycle_overview_and_proxy(self):
        code, res = self.call("POST", "/api/services/lesson_jobs/start", {})
        self.assertEqual(code, 200, res)
        self.assertTrue(res["results"][0]["ok"], res)
        rows = {r["name"]: r for r in self.call("GET", "/api/status")[1]}
        self.assertEqual(rows["lesson_jobs"]["state"], "up")

        ov = self.call("GET", "/api/overview")[1]["lesson_jobs"]
        self.assertTrue(ov["available"])
        self.assertEqual(ov["counts"], {"awaiting_approval": 1, "running": 1})
        self.assertEqual(ov["active"], 1)
        self.assertEqual(ov["attention"][0]["name"], "bai1")
        self.assertEqual(ov["youtube_quota"]["remaining"], 8400)

        code, body = self.call("GET", "/svc/lesson_jobs/quota")
        self.assertEqual((code, body["used"]), (200, 1600))
        code, body = self.call("POST", "/svc/lesson_jobs/jobs/x/retry", {"force": True},
                               {"X-Service-Authorization": "Bearer abc", "Authorization": "Bearer hub-only"})
        self.assertEqual(body, {"echo": {"force": True}, "auth": "Bearer abc"})

        logs = self.call("GET", "/api/logs/lesson_jobs?lines=5")[1]
        self.assertTrue(any("izumi start" in ln or "listening" in ln for ln in logs["lines"]))

        code, res = self.call("POST", "/api/services/lesson_jobs/stop", {})
        self.assertEqual(res["results"][0]["action"], "stopped")
        self.assertEqual(pipeline.lesson_jobs(self.reg)["available"], False)

    def test_csrf_and_host_guards(self):
        req = urllib.request.Request(f"http://127.0.0.1:{self.port}/api/up", data=b"{}", method="POST")
        with self.assertRaises(urllib.error.HTTPError) as cm:
            NO_PROXY.open(req, timeout=5)
        self.assertEqual(cm.exception.code, 403)
        code, body = self.call("GET", "/api/status", headers={"Host": "evil.example:80"})
        self.assertEqual(code, 403)

    def test_errors(self):
        self.assertEqual(self.call("GET", "/api/logs/khong_co")[0], 400)
        self.assertEqual(self.call("POST", "/api/up", {"services": "x"})[0], 400)
        self.assertEqual(self.call("GET", "/khong-co")[0], 404)
        self.assertIn("claude mcp add izumi", self.call("GET", "/api/mcp-config")[1]["claude_code"])

    def test_management_endpoints(self):
        code, c = self.call("GET", "/api/contracts?scan=0")
        self.assertEqual(code, 200)
        self.assertIn("summary", c)
        self.assertIn("findings", c)

        code, m = self.call("GET", "/api/machine")
        self.assertEqual(code, 200)
        self.assertIn("links", m)
        self.assertIn("secrets", m)
        self.assertIn("data", m)

        code, l = self.call("GET", "/api/lessons")
        self.assertEqual(code, 200)
        self.assertIn("rows", l)

        code, a = self.call("GET", "/api/assets")
        self.assertEqual(code, 200)
        self.assertIn("items", a)
        self.assertEqual(self.call("GET", "/api/assets/file?path=../secret.txt")[0], 400)


class TokenHub(HubServerTest):
    token = "bi-mat"

    def test_token_required(self):
        self.assertEqual(self.call("GET", "/api/status")[0], 401)
        code, _ = self.call("GET", "/api/status", headers={"Authorization": "Bearer bi-mat"})
        self.assertEqual(code, 200)
        self.assertEqual(self.call("GET", "/")[0], 200)  # trang dashboard tự hỏi token


class ServeGuards(unittest.TestCase):
    def test_refuses_public_bind_without_token(self):
        self.assertTrue(is_loopback("127.0.0.1") and is_loopback("localhost") and is_loopback("::1"))
        self.assertFalse(is_loopback("0.0.0.0"))
        reg = Registry({"services": {}})
        self.assertEqual(serve(reg, "0.0.0.0", free_port()), 2)

    def test_mcp_config_shape(self):
        cfg = mcp_config(Registry({}))
        self.assertEqual(cfg["claude_desktop"]["mcpServers"]["izumi"]["args"], ["-m", "izumi", "mcp"])


if __name__ == "__main__":
    unittest.main()
