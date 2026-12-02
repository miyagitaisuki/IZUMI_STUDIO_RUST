"""Persistent Vulkan acestep.cpp (ACE-Step 1.5 GGML) AudioProvider for 48kHz stereo BGM loops."""

from __future__ import annotations

import email.parser
import email.policy
import io
import json
import math
import os
import secrets
import subprocess
import threading
import time
import urllib.error
import urllib.request
import wave
from pathlib import Path
from typing import IO, Any

from .base import AudioProvider, AudioRequest, AudioResult, ProviderCapabilities
from .image_sd_cpp import _terminate_process_tree


def _ensure_gguf_name(name: str) -> str:
    clean = (name or "").strip()
    if not clean:
        return ""
    return clean if clean.lower().endswith(".gguf") else f"{clean}.gguf"


def extract_wav_from_multipart(content_type: str, body: bytes) -> bytes:
    """Extract PCM WAV payload from ace-server /job?result=1 (multipart/mixed or direct audio/wav)."""
    ct_lower = content_type.lower()
    if ct_lower.startswith("audio/wav") or ct_lower.startswith("audio/x-wav") or body.startswith(b"RIFF"):
        return body

    if "multipart/" in ct_lower:
        raw_mime = f"Content-Type: {content_type}\r\nMIME-Version: 1.0\r\n\r\n".encode("ascii") + body
        msg = email.parser.BytesParser(policy=email.policy.default).parsebytes(raw_mime)
        for part in msg.walk():
            if part.get_content_maintype() == "multipart":
                continue
            part_ct = part.get_content_type().lower()
            payload = part.get_payload(decode=True)
            if not isinstance(payload, (bytes, bytearray)):
                continue
            if part_ct in ("audio/wav", "audio/x-wav", "audio/wave") or bytes(payload).startswith(b"RIFF"):
                return bytes(payload)

    raise RuntimeError(f"ace-server /synth returned no WAV part (Content-Type={content_type!r}, bytes={len(body)})")


