"""Local Stable Diffusion WebUI (DirectML) backend for 0-VND lesson illustrations."""

from __future__ import annotations

import base64
import json
import os
import sqlite3
import subprocess
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

from .cache import resolve_asset_0vnd
from .config import BASE_DIR
from .embeddings import compute_text_embedding
from .generator import GeneratorError, _build_prompt, ingest_generated_image, validate_style_preset
from .postprocess import upscale_with_realesrgan

SD_WEBUI_DIR = Path(os.environ.get("SD_WEBUI_DIR", r"D:\StableDiffusion\stable-diffusion-webui-directml"))
SD_WEBUI_URL = os.environ.get("SD_WEBUI_URL", "http://127.0.0.1:7860").rstrip("/")

_SD_SIZE_MAP: dict[str, tuple[int, int]] = {
    "16:9": (768, 448),
    "1:1": (512, 512),
    "4:3": (704, 512),
    "3:4": (512, 704),
}

_MANAGED_PROC: subprocess.Popen[bytes] | None = None


def _pid_file(base_dir: Path = BASE_DIR) -> Path:
    return base_dir / ".sd_webui.pid"


def _sd_http_json(
    method: str,
    path: str,
    body: dict[str, Any] | None = None,
    *,
    timeout: float = 120.0,
) -> Any:
    url = f"{SD_WEBUI_URL}{path}"
    data = json.dumps(body, ensure_ascii=False).encode("utf-8") if body is not None else None
    req = urllib.request.Request(
        url,
        data=data,
        method=method,
        headers={"Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", "replace")[:400]
        raise GeneratorError(
            f"SD WebUI {method} {path} -> HTTP {exc.code}: {detail}",
            error_code="SD_WEBUI_HTTP_ERROR",
            status_code=502,
        ) from exc
    except (urllib.error.URLError, OSError) as exc:
        raise GeneratorError(
            f"Cannot reach SD WebUI at {url}: {exc}",
            error_code="SD_WEBUI_NOT_RUNNING",
            status_code=503,
        ) from exc


def sd_status(*, base_dir: Path = BASE_DIR) -> dict[str, Any]:
    """Return live status of local SD WebUI API without starting it."""
    pid_path = _pid_file(base_dir)
    managed_pid: int | None = None
    if pid_path.exists():
        try:
            managed_pid = int(pid_path.read_text(encoding="utf-8").strip())
        except ValueError:
            managed_pid = None

    try:
        models = _sd_http_json("GET", "/sdapi/v1/sd-models", timeout=2.5)
        opts = _sd_http_json("GET", "/sdapi/v1/options", timeout=2.5)
        return {
            "running": True,
            "url": SD_WEBUI_URL,
            "webui_dir": str(SD_WEBUI_DIR),
            "managed_pid": managed_pid,
            "current_checkpoint": opts.get("sd_model_checkpoint"),
            "models_count": len(models) if isinstance(models, list) else 0,
        }
    except GeneratorError:
        return {
            "running": False,
            "url": SD_WEBUI_URL,
            "webui_dir": str(SD_WEBUI_DIR),
            "managed_pid": managed_pid,
            "current_checkpoint": None,
            "models_count": 0,
        }


def start_sd_webui(*, timeout_s: int = 180, base_dir: Path = BASE_DIR) -> dict[str, Any]:
    """Start SD WebUI headless API (--medvram --api --nowebui) and wait until ready."""
    global _MANAGED_PROC

    cur = sd_status(base_dir=base_dir)
    if cur["running"]:
        return {"started": False, "already_running": True, **cur}

    py_exe = SD_WEBUI_DIR / "venv" / "Scripts" / "python.exe"
    launch_py = SD_WEBUI_DIR / "launch.py"
    if not py_exe.exists() or not launch_py.exists():
        raise GeneratorError(
            f"SD WebUI not found at {SD_WEBUI_DIR}",
            error_code="SD_WEBUI_MISSING",
            status_code=500,
        )

    from urllib.parse import urlparse

    parsed_url = urlparse(SD_WEBUI_URL)
    sd_port = str(parsed_url.port or 7860)

    log_path = base_dir / ".sd_webui.log"
    log_file = log_path.open("wb")
    creation_flags = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0) | getattr(subprocess, "DETACHED_PROCESS", 0)
    cmd = [
        str(py_exe),
        str(launch_py),
        "--medvram",
        "--api",
        "--nowebui",
        "--port",
        sd_port,
        "--skip-python-version-check",
        "--skip-torch-cuda-test",
    ]
    try:
        proc = subprocess.Popen(
            cmd,
            cwd=str(SD_WEBUI_DIR),
            stdout=log_file,
            stderr=subprocess.STDOUT,
            creationflags=creation_flags,
        )
    except Exception:
        log_file.close()
        raise
    _MANAGED_PROC = proc
    _pid_file(base_dir).write_text(str(proc.pid), encoding="utf-8")

    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if proc.poll() is not None:
            log_file.close()
            tail = log_path.read_text(encoding="utf-8", errors="replace")[-1200:]
            raise GeneratorError(
                f"SD WebUI exited prematurely (code {proc.returncode}): {tail}",
                error_code="SD_WEBUI_CRASHED",
                status_code=500,
            )
        st = sd_status(base_dir=base_dir)
        if st["running"]:
            log_file.close()
            return {"started": True, "already_running": False, **st}
        time.sleep(2.0)

    log_file.close()
    raise GeneratorError(
        f"SD WebUI did not become ready within {timeout_s}s (see {log_path})",
        error_code="SD_WEBUI_TIMEOUT",
        status_code=504,
    )


