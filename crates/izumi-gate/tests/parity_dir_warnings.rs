//! Parity cảnh báo mềm `DIR_QUIZ_MISSING_INTRO` và `DIR_INDOOR_WEATHER_PARTICLES`.
//!
//! Mã cảnh báo của Python nằm trong `python_golden.json` (`warning_codes`, do
//! `tools/gen_gate_parity_golden.py` sinh từ `apps/opencut/pipeline/2_gate_director.py`).
//! Chỉ so hai mã này; các cảnh báo khác không thuộc phạm vi ca này.
//! Không sửa golden để khớp Rust (quy tắc 13).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use izumi_gate::run_director_gate;
use serde::Deserialize;

const GOLDEN: &str = include_str!("parity/python_golden.json");
const DIR_CODES: &[&str] = &["DIR_QUIZ_MISSING_INTRO", "DIR_INDOOR_WEATHER_PARTICLES"];

#[derive(Deserialize)]
struct PythonVerdict {
    ok: bool,
    #[serde(default)]
    warning_codes: Vec<String>,
}

fn load_golden() -> BTreeMap<String, PythonVerdict> {
    serde_json::from_str(GOLDEN).expect("parse python_golden.json")
}

fn rust_run(case: &str) -> (bool, Vec<String>) {
    let case_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/parity")
        .join(case);
    // Đặt trong cây repo để `load_accent_names` tìm được thư mục lottie như khi chạy bài thật.
    let lesson = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/izumi-parity-dir")
        .join(format!("{case}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&lesson);
    fs::create_dir_all(&lesson).expect("create temp lesson");
    fs::copy(
        case_dir.join("storyboard.json"),
        lesson.join("storyboard.json"),
    )
    .expect("copy storyboard");
    let report = run_director_gate(&lesson, false);
    let _ = fs::remove_dir_all(&lesson);
    let mut codes: Vec<String> = report
        .violations
        .iter()
        .filter(|v| DIR_CODES.contains(&v.code.as_str()))
        .map(|v| v.code.clone())
        .collect();
    codes.sort();
    (report.passed, codes)
}

#[test]
fn dir_warning_codes_match_python_golden_for_every_dir_case() {
    let golden = load_golden();
    let cases: Vec<_> = golden
        .keys()
        .filter(|k| k.starts_with("dir_"))
        .cloned()
        .collect();
    assert!(!cases.is_empty(), "golden phải có ca dir_*");
    for case in cases {
        let py = &golden[&case];
        let (passed, codes) = rust_run(&case);
        assert_eq!(passed, py.ok, "{case}: pass/fail lệch Python");
        let mut expected = py.warning_codes.clone();
        expected.sort();
        assert_eq!(codes, expected, "{case}: mã cảnh báo DIR_* lệch Python");
    }
}
