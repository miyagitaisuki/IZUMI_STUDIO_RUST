//! [`VoiceoverTracker`]: tra thời điểm của bookmark và của cụm chữ trong một đoạn thoại (`timelock.py`).

use std::collections::BTreeMap;

use crate::error::VislibError;
use crate::py::py_repr_str;
use crate::timepoint::TimePoint;

use super::interp::TimeInterpolator;
use super::text::{plain_text, reading_text, strip_bookmarks, to_katakana};
use super::{pos, round3, Utterance, WordTiming};

/// Đếm chữ đầu của `find` của Python: đổi chỉ số byte của Rust thành chỉ số code point.
fn char_index(haystack: &str, byte_idx: usize) -> usize {
    haystack[..byte_idx].chars().count()
}

/// `s.find(needle)` theo code point; `-1` (trả `None`) khi không thấy.
fn find_chars(haystack: &str, needle: &str) -> Option<usize> {
    haystack.find(needle).map(|b| char_index(haystack, b))
}

/// Theo dõi thời gian của một đoạn gồm một hoặc nhiều câu.
#[derive(Debug, Clone)]
pub struct VoiceoverTracker {
    utterances: Vec<Utterance>,
    resolved: bool,
    start_t: f64,
    /// Thời lượng đoạn (giây, đã làm tròn).
    pub duration: f64,
    /// Thời điểm (giây) của từng bookmark, theo tên.
    pub bookmark_times: BTreeMap<String, f64>,
    bookmark_cues: BTreeMap<String, (String, i64)>,
    interpolators: BTreeMap<i64, TimeInterpolator>,
}

impl VoiceoverTracker {
    /// `VoiceoverTracker(utterances, resolved=...)`.
    ///
    /// # Errors
    ///
    /// [`VislibError::PyValueError`] khi danh sách rỗng (đúng thông điệp Python).
    pub fn new(utterances: Vec<Utterance>, resolved: bool) -> Result<Self, VislibError> {
        let (Some(first), Some(last)) = (utterances.first(), utterances.last()) else {
            return Err(VislibError::PyValueError(
                "VoiceoverTracker requires at least one utterance".to_owned(),
            ));
        };
        let start_t = first.start_s;
        let duration = round3(pos(last.end_s - start_t));
        let mut tracker = Self {
            utterances,
            resolved,
            start_t,
            duration,
            bookmark_times: BTreeMap::new(),
            bookmark_cues: BTreeMap::new(),
            interpolators: BTreeMap::new(),
        };
        tracker.process_bookmarks();
        Ok(tracker)
    }

    fn process_bookmarks(&mut self) {
        for u in &self.utterances {
            let stripped = strip_bookmarks(&u.text);
            let use_mora = !u.moras.is_empty();
            let boundaries: &[WordTiming] = if use_mora { &u.moras } else { &u.words };
            let plain_interp = TimeInterpolator::from_boundaries(
                &stripped.text,
                boundaries,
                u.start_s,
                u.end_s,
                false,
            );
            let mora_interp = if use_mora {
                TimeInterpolator::from_boundaries(
                    &stripped.text,
                    &u.moras,
                    u.start_s,
                    u.end_s,
                    true,
                )
            } else {
                plain_interp.clone() // CLONE_REASON: bảng mốc dùng chung hai đường tính; bản thứ hai chỉ là alias của Python.
            };
            self.interpolators.insert(u.cue, plain_interp.clone()); // CLONE_REASON: `_interpolators[cue]` giữ bản riêng để tra cứu cụm chữ.
            for (name, p_off) in &stripped.plain_marks {
                let time = if use_mora {
                    let r_off = stripped
                        .reading_marks
                        .iter()
                        .find(|(k, _)| k == name)
                        .map_or(*p_off, |(_, v)| *v);
                    mora_interp.interpolate(r_off as f64)
                } else {
                    plain_interp.interpolate(*p_off as f64)
                };
                self.bookmark_times.insert(name.clone(), time); // CLONE_REASON: khóa `BTreeMap` sở hữu chuỗi tên.
                self.bookmark_cues
                    .insert(name.clone(), (u.id.clone(), u.cue)); // CLONE_REASON: như trên, sở hữu mã câu.
            }
        }
    }

    /// `time_of_bookmark(mark)`: giây tuyệt đối của bookmark.
    ///
    /// # Errors
    ///
    /// [`VislibError::PyKeyError`] (`KeyError`) khi không có bookmark, thông điệp giữ `repr` như Python.
    pub fn time_of_bookmark(&self, mark: &str) -> Result<f64, VislibError> {
        match self.bookmark_times.get(mark) {
            Some(t) => Ok(*t),
            None => {
                let available: Vec<String> =
                    self.bookmark_times.keys().map(|k| py_repr_str(k)).collect();
                let msg = format!(
                    "Bookmark {} not found in tracked utterances (available: [{}])",
                    py_repr_str(mark),
                    available.join(", ")
                );
                Err(VislibError::PyKeyError(py_repr_str(&msg)))
            }
        }
    }

    /// `time_until_bookmark(mark, from_s)`.
    ///
    /// # Errors
    ///
    /// Như [`VislibError::PyKeyError`] của [`Self::time_of_bookmark`].
    pub fn time_until_bookmark(&self, mark: &str, from_s: f64) -> Result<f64, VislibError> {
        let target = self.time_of_bookmark(mark)?;
        Ok(round3(pos(target - (self.start_t + from_s))))
    }

