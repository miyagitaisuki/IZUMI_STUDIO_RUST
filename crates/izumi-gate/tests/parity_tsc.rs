//! Parity luật `tsc --noEmit` của gate Coder (`CODER_TSX_TSC`), so với `golden_tsc.json` sinh từ
//! `apps/opencut/pipeline/3_gate_coder.py` bằng `python tools/gen_coder_parity_golden.py --tsc`.
//!
//! Golden này phụ thuộc công cụ: cần `bun install --frozen-lockfile` ở gốc repo. Test chạy `tsc` thật,
//! nên chỉ có nghĩa trong môi trường đã cài node_modules (CI job `opencut-media`, Core Workspace).
//! Không sửa golden để khớp Rust (quy tắc 13).

use std::collections::BTreeMap;
use std::path::PathBuf;

use izumi_gate::run_coder_gate;
use serde::Deserialize;

const GOLDEN_TSC: &str = include_str!("parity_coder_py/golden_tsc.json");

#[derive(Deserialize)]
struct Golden {
    run_tsc: bool,
    cases: BTreeMap<String, Case>,
}

// Chỉ so mã TSX_TSC. Exit code và các mã khác do parity khác giữ; ca 01 (EMPTY_SCENES) là khoảng lệch
// đã biết của luật đếm cảnh, không thuộc phạm vi PR tsc.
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
fn tsc_counts_match_python_golden_for_every_case() {
    let golden: Golden = serde_json::from_str(GOLDEN_TSC).expect("golden_tsc là JSON hợp lệ");
    assert!(golden.run_tsc, "golden_tsc phải được sinh với run_tsc=true");
    assert!(!golden.cases.is_empty(), "golden phải có ca");

    let mut tsc_failing_cases = 0usize;
    let mut tsc_passing_tsx_cases = 0usize;
    for (name, case) in &golden.cases {
        let report = run_coder_gate(&case_dir(name), false, None);
        let rust_n = report
            .violations
            .iter()
            .filter(|v| v.code == "CODER_TSX_TSC")
            .count();
        let py_n = case.codes.get("TSX_TSC").copied().unwrap_or(0) as usize;
        assert_eq!(
            rust_n, py_n,
            "ca {name}: CODER_TSX_TSC Rust={rust_n} Python={py_n}"
        );

        if py_n > 0 {
            tsc_failing_cases += 1;
        } else if name.contains("tsx") || name.contains("tsc") {
            tsc_passing_tsx_cases += 1;
        }
    }
    // Parity vô nghĩa nếu không có ca tsc thật sự fail và ca TSX hợp lệ đi qua tsc.
    assert!(tsc_failing_cases >= 1, "cần ít nhất 1 ca TSX_TSC fail");
    assert!(
        tsc_passing_tsx_cases >= 1,
        "cần ít nhất 1 ca TSX hợp lệ đi qua tsc"
    );
}
