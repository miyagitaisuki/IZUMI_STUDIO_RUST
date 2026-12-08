//! Luật gate Director cho `storyboard.json` theo schema của gate Python
//! (`apps/opencut/pipeline/2_gate_director.py`, Pydantic `Storyboard` / `StoryboardScene`).
//!
//! Đã port: enum (component, level, aspect, lane), overlay bị cấm, `scene_id` trùng, khoá thời gian cứng,
//! neo `anchor`/`cue_start`, định dạng `source`, `bgm`, `role`, `accent_duration` > 0, tối thiểu 2 cảnh,
//! luật lane `factory`,
//! `accent` (theo danh sách Lottie trên đĩa), độ dài dòng/furigana theo cấp JLPT và luật bài 4/8.
//!
//! Đã port kế thừa `level/profile/aspect` từ `project.yaml` khi thiếu trường trong storyboard.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde::Deserialize;
use serde_json::{Map, Value};

use crate::hash::strip_bom;
use crate::jp_text::{
    bare_lesson_number, has_broken_furigana, has_unannotated_kanji, is_vietnamese, ruby_bases,
    strip_furigana,
};
use crate::report::GateViolation;

const FILE: &str = "storyboard.json";

/// Thành phần chính cho phép (`ComponentName` bên Python).
pub const ALLOWED_COMPONENTS: &[&str] = &[
    "cards",
    "doc",
    "chalkboard",
    "kaiwa",
    "drills",
    "compare",
    "email",
    "grammar",
    "chart",
    "title_card",
    "image_scene",
    "practice",
    "dialogue",
    "vn",
    "custom_scene",
];

/// Overlay đã bỏ. Khớp `DEPRECATED_OVERLAY_KINDS` trong `apps/opencut/scripts/vislib/guardrails.py`;
/// nếu sửa bên Python phải sửa cả ở đây (parity test sẽ báo khi lệch).
const DEPRECATED_OVERLAY_KINDS: &[&str] = &["sunbeam_diagonal", "light_leak_warm", "sparkle_dust"];

/// Khoá thời gian cứng bị cấm, khớp `FORBIDDEN_TIME_KEYS` bên Python.
const FORBIDDEN_TIME_KEYS: &[&str] = &[
    "start_s",
    "end_s",
    "duration_s",
    "duration",
    "start_sec",
    "end_sec",
];

const LANES: &[&str] = &["creative", "factory"];
const LEVELS: &[&str] = &["N5", "N4", "N3", "N2", "N1"];
const ASPECTS: &[&str] = &["16:9", "9:16"];
/// `SceneRole` bên Python: vai của cảnh trong cấu trúc bài.
const ROLES: &[&str] = &["hook", "content", "quiz", "recap", "cta"];
const BGM_MAX_CHARS: usize = 48;

/// `LEVEL_PRESETS` trong `scripts/vislib/profiles.py`: (giới hạn ký tự mỗi dòng, có bắt buộc furigana).
/// Python chỉ bắt buộc furigana khi `furigana is True` (N5, N4, N3); N2/N1 chỉ cần với Kanji hiếm.
fn level_preset(level: &str) -> (usize, bool) {
    match level {
        "N5" | "N4" => (25, true),
        "N3" => (30, true),
        _ => (36, false),
    }
}

/// `VI_TITLE_MAX` trong `scripts/vislib/guardrails.py`: giới hạn dòng tiêu đề tiếng Việt.
const VI_TITLE_MAX: usize = 42;
/// Các tiền tố accent cần `accent_pos` (Python: `arrow_`, `underline_`, `circle_`).
const POINTER_PREFIXES: &[&str] = &["arrow_", "underline_", "circle_"];

/// Khớp `SOURCE_RE` bên Python: `<SÁCH>-<bài>[-<trang/mục>]`, vd `MNN-L12-p3`.
static SOURCE_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[A-Z][A-Z0-9]*(-[A-Za-z0-9]+){1,3}$").expect("regex hằng hợp lệ")
});

/// Chuỗi hoặc đối tượng JSON (Python: `str | dict`). Dùng cho các trường mô tả tự do như `image_prompt`.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum StringOrObject {
    Text(String),
    Object(Map<String, Value>),
}

impl StringOrObject {
    /// Python `not value`: chuỗi rỗng hoặc dict rỗng.
    fn is_falsy(&self) -> bool {
        match self {
            Self::Text(s) => s.is_empty(),
            Self::Object(o) => o.is_empty(),
        }
    }
}

/// Dùng với `#[serde(default, deserialize_with = "present")]`: trường vắng mặt thì là `None`,
/// nhưng trường có mặt mà là `null` hoặc sai kiểu thì LỖI (Pydantic không cho `null` ở trường không `Optional`).
fn present<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(deserializer).map(Some)
}

/// `overlay` là chuỗi hoặc danh sách chuỗi (Python: `str | list[str] | None`).
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub enum Overlay {
    One(String),
    Many(Vec<String>),
}

