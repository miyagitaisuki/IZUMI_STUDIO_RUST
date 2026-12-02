"""`izumi mcp`: một MCP server (stdio) cho cả hệ sinh thái.

Từ P4, công cụ của dịch vụ lấy từ *danh mục lệnh* (`commands.py`): thêm endpoint ở textts/IMEJI hay công cụ ở
`opencut mcp` là công cụ tự hiện ở đây, tên `<dịch vụ>__<lệnh>`. Dịch vụ chưa có danh mục mà có MCP server riêng
thì vẫn được gộp như trước.

Học từ MetaMCP / Docker MCP Gateway / IBM ContextForge:
  - Gộp (aggregate): agent chỉ khai báo một server `izumi` thay vì 4–5 server riêng.
  - Đặt tiền tố (namespacing): công cụ con có tên `<dịch vụ>__<công cụ>` (ví dụ `qbank__list_questions`,
    `textts__create_audio`), không trùng tên giữa các server.
  - Lọc (filtering): công cụ khớp mẫu chặn (mặc định `*publish*`, `*upload*`) không bao giờ hiện ra hay
    gọi được. Đăng video luôn qua người duyệt.
  - Bật theo nhu cầu (như socket activation của systemd): gọi công cụ của dịch vụ đang tắt thì izumi bật
    dịch vụ đó (kèm phụ thuộc) rồi mới chuyển lời gọi.
  - Server con khởi động lười (lazy) ở lần `tools/list` đầu tiên; server nào lỗi thì bỏ qua, phần còn lại vẫn
    dùng được, lỗi xem bằng công cụ `izumi_status`.

Chỉ dùng thư viện chuẩn. Giao thức: JSON-RPC 2.0, mỗi thông điệp một dòng JSON (MCP stdio transport).
"""
from __future__ import annotations

import fnmatch
import json
import queue
import subprocess
import sys
import threading
import time
from typing import Any, Callable

from . import __version__, doctor, health, pipeline, repos
from .commands import Catalog, CommandError
from .registry import IS_WINDOWS, Registry, Service
from .supervisor import Supervisor

SUPPORTED_VERSIONS = ["2025-06-18", "2025-03-26", "2024-11-05"]
SEP = "__"


class ChildError(Exception):
    pass


