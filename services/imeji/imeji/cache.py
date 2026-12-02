"""2-tier asset cache (Exact Hash + Semantic Embeddings) and 4-step 0-VND resolver."""

from __future__ import annotations

import hashlib
import sqlite3
from pathlib import Path
from typing import Any, Callable

import numpy as np
from PIL import Image

from .config import ASSETS_DIR, BASE_DIR, SEMANTIC_THRESHOLD_DEFAULT
from .db import new_id


def normalize_alias_key(raw_key: str) -> str:
    return " ".join(raw_key.strip().lower().split())


def compute_exact_hash(
    concept_id: str,
    style_preset: str,
    aspect_ratio: str,
    variant_key: str = "default",
) -> str:
    payload = f"{concept_id}|{style_preset}|{aspect_ratio}|{variant_key}"
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def add_alias(
    conn: sqlite3.Connection,
    alias_key: str,
    canonical_concept_id: str,
    source_system: str = "manual",
    raw_label: str | None = None,
    confidence: float = 1.0,
) -> None:
    norm_key = normalize_alias_key(alias_key)
    conn.execute("BEGIN IMMEDIATE")
    try:
        conn.execute(
            """
            INSERT OR REPLACE INTO concept_aliases (
                alias_key, canonical_concept_id, source_system, raw_label, confidence
            ) VALUES (?, ?, ?, ?, ?)
            """,
            (norm_key, canonical_concept_id, source_system, raw_label, confidence),
        )
        conn.execute("COMMIT")
    except Exception:
        conn.execute("ROLLBACK")
        raise


def resolve_alias(conn: sqlite3.Connection, raw_key: str) -> str:
    norm_key = normalize_alias_key(raw_key)
    row = conn.execute(
        "SELECT canonical_concept_id FROM concept_aliases WHERE alias_key = ?",
        (norm_key,),
    ).fetchone()
    return str(row["canonical_concept_id"]) if row is not None else raw_key.strip()


