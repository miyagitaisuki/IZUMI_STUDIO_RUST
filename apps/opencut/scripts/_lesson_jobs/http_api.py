from __future__ import annotations

import hmac
import json
import logging
import re
import sys
from http.server import BaseHTTPRequestHandler
from pathlib import Path

import pron_review
import youtube_quota

from _lesson_jobs import paths
from _lesson_jobs.errors import (
    JobError,
)
from _lesson_jobs.store import (
    Store,
    jobs_query,
    validate,
)
from _lesson_jobs.config import (
    _load_config,
    _load_weekly_plans,
    _public_config,
    _save_config,
    has_facebook_auth,
    normalize_playlist_rules,
    resolve_default_youtube_account,
    resolve_facebook_credentials,
    resolve_publish_targets,
    resolve_webhook_url,
    resolve_youtube_accounts,
    send_webhook,
)
from _lesson_jobs.publish import (
    list_local_videos,
    scan_assets,
)
from _lesson_jobs.runner import (
    Runner,
)

_LOG = logging.getLogger("lesson_jobs")


TOKEN_ENV = "LESSON_JOBS_TOKEN"
LOOPBACK_HOSTS = {"127.0.0.1", "localhost", "::1"}


def bind_problem(host: str, token: str | None) -> str | None:
    """Refuse a non-loopback bind without a token: state-changing endpoints must not be open to the LAN."""
    if host in LOOPBACK_HOSTS or token:
        return None
    return f"--host {host} is not loopback: set {TOKEN_ENV} so that POST requests need a Bearer token"


def authorized(header: str | None, token: str | None) -> bool:
    """With no token configured, POST is open (loopback only). With one, it needs `Authorization: Bearer <token>`."""
    if not token:
        return True
    return header is not None and hmac.compare_digest(header.encode("utf-8"), f"Bearer {token}".encode("utf-8"))