#[derive(Debug, Deserialize)]
pub struct SceneSpec {
    #[serde(default)]
    pub scene_id: String,
    #[serde(default)]
    pub background: String,
    #[serde(default)]
    pub main_component: String,
    #[serde(default)]
    pub overlay: Option<Overlay>,
    #[serde(default)]
    pub anchor: Option<String>,
    #[serde(default)]
    pub cue_start: Option<i64>,
    #[serde(default)]
    pub cue_end: Option<i64>,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub accent_pos: Option<StringOrObject>,
    #[serde(default)]
    pub accent_anchor: Option<String>,
    #[serde(default)]
    pub custom_component: Option<String>,
    #[serde(default)]
    pub outfit: Option<String>,
    #[serde(default)]
    pub creative_direction: Option<StringOrObject>,
    #[serde(default)]
    pub image_prompt: Option<StringOrObject>,
    #[serde(default)]
    pub image_prompts: Vec<StringOrObject>,
    #[serde(default)]
    pub sfx_prompts: Vec<StringOrObject>,
    #[serde(default, deserialize_with = "present")]
    pub notes: Option<String>,
    /// Python: `accent_duration: float | None` với `gt=0`.
    #[serde(default)]
    pub accent_duration: Option<f64>,
    #[serde(default)]
    pub role: Option<String>,
    #[serde(default)]
    pub text_lines: Vec<String>,
    /// Các trường khác (Python `extra="allow"`), dùng để tìm khoá thời gian cứng.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Debug, Deserialize)]
pub struct StoryboardFile {
    #[serde(default, deserialize_with = "present")]
    pub lesson_id: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub lane: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub level: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub aspect: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub profile: Option<String>,
    #[serde(default, deserialize_with = "present")]
    pub style_recipe: Option<String>,
    #[serde(default)]
    pub creative_direction: Option<Map<String, Value>>,
    #[serde(default)]
    pub bgm: Option<Value>,
    pub scenes: Vec<SceneSpec>,
}

/// `true` khi JSON có dạng schema Python (để chọn luật Python thay vì luật kế hoạch Director cũ).
pub fn looks_like_storyboard(raw: &Value) -> bool {
    let Some(obj) = raw.as_object() else {
        return false;
    };
    if obj.contains_key("lesson_id") {
        return true;
    }
    obj.get("scenes")
        .and_then(Value::as_array)
        .is_some_and(|scenes| {
            scenes
                .iter()
                .any(|sc| sc.get("scene_id").is_some() || sc.get("main_component").is_some())
        })
}

/// Giá trị mặc định kế thừa từ `project.yaml` khi `storyboard.json` không khai báo tường minh.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ProjectDefaults {
    pub level: Option<String>,
    pub profile: Option<String>,
    pub aspect: Option<String>,
}

/// Đọc `storyboard.json` theo schema Python. Trả về số cảnh và danh sách vi phạm.
pub fn validate_storyboard_text(
    raw: &str,
    accents: Option<&HashSet<String>>,
) -> (usize, Vec<GateViolation>) {
    validate_storyboard_text_with_defaults(raw, accents, None)
}

/// Đọc `storyboard.json` theo schema Python kèm giá trị kế thừa từ `project.yaml`.
pub fn validate_storyboard_text_with_defaults(
    raw: &str,
    accents: Option<&HashSet<String>>,
    defaults: Option<&ProjectDefaults>,
) -> (usize, Vec<GateViolation>) {
    let file = match serde_json::from_str::<StoryboardFile>(strip_bom(raw)) {
        Ok(file) => file,
        Err(err) => {
            return (
                0,
                vec![schema_error(format!(
                    "Invalid storyboard.json schema: {err}"
                ))],
            );
        }
    };
    let scene_count = file.scenes.len();
    (
        scene_count,
        validate_storyboard_with_defaults(&file, accents, defaults),
    )
}

fn schema_error(message: impl Into<String>) -> GateViolation {
    GateViolation::error(
        "DIR_SB_SCHEMA",
        Some(FILE.to_string()),
        None,
        None,
        message,
        Some("Sửa storyboard.json theo schema của 2_gate_director.py"),
    )
}

fn field_error(
    code: &'static str,
    message: impl Into<String>,
    hint: Option<&str>,
) -> GateViolation {
    GateViolation::error(code, Some(FILE.to_string()), None, None, message, hint)
}

fn is_deprecated_overlay(item: &str) -> bool {
    let low = item.trim().to_lowercase();
    low.starts_with("bokeh_") || DEPRECATED_OVERLAY_KINDS.contains(&low.as_str())
}

fn check_overlay(idx: usize, overlay: Option<&Overlay>, out: &mut Vec<GateViolation>) {
    match overlay {
        None => {}
        Some(Overlay::One(text)) => {
            if text.trim().is_empty() {
                out.push(field_error(
                    "DIR_SB_OVERLAY",
                    format!("scenes[{idx}]: layer 3 `overlay` phải khác rỗng"),
                    Some("vd 'dust_particles', 'danmaku', 'sfx:whoosh'"),
                ));
            } else if is_deprecated_overlay(text) {
                out.push(field_error(
                    "DIR_SB_OVERLAY",
                    format!("scenes[{idx}]: overlay '{text}' đã bỏ và bị cấm"),
                    None,
                ));
            }
        }
        Some(Overlay::Many(items)) => {
            let non_empty: Vec<&String> = items.iter().filter(|s| !s.trim().is_empty()).collect();
            if non_empty.is_empty() {
                out.push(field_error(
                    "DIR_SB_OVERLAY",
                    format!("scenes[{idx}]: danh sách `overlay` phải có ít nhất một mục khác rỗng"),
                    None,
                ));
            }
            for item in non_empty {
                if is_deprecated_overlay(item) {
                    out.push(field_error(
                        "DIR_SB_OVERLAY",
                        format!("scenes[{idx}]: overlay '{item}' đã bỏ và bị cấm"),
                        None,
                    ));
                }
            }
        }
    }
}

