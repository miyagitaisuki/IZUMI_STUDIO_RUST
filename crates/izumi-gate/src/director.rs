use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

use serde::Deserialize;

use crate::hash::strip_bom;
use crate::report::{GateMetrics, GateReport, GateViolation};
use crate::storyboard::{
    load_accent_names, looks_like_storyboard, validate_storyboard_text_with_defaults,
    ProjectDefaults,
};

#[derive(Debug, Deserialize)]
struct ProjectResolution {
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Debug, Deserialize)]
struct ProjectYaml {
    series: Option<String>,
    aivis_speed: Option<f64>,
    speed_scale: Option<f64>,
    level: Option<String>,
    profile: Option<String>,
    aspect: Option<String>,
    resolution: Option<ProjectResolution>,
}

#[derive(Debug, Deserialize)]
pub struct ShortSpec {
    pub start: (usize, usize),
    pub grammar: CueRef,
    #[serde(default)]
    pub examples: Vec<CueRef>,
}

#[derive(Debug, Deserialize)]
pub struct CueRef {
    pub cue: usize,
}

#[derive(Debug, Deserialize)]
struct DirectorScene {
    lane: Option<String>,
    #[serde(default)]
    cues: Vec<usize>,
}

#[derive(Debug, Deserialize)]
struct DirectorPlan {
    lane: Option<String>,
    #[serde(default)]
    total_cues: Option<usize>,
    #[serde(default)]
    scenes: Vec<DirectorScene>,
    #[serde(default)]
    shorts: Vec<ShortSpec>,
}

fn infer_aspect_from_resolution(res: &ProjectResolution) -> Option<String> {
    let (w, h) = (res.width?, res.height?);
    if w == 0 || h == 0 {
        return None;
    }
    if w < h {
        Some("9:16".to_string())
    } else {
        Some("16:9".to_string())
    }
}

pub fn validate_short_order(short: &ShortSpec, index: usize, file: &str) -> Vec<GateViolation> {
    let mut violations = Vec::new();
    let (a, b) = short.start;
    if a > b || b >= short.grammar.cue {
        violations.push(GateViolation::error(
            "DIR_CUE_ORDER",
            Some(file.to_string()),
            None,
            None,
            format!(
                "short[{index}] start=({a}, {b}) violates a <= b < grammar.cue ({})",
                short.grammar.cue
            ),
            Some("Ensure short start tuple ends strictly before grammar.cue"),
        ));
    }

    let mut prev = short.grammar.cue;
    for (ex_idx, ex) in short.examples.iter().enumerate() {
        if ex.cue <= prev {
            violations.push(GateViolation::error(
                "DIR_CUE_ORDER",
                Some(file.to_string()),
                None,
                None,
                format!(
                    "short[{index}].examples[{ex_idx}].cue ({}) must be > previous ({prev})",
                    ex.cue
                ),
                Some("Order example cues strictly ascending after grammar.cue"),
            ));
        }
        prev = ex.cue;
    }

    violations
}

