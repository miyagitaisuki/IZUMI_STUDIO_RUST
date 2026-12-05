//! Golden Đợt 4.3a: mọi ca trong `tests/golden_lessons/fixtures/vislib_core/<module>/expected.json`
//! (do `tools/gen_vislib_core_golden.py` sinh từ Python, không sửa tay) chạy lại bằng Rust.
//!
//! Ca `ok`: kết quả Rust phải bằng Python tuyệt đối (cấu trúc, kiểu số, thứ tự khóa, mọi cảnh báo).
//! Ca `raises`: Rust phải trả lỗi cùng loại ngoại lệ; thông điệp so từng ký tự với `ValueError`/`KeyError`.

use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, UNIX_EPOCH};

use izumi_vislib::asset_index::{self, AssetFile, ScannedGroup};
use izumi_vislib::guardrails::{self, ValidateOptions};
use izumi_vislib::presets::{self, PresetsState, BASE_OUTFITS};
use izumi_vislib::profiles::{self, ProfileOptions};
use izumi_vislib::py::{py_len, py_lower, py_repr, py_round, py_split, py_str, py_strip};
use izumi_vislib::{boards, effects_menu};
use izumi_vislib::{PyDict, PyValue, RealFs, VislibError};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn core_dir() -> PathBuf {
    repo_root().join("tests/golden_lessons/fixtures/vislib_core")
}

fn public_dir() -> PathBuf {
    core_dir().join("_public")
}

/// Cây asset của `_assets_tree.json` dựng lại trong `CARGO_TARGET_TMPDIR` (file rỗng, mtime cố định),
/// giống `assets_tree()` của bộ sinh. Dựng một lần mỗi tiến trình test.
fn tree_root() -> &'static Path {
    static ROOT: OnceLock<PathBuf> = OnceLock::new();
    ROOT.get_or_init(|| {
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("vislib_assets_tree");
        if root.exists() {
            std::fs::remove_dir_all(&root).expect("xoá cây cũ");
        }
        let text = std::fs::read_to_string(core_dir().join("_assets_tree.json"))
            .expect("đọc _assets_tree.json");
        let entries = PyValue::from_json_str(&text).expect("parse _assets_tree.json");
        for e in entries.as_list().expect("list") {
            let e = e.as_dict().expect("mục là object");
            let rel = e.get("path").and_then(PyValue::as_str).expect("path");
            let mtime = e
                .get("mtime")
                .and_then(PyValue::as_int_strict)
                .expect("mtime");
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().expect("có thư mục cha")).expect("tạo thư mục");
            let file = File::create(&path).expect("tạo file");
            let secs = u64::try_from(mtime).expect("mtime dương");
            file.set_modified(UNIX_EPOCH + Duration::from_secs(secs))
                .expect("đặt mtime");
        }
        root
    })
}

/// `dec()` của bộ sinh: `$file` đọc JSON, `"$PUBLIC"`/`"$MISSING"`/`"$TREE/..."` thành đường dẫn thật.
fn dec(value: PyValue) -> PyValue {
    match value {
        PyValue::Str(s) if s.starts_with("$TREE/") => {
            PyValue::Str(tree_root().join(&s["$TREE/".len()..]).display().to_string())
        }
        PyValue::Str(s) if s == "$PUBLIC" => PyValue::Str(public_dir().display().to_string()),
        PyValue::Str(s) if s == "$MISSING" => {
            PyValue::Str(core_dir().join("_khong_ton_tai").display().to_string())
        }
        PyValue::List(items) => PyValue::List(items.into_iter().map(dec).collect()),
        PyValue::Tuple(items) => PyValue::Tuple(items.into_iter().map(dec).collect()),
        PyValue::Dict(d) => {
            if d.len() == 1 {
                if let Some(PyValue::Str(rel)) = d.get("$file") {
                    let path = repo_root().join(rel);
                    let text = std::fs::read_to_string(&path)
                        .unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
                    return PyValue::from_json_str(&text)
                        .unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
                }
            }
            PyValue::Dict(d.iter().map(|(k, v)| (k, dec(v.clone()))).collect())
        }
        other => other,
    }
}

struct Case {
    id: String,
    func: String,
    args: Vec<PyValue>,
    kwargs: PyDict,
    state: PyDict,
    ok: Option<PyValue>,
    raises: Option<PyDict>,
}

