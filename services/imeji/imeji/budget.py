"""Budget Guard & append-only ledger (hard cap 258,491 VND/month, 3 quota buckets)."""

from __future__ import annotations

import hashlib
import json
import sqlite3
from datetime import datetime, timedelta, timezone
from typing import Any

from .config import DEFAULT_BUCKET_CAPS_VND, ESTIMATE_TOKEN_TTL_SECONDS, PER_CALL_LIMIT_VND
from .db import new_id


class BudgetGuardError(RuntimeError):
    """Raised when a spend violates budget cap, bucket cap, manual lock, or token rules."""

    def __init__(self, message: str, error_code: str = "BUDGET_GUARD_LOCKED", status_code: int = 402):
        super().__init__(message)
        self.error_code = error_code
        self.status_code = status_code


def current_billing_month(now: datetime | None = None) -> str:
    dt = now or datetime.now(timezone.utc)
    return dt.strftime("%Y-%m")


def _utc_iso(dt: datetime) -> str:
    return dt.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def ensure_month_config(conn: sqlite3.Connection, billing_month: str | None = None) -> str:
    month = billing_month or current_billing_month()
    conn.execute(
        """
        INSERT OR IGNORE INTO budget_monthly_config (
            billing_month, bucket_illustrations_vnd, bucket_izumi_vnd, bucket_experimental_vnd
        ) VALUES (?, ?, ?, ?)
        """,
        (
            month,
            int(DEFAULT_BUCKET_CAPS_VND.get("illustrations", 0)),
            int(DEFAULT_BUCKET_CAPS_VND.get("izumi", 258_491)),
            int(DEFAULT_BUCKET_CAPS_VND.get("experimental", 0)),
        ),
    )
    return month


def get_budget_status(conn: sqlite3.Connection, billing_month: str | None = None) -> dict[str, Any]:
    month = ensure_month_config(conn, billing_month)
    row = conn.execute(
        "SELECT * FROM v_budget_monthly_summary WHERE billing_month = ?",
        (month,),
    ).fetchone()
    bucket_rows = conn.execute(
        "SELECT bucket, bucket_cap_vnd, used_vnd FROM v_budget_bucket_summary WHERE billing_month = ?",
        (month,),
    ).fetchall()

    buckets = {
        r["bucket"]: {
            "cap_vnd": int(r["bucket_cap_vnd"]),
            "used_vnd": int(r["used_vnd"]),
            "remaining_vnd": int(r["bucket_cap_vnd"]) - int(r["used_vnd"]),
        }
        for r in bucket_rows
    }

    return {
        "billing_month": month,
        "hard_cap_vnd": int(row["hard_cap_vnd"]),
        "used_vnd": int(row["used_vnd"]),
        "remaining_vnd": int(row["remaining_vnd"]),
        "percent_used": float(row["percent_used"]),
        "warn_threshold_pct": int(row["warn_threshold_pct"]),
        "warning_80_triggered": bool(row["is_warning_80"]),
        "manual_lock": bool(row["manual_lock"]),
        "blocked": bool(row["is_hard_locked"]),
        "buckets": buckets,
    }


def _compute_payload_hash(items: list[dict[str, Any]], tier: str, bucket: str) -> str:
    canonical = json.dumps({"items": items, "tier": tier, "bucket": bucket}, sort_keys=True, ensure_ascii=False)
    return hashlib.sha256(canonical.encode("utf-8")).hexdigest()


