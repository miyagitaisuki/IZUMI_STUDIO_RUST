//! Port `apps/opencut/scripts/vislib/layout_solver.py` (Chặng 4 · 4.3c PR 1).
//!
//! Dữ liệu đi qua [`PyValue`]/[`PyDict`] để giữ ngữ nghĩa Python: `x or y` theo truthiness, `str(x or "")`,
//! `f"{x}"` theo `str()`, `max`/`min` trả đối số thắng (giữ `int` hay `float`), `round(x, n)` giữ `int`.
//! Chiều cao đo dùng kiểu số nội bộ (int hoặc float) vì Python có thể trả `int` (vd bảng rỗng).
//!
//! Quyết định áp dụng (đã duyệt):
//! - D-A: trường chữ/số sai kiểu (`bool`/chuỗi ở trường số; `int`/`float`/`bool` ở trường chữ) →
//!   [`VislibError::Unsupported`] trước khi chạy. Chuỗi, `None`, list/dict ở trường chữ được xử lý như Python.
//!   Ngoại lệ hẹp đã duyệt: `int`/`float`/`bool` ở `word`/`prompt`/`tail`/`answer` của mục `board.drills`
//!   đi qua `str()` như f-string của Python (`py_str`). Đã duyệt thêm: `answer` kiểu `int` của cảnh
//!   `practice` (chỉ số đáp án) không thuộc D-A, layout chỉ đi qua nguyên.
//!   `custom_props` của cảnh `custom_scene` không bị quét D-A (dữ liệu tự do của component, đã duyệt).
//! - D-B: cắt cue với `n_parts > max(1, số cue)` → [`VislibError::Unsupported`] (xem [`allocate_cue_slices`]).
//! - D-C: không kiểm tràn khung ở 16:9 compare; cờ `fits` trả đúng như Python.
//! - D-D: giữ nguyên quirk Python (`l_items[-1:]`, `sub_email[0]`), không sửa ngầm.
//!
//! Golden: `tests/golden_lessons/fixtures/vislib_layout/expected.json` (sinh bởi `tools/gen_vislib_layout_golden.py`).

use std::sync::LazyLock;

use regex::Regex;

use crate::error::VislibError;
use crate::py::{py_len, py_repr_str, py_round, py_str, py_str_or_empty, py_strip};
use crate::{PyDict, PyValue};

type R<T> = Result<T, VislibError>;

/// `RUBY_RE` của Python: `([一-鿿々]+)\{([^}]+)\}`.
pub static RUBY_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"([一-鿿々]+)\{([^}]+)\}").expect("RUBY_RE hợp lệ"));
/// `TAG_RE` của Python: `\{[^}]*\}|\[\[|\]\]`.
pub static TAG_RE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{[^}]*\}|\[\[|\]\]").expect("TAG_RE hợp lệ"));

pub const LINE_HEIGHT_PLAIN: f64 = 1.35;
pub const LINE_HEIGHT_FURIGANA: f64 = 1.62;
pub const FONT_SCALE_STEPS: [f64; 3] = [1.0, 0.88, 0.78];

/// Hình chữ nhật an toàn (Python: dict `left/top/width/height`, toàn số nguyên).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub left: i64,
    pub top: i64,
    pub width: i64,
    pub height: i64,
}

pub const SAFE_16X9: Rect = Rect {
    left: 60,
    top: 36,
    width: 1320,
    height: 740,
};
pub const VN_BOARD_16X9: Rect = Rect {
    left: 60,
    top: 40,
    width: 1310,
    height: 750,
};
pub const SHORTS_SAFE_9X16: Rect = Rect {
    left: 60,
    top: 230,
    width: 820,
    height: 1050,
};
pub const VN_BOARD_9X16: Rect = Rect {
    left: 60,
    top: 230,
    width: 820,
    height: 620,
};

/// Khóa mà [`any_furigana`] bỏ qua.
const SKIP_FURIGANA_KEYS: [&str; 4] = ["background", "sprite", "image", "src"];
/// Khóa chữ (D-A).
const TEXT_KEYS: [&str; 26] = [
    "title",
    "text",
    "label",
    "note",
    "word",
    "tail",
    "prompt",
    "answer",
    "jp",
    "vi",
    "badge",
    "bad",
    "good",
    "formula",
    "meaning",
    "to",
    "cc",
    "bcc",
    "subject",
    "attachment",
    "signature",
    "body",
    "parts",
    "items",
    "options",
    "result",
];
/// Khóa chữ của một mục `board.drills` đi vào f-string `f"{word} {tail}"`: ngoại lệ hẹp đã duyệt
/// cho phép `int`/`float`/`bool` (Python `str()` đúng như f-string).
const DRILL_TEXT_KEYS: [&str; 4] = ["word", "prompt", "tail", "answer"];
/// Khóa số (D-A): không được là `bool` hoặc chuỗi.
const NUM_KEYS: [&str; 9] = [
    "cue",
    "until_cue",
    "start_s",
    "end_s",
    "duration_s",
    "at",
    "accent_at",
    "think",
    "delay",
];

/// Hướng khung hình (hai giá trị hợp lệ như Python: `"16:9"`, `"9:16"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aspect {
    Wide,
    Tall,
}

impl Aspect {
    fn as_str(self) -> &'static str {
        match self {
            Aspect::Wide => "16:9",
            Aspect::Tall => "9:16",
        }
    }
}

/// Số kiểu Python: `int` hoặc `float`. Cộng `int + int` giữ `int`, còn lại thành `float`.
#[derive(Debug, Clone, Copy)]
enum Num {
    Int(i64),
    Float(f64),
}

impl Num {
    fn f(self) -> f64 {
        match self {
            Num::Int(n) => n as f64,
            Num::Float(x) => x,
        }
    }

    fn add(self, other: Num) -> Num {
        match (self, other) {
            (Num::Int(a), Num::Int(b)) => Num::Int(a + b),
            _ => Num::Float(self.f() + other.f()),
        }
    }

    fn to_value(self) -> PyValue {
        match self {
            Num::Int(n) => PyValue::Int(n),
            Num::Float(x) => PyValue::Float(x),
        }
    }
}

fn fl(x: f64) -> Num {
    Num::Float(x)
}

/// Python `max(a, b)` cho số: trả `a` trừ khi `b > a` (hòa thì `a`, giữ kiểu).
fn num_max(a: Num, b: Num) -> Num {
    if b.f() > a.f() {
        b
    } else {
        a
    }
}

/// Python `round(n, nd)`: `int` giữ nguyên, `float` làm tròn nửa-chẵn.
fn round_num(n: Num, nd: usize) -> Num {
    match n {
        Num::Int(v) => Num::Int(v),
        Num::Float(x) => Num::Float(py_round(x, nd)),
    }
}

/// Python `min(a, b)` cho `float`: trả `a` trừ khi `b < a`.
fn min_f(a: f64, b: f64) -> f64 {
    if b < a {
        b
    } else {
        a
    }
}

/// Python `max(a, b)` cho `float`: trả `a` trừ khi `b > a`.
fn max_f(a: f64, b: f64) -> f64 {
    if b > a {
        b
    } else {
        a
    }
}

// ---------------------------------------------------------------- chữ

/// `has_furigana(text)`: có cú pháp `漢字{かな}` không.
pub fn has_furigana(text: &str) -> bool {
    RUBY_RE.is_match(text)
}

/// `any_furigana(obj)`: đệ quy qua chuỗi, dict (bỏ `background/sprite/image/src`), list và tuple.
pub fn any_furigana(obj: &PyValue) -> bool {
    match obj {
        PyValue::Str(s) => has_furigana(s),
        PyValue::Dict(d) => any_furigana_dict(d),
        PyValue::List(items) | PyValue::Tuple(items) => items.iter().any(any_furigana),
        _ => false,
    }
}

