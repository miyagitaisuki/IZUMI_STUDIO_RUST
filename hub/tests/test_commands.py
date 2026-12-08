"""Danh mục lệnh (P4): gom từ OpenAPI và MCP, gọi lệnh, bản nhớ, chặn đăng, gateway, kiểm hợp đồng."""
import json
import textwrap
import unittest
from pathlib import Path

from izumi import contracts
from izumi.commands import Catalog, CommandError, from_openapi
from izumi.mcp_gateway import Gateway
from izumi.registry import Registry, Service
from izumi.supervisor import Supervisor
from tests.helpers import config, free_port, http_service, make_workspace

OPENAPI = {
    "openapi": "3.1.0",
    "paths": {
        "/health": {"get": {"operationId": "health_health_get", "summary": "Health"}},
        "/items/{item_id}": {
            "get": {"operationId": "api_get_item_items__item_id__get", "summary": "Xem một mục",
                    "parameters": [{"name": "item_id", "in": "path", "required": True, "schema": {"type": "string"}},
                                   {"name": "full", "in": "query", "schema": {"type": "boolean"}}]},
            "delete": {"operationId": "api_delete_item_items__item_id__delete", "summary": "Api Delete Item",
                       "parameters": [{"name": "item_id", "in": "path", "required": True,
                                       "schema": {"type": "string"}}]},
        },
        "/audio/sfx": {"post": {
            "operationId": "generate_sfx_audio_sfx_post", "summary": "Sinh SFX",
            "requestBody": {"required": True, "content": {"application/json": {
                "schema": {"$ref": "#/components/schemas/SFX"}}}}}},
        "/file": {"get": {"operationId": "get_file_file_get", "summary": "Tải file"}},
        "/publish": {"post": {"operationId": "publish_now_publish_post", "summary": "Đăng"}},
        "/upload": {"post": {"operationId": "upload_upload_post", "summary": "Tải lên",
                             "requestBody": {"content": {"multipart/form-data": {"schema": {}}}}}},
    },
    "components": {"schemas": {"SFX": {"type": "object", "required": ["prompt"], "properties": {
        "prompt": {"type": "string"}, "opts": {"$ref": "#/components/schemas/Opts"}}},
        "Opts": {"type": "object", "properties": {"seed": {"type": "integer"}}}}},
}

FAKE_API = textwrap.dedent('''
    import json, sys
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    port = int(sys.argv[1])
    DOC = json.loads(open("openapi.json", encoding="utf-8").read())
    class H(BaseHTTPRequestHandler):
        def log_message(self, *a): pass
        def _send(self, code, body, ctype="application/json"):
            data = body if isinstance(body, bytes) else json.dumps(body).encode()
            self.send_response(code); self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)
        def do_GET(self):
            if self.path == "/health":
                return self._send(200, {"ok": True})
            if self.path == "/openapi.json":
                return self._send(200, DOC)
            if self.path.startswith("/items/"):
                return self._send(200, {"path": self.path})
            if self.path == "/file":
                return self._send(200, b"\\x89PNG fake", "image/png")
            return self._send(404, {"detail": "không có"})
        def do_POST(self):
            n = int(self.headers.get("Content-Length") or 0)
            body = json.loads(self.rfile.read(n) or b"{}")
            if self.path == "/audio/sfx" and not body.get("prompt"):
                return self._send(422, {"detail": "prompt rỗng"})
            self._send(200, {"echo": body})
        def do_DELETE(self):
            self._send(200, {"deleted": self.path})
    ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()
''')


class FromOpenapi(unittest.TestCase):
    def test_names_params_body(self):
        svc = Service(name="api", title="API", commands={"openapi": "/openapi.json"})
        cmds = {c.name: c for c in from_openapi(svc, OPENAPI, {"strip": ["api_"], "exclude": ["health"]})}
        self.assertNotIn("api.health", cmds)  # loại theo mẫu
        self.assertNotIn("api.upload", cmds)  # multipart chưa gọi được
        self.assertIn("api.get_item", cmds)  # bỏ tiền tố api_ và phần đường dẫn FastAPI thêm vào
        get = cmds["api.get_item"]
        self.assertEqual(get.target["path_params"], ["item_id"])
        self.assertEqual(get.target["query_params"], ["full"])
        self.assertEqual(get.input_schema["required"], ["item_id"])
        self.assertTrue(get.readonly and get.documented)
        self.assertFalse(cmds["api.delete_item"].documented)  # mô tả tự sinh từ tên hàm
        self.assertTrue(cmds["api.delete_item"].destructive)
        sfx = cmds["api.generate_sfx"]
        self.assertEqual(sfx.target["body"], "flatten")
        self.assertEqual(sfx.input_schema["required"], ["prompt"])
        self.assertEqual(sfx.input_schema["properties"]["opts"]["properties"]["seed"]["type"], "integer")  # $ref đã giải


