//! Port `apps/opencut/scripts/vislib/guardrails.py` (Chặng 4 · 4.3a): luật kiểm nội dung phía Python.
//!
//! Khác [`crate::validate`] (mức sàn là `validate.ts`): ở đây mức sàn là **Python**. Hợp đồng bất đối xứng đi
//! lên: mọi lỗi Python báo, Rust báo đúng chuỗi đó; Rust chưa có luật thừa ([`EXTRA_RULES`] rỗng). Cảnh báo
//! bằng nhau tuyệt đối (D8). Đầu vào làm Python crash thì Rust trả [`VislibError::PyTypeError`] (D2).
//!
//! Golden: `tests/golden_lessons/fixtures/vislib_core/guardrails/expected.json`.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::assets_fs::AssetFs;
use crate::error::VislibError;
use crate::py::{
    seq,
    py_len, py_prefix_chars, py_repr, py_split, py_str, py_str_or_empty, py_strip, PyDict, PyValue,
};

/// `TEMPLATES`.
pub const TEMPLATES: &[&str] = &[
    "title",
    "grammar",
    "compare",
    "chart",
    "dialogue",
    "email",
    "image",
    "practice",
    "examples",
    "vn",
    "custom_scene",
];
/// `TONES`.
pub const TONES: &[&str] = &["pink", "navy", "mint", "sun", "sky"];
/// `ASPECTS`.
pub const ASPECTS: &[&str] = &["16:9", "9:16"];
/// `SFX_KINDS` (mirror `validate.ts`).
pub const SFX_KINDS: &[&str] = &[
    "whoosh",
    "pop",
    "ting",
    "click",
    "chalk",
    "camera_shutter",
    "sub_bass_drop",
    "ui_window_snap",
    "anime_speed_whoosh",
    "ethereal_swell",
    "impact_flash_hit",
];
/// `OVERLAY_KINDS` (mirror `validate.ts`).
pub const OVERLAY_KINDS: &[&str] = &[
    "dust_particles",
    "progress_pill",
    "cinema_letterbox",
    "white_flash",
    "god_ray",
    "luminous_ribbon",
    "speedlines",
    "impact_flash",
    "camera_viewfinder",
    "magical_transition",
    "grid_notebook",
    "washi_paper",
    "next_stop_hud",
    "line_badge",
    "shutter_flash",
    "eye_blink_reveal",
    "chromatic_pulse",
    "striped_iris_wipe",
];
/// `DEPRECATED_OVERLAY_KINDS`.
pub const DEPRECATED_OVERLAY_KINDS: &[&str] =
    &["sunbeam_diagonal", "light_leak_warm", "sparkle_dust"];
/// `VI_TITLE_MAX`: tiêu đề tiếng Việt (tiếng Nhật: 24).
pub const VI_TITLE_MAX: usize = 42;
/// `VI_COMPARE_ITEM_MAX` (tiếng Nhật: 36).
pub const VI_COMPARE_ITEM_MAX: usize = 48;
/// `VI_MARK_LABEL_MAX` (tiếng Nhật: 18).
pub const VI_MARK_LABEL_MAX: usize = 28;
/// Luật Rust nghiêm hơn Python (lỗi thừa được phép). Đợt 4.3a: không có.
pub const EXTRA_RULES: &[&str] = &[];

// Regex hằng: `expect` chỉ hỏng khi chính mẫu viết sai (lỗi lập trình, test `regexes_compile` bắt).
static TAGS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{[^}]*\}|\[\[|\]\]").expect("regex hằng hợp lệ"));
static RUBY_BASE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{([^{}|]+)\|[^{}]*\}").expect("regex hằng hợp lệ"));
static QUOTED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"「[^」]*」|『[^』]*』").expect("regex hằng hợp lệ"));
static JP_CHAR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"[\x{3041}-\x{3096}\x{30a1}-\x{30fa}\x{3400}-\x{4dbf}\x{4e00}-\x{9fff}\x{ff66}-\x{ff9d}\x{3005}]",
    )
    .expect("regex hằng hợp lệ")
});
static LATIN_VI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[A-Za-zÀ-ỹĐđ]").expect("regex hằng hợp lệ"));
static YOMOGI_FORBIDDEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[→\x{2460}-\x{2469}\x{ff66}-\x{ff9f}]").expect("regex hằng hợp lệ")
});
static BROKEN_FURIGANA: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\x{3040}-\x{30ff}]\{[^}]+\}").expect("regex hằng hợp lệ"));

static NONE: PyValue = PyValue::None;
static EMPTY_STR: PyValue = PyValue::Str(String::new());

// ---------------------------------------------------------------- hàm văn bản

/// `strip_tags(text)` trên chuỗi đã có: bỏ `{...}`, `[[`, `]]` rồi `strip()`.
pub fn strip_tags_str(text: &str) -> String {
    py_strip(&TAGS.replace_all(text, "")).to_owned()
}

/// `strip_tags(text)` trên giá trị bất kỳ (`str(text or "")`).
pub fn strip_tags(text: &PyValue) -> String {
    strip_tags_str(&py_str_or_empty(text))
}

fn outside_quotes(text: &PyValue) -> String {
    let raw = py_str_or_empty(text);
    let plain = RUBY_BASE.replace_all(&raw, "${1}");
    QUOTED.replace_all(&strip_tags_str(&plain), "").into_owned()
}

/// `japanese_outside_quotes(text)`: có chữ Nhật nằm ngoài 「」/『』.
pub fn japanese_outside_quotes(text: &PyValue) -> bool {
    JP_CHAR.is_match(&outside_quotes(text))
}

/// `is_vietnamese(text)`: có chữ Latin/Việt ngoài 「」 và không có chữ Nhật ngoài 「」.
pub fn is_vietnamese(text: &PyValue) -> bool {
    LATIN_VI.is_match(&outside_quotes(text)) && !japanese_outside_quotes(text)
}

