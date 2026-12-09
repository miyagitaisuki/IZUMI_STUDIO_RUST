//! Lấy mẫu tài nguyên hệ thống định kỳ (CPU, RAM, GPU, VRAM) cho vòng đời job.
//!
//! Thiết kế tuân thủ chặt guardrails Windows/CI:
//! - Dùng `mpsc::Receiver::recv_timeout` để chờ nhịp và dừng tức thì (không chặn ngủ cứng).
//! - Tiến trình con `nvidia-smi -l <secs>` luôn đặt `CREATE_NO_WINDOW` trên Windows và được
//!   `kill()` + `wait()` tường minh trong `Drop` để không để lại tiến trình mồ côi.

use std::io::{BufRead, BufReader};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

use super::events::{now_epoch_ms, TelemetryEvent};
use super::TelemetryEmitter;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Phân tích một dòng CSV `utilization.gpu, memory.used` từ `nvidia-smi`.
pub(crate) fn parse_nvidia_smi_line(line: &str) -> Option<(u8, u64)> {
    let mut parts = line.split(',');
    let util_raw = parts.next()?.trim();
    let vram_raw = parts.next()?.trim();
    let util = util_raw.parse::<f64>().ok()?;
    let vram = vram_raw.parse::<f64>().ok()?;
    if !util.is_finite() || !vram.is_finite() || util < 0.0 || vram < 0.0 {
        return None;
    }
    let util_clamped = util.round().clamp(0.0, 100.0) as u8;
    let vram_mb = vram.round() as u64;
    Some((util_clamped, vram_mb))
}

/// Quản lý tiến trình `nvidia-smi -l <secs>` chạy nền; tự kill & wait khi bị Drop.
struct NvidiaSmiGuard {
    child: Child,
    reader: Option<JoinHandle<()>>,
}

impl NvidiaSmiGuard {
    fn spawn(interval_secs: u64, latest: Arc<Mutex<Option<(u8, u64)>>>) -> Option<Self> {
        let secs = interval_secs.max(1).to_string();
        let mut cmd = Command::new("nvidia-smi");
        cmd.args([
            "--query-gpu=utilization.gpu,memory.used",
            "--format=csv,noheader,nounits",
            "-l",
            &secs,
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut child = cmd.spawn().ok()?;
        let Some(stdout) = child.stdout.take() else {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        };
        let reader = thread::Builder::new()
            .name("izumi-nvidia-smi".to_string())
            .spawn(move || {
                let buf = BufReader::new(stdout);
                for line in buf.lines().map_while(Result::ok) {
                    if let Some(sample) = parse_nvidia_smi_line(&line) {
                        if let Ok(mut guard) = latest.lock() {
                            *guard = Some(sample);
                        }
                    }
                }
            })
            .ok();

        Some(Self { child, reader })
    }
}

impl Drop for NvidiaSmiGuard {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(handle) = self.reader.take() {
            let _ = handle.join();
        }
    }
}

/// Bộ lấy mẫu CPU/RAM/GPU định kỳ phát `TelemetryEvent::Resource` vào `TelemetrySink`.
pub struct ResourceSampler {
    stop_tx: SyncSender<()>,
    stage: Arc<Mutex<String>>,
    worker: Option<JoinHandle<()>>,
}

impl ResourceSampler {
    /// Khởi động luồng nền lấy mẫu mỗi `interval` (tối thiểu 1 giây cho `nvidia-smi`).
    pub fn start(emitter: TelemetryEmitter, interval: Duration, initial_stage: &str) -> Self {
        let (stop_tx, stop_rx) = mpsc::sync_channel::<()>(1);
        let stage = Arc::new(Mutex::new(initial_stage.to_string()));
        // CLONE_REASON: luồng lấy mẫu cần Arc chia sẻ tên bước hiện tại
        let stage_worker = Arc::clone(&stage);
        let interval_secs = interval.as_secs().max(1);

        let worker = thread::Builder::new()
            .name("izumi-resource-sampler".to_string())
            .spawn(move || {
                let latest_gpu: Arc<Mutex<Option<(u8, u64)>>> = Arc::new(Mutex::new(None));
                // CLONE_REASON: luồng đọc nvidia-smi cần Arc chia sẻ mẫu GPU mới nhất
                let _gpu_guard = NvidiaSmiGuard::spawn(interval_secs, Arc::clone(&latest_gpu));
                let refresh = RefreshKind::nothing()
                    .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
                    .with_memory(MemoryRefreshKind::nothing().with_ram());
                let mut sys = System::new_with_specifics(refresh);
                sys.refresh_specifics(refresh);

                loop {
                    match stop_rx.recv_timeout(interval) {
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
                        Err(RecvTimeoutError::Timeout) => {
                            sys.refresh_specifics(refresh);
                            let cpu_pct = sys.global_cpu_usage();
                            let ram_used_mb = sys.used_memory() / (1024 * 1024);
                            let gpu = latest_gpu.lock().ok().and_then(|g| *g);
                            let cur_stage = stage_worker
                                .lock()
                                .map(|s| {
                                    // CLONE_REASON: TelemetryEvent::Resource sở hữu chuỗi stage
                                    s.clone()
                                })
                                .unwrap_or_else(|_| "unknown".to_string());
                            emitter.emit(&TelemetryEvent::Resource {
                                ts_ms: now_epoch_ms(),
                                job_id: emitter.job_id().to_string(),
                                stage: cur_stage,
                                cpu_pct,
                                ram_used_mb,
                                gpu_util_pct: gpu.map(|(u, _)| u),
                                vram_used_mb: gpu.map(|(_, v)| v),
                                disk_written_mb: 0,
                            });
                        }
                    }
                }
            })
            .ok();

        Self {
            stop_tx,
            stage,
            worker,
        }
    }

