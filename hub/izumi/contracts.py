"""`izumi contracts`: đối chiếu sổ đăng ký (registry) với code thật của từng dịch vụ để bắt lệch hợp đồng.

Registry ghi cổng, đường dẫn health, lệnh MCP, biến *_URL; code của dịch vụ cũng ghi những thứ đó. Khi một bên đổi mà
bên kia không đổi, `izumi up` vẫn chạy nhưng health check báo đỏ mãi hoặc một dịch vụ gọi nhầm cổng. Kiểm bằng cách đọc
mã nguồn (không chạy dịch vụ).

Từ P4 kiểm thêm danh mục lệnh (bản nhớ `izumi commands`, không gọi dịch vụ):
  fail  code gọi một lệnh không có trong danh mục (`izumi_client.call("imeji_v2.xxx")`, bảng `_COMMANDS`)
  warn  lệnh thiếu mô tả do người viết; bảng lệnh trong skill soan-bai-video cũ hơn danh mục; dịch vụ chưa có bản nhớ

Mức:
  fail  registry nói một điều mà code không có (route health, cổng mặc định, file MCP, lệnh CLI)
  warn  code đọc biến *_URL mà registry không cấp, hoặc ghi cứng địa chỉ 127.0.0.1:<cổng của dịch vụ>
  ok    khớp
"""
from __future__ import annotations

import ast
import re
from dataclasses import asdict, dataclass
from pathlib import Path

from .registry import Registry

# Bằng chứng trong code cho từng dịch vụ. Mẫu là regex; {port}, {health}, {health_parts} lấy từ registry.
# file: tương đối với thư mục làm việc của dịch vụ (repo + cwd). Khi code đổi cách khai báo (đổi framework...), sửa mẫu ở đây.
EVIDENCE: dict[str, list[tuple[str, str, str]]] = {
    "textts": [
        ("health", "server.py", r'@app\.get\("{health}"'),
        ("port", "server.py", r'"--port", type=int, default={port}\b'),
    ],
    "imeji": [
        ("health", "imeji/server.py", r'@app\.get\("{health}"[,)]'),
        ("port", "imeji/cli.py", r'"--port", type=int, default={port}\b'),
        ("command", "imeji/cli.py", r'add_parser\("serve"'),
    ],
    "imeji_v2": [
        ("health", "imeji/v2/api/router_system.py", r'@router\.get\("{health}"[,)]'),
        ("command", "imeji/v2/api/app.py", r'^app\s*=|\bapp\s*=\s*create_app\(|\bapp\s*=\s*FastAPI\('),
    ],
    "lesson_jobs": [
        ("health", "scripts/_lesson_jobs/http_api.py", r'parts == {health_parts}'),
        ("port", "scripts/lesson_jobs.py", r'"LESSON_JOBS_PORT", "{port}"'),
        ("command", "scripts/lesson_jobs.py", r'add_parser\("serve"'),
    ],
    "opencut": [
        ("mcp", "apps/cli/src/main.rs", r'Command::Mcp\b'),
    ],
}

# Biến *_URL mà code đọc nhưng không phải dịch vụ trong registry (không cảnh báo).
EXTERNAL_ENVS = {"SD_WEBUI_URL", "OPENCUT_WEBHOOK_URL"}
# Biến registry cấp riêng cho một dịch vụ qua `env`/`mcp.env` (không phải url_env chung).
_ENV_READ = re.compile(r"""(?:os\.environ\.get\(|os\.getenv\(|os\.environ\[|process\.env\.)["']?([A-Z][A-Z0-9_]*_URL)\b""")
_FALLBACK = re.compile(r"environ|getenv|process\.env|Deno\.env|\.env\(")
_CODE_SUFFIX = {".py", ".ts", ".tsx", ".js", ".mjs"}
_SKIP_DIRS = {"node_modules", ".git", ".venv", "venv", "dist", "build", "target", "lessons", "__pycache__", "cache",
              "assets", "models", "raw", "output", "outputs", "tests", "test"}


@dataclass
class Finding:
    service: str
    kind: str
    level: str  # ok | warn | fail
    detail: str
    where: str = ""

    def to_dict(self) -> dict:
        return asdict(self)


def _read(p: Path) -> str | None:
    try:
        return p.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None


