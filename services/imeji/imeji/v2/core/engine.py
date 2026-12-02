"""CoreEngine facade orchestrating Cache -> Scheduler -> VRAMManager -> Providers -> Postprocess -> Store."""

from __future__ import annotations

import contextlib
import json
import os
import urllib.error
import urllib.request
import time
from typing import Any, Literal

from ..config.presets import PresetStore
from ..config.settings import ImejiV2Settings
from ..plugins.audio_acestep import AceStepVulkanProvider
from ..plugins.audio_audioldm2 import AudioLDM2Provider
from ..plugins.audio_dsp_provider import DSPSynthProvider
from ..plugins.audio_musicgen import MusicGenSmallProvider
from ..plugins.image_sd_cpp import SDCppVulkanProvider
from ..plugins.mock_providers import MockAudioProvider, MockImageProvider
from ..plugins.registry import PluginRegistry
from ..storage.asset_store import AssetStore
from ..storage.cache_manager import CacheManager, compute_exact_hash, lora_fingerprints
from ..storage.db import DatabaseV2, new_v2_id
from .audio_service import compile_audio_request, postprocess_audio
from .image_service import compile_image_request, postprocess_image
from .scheduler import JobScheduler, QueueFullError, ScheduledJob
from .vram_manager import VRAMManager


@contextlib.contextmanager
def _hub_gpu_lease(provider_name: str):
    """Xin GPU lease từ Izumi Hub cho provider GPU thật; bỏ qua nếu là mock hoặc tiến trình cha đã giữ lease."""
    if os.environ.get("IZUMI_GPU_LEASE_OWNER") or "mock" in (provider_name or "").lower():
        yield
        return
    hub_url = os.environ.get("IZUMI_HUB_URL", "http://127.0.0.1:7777").rstrip("/")
    headers = {"Content-Type": "application/json", "X-Izumi": "1"}
    token = os.environ.get("IZUMI_TOKEN")
    if token:
        headers["Authorization"] = f"Bearer {token}"
    acquired = False
    try:
        payload = json.dumps({
            "owner": "imeji_v2", "pid": os.getpid(), "ttl_s": 600, "wait_s": 120,
        }).encode("utf-8")
        req = urllib.request.Request(
            f"{hub_url}/api/gpu/acquire",
            data=payload,
            headers=headers,
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=125.0) as resp:
            data = json.loads(resp.read().decode("utf-8"))
            acquired = bool(data.get("ok"))
    except urllib.error.HTTPError as exc:
        if exc.code == 409:
            raise RuntimeError(f"GPU đang bận hoặc không đủ VRAM (Hub 409): {exc.read().decode('utf-8', 'replace')}") from exc
    except (urllib.error.URLError, TimeoutError, OSError):
        pass  # Hub offline: fallback chạy cục bộ bình thường
    try:
        yield
    finally:
        if acquired:
            try:
                rel = json.dumps({"owner": "imeji_v2"}).encode("utf-8")
                req = urllib.request.Request(
                    f"{hub_url}/api/gpu/release",
                    data=rel,
                    headers=headers,
                    method="POST",
                )
                with urllib.request.urlopen(req, timeout=5.0):
                    pass
            except (urllib.error.URLError, TimeoutError, OSError):
                pass


class JobExecutionError(RuntimeError):
    """Structured generation failure carrying HTTP status, error_code, and job_id."""

    def __init__(
        self,
        message: str,
        *,
        error_code: str = "GENERATION_FAILED",
        status_code: int = 502,
        job_id: str | None = None,
    ) -> None:
        super().__init__(message)
        self.error_code = error_code
        self.status_code = status_code
        self.job_id = job_id


def _classify_job_error(job_id: str, raw_msg: str) -> JobExecutionError:
    if raw_msg.startswith("PROVIDER_NOT_READY:"):
        return JobExecutionError(
            raw_msg.removeprefix("PROVIDER_NOT_READY:").strip(),
            error_code="PROVIDER_NOT_READY",
            status_code=503,
            job_id=job_id,
        )
    if raw_msg.startswith("VRAM_BUDGET_EXCEEDED:"):
        return JobExecutionError(
            raw_msg.removeprefix("VRAM_BUDGET_EXCEEDED:").strip(),
            error_code="VRAM_BUDGET_EXCEEDED",
            status_code=507,
            job_id=job_id,
        )
    return JobExecutionError(
        raw_msg or "Asset generation failed",
        error_code="GENERATION_FAILED",
        status_code=502,
        job_id=job_id,
    )