/// Tên accent hợp lệ, đọc từ `apps/intro/public/lottie/*.json` (Python: `ACCENTS`).
/// Trả về `None` nếu không tìm thấy thư mục (khi đó luật accent không chạy, có cảnh báo).
/// Tìm theo tổ tiên của thư mục bài, hoặc biến môi trường `IZUMI_LOTTIE_DIR`.
pub fn load_accent_names(lesson_dir: &Path) -> Option<HashSet<String>> {
    let dir = std::env::var_os("IZUMI_LOTTIE_DIR")
        .map(PathBuf::from)
        .filter(|p| p.is_dir())
        .or_else(|| {
            let start =
                std::fs::canonicalize(lesson_dir).unwrap_or_else(|_| lesson_dir.to_path_buf());
            start.ancestors().find_map(|anc| {
                [
                    anc.join("apps/intro/public/lottie"),
                    anc.join("apps/opencut/apps/intro/public/lottie"),
                ]
                .into_iter()
                .find(|p| p.is_dir())
            })
        })?;
    let entries = std::fs::read_dir(dir).ok()?;
    Some(
        entries
            .filter_map(Result::ok)
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".json").map(str::to_string)
            })
            .collect(),
    )
}

/// Python `if not self.accent_pos`: thiếu, rỗng hoặc falsy.
fn is_falsy(v: Option<&StringOrObject>) -> bool {
    v.is_none_or(StringOrObject::is_falsy)
}

fn check_accent(
    idx: usize,
    sc: &SceneSpec,
    accents: Option<&HashSet<String>>,
    out: &mut Vec<GateViolation>,
) {
    let Some(accent) = sc.accent.as_deref() else {
        return;
    };
    let Some(known) = accents else {
        // Fail-closed: Python `ACCENTS` (guardrails.py) crash khi thiếu thư mục Lottie,
        // nên Rust không được bỏ qua accent mà chỉ cảnh báo (fail-open). Chặn bài.
        out.push(field_error(
            "DIR_SB_ACCENT_UNCHECKED",
            format!(
                "scenes[{idx}] ({}): không tìm thấy apps/intro/public/lottie nên không kiểm được accent '{accent}'",
                sc.scene_id
            ),
            Some("Đặt IZUMI_LOTTIE_DIR trỏ tới thư mục lottie, hoặc chạy gate trong repo IZUMI_STUDIO_RUST"),
        ));
        return;
    };
    if !known.contains(accent) {
        out.push(field_error(
            "DIR_SB_ACCENT",
            format!(
                "scenes[{idx}] ({}): accent '{accent}' không có trong lottie",
                sc.scene_id
            ),
            Some("Xem danh sách trong apps/opencut/apps/intro/public/lottie"),
        ));
    } else if POINTER_PREFIXES.iter().any(|p| accent.starts_with(p))
        && is_falsy(sc.accent_pos.as_ref())
    {
        out.push(field_error(
            "DIR_SB_ACCENT",
            format!(
                "scenes[{idx}] ({}): accent con trỏ '{accent}' cần `accent_pos` để trỏ vào mục trên bảng",
                sc.scene_id
            ),
            None,
        ));
    }
}

/// Luật độ dài dòng, furigana bắt buộc (N5–N3), furigana gãy và luật bài 4/8 (Python `Storyboard`).
fn check_text_lines(idx: usize, sc: &SceneSpec, level: &str, out: &mut Vec<GateViolation>) {
    let (max_chars, require_furi) = level_preset(level);
    for (li, raw_line) in sc.text_lines.iter().enumerate() {
        let plain = strip_furigana(raw_line);
        let limit = if is_vietnamese(raw_line) {
            VI_TITLE_MAX
        } else {
            max_chars
        };
        let len = plain.chars().count();
        if len > limit {
            out.push(field_error(
                "DIR_SB_TEXT",
                format!("scenes[{idx}].text_lines[{li}]: dài {len} ký tự, vượt giới hạn {level} ({limit})"),
                None,
            ));
        }
        if require_furi && has_unannotated_kanji(raw_line) {
            out.push(field_error(
                "DIR_SB_FURIGANA",
                format!("scenes[{idx}].text_lines[{li}]: cấp {level} cần furigana cho Kanji: '{raw_line}'"),
                Some("Viết `漢字{かな}` hoặc `{漢字|かな}`"),
            ));
        }
        if has_broken_furigana(raw_line) {
            out.push(field_error(
                "DIR_SB_FURIGANA",
                format!("scenes[{idx}].text_lines[{li}]: furigana gãy sau kana: '{raw_line}'"),
                Some("Đặt {cách đọc} ngay sau Kanji"),
            ));
        }
        if bare_lesson_number(&ruby_bases(raw_line)) {
            out.push(field_error(
                "DIR_SB_TEXT",
                format!("scenes[{idx}].text_lines[{li}]: số bài không có '第' trong '{raw_line}'"),
                Some("Thêm '第' trước số bài (第四課), nếu không AivisTTS đọc sai"),
            ));
        }
    }
}

