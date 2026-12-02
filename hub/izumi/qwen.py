"""Tích hợp Ollama (Qwen local trên RX 6600) để chat và ra lệnh trong Izumi Hub."""

from __future__ import annotations

import html
import json
import os
import re
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

from . import doctor, lessons
from .commands import Catalog, Command, CommandError
from .registry import Registry
from .supervisor import Supervisor


# Aoi vừa đọc web/file vừa gọi lệnh: chỉ dẫn cài trong trang web không được xóa dữ liệu. Chặn bằng mã, không
# trông vào system prompt. Ngoài phương thức DELETE/cờ destructive còn chặn theo tên (POST kiểu system_gc).
_DESTRUCTIVE_WORDS = {"delete", "remove", "purge", "gc", "clear", "reset", "prune", "wipe", "drop"}


def _is_destructive(c: Command) -> bool:
    names = f"{c.short}_{c.target.get('tool') or ''}".lower()
    return c.destructive or bool(_DESTRUCTIVE_WORDS & set(re.split(r"[^a-z0-9]+", names)))


def _call_safe(cat: Catalog, name: str, args: dict[str, Any]) -> Any:
    c = cat.get(name)
    if _is_destructive(c):
        raise CommandError(f"lệnh {c.name} xóa/dọn dữ liệu: Aoi không được chạy, thầy tự chạy bằng izumi call")
    return cat.call(c.name, args)


def ollama_base() -> str:
    return os.environ.get("OLLAMA_HOST", "http://127.0.0.1:11434").rstrip("/")


def default_model() -> str:
    return os.environ.get("QWEN_MODEL", "izumi-qwen")


def _http_json(url: str, payload: dict[str, Any] | None = None, timeout: float = 10.0) -> dict[str, Any]:
    data = json.dumps(payload).encode("utf-8") if payload is not None else None
    headers = {"Content-Type": "application/json"} if data is not None else {}
    req = urllib.request.Request(url, data=data, headers=headers, method="POST" if data is not None else "GET")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def status() -> dict[str, Any]:
    """Kiểm tra trạng thái Ollama local và các model đang nạp trên VRAM."""
    base = ollama_base()
    try:
        tags = _http_json(f"{base}/api/tags", timeout=3.0)
        ps = _http_json(f"{base}/api/ps", timeout=3.0)
        installed = [m.get("name") for m in tags.get("models", []) if m.get("name")]
        running = [
            {
                "name": m.get("name"),
                "size_vram_gb": round(float(m.get("size_vram") or 0) / (1024**3), 2),
                "context_length": m.get("context_length"),
            }
            for m in ps.get("models", [])
        ]
        return {
            "online": True,
            "base": base,
            "default_model": default_model(),
            "installed": installed,
            "running": running,
        }
    except (urllib.error.URLError, OSError, ValueError) as e:
        return {
            "online": False,
            "base": base,
            "default_model": default_model(),
            "installed": [],
            "running": [],
            "error": str(e),
        }


def unload(model: str | None = None) -> dict[str, Any]:
    """Giải phóng VRAM ngay lập tức bằng cách gửi keep_alive=0 tới Ollama."""
    st = status()
    if not st.get("online"):
        return {"ok": False, "unloaded": [], "error": st.get("error") or "Ollama chưa chạy"}
    targets = [model] if model else [m["name"] for m in st.get("running", []) if m.get("name")]
    if not targets:
        targets = [default_model()]
    unloaded: list[str] = []
    for name in targets:
        try:
            _http_json(f"{ollama_base()}/api/generate", payload={"model": name, "prompt": "", "keep_alive": 0}, timeout=10.0)
            unloaded.append(name)
        except (urllib.error.URLError, OSError, ValueError):
            pass
    return {"ok": True, "unloaded": unloaded}


