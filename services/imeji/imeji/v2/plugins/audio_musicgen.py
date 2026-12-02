"""Deadlock-free isolated PyTorch Audio Worker proxy and MusicGen Small provider."""

from __future__ import annotations

import json
import os
import queue
import secrets
import subprocess
import threading
from pathlib import Path
from typing import IO, Literal

from .base import AudioProvider, AudioRequest, AudioResult, ProviderCapabilities
from .image_sd_cpp import _terminate_process_tree


class IsolatedAudioWorkerProxy(AudioProvider):
    """Spawns dedicated PyTorch audio worker with log-file stderr, IPC timeout, and temp-file WAV transfer."""

    def __init__(
        self,
        *,
        python_exe: Path,
        worker_script: Path,
        task: Literal["sfx", "music"],
        model_id: str,
        cap: ProviderCapabilities,
        device: str = "auto",
        dtype: str = "auto",
        low_cpu_mem_usage: bool = True,
        hf_cache_dir: Path | None = None,
        miopen_cache_dir: Path | None = None,
        rocm_hsa_override_gfx: str = "10.3.0",
        log_path: Path | None = None,
        musicgen_max_tokens: int = 1200,
        audioldm2_max_sec: float = 10.0,
        startup_timeout_sec: float = 120.0,
        request_timeout_sec: float = 180.0,
    ) -> None:
        self._python = python_exe
        self._script = worker_script
        self._task = task
        self._model_id = model_id
        self._cap = cap
        self._device = device
        self._dtype = dtype
        self._low_cpu_mem_usage = low_cpu_mem_usage
        self._hf_cache_dir = hf_cache_dir
        self._miopen_cache_dir = miopen_cache_dir
        self._rocm_hsa_override = rocm_hsa_override_gfx
        self._log_path = log_path
        self._musicgen_max_tokens = musicgen_max_tokens
        self._audioldm2_max_sec = audioldm2_max_sec
        self._startup_timeout = startup_timeout_sec
        self._request_timeout = request_timeout_sec

        self._proc: subprocess.Popen[str] | None = None
        self._stderr_fh: IO[str] | None = None
        self._stdout_q: queue.Queue[str | None] = queue.Queue()
        self._reader_thread: threading.Thread | None = None
        self._active_device_label: str = "unloaded"
        self._io_lock = threading.RLock()

    @property
    def capabilities(self) -> ProviderCapabilities:
        return self._cap

    @property
    def is_loaded(self) -> bool:
        return self._proc is not None and self._proc.poll() is None

    @staticmethod
    def _stdout_reader(pipe: IO[str], target_q: queue.Queue[str | None]) -> None:
        try:
            for line in pipe:
                target_q.put(line)
        finally:
            target_q.put(None)

    def _read_json_timeout(self, timeout_sec: float) -> dict[str, object]:
        deadline = timeout_sec
        # Tolerate stray non-JSON stdout lines while bounding total read time
        import time

        end_time = time.monotonic() + deadline
        while True:
            remaining = end_time - time.monotonic()
            if remaining <= 0:
                self.unload()
                raise TimeoutError(f"Audio worker IPC timed out after {timeout_sec}s")
            try:
                line = self._stdout_q.get(timeout=remaining)
            except queue.Empty as exc:
                self.unload()
                raise TimeoutError(f"Audio worker IPC timed out after {timeout_sec}s") from exc
            if line is None:
                self.unload()
                raise ConnectionError("Audio worker closed stdout unexpectedly.")
            stripped = line.strip()
            if not stripped:
                continue
            try:
                parsed = json.loads(stripped)
            except json.JSONDecodeError:
                continue
            if isinstance(parsed, dict):
                return parsed

    def load(self) -> None:
        if self.is_loaded:
            return
        if not self._python.is_file():
            raise FileNotFoundError(
                f"Audio venv Python not found: {self._python}. "
                "Run deploy/setup_windows_rx6600.ps1 -CreateAudioVenv to create .venv-audio."
            )

        env = {**os.environ}
        if self._hf_cache_dir:
            self._hf_cache_dir.mkdir(parents=True, exist_ok=True)
            env["HF_HOME"] = str(self._hf_cache_dir)

        # Inject ROCm/MIOpen env vars ONLY on Linux or explicit ROCm device
        if os.name != "nt" or self._device.lower() == "rocm":
            if self._rocm_hsa_override:
                env.setdefault("HSA_OVERRIDE_GFX_VERSION", self._rocm_hsa_override)
            if self._miopen_cache_dir:
                self._miopen_cache_dir.mkdir(parents=True, exist_ok=True)
                env["MIOPEN_USER_DB_PATH"] = str(self._miopen_cache_dir)

        err_sink: int | IO[str] = subprocess.DEVNULL
        if self._log_path:
            self._log_path.parent.mkdir(parents=True, exist_ok=True)
            self._stderr_fh = self._log_path.open("a", encoding="utf-8")
            err_sink = self._stderr_fh

        self._stdout_q = queue.Queue()
        creation_flags = getattr(subprocess, "CREATE_NEW_PROCESS_GROUP", 0) if os.name == "nt" else 0
        cmd = [
            str(self._python),
            str(self._script),
            "--task", self._task,
            "--model", self._model_id,
            "--device", self._device,
            "--dtype", self._dtype,
            "--musicgen-max-tokens", str(self._musicgen_max_tokens),
            "--audioldm2-max-sec", str(self._audioldm2_max_sec),
        ]
        if self._low_cpu_mem_usage:
            cmd.append("--low-cpu-mem-usage")
        else:
            cmd.append("--no-low-cpu-mem-usage")

        try:
            self._proc = subprocess.Popen(
                cmd,
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=err_sink,
                text=True,
                env=env,
                bufsize=1,
                creationflags=creation_flags,
            )
            assert self._proc.stdout is not None
            self._reader_thread = threading.Thread(
                target=self._stdout_reader,
                args=(self._proc.stdout, self._stdout_q),
                daemon=True,
                name=f"audio-ipc-{self._cap.name}",
            )
            self._reader_thread.start()

            msg = self._read_json_timeout(self._startup_timeout)
            if msg.get("status") != "ready":
                raise RuntimeError(f"Audio worker handshake failed: {msg}")
            self._active_device_label = str(msg.get("device", "unknown"))
        except Exception:
            self.unload()
            raise

    def generate(self, req: AudioRequest) -> AudioResult:
        with self._io_lock:
            if not self.is_loaded:
                self.load()
            assert self._proc is not None and self._proc.stdin is not None
            seed = req.seed if req.seed >= 0 else secrets.randbelow(2**31 - 1)
            rpc_req = {
                "prompt": req.prompt,
                "negative_prompt": req.negative_prompt,
                "task": req.task,
                "duration_sec": req.duration_sec,
                "steps": req.steps,
                "guidance_scale": req.guidance_scale,
                "seed": seed,
            }
            try:
                self._proc.stdin.write(json.dumps(rpc_req, ensure_ascii=False) + "\n")
                self._proc.stdin.flush()
            except OSError as exc:
                self.unload()
                raise ConnectionError(f"Failed writing to audio worker stdin: {exc}") from exc

            resp = self._read_json_timeout(self._request_timeout)
            if "error" in resp:
                raise RuntimeError(f"Audio worker error: {resp['error']}")

            wav_path = Path(str(resp["wav_path"]))
            try:
                wav_bytes = wav_path.read_bytes()
            finally:
                wav_path.unlink(missing_ok=True)

            return AudioResult(
                wav_bytes=wav_bytes,
                sample_rate=int(resp["sample_rate"]),  # type: ignore[arg-type]
                channels=int(resp["channels"]),  # type: ignore[arg-type]
                duration_ms=int(resp["duration_ms"]),  # type: ignore[arg-type]
                seed_used=seed,
                provider_meta={
                    "model_id": self._model_id,
                    "runtime": "pytorch_subprocess",
                    "device": str(resp.get("device", self._active_device_label)),
                },
            )

    def unload(self) -> None:
        with self._io_lock:
            proc = self._proc
            reader = self._reader_thread
            self._proc = None
            self._reader_thread = None
            self._active_device_label = "unloaded"
            if proc is not None:
                _terminate_process_tree(proc)
                for pipe in (proc.stdin, proc.stdout):
                    if pipe is not None:
                        try:
                            pipe.close()
                        except OSError:
                            pass
            if reader is not None and reader.is_alive():
                reader.join(timeout=1.0)
            if self._stderr_fh is not None:
                try:
                    self._stderr_fh.close()
                finally:
                    self._stderr_fh = None


class MusicGenSmallProvider(IsolatedAudioWorkerProxy):
    """MusicGen Small (300M) provider for 10-20s seamless BGM loops."""

    def __init__(self, *, python_exe: Path, model_id: str = "facebook/musicgen-small", **kwargs: object) -> None:
        cap = ProviderCapabilities(
            name="musicgen_small",
            media_kind="audio",
            runtime="pytorch_subprocess",
            supported_tasks=("music",),
            vram_estimate_mb=3200,
            ram_estimate_mb=4200,
            uses_gpu=True,
        )
        worker_script = Path(__file__).resolve().with_name("audio_worker.py")
        super().__init__(
            python_exe=python_exe,
            worker_script=worker_script,
            task="music",
            model_id=model_id,
            cap=cap,
            **kwargs,  # type: ignore[arg-type]
        )
