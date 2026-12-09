use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::events::TelemetryEvent;
use super::LATEST_POINTER_FILE;

/// Kết quả đọc `events.jsonl`, kèm số dòng hỏng bị bỏ qua (fail-soft khi job crash giữa chừng).
#[derive(Debug, Clone)]
pub struct LoadedEvents {
    pub events: Vec<TelemetryEvent>,
    pub corrupt_lines: usize,
}

/// Một mốc pha trong `timeline.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelinePhaseEntry {
    pub phase: String,
    pub status: String,
    pub elapsed_ms: u64,
    pub ts_ms: u64,
}

/// Một bước trong `timeline.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StageSummary {
    pub stage: String,
    pub phase: String,
    pub start_ts_ms: u64,
    pub finish_ts_ms: u64,
    pub duration_ms: u64,
    pub status: String,
    pub exit_code: Option<i32>,
}

/// Nội dung file `timeline.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TimelineReport {
    pub job_id: String,
    pub lesson: String,
    pub status: String,
    pub total_duration_ms: u64,
    pub corrupt_lines: usize,
    pub phases: Vec<TimelinePhaseEntry>,
    pub stages: Vec<StageSummary>,
}

/// Một dòng xếp hạng bottleneck trong `perf.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RankedStage {
    pub stage: String,
    pub phase: String,
    pub duration_ms: u64,
    pub share_pct: f64,
    pub status: String,
    pub is_bottleneck: bool,
}

/// Nội dung file `perf.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerfReport {
    pub job_id: String,
    pub total_duration_ms: u64,
    pub ranked_stages: Vec<RankedStage>,
    pub queue_wait_ms: u64,
    pub cache_hits: u64,
    pub cache_misses: u64,
    pub cache_saved_ms: u64,
    pub ffmpeg_total_ms: u64,
    pub ffmpeg_output_bytes: u64,
    pub gpu_peak_mb: Option<u64>,
    pub ram_peak_mb: Option<u64>,
    pub waste_ratio_pct: f64,
    pub recommendations: Vec<String>,
}

/// Một mục chi phí trong `cost.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostEntry {
    pub stage: String,
    pub model: String,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub thoughts_tokens: Option<u64>,
    pub cost_usd: Option<f64>,
}

/// Nội dung file `cost.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CostReport {
    pub job_id: String,
    pub total_cost_usd: f64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub total_thoughts_tokens: u64,
    pub by_model_usd: BTreeMap<String, f64>,
    pub entries: Vec<CostEntry>,
}

/// Một mục retry trong `retries.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryEntry {
    pub stage: String,
    pub target: String,
    pub retry_count: u32,
    pub error: String,
    pub recovery: String,
}

/// Nội dung file `retries.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetriesReport {
    pub job_id: String,
    pub total_retries: usize,
    pub by_stage: BTreeMap<String, usize>,
    pub entries: Vec<RetryEntry>,
}

/// Gói tổng hợp 5 đầu ra chẩn đoán cho một job.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobDiagBundle {
    pub job_dir: PathBuf,
    pub timeline: TimelineReport,
    pub perf: PerfReport,
    pub cost: CostReport,
    pub retries: RetriesReport,
    pub bottleneck_md: String,
}

/// Đọc `events.jsonl` thành danh sách sự kiện; tự bỏ qua dòng rỗng hoặc dòng JSON hỏng.
pub fn load_events(events_path: &Path) -> Result<LoadedEvents, std::io::Error> {
    let raw = fs::read_to_string(events_path)?;
    let mut events = Vec::new();
    let mut corrupt_lines = 0usize;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        match serde_json::from_str::<TelemetryEvent>(trimmed) {
            Ok(ev) => events.push(ev),
            Err(_) => corrupt_lines = corrupt_lines.saturating_add(1),
        }
    }
    Ok(LoadedEvents {
        events,
        corrupt_lines,
    })
}

