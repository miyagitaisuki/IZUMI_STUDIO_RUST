//! `boards.py`: 13 hàm dựng bảng, cảnh mẫu và phấn (line_cut ink) cho `make_visuals.py`.
//!
//! Mức sàn là Python (golden `vislib_core/boards/`): kết quả **bằng tuyệt đối** (giá trị, kiểu số, thứ tự khóa),
//! và đầu vào làm Python ném ngoại lệ thì Rust trả `Err` cùng loại (D2). Đầu vào là [`PyValue`] vì bài gọi
//! các hàm này với tuple, dict, chuỗi, số tuỳ ý (H3, H8, H12).
//!
//! Lối vào chung là [`call`] (tên hàm + đối số vị trí + đối số tên, như một op của `visuals.ops.json`); bộ phát
//! lại 4.4 dùng đúng lối này. [`chalk`] có thêm lối gọi trực tiếp.

use std::borrow::Cow;

use crate::error::VislibError;
use crate::guardrails::check_ink_text;
use crate::py::seq::owned;
use crate::py::{
    dict_update, py_float, py_index, py_iter, py_len, py_round, unpack_at_least, unpack_exact,
    PyDict, PyValue,
};

/// Giá trị mặc định của một tham số Python.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Def {
    /// Tham số bắt buộc.
    Required,
    /// `=None`.
    None,
    /// `=False`.
    False,
    /// `="..."`.
    Str(&'static str),
}

impl Def {
    fn value(self) -> Option<PyValue> {
        match self {
            Def::Required => None,
            Def::None => Some(PyValue::None),
            Def::False => Some(PyValue::Bool(false)),
            Def::Str(s) => Some(PyValue::from(s)),
        }
    }
}

type Params = &'static [(&'static str, Def)];

use Def::{False as F, None as N, Required as R, Str as S};

/// Chữ ký Python của 12 hàm có tham số tên (`chalk(*items)` xử lý riêng).
const SIGNATURES: &[(&str, Params)] = &[
    ("cards", &[("title", R), ("items", R), ("tilt", F)]),
    (
        "doc",
        &[
            ("kind", R),
            ("lines", R),
            ("marks", R),
            ("stamps", N),
            ("decision", N),
        ],
    ),
    (
        "chalkboard",
        &[
            ("title", R),
            ("formula", R),
            ("meaning", N),
            ("note", N),
            ("rows", N),
        ],
    ),
    ("reveal_rows", &[("title", R), ("rows", R)]),
    (
        "kaiwa",
        &[("title", R), ("turns", R), ("reveal", F), ("photos", N)],
    ),
    (
        "drills",
        &[("title", R), ("items", R), ("mode", S("attach"))],
    ),
    (
        "compare",
        &[
            ("title", R),
            ("left_title", R),
            ("left_items", R),
            ("right_title", R),
            ("right_items", R),
            ("left_tone", S("sky")),
            ("right_tone", S("sun")),
            ("wrong", N),
            ("left_style", N),
            ("right_style", N),
        ],
    ),
    (
        "email",
        &[
            ("title", R),
            ("to", R),
            ("subject", R),
            ("body", R),
            ("window_title", S("新規メール")),
            ("cc", N),
            ("bcc", N),
            ("attachment", N),
            ("signature", N),
            ("focus", N),
            ("badges", N),
            ("callout", N),
        ],
    ),
    (
        "grammar",
        &[
            ("title", R),
            ("parts", R),
            ("join", S("+")),
            ("result", N),
            ("note", N),
            ("background", N),
        ],
    ),
    (
        "chart",
        &[
            ("title", R),
            ("items", R),
            ("kind", S("bar")),
            ("highlight", N),
            ("unit", N),
        ],
    ),
    (
        "title_card",
        &[
            ("title", R),
            ("subtitle", N),
            ("tone", N),
            ("background", N),
        ],
    ),
    ("image_scene", &[("title", R), ("images", R)]),
];

/// Tên 13 hàm công khai của `boards.py`, theo thứ tự trong file Python.
pub const FUNCTIONS: &[&str] = &[
    "cards",
    "doc",
    "chalkboard",
    "reveal_rows",
    "kaiwa",
    "drills",
    "compare",
    "email",
    "grammar",
    "chart",
    "title_card",
    "image_scene",
    "chalk",
];

