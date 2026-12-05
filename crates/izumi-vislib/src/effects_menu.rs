//! `effects_menu.py`: khi nào dùng overlay / accent (menu cho Director trong brief) và cảnh báo hiệu ứng của
//! storyboard (gate Director).
//!
//! Mức sàn là Python (golden `vislib_core/effects_menu/`): danh sách cảnh báo **bằng tuyệt đối** (chữ và thứ
//! tự). Tên overlay lấy từ [`OVERLAY_KINDS`]; tên accent đọc từ thư mục Lottie ([`crate::guardrails::accents`]),
//! nên asset mới hiện ra mà không phải sửa bảng mô tả.

use std::collections::BTreeSet;

use crate::error::VislibError;
use crate::guardrails::OVERLAY_KINDS;
use crate::py::{py_str, PyDict, PyValue};

/// Mô tả từng overlay (thứ tự như Python).
pub const OVERLAY_MENU: &[(&str, &str)] = &[
    ("dust_particles", "bụi sáng nhẹ; giảng bảng phấn, hồi tưởng"),
    ("progress_pill", "nhãn tiến độ; danh sách thẻ / bài luyện nhiều mục"),
    ("cinema_letterbox", "viền điện ảnh; mở bài bằng tình huống, đoạn kịch tính"),
    ("white_flash", "chớp trắng; chuyển chặng, đổi thời điểm"),
    ("god_ray", "tia sáng; khoảnh khắc vỡ lẽ, lộ câu đinh"),
    ("luminous_ribbon", "dải sáng; tổng kết, chuyển sang phần mới"),
    ("speedlines", "vạch tốc độ; hook, bất ngờ, gấp gáp"),
    ("impact_flash", "chớp nhấn mạnh; lỗi sai nghiêm trọng, cú chốt"),
    ("camera_viewfinder", "khung máy quay; quan sát tình huống thực tế"),
    ("magical_transition", "chuyển cảnh phép màu; biến đổi dạng câu, ví dụ tưởng tượng"),
    ("grid_notebook", "giấy kẻ ô; CHỈ dùng trong slide giới thiệu ngữ pháp (grammar), không dùng trong cảnh ví dụ"),
    ("washi_paper", "giấy washi; văn hóa Nhật, thư từ trang trọng"),
    ("next_stop_hud", "hộp HUD terminal gõ chữ 'next: ...'; báo hiệu chuyển mục học mới"),
    ("line_badge", "huy hiệu tròn nảy spring kèm sóng ping; đánh dấu phân loại mục học (文法, 会話, N5...)"),
    ("shutter_flash", "Nháy màn trập máy ảnh 10 frame (mood: anime_dynamic / comic_pop) — chuyển ý sắc nét."),
    ("eye_blink_reveal", "Chớp mắt mở cảnh điện ảnh (mood: storybook_watercolor) — mở đầu cảnh kể chuyện/hồi tưởng."),
    ("chromatic_pulse", "Xung sắc sai nhẹ 14 frame (mood: anime_dynamic) — nhấn khoảnh khắc bất ngờ/cao trào."),
    ("striped_iris_wipe", "Mở khung tròn anime (mood: comic_pop / anime_dynamic) — chuyển cảnh tình huống vui nhộn."),
];