def create_estimate_token(
    conn: sqlite3.Connection,
    items: list[dict[str, Any]],
    tier: str,
    bucket: str,
    estimated_cost_vnd: int,
    request_source: str,
    ttl_seconds: int = ESTIMATE_TOKEN_TTL_SECONDS,
) -> dict[str, Any]:
    """Create a short-lived estimate token required before queuing or generating."""
    token = new_id("est")
    now = datetime.now(timezone.utc)
    expires_at = _utc_iso(now + timedelta(seconds=ttl_seconds))
    payload_hash = _compute_payload_hash(items, tier, bucket)
    items_json = json.dumps(items, ensure_ascii=False)

    conn.execute("BEGIN IMMEDIATE")
    try:
        conn.execute(
            """
            INSERT INTO estimate_tokens (
                token, request_source, payload_hash, items_json,
                tier, bucket, estimated_cost_vnd, expires_at
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (token, request_source, payload_hash, items_json, tier, bucket, estimated_cost_vnd, expires_at),
        )
        conn.execute("COMMIT")
    except Exception:
        conn.execute("ROLLBACK")
        raise

    return {
        "estimate_token": token,
        "payload_hash": payload_hash,
        "estimated_cost_vnd": estimated_cost_vnd,
        "expires_at": expires_at,
        "expires_in_seconds": ttl_seconds,
    }


def consume_estimate_token(
    conn: sqlite3.Connection,
    token: str,
    max_per_call_vnd: int | None = PER_CALL_LIMIT_VND,
) -> sqlite3.Row:
    """Validate an estimate token (exists, unconsumed, unexpired, within per-call limit) and mark consumed."""
    now_iso = _utc_iso(datetime.now(timezone.utc))
    conn.execute("BEGIN IMMEDIATE")
    try:
        row = conn.execute(
            "SELECT * FROM estimate_tokens WHERE token = ?",
            (token,),
        ).fetchone()
        if row is None:
            raise BudgetGuardError("Estimate token not found.", error_code="INVALID_ESTIMATE_TOKEN", status_code=400)
        if row["consumed"] == 1:
            raise BudgetGuardError("Estimate token already consumed.", error_code="ESTIMATE_TOKEN_CONSUMED", status_code=409)
        if row["expires_at"] < now_iso:
            raise BudgetGuardError("Estimate token expired.", error_code="ESTIMATE_TOKEN_EXPIRED", status_code=400)
        if max_per_call_vnd is not None and int(row["estimated_cost_vnd"]) > max_per_call_vnd:
            raise BudgetGuardError(
                f"Estimated cost {row['estimated_cost_vnd']} VND exceeds per-call limit {max_per_call_vnd} VND.",
                error_code="PER_CALL_LIMIT_EXCEEDED",
            )

        conn.execute("UPDATE estimate_tokens SET consumed = 1 WHERE token = ?", (token,))
        conn.execute("COMMIT")
        return row
    except Exception:
        conn.execute("ROLLBACK")
        raise


def reserve_budget(
    conn: sqlite3.Connection,
    bucket: str,
    amount_vnd: int,
    provider_model: str,
    api_mode: str,
    request_source: str,
    queue_id: str | None = None,
    note: str | None = None,
    billing_month: str | None = None,
) -> int:
    """Atomically reserve budget using BEGIN IMMEDIATE and SQLite hard-cap triggers."""
    if amount_vnd < 0:
        raise ValueError("reserve amount_vnd must be non-negative")

    month = billing_month or current_billing_month()
    conn.execute("BEGIN IMMEDIATE")
    try:
        conn.execute(
            "INSERT OR IGNORE INTO budget_monthly_config (billing_month) VALUES (?)",
            (month,),
        )
        cur = conn.execute(
            """
            INSERT INTO budget_ledger (
                billing_month, bucket, entry_type, amount_vnd,
                provider_model, api_mode, queue_id, request_source, note
            ) VALUES (?, ?, 'reserve', ?, ?, ?, ?, ?, ?)
            """,
            (month, bucket, amount_vnd, provider_model, api_mode, queue_id, request_source, note),
        )
        if queue_id is not None:
            conn.execute(
                """
                UPDATE batch_queue
                SET status = 'reserved', updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
                WHERE queue_id = ? AND status = 'queued'
                """,
                (queue_id,),
            )
        conn.execute("COMMIT")
        return int(cur.lastrowid)
    except sqlite3.IntegrityError as exc:
        conn.execute("ROLLBACK")
        msg = str(exc)
        if "BUDGET_GUARD_MANUAL_LOCK" in msg:
            raise BudgetGuardError("Budget guard is manually locked.", error_code="BUDGET_GUARD_MANUAL_LOCK") from exc
        if "BUDGET_GUARD_BUCKET_CAP" in msg:
            raise BudgetGuardError(f"Bucket '{bucket}' quota exceeded.", error_code="BUDGET_GUARD_BUCKET_CAP") from exc
        if "BUDGET_GUARD_HARD_CAP" in msg:
            raise BudgetGuardError("Monthly hard cap (258,491 VND) exceeded.", error_code="BUDGET_GUARD_HARD_CAP") from exc
        raise BudgetGuardError(f"Budget reserve blocked: {msg}", error_code="BUDGET_GUARD_LOCKED") from exc
    except Exception:
        conn.execute("ROLLBACK")
        raise


def release_budget(
    conn: sqlite3.Connection,
    bucket: str,
    amount_vnd: int,
    request_source: str,
    queue_id: str | None = None,
    note: str | None = None,
    billing_month: str | None = None,
) -> int:
    """Immediately refund reserved budget on API failure or batch cancellation."""
    if amount_vnd <= 0:
        raise ValueError("release amount_vnd must be positive")
    month = billing_month or current_billing_month()
    conn.execute("BEGIN IMMEDIATE")
    try:
        ensure_month_config(conn, month)
        cur = conn.execute(
            """
            INSERT INTO budget_ledger (
                billing_month, bucket, entry_type, amount_vnd,
                queue_id, request_source, note
            ) VALUES (?, ?, 'release', ?, ?, ?, ?)
            """,
            (month, bucket, -abs(amount_vnd), queue_id, request_source, note),
        )
        conn.execute("COMMIT")
        return int(cur.lastrowid)
    except Exception:
        conn.execute("ROLLBACK")
        raise


def reconcile_budget(
    conn: sqlite3.Connection,
    bucket: str,
    delta_vnd: int,
    cost_usd_micros: int = 0,
    provider_model: str | None = None,
    api_mode: str | None = None,
    queue_id: str | None = None,
    asset_id: str | None = None,
    request_source: str = "system",
    note: str | None = None,
    billing_month: str | None = None,
) -> int:
    """Record actual billing reconciliation delta against the ledger."""
    month = billing_month or current_billing_month()
    conn.execute("BEGIN IMMEDIATE")
    try:
        ensure_month_config(conn, month)
        cur = conn.execute(
            """
            INSERT INTO budget_ledger (
                billing_month, bucket, entry_type, amount_vnd, cost_usd_micros,
                provider_model, api_mode, queue_id, asset_id, request_source, note
            ) VALUES (?, ?, 'reconcile', ?, ?, ?, ?, ?, ?, ?, ?)
            """,
            (
                month, bucket, delta_vnd, cost_usd_micros,
                provider_model, api_mode, queue_id, asset_id, request_source, note,
            ),
        )
        conn.execute("COMMIT")
        return int(cur.lastrowid)
    except Exception:
        conn.execute("ROLLBACK")
        raise


def set_manual_lock(conn: sqlite3.Connection, locked: bool, billing_month: str | None = None) -> None:
    month = billing_month or current_billing_month()
    conn.execute("BEGIN IMMEDIATE")
    try:
        ensure_month_config(conn, month)
        conn.execute(
            """
            UPDATE budget_monthly_config
            SET manual_lock = ?, updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
            WHERE billing_month = ?
            """,
            (1 if locked else 0, month),
        )
        conn.execute("COMMIT")
    except Exception:
        conn.execute("ROLLBACK")
        raise


def set_bucket_caps(
    conn: sqlite3.Connection,
    *,
    izumi_vnd: int,
    illustrations_vnd: int = 0,
    experimental_vnd: int = 0,
    billing_month: str | None = None,
) -> dict[str, Any]:
    """Update monthly bucket caps (e.g., dedicate 100% of monthly cap to Izumi assets)."""
    month = billing_month or current_billing_month()
    conn.execute("BEGIN IMMEDIATE")
    try:
        ensure_month_config(conn, month)
        conn.execute(
            """
            UPDATE budget_monthly_config
            SET bucket_izumi_vnd = ?,
                bucket_illustrations_vnd = ?,
                bucket_experimental_vnd = ?,
                updated_at = strftime('%Y-%m-%dT%H:%M:%SZ', 'now')
            WHERE billing_month = ?
            """,
            (izumi_vnd, illustrations_vnd, experimental_vnd, month),
        )
        conn.execute("COMMIT")
    except Exception:
        conn.execute("ROLLBACK")
        raise
    return get_budget_status(conn, billing_month=month)
