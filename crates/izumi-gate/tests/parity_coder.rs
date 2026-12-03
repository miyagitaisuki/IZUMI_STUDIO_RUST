//! Parity test suite cho Gate Coder (`crates/izumi-gate/src/coder.rs` + `tsx_ast.rs`).
//!
//! Phủ >= 25 ca mẫu trong `tests/parity_coder/<ca>/` đối chiếu với `coder_golden.json`:
//!   - import cho phép & import cấm (`node:*`, external pkg, parent traversal `..`, `export from`, `export *`, dynamic `import()`, `require()`)
//!   - API nguy hiểm (`eval`, `fetch`, `window.open`, `globalThis["eval"]`, `dangerouslySetInnerHTML`)
//!   - raw furigana rò rỉ ngoài `<RubyText />` / `parseRuby()`
//!   - TSX lỗi cú pháp (không panic)
//!   - SHA-256 script hash khớp/lệch/thiếu file/path traversal + chuẩn hóa BOM/CRLF
//!   - tỉ lệ 50/50 (`CODER_BALANCE_RATIO` warning: đạt ở non-strict, trượt ở strict)
//!   - overlay không hợp lệ & thư mục bài rỗng

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use izumi_gate::run_coder_gate;
use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct CoderGoldenCase {
    ok: bool,
    strict_ok: bool,
    expected_codes: Vec<String>,
    #[allow(dead_code)]
    description: String,
}

/// Cơ chế bánh cóc giống `parity_python.rs`:
/// - ca lệch chưa có trong danh sách -> fail (hồi quy mới)
/// - ca có trong danh sách nhưng đã khớp -> fail (xoá khỏi danh sách)
const KNOWN_DIVERGENCES: &[(&str, &str)] = &[];

fn parity_coder_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/parity_coder")
}

fn load_golden() -> BTreeMap<String, CoderGoldenCase> {
    let raw = fs::read_to_string(parity_coder_dir().join("coder_golden.json"))
        .expect("read coder_golden.json");
    serde_json::from_str(&raw).expect("parse coder_golden.json")
}

fn case_dirs() -> Vec<(String, PathBuf)> {
    let mut cases: Vec<(String, PathBuf)> = fs::read_dir(parity_coder_dir())
        .expect("read parity_coder dir")
        .filter_map(Result::ok)
        .filter(|e| e.path().is_dir())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    cases.sort();
    cases
}

#[test]
fn coder_golden_covers_at_least_20_cases_and_matches_dirs() {
    let golden = load_golden();
    let dirs: Vec<String> = case_dirs().into_iter().map(|(name, _)| name).collect();
    let keys: Vec<String> = golden.keys().cloned().collect();
    assert!(
        dirs.len() >= 20,
        "Chặng 0 mục 0.6 yêu cầu tối thiểu 20 ca parity Gate Coder, hiện có {}",
        dirs.len()
    );
    assert_eq!(
        dirs, keys,
        "coder_golden.json lệch với danh sách thư mục trong tests/parity_coder/"
    );
}

#[test]
fn coder_parity_cases_match_golden() {
    let golden = load_golden();
    let known: BTreeMap<&str, &str> = KNOWN_DIVERGENCES.iter().copied().collect();
    let mut unexpected = Vec::new();
    let mut resolved = Vec::new();

    for (case, dir) in case_dirs() {
        let expected = golden
            .get(&case)
            .unwrap_or_else(|| panic!("ca {case} thiếu trong coder_golden.json"));

        let report_normal = run_coder_gate(&dir, false, None);
        let report_strict = run_coder_gate(&dir, true, None);
        let actual_codes: Vec<&str> = report_normal
            .violations
            .iter()
            .map(|v| v.code.as_str())
            .collect();

        let codes_ok = expected
            .expected_codes
            .iter()
            .all(|code| actual_codes.contains(&code.as_str()));
        let matches = report_normal.passed == expected.ok
            && report_strict.passed == expected.strict_ok
            && codes_ok;

        match (!matches, known.contains_key(case.as_str())) {
            (true, false) => unexpected.push(format!(
                "{case} (normal={} exp={}, strict={} exp={}, codes={actual_codes:?} exp={:?})",
                report_normal.passed,
                expected.ok,
                report_strict.passed,
                expected.strict_ok,
                expected.expected_codes
            )),
            (false, true) => resolved.push(case),
            _ => {}
        }
    }

    assert!(
        unexpected.is_empty(),
        "Gate Coder lệch golden ở các ca chưa ghi nhận:\n{}",
        unexpected.join("\n")
    );
    assert!(
        resolved.is_empty(),
        "Các ca sau nay đã khớp, hãy xoá khỏi KNOWN_DIVERGENCES: {resolved:?}"
    );
    for name in known.keys() {
        assert!(
            golden.contains_key(*name),
            "KNOWN_DIVERGENCES có ca không tồn tại: {name}"
        );
    }
}

#[test]
fn coder_parity_includes_pass_fail_and_strict_warning_cases() {
    let golden = load_golden();
    assert!(
        golden.values().any(|v| v.ok && v.strict_ok),
        "thiếu ca đạt tuyệt đối"
    );
    assert!(golden.values().any(|v| !v.ok), "thiếu ca trượt lỗi cứng");
    assert!(
        golden.values().any(|v| v.ok && !v.strict_ok),
        "thiếu ca warning (đạt non-strict, trượt strict)"
    );
}
