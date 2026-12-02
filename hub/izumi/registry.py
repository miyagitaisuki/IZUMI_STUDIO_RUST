"""Sổ đăng ký dịch vụ (service registry) của hệ sinh thái OpenCut IMEJI.

Giống `catalog-info.yaml` của Backstage hay `compose.yaml` của Docker Compose: mỗi dịch vụ khai báo
repo nằm đâu, chạy bằng lệnh gì, nghe ở cổng nào, kiểm tra sức khỏe ở đường dẫn nào, phụ thuộc ai và
MCP server của nó khởi động ra sao. Mặc định đã có sẵn cho cả hệ sinh thái; `izumi.json` chỉ cần ghi
phần khác với mặc định (đường dẫn repo trên máy, cổng, python riêng...).
"""
from __future__ import annotations

import copy
import fnmatch
import json
import os
import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

HUB_ROOT = Path(__file__).resolve().parent.parent
IS_WINDOWS = os.name == "nt"
EXE = ".exe" if IS_WINDOWS else ""

# Bố cục repo gộp izumi-studio: hub nằm ở <studio>/hub, các repo cũ thành thư mục con.
# `layout` trong izumi.json: "auto" (mặc định: dùng bố cục gộp nếu thấy), "mono", hoặc "workspace"
# (tìm repo riêng lẻ trong thư mục workspace như D:\AI\OPENCUT, dùng trước ngày cutover).
MONO_PATHS: dict[str, str] = {
    "opencut": "apps/opencut",
    "line_cut": "packages/line_cut",
    "imeji": "services/imeji",
    "textts": "services/textts",
    "izumi_blender": "packages/izumi_blender",
}
STUDIO_REPO = "studio"  # khóa repo của chính repo gộp (một git cho mọi thư mục con)
BUN_WORKSPACE_REPOS = ("opencut", "line_cut")  # thành viên bun workspace ở gốc repo gộp (package.json)


def is_mono(studio: Path) -> bool:
    return all((studio / rel).is_dir() for rel in MONO_PATHS.values())

# Các repo của hệ sinh thái. `candidates` là tên thư mục hay gặp (tìm không phân biệt hoa thường)
# trong thư mục workspace, ví dụ D:\AI\OPENCUT, D:\AI\IMEJI.
DEFAULT_REPOS: dict[str, dict[str, Any]] = {
    "opencut": {
        "title": "OpenCut IMEJI (xưởng video)",
        "candidates": ["OpenCut", "Opencut", "OpenCut_IMEJI", "opencut-imeji"],
        "url": "https://github.com/miyagitaisuki/Opencut",
        # .venv Python 3.12 + faster-whisper (QC phát âm, mốc từng từ ở stage scenes) từ uv.lock: tái lập được.
        "install": ["uv sync --python 3.12 --extra all", "bun install --cwd apps/intro"],
    },
    "imeji": {
        "title": "imeji (kho tài sản hình ảnh, Izumi)",
        "candidates": ["imeji"],
        "url": "https://github.com/miyagitaisuki/imeji",
        "install": ["{python} -m pip install -e ."],
    },
    "textts": {
        "title": "textts (giọng đọc, SRT, timeline)",
        "candidates": ["textts", "ttts/textts"],
        "url": "https://github.com/miyagitaisuki/textts",
        "install": ["{python} -m venv .venv", "{venv_python} -m pip install -r requirements.txt"],
    },
    "line_cut": {
        "title": "line_cut (nét vẽ tay)",
        "candidates": ["line_cut", "line-cut", "linecut", "LINE_OPEN/line_cut"],
        "url": "https://github.com/miyagitaisuki/line_cut",
        "install": ["npm install"],
    },
    # Dự án mở rộng Blender (docs/BLENDER-MO-RONG.md): script headless, chỉ thư viện chuẩn ngoài Blender.
    "izumi_blender": {
        "title": "izumi_blender (Blender headless, dự án mở rộng)",
        "candidates": ["izumi_blender"],
    },
}