class AceStepVulkanProvider(AudioProvider):
    """Runs acestep.cpp ace-server (GGML Vulkan) for 48kHz stereo local music generation."""

    def __init__(
        self,
        *,
        server_binary: Path,
        models_dir: Path,
        adapters_dir: Path | None = None,
        device: str = "Vulkan0",
        listen_port: int = 8189,
        keep_loaded: bool = False,
        vae_chunk: int = 1024,
        vae_overlap: int = 64,
        lm_model: str = "acestep-5Hz-lm-1.7B-Q8_0",
        synth_model: str = "acestep-v15-turbo-Q8_0",
        use_cot_caption: bool = False,
        inference_steps: int = 8,
        guidance_scale: float = 1.0,
        shift: float = 3.0,
        vram_estimate_mb: int = 3600,
        log_path: Path | None = None,
        startup_timeout_sec: float = 60.0,
        request_timeout_sec: float = 180.0,
    ) -> None:
        self._server_bin = server_binary
        self._models_dir = models_dir
        self._adapters_dir = adapters_dir
        self._device = device
        self._port = listen_port
        self._keep_loaded = keep_loaded
        self._vae_chunk = vae_chunk
        self._vae_overlap = vae_overlap
        self._lm_model = _ensure_gguf_name(lm_model)
        self._synth_model = _ensure_gguf_name(synth_model)
        self._model_id = self._synth_model or "acestep-v15-turbo-Q8_0.gguf"
        self._use_cot_caption = use_cot_caption
        self._inference_steps = inference_steps
        self._guidance_scale = guidance_scale
        self._shift = shift
        self._vram_estimate_mb = vram_estimate_mb
        self._log_path = log_path
        self._startup_timeout = startup_timeout_sec
        self._request_timeout = request_timeout_sec

        self._proc: subprocess.Popen[bytes] | None = None
        self._log_fh: IO[bytes] | None = None
        self._lock = threading.RLock()

    @property
    def capabilities(self) -> ProviderCapabilities:
        return ProviderCapabilities(
            name="acestep_vulkan",
            media_kind="audio",
            runtime="vulkan_subprocess",
            supported_tasks=("music",),
            vram_estimate_mb=self._vram_estimate_mb,
            ram_estimate_mb=3200,
            uses_gpu=True,
        )

    @property
    def is_loaded(self) -> bool:
        return self._proc is not None and self._proc.poll() is None

    def load(self) -> None:
        if self.is_loaded:
            return
        if not self._server_bin.is_file():
            raise FileNotFoundError(
                f"ace-server binary not found: {self._server_bin}. "
                "Install acestep.cpp Vulkan binaries into tools/acestep_cpp/."
            )
        if not self._models_dir.is_dir() or not any(self._models_dir.glob("*.gguf")):
            raise FileNotFoundError(
                f"No ACE-Step GGUF models found in: {self._models_dir}. "
                "Download GGUFs from HuggingFace Serveurperso/ACE-Step-1.5-GGUF."
            )

        cmd = [
            str(self._server_bin),
            "--models", str(self._models_dir),
            "--host", "127.0.0.1",
            "--port", str(self._port),
            "--vae-chunk", str(self._vae_chunk),
            "--vae-overlap", str(self._vae_overlap),
        ]
        if self._device:
            cmd.extend(["--device", self._device])
        if self._adapters_dir and self._adapters_dir.is_dir():
            cmd.extend(["--adapters", str(self._adapters_dir)])
        if self._keep_loaded:
            cmd.append("--keep-loaded")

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
                cwd=str(self._server_bin.parent),
                creationflags=creation_flags,
            )
            self._wait_ready()
        except Exception:
            self.unload()
            raise

    def _wait_ready(self) -> None:
        deadline = time.monotonic() + self._startup_timeout
        url = f"http://127.0.0.1:{self._port}/health"
        while time.monotonic() < deadline:
            if self._proc is None or self._proc.poll() is not None:
                raise RuntimeError("ace-server exited prematurely during startup.")
            try:
                with urllib.request.urlopen(url, timeout=1.5) as resp:
                    if resp.status == 200:
                        return
            except OSError:
                time.sleep(0.25)
        raise TimeoutError(f"ace-server did not become ready within {self._startup_timeout}s")

    def unload(self) -> None:
        proc = self._proc
        self._proc = None
        if proc is not None:
            _terminate_process_tree(proc)
        if self._log_fh is not None:
            try:
                self._log_fh.close()
            finally:
                self._log_fh = None

    def _http_json(self, method: str, path: str, payload: dict[str, Any] | None = None, timeout: float = 30.0) -> Any:
        data = json.dumps(payload, ensure_ascii=False).encode("utf-8") if payload is not None else None
        headers = {"Content-Type": "application/json"} if data is not None else {}
        req = urllib.request.Request(
            f"http://127.0.0.1:{self._port}{path}",
            data=data,
            method=method,
            headers=headers,
        )
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            return json.loads(resp.read().decode("utf-8"))

    def _http_raw(self, method: str, path: str, timeout: float = 60.0) -> tuple[str, bytes]:
        req = urllib.request.Request(f"http://127.0.0.1:{self._port}{path}", method=method)
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            ct = resp.headers.get("Content-Type", "application/octet-stream")
            return ct, resp.read()

    def _poll_job(self, job_id: str, deadline: float) -> None:
        while time.monotonic() < deadline:
            status_obj = self._http_json("GET", f"/job?id={job_id}", timeout=10.0)
            st = str(status_obj.get("status", "")).lower()
            if st == "done":
                return
            if st in ("failed", "cancelled", "error"):
                err = status_obj.get("error") or f"ace-server job {job_id} ended with status={st}"
                raise RuntimeError(str(err))
            time.sleep(0.25)

        try:
            self._http_json("POST", f"/job?id={job_id}&cancel=1", timeout=5.0)
        except Exception:
            pass
        self.unload()
        raise TimeoutError(f"ace-server job {job_id} timed out after {self._request_timeout}s")

    def build_lm_payload(self, req: AudioRequest, seed: int) -> dict[str, Any]:
        lyrics = str(req.extra.get("lyrics") or "[Instrumental]")
        # ace-lm FSM rounds duration to integer seconds; ceil preserves full target length after crossfade
        target_dur_int = max(10, int(math.ceil(float(req.duration_sec))))
        payload: dict[str, Any] = {
            "caption": req.prompt,
            "lyrics": lyrics,
            "duration": target_dur_int,
            "seed": seed,
            "lm_mode": "generate",
            "lm_batch_size": 1,
            "use_cot_caption": self._use_cot_caption,
        }
        if lyrics.strip().lower() == "[instrumental]":
            payload["vocal_language"] = "unknown"
        if self._lm_model:
            payload["lm_model"] = self._lm_model
        if req.negative_prompt:
            payload["lm_negative_prompt"] = req.negative_prompt
        bpm = req.extra.get("bpm")
        if bpm is not None and int(bpm) > 0:
            payload["bpm"] = int(bpm)
        keyscale = str(req.extra.get("keyscale") or "").strip()
        if keyscale:
            payload["keyscale"] = keyscale
        timesig = str(req.extra.get("timesignature") or "").strip()
        if timesig:
            payload["timesignature"] = timesig
        return payload

    def build_synth_payload(self, lm_item: dict[str, Any], seed: int) -> dict[str, Any]:
        payload = dict(lm_item)
        payload["output_format"] = "wav16"
        payload["synth_batch_size"] = 1
        payload["seed"] = seed
        if self._synth_model:
            payload["synth_model"] = self._synth_model
        if self._inference_steps > 0:
            payload["inference_steps"] = self._inference_steps
        if self._guidance_scale > 0.0:
            payload["guidance_scale"] = self._guidance_scale
        if self._shift > 0.0:
            payload["shift"] = self._shift
        return payload

    def generate(self, req: AudioRequest) -> AudioResult:
        with self._lock:
            return self._generate_locked(req)

    def _generate_locked(self, req: AudioRequest) -> AudioResult:
        self.load()
        seed = req.seed if req.seed >= 0 else secrets.randbelow(2**31 - 1)
        deadline = time.monotonic() + self._request_timeout

        try:
            # Stage 1: LM generates structured metadata + 5Hz audio codes
            lm_payload = self.build_lm_payload(req, seed)
            lm_submit = self._http_json("POST", "/lm", lm_payload, timeout=30.0)
            lm_job_id = str(lm_submit["id"])
            self._poll_job(lm_job_id, deadline)
            lm_results = self._http_json("GET", f"/job?id={lm_job_id}&result=1", timeout=30.0)
            if isinstance(lm_results, list) and lm_results:
                lm_item = dict(lm_results[0])
            elif isinstance(lm_results, dict):
                lm_item = dict(lm_results)
            else:
                raise RuntimeError(f"ace-server /lm returned unexpected payload: {str(lm_results)[:200]}")

            # Stage 2: DiT + VAE renders 48kHz stereo PCM-16 WAV
            synth_payload = self.build_synth_payload(lm_item, seed)
            synth_submit = self._http_json("POST", "/synth", synth_payload, timeout=30.0)
            synth_job_id = str(synth_submit["id"])
            self._poll_job(synth_job_id, deadline)
            ct, raw_body = self._http_raw("GET", f"/job?id={synth_job_id}&result=1", timeout=60.0)
        except (TimeoutError, urllib.error.URLError, OSError) as exc:
            self.unload()
            raise TimeoutError(f"ace-server request failed: {exc}") from exc

        wav_bytes = extract_wav_from_multipart(ct, raw_body)
        with wave.open(io.BytesIO(wav_bytes), "rb") as wf:
            sr = wf.getframerate()
            channels = wf.getnchannels()
            n_frames = wf.getnframes()
        duration_ms = int(round(n_frames * 1000.0 / sr)) if sr > 0 else 0

        return AudioResult(
            wav_bytes=wav_bytes,
            sample_rate=sr,
            channels=channels,
            duration_ms=duration_ms,
            seed_used=seed,
            provider_meta={
                "model_id": self._model_id,
                "lm_model": self._lm_model,
                "synth_model": self._synth_model,
                "runtime": "vulkan_subprocess",
                "device": self._device or "auto",
                "bpm": lm_item.get("bpm"),
                "keyscale": lm_item.get("keyscale"),
                "timesignature": lm_item.get("timesignature"),
            },
        )
