//! Khóa duyệt TSX (P1 #11): `build/.approved_tsx_hash` phải khớp băm nội dung `custom_scenes/**/*.tsx`.
//!
//! Lý do: hash duyệt của Director (`build/.approved_hash`) chỉ phủ `storyboard.json`, còn TSX do Coder
//! viết SAU khi duyệt và chưa có người duyệt. Thầy duyệt TSX một lần; gate chặn nếu TSX đổi sau đó.
//! Băm chuẩn hóa BOM/CRLF (như `sha256_normalized`) để checkout Windows không làm lệch hash.

use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::hash::sha256_normalized;

pub const TSX_APPROVAL_FILE: &str = "build/.approved_tsx_hash";

/// Băm gộp các file TSX đã sắp xếp theo đường dẫn tương đối (đổi tên file cũng đổi băm).
/// `Err` nếu không đọc được một file: gate phải báo lỗi, không được bỏ qua file đó.
pub fn tsx_digest(lesson_dir: &Path, tsx_files: &[PathBuf]) -> Result<String, String> {
    let mut entries: Vec<(String, String)> = Vec::with_capacity(tsx_files.len());
    for path in tsx_files {
        let rel = path
            .strip_prefix(lesson_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = fs::read(path).map_err(|e| format!("không đọc được {rel}: {e}"))?;
        let content = String::from_utf8_lossy(&bytes);
        entries.push((rel, sha256_normalized(&content)));
    }
    entries.sort();
    let mut hasher = Sha256::new();
    for (rel, digest) in &entries {
        hasher.update(rel.as_bytes());
        hasher.update(b"\n");
        hasher.update(digest.as_bytes());
        hasher.update(b"\n");
    }
    Ok(hex::encode(hasher.finalize()))
}

/// Kết quả chuẩn bị duyệt: danh sách (đường dẫn tương đối, băm từng file) đã sắp xếp và băm gộp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsxApprovalPlan {
    pub files: Vec<(String, String)>,
    pub digest: String,
}

/// Liệt kê `custom_scenes/**/*.tsx` đúng như gate Coder (đệ quy, sắp xếp).
fn collect_tsx(lesson_dir: &Path) -> Vec<PathBuf> {
    let custom = lesson_dir.join("custom_scenes");
    if !custom.is_dir() {
        return Vec::new();
    }
    let mut out: Vec<PathBuf> = walkdir::WalkDir::new(&custom)
        .into_iter()
        .flatten()
        .map(|e| e.into_path())
        .filter(|p| p.is_file() && p.extension().and_then(|e| e.to_str()) == Some("tsx"))
        .collect();
    out.sort();
    out
}

/// Chuẩn bị duyệt TSX cho người duyệt xem trước. Không ghi gì.
///
/// Từ chối (`Err`) khi: không có TSX, hoặc bài còn lỗi gate Coder (trừ chính khóa duyệt).
/// Không duyệt code đang lỗi là chủ đích: thầy chỉ duyệt thứ đã qua gate.
pub fn prepare_tsx_approval(lesson_dir: &Path) -> Result<TsxApprovalPlan, String> {
    let tsx = collect_tsx(lesson_dir);
    if tsx.is_empty() {
        return Err("không có custom_scenes/*.tsx nào: không có gì để duyệt".to_string());
    }
    let report = crate::coder::run_coder_gate(lesson_dir, false, None);
    let blockers: Vec<String> = report
        .violations
        .iter()
        .filter(|v| v.severity == crate::report::Severity::Error && v.code != "CODER_APPROVAL_TSX")
        .map(|v| format!("{}: {}", v.code, v.message))
        .collect();
    if !blockers.is_empty() {
        return Err(format!(
            "bài còn {} lỗi chặn, chưa duyệt được:\n{}",
            blockers.len(),
            blockers.join("\n")
        ));
    }
    let digest = tsx_digest(lesson_dir, &tsx)?;
    let mut files = Vec::with_capacity(tsx.len());
    for path in &tsx {
        let rel = path
            .strip_prefix(lesson_dir)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = fs::read(path).map_err(|e| format!("không đọc được {rel}: {e}"))?;
        files.push((rel, sha256_normalized(&String::from_utf8_lossy(&bytes))));
    }
    Ok(TsxApprovalPlan { files, digest })
}

/// Ghi `build/.approved_tsx_hash` từ một kế hoạch đã chuẩn bị. Trả về đường dẫn file đã ghi.
pub fn write_tsx_approval(lesson_dir: &Path, plan: &TsxApprovalPlan) -> Result<PathBuf, String> {
    let path = lesson_dir.join(TSX_APPROVAL_FILE);
    let parent = path.parent().ok_or("đường dẫn duyệt không hợp lệ")?;
    fs::create_dir_all(parent).map_err(|e| format!("không tạo được build/: {e}"))?;
    // BTreeMap cho thứ tự khóa ổn định, file duyệt diff được trên git.
    let files: std::collections::BTreeMap<&str, &str> = plan
        .files
        .iter()
        .map(|(rel, d)| (rel.as_str(), d.as_str()))
        .collect();
    let body = serde_json::json!({ "tsx_sha256": plan.digest, "files": files });
    let text = serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?;
    fs::write(&path, format!("{text}\n"))
        .map_err(|e| format!("không ghi được {}: {e}", path.display()))?;
    Ok(path)
}