/// Tìm thư mục telemetry của một bài theo `job_id` chỉ định hoặc con trỏ `latest_job.json`.
pub fn resolve_latest_job_dir(
    lesson_dir: &Path,
    job_id: Option<&str>,
) -> Result<PathBuf, std::io::Error> {
    if let Some(id) = job_id {
        let trimmed = id.trim();
        if trimmed.is_empty()
            || trimmed.contains("..")
            || trimmed.contains('/')
            || trimmed.contains('\\')
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("job_id khong hop le: {id}"),
            ));
        }
        let safe_id = super::sanitize_segment(trimmed);
        let candidate = super::resolve_job_dir(lesson_dir, &safe_id);
        if candidate.join("events.jsonl").is_file() {
            return Ok(candidate);
        }
        let local = lesson_dir.join("_logs").join("jobs").join(&safe_id);
        if local.join("events.jsonl").is_file() {
            return Ok(local);
        }
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("khong tim thay events.jsonl cho job_id={trimmed}"),
        ));
    }

    let pointer_path = lesson_dir.join("_logs").join(LATEST_POINTER_FILE);
    if pointer_path.is_file() {
        let raw = fs::read_to_string(&pointer_path)?;
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) {
            let by_dir = val
                .get("job_dir")
                .and_then(|v| v.as_str())
                .map(PathBuf::from)
                .filter(|p| p.join("events.jsonl").is_file());
            if let Some(found) = by_dir {
                return Ok(found);
            }
            let by_id = val
                .get("job_id")
                .and_then(|v| v.as_str())
                .map(|id| super::resolve_job_dir(lesson_dir, id))
                .filter(|p| p.join("events.jsonl").is_file());
            if let Some(found) = by_id {
                return Ok(found);
            }
        }
    }

    Err(std::io::Error::new(
        std::io::ErrorKind::NotFound,
        format!(
            "khong tim thay latest_job.json hoac events.jsonl trong {}",
            lesson_dir.display()
        ),
    ))
}

/// Đọc `job_dir/events.jsonl` và ghi đủ 5 file tóm tắt:
/// `timeline.json`, `perf.json`, `cost.json`, `retries.json`, `bottleneck.md`.
pub fn write_job_summary_files(job_dir: &Path) -> Result<JobDiagBundle, std::io::Error> {
    let loaded = load_events(&job_dir.join("events.jsonl"))?;
    let bundle = build_diag_bundle(job_dir, &loaded);
    write_pretty_json(&job_dir.join("timeline.json"), &bundle.timeline)?;
    write_pretty_json(&job_dir.join("perf.json"), &bundle.perf)?;
    write_pretty_json(&job_dir.join("cost.json"), &bundle.cost)?;
    write_pretty_json(&job_dir.join("retries.json"), &bundle.retries)?;
    fs::write(job_dir.join("bottleneck.md"), &bundle.bottleneck_md)?;
    Ok(bundle)
}

fn write_pretty_json<T: Serialize>(path: &Path, value: &T) -> Result<(), std::io::Error> {
    let mut body = serde_json::to_string_pretty(value)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    body.push('\n');
    fs::write(path, body)
}

