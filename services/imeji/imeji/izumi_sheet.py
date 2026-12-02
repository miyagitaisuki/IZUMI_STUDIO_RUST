"""Danh mục nhân vật Izumi và lập kế hoạch sprite sheet: dùng chung cho REST API (server.py) và MCP (mcp_server.py)."""

from __future__ import annotations

import json
import sqlite3
from pathlib import Path
from typing import Any

from .generator import enqueue_batch_items, estimate_generation_cost


def izumi_catalog(base_dir: Path, outfit: str | None = None, include_layers: bool = True) -> dict[str, Any]:
    """Mọi trang phục, biểu cảm và lớp ghép của Izumi đang có (0 VND)."""
    izumi_root = base_dir / "assets" / "characters" / "izumi"
    outfits_dir = izumi_root / "outfits"
    layers_dir = izumi_root / "layers"

    catalog: dict[str, list[str]] = {}
    if outfits_dir.exists():
        for d in sorted(outfits_dir.iterdir()):
            if d.is_dir() and (outfit is None or d.name == outfit):
                catalog[d.name] = sorted(
                    f.name for f in d.iterdir() if f.is_file() and f.suffix.lower() in {".png", ".webp"}
                )

    result: dict[str, Any] = {"cost_vnd": 0, "outfits": catalog}
    if include_layers and layers_dir.exists():
        slots_file = layers_dir / "slots.json"
        result["layers"] = {
            "slots": json.loads(slots_file.read_text(encoding="utf-8")) if slots_file.exists() else None,
            "files": sorted(f.relative_to(layers_dir).as_posix() for f in layers_dir.rglob("*") if f.is_file()),
        }
    return result


def plan_izumi_sheet(
    conn: sqlite3.Connection,
    base_dir: Path,
    outfit_name: str,
    expressions: list[str],
    background: str = "chroma_green",
    submit_to_batch: bool = True,
    request_source: str = "mcp",
) -> dict[str, Any]:
    """Ước tính (và xếp hàng lô) một sprite sheet Izumi nhiều biểu cảm (1-9 ô)."""
    if not (1 <= len(expressions) <= 9):
        return {"error_code": "INVALID_EXPRESSION_COUNT", "detail": "Provide 1 to 9 expressions per sheet."}
    item = {
        "concept_id": f"izumi:{outfit_name}_sheet",
        "style_preset": "izumi_chibi_v2",
        "aspect_ratio": "1432x2000",
        "prompt_hint": f"Sprite sheet for Izumi outfit '{outfit_name}' expressions={expressions}, bg={background}",
    }
    est = estimate_generation_cost(
        conn, [item], tier="batch_pro", bucket="izumi", request_source=request_source, create_token=True,
        base_dir=base_dir,
    )
    if submit_to_batch and est["need_generation"] > 0:
        queued = enqueue_batch_items(
            conn, [item], estimate_token=est["estimate_token"], bucket="izumi", tier="batch_pro",
            request_source=request_source, dry_run=False, base_dir=base_dir,
        )
        return {"estimate": est, "queued": queued}
    return {"estimate": est, "queued": None}
