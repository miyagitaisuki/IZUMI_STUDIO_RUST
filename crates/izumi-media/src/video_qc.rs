//! Kiểm file video cuối: khung, codec, âm lượng, khung đen, khung đứng yên (`lesson_qc.py video`).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;

use crate::MediaError;

/// Khung đen ngắn hơn thế là chuyển cảnh, không tính.
const BLACK_MIN_S: f64 = 0.5;
/// Điểm ảnh tối hơn 10% độ sáng là "đen".
const BLACK_PIX_TH: &str = "0.1";
/// Fade đen ở đầu/cuối video là cố ý.
const BLACK_EDGE_S: f64 = 1.0;
const SHORT_MAX_S: f64 = 60.0;
/// Khung hình đứng yên từ 8 s trở lên báo hiệu render kẹt hoặc thiếu hoạt ảnh.
const FREEZE_MIN_S: f64 = 8.0;
/// Ngưỡng nhiễu FFmpeg `freezedetect`.
const FREEZE_NOISE: &str = "-60dB";
/// Bỏ qua đoạn tĩnh nằm ở biên đầu/cuối video (intro/outro).
const FREEZE_EDGE_S: f64 = 1.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct BlackSegment {
    pub start_s: f64,
    pub end_s: f64,
    pub duration_s: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FreezeSegment {
    pub start_s: f64,
    pub end_s: f64,
    pub duration_s: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Measured {
    pub width: u64,
    pub height: u64,
    pub codec: String,
    pub duration_s: f64,
    pub lufs: Option<f64>,
    pub true_peak_dbfs: Option<f64>,
    pub black_segments: Vec<BlackSegment>,
    pub freeze_segments: Vec<FreezeSegment>,
}

/// Nội dung `<video>.qc-video.json`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct VideoQcReport {
    pub status: &'static str,
    pub file: String,
    pub measured: Measured,
    pub checks: BTreeMap<String, bool>,
}

impl VideoQcReport {
    #[must_use]
    pub fn passed(&self) -> bool {
        self.checks.values().all(|ok| *ok)
    }
}

/// Kích thước và độ dài cho phép của một loại video.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VideoSpec {
    pub width: u64,
    pub height: u64,
    pub max_seconds: Option<f64>,
}

impl VideoSpec {
    #[must_use]
    pub fn lesson(short: bool) -> Self {
        if short {
            Self {
                width: 1080,
                height: 1920,
                max_seconds: Some(SHORT_MAX_S),
            }
        } else {
            Self {
                width: 1920,
                height: 1080,
                max_seconds: None,
            }
        }
    }
}

