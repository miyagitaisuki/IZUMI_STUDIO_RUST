#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::time::Duration;

use izumi_db::{IzumiDb, LessonJob};
use izumi_gate::report::GateReport;
use izumi_gate::tsx_approval::{
    prepare_tsx_approval, tsx_approval_violation, write_tsx_approval, TsxApprovalPlan,
    TSX_APPROVAL_FILE,
};
use izumi_sync::HandoffManifest;
use serde::Serialize;
use serde_json::{json, Value};

/// Trạng thái duyệt TSX hiển thị trên UI. Suy ra từ `izumi_gate::tsx_approval`, không băm lại ở đây.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum TsxApprovalStatus {
    /// Chưa có `build/.approved_tsx_hash`.
    Unapproved,
    /// Hash hiện tại khớp hash đã duyệt.
    Approved,
    /// Đã duyệt trước đó nhưng TSX đổi sau đó (hoặc file duyệt hỏng).
    ChangedAfterApproval,
    /// Bài còn lỗi gate Coder: không duyệt code đang lỗi.
    TsxError,
    /// Bài không có `custom_scenes/*.tsx` nào.
    NothingToApprove,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct TsxFileView {
    path: String,
    sha256: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
struct TsxApprovalView {
    status: TsxApprovalStatus,
    /// Lý do cụ thể (lỗi gate, file đã đổi...). `None` khi không cần nói thêm.
    message: Option<String>,
    files: Vec<TsxFileView>,
    /// Băm gộp đầy đủ; UI gửi lại đúng giá trị này khi xác nhận duyệt.
    aggregate_sha256: Option<String>,
    /// Nút "Duyệt & Ghi Hash" chỉ bật khi có kế hoạch duyệt hợp lệ và chưa duyệt.
    can_approve: bool,
}

impl TsxApprovalView {
    fn without_plan(status: TsxApprovalStatus, message: Option<String>) -> Self {
        Self {
            status,
            message,
            files: Vec::new(),
            aggregate_sha256: None,
            can_approve: false,
        }
    }

    fn from_plan(
        plan: &TsxApprovalPlan,
        status: TsxApprovalStatus,
        message: Option<String>,
    ) -> Self {
        Self {
            status,
            message,
            files: plan
                .files
                .iter()
                .map(|(path, sha256)| TsxFileView {
                    path: path.to_owned(),
                    sha256: sha256.to_owned(),
                })
                .collect(),
            aggregate_sha256: Some(plan.digest.to_owned()),
            can_approve: status != TsxApprovalStatus::Approved,
        }
    }
}

/// Có file `.tsx` nào trong cây `dir` không (chỉ kiểm tra sự có mặt, không băm).
fn contains_tsx(dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            contains_tsx(&path)
        } else {
            path.extension().and_then(|e| e.to_str()) == Some("tsx")
        }
    })
}

fn lesson_path(lesson_dir: &str) -> Result<PathBuf, String> {
    let path = PathBuf::from(lesson_dir.trim());
    if !path.is_dir() {
        return Err(format!("Lesson directory not found: {}", path.display()));
    }
    Ok(path)
}

/// Xem trước: chỉ đọc, không ghi file nào.
fn preview_view(lesson: &Path) -> TsxApprovalView {
    if !contains_tsx(&lesson.join("custom_scenes")) {
        return TsxApprovalView::without_plan(
            TsxApprovalStatus::NothingToApprove,
            Some("Bài không có custom_scenes/*.tsx nào: không có gì để duyệt.".to_string()),
        );
    }
    let plan = match prepare_tsx_approval(lesson) {
        Ok(plan) => plan,
        Err(msg) => return TsxApprovalView::without_plan(TsxApprovalStatus::TsxError, Some(msg)),
    };
    let paths: Vec<PathBuf> = plan.files.iter().map(|(rel, _)| lesson.join(rel)).collect();
    match tsx_approval_violation(lesson, &paths) {
        None => TsxApprovalView::from_plan(&plan, TsxApprovalStatus::Approved, None),
        // Chưa có file duyệt: trạng thái "chưa duyệt", lý do là thông điệp của gate.
        Some(msg) if !lesson.join(TSX_APPROVAL_FILE).exists() => {
            TsxApprovalView::from_plan(&plan, TsxApprovalStatus::Unapproved, Some(msg))
        }
        // Có file duyệt nhưng không khớp (TSX đổi, hoặc file duyệt hỏng).
        Some(msg) => {
            TsxApprovalView::from_plan(&plan, TsxApprovalStatus::ChangedAfterApproval, Some(msg))
        }
    }
}