/// Gọi hàm `boards.<name>(*args, **kwargs)`.
///
/// Ownership: mượn đầu vào, trả cây [`PyValue`] sở hữu mới (Python đặt chính đối tượng đầu vào vào kết quả;
/// Rust sao). Complexity: O(kích thước đầu vào).
///
/// # Errors
///
/// - `TypeError` khi gán tham số sai như Python (thiếu, thừa, trùng, tên lạ) hoặc đầu vào sai kiểu;
/// - `ValueError`/`IndexError`/`KeyError` đúng chỗ Python ném (unpack, `x[i]`, `float()`, chữ phấn cấm);
/// - [`VislibError::Unsupported`] khi `name` không phải hàm của `boards` hoặc đầu vào ngoài phạm vi D7.
pub fn call(name: &str, args: &[PyValue], kwargs: &PyDict) -> Result<PyValue, VislibError> {
    if name == "chalk" {
        if let Some(k) = kwargs.keys().next() {
            return Err(VislibError::type_error(format!(
                "chalk() got an unexpected keyword argument '{k}'"
            )));
        }
        return chalk(args).map(PyValue::List);
    }
    let params = SIGNATURES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|(_, p)| *p)
        .ok_or_else(|| VislibError::unsupported(format!("boards.{name} không tồn tại")))?;
    let bound = bind(name, params, args, kwargs)?;
    let p: Vec<&PyValue> = bound.iter().map(AsRef::as_ref).collect();
    let arity = || VislibError::unsupported(format!("chữ ký nội bộ của boards.{name} lệch"));
    match (name, p.as_slice()) {
        ("cards", [title, items, tilt]) => cards(title, items, tilt),
        ("doc", [kind, lines, marks, stamps, decision]) => {
            doc(kind, lines, marks, stamps, decision)
        }
        ("chalkboard", [title, formula, meaning, note, rows]) => {
            chalkboard(title, formula, meaning, note, rows)
        }
        ("reveal_rows", [title, rows]) => reveal_rows(title, rows).map(PyValue::Dict),
        ("kaiwa", [title, turns, reveal, photos]) => kaiwa(title, turns, reveal, photos),
        ("drills", [title, items, mode]) => drills(title, items, mode),
        ("compare", args) => compare(args).ok_or_else(arity)?,
        ("email", args) => email(args).ok_or_else(arity)?,
        ("grammar", [title, parts, join, result, note, background]) => {
            grammar(title, parts, join, result, note, background)
        }
        ("chart", [title, items, kind, highlight, unit]) => {
            chart(title, items, kind, highlight, unit)
        }
        ("title_card", [title, subtitle, tone, background]) => {
            Ok(title_card(title, subtitle, tone, background))
        }
        ("image_scene", [title, images]) => image_scene(title, images),
        _ => Err(arity()),
    }
}

/// Gán `args`/`kwargs` vào tham số như CPython; tham số thiếu lấy mặc định.
fn bind<'a>(
    name: &str,
    params: Params,
    args: &'a [PyValue],
    kwargs: &'a PyDict,
) -> Result<Vec<Cow<'a, PyValue>>, VislibError> {
    if args.len() > params.len() {
        return Err(VislibError::type_error(format!(
            "{name}() takes {} positional arguments but {} were given",
            params.len(),
            args.len()
        )));
    }
    let mut slots: Vec<Option<&'a PyValue>> = vec![None; params.len()];
    for (slot, arg) in slots.iter_mut().zip(args) {
        *slot = Some(arg);
    }
    for (key, value) in kwargs.iter() {
        let idx = params.iter().position(|(p, _)| *p == key).ok_or_else(|| {
            VislibError::type_error(format!(
                "{name}() got an unexpected keyword argument '{key}'"
            ))
        })?;
        match slots.get_mut(idx) {
            Some(slot @ None) => *slot = Some(value),
            _ => {
                return Err(VislibError::type_error(format!(
                    "{name}() got multiple values for argument '{key}'"
                )));
            }
        }
    }
    slots
        .into_iter()
        .zip(params)
        .map(|(slot, (pname, default))| match slot {
            Some(v) => Ok(Cow::Borrowed(v)),
            None => default.value().map(Cow::Owned).ok_or_else(|| {
                VislibError::type_error(format!(
                    "{name}() missing required positional argument: '{pname}'"
                ))
            }),
        })
        .collect()
}

