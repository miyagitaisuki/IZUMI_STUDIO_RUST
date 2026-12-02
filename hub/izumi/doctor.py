"""`izumi doctor`: kiểm tra môi trường cả hệ sinh thái (như `flutter doctor`, `brew doctor`, `opencut env`).

Mỗi mục trả về ok / warn / fail kèm gợi ý sửa. Không in giá trị bí mật (API key, token), chỉ báo có hay không.
"""
from __future__ import annotations

import os
import shutil
import subprocess
import sys
import time
from dataclasses import asdict, dataclass
from pathlib import Path

from . import health
from .registry import IS_WINDOWS, Registry, Service

# Module Python cần có để từng dịch vụ khởi động được (kiểm bằng python của chính dịch vụ đó).
REQUIRED_MODULES: dict[str, list[str]] = {
    "textts": ["fastapi", "uvicorn", "pydub", "aiohttp", "pydantic", "yaml"],
    "imeji": ["fastapi", "uvicorn"],
    "lesson_jobs": ["faster_whisper", "fugashi"],  # .venv của OpenCut (uv sync --extra nlp)
}

SECRET_ENVS = {
    "ANTHROPIC_API_KEY": "opencut_scenes.py tự sinh cảnh bằng Claude",
    "LESSON_JOBS_TOKEN": "bắt buộc nếu lesson_jobs nghe ngoài 127.0.0.1",
}
OPTIONAL_ENVS = {
    "OPENCUT_TAGGER_PYTHON": "python có fugashi (bộ đọc thứ hai của OpenCut)",
    "LINE_CUT_CHROME": "Chrome/Edge để line_cut render",
    "YOUTUBE_CLIENT": "OAuth client cho bước đăng YouTube (người duyệt)",
}


@dataclass
class Check:
    group: str
    name: str
    level: str  # ok | warn | fail
    detail: str
    hint: str = ""

    def to_dict(self) -> dict:
        return asdict(self)


