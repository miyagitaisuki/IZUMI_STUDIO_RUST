//! [`AudioManifest`] trong bộ nhớ: tra câu theo mã, cue hoặc dòng; dựng khoảng, điểm và bộ theo dõi
//! (`timelock.py`, phần không đọc file). Các hàm `from_*` và `save` thuộc PR 2.

use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

use regex::Regex;

use crate::error::VislibError;
use crate::py::{py_repr_str, py_strip, PyDict, PyValue};
use crate::timepoint::TimePoint;

use super::{
    interpolate_words, pos, py_max, round3, TimeAnchor, Utterance, VoiceoverTracker, WordTiming,
};

/// `_UID_ALIAS_RE` của Python: `u01`, `L001`, … (`\d` được giữ thành `\p{Nd}` rồi kiểm ASCII ở [`ordinal`]).
static UID_ALIAS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[uUlL]0*(\p{Nd}+)$").expect("regex hằng hợp lệ"));
static MORA_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[mM]0*(\p{Nd}+)$").expect("regex hằng hợp lệ"));
static WORD_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[wW]0*(\p{Nd}+)$").expect("regex hằng hợp lệ"));

/// `int(chuỗi chữ số)`. Chữ số ngoài ASCII là `Unsupported` (D7): Python nhận, Rust chưa mô phỏng.
fn ordinal(digits: &str) -> Result<Option<i64>, VislibError> {
    if !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(VislibError::unsupported(
            "chữ số ngoài ASCII trong mã câu hoặc mora (int() của Python)",
        ));
    }
    Ok(digits.parse::<i64>().ok())
}

/// Chỉ số 0-based từ mã 1-based (`"w03"` -> `2`); `None` khi không dương hoặc vượt `usize`.
fn one_based(digits: &str) -> Result<Option<usize>, VislibError> {
    Ok(ordinal(digits)?
        .and_then(|n| n.checked_sub(1))
        .and_then(|i| usize::try_from(i).ok()))
}

/// `_normalize_ruby_syntax`-cousin: `normalize_utterance_index` với chuỗi. `u01` -> `0`, `u00` -> `None`.
///
/// # Errors
///
/// [`VislibError::Unsupported`] khi chữ số trong mã không phải ASCII.
pub fn normalize_utterance_index(key: &str) -> Result<Option<i64>, VislibError> {
    // Python: `_UID_ALIAS_RE.match(str(uid).strip())`.
    let Some(caps) = UID_ALIAS.captures(py_strip(key)) else {
        return Ok(None);
    };
    Ok(ordinal(&caps[1])?.map(|n| n - 1).filter(|idx| *idx >= 0))
}

/// Tham chiếu câu: mã chuỗi hoặc cue nguyên (`int`, không `bool`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UtteranceRef {
    /// Mã `u01`, `L001`, … (được strip và thử cả dạng chữ thường).
    Id(String),
    /// Cue (0-based), có thể đi qua bảng `by_old`.
    Cue(i64),
}

impl UtteranceRef {
    /// `repr()` của Python cho tham chiếu này (dùng trong thông điệp lỗi).
    pub fn repr(&self) -> String {
        match self {
            UtteranceRef::Id(s) => py_repr_str(s),
            UtteranceRef::Cue(c) => c.to_string(),
        }
    }
}

impl From<&str> for UtteranceRef {
    fn from(value: &str) -> Self {
        UtteranceRef::Id(value.to_owned())
    }
}

/// Tham chiếu từ trong câu: chỉ số 0-based (`int`) hoặc chuỗi (mã `w03`/`m005` hoặc chữ Nhật).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WordRef {
    /// Chỉ số 0-based; âm hoặc vượt độ dài thì rơi về `at(uid)`.
    Index(i64),
    /// Chuỗi tham chiếu, sẽ được strip.
    Text(String),
}

/// Tham số dựng [`AudioManifest`] trong bộ nhớ (`AudioManifest.__init__`).
#[derive(Debug, Clone, PartialEq)]
pub struct ManifestOptions {
    /// Tên bài.
    pub lesson: String,
    /// Tên engine (mặc định `aivis`).
    pub engine: String,
    /// Thời lượng tổng; `None` thì lấy `max(end_s)`.
    pub duration_s: Option<f64>,
    /// Độ lệch thân bài (giây).
    pub body_offset_s: f64,
    /// `false` khi thời gian chưa được giải thật.
    pub resolved: bool,
    /// Đường dẫn file nguồn (nếu có).
    pub source_path: Option<String>,
    /// Ánh xạ cue gốc -> các cue mới (`by_old`).
    pub by_old: Vec<(i64, Vec<i64>)>,
}

impl Default for ManifestOptions {
    fn default() -> Self {
        Self {
            lesson: String::new(),
            engine: "aivis".to_owned(),
            duration_s: None,
            body_offset_s: 0.0,
            resolved: true,
            source_path: None,
            by_old: Vec::new(),
        }
    }
}