fn dict<const N: usize>(pairs: [(&str, PyValue); N]) -> PyDict {
    pairs.into_iter().collect()
}

/// `rest and rest[0] is not None` / `len(rest) >= 2 and rest[1] is not None`.
fn rest_not_none(items: &[PyValue], idx: usize) -> Option<&PyValue> {
    items.get(idx).filter(|v| !v.is_none())
}

/// `rest and rest[0]` (giá trị đúng theo truthiness).
fn rest_truthy(items: &[PyValue], idx: usize) -> Option<&PyValue> {
    items.get(idx).filter(|v| v.truthy())
}

fn list_of(items: Vec<PyDict>) -> PyValue {
    PyValue::List(items.into_iter().map(PyValue::Dict).collect())
}

/// `cards(title, items, tilt=False)`: bảng thẻ (`style: 'cards'`).
fn cards(title: &PyValue, items: &PyValue, tilt: &PyValue) -> Result<PyValue, VislibError> {
    let mut rows = Vec::new();
    for item in py_iter(items)?.iter() {
        let parts = unpack_exact(item, 4)?;
        if let [jp, vi, icon, at] = parts.as_ref() {
            let mut row = dict([("jp", owned(jp)), ("vi", owned(vi)), ("at", owned(at))]);
            if icon.truthy() {
                row.insert("icon", owned(icon));
            }
            rows.push(row);
        }
    }
    let mut out = PyDict::with_capacity(4);
    if tilt.truthy() {
        out.insert("tilt", PyValue::Bool(true));
    }
    out.insert("title", owned(title));
    out.insert("style", PyValue::from("cards"));
    out.insert("rows", list_of(rows));
    Ok(PyValue::Dict(out))
}

/// `doc(kind, lines, marks, stamps=None, decision=None)`: bảng văn bản giấy (`board.document`).
fn doc(
    kind: &PyValue,
    lines: &PyValue,
    marks: &PyValue,
    stamps: &PyValue,
    decision: &PyValue,
) -> Result<PyValue, VislibError> {
    let mut out_lines = Vec::new();
    for ln in py_iter(lines)?.iter() {
        if let PyValue::Str(_) = ln {
            out_lines.push(dict([("text", owned(ln))]));
            continue;
        }
        let parts = unpack_at_least(ln, 2)?;
        if let [lid, text, rest @ ..] = parts.as_ref() {
            let mut d = dict([("text", owned(text))]);
            if lid.truthy() {
                d.insert("id", owned(lid));
            }
            if let Some(opts) = rest.first() {
                dict_update(&mut d, opts)?;
            }
            out_lines.push(d);
        }
    }
    let mut out_marks = Vec::new();
    for m in py_iter(marks)?.iter() {
        let parts = unpack_exact(m, 3)?;
        if let [t, l, c] = parts.as_ref() {
            out_marks.push(dict([
                ("target", owned(t)),
                ("label", owned(l)),
                ("at", owned(c)),
            ]));
        }
    }
    let mut d = dict([
        ("kind", owned(kind)),
        ("lines", list_of(out_lines)),
        ("marks", list_of(out_marks)),
    ]);
    if stamps.truthy() {
        let labels = dict([("id", PyValue::from("stamps")), ("labels", owned(stamps))]);
        d.insert("stamps", PyValue::Dict(labels));
    }
    if decision.truthy() {
        let labels = dict([
            ("id", PyValue::from("decision")),
            ("labels", owned(decision)),
        ]);
        d.insert("decision", PyValue::Dict(labels));
    }
    Ok(PyValue::Dict(dict([("document", PyValue::Dict(d))])))
}

