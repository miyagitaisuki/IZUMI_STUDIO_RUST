"""Single-GPU VRAM lifecycle manager for 8GB AMD RX 6600."""

from __future__ import annotations

import gc
import threading
import time
from contextlib import contextmanager
from typing import Callable, Iterator

from ..plugins.base import BaseProvider


class VRAMManager:
    """Guarantees <= 1 GPU provider active at a time with full teardown & idle TTL unload."""

    def __init__(
        self,
        *,
        idle_ttl_sec: float = 120.0,
        vram_budget_mb: int = 7400,
        reaper_interval_sec: float = 5.0,
        time_fn: Callable[[], float] = time.monotonic,
    ) -> None:
        self._lock = threading.RLock()
        self._cpu_lock = threading.Lock()
        self._active_gpu_provider: BaseProvider | None = None
        self._last_used: float = 0.0
        self._idle_ttl_sec = float(idle_ttl_sec)
        self._vram_budget_mb = int(vram_budget_mb)
        self._reaper_interval = float(reaper_interval_sec)
        self._time_fn = time_fn
        self._stop_event = threading.Event()
        self._reaper: threading.Thread | None = None

    @property
    def active_provider_name(self) -> str | None:
        with self._lock:
            return self._active_gpu_provider.capabilities.name if self._active_gpu_provider else None

    @property
    def idle_ttl_sec(self) -> float:
        return self._idle_ttl_sec

    def start(self) -> None:
        if self._reaper is not None and self._reaper.is_alive():
            return
        self._stop_event.clear()
        self._reaper = threading.Thread(target=self._reaper_loop, daemon=True, name="imeji-vram-reaper")
        self._reaper.start()

    def stop(self) -> None:
        self._stop_event.set()
        if self._reaper is not None and self._reaper.is_alive():
            self._reaper.join(timeout=2.0)
        self.unload_active()

    def unload_active(self) -> str | None:
        with self._lock:
            if self._active_gpu_provider is None:
                return None
            name = self._active_gpu_provider.capabilities.name
            try:
                self._active_gpu_provider.unload()
            finally:
                self._active_gpu_provider = None
                gc.collect()
            return name

    def check_idle_once(self) -> str | None:
        """Unload active GPU provider if idle time >= TTL (also useful in deterministic tests)."""
        with self._lock:
            if self._active_gpu_provider is None:
                return None
            if (self._time_fn() - self._last_used) >= self._idle_ttl_sec:
                return self.unload_active()
            return None

    @contextmanager
    def acquire(
        self,
        provider: BaseProvider,
        *,
        vram_override_mb: int | None = None,
        load_kwargs: dict[str, object] | None = None,
    ) -> Iterator[BaseProvider]:
        if not provider.capabilities.uses_gpu:
            with self._cpu_lock:
                if not provider.is_loaded:
                    provider.load(**(load_kwargs or {}))
            yield provider
            return

        required_mb = int(vram_override_mb) if vram_override_mb is not None else provider.capabilities.vram_estimate_mb
        with self._lock:
            if required_mb > self._vram_budget_mb:
                raise MemoryError(
                    f"Provider '{provider.capabilities.name}' requires "
                    f"{required_mb}MB > budget {self._vram_budget_mb}MB"
                )
            # Switching provider / modality -> full teardown of previous subprocess -> 0 MB VRAM residual
            if self._active_gpu_provider is not None and self._active_gpu_provider is not provider:
                self.unload_active()

            if load_kwargs:
                provider.load(**load_kwargs)
            elif not provider.is_loaded:
                provider.load()
            self._active_gpu_provider = provider
            self._last_used = self._time_fn()
            try:
                yield provider
            finally:
                self._last_used = self._time_fn()

    def _reaper_loop(self) -> None:
        while not self._stop_event.wait(timeout=self._reaper_interval):
            self.check_idle_once()
