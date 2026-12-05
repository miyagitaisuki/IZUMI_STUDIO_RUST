//! Golden Chặng 4 · 4.3c PR 1: `tests/golden_lessons/fixtures/vislib_layout/expected.json`
//! (do `tools/gen_vislib_layout_golden.py` sinh từ Python, không sửa tay) chạy lại bằng `layout_solver`.
//!
//! - Ca có `rust_expect` (`unsupported:D-A` / `unsupported:D-B`): Rust phải trả `Unsupported`.
//! - Ca `ok`: kết quả phải bằng Python tuyệt đối (cấu trúc, kiểu số, thứ tự khóa).
//! - Ca `raises`: cùng loại ngoại lệ; thông điệp so từng ký tự khi golden có (`ValueError`/`KeyError`).

use std::path::{Path, PathBuf};

use izumi_vislib::layout_solver::{self as ls, LayoutSolver, Rect};
use izumi_vislib::{PyDict, PyValue, VislibError};

fn expected_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/golden_lessons/fixtures/vislib_layout/expected.json")
}

fn load_root() -> PyDict {
    let path = expected_path();
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
    match PyValue::from_json_str(&text) {
        Ok(PyValue::Dict(d)) => d,
        Ok(_) => panic!("expected.json phải là object"),
        Err(e) => panic!("parse {}: {e}", path.display()),
    }
}

struct Case {
    id: String,
    func: String,
    args: Vec<PyValue>,
    kwargs: PyDict,
    ok: Option<PyValue>,
    raises: Option<PyDict>,
    rust_expect: Option<String>,
}

fn load_cases(root: &PyDict) -> Vec<Case> {
    let cases = root
        .get("cases")
        .and_then(PyValue::as_list)
        .expect("expected.json có cases");
    cases
        .iter()
        .map(|c| {
            let c = c.as_dict().expect("ca là object");
            let str_of = |k: &str| c.get(k).and_then(PyValue::as_str).expect(k).to_owned();
            let args = match c.get("args") {
                Some(PyValue::List(a)) => a.iter().map(|v| v.clone().untag()).collect(),
                _ => Vec::new(),
            };
            let kwargs = match c.get("kwargs") {
                Some(PyValue::Dict(d)) => match PyValue::Dict(d.clone()).untag() {
                    PyValue::Dict(d) => d,
                    _ => PyDict::new(),
                },
                _ => PyDict::new(),
            };
            Case {
                id: str_of("id"),
                func: str_of("fn"),
                args,
                kwargs,
                ok: c.get("ok").map(|v| v.clone().untag()),
                raises: c.get("raises").and_then(PyValue::as_dict).cloned(),
                rust_expect: c
                    .get("rust_expect")
                    .and_then(PyValue::as_str)
                    .map(str::to_owned),
            }
        })
        .collect()
}

fn arg(case: &Case, i: usize) -> &PyValue {
    case.args
        .get(i)
        .unwrap_or_else(|| panic!("{}: thiếu đối số {i}", case.id))
}

fn text_arg(case: &Case, i: usize) -> &str {
    arg(case, i)
        .as_str()
        .unwrap_or_else(|| panic!("{}: đối số {i} phải là chuỗi", case.id))
}

fn int_arg(case: &Case, i: usize) -> i64 {
    arg(case, i)
        .as_int_strict()
        .unwrap_or_else(|| panic!("{}: đối số {i} phải là int", case.id))
}

fn num_arg(case: &Case, i: usize) -> f64 {
    arg(case, i)
        .as_number()
        .unwrap_or_else(|| panic!("{}: đối số {i} phải là số", case.id))
}

/// `aspect` nằm trong kwargs (hoặc đối số thứ hai, như lời gọi `LayoutSolver(aspect)` của bộ sinh).
fn aspect_of(case: &Case) -> &str {
    case.kwargs
        .get("aspect")
        .or_else(|| case.args.get(1))
        .and_then(PyValue::as_str)
        .unwrap_or_else(|| panic!("{}: thiếu aspect", case.id))
}