/// `chalkboard(title, formula, meaning=None, note=None, rows=None)`: bảng công thức ngữ pháp.
fn chalkboard(
    title: &PyValue,
    formula: &PyValue,
    meaning: &PyValue,
    note: &PyValue,
    rows: &PyValue,
) -> Result<PyValue, VislibError> {
    let mut b = dict([
        ("style", PyValue::from("chalkboard")),
        ("title", owned(title)),
        ("formula", owned(formula)),
    ]);
    if meaning.truthy() {
        b.insert("meaning", owned(meaning));
    }
    if note.truthy() {
        b.insert("note", owned(note));
    }
    if rows.truthy() {
        b.update(reveal_rows(title, rows)?);
    }
    Ok(PyValue::Dict(b))
}

/// `reveal_rows(title, rows)`: bảng hiện từng dòng khi câu thoại tới.
fn reveal_rows(title: &PyValue, rows: &PyValue) -> Result<PyDict, VislibError> {
    let mut out = Vec::new();
    for r in py_iter(rows)?.iter() {
        let parts = unpack_exact(r, 3)?;
        if let [text, to, at] = parts.as_ref() {
            let mut row = dict([("jp", owned(text)), ("at", owned(at))]);
            if to.truthy() {
                row.insert("to", owned(to));
            }
            out.push(row);
        }
    }
    Ok(dict([
        ("title", owned(title)),
        ("rows", list_of(out)),
        ("reveal", PyValue::Bool(true)),
    ]))
}

/// `kaiwa(title, turns, reveal=False, photos=None)`: hội thoại hai người trong cảnh VN.
fn kaiwa(
    title: &PyValue,
    turns: &PyValue,
    reveal: &PyValue,
    photos: &PyValue,
) -> Result<PyValue, VislibError> {
    let mut rows = Vec::new();
    for item in py_iter(turns)?.iter() {
        let parts = unpack_at_least(item, 3)?;
        if let [who, text, vi, rest @ ..] = parts.as_ref() {
            let mut row = dict([
                ("who", owned(who)),
                ("text", owned(text)),
                ("vi", owned(vi)),
            ]);
            if let Some(at) = rest_not_none(rest, 0) {
                row.insert("at", owned(at));
            }
            rows.push(row);
        }
    }
    let mut board = dict([("title", owned(title)), ("kaiwa", list_of(rows))]);
    if reveal.truthy() {
        board.insert("reveal", PyValue::Bool(true));
    }
    if photos.truthy() {
        let mut out = Vec::new();
        for ph in py_iter(photos)?.iter() {
            let parts = unpack_exact(ph, 3)?;
            if let [src, cap, at] = parts.as_ref() {
                out.push(dict([
                    ("src", owned(src)),
                    ("caption", owned(cap)),
                    ("at", owned(at)),
                ]));
            }
        }
        board.insert("photos", list_of(out));
    }
    Ok(PyValue::Dict(board))
}

/// `drills(title, items, mode="attach")`: bảng luyện tập động.
fn drills(title: &PyValue, items: &PyValue, mode: &PyValue) -> Result<PyValue, VislibError> {
    let mut out = Vec::new();
    for it in py_iter(items)?.iter() {
        if let PyValue::Dict(src) = it {
            let mut row = src.iter().map(|(k, v)| (k, owned(v))).collect::<PyDict>();
            if let (Some(prompt), false) = (src.get("prompt"), src.contains_key("word")) {
                row.insert("word", owned(prompt));
            }
            if let (Some(answer), false) = (src.get("answer"), src.contains_key("tail")) {
                row.insert("tail", owned(answer));
            }
            out.push(row);
            continue;
        }
        let parts = unpack_at_least(it, 2)?;
        if let [prompt, answer, rest @ ..] = parts.as_ref() {
            let mut row = dict([
                ("prompt", owned(prompt)),
                ("answer", owned(answer)),
                ("word", owned(prompt)),
                ("tail", owned(answer)),
                ("mode", owned(mode)),
            ]);
            if let Some(at) = rest_not_none(rest, 0) {
                row.insert("at", owned(at));
            }
            if let Some(answer_at) = rest_not_none(rest, 1) {
                row.insert("answerAt", owned(answer_at));
            }
            out.push(row);
        }
    }
    Ok(PyValue::Dict(dict([
        ("title", owned(title)),
        ("drills", list_of(out)),
        ("mode", owned(mode)),
    ])))
}

