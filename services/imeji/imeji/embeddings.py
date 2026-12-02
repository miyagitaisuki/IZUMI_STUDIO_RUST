"""0-VND local text embedding and semantic cache indexing for imeji."""

from __future__ import annotations

import hashlib
import re
import sqlite3
from typing import Any

import numpy as np

from .cache import save_embedding

LOCAL_MODEL_NAME = "local:char_ngram_256"
DEFAULT_DIMS = 256


def _normalize_text(text: str) -> str:
    return " ".join(text.strip().lower().split())


def compute_text_embedding(text: str, *, dims: int = DEFAULT_DIMS) -> tuple[np.ndarray, str]:
    """Compute a deterministic L2-normalized 256-dim character+token n-gram embedding (0 VND)."""
    norm_text = _normalize_text(text)
    vec = np.zeros(dims, dtype="<f4")
    if not norm_text:
        vec[0] = 1.0
        return vec, LOCAL_MODEL_NAME

    tokens = re.findall(r"[a-z0-9\u3040-\u30ff\u4e00-\u9fff]+", norm_text)
    features: list[tuple[str, float]] = []
    for tok in tokens:
        features.append((f"w:{tok}", 2.0))
        padded = f"^{tok}$"
        for i in range(max(1, len(padded) - 2)):
            features.append((f"c3:{padded[i:i+3]}", 1.0))

    if not features:
        features.append((f"raw:{norm_text}", 1.0))

    for feat, weight in features:
        digest = hashlib.blake2b(feat.encode("utf-8"), digest_size=8).digest()
        h = int.from_bytes(digest, "little")
        idx = h % dims
        sign = 1.0 if ((h >> 8) & 1) == 0 else -1.0
        vec[idx] += sign * weight

    norm = float(np.linalg.norm(vec))
    if norm > 0.0:
        vec /= norm
    else:
        vec[0] = 1.0
    return vec, LOCAL_MODEL_NAME


def index_asset_embedding(
    conn: sqlite3.Connection,
    *,
    asset_id: str,
    concept_id: str,
    style_preset: str,
    source_text: str,
) -> None:
    vec, model_name = compute_text_embedding(source_text)
    save_embedding(
        conn,
        asset_id=asset_id,
        concept_id=concept_id,
        style_preset=style_preset,
        source_text=source_text,
        vector=vec,
        model_name=model_name,
    )


def backfill_embeddings(conn: sqlite3.Connection, *, style_preset: str | None = None) -> dict[str, Any]:
    """Index all approved assets that do not yet have a local embedding."""
    clauses = ["a.qc_status = 'approved'"]
    params: list[Any] = [LOCAL_MODEL_NAME]
    if style_preset:
        clauses.append("a.style_preset = ?")
        params.append(style_preset)

    rows = conn.execute(
        f"""
        SELECT a.asset_id, a.concept_id, a.style_preset, a.prompt_used
        FROM assets a
        LEFT JOIN semantic_embeddings e
          ON e.asset_id = a.asset_id AND e.model_name = ?
        WHERE {' AND '.join(clauses)} AND e.embedding_id IS NULL
        """,
        params,
    ).fetchall()

    indexed = 0
    for r in rows:
        src = " ".join(filter(None, [str(r["concept_id"]), str(r["prompt_used"] or "")])).strip()
        index_asset_embedding(
            conn,
            asset_id=str(r["asset_id"]),
            concept_id=str(r["concept_id"]),
            style_preset=str(r["style_preset"]),
            source_text=src,
        )
        indexed += 1

    return {"model_name": LOCAL_MODEL_NAME, "indexed": indexed}
