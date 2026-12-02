#!/usr/bin/env python3
"""Client & Pipeline Bridge for IMEJI v2 Headless Local Asset Engine (port 8002).

Provides 0-VND local generation on RX 6600 (Vulkan SD + DSP/AudioLDM2):
  - Images (`POST /image/generate`) -> exposed to Remotion via `imeji-images/...` junction.
  - SFX (`POST /audio/sfx`) -> exposed via disk path & `imeji-audio/...` junction.
  (BGM is NOT generated here: official BGM uses Google Lyria tracks in `assets/audio/bgm/lyria_*.mp3`.)

Since P4 (izumi-studio) every call goes through the Izumi command catalog (`izumi_client.call("imeji_v2.<cmd>")`):
Izumi starts IMEJI v2 with the right Python and environment when it is off, and a new endpoint in IMEJI v2 is a new
command without changes here. Without the Izumi hub (standalone checkout) the old direct HTTP path is used.
"""
from __future__ import annotations

import json
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any


class ImejiV2Error(RuntimeError):
    pass


try:  # scripts/ on sys.path (python scripts/x.py) or the repo root (from scripts import ...)
    import izumi_client as _izumi  # type: ignore
except ImportError:  # pragma: no cover
    from scripts import izumi_client as _izumi  # type: ignore

# Paths follow the machine layout from the Izumi registry (merged repo: services/imeji); env vars still win.
IMEJI_V2_URL = (_izumi.env("IMEJI_V2_URL") or "http://127.0.0.1:8002").rstrip("/")
IMEJI_ROOT = Path(_izumi.env("IMEJI_ROOT") or Path(__file__).resolve().parents[3] / "services" / "imeji")
IMEJI_ASSETS_DIR = IMEJI_ROOT / "assets"
IMEJI_V2_VBS = IMEJI_ROOT / "deploy" / "imeji_v2_bg.vbs"
IMEJI_V2_PS1 = IMEJI_ROOT / "deploy" / "run_imeji_v2.ps1"

# (method, path prefix) -> Izumi command; path params are passed as named arguments.
_COMMANDS: list[tuple[str, str, str, tuple[str, ...]]] = [
    ("GET", "/system/health", "imeji_v2.system_health", ()),
    ("POST", "/system/unload", "imeji_v2.system_unload", ()),
    ("GET", "/jobs/", "imeji_v2.get_job_status", ("job_id",)),
    ("POST", "/image/generate", "imeji_v2.generate_image", ()),
    ("POST", "/audio/sfx", "imeji_v2.generate_sfx", ()),
    ("GET", "/image/", "imeji_v2.get_image", ("asset_id",)),
    ("GET", "/audio/", "imeji_v2.get_audio", ("asset_id",)),
]


def _via_izumi(method: str, url: str, body: dict[str, Any] | None, timeout: float) -> Any:
    """Map an old-style request onto a catalog command. Returns NotImplemented when there is no hub or no mapping."""
    if not _izumi.available():
        return NotImplemented
    path, _, query = url[len(IMEJI_V2_URL):].partition("?")
    for m, prefix, name, params in _COMMANDS:
        if m != method or not (path == prefix or (prefix.endswith("/") and path.startswith(prefix))):
            continue
        args: dict[str, Any] = dict(body or {})
        if params:
            args[params[0]] = urllib.parse.unquote(path[len(prefix):])
        for kv in filter(None, query.split("&")):
            k, _, v = kv.partition("=")
            args[k] = {"true": True, "false": False}.get(v, urllib.parse.unquote(v))
        try:
            return _izumi.call(name, args, timeout=timeout)
        except _izumi.IzumiError as exc:
            raise ImejiV2Error(str(exc)) from exc
    return NotImplemented


def _http_json(method: str, url: str, body: dict[str, Any] | None = None, timeout: float = 30.0) -> dict[str, Any]:
    res = _via_izumi(method, url, body, timeout)
    if res is not NotImplemented:
        return res
    data = json.dumps(body).encode("utf-8") if body is not None else None
    req = urllib.request.Request(
        url,
        data=data,
        method=method,
        headers={"Content-Type": "application/json"} if data is not None else {},
    )
    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode("utf-8", "replace")[:500]
        raise ImejiV2Error(f"{method} {url} -> HTTP {exc.code}: {detail}") from exc
    except (urllib.error.URLError, OSError) as exc:
        raise ImejiV2Error(f"cannot reach {url}: {exc}") from exc


