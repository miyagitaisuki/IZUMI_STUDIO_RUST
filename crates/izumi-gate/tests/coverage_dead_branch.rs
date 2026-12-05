//! P1 #10: lời gọi cảnh nằm trong nhánh chết (`if False:`) không được tính độ phủ.
//! Python đếm cả nhánh chết nên cho qua; Rust cố ý chặt hơn (ghi ở PR #28, không nằm trong parity).

use std::fs;
use std::path::{Path, PathBuf};

use izumi_gate::report::Severity;
use izumi_gate::run_coder_gate;

/// Bài đạt (`01_pass_creative`) sao chép vào thư mục trong cây repo để test.
fn lesson_from_pass_fixture(tag: &str, make_visuals: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parity_coder_py/01_pass_creative");
    let dst = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("dead_branch_{tag}"));
    let _ = fs::remove_dir_all(&dst);
    copy_dir(&src, &dst);
    fs::write(dst.join("make_visuals.py"), make_visuals).expect("ghi make_visuals");
    dst
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("tạo thư mục");
    for entry in fs::read_dir(src).expect("đọc nguồn").flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to);
        } else {
            fs::copy(&from, &to).expect("sao chép");
        }
    }
}

fn error_codes(report: &izumi_gate::report::GateReport) -> Vec<String> {
    report
        .violations
        .iter()
        .filter(|v| v.severity == Severity::Error)
        // CLONE_REASON: chuyển mã lỗi thành String để trả về từ hàm trợ giúp.
        .map(|v| v.code.clone())
        .collect()
}

const LIVE: &str = "from scripts.vislib import *\n\nL = Lesson(__file__, title=\"case\")\nscenes = []\nscenes.append(L.vn(\"a\"))\nscenes.append(L.conv(\"b\"))\nL.save(scenes, check=True, strict=True)\n";

#[test]
fn live_calls_pass_coverage_as_baseline() {
    let dir = lesson_from_pass_fixture("live", LIVE);
    let report = run_coder_gate(&dir, false, None);
    assert!(
        report.passed,
        "nền: bài có đủ lời gọi phải qua: {:?}",
        error_codes(&report)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn calls_moved_into_dead_branch_do_not_count() {
    let dead = LIVE.replace(
        "scenes.append(L.vn(\"a\"))\nscenes.append(L.conv(\"b\"))",
        "if False:\n    scenes.append(L.vn(\"a\"))\n    scenes.append(L.conv(\"b\"))",
    );
    let dir = lesson_from_pass_fixture("dead", &dead);
    let report = run_coder_gate(&dir, false, None);
    let codes = error_codes(&report);
    assert!(
        codes.contains(&"CODER_COVERAGE_COUNT".to_string()),
        "{codes:?}"
    );
    assert!(
        codes.contains(&"CODER_COVERAGE_COMPONENT".to_string()),
        "{codes:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}
