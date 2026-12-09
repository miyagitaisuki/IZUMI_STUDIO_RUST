#!/usr/bin/env python3
"""Upload a rendered lesson to YouTube (unlisted by default).

Standard library only. Needs an OAuth "Desktop app" client JSON from Google Cloud
(YouTube Data API v3 enabled).

  python scripts/publish_youtube.py bai10.youtube.mp4 --client client_secret.json \
      --title "N4 第10課" --markers bai10.markers.json --captions bai10.vtt \
      --playlist "N4 学習" [--thumbnail bai10.thumb.png] [--privacy unlisted|private|public] [--description-file d.txt]

First run opens a browser to authorise; the token is cached in ~/.opencut/youtube_token.json.
Default quota is ~6 uploads/day (1600 units each of 10000).

markers.json: a list (or {"markers": [...]}) of objects with a time in seconds
(`time`, `at`, `start` or `seconds`; `ms` variants also accepted) and a `label`/`title`/`name`.
"""
import argparse, base64, datetime, hashlib, http.server, json, os, secrets, sys, threading
import time, urllib.error, urllib.parse, urllib.request, webbrowser

API = "https://www.googleapis.com"
SCOPES = ["https://www.googleapis.com/auth/youtube.upload",
          "https://www.googleapis.com/auth/youtube.force-ssl"]
TOKEN_PATH = os.path.expanduser("~/.opencut/youtube_token.json")
TOKEN_DIR = os.path.expanduser("~/.opencut/youtube_tokens")


def normalize_account(account: str | None) -> str:
    import re
    raw = str(account or "").strip().lower()
    return re.sub(r"[^a-z0-9._-]+", "-", raw).strip("-._")[:40]


def token_path_for(account: str | None = None) -> str:
    """Returns token JSON path for an account. 'default'/'viet' seamlessly inherits legacy youtube_token.json."""
    acct = normalize_account(account)
    if not acct or acct == "default":
        return TOKEN_PATH
    dedicated = os.path.join(TOKEN_DIR, f"{acct}.json")
    if acct == "viet" and not os.path.exists(dedicated) and os.path.exists(TOKEN_PATH):
        return TOKEN_PATH
    return dedicated


def has_token(account: str | None = None) -> bool:
    p = token_path_for(account)
    if not os.path.isfile(p):
        return False
    try:
        with open(p, encoding="utf-8") as fh:
            return bool(json.load(fh).get("refresh_token"))
    except (OSError, ValueError):
        return False


def delete_token(account: str | None = None) -> None:
    p = token_path_for(account)
    if os.path.isfile(p):
        os.remove(p)


def request(method, url, headers=None, data=None, retries=4):
    for attempt in range(retries):
        req = urllib.request.Request(url, data=data, method=method, headers=headers or {})
        try:
            with urllib.request.urlopen(req, timeout=120) as r:
                return r.status, dict(r.headers), r.read()
        except urllib.error.HTTPError as e:
            if e.code in (500, 502, 503, 504) and attempt < retries - 1:
                time.sleep(2 ** attempt)
                continue
            if e.code == 308:  # resumable upload: incomplete
                return 308, dict(e.headers), b""
            sys.exit(f"HTTP {e.code} {url}\n{e.read().decode(errors='replace')}")
        except urllib.error.URLError:
            if attempt == retries - 1:
                raise
            time.sleep(2 ** attempt)


def post_form(url, form):
    body = urllib.parse.urlencode(form).encode()
    _, _, out = request("POST", url, {"Content-Type": "application/x-www-form-urlencoded"}, body)
    return json.loads(out)


