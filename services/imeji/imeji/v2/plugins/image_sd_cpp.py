"""Persistent Vulkan sd-server (and optional sd-cli fallback) ImageProvider for RX 6600 8GB."""

from __future__ import annotations

import base64
import json
import os
import re
import secrets
import subprocess
import tempfile
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import IO, Literal

from .base import ImageProvider, ImageRequest, ImageResult, ProviderCapabilities


def _terminate_process_tree(proc: subprocess.Popen[bytes] | subprocess.Popen[str]) -> None:
    """Reliably terminate a subprocess tree on both Windows and Linux to free 100% VRAM."""
    if proc.poll() is not None:
        return
    if os.name == "nt":
        subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(proc.pid)],
            capture_output=True,
            check=False,
        )
        try:
            proc.wait(timeout=3.0)
        except subprocess.TimeoutExpired:
            proc.kill()
    else:
        try:
            proc.terminate()
            proc.wait(timeout=3.0)
        except subprocess.TimeoutExpired:
            proc.kill()
            proc.wait(timeout=2.0)


class SDCppVulkanProvider(ImageProvider):
    """Runs stable-diffusion.cpp Vulkan backend (persistent sd-server by default, or cli fallback)."""

    def __init__(
        self,
        *,
        server_binary: Path,
        cli_binary: Path,
        models_dir: Path,
        model_map: dict[str, str],
        model_vram_mb: dict[str, int] | None = None,
        mode: Literal["server", "cli"] = "server",
        loras_dir: Path | None = None,
        log_path: Path | None = None,
        listen_port: int = 8188,
        startup_timeout_sec: float = 60.0,
        request_timeout_sec: float = 120.0,
    ) -> None:
        self._server_bin = server_binary
        self._cli_bin = cli_binary
        self._models_dir = models_dir
        self._model_map = dict(model_map)
        self._model_vram_mb = dict(
            model_vram_mb or {"sd15_fp16": 2600, "sdxl_turbo": 6400, "flux_schnell_q4": 7200}
        )
        self._mode = mode
        self._loras_dir = loras_dir
        self._log_path = log_path
        self._port = listen_port
        self._startup_timeout = startup_timeout_sec
        self._request_timeout = request_timeout_sec
        self._proc: subprocess.Popen[bytes] | None = None
        self._log_fh: IO[bytes] | None = None
        self._loaded_model: str | None = None
        self._cli_ready: bool = False
        self._lock = threading.RLock()

    @property
    def capabilities(self) -> ProviderCapabilities:
        return ProviderCapabilities(
            name="sd_cpp_vulkan",
            media_kind="image",
            runtime="vulkan_subprocess",
            supported_tasks=("icon", "sprite", "pixel_art", "ui_illustration", "concept"),
            vram_estimate_mb=2600,
            ram_estimate_mb=1500,
            uses_gpu=True,
        )

    def estimate_vram_mb(self, model_key: str) -> int:
        return int(self._model_vram_mb.get(model_key, self.capabilities.vram_estimate_mb))

    @property
    def is_loaded(self) -> bool:
        if self._mode == "cli":
            return self._cli_ready
        return self._proc is not None and self._proc.poll() is None

    def _resolve_model_path(self, model_key: str) -> Path:
        if model_key not in self._model_map:
            raise ValueError(f"Unknown model key '{model_key}'. Available: {sorted(self._model_map)}")
        path = self._models_dir / self._model_map[model_key]
        if not path.is_file():
            raise FileNotFoundError(f"Model weights not found: {path}")
        return path

    def load(self, model_key: str = "sd15_fp16") -> None:
        if self._mode == "cli":
            if not self._cli_bin.is_file():
                raise FileNotFoundError(f"sd-cli binary not found: {self._cli_bin}")
            self._resolve_model_path(model_key)
            self._cli_ready = True
            self._loaded_model = model_key
            return

        if self.is_loaded and self._loaded_model == model_key:
            return
        if self.is_loaded:
            self.unload()
        if not self._server_bin.is_file():
            raise FileNotFoundError(
                f"sd-server binary not found: {self._server_bin}. "
                "Download Windows Vulkan release from stable-diffusion.cpp releases."
            )
        model_file = self._resolve_model_path(model_key)

        cmd = [
            str(self._server_bin),
            "--listen-ip", "127.0.0.1",
            "--listen-port", str(self._port),
            "-m", str(model_file),
        ]
        if self._loras_dir and self._loras_dir.is_dir():
            cmd.extend(["--lora-model-dir", str(self._loras_dir)])
        if self.estimate_vram_mb(model_key) >= 5500:
            cmd.append("--vae-tiling")

        out_sink: int | IO[bytes] = subprocess.DEVNULL
        if self._log_path:
            self._log_path.parent.mkdir(parents=True, exist_ok=True)
            self._log_fh = self._log_path.open("ab")
            out_sink = self._log_fh

        creation_flags = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0) if os.name == "nt" else 0
        try:
            self._proc = subprocess.Popen(
                cmd,
                stdout=out_sink,
                stderr=subprocess.STDOUT,
                creationflags=creation_flags,
            )
            self._loaded_model = model_key
            self._wait_ready()
        except Exception:
            self.unload()
            raise

    def _wait_ready(self) -> None:
        deadline = time.monotonic() + self._startup_timeout
        url = f"http://127.0.0.1:{self._port}/"
        while time.monotonic() < deadline:
            if self._proc is None or self._proc.poll() is not None:
                raise RuntimeError("sd-server exited prematurely during startup.")
            try:
                with urllib.request.urlopen(url, timeout=1.5):
                    return
            except urllib.error.HTTPError:
                return  # HTTP server is accepting connections (404 on / means ready)
            except OSError:
                time.sleep(0.25)
        raise TimeoutError(f"sd-server did not become ready within {self._startup_timeout}s")

    def unload(self) -> None:
        self._cli_ready = False
        proc = self._proc
        self._proc = None
        self._loaded_model = None
        if proc is not None:
            _terminate_process_tree(proc)
        if self._log_fh is not None:
            try:
                self._log_fh.close()
            finally:
                self._log_fh = None

    def _require_loras(self, loras: list[dict[str, object]]) -> None:
        """Thiếu file LoRA thì sd.cpp lặng lẽ bỏ qua thẻ <lora:...> và vẽ ra người lạ: báo lỗi ngay."""
        if not loras or self._loras_dir is None:
            return
        missing = [str(item.get("name")) for item in loras
                   if not (self._loras_dir / f"{item.get('name')}.safetensors").is_file()]
        if missing:
            raise FileNotFoundError(
                f"LoRA chưa có trong {self._loras_dir}: {', '.join(missing)} (.safetensors). "
                "Tải từ Drive theo services/imeji/README.md, mục \"LoRA nhân vật\"."
            )

    @staticmethod
    def _append_loras(prompt: str, loras: list[dict[str, object]]) -> str:
        if not loras:
            return prompt
        tags: list[str] = []
        for item in loras:
            raw_name = str(item.get("name") or "").strip()
            safe_name = re.sub(r"[^a-zA-Z0-9._-]", "", raw_name)
            if safe_name:
                tags.append(f"<lora:{safe_name}:{float(item.get('weight', 1.0)):.2f}>")
        return f"{prompt} {' '.join(tags)}".strip() if tags else prompt

    @staticmethod
    def build_server_payload(req: ImageRequest, prompt_with_loras: str, seed: int) -> dict[str, object]:
        """Build OpenAI-compatible sd-server /v1/images/generations payload with <sd_cpp_extra_args>."""
        sanitized_prompt = re.sub(r"</?sd_cpp_extra_args>", "", prompt_with_loras, flags=re.IGNORECASE).strip()
        extra_args: dict[str, object] = {
            "seed": seed,
            "sample_params": {
                "sample_steps": req.steps,
                "guidance": {"txt_cfg": req.cfg_scale},
            },
        }
        if req.negative_prompt:
            extra_args["negative_prompt"] = req.negative_prompt
        extra_json = json.dumps(extra_args, ensure_ascii=False, separators=(",", ":"))
        full_prompt = f"{sanitized_prompt} <sd_cpp_extra_args>{extra_json}</sd_cpp_extra_args>"
        return {
            "prompt": full_prompt,
            "size": f"{req.width}x{req.height}",
            "n": 1,
            "response_format": "b64_json",
        }

    def generate(self, req: ImageRequest) -> ImageResult:
        with self._lock:
            seed = req.seed if req.seed >= 0 else secrets.randbelow(2**31 - 1)
            self._require_loras(req.loras)
            prompt_with_loras = self._append_loras(req.prompt, req.loras)

            if self._mode == "cli":
                return self._generate_cli(req, prompt_with_loras, seed)
            return self._generate_server(req, prompt_with_loras, seed)

    def _generate_server(self, req: ImageRequest, prompt: str, seed: int) -> ImageResult:
        self.load(req.model)
        payload = self.build_server_payload(req, prompt, seed)
        http_req = urllib.request.Request(
            f"http://127.0.0.1:{self._port}/v1/images/generations",
            data=json.dumps(payload, ensure_ascii=False).encode("utf-8"),
            method="POST",
            headers={"Content-Type": "application/json"},
        )
        try:
            with urllib.request.urlopen(http_req, timeout=self._request_timeout) as resp:
                data = json.loads(resp.read().decode("utf-8"))
        except (TimeoutError, urllib.error.URLError, OSError) as exc:
            self.unload()
            raise TimeoutError(f"sd-server request failed: {exc}") from exc

        items = data.get("data") or []
        if not items or "b64_json" not in items[0]:
            raise RuntimeError(f"sd-server returned invalid payload: {str(data)[:300]}")
        return ImageResult(
            image_bytes=base64.b64decode(items[0]["b64_json"]),
            width=req.width,
            height=req.height,
            seed_used=seed,
            provider_meta={"backend": "sd-server-vulkan", "model": req.model},
        )

    def _generate_cli(self, req: ImageRequest, prompt: str, seed: int) -> ImageResult:
        self.load(req.model)
        model_file = self._resolve_model_path(req.model)
        with tempfile.TemporaryDirectory(prefix="imeji_sdcli_", ignore_cleanup_errors=True) as tmp:
            out_png = Path(tmp) / "out.png"
            cmd = [
                str(self._cli_bin),
                "-m", str(model_file),
                "-p", prompt,
                "-n", req.negative_prompt,
                "-W", str(req.width),
                "-H", str(req.height),
                "--steps", str(req.steps),
                "--cfg-scale", str(req.cfg_scale),
                "-s", str(seed),
                "--sampling-method", "euler_a",
                "-o", str(out_png),
            ]
            if self._loras_dir and self._loras_dir.is_dir():
                cmd.extend(["--lora-model-dir", str(self._loras_dir)])
            proc = subprocess.run(
                cmd,
                capture_output=True,
                text=True,
                timeout=self._request_timeout,
                check=False,
            )
            if proc.returncode != 0 or not out_png.is_file():
                raise RuntimeError(f"sd-cli failed ({proc.returncode}): {proc.stderr[-500:]}")
            return ImageResult(
                image_bytes=out_png.read_bytes(),
                width=req.width,
                height=req.height,
                seed_used=seed,
                provider_meta={"backend": "sd-cli-vulkan", "model": req.model},
            )