fn check_scene(
    idx: usize,
    sc: &SceneSpec,
    level: &str,
    accents: Option<&HashSet<String>>,
    out: &mut Vec<GateViolation>,
) {
    check_text_lines(idx, sc, level, out);
    check_accent(idx, sc, accents, out);
    if sc.scene_id.trim().is_empty() {
        out.push(field_error(
            "DIR_SB_FIELD",
            format!("scenes[{idx}]: `scene_id` phải khác rỗng"),
            None,
        ));
    }
    if sc.background.trim().is_empty() {
        out.push(field_error(
            "DIR_SB_FIELD",
            format!(
                "scenes[{idx}] ({}): `background` phải khác rỗng",
                sc.scene_id
            ),
            None,
        ));
    }
    if !ALLOWED_COMPONENTS.contains(&sc.main_component.as_str()) {
        out.push(field_error(
            "DIR_SB_COMPONENT",
            format!(
                "scenes[{idx}] ({}): main_component '{}' không nằm trong danh sách cho phép",
                sc.scene_id, sc.main_component
            ),
            Some("Dùng một component trong vislib hoặc custom_scene"),
        ));
    }

    check_overlay(idx, sc.overlay.as_ref(), out);

    if let Some(role) = sc.role.as_deref().filter(|r| !ROLES.contains(r)) {
        out.push(field_error(
            "DIR_SB_FIELD",
            format!(
                "scenes[{idx}] ({}): `role` '{role}' không hợp lệ (hook | content | quiz | recap | cta)",
                sc.scene_id
            ),
            None,
        ));
    }
    // JSON không biểu diễn được NaN nên `<= 0.0` là đủ.
    if let Some(duration) = sc.accent_duration.filter(|d| *d <= 0.0) {
        out.push(field_error(
            "DIR_SB_FIELD",
            format!(
                "scenes[{idx}] ({}): `accent_duration` ({duration}) phải > 0",
                sc.scene_id
            ),
            None,
        ));
    }

    for key in FORBIDDEN_TIME_KEYS {
        if sc.extra.get(*key).is_some_and(|v| !v.is_null()) {
            out.push(GateViolation::error(
                "DIR_SB_TIMING",
                Some(FILE.to_string()),
                None,
                None,
                format!(
                    "scenes[{idx}] ({}): khoá thời gian cứng '{key}' bị cấm",
                    sc.scene_id
                ),
                Some("Dùng neo `anchor` hoặc `cue_start` thay cho số giây"),
            ));
        }
    }
    let has_anchor = sc.anchor.as_deref().is_some_and(|a| !a.is_empty());
    if !has_anchor && sc.cue_start.is_none() {
        out.push(GateViolation::error(
            "DIR_SB_TIMING",
            Some(FILE.to_string()),
            None,
            None,
            format!(
                "scenes[{idx}] ({}): phải có `anchor` hoặc `cue_start`",
                sc.scene_id
            ),
            Some("vd anchor 'u00..u02'"),
        ));
    }
    if let Some(start) = sc.cue_start.filter(|v| *v < 0) {
        out.push(field_error(
            "DIR_SB_TIMING",
            format!(
                "scenes[{idx}] ({}): `cue_start` ({start}) phải >= 0",
                sc.scene_id
            ),
            None,
        ));
    }
    if let Some(end) = sc.cue_end.filter(|v| *v < 0) {
        out.push(field_error(
            "DIR_SB_TIMING",
            format!(
                "scenes[{idx}] ({}): `cue_end` ({end}) phải >= 0",
                sc.scene_id
            ),
            None,
        ));
    }
    if let (Some(start), Some(end)) = (sc.cue_start, sc.cue_end) {
        if end < start {
            out.push(field_error(
                "DIR_SB_TIMING",
                format!(
                    "scenes[{idx}] ({}): `cue_end` ({end}) < `cue_start` ({start})",
                    sc.scene_id
                ),
                None,
            ));
        }
    }

    if let Some(source) = sc.source.as_deref() {
        if !SOURCE_RE.is_match(source.trim()) {
            out.push(field_error(
                "DIR_SB_SOURCE",
                format!("scenes[{idx}]: `source` '{source}' sai định dạng"),
                Some("<SÁCH>-<bài>[-<trang/mục>], vd 'MNN-L12-p3'"),
            ));
        }
    }
}

/// Kiểm tra toàn bộ storyboard. Khi thiếu `lesson_id`, Python lấy tên thư mục bài; Rust không cần kiểm
/// nên bỏ qua trường đó (chỉ báo lỗi khi `lesson_id` có mặt nhưng rỗng).
pub fn validate_storyboard(
    sb: &StoryboardFile,
    accents: Option<&HashSet<String>>,
) -> Vec<GateViolation> {
    validate_storyboard_with_defaults(sb, accents, None)
}

pub fn validate_storyboard_with_defaults(
    sb: &StoryboardFile,
    accents: Option<&HashSet<String>>,
    defaults: Option<&ProjectDefaults>,
) -> Vec<GateViolation> {
    let mut out = Vec::new();

    if let Some(id) = sb.lesson_id.as_deref() {
        if id.is_empty() {
            out.push(field_error(
                "DIR_SB_FIELD",
                "`lesson_id` phải khác rỗng",
                None,
            ));
        }
    }

    let lane = sb.lane.as_deref().unwrap_or("creative");
    if !LANES.contains(&lane) {
        out.push(field_error(
            "DIR_SB_FIELD",
            format!("`lane` '{lane}' không hợp lệ (creative | factory)"),
            None,
        ));
    }
    let level = sb
        .level
        .as_deref()
        .or_else(|| defaults.and_then(|d| d.level.as_deref()))
        .unwrap_or("N5");
    if !LEVELS.contains(&level) {
        out.push(field_error(
            "DIR_SB_FIELD",
            format!("`level` '{level}' không hợp lệ"),
            None,
        ));
    }
    let aspect = sb
        .aspect
        .as_deref()
        .or_else(|| defaults.and_then(|d| d.aspect.as_deref()))
        .unwrap_or("16:9");
    if !ASPECTS.contains(&aspect) {
        out.push(field_error(
            "DIR_SB_FIELD",
            format!("`aspect` '{aspect}' không hợp lệ"),
            None,
        ));
    }
    if let Some(profile) = sb
        .profile
        .as_deref()
        .or_else(|| defaults.and_then(|d| d.profile.as_deref()))
    {
        if profile.trim().is_empty() {
            out.push(field_error(
                "DIR_SB_FIELD",
                "`profile` phải khác rỗng",
                None,
            ));
        }
    }

    check_bgm(sb.bgm.as_ref(), &mut out);

    if sb.scenes.len() < 2 {
        out.push(schema_error(format!(
            "`scenes` cần tối thiểu 2 cảnh, hiện có {}",
            sb.scenes.len()
        )));
    }

    let mut seen_ids: HashSet<&str> = HashSet::new();
    for (idx, sc) in sb.scenes.iter().enumerate() {
        check_scene(idx, sc, level, accents, &mut out);
        if !seen_ids.insert(sc.scene_id.as_str()) {
            out.push(field_error(
                "DIR_SB_DUPLICATE_ID",
                format!("scenes[{idx}] ({}): scene_id bị trùng", sc.scene_id),
                Some("Mỗi cảnh cần một scene_id riêng"),
            ));
        }
    }

    if lane == "factory" {
        check_factory_lane(&sb.scenes, &mut out);
    }
    check_quiz_intro_and_indoor_particles(&sb.scenes, &mut out);
    out
}

