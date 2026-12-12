"""Kiểm tra kịch bản trước khi tạo âm thanh: lỗi chặn việc tạo, cảnh báo chỉ để xem."""
from __future__ import annotations

import re
from pathlib import Path

from core.models import LineItem, Project, SfxItem
from core.parser import RUBY_RE, ruby_base, ruby_reading, to_plain
from core.paths import sfx_path

_KANJI = re.compile(r"[一-鿿々]")
_STRAY_PIPE_RUBY = re.compile(r"\{[^}]*\|[^}]*\}")

# Thuật ngữ ngôn ngữ học/sư phạm cấm dùng trong câu hỏi và kịch bản JLPT.
FORBIDDEN_LINGUISTIC_TERMS = (
    "主語",
    "目的語",
    "修飾語",
    "品詞",
    "活用形",
    "機能語",
    "受け手",
    "話し手",
    "反対語",
    "類義語",
)

# Ngưỡng độ dài khuyến nghị (ký tự plain) cho mỗi câu thoại theo cấp độ JLPT.
_MAX_CHARS_BY_LEVEL = {
    "N5": 45,
    "N4": 65,
    "N3": 90,
}


def lint_jlpt_lines(lines: list[dict], level: str | None = None) -> list[dict]:
    """Kiểm định chất lượng JLPT cho danh sách câu (từ parse_script hoặc LineItem).

    Trả về danh sách {id, level: error|warning, code, message}.
    """
    issues: list[dict] = []
    seen_readings: dict[str, set[str]] = {}
    max_chars = _MAX_CHARS_BY_LEVEL.get((level or "").upper())

    for ln in lines:
        item_id = ln.get("id", "L000")
        display = ln.get("display", "")
        plain = ln.get("plain") or to_plain(display)

        for term in FORBIDDEN_LINGUISTIC_TERMS:
            if term in plain:
                issues.append({
                    "id": item_id,
                    "level": "error",
                    "code": "forbidden_term",
                    "message": f"chứa thuật ngữ ngôn ngữ học cấm dùng trong đề JLPT: '{term}'",
                })

        # `………` là dấu lặng do ô trống `（　）` sinh ra khi gửi engine; viết tay sẽ
        # lẫn với khoảng lặng của ô trống nên phải dùng ô trống thay thế.
        if "………" in plain:
            issues.append({
                "id": item_id,
                "level": "warning",
                "code": "blank_pause_literal",
                "message": "dấu lặng '………' dành riêng cho ô trống; hãy viết （　） để engine tự chèn",
            })

        # Kiểm tra thẻ {漢字|かな} hoặc {...} bị sót không khớp RUBY_RE
        stripped = RUBY_RE.sub("", display)
        if _STRAY_PIPE_RUBY.search(stripped):
            issues.append({
                "id": item_id,
                "level": "warning",
                "code": "malformed_ruby",
                "message": "có cú pháp {...|...} chưa hợp lệ (phần trước '|' phải là Kanji, sau '|' là kana)",
            })

        for m in RUBY_RE.finditer(display):
            base = ruby_base(m)
            rd = ruby_reading(m)
            seen_readings.setdefault(base, set()).add(rd)

        if max_chars and len(plain) > max_chars:
            issues.append({
                "id": item_id,
                "level": "warning",
                "code": "line_too_long",
                "message": f"câu dài {len(plain)} ký tự, vượt mức khuyến nghị {level.upper()} ({max_chars} ký tự)",
            })

    for kanji, rds in seen_readings.items():
        if len(rds) > 1:
            issues.append({
                "id": "GLOBAL",
                "level": "warning",
                "code": "inconsistent_reading",
                "message": f"chữ Hán '{kanji}' có nhiều cách đọc khác nhau trong cùng bài: {', '.join(sorted(rds))}",
            })
    return issues


def lint_project(project: Project, base: Path, level: str | None = None) -> list[dict]:
    """Trả về danh sách {id, level: error|warning, message}."""
    issues: list[dict] = []
    line_dicts: list[dict] = []
    for it in project.items:
        if isinstance(it, SfxItem):
            if not sfx_path(it.path, base).is_file():
                issues.append({"id": it.id, "level": "error", "code": "missing_sfx",
                               "message": f"không tìm thấy file hiệu ứng: {it.path}"})
            continue
        if not isinstance(it, LineItem):
            continue
        if it.role not in project.roles:
            issues.append({"id": it.id, "level": "error", "code": "missing_role",
                           "message": f"vai [{it.role}] chưa khai báo trong roles.yaml"})
        if not it.tts_text.strip():
            issues.append({"id": it.id, "level": "error", "code": "empty_line", "message": "câu thoại trống"})
        unannotated = RUBY_RE.sub("", it.display)
        if _KANJI.search(unannotated):
            # Chữ Hán chưa có {かな}: chỉ nhắc, vì phần lớn trường hợp pyopenjtalk đọc đúng.
            issues.append({"id": it.id, "level": "warning", "code": "unannotated_kanji",
                           "message": "có chữ Hán chưa có cách đọc {かな}; nên kiểm tra"})
        line_dicts.append({"id": it.id, "display": it.display, "plain": it.plain})

    issues.extend(lint_jlpt_lines(line_dicts, level=level))
    return issues
