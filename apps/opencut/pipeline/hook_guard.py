#!/usr/bin/env python3
"""Claude Code PreToolUse / PostToolUse Guard Hook (`pipeline/hook_guard.py`).

Wired in `.claude/settings.json` for `Write|Edit` tools:
  - **PreToolUse**:
      If Claude tries to write/edit `<lesson_dir>/make_visuals.py` WITHOUT a valid, up-to-date
      `<lesson_dir>/build/.approved_hash` (matching `<lesson_dir>/storyboard.json`), returns
      **`exit code 2`** to hard-block the tool call and force returning to Stage 2 (Director).
  - **PostToolUse**:
      - After writing `<lesson_dir>/storyboard.json` -> automatically invokes `2_gate_director.py`.
        If FAIL, prints all Pydantic errors to `stderr` and returns **`exit code 2`** so Claude
        receives the feedback immediately in context and self-fixes.
      - After writing `<lesson_dir>/make_visuals.py` -> automatically invokes `3_gate_coder.py`.
        If FAIL, prints all AST violations to `stderr` and returns **`exit code 2`**.
  - For all unrelated files -> exits `0` immediately (< 10 ms).

Stdin JSON format (Claude Code Hooks spec):
  {
    "hook_event_name": "PreToolUse" | "PostToolUse",
    "tool_name": "Write" | "Edit" | "MultiEdit",
    "tool_input": { "file_path": "/abs/path/to/file" }
  }
"""
from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import re
import sys
from typing import Any

PIPELINE_DIR = Path(__file__).resolve().parent


def _load_module(name: str, filename: str):
    spec = importlib.util.spec_from_file_location(name, PIPELINE_DIR / filename)
    assert spec and spec.loader
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


def _extract_file_path(payload: dict[str, Any]) -> Path | None:
    tool_input = payload.get("tool_input") or {}
    if not isinstance(tool_input, dict):
        return None
    raw = tool_input.get("file_path") or tool_input.get("path") or tool_input.get("target_file")
    if not isinstance(raw, str) or not raw.strip():
        return None
    return Path(raw).resolve()


DIRECTOR_ONLY_FILES = ("y-tuong.md", "doi-chieu.md", "kich-ban-y-tuong-video.md")


CODER_AGENT = "video-coder"
# Lệnh shell quét hàng loạt có thể in nội dung file director mà không cần gõ tên file.
_SWEEP = re.compile(
    r"\*[^\s'\"]*\.md\b|(lessons|docs)/[^\s'\"]*\*(?![^\s'\"]*\.(json|png|txt|py|wav|mp4))"
    r"|\b(grep\s+(-\w*r|--recursive)|rg|select-string|findstr)\b[^|;&]*\b(lessons|docs)\b"
)


def _is_coder(payload: dict[str, Any]) -> bool:
    """Subagent `video-coder` (Claude Code gửi `agent_type`) hoặc phiên đặt IZUMI_ROLE=coder."""
    return payload.get("agent_type") == CODER_AGENT or os.environ.get("IZUMI_ROLE", "").lower() == "coder"


def _coder_sweeps_director_files(payload: dict[str, Any]) -> str:
    """Tìm kiếm/đọc hàng loạt chạm được file director. Trả về mô tả, hoặc chuỗi rỗng."""
    tool_input = payload.get("tool_input") or {}
    if not isinstance(tool_input, dict):
        return ""
    tool = payload.get("tool_name")
    if tool == "Grep":
        root = Path(tool_input.get("path") or payload.get("cwd") or ".")
        if root.is_dir():
            for pattern in ("y-tuong.md", "doi-chieu.md", "KICH-BAN-Y-TUONG-VIDEO.md"):
                if next(root.rglob(pattern), None):
                    return f"tìm trong thư mục có {pattern} (hãy chỉ rõ file hoặc thư mục hẹp hơn)"
    if tool in ("Bash", "PowerShell"):
        command = str(tool_input.get("command") or "").lower().replace("\\", "/")
        if _SWEEP.search(command):
            return "lệnh quét hàng loạt trong lessons/ hoặc docs/ (hãy gọi đúng tên file cần đọc)"
    return ""


