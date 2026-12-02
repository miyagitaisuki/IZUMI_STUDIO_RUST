#!/usr/bin/env python3
"""Stage 3 — Coder AST Gatekeeper (`pipeline/3_gate_coder.py`).

Statically audits `<lesson_dir>/make_visuals.py` using Python's `ast` module (never executes untrusted code):
  1. Valid Python syntax & mandatory import from `scripts.vislib`.
  2. Instantiates `Lesson(...)` and calls `.save(...)`.
  3. Rejects hardcoded hex colors (`#RRGGBB`) in visual component arguments (must use theme tones/presets).
  4. Rejects hardcoded numeric seconds (`start=3.2`, `duration=4.5`, `at_s=1.8`, `accent_at=1.5`) —
     must use Audio-First anchors (`L.audio.span(...)`, `L.audio.word(...)`, `L.audio.track(...)`) or cue indices.
  5. Rejects banned characters (`→`, `①..⑳`, half-width Katakana) inside `chalk("write", ...)`.
  6. When `<lesson_dir>/storyboard.json` is present:
     - Verifies `build/.approved_hash` exists and matches current `storyboard.json` SHA256.
     - Verifies every approved `main_component` is called in `make_visuals.py`.
     - Verifies total scene builder calls (`vn`, `conv`, `practice`, `dialogue`) >= storyboard scene count.

Usage:
  python pipeline/3_gate_coder.py lessons/minna-15/make_visuals.py
  python pipeline/3_gate_coder.py lessons/minna-15/make_visuals.py --hook
"""
from __future__ import annotations

import argparse
import ast
import hashlib
import json
from pathlib import Path
import re
import shutil
import subprocess
import sys
from typing import Any

REPO = Path(__file__).resolve().parent.parent
if str(REPO) not in sys.path:
    sys.path.insert(0, str(REPO))

from scripts.vislib.profiles import get_project_lane  # noqa: E402

_HEX_COLOR = re.compile(r"^#(?:[0-9a-fA-F]{3}|[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$")
_FORBIDDEN_TIMING_KWARGS = frozenset(
    {"start", "end", "duration", "start_s", "end_s", "duration_s", "at_s", "accent_at"}
)
_SCENE_BUILDER_METHODS = frozenset({"vn", "conv", "practice", "dialogue", "custom_scene"})
_BANNED_CHALK_WRITE = re.compile(r"[→←↑↓①-⑳\uff65-\uff9f]")

_IMPORT_SPEC_RE = re.compile(r"""(?:import\s+(?:[\s\S]*?\s+from\s+)?|export\s+[\s\S]*?\s+from\s+)['"]([^'"]+)['"]""")
_TSX_BLACKLIST: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("fs", re.compile(r"""\bfrom\s+['"](?:node:)?fs(?:/promises)?['"]|\brequire\(\s*['"](?:node:)?fs""")),
    ("node:*", re.compile(r"""['"]node:[^'"]+['"]""")),
    ("path", re.compile(r"""\bfrom\s+['"](?:node:)?path['"]|\brequire\(\s*['"](?:node:)?path""")),
    ("child_process", re.compile(r"""\bchild_process\b""")),
    ("os", re.compile(r"""\bfrom\s+['"](?:node:)?os['"]|\brequire\(\s*['"](?:node:)?os""")),
    ("http/https/net", re.compile(r"""\bfrom\s+['"](?:node:)?(?:http|https|net)['"]""")),
    ("fetch(", re.compile(r"""\bfetch\s*\(""")),
    ("XMLHttpRequest", re.compile(r"""\bXMLHttpRequest\b""")),
    ("WebSocket", re.compile(r"""\bWebSocket\b""")),
    ("eval(", re.compile(r"""\beval\s*\(""")),
    ("new Function", re.compile(r"""\bnew\s+Function\b""")),
    ("require(", re.compile(r"""\brequire\s*\(""")),
    ("dangerouslySetInnerHTML", re.compile(r"""\bdangerouslySetInnerHTML\b""")),
    ("window.open", re.compile(r"""\bwindow\.open\b""")),
    ("Math.random(", re.compile(r"""\bMath\.random\s*\(""")),
    ("setTimeout(", re.compile(r"""\bsetTimeout\s*\(""")),
    ("setInterval(", re.compile(r"""\bsetInterval\s*\(""")),
    ("requestAnimationFrame(", re.compile(r"""\brequestAnimationFrame\s*\(""")),
)
_RAW_FURI_RE = re.compile(r"[\u4e00-\u9fff]\{[^}]+\}")


