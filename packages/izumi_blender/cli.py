"""izumi_blender: Blender chạy headless cho Izumi (dự án mở rộng, docs/BLENDER-MO-RONG.md).

Chỉ thư viện chuẩn Python. Script chạy *bên trong* Blender nằm ở `blender/` (dùng bpy của Blender).

Lệnh:
  python cli.py check                         phiên bản Blender, engine, add-on VRM, GPU
  python cli.py install --zip <blender.zip> [--vrm <vrm_extension.zip>]
                                              giải nén Blender portable vào data/tools/blender, cài add-on VRM
  python cli.py shot --spec <shot.json> --out <file|thư mục> [--still 0.5]
                                              dựng một shot 2.5D (ảnh nền + nhân vật trên các lớp, máy quay di chuyển)

Tìm Blender: biến BLENDER_BIN > <studio>/data/tools/blender/*/blender.exe (bản mới nhất) > blender trên PATH.
Mỗi lệnh in một dòng `IZUMI_RESULT {json}` cuối cùng; lỗi thì exit khác 0.
"""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
import zipfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
STUDIO = HERE.parent.parent
TOOLS_DIR = Path(os.environ.get("IZUMI_TOOLS_DIR") or STUDIO / "data" / "tools")
BLENDER_DIR = TOOLS_DIR / "blender"
EXE = "blender.exe" if os.name == "nt" else "blender"
MARK = "IZUMI_RESULT "


def _version_key(p: Path) -> tuple:
    return tuple(int(n) for n in re.findall(r"\d+", p.parent.name)) or (0,)


def find_blender() -> str | None:
    env = os.environ.get("BLENDER_BIN")
    if env:
        return env
    found = sorted(BLENDER_DIR.glob(f"*/{EXE}"), key=_version_key)
    if found:
        return str(found[-1])
    return shutil.which("blender")


def _emit(result: dict) -> None:
    print(MARK + json.dumps(result, ensure_ascii=False), flush=True)


def _fail(msg: str, code: int = 1) -> int:
    _emit({"ok": False, "error": msg})
    print(msg, file=sys.stderr)
    return code


def run_blender(script: str, script_args: list[str], timeout: float | None = None) -> tuple[int, dict | None, str]:
    """Chạy `blender -b -P blender/<script> -- <args>`; trả (exit code, kết quả JSON của script, log)."""
    exe = find_blender()
    if not exe:
        raise FileNotFoundError("chưa có Blender: chạy `python cli.py install --zip <blender.zip>` hoặc đặt BLENDER_BIN")
    cmd = [exe, "-b", "--python-exit-code", "1", "-P", str(HERE / "blender" / script), "--", *script_args]
    proc = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout)
    log = (proc.stdout or "") + (proc.stderr or "")
    result = None
    for line in log.splitlines():
        if line.startswith(MARK):
            try:
                result = json.loads(line[len(MARK):])
            except ValueError:
                pass
    return proc.returncode, result, log


def cmd_check(_a) -> int:
    try:
        code, res, log = run_blender("check.py", [], timeout=180)
    except FileNotFoundError as e:
        return _fail(str(e))
    if res is None:
        return _fail("Blender không trả kết quả:\n" + log[-2000:])
    res["blender_bin"] = find_blender()
    _emit(res)
    return code


def cmd_install(a) -> int:
    zpath = Path(a.zip)
    if not zpath.is_file():
        return _fail(f"không thấy {zpath}")
    BLENDER_DIR.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zpath) as z:
        top = {n.split("/", 1)[0] for n in z.namelist() if n.strip("/")}
        if len(top) != 1:
            return _fail(f"{zpath.name}: không phải zip Blender portable (nhiều thư mục gốc)")
        root = BLENDER_DIR / top.pop()
        if not (root / EXE).is_file():
            print(f"giải nén {zpath.name} -> {BLENDER_DIR} ...", flush=True)
            z.extractall(BLENDER_DIR)
    # Thư mục `portable` cạnh blender.exe: Blender (4.2+) giữ cấu hình và add-on trong đó, không ghi vào %APPDATA%.
    (root / "portable").mkdir(exist_ok=True)
    os.environ["BLENDER_BIN"] = str(root / EXE)
    result = {"ok": True, "blender_bin": str(root / EXE)}
    if a.vrm:
        vrm = Path(a.vrm)
        if not vrm.is_file():
            return _fail(f"không thấy {vrm}")
        proc = subprocess.run([str(root / EXE), "-b", "--command", "extension", "install-file", "--repo", "user_default",
                               "--enable", str(vrm)], capture_output=True, text=True, encoding="utf-8", errors="replace",
                              timeout=300)
        result["vrm_install"] = "ok" if proc.returncode == 0 else ((proc.stdout or "") + (proc.stderr or ""))[-1500:]
        if proc.returncode != 0:
            result["ok"] = False
    _emit(result)
    return 0 if result["ok"] else 1


