"""Tiered Gemini image generation, cost estimation, batch queueing, and Budget Guard integration."""

from __future__ import annotations

import base64
import io
import json
import os
import re
import sqlite3
from pathlib import Path
from typing import Any, Callable

from PIL import Image

from .budget import (
    consume_estimate_token,
    create_estimate_token,
    get_budget_status,
    release_budget,
    reserve_budget,
)
from .cache import compute_exact_hash, register_asset, resolve_alias, resolve_asset_0vnd
from .config import BASE_DIR, PER_CALL_LIMIT_VND, load_styles
from .db import new_id
from .embeddings import index_asset_embedding
from .postprocess import (
    align_foot_to_canvas,
    auto_qc_image,
    export_png_webp,
    reject_to_raw,
    remove_background,
    slice_sprite_sheet_smart,
)

PRICE_VND_PER_IMAGE: dict[str, int] = {
    "batch_flash": 450,
    "batch_flash_31": 450,
    "realtime_flash": 900,
    "realtime_flash_31": 900,
    "batch_pro": 1_750,
    "realtime_pro": 3_500,
}

TIER_TO_MODEL: dict[str, tuple[str, str]] = {
    "batch_flash": ("gemini-2.5-flash-image", "batch"),
    "batch_flash_31": ("gemini-3.1-flash-image", "batch"),
    "realtime_flash": ("gemini-2.5-flash-image", "realtime"),
    "realtime_flash_31": ("gemini-3.1-flash-image", "realtime"),
    "batch_pro": ("gemini-3-pro-image", "batch"),
    "realtime_pro": ("gemini-3-pro-image", "realtime"),
}


class GeneratorError(RuntimeError):
    """Raised on invalid style preset, missing confirmation, or provider failure."""

    def __init__(self, message: str, error_code: str = "GENERATOR_ERROR", status_code: int = 400):
        super().__init__(message)
        self.error_code = error_code
        self.status_code = status_code


def validate_style_preset(style_preset: str) -> dict[str, Any]:
    styles = load_styles()
    if style_preset not in styles:
        raise GeneratorError(
            f"Style preset '{style_preset}' is not registered in styles/.",
            error_code="INVALID_STYLE_PRESET",
            status_code=422,
        )
    return styles[style_preset]


def estimate_generation_cost(
    conn: sqlite3.Connection,
    items: list[dict[str, Any]],
    *,
    tier: str = "batch_flash",
    bucket: str = "illustrations",
    request_source: str = "opencut",
    create_token: bool = True,
    base_dir: Path = BASE_DIR,
) -> dict[str, Any]:
    """Dry-run cost audit: subtract 0-VND cache/smart-crop hits before pricing."""
    if tier not in PRICE_VND_PER_IMAGE:
        raise GeneratorError(f"Unsupported tier: {tier}", error_code="INVALID_TIER", status_code=422)

    cache_hits = 0
    smart_crop_hits = 0
    need_items: list[dict[str, Any]] = []

    for item in items:
        style_preset = item["style_preset"]
        validate_style_preset(style_preset)
        concept_id = item["concept_id"]
        aspect_ratio = item.get("aspect_ratio", "16:9")
        variant_key = item.get("variant_key", "default")
        allow_crop = item.get("allow_smart_crop", True)

        canonical = resolve_alias(conn, concept_id)
        exact = compute_exact_hash(canonical, style_preset, aspect_ratio, variant_key)
        hit = conn.execute(
            "SELECT asset_id FROM assets WHERE exact_hash = ? AND qc_status = 'approved'",
            (exact,),
        ).fetchone()
        if hit is not None:
            cache_hits += 1
            continue

        if allow_crop and aspect_ratio in {"1:1", "4:3"}:
            master_hash = compute_exact_hash(canonical, style_preset, "16:9", variant_key)
            master = conn.execute(
                "SELECT asset_id FROM assets WHERE exact_hash = ? AND qc_status = 'approved'",
                (master_hash,),
            ).fetchone()
            if master is not None:
                smart_crop_hits += 1
                continue

        need_items.append(item)

    need_count = len(need_items)
    costs = {
        "batch_flash": need_count * PRICE_VND_PER_IMAGE["batch_flash"],
        "realtime_flash": need_count * PRICE_VND_PER_IMAGE["realtime_flash"],
        "realtime_pro": need_count * PRICE_VND_PER_IMAGE["realtime_pro"],
    }
    selected_cost = need_count * PRICE_VND_PER_IMAGE[tier]

    budget = get_budget_status(conn)
    projected_used = budget["used_vnd"] + selected_cost
    projected_pct = round(projected_used * 100.0 / budget["hard_cap_vnd"], 2)

    result: dict[str, Any] = {
        "total_requested": len(items),
        "cache_hits_0vnd": cache_hits,
        "smart_crop_0vnd": smart_crop_hits,
        "need_generation": need_count,
        "estimated_cost_vnd": costs,
        "selected_tier_cost_vnd": selected_cost,
        "budget_after_batch": {
            "used_vnd": projected_used,
            "limit_vnd": budget["hard_cap_vnd"],
            "percent_used": projected_pct,
            "warning_80_triggered": projected_used * 100 >= budget["hard_cap_vnd"] * budget["warn_threshold_pct"],
            "blocked": budget["manual_lock"] or projected_used > budget["hard_cap_vnd"],
        },
    }

    if create_token:
        tok = create_estimate_token(
            conn,
            items=items,
            tier=tier,
            bucket=bucket,
            estimated_cost_vnd=selected_cost,
            request_source=request_source,
        )
        result["estimate_token"] = tok["estimate_token"]
        result["expires_in_seconds"] = tok["expires_in_seconds"]

    return result


