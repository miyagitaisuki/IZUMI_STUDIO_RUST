"""Atomic local asset store, portable JSON sidecars, deletion, and LRU/orphan GC."""

from __future__ import annotations

import json
import os
import sqlite3
import tempfile
import time
from pathlib import Path
from typing import Any

from .db import DatabaseV2, new_v2_id


def _retry_win_fs(fn, *args, retries: int = 3, delay_sec: float = 0.025) -> None:
    """Retry brief Windows Defender / file-handle sharing locks (WinError 5 / 32)."""
    for attempt in range(retries):
        try:
            fn(*args)
            return
        except PermissionError:
            if attempt + 1 >= retries:
                raise
            time.sleep(delay_sec * (attempt + 1))


def atomic_write_bytes(target: Path, data: bytes) -> int:
    """Atomically write bytes to target using a sibling temp file and os.replace."""
    target.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(dir=str(target.parent), prefix=".tmp_", suffix=target.suffix)
    try:
        with os.fdopen(fd, "wb") as fh:
            fh.write(data)
        _retry_win_fs(os.replace, tmp_name, target)
        return len(data)
    except Exception:
        try:
            Path(tmp_name).unlink(missing_ok=True)
        except OSError:
            pass
        raise


class AssetStore:
    """Manages assets/{images,audio,cache,metadata/items,thumbnails} and SQLite metadata."""

    def __init__(self, db: DatabaseV2, assets_root: Path) -> None:
        self._db = db
        self.assets_root = assets_root.resolve()
        self.images_dir = self.assets_root / "images"
        self.audio_dir = self.assets_root / "audio"
        self.cache_dir = self.assets_root / "cache"
        self.metadata_items_dir = self.assets_root / "metadata" / "items"
        self.thumbnails_dir = self.assets_root / "thumbnails"

    def ensure_dirs(self) -> None:
        for d in (
            self.images_dir,
            self.audio_dir,
            self.cache_dir,
            self.metadata_items_dir,
            self.thumbnails_dir,
        ):
            d.mkdir(parents=True, exist_ok=True)

    def resolve_safe(self, relpath: str) -> Path:
        candidate = (self.assets_root / relpath).resolve()
        if self.assets_root not in candidate.parents and candidate != self.assets_root:
            raise ValueError(f"Path escapes assets_root: {relpath}")
        return candidate

    def save_asset(
        self,
        *,
        media_kind: str,
        asset_kind: str,
        exact_hash: str,
        provider: str,
        model: str,
        style_preset: str | None,
        prompt: str,
        negative_prompt: str | None,
        seed_used: int,
        file_bytes_data: bytes,
        fmt: str,
        mime_type: str,
        thumb_bytes_data: bytes | None = None,
        thumb_ext: str = "webp",
        width: int = 0,
        height: int = 0,
        duration_ms: int = 0,
        sample_rate: int = 0,
        channels: int = 0,
        loopable: bool = False,
        tags: list[str] | None = None,
        meta: dict[str, Any] | None = None,
        asset_id: str | None = None,
    ) -> dict[str, Any]:
        """Atomically persist final asset, thumbnail, JSON sidecar, and SQLite metadata."""
        self.ensure_dirs()
        prefix = "img" if media_kind == "image" else "aud"
        aid = asset_id or new_v2_id(prefix)

        subdir = "images" if media_kind == "image" else "audio"
        file_relpath = f"{subdir}/{aid}.{fmt}"
        file_path = self.resolve_safe(file_relpath)

        thumb_relpath: str | None = None
        thumb_path: Path | None = None
        if thumb_bytes_data is not None:
            thumb_tag = "thumb" if media_kind == "image" else "wave"
            thumb_relpath = f"thumbnails/{aid}_{thumb_tag}.{thumb_ext}"
            thumb_path = self.resolve_safe(thumb_relpath)

        sidecar_relpath = f"metadata/items/{aid}.json"
        sidecar_path = self.resolve_safe(sidecar_relpath)

        written_paths: list[Path] = []
        try:
            nbytes = atomic_write_bytes(file_path, file_bytes_data)
            written_paths.append(file_path)
            if thumb_path is not None and thumb_bytes_data is not None:
                atomic_write_bytes(thumb_path, thumb_bytes_data)
                written_paths.append(thumb_path)

            sidecar_payload = {
                "asset_id": aid,
                "media_kind": media_kind,
                "asset_kind": asset_kind,
                "exact_hash": exact_hash,
                "provider": provider,
                "model": model,
                "style_preset": style_preset,
                "prompt": prompt,
                "negative_prompt": negative_prompt,
                "seed_used": seed_used,
                "file_relpath": file_relpath,
                "thumb_relpath": thumb_relpath,
                "mime_type": mime_type,
                "format": fmt,
                "file_bytes": nbytes,
                "width": width,
                "height": height,
                "duration_ms": duration_ms,
                "sample_rate": sample_rate,
                "channels": channels,
                "loopable": loopable,
                "tags": tags or [],
                "meta": meta or {},
            }
            atomic_write_bytes(
                sidecar_path,
                json.dumps(sidecar_payload, indent=2, ensure_ascii=False).encode("utf-8"),
            )
            written_paths.append(sidecar_path)

            conn = self._db.connect()
            try:
                conn.execute(
                    """
                    INSERT INTO assets (
                        asset_id, media_kind, asset_kind, exact_hash, provider, model,
                        style_preset, prompt, negative_prompt, seed_used,
                        file_relpath, thumb_relpath, sidecar_relpath, mime_type, format,
                        file_bytes, width, height, duration_ms, sample_rate, channels,
                        loopable, meta_json
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    """,
                    (
                        aid,
                        media_kind,
                        asset_kind,
                        exact_hash,
                        provider,
                        model,
                        style_preset,
                        prompt,
                        negative_prompt,
                        seed_used,
                        file_relpath,
                        thumb_relpath,
                        sidecar_relpath,
                        mime_type,
                        fmt,
                        nbytes,
                        width,
                        height,
                        duration_ms,
                        sample_rate,
                        channels,
                        1 if loopable else 0,
                        json.dumps(meta or {}, ensure_ascii=False),
                    ),
                )
                for tag in tags or []:
                    clean = tag.strip()
                    if clean:
                        conn.execute(
                            "INSERT OR IGNORE INTO asset_tags (asset_id, tag) VALUES (?, ?)",
                            (aid, clean),
                        )
                conn.commit()
                row = conn.execute("SELECT * FROM assets WHERE asset_id = ?", (aid,)).fetchone()
                return dict(row) if row is not None else sidecar_payload
            except sqlite3.IntegrityError:
                # Race condition on identical exact_hash -> clean up newly written duplicate files and return existing
                for p in written_paths:
                    p.unlink(missing_ok=True)
                existing = conn.execute(
                    "SELECT * FROM assets WHERE exact_hash = ?",
                    (exact_hash,),
                ).fetchone()
                if existing is not None:
                    return dict(existing)
                raise
            finally:
                conn.close()
        except Exception:
            for p in written_paths:
                p.unlink(missing_ok=True)
            raise

    def get_asset(self, asset_id: str, *, media_kind: str | None = None, bump_usage: bool = False) -> dict[str, Any] | None:
        conn = self._db.connect()
        try:
            if media_kind:
                row = conn.execute(
                    "SELECT * FROM assets WHERE asset_id = ? AND media_kind = ?",
                    (asset_id, media_kind),
                ).fetchone()
            else:
                row = conn.execute(
                    "SELECT * FROM assets WHERE asset_id = ?",
                    (asset_id,),
                ).fetchone()
            if row is None:
                return None
            if bump_usage:
                conn.execute(
                    """
                    UPDATE assets
                    SET usage_count = usage_count + 1,
                        last_used_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                    WHERE asset_id = ?
                    """,
                    (asset_id,),
                )
                conn.commit()
                row = conn.execute("SELECT * FROM assets WHERE asset_id = ?", (asset_id,)).fetchone()
            return dict(row) if row is not None else None
        finally:
            conn.close()

    def list_assets(
        self,
        *,
        media_kind: str | None = None,
        asset_kind: str | None = None,
        query: str | None = None,
        tag: str | None = None,
        loopable: bool | None = None,
        limit: int = 50,
        offset: int = 0,
    ) -> list[dict[str, Any]]:
        """List stored v2 assets with optional filtering by media_kind, asset_kind, query, tag, and loopable."""
        clauses: list[str] = []
        params: list[Any] = []
        join_sql = ""

        if tag:
            join_sql = "JOIN asset_tags t ON t.asset_id = a.asset_id"
            clauses.append("t.tag = ?")
            params.append(tag.strip())
        if media_kind:
            clauses.append("a.media_kind = ?")
            params.append(media_kind)
        if asset_kind and asset_kind != "all":
            clauses.append("a.asset_kind = ?")
            params.append(asset_kind)
        if loopable is not None:
            clauses.append("a.loopable = ?")
            params.append(1 if loopable else 0)
        if query:
            q = f"%{query.strip().lower()}%"
            clauses.append("(LOWER(a.prompt) LIKE ? OR LOWER(COALESCE(a.style_preset, '')) LIKE ? OR LOWER(a.asset_id) LIKE ?)")
            params.extend([q, q, q])

        where_sql = f"WHERE {' AND '.join(clauses)}" if clauses else ""
        safe_limit = max(1, min(int(limit), 200))
        safe_offset = max(0, int(offset))

        conn = self._db.connect()
        try:
            rows = conn.execute(
                f"""
                SELECT a.*
                FROM assets a
                {join_sql}
                {where_sql}
                ORDER BY a.created_at DESC
                LIMIT ? OFFSET ?
                """,
                (*params, safe_limit, safe_offset),
            ).fetchall()

            results: list[dict[str, Any]] = []
            for r in rows:
                item = dict(r)
                item["loopable"] = bool(item.get("loopable"))
                if isinstance(item.get("meta_json"), str):
                    try:
                        item["meta"] = json.loads(item.pop("meta_json"))
                    except json.JSONDecodeError:
                        item["meta"] = {}
                tag_rows = conn.execute(
                    "SELECT tag FROM asset_tags WHERE asset_id = ? ORDER BY tag ASC",
                    (item["asset_id"],),
                ).fetchall()
                item["tags"] = [str(tr["tag"]) for tr in tag_rows]
                results.append(item)
            return results
        finally:
            conn.close()

    def delete_asset(self, asset_id: str, *, media_kind: str | None = None) -> dict[str, Any] | None:
        conn = self._db.connect()
        try:
            if media_kind:
                row = conn.execute(
                    "SELECT * FROM assets WHERE asset_id = ? AND media_kind = ?",
                    (asset_id, media_kind),
                ).fetchone()
            else:
                row = conn.execute("SELECT * FROM assets WHERE asset_id = ?", (asset_id,)).fetchone()
            if row is None:
                return None

            paths_to_remove: list[Path] = []
            for col in ("file_relpath", "thumb_relpath", "sidecar_relpath"):
                rel = row[col]
                if not rel:
                    continue
                try:
                    paths_to_remove.append(self.resolve_safe(str(rel)))
                except ValueError:
                    continue

            # Delete SQLite metadata FIRST so transient Windows file locks never leave ghost DB rows
            conn.execute("DELETE FROM assets WHERE asset_id = ?", (asset_id,))
            conn.commit()
        finally:
            conn.close()

        freed_bytes = 0
        for p in paths_to_remove:
            if p.is_file():
                sz = p.stat().st_size
                try:
                    _retry_win_fs(p.unlink)
                    freed_bytes += sz
                except OSError:
                    pass  # Any momentarily locked file will be swept by /system/gc
        return {"deleted": True, "asset_id": asset_id, "freed_bytes": freed_bytes}

    def run_gc(
        self,
        *,
        max_cache_mb: int = 2048,
        delete_orphans: bool = True,
        dry_run: bool = False,
        exclude_dirs: tuple[Path, ...] = (),
    ) -> dict[str, Any]:
        """Evict LRU cache_entries exceeding max_cache_mb and optionally sweep orphaned files."""
        self.ensure_dirs()
        max_bytes = max(0, max_cache_mb) * 1024 * 1024
        evicted_entries = 0
        removed_orphans = 0
        freed_bytes = 0
        excluded_resolved = tuple(d.resolve() for d in exclude_dirs)

        conn = self._db.connect()
        try:
            cache_rows = conn.execute(
                "SELECT cache_key, relpath, size_bytes FROM cache_entries ORDER BY last_hit_at ASC"
            ).fetchall()
            total_cache = sum(int(r["size_bytes"]) for r in cache_rows)
            for r in cache_rows:
                if total_cache <= max_bytes:
                    break
                p = self.resolve_safe(str(r["relpath"]))
                sz = p.stat().st_size if p.is_file() else int(r["size_bytes"])
                if not dry_run:
                    p.unlink(missing_ok=True)
                    conn.execute("DELETE FROM cache_entries WHERE cache_key = ?", (r["cache_key"],))
                total_cache -= int(r["size_bytes"])
                evicted_entries += 1
                freed_bytes += sz

            if delete_orphans:
                referenced: set[Path] = set()
                for row in conn.execute("SELECT file_relpath, thumb_relpath, sidecar_relpath FROM assets").fetchall():
                    for col in ("file_relpath", "thumb_relpath", "sidecar_relpath"):
                        if row[col]:
                            referenced.add(self.resolve_safe(str(row[col])))
                for row in conn.execute("SELECT relpath FROM cache_entries").fetchall():
                    referenced.add(self.resolve_safe(str(row["relpath"])))

                scan_dirs = (self.images_dir, self.audio_dir, self.thumbnails_dir, self.metadata_items_dir, self.cache_dir)
                for sdir in scan_dirs:
                    if not sdir.is_dir():
                        continue
                    for f in sdir.rglob("*"):
                        if not f.is_file():
                            continue
                        # Never delete active atomic temp files, log files, or excluded cache dirs
                        if f.name.startswith(".tmp_") or f.suffix == ".log":
                            continue
                        resolved = f.resolve()
                        if any(ex == resolved or ex in resolved.parents for ex in excluded_resolved):
                            continue
                        if resolved not in referenced:
                            sz = resolved.stat().st_size
                            if not dry_run:
                                resolved.unlink(missing_ok=True)
                            removed_orphans += 1
                            freed_bytes += sz

            if not dry_run:
                conn.commit()
        finally:
            conn.close()

        return {
            "dry_run": dry_run,
            "evicted_cache_entries": evicted_entries,
            "removed_orphan_files": removed_orphans,
            "freed_bytes": freed_bytes,
        }