fn load_cases(module: &str) -> Vec<Case> {
    let path = core_dir().join(module).join("expected.json");
    let text =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
    let root =
        PyValue::from_json_str(&text).unwrap_or_else(|e| panic!("parse {}: {e}", path.display()));
    let root = root.as_dict().expect("expected.json là object");
    assert_eq!(root.get("module").and_then(PyValue::as_str), Some(module));
    let cases = root
        .get("cases")
        .and_then(PyValue::as_list)
        .expect("có cases");
    cases
        .iter()
        .map(|c| {
            let c = c.as_dict().expect("ca là object");
            let str_of = |k: &str| c.get(k).and_then(PyValue::as_str).expect(k).to_owned();
            let dict_of = |k: &str| match c.get(k) {
                Some(PyValue::Dict(d)) => match dec(PyValue::Dict(d.clone()).untag()) {
                    PyValue::Dict(d) => d,
                    _ => unreachable!(),
                },
                _ => PyDict::new(),
            };
            let args = match c.get("args") {
                Some(PyValue::List(a)) => a.iter().map(|v| dec(v.clone().untag())).collect(),
                _ => Vec::new(),
            };
            Case {
                id: str_of("id"),
                func: str_of("fn"),
                args,
                kwargs: dict_of("kwargs"),
                state: dict_of("state"),
                ok: c.get("ok").map(|v| v.clone().untag()),
                raises: c.get("raises").and_then(PyValue::as_dict).cloned(),
            }
        })
        .collect()
}

fn s(v: impl Into<String>) -> PyValue {
    PyValue::Str(v.into())
}

fn arg(case: &Case, i: usize) -> Option<&PyValue> {
    case.args.get(i)
}

fn arg_str<'a>(case: &'a Case, i: usize, default: &'a str) -> &'a str {
    match arg(case, i) {
        None => default,
        Some(v) => v
            .as_str()
            .unwrap_or_else(|| panic!("{}: đối số {i} phải là chuỗi", case.id)),
    }
}

fn kw_str<'a>(case: &'a Case, key: &str) -> Option<&'a str> {
    case.kwargs.get(key).and_then(PyValue::as_str)
}

fn run_py(case: &Case) -> Result<PyValue, VislibError> {
    let x = arg(case, 0).expect("py: cần 1 đối số");
    Ok(match case.func.as_str() {
        "repr" => s(py_repr(x)),
        "str" => s(py_str(x)),
        "round3" => match x {
            PyValue::Int(i) => PyValue::Int(*i),
            other => PyValue::Float(py_round(other.as_number().expect("số"), 3)),
        },
        "strip" => s(py_strip(x.as_str().expect("chuỗi"))),
        "split" => PyValue::List(
            py_split(x.as_str().expect("chuỗi"))
                .into_iter()
                .map(s)
                .collect(),
        ),
        "len" => PyValue::Int(i64::try_from(py_len(x.as_str().expect("chuỗi"))).expect("len")),
        "lower" => s(py_lower(x.as_str().expect("chuỗi"))),
        "truthy" => PyValue::Bool(x.truthy()),
        other => panic!("py: hàm lạ {other}"),
    })
}

fn presets_state(case: &Case) -> PresetsState {
    let mut state = PresetsState::default();
    let take = |key: &str| case.state.get(key).and_then(PyValue::as_dict).cloned();
    if let Some(d) = take("CAST") {
        state.cast = d;
    }
    if let Some(d) = take("WHO") {
        state.who = d;
    }
    if let Some(d) = take("OUTFIT_DEFAULT_BG") {
        state.outfit_default_bg = d;
    }
    state
}

fn run_presets(case: &Case) -> Result<PyValue, VislibError> {
    // Bộ sinh khẳng định `OUTFITS == _BASE_OUTFITS` (thư mục thật không có trang phục thêm).
    let outfits: Vec<String> = BASE_OUTFITS.iter().map(|o| (*o).to_owned()).collect();
    let state = presets_state(case);
    let public = case
        .state
        .get("public_dir")
        .and_then(PyValue::as_str)
        .map_or_else(public_dir, PathBuf::from);
    Ok(match case.func.as_str() {
        "bg_for_outfit" => {
            presets::bg_for_outfit(&state, &outfits, arg_str(case, 0, "izumi_teacher"))?.clone()
        }
        "izumi_prefix" => s(presets::izumi_prefix(
            &outfits,
            arg_str(case, 0, "izumi_teacher"),
        )?),
        "resolve_sprite" => s(presets::resolve_sprite(
            &RealFs,
            &public,
            &outfits,
            arg_str(case, 0, ""),
            arg_str(case, 1, ""),
        )?),
        "cast" => s(presets::cast(
            &state,
            arg_str(case, 0, ""),
            arg_str(case, 1, ""),
        )?),
        other => panic!("presets: hàm lạ {other}"),
    })
}

