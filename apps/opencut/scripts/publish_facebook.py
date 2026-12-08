#!/usr/bin/env python3
"""Upload a rendered lesson to a Facebook Page (Video or Reels).

Standard library only. Requires a Facebook Page ID and a Page Access Token
(e.g. from Meta Business Suite System User or Meta Developer App with
`pages_manage_posts` and `pages_read_engagement`).

  python scripts/publish_facebook.py bai10.final.mp4 --title "N4 第10課" \
      --description-file bai10.description.txt --thumbnail bai10.thumb.png \
      [--markers bai10.markers.json] [--short] [--privacy public|private|unlisted] \
      [--publish-at 2026-11-25T09:00:00+07:00] [--credentials fb_page.json] [--dry-run]

Credentials resolution order:
  1. --credentials path (JSON with {"page_id": "...", "access_token": "..."})
  2. Environment variables: FACEBOOK_PAGE_ID and FACEBOOK_PAGE_TOKEN
  3. Default config file: ~/.opencut/facebook_page.json
"""
from __future__ import annotations

import argparse
import datetime
import json
import os
import secrets
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import publish_youtube  # noqa: E402

GRAPH_VERSION = "v21.0"
GRAPH_API = f"https://graph.facebook.com/{GRAPH_VERSION}"
GRAPH_VIDEO_API = f"https://graph-video.facebook.com/{GRAPH_VERSION}"
RUPLOAD_API = f"https://rupload.facebook.com/video-upload/{GRAPH_VERSION}"
DEFAULT_CREDENTIALS_PATH = os.path.expanduser("~/.opencut/facebook_page.json")
CHUNK_SIZE = 8 * 1024 * 1024  # 8 MB


def request(method: str, url: str, headers: dict | None = None, data: bytes | None = None, retries: int = 4):
    """Performs an HTTP request with exponential backoff on 5xx/network errors."""
    for attempt in range(retries):
        req = urllib.request.Request(url, data=data, method=method, headers=headers or {})
        try:
            with urllib.request.urlopen(req, timeout=180) as r:
                return r.status, dict(r.headers), r.read()
        except urllib.error.HTTPError as e:
            if e.code in (500, 502, 503, 504) and attempt < retries - 1:
                time.sleep(2 ** attempt)
                continue
            body = e.read().decode(errors="replace")
            sys.exit(f"HTTP {e.code} {url}\n{body}")
        except (urllib.error.URLError, TimeoutError, OSError):
            if attempt == retries - 1:
                raise
            time.sleep(2 ** attempt)


def _post_form(url: str, fields: dict, headers: dict | None = None) -> dict:
    body = urllib.parse.urlencode(fields).encode("utf-8")
    hdrs = {"Content-Type": "application/x-www-form-urlencoded", **(headers or {})}
    _, _, out = request("POST", url, hdrs, body)
    return json.loads(out) if out else {}


def _build_multipart(fields: dict, files: dict[str, tuple[str, bytes, str]]) -> tuple[bytes, str]:
    """Builds a multipart/form-data payload from text fields and binary files."""
    boundary = "----OpenCutFB" + secrets.token_hex(12)
    parts: list[bytes] = []
    for k, v in fields.items():
        parts.append(
            f"--{boundary}\r\n"
            f'Content-Disposition: form-data; name="{k}"\r\n\r\n'
            f"{v}\r\n".encode("utf-8")
        )
    for field_name, (filename, content, mime) in files.items():
        parts.append(
            f"--{boundary}\r\n"
            f'Content-Disposition: form-data; name="{field_name}"; filename="{filename}"\r\n'
            f"Content-Type: {mime}\r\n\r\n".encode("utf-8")
            + content
            + b"\r\n"
        )
    parts.append(f"--{boundary}--\r\n".encode("utf-8"))
    return b"".join(parts), f"multipart/form-data; boundary={boundary}"


