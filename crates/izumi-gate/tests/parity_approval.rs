//! Parity luật hash duyệt (`build/.approved_hash`) của gate Coder, so với golden sinh từ
//! `apps/opencut/pipeline/3_gate_coder.py` (`tools/gen_coder_parity_golden.py`).
//!
//! Với mỗi ca, Rust phải báo lỗi hash duyệt đúng khi và chỉ khi Python báo mã `APPROVAL_HASH`.
//! Không sửa golden để khớp Rust (quy tắc 13).

use std::collections::BTreeMap;
use std::path::PathBuf;

use izumi_gate::approval::approval_violation;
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

#[test]
fn approval_hash_matches_python_golden_for_every_case() {
    let golden: Golden = serde_json::from_str(GOLDEN).expect("golden là JSON hợp lệ");
    assert!(!golden.cases.is_empty(), "golden phải có ca");

    let mut positives = 0usize;
    let mut negatives = 0usize;
    for (name, case) in &golden.cases {
        let python_flags = case.codes.contains_key("APPROVAL_HASH");
        let rust = approval_violation(&case_dir(name));
        assert_eq!(
            rust.is_some(),
            python_flags,
            "ca {name}: Rust {:?} nhưng Python {:?}",
            rust,
            case.codes
        );
        if python_flags {
            positives += 1;
        } else {
            negatives += 1;
        }
    }
    // Phải có cả ca lỗi lẫn ca đạt, nếu không test không chứng minh được gì.
    assert!(
        positives >= 2,
        "cần ít nhất 2 ca lệch hash (có {positives})"
    );
    assert!(
        negatives >= 1,
        "cần ít nhất 1 ca hash đúng (có {negatives})"
    );
}

#[test]
fn run_coder_gate_reports_approval_hash_violation() {
    // Ca 03: storyboard.json đã đổi sau khi duyệt, nên run_coder_gate phải báo CODER_APPROVAL_HASH.
    let report = izumi_gate::coder::run_coder_gate(&case_dir("03_hash_stale"), false, None);
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.code == "CODER_APPROVAL_HASH"),
        "thiếu CODER_APPROVAL_HASH: {:?}",
        report.violations
    );
    assert!(!report.passed, "ca lệch hash không được PASS");
}
