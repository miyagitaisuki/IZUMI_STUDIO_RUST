//! Hệ thống Telemetry & Logging cục bộ theo vòng đời Job (JSONL + báo cáo bottleneck).

pub mod events;
pub mod report;
pub mod resources;

use std::fs::{self, OpenOptions};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, SyncSender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub use events::{
    now_epoch_ms, parse_prefixed_line, phase_for_step, redact_text, TelemetryEvent, JOB_ID_ENV,
    TELEMETRY_PREFIX,
};
pub use report::{
    load_events, resolve_latest_job_dir, write_job_summary_files, CostReport, JobDiagBundle,
    PerfReport, RetriesReport, TimelineReport,
};
pub use resources::ResourceSampler;

const CHANNEL_CAPACITY: usize = 512;
const MAX_FIELD_CHARS: usize = 4_000;
const LATEST_POINTER_FILE: &str = "latest_job.json";

enum SinkMessage {
    Line(String),
    Flush(SyncSender<()>),
    Shutdown,
}

/// Bộ ghi JSONL bất đồng bộ an toàn đa luồng cho một job dựng bài.
///
/// Toàn bộ thao tác ghi đi qua một luồng nền duy nhất để không chặn Tokio worker
/// và tránh xen kẽ dòng hoặc xung đột khóa file trên Windows.
pub struct TelemetrySink {
    job_id: String,
    job_dir: PathBuf,
    events_path: PathBuf,
    tx: SyncSender<SinkMessage>,
    worker: Option<JoinHandle<()>>,
}

impl TelemetrySink {
    /// Mở (hoặc tự tạo) thư mục job và file `events.jsonl`, đồng thời lưu con trỏ job mới nhất.
    pub fn open(lesson_dir: &Path, job_id: &str) -> Result<Self, std::io::Error> {
        let job_dir = resolve_job_dir(lesson_dir, job_id);
        fs::create_dir_all(&job_dir)?;
        let events_path = job_dir.join("events.jsonl");
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&events_path)?;
        let _ = write_latest_pointer(lesson_dir, job_id, &job_dir);

        let (tx, rx) = mpsc::sync_channel::<SinkMessage>(CHANNEL_CAPACITY);
        let worker = thread::Builder::new()
            .name(format!("izumi-telemetry-{job_id}"))
            .spawn(move || {
                let mut writer = BufWriter::new(file);
                for msg in rx {
                    match msg {
                        SinkMessage::Line(line) => {
                            let _ = writer.write_all(line.as_bytes());
                            let _ = writer.write_all(b"\n");
                            let _ = writer.flush();
                        }
                        SinkMessage::Flush(ack) => {
                            let _ = writer.flush();
                            let _ = ack.send(());
                        }
                        SinkMessage::Shutdown => {
                            let _ = writer.flush();
                            break;
                        }
                    }
                }
            })?;

        Ok(Self {
            job_id: job_id.to_string(),
            job_dir,
            events_path,
            tx,
            worker: Some(worker),
        })
    }

    /// Trả về `job_id` đang gắn với sink này.
    pub fn job_id(&self) -> &str {
        &self.job_id
    }

    /// Trả về thư mục chứa `events.jsonl` và các file báo cáo của job.
    pub fn job_dir(&self) -> &Path {
        &self.job_dir
    }

    /// Trả về đường dẫn đầy đủ tới `events.jsonl`.
    pub fn events_path(&self) -> &Path {
        &self.events_path
    }

    /// Đẩy một sự kiện vào hàng đợi ghi (không chặn nếu kênh tạm đầy).
    pub fn emit(&self, event: &TelemetryEvent) {
        if let Some(line) = redacted_line(event) {
            let _ = self.tx.try_send(SinkMessage::Line(line));
        }
    }

    /// Đẩy sự kiện vòng đời quan trọng (`job_start`/`completed`/`failed`/`StagePerf`)
    /// đảm bảo không bị rơi ngầm khi hàng đợi tạm đầy.
    pub fn emit_blocking(&self, event: &TelemetryEvent) {
        if let Some(line) = redacted_line(event) {
            let _ = self.tx.send(SinkMessage::Line(line));
        }
    }

    /// Tạo bản sao nhẹ (`Send`) để luồng nền (như [`ResourceSampler`]) phát sự kiện song song.
    pub fn emitter(&self) -> TelemetryEmitter {
        TelemetryEmitter {
            // CLONE_REASON: TelemetryEmitter chuyển sang luồng nền nên cần sở hữu job_id
            job_id: self.job_id.clone(),
            // CLONE_REASON: mpsc::SyncSender cho phép nhân bản kênh gửi sang luồng lấy mẫu
            tx: self.tx.clone(),
        }
    }

    /// Chờ luồng nền ghi sạch bộ đệm xuống đĩa (tối đa 5 giây để tránh treo nếu đĩa bận).
    pub fn flush(&self) {
        let (ack_tx, ack_rx) = mpsc::sync_channel::<()>(1);
        if self.tx.send(SinkMessage::Flush(ack_tx)).is_ok() {
            let _ = ack_rx.recv_timeout(Duration::from_secs(5));
        }
    }
}

/// Tay cầm gửi sự kiện nhẹ (`Send`) dùng chung kênh với [`TelemetrySink`].
pub struct TelemetryEmitter {
    job_id: String,
    tx: SyncSender<SinkMessage>,
}

impl TelemetryEmitter {
    /// Trả về `job_id` của phiên ghi hiện tại.
    pub fn job_id(&self) -> &str {
        &self.job_id
    }