fn any_furigana_dict(d: &PyDict) -> bool {
    d.iter()
        .any(|(k, v)| !SKIP_FURIGANA_KEYS.contains(&k) && any_furigana(v))
}

/// `strip_markup(text)`: bỏ thẻ `{...}` và `[[`/`]]`, rồi `strip()` theo Python.
pub fn strip_markup(text: &str) -> String {
    py_strip(&TAG_RE.replace_all(text, "")).to_owned()
}

/// `visual_char_units(text)`: độ rộng theo em (CJK/toàn角 = 1.0, ASCII = 0.56, nửa角 = 0.62).
pub fn visual_char_units(text: &str) -> f64 {
    let plain = strip_markup(text);
    let mut units = 0.0_f64;
    for ch in plain.chars() {
        let code = u32::from(ch);
        if code <= 0x007F {
            units += 0.56;
        } else if (0xFF61..=0xFF9F).contains(&code) {
            units += 0.62;
        } else {
            units += 1.0;
        }
    }
    units
}

/// `estimate_text_height(text, font_px, max_width_px, force_furigana=...)` → `(height, lines, furi)`.
pub fn estimate_text_height(
    text: &str,
    font_px: f64,
    max_width_px: f64,
    force_furigana: Option<bool>,
) -> (f64, usize, bool) {
    let furi = force_furigana.unwrap_or_else(|| has_furigana(text));
    let units = visual_char_units(text);
    if units <= 0.0 {
        return (0.0, 0, furi);
    }
    let chars_per_line = f64::max(1.0, max_width_px / f64::max(1.0, font_px));
    let lines = ((units / chars_per_line).ceil() as usize).max(1);
    let lh = if furi {
        LINE_HEIGHT_FURIGANA
    } else {
        LINE_HEIGHT_PLAIN
    };
    (lines as f64 * font_px * lh, lines, furi)
}

/// Chiều cao (px) của `text`, bỏ hai giá trị phụ.
fn est_px(text: &str, font_px: f64, max_width_px: f64) -> f64 {
    estimate_text_height(text, font_px, max_width_px, None).0
}

// ---------------------------------------------------------------- truy cập giá trị kiểu Python

/// `str(x or "")` cho trường chữ (vắng, `None`, rỗng → `""`).
fn text_of(v: Option<&PyValue>) -> String {
    v.map_or_else(String::new, |x| py_str_or_empty(x).into_owned())
}

/// `str(x)` cho trường đứng trong f-string (vắng → `""`, `None` → `"None"`).
fn fstr_of(v: Option<&PyValue>) -> String {
    v.map_or_else(String::new, |x| py_str(x).into_owned())
}

/// `f"{d.get(primary, d.get(fallback, ''))}"`.
fn fstr_pair(d: &PyDict, primary: &str, fallback: &str) -> String {
    match d.get(primary) {
        Some(v) => py_str(v).into_owned(),
        None => fstr_of(d.get(fallback)),
    }
}

/// Chuỗi `f"{word}{sep}{tail}"` của drill (`sep` là `" "` khi ước lượng, `""` khi kiểm độ dài furigana).
fn drill_text(d: &PyDict, sep: &str) -> String {
    format!(
        "{}{sep}{}",
        fstr_pair(d, "word", "prompt"),
        fstr_pair(d, "tail", "answer")
    )
}

/// Python `d.get(k)` có truthiness: vắng hoặc giả → `false`.
fn tr(d: &PyDict, k: &str) -> bool {
    d.get(k).is_some_and(PyValue::truthy)
}

fn dict_of(v: &PyValue) -> R<&PyDict> {
    match v {
        PyValue::Dict(d) => Ok(d),
        other => Err(VislibError::attribute_error(format!(
            "'{}' object has no attribute 'get'",
            other.type_name()
        ))),
    }
}

/// `int(x)`: `int`/`bool` đổi trực tiếp, `float` cắt về 0 (như Python); chuỗi → D-A; khác → `TypeError`.
fn py_int(v: &PyValue) -> R<i64> {
    match v {
        PyValue::Int(n) => Ok(*n),
        PyValue::Bool(b) => Ok(i64::from(*b)),
        PyValue::Float(x) => {
            if !x.is_finite() {
                return Err(VislibError::PyValueError(
                    "cannot convert float NaN or infinity to integer".to_owned(),
                ));
            }
            if x.abs() >= 9.0e18 {
                return Err(VislibError::unsupported("số thực ngoài phạm vi i64 (D7)"));
            }
            Ok(x.trunc() as i64)
        }
        PyValue::Str(_) => Err(VislibError::unsupported("int() của chuỗi (D-A)")),
        other => Err(VislibError::type_error(format!(
            "int() argument must be a string or a real number, not '{}'",
            other.type_name()
        ))),
    }
}

/// `int(scene.get(key, default))`.
fn int_field(d: &PyDict, key: &str, default: i64) -> R<i64> {
    match d.get(key) {
        None => Ok(default),
        Some(v) => py_int(v),
    }
}

/// `float(x)` (vắng → `default`).
fn float_of(v: Option<&PyValue>, default: f64) -> R<f64> {
    match v {
        None => Ok(default),
        Some(PyValue::Int(n)) => Ok(*n as f64),
        Some(PyValue::Float(x)) => Ok(*x),
        Some(PyValue::Bool(b)) => Ok(f64::from(u8::from(*b))),
        Some(PyValue::Str(_)) => Err(VislibError::unsupported("float() của chuỗi (D-A)")),
        Some(other) => Err(VislibError::type_error(format!(
            "float() argument must be a string or a real number, not '{}'",
            other.type_name()
        ))),
    }
}

/// `list(x or [])` cho các trường danh sách; chuỗi tách từng ký tự, dict lấy khóa.
fn seq_items(v: Option<&PyValue>) -> R<Vec<PyValue>> {
    let Some(v) = v else {
        return Ok(Vec::new());
    };
    if !v.truthy() {
        return Ok(Vec::new());
    }
    match v {
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        PyValue::List(items) | PyValue::Tuple(items) => Ok(items.clone()),
        PyValue::Str(s) => Ok(s.chars().map(|c| PyValue::Str(c.to_string())).collect()),
        PyValue::Dict(d) => Ok(d.keys().map(|k| PyValue::Str(k.to_owned())).collect()),
        other => Err(VislibError::type_error(format!(
            "'{}' object is not iterable",
            other.type_name()
        ))),
    }
}

/// `scene.get(key) or {"title": "", "items": []}` (compare: `left`/`right`).
fn side_dict(scene: &PyDict, key: &str) -> R<PyDict> {
    match scene.get(key) {
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        Some(v) if v.truthy() => Ok(dict_of(v)?.clone()),
        _ => {
            let mut d = PyDict::new();
            d.insert("title", PyValue::Str(String::new()));
            d.insert("items", PyValue::List(Vec::new()));
            Ok(d)
        }
    }
}

/// `{**d, "items": items}`.
fn with_items(d: &PyDict, items: Vec<PyValue>) -> PyDict {
    // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
    let mut out = d.clone();
    out.insert("items", PyValue::List(items));
    out
}

/// `items[idx*cs:(idx+1)*cs] or items[-1:]`.
fn chunk_or_last(items: &[PyValue], idx: usize, cs: usize) -> Vec<PyValue> {
    let start = (idx * cs).min(items.len());
    let end = ((idx + 1) * cs).min(items.len());
    if start < end {
        items[start..end].to_vec()
    } else {
        items.last().cloned().into_iter().collect()
    }
}

/// `_email_body_text(item)`: `item.get("text", "")` của dict, `str(item or "")` của phần còn lại.
fn email_body_text(item: &PyValue) -> String {
    match item {
        PyValue::Dict(d) => text_of(d.get("text")),
        other => text_of(Some(other)),
    }
}

/// `x or default` theo truthiness.
fn or_default(v: PyValue, default: &str) -> PyValue {
    if v.truthy() {
        v
    } else {
        PyValue::Str(default.to_owned())
    }
}