def cmd_shot(a) -> int:
    spec = Path(a.spec)
    if not spec.is_file():
        return _fail(f"không thấy spec {spec}")
    args = ["--spec", str(spec.resolve()), "--out", str(Path(a.out).resolve())]
    if a.still is not None:
        args += ["--still", str(a.still)]
    t0 = time.time()
    try:
        code, res, log = run_blender("shot.py", args, timeout=a.timeout)
    except FileNotFoundError as e:
        return _fail(str(e))
    except subprocess.TimeoutExpired:
        return _fail(f"quá {a.timeout} giây")
    if res is None:
        return _fail("Blender không trả kết quả:\n" + log[-3000:])
    res["wall_seconds"] = round(time.time() - t0, 2)
    _emit(res)
    return code


def _rebase_image_path(raw_path: str, src_dir: Path, dst_dir: Path) -> str:
    p = Path(raw_path)
    abs_p = p if p.is_absolute() else (src_dir / p).resolve()
    try:
        return Path(os.path.relpath(abs_p, dst_dir)).as_posix()
    except ValueError:
        return abs_p.as_posix()


def cmd_preset(a) -> int:
    presets_dir = HERE / "presets"
    avail = sorted(p.stem for p in presets_dir.glob("*.json") if p.name != "presets.json") if presets_dir.is_dir() else []
    if a.list or not a.name:
        _emit({"ok": True, "presets": avail, "presets_dir": str(presets_dir)})
        return 0
    if a.name not in avail:
        return _fail(f"Không tìm thấy preset {a.name!r}; các preset hợp lệ: {', '.join(avail)}")
    if a.duration is not None and float(a.duration) <= 0:
        return _fail("duration phải > 0")
    src_file = presets_dir / f"{a.name}.json"
    spec = json.loads(src_file.read_text(encoding="utf-8"))
    if a.duration is not None:
        spec["duration"] = float(a.duration)
    if a.out:
        out_p = Path(a.out).resolve()
        out_p.parent.mkdir(parents=True, exist_ok=True)
        bg = spec.get("background")
        if isinstance(bg, dict) and bg.get("image") and not a.background:
            bg["image"] = _rebase_image_path(str(bg["image"]), src_file.parent, out_p.parent)
        for layer in spec.get("layers") or []:
            if isinstance(layer, dict) and layer.get("image"):
                layer["image"] = _rebase_image_path(str(layer["image"]), src_file.parent, out_p.parent)
        if a.background:
            spec.setdefault("background", {})["image"] = a.background
        out_p.write_text(json.dumps(spec, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
        _emit({"ok": True, "preset": a.name, "output": str(out_p)})
    else:
        if a.background:
            spec.setdefault("background", {})["image"] = a.background
        _emit({"ok": True, "preset": a.name, "spec": spec})
    return 0


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(prog="izumi_blender", description=__doc__.splitlines()[0])
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("check", help="phiên bản Blender, engine, add-on VRM, GPU").set_defaults(fn=cmd_check)
    s = sub.add_parser("install", help="giải nén Blender portable, cài add-on VRM")
    s.add_argument("--zip", required=True)
    s.add_argument("--vrm")
    s.set_defaults(fn=cmd_install)
    s = sub.add_parser("shot", help="dựng một shot 2.5D từ spec JSON")
    s.add_argument("--spec", required=True)
    s.add_argument("--out", required=True)
    s.add_argument("--still", type=float)
    s.add_argument("--timeout", type=float, default=3600)
    s.set_defaults(fn=cmd_shot)
    s = sub.add_parser("preset", help="liệt kê hoặc khởi tạo shot JSON từ thư viện preset chuẩn")
    s.add_argument("name", nargs="?", help="tên preset (bỏ trống hoặc --list để xem danh sách)")
    s.add_argument("--list", action="store_true", help="liệt kê các preset sẵn có")
    s.add_argument("--out", help="ghi file spec JSON ra đường dẫn đích (vd: lessons/<ten>/blender_shots/s1.json)")
    s.add_argument("--duration", type=float, help="ghi đè thời lượng shot (giây)")
    s.add_argument("--background", help="ghi đè đường dẫn ảnh nền")
    s.set_defaults(fn=cmd_preset)
    a = p.parse_args(argv)
    return a.fn(a)


if __name__ == "__main__":
    sys.exit(main())
