"""Luật kiến trúc của repo (docs/ARCHITECTURE.md), kiểm bằng cách đọc mã nguồn (AST), không chạy gì.

1. `hub/`, `tools/` và `packages/izumi_blender/cli.py` chỉ dùng thư viện chuẩn (trừ ngoại lệ có tên trong
   STDLIB_EXCEPTIONS). Script chạy *trong* Blender (`packages/izumi_blender/blender/`, dùng `bpy`) không thuộc luật này.
2. `apps/opencut/scripts/`: không import thư viện ngoài ở cấp module (thư viện nặng import trong hàm,
   hoặc trong `try`/`if TYPE_CHECKING`, và khai báo trong extras của `apps/opencut/pyproject.toml`).
3. Chiều phụ thuộc: `services` không import `hub` (`izumi`); `apps` không import code của `services`;
   `apps` chỉ chạm tới `hub` qua `apps/opencut/scripts/izumi_client.py`.
4. Không có client HTTP lẻ trong `apps`: file tự gọi HTTP phải có tên trong HTTP_CLIENTS (kèm lý do), và nếu gọi
   dịch vụ của Izumi (textts, IMEJI v2) thì phải đi qua `izumi_client`.
5. Gói Drive cho Nagi (`workspace/gemini-drive-pack/`) khớp bản gốc mà `build_pack.ps1` chép từ repo
   (`01_QUY-TAC/assets.md` được sinh từ kho media trên máy, không so byte).

Chỉ dùng thư viện chuẩn. Chạy: `python -m unittest tools/test_architecture.py -v`.
"""
from __future__ import annotations

import ast
import re
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
STDLIB = set(sys.stdlib_module_names) | {"__future__"}

# Ngoại lệ stdlib-only, ghi rõ lý do. Thêm vào đây phải ghi cả vào docs/ARCHITECTURE.md.
STDLIB_EXCEPTIONS: dict[str, set[str]] = {
    # Bộ sinh golden 4.3a phải chạy chính code Python cần port (`apps/opencut/scripts/vislib`, gói trong repo,
    # bản thân chỉ dùng thư viện chuẩn) để ghi kết quả thật (quy tắc 13); không kéo thư viện ngoài.
    "tools/gen_vislib_core_golden.py": {"scripts"},
    # Bộ sinh golden layout_solver (4.3c PR 1): cùng lý do, nhập `scripts.vislib.layout_solver` để ghi kết quả thật.
    "tools/gen_vislib_layout_golden.py": {"scripts"},
    # Bộ sinh golden enrichment (4.3c PR 2): cùng lý do, nhập `scripts.vislib.enrichment` để ghi kết quả thật.
    "tools/gen_vislib_enrichment_golden.py": {"scripts"},
    # Bộ sinh golden builder (4.4 PR 1): cùng lý do, nhập `scripts.vislib.builder` để ghi kết quả Python thật.
    "tools/gen_vislib_builder_golden.py": {"scripts"},
    # Bộ sinh golden scene_cache (5.3): cùng lý do, nhập `scene_cache` (apps/opencut/scripts, thư viện chuẩn) để ghi băm Python thật.
    "tools/gen_scene_cache_golden.py": {"scene_cache"},
}
# Tên gói Python của các dịch vụ: `apps` không import thẳng (gọi qua izumi_client / HTTP).
SERVICE_PACKAGES = {"imeji", "textts", "ai_tools"}
HUB_PACKAGE = "izumi"
HUB_GATEWAYS = {"apps/opencut/scripts/izumi_client.py", "apps/opencut/scripts/test_izumi_client.py"}