def _code_files(root: Path):
    stack = [root]
    while stack:
        cur = stack.pop()
        try:
            entries = list(cur.iterdir())
        except OSError:
            continue
        for e in entries:
            if e.is_dir():
                if e.name not in _SKIP_DIRS and not e.name.startswith(".") and not e.is_symlink():
                    stack.append(e)
            elif e.suffix in _CODE_SUFFIX and not e.name.startswith("test_") and ".test." not in e.name:
                yield e


def _evidence(reg: Registry) -> list[Finding]:
    out: list[Finding] = []
    for name, items in EVIDENCE.items():
        svc = reg.services.get(name)
        if svc is None or not svc.enabled:
            continue
        if reg.repo_path(svc) is None:
            out.append(Finding(name, "repo", "warn", f"không tìm thấy repo {svc.repo}: bỏ qua"))
            continue
        base = reg.workdir(svc)  # repo + cwd của dịch vụ (QBank: thư mục qbank/ trong demix, hoặc bản OneDrive)
        health = svc.health or ""
        parts = [p for p in health.strip("/").split("/") if p]
        values = {"port": re.escape(str(svc.port or "")), "health": re.escape(health),
                  "health_parts": re.escape(repr(parts).replace("'", '"'))}
        for kind, rel, template in items:
            if kind in ("port",) and svc.port is None:
                continue
            pattern = template
            for k, v in values.items():
                pattern = pattern.replace("{" + k + "}", v)
            path = base / rel
            text = _read(path)
            if text is None:
                out.append(Finding(name, kind, "fail", f"thiếu file {rel}", str(path)))
                continue
            # lesson_jobs viết parts == ["health"] hoặc ['health']: so cả hai kiểu ngoặc.
            alt = pattern.replace('\\"', "'").replace('"', "'")
            if re.search(pattern, text, re.M) or re.search(alt, text, re.M):
                want = {"health": health, "port": str(svc.port)}.get(kind, rel)
                out.append(Finding(name, kind, "ok", f"{kind} {want} khớp code", rel))
            else:
                want = {"health": f"health {health}", "port": f"cổng mặc định {svc.port}"}.get(kind, kind)
                out.append(Finding(name, kind, "fail", f"registry ghi {want} nhưng code không có", rel))
    return out


def _mcp_entries(reg: Registry) -> list[Finding]:
    out: list[Finding] = []
    for svc in reg.mcp_servers():
        if svc.name == "opencut":  # binary Rust, kiểm qua EVIDENCE (Command::Mcp)
            continue
        if reg.repo_path(svc) is None:
            continue
        base = reg.workdir(svc)  # MCP server chạy trong thư mục làm việc của dịch vụ (repo + cwd)
        cmd = reg.expand(svc, svc.mcp["command"])
        target = None
        if "-m" in cmd:
            mod = cmd[cmd.index("-m") + 1]
            target = base / (mod.replace(".", "/") + ".py")
        else:
            target = next((base / c for c in cmd[1:] if c.endswith(".py")), None)
        if target is None:
            continue
        rel = target.relative_to(base).as_posix()
        ok = target.is_file()
        out.append(Finding(svc.name, "mcp", "ok" if ok else "fail",
                           f"MCP server {rel}" + ("" if ok else " không tồn tại"), rel))
    return out


def _py_non_code_lines(text: str) -> set[int]:
    """Trả về tập số dòng (1-based) là docstring hoặc dòng chỉ có comment trong file Python."""
    skip: set[int] = set()
    for idx, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith("#"):
            skip.add(idx)
    try:
        tree = ast.parse(text)
    except SyntaxError:
        return skip
    for node in ast.walk(tree):
        if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            if node.body and isinstance(node.body[0], ast.Expr):
                val = node.body[0].value
                if isinstance(val, ast.Constant) and isinstance(val.value, str):
                    end = getattr(node.body[0], "end_lineno", node.body[0].lineno)
                    skip.update(range(node.body[0].lineno, end + 1))
    return skip