/// Bảng thời gian đã giải của AivisSpeech cho một bài (`timelock.AudioManifest`).
#[derive(Debug, Clone, PartialEq)]
pub struct AudioManifest {
    /// Các câu, theo thứ tự nạp.
    pub utterances: Vec<Utterance>,
    /// Tên bài.
    pub lesson: String,
    /// Tên engine.
    pub engine: String,
    /// Độ lệch thân bài (giây).
    pub body_offset_s: f64,
    /// `false` khi thời gian chưa được giải thật.
    pub resolved: bool,
    /// Đường dẫn file nguồn (nếu có).
    pub source_path: Option<String>,
    /// Ánh xạ cue gốc -> các cue mới.
    pub by_old: Vec<(i64, Vec<i64>)>,
    /// Thời lượng tổng (giây, đã làm tròn).
    pub duration_s: f64,
    /// Mã câu (cả dạng chữ thường, cả mã dòng) -> cue. Ghi đè theo thứ tự, như dict Python.
    by_id: HashMap<String, i64>,
    /// Cue -> chỉ số trong `utterances`. Ghi đè theo thứ tự, như dict Python.
    by_cue: BTreeMap<i64, usize>,
}

impl AudioManifest {
    /// `AudioManifest(utterances, ...)`.
    pub fn new(utterances: Vec<Utterance>, opts: ManifestOptions) -> Self {
        let duration_s = match opts.duration_s {
            Some(d) => round3(d),
            None => match utterances.iter().map(|u| u.end_s).reduce(py_max) {
                Some(m) => round3(m),
                None => 0.0,
            },
        };
        let mut by_id = HashMap::new();
        let mut by_cue = BTreeMap::new();
        for (i, u) in utterances.iter().enumerate() {
            by_id.insert(u.id.clone(), u.cue); // CLONE_REASON: khóa `HashMap` sở hữu chuỗi.
            by_id.insert(u.id.to_lowercase(), u.cue);
            by_id.insert(u.line_id.clone(), u.cue); // CLONE_REASON: như trên.
            by_id.insert(u.line_id.to_lowercase(), u.cue);
            by_cue.insert(u.cue, i);
        }
        Self {
            utterances,
            lesson: opts.lesson,
            engine: opts.engine,
            body_offset_s: opts.body_offset_s,
            resolved: opts.resolved,
            source_path: opts.source_path,
            by_old: opts.by_old,
            duration_s,
            by_id,
            by_cue,
        }
    }

    /// `len(manifest)`.
    pub fn utterance_count(&self) -> usize {
        self.utterances.len()
    }

    fn cue_at(&self, cue: i64) -> Result<&Utterance, VislibError> {
        self.by_cue
            .get(&cue)
            .and_then(|&i| self.utterances.get(i))
            .ok_or_else(|| VislibError::PyKeyError(cue.to_string()))
    }

    /// `_resolve_cue_range`: tham chiếu thành `(cue đầu, cue cuối)`.
    ///
    /// # Errors
    ///
    /// `KeyError` khi không tìm thấy (thông điệp giữ `repr` như Python), `IndexError` khi `by_old` rỗng cho một cue.
    pub fn resolve(&self, uid: &UtteranceRef) -> Result<(i64, i64), VislibError> {
        match uid {
            UtteranceRef::Id(raw) => {
                let key = py_strip(raw);
                if let Some(&c) = self.by_id.get(key) {
                    return Ok((c, c));
                }
                let lower = key.to_lowercase();
                if let Some(&c) = self.by_id.get(&lower) {
                    return Ok((c, c));
                }
                if let Some(idx) = normalize_utterance_index(key)? {
                    if self.by_cue.contains_key(&idx) {
                        return Ok((idx, idx));
                    }
                }
                let msg = format!(
                    "Unknown utterance_id {} (manifest has {} utterances)",
                    py_repr_str(raw),
                    self.utterances.len()
                );
                Err(VislibError::PyKeyError(py_repr_str(&msg)))
            }
            UtteranceRef::Cue(c) => {
                if let Some((_, mapped)) = self.by_old.iter().find(|(k, _)| k == c) {
                    let (Some(first), Some(last)) = (mapped.first(), mapped.last()) else {
                        return Err(VislibError::index_error("list index out of range"));
                    };
                    return Ok((*first, *last));
                }
                if self.by_cue.contains_key(c) {
                    return Ok((*c, *c));
                }
                let msg = format!(
                    "Cue {c} out of range (manifest has {} utterances)",
                    self.utterances.len()
                );
                Err(VislibError::PyKeyError(py_repr_str(&msg)))
            }
        }
    }

