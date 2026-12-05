//! Các constructor của [`AudioManifest`] (`timelock.py`): từ JSON `/audio_query`, từ kịch bản trước TTS, và
//! đọc file (`from_audio_manifest`, `from_timeline`, `from_project`, `from_lesson_dir`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::error::VislibError;
use crate::py::{py_float, py_str, PyValue};

use super::{
    attach_words, audio_query_duration, dict_get, dict_get_truthy, float_get, float_or,
    items_or_empty, mora_timings_from_audio_query, moras_from_audio_query, plain_text, pos,
    py_count, py_max, py_min, round3, str_get, AudioManifest, ManifestOptions, Utterance,
    WordTiming,
};

/// Tham số thời gian của `from_audio_queries` (mặc định của Python: 0.4, 0.8, 0.0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct QueryTiming {
    /// Khoảng nghỉ giữa hai câu cùng vai.
    pub same_speaker_gap_s: f64,
    /// Khoảng nghỉ khi đổi vai.
    pub turn_gap_s: f64,
    /// Thời điểm bắt đầu câu đầu.
    pub initial_offset_s: f64,
}

impl Default for QueryTiming {
    fn default() -> Self {
        Self {
            same_speaker_gap_s: 0.4,
            turn_gap_s: 0.8,
            initial_offset_s: 0.0,
        }
    }
}

/// `_orig_cue_map`: cue mới -> cue gốc; khóa trùng thì giá trị sau ghi đè, như dict Python.
fn orig_cue_map(by_old: &[(i64, Vec<i64>)]) -> HashMap<i64, i64> {
    let mut out = HashMap::new();
    for (orig, news) in by_old {
        for n in news {
            out.insert(*n, *orig);
        }
    }
    out
}

/// `int(x)` của Python cho các giá trị JSON.
fn py_int(value: &PyValue) -> Result<i64, VislibError> {
    match value {
        PyValue::Int(i) => Ok(*i),
        PyValue::Bool(b) => Ok(i64::from(*b)),
        PyValue::Float(f) if f.is_finite() => Ok(f.trunc() as i64),
        PyValue::Str(s) => s.trim().parse::<i64>().map_err(|_| {
            VislibError::PyValueError(format!(
                "invalid literal for int() with base 10: {}",
                crate::py::py_repr_str(s)
            ))
        }),
        other => Err(VislibError::type_error(format!(
            "int() argument must be a string, a bytes-like object or a real number, not '{}'",
            other.type_name()
        ))),
    }
}

/// `lines[idx] if lines and idx < len(lines) else {}`.
fn line_at(lines: Option<&[PyValue]>, idx: usize) -> Option<&PyValue> {
    lines.and_then(|l| l.get(idx))
}

/// `str(ln.get(key, default))` với `ln` có thể là `{}` (khi `None`).
fn ln_str(ln: Option<&PyValue>, key: &str, default: &str) -> Result<String, VislibError> {
    match ln {
        None => Ok(default.to_owned()),
        Some(v) => str_get(v, key, default),
    }
}

/// `ln.get(key)` với `ln` có thể là `{}`.
fn ln_value<'a>(ln: Option<&'a PyValue>, key: &str) -> Result<Option<&'a PyValue>, VislibError> {
    match ln {
        None => Ok(None),
        Some(v) => dict_get(v, key),
    }
}

/// `str(a or b or "")` với `a`, `b` là giá trị tùy chọn.
fn str_or_chain(a: Option<&PyValue>, b: Option<&PyValue>) -> String {
    match (a.filter(|v| v.truthy()), b.filter(|v| v.truthy())) {
        (Some(v), _) | (None, Some(v)) => py_str(v).into_owned(),
        (None, None) => String::new(),
    }
}