/// `body[0].get("tag") if body and isinstance(body[0], dict) else None`.
fn first_tag(body: &[PyValue]) -> PyValue {
    match body.first() {
        Some(PyValue::Dict(d)) => d.get("tag").cloned().unwrap_or(PyValue::None),
        _ => PyValue::None,
    }
}

/// `scene.get("focus") or tag or default`.
fn focus_or(scene: &PyDict, tag: PyValue, default: &str) -> PyValue {
    match scene.get("focus") {
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        Some(v) if v.truthy() => v.clone(),
        _ => or_default(tag, default),
    }
}

/// Từ chối sớm đầu vào sai kiểu theo D-A (cùng luật với bộ sinh golden).
fn reject_unsupported(v: &PyValue) -> R<()> {
    if walk_unsupported(v) {
        return Err(VislibError::unsupported("trường chữ/số sai kiểu (D-A)"));
    }
    Ok(())
}

fn walk_unsupported(v: &PyValue) -> bool {
    match v {
        PyValue::Dict(d) => walk_dict(d, false),
        PyValue::List(items) => items.iter().any(walk_unsupported),
        _ => false,
    }
}

/// `drill_item`: `d` là một mục của `board.drills` (ngoại lệ hẹp cho khóa chữ của drill).
fn walk_dict(d: &PyDict, drill_item: bool) -> bool {
    d.iter().any(|(k, x)| {
        // `custom_props` của cảnh `custom_scene` là dữ liệu tự do của component (đã duyệt bỏ qua quét D-A).
        if k == "custom_props"
            && d.get("template").and_then(PyValue::as_str) == Some("custom_scene")
        {
            return false;
        }
        if NUM_KEYS.contains(&k) && matches!(x, PyValue::Bool(_) | PyValue::Str(_)) {
            return true;
        }
        if TEXT_KEYS.contains(&k) {
            let drill_scalar = drill_item
                && DRILL_TEXT_KEYS.contains(&k)
                && matches!(x, PyValue::Int(_) | PyValue::Float(_) | PyValue::Bool(_));
            // Chỉ số đáp án của cảnh `practice` (int): layout chỉ đi qua nguyên (đã duyệt).
            let practice_index = k == "answer"
                && matches!(x, PyValue::Int(_))
                && d.get("template").and_then(PyValue::as_str) == Some("practice");
            if !drill_scalar
                && !practice_index
                && !matches!(
                    x,
                    PyValue::None | PyValue::Str(_) | PyValue::List(_) | PyValue::Dict(_)
                )
            {
                return true;
            }
            if let PyValue::List(ys) = x {
                if ys
                    .iter()
                    .any(|y| !matches!(y, PyValue::None | PyValue::Str(_) | PyValue::Dict(_)))
                {
                    return true;
                }
            }
        }
        if k == "drills" {
            if let PyValue::List(items) = x {
                return items.iter().any(|y| match y {
                    PyValue::Dict(dd) => walk_dict(dd, true),
                    other => walk_unsupported(other),
                });
            }
        }
        walk_unsupported(x)
    })
}

// ---------------------------------------------------------------- chọn cỡ chữ và meta

/// `_pick_scale(estimator, safe_height)` → `(scale, round(h, 1), fits)`.
fn pick_scale(est: impl Fn(f64) -> Num, safe_h: i64) -> (f64, Num, bool) {
    let mut last = Num::Float(0.0);
    for scale in FONT_SCALE_STEPS {
        let h = est(scale);
        last = h;
        if h.f() <= safe_h as f64 {
            return (scale, round_num(h, 1), true);
        }
    }
    (
        FONT_SCALE_STEPS[FONT_SCALE_STEPS.len() - 1],
        round_num(last, 1),
        false,
    )
}

/// Tham số của `_layout_meta`.
struct MetaParams {
    aspect: Aspect,
    strategy: &'static str,
    font_scale: f64,
    furi: bool,
    est_h: Num,
    safe_h: i64,
    split_index: i64,
    split_total: i64,
}

impl MetaParams {
    fn new(
        aspect: Aspect,
        strategy: &'static str,
        font_scale: f64,
        furi: bool,
        est_h: Num,
        safe_h: i64,
    ) -> Self {
        MetaParams {
            aspect,
            strategy,
            font_scale,
            furi,
            est_h,
            safe_h,
            split_index: 0,
            split_total: 1,
        }
    }

    fn split(mut self, index: usize, total: usize) -> Self {
        self.split_index = index as i64;
        self.split_total = total as i64;
        self
    }
}

/// `_layout_meta(...)`: đúng thứ tự khóa của Python, rồi `extra` (ghi đè khóa cũ nếu trùng).
fn layout_meta(p: MetaParams, extra: &[(&str, PyValue)]) -> PyValue {
    let mut m = PyDict::new();
    m.insert("aspect", PyValue::Str(p.aspect.as_str().to_owned()));
    m.insert("strategy", PyValue::Str(p.strategy.to_owned()));
    m.insert("font_scale", PyValue::Float(p.font_scale));
    m.insert("has_furigana", PyValue::Bool(p.furi));
    let lh = if p.furi {
        LINE_HEIGHT_FURIGANA
    } else {
        LINE_HEIGHT_PLAIN
    };
    m.insert("line_height_factor", PyValue::Float(lh));
    m.insert("estimated_height_px", round_num(p.est_h, 1).to_value());
    m.insert(
        "safe_height_px",
        round_num(Num::Int(p.safe_h), 1).to_value(),
    );
    m.insert("split_index", PyValue::Int(p.split_index));
    m.insert("split_total", PyValue::Int(p.split_total));
    for (k, v) in extra {
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        m.insert(*k, v.clone());
    }
    PyValue::Dict(m)
}

// ---------------------------------------------------------------- cắt cue và anchor

/// `_allocate_cue_slices(cue, until_cue, n_parts)`: chia `[cue..until]` thành `n_parts` đoạn liền nhau.
///
/// # Errors
///
/// [`VislibError::Unsupported`] khi `n_parts > max(1, until - cue + 1)` (D-B): Python tạo đoạn trùng nhau.
pub fn allocate_cue_slices(cue: i64, until: i64, n_parts: i64) -> R<Vec<(i64, i64)>> {
    if n_parts <= 1 {
        return Ok(vec![(cue, until)]);
    }
    let total = (i128::from(until) - i128::from(cue) + 1).max(1);
    let n = i128::from(n_parts);
    if n > total {
        return Err(VislibError::unsupported(format!(
            "cắt {n_parts} phần trên {total} cue (D-B)"
        )));
    }
    let (cue_w, until_w) = (i128::from(cue), i128::from(until));
    Ok((0..n)
        .map(|i| {
            let a = cue_w + (i * total) / n;
            let b = cue_w + ((i + 1) * total) / n - 1;
            let a = until_w.min(cue_w.max(a));
            let b = until_w.min(a.max(b));
            (a as i64, b as i64)
        })
        .collect())
}

/// `_slice_anchor(anchor, part_idx, total_parts, c_start, c_end)`: không phải dict → `None`.
pub fn slice_anchor(
    anchor: &PyValue,
    part_idx: i64,
    total_parts: i64,
    c_start: i64,
    c_end: i64,
) -> R<PyValue> {
    let PyValue::Dict(a) = anchor else {
        return Ok(PyValue::None);
    };
    // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
    let mut out = a.clone();
    out.insert("cue", PyValue::Int(c_start));
    out.insert("until_cue", PyValue::Int(c_end));
    let start_s = float_of(a.get("start_s"), 0.0)?;
    let end_s = float_of(a.get("end_s"), start_s)?;
    let dur = max_f(0.0, end_s - start_s);
    if total_parts > 1 && dur > 0.0 {
        let seg_start = start_s + (dur * part_idx as f64) / total_parts as f64;
        let seg_end = start_s + (dur * (part_idx + 1) as f64) / total_parts as f64;
        out.insert("start_s", PyValue::Float(py_round(seg_start, 3)));
        out.insert("end_s", PyValue::Float(py_round(seg_end, 3)));
        out.insert(
            "duration_s",
            PyValue::Float(py_round(seg_end - seg_start, 3)),
        );
    }
    Ok(PyValue::Dict(out))
}