# File trong `apps` tự gọi HTTP, kèm lý do. Thêm file mới vào đây phải có lý do: dịch vụ của Izumi (textts, IMEJI v2)
# thì gọi qua izumi_client.call/call_or (docs/ARCHITECTURE.md mục 6), không viết client HTTP mới.
HTTP_CLIENTS = {
    "apps/opencut/scripts/opencut_ptc.py": "đường dự phòng của call_or (textts) + QBank (app ngoài) + IMEJI v1 (deprecated)",
    "apps/opencut/scripts/lesson_qc.py": "đường dự phòng của call_or (textts) + AivisSpeech (engine ngoài, 10101)",
    "apps/opencut/scripts/pron_review.py": "đường dự phòng của call_or (textts)",
    "apps/opencut/scripts/imeji_v2.py": "đường dự phòng khi không có hub (_via_izumi trước)",
    "apps/opencut/pipeline/4_build.py": "GPU lease của hub; dỡ VRAM imeji_v2 thẳng khi hub tắt",
    "apps/opencut/scripts/_lesson_jobs/config.py": "webhook báo lỗi (ngoài)",
    "apps/opencut/scripts/opencut_scenes.py": "Anthropic API (ngoài)",
    "apps/opencut/scripts/style_miner.py": "Gemini API (ngoài)",
    "apps/opencut/scripts/publish_youtube.py": "YouTube API (ngoài)",
    "apps/opencut/scripts/publish_facebook.py": "Facebook Graph API (ngoài)",
}
# Gọi dịch vụ của Izumi mà không đi qua izumi_client: chỉ khi hub tắt nên không thể đi qua hub.
SERVICE_HTTP_EXCEPTIONS = {"apps/opencut/pipeline/4_build.py"}
SERVICE_URL = re.compile(r"127\.0\.0\.1:(8000|8002)\b|\b(TEXTTS_URL|IMEJI_V2_URL)\b")
IZUMI_CALL = re.compile(r"\b(_izumi|izumi_client)\.call(_or)?\(")
HTTP_MODULES = ("urllib.request", "http.client", "requests", "httpx", "aiohttp")


def tracked(*patterns: str) -> list[Path]:
    """File .py đang track trong git (bỏ qua .venv, node_modules, file sinh ra)."""
    out = subprocess.run(["git", "ls-files", "-z", "--", *patterns], cwd=ROOT, capture_output=True, check=True)
    return [ROOT / p for p in out.stdout.decode("utf-8").split("\0") if p.endswith(".py")]


def rel(path: Path) -> str:
    return path.relative_to(ROOT).as_posix()


def imports(path: Path) -> list[tuple[str, int, bool]]:
    """(gói gốc, dòng, ở cấp module không có che chắn). Bỏ import tương đối."""
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    found: list[tuple[str, int, bool]] = []

    def visit(node: ast.AST, guarded: bool) -> None:
        for child in ast.iter_child_nodes(node):
            if isinstance(child, ast.Import):
                found.extend((a.name.split(".")[0], child.lineno, not guarded) for a in child.names)
            elif isinstance(child, ast.ImportFrom):
                if child.level == 0 and child.module:
                    found.append((child.module.split(".")[0], child.lineno, not guarded))
            elif isinstance(child, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef, ast.Try)):
                visit(child, True)
            elif isinstance(child, ast.If):
                visit(child, True)  # `if TYPE_CHECKING:` / `if __name__ == "__main__":` / chọn theo nền tảng
            else:
                visit(child, guarded)

    visit(tree, False)
    return found


def local_names(path: Path, roots: list[Path]) -> set[str]:
    """Module/gói cùng thư mục (và các thư mục gốc dự án), để không nhầm là thư viện ngoài."""
    names: set[str] = set()
    for d in {path.parent, *roots}:
        for p in d.iterdir():
            if p.suffix == ".py":
                names.add(p.stem)
            elif p.is_dir() and not p.name.startswith((".", "__")):
                names.add(p.name)
    return names


