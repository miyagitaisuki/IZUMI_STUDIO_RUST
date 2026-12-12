//! Khóa thời gian theo âm thanh (Chặng 4 · 4.3b): port `apps/opencut/scripts/vislib/timelock.py`.
//!
//! Đợt này port hàm thuần, model, [`VoiceoverTracker`] và [`AudioManifest`] trong bộ nhớ (PR 1). Loader đọc file
//! (`from_audio_manifest`, `from_timeline`, `from_lesson_dir`, `save`, `parse_script_lines_for_manifest`) thuộc PR 2.
//! Python vẫn là đường chạy thật; Rust chỉ được nghiêm hơn ở các ca `Unsupported` (D7).
//!
//! Mức sàn: golden `tests/golden_lessons/fixtures/vislib_core/timelock/`.

pub mod audio_query;
pub mod interp;
pub mod load;
pub mod manifest;
pub mod save;
pub mod script;
pub mod text;
pub mod tracker;

use std::borrow::Cow;

use crate::error::VislibError;
use crate::py::{py_float, py_iter, py_len, py_round, py_str, py_strip, PyDict, PyValue};
use crate::timepoint::TimePoint;

pub use audio_query::{
    audio_query_duration, mora_timings_from_audio_query, moras_from_audio_query,
};
pub use interp::TimeInterpolator;
pub use load::{build_audio_manifest_from_timeline, QueryTiming};
pub use manifest::{
    normalize_utterance_index, AudioManifest, ManifestOptions, UtteranceRef, WordRef,
};
pub use save::dumps_indent2;
pub use script::{parse_script_lines_for_manifest, parse_script_text};
pub use text::{clean_text_for_tts, engine_spoken_text, plain_text, reading_text, strip_bookmarks, to_katakana};
pub use tracker::VoiceoverTracker;

/// `_round3(x)`: `round(float(x), 3)`.
pub(crate) fn round3(x: f64) -> f64 {
    py_round(x, 3)
}

/// `max(0.0, x)` của Python: `x` nếu `x > 0.0`, còn lại `0.0`.
pub(crate) fn pos(x: f64) -> f64 {
    if x > 0.0 {
        x
    } else {
        0.0
    }
}

/// `max(a, b)` của Python: giữ `a` khi hòa.
pub(crate) fn py_max(a: f64, b: f64) -> f64 {
    if b > a {
        b
    } else {
        a
    }
}

/// `min(a, b)` của Python: giữ `a` khi hòa.
pub(crate) fn py_min(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// `len(s)` theo code point.
pub(crate) fn py_count(s: &str) -> usize {
    py_len(s)
}

/// `d.get(key)` của Python: `AttributeError` khi `v` không phải dict.
pub(crate) fn dict_get<'a>(v: &'a PyValue, key: &str) -> Result<Option<&'a PyValue>, VislibError> {
    match v {
        PyValue::Dict(d) => Ok(d.get(key)),
        other => Err(VislibError::attribute_error(format!(
            "'{}' object has no attribute 'get'",
            other.type_name()
        ))),
    }
}

/// `d.get(key) or <mặc định>`: khóa thiếu hoặc giá trị falsy thì trả `None`.
pub(crate) fn dict_get_truthy<'a>(
    v: &'a PyValue,
    key: &str,
) -> Result<Option<&'a PyValue>, VislibError> {
    Ok(dict_get(v, key)?.filter(|x| x.truthy()))
}

/// `float(d.get(key) or default)`.
pub(crate) fn float_or(v: Option<&PyValue>, default: f64) -> Result<f64, VislibError> {
    match v {
        Some(x) if x.truthy() => py_float(x),
        _ => Ok(default),
    }
}

/// `float(d.get(key, default))`: khóa có mặt (kể cả `None`) thì ép kiểu giá trị đó.
pub(crate) fn float_get(v: &PyValue, key: &str, default: f64) -> Result<f64, VislibError> {
    match dict_get(v, key)? {
        Some(x) => py_float(x),
        None => Ok(default),
    }
}

/// `str(d.get(key, default))`.
pub(crate) fn str_get(v: &PyValue, key: &str, default: &str) -> Result<String, VislibError> {
    Ok(match dict_get(v, key)? {
        Some(x) => py_str(x).into_owned(),
        None => default.to_owned(),
    })
}

/// `for x in value` của Python.
pub(crate) fn items(value: &PyValue) -> Result<Cow<'_, [PyValue]>, VislibError> {
    py_iter(value)
}

/// `for x in (value or [])` của Python.
pub(crate) fn items_or_empty(value: Option<&PyValue>) -> Result<Cow<'_, [PyValue]>, VislibError> {
    match value {
        Some(v) if v.truthy() => py_iter(v),
        _ => Ok(Cow::Owned(Vec::new())),
    }
}

/// Một từ hoặc một mora (`timelock.WordTiming`).
#[derive(Debug, Clone, PartialEq)]
pub struct WordTiming {
    /// Mã (`w01`, `m003`).
    pub id: String,
    /// Chữ.
    pub text: String,
    /// Bắt đầu (giây).
    pub start_s: f64,
    /// Kết thúc (giây).
    pub end_s: f64,
    /// `true` khi thời gian là ước lượng.
    pub interpolated: bool,
}

