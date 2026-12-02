#!/usr/bin/env python3
"""YouTube Data API quota ledger for lesson uploads (standard library only).

The project's quota is 10,000 units a day and resets at midnight Pacific time. Costs (Google's table):
videos.insert 1600, captions.insert 400, thumbnails.set 50, playlists.insert 50, playlistItems.insert 50.
The ledger is a JSON file (lessons/_jobs/quota.json, written atomically) keyed by the Pacific date.

  python scripts/youtube_quota.py status              today's usage
  python scripts/youtube_quota.py upload-units --captions 2 --thumbnail --playlist "N4"
"""
from __future__ import annotations

import datetime as dt
import json
import os
import sys
import threading
from pathlib import Path
from zoneinfo import ZoneInfo

_FROZEN = bool(getattr(sys, "frozen", False))
REPO = Path(os.environ["OPENCUT_REPO"]).resolve() if os.environ.get("OPENCUT_REPO") else (
    Path(sys.executable).resolve().parent if _FROZEN else Path(__file__).resolve().parent.parent
)
DEFAULT_LEDGER = REPO / "lessons" / "_jobs" / "quota.json"
DAILY_LIMIT = int(os.environ.get("YOUTUBE_QUOTA_DAILY", "10000"))
PACIFIC = ZoneInfo("America/Los_Angeles")
COST = {"videos.insert": 1600, "captions.insert": 400, "thumbnails.set": 50,
        "playlists.insert": 50, "playlistItems.insert": 50}
LONG_WEEKDAYS = (1, 3, 5)    # Tue, Thu, Sat (Monday=0 .. Sunday=6)
SHORTS_WEEKDAYS = (0, 2, 4)  # Mon, Wed, Fri
SHORTS_HOURS = (8, 12, 16, 20, 23)


def upload_units(captions: int = 0, thumbnail: bool = False, playlist: bool = False) -> int:
    """Units one lesson upload needs (playlist: at most one playlist create plus one item insert)."""
    units = COST["videos.insert"] + captions * COST["captions.insert"]
    if thumbnail:
        units += COST["thumbnails.set"]
    if playlist:
        units += COST["playlists.insert"] + COST["playlistItems.insert"]
    return units


def pacific_day(now: dt.datetime | None = None) -> str:
    now = now or dt.datetime.now(dt.timezone.utc)
    return now.astimezone(PACIFIC).date().isoformat()


def next_reset(now: dt.datetime | None = None) -> dt.datetime:
    """The next midnight Pacific, as an aware UTC datetime."""
    now = (now or dt.datetime.now(dt.timezone.utc)).astimezone(PACIFIC)
    midnight = dt.datetime.combine(now.date() + dt.timedelta(days=1), dt.time(0), tzinfo=PACIFIC)
    return midnight.astimezone(dt.timezone.utc)


def next_slot(taken: list[dt.datetime], after: dt.datetime, hour: int, utc_offset: dt.timedelta) -> dt.datetime:
    """The first `hour`:00 (local time at `utc_offset`) after `after` that no `taken` time sits on.
    One lesson a day at a fixed hour: a taken slot moves the next choice to the following day."""
    tz = dt.timezone(utc_offset)
    local = after.astimezone(tz)
    day = local.date()
    taken_days = {t.astimezone(tz).replace(second=0, microsecond=0) for t in taken}
    while True:
        candidate = dt.datetime.combine(day, dt.time(hour), tzinfo=tz)
        if candidate > after and candidate not in taken_days:
            return candidate.astimezone(dt.timezone.utc)
        day += dt.timedelta(days=1)


def next_schedule_slot(
    taken: list[dt.datetime],
    after: dt.datetime,
    weekdays: tuple[int, ...] | list[int],
    hours: tuple[int, ...] | list[int],
    utc_offset: dt.timedelta,
) -> dt.datetime:
    """First (day, hour):00 strictly after `after` matching `weekdays` (0=Mon..6=Sun) and `hours`,
    skipping any slot already held in `taken`."""
    allowed_days = set(weekdays)
    ordered_hours = sorted(set(hours))
    if not allowed_days or not ordered_hours:
        raise ValueError("weekdays and hours must be non-empty")
    tz = dt.timezone(utc_offset)
    day = after.astimezone(tz).date()
    taken_slots = {t.astimezone(tz).replace(second=0, microsecond=0) for t in taken}
    while True:
        if day.weekday() in allowed_days:
            for hour in ordered_hours:
                candidate = dt.datetime.combine(day, dt.time(hour), tzinfo=tz)
                if candidate > after and candidate not in taken_slots:
                    return candidate.astimezone(dt.timezone.utc)
        day += dt.timedelta(days=1)


class Ledger:
    def __init__(self, path: Path = DEFAULT_LEDGER, limit: int = DAILY_LIMIT):
        self.path = path
        self.limit = limit
        self.lock = threading.Lock()

    def _load(self) -> dict:
        if not self.path.exists():
            return {}
        return json.loads(self.path.read_text(encoding="utf-8"))

    def _write(self, data: dict) -> None:
        self.path.parent.mkdir(parents=True, exist_ok=True)
        tmp = self.path.with_suffix(".json.tmp")
        tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        tmp.replace(self.path)

    def used(self, day: str | None = None) -> int:
        day = day or pacific_day()
        with self.lock:
            return int(self._load().get(day, {}).get("units", 0))

    def remaining(self, day: str | None = None) -> int:
        return self.limit - self.used(day)

    def spend(self, units: int, job_id: str, action: str, now: dt.datetime | None = None) -> bool:
        """Books `units` against today if they fit under the limit. False (nothing booked) otherwise."""
        day = pacific_day(now)
        with self.lock:
            data = self._load()
            entry = data.setdefault(day, {"units": 0, "uses": []})
            if entry["units"] + units > self.limit:
                return False
            entry["units"] += units
            entry["uses"].append({"job": job_id, "action": action, "units": units})
            self._write(data)
            return True

    def refund(self, units: int, job_id: str, action: str, now: dt.datetime | None = None) -> None:
        """Gives back a booking made by spend() for the same job and action, on the day it was booked.
        Use it when the upload was refused before YouTube accepted any bytes."""
        day = pacific_day(now)
        with self.lock:
            data = self._load()
            entry = data.get(day)
            if not entry:
                return
            for i, use in enumerate(entry["uses"]):
                if use["job"] == job_id and use["action"] == action and use["units"] == units:
                    del entry["uses"][i]
                    entry["units"] = max(0, entry["units"] - units)
                    self._write(data)
                    return
