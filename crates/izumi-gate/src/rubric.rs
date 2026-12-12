//! Data-driven Style Profile Packs (`crates/izumi-gate/rubrics/*.toml`).
//!
//! Decouples quality evaluation rules from Rust code so aesthetic upgrades (e.g.
//! `japanese_lesson_v2`) or new video genres (`personal_memory_pet`, `experimental`)
//! require only a TOML profile file without recompiling `izumi-gate`.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value as JsonValue};
use toml_edit::{DocumentMut, Item, Table, Value as TomlValue};

const BUILTIN_JAPANESE_LESSON_V1: &str = include_str!("../rubrics/japanese_lesson_v1.toml");
const BUILTIN_PERSONAL_MEMORY_PET: &str = include_str!("../rubrics/personal_memory_pet.toml");
const BUILTIN_EXPERIMENTAL: &str = include_str!("../rubrics/experimental.toml");
const BUILTIN_CODE_REVIEW_V1: &str = include_str!("../rubrics/code_review_v1.toml");

/// Enforcement mode for a rubric profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RubricMode {
    /// Blocks pipeline/PR when total score or any pillar floor fails.
    Enforce,
    /// Reports scores and advice without blocking (technical gate still applies).
    Advisory,
}

/// Hard technical checks enforced before scoring.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TechnicalGateRules {
    #[serde(default)]
    pub require_zero_black_frames: bool,
    #[serde(default)]
    pub require_audio_qc: bool,
    #[serde(default)]
    pub require_furigana_check: bool,
    #[serde(default)]
    pub require_asset_contract_match: bool,
}

/// Multi-modal richness budget covering Blender 3D, AI images, illustrations, and audio/SFX.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaRichnessBudget {
    /// Minimum video duration (seconds) before long-form richness minimums apply.
    #[serde(default)]
    pub min_duration_secs_for_budget: u64,
    /// Minimum number of Blender 3D preset shots.
    #[serde(default)]
    pub min_blender_shots: usize,
    /// Minimum number of newly generated AI images (`imeji_v2`).
    #[serde(default)]
    pub min_ai_images: usize,
    /// Maximum fraction (`0.0..=1.0`) of repeated image references across scenes.
    #[serde(default = "default_max_reuse")]
    pub max_image_reuse_ratio: f64,
    /// Minimum fraction (`0.0..=1.0`) of scenes containing visual media (not text-only).
    #[serde(default)]
    pub min_illustrated_scene_ratio: f64,
    /// Minimum number of intentional SFX cues (`imeji_v2` audio / transitions).
    #[serde(default)]
    pub min_sfx_cues: usize,
    /// Whether an explicit BGM mood must be configured.
    #[serde(default)]
    pub require_bgm_mood: bool,
    /// Whether `project.yaml` may explicitly exempt a video from Blender minimum.
    #[serde(default = "default_true")]
    pub allow_exempt_override: bool,
}

const fn default_max_reuse() -> f64 {
    1.0
}

const fn default_true() -> bool {
    true
}

impl Default for MediaRichnessBudget {
    fn default() -> Self {
        Self {
            min_duration_secs_for_budget: 0,
            min_blender_shots: 0,
            min_ai_images: 0,
            max_image_reuse_ratio: 1.0,
            min_illustrated_scene_ratio: 0.0,
            min_sfx_cues: 0,
            require_bgm_mood: false,
            allow_exempt_override: true,
        }
    }
}

/// Weight and fail-floor (`min_score`) for a single scorecard pillar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PillarRule {
    pub weight: u32,
    pub min_score: u32,
}

/// Configuration forwarded to Tier-2 Blind Media/Code Critic.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CriticSettings {
    #[serde(default)]
    pub anchors_dir: String,
    #[serde(default)]
    pub penalize_irrelevant_assets: bool,
    #[serde(default)]
    pub penalize_style_clashing: bool,
    #[serde(default)]
    pub penalize_text_over_subject: bool,
}

