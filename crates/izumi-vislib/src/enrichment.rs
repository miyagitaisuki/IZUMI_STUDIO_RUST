//! Port `apps/opencut/scripts/vislib/enrichment.py` (Chặng 4 · 4.3c PR 2): lớp tự bổ sung cho cảnh.
//!
//! Gắn overlay mặc định (`dust_particles`, `progress_pill`), nền và sprite theo trang phục khi bài không ghi,
//! và SFX đồng bộ (`whoosh`, `pop`, `ting`, `chalk`). Dữ liệu đi qua [`PyValue`]/[`PyDict`] để giữ ngữ nghĩa
//! Python: truthiness, `isinstance(x, int)` coi `bool` là `int`, `float()`, `str()`, `len()`, thứ tự khóa và
//! sort ổn định.
//!
//! Quyết định áp dụng:
//! - D-A (`float`): `float()` nhận `bool` hoặc chuỗi → [`VislibError::Unsupported`] (Python ép được, Rust từ chối).
//!   Chỉ bị chạm khi đường chạy Python thật sự gọi `float()` trên giá trị đó, nên thứ tự lỗi khớp Python.
//! - D-A (`utterance_id`): mọi `utterance_id` trong đầu vào không phải chuỗi và không phải `null` →
//!   [`VislibError::Unsupported`] trước khi chạy (quét đầu vào, đúng quy tắc của golden).
//! - `max(0.0, x)` với chuỗi/`None`/list: `TypeError` như Python (không phải D-A, không quét trước).
//!
//! Bỏ qua: nhánh `reveal_at` đầu tiên của Python là gán chết (bị ghi đè ngay); không có ngoại lệ nào có thể
//! phát sinh từ nó (đều là số đã qua `float()`), nên không port.
//!
//! Golden: `tests/golden_lessons/fixtures/vislib_enrichment/expected.json` (sinh bởi `tools/gen_vislib_enrichment_golden.py`).

use std::cmp::Ordering;
use std::path::Path;

use crate::assets_fs::AssetFs;
use crate::error::VislibError;
use crate::presets::{bg_for_outfit, resolve_sprite, PresetsState};
use crate::py::{py_iter, py_round, py_str};
use crate::{PyDict, PyValue};

type R<T> = Result<T, VislibError>;

/// `SFX_KINDS` của Python: mọi loại SFX hợp lệ (ngoài danh này `_append_sfx` bỏ qua).
pub const SFX_KINDS: [&str; 11] = [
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

/// Khoảng cách tối thiểu (giây) để không lặp cùng loại SFX.
const DEDUPE_S: f64 = 0.25;

/// Một utterance của audio: `.id` và `.start_s` như bản Python.
#[derive(Debug, Clone, PartialEq)]
pub struct Utterance {
    pub id: String,
    pub start_s: f64,
}

/// Nguồn audio tối thiểu của enrichment: `audio.utterance(i)`.
///
/// Python gọi trong `try/except Exception`: mọi lỗi (chỉ số ngoài biên, cue không hợp lệ) đều thành `None`.
/// Chỉ số âm theo quy tắc list Python (đếm từ cuối), việc đó thuộc về triển khai của trait.
pub trait EnrichAudio {
    fn utterance(&self, index: i64) -> Option<Utterance>;
}

/// Ngữ cảnh tra cứu trang phục và sprite (Python: `OUTFIT_DEFAULT_BG`, `OUTFITS`, `_PUBLIC_DIR`).
#[derive(Clone, Copy)]
pub struct SpriteCtx<'a> {
    pub presets: &'a PresetsState,
    pub outfits: &'a [String],
    pub fs: &'a dyn AssetFs,
    pub public_dir: &'a Path,
}

// ---------------------------------------------------------------- tiện ích Python

static NONE: PyValue = PyValue::None;

/// `d.get(k)` với `None` khi thiếu khóa.
fn get<'a>(d: &'a PyDict, k: &str) -> &'a PyValue {
    d.get(k).unwrap_or(&NONE)
}

/// `d.get(k, default)`.
fn get_or<'a>(d: &'a PyDict, k: &str, default: &'a PyValue) -> &'a PyValue {
    d.get(k).unwrap_or(default)
}

