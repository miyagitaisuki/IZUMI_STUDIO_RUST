"""Danh mục lệnh (P4): mọi chức năng của mọi dịch vụ là một *lệnh* có tên, mô tả và JSON Schema đầu vào.

Học từ Home Assistant (service `domain.tên` + schema) và ComfyUI (`/object_info`: giao diện tự dựng từ danh mục).
Dịch vụ không phải khai báo tay ở hub: lệnh được *gom tự động* từ thứ dịch vụ đã có.

Nguồn (khóa `commands` của dịch vụ trong registry):
  {"openapi": "/openapi.json"}  dịch vụ FastAPI: mỗi endpoint là một lệnh; thêm endpoint là lệnh tự hiện.
                                Tên lệnh lấy từ tên hàm Python của endpoint (`generate_sfx` -> `imeji_v2.generate_sfx`),
                                hoặc `openapi_extra={"x-izumi-name": ...}` nếu muốn đặt tên khác.
  {"mcp": true}                 dịch vụ có MCP server (ví dụ `opencut mcp` viết bằng Rust): mỗi công cụ là một lệnh.
  {"cli": "izumi.commands.json"} lệnh dòng lệnh (script Python, node/bun) khai báo trong file cạnh mã của dịch vụ:
                                tên, mô tả, schema tham số, argv. Chạy như tiến trình con với biến môi trường của
                                Izumi; kết quả là JSON nếu script in JSON, không thì phần cuối stdout/stderr.
  Một dịch vụ có thể có nhiều nguồn (ví dụ opencut: "mcp" và "cli").
  Tùy chọn chung: "exclude": [mẫu tên], "strip": [tiền tố bỏ khỏi tên].

Danh mục được nhớ trong `<state_dir>/commands.json`: dịch vụ đang tắt vẫn liệt kê được lệnh (bản lần trước). Gọi
lệnh của dịch vụ đang tắt thì izumi bật dịch vụ đó (kèm phụ thuộc) rồi mới gọi.

Mẫu chặn `mcp.deny` (mặc định `*publish*`, `*upload*`) áp dụng cho cả danh mục: đăng video luôn qua người duyệt.

Chỉ dùng thư viện chuẩn.
"""
from __future__ import annotations

import base64
import copy
import fnmatch
import json
import mimetypes
import os
import re
import shutil
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

from . import health
from .registry import Registry, Service

_OPENER = urllib.request.build_opener(urllib.request.ProxyHandler({}))
METHODS = ("get", "post", "put", "patch", "delete")
CACHE_VERSION = 1


class CommandError(Exception):
    pass


@dataclass
class Command:
    name: str  # "<dịch vụ>.<tên>"
    service: str
    description: str
    input_schema: dict
    source: str  # openapi | mcp
    target: dict = field(default_factory=dict)  # openapi: method, path, path_params, query_params, body; mcp: tool
    readonly: bool = False
    destructive: bool = False
    documented: bool = True  # có mô tả do người viết (không phải tên hàm tự sinh)

    @property
    def short(self) -> str:
        return self.name.split(".", 1)[1]

    @property
    def tool_name(self) -> str:
        """Tên công cụ MCP (chỉ cho phép chữ, số, `_`, `-`): `imeji_v2.generate_sfx` -> `imeji_v2__generate_sfx`."""
        return self.name.replace(".", "__")

    def to_dict(self) -> dict:
        return asdict(self)

    @classmethod
    def from_dict(cls, d: dict) -> "Command":
        return cls(**{k: d[k] for k in cls.__dataclass_fields__ if k in d})


# ---- OpenAPI ------------------------------------------------------------------------------------
def _func_name(op_id: str, path: str, method: str) -> str:
    """FastAPI đặt operationId = tên hàm + đường dẫn (ký tự lạ -> `_`) + `_<method>`; lấy lại tên hàm."""
    suffix = re.sub(r"\W", "_", path) + "_" + method
    if op_id.endswith(suffix) and len(op_id) > len(suffix):
        return op_id[: -len(suffix)]
    return op_id


