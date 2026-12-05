//! Parity luật lane `factory` của gate Coder (`LANE_FACTORY`), so với golden sinh từ
//! `apps/opencut/pipeline/3_gate_coder.py` (`tools/gen_coder_parity_golden.py`).
//!
//! Số lỗi `LANE_FACTORY` của mỗi ca phải khớp golden Python đúng từng con số. Không sửa golden để khớp Rust (quy tắc 13).

use std::collections::BTreeMap;
use std::path::PathBuf;

use izumi_gate::lane::lane_violations;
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
fn lane_factory_counts_match_python_golden_for_every_case() {
    let golden: Golden = serde_json::from_str(GOLDEN).expect("golden là JSON hợp lệ");
    assert!(!golden.cases.is_empty(), "golden phải có ca");

    let mut factory_cases = 0usize;
    for (name, case) in &golden.cases {
        let py_n = case.codes.get("LANE_FACTORY").copied().unwrap_or(0) as usize;
        let rust_n = lane_violations(&case_dir(name))
            .iter()
            .filter(|v| v.code == "LANE_FACTORY")
            .count();
        assert_eq!(
            rust_n, py_n,
            "ca {name}: LANE_FACTORY Rust={rust_n} Python={py_n}"
        );
        if py_n > 0 {
            factory_cases += 1;
        }
    }
    // Phải có ca lane factory thật sự vi phạm (TSX, custom_scene, và chuẩn hoá lane), nếu không parity vô nghĩa.
    assert!(
        factory_cases >= 4,
        "cần ít nhất 4 ca factory vi phạm (có {factory_cases})"
    );
}
