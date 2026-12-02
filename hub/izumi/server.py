"""`izumi serve`: dashboard tổng + API điều khiển + reverse proxy tới các dịch vụ (cổng mặc định 8700).

Endpoints (JSON):
  GET  /                              dashboard (izumi/dashboard.html)
  GET  /api/health                    {"ok": true, "version"}
  GET  /api/registry                  sổ đăng ký: repo, dịch vụ, cổng, phụ thuộc
  GET  /api/status                    trạng thái từng dịch vụ (up/down/starting/tool)
  GET  /api/overview[?fresh=1]        dây chuyền: job video, việc chờ người, quota YouTube, ngân sách ảnh.
                                      Dùng chung cho mọi tab (SharedCache), kèm `_cache` {age_s, ttl_s, took_ms}
  GET  /api/capacity[?fresh=1]        sức chứa: dung lượng dữ liệu, ổ đĩa, số job... so với ngưỡng (quét đĩa giữ 10 phút)
  GET  /api/repos[?fetch=1]           git status các repo
  GET  /api/doctor[?modules=1]        kiểm tra môi trường
  GET  /api/logs/<tên>[?lines=200]    log dịch vụ do izumi bật
  GET  /api/mcp-config                đoạn JSON để khai báo MCP gateway cho Claude Desktop / Claude Code
  POST /api/services/<tên>/start|stop|restart
  POST /api/up      body {"services": [...]} (rỗng = tất cả)
  POST /api/down    body {"services": [...]} (rỗng = tất cả do izumi bật)
  ANY  /svc/<tên>/<đường dẫn>         chuyển tiếp tới dịch vụ (cùng origin, khỏi lo CORS)

An toàn (giống cách Jupyter tự bảo vệ):
  - Mặc định chỉ nghe 127.0.0.1. Nghe ngoài loopback bắt buộc đặt IZUMI_TOKEN, nếu không sẽ từ chối chạy;
    khi có token, mọi /api và /svc cần `Authorization: Bearer <token>`.
  - Kiểm tra Host (chặn DNS rebinding) và mọi yêu cầu khác GET phải có header `X-Izumi: 1`
    (trang web lạ không gửi được header này mà không qua preflight CORS, nên không giả lệnh được).
  - Hub không tự thêm token của lesson_jobs: nút đăng video vẫn nằm ở dashboard OpenCut, do người bấm.
"""
from __future__ import annotations

import hmac
import ipaddress
import json
import logging
import mimetypes
import os
import sys
import threading
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import asdict
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from . import __version__, capacity, contracts, doctor, lessons, machine, pipeline, gpu, qwen, repos
from .registry import Registry, RegistryError
from .supervisor import Supervisor, SupervisorError

DASHBOARD = Path(__file__).with_name("dashboard.html")
HOP_HEADERS = {"connection", "keep-alive", "proxy-authenticate", "proxy-authorization", "te", "trailers",
               "transfer-encoding", "upgrade", "host", "content-length", "x-izumi", "authorization"}
_OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))


_ASSET_EXTS = {".png", ".jpg", ".jpeg", ".webp", ".gif", ".svg"}


def _assets_root(reg: Registry) -> Path | None:
    r = reg.repos.get("imeji")
    if not r or not r.path:
        return None
    p = r.path / "assets"
    return p if p.is_dir() else None


def _safe_asset_path(root: Path, rel: str) -> Path:
    if not rel:
        raise ValueError("thiếu tham số path")
    target = (root / rel).resolve()
    base = root.resolve()
    if target == base or not target.is_relative_to(base):
        raise ValueError("đường dẫn ngoài thư mục assets")
    if target.suffix.lower() not in _ASSET_EXTS:
        raise ValueError("chỉ hỗ trợ file ảnh")
    return target


def is_loopback(host: str) -> bool:
    if host in ("localhost", ""):
        return True
    try:
        return ipaddress.ip_address(host).is_loopback
    except ValueError:
        return False