def _builtin_tools() -> list[dict[str, Any]]:
    """Các tool điều khiển Izumi Hub gọn nhẹ (giữ vừa context 4096 trên 8GB VRAM)."""
    return [
        {
            "type": "function",
            "function": {
                "name": "hub_status",
                "description": "Xem trạng thái đang chạy/tắt của các dịch vụ trong Izumi Hub.",
                "parameters": {"type": "object", "properties": {}},
            },
        },
        {
            "type": "function",
            "function": {
                "name": "hub_start_service",
                "description": "Khởi động một dịch vụ trong Izumi Hub (ví dụ: textts, imeji, imeji_v2, lesson_jobs).",
                "parameters": {
                    "type": "object",
                    "properties": {"service": {"type": "string", "description": "Tên dịch vụ"}},
                    "required": ["service"],
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "hub_stop_service",
                "description": "Tắt một dịch vụ trong Izumi Hub.",
                "parameters": {
                    "type": "object",
                    "properties": {"service": {"type": "string", "description": "Tên dịch vụ"}},
                    "required": ["service"],
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "hub_doctor",
                "description": "Chạy Izumi Doctor kiểm tra sức khỏe hệ thống.",
                "parameters": {"type": "object", "properties": {}},
            },
        },
        {
            "type": "function",
            "function": {
                "name": "hub_list_commands",
                "description": "Tìm danh sách lệnh API của một dịch vụ trong Izumi Hub.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "service": {"type": "string", "description": "Tên dịch vụ (textts, imeji, imeji_v2, blender)"},
                        "query": {"type": "string", "description": "Từ khóa lọc tên lệnh"},
                    },
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "hub_call_command",
                "description": "Thực thi một lệnh API đã biết trong Izumi Hub theo tên lệnh và tham số JSON.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "name": {"type": "string", "description": "Tên lệnh đầy đủ (ví dụ: textts.health)"},
                        "args": {"type": "object", "description": "Tham số JSON gửi vào lệnh"},
                    },
                    "required": ["name"],
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "fs_list",
                "description": "Liệt kê file và thư mục trong dự án Izumi Studio (chỉ đọc). Bỏ trống path để xem các thư mục gốc.",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string", "description": "Đường dẫn thư mục (tương đối hoặc tuyệt đối)"},
                        "pattern": {"type": "string", "description": "Mẫu lọc tên file (mặc định *)"},
                    },
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "fs_read",
                "description": "Đọc nội dung file văn bản/code/JSON/SRT trong dự án (tối đa 150 dòng mỗi lần).",
                "parameters": {
                    "type": "object",
                    "properties": {
                        "path": {"type": "string", "description": "Đường dẫn file cần đọc"},
                        "start_line": {"type": "integer", "description": "Dòng bắt đầu (mặc định 1)"},
                        "end_line": {"type": "integer", "description": "Dòng kết thúc (mặc định 120)"},
                    },
                    "required": ["path"],
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "web_search",
                "description": "Tìm kiếm thông tin trên Internet (trả về tối đa 5 kết quả kèm URL).",
                "parameters": {
                    "type": "object",
                    "properties": {"query": {"type": "string", "description": "Từ khóa tìm kiếm"}},
                    "required": ["query"],
                },
            },
        },
        {
            "type": "function",
            "function": {
                "name": "web_fetch",
                "description": "Tải và trích xuất nội dung văn bản từ một URL http/https.",
                "parameters": {
                    "type": "object",
                    "properties": {"url": {"type": "string", "description": "URL cần đọc"}},
                    "required": ["url"],
                },
            },
        },
    ]


_SKIP_DIRS = {".git", "node_modules", "__pycache__", ".venv", ".next", "dist"}


def _allowed_roots(reg: Registry) -> list[Path]:
    roots: list[Path] = [Path(__file__).resolve().parents[2]]
    ldir = lessons.lessons_dir(reg)
    if ldir and ldir.exists():
        roots.append(ldir.resolve())
    for repo in reg.repos.values():
        p = Path(repo.path)
        if p.exists():
            roots.append(p.resolve())
    seen: list[Path] = []
    for r in roots:
        if r not in seen:
            seen.append(r)
    return seen


def _resolve_safe_path(raw: str, reg: Registry) -> Path:
    roots = _allowed_roots(reg)
    p = Path(raw)
    target = (roots[0] / p).resolve() if not p.is_absolute() else p.resolve()
    for r in roots:
        if target == r or r in target.parents:
            return target
    raise ValueError(f"Đường dẫn ngoài phạm vi cho phép: {raw}")


def _fs_list(raw_path: str, pattern: str, reg: Registry) -> dict[str, Any]:
    if not raw_path.strip():
        return {"roots": [str(r) for r in _allowed_roots(reg)]}
    target = _resolve_safe_path(raw_path, reg)
    if not target.is_dir():
        raise ValueError(f"Không phải thư mục: {target}")
    entries: list[dict[str, Any]] = []
    for item in sorted(target.glob(pattern or "*"), key=lambda x: (not x.is_dir(), x.name.lower())):
        if item.name in _SKIP_DIRS:
            continue
        entries.append({
            "name": item.name,
            "type": "dir" if item.is_dir() else "file",
            "size": None if item.is_dir() else item.stat().st_size,
        })
        if len(entries) >= 80:
            break
    return {"path": str(target), "count": len(entries), "entries": entries}


