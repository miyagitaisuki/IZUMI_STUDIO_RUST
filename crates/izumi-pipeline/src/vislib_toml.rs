//! Bước native `vislib_toml` (Chặng 4 · Mục 4.6 PR 1): dịch `visuals.toml`, gate rồi ghi `.visuals.json`.
//!
//! Log `<bai>/_logs/vislib_toml.log`: mỗi dòng một sự kiện JSON (`start`, `warning`, `error`, `done`),
//! dòng cuối là tóm tắt dễ đọc. Log bật mặc định tới khi nghiệm thu 5 bài thật (Chặng 4 DONE).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use izumi_vislib::{visuals_toml, AssetFs};
use serde::Serialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

/// Lane của gate khi dựng bằng TOML (bài mới là `creative`).
pub const TOML_LANE: &str = "creative";

/// Một file `.visuals.json` đã ghi.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct OutputSummary {
    pub name: String,
    pub sha256: String,
}

/// Kết quả khi bước thành công.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct VislibTomlReport {
    pub lesson: String,
    pub scenes: usize,
    pub ops: usize,
    pub files: Vec<OutputSummary>,
    pub duration_ms: u64,
}

#[derive(Debug, thiserror::Error)]
pub enum VislibTomlError {
    #[error("không đọc/ghi được '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("visuals.toml bị chặn: {count} lỗi (log: {log})")]
    Rejected { count: usize, log: PathBuf },
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// Lấy số thứ tự cảnh từ thông điệp kiểu `...: scenes[3] (...)`, rồi tra nhãn cảnh.
fn error_event(message: &str, labels: &[String]) -> Value {
    let index = message.find("scenes[").and_then(|at| {
        let digits: String = message[at + "scenes[".len()..]
            .chars()
            .take_while(char::is_ascii_digit)
            .collect();
        digits.parse::<usize>().ok()
    });
    let scene_id = index.and_then(|i| labels.get(i)).cloned();
    json!({
        "event": "error",
        "message": message,
        "scene_index": index,
        "scene_id": scene_id,
    })
}

fn write_log(log_path: &Path, events: &[Value], summary: &str) -> Result<(), VislibTomlError> {
    let mut body = String::new();
    for event in events {
        body.push_str(&event.to_string());
        body.push('\n');
    }
    body.push_str(summary);
    body.push('\n');
    if let Some(parent) = log_path.parent() {
        fs::create_dir_all(parent).map_err(|source| VislibTomlError::Io {
            path: parent.to_path_buf(),
            source,
        })?;
    }
    fs::write(log_path, body).map_err(|source| VislibTomlError::Io {
        path: log_path.to_path_buf(),
        source,
    })
}

/// Chạy bước `vislib_toml` trên `lesson_dir` (đọc `visuals.toml`, ghi `<name>.visuals.json`...).
///
/// Gate (`visuals_toml::check`) chặn mọi lỗi dịch hoặc lỗi luật; khi chặn, không ghi file đầu ra.
pub fn run_vislib_toml(
    lesson_dir: &Path,
    name: &str,
    public_dir: &Path,
    log_path: &Path,
    fs: &dyn AssetFs,
) -> Result<VislibTomlReport, VislibTomlError> {
    let started = Instant::now();
    let toml_path = lesson_dir.join("visuals.toml");
    let raw = fs::read_to_string(&toml_path).map_err(|source| VislibTomlError::Io {
        path: toml_path.clone(),
        source,
    })?;
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
    let labels = visuals_toml::scene_labels(text);
    let mut events = vec![json!({
        "event": "start",
        "lesson": name,
        "toml_sha256": sha256_hex(text.as_bytes()),
        "scenes": labels.len(),
    })];

    let findings = visuals_toml::check(text, lesson_dir, name, public_dir, TOML_LANE, fs);
    for warning in &findings.warnings {
        events.push(json!({"event": "warning", "message": warning}));
    }
    if !findings.errors.is_empty() {
        let count = findings.errors.len();
        for message in &findings.errors {
            events.push(error_event(message, &labels));
        }
        let summary =
            format!("vislib_toml: {name}: THẤT BẠI, {count} lỗi (gate chặn, chưa ghi file)");
        write_log(log_path, &events, &summary)?;
        return Err(VislibTomlError::Rejected {
            count,
            log: log_path.to_path_buf(),
        });
    }

    let report = match visuals_toml::build(text, lesson_dir, name, public_dir, fs) {
        Ok(report) => report,
        Err(err) => {
            events.push(error_event(&err.to_string(), &labels));
            let summary = format!("vislib_toml: {name}: THẤT BẠI, dịch lỗi (chưa ghi file)");
            write_log(log_path, &events, &summary)?;
            return Err(VislibTomlError::Rejected {
                count: 1,
                log: log_path.to_path_buf(),
            });
        }
    };
    if let Some(mismatch) = &report.mismatch {
        events.push(error_event(mismatch, &labels));
        let summary = format!("vislib_toml: {name}: THẤT BẠI, lệch khi phát lại (chưa ghi file)");
        write_log(log_path, &events, &summary)?;
        return Err(VislibTomlError::Rejected {
            count: 1,
            log: log_path.to_path_buf(),
        });
    }

    let mut files = Vec::with_capacity(report.files.len());
    for file in &report.files {
        let path = lesson_dir.join(&file.name);
        fs::write(&path, file.text.as_bytes()).map_err(|source| VislibTomlError::Io {
            path: path.clone(),
            source,
        })?;
        files.push(OutputSummary {
            name: file.name.clone(),
            sha256: sha256_hex(file.text.as_bytes()),
        });
    }
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    for file in &files {
        events.push(json!({"event": "file", "name": file.name, "sha256": file.sha256}));
    }
    events.push(json!({
        "event": "done",
        "ops": report.ops,
        "duration_ms": duration_ms,
    }));
    let summary = format!(
        "vislib_toml: {name}: OK, {} cảnh, {} lệnh, {} file, {duration_ms} ms",
        labels.len(),
        report.ops,
        files.len()
    );
    write_log(log_path, &events, &summary)?;

    Ok(VislibTomlReport {
        lesson: name.to_string(),
        scenes: labels.len(),
        ops: report.ops,
        files,
        duration_ms,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_event_reads_scene_index_and_id() {
        let labels = vec!["intro".to_string(), "grammar".to_string()];
        let ev = error_event(
            "x.short.visuals.json: scenes[1] (grammar): parts needs at least 2 items",
            &labels,
        );
        assert_eq!(ev["scene_index"], json!(1));
        assert_eq!(ev["scene_id"], json!("grammar"));
        let none = error_event("visuals.toml: thiếu schema", &labels);
        assert_eq!(none["scene_index"], Value::Null);
    }

    #[test]
    fn sha256_hex_matches_known_vector() {
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