def mcp_config(reg: Registry) -> dict:
    """Cách khai báo MCP gateway: lệnh cho Claude Code và khối JSON cho Claude Desktop, theo từng hồ sơ."""
    env = {"PYTHONPATH": str(reg.hub_root)}
    cfg = os.environ.get("IZUMI_CONFIG")
    if cfg:
        env["IZUMI_CONFIG"] = cfg
    flags = " ".join(f'-e {k}="{v}"' for k, v in env.items())
    profiles = {}
    for name in reg.mcp_profiles:
        prof = reg.mcp_profile(name)
        suffix = "" if name == "full" else f" --profile {name}"
        server = "izumi" if name == "full" else f"izumi-{name}"
        profiles[name] = {"description": prof["description"], "services": prof["services"],
                          "claude_code": f'claude mcp add {server} {flags} -- "{reg.python}" -m izumi mcp{suffix}'}
    return {
        "claude_code": profiles["full"]["claude_code"],
        "claude_desktop": {"mcpServers": {"izumi": {"command": reg.python, "args": ["-m", "izumi", "mcp"], "env": env}}},
        "profiles": profiles,
    }


def make_handler(reg: Registry, sup: Supervisor, token: str | None, allowed_hosts: set[str]):
    lock = threading.Lock()  # bật/tắt dịch vụ lần lượt, tránh hai nút bấm cùng lúc bật trùng tiến trình
    overview_cache = pipeline.SharedCache(lambda: pipeline.overview(reg))
    cat_holder: list = []

    def catalog():
        from .commands import Catalog

        if not cat_holder:
            cat_holder.append(Catalog(reg).ensure())
        return cat_holder[0]

    class Handler(BaseHTTPRequestHandler):
        server_version = f"izumi/{__version__}"

        def log_message(self, fmt, *args):  # yên lặng, trừ lỗi
            if args and str(args[1] if len(args) > 1 else "").startswith(("4", "5")):
                sys.stderr.write("%s - %s\n" % (self.address_string(), fmt % args))

        # ---- helpers ----
        def _send(self, code: int, body, ctype: str = "application/json; charset=utf-8") -> None:
            data = body if isinstance(body, bytes) else (
                body.encode("utf-8") if isinstance(body, str) else
                json.dumps(body, ensure_ascii=False, default=str).encode("utf-8"))
            self.send_response(code)
            self.send_header("Content-Type", ctype)
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Cache-Control", "no-store")
            self.send_header("X-Content-Type-Options", "nosniff")
            self.end_headers()
            self.wfile.write(data)

        def _body(self) -> dict:
            n = int(self.headers.get("Content-Length") or 0)
            if not n:
                return {}
            try:
                data = json.loads(self.rfile.read(n).decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError):
                raise ValueError("body phải là JSON")
            if not isinstance(data, dict):
                raise ValueError("body phải là object JSON")
            return data

        def _query(self) -> dict[str, str]:
            qs = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
            return {k: v[0] for k, v in qs.items()}

        def _guard(self, protected: bool) -> bool:
            host = (self.headers.get("Host") or "").lower()
            if host not in allowed_hosts:
                self._send(403, {"error": f"Host không hợp lệ: {host}"})
                return False
            if self.command not in ("GET", "HEAD") and self.headers.get("X-Izumi") != "1":
                self._send(403, {"error": "thiếu header X-Izumi: 1"})
                return False
            if protected and token:
                got = (self.headers.get("Authorization") or "").removeprefix("Bearer ").strip()
                if not hmac.compare_digest(got, token):
                    self._send(401, {"error": "cần Authorization: Bearer <IZUMI_TOKEN>"})
                    return False
            return True

        def _parts(self) -> list[str]:
            return [urllib.parse.unquote(p) for p in urllib.parse.urlsplit(self.path).path.split("/") if p]

        # ---- routing ----
        def do_GET(self):
            self._route("GET")

        def do_POST(self):
            self._route("POST")

        def do_PUT(self):
            self._route("PUT")

        def do_PATCH(self):
            self._route("PATCH")

        def do_DELETE(self):
            self._route("DELETE")

        def _route(self, method: str) -> None:
            parts = self._parts()
            if method == "GET" and parts in ([], ["index.html"]):
                if not self._guard(False):
                    return
                return self._send(200, DASHBOARD.read_bytes(), "text/html; charset=utf-8")
            if not self._guard(True):
                return
            try:
                if parts[:1] == ["svc"] and len(parts) >= 2:
                    return self._proxy(parts[1], "/".join(parts[2:]))
                if parts[:1] == ["api"]:
                    return self._api(method, parts[1:])
                return self._send(404, {"error": "không có đường dẫn này"})
            except (RegistryError, SupervisorError, ValueError) as e:
                return self._send(400, {"error": str(e)})
            except Exception as e:  # noqa: BLE001 - trả lỗi cho dashboard thay vì đứt kết nối
                return self._send(500, {"error": f"{type(e).__name__}: {e}"})

        def _api(self, method: str, p: list[str]) -> None:
            q = self._query()
            if method == "GET":
                if p == ["health"]:
                    return self._send(200, {"ok": True, "version": __version__})
                if p == ["registry"]:
                    return self._send(200, reg.to_dict())
                if p == ["status"]:
                    return self._send(200, sup.status())
                if p == ["overview"]:
                    data, meta = overview_cache.get(force=q.get("fresh") == "1")
                    return self._send(200, {**data, "_cache": meta})
                if p == ["capacity"]:
                    data, meta = overview_cache.get()
                    return self._send(200, capacity.report(reg, data, meta["took_ms"], fresh=q.get("fresh") == "1"))
                if p == ["repos"]:
                    return self._send(200, repos.status_all(reg, fetch=q.get("fetch") == "1"))
                if p == ["doctor"]:
                    checks = doctor.run(reg, check_modules=q.get("modules") == "1", check_capacity=False)
                    return self._send(200, {"summary": doctor.summary(checks),
                                            "checks": [c.to_dict() for c in checks]})
                if len(p) == 2 and p[0] == "logs":
                    reg.get(p[1])
                    lines = max(1, min(5000, int(q.get("lines", "200"))))
                    return self._send(200, {"name": p[1], "lines": sup.tail(p[1], lines)})
                if p == ["mcp-config"]:
                    return self._send(200, mcp_config(reg))
                if p == ["contracts"]:
                    findings = contracts.check(reg, scan_code=q.get("scan", "1") != "0")
                    return self._send(200, {"summary": contracts.summary(findings),
                                            "findings": [asdict(f) for f in findings]})
                if p == ["machine"]:
                    return self._send(200, {
                        "links": machine.link_status(reg),
                        "secrets": machine.secret_status(reg),
                        "data": machine.data_report(reg, sizes=False),
                    })
                if p == ["lessons"]:
                    root = lessons.lessons_dir(reg)
                    dest = (reg.config.get("lessons") or {}).get("archive")
                    days = float(q.get("days", "14"))
                    if root is None or not root.is_dir():
                        return self._send(200, {"root": str(root) if root else None, "archive": dest, "rows": []})
                    return self._send(200, {"root": str(root), "archive": dest,
                                            "rows": lessons.plan(root, days=days)})
                if p == ["assets"]:
                    root = _assets_root(reg)
                    if root is None:
                        return self._send(200, {"root": None, "categories": [], "total": 0, "items": []})
                    cat_filter = q.get("cat", "").strip()
                    kw = q.get("q", "").strip().lower()
                    limit = max(1, min(500, int(q.get("limit", "120"))))
                    offset = max(0, int(q.get("offset", "0")))
                    skip_cats = {"cache", "thumbnails", "metadata", "audio"}
                    items: list[dict] = []
                    cat_counts: dict[str, int] = {}
                    for dirpath, _dirs, filenames in os.walk(root):
                        dp = Path(dirpath)
                        rel_dir = dp.relative_to(root)
                        top_cat = rel_dir.parts[0] if rel_dir.parts else "(root)"
                        if not cat_filter and top_cat in skip_cats:
                            continue
                        if cat_filter and top_cat != cat_filter:
                            continue
                        for fn in filenames:
                            if Path(fn).suffix.lower() not in _ASSET_EXTS:
                                continue
                            cat_counts[top_cat] = cat_counts.get(top_cat, 0) + 1
                            fp = dp / fn
                            rel = fp.relative_to(root).as_posix()
                            if kw and kw not in rel.lower():
                                continue
                            try:
                                st = fp.stat()
                                items.append({"path": rel, "name": fn, "category": top_cat,
                                              "size": st.st_size, "mtime": st.st_mtime})
                            except OSError:
                                pass
                    items.sort(key=lambda x: x["mtime"], reverse=True)
                    cats = [{"name": k, "count": v} for k, v in sorted(cat_counts.items())]
                    return self._send(200, {"root": str(root), "categories": cats,
                                            "total": len(items), "items": items[offset:offset + limit]})
                if p == ["assets", "file"]:
                    root = _assets_root(reg)
                    if root is None:
                        return self._send(404, {"error": "không thấy thư mục assets của imeji"})
                    fp = _safe_asset_path(root, q.get("path", ""))
                    if not fp.is_file():
                        return self._send(404, {"error": "không thấy file ảnh"})
                    ctype = mimetypes.guess_type(fp.name)[0] or "application/octet-stream"
                    return self._send(200, fp.read_bytes(), ctype)
                if p[:1] == ["commands"]:
                    cat = catalog()
                    if q.get("refresh") == "1":
                        cat.load(refresh=True)
                    if len(p) == 2:
                        return self._send(200, cat.get(p[1]).to_dict())
                    return self._send(200, {"services": cat.status, "commands": [
                        c.to_dict() for c in cat.list(q.get("service"), q.get("q"))]})
                if p == ["qwen", "status"]:
                    return self._send(200, qwen.status())
                if p == ["gpu", "status"]:
                    return self._send(200, gpu.status(reg))
            if method == "POST":
                body = self._body()
                logs: list[str] = []
                if p == ["qwen", "unload"]:
                    return self._send(200, qwen.unload(model=body.get("model") or None))
                if p == ["gpu", "acquire"]:
                    res = gpu.acquire(
                        reg,
                        str(body.get("owner") or ""),
                        pid=body.get("pid"),
                        ttl_s=float(body.get("ttl_s", gpu.DEFAULT_TTL_S)),
                        wait_s=float(body.get("wait_s", gpu.DEFAULT_WAIT_S)),
                        force=bool(body.get("force", False)),
                        unload_others=bool(body.get("unload_others", True)),
                        min_free_gb=float(body.get("min_free_gb", 0.0)),
                    )
                    return self._send(200 if res.get("ok") else 409, res)
                if p == ["gpu", "release"]:
                    res = gpu.release(
                        reg,
                        owner=body.get("owner") or None,
                        force=bool(body.get("force", False)),
                    )
                    return self._send(200 if res.get("ok") else 409, res)
                if p == ["qwen", "chat"]:
                    msgs = body.get("messages")
                    if not isinstance(msgs, list) or not msgs:
                        raise ValueError("cần danh sách messages")
                    lease_res = gpu.acquire(
                        reg,
                        "qwen",
                        pid=os.getpid(),
                        ttl_s=300.0,
                        wait_s=float(body.get("wait_s", 30.0)),
                    )
                    if not lease_res.get("ok"):
                        return self._send(409, {"ok": False, "error": "gpu_busy", "gpu": lease_res})
                    try:
                        chat_res = qwen.chat(
                            msgs,
                            reg=reg,
                            sup=sup,
                            cat=catalog(),
                            model=body.get("model"),
                            num_ctx=int(body.get("num_ctx") or 4096),
                            allow_tools=bool(body.get("allow_tools", True)),
                            service_scope=(body.get("service_scope") or None),
                        )
                    finally:
                        gpu.release(reg, owner="qwen")
                    return self._send(200, chat_res)
                if len(p) == 2 and p[0] == "call":
                    from .commands import CommandError

                    try:
                        return self._send(200, {"ok": True, "result": catalog().call(p[1], body)})
                    except CommandError as e:
                        return self._send(422, {"ok": False, "error": str(e)})
                if len(p) == 3 and p[0] == "services" and p[2] in ("start", "stop", "restart"):
                    reg.get(p[1])
                    with lock:
                        if p[2] == "start":
                            res = sup.start([p[1]], log=logs.append)
                        elif p[2] == "stop":
                            res = sup.stop([p[1]], with_dependents=bool(body.get("with_dependents", False)))
                        else:
                            res = sup.restart([p[1]], log=logs.append)
                    return self._send(200, {"results": [r.to_dict() for r in res], "log": logs})
                if p in (["up"], ["down"]):
                    names = body.get("services") or None
                    if names is not None and not (isinstance(names, list) and all(isinstance(n, str) for n in names)):
                        raise ValueError("services phải là danh sách tên")
                    with lock:
                        res = sup.start(names, log=logs.append) if p == ["up"] else sup.stop(names)
                    return self._send(200, {"results": [r.to_dict() for r in res], "log": logs})
                if p == ["links", "fix"]:
                    res = machine.make_links(reg, include_optional=bool(body.get("include_optional", False)),
                                             dry_run=bool(body.get("dry_run", False)))
                    return self._send(200, {"results": res})
                if p == ["lessons", "archive"]:
                    root = lessons.lessons_dir(reg)
                    dest = body.get("to") or (reg.config.get("lessons") or {}).get("archive")
                    if root is None or not root.is_dir():
                        raise ValueError("không thấy thư mục lessons")
                    if not dest:
                        raise ValueError("chưa cấu hình lessons.archive trong izumi.json")
                    only = body.get("only") or None
                    days = float(body.get("days", 14.0))
                    apply = bool(body.get("apply", False))
                    return self._send(200, {"results": lessons.archive(root, Path(dest), days=days, only=only, apply=apply)})
                if p == ["lessons", "restore"]:
                    dest = body.get("to") or (reg.config.get("lessons") or {}).get("archive")
                    lesson = body.get("lesson")
                    if not dest or not lesson:
                        raise ValueError("cần lesson và lessons.archive")
                    return self._send(200, {"result": lessons.restore(Path(dest), str(lesson), apply=bool(body.get("apply", False)))})
                if p == ["assets", "delete"]:
                    root = _assets_root(reg)
                    if root is None:
                        raise ValueError("không thấy thư mục assets của imeji")
                    fp = _safe_asset_path(root, str(body.get("path") or ""))
                    if not fp.is_file():
                        return self._send(404, {"error": "không thấy file ảnh"})
                    fp.unlink()
                    return self._send(200, {"ok": True, "deleted": body.get("path")})
            return self._send(404, {"error": "không có API này"})

        def _proxy(self, name: str, rest: str) -> None:
            svc = reg.get(name)
            if not svc.url:
                return self._send(400, {"error": f"{name} không có cổng HTTP"})
            query = urllib.parse.urlsplit(self.path).query
            url = f"{svc.url}/{rest}" + (f"?{query}" if query else "")
            n = int(self.headers.get("Content-Length") or 0)
            data = self.rfile.read(n) if n else None
            headers = {k: v for k, v in self.headers.items() if k.lower() not in HOP_HEADERS}
            # Authorization của dịch vụ đích (ví dụ token lesson_jobs) đi riêng qua X-Service-Authorization.
            svc_auth = self.headers.get("X-Service-Authorization")
            if svc_auth:
                headers.pop("X-Service-Authorization", None)
                headers["Authorization"] = svc_auth
            req = urllib.request.Request(url, data=data, method=self.command, headers=headers)
            try:
                resp = _OPENER.open(req, timeout=120)
            except urllib.error.HTTPError as e:
                resp = e
            except (urllib.error.URLError, OSError) as e:
                return self._send(502, {"error": f"{name} không trả lời: {getattr(e, 'reason', e)}"})
            with resp:
                payload = resp.read()
                self.send_response(resp.status if hasattr(resp, "status") else resp.code)
                for k, v in resp.headers.items():
                    if k.lower() not in HOP_HEADERS:
                        self.send_header(k, v)
                self.send_header("Content-Length", str(len(payload)))
                self.end_headers()
                self.wfile.write(payload)

    return Handler