def _resolve(schema: Any, comps: dict, seen: tuple = ()) -> Any:
    """Thay `$ref` bằng nội dung (schema tự đủ, client MCP nào cũng đọc được). Vòng tham chiếu -> object rỗng."""
    if isinstance(schema, list):
        return [_resolve(s, comps, seen) for s in schema]
    if not isinstance(schema, dict):
        return schema
    ref = schema.get("$ref")
    if isinstance(ref, str) and ref.startswith("#/components/schemas/"):
        key = ref.rsplit("/", 1)[1]
        if key in seen or key not in comps:
            return {"type": "object"}
        out = _resolve(copy.deepcopy(comps[key]), comps, seen + (key,))
        extra = {k: v for k, v in schema.items() if k != "$ref"}
        return {**out, **extra}
    return {k: _resolve(v, comps, seen) for k, v in schema.items()}


def _auto_title(func: str) -> str:
    return func.replace("_", " ").strip().title()


def from_openapi(svc: Service, doc: dict, cfg: dict) -> list[Command]:
    comps = (doc.get("components") or {}).get("schemas") or {}
    strip = list(cfg.get("strip") or [])
    exclude = list(cfg.get("exclude") or [])
    out: list[Command] = []
    used: set[str] = set()
    for path, ops in (doc.get("paths") or {}).items():
        common = (ops or {}).get("parameters") or []
        for method in METHODS:
            op = (ops or {}).get(method)
            if not isinstance(op, dict):
                continue
            func = op.get("x-izumi-name") or _func_name(str(op.get("operationId") or ""), path, method)
            if not func:
                func = re.sub(r"\W+", "_", f"{method}{path}").strip("_")
            for pre in strip:
                if func.startswith(pre) and len(func) > len(pre):
                    func = func[len(pre):]
                    break
            func = func.lower()
            if any(fnmatch.fnmatch(func, p) for p in exclude):
                continue
            name = f"{svc.name}.{func}"
            if name in used:  # cùng tên hàm ở hai endpoint: thêm phương thức
                name = f"{name}_{method}"
            used.add(name)

            props: dict[str, Any] = {}
            required: list[str] = []
            path_params: list[str] = []
            query_params: list[str] = []
            for prm in list(common) + list(op.get("parameters") or []):
                prm = _resolve(prm, comps)
                loc, pname = prm.get("in"), prm.get("name")
                if loc not in ("path", "query") or not pname:
                    continue
                sch = dict(prm.get("schema") or {})
                if prm.get("description") and "description" not in sch:
                    sch["description"] = prm["description"]
                props[pname] = sch
                (path_params if loc == "path" else query_params).append(pname)
                if prm.get("required") or loc == "path":
                    required.append(pname)

            body_mode: str | None = None
            body_keys: list[str] = []
            content = ((op.get("requestBody") or {}).get("content") or {})
            if "application/json" in content:
                bs = _resolve((content["application/json"] or {}).get("schema") or {}, comps)
                bprops = bs.get("properties") if isinstance(bs, dict) else None
                if isinstance(bprops, dict) and not set(bprops) & set(props):
                    body_mode, body_keys = "flatten", list(bprops)
                    props.update(bprops)
                    required += [r for r in bs.get("required") or [] if r not in required]
                else:
                    body_mode = "field"
                    props["body"] = bs
                    if (op.get("requestBody") or {}).get("required"):
                        required.append("body")
            elif content:  # multipart/form-data...: chưa gọi được qua danh mục
                continue

            summary = (op.get("summary") or "").strip()
            desc = (op.get("description") or "").strip()
            documented = bool(desc) or (bool(summary) and summary.lower() != _auto_title(func).lower()
                                        and summary.lower() != _auto_title(_func_name(
                                            str(op.get("operationId") or ""), path, method)).lower())
            text = summary if not desc else (f"{summary}\n\n{desc}" if summary and summary not in desc else desc)
            schema: dict[str, Any] = {"type": "object", "properties": props}
            if required:
                schema["required"] = required
            out.append(Command(
                name=name, service=svc.name, description=text or _auto_title(func), input_schema=schema,
                source="openapi",
                target={"method": method.upper(), "path": path, "path_params": path_params,
                        "query_params": query_params, "body": body_mode, "body_keys": body_keys},
                readonly=method == "get", destructive=method == "delete", documented=documented))
    return out


