from __future__ import annotations

import datetime as dt
import json
import logging
import os
import queue
import re
import shutil
import signal
import subprocess
import sys
import threading
import time
import uuid
from pathlib import Path
from typing import Any

import opencut_db
import pron_review
import youtube_quota

from _lesson_jobs import paths
from _lesson_jobs.errors import (
    JobError,
)
from _lesson_jobs.store import (
    NAME_RE,
    STAGES,
    Store,
    validate,
)
from _lesson_jobs.config import (
    _hash_files,
    _hash_text,
    _last_json,
    _load_config,
    _save_config,
    _save_weekly_plan_record,
    choose_publish_at,
    has_facebook_auth,
    resolve_auto_watch_config,
    resolve_default_youtube_account,
    resolve_facebook_credentials,
    resolve_publish_targets,
    resolve_quota_warn_pct,
    resolve_youtube_accounts,
    resolve_youtube_client,
    resolve_youtube_client_for,
    send_webhook,
    youtube_accounts_status,
)
from _lesson_jobs.publish import (
    IMEJI_LICENSE_BLOCK,
    _inject_parent_link_text,
    _suggest_playlist,
    _suggest_tags,
    generate_standard_description,
    list_local_videos,
)

_LOG = logging.getLogger("lesson_jobs")


def _resolve_timeout(default_s: float) -> float:
    override = os.environ.get("OPENCUT_STEP_TIMEOUT_S")
    if override:
        try:
            val = float(override)
            if val > 0:
                return val
        except ValueError:
            pass
    return default_s


def _run_with_timeout(
    cmd: list[str],
    *,
    cwd: Path | str,
    timeout_s: float,
    env: dict[str, str] | None = None,
    merge_stderr: bool = False,
    raise_on_timeout: bool = True,
) -> subprocess.CompletedProcess[str]:
    """Chạy subprocess có timeout phân tầng và kill sạch cây tiến trình con trên Windows/POSIX."""
    eff_timeout = _resolve_timeout(timeout_s)
    kwargs: dict[str, Any] = {
        "cwd": cwd,
        "env": env,
        "stdout": subprocess.PIPE,
        "stderr": subprocess.STDOUT if merge_stderr else subprocess.PIPE,
        "text": True,
        "encoding": "utf-8",
        "errors": "replace",
    }
    if os.name != "nt":
        kwargs["start_new_session"] = True
    proc = subprocess.Popen(cmd, **kwargs)
    try:
        out, err = proc.communicate(timeout=eff_timeout)
        return subprocess.CompletedProcess(cmd, proc.returncode, out or "", err or "")
    except subprocess.TimeoutExpired:
        _LOG.error("Lệnh quá thời gian %.0fs — diệt cây tiến trình pid=%s: %s", eff_timeout, proc.pid, cmd[:3])
        try:
            if os.name == "nt":
                subprocess.run(
                    ["taskkill", "/T", "/F", "/PID", str(proc.pid)],
                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=10,
                )
            else:
                os.killpg(proc.pid, signal.SIGKILL)
        except Exception as exc:
            _LOG.debug("Lỗi kill process tree pid=%s: %s", proc.pid, exc)
            try:
                proc.kill()
            except OSError:
                pass
        try:
            proc.communicate(timeout=5)
        except subprocess.TimeoutExpired:
            pass
        msg = f"step timed out after {int(eff_timeout)}s: {' '.join(str(x) for x in cmd[:3])}"
        if raise_on_timeout:
            raise JobError(msg)
        return subprocess.CompletedProcess(cmd, 124, msg if merge_stderr else "", "" if merge_stderr else msg)