fn check_bgm(bgm: Option<&Value>, out: &mut Vec<GateViolation>) {
    let msg = |detail: &str| {
        field_error(
            "DIR_SB_BGM",
            format!("bgm: {detail}"),
            Some("Nhạc nền dùng Google Lyria (`assets/audio/bgm/lyria_*.mp3`): ghi tên mood/track, không ghi prompt"),
        )
    };
    match bgm {
        None | Some(Value::Null) => {}
        Some(Value::Object(_)) => out.push(msg("không dùng dict/prompt AI cho BGM")),
        Some(Value::String(s)) => {
            let trimmed = s.trim();
            if trimmed.contains(' ') || trimmed.chars().count() > BGM_MAX_CHARS {
                out.push(msg(
                    "chuỗi BGM phải là tên mood/track ngắn, không phải prompt",
                ));
            }
        }
        Some(_) => out.push(msg("kiểu dữ liệu không hợp lệ (chỉ chuỗi)")),
    }
}

/// Luật riêng của lane `factory`: cấm `custom_scene`, bắt buộc overlay, không lặp component liền nhau,
/// và đa dạng component tối thiểu.
fn check_factory_lane(scenes: &[SceneSpec], out: &mut Vec<GateViolation>) {
    for (idx, sc) in scenes.iter().enumerate() {
        if sc.main_component == "custom_scene" {
            out.push(field_error(
                "DIR_SB_FACTORY",
                format!(
                    "scenes[{idx}] ({}): custom_scene bị cấm trong lane='factory'",
                    sc.scene_id
                ),
                None,
            ));
        }
        if sc.overlay.is_none() {
            out.push(field_error(
                "DIR_SB_FACTORY",
                format!(
                    "scenes[{idx}] ({}): lane='factory' bắt buộc có layer 3 `overlay`",
                    sc.scene_id
                ),
                None,
            ));
        }
        if idx > 0 && sc.main_component == scenes[idx - 1].main_component {
            out.push(field_error(
                "DIR_SB_FACTORY",
                format!(
                    "scenes[{idx}] ({}): lặp main_component '{}' liền với scenes[{}]",
                    sc.scene_id,
                    sc.main_component,
                    idx - 1
                ),
                Some("Đổi component để tạo nhịp thị giác"),
            ));
        }
    }

    let distinct: HashSet<&str> = scenes.iter().map(|s| s.main_component.as_str()).collect();
    let n = scenes.len();
    if n >= 6 && distinct.len() < 3 {
        out.push(field_error(
            "DIR_SB_DIVERSITY",
            format!(
                "lane='factory': chỉ {} component khác nhau trên {n} cảnh (cần >= 3)",
                distinct.len()
            ),
            None,
        ));
    } else if n >= 4 && distinct.len() < 2 {
        out.push(field_error(
            "DIR_SB_DIVERSITY",
            format!(
                "lane='factory': chỉ {} component khác nhau trên {n} cảnh (cần >= 2)",
                distinct.len()
            ),
            None,
        ));
    }
}