    /// `utterance(uid)`.
    ///
    /// # Errors
    ///
    /// Như [`Self::resolve`].
    pub fn utterance(&self, uid: &UtteranceRef) -> Result<&Utterance, VislibError> {
        let (first, _) = self.resolve(uid)?;
        self.cue_at(first)
    }

    /// `span(start, end)`: khoảng khóa thời gian gồm các câu từ `start` đến `end` (bao gồm cả hai đầu).
    ///
    /// # Errors
    ///
    /// `ValueError` khi cue cuối nhỏ hơn cue đầu; `KeyError` như [`Self::resolve`].
    pub fn span(
        &self,
        start: &UtteranceRef,
        end: Option<&UtteranceRef>,
    ) -> Result<TimeAnchor, VislibError> {
        let (start_cue, start_end) = self.resolve(start)?;
        let end_cue = match end {
            None => start_end,
            Some(e) => self.resolve(e)?.1,
        };
        if end_cue < start_cue {
            let end_repr = end.map_or_else(|| "None".to_owned(), UtteranceRef::repr);
            return Err(VislibError::PyValueError(format!(
                "Invalid audio span: end ({end_repr} -> cue {end_cue}) < start ({} -> cue {start_cue})",
                start.repr()
            )));
        }
        let u_start = self.cue_at(start_cue)?;
        let u_end = self.cue_at(end_cue)?;
        let beats = self
            .by_cue
            .range(start_cue..=end_cue)
            .filter_map(|(_, &i)| self.utterances.get(i))
            .map(|c| round3(pos(c.start_s - u_start.start_s)))
            .collect();
        Ok(TimeAnchor {
            start_utterance: u_start.id.clone(), // CLONE_REASON: `TimeAnchor` sở hữu mã câu.
            end_utterance: u_end.id.clone(),     // CLONE_REASON: như trên.
            cue: start_cue,
            until_cue: end_cue,
            start_s: u_start.start_s,
            end_s: u_end.end_s,
            beats,
            resolved: self.resolved,
            triggers: PyDict::new(),
        })
    }

    /// `at(uid, offset_s)`: điểm neo ở đầu câu cộng `offset_s`.
    ///
    /// # Errors
    ///
    /// Như [`Self::resolve`].
    pub fn at(&self, uid: &UtteranceRef, offset_s: f64) -> Result<TimePoint, VislibError> {
        let u = self.utterance(uid)?;
        Ok(TimePoint {
            utterance_id: u.id.clone(), // CLONE_REASON: `TimePoint` sở hữu mã câu.
            cue: u.cue,
            abs_s: round3(pos(u.start_s + offset_s)),
            offset_s,
            word_id: None,
            word_text: None,
            resolved: self.resolved,
        })
    }

    /// `track(start, end)`: bộ theo dõi trên các câu từ `start` đến `end`.
    ///
    /// # Errors
    ///
    /// `ValueError` khi không có câu nào trong khoảng (như `VoiceoverTracker`); `KeyError` như [`Self::resolve`].
    pub fn track(
        &self,
        start: &UtteranceRef,
        end: Option<&UtteranceRef>,
    ) -> Result<VoiceoverTracker, VislibError> {
        let (start_cue, start_end) = self.resolve(start)?;
        let end_cue = match end {
            None => start_end,
            Some(e) => self.resolve(e)?.1,
        };
        let uts: Vec<Utterance> = if start_cue > end_cue {
            Vec::new()
        } else {
            self.by_cue
                .range(start_cue..=end_cue)
                .filter_map(|(_, &i)| self.utterances.get(i))
                .cloned() // CLONE_REASON: `VoiceoverTracker` sở hữu danh sách câu, như `list(...)` của Python.
                .collect()
        };
        VoiceoverTracker::new(uts, self.resolved)
    }

    /// `word(uid, word_ref)`: điểm neo vào một từ, mora hoặc cụm chữ trong câu `uid`.
    ///
    /// # Errors
    ///
    /// Như [`Self::resolve`]; `Unsupported` cho chữ số ngoài ASCII trong mã.
    pub fn word(&self, uid: &UtteranceRef, word_ref: &WordRef) -> Result<TimePoint, VislibError> {
        let u = self.utterance(uid)?;
        let owned: Vec<WordTiming>;
        let words: &[WordTiming] = if u.words.is_empty() {
            owned = interpolate_words(u);
            &owned
        } else {
            &u.words
        };
        match word_ref {
            WordRef::Index(i) => {
                let picked = usize::try_from(*i).ok().and_then(|i| words.get(i));
                match picked {
                    Some(w) => Ok(self.word_point(u, w, self.resolved && !w.interpolated)),
                    None => self.at(uid, 0.0),
                }
            }
            WordRef::Text(raw) => {
                let ref_str = py_strip(raw);
                if let Some(caps) = MORA_REF.captures(ref_str) {
                    if !u.moras.is_empty() {
                        if let Some(mr) = one_based(&caps[1])?.and_then(|i| u.moras.get(i)) {
                            return Ok(self.word_point(u, mr, self.resolved));
                        }
                    }
                }
                if let Some(caps) = WORD_REF.captures(ref_str) {
                    if let Some(w) = one_based(&caps[1])?.and_then(|i| words.get(i)) {
                        return Ok(self.word_point(u, w, self.resolved && !w.interpolated));
                    }
                }
                // Python: `self.track(u.cue).point_at_text(ref_str)`, tra cứu chuỗi qua tham chiếu cue.
                Ok(self
                    .track(&UtteranceRef::Cue(u.cue), None)?
                    .point_at_text(ref_str, 0.0))
            }
        }
    }