def _version(cmd: list[str]) -> str | None:
    try:
        done = subprocess.run(cmd, capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return None
    out = (done.stdout or done.stderr).strip().splitlines()
    return out[0][:120] if out else ""


def _missing_modules(python: str, modules: list[str]) -> list[str] | None:
    if not modules:
        return []
    code = ("import importlib.util,sys;"
            f"print(','.join(m for m in {modules!r} if importlib.util.find_spec(m) is None))")
    try:
        done = subprocess.run([python, "-c", code], capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return None
    if done.returncode != 0:
        return None
    return [m for m in done.stdout.strip().split(",") if m]


def _query_nvidia_gpu() -> tuple[str, int, int] | None:
    """Đọc (tên GPU, VRAM trống MB, VRAM tổng MB) từ nvidia-smi; trả None nếu không có GPU NVIDIA."""
    exe = shutil.which("nvidia-smi")
    if not exe:
        return None
    try:
        done = subprocess.run(
            [exe, "--query-gpu=name,memory.free,memory.total", "--format=csv,noheader,nounits"],
            capture_output=True, text=True, timeout=5,
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    if done.returncode != 0:
        return None
    first = next((ln.strip() for ln in done.stdout.splitlines() if ln.strip()), "")
    parts = [x.strip() for x in first.split(",")]
    if len(parts) < 3:
        return None
    try:
        return parts[0], int(float(parts[1])), int(float(parts[2]))
    except ValueError:
        return None


def _find_realesrgan(reg: Registry) -> Path | None:
    """Tìm binary realesrgan-ncnn-vulkan trên PATH hoặc trong services/imeji/tools/realesrgan."""
    exe_name = "realesrgan-ncnn-vulkan.exe" if IS_WINDOWS else "realesrgan-ncnn-vulkan"
    on_path = shutil.which(exe_name) or shutil.which("realesrgan-ncnn-vulkan")
    if on_path:
        return Path(on_path)
    imeji_repo = reg.repos.get("imeji")
    if imeji_repo and imeji_repo.path:
        cand = imeji_repo.path / "tools" / "realesrgan" / exe_name
        if cand.is_file():
            return cand
    return None


def _entry_file(reg: Registry, svc: Service) -> Path | None:
    """File script chính trong lệnh (ví dụ `server.py`), nếu có, để báo thiếu file sớm."""
    for part in reg.command_for(svc)[1:]:
        if part.endswith(".py"):
            return reg.workdir(svc) / part
    return None


def run(reg: Registry, *, check_modules: bool = True, check_capacity: bool = True) -> list[Check]:
    checks: list[Check] = []
    add = checks.append

    # --- hub ---
    v = sys.version_info
    add(Check("hub", "python", "ok" if v >= (3, 10) else "fail", f"{sys.version.split()[0]} ({sys.executable})",
              "" if v >= (3, 10) else "cần Python 3.10 trở lên"))
    add(Check("hub", "workspace", "ok" if reg.workspace.is_dir() else "fail", str(reg.workspace),
              "" if reg.workspace.is_dir() else "đặt 'workspace' trong izumi.json"))

    # --- repos ---
    for r in reg.repos.values():
        if r.path is None:
            add(Check("repos", r.key, "warn", "không tìm thấy",
                      f"git clone {r.url} vào {reg.workspace}, hoặc ghi đường dẫn vào izumi.json > repos"))
        elif not r.path.is_dir():
            add(Check("repos", r.key, "fail", f"{r.path} không tồn tại", "sửa đường dẫn trong izumi.json"))
        elif r.in_studio:
            add(Check("repos", r.key, "ok", f"{r.path} (trong repo gộp)"))
        else:
            git = (r.path / ".git").exists()
            add(Check("repos", r.key, "ok" if git else "warn", str(r.path),
                      "" if git else "không phải git repo: `izumi repos` sẽ bỏ qua"))

    # --- tools ---
    for tool, args, need, hint, alt in (
        ("git", ["--version"], "warn", "cài Git để `izumi repos` hoạt động (winget install Git.Git)", None),
        ("ffmpeg", ["-version"], "warn", "textts cần ffmpeg trên PATH (winget install Gyan.FFmpeg)", None),
        ("node", ["--version"], "warn", "line_cut và cảnh Remotion của OpenCut cần Node >= 20", None),
        ("bun", ["--version"], "warn", "OpenCut apps/intro cần bun (cài proto rồi `proto install bun`)",
         Path.home() / ".proto" / "bin" / ("bun.exe" if os.name == "nt" else "bun")),
        ("cargo", ["--version"], "warn", "chỉ cần khi build CLI Rust `opencut`", None),
    ):
        path = shutil.which(tool)
        if path:
            add(Check("tools", tool, "ok", _version([path, *args]) or path))
        elif alt is not None and alt.is_file():
            add(Check("tools", tool, "warn", f"{_version([str(alt), *args]) or ''} ở {alt.parent}, chưa có trong PATH",
                      f"thêm {alt.parent} vào PATH"))
        else:
            add(Check("tools", tool, need, "không có trên PATH", hint))

    oc = reg.opencut_bin()
    if Path(oc).is_file() or shutil.which(oc):
        # Bản build Windows cần DLL FFmpeg cạnh exe (cargo không tự chép): thiếu thì `opencut mcp` thoát ngay.
        dlls = [d for d in ("avcodec", "avformat", "avutil", "swresample", "swscale")
                if Path(oc).is_file() and not any(Path(oc).parent.glob(f"{d}-*.dll"))] if IS_WINDOWS else []
        if dlls:
            add(Check("tools", "opencut", "fail", f"{oc}: thiếu DLL FFmpeg cạnh exe ({', '.join(dlls)})",
                      "chép <repo opencut>/.cache/media/current/bin/*.dll vào thư mục của exe"))
        else:
            add(Check("tools", "opencut", "ok", oc))
    else:
        add(Check("tools", "opencut", "warn", f"chưa có {oc}",
                  "build: `cargo build --release -p opencut-cli` trong repo OpenCut, hoặc đặt OPENCUT_BIN"))
    if "blender" in reg.services and reg.services["blender"].enabled:
        bl = reg.blender_bin()
        if Path(bl).is_file() or shutil.which(bl):
            add(Check("tools", "blender", "ok", bl))
        else:
            add(Check("tools", "blender", "warn", "chưa có Blender (dự án mở rộng, tùy chọn)",
                      "python packages/izumi_blender/cli.py install --zip <blender-4.5.x-windows-x64.zip> "
                      "--vrm <VRM_Addon_for_Blender-Extension.zip>"))
    esrgan = _find_realesrgan(reg)
    if esrgan:
        add(Check("tools", "realesrgan", "ok", str(esrgan)))
    else:
        add(Check("tools", "realesrgan", "warn", "chưa có realesrgan-ncnn-vulkan (upscale ảnh 2x/4x)",
                  "đặt vào services/imeji/tools/realesrgan/ hoặc thêm vào PATH"))
    gpu_info = _query_nvidia_gpu()
    if gpu_info:
        gname, free_mb, total_mb = gpu_info
        lvl = "ok" if free_mb >= 4096 else "warn"
        add(Check("tools", "nvidia-gpu", lvl, f"{gname} · trống {free_mb} / {total_mb} MB VRAM",
                  "" if lvl == "ok" else "VRAM trống thấp (< 4 GB); đóng ứng dụng nặng trước khi render/LoRA"))
    elif shutil.which("nvidia-smi"):
        add(Check("tools", "nvidia-gpu", "warn", "có nvidia-smi nhưng không đọc được thông số VRAM",
                  "kiểm tra driver NVIDIA bằng `nvidia-smi` trong terminal"))
    else:
        add(Check("tools", "nvidia-gpu", "warn", "không tìm thấy nvidia-smi (chế độ không GPU / CI)",
                  "cài driver NVIDIA nếu chạy trên máy có GPU RTX"))
    lc = reg.repos.get("line_cut")
    if reg.mono:
        linked = (reg.studio / "node_modules" / "line_cut").exists()
        built = bool(lc and lc.path and (lc.path / "dist" / "index.js").is_file())
        ok = linked and built
        add(Check("tools", "bun workspace", "ok" if ok else "warn",
                  "line_cut đã liên kết và build" if ok else
                  ("chưa build line_cut/dist" if linked else "chưa cài node_modules ở gốc repo gộp"),
                  "" if ok else f"cd {reg.studio} && bun install"))
    elif lc and lc.path:
        nm = (lc.path / "node_modules").is_dir()
        add(Check("tools", "line_cut deps", "ok" if nm else "warn",
                  "node_modules có sẵn" if nm else "chưa cài node_modules", "" if nm else f"cd {lc.path} && npm install"))

    # --- junction giữa các thư mục và khóa bí mật (gộp từ hub cũ) ---
    from . import machine

    for row in machine.link_status(reg):
        state = row["state"]
        if state == "ok":
            level, hint = "ok", ""
        elif row["optional"] or state == "real_dir":
            level, hint = "warn", "" if state == "real_dir" else "tùy chọn: `izumi link --all`"
        elif state == "no_target":
            level, hint = "fail", "chép dữ liệu (xem `izumi data`) rồi chạy `izumi link`"
        elif state == "unresolved":
            level, hint = "warn", "khai báo repo trong izumi.json"
        else:
            level, hint = "fail", "chạy `izumi link`"
        add(Check("links", row["name"], level, row["detail"], hint))
    for row in machine.secret_status(reg):
        detail = {"ok": "đã đặt", "empty": "trống", "no_file": "thiếu file",
                  "unresolved": "thiếu repo"}[row["state"]]
        add(Check("secrets", row["key"], "ok" if row["state"] == "ok" else "warn", f"{detail} ({row['file']})",
                  "" if row["state"] == "ok" else f"điền {row['key']} vào {row['file']}: {row['why']}"))

    # --- hợp đồng registry ↔ code (bản nhanh: health, cổng, lệnh, file MCP; quét toàn bộ: `izumi contracts`) ---
    from . import contracts

    for f in contracts.check(reg, scan_code=False):
        if f.level != "ok":
            add(Check("contracts", f"{f.service}/{f.kind}", f.level, f.detail,
                      f"sửa registry (izumi/registry.py, contracts.py) hoặc code ở {f.where}"))
    bad = [f for f in contracts.check(reg, scan_code=False) if f.level != "ok"]
    if not bad:
        add(Check("contracts", "registry ↔ code", "ok", "cổng, health, lệnh chạy, MCP khớp code"))

    # --- services ---
    statuses = health.check_all(reg)
    for svc in reg.enabled():
        if svc.kind == "tool":
            continue
        h = statuses[svc.name]
        if svc.kind == "external":
            add(Check("services", svc.name, "ok" if h.up else "warn",
                      f"đang chạy ở {svc.url}" if h.up else f"chưa chạy ({h.detail})",
                      "" if h.up else f"mở {svc.title}"))
            continue
        problems: list[str] = []
        hints: list[str] = []
        repo = reg.repo_path(svc)
        if svc.repo and repo is None:
            add(Check("services", svc.name, "fail", f"thiếu repo {svc.repo}", "xem mục repos ở trên"))
            continue
        entry = _entry_file(reg, svc)
        if entry and not entry.is_file():
            problems.append(f"thiếu {entry}")
        py = reg.python_for(svc)
        if check_modules and svc.name in REQUIRED_MODULES:
            missing = _missing_modules(py, REQUIRED_MODULES[svc.name])
            if missing is None:
                problems.append(f"không chạy được python: {py}")
            elif missing:
                problems.append("thiếu module: " + ", ".join(missing))
                hints.append(f"{py} -m pip install -r requirements.txt (trong {reg.workdir(svc)})")
        if not h.up and svc.port and health.port_open(svc.host, svc.port):
            problems.append(f"cổng {svc.port} bị chương trình khác chiếm")
            hints.append(f"đổi cổng trong izumi.json > services > {svc.name} > port")
        state = "đang chạy" if h.up else "đang tắt"
        if problems:
            add(Check("services", svc.name, "fail", f"{state}; " + "; ".join(problems), "; ".join(hints)))
        else:
            add(Check("services", svc.name, "ok", f"{state} · {svc.url} · python {py}"))

    # --- env ---
    for k, why in SECRET_ENVS.items():
        has = bool(os.environ.get(k))
        add(Check("env", k, "ok" if has else "warn", "đã đặt" if has else "chưa đặt", "" if has else why))
    for k, why in OPTIONAL_ENVS.items():
        val = os.environ.get(k)
        add(Check("env", k, "ok" if val else "warn", val or "chưa đặt", "" if val else why))

    # --- sức chứa (ngưỡng trong docs/SCALING.md): vượt ngưỡng là "đến lúc sang giai đoạn sau", chỉ cảnh báo ---
    if check_capacity:
        from . import capacity, pipeline

        t0 = time.monotonic()
        ov = pipeline.overview(reg)
        rep = capacity.report(reg, ov, (time.monotonic() - t0) * 1000)
        for m in rep["metrics"]:
            if m["level"] == "unknown":
                continue
            add(Check("capacity", m["label"], "ok" if m["level"] == "ok" else "warn", m["detail"], m["next_step"]))
    return checks


def summary(checks: list[Check]) -> dict[str, int]:
    out = {"ok": 0, "warn": 0, "fail": 0}
    for c in checks:
        out[c.level] += 1
    return out
