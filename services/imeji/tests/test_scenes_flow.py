"""Tests for Google Flow intro, outro, and background asset management."""

from __future__ import annotations

import shutil
import subprocess
from pathlib import Path

from fastapi.testclient import TestClient
from PIL import Image

from imeji.db import init_db
from imeji.scenes import import_flow_asset, scan_flow_inbox
from imeji.server import create_app


def test_import_flow_image_and_scan_inbox(tmp_path: Path) -> None:
    db_file = tmp_path / "flow.db"
    inbox = tmp_path / "raw" / "google_flow"
    (inbox / "background").mkdir(parents=True, exist_ok=True)
    Image.new("RGB", (1920, 1080), (120, 180, 220)).save(inbox / "background" / "classroom_sakura.png")

    conn = init_db(db_file)
    try:
        scan_res = scan_flow_inbox(conn, inbox_dir=inbox, base_dir=tmp_path)
        assert scan_res["imported_count"] == 1
        item = scan_res["items"][0]
        assert item["category"] == "background"
        assert item["aspect_ratio"] == "16:9"
        assert (tmp_path / item["webp_relpath"]).exists()

        # Re-scanning is idempotent (0 duplicates)
        scan_res2 = scan_flow_inbox(conn, inbox_dir=inbox, base_dir=tmp_path)
        assert scan_res2["imported_count"] == 0
        assert scan_res2["skipped_existing"] == 1
    finally:
        conn.close()

    app = create_app(db_path=db_file, base_dir=tmp_path)
    with TestClient(app) as client:
        r = client.get("/v1/assets/search?asset_type=background")
        assert r.status_code == 200
        assert r.json()["count"] == 1
        aid = r.json()["assets"][0]["asset_id"]

        d = client.delete(f"/v1/assets/{aid}")
        assert d.status_code == 200
        assert d.json()["deleted"] is True


def test_import_flow_video_with_ffmpeg(tmp_path: Path) -> None:
    if not shutil.which("ffmpeg") or not shutil.which("ffprobe"):
        return

    src_mp4 = tmp_path / "izumi_intro.mp4"
    subprocess.run(
        [
            "ffmpeg",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=skyblue:s=1280x720:d=1",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            str(src_mp4),
        ],
        capture_output=True,
        check=True,
    )

    db_file = tmp_path / "flow_vid.db"
    conn = init_db(db_file)
    try:
        res = import_flow_asset(conn, file_path=src_mp4, category="intro", base_dir=tmp_path)
        assert res["status"] == "imported"
        assert res["aspect_ratio"] == "16:9"
        assert res["duration_ms"] >= 900
        assert (tmp_path / res["media_relpath"]).exists()
        assert (tmp_path / res["webp_relpath"]).exists()
        aid = res["asset_id"]
    finally:
        conn.close()

    app = create_app(db_path=db_file, base_dir=tmp_path)
    with TestClient(app) as client:
        vid = client.get(f"/v1/assets/{aid}/file?format=video")
        assert vid.status_code == 200
        assert vid.headers["content-type"] == "video/mp4"

        th = client.get(f"/v1/assets/{aid}/file?format=webp")
        assert th.status_code == 200
        assert th.headers["content-type"] == "image/webp"
