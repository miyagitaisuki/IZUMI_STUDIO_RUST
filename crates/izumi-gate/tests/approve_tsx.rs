//! Lệnh duyệt TSX (P1 #11): chuẩn bị và ghi `build/.approved_tsx_hash`.
//! Chỉ ghi khi bài không còn lỗi gate Coder (không duyệt code đang lỗi).

use std::fs;
use std::path::{Path, PathBuf};

use izumi_gate::tsx_approval::{
    prepare_tsx_approval, tsx_approval_violation, write_tsx_approval, TSX_APPROVAL_FILE,
};

/// Bài parity hợp lệ (có make_visuals và TSX), sao chép ra thư mục tạm, bỏ file duyệt cũ.
fn valid_lesson(tag: &str) -> PathBuf {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/parity_coder_py/19_tsc_valid");
    // Đặt trong cây repo (CARGO_TARGET_TMPDIR): tsc của gate tìm tsconfig theo tổ tiên thư mục bài.
    let dst = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("approve_{tag}"));
    let _ = fs::remove_dir_all(&dst);
    copy_dir(&src, &dst);
    let _ = fs::remove_file(dst.join(TSX_APPROVAL_FILE));
    dst
}

fn copy_dir(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).expect("tạo thư mục đích");
    for entry in fs::read_dir(src).expect("đọc thư mục nguồn").flatten() {
        let from = entry.path();
        let to = dst.join(entry.file_name());
        if from.is_dir() {
            copy_dir(&from, &to);
        } else {
            fs::copy(&from, &to).expect("sao chép file");
        }
    }
}

#[test]
fn prepare_lists_tsx_sorted_with_digest_and_writes_nothing() {
    let dir = valid_lesson("prepare");
    let prep = prepare_tsx_approval(&dir).expect("bài hợp lệ phải chuẩn bị được");
    assert!(!prep.files.is_empty());
    let names: Vec<&str> = prep.files.iter().map(|(rel, _)| rel.as_str()).collect();
    // CLONE_REASON: cần giữ `names` gốc để so với bản đã sắp xếp.
    let mut sorted = names.clone();
    sorted.sort();
    assert_eq!(names, sorted, "danh sách file phải được sắp theo đường dẫn");
    assert_eq!(prep.digest.len(), 64);
    assert!(
        !dir.join(TSX_APPROVAL_FILE).exists(),
        "chuẩn bị (không --yes) không được ghi file duyệt"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_creates_approval_that_gate_accepts() {
    let dir = valid_lesson("write");
    let prep = prepare_tsx_approval(&dir).expect("chuẩn bị");
    write_tsx_approval(&dir, &prep).expect("ghi duyệt");
    let files: Vec<PathBuf> = prep.files.iter().map(|(rel, _)| dir.join(rel)).collect();
    assert!(
        tsx_approval_violation(&dir, &files).is_none(),
        "sau khi duyệt, khóa TSX phải qua"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn blocked_tsx_cannot_be_approved() {
    let dir = valid_lesson("blocked");
    // Import cấm: gate Coder báo lỗi chặn, nên không được duyệt.
    fs::write(
        dir.join("custom_scenes/hero.tsx"),
        "import fs from 'fs';\nexport const Hero = () => null;\n",
    )
    .expect("ghi TSX lỗi");
    let err = prepare_tsx_approval(&dir).expect_err("bài còn lỗi chặn phải bị từ chối");
    assert!(
        err.contains("CODER_TSX_IMPORT"),
        "phải báo đúng lỗi import cấm (không phải lỗi môi trường): {err}"
    );
    assert!(!dir.join(TSX_APPROVAL_FILE).exists());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn lesson_without_tsx_has_nothing_to_approve() {
    let dir = std::env::temp_dir().join(format!("izumi_approve_none_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("tạo thư mục");
    let err = prepare_tsx_approval(&dir).expect_err("không có TSX thì không có gì để duyệt");
    assert!(err.contains("không có"), "thông báo phải nói rõ: {err}");
    let _ = fs::remove_dir_all(&dir);
}
