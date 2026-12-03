//! Property test (`proptest`) cho các phần có biên số học hoặc parse chuỗi của `izumi-gate`.

use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use izumi_gate::director::{validate_short_order, CueRef, ShortSpec};
use izumi_gate::hash::{normalize_lf, sha256_normalized, strip_bom};
use izumi_gate::report::Severity;
use izumi_gate::run_director_gate;
use izumi_gate::tsx_ast::check_tsx_source;
use proptest::prelude::*;

static CASE_ID: AtomicU64 = AtomicU64::new(0);

/// Độ dài UTF-8 của BOM (U+FEFF) = 3 byte.
const BOM_LEN: usize = '\u{feff}'.len_utf8();

fn fresh_dir(tag: &str) -> std::path::PathBuf {
    let id = CASE_ID.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("izumi_prop_{tag}_{}_{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Số vi phạm kỳ vọng, tính bằng cách khác với bản cài đặt (cửa sổ trượt thay cho vòng lặp có `prev`).
fn expected_violations(start: (usize, usize), grammar: usize, examples: &[usize]) -> usize {
    let start_bad = usize::from(start.0 > start.1 || start.1 >= grammar);
    let chain: Vec<usize> = std::iter::once(grammar)
        .chain(examples.iter().copied())
        .collect();
    let order_bad = chain.windows(2).filter(|w| w[1] <= w[0]).count();
    start_bad + order_bad
}

fn make_short(start: (usize, usize), grammar: usize, examples: &[usize]) -> ShortSpec {
    ShortSpec {
        start,
        grammar: CueRef { cue: grammar },
        examples: examples.iter().map(|&cue| CueRef { cue }).collect(),
    }
}

proptest! {
    /// Văn bản không có `\r` hay BOM đầu: thêm BOM và đổi LF -> CRLF không được đổi hash.
    #[test]
    fn hash_ignores_bom_and_crlf(body in "[a-z \n日本語]{0,120}") {
        let crlf_with_bom = format!("\u{feff}{}", body.replace('\n', "\r\n"));
        prop_assert_eq!(sha256_normalized(&body), sha256_normalized(&crlf_with_bom));
    }

    #[test]
    fn normalize_lf_never_leaves_crlf(raw in any::<String>()) {
        prop_assert!(!normalize_lf(&raw).contains("\r\n"));
    }

    /// `strip_bom` chỉ bỏ tối đa một BOM đầu, và kết quả luôn là hậu tố của đầu vào.
    #[test]
    fn strip_bom_removes_at_most_one_leading_bom(raw in any::<String>()) {
        let stripped = strip_bom(&raw);
        prop_assert!(raw.ends_with(stripped));
        prop_assert!(raw.len() - stripped.len() <= BOM_LEN);
    }

    #[test]
    fn short_order_matches_independent_oracle(
        a in 0usize..20,
        b in 0usize..20,
        grammar in 0usize..20,
        examples in prop::collection::vec(0usize..20, 0..8),
    ) {
        let short = make_short((a, b), grammar, &examples);
        let got = validate_short_order(&short, 0, "plan.json");
        prop_assert_eq!(got.len(), expected_violations((a, b), grammar, &examples));
        prop_assert!(got.iter().all(|v| v.code == "DIR_CUE_ORDER" && v.severity == Severity::Error));
    }

    /// Giá trị cực đại không được làm tràn số hay panic.
    #[test]
    fn short_order_handles_extreme_values(
        a in prop::sample::select(vec![0usize, 1, usize::MAX - 1, usize::MAX]),
        b in prop::sample::select(vec![0usize, 1, usize::MAX - 1, usize::MAX]),
        grammar in prop::sample::select(vec![0usize, 1, usize::MAX - 1, usize::MAX]),
        examples in prop::collection::vec(
            prop::sample::select(vec![0usize, 1, usize::MAX - 1, usize::MAX]), 0..6),
    ) {
        let short = make_short((a, b), grammar, &examples);
        let got = validate_short_order(&short, 0, "plan.json");
        prop_assert_eq!(got.len(), expected_violations((a, b), grammar, &examples));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    /// Nội dung tuỳ ý trong các file kế hoạch không được làm gate panic, và báo cáo luôn nhất quán.
    #[test]
    fn director_gate_never_panics_on_arbitrary_plan_files(
        kind in 0usize..4,
        content in prop::collection::vec(any::<char>(), 0..160)
            .prop_map(|chars| chars.into_iter().collect::<String>()),
    ) {
        let dir = fresh_dir("director");
        let file = ["director_plan.json", "director_plan.yaml", "storyboard.json", "project.yaml"][kind];
        fs::write(dir.join(file), &content).expect("write fixture");

        let report = run_director_gate(&dir, false);
        let errors = report.violations.iter().filter(|v| v.severity == Severity::Error).count();
        prop_assert_eq!(report.error_count, errors);
        prop_assert_eq!(report.passed, errors == 0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// Mã TSX tuỳ ý: không panic, mọi vi phạm đều có mã không rỗng.
    #[test]
    fn tsx_checker_never_panics_on_arbitrary_source(
        source in prop::collection::vec(any::<char>(), 0..200)
            .prop_map(|chars| chars.into_iter().collect::<String>()),
    ) {
        let violations = check_tsx_source("custom_scenes/Fuzz.tsx", &source);
        prop_assert!(violations.iter().all(|v| !v.code.is_empty()));
    }
}