class CatalogLive(unittest.TestCase):
    def setUp(self):
        self.tmp, root = make_workspace()
        (root / "FakeRepo" / "api.py").write_text(FAKE_API, encoding="utf-8")
        (root / "FakeRepo" / "openapi.json").write_text(json.dumps(OPENAPI), encoding="utf-8")
        self.root = root
        self.port = free_port()
        self.reg = Registry(config(
            root,
            api=http_service(self.port, command=["{python}", "api.py", "{port}"],
                             commands={"openapi": "/openapi.json", "strip": ["api_"], "exclude": ["health"]}),
            tool={"title": "Tool", "kind": "tool", "repo": "fake", "mcp": {"command": ["{python}", "mcp.py"]},
                  "commands": {"mcp": True}},
        ))

    def tearDown(self):
        Supervisor(self.reg).stop()
        self.tmp.cleanup()

    def test_call_autostarts_and_maps_arguments(self):
        cat = Catalog(self.reg).load(refresh=True, start=True)
        self.assertEqual(cat.status["api"]["state"], "live")
        self.assertNotIn("api.publish_now", cat.commands)  # mẫu chặn *publish*
        with self.assertRaises(CommandError) as e:
            cat.get("api.publish_now")
        self.assertIn("bị chặn", str(e.exception))
        self.assertEqual(cat.call("api.get_item", {"item_id": "a b", "full": True}), {"path": "/items/a%20b?full=true"})
        self.assertEqual(cat.call("api.generate_sfx", {"prompt": "mưa", "opts": {"seed": 1}}),
                         {"echo": {"prompt": "mưa", "opts": {"seed": 1}}})
        saved = cat.call("api.get_file", {})
        self.assertTrue(saved["file"].endswith(".png"))
        with self.assertRaises(CommandError):
            cat.call("api.generate_sfx", {})  # thiếu tham số bắt buộc
        with self.assertRaises(CommandError):
            cat.call("api.generate_sfx", {"prompt": "x", "khong_co": 1})  # tham số lạ
        with self.assertRaises(CommandError) as e:
            cat.call("api.generate_sfx", {"prompt": ""})
        self.assertIn("422", str(e.exception))

    def test_cache_when_service_is_off(self):
        Catalog(self.reg).load(refresh=True, start=True)
        Supervisor(self.reg).stop()
        cat = Catalog(self.reg).load(refresh=True)
        self.assertEqual(cat.status["api"]["state"], "cached")
        self.assertIn("api.get_item", cat.commands)
        self.assertEqual(cat.call("api.get_item", {"item_id": "x"}), {"path": "/items/x"})  # gọi thì tự bật lại

    def test_mcp_source(self):
        cat = Catalog(self.reg).load(refresh=True, only=["tool"])
        self.assertEqual([c.name for c in cat.list("tool")], ["tool.fake_hello"])
        self.assertEqual(cat.call("tool.fake_hello", {"who": "Izumi"}), "hello Izumi via fake_hello")

    def test_gateway_exposes_catalog(self):
        Catalog(self.reg).load(refresh=True, start=True)
        gw = Gateway(self.reg)
        try:
            names = {t["name"] for t in gw.list_tools()}
            self.assertIn("api__get_item", names)
            self.assertIn("tool__fake_hello", names)
            self.assertIn("izumi_commands", names)
            self.assertNotIn("api__publish_now", names)
            res = gw.call_tool("api__get_item", {"item_id": "z"})
            self.assertEqual(json.loads(res["content"][0]["text"]), {"path": "/items/z"})
            self.assertTrue(gw.call_tool("api__generate_sfx", {})["isError"])
        finally:
            gw.close()

    def test_contracts_flags_unknown_command(self):
        Catalog(self.reg).load(refresh=True, start=True)
        (self.root / "FakeRepo" / "client.py").write_text(
            'x = izumi_client.call("api.get_item", {})\ny = izumi_client.call("api.khong_co", {})\n', encoding="utf-8")
        found = [f for f in contracts.check(self.reg, scan_code=False) if f.kind == "call"]
        levels = {f.detail.split()[1]: f.level for f in found}
        self.assertEqual(levels, {"api.get_item": "ok", "api.khong_co": "fail"})