def health(timeout: float = 2.5) -> dict[str, Any]:
    return _http_json("GET", f"{IMEJI_V2_URL}/system/health", timeout=timeout)


def is_running() -> bool:
    try:
        data = health(timeout=2.0)
        return data.get("status") == "ok"
    except ImejiV2Error:
        return False


def ensure_running(timeout_s: float = 25.0) -> bool:
    """Start IMEJI v2 server hidden on port 8002 if not already listening.

    With the Izumi hub, calls start the service themselves (`izumi_client.call`), so this only reports."""
    if is_running():
        return True
    if _izumi.available():
        try:
            _izumi.call("imeji_v2.system_health", {}, timeout=timeout_s)
            return True
        except _izumi.IzumiError:
            return False

    creation_flags = getattr(subprocess, "CREATE_NO_WINDOW", 0) | getattr(subprocess, "DETACHED_PROCESS", 0)
    if IMEJI_V2_VBS.exists():
        subprocess.Popen(
            ["wscript.exe", str(IMEJI_V2_VBS)],
            cwd=str(IMEJI_ROOT),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            creationflags=creation_flags,
        )
    elif IMEJI_V2_PS1.exists():
        subprocess.Popen(
            ["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-File", str(IMEJI_V2_PS1)],
            cwd=str(IMEJI_ROOT),
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
            creationflags=creation_flags,
        )
    else:
        return False

    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        if is_running():
            return True
        time.sleep(0.5)
    return False


def unload_vram() -> dict[str, Any] | None:
    """Release active GPU provider VRAM on IMEJI v2."""
    try:
        return _http_json("POST", f"{IMEJI_V2_URL}/system/unload", {}, timeout=15.0)
    except ImejiV2Error:
        return None


def _poll_job(job_id: str, timeout_s: float = 180.0, poll_interval: float = 0.6) -> dict[str, Any]:
    deadline = time.monotonic() + timeout_s
    while time.monotonic() < deadline:
        job = _http_json("GET", f"{IMEJI_V2_URL}/jobs/{job_id}", timeout=10.0)
        status = job.get("status")
        if status == "completed":
            return job
        if status == "failed":
            raise ImejiV2Error(f"IMEJI v2 job '{job_id}' failed: {job.get('error_message')}")
        time.sleep(poll_interval)
    raise ImejiV2Error(f"IMEJI v2 job '{job_id}' timed out after {timeout_s}s")


def _asset_paths(media_kind: str, asset_id: str) -> dict[str, Any]:
    meta = _http_json("GET", f"{IMEJI_V2_URL}/{media_kind}/{asset_id}?meta=true", timeout=10.0)
    rel = str(meta.get("file_relpath") or "").replace("\\", "/")
    disk_path = IMEJI_ASSETS_DIR / rel if rel else None
    remotion_src = ""
    if rel.startswith("images/"):
        remotion_src = "imeji-images/" + rel[len("images/"):]
    elif rel.startswith("audio/"):
        remotion_src = "imeji-audio/" + rel[len("audio/"):]
    return {
        "asset_id": asset_id,
        "file_relpath": rel,
        "disk_path": str(disk_path) if disk_path else "",
        "remotion_src": remotion_src,
        "meta": meta,
    }


def generate_image(
    prompt: str,
    *,
    style_preset: str = "ui_flat",
    width: int | None = None,
    height: int | None = None,
    negative_prompt: str = "",
    transparent_bg: bool | None = None,
    bg_mode: str | None = None,
    seed: int = 42,
    tags: list[str] | None = None,
    use_cache: bool = True,
    semantic_reuse: bool = True,
    wait_timeout_sec: float = 120.0,
) -> dict[str, Any]:
    """Generate or cache-resolve an image via IMEJI v2 `/image/generate`."""
    if not ensure_running():
        raise ImejiV2Error(f"IMEJI v2 server is offline at {IMEJI_V2_URL}")
    payload: dict[str, Any] = {
        "prompt": prompt,
        "negative_prompt": negative_prompt,
        "style_preset": style_preset,
        "seed": seed,
        "tags": tags or ["opencut"],
        "use_cache": use_cache,
        "semantic_reuse": semantic_reuse,
        "wait": True,
        "wait_timeout_sec": min(wait_timeout_sec, 300.0),
    }
    if width is not None:
        payload["width"] = int(width)
    if height is not None:
        payload["height"] = int(height)
    if transparent_bg is not None:
        payload["transparent_bg"] = bool(transparent_bg)
    if bg_mode is not None:
        payload["bg_mode"] = str(bg_mode)

    res = _http_json("POST", f"{IMEJI_V2_URL}/image/generate", payload, timeout=wait_timeout_sec + 15.0)
    if res.get("status") != "completed":
        job_id = res.get("job_id")
        if not job_id:
            raise ImejiV2Error(f"Unexpected /image/generate response: {res}")
        job = _poll_job(str(job_id), timeout_s=wait_timeout_sec)
        asset_id = str(job["asset_id"])
    else:
        asset_id = str(res["asset_id"])

    info = _asset_paths("image", asset_id)
    info["cache_hit"] = bool(res.get("cache_hit", False))
    info["provider"] = res.get("provider")
    return info