def load_credentials(credentials_path: str | None = None) -> tuple[str, str]:
    """Loads (page_id, access_token) from file, env, or default config."""
    candidates = [credentials_path, DEFAULT_CREDENTIALS_PATH]
    for path in candidates:
        if path and path != "-" and os.path.isfile(path):
            data = json.load(open(path, encoding="utf-8"))
            page_id = str(data.get("page_id") or "").strip()
            token = str(data.get("access_token") or "").strip()
            if page_id and token:
                return page_id, token

    page_id = os.environ.get("FACEBOOK_PAGE_ID", "").strip()
    token = os.environ.get("FACEBOOK_PAGE_TOKEN", "").strip()
    if page_id and token:
        return page_id, token

    sys.exit(
        "Missing Facebook Page credentials. Provide --credentials <json>, set "
        "FACEBOOK_PAGE_ID & FACEBOOK_PAGE_TOKEN, or create ~/.opencut/facebook_page.json "
        'with {"page_id": "...", "access_token": "..."}.'
    )


def verify_page_token(page_id: str, token: str, timeout: int = 10) -> dict:
    """Checks that the Page Access Token is valid and returns {"ok": True, "id", "name"} or {"ok": False, "error"}."""
    url = f"{GRAPH_API}/{urllib.parse.quote(page_id)}?" + urllib.parse.urlencode({
        "fields": "id,name",
        "access_token": token,
    })
    req = urllib.request.Request(url, method="GET")
    try:
        with urllib.request.urlopen(req, timeout=timeout) as r:
            data = json.loads(r.read().decode("utf-8"))
            return {"ok": True, "id": str(data.get("id") or page_id), "name": str(data.get("name") or "")}
    except urllib.error.HTTPError as e:
        raw = e.read().decode("utf-8", errors="replace")
        try:
            msg = json.loads(raw).get("error", {}).get("message") or raw
        except ValueError:
            msg = raw
        return {"ok": False, "error": f"HTTP {e.code}: {msg}"}
    except Exception as e:
        return {"ok": False, "error": str(e)}


def parse_publish_at(publish_at: str) -> int:
    """Validates an ISO 8601 timestamp and converts it to a Facebook Unix timestamp.

    Facebook requires scheduled_publish_time to be between 10 minutes and 6 months in the future.
    """
    when = datetime.datetime.fromisoformat(publish_at)
    if when.tzinfo is None:
        sys.exit("--publish-at must include a UTC offset, e.g. 2026-11-25T09:00:00+07:00")
    now = datetime.datetime.now(datetime.timezone.utc)
    delta = (when.astimezone(datetime.timezone.utc) - now).total_seconds()
    if delta < 600:
        sys.exit("--publish-at must be at least 10 minutes in the future for Facebook scheduling")
    if delta > 180 * 86400:
        sys.exit("--publish-at cannot be more than 6 months in the future for Facebook scheduling")
    return int(when.timestamp())


def upload_video_resumable(
    page_id: str,
    token: str,
    video_path: str,
    title: str,
    description: str,
    published: bool = True,
    scheduled_publish_time: int | None = None,
) -> str:
    """Uploads a standard landscape/feed video to a Facebook Page via Graph Video API."""
    size = os.path.getsize(video_path)
    endpoint = f"{GRAPH_VIDEO_API}/{page_id}/videos"

    start_res = _post_form(endpoint, {
        "access_token": token,
        "upload_phase": "start",
        "file_size": str(size),
    })
    session_id = start_res["upload_session_id"]
    video_id = str(start_res["video_id"])
    start_offset = int(start_res["start_offset"])
    end_offset = int(start_res["end_offset"])

    with open(video_path, "rb") as f:
        while start_offset < size:
            f.seek(start_offset)
            chunk = f.read(min(CHUNK_SIZE, end_offset - start_offset) if end_offset > start_offset else CHUNK_SIZE)
            if not chunk:
                break
            body, ctype = _build_multipart(
                {
                    "access_token": token,
                    "upload_phase": "transfer",
                    "upload_session_id": session_id,
                    "start_offset": str(start_offset),
                },
                {"video_file_chunk": ("chunk.mp4", chunk, "application/octet-stream")},
            )
            _, _, out = request("POST", endpoint, {"Content-Type": ctype}, body)
            tr = json.loads(out)
            start_offset = int(tr["start_offset"])
            end_offset = int(tr["end_offset"])
            print(f"\rFacebook upload: {min(100, start_offset * 100 // size)}%", end="", flush=True)
    print()

    finish_fields = {
        "access_token": token,
        "upload_phase": "finish",
        "upload_session_id": session_id,
        "title": title[:255],
        "description": description,
        "published": "true" if (published and scheduled_publish_time is None) else "false",
    }
    if scheduled_publish_time is not None:
        finish_fields["scheduled_publish_time"] = str(scheduled_publish_time)

    finish_res = _post_form(endpoint, finish_fields)
    if not finish_res.get("success", True):
        sys.exit(f"Facebook video finish failed: {finish_res}")
    return video_id


