"""Standalone FastAPI application factory for IMEJI v2 (port 8002, strictly single-worker)."""

from __future__ import annotations

import os
from contextlib import asynccontextmanager
from pathlib import Path

from fastapi import FastAPI
from fastapi.responses import HTMLResponse, JSONResponse

from .. import __version__
from ..config.settings import ImejiV2Settings, load_settings
from ..core.engine import CoreEngine, JobExecutionError
from ..core.scheduler import QueueFullError
from .router_audio import router as audio_router
from .router_image import router as image_router
from .router_system import router as system_router
from .webui import render_audio_webui


def _assert_single_worker_env() -> None:
    raw = os.environ.get("WEB_CONCURRENCY")
    if raw and raw.strip().isdigit() and int(raw.strip()) > 1:
        raise RuntimeError(
            f"WEB_CONCURRENCY={raw} is unsupported in IMEJI v2. "
            "Set WEB_CONCURRENCY=1 (or --workers 1) so VRAMManager owns the RX 6600 exclusively."
        )


def create_v2_app(
    *,
    settings: ImejiV2Settings | None = None,
    config_path: str | Path | None = None,
    base_dir: Path | None = None,
    register_mocks: bool = True,
) -> FastAPI:
    _assert_single_worker_env()
    cfg = settings or load_settings(config_path=config_path, base_dir=base_dir)
    engine = CoreEngine(cfg, register_default_plugins=True, register_mocks=register_mocks)

    @asynccontextmanager
    async def lifespan(_app: FastAPI):
        engine.start()
        try:
            yield
        finally:
            engine.stop()

    app = FastAPI(
        title="IMEJI v2 — Headless Local Asset Generation Engine",
        version=__version__,
        lifespan=lifespan,
    )
    app.state.engine = engine

    @app.exception_handler(QueueFullError)
    async def _queue_full_handler(_req, exc: QueueFullError):
        return JSONResponse(
            status_code=429,
            content={"error_code": "QUEUE_FULL", "detail": str(exc), "retry_after_sec": 10},
        )

    @app.exception_handler(KeyError)
    async def _key_error_handler(_req, exc: KeyError):
        return JSONResponse(
            status_code=422,
            content={"error_code": "UNKNOWN_PROVIDER", "detail": str(exc)},
        )

    @app.exception_handler(ValueError)
    async def _value_error_handler(_req, exc: ValueError):
        return JSONResponse(
            status_code=422,
            content={"error_code": "VALIDATION_ERROR", "detail": str(exc)},
        )

    @app.exception_handler(FileNotFoundError)
    async def _missing_binary_handler(_req, exc: FileNotFoundError):
        return JSONResponse(
            status_code=503,
            content={"error_code": "PROVIDER_NOT_READY", "detail": str(exc)},
        )

    @app.exception_handler(JobExecutionError)
    async def _job_exec_handler(_req, exc: JobExecutionError):
        return JSONResponse(
            status_code=exc.status_code,
            content={"error_code": exc.error_code, "job_id": exc.job_id, "detail": str(exc)},
        )

    @app.exception_handler(MemoryError)
    async def _vram_budget_handler(_req, exc: MemoryError):
        return JSONResponse(
            status_code=507,
            content={"error_code": "VRAM_BUDGET_EXCEEDED", "detail": str(exc)},
        )

    @app.exception_handler(RuntimeError)
    async def _runtime_error_handler(_req, exc: RuntimeError):
        return JSONResponse(
            status_code=502,
            content={"error_code": "ENGINE_RUNTIME_ERROR", "detail": str(exc)},
        )

    @app.get("/", response_class=HTMLResponse)
    @app.get("/audio-ui", response_class=HTMLResponse)
    def audio_web_ui():
        return HTMLResponse(content=render_audio_webui())

    @app.get("/health")
    def health():
        return {
            "status": "ok",
            "version": __version__,
            "profile": cfg.hardware.profile,
            "capabilities": ["image_generate", "audio_sfx", "system_unload", "jobs"],
        }

    app.include_router(image_router)
    app.include_router(audio_router)
    app.include_router(system_router)
    return app


app = create_v2_app()

if __name__ == "__main__":
    import uvicorn

    cfg = load_settings()
    uvicorn.run(
        "imeji.v2.api.app:app",
        host=cfg.server.host,
        port=cfg.server.port,
        workers=1,
        reload=False,
    )
