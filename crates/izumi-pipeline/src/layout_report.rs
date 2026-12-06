//! Kiểu có cấu trúc cho `layout_report.json` — báo cáo DOM audit do `lesson.ts check --audit-mode`
//! ghi ra (Chặng 5.6). Rust chỉ đọc file; không tự chạy Node/Remotion.
//!
//! Chỉ khai báo các trường gate và báo cáo cần. Trường lạ (ví dụ `metrics`, `elements`,
//! `safe_zone`) bị bỏ qua khi đọc, để báo cáo mới thêm trường không làm vỡ gate.
//! Fail-closed: `version != 1`, JSON hỏng, thiếu `summary` hay `summary.error_count` đều là lỗi.

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Phiên bản schema `LayoutReport` mà Rust hiểu.
pub const LAYOUT_REPORT_VERSION: u64 = 1;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum LayoutReportError {
    #[error("không đọc được JSON: {0}")]
    Json(String),

    #[error("version {0} không được hỗ trợ (cần {LAYOUT_REPORT_VERSION})")]
    UnsupportedVersion(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayoutAspect {
    #[serde(rename = "16:9")]
    Landscape16x9,
    #[serde(rename = "9:16")]
    Portrait9x16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ViolationSeverity {
    Error,
    Warning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutViewport {
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutSummary {
    pub ok: bool,
    pub total_scenes: u64,
    pub passed_scenes: u64,
    pub error_count: u64,
    pub warning_count: u64,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutViolation {
    /// Mã vi phạm (ví dụ `OUT_OF_VIEWPORT`). Giữ dạng chuỗi để mã mới không làm vỡ đọc.
    pub code: String,
    pub severity: ViolationSeverity,
    pub element_id: String,
    pub message: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutScene {
    pub scene_index: u64,
    pub template: String,
    pub cue: u64,
    pub frame: u64,
    pub ok: bool,
    #[serde(default)]
    pub violations: Vec<LayoutViolation>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayoutReport {
    pub version: u64,
    pub visuals: String,
    pub aspect: LayoutAspect,
    pub viewport: LayoutViewport,
    pub summary: LayoutSummary,
    #[serde(default)]
    pub scenes: Vec<LayoutScene>,
}

impl LayoutReport {
    /// Đọc và kiểm `version` trước khi trả báo cáo.
    pub fn parse(raw: &str) -> Result<Self, LayoutReportError> {
        // Kiểm version trước để báo đúng lỗi khi schema lạ (thay vì lỗi thiếu trường).
        let value: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| LayoutReportError::Json(e.to_string()))?;
        match value.get("version").and_then(serde_json::Value::as_u64) {
            Some(LAYOUT_REPORT_VERSION) => {}
            Some(other) => return Err(LayoutReportError::UnsupportedVersion(other)),
            None => return Err(LayoutReportError::Json("thiếu trường version".to_string())),
        }
        // Báo đúng tên trường cho lỗi hay gặp nhất (thiếu tổng số lỗi), thay vì thông báo chung của serde.
        let summary = value
            .get("summary")
            .ok_or_else(|| LayoutReportError::Json("thiếu trường summary".to_string()))?;
        if summary
            .get("error_count")
            .and_then(serde_json::Value::as_u64)
            .is_none()
        {
            return Err(LayoutReportError::Json(
                "thiếu summary.error_count (số nguyên không âm)".to_string(),
            ));
        }
        serde_json::from_value(value).map_err(|e| LayoutReportError::Json(e.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn report_json(error_count: u64, version: &str) -> String {
        format!(
            r#"{{
              "version": {version},
              "visuals": "lesson.visuals.json",
              "aspect": "16:9",
              "viewport": {{ "width": 1920, "height": 1080 }},
              "safe_zone": {{ "anything": true }},
              "summary": {{
                "ok": {ok}, "total_scenes": 2, "passed_scenes": 1,
                "error_count": {error_count}, "warning_count": 0, "duration_ms": 12
              }},
              "scenes": [
                {{
                  "scene_index": 0, "template": "vn", "cue": 0, "frame": 30, "ok": {ok},
                  "metrics": {{ "min_font_size_px": 20 }}, "elements": [],
                  "violations": [{{
                    "code": "OUT_OF_VIEWPORT", "severity": "error", "element_id": "e1",
                    "rect": {{ "x": 0, "y": 0, "w": 1, "h": 1 }}, "message": "vượt khung"
                  }}]
                }}
              ]
            }}"#,
            ok = error_count == 0,
        )
    }

    #[test]
    fn parses_v1_report_and_ignores_unknown_fields() {
        let report = LayoutReport::parse(&report_json(1, "1")).expect("parse v1");
        assert_eq!(report.summary.error_count, 1);
        assert_eq!(report.aspect, LayoutAspect::Landscape16x9);
        assert_eq!(
            report.scenes[0].violations[0].severity,
            ViolationSeverity::Error
        );
    }

    #[test]
    fn rejects_unknown_version() {
        let err = LayoutReport::parse(&report_json(0, "2")).expect_err("version 2");
        assert_eq!(err, LayoutReportError::UnsupportedVersion(2));
    }

    #[test]
    fn rejects_missing_version() {
        let raw = report_json(0, "1").replacen("\"version\": 1,", "", 1);
        assert!(matches!(
            LayoutReport::parse(&raw),
            Err(LayoutReportError::Json(_))
        ));
    }

    #[test]
    fn rejects_missing_error_count() {
        let raw = report_json(0, "1").replacen("\"error_count\": 0,", "", 1);
        assert!(matches!(
            LayoutReport::parse(&raw),
            Err(LayoutReportError::Json(_))
        ));
    }

    /// Báo cáo thật do `lesson.ts check --audit-mode` (Windows, Chrome headless) sinh ra cho
    /// `scenes/lesson-sample.visuals.json`. Không sửa tay; `visuals` là đường dẫn máy nên không khóa.
    const GOLDEN: &str = include_str!("../tests/fixtures/layout/lesson-sample.layout_report.json");
    pub(super) const GOLDEN_FOR_SCHEMA: &str = GOLDEN;

    #[test]
    fn golden_from_lesson_ts_parses_and_is_clean() {
        let report = LayoutReport::parse(GOLDEN).expect("golden parses");
        assert_eq!(report.version, LAYOUT_REPORT_VERSION);
        assert_eq!(report.aspect, LayoutAspect::Landscape16x9);
        assert_eq!(
            report.viewport,
            LayoutViewport {
                width: 1920,
                height: 1080
            }
        );
        assert_eq!(report.summary.total_scenes, 6);
        assert_eq!(report.summary.passed_scenes, 6);
        assert_eq!(report.summary.error_count, 0);
        assert_eq!(report.scenes.len(), 6);
        assert!(report
            .scenes
            .iter()
            .all(|s| s.ok && s.violations.is_empty()));
    }

    #[test]
    fn rejects_broken_json() {
        assert!(matches!(
            LayoutReport::parse("{not json"),
            Err(LayoutReportError::Json(_))
        ));
    }
}

#[cfg(test)]
mod schema_drift_tests {

    /// `schemas/layout_report.schema.json` sinh bởi `tools/gen_layout_report_schema.py`. Test này
    /// giữ schema không lệch kiểu Rust: các trường bắt buộc và enum phải khớp.
    const SCHEMA: &str = include_str!("../../../schemas/layout_report.schema.json");

    fn required(value: &serde_json::Value) -> Vec<String> {
        let mut keys: Vec<String> = value["required"]
            .as_array()
            .expect("required array")
            .iter()
            .map(|k| k.as_str().expect("string key").to_string())
            .collect();
        keys.sort();
        keys
    }

    #[test]
    fn schema_required_fields_match_struct() {
        let schema: serde_json::Value = serde_json::from_str(SCHEMA).expect("schema json");
        assert_eq!(
            required(&schema),
            ["aspect", "summary", "version", "viewport", "visuals"]
        );
        assert_eq!(
            required(&schema["properties"]["summary"]),
            [
                "duration_ms",
                "error_count",
                "ok",
                "passed_scenes",
                "total_scenes",
                "warning_count"
            ]
        );
        assert_eq!(schema["properties"]["version"]["const"], 1);
        assert_eq!(
            schema["properties"]["aspect"]["enum"],
            serde_json::json!(["16:9", "9:16"])
        );
    }

    #[test]
    fn golden_keys_are_declared_in_schema() {
        let schema: serde_json::Value = serde_json::from_str(SCHEMA).expect("schema json");
        let golden: serde_json::Value =
            serde_json::from_str(super::tests::GOLDEN_FOR_SCHEMA).expect("golden json");
        let declared = schema["properties"].as_object().expect("properties");
        for key in golden.as_object().expect("object").keys() {
            assert!(
                declared.contains_key(key),
                "golden key {key} missing from schema"
            );
        }
    }
}