/// `d.setdefault(k, v)`.
fn set_default(d: &mut PyDict, k: &str, v: PyValue) {
    if !d.contains_key(k) {
        d.insert(k, v);
    }
}

/// `x == "s"` cho giá trị JSON: chỉ chuỗi bằng nhau mới đúng.
fn is_str(v: &PyValue, s: &str) -> bool {
    matches!(v, PyValue::Str(x) if x == s)
}

/// `float(v)` của Python, với D-A: `bool`/chuỗi → `Unsupported`; số thì ép; kiểu khác → `TypeError`.
fn float_strict(v: &PyValue) -> R<f64> {
    match v {
        PyValue::Float(x) => Ok(*x),
        PyValue::Int(n) => Ok(*n as f64),
        PyValue::Bool(_) | PyValue::Str(_) => Err(VislibError::unsupported(
            "float() nhận bool/chuỗi (D-A, enrichment)",
        )),
        other => Err(VislibError::type_error(format!(
            "float() argument must be a string or a real number, not '{}'",
            other.type_name()
        ))),
    }
}

/// `round(float(v), 3)`.
pub fn round3_value(v: &PyValue) -> R<f64> {
    Ok(py_round(float_strict(v)?, 3))
}

/// `round(x, 3)` cho số đã là float.
fn round3(x: f64) -> f64 {
    py_round(x, 3)
}

/// `max(0.0, x)` với `x` là float: giữ `0.0` khi `x` không lớn hơn (kể cả `-0.0`).
fn max0(x: f64) -> f64 {
    if x > 0.0 {
        x
    } else {
        0.0
    }
}

/// `max(0.0, v)` cho giá trị bất kỳ (đầu vào của `_append_sfx`): `bool` là D-A, không phải số là `TypeError`.
fn max0_value(v: &PyValue) -> R<f64> {
    match v {
        PyValue::Float(x) => Ok(max0(*x)),
        PyValue::Int(n) => Ok(max0(*n as f64)),
        // `max(0.0, False)` trả `0.0` (đối số đầu thắng khi không lớn hơn), float() của nó không chạm bool.
        PyValue::Bool(false) => Ok(0.0),
        // `max(0.0, True)` trả `True`, rồi `float(True)` là D-A.
        PyValue::Bool(true) => Err(VislibError::unsupported(
            "max() rồi float() nhận True (D-A, enrichment)",
        )),
        other => Err(VislibError::type_error(format!(
            "'>' not supported between instances of '{}' and 'float'",
            other.type_name()
        ))),
    }
}

/// `len(v)` của Python cho `opts` (chuỗi, list, tuple, dict); kiểu khác → `TypeError`.
fn py_len_of(v: &PyValue) -> R<usize> {
    match v {
        PyValue::Str(s) => Ok(crate::py::py_len(s)),
        PyValue::List(items) | PyValue::Tuple(items) => Ok(items.len()),
        PyValue::Dict(d) => Ok(d.len()),
        other => Err(VislibError::type_error(format!(
            "object of type '{}' has no len()",
            other.type_name()
        ))),
    }
}

/// `isinstance(v, int)` (bool là int): trả giá trị `i64` để tính chỉ số.
fn as_int(v: &PyValue) -> Option<i64> {
    v.as_int_or_bool()
}

/// Quét D-A thứ hai: mọi `utterance_id` (khóa JSON) không phải chuỗi và không phải `null` → `Unsupported`.
pub fn reject_nonstr_utterance_id(v: &PyValue) -> R<()> {
    if has_nonstr_utterance_id(v) {
        return Err(VislibError::unsupported(
            "utterance_id không phải chuỗi (D-A, enrichment)",
        ));
    }
    Ok(())
}

fn has_nonstr_utterance_id(v: &PyValue) -> bool {
    match v {
        PyValue::Dict(d) => d.iter().any(|(k, x)| {
            (k == "utterance_id" && !matches!(x, PyValue::None | PyValue::Str(_)))
                || has_nonstr_utterance_id(x)
        }),
        PyValue::List(items) => items.iter().any(has_nonstr_utterance_id),
        _ => false,
    }
}