/// Ghi hash duyệt. Từ chối nếu bài còn lỗi, hoặc TSX khác với bản người duyệt đã xem (`expected_digest`).
fn confirm_view(lesson: &Path, expected_digest: &str) -> Result<TsxApprovalView, String> {
    if !contains_tsx(&lesson.join("custom_scenes")) {
        return Err("Bài không có custom_scenes/*.tsx nào: không có gì để duyệt.".to_string());
    }
    let plan = prepare_tsx_approval(lesson)?;
    if plan.digest != expected_digest {
        return Err(
            "TSX đã thay đổi kể từ lần xem trước (hash khác). Bấm \"Xem trạng thái TSX\" rồi duyệt lại."
                .to_string(),
        );
    }
    write_tsx_approval(lesson, &plan)?;
    Ok(TsxApprovalView::from_plan(
        &plan,
        TsxApprovalStatus::Approved,
        None,
    ))
}

#[tauri::command]
fn preview_tsx_approval(lesson_dir: String) -> Result<TsxApprovalView, String> {
    let lesson = lesson_path(&lesson_dir)?;
    Ok(preview_view(&lesson))
}

#[tauri::command]
fn confirm_tsx_approval(
    lesson_dir: String,
    expected_digest: String,
) -> Result<TsxApprovalView, String> {
    let lesson = lesson_path(&lesson_dir)?;
    confirm_view(&lesson, expected_digest.trim())
}

fn normalize_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        "http://127.0.0.1:8700".to_string()
    } else {
        trimmed.to_string()
    }
}

#[tauri::command]
async fn cmd_hub_status(hub_url: String) -> Result<Value, String> {
    let endpoint = format!("{}/status", normalize_url(&hub_url));
    let client = reqwest::Client::new();
    let resp = client
        .get(&endpoint)
        .timeout(Duration::from_secs(3))
        .send()
        .await
        .map_err(|err| format!("Cannot reach Hub at {endpoint}: {err}"))?;
    resp.json::<Value>()
        .await
        .map_err(|err| format!("Invalid Hub JSON: {err}"))
}

#[tauri::command]
async fn cmd_hub_force_release(hub_url: String) -> Result<Value, String> {
    let endpoint = format!("{}/gpu/release", normalize_url(&hub_url));
    let client = reqwest::Client::new();
    let resp = client
        .post(&endpoint)
        .timeout(Duration::from_secs(3))
        .json(&json!({ "force": true }))
        .send()
        .await
        .map_err(|err| format!("Cannot reach Hub at {endpoint}: {err}"))?;
    resp.json::<Value>()
        .await
        .map_err(|err| format!("Invalid Hub JSON: {err}"))
}

#[tauri::command]
fn cmd_run_gate(lesson_dir: String, strict: bool) -> Result<GateReport, String> {
    let path = PathBuf::from(lesson_dir.trim());
    if !path.is_dir() {
        return Err(format!("Lesson directory not found: {}", path.display()));
    }
    Ok(izumi_gate::run_all_gates(&path, strict, None))
}

#[tauri::command]
fn cmd_list_jobs(db_path: String, limit: usize) -> Result<Vec<LessonJob>, String> {
    let path = PathBuf::from(db_path.trim());
    let db = IzumiDb::open(&path).map_err(|err| err.to_string())?;
    db.list_jobs(None, limit).map_err(|err| err.to_string())
}

#[tauri::command]
fn cmd_verify_handoff(lesson_dir: String) -> Result<HandoffManifest, String> {
    let path = PathBuf::from(lesson_dir.trim());
    izumi_sync::verify_handoff(&path).map_err(|err| err.to_string())
}

#[tauri::command]
fn cmd_export_ts(out_dir: String) -> Result<String, String> {
    let path = PathBuf::from(out_dir.trim());
    izumi_pipeline::schema::export_typescript_types(&path).map_err(|err| err.to_string())?;
    Ok(format!(
        "Exported TypeScript bindings to {}",
        path.display()
    ))
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            cmd_hub_status,
            cmd_hub_force_release,
            cmd_run_gate,
            cmd_list_jobs,
            cmd_verify_handoff,
            cmd_export_ts,
            preview_tsx_approval,
            confirm_tsx_approval,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| eprintln!("Izumi Studio UI error: {err}"));
}

#[cfg(test)]
mod tests {
    use super::normalize_url;

    #[test]
    fn normalizes_hub_url_cleanly() {
        assert_eq!(normalize_url(""), "http://127.0.0.1:8700");
        assert_eq!(
            normalize_url(" http://127.0.0.1:8701/ "),
            "http://127.0.0.1:8701"
        );
    }
}