CLI_SCRIPT = textwrap.dedent('''
    import argparse, json, sys
    p = argparse.ArgumentParser()
    sub = p.add_subparsers(dest="cmd")
    r = sub.add_parser("report")
    r.add_argument("target")
    r.add_argument("--level")
    r.add_argument("--tag", action="append")
    r.add_argument("--loud", action="store_true")
    a = p.parse_args()
    if a.target.endswith("hong"):
        print("hỏng rồi", file=sys.stderr)
        sys.exit(3)
    print("đang kiểm...")
    print(json.dumps({"target": a.target, "level": a.level, "tag": a.tag, "loud": a.loud}, ensure_ascii=False))
''')

MANIFEST = {"commands": [{
    "name": "report", "description": "Báo cáo thử", "cwd": ".",
    "argv": ["{python}", "tool_cli.py", "report", {"pos": "target"}, {"opt": "--level", "param": "level"},
             {"repeat": "--tag", "param": "tags"}, {"flag": "--loud", "param": "loud"}],
    "params": {"target": {"type": "string", "format": "path"}, "level": {"type": "string"},
               "tags": {"type": "array", "items": {"type": "string"}}, "loud": {"type": "boolean"}},
    "required": ["target"]}]}


class CliSource(unittest.TestCase):
    def setUp(self):
        self.tmp, root = make_workspace()
        self.repo = root / "FakeRepo"
        (self.repo / "tool_cli.py").write_text(CLI_SCRIPT, encoding="utf-8")
        (self.repo / "izumi.commands.json").write_text(json.dumps(MANIFEST), encoding="utf-8")
        self.reg = Registry(config(root, tool={"title": "Tool", "kind": "tool", "repo": "fake",
                                               "commands": {"cli": "izumi.commands.json"}}))

    def tearDown(self):
        self.tmp.cleanup()

    def test_run_maps_arguments_and_paths(self):
        cat = Catalog(self.reg).load(refresh=True)
        self.assertEqual(cat.status["tool"]["source"], "cli")
        res = cat.call("tool.report", {"target": "lessons/a", "level": "N5", "tags": ["x", "y"], "loud": True})
        self.assertTrue(res["ok"])
        self.assertIn("đang kiểm", res["output"])
        self.assertEqual(res["result"]["target"], str((self.repo / "lessons/a").resolve()))  # tương đối repo -> tuyệt đối
        self.assertEqual((res["result"]["level"], res["result"]["tag"], res["result"]["loud"]), ("N5", ["x", "y"], True))
        with self.assertRaises(CommandError) as e:
            cat.call("tool.report", {"target": "hong"})
        self.assertIn("exit 3", str(e.exception))
        self.assertIn("hỏng rồi", str(e.exception))
        with self.assertRaises(CommandError):
            cat.call("tool.report", {"target": "a", "khong_co": 1})

    def test_contracts_checks_manifest_against_script(self):
        found = [f for f in contracts.check(self.reg, scan_code=False) if f.kind == "cli"]
        self.assertEqual([f.level for f in found], ["ok"])
        bad = json.loads(json.dumps(MANIFEST))
        bad["commands"][0]["argv"].append({"flag": "--khong-co", "param": "loud"})
        bad["commands"][0]["params"]["thua"] = {"type": "string"}
        (self.repo / "izumi.commands.json").write_text(json.dumps(bad), encoding="utf-8")
        found = [f for f in contracts.check(self.reg, scan_code=False) if f.kind == "cli"]
        self.assertEqual(found[0].level, "fail")
        self.assertIn("--khong-co", found[0].where)
        self.assertIn("thua", found[0].where)

    def test_izumi_bin_commands_are_checked_against_the_rust_cli(self):
        words = ["media", "qc-video", "--bgm-delay"]
        base = Path(__file__).resolve().parents[2] / "apps" / "opencut"
        self.assertEqual(contracts._missing_in_rust_cli(base, words), [])
        self.assertEqual(contracts._missing_in_rust_cli(base, ["khong-co", "--khong-co"]), ["khong-co", "--khong-co"])


if __name__ == "__main__":
    unittest.main()
