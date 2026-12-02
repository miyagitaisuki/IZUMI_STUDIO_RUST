"""2-tier cache manager (exact SHA-256 + raw intermediate blobs + opt-in char_ngram semantic lookup)."""

from __future__ import annotations

import hashlib
import json
import os
import tempfile
from pathlib import Path
from typing import Any

import numpy as np

from ..utils_local import LOCAL_EMBEDDING_MODEL as LOCAL_MODEL_NAME
from ..utils_local import compute_char_ngram_embedding as compute_text_embedding

from .db import DatabaseV2


_LORA_SHA: dict[tuple[str, int, int], str] = {}


def lora_fingerprints(loras: list[dict[str, Any]], loras_dir: Path | None) -> list[dict[str, Any]]:
    """LoRA kèm sha256 của file, để train lại cùng tên (hoặc đổi epoch) không trả hình cũ từ cache.

    File chưa có thì `sha256: None`: provider sd.cpp từ chối sinh (thiếu LoRA), nên khóa này không bao giờ có ảnh.
    """
    out: list[dict[str, Any]] = []
    for item in loras or []:
        entry = dict(item)
        name = str(entry.get("name") or "")
        path = loras_dir / f"{name}.safetensors" if loras_dir and name else None
        if path is not None and path.is_file():
            st = path.stat()
            key = (str(path), st.st_size, st.st_mtime_ns)
            if key not in _LORA_SHA:
                h = hashlib.sha256()
                with path.open("rb") as fh:
                    for chunk in iter(lambda: fh.read(1 << 20), b""):
                        h.update(chunk)
                _LORA_SHA[key] = h.hexdigest()
            entry["sha256"] = _LORA_SHA[key]
        else:
            entry["sha256"] = None
        out.append(entry)
    return out


def compute_exact_hash(params: dict[str, Any]) -> str:
    """Compute deterministic SHA-256 over canonical JSON of generation + postprocess parameters."""
    canonical = json.dumps(params, sort_keys=True, ensure_ascii=False, separators=(",", ":"))
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()