    fn word_point(&self, u: &Utterance, w: &WordTiming, resolved: bool) -> TimePoint {
        TimePoint {
            utterance_id: u.id.clone(), // CLONE_REASON: `TimePoint` sở hữu mã câu.
            cue: u.cue,
            abs_s: w.start_s,
            offset_s: 0.0,
            word_id: Some(w.id.clone()), // CLONE_REASON: `TimePoint` sở hữu mã từ.
            word_text: Some(w.text.clone()), // CLONE_REASON: `TimePoint` sở hữu chữ.
            resolved,
        }
    }

    /// `to_dict()` (không ghi file).
    pub fn to_dict(&self) -> PyDict {
        let mut d = PyDict::new();
        d.insert("version", PyValue::Int(1));
        d.insert("lesson", PyValue::Str(self.lesson.clone())); // CLONE_REASON: `PyDict` sở hữu giá trị.
        d.insert("engine", PyValue::Str(self.engine.clone())); // CLONE_REASON: như trên.
        d.insert("duration_s", PyValue::Float(self.duration_s));
        d.insert("body_offset_s", PyValue::Float(round3(self.body_offset_s)));
        d.insert("resolved", PyValue::Bool(self.resolved));
        d.insert(
            "utterances",
            PyValue::List(
                self.utterances
                    .iter()
                    .map(|u| PyValue::Dict(u.to_dict()))
                    .collect(),
            ),
        );
        d
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utt(id: &str, line: &str, cue: i64, start: f64, end: f64) -> Utterance {
        Utterance {
            id: id.into(),
            line_id: line.into(),
            cue,
            orig_cue: cue,
            role: "1".into(),
            start_s: start,
            end_s: end,
            text: "あいう".into(),
            vi: String::new(),
            words: vec![],
            moras: vec![],
        }
    }

    fn two() -> AudioManifest {
        AudioManifest::new(
            vec![
                utt("u01", "L001", 0, 0.0, 1.0),
                utt("u02", "L002", 1, 1.0, 2.5),
            ],
            ManifestOptions::default(),
        )
    }

    #[test]
    fn resolves_by_id_line_and_lowercase() {
        let m = two();
        let p = m
            .at(&UtteranceRef::from("L002"), 0.5)
            .expect("L002 có trong bảng");
        assert_eq!((p.utterance_id.as_str(), p.abs_s), ("u02", 1.5));
        assert!(m.at(&UtteranceRef::from("u02"), 0.0).is_ok());
        assert_eq!(m.resolve(&UtteranceRef::from("l001")).ok(), Some((0, 0)));
    }

    #[test]
    fn reversed_span_is_value_error_with_python_message() {
        let m = two();
        let err = m
            .span(&UtteranceRef::Cue(1), Some(&UtteranceRef::Cue(0)))
            .err()
            .map(|e| e.to_string());
        assert_eq!(
            err.as_deref(),
            Some("Invalid audio span: end (0 -> cue 0) < start (1 -> cue 1)")
        );
    }

    #[test]
    fn by_old_maps_to_first_and_last_new_cue() {
        let m = AudioManifest::new(
            vec![
                utt("u01", "L001", 0, 0.0, 1.0),
                utt("u02", "L002", 1, 1.0, 2.0),
            ],
            ManifestOptions {
                by_old: vec![(5, vec![0, 1])],
                ..ManifestOptions::default()
            },
        );
        assert_eq!(m.resolve(&UtteranceRef::Cue(5)).ok(), Some((0, 1)));
    }

    #[test]
    fn word_index_out_of_range_falls_back_to_utterance_start() {
        let m = two();
        let p = m
            .word(&UtteranceRef::from("u01"), &WordRef::Index(9))
            .expect("rơi về at()");
        assert_eq!((p.word_id, p.abs_s), (None, 0.0));
    }

    #[test]
    fn non_ascii_digit_in_uid_is_unsupported() {
        let m = two();
        let err = m.resolve(&UtteranceRef::from("u٠1")).err();
        assert!(matches!(err, Some(VislibError::Unsupported { .. })));
    }
}