/// `compare(title, left_title, left_items, right_title, right_items, left_tone="sky", right_tone="sun",
/// wrong=None, left_style=None, right_style=None)`. `None` khi số tham số đã gán lệch chữ ký (không xảy ra).
fn compare(p: &[&PyValue]) -> Option<Result<PyValue, VislibError>> {
    let [title, left_title, left_items, right_title, right_items, left_tone, right_tone, wrong, left_style, right_style] =
        p
    else {
        return None;
    };
    Some(compare_bound(
        title,
        left_title,
        left_items,
        right_title,
        right_items,
        [left_tone, right_tone, wrong, left_style, right_style],
    ))
}

fn compare_bound(
    title: &PyValue,
    left_title: &PyValue,
    left_items: &PyValue,
    right_title: &PyValue,
    right_items: &PyValue,
    [left_tone, right_tone, wrong, left_style, right_style]: [&PyValue; 5],
) -> Result<PyValue, VislibError> {
    {
        // `list(left_items)` được tính trước `list(right_items)` (thứ tự đánh giá dict literal).
        let left_list = PyValue::List(py_iter(left_items)?.into_owned());
        let right_list = PyValue::List(py_iter(right_items)?.into_owned());
        let mut left = dict([
            ("title", owned(left_title)),
            ("items", left_list),
            ("tone", owned(left_tone)),
        ]);
        let mut right = dict([
            ("title", owned(right_title)),
            ("items", right_list),
            ("tone", owned(right_tone)),
        ]);
        if left_style.truthy() {
            left.insert("style", owned(left_style));
        }
        if right_style.truthy() {
            right.insert("style", owned(right_style));
        }
        let mut scene = dict([
            ("template", PyValue::from("compare")),
            ("title", owned(title)),
            ("left", PyValue::Dict(left)),
            ("right", PyValue::Dict(right)),
        ]);
        if wrong.truthy() {
            scene.insert("wrong", owned(wrong));
        }
        Ok(PyValue::Dict(scene))
    }
}

/// `email(title, to, subject, body, window_title="新規メール", cc=None, bcc=None, attachment=None,
/// signature=None, focus=None, badges=None, callout=None)`. `None` khi số tham số lệch chữ ký.
fn email(p: &[&PyValue]) -> Option<Result<PyValue, VislibError>> {
    let [title, to, subject, body, window_title, optional @ ..] = p else {
        return None;
    };
    let names = [
        "cc",
        "bcc",
        "attachment",
        "signature",
        "focus",
        "badges",
        "callout",
    ];
    if optional.len() != names.len() {
        return None;
    }
    Some(email_bound(
        [title, to, subject, body, window_title],
        &names,
        optional,
    ))
}

fn email_bound(
    [title, to, subject, body, window_title]: [&PyValue; 5],
    names: &[&str],
    optional: &[&PyValue],
) -> Result<PyValue, VislibError> {
    {
        let mut parsed = Vec::new();
        for item in py_iter(body)?.iter() {
            if let PyValue::Dict(_) = item {
                parsed.push(owned(item));
                continue;
            }
            let parts = unpack_at_least(item, 3)?;
            if let [tag, text, tone, rest @ ..] = parts.as_ref() {
                let mut row = dict([
                    ("tag", owned(tag)),
                    ("text", owned(text)),
                    ("tone", owned(tone)),
                ]);
                if let Some(at_line) = rest_not_none(rest, 0) {
                    row.insert("atLine", owned(at_line));
                }
                parsed.push(PyValue::Dict(row));
            }
        }
        let mut scene = dict([
            ("template", PyValue::from("email")),
            ("title", owned(title)),
            ("windowTitle", owned(window_title)),
            ("to", owned(to)),
            ("subject", owned(subject)),
            ("body", PyValue::List(parsed)),
        ]);
        for (name, value) in names.iter().zip(optional) {
            if value.truthy() {
                scene.insert(*name, owned(value));
            }
        }
        Ok(PyValue::Dict(scene))
    }
}

