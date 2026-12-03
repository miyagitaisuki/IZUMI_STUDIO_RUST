use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use serde::{Deserialize, Serialize};

#[derive(Debug, Subcommand)]
pub enum ParityCommands {
    /// Compare a newly built lesson's metrics.json against its golden baseline
    Lesson {
        /// Lesson code (e.g. try-n2-1-8) or path to lesson directory / metrics.json
        lesson: String,

        /// Explicit path to golden metrics.json
        #[arg(long)]
        golden: Option<PathBuf>,

        /// Explicit path to actual metrics.json
        #[arg(long)]
        actual: Option<PathBuf>,

        /// Project root directory (defaults to IZUMI_ROOT env or current dir)
        #[arg(long)]
        root: Option<PathBuf>,

        /// Output structured JSON parity report
        #[arg(long)]
        json: bool,

        /// Maximum allowed duration delta in frames (default: 1.0)
        #[arg(long, default_value_t = 1.0)]
        max_frame_delta: f64,

        /// Maximum allowed Integrated Loudness delta in LUFS (default: 0.5)
        #[arg(long, default_value_t = 0.5)]
        max_lufs_delta: f64,

        /// Maximum allowed True Peak delta in dBTP (default: 0.5)
        #[arg(long, default_value_t = 0.5)]
        max_peak_delta: f64,
    },
}

#[derive(Debug, Deserialize)]
pub struct JsonHashMetric {
    pub file: String,
    pub sha256: String,
    #[allow(dead_code)]
    pub canonical_bytes: usize,
}

#[derive(Debug, Default, Deserialize)]
pub struct JsonHashes {
    pub visuals: Option<JsonHashMetric>,
    pub project: Option<JsonHashMetric>,
    pub markers: Option<JsonHashMetric>,
}

#[derive(Debug, Deserialize)]
pub struct MediaMetric {
    #[allow(dead_code)]
    pub file: String,
    pub duration_sec: f64,
    pub fps: Option<f64>,
    #[allow(dead_code)]
    pub nb_frames: Option<u64>,
    pub width: u32,
    pub height: u32,
    #[allow(dead_code)]
    pub video_codec: Option<String>,
    pub has_audio: bool,
    #[allow(dead_code)]
    pub audio_codec: Option<String>,
    #[allow(dead_code)]
    pub audio_sample_rate: Option<u32>,
}

#[derive(Debug, Deserialize)]
pub struct LoudnessMetric {
    pub integrated_lufs: Option<f64>,
    #[allow(dead_code)]
    pub lra_lu: Option<f64>,
    pub true_peak_dbtp: Option<f64>,
}

#[derive(Debug, Deserialize)]
pub struct FrameSample {
    pub percent: u8,
    #[allow(dead_code)]
    pub timestamp_sec: f64,
    pub sha256_rgb24: String,
    #[allow(dead_code)]
    pub bytes: usize,
}

#[derive(Debug, Deserialize)]
pub struct QcSummary {
    #[allow(dead_code)]
    pub file: String,
    pub verdict: String,
    #[allow(dead_code)]
    pub error_count: usize,
    #[allow(dead_code)]
    pub warning_count: usize,
    #[allow(dead_code)]
    pub sha256: String,
}

#[derive(Debug, Deserialize)]
pub struct LessonMetrics {
    #[allow(dead_code)]
    pub schema_version: u32,
    pub lesson_id: String,
    #[serde(default)]
    pub json_hashes: JsonHashes,
    pub media: Option<MediaMetric>,
    pub loudness: Option<LoudnessMetric>,
    #[serde(default)]
    pub frame_samples: Vec<FrameSample>,
    pub lesson_qc: Option<QcSummary>,
}

#[derive(Debug, Clone, Copy)]
pub struct ParityThresholds {
    pub max_frame_delta: f64,
    pub max_lufs_delta: f64,
    pub max_peak_delta: f64,
}