fn build_diag_bundle(job_dir: &Path, loaded: &LoadedEvents) -> JobDiagBundle {
    let mut job_id = String::new();
    let mut lesson = String::new();
    let mut final_status = "unknown".to_string();
    let mut phases = Vec::new();
    let mut stages = Vec::new();
    let mut queue_wait_ms = 0u64;
    let mut cache_hits = 0u64;
    let mut cache_misses = 0u64;
    let mut cache_saved_ms = 0u64;
    let mut ffmpeg_total_ms = 0u64;
    let mut ffmpeg_output_bytes = 0u64;
    let mut gpu_peak_mb: Option<u64> = None;
    let mut ram_peak_mb: Option<u64> = None;
    let mut cost_entries = Vec::new();
    let mut by_model_usd: BTreeMap<String, f64> = BTreeMap::new();
    let mut total_cost_usd = 0.0f64;
    let mut total_input_tokens = 0u64;
    let mut total_output_tokens = 0u64;
    let mut total_thoughts_tokens = 0u64;
    let mut retry_entries = Vec::new();
    let mut retries_by_stage: BTreeMap<String, usize> = BTreeMap::new();
    let mut agent_notes = Vec::new();

    for ev in &loaded.events {
        match ev {
            TelemetryEvent::JobTimeline {
                ts_ms,
                job_id: jid,
                lesson: les,
                phase,
                status,
                elapsed_ms,
            } => {
                if job_id.is_empty() {
                    // CLONE_REASON: JobDiagBundle sở hữu job_id trích từ sự kiện đầu tiên
                    job_id = jid.clone();
                }
                if lesson.is_empty() {
                    // CLONE_REASON: JobDiagBundle sở hữu tên bài trích từ sự kiện đầu tiên
                    lesson = les.clone();
                }
                if phase == "completed" || phase == "failed" {
                    // CLONE_REASON: cập nhật trạng thái kết thúc của job
                    final_status = status.clone();
                }
                phases.push(TimelinePhaseEntry {
                    // CLONE_REASON: TimelinePhaseEntry sở hữu chuỗi pha và trạng thái
                    phase: phase.clone(),
                    // CLONE_REASON: TimelinePhaseEntry sở hữu chuỗi trạng thái
                    status: status.clone(),
                    elapsed_ms: *elapsed_ms,
                    ts_ms: *ts_ms,
                });
            }
            TelemetryEvent::StagePerf {
                job_id: jid,
                stage,
                phase,
                start_ts_ms,
                finish_ts_ms,
                duration_ms,
                status,
                exit_code,
                ..
            } => {
                if job_id.is_empty() {
                    // CLONE_REASON: fallback lấy job_id khi thiếu sự kiện JobTimeline
                    job_id = jid.clone();
                }
                stages.push(StageSummary {
                    // CLONE_REASON: StageSummary sở hữu tên bước
                    stage: stage.clone(),
                    // CLONE_REASON: StageSummary sở hữu tên pha
                    phase: phase.clone(),
                    start_ts_ms: *start_ts_ms,
                    finish_ts_ms: *finish_ts_ms,
                    duration_ms: *duration_ms,
                    // CLONE_REASON: StageSummary sở hữu trạng thái bước
                    status: status.clone(),
                    exit_code: *exit_code,
                });
            }
            TelemetryEvent::AiAgent {
                agent,
                output_summary,
                decision_reason,
                ..
            } => {
                agent_notes.push(format!("{agent}: {output_summary} ({decision_reason})"));
            }
            TelemetryEvent::Retry {
                stage,
                target,
                retry_count,
                error,
                recovery,
                ..
            } => {
                // CLONE_REASON: khóa đếm retry theo stage
                *retries_by_stage.entry(stage.clone()).or_insert(0) += 1;
                retry_entries.push(RetryEntry {
                    // CLONE_REASON: RetryEntry sở hữu các trường văn bản
                    stage: stage.clone(),
                    // CLONE_REASON: RetryEntry sở hữu target
                    target: target.clone(),
                    retry_count: *retry_count,
                    // CLONE_REASON: RetryEntry sở hữu error
                    error: error.clone(),
                    // CLONE_REASON: RetryEntry sở hữu recovery
                    recovery: recovery.clone(),
                });
            }
            TelemetryEvent::AiCost {
                stage,
                model,
                input_tokens,
                output_tokens,
                thoughts_tokens,
                cost_usd,
                ..
            } => {
                total_input_tokens = total_input_tokens.saturating_add(input_tokens.unwrap_or(0));
                total_output_tokens =
                    total_output_tokens.saturating_add(output_tokens.unwrap_or(0));
                total_thoughts_tokens =
                    total_thoughts_tokens.saturating_add(thoughts_tokens.unwrap_or(0));
                if let Some(usd) = cost_usd {
                    total_cost_usd += *usd;
                    // CLONE_REASON: khóa cộng dồn chi phí theo model
                    *by_model_usd.entry(model.clone()).or_insert(0.0) += *usd;
                }
                cost_entries.push(CostEntry {
                    // CLONE_REASON: CostEntry sở hữu tên bước
                    stage: stage.clone(),
                    // CLONE_REASON: CostEntry sở hữu tên model
                    model: model.clone(),
                    input_tokens: *input_tokens,
                    output_tokens: *output_tokens,
                    thoughts_tokens: *thoughts_tokens,
                    cost_usd: *cost_usd,
                });
            }
            TelemetryEvent::Queue { wait_ms, .. } => {
                queue_wait_ms = queue_wait_ms.saturating_add(*wait_ms);
            }
            TelemetryEvent::Cache {
                hit, saved_ms_est, ..
            } => {
                if *hit {
                    cache_hits = cache_hits.saturating_add(1);
                    cache_saved_ms = cache_saved_ms.saturating_add(*saved_ms_est);
                } else {
                    cache_misses = cache_misses.saturating_add(1);
                }
            }
            TelemetryEvent::Ffmpeg {
                duration_ms,
                output_bytes,
                ..
            } => {
                ffmpeg_total_ms = ffmpeg_total_ms.saturating_add(*duration_ms);
                ffmpeg_output_bytes = ffmpeg_output_bytes.saturating_add(*output_bytes);
            }
            TelemetryEvent::Resource {
                ram_used_mb,
                vram_used_mb,
                ..
            } => {
                ram_peak_mb = Some(ram_peak_mb.map_or(*ram_used_mb, |p| p.max(*ram_used_mb)));
                if let Some(vram) = vram_used_mb {
                    gpu_peak_mb = Some(gpu_peak_mb.map_or(*vram, |p| p.max(*vram)));
                }
            }
        }
    }

    let total_duration_ms: u64 = stages
        .iter()
        .fold(0u64, |acc, s| acc.saturating_add(s.duration_ms));
    let mut ranked_stages: Vec<RankedStage> = stages
        .iter()
        .map(|s| {
            let share_pct = if total_duration_ms > 0 {
                (s.duration_ms as f64 / total_duration_ms as f64) * 100.0
            } else {
                0.0
            };
            RankedStage {
                // CLONE_REASON: RankedStage sở hữu tên bước
                stage: s.stage.clone(),
                // CLONE_REASON: RankedStage sở hữu tên pha
                phase: s.phase.clone(),
                duration_ms: s.duration_ms,
                share_pct: (share_pct * 10.0).round() / 10.0,
                // CLONE_REASON: RankedStage sở hữu trạng thái
                status: s.status.clone(),
                is_bottleneck: false,
            }
        })
        .collect();
    ranked_stages.sort_by_key(|s| std::cmp::Reverse(s.duration_ms));
    for (idx, item) in ranked_stages.iter_mut().enumerate() {
        if idx < 2 && item.share_pct >= 25.0 {
            item.is_bottleneck = true;
        }
    }

    let waste_ratio_pct = if total_duration_ms > 0 {
        let pct = (queue_wait_ms as f64 / total_duration_ms as f64) * 100.0;
        (pct * 10.0).round() / 10.0
    } else {
        0.0
    };

    let mut recommendations = Vec::new();
    if let Some(top) = ranked_stages.first().filter(|t| t.share_pct >= 40.0) {
        recommendations.push(format!(
            "Uu tien toi uu buoc '{}' (chiem {:.1}% tong thoi gian, {:.1}s).",
            top.stage,
            top.share_pct,
            top.duration_ms as f64 / 1000.0
        ));
    }
    if waste_ratio_pct >= 15.0 {
        recommendations.push(format!(
            "Thoi gian cho hang doi GPU chiem {:.1}% ({:.1}s) — kiem tra xung dot GPU lease.",
            waste_ratio_pct,
            queue_wait_ms as f64 / 1000.0
        ));
    }
    if !retry_entries.is_empty() {
        recommendations.push(format!(
            "Phat hien {} lan retry — kiem tra retries.json de xu ly service chap chon.",
            retry_entries.len()
        ));
    }

    let timeline = TimelineReport {
        // CLONE_REASON: TimelineReport sở hữu job_id
        job_id: job_id.clone(),
        // CLONE_REASON: TimelineReport sở hữu lesson
        lesson: lesson.clone(),
        status: final_status,
        total_duration_ms,
        corrupt_lines: loaded.corrupt_lines,
        phases,
        stages,
    };
    let perf = PerfReport {
        // CLONE_REASON: PerfReport sở hữu job_id
        job_id: job_id.clone(),
        total_duration_ms,
        ranked_stages,
        queue_wait_ms,
        cache_hits,
        cache_misses,
        cache_saved_ms,
        ffmpeg_total_ms,
        ffmpeg_output_bytes,
        gpu_peak_mb,
        ram_peak_mb,
        waste_ratio_pct,
        recommendations,
    };
    let cost = CostReport {
        // CLONE_REASON: CostReport sở hữu job_id
        job_id: job_id.clone(),
        total_cost_usd,
        total_input_tokens,
        total_output_tokens,
        total_thoughts_tokens,
        by_model_usd,
        entries: cost_entries,
    };
    let retries = RetriesReport {
        job_id,
        total_retries: retry_entries.len(),
        by_stage: retries_by_stage,
        entries: retry_entries,
    };
    let bottleneck_md = render_bottleneck_markdown(&timeline, &perf, &cost, &retries, &agent_notes);

    JobDiagBundle {
        job_dir: job_dir.to_path_buf(),
        timeline,
        perf,
        cost,
        retries,
        bottleneck_md,
    }
}