def _env_and_hardcoded(reg: Registry) -> list[Finding]:
    provided = {s.url_env for s in reg.services.values() if s.url_env} | {"IZUMI_HUB_URL"}
    for s in reg.services.values():  # biến riêng qua env / mcp.env
        provided |= {k for k in s.env if k.endswith("_URL")}
        provided |= {k for k in ((s.mcp or {}).get("env") or {}) if k.endswith("_URL")}
    ports = {s.port: s.name for s in reg.services.values() if s.port}
    hard = re.compile(r"(?:127\.0\.0\.1|localhost):(" + "|".join(str(p) for p in ports) + r")\b") if ports else None

    unknown: dict[str, set[str]] = {}
    hardcoded: dict[str, set[str]] = {}
    roots = {}
    for r in reg.repos.values():
        if r.path and r.path.is_dir() and r.key != "studio":
            roots[r.key] = r.path
    for key, root in roots.items():
        for f in _code_files(root):
            text = _read(f)
            if not text:
                continue
            rel = f"{key}:{f.relative_to(root).as_posix()}"
            for m in _ENV_READ.finditer(text):
                var = m.group(1)
                if var not in provided and var not in EXTERNAL_ENVS:
                    unknown.setdefault(var, set()).add(rel)
            if hard:
                non_code = _py_non_code_lines(text) if f.suffix == ".py" else set()
                for lineno, line in enumerate(text.splitlines(), 1):
                    if lineno in non_code:
                        continue
                    if _FALLBACK.search(line):  # giá trị dự phòng khi thiếu biến: os.environ.get("X_URL", "http://...")
                        continue
                    for m in hard.finditer(line):
                        hardcoded.setdefault(ports[int(m.group(1))], set()).add(rel)

    out: list[Finding] = []
    for var, files in sorted(unknown.items()):
        out.append(Finding("env", var, "warn", f"code đọc {var} nhưng registry không cấp ({len(files)} file)",
                           ", ".join(sorted(files)[:5])))
    for svc, files in sorted(hardcoded.items()):
        out.append(Finding(svc, "hardcoded", "warn",
                           f"{len(files)} file ghi cứng địa chỉ cổng {reg.services[svc].port}"
                           " (nên đọc biến *_URL)", ", ".join(sorted(files)[:5])))
    return out


_CALL = re.compile(r"""\bcall\(\s*["']([a-z][a-z0-9_]*\.[a-z_][a-z0-9_]*)["']""")
_TABLE = re.compile(r"""^\s*\(\s*["'](?:GET|POST|PUT|PATCH|DELETE)["']\s*,\s*["'][^"']*["']\s*,\s*["']([a-z][a-z0-9_]*\.[a-z_][a-z0-9_]*)["']""",
                    re.M)


def _commands(reg: Registry) -> list[Finding]:
    from .commands import Catalog, update_skill

    cat = Catalog(reg).load(refresh=False)
    out: list[Finding] = []
    for name, st in cat.status.items():
        if st["state"] == "missing":
            out.append(Finding(name, "commands", "warn", "chưa có bản nhớ danh mục lệnh (izumi commands --start)", ""))
            continue
        undocumented = [c.short for c in cat.list(name) if not c.documented]
        if undocumented:
            out.append(Finding(name, "commands", "warn",
                               f"{len(undocumented)}/{st['count']} lệnh thiếu mô tả (thêm summary= ở endpoint)",
                               ", ".join(undocumented[:8]) + (" ..." if len(undocumented) > 8 else "")))
        else:
            out.append(Finding(name, "commands", "ok", f"{st['count']} lệnh, đủ mô tả", ""))

    known_services = {s.name for s in cat.services()}
    used: dict[str, set[str]] = {}
    for r in reg.repos.values():
        if not r.path or not r.path.is_dir() or r.key == "studio":
            continue
        for f in _code_files(r.path):
            if f.suffix != ".py":
                continue
            text = _read(f)
            if not text or "call(" not in text and "_COMMANDS" not in text:
                continue
            for m in list(_CALL.finditer(text)) + list(_TABLE.finditer(text)):
                name = m.group(1)
                if name.split(".", 1)[0] in known_services:
                    used.setdefault(name, set()).add(f"{r.key}:{f.relative_to(r.path).as_posix()}")
    for name, files in sorted(used.items()):
        svc = name.split(".", 1)[0]
        if cat.status.get(svc, {}).get("state") == "missing":
            continue
        ok = name in cat.commands
        out.append(Finding(svc, "call", "ok" if ok else "fail",
                           f"lệnh {name}" + (" có trong danh mục" if ok else " không có trong danh mục"),
                           ", ".join(sorted(files)[:3])))

    base = reg.repos["opencut"].path if "opencut" in reg.repos else None
    skill = base / ".claude" / "skills" / "soan-bai-video" / "SKILL.md" if base else None
    if skill and skill.is_file() and cat.commands:
        state = update_skill(skill, cat, write=False)
        out.append(Finding("opencut", "skill", "ok" if state == "same" else "warn",
                           "bảng lệnh trong SKILL.md khớp danh mục" if state == "same" else
                           "bảng lệnh trong SKILL.md cũ hơn danh mục (izumi commands --write-skill)",
                           skill.relative_to(base).as_posix()))
    return out


