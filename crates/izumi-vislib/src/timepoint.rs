//! `timelock.TimePoint` tối thiểu (Chặng 4 · 4.3a, quyết định D6): dữ liệu, `to_dict`, `relative_to`.
//!
//! `boards.chalk` cần `TimePoint.to_dict()`; bộ giải thời gian (`AudioManifest`, resolver) thuộc 4.3b.
//! Trong golden và trong bộ phát lại 4.4, một `TimePoint` mã hoá là `{"$timepoint": {<trường>}}` (xem
//! [`PyValue::untag`]); trường theo đúng thứ tự dataclass Python.

use crate::error::VislibError;
use crate::py::{py_round, PyDict, PyValue};

/// Một mốc thời gian khoá vào một câu thoại (và có thể một từ), như `timelock.TimePoint`.
#[derive(Debug, Clone, PartialEq)]
pub struct TimePoint {
    /// Mã câu thoại (`"u04"`).
    pub utterance_id: String,
    /// Chỉ số cue của câu thoại.
    pub cue: i64,
    /// Thời điểm tuyệt đối (giây).
    pub abs_s: f64,
    /// Độ lệch so với đầu câu (giây); `0.0` thì không ghi ra `to_dict`.
    pub offset_s: f64,
    /// Mã từ, nếu mốc khoá vào một từ.
    pub word_id: Option<String>,
    /// Chữ của từ đó.
    pub word_text: Option<String>,
    /// `False` khi không giải được thời gian thật (đang dùng giá trị nội suy).
    pub resolved: bool,
}

/// Thứ tự trường của dataclass Python (cũng là thứ tự khóa trong `{"$timepoint": {...}}`).
pub const FIELDS: &[&str] = &[
    "utterance_id",
    "cue",
    "abs_s",
    "offset_s",
    "word_id",
    "word_text",
    "resolved",
];

impl TimePoint {
    /// `TimePoint(utterance_id, cue, abs_s)` với các trường còn lại mặc định như Python.
    pub fn new(utterance_id: impl Into<String>, cue: i64, abs_s: f64) -> Self {
        Self {
            utterance_id: utterance_id.into(),
            cue,
            abs_s,
            offset_s: 0.0,
            word_id: None,
            word_text: None,
            resolved: true,
        }
    }

    /// `TimePoint(**fields)` từ dict đã giải mã.
    ///
    /// Ownership: mượn `fields`, sao chuỗi vào giá trị mới. Python không kiểm kiểu trường dataclass; Rust chỉ
    /// nhận kiểu đúng nghĩa (`str`, `int`, số, `str|None`, `bool`): kiểu khác là [`VislibError::Unsupported`] (D7).
    ///
    /// # Errors
    ///
    /// Thiếu trường bắt buộc hoặc thừa trường lạ ([`VislibError::PyTypeError`], như Python), hoặc trường sai
    /// kiểu ([`VislibError::Unsupported`]).
    pub fn from_py(fields: &PyDict) -> Result<Self, VislibError> {
        if let Some(extra) = fields.keys().find(|k| !FIELDS.contains(k)) {
            return Err(VislibError::type_error(format!(
                "TimePoint.__init__() got an unexpected keyword argument '{extra}'"
            )));
        }
        let required = |name: &str| {
            fields.get(name).ok_or_else(|| {
                VislibError::type_error(format!(
                    "TimePoint.__init__() missing required argument: '{name}'"
                ))
            })
        };
        let bad = |name: &str, v: &PyValue| {
            VislibError::unsupported(format!(
                "TimePoint.{name} kiểu {} (chỉ nhận kiểu đúng nghĩa)",
                v.type_name()
            ))
        };
        let utterance = required("utterance_id")?;
        let utterance_id = utterance
            .as_str()
            .ok_or_else(|| bad("utterance_id", utterance))?
            .to_owned();
        let cue_v = required("cue")?;
        let cue = cue_v.as_int_strict().ok_or_else(|| bad("cue", cue_v))?;
        let seconds = |name: &str, v: &PyValue| match v {
            PyValue::Int(_) | PyValue::Float(_) => v.as_number().ok_or_else(|| bad(name, v)),
            _ => Err(bad(name, v)),
        };
        let abs_s = seconds("abs_s", required("abs_s")?)?;
        let offset_s = match fields.get("offset_s") {
            None => 0.0,
            Some(v) => seconds("offset_s", v)?,
        };
        let opt_str = |name: &str| match fields.get(name) {
            None | Some(PyValue::None) => Ok(None),
            Some(PyValue::Str(s)) => Ok(Some(s.to_owned())),
            Some(v) => Err(bad(name, v)),
        };
        let resolved = match fields.get("resolved") {
            None => true,
            Some(PyValue::Bool(b)) => *b,
            Some(v) => return Err(bad("resolved", v)),
        };
        Ok(Self {
            utterance_id,
            cue,
            abs_s,
            offset_s,
            word_id: opt_str("word_id")?,
            word_text: opt_str("word_text")?,
            resolved,
        })
    }