def generate_sfx(
    prompt: str,
    *,
    category: str = "game_fx",
    style_preset: str | None = None,
    duration_sec: float | None = None,
    seed: int = 42,
    tags: list[str] | None = None,
    use_cache: bool = True,
    semantic_reuse: bool = True,
    wait_timeout_sec: float = 90.0,
) -> dict[str, Any]:
    """Generate or cache-resolve an SFX clip via IMEJI v2 `/audio/sfx`."""
    if not ensure_running():
        raise ImejiV2Error(f"IMEJI v2 server is offline at {IMEJI_V2_URL}")
    payload: dict[str, Any] = {
        "prompt": prompt,
        "category": category,
        "seed": seed,
        "tags": tags or ["opencut", "sfx"],
        "use_cache": use_cache,
        "semantic_reuse": semantic_reuse,
        "wait": True,
        "wait_timeout_sec": min(wait_timeout_sec, 300.0),
    }
    if style_preset:
        payload["style_preset"] = style_preset
    if duration_sec is not None:
        payload["duration_sec"] = float(duration_sec)

    res = _http_json("POST", f"{IMEJI_V2_URL}/audio/sfx", payload, timeout=wait_timeout_sec + 15.0)
    if res.get("status") != "completed":
        job_id = res.get("job_id")
        if not job_id:
            raise ImejiV2Error(f"Unexpected /audio/sfx response: {res}")
        job = _poll_job(str(job_id), timeout_s=wait_timeout_sec)
        asset_id = str(job["asset_id"])
    else:
        asset_id = str(res["asset_id"])

    info = _asset_paths("audio", asset_id)
    info["cache_hit"] = bool(res.get("cache_hit", False))
    info["provider"] = res.get("provider")
    return info


def generate_music(
    prompt: str,
    *,
    style_preset: str = "bgm_ambient",
    duration_sec: float = 15.0,
    bpm: int | None = None,
    lyrics: str = "[Instrumental]",
    seed: int = 42,
    tags: list[str] | None = None,
    use_cache: bool = True,
    semantic_reuse: bool = True,
    wait_timeout_sec: float = 180.0,
) -> dict[str, Any]:
    """Disabled by policy: official BGM uses Google Lyria; IMEJI v2 is SFX-only."""
    raise ImejiV2Error(
        "BGM generation via IMEJI v2 is disabled: official BGM uses Google Lyria "
        "(assets/audio/bgm/lyria_*.mp3). Use IMEJI v2 only for images and SFX."
    )