/// `if "anchor" in sc: sc["anchor"] = _slice_anchor(...)`.
fn update_anchor(
    sc: &mut PyDict,
    part_idx: usize,
    total: usize,
    c_start: i64,
    c_end: i64,
) -> R<()> {
    if let Some(anchor) = sc.get("anchor").cloned() {
        let sliced = slice_anchor(&anchor, part_idx as i64, total as i64, c_start, c_end)?;
        sc.insert("anchor", sliced);
    }
    Ok(())
}

/// `_remap_vn_lines(scene, cue_start, cue_end)`: cắt `lines` theo đoạn cue.
fn remap_vn_lines(scene: &PyDict, cue_start: i64, cue_end: i64) -> R<PyDict> {
    // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
    let mut sc = scene.clone();
    let orig_cue = int_field(scene, "cue", 0)?;
    let lines = seq_items(scene.get("lines"))?;
    if !lines.is_empty() {
        let n = lines.len() as i64;
        let lo = 0_i64.max((n - 1).min(cue_start - orig_cue));
        let hi = lo.max((n - 1).min(cue_end - orig_cue));
        sc.insert(
            "lines",
            PyValue::List(lines[lo as usize..=hi as usize].to_vec()),
        );
    }
    sc.insert("cue", PyValue::Int(cue_start));
    sc.insert("until_cue", PyValue::Int(cue_end));
    Ok(sc)
}

/// `item[key] = min(n_lines - 1, max(0, int(item[key]) - offset))` nếu có khóa.
fn shift_line(item: &mut PyDict, key: &str, n_lines: i64, offset: i64) -> R<()> {
    if let Some(v) = item.get(key) {
        let cur = py_int(v)?;
        let shifted = (n_lines - 1).min(0_i64.max(cur - offset));
        item.insert(key, PyValue::Int(shifted));
    }
    Ok(())
}

// ---------------------------------------------------------------- compare

fn solve_compare(scene: &PyDict, aspect: Aspect) -> R<Vec<PyDict>> {
    let furi = any_furigana_dict(scene);
    let left = side_dict(scene, "left")?;
    let right = side_dict(scene, "right")?;
    let l_items = seq_items(left.get("items"))?;
    let r_items = seq_items(right.get("items"))?;
    let lt = text_of(left.get("title"));
    let rt = text_of(right.get("title"));
    let title_truthy = tr(scene, "title");
    let scene_title = text_of(scene.get("title"));

    if aspect == Aspect::Wide {
        let col_w = (SAFE_16X9.width - 148) as f64 / 2.0 - 72.0;
        let est = |scale: f64| -> Num {
            let title_h = if title_truthy {
                Num::Int(82)
            } else {
                Num::Int(0)
            };
            let col_h = |side_title: &str, items: &[PyValue]| -> Num {
                let mut h = Num::Int(44).add(fl(est_px(side_title, 62.0 * scale, col_w)));
                for it in items {
                    h = h.add(Num::Int(18).add(fl(est_px(
                        &text_of(Some(it)),
                        54.0 * scale,
                        col_w - 64.0,
                    ))));
                }
                h.add(Num::Int(52))
            };
            title_h.add(num_max(col_h(&lt, &l_items), col_h(&rt, &r_items)))
        };
        let (scale, est_v, _) = pick_scale(est, SAFE_16X9.height);
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "side_by_side", scale, furi, est_v, SAFE_16X9.height),
                &[],
            ),
        );
        return Ok(vec![sc]);
    }

    // 9:16 Shorts: Vertical Stack hoặc Auto-Split thành cặp spotlight
    let col_w = (SHORTS_SAFE_9X16.width - 56) as f64;
    let safe_h = SHORTS_SAFE_9X16.height;
    let est_chunk = |li: &[PyValue], ri: &[PyValue], scale: f64| -> Num {
        let title_h = if title_truthy {
            fl(est_px(&scene_title, 48.0 * scale, col_w)).add(Num::Int(24))
        } else {
            Num::Int(0)
        };
        let card_h = |side_title: &str, items: &[PyValue]| -> Num {
            let mut h = Num::Int(30).add(fl(est_px(side_title, 44.0 * scale, col_w - 32.0)));
            for it in items {
                h = h.add(Num::Int(14).add(fl(est_px(
                    &text_of(Some(it)),
                    38.0 * scale,
                    col_w - 72.0,
                ))));
            }
            h.add(Num::Int(36))
        };
        title_h
            .add(card_h(&lt, li))
            .add(Num::Int(68))
            .add(card_h(&rt, ri))
            .add(Num::Int(28))
    };

    let (scale, est_v, fits) = pick_scale(|s| est_chunk(&l_items, &r_items, s), safe_h);
    let max_side = l_items.len().max(r_items.len());
    if fits && (l_items.len() + r_items.len()) <= 4 {
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "vertical_stack", scale, furi, est_v, safe_h),
                &[],
            ),
        );
        return Ok(vec![sc]);
    }

    // Auto-Split: tối đa 2 mục mỗi bên một đoạn (hoặc 1 nếu vẫn cao)
    let mut chunk_size = if max_side > 2 { 2 } else { 1 };
    if chunk_size == 2 {
        let pair_l = &l_items[..l_items.len().min(2)];
        let pair_r = &r_items[..r_items.len().min(2)];
        let (_, _, pair_fits) = pick_scale(|s| est_chunk(pair_l, pair_r, s), safe_h);
        if !pair_fits {
            chunk_size = 1;
        }
    }
    let n_parts = max_side.div_ceil(chunk_size).max(1);
    let cue = int_field(scene, "cue", 0)?;
    let until = int_field(scene, "until_cue", cue)?;
    let slices = allocate_cue_slices(cue, until, n_parts as i64)?;

    let mut out = Vec::with_capacity(n_parts);
    for (idx, &(s, e)) in slices.iter().enumerate().take(n_parts) {
        let li = chunk_or_last(&l_items, idx, chunk_size);
        let ri = chunk_or_last(&r_items, idx, chunk_size);
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert("cue", PyValue::Int(s));
        sc.insert("until_cue", PyValue::Int(e));
        update_anchor(&mut sc, idx, n_parts, s, e)?;
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        sc.insert("left", PyValue::Dict(with_items(&left, li.clone())));
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        sc.insert("right", PyValue::Dict(with_items(&right, ri.clone())));
        let (ps, ph, _) = pick_scale(|sc_scale| est_chunk(&li, &ri, sc_scale), safe_h);
        let furi_sc = any_furigana_dict(&sc);
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "auto_split", ps, furi_sc, ph, safe_h).split(idx, n_parts),
                &[("render_mode", PyValue::Str("vertical_stack".to_owned()))],
            ),
        );
        out.push(sc);
    }
    Ok(out)
}

// ---------------------------------------------------------------- grammar