# Biến đường dẫn dùng chung mà code các dịch vụ đọc (có giá trị dự phòng D:\AI\... trong code). Izumi cấp theo bố
# cục đang dùng, nên chuyển sang repo gộp không phải sửa code. Mục có `if_exists` chỉ cấp khi đường dẫn có thật.
DEFAULT_SHARED_ENV: dict[str, dict[str, Any]] = {
    "IMEJI_ROOT": {"path": "{repo:imeji}"},
    "IMEJI_BASE_DIR": {"path": "{repo:imeji}"},
    "IMEJI_BG_DIR": {"path": "{repo:imeji}/raw/google_flow/background"},
    "IMEJI_EXE": {"path": "{repo:imeji}/dist/imeji.exe", "if_exists": True},
    "TEXTTS_OUTPUT_DIR": {"path": "{repo:textts}/output"},
}

# Công cụ có tên chứa các mẫu này không bao giờ được MCP gateway chuyển tiếp: đăng video luôn cần người
# duyệt (quy ước của OpenCut IMEJI: agent chỉ submit, xem trạng thái, không tự đăng).
DEFAULT_MCP_DENY = ["*publish*", "*upload*"]

# Hồ sơ MCP: mỗi loại việc chỉ nạp nhóm công cụ cần (như thực đơn theo bữa). Công cụ của hub (izumi_*) luôn có.
# `services`: dịch vụ được nạp ("*" = tất cả). `allow`: theo dịch vụ, chỉ giữ công cụ khớp mẫu (tên gốc hoặc tên
# đã bỏ tiền tố). Mẫu chặn `mcp.deny` vẫn áp dụng trên mọi hồ sơ.
DEFAULT_MCP_PROFILES: dict[str, dict[str, Any]] = {
    "full": {"description": "Mọi công cụ của mọi dịch vụ", "services": "*"},
    "video": {
        "description": "Làm video bài giảng: OpenCut, giọng textts, tài sản IMEJI; bỏ việc quản trị (xóa, đề thi, "
                       "sinh ảnh Gemini tốn tiền, điều khiển SD)",
        "services": ["opencut", "textts", "imeji", "imeji_v2"],
        "allow": {
            "textts": ["generate_*", "preview_script", "check_audio", "assemble", "get_speakers", "voice_bank",
                       "sounds*", "characters", "levels", "get_readings", "add_reading", "list_outputs", "get_output"],
            "imeji": ["search_assets", "resolve_asset", "get_asset_file", "izumi_*", "compose_izumi",
                      "validate_izumi_layers", "budget_status", "import_flow_scene"],
            "imeji_v2": ["generate_*", "get_*", "list_audio", "system_health", "system_unload"],
        },
    },
    "voice": {"description": "Giọng đọc và bài nghe: textts", "services": ["textts"]},
    "assets": {"description": "Tài sản hình ảnh và âm thanh: imeji, imeji v2", "services": ["imeji", "imeji_v2"]},
    "ops": {"description": "Vận hành: chỉ công cụ của hub (trạng thái, việc chờ người, sức chứa, log)", "services": []},
}