def _missing_in_rust_cli(base: Path, words: list[str]) -> list[str]:
    """`izumi_bin.py` chuyển tiếp sang binary Rust: lệnh con và cờ phải có trong mã clap của `izumi-cli`."""
    src = base.resolve().parents[1] / "crates" / "izumi-cli" / "src"
    text = "".join(_read(f) or "" for f in sorted(src.glob("*.rs")))
    missing = []
    for word in words:
        if word.startswith("--"):
            pattern = rf"\b{word[2:].replace('-', '_')}\s*:"
        else:
            pattern = rf"\b{''.join(part.capitalize() for part in word.split('-'))}\b"
        if not re.search(pattern, text):
            missing.append(word)
    return missing


def _cli_manifests(reg: Registry) -> list[Finding]:
    """File khai báo lệnh CLI (`izumi.commands.json`): script có thật, lệnh con và mọi cờ có trong mã script."""
    import json as _json

    from .commands import Catalog

    cat = Catalog(reg)
    out: list[Finding] = []
    for svc in cat.services():
        path = cat.cli_manifest(svc)
        if path is None:
            continue
        rel_manifest = path.name
        if not path.is_file():
            out.append(Finding(svc.name, "cli", "fail", f"không có file khai báo {rel_manifest}", str(path)))
            continue
        try:
            doc = _json.loads(path.read_text(encoding="utf-8"))
        except ValueError as e:
            out.append(Finding(svc.name, "cli", "fail", f"{rel_manifest} lỗi JSON: {e}", rel_manifest))
            continue
        base = path.parent
        bad: list[str] = []
        for item in doc.get("commands") or []:
            name = item.get("name", "?")
            argv = list(item.get("argv") or [])
            cwd = base / str(item.get("cwd") or ".")
            script, after = None, []
            for i, tok in enumerate(argv):
                if not isinstance(tok, str):
                    continue
                if tok == "-m" and i + 1 < len(argv) and isinstance(argv[i + 1], str):
                    mod = cwd / argv[i + 1].replace(".", "/")
                    script = mod / "__main__.py" if mod.is_dir() else mod.with_suffix(".py")
                    after = argv[i + 2:]
                    break
                if tok.endswith((".py", ".ts", ".js", ".mjs")):
                    script, after = cwd / tok, argv[i + 1:]
                    break
            if script is None or not script.is_file():
                bad.append(f"{name}: không thấy script {script}")
                continue
            words = [t for t in after if isinstance(t, str) and not t.startswith("{")]
            words += [t.get(k) for t in after if isinstance(t, dict) for k in ("opt", "flag", "repeat") if t.get(k)]
            if script.name == "izumi_bin.py":
                missing = _missing_in_rust_cli(base, words)
            else:
                text = _read(script) or ""
                missing = [w for w in words if f'"{w}"' not in text and f"'{w}'" not in text]
            params = set((item.get("params") or {}))
            used = {t.get("pos") or t.get("param") for t in argv if isinstance(t, dict)}
            if missing:
                bad.append(f"{name}: {script.name} không có {', '.join(missing)}")
            if params - used:
                bad.append(f"{name}: tham số không dùng trong argv: {', '.join(sorted(params - used))}")
            if used - params:
                bad.append(f"{name}: argv dùng tham số chưa khai báo: {', '.join(sorted(used - params))}")
        n = len(doc.get("commands") or [])
        if bad:
            out.append(Finding(svc.name, "cli", "fail", f"{len(bad)}/{n} lệnh CLI lệch với script", "; ".join(bad[:6])))
        else:
            out.append(Finding(svc.name, "cli", "ok", f"{n} lệnh CLI khớp script", rel_manifest))
    return out


def check(reg: Registry, *, scan_code: bool = True) -> list[Finding]:
    out = _evidence(reg) + _mcp_entries(reg) + _commands(reg) + _cli_manifests(reg)
    if scan_code:
        out += _env_and_hardcoded(reg)
    return out


def summary(findings: list[Finding]) -> dict[str, int]:
    s = {"ok": 0, "warn": 0, "fail": 0}
    for f in findings:
        s[f.level] += 1
    return s