def _call_name(node: ast.Call) -> str:
    if isinstance(node.func, ast.Name):
        return node.func.id
    if isinstance(node.func, ast.Attribute):
        return node.func.attr
    return ""


def _is_numeric_literal(node: ast.AST) -> bool:
    if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)) and not isinstance(node.value, bool):
        return True
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, (ast.UAdd, ast.USub)):
        return _is_numeric_literal(node.operand)
    return False


def _numeric_value(node: ast.AST) -> float | None:
    if isinstance(node, ast.Constant) and isinstance(node.value, (int, float)) and not isinstance(node.value, bool):
        return float(node.value)
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.USub):
        v = _numeric_value(node.operand)
        return -v if v is not None else None
    if isinstance(node, ast.UnaryOp) and isinstance(node.op, ast.UAdd):
        return _numeric_value(node.operand)
    return None


def _check_chalk_call(call: ast.Call, errors: list[str]) -> None:
    for arg in call.args:
        if isinstance(arg, ast.Tuple) and len(arg.elts) >= 2:
            kind_node, text_node = arg.elts[0], arg.elts[1]
            if (
                isinstance(kind_node, ast.Constant)
                and kind_node.value == "write"
                and isinstance(text_node, ast.Constant)
                and isinstance(text_node.value, str)
            ):
                bad = _BANNED_CHALK_WRITE.findall(text_node.value)
                if bad:
                    errors.append(
                        f"line {call.lineno}: chalk('write', ...) contains banned glyph(s) {sorted(set(bad))} "
                        f"in '{text_node.value[:24]}'"
                    )