def get_token(client_path, account: str | None = None, force_login: bool = False):
    c = json.load(open(client_path, encoding="utf-8"))
    c = c.get("installed") or c.get("web") or c
    cid, secret = c["client_id"], c["client_secret"]
    tpath = token_path_for(account)
    if not force_login and os.path.exists(tpath):
        t = json.load(open(tpath, encoding="utf-8"))
        if t.get("refresh_token"):
            r = post_form("https://oauth2.googleapis.com/token", {
                "client_id": cid, "client_secret": secret,
                "refresh_token": t["refresh_token"], "grant_type": "refresh_token"})
            return r["access_token"]
    verifier = secrets.token_urlsafe(64)
    challenge = base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).rstrip(b"=").decode()
    box = {}

    class H(http.server.BaseHTTPRequestHandler):
        def do_GET(self):
            box["q"] = urllib.parse.parse_qs(urllib.parse.urlparse(self.path).query)
            self.send_response(200)
            self.send_header("Content-Type", "text/html; charset=utf-8")
            self.end_headers()
            acct_lbl = normalize_account(account) or "default"
            self.wfile.write(f"<h3>OK — Đã kết nối YouTube ({acct_lbl}). Bạn có thể đóng tab này.</h3>".encode("utf-8"))
        def log_message(self, *a): pass

    srv = http.server.HTTPServer(("127.0.0.1", 0), H)
    srv.timeout = 150
    redirect = f"http://127.0.0.1:{srv.server_port}"
    url = "https://accounts.google.com/o/oauth2/v2/auth?" + urllib.parse.urlencode({
        "client_id": cid, "redirect_uri": redirect, "response_type": "code",
        "scope": " ".join(SCOPES), "access_type": "offline", "prompt": "consent select_account",
        "code_challenge": challenge, "code_challenge_method": "S256"})
    print("Open this URL if the browser does not start:\n" + url)
    webbrowser.open(url)
    done_evt = threading.Event()

    def _serve():
        try:
            srv.handle_request()
        finally:
            srv.server_close()
            done_evt.set()

    threading.Thread(target=_serve, daemon=True).start()
    done_evt.wait(timeout=155)
    if "q" not in box:
        sys.exit("OAuth timed out (no response from browser within 150s)")
    if "code" not in box["q"]:
        sys.exit("Authorisation failed: " + str(box["q"]))
    r = post_form("https://oauth2.googleapis.com/token", {
        "client_id": cid, "client_secret": secret, "code": box["q"]["code"][0],
        "code_verifier": verifier, "redirect_uri": redirect, "grant_type": "authorization_code"})
    save_path = os.path.join(TOKEN_DIR, f"{normalize_account(account)}.json") if normalize_account(account) not in ("", "default") else TOKEN_PATH
    os.makedirs(os.path.dirname(save_path), exist_ok=True)
    with open(save_path, "w", encoding="utf-8") as f:
        json.dump({"refresh_token": r["refresh_token"]}, f)
    try: os.chmod(save_path, 0o600)
    except OSError: pass
    return r["access_token"]


def chapters(path):
    with open(path, encoding="utf-8") as f:
        data = json.load(f)
    items = data.get("markers", []) if isinstance(data, dict) else data
    out = []
    for m in items:
        t = next((m[k] for k in ("time", "at", "start", "seconds") if k in m), None)
        if t is None:
            ms = next((m[k] for k in ("ms", "time_ms", "start_ms") if k in m), None)
            t = None if ms is None else ms / 1000
        label = next((m[k] for k in ("label", "title", "name") if m.get(k)), None)
        if t is not None and label:
            out.append((float(t), str(label)))
    # If multiple markers share t == 0, prefer a non-"intro" label (e.g. "Mở bài").
    zero_non_intro = [l for t, l in out if t == 0.0 and l.lower() != "intro"]
    if zero_non_intro:
        out = [(t, l) for t, l in out if not (t == 0.0 and l.lower() == "intro")]
    out.sort()
    # YouTube needs: first at 0:00, at least 3, each >= 10 s
    if out and out[0][0] > 0:
        out.insert(0, (0.0, "イントロ"))
    else:
        out = [(0.0, out[0][1])] + out[1:] if out else out
    keep = []
    for t, l in out:
        if not keep or t - keep[-1][0] >= 10:
            keep.append((t, l))
    return keep if len(keep) >= 3 else []


def validate_description(desc: str, is_short: bool = False) -> list[str]:
    """Checks that a YouTube description follows the OpenCut IMEJI standard."""
    text = (desc or "").strip()
    if not text:
        return ["description is empty"]
    errors = []
    if "Giấy phép và ghi công" not in text:
        errors.append("missing section '――― Giấy phép và ghi công ―――'")
    if not is_short:
        if "Những việc không nên làm" not in text:
            errors.append("missing section '――― Những việc không nên làm ―――'")
        if "Cách học hiệu quả:" not in text:
            errors.append("missing section 'Cách học hiệu quả:'")
    return errors


def stamp(t):
    t = int(t)
    h, m, s = t // 3600, t % 3600 // 60, t % 60
    return f"{h}:{m:02d}:{s:02d}" if h else f"{m}:{s:02d}"


