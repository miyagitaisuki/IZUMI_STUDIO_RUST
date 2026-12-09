use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde::{Deserialize, Serialize};

/// Biến môi trường truyền `job_id` xuống tiến trình con để gắn tương quan telemetry.
pub const JOB_ID_ENV: &str = "IZUMI_JOB_ID";
/// Tiền tố dòng stderr để tiến trình con (Python/TS/Blender) gửi sự kiện về tiến trình cha.
pub const TELEMETRY_PREFIX: &str = "@@IZUMI_TELEMETRY ";

/// Trả về thời điểm hiện tại theo Unix epoch (mili-giây).
pub fn now_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

/// Ánh xạ nhãn bước (`Step::label`) trong `plan.rs` sang pha chuẩn của Job Timeline.
pub fn phase_for_step(label: &str) -> &'static str {
    let lower = label.to_ascii_lowercase();
    if lower.contains("upload") || lower.contains("publish") || lower.contains("backup") {
        return "upload";
    }
    if lower.contains("qc")
        || lower.contains("gate")
        || lower.contains("audit")
        || lower.contains("preview")
    {
        return "qc";
    }
    if lower.contains("director") || lower.contains("plan") {
        return "planning";
    }
    if lower.contains("script") || lower.contains("vislib") || lower.contains("make_visuals") {
        return "script";
    }
    if lower.contains("tts") || lower.contains("voice") {
        return "voice";
    }
    if lower.contains("imeji") || lower.contains("2b") || lower.contains("thumbnail") {
        return "image";
    }
    if lower.contains("blender") {
        return "video";
    }
    if lower.contains("render") {
        return "render";
    }
    if lower.contains("mix") || lower.contains("logo") || lower.contains("brand") {
        return "export";
    }
    if lower == "scenes" || lower.contains("intro") || lower.contains("outro") {
        return "timeline";
    }
    "other"
}

/// Ẩn token/API key nhạy cảm và cắt độ dài chuỗi an toàn theo ký tự UTF-8.
pub fn redact_text(input: &str, max_chars: usize) -> String {
    static SECRET_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = SECRET_RE.get_or_init(|| {
        let pat = concat!(
            r"(?i)(Bearer\s+[A-Za-z0-9._\-]+",
            r"|\b(?:[a-z0-9_\-]*(?:api[_-]?key|token|secret)|key)=[^&\s]+",
            r"|AIza[0-9A-Za-z\-_]{16,}|sk-[A-Za-z0-9_\-]{16,})",
        );
        Regex::new(pat).ok()
    });
    let scrubbed = match re {
        Some(rx) => rx.replace_all(input, "[REDACTED]").into_owned(),
        None => input.to_string(),
    };
    if max_chars == 0 {
        return String::new();
    }
    let mut chars = scrubbed.chars();
    let mut out = String::new();
    for _ in 0..max_chars {
        match chars.next() {
            Some(ch) => out.push(ch),
            None => return out,
        }
    }
    if chars.next().is_some() {
        out.push_str("...");
    }
    out
}

/// Sự kiện telemetry chuẩn hóa cho toàn bộ vòng đời một job dựng bài (9 logger).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TelemetryEvent {
    /// 1. Dấu mốc vòng đời Job Timeline (`job_start` -> các pha -> `completed` / `failed`).
    JobTimeline {
        ts_ms: u64,
        job_id: String,
        lesson: String,
        phase: String,
        status: String,
        elapsed_ms: u64,
    },
    /// 2. Hiệu năng từng bước (`start`, `finish`, `duration_ms`, `status`, `exit_code`).
    StagePerf {
        ts_ms: u64,
        job_id: String,
        stage: String,
        phase: String,
        start_ts_ms: u64,
        finish_ts_ms: u64,
        duration_ms: u64,
        status: String,
        exit_code: Option<i32>,
    },
    /// 3. Quyết định ngắn gọn của AI Agent / Gate (không log dữ liệu lớn).
    AiAgent {
        ts_ms: u64,
        job_id: String,
        agent: String,
        input_summary: String,
        output_summary: String,
        decision_reason: String,
    },
    /// 4. Lần thử lại và hành động khôi phục.
    Retry {
        ts_ms: u64,
        job_id: String,
        stage: String,
        target: String,
        retry_count: u32,
        error: String,
        recovery: String,
    },
    /// 5. Chi phí LLM / API sinh ảnh (None nếu endpoint cục bộ không trả usage).
    AiCost {
        ts_ms: u64,
        job_id: String,
        stage: String,
        model: String,
        input_tokens: Option<u64>,
        output_tokens: Option<u64>,
        thoughts_tokens: Option<u64>,
        cost_usd: Option<f64>,
    },
    /// 6. Thời gian chờ và thực thi trên hàng đợi tài nguyên (GPU lease / hub slot).
    Queue {
        ts_ms: u64,
        job_id: String,
        resource: String,
        holder: String,
        wait_ms: u64,
        exec_ms: u64,
        fallback_used: bool,
    },
    /// 7. Trạng thái cache và ước lượng thời gian tiết kiệm được.
    Cache {
        ts_ms: u64,
        job_id: String,
        layer: String,
        key_prefix: String,
        hit: bool,
        saved_ms_est: u64,
    },
    /// 8. Lệnh FFmpeg / render native (lệnh đã che bí mật, thời gian, dung lượng đầu ra).
    Ffmpeg {
        ts_ms: u64,
        job_id: String,
        stage: String,
        command: String,
        codec: Option<String>,
        duration_ms: u64,
        output_bytes: u64,
        output_frames: Option<u64>,
    },
    /// 9. Mẫu tài nguyên định kỳ (CPU, RAM, GPU, VRAM, Disk IO).
    Resource {
        ts_ms: u64,
        job_id: String,
        stage: String,
        cpu_pct: f32,
        ram_used_mb: u64,
        gpu_util_pct: Option<u8>,
        vram_used_mb: Option<u64>,
        disk_written_mb: u64,
    },
}