def make_handler(store: Store, runner: Runner, token: str | None = None):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, fmt, *args):  # quieter than the default; safe under pythonw.exe
            if sys.stderr is not None:
                sys.stderr.write(f"{self.command} {self.path} -> {args[1] if len(args) > 1 else ''}\n")

        def _send(self, code: int, payload, content_type: str = "application/json") -> None:
            data = (json.dumps(payload, ensure_ascii=False, indent=2) if content_type == "application/json"
                    else payload).encode("utf-8")
            self.send_response(code)
            self.send_header("Content-Type", f"{content_type}; charset=utf-8")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def _body(self) -> dict:
            length = int(self.headers.get("Content-Length") or 0)
            if length > 2_000_000:
                raise JobError("body too large")
            raw = self.rfile.read(length) if length else b"{}"
            try:
                return json.loads(raw.decode("utf-8") or "{}")
            except (json.JSONDecodeError, UnicodeDecodeError) as error:
                raise JobError(f"invalid JSON: {error}") from error

        def do_GET(self):
            parts = [p for p in self.path.split("?")[0].split("/") if p]
            if parts in ([], ["dashboard"]):
                return self._send(200, (paths.SCRIPTS / "lesson_dashboard.html").read_text(encoding="utf-8"), "text/html")
            if parts == ["health"]:
                return self._send(200, {"ok": True, "queued": runner.queue.qsize()})
            if parts == ["quota"]:
                import urllib.parse
                qs = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
                acct = (qs.get("account") or [None])[0]
                qledger = runner._quota_for(acct) if hasattr(runner, "_quota_for") else runner.quota
                day = youtube_quota.pacific_day()
                used = qledger.used(day)
                limit = qledger.limit
                return self._send(200, {"day": day, "used": used, "limit": limit, "remaining": max(0, limit - used),
                                        "account": acct or resolve_default_youtube_account()})
            if parts == ["config"]:
                return self._send(200, _public_config())
            if parts == ["facebook", "verify"]:
                if not has_facebook_auth():
                    return self._send(200, {"ok": False, "error": "chưa cấu hình Facebook Page"})
                import publish_facebook
                try:
                    pid, tok = publish_facebook.load_credentials(resolve_facebook_credentials())
                    return self._send(200, publish_facebook.verify_page_token(pid, tok))
                except SystemExit as err:
                    return self._send(200, {"ok": False, "error": str(err)})
            if parts == ["assets"]:  # read-only: updating SKILL.md is POST /assets/sync-docs
                return self._send(200, scan_assets(sync_md=False))
            if parts == ["local-videos"]:
                return self._send(200, list_local_videos(runner._lessons_dir(), store.all()))
            if parts == ["youtube", "schedule-cache"]:
                import urllib.parse
                qs = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
                acct = (qs.get("account") or [None])[0]
                return self._send(200, runner.get_youtube_schedule_cache(acct))
            if parts == ["youtube", "videos"]:
                import urllib.parse
                qs = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
                pt = (qs.get("page_token") or [None])[0]
                acct = (qs.get("account") or [None])[0]
                try:
                    return self._send(200, runner.list_youtube_videos(account=acct, page_token=pt))
                except JobError as err:
                    return self._send(400, {"error": str(err)})
            if len(parts) == 4 and parts[:2] == ["youtube", "videos"] and parts[3] == "captions":
                import urllib.parse
                qs = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
                acct = (qs.get("account") or [None])[0]
                try:
                    return self._send(200, runner.get_youtube_captions(parts[2], account=acct))
                except JobError as err:
                    return self._send(400, {"error": str(err)})
            if parts == ["local-text"]:
                import urllib.parse
                qs = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
                fp = (qs.get("path") or [""])[0]
                try:
                    return self._send(200, {"text": runner.read_local_text(fp)})
                except JobError as err:
                    return self._send(400, {"error": str(err)})
            if parts == ["weekly-plans"]:
                return self._send(200, _load_weekly_plans(store.root))
            if parts == ["jobs"]:
                import urllib.parse
                qs = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
                if not qs:  # unchanged: every job, full rows (the CLI and older clients read this)
                    return self._send(200, store.all())
                try:
                    return self._send(200, store.list(**jobs_query(qs)))
                except JobError as err:
                    return self._send(400, {"error": str(err)})
            if parts == ["jobs", "summary"]:
                return self._send(200, store.summary())
            if len(parts) >= 2 and parts[0] == "jobs":
                job = store.get(parts[1])
                if not job:
                    return self._send(404, {"error": "no such job"})
                if len(parts) == 2:
                    return self._send(200, job)
                if parts[2:] == ["review"]:
                    folder = paths.LESSONS / job["spec"]["name"]
                    return self._send(200, {"lines": pron_review.flagged(folder, job["spec"]["name"]),
                                            "taught": job["outputs"].get("readings_taught") or []})
                if len(parts) == 4 and parts[2] == "clip":
                    try:
                        audio = pron_review.clip(paths.LESSONS / job["spec"]["name"], job["spec"]["name"], parts[3])
                    except pron_review.ReviewError as error:
                        return self._send(400, {"error": str(error)})
                    self.send_response(200)
                    self.send_header("Content-Type", "audio/mpeg")
                    self.send_header("Content-Length", str(len(audio)))
                    self.end_headers()
                    self.wfile.write(audio)
                    return
                if parts[2:] == ["video"]:
                    raw_path = (job.get("outputs") or {}).get("final") or (job.get("outputs") or {}).get("video")
                    if not raw_path or not Path(raw_path).is_file():
                        return self._send(404, {"error": "video file not found"})
                    vpath = Path(raw_path)
                    size = vpath.stat().st_size
                    rng = self.headers.get("Range")
                    start, end = 0, size - 1
                    status = 200
                    if rng and rng.startswith("bytes="):
                        m = re.match(r"bytes=(\d+)-(\d*)", rng)
                        if m:
                            start = int(m.group(1))
                            end = int(m.group(2)) if m.group(2) else size - 1
                            end = min(end, size - 1)
                            if start > end or start >= size:
                                self.send_response(416)
                                self.send_header("Content-Range", f"bytes */{size}")
                                self.end_headers()
                                return
                            status = 206
                    length = end - start + 1
                    self.send_response(status)
                    self.send_header("Content-Type", "video/mp4")
                    self.send_header("Accept-Ranges", "bytes")
                    self.send_header("Content-Length", str(length))
                    if status == 206:
                        self.send_header("Content-Range", f"bytes {start}-{end}/{size}")
                    self.end_headers()
                    with vpath.open("rb") as f:
                        f.seek(start)
                        left = length
                        while left > 0:
                            chunk = f.read(min(65536, left))
                            if not chunk:
                                break
                            self.wfile.write(chunk)
                            left -= len(chunk)
                    return
                if parts[2:] == ["log"]:
                    log = store.log_path(parts[1])
                    return self._send(200, log.read_text(encoding="utf-8") if log.exists() else "", "text/plain")
                if parts[2:] == ["publish-assets"]:
                    return self._send(200, runner.publish_assets_info(parts[1]))
            self._send(404, {"error": "not found"})

        def do_POST(self):
            parts = [p for p in self.path.split("?")[0].split("/") if p]
            if not authorized(self.headers.get("Authorization"), token):
                return self._send(401, {"error": f"missing or wrong Bearer token (set {TOKEN_ENV})"})
            try:
                body = self._body()
                if parts == ["jobs"]:
                    return self._send(201, runner.submit(validate(body)))
                if parts == ["assets", "sync-docs"]:
                    return self._send(200, scan_assets(sync_md=True))
                if parts == ["config"]:
                    cfg = _load_config()
                    if "youtube_client" in body:
                        cpath = str(body.get("youtube_client") or "").strip().strip('"').strip("'")
                        if cpath and not Path(cpath).is_file():
                            raise JobError(f"no such file: {cpath}")
                        cfg["youtube_client"] = cpath
                    if "facebook_credentials" in body:
                        fpath = str(body.get("facebook_credentials") or "").strip().strip('"').strip("'")
                        if fpath and not Path(fpath).is_file():
                            raise JobError(f"no such file: {fpath}")
                        cfg["facebook_credentials"] = fpath
                    if "publish_targets" in body:
                        cfg["publish_targets"] = resolve_publish_targets(body.get("publish_targets"))
                    if "webhook_url" in body:
                        wurl = str(body.get("webhook_url") or "").strip()
                        if wurl and not (wurl.startswith("http://") or wurl.startswith("https://")):
                            raise JobError("webhook_url must start with http:// or https://")
                        cfg["webhook_url"] = wurl
                    if "quota_warn_pct" in body:
                        try:
                            pct = int(round(float(body.get("quota_warn_pct"))))
                        except (TypeError, ValueError):
                            raise JobError("quota_warn_pct must be a number between 1 and 100")
                        if not (1 <= pct <= 100):
                            raise JobError("quota_warn_pct must be between 1 and 100")
                        cfg["quota_warn_pct"] = pct
                    if "default_youtube_account" in body:
                        import publish_youtube
                        da = publish_youtube.normalize_account(body.get("default_youtube_account"))
                        if da and da in resolve_youtube_accounts():
                            cfg["default_youtube_account"] = da
                    if "playlist_rules" in body:
                        cfg["playlist_rules"] = normalize_playlist_rules(body.get("playlist_rules"))
                    if "default_playlist" in body:
                        cfg["default_playlist"] = str(body.get("default_playlist") or "").strip()
                    if "auto_watch_enabled" in body:
                        cfg["auto_watch_enabled"] = bool(body.get("auto_watch_enabled"))
                    if "auto_watch_interval_sec" in body:
                        try:
                            iv = int(round(float(body.get("auto_watch_interval_sec"))))
                        except (TypeError, ValueError) as err:
                            raise JobError("auto_watch_interval_sec must be a number (15..3600)") from err
                        if not (15 <= iv <= 3600):
                            raise JobError("auto_watch_interval_sec must be between 15 and 3600")
                        cfg["auto_watch_interval_sec"] = iv
                    _save_config(cfg)
                    return self._send(200, _public_config())
                if parts == ["webhook", "test"]:
                    wurl = resolve_webhook_url(body.get("webhook_url"))
                    if not wurl:
                        raise JobError("webhook_url is not configured")
                    try:
                        ok = send_webhook(
                            "test",
                            "Kiểm tra Webhook OpenCut IMEJI",
                            "Kết nối cảnh báo QUARANTINE & YouTube Quota hoạt động bình thường.",
                            data={"source": "dashboard_test"},
                            url=wurl,
                            sync=True,
                        )
                    except Exception as err:
                        return self._send(502, {"ok": False, "error": f"webhook failed: {err}"})
                    return self._send(200, {"ok": bool(ok)})
                if parts == ["weekly-plan"]:
                    return self._send(201, runner.submit_weekly_plan(body))
                if parts == ["jobs", "publish-ready"]:
                    return self._send(202, runner.publish_ready(body))
                if parts == ["jobs", "upload-single"]:
                    return self._send(201, runner.submit_single_upload(body))
                if parts == ["jobs", "import-local"]:
                    return self._send(201, runner.import_local_batch(body))
                if parts == ["jobs", "reschedule-batch"]:
                    return self._send(200, runner.reschedule_batch(body))
                if parts == ["auto-watch", "scan"]:
                    return self._send(200, runner.scan_and_import_new_lessons(dry_run=bool(body.get("dry_run"))))
                if parts == ["youtube", "sync-schedule"]:
                    return self._send(200, runner.sync_youtube_schedule(
                        account=body.get("account"),
                        force=bool(body.get("force", True)),
                    ))
                if parts == ["youtube", "accounts"]:
                    return self._send(200, runner.save_youtube_account(dict(body)))
                if len(parts) == 4 and parts[:2] == ["youtube", "accounts"] and parts[3] == "login":
                    return self._send(200, runner.login_youtube_account(parts[2]))
                if parts == ["youtube", "videos", "bulk"]:
                    return self._send(200, runner.bulk_youtube_videos(body))
                if len(parts) == 4 and parts[:2] == ["youtube", "videos"] and parts[3] == "update":
                    return self._send(200, runner.edit_youtube_video(parts[2], dict(body)))
                if len(parts) == 3 and parts[0] == "jobs" and parts[2] == "schedule":
                    return self._send(200, runner.update_schedule(parts[1], dict(body)))
                if len(parts) == 3 and parts[0] == "jobs" and parts[2] == "youtube-update":
                    return self._send(200, runner.update_published_youtube(parts[1], dict(body)))
                if len(parts) == 3 and parts[0] == "jobs" and parts[2] == "start":
                    return self._send(202, runner.start_planned(parts[1], dict(body)))
                if len(parts) == 3 and parts[0] == "jobs" and parts[2] == "cancel":
                    return self._send(200, runner.cancel(parts[1]))
                if len(parts) == 3 and parts[0] == "jobs" and parts[2] == "retry":
                    return self._send(202, runner.retry(parts[1], force=bool(body.get("force"))))
                if len(parts) == 3 and parts[0] == "jobs" and parts[2] == "readings":
                    return self._send(202, runner.teach(parts[1], body))
                if len(parts) == 3 and parts[0] == "jobs" and parts[2] == "accept":
                    return self._send(202, runner.accept(parts[1]))
                if len(parts) == 3 and parts[0] == "jobs" and parts[2] == "publish":
                    return self._send(202, runner.approve_publish(parts[1], dict(body)))
                self._send(404, {"error": "not found"})
            except KeyError:
                self._send(404, {"error": "no such job"})
            except JobError as error:
                self._send(400, {"error": str(error)})

        def do_DELETE(self):
            parts = [p for p in self.path.split("?")[0].split("/") if p]
            if not authorized(self.headers.get("Authorization"), token):
                return self._send(401, {"error": f"missing or wrong Bearer token (set {TOKEN_ENV})"})
            try:
                if len(parts) == 2 and parts[0] == "jobs":
                    runner.delete(parts[1])
                    return self._send(200, {"deleted": parts[1]})
                if len(parts) == 3 and parts[:2] == ["youtube", "videos"]:
                    import urllib.parse
                    qs = urllib.parse.parse_qs(urllib.parse.urlsplit(self.path).query)
                    acct = (qs.get("account") or [None])[0]
                    return self._send(200, runner.delete_youtube_video(parts[2], account=acct))
                if len(parts) == 3 and parts[:2] == ["youtube", "accounts"]:
                    return self._send(200, runner.delete_youtube_account(parts[2], remove_token=True))
                self._send(404, {"error": "not found"})
            except KeyError:
                self._send(404, {"error": "no such job"})
            except JobError as error:
                self._send(400, {"error": str(error)})

    return Handler