# kind:
#   daemon   - izumi bật/tắt được, có cổng HTTP và health check
#   external - chạy ngoài izumi (app desktop), izumi chỉ kiểm tra sức khỏe
#   tool     - không có tiến trình nền (CLI), có thể có MCP server
DEFAULT_SERVICES: dict[str, dict[str, Any]] = {
    "aivis": {
        "title": "AivisSpeech Engine",
        "kind": "daemon",
        "command": ["{aivis_bin}", "--host", "{host}", "--port", "{port}"],
        "port": 10101,
        "health": "/version",
        "url_env": "AIVIS_URL",
        "start_timeout": 90,
        "description": "Engine giọng đọc (app desktop AivisSpeech). textts gọi engine này để tổng hợp giọng.",
    },
    # QBank là app độc lập, không thuộc Izumi (2026-11-25): izumi không bật/tắt, cài hay kiểm nó; chỉ cấp
    # QBANK_URL cho bài làm từ câu hỏi QBank (lesson_jobs, opencut_ptc.py) nếu QBank đang chạy.
    "qbank": {
        "title": "QBank (app ngoài)",
        "kind": "external",
        "port": 8765,
        "health": "/api/version",
        "url_env": "QBANK_URL",
        "description": "App độc lập (không thuộc Izumi). Nguồn câu hỏi tùy chọn cho bài giảng: bật QBank riêng khi cần.",
    },
    "textts": {
        "title": "textts API",
        "kind": "daemon",
        "repo": "textts",
        "command": ["{python}", "server.py", "--host", "{host}", "--port", "{port}"],
        "port": 8000,
        "health": "/api/v1/health",
        "url_env": "TEXTTS_URL",
        "depends_on": ["aivis"],
        "description": "Kịch bản -> giọng đọc, SRT, timeline, kiểm tra cách đọc.",
        "data_dirs": {"cache": "cache", "output": "output"},
        "commands": {"openapi": "/openapi.json", "exclude": ["health_check"]},
        "mcp": {
            "command": ["{python}", "ai_tools/mcp_server.py"],
            "env": {"TEXTTS_NO_AUTOSTART": "1", "TEXTTS_API_URL": "{url}"},
        },
    },
    "imeji": {
        "title": "imeji API (v1 — đã đóng)",
        "kind": "daemon",
        "repo": "imeji",
        "enabled": False,
        "command": ["{python}", "-m", "imeji.cli", "serve", "--host", "{host}", "--port", "{port}"],
        "port": 8001,
        "health": "/health",
        "url_env": "IMEJI_URL",
        "description": "[DEPRECATED — đã đóng v1, dùng imeji_v2 :8002] Tài sản hình ảnh dùng chung cũ.",
        "data_dirs": {"assets": "assets", "raw": "raw"},
        "group": "imeji",
        "commands": {"openapi": "/openapi.json", "strip": ["api_"], "exclude": ["health", "web_ui"]},
    },
    "imeji_v2": {
        "title": "imeji v2 Asset Engine",
        "kind": "daemon",
        "repo": "imeji",
        "command": ["{python}", "-m", "uvicorn", "imeji.v2.api.app:app", "--host", "{host}", "--port", "{port}", "--workers", "1"],
        "port": 8002,
        "health": "/system/health",
        "url_env": "IMEJI_V2_URL",
        "env": {"WEB_CONCURRENCY": "1"},
        "group": "imeji",
        "start_timeout": 45,
        "description": "Sinh ảnh local (SD) và âm thanh/nhạc nền/SFX (audio) cho OpenCut.",
        "commands": {"openapi": "/openapi.json", "exclude": ["health", "*web_ui"]},
        "mcp": {
            "command": ["{python}", "-m", "imeji.mcp_server"],
            "env": {"IMEJI_V2_URL": "{url}"},
        },
    },
    "lesson_jobs": {
        "title": "OpenCut Lesson Jobs",
        "kind": "daemon",
        "repo": "opencut",
        "command": ["{python}", "scripts/lesson_jobs.py", "serve", "--port", "{port}"],
        "port": 8790,
        "health": "/health",
        "url_env": "LESSON_JOBS_URL",
        "depends_on": ["textts", "imeji_v2"],
        "start_timeout": 45,
        "description": "Hàng đợi dựng video: textts -> cảnh -> render -> mix -> QC -> chờ người duyệt đăng.",
        "links": {"Dashboard": "/dashboard"},
        "data_dirs": {"lessons": "lessons"},
    },
    "opencut": {
        "title": "OpenCut CLI",
        "kind": "tool",
        "repo": "opencut",
        "binary": "{opencut_bin}",
        "description": "CLI Rust `opencut` (probe, render, check...) và MCP server của xưởng video.",
        "mcp": {"command": ["{opencut_bin}", "mcp"]},
        "commands": {"mcp": True, "cli": "izumi.commands.json"},
    },
    "line_cut": {
        "title": "line_cut",
        "kind": "tool",
        "repo": "line_cut",
        "description": "Nét vẽ tay (chữ, kanji, đánh dấu) xuất video alpha cho OpenCut.",
    },
    # Blender portable ở <studio>/data/tools/blender (cài: `python packages/izumi_blender/cli.py install`).
    # Không cổng, không cửa sổ: hub gọi qua danh mục lệnh (CLI manifest).
    "blender": {
        "title": "Blender (headless)",
        "kind": "tool",
        "repo": "izumi_blender",
        "binary": "{blender_bin}",
        "description": "Dựng shot 2.5D/3D bằng Blender chạy nền (EEVEE), xuất video hoặc chuỗi PNG cho Remotion ghép.",
        "env": {"BLENDER_BIN": "{blender_bin}"},
        "commands": {"cli": "izumi.commands.json"},
    },
}