/// Mô tả từng accent (sticker Lottie), thứ tự như Python.
pub const ACCENT_MENU: &[(&str, &str)] = &[
    ("check", "đáp án đúng"),
    ("cross", "đáp án sai"),
    ("stamp_ok", "đóng dấu câu dùng được"),
    ("stamp_ng", "đóng dấu câu cấm dùng"),
    ("star", "khen, mốc đạt được"),
    ("crown_perfect", "làm đúng hết, học xong bài"),
    ("confetti_burst", "ăn mừng cuối bài / câu khó đúng"),
    ("badge_sparkle", "ý hay, mẹo"),
    ("badge_heart", "lời khen ấm áp"),
    ("badge_aha", "vỡ lẽ"),
    ("badge_question", "đặt câu hỏi tu từ"),
    ("badge_thinking", "cho người xem suy nghĩ"),
    ("badge_exclaim", "lưu ý bất ngờ"),
    ("badge_angry", "nhân vật bực, lỗi thất lễ"),
    ("badge_sweat", "bối rối, lỡ lời"),
    ("badge_shy", "ngại ngùng, khó nói"),
    ("badge_sigh", "thở dài, thất vọng"),
    ("speech_typing", "đang soạn tin / chờ câu trả lời"),
    (
        "arrow_handdrawn_blue",
        "chỉ vào phần cần nhìn (BẮT BUỘC kèm accent_pos trúng mục tiêu trên bảng)",
    ),
    (
        "underline_draw_blue",
        "gạch chân từ khóa (BẮT BUỘC kèm accent_pos trúng chữ trên bảng)",
    ),
    (
        "circle_highlight_blue",
        "khoanh tròn trọng tâm (BẮT BUỘC kèm accent_pos trúng chữ trên bảng)",
    ),
    (
        "arrow_handdrawn",
        "mũi tên (bản cũ; BẮT BUỘC kèm accent_pos)",
    ),
    (
        "underline_draw",
        "gạch chân (bản cũ; BẮT BUỘC kèm accent_pos)",
    ),
    (
        "circle_highlight",
        "khoanh tròn (bản cũ; BẮT BUỘC kèm accent_pos)",
    ),
    ("swap_arrows", "biến đổi câu, so sánh hai chiều"),
    ("timer_ring", "đếm ngược 5 giây không số"),
    ("countdown_5s", "đếm ngược 5-4-3-2-1"),
    ("mic_speak", "mời người xem đọc theo"),
    ("audio_wave", "nghe mẫu phát âm"),
    ("tap_hand", "mời chọn đáp án"),
    ("swipe_up", "Short 9:16: mời vuốt"),
    ("water_ripple_loop", "nhấn nhẹ thương hiệu Izumi, đoạn lắng"),
    ("sparkle_ambient_loop", "phủ toàn khung ở tiêu đề / kết"),
    ("subscribe_cta_vi", "kêu gọi đăng ký ở cảnh kết"),
];

/// Mô tả cho tên chưa có trong bảng.
pub const NO_DESCRIPTION: &str =
    "(chưa có mô tả: đoán theo tên, hoặc thêm vào `scripts/vislib/effects_menu.py`)";

/// Overlay phủ hạt toàn khung (DESIGN.md 3.3: không phủ lên cảnh nhiều chữ).
pub const PARTICLE_OVERLAYS: &[&str] = &["dust_particles"];

/// Thành phần chính nhiều chữ, người xem phải đọc.
pub const TEXT_HEAVY_COMPONENTS: &[&str] = &["email", "doc", "compare", "practice", "drills"];

/// Overlay không tính vào trần "một hiệu ứng mỗi cảnh".
const PROGRESS_PILL: &str = "progress_pill";