fn check_quiz_intro_and_indoor_particles(scenes: &[SceneSpec], out: &mut Vec<GateViolation>) {
    if let Some(first) = scenes.first() {
        let is_quiz = first
            .role
            .as_deref()
            .is_some_and(|r| r == "quiz" || r == "practice")
            || matches!(first.main_component.as_str(), "quiz" | "practice");
        if is_quiz {
            out.push(GateViolation::warning(
                "DIR_QUIZ_MISSING_INTRO",
                Some(FILE.to_string()),
                None,
                None,
                format!(
                    "scenes[0] ({}): cảnh đầu tiên là `quiz` nhưng thiếu câu/cảnh dẫn nhập trước đó",
                    first.scene_id
                ),
                Some("Thêm cảnh mở đầu/dẫn nhập trước khi vào Trắc nghiệm đầu tiên"),
            ));
        }
    }

    for (idx, sc) in scenes.iter().enumerate() {
        let bg_low = sc.background.trim().to_ascii_lowercase();
        let is_indoor = matches!(
            bg_low.as_str(),
            "office"
                | "office2"
                | "class"
                | "seminar"
                | "lobby"
                | "desk"
                | "desk2"
                | "meeting"
                | "meeting2"
                | "lounge"
                | "workspace"
                | "library"
                | "kitchen"
                | "bedroom"
        ) || [
            "office",
            "classroom",
            "meeting",
            "indoor",
            "desk",
            "library",
            "lounge",
        ]
        .iter()
        .any(|kw| bg_low.contains(kw));
        if is_indoor {
            let particle_kind = sc
                .extra
                .get("particles")
                .and_then(|v| v.as_str())
                .map(|s| s.trim().to_ascii_lowercase())
                .unwrap_or_default();
            let overlay_weather = match &sc.overlay {
                Some(Overlay::One(s)) => {
                    let low = s.trim().to_ascii_lowercase();
                    matches!(low.as_str(), "sakura" | "rain" | "snow")
                }
                Some(Overlay::Many(items)) => items.iter().any(|s| {
                    let low = s.trim().to_ascii_lowercase();
                    matches!(low.as_str(), "sakura" | "rain" | "snow")
                }),
                None => false,
            };
            let outdoor_weather =
                matches!(particle_kind.as_str(), "sakura" | "rain" | "snow") || overlay_weather;
            if outdoor_weather {
                out.push(GateViolation::warning(
                    "DIR_INDOOR_WEATHER_PARTICLES",
                    Some(FILE.to_string()),
                    None,
                    None,
                    format!(
                        "scenes[{idx}] ({}): nền trong nhà ('{}') nhưng gắn hạt ngoài trời ('{particle_kind}')",
                        sc.scene_id, sc.background
                    ),
                    Some("Đổi sang `dust` hoặc `sparkle` cho bối cảnh trong nhà"),
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(json: &str) -> Vec<String> {
        let (_, violations) = validate_storyboard_text(json, None);
        violations.into_iter().map(|v| v.code).collect()
    }

    fn scene(id: &str, comp: &str, overlay: &str) -> String {
        format!(
            r#"{{"scene_id":"{id}","background":"bg","main_component":"{comp}","overlay":"{overlay}","anchor":"u00"}}"#
        )
    }

    #[test]
    fn valid_minimal_passes() {
        let json = format!(
            r#"{{"lesson_id":"x","scenes":[{},{}]}}"#,
            scene("s0", "title_card", "dust_particles"),
            scene("s1", "cards", "dust_particles")
        );
        assert!(run(&json).is_empty());
    }

    #[test]
    fn warns_when_quiz_is_first_or_indoor_has_outdoor_particles() {
        let json = r#"{
            "lesson_id":"x",
            "scenes":[
                {"scene_id":"s0","role":"quiz","background":"OFFICE","main_component":"cards","overlay":"dust_particles","anchor":"u00","particles":"sakura"},
                {"scene_id":"s1","role":"content","background":"CLASS","main_component":"vn","overlay":"dust_particles","anchor":"u01"}
            ]
        }"#;
        let codes = run(json);
        assert!(codes.contains(&"DIR_QUIZ_MISSING_INTRO".to_string()));
        assert!(codes.contains(&"DIR_INDOOR_WEATHER_PARTICLES".to_string()));
    }

    #[test]
    fn deprecated_and_bokeh_overlays_are_rejected() {
        let json = format!(
            r#"{{"lesson_id":"x","scenes":[{},{}]}}"#,
            scene("s0", "cards", "bokeh_warm"),
            scene("s1", "cards", "sparkle_dust")
        );
        assert_eq!(run(&json), vec!["DIR_SB_OVERLAY", "DIR_SB_OVERLAY"]);
    }

    #[test]
    fn single_scene_and_duplicate_ids_are_rejected() {
        assert_eq!(
            run(&format!(
                r#"{{"lesson_id":"x","scenes":[{}]}}"#,
                scene("s0", "cards", "dust_particles")
            )),
            vec!["DIR_SB_SCHEMA"]
        );
        let json = format!(
            r#"{{"lesson_id":"x","scenes":[{},{}]}}"#,
            scene("s0", "cards", "dust_particles"),
            scene("s0", "cards", "dust_particles")
        );
        assert_eq!(run(&json), vec!["DIR_SB_DUPLICATE_ID"]);
    }

    #[test]
    fn hardcoded_time_and_missing_anchor_are_rejected() {
        let json = r#"{"lesson_id":"x","scenes":[
            {"scene_id":"s0","background":"bg","main_component":"cards","overlay":"dust_particles","start_s":1.0,"anchor":"u00"},
            {"scene_id":"s1","background":"bg","main_component":"cards","overlay":"dust_particles"}
        ]}"#;
        assert_eq!(run(json), vec!["DIR_SB_TIMING", "DIR_SB_TIMING"]);
    }

    #[test]
    fn factory_lane_rules_apply_only_to_factory() {
        let json = r#"{"lesson_id":"x","lane":"factory","scenes":[
            {"scene_id":"s0","background":"bg","main_component":"cards","overlay":"dust_particles","anchor":"u00"},
            {"scene_id":"s1","background":"bg","main_component":"cards","overlay":"dust_particles","anchor":"u01"}
        ]}"#;
        assert_eq!(run(json), vec!["DIR_SB_FACTORY"]);

        let creative = json.replace("\"factory\"", "\"creative\"");
        assert!(run(&creative).is_empty());
    }

    #[test]
    fn unknown_component_and_bad_source_are_rejected() {
        let json = r#"{"lesson_id":"x","scenes":[
            {"scene_id":"s0","background":"bg","main_component":"wat","overlay":"dust_particles","anchor":"u00"},
            {"scene_id":"s1","background":"bg","main_component":"cards","overlay":"dust_particles","anchor":"u01","source":"bad source"}
        ]}"#;
        assert_eq!(run(json), vec!["DIR_SB_COMPONENT", "DIR_SB_SOURCE"]);
    }

    fn one_scene(extra: &str) -> String {
        format!(
            r#"{{"lesson_id":"x","level":"N5","scenes":[{{"scene_id":"s0","background":"bg","main_component":"cards","overlay":"dust_particles","anchor":"u00"{extra}}},{}]}}"#,
            scene("s1", "cards", "dust_particles")
        )
    }

    #[test]
    fn text_length_and_furigana_by_level() {
        // N5 giới hạn 25 ký tự; Kanji chưa có furigana bị lỗi.
        let long = "あ".repeat(26);
        assert_eq!(
            run(&one_scene(&format!(r#","text_lines":["{long}"]"#))),
            vec!["DIR_SB_TEXT"]
        );
        assert_eq!(
            run(&one_scene(r#","text_lines":["漢字です"]"#)),
            vec!["DIR_SB_FURIGANA"]
        );
        assert!(run(&one_scene(r#","text_lines":["漢字{かんじ}です"]"#)).is_empty());
        // Tiếng Việt cho phép tới 42 ký tự.
        // 27 ký tự: vượt giới hạn N5 (25) nhưng trong giới hạn tiêu đề tiếng Việt (42).
        let vi = "Bài học về chào hỏi hôm nay";
        assert!(run(&one_scene(&format!(r#","text_lines":["{vi}"]"#))).is_empty());
    }

    #[test]
    fn n2_does_not_require_furigana() {
        let json = one_scene(r#","text_lines":["漢字です"]"#).replace("\"N5\"", "\"N2\"");
        assert!(run(&json).is_empty());
    }

    #[test]
    fn bare_lesson_number_is_rejected() {
        // N2 không bắt furigana, nên chỉ còn đúng một lỗi: số bài thiếu '第'.
        let n2 = |line: &str| {
            run(&one_scene(&format!(r#","text_lines":["{line}"]"#)).replace("\"N5\"", "\"N2\""))
        };
        assert_eq!(n2("四課 あいさつ"), vec!["DIR_SB_TEXT"]);
        assert_eq!(n2("八課 あいさつ"), vec!["DIR_SB_TEXT"]);
        assert_eq!(n2("4課 あいさつ"), vec!["DIR_SB_TEXT"]);
        assert!(n2("第四課 あいさつ").is_empty());
        assert!(n2("18課 あいさつ").is_empty());
        // N5 bắt furigana: cùng câu này có thêm lỗi furigana. Kiểm chính xác cả danh sách mã lỗi.
        let mut n5 = run(&one_scene(r#","text_lines":["四課 あいさつ"]"#));
        n5.sort_unstable();
        assert_eq!(n5, vec!["DIR_SB_FURIGANA", "DIR_SB_TEXT"]);
    }

    #[test]
    fn accent_checked_against_lottie_list() {
        let accents: HashSet<String> = ["sparkle", "arrow_up"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let check = |extra: &str| {
            let (_, v) = validate_storyboard_text(&one_scene(extra), Some(&accents));
            v.into_iter().map(|x| x.code).collect::<Vec<_>>()
        };
        assert!(check(r#","accent":"sparkle""#).is_empty());
        assert_eq!(check(r#","accent":"nope""#), vec!["DIR_SB_ACCENT"]);
        assert_eq!(check(r#","accent":"arrow_up""#), vec!["DIR_SB_ACCENT"]);
        assert!(check(r#","accent":"arrow_up","accent_pos":{"x":1}"#).is_empty());
    }

    /// Hồi quy F2: thiếu thư mục Lottie thì accent phải CHẶN (lỗi), không chỉ cảnh báo.
    /// Python crash ở đây, nên Rust không được fail-open.
    #[test]
    fn accent_missing_lottie_dir_blocks_fail_closed() {
        let (_, v) = validate_storyboard_text(&one_scene(r#","accent":"nope""#), None);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].code, "DIR_SB_ACCENT_UNCHECKED");
        assert_eq!(v[0].severity, crate::report::Severity::Error);
    }

    /// Không có `accent` thì không cần thư mục Lottie: không được chặn bài vô cớ.
    #[test]
    fn no_accent_needs_no_lottie_dir() {
        let (_, v) = validate_storyboard_text(&one_scene(""), None);
        assert!(v.iter().all(|x| x.code != "DIR_SB_ACCENT_UNCHECKED"));
    }

    /// `load_accent_names` trả `None` khi đường dẫn không tồn tại (không đọc được thì không kiểm được).
    #[test]
    fn load_accent_names_none_when_no_lottie_dir_above_lesson() {
        let root = std::env::temp_dir().join(format!(
            "izumi-accent-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        let lesson = root.join("lessons/x");
        std::fs::create_dir_all(&lesson).expect("tạo thư mục tạm");
        let got = load_accent_names(&lesson);
        let _ = std::fs::remove_dir_all(&root);
        assert!(
            got.is_none(),
            "không có apps/intro/public/lottie phía trên thì phải là None"
        );
    }

    #[test]
    fn plan_style_fallback_is_not_detected_as_storyboard() {
        let plan: Value = serde_json::from_str(
            r#"{"lane":"creative","scenes":[{"lane":"creative","cues":[0]}]}"#,
        )
        .expect("json hợp lệ");
        assert!(!looks_like_storyboard(&plan));
        let sb: Value =
            serde_json::from_str(r#"{"lesson_id":"x","scenes":[]}"#).expect("json hợp lệ");
        assert!(looks_like_storyboard(&sb));
    }

    #[test]
    fn inherits_level_aspect_and_profile_from_project_defaults() {
        let json = format!(
            r#"{{"lesson_id":"x","scenes":[{},{{"scene_id":"s1","background":"bg","main_component":"cards","overlay":"dust_particles","anchor":"u01","text_lines":["日本語の勉強"]}}]}}"#,
            scene("s0", "title_card", "dust_particles"),
        );
        // Không có defaults -> mặc định N5 -> báo lỗi thiếu furigana.
        assert!(run(&json).contains(&"DIR_SB_FURIGANA".to_string()));

        // Kế thừa level N2 từ project.yaml -> Kanji trần hợp lệ.
        let defaults = ProjectDefaults {
            level: Some("N2".to_string()),
            profile: Some("grammar".to_string()),
            aspect: Some("16:9".to_string()),
        };
        let (_, violations) = validate_storyboard_text_with_defaults(&json, None, Some(&defaults));
        assert!(violations.is_empty(), "got: {violations:?}");
    }

    #[test]
    fn storyboard_fields_override_project_defaults() {
        let json = format!(
            r#"{{"lesson_id":"x","level":"N5","scenes":[{},{{"scene_id":"s1","background":"bg","main_component":"cards","overlay":"dust_particles","anchor":"u01","text_lines":["日本語"]}}]}}"#,
            scene("s0", "title_card", "dust_particles"),
        );
        let defaults = ProjectDefaults {
            level: Some("N2".to_string()),
            profile: None,
            aspect: Some("9:16".to_string()),
        };
        let (_, violations) = validate_storyboard_text_with_defaults(&json, None, Some(&defaults));
        assert!(
            violations.iter().any(|v| v.code == "DIR_SB_FURIGANA"),
            "storyboard level N5 phải ghi đè defaults N2, got: {violations:?}"
        );
    }

    #[test]
    fn invalid_inherited_aspect_and_empty_profile_are_rejected() {
        let json = format!(
            r#"{{"lesson_id":"x","scenes":[{},{}]}}"#,
            scene("s0", "title_card", "dust_particles"),
            scene("s1", "cards", "dust_particles"),
        );
        let defaults = ProjectDefaults {
            level: Some("N2".to_string()),
            profile: Some("   ".to_string()),
            aspect: Some("4:3".to_string()),
        };
        let (_, violations) = validate_storyboard_text_with_defaults(&json, None, Some(&defaults));
        let codes: Vec<&str> = violations.iter().map(|v| v.code.as_str()).collect();
        assert_eq!(codes.iter().filter(|&&c| c == "DIR_SB_FIELD").count(), 2);
    }
}

/// So hằng số Rust (chép tay) với hằng số thật của gate Python, được xuất bởi
/// `tools/gen_gate_parity_golden.py` vào `tests/parity/python_constants.json`.
#[cfg(test)]
mod constants_drift_tests {
    use super::*;

    fn golden() -> Value {
        serde_json::from_str(include_str!("../tests/parity/python_constants.json"))
            .expect("python_constants.json hợp lệ")
    }

    fn strings(v: &Value, key: &str) -> Vec<String> {
        let mut out: Vec<String> = v[key]
            .as_array()
            .unwrap_or_else(|| panic!("thiếu mảng '{key}' trong golden"))
            .iter()
            .map(|x| x.as_str().unwrap_or_default().to_string())
            .collect();
        out.sort();
        out
    }

    fn sorted(items: &[&str]) -> Vec<String> {
        let mut out: Vec<String> = items.iter().map(|s| (*s).to_string()).collect();
        out.sort();
        out
    }

    /// Ngưỡng BGM không có hằng số tên riêng bên Python (nằm trong điều kiện `len(...) > 48`),
    /// nên không xuất được vào golden. Thay vào đó kiểm trực tiếp mã nguồn Python: nếu Python
    /// đổi ngưỡng mà Rust không đổi (hoặc ngược lại) thì test này đỏ.
    #[test]
    fn bgm_max_chars_matches_python_threshold() {
        const PY_GATE: &str = include_str!("../../../apps/opencut/pipeline/2_gate_director.py");
        assert!(
            PY_GATE.contains("len(self.bgm.strip()) > 48"),
            "Python gate không còn ngưỡng BGM 48 ký tự; đồng bộ BGM_MAX_CHARS"
        );
        assert_eq!(BGM_MAX_CHARS, 48, "BGM_MAX_CHARS phải khớp Python (48)");
    }

    #[test]
    fn list_constants_match_python() {
        let g = golden();
        assert_eq!(
            sorted(ALLOWED_COMPONENTS),
            strings(&g, "allowed_components")
        );
        assert_eq!(sorted(ALLOWED_COMPONENTS), strings(&g, "component_literal"));
        assert_eq!(
            sorted(DEPRECATED_OVERLAY_KINDS),
            strings(&g, "deprecated_overlay_kinds")
        );
        assert_eq!(
            sorted(FORBIDDEN_TIME_KEYS),
            strings(&g, "forbidden_time_keys")
        );
        assert_eq!(sorted(ROLES), strings(&g, "roles"));
        assert_eq!(sorted(LANES), strings(&g, "lanes"));
        assert_eq!(sorted(LEVELS), strings(&g, "levels"));
        assert_eq!(sorted(ASPECTS), strings(&g, "aspects"));
    }

    #[test]
    fn scalar_constants_match_python() {
        let g = golden();
        assert_eq!(g["vi_title_max"].as_u64(), Some(VI_TITLE_MAX as u64));
        assert_eq!(g["source_re"].as_str(), Some(SOURCE_RE.as_str()));
    }

    #[test]
    fn level_presets_match_python() {
        let g = golden();
        let presets = g["level_presets"].as_object().expect("level_presets");
        assert_eq!(presets.len(), LEVELS.len(), "số cấp độ lệch Python");
        for level in LEVELS {
            let p = presets
                .get(*level)
                .unwrap_or_else(|| panic!("Python thiếu cấp độ {level}"));
            let (max_chars, require_furi) = level_preset(level);
            assert_eq!(
                p["max_chars_per_line"].as_u64(),
                Some(max_chars as u64),
                "{level}: giới hạn ký tự lệch"
            );
            assert_eq!(
                p["furigana_required"].as_bool(),
                Some(require_furi),
                "{level}: yêu cầu furigana lệch"
            );
        }
    }
}