def _fs_read(raw_path: str, start_line: int, end_line: int, reg: Registry) -> dict[str, Any]:
    target = _resolve_safe_path(raw_path, reg)
    if not target.is_file():
        raise ValueError(f"Không thấy file: {target}")
    s = max(1, int(start_line or 1))
    e = min(s + 149, max(s, int(end_line or (s + 119))))
    lines = target.read_text(encoding="utf-8", errors="replace").splitlines()
    snippet = "\n".join(f"{i}: {lines[i - 1]}" for i in range(s, min(e, len(lines)) + 1))
    return {"path": str(target), "total_lines": len(lines), "start": s, "end": min(e, len(lines)), "content": snippet[:5500]}


def _strip_html(raw: str) -> str:
    cleaned = re.sub(r"(?is)<(script|style|noscript)[^>]*>.*?</\1>", " ", raw)
    cleaned = re.sub(r"(?s)<[^>]+>", " ", cleaned)
    return re.sub(r"\s+", " ", html.unescape(cleaned)).strip()


def _web_fetch(url: str) -> dict[str, Any]:
    parsed = urllib.parse.urlsplit(url.strip())
    if parsed.scheme not in ("http", "https"):
        raise ValueError("Chỉ hỗ trợ URL http/https")
    req = urllib.request.Request(url.strip(), headers={"User-Agent": "IzumiHub-Aoi/1.0"})
    with urllib.request.urlopen(req, timeout=15.0) as resp:
        raw = resp.read(250_000).decode("utf-8", errors="replace")
    return {"url": url.strip(), "text": _strip_html(raw)[:4500]}


def _web_search(query: str) -> dict[str, Any]:
    q = query.strip()
    if not q:
        raise ValueError("Cần từ khóa tìm kiếm")
    url = "https://www.bing.com/search?" + urllib.parse.urlencode({"q": q, "format": "rss"})
    req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
    with urllib.request.urlopen(req, timeout=15.0) as resp:
        xml_data = resp.read(300_000)
    root = ET.fromstring(xml_data)
    results: list[dict[str, str]] = []
    for item in root.findall(".//item")[:5]:
        results.append({
            "title": (item.findtext("title") or "").strip(),
            "url": (item.findtext("link") or "").strip(),
            "snippet": _strip_html(item.findtext("description") or "")[:240],
        })
    return {"query": q, "results": results}


def _parse_fallback_tool(content: str, allowed_names: set[str]) -> list[dict[str, Any]]:
    text = (content or "").strip()
    if text.startswith("```"):
        lines = [ln for ln in text.splitlines() if not ln.strip().startswith("```")]
        text = "\n".join(lines).strip()
    if not text.startswith("{"):
        return []
    try:
        obj = json.loads(text)
    except json.JSONDecodeError:
        return []
    if isinstance(obj, dict) and obj.get("name") in allowed_names:
        return [{"function": {"name": obj["name"], "arguments": obj.get("arguments") or {}}}]
    return []


def _exec_tool(
    name: str,
    args: dict[str, Any],
    reg: Registry,
    sup: Supervisor,
    cat: Catalog,
) -> Any:
    if name == "hub_status":
        return sup.status()
    if name == "hub_start_service":
        svc = str(args.get("service") or "").strip()
        reg.get(svc)
        return [r.to_dict() for r in sup.start([svc])]
    if name == "hub_stop_service":
        svc = str(args.get("service") or "").strip()
        reg.get(svc)
        return [r.to_dict() for r in sup.stop([svc])]
    if name == "hub_doctor":
        checks = doctor.run(reg, check_modules=False, check_capacity=False)
        return {"summary": doctor.summary(checks), "checks": [c.to_dict() for c in checks]}
    if name == "hub_list_commands":
        svc = (args.get("service") or "").strip() or None
        kw = (args.get("query") or "").strip() or None
        cmds = cat.list(svc, kw)[:20]
        return [{"name": c.name, "description": c.description} for c in cmds]
    if name == "hub_call_command":
        cmd_name = str(args.get("name") or "").strip()
        cmd_args = args.get("args") if isinstance(args.get("args"), dict) else {}
        return _call_safe(cat, cmd_name, cmd_args)
    if name == "fs_list":
        return _fs_list(str(args.get("path") or ""), str(args.get("pattern") or "*"), reg)
    if name == "fs_read":
        return _fs_read(str(args.get("path") or ""), int(args.get("start_line") or 1), int(args.get("end_line") or 120), reg)
    if name == "web_search":
        return _web_search(str(args.get("query") or ""))
    if name == "web_fetch":
        return _web_fetch(str(args.get("url") or ""))
    return _call_safe(cat, name, args)