def upload_reel(
    page_id: str,
    token: str,
    video_path: str,
    description: str,
    published: bool = True,
    scheduled_publish_time: int | None = None,
) -> str:
    """Uploads a vertical short video as a Facebook Reel via the 3-step Reels API."""
    size = os.path.getsize(video_path)
    reels_endpoint = f"{GRAPH_API}/{page_id}/video_reels"

    start_res = _post_form(reels_endpoint, {
        "access_token": token,
        "upload_phase": "start",
    })
    video_id = str(start_res["video_id"])
    upload_url = start_res.get("upload_url") or f"{RUPLOAD_API}/{video_id}"

    with open(video_path, "rb") as f:
        video_bytes = f.read()
    request(
        "POST",
        upload_url,
        {
            "Authorization": f"OAuth {token}",
            "offset": "0",
            "file_size": str(size),
            "Content-Type": "application/octet-stream",
        },
        video_bytes,
    )

    if scheduled_publish_time is not None:
        video_state = "SCHEDULED"
    elif published:
        video_state = "PUBLISHED"
    else:
        video_state = "DRAFT"

    finish_fields = {
        "access_token": token,
        "upload_phase": "finish",
        "video_id": video_id,
        "video_state": video_state,
        "description": description,
    }
    if scheduled_publish_time is not None:
        finish_fields["scheduled_publish_time"] = str(scheduled_publish_time)

    finish_res = _post_form(reels_endpoint, finish_fields)
    if not finish_res.get("success", True):
        sys.exit(f"Facebook Reel finish failed: {finish_res}")
    return video_id


def set_thumbnail(video_id: str, token: str, thumb_path: str) -> None:
    """Uploads a custom thumbnail image to an uploaded Facebook video."""
    mime = "image/png" if thumb_path.lower().endswith(".png") else "image/jpeg"
    with open(thumb_path, "rb") as f:
        img_bytes = f.read()
    body, ctype = _build_multipart(
        {"access_token": token, "is_preferred": "true"},
        {"source": (os.path.basename(thumb_path), img_bytes, mime)},
    )
    request("POST", f"{GRAPH_API}/{video_id}/thumbnails", {"Content-Type": ctype}, body)


def comment_youtube_link(video_id: str, token: str, youtube_url: str) -> None:
    """Posts the YouTube Playlist/HD link as the first comment to avoid Facebook reach penalties."""
    msg = f"📺 Xem bản đầy đủ theo Playlist & ôn tập trên YouTube tại đây nhé:\n{youtube_url}"
    _post_form(f"{GRAPH_API}/{video_id}/comments", {"access_token": token, "message": msg})