def stop_sd_webui(*, base_dir: Path = BASE_DIR) -> dict[str, Any]:
    """Stop the managed SD WebUI process tree to free VRAM/RAM."""
    global _MANAGED_PROC

    killed_pids: list[int] = []
    pid_path = _pid_file(base_dir)
    pid_candidates: list[int] = []

    if _MANAGED_PROC is not None and _MANAGED_PROC.poll() is None:
        pid_candidates.append(_MANAGED_PROC.pid)
    if pid_path.exists():
        try:
            pid_val = int(pid_path.read_text(encoding="utf-8").strip())
            if pid_val not in pid_candidates:
                pid_candidates.append(pid_val)
        except ValueError:
            pass

    for pid in pid_candidates:
        if os.name == "nt":
            subprocess.run(
                ["taskkill", "/F", "/T", "/PID", str(pid)],
                capture_output=True,
                check=False,
            )
        else:
            try:
                os.kill(pid, 15)
            except OSError:
                pass
        killed_pids.append(pid)

    if pid_path.exists():
        pid_path.unlink(missing_ok=True)
    _MANAGED_PROC = None

    return {"stopped": True, "killed_pids": killed_pids, "running": sd_status(base_dir=base_dir)["running"]}


def _ensure_checkpoint(target_ckpt: str) -> None:
    if not target_ckpt:
        return
    opts = _sd_http_json("GET", "/sdapi/v1/options", timeout=5.0)
    current = str(opts.get("sd_model_checkpoint") or "")
    if target_ckpt.lower() in current.lower():
        return
    _sd_http_json("POST", "/sdapi/v1/options", {"sd_model_checkpoint": target_ckpt}, timeout=120.0)


