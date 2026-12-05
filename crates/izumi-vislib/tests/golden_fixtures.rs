//! Đối chiếu với `validate.ts` (bất đối xứng đi lên, Chặng 4 · 4.1).
//!
//! Golden `tests/golden_lessons/fixtures/vislib/validate.golden.json` do
//! `apps/opencut/apps/intro/scripts/vislib_golden.ts` sinh từ chính `validate.ts`.
//! Quy tắc: mọi LỖI Rust phải có trong golden của cùng file (đúng từng ký tự).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use izumi_vislib::validate::validate;
use izumi_vislib::{parse_visuals, Report};
use serde::Deserialize;

#[derive(Deserialize)]
struct GoldenEntry {
    errors: Vec<String>,
    #[allow(dead_code)]
    warnings: Vec<String>,
}

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures/vislib")
}

fn load_golden() -> BTreeMap<String, GoldenEntry> {
    let path = fixtures_dir().join("validate.golden.json");
    let text = std::fs::read_to_string(&path).expect("đọc validate.golden.json");
    serde_json::from_str(&text).expect("validate.golden.json phải là JSON hợp lệ")
}

fn fixture_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(fixtures_dir())
        .expect("đọc thư mục fixture")
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".visuals.json"))
        .collect();
    names.sort();
    names
}

fn check(name: &str) -> Report {
    let text = std::fs::read_to_string(fixtures_dir().join(name)).expect("đọc fixture");
    let (file, raw) =
        parse_visuals(&text).unwrap_or_else(|e| panic!("{name} phải parse được: {e}"));
    validate(&file, &raw)
}

#[test]
fn golden_covers_exactly_the_fixture_files() {
    let golden = load_golden();
    let names = fixture_names();
    let golden_names: Vec<String> = golden.keys().cloned().collect();
    assert_eq!(
        names, golden_names,
        "fixture và golden lệch nhau: chạy lại vislib_golden.ts"
    );
}

#[test]
fn every_fixture_parses_with_no_unknown_keys() {
    for name in fixture_names() {
        let report = check(&name);
        assert!(
            report.unknown_keys.is_empty(),
            "{name} có khóa ngoài schema: {:?}",
            report.unknown_keys
        );
    }
}

#[test]
fn rust_errors_are_subset_of_validate_ts_errors() {
    let golden = load_golden();
    for name in fixture_names() {
        let expected = &golden[&name].errors;
        let report = check(&name);
        for err in &report.errors {
            assert!(
                expected.contains(err),
                "{name}: Rust báo lỗi mà validate.ts không báo (lỗ hổng bất đối xứng): {err}"
            );
        }
    }
}

#[test]
fn ported_rules_match_validate_ts_exactly_on_fixtures() {
    // Trên các fixture hiện có, mọi lỗi validate.ts đều thuộc luật đã port: hai tập phải bằng nhau.
    // Nếu sau này thêm fixture có lỗi thuộc luật chưa port, test này sẽ đỏ và phải ghi rõ lý do.
    let golden = load_golden();
    for name in fixture_names() {
        let mut expected = golden[&name].errors.clone();
        let mut got = check(&name).errors;
        expected.sort();
        got.sort();
        assert_eq!(got, expected, "{name}: lỗi Rust khác validate.ts");
    }
}

/// Quét toàn bộ kho bài thật: `IZUMI_LESSONS_DIR=<thư mục lessons> cargo test -p izumi-vislib -- --ignored`.
/// Mục tiêu đợt 1: 100% file parse được (không phụ thuộc luật nào).
#[test]
#[ignore = "cần IZUMI_LESSONS_DIR trỏ tới kho bài thật"]
fn whole_lesson_corpus_parses() {
    let dir = std::env::var("IZUMI_LESSONS_DIR").expect("đặt IZUMI_LESSONS_DIR");
    let reports = izumi_vislib::scan::check_path(Path::new(&dir)).expect("quét kho");
    assert!(
        !reports.is_empty(),
        "không có file *.visuals.json trong {dir}"
    );
    let failed: Vec<&str> = reports
        .iter()
        .filter(|f| f.parse_error.is_some())
        .map(|f| f.path.as_str())
        .collect();
    assert!(
        failed.is_empty(),
        "{} file không parse được: {failed:?}",
        failed.len()
    );
}