def upload(token, video, meta):
    auth = {"Authorization": f"Bearer {token}"}
    size = os.path.getsize(video)
    _, h, _ = request("POST", f"{API}/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status",
                   {**auth, "Content-Type": "application/json; charset=UTF-8",
                    "X-Upload-Content-Length": str(size), "X-Upload-Content-Type": "video/*"},
                   json.dumps(meta).encode())
    loc = {k.lower(): v for k, v in h.items()}["location"]
    chunk, pos = 8 * 1024 * 1024, 0
    with open(video, "rb") as f:
        while True:
            f.seek(pos)
            data = f.read(chunk)
            end = pos + len(data) - 1
            st, h, out = request("PUT", loc, {"Content-Length": str(len(data)),
                              "Content-Range": f"bytes {pos}-{end}/{size}"}, data)
            if st in (200, 201):
                return json.loads(out)
            rng = {k.lower(): v for k, v in h.items()}.get("range")
            pos = int(rng.split("-")[1]) + 1 if rng else end + 1
            print(f"\r{pos * 100 // size}%", end="", flush=True)


def api(token, method, path, params, body=None, raw=None, ctype=None):
    url = f"{API}{path}?" + urllib.parse.urlencode(params)
    h = {"Authorization": f"Bearer {token}"}
    data = raw
    if body is not None:
        data, h["Content-Type"] = json.dumps(body).encode(), "application/json"
    if ctype:
        h["Content-Type"] = ctype
    _, _, out = request(method, url, h, data)
    return json.loads(out) if out else {}


def find_or_create_playlist(token, title, privacy):
    page = None
    while True:
        r = api(token, "GET", "/youtube/v3/playlists",
                {"part": "snippet", "mine": "true", "maxResults": 50, **({"pageToken": page} if page else {})})
        for p in r.get("items", []):
            if p["snippet"]["title"] == title:
                return p["id"]
        page = r.get("nextPageToken")
        if not page:
            break
    r = api(token, "POST", "/youtube/v3/playlists", {"part": "snippet,status"},
            {"snippet": {"title": title}, "status": {"privacyStatus": privacy}})
    return r["id"]


def log_override(video, reason, report):
    """Records a QC override (who said it, why, which report was overruled) in ~/.opencut/qc_overrides.jsonl."""
    if not reason.strip():
        sys.exit("--qc-override needs a reason")
    record = {"time": datetime.datetime.now(datetime.timezone.utc).isoformat(), "video": str(video),
              "report": report, "reason": reason}
    path = os.path.join(os.path.expanduser("~"), ".opencut", "qc_overrides.jsonl")
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "a", encoding="utf-8") as f:
        f.write(json.dumps(record, ensure_ascii=False) + "\n")
    print(f"QC override logged ({path}): {reason}")


def gate_qc(path):
    """Refuses a real upload unless the lesson's QC report (`izumi media qc-report --out`) says PASSED.
    A dry run needs no report: it uploads nothing."""
    if not path:
        sys.exit("refusing to upload: no --qc-report. Make one: izumi media qc-report <project.json> --out <file>")
    try:
        report = json.load(open(path, encoding="utf-8"))
    except (OSError, ValueError) as error:
        sys.exit(f"refusing to upload: cannot read the QC report {path}: {error}")
    status = report.get("status")
    if status != "PASSED":
        issues = report.get("issues", [])
        lines = [f"  {i.get('issue_id')} {i.get('type')} {i.get('scene_id', '')}" for i in issues[:10]]
        note = f" (circuit breaker: {report['circuit_reason']})" if report.get("circuit_reason") else ""
        unchecked = f"; not checked: {', '.join(report.get('unchecked', []))}" if report.get("unchecked") else ""
        sys.exit(f"refusing to upload: QC status is {status}{note}{unchecked}\n" + "\n".join(lines))
    print(f"QC passed ({path}); uploading")