/// Complete rubric profile loaded from TOML.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RubricProfile {
    pub name: String,
    pub version: String,
    pub mode: RubricMode,
    pub min_total_score: u32,
    #[serde(default)]
    pub technical_gate: TechnicalGateRules,
    #[serde(default)]
    pub media_richness_budget: MediaRichnessBudget,
    #[serde(default)]
    pub pillars: BTreeMap<String, PillarRule>,
    #[serde(default)]
    pub critic: CriticSettings,
}

/// Lists names of all built-in rubric profiles bundled with `izumi-gate`.
#[must_use]
pub const fn builtin_profile_names() -> &'static [&'static str] {
    &[
        "japanese_lesson_v1",
        "personal_memory_pet",
        "experimental",
        "code_review_v1",
    ]
}

fn is_valid_profile_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn validate_ratio(profile_name: &str, field: &str, val: f64) -> Result<(), String> {
    if !val.is_finite() || !(0.0..=1.0).contains(&val) {
        return Err(format!(
            "rubric '{profile_name}' {field} must be within 0.0..=1.0, got {val}"
        ));
    }
    Ok(())
}

/// Parses a [`RubricProfile`] from TOML text using `toml_edit`.
///
/// # Errors
///
/// Returns an error description if the TOML syntax, schema, ratio bounds, or pillar weights
/// are invalid.
pub fn parse_rubric_toml(src: &str) -> Result<RubricProfile, String> {
    let doc: DocumentMut = src
        .parse()
        .map_err(|e| format!("invalid rubric TOML: {e}"))?;
    let json_val = table_to_json(doc.as_table())?;
    let profile: RubricProfile =
        serde_json::from_value(json_val).map_err(|e| format!("invalid rubric schema: {e}"))?;

    if !is_valid_profile_name(&profile.name) {
        return Err(format!("invalid rubric name '{}'", profile.name));
    }
    if profile.version.trim().is_empty() {
        return Err(format!(
            "rubric '{}' version must not be empty",
            profile.name
        ));
    }
    if profile.min_total_score > 100 {
        return Err(format!(
            "rubric '{}' min_total_score ({}) must be <= 100",
            profile.name, profile.min_total_score
        ));
    }
    validate_ratio(
        &profile.name,
        "max_image_reuse_ratio",
        profile.media_richness_budget.max_image_reuse_ratio,
    )?;
    validate_ratio(
        &profile.name,
        "min_illustrated_scene_ratio",
        profile.media_richness_budget.min_illustrated_scene_ratio,
    )?;

    if profile.pillars.is_empty() {
        return Err(format!(
            "rubric '{}' must define at least one pillar summing to 100",
            profile.name
        ));
    }
    let weight_sum: u32 = profile
        .pillars
        .values()
        .try_fold(0u32, |acc, p| acc.checked_add(p.weight))
        .ok_or_else(|| format!("rubric '{}' pillar weights overflow u32", profile.name))?;
    if weight_sum != 100 {
        return Err(format!(
            "rubric '{}' pillar weights must sum to 100, got {weight_sum}",
            profile.name
        ));
    }
    for (pillar_name, rule) in &profile.pillars {
        if rule.min_score > rule.weight {
            return Err(format!(
                "rubric '{}' pillar '{pillar_name}' min_score ({}) exceeds weight ({})",
                profile.name, rule.min_score, rule.weight
            ));
        }
    }
    Ok(profile)
}

