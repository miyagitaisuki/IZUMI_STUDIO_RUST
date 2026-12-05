//! Đếm cảnh của gate Coder khớp `3_gate_coder.py` (lời gọi `L.vn/conv/...` qua AST, không đếm chuỗi).
//! Hồi quy: trước đây `01_pass_creative` (có `L.vn` và `L.conv`) bị đếm 0 cảnh và báo `CODER_EMPTY_SCENES` giả.

use std::path::PathBuf;

use izumi_gate::run_coder_gate;

fn case(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/parity_coder_py")
        .join(name)
}

#[test]
fn builder_calls_are_counted_like_python() {
    // Python: scene_calls = 2 (L.vn, L.conv), custom_scene_calls = 0.
    let report = run_coder_gate(&case("01_pass_creative"), false, None);
    assert_eq!(report.metrics.total_scenes, 2);
    assert_eq!(report.metrics.custom_scenes, 0);
    assert_eq!(report.metrics.vislib_scenes, 2);
    assert!(
        !report
            .violations
            .iter()
            .any(|v| v.code == "CODER_EMPTY_SCENES"),
        "bài có cảnh không được báo CODER_EMPTY_SCENES"
    );
}

#[test]
fn comments_and_strings_are_not_scenes() {
    // Ca 13: `L.vn` trong chú thích và chuỗi không được tính; chỉ `L.vn("a")` thật là 1 cảnh.
    // Python: scene_calls = 1, custom_scene_calls = 0.
    let report = run_coder_gate(&case("13_coverage_ignores_comment_string"), false, None);
    assert_eq!(report.metrics.total_scenes, 1);
    assert_eq!(report.metrics.custom_scenes, 0);
}