/// Phân tích một dòng stderr có tiền tố `@@IZUMI_TELEMETRY ` từ tiến trình con.
pub fn parse_prefixed_line(line: &str) -> Option<TelemetryEvent> {
    let trimmed = line.trim();
    let payload = trimmed.strip_prefix(TELEMETRY_PREFIX)?;
    serde_json::from_str::<TelemetryEvent>(payload).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redact_text_masks_secrets_and_handles_utf8_truncation() {
        let raw = concat!(
            "POST https://api.example.com?key=secret123&sort_key=name ",
            "Authorization: Bearer tok_abc.99 sk-proj-abcdefghijklmnop1234",
        );
        let out = redact_text(raw, 200);
        assert!(!out.contains("secret123"));
        assert!(!out.contains("tok_abc.99"));
        assert!(!out.contains("sk-proj-"));
        assert!(out.contains("sort_key=name"));
        assert!(out.contains("[REDACTED]"));

        for secret in [
            "access_token=aaa111",
            "client_secret=bbb222",
            "GEMINI_API_KEY=ccc333",
        ] {
            assert_eq!(redact_text(secret, 100), "[REDACTED]");
        }

        let vi = "Tiếng Nhật cùng cô Izumi — kiểm tra cắt chuỗi";
        let cut = redact_text(vi, 10);
        assert_eq!(cut, "Tiếng Nhật...");
    }

    #[test]
    fn phase_for_step_maps_core_pipeline_labels() {
        assert_eq!(phase_for_step("tts"), "voice");
        assert_eq!(phase_for_step("tts_rust"), "voice");
        assert_eq!(phase_for_step("imeji assets"), "image");
        assert_eq!(phase_for_step("blender shot 1"), "video");
        assert_eq!(phase_for_step("scenes"), "timeline");
        assert_eq!(phase_for_step("render"), "render");
        assert_eq!(phase_for_step("intro render"), "render");
        assert_eq!(phase_for_step("short render"), "render");
        assert_eq!(phase_for_step("brand intro"), "export");
        assert_eq!(phase_for_step("mix"), "export");
        assert_eq!(phase_for_step("audit preview"), "qc");
        assert_eq!(phase_for_step("render preview"), "qc");
        assert_eq!(phase_for_step("publish youtube"), "upload");
    }

    #[test]
    fn parse_prefixed_line_accepts_valid_event_and_ignores_noise() {
        assert!(parse_prefixed_line("normal stderr line").is_none());
        let ev = TelemetryEvent::Ffmpeg {
            ts_ms: 42,
            job_id: "j1".to_string(),
            stage: "render".to_string(),
            command: "ffmpeg -i a.mp4 out.mp4".to_string(),
            codec: Some("h264_nvenc".to_string()),
            duration_ms: 1200,
            output_bytes: 2048,
            output_frames: Some(900),
        };
        let line = format!(
            "{TELEMETRY_PREFIX}{}",
            serde_json::to_string(&ev).expect("ser")
        );
        assert_eq!(parse_prefixed_line(&line), Some(ev));
    }
}