    /// Cập nhật nhãn bước đang chạy để gắn vào các mẫu tài nguyên tiếp theo.
    pub fn set_stage(&self, next_stage: &str) {
        if let Ok(mut guard) = self.stage.lock() {
            guard.clear();
            guard.push_str(next_stage);
        }
    }

    /// Dừng luồng lấy mẫu và dọn tiến trình con ngay lập tức (idempotent).
    pub fn stop(mut self) {
        self.stop_inner();
    }

    fn stop_inner(&mut self) {
        let _ = self.stop_tx.try_send(());
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ResourceSampler {
    fn drop(&mut self) {
        self.stop_inner();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::telemetry::{load_events, TelemetrySink};

    #[test]
    fn parse_nvidia_smi_line_handles_valid_and_invalid_inputs() {
        assert_eq!(parse_nvidia_smi_line("68, 4120"), Some((68, 4120)));
        assert_eq!(parse_nvidia_smi_line(" 100.4 , 8192.6 "), Some((100, 8193)));
        assert_eq!(parse_nvidia_smi_line("[N/A], [N/A]"), None);
        assert_eq!(parse_nvidia_smi_line("-5, 100"), None);
        assert_eq!(parse_nvidia_smi_line("only_one_col"), None);
    }

    #[test]
    fn resource_sampler_emits_and_stops_cleanly() {
        let tmp =
            std::env::temp_dir().join(format!("izumi_res_sampler_test_{}", uuid::Uuid::new_v4()));
        let sink = TelemetrySink::open(&tmp, "job-res-1").expect("open sink");
        let sampler = ResourceSampler::start(sink.emitter(), Duration::from_millis(40), "render");
        sampler.set_stage("blender");
        // Chờ vòng lặp tối đa 1500ms để tránh flaky trên Windows CI tải cao.
        let (_tx, rx) = mpsc::sync_channel::<()>(1);
        let mut has_resource = false;
        for _ in 0..60 {
            let _ = rx.recv_timeout(Duration::from_millis(25));
            sink.flush();
            if let Ok(loaded) = load_events(sink.events_path()) {
                has_resource = loaded.events.iter().any(|ev| {
                    matches!(ev, TelemetryEvent::Resource { job_id, .. } if job_id == "job-res-1")
                });
                if has_resource {
                    break;
                }
            }
        }
        sampler.stop();
        sink.flush();

        assert!(has_resource, "expected at least one Resource event");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
