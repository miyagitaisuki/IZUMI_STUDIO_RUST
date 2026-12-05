"""Khóa cache bước tts (Chặng 3 · Mục 3.2), chỉ dùng thư viện chuẩn.

Khóa = SHA-256 của JSON chuẩn hóa gồm: thân yêu cầu gửi textts (`POST /api/v1/dialogue`: văn bản đã chuyển
đổi, giọng/roles, tùy chọn, timing), từ điển cách đọc (`GET /api/v1/readings` -> `readings`) và từ điển của
engine (`aivis_dict`). Đổi bất kỳ thứ nào trong đó thì khóa đổi, nên không dùng lại file cũ.

Rust (`izumi_pipeline::tts::tts_key`) tính đúng công thức này; golden: tools/gen_tts_key_golden.py.
Quy ước chuẩn hóa (phải khớp Rust): khóa sắp xếp, không khoảng trắng, không escape ký tự không phải ASCII.
"""
from __future__ import annotations

import hashlib
import json

KEY_VERSION = "izumi-tts-v1"


def canonical_json(value) -> str:
    """JSON gọn, khóa sắp xếp, giữ nguyên chữ Nhật/Việt (ensure_ascii=False)."""
    return json.dumps(value, sort_keys=True, ensure_ascii=False, separators=(",", ":"))


def tts_key(body: dict, readings: dict, aivis_dict) -> str:
    """Khóa cache của một lần tổng hợp. `readings` là bảng 'từ: kana'; `aivis_dict` là danh sách từ điển engine."""
    payload = {"version": KEY_VERSION, "body": body, "readings": readings, "aivis_dict": aivis_dict}
    return hashlib.sha256(canonical_json(payload).encode("utf-8")).hexdigest()