/// `word_count(text)`: số từ sau `strip_tags` (tách theo khoảng trắng Python).
pub fn word_count(text: &PyValue) -> usize {
    py_split(&strip_tags(text)).len()
}

/// `check_ink_text(text)`: thông báo lỗi nếu có ký tự font Yomogi không vẽ được.
pub fn check_ink_text(text: &PyValue) -> Option<String> {
    let raw = py_str_or_empty(text);
    let found: BTreeSet<char> = YOMOGI_FORBIDDEN
        .find_iter(&raw)
        .flat_map(|m| m.as_str().chars())
        .collect();
    if found.is_empty() {
        return None;
    }
    let chars: String = found.into_iter().collect();
    Some(format!(
        "ink text contains unsupported Yomogi characters ({chars}); use '：' and '1. 2.' and full-width Katakana"
    ))
}

fn dicts(value: Option<&PyValue>) -> Vec<&PyDict> {
    match value {
        Some(PyValue::List(items)) => items.iter().filter_map(PyValue::as_dict).collect(),
        _ => Vec::new(),
    }
}

fn dict(value: Option<&PyValue>) -> Option<&PyDict> {
    value.and_then(PyValue::as_dict)
}

/// `explanation_fields(scene)`: `(đường dẫn, chữ)` của phần chữ giải thích phải là tiếng Việt.
///
/// Chỉ số trong đường dẫn đếm trong các phần tử là dict (như `_dicts` của Python). Trả chuỗi mượn từ `scene`.
pub fn explanation_fields(scene: &PyDict) -> Vec<(String, &str)> {
    let mut out: Vec<(String, Option<&PyValue>)> = vec![("title".to_owned(), scene.get("title"))];
    match scene.get("template").and_then(PyValue::as_str) {
        Some("title") => out.push(("subtitle".to_owned(), scene.get("subtitle"))),
        Some("grammar") => {
            for (i, p) in dicts(scene.get("parts")).into_iter().enumerate() {
                out.push((format!("parts[{i}].label"), p.get("label")));
            }
            out.push((
                "result.label".to_owned(),
                dict(scene.get("result")).and_then(|r| r.get("label")),
            ));
            out.push(("note".to_owned(), scene.get("note")));
        }
        Some("compare") => {
            for side in ["left", "right"] {
                out.push((
                    format!("{side}.title"),
                    dict(scene.get(side)).and_then(|s| s.get("title")),
                ));
            }
        }
        Some("practice") => out.push(("explain".to_owned(), scene.get("explain"))),
        Some("image" | "examples") => out.push(("note".to_owned(), scene.get("note"))),
        Some("email") => {
            out.push((
                "callout.note".to_owned(),
                dict(scene.get("callout")).and_then(|c| c.get("note")),
            ));
            if let Some(badges) = dict(scene.get("badges")) {
                for (k, v) in badges.iter() {
                    out.push((format!("badges.{k}"), Some(v)));
                }
            }
        }
        Some("vn") => {
            for (i, line) in dicts(scene.get("lines")).into_iter().enumerate() {
                out.push((
                    format!("lines[{i}].bubble.meaning"),
                    dict(line.get("bubble")).and_then(|b| b.get("meaning")),
                ));
                for (j, d) in dicts(line.get("danmaku")).into_iter().enumerate() {
                    out.push((format!("lines[{i}].danmaku[{j}].meaning"), d.get("meaning")));
                }
            }
            if let Some(board) = dict(scene.get("board")) {
                for k in ["title", "meaning", "note"] {
                    out.push((format!("board.{k}"), board.get(k)));
                }
                for (i, r) in dicts(board.get("rows")).into_iter().enumerate() {
                    out.push((format!("board.rows[{i}].vi"), r.get("vi")));
                }
                for (i, r) in dicts(board.get("kaiwa")).into_iter().enumerate() {
                    out.push((format!("board.kaiwa[{i}].vi"), r.get("vi")));
                }
                let marks = dict(board.get("document")).and_then(|d| d.get("marks"));
                for (i, m) in dicts(marks).into_iter().enumerate() {
                    out.push((format!("board.document.marks[{i}].label"), m.get("label")));
                }
            } else {
                for k in ["title", "meaning", "note"] {
                    out.push((format!("board.{k}"), None));
                }
            }
        }
        _ => {}
    }
    out.into_iter()
        .filter_map(|(path, text)| {
            let s = text?.as_str()?;
            (!py_strip(s).is_empty()).then_some((path, s))
        })
        .collect()
}

/// Một vấn đề của `check_script_lines`: `(cue_index, field, length, limit, message)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptIssue {
    /// Chỉ số câu.
    pub cue_index: usize,
    /// `"text"` hoặc `"vi"`.
    pub field: &'static str,
    /// Độ dài đo được.
    pub length: usize,
    /// Ngưỡng.
    pub limit: usize,
    /// Thông điệp (giữ nguyên chữ Python).
    pub message: String,
}

fn is_any_digit(c: char) -> bool {
    c.is_ascii_digit() || ('０'..='９').contains(&c)
}

/// Thay cho regex Python `(?<!第)(?:(?<![0-9０-９])[48]|[四八])課` (crate `regex` không có lookbehind).
fn has_bare_lesson_number(text: &str) -> bool {
    let mut before: Option<char> = None;
    let mut it = text.chars().peekable();
    while let Some(c) = it.next() {
        if it.peek() == Some(&'課') && before != Some('第') {
            match c {
                '4' | '8' if !before.is_some_and(is_any_digit) => return true,
                '四' | '八' => return true,
                _ => {}
            }
        }
        before = Some(c);
    }
    false
}