def enqueue_batch_items(
    conn: sqlite3.Connection,
    items: list[dict[str, Any]],
    *,
    estimate_token: str,
    bucket: str = "illustrations",
    tier: str = "batch_flash",
    request_source: str = "opencut",
    dry_run: bool = True,
    base_dir: Path = BASE_DIR,
) -> dict[str, Any]:
    """Queue missing items into SQLite batch_queue (-50% tier). Defaults to dry_run=True."""
    if tier not in PRICE_VND_PER_IMAGE:
        raise GeneratorError(f"Unsupported tier: {tier}", error_code="INVALID_TIER", status_code=422)

    resolved: list[dict[str, Any]] = []
    to_queue: list[dict[str, Any]] = []

    for item in items:
        validate_style_preset(item["style_preset"])
        hit = resolve_asset_0vnd(
            conn,
            concept_id=item["concept_id"],
            style_preset=item["style_preset"],
            aspect_ratio=item.get("aspect_ratio", "16:9"),
            variant_key=item.get("variant_key", "default"),
            allow_smart_crop=item.get("allow_smart_crop", True),
            source_system=request_source,
            base_dir=base_dir,
        )
        if hit is not None:
            resolved.append(hit)
        else:
            to_queue.append(item)

    unit_cost = PRICE_VND_PER_IMAGE[tier]
    if dry_run:
        return {
            "dry_run": True,
            "resolved_0vnd": len(resolved),
            "would_queue": len(to_queue),
            "estimated_cost_vnd": len(to_queue) * unit_cost,
        }

    consume_estimate_token(conn, estimate_token, max_per_call_vnd=None)

    queued_ids: list[str] = []
    skipped_duplicates: list[str] = []

    conn.execute("BEGIN IMMEDIATE")
    try:
        for item in to_queue:
            canonical = resolve_alias(conn, item["concept_id"])
            style_preset = item["style_preset"]
            ratio = item.get("aspect_ratio", "16:9")
            variant_key = item.get("variant_key", "default")
            exact = compute_exact_hash(canonical, style_preset, ratio, variant_key)
            idem_key = item.get("idempotency_key") or f"batch:{exact}:{tier}"

            existing = conn.execute(
                "SELECT queue_id FROM batch_queue WHERE idempotency_key = ? AND status IN ('queued','reserved','submitted','processing','postprocessing')",
                (idem_key,),
            ).fetchone()
            if existing is not None:
                skipped_duplicates.append(str(existing["queue_id"]))
                continue

            qid = new_id("q")
            conn.execute(
                """
                INSERT INTO batch_queue (
                    queue_id, idempotency_key, concept_id, exact_hash, style_preset,
                    aspect_ratio, variant_key, prompt_payload_json, tier, bucket,
                    estimated_cost_vnd, estimate_token, requested_by
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    qid, idem_key, canonical, exact, style_preset,
                    ratio, variant_key, json.dumps(item, ensure_ascii=False),
                    tier, bucket, unit_cost, estimate_token, request_source,
                ),
            )
            queued_ids.append(qid)
        conn.execute("COMMIT")
    except Exception:
        conn.execute("ROLLBACK")
        raise

    return {
        "dry_run": False,
        "resolved_0vnd": len(resolved),
        "queued_ids": queued_ids,
        "skipped_in_flight": skipped_duplicates,
        "estimated_cost_vnd": len(queued_ids) * unit_cost,
    }


_GEMINI_STANDARD_RATIOS = {"1:1", "2:3", "3:2", "3:4", "4:3", "4:5", "5:4", "9:16", "16:9", "21:9"}


def _normalize_gemini_aspect_ratio(aspect_ratio: str) -> str | None:
    if aspect_ratio in _GEMINI_STANDARD_RATIOS:
        return aspect_ratio
    if aspect_ratio == "1432x2000":
        return "3:4"
    return None


def _build_prompt(item: dict[str, Any], style_cfg: dict[str, Any]) -> tuple[str, str]:
    prefix = str(style_cfg.get("prompt_prefix", "")).strip()
    hint = str(item.get("prompt_hint") or item.get("concept_id") or "").strip()
    neg = str(style_cfg.get("negative_prompt", "")).strip()
    prompt = f"{prefix}. {hint}".strip(". ")
    if neg:
        prompt = f"{prompt}. Avoid: {neg}"
    return prompt, neg


def _safe_slug(text: str) -> str:
    return re.sub(r"[^a-zA-Z0-9._-]+", "_", text).strip("_") or "asset"


def ingest_generated_image(
    conn: sqlite3.Connection,
    *,
    item: dict[str, Any],
    image_bytes: bytes,
    derivation_method: str,
    prompt_used: str | None = None,
    negative_prompt: str | None = None,
    qc_status: str = "pending",
    base_dir: Path = BASE_DIR,
) -> dict[str, Any]:
    """Run 0-VND local post-processing (bg removal, foot alignment, Auto-QC, PNG/WebP) and register in DB."""
    style_preset = item["style_preset"]
    style_cfg = validate_style_preset(style_preset)
    concept_id = resolve_alias(conn, item["concept_id"])
    aspect_ratio = item.get("aspect_ratio", style_cfg.get("default_aspect_ratio", "16:9"))
    variant_key = item.get("variant_key", "default")
    tags = list(item.get("tags") or [])

    is_izumi = style_preset.startswith("izumi") or concept_id.startswith("izumi:")
    asset_type = "character_full" if is_izumi else "illustration"

    with Image.open(io.BytesIO(image_bytes)) as raw_img:
        img = raw_img.convert("RGBA")

    bg_mode = str(style_cfg.get("background_mode", "none"))

    sheet_grid = item.get("sheet_grid")
    if isinstance(sheet_grid, (list, tuple)) and len(sheet_grid) == 2:
        rows, cols = int(sheet_grid[0]), int(sheet_grid[1])
        outfit = concept_id.split(":", 1)[1] if ":" in concept_id else "default"
        outfit_slug = _safe_slug(outfit)
        sheets_dir = base_dir / "raw" / "sheets"
        sheets_dir.mkdir(parents=True, exist_ok=True)
        img.save(sheets_dir / f"{outfit_slug}_sheet.png", format="PNG")

        frames = slice_sprite_sheet_smart(img, rows=rows, cols=cols, bg_mode=bg_mode, target_w=1432, target_h=2000)
        expr_names = list(item.get("expressions") or [])
        out_dir = base_dir / "assets" / "characters" / "izumi" / "outfits" / outfit_slug

        asset_ids: list[str] = []
        rejected_paths: list[str] = []
        for idx, (frame, anchor_meta) in enumerate(frames):
            expr_label = str(expr_names[idx]) if idx < len(expr_names) else f"E{idx + 1:02d}"
            frame_variant = f"O01_{_safe_slug(expr_label)}"
            ok, qc_report = auto_qc_image(frame, expected_size=(1432, 2000), check_foot_anchor=True)
            if not ok:
                rej_path = reject_to_raw(frame, f"{outfit_slug}_{frame_variant}.png", qc_report, raw_dir=base_dir / "raw")
                rejected_paths.append(str(rej_path))
                continue

            exported = export_png_webp(frame, out_dir, frame_variant)
            png_rel = exported["png_path"].relative_to(base_dir).as_posix()
            webp_rel = exported["webp_path"].relative_to(base_dir).as_posix()
            frame_tags = list(dict.fromkeys([*tags, "izumi", outfit_slug, expr_label]))

            exact = compute_exact_hash(concept_id, style_preset, "1432x2000", frame_variant)
            existing = conn.execute("SELECT asset_id FROM assets WHERE exact_hash = ?", (exact,)).fetchone()
            if existing is not None:
                aid = str(existing["asset_id"])
            else:
                aid = register_asset(
                    conn,
                    concept_id=concept_id,
                    asset_type="character_full",
                    style_preset=style_preset,
                    aspect_ratio="1432x2000",
                    variant_key=frame_variant,
                    derivation_method="sheet_slice",
                    prompt_used=prompt_used,
                    negative_prompt=negative_prompt,
                    png_relpath=png_rel,
                    webp_relpath=webp_rel,
                    width=1432,
                    height=2000,
                    png_bytes=exported["png_bytes"],
                    webp_bytes=exported["webp_bytes"],
                    phash=qc_report["phash"],
                    anchor_meta_json=json.dumps(anchor_meta, ensure_ascii=False),
                    qc_status=qc_status,
                    tags=frame_tags,
                )
            index_asset_embedding(
                conn,
                asset_id=aid,
                concept_id=concept_id,
                style_preset=style_preset,
                source_text=f"{concept_id} {outfit_slug} {expr_label}",
            )
            asset_ids.append(aid)

        return {
            "qc_passed": len(asset_ids) > 0,
            "sheet_sliced": True,
            "asset_id": asset_ids[0] if asset_ids else None,
            "asset_ids": asset_ids,
            "passed_count": len(asset_ids),
            "rejected_count": len(rejected_paths),
            "rejected_paths": rejected_paths,
            "qc_status": qc_status if asset_ids else "rejected",
            "qc_report": {"passed": len(asset_ids) > 0, "passed_count": len(asset_ids), "rejected_count": len(rejected_paths)},
        }

    if bg_mode != "none":
        img = remove_background(img, mode=bg_mode)

    anchor_meta: dict[str, Any] | None = None
    check_foot = asset_type == "character_full" and aspect_ratio == "1432x2000"
    if check_foot:
        img, anchor_meta = align_foot_to_canvas(img, target_w=1432, target_h=2000)

    ok, qc_report = auto_qc_image(
        img,
        expected_size=(1432, 2000) if check_foot else None,
        check_foot_anchor=check_foot,
    )

    stem = (
        _safe_slug(variant_key)
        if asset_type == "character_full"
        else f"{_safe_slug(concept_id)}__{_safe_slug(variant_key)}__{_safe_slug(aspect_ratio)}"
    )

    if not ok:
        rej_path = reject_to_raw(img, f"{stem}.png", qc_report, raw_dir=base_dir / "raw")
        return {
            "qc_passed": False,
            "qc_status": "rejected",
            "qc_report": qc_report,
            "rejected_path": str(rej_path),
        }

    if asset_type == "character_full":
        outfit = concept_id.split(":", 1)[1] if ":" in concept_id else "default"
        out_dir = base_dir / "assets" / "characters" / "izumi" / "outfits" / _safe_slug(outfit)
    else:
        out_dir = base_dir / "assets" / "illustrations" / _safe_slug(style_preset)

    exported = export_png_webp(img, out_dir, stem)
    png_rel = exported["png_path"].relative_to(base_dir).as_posix()
    webp_rel = exported["webp_path"].relative_to(base_dir).as_posix()

    exact = compute_exact_hash(concept_id, style_preset, aspect_ratio, variant_key)
    existing = conn.execute(
        "SELECT asset_id FROM assets WHERE exact_hash = ?",
        (exact,),
    ).fetchone()

    if existing is not None:
        asset_id = str(existing["asset_id"])
        conn.execute("BEGIN IMMEDIATE")
        try:
            conn.execute(
                """
                UPDATE assets
                SET phash = ?, png_relpath = ?, webp_relpath = ?,
                    width = ?, height = ?, png_bytes = ?, webp_bytes = ?,
                    anchor_meta_json = ?, qc_status = ?, qc_report_json = ?,
                    updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                WHERE asset_id = ?
                """,
                (
                    qc_report["phash"],
                    png_rel,
                    webp_rel,
                    img.width,
                    img.height,
                    exported["png_bytes"],
                    exported["webp_bytes"],
                    json.dumps(anchor_meta, ensure_ascii=False) if anchor_meta else None,
                    qc_status,
                    json.dumps(qc_report, ensure_ascii=False),
                    asset_id,
                ),
            )
            conn.execute("COMMIT")
        except Exception:
            conn.execute("ROLLBACK")
            raise
    else:
        asset_id = register_asset(
            conn,
            concept_id=concept_id,
            asset_type=asset_type,
            style_preset=style_preset,
            aspect_ratio=aspect_ratio,
            variant_key=variant_key,
            derivation_method=derivation_method,
            prompt_used=prompt_used,
            negative_prompt=negative_prompt,
            png_relpath=png_rel,
            webp_relpath=webp_rel,
            width=img.width,
            height=img.height,
            png_bytes=exported["png_bytes"],
            webp_bytes=exported["webp_bytes"],
            phash=qc_report["phash"],
            anchor_meta_json=json.dumps(anchor_meta, ensure_ascii=False) if anchor_meta else None,
            qc_status=qc_status,
            tags=tags,
        )

    src_text = " ".join(filter(None, [concept_id, prompt_used or "", str(item.get("prompt_hint") or "")])).strip()
    index_asset_embedding(
        conn,
        asset_id=asset_id,
        concept_id=concept_id,
        style_preset=style_preset,
        source_text=src_text,
    )

    return {
        "qc_passed": True,
        "asset_id": asset_id,
        "qc_status": qc_status,
        "png_relpath": png_rel,
        "webp_relpath": webp_rel,
        "qc_report": qc_report,
    }


def _default_gemini_generate(prompt: str, model_name: str, aspect_ratio: str, ref_paths: list[Path] | None = None) -> bytes:
    """Call Google Gemini Image API via google-genai SDK (lazy-imported)."""
    api_key = os.environ.get("GEMINI_API_KEY")
    if not api_key:
        raise GeneratorError("GEMINI_API_KEY is not set in environment.", error_code="MISSING_API_KEY", status_code=500)
    try:
        from google import genai  # type: ignore
        from google.genai import types  # type: ignore
    except ImportError as exc:
        raise GeneratorError("google-genai is not installed. Install with `pip install google-genai`.", error_code="MISSING_SDK", status_code=500) from exc

    client = genai.Client(api_key=api_key)
    contents: list[Any] = [prompt]
    for ref in ref_paths or []:
        contents.append(types.Part.from_bytes(data=ref.read_bytes(), mime_type="image/png"))

    norm_ratio = _normalize_gemini_aspect_ratio(aspect_ratio)
    gen_config = types.GenerateContentConfig(
        response_modalities=["IMAGE"],
        image_config=types.ImageConfig(aspect_ratio=norm_ratio) if norm_ratio else None,
    )

    response = client.models.generate_content(
        model=model_name,
        contents=contents,
        config=gen_config,
    )
    for part in getattr(response, "parts", []) or []:
        inline = getattr(part, "inline_data", None)
        if inline is not None and getattr(inline, "data", None):
            return bytes(inline.data)
    raise GeneratorError("Gemini response contained no image bytes.", error_code="EMPTY_GENERATION", status_code=502)


def _default_izumi_refs(base_dir: Path = BASE_DIR, limit: int = 2) -> list[Path]:
    refs_dir = base_dir / "assets" / "characters" / "izumi" / "refs"
    if not refs_dir.exists():
        return []
    preferred = [refs_dir / "14_cut.png", refs_dir / "s9_clean.png", refs_dir / "15_cut.png"]
    found = [p for p in preferred if p.is_file()]
    if len(found) < limit:
        for p in sorted(refs_dir.glob("*.png")):
            if p not in found:
                found.append(p)
            if len(found) >= limit:
                break
    return found[:limit]


def _default_gemini_batch_submit(
    payloads: list[dict[str, Any]],
    model_name: str = "gemini-2.5-flash-image",
    base_dir: Path = BASE_DIR,
) -> str:
    """Submit an inline batch job to Gemini Batch API (-50%) via google-genai."""
    api_key = os.environ.get("GEMINI_API_KEY")
    if not api_key:
        raise GeneratorError("GEMINI_API_KEY is not set in environment.", error_code="MISSING_API_KEY", status_code=500)
    try:
        from google import genai  # type: ignore
    except ImportError as exc:
        raise GeneratorError("google-genai is not installed. Install with `pip install google-genai`.", error_code="MISSING_SDK", status_code=500) from exc

    client = genai.Client(api_key=api_key)
    styles = load_styles()
    inline_requests = []
    for item in payloads:
        style_preset = item.get("style_preset", "")
        style_cfg = styles.get(style_preset, {})
        prompt, _ = _build_prompt(item, style_cfg)

        parts: list[dict[str, Any]] = [{"text": prompt}]
        raw_refs = item.get("ref_paths")
        if raw_refs:
            ref_list = [Path(p) for p in raw_refs if Path(p).is_file()]
        elif style_preset.startswith("izumi"):
            ref_list = _default_izumi_refs(base_dir=base_dir, limit=2)
        else:
            ref_list = []

        for ref in ref_list:
            parts.append(
                {
                    "inline_data": {
                        "mime_type": "image/png",
                        "data": base64.b64encode(ref.read_bytes()).decode("ascii"),
                    }
                }
            )

        req_cfg: dict[str, Any] = {"response_modalities": ["IMAGE"]}
        norm_ratio = _normalize_gemini_aspect_ratio(item.get("aspect_ratio", "16:9"))
        if norm_ratio:
            req_cfg["image_config"] = {"aspect_ratio": norm_ratio}
        inline_requests.append(
            {
                "contents": [{"parts": parts, "role": "user"}],
                "config": req_cfg,
            }
        )

    batch_job = client.batches.create(
        model=model_name,
        src=inline_requests,
        config={"display_name": f"imeji-batch-{len(inline_requests)}"},
    )
    return str(batch_job.name)


def _extract_image_bytes_from_response(resp: Any) -> bytes | None:
    if resp is None:
        return None
    # SDK InlinedResponse object
    response_obj = getattr(resp, "response", None) or (resp.get("response") if isinstance(resp, dict) else resp)
    if response_obj is None:
        return None
    parts = getattr(response_obj, "parts", None)
    if parts:
        for part in parts:
            inline = getattr(part, "inline_data", None)
            if inline is not None and getattr(inline, "data", None):
                return bytes(inline.data)
    candidates = getattr(response_obj, "candidates", None) or (
        response_obj.get("candidates") if isinstance(response_obj, dict) else None
    )
    for cand in candidates or []:
        content = getattr(cand, "content", None) or (cand.get("content") if isinstance(cand, dict) else None)
        cand_parts = getattr(content, "parts", None) or (content.get("parts") if isinstance(content, dict) else None)
        for part in cand_parts or []:
            inline = getattr(part, "inline_data", None) or (part.get("inlineData") if isinstance(part, dict) else None)
            if inline is not None:
                data = getattr(inline, "data", None) or (inline.get("data") if isinstance(inline, dict) else None)
                if isinstance(data, (bytes, bytearray)):
                    return bytes(data)
                if isinstance(data, str):
                    return base64.b64decode(data)
    return None


def _default_gemini_batch_poll(job_id: str) -> dict[str, Any]:
    """Poll Gemini Batch API job status and download generated image bytes if succeeded."""
    api_key = os.environ.get("GEMINI_API_KEY")
    if not api_key:
        raise GeneratorError("GEMINI_API_KEY is not set in environment.", error_code="MISSING_API_KEY", status_code=500)
    try:
        from google import genai  # type: ignore
    except ImportError as exc:
        raise GeneratorError("google-genai is not installed. Install with `pip install google-genai`.", error_code="MISSING_SDK", status_code=500) from exc

    client = genai.Client(api_key=api_key)
    job = client.batches.get(name=job_id)
    raw_state = getattr(job.state, "name", None) or str(job.state)

    if raw_state in {"JOB_STATE_FAILED", "JOB_STATE_CANCELLED", "JOB_STATE_EXPIRED"}:
        return {"state": "failed", "error": f"Batch job ended with state {raw_state}", "results": []}

    if raw_state != "JOB_STATE_SUCCEEDED":
        return {"state": "running", "raw_state": raw_state, "results": []}

    results: list[bytes | None] = []
    dest = getattr(job, "dest", None)
    inlined = getattr(dest, "inlined_responses", None) if dest is not None else None
    if inlined:
        for resp in inlined:
            results.append(_extract_image_bytes_from_response(resp))
        return {"state": "succeeded", "results": results}

    file_name = getattr(dest, "file_name", None) if dest is not None else None
    if file_name:
        raw_bytes = client.files.download(file=file_name)
        for line in raw_bytes.decode("utf-8").splitlines():
            line = line.strip()
            if not line:
                continue
            results.append(_extract_image_bytes_from_response(json.loads(line)))
        return {"state": "succeeded", "results": results}

    return {"state": "failed", "error": "Batch job succeeded but contained no destination responses.", "results": []}


def submit_batch_queue(
    conn: sqlite3.Connection,
    *,
    bucket: str | None = None,
    limit: int = 50,
    request_source: str = "system",
    dry_run: bool = True,
    billing_month: str | None = None,
    base_dir: Path = BASE_DIR,
    provider_submit_fn: Callable[[list[dict[str, Any]]], str] | None = None,
) -> dict[str, Any]:
    """Reserve budget and submit queued items to Batch API; auto-release on failure."""
    clauses = ["status = 'queued'"]
    params: list[Any] = []
    if bucket:
        clauses.append("bucket = ?")
        params.append(bucket)
    params.append(limit)

    rows = conn.execute(
        f"SELECT * FROM batch_queue WHERE {' AND '.join(clauses)} ORDER BY priority ASC, created_at ASC LIMIT ?",
        params,
    ).fetchall()

    total_cost = sum(int(r["estimated_cost_vnd"]) for r in rows)
    if dry_run:
        return {
            "dry_run": True,
            "queued_count": len(rows),
            "estimated_cost_vnd": total_cost,
            "queue_ids": [r["queue_id"] for r in rows],
        }

    if not rows:
        return {"dry_run": False, "submitted_count": 0, "estimated_cost_vnd": 0, "provider_batch_job_id": None}

    reserved_entries: list[tuple[str, str, int]] = []
    try:
        for r in rows:
            model_name, api_mode = TIER_TO_MODEL[r["tier"]]
            reserve_budget(
                conn,
                bucket=r["bucket"],
                amount_vnd=int(r["estimated_cost_vnd"]),
                provider_model=model_name,
                api_mode=api_mode,
                request_source=request_source,
                queue_id=r["queue_id"],
                note=f"Batch reserve for {r['concept_id']}",
                billing_month=billing_month,
            )
            reserved_entries.append((r["queue_id"], r["bucket"], int(r["estimated_cost_vnd"])))

        payloads = [json.loads(r["prompt_payload_json"]) for r in rows]
        if provider_submit_fn is not None:
            job_id = provider_submit_fn(payloads)
        else:
            model_name = TIER_TO_MODEL[rows[0]["tier"]][0]
            job_id = _default_gemini_batch_submit(payloads, model_name=model_name, base_dir=base_dir)

        conn.execute("BEGIN IMMEDIATE")
        try:
            for r in rows:
                conn.execute(
                    """
                    UPDATE batch_queue
                    SET status = 'submitted', provider_batch_job_id = ?,
                        updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                    WHERE queue_id = ?
                    """,
                    (job_id, r["queue_id"]),
                )
            conn.execute("COMMIT")
        except Exception:
            conn.execute("ROLLBACK")
            raise

        return {
            "dry_run": False,
            "submitted_count": len(rows),
            "estimated_cost_vnd": total_cost,
            "provider_batch_job_id": job_id,
        }
    except Exception:
        # Rollback reserved ledger entries immediately so budget is never leaked
        for qid, bkt, amt in reserved_entries:
            release_budget(
                conn,
                bucket=bkt,
                amount_vnd=amt,
                request_source=request_source,
                queue_id=qid,
                note="Auto-release on batch submit failure",
                billing_month=billing_month,
            )
            conn.execute(
                "UPDATE batch_queue SET status = 'queued', updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE queue_id = ?",
                (qid,),
            )
        raise


def collect_batch_jobs(
    conn: sqlite3.Connection,
    *,
    job_id: str | None = None,
    billing_month: str | None = None,
    qc_status: str = "pending",
    base_dir: Path = BASE_DIR,
    provider_poll_fn: Callable[[str], dict[str, Any]] | None = None,
) -> dict[str, Any]:
    """Poll submitted Gemini Batch jobs, postprocess results, register assets, or release budget on failure."""
    if job_id:
        rows = conn.execute(
            "SELECT * FROM batch_queue WHERE status = 'submitted' AND provider_batch_job_id = ? ORDER BY created_at ASC",
            (job_id,),
        ).fetchall()
    else:
        rows = conn.execute(
            "SELECT * FROM batch_queue WHERE status = 'submitted' AND provider_batch_job_id IS NOT NULL ORDER BY created_at ASC"
        ).fetchall()

    grouped: dict[str, list[sqlite3.Row]] = {}
    for r in rows:
        jid = str(r["provider_batch_job_id"])
        grouped.setdefault(jid, []).append(r)

    poll_fn = provider_poll_fn or _default_gemini_batch_poll
    summary: dict[str, Any] = {
        "checked_jobs": len(grouped),
        "completed": 0,
        "qc_rejected": 0,
        "failed": 0,
        "in_progress": 0,
        "details": [],
    }

    for jid, job_rows in grouped.items():
        polled = poll_fn(jid)
        state = polled.get("state", "running")
        if state == "running":
            summary["in_progress"] += len(job_rows)
            summary["details"].append({"job_id": jid, "state": "running", "count": len(job_rows)})
            continue

        if state == "failed":
            err = str(polled.get("error") or "Batch job failed")
            for r in job_rows:
                release_budget(
                    conn,
                    bucket=r["bucket"],
                    amount_vnd=int(r["estimated_cost_vnd"]),
                    request_source=r["requested_by"],
                    queue_id=r["queue_id"],
                    note=f"Auto-release on batch failure: {err[:120]}",
                    billing_month=billing_month,
                )
                conn.execute("BEGIN IMMEDIATE")
                try:
                    conn.execute(
                        """
                        UPDATE batch_queue
                        SET status = 'failed', error_message = ?,
                            updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                        WHERE queue_id = ?
                        """,
                        (err, r["queue_id"]),
                    )
                    conn.execute("COMMIT")
                except Exception:
                    conn.execute("ROLLBACK")
                    raise
                summary["failed"] += 1
            summary["details"].append({"job_id": jid, "state": "failed", "error": err, "count": len(job_rows)})
            continue

        results = list(polled.get("results") or [])
        styles = load_styles()
        for idx, r in enumerate(job_rows):
            img_bytes = results[idx] if idx < len(results) else None
            if not img_bytes:
                err_msg = "EMPTY_GENERATION_IN_BATCH"
                conn.execute("BEGIN IMMEDIATE")
                try:
                    conn.execute(
                        """
                        UPDATE batch_queue
                        SET status = 'failed', error_message = ?,
                            updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                        WHERE queue_id = ?
                        """,
                        (err_msg, r["queue_id"]),
                    )
                    conn.execute("COMMIT")
                except Exception:
                    conn.execute("ROLLBACK")
                    raise
                summary["failed"] += 1
                continue

            item = json.loads(r["prompt_payload_json"])
            style_cfg = styles.get(item.get("style_preset", ""), {})
            prompt_used, neg_prompt = _build_prompt(item, style_cfg)
            deriv = "generated_pro" if r["tier"] == "batch_pro" else "generated_batch_flash"
            ingested = ingest_generated_image(
                conn,
                item=item,
                image_bytes=img_bytes,
                derivation_method=deriv,
                prompt_used=prompt_used,
                negative_prompt=neg_prompt or None,
                qc_status=qc_status,
                base_dir=base_dir,
            )

            if ingested["qc_passed"]:
                conn.execute("BEGIN IMMEDIATE")
                try:
                    conn.execute(
                        """
                        UPDATE batch_queue
                        SET status = 'completed', resulting_asset_id = ?,
                            updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                        WHERE queue_id = ?
                        """,
                        (ingested["asset_id"], r["queue_id"]),
                    )
                    conn.execute("COMMIT")
                except Exception:
                    conn.execute("ROLLBACK")
                    raise
                summary["completed"] += 1
            else:
                reason = "; ".join(ingested["qc_report"].get("reasons") or ["QC_FAILED"])
                conn.execute("BEGIN IMMEDIATE")
                try:
                    conn.execute(
                        """
                        UPDATE batch_queue
                        SET status = 'failed', error_message = ?,
                            updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                        WHERE queue_id = ?
                        """,
                        (f"QC_FAILED: {reason}", r["queue_id"]),
                    )
                    conn.execute("COMMIT")
                except Exception:
                    conn.execute("ROLLBACK")
                    raise
                summary["qc_rejected"] += 1

            summary["details"].append({"job_id": jid, "queue_id": r["queue_id"], **ingested})

    return summary


def generate_now(
    conn: sqlite3.Connection,
    item: dict[str, Any],
    *,
    estimate_token: str,
    confirm_spend: bool = False,
    bucket: str = "illustrations",
    tier: str = "realtime_flash",
    request_source: str = "mcp",
    dry_run: bool = True,
    billing_month: str | None = None,
    ref_paths: list[Path] | None = None,
    auto_postprocess: bool = False,
    qc_status: str = "pending",
    base_dir: Path = BASE_DIR,
    provider_generate_fn: Callable[[str, str, str, list[Path] | None], bytes] | None = None,
) -> dict[str, Any]:
    """Immediate single-image generation gated by confirm_spend, estimate_token, and Budget Guard."""
    validate_style_preset(item["style_preset"])
    if tier not in PRICE_VND_PER_IMAGE:
        raise GeneratorError(f"Unsupported tier: {tier}", error_code="INVALID_TIER", status_code=422)

    cost_vnd = PRICE_VND_PER_IMAGE[tier]
    if dry_run:
        return {
            "dry_run": True,
            "tier": tier,
            "bucket": bucket,
            "estimated_cost_vnd": cost_vnd,
            "requires_confirm_spend": True,
        }

    if not confirm_spend:
        raise GeneratorError(
            "confirm_spend=True is required for immediate generation.",
            error_code="CONFIRM_SPEND_REQUIRED",
            status_code=400,
        )

    consume_estimate_token(conn, estimate_token, max_per_call_vnd=PER_CALL_LIMIT_VND)
    model_name, api_mode = TIER_TO_MODEL[tier]

    reserve_budget(
        conn,
        bucket=bucket,
        amount_vnd=cost_vnd,
        provider_model=model_name,
        api_mode=api_mode,
        request_source=request_source,
        note=f"Realtime generate {item['concept_id']}",
        billing_month=billing_month,
    )

    gen_fn = provider_generate_fn or _default_gemini_generate
    try:
        style_cfg = validate_style_preset(item["style_preset"])
        prompt, neg_prompt = _build_prompt(item, style_cfg)
        img_bytes = gen_fn(prompt, model_name, item.get("aspect_ratio", "16:9"), ref_paths)
        result: dict[str, Any] = {
            "dry_run": False,
            "cost_vnd": cost_vnd,
            "model": model_name,
            "image_bytes": img_bytes,
        }
        if auto_postprocess:
            deriv = "generated_pro" if tier == "realtime_pro" else "generated_flash"
            ingested = ingest_generated_image(
                conn,
                item=item,
                image_bytes=img_bytes,
                derivation_method=deriv,
                prompt_used=prompt,
                negative_prompt=neg_prompt or None,
                qc_status=qc_status,
                base_dir=base_dir,
            )
            result.update(ingested)
        return result
    except Exception:
        release_budget(
            conn,
            bucket=bucket,
            amount_vnd=cost_vnd,
            request_source=request_source,
            note="Auto-release on realtime generate failure",
            billing_month=billing_month,
        )
        raise
