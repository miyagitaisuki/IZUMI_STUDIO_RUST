//! Luật lane `factory` của gate Coder: bài khai báo `lane: factory` trong `project.yaml` không được
//! dùng `L.custom_scene(...)` hay `custom_scenes/*.tsx` (`LANE_FACTORY`).
//!
//! Port `get_project_lane` (scripts/vislib/profiles.py) và phần lane trong `3_gate_coder.py`.
//! Chỉ dict có `lane` là chuỗi `factory` (sau strip và lower) mới là factory; còn lại là creative.

use std::fs;
use std::path::Path;

use serde_json::Value;
use walkdir::WalkDir;

use crate::coverage::scan_calls;
use crate::hash::strip_bom;

/// Một vi phạm lane: mã (`LANE_FACTORY` hoặc `LANE_UNREADABLE`), file liên quan và thông điệp.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaneViolation {
    pub code: &'static str,
    pub file: &'static str,
    pub message: String,
}

/// `true` nếu `project.yaml` khai báo lane `factory`. Lỗi đọc/parse trả về `Err` (Python sẽ crash, nên gate phải FAIL).
pub fn is_factory_lane(lesson_dir: &Path) -> Result<bool, String> {
    let path = lesson_dir.join("project.yaml");
    if !path.exists() {
        return Ok(false);
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("không đọc được project.yaml: {e}"))?;
    let value: Value = serde_saphyr::from_str(strip_bom(&raw))
        .map_err(|e| format!("project.yaml không hợp lệ: {e}"))?;
    Ok(value
        .as_object()
        .and_then(|map| map.get("lane"))
        .and_then(Value::as_str)
        .is_some_and(|lane| lane.trim().to_lowercase() == "factory"))
}

/// Có file `.tsx` nào trong `custom_scenes/` không (đệ quy, cùng phạm vi với kiểm TSX của coder).
fn has_custom_tsx(lesson_dir: &Path) -> bool {
    let dir = lesson_dir.join("custom_scenes");
    dir.is_dir()
        && WalkDir::new(&dir).into_iter().flatten().any(|e| {
            e.path().is_file() && e.path().extension().and_then(|x| x.to_str()) == Some("tsx")
        })
}

/// Vi phạm lane của bài. Chỉ có khi lane là `factory` (hoặc `project.yaml` không đọc được).
pub fn lane_violations(lesson_dir: &Path) -> Vec<LaneViolation> {
    let factory = match is_factory_lane(lesson_dir) {
        Ok(factory) => factory,
        Err(message) => {
            return vec![LaneViolation {
                code: "LANE_UNREADABLE",
                file: "project.yaml",
                message,
            }]
        }
    };
    if !factory {
        return Vec::new();
    }

    let mut out = Vec::new();
    if let Ok(source) = fs::read_to_string(lesson_dir.join("make_visuals.py")) {
        if scan_calls(strip_bom(&source)).custom_scene_calls > 0 {
            out.push(LaneViolation {
                code: "LANE_FACTORY",
                file: "make_visuals.py",
                message: "L.custom_scene(...) is forbidden when project.yaml sets lane='factory'"
                    .to_string(),
            });
        }
    }
    if has_custom_tsx(lesson_dir) {
        out.push(LaneViolation {
            code: "LANE_FACTORY",
            file: "custom_scenes",
            message: "custom_scenes/*.tsx is forbidden when project.yaml sets lane='factory'"
                .to_string(),
        });
    }
    out
}