impl WordTiming {
    /// `to_dict()`: làm tròn thời gian; `interpolated` chỉ ghi khi `true`.
    pub fn to_dict(&self) -> PyDict {
        let mut d = PyDict::new();
        d.insert("id", PyValue::Str(self.id.clone()));
        d.insert("text", PyValue::Str(self.text.clone()));
        d.insert("start_s", PyValue::Float(round3(self.start_s)));
        d.insert("end_s", PyValue::Float(round3(self.end_s)));
        if self.interpolated {
            d.insert("interpolated", PyValue::Bool(true));
        }
        d
    }
}

/// Một câu thoại (`timelock.Utterance`).
#[derive(Debug, Clone, PartialEq)]
pub struct Utterance {
    /// Mã (`u01`).
    pub id: String,
    /// Mã dòng kịch bản (`L001`).
    pub line_id: String,
    /// Chỉ số cue (0-based).
    pub cue: i64,
    /// Chỉ số cue gốc trước khi tách.
    pub orig_cue: i64,
    /// Vai (`"1"`, `"2"`).
    pub role: String,
    /// Bắt đầu (giây).
    pub start_s: f64,
    /// Kết thúc (giây).
    pub end_s: f64,
    /// Lời thoại có ruby và bookmark.
    pub text: String,
    /// Bản dịch tiếng Việt.
    pub vi: String,
    /// Từ (hoặc cụm âm tiết).
    pub words: Vec<WordTiming>,
    /// Mora chính xác từ AivisSpeech, rỗng nếu không có.
    pub moras: Vec<WordTiming>,
}

impl Utterance {
    /// `duration_s`: `round3(max(0, end - start))`.
    pub fn duration_s(&self) -> f64 {
        round3(pos(self.end_s - self.start_s))
    }

    /// `to_dict()`.
    pub fn to_dict(&self) -> PyDict {
        let mut d = PyDict::new();
        d.insert("id", PyValue::Str(self.id.clone()));
        d.insert("line_id", PyValue::Str(self.line_id.clone()));
        d.insert("cue", PyValue::Int(self.cue));
        d.insert("orig_cue", PyValue::Int(self.orig_cue));
        d.insert("role", PyValue::Str(self.role.clone()));
        d.insert("start_s", PyValue::Float(round3(self.start_s)));
        d.insert("end_s", PyValue::Float(round3(self.end_s)));
        d.insert("duration_s", PyValue::Float(self.duration_s()));
        d.insert("text", PyValue::Str(self.text.clone()));
        d.insert("vi", PyValue::Str(self.vi.clone()));
        d.insert(
            "words",
            PyValue::List(
                self.words
                    .iter()
                    .map(|w| PyValue::Dict(w.to_dict()))
                    .collect(),
            ),
        );
        if !self.moras.is_empty() {
            d.insert(
                "moras",
                PyValue::List(
                    self.moras
                        .iter()
                        .map(|m| PyValue::Dict(m.to_dict()))
                        .collect(),
                ),
            );
        }
        d
    }
}

/// Khoảng khóa thời gian cho một cảnh (`timelock.TimeAnchor`).
#[derive(Debug, Clone, PartialEq)]
pub struct TimeAnchor {
    /// Câu đầu của khoảng.
    pub start_utterance: String,
    /// Câu cuối của khoảng.
    pub end_utterance: String,
    /// Cue đầu.
    pub cue: i64,
    /// Cue cuối.
    pub until_cue: i64,
    /// Bắt đầu (giây).
    pub start_s: f64,
    /// Kết thúc (giây).
    pub end_s: f64,
    /// Độ lệch của từng câu so với câu đầu.
    pub beats: Vec<f64>,
    /// `false` khi thời gian chưa được giải thật.
    pub resolved: bool,
    /// Mốc đặt tên (`with_trigger`).
    pub triggers: PyDict,
}

impl TimeAnchor {
    /// `duration_s`.
    pub fn duration_s(&self) -> f64 {
        round3(pos(self.end_s - self.start_s))
    }

    /// `with_trigger(name, point)`: trả khoảng mới có thêm mốc `name`.
    pub fn with_trigger(&self, name: &str, point: &TimePoint) -> Self {
        let mut triggers = self.triggers.clone(); // CLONE_REASON: `with_trigger` trả bản mới, bản gốc vẫn dùng được (như Python).
        triggers.insert(name, PyValue::Dict(point.to_dict(Some(self.start_s))));
        Self {
            triggers,
            ..self.clone() // CLONE_REASON: giữ nguyên các trường còn lại theo bản sao (Python tạo đối tượng mới).
        }
    }