    /// `get_remaining_duration(elapsed_s, buff)`.
    pub fn get_remaining_duration(&self, elapsed_s: f64, buff: f64) -> f64 {
        round3(pos(self.duration - elapsed_s + buff))
    }

    /// `point_at_bookmark(mark, offset_s)`.
    ///
    /// # Errors
    ///
    /// Như [`Self::time_of_bookmark`].
    pub fn point_at_bookmark(&self, mark: &str, offset_s: f64) -> Result<TimePoint, VislibError> {
        let abs_s = round3(pos(self.time_of_bookmark(mark)? + offset_s));
        let (uid, cue) = self
            .bookmark_cues
            .get(mark)
            .cloned()
            .unwrap_or_else(|| (String::new(), 0)); // CLONE_REASON: mốc đã tồn tại (kiểm ở trên), chỉ sao chuỗi mã câu.
        Ok(TimePoint {
            utterance_id: uid,
            cue,
            abs_s,
            offset_s,
            word_id: Some(format!("bm:{mark}")),
            word_text: Some(mark.to_owned()),
            resolved: self.resolved,
        })
    }

    /// `point_at_text(substring, offset_s)`: tìm cụm chữ bằng mora (chính xác) rồi nội suy theo chữ bề mặt.
    pub fn point_at_text(&self, substring: &str, offset_s: f64) -> TimePoint {
        let needle_plain = plain_text(substring);
        let needle_kata = to_katakana(&reading_text(substring));
        for u in &self.utterances {
            if !u.moras.is_empty() && !needle_kata.is_empty() {
                let joined: String = u.moras.iter().map(|m| m.text.as_str()).collect();
                if let Some(m_pos) = find_chars(&joined, &needle_kata) {
                    let mut acc = 0usize;
                    for m in &u.moras {
                        let len = super::py_count(&m.text);
                        if acc + len > m_pos {
                            let word_text = if needle_plain.is_empty() {
                                needle_kata.clone() // CLONE_REASON: `needle_plain or needle_kata` của Python trả chuỗi mới.
                            } else {
                                needle_plain.clone() // CLONE_REASON: như trên.
                            };
                            return TimePoint {
                                utterance_id: u.id.clone(), // CLONE_REASON: `TimePoint` sở hữu mã câu.
                                cue: u.cue,
                                abs_s: round3(pos(m.start_s + offset_s)),
                                offset_s,
                                word_id: Some(m.id.clone()), // CLONE_REASON: như trên.
                                word_text: Some(word_text),
                                resolved: self.resolved,
                            };
                        }
                        acc += len;
                    }
                }
            }
            let plain_u = plain_text(&u.text);
            let found = if needle_plain.is_empty() {
                None
            } else {
                find_chars(&plain_u, &needle_plain)
            };
            if let Some(p) = found {
                let interp = self.interpolators.get(&u.cue);
                let base = interp.map_or(0.0, |it| it.interpolate(p as f64));
                return TimePoint {
                    utterance_id: u.id.clone(), // CLONE_REASON: `TimePoint` sở hữu mã câu.
                    cue: u.cue,
                    abs_s: round3(pos(base + offset_s)),
                    offset_s,
                    word_id: None,
                    word_text: Some(needle_plain.clone()), // CLONE_REASON: `TimePoint` sở hữu chữ tìm được.
                    resolved: self.resolved && (!u.moras.is_empty() || !u.words.is_empty()),
                };
            }
        }
        let u0 = &self.utterances[0];
        TimePoint {
            utterance_id: u0.id.clone(), // CLONE_REASON: `TimePoint` sở hữu mã câu.
            cue: u0.cue,
            abs_s: u0.start_s,
            offset_s: 0.0,
            word_id: None,
            word_text: None,
            resolved: false,
        }
    }

    /// Danh sách câu của đoạn (chỉ đọc).
    pub fn utterances(&self) -> &[Utterance] {
        &self.utterances
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::{py_repr, PyValue};

    fn utt(id: &str, cue: i64, start: f64, end: f64, text: &str) -> Utterance {
        Utterance {
            id: id.into(),
            line_id: "L001".into(),
            cue,
            orig_cue: cue,
            role: "1".into(),
            start_s: start,
            end_s: end,
            text: text.into(),
            vi: String::new(),
            words: vec![],
            moras: vec![],
        }
    }

    #[test]
    fn empty_tracker_raises_value_error() {
        let err = VoiceoverTracker::new(vec![], true).err();
        assert_eq!(err.and_then(|e| e.py_exception_type()), Some("ValueError"));
    }

    #[test]
    fn missing_bookmark_message_is_repr_of_python_message() {
        let t = VoiceoverTracker::new(vec![utt("u01", 0, 0.0, 1.0, "<bookmark mark='a'/>x")], true)
            .expect("một câu là đủ");
        let err = t.time_of_bookmark("b").err().map(|e| e.to_string());
        assert_eq!(
            err.as_deref(),
            Some("\"Bookmark 'b' not found in tracked utterances (available: ['a'])\"")
        );
    }

    #[test]
    fn point_at_text_falls_back_to_first_utterance_unresolved() {
        let t = VoiceoverTracker::new(vec![utt("u01", 0, 2.0, 3.0, "abc")], true).expect("một câu");
        let p = t.point_at_text("zzz", 0.0);
        assert_eq!(
            (p.utterance_id.as_str(), p.resolved, p.abs_s),
            ("u01", false, 2.0)
        );
        assert_eq!(py_repr(&PyValue::Int(p.cue)), "0");
    }
}
