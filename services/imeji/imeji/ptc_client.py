"""Programmatic Tool Calling (PTC) client for imeji (HTTP port 8001 with local DB fallback)."""

from __future__ import annotations

import json
import os
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path
from typing import Any

from .budget import get_budget_status
from .cache import resolve_asset_0vnd, search_assets
from .config import BASE_DIR, DB_PATH
from .db import init_db
from .embeddings import compute_text_embedding
from .generator import (
    collect_batch_jobs,
    enqueue_batch_items,
    estimate_generation_cost,
    submit_batch_queue,
)
from .layers import get_layers_dir, validate_layers
from .scenes import import_flow_asset, scan_flow_inbox
from .sd_local import generate_sd_image, sd_status, start_sd_webui, stop_sd_webui


class ImejiError(RuntimeError):
    """Raised when imeji REST API or local PTC operation fails."""


class ImejiClient:
    """Thin structured-JSON PTC client matching QBankClient / TexttsClient conventions."""

    def __init__(
        self,
        api_url: str | None = None,
        *,
        fallback_local: bool = True,
        db_path: Path | str | None = None,
        base_dir: Path | None = None,
        timeout: int = 30,
    ):
        self.api_url = (api_url or os.environ.get("IMEJI_URL", "http://127.0.0.1:8001")).rstrip("/")
        self.fallback_local = fallback_local
        self.db_path = db_path or DB_PATH
        self.base_dir = base_dir or BASE_DIR
        self.timeout = timeout

    def _http_json(self, method: str, path: str, body: dict[str, Any] | None = None) -> dict[str, Any]:
        url = f"{self.api_url}{path}"
        data = json.dumps(body, ensure_ascii=False).encode("utf-8") if body is not None else None
        req = urllib.request.Request(
            url,
            data=data,
            method=method,
            headers={"Content-Type": "application/json"},
        )
        try:
            with urllib.request.urlopen(req, timeout=self.timeout) as resp:
                return json.loads(resp.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", "replace")[:400]
            raise ImejiError(f"{method} {path} -> HTTP {exc.code}: {detail}") from exc
        except (urllib.error.URLError, OSError) as exc:
            raise ImejiError(f"cannot reach {url}: {exc}") from exc

    def _try_http(self, method: str, path: str, body: dict[str, Any] | None = None) -> dict[str, Any] | None:
        try:
            return self._http_json(method, path, body)
        except ImejiError as exc:
            if self.fallback_local and "cannot reach" in str(exc):
                return None
            raise

    def budget_status(self, month: str | None = None) -> dict[str, Any]:
        qs = f"?month={urllib.parse.quote(month)}" if month else ""
        res = self._try_http("GET", f"/v1/budget/status{qs}")
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            return get_budget_status(conn, billing_month=month)
        finally:
            conn.close()

    def search(
        self,
        *,
        query: str | None = None,
        concept_id: str | None = None,
        asset_type: str | None = None,
        tags: list[str] | None = None,
        style_preset: str | None = None,
        limit: int = 5,
    ) -> dict[str, Any]:
        params: dict[str, Any] = {"limit": limit}
        if query:
            params["query"] = query
        if concept_id:
            params["concept_id"] = concept_id
        if asset_type:
            params["asset_type"] = asset_type
        if tags:
            params["tags"] = ",".join(tags)
        if style_preset:
            params["style_preset"] = style_preset
        qs = urllib.parse.urlencode(params)
        res = self._try_http("GET", f"/v1/assets/search?{qs}")
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            assets = search_assets(
                conn,
                query=query,
                concept_id=concept_id,
                asset_type=asset_type,
                tags=tags,
                style_preset=style_preset,
                limit=limit,
            )
            return {"count": len(assets), "assets": assets}
        finally:
            conn.close()

    def izumi_catalog(self) -> dict[str, Any]:
        res = self._try_http("GET", "/v1/characters/izumi/manifest")
        if res is not None:
            return res
        outfits_dir = self.base_dir / "assets" / "characters" / "izumi" / "outfits"
        outfits: dict[str, list[str]] = {}
        if outfits_dir.exists():
            for d in sorted(outfits_dir.iterdir()):
                if d.is_dir():
                    outfits[d.name] = sorted(
                        f.name for f in d.iterdir() if f.is_file() and f.suffix.lower() in {".png", ".webp"}
                    )
        return {"character": "izumi", "outfits": outfits, "layers": {}}

    def resolve(
        self,
        *,
        concept_id: str,
        style_preset: str,
        aspect_ratio: str = "16:9",
        variant_key: str = "default",
        prompt_hint: str = "",
        policy: str = "reuse_or_queue",
        bucket: str = "illustrations",
        allow_smart_crop: bool = True,
    ) -> dict[str, Any]:
        payload = {
            "concept_id": concept_id,
            "prompt_hint": prompt_hint,
            "style_preset": style_preset,
            "aspect_ratio": aspect_ratio,
            "variant_key": variant_key,
            "policy": policy,
            "bucket": bucket,
            "allow_smart_crop": allow_smart_crop,
        }
        res = self._try_http("POST", "/v1/assets/resolve", payload)
        if res is not None:
            return res

        conn = init_db(self.db_path)
        try:
            q_vec, _ = compute_text_embedding(f"{concept_id} {prompt_hint}".strip())
            hit = resolve_asset_0vnd(
                conn,
                concept_id=concept_id,
                style_preset=style_preset,
                aspect_ratio=aspect_ratio,
                variant_key=variant_key,
                query_embedding=q_vec,
                allow_smart_crop=allow_smart_crop,
                base_dir=self.base_dir,
            )
            if hit is not None:
                return {
                    "status": "resolved",
                    "resolution_source": hit["resolution_source"],
                    "cost_vnd": 0,
                    "asset": hit["asset"],
                }
            return {"status": "missing", "cost_vnd": 0, "asset": None}
        finally:
            conn.close()

    def resolve_scenes(
        self,
        scenes: list[dict[str, Any]],
        *,
        policy: str = "cache_only",
    ) -> dict[str, Any]:
        """Resolve an entire OpenCut SceneSpec array in one PTC call."""
        resolved_0vnd = 0
        missing = 0
        results: list[dict[str, Any]] = []
        for s in scenes:
            out = self.resolve(
                concept_id=s["concept_id"],
                style_preset=s.get("style_preset", "minna_flat_v1"),
                aspect_ratio=s.get("aspect_ratio", "16:9"),
                variant_key=s.get("variant_key", "default"),
                prompt_hint=s.get("prompt_hint", ""),
                policy=policy,
                bucket=s.get("bucket", "illustrations"),
                allow_smart_crop=s.get("allow_smart_crop", True),
            )
            if out.get("status") == "resolved":
                resolved_0vnd += 1
            else:
                missing += 1
            results.append(out)
        return {
            "total": len(scenes),
            "resolved_0vnd": resolved_0vnd,
            "missing": missing,
            "results": results,
        }

    def estimate(
        self,
        items: list[dict[str, Any]],
        *,
        tier: str = "batch_flash",
        bucket: str = "illustrations",
        request_source: str = "ptc",
    ) -> dict[str, Any]:
        payload = {
            "items": items,
            "tier": tier,
            "bucket": bucket,
            "request_source": request_source,
        }
        res = self._try_http("POST", "/v1/assets/estimate", payload)
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            return estimate_generation_cost(
                conn,
                items,
                tier=tier,
                bucket=bucket,
                request_source=request_source,
                create_token=True,
                base_dir=self.base_dir,
            )
        finally:
            conn.close()

    def queue_batch(
        self,
        items: list[dict[str, Any]],
        *,
        estimate_token: str,
        bucket: str = "illustrations",
        tier: str = "batch_flash",
        request_source: str = "ptc",
        dry_run: bool = True,
    ) -> dict[str, Any]:
        """Queue missing items into Batch Queue (-50%). Defaults to dry_run=True."""
        payload = {
            "items": items,
            "estimate_token": estimate_token,
            "bucket": bucket,
            "tier": tier,
            "request_source": request_source,
            "dry_run": dry_run,
        }
        res = self._try_http("POST", "/v1/batch/queue", payload)
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            return enqueue_batch_items(
                conn,
                items,
                estimate_token=estimate_token,
                bucket=bucket,
                tier=tier,
                request_source=request_source,
                dry_run=dry_run,
                base_dir=self.base_dir,
            )
        finally:
            conn.close()

    def submit_batch(
        self,
        *,
        bucket: str | None = None,
        limit: int = 50,
        dry_run: bool = True,
        request_source: str = "ptc",
    ) -> dict[str, Any]:
        """Submit queued batch items. Defaults to dry_run=True."""
        res = self._try_http(
            "POST",
            "/v1/batch/submit",
            {"bucket": bucket, "limit": limit, "dry_run": dry_run, "request_source": request_source},
        )
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            return submit_batch_queue(
                conn,
                bucket=bucket,
                limit=limit,
                request_source=request_source,
                dry_run=dry_run,
            )
        finally:
            conn.close()

    def collect_batch(self, *, job_id: str | None = None, qc_status: str = "pending") -> dict[str, Any]:
        """Poll submitted batch jobs, postprocess results, and register into imeji.db."""
        qs_parts = [f"qc_status={urllib.parse.quote(qc_status)}"]
        if job_id:
            qs_parts.append(f"job_id={urllib.parse.quote(job_id)}")
        res = self._try_http("POST", f"/v1/batch/collect?{'&'.join(qs_parts)}")
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            return collect_batch_jobs(conn, job_id=job_id, qc_status=qc_status, base_dir=self.base_dir)
        finally:
            conn.close()

    def system_status(self) -> dict[str, Any]:
        """Return server/DB/embeddings/queue status."""
        res = self._try_http("GET", "/v1/system/status")
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            q_rows = conn.execute("SELECT status, COUNT(*) AS cnt FROM batch_queue GROUP BY status").fetchall()
            a_rows = conn.execute("SELECT qc_status, COUNT(*) AS cnt FROM assets GROUP BY qc_status").fetchall()
            emb_cnt = conn.execute("SELECT COUNT(*) FROM semantic_embeddings").fetchone()[0]
            return {
                "status": "ok",
                "gemini_key_loaded": bool(os.environ.get("GEMINI_API_KEY")),
                "embeddings_count": int(emb_cnt),
                "queue_counts": {r["status"]: int(r["cnt"]) for r in q_rows},
                "asset_counts": {r["qc_status"]: int(r["cnt"]) for r in a_rows},
            }
        finally:
            conn.close()

    def import_flow(
        self,
        *,
        file_path: str | None = None,
        category: str = "background",
        scan_inbox: bool = False,
        qc_status: str = "approved",
    ) -> dict[str, Any]:
        """Import Google Flow intro/outro/background (0 VND)."""
        res = self._try_http(
            "POST",
            "/v1/scenes/import",
            {"file_path": file_path, "category": category, "scan_inbox": scan_inbox, "qc_status": qc_status},
        )
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            if scan_inbox or not file_path:
                return scan_flow_inbox(conn, qc_status=qc_status, base_dir=self.base_dir)
            return import_flow_asset(
                conn,
                file_path=file_path,
                category=category,  # type: ignore[arg-type]
                qc_status=qc_status,
                base_dir=self.base_dir,
            )
        finally:
            conn.close()

    def validate_izumi_layers(self) -> dict[str, Any]:
        """Validate 5-layer Izumi lip-sync rig against slots.json (0 VND)."""
        res = self._try_http("GET", "/v1/characters/izumi/layers/validate")
        if res is not None:
            return res
        return validate_layers(get_layers_dir(self.base_dir))

    def _try_http_or_404(self, method: str, path: str, body: dict[str, Any] | None = None) -> dict[str, Any] | None:
        try:
            return self._http_json(method, path, body)
        except ImejiError as exc:
            msg = str(exc)
            if self.fallback_local and ("cannot reach" in msg or "HTTP 404" in msg):
                return None
            raise

    def sd_status(self) -> dict[str, Any]:
        """Check local Stable Diffusion WebUI API status (0 VND)."""
        res = self._try_http_or_404("GET", "/v1/sd/status")
        if res is not None:
            return res
        return sd_status(base_dir=self.base_dir)

    def sd_start(self, *, timeout_s: int = 180) -> dict[str, Any]:
        """Start local Stable Diffusion WebUI API (--medvram --api --nowebui)."""
        res = self._try_http_or_404("POST", f"/v1/sd/start?timeout_s={int(timeout_s)}")
        if res is not None:
            return res
        return start_sd_webui(timeout_s=timeout_s, base_dir=self.base_dir)

    def sd_stop(self) -> dict[str, Any]:
        """Stop managed local Stable Diffusion WebUI process to free VRAM/RAM."""
        res = self._try_http_or_404("POST", "/v1/sd/stop")
        if res is not None:
            return res
        return stop_sd_webui(base_dir=self.base_dir)

    def sd_generate(
        self,
        concept_id: str,
        *,
        prompt_hint: str = "",
        style_preset: str = "irasutoya_sd15_v1",
        aspect_ratio: str = "16:9",
        variant_key: str = "default",
        tags: list[str] | None = None,
        auto_start: bool = False,
        auto_stop: bool = False,
        hires_scale: float = 1.0,
        qc_status: str = "approved",
        seed: int = -1,
    ) -> dict[str, Any]:
        """Resolve 0-VND cache first; on miss generate via local SD WebUI (0 VND)."""
        payload = {
            "concept_id": concept_id,
            "prompt_hint": prompt_hint,
            "style_preset": style_preset,
            "aspect_ratio": aspect_ratio,
            "variant_key": variant_key,
            "tags": tags or [],
            "auto_start": auto_start,
            "auto_stop": auto_stop,
            "hires_scale": hires_scale,
            "qc_status": qc_status,
            "seed": seed,
        }
        res = self._try_http_or_404("POST", "/v1/sd/generate", payload)
        if res is not None:
            return res
        conn = init_db(self.db_path)
        try:
            return generate_sd_image(
                conn,
                payload,
                auto_start=auto_start,
                auto_stop=auto_stop,
                hires_scale=hires_scale,
                qc_status=qc_status,
                base_dir=self.base_dir,
            )
        finally:
            conn.close()