    /// Mọi trường theo thứ tự dataclass (dạng `dataclasses.asdict`), dùng cho mã hoá `$timepoint`.
    pub fn fields(&self) -> PyDict {
        let opt = |v: &Option<String>| v.as_deref().map_or(PyValue::None, PyValue::from);
        [
            ("utterance_id", PyValue::from(self.utterance_id.as_str())),
            ("cue", PyValue::Int(self.cue)),
            ("abs_s", PyValue::Float(self.abs_s)),
            ("offset_s", PyValue::Float(self.offset_s)),
            ("word_id", opt(&self.word_id)),
            ("word_text", opt(&self.word_text)),
            ("resolved", PyValue::Bool(self.resolved)),
        ]
        .into_iter()
        .collect()
    }

    /// `relative_to(scene_start_s)`: `round(max(0.0, abs_s - scene_start_s), 3)`.
    pub fn relative_to(&self, scene_start_s: f64) -> f64 {
        let delta = self.abs_s - scene_start_s;
        // `max(0.0, d)` của Python trả đối số đầu trừ khi `d` lớn hơn hẳn (NaN, -0.0 cho ra 0.0).
        py_round(if delta > 0.0 { delta } else { 0.0 }, 3)
    }

    /// `to_dict(scene_start_s=None)`: khóa `utterance_id`, `cue`, `abs_s`, rồi `at_s`/`offset_s`/`word`/
    /// `word_text`/`resolved` khi có, đúng thứ tự Python.
    pub fn to_dict(&self, scene_start_s: Option<f64>) -> PyDict {
        let mut d = PyDict::with_capacity(7);
        d.insert("utterance_id", PyValue::from(self.utterance_id.as_str()));
        d.insert("cue", PyValue::Int(self.cue));
        d.insert("abs_s", PyValue::Float(py_round(self.abs_s, 3)));
        if let Some(start) = scene_start_s {
            d.insert("at_s", PyValue::Float(self.relative_to(start)));
        }
        if self.offset_s != 0.0 {
            d.insert("offset_s", PyValue::Float(py_round(self.offset_s, 3)));
        }
        if let Some(word) = self.word_id.as_deref().filter(|w| !w.is_empty()) {
            d.insert("word", PyValue::from(word));
        }
        if let Some(text) = self.word_text.as_deref().filter(|w| !w.is_empty()) {
            d.insert("word_text", PyValue::from(text));
        }
        if !self.resolved {
            d.insert("resolved", PyValue::Bool(false));
        }
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn to_dict_minimal_has_three_keys() {
        let d = TimePoint::new("u04", 3, 12.3456).to_dict(None);
        assert_eq!(
            d.keys().collect::<Vec<_>>(),
            ["utterance_id", "cue", "abs_s"]
        );
        assert_eq!(d.get("abs_s"), Some(&PyValue::Float(12.346)));
    }

    #[test]
    fn relative_to_clamps_negative_and_nan() {
        let tp = TimePoint::new("u", 0, 1.0);
        assert_eq!(tp.relative_to(3.0), 0.0);
        assert_eq!(tp.relative_to(f64::NAN), 0.0);
        assert_eq!(tp.relative_to(0.5), 0.5);
    }

    #[test]
    fn from_py_rejects_unknown_and_missing() {
        let d: PyDict = [("utterance_id", PyValue::from("u"))].into_iter().collect();
        assert!(TimePoint::from_py(&d).is_err());
        let mut full = TimePoint::new("u", 1, 2.0).fields();
        assert!(TimePoint::from_py(&full).is_ok());
        full.insert("lạ", PyValue::None);
        let err = TimePoint::from_py(&full).unwrap_err();
        assert_eq!(err.py_exception_type(), Some("TypeError"));
    }

    #[test]
    fn from_py_round_trips_fields() {
        let mut tp = TimePoint::new("u9", 4, 1.5);
        tp.offset_s = 0.25;
        tp.word_id = Some("w".into());
        tp.resolved = false;
        assert_eq!(TimePoint::from_py(&tp.fields()).unwrap(), tp);
    }
}