// ---------------------------------------------------------------- hàm con (port 1-1)

/// `_line_offset_s(scene, line_idx, audio)` trên dict đã kiểm.
fn line_offset_d(sc: &PyDict, line_idx: i64, audio: Option<&dyn EnrichAudio>) -> R<f64> {
    if let Some(anchor) = get(sc, "anchor").as_dict() {
        if let Some(beats) = anchor.get("beats").and_then(PyValue::as_list) {
            if 0 <= line_idx && line_idx < beats.len() as i64 {
                return round3_value(&beats[line_idx as usize]);
            }
        }
    }
    let cue = get(sc, "cue");
    if let (Some(a), Some(c)) = (audio, as_int(cue)) {
        let target = c + line_idx;
        if let (Some(u0), Some(ut)) = (a.utterance(c), a.utterance(target)) {
            return Ok(round3(max0(ut.start_s - u0.start_s)));
        }
    }
    Ok(round3(line_idx as f64 * 2.5))
}

/// `_line_offset_s(scene, line_idx, audio)` cho đầu vào bất kỳ (`AttributeError` nếu không phải dict).
pub fn line_offset_s(scene: &PyValue, line_idx: i64, audio: Option<&dyn EnrichAudio>) -> R<f64> {
    reject_nonstr_utterance_id(scene)?;
    let PyValue::Dict(sc) = scene else {
        return Err(VislibError::attribute_error(
            "'scene' object has no attribute 'get'",
        ));
    };
    line_offset_d(sc, line_idx, audio)
}

/// `_utterance_for_line(scene, line_idx, audio)` trên dict đã kiểm.
fn utterance_for_line_d(
    sc: &PyDict,
    line_idx: i64,
    audio: Option<&dyn EnrichAudio>,
) -> Option<String> {
    let cue = as_int(get(sc, "cue"))?;
    let a = audio?;
    a.utterance(cue + line_idx).map(|u| u.id)
}

/// `_utterance_for_line(scene, line_idx, audio)` cho đầu vào bất kỳ.
pub fn utterance_for_line(
    scene: &PyValue,
    line_idx: i64,
    audio: Option<&dyn EnrichAudio>,
) -> R<Option<String>> {
    reject_nonstr_utterance_id(scene)?;
    let PyValue::Dict(sc) = scene else {
        return Err(VislibError::attribute_error(
            "'scene' object has no attribute 'get'",
        ));
    };
    Ok(utterance_for_line_d(sc, line_idx, audio))
}

/// `_append_sfx(sfx_list, kind=..., at_s=..., utterance_id=..., duration_s=..., at_reveal=...)`.
///
/// Thứ tự như Python: lọc loại, làm tròn `at_s` (lỗi kiểu có thể xảy ra ở đây), dò trùng trên từng phần tử
/// (phần tử không phải dict → `AttributeError`), rồi mới làm tròn `duration_s` và ghi entry.
pub fn append_sfx(
    sfx: &mut Vec<PyValue>,
    kind: &str,
    at_s: &PyValue,
    utterance_id: Option<&PyValue>,
    duration_s: Option<&PyValue>,
    at_reveal: bool,
) -> R<()> {
    if let Some(u) = utterance_id {
        if !matches!(u, PyValue::None | PyValue::Str(_)) {
            return Err(VislibError::unsupported(
                "utterance_id không phải chuỗi (D-A, enrichment)",
            ));
        }
    }
    for e in sfx.iter() {
        reject_nonstr_utterance_id(e)?;
    }
    append_inner(sfx, kind, at_s, utterance_id, duration_s, at_reveal)
}