def format_facebook_caption(
    title: str,
    raw_desc: str,
    is_short: bool = False,
    chapter_list: list[tuple[float, str]] | None = None,
) -> str:
    """Transforms a YouTube-style description into an engaging, Facebook-friendly caption."""
    clean_title = (title or "").strip()
    lines = [ln.rstrip() for ln in (raw_desc or "").splitlines()]

    # Strip YouTube-only footer sections and channel-subscribe boilerplate
    kept: list[str] = []
    for ln in lines:
        s = ln.strip()
        if s.startswith("――― Những việc không nên làm") or s.startswith("――― Giấy phép và ghi công"):
            break
        if s.startswith(("【Minna no Nihongo】", "【TRY! N2】", "【Tiếng Nhật thương mại】", "【ビジネス日本語】")) or "đăng ký kênh" in s.lower() or s.startswith("Dự án:"):
            continue
        if s == "Cách học hiệu quả:":
            kept.append("💡 Mẹo học nhanh:")
            continue
        kept.append(ln)

    body = "\n".join(kept).strip()
    # Collapse 3+ consecutive newlines into 2
    while "\n\n\n" in body:
        body = body.replace("\n\n\n", "\n\n")

    if is_short:
        hook = f"⚡ {clean_title} | Tiếng Nhật nhanh cùng Cô Izumi 🇯🇵" if clean_title else "⚡ Tiếng Nhật nhanh cùng Cô Izumi 🇯🇵"
        if not body:
            body = "Mẫu câu ngắn gọn, dễ nhớ — nghe và lặp lại theo cô Izumi nhé! 🗣️"
        cta = "📌 Lưu video về ôn tập và thả ❤️ nếu thấy hữu ích nha!"
    else:
        hook = f"🇯🇵 {clean_title} | Học tiếng Nhật cùng Cô Izumi ✨" if clean_title else "🇯🇵 Học tiếng Nhật cùng Cô Izumi ✨"
        if not body:
            body = "Bài giảng hoàn toàn bằng tiếng Nhật có phụ đề & giải thích tiếng Việt giúp bạn phản xạ tự nhiên hơn mỗi ngày."
        cta = "📌 Lưu bài viết về ôn tập mỗi ngày và bình luận câu ví dụ của bạn bên dưới nhé! 💬"

    parts = [hook, body]
    if chapter_list and not is_short:
        usable = [(t, l) for t, l in chapter_list if l.lower() != "outro"]
        if usable:
            parts.append("⏱ Nội dung bài học:\n" + "\n".join(f"• {publish_youtube.stamp(t)} {l}" for t, l in usable))

    tags = ["#HocTiengNhat", "#TiengNhatChoNguoiViet", "#JLPT", "#IzumiSensei"]
    combined_lower = f"{clean_title} {raw_desc}".lower()
    if "minna" in combined_lower or "第" in clean_title:
        tags.insert(0, "#MinnaNoNihongo")
    for lvl in ("N5", "N4", "N3"):
        if lvl.lower() in combined_lower:
            tags.append(f"#{lvl}")
    if is_short:
        tags.append("#ReelsTiengNhat")

    parts.append(f"{cta}\n\n{' '.join(tags)}")
    return "\n\n".join(p for p in parts if p)


# Graph API /captions answers 400 for `application/x-subrip`; it accepts the file
# as a generic binary part (filename must still end in `.<locale>.srt`).
CAPTION_MIME = "application/octet-stream"


def upload_caption(video_id: str, token: str, caption_path: str, locale: str = "ja_JP") -> None:
    """Uploads an .srt caption file to a Facebook video. Non-fatal warning on format mismatch."""
    with open(caption_path, "rb") as f:
        cap_bytes = f.read()
    # Facebook expects filename like captions.ja_JP.srt
    base = os.path.basename(caption_path)
    if not base.endswith(f".{locale}.srt"):
        stem = os.path.splitext(base)[0]
        base = f"{stem}.{locale}.srt"
    body, ctype = _build_multipart(
        {"access_token": token},
        {"captions_file": (base, cap_bytes, CAPTION_MIME)},
    )
    request("POST", f"{GRAPH_API}/{video_id}/captions", {"Content-Type": ctype}, body)