/// `check_script_lines(lines)`: kiểm độ dài hộp thoại VN trước khi đọc TTS.
///
/// # Errors
///
/// [`VislibError::PyTypeError`] (`AttributeError`) khi một câu không phải dict.
pub fn check_script_lines(lines: &[PyValue]) -> Result<Vec<ScriptIssue>, VislibError> {
    let mut issues = Vec::new();
    for (idx, ln) in lines.iter().enumerate() {
        let ln = ln.as_dict().ok_or_else(|| {
            VislibError::attribute_error(format!("câu {idx} là {}, không có .get", ln.type_name()))
        })?;
        let raw_text = py_str(ln.get("text").unwrap_or(&EMPTY_STR));
        let raw_len = py_len(&raw_text);
        let bad: Vec<&str> = BROKEN_FURIGANA
            .find_iter(&raw_text)
            .map(|m| m.as_str())
            .collect();
        if !bad.is_empty() {
            issues.push(ScriptIssue {
                cue_index: idx,
                field: "text",
                length: raw_len,
                limit: 48,
                message: format!(
                    "cue {idx}: broken furigana after kana ({}) — place {{reading}} directly after Kanji",
                    bad.join(", ")
                ),
            });
        }
        let jp_plain = strip_tags_str(&raw_text);
        let jp_len = py_len(&jp_plain);
        if jp_len > 48 {
            issues.push(ScriptIssue {
                cue_index: idx,
                field: "text",
                length: jp_len,
                limit: 48,
                message: format!(
                    "cue {idx}: text is long ({jp_len} > 48 chars) — consider splitting"
                ),
            });
        }
        if has_bare_lesson_number(&jp_plain) {
            issues.push(ScriptIssue {
                cue_index: idx,
                field: "text",
                length: jp_len,
                limit: 48,
                message: format!(
                    "cue {idx}: bare lesson number without '第' ('四課'/'八課'/'4課'/'8課') may misread as よっか/ようか in TTS; prefix with '第'"
                ),
            });
        }
        let vi_raw = py_str(ln.get("vi").unwrap_or(&EMPTY_STR));
        let vi_len = py_len(py_strip(&vi_raw));
        if vi_len > 82 {
            issues.push(ScriptIssue {
                cue_index: idx,
                field: "vi",
                length: vi_len,
                limit: 82,
                message: format!(
                    "cue {idx}: vi is long ({vi_len} > 82 chars) — consider splitting"
                ),
            });
        }
    }
    Ok(issues)
}

// ---------------------------------------------------------------- validate_visuals

/// `ACCENTS`: tên các file `*.json` trong thư mục Lottie, bỏ đuôi, sắp theo tên.
///
/// # Errors
///
/// [`VislibError::Io`] khi không đọc được thư mục (Python crash lúc import `guardrails`).
pub fn accents(fs: &dyn AssetFs, lottie_dir: &Path) -> Result<Vec<String>, VislibError> {
    let names = fs.list_dir(lottie_dir).map_err(|source| VislibError::Io {
        path: lottie_dir.to_path_buf(),
        source,
    })?;
    let mut out: Vec<String> = names
        .iter()
        .filter_map(|n| n.strip_suffix(".json").map(str::to_owned))
        .collect();
    out.sort();
    Ok(out)
}

/// Tham số của [`validate_visuals`] (Python: đối số + biến toàn cục/môi trường đọc lúc import).
#[derive(Debug, Clone, Copy)]
pub struct ValidateOptions<'a> {
    /// `cue_count`: số câu thoại; `None` thì không kiểm cận trên của `cue`.
    pub cue_count: Option<i64>,
    /// `public_dir` (`apps/intro/public`).
    pub public_dir: &'a Path,
    /// `check_assets`.
    pub check_assets: bool,
    /// Biến môi trường `IZUMI_VISLIB_SKIP_ASSET_CHECK=1` (harness golden).
    pub skip_asset_check: bool,
    /// `_FALLBACK_BG_DIR` (biến môi trường `IMEJI_BG_DIR` hoặc thư mục mặc định của IMEJI).
    pub fallback_bg_dir: &'a Path,
    /// `lane` (`"creative"` hoặc `"factory"`).
    pub lane: &'a str,
    /// `ACCENTS` (xem [`accents`]).
    pub accents: &'a [String],
}

/// Kết quả `(errors, warnings)` của [`validate_visuals`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Findings {
    /// Lỗi (chặn).
    pub errors: Vec<String>,
    /// Cảnh báo.
    pub warnings: Vec<String>,
}

fn in_list(v: &PyValue, list: &[&str]) -> bool {
    v.as_str().is_some_and(|s| list.contains(&s))
}

fn in_accents(v: &PyValue, accents: &[String]) -> bool {
    v.as_str().is_some_and(|s| accents.iter().any(|a| a == s))
}

/// `str(d.get(key, ""))`.
fn str_get<'a>(d: &'a PyDict, key: &str) -> Cow<'a, str> {
    py_str(d.get(key).unwrap_or(&EMPTY_STR))
}

fn is_blank(s: &str) -> bool {
    py_strip(s).is_empty()
}

fn get<'a>(d: &'a PyDict, key: &str) -> &'a PyValue {
    d.get(key).unwrap_or(&NONE)
}

/// Duyệt `for x in value` của Python, gắn tiền tố `what` vào thông điệp lỗi (dùng chung [`py_iter`] của `seq`).
fn py_iter<'a>(value: &'a PyValue, what: &str) -> Result<Vec<Cow<'a, PyValue>>, VislibError> {
    match seq::py_iter(value).map_err(|e| prefix_context(e, what))? {
        Cow::Borrowed(items) => Ok(items.iter().map(Cow::Borrowed).collect()),
        Cow::Owned(items) => Ok(items.into_iter().map(Cow::Owned).collect()),
    }
}

fn prefix_context(err: VislibError, what: &str) -> VislibError {
    match err {
        VislibError::PyTypeError { py_type, context } => VislibError::PyTypeError {
            py_type,
            context: format!("{what}: {context}"),
        },
        other => other,
    }
}

/// Thứ Python iterate qua `x or []`.
fn py_iter_or_empty<'a>(
    value: &'a PyValue,
    what: &str,
) -> Result<Vec<Cow<'a, PyValue>>, VislibError> {
    if value.truthy() {
        py_iter(value, what)
    } else {
        Ok(Vec::new())
    }
}

