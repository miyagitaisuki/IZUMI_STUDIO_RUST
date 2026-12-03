use std::fs;
use std::path::Path;

use izumi_gate::hash::strip_bom;
use izumi_gate::presets::default_overlay_set;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ts_rs::TS;

#[derive(Debug, Error)]
pub enum SchemaError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("TypeScript export error: {0}")]
    TsExport(#[from] ts_rs::ExportError),

    #[error("schema validation failed: {0}")]
    Validation(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "snake_case")]
pub enum VideoAspect {
    Landscape16x9,
    Portrait9x16,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, TS)]
#[serde(rename_all = "snake_case")]
pub enum BundleSceneKind {
    Vislib,
    CustomScene,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct DialogueCue {
    pub cue_index: u32,
    pub speaker: String,
    pub jp_ruby_text: String,
    pub vi_text: String,
    pub start_sec: f64,
    pub end_sec: f64,
    pub audio_file: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct SceneSpec {
    pub id: String,
    pub kind: BundleSceneKind,
    pub component: String,
    pub overlay: Option<String>,
    pub start_frame: u32,
    pub duration_frames: u32,
    #[serde(default)]
    pub cues: Vec<u32>,
    #[serde(default = "default_props_json")]
    pub props_json: String,
}

fn default_props_json() -> String {
    "{}".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize, TS)]
pub struct SceneBundle {
    pub lesson_code: String,
    pub series: String,
    pub aspect: VideoAspect,
    pub fps: u32,
    pub speech_speed: f64,
    pub total_frames: u32,
    pub script_sha256: String,
    pub cues: Vec<DialogueCue>,
    pub scenes: Vec<SceneSpec>,
}

impl SceneBundle {
    pub fn load_from_file(path: &Path) -> Result<Self, SchemaError> {
        let raw = fs::read_to_string(path)?;
        let bundle: Self = serde_json::from_str(strip_bom(&raw))?;
        bundle.validate()?;
        Ok(bundle)
    }

    pub fn validate(&self) -> Result<(), SchemaError> {
        if self.lesson_code.trim().is_empty() {
            return Err(SchemaError::Validation(
                "lesson_code must not be empty".to_string(),
            ));
        }
        if self.fps == 0 || self.fps > 120 {
            return Err(SchemaError::Validation(format!(
                "fps must be 1..=120, got {}",
                self.fps
            )));
        }
        if !self.speech_speed.is_finite() || !(0.5..=2.0).contains(&self.speech_speed) {
            return Err(SchemaError::Validation(format!(
                "speech_speed must be 0.5..=2.0, got {}",
                self.speech_speed
            )));
        }
        if self.total_frames == 0 {
            return Err(SchemaError::Validation(
                "total_frames must be > 0".to_string(),
            ));
        }
        if self.scenes.is_empty() {
            return Err(SchemaError::Validation(
                "scenes must not be empty".to_string(),
            ));
        }

        for cue in &self.cues {
            if !cue.start_sec.is_finite()
                || !cue.end_sec.is_finite()
                || cue.start_sec < 0.0
                || cue.end_sec < cue.start_sec
            {
                return Err(SchemaError::Validation(format!(
                    "cue {} has invalid time range ({}, {})",
                    cue.cue_index, cue.start_sec, cue.end_sec
                )));
            }
        }

        let cue_count = u32::try_from(self.cues.len()).unwrap_or(u32::MAX);
        let overlays = default_overlay_set();

        for scene in &self.scenes {
            if scene.id.trim().is_empty() || scene.component.trim().is_empty() {
                return Err(SchemaError::Validation(
                    "scene id and component must not be empty".to_string(),
                ));
            }
            if scene.duration_frames == 0 {
                return Err(SchemaError::Validation(format!(
                    "scene '{}' duration_frames must be > 0",
                    scene.id
                )));
            }
            if scene.start_frame.saturating_add(scene.duration_frames) > self.total_frames {
                return Err(SchemaError::Validation(format!(
                    "scene '{}' exceeds total_frames ({})",
                    scene.id, self.total_frames
                )));
            }
            if serde_json::from_str::<serde_json::Value>(&scene.props_json).is_err() {
                return Err(SchemaError::Validation(format!(
                    "scene '{}' has invalid props_json",
                    scene.id
                )));
            }
            if let Some(ref ov) = scene.overlay {
                if !overlays.contains(ov) {
                    return Err(SchemaError::Validation(format!(
                        "scene '{}' uses unknown overlay '{ov}'",
                        scene.id
                    )));
                }
            }
            for &cue_idx in &scene.cues {
                if cue_idx >= cue_count {
                    return Err(SchemaError::Validation(format!(
                        "scene '{}' references out-of-bounds cue {cue_idx} (len={cue_count})",
                        scene.id
                    )));
                }
            }
        }

        Ok(())
    }
}

pub fn export_typescript_types(out_dir: &Path) -> Result<(), SchemaError> {
    fs::create_dir_all(out_dir)?;
    SceneBundle::export_all_to(out_dir)?;
    Ok(())
}