class RegistryError(Exception):
    pass


@dataclass
class Service:
    name: str
    title: str
    kind: str = "daemon"
    repo: str | None = None
    cwd: str = ""
    command: list[str] = field(default_factory=list)
    host: str = "127.0.0.1"
    port: int | None = None
    health: str | None = None
    url_env: str | None = None
    depends_on: list[str] = field(default_factory=list)
    env: dict[str, str] = field(default_factory=dict)
    mcp: dict[str, Any] | None = None
    python: str | None = None
    binary: str | None = None
    start_timeout: float = 30.0
    description: str = ""
    links: dict[str, str] = field(default_factory=dict)
    data_dirs: dict[str, str] = field(default_factory=dict)  # nhãn -> thư mục (tương đối với repo) cần theo dõi dung lượng
    enabled: bool = True
    group: str | None = None  # dịch vụ cùng nhóm được bật/tắt/khởi động lại cùng nhau (ví dụ imeji + imeji_v2)
    commands: dict[str, Any] | None = None  # nguồn danh mục lệnh: {"openapi": "/openapi.json"} hoặc {"mcp": true}

    @property
    def url(self) -> str | None:
        if self.port is None:
            return None
        return f"http://{self.host}:{self.port}"

    @property
    def health_url(self) -> str | None:
        if self.url is None or not self.health:
            return None
        return self.url + self.health


@dataclass
class Repo:
    key: str
    title: str
    path: Path | None
    url: str = ""
    install: list[str] = field(default_factory=list)  # lệnh cài thư viện (izumi setup --deps), chạy trong path
    in_studio: bool = False  # thư mục con của repo gộp (git là repo gộp, không có .git riêng)


def _deep_merge(base: dict, override: dict) -> dict:
    out = copy.deepcopy(base)
    for k, v in override.items():
        if isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = _deep_merge(out[k], v)
        else:
            out[k] = copy.deepcopy(v)
    return out


def _find_dir(workspace: Path, names: list[str]) -> Path | None:
    if not workspace.is_dir():
        return None
    for n in names:  # tên có thư mục con, ví dụ "ttts/textts"
        if "/" in n and (workspace / n).is_dir():
            return workspace / n
    wanted = [n.lower() for n in names if "/" not in n]
    try:
        entries = {p.name.lower(): p for p in workspace.iterdir() if p.is_dir()}
    except OSError:
        return None
    for n in wanted:
        if n in entries:
            return entries[n]
    return None


def config_path() -> Path:
    env = os.environ.get("IZUMI_CONFIG")
    return Path(env) if env else HUB_ROOT / "izumi.json"


