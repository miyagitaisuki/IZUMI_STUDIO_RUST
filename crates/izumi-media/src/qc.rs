//! Kiểm chất lượng âm thanh bài giảng (Chặng 2 · Mục 2.2).
//!
//! Thuần tính toán: không gọi FFmpeg. Nhận đầu ra JSON của
//! `ffmpeg -af loudnorm=print_format=json` (phân tích một lượt, đo tại chỗ)
//! rồi chấm đạt/không đạt theo ngưỡng. Ngưỡng khớp `lesson_qc.py` ở repo cũ:
//! lệch LUFS tối đa ±1,0 dB so với mục tiêu, true-peak không vượt -1,0 dBTP.

use serde::{Deserialize, Serialize};

use crate::MediaError;

/// Số đo `loudnorm` một lượt. Các trường là chuỗi trong JSON của FFmpeg.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct LoudnessReport {
    pub input_i: String,
    pub input_tp: String,
    pub input_lra: String,
    pub input_thresh: String,
}

impl LoudnessReport {
    pub fn integrated_lufs(&self) -> Result<f64, MediaError> {
        parse_field("input_i", &self.input_i)
    }

    pub fn true_peak_dbtp(&self) -> Result<f64, MediaError> {
        parse_field("input_tp", &self.input_tp)
    }
}

fn parse_field(name: &str, raw: &str) -> Result<f64, MediaError> {
    let v: f64 = raw
        .trim()
        .parse()
        .map_err(|_| MediaError::ParseLoudness(format!("{name}={raw}")))?;
    if !v.is_finite() {
        return Err(MediaError::ParseLoudness(format!("{name}={raw}")));
    }
    Ok(v)
}

/// Tách khối JSON cuối cùng của `loudnorm` ra khỏi stderr đầy log của FFmpeg.
pub fn parse_loudnorm_json(stderr: &str) -> Result<LoudnessReport, MediaError> {
    let end = stderr
        .rfind('}')
        .ok_or_else(|| MediaError::ParseLoudness("không có khối JSON".to_string()))?;
    let start = stderr[..end]
        .rfind('{')
        .ok_or_else(|| MediaError::ParseLoudness("không có dấu '{' mở".to_string()))?;
    serde_json::from_str(&stderr[start..=end]).map_err(|e| MediaError::ParseLoudness(e.to_string()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QcVerdict {
    Pass,
    Fail,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioQcResult {
    pub verdict: QcVerdict,
    pub integrated_lufs: f64,
    pub true_peak_dbtp: f64,
    /// Các lý do không đạt; rỗng khi `Pass`.
    pub reasons: Vec<String>,
}

pub const LUFS_TOLERANCE_DB: f64 = 1.0;
pub const TRUE_PEAK_LIMIT_DBTP: f64 = -1.0;

/// Chấm đạt/không đạt so với mục tiêu LUFS.
pub fn grade_audio(report: &LoudnessReport, target_lufs: f64) -> Result<AudioQcResult, MediaError> {
    let lufs = report.integrated_lufs()?;
    let tp = report.true_peak_dbtp()?;
    let mut reasons = Vec::new();
    if (lufs - target_lufs).abs() > LUFS_TOLERANCE_DB {
        reasons.push(format!(
            "LUFS {lufs:.1} lệch mục tiêu {target_lufs:.1} quá ±{LUFS_TOLERANCE_DB:.1} dB"
        ));
    }
    if tp > TRUE_PEAK_LIMIT_DBTP {
        reasons.push(format!(
            "true-peak {tp:.1} dBTP vượt giới hạn {TRUE_PEAK_LIMIT_DBTP:.1} dBTP"
        ));
    }
    Ok(AudioQcResult {
        verdict: if reasons.is_empty() {
            QcVerdict::Pass
        } else {
            QcVerdict::Fail
        },
        integrated_lufs: lufs,
        true_peak_dbtp: tp,
        reasons,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE_STDERR: &str = r#"
[Parsed_loudnorm_0 @ 0x55] Measured
{
	"input_i" : "-16.42",
	"input_tp" : "-2.10",
	"input_lra" : "6.00",
	"input_thresh" : "-26.80",
	"output_i" : "-16.00",
	"target_offset" : "0.42"
}
"#;

    #[test]
    fn parses_loudnorm_json_from_noisy_stderr() {
        let r = parse_loudnorm_json(SAMPLE_STDERR).expect("parse");
        assert_eq!(r.integrated_lufs().expect("i"), -16.42);
        assert_eq!(r.true_peak_dbtp().expect("tp"), -2.10);
    }

    #[test]
    fn passes_when_within_tolerance_and_below_peak_limit() {
        let r = parse_loudnorm_json(SAMPLE_STDERR).expect("parse");
        let g = grade_audio(&r, -16.0).expect("grade");
        assert_eq!(g.verdict, QcVerdict::Pass);
        assert!(g.reasons.is_empty());
    }

    #[test]
    fn fails_on_loudness_drift_and_clipping_with_reasons() {
        let loud = LoudnessReport {
            input_i: "-12.0".into(),
            input_tp: "-0.2".into(),
            input_lra: "4".into(),
            input_thresh: "-22".into(),
        };
        let g = grade_audio(&loud, -16.0).expect("grade");
        assert_eq!(g.verdict, QcVerdict::Fail);
        assert_eq!(g.reasons.len(), 2);
    }

    #[test]
    fn rejects_missing_or_non_numeric_measurements() {
        assert!(parse_loudnorm_json("không có gì").is_err());
        let bad = LoudnessReport {
            input_i: "N/A".into(),
            input_tp: "-2".into(),
            input_lra: "1".into(),
            input_thresh: "-20".into(),
        };
        assert!(grade_audio(&bad, -16.0).is_err());
    }
}