def chat(
    messages: list[dict[str, Any]],
    *,
    reg: Registry,
    sup: Supervisor,
    cat: Catalog,
    model: str | None = None,
    num_ctx: int = 4096,
    allow_tools: bool = True,
    service_scope: str | None = None,
    max_steps: int = 6,
) -> dict[str, Any]:
    """Gửi hội thoại tới Qwen local và tự động thực thi các tool Izumi Hub được gọi."""
    chosen_model = (model or default_model()).strip()
    num_ctx = max(1024, min(32768, int(num_ctx)))

    tools: list[dict[str, Any]] = []
    if allow_tools:
        tools.extend(_builtin_tools())
        if service_scope:
            for c in [c for c in cat.list(service_scope) if not _is_destructive(c)][:10]:
                tools.append({
                    "type": "function",
                    "function": {
                        "name": c.name,
                        "description": c.description or "",
                        "parameters": c.input_schema or {"type": "object", "properties": {}},
                    },
                })
    allowed_names = {t["function"]["name"] for t in tools}

    sys_msg = {
        "role": "system",
        "content": (
            "Em tên là Aoi, trợ lý kỹ thuật cục bộ trên RX 6600 trong Izumi Hub. "
            "Luôn xưng là 'em' và gọi người dùng là 'thầy', lễ phép, đáng yêu, ngắn gọn. "
            "Được làm: kiểm tra/bật/tắt dịch vụ, chạy Doctor, tra/gọi lệnh Hub/lesson_jobs/textts/imeji/blender, "
            "đọc thư mục & file dự án (fs_list, fs_read), tìm kiếm & đọc web (web_search, web_fetch), "
            "nháp prompt ảnh/SFX, tóm tắt log, chuẩn hóa JSON/SRT. "
            "Không được làm: tạo pipeline video mới, tự ý ghi/xóa file hay xóa dữ liệu, kiểm định đề JLPT, sửa code phức tạp, hay bịa kết quả. "
            "Dùng tool khi cần dữ liệu thật."
        ),
    }
    convo: list[dict[str, Any]] = [sys_msg, *messages]
    executed: list[dict[str, Any]] = []
    last_eval = {"eval_count": 0, "eval_ms": 0.0}

    for _ in range(max_steps):
        payload: dict[str, Any] = {
            "model": chosen_model,
            "messages": convo,
            "stream": False,
            "options": {"num_ctx": num_ctx, "temperature": 0.2},
        }
        if tools:
            payload["tools"] = tools

        res = _http_json(f"{ollama_base()}/api/chat", payload=payload, timeout=180.0)
        last_eval = {
            "eval_count": int(res.get("eval_count") or 0),
            "eval_ms": round(float(res.get("eval_duration") or 0) / 1e6, 1),
        }
        msg = res.get("message") or {}
        convo.append(msg)

        tool_calls = msg.get("tool_calls") or _parse_fallback_tool(msg.get("content", ""), allowed_names)
        if not tool_calls:
            return {
                "ok": True,
                "model": chosen_model,
                "reply": msg.get("content", ""),
                "tool_calls": executed,
                **last_eval,
            }

        for tc in tool_calls:
            fn = tc.get("function") or {}
            name = fn.get("name") or ""
            args = fn.get("arguments") or {}
            if isinstance(args, str):
                try:
                    args = json.loads(args)
                except json.JSONDecodeError:
                    args = {}
            try:
                if name not in allowed_names:  # gồm cả trường hợp người dùng tắt quyền ra lệnh
                    raise CommandError(f"công cụ {name} không được cấp trong lượt này")
                result = _exec_tool(name, args, reg, sup, cat)
                ok = True
            except (CommandError, KeyError, ValueError, Exception) as e:  # noqa: BLE001
                result = {"error": str(e)}
                ok = False
            executed.append({"name": name, "args": args, "ok": ok, "result": result})
            convo.append({
                "role": "tool",
                "name": name,
                "content": json.dumps(result, ensure_ascii=False, default=str)[:6000],
            })

    return {
        "ok": True,
        "model": chosen_model,
        "reply": "Đã đạt giới hạn bước gọi lệnh trong một lượt.",
        "tool_calls": executed,
        **last_eval,
    }