impl Default for ParityThresholds {
    fn default() -> Self {
        Self {
            max_frame_delta: 1.0,
            max_lufs_delta: 0.5,
            max_peak_delta: 0.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CheckStatus {
    Pass,
    Fail,
    Skip,
}

#[derive(Debug, Serialize)]
pub struct ParityRow {
    pub metric: String,
    pub golden: String,
    pub actual: String,
    pub delta: String,
    pub status: CheckStatus,
}

#[derive(Debug, Serialize)]
pub struct ParityReport {
    pub lesson_id: String,
    pub passed: bool,
    pub total_checks: usize,
    pub failed_checks: usize,
    pub rows: Vec<ParityRow>,
}

fn short_hash(hex: &str) -> &str {
    hex.get(..12).unwrap_or(hex)
}

fn push_hash_check(
    rows: &mut Vec<ParityRow>,
    metric: &str,
    golden: Option<&JsonHashMetric>,
    actual: Option<&JsonHashMetric>,
) {
    match (golden, actual) {
        (None, None) => rows.push(ParityRow {
            metric: metric.to_string(),
            golden: "none".to_string(),
            actual: "none".to_string(),
            delta: "-".to_string(),
            status: CheckStatus::Skip,
        }),
        (Some(g), Some(a)) => {
            let eq = g.sha256.eq_ignore_ascii_case(&a.sha256);
            rows.push(ParityRow {
                metric: metric.to_string(),
                golden: format!("{} ({})", short_hash(&g.sha256), g.file),
                actual: format!("{} ({})", short_hash(&a.sha256), a.file),
                delta: if eq {
                    "0".to_string()
                } else {
                    "DIFF".to_string()
                },
                status: if eq {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
            });
        }
        (Some(g), None) => rows.push(ParityRow {
            metric: metric.to_string(),
            golden: short_hash(&g.sha256).to_string(),
            actual: "MISSING".to_string(),
            delta: "MISSING".to_string(),
            status: CheckStatus::Fail,
        }),
        (None, Some(a)) => rows.push(ParityRow {
            metric: metric.to_string(),
            golden: "none".to_string(),
            actual: short_hash(&a.sha256).to_string(),
            delta: "EXTRA".to_string(),
            status: CheckStatus::Skip,
        }),
    }
}

fn push_float_check(
    rows: &mut Vec<ParityRow>,
    metric: &str,
    unit: &str,
    golden: Option<f64>,
    actual: Option<f64>,
    max_delta: f64,
) {
    match (golden, actual) {
        (None, None) => rows.push(ParityRow {
            metric: metric.to_string(),
            golden: "none".to_string(),
            actual: "none".to_string(),
            delta: "-".to_string(),
            status: CheckStatus::Skip,
        }),
        (Some(g), Some(a)) => {
            if !g.is_finite() || !a.is_finite() || !max_delta.is_finite() || max_delta < 0.0 {
                rows.push(ParityRow {
                    metric: metric.to_string(),
                    golden: format!("{g}"),
                    actual: format!("{a}"),
                    delta: "NON_FINITE".to_string(),
                    status: CheckStatus::Fail,
                });
                return;
            }
            let diff = (a - g).abs();
            let ok = diff <= max_delta + 1e-9;
            rows.push(ParityRow {
                metric: metric.to_string(),
                golden: format!("{g:.3} {unit}"),
                actual: format!("{a:.3} {unit}"),
                delta: format!("{:+.3} {unit} (<= {max_delta:.2})", a - g),
                status: if ok {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
            });
        }
        (Some(g), None) => rows.push(ParityRow {
            metric: metric.to_string(),
            golden: format!("{g:.3} {unit}"),
            actual: "MISSING".to_string(),
            delta: "MISSING".to_string(),
            status: CheckStatus::Fail,
        }),
        (None, Some(a)) => rows.push(ParityRow {
            metric: metric.to_string(),
            golden: "none".to_string(),
            actual: format!("{a:.3} {unit}"),
            delta: "EXTRA".to_string(),
            status: CheckStatus::Skip,
        }),
    }
}

pub fn compare_metrics(
    golden: &LessonMetrics,
    actual: &LessonMetrics,
    thresholds: ParityThresholds,
) -> ParityReport {
    let mut rows = Vec::new();

    push_hash_check(
        &mut rows,
        "json.visuals",
        golden.json_hashes.visuals.as_ref(),
        actual.json_hashes.visuals.as_ref(),
    );
    push_hash_check(
        &mut rows,
        "json.project",
        golden.json_hashes.project.as_ref(),
        actual.json_hashes.project.as_ref(),
    );
    push_hash_check(
        &mut rows,
        "json.markers",
        golden.json_hashes.markers.as_ref(),
        actual.json_hashes.markers.as_ref(),
    );

    match (&golden.media, &actual.media) {
        (None, None) => rows.push(ParityRow {
            metric: "media".to_string(),
            golden: "none".to_string(),
            actual: "none".to_string(),
            delta: "-".to_string(),
            status: CheckStatus::Skip,
        }),
        (Some(g), Some(a)) => {
            let res_ok = g.width == a.width && g.height == a.height;
            rows.push(ParityRow {
                metric: "media.resolution".to_string(),
                golden: format!("{}x{}", g.width, g.height),
                actual: format!("{}x{}", a.width, a.height),
                delta: if res_ok {
                    "0".to_string()
                } else {
                    "DIFF".to_string()
                },
                status: if res_ok {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
            });

            let fps = g.fps.filter(|f| f.is_finite() && *f > 0.0).unwrap_or(30.0);
            if !g.duration_sec.is_finite() || !a.duration_sec.is_finite() {
                rows.push(ParityRow {
                    metric: "media.duration".to_string(),
                    golden: format!("{}", g.duration_sec),
                    actual: format!("{}", a.duration_sec),
                    delta: "NON_FINITE".to_string(),
                    status: CheckStatus::Fail,
                });
            } else {
                let frame_diff = ((a.duration_sec - g.duration_sec) * fps).abs();
                let dur_ok = frame_diff <= thresholds.max_frame_delta + 1e-6;
                rows.push(ParityRow {
                    metric: "media.duration".to_string(),
                    golden: format!("{:.3}s", g.duration_sec),
                    actual: format!("{:.3}s", a.duration_sec),
                    delta: format!(
                        "{:+.2}f (<= {:.1}f)",
                        (a.duration_sec - g.duration_sec) * fps,
                        thresholds.max_frame_delta
                    ),
                    status: if dur_ok {
                        CheckStatus::Pass
                    } else {
                        CheckStatus::Fail
                    },
                });
            }

            let audio_ok = g.has_audio == a.has_audio;
            rows.push(ParityRow {
                metric: "media.has_audio".to_string(),
                golden: g.has_audio.to_string(),
                actual: a.has_audio.to_string(),
                delta: if audio_ok {
                    "0".to_string()
                } else {
                    "DIFF".to_string()
                },
                status: if audio_ok {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
            });
        }
        (Some(g), None) => rows.push(ParityRow {
            metric: "media".to_string(),
            golden: format!("{}x{} ({:.3}s)", g.width, g.height, g.duration_sec),
            actual: "MISSING".to_string(),
            delta: "MISSING".to_string(),
            status: CheckStatus::Fail,
        }),
        (None, Some(a)) => rows.push(ParityRow {
            metric: "media".to_string(),
            golden: "none".to_string(),
            actual: format!("{}x{} ({:.3}s)", a.width, a.height, a.duration_sec),
            delta: "EXTRA".to_string(),
            status: CheckStatus::Skip,
        }),
    }

    push_float_check(
        &mut rows,
        "loudness.integrated_lufs",
        "LUFS",
        golden.loudness.as_ref().and_then(|l| l.integrated_lufs),
        actual.loudness.as_ref().and_then(|l| l.integrated_lufs),
        thresholds.max_lufs_delta,
    );
    push_float_check(
        &mut rows,
        "loudness.true_peak_dbtp",
        "dBTP",
        golden.loudness.as_ref().and_then(|l| l.true_peak_dbtp),
        actual.loudness.as_ref().and_then(|l| l.true_peak_dbtp),
        thresholds.max_peak_delta,
    );

    let actual_frames: HashMap<u8, &str> = actual
        .frame_samples
        .iter()
        .map(|s| (s.percent, s.sha256_rgb24.as_str()))
        .collect();
    for g_sample in &golden.frame_samples {
        let metric = format!("frame.{}%", g_sample.percent);
        match actual_frames.get(&g_sample.percent) {
            Some(a_hash) => {
                let eq = g_sample.sha256_rgb24.eq_ignore_ascii_case(a_hash);
                rows.push(ParityRow {
                    metric,
                    golden: short_hash(&g_sample.sha256_rgb24).to_string(),
                    actual: short_hash(a_hash).to_string(),
                    delta: if eq {
                        "0".to_string()
                    } else {
                        "HASH_DIFF".to_string()
                    },
                    status: if eq {
                        CheckStatus::Pass
                    } else {
                        CheckStatus::Fail
                    },
                });
            }
            None => rows.push(ParityRow {
                metric,
                golden: short_hash(&g_sample.sha256_rgb24).to_string(),
                actual: "MISSING".to_string(),
                delta: "MISSING".to_string(),
                status: CheckStatus::Fail,
            }),
        }
    }

    match (&golden.lesson_qc, &actual.lesson_qc) {
        (None, None) => rows.push(ParityRow {
            metric: "lesson_qc.verdict".to_string(),
            golden: "none".to_string(),
            actual: "none".to_string(),
            delta: "-".to_string(),
            status: CheckStatus::Skip,
        }),
        (Some(g), Some(a)) => {
            let eq = g.verdict.eq_ignore_ascii_case(&a.verdict);
            rows.push(ParityRow {
                metric: "lesson_qc.verdict".to_string(),
                golden: g.verdict.clone(), // CLONE_REASON: ParityRow sở hữu chuỗi để serialize JSON
                actual: a.verdict.clone(), // CLONE_REASON: ParityRow sở hữu chuỗi để serialize JSON
                delta: if eq {
                    "0".to_string()
                } else {
                    "DIFF".to_string()
                },
                status: if eq {
                    CheckStatus::Pass
                } else {
                    CheckStatus::Fail
                },
            });
        }
        (Some(g), None) => rows.push(ParityRow {
            metric: "lesson_qc.verdict".to_string(),
            golden: g.verdict.clone(), // CLONE_REASON: ParityRow sở hữu chuỗi để serialize JSON
            actual: "MISSING".to_string(),
            delta: "MISSING".to_string(),
            status: CheckStatus::Fail,
        }),
        (None, Some(a)) => rows.push(ParityRow {
            metric: "lesson_qc.verdict".to_string(),
            golden: "none".to_string(),
            actual: a.verdict.clone(), // CLONE_REASON: ParityRow sở hữu chuỗi để serialize JSON
            delta: "EXTRA".to_string(),
            status: CheckStatus::Skip,
        }),
    }

    let failed_checks = rows
        .iter()
        .filter(|r| r.status == CheckStatus::Fail)
        .count();
    let total_checks = rows
        .iter()
        .filter(|r| r.status != CheckStatus::Skip)
        .count();

    ParityReport {
        // CLONE_REASON: ParityReport sở hữu lesson_id tách khỏi vòng đời &LessonMetrics
        lesson_id: golden.lesson_id.clone(),
        passed: failed_checks == 0,
        total_checks,
        failed_checks,
        rows,
    }
}

pub fn format_human(report: &ParityReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Lesson Parity Report: {} [{}]\n",
        report.lesson_id,
        if report.passed { "PASS" } else { "FAIL" }
    ));
    out.push_str(&format!(
        "{:<26} {:<24} {:<24} {:<22} {}\n",
        "METRIC", "GOLDEN", "ACTUAL", "DELTA", "STATUS"
    ));
    for row in &report.rows {
        let tag = match row.status {
            CheckStatus::Pass => "PASS",
            CheckStatus::Fail => "FAIL",
            CheckStatus::Skip => "SKIP",
        };
        out.push_str(&format!(
            "{:<26} {:<24} {:<24} {:<22} {}\n",
            row.metric, row.golden, row.actual, row.delta, tag
        ));
    }
    out.push_str(&format!(
        "Summary: {} checked, {} failed\n",
        report.total_checks, report.failed_checks
    ));
    out
}

fn load_metrics(path: &Path) -> Result<LessonMetrics, String> {
    let raw = fs::read_to_string(path)
        .map_err(|err| format!("Failed to read metrics file '{}': {err}", path.display()))?;
    let trimmed = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
    serde_json::from_str::<LessonMetrics>(trimmed)
        .map_err(|err| format!("Invalid metrics JSON '{}': {err}", path.display()))
}

fn extract_lesson_id(lesson_arg: &str) -> String {
    let path = Path::new(lesson_arg);
    if path.extension().and_then(|e| e.to_str()) == Some("json") {
        if let Some(parent_name) = path.parent().and_then(|p| p.file_name()) {
            return parent_name.to_string_lossy().into_owned();
        }
    }
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| lesson_arg.to_string())
}

fn resolve_actual_path(lesson_arg: &str, lesson_id: &str, root: &Path) -> PathBuf {
    let direct = PathBuf::from(lesson_arg);
    if direct.is_file() {
        return direct;
    }
    let candidates = [
        direct.join("outputs/metrics.json"),
        direct.join("metrics.json"),
        root.join("lessons")
            .join(lesson_id)
            .join("outputs/metrics.json"),
        root.join("lessons").join(lesson_id).join("metrics.json"),
    ];
    for c in &candidates {
        if c.is_file() {
            return c.clone(); // CLONE_REASON: trả về PathBuf sở hữu từ mảng ứng viên cục bộ
        }
    }
    direct.join("outputs/metrics.json")
}

pub fn run_parity_command(command: ParityCommands) -> ExitCode {
    match command {
        ParityCommands::Lesson {
            lesson,
            golden,
            actual,
            root,
            json,
            max_frame_delta,
            max_lufs_delta,
            max_peak_delta,
        } => {
            let root_path = crate::resolve_root(root);
            let lesson_id = extract_lesson_id(&lesson);
            let golden_path = golden.unwrap_or_else(|| {
                root_path
                    .join("tests/golden_lessons")
                    .join(&lesson_id)
                    .join("metrics.json")
            });
            let actual_path =
                actual.unwrap_or_else(|| resolve_actual_path(&lesson, &lesson_id, &root_path));

            let golden_metrics = match load_metrics(&golden_path) {
                Ok(m) => m,
                Err(err) => {
                    eprintln!("[izumi parity] {err}");
                    return ExitCode::from(1);
                }
            };
            let actual_metrics = match load_metrics(&actual_path) {
                Ok(m) => m,
                Err(err) => {
                    eprintln!("[izumi parity] {err}");
                    return ExitCode::from(1);
                }
            };

            let thresholds = ParityThresholds {
                max_frame_delta,
                max_lufs_delta,
                max_peak_delta,
            };
            let report = compare_metrics(&golden_metrics, &actual_metrics, thresholds);

            if json {
                match serde_json::to_string_pretty(&report) {
                    Ok(text) => println!("{text}"),
                    Err(err) => {
                        eprintln!("[izumi parity] Failed to serialize JSON report: {err}");
                        return ExitCode::from(1);
                    }
                }
            } else {
                print!("{}", format_human(&report));
            }

            if report.passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_metrics() -> LessonMetrics {
        LessonMetrics {
            schema_version: 1,
            lesson_id: "try-n2-1-8".to_string(),
            json_hashes: JsonHashes {
                visuals: Some(JsonHashMetric {
                    file: "try-n2-1-8.visuals.json".to_string(),
                    sha256: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
                        .to_string(),
                    canonical_bytes: 1200,
                }),
                project: Some(JsonHashMetric {
                    file: "project.json".to_string(),
                    sha256: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
                        .to_string(),
                    canonical_bytes: 400,
                }),
                markers: Some(JsonHashMetric {
                    file: "markers.json".to_string(),
                    sha256: "cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc"
                        .to_string(),
                    canonical_bytes: 300,
                }),
            },
            media: Some(MediaMetric {
                file: "try-n2-1-8.mp4".to_string(),
                duration_sec: 120.0,
                fps: Some(30.0),
                nb_frames: Some(3600),
                width: 1920,
                height: 1080,
                video_codec: Some("h264".to_string()),
                has_audio: true,
                audio_codec: Some("aac".to_string()),
                audio_sample_rate: Some(48000),
            }),
            loudness: Some(LoudnessMetric {
                integrated_lufs: Some(-16.0),
                lra_lu: Some(3.2),
                true_peak_dbtp: Some(-1.2),
            }),
            frame_samples: vec![
                FrameSample {
                    percent: 10,
                    timestamp_sec: 12.0,
                    sha256_rgb24: "11111111111111111111111111111111".to_string(),
                    bytes: 6220800,
                },
                FrameSample {
                    percent: 50,
                    timestamp_sec: 60.0,
                    sha256_rgb24: "55555555555555555555555555555555".to_string(),
                    bytes: 6220800,
                },
                FrameSample {
                    percent: 90,
                    timestamp_sec: 108.0,
                    sha256_rgb24: "99999999999999999999999999999999".to_string(),
                    bytes: 6220800,
                },
            ],
            lesson_qc: Some(QcSummary {
                file: "lesson_qc.json".to_string(),
                verdict: "PASSED".to_string(),
                error_count: 0,
                warning_count: 0,
                sha256: "dddddddddddddddddddddddddddddddd".to_string(),
            }),
        }
    }

    #[test]
    fn identical_metrics_pass_all_checks() {
        let g = sample_metrics();
        let a = sample_metrics();
        let report = compare_metrics(&g, &a, ParityThresholds::default());
        assert!(report.passed);
        assert_eq!(report.failed_checks, 0);
        assert_eq!(report.total_checks, 12);
    }

    #[test]
    fn within_tolerance_duration_lufs_peak_passes() {
        let g = sample_metrics();
        let mut a = sample_metrics();
        if let Some(m) = a.media.as_mut() {
            m.duration_sec = 120.02; // 0.6 frames at 30fps <= 1.0
        }
        if let Some(l) = a.loudness.as_mut() {
            l.integrated_lufs = Some(-16.49);
            l.true_peak_dbtp = Some(-0.7); // +0.50 dBTP
        }
        let report = compare_metrics(&g, &a, ParityThresholds::default());
        assert!(report.passed, "unexpected failures: {:?}", report.rows);
    }

    #[test]
    fn exceeding_tolerance_and_hash_diff_fail() {
        let g = sample_metrics();
        let mut a = sample_metrics();
        if let Some(v) = a.json_hashes.visuals.as_mut() {
            v.sha256 =
                "ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff".to_string();
        }
        if let Some(m) = a.media.as_mut() {
            m.duration_sec = 120.1; // 3 frames > 1 frame
        }
        if let Some(l) = a.loudness.as_mut() {
            l.integrated_lufs = Some(-14.5); // +1.5 LUFS > 0.5
        }
        if let Some(qc) = a.lesson_qc.as_mut() {
            qc.verdict = "FAILED".to_string();
        }
        let report = compare_metrics(&g, &a, ParityThresholds::default());
        assert!(!report.passed);
        assert_eq!(report.failed_checks, 4);
    }

    #[test]
    fn empty_optional_fields_skip_without_panicking() {
        let empty = LessonMetrics {
            schema_version: 1,
            lesson_id: "empty".to_string(),
            json_hashes: JsonHashes::default(),
            media: None,
            loudness: None,
            frame_samples: Vec::new(),
            lesson_qc: None,
        };
        let report = compare_metrics(&empty, &empty, ParityThresholds::default());
        assert!(report.passed);
        assert_eq!(report.total_checks, 0);
    }

    #[test]
    fn nan_loudness_and_missing_frame_fail_safely() {
        let g = sample_metrics();
        let mut a = sample_metrics();
        if let Some(l) = a.loudness.as_mut() {
            l.integrated_lufs = Some(f64::NAN);
        }
        a.frame_samples.pop(); // drop 90%
        let report = compare_metrics(&g, &a, ParityThresholds::default());
        assert!(!report.passed);
        assert_eq!(report.failed_checks, 2);
    }

    #[test]
    fn large_frame_sample_list_scales_cleanly() {
        let mut g = sample_metrics();
        g.frame_samples = (0u8..100u8)
            .map(|i| FrameSample {
                percent: i,
                timestamp_sec: f64::from(i),
                sha256_rgb24: format!("{i:064x}"),
                bytes: 1024,
            })
            .collect();
        let mut a = sample_metrics();
        a.frame_samples = (0u8..100u8)
            .map(|i| FrameSample {
                percent: i,
                timestamp_sec: f64::from(i),
                sha256_rgb24: format!("{i:064x}"),
                bytes: 1024,
            })
            .collect();
        let report = compare_metrics(&g, &a, ParityThresholds::default());
        assert!(report.passed);
        assert_eq!(report.total_checks, 109);
    }

    #[test]
    fn format_human_renders_summary_and_status() {
        let g = sample_metrics();
        let report = compare_metrics(&g, &g, ParityThresholds::default());
        let text = format_human(&report);
        assert!(text.contains("Lesson Parity Report: try-n2-1-8 [PASS]"));
        assert!(text.contains("Summary: 12 checked, 0 failed"));
    }

    #[test]
    fn load_metrics_returns_err_on_missing_or_invalid_file() {
        let missing = PathBuf::from("nonexistent_metrics_99999.json");
        assert!(load_metrics(&missing).is_err());

        let bad_path =
            std::env::temp_dir().join(format!("izumi_parity_bad_{}.json", std::process::id()));
        fs::write(&bad_path, "{ not valid json").expect("write bad json");
        assert!(load_metrics(&bad_path).is_err());
        let _ = fs::remove_file(&bad_path);
    }
}