fn run(case: &Case) -> Result<PyValue, VislibError> {
    match case.func.as_str() {
        "solve_scene" => {
            let solver = LayoutSolver::new(aspect_of(case))?;
            Ok(PyValue::List(solver.solve_scene(arg(case, 0))?))
        }
        "solve_scenes" => {
            let solver = LayoutSolver::new(aspect_of(case))?;
            Ok(PyValue::List(solver.solve_scenes(arg(case, 0))?))
        }
        "has_furigana" => Ok(PyValue::Bool(ls::has_furigana(text_arg(case, 0)))),
        "any_furigana" => Ok(PyValue::Bool(ls::any_furigana(arg(case, 0)))),
        "strip_markup" => Ok(PyValue::Str(ls::strip_markup(text_arg(case, 0)))),
        "visual_char_units" => Ok(PyValue::Float(ls::visual_char_units(text_arg(case, 0)))),
        "estimate_text_height" => {
            let force = match case.kwargs.get("force_furigana") {
                Some(PyValue::Bool(b)) => Some(*b),
                _ => None,
            };
            let (h, lines, furi) = ls::estimate_text_height(
                text_arg(case, 0),
                num_arg(case, 1),
                num_arg(case, 2),
                force,
            );
            Ok(PyValue::Tuple(vec![
                PyValue::Float(h),
                PyValue::Int(i64::try_from(lines).expect("số dòng")),
                PyValue::Bool(furi),
            ]))
        }
        "_allocate_cue_slices" => {
            let slices =
                ls::allocate_cue_slices(int_arg(case, 0), int_arg(case, 1), int_arg(case, 2))?;
            Ok(PyValue::List(
                slices
                    .into_iter()
                    .map(|(a, b)| PyValue::Tuple(vec![PyValue::Int(a), PyValue::Int(b)]))
                    .collect(),
            ))
        }
        "_slice_anchor" => ls::slice_anchor(
            arg(case, 0),
            int_arg(case, 1),
            int_arg(case, 2),
            int_arg(case, 3),
            int_arg(case, 4),
        ),
        other => panic!("hàm lạ {other}"),
    }
}

#[test]
fn layout_golden() {
    let root = load_root();
    let cases = load_cases(&root);
    // Chốt sàn chống nạp rỗng/cắt cụt; golden hiện có 1424 ca (xem generator).
    assert!(cases.len() >= 1000, "golden quá ít ca: {}", cases.len());
    let mut failures = Vec::new();
    for case in &cases {
        let got = run(case);
        if let Some(marker) = &case.rust_expect {
            if !matches!(got, Err(VislibError::Unsupported { .. })) {
                failures.push(format!(
                    "{} ({}): {marker} nhưng Rust trả {got:?}",
                    case.id, case.func
                ));
            }
            continue;
        }
        match (&case.ok, &case.raises, got) {
            (Some(want), _, Ok(got)) if *want == got => {}
            (Some(want), _, got) => failures.push(format!(
                "{} ({}): muốn {want:?}\n    được {got:?}",
                case.id, case.func
            )),
            (None, Some(raises), Err(err)) => {
                let want_type = raises.get("type").and_then(PyValue::as_str);
                let want_msg = raises.get("message").and_then(PyValue::as_str);
                let type_ok = err.py_exception_type() == want_type;
                let msg_ok = want_msg.is_none_or(|m| m == err.to_string());
                if !(type_ok && msg_ok) {
                    failures.push(format!(
                        "{} ({}): muốn {want_type:?} {want_msg:?}, được {:?} {err}",
                        case.id,
                        case.func,
                        err.py_exception_type()
                    ));
                }
            }
            (None, Some(raises), Ok(got)) => failures.push(format!(
                "{} ({}): Python ném {raises:?}, Rust trả {got:?}",
                case.id, case.func
            )),
            (None, None, _) => failures.push(format!("{}: ca thiếu ok/raises", case.id)),
        }
    }
    assert!(
        failures.is_empty(),
        "lệch {}/{} ca:\n{}",
        failures.len(),
        cases.len(),
        failures
            .iter()
            .take(30)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

fn rect_py(r: Rect) -> PyValue {
    let mut d = PyDict::new();
    d.insert("left", PyValue::Int(r.left));
    d.insert("top", PyValue::Int(r.top));
    d.insert("width", PyValue::Int(r.width));
    d.insert("height", PyValue::Int(r.height));
    PyValue::Dict(d)
}

#[test]
fn constants_match_python() {
    let root = load_root();
    let c = root
        .get("constants")
        .and_then(PyValue::as_dict)
        .expect("expected.json có constants");
    let want = |k: &str| c.get(k).unwrap_or_else(|| panic!("thiếu hằng {k}")).clone();
    assert_eq!(want("SAFE_16X9"), rect_py(ls::SAFE_16X9));
    assert_eq!(want("VN_BOARD_16X9"), rect_py(ls::VN_BOARD_16X9));
    assert_eq!(want("SHORTS_SAFE_9X16"), rect_py(ls::SHORTS_SAFE_9X16));
    assert_eq!(want("VN_BOARD_9X16"), rect_py(ls::VN_BOARD_9X16));
    assert_eq!(
        want("LINE_HEIGHT_PLAIN"),
        PyValue::Float(ls::LINE_HEIGHT_PLAIN)
    );
    assert_eq!(
        want("LINE_HEIGHT_FURIGANA"),
        PyValue::Float(ls::LINE_HEIGHT_FURIGANA)
    );
    assert_eq!(
        want("FONT_SCALE_STEPS"),
        PyValue::List(
            ls::FONT_SCALE_STEPS
                .iter()
                .map(|x| PyValue::Float(*x))
                .collect()
        )
    );
    assert_eq!(
        want("RUBY_RE"),
        PyValue::Str(ls::RUBY_RE.as_str().to_owned())
    );
    assert_eq!(want("TAG_RE"), PyValue::Str(ls::TAG_RE.as_str().to_owned()));
}
