"""Dựng và chuyển máy: junction giữa các thư mục, dữ liệu ngoài git, khóa bí mật, `izumi setup`.

Gộp từ hub cũ `LINE_OPEN/hub` (ecosystem.toml: [[links]], [[data]], [[secrets]], `hub setup`) vào Izumi.
Mọi đường dẫn khai báo bằng biến, nên cùng một danh sách chạy được với bố cục repo gộp lẫn repo riêng lẻ:

    {repo:<khóa>}   thư mục repo trong registry (ví dụ {repo:imeji} = services/imeji hoặc D:\\AI\\IMEJI)
    {studio} {workspace} {home} {appdata} {localappdata}

`izumi.json` có thể thay cả danh sách bằng khóa `links`, `data`, `secrets` (cùng dạng với mặc định dưới đây).
Mục có `layout` ("mono" hoặc "workspace") chỉ áp dụng cho bố cục đó.
Không bao giờ xóa hay ghi đè dữ liệu: chỉ tạo junction mới, hoặc gỡ junction trỏ sai (đích giữ nguyên).
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
from pathlib import Path
from typing import Any

from .registry import IS_WINDOWS, Registry

_PUB = "{repo:opencut}/apps/intro/public"
_CHAR = "{repo:imeji}/assets/characters"

DEFAULT_LINKS: list[dict[str, Any]] = [
    {"link": f"{_PUB}/izumi-vn", "target": f"{_CHAR}/izumi/outfits"},
    {"link": f"{_PUB}/izumi-thumbs", "target": f"{_CHAR}/izumi/thumbnails", "optional": True},
    {"link": f"{_PUB}/fumi-vn", "target": f"{_CHAR}/fumi/outfits"},
    {"link": f"{_PUB}/hana-vn", "target": f"{_CHAR}/hana/outfits"},
    {"link": f"{_PUB}/hana-thumbs", "target": f"{_CHAR}/hana/thumbnails", "optional": True},
    {"link": f"{_PUB}/izumi-layers", "target": f"{_CHAR}/izumi/layers"},
    {"link": f"{_PUB}/scenes", "target": "{repo:imeji}/assets/scenes"},
    {"link": f"{_PUB}/video", "target": "{repo:opencut}/assets/video"},
    {"link": f"{_PUB}/avatars/chibi-dialogue", "target": "{repo:imeji}/assets/illustrations/chibi_dialogue_v1"},
    {"link": f"{_PUB}/avatars/fumi", "target": f"{_CHAR}/fumi/chibi"},
    {"link": f"{_PUB}/avatars/hana", "target": f"{_CHAR}/hana/chibi"},
    {"link": f"{_PUB}/cast/fumi", "target": f"{_CHAR}/fumi/outfits"},
    {"link": f"{_PUB}/cast/hana", "target": f"{_CHAR}/hana/outfits"},
    {"link": f"{_PUB}/illustrations", "target": "{repo:imeji}/assets/illustrations"},
    # Ảnh và âm thanh do imeji v2 sinh (2b_gen_assets.py, scripts/imeji_v2.py).
    {"link": f"{_PUB}/imeji-images", "target": "{repo:imeji}/assets/images"},
    {"link": f"{_PUB}/imeji-audio", "target": "{repo:imeji}/assets/audio"},
    # Chỉ cho repo OpenCut riêng lẻ. Repo gộp dùng bun workspace (P1): node_modules/line_cut do `bun install` tạo.
    {"link": "{repo:opencut}/apps/intro/node_modules/line_cut", "target": "{repo:line_cut}", "layout": "workspace"},
    # Code đã tự lùi về IMEJI_BG_DIR nên không bắt buộc.
    {"link": f"{_PUB}/backgrounds", "target": "{repo:imeji}/raw/google_flow/background", "optional": True},
    # Nguồn skill hợp nhất: Antigravity/Izumi (.agents/skills) dùng chung nguồn chuẩn với Claude (.claude/skills).
    {"link": "{repo:opencut}/.agents/skills", "target": "{repo:opencut}/.claude/skills"},
]

DEFAULT_DATA: list[dict[str, Any]] = [
    {"name": "IMEJI database", "path": "{repo:imeji}/imeji.db"},
    {"name": "IMEJI assets (nhân vật, cảnh; ảnh nằm ngoài git)", "path": "{repo:imeji}/assets"},
    {"name": "IMEJI bối cảnh Google Flow", "path": "{repo:imeji}/raw/google_flow/background"},
    {"name": "IMEJI model sinh ảnh/nhạc", "path": "{repo:imeji}/models", "note": "tải lại được, không bắt buộc chép"},
    {"name": "IMEJI .env (khóa API)", "path": "{repo:imeji}/.env"},
    {"name": "IMEJI v2 sd.cpp (Vulkan)", "path": "{repo:imeji}/tools/sd_cpp"},
    {"name": "IMEJI v2 acestep.cpp (Vulkan)", "path": "{repo:imeji}/tools/acestep_cpp"},
    {"name": "IMEJI Real-ESRGAN (promo/upscale.py)", "path": "{repo:imeji}/tools/realesrgan",
     "note": "chứa realesrgan-ncnn-vulkan.exe; tùy chọn nếu không dùng promo/upscale.py"},
    {"name": "OpenCut lessons (bài, render)", "path": "{repo:opencut}/lessons"},
    {"name": "OpenCut workspace (DB lesson_jobs)", "path": "{repo:opencut}/workspace"},
    {"name": "OpenCut cache cảnh", "path": "{repo:opencut}/cache"},
    {"name": "OpenCut whisper (QC)", "path": "{repo:opencut}/.cache/whisper", "note": "tải lại được"},
    {"name": "OpenCut style clones", "path": "{repo:opencut}/.cache/style_clones"},
    {"name": "OpenCut FFmpeg ghim (build Rust)", "path": "{repo:opencut}/.cache/media",
     "note": "tải lại được bằng moon run media:setup"},
    {"name": "textts bài đã xuất", "path": "{repo:textts}/output"},
    {"name": "textts ngân hàng giọng", "path": "{appdata}/textts-gui/voice-bank.json"},
    {"name": "textts thư viện âm thanh", "path": "{appdata}/textts-gui/sound-library"},
    {"name": "AivisSpeech engine + model giọng", "path": "{appdata}/textts-gui/aivis"},
    {"name": "OpenCut video assets", "path": "{repo:opencut}/assets/video"},
    {"name": "OpenCut BGM chính thức (Google Lyria)", "path": "{repo:opencut}/assets/audio/bgm"},
    {"name": "OpenCut OAuth YouTube", "path": "{repo:opencut}/.cache/youtube"},
]

# Chỉ kiểm tra khóa có giá trị hay không; không bao giờ đọc ra ngoài hay in giá trị.
DEFAULT_SECRETS: list[dict[str, Any]] = [
    {"file": "{repo:imeji}/.env", "keys": ["GEMINI_API_KEY"], "why": "imeji sinh ảnh bằng Gemini"},
]

_VAR = re.compile(r"\{([a-z_]+)(?::([A-Za-z0-9_\-]+))?\}")


def _list(reg: Registry, key: str, default: list[dict]) -> list[dict]:
    val = reg.config.get(key)
    return list(val) if isinstance(val, list) else default


def resolve(reg: Registry, template: str) -> Path | None:
    """Thay biến trong đường dẫn. Trả None nếu thiếu repo hay biến môi trường (mục đó bị bỏ qua)."""
    missing = False

    def sub(m: re.Match) -> str:
        nonlocal missing
        name, arg = m.group(1), m.group(2)
        if name == "repo":
            repo = reg.repos.get(arg or "")
            if repo is None or repo.path is None:
                missing = True
                return ""
            return str(repo.path)
        val = {
            "studio": str(reg.studio),
            "workspace": str(reg.workspace),
            "home": str(Path.home()),
            "appdata": os.environ.get("APPDATA", ""),
            "localappdata": os.environ.get("LOCALAPPDATA", ""),
        }.get(name)
        if not val:
            missing = True
            return ""
        return val

    out = _VAR.sub(sub, template)
    return None if missing else Path(out)


def _norm(p: str | Path) -> str:
    s = str(p)
    for pre in ("\\\\?\\", "\\??\\"):
        if s.startswith(pre):
            s = s[len(pre):]
    return os.path.normcase(os.path.normpath(s))


def link_target(p: Path) -> str | None:
    """Đích của junction/symlink, None nếu `p` không phải liên kết."""
    try:
        return os.readlink(p)
    except (OSError, ValueError):
        return None


def _short(reg: Registry, p: Path) -> str:
    for base in (reg.studio, reg.workspace):
        try:
            return str(p.relative_to(base)).replace("\\", "/")
        except ValueError:
            continue
    return str(p)


# ---------------------------------------------------------------- links
def link_status(reg: Registry) -> list[dict]:
    """Trạng thái từng junction: ok | missing | wrong | real_dir | no_target | unresolved."""
    rows = []
    layout = "mono" if reg.mono else "workspace"
    for spec in _list(reg, "links", DEFAULT_LINKS):
        if spec.get("layout", layout) != layout:
            continue
        link, target = resolve(reg, spec["link"]), resolve(reg, spec["target"])
        row = {"link": str(link) if link else spec["link"], "target": str(target) if target else spec["target"],
               "name": _short(reg, link) if link else spec["link"], "optional": bool(spec.get("optional"))}
        if link is None or target is None:
            row.update(state="unresolved", detail="thiếu repo trong registry")
        elif not target.exists():
            row.update(state="no_target", detail=f"đích chưa có: {target}")
        else:
            cur = link_target(link)
            if cur is None and not link.exists():
                row.update(state="missing", detail="chưa tạo")
            elif cur is None:
                row.update(state="real_dir", detail="là thư mục thật, không phải junction (không tự sửa)")
            elif _norm(cur) != _norm(target):
                row.update(state="wrong", detail=f"trỏ sai: {cur}")
            else:
                row.update(state="ok", detail=f"→ {_short(reg, target)}")
        rows.append(row)
    return rows


def _make_link(link: Path, target: Path) -> tuple[bool, str]:
    link.parent.mkdir(parents=True, exist_ok=True)
    if IS_WINDOWS:
        done = subprocess.run(["cmd", "/c", "mklink", "/J", str(link), str(target)],
                              capture_output=True, text=True, encoding="utf-8", errors="replace")
        return done.returncode == 0, (done.stdout or done.stderr).strip()
    try:
        os.symlink(target, link, target_is_directory=True)
        return True, ""
    except OSError as e:
        return False, str(e)


def _remove_link(link: Path) -> None:
    """Gỡ đúng junction/symlink. Trên Windows rmdir gỡ junction mà không đụng thư mục đích."""
    if IS_WINDOWS:
        os.rmdir(link)
    else:
        os.unlink(link)


def make_links(reg: Registry, *, include_optional: bool = False, dry_run: bool = False) -> list[dict]:
    out = []
    for row in link_status(reg):
        name, state = row["name"], row["state"]
        if state == "ok":
            out.append({"name": name, "action": "giữ", "ok": True, "detail": row["detail"]})
            continue
        if row["optional"] and not include_optional:
            out.append({"name": name, "action": "bỏ qua", "ok": True, "detail": "tùy chọn (dùng --all)"})
            continue
        if state in ("unresolved", "no_target", "real_dir"):
            hint = {"no_target": " → chép dữ liệu (xem `izumi data`) rồi chạy lại"}.get(state, "")
            out.append({"name": name, "action": "bỏ qua", "ok": state != "unresolved" and row["optional"],
                        "detail": row["detail"] + hint})
            continue
        link, target = Path(row["link"]), Path(row["target"])
        if dry_run:
            out.append({"name": name, "action": "sẽ tạo" if state == "missing" else "sẽ sửa", "ok": True,
                        "detail": f"→ {target}"})
            continue
        if state == "wrong":
            _remove_link(link)
        ok, msg = _make_link(link, target)
        out.append({"name": name, "action": "tạo" if state == "missing" else "sửa", "ok": ok,
                    "detail": f"→ {_short(reg, target)}" if ok else msg})
    return out


# ---------------------------------------------------------------- data
def data_report(reg: Registry, *, sizes: bool = True) -> list[dict]:
    from .capacity import dir_size

    rows = []
    for spec in _list(reg, "data", DEFAULT_DATA):
        p = resolve(reg, spec["path"])
        row: dict[str, Any] = {"name": spec["name"], "path": str(p) if p else spec["path"],
                               "note": spec.get("note", ""), "exists": bool(p and p.exists()),
                               "bytes": None, "approx": False}
        if p and p.exists() and sizes:
            if p.is_file():
                row["bytes"] = p.stat().st_size
            else:
                row["bytes"], _, row["approx"] = dir_size(p)
        rows.append(row)
    return rows


def seed_data(reg: Registry, source_workspace: Path, *, include_optional: bool = False,
              dry_run: bool = False, move: bool = False) -> list[dict]:
    """Chép (hoặc dời, `move`) dữ liệu ngoài git từ bố cục repo riêng lẻ cũ (ví dụ D:\\AI\\IMEJI) sang repo gộp.

    Mục có `note` (như model tải lại được) chỉ xử lý khi `include_optional`. Không bao giờ ghi đè: file đã có ở đích thì
    giữ nguyên (khi dời, bản ở nguồn cũng giữ nguyên). Dời cả thư mục khi đích chưa có (đổi tên, tức thì nếu cùng ổ).
    Chỉ ghi vào thư mục con của repo gộp, không đụng %APPDATA% hay repo còn riêng. Dời cần tắt dịch vụ đang dùng file.
    """
    from .registry import DEFAULT_REPOS, Registry as _Reg

    # Bố cục cũ: repo mặc định tìm lại trong source_workspace; repo tự khai báo (như qbank_prod) giữ nguyên.
    extra = {k: v for k, v in (reg.config.get("repos") or {}).items() if k not in DEFAULT_REPOS}
    old = _Reg({**reg.config, "layout": "workspace", "workspace": str(source_workspace), "repos": extra},
               hub_root=reg.hub_root)
    old_paths = {row["name"]: row for row in data_report(old, sizes=False)}
    out = []
    for row in data_report(reg, sizes=False):
        name, dst = row["name"], Path(row["path"])
        src_row = old_paths.get(name)
        src = Path(src_row["path"]) if src_row else None
        if not reg.mono or not _inside(dst, reg.studio):
            continue
        if row["note"] and not include_optional:
            out.append({"name": name, "action": "bỏ qua", "ok": True, "detail": f"{row['note']} (dùng --all)"})
            continue
        if src is None or not src.exists():
            out.append({"name": name, "action": "bỏ qua", "ok": True, "detail": f"nguồn không có: {src}"})
            continue
        if _norm(src) == _norm(dst):
            continue
        if move and not dst.exists():
            if not dry_run:
                dst.parent.mkdir(parents=True, exist_ok=True)
                shutil.move(str(src), str(dst))
            out.append({"name": name, "action": "sẽ dời" if dry_run else "dời", "ok": True,
                        "detail": f"cả mục · {src} → {_short(reg, dst)}"})
            continue
        copied = skipped = replaced = 0
        pairs = [(src, dst)] if src.is_file() else [
            (Path(root) / f, dst / Path(root).relative_to(src) / f)
            for root, _dirs, files in os.walk(src) for f in files]
        tracked = _git_tracked(reg.studio, dst) if dst.exists() else set()
        for s, d in pairs:
            if d.exists() and _norm(d) in tracked:  # file trong git của repo gộp: git là nguồn, không đụng
                skipped += 1
                continue
            if d.exists():
                if not move or _same_file(s, d):
                    skipped += 1
                    continue
                # Dời khi chuyển hẳn: repo cũ là bản đang chạy nên mới hơn (DB, cache...). Giữ bản ở đích thành .izumi-old.
                replaced += 1
                if not dry_run:
                    old_copy = d.with_name(d.name + ".izumi-old")
                    if old_copy.exists():
                        old_copy.unlink()
                    d.rename(old_copy)
            copied += 1
            if not dry_run:
                d.parent.mkdir(parents=True, exist_ok=True)
                (shutil.move if move else shutil.copy2)(str(s), str(d))
        verb = ("sẽ dời" if dry_run else "dời") if move else ("sẽ chép" if dry_run else "chép")
        extra = f", {replaced} file thay bản cũ (giữ .izumi-old)" if replaced else ""
        out.append({"name": name, "action": verb, "ok": True,
                    "detail": f"{copied} file mới{extra}, {skipped} file giống hệt/đã có · {src} → {_short(reg, dst)}"})
    return out


def _git_tracked(repo: Path, under: Path) -> set[str]:
    """Đường dẫn (đã chuẩn hóa) của file git đang theo dõi dưới `under`; rỗng nếu không có git."""
    if not shutil.which("git"):
        return set()
    done = subprocess.run(["git", "-C", str(repo), "ls-files", "-z", "--", str(under)], capture_output=True)
    if done.returncode != 0:
        return set()
    return {_norm(repo / p.decode("utf-8", "surrogateescape")) for p in done.stdout.split(b"\0") if p}


def _same_file(a: Path, b: Path) -> bool:
    try:
        sa, sb = a.stat(), b.stat()
    except OSError:
        return False
    if sa.st_size != sb.st_size:
        return False
    with open(a, "rb") as fa, open(b, "rb") as fb:
        while True:
            x, y = fa.read(1 << 20), fb.read(1 << 20)
            if x != y:
                return False
            if not x:
                return True


def _inside(p: Path, base: Path) -> bool:
    try:
        p.resolve().relative_to(base.resolve())
        return True
    except ValueError:
        return False


def human(n: int | None) -> str:
    if n is None:
        return "-"
    f = float(n)
    for unit in ("B", "KB", "MB", "GB"):
        if f < 1024:
            return f"{f:.0f} {unit}" if unit == "B" else f"{f:.1f} {unit}"
        f /= 1024
    return f"{f:.1f} TB"


# ---------------------------------------------------------------- secrets
def _env_file_keys(path: Path) -> dict[str, bool]:
    """Khóa nào có giá trị khác rỗng trong file .env (không giữ lại giá trị)."""
    out: dict[str, bool] = {}
    for line in path.read_text(encoding="utf-8", errors="replace").splitlines():
        s = line.strip()
        if not s or s.startswith("#") or "=" not in s:
            continue
        k, v = s.split("=", 1)
        k = k.removeprefix("export ").strip()
        out[k] = bool(v.strip().strip("'\""))
    return out


def secret_status(reg: Registry) -> list[dict]:
    rows = []
    for spec in _list(reg, "secrets", DEFAULT_SECRETS):
        f = resolve(reg, spec["file"])
        have = _env_file_keys(f) if f and f.is_file() else {}
        for key in spec.get("keys", []):
            if f is None:
                state = "unresolved"
            elif not f.is_file():
                state = "no_file"
            else:
                state = "ok" if have.get(key) else "empty"
            rows.append({"key": key, "file": str(f) if f else spec["file"], "state": state,
                         "why": spec.get("why", "")})
    return rows


# ---------------------------------------------------------------- setup
def _fill(cmd: str, reg: Registry, path: Path) -> str:
    venv_py = path / ".venv" / ("Scripts/python.exe" if IS_WINDOWS else "bin/python")
    return cmd.replace("{python}", f'"{reg.python}"').replace("{venv_python}", f'"{venv_py}"')


_UNSAFE_SHELL_TOKENS = ("&&", "||", ";", "|", ">", "<", "`", "$(")
_SAFE_INSTALL_BINS = {"uv", "pip", "pip3", "python", "python3", "py", "bun", "npm", "cargo", "winget"}


def _run_install_cmd(cmd: str, cwd: Path) -> subprocess.CompletedProcess:
    """Chạy lệnh cài đặt `repo.install` an toàn: chặn metacharacter và ưu tiên `shell=False`."""
    import shlex

    text = (cmd or "").strip()
    if not text or any(tok in text for tok in _UNSAFE_SHELL_TOKENS):
        raise ValueError(f"Lệnh install không hợp lệ hoặc chứa ký tự shell nguy hiểm: {cmd!r}")
    parts = shlex.split(text, posix=not IS_WINDOWS)
    if not parts:
        raise ValueError("Lệnh install rỗng")
    parts[0] = parts[0].strip('"').strip("'")
    head = Path(parts[0]).stem.lower()
    if head not in _SAFE_INSTALL_BINS and not Path(parts[0]).is_file():
        raise ValueError(f"Chương trình install không nằm trong allowlist: {parts[0]!r}")
    exe = shutil.which(parts[0])
    if exe:
        parts[0] = exe
        return subprocess.run(parts, cwd=cwd)
    if IS_WINDOWS:
        # Fallback trên Windows nếu là lệnh nội bộ cần resolve qua PATH/PATHEXT
        return subprocess.run(text, cwd=cwd, shell=True)
    return subprocess.run(parts, cwd=cwd)


def setup(reg: Registry, *, deps: bool = False, include_optional: bool = False, dry_run: bool = False) -> list[dict]:
    """Clone repo còn thiếu (có url), cài thư viện nếu `deps`, rồi tạo junction. Không cài công cụ hệ thống."""
    out: list[dict] = []
    for repo in reg.repos.values():
        path = repo.path
        if path is None:
            if not repo.url:
                out.append({"name": f"repo {repo.key}", "action": "bỏ qua", "ok": False, "detail": "thiếu, không có url"})
                continue
            path = reg.workspace / repo.key
            if dry_run:
                out.append({"name": f"repo {repo.key}", "action": "sẽ clone", "ok": True, "detail": f"{repo.url} → {path}"})
                continue
            if not shutil.which("git"):
                out.append({"name": f"repo {repo.key}", "action": "clone", "ok": False, "detail": "chưa cài git"})
                continue
            done = subprocess.run(["git", "clone", repo.url, str(path)], capture_output=True, text=True,
                                  encoding="utf-8", errors="replace")
            ok = done.returncode == 0
            out.append({"name": f"repo {repo.key}", "action": "clone", "ok": ok,
                        "detail": str(path) if ok else (done.stderr or "").strip()[-300:]})
            if not ok:
                continue
            repo.path = path
        if deps and repo.install:
            for cmd in repo.install:
                full = _fill(cmd, reg, path)
                if dry_run:
                    out.append({"name": f"deps {repo.key}", "action": "sẽ chạy", "ok": True, "detail": full})
                    continue
                done = _run_install_cmd(full, cwd=path)
                out.append({"name": f"deps {repo.key}", "action": "chạy", "ok": done.returncode == 0, "detail": full})
                if done.returncode != 0:
                    break
    out += [{**r, "name": f"link {r['name']}"} for r in
            make_links(reg, include_optional=include_optional, dry_run=dry_run)]
    return out


def project_mcp_json(reg: Registry, *, profile: str = "full") -> dict:
    """`.mcp.json` dạng Claude Code: server `izumi` (MCP gateway) thay cho từng server qbank/textts/imeji/opencut,
    thêm `qwen-local` nếu repo có `tools/qwen_mcp_server.py`.

    Đường dẫn tuyệt đối theo máy này, nên file sinh ra không vào git (`.gitignore` ở gốc repo gộp).
    """
    reg.mcp_profile(profile)  # báo lỗi sớm nếu tên hồ sơ sai
    args = ["-m", "izumi", "mcp"] + ([] if profile == "full" else ["--profile", profile])
    env = {"PYTHONPATH": str(reg.hub_root), "PYTHONUTF8": "1"}
    cfg = os.environ.get("IZUMI_CONFIG")
    if cfg:
        env["IZUMI_CONFIG"] = cfg
    servers = {"izumi": {"command": reg.python, "args": args, "env": env}}
    qwen = reg.studio / "tools" / "qwen_mcp_server.py"  # trợ lý cục bộ (Ollama), không thuộc gateway
    if qwen.is_file():
        servers["qwen-local"] = {"command": reg.python, "args": [str(qwen)], "env": {"PYTHONUTF8": "1"}}
    return {"mcpServers": servers}


def env_vars(reg: Registry) -> dict[str, str]:
    """Biến môi trường dùng chung (cùng bộ mà izumi truyền cho mọi dịch vụ con)."""
    env = dict(reg.shared_env())
    env.update(reg.service_urls())
    env["PYTHONUTF8"] = "1"
    return env
