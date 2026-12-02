#!/usr/bin/env python3
"""Job queue for lesson videos (modularized in Phase 2 under `scripts/_lesson_jobs/`)."""
from __future__ import annotations

import argparse
import logging
import os
import queue  # noqa: F401  re-exported for tests
import sys
import threading
from http.server import ThreadingHTTPServer
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import opencut_db  # noqa: E402, F401
import pron_review  # noqa: E402, F401
import youtube_quota  # noqa: E402, F401

_LOG = logging.getLogger("lesson_jobs")

# Paths live in `_lesson_jobs.paths` (set `paths.REPO`, `paths.LESSONS`, ... there to point the server elsewhere).
from _lesson_jobs import paths  # noqa: E402
from _lesson_jobs.errors import JobError  # noqa: E402, F401
from _lesson_jobs.store import (  # noqa: E402, F401
    LITE_DROP,
    NAME_RE,
    NEEDS_HUMAN,
    SCHEMA,
    STAGES,
    Store,
    jobs_query,
    validate,
)
from _lesson_jobs.config import (  # noqa: E402, F401
    DEFAULT_PLAYLIST_RULES,
    DEFAULT_YOUTUBE_ACCOUNTS,
    _hash_files,
    _hash_text,
    _last_json,
    _load_config,
    _load_weekly_plans,
    _public_config,
    _resolve_db_path,
    _save_config,
    _save_weekly_plan_record,
    choose_publish_at,
    has_facebook_auth,
    normalize_playlist_rules,
    resolve_auto_watch_config,
    resolve_default_playlist,
    resolve_default_youtube_account,
    resolve_facebook_credentials,
    resolve_playlist_rules,
    resolve_publish_targets,
    resolve_quota_warn_pct,
    resolve_webhook_url,
    resolve_youtube_accounts,
    resolve_youtube_client,
    resolve_youtube_client_for,
    send_webhook,
    youtube_accounts_status,
)
from _lesson_jobs.publish import (  # noqa: E402, F401
    IMEJI_LICENSE_BLOCK,
    _inject_parent_link_text,
    _match_playlist_rule,
    _rel_repo,
    _strip_ruby,
    _suggest_playlist,
    _suggest_tags,
    _suggest_video_title,
    _sync_asset_docs,
    generate_standard_description,
    list_local_videos,
    scan_assets,
)
from _lesson_jobs.runner import Runner  # noqa: E402, F401
from _lesson_jobs.http_api import (  # noqa: E402, F401
    LOOPBACK_HOSTS,
    TOKEN_ENV,
    authorized,
    bind_problem,
    make_handler,
)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="command", required=True)
    serve = sub.add_parser("serve", help="Run the job server")
    serve.add_argument("--port", type=int, default=int(os.environ.get("LESSON_JOBS_PORT", "8790")))
    serve.add_argument("--host", default="127.0.0.1")
    serve.add_argument("--open", action="store_true", default=paths.FROZEN,
                       help="Open the dashboard in the browser (default for the exe)")
    sub.add_parser("sync-asset-docs",
                   help="Rewrite the ASSET_THEMES block in .claude/skills/soan-bai-video/SKILL.md from the asset folders")
    args = parser.parse_args(argv if argv is not None else (sys.argv[1:] or ["serve"]))
    if sys.stderr is None:
        try:
            paths.JOBS_DIR.mkdir(parents=True, exist_ok=True)
            sys.stderr = (paths.JOBS_DIR / "server.log").open("a", encoding="utf-8", buffering=1)
        except OSError:
            pass
    if sys.stdout is None:
        sys.stdout = sys.stderr
    if args.command == "sync-asset-docs":
        res = scan_assets(sync_md=True)["doc_sync"]
        for warning in res["warnings"]:
            print(f"warning: {warning}", file=sys.stderr)
        print(("đã cập nhật " if res["updated"] else "không đổi: ") + res["path"])
        return 0
    token = os.environ.get(TOKEN_ENV) or None
    problem = bind_problem(args.host, token)
    if problem:
        if sys.stderr is not None:
            print(f"refusing to serve: {problem}", file=sys.stderr)
        return 2
    store = Store(paths.JOBS_DIR)
    runner = Runner(store)
    server = ThreadingHTTPServer((args.host, args.port), make_handler(store, runner, token))
    url = f"http://{args.host}:{args.port}"
    if sys.stderr is not None:
        print(f"lesson jobs on {url} (state in {paths.JOBS_DIR})", file=sys.stderr)
        print(f"dashboard: {url}/dashboard   (Ctrl+C stops the server)", file=sys.stderr)
    if args.open:
        import webbrowser
        threading.Timer(1.0, webbrowser.open, args=[f"{url}/dashboard"]).start()
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        pass
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
