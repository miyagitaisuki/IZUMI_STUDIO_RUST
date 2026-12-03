//! Differential test: gate Director Rust so với gate Python (`apps/opencut/pipeline/2_gate_director.py`).
//!
//! Golden `parity/python_golden.json` do `tools/gen_gate_parity_golden.py` sinh ra từ gate Python, trên
//! các ca trong `parity/<ca>/storyboard.json`. Test này chạy gate Rust trên đúng các ca đó và so **kết luận
//! đạt/không đạt**.
//!
//! Hai gate hiện KHÔNG cùng bộ luật (Python kiểm `storyboard.json` bằng Pydantic: 3 lớp hình, overlay bị cấm,
//! neo thời gian, v.v.; Rust kiểm kế hoạch Director: lane, phủ cue, thứ tự short). Các ca lệch đã biết nằm trong
//! `KNOWN_DIVERGENCES` kèm lý do. Test chạy như một "bánh cóc":
//!   - ca lệch mà KHÔNG nằm trong danh sách  -> fail (hồi quy mới);
//!   - ca nằm trong danh sách nhưng nay đã khớp -> fail (hãy xoá khỏi danh sách, khoảng cách đã thu hẹp).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use izumi_gate::run_director_gate;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct PythonVerdict {
    ok: bool,
    errors: Vec<String>,
}

/// (tên ca, lý do Rust và Python đang cho kết luận khác nhau).
const KNOWN_DIVERGENCES: &[(&str, &str)] = &[
    (
        "deprecated_overlay",
        "Python cấm overlay bokeh_*/DEPRECATED_OVERLAY_KINDS; Rust director gate không kiểm overlay của storyboard",
    ),
    (
        "duplicate_scene_id",
        "Python yêu cầu scene_id không trùng; Rust không kiểm scene_id",
    ),
    (
        "factory_lane_valid",
        "Python cho phép lane=factory; Rust bắt buộc lane=creative (DIR_INVALID_LANE)",
    ),
    (
        "forbidden_time_key",
        "Python cấm khoá thời gian cứng (start_s, ...); Rust không kiểm",
    ),
    (
        "missing_anchor",
        "Python bắt buộc anchor hoặc cue_start cho mỗi cảnh; Rust không kiểm",
    ),
    (
        "real_try_n2_48_52",
        "Bài mẫu thật trong gói Drive: Python báo 8 overlay bị cấm, Rust cho đạt",
    ),
    (
        "single_scene",
        "Python yêu cầu tối thiểu 2 cảnh; Rust chấp nhận 1 cảnh",
    ),
    (
        "unknown_component",
        "Python giới hạn main_component trong danh sách cho phép; Rust không kiểm",
    ),
];

fn parity_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/parity")
}

fn load_golden() -> BTreeMap<String, PythonVerdict> {
    let raw = fs::read_to_string(parity_dir().join("python_golden.json")).expect("read golden");
    serde_json::from_str(&raw).expect("parse golden")
}

fn case_dirs() -> Vec<(String, PathBuf)> {
    let mut cases: Vec<(String, PathBuf)> = fs::read_dir(parity_dir())
        .expect("read parity dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    cases.sort();
    cases
}

fn rust_verdict(case: &str, case_dir: &Path) -> bool {
    let lesson = std::env::temp_dir().join(format!("izumi_parity_{case}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&lesson);
    fs::create_dir_all(&lesson).expect("create temp lesson");
    fs::copy(
        case_dir.join("storyboard.json"),
        lesson.join("storyboard.json"),
    )
    .expect("copy storyboard");
    let report = run_director_gate(&lesson, false);
    let _ = fs::remove_dir_all(&lesson);
    report.passed
}

#[test]
fn golden_covers_exactly_the_case_directories() {
    let golden = load_golden();
    let dirs: Vec<String> = case_dirs().into_iter().map(|(name, _)| name).collect();
    let keys: Vec<String> = golden.keys().cloned().collect();
    assert_eq!(
        dirs, keys,
        "python_golden.json lệch với thư mục ca: chạy lại `python tools/gen_gate_parity_golden.py`"
    );
}

#[test]
fn every_python_failure_has_an_error_message_in_golden() {
    for (case, verdict) in load_golden() {
        assert_eq!(
            verdict.ok,
            verdict.errors.is_empty(),
            "{case}: golden không nhất quán giữa ok và errors"
        );
    }
}

#[test]
fn known_divergences_are_listed_and_ratcheted() {
    let golden = load_golden();
    let known: BTreeMap<&str, &str> = KNOWN_DIVERGENCES.iter().copied().collect();
    let mut unexpected = Vec::new();
    let mut resolved = Vec::new();

    for (case, dir) in case_dirs() {
        let python_ok = golden
            .get(&case)
            .unwrap_or_else(|| panic!("ca {case} thiếu trong golden"))
            .ok;
        let diverges = rust_verdict(&case, &dir) != python_ok;
        match (diverges, known.contains_key(case.as_str())) {
            (true, false) => unexpected.push(case),
            (false, true) => resolved.push(case),
            _ => {}
        }
    }

    assert!(
        unexpected.is_empty(),
        "gate Rust lệch gate Python ở các ca chưa được ghi nhận: {unexpected:?}"
    );
    assert!(
        resolved.is_empty(),
        "các ca này nay đã khớp, hãy xoá khỏi KNOWN_DIVERGENCES: {resolved:?}"
    );
    for name in known.keys() {
        assert!(
            golden.contains_key(*name),
            "KNOWN_DIVERGENCES có ca không tồn tại: {name}"
        );
    }
}

#[test]
fn agreeing_cases_include_a_pass_and_a_fail() {
    // Bảo đảm test so khớp có ý nghĩa: có ít nhất một ca cùng đạt và một ca cùng trượt.
    let golden = load_golden();
    let known: BTreeMap<&str, &str> = KNOWN_DIVERGENCES.iter().copied().collect();
    let agreeing: Vec<(&String, &PythonVerdict)> = golden
        .iter()
        .filter(|(case, _)| !known.contains_key(case.as_str()))
        .collect();
    assert!(agreeing.iter().any(|(_, v)| v.ok), "không có ca cùng đạt");
    assert!(
        agreeing.iter().any(|(_, v)| !v.ok),
        "không có ca cùng trượt"
    );
}