# ---- MCP ----------------------------------------------------------------------------------------
def from_mcp_tools(svc: Service, tools: list[dict], cfg: dict) -> list[Command]:
    strip = [f"{svc.name}_"] + list(cfg.get("strip") or [])
    exclude = list(cfg.get("exclude") or [])
    out: list[Command] = []
    for t in tools:
        tool = str(t.get("name") or "")
        short = tool
        for pre in strip:
            if short.startswith(pre) and len(short) > len(pre):
                short = short[len(pre):]
                break
        short = short.lower()
        if not tool or any(fnmatch.fnmatch(short, p) for p in exclude):
            continue
        ann = t.get("annotations") or {}
        desc = (t.get("description") or "").strip()
        out.append(Command(
            name=f"{svc.name}.{short}", service=svc.name, description=desc or _auto_title(short),
            input_schema=t.get("inputSchema") or {"type": "object", "properties": {}}, source="mcp",
            target={"tool": tool}, readonly=bool(ann.get("readOnlyHint")),
            destructive=bool(ann.get("destructiveHint")), documented=bool(desc)))
    return out


# ---- CLI (file khai báo) ------------------------------------------------------------------------
def from_cli_manifest(svc: Service, doc: dict, cfg: dict) -> list[Command]:
    exclude = list(cfg.get("exclude") or [])
    out: list[Command] = []
    for item in doc.get("commands") or []:
        short = str(item.get("name") or "").lower()
        if not short or any(fnmatch.fnmatch(short, p) for p in exclude):
            continue
        params = dict(item.get("params") or {})
        schema: dict[str, Any] = {"type": "object", "properties": params}
        if item.get("required"):
            schema["required"] = list(item["required"])
        desc = str(item.get("description") or "").strip()
        out.append(Command(
            name=f"{svc.name}.{short}", service=svc.name, description=desc or _auto_title(short), input_schema=schema,
            source="cli",
            target={"cwd": item.get("cwd") or ".", "argv": list(item.get("argv") or []),
                    "path_params": [k for k, v in params.items() if _is_path(v)], "timeout": item.get("timeout")},
            readonly=bool(item.get("readonly")), destructive=bool(item.get("destructive")), documented=bool(desc)))
    return out


def _is_path(schema: dict) -> bool:
    return schema.get("format") == "path" or (schema.get("items") or {}).get("format") == "path"


def cli_argv(c: Command, args: dict) -> list[str]:
    """argv từ khai báo: chuỗi giữ nguyên; {pos}, {opt, param}, {flag, param}, {repeat, param}."""
    argv: list[str] = []
    for tok in c.target.get("argv") or []:
        if isinstance(tok, str):
            argv.append(tok)
            continue
        if "pos" in tok:
            if tok["pos"] in args:
                argv.append(_arg_str(args[tok["pos"]]))
            continue
        val = args.get(tok.get("param"))
        if val is None or val is False:
            continue
        if "flag" in tok:
            argv.append(tok["flag"])
        elif "opt" in tok:
            argv += [tok["opt"], _arg_str(val)]
        elif "repeat" in tok:
            for v in (val if isinstance(val, list) else [val]):
                argv += [tok["repeat"], _arg_str(v)]
    return argv


def _arg_str(v: Any) -> str:
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, (dict, list)):
        return json.dumps(v, ensure_ascii=False)
    return str(v)


def _tail(text: str, n: int) -> str:
    return text if len(text) <= n else "...\n" + text[-n:]


def source_label(svc: Service) -> str:
    cfg = svc.commands or {}
    return "+".join(k for k in ("openapi", "mcp", "cli") if cfg.get(k)) or "?"