def register_asset(
    conn: sqlite3.Connection,
    *,
    concept_id: str,
    asset_type: str,
    style_preset: str,
    aspect_ratio: str,
    derivation_method: str,
    width: int,
    height: int,
    variant_key: str = "default",
    parent_asset_id: str | None = None,
    prompt_used: str | None = None,
    negative_prompt: str | None = None,
    png_relpath: str | None = None,
    webp_relpath: str | None = None,
    media_relpath: str | None = None,
    mime_type: str | None = None,
    duration_ms: int = 0,
    png_bytes: int = 0,
    webp_bytes: int = 0,
    phash: str | None = None,
    anchor_meta_json: str | None = None,
    qc_status: str = "pending",
    tags: list[str] | None = None,
    asset_id: str | None = None,
) -> str:
    """Insert a new asset record and optional tags."""
    aid = asset_id or new_id("ast")
    exact_hash = compute_exact_hash(concept_id, style_preset, aspect_ratio, variant_key)
    conn.execute("BEGIN IMMEDIATE")
    try:
        conn.execute(
            """
            INSERT INTO assets (
                asset_id, concept_id, exact_hash, phash, asset_type,
                style_preset, aspect_ratio, variant_key, parent_asset_id,
                derivation_method, prompt_used, negative_prompt,
                png_relpath, webp_relpath, media_relpath, mime_type, duration_ms,
                width, height, png_bytes, webp_bytes,
                anchor_meta_json, qc_status
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                aid, concept_id, exact_hash, phash, asset_type,
                style_preset, aspect_ratio, variant_key, parent_asset_id,
                derivation_method, prompt_used, negative_prompt,
                png_relpath, webp_relpath, media_relpath, mime_type, duration_ms,
                width, height, png_bytes, webp_bytes,
                anchor_meta_json, qc_status,
            ),
        )
        for tag in tags or []:
            clean_tag = tag.strip()
            if clean_tag:
                conn.execute(
                    "INSERT OR IGNORE INTO asset_tags (asset_id, tag) VALUES (?, ?)",
                    (aid, clean_tag),
                )
        conn.execute("COMMIT")
        return aid
    except Exception:
        conn.execute("ROLLBACK")
        raise


def save_embedding(
    conn: sqlite3.Connection,
    *,
    asset_id: str,
    concept_id: str,
    style_preset: str,
    source_text: str,
    vector: np.ndarray | list[float],
    model_name: str = "local:multilingual-e5-small",
) -> None:
    arr = np.asarray(vector, dtype="<f4")
    if arr.ndim != 1 or arr.size == 0:
        raise ValueError("Embedding vector must be a non-empty 1D array.")
    norm = float(np.linalg.norm(arr))
    if norm <= 0.0:
        raise ValueError("Embedding vector norm must be positive.")

    conn.execute("BEGIN IMMEDIATE")
    try:
        conn.execute(
            """
            INSERT OR REPLACE INTO semantic_embeddings (
                asset_id, concept_id, style_preset, source_text,
                model_name, dims, embedding_blob, l2_norm
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (asset_id, concept_id, style_preset, source_text, model_name, int(arr.size), arr.tobytes(), norm),
        )
        conn.execute("COMMIT")
    except Exception:
        conn.execute("ROLLBACK")
        raise


def _default_smart_crop(
    master_row: sqlite3.Row,
    target_ratio: str,
    base_dir: Path = BASE_DIR,
) -> dict[str, Any] | None:
    """Center-crop a 16:9 master image to 1:1 or 4:3 at 0 VND."""
    rel = master_row["png_relpath"] or master_row["webp_relpath"]
    if not rel:
        return None
    src_path = base_dir / rel
    if not src_path.exists():
        return None

    ratio_map = {"1:1": (1, 1), "4:3": (4, 3)}
    if target_ratio not in ratio_map:
        return None
    rw, rh = ratio_map[target_ratio]

    with Image.open(src_path) as img:
        w, h = img.size
        target_w = min(w, int(round(h * rw / rh)))
        target_h = min(h, int(round(target_w * rh / rw)))
        left = (w - target_w) // 2
        top = (h - target_h) // 2
        cropped = img.crop((left, top, left + target_w, top + target_h))

        slug = master_row["concept_id"].replace(":", "_")
        ratio_tag = target_ratio.replace(":", "x")
        out_dir = ASSETS_DIR / "illustrations"
        if base_dir != BASE_DIR:
            out_dir = base_dir / "assets" / "illustrations"
        out_dir.mkdir(parents=True, exist_ok=True)

        png_path = out_dir / f"{slug}_{ratio_tag}.png"
        webp_path = out_dir / f"{slug}_{ratio_tag}.webp"
        cropped.save(png_path, format="PNG")
        cropped.save(webp_path, format="WEBP", quality=88)

        return {
            "width": target_w,
            "height": target_h,
            "png_relpath": png_path.relative_to(base_dir).as_posix(),
            "webp_relpath": webp_path.relative_to(base_dir).as_posix(),
            "png_bytes": png_path.stat().st_size,
            "webp_bytes": webp_path.stat().st_size,
        }


def _row_to_dict(row: sqlite3.Row) -> dict[str, Any]:
    return {k: row[k] for k in row.keys()}


def _touch_asset_usage(conn: sqlite3.Connection, asset_id: str) -> None:
    conn.execute(
        """
        UPDATE assets
        SET usage_count = usage_count + 1,
            last_used_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
        WHERE asset_id = ?
        """,
        (asset_id,),
    )


def resolve_asset_0vnd(
    conn: sqlite3.Connection,
    *,
    concept_id: str,
    style_preset: str,
    aspect_ratio: str,
    variant_key: str = "default",
    query_embedding: np.ndarray | list[float] | None = None,
    semantic_threshold: float = SEMANTIC_THRESHOLD_DEFAULT,
    allow_smart_crop: bool = True,
    source_system: str = "opencut",
    base_dir: Path = BASE_DIR,
    smart_crop_fn: Callable[[sqlite3.Row, str, Path], dict[str, Any] | None] | None = None,
) -> dict[str, Any] | None:
    """4-step 0-VND asset resolver: alias -> exact hash -> smart crop -> semantic cache."""
    # Step 1: Normalize via concept_aliases
    canonical_id = resolve_alias(conn, concept_id)

    # Step 2: Exact Hash Cache (Tier 1)
    exact_hash = compute_exact_hash(canonical_id, style_preset, aspect_ratio, variant_key)
    row = conn.execute(
        "SELECT * FROM assets WHERE exact_hash = ? AND qc_status = 'approved'",
        (exact_hash,),
    ).fetchone()
    if row is not None:
        _touch_asset_usage(conn, row["asset_id"])
        return {
            "resolution_source": "exact_hash",
            "cost_vnd": 0,
            "similarity": 1.0,
            "asset": _row_to_dict(row),
        }

    # Step 3: Smart-crop 0 VND from 16:9 master -> 1:1 or 4:3
    if allow_smart_crop and aspect_ratio in {"1:1", "4:3"}:
        master_hash = compute_exact_hash(canonical_id, style_preset, "16:9", variant_key)
        master_row = conn.execute(
            "SELECT * FROM assets WHERE exact_hash = ? AND qc_status = 'approved'",
            (master_hash,),
        ).fetchone()
        if master_row is not None:
            crop_fn = smart_crop_fn or _default_smart_crop
            crop_info = crop_fn(master_row, aspect_ratio, base_dir)
            if crop_info is not None:
                child_id = register_asset(
                    conn,
                    concept_id=canonical_id,
                    asset_type=master_row["asset_type"],
                    style_preset=style_preset,
                    aspect_ratio=aspect_ratio,
                    variant_key=variant_key,
                    parent_asset_id=master_row["asset_id"],
                    derivation_method="smart_crop",
                    width=int(crop_info["width"]),
                    height=int(crop_info["height"]),
                    png_relpath=crop_info.get("png_relpath"),
                    webp_relpath=crop_info.get("webp_relpath"),
                    png_bytes=int(crop_info.get("png_bytes", 0)),
                    webp_bytes=int(crop_info.get("webp_bytes", 0)),
                    qc_status="approved",
                )
                child_row = conn.execute("SELECT * FROM assets WHERE asset_id = ?", (child_id,)).fetchone()
                return {
                    "resolution_source": "smart_crop_from_16_9",
                    "cost_vnd": 0,
                    "similarity": 1.0,
                    "asset": _row_to_dict(child_row),
                }

    # Step 4: Semantic Embedding Cache (Tier 2, same style_preset)
    if query_embedding is not None:
        q_vec = np.asarray(query_embedding, dtype="<f4")
        q_norm = float(np.linalg.norm(q_vec))
        if q_norm > 0.0:
            candidates = conn.execute(
                """
                SELECT e.embedding_blob, e.l2_norm, e.dims, a.*
                FROM semantic_embeddings e
                JOIN assets a ON a.asset_id = e.asset_id
                WHERE e.style_preset = ? AND a.qc_status = 'approved' AND e.dims = ?
                """,
                (style_preset, int(q_vec.size)),
            ).fetchall()

            best_row: sqlite3.Row | None = None
            best_sim = -1.0
            for cand in candidates:
                c_vec = np.frombuffer(cand["embedding_blob"], dtype="<f4")
                sim = float(np.dot(q_vec, c_vec) / (q_norm * float(cand["l2_norm"])))
                if sim > best_sim:
                    best_sim = sim
                    best_row = cand

            if best_row is not None and best_sim >= semantic_threshold:
                # Auto-register alias for future O(1) Tier 1 hits
                if normalize_alias_key(concept_id) != normalize_alias_key(best_row["concept_id"]):
                    add_alias(
                        conn,
                        alias_key=concept_id,
                        canonical_concept_id=best_row["concept_id"],
                        source_system=source_system,
                        raw_label=concept_id,
                        confidence=min(1.0, round(best_sim, 4)),
                    )
                _touch_asset_usage(conn, best_row["asset_id"])
                asset_dict = {k: best_row[k] for k in best_row.keys() if k not in {"embedding_blob", "l2_norm", "dims"}}
                return {
                    "resolution_source": "semantic_cache",
                    "cost_vnd": 0,
                    "similarity": round(best_sim, 4),
                    "asset": asset_dict,
                }

    return None


def search_assets(
    conn: sqlite3.Connection,
    *,
    query: str | None = None,
    concept_id: str | None = None,
    asset_type: str | None = None,
    tags: list[str] | None = None,
    style_preset: str | None = None,
    qc_status: str | None = "approved",
    limit: int = 5,
) -> list[dict[str, Any]]:
    """Search assets by concept_id, asset_type, tags, style_preset, qc_status, or keyword."""
    clauses: list[str] = ["1=1"]
    params: list[Any] = []
    if qc_status and qc_status != "all":
        clauses.append("a.qc_status = ?")
        params.append(qc_status)
    if asset_type and asset_type != "all":
        clauses.append("a.asset_type = ?")
        params.append(asset_type)

    if concept_id:
        canonical = resolve_alias(conn, concept_id)
        clauses.append("a.concept_id = ?")
        params.append(canonical)
    if style_preset:
        clauses.append("a.style_preset = ?")
        params.append(style_preset)
    if query:
        like = f"%{query.strip()}%"
        clauses.append("(a.concept_id LIKE ? OR COALESCE(a.prompt_used, '') LIKE ?)")
        params.extend([like, like])
    if tags:
        placeholders = ", ".join("?" for _ in tags)
        clauses.append(
            f"EXISTS (SELECT 1 FROM asset_tags t WHERE t.asset_id = a.asset_id AND t.tag IN ({placeholders}))"
        )
        params.extend(tags)

    sql = f"""
        SELECT a.*
        FROM assets a
        WHERE {' AND '.join(clauses)}
        ORDER BY a.usage_count DESC, a.created_at DESC
        LIMIT ?
    """
    params.append(limit)
    rows = conn.execute(sql, params).fetchall()
    return [_row_to_dict(r) for r in rows]