/// Loads a rubric profile by name: checks `rubrics_dir/<name>.toml` on disk first (allowing
/// zero-recompile aesthetic updates), then falls back to embedded built-in profiles.
///
/// # Errors
///
/// Returns an error if the profile name is invalid, unknown, mismatched, or has invalid TOML.
pub fn load_rubric(name: &str, rubrics_dir: Option<&Path>) -> Result<RubricProfile, String> {
    let clean = name.trim();
    if !is_valid_profile_name(clean) {
        return Err(format!("invalid rubric profile name: '{name}'"));
    }

    if let Some(dir) = rubrics_dir {
        let candidate = dir.join(format!("{clean}.toml"));
        if candidate.is_file() {
            let text = fs::read_to_string(&candidate)
                .map_err(|e| format!("failed to read {}: {e}", candidate.display()))?;
            let profile = parse_rubric_toml(&text)?;
            if profile.name != clean {
                return Err(format!(
                    "rubric file {} declares name '{}', expected '{clean}'",
                    candidate.display(),
                    profile.name
                ));
            }
            return Ok(profile);
        }
    }

    let builtin = match clean {
        "japanese_lesson_v1" => Some(BUILTIN_JAPANESE_LESSON_V1),
        "personal_memory_pet" => Some(BUILTIN_PERSONAL_MEMORY_PET),
        "experimental" => Some(BUILTIN_EXPERIMENTAL),
        "code_review_v1" => Some(BUILTIN_CODE_REVIEW_V1),
        _ => None,
    };
    match builtin {
        Some(raw) => parse_rubric_toml(raw),
        None => Err(format!(
            "unknown rubric profile '{clean}' (built-ins: {})",
            builtin_profile_names().join(", ")
        )),
    }
}

fn table_to_json(table: &Table) -> Result<JsonValue, String> {
    let mut map = Map::new();
    for (k, item) in table.iter() {
        map.insert(k.to_string(), item_to_json(item)?);
    }
    Ok(JsonValue::Object(map))
}

fn item_to_json(item: &Item) -> Result<JsonValue, String> {
    match item {
        Item::None => Ok(JsonValue::Null),
        Item::Value(v) => toml_val_to_json(v),
        Item::Table(t) => table_to_json(t),
        Item::ArrayOfTables(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for t in arr.iter() {
                out.push(table_to_json(t)?);
            }
            Ok(JsonValue::Array(out))
        }
    }
}

fn toml_val_to_json(val: &TomlValue) -> Result<JsonValue, String> {
    match val {
        TomlValue::String(s) => Ok(JsonValue::String(s.value().to_string())),
        TomlValue::Integer(i) => Ok(JsonValue::from(*i.value())),
        TomlValue::Float(f) => serde_json::Number::from_f64(*f.value())
            .map(JsonValue::Number)
            .ok_or_else(|| "non-finite float in rubric TOML".to_string()),
        TomlValue::Boolean(b) => Ok(JsonValue::Bool(*b.value())),
        TomlValue::Array(arr) => {
            let mut out = Vec::with_capacity(arr.len());
            for elem in arr.iter() {
                out.push(toml_val_to_json(elem)?);
            }
            Ok(JsonValue::Array(out))
        }
        TomlValue::InlineTable(it) => {
            let mut map = Map::new();
            for (k, v) in it.iter() {
                map.insert(k.to_string(), toml_val_to_json(v)?);
            }
            Ok(JsonValue::Object(map))
        }
        TomlValue::Datetime(dt) => Ok(JsonValue::String(dt.value().to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rubric không được trỏ vào thư mục anchor không tồn tại: khi đó Blind Critic
    /// chấm chay nhưng log vẫn báo như có anchor, làm điểm cùng một bài lệch tới 8 điểm
    /// giữa các lần chấm (79 ↔ 87) và không ai biết vì sao.
    #[test]
    fn builtin_profiles_do_not_point_at_missing_anchors() {
        let repo_root = Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(Path::parent)
            .expect("repo root");
        for name in builtin_profile_names() {
            let profile = load_rubric(name, None).expect("nạp profile dựng sẵn");
            let dir = profile.critic.anchors_dir.trim();
            if dir.is_empty() {
                continue;
            }
            assert!(
                repo_root.join(dir).is_dir(),
                "profile {name} trỏ anchors_dir không tồn tại: {dir}"
            );
        }
    }
}
