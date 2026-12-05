#!/usr/bin/env python3
"""Sinh golden parity cho bước 2b native (Chặng 3 · Mục 3.3).

Golden do `apps/opencut/pipeline/2b_gen_assets.py` (Python) sinh ra với IMEJI v2 giả (HTTP cục bộ trả lời theo
kịch bản). Không sửa tay file trong `expected/`; muốn đổi thì sửa kịch bản hoặc storyboard rồi chạy lại.

Cấu trúc mỗi ca `crates/izumi-pipeline/tests/parity_2b/<ca>/`:
  storyboard.json                   đầu vào (commit)
  args.json                         {"dry_run", "keep_vram", "approved_sha"?, "expect_error_contains"?}
  imeji_script.json                 kịch bản: "METHOD /path?query" -> [[status, body], ...] (phần tử cuối lặp lại)
  build_input/filtered_api_docs.md  docs đầu vào (tùy chọn)
  build_input/.approved_hash        sinh ra từ storyboard (hoặc approved_sha), commit
  expected/imeji_assets.json        manifest Python (đã chuẩn hóa đường dẫn)
  expected/filtered_api_docs.md     docs sau bước 2b (đã chuẩn hóa)
  expected/requests.json            các request gửi tới IMEJI (bỏ GET /system/health, xem ghi chú dưới)
  expected/outcome.json             {"ok": bool, "error_contains"?: str}

Ghi chú:
- `GET /system/health` là bước dò của Python (`ensure_running`). Rust không dò (quyết định C1), nên golden bỏ
  request này khỏi log để hai bên so cùng một chuỗi việc.
- Đường dẫn tài sản được thay bằng `<ASSETS>` (dấu `\\` trong phần sau được đổi thành `/`).

Cách dùng:
  python tools/gen_2b_parity_golden.py          # ghi lại golden
  python tools/gen_2b_parity_golden.py --check  # sinh vào thư mục tạm, lệch thì thoát 1
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parents[1]
APPS = REPO / "apps" / "opencut"
ENTRY = APPS / "pipeline" / "2b_gen_assets.py"
CASES = REPO / "crates" / "izumi-pipeline" / "tests" / "parity_2b"
PLACEHOLDER = "<ASSETS>"
HEALTH_PATH = "/system/health"


class FakeImeji:
    """Trả lời theo kịch bản; cùng quy tắc với bản Rust: phần tử đầu được dùng, hết kịch bản thì lặp phần tử cuối."""

    def __init__(self, script: dict[str, list[list[Any]]]) -> None:
        self.script = {k: list(v) for k, v in script.items()}
        self.log: list[dict[str, Any]] = []
        self.lock = threading.Lock()

    def respond(self, method: str, path: str, body: Any) -> tuple[int, Any]:
        key = f"{method} {path}"
        with self.lock:
            self.log.append({"method": method, "path": path, "body": body})
            seq = self.script.get(key)
            if not seq:
                return 404, {"detail": f"no script for {key}"}
            status, payload = seq[0] if len(seq) == 1 else seq.pop(0)
        return int(status), payload


def _make_handler(fake: FakeImeji) -> type[BaseHTTPRequestHandler]:
    class Handler(BaseHTTPRequestHandler):
        def _handle(self) -> None:
            length = int(self.headers.get("Content-Length") or 0)
            raw = self.rfile.read(length) if length else b""
            body = json.loads(raw.decode("utf-8")) if raw else None
            status, payload = fake.respond(self.command, self.path, body)
            data = json.dumps(payload, ensure_ascii=False).encode("utf-8")
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        do_GET = _handle
        do_POST = _handle

        def log_message(self, *_args: Any) -> None:  # im lặng
            return

    return Handler


def _normalize(value: Any, assets: str) -> Any:
    if isinstance(value, dict):
        return {k: _normalize(v, assets) for k, v in value.items()}
    if isinstance(value, list):
        return [_normalize(v, assets) for v in value]
    if isinstance(value, str):
        return _normalize_text(value, assets)
    return value


def _normalize_text(text: str, assets: str) -> str:
    variants = {assets, assets.replace("\\", "/")}
    for v in sorted(variants, key=len, reverse=True):
        text = text.replace(v, PLACEHOLDER)
    # Phần sau <ASSETS> luôn dùng "/" để golden không phụ thuộc hệ điều hành.
    return re.sub(r"<ASSETS>[^`\"\s]*", lambda m: m.group(0).replace("\\", "/"), text)


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _dump(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def approved_text_for(case: Path) -> str:
    """Nội dung `.approved_hash` của ca (băm storyboard, hoặc giá trị ghi đè trong args.json)."""
    args = json.loads((case / "args.json").read_text(encoding="utf-8"))
    sha = args.get("approved_sha") or _sha256(case / "storyboard.json")
    return json.dumps({"storyboard_sha256": sha}) + "\n"


def run_case(case: Path, out: Path) -> None:
    """Chạy Python 2b trên một bản sao của ca, ghi kết quả vào `out`. Không ghi gì vào thư mục ca."""
    args = json.loads((case / "args.json").read_text(encoding="utf-8"))
    script = json.loads((case / "imeji_script.json").read_text(encoding="utf-8"))

    with tempfile.TemporaryDirectory(prefix="gen2b_") as tmp:
        work = Path(tmp)
        lesson = work / "lesson"
        (lesson / "build").mkdir(parents=True)
        shutil.copy2(case / "storyboard.json", lesson / "storyboard.json")
        docs_in = case / "build_input" / "filtered_api_docs.md"
        if docs_in.exists():
            shutil.copy2(docs_in, lesson / "build" / "filtered_api_docs.md")
        (lesson / "build" / ".approved_hash").write_text(approved_text_for(case), encoding="utf-8")

        assets_dir = work / "imeji_root" / "assets"
        assets_dir.mkdir(parents=True)
        fake = FakeImeji(script)
        server = ThreadingHTTPServer(("127.0.0.1", 0), _make_handler(fake))
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        env = {
            **os.environ,
            "IMEJI_V2_URL": f"http://127.0.0.1:{server.server_port}",
            "IMEJI_ROOT": str(work / "imeji_root"),
            "IZUMI_CLIENT": "off",  # gọi thẳng HTTP, không qua danh mục Izumi
            "PYTHONDONTWRITEBYTECODE": "1",
        }
        cmd = [sys.executable, str(ENTRY), str(lesson)]
        if args.get("dry_run"):
            cmd.append("--dry-run")
        if args.get("keep_vram"):
            cmd.append("--keep-vram")
        proc = subprocess.run(cmd, cwd=APPS, env=env, capture_output=True, text=True, encoding="utf-8", check=False)
        server.shutdown()
        server.server_close()

        assets = str(assets_dir)
        ok = proc.returncode == 0
        outcome: dict[str, Any] = {"ok": ok}
        if not ok:
            expected_err = args["expect_error_contains"]
            outcome["error_contains"] = expected_err
            if expected_err not in proc.stderr:
                raise SystemExit(f"[{case.name}] stderr không chứa '{expected_err}':\n{proc.stderr}")

        requests = [r for r in fake.log if r["path"] != HEALTH_PATH]
        _dump(out / "requests.json", _normalize(requests, assets))
        _dump(out / "outcome.json", outcome)
        if ok:
            manifest = json.loads((lesson / "build" / "imeji_assets.json").read_text(encoding="utf-8"))
            _dump(out / "imeji_assets.json", _normalize(manifest, assets))
            docs = lesson / "build" / "filtered_api_docs.md"
            if docs.exists():
                text = _normalize_text(docs.read_text(encoding="utf-8"), assets)
                (out / "filtered_api_docs.md").write_text(text, encoding="utf-8")
        print(f"[gen_2b] {case.name}: {'ok' if ok else 'fail (đúng như kỳ vọng)'}")


def _compare_dir(expected: Path, actual: Path) -> list[str]:
    diffs: list[str] = []
    names = sorted(p.name for p in actual.iterdir()) if actual.exists() else []
    want = sorted(p.name for p in expected.iterdir()) if expected.exists() else []
    if names != want:
        diffs.append(f"danh sách file lệch: có {names}, cần {want}")
    for name in set(names) & set(want):
        if (expected / name).read_bytes() != (actual / name).read_bytes():
            diffs.append(f"{name} lệch")
    return diffs


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--check", action="store_true", help="so với golden đã commit, không ghi đè")
    args = parser.parse_args()

    cases = sorted(p for p in CASES.iterdir() if p.is_dir()) if CASES.exists() else []
    if not cases:
        print(f"Không có ca nào trong {CASES}", file=sys.stderr)
        return 1

    if not args.check:
        for case in cases:
            (case / "build_input").mkdir(parents=True, exist_ok=True)
            (case / "build_input" / ".approved_hash").write_text(approved_text_for(case), encoding="utf-8")
            expected = case / "expected"
            if expected.exists():
                shutil.rmtree(expected)
            run_case(case, expected)
        return 0

    failed = False
    with tempfile.TemporaryDirectory(prefix="gen2b_check_") as tmp:
        for case in cases:
            committed = case / "build_input" / ".approved_hash"
            if not committed.exists() or committed.read_text(encoding="utf-8") != approved_text_for(case):
                failed = True
                print(f"[{case.name}] .approved_hash commit không khớp storyboard", file=sys.stderr)
                continue
            out = Path(tmp) / case.name
            run_case(case, out)
            diffs = _compare_dir(case / "expected", out)
            if diffs:
                failed = True
                print(f"[{case.name}] lệch golden: {'; '.join(diffs)}", file=sys.stderr)
    return 1 if failed else 0


if __name__ == "__main__":
    raise SystemExit(main())