fn solve_grammar(scene: &PyDict, aspect: Aspect) -> R<Vec<PyDict>> {
    let furi = any_furigana_dict(scene);
    let parts = seq_items(scene.get("parts"))?;
    let result = scene.get("result");
    let note_truthy = tr(scene, "note");
    let note = text_of(scene.get("note"));
    let title_truthy = tr(scene, "title");
    let title = text_of(scene.get("title"));
    let safe = if aspect == Aspect::Wide {
        SAFE_16X9
    } else {
        SHORTS_SAFE_9X16
    };
    let box_w = (safe.width - 40) as f64;

    let est = |scale: f64| -> Num {
        let base_pill_font = if aspect == Aspect::Wide { 74.0 } else { 48.0 };
        let title_h = if title_truthy {
            let title_font = if aspect == Aspect::Wide { 52.0 } else { 48.0 };
            fl(est_px(&title, title_font * scale, box_w)).add(Num::Int(24))
        } else {
            Num::Int(0)
        };
        let mut row_w = 0.0_f64;
        let mut rows: i64 = 1;
        let mut pill_h = 0.0_f64;
        for p in &parts {
            let (txt, label) = match p {
                PyValue::Dict(d) => (
                    text_of(d.get("text")),
                    d.get("label").filter(|v| v.truthy()),
                ),
                other => (py_str(other).into_owned(), None),
            };
            let w = visual_char_units(&txt) * base_pill_font * scale + 76.0;
            let mut ph = est_px(&txt, base_pill_font * scale, box_w - 60.0) + 44.0;
            if let Some(lbl) = label {
                ph += est_px(&text_of(Some(lbl)), 26.0 * scale, max_f(180.0, w)) + 10.0;
            }
            pill_h = max_f(pill_h, ph);
            if row_w > 0.0 && row_w + w + 48.0 > box_w {
                rows += 1;
                row_w = w;
            } else {
                row_w += w + 48.0;
            }
        }
        let mut total = title_h.add(fl(rows as f64 * (pill_h + 18.0)));
        if let Some(PyValue::Dict(r)) = result {
            if tr(r, "text") {
                let font = if aspect == Aspect::Wide { 76.0 } else { 52.0 };
                total = total.add(fl(est_px(
                    &text_of(r.get("text")),
                    font * scale,
                    box_w - 80.0,
                ) + 64.0));
            }
        }
        if note_truthy {
            let font = if aspect == Aspect::Wide { 38.0 } else { 32.0 };
            total = total.add(fl(est_px(&note, font * scale, box_w - 40.0) + 34.0));
        }
        total
    };

    let (scale, est_v, _) = pick_scale(est, safe.height);
    let strategy = if aspect == Aspect::Tall {
        "pinned_top"
    } else {
        "horizontal_formula"
    };
    // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
    let mut sc = scene.clone();
    sc.insert(
        "layout",
        layout_meta(
            MetaParams::new(aspect, strategy, scale, furi, est_v, safe.height),
            &[],
        ),
    );
    Ok(vec![sc])
}

// ---------------------------------------------------------------- email

fn solve_email(scene: &PyDict, aspect: Aspect) -> R<Vec<PyDict>> {
    let furi = any_furigana_dict(scene);
    let body = seq_items(scene.get("body"))?;
    let sig = seq_items(scene.get("signature"))?;
    let callout = scene.get("callout");
    let callout_truthy = callout.is_some_and(PyValue::truthy);
    let header_count = ["to", "cc", "bcc", "subject", "attachment"]
        .iter()
        .filter(|k| tr(scene, k))
        .count() as i64;

    if aspect == Aspect::Wide {
        let est_16 = |chunk: &[PyValue], include_sig: bool, scale: f64| -> Num {
            let h_rows = if header_count > 2 {
                (header_count + 1) / 2
            } else {
                header_count
            };
            let mut h = Num::Int(64 + h_rows * 48);
            let body_w = if callout_truthy { 780.0 } else { 1140.0 };
            for b in chunk {
                h = h.add(Num::Int(12).add(fl(est_px(&email_body_text(b), 36.0 * scale, body_w))));
            }
            if include_sig && !sig.is_empty() {
                let mut sum = 0.0_f64;
                for s in &sig {
                    sum += est_px(&text_of(Some(s)), 28.0 * scale, body_w) + 4.0;
                }
                h = h.add(Num::Int(24).add(fl(sum)));
            }
            h.add(Num::Int(56))
        };

        let (scale, est_h, _) = pick_scale(|s| est_16(&body, true, s), SAFE_16X9.height);
        if body.len() <= 5 {
            let focus_val = focus_or(scene, first_tag(&body), "body");
            // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
            let mut sc = scene.clone();
            // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
            sc.insert("focus", focus_val.clone());
            sc.insert(
                "layout",
                layout_meta(
                    MetaParams::new(aspect, "focus_zoom", scale, furi, est_h, SAFE_16X9.height),
                    &[("focus_section", focus_val)],
                ),
            );
            return Ok(vec![sc]);
        }

        // Email dài trên 16:9 (> 5 dòng body): tách 2 cảnh để chữ body >= 34 px
        let chunk_size = body.len().div_ceil(2);
        let chunks: Vec<Vec<PyValue>> = body.chunks(chunk_size).map(<[PyValue]>::to_vec).collect();
        let cue = int_field(scene, "cue", 0)?;
        let until = int_field(scene, "until_cue", cue)?;
        let mut slices = allocate_cue_slices(cue, until, chunks.len() as i64)?;
        // Ưu tiên tách tại atLine của dòng body đầu đoạn 2 khi có
        if chunks.len() == 2 {
            if let Some(PyValue::Dict(first)) = chunks[1].first() {
                if let Some(at) = first.get("atLine").and_then(PyValue::as_int_or_bool) {
                    let split_cue = if at >= cue {
                        at
                    } else {
                        cue.saturating_add(at)
                    };
                    if cue < split_cue && split_cue <= until {
                        slices = vec![(cue, split_cue - 1), (split_cue, until)];
                    }
                }
            }
        }
        let n = chunks.len();
        let mut out = Vec::with_capacity(n);
        for (idx, ch) in chunks.iter().enumerate() {
            let (s, e) = slices[idx];
            // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
            let mut sc = scene.clone();
            sc.insert("cue", PyValue::Int(s));
            sc.insert("until_cue", PyValue::Int(e));
            update_anchor(&mut sc, idx, n, s, e)?;
            // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
            sc.insert("body", PyValue::List(ch.clone()));
            let is_last = idx == n - 1;
            if !is_last {
                sc.remove("signature");
                sc.remove("callout");
            }
            let focus_val = if idx == 0 && tr(scene, "focus") {
                scene.get("focus").cloned().unwrap_or(PyValue::None)
            } else {
                or_default(first_tag(ch), "body")
            };
            // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
            sc.insert("focus", focus_val.clone());
            let (p_scale, p_h, _) = pick_scale(|s| est_16(ch, is_last, s), SAFE_16X9.height);
            let furi_sc = any_furigana_dict(&sc);
            sc.insert(
                "layout",
                layout_meta(
                    MetaParams::new(
                        aspect,
                        "focus_zoom",
                        p_scale,
                        furi_sc,
                        p_h,
                        SAFE_16X9.height,
                    )
                    .split(idx, n),
                    &[("focus_section", focus_val)],
                ),
            );
            out.push(sc);
        }
        return Ok(out);
    }

    // 9:16 Shorts: Focus-Zoom (xếp dọc callout hoặc tách thành các nhịp)
    let safe_h = SHORTS_SAFE_9X16.height;
    let box_w = (SHORTS_SAFE_9X16.width - 48) as f64;
    let title_truthy = tr(scene, "title");
    let title = text_of(scene.get("title"));
    let est_9 = |chunk: &[PyValue],
                 include_headers: bool,
                 include_sig: bool,
                 include_callout: bool,
                 scale: f64|
     -> Num {
        let mut h = Num::Int(56);
        if title_truthy {
            h = h.add(fl(est_px(&title, 42.0 * scale, box_w) + 18.0));
        }
        if include_headers {
            h = h.add(fl(header_count as f64 * (36.0 * scale + 14.0)));
        }
        for b in chunk {
            h = h.add(Num::Int(10).add(fl(est_px(
                &email_body_text(b),
                28.0 * scale,
                box_w - 76.0,
            ))));
        }
        if include_sig && !sig.is_empty() {
            let mut sum = 0.0_f64;
            for s in &sig {
                sum += est_px(&text_of(Some(s)), 22.0 * scale, box_w - 32.0) + 4.0;
            }
            h = h.add(Num::Int(24).add(fl(sum)));
        }
        if include_callout {
            if let Some(PyValue::Dict(c)) = callout {
                h = h.add(Num::Int(40));
                for k in ["badge", "bad", "good", "note"] {
                    if tr(c, k) {
                        h = h.add(fl(
                            26.0 + est_px(&text_of(c.get(k)), 26.0 * scale, box_w - 48.0)
                        ));
                    }
                }
            }
        }
        h.add(Num::Int(44))
    };

    let (scale, est_v, fits) = pick_scale(|s| est_9(&body, true, true, callout_truthy, s), safe_h);
    if fits && body.len() <= 5 {
        let focus = scene
            .get("focus")
            .filter(|v| v.truthy())
            .cloned()
            .unwrap_or_else(|| PyValue::Str("body".to_owned()));
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "focus_zoom", scale, furi, est_v, safe_h),
                &[
                    ("callout_position", PyValue::Str("bottom".to_owned())),
                    ("focus_section", focus),
                ],
            ),
        );
        return Ok(vec![sc]);
    }

    // Tách theo nhịp: <= 4 dòng (3 nếu có furigana) mỗi nhịp; callout/chữ ký dời sang nhịp cuối
    let chunk_size = if furi { 3 } else { 4 };
    let chunks: Vec<Vec<PyValue>> = if body.is_empty() {
        vec![Vec::new()]
    } else {
        body.chunks(chunk_size).map(<[PyValue]>::to_vec).collect()
    };
    let cue = int_field(scene, "cue", 0)?;
    let until = int_field(scene, "until_cue", cue)?;
    let slices = allocate_cue_slices(cue, until, chunks.len() as i64)?;
    let n = chunks.len();
    let mut out = Vec::with_capacity(n);
    for (idx, ch) in chunks.iter().enumerate() {
        let (s, e) = slices[idx];
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert("cue", PyValue::Int(s));
        sc.insert("until_cue", PyValue::Int(e));
        update_anchor(&mut sc, idx, n, s, e)?;
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        sc.insert("body", PyValue::List(ch.clone()));
        let is_first = idx == 0;
        let is_last = idx == n - 1;
        if !is_last {
            sc.remove("signature");
            sc.remove("callout");
        }
        if !is_first {
            for hk in ["cc", "bcc", "attachment"] {
                sc.remove(hk);
            }
        }
        let focus_val = if is_first && tr(scene, "focus") {
            scene.get("focus").cloned().unwrap_or(PyValue::None)
        } else {
            let fallback = if is_last && callout_truthy {
                "callout"
            } else {
                "body"
            };
            or_default(first_tag(ch), fallback)
        };
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        sc.insert("focus", focus_val.clone());
        let inc_sig = is_last && !sig.is_empty();
        let inc_callout = is_last && callout_truthy;
        let (p_scale, p_h, _) =
            pick_scale(|s| est_9(ch, is_first, inc_sig, inc_callout, s), safe_h);
        let furi_sc = any_furigana_dict(&sc);
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "focus_zoom", p_scale, furi_sc, p_h, safe_h).split(idx, n),
                &[
                    ("callout_position", PyValue::Str("bottom".to_owned())),
                    ("focus_section", focus_val),
                ],
            ),
        );
        out.push(sc);
    }
    Ok(out)
}