def main():
    a = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    a.add_argument("video", help="Path to rendered .mp4 video")
    a.add_argument("--credentials", help="JSON file with {\"page_id\", \"access_token\"}")
    a.add_argument("--title", required=True, help="Video title (used for feed videos; prepended if needed)")
    a.add_argument("--description", default="")
    a.add_argument("--description-file")
    a.add_argument("--markers", help="<name>.markers.json -> chapter timestamps appended to description")
    a.add_argument("--captions", action="append", default=[], help=".srt caption file (repeatable)")
    a.add_argument("--caption-locale", default="ja_JP", help="Facebook caption locale, e.g. ja_JP or vi_VN")
    a.add_argument("--thumbnail", help="PNG/JPG custom thumbnail (feed videos)")
    a.add_argument("--privacy", default="unlisted", choices=["unlisted", "private", "public"],
                   help="public = published immediately; unlisted/private = unpublished/draft")
    a.add_argument("--short", "--reel", dest="short", action="store_true",
                   help="Upload as a Facebook Reel (9:16 vertical short)")
    a.add_argument("--allow-nonstandard-description", action="store_true",
                   help="Kept for CLI compatibility; Facebook captions are auto-formatted by default")
    a.add_argument("--raw-description", action="store_true",
                   help="Use description verbatim instead of formatting for Facebook")
    a.add_argument("--youtube-url", help="YouTube URL to post as the first comment when published")
    a.add_argument("--dry-run", action="store_true", help="Print planned payload without uploading")
    a.add_argument("--qc-report", help="izumi media qc-report JSON; real upload requires status PASSED")
    a.add_argument("--qc-override", metavar="REASON",
                   help="Upload without a PASSED QC report; REASON is written to qc_overrides.jsonl")
    a.add_argument("--publish-at", help="ISO 8601 future time with UTC offset (>= 10 min ahead)")
    o = a.parse_args()

    if not os.path.isfile(o.video) and not o.dry_run:
        sys.exit(f"Video file not found: {o.video}")

    raw_desc = open(o.description_file, encoding="utf-8").read().strip() if o.description_file else o.description.strip()
    ch = publish_youtube.chapters(o.markers) if o.markers else []

    if o.raw_description:
        desc = raw_desc
        if ch:
            desc = (desc + "\n\n" if desc else "") + "\n".join(f"{publish_youtube.stamp(t)} {l}" for t, l in ch)
    else:
        desc = format_facebook_caption(o.title, raw_desc, is_short=o.short, chapter_list=ch)

    scheduled_ts = parse_publish_at(o.publish_at) if o.publish_at else None
    published = (o.privacy == "public") and (scheduled_ts is None)

    if o.dry_run:
        try:
            page_id, _ = load_credentials(o.credentials)
        except SystemExit:
            page_id = "<FACEBOOK_PAGE_ID>"
        preview = {
            "platform": "facebook_reel" if o.short else "facebook_video",
            "page_id": page_id,
            "video": o.video,
            "title": o.title[:255],
            "description": desc,
            "published": published,
            "scheduled_publish_time": scheduled_ts,
            "thumbnail": o.thumbnail,
            "captions": o.captions,
            "youtube_comment": o.youtube_url if (published and o.youtube_url) else None,
        }
        print(json.dumps(preview, ensure_ascii=False, indent=2))
        return

    if o.qc_override:
        publish_youtube.log_override(o.video, o.qc_override, o.qc_report)
    else:
        publish_youtube.gate_qc(o.qc_report)

    page_id, token = load_credentials(o.credentials)
    if o.short:
        vid = upload_reel(
            page_id, token, o.video,
            description=desc,
            published=published,
            scheduled_publish_time=scheduled_ts,
        )
        print(f"Uploaded Facebook Reel: https://www.facebook.com/reel/{vid}")
    else:
        vid = upload_video_resumable(
            page_id, token, o.video,
            title=o.title,
            description=desc,
            published=published,
            scheduled_publish_time=scheduled_ts,
        )
        print(f"Uploaded Facebook Video: https://www.facebook.com/{page_id}/videos/{vid}")
        if o.thumbnail:
            try:
                set_thumbnail(vid, token, o.thumbnail)
                print("Facebook thumbnail set:", o.thumbnail)
            except SystemExit as err:
                print("Facebook thumbnail not set:", err)

    for cap in o.captions:
        try:
            upload_caption(vid, token, cap, locale=o.caption_locale)
            print("Facebook caption uploaded:", cap)
        except SystemExit as err:
            print("Facebook caption skipped:", err)

    if published and o.youtube_url:
        try:
            comment_youtube_link(vid, token, o.youtube_url)
            print("Facebook first comment added:", o.youtube_url)
        except SystemExit as err:
            print("Facebook first comment skipped:", err)


if __name__ == "__main__":
    main()
