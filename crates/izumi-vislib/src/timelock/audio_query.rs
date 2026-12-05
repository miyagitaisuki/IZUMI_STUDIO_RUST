//! Thời lượng và mốc mora từ JSON `/audio_query` của AivisSpeech (`timelock.py`).
//!
//! Thứ tự phép cộng và phép chia khớp Python từng bước (f64 không kết hợp được), nên đừng gộp vòng lặp.

use crate::error::VislibError;
use crate::py::{py_str, PyValue};

use super::{dict_get, dict_get_truthy, float_or, items, items_or_empty, round3, WordTiming};

/// `speed = float(aq.get("speedScale") or 1.0)`; giá trị `<= 0` đổi thành `1.0`.
fn speed_of(aq: &PyValue) -> Result<f64, VislibError> {
    let speed = float_or(dict_get_truthy(aq, "speedScale")?, 1.0)?;
    Ok(if speed <= 0.0 { 1.0 } else { speed })
}

/// `float(d.get(key) or 0.0)` trên một mora hoặc pause.
fn length_of(d: &PyValue, key: &str) -> Result<f64, VislibError> {
    float_or(dict_get_truthy(d, key)?, 0.0)
}

/// `pause_mora` khi nó là dict (Python `isinstance(pause, dict)`), ngược lại `None`.
fn pause_of(ap: &PyValue) -> Result<Option<&PyValue>, VislibError> {
    Ok(dict_get(ap, "pause_mora")?.filter(|p| matches!(p, PyValue::Dict(_))))
}

/// `audio_query_duration`: tổng thời lượng câu (giây), đã làm tròn 3 chữ số.
///
/// # Errors
///
/// `TypeError`/`AttributeError` đúng như Python khi cấu trúc JSON sai (không phải dict, không ép được số).
pub fn audio_query_duration(aq: &PyValue) -> Result<f64, VislibError> {
    let speed = speed_of(aq)?;
    let mut total = float_or(dict_get_truthy(aq, "prePhonemeLength")?, 0.0)?;
    for ap in items_or_empty(dict_get(aq, "accent_phrases")?)?.iter() {
        for m in items_or_empty(dict_get(ap, "moras")?)?.iter() {
            total += length_of(m, "consonant_length")? + length_of(m, "vowel_length")?;
        }
        if let Some(pause) = pause_of(ap)? {
            total += length_of(pause, "consonant_length")? + length_of(pause, "vowel_length")?;
        }
    }
    total += float_or(dict_get_truthy(aq, "postPhonemeLength")?, 0.0)?;
    Ok(round3(total / speed))
}

/// `str(m.get("text", ""))`.
fn mora_text(m: &PyValue) -> Result<String, VislibError> {
    Ok(match dict_get(m, "text")? {
        Some(x) => py_str(x).into_owned(),
        None => String::new(),
    })
}

/// `mora_timings_from_audio_query`: một mốc cho từng mora, đếm thứ tự liên tục qua các cụm.
///
/// # Errors
///
/// Như [`audio_query_duration`].
pub fn mora_timings_from_audio_query(
    aq: &PyValue,
    utterance_start_s: f64,
) -> Result<Vec<WordTiming>, VislibError> {
    let speed = speed_of(aq)?;
    let mut cursor =
        utterance_start_s + float_or(dict_get_truthy(aq, "prePhonemeLength")?, 0.0)? / speed;
    let mut out = Vec::new();
    let mut idx = 0usize;
    for ap in items_or_empty(dict_get(aq, "accent_phrases")?)?.iter() {
        for m in items_or_empty(dict_get(ap, "moras")?)?.iter() {
            idx += 1;
            let m_start = cursor;
            let dur = (length_of(m, "consonant_length")? + length_of(m, "vowel_length")?) / speed;
            cursor += dur;
            out.push(WordTiming {
                id: format!("m{idx:03}"),
                text: mora_text(m)?,
                start_s: round3(m_start),
                end_s: round3(cursor),
                interpolated: false,
            });
        }
        if let Some(pause) = pause_of(ap)? {
            cursor +=
                (length_of(pause, "consonant_length")? + length_of(pause, "vowel_length")?) / speed;
        }
    }
    Ok(out)
}

/// `moras_from_audio_query`: một mốc cho mỗi cụm nhấn (`AccentPhrase`); cụm rỗng bị bỏ qua cả pause của nó.
///
/// # Errors
///
/// Như [`audio_query_duration`].
pub fn moras_from_audio_query(
    aq: &PyValue,
    utterance_start_s: f64,
) -> Result<Vec<WordTiming>, VislibError> {
    let speed = speed_of(aq)?;
    let mut cursor =
        utterance_start_s + float_or(dict_get_truthy(aq, "prePhonemeLength")?, 0.0)? / speed;
    let mut out = Vec::new();
    let phrases = items_or_empty(dict_get(aq, "accent_phrases")?)?;
    for (ap_idx, ap) in phrases.iter().enumerate() {
        let moras = match dict_get_truthy(ap, "moras")? {
            Some(v) => items(v)?,
            None => continue,
        };
        let p_start = cursor;
        let mut chars = String::new();
        for m in moras.iter() {
            chars.push_str(&mora_text(m)?);
            let c_len = length_of(m, "consonant_length")?;
            let v_len = length_of(m, "vowel_length")?;
            cursor += (c_len + v_len) / speed;
        }
        let p_end = cursor;
        out.push(WordTiming {
            id: format!("w{:02}", ap_idx + 1),
            text: chars,
            start_s: round3(p_start),
            end_s: round3(p_end),
            interpolated: false,
        });
        if let Some(pause) = pause_of(ap)? {
            cursor +=
                (length_of(pause, "consonant_length")? + length_of(pause, "vowel_length")?) / speed;
        }
    }
    Ok(out)
}