// ---------------------------------------------------------------- VN

/// `_scale_chalk_inks_for_short`: đưa `ink` (phấn) vào vùng an toàn 9:16.
fn scale_chalk_inks_for_short(sc: &mut PyDict) -> R<()> {
    let Some(mut raw) = sc.get("ink").cloned() else {
        return Ok(());
    };
    let mut y_cursor = 0.22_f64;
    match &mut raw {
        PyValue::List(items) => {
            for ik in items.iter_mut() {
                if let PyValue::Dict(d) = ik {
                    scale_one_ink(d, &mut y_cursor)?;
                }
            }
        }
        PyValue::Dict(d) => scale_one_ink(d, &mut y_cursor)?,
        _ => {}
    }
    // insert thay giá trị tại chỗ, giữ nguyên thứ tự khóa như Python.
    sc.insert("ink", raw);
    Ok(())
}

fn scale_one_ink(ik: &mut PyDict, y_cursor: &mut f64) -> R<()> {
    match ik.get("type").and_then(PyValue::as_str) {
        Some("write") => {
            let x = min_f(float_of(ik.get("x"), 0.14)?, 0.14);
            ik.insert("x", PyValue::Float(x));
            let y = py_round(min_f(*y_cursor, 0.56), 3);
            ik.insert("y", PyValue::Float(y));
            let size = py_round(min_f(float_of(ik.get("size"), 0.048)?, 0.046), 3);
            ik.insert("size", PyValue::Float(size));
            *y_cursor += 0.11;
        }
        Some("kanji") => {
            let x = min_f(float_of(ik.get("x"), 0.12)?, 0.18);
            ik.insert("x", PyValue::Float(x));
            let y = min_f(float_of(ik.get("y"), 0.18)?, 0.24);
            ik.insert("y", PyValue::Float(y));
            let size = py_round(min_f(float_of(ik.get("size"), 0.12)?, 0.12), 3);
            ik.insert("size", PyValue::Float(size));
        }
        _ => {}
    }
    Ok(())
}