/// `grammar(title, parts, join="+", result=None, note=None, background=None)`: cảnh phân tích ngữ pháp.
fn grammar(
    title: &PyValue,
    parts: &PyValue,
    join: &PyValue,
    result: &PyValue,
    note: &PyValue,
    background: &PyValue,
) -> Result<PyValue, VislibError> {
    let mut parsed = Vec::new();
    for p in py_iter(parts)?.iter() {
        if let PyValue::Dict(_) = p {
            parsed.push(owned(p));
            continue;
        }
        let text = py_index(p, 0)?.into_owned();
        let label = py_index(p, 1)?.into_owned();
        let tone = py_index(p, 2)?.into_owned();
        parsed.push(PyValue::Dict(dict([
            ("text", text),
            ("label", label),
            ("tone", tone),
        ])));
    }
    let mut scene = dict([
        ("template", PyValue::from("grammar")),
        ("title", owned(title)),
        ("parts", PyValue::List(parsed)),
        ("join", owned(join)),
    ]);
    if result.truthy() {
        let value = match result {
            PyValue::Dict(_) => owned(result),
            _ => {
                let text = py_index(result, 0)?.into_owned();
                let label = py_index(result, 1)?.into_owned();
                PyValue::Dict(dict([("text", text), ("label", label)]))
            }
        };
        scene.insert("result", value);
    }
    if note.truthy() {
        scene.insert("note", owned(note));
    }
    if background.truthy() {
        scene.insert("background", owned(background));
    }
    Ok(PyValue::Dict(scene))
}

/// `chart(title, items, kind="bar", highlight=None, unit=None)`: biểu đồ cột/tròn.
fn chart(
    title: &PyValue,
    items: &PyValue,
    kind: &PyValue,
    highlight: &PyValue,
    unit: &PyValue,
) -> Result<PyValue, VislibError> {
    let mut parsed = Vec::new();
    for it in py_iter(items)?.iter() {
        if let PyValue::Dict(_) = it {
            parsed.push(owned(it));
            continue;
        }
        let parts = unpack_at_least(it, 2)?;
        if let [label, value, rest @ ..] = parts.as_ref() {
            let mut row = dict([("label", owned(label)), ("value", owned(value))]);
            if let Some(tone) = rest_truthy(rest, 0) {
                row.insert("tone", owned(tone));
            }
            parsed.push(PyValue::Dict(row));
        }
    }
    let mut scene = dict([
        ("template", PyValue::from("chart")),
        ("title", owned(title)),
        ("kind", owned(kind)),
        ("items", PyValue::List(parsed)),
    ]);
    if !highlight.is_none() {
        scene.insert("highlight", owned(highlight));
    }
    if unit.truthy() {
        scene.insert("unit", owned(unit));
    }
    Ok(PyValue::Dict(scene))
}

/// `title_card(title, subtitle=None, tone=None, background=None)`: thẻ tiêu đề mục.
/// `background` giống `grammar()` (bản Python không có).
fn title_card(
    title: &PyValue,
    subtitle: &PyValue,
    tone: &PyValue,
    background: &PyValue,
) -> PyValue {
    let mut scene = dict([
        ("template", PyValue::from("title")),
        ("title", owned(title)),
    ]);
    if subtitle.truthy() {
        scene.insert("subtitle", owned(subtitle));
    }
    if tone.truthy() {
        scene.insert("tone", owned(tone));
    }
    if background.truthy() {
        scene.insert("background", owned(background));
    }
    PyValue::Dict(scene)
}

/// `image_scene(title, images)`: cảnh trưng bày ảnh.
fn image_scene(title: &PyValue, images: &PyValue) -> Result<PyValue, VislibError> {
    let mut parsed = Vec::new();
    for im in py_iter(images)?.iter() {
        match im {
            PyValue::Dict(_) => parsed.push(owned(im)),
            PyValue::Str(_) => parsed.push(PyValue::Dict(dict([("src", owned(im))]))),
            _ => {
                let parts = unpack_at_least(im, 1)?;
                if let [src, rest @ ..] = parts.as_ref() {
                    let mut row = dict([("src", owned(src))]);
                    if let Some(caption) = rest_truthy(rest, 0) {
                        row.insert("caption", owned(caption));
                    }
                    parsed.push(PyValue::Dict(row));
                }
            }
        }
    }
    Ok(PyValue::Dict(dict([
        ("template", PyValue::from("image")),
        ("title", owned(title)),
        ("images", PyValue::List(parsed)),
    ])))
}