class CoreEngine:
    """Headless local asset generation engine coordinating all 9 architectural components."""

    def __init__(
        self,
        settings: ImejiV2Settings,
        *,
        register_default_plugins: bool = True,
        register_mocks: bool = True,
    ) -> None:
        self.settings = settings
        self.presets = PresetStore(settings.presets_dir)
        self.db = DatabaseV2(settings.db_file)
        self.store = AssetStore(self.db, settings.assets_dir)
        self.cache = CacheManager(
            self.db,
            settings.assets_dir,
            semantic_threshold=settings.storage.semantic_threshold,
        )
        self.registry = PluginRegistry()
        self.vram = VRAMManager(
            idle_ttl_sec=settings.hardware.idle_unload_ttl_sec,
            vram_budget_mb=settings.hardware.vram_budget_mb,
        )
        self.scheduler = JobScheduler(
            db=self.db,
            generate_fn=self._execute_generate,
            postprocess_fn=self._execute_postprocess,
            max_queue_size=settings.scheduler.max_queue_size,
            cpu_workers=settings.scheduler.cpu_postprocess_workers,
            transient_retries=settings.scheduler.transient_retries,
        )

        if register_default_plugins:
            self._register_builtin_plugins(register_mocks=register_mocks)

    def _register_builtin_plugins(self, *, register_mocks: bool = True) -> None:
        sd_cfg = self.settings.providers.sd_cpp_vulkan
        ace_cfg = self.settings.providers.acestep_vulkan
        aud_cfg = self.settings.providers.audio_local
        hw = self.settings.hardware
        meta_dir = self.settings.assets_dir / "metadata"

        self.registry.register(
            SDCppVulkanProvider(
                mode=sd_cfg.mode,
                server_binary=self.settings.resolve_path(sd_cfg.server_binary),
                cli_binary=self.settings.resolve_path(sd_cfg.cli_binary),
                models_dir=self.settings.resolve_path(sd_cfg.models_dir),
                model_map=sd_cfg.models,
                model_vram_mb=sd_cfg.model_vram_mb,
                loras_dir=self.settings.resolve_path(sd_cfg.loras_dir),
                log_path=meta_dir / "sd_server.log",
                listen_port=sd_cfg.listen_port,
                startup_timeout_sec=sd_cfg.startup_timeout_sec,
                request_timeout_sec=sd_cfg.request_timeout_sec,
            )
        )
        self.registry.register(DSPSynthProvider())
        self.registry.register(
            AceStepVulkanProvider(
                server_binary=self.settings.resolve_path(ace_cfg.server_binary),
                models_dir=self.settings.resolve_path(ace_cfg.models_dir),
                adapters_dir=self.settings.resolve_path(ace_cfg.adapters_dir),
                device=ace_cfg.device,
                listen_port=ace_cfg.listen_port,
                keep_loaded=ace_cfg.keep_loaded,
                vae_chunk=ace_cfg.vae_chunk,
                vae_overlap=ace_cfg.vae_overlap,
                lm_model=ace_cfg.lm_model,
                synth_model=ace_cfg.synth_model,
                use_cot_caption=ace_cfg.use_cot_caption,
                inference_steps=ace_cfg.inference_steps,
                guidance_scale=ace_cfg.guidance_scale,
                shift=ace_cfg.shift,
                vram_estimate_mb=ace_cfg.vram_estimate_mb,
                log_path=meta_dir / "acestep_server.log",
                startup_timeout_sec=ace_cfg.startup_timeout_sec,
                request_timeout_sec=ace_cfg.request_timeout_sec,
            )
        )
        self.registry.register(
            MusicGenSmallProvider(
                python_exe=self.settings.resolve_path(aud_cfg.python_exe),
                model_id=aud_cfg.musicgen_model,
                device=hw.audio_device,
                dtype=hw.audio_dtype,
                low_cpu_mem_usage=aud_cfg.low_cpu_mem_usage,
                hf_cache_dir=self.settings.resolve_path(aud_cfg.hf_cache_dir),
                miopen_cache_dir=self.settings.resolve_path(hw.miopen_cache_dir),
                rocm_hsa_override_gfx=hw.rocm_hsa_override_gfx,
                log_path=meta_dir / "audio_musicgen.log",
                musicgen_max_tokens=aud_cfg.musicgen_max_tokens,
                audioldm2_max_sec=aud_cfg.audioldm2_max_sec,
                startup_timeout_sec=aud_cfg.startup_timeout_sec,
                request_timeout_sec=aud_cfg.request_timeout_sec,
            )
        )
        self.registry.register(
            AudioLDM2Provider(
                python_exe=self.settings.resolve_path(aud_cfg.python_exe),
                model_id=aud_cfg.audioldm2_model,
                device=hw.audio_device,
                dtype=hw.audio_dtype,
                low_cpu_mem_usage=aud_cfg.low_cpu_mem_usage,
                hf_cache_dir=self.settings.resolve_path(aud_cfg.hf_cache_dir),
                miopen_cache_dir=self.settings.resolve_path(hw.miopen_cache_dir),
                rocm_hsa_override_gfx=hw.rocm_hsa_override_gfx,
                log_path=meta_dir / "audio_audioldm2.log",
                musicgen_max_tokens=aud_cfg.musicgen_max_tokens,
                audioldm2_max_sec=aud_cfg.audioldm2_max_sec,
                startup_timeout_sec=aud_cfg.startup_timeout_sec,
                request_timeout_sec=aud_cfg.request_timeout_sec,
            )
        )
        if register_mocks:
            self.registry.register(MockImageProvider())
            self.registry.register(MockAudioProvider())

        self.registry.discover_directory(self.settings.plugins_dir)
        self.registry.discover_entry_points()

    def start(self) -> None:
        self.db.initialize()
        self.store.ensure_dirs()
        self.vram.start()
        self.scheduler.start()

    def stop(self) -> None:
        self.scheduler.stop()
        self.vram.stop()

    def _compiled_image_hash(self, req_obj: Any, post_plan: dict[str, Any], provider_name: str,
                             style_preset: str | None) -> str:
        loras_dir = self.settings.resolve_path(self.settings.providers.sd_cpp_vulkan.loras_dir)
        return compute_exact_hash(
            {
                "media_kind": "image",
                "provider": provider_name,
                "model": req_obj.model,
                "style_preset": style_preset,
                "prompt": " ".join(req_obj.prompt.strip().lower().split()),
                "negative_prompt": " ".join(req_obj.negative_prompt.strip().lower().split()),
                "gen_w": req_obj.width,
                "gen_h": req_obj.height,
                "steps": req_obj.steps,
                "cfg_scale": req_obj.cfg_scale,
                "seed": req_obj.seed,
                "loras": lora_fingerprints(req_obj.loras, loras_dir),
                "target_w": post_plan["target_w"],
                "target_h": post_plan["target_h"],
                "asset_kind": post_plan["asset_kind"],
                "downscale_method": post_plan["downscale_method"],
                "transparent_bg": post_plan["transparent_bg"],
                "bg_mode": post_plan["bg_mode"],
                "palette_colors": post_plan["palette_colors"],
                "format": post_plan["format"],
            }
        )

    @staticmethod
    def _compiled_audio_hash(
        req_obj: Any,
        post_plan: dict[str, Any],
        provider_name: str,
        model_id: str,
        style_preset: str | None,
    ) -> str:
        return compute_exact_hash(
            {
                "media_kind": "audio",
                "task": post_plan["task"],
                "provider": provider_name,
                "model": model_id,
                "style_preset": style_preset,
                "prompt": " ".join(req_obj.prompt.strip().lower().split()),
                "negative_prompt": " ".join(req_obj.negative_prompt.strip().lower().split()),
                "category": req_obj.extra.get("category"),
                "lyrics": req_obj.extra.get("lyrics"),
                "bpm": req_obj.extra.get("bpm"),
                "keyscale": req_obj.extra.get("keyscale"),
                "timesignature": req_obj.extra.get("timesignature"),
                "duration_sec": post_plan["target_duration_sec"],
                "loopable": post_plan["loopable"],
                "crossfade_ms": post_plan["crossfade_ms"],
                "steps": req_obj.steps,
                "guidance_scale": req_obj.guidance_scale,
                "seed": req_obj.seed,
                "trim_silence": post_plan["trim_silence"],
                "normalize_lufs": post_plan["normalize_lufs"],
                "format": post_plan["format"],
            }
        )

    def _try_cache(
        self,
        *,
        exact_hash: str,
        media_kind: str,
        prompt: str,
        style_preset: str | None,
        allow_exact: bool,
        allow_semantic: bool,
    ) -> tuple[dict[str, Any] | None, str]:
        if allow_exact:
            exact = self.cache.lookup_exact(exact_hash, media_kind)
            if exact is not None:
                return exact, "exact"
        if allow_semantic:
            sem = self.cache.lookup_semantic(prompt, media_kind=media_kind, style_preset=style_preset)
            if sem is not None:
                return sem, "semantic"
        return None, "miss"

    def submit_image(self, payload: dict[str, Any], *, batch_id: str | None = None) -> dict[str, Any]:
        t0 = time.monotonic()
        provider_name = str(payload.get("provider") or self.settings.providers.default_image)
        provider = self.registry.get_image(provider_name)
        compiled_req, post_plan = compile_image_request(payload, self.presets)

        use_cache = bool(payload.get("use_cache", True))
        semantic_reuse = bool(payload.get("semantic_reuse", self.settings.storage.semantic_reuse_default))
        exact_hash = self._compiled_image_hash(compiled_req, post_plan, provider_name, payload.get("style_preset"))

        cached, tier = self._try_cache(
            exact_hash=exact_hash,
            media_kind="image",
            prompt=str(payload["prompt"]),
            style_preset=payload.get("style_preset"),
            allow_exact=use_cache and compiled_req.seed >= 0,
            allow_semantic=use_cache and semantic_reuse,
        )
        if cached is not None:
            return self._format_image_completed(
                cached,
                job_id=None,
                cache_hit=True,
                cache_tier=tier,
                latency_ms=int((time.monotonic() - t0) * 1000),
            )

        job_id = new_v2_id("job")
        job_payload = {**payload, "provider": provider_name, "_exact_hash": exact_hash}
        self.scheduler.submit(
            job_id=job_id,
            media_kind="image",
            provider=provider_name,
            payload=job_payload,
            uses_gpu=provider.capabilities.uses_gpu,
            batch_id=batch_id,
        )

        if payload.get("wait", True) and batch_id is None:
            timeout = float(payload.get("wait_timeout_sec", 30.0))
            if self.scheduler.wait_for_job(job_id, timeout=timeout):
                job_row = self.scheduler.get_job(job_id)
                if job_row and job_row["status"] == "completed" and job_row["asset_id"]:
                    asset = self.store.get_asset(str(job_row["asset_id"]))
                    if asset:
                        return self._format_image_completed(
                            asset,
                            job_id=job_id,
                            cache_hit=False,
                            cache_tier="miss",
                            latency_ms=int(job_row.get("latency_ms") or (time.monotonic() - t0) * 1000),
                        )
                if job_row and job_row["status"] == "failed":
                    raise _classify_job_error(job_id, str(job_row.get("error_message") or ""))

        live_row = self.scheduler.get_job(job_id)
        return {
            "job_id": job_id,
            "status": str(live_row["status"]) if live_row else "queued",
            "poll_url": f"/jobs/{job_id}",
        }

    def submit_image_batch(self, batch_payload: dict[str, Any]) -> dict[str, Any]:
        """All-or-Nothing batch validator: validates every item & queue capacity before enqueueing."""
        items = list(batch_payload["items"])
        defaults = dict(batch_payload.get("defaults") or {})
        provider_override = batch_payload.get("provider")
        model_override = batch_payload.get("model")

        # Phase 1: Validate every item upfront & detect cache hits before mutating DB or queue
        prepared: list[dict[str, Any]] = []
        gpu_needed = 0
        for item in items:
            merged = {**defaults, **item, "wait": False}
            if provider_override and not item.get("provider"):
                merged["provider"] = provider_override
            if model_override and not item.get("model"):
                merged["model"] = model_override

            provider_name = str(merged.get("provider") or self.settings.providers.default_image)
            provider = self.registry.get_image(provider_name)
            compiled_req, post_plan = compile_image_request(merged, self.presets)
            exact_hash = self._compiled_image_hash(compiled_req, post_plan, provider_name, merged.get("style_preset"))

            use_cache = bool(merged.get("use_cache", True))
            semantic_reuse = bool(merged.get("semantic_reuse", self.settings.storage.semantic_reuse_default))
            cached, _ = self._try_cache(
                exact_hash=exact_hash,
                media_kind="image",
                prompt=str(merged["prompt"]),
                style_preset=merged.get("style_preset"),
                allow_exact=use_cache and compiled_req.seed >= 0,
                allow_semantic=use_cache and semantic_reuse,
            )
            if cached is None and provider.capabilities.uses_gpu:
                gpu_needed += 1
            prepared.append(
                {
                    "key": item.get("key"),
                    "merged": merged,
                    "provider_name": provider_name,
                    "uses_gpu": provider.capabilities.uses_gpu,
                    "exact_hash": exact_hash,
                    "cached": cached,
                }
            )

        available_slots = self.scheduler.max_queue_size - self.scheduler.queue_depth
        if gpu_needed > available_slots:
            raise QueueFullError(
                f"Batch requires {gpu_needed} GPU slots, but only {available_slots} available "
                f"(max={self.scheduler.max_queue_size})."
            )

        # Phase 2: Commit batch_jobs + enqueue or record cached rows atomically
        batch_id = new_v2_id("bat")
        conn = self.db.connect()
        try:
            conn.execute(
                "INSERT INTO batch_jobs (batch_id, media_kind, total_items) VALUES (?, 'image', ?)",
                (batch_id, len(prepared)),
            )
            conn.commit()
        finally:
            conn.close()

        jobs_out: list[dict[str, Any]] = []
        cache_hits = 0
        queued = 0
        for entry in prepared:
            job_id = new_v2_id("job")
            if entry["cached"] is not None:
                cache_hits += 1
                aid = str(entry["cached"]["asset_id"])
                self.scheduler.record_cached_job(
                    job_id=job_id,
                    media_kind="image",
                    provider=entry["provider_name"],
                    asset_id=aid,
                    payload=entry["merged"],
                    batch_id=batch_id,
                )
                jobs_out.append({"key": entry["key"], "job_id": job_id, "status": "completed", "asset_id": aid})
            else:
                queued += 1
                job_payload = {**entry["merged"], "provider": entry["provider_name"], "_exact_hash": entry["exact_hash"]}
                self.scheduler.submit(
                    job_id=job_id,
                    media_kind="image",
                    provider=entry["provider_name"],
                    payload=job_payload,
                    uses_gpu=entry["uses_gpu"],
                    batch_id=batch_id,
                )
                jobs_out.append({"key": entry["key"], "job_id": job_id, "status": "queued", "asset_id": None})

        return {
            "batch_id": batch_id,
            "total": len(prepared),
            "cache_hits": cache_hits,
            "queued": queued,
            "jobs": jobs_out,
            "status_url": f"/jobs/batch/{batch_id}",
        }

    def submit_audio(self, payload: dict[str, Any], *, task: Literal["sfx", "music"]) -> dict[str, Any]:
        t0 = time.monotonic()
        preset_cfg = self.presets.get_audio_preset(payload.get("style_preset")) if payload.get("style_preset") else {}
        if preset_cfg and preset_cfg.get("kind") and str(preset_cfg["kind"]) != task:
            raise ValueError(
                f"Audio preset '{payload.get('style_preset')}' is for kind='{preset_cfg['kind']}', not '{task}'."
            )

        default_prov = (
            preset_cfg.get("override_provider")
            or (self.settings.providers.default_sfx if task == "sfx" else self.settings.providers.default_music)
        )
        provider_name = str(payload.get("provider") or default_prov)
        provider = self.registry.get_audio(provider_name)
        if task not in provider.capabilities.supported_tasks:
            raise ValueError(
                f"Provider '{provider_name}' supports tasks={list(provider.capabilities.supported_tasks)}, not '{task}'."
            )

        compiled_req, post_plan = compile_audio_request(payload, task=task, presets=self.presets)
        model_id = str(getattr(provider, "_model_id", provider_name))

        use_cache = bool(payload.get("use_cache", True))
        semantic_reuse = bool(payload.get("semantic_reuse", self.settings.storage.semantic_reuse_default))
        exact_hash = self._compiled_audio_hash(compiled_req, post_plan, provider_name, model_id, payload.get("style_preset"))

        cached, tier = self._try_cache(
            exact_hash=exact_hash,
            media_kind="audio",
            prompt=str(payload["prompt"]),
            style_preset=payload.get("style_preset"),
            allow_exact=use_cache and compiled_req.seed >= 0,
            allow_semantic=use_cache and semantic_reuse,
        )
        if cached is not None:
            return self._format_audio_completed(
                cached,
                job_id=None,
                cache_hit=True,
                cache_tier=tier,
                latency_ms=int((time.monotonic() - t0) * 1000),
            )

        job_id = new_v2_id("job")
        job_payload = {**payload, "provider": provider_name, "_task": task, "_exact_hash": exact_hash}
        self.scheduler.submit(
            job_id=job_id,
            media_kind="audio",
            provider=provider_name,
            payload=job_payload,
            uses_gpu=provider.capabilities.uses_gpu,
        )

        if payload.get("wait", task == "sfx"):
            timeout = float(payload.get("wait_timeout_sec", 45.0 if task == "sfx" else 120.0))
            if self.scheduler.wait_for_job(job_id, timeout=timeout):
                job_row = self.scheduler.get_job(job_id)
                if job_row and job_row["status"] == "completed" and job_row["asset_id"]:
                    asset = self.store.get_asset(str(job_row["asset_id"]))
                    if asset:
                        return self._format_audio_completed(
                            asset,
                            job_id=job_id,
                            cache_hit=False,
                            cache_tier="miss",
                            latency_ms=int(job_row.get("latency_ms") or (time.monotonic() - t0) * 1000),
                        )
                if job_row and job_row["status"] == "failed":
                    raise _classify_job_error(job_id, str(job_row.get("error_message") or ""))

        live_row = self.scheduler.get_job(job_id)
        return {
            "job_id": job_id,
            "status": str(live_row["status"]) if live_row else "queued",
            "estimated_sec": int(round(post_plan["target_duration_sec"] * (1.2 if task == "music" else 2.0))),
            "poll_url": f"/jobs/{job_id}",
        }

    def _execute_generate(self, job: ScheduledJob) -> dict[str, Any]:
        """Stage 1 (GPU Worker or Direct CPU): runs provider inside VRAMManager lock only."""
        payload = job.payload
        if job.media_kind == "image":
            req, post_plan = compile_image_request(payload, self.presets)
            provider = self.registry.get_image(job.provider)
            vram_override = (
                provider.estimate_vram_mb(req.model)
                if isinstance(provider, SDCppVulkanProvider)
                else None
            )
            load_kwargs = {"model_key": req.model} if isinstance(provider, SDCppVulkanProvider) else None
            with _hub_gpu_lease(job.provider):
                with self.vram.acquire(provider, vram_override_mb=vram_override, load_kwargs=load_kwargs):
                    raw_res = provider.generate(req)
            return {"kind": "image", "raw": raw_res, "req": req, "post_plan": post_plan}

        task: Literal["sfx", "music"] = "music" if payload.get("_task") == "music" else "sfx"
        req, post_plan = compile_audio_request(payload, task=task, presets=self.presets)
        provider = self.registry.get_audio(job.provider)
        with _hub_gpu_lease(job.provider):
            with self.vram.acquire(provider):
                raw_res = provider.generate(req)
        return {"kind": "audio", "raw": raw_res, "req": req, "post_plan": post_plan}

    def _execute_postprocess(self, job: ScheduledJob, artifact: dict[str, Any]) -> str:
        """Stage 2 (CPU Pool): runs post-processing, thumbnail/waveform, and atomic DB/disk commit."""
        payload = job.payload
        req = artifact["req"]
        raw = artifact["raw"]
        post_plan = artifact["post_plan"]

        if artifact["kind"] == "image":
            if req.seed < 0:
                req.seed = raw.seed_used
            exact_hash = self._compiled_image_hash(req, post_plan, job.provider, payload.get("style_preset"))
            processed = postprocess_image(raw, post_plan)
            if self.settings.storage.cache_raw_intermediates:
                self.cache.put_raw_blob(compute_exact_hash({"raw_image": exact_hash}), raw.image_bytes)

            saved = self.store.save_asset(
                media_kind="image",
                asset_kind=str(post_plan["asset_kind"]),
                exact_hash=exact_hash,
                provider=job.provider,
                model=str(req.model),
                style_preset=payload.get("style_preset"),
                prompt=str(payload["prompt"]),
                negative_prompt=payload.get("negative_prompt"),
                seed_used=raw.seed_used,
                file_bytes_data=processed["file_bytes"],
                fmt=processed["format"],
                mime_type=processed["mime_type"],
                thumb_bytes_data=processed["thumb_bytes"],
                thumb_ext=processed["thumb_ext"],
                width=processed["width"],
                height=processed["height"],
                tags=payload.get("tags") or [],
                meta={
                    "transparent_bg": processed["transparent_bg"],
                    "palette_colors": processed["palette_colors"],
                    "loras": req.loras,
                    "provider_meta": raw.provider_meta,
                },
            )
            self.cache.index_embedding(
                asset_id=str(saved["asset_id"]),
                media_kind="image",
                style_preset=payload.get("style_preset"),
                source_text=str(payload["prompt"]),
            )
            return str(saved["asset_id"])

        if req.seed < 0:
            req.seed = raw.seed_used
        model_id = str(raw.provider_meta.get("model_id", job.provider))
        exact_hash = self._compiled_audio_hash(req, post_plan, job.provider, model_id, payload.get("style_preset"))
        processed = postprocess_audio(raw, post_plan)
        if self.settings.storage.cache_raw_intermediates:
            self.cache.put_raw_blob(compute_exact_hash({"raw_audio": exact_hash}), raw.wav_bytes)

        task = str(payload.get("_task", "sfx"))
        saved = self.store.save_asset(
            media_kind="audio",
            asset_kind=task,
            exact_hash=exact_hash,
            provider=job.provider,
            model=model_id,
            style_preset=payload.get("style_preset"),
            prompt=str(payload["prompt"]),
            negative_prompt=payload.get("negative_prompt"),
            seed_used=raw.seed_used,
            file_bytes_data=processed["file_bytes"],
            fmt=processed["format"],
            mime_type=processed["mime_type"],
            thumb_bytes_data=processed["thumb_bytes"],
            thumb_ext=processed["thumb_ext"],
            duration_ms=processed["duration_ms"],
            sample_rate=processed["sample_rate"],
            channels=processed["channels"],
            loopable=processed["loopable"],
            tags=payload.get("tags") or [],
            meta={
                "loudness_method": processed["loudness_method"],
                "provider_meta": raw.provider_meta,
            },
        )
        self.cache.index_embedding(
            asset_id=str(saved["asset_id"]),
            media_kind="audio",
            style_preset=payload.get("style_preset"),
            source_text=str(payload["prompt"]),
        )
        return str(saved["asset_id"])

    @staticmethod
    def _format_image_completed(
        asset: dict[str, Any],
        *,
        job_id: str | None,
        cache_hit: bool,
        cache_tier: str,
        latency_ms: int,
    ) -> dict[str, Any]:
        aid = str(asset["asset_id"])
        extra_meta = (
            json.loads(asset["meta_json"])
            if isinstance(asset.get("meta_json"), str)
            else (asset.get("meta") or {})
        )
        return {
            "asset_id": aid,
            "job_id": job_id,
            "status": "completed",
            "cache_hit": cache_hit,
            "cache_tier": cache_tier,
            "provider": asset["provider"],
            "model": asset["model"],
            "width": int(asset["width"]),
            "height": int(asset["height"]),
            "format": asset["format"],
            "seed_used": int(asset["seed_used"]),
            "latency_ms": latency_ms,
            "urls": {
                "asset": f"/image/{aid}",
                "meta": f"/image/{aid}?meta=true",
                "thumbnail": f"/image/{aid}?thumb=true",
            },
            "metadata": {
                "exact_hash": asset["exact_hash"],
                "bytes": int(asset["file_bytes"]),
                "transparent_bg": extra_meta.get("transparent_bg", False),
                "palette_colors": extra_meta.get("palette_colors"),
            },
        }

    @staticmethod
    def _format_audio_completed(
        asset: dict[str, Any],
        *,
        job_id: str | None,
        cache_hit: bool,
        cache_tier: str,
        latency_ms: int,
    ) -> dict[str, Any]:
        aid = str(asset["asset_id"])
        return {
            "asset_id": aid,
            "job_id": job_id,
            "status": "completed",
            "cache_hit": cache_hit,
            "cache_tier": cache_tier,
            "kind": asset["asset_kind"],
            "provider": asset["provider"],
            "duration_ms": int(asset["duration_ms"]),
            "sample_rate": int(asset["sample_rate"]),
            "channels": int(asset["channels"]),
            "loopable": bool(asset["loopable"]),
            "format": asset["format"],
            "seed_used": int(asset["seed_used"]),
            "latency_ms": latency_ms,
            "urls": {
                "asset": f"/audio/{aid}",
                "meta": f"/audio/{aid}?meta=true",
                "waveform": f"/audio/{aid}?waveform=true",
            },
        }
