//! Kiểu có cấu trúc cho `manifest.json` do `lesson.ts preview --manifest <file>` ghi (Chặng 5.6).
//!
//! Cờ `--manifest` là opt-in: không có cờ thì `preview` không ghi gì thêm. Rust chỉ đọc file
//! và kiểm các khung ảnh có thật, không tự dựng ảnh.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Phiên bản schema manifest mà Rust hiểu.
pub const PREVIEW_MANIFEST_VERSION: u64 = 1;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum PreviewManifestError {
    #[error("không đọc được manifest: {0}")]
    Json(String),

    #[error("manifest version {0} không được hỗ trợ (cần {PREVIEW_MANIFEST_VERSION})")]
    UnsupportedVersion(u64),

    #[error("khung ảnh thiếu hoặc rỗng: {0}")]
    MissingFrame(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewFrame {
    pub path: String,
    pub start: f64,
    pub end: f64,
    pub cues: [u64; 2],
    pub template: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timestamp_sec: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewManifest {
    pub version: u64,
    pub frames: Vec<PreviewFrame>,
}

impl PreviewManifest {
    /// Đọc manifest và kiểm `version` trước khi trả về.
    pub fn parse(raw: &str) -> Result<Self, PreviewManifestError> {
        let value: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| PreviewManifestError::Json(e.to_string()))?;
        match value.get("version").and_then(serde_json::Value::as_u64) {
            Some(PREVIEW_MANIFEST_VERSION) => {}
            Some(other) => return Err(PreviewManifestError::UnsupportedVersion(other)),
            None => {
                return Err(PreviewManifestError::Json(
                    "thiếu trường version".to_string(),
                ))
            }
        }
        serde_json::from_value(value).map_err(|e| PreviewManifestError::Json(e.to_string()))
    }

    /// Kiểm mọi khung: file phải tồn tại và không rỗng. Đường dẫn tương đối tính từ `base`.
    /// Trả về số khung đã kiểm.
    pub fn verify_frames(&self, base: &Path) -> Result<usize, PreviewManifestError> {
        for frame in &self.frames {
            let path = resolve(base, &frame.path);
            let ok = std::fs::metadata(&path)
                .map(|meta| meta.is_file() && meta.len() > 0)
                .unwrap_or(false);
            if !ok {
                return Err(PreviewManifestError::MissingFrame(
                    path.display().to_string(),
                ));
            }
        }
        Ok(self.frames.len())
    }
}

fn resolve(base: &Path, path: &str) -> PathBuf {
    let candidate = PathBuf::from(path);
    if candidate.is_absolute() {
        candidate
    } else {
        base.join(candidate)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "izumi_preview_manifest_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        dir
    }

    fn manifest_json(version: &str, path: &str) -> String {
        format!(
            r#"{{"version": {version}, "frames": [
              {{"path": "{path}", "start": 0.0, "end": 3.5, "cues": [0, 2], "template": "vn"}}
            ]}}"#
        )
    }

    #[test]
    fn parses_v1_manifest() {
        let m = PreviewManifest::parse(&manifest_json("1", "01-vn-cue0.png")).expect("parse");
        assert_eq!(m.frames.len(), 1);
        assert_eq!(m.frames[0].cues, [0, 2]);
    }

    /// Hình dạng đúng như `lesson.ts preview --manifest` ghi (số nguyên cho start/end, cues là cặp số).
    #[test]
    fn parses_shape_written_by_lesson_ts() {
        let raw = r#"{"version": 1, "frames": [
          {"path": "01-title-cue0.png", "start": 0, "end": 6,
           "cues": [0, 0], "template": "title"},
          {"path": "02-grammar-cue1.png", "start": 6, "end": 12,
           "cues": [1, 1], "template": "grammar"}
        ]}"#;
        let m = PreviewManifest::parse(raw).expect("parse real shape");
        assert_eq!(m.frames.len(), 2);
        assert_eq!(m.frames[1].end, 12.0);
    }

    #[test]
    fn rejects_unknown_version_and_missing_version() {
        assert_eq!(
            PreviewManifest::parse(&manifest_json("2", "a.png")),
            Err(PreviewManifestError::UnsupportedVersion(2))
        );
        let raw = manifest_json("1", "a.png").replacen("\"version\": 1,", "", 1);
        assert!(matches!(
            PreviewManifest::parse(&raw),
            Err(PreviewManifestError::Json(_))
        ));
    }

    #[test]
    fn verifies_existing_non_empty_frames() {
        let dir = temp_dir("ok");
        std::fs::write(dir.join("01.png"), b"PNG").expect("write");
        let m = PreviewManifest::parse(&manifest_json("1", "01.png")).expect("parse");
        assert_eq!(m.verify_frames(&dir), Ok(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_or_empty_frame_fails() {
        let dir = temp_dir("bad");
        std::fs::write(dir.join("empty.png"), b"").expect("write");
        let missing = PreviewManifest::parse(&manifest_json("1", "gone.png")).expect("parse");
        assert!(matches!(
            missing.verify_frames(&dir),
            Err(PreviewManifestError::MissingFrame(_))
        ));
        let empty = PreviewManifest::parse(&manifest_json("1", "empty.png")).expect("parse");
        assert!(matches!(
            empty.verify_frames(&dir),
            Err(PreviewManifestError::MissingFrame(_))
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parses_optional_settled_frame_metadata_v1() {
        let raw = r#"{"version": 1, "frames": [
          {"path": "01-practice-cue4-q.jpg", "start": 10.0, "end": 25.0,
           "cues": [4, 6], "template": "practice",
           "scene_id": "scene-01-practice-cue4",
           "role": "practice_question", "timestamp_sec": 14.5}
        ]}"#;
        let m = PreviewManifest::parse(raw).expect("parse v1 with optional metadata");
        assert_eq!(m.frames.len(), 1);
        assert_eq!(
            m.frames[0].scene_id.as_deref(),
            Some("scene-01-practice-cue4")
        );
        assert_eq!(m.frames[0].role.as_deref(), Some("practice_question"));
        assert_eq!(m.frames[0].timestamp_sec, Some(14.5));
    }
}