/// `_chalk_time_fields(t)`: số giây cũ, hoặc `TimePoint` / mã câu (`"u04"`, `("u04", 0.2)`).
fn chalk_time_fields(t: &PyValue) -> Result<PyDict, VislibError> {
    let anchored = |anchor: PyDict| {
        dict([
            ("cue", PyValue::Float(0.0)),
            ("anchor_ref", PyValue::Dict(anchor)),
        ])
    };
    Ok(match t {
        PyValue::TimePoint(tp) => anchored(tp.to_dict(None)),
        PyValue::Str(_) => anchored(dict([("utterance_id", owned(t))])),
        PyValue::Tuple(items) => match items.as_slice() {
            [id @ PyValue::Str(_), offset] => anchored(dict([
                ("utterance_id", owned(id)),
                ("offset_s", PyValue::Float(py_float(offset)?)),
            ])),
            _ => dict([("cue", owned(t))]),
        },
        _ => dict([("cue", owned(t))]),
    })
}

/// `len(x)` cho chữ phấn.
fn py_obj_len(text: &PyValue) -> Result<usize, VislibError> {
    match text {
        PyValue::Str(s) => Ok(py_len(s)),
        PyValue::List(v) | PyValue::Tuple(v) => Ok(v.len()),
        PyValue::Dict(d) => Ok(d.len()),
        other => Err(VislibError::type_error(format!(
            "object of type '{}' has no len()",
            other.type_name()
        ))),
    }
}

/// Khoảng cách dọc giữa hai dòng `write` liên tiếp.
pub const CHALK_LINE_STEP: f64 = 0.17;
/// Cỡ chữ phấn tối đa của dòng `write`.
pub const CHALK_MAX_SIZE: f64 = 0.062;