class StdlibOnly(unittest.TestCase):
    def test_hub_and_tools_use_only_the_standard_library(self):
        problems = []
        for path in tracked("hub", "tools", "packages/izumi_blender/cli.py"):
            allowed = STDLIB | local_names(path, [ROOT / "hub", ROOT / "hub" / "izumi"]) | {HUB_PACKAGE}
            allowed |= STDLIB_EXCEPTIONS.get(rel(path), set())
            for name, line, _ in imports(path):
                if name not in allowed:
                    problems.append(f"{rel(path)}:{line}: import {name}")
        self.assertEqual(problems, [], "hub/, tools/ và izumi_blender/cli.py chỉ dùng thư viện chuẩn (docs/ARCHITECTURE.md)")

    def test_exceptions_still_needed(self):
        """Ngoại lệ hết dùng thì xóa khỏi danh sách, để danh sách không thành chỗ giấu vi phạm."""
        for name, mods in STDLIB_EXCEPTIONS.items():
            path = ROOT / name
            self.assertTrue(path.is_file(), f"{name} không còn: xóa khỏi STDLIB_EXCEPTIONS")
            used = {n for n, _, _ in imports(path)}
            self.assertTrue(mods <= used, f"{name} không còn import {sorted(mods - used)}")


class OpencutScriptsCore(unittest.TestCase):
    def test_no_third_party_import_at_module_level(self):
        scripts = ROOT / "apps" / "opencut" / "scripts"
        problems = []
        for path in tracked("apps/opencut/scripts"):
            if path.name.startswith("test_"):
                continue  # test chạy trong job CI có đủ thư viện
            allowed = STDLIB | local_names(path, [scripts]) | {"scripts", "pipeline"}
            for name, line, top in imports(path):
                if top and name not in allowed:
                    problems.append(f"{rel(path)}:{line}: import {name} ở cấp module")
        self.assertEqual(problems, [], "thư viện ngoài import trong hàm và khai báo trong extras (pyproject.toml)")


class DependencyDirection(unittest.TestCase):
    def test_services_do_not_import_the_hub(self):
        bad = [f"{rel(p)}:{line}" for p in tracked("services") for n, line, _ in imports(p) if n == HUB_PACKAGE]
        self.assertEqual(bad, [], "services không phụ thuộc hub: hub gọi dịch vụ qua HTTP")

    def test_apps_do_not_import_service_code(self):
        bad = [f"{rel(p)}:{line}: import {n}" for p in tracked("apps") for n, line, _ in imports(p)
               if n in SERVICE_PACKAGES]
        self.assertEqual(bad, [], "apps gọi dịch vụ qua izumi_client hoặc HTTP, không import code dịch vụ")

    def test_apps_reach_the_hub_only_through_izumi_client(self):
        bad = [f"{rel(p)}:{line}" for p in tracked("apps") if rel(p) not in HUB_GATEWAYS
               for n, line, _ in imports(p) if n == HUB_PACKAGE]
        self.assertEqual(bad, [], "apps chỉ gọi hub qua apps/opencut/scripts/izumi_client.py")


def uses_http(path: Path) -> bool:
    tree = ast.parse(path.read_text(encoding="utf-8"), filename=str(path))
    for node in ast.walk(tree):
        names = []
        if isinstance(node, ast.Import):
            names = [a.name for a in node.names]
        elif isinstance(node, ast.ImportFrom) and node.level == 0 and node.module:
            names = [node.module] + [f"{node.module}.{a.name}" for a in node.names]
        if any(n == m or n.startswith(m + ".") for n in names for m in HTTP_MODULES):
            return True
    return False


class NoStrayHttp(unittest.TestCase):
    """Không phát sinh client HTTP lẻ trong `apps`: mọi file tự gọi HTTP nằm trong HTTP_CLIENTS, có lý do."""

    def http_files(self) -> set[str]:
        return {rel(p) for p in tracked("apps") if not p.name.startswith("test_") and uses_http(p)}

    def test_every_http_client_is_listed_with_a_reason(self):
        new = sorted(self.http_files() - HTTP_CLIENTS.keys())
        self.assertEqual(new, [], "file mới tự gọi HTTP: dịch vụ Izumi thì dùng izumi_client.call_or; "
                                  "API ngoài thì thêm vào HTTP_CLIENTS kèm lý do")

    def test_list_has_no_stale_entries(self):
        stale = sorted(HTTP_CLIENTS.keys() - self.http_files())
        self.assertEqual(stale, [], "file không còn gọi HTTP: xóa khỏi HTTP_CLIENTS")

    def test_izumi_services_are_reached_through_izumi_client(self):
        bad = []
        for name in sorted(self.http_files() - SERVICE_HTTP_EXCEPTIONS):
            path = ROOT / name
            text = path.read_text(encoding="utf-8")
            if SERVICE_URL.search(text) and not IZUMI_CALL.search(text):
                bad.append(name)
        self.assertEqual(bad, [], "gọi textts/IMEJI v2 phải qua izumi_client (call_or giữ đường HTTP dự phòng)")