def serve(reg: Registry, host: str | None = None, port: int | None = None, *, open_browser: bool = False) -> int:
    host = host or reg.hub_host
    port = port or reg.hub_port
    token = os.environ.get("IZUMI_TOKEN") or None
    if not is_loopback(host) and not token:
        print(f"Từ chối nghe {host}: ngoài 127.0.0.1 phải đặt IZUMI_TOKEN.", file=sys.stderr)
        return 2
    allowed = {f"127.0.0.1:{port}", f"localhost:{port}", f"[::1]:{port}"}
    if not is_loopback(host):
        allowed.add(f"{host}:{port}")
        allowed.update(h.strip().lower() for h in os.environ.get("IZUMI_ALLOWED_HOSTS", "").split(",") if h.strip())
    sup = Supervisor(reg)
    httpd = ThreadingHTTPServer((host, port), make_handler(reg, sup, token, allowed))
    url = f"http://{'127.0.0.1' if host in ('0.0.0.0', '::') else host}:{port}/"
    print(f"Izumi hub: {url}  (Ctrl+C để dừng; dịch vụ đã bật vẫn chạy, tắt bằng `izumi down`)")
    if open_browser:
        import webbrowser
        threading.Timer(0.8, lambda: webbrowser.open(url)).start()
    wd_stop = threading.Event()

    def _watchdog_loop() -> None:
        wd_log = logging.getLogger("izumi.server")
        while not wd_stop.wait(10.0):
            try:
                sup.watchdog_tick()
            except Exception as exc:
                wd_log.warning("Watchdog tick lỗi: %s", exc)

    threading.Thread(target=_watchdog_loop, name="izumi-watchdog", daemon=True).start()
    try:
        httpd.serve_forever()
    except KeyboardInterrupt:
        pass
    finally:
        wd_stop.set()
        httpd.server_close()
    return 0