    /// `to_dict()`.
    pub fn to_dict(&self) -> PyDict {
        let mut d = PyDict::new();
        d.insert(
            "start_utterance",
            PyValue::Str(self.start_utterance.clone()),
        );
        d.insert("end_utterance", PyValue::Str(self.end_utterance.clone()));
        d.insert("cue", PyValue::Int(self.cue));
        d.insert("until_cue", PyValue::Int(self.until_cue));
        d.insert("start_s", PyValue::Float(round3(self.start_s)));
        d.insert("end_s", PyValue::Float(round3(self.end_s)));
        d.insert("duration_s", PyValue::Float(self.duration_s()));
        if !self.beats.is_empty() {
            d.insert(
                "beats",
                PyValue::List(
                    self.beats
                        .iter()
                        .map(|b| PyValue::Float(round3(*b)))
                        .collect(),
                ),
            );
        }
        if !self.triggers.is_empty() {
            d.insert("triggers", PyValue::Dict(self.triggers.clone())); // CLONE_REASON: `to_dict` trả dict sở hữu.
        }
        if !self.resolved {
            d.insert("resolved", PyValue::Bool(false));
        }
        d
    }
}

/// `_attach_words_from_whisper`: gắn từ của Whisper (thời gian tính từ đầu đoạn) vào câu có tâm nằm trong
/// `[start - 0.15, end + 0.15]`.
///
/// # Errors
///
/// `TypeError`/`AttributeError` đúng như Python khi mục không phải dict hoặc không ép được `float`.
pub fn attach_words(utterances: &mut [Utterance], words: &[PyValue]) -> Result<(), VislibError> {
    if words.is_empty() || utterances.is_empty() {
        return Ok(());
    }
    for u in utterances.iter_mut() {
        let lo = u.start_s - 0.15;
        let hi = u.end_s + 0.15;
        let mut matched: Vec<WordTiming> = Vec::new();
        for w in words {
            let ws = float_get(w, "start", 0.0)?;
            let we = match dict_get(w, "end")? {
                Some(x) => py_float(x)?,
                None => ws,
            };
            let mid = (ws + we) / 2.0;
            let txt = py_strip(&str_get(w, "text", "")?).to_owned();
            if !txt.is_empty() && lo <= mid && mid <= hi {
                matched.push(WordTiming {
                    id: format!("w{:02}", matched.len() + 1),
                    text: txt,
                    start_s: py_max(u.start_s, ws),
                    end_s: py_min(u.end_s, py_max(ws, we)),
                    interpolated: false,
                });
            }
        }
        if !matched.is_empty() {
            u.words = matched;
        }
    }
    Ok(())
}

/// `_interpolate_words`: ước lượng từ theo chunk giữa các dấu câu khi không có từ thật.
pub fn interpolate_words(u: &Utterance) -> Vec<WordTiming> {
    let plain = plain_text(&u.text);
    if plain.is_empty() {
        return Vec::new();
    }
    let mut chunks: Vec<String> = plain
        .split(is_separator)
        .filter(|c| !c.is_empty())
        .map(str::to_owned)
        .collect();
    if chunks.is_empty() {
        chunks.push(plain);
    }
    let total_chars = chunks.iter().map(|c| py_count(c)).sum::<usize>().max(1) as f64;
    let dur = py_max(0.2, u.end_s - u.start_s);
    let mut cursor = u.start_s;
    let mut out = Vec::with_capacity(chunks.len());
    for (i, chunk) in chunks.into_iter().enumerate() {
        let span = dur * (py_count(&chunk) as f64 / total_chars);
        out.push(WordTiming {
            id: format!("w{:02}", i + 1),
            text: chunk,
            start_s: round3(cursor),
            end_s: round3(cursor + span),
            interpolated: true,
        });
        cursor += span;
    }
    out
}

/// Ký tự phân tách của `_interpolate_words`: dấu câu CJK, ASCII và mọi khoảng trắng Python (`\s`).
fn is_separator(c: char) -> bool {
    matches!(
        c,
        '、' | '。'
            | '！'
            | '？'
            | '!'
            | '?'
            | '・'
            | '「'
            | '」'
            | '『'
            | '』'
            | '（'
            | '）'
            | '('
            | ')'
            | '\u{3000}'
    ) || crate::py::py_isspace(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_split_on_punctuation_and_python_whitespace() {
        let u = Utterance {
            id: "u01".into(),
            line_id: "L001".into(),
            cue: 0,
            orig_cue: 0,
            role: "1".into(),
            start_s: 0.0,
            end_s: 2.0,
            text: "あい、う\u{1c}え".into(),
            vi: String::new(),
            words: vec![],
            moras: vec![],
        };
        let words = interpolate_words(&u);
        let texts: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        assert_eq!(texts, vec!["あい", "う", "え"]);
    }

    #[test]
    fn duration_clamps_at_zero() {
        let mut u = Utterance {
            id: "u01".into(),
            line_id: "L001".into(),
            cue: 0,
            orig_cue: 0,
            role: "1".into(),
            start_s: 3.0,
            end_s: 1.0,
            text: String::new(),
            vi: String::new(),
            words: vec![],
            moras: vec![],
        };
        assert_eq!(u.duration_s(), 0.0);
        u.end_s = 4.25;
        assert_eq!(u.duration_s(), 1.25);
    }
}
