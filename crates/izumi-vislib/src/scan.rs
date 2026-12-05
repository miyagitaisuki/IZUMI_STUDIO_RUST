//! Quét một file hoặc cả thư mục `*.visuals.json` (dùng cho `izumi vislib validate` trên kho bài).

use std::path::{Path, PathBuf};

use crate::error::VislibError;
use crate::parse_visuals;
use crate::validate::{validate, Report};

/// Kết quả của một file: hoặc lỗi parse, hoặc báo cáo kiểm.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct FileReport {
    pub path: String,
    pub parse_error: Option<String>,
    pub report: Option<Report>,
}

/// Kiểm `target`: nếu là file thì kiểm đúng file đó; nếu là thư mục thì quét đệ quy.
/// Kết quả xếp theo đường dẫn để đầu ra ổn định giữa các lần chạy.
pub fn check_path(target: &Path) -> Result<Vec<FileReport>, VislibError> {
    let mut paths: Vec<PathBuf> = if target.is_dir() {
        let mut found = Vec::new();
        for entry in walkdir::WalkDir::new(target) {
            let entry = entry.map_err(|e| VislibError::Walk {
                path: target.to_path_buf(),
                message: e.to_string(),
            })?;
            if entry.file_type().is_file() && is_visuals_file(entry.path()) {
                found.push(entry.into_path());
            }
        }
        found
    } else {
        vec![target.to_path_buf()]
    };
    paths.sort();

    paths.iter().map(|p| check_file(p)).collect()
}

fn is_visuals_file(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.ends_with(".visuals.json"))
}

/// Kiểm một file. Lỗi đọc file là lỗi I/O (dừng cả lần quét); lỗi parse chỉ ghi vào báo cáo của file đó.
pub fn check_file(path: &Path) -> Result<FileReport, VislibError> {
    let text = std::fs::read_to_string(path).map_err(|source| VislibError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let display = path.display().to_string();
    match parse_visuals(&text) {
        Ok((file, raw)) => Ok(FileReport {
            path: display,
            parse_error: None,
            report: Some(validate(&file, &raw)),
        }),
        Err(err) => Ok(FileReport {
            path: display,
            parse_error: Some(err.to_string()),
            report: None,
        }),
    }
}