def generate_sd_image(
    conn: sqlite3.Connection,
    item: dict[str, Any],
    *,
    auto_start: bool = False,
    auto_stop: bool = False,
    hires_scale: float = 1.0,
    qc_status: str = "approved",
    base_dir: Path = BASE_DIR,
) -> dict[str, Any]:
    """Resolve 0-VND cache first; on miss, generate via local SD WebUI (0 VND) and register asset."""
    style_preset = str(item.get("style_preset") or "irasutoya_sd15_v1")
    style_cfg = validate_style_preset(style_preset)
    aspect_ratio = str(item.get("aspect_ratio") or style_cfg.get("default_aspect_ratio", "16:9"))
    concept_id = str(item["concept_id"])
    variant_key = str(item.get("variant_key") or "default")

    prompt_hint = str(item.get("prompt_hint") or "")
    q_vec, _ = compute_text_embedding(f"{concept_id} {prompt_hint}".strip())
    resolved = resolve_asset_0vnd(
        conn,
        concept_id=concept_id,
        style_preset=style_preset,
        aspect_ratio=aspect_ratio,
        variant_key=variant_key,
        query_embedding=q_vec,
        allow_smart_crop=bool(item.get("allow_smart_crop", True)),
        base_dir=base_dir,
    )
    if resolved is not None and resolved.get("asset"):
        asset = resolved["asset"]
        rel = str(asset.get("webp_relpath") or asset.get("png_relpath") or "")
        opencut_src = rel.removeprefix("assets/") if rel.startswith("assets/") else rel
        return {
            "cache_hit": True,
            "resolution_step": resolved.get("match_type") or resolved.get("step"),
            "cost_vnd": 0,
            "asset_id": asset["asset_id"],
            "png_relpath": asset.get("png_relpath"),
            "webp_relpath": asset.get("webp_relpath"),
            "opencut_src": opencut_src,
            "asset": asset,
        }

    st = sd_status(base_dir=base_dir)
    if not st["running"]:
        if auto_start:
            start_sd_webui(base_dir=base_dir)
        else:
            raise GeneratorError(
                "SD WebUI is not running. Confirm to start it (auto_start=True or POST /v1/sd/start).",
                error_code="SD_WEBUI_NOT_RUNNING",
                status_code=503,
            )

    try:
        target_ckpt = str(item.get("sd_checkpoint") or style_cfg.get("sd_checkpoint") or "")
        _ensure_checkpoint(target_ckpt)

        prompt, neg_prompt = _build_prompt(item, style_cfg)
        width, height = _SD_SIZE_MAP.get(aspect_ratio, (768, 448))
        payload: dict[str, Any] = {
            "prompt": prompt,
            "negative_prompt": neg_prompt,
            "steps": int(item.get("steps") or style_cfg.get("sd_steps", 22)),
            "cfg_scale": float(item.get("cfg_scale") or style_cfg.get("sd_cfg_scale", 7.0)),
            "sampler_name": str(item.get("sampler_name") or style_cfg.get("sd_sampler", "Euler a")),
            "width": width,
            "height": height,
            "seed": int(item.get("seed", -1)),
            "batch_size": 1,
        }
        if hires_scale > 1.0:
            payload.update(
                {
                    "enable_hr": True,
                    "hr_scale": float(hires_scale),
                    "hr_upscaler": "ESRGAN_4x",
                    "hr_second_pass_steps": 10,
                    "denoising_strength": 0.45,
                }
            )

        resp = _sd_http_json("POST", "/sdapi/v1/txt2img", payload, timeout=600.0)
        images = resp.get("images") or []
        if not images:
            raise GeneratorError("SD WebUI returned no images.", error_code="SD_EMPTY_OUTPUT", status_code=502)

        img_b64 = str(images[0]).split(",", 1)[-1]
        img_bytes = base64.b64decode(img_b64)

        upscale_scale = int(item.get("upscale_scale") or style_cfg.get("upscale_scale", 1))
        upscale_model = str(item.get("upscale_model") or style_cfg.get("upscale_model", "realesr-animevideov3"))
        if upscale_scale > 1:
            img_bytes = upscale_with_realesrgan(
                img_bytes,
                scale=upscale_scale,
                model_name=upscale_model,
                base_dir=base_dir,
            )

        ingested = ingest_generated_image(
            conn,
            item={**item, "style_preset": style_preset, "aspect_ratio": aspect_ratio, "variant_key": variant_key},
            image_bytes=img_bytes,
            derivation_method="manual_import",
            prompt_used=prompt,
            negative_prompt=neg_prompt or None,
            qc_status=qc_status,
            base_dir=base_dir,
        )
        rel = str(ingested.get("webp_relpath") or ingested.get("png_relpath") or "")
        opencut_src = rel.removeprefix("assets/") if rel.startswith("assets/") else rel
        return {
            "cache_hit": False,
            "cost_vnd": 0,
            "backend": "local_sd",
            "checkpoint": target_ckpt,
            "upscale_scale": upscale_scale,
            "opencut_src": opencut_src,
            **ingested,
        }
    finally:
        if auto_stop:
            stop_sd_webui(base_dir=base_dir)