def resolve_storyboard_assets(
    lesson_dir: Path,
    *,
    dry_run: bool = False,
    unload: bool = True,
) -> dict[str, Any]:
    """Generate all image & SFX requests declared in `<lesson_dir>/storyboard.json`.

    Official BGM uses Google Lyria (`assets/audio/bgm/lyria_*.mp3`), so `bgm` is never
    generated via IMEJI v2. Writes `<lesson_dir>/build/imeji_assets.json` mapping
    scene/request keys to generated `disk_path` and Remotion `remotion_src`.
    """
    sb_path = lesson_dir / "storyboard.json"
    if not sb_path.exists():
        raise ImejiV2Error(f"storyboard.json not found in {lesson_dir}")

    sb = json.loads(sb_path.read_text(encoding="utf-8"))
    lesson_id = str(sb.get("lesson_id") or lesson_dir.name)
    out_manifest: dict[str, Any] = {
        "lesson_id": lesson_id,
        "bgm": None,
        "images": {},
        "sfx": {},
    }

    has_requests = False

    # 1. Scene-level images & SFX (BGM uses official Google Lyria tracks, not IMEJI v2)
    for sc in sb.get("scenes") or []:
        sid = str(sc.get("scene_id") or "")
        img_reqs: list[dict[str, Any]] = []
        if sc.get("image_prompt"):
            p = sc["image_prompt"]
            img_reqs.append(p if isinstance(p, dict) else {"prompt": str(p)})
        for item in sc.get("image_prompts") or []:
            img_reqs.append(item if isinstance(item, dict) else {"prompt": str(item)})

        if img_reqs:
            has_requests = True
            sc_imgs: list[dict[str, Any]] = []
            for idx, req in enumerate(img_reqs):
                if dry_run:
                    sc_imgs.append({"dry_run": True, "request": req})
                else:
                    res = generate_image(
                        str(req["prompt"]),
                        style_preset=str(req.get("style_preset") or "ui_flat"),
                        width=req.get("width"),
                        height=req.get("height"),
                        negative_prompt=str(req.get("negative_prompt") or ""),
                        seed=int(req.get("seed", 42 + idx)),
                        tags=[lesson_id, sid],
                    )
                    sc_imgs.append({
                        "asset_id": res["asset_id"],
                        "disk_path": res["disk_path"],
                        "remotion_src": res["remotion_src"],
                        "caption": req.get("caption", ""),
                        "cache_hit": res["cache_hit"],
                        "prompt": req["prompt"],
                    })
            out_manifest["images"][sid] = sc_imgs

        sfx_reqs = sc.get("sfx_prompts") or []
        if sfx_reqs:
            has_requests = True
            sc_sfx: list[dict[str, Any]] = []
            for idx, req in enumerate(sfx_reqs):
                r = req if isinstance(req, dict) else {"prompt": str(req)}
                if dry_run:
                    sc_sfx.append({"dry_run": True, "request": r})
                else:
                    res = generate_sfx(
                        str(r["prompt"]),
                        category=str(r.get("category") or "game_fx"),
                        style_preset=r.get("style_preset"),
                        duration_sec=r.get("duration_sec"),
                        seed=int(r.get("seed", 42 + idx)),
                        tags=[lesson_id, sid, "sfx"],
                    )
                    sc_sfx.append({
                        "key": r.get("key") or f"{sid}_sfx_{idx}",
                        "asset_id": res["asset_id"],
                        "disk_path": res["disk_path"],
                        "remotion_src": res["remotion_src"],
                        "cache_hit": res["cache_hit"],
                        "prompt": r["prompt"],
                    })
            out_manifest["sfx"][sid] = sc_sfx

    build_dir = lesson_dir / "build"
    build_dir.mkdir(parents=True, exist_ok=True)
    manifest_path = build_dir / "imeji_assets.json"
    manifest_path.write_text(json.dumps(out_manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")

    if has_requests and not dry_run and unload:
        unload_vram()

    return {"manifest_path": str(manifest_path), "has_requests": has_requests, "manifest": out_manifest}


def resolve_visuals_assets(
    visuals_path: Path,
    *,
    dry_run: bool = False,
    unload: bool = True,
) -> dict[str, Any] | None:
    """Resolve `image_prompt` entries inside an existing `visuals.json` via IMEJI v2."""
    if not visuals_path.exists():
        return None
    data = json.loads(visuals_path.read_text(encoding="utf-8"))
    scenes = data.get("scenes") or []
    generated = 0

    for sc in scenes:
        if not isinstance(sc, dict):
            continue
        # Case A: scene-level image_prompt without image
        if sc.get("image_prompt") and not sc.get("image"):
            if not dry_run:
                res = generate_image(
                    str(sc["image_prompt"]),
                    style_preset=str(sc.get("style_preset") or "ui_flat"),
                    seed=int(sc.get("seed", 42)),
                    tags=["opencut", "visuals"],
                )
                if res["remotion_src"]:
                    sc["image"] = res["remotion_src"]
                    generated += 1
        # Case B: template="image" with images=[{prompt: "...", src: ""}]
        for im in sc.get("images") or []:
            if isinstance(im, dict) and im.get("prompt") and not im.get("src"):
                if not dry_run:
                    res = generate_image(
                        str(im["prompt"]),
                        style_preset=str(im.get("style_preset") or sc.get("style_preset") or "ui_flat"),
                        seed=int(im.get("seed", 42)),
                        tags=["opencut", "image_scene"],
                    )
                    if res["remotion_src"]:
                        im["src"] = res["remotion_src"]
                        generated += 1

    if generated > 0 and not dry_run:
        visuals_path.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        if unload:
            unload_vram()
    return {"generated": generated}