class DrivePackInSync(unittest.TestCase):
    """build_pack.ps1 chép file từ repo vào gói Drive; bản chép được commit nên có thể lệch bản gốc."""

    PACK = ROOT / "workspace" / "gemini-drive-pack"

    def copies(self) -> list[tuple[Path, Path]]:
        text = (self.PACK / "build_pack.ps1").read_text(encoding="utf-8-sig")
        var = {"$root": ROOT, "$pack": self.PACK}
        for name, value in re.findall(r'^(\$\w+)\s*=\s*"([^"]+)"', text, flags=re.M):
            var[name] = self.expand(value, var)
        var["$oc"] = ROOT / "apps" / "opencut"  # `$oc = "$root\apps\opencut"`, `$root` là ổ D: trên máy thầy
        var["$q"] = self.PACK / "01_QUY-TAC"
        pairs = []
        for src, dst in re.findall(r'^\s*CopyTo\s+"([^"]+)"\s+("?[^"\s]+"?)\s*$', text, flags=re.M):
            if "$d\\" in src:
                continue  # bài mẫu trong lessons/ (ngoài git)
            src_p, dst_p = self.expand(src, var), self.expand(dst.strip('"'), var)
            for s in sorted(src_p.parent.glob(src_p.name)) if "*" in src_p.name else [src_p]:
                pairs.append((s, dst_p / s.name))
        return pairs

    @staticmethod
    def expand(value: str, var: dict) -> Path:
        m = re.match(r"(\$\w+)(.*)", value)
        if not m or m.group(1) not in var:
            return Path(value)
        rest = m.group(2).replace("\\", "/").lstrip("/")
        return Path(var[m.group(1)]) / rest if rest else Path(var[m.group(1)])

    def test_pack_matches_its_sources(self):
        pairs = self.copies()
        self.assertGreater(len(pairs), 5, "không đọc được danh sách CopyTo trong build_pack.ps1")
        stale = []
        for src, dst in pairs:
            if not src.is_file() or not dst.is_file():
                continue  # nguồn ngoài git (asset bài mẫu) hoặc chưa build
            if src.read_bytes().replace(b"\r\n", b"\n") != dst.read_bytes().replace(b"\r\n", b"\n"):
                stale.append(f"{rel(dst)} <- {rel(src)}")
        self.assertEqual(stale, [], "chạy build_pack.ps1 rồi upload_pack.ps1 -Update (CLAUDE.md điều 2)")

    def test_assets_md_is_generated_not_copied(self):
        # `01_QUY-TAC/assets.md` không so byte: build_pack.ps1 sinh nó bằng `python -m scripts.vislib assets`,
        # quét kho media ngoài git (ảnh, video, nhạc nằm trong .gitignore) và xếp "Mới thêm gần đây" theo mtime,
        # nên đầu ra phụ thuộc máy chạy; CI không có kho media để sinh lại bản khớp. Chỉ giữ: build_pack.ps1
        # vẫn sinh từ lệnh đó (không quay về chép bản cũ trong lessons/) và bản đã commit không rỗng.
        text = (self.PACK / "build_pack.ps1").read_text(encoding="utf-8-sig")
        self.assertIn("scripts.vislib assets", text)
        self.assertNotRegex(text, r'(?m)^\s*CopyTo\s+"[^"]*assets\.md"')
        head = (self.PACK / "01_QUY-TAC" / "assets.md").read_text(encoding="utf-8")
        self.assertTrue(head.startswith("# Asset"), "01_QUY-TAC/assets.md rỗng hoặc sai dạng: chạy build_pack.ps1")


if __name__ == "__main__":
    unittest.main()