fn solve_vn(scene: &PyDict, aspect: Aspect) -> R<Vec<PyDict>> {
    // `board` là dict và không rỗng; rỗng hoặc khác dict thì coi như không có (Python: `if not board`).
    let board: Option<&PyDict> = match scene.get("board") {
        Some(PyValue::Dict(d)) if !d.is_empty() => Some(d),
        _ => None,
    };
    let furi = any_furigana_dict(scene);
    let safe = if aspect == Aspect::Wide {
        VN_BOARD_16X9
    } else {
        VN_BOARD_9X16
    };
    let box_w = (safe.width - 56) as f64;
    let tall = aspect == Aspect::Tall;

    let Some(board) = board else {
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        if tall {
            scale_chalk_inks_for_short(&mut sc)?;
        }
        let strategy = if tall {
            "vertical_stack"
        } else {
            "vn_standard"
        };
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, strategy, 1.0, furi, fl(320.0), safe.height),
                &[],
            ),
        );
        return Ok(vec![sc]);
    };

    // 1. Chalkboard
    if board.get("style").and_then(PyValue::as_str) == Some("chalkboard") {
        let title_truthy = tr(board, "title");
        let formula_truthy = tr(board, "formula");
        let meaning_truthy = tr(board, "meaning");
        let note_truthy = tr(board, "note");
        let title = text_of(board.get("title"));
        let formula = text_of(board.get("formula"));
        let meaning = text_of(board.get("meaning"));
        let note = text_of(board.get("note"));
        let est_chalk = |scale: f64| -> Num {
            let mut h = Num::Int(44);
            if title_truthy {
                let font = if tall { 38.0 } else { 42.0 };
                h = h.add(fl(est_px(&title, font * scale, box_w) + 18.0));
            }
            if formula_truthy {
                let font = if tall { 44.0 } else { 54.0 };
                h = h.add(fl(est_px(&formula, font * scale, box_w - 40.0) + 44.0));
            }
            if meaning_truthy {
                let font = if tall { 30.0 } else { 34.0 };
                h = h.add(fl(est_px(&meaning, font * scale, box_w - 20.0) + 20.0));
            }
            if note_truthy {
                let font = if tall { 28.0 } else { 32.0 };
                h = h.add(fl(est_px(&note, font * scale, box_w - 20.0) + 20.0));
            }
            h.add(Num::Int(32))
        };
        let (scale, est_v, _) = pick_scale(est_chalk, safe.height);
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        if tall {
            scale_chalk_inks_for_short(&mut sc)?;
        }
        let strategy = if tall { "pinned_top" } else { "chalkboard" };
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, strategy, scale, furi, est_v, safe.height),
                &[],
            ),
        );
        return Ok(vec![sc]);
    }

    // 2. Drills
    if let Some(PyValue::List(drills)) = board.get("drills") {
        if !drills.is_empty() {
            return solve_vn_drills(scene, board, drills, aspect, furi);
        }
    }

    // 3. Kaiwa
    if let Some(PyValue::List(turns)) = board.get("kaiwa") {
        if !turns.is_empty() {
            // Python chỉ đọc hai lượt đầu (cửa sổ trượt); lượt không phải dict thì AttributeError.
            for k in turns.iter().take(2) {
                dict_of(k)?;
            }
            let title_truthy = tr(board, "title");
            let av_w = if tall { 88.0 } else { 126.0 };
            let est_kaiwa = |scale: f64| -> Num {
                let mut h = Num::Int(if title_truthy { 74 } else { 24 });
                for k in turns.iter().take(2) {
                    let t = text_of(k.as_dict().and_then(|kd| kd.get("text")));
                    let font = if tall { 30.0 } else { 36.0 };
                    let txt_h = est_px(&t, font * scale, box_w - av_w - 44.0) + 30.0;
                    let row = num_max(Num::Int(av_w as i64), fl(txt_h));
                    h = h.add(row.add(Num::Int(16)));
                }
                h.add(Num::Int(32))
            };
            let (scale, est_v, _) = pick_scale(est_kaiwa, safe.height);
            // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
            let mut sc = scene.clone();
            let strategy = if tall {
                "vertical_stack"
            } else {
                "kaiwa_window"
            };
            sc.insert(
                "layout",
                layout_meta(
                    MetaParams::new(aspect, strategy, scale, furi, est_v, safe.height),
                    &[("max_visible", PyValue::Int(2))],
                ),
            );
            return Ok(vec![sc]);
        }
    }

    // 4. Email nhúng trong bảng VN
    if let Some(PyValue::Dict(email)) = board.get("email") {
        let mut sub = PyDict::new();
        sub.insert("template", PyValue::Str("email".to_owned()));
        sub.insert("cue", scene.get("cue").cloned().unwrap_or(PyValue::Int(0)));
        let until = match scene.get("until_cue") {
            // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
            Some(v) => v.clone(),
            None => scene.get("cue").cloned().unwrap_or(PyValue::Int(0)),
        };
        sub.insert("until_cue", until);
        for (k, v) in email.iter() {
            // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
            sub.insert(k, v.clone());
        }
        let solved = solve_email(&sub, aspect)?;
        let layout = solved
            .first()
            .and_then(|s| s.get("layout"))
            .cloned()
            .unwrap_or(PyValue::None);
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert("layout", layout);
        return Ok(vec![sc]);
    }

    // 5. Cards
    if board.get("style").and_then(PyValue::as_str) == Some("cards") {
        if let Some(PyValue::List(rows)) = board.get("rows") {
            return solve_vn_cards(scene, board, rows, aspect, furi);
        }
    }

    // Fallback
    // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
    let mut sc = scene.clone();
    if tall {
        scale_chalk_inks_for_short(&mut sc)?;
    }
    let strategy = if tall { "vertical_stack" } else { "vn_board" };
    let font_scale = if tall && furi { 0.88 } else { 1.0 };
    sc.insert(
        "layout",
        layout_meta(
            MetaParams::new(aspect, strategy, font_scale, furi, fl(480.0), safe.height),
            &[],
        ),
    );
    Ok(vec![sc])
}

/// Bảng `board` (bản sao) với khóa `key` được thay bằng `value`.
fn board_with(sc: &PyDict, key: &str, value: Vec<PyValue>) -> PyDict {
    let mut board = match sc.get("board") {
        // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
        Some(PyValue::Dict(b)) => b.clone(),
        _ => PyDict::new(),
    };
    board.insert(key, PyValue::List(value));
    board
}

fn solve_vn_drills(
    scene: &PyDict,
    board: &PyDict,
    drills: &[PyValue],
    aspect: Aspect,
    furi: bool,
) -> R<Vec<PyDict>> {
    let tall = aspect == Aspect::Tall;
    let title_truthy = tr(board, "title");
    let safe = if tall { VN_BOARD_9X16 } else { VN_BOARD_16X9 };
    let box_w = (safe.width - 56) as f64;
    // Python ước lượng mọi drill; mục không phải dict thì AttributeError.
    let dicts: Vec<PyDict> = drills
        .iter()
        .map(|d| dict_of(d).cloned())
        .collect::<R<Vec<_>>>()?;

    if !tall {
        let col_w = (box_w - 16.0) / 2.0 - 44.0;
        let est_d16 = |scale: f64| -> Num {
            let mut h = Num::Int(if title_truthy { 90 } else { 24 });
            for pair in dicts.chunks(2) {
                let rh = pair
                    .iter()
                    .map(|d| est_px(&drill_text(d, " "), 34.0 * scale, col_w) + 36.0)
                    .fold(f64::NEG_INFINITY, f64::max);
                h = h.add(fl(rh + 16.0));
            }
            h.add(Num::Int(36))
        };
        let (scale, est_v, _) = pick_scale(est_d16, safe.height);
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "grid_2col", scale, furi, est_v, safe.height),
                &[("columns", PyValue::Int(2))],
            ),
        );
        return Ok(vec![sc]);
    }

    // 9:16: 1 cột (vertical stack), tách trang nếu tràn
    let est_d9 = |chunk: &[PyDict], scale: f64| -> Num {
        let mut h = Num::Int(if title_truthy { 74 } else { 24 });
        for d in chunk {
            h = h.add(fl(
                est_px(&drill_text(d, " "), 32.0 * scale, box_w - 84.0) + 36.0
            ));
        }
        h.add(Num::Int(36))
    };
    let (scale, est_v, fits) = pick_scale(|s| est_d9(&dicts, s), safe.height);
    let furi_drill_long = furi
        && dicts
            .iter()
            .any(|d| py_len(&strip_markup(&drill_text(d, ""))) > 16);
    let max_per_page = if furi_drill_long { 3 } else { 4 };
    if fits && drills.len() <= max_per_page {
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "vertical_stack", scale, furi, est_v, safe.height),
                &[("columns", PyValue::Int(1))],
            ),
        );
        return Ok(vec![sc]);
    }

    let chunks: Vec<Vec<PyDict>> = dicts.chunks(max_per_page).map(<[PyDict]>::to_vec).collect();
    let cue = int_field(scene, "cue", 0)?;
    let until = int_field(scene, "until_cue", cue)?;
    let slices = allocate_cue_slices(cue, until, chunks.len() as i64)?;
    let n = chunks.len();
    let mut out = Vec::with_capacity(n);
    for (idx, ch) in chunks.iter().enumerate() {
        let (s, e) = slices[idx];
        let mut sc = remap_vn_lines(scene, s, e)?;
        let n_lines = (seq_items(sc.get("lines"))?.len() as i64).max(1);
        let mut fixed: Vec<PyDict> = Vec::with_capacity(ch.len());
        for item in ch {
            // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
            let mut cp = item.clone();
            shift_line(&mut cp, "atLine", n_lines, s - cue)?;
            shift_line(&mut cp, "answerLine", n_lines, s - cue)?;
            fixed.push(cp);
        }
        let fixed_vals: Vec<PyValue> = fixed.iter().cloned().map(PyValue::Dict).collect();
        let fixed_board = board_with(&sc, "drills", fixed_vals);
        sc.insert("board", PyValue::Dict(fixed_board));
        update_anchor(&mut sc, idx, n, s, e)?;
        let (p_scale, p_h, _) = pick_scale(|sc_scale| est_d9(&fixed, sc_scale), safe.height);
        let furi_sc = any_furigana_dict(&sc);
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "auto_split", p_scale, furi_sc, p_h, safe.height)
                    .split(idx, n),
                &[
                    ("columns", PyValue::Int(1)),
                    ("render_mode", PyValue::Str("vertical_stack".to_owned())),
                ],
            ),
        );
        out.push(sc);
    }
    Ok(out)
}