def update_video_description(token, video_id, desc, title=None):
    """Updates an existing video's description (and optionally title) while preserving existing snippet fields."""
    res = api(token, "GET", "/youtube/v3/videos", {"part": "snippet", "id": video_id})
    items = res.get("items", [])
    if not items:
        sys.exit(f"Video not found on YouTube: {video_id}")
    sn = items[0]["snippet"]
    payload_snippet = {
        "title": (title if title else sn["title"])[:100],
        "description": desc,
        "categoryId": sn.get("categoryId", "27"),
    }
    for opt in ("tags", "defaultLanguage", "defaultAudioLanguage"):
        if sn.get(opt):
            payload_snippet[opt] = sn[opt]
    return api(token, "PUT", "/youtube/v3/videos", {"part": "snippet"},
               {"id": video_id, "snippet": payload_snippet})


def upload_captions(token, video_id, caption_paths, caption_lang="ja"):
    """Uploads one or more .srt/.vtt caption tracks to an existing YouTube video."""
    for c in caption_paths:
        mime = "text/vtt" if c.lower().endswith(".vtt") else "application/x-subrip"
        boundary = secrets.token_hex(8)
        part = json.dumps({"snippet": {"videoId": video_id, "language": caption_lang, "name": caption_lang}})
        body = (f"--{boundary}\r\nContent-Type: application/json\r\n\r\n{part}\r\n"
                f"--{boundary}\r\nContent-Type: {mime}\r\n\r\n").encode() + open(c, "rb").read() \
               + f"\r\n--{boundary}--".encode()
        url = f"{API}/upload/youtube/v3/captions?uploadType=multipart&part=snippet"
        request("POST", url, {"Authorization": f"Bearer {token}",
                           "Content-Type": f"multipart/related; boundary={boundary}"}, body)
        print("Caption uploaded:", c)


def parse_iso_duration(iso_dur: str) -> tuple[int, str]:
    """Parses ISO 8601 duration (e.g. PT1M15S) into (total_seconds, 'm:ss' or 'h:mm:ss')."""
    import re
    m = re.fullmatch(r"PT(?:(\d+)H)?(?:(\d+)M)?(?:(\d+)S)?", iso_dur or "")
    if not m:
        return 0, ""
    h, mn, s = (int(x or 0) for x in m.groups())
    total = h * 3600 + mn * 60 + s
    return total, stamp(total)


def list_playlists(token) -> list[dict]:
    """Lists the authenticated channel's playlists (1 quota unit per 50)."""
    r = api(token, "GET", "/youtube/v3/playlists", {"part": "snippet,contentDetails", "mine": "true", "maxResults": 50})
    return [
        {"id": p["id"], "title": p["snippet"].get("title", ""), "count": (p.get("contentDetails") or {}).get("itemCount", 0)}
        for p in r.get("items", [])
    ]


def list_channel_videos(token, max_results: int = 50, page_token: str | None = None) -> dict:
    """Lists videos uploaded on the authenticated channel (~3 quota units for up to 50 videos)."""
    ch_res = api(token, "GET", "/youtube/v3/channels", {"part": "contentDetails,snippet,statistics", "mine": "true"})
    items = ch_res.get("items", [])
    if not items:
        return {"channel": None, "videos": [], "next_page_token": None}
    ch = items[0]
    uploads_pid = ch["contentDetails"]["relatedPlaylists"]["uploads"]
    stats = ch.get("statistics") or {}
    channel_info = {
        "id": ch["id"],
        "title": ch["snippet"].get("title", ""),
        "subs": int(stats.get("subscriberCount") or 0),
        "total_videos": int(stats.get("videoCount") or 0),
        "total_views": int(stats.get("viewCount") or 0),
    }

    params = {"part": "contentDetails", "playlistId": uploads_pid, "maxResults": min(50, max(1, int(max_results)))}
    if page_token:
        params["pageToken"] = page_token
    pl_res = api(token, "GET", "/youtube/v3/playlistItems", params)
    video_ids = [it["contentDetails"]["videoId"] for it in pl_res.get("items", []) if it.get("contentDetails", {}).get("videoId")]
    if not video_ids:
        return {"channel": channel_info, "videos": [], "next_page_token": pl_res.get("nextPageToken")}

    v_res = api(token, "GET", "/youtube/v3/videos", {
        "part": "snippet,status,statistics,contentDetails",
        "id": ",".join(video_ids),
    })
    videos = []
    for v in v_res.get("items", []):
        sn = v.get("snippet") or {}
        st = v.get("status") or {}
        vs = v.get("statistics") or {}
        cd = v.get("contentDetails") or {}
        dur_sec, dur_fmt = parse_iso_duration(cd.get("duration", ""))
        title = sn.get("title", "")
        desc = sn.get("description", "")
        is_short = (0 < dur_sec <= 62) or ("#shorts" in title.lower())
        thumbs = sn.get("thumbnails") or {}
        thumb_url = (thumbs.get("medium") or thumbs.get("default") or thumbs.get("high") or {}).get("url", "")
        videos.append({
            "id": v["id"],
            "title": title,
            "description": desc,
            "tags": sn.get("tags") or [],
            "thumbnail": thumb_url,
            "published_at": sn.get("publishedAt") or "",
            "privacy": st.get("privacyStatus") or "private",
            "publish_at": st.get("publishAt") or "",
            "duration_sec": dur_sec,
            "duration": dur_fmt,
            "is_short": is_short,
            "views": int(vs.get("viewCount") or 0),
            "likes": int(vs.get("likeCount") or 0),
            "comments": int(vs.get("commentCount") or 0),
            "url": f"https://youtu.be/{v['id']}",
            "studio_url": f"https://studio.youtube.com/video/{v['id']}/edit",
            "desc_issues": validate_description(desc, is_short=is_short),
        })
    return {"channel": channel_info, "videos": videos, "next_page_token": pl_res.get("nextPageToken")}