/// Test duyệt TSX: dùng đúng bài parity hợp lệ của izumi-gate (cần `bun x tsc`, xem CI job Tauri).
#[cfg(test)]
mod tsx_approval_tests {
    use super::{confirm_view, preview_view, TsxApprovalStatus};
    use izumi_gate::tsx_approval::TSX_APPROVAL_FILE;
    use std::fs;
    use std::path::{Path, PathBuf};

    /// Sao chép bài hợp lệ vào `target/` của crate (nằm trong cây repo để tsc tìm được tsconfig).
    fn fixture_lesson(tag: &str) -> PathBuf {
        let src = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../crates/izumi-gate/tests/parity_coder_py/19_tsc_valid");
        let dst = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("target/tsx-approval-tests")
            .join(tag);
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
    fn accept_writes_hash_and_preview_reports_approved() {
        let dir = fixture_lesson("accept");
        let before = preview_view(&dir);
        assert_eq!(before.status, TsxApprovalStatus::Unapproved);
        assert!(before.can_approve, "chưa duyệt thì nút duyệt phải bật");
        assert!(!before.files.is_empty());
        let digest = before.aggregate_sha256.expect("có hash gộp");

        let after = confirm_view(&dir, &digest).expect("bài hợp lệ phải duyệt được");
        assert_eq!(after.status, TsxApprovalStatus::Approved);
        assert!(dir.join(TSX_APPROVAL_FILE).is_file(), "phải ghi file duyệt");

        let again = preview_view(&dir);
        assert_eq!(again.status, TsxApprovalStatus::Approved);
        assert!(!again.can_approve, "đã duyệt thì nút duyệt phải tắt");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn editing_after_approval_is_reported_and_stale_confirm_is_rejected() {
        let dir = fixture_lesson("edit");
        let digest = preview_view(&dir).aggregate_sha256.expect("có hash gộp");
        confirm_view(&dir, &digest).expect("duyệt lần đầu");

        let tsx = preview_view(&dir)
            .files
            .first()
            .map(|f| dir.join(&f.path))
            .expect("có file TSX");
        let original = fs::read_to_string(&tsx).expect("đọc TSX");
        fs::write(&tsx, format!("{original}\n// sửa sau khi duyệt\n")).expect("sửa TSX");

        let changed = preview_view(&dir);
        assert_eq!(changed.status, TsxApprovalStatus::ChangedAfterApproval);
        assert!(changed.can_approve, "TSX đổi thì được duyệt lại");
        let approval_before = fs::read_to_string(dir.join(TSX_APPROVAL_FILE)).expect("đọc duyệt");

        // Người duyệt đang cầm hash cũ: phải bị từ chối, file duyệt giữ nguyên.
        let err = confirm_view(&dir, &digest).expect_err("hash cũ phải bị từ chối");
        assert!(err.contains("đã thay đổi"), "thông điệp: {err}");
        let approval_after = fs::read_to_string(dir.join(TSX_APPROVAL_FILE)).expect("đọc duyệt");
        assert_eq!(
            approval_before, approval_after,
            "từ chối thì không được ghi"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn blocked_tsx_is_shown_as_error_and_confirm_writes_nothing() {
        let dir = fixture_lesson("blocked");
        fs::write(
            dir.join("custom_scenes/Bad.tsx"),
            "import fs from 'fs';\nexport const Bad = 1;\n",
        )
        .expect("ghi TSX lỗi");

        let view = preview_view(&dir);
        assert_eq!(view.status, TsxApprovalStatus::TsxError);
        assert!(!view.can_approve);
        assert!(view.aggregate_sha256.is_none());
        let msg = view.message.expect("có lý do lỗi");
        assert!(msg.contains("CODER_TSX_IMPORT"), "lý do: {msg}");

        let err = confirm_view(&dir, "bất-kỳ").expect_err("bài lỗi phải bị từ chối");
        assert!(err.contains("CODER_TSX_IMPORT"), "lỗi: {err}");
        assert!(
            !dir.join(TSX_APPROVAL_FILE).exists(),
            "không được ghi duyệt"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lesson_without_tsx_has_nothing_to_approve() {
        let dir = std::env::temp_dir().join(format!("izumi_ui_no_tsx_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("tạo bài trống");

        let view = preview_view(&dir);
        assert_eq!(view.status, TsxApprovalStatus::NothingToApprove);
        assert!(!view.can_approve);
        assert!(confirm_view(&dir, "x").is_err());
        assert!(!dir.join(TSX_APPROVAL_FILE).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