/// Thân của `_append_sfx` sau bước quét D-A (đầu vào nội bộ đã là chuỗi/`None`).
fn append_inner(
    sfx: &mut Vec<PyValue>,
    kind: &str,
    at_s: &PyValue,
    utterance_id: Option<&PyValue>,
    duration_s: Option<&PyValue>,
    at_reveal: bool,
) -> R<()> {
    if !SFX_KINDS.contains(&kind) {
        return Ok(());
    }
    let at = round3(max0_value(at_s)?);
    for existing in sfx.iter() {
        let PyValue::Dict(ed) = existing else {
            return Err(VislibError::attribute_error(
                "SFX entry không phải dict: 'get'",
            ));
        };
        if is_str(get(ed, "kind"), kind) {
            if at_reveal && get(ed, "at_reveal").truthy() {
                return Ok(());
            }
            let prev = float_strict(get_or(ed, "at_s", &PyValue::Float(-99.0)))?;
            if (prev - at).abs() < DEDUPE_S {
                return Ok(());
            }
        }
    }
    let mut entry = PyDict::new();
    entry.insert("kind", PyValue::from(kind));
    entry.insert("at_s", PyValue::Float(at));
    entry.insert("source", PyValue::from("auto_enrich"));
    if let Some(u) = utterance_id {
        if u.truthy() {
            // CLONE_REASON: sao chép giá trị đã mượn để đưa vào dict đầu ra (Python lưu tham chiếu, Rust cần sở hữu).
            entry.insert("utterance_id", u.clone());
        }
    }
    if let Some(d) = duration_s {
        entry.insert("duration_s", PyValue::Float(round3_value(d)?));
    }
    if at_reveal {
        entry.insert("at_reveal", PyValue::Bool(true));
    }
    sfx.push(PyValue::Dict(entry));
    Ok(())
}

/// Thêm SFX với `at_s` đã là float và `utterance_id` là chuỗi (đường nội bộ của `enrich_scene`).
fn push_sfx(
    sfx: &mut Vec<PyValue>,
    kind: &str,
    at_s: f64,
    utterance_id: Option<&str>,
    duration_s: Option<f64>,
    at_reveal: bool,
) -> R<()> {
    let uid = utterance_id.map(PyValue::from);
    let dur = duration_s.map(PyValue::Float);
    append_inner(
        sfx,
        kind,
        &PyValue::Float(at_s),
        uid.as_ref(),
        dur.as_ref(),
        at_reveal,
    )
}

// ---------------------------------------------------------------- enrich_scene