class Child:
    """Một MCP server con chạy qua stdio."""

    def __init__(self, reg: Registry, svc: Service, timeout: float = 30.0):
        self.reg, self.svc, self.timeout = reg, svc, timeout
        self.proc: subprocess.Popen | None = None
        self.tools: list[dict] = []
        self.error: str | None = None
        self._next = 0
        self._pending: dict[int, queue.Queue] = {}
        self._lock = threading.Lock()
        self._wlock = threading.Lock()

    @property
    def alive(self) -> bool:
        return self.proc is not None and self.proc.poll() is None

    def start(self) -> None:
        mcp = self.svc.mcp or {}
        cmd = self.reg.expand(self.svc, list(mcp["command"]))
        cwd = self.reg.workdir(self.svc)
        if self.svc.repo and self.reg.repo_path(self.svc) is None:
            raise ChildError(f"không tìm thấy repo {self.svc.repo}")
        log_dir = self.reg.state_dir / "logs"
        log_dir.mkdir(parents=True, exist_ok=True)
        errf = open(log_dir / f"mcp-{self.svc.name}.log", "ab")
        kwargs: dict = {}
        if IS_WINDOWS:
            kwargs["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        try:
            self.proc = subprocess.Popen(cmd, cwd=str(cwd), env=self.reg.env_for(self.svc, mcp.get("env")),
                                         stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=errf, **kwargs)
        except OSError as e:
            raise ChildError(f"không chạy được {cmd[0]}: {e}") from e
        finally:
            errf.close()
        threading.Thread(target=self._reader, daemon=True, name=f"mcp-{self.svc.name}").start()
        init = self.request("initialize", {
            "protocolVersion": SUPPORTED_VERSIONS[0], "capabilities": {},
            "clientInfo": {"name": "izumi-gateway", "version": __version__},
        })
        if not isinstance(init, dict):
            raise ChildError("initialize trả về dữ liệu lạ")
        self.notify("notifications/initialized")
        tools: list[dict] = []
        cursor = None
        while True:
            res = self.request("tools/list", {"cursor": cursor} if cursor else {})
            tools += list((res or {}).get("tools") or [])
            cursor = (res or {}).get("nextCursor")
            if not cursor:
                break
        self.tools = tools
        self.error = None

    def _reader(self) -> None:
        assert self.proc and self.proc.stdout
        for raw in self.proc.stdout:
            try:
                msg = json.loads(raw.decode("utf-8"))
            except (UnicodeDecodeError, json.JSONDecodeError):
                continue
            if not isinstance(msg, dict):
                continue
            if "id" in msg and ("result" in msg or "error" in msg):
                q = self._pending.pop(msg["id"], None)
                if q:
                    q.put(msg)
            elif "id" in msg and "method" in msg:  # server hỏi ngược (sampling, roots...): không hỗ trợ
                self._write({"jsonrpc": "2.0", "id": msg["id"],
                             "error": {"code": -32601, "message": "gateway không hỗ trợ yêu cầu từ server"}})
        for q in list(self._pending.values()):  # tiến trình đã thoát: trả lỗi cho mọi lời gọi đang chờ
            q.put({"error": {"code": -32000, "message": f"MCP server {self.svc.name} đã thoát"}})
        self._pending.clear()

    def _write(self, msg: dict) -> None:
        if not self.alive:
            raise ChildError(f"MCP server {self.svc.name} không chạy")
        data = (json.dumps(msg, ensure_ascii=False) + "\n").encode("utf-8")
        with self._wlock:
            assert self.proc and self.proc.stdin
            self.proc.stdin.write(data)
            self.proc.stdin.flush()

    def notify(self, method: str, params: dict | None = None) -> None:
        msg: dict = {"jsonrpc": "2.0", "method": method}
        if params is not None:
            msg["params"] = params
        self._write(msg)

    def request(self, method: str, params: dict | None = None, timeout: float | None = None) -> Any:
        with self._lock:
            self._next += 1
            rid = self._next
        q: queue.Queue = queue.Queue()
        self._pending[rid] = q
        try:
            self._write({"jsonrpc": "2.0", "id": rid, "method": method, "params": params or {}})
        except (OSError, ChildError) as e:
            self._pending.pop(rid, None)
            raise ChildError(str(e)) from e
        try:
            msg = q.get(timeout=timeout or self.timeout)
        except queue.Empty:
            self._pending.pop(rid, None)
            raise ChildError(f"{self.svc.name}: {method} quá {timeout or self.timeout:.0f}s không trả lời") from None
        if "error" in msg:
            err = msg["error"] or {}
            raise ChildError(f"{self.svc.name}: {err.get('message', err)}")
        return msg.get("result")

    def close(self) -> None:
        if self.proc is None:
            return
        if self.alive:
            try:
                assert self.proc.stdin
                self.proc.stdin.close()
                self.proc.wait(timeout=3)
            except (OSError, subprocess.TimeoutExpired):
                self.proc.kill()
                self.proc.wait(timeout=3)
        for stream in (self.proc.stdin, self.proc.stdout):
            try:
                if stream:
                    stream.close()
            except OSError:
                pass


def public_name(svc: str, tool: str) -> str:
    """`textts` + `textts_create_audio` -> `textts__create_audio`; `qbank` + `list_tree` -> `qbank__list_tree`."""
    short = tool[len(svc) + 1:] if tool.startswith(svc + "_") and len(tool) > len(svc) + 1 else tool
    return f"{svc}{SEP}{short}"


def _text(data: Any, is_error: bool = False) -> dict:
    text = data if isinstance(data, str) else json.dumps(data, ensure_ascii=False, indent=2, default=str)
    return {"content": [{"type": "text", "text": text}], "isError": is_error}


class Gateway:
    def __init__(self, reg: Registry, *, child_factory: Callable[[Registry, Service], Child] = Child,
                 autostart: bool = True, profile: str | None = None):
        self.reg = reg
        self.profile = reg.mcp_profile(profile)
        self.sup = Supervisor(reg)
        self.child_factory = child_factory
        self.autostart = autostart
        self.children: dict[str, Child] = {}
        self.routes: dict[str, tuple[str, str]] = {}  # tên công khai -> (dịch vụ, tên gốc)
        self.hidden: dict[str, list[str]] = {}
        self._loaded = False
        self._load_lock = threading.Lock()
        self.overview_cache = pipeline.SharedCache(lambda: pipeline.overview(reg))
        self.catalog = Catalog(reg, child_factory=child_factory)
        self.cmd_routes: dict[str, str] = {}  # tên công cụ -> tên lệnh trong danh mục
        self.hub_tools = self._hub_tools()

    # ---- hub tools -----------------------------------------------------------------------------
    def _hub_tools(self) -> dict[str, dict]:
        names = [s.name for s in self.reg.enabled() if s.kind == "daemon"]
        svc_arg = {"type": "object", "properties": {"name": {"type": "string", "enum": names}}, "required": ["name"]}
        return {
            "izumi_status": {
                "description": "Trạng thái mọi dịch vụ của hệ sinh thái OpenCut IMEJI (đang chạy/tắt, cổng, phụ thuộc) "
                               "và các MCP server con (số công cụ, lỗi nếu có).",
                "inputSchema": {"type": "object", "properties": {}},
                "fn": lambda a: {"services": self.sup.status(), "mcp": self.mcp_state(),
                                 "profile": {k: self.profile[k] for k in ("name", "description", "services")},
                                 "tools_visible": len(self.list_tools())},
            },
            "izumi_capacity": {
                "description": "Sức chứa: dung lượng dữ liệu (lessons, assets, cache, .git), ổ đĩa còn trống, số job, "
                               "số công cụ MCP, so với ngưỡng nâng cấp. Mỗi chỉ số vượt ngưỡng kèm việc nên làm.",
                "inputSchema": {"type": "object", "properties": {}},
                "fn": lambda a: self._capacity(),
            },
            "izumi_overview": {
                "description": "Bức tranh dây chuyền video: số job đang chạy, việc chờ người (chờ duyệt đăng, cách ly QC, "
                               "lỗi), quota YouTube hôm nay, ngân sách sinh ảnh imeji. Chỉ đọc.",
                "inputSchema": {"type": "object", "properties": {}},
                "fn": lambda a: self.overview_cache.get()[0],
            },
            "izumi_start_service": {
                "description": "Bật một dịch vụ (kèm các dịch vụ nó phụ thuộc, theo đúng thứ tự) và chờ đến khi sẵn sàng.",
                "inputSchema": svc_arg,
                "fn": lambda a: [r.to_dict() for r in self.sup.start([a["name"]], log=lambda m: None)],
            },
            "izumi_stop_service": {
                "description": "Tắt một dịch vụ do izumi bật (chỉ dịch vụ đó, không tắt dịch vụ khác).",
                "inputSchema": svc_arg,
                "fn": lambda a: [r.to_dict() for r in self.sup.stop([a["name"]], with_dependents=False)],
            },
            "izumi_service_logs": {
                "description": "Các dòng log cuối của một dịch vụ do izumi bật (để chẩn đoán lỗi khởi động).",
                "inputSchema": {"type": "object", "properties": {
                    "name": {"type": "string", "enum": names},
                    "lines": {"type": "integer", "minimum": 1, "maximum": 1000, "default": 80}},
                    "required": ["name"]},
                "fn": lambda a: self.sup.tail(a["name"], int(a.get("lines") or 80)),
            },
            "izumi_doctor": {
                "description": "Kiểm tra môi trường: repo có đủ không, python/module, ffmpeg, node, binary opencut, "
                               "cổng bị chiếm, biến môi trường. Trả danh sách ok/warn/fail kèm gợi ý sửa.",
                "inputSchema": {"type": "object", "properties": {
                    "modules": {"type": "boolean", "description": "kiểm cả module Python (chậm hơn)", "default": False}}},
                "fn": lambda a: [c.to_dict() for c in doctor.run(self.reg, check_modules=bool(a.get("modules")))],
            },
            "izumi_commands": {
                "description": "Danh mục lệnh của cả hệ sinh thái (tìm theo từ khóa hoặc dịch vụ), kèm schema đầy đủ của "
                               "một lệnh. refresh=true đọc lại từ dịch vụ (start=true: bật dịch vụ đang tắt để đọc); "
                               "lệnh mới thêm sẽ thành công cụ ở lần kết nối MCP sau.",
                "inputSchema": {"type": "object", "properties": {
                    "query": {"type": "string", "description": "từ khóa trong tên hoặc mô tả"},
                    "service": {"type": "string"},
                    "name": {"type": "string", "description": "tên một lệnh để xem schema đầy đủ"},
                    "refresh": {"type": "boolean", "default": False},
                    "start": {"type": "boolean", "default": False}}},
                "fn": self._commands_tool,
            },
            "izumi_repos": {
                "description": "Trạng thái git các repo của hệ sinh thái: nhánh, file đang sửa, ahead/behind, commit cuối.",
                "inputSchema": {"type": "object", "properties": {}},
                "fn": lambda a: repos.status_all(self.reg),
            },
        }

    def _commands_tool(self, a: dict) -> Any:
        if a.get("refresh"):
            self.catalog.load(refresh=True, start=bool(a.get("start")))
            self._route_commands()
        if a.get("name"):
            return self.catalog.get(a["name"]).to_dict()
        return {"commands": [{"name": c.name, "tool": c.tool_name,
                              "description": c.description.splitlines()[0] if c.description else ""}
                             for c in self.catalog.list(a.get("service"), a.get("query"))],
                "services": self.catalog.status}

    def _capacity(self) -> dict:
        from . import capacity

        data, meta = self.overview_cache.get()
        return capacity.report(self.reg, data, meta["took_ms"], mcp_tools=len(self.list_tools()))

    def _profile_allows(self, svc: Service, tool: str) -> bool:
        patterns = self.profile["allow"].get(svc.name)
        if patterns is None:
            return True
        short = public_name(svc.name, tool).split(SEP, 1)[1]
        return any(fnmatch.fnmatch(tool, p) or fnmatch.fnmatch(short, p) for p in patterns)

    def mcp_state(self) -> dict:
        out = {}
        for svc in (self.reg.services[n] for n in self.profile["services"]):
            if svc.commands:
                st = self.catalog.status.get(svc.name) or {}
                out[svc.name] = {"loaded": st.get("state") in ("live", "cached"), "source": st.get("source"),
                                 "state": st.get("state", "chưa nạp"), "tools": st.get("count", 0),
                                 "hidden": self.hidden.get(svc.name, []), "error": st.get("error")}
                continue
            c = self.children.get(svc.name)
            out[svc.name] = {
                "loaded": bool(c and c.alive), "tools": len(c.tools) if c else 0,
                "hidden": self.hidden.get(svc.name, []), "error": c.error if c else "chưa khởi động",
            }
        return out

    # ---- children ------------------------------------------------------------------------------
    def _load(self) -> None:
        with self._load_lock:
            if self._loaded:
                return
            wanted = [self.reg.services[n] for n in self.profile["services"]]
            if any(s.commands for s in wanted):
                self.catalog.load(refresh=True, only=[s.name for s in wanted if s.commands])
                self._route_commands()
            for svc in wanted:  # MCP server con chỉ cho dịch vụ chưa có danh mục lệnh
                if not svc.commands:
                    self._start_child(svc)
            self._loaded = True

    def _route_commands(self) -> None:
        self.cmd_routes = {}
        for svc in (self.reg.services[n] for n in self.profile["services"]):
            if not svc.commands:
                continue
            hidden = []
            for c in self.catalog.list(svc.name):
                if not self._profile_allows(svc, c.short):
                    hidden.append(c.short)
                    continue
                self.cmd_routes[c.tool_name] = c.name
            self.hidden[svc.name] = hidden

    def _start_child(self, svc: Service) -> Child:
        old = self.children.get(svc.name)
        if old:
            old.close()
        child = self.child_factory(self.reg, svc)
        self.children[svc.name] = child
        try:
            child.start()
        except (ChildError, OSError) as e:
            child.error = str(e)
            child.close()
            self.hidden[svc.name] = []
            return child
        hidden = []
        for t in child.tools:
            name = t.get("name", "")
            if self.reg.mcp_denied(svc, name) or not self._profile_allows(svc, name):
                hidden.append(name)
                continue
            self.routes[public_name(svc.name, name)] = (svc.name, name)
        self.hidden[svc.name] = hidden
        return child

    def list_tools(self) -> list[dict]:
        self._load()
        tools = [{"name": n, "description": t["description"], "inputSchema": t["inputSchema"]}
                 for n, t in self.hub_tools.items()]
        for tool, cmd_name in self.cmd_routes.items():
            c = self.catalog.commands.get(cmd_name)
            if c is None:
                continue
            item: dict[str, Any] = {"name": tool, "inputSchema": c.input_schema,
                                    "description": f"[{self.reg.services[c.service].title}] {c.description}"}
            if c.readonly or c.destructive:
                item["annotations"] = {"readOnlyHint": c.readonly, "destructiveHint": c.destructive}
            tools.append(item)
        for pub, (svc_name, orig) in self.routes.items():
            child = self.children[svc_name]
            spec = next((t for t in child.tools if t.get("name") == orig), None)
            if spec is None:
                continue
            title = self.reg.services[svc_name].title
            item = {k: v for k, v in spec.items() if k not in ("name",)}
            item["name"] = pub
            item["description"] = f"[{title}] {spec.get('description') or ''}".strip()
            item.setdefault("inputSchema", {"type": "object", "properties": {}})
            tools.append(item)
        return tools

    def call_tool(self, name: str, args: dict) -> dict:
        if name in self.hub_tools:
            try:
                return _text(self.hub_tools[name]["fn"](args or {}))
            except Exception as e:  # noqa: BLE001
                return _text(f"Lỗi: {type(e).__name__}: {e}", True)
        self._load()
        if name in self.cmd_routes:
            try:
                return _text(self.catalog.call(self.cmd_routes[name], args or {}, autostart=self.autostart))
            except CommandError as e:
                return _text(str(e), True)
        route = self.routes.get(name)
        if route is None:
            svc_name, _, orig = name.partition(SEP)
            svc = self.reg.services.get(svc_name)
            if svc and orig and any(self.reg.mcp_denied(svc, h) for h in (orig, f"{svc_name}_{orig}")):
                return _text(f"Công cụ {name} bị chặn ở gateway (cần người thực hiện, ví dụ đăng video).", True)
            if svc and svc.name not in self.profile["services"] and (svc.mcp or svc.commands):
                return _text(f"Công cụ {name} không có trong hồ sơ MCP '{self.profile['name']}'. "
                             f"Dùng hồ sơ khác (izumi mcp --profile full).", True)
            return _text(f"Không có công cụ {name}. Gọi tools/list để xem danh sách.", True)
        svc_name, orig = route
        svc = self.reg.services[svc_name]
        if self.autostart and svc.kind == "daemon" and not health.check(svc, 1.5).up:
            res = self.sup.start([svc_name], log=lambda m: None)
            bad = [r for r in res if not r.ok and r.name == svc_name]
            if bad:
                return _text(f"{svc.title} chưa chạy và không bật được: {bad[0].detail}", True)
        child = self.children[svc_name]
        if not child.alive:
            child = self._start_child(svc)
            if child.error:
                return _text(f"MCP server {svc_name} lỗi: {child.error}", True)
        try:
            result = child.request("tools/call", {"name": orig, "arguments": args or {}}, timeout=600)
        except ChildError as e:
            return _text(str(e), True)
        return result if isinstance(result, dict) else _text(result)

    def close(self) -> None:
        for c in self.children.values():
            c.close()

    # ---- JSON-RPC ------------------------------------------------------------------------------
    def handle(self, msg: dict) -> dict | None:
        method = msg.get("method")
        rid = msg.get("id")
        params = msg.get("params") or {}
        if rid is None:  # notification
            return None
        try:
            if method == "initialize":
                want = params.get("protocolVersion")
                result: Any = {
                    "protocolVersion": want if want in SUPPORTED_VERSIONS else SUPPORTED_VERSIONS[0],
                    "capabilities": {"tools": {"listChanged": False}},
                    "serverInfo": {"name": "izumi", "version": __version__},
                    "instructions": (
                        "Izumi là hub của hệ sinh thái OpenCut IMEJI (xưởng video bài giảng tiếng Nhật). "
                        "Gọi izumi_status trước để biết dịch vụ nào đang chạy, izumi_overview để xem việc chờ người. "
                        "Công cụ của từng dịch vụ có tiền tố <dịch vụ>__ (textts__, imeji__, imeji_v2__, opencut__), "
                        "sinh từ danh mục lệnh; tìm lệnh bằng izumi_commands. Dịch vụ đang tắt được bật tự động. "
                        "Không có công cụ đăng video: việc đăng do người duyệt trong dashboard OpenCut."),
                }
            elif method == "ping":
                result = {}
            elif method == "tools/list":
                result = {"tools": self.list_tools()}
            elif method == "tools/call":
                result = self.call_tool(str(params.get("name", "")), params.get("arguments") or {})
            elif method in ("resources/list", "resources/templates/list"):
                result = {"resources": []} if method == "resources/list" else {"resourceTemplates": []}
            elif method == "prompts/list":
                result = {"prompts": []}
            else:
                return {"jsonrpc": "2.0", "id": rid, "error": {"code": -32601, "message": f"không hỗ trợ {method}"}}
        except Exception as e:  # noqa: BLE001
            return {"jsonrpc": "2.0", "id": rid, "error": {"code": -32603, "message": f"{type(e).__name__}: {e}"}}
        return {"jsonrpc": "2.0", "id": rid, "result": result}


def serve_stdio(reg: Registry, stdin=None, stdout=None, profile: str | None = None) -> int:
    stdin = stdin or sys.stdin.buffer
    stdout = stdout or sys.stdout.buffer
    gw = Gateway(reg, profile=profile)
    wlock = threading.Lock()

    def send(msg: dict) -> None:
        data = (json.dumps(msg, ensure_ascii=False) + "\n").encode("utf-8")
        with wlock:
            stdout.write(data)
            stdout.flush()

    def work(msg: dict) -> None:
        reply = gw.handle(msg)
        if reply is not None:
            send(reply)

    threads: list[threading.Thread] = []
    try:
        for raw in stdin:
            if not raw.strip():
                continue
            try:
                msg = json.loads(raw.decode("utf-8") if isinstance(raw, bytes) else raw)
            except (UnicodeDecodeError, json.JSONDecodeError):
                send({"jsonrpc": "2.0", "id": None, "error": {"code": -32700, "message": "JSON lỗi"}})
                continue
            if not isinstance(msg, dict):
                continue
            # tools/call có thể chạy lâu (render, tạo giọng): xử lý song song để ping vẫn được trả lời.
            if msg.get("method") == "tools/call":
                t = threading.Thread(target=work, args=(msg,), daemon=True)
                t.start()
                threads.append(t)
            else:
                work(msg)
    finally:
        deadline = time.monotonic() + 5
        for t in threads:
            t.join(timeout=max(0.0, deadline - time.monotonic()))
        gw.close()
    return 0