class Registry:
    """Đọc mặc định + `izumi.json`, giải đường dẫn repo và các biến `{python}`, `{port}`... trong lệnh."""

    def __init__(self, config: dict | None = None, *, hub_root: Path = HUB_ROOT):
        self.hub_root = hub_root
        self.config = config or {}
        self.studio = hub_root.parent
        layout = self.config.get("layout", "auto")
        if layout not in ("auto", "mono", "workspace"):
            raise RegistryError("layout phải là auto, mono hoặc workspace")
        self.mono = layout == "mono" or (layout == "auto" and is_mono(self.studio))
        ws = self.config.get("workspace")
        # Bố cục gộp: repo còn riêng lẻ (demix) nằm cạnh thư mục repo gộp, ví dụ D:\AI\qbank.
        self.workspace = Path(ws).expanduser() if ws else (self.studio.parent if self.mono else hub_root.parent)
        self.state_dir = Path(self.config.get("state_dir") or hub_root / ".izumi")
        self.python = self.config.get("python") or sys.executable
        hub = self.config.get("hub") or {}
        self.hub_host = hub.get("host", "127.0.0.1")
        self.hub_port = int(hub.get("port", 8700))
        logs = self.config.get("logs") or {}
        self.log_max_bytes = int(float(logs.get("max_mb", 10)) * 1024 * 1024)
        self.log_keep = int(logs.get("keep", 5))
        mcp_cfg = self.config.get("mcp") or {}
        self.mcp_deny = list(mcp_cfg.get("deny", DEFAULT_MCP_DENY))
        self.mcp_profiles = _deep_merge(DEFAULT_MCP_PROFILES, mcp_cfg.get("profiles") or {})
        self.repos = self._load_repos()
        self.services = self._load_services()

    # ---- loading -------------------------------------------------------------------------------
    @classmethod
    def load(cls, path: Path | None = None) -> "Registry":
        path = path or config_path()
        config: dict = {}
        if path.is_file():
            try:
                config = json.loads(path.read_text(encoding="utf-8"))
            except json.JSONDecodeError as e:
                raise RegistryError(f"{path}: JSON lỗi ở dòng {e.lineno}: {e.msg}") from e
        return cls(config)

    def _load_repos(self) -> dict[str, Repo]:
        overrides = self.config.get("repos") or {}
        repos: dict[str, Repo] = {}
        for key in list(DEFAULT_REPOS) + [k for k in overrides if k not in DEFAULT_REPOS]:
            spec = dict(DEFAULT_REPOS.get(key, {}))
            ov = overrides.get(key)
            if isinstance(ov, str):
                ov = {"path": ov}
            spec.update(ov or {})
            path: Path | None
            in_studio = False
            if spec.get("path"):
                p = Path(spec["path"]).expanduser()
                path = p if p.is_absolute() else (self.workspace / p)
            elif self.mono and key in MONO_PATHS:
                path, in_studio = self.studio / MONO_PATHS[key], True
            else:
                path = _find_dir(self.workspace, spec.get("candidates") or [key])
            repos[key] = Repo(key, spec.get("title", key), path, spec.get("url", ""),
                              list(spec.get("install") or []), in_studio)
        if self.mono and STUDIO_REPO not in repos:
            # Bun workspace ở gốc repo gộp (P1) cài thư viện cho cả OpenCut apps/intro và line_cut.
            for key in BUN_WORKSPACE_REPOS:
                if key in repos and repos[key].in_studio:
                    # JS cài một lần ở gốc (bun workspace); lệnh cài Python của repo vẫn giữ.
                    repos[key].install = [c for c in repos[key].install if not c.startswith(("bun ", "npm "))]
            repos[STUDIO_REPO] = Repo(STUDIO_REPO, "izumi-studio (repo gộp)", self.studio, install=["bun install"])
        return repos

    def git_repos(self) -> list[Repo]:
        """Repo có git riêng (bỏ thư mục con của repo gộp, vì chúng dùng chung git của repo `studio`)."""
        return [r for r in self.repos.values() if not r.in_studio]

    def _load_services(self) -> dict[str, Service]:
        overrides = self.config.get("services") or {}
        services: dict[str, Service] = {}
        for name in list(DEFAULT_SERVICES) + [n for n in overrides if n not in DEFAULT_SERVICES]:
            spec = _deep_merge(DEFAULT_SERVICES.get(name, {}), overrides.get(name) or {})
            known = Service.__dataclass_fields__
            unknown = set(spec) - set(known)
            if unknown:
                raise RegistryError(f"dịch vụ {name}: khóa không hợp lệ {sorted(unknown)}")
            spec.setdefault("title", name)
            svc = Service(name=name, **spec)
            if svc.kind not in ("daemon", "external", "tool"):
                raise RegistryError(f"dịch vụ {name}: kind phải là daemon, external hoặc tool")
            if svc.kind == "daemon" and not svc.command:
                raise RegistryError(f"dịch vụ {name}: daemon cần 'command'")
            if svc.repo and svc.repo not in self.repos:
                raise RegistryError(f"dịch vụ {name}: repo '{svc.repo}' chưa khai báo")
            services[name] = svc
        for svc in services.values():
            for dep in svc.depends_on:
                if dep not in services:
                    raise RegistryError(f"dịch vụ {svc.name}: phụ thuộc '{dep}' không tồn tại")
        self._check_cycles(services)
        return services

    @staticmethod
    def _check_cycles(services: dict[str, Service]) -> None:
        state: dict[str, int] = {}

        def visit(n: str, stack: list[str]) -> None:
            if state.get(n) == 2:
                return
            if state.get(n) == 1:
                raise RegistryError("phụ thuộc vòng: " + " -> ".join(stack + [n]))
            state[n] = 1
            for d in services[n].depends_on:
                visit(d, stack + [n])
            state[n] = 2

        for n in services:
            visit(n, [])

    # ---- queries -------------------------------------------------------------------------------
    def get(self, name: str) -> Service:
        try:
            return self.services[name]
        except KeyError:
            raise RegistryError(f"không có dịch vụ '{name}'. Có: {', '.join(self.services)}") from None

    def enabled(self) -> list[Service]:
        return [s for s in self.services.values() if s.enabled]

    def start_order(self, names: list[str] | None = None) -> list[Service]:
        """Thứ tự bật: phụ thuộc trước (topological sort). `names` rỗng = mọi dịch vụ đang bật."""
        roots = names or [s.name for s in self.enabled()]
        order: list[str] = []
        seen: set[str] = set()

        def visit(n: str) -> None:
            if n in seen:
                return
            seen.add(n)
            for d in self.get(n).depends_on:
                if self.services[d].enabled:  # phụ thuộc đã tắt trong izumi.json thì bỏ qua
                    visit(d)
            order.append(n)

        for n in roots:
            visit(n)
        return [self.services[n] for n in order]

    def with_group(self, names: list[str]) -> list[str]:
        """Thêm các dịch vụ (đang bật) cùng nhóm với dịch vụ đã ghi, giữ thứ tự."""
        out: list[str] = []
        for n in names:
            svc = self.get(n)
            members = [s.name for s in self.services.values() if svc.group and s.group == svc.group and s.enabled]
            for m in [n] + members:
                if m not in out:
                    out.append(m)
        return out

    def dependents(self, name: str) -> list[str]:
        """Dịch vụ phụ thuộc (trực tiếp hoặc gián tiếp) vào `name`."""
        out: list[str] = []
        frontier = [name]
        while frontier:
            cur = frontier.pop()
            for s in self.services.values():
                if cur in s.depends_on and s.name not in out:
                    out.append(s.name)
                    frontier.append(s.name)
        return out

    def repo_path(self, svc: Service) -> Path | None:
        return self.repos[svc.repo].path if svc.repo else None

    def workdir(self, svc: Service) -> Path:
        base = self.repo_path(svc)
        if base is None:
            return self.hub_root
        return base / svc.cwd if svc.cwd else base

    def python_for(self, svc: Service) -> str:
        """Ưu tiên: python riêng của dịch vụ > venv trong repo (.venv, venv) > python chung."""
        if svc.python:
            return svc.python
        base = self.repo_path(svc)
        if base is not None:
            for venv in (".venv", "venv"):
                for rel in (("Scripts", "python.exe"), ("bin", "python")):
                    cand = base.joinpath(venv, *rel)
                    if cand.is_file():
                        return str(cand)
        return self.python

    def opencut_bin(self) -> str:
        env = os.environ.get("OPENCUT_BIN")
        if env:
            return env
        base = self.repos["opencut"].path
        if base is None:
            return "opencut" + EXE
        return str(base / "target" / "release" / ("opencut" + EXE))

    def blender_bin(self) -> str:
        """BLENDER_BIN > izumi.json `blender_bin` > <studio>/data/tools/blender/*/blender (bản mới nhất) > PATH."""
        env = os.environ.get("BLENDER_BIN") or self.config.get("blender_bin")
        if env:
            return str(env)
        name = "blender" + EXE
        found = sorted((self.studio / "data" / "tools" / "blender").glob(f"*/{name}"),
                       key=lambda p: tuple(int(n) for n in re.findall(r"\d+", p.parent.name)) or (0,))
        return str(found[-1]) if found else name

    def aivis_bin(self) -> str:
        """AIVIS_BIN > izumi.json `aivis_bin` > %APPDATA%/textts-gui/aivis/**/run.exe."""
        env = os.environ.get("AIVIS_BIN") or self.config.get("aivis_bin")
        if env:
            return str(env)
        if IS_WINDOWS:
            appdata = Path(os.environ.get("APPDATA") or (Path.home() / "AppData" / "Roaming"))
            base = appdata / "textts-gui" / "aivis"
            preferred = base / "Windows-x64" / "run.exe"
            if preferred.is_file():
                return str(preferred)
            found = sorted(base.rglob("run.exe")) if base.is_dir() else []
            return str(found[0]) if found else str(preferred)
        return "aivisspeech-engine"

    def placeholders(self, svc: Service) -> dict[str, str]:
        base = self.repo_path(svc)
        return {
            "python": self.python_for(svc),
            "host": svc.host,
            "port": str(svc.port or ""),
            "url": svc.url or "",
            "repo": str(base or ""),
            "hub": str(self.hub_root),
            "exe": EXE,
            "opencut_bin": self.opencut_bin(),
            "blender_bin": self.blender_bin(),
            "aivis_bin": self.aivis_bin(),
        }

    def expand(self, svc: Service, values: list[str]) -> list[str]:
        ph = self.placeholders(svc)
        return [_fill(v, ph) for v in values]

    def command_for(self, svc: Service) -> list[str]:
        return self.expand(svc, svc.command)

    def shared_env(self) -> dict[str, str]:
        """Biến đường dẫn dùng chung (DEFAULT_SHARED_ENV + izumi.json > shared_env). Bỏ biến thiếu repo."""
        spec = _deep_merge(DEFAULT_SHARED_ENV, self.config.get("shared_env") or {})
        out: dict[str, str] = {}
        for key, item in spec.items():
            if isinstance(item, str):
                item = {"path": item}
            tmpl = str(item.get("path", ""))
            ok = True

            def sub(m):
                nonlocal ok
                repo = self.repos.get(m.group(1))
                if repo is None or repo.path is None:
                    ok = False
                    return ""
                return str(repo.path)

            val = re.sub(r"\{repo:([A-Za-z0-9_\-]+)\}", sub, tmpl)
            if not ok or not val:
                continue
            if item.get("if_exists") and not Path(val).exists():
                continue
            out[key] = str(Path(val))
        return out

    def service_urls(self) -> dict[str, str]:
        """Biến môi trường *_URL của mọi dịch vụ, truyền cho tiến trình con (service discovery)."""
        env = {s.url_env: s.url for s in self.services.values() if s.url_env and s.url}
        env["IZUMI_HUB_URL"] = f"http://{self.hub_host}:{self.hub_port}"
        return env

    def tool_dirs(self) -> list[str]:
        """Thư mục công cụ hay cài ngoài PATH (proto: bun, moon), thêm vào PATH của tiến trình con izumi bật."""
        cands = [Path(p).expanduser() for p in (self.config.get("tool_dirs") or [])]
        cands.append(Path.home() / ".proto" / "bin")
        return [str(c) for c in cands if c.is_dir()]

    def env_for(self, svc: Service, extra: dict[str, str] | None = None) -> dict[str, str]:
        env = dict(os.environ)
        path_parts = env.get("PATH", "").split(os.pathsep)
        missing = [d for d in self.tool_dirs() if d not in path_parts]
        if missing:
            env["PATH"] = os.pathsep.join(path_parts + missing)
        env.update(self.shared_env())
        env.update(self.service_urls())
        env.setdefault("PYTHONIOENCODING", "utf-8")
        env.setdefault("PYTHONUTF8", "1")
        env.setdefault("PYTHONUNBUFFERED", "1")  # log ra từng dòng qua log pump, không đợi đầy bộ đệm
        ph = self.placeholders(svc)
        env.update({k: _fill(str(v), ph) for k, v in svc.env.items()})
        if extra:
            env.update({k: _fill(str(v), ph) for k, v in extra.items()})
        return env

    def mcp_servers(self) -> list[Service]:
        return [s for s in self.enabled() if s.mcp and s.mcp.get("command")]

    def mcp_profile(self, name: str | None) -> dict[str, Any]:
        name = name or "full"
        prof = self.mcp_profiles.get(name)
        if prof is None:
            raise RegistryError(f"không có hồ sơ MCP '{name}'. Có: {', '.join(self.mcp_profiles)}")
        services = prof.get("services", "*")
        # Dịch vụ có công cụ cho agent: có danh mục lệnh (P4) hoặc MCP server riêng.
        enabled = [s.name for s in self.enabled() if s.commands or (s.mcp and s.mcp.get("command"))]
        chosen = enabled if services == "*" else [n for n in services if n in enabled]
        return {"name": name, "description": prof.get("description", ""), "services": chosen,
                "allow": dict(prof.get("allow") or {})}

    def mcp_denied(self, svc: Service, tool: str) -> bool:
        patterns = list(self.mcp_deny) + list((svc.mcp or {}).get("deny", []))
        allow = (svc.mcp or {}).get("allow")
        if allow is not None and not any(fnmatch.fnmatch(tool, p) for p in allow):
            return True
        return any(fnmatch.fnmatch(tool.lower(), p.lower()) for p in patterns)

    def to_dict(self) -> dict:
        return {
            "workspace": str(self.workspace),
            "layout": "mono" if self.mono else "workspace",
            "hub": {"host": self.hub_host, "port": self.hub_port},
            "repos": {k: {"title": r.title, "path": str(r.path) if r.path else None, "url": r.url}
                      for k, r in self.repos.items()},
            "services": {
                s.name: {
                    "title": s.title, "kind": s.kind, "repo": s.repo, "url": s.url,
                    "health": s.health, "depends_on": s.depends_on, "enabled": s.enabled,
                    "description": s.description, "mcp": bool(s.mcp), "links": s.links,
                    "commands": bool(s.commands),
                }
                for s in self.services.values()
            },
        }


def _fill(value: str, ph: dict[str, str]) -> str:
    out = value
    for k, v in ph.items():
        out = out.replace("{" + k + "}", v)
    return out


def init_config(reg: Registry) -> dict:
    """Nội dung `izumi.json` ban đầu: workspace và đường dẫn repo tìm thấy trên máy này."""
    return {
        "layout": "mono" if reg.mono else "workspace",
        "workspace": str(reg.workspace),
        "python": reg.python,
        "hub": {"host": reg.hub_host, "port": reg.hub_port},
        "repos": {k: str(r.path) for k, r in reg.repos.items() if r.path and not r.in_studio and k != STUDIO_REPO},
        "services": {},
        "mcp": {"deny": reg.mcp_deny},
    }