/// `enrich_scene(scene, index=..., outfit=..., audio=...)`: bản bổ sung của `scene` (đầu vào không đổi).
///
/// # Errors
///
/// `Unsupported` theo D-A (xem đầu module); `AttributeError`/`TypeError` khi đầu vào sai kiểu (như Python);
/// `ValueError` (chữ Python) khi `outfit` không thuộc trang phục đã biết và cảnh cần nền/sprite mặc định.
pub fn enrich_scene(
    scene: &PyValue,
    index: i64,
    outfit: &str,
    audio: Option<&dyn EnrichAudio>,
    ctx: &SpriteCtx<'_>,
) -> R<PyValue> {
    reject_nonstr_utterance_id(scene)?;
    let PyValue::Dict(original) = scene else {
        return Err(VislibError::attribute_error(
            "'scene' object has no attribute 'get'",
        ));
    };
    // CLONE_REASON: deepcopy(scene) của Python: bản sao để không đổi đầu vào.
    let mut sc = original.clone();
    // CLONE_REASON: lấy bản sở hữu của template để so sánh sau khi đã mượn sc.
    let template = get(&sc, "template").clone();
    let board: Option<PyDict> = get(&sc, "board")
        .as_dict()
        .filter(|b| !b.is_empty())
        .cloned();
    let raw_sfx = get(&sc, "sfx");
    let mut sfx_list: Vec<PyValue> = if raw_sfx.truthy() {
        py_iter(raw_sfx)?.into_owned()
    } else {
        Vec::new()
    };

    // 1. Nền và sprite theo trang phục khi bài không ghi.
    if !get(&sc, "background").truthy() {
        // CLONE_REASON: nền từ bảng trạng thái mượn, cần sở hữu để gắn vào cảnh.
        let bg = bg_for_outfit(ctx.presets, ctx.outfits, outfit)?.clone();
        sc.insert("background", bg);
    }
    let tpl_not_vn_title = !is_str(&template, "vn") && !is_str(&template, "title");
    if tpl_not_vn_title && !get(&sc, "hide_sprite").truthy() && !get(&sc, "sprite").truthy() {
        let sprite = resolve_sprite(
            ctx.fs,
            ctx.public_dir,
            ctx.outfits,
            outfit,
            "explaining.png",
        )?;
        sc.insert("sprite", PyValue::Str(sprite));
    }

    // 2. Chuyển cảnh: whoosh cho cảnh sau cảnh đầu.
    if index > 0 {
        let uid = utterance_for_line_d(&sc, 0, audio);
        push_sfx(&mut sfx_list, "whoosh", 0.0, uid.as_deref(), None, false)?;
    }

    // 3. Bảng phấn & nét viết: dust_particles + chalk.
    let has_chalkboard = board
        .as_ref()
        .is_some_and(|b| is_str(get(b, "style"), "chalkboard"));
    // CLONE_REASON: ink được sửa tại chỗ như Python; làm việc trên bản sao rồi ghi lại.
    let raw_ink = get(&sc, "ink").clone();
    let mut ink_items: Vec<PyValue> = match &raw_ink {
        // CLONE_REASON: bản sao danh sách ink để sửa tại chỗ rồi ghi lại vào sc.
        PyValue::List(v) => v.clone(),
        // CLONE_REASON: bản sao của dict ink đơn để sửa tại chỗ rồi ghi lại vào sc.
        PyValue::Dict(_) => vec![raw_ink.clone()],
        _ => Vec::new(),
    };
    if has_chalkboard || !ink_items.is_empty() {
        let mut dust = PyDict::new();
        dust.insert("kind", PyValue::from("dust_particles"));
        dust.insert("opacity", PyValue::Float(0.35));
        set_default(&mut sc, "overlay", PyValue::Dict(dust));
        if !ink_items.is_empty() {
            for ik in ink_items.iter_mut() {
                let PyValue::Dict(ik_d) = ik else { continue };
                if !(is_str(get(ik_d, "type"), "write") || is_str(get(ik_d, "type"), "kanji")) {
                    continue;
                }
                set_default(ik_d, "sound", PyValue::Bool(true));
                let ik_cue = float_strict(get_or(ik_d, "cue", &PyValue::Float(0.0)))?;
                let ik_dur = float_strict(get_or(ik_d, "duration", &PyValue::Float(1.6)))?;
                let uid: Option<String> = get(ik_d, "anchor_ref")
                    .as_dict()
                    .and_then(|r| r.get("utterance_id"))
                    .and_then(|v| v.as_str().map(str::to_owned));
                push_sfx(
                    &mut sfx_list,
                    "chalk",
                    ik_cue,
                    uid.as_deref(),
                    Some(ik_dur),
                    false,
                )?;
            }
            match raw_ink {
                PyValue::List(_) => sc.insert("ink", PyValue::List(ink_items)),
                PyValue::Dict(_) => sc.insert("ink", ink_items.swap_remove(0)),
                _ => {}
            }
        } else if has_chalkboard {
            let uid = utterance_for_line_d(&sc, 0, audio);
            push_sfx(
                &mut sfx_list,
                "chalk",
                0.25,
                uid.as_deref(),
                Some(1.4),
                false,
            )?;
        }
    }

    // 4a. Thẻ (cards): progress_pill + pop theo dòng.
    if let Some(b) = board.as_ref() {
        if is_str(get(b, "style"), "cards") {
            if let Some(rows) = b.get("rows").and_then(PyValue::as_list) {
                set_default(&mut sc, "overlay", progress_pill(rows.len()));
                for (i, r) in rows.iter().enumerate() {
                    let PyValue::Dict(rd) = r else {
                        return Err(VislibError::attribute_error("row không phải dict: 'get'"));
                    };
                    let at_line = get(rd, "atLine");
                    let (at_s, uid) = match as_int(at_line) {
                        Some(line) => (
                            line_offset_d(&sc, line, audio)? + 0.05,
                            utterance_for_line_d(&sc, line, audio),
                        ),
                        None => (0.35 + i as f64 * 0.45, utterance_for_line_d(&sc, 0, audio)),
                    };
                    push_sfx(&mut sfx_list, "pop", at_s, uid.as_deref(), None, false)?;
                }
            }
        }
    }

    // 4b. Bài tập (drills): pop theo dòng, ting ở dòng đáp án.
    if let Some(b) = board.as_ref() {
        if let Some(drills) = b
            .get("drills")
            .and_then(PyValue::as_list)
            .filter(|d| !d.is_empty())
        {
            set_default(&mut sc, "overlay", progress_pill(drills.len()));
            for (i, d) in drills.iter().enumerate() {
                let PyValue::Dict(dd) = d else {
                    return Err(VislibError::attribute_error("drill không phải dict: 'get'"));
                };
                let at_line = get(dd, "atLine");
                if let Some(line) = as_int(at_line) {
                    let at_s = line_offset_d(&sc, line, audio)? + 0.05;
                    let uid = utterance_for_line_d(&sc, line, audio);
                    push_sfx(&mut sfx_list, "pop", at_s, uid.as_deref(), None, false)?;
                }
                if is_str(get(dd, "mode"), "quiz") || !get(dd, "answerLine").is_none() {
                    let ans_val = get(dd, "answerLine");
                    let ans_line: Option<i64> = match as_int(ans_val) {
                        Some(n) => Some(n),
                        None => as_int(at_line).map(|n| n + 1),
                    };
                    if let Some(line) = ans_line {
                        let at_s = line_offset_d(&sc, line, audio)? + 0.05;
                        let uid = utterance_for_line_d(&sc, line, audio);
                        push_sfx(&mut sfx_list, "ting", at_s, uid.as_deref(), None, false)?;
                    }
                } else if as_int(at_line).is_none() {
                    push_sfx(
                        &mut sfx_list,
                        "pop",
                        0.35 + i as f64 * 0.45,
                        None,
                        None,
                        false,
                    )?;
                }
            }
        }
    }

    // 4c. Luyện tập (practice): pop mở đầu và ting khi hiện đáp án.
    if is_str(&template, "practice") {
        let opts_val = if get(&sc, "options").truthy() {
            // CLONE_REASON: options cần sở hữu để đo độ dài sau khi đã mượn sc.
            get(&sc, "options").clone()
        } else {
            PyValue::List(Vec::new())
        };
        let n_opts = py_len_of(&opts_val)?;
        set_default(&mut sc, "overlay", progress_pill(n_opts));
        let uid = utterance_for_line_d(&sc, 0, audio);
        push_sfx(&mut sfx_list, "pop", 0.35, uid.as_deref(), None, false)?;
        let anchor = get(&sc, "anchor").as_dict();
        let dur = match anchor {
            Some(a) => float_strict(get_or(a, "duration_s", &PyValue::Float(0.0)))?,
            None => 0.0,
        };
        let think = float_strict(get_or(&sc, "think", &PyValue::Int(5)))?;
        let delay = float_strict(get_or(&sc, "delay", &PyValue::Int(0)))?;
        if dur > 0.5 {
            let reveal = delay + 0.35 + 0.45 * n_opts as f64 + think;
            let cap = dur - 0.5;
            let reveal_at = if reveal < cap { reveal } else { cap };
            let at = if reveal_at > 0.5 { reveal_at } else { 0.5 };
            push_sfx(&mut sfx_list, "ting", at, None, None, true)?;
        } else {
            push_sfx(&mut sfx_list, "ting", delay + think + 1.0, None, None, true)?;
        }
    }

    // 5. Nhấn mạnh, vòng tròn, cảnh email, trigger của anchor.
    if get(&sc, "accent").truthy() {
        let at = float_strict(get_or(&sc, "accent_at", &PyValue::Float(0.8)))?;
        push_sfx(&mut sfx_list, "pop", at, None, None, false)?;
    }
    if let Some(ring) = get(&sc, "ring").as_dict() {
        let at = float_strict(get_or(ring, "at", &PyValue::Float(1.0)))?;
        push_sfx(&mut sfx_list, "ting", at, None, None, false)?;
    }
    if is_str(&template, "email") && get(&sc, "callout").truthy() {
        push_sfx(&mut sfx_list, "pop", 0.35, None, None, false)?;
    }
    if let Some(triggers) = get(&sc, "anchor")
        .as_dict()
        .and_then(|a| a.get("triggers"))
        .and_then(PyValue::as_dict)
    {
        if let Some(lc) = triggers.get("line_cut").and_then(PyValue::as_dict) {
            if let Some(v) = lc.get("at_s") {
                let at = float_strict(v)?;
                let uid = lc
                    .get("utterance_id")
                    .and_then(|u| u.as_str().map(str::to_owned));
                push_sfx(&mut sfx_list, "pop", at, uid.as_deref(), None, false)?;
            }
        }
        if let Some(rc) = triggers.get("red_circle").and_then(PyValue::as_dict) {
            if let Some(v) = rc.get("at_s") {
                let at = float_strict(v)?;
                let uid = rc
                    .get("utterance_id")
                    .and_then(|u| u.as_str().map(str::to_owned));
                push_sfx(&mut sfx_list, "ting", at, uid.as_deref(), None, false)?;
            }
        }
    }

    // 6. Âm nhấn nhẹ cho bảng tĩnh (so, ngữ pháp, tiêu đề, biểu đồ, ví dụ) khi chưa có pop/ting.
    let is_static_board = ["compare", "grammar", "title", "chart", "examples"]
        .iter()
        .any(|t| is_str(&template, t));
    if is_static_board {
        let mut has_pop_or_ting = false;
        for e in sfx_list.iter() {
            let PyValue::Dict(ed) = e else {
                return Err(VislibError::attribute_error(
                    "SFX entry không phải dict: 'get'",
                ));
            };
            if is_str(get(ed, "kind"), "pop") || is_str(get(ed, "kind"), "ting") {
                has_pop_or_ting = true;
                break;
            }
        }
        if !has_pop_or_ting {
            let uid = utterance_for_line_d(&sc, 0, audio);
            push_sfx(&mut sfx_list, "pop", 0.35, uid.as_deref(), None, false)?;
        }
    }

    // Sắp theo (at_s, kind), sort ổn định; khóa tính cho mọi phần tử trước, như Python.
    if !sfx_list.is_empty() {
        let mut keys: Vec<(f64, String)> = Vec::with_capacity(sfx_list.len());
        for e in sfx_list.iter() {
            let PyValue::Dict(ed) = e else {
                return Err(VislibError::attribute_error(
                    "SFX entry không phải dict: 'get'",
                ));
            };
            let at = float_strict(get_or(ed, "at_s", &PyValue::Float(0.0)))?;
            let kind = py_str(get_or(ed, "kind", &PyValue::from(""))).into_owned();
            keys.push((at, kind));
        }
        let mut order: Vec<usize> = (0..sfx_list.len()).collect();
        order.sort_by(|&a, &b| {
            keys[a]
                .0
                .partial_cmp(&keys[b].0)
                .unwrap_or(Ordering::Equal)
                .then_with(|| keys[a].1.cmp(&keys[b].1))
        });
        // CLONE_REASON: đưa entry đã sắp vào danh sách đầu ra (sắp theo chỉ số).
        let sorted: Vec<PyValue> = order.into_iter().map(|i| sfx_list[i].clone()).collect();
        sc.insert("sfx", PyValue::List(sorted));
    }
    Ok(PyValue::Dict(sc))
}

/// `{"kind": "progress_pill", "total": n}`.
fn progress_pill(total: usize) -> PyValue {
    let mut d = PyDict::new();
    d.insert("kind", PyValue::from("progress_pill"));
    d.insert("total", PyValue::Int(total as i64));
    PyValue::Dict(d)
}

/// `enrich_scenes(scenes, outfit=..., audio=...)`: áp `enrich_scene` cho từng cảnh theo chỉ số.
///
/// # Errors
///
/// Như [`enrich_scene`]; `Unsupported` (D-A thứ hai) được quét trên cả danh sách trước khi chạy.
pub fn enrich_scenes(
    scenes: &PyValue,
    outfit: &str,
    audio: Option<&dyn EnrichAudio>,
    ctx: &SpriteCtx<'_>,
) -> R<PyValue> {
    reject_nonstr_utterance_id(scenes)?;
    let items = py_iter(scenes)?;
    let mut out = Vec::with_capacity(items.len());
    for (i, sc) in items.iter().enumerate() {
        out.push(enrich_scene(sc, i as i64, outfit, audio, ctx)?);
    }
    Ok(PyValue::List(out))
}
