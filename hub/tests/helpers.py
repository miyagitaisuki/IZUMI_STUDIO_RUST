"""Dịch vụ giả để test: một HTTP server nhỏ và một MCP server nhỏ, đều chỉ dùng thư viện chuẩn."""
from __future__ import annotations

import socket
import sys
import tempfile
import textwrap
from pathlib import Path

FAKE_HTTP = textwrap.dedent('''
    import json, os, sys
    from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
    if os.environ.get("FAKE_CRASH"):
        print("boom: cấu hình hỏng", flush=True)
        sys.exit(3)
    port = int(sys.argv[1])
    CALLS = {}
    SUMMARY = bool(os.environ.get("FAKE_SUMMARY"))
    class H(BaseHTTPRequestHandler):
        def log_message(self, *a): pass
        def _send(self, code, body):
            data = json.dumps(body).encode()
            self.send_response(code); self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data))); self.end_headers(); self.wfile.write(data)
        def do_GET(self):
            CALLS[self.path] = CALLS.get(self.path, 0) + 1
            if self.path == "/calls":
                return self._send(200, CALLS)
            if self.path == "/jobs/summary":
                if not SUMMARY:
                    return self._send(404, {"error": "no such job"})
                return self._send(200, {"total": 20000, "counts": {"done": 19990, "quarantine": 10},
                                        "attention": [{"id": "q1", "status": "quarantine", "name": "bai9"}],
                                        "recent": [{"id": "q1", "status": "quarantine", "name": "bai9"}]})
            if self.path == "/jobs" and SUMMARY:
                return self._send(500, {"error": "không được tải cả danh sách khi có API tóm tắt"})
            if self.path == "/spam":
                for i in range(int(os.environ.get("FAKE_SPAM", "0"))):
                    print(f"dong log {i:06d} " + "x" * 80, flush=True)
                return self._send(200, {"ok": True})
            if self.path == "/health":
                return self._send(200, {"ok": True, "dep": os.environ.get("DEP_URL", "")})
            if self.path == "/jobs":
                return self._send(200, [{"id": "j1", "status": "awaiting_approval", "spec": {"name": "bai1"}},
                                        {"id": "j2", "status": "running", "spec": {"name": "bai2"}}])
            if self.path == "/quota":
                return self._send(200, {"day": "2026-11-25", "used": 1600, "limit": 10000, "remaining": 8400})
            return self._send(404, {"error": "no"})
        def do_POST(self):
            n = int(self.headers.get("Content-Length") or 0)
            body = json.loads(self.rfile.read(n) or b"{}")
            self._send(200, {"echo": body, "auth": self.headers.get("Authorization")})
    print("listening", port, flush=True)
    ThreadingHTTPServer(("127.0.0.1", port), H).serve_forever()
''')

FAKE_MCP = textwrap.dedent('''
    import json, sys
    TOOLS = [
        {"name": "fake_hello", "description": "chào", "inputSchema": {"type": "object", "properties": {"who": {"type": "string"}}}},
        {"name": "publish_now", "description": "đăng", "inputSchema": {"type": "object", "properties": {}}},
    ]
    for line in sys.stdin:
        msg = json.loads(line)
        if "id" not in msg:
            continue
        m = msg["method"]
        if m == "initialize":
            res = {"protocolVersion": "2025-06-18", "capabilities": {"tools": {}}, "serverInfo": {"name": "fake"}}
        elif m == "tools/list":
            res = {"tools": TOOLS}
        elif m == "tools/call":
            p = msg["params"]
            res = {"content": [{"type": "text", "text": f"hello {p['arguments'].get('who', '?')} via {p['name']}"}]}
        else:
            print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "error": {"code": -32601, "message": "no"}}), flush=True)
            continue
        print(json.dumps({"jsonrpc": "2.0", "id": msg["id"], "result": res}), flush=True)
''')


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def make_workspace() -> tuple[tempfile.TemporaryDirectory, Path]:
    tmp = tempfile.TemporaryDirectory(prefix="izumi-test-")
    root = Path(tmp.name)
    repo = root / "FakeRepo"
    repo.mkdir()
    (repo / "server.py").write_text(FAKE_HTTP, encoding="utf-8")
    (repo / "mcp.py").write_text(FAKE_MCP, encoding="utf-8")
    return tmp, root


def config(root: Path, **services) -> dict:
    """Cấu hình chỉ có dịch vụ giả: tắt mọi dịch vụ mặc định của hệ sinh thái."""
    from izumi.registry import DEFAULT_SERVICES

    svc_cfg = {name: {"enabled": False} for name in DEFAULT_SERVICES}
    svc_cfg.update(services)
    return {
        "workspace": str(root),
        "state_dir": str(root / ".state"),
        "python": sys.executable,
        "repos": {"fake": {"path": str(root / "FakeRepo"), "title": "Fake"}},
        "services": svc_cfg,
    }


def http_service(port: int, **extra) -> dict:
    spec = {"title": "Fake", "kind": "daemon", "repo": "fake", "command": ["{python}", "server.py", "{port}"],
            "port": port, "health": "/health", "start_timeout": 10}
    spec.update(extra)
    return spec