class Runner:
    """One worker thread: lessons are built one after another (textts, AivisSpeech and the renderer
    are each a single local resource)."""

    def __init__(self, store: Store):
        self.store = store
        self.queue: queue.Queue[tuple[str, str]] = queue.Queue()
        self.current: dict[str, subprocess.Popen] = {}
        self.cancelled: set[str] = set()
        self.quota = youtube_quota.Ledger()
        self.lessons_root = paths.LESSONS
        try:
            self.auto_sync_schedule = store.root.resolve() == paths.JOBS_DIR.resolve()
        except OSError:
            self.auto_sync_schedule = False
        self._last_auto_watch = 0.0
        self._sync_cache_lock = threading.Lock()
        self._quota_warned_day: str | None = None
        self._quota_warn_lock = threading.Lock()
        waiting = {"queued": "build", "queued_finish": "finish", "queued_publish": "publish"}
        for job in reversed(store.all()):
            if job["status"] in waiting:
                self.queue.put((waiting[job["status"]], job["id"]))
        threading.Thread(target=self._loop, daemon=True).start()
        threading.Thread(target=self._scheduler, daemon=True).start()

    def submit(self, spec: dict) -> dict:
        now = time.time()
        job = {"id": time.strftime("%Y%m%d-%H%M%S-") + uuid.uuid4().hex[:6], "status": "queued", "spec": spec,
               "created": now, "updated": now, "stages": {s: {"status": "pending"} for s in STAGES},
               "outputs": {}, "error": None}
        self.store.save(job)
        self.queue.put(("build", job["id"]))
        return job

    def approve_publish(self, job_id: str, overrides: dict) -> dict:
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        targets = resolve_publish_targets(overrides.pop("targets", job["spec"]["publish"].get("targets")))
        is_fb_backfill = (
            job["status"] == "done"
            and targets == ["facebook"]
            and not (job.get("outputs") or {}).get("facebook")
        )
        if job["status"] != "awaiting_approval" and not is_fb_backfill:
            raise JobError(f"job is {job['status']}, not awaiting_approval")
        if is_fb_backfill and not Path((job.get("outputs") or {}).get("final") or "").is_file():
            raise JobError("final video file is missing; cannot backfill Facebook upload")
        explicit_client = overrides.pop("client", None)
        explicit_fb = overrides.pop("facebook_credentials", None)
        yt_acct = overrides.get("youtube_account") or job["spec"]["publish"].get("youtube_account") or resolve_default_youtube_account()
        client = resolve_youtube_client_for(yt_acct, explicit_client) if "youtube" in targets else None
        if "youtube" in targets and not client:
            raise JobError("give client (OAuth client JSON path) or set $YOUTUBE_CLIENT")
        fb_creds = resolve_facebook_credentials(explicit_fb) if "facebook" in targets else None
        if "facebook" in targets and not has_facebook_auth(explicit_fb):
            raise JobError("configure Facebook Page credentials JSON (~/.opencut/facebook_page.json) or set $FACEBOOK_PAGE_ID & $FACEBOOK_PAGE_TOKEN")
        slot = overrides.pop("slot", None)
        if slot and not overrides.get("publish_at"):
            overrides["publish_at"] = choose_publish_at(
                self.store.all(),
                slot,
                dt.datetime.now(dt.timezone.utc),
                exclude=job_id,
                extra_taken=self._channel_taken_slots(yt_acct) if "youtube" in targets else None,
            )
        if overrides.get("publish_at"):
            try:
                dt.datetime.fromisoformat(overrides["publish_at"])
            except (TypeError, ValueError) as error:
                raise JobError("publish_at must be an ISO 8601 time, e.g. 2026-11-25T09:00:00+09:00") from error
        merged = {**job["spec"]["publish"], **overrides, "targets": targets}
        if "youtube" in targets:
            merged["youtube_account"] = yt_acct
        if is_fb_backfill and "publish_at" not in overrides and merged.get("publish_at"):
            try:
                when = dt.datetime.fromisoformat(merged["publish_at"])
                if when.tzinfo is None or (when.astimezone(dt.timezone.utc) - dt.datetime.now(dt.timezone.utc)).total_seconds() < 600:
                    merged.pop("publish_at", None)
            except (TypeError, ValueError):
                merged.pop("publish_at", None)
        if client:
            merged["client"] = client
        if fb_creds:
            merged["facebook_credentials"] = fb_creds
        job["spec"]["publish"] = merged
        job["status"] = "queued_publish"
        self.store.save(job)
        self.queue.put(("publish", job_id))
        return job

    def submit_weekly_plan(self, body: dict) -> dict:
        """Creates a week of long lessons (Tue/Thu/Sat) and related Shorts (Mon/Wed/Fri 8-12-16-20-23)."""
        if not isinstance(body, dict) or not isinstance(body.get("lessons"), list) or not body["lessons"]:
            raise JobError("lessons must be a non-empty list")
        utc_offset = str(body.get("utc_offset") or "+07:00")
        long_hour = int(body.get("long_hour", 19))
        shorts_hours = body.get("shorts_hours") or list(youtube_quota.SHORTS_HOURS)
        playlist = body.get("playlist") or ""
        start_date = str(body.get("start_date") or "").strip()
        week_label = body.get("week_label") or (start_date if start_date else dt.date.today().strftime("%Y-W%W"))
        now = dt.datetime.now(dt.timezone.utc)
        if start_date:
            try:
                match = re.fullmatch(r"([+-])(\d{2}):(\d{2})", utc_offset)
                sign = -1 if match and match.group(1) == "-" else 1
                off = dt.timedelta(hours=sign * int(match.group(2)), minutes=sign * int(match.group(3))) if match else dt.timedelta(hours=7)
                d = dt.date.fromisoformat(start_date)
                anchor = dt.datetime.combine(d, dt.time(0, 0), tzinfo=dt.timezone(off)).astimezone(dt.timezone.utc) - dt.timedelta(seconds=1)
                if anchor > now:
                    now = anchor
            except ValueError as error:
                raise JobError("start_date must be YYYY-MM-DD") from error
        existing_names = {
            (j.get("spec") or {}).get("name", "").lower()
            for j in self.store.all()
            if j.get("status") not in ("cancelled", "failed")
        }
        created = []
        skipped = []
        channel_slots_cache: dict[str, list[dt.datetime]] = {}

        def _make_item(item_body: dict, fmt: str, slot: dict, explicit_date: str = "") -> dict | None:
            cand_name = str(item_body.get("name") or "").lower()
            if cand_name and cand_name in existing_names:
                skipped.append(item_body.get("name"))
                return None
            if explicit_date:
                try:
                    match = re.fullmatch(r"([+-])(\d{2}):(\d{2})", utc_offset)
                    sign = -1 if match and match.group(1) == "-" else 1
                    off = dt.timedelta(hours=sign * int(match.group(2)), minutes=sign * int(match.group(3))) if match else dt.timedelta(hours=7)
                    d = dt.date.fromisoformat(explicit_date)
                    publish_at = dt.datetime.combine(d, dt.time(long_hour, 0), tzinfo=dt.timezone(off)).isoformat()
                except ValueError as error:
                    raise JobError("publish_date must be YYYY-MM-DD") from error
            else:
                yt_acct_for_slot = str(body.get("youtube_account") or resolve_default_youtube_account())
                if yt_acct_for_slot not in channel_slots_cache:
                    channel_slots_cache[yt_acct_for_slot] = self._channel_taken_slots(yt_acct_for_slot)
                publish_at = choose_publish_at(
                    self.store.all(), slot, now, extra_taken=channel_slots_cache[yt_acct_for_slot]
                )
            pub = dict(item_body.get("publish") or {})
            pub.setdefault("publish_at", publish_at)
            if body.get("youtube_account"):
                pub.setdefault("youtube_account", str(body["youtube_account"]).strip())
            item_playlist = playlist or _suggest_playlist("", str(item_body.get("name") or ""))
            if item_playlist:
                pub.setdefault("playlist", item_playlist)
            if not pub.get("tags"):
                suggested_tags = _suggest_tags("", str(item_body.get("name") or ""), fmt == "shorts")
                if suggested_tags:
                    pub["tags"] = suggested_tags
            elif fmt == "shorts" and "shorts" not in str(pub["tags"]).lower():
                pub["tags"] = f"{pub['tags']},Shorts"
            has_source = any(item_body.get(k) not in (None, "", []) for k in ("questions", "chapter", "script", "script_path"))
            if has_source:
                spec = validate({**item_body, "format": fmt, "publish": pub})
                job = self.submit(spec)
                existing_names.add(job["spec"]["name"].lower())
                return job
            name = item_body.get("name")
            if not isinstance(name, str) or not NAME_RE.match(name) or name.startswith("_"):
                raise JobError("name: letters, digits, . _ - only (max 64)")
            ts = time.time()
            job = {
                "id": time.strftime("%Y%m%d-%H%M%S-") + uuid.uuid4().hex[:6],
                "status": "planned",
                "spec": {
                    "name": name,
                    "title": item_body.get("title") or name,
                    "level": item_body.get("level"),
                    "format": fmt,
                    "plan": item_body.get("plan") or {},
                    "publish": pub,
                },
                "created": ts,
                "updated": ts,
                "stages": {s: {"status": "pending"} for s in STAGES},
                "outputs": {},
                "error": None,
            }
            self.store.save(job)
            existing_names.add(name.lower())
            return job

        for idx, lesson in enumerate(body["lessons"], 1):
            if not isinstance(lesson, dict):
                raise JobError("each lesson must be an object")
            base_name = lesson.get("name") or f"{week_label.lower()}-b{idx}"
            setting = lesson.get("setting") or ""
            bg_theme = lesson.get("background_theme") or ""
            izumi_theme = lesson.get("izumi_theme") or ""
            bg_dir = lesson.get("background_dir") or (f"apps/intro/public/backgrounds/{bg_theme}" if bg_theme else "")
            long_body = {
                **lesson,
                "name": base_name,
                "title": lesson.get("title") or f"{base_name} ({setting})".strip(),
                "plan": {
                    "week_label": week_label,
                    "setting": setting,
                    "izumi_theme": izumi_theme,
                    "background_theme": bg_theme,
                    "background_dir": bg_dir,
                    "grammar_points": lesson.get("grammar_points") or [],
                },
            }
            long_job = _make_item(
                long_body, "long",
                {"preset": "long", "hour": long_hour, "utc_offset": utc_offset},
                explicit_date=str(lesson.get("publish_date") or "").strip(),
            )
            if long_job:
                created.append(long_job)
            for g_idx, gp in enumerate(lesson.get("grammar_points") or [], 1):
                gp_obj = {"title": gp} if isinstance(gp, str) else dict(gp)
                gp_name = gp_obj.get("name") or f"{base_name}-short-{g_idx}"
                gp_title = gp_obj.get("title") or gp_name
                if "#Shorts" not in gp_title:
                    gp_title = f"{gp_title} #Shorts"
                short_body = {
                    **gp_obj,
                    "name": gp_name,
                    "title": gp_title,
                    "level": gp_obj.get("level") or lesson.get("level"),
                    "plan": {
                        "week_label": week_label,
                        "parent_lesson": base_name,
                        "setting": setting,
                        "izumi_theme": gp_obj.get("izumi_theme") or izumi_theme,
                        "background_theme": gp_obj.get("background_theme") or bg_theme,
                        "background_dir": gp_obj.get("background_dir") or bg_dir,
                        "grammar": gp_obj.get("title") or gp_name,
                    },
                }
                short_job = _make_item(short_body, "shorts", {
                    "preset": "shorts", "hours": shorts_hours, "utc_offset": utc_offset,
                })
                if short_job:
                    created.append(short_job)
        _save_weekly_plan_record({
            "week_label": week_label,
            "start_date": start_date,
            "utc_offset": utc_offset,
            "long_hour": long_hour,
            "playlist": playlist,
            "lessons": body["lessons"],
            "saved_at": dt.datetime.now(dt.timezone.utc).isoformat(),
        }, self.store.root)
        return {"created": created, "count": len(created), "skipped": skipped}

    def start_planned(self, job_id: str, body: dict) -> dict:
        """Turns a `planned` job into a `queued` build job once a source (script/script_path/chapter/questions) is given."""
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        if job["status"] != "planned":
            raise JobError(f"job is {job['status']}, not planned")
        merged = {
            "name": job["spec"]["name"],
            "title": job["spec"].get("title"),
            "level": job["spec"].get("level"),
            "format": job["spec"].get("format", "long"),
            "plan": job["spec"].get("plan"),
            "publish": job["spec"].get("publish") or {},
            **body,
        }
        job["spec"] = validate(merged)
        job["status"] = "queued"
        job["error"] = None
        self.store.save(job)
        self.queue.put(("build", job_id))
        return job

    def publish_ready(self, body: dict) -> dict:
        """Queues every `awaiting_approval` job for upload (YouTube and/or Facebook), assigning slots if missing."""
        targets = resolve_publish_targets(body.get("targets"))
        yt_acct = str(body.get("youtube_account") or "").strip() or None
        client = resolve_youtube_client_for(yt_acct, body.get("client")) if "youtube" in targets else None
        if "youtube" in targets and not client:
            raise JobError("give client (OAuth client JSON path) or set $YOUTUBE_CLIENT")
        fb_creds = resolve_facebook_credentials(body.get("facebook_credentials")) if "facebook" in targets else None
        if "facebook" in targets and not has_facebook_auth(body.get("facebook_credentials")):
            raise JobError("configure Facebook Page credentials JSON (~/.opencut/facebook_page.json) or set $FACEBOOK_PAGE_ID & $FACEBOOK_PAGE_TOKEN")
        utc_offset = str(body.get("utc_offset") or "+07:00")
        long_hour = int(body.get("long_hour", 19))
        only_ids = set(body["job_ids"]) if isinstance(body.get("job_ids"), list) else None
        queued, skipped = [], []
        for job in sorted(self.store.all(), key=lambda j: j.get("created", 0)):
            if job["status"] != "awaiting_approval":
                continue
            if only_ids is not None and job["id"] not in only_ids:
                continue
            overrides = {"targets": targets}
            if yt_acct:
                overrides["youtube_account"] = yt_acct
            if client:
                overrides["client"] = client
            if fb_creds:
                overrides["facebook_credentials"] = fb_creds
            existing_at = (job.get("spec") or {}).get("publish", {}).get("publish_at")
            if not existing_at:
                fmt = (job.get("spec") or {}).get("format", "long")
                overrides["slot"] = (
                    {"preset": "shorts", "utc_offset": utc_offset}
                    if fmt == "shorts"
                    else {"preset": "long", "hour": long_hour, "utc_offset": utc_offset}
                )
            try:
                queued.append(self.approve_publish(job["id"], overrides))
            except JobError as error:
                skipped.append({"id": job["id"], "error": str(error)})
        return {"queued": queued, "skipped": skipped}

    def submit_single_upload(self, body: dict) -> dict:
        """Creates a standalone publish-only job for any local MP4 with an optional custom publish_at schedule."""
        raw_video = str(body.get("video_path") or "").strip().strip('"').strip("'")
        if not raw_video:
            raise JobError("video_path is required")
        video = Path(raw_video)
        if not video.is_absolute():
            video = (paths.REPO / video).resolve()
        if not video.is_file():
            raise JobError(f"video file not found: {video}")

        targets = resolve_publish_targets(body.get("targets"))
        yt_acct = str(body.get("youtube_account") or "").strip() or resolve_default_youtube_account()
        client = resolve_youtube_client_for(yt_acct, body.get("client")) if "youtube" in targets else None
        if "youtube" in targets and not client:
            raise JobError("give client (OAuth client JSON path) or set $YOUTUBE_CLIENT")
        fb_creds = resolve_facebook_credentials(body.get("facebook_credentials")) if "facebook" in targets else None
        if "facebook" in targets and not has_facebook_auth(body.get("facebook_credentials")):
            raise JobError("configure Facebook Page credentials JSON (~/.opencut/facebook_page.json) or set $FACEBOOK_PAGE_ID & $FACEBOOK_PAGE_TOKEN")

        stem = video.name[:-len(".final.mp4")] if video.name.endswith(".final.mp4") else video.stem
        fmt = str(body.get("format") or ("shorts" if ".short" in stem.lower() or "-short" in stem.lower() else "long")).strip().lower()
        if fmt not in ("long", "shorts"):
            raise JobError("format must be 'long' or 'shorts'")

        raw_name = str(body.get("name") or stem).strip()
        slug = re.sub(r"[^A-Za-z0-9._-]+", "-", raw_name).strip("-._")[:64] or "single-video"
        title = str(body.get("title") or stem).strip()
        # Safe default: a caller that does not say otherwise gets a private draft that waits for a person.
        privacy = str(body.get("privacy") or "private").strip().lower()
        if privacy not in ("public", "unlisted", "private"):
            raise JobError("privacy must be public, unlisted or private")

        pub: dict = {"targets": targets, "privacy": privacy, "title": title}
        if "youtube" in targets:
            pub["youtube_account"] = yt_acct
        if client:
            pub["client"] = client
        if fb_creds:
            pub["facebook_credentials"] = fb_creds
        if "playlist" in body:
            if body.get("playlist"):
                pub["playlist"] = str(body["playlist"]).strip()
        else:
            auto_pl = _suggest_playlist(video.parent.name, stem)
            if auto_pl:
                pub["playlist"] = auto_pl
        if body.get("tags"):
            pub["tags"] = str(body["tags"]).strip()
        else:
            auto_tags = _suggest_tags(video.parent.name, stem, fmt == "shorts")
            if auto_tags:
                pub["tags"] = auto_tags
        if body.get("description"):
            pub["description"] = str(body["description"]).strip()
        if body.get("allow_nonstandard_description"):
            pub["allow_nonstandard_description"] = True

        raw_thumb = str(body.get("thumbnail_path") or "").strip().strip('"').strip("'")
        if raw_thumb:
            tpath = Path(raw_thumb)
            if not tpath.is_absolute():
                tpath = (paths.REPO / tpath).resolve()
            if not tpath.is_file():
                raise JobError(f"thumbnail file not found: {tpath}")
            pub["thumbnail"] = str(tpath)

        raw_caps = str(body.get("captions_path") or "").strip().strip('"').strip("'")
        if raw_caps:
            cpath = Path(raw_caps)
            if not cpath.is_absolute():
                cpath = (paths.REPO / cpath).resolve()
            if not cpath.is_file():
                raise JobError(f"caption file not found: {cpath}")
            pub["captions"] = [str(cpath)]
        cap_lang = str(body.get("caption_lang") or "").strip()
        if cap_lang:
            pub["caption_lang"] = cap_lang

        publish_at = str(body.get("publish_at") or "").strip()
        if publish_at:
            try:
                when = dt.datetime.fromisoformat(publish_at)
            except ValueError as error:
                raise JobError("publish_at must be an ISO 8601 time, e.g. 2026-11-26T19:00:00+07:00") from error
            if when.tzinfo is None or when <= dt.datetime.now(dt.timezone.utc):
                raise JobError("publish_at must be a future time with UTC offset")
            pub["publish_at"] = publish_at

        qc_override = str(body.get("qc_override") or "").strip()
        if not qc_override and body.get("skip_qc"):
            qc_override = "Manual single-video upload approved by user"
        if qc_override:
            pub["qc_override"] = qc_override

        # Publishing needs a person: without an explicit `as_draft: false` (the dashboard's own upload button
        # sends it) the job waits in awaiting_approval for POST /jobs/<id>/publish.
        as_draft = bool(body.get("as_draft", True))
        now = time.time()
        stages = {s: {"status": "done", "cached": True} for s in STAGES[:-1]}
        stages["publish"] = {"status": "pending"}
        job = {
            "id": time.strftime("%Y%m%d-%H%M%S-") + uuid.uuid4().hex[:6],
            "status": "awaiting_approval" if as_draft else "queued_publish",
            "spec": {"name": slug, "title": title, "format": fmt, "publish": pub, "plan": {"single_upload": True}},
            "created": now,
            "updated": now,
            "stages": stages,
            "outputs": {"folder": str(video.parent), "final": str(video)},
            "error": None,
        }
        self.store.save(job)
        if not as_draft:
            self.queue.put(("publish", job["id"]))
        return job

    def update_schedule(self, job_id: str, body: dict) -> dict:
        """Updates or clears publish_at (and optionally the title) on a job that has not finished publishing yet.

        Keys left out are not touched; `publish_at: ""` clears the schedule. `title` changes the job title and the
        YouTube title together (e.g. to fix a title that breaks the series naming rule before upload)."""
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        if job["status"] in ("running", "publishing", "done", "cancelled"):
            raise JobError(f"cannot reschedule a job in status '{job['status']}'")
        pub = job["spec"].setdefault("publish", {})
        if "title" in body:
            title = str(body.get("title") or "").strip()
            if not title:
                raise JobError("title must not be empty")
            if len(title) > 100:
                raise JobError("title is longer than YouTube's 100 characters")
            job["spec"]["title"] = title
            pub["title"] = title
        if "publish_at" not in body:
            if "targets" in body and body["targets"]:
                pub["targets"] = resolve_publish_targets(body["targets"])
            self.store.save(job)
            return job
        publish_at = str(body.get("publish_at") or "").strip()
        if publish_at:
            try:
                when = dt.datetime.fromisoformat(publish_at)
            except ValueError as error:
                raise JobError("publish_at must be an ISO 8601 time, e.g. 2026-11-26T19:00:00+07:00") from error
            if when.tzinfo is None or when <= dt.datetime.now(dt.timezone.utc):
                raise JobError("publish_at must be a future time with UTC offset")
            pub["publish_at"] = publish_at
        else:
            pub.pop("publish_at", None)
        if "targets" in body and body["targets"]:
            pub["targets"] = resolve_publish_targets(body["targets"])
        self.store.save(job)
        return job

    def import_local_batch(self, body: dict) -> dict:
        """Imports multiple rendered local MP4 files into the publish queue with automatic slot scheduling."""
        items = body.get("items")
        if not isinstance(items, list) or not items:
            raise JobError("items must be a non-empty list")
        targets = resolve_publish_targets(body.get("targets"))
        schedule_mode = str(body.get("schedule_mode") or "auto_slots").strip().lower()
        utc_offset = str(body.get("utc_offset") or "+07:00").strip()
        long_hour = int(body.get("long_hour", 19))
        privacy = str(body.get("privacy") or "private").strip().lower()
        playlist = str(body.get("playlist") or "").strip()
        # Safe defaults: QC is not skipped and jobs wait for a person unless the caller says otherwise.
        skip_qc = bool(body.get("skip_qc", False))
        as_draft = bool(body.get("as_draft", True))
        created, errors = [], []
        now = dt.datetime.now(dt.timezone.utc)
        channel_slots_cache: dict[str, list[dt.datetime]] = {}
        for item in items:
            try:
                vpath = str(item.get("video_path") or "").strip()
                vpath_obj = Path(vpath) if vpath else None
                stem = (
                    vpath_obj.name[:-len(".final.mp4")]
                    if vpath_obj and vpath_obj.name.endswith(".final.mp4")
                    else (vpath_obj.stem if vpath_obj else "")
                )
                folder_name = vpath_obj.parent.name if vpath_obj else ""
                fmt = str(item.get("format") or ("shorts" if ".short" in vpath.lower() or "-short" in vpath.lower() else "long")).lower()
                item_acct = item.get("youtube_account") or body.get("youtube_account")
                acct_key = str(item_acct or resolve_default_youtube_account())
                pub_at = str(item.get("publish_at") or "").strip()
                if not pub_at and schedule_mode == "auto_slots":
                    slot = (
                        {"preset": "shorts", "utc_offset": utc_offset}
                        if fmt == "shorts"
                        else {"preset": "long", "hour": long_hour, "utc_offset": utc_offset}
                    )
                    if "youtube" in targets and acct_key not in channel_slots_cache:
                        channel_slots_cache[acct_key] = self._channel_taken_slots(item_acct)
                    extra = channel_slots_cache.get(acct_key) if "youtube" in targets else None
                    pub_at = choose_publish_at(self.store.all(), slot, now, extra_taken=extra)
                if "playlist" in item and item.get("playlist") is not None:
                    resolved_playlist = str(item.get("playlist") or "").strip()
                elif playlist:
                    resolved_playlist = playlist
                else:
                    resolved_playlist = _suggest_playlist(folder_name, stem) if vpath_obj else ""
                resolved_tags = str(
                    item.get("tags") or (_suggest_tags(folder_name, stem, fmt == "shorts") if vpath_obj else "")
                ).strip()
                payload = {
                    "video_path": vpath,
                    "title": item.get("title"),
                    "format": fmt,
                    "targets": targets,
                    "privacy": item.get("privacy") or privacy,
                    "playlist": resolved_playlist,
                    "tags": resolved_tags or None,
                    "captions_path": item.get("captions_path"),
                    "publish_at": pub_at or None,
                    "skip_qc": skip_qc,
                    "as_draft": as_draft,
                    "youtube_account": item_acct,
                    "client": body.get("client"),
                    "facebook_credentials": body.get("facebook_credentials"),
                }
                job = self.submit_single_upload(payload)
                created.append(job)
            except JobError as err:
                errors.append({"video_path": item.get("video_path"), "error": str(err)})
        return {"created": created, "count": len(created), "errors": errors}

    def reschedule_batch(self, body: dict) -> dict:
        """Reschedules multiple queue jobs sequentially along 3-5-7 (long) / 2-4-6 (shorts) slots."""
        raw_ids = body.get("job_ids")
        if not isinstance(raw_ids, list) or not raw_ids:
            raise JobError("job_ids must be a non-empty list")
        job_ids = list(dict.fromkeys(str(jid).strip() for jid in raw_ids if str(jid).strip()))
        if not job_ids:
            raise JobError("job_ids must be a non-empty list")
        reschedulable = {"planned", "awaiting_approval", "failed", "waiting_quota", "quarantine", "queued_publish"}
        targets: list[dict] = []
        for jid in job_ids:
            job = self.store.get(jid)
            if not job:
                raise KeyError(jid)
            if job["status"] not in reschedulable:
                raise JobError(f"job '{job['spec']['name']}' is {job['status']} and cannot be rescheduled")
            targets.append(job)

        utc_offset = str(body.get("utc_offset") or "+07:00").strip()
        match = re.fullmatch(r"([+-])(\d{2}):(\d{2})", utc_offset)
        if not match:
            raise JobError("utc_offset must look like +07:00")
        sign = -1 if match.group(1) == "-" else 1
        offset = dt.timedelta(hours=sign * int(match.group(2)), minutes=sign * int(match.group(3)))
        try:
            long_hour = int(body.get("long_hour", 19))
        except (TypeError, ValueError) as err:
            raise JobError("long_hour must be 0..23") from err
        if not 0 <= long_hour <= 23:
            raise JobError("long_hour must be 0..23")

        now = dt.datetime.now(dt.timezone.utc)
        after = now
        start_date = str(body.get("start_date") or "").strip()
        if start_date:
            try:
                d = dt.date.fromisoformat(start_date)
                start_dt = dt.datetime.combine(d, dt.time(0, 0), tzinfo=dt.timezone(offset)) - dt.timedelta(seconds=1)
                if start_dt > after:
                    after = start_dt
            except ValueError as err:
                raise JobError("start_date must be YYYY-MM-DD") from err

        remaining_ids = set(job_ids)
        channel_cache: dict[str, list[dt.datetime]] = {}
        updated: list[dict] = []
        for job in targets:
            spec = job["spec"]
            pub = spec.setdefault("publish", {})
            is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))
            slot = (
                {"preset": "shorts", "utc_offset": utc_offset}
                if is_short
                else {"preset": "long", "hour": long_hour, "utc_offset": utc_offset}
            )
            acct = pub.get("youtube_account") or resolve_default_youtube_account()
            if acct not in channel_cache:
                channel_cache[acct] = self._channel_taken_slots(acct)
            new_at = choose_publish_at(
                self.store.all(),
                slot,
                after,
                exclude_ids=remaining_ids,
                extra_taken=channel_cache[acct],
            )
            pub["publish_at"] = new_at
            self.store.save(job)
            # Lock the newly assigned slot in memory as well (needed if job.status is 'failed')
            channel_cache[acct].append(dt.datetime.fromisoformat(new_at))
            remaining_ids.discard(job["id"])
            updated.append({"id": job["id"], "name": spec.get("name"), "format": spec.get("format"), "publish_at": new_at})
        return {"count": len(updated), "updated": updated}

    def _cache_lock(self) -> threading.Lock:
        if not hasattr(self, "_sync_cache_lock"):
            self._sync_cache_lock = threading.Lock()
        return self._sync_cache_lock

    def _lessons_dir(self) -> Path:
        return getattr(self, "lessons_root", paths.LESSONS)

    def _auto_watch_seen_path(self) -> Path:
        return self.store.root / "auto_watch_seen.json"

    def _load_auto_watch_seen(self) -> dict[str, float]:
        p = self._auto_watch_seen_path()
        if not p.is_file():
            return {}
        try:
            data = json.loads(p.read_text(encoding="utf-8"))
            return data if isinstance(data, dict) else {}
        except (OSError, ValueError):
            return {}

    def _mark_auto_watch_seen(self, final_path: str | None, mtime: float | None = None) -> None:
        if not final_path:
            return
        try:
            p = Path(final_path).resolve()
            norm = str(p).lower()
            ts = float(mtime) if mtime is not None else (p.stat().st_mtime if p.is_file() else time.time())
        except OSError:
            return
        with self._cache_lock():
            seen = self._load_auto_watch_seen()
            seen[norm] = max(float(seen.get(norm) or 0.0), ts)
            sp = self._auto_watch_seen_path()
            sp.parent.mkdir(parents=True, exist_ok=True)
            tmp = sp.with_suffix(".json.tmp")
            tmp.write_text(json.dumps(seen, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
            tmp.replace(sp)

    def scan_and_import_new_lessons(self, dry_run: bool = False, min_age_sec: float = 10.0) -> dict:
        """Auto-Watch: scans lessons_root for settled *.final.mp4 files with .srt/.vtt or .description.txt."""
        all_jobs = self.store.all()
        active_folders: set[str] = set()
        for j in all_jobs:
            if j.get("status") in ("queued", "running", "publishing", "queued_publish", "queued_finish"):
                folder = (j.get("outputs") or {}).get("folder")
                if folder:
                    try:
                        active_folders.add(str(Path(folder).resolve()).lower())
                    except OSError as exc:

                        _LOG.warning("runner background error: %s", exc)
        seen = self._load_auto_watch_seen()
        now_ts = time.time()
        videos = list_local_videos(self._lessons_dir(), all_jobs)
        ready = []
        for v in videos:
            if v["already_uploaded"] or v["in_queue"] or not (v["has_captions"] or v["has_description"]):
                continue
            raw_p = Path(v["path"])
            abs_p = raw_p if raw_p.is_absolute() else (paths.REPO / raw_p).resolve()
            try:
                norm_p = str(abs_p.resolve()).lower()
                folder_p = str(abs_p.parent.resolve()).lower()
            except OSError:
                continue
            if folder_p in active_folders:
                continue
            if min_age_sec > 0 and (now_ts - float(v["mtime"])) < min_age_sec:
                continue
            if norm_p in seen and float(v["mtime"]) <= float(seen[norm_p]) + 1.0:
                continue
            ready.append((v, abs_p))
        if dry_run or not ready:
            return {"found": len(ready), "imported": 0, "items": [v["path"] for v, _ in ready]}
        items = [
            {
                "video_path": str(abs_p),
                "title": v["suggested_title"],
                "format": v["format"],
                "playlist": v["suggested_playlist"],
                "tags": v["suggested_tags"],
                "captions_path": v["captions_path"] if v["has_captions"] else None,
            }
            for v, abs_p in ready
        ]
        res = self.import_local_batch({
            "items": items,
            "targets": resolve_publish_targets(),
            "youtube_account": resolve_default_youtube_account(),
            "schedule_mode": "auto_slots",
            # Auto-Watch never publishes on its own: every import waits in awaiting_approval for a person.
            # Rendered lessons have no `.qc-report.json`, so the QC override is recorded (qc_overrides.jsonl)
            # and the human approval is the gate.
            "as_draft": True,
            "skip_qc": True,
        })
        for v, abs_p in ready:
            self._mark_auto_watch_seen(str(abs_p), v["mtime"])
        return {"found": len(ready), "imported": res["count"], "errors": res["errors"], "items": [v["path"] for v, _ in ready]}

    def publish_assets_info(self, job_id: str) -> dict:
        """Returns detected local publish assets (srt, thumbnail, description) for a job."""
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        spec = job["spec"]
        name = spec["name"]
        out = Path(job.get("outputs", {}).get("folder") or (paths.LESSONS / name))
        is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))
        desc = self._resolve_publish_asset(job, out, name, ".description.txt")
        thumb = self._resolve_publish_asset(job, out, name, ".thumb.png")
        caps = self._resolve_captions(job, out, name, is_short=False)
        return {
            "description_file": str(desc) if desc else "",
            "thumbnail_file": str(thumb) if thumb else "",
            "caption_files": [str(p) for p in caps],
            "youtube": (job.get("outputs") or {}).get("youtube") or "",
            "is_short": is_short,
        }

    def update_published_youtube(self, job_id: str, body: dict) -> dict:
        """Updates captions (.srt), thumbnail, or description/title on an already-published YouTube video."""
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        yt_url = (job.get("outputs") or {}).get("youtube") or ""
        m = re.search(r"(?:youtu\.be/|v=|shorts/)([A-Za-z0-9_-]{6,})", yt_url)
        if not m:
            raise JobError("job does not have a published YouTube video URL")
        video_id = m.group(1)

        yt_acct = body.get("youtube_account") or (job.get("spec") or {}).get("publish", {}).get("youtube_account") or resolve_default_youtube_account()
        client = resolve_youtube_client_for(yt_acct, body.get("client") or (job.get("spec") or {}).get("publish", {}).get("client"))
        if not client:
            raise JobError("give client (OAuth client JSON path) or set $YOUTUBE_CLIENT")

        spec = job["spec"]
        name = spec["name"]
        out = Path(job.get("outputs", {}).get("folder") or (paths.LESSONS / name))
        is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))

        do_caps = bool(body.get("upload_captions"))
        do_thumb = bool(body.get("update_thumbnail"))
        do_desc = bool(body.get("update_description"))
        if not (do_caps or do_thumb or do_desc):
            raise JobError("select at least one update action (captions, thumbnail, or description)")

        cmd = self._py("publish_youtube.py", "--update-video", video_id, "--client", client, "--account", str(yt_acct))
        if is_short:
            cmd.append("--short")

        units = 0
        if do_desc:
            raw_desc = str(body.get("description") or "").strip()
            if raw_desc:
                cmd += ["--description", raw_desc]
            else:
                desc_file = self._resolve_publish_asset(job, out, name, ".description.txt")
                if not desc_file:
                    raise JobError("no .description.txt found for this job")
                cmd += ["--description-file", str(desc_file)]
            if body.get("title"):
                cmd += ["--title", str(body["title"]).strip()]
            if markers := self._resolve_publish_asset(job, out, name, ".markers.json"):
                cmd += ["--markers", str(markers)]
            if body.get("allow_nonstandard_description"):
                cmd.append("--allow-nonstandard-description")
            units += 50

        if do_caps:
            raw_cap = str(body.get("captions_path") or "").strip().strip('"').strip("'")
            if raw_cap:
                cpath = Path(raw_cap)
                if not cpath.is_absolute():
                    cpath = (paths.REPO / cpath).resolve()
                if not cpath.is_file():
                    raise JobError(f"caption file not found: {cpath}")
                cap_list = [cpath]
            else:
                cap_list = self._resolve_captions(job, out, name, is_short=False)
                if not cap_list:
                    raise JobError("no .srt/.vtt caption file found for this job")
            for c in cap_list:
                cmd += ["--captions", str(c)]
            cmd += ["--caption-lang", str(body.get("caption_lang") or "ja").strip()]
            units += 400 * len(cap_list)

        if do_thumb:
            raw_thumb = str(body.get("thumbnail_path") or "").strip().strip('"').strip("'")
            if raw_thumb:
                tpath = Path(raw_thumb)
                if not tpath.is_absolute():
                    tpath = (paths.REPO / tpath).resolve()
                if not tpath.is_file():
                    raise JobError(f"thumbnail file not found: {tpath}")
            else:
                tpath = self._resolve_publish_asset(job, out, name, ".thumb.png")
                if not tpath:
                    raise JobError("no .thumb.png file found for this job")
            cmd += ["--thumbnail", str(tpath)]
            units += 50

        booked = dt.datetime.now(dt.timezone.utc)
        quota = self._quota_for(yt_acct)
        if not quota.spend(units, job["id"], "youtube_update", now=booked):
            raise JobError(f"not enough YouTube quota today (need {units} units)")
        done = _run_with_timeout(cmd, cwd=paths.REPO, timeout_s=300.0, merge_stderr=True)
        self._log(job["id"], f"\n=== youtube update: {' '.join(cmd)}\n{done.stdout}")
        if done.returncode != 0:
            quota.refund(units, job["id"], "youtube_update", now=booked)
            tail = (done.stdout or "").strip().splitlines()[-1:] or [""]
            raise JobError(f"youtube update failed: {tail[0]}")
        job["outputs"]["last_youtube_update"] = dt.datetime.now(dt.timezone.utc).isoformat()
        self.store.save(job)
        return {"ok": True, "units": units, "output": done.stdout.strip(), "job": job}

    def _quota_for(self, account: str | None = None) -> youtube_quota.Ledger:
        """Returns the quota ledger for a YouTube account (separate ledger if account uses a distinct OAuth client)."""
        import publish_youtube
        acct = publish_youtube.normalize_account(account) or resolve_default_youtube_account()
        default_client = resolve_youtube_client()
        acct_client = resolve_youtube_client_for(acct)
        if not acct_client or not default_client or acct_client == default_client:
            return self.quota
        try:
            c1 = json.loads(Path(default_client).read_text(encoding="utf-8"))
            c2 = json.loads(Path(acct_client).read_text(encoding="utf-8"))
            id1 = (c1.get("installed") or c1.get("web") or c1).get("client_id")
            id2 = (c2.get("installed") or c2.get("web") or c2).get("client_id")
            if id1 and id2 and id1 == id2:
                return self.quota
        except (OSError, ValueError) as exc:
            _LOG.debug("Không so sánh được account quota: %s", exc)
        if not hasattr(self, "_account_quotas"):
            self._account_quotas = {}
        if acct not in self._account_quotas:
            self._account_quotas[acct] = youtube_quota.Ledger(self.store.root / f"quota.{acct}.json")
        return self._account_quotas[acct]

    def _youtube_token(self, account: str | None = None, explicit_client: str | None = None, force_login: bool = False) -> str:
        import publish_youtube
        acct = publish_youtube.normalize_account(account) or resolve_default_youtube_account()
        client = resolve_youtube_client_for(acct, explicit_client)
        if not client:
            raise JobError("Chưa cấu hình OAuth YouTube (client_secret.json). Hãy vào Cài đặt để gắn file.")
        try:
            return publish_youtube.get_token(client, account=acct, force_login=force_login)
        except (SystemExit, OSError) as err:
            raise JobError(str(err)) from err

    def save_youtube_account(self, body: dict) -> dict:
        """Adds or updates a YouTube account profile (e.g. viet, eng) and optionally sets it as default."""
        import publish_youtube
        slug = publish_youtube.normalize_account(body.get("id") or body.get("account"))
        if not slug:
            raise JobError("Tên mã tài khoản không hợp lệ (chỉ dùng a-z, 0-9, -, _)")
        cfg = _load_config()
        accounts = resolve_youtube_accounts()
        cpath = str(body.get("client") or "").strip().strip('"').strip("'")
        if cpath and not Path(cpath).is_file():
            raise JobError(f"Không tìm thấy file OAuth client: {cpath}")
        label = str(body.get("label") or accounts.get(slug, {}).get("label") or slug).strip()
        accounts[slug] = {"label": label, "client": cpath}
        cfg["youtube_accounts"] = accounts
        if body.get("set_default"):
            cfg["default_youtube_account"] = slug
        _save_config(cfg)
        return {"accounts": youtube_accounts_status(), "default_youtube_account": resolve_default_youtube_account()}

    def delete_youtube_account(self, account_id: str, remove_token: bool = False) -> dict:
        import publish_youtube
        slug = publish_youtube.normalize_account(account_id)
        accounts = resolve_youtube_accounts()
        if slug not in accounts:
            raise KeyError(slug)
        if len(accounts) <= 1:
            raise JobError("Không thể xóa tài khoản YouTube cuối cùng")
        del accounts[slug]
        cfg = _load_config()
        cfg["youtube_accounts"] = accounts
        if cfg.get("default_youtube_account") == slug:
            cfg["default_youtube_account"] = next(iter(accounts))
        _save_config(cfg)
        if remove_token:
            publish_youtube.delete_token(slug)
        return {"accounts": youtube_accounts_status(), "default_youtube_account": resolve_default_youtube_account()}

    def login_youtube_account(self, account_id: str) -> dict:
        """Triggers interactive OAuth consent in browser for the named YouTube account and returns its channel title."""
        import publish_youtube
        slug = publish_youtube.normalize_account(account_id)
        if not slug:
            raise JobError("account id is required")
        token = self._youtube_token(account=slug, force_login=True)
        ch_title = ""
        try:
            ch = publish_youtube.api(token, "GET", "/youtube/v3/channels", {"part": "snippet", "mine": "true"})
            items = ch.get("items") or []
            if items:
                ch_title = items[0]["snippet"].get("title", "")
        except SystemExit as exc:
            _LOG.debug("Bỏ qua SystemExit khi lấy tên kênh YouTube: %s", exc)
        return {
            "ok": True,
            "account": slug,
            "channel_title": ch_title,
            "accounts": youtube_accounts_status(),
        }

    def list_youtube_videos(self, account: str | None = None, page_token: str | None = None, max_results: int = 50) -> dict:
        """Fetches uploaded videos and playlists from the selected YouTube account (~4 quota units)."""
        import publish_youtube
        acct = publish_youtube.normalize_account(account) or resolve_default_youtube_account()
        if not publish_youtube.has_token(acct):
            raise JobError(f"Tài khoản '{acct}' chưa đăng nhập YouTube. Hãy mở Cài đặt → bấm 'Đăng nhập' cho acc '{acct}'.")
        token = self._youtube_token(account=acct)
        quota = self._quota_for(acct)
        booked = dt.datetime.now(dt.timezone.utc)
        units = 3 if page_token else 4
        if not quota.spend(units, f"channel:{acct}", "youtube_list", now=booked):
            raise JobError(f"Không đủ YouTube quota hôm nay (cần {units} units)")
        try:
            data = publish_youtube.list_channel_videos(token, max_results=max_results, page_token=page_token)
            playlists = [] if page_token else publish_youtube.list_playlists(token)
        except (SystemExit, OSError) as err:
            quota.refund(units, f"channel:{acct}", "youtube_list", now=booked)
            raise JobError(str(err)) from err

        # Match channel videos with local jobs & local lesson files
        local_by_vid: dict[str, dict] = {}
        for j in self.store.all():
            yt = (j.get("outputs") or {}).get("youtube") or ""
            m = re.search(r"(?:youtu\.be/|v=|shorts/)([A-Za-z0-9_-]{6,})", yt)
            if m:
                local_by_vid[m.group(1)] = j

        for v in data.get("videos", []):
            j = local_by_vid.get(v["id"])
            if j:
                spec = j["spec"]
                name = spec["name"]
                out = Path(j.get("outputs", {}).get("folder") or (paths.LESSONS / name))
                desc_f = self._resolve_publish_asset(j, out, name, ".description.txt")
                thumb_f = self._resolve_publish_asset(j, out, name, ".thumb.png")
                caps = self._resolve_captions(j, out, name, is_short=False)
                v["local_job_id"] = j["id"]
                v["local_name"] = name
                v["local_description_file"] = str(desc_f) if desc_f else ""
                v["local_thumbnail_file"] = str(thumb_f) if thumb_f else ""
                v["local_caption_file"] = str(caps[0]) if caps else ""
            else:
                v["local_job_id"] = ""
                v["local_name"] = ""
                v["local_description_file"] = ""
                v["local_thumbnail_file"] = ""
                v["local_caption_file"] = ""

        data["account"] = acct
        data["playlists"] = playlists
        data["license_block"] = IMEJI_LICENSE_BLOCK
        if not page_token:
            self._record_schedule_cache(acct, data.get("videos", []), now=booked)
        return data

    YOUTUBE_SYNC_TTL_SEC = 6 * 3600

    def _schedule_cache_path(self) -> Path:
        return self.store.root / "youtube_schedule_cache.json"

    def _load_schedule_cache(self) -> dict:
        p = self._schedule_cache_path()
        if not p.is_file():
            return {}
        try:
            data = json.loads(p.read_text(encoding="utf-8"))
            return data if isinstance(data, dict) else {}
        except (OSError, ValueError):
            return {}

    def _save_schedule_cache(self, data: dict) -> None:
        p = self._schedule_cache_path()
        p.parent.mkdir(parents=True, exist_ok=True)
        tmp = p.with_suffix(".json.tmp")
        tmp.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        tmp.replace(p)

    def _record_schedule_cache(self, account: str, videos: list[dict], now: dt.datetime | None = None) -> dict:
        now = now or dt.datetime.now(dt.timezone.utc)
        slots = []
        for v in videos:
            raw_at = str(v.get("publish_at") or "").strip()
            if not raw_at:
                continue
            try:
                when = dt.datetime.fromisoformat(raw_at)
            except ValueError:
                continue
            if when.tzinfo is not None and when > now:
                slots.append({
                    "publish_at": raw_at,
                    "is_short": bool(v.get("is_short")),
                    "id": str(v.get("id") or ""),
                    "title": str(v.get("title") or ""),
                })
        entry = {"synced_at": now.isoformat(), "slots": slots}
        with self._cache_lock():
            cache = self._load_schedule_cache()
            cache[account] = entry
            self._save_schedule_cache(cache)
        return entry

    def get_youtube_schedule_cache(self, account: str | None = None) -> dict:
        import publish_youtube
        acct = publish_youtube.normalize_account(account) or resolve_default_youtube_account()
        with self._cache_lock():
            entry = self._load_schedule_cache().get(acct) or {}
        synced_at = str(entry.get("synced_at") or "")
        slots = entry.get("slots") or []
        now = dt.datetime.now(dt.timezone.utc)
        stale = True
        if synced_at:
            try:
                age = (now - dt.datetime.fromisoformat(synced_at)).total_seconds()
                stale = age > self.YOUTUBE_SYNC_TTL_SEC
            except ValueError:
                stale = True
        return {"account": acct, "synced_at": synced_at, "slots": slots, "count": len(slots), "stale": stale}

    def sync_youtube_schedule(self, account: str | None = None, force: bool = True, silent: bool = False) -> dict:
        info = self.get_youtube_schedule_cache(account)
        acct = info["account"]
        if not force and not info["stale"]:
            return {**info, "cached": True}
        try:
            first = self.list_youtube_videos(account=acct, max_results=50)
            all_videos = list(first.get("videos") or [])
            next_pt = first.get("next_page_token")
            if next_pt:
                try:
                    second = self.list_youtube_videos(account=acct, page_token=next_pt, max_results=50)
                    all_videos.extend(second.get("videos") or [])
                except JobError as exc:
                    _LOG.warning("Không tải được trang 2 danh sách video YouTube (%s): %s", acct, exc)
            self._record_schedule_cache(acct, all_videos)
            fresh = self.get_youtube_schedule_cache(acct)
            return {**fresh, "cached": False}
        except JobError as err:
            if not silent:
                raise
            return {**info, "cached": True, "warning": str(err)}

    def _channel_taken_slots(self, account: str | None = None) -> list[dt.datetime]:
        info = self.get_youtube_schedule_cache(account)
        if info["stale"] and getattr(self, "auto_sync_schedule", False):
            info = self.sync_youtube_schedule(info["account"], force=False, silent=True)
        out: list[dt.datetime] = []
        now = dt.datetime.now(dt.timezone.utc)
        for item in info.get("slots") or []:
            raw = item.get("publish_at") if isinstance(item, dict) else str(item)
            if not raw:
                continue
            try:
                dt_val = dt.datetime.fromisoformat(raw)
                if dt_val.tzinfo is not None and dt_val > now:
                    out.append(dt_val)
            except ValueError:
                continue
        return out

    def get_youtube_captions(self, video_id: str, account: str | None = None) -> list[dict]:
        import publish_youtube
        acct = publish_youtube.normalize_account(account) or resolve_default_youtube_account()
        token = self._youtube_token(account=acct)
        quota = self._quota_for(acct)
        booked = dt.datetime.now(dt.timezone.utc)
        if not quota.spend(50, video_id, "captions_list", now=booked):
            raise JobError("Không đủ YouTube quota hôm nay (cần 50 units)")
        try:
            return publish_youtube.list_video_captions(token, video_id)
        except SystemExit as err:
            quota.refund(50, video_id, "captions_list", now=booked)
            raise JobError(str(err)) from err

    def edit_youtube_video(self, video_id: str, body: dict) -> dict:
        """Edits any video on the channel: title, description, tags, privacy, publish_at, thumbnail, .srt, playlist."""
        import publish_youtube
        if not re.fullmatch(r"[A-Za-z0-9_-]{6,32}", video_id):
            raise JobError("invalid YouTube video id")
        acct = publish_youtube.normalize_account(body.get("account")) or resolve_default_youtube_account()
        token = self._youtube_token(account=acct)
        quota = self._quota_for(acct)

        want_meta = any(k in body for k in ("title", "description", "tags", "privacy", "publish_at", "clear_schedule"))
        raw_thumb = str(body.get("thumbnail_path") or "").strip().strip('"').strip("'")
        raw_cap = str(body.get("captions_path") or "").strip().strip('"').strip("'")
        playlist = str(body.get("playlist") or "").strip()

        thumb_path = None
        if raw_thumb:
            thumb_path = Path(raw_thumb) if Path(raw_thumb).is_absolute() else (paths.REPO / raw_thumb).resolve()
            if not thumb_path.is_file():
                raise JobError(f"Không tìm thấy file thumbnail: {thumb_path}")
        cap_path = None
        if raw_cap:
            cap_path = Path(raw_cap) if Path(raw_cap).is_absolute() else (paths.REPO / raw_cap).resolve()
            if not cap_path.is_file():
                raise JobError(f"Không tìm thấy file phụ đề: {cap_path}")

        if not (want_meta or thumb_path or cap_path or playlist):
            raise JobError("Không có thay đổi nào để cập nhật")

        units = (50 if want_meta else 0) + (50 if thumb_path else 0) + (400 if cap_path else 0) + (50 if playlist else 0)
        booked = dt.datetime.now(dt.timezone.utc)
        if not quota.spend(units, video_id, "youtube_edit", now=booked):
            raise JobError(f"Không đủ YouTube quota hôm nay (cần {units} units)")

        done_actions = []
        try:
            if want_meta:
                tags_raw = body.get("tags")
                tags = None
                if isinstance(tags_raw, list):
                    tags = [str(t).strip() for t in tags_raw if str(t).strip()]
                elif isinstance(tags_raw, str):
                    tags = [t.strip() for t in tags_raw.split(",") if t.strip()]
                publish_youtube.update_video_full(
                    token,
                    video_id,
                    title=body.get("title"),
                    description=body.get("description"),
                    tags=tags,
                    privacy=body.get("privacy") or None,
                    publish_at=body.get("publish_at") or None,
                    clear_schedule=bool(body.get("clear_schedule")),
                )
                done_actions.append("metadata")
            if thumb_path:
                publish_youtube.set_video_thumbnail(token, video_id, str(thumb_path))
                done_actions.append("thumbnail")
            if cap_path:
                publish_youtube.upload_captions(token, video_id, [str(cap_path)], str(body.get("caption_lang") or "ja").strip())
                done_actions.append("captions")
            if playlist:
                publish_youtube.add_video_to_playlist(token, video_id, playlist, str(body.get("privacy") or "unlisted"))
                done_actions.append("playlist")
        except SystemExit as err:
            if not done_actions:
                quota.refund(units, video_id, "youtube_edit", now=booked)
            raise JobError(str(err)) from err

        return {"ok": True, "id": video_id, "account": acct, "actions": done_actions, "units": units}

    def bulk_youtube_videos(self, body: dict) -> dict:
        """Applies bulk playlist or privacy changes to multiple YouTube videos."""
        video_ids = body.get("video_ids")
        action = str(body.get("action") or "").strip().lower()
        acct = body.get("account")
        if not isinstance(video_ids, list) or not video_ids:
            raise JobError("video_ids must be a non-empty list")
        if action not in ("playlist", "privacy"):
            raise JobError("action must be 'playlist' or 'privacy'")
        ok_ids, errors, total_units = [], [], 0
        for vid in video_ids:
            try:
                payload = (
                    {"account": acct, "playlist": body.get("playlist")}
                    if action == "playlist"
                    else {"account": acct, "privacy": body.get("privacy"), "clear_schedule": body.get("privacy") != "private"}
                )
                res = self.edit_youtube_video(str(vid), payload)
                ok_ids.append(vid)
                total_units += res["units"]
            except JobError as err:
                errors.append({"id": vid, "error": str(err)})
        return {"ok": ok_ids, "errors": errors, "units": total_units}

    def delete_youtube_video(self, video_id: str, account: str | None = None) -> dict:
        import publish_youtube
        if not re.fullmatch(r"[A-Za-z0-9_-]{6,32}", video_id):
            raise JobError("invalid YouTube video id")
        acct = publish_youtube.normalize_account(account) or resolve_default_youtube_account()
        token = self._youtube_token(account=acct)
        quota = self._quota_for(acct)
        booked = dt.datetime.now(dt.timezone.utc)
        if not quota.spend(50, video_id, "youtube_delete", now=booked):
            raise JobError("Không đủ YouTube quota hôm nay (cần 50 units)")
        try:
            publish_youtube.delete_video(token, video_id)
        except SystemExit as err:
            quota.refund(50, video_id, "youtube_delete", now=booked)
            raise JobError(str(err)) from err
        return {"deleted": video_id, "account": acct, "units": 50}

    def read_local_text(self, raw_path: str) -> str:
        """Reads a local .description.txt file safely inside the workspace repo."""
        p = Path(raw_path) if Path(raw_path).is_absolute() else (paths.REPO / raw_path).resolve()
        try:
            p.resolve().relative_to(paths.REPO.resolve())
        except ValueError as err:
            raise JobError("path must be inside the workspace") from err
        if not p.is_file():
            raise JobError(f"file not found: {p}")
        return p.read_text(encoding="utf-8")

    def teach(self, job_id: str, body: dict) -> dict:
        """Teaches textts one reading (word -> kana) for a reviewed line. The job is not rebuilt here: the reviewer
        asks for a retry, and the voice stage then runs again (its key includes the taught readings)."""
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        try:
            pron_review.teach(body.get("word", ""), body.get("reading", ""))
        except pron_review.ReviewError as error:
            raise JobError(str(error)) from error
        job["outputs"].setdefault("readings_taught", []).append(
            {"word": body["word"].strip(), "reading": body["reading"].strip()})
        job["outputs"]["readings_taught"] = job["outputs"]["readings_taught"][-200:]
        self.store.save(job)
        return job

    def accept(self, job_id: str) -> dict:
        """A person reviewed a quarantined job and accepts it: mix, QC and the publish dry run follow."""
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        if job["status"] != "quarantine":
            raise JobError(f"job is {job['status']}, not quarantine")
        job["status"] = "queued_finish"
        self.store.save(job)
        self.queue.put(("finish", job_id))
        return job

    def cancel(self, job_id: str) -> dict:
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        if job["status"] in ("done", "failed", "cancelled"):
            raise JobError(f"job is already {job['status']}")
        if not hasattr(self, "cancelled"):
            self.cancelled = set()
        self.cancelled.add(job_id)
        proc = getattr(self, "current", {}).get(job_id)
        if proc and proc.poll() is None:
            proc.terminate()
        if job["status"] in ("planned", "queued", "awaiting_approval", "queued_publish", "queued_finish", "quarantine", "waiting_quota"):
            job["status"] = "cancelled"
            self.store.save(job)
        if hasattr(self, "_mark_auto_watch_seen"):
            self._mark_auto_watch_seen((job.get("outputs") or {}).get("final"))
        return job

    def delete(self, job_id: str) -> None:
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        if job["status"] not in ("planned", "done", "failed", "cancelled"):
            raise JobError(f"only planned or finished jobs can be removed; this one is {job['status']}")
        if hasattr(self, "_mark_auto_watch_seen"):
            self._mark_auto_watch_seen((job.get("outputs") or {}).get("final"))
        self.store.delete(job_id)

    def retry(self, job_id: str, force: bool = False) -> dict:
        """Requeues a failed, cancelled or quarantined job. Stages that finished ("done") keep their result and
        _cached() skips them when their inputs still match; force=True reruns every stage."""
        job = self.store.get(job_id)
        if not job:
            raise KeyError(job_id)
        if job["status"] not in ("failed", "cancelled", "quarantine"):
            raise JobError(f"job is {job['status']}; only failed, cancelled or quarantined jobs can be retried")
        self.cancelled.discard(job_id)
        for stage, info in job["stages"].items():
            if force or info.get("status") != "done":
                job["stages"][stage] = {"status": "pending"}
        build_done = all(job["stages"].get(s, {}).get("status") == "done" for s in STAGES[:-1])
        if not force and build_done and job["stages"].get("publish", {}).get("status") != "done":
            job.update(status="queued_publish", error=None)
            self.store.save(job)
            self.queue.put(("publish", job_id))
            return job
        job.update(status="queued", error=None)
        self.store.save(job)
        self.queue.put(("build", job_id))
        return job

    # -- worker --------------------------------------------------------------------------------

    def tick_scheduler(self, now: dt.datetime | None = None) -> dict:
        """Runs one scheduler pass: wakes waiting_quota jobs, retries pending Short links, and runs Auto-Watch."""
        now = now or dt.datetime.now(dt.timezone.utc)
        woken = 0
        for job in self.store.all():
            if job["status"] != "waiting_quota":
                continue
            retry_at = (job.get("outputs") or {}).get("quota_retry_after")
            if retry_at and now >= dt.datetime.fromisoformat(retry_at):
                job["status"] = "queued_publish"
                self.store.save(job)
                self.queue.put(("publish", job["id"]))
                woken += 1
        synced_links = self._process_pending_parent_links(now)
        auto_imported = 0
        aw = resolve_auto_watch_config()
        if aw["enabled"]:
            ts_now = time.monotonic()
            if ts_now - getattr(self, "_last_auto_watch", 0.0) >= aw["interval_sec"]:
                self._last_auto_watch = ts_now
                try:
                    auto_imported = self.scan_and_import_new_lessons().get("imported", 0)
                except Exception as exc:  # noqa: BLE001
                    _LOG.warning("Tự động quét/nhập bài học mới thất bại: %s", exc)
        return {"woken": woken, "synced_links": synced_links, "auto_imported": auto_imported}

    def _scheduler(self) -> None:
        """Puts jobs that waited for the YouTube quota back in the queue once the quota has reset."""
        while True:
            aw = resolve_auto_watch_config()
            time.sleep(min(15, aw["interval_sec"]) if aw["enabled"] else 60)
            try:
                self.tick_scheduler()
            except Exception as exc:  # noqa: BLE001
                _LOG.warning("tick_scheduler gặp lỗi nền: %s", exc)

    def _loop(self) -> None:
        while True:
            kind, job_id = self.queue.get()
            job = self.store.get(job_id)
            # A stale queue entry (cancelled, or requeued by retry) must not run a job twice.
            expected = {"build": "queued", "finish": "queued_finish", "publish": "queued_publish"}[kind]
            if not job or job_id in self.cancelled or job["status"] != expected:
                continue
            try:
                if kind == "build":
                    self._build(job)
                elif kind == "finish":
                    self._finish(job)
                else:
                    self._publish(job)
            except Exception as error:  # noqa: BLE001 - a job's failure must not stop the worker
                job = self.store.get(job_id) or job
                for stage in job["stages"].values():
                    if stage["status"] == "running":
                        stage["status"] = "failed"
                job["status"] = "cancelled" if job_id in self.cancelled else "failed"
                job["error"] = str(error)
                self.store.save(job)
                self._log(job_id, f"!! {job['status']}: {error}")

    def _log(self, job_id: str, text: str) -> None:
        log = self.store.log_path(job_id)
        log.parent.mkdir(parents=True, exist_ok=True)
        with log.open("a", encoding="utf-8") as f:
            f.write(text.rstrip("\n") + "\n")

    def _cached(self, job: dict, stage: str, key: str | None, outputs: list) -> bool:
        """True when the stage finished before with the same input hash and its outputs still exist."""
        prev = job["stages"].get(stage) or {}
        if key is None or prev.get("status") != "done" or prev.get("input_hash") != key:
            return False
        if not all(Path(p).exists() for p in outputs):
            return False
        job["stages"][stage] = {**prev, "cached": True}
        self.store.save(job)
        self._log(job["id"], f"\n=== {stage}: inputs unchanged, reusing the previous result")
        return True

    def _run(self, job: dict, stage: str, cmd: list[str], key: str | None = None) -> str:
        """Runs one step, streams its output to job.log, returns stdout; raises when it fails."""
        job["stages"][stage] = {"status": "running", "started": time.time(), "input_hash": key}
        self.store.save(job)
        self._log(job["id"], f"\n=== {stage}: {' '.join(cmd)}")
        env = {**os.environ, "PYTHONIOENCODING": "utf-8", "PYTHONUTF8": "1"}
        proc = subprocess.Popen(cmd, cwd=paths.REPO, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                text=True, encoding="utf-8", errors="replace", env=env)
        self.current[job["id"]] = proc
        lines: list[str] = []
        assert proc.stdout
        for line in proc.stdout:
            lines.append(line)
            self._log(job["id"], line)
        code = proc.wait()
        self.current.pop(job["id"], None)
        if job["id"] in self.cancelled:
            raise JobError("cancelled")
        info = job["stages"][stage]
        finished_ts = time.time()
        stage_status = "done" if code == 0 else "failed"
        info.update(finished=finished_ts, exit_code=code, status=stage_status)
        self.store.save(job)
        try:
            duration_ms = max(0, int((finished_ts - float(info.get("started") or finished_ts)) * 1000))
            opencut_db.record_job_step(
                job["id"],
                stage,
                status=stage_status,
                duration_ms=duration_ms,
                details={"exit_code": code},
                db_path=self.store.db_path,
            )
        except Exception as exc:  # noqa: BLE001
            _LOG.warning("Không ghi được sự kiện kết thúc vào DB: %s", exc)
        if code != 0:
            tail = "".join(lines[-15:]).strip()
            error = JobError(f"{stage} failed (exit {code}): {tail[-1500:]}")
            error.output = "".join(lines)  # the whole output: _publish checks it for a finished upload
            raise error
        return "".join(lines)

    def _py(self, script: str, *args: str) -> list[str]:
        # The exe cannot run the scripts itself: they need a Python interpreter (OPENCUT_PYTHON, else `python`).
        python = os.environ.get("OPENCUT_PYTHON") or ("python" if paths.FROZEN else sys.executable)
        return [python, str(paths.SCRIPTS / script), *args]

    def _izumi(self, *args: str) -> list[str]:
        return self._py("izumi_bin.py", *args)

    def _lesson_args(
        self,
        spec: dict,
        out: Path,
        intro: str | None = None,
        outro: str | None = None,
    ) -> tuple[list[str], list[Path] | None]:
        """The options every stage of a job gets (the stage flag is added per call). Returns the command and,
        for a script source, the files whose bytes decide whether a stage can be reused."""
        name = spec["name"]
        inputs: list[Path] | None = None
        if spec["source"] in ("questions", "chapter"):
            cmd = self._izumi("pipeline", "qbank", "--out", str(out), "--name", name, "--title", spec["title"])
            if spec["source"] == "questions":
                for qid in spec["questions"]:
                    cmd += ["--question", str(qid)]
            else:
                cmd += ["--chapter", str(spec["chapter"])]
                if spec["limit"]:
                    cmd += ["--limit", str(spec["limit"])]
            return cmd, inputs

        if spec["source"] == "script":
            script_path = out / f"{name}.script.vi.txt"
            script_path.write_text(spec["script"].replace("\r\n", "\n"), encoding="utf-8")
            visuals = out / f"{name}.visuals.json"
            if spec["visuals"] is not None:
                visuals.write_text(json.dumps(spec["visuals"], ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        else:
            script_path = Path(spec["script_path"])
            visuals = script_path.with_name(re.sub(r"\.script(\.vi)?\.txt$|\.txt$", "", script_path.name) + ".visuals.json")
        inputs = [script_path, visuals]
        cmd = self._izumi("pipeline", "build", str(out), "--title", spec["title"])
        if spec["level"]:
            cmd += ["--level", spec["level"]]
        return cmd, inputs

    def _ensure_intro_outro(self, job: dict, spec: dict, out: Path, kind: str) -> str | None:
        val = spec.get(kind)
        if val is None:
            return None
        if isinstance(val, str) and val != "auto":
            return val
        name = spec["name"]
        title = spec["title"]
        level = spec.get("level")
        plan = spec.get("plan") or {}
        setting = str(plan.get("setting") or "").lower()
        chosen_izumi = str(plan.get("izumi_theme") or "").strip()
        iz_root = paths.REPO / "apps" / "intro" / "public" / "izumi-vn"
        if chosen_izumi and (iz_root / chosen_izumi).is_dir():
            izumi_dir = chosen_izumi
        else:
            izumi_dir = "Izumi_beach" if ("beach" in setting or "biển" in setting) else "izumi_school"

        def _pick_sprite(default_file: str) -> str:
            folder = iz_root / izumi_dir
            if (folder / default_file).is_file():
                return f"izumi-vn/{izumi_dir}/{default_file}"
            first = next((p.name for p in sorted(folder.glob("*.png"))), default_file) if folder.is_dir() else default_file
            return f"izumi-vn/{izumi_dir}/{first}"

        if kind == "intro":
            scene = {
                "scene_type": "intro",
                "avatar": "izumi-vn",
                "sprite": _pick_sprite("O01_E01_G01.png"),
                "subtitle": f"{level} 日本語" if level else "日本語レッスン",
                "title": title,
                "text": f"みなさん、こんにちは。いずみです。今日は「{title}」を勉強しましょう。",
                "translation": f"Xin chào các bạn, mình là Izumi. Hôm nay chúng ta cùng học bài {title} nhé!",
                "speaker": 1431611904,
            }
        else:
            scene = {
                "scene_type": "outro",
                "avatar": "izumi-vn",
                "sprite": _pick_sprite("O01_E02_G01.png"),
                "subtitle": "復習しよう",
                "title": "また次の授業で！",
                "text": "今日の授業はこれで終わりです。習った表現を復習しましょう。またね。",
                "translation": "Bài học hôm nay đến đây là hết. Các bạn nhớ ôn lại các mẫu câu vừa học nhé. Hẹn gặp lại!",
                "speaker": 1431611904,
            }
        if isinstance(val, dict):
            scene.update(val)
        mp4 = out / f"{name}.{kind}.mp4"
        hash_file = out / f"{name}.{kind}.hash"
        scene_json = json.dumps(scene, ensure_ascii=False, indent=2) + "\n"
        key = _hash_text(scene_json)
        if mp4.is_file() and hash_file.is_file() and hash_file.read_text(encoding="utf-8").strip() == key:
            self._log(job["id"], f"\n=== {kind} (cached) ===")
            return str(mp4)
        intro_dir = paths.REPO / "apps" / "intro"
        scene_path = out / f"{name}.{kind}.json"
        scene_path.write_text(scene_json, encoding="utf-8")
        stem = scene_path.stem
        props_path = intro_dir / "scenes" / f"{stem}.props.json"
        bun = shutil.which("bun") or str(Path.home() / ".proto" / "shims" / ("bun.exe" if os.name == "nt" else "bun"))
        env = os.environ.copy()
        shims = str(Path.home() / ".proto" / "shims")
        if shims not in env.get("PATH", ""):
            env["PATH"] = shims + os.pathsep + env.get("PATH", "")
        self._log(job["id"], f"\n=== {kind} (speak + render) ===\n")
        for step_cmd in (
            [bun, "run", "speak", str(scene_path)],
            [bun, "run", "render", str(props_path), "-o", str(mp4)],
        ):
            proc = _run_with_timeout(step_cmd, cwd=intro_dir, env=env, timeout_s=1200.0)
            if proc.stdout:
                self._log(job["id"], proc.stdout)
            if proc.stderr:
                self._log(job["id"], proc.stderr)
            if proc.returncode != 0:
                raise JobError(f"{kind} generation failed (exit {proc.returncode})")
        hash_file.write_text(key, encoding="utf-8")
        return str(mp4)

    def _brand_intro(self, job: dict, out: Path, name: str, intro_path: str | None) -> str:
        """Intro logo IZUMI project 6s (`izumi media brand-concat`) mở đầu mọi video dài: đứng trước intro
        của bài nên phụ đề, chapter và mascot được timeline dời theo như mọi intro."""
        brand = paths.REPO / "assets" / "brand" / "izumi_intro_16x9.mp4"
        if not intro_path:
            if not brand.is_file():
                raise JobError(f"missing brand intro: {brand}")
            return str(brand)
        joined = out / f"{name}.brand-intro.mp4"
        cmd = self._izumi("media", "brand-concat", str(intro_path), "-o", str(joined))
        hash_file = out / f"{name}.brand-intro.hash"
        key = _hash_text(_hash_files(brand), _hash_files(Path(intro_path)))
        if brand.is_file() and joined.is_file() and hash_file.is_file() and hash_file.read_text(encoding="utf-8").strip() == key:
            return str(joined)
        self._log(job["id"], "\n=== brand intro (logo 6s + intro of the lesson) ===")
        done = _run_with_timeout(cmd, cwd=paths.REPO, timeout_s=600.0)
        self._log(job["id"], (done.stdout + done.stderr)[-1500:])
        if done.returncode != 0 or not joined.is_file():
            raise JobError(f"brand intro failed (exit {done.returncode})")
        hash_file.write_text(_hash_text(_hash_files(brand), _hash_files(Path(intro_path))), encoding="utf-8")
        return str(joined)

    def _build(self, job: dict) -> None:
        """Stages tts -> scenes -> render. A stage whose inputs did not change is reused (_cached). When the
        engine check taught textts new readings, the voice is made again (up to 2 passes); if lines still
        fail, the job goes to QUARANTINE instead of publishing review."""
        spec = job["spec"]
        out = paths.LESSONS / spec["name"]
        out.mkdir(parents=True, exist_ok=True)
        name = spec["name"]
        job["status"] = "running"
        job["outputs"]["folder"] = str(out)
        self.store.save(job)

        base, inputs = self._lesson_args(spec, out)
        is_qbank = spec.get("source") in ("questions", "chapter")
        voices = paths.REPO / "scripts" / "lesson_voices.json"
        state = out / f"{name}.tts.json"
        project = out / f"{name}.project.json"
        video = out / f"{name}.mp4"
        job["outputs"]["video"] = str(video)

        if spec["dry_run"]:
            dry_flags = ["--stage", "tts", "--dry-run"] if is_qbank else ["--stage", "all", "--dry-run"]
            self._run(job, "tts", base + dry_flags)
            for s in ("scenes", "render", "mix", "qc", "publish"):
                job["stages"][s]["status"] = "skipped"
            job["status"] = "done"
            self.store.save(job)
            return

        intro_path = self._ensure_intro_outro(job, spec, out, "intro")
        if spec.get("format") != "shorts":
            intro_path = self._brand_intro(job, out, name, intro_path)
        outro_path = self._ensure_intro_outro(job, spec, out, "outro")
        if intro_path or outro_path:
            base, inputs = self._lesson_args(spec, out, intro=intro_path, outro=outro_path)

        if not is_qbank:
            for s in ("tts", "scenes"):
                if job["stages"][s].get("status") != "done":
                    job["stages"][s]["status"] = "skipped"
            self.store.save(job)
            build_key = _hash_text(
                name, spec["title"], spec["level"], spec.get("intro"), spec.get("outro"),
                _hash_files(*inputs, voices) if inputs else None,
            )
            if not self._cached(job, "render", build_key, [video]):
                stdout = self._run(job, "render", base + ["--stage", "all"], key=build_key)
                job["outputs"]["render"] = _last_json(stdout)
        else:
            taught = job["outputs"].get("readings_taught") or []
            tts_key = _hash_text(name, spec["title"], spec["level"], taught, _hash_files(*inputs, voices)) if inputs else None
            attempts = 2
            ran_tts = False
            engine_ok: bool | None = None
            scenes_key: str | None = None
            for attempt in range(1, attempts + 1):
                # A second pass is a real voice pass: the cached result of the first one is not valid any more.
                key = None if (attempt > 1 or ran_tts) else tts_key
                if not self._cached(job, "tts", key, [state]):
                    self._run(job, "tts", base + ["--stage", "tts"], key=key)
                    ran_tts = True
                scenes_key = _hash_text(
                    tts_key, spec["mascot"], spec["karaoke"], spec.get("intro"), spec.get("outro"), _hash_files(inputs[1])
                ) if tts_key else None
                # After a fresh voice pass the scenes are drawn again (cue times may have moved).
                ran_scenes = ran_tts or not self._cached(job, "scenes", scenes_key, [project])
                if ran_scenes:
                    try:
                        report = _last_json(self._run(job, "scenes", base + ["--stage", "scenes"], key=scenes_key)) or {}
                    except JobError as error:
                        if job["stages"]["scenes"].get("exit_code") != 3:  # 3: the scenes need a person
                            raise
                        job["status"] = "quarantine"
                        job["error"] = f"the scenes need review: {error}"
                        self.store.save(job)
                        self._log(job["id"], f"\n!! quarantine: {job['error']}")
                        send_webhook(
                            "quarantine",
                            f"Bài {name} bị đưa vào QUARANTINE (lỗi cảnh)",
                            job["error"],
                            data={"job_id": job["id"], "lesson": name, "stage": "scenes"},
                        )
                        return
                    job["outputs"]["scenes"] = report
                    self.store.save(job)
                else:
                    report = job["outputs"].get("scenes") or {}
                engine_ok = ((report.get("qc") or {}).get("engine") or {}).get("ok")
                if not report.get("retry"):
                    break
                if attempt < attempts:
                    self._log(job["id"], "\n>>> the engine check taught textts new readings: voicing the lesson again")
                    ran_tts = False  # next pass re-voices
            if engine_ok is False:
                job["status"] = "quarantine"
                job["error"] = ("engine QC still finds lines the reader cannot say right after the rebuilds (see "
                                "qc.json). Fix the script or readings, then POST /jobs/<id>/retry {\"force\": true}; "
                                "or POST /jobs/<id>/accept to continue to review")
                self.store.save(job)
                self._log(job["id"], f"\n!! quarantine: {job['error']}")
                send_webhook(
                    "quarantine",
                    f"Bài {name} bị đưa vào QUARANTINE (engine QC)",
                    job["error"],
                    data={"job_id": job["id"], "lesson": name, "stage": "engine_qc"},
                )
                return

            render_key = _hash_text(scenes_key, _hash_files(project), spec["burn_subtitles"], spec.get("format")) if scenes_key else None
            if ran_scenes or not self._cached(job, "render", render_key, [video]):
                stdout = self._run(job, "render", base + ["--stage", "render"], key=render_key)
                job["outputs"]["render"] = _last_json(stdout)
        short_video = out / f"{name}.short.mp4"
        if spec.get("format") == "shorts" and short_video.exists():
            video = short_video
            job["outputs"]["video"] = str(video)
        if not video.exists():
            raise JobError("render finished without a video; see qc.json in the lesson folder")
        self._finish(job)

    def _finish(self, job: dict) -> None:
        """Stages mix -> qc -> publish (dry run), then the job waits for a person to approve the upload."""
        spec = job["spec"]
        name = spec["name"]
        out = paths.LESSONS / name
        job["status"] = "running"
        self.store.save(job)
        video = Path(job["outputs"]["video"])
        final = out / f"{name}.final.mp4"
        mixed = out / f"{name}.mixed.mp4"
        markers = out / f"{name}.markers.json"
        ink_events = out / f"{name}.ink-events.json"
        sfx_events = out / f"{name}.sfx-events.json"

        # "brand-v2": intro IZUMI project không có nhạc nền; BGM bắt đầu sau 6s intro (trên video dài).
        mix_key = _hash_text(_hash_files(video, markers, ink_events, sfx_events), spec["bgm"], spec.get("format", "long"), "brand-v2")
        if not self._cached(job, "mix", mix_key, [final]):
            mix = self._izumi("media", "mix", str(video), "-o", str(mixed))
            if markers.exists():
                mix += ["--markers", str(markers)]
            if ink_events.exists():
                mix += ["--ink-events", str(ink_events)]
            if sfx_events.exists():
                mix += ["--sfx-events", str(sfx_events)]
            if spec.get("format") != "shorts":
                mix += ["--bgm-delay", "6"]
            if spec["bgm"]:
                mix += ["--bgm", spec["bgm"]]
            else:
                mix += ["--mood", "shorts" if spec.get("format") == "shorts" else "long"]
            self._run(job, "mix", mix, key=mix_key)
            brand = self._izumi("media", "brand-apply", str(mixed), "-o", str(final))
            if spec.get("format") == "shorts":
                brand.append("--short")
            self._run(job, "mix", brand, key=mix_key)
        job["outputs"]["final"] = str(final)

        qc_key = _hash_text(_hash_files(final), spec.get("format"))
        if not self._cached(job, "qc", qc_key, [out / f"{name}.qc-report.json"]):
            qc_cmd = self._izumi("media", "qc-video", str(final))
            if spec.get("format") == "shorts":
                qc_cmd.append("--short")
            self._run(job, "qc", qc_cmd, key=qc_key)
            self._qc_report(job, out, name)

        if spec.get("format") != "shorts":
            self._thumbnail(job, out, name)
        self._run(job, "publish", self._publish_cmd(job, dry_run=True))
        job["stages"]["publish"]["status"] = "dry_run"
        job["status"] = "awaiting_approval"
        self.store.save(job)
        self._log(job["id"], f"\n>>> watch {final}, then POST /jobs/{job['id']}/publish to upload")

    def _thumbnail(self, job: dict, out: Path, name: str) -> None:
        """The 1280x720 thumbnail (Remotion renderStill, `lesson.ts thumbnail`) for the upload. A failure only
        leaves the video without a thumbnail: it is recorded as a warning, the job goes on."""
        spec = job["spec"]
        is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))
        meta = out / f"{name}.thumb.json"
        png = out / f"{name}.thumb.png"
        if not meta.exists():
            thumb_spec = {
                "lessonLabel": name,
                "topic": spec.get("title", "") or name,
                **({"short": True} if is_short else {}),
                **(spec.get("thumbnail") if isinstance(spec.get("thumbnail"), dict) else {}),
            }
            meta.write_text(json.dumps(thumb_spec, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        node = os.environ.get("OPENCUT_NODE", "node")
        cmd = [node, "scripts/lesson.ts", "thumbnail", str(meta), "-o", str(png)]
        if is_short:
            cmd.append("--short")
        done = _run_with_timeout(cmd, cwd=paths.REPO / "apps" / "intro", timeout_s=300.0, merge_stderr=True, raise_on_timeout=False)
        self._log(job["id"], f"\n=== thumbnail\n{done.stdout[-1500:]}")
        if done.returncode != 0 or not png.exists():
            job["outputs"].setdefault("warnings", []).append("thumbnail not rendered; publish without it")

    def _qc_report(self, job: dict, out: Path, name: str) -> None:
        """The full QC (voice, pronunciation, layout) as a report file. It does not fail the job: the
        status is recorded, and the publish step refuses unless it is PASSED."""
        report_path = out / f"{name}.qc-report.json"
        cmd = self._py("lesson_qc.py", "report", str(out / f"{name}.project.json"), "--out", str(report_path))
        if (out / f"{name}.words.json").exists():
            cmd += ["--words", str(out / f"{name}.words.json")]
        if (out / "stills").is_dir():
            cmd += ["--stills", str(out / "stills")]
        done = _run_with_timeout(cmd, cwd=paths.REPO, timeout_s=300.0, merge_stderr=True, raise_on_timeout=False)
        self._log(job["id"], f"\n=== qc report: {' '.join(cmd)}\n{done.stdout}")
        status = "UNKNOWN"
        if report_path.exists():
            status = json.loads(report_path.read_text(encoding="utf-8")).get("status", status)
        job["outputs"]["qc_status"] = status
        job["outputs"]["qc_report"] = str(report_path)
        if status != "PASSED":
            job["outputs"].setdefault("warnings", []).append(
                f"QC status {status}: publishing is blocked until it is PASSED (see {report_path.name})")

    def _qc_report_path(self, job: dict) -> Path:
        if job.get("outputs", {}).get("qc_report"):
            return Path(job["outputs"]["qc_report"])
        out = Path(job.get("outputs", {}).get("folder") or (paths.LESSONS / job["spec"]["name"]))
        direct = out / f"{job['spec']['name']}.qc-report.json"
        if direct.exists() or out.name == job["spec"]["name"]:
            return direct
        parent_report = out / f"{out.name}.qc-report.json"
        return parent_report if parent_report.exists() else direct

    def _resolve_publish_asset(self, job: dict, out: Path, name: str, suffix: str) -> Path | None:
        """Finds a publish asset (<name><suffix>), falling back to dot-named Short files
        (e.g. minna-16.short-1.description.txt when job name is minna-16-short-1)."""
        candidates = [out / f"{name}{suffix}"]
        final = (job.get("outputs") or {}).get("final")
        if final:
            final_path = Path(final)
            if final_path.name.endswith(".final.mp4"):
                stem = final_path.name[:-len(".final.mp4")]
                candidates.append(final_path.with_name(f"{stem}{suffix}"))
        match = re.fullmatch(r"(.+)-(short(?:-\d+)?)", name)
        if match:
            candidates.append(out / f"{match.group(1)}.{match.group(2)}{suffix}")
        for path in candidates:
            if path.exists():
                return path
        return None

    def _resolve_captions(self, job: dict, out: Path, name: str, is_short: bool) -> list[Path]:
        """Resolves subtitle files (.srt/.vtt): explicit pub['captions'] first, else <name>.srt/.vtt or textts/*.srt."""
        pub = (job.get("spec") or {}).get("publish") or {}
        explicit = pub.get("captions")
        if explicit:
            items = [explicit] if isinstance(explicit, str) else list(explicit)
            return [Path(p) for p in items if p and Path(p).exists()]
        if is_short:
            return []
        for ext in (".srt", ".vtt"):
            if found := self._resolve_publish_asset(job, out, name, ext):
                return [found]
        if (out / "textts").exists():
            for srt in sorted((out / "textts").glob("*.srt")):
                return [srt]
        return []

    def _append_common_publish_args(self, cmd: list[str], job: dict, out: Path, name: str, is_short: bool, dry_run: bool) -> None:
        pub = job["spec"]["publish"]
        if pub.get("description"):
            cmd += ["--description", pub["description"]]
        elif desc_file := self._resolve_publish_asset(job, out, name, ".description.txt"):
            cmd += ["--description-file", str(desc_file)]
        if pub.get("allow_nonstandard_description"):
            cmd.append("--allow-nonstandard-description")
        if is_short:
            cmd.append("--short")
        if markers := self._resolve_publish_asset(job, out, name, ".markers.json"):
            cmd += ["--markers", str(markers)]
        thumb = Path(pub["thumbnail"]) if pub.get("thumbnail") and Path(pub["thumbnail"]).exists() else self._resolve_publish_asset(job, out, name, ".thumb.png")
        if thumb:
            cmd += ["--thumbnail", str(thumb)]
        for srt in self._resolve_captions(job, out, name, is_short):
            cmd += ["--captions", str(srt)]
        if pub.get("publish_at"):
            cmd += ["--publish-at", pub["publish_at"]]
        if dry_run:
            cmd.append("--dry-run")
        else:
            cmd += ["--qc-report", str(self._qc_report_path(job))]
            if pub.get("qc_override"):
                cmd += ["--qc-override", str(pub["qc_override"])]

    def _publish_cmd(self, job: dict, dry_run: bool) -> list[str]:
        spec = job["spec"]
        name = spec["name"]
        out = Path(job.get("outputs", {}).get("folder") or (paths.LESSONS / name))
        is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))
        pub = spec["publish"]
        yt_acct = pub.get("youtube_account") or resolve_default_youtube_account()
        cmd = self._py("publish_youtube.py", job["outputs"]["final"], "--title", pub.get("title") or spec["title"],
                       "--privacy", pub.get("privacy", "unlisted"),
                       "--client", pub.get("client") or resolve_youtube_client_for(yt_acct) or "-")
        if yt_acct:
            cmd += ["--account", str(yt_acct)]
        if pub.get("playlist"):
            cmd += ["--playlist", pub["playlist"]]
        if pub.get("tags"):
            cmd += ["--tags", pub["tags"]]
        if pub.get("caption_lang"):
            cmd += ["--caption-lang", str(pub["caption_lang"])]
        self._append_common_publish_args(cmd, job, out, name, is_short, dry_run)
        return cmd

    def _facebook_publish_cmd(self, job: dict, dry_run: bool) -> list[str]:
        spec = job["spec"]
        name = spec["name"]
        out = Path(job.get("outputs", {}).get("folder") or (paths.LESSONS / name))
        is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))
        pub = spec["publish"]
        cmd = self._py("publish_facebook.py", job["outputs"]["final"], "--title", pub.get("title") or spec["title"],
                       "--privacy", pub.get("privacy", "unlisted"))
        creds = pub.get("facebook_credentials") or resolve_facebook_credentials()
        if creds:
            cmd += ["--credentials", creds]
        yt_url = (job.get("outputs") or {}).get("youtube")
        if yt_url:
            cmd += ["--youtube-url", yt_url]
        self._append_common_publish_args(cmd, job, out, name, is_short, dry_run)
        return cmd

    def _publish_units(self, job: dict) -> int:
        """Quota the upload needs: the video, the first subtitle file, the thumbnail, the playlist."""
        spec = job["spec"]
        name = spec["name"]
        out = Path(job.get("outputs", {}).get("folder") or (paths.LESSONS / name))
        is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))
        captions_count = len(self._resolve_captions(job, out, name, is_short))
        has_thumb = bool(spec["publish"].get("thumbnail") and Path(spec["publish"]["thumbnail"]).exists()) or (
            self._resolve_publish_asset(job, out, name, ".thumb.png") is not None
        )
        return youtube_quota.upload_units(captions=captions_count,
                                          thumbnail=has_thumb,
                                          playlist=bool(spec["publish"].get("playlist")))

    def _check_quota_warning(self, now: dt.datetime) -> None:
        day = youtube_quota.pacific_day(now)
        limit = max(1, int(self.quota.limit))
        used = self.quota.used(day)
        pct = round(used * 100.0 / limit, 1)
        warn_pct = resolve_quota_warn_pct()
        if pct < warn_pct:
            return
        with self._quota_warn_lock:
            if self._quota_warned_day == day:
                return
            self._quota_warned_day = day
        remaining = max(0, limit - used)
        send_webhook(
            "quota_warning",
            f"YouTube Quota đã đạt {pct}% ({used}/{limit})",
            f"Ngày Pacific {day} còn {remaining} units (ngưỡng cảnh báo {warn_pct}%).",
            data={"day": day, "used": used, "limit": limit, "remaining": remaining, "pct": pct, "warn_pct": warn_pct},
        )

    def _find_parent_youtube_url(self, job: dict, out: Path) -> str | None:
        parent_name = ((job.get("spec") or {}).get("plan") or {}).get("parent_lesson") or out.name
        all_jobs = self.store.all()
        if not isinstance(all_jobs, list):
            return None
        for other in all_jobs:
            if other.get("id") == job.get("id"):
                continue
            if (other.get("spec") or {}).get("name") == parent_name and (other.get("outputs") or {}).get("youtube"):
                return other["outputs"]["youtube"]
        return None

    def _ensure_description(self, job: dict) -> None:
        """Auto-generates a standard .description.txt if missing, and injects the parent long-lesson YouTube link into Shorts."""
        spec = job["spec"]
        pub = spec.setdefault("publish", {})
        if pub.get("description") or pub.get("allow_nonstandard_description"):
            return
        name = spec["name"]
        out = Path(job.get("outputs", {}).get("folder") or (paths.LESSONS / name))
        if not out.is_dir():
            return
        is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))
        parent_yt = self._find_parent_youtube_url(job, out) if is_short else None
        existing = self._resolve_publish_asset(job, out, name, ".description.txt")
        if existing:
            if parent_yt:
                try:
                    txt = existing.read_text(encoding="utf-8")
                    updated_txt = _inject_parent_link_text(txt, parent_yt)
                    if updated_txt != txt:
                        existing.write_text(updated_txt, encoding="utf-8")
                        self._log(job["id"], f"\n>>> injected parent YouTube link into {existing.name}: {parent_yt}")
                except OSError as exc:

                    _LOG.warning("runner background error: %s", exc)
            return

        final = (job.get("outputs") or {}).get("final")
        if final and Path(final).name.endswith(".final.mp4"):
            stem = Path(final).name[:-len(".final.mp4")]
            target = Path(final).with_name(f"{stem}.description.txt")
        else:
            target = out / f"{name}.description.txt"
        vis = self._resolve_publish_asset(job, out, name, ".visuals.json")
        desc_text = generate_standard_description(pub.get("title") or spec.get("title") or name, vis, is_short, parent_yt)
        try:
            target.write_text(desc_text, encoding="utf-8")
            self._log(job["id"], f"\n>>> auto-generated standard description: {target}")
        except OSError:
            pub["description"] = desc_text

    def _auto_shift_publish_at(self, job: dict, targets: list[str]) -> None:
        """If publish_at expired (e.g. after waiting for quota), shifts it to the next free slot automatically."""
        pub = (job.get("spec") or {}).get("publish") or {}
        raw_at = pub.get("publish_at")
        if not raw_at:
            return
        try:
            when = dt.datetime.fromisoformat(raw_at)
        except (TypeError, ValueError):
            return
        now = dt.datetime.now(dt.timezone.utc)
        min_buffer = 900 if "facebook" in targets else 60
        if when.tzinfo is not None and (when.astimezone(dt.timezone.utc) - now).total_seconds() >= min_buffer:
            return
        offset_str = "+07:00"
        if when.tzinfo is not None:
            off_s = when.utcoffset()
            if off_s is not None:
                total_min = int(off_s.total_seconds() // 60)
                sign = "+" if total_min >= 0 else "-"
                total_min = abs(total_min)
                offset_str = f"{sign}{total_min // 60:02d}:{total_min % 60:02d}"
        spec = job["spec"]
        is_short = spec.get("format") == "shorts" or bool((spec.get("plan") or {}).get("parent_lesson"))
        slot = {"preset": "shorts", "utc_offset": offset_str} if is_short else {"preset": "long", "hour": 19, "utc_offset": offset_str}
        all_jobs = self.store.all()
        if not isinstance(all_jobs, list):
            all_jobs = []
        acct = pub.get("youtube_account") or resolve_default_youtube_account()
        new_at = choose_publish_at(
            all_jobs,
            slot,
            now,
            exclude=job["id"],
            extra_taken=self._channel_taken_slots(acct) if "youtube" in targets else None,
        )
        pub["publish_at"] = new_at
        job["outputs"]["auto_shifted"] = {"from": raw_at, "to": new_at}
        self.store.save(job)
        self._log(job["id"], f"\n>>> publish_at {raw_at} expired; auto-shifted to {new_at}")

    def _publish(self, job: dict) -> None:
        """Uploads to configured targets (YouTube and/or Facebook Page).
        For YouTube, books daily quota first and waits (`waiting_quota`) if exhausted."""
        targets = resolve_publish_targets((job.get("spec") or {}).get("publish", {}).get("targets"))
        if hasattr(self, "_ensure_description"):
            self._ensure_description(job)
        if hasattr(self, "_auto_shift_publish_at"):
            self._auto_shift_publish_at(job, targets)

        yt_acct = (job.get("spec") or {}).get("publish", {}).get("youtube_account") or resolve_default_youtube_account()
        quota = self._quota_for(yt_acct) if hasattr(self, "_quota_for") else self.quota
        if "youtube" in targets and not job["outputs"].get("youtube"):
            units = self._publish_units(job)
            booked = dt.datetime.now(dt.timezone.utc)
            if not quota.spend(units, job["id"], "upload", now=booked):
                job["status"] = "waiting_quota"
                job["outputs"]["quota_retry_after"] = youtube_quota.next_reset().isoformat()
                self.store.save(job)
                self._log(job["id"], f"\n>>> YouTube quota is used up today; retry after {job['outputs']['quota_retry_after']}")
                day = youtube_quota.pacific_day(booked)
                used = quota.used(day)
                limit = quota.limit
                send_webhook(
                    "quota_exhausted",
                    f"Hết YouTube Quota hôm nay — tạm hoãn {job['spec']['name']}",
                    f"Cần {units} units nhưng chỉ còn {max(0, limit - used)}/{limit}. Tự thử lại sau {job['outputs']['quota_retry_after']}.",
                    data={"job_id": job["id"], "lesson": job["spec"]["name"], "units": units, "used": used,
                          "limit": limit, "retry_after": job["outputs"]["quota_retry_after"]},
                )
                return
            self._check_quota_warning(booked)
            job["status"] = "publishing"
            self.store.save(job)
            try:
                stdout = self._run(job, "publish", self._publish_cmd(job, dry_run=False))
            except JobError as error:
                output = getattr(error, "output", "") or ""
                uploaded = re.search(r"Uploaded:\s*(https://youtu\.be/\S+)", output)
                if uploaded:
                    # The video is on YouTube; a later step (captions, thumbnail, playlist) failed. Keep the URL
                    # so a retry does not upload the video a second time; the failed step is left to a person.
                    job["outputs"]["youtube"] = uploaded.group(1)
                    job["outputs"]["youtube_incomplete"] = str(error)[-500:]
                    self.store.save(job)
                    self._log(job["id"], f"\n>>> uploaded {uploaded.group(1)} but a later step failed; the URL is kept "
                                         "so a retry will not upload again. Finish the failed step on YouTube by hand.")
                else:
                    quota.refund(units, job["id"], "upload", now=booked)
                    self._log(job["id"], f"\n>>> upload refused before it started: {units} units given back to the quota")
                raise
            found = re.search(r"https://youtu\.be/\S+", stdout)
            job["outputs"]["youtube"] = found.group(0) if found else None
            self.store.save(job)
        else:
            job["status"] = "publishing"
            self.store.save(job)

        if "facebook" in targets and not job["outputs"].get("facebook"):
            fb_out = self._run(job, "publish", self._facebook_publish_cmd(job, dry_run=False))
            fb_found = re.search(r"https://www\.facebook\.com/\S+", fb_out)
            job["outputs"]["facebook"] = fb_found.group(0) if fb_found else None

        job["status"] = "done"
        self.store.save(job)
        is_short = (job.get("spec") or {}).get("format") == "shorts" or bool(((job.get("spec") or {}).get("plan") or {}).get("parent_lesson"))
        if not is_short and (job.get("outputs") or {}).get("youtube"):
            try:
                self._backfill_shorts_parent_links(job)
            except Exception as err:  # noqa: BLE001 - never fail the completed long lesson
                self._log(job["id"], f"\n>>> backfill Shorts parent link skipped: {err}")

    def _sync_short_parent_link(
        self,
        short_job: dict,
        parent_url: str,
        parent_name: str,
        account: str | None = None,
        from_retry: bool = False,
    ) -> str:
        """Injects parent lesson YouTube link into an already-uploaded Short's description (+50u, or queues on quota exhaustion)."""
        outputs = short_job.setdefault("outputs", {})
        if not outputs.get("youtube") or outputs.get("parent_link_synced") == parent_url:
            return "skipped"
        spec = short_job["spec"]
        name = spec["name"]
        pub = spec.setdefault("publish", {})
        out = Path(outputs.get("folder") or (paths.LESSONS / name))
        acct = pub.get("youtube_account") or account or resolve_default_youtube_account()

        desc_file = self._resolve_publish_asset(short_job, out, name, ".description.txt") if out.is_dir() else None
        desc_text = ""
        if desc_file and desc_file.is_file():
            try:
                raw = desc_file.read_text(encoding="utf-8")
                if parent_url in raw and outputs.get("parent_link_synced") == parent_url:
                    return "skipped"
                desc_text = _inject_parent_link_text(raw, parent_url)
                if desc_text != raw:
                    desc_file.write_text(desc_text, encoding="utf-8")
            except OSError:
                desc_text = ""
        if not desc_text:
            raw_pub_desc = str(pub.get("description") or "").strip()
            if raw_pub_desc:
                desc_text = _inject_parent_link_text(raw_pub_desc, parent_url)
            else:
                vis = self._resolve_publish_asset(short_job, out, name, ".visuals.json") if out.is_dir() else None
                desc_text = generate_standard_description(pub.get("title") or spec.get("title") or name, vis, True, parent_url)
                if out.is_dir():
                    final = outputs.get("final")
                    target = (
                        Path(final).with_name(f"{Path(final).name[:-len('.final.mp4')]}.description.txt")
                        if final and Path(final).name.endswith(".final.mp4")
                        else (out / f"{name}.description.txt")
                    )
                    try:
                        target.write_text(desc_text, encoding="utf-8")
                    except OSError as exc:

                        _LOG.warning("runner background error: %s", exc)

        try:
            self.update_published_youtube(short_job["id"], {
                "update_description": True,
                "description": desc_text,
                "youtube_account": acct,
                "allow_nonstandard_description": bool(pub.get("allow_nonstandard_description")),
            })
        except JobError as err:
            msg = str(err)
            if "not enough YouTube quota" in msg:
                outputs["pending_parent_link"] = {
                    "parent_url": parent_url,
                    "parent_name": parent_name,
                    "account": acct,
                    "retry_after": youtube_quota.next_reset().isoformat(),
                }
                self.store.save(short_job)
                self._log(short_job["id"], f"\n>>> pending parent link update (quota exhausted); retry after {outputs['pending_parent_link']['retry_after']}")
                return "queued_quota"
            if from_retry:
                outputs.pop("pending_parent_link", None)
                outputs["parent_link_error"] = msg
                self.store.save(short_job)
            self._log(short_job["id"], f"\n>>> failed to backfill parent link: {err}")
            return "error"

        outputs.pop("pending_parent_link", None)
        outputs.pop("parent_link_error", None)
        outputs["parent_link_synced"] = parent_url
        pub["description"] = desc_text
        self.store.save(short_job)
        self._log(short_job["id"], f"\n>>> synced parent YouTube link into published Short: {parent_url}")
        return "synced"

    def _backfill_shorts_parent_links(self, long_job: dict) -> list[dict]:
        """Finds already-uploaded Shorts in the same folder (or referencing parent_lesson) on the same YouTube account and injects the parent URL."""
        parent_url = (long_job.get("outputs") or {}).get("youtube") or ""
        if not parent_url:
            return []
        parent_spec = long_job.get("spec") or {}
        parent_name = str(parent_spec.get("name") or "")
        acct = (parent_spec.get("publish") or {}).get("youtube_account") or resolve_default_youtube_account()
        raw_folder = (long_job.get("outputs") or {}).get("folder") or str(paths.LESSONS / parent_name)
        try:
            parent_folder = str(Path(raw_folder).resolve()).lower()
        except OSError:
            parent_folder = str(raw_folder).lower()

        results = []
        for other in self.store.all():
            if other.get("id") == long_job.get("id"):
                continue
            ospec = other.get("spec") or {}
            is_short = ospec.get("format") == "shorts" or bool((ospec.get("plan") or {}).get("parent_lesson"))
            if not is_short or not (other.get("outputs") or {}).get("youtube"):
                continue
            short_acct = (ospec.get("publish") or {}).get("youtube_account") or resolve_default_youtube_account()
            if short_acct != acct:
                continue
            o_parent = (ospec.get("plan") or {}).get("parent_lesson")
            o_raw_folder = (other.get("outputs") or {}).get("folder") or ""
            try:
                o_folder = str(Path(o_raw_folder).resolve()).lower() if o_raw_folder else ""
            except OSError:
                o_folder = o_raw_folder.lower()
            same_parent = (o_parent == parent_name) or (parent_folder and o_folder and o_folder == parent_folder)
            if not same_parent:
                continue
            status = self._sync_short_parent_link(other, parent_url, parent_name, account=short_acct)
            results.append({"job_id": other["id"], "name": ospec.get("name"), "status": status})
        return results

    def _process_pending_parent_links(self, now: dt.datetime) -> int:
        synced = 0
        for job in self.store.all():
            pending = (job.get("outputs") or {}).get("pending_parent_link")
            if not isinstance(pending, dict):
                continue
            retry_at = pending.get("retry_after")
            try:
                due = not retry_at or now >= dt.datetime.fromisoformat(str(retry_at))
            except ValueError:
                due = True
            if not due:
                continue
            res = self._sync_short_parent_link(
                job,
                str(pending.get("parent_url") or ""),
                str(pending.get("parent_name") or ""),
                account=pending.get("account"),
                from_retry=True,
            )
            if res == "synced":
                synced += 1
        return synced