fn run_profiles(case: &Case) -> Result<PyValue, VislibError> {
    Ok(match case.func.as_str() {
        "build_project_profile" => {
            let mut opts = ProfileOptions::default();
            if let Some(v) = kw_str(case, "profile") {
                opts.profile = v;
            }
            if let Some(v) = kw_str(case, "level") {
                opts.level = v;
            }
            if let Some(v) = kw_str(case, "title") {
                opts.title = v;
            }
            opts.style = kw_str(case, "style");
            opts.outfit = kw_str(case, "outfit");
            profiles::build_project_profile(arg_str(case, 0, ""), &opts)?
        }
        "get_project_lane" => s(profiles::project_lane(arg(case, 0)).as_str()),
        other => panic!("profiles: hàm lạ {other}"),
    })
}

fn run_guardrails(case: &Case, accents: &[String]) -> Result<PyValue, VislibError> {
    let x = arg(case, 0).unwrap_or(&PyValue::None);
    Ok(match case.func.as_str() {
        "strip_tags" => s(guardrails::strip_tags(x)),
        "japanese_outside_quotes" => PyValue::Bool(guardrails::japanese_outside_quotes(x)),
        "is_vietnamese" => PyValue::Bool(guardrails::is_vietnamese(x)),
        "word_count" => PyValue::Int(i64::try_from(guardrails::word_count(x)).expect("đếm")),
        "check_ink_text" => guardrails::check_ink_text(x).map_or(PyValue::None, s),
        "explanation_fields" => PyValue::List(
            guardrails::explanation_fields(x.as_dict().expect("scene là dict"))
                .into_iter()
                .map(|(p, t)| PyValue::Tuple(vec![s(p), s(t)]))
                .collect(),
        ),
        "check_script_lines" => {
            let lines = x.as_list().expect("lines là list");
            let issues = guardrails::check_script_lines(lines)?;
            let int = |n: usize| PyValue::Int(i64::try_from(n).expect("số"));
            PyValue::List(
                issues
                    .into_iter()
                    .map(|i| {
                        PyValue::Tuple(vec![
                            int(i.cue_index),
                            s(i.field),
                            int(i.length),
                            int(i.limit),
                            s(i.message),
                        ])
                    })
                    .collect(),
            )
        }
        "validate_visuals" => {
            let public = kw_str(case, "public_dir")
                .filter(|p| !p.is_empty())
                .map(PathBuf::from)
                .expect("ca validate_visuals luôn có public_dir");
            let fallback = core_dir().join("_imeji_bg");
            let opts = ValidateOptions {
                cue_count: case
                    .kwargs
                    .get("cue_count")
                    .and_then(PyValue::as_int_strict),
                public_dir: &public,
                check_assets: case.kwargs.get("check_assets").is_none_or(PyValue::truthy),
                skip_asset_check: false,
                fallback_bg_dir: &fallback,
                lane: kw_str(case, "lane").unwrap_or("creative"),
                accents,
            };
            let found = guardrails::validate_visuals(x, &opts, &RealFs)?;
            let list = |v: Vec<String>| PyValue::List(v.into_iter().map(s).collect());
            PyValue::Tuple(vec![list(found.errors), list(found.warnings)])
        }
        other => panic!("guardrails: hàm lạ {other}"),
    })
}