def list_video_captions(token, video_id: str) -> list[dict]:
    """Lists caption tracks on a YouTube video (50 quota units)."""
    r = api(token, "GET", "/youtube/v3/captions", {"part": "snippet", "videoId": video_id})
    return [
        {
            "id": c["id"],
            "language": c["snippet"].get("language", ""),
            "name": c["snippet"].get("name", ""),
            "track_kind": c["snippet"].get("trackKind", ""),
            "status": c["snippet"].get("status", ""),
        }
        for c in r.get("items", [])
    ]


def update_video_full(
    token,
    video_id: str,
    title: str | None = None,
    description: str | None = None,
    tags: list[str] | None = None,
    privacy: str | None = None,
    publish_at: str | None = None,
    clear_schedule: bool = False,
) -> dict:
    """Updates snippet (title/description/tags) and/or status (privacy/publishAt) on a YouTube video (50 quota units)."""
    res = api(token, "GET", "/youtube/v3/videos", {"part": "snippet,status", "id": video_id})
    items = res.get("items", [])
    if not items:
        sys.exit(f"Video not found on YouTube: {video_id}")
    sn = items[0]["snippet"]
    st = items[0]["status"]

    payload_snippet = {
        "title": (title.strip() if title is not None and title.strip() else sn["title"])[:100],
        "description": description if description is not None else sn.get("description", ""),
        "categoryId": sn.get("categoryId", "27"),
    }
    if tags is not None:
        clean_tags = [t.strip() for t in tags if t and t.strip()]
        if clean_tags:
            payload_snippet["tags"] = clean_tags
    elif sn.get("tags"):
        payload_snippet["tags"] = sn["tags"]
    for opt in ("defaultLanguage", "defaultAudioLanguage"):
        if sn.get(opt):
            payload_snippet[opt] = sn[opt]

    payload_status = {
        "privacyStatus": st.get("privacyStatus", "private"),
        "selfDeclaredMadeForKids": bool(st.get("selfDeclaredMadeForKids", False)),
    }
    if publish_at:
        when = datetime.datetime.fromisoformat(publish_at)
        if when.tzinfo is None or when <= datetime.datetime.now(datetime.timezone.utc):
            sys.exit("--publish-at must be a future time with a UTC offset")
        payload_status["privacyStatus"] = "private"
        payload_status["publishAt"] = when.astimezone(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z")
    elif clear_schedule:
        payload_status["privacyStatus"] = privacy or ("public" if st.get("publishAt") else st.get("privacyStatus", "unlisted"))
    elif privacy:
        payload_status["privacyStatus"] = privacy
        if privacy == "private" and st.get("publishAt"):
            payload_status["publishAt"] = st["publishAt"]
    elif st.get("publishAt"):
        payload_status["publishAt"] = st["publishAt"]

    return api(token, "PUT", "/youtube/v3/videos", {"part": "snippet,status"},
               {"id": video_id, "snippet": payload_snippet, "status": payload_status})


def set_video_thumbnail(token, video_id: str, thumb_path: str) -> None:
    mime = "image/png" if thumb_path.lower().endswith(".png") else "image/jpeg"
    request("POST", f"{API}/upload/youtube/v3/thumbnails/set?videoId={video_id}&uploadType=media",
            {"Authorization": f"Bearer {token}", "Content-Type": mime}, open(thumb_path, "rb").read())


def add_video_to_playlist(token, video_id: str, playlist_title: str, privacy: str = "unlisted") -> str:
    pid = find_or_create_playlist(token, playlist_title, privacy if privacy != "public" else "unlisted")
    api(token, "POST", "/youtube/v3/playlistItems", {"part": "snippet"},
        {"snippet": {"playlistId": pid, "resourceId": {"kind": "youtube#video", "videoId": video_id}}})
    return pid


def delete_video(token, video_id: str) -> None:
    """Deletes a YouTube video permanently (50 quota units)."""
    api(token, "DELETE", "/youtube/v3/videos", {"id": video_id})


def _record_upload_telemetry(video_path: str, status: str, start_ms: int, finish_ms: int) -> None:
    """Nối mỏng sự kiện Upload vào events.jsonl của job mới nhất (thuần stdlib, fail-soft)."""
    try:
        lesson_dir = os.path.dirname(os.path.abspath(video_path))
        ptr = os.path.join(lesson_dir, "_logs", "latest_job.json")
        if not os.path.isfile(ptr):
            return
        with open(ptr, encoding="utf-8") as fh:
            info = json.load(fh)
        job_id = info.get("job_id")
        job_dir = info.get("job_dir")
        if not job_id:
            return
        if not job_dir or not os.path.isdir(job_dir):
            job_dir = os.path.join(lesson_dir, "_logs", "jobs", str(job_id))
        if not os.path.isdir(job_dir):
            return
        ev = {
            "kind": "stage_perf",
            "ts_ms": finish_ms,
            "job_id": str(job_id),
            "stage": "youtube_upload",
            "phase": "upload",
            "start_ts_ms": start_ms,
            "finish_ts_ms": finish_ms,
            "duration_ms": max(0, finish_ms - start_ms),
            "status": status,
            "exit_code": 0 if status == "success" else 1,
        }
        with open(os.path.join(job_dir, "events.jsonl"), "a", encoding="utf-8") as fh:
            fh.write(json.dumps(ev, ensure_ascii=False) + "\n")
    except Exception:
        pass


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("video", nargs="?")
    a.add_argument("--client", required=True, help="OAuth client JSON")
    a.add_argument("--account", default="", help="YouTube account profile name (e.g. viet, eng)")
    a.add_argument("--title")
    a.add_argument("--description", default="")
    a.add_argument("--description-file")
    a.add_argument("--markers", help="<name>.markers.json -> chapters")
    a.add_argument("--captions", action="append", default=[], help=".vtt/.srt (repeatable)")
    a.add_argument("--caption-lang", default="ja")
    a.add_argument("--thumbnail", help="PNG/JPG (1280x720, < 2 MB); needs a verified channel, a refusal is only a warning")
    a.add_argument("--playlist")
    a.add_argument("--privacy", default="unlisted", choices=["unlisted", "private", "public"])
    a.add_argument("--tags", default="日本語,JLPT")
    a.add_argument("--short", action="store_true", help="Short video format (skips long-video-only description sections)")
    a.add_argument("--allow-nonstandard-description", action="store_true",
                   help="Allow uploading/updating even if description fails standard section checks")
    a.add_argument("--update-video", metavar="VIDEO_ID",
                   help="Update description (and optional --title) of an existing YouTube video instead of uploading")
    a.add_argument("--dry-run", action="store_true")
    a.add_argument("--qc-report", help="izumi media qc-report JSON; a real upload needs status PASSED")
    a.add_argument("--qc-override", metavar="REASON",
                   help="upload without a PASSED QC report, for a reviewed false alarm: REASON is written to the override log")
    a.add_argument("--publish-at", help="ISO 8601 time (with offset) to publish at; YouTube keeps the video private until then")
    o = a.parse_args()

    if not o.update_video and (not o.video or not o.title):
        sys.exit("video and --title are required unless --update-video is used")

    desc = open(o.description_file, encoding="utf-8").read().strip() if o.description_file else o.description.strip()
    skip_desc_update = bool(o.update_video and (o.thumbnail or o.captions) and not desc and not o.markers and not o.title)
    if not skip_desc_update:
        desc_errors = validate_description(desc, is_short=o.short)
        if desc_errors and not o.allow_nonstandard_description:
            msg = "Non-standard description: " + "; ".join(desc_errors)
            if o.dry_run:
                print(f"WARNING: {msg}", file=sys.stderr)
            else:
                sys.exit(f"refusing to publish: {msg} (pass --allow-nonstandard-description to override)")

    if o.markers:
        ch = chapters(o.markers)
        if ch:
            desc = (desc + "\n\n" if desc else "") + "\n".join(f"{stamp(t)} {l}" for t, l in ch)
        else:
            print("Markers give fewer than 3 usable chapters; skipping chapter list.")

    if o.update_video:
        if o.dry_run:
            print(json.dumps({"id": o.update_video, "title": o.title,
                              "description": None if skip_desc_update else desc,
                              "thumbnail": o.thumbnail, "captions": o.captions,
                              "caption_lang": o.caption_lang if o.captions else None}, ensure_ascii=False, indent=2))
            return
        token = get_token(o.client, account=o.account or None)
        if not skip_desc_update:
            updated = update_video_description(token, o.update_video, desc, title=o.title)
            print(f"Updated description: https://youtu.be/{updated['id']}")
        if o.captions:
            upload_captions(token, o.update_video, o.captions, o.caption_lang)
        if o.thumbnail:
            mime = "image/png" if o.thumbnail.lower().endswith(".png") else "image/jpeg"
            request("POST", f"{API}/upload/youtube/v3/thumbnails/set?videoId={o.update_video}&uploadType=media",
                    {"Authorization": f"Bearer {token}", "Content-Type": mime}, open(o.thumbnail, "rb").read())
            print(f"Thumbnail set: https://youtu.be/{o.update_video} <- {o.thumbnail}")
        return

    status = {"privacyStatus": o.privacy, "selfDeclaredMadeForKids": False}
    if o.publish_at:
        # YouTube publishes a scheduled video itself at publishAt; it must be private until then.
        when = datetime.datetime.fromisoformat(o.publish_at)
        if when.tzinfo is None or when <= datetime.datetime.now(datetime.timezone.utc):
            sys.exit("--publish-at must be a future time with a UTC offset, e.g. 2026-11-25T09:00:00+09:00")
        status = {"privacyStatus": "private", "publishAt": when.astimezone(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%S.000Z"),
                  "selfDeclaredMadeForKids": False}
    meta = {"snippet": {"title": o.title[:100], "description": desc, "categoryId": "27",
                        "defaultLanguage": "ja", "tags": [t for t in o.tags.split(",") if t]},
            "status": status}
    if o.dry_run:
        print(json.dumps(meta, ensure_ascii=False, indent=2))
        return
    if o.qc_override:
        log_override(o.video, o.qc_override, o.qc_report)
    else:
        gate_qc(o.qc_report)
    token = get_token(o.client, account=o.account or None)
    up_start_ms = int(time.time() * 1000)
    try:
        vid = upload(token, o.video, meta)["id"]
    except BaseException:
        _record_upload_telemetry(o.video, "failed", up_start_ms, int(time.time() * 1000))
        raise
    _record_upload_telemetry(o.video, "success", up_start_ms, int(time.time() * 1000))
    print(f"\nUploaded: https://youtu.be/{vid} ({o.privacy})")
    if o.captions:
        upload_captions(token, vid, o.captions, o.caption_lang)
    if o.thumbnail:
        mime = "image/png" if o.thumbnail.lower().endswith(".png") else "image/jpeg"
        try:
            request("POST", f"{API}/upload/youtube/v3/thumbnails/set?videoId={vid}&uploadType=media",
                    {"Authorization": f"Bearer {token}", "Content-Type": mime}, open(o.thumbnail, "rb").read())
            print("Thumbnail set:", o.thumbnail)
        except SystemExit as error:  # `request` exits on an HTTP error; the upload itself already worked
            print("Thumbnail not set (the channel may need phone verification):", error)
    if o.playlist:
        pid = find_or_create_playlist(token, o.playlist, o.privacy if o.privacy != "public" else "unlisted")
        api(token, "POST", "/youtube/v3/playlistItems", {"part": "snippet"},
            {"snippet": {"playlistId": pid, "resourceId": {"kind": "youtube#video", "videoId": vid}}})
        print("Added to playlist:", o.playlist)


if __name__ == "__main__":
    main()
