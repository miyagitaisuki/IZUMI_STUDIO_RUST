"""When to use each overlay / accent: the Director's menu (brief + storyboard gate).

The dicts below only hold descriptions. Which names exist comes from `guardrails`
(accents = files in `public/lottie/`), so a new asset shows up without editing this file.
"""
from __future__ import annotations

from typing import Any

from .guardrails import ACCENTS, OVERLAY_KINDS

OVERLAY_MENU: dict[str, str] = {
    "dust_particles": "bụi sáng nhẹ; giảng bảng phấn, hồi tưởng",
    "progress_pill": "nhãn tiến độ; danh sách thẻ / bài luyện nhiều mục",
    "cinema_letterbox": "viền điện ảnh; mở bài bằng tình huống, đoạn kịch tính",
    "white_flash": "chớp trắng; chuyển chặng, đổi thời điểm",
    "god_ray": "tia sáng; khoảnh khắc vỡ lẽ, lộ câu đinh",
    "luminous_ribbon": "dải sáng; tổng kết, chuyển sang phần mới",
    "speedlines": "vạch tốc độ; hook, bất ngờ, gấp gáp",
    "impact_flash": "chớp nhấn mạnh; lỗi sai nghiêm trọng, cú chốt",
    "camera_viewfinder": "khung máy quay; quan sát tình huống thực tế",
    "magical_transition": "chuyển cảnh phép màu; biến đổi dạng câu, ví dụ tưởng tượng",
    "grid_notebook": "giấy kẻ ô; CHỈ dùng trong slide giới thiệu ngữ pháp (grammar), không dùng trong cảnh ví dụ",
    "washi_paper": "giấy washi; văn hóa Nhật, thư từ trang trọng",
    "next_stop_hud": "hộp HUD terminal gõ chữ 'next: ...'; báo hiệu chuyển mục học mới",
    "line_badge": "huy hiệu tròn nảy spring kèm sóng ping; đánh dấu phân loại mục học (文法, 会話, N5...)",
    "shutter_flash": "Nháy màn trập máy ảnh 10 frame (mood: anime_dynamic / comic_pop) — chuyển ý sắc nét.",
    "eye_blink_reveal": "Chớp mắt mở cảnh điện ảnh (mood: storybook_watercolor) — mở đầu cảnh kể chuyện/hồi tưởng.",
    "chromatic_pulse": "Xung sắc sai nhẹ 14 frame (mood: anime_dynamic) — nhấn khoảnh khắc bất ngờ/cao trào.",
    "striped_iris_wipe": "Mở khung tròn anime (mood: comic_pop / anime_dynamic) — chuyển cảnh tình huống vui nhộn.",
}

ACCENT_MENU: dict[str, str] = {
    "check": "đáp án đúng",
    "cross": "đáp án sai",
    "stamp_ok": "đóng dấu câu dùng được",
    "stamp_ng": "đóng dấu câu cấm dùng",
    "star": "khen, mốc đạt được",
    "crown_perfect": "làm đúng hết, học xong bài",
    "confetti_burst": "ăn mừng cuối bài / câu khó đúng",
    "badge_sparkle": "ý hay, mẹo",
    "badge_heart": "lời khen ấm áp",
    "badge_aha": "vỡ lẽ",
    "badge_question": "đặt câu hỏi tu từ",
    "badge_thinking": "cho người xem suy nghĩ",
    "badge_exclaim": "lưu ý bất ngờ",
    "badge_angry": "nhân vật bực, lỗi thất lễ",
    "badge_sweat": "bối rối, lỡ lời",
    "badge_shy": "ngại ngùng, khó nói",
    "badge_sigh": "thở dài, thất vọng",
    "speech_typing": "đang soạn tin / chờ câu trả lời",
    "arrow_handdrawn_blue": "chỉ vào phần cần nhìn (BẮT BUỘC kèm accent_pos trúng mục tiêu trên bảng)",
    "underline_draw_blue": "gạch chân từ khóa (BẮT BUỘC kèm accent_pos trúng chữ trên bảng)",
    "circle_highlight_blue": "khoanh tròn trọng tâm (BẮT BUỘC kèm accent_pos trúng chữ trên bảng)",
    "arrow_handdrawn": "mũi tên (bản cũ; BẮT BUỘC kèm accent_pos)",
    "underline_draw": "gạch chân (bản cũ; BẮT BUỘC kèm accent_pos)",
    "circle_highlight": "khoanh tròn (bản cũ; BẮT BUỘC kèm accent_pos)",
    "swap_arrows": "biến đổi câu, so sánh hai chiều",
    "timer_ring": "đếm ngược 5 giây không số",
    "countdown_5s": "đếm ngược 5-4-3-2-1",
    "mic_speak": "mời người xem đọc theo",
    "audio_wave": "nghe mẫu phát âm",
    "tap_hand": "mời chọn đáp án",
    "swipe_up": "Short 9:16: mời vuốt",
    "water_ripple_loop": "nhấn nhẹ thương hiệu Izumi, đoạn lắng",
    "sparkle_ambient_loop": "phủ toàn khung ở tiêu đề / kết",
    "subscribe_cta_vi": "kêu gọi đăng ký ở cảnh kết",
}


