"""MCP Server exposing local Ollama (Aoi / Qwen on RTX 5060 Ti 16GB) as helper tools."""

from __future__ import annotations

import base64
import json
import os
import urllib.request
from pathlib import Path
from typing import Any

from mcp.server.mcpserver import MCPServer

OLLAMA_BASE = os.environ.get("OLLAMA_HOST", "http://127.0.0.1:11434").rstrip("/")
DEFAULT_MODEL = os.environ.get("QWEN_MODEL", "izumi-qwen")
VISION_MODEL = os.environ.get("QWEN_VISION_MODEL", DEFAULT_MODEL)

mcp = MCPServer("qwen-local")


def _ollama_post(path: str, payload: dict[str, Any], timeout: float = 180.0) -> dict[str, Any]:
    req = urllib.request.Request(
        f"{OLLAMA_BASE}{path}",
        data=json.dumps(payload).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def _ollama_get(path: str, timeout: float = 10.0) -> dict[str, Any]:
    with urllib.request.urlopen(f"{OLLAMA_BASE}{path}", timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def _hub_gpu_post(endpoint: str, payload: dict[str, Any], timeout: float) -> tuple[int, dict[str, Any]] | None:
    """Call Izumi Hub GPU endpoint; returns None only when Hub is unreachable."""
    hub_base = os.environ.get("IZUMI_HUB_URL", "http://127.0.0.1:8700").rstrip("/")
    headers = {"Content-Type": "application/json", "X-Izumi": "1"}
    token = os.environ.get("IZUMI_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    req = urllib.request.Request(
        f"{hub_base}{endpoint}",
        data=json.dumps(payload).encode("utf-8"),
        headers=headers,
        method="POST",
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return resp.status, json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        try:
            body = json.loads(exc.read().decode("utf-8"))
        except Exception:
            body = {"ok": False, "error": f"http_{exc.code}"}
        return exc.code, body
    except Exception:
        return None


def _acquire_qwen_gpu_lease(wait_s: float = 120.0) -> tuple[bool, dict[str, Any] | None]:
    """Acquire GPU lease for Aoi/Qwen; returns (held_via_hub, reject_info_if_busy)."""
    res = _hub_gpu_post(
        "/api/gpu/acquire",
        {"owner": "qwen", "pid": os.getpid(), "wait_s": wait_s, "ttl_s": 300.0},
        timeout=wait_s + 10.0,
    )
    if res is None:
        return False, None  # Hub offline: proceed directly to Ollama
    code, data = res
    if code == 200 and data.get("ok"):
        return True, None
    return False, data


def _release_qwen_gpu_lease() -> None:
    _hub_gpu_post("/api/gpu/release", {"owner": "qwen"}, timeout=3.0)


@mcp.tool()
def qwen_ask(
    prompt: str,
    system: str = "",
    model: str = DEFAULT_MODEL,
    num_ctx: int = 8192,
    temperature: float = 0.2,
    think: str | bool = "low",
) -> str:
    """Run a text prompt on local Aoi/Qwen for log summary, prompt drafting, or JSON/SRT formatting."""
    messages = []
    if system:
        messages.append({"role": "system", "content": system})
    messages.append({"role": "user", "content": prompt})
    payload: dict[str, Any] = {
        "model": model,
        "messages": messages,
        "stream": False,
        "options": {"num_ctx": min(max(1024, num_ctx), 16384), "temperature": temperature},
    }
    if think is not None and think != "":
        payload["think"] = False if str(think).lower() in ("off", "false", "0") else think
    held, reject = _acquire_qwen_gpu_lease()
    if reject is not None:
        return json.dumps({"ok": False, **reject}, ensure_ascii=False)
    try:
        data = _ollama_post("/api/chat", payload)
        return data.get("message", {}).get("content", "")
    finally:
        if held:
            _release_qwen_gpu_lease()


@mcp.tool()
def qwen_inspect_image(
    image_path: str,
    prompt: str = "Soi kỹ ảnh này xem có lỗi bố cục, chữ bị đè/cắt, hoặc chi tiết thừa/sai nào không. Trả lời ngắn gọn bằng tiếng Việt.",
    model: str = VISION_MODEL,
    num_ctx: int = 8192,
    think: str | bool = "low",
) -> str:
    """Inspect a local image file (preview frame or imeji asset) using local Qwen vision model."""
    fp = Path(image_path)
    if not fp.is_file():
        return f"Error: file not found: {image_path}"
    b64 = base64.b64encode(fp.read_bytes()).decode("ascii")
    payload: dict[str, Any] = {
        "model": model,
        "messages": [{"role": "user", "content": prompt, "images": [b64]}],
        "stream": False,
        "options": {"num_ctx": min(max(1024, num_ctx), 16384), "temperature": 0.2},
    }
    if think is not None and think != "":
        payload["think"] = False if str(think).lower() in ("off", "false", "0") else think
    held, reject = _acquire_qwen_gpu_lease()
    if reject is not None:
        return json.dumps({"ok": False, **reject}, ensure_ascii=False)
    try:
        data = _ollama_post("/api/chat", payload)
        return data.get("message", {}).get("content", "")
    finally:
        if held:
            _release_qwen_gpu_lease()


@mcp.tool()
def qwen_unload(model: str = "") -> str:
    """Unload local Ollama model(s) from VRAM via Izumi Hub (with direct Ollama fallback) and release GPU lease."""
    hub_base = os.environ.get("IZUMI_HUB_URL", "http://127.0.0.1:8700").rstrip("/")
    try:
        headers = {"Content-Type": "application/json", "X-Izumi": "1"}
        token = os.environ.get("IZUMI_TOKEN")
        if token:
            headers["Authorization"] = f"Bearer {token}"
        req = urllib.request.Request(
            f"{hub_base}/api/qwen/unload",
            data=json.dumps({"model": model or None}).encode("utf-8"),
            headers=headers,
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=12.0) as resp:
            hub_res = json.loads(resp.read().decode("utf-8"))
        try:
            rel_req = urllib.request.Request(
                f"{hub_base}/api/gpu/release",
                data=json.dumps({"owner": "qwen"}).encode("utf-8"),
                headers=headers,
                method="POST",
            )
            urllib.request.urlopen(rel_req, timeout=3.0).close()
        except Exception:
            pass
        return json.dumps(hub_res, ensure_ascii=False)
    except Exception:
        pass
    try:
        ps = _ollama_get("/api/ps")
        targets = [model] if model else [m.get("name") for m in ps.get("models", []) if m.get("name")]
        unloaded = []
        for name in targets:
            _ollama_post("/api/generate", {"model": name, "prompt": "", "keep_alive": 0}, timeout=10.0)
            unloaded.append(name)
        return json.dumps({"ok": True, "unloaded": unloaded}, ensure_ascii=False)
    except Exception as exc:
        return json.dumps({"ok": False, "unloaded": [], "error": str(exc)}, ensure_ascii=False)


@mcp.tool()
def qwen_status() -> str:
    """Check local Ollama models installed and currently loaded in VRAM."""
    try:
        tags = _ollama_get("/api/tags")
        ps = _ollama_get("/api/ps")
        installed = [m["name"] for m in tags.get("models", [])]
        running = [
            {
                "name": m.get("name"),
                "size_vram_gb": round(m.get("size_vram", 0) / (1024**3), 2),
                "context_length": m.get("context_length"),
            }
            for m in ps.get("models", [])
        ]
        return json.dumps({"ok": True, "installed": installed, "running_in_vram": running}, ensure_ascii=False, indent=2)
    except Exception as exc:
        return json.dumps({"ok": False, "installed": [], "running_in_vram": [], "error": str(exc)}, ensure_ascii=False)


if __name__ == "__main__":
    mcp.run()