fn render_bottleneck_markdown(
    timeline: &TimelineReport,
    perf: &PerfReport,
    cost: &CostReport,
    retries: &RetriesReport,
    agent_notes: &[String],
) -> String {
    let mut md = String::new();
    md.push_str(&format!(
        "# Bottleneck Report — {} (`{}`)\n\n",
        timeline.lesson, timeline.job_id
    ));
    md.push_str(&format!(
        "- **Status:** `{}` | **Total:** `{:.2}s` | **Retries:** `{}` | **AI Cost:** `${:.4}`\n",
        timeline.status,
        perf.total_duration_ms as f64 / 1000.0,
        retries.total_retries,
        cost.total_cost_usd
    ));
    md.push_str(&format!(
        "- **Queue Wait:** `{:.2}s` ({:.1}%) | **Cache:** `{}` hit / `{}` miss (saved `{:.2}s`)\n",
        perf.queue_wait_ms as f64 / 1000.0,
        perf.waste_ratio_pct,
        perf.cache_hits,
        perf.cache_misses,
        perf.cache_saved_ms as f64 / 1000.0
    ));
    if perf.gpu_peak_mb.is_some() || perf.ram_peak_mb.is_some() {
        let vram = perf
            .gpu_peak_mb
            .map_or_else(|| "N/A".to_string(), |v| format!("{v} MB"));
        let ram = perf
            .ram_peak_mb
            .map_or_else(|| "N/A".to_string(), |v| format!("{v} MB"));
        md.push_str(&format!(
            "- **Peak Resources:** VRAM `{vram}` | RAM `{ram}`\n"
        ));
    }
    md.push_str("\n## Ranked Stages\n\n");
    md.push_str("| Stage | Phase | Duration (s) | Share | Status | Note |\n");
    md.push_str("|---|---|---:|---:|---|---|\n");
    for s in &perf.ranked_stages {
        let note = if s.is_bottleneck { "BOTTLENECK" } else { "" };
        md.push_str(&format!(
            "| {} | {} | {:.2} | {:.1}% | {} | {} |\n",
            s.stage,
            s.phase,
            s.duration_ms as f64 / 1000.0,
            s.share_pct,
            s.status,
            note
        ));
    }
    if !agent_notes.is_empty() {
        md.push_str("\n## AI Agent Decisions\n\n");
        for note in agent_notes {
            md.push_str(&format!("- {note}\n"));
        }
    }
    if !perf.recommendations.is_empty() {
        md.push_str("\n## Next Optimization Recommendations\n\n");
        for rec in &perf.recommendations {
            md.push_str(&format!("- {rec}\n"));
        }
    }
    md
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_job_summary_files_generates_all_five_outputs_and_skips_corrupt_lines() {
        let tmp = std::env::temp_dir().join(format!("izumi_tel_rep_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp).expect("mkdir");

        let events = [
            TelemetryEvent::JobTimeline {
                ts_ms: 100,
                job_id: "j-42".to_string(),
                lesson: "try-n2-1-8".to_string(),
                phase: "job_start".to_string(),
                status: "started".to_string(),
                elapsed_ms: 0,
            },
            TelemetryEvent::StagePerf {
                ts_ms: 200,
                job_id: "j-42".to_string(),
                stage: "tts".to_string(),
                phase: "voice".to_string(),
                start_ts_ms: 100,
                finish_ts_ms: 200,
                duration_ms: 2_000,
                status: "done".to_string(),
                exit_code: Some(0),
            },
            TelemetryEvent::StagePerf {
                ts_ms: 500,
                job_id: "j-42".to_string(),
                stage: "render".to_string(),
                phase: "render".to_string(),
                start_ts_ms: 200,
                finish_ts_ms: 500,
                duration_ms: 8_000,
                status: "done".to_string(),
                exit_code: Some(0),
            },
            TelemetryEvent::Queue {
                ts_ms: 510,
                job_id: "j-42".to_string(),
                resource: "gpu_lease".to_string(),
                holder: "render".to_string(),
                wait_ms: 2_000,
                exec_ms: 8_000,
                fallback_used: false,
            },
            TelemetryEvent::AiCost {
                ts_ms: 520,
                job_id: "j-42".to_string(),
                stage: "quality_gate".to_string(),
                model: "gemini-4-hydrogen".to_string(),
                input_tokens: Some(1000),
                output_tokens: Some(200),
                thoughts_tokens: Some(50),
                cost_usd: Some(0.0125),
            },
            TelemetryEvent::Retry {
                ts_ms: 530,
                job_id: "j-42".to_string(),
                stage: "tts".to_string(),
                target: "textts".to_string(),
                retry_count: 1,
                error: "http_503".to_string(),
                recovery: "backoff_200ms".to_string(),
            },
            TelemetryEvent::Resource {
                ts_ms: 540,
                job_id: "j-42".to_string(),
                stage: "render".to_string(),
                cpu_pct: 42.0,
                ram_used_mb: 8192,
                gpu_util_pct: Some(85),
                vram_used_mb: Some(6400),
                disk_written_mb: 120,
            },
            TelemetryEvent::JobTimeline {
                ts_ms: 600,
                job_id: "j-42".to_string(),
                lesson: "try-n2-1-8".to_string(),
                phase: "completed".to_string(),
                status: "done".to_string(),
                elapsed_ms: 10_000,
            },
        ];

        let mut lines: Vec<String> = events
            .iter()
            .map(|e| serde_json::to_string(e).expect("ser"))
            .collect();
        lines.push("{corrupt partial line".to_string());
        fs::write(tmp.join("events.jsonl"), lines.join("\n") + "\n").expect("write");

        let bundle = write_job_summary_files(&tmp).expect("write summary");
        assert_eq!(bundle.timeline.corrupt_lines, 1);
        assert_eq!(bundle.perf.ranked_stages[0].stage, "render");
        assert!(bundle.perf.ranked_stages[0].is_bottleneck);
        assert_eq!(bundle.perf.gpu_peak_mb, Some(6400));
        assert_eq!(bundle.retries.total_retries, 1);
        assert_eq!(bundle.cost.total_thoughts_tokens, 50);
        assert!(tmp.join("timeline.json").is_file());
        assert!(tmp.join("perf.json").is_file());
        assert!(tmp.join("cost.json").is_file());
        assert!(tmp.join("retries.json").is_file());
        assert!(tmp.join("bottleneck.md").is_file());
        assert!(bundle.bottleneck_md.contains("VRAM `6400 MB`"));
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn resolve_latest_job_dir_rejects_traversal_and_empty_job_id() {
        let tmp = std::env::temp_dir().join(format!("izumi_tel_trav_{}", std::process::id()));
        for bad in ["", "  ", "../escape", "a/b", "a\\b"] {
            let err = resolve_latest_job_dir(&tmp, Some(bad)).expect_err("must reject");
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        }
    }
}