class CacheManager:
    """Handles exact asset cache hits, raw intermediate cache blobs, and opt-in semantic reuse."""

    def __init__(self, db: DatabaseV2, assets_root: Path, *, semantic_threshold: float = 0.90) -> None:
        self._db = db
        self._assets_root = assets_root.resolve()
        self._cache_dir = self._assets_root / "cache"
        self._semantic_threshold = semantic_threshold

    def lookup_exact(self, exact_hash: str, media_kind: str) -> dict[str, Any] | None:
        conn = self._db.connect()
        try:
            row = conn.execute(
                "SELECT * FROM assets WHERE exact_hash = ? AND media_kind = ?",
                (exact_hash, media_kind),
            ).fetchone()
            if row is None:
                return None
            file_path = self._assets_root / str(row["file_relpath"])
            if not file_path.is_file():
                return None
            conn.execute(
                """
                UPDATE assets
                SET usage_count = usage_count + 1,
                    last_used_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                WHERE asset_id = ?
                """,
                (row["asset_id"],),
            )
            conn.commit()
            result = dict(row)
            result["usage_count"] = int(result["usage_count"]) + 1
            return result
        finally:
            conn.close()

    def lookup_semantic(
        self,
        prompt: str,
        *,
        media_kind: str,
        style_preset: str | None = None,
        threshold: float | None = None,
    ) -> dict[str, Any] | None:
        """Opt-in semantic cache lookup using local:char_ngram_256 (disabled by default)."""
        min_sim = self._semantic_threshold if threshold is None else threshold
        q_vec, model_name = compute_text_embedding(prompt)
        conn = self._db.connect()
        try:
            if style_preset:
                rows = conn.execute(
                    """
                    SELECT e.asset_id, e.embedding_blob, e.l2_norm
                    FROM semantic_embeddings e
                    WHERE e.media_kind = ? AND e.style_preset = ? AND e.model_name = ?
                    """,
                    (media_kind, style_preset, model_name),
                ).fetchall()
            else:
                rows = conn.execute(
                    """
                    SELECT e.asset_id, e.embedding_blob, e.l2_norm
                    FROM semantic_embeddings e
                    WHERE e.media_kind = ? AND e.model_name = ?
                    """,
                    (media_kind, model_name),
                ).fetchall()

            best_id: str | None = None
            best_sim = -1.0
            for r in rows:
                vec = np.frombuffer(r["embedding_blob"], dtype="<f4")
                if vec.shape != q_vec.shape:
                    continue
                sim = float(np.dot(q_vec, vec) / max(float(r["l2_norm"]), 1e-12))
                if sim > best_sim:
                    best_sim = sim
                    best_id = str(r["asset_id"])

            if best_id is None or best_sim < min_sim:
                return None

            row = conn.execute("SELECT * FROM assets WHERE asset_id = ?", (best_id,)).fetchone()
            if row is None:
                return None
            file_path = self._assets_root / str(row["file_relpath"])
            if not file_path.is_file():
                return None

            conn.execute(
                """
                UPDATE assets
                SET usage_count = usage_count + 1,
                    last_used_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                WHERE asset_id = ?
                """,
                (best_id,),
            )
            conn.commit()
            result = dict(row)
            result["semantic_similarity"] = round(best_sim, 4)
            return result
        finally:
            conn.close()

    def index_embedding(
        self,
        *,
        asset_id: str,
        media_kind: str,
        style_preset: str | None,
        source_text: str,
    ) -> None:
        vec, model_name = compute_text_embedding(source_text)
        norm = float(np.linalg.norm(vec))
        if norm <= 0.0:
            return
        conn = self._db.connect()
        try:
            conn.execute(
                """
                INSERT OR REPLACE INTO semantic_embeddings (
                    asset_id, media_kind, style_preset, source_text,
                    model_name, dims, embedding_blob, l2_norm
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                """,
                (
                    asset_id,
                    media_kind,
                    style_preset,
                    source_text,
                    model_name or LOCAL_MODEL_NAME,
                    int(vec.size),
                    vec.tobytes(),
                    norm,
                ),
            )
            conn.commit()
        finally:
            conn.close()

    def get_raw_blob(self, cache_key: str) -> bytes | None:
        """Fetch raw pre-postprocess intermediate blob (never duplicates final assets)."""
        conn = self._db.connect()
        try:
            row = conn.execute(
                "SELECT relpath FROM cache_entries WHERE cache_key = ?",
                (cache_key,),
            ).fetchone()
            if row is None:
                return None
            blob_path = self._assets_root / str(row["relpath"])
            if not blob_path.is_file():
                conn.execute("DELETE FROM cache_entries WHERE cache_key = ?", (cache_key,))
                conn.commit()
                return None
            conn.execute(
                "UPDATE cache_entries SET last_hit_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now') WHERE cache_key = ?",
                (cache_key,),
            )
            conn.commit()
            return blob_path.read_bytes()
        finally:
            conn.close()

    def put_raw_blob(self, cache_key: str, data: bytes) -> str:
        """Atomically store raw pre-postprocess intermediate blob in assets/cache/{sha[:2]}/{sha}.bin."""
        sub = self._cache_dir / cache_key[:2]
        sub.mkdir(parents=True, exist_ok=True)
        final_path = sub / f"{cache_key}.bin"
        relpath = f"cache/{cache_key[:2]}/{cache_key}.bin"

        fd, tmp_name = tempfile.mkstemp(dir=str(sub), prefix=".tmp_", suffix=".bin")
        try:
            with os.fdopen(fd, "wb") as fh:
                fh.write(data)
            os.replace(tmp_name, final_path)
        except Exception:
            Path(tmp_name).unlink(missing_ok=True)
            raise

        conn = self._db.connect()
        try:
            conn.execute(
                """
                INSERT OR REPLACE INTO cache_entries (cache_key, relpath, size_bytes, last_hit_at)
                VALUES (?, ?, ?, strftime('%Y-%m-%dT%H:%M:%SZ', 'now'))
                """,
                (cache_key, relpath, len(data)),
            )
            conn.commit()
        finally:
            conn.close()
        return relpath