fn require_hashable(v: &PyValue, what: &str) -> Result<(), VislibError> {
    if v.is_hashable() {
        Ok(())
    } else {
        Err(VislibError::type_error(format!(
            "{what}: unhashable type: '{}'",
            v.type_name()
        )))
    }
}

struct Checker<'a> {
    opts: &'a ValidateOptions<'a>,
    fs: &'a dyn AssetFs,
    check_files: bool,
    out: Findings,
}

impl Checker<'_> {
    fn err(&mut self, msg: String) {
        self.out.errors.push(msg);
    }

    fn warn(&mut self, msg: String) {
        self.out.warnings.push(msg);
    }

    /// `_asset_exists(src, public_dir)`; giá trị "rỗng" coi là có. Chuỗi khác `str` mà "có" thì Python ném `TypeError`.
    fn asset_exists(&self, src: &PyValue) -> Result<bool, VislibError> {
        if !src.truthy() {
            return Ok(true);
        }
        let s = src.as_str().ok_or_else(|| {
            VislibError::type_error(format!(
                "_asset_exists: expected string, got {}",
                src.type_name()
            ))
        })?;
        if s.starts_with("http://") || s.starts_with("https://") {
            return Ok(true);
        }
        if self.fs.exists(&self.opts.public_dir.join(s)) {
            return Ok(true);
        }
        if let Some(rest) = s.strip_prefix("backgrounds/") {
            if self.fs.is_dir(self.opts.fallback_bg_dir) {
                return Ok(self.fs.exists(&self.opts.fallback_bg_dir.join(rest)));
            }
        }
        Ok(false)
    }

    /// `check_files and not _asset_exists(src)`.
    fn missing(&self, src: &PyValue) -> Result<bool, VislibError> {
        Ok(self.check_files && !self.asset_exists(src)?)
    }

    fn scene(
        &mut self,
        n: usize,
        scene: &PyValue,
        seen_cues: &mut BTreeSet<i64>,
    ) -> Result<(), VislibError> {
        let at = format!("scenes[{n}]");
        let Some(raw) = scene.as_dict() else {
            self.err(format!("{at}: not an object"));
            return Ok(());
        };
        let template = get(raw, "template");
        let Some(t) = template.as_str().filter(|t| TEMPLATES.contains(t)) else {
            self.err(format!(
                "{at}: template must be one of {} (got {})",
                TEMPLATES.join(", "),
                py_repr(template)
            ));
            return Ok(());
        };
        let here = format!("{at} ({t})");
        self.common(&here, raw, seen_cues);
        for (path, text) in explanation_fields(raw) {
            let value = PyValue::from(text);
            if japanese_outside_quotes(&value) {
                let shown = strip_tags_str(text);
                self.warn(format!(
                    "{here}: {path} should be Vietnamese (put Japanese terms in 「」): '{}'",
                    py_prefix_chars(&shown, 30)
                ));
            }
        }
        match t {
            "title" => self.title(&here, raw),
            "grammar" => self.grammar(&here, raw),
            "compare" => self.compare(&here, raw),
            "chart" => self.chart(&here, raw),
            "dialogue" => match raw.get("lines").and_then(PyValue::as_list) {
                Some(lines) if !lines.is_empty() => {
                    if lines.len() > 5 {
                        self.warn(format!(
                            "{here}: dialogue has {} lines (>5 may crowd)",
                            lines.len()
                        ));
                    }
                }
                _ => self.err(format!("{here}: lines is required")),
            },
            "email" => match raw.get("body").and_then(PyValue::as_list) {
                Some(body) if !body.is_empty() => {
                    if body.len() > 8 {
                        self.warn(format!(
                            "{here}: body has {} lines (>8 may crowd)",
                            body.len()
                        ));
                    }
                }
                _ => self.err(format!("{here}: body needs at least 1 line")),
            },
            "examples" => self.examples(&here, raw),
            "practice" => self.practice(&here, raw),
            "vn" => self.vn(&here, raw)?,
            "image" => self.image(&here, raw)?,
            _ => {
                // Python: `elif t == "custom_scene" or raw.get("kind") == "custom_scene"`.
                if t == "custom_scene" || get(raw, "kind").py_eq(&PyValue::from("custom_scene")) {
                    self.custom_scene(&here, raw);
                }
            }
        }
        self.tail(&here, t, raw);
        Ok(())
    }

    fn common(&mut self, here: &str, raw: &PyDict, seen_cues: &mut BTreeSet<i64>) {
        let cue = get(raw, "cue");
        match cue.as_int_strict() {
            Some(c) if c >= 0 && self.opts.cue_count.is_none_or(|cc| c < cc) => {
                if !seen_cues.insert(c) {
                    self.warn(format!("{here}: another scene already starts at cue {c}"));
                }
            }
            _ => self.err(format!("{here}: invalid cue {}", py_repr(cue))),
        }
        let until = get(raw, "until_cue");
        if !until.is_none() {
            let bad = match until.as_int_strict() {
                None => true,
                Some(u) => cue.as_int_or_bool().is_some_and(|c| u < c),
            };
            if bad {
                self.err(format!("{here}: until_cue must be an integer >= cue"));
            }
        }
        let accent = get(raw, "accent");
        if !accent.is_none() && !in_accents(accent, self.opts.accents) {
            self.err(format!(
                "{here}: accent must be one of {}",
                self.opts.accents.join(", ")
            ));
        }
        let tone = get(raw, "tone");
        if !tone.is_none() && !in_list(tone, TONES) {
            self.err(format!(
                "{here}: scene tone must be one of {}",
                TONES.join(", ")
            ));
        }
        let hide = get(raw, "hide_sprite");
        if !hide.is_none() && !matches!(hide, PyValue::Bool(_)) {
            self.err(format!("{here}: hide_sprite must be a boolean"));
        }
    }

    fn title(&mut self, here: &str, raw: &PyDict) {
        if is_blank(&str_get(raw, "title")) {
            self.err(format!("{here}: title is required"));
            return;
        }
        let title = get(raw, "title");
        let limit = if is_vietnamese(title) {
            VI_TITLE_MAX
        } else {
            24
        };
        if py_len(&strip_tags(title)) > limit {
            self.warn(format!(
                "{here}: title is long (>{limit} chars): it will shrink to fit"
            ));
        }
    }

    fn grammar(&mut self, here: &str, raw: &PyDict) {
        match raw.get("parts").and_then(PyValue::as_list) {
            Some(parts) if parts.len() >= 2 => {
                for (i, p) in parts.iter().enumerate() {
                    let Some(p) = p.as_dict().filter(|p| !is_blank(&str_get(p, "text"))) else {
                        self.err(format!("{here}: parts[{i}].text is required"));
                        continue;
                    };
                    let tone = get(p, "tone");
                    if !tone.is_none() && !in_list(tone, TONES) {
                        self.err(format!("{here}: parts[{i}] tone invalid"));
                    }
                    if py_len(&strip_tags(get(p, "text"))) > 14 {
                        self.warn(format!("{here}: parts[{i}].text is long (>14 chars)"));
                    }
                }
            }
            _ => self.err(format!("{here}: parts needs at least 2 items")),
        }
        let join = get(raw, "join");
        if !join.is_none() && !in_list(join, &["+", "→"]) {
            self.err(format!("{here}: join must be '+' or '→'"));
        }
    }

    fn compare(&mut self, here: &str, raw: &PyDict) {
        for side in ["left", "right"] {
            let s = raw.get(side).and_then(PyValue::as_dict);
            let items = s
                .filter(|s| !is_blank(&str_get(s, "title")))
                .and_then(|s| s.get("items"))
                .and_then(PyValue::as_list)
                .filter(|items| !items.is_empty());
            let (Some(s), Some(items)) = (s, items) else {
                self.err(format!("{here}: {side} needs a title and items"));
                continue;
            };
            let tone = get(s, "tone");
            if !tone.is_none() && !in_list(tone, TONES) {
                self.err(format!("{here}: {side} tone invalid"));
            }
            if items.len() > 3 {
                self.warn(format!(
                    "{here}: {side} has {} items (>3): prefer board.style 'cards'",
                    items.len()
                ));
            }
            for (idx, it) in items.iter().enumerate() {
                let Some(text) = it.as_str().filter(|s| !is_blank(s)) else {
                    self.err(format!(
                        "{here}: {side}.items[{idx}] must be a non-empty string"
                    ));
                    continue;
                };
                let plain_len = py_len(&strip_tags_str(text));
                if is_vietnamese(it) {
                    if plain_len > VI_COMPARE_ITEM_MAX {
                        self.warn(format!(
                            "{here}: {side}.items[{idx}] is wordy (>{VI_COMPARE_ITEM_MAX} chars)"
                        ));
                    }
                } else if word_count(it) > 7 || plain_len > 36 {
                    self.warn(format!(
                        "{here}: {side}.items[{idx}] is wordy (>7 words or >36 chars)"
                    ));
                }
            }
        }
    }

    fn chart(&mut self, here: &str, raw: &PyDict) {
        if !in_list(get(raw, "kind"), &["bar", "donut"]) {
            self.err(format!("{here}: kind must be 'bar' or 'donut'"));
        }
        match raw.get("items").and_then(PyValue::as_list) {
            Some(items) if items.len() >= 2 => {
                if items.len() > 6 {
                    self.warn(format!("{here}: more than 6 items is crowded"));
                }
                for (i, it) in items.iter().enumerate() {
                    let ok = it.as_dict().is_some_and(|d| {
                        !is_blank(&str_get(d, "label"))
                            && get(d, "value").as_number().is_some_and(|v| v >= 0.0)
                    });
                    if !ok {
                        self.err(format!(
                            "{here}: items[{i}] needs label and numeric value >= 0"
                        ));
                    }
                }
            }
            _ => self.err(format!("{here}: items needs at least 2 entries")),
        }
    }

    fn examples(&mut self, here: &str, raw: &PyDict) {
        match raw.get("items").and_then(PyValue::as_list) {
            Some(items) if (1..=4).contains(&items.len()) => {
                for (i, it) in items.iter().enumerate() {
                    let Some(it) = it.as_dict().filter(|d| !is_blank(&str_get(d, "text"))) else {
                        self.err(format!("{here}: items[{i}].text is required"));
                        continue;
                    };
                    if py_len(&strip_tags(get(it, "text"))) > 38 {
                        self.warn(format!("{here}: items[{i}].text is long (>38 chars)"));
                    }
                }
            }
            _ => self.err(format!("{here}: items needs 1 to 4 examples")),
        }
    }

    fn practice(&mut self, here: &str, raw: &PyDict) {
        if is_blank(&str_get(raw, "question")) {
            self.err(format!("{here}: question is required"));
        }
        match raw.get("options").and_then(PyValue::as_list) {
            Some(opts) if (2..=4).contains(&opts.len()) => {
                let n = i64::try_from(opts.len()).unwrap_or(i64::MAX);
                let ok = get(raw, "answer")
                    .as_int_strict()
                    .is_some_and(|a| (0..n).contains(&a));
                if !ok {
                    self.err(format!("{here}: answer must be an index into options"));
                }
            }
            _ => self.err(format!("{here}: options needs 2 to 4 strings")),
        }
    }

    fn vn(&mut self, here: &str, raw: &PyDict) -> Result<(), VislibError> {
        let hide_sprite = matches!(raw.get("hide_sprite"), Some(PyValue::Bool(true)));
        let sprite = get(raw, "sprite");
        if !hide_sprite {
            if is_blank(&py_str_or_empty(sprite)) {
                self.err(format!("{here}: sprite is required"));
            } else if self.missing(sprite)? {
                self.err(format!("{here}: sprite not found: {}", py_str(sprite)));
            }
        } else if !sprite.is_none() && (is_blank(&py_str(sprite)) || self.missing(sprite)?) {
            self.err(format!("{here}: sprite not found: {}", py_str(sprite)));
        }
        let bg = get(raw, "background");
        if bg.truthy() && self.missing(bg)? {
            self.err(format!("{here}: background not found: {}", py_str(bg)));
        }
        let lines = match raw.get("lines").and_then(PyValue::as_list) {
            Some(lines) if !lines.is_empty() => lines,
            _ => {
                self.err(format!("{here}: lines needs at least one line"));
                return Ok(());
            }
        };
        let n_lines = lines.len();
        for (i, l) in lines.iter().enumerate() {
            let Some(l) = l
                .as_dict()
                .filter(|l| !is_blank(&str_get(l, "who")) && !is_blank(&str_get(l, "text")))
            else {
                self.err(format!("{here}: lines[{i}] needs who and text"));
                continue;
            };
            let line_sprite = get(l, "sprite");
            if line_sprite.truthy() && self.missing(line_sprite)? {
                self.err(format!(
                    "{here}: lines[{i}].sprite not found: {}",
                    py_str(line_sprite)
                ));
            }
            let jp_len = py_len(&strip_tags(get(l, "text")));
            if jp_len > 48 {
                self.warn(format!(
                    "{here}: lines[{i}].text is long ({jp_len} > 48 chars)"
                ));
            }
            let vi_len = py_len(py_strip(&str_get(l, "vi")));
            if vi_len > 82 {
                self.warn(format!(
                    "{here}: lines[{i}].vi is long ({vi_len} > 82 chars)"
                ));
            }
            if let Some(bubble) = l.get("bubble").and_then(PyValue::as_dict) {
                let word = get(bubble, "word");
                if word.truthy() && py_len(&strip_tags(word)) > 28 {
                    self.warn(format!(
                        "{here}: lines[{i}].bubble.word is long (>28 chars)"
                    ));
                }
            }
            let danmaku = py_iter_or_empty(get(l, "danmaku"), "danmaku")?;
            for (di, dm) in danmaku.iter().enumerate() {
                let Some(dm) = dm.as_dict().filter(|d| {
                    !is_blank(&str_get(d, "word")) && !is_blank(&str_get(d, "meaning"))
                }) else {
                    self.err(format!(
                        "{here}: lines[{i}].danmaku[{di}] needs word and meaning"
                    ));
                    continue;
                };
                let meaning = get(dm, "meaning");
                let long = if word_count(meaning) > 6 {
                    true
                } else {
                    let s = meaning.as_str().ok_or_else(|| {
                        VislibError::attribute_error(format!(
                            "'{}' object has no attribute 'strip'",
                            meaning.type_name()
                        ))
                    })?;
                    py_len(py_strip(s)) > 30
                };
                if long {
                    self.warn(format!(
                        "{here}: lines[{i}].danmaku[{di}].meaning is long (>6 words)"
                    ));
                }
            }
        }
        if let Some(b) = raw.get("board").and_then(PyValue::as_dict) {
            self.vn_board(here, b, n_lines)?;
        }
        Ok(())
    }

    fn vn_board(&mut self, here: &str, b: &PyDict, n_lines: usize) -> Result<(), VislibError> {
        let last = i64::try_from(n_lines).unwrap_or(i64::MAX) - 1;
        let in_range = |v: &PyValue| v.as_int_or_bool().is_some_and(|x| (0..=last).contains(&x));
        if b.get("kaiwa")
            .and_then(PyValue::as_list)
            .is_some_and(|k| k.len() > 8)
        {
            self.warn(format!("{here}: board.kaiwa has >8 lines"));
        }
        let image = get(b, "image");
        if image.truthy() && self.missing(image)? {
            self.err(format!("{here}: board.image not found: {}", py_str(image)));
        }
        if get(b, "style").py_eq(&PyValue::from("cards")) {
            if let Some(rows) = b.get("rows").and_then(PyValue::as_list) {
                if rows.len() > 6 {
                    self.warn(format!("{here}: board.rows has {} cards (>6)", rows.len()));
                }
                let mut tall = 0usize;
                for (i, r) in rows.iter().enumerate() {
                    let r = r.as_dict().ok_or_else(|| {
                        VislibError::attribute_error(format!(
                            "board.rows[{i}]: '{}' object has no attribute 'get'",
                            r.type_name()
                        ))
                    })?;
                    let jp_len = py_len(&strip_tags(get(r, "jp")));
                    let vi_len = py_len(&str_get(r, "vi"));
                    if jp_len > 23 {
                        tall += 1;
                        self.warn(format!(
                            "{here}: board.rows[{i}].jp is long ({jp_len} > 23 chars)"
                        ));
                    } else if vi_len > 30 {
                        tall += 1;
                        self.warn(format!(
                            "{here}: board.rows[{i}].vi is long ({vi_len} > 30 chars)"
                        ));
                    }
                    let at_line = get(r, "atLine");
                    if !at_line.is_none() && !in_range(at_line) {
                        self.err(format!(
                            "{here}: board.rows[{i}].atLine out of range (0..{last})"
                        ));
                    }
                }
                if 110 + rows.len() * 84 + tall * 40 > 750 {
                    self.warn(format!(
                        "{here}: cards board may overflow dialogue box ({} cards, {tall} wrapped)",
                        rows.len()
                    ));
                }
            }
        }
        if let Some(doc) = b.get("document").and_then(PyValue::as_dict) {
            self.vn_document(here, doc, last)?;
        }
        Ok(())
    }

    fn vn_document(&mut self, here: &str, doc: &PyDict, last: i64) -> Result<(), VislibError> {
        let in_range = |v: &PyValue| v.as_int_or_bool().is_some_and(|x| (0..=last).contains(&x));
        let dlines = py_iter_or_empty(get(doc, "lines"), "board.document.lines")?;
        if dlines.is_empty() {
            self.err(format!("{here}: board.document.lines is required"));
        }
        let mut ids: Vec<&PyValue> = Vec::new();
        for ln in &dlines {
            if let Some(id) = ln.as_dict().map(|d| get(d, "id")).filter(|id| id.truthy()) {
                require_hashable(id, "board.document.lines[].id")?;
                ids.push(id);
            }
        }
        let stamps = doc.get("stamps").and_then(PyValue::as_dict);
        let decision = doc.get("decision").and_then(PyValue::as_dict);
        for side in [stamps, decision].into_iter().flatten() {
            let id = get(side, "id");
            if id.truthy() {
                require_hashable(id, "board.document id")?;
                ids.push(id);
            }
        }
        let boxes = if stamps.is_some() { 90 } else { 0 } + if decision.is_some() { 90 } else { 0 };
        if boxes + dlines.len() * 36 > 690 {
            self.warn(format!(
                "{here}: board.document has {} lines and may overflow",
                dlines.len()
            ));
        }
        for (i, ln) in dlines.iter().enumerate() {
            let ln = ln.as_dict().ok_or_else(|| {
                VislibError::attribute_error(format!(
                    "board.document.lines[{i}]: '{}' object has no attribute 'get'",
                    ln.type_name()
                ))
            })?;
            if py_len(&strip_tags(get(ln, "text"))) > 30 {
                self.warn(format!(
                    "{here}: board.document.lines[{i}] is long (>30 chars)"
                ));
            }
        }
        let marks = py_iter_or_empty(get(doc, "marks"), "board.document.marks")?;
        for (i, m) in marks.iter().enumerate() {
            let m = m.as_dict().ok_or_else(|| {
                VislibError::attribute_error(format!(
                    "board.document.marks[{i}]: '{}' object has no attribute 'get'",
                    m.type_name()
                ))
            })?;
            let target = get(m, "target");
            require_hashable(target, "board.document.marks[].target")?;
            if !ids.iter().any(|id| id.py_eq(target)) {
                self.err(format!(
                    "{here}: board.document.marks[{i}].target {} not found",
                    py_repr(target)
                ));
            }
            if !in_range(get(m, "atLine")) {
                self.err(format!(
                    "{here}: board.document.marks[{i}].atLine out of range (0..{last})"
                ));
            }
            let label = m.get("label").unwrap_or(&EMPTY_STR);
            let limit = if is_vietnamese(label) {
                VI_MARK_LABEL_MAX
            } else {
                18
            };
            if py_len(&strip_tags(label)) > limit {
                self.warn(format!(
                    "{here}: board.document.marks[{i}].label is long (>{limit} chars)"
                ));
            }
        }
        Ok(())
    }

    fn image(&mut self, here: &str, raw: &PyDict) -> Result<(), VislibError> {
        match raw.get("images").and_then(PyValue::as_list) {
            Some(imgs) if (1..=3).contains(&imgs.len()) => {
                for (i, im) in imgs.iter().enumerate() {
                    let Some(im) = im.as_dict().filter(|d| !is_blank(&str_get(d, "src"))) else {
                        self.err(format!("{here}: images[{i}].src is required"));
                        continue;
                    };
                    let src = get(im, "src");
                    if self.missing(src)? {
                        self.err(format!("{here}: picture not found: {}", py_str(src)));
                    }
                }
            }
            _ => self.err(format!("{here}: images needs 1 to 3 entries")),
        }
        Ok(())
    }

    fn custom_scene(&mut self, here: &str, raw: &PyDict) {
        if self.opts.lane == "factory" {
            self.err(format!(
                "{here}: custom_scene is forbidden when lane='factory'"
            ));
        }
        let comp = get(raw, "custom_component");
        if !comp.as_str().is_some_and(is_pascal_identifier) {
            self.err(format!(
                "{here}: custom_component must be PascalCase identifier (got {})",
                py_repr(comp)
            ));
        }
        let props = get(raw, "custom_props");
        if !props.is_none() && props.as_dict().is_none() {
            self.err(format!("{here}: custom_props must be an object"));
        }
        for key in ["caption_safe", "allow_static"] {
            let v = get(raw, key);
            if !v.is_none() && !matches!(v, PyValue::Bool(_)) {
                self.err(format!("{here}: {key} must be a boolean"));
            }
        }
    }

    /// Phần kiểm chung sau nhánh template: `ink`, `anchor`, `layout`, `overlay`, `sfx`.
    fn tail(&mut self, here: &str, t: &str, raw: &PyDict) {
        let inks = get(raw, "ink");
        if !inks.is_none() {
            let list: &[PyValue] = match inks {
                PyValue::List(items) => items,
                single => std::slice::from_ref(single),
            };
            for (i, ik) in list.iter().enumerate() {
                let Some(ik) = ik.as_dict() else { continue };
                if !get(ik, "type").py_eq(&PyValue::from("write")) {
                    continue;
                }
                if let Some(e) = check_ink_text(ik.get("text").unwrap_or(&EMPTY_STR)) {
                    self.err(format!("{here}: ink[{i}]: {e}"));
                }
                let x = get(ik, "x");
                if x.as_number().is_some_and(|v| !(0.0..=0.62).contains(&v)) {
                    self.warn(format!(
                        "{here}: ink[{i}].x={} may overflow chalkboard (keep <= 0.62)",
                        py_str(x)
                    ));
                }
            }
        }
        let anchor = get(raw, "anchor");
        if !anchor.is_none() {
            match anchor.as_dict() {
                None => self.err(format!("{here}: anchor must be an object")),
                Some(a) => {
                    for key in ["start_s", "end_s"] {
                        if a.get(key).is_some_and(|v| v.as_number().is_none()) {
                            self.err(format!("{here}: anchor.{key} must be numeric"));
                        }
                    }
                }
            }
        }
        let layout = get(raw, "layout");
        if !layout.is_none() && t != "dialogue" {
            match layout.as_dict() {
                None => self.err(format!("{here}: layout must be an object")),
                Some(l) => {
                    let aspect = get(l, "aspect");
                    if !aspect.is_none() && !in_list(aspect, ASPECTS) {
                        self.err(format!(
                            "{here}: layout.aspect must be one of {}",
                            ASPECTS.join(", ")
                        ));
                    }
                    let fs = get(l, "font_scale");
                    if !fs.is_none() && !fs.as_number().is_some_and(|v| (0.5..=1.2).contains(&v)) {
                        self.err(format!(
                            "{here}: layout.font_scale must be between 0.5 and 1.2"
                        ));
                    }
                }
            }
        }
        let overlay = get(raw, "overlay");
        if !overlay.is_none() {
            let kind = overlay.as_dict().map_or(&NONE, |d| get(d, "kind"));
            let deprecated = kind
                .as_str()
                .is_some_and(|k| k.starts_with("bokeh_") || DEPRECATED_OVERLAY_KINDS.contains(&k));
            if deprecated {
                self.err(format!(
                    "{here}: overlay.kind {} is deprecated and forbidden",
                    py_repr(kind)
                ));
            } else if overlay.as_dict().is_none() || !in_list(kind, OVERLAY_KINDS) {
                self.err(format!(
                    "{here}: overlay.kind must be one of {}",
                    OVERLAY_KINDS.join(", ")
                ));
            }
        }
        let sfx = get(raw, "sfx");
        if !sfx.is_none() {
            match sfx.as_list() {
                None => self.err(format!("{here}: sfx must be a list")),
                Some(events) => {
                    for (si, ev) in events.iter().enumerate() {
                        let Some(ev) = ev.as_dict().filter(|e| in_list(get(e, "kind"), SFX_KINDS))
                        else {
                            self.err(format!(
                                "{here}: sfx[{si}].kind must be one of {}",
                                SFX_KINDS.join(", ")
                            ));
                            continue;
                        };
                        if ev
                            .get("at_s")
                            .is_some_and(|v| !v.as_number().is_some_and(|x| x >= 0.0))
                        {
                            self.err(format!("{here}: sfx[{si}].at_s must be >= 0"));
                        }
                    }
                }
            }
        }
    }
}