/// `chalk(*items)`: phấn viết trên bảng (line_cut ink), xếp từ trên xuống.
///
/// `items`: `("kanji", text, furigana, t)` hoặc `(<khác>, text, t)`; `t` là số giây, mã câu, `(mã, offset)`
/// hoặc `TimePoint`. Ownership: mượn `items`, trả danh sách dict sở hữu mới. Complexity: O(tổng độ dài chữ).
///
/// # Errors
///
/// `ValueError` với đúng thông điệp [`check_ink_text`] khi chữ `write` có ký tự Yomogi không vẽ được; lỗi
/// unpack/chỉ số/`float()`/`len()` như Python (xem [`call`]).
pub fn chalk(items: &[PyValue]) -> Result<Vec<PyValue>, VislibError> {
    let mut out = Vec::with_capacity(items.len());
    let mut y = 0.2_f64;
    for it in items {
        let first = py_index(it, 0)?;
        if first.py_eq(&PyValue::from("kanji")) {
            let parts = unpack_exact(it, 4)?;
            if let [_, text, furi, t] = parts.as_ref() {
                let mut entry = dict([
                    ("type", PyValue::from("kanji")),
                    ("text", owned(text)),
                    ("furigana", owned(furi)),
                    ("x", PyValue::Float(0.11)),
                    ("y", PyValue::Float(0.24)),
                    ("size", PyValue::Float(0.16)),
                    ("duration", PyValue::Float(1.6)),
                    ("sound", PyValue::Bool(true)),
                ]);
                entry.update(chalk_time_fields(t)?);
                out.push(PyValue::Dict(entry));
            }
        } else {
            let parts = unpack_exact(it, 3)?;
            if let [_, text, t] = parts.as_ref() {
                if let Some(err) = check_ink_text(text) {
                    return Err(VislibError::PyValueError(err));
                }
                // `max(1, len(text))` rồi `0.6 / n`: n nhỏ nên ép sang f64 chính xác.
                let n = py_obj_len(text)?.max(1) as f64;
                let raw = 0.6 / n;
                let size = py_round(
                    if raw < CHALK_MAX_SIZE {
                        raw
                    } else {
                        CHALK_MAX_SIZE
                    },
                    3,
                );
                let mut entry = dict([
                    ("type", PyValue::from("write")),
                    ("text", owned(text)),
                    ("x", PyValue::Float(0.24)),
                    ("y", PyValue::Float(y)),
                    ("size", PyValue::Float(size)),
                    ("duration", PyValue::Float(1.8)),
                    ("sound", PyValue::Bool(true)),
                ]);
                entry.update(chalk_time_fields(t)?);
                out.push(PyValue::Dict(entry));
                y += CHALK_LINE_STEP;
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> PyValue {
        PyValue::from(x)
    }

    fn t(items: Vec<PyValue>) -> PyValue {
        PyValue::Tuple(items)
    }

    #[test]
    fn signatures_cover_every_function_but_chalk() {
        for name in FUNCTIONS.iter().filter(|n| **n != "chalk") {
            assert!(SIGNATURES.iter().any(|(n, _)| n == name), "{name}");
        }
        assert_eq!(SIGNATURES.len() + 1, FUNCTIONS.len());
    }

    #[test]
    fn bind_errors_are_type_errors() {
        let kw = PyDict::new();
        for (args, kwargs) in [
            (vec![s("T")], kw.clone()),
            (
                vec![
                    s("T"),
                    PyValue::List(vec![]),
                    PyValue::Bool(true),
                    PyValue::Int(1),
                ],
                kw.clone(),
            ),
            (
                vec![s("T"), PyValue::List(vec![])],
                [("tilts", PyValue::None)].into_iter().collect(),
            ),
            (
                vec![s("T"), PyValue::List(vec![])],
                [("title", PyValue::None)].into_iter().collect(),
            ),
        ] {
            let err = call("cards", &args, &kwargs).unwrap_err();
            assert_eq!(err.py_exception_type(), Some("TypeError"));
        }
    }

    #[test]
    fn unknown_function_is_unsupported() {
        assert!(matches!(
            call("nope", &[], &PyDict::new()),
            Err(VislibError::Unsupported { .. })
        ));
    }

    #[test]
    fn chalk_lays_out_lines() {
        let items = vec![
            t(vec![s("write"), s("あ"), PyValue::Int(1)]),
            t(vec![s("kanji"), s("字"), s("じ"), s("u04")]),
            t(vec![s("write"), s("い"), PyValue::Float(2.0)]),
        ];
        let out = chalk(&items).unwrap();
        let ys: Vec<_> = out
            .iter()
            .map(|e| e.as_dict().and_then(|d| d.get("y")).cloned())
            .collect();
        assert_eq!(
            ys,
            [
                Some(PyValue::Float(0.2)),
                Some(PyValue::Float(0.24)),
                Some(PyValue::Float(0.2 + 0.17))
            ]
        );
    }

    #[test]
    fn chalk_rejects_forbidden_ink() {
        let err = chalk(&[t(vec![s("write"), s("A → B"), PyValue::Int(1)])]).unwrap_err();
        assert_eq!(err.py_exception_type(), Some("ValueError"));
        assert!(err.to_string().starts_with("ink text contains"));
    }

    #[test]
    fn compare_splits_string_items() {
        let out = call(
            "compare",
            &[s("T"), s("L"), s("ab"), s("R"), PyValue::List(vec![])],
            &PyDict::new(),
        )
        .unwrap();
        let left = out
            .as_dict()
            .and_then(|d| d.get("left"))
            .and_then(PyValue::as_dict);
        assert_eq!(
            left.and_then(|l| l.get("items")),
            Some(&PyValue::List(vec![s("a"), s("b")]))
        );
    }

    #[test]
    fn large_input_does_not_overflow() {
        let rows: Vec<PyValue> = (0..10_000)
            .map(|i| t(vec![s("jp"), s("vi"), s(""), PyValue::Int(i)]))
            .collect();
        let out = call("cards", &[s("T"), PyValue::List(rows)], &PyDict::new()).unwrap();
        let n = out
            .as_dict()
            .and_then(|d| d.get("rows"))
            .and_then(PyValue::as_list)
            .map_or(0, <[PyValue]>::len);
        assert_eq!(n, 10_000);
    }
}
