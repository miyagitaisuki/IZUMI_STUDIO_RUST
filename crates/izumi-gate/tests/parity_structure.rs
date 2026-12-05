//! Parity kiểm tra cấu trúc `make_visuals.py` của gate Coder (`CODER_VISLIB_IMPORT`, `CODER_LESSON_INIT`,
//! `CODER_SAVE_CALL`), so với `golden.json` sinh từ `apps/opencut/pipeline/3_gate_coder.py`
//! (`tools/gen_coder_parity_golden.py`).
//!
//! Số lỗi mỗi mã trong mỗi ca phải khớp golden Python đúng từng con số. Không sửa golden để khớp Rust (quy tắc 13).

use std::collections::BTreeMap;
use std::path::PathBuf;

use izumi_gate::run_coder_gate;
use serde::Deserialize;

const GOLDEN: &str = include_str!("parity_coder_py/golden.json");

/// Ánh xạ mã Python -> mã Rust cho nhóm kiểm tra cấu trúc.
const STRUCTURE_CODES: &[(&str, &str)] = &[
    ("VISLIB_IMPORT", "CODER_VISLIB_IMPORT"),
    ("LESSON_INIT", "CODER_LESSON_INIT"),
    ("SAVE_CALL", "CODER_SAVE_CALL"),
];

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
fn structure_counts_match_python_golden_for_every_case() {
    let golden: Golden = serde_json::from_str(GOLDEN).expect("golden là JSON hợp lệ");
    assert!(!golden.cases.is_empty(), "golden phải có ca");

    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    for (name, case) in &golden.cases {
        let report = run_coder_gate(&case_dir(name), false, None);
        for (py_code, rust_code) in STRUCTURE_CODES {
            let rust_n = report
                .violations
                .iter()
                .filter(|v| v.code == *rust_code)
                .count();
            let py_n = case.codes.get(*py_code).copied().unwrap_or(0) as usize;
            assert_eq!(
                rust_n, py_n,
                "ca {name}: {rust_code} Rust={rust_n} Python={py_n}"
            );
            if py_n > 0 {
                *seen.entry(py_code).or_insert(0) += 1;
            }
        }
    }
    // Parity vô nghĩa nếu thiếu ca thật sự vi phạm từng luật.
    for (py_code, _) in STRUCTURE_CODES {
        assert!(
            seen.get(py_code).copied().unwrap_or(0) >= 1,
            "cần ít nhất 1 ca vi phạm {py_code}"
        );
    }
}
