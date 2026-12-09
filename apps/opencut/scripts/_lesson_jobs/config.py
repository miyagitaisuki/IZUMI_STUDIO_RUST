from __future__ import annotations

import datetime as dt
import hashlib
import json
import logging
import os
import re
import threading
import urllib.error
import urllib.request
from pathlib import Path

import opencut_db
import youtube_quota

from _lesson_jobs import paths
from _lesson_jobs.errors import (
    JobError,
)

_LOG = logging.getLogger("lesson_jobs")



def _resolve_db_path(root: Path = paths.JOBS_DIR) -> Path:
    """Use unified `workspace/opencut.db` for default JOBS_DIR; per-root `opencut.db` for isolated test roots."""
    try:
        if root.resolve() == paths.JOBS_DIR.resolve():
            return opencut_db.DEFAULT_DB
    except OSError:
        pass
    return root / "opencut.db"


def _load_weekly_plans(root: Path = paths.JOBS_DIR) -> list[dict]:
    db_path = _resolve_db_path(root)
    legacy_json = root / "weekly_plans.json"
    if legacy_json.is_file():
        opencut_db.migrate_legacy_files(
            db_path,
            legacy_jobs_db=None,
            legacy_factory_db=None,
            legacy_weekly_plans=legacy_json,
        )
    return opencut_db.load_weekly_plans(db_path=db_path)


def _save_weekly_plan_record(record: dict, root: Path = paths.JOBS_DIR) -> dict:
    db_path = _resolve_db_path(root)
    opencut_db.save_weekly_plan(record, db_path=db_path)
    return record