fn check_project_yaml(
    lesson_dir: &Path,
    violations: &mut Vec<GateViolation>,
) -> Option<ProjectDefaults> {
    let yaml_path = lesson_dir.join("project.yaml");
    if !yaml_path.is_file() {
        return None;
    }

    let Ok(raw) = fs::read_to_string(&yaml_path) else {
        violations.push(GateViolation::warning(
            "DIR_PROJECT_YAML_UNREADABLE",
            Some("project.yaml".to_string()),
            None,
            None,
            "Could not read project.yaml",
            None,
        ));
        return None;
    };

    let parsed: ProjectYaml = match serde_saphyr::from_str(strip_bom(&raw)) {
        Ok(val) => val,
        Err(err) => {
            violations.push(GateViolation::error(
                "DIR_PROJECT_YAML_SCHEMA",
                Some("project.yaml".to_string()),
                None,
                None,
                format!("Invalid project.yaml schema: {err}"),
                None,
            ));
            return None;
        }
    };

    let speed = parsed.aivis_speed.or(parsed.speed_scale);
    if let (Some(series), Some(spd)) = (parsed.series.as_deref(), speed) {
        let lower = series.to_lowercase();
        let expected = if lower.contains("minna") { 1.0 } else { 1.02 };
        if (spd - expected).abs() > 0.005 {
            violations.push(GateViolation::warning(
                "DIR_SPEED_MISMATCH",
                Some("project.yaml".to_string()),
                None,
                None,
                format!("Speech speed {spd} differs from series standard {expected}"),
                Some("Use 1.02 for TRY! N2 / Business Japanese, 1.0 for Minna no Nihongo"),
            ));
        }
    }

    let aspect = parsed.aspect.or_else(|| {
        parsed
            .resolution
            .as_ref()
            .and_then(infer_aspect_from_resolution)
    });

    Some(ProjectDefaults {
        level: parsed.level,
        profile: parsed.profile,
        aspect,
    })
}

fn load_director_plan(lesson_dir: &Path) -> Result<(String, DirectorPlan), GateViolation> {
    let json_path = lesson_dir.join("director_plan.json");
    if json_path.is_file() {
        let raw = fs::read_to_string(&json_path).map_err(|err| {
            GateViolation::error(
                "DIR_PLAN_READ",
                Some("director_plan.json".to_string()),
                None,
                None,
                format!("Failed to read director_plan.json: {err}"),
                None,
            )
        })?;
        let plan = serde_json::from_str::<DirectorPlan>(strip_bom(&raw)).map_err(|err| {
            GateViolation::error(
                "DIR_PLAN_SCHEMA",
                Some("director_plan.json".to_string()),
                None,
                None,
                format!("Invalid director_plan.json schema: {err}"),
                None,
            )
        })?;
        return Ok(("director_plan.json".to_string(), plan));
    }

    let yaml_path = lesson_dir.join("director_plan.yaml");
    if yaml_path.is_file() {
        let raw = fs::read_to_string(&yaml_path).map_err(|err| {
            GateViolation::error(
                "DIR_PLAN_READ",
                Some("director_plan.yaml".to_string()),
                None,
                None,
                format!("Failed to read director_plan.yaml: {err}"),
                None,
            )
        })?;
        let plan = serde_saphyr::from_str::<DirectorPlan>(strip_bom(&raw)).map_err(|err| {
            GateViolation::error(
                "DIR_PLAN_SCHEMA",
                Some("director_plan.yaml".to_string()),
                None,
                None,
                format!("Invalid director_plan.yaml schema: {err}"),
                None,
            )
        })?;
        return Ok(("director_plan.yaml".to_string(), plan));
    }

    let storyboard_path = lesson_dir.join("storyboard.json");
    if storyboard_path.is_file() {
        let raw = fs::read_to_string(&storyboard_path).map_err(|err| {
            GateViolation::error(
                "DIR_PLAN_READ",
                Some("storyboard.json".to_string()),
                None,
                None,
                format!("Failed to read storyboard.json: {err}"),
                None,
            )
        })?;
        let plan = serde_json::from_str::<DirectorPlan>(strip_bom(&raw)).map_err(|err| {
            GateViolation::error(
                "DIR_PLAN_SCHEMA",
                Some("storyboard.json".to_string()),
                None,
                None,
                format!("Invalid storyboard.json schema: {err}"),
                None,
            )
        })?;
        return Ok(("storyboard.json".to_string(), plan));
    }

    Err(GateViolation::error(
        "DIR_PLAN_MISSING",
        None,
        None,
        None,
        "Missing director_plan.json, director_plan.yaml, or storyboard.json in lesson directory",
        Some("Generate director plan or storyboard.json before running Gate 2"),
    ))
}