    /// Đẩy một sự kiện vào hàng đợi ghi (không chặn nếu kênh tạm đầy).
    pub fn emit(&self, event: &TelemetryEvent) {
        if let Some(line) = redacted_line(event) {
            let _ = self.tx.try_send(SinkMessage::Line(line));
        }
    }
}

impl Drop for TelemetrySink {
    fn drop(&mut self) {
        let _ = self.tx.send(SinkMessage::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

/// Tuần tự hóa một sự kiện thành dòng JSONL, che bí mật và cắt ngắn mọi trường văn bản.
fn redacted_line(event: &TelemetryEvent) -> Option<String> {
    let mut value = serde_json::to_value(event).ok()?;
    if let Some(fields) = value.as_object_mut() {
        for field in fields.values_mut() {
            if let serde_json::Value::String(text) = field {
                *text = redact_text(text, MAX_FIELD_CHARS);
            }
        }
    }
    serde_json::to_string(&value).ok()
}

/// Xác định thư mục telemetry cho một job:
/// ưu tiên `<repo_root>/workspace/logs/jobs/<lesson>/<job_id>/` khi chạy trong repo,
/// và rơi về `<lesson_dir>/_logs/jobs/<job_id>/` trong thư mục tạm/test độc lập.
pub fn resolve_job_dir(lesson_dir: &Path, job_id: &str) -> PathBuf {
    let safe_job = sanitize_segment(job_id);
    // Đường dẫn tương đối phải thành tuyệt đối để tìm được gốc repo và con trỏ không phụ thuộc cwd.
    let lesson_dir = std::path::absolute(lesson_dir).unwrap_or_else(|_| lesson_dir.to_path_buf());
    let lesson_name = lesson_dir
        .file_name()
        .and_then(|s| s.to_str())
        .map(sanitize_segment)
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "lesson".to_string());

    if let Some(root) = find_workspace_root(&lesson_dir) {
        return root
            .join("workspace")
            .join("logs")
            .join("jobs")
            .join(lesson_name)
            .join(safe_job);
    }
    lesson_dir.join("_logs").join("jobs").join(safe_job)
}

/// Ghi con trỏ `<lesson_dir>/_logs/latest_job.json` để lệnh `izumi diag export`
/// và các tiến trình hậu kỳ (`publish_youtube.py`, `izumi gate`) tìm đúng job mới nhất.
pub fn write_latest_pointer(
    lesson_dir: &Path,
    job_id: &str,
    job_dir: &Path,
) -> Result<(), std::io::Error> {
    let logs_dir = lesson_dir.join("_logs");
    fs::create_dir_all(&logs_dir)?;
    let pointer = serde_json::json!({
        "job_id": job_id,
        "job_dir": job_dir.display().to_string(),
    });
    let mut body = serde_json::to_string_pretty(&pointer)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    body.push('\n');
    fs::write(logs_dir.join(LATEST_POINTER_FILE), body)
}

fn find_workspace_root(lesson_dir: &Path) -> Option<PathBuf> {
    let mut cur = Some(lesson_dir);
    for _ in 0..5 {
        let dir = cur?;
        if dir.join("Cargo.toml").is_file() && dir.join("workspace").is_dir() {
            return Some(dir.to_path_buf());
        }
        cur = dir.parent();
    }
    None
}

pub(crate) fn sanitize_segment(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn sink_redacts_secrets_in_every_text_field() {
        let tmp = std::env::temp_dir().join(format!("izumi_tel_redact_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");

        let sink = TelemetrySink::open(&tmp, "job-redact").expect("open sink");
        sink.emit(&TelemetryEvent::Retry {
            ts_ms: 1,
            job_id: "job-redact".to_string(),
            stage: "upload".to_string(),
            target: "https://api.example.com/v1?access_token=aaa111".to_string(),
            retry_count: 1,
            error: "401 Authorization: Bearer bbb222".to_string(),
            recovery: "none".to_string(),
        });
        sink.flush();
        let raw = fs::read_to_string(sink.events_path()).expect("read");
        assert!(!raw.contains("aaa111") && !raw.contains("bbb222"));
        assert_eq!(
            load_events(sink.events_path()).expect("load").corrupt_lines,
            0
        );
        drop(sink);
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn sink_writes_concurrent_events_without_corrupt_lines() {
        let tmp = std::env::temp_dir().join(format!("izumi_tel_sink_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");

        let sink = Arc::new(TelemetrySink::open(&tmp, "job-concurrent").expect("open sink"));
        let mut handles = Vec::new();
        for tid in 0..4u64 {
            let s = Arc::clone(&sink);
            handles.push(thread::spawn(move || {
                for idx in 0..10u64 {
                    s.emit(&TelemetryEvent::StagePerf {
                        ts_ms: tid * 100 + idx,
                        job_id: "job-concurrent".to_string(),
                        stage: format!("step_{tid}_{idx}"),
                        phase: "render".to_string(),
                        start_ts_ms: 1,
                        finish_ts_ms: 2,
                        duration_ms: 1,
                        status: "success".to_string(),
                        exit_code: Some(0),
                    });
                }
            }));
        }
        for h in handles {
            h.join().expect("join");
        }
        sink.flush();
        let loaded = load_events(sink.events_path()).expect("load");
        assert_eq!(loaded.events.len(), 40);
        assert_eq!(loaded.corrupt_lines, 0);
        assert!(tmp.join("_logs").join(LATEST_POINTER_FILE).is_file());
        let _ = fs::remove_dir_all(&tmp);
    }
}