/// `re.match(r"^[A-Z][A-Za-z0-9]*$", s)`; `$` của Python khớp cả trước một `\n` cuối chuỗi.
fn is_pascal_identifier(s: &str) -> bool {
    let s = s.strip_suffix('\n').unwrap_or(s);
    let mut chars = s.chars();
    chars.next().is_some_and(|c| c.is_ascii_uppercase()) && chars.all(|c| c.is_ascii_alphanumeric())
}

/// `validate_visuals(data, cue_count, public_dir, check_assets, lane)`: lỗi và cảnh báo của `visuals.json`.
///
/// Ownership: chỉ mượn `data`; cấp phát chuỗi thông điệp. Độ phức tạp O(kích thước `data`) cộng một lần dò
/// đĩa cho mỗi đường dẫn asset khi `check_files` bật.
///
/// # Errors
///
/// [`VislibError::PyTypeError`] ở các chỗ Python ném `TypeError`/`AttributeError` (asset không phải chuỗi,
/// `danmaku`/`document.lines` là số, dòng tài liệu không phải dict, `target` là list...).
pub fn validate_visuals(
    data: &PyValue,
    opts: &ValidateOptions<'_>,
    fs: &dyn AssetFs,
) -> Result<Findings, VislibError> {
    let scenes = match data.as_dict().map(|d| (d, d.get("scenes"))) {
        Some((d, Some(PyValue::List(scenes)))) => (d, scenes),
        _ => {
            return Ok(Findings {
                errors: vec![r#"the file must be {"scenes": [...]}"#.to_owned()],
                warnings: Vec::new(),
            })
        }
    };
    let (doc, scenes) = scenes;
    let check_files = opts.check_assets && fs.is_dir(opts.public_dir) && !opts.skip_asset_check;
    let mut ck = Checker {
        opts,
        fs,
        check_files,
        out: Findings::default(),
    };
    let aspect = get(doc, "aspect");
    if !aspect.is_none() && !in_list(aspect, ASPECTS) {
        ck.err(format!(
            "aspect must be one of {} (got {})",
            ASPECTS.join(", "),
            py_repr(aspect)
        ));
    }
    let mut seen_cues = BTreeSet::new();
    for (n, scene) in scenes.iter().enumerate() {
        ck.scene(n, scene, &mut seen_cues)?;
    }
    if scenes.is_empty() {
        ck.warn("no scenes".to_owned());
    }
    Ok(ck.out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regexes_compile() {
        for re in [
            &*TAGS,
            &*RUBY_BASE,
            &*QUOTED,
            &*JP_CHAR,
            &*LATIN_VI,
            &*YOMOGI_FORBIDDEN,
            &*BROKEN_FURIGANA,
        ] {
            assert!(!re.as_str().is_empty());
        }
    }

    #[test]
    fn bare_lesson_number_scanner_matches_python_regex() {
        for (text, want) in [
            ("四課", true),
            ("第四課", false),
            ("4課", true),
            ("14課", false),
            ("４課", false),
            ("１4課", false),
            ("a8課", true),
            ("課", false),
            ("", false),
            ("第8課と8課", true),
        ] {
            assert_eq!(has_bare_lesson_number(text), want, "{text}");
        }
    }

    #[test]
    fn pascal_identifier_allows_trailing_newline_like_python() {
        assert!(is_pascal_identifier("MyScene"));
        assert!(is_pascal_identifier("MyScene\n"));
        assert!(!is_pascal_identifier("myScene"));
        assert!(!is_pascal_identifier("A_b"));
        assert!(!is_pascal_identifier(""));
    }
}