/// Đọc JSON như `json.loads(p.read_text(encoding="utf-8-sig"))`.
fn read_json(path: &Path) -> Result<PyValue, VislibError> {
    let bytes = std::fs::read(path).map_err(|source| VislibError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let text = String::from_utf8_lossy(&bytes);
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    PyValue::from_json_str(text).map_err(|e| VislibError::PyValueError(e.to_string()))
}

/// Tên file không kèm đuôi cuối (`Path.stem`).
fn stem_of(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `words_path and Path(words_path).exists()`: nạp từ Whisper vào các câu.
fn attach_words_file(
    utterances: &mut [Utterance],
    words_path: Option<&Path>,
) -> Result<(), VislibError> {
    if let Some(wp) = words_path.filter(|p| p.exists()) {
        let data = read_json(wp)?;
        let words = items_or_empty(Some(&data))?;
        attach_words(utterances, &words)?;
    }
    Ok(())
}

impl AudioManifest {
    /// `from_audio_manifest(path, by_old=...)`: đọc `<name>.audio_manifest.json`.
    ///
    /// # Errors
    ///
    /// `IO`/`ValueError` khi file không đọc hoặc không phải JSON; `TypeError`/`AttributeError` khi cấu trúc sai.
    pub fn from_audio_manifest(
        path: &Path,
        by_old: &[(i64, Vec<i64>)],
    ) -> Result<Self, VislibError> {
        let data = read_json(path)?;
        let orig = orig_cue_map(by_old);
        let mut utterances = Vec::new();
        for (idx, raw) in items_or_empty(dict_get_truthy(&data, "utterances")?)?
            .iter()
            .enumerate()
        {
            let cue = match dict_get(raw, "cue")? {
                Some(v) => py_int(v)?,
                None => idx as i64,
            };
            let uid = match dict_get_truthy(raw, "id")? {
                Some(v) => py_str(v).into_owned(),
                None => format!("u{:02}", cue + 1),
            };
            let line_id = match dict_get_truthy(raw, "line_id")? {
                Some(v) => py_str(v).into_owned(),
                None => format!("L{:03}", cue + 1),
            };
            let mut words = Vec::new();
            for (wi, w) in items_or_empty(dict_get_truthy(raw, "words")?)?
                .iter()
                .enumerate()
            {
                let id = match dict_get_truthy(w, "id")? {
                    Some(v) => py_str(v).into_owned(),
                    None => format!("w{:02}", wi + 1),
                };
                let start_v = dict_get(w, "start_s")?.or(dict_get(w, "start")?);
                let end_v = dict_get(w, "end_s")?.or(dict_get(w, "end")?);
                words.push(WordTiming {
                    id,
                    text: str_get(w, "text", "")?,
                    start_s: match start_v {
                        Some(v) => py_float(v)?,
                        None => 0.0,
                    },
                    end_s: match end_v {
                        Some(v) => py_float(v)?,
                        None => 0.0,
                    },
                    interpolated: dict_get(w, "interpolated")?.is_some_and(PyValue::truthy),
                });
            }
            let orig_cue = match dict_get(raw, "orig_cue")? {
                Some(v) => py_int(v)?,
                None => orig.get(&cue).copied().unwrap_or(cue),
            };
            utterances.push(Utterance {
                id: uid,
                line_id,
                cue,
                orig_cue,
                role: str_get(raw, "role", "1")?,
                start_s: float_get(raw, "start_s", 0.0)?,
                end_s: float_get(raw, "end_s", 0.0)?,
                text: str_get(raw, "text", "")?,
                vi: str_get(raw, "vi", "")?,
                words,
                moras: Vec::new(),
            });
        }
        let duration_s = match dict_get(&data, "duration_s")? {
            Some(v) if !v.is_none() => Some(py_float(v)?),
            _ => None,
        };
        let stem = stem_of(path);
        Ok(Self::new(
            utterances,
            ManifestOptions {
                lesson: str_get(&data, "lesson", &stem)?,
                engine: str_get(&data, "engine", "aivis")?,
                duration_s,
                body_offset_s: float_get(&data, "body_offset_s", 0.0)?,
                resolved: dict_get(&data, "resolved")?.is_none_or(PyValue::truthy),
                source_path: Some(path.to_string_lossy().into_owned()),
                by_old: by_old.to_vec(), // CLONE_REASON: manifest sở hữu bảng ánh xạ, như `by_old` lưu trong Python.
            },
        ))
    }

    /// `from_timeline(timeline_path, lines=..., by_old=..., words_path=..., lesson=...)`.
    ///
    /// # Errors
    ///
    /// Như [`Self::from_audio_manifest`].
    pub fn from_timeline(
        path: &Path,
        lines: Option<&[PyValue]>,
        by_old: &[(i64, Vec<i64>)],
        words_path: Option<&Path>,
        lesson: &str,
    ) -> Result<Self, VislibError> {
        let data = read_json(path)?;
        let orig = orig_cue_map(by_old);
        let mut utterances = Vec::new();
        for (idx, it) in items_or_empty(dict_get_truthy(&data, "items")?)?
            .iter()
            .enumerate()
        {
            let line_id = match dict_get_truthy(it, "id")? {
                Some(v) => py_str(v).into_owned(),
                None => format!("L{:03}", idx + 1),
            };
            let ln = line_at(lines, idx);
            utterances.push(Utterance {
                id: format!("u{:02}", idx + 1),
                line_id,
                cue: idx as i64,
                orig_cue: orig.get(&(idx as i64)).copied().unwrap_or(idx as i64),
                role: str_get(it, "role", "1")?,
                start_s: round3(float_get(it, "start_ms", 0.0)? / 1000.0),
                end_s: round3(float_get(it, "end_ms", 0.0)? / 1000.0),
                text: ln_str(ln, "text", "")?,
                vi: ln_str(ln, "vi", "")?,
                words: Vec::new(),
                moras: Vec::new(),
            });
        }
        attach_words_file(&mut utterances, words_path)?;
        // Sidecar `<stem>.audio_queries.json` cùng thư mục: nếu có thì gắn mốc mora chính xác.
        let aq_name = format!(
            "{}.audio_queries.json",
            stem_of(path).replace(".timeline", "")
        );
        let aq_cand = path.parent().unwrap_or_else(|| Path::new("")).join(aq_name);
        if aq_cand.exists() {
            let attach = |utterances: &mut Vec<Utterance>| -> Result<(), VislibError> {
                let aq_list = read_json(&aq_cand)?;
                if let PyValue::List(list) = &aq_list {
                    for (u, aq) in utterances.iter_mut().zip(list.iter()) {
                        if matches!(aq, PyValue::Dict(_))
                            && dict_get_truthy(aq, "accent_phrases")?.is_some()
                        {
                            u.words = moras_from_audio_query(aq, u.start_s)?;
                            u.moras = mora_timings_from_audio_query(aq, u.start_s)?;
                        }
                    }
                }
                Ok(())
            };
            match attach(&mut utterances) {
                Ok(()) => {}
                // Python bắt `OSError` và `ValueError` (JSON hỏng) rồi bỏ qua sidecar.
                Err(e)
                    if matches!(e, VislibError::Io { .. })
                        || e.py_exception_type() == Some("ValueError") => {}
                Err(e) => return Err(e),
            }
        }
        let duration_s = match dict_get(&data, "duration_ms")? {
            Some(v) if !v.is_none() => Some(round3(py_float(v)? / 1000.0)),
            _ => None,
        };
        let name = if lesson.is_empty() {
            stem_of(path).replace(".timeline", "")
        } else {
            lesson.to_owned()
        };
        Ok(Self::new(
            utterances,
            ManifestOptions {
                lesson: name,
                engine: "aivis".to_owned(),
                duration_s,
                body_offset_s: 0.0,
                resolved: true,
                source_path: Some(path.to_string_lossy().into_owned()),
                by_old: by_old.to_vec(), // CLONE_REASON: như trên.
            },
        ))
    }

    /// `from_audio_queries`: dựng manifest chính xác từ các JSON `/audio_query` (trong bộ nhớ).
    ///
    /// # Errors
    ///
    /// Như [`audio_query_duration`] và các hàm mora.
    pub fn from_audio_queries(
        queries: &[PyValue],
        lines: Option<&[PyValue]>,
        by_old: &[(i64, Vec<i64>)],
        timing: QueryTiming,
        lesson: &str,
    ) -> Result<Self, VislibError> {
        let orig = orig_cue_map(by_old);
        let mut utterances = Vec::new();
        let mut cursor = timing.initial_offset_s;
        let mut prev_role: Option<String> = None;
        for (idx, aq) in queries.iter().enumerate() {
            let ln = line_at(lines, idx);
            let role = ln_str(ln, "role", "1")?;
            if let Some(prev) = &prev_role {
                cursor += if role == *prev {
                    timing.same_speaker_gap_s
                } else {
                    timing.turn_gap_s
                };
            }
            let dur = audio_query_duration(aq)?;
            let start_s = round3(cursor);
            let end_s = round3(cursor + dur);
            let cue = idx as i64;
            utterances.push(Utterance {
                id: format!("u{:02}", idx + 1),
                line_id: format!("L{:03}", idx + 1),
                cue,
                orig_cue: orig.get(&cue).copied().unwrap_or(cue),
                role: role.clone(), // CLONE_REASON: `prev_role` giữ bản riêng cho vòng sau.
                start_s,
                end_s,
                text: ln_str(ln, "text", "")?,
                vi: ln_str(ln, "vi", "")?,
                words: moras_from_audio_query(aq, start_s)?,
                moras: mora_timings_from_audio_query(aq, start_s)?,
            });
            cursor = end_s;
            prev_role = Some(role);
        }
        Ok(Self::new(
            utterances,
            ManifestOptions {
                lesson: lesson.to_owned(),
                engine: "aivis".to_owned(),
                duration_s: Some(round3(cursor)),
                body_offset_s: 0.0,
                resolved: true,
                source_path: None,
                by_old: by_old.to_vec(), // CLONE_REASON: manifest sở hữu bảng ánh xạ.
            },
        ))
    }

    /// `from_project(project_path, lines=..., by_old=..., words_path=...)`: đọc `<name>.project.json`.
    ///
    /// # Errors
    ///
    /// Như [`Self::from_audio_manifest`].
    pub fn from_project(
        path: &Path,
        lines: Option<&[PyValue]>,
        by_old: &[(i64, Vec<i64>)],
        words_path: Option<&Path>,
    ) -> Result<Self, VislibError> {
        let data = read_json(path)?;
        let audio = items_or_empty(dict_get_truthy(&data, "audio")?)?;
        let mut clips: Vec<&PyValue> = Vec::new();
        for a in audio.iter() {
            if dict_get_truthy(a, "duration")?.is_some() {
                clips.push(a);
            }
        }
        let (body_offset, body_dur) = if clips.is_empty() {
            let subs = items_or_empty(dict_get_truthy(&data, "subtitles")?)?;
            let mut starts = Vec::new();
            let mut ends = Vec::new();
            for c in subs.iter() {
                starts.push(float_get(c, "start", 0.0)?);
                ends.push(float_get(c, "end", 0.0)?);
            }
            let body_offset = starts.iter().copied().reduce(py_min).unwrap_or(0.0);
            let max_end = ends.iter().copied().reduce(py_max).unwrap_or(0.0);
            (body_offset, max_end - body_offset)
        } else {
            let mut best: Option<(&PyValue, f64)> = None;
            for a in clips.iter().copied() {
                let key = float_or(dict_get_truthy(a, "duration")?, 0.0)?;
                // `max(..., key=...)` giữ phần tử đầu khi hòa.
                if best.is_none_or(|(_, k)| key > k) {
                    best = Some((a, key));
                }
            }
            match best {
                Some((body, dur)) => (float_or(dict_get_truthy(body, "start")?, 0.0)?, dur),
                None => (0.0, 0.0),
            }
        };
        let orig = orig_cue_map(by_old);
        let subs = items_or_empty(dict_get_truthy(&data, "subtitles")?)?;
        let mut utterances = Vec::new();
        for (idx, sub) in subs.iter().enumerate() {
            let s_rel = round3(pos(float_get(sub, "start", 0.0)? - body_offset));
            let e_rel = round3(py_max(s_rel, float_get(sub, "end", s_rel)? - body_offset));
            let ln = line_at(lines, idx);
            let ln_text = ln_value(ln, "text")?;
            let ln_vi = ln_value(ln, "vi")?;
            let cue = idx as i64;
            utterances.push(Utterance {
                id: format!("u{:02}", idx + 1),
                line_id: format!("L{:03}", idx + 1),
                cue,
                orig_cue: orig.get(&cue).copied().unwrap_or(cue),
                role: str_get(sub, "role", "1")?,
                start_s: s_rel,
                end_s: e_rel,
                text: str_or_chain(dict_get(sub, "text")?, ln_text),
                vi: str_or_chain(dict_get(sub, "translation")?, ln_vi),
                words: Vec::new(),
                moras: Vec::new(),
            });
        }
        attach_words_file(&mut utterances, words_path)?;
        let stem = stem_of(path).replace(".project", "");
        Ok(Self::new(
            utterances,
            ManifestOptions {
                lesson: stem,
                engine: "aivis".to_owned(),
                duration_s: if body_dur > 0.0 { Some(body_dur) } else { None },
                body_offset_s: body_offset,
                resolved: true,
                source_path: Some(path.to_string_lossy().into_owned()),
                by_old: by_old.to_vec(), // CLONE_REASON: như trên.
            },
        ))
    }

    /// `from_script_fallback(lines, by_old=..., lesson=...)`: ước lượng trước khi TTS chạy (`resolved = false`).
    ///
    /// # Errors
    ///
    /// `TypeError` khi `text` không phải chuỗi (regex của Python từ chối).
    pub fn from_script_fallback(
        lines: &[PyValue],
        by_old: &[(i64, Vec<i64>)],
        lesson: &str,
    ) -> Result<Self, VislibError> {
        let orig = orig_cue_map(by_old);
        let mut utterances = Vec::new();
        let mut cursor = 0.0_f64;
        for (idx, ln) in lines.iter().enumerate() {
            let text: String = match dict_get(ln, "text")? {
                None => String::new(),
                Some(PyValue::Str(s)) => s.clone(), // CLONE_REASON: `Utterance` sở hữu lời thoại.
                Some(other) => {
                    return Err(VislibError::type_error(format!(
                        "expected string or bytes-like object, got '{}'",
                        other.type_name()
                    )));
                }
            };
            let plain = plain_text(&text);
            let dur = round3(py_max(1.2, py_count(&plain) as f64 / 6.5));
            let cue = idx as i64;
            utterances.push(Utterance {
                id: format!("u{:02}", idx + 1),
                line_id: format!("L{:03}", idx + 1),
                cue,
                orig_cue: orig.get(&cue).copied().unwrap_or(cue),
                role: str_get(ln, "role", "1")?,
                start_s: round3(cursor),
                end_s: round3(cursor + dur),
                text,
                vi: str_get(ln, "vi", "")?,
                words: Vec::new(),
                moras: Vec::new(),
            });
            cursor += dur + 0.5;
        }
        Ok(Self::new(
            utterances,
            ManifestOptions {
                lesson: lesson.to_owned(),
                engine: "aivis".to_owned(),
                duration_s: Some(round3(cursor)),
                body_offset_s: 0.0,
                resolved: false,
                source_path: None,
                by_old: by_old.to_vec(), // CLONE_REASON: như trên.
            },
        ))
    }

    /// `from_lesson_dir(lesson_dir, name, lines=..., by_old=...)`: thử lần lượt các nguồn như Python.
    ///
    /// # Errors
    ///
    /// Như các constructor được gọi.
    pub fn from_lesson_dir(
        dir: &Path,
        name: &str,
        lines: Option<&[PyValue]>,
        by_old: &[(i64, Vec<i64>)],
    ) -> Result<Self, VislibError> {
        let words_cand = dir.join(format!("{name}.words.json"));
        let words_path = words_cand.exists().then_some(words_cand);
        for cand in [
            dir.join(format!("{name}.audio_manifest.json")),
            dir.join("audio_manifest.json"),
        ] {
            if cand.exists() {
                return Self::from_audio_manifest(&cand, by_old);
            }
        }
        let mut timeline_cands: Vec<PathBuf> = vec![
            dir.join(format!("{name}.timeline.json")),
            dir.join("textts").join(format!("{name}.timeline.json")),
        ];
        let tts_json = dir.join(format!("{name}.tts.json"));
        if tts_json.exists() {
            // Python bắt OSError/ValueError khi đọc `<name>.tts.json`; lỗi khác (cấu trúc) thì nổi lên.
            match read_json(&tts_json) {
                Ok(tts_data) => {
                    if let Some(tl) = dict_get_truthy(&tts_data, "timeline")? {
                        timeline_cands.push(PathBuf::from(py_str(tl).into_owned()));
                    }
                }
                Err(e)
                    if matches!(e, VislibError::Io { .. })
                        || e.py_exception_type() == Some("ValueError") => {}
                Err(e) => return Err(e),
            }
        }
        for cand in timeline_cands {
            if cand.exists() {
                return Self::from_timeline(&cand, lines, by_old, words_path.as_deref(), name);
            }
        }
        let proj = dir.join(format!("{name}.project.json"));
        if proj.exists() {
            return Self::from_project(&proj, lines, by_old, words_path.as_deref());
        }
        Self::from_script_fallback(lines.unwrap_or(&[]), by_old, name)
    }
}

/// `build_audio_manifest_from_timeline`: dựng từ `timeline.json`, và ghi `out_path` nếu có.
///
/// # Errors
///
/// Như [`AudioManifest::from_timeline`] và [`AudioManifest::save`].
pub fn build_audio_manifest_from_timeline(
    timeline_path: &Path,
    script_lines: Option<&[PyValue]>,
    name: &str,
    words_path: Option<&Path>,
    out_path: Option<&Path>,
) -> Result<AudioManifest, VislibError> {
    let manifest =
        AudioManifest::from_timeline(timeline_path, script_lines, &[], words_path, name)?;
    if let Some(out) = out_path {
        manifest.save(out)?;
    }
    Ok(manifest)
}