/// Chạy mọi ca của `module`, gom mọi ca lệch rồi mới báo (dễ chẩn đoán hơn dừng ở ca đầu).
fn check_module(module: &str, run: impl Fn(&Case) -> Result<PyValue, VislibError>) {
    let cases = load_cases(module);
    assert!(!cases.is_empty(), "{module}: không có ca");
    let mut failures = Vec::new();
    for case in &cases {
        let got = run(case);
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
        "{module}: lệch {}/{} ca:\n{}",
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

fn run_timepoint(case: &Case) -> Result<PyValue, VislibError> {
    let Some(PyValue::TimePoint(tp)) = arg(case, 0) else {
        panic!("{}: đối số 0 phải là TimePoint", case.id)
    };
    let start = case
        .kwargs
        .get("scene_start_s")
        .or_else(|| arg(case, 1))
        .filter(|v| !v.is_none())
        .map(|v| v.as_number().expect("scene_start_s là số"));
    Ok(match case.func.as_str() {
        "to_dict" => PyValue::Dict(tp.to_dict(start)),
        "relative_to" => PyValue::Float(tp.relative_to(start.expect("cần scene_start_s"))),
        other => panic!("timepoint: hàm lạ {other}"),
    })
}

fn run_boards(case: &Case) -> Result<PyValue, VislibError> {
    boards::call(&case.func, &case.args, &case.kwargs)
}

fn run_effects(case: &Case, accents: &[String]) -> Result<PyValue, VislibError> {
    let strs = |v: Vec<String>| PyValue::List(v.into_iter().map(s).collect());
    let scenes = || {
        arg(case, 0)
            .and_then(PyValue::as_list)
            .unwrap_or_else(|| panic!("{}: scenes phải là list", case.id))
    };
    Ok(match case.func.as_str() {
        "overlay_menu" => PyValue::Dict(effects_menu::overlay_menu()),
        "accent_menu" => PyValue::Dict(effects_menu::accent_menu(accents)),
        "scene_overlay_kinds" => PyValue::List(
            effects_menu::scene_overlay_kinds(arg(case, 0).expect("scene"))?
                .into_iter()
                .map(s)
                .collect(),
        ),
        "ceiling_warnings" => strs(effects_menu::ceiling_warnings(scenes())?),
        "effect_warnings" => strs(effects_menu::effect_warnings(scenes())?),
        other => panic!("effects_menu: hàm lạ {other}"),
    })
}

fn files_py(files: Vec<AssetFile>) -> PyValue {
    PyValue::List(
        files
            .into_iter()
            .map(|f| PyValue::Tuple(vec![s(f.rel), PyValue::Float(f.mtime)]))
            .collect(),
    )
}

fn run_asset_index(case: &Case) -> Result<PyValue, VislibError> {
    let root = tree_root();
    let scan = || asset_index::scan(root);
    Ok(match case.func.as_str() {
        "scan_group" => {
            let folder = PathBuf::from(arg_str(case, 0, ""));
            let exts: Vec<&str> = match arg(case, 1) {
                Some(PyValue::Tuple(items) | PyValue::List(items)) => {
                    items.iter().map(|e| e.as_str().expect("đuôi")).collect()
                }
                _ => panic!("{}: extensions", case.id),
            };
            // Python cắt nhánh khi `folder == PUBLIC / "illustrations"`; golden truyền `folder` là `str`, mà
            // `str == Path` luôn sai, nên lời gọi trực tiếp không bao giờ cắt (chỉ `scan()` truyền `Path`).
            files_py(asset_index::scan_group(&folder, &exts, &[])?)
        }
        "scan" => PyValue::List(
            scan()?
                .into_iter()
                .map(|g: ScannedGroup| {
                    PyValue::Tuple(vec![s(g.title), s(g.usage), files_py(g.files)])
                })
                .collect(),
        ),
        "newest_of_scan" => {
            let limit = arg(case, 0).map_or(15, |v| {
                usize::try_from(v.as_int_strict().expect("limit")).expect("limit >= 0")
            });
            PyValue::List(
                asset_index::newest(&scan()?, limit)
                    .into_iter()
                    .map(s)
                    .collect(),
            )
        }
        "markdown" => s(asset_index::markdown(root)?),
        other => panic!("asset_index: hàm lạ {other}"),
    })
}

#[test]
fn timepoint_golden() {
    check_module("timepoint", run_timepoint);
}

#[test]
fn boards_golden() {
    check_module("boards", run_boards);
}

#[test]
fn effects_menu_golden() {
    let accents = guardrails::accents(&RealFs, &public_dir().join("lottie")).expect("đọc lottie");
    check_module("effects_menu", |c| run_effects(c, &accents));
}

#[test]
fn asset_index_golden() {
    check_module("asset_index", run_asset_index);
}

#[test]
fn boards_golden_covers_every_function_and_crash_kind() {
    let cases = load_cases("boards");
    for name in boards::FUNCTIONS {
        assert!(
            cases.iter().filter(|c| c.func == *name).count() >= 6,
            "boards.{name}: ít hơn 6 ca"
        );
    }
    for kind in ["TypeError", "ValueError", "IndexError", "KeyError"] {
        assert!(
            cases.iter().any(|c| c
                .raises
                .as_ref()
                .and_then(|r| r.get("type"))
                .and_then(PyValue::as_str)
                == Some(kind)),
            "boards: mất ca {kind}"
        );
    }
}

#[test]
fn py_golden() {
    check_module("py", run_py);
}

#[test]
fn presets_golden() {
    check_module("presets", run_presets);
}

#[test]
fn profiles_golden() {
    check_module("profiles", run_profiles);
}

#[test]
fn guardrails_golden() {
    let accents = guardrails::accents(&RealFs, &public_dir().join("lottie")).expect("đọc lottie");
    check_module("guardrails", |c| run_guardrails(c, &accents));
}

#[test]
fn guardrails_golden_has_crash_cases() {
    // Bảo đảm bộ golden vẫn thử các nhánh Python crash (D2), không vô tình mất khi sinh lại.
    let crashes = load_cases("guardrails")
        .iter()
        .filter(|c| c.func == "validate_visuals" && c.raises.is_some())
        .count();
    assert!(crashes >= 10, "chỉ còn {crashes} ca crash");
}