def _load_config() -> dict:
    if paths.CONFIG_PATH.is_file():
        try:
            return json.loads(paths.CONFIG_PATH.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return {}
    return {}


def _save_config(cfg: dict) -> dict:
    paths.CONFIG_PATH.parent.mkdir(parents=True, exist_ok=True)
    paths.CONFIG_PATH.write_text(json.dumps(cfg, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    return cfg


def resolve_youtube_client(explicit: str | None = None) -> str | None:
    """Finds the OAuth client JSON from explicit arg, $YOUTUBE_CLIENT, saved config, or repo root."""
    candidates = [explicit, os.environ.get("YOUTUBE_CLIENT"), _load_config().get("youtube_client")]
    for p in sorted(paths.REPO.glob("client_secret*.json")) + sorted(paths.REPO.glob("youtube_client*.json")):
        candidates.append(str(p))
    for item in candidates:
        if item and Path(item).is_file():
            return str(Path(item).resolve())
    return None


DEFAULT_YOUTUBE_ACCOUNTS = {
    "viet": {"label": "Kênh Việt (viet)", "client": ""},
    "eng": {"label": "Kênh Anh (eng)", "client": ""},
}


def resolve_youtube_accounts() -> dict[str, dict]:
    """Returns configured YouTube accounts (defaults to {'viet', 'eng'} if none saved yet)."""
    import publish_youtube
    raw = _load_config().get("youtube_accounts")
    if not isinstance(raw, dict) or not raw:
        return {k: dict(v) for k, v in DEFAULT_YOUTUBE_ACCOUNTS.items()}
    out = {}
    for k, v in raw.items():
        slug = publish_youtube.normalize_account(k)
        if not slug:
            continue
        info = v if isinstance(v, dict) else {}
        out[slug] = {
            "label": str(info.get("label") or slug).strip(),
            "client": str(info.get("client") or "").strip(),
        }
    return out or {k: dict(v) for k, v in DEFAULT_YOUTUBE_ACCOUNTS.items()}


def resolve_default_youtube_account() -> str:
    import publish_youtube
    accounts = resolve_youtube_accounts()
    saved = publish_youtube.normalize_account(_load_config().get("default_youtube_account"))
    if saved and saved in accounts:
        return saved
    return "viet" if "viet" in accounts else next(iter(accounts))


def resolve_youtube_client_for(account: str | None = None, explicit: str | None = None) -> str | None:
    """Resolves OAuth client JSON for a specific YouTube account, falling back to default client."""
    import publish_youtube
    acct = publish_youtube.normalize_account(account) or resolve_default_youtube_account()
    acct_cfg = resolve_youtube_accounts().get(acct) or {}
    acct_client = acct_cfg.get("client") or None
    if explicit and Path(explicit).is_file():
        return str(Path(explicit).resolve())
    if acct_client and Path(acct_client).is_file():
        return str(Path(acct_client).resolve())
    return resolve_youtube_client(explicit)


def youtube_accounts_status() -> list[dict]:
    import publish_youtube
    accounts = resolve_youtube_accounts()
    default_acct = resolve_default_youtube_account()
    result = []
    for slug, info in accounts.items():
        result.append({
            "id": slug,
            "label": info.get("label") or slug,
            "client": info.get("client") or "",
            "logged_in": publish_youtube.has_token(slug),
            "is_default": slug == default_acct,
        })
    return result


def resolve_facebook_credentials(explicit: str | None = None) -> str | None:
    """Finds the Facebook Page credentials JSON from explicit arg, $FACEBOOK_CREDENTIALS, config, or defaults."""
    candidates = [
        explicit,
        os.environ.get("FACEBOOK_CREDENTIALS"),
        _load_config().get("facebook_credentials"),
        os.path.expanduser("~/.opencut/facebook_page.json"),
        str(paths.REPO / "facebook_page.json"),
    ]
    for item in candidates:
        if item and Path(item).is_file():
            return str(Path(item).resolve())
    return None


def has_facebook_auth(explicit: str | None = None) -> bool:
    """True if Facebook Page credentials JSON exists or both env vars are set."""
    if resolve_facebook_credentials(explicit):
        return True
    return bool(os.environ.get("FACEBOOK_PAGE_ID", "").strip() and os.environ.get("FACEBOOK_PAGE_TOKEN", "").strip())


def resolve_publish_targets(explicit: list[str] | str | None = None) -> list[str]:
    """Normalizes publish targets to a deduplicated subset of ['youtube', 'facebook'], defaulting to ['youtube']."""
    raw = explicit if explicit is not None else _load_config().get("publish_targets")
    if isinstance(raw, str):
        items = [x.strip().lower() for x in raw.split(",") if x.strip()]
    elif isinstance(raw, list):
        items = [str(x).strip().lower() for x in raw if str(x).strip()]
    else:
        items = []
    valid = [t for i, t in enumerate(items) if t in ("youtube", "facebook") and t not in items[:i]]
    return valid or ["youtube"]


def resolve_webhook_url(explicit: str | None = None) -> str:
    """Finds the alert webhook URL from explicit arg, $OPENCUT_WEBHOOK_URL, or saved config."""
    for item in (explicit, os.environ.get("OPENCUT_WEBHOOK_URL"), _load_config().get("webhook_url")):
        val = str(item or "").strip()
        if val:
            return val
    return ""


DEFAULT_PLAYLIST_RULES = [
    {"pattern": "minna", "playlist": "Minna no Nihongo N5", "tags": "日本語,JLPT,Minna no Nihongo,N5"},
    {"pattern": "try-n2,n2", "playlist": "TRY! N2", "tags": "日本語,JLPT,N2,TRY N2"},
    {"pattern": "biz-,business", "playlist": "Tiếng Nhật thương mại", "tags": "日本語,Tiếng Nhật thương mại,Business Japanese"},
]


def normalize_playlist_rules(raw) -> list[dict]:
    """Normalizes configurable keyword -> playlist/tags rules."""
    if not isinstance(raw, list):
        return [dict(r) for r in DEFAULT_PLAYLIST_RULES]
    rules = []
    for item in raw:
        if not isinstance(item, dict):
            continue
        pattern = str(item.get("pattern") or "").strip()
        playlist = str(item.get("playlist") or "").strip()
        tags = str(item.get("tags") or "").strip()
        if pattern and (playlist or tags):
            rules.append({"pattern": pattern, "playlist": playlist, "tags": tags})
    return rules


def resolve_playlist_rules() -> list[dict]:
    cfg = _load_config()
    if "playlist_rules" in cfg:
        return normalize_playlist_rules(cfg.get("playlist_rules"))
    return [dict(r) for r in DEFAULT_PLAYLIST_RULES]


def resolve_default_playlist() -> str:
    return str(_load_config().get("default_playlist") or "").strip()


def resolve_auto_watch_config() -> dict:
    cfg = _load_config()
    enabled = bool(cfg.get("auto_watch_enabled", False))
    try:
        interval = int(round(float(cfg.get("auto_watch_interval_sec", 60))))
    except (TypeError, ValueError):
        interval = 60
    return {"enabled": enabled, "interval_sec": max(15, min(3600, interval))}


def _public_config() -> dict:
    aw = resolve_auto_watch_config()
    return {
        "youtube_client": resolve_youtube_client() or "",
        "youtube_accounts": youtube_accounts_status(),
        "default_youtube_account": resolve_default_youtube_account(),
        "facebook_credentials": resolve_facebook_credentials() or "",
        "facebook_ready": has_facebook_auth(),
        "publish_targets": resolve_publish_targets(),
        "webhook_url": resolve_webhook_url(),
        "quota_warn_pct": resolve_quota_warn_pct(),
        "playlist_rules": resolve_playlist_rules(),
        "default_playlist": resolve_default_playlist(),
        "auto_watch_enabled": aw["enabled"],
        "auto_watch_interval_sec": aw["interval_sec"],
    }


def resolve_quota_warn_pct(explicit: int | float | None = None) -> int:
    """Returns the daily YouTube quota warning threshold percentage (1..100, default 80)."""
    candidates = [explicit, os.environ.get("OPENCUT_QUOTA_WARN_PCT"), _load_config().get("quota_warn_pct"), 80]
    for item in candidates:
        if item is None or item == "":
            continue
        try:
            pct = int(round(float(item)))
            return max(1, min(100, pct))
        except (TypeError, ValueError):
            continue
    return 80


def send_webhook(
    event: str,
    title: str,
    message: str,
    data: dict | None = None,
    url: str | None = None,
    sync: bool = False,
) -> bool:
    """Sends a JSON alert payload (compatible with Discord, Slack, and custom webhooks).
    Never raises in async mode so pipeline execution stays unattended and resilient."""
    target = resolve_webhook_url(url)
    if not target or not (target.startswith("http://") or target.startswith("https://")):
        return False
    text = f"[{event.upper()}] {title}\n{message}".strip()
    payload = {
        "event": event,
        "title": title,
        "message": message,
        "content": f"**[{event.upper()}] {title}**\n{message}".strip(),
        "text": text,
        "timestamp": dt.datetime.now(dt.timezone.utc).isoformat(),
        "data": data or {},
    }
    raw = json.dumps(payload, ensure_ascii=False).encode("utf-8")

    def _post() -> bool:
        req = urllib.request.Request(
            target,
            data=raw,
            headers={"Content-Type": "application/json", "User-Agent": "OpenCut-IMEJI/1.0"},
            method="POST",
        )
        with urllib.request.urlopen(req, timeout=5) as resp:
            return 200 <= getattr(resp, "status", 200) < 300

    if sync:
        return _post()

    def _bg() -> None:
        try:
            _post()
        except Exception as exc:
            _LOG.warning("send_webhook failed: %s", exc)

    threading.Thread(target=_bg, daemon=True, name=f"webhook-{event}").start()
    return True




def choose_publish_at(
    jobs: list[dict],
    slot: dict,
    now: dt.datetime,
    exclude: str | None = None,
    exclude_ids: set[str] | None = None,
    extra_taken: list[dt.datetime] | None = None,
) -> str:
    """publish_at (ISO 8601 with offset) for the next free slot.
    Supports:
      - {"hour": 0..23, "utc_offset": "+09:00"} (1 lesson/day)
      - {"preset": "long", "hour": 19, "utc_offset": "+07:00"} (Tue/Thu/Sat)
      - {"preset": "shorts", "hours": [8, 12, 16, 20, 23], "utc_offset": "+07:00"} (Mon/Wed/Fri)
      - {"weekdays": [0..6], "hours": [0..23], "utc_offset": "+07:00"}
    """
    if not isinstance(slot, dict):
        raise JobError("slot must be an object")
    match = re.fullmatch(r"([+-])(\d{2}):(\d{2})", str(slot.get("utc_offset", "+09:00")))
    if not match:
        raise JobError("slot.utc_offset must look like +09:00")
    sign = -1 if match.group(1) == "-" else 1
    offset = dt.timedelta(hours=sign * int(match.group(2)), minutes=sign * int(match.group(3)))
    ignored = set(exclude_ids or ())
    if exclude:
        ignored.add(exclude)
    taken = list(extra_taken or ())
    for job in jobs:
        held = (job.get("spec") or {}).get("publish", {}).get("publish_at")
        if held and job["id"] not in ignored and job["status"] not in ("cancelled", "failed"):
            taken.append(dt.datetime.fromisoformat(held))

    preset = slot.get("preset")
    if preset == "long":
        hour = slot.get("hour", 19)
        if not isinstance(hour, int) or not 0 <= hour <= 23:
            raise JobError("slot.hour must be 0..23")
        return youtube_quota.next_schedule_slot(taken, now, youtube_quota.LONG_WEEKDAYS, [hour], offset).isoformat()
    if preset == "shorts":
        hours = slot.get("hours") or list(youtube_quota.SHORTS_HOURS)
        if not isinstance(hours, list) or not hours or not all(isinstance(h, int) and 0 <= h <= 23 for h in hours):
            raise JobError("slot.hours must be a non-empty list of 0..23")
        return youtube_quota.next_schedule_slot(taken, now, youtube_quota.SHORTS_WEEKDAYS, hours, offset).isoformat()
    if preset is not None:
        raise JobError("slot.preset must be 'long' or 'shorts'")

    if "weekdays" in slot or "hours" in slot:
        weekdays = slot.get("weekdays")
        hours = slot.get("hours")
        if not isinstance(weekdays, list) or not weekdays or not all(isinstance(d, int) and 0 <= d <= 6 for d in weekdays):
            raise JobError("slot.weekdays must be a non-empty list of 0..6")
        if not isinstance(hours, list) or not hours or not all(isinstance(h, int) and 0 <= h <= 23 for h in hours):
            raise JobError("slot.hours must be a non-empty list of 0..23")
        return youtube_quota.next_schedule_slot(taken, now, weekdays, hours, offset).isoformat()

    if not isinstance(slot.get("hour"), int) or not 0 <= slot["hour"] <= 23:
        raise JobError("slot must be {\"hour\": 0..23, \"utc_offset\": \"+09:00\"}")
    return youtube_quota.next_slot(taken, now, slot["hour"], offset).isoformat()


def _hash_files(*paths) -> str:
    """sha256 of the files' bytes (a missing file counts as missing): a stage's input hash."""
    digest = hashlib.sha256()
    for path in paths:
        digest.update(str(path).encode("utf-8") + b"\0")
        if path and Path(path).is_file():
            with Path(path).open("rb") as f:
                for chunk in iter(lambda: f.read(1 << 20), b""):
                    digest.update(chunk)
        else:
            digest.update(b"<missing>")
    return digest.hexdigest()


def _hash_text(*parts) -> str:
    return hashlib.sha256(json.dumps(parts, ensure_ascii=False, sort_keys=True, default=str).encode("utf-8")).hexdigest()


def _last_json(text: str) -> dict | None:
    """izumi pipeline prints its report as the last JSON object of its output."""
    start = text.rfind("\n{")
    start = 0 if text.startswith("{") and start < 0 else start + 1
    while start >= 0:
        try:
            return json.loads(text[start:])
        except json.JSONDecodeError:
            start = text.rfind("\n{", 0, start - 1)
            if start < 0:
                return None
            start += 1
    return None


