//! File kế hoạch cảnh (Mục 5.3 PR 2): nguồn sự thật duy nhất cho `lesson.ts` và `opencut_ptc.py`.
//!
//! - Rust ghi file (tạm rồi đổi tên, nên không bao giờ đọc được nửa file).
//! - Người đọc kiểm `schema_version`, cấu trúc cảnh và `renderer_fingerprint`; thiếu hoặc lệch thì lỗi ngay.
//! - `verify_plan_file` so khóa phiên bản đã ghi với khóa tính lại từ mã nguồn hiện tại (plan cũ bị từ chối).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use sha2::{Digest, Sha256};

use super::hash::CustomSources;
use super::plan::RenderPlan;

/// Phiên bản schema của file plan. Đổi cấu trúc thì tăng số này; người đọc từ chối số khác.
pub const PLAN_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum PlanFileError {
    #[error("không đọc được plan {}: {source}", path.display())]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },

    #[error("plan {} không hợp lệ: {message}", path.display())]
    Invalid { path: PathBuf, message: String },

    #[error("plan {} lệch renderer_fingerprint: file ghi {recorded}, mã nguồn hiện tại {current}; chạy lại `izumi scene-plan`", path.display())]
    FingerprintMismatch {
        path: PathBuf,
        recorded: String,
        current: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenePlanFile {
    pub schema_version: u32,
    pub renderer_fingerprint: String,
    pub aspect_ratio: String,
    pub fps: i64,
    pub total_frames: i64,
    pub hits: usize,
    pub misses: usize,
    pub scenes: Vec<ScenePlanEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScenePlanEntry {
    pub scene_index: usize,
    pub template: String,
    pub start_frame: i64,
    pub end_frame: i64,
    pub duration_frames: i64,
    pub scene_hash: String,
    pub cached: bool,
    pub clip_path: String,
    pub outfit_id: String,
    pub bg_id: String,
}

/// Biến `RenderPlan` thành file plan, đường dẫn clip nằm trong `cache_dir`.
pub fn build_plan_file(
    plan: &RenderPlan,
    cache_dir: &Path,
    renderer_fingerprint: &str,
) -> ScenePlanFile {
    let scenes = plan
        .scenes
        .iter()
        .map(|s| ScenePlanEntry {
            scene_index: s.scene_index,
            template: s.template.clone(),
            start_frame: s.start_frame,
            end_frame: s.end_frame,
            duration_frames: s.duration_frames,
            scene_hash: s.scene_hash.clone(),
            cached: s.cached,
            clip_path: cache_dir
                .join(format!("{}.mp4", s.scene_hash))
                .display()
                .to_string()
                .replace('\\', "/"),
            outfit_id: s.outfit_id.clone(),
            bg_id: s.bg_id.clone(),
        })
        .collect();
    ScenePlanFile {
        schema_version: PLAN_SCHEMA_VERSION,
        renderer_fingerprint: renderer_fingerprint.to_string(),
        aspect_ratio: plan.aspect_ratio.clone(),
        fps: plan.fps,
        total_frames: plan.total_frames,
        hits: plan.hits(),
        misses: plan.misses(),
        scenes,
    }
}

/// Ghi file plan: viết vào file tạm cạnh đích rồi đổi tên (đổi tên là bước nguyên tử trên cùng ổ đĩa).
pub fn write_plan_atomic(path: &Path, file: &ScenePlanFile) -> Result<(), PlanFileError> {
    let io_err = |source| PlanFileError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent).map_err(io_err)?;
    }
    let text = serde_json::to_string_pretty(file).expect("plan luôn serialize được") + "\n";
    let tmp = path.with_extension(format!("json.{}.tmp", std::process::id()));
    if let Err(source) = fs::write(&tmp, text).and_then(|_| fs::rename(&tmp, path)) {
        let _ = fs::remove_file(&tmp);
        return Err(io_err(source));
    }
    Ok(())
}

/// Đọc và kiểm file plan. Mọi lỗi cấu trúc đều dừng ở đây, không để người đọc đoán.
pub fn read_plan_file(path: &Path) -> Result<ScenePlanFile, PlanFileError> {
    let text = fs::read_to_string(path).map_err(|source| PlanFileError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    let invalid = |message: String| PlanFileError::Invalid {
        path: path.to_path_buf(),
        message,
    };
    let value: Value = serde_json::from_str(&text).map_err(|e| invalid(format!("JSON: {e}")))?;
    let version = value.get("schema_version").and_then(Value::as_u64);
    match version {
        Some(v) if v == u64::from(PLAN_SCHEMA_VERSION) => {}
        Some(v) => {
            return Err(invalid(format!(
                "schema_version {v}, cần {PLAN_SCHEMA_VERSION}"
            )))
        }
        None => return Err(invalid("thiếu schema_version".to_string())),
    }
    let file: ScenePlanFile =
        serde_json::from_value(value).map_err(|e| invalid(format!("cấu trúc: {e}")))?;
    validate_structure(&file).map_err(invalid)?;
    Ok(file)
}

fn validate_structure(file: &ScenePlanFile) -> Result<(), String> {
    let fp = &file.renderer_fingerprint;
    if !(fp.starts_with("src-") && fp.len() == 28 && fp[4..].bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return Err(format!("renderer_fingerprint sai định dạng: {fp:?}"));
    }
    if file.fps <= 0 || file.total_frames < 0 {
        return Err(format!(
            "fps {} hoặc total_frames {} không hợp lệ",
            file.fps, file.total_frames
        ));
    }
    if file.hits + file.misses != file.scenes.len() {
        return Err("hits + misses khác số cảnh".to_string());
    }
    let mut expected_start = 0;
    for (i, s) in file.scenes.iter().enumerate() {
        if s.scene_index != i {
            return Err(format!("scene_index {} ở vị trí {i}", s.scene_index));
        }
        if s.start_frame != expected_start || s.end_frame < s.start_frame {
            return Err(format!(
                "cảnh {i}: khoảng frame [{}, {}] không liền mạch",
                s.start_frame, s.end_frame
            ));
        }
        if s.duration_frames != s.end_frame - s.start_frame + 1 {
            return Err(format!("cảnh {i}: duration_frames sai"));
        }
        if !s.clip_path.ends_with(&format!("{}.mp4", s.scene_hash)) {
            return Err(format!("cảnh {i}: clip_path không khớp scene_hash"));
        }
        expected_start = s.end_frame + 1;
    }
    if let Some(last) = file.scenes.last() {
        if last.end_frame + 1 != file.total_frames {
            return Err("cảnh cuối không phủ hết total_frames".to_string());
        }
    }
    Ok(())
}

/// Kiểm file plan với mã nguồn hiện tại: `renderer_fingerprint` phải bằng khóa tính lại.
pub fn verify_plan_file(
    path: &Path,
    current_fingerprint: &str,
) -> Result<ScenePlanFile, PlanFileError> {
    let file = read_plan_file(path)?;
    if file.renderer_fingerprint != current_fingerprint {
        return Err(PlanFileError::FingerprintMismatch {
            path: path.to_path_buf(),
            recorded: file.renderer_fingerprint.clone(),
            current: current_fingerprint.to_string(),
        });
    }
    Ok(file)
}

/// SHA-256 của nội dung file (byte thô, như `hashlib.sha256(path.read_bytes())`).
fn file_sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

/// Nguồn mã của cảnh `custom_scene`: `custom-kit.ts` dùng chung và TSX của bài (`_custom_scene_source_hashes`).
/// `opencut_dir` là `apps/opencut`; `lesson_dir` là thư mục bài chứa `custom_scenes/`.
pub fn custom_sources_for(
    scene: &Map<String, Value>,
    opencut_dir: &Path,
    lesson_dir: &Path,
) -> Option<CustomSources> {
    let is_custom = scene.get("kind").and_then(Value::as_str) == Some("custom_scene")
        || scene.get("template").and_then(Value::as_str) == Some("custom_scene");
    if !is_custom {
        return None;
    }
    let kit = opencut_dir.join("apps/intro/src/lesson/custom-kit.ts");
    let kit_sha256 = fs::read(&kit).ok().map(|bytes| file_sha256(&bytes));
    let tsx_sha256 = scene
        .get("custom_component")
        .and_then(Value::as_str)
        .filter(|c| !c.is_empty())
        .and_then(|comp| {
            let mut candidates = vec![lesson_dir.join("custom_scenes").join(format!("{comp}.tsx"))];
            if let Some(id) = scene
                .get("lesson_id")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
            {
                candidates.push(
                    opencut_dir
                        .join("lessons")
                        .join(id)
                        .join("custom_scenes")
                        .join(format!("{comp}.tsx")),
                );
            }
            candidates
                .into_iter()
                .find(|p| p.is_file())
                .and_then(|p| fs::read(p).ok())
                .map(|bytes| file_sha256(&bytes))
        });
    Some(CustomSources {
        kit_sha256,
        tsx_sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scene_cache::plan::{PlannedScene, RenderPlan};

    fn sample_plan() -> RenderPlan {
        let scene = |i: usize, start: i64, end: i64, hash: &str, cached: bool| PlannedScene {
            scene_index: i,
            template: "title".into(),
            start_frame: start,
            end_frame: end,
            duration_frames: end - start + 1,
            scene_hash: hash.into(),
            cached,
            outfit_id: String::new(),
            bg_id: String::new(),
        };
        RenderPlan {
            aspect_ratio: "16:9".into(),
            fps: 30,
            total_frames: 90,
            scenes: vec![scene(0, 0, 44, "aa", true), scene(1, 45, 89, "bb", false)],
        }
    }

    fn fp() -> &'static str {
        "src-0123456789abcdef01234567"
    }

    #[test]
    fn write_then_read_round_trips_and_leaves_no_temp_file() {
        let dir = std::env::temp_dir().join(format!("izumi-plan-rt-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("lesson.scene-plan.json");
        let file = build_plan_file(&sample_plan(), &dir.join("scenes"), fp());
        write_plan_atomic(&path, &file).unwrap();
        assert_eq!(read_plan_file(&path).unwrap(), file);
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|e| e.file_name())
            .collect();
        assert_eq!(leftovers.len(), 1, "không còn file tạm: {leftovers:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_wrong_schema_bad_gap_and_stale_fingerprint() {
        let dir = std::env::temp_dir().join(format!("izumi-plan-bad-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let good = build_plan_file(&sample_plan(), &dir.join("scenes"), fp());

        let mut wrong_version = good.clone();
        wrong_version.schema_version = 2;
        let p = dir.join("v2.json");
        fs::write(&p, serde_json::to_string(&wrong_version).unwrap()).unwrap();
        assert!(matches!(
            read_plan_file(&p),
            Err(PlanFileError::Invalid { .. })
        ));

        let mut gap = good.clone();
        gap.scenes[1].start_frame = 46;
        gap.scenes[1].duration_frames = 44;
        let p = dir.join("gap.json");
        fs::write(&p, serde_json::to_string(&gap).unwrap()).unwrap();
        assert!(matches!(
            read_plan_file(&p),
            Err(PlanFileError::Invalid { .. })
        ));

        let p = dir.join("good.json");
        write_plan_atomic(&p, &good).unwrap();
        assert!(matches!(
            verify_plan_file(&p, "src-ffffffffffffffffffffffff"),
            Err(PlanFileError::FingerprintMismatch { .. })
        ));
        assert!(verify_plan_file(&p, fp()).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }
}