fn solve_vn_cards(
    scene: &PyDict,
    board: &PyDict,
    rows: &[PyValue],
    aspect: Aspect,
    furi: bool,
) -> R<Vec<PyDict>> {
    let tall = aspect == Aspect::Tall;
    let title_truthy = tr(board, "title");
    let safe = if tall { VN_BOARD_9X16 } else { VN_BOARD_16X9 };
    let box_w = (safe.width - 56) as f64;
    // Python ước lượng mọi hàng; hàng không phải dict thì AttributeError.
    let row_dicts: Vec<PyDict> = rows
        .iter()
        .map(|r| dict_of(r).cloned())
        .collect::<R<Vec<_>>>()?;

    let est_cards = |chunk: &[PyDict], scale: f64| -> Num {
        let mut h = Num::Int(if title_truthy { 84 } else { 24 });
        for rd in chunk {
            let jp_font = if tall { 32.0 } else { 46.0 };
            let jp_h = est_px(&text_of(rd.get("jp")), jp_font * scale, box_w - 110.0);
            let vi_h = if tall && tr(rd, "vi") {
                est_px(&text_of(rd.get("vi")), 24.0 * scale, box_w - 110.0)
            } else {
                0.0
            };
            let row = num_max(Num::Int(66), fl(jp_h + vi_h + 26.0));
            h = h.add(row.add(Num::Int(12)));
        }
        h.add(Num::Int(32))
    };

    let (scale, est_v, fits) = pick_scale(|s| est_cards(&row_dicts, s), safe.height);
    if !tall || (fits && rows.len() <= 4) {
        let strategy = if tall { "vertical_stack" } else { "cards" };
        // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
        let mut sc = scene.clone();
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, strategy, scale, furi, est_v, safe.height),
                &[],
            ),
        );
        return Ok(vec![sc]);
    }

    let page_size = if furi { 3 } else { 4 };
    let chunks: Vec<Vec<PyDict>> = row_dicts
        .chunks(page_size)
        .map(<[PyDict]>::to_vec)
        .collect();
    let cue = int_field(scene, "cue", 0)?;
    let until = int_field(scene, "until_cue", cue)?;
    let slices = allocate_cue_slices(cue, until, chunks.len() as i64)?;
    let n = chunks.len();
    let mut out = Vec::with_capacity(n);
    for (idx, ch) in chunks.iter().enumerate() {
        let (s, e) = slices[idx];
        let mut sc = remap_vn_lines(scene, s, e)?;
        let n_lines = (seq_items(sc.get("lines"))?.len() as i64).max(1);
        let mut fixed: Vec<PyDict> = Vec::with_capacity(ch.len());
        for r in ch {
            // CLONE_REASON: lấy bản sở hữu từ bảng mượn để dựng kết quả (Python giữ tham chiếu, Rust cần bản riêng).
            let mut cp = r.clone();
            shift_line(&mut cp, "atLine", n_lines, s - cue)?;
            fixed.push(cp);
        }
        let fixed_vals: Vec<PyValue> = fixed.iter().cloned().map(PyValue::Dict).collect();
        let fixed_board = board_with(&sc, "rows", fixed_vals);
        sc.insert("board", PyValue::Dict(fixed_board));
        update_anchor(&mut sc, idx, n, s, e)?;
        let (p_scale, p_h, _) = pick_scale(|sc_scale| est_cards(&fixed, sc_scale), safe.height);
        let furi_sc = any_furigana_dict(&sc);
        sc.insert(
            "layout",
            layout_meta(
                MetaParams::new(aspect, "auto_split", p_scale, furi_sc, p_h, safe.height)
                    .split(idx, n),
                &[("render_mode", PyValue::Str("vertical_stack".to_owned()))],
            ),
        );
        out.push(sc);
    }
    Ok(out)
}

// ---------------------------------------------------------------- generic

fn solve_generic(scene: &PyDict, aspect: Aspect) -> R<Vec<PyDict>> {
    let furi = any_furigana_dict(scene);
    let tall = aspect == Aspect::Tall;
    let safe = if tall { SHORTS_SAFE_9X16 } else { SAFE_16X9 };
    let template = scene.get("template").and_then(PyValue::as_str);
    let scale = if tall && furi { 0.88 } else { 1.0 };
    let strategy = if tall { "vertical_stack" } else { "standard" };
    let meta = layout_meta(
        MetaParams::new(
            aspect,
            strategy,
            scale,
            furi,
            fl(safe.height as f64 * 0.72),
            safe.height,
        ),
        &[],
    );
    // CLONE_REASON: `copy.deepcopy(scene)` của Python: cảnh đầu ra là bản riêng, đầu vào không bị sửa.
    let mut sc = scene.clone();
    // `dialogue` đã dùng `layout` cho "bubbles" | "timeline", nên metadata giải bố cục đặt ở `layout_meta`.
    if template == Some("dialogue") {
        sc.insert("layout_meta", meta);
    } else {
        sc.insert("layout", meta);
    }
    Ok(vec![sc])
}

// ---------------------------------------------------------------- API công khai

/// `LayoutSolver` của Python: giải bố cục cho một khung hình (`16:9` hoặc `9:16`).
#[derive(Debug, Clone, Copy)]
pub struct LayoutSolver {
    aspect: Aspect,
}

impl LayoutSolver {
    /// # Errors
    ///
    /// [`VislibError::PyValueError`] khi `aspect` không phải `"16:9"` hoặc `"9:16"` (thông điệp như Python).
    pub fn new(aspect: &str) -> R<Self> {
        let aspect = match aspect {
            "16:9" => Aspect::Wide,
            "9:16" => Aspect::Tall,
            other => {
                return Err(VislibError::PyValueError(format!(
                    "Unsupported aspect {}; expected '16:9' or '9:16'",
                    py_repr_str(other)
                )))
            }
        };
        Ok(LayoutSolver { aspect })
    }

    /// `solve_scene(scene)`: một cảnh thành một hoặc nhiều cảnh (auto-split).
    ///
    /// # Errors
    ///
    /// - [`VislibError::Unsupported`] khi đầu vào sai kiểu theo D-A, hoặc cắt cue vượt số cue theo D-B.
    /// - [`VislibError::PyTypeError`] khi đầu vào sai kiểu mà Python cũng ném (`TypeError`/`AttributeError`).
    pub fn solve_scene(&self, scene: &PyValue) -> R<Vec<PyValue>> {
        reject_unsupported(scene)?;
        let d = dict_of(scene)?;
        let out = match d.get("template").and_then(PyValue::as_str) {
            Some("compare") => solve_compare(d, self.aspect)?,
            Some("grammar") => solve_grammar(d, self.aspect)?,
            Some("email") => solve_email(d, self.aspect)?,
            Some("vn") => solve_vn(d, self.aspect)?,
            _ => solve_generic(d, self.aspect)?,
        };
        Ok(out.into_iter().map(PyValue::Dict).collect())
    }

    /// `solve_scenes(scenes)`: nối kết quả của từng cảnh.
    ///
    /// # Errors
    ///
    /// Như [`LayoutSolver::solve_scene`]; không lặp được (không phải list/tuple) → `TypeError`.
    pub fn solve_scenes(&self, scenes: &PyValue) -> R<Vec<PyValue>> {
        reject_unsupported(scenes)?;
        let items = match scenes {
            PyValue::List(items) | PyValue::Tuple(items) => items,
            other => {
                return Err(VislibError::type_error(format!(
                    "'{}' object is not iterable",
                    other.type_name()
                )))
            }
        };
        let mut out = Vec::new();
        for sc in items {
            out.extend(self.solve_scene(sc)?);
        }
        Ok(out)
    }
}