fn lookup(table: &[(&str, &'static str)], name: &str) -> &'static str {
    table
        .iter()
        .find(|(k, _)| *k == name)
        .map_or(NO_DESCRIPTION, |(_, v)| *v)
}

/// `overlay_menu()`: `{kind: mô tả}` cho mọi tên trong [`OVERLAY_KINDS`].
pub fn overlay_menu() -> PyDict {
    OVERLAY_KINDS
        .iter()
        .map(|k| (*k, PyValue::from(lookup(OVERLAY_MENU, k))))
        .collect()
}

/// `accent_menu()`: `{accent: mô tả}` cho mọi accent có file Lottie (`accents`, đã sắp như Python).
pub fn accent_menu(accents: &[String]) -> PyDict {
    accents
        .iter()
        .map(|k| (k.as_str(), PyValue::from(lookup(ACCENT_MENU, k))))
        .collect()
}

/// `scene.get(key)` của Python: `scene` phải là dict.
fn scene_get<'a>(scene: &'a PyValue, key: &str) -> Result<Option<&'a PyValue>, VislibError> {
    match scene {
        PyValue::Dict(d) => Ok(d.get(key)),
        other => Err(VislibError::attribute_error(format!(
            "'{}' object has no attribute 'get'",
            other.type_name()
        ))),
    }
}

/// `scene_overlay_kinds(scene)`: tên overlay hợp lệ của cảnh (chuỗi hoặc list chuỗi trong `overlay`).
///
/// Ownership: trả chuỗi mượn từ `scene`. Complexity: O(số overlay × số tên).
///
/// # Errors
///
/// `AttributeError` khi `scene` không phải dict (Python gọi `scene.get`).
pub fn scene_overlay_kinds(scene: &PyValue) -> Result<Vec<&str>, VislibError> {
    let raw = scene_get(scene, "overlay")?;
    let items: &[PyValue] = match raw {
        Some(PyValue::List(items)) => items,
        Some(other) => std::slice::from_ref(other),
        None => &[],
    };
    Ok(items
        .iter()
        .filter_map(PyValue::as_str)
        .filter(|x| OVERLAY_KINDS.contains(x))
        .collect())
}

/// Overlay của cảnh trừ `progress_pill`.
fn counted_kinds(scene: &PyValue) -> Result<Vec<&str>, VislibError> {
    let mut kinds = scene_overlay_kinds(scene)?;
    kinds.retain(|k| *k != PROGRESS_PILL);
    Ok(kinds)
}

/// `x in (...)` của Python trên một bộ chuỗi (so bằng `==`).
fn in_strs(value: &PyValue, set: &[&str]) -> bool {
    value.as_str().is_some_and(|s| set.contains(&s))
}

/// `ceiling_warnings(scenes)`: tối đa một overlay mỗi cảnh (`progress_pill` không tính); không phủ hạt lên cảnh
/// nhiều chữ; `grid_notebook` chỉ trên slide ngữ pháp.
///
/// Ownership: mượn `scenes`, trả chuỗi mới. Complexity: O(số cảnh × số overlay).
///
/// # Errors
///
/// `AttributeError` khi có cảnh không phải dict.
pub fn ceiling_warnings(scenes: &[PyValue]) -> Result<Vec<String>, VislibError> {
    let mut out = Vec::new();
    for (i, sc) in (1_usize..).zip(scenes) {
        let kinds = counted_kinds(sc)?;
        if kinds.len() > 1 {
            out.push(format!(
                "overlay: cảnh {i} có {} hiệu ứng ({}), trần là 1",
                kinds.len(),
                kinds.join(", ")
            ));
        }
        let component = scene_get(sc, "main_component")?.unwrap_or(&PyValue::None);
        if kinds.contains(&"grid_notebook") && !in_strs(component, &["grammar", "chalkboard"]) {
            out.push(format!(
                "overlay: cảnh {i} ({}) không phải slide giới thiệu ngữ pháp, không dùng 'grid_notebook'",
                py_str(component)
            ));
        }
        let particle = kinds.iter().find(|k| PARTICLE_OVERLAYS.contains(k));
        if let (true, Some(particle)) = (in_strs(component, TEXT_HEAVY_COMPONENTS), particle) {
            out.push(format!(
                "overlay: cảnh {i} ({}) nhiều chữ, không phủ hạt '{particle}'",
                py_str(component)
            ));
        }
    }
    Ok(out)
}

/// `len(set(values))` theo phép băm Python (`1 == 1.0 == True` là một phần tử).
fn distinct_count(values: &[&PyValue]) -> Result<usize, VislibError> {
    let mut seen: Vec<&PyValue> = Vec::with_capacity(values.len());
    for v in values {
        if !v.is_hashable() {
            return Err(VislibError::type_error(format!(
                "unhashable type: '{}'",
                v.type_name()
            )));
        }
        if !seen.iter().any(|s| s.py_eq(v)) {
            seen.push(v);
        }
    }
    Ok(seen.len())
}

/// `effect_warnings(scenes)`: gợi ý (không chặn) khi storyboard để overlay / accent ở mức mặc định, gồm cả
/// [`ceiling_warnings`] ở đầu.
///
/// Ownership: mượn `scenes`, trả chuỗi mới. Complexity: O(n²) trên số loại accent (n nhỏ: số cảnh).
///
/// # Errors
///
/// `AttributeError` khi có cảnh không phải dict; `TypeError` khi có từ 6 cảnh và một accent không băm được
/// (list/dict), như `set(used)` của Python.
pub fn effect_warnings(scenes: &[PyValue]) -> Result<Vec<String>, VislibError> {
    let n = scenes.len();
    let mut overlays: Vec<&str> = Vec::new();
    for sc in scenes {
        if let Some(first) = counted_kinds(sc)?.first() {
            overlays.push(first);
        }
    }
    let accents: Vec<&PyValue> = scenes
        .iter()
        .map(|sc| scene_get(sc, "accent").map(|a| a.unwrap_or(&PyValue::None)))
        .collect::<Result<_, _>>()?;
    let used: Vec<&PyValue> = accents.iter().copied().filter(|a| a.truthy()).collect();
    let mut out = ceiling_warnings(scenes)?;
    if used.len() * 2 < n {
        out.push(format!(
            "accent: chỉ {}/{n} cảnh có sticker (mục tiêu >= 50%)",
            used.len()
        ));
    }
    if overlays.len() * 2 < n {
        out.push(format!(
            "overlay: chỉ {}/{n} cảnh có hiệu ứng ngoài progress_pill (mục tiêu >= 50%)",
            overlays.len()
        ));
    }
    if n >= 6 {
        let kinds = distinct_count(&used)?;
        if kinds < 4 {
            out.push(format!("accent: chỉ {kinds} loại (mục tiêu >= 4)"));
        }
        let overlay_kinds = overlays.iter().collect::<BTreeSet<_>>().len();
        if overlay_kinds < 3 {
            out.push(format!("overlay: chỉ {overlay_kinds} loại (mục tiêu >= 3)"));
        }
    }
    for (i, pair) in (1_usize..).zip(accents.windows(2)) {
        if let [prev, a] = pair {
            if a.truthy() && a.py_eq(prev) {
                out.push(format!(
                    "accent: '{}' lặp ở hai cảnh liền nhau (cảnh {i} và {})",
                    py_str(a),
                    i + 1
                ));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(pairs: &[(&str, PyValue)]) -> PyValue {
        PyValue::Dict(pairs.iter().map(|(k, v)| (*k, v.clone())).collect())
    }

    #[test]
    fn overlay_menu_covers_every_kind() {
        let menu = overlay_menu();
        assert_eq!(menu.len(), OVERLAY_KINDS.len());
        assert!(menu.keys().zip(OVERLAY_KINDS).all(|(a, b)| a == *b));
    }

    #[test]
    fn accent_menu_marks_unknown() {
        let menu = accent_menu(&["check".into(), "lạ".into()]);
        assert_eq!(menu.get("lạ"), Some(&PyValue::from(NO_DESCRIPTION)));
    }

    #[test]
    fn kinds_filters_unknown_and_non_str() {
        let sc = scene(&[(
            "overlay",
            PyValue::List(vec!["god_ray".into(), "x".into(), PyValue::Int(3)]),
        )]);
        assert_eq!(scene_overlay_kinds(&sc).unwrap(), ["god_ray"]);
        assert_eq!(
            scene_overlay_kinds(&PyValue::from("x"))
                .unwrap_err()
                .py_exception_type(),
            Some("AttributeError")
        );
    }

    #[test]
    fn effect_warnings_contain_ceiling_warnings() {
        let sc = scene(&[(
            "overlay",
            PyValue::List(vec!["god_ray".into(), "speedlines".into()]),
        )]);
        let scenes = vec![sc; 3];
        let ceiling = ceiling_warnings(&scenes).unwrap();
        let all = effect_warnings(&scenes).unwrap();
        assert_eq!(&all[..ceiling.len()], ceiling.as_slice());
    }

    #[test]
    fn empty_storyboard_has_no_warning() {
        assert!(effect_warnings(&[]).unwrap().is_empty());
    }
}
