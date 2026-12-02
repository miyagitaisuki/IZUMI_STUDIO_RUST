"""QBank N5-N4 illustration planner and batch queue bridge for imeji."""

from __future__ import annotations

import json
import os
import re
import sqlite3
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

from .budget import get_budget_status
from .config import BASE_DIR
from .generator import enqueue_batch_items, estimate_generation_cost


def _slug(text: str) -> str:
    return re.sub(r"[^\w]+", "_", text.strip().lower()).strip("_") or "item"


def build_qbank_illustration_items(
    records: list[dict[str, Any]],
    *,
    style_preset: str = "minna_flat_v1",
    aspect_ratio: str = "16:9",
    level_filter: tuple[str, ...] = ("N5", "N4"),
) -> list[dict[str, Any]]:
    """Convert QBank questions or vocab/grammar records into deduplicated imeji batch items."""
    items: list[dict[str, Any]] = []
    seen_concepts: set[str] = set()

    for rec in records:
        level = str(rec.get("level") or rec.get("jlpt_level") or "N5").upper()
        if level_filter and level not in level_filter:
            continue

        # Skip items that already have an image attached
        if rec.get("image_path") or rec.get("has_image"):
            continue

        raw_concept = str(
            rec.get("concept_id")
            or rec.get("topic")
            or rec.get("prompt_hint")
            or rec.get("question_text")
            or ""
        ).strip()
        if not raw_concept:
            continue

        if ":" in raw_concept:
            concept_id = raw_concept.lower()
        else:
            prefix = "grammar" if "ngữ pháp" in str(rec.get("task_type", "")).lower() else "vocab"
            concept_id = f"{prefix}:{_slug(raw_concept[:48])}"

        if concept_id in seen_concepts:
            continue
        seen_concepts.add(concept_id)

        tags = [level, "qbank"]
        if rec.get("chapter_code"):
            tags.append(str(rec["chapter_code"]))
        if rec.get("course_code"):
            tags.append(str(rec["course_code"]))

        hint = str(rec.get("prompt_hint") or rec.get("meaning") or raw_concept).strip()
        items.append(
            {
                "concept_id": concept_id,
                "style_preset": style_preset,
                "aspect_ratio": aspect_ratio,
                "variant_key": "default",
                "prompt_hint": f"JLPT {level} educational scene: {hint}",
                "tags": tags,
                "allow_smart_crop": True,
            }
        )

    return items


def _default_qbank_url() -> str:
    return os.environ.get("QBANK_URL") or "http://127.0.0.1:8765"


def fetch_qbank_tree(qbank_url: str | None = None, timeout: int = 10) -> dict[str, Any]:
    qbank_url = qbank_url or _default_qbank_url()
    url = f"{qbank_url.rstrip('/')}/api/tree"
    req = urllib.request.Request(url, method="GET")
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return json.loads(resp.read().decode("utf-8"))


def plan_qbank_batch(
    conn: sqlite3.Connection,
    *,
    records: list[dict[str, Any]] | None = None,
    qbank_url: str | None = None,
    style_preset: str = "minna_flat_v1",
    aspect_ratio: str = "16:9",
    level_filter: tuple[str, ...] = ("N5", "N4"),
    tier: str = "batch_flash",
    dry_run: bool = True,
    base_dir: Path = BASE_DIR,
) -> dict[str, Any]:
    """Estimate (0-VND cache subtracted) and optionally queue QBank N5-N4 illustrations."""
    budget = get_budget_status(conn)
    if budget["buckets"].get("illustrations", {}).get("cap_vnd", 0) <= 0:
        return {
            "status": "blocked_izumi_only",
            "detail": "Monthly budget is dedicated to Izumi assets only (illustrations cap = 0 VND).",
            "items_planned": 0,
        }

    if records is None:
        try:
            tree = fetch_qbank_tree(qbank_url=qbank_url)
        except (urllib.error.URLError, OSError) as exc:
            return {
                "status": "qbank_offline",
                "detail": f"Cannot reach QBank at {qbank_url}: {exc}. Pass --input JSON or start QBank first.",
                "items_planned": 0,
            }
        records = []
        courses_by_id = {c["id"]: c for c in tree.get("courses", []) if "id" in c}
        tb_by_id = {tb["id"]: tb for tb in tree.get("textbooks", []) if "id" in tb}
        flat_chapters = tree.get("chapters", [])

        if flat_chapters:
            for ch in flat_chapters:
                tb = tb_by_id.get(ch.get("textbook_id"), {})
                course = courses_by_id.get(tb.get("course_id"), {})
                c_code = str(course.get("code") or tb.get("code") or "")
                tb_code = str(tb.get("code") or "")
                ch_code = str(ch.get("code") or ch.get("id") or "")
                scope = ch.get("scope") or {}
                scope_lvl = str(scope.get("jlpt_level") or "").upper()
                if scope_lvl in {"N5", "N4", "N3", "N2", "N1"}:
                    c_level = scope_lvl
                elif "N4" in tb_code.upper() or "N4" in c_code.upper() or "TN3" in c_code.upper() or "TN4" in c_code.upper() or "4" in tb_code:
                    c_level = "N4"
                else:
                    c_level = "N5"
                title = str(ch.get("title") or ch.get("name") or ch_code).strip()
                concept = f"qbank:{_slug(tb_code or c_code)}_{_slug(ch_code)}"
                records.append(
                    {
                        "level": c_level,
                        "course_code": c_code,
                        "chapter_code": ch_code,
                        "concept_id": concept,
                        "topic": f"{tb.get('name', c_code)} - {title}".strip(" -"),
                    }
                )
        else:
            for course in tree.get("courses", []):
                c_code = str(course.get("code") or "")
                c_level = "N4" if "N4" in c_code.upper() else "N5"
                for ch in course.get("chapters", []):
                    records.append(
                        {
                            "level": c_level,
                            "course_code": c_code,
                            "chapter_code": ch.get("code") or ch.get("name"),
                            "topic": ch.get("title") or ch.get("name"),
                        }
                    )

    items = build_qbank_illustration_items(
        records,
        style_preset=style_preset,
        aspect_ratio=aspect_ratio,
        level_filter=level_filter,
    )
    if not items:
        return {"status": "empty", "items_planned": 0, "dry_run": dry_run}

    est = estimate_generation_cost(
        conn,
        items,
        tier=tier,
        bucket="illustrations",
        request_source="qbank",
        create_token=True,
        base_dir=base_dir,
    )
    enq = enqueue_batch_items(
        conn,
        items,
        estimate_token=est["estimate_token"],
        bucket="illustrations",
        tier=tier,
        request_source="qbank",
        dry_run=dry_run,
        base_dir=base_dir,
    )
    return {
        "status": "ok",
        "items_planned": len(items),
        "estimate": est,
        "queue": enq,
    }