def check_approved_hash(lesson_dir: Path, storyboard_path: Path) -> tuple[bool, str, dict[str, Any] | None]:
    """Verify `<lesson_dir>/build/.approved_hash` exists and matches current `storyboard.json` SHA256."""
    hash_path = lesson_dir / "build" / ".approved_hash"
    if not storyboard_path.exists():
        return False, f"missing storyboard.json at {storyboard_path}", None
    if not hash_path.exists():
        return False, f"missing {hash_path} — run `python pipeline/2_gate_director.py {storyboard_path}` first", None
    try:
        data = json.loads(hash_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        return False, f"corrupt .approved_hash: {exc}", None
    actual = hashlib.sha256(storyboard_path.read_bytes()).hexdigest()
    expected = data.get("storyboard_sha256")
    if actual != expected:
        return (
            False,
            f"storyboard.json changed since approval (expected {str(expected)[:12]}, got {actual[:12]}) — "
            f"re-run `python pipeline/2_gate_director.py {storyboard_path}`",
            data,
        )
    return True, "ok", data


def _is_allowed_tsx_import(spec: str) -> bool:
    if spec == "react" or spec.startswith("react/"):
        return True
    if spec == "remotion" or spec.startswith("@remotion/"):
        return True
    norm = spec.replace("\\", "/").removesuffix(".ts").removesuffix(".tsx")
    return (
        norm in ("custom-kit", "sketch-kit")
        or norm.endswith("/custom-kit")
        or norm.endswith("/sketch-kit")
    )


def _bun_exe() -> str:
    found = shutil.which("bun")
    if found:
        return found
    cand = Path.home() / ".proto" / "bin" / ("bun.exe" if sys.platform == "win32" else "bun")
    return str(cand) if cand.is_file() else "bun"


def _run_tsc_on_custom_scenes(lesson_dir: Path, tsx_files: list[Path]) -> tuple[bool, str]:
    intro_dir = REPO / "apps" / "intro"
    tsconfig_base = intro_dir / "tsconfig.json"
    custom_kit = intro_dir / "src" / "lesson" / "custom-kit.ts"
    sketch_kit = intro_dir / "src" / "lesson" / "sketch-kit.tsx"
    tmp_cfg = lesson_dir / "build" / ".tsconfig.custom_gate.json"
    tmp_cfg.parent.mkdir(parents=True, exist_ok=True)
    cfg = {
        "extends": str(tsconfig_base.resolve()),
        "compilerOptions": {
            "noEmit": True,
            "baseUrl": str(intro_dir.resolve()),
            "paths": {
                "custom-kit": [str(custom_kit.resolve())],
                "@lesson/custom-kit": [str(custom_kit.resolve())],
                "sketch-kit": [str(sketch_kit.resolve())],
                "@lesson/sketch-kit": [str(sketch_kit.resolve())],
            },
        },
        "include": [
            *[str(p.resolve()) for p in sorted((intro_dir / "src" / "types").glob("*.d.ts"))],
            *[str(p.resolve()) for p in tsx_files],
        ],
    }
    tmp_cfg.write_text(json.dumps(cfg, indent=2), encoding="utf-8")
    try:
        proc = subprocess.run(
            [_bun_exe(), "x", "tsc", "--noEmit", "-p", str(tmp_cfg)],
            cwd=str(intro_dir),
            capture_output=True,
            text=True,
            timeout=60,
        )
        if proc.returncode != 0:
            out = (proc.stdout + "\n" + proc.stderr).strip()
            return False, out[:1200]
        return True, ""
    except (OSError, subprocess.SubprocessError) as exc:
        return False, f"failed to run tsc: {exc}"
    finally:
        tmp_cfg.unlink(missing_ok=True)


def audit_custom_scenes(lesson_dir: Path, lane: str, *, run_tsc: bool = True) -> tuple[list[str], list[str], list[Path]]:
    """Statically audit `lessons/<ten>/custom_scenes/*.tsx` and run `tsc --noEmit`."""
    errors: list[str] = []
    warnings: list[str] = []
    custom_dir = lesson_dir / "custom_scenes"
    tsx_files = sorted(custom_dir.glob("*.tsx")) if custom_dir.is_dir() else []
    if not tsx_files:
        return errors, warnings, []

    if lane == "factory":
        errors.append("custom_scenes/*.tsx is forbidden when project.yaml sets lane='factory'")
        return errors, warnings, tsx_files

    for fp in tsx_files:
        src = fp.read_text(encoding="utf-8", errors="replace")
        for m in _IMPORT_SPEC_RE.finditer(src):
            spec = m.group(1)
            if not _is_allowed_tsx_import(spec):
                errors.append(
                    f"custom_scenes/{fp.name}: forbidden import '{spec}' "
                    "(only react, remotion, @remotion/*, custom-kit, and sketch-kit are allowed)"
                )
        for label, pat in _TSX_BLACKLIST:
            if pat.search(src):
                errors.append(f"custom_scenes/{fp.name}: forbidden API/pattern `{label}`")
        if "useVideoConfig" not in src:
            errors.append(f"custom_scenes/{fp.name}: must call `useVideoConfig()` for responsive 16:9 / 9:16 layout")
        if "data-audit-role=" not in src:
            errors.append(f"custom_scenes/{fp.name}: must include at least one `data-audit-role=` attribute")
        if _RAW_FURI_RE.search(src) and "<RubyText" not in src:
            warnings.append(
                f"custom_scenes/{fp.name}: found Kanji{{kana}} pattern without <RubyText — wrap with <RubyText text=... />"
            )

    if run_tsc and not errors:
        ok_tsc, tsc_out = _run_tsc_on_custom_scenes(lesson_dir, tsx_files)
        if not ok_tsc:
            errors.append(f"tsc --noEmit failed for custom_scenes:\n{tsc_out}")
    return errors, warnings, tsx_files


def audit_make_visuals(
    make_visuals_path: Path | str,
    *,
    storyboard_path: Path | str | None = None,
    require_approval: bool = True,
    run_tsc: bool = True,
) -> tuple[bool, list[str], dict[str, Any]]:
    """Run full AST audit on `make_visuals.py`. Returns `(ok, errors, stats)`."""
    mv = Path(make_visuals_path).resolve()
    lesson_dir = mv.parent
    errors: list[str] = []

    if not mv.exists():
        return False, [f"file not found: {mv}"], {}

    source = mv.read_text(encoding="utf-8", errors="replace")
    try:
        tree = ast.parse(source, filename=str(mv))
    except SyntaxError as exc:
        return False, [f"line {exc.lineno}: SyntaxError: {exc.msg}"], {}

    # Tách vai: make_visuals.py chỉ dựng theo storyboard.json, không dựa vào ý tưởng của director.
    for lineno, line in enumerate(source.splitlines(), 1):
        low = line.lower()
        if "y-tuong" in low or "y_tuong" in low or "doi-chieu" in low:
            errors.append(
                f"line {lineno}: tham chiếu file director-only (y-tuong/doi-chieu); "
                "coder chỉ dựng theo storyboard.json + build/filtered_api_docs.md"
            )

    has_vislib_import = False
    has_lesson_init = False
    has_save_call = False
    called_funcs: set[str] = set()
    scene_calls = 0
    custom_scene_calls = 0

    for node in ast.walk(tree):
        if isinstance(node, ast.Import):
            for alias in node.names:
                if alias.name == "scripts.vislib" or alias.name.startswith("scripts.vislib."):
                    has_vislib_import = True
        elif isinstance(node, ast.ImportFrom):
            mod = node.module or ""
            if mod == "scripts.vislib" or mod.startswith("scripts.vislib."):
                has_vislib_import = True

        elif isinstance(node, ast.Call):
            name = _call_name(node)
            if name:
                called_funcs.add(name)
            if name == "Lesson":
                has_lesson_init = True
            if name == "save":
                has_save_call = True
            if name in _SCENE_BUILDER_METHODS and isinstance(node.func, ast.Attribute):
                scene_calls += 1
                if name == "custom_scene":
                    custom_scene_calls += 1
            if name == "chalk":
                _check_chalk_call(node, errors)

            # Check hardcoded numeric seconds in timing kwargs (skip `short(...)` helper tuple start=(a,b))
            for kw in node.keywords:
                if kw.arg in _FORBIDDEN_TIMING_KWARGS and _is_numeric_literal(kw.value):
                    val = _numeric_value(kw.value)
                    # Allow explicit 0 on non-duration offsets only when clearly cue 0? No: forbid any non-zero float/int
                    # duration/start/at_s; forbid duration=0 too.
                    if kw.arg in ("duration", "duration_s") or (val is not None and val != 0.0):
                        errors.append(
                            f"line {kw.lineno}: hardcoded numeric timing `{kw.arg}={val}` in `{name}(...)` — "
                            f"use Audio-First `L.audio.span(...)` / `L.audio.word(...)` or cue index instead"
                        )

                # Check hardcoded hex color literals in call kwargs (e.g. color='#FF0000', bg='#123456')
                if isinstance(kw.value, ast.Constant) and isinstance(kw.value.value, str):
                    if _HEX_COLOR.match(kw.value.value.strip()):
                        errors.append(
                            f"line {kw.lineno}: hardcoded hex color `{kw.arg}='{kw.value.value}'` in `{name}(...)` — "
                            f"use vislib theme tones ('pink'|'navy'|'mint'|'sun'|'sky') or presets"
                        )

            # Also check positional hex color args in calls
            for arg in node.args:
                if isinstance(arg, ast.Constant) and isinstance(arg.value, str) and _HEX_COLOR.match(arg.value.strip()):
                    errors.append(
                        f"line {arg.lineno}: hardcoded hex color `'{arg.value}'` in `{name}(...)` — use theme tones/presets"
                    )

        elif isinstance(node, ast.Dict):
            for k, v in zip(node.keys, node.values):
                if isinstance(v, ast.Constant) and isinstance(v.value, str) and _HEX_COLOR.match(v.value.strip()):
                    key_label = k.value if isinstance(k, ast.Constant) else "?"
                    errors.append(
                        f"line {v.lineno}: hardcoded hex color `'{v.value}'` for dict key '{key_label}' — use theme tones"
                    )

    if not has_vislib_import:
        errors.append("missing mandatory import from `scripts.vislib` (e.g. `from scripts.vislib import *`)")
    if not has_lesson_init:
        errors.append("missing `Lesson(__file__, ...)` initialization")
    if not has_save_call:
        errors.append("missing `L.save(scenes, check=True, strict=True)` call")

    sb_path = Path(storyboard_path).resolve() if storyboard_path else (lesson_dir / "storyboard.json")
    approved_components: list[str] = []
    expected_scene_count = 0

    if sb_path.exists():
        if require_approval:
            ok_hash, reason, approval = check_approved_hash(lesson_dir, sb_path)
            if not ok_hash:
                errors.append(f"approval gate: {reason}")
            elif approval:
                approved_components = list(approval.get("approved_components") or [])
                expected_scene_count = int(approval.get("scene_count") or 0)
        if not approved_components:
            try:
                sb_raw = json.loads(sb_path.read_text(encoding="utf-8"))
                scenes_raw = sb_raw.get("scenes") or []
                expected_scene_count = len(scenes_raw)
                approved_components = sorted({str(s.get("main_component")) for s in scenes_raw if s.get("main_component")})
            except (OSError, ValueError):
                pass

        for comp in approved_components:
            if comp not in called_funcs:
                errors.append(
                    f"storyboard coverage: approved component `{comp}` is never called in `{mv.name}`"
                )
        if expected_scene_count > 0 and scene_calls < expected_scene_count:
            errors.append(
                f"storyboard coverage: found {scene_calls} scene call(s) (`L.vn`/`L.conv`/`L.practice`/`L.dialogue`), "
                f"but storyboard requires at least {expected_scene_count} scene(s)"
            )

    lane = get_project_lane(lesson_dir=lesson_dir)
    if custom_scene_calls > 0 and lane == "factory":
        errors.append("L.custom_scene(...) is forbidden when project.yaml sets lane='factory'")

    tsx_errors, tsx_warnings, tsx_files = audit_custom_scenes(lesson_dir, lane, run_tsc=run_tsc)
    errors.extend(tsx_errors)
    for w in tsx_warnings:
        print(f"[3_gate_coder warn] {w}", file=sys.stderr)

    custom_ratio = (custom_scene_calls / scene_calls) if scene_calls > 0 else 0.0
    if custom_scene_calls > 0 and custom_ratio > 0.65:
        print(
            f"[3_gate_coder info] custom_scene ratio {custom_scene_calls}/{scene_calls} ({custom_ratio:.0%}) > 65% target (50/50)",
            file=sys.stderr,
        )

    stats = {
        "file": str(mv),
        "lane": lane,
        "has_vislib_import": has_vislib_import,
        "has_lesson_init": has_lesson_init,
        "has_save_call": has_save_call,
        "scene_calls": scene_calls,
        "custom_scene_calls": custom_scene_calls,
        "custom_scene_ratio": round(custom_ratio, 3),
        "custom_tsx_count": len(tsx_files),
        "expected_scene_count": expected_scene_count,
        "called_components": sorted(called_funcs),
    }
    return len(errors) == 0, errors, stats


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("make_visuals", help="Path to <lesson_dir>/make_visuals.py")
    parser.add_argument("--storyboard", help="Optional explicit path to storyboard.json")
    parser.add_argument("--no-require-approval", action="store_true", help="Skip .approved_hash check")
    parser.add_argument("--hook", action="store_true", help="Exit with code 2 on failure (Claude Code hook protocol)")
    args = parser.parse_args(argv)

    ok, errors, stats = audit_make_visuals(
        args.make_visuals,
        storyboard_path=args.storyboard,
        require_approval=not args.no_require_approval,
    )
    if not ok:
        print(f"[3_gate_coder] FAIL ({len(errors)} error(s)) in {args.make_visuals}:", file=sys.stderr)
        for e in errors:
            print(f"  - {e}", file=sys.stderr)
        return 2 if args.hook else 1

    print(
        f"[3_gate_coder] PASS: {Path(args.make_visuals).name} "
        f"(scene_calls={stats.get('scene_calls', 0)}, expected>={stats.get('expected_scene_count', 0)})"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