NO_DESCRIPTION = "(chưa có mô tả: đoán theo tên, hoặc thêm vào `scripts/vislib/effects_menu.py`)"


def overlay_menu() -> dict[str, str]:
    return {k: OVERLAY_MENU.get(k, NO_DESCRIPTION) for k in OVERLAY_KINDS}


def accent_menu() -> dict[str, str]:
    return {k: ACCENT_MENU.get(k, NO_DESCRIPTION) for k in ACCENTS}


def scene_overlay_kinds(scene: dict[str, Any]) -> list[str]:
    raw = scene.get("overlay")
    items = raw if isinstance(raw, list) else [raw]
    return [x for x in items if isinstance(x, str) and x in OVERLAY_KINDS]


# DESIGN.md 3.3: full-frame particles stay off scenes the viewer has to read; bokeh/light video blends are removed.
PARTICLE_OVERLAYS = ("dust_particles",)
TEXT_HEAVY_COMPONENTS = ("email", "doc", "compare", "practice", "drills")


def ceiling_warnings(scenes: list[dict[str, Any]]) -> list[str]:
    """At most one overlay per scene (`progress_pill` aside); no particles on reading-heavy scenes; grid_notebook on grammar only."""
    out: list[str] = []
    for i, sc in enumerate(scenes, 1):
        kinds = [k for k in scene_overlay_kinds(sc) if k != "progress_pill"]
        if len(kinds) > 1:
            out.append(f"overlay: cảnh {i} có {len(kinds)} hiệu ứng ({', '.join(kinds)}), trần là 1")
        component = sc.get("main_component")
        if "grid_notebook" in kinds and component not in ("grammar", "chalkboard"):
            out.append(f"overlay: cảnh {i} ({component}) không phải slide giới thiệu ngữ pháp, không dùng 'grid_notebook'")
        particles = [k for k in kinds if k in PARTICLE_OVERLAYS]
        if component in TEXT_HEAVY_COMPONENTS and particles:
            out.append(f"overlay: cảnh {i} ({component}) nhiều chữ, không phủ hạt '{particles[0]}'")
    return out


def effect_warnings(scenes: list[dict[str, Any]]) -> list[str]:
    """Non-blocking hints when a storyboard leaves overlays / accents on default."""
    n = len(scenes)
    per_scene = [[k for k in scene_overlay_kinds(sc) if k != "progress_pill"] for sc in scenes]
    overlays = [kinds[0] for kinds in per_scene if kinds]
    accents = [sc.get("accent") for sc in scenes]
    used = [a for a in accents if a]
    out: list[str] = ceiling_warnings(scenes)
    if len(used) * 2 < n:
        out.append(f"accent: chỉ {len(used)}/{n} cảnh có sticker (mục tiêu >= 50%)")
    if len(overlays) * 2 < n:
        out.append(f"overlay: chỉ {len(overlays)}/{n} cảnh có hiệu ứng ngoài progress_pill (mục tiêu >= 50%)")
    if n >= 6 and len(set(used)) < 4:
        out.append(f"accent: chỉ {len(set(used))} loại (mục tiêu >= 4)")
    if n >= 6 and len(set(overlays)) < 3:
        out.append(f"overlay: chỉ {len(set(overlays))} loại (mục tiêu >= 3)")
    out += [f"accent: '{a}' lặp ở hai cảnh liền nhau (cảnh {i} và {i + 1})"
            for i, a in enumerate(accents) if i and a and a == accents[i - 1]]
    return out
