//! Parity TỔNG của gate Coder: 24 ca `parity_coder_py` phải khớp `golden_tsc.json` (sinh từ
//! `apps/opencut/pipeline/3_gate_coder.py` bằng `tools/gen_coder_parity_golden.py --tsc`).
//!
//! Với mỗi ca:
//! - `passed` của Rust (chế độ thường) phải bằng `exit_code == 0` của Python;
//! - số lỗi mỗi mã Rust >= số lỗi mã Python tương ứng: Rust không được bỏ sót lỗi Python bắt
//!   (bất đối xứng đi lên: Python là mức sàn, không phải trần);
//! - mọi lỗi (mức error) Rust báo phải thuộc một mã đã ánh xạ, hoặc nằm trong `RUST_ONLY_ALLOWED`.
//!
//! Không sửa golden để khớp Rust (quy tắc 13). `RUST_ONLY_ALLOWED` chỉ liệt kê luật Rust có chủ đích
//! mà Python không có, đã được duyệt giữ nguyên.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use izumi_gate::report::Severity;
use izumi_gate::run_coder_gate;
use serde::Deserialize;

const GOLDEN_TSC: &str = include_str!("parity_coder_py/golden_tsc.json");

/// Ánh xạ mã Python (`CODE_PATTERNS` trong tools/gen_coder_parity_golden.py) -> mã Rust.
const PY_TO_RUST: &[(&str, &str)] = &[
    ("FILE_NOT_FOUND", "CODER_SCRIPT_MISSING"),
    ("SYNTAX", "CODER_SYNTAX"),
    ("DIRECTOR_REF", "CODER_DIRECTOR_REF"),
    ("VISLIB_IMPORT", "CODER_VISLIB_IMPORT"),
    ("LESSON_INIT", "CODER_LESSON_INIT"),
    ("SAVE_CALL", "CODER_SAVE_CALL"),
    ("APPROVAL_HASH", "CODER_APPROVAL_HASH"),
    ("COVERAGE_COMPONENT", "CODER_COVERAGE_COMPONENT"),
    ("COVERAGE_COUNT", "CODER_COVERAGE_COUNT"),
    ("LANE_FACTORY", "CODER_LANE_FACTORY"),
    ("TSX_IMPORT", "CODER_TSX_IMPORT"),
    ("TSX_API", "CODER_TSX_API"),
    ("TSX_STRUCTURE", "CODER_TSX_STRUCTURE"),
    ("TSX_TSC", "CODER_TSX_TSC"),
    ("TIMING", "CODER_TIMING"),
    ("HEX_COLOR", "CODER_HEX_COLOR"),
    ("CHALK_GLYPH", "CODER_CHALK_GLYPH"),
];

/// INTENTIONAL_STRICTNESS: luật Rust chặt hơn Python, giữ nguyên để bảo vệ pipeline video.
/// Mỗi mục có lý do; không nới để khớp Python (quy tắc port & parity).
const RUST_ONLY_ALLOWED: &[&str] = &[
    // Python không kiểm: bài không có cảnh nào. Rust báo để không render video rỗng.
    "CODER_EMPTY_SCENES",
    // Python không chặn `import('...')` động, nên có thể nạp module bị cấm lúc chạy.
    "CODER_DYNAMIC_IMPORT",
    // P1 #11 (PR #27): TSX của bài phải có `build/.approved_tsx_hash` do thầy duyệt và khớp băm.
    // Python không có khóa này, nên TSX sửa sau khi duyệt lọt Python. Ca `19_tsc_valid` được
    // thêm file duyệt (trạng thái đã duyệt), kỳ vọng của Python giữ nguyên.
    "CODER_APPROVAL_TSX",
];

/// Mã Rust phải báo ít nhất bằng số Python báo; nhiều hơn chỉ được phép nếu nằm trong
/// INTENTIONAL_STRICTNESS (đã mô tả ở trên) hoặc là phần siết AST (TSX_STRUCTURE, node builtin báo kép).

#[derive(Deserialize)]
struct Golden {
    cases: BTreeMap<String, Case>,
}

#[derive(Deserialize)]
struct Case {
    exit_code: i32,
    codes: BTreeMap<String, u32>,
}

fn case_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/parity_coder_py")
        .join(name)
}

#[test]
fn all_21_parity_cases_match_python_gate() {
    let golden: Golden = serde_json::from_str(GOLDEN_TSC).expect("golden_tsc.json là JSON hợp lệ");
    assert_eq!(
        golden.cases.len(),
        24,
        "phải đủ 24 ca parity_coder_py (01–24)"
    );

    let mapped: BTreeSet<&str> = PY_TO_RUST.iter().map(|(_, r)| *r).collect();
    let mut failures: Vec<String> = Vec::new();

    for (name, case) in &golden.cases {
        let report = run_coder_gate(&case_dir(name), false, None);

        let py_passed = case.exit_code == 0;
        if report.passed != py_passed {
            failures.push(format!(
                "ca {name}: passed Rust={} Python={py_passed}",
                report.passed
            ));
        }

        for (py_code, rust_code) in PY_TO_RUST {
            let rust_n = count_errors(&report, rust_code);
            let py_n = case.codes.get(*py_code).copied().unwrap_or(0) as usize;
            if rust_n < py_n {
                failures.push(format!(
                    "ca {name}: {rust_code} Rust={rust_n} < Python({py_code})={py_n} (Rust bỏ sót lỗi)"
                ));
            }
        }

        let mut unexpected: BTreeSet<&str> = BTreeSet::new();
        for v in &report.violations {
            if v.severity != Severity::Error {
                continue;
            }
            let code = v.code.as_str();
            if !mapped.contains(code) && !RUST_ONLY_ALLOWED.contains(&code) {
                unexpected.insert(code);
            }
        }
        if !unexpected.is_empty() {
            failures.push(format!(
                "ca {name}: mã lỗi Rust không có trong Python: {unexpected:?}"
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "parity Coder lệch Python ở {} chỗ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

fn count_errors(report: &izumi_gate::report::GateReport, code: &str) -> usize {
    report
        .violations
        .iter()
        .filter(|v| v.severity == Severity::Error && v.code == code)
        .count()
}