def _coder_reads_director_file(payload: dict[str, Any]) -> str:
    """Trả về tên file director-only mà lời gọi công cụ chạm tới, hoặc chuỗi rỗng."""
    tool_input = payload.get("tool_input") or {}
    if not isinstance(tool_input, dict):
        return ""
    text = " ".join(str(v) for v in tool_input.values() if isinstance(v, (str, int, float))).lower()
    text = text.replace("\\", "/")
    for name in DIRECTOR_ONLY_FILES:
        if name in text:
            return name
    return ""


def handle_hook_event(payload: dict[str, Any]) -> tuple[int, str]:
    """Evaluate a Claude Code hook event. Returns `(exit_code, stderr_message)`."""
    event = str(payload.get("hook_event_name") or "")
    tool_name = str(payload.get("tool_name") or "")

    # --- Tách vai: phiên CODER (IZUMI_ROLE=coder) không được đọc ý tưởng của director ---
    if event == "PreToolUse" and _is_coder(payload):
        blocked = _coder_reads_director_file(payload) or _coder_sweeps_director_files(payload)
        if blocked:
            return 2, (
                f"[hook_guard] BLOCKED ({tool_name}): vai CODER không được đọc: {blocked}. "
                "Chỉ dựng theo storyboard.json + build/filtered_api_docs.md. "
                "Chỗ nào kịch bản chưa rõ thì ghi lại để director bổ sung, đừng đoán."
            )

    if tool_name and tool_name not in ("Write", "Edit", "MultiEdit", "NotebookEdit"):
        return 0, ""

    target = _extract_file_path(payload)
    if target is None:
        return 0, ""

    fname = target.name.lower()
    lesson_dir = target.parent

    # --- PreToolUse: Hard-block make_visuals.py unless storyboard.json is approved ---
    if event == "PreToolUse":
        if fname == "make_visuals.py":
            gate_coder = _load_module("gate_coder", "3_gate_coder.py")
            sb_path = lesson_dir / "storyboard.json"
            ok, reason, _ = gate_coder.check_approved_hash(lesson_dir, sb_path)
            if not ok:
                msg = (
                    f"[hook_guard] BLOCKED write to {target.name}: {reason}\n"
                    f"  Required flow: 1) `python pipeline/1_get_brief.py {lesson_dir}` -> "
                    f"2) write `{sb_path}` -> 3) `python pipeline/2_gate_director.py {sb_path}` (PASS) -> "
                    f"4) then edit `make_visuals.py`."
                )
                return 2, msg
        return 0, ""

    # --- PostToolUse: Auto-run Stage 2 on storyboard.json & Stage 3 on make_visuals.py ---
    if event == "PostToolUse":
        if fname == "storyboard.json" and target.exists():
            gate_dir = _load_module("gate_director", "2_gate_director.py")
            ok, errors, approval = gate_dir.validate_storyboard_file(target)
            if not ok:
                lines = [f"[hook_guard -> 2_gate_director] storyboard.json FAILED ({len(errors)} error(s)):"]
                lines.extend(f"  - {e}" for e in errors)
                lines.append("Fix all issues in storyboard.json before proceeding to make_visuals.py.")
                return 2, "\n".join(lines)
            return 0, ""

        if fname == "make_visuals.py" and target.exists():
            gate_coder = _load_module("gate_coder", "3_gate_coder.py")
            ok, errors, _ = gate_coder.audit_make_visuals(target, require_approval=True)
            if not ok:
                lines = [f"[hook_guard -> 3_gate_coder] make_visuals.py FAILED AST audit ({len(errors)} error(s)):"]
                lines.extend(f"  - {e}" for e in errors)
                lines.append("Fix all AST/storyboard violations in make_visuals.py.")
                return 2, "\n".join(lines)
            return 0, ""

    return 0, ""


def main() -> int:
    raw = sys.stdin.read()
    if not raw.strip():
        return 0
    try:
        payload = json.loads(raw)
    except json.JSONDecodeError:
        return 0
    if not isinstance(payload, dict):
        return 0

    code, err_msg = handle_hook_event(payload)
    if err_msg:
        print(err_msg, file=sys.stderr)
    return code


if __name__ == "__main__":
    raise SystemExit(main())
