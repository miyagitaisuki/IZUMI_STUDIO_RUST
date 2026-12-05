"""Lõi dùng chung cho việc ghi và phát lại `visuals.ops.json` (Chặng 4 · 4.2).

Mỗi bài được chép sang thư mục tạm, chạy 3 lần: (1) `make_visuals.py` thường (chuẩn), (2) cùng bài với
`IZUMI_RECORD_OPS` (phải ra đúng byte như (1)), (3) phát lại ops ở thư mục mới (phải ra đúng byte như (1)).
Không bao giờ ghi vào kho bài thật: mọi thứ chạy trên bản sao.

Chỉ dùng thư viện chuẩn (quy tắc 6 trong CLAUDE.md).
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

REPO = Path(__file__).resolve().parent.parent
OPENCUT = REPO / "apps" / "opencut"
FIXTURES = REPO / "tests" / "golden_lessons" / "fixtures" / "vislib_ops"
RUNNER = "import sys; import scripts.vislib.recorder as r; sys.exit(r.main(sys.argv[1:]))"
MEDIA = {".mp4", ".mp3", ".wav", ".m4a", ".mov", ".webm", ".srt", ".vtt"}
SUB_DIRS = ("custom_scenes", "textts")
ENV_STRIP = ("IZUMI_RECORD_OPS", "IZUMI_RECORD_OPS_STRICT", "OPENCUT_SHORT", "IMEJI_BG_DIR")


PUBLIC_EMPTY = FIXTURES / "_public"  # thư mục sprite cố định: không có ảnh, để kết quả không phụ thuộc máy


def _env(extra: dict[str, str | None]) -> dict[str, str]:
    env = dict(os.environ)
    for key in ENV_STRIP:
        env.pop(key, None)
    env["PYTHONPATH"] = str(OPENCUT) + os.pathsep + env.get("PYTHONPATH", "")
    env["IZUMI_VISLIB_PUBLIC_DIR"] = str(PUBLIC_EMPTY)
    env["IZUMI_VISLIB_SKIP_ASSET_CHECK"] = "1"
    env["PYTHONIOENCODING"] = "utf-8"
    for key, value in extra.items():
        if value is None:
            env.pop(key, None)
        else:
            env[key] = value
    return env


def _keep(p: Path) -> bool:
    return p.suffix.lower() not in MEDIA and p.name != "__pycache__" and not p.name.endswith(".visuals.ops.json")


TEXT_SUFFIXES = {".py", ".txt", ".json", ".yaml", ".yml", ".md", ".srt", ".vtt", ".tsx", ".ts"}


def _copy_lf(src: Path, dst: Path) -> None:
    """Chép file; file văn bản đổi CRLF thành LF để mọi máy chạy cùng một byte (repo lưu LF)."""
    if src.suffix.lower() in TEXT_SUFFIXES:
        dst.write_bytes(src.read_bytes().replace(b"\r\n", b"\n"))
    else:
        shutil.copy2(src, dst)


def stage(src: Path, root: Path) -> Path:
    """Chép bài `src` sang `root/<tên>/`: file cấp cao nhất (trừ media) và các thư mục đầu vào; kèm `_vislib.py`."""
    dst = root / src.name
    if dst.exists():
        shutil.rmtree(dst)
    dst.mkdir(parents=True)
    for p in sorted(src.iterdir()):
        if p.is_file() and _keep(p):
            _copy_lf(p, dst / p.name)
        elif p.is_dir() and p.name in SUB_DIRS:
            shutil.copytree(p, dst / p.name, ignore=lambda _d, names: [n for n in names if not _keep(Path(n))])
    shim = src.parent / "_vislib.py"
    if shim.is_file():
        _copy_lf(shim, root / "_vislib.py")
    return dst


def json_shas(folder: Path) -> dict[str, str]:
    """Băm mọi `*.json` cấp cao nhất trong `folder` (đầu vào lẫn đầu ra)."""
    import hashlib  # noqa: PLC0415

    return {p.name: hashlib.sha256(p.read_bytes()).hexdigest()
            for p in sorted(folder.iterdir()) if p.is_file() and p.suffix == ".json"}


def run_plain(lesson: Path) -> tuple[int, str]:
    proc = subprocess.run([sys.executable, "make_visuals.py"], cwd=lesson, env=_env({}),
                          capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)
    return proc.returncode, proc.stderr


def run_record(lesson: Path, ops_path: Path) -> tuple[int, str]:
    ops_path.parent.mkdir(parents=True, exist_ok=True)
    env = _env({"IZUMI_RECORD_OPS": str(ops_path), "IZUMI_RECORD_OPS_STRICT": "1"})
    proc = subprocess.run([sys.executable, "-c", RUNNER, "run", "make_visuals.py"], cwd=lesson, env=env,
                          capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)
    return proc.returncode, proc.stderr


def run_replay(ops_path: Path, work_root: Path) -> dict[str, Any]:
    doc = json.loads(ops_path.read_text(encoding="utf-8"))
    env = _env(doc["env"])
    proc = subprocess.run([sys.executable, "-c", RUNNER, "replay", str(ops_path), str(work_root)], env=env,
                          capture_output=True, text=True, encoding="utf-8", errors="replace", check=False)
    try:
        return json.loads(proc.stdout)
    except json.JSONDecodeError:
        return {"ok": False, "mismatch": f"phát lại không ra JSON: {proc.stderr[-400:]}", "outputs": []}


def check_lesson(src: Path, scratch: Path) -> dict[str, Any]:
    """Chạy đủ ba bước cho bài `src` trong `scratch`; trả báo cáo. `ok` khi cả ba khớp byte và ghi đầy đủ."""
    name = src.name
    if scratch.exists():
        shutil.rmtree(scratch)
    plain_root, rec_root, rep_root = scratch / "plain", scratch / "rec", scratch / "rep"
    ops_path = scratch / "ops" / f"{name}.visuals.ops.json"

    pdir = stage(src, plain_root)
    before = json_shas(pdir)
    plain_rc, plain_err = run_plain(pdir)
    plain = json_shas(pdir)
    outputs = {n: h for n, h in plain.items() if before.get(n) != h}

    rdir = stage(src, rec_root)
    rec_rc, rec_err = run_record(rdir, ops_path)
    rec_map = json_shas(rdir)

    stage(src, rep_root)
    report = run_replay(ops_path, rep_root)
    rep_map = json_shas(rep_root / name)

    problems: list[str] = []
    if not ops_path.is_file():
        problems.append("không tạo được file ops")
        doc: dict[str, Any] = {"ops": [], "complete": False, "issues": [], "raised": None, "inputs": []}
    else:
        doc = json.loads(ops_path.read_text(encoding="utf-8"))
    if plain_rc != rec_rc:
        problems.append(f"mã thoát khác: thường {plain_rc} / ghi {rec_rc}")
    if plain != rec_map:
        problems.append("bật ghi làm đổi đầu ra (tắt/bật không khớp byte)")
    if report.get("mismatch"):
        problems.append(f"phát lại lệch: {report['mismatch']}")
    if rep_map != plain:
        problems.append("phát lại không khớp byte đầu ra")
    if not doc.get("complete", False):
        problems.append("ops không đầy đủ: " + "; ".join(doc.get("issues", [])))
    return {
        "lesson": name,
        "plain_rc": plain_rc,
        "rec_rc": rec_rc,
        "ops": len(doc.get("ops", [])),
        "complete": bool(doc.get("complete", False)),
        "raised": doc.get("raised"),
        "outputs": outputs,
        "ok": not problems,
        "problems": problems,
        "ops_path": str(ops_path),
        "plain_dir": str(pdir),
        "stderr_tail": (plain_err or rec_err)[-300:],
    }
