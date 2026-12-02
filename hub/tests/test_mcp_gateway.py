import io
import json
import unittest

from izumi.mcp_gateway import Gateway, serve_stdio
from izumi.registry import Registry
from izumi.supervisor import Supervisor
from tests.helpers import config, free_port, http_service, make_workspace


class GatewayTest(unittest.TestCase):
    def setUp(self):
        self.tmp, root = make_workspace()
        self.port = free_port()
        self.reg = Registry(config(
            root,
            fake=http_service(self.port, mcp={"command": ["{python}", "mcp.py"]}),
            broken={"title": "Broken", "kind": "tool", "repo": "fake", "mcp": {"command": ["khong-co-lenh-nay"]}},
        ))
        self.gw = Gateway(self.reg)

    def tearDown(self):
        self.gw.close()
        Supervisor(self.reg).stop()
        self.tmp.cleanup()

    def test_aggregates_namespaces_and_filters(self):
        names = {t["name"] for t in self.gw.list_tools()}
        self.assertIn("fake__hello", names)  # tiền tố "fake_" bị bỏ, thay bằng "fake__"
        self.assertIn("izumi_status", names)
        self.assertNotIn("fake__publish_now", names)  # bị chặn mặc định
        state = self.gw.mcp_state()
        self.assertEqual(state["fake"]["hidden"], ["publish_now"])
        self.assertIn("khong-co-lenh-nay", state["broken"]["error"])  # server lỗi không làm hỏng phần còn lại

    def test_call_autostarts_daemon(self):
        res = self.gw.call_tool("fake__hello", {"who": "Izumi"})
        self.assertFalse(res.get("isError"), res)
        self.assertEqual(res["content"][0]["text"], "hello Izumi via fake_hello")
        self.assertIsNotNone(Supervisor(self.reg).managed_pid("fake"))

    def test_denied_and_unknown(self):
        res = self.gw.call_tool("fake__publish_now", {})
        self.assertTrue(res["isError"])
        self.assertIn("bị chặn", res["content"][0]["text"])
        self.assertTrue(self.gw.call_tool("fake__khong_co", {})["isError"])

    def test_hub_tool(self):
        res = self.gw.call_tool("izumi_status", {})
        data = json.loads(res["content"][0]["text"])
        self.assertEqual([s["name"] for s in data["services"]], ["fake", "broken"])

    def test_stdio_protocol(self):
        msgs = [
            {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05"}},
            {"jsonrpc": "2.0", "method": "notifications/initialized"},
            {"jsonrpc": "2.0", "id": 2, "method": "ping"},
            {"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "izumi_repos", "arguments": {}}},
            {"jsonrpc": "2.0", "id": 4, "method": "khong/co"},
        ]
        stdin = io.BytesIO(("\n".join(json.dumps(m) for m in msgs) + "\nnot json\n").encode())
        stdout = io.BytesIO()
        serve_stdio(self.reg, stdin, stdout)
        replies = {r.get("id"): r for r in map(json.loads, stdout.getvalue().decode().splitlines())}
        self.assertEqual(replies[1]["result"]["protocolVersion"], "2024-11-05")
        self.assertEqual(replies[2]["result"], {})
        self.assertFalse(replies[3]["result"]["isError"])
        self.assertEqual(replies[4]["error"]["code"], -32601)
        self.assertEqual(replies[None]["error"]["code"], -32700)


if __name__ == "__main__":
    unittest.main()