/// Số cuối cùng viết dạng `<label> <số> <unit>` trong log `ebur128`.
fn last_measure(log: &str, label: &str, unit: &str) -> Option<f64> {
    log.match_indices(label)
        .filter_map(|(at, _)| {
            let mut words = log[at + label.len()..].split_whitespace();
            let value: f64 = words.next()?.parse().ok()?;
            (words.next()? == unit && value.is_finite()).then_some(value)
        })
        .last()
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// Đoạn đen nằm giữa video, bỏ fade ở đầu và cuối.
fn black_segments(log: &str, duration: f64) -> Vec<BlackSegment> {
    let field = |line: &str, key: &str| -> Option<f64> {
        let rest = line.split_once(key)?.1;
        rest.split_whitespace().next()?.parse().ok()
    };
    log.lines()
        .filter_map(|line| Some((field(line, "black_start:")?, field(line, "black_end:")?)))
        .filter(|(start, end)| *start >= BLACK_EDGE_S && *end <= duration - BLACK_EDGE_S)
        .map(|(start, end)| BlackSegment {
            start_s: round2(start),
            end_s: round2(end),
            duration_s: round2(end - start),
        })
        .collect()
}

/// Đoạn khung hình đứng yên >= `FREEZE_MIN_S` nằm trong phần thân video (bỏ biên đầu/cuối).
fn freeze_segments(log: &str, duration: f64) -> Vec<FreezeSegment> {
    let field = |line: &str, key: &str| -> Option<f64> {
        let rest = line.split_once(key)?.1;
        let val: f64 = rest.split_whitespace().next()?.parse().ok()?;
        val.is_finite().then_some(val)
    };
    let mut raw: Vec<(f64, f64)> = Vec::new();
    let mut open_start: Option<f64> = None;
    for line in log.lines() {
        if let Some(start) = field(line, "freeze_start:") {
            open_start = Some(start);
        }
        if let Some((start, end)) =
            field(line, "freeze_end:").and_then(|end| open_start.take().map(|start| (start, end)))
        {
            raw.push((start, end));
        }
    }
    if let Some(start) = open_start.filter(|s| duration.is_finite() && duration > *s) {
        raw.push((start, duration));
    }
    let inner_end = (duration - FREEZE_EDGE_S).max(FREEZE_EDGE_S);
    raw.into_iter()
        .filter(|(start, end)| {
            let clamped_start = start.max(FREEZE_EDGE_S);
            let clamped_end = end.min(inner_end);
            clamped_end - clamped_start >= FREEZE_MIN_S
        })
        .map(|(start, end)| FreezeSegment {
            start_s: round2(start),
            end_s: round2(end),
            duration_s: round2(end - start),
        })
        .collect()
}

/// Chấm từ kết quả `ffprobe -show_streams -show_format` và hai log ffmpeg.
fn grade(
    file: &str,
    probe: &Value,
    loudness_log: &str,
    video_filter_log: &str,
    spec: VideoSpec,
) -> Result<VideoQcReport, MediaError> {
    let invalid = |reason: &str| MediaError::InvalidProbe(format!("{file}: {reason}"));
    let streams = probe["streams"]
        .as_array()
        .ok_or_else(|| invalid("no streams"))?;
    let stream = |kind: &str| streams.iter().find(|s| s["codec_type"] == kind);
    let video = stream("video").ok_or_else(|| invalid("no video stream"))?;
    let width = video["width"].as_u64().ok_or_else(|| invalid("no width"))?;
    let height = video["height"]
        .as_u64()
        .ok_or_else(|| invalid("no height"))?;
    let codec = video["codec_name"]
        .as_str()
        .ok_or_else(|| invalid("no codec"))?;
    let duration: f64 = probe["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse().ok())
        .ok_or_else(|| invalid("no duration"))?;
    let lufs = last_measure(loudness_log, "I:", "LUFS");
    let peak = last_measure(loudness_log, "Peak:", "dBFS");
    let blacks = black_segments(video_filter_log, duration);
    let freezes = freeze_segments(video_filter_log, duration);

    let mut checks = BTreeMap::from([
        (
            format!("{}x{}", spec.width, spec.height),
            (width, height) == (spec.width, spec.height),
        ),
        ("H.264".to_string(), codec == "h264"),
        ("has audio".to_string(), stream("audio").is_some()),
        (
            "loudness -16 +/-1.5 LUFS".to_string(),
            lufs.is_some_and(|v| (v + 16.0).abs() <= 1.5),
        ),
        (
            "true peak <= -1 dBTP".to_string(),
            peak.is_some_and(|v| v <= -0.9),
        ),
        (
            format!("no black frames >= {BLACK_MIN_S} s"),
            blacks.is_empty(),
        ),
        (
            format!("no frozen frames >= {FREEZE_MIN_S} s"),
            freezes.is_empty(),
        ),
    ]);
    if let Some(max) = spec.max_seconds {
        checks.insert(format!("shorter than {max} s"), duration < max);
    }
    let status = if checks.values().all(|ok| *ok) {
        "PASSED"
    } else {
        "FAILED"
    };
    Ok(VideoQcReport {
        status,
        file: file.to_string(),
        measured: Measured {
            width,
            height,
            codec: codec.to_string(),
            duration_s: round2(duration),
            lufs,
            true_peak_dbfs: peak,
            black_segments: blacks,
            freeze_segments: freezes,
        },
        checks,
    })
}

/// `<thư mục>/<tên>.qc-video.json` cạnh video.
#[must_use]
pub fn default_report_path(video: &Path) -> PathBuf {
    video.with_extension("qc-video.json")
}

/// Đo `video` theo `spec` và ghi báo cáo JSON ra `report_path`.
///
/// Trả báo cáo cả khi không đạt; người gọi xét [`VideoQcReport::passed`].
///
/// # Errors
/// Thiếu file, ffprobe/ffmpeg lỗi, hoặc không ghi được báo cáo.
pub async fn check_video(
    video: &Path,
    spec: VideoSpec,
    report_path: &Path,
    timeout_ms: u64,
) -> Result<VideoQcReport, MediaError> {
    if !video.is_file() {
        return Err(MediaError::MissingFile(video.display().to_string()));
    }
    let input = video.display().to_string();
    let probe = crate::probe_streams(video, timeout_ms).await?;
    let loudness = crate::ffmpeg_log(&input, &["-af", "ebur128=peak=true"], timeout_ms).await?;
    let black_f = format!("blackdetect=d={BLACK_MIN_S}:pix_th={BLACK_PIX_TH}");
    let freeze_f = format!("freezedetect=n={FREEZE_NOISE}:d={FREEZE_MIN_S}");
    let filter = format!("{black_f},{freeze_f}");
    let video_log = crate::ffmpeg_log(&input, &["-vf", &filter, "-an"], timeout_ms).await?;
    let name = video
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or(input);
    let report = grade(&name, &probe, &loudness, &video_log, spec)?;
    let body = serde_json::to_string_pretty(&report)
        .map_err(|e| MediaError::InvalidProbe(e.to_string()))?;
    tokio::fs::write(report_path, body + "\n")
        .await
        .map_err(|source| MediaError::Io {
            path: report_path.display().to_string(),
            source,
        })?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const LOUD: &str = "t: 1 M: -20 I: -30.0 LUFS\n  Summary:\n    I:         -16.2 LUFS\n    Peak:       -1.5 dBFS\n";

    fn probe(width: u64, duration: &str) -> Value {
        json!({
            "streams": [
                {"codec_type": "video", "width": width, "height": 1080, "codec_name": "h264"},
                {"codec_type": "audio"}
            ],
            "format": {"duration": duration}
        })
    }

    #[test]
    fn good_video_passes_with_summary_values() {
        let report = grade(
            "a.mp4",
            &probe(1920, "6.0"),
            LOUD,
            "",
            VideoSpec::lesson(false),
        )
        .expect("grade");
        assert!(report.passed());
        assert_eq!(report.status, "PASSED");
        assert_eq!(report.measured.lufs, Some(-16.2));
        assert_eq!(report.measured.true_peak_dbfs, Some(-1.5));
    }

    #[test]
    fn only_black_gaps_away_from_both_ends_fail() {
        let log = "black_start:0.2 black_end:0.9 x\nblack_start:2.5 black_end:3.5 x\nblack_start:5.3 black_end:6.0 x\n";
        let report = grade(
            "a.mp4",
            &probe(1920, "6.0"),
            LOUD,
            log,
            VideoSpec::lesson(false),
        )
        .expect("grade");
        assert!(!report.passed());
        assert_eq!(report.measured.black_segments.len(), 1);
        assert_eq!(report.checks.get("no black frames >= 0.5 s"), Some(&false));
    }

    #[test]
    fn wrong_size_silent_and_long_short_all_fail() {
        let report =
            grade("s.mp4", &probe(1920, "61"), "", "", VideoSpec::lesson(true)).expect("grade");
        for check in [
            "1080x1920",
            "loudness -16 +/-1.5 LUFS",
            "true peak <= -1 dBTP",
            "shorter than 60 s",
        ] {
            assert_eq!(report.checks.get(check), Some(&false), "{check}");
        }
    }

    #[test]
    fn probe_without_video_stream_is_an_error() {
        let empty = json!({"streams": [], "format": {"duration": "1"}});
        assert!(grade("x.mp4", &empty, LOUD, "", VideoSpec::lesson(false)).is_err());
    }

    #[test]
    fn long_freeze_in_middle_fails() {
        let log = "[freezedetect @ 0x1] lavfi.freezedetect.freeze_start: 10.0
                   [freezedetect @ 0x1] lavfi.freezedetect.freeze_duration: 9.5
                   [freezedetect @ 0x1] lavfi.freezedetect.freeze_end: 19.5
";
        let report = grade(
            "a.mp4",
            &probe(1920, "30.0"),
            LOUD,
            log,
            VideoSpec::lesson(false),
        )
        .expect("grade");
        assert!(!report.passed());
        assert_eq!(report.measured.freeze_segments.len(), 1);
        assert_eq!(report.measured.freeze_segments[0].start_s, 10.0);
        assert_eq!(report.measured.freeze_segments[0].end_s, 19.5);
        assert_eq!(report.measured.freeze_segments[0].duration_s, 9.5);
        assert_eq!(report.checks.get("no frozen frames >= 8 s"), Some(&false));
    }

    #[test]
    fn freeze_until_eof_without_end_line_fails() {
        let log = "[freezedetect @ 0x1] lavfi.freezedetect.freeze_start: 10.0
";
        let report = grade(
            "a.mp4",
            &probe(1920, "25.0"),
            LOUD,
            log,
            VideoSpec::lesson(false),
        )
        .expect("grade");
        assert!(!report.passed());
        assert_eq!(report.measured.freeze_segments.len(), 1);
        assert_eq!(report.measured.freeze_segments[0].end_s, 25.0);
        assert_eq!(report.measured.freeze_segments[0].duration_s, 15.0);
    }

    #[test]
    fn short_edge_freeze_does_not_fail() {
        let log = "[freezedetect @ 0x1] lavfi.freezedetect.freeze_start: 0.0
                   [freezedetect @ 0x1] lavfi.freezedetect.freeze_end: 8.5
";
        let report = grade(
            "a.mp4",
            &probe(1920, "30.0"),
            LOUD,
            log,
            VideoSpec::lesson(false),
        )
        .expect("grade");
        assert!(report.passed());
        assert!(report.measured.freeze_segments.is_empty());
        assert_eq!(report.checks.get("no frozen frames >= 8 s"), Some(&true));
    }

    #[test]
    fn report_sits_next_to_the_video() {
        assert_eq!(
            default_report_path(Path::new("d/bai.final.mp4")),
            Path::new("d/bai.final.qc-video.json")
        );
    }
}