/// Đọc `storyboard.json` nếu nó có dạng schema Python.
/// Trả về `Some(raw)` khi phải áp luật `storyboard` (xem `storyboard.rs`). Luật này chạy bất kể
/// có `director_plan.*` đi kèm hay không: sự có mặt của một file khác không được làm gate lỏng đi.
fn storyboard_schema_text(lesson_dir: &Path) -> Option<String> {
    let raw = fs::read_to_string(lesson_dir.join("storyboard.json")).ok()?;
    let value = serde_json::from_str::<serde_json::Value>(strip_bom(&raw)).ok()?;
    looks_like_storyboard(&value).then_some(raw)
}

pub fn run_director_gate(lesson_dir: &Path, strict: bool) -> GateReport {
    let started = Instant::now();
    let mut violations = Vec::new();
    let mut metrics = GateMetrics::default();

    let project_defaults = check_project_yaml(lesson_dir, &mut violations);

    let has_plan_file = lesson_dir.join("director_plan.json").is_file()
        || lesson_dir.join("director_plan.yaml").is_file();
    let mut storyboard_checked = false;
    if let Some(raw) = storyboard_schema_text(lesson_dir) {
        let accents = load_accent_names(lesson_dir);
        let (scene_count, found) = validate_storyboard_text_with_defaults(
            &raw,
            accents.as_ref(),
            project_defaults.as_ref(),
        );
        metrics.total_scenes = scene_count;
        violations.extend(found);
        storyboard_checked = true;
    }
    // Chỉ khi không có file kế hoạch riêng thì storyboard là nguồn duy nhất; ngược lại luật kế hoạch
    // (lane, phủ cue, thứ tự short) chạy thêm và vi phạm của hai bộ luật được cộng lại.
    if storyboard_checked && !has_plan_file {
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        return GateReport::build(
            "director",
            lesson_dir.display().to_string(),
            strict,
            duration_ms,
            metrics,
            violations,
        );
    }

    match load_director_plan(lesson_dir) {
        Ok((file_name, plan)) => {
            metrics.total_scenes = plan.scenes.len();

            if let Some(ref lane) = plan.lane {
                if lane != "creative" {
                    violations.push(GateViolation::error(
                        "DIR_INVALID_LANE",
                        Some(file_name.clone()), // CLONE_REASON: GateViolation sở hữu tên file; file_name còn dùng cho các vi phạm sau
                        None,
                        None,
                        format!("Plan lane must be 'creative', found '{lane}'"),
                        Some("Set lane: creative for all automated Director sessions"),
                    ));
                }
            }

            let mut covered_cues = HashSet::new();
            for (idx, scene) in plan.scenes.iter().enumerate() {
                if let Some(ref lane) = scene.lane {
                    if lane != "creative" {
                        violations.push(GateViolation::error(
                            "DIR_INVALID_LANE",
                            Some(file_name.clone()), // CLONE_REASON: GateViolation sở hữu tên file; file_name còn dùng cho các vi phạm sau
                            None,
                            None,
                            format!("Scene[{idx}] lane must be 'creative', found '{lane}'"),
                            Some("Set lane: creative"),
                        ));
                    }
                }
                for &cue in &scene.cues {
                    covered_cues.insert(cue);
                }
            }

            if let Some(total) = plan.total_cues {
                for cue_idx in 0..total {
                    if !covered_cues.contains(&cue_idx) {
                        violations.push(GateViolation::error(
                            "DIR_CUE_COVERAGE",
                            Some(file_name.clone()), // CLONE_REASON: GateViolation sở hữu tên file; file_name còn dùng cho các vi phạm sau
                            None,
                            None,
                            format!("Cue {cue_idx} is not covered by any scene"),
                            Some("Map every script cue into at least one scene"),
                        ));
                    }
                }
            }

            for (idx, short) in plan.shorts.iter().enumerate() {
                violations.extend(validate_short_order(short, idx, &file_name));
            }
        }
        Err(violation) => violations.push(violation),
    }

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    GateReport::build(
        "director",
        lesson_dir.display().to_string(),
        strict,
        duration_ms,
        metrics,
        violations,
    )
}