/// Lý do vi phạm nếu TSX chưa được duyệt hoặc đã đổi sau khi duyệt; `None` nếu hợp lệ
/// hoặc không có file TSX nào (không có gì để duyệt).
pub fn tsx_approval_violation(lesson_dir: &Path, tsx_files: &[PathBuf]) -> Option<String> {
    if tsx_files.is_empty() {
        return None;
    }
    let actual = match tsx_digest(lesson_dir, tsx_files) {
        Ok(d) => d,
        Err(msg) => return Some(format!("tsx approval: {msg}")),
    };
    let approval = lesson_dir.join(TSX_APPROVAL_FILE);
    let Ok(raw) = fs::read_to_string(&approval) else {
        return Some(format!(
            "tsx approval: chưa có {TSX_APPROVAL_FILE} — thầy cần duyệt custom_scenes/*.tsx trước khi render"
        ));
    };
    let data: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(err) => return Some(format!("tsx approval: {TSX_APPROVAL_FILE} hỏng: {err}")),
    };
    match data.get("tsx_sha256").and_then(|v| v.as_str()) {
        Some(expected) if expected == actual => None,
        Some(expected) => {
            let shown: String = expected.chars().take(12).collect();
            Some(format!(
                "tsx approval: custom_scenes/*.tsx đã đổi sau khi duyệt (duyệt {shown}, hiện {}) — thầy cần duyệt lại",
                &actual[..12]
            ))
        }
        None => Some(format!(
            "tsx approval: {TSX_APPROVAL_FILE} thiếu trường tsx_sha256"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lesson(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_tsx_appr_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("custom_scenes/sub")).expect("tạo thư mục");
        fs::create_dir_all(dir.join("build")).expect("tạo build");
        dir
    }

    fn write_approval(dir: &Path, tsx: &[PathBuf]) {
        let digest = tsx_digest(dir, tsx).expect("băm được");
        fs::write(
            dir.join(TSX_APPROVAL_FILE),
            serde_json::json!({ "tsx_sha256": digest }).to_string(),
        )
        .expect("ghi duyệt");
    }

    #[test]
    fn no_tsx_needs_no_approval() {
        let dir = lesson("none");
        assert!(tsx_approval_violation(&dir, &[]).is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tsx_without_approval_file_is_blocked() {
        let dir = lesson("missing");
        let f = dir.join("custom_scenes/A.tsx");
        fs::write(&f, "export const A = 1;\n").expect("ghi tsx");
        let msg = tsx_approval_violation(&dir, std::slice::from_ref(&f));
        assert!(msg.is_some(), "TSX chưa duyệt phải bị chặn");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn approved_tsx_passes_until_edited() {
        let dir = lesson("edit");
        let f = dir.join("custom_scenes/A.tsx");
        fs::write(&f, "export const A = 1;\n").expect("ghi tsx");
        // CLONE_REASON: giữ `f` để còn ghi lại nội dung sau khi duyệt.
        let files = vec![f.clone()];
        write_approval(&dir, &files);
        assert!(
            tsx_approval_violation(&dir, &files).is_none(),
            "đã duyệt thì qua"
        );

        fs::write(&f, "export const A = 2;\n").expect("sửa tsx sau duyệt");
        assert!(
            tsx_approval_violation(&dir, &files).is_some(),
            "sửa TSX sau khi duyệt phải bị chặn (lỗ hổng #11)"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn adding_or_renaming_a_tsx_breaks_approval() {
        let dir = lesson("add");
        let a = dir.join("custom_scenes/A.tsx");
        fs::write(&a, "export const A = 1;\n").expect("ghi A");
        write_approval(&dir, std::slice::from_ref(&a));
        let b = dir.join("custom_scenes/sub/B.tsx");
        fs::write(&b, "export const B = 1;\n").expect("ghi B");
        // CLONE_REASON: `a` còn dùng để băm; test cần cả hai file trong danh sách.
        let both = vec![a.clone(), b];
        assert!(
            tsx_approval_violation(&dir, &both).is_some(),
            "thêm file TSX mới phải làm mất hiệu lực duyệt"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn crlf_and_lf_have_the_same_digest() {
        let dir = lesson("crlf");
        let f = dir.join("custom_scenes/A.tsx");
        fs::write(&f, "export const A = 1;\n").expect("ghi LF");
        let lf = tsx_digest(&dir, std::slice::from_ref(&f)).expect("băm LF");
        fs::write(&f, "export const A = 1;\r\n").expect("ghi CRLF");
        let crlf = tsx_digest(&dir, std::slice::from_ref(&f)).expect("băm CRLF");
        assert_eq!(
            lf, crlf,
            "checkout Windows (CRLF) không được làm lệch duyệt"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn corrupt_approval_file_is_blocked() {
        let dir = lesson("corrupt");
        let f = dir.join("custom_scenes/A.tsx");
        fs::write(&f, "export const A = 1;\n").expect("ghi tsx");
        fs::write(dir.join(TSX_APPROVAL_FILE), "{không phải json").expect("ghi hỏng");
        assert!(tsx_approval_violation(&dir, std::slice::from_ref(&f)).is_some());
        let _ = fs::remove_dir_all(&dir);
    }
}