# ---- danh mục -----------------------------------------------------------------------------------
class Catalog:
    def __init__(self, reg: Registry, *, child_factory=None):
        self.reg = reg
        self.cache_path = reg.state_dir / "commands.json"
        self.child_factory = child_factory
        self.commands: dict[str, Command] = {}
        self.status: dict[str, dict] = {}  # dịch vụ -> {source, state: live|cached|missing, count, error, fetched_at}
        self._loaded = False

    # ---- nạp ----
    def services(self) -> list[Service]:
        return [s for s in self.reg.enabled() if s.commands]

    def _read_cache(self) -> dict:
        try:
            data = json.loads(self.cache_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            return {}
        return data.get("services", {}) if data.get("version") == CACHE_VERSION else {}

    def _write_cache(self, services: dict) -> None:
        self.cache_path.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.cache_path.with_suffix(".tmp")
        tmp.write_text(json.dumps({"version": CACHE_VERSION, "services": services}, ensure_ascii=False, indent=1),
                       encoding="utf-8")
        tmp.replace(self.cache_path)

    def cli_manifest(self, svc: Service) -> Path | None:
        rel = (svc.commands or {}).get("cli")
        base = self.reg.repo_path(svc)
        return base / str(rel) if rel and base is not None else None

    def _fetch(self, svc: Service) -> list[Command]:
        cfg = svc.commands or {}
        out: list[Command] = []
        if not any(cfg.get(k) for k in ("openapi", "mcp", "cli")):
            raise CommandError(f"{svc.name}: khóa commands cần 'openapi', 'mcp' hoặc 'cli'")
        if cfg.get("cli"):
            path = self.cli_manifest(svc)
            if path is None or not path.is_file():
                raise CommandError(f"{svc.name}: không thấy file khai báo lệnh {path}")
            out += from_cli_manifest(svc, json.loads(path.read_text(encoding="utf-8")), cfg)
        if cfg.get("openapi"):
            if not svc.url:
                raise CommandError(f"{svc.name} không có cổng HTTP để đọc OpenAPI")
            code, body = health.http_get(svc.url + str(cfg["openapi"]), timeout=5.0)
            if code != 200:
                raise CommandError(f"{svc.name}: {cfg['openapi']} trả HTTP {code}")
            out += from_openapi(svc, json.loads(body.decode("utf-8")), cfg)
        if cfg.get("mcp"):
            child = self._child(svc)
            try:
                child.start()
                out += from_mcp_tools(svc, child.tools, cfg)
            finally:
                child.close()
        return out

    def _child(self, svc: Service):
        from .mcp_gateway import Child  # import muộn: mcp_gateway cũng dùng danh mục

        return (self.child_factory or Child)(self.reg, svc)

    def _live_ok(self, svc: Service) -> bool:
        cfg = svc.commands or {}
        if not cfg.get("openapi"):
            return True  # MCP stdio, file khai báo CLI: đọc được bất cứ lúc nào, không cần dịch vụ đang chạy
        return svc.kind != "daemon" or health.check(svc, 1.5).up

    def load(self, *, refresh: bool = True, start: bool = False, only: list[str] | None = None) -> "Catalog":
        """`refresh`: đọc lại từ dịch vụ đang chạy (dịch vụ tắt thì dùng bản nhớ). `start`: bật dịch vụ tắt để đọc."""
        cache = self._read_cache()
        changed = False
        self.commands, self.status = {}, {}
        for svc in self.services():
            if only and svc.name not in only:
                cached = cache.get(svc.name)
                if cached:
                    self._add(svc, [Command.from_dict(c) for c in cached.get("commands", [])], "cached",
                              cached.get("fetched_at"))
                continue
            source = source_label(svc)
            err = None
            if refresh:
                try:
                    if start and not self._live_ok(svc):
                        from .supervisor import Supervisor

                        res = Supervisor(self.reg).start([svc.name], log=lambda m: None)
                        bad = [r for r in res if not r.ok and r.name == svc.name]
                        if bad:
                            raise CommandError(f"không bật được {svc.name}: {bad[0].detail}")
                    if self._live_ok(svc):
                        cmds = self._fetch(svc)
                        now = time.strftime("%Y-%m-%dT%H:%M:%S")
                        cache[svc.name] = {"source": source, "fetched_at": now,
                                           "commands": [c.to_dict() for c in cmds]}
                        changed = True
                        self._add(svc, cmds, "live", now)
                        continue
                except Exception as e:  # noqa: BLE001 - một dịch vụ lỗi không chặn cả danh mục
                    err = f"{type(e).__name__}: {e}" if not isinstance(e, CommandError) else str(e)
            cached = cache.get(svc.name)
            if cached:
                self._add(svc, [Command.from_dict(c) for c in cached.get("commands", [])], "cached",
                          cached.get("fetched_at"), err)
            else:
                self.status[svc.name] = {"source": source, "state": "missing", "count": 0, "fetched_at": None,
                                         "error": err or f"{svc.name} đang tắt và chưa có bản nhớ "
                                                         f"(izumi commands --start để bật và đọc)"}
        if changed:
            self._write_cache(cache)
        self._loaded = True
        return self

    def _add(self, svc: Service, cmds: list[Command], state: str, fetched_at: str | None,
             error: str | None = None) -> None:
        kept = 0
        for c in cmds:
            if self.denied(svc, c):
                continue
            self.commands[c.name] = c
            kept += 1
        self.status[svc.name] = {"source": source_label(svc),
                                 "state": state, "count": kept, "fetched_at": fetched_at, "error": error}

    def denied(self, svc: Service, c: Command) -> bool:
        return any(self.reg.mcp_denied(svc, n) for n in (c.short, c.target.get("tool") or c.short))

    def ensure(self) -> "Catalog":
        if not self._loaded:
            self.load(refresh=False)
            if not self.commands:
                self.load(refresh=True)
        return self

    def get(self, name: str) -> Command:
        self.ensure()
        name = name.replace("__", ".", 1) if "." not in name else name
        c = self.commands.get(name)
        if c is None:
            svc_name = name.split(".", 1)[0]
            svc = self.reg.services.get(svc_name)
            if svc and svc.commands and self.reg.mcp_denied(svc, name.split(".", 1)[-1]):
                raise CommandError(f"lệnh {name} bị chặn (cần người thực hiện, ví dụ đăng video)")
            near = [n for n in self.commands if n.startswith(svc_name + ".")][:8]
            hint = f" Lệnh của {svc_name}: {', '.join(near)}" if near else " Xem: izumi commands"
            raise CommandError(f"không có lệnh '{name}'.{hint}")
        return c

    def list(self, service: str | None = None, query: str | None = None) -> list[Command]:
        self.ensure()
        out = [c for c in self.commands.values() if not service or c.service == service]
        if query:
            q = query.lower()
            out = [c for c in out if q in c.name.lower() or q in c.description.lower()]
        return sorted(out, key=lambda c: c.name)

    # ---- gọi ----
    def call(self, name: str, args: dict | None = None, *, autostart: bool = True, timeout: float = 600.0) -> Any:
        c = self.get(name)
        svc = self.reg.get(c.service)
        args = dict(args or {})
        missing = [r for r in (c.input_schema.get("required") or []) if r not in args]
        if missing:
            raise CommandError(f"{c.name}: thiếu tham số {', '.join(missing)}")
        if c.source == "cli":
            return self._call_cli(svc, c, args, timeout)
        if c.source == "openapi":
            if autostart and svc.kind == "daemon" and not health.check(svc, 1.5).up:
                from .supervisor import Supervisor

                res = Supervisor(self.reg).start([svc.name], log=lambda m: None)
                bad = [r for r in res if not r.ok and r.name == svc.name]
                if bad:
                    raise CommandError(f"{svc.title} chưa chạy và không bật được: {bad[0].detail}")
            return self._call_http(svc, c, args, timeout)
        return self._call_mcp(svc, c, args, timeout)

    def _call_http(self, svc: Service, c: Command, args: dict, timeout: float) -> Any:
        t = c.target
        path = t["path"]
        for p in t.get("path_params") or []:
            path = path.replace("{" + p + "}", urllib.parse.quote(str(args.pop(p)), safe=""))
        query = []
        for p in t.get("query_params") or []:
            if p in args:
                v = args.pop(p)
                for item in (v if isinstance(v, list) else [v]):
                    if isinstance(item, bool):
                        item = "true" if item else "false"
                    elif isinstance(item, (dict, list)):
                        item = json.dumps(item, ensure_ascii=False)
                    query.append((p, str(item)))
        url = (svc.url or "") + path + ("?" + urllib.parse.urlencode(query) if query else "")
        data = None
        headers = {"Accept": "application/json", "User-Agent": "izumi-commands"}
        if t.get("body") == "flatten":
            body = {k: args.pop(k) for k in list(args) if k in (t.get("body_keys") or [])}
            data = json.dumps(body, ensure_ascii=False).encode("utf-8")
        elif t.get("body") == "field" and "body" in args:
            data = json.dumps(args.pop("body"), ensure_ascii=False).encode("utf-8")
        if data is not None:
            headers["Content-Type"] = "application/json"
        if args:
            raise CommandError(f"{c.name}: tham số không có trong schema: {', '.join(sorted(args))}")
        req = urllib.request.Request(url, data=data, method=t["method"], headers=headers)
        try:
            with _OPENER.open(req, timeout=timeout) as resp:
                return self._decode(c, resp.headers.get("Content-Type") or "", resp.read())
        except urllib.error.HTTPError as e:
            raw = e.read() if e.fp else b""
            e.close()
            try:
                detail: Any = json.loads(raw.decode("utf-8"))
                detail = detail.get("detail", detail) if isinstance(detail, dict) else detail
            except (UnicodeDecodeError, json.JSONDecodeError):
                detail = raw.decode("utf-8", "replace")[:2000]
            raise CommandError(f"{c.name}: HTTP {e.code}: {json.dumps(detail, ensure_ascii=False)[:2000]}") from None
        except (urllib.error.URLError, OSError) as e:
            raise CommandError(f"{c.name}: {svc.title} không trả lời: {getattr(e, 'reason', e)}") from None

    def _save(self, c: Command, data: bytes, ctype: str) -> dict:
        ext = mimetypes.guess_extension(ctype.split(";")[0].strip()) or ".bin"
        folder = self.reg.state_dir / "downloads"
        folder.mkdir(parents=True, exist_ok=True)
        path = folder / f"{c.name}-{time.strftime('%Y%m%d-%H%M%S')}-{int(time.time() * 1000) % 1000:03d}{ext}"
        path.write_bytes(data)
        return {"file": str(path), "content_type": ctype, "bytes": len(data)}

    def _decode(self, c: Command, ctype: str, data: bytes) -> Any:
        low = ctype.lower()
        if "json" in low or not low:
            try:
                return json.loads(data.decode("utf-8")) if data else None
            except (UnicodeDecodeError, json.JSONDecodeError):
                pass
        if low.startswith("text/") or "xml" in low:
            return data.decode("utf-8", "replace")
        return self._save(c, data, ctype or "application/octet-stream")

    def _call_cli(self, svc: Service, c: Command, args: dict, timeout: float) -> Any:
        props = c.input_schema.get("properties") or {}
        extra = sorted(set(args) - set(props))
        if extra:
            raise CommandError(f"{c.name}: tham số không có trong schema: {', '.join(extra)}")
        base = self.reg.repo_path(svc)
        if base is None:
            raise CommandError(f"{c.name}: không tìm thấy repo của {svc.name}")
        args = dict(args)
        for k in c.target.get("path_params") or []:  # đường dẫn tương đối với repo -> tuyệt đối (cwd có thể khác)
            if k in args:
                vals = args[k] if isinstance(args[k], list) else [args[k]]
                fixed = [str(Path(v) if Path(str(v)).is_absolute() else (base / str(v)).resolve()) for v in vals]
                args[k] = fixed if isinstance(args[k], list) else fixed[0]
        argv = self.reg.expand(svc, cli_argv(c, args))
        env = self.reg.env_for(svc)  # PATH có thêm thư mục công cụ (registry.tool_dirs, ví dụ ~/.proto/bin của bun)
        exe = (shutil.which(argv[0], path=env.get("PATH")) if argv and not Path(argv[0]).is_absolute()
               else (argv[0] if argv else None))
        if not exe:
            raise CommandError(f"{c.name}: không có {argv[0] if argv else '?'} trên PATH")
        argv[0] = exe
        cwd = (base / str(c.target.get("cwd") or ".")).resolve()
        env.setdefault("PYTHONIOENCODING", "utf-8")
        env.setdefault("PYTHONUTF8", "1")
        limit = min(timeout, float(c.target.get("timeout") or timeout))
        kwargs: dict = {}
        if os.name == "nt":
            kwargs["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
        t0 = time.monotonic()
        try:
            proc = subprocess.run(argv, cwd=str(cwd), env=env, capture_output=True, timeout=limit, **kwargs)
        except subprocess.TimeoutExpired:
            raise CommandError(f"{c.name}: quá {limit:.0f} giây") from None
        except OSError as e:
            raise CommandError(f"{c.name}: không chạy được {argv[0]}: {e}") from None
        stdout = proc.stdout.decode("utf-8", "replace").strip()
        stderr = proc.stderr.decode("utf-8", "replace").strip()
        if proc.returncode != 0:
            detail = "\n".join(x for x in (_tail(stdout, 6000), _tail(stderr, 3000)) if x)
            raise CommandError(f"{c.name}: exit {proc.returncode}\n{detail}".strip())
        if stdout[:1] in ("{", "["):  # script in một khối JSON: trả nguyên
            try:
                return json.loads(stdout)
            except json.JSONDecodeError:
                pass
        out: dict[str, Any] = {"ok": True, "seconds": round(time.monotonic() - t0, 1), "output": _tail(stdout, 12000)}
        last = stdout.splitlines()[-1] if stdout else ""
        if last[:1] in ("{", "["):  # dòng cuối là JSON (báo cáo): tách riêng
            try:
                out["result"] = json.loads(last)
            except json.JSONDecodeError:
                pass
        if stderr:
            out["stderr"] = _tail(stderr, 4000)
        return out

    def _call_mcp(self, svc: Service, c: Command, args: dict, timeout: float) -> Any:
        child = self._child(svc)
        try:
            child.start()
            res = child.request("tools/call", {"name": c.target["tool"], "arguments": args}, timeout=timeout)
        except Exception as e:  # noqa: BLE001
            raise CommandError(f"{c.name}: {e}") from None
        finally:
            child.close()
        res = res if isinstance(res, dict) else {"content": [{"type": "text", "text": str(res)}]}
        if res.get("structuredContent") is not None and not res.get("isError"):
            return res["structuredContent"]
        parts: list[Any] = []
        for item in res.get("content") or []:
            if item.get("type") == "text":
                txt = item.get("text", "")
                try:
                    parts.append(json.loads(txt))
                except (json.JSONDecodeError, TypeError):
                    parts.append(txt)
            elif item.get("type") in ("image", "audio") and item.get("data"):
                parts.append(self._save(c, base64.b64decode(item["data"]), item.get("mimeType") or ""))
            else:
                parts.append(item)
        if res.get("isError"):
            raise CommandError(f"{c.name}: " + " ".join(p if isinstance(p, str) else json.dumps(p, ensure_ascii=False)
                                                         for p in parts))
        return parts[0] if len(parts) == 1 else parts

    # ---- tài liệu ----
    def markdown(self, services: list[str] | None = None) -> str:
        lines = ["| Lệnh | Việc | Tham số (* = bắt buộc) |", "|---|---|---|"]
        for c in self.list():
            if services and c.service not in services:
                continue
            req = set(c.input_schema.get("required") or [])
            params = ", ".join(f"`{p}`{'*' if p in req else ''}" for p in (c.input_schema.get("properties") or {}))
            first = c.description.strip().splitlines()[0] if c.description.strip() else ""
            first = first.replace("|", "\\|")
            if len(first) > 110:
                first = first[:107] + "..."
            lines.append(f"| `{c.name}` | {first} | {params} |")
        return "\n".join(lines) + "\n"


SKILL_START = "<!-- izumi:commands:start -->"
SKILL_END = "<!-- izumi:commands:end -->"


def skill_block(cat: Catalog) -> str:
    return (f"{SKILL_START}\n<!-- Sinh tự động bởi `izumi commands --write-skill`; đừng sửa tay. -->\n\n"
            f"Gọi: `hub\\izumi.cmd call <lệnh> --json '{{...}}'` (CLI), công cụ MCP `<dịch vụ>__<tên>` của "
            f"gateway `izumi`, hoặc `izumi_client.call(\"<lệnh>\", {{...}})` trong script Python. Xem đầy đủ schema: "
            f"`izumi commands <lệnh>`.\n\n{cat.markdown()}{SKILL_END}")


def update_skill(path: Path, cat: Catalog, *, write: bool = True) -> str:
    """Thay khối giữa hai dấu `izumi:commands` trong SKILL.md (thêm cuối file nếu chưa có). Trả về: same|updated|added."""
    text = path.read_text(encoding="utf-8")
    block = skill_block(cat)
    if SKILL_START in text and SKILL_END in text:
        head, rest = text.split(SKILL_START, 1)
        tail = rest.split(SKILL_END, 1)[1]
        new = head + block + tail
        state = "same" if new == text else "updated"
    else:
        new = text.rstrip() + "\n\n## Danh mục lệnh Izumi\n\n" + block + "\n"
        state = "added"
    if write and state != "same":
        path.write_text(new, encoding="utf-8")
    return state
