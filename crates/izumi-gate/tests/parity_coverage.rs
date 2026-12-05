//! Parity luật độ phủ storyboard của gate Coder (`COVERAGE_COMPONENT`, `COVERAGE_COUNT`),
//! so với golden sinh từ `apps/opencut/pipeline/3_gate_coder.py` (`tools/gen_coder_parity_golden.py`).
//!
//! Với mỗi ca, số lỗi mỗi mã phải khớp golden Python đúng từng con số. Không sửa golden để khớp Rust (quy tắc 13).

use std::collections::BTreeMap;
use std::path::PathBuf;

use izumi_gate::coverage::coverage_violations;
use serde::Deserialize;

const GOLDEN: &str = include_str!("parity_coder_py/golden.json");

#[derive(Deserialize)]
struct Golden {
    cases: BTreeMap<String, Case>,
}

#[derive(Deserialize)]
struct Case {
    codes: BTreeMap<String, u32>,
}

fn case_dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/parity_coder_py")
        .join(name)
}

fn python_count(case: &Case, code: &str) -> usize {
    case.codes.get(code).copied().unwrap_or(0) as usize
}

#[test]
fn coverage_counts_match_python_golden_for_every_case() {
    let golden: Golden = serde_json::from_str(GOLDEN).expect("golden là JSON hợp lệ");
    assert!(!golden.cases.is_empty(), "golden phải có ca");

    let mut checked_with_violation = 0usize;
    for (name, case) in &golden.cases {
        let rust = coverage_violations(&case_dir(name));
        for code in ["COVERAGE_COMPONENT", "COVERAGE_COUNT"] {
            let rust_n = rust.iter().filter(|v| v.code == code).count();
            let py_n = python_count(case, code);
            assert_eq!(
                rust_n, py_n,
                "ca {name}: {code} Rust={rust_n} Python={py_n} (Rust: {rust:?})"
            );
        }
        if !rust.is_empty() {
            checked_with_violation += 1;
        }
    }
    // Phải có ca thật sự vi phạm độ phủ, nếu không parity không chứng minh được gì.
    assert!(
        checked_with_violation >= 4,
        "cần ít nhất 4 ca vi phạm độ phủ (có {checked_with_violation})"
    );
}
