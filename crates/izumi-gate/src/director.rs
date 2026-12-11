use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::time::Instant;

use serde::Deserialize;

use crate::asset_extract::{normalize_illustration_id, normalize_sfx_id};
use crate::hash::strip_bom;
use crate::lane::is_factory_lane;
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

const CONTRACT_IMAGE_EXTS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// Lấy định danh từ một phần tử `asset_contract`: chấp nhận chuỗi phẳng (contract kiểu cũ) và
/// object (`{ "id" | "name" | "component" | "shot": ... }`, contract kiểu TRY! N2 1-8).
fn contract_entry_id(item: &serde_json::Value) -> Option<&str> {
    if let Some(raw) = item.as_str() {
        return Some(raw);
    }
    ["id", "name", "component", "shot"]
        .iter()
        .find_map(|key| item.get(*key).and_then(serde_json::Value::as_str))
}

fn contract_image_on_disk(dir: &Path, name: &str) -> bool {
    CONTRACT_IMAGE_EXTS
        .iter()
        .any(|ext| dir.join(format!("{name}.{ext}")).is_file())
}

/// Định danh illustration hợp lệ phải là tên phẳng (không `..`, không phân cách thư mục) và tồn tại
/// thật dưới `custom_scenes/<name>.tsx` hoặc `illustrations/<name>.<ext>`.
fn illustration_target_exists(lesson_dir: &Path, name: &str) -> bool {
    if name.is_empty()
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
        || name.contains('{')
        || name.contains('}')
    {
        return false;
    }
    lesson_dir
        .join("custom_scenes")
        .join(format!("{name}.tsx"))
        .is_file()
        || contract_image_on_disk(&lesson_dir.join("illustrations"), name)
}

/// Tập component thực sự được dùng: `scenes[].main_component|custom_component|component` (bỏ qua
/// tên template như `custom_scene`) cộng với `component = "..."` khai báo trong `visuals.toml`.
/// Lesson thật dùng `main_component` cho template và đặt tên component ở `visuals.toml`, nên phải
/// gộp cả hai nguồn thì mới không báo oan.
fn referenced_components(lesson_dir: &Path, storyboard: &serde_json::Value) -> HashSet<String> {
    let mut set = HashSet::new();
    if let Some(scenes) = storyboard
        .get("scenes")
        .and_then(serde_json::Value::as_array)
    {
        for scene in scenes {
            for key in ["main_component", "custom_component", "component"] {
                if let Some(raw) = scene.get(key).and_then(serde_json::Value::as_str) {
                    let norm = normalize_illustration_id(raw);
                    if !norm.is_empty() {
                        set.insert(norm);
                    }
                }
            }
        }
    }
    let path = lesson_dir.join("visuals.toml");
    if let Ok(raw) = fs::read_to_string(&path) {
        if let Ok(doc) = strip_bom(&raw).parse::<toml_edit::DocumentMut>() {
            if let Some(toml_edit::Item::ArrayOfTables(scenes)) = doc.get("scene") {
                for tbl in scenes.iter() {
                    if let Some(comp) = tbl.get("component").and_then(toml_edit::Item::as_str) {
                        let norm = normalize_illustration_id(comp);
                        if !norm.is_empty() {
                            set.insert(norm);
                        }
                    }
                }
            }
        }
    }
    set
}

/// Chặn sớm lỗi lệch `asset_contract` ngay tại Gate 2 (Director), thay vì build + render xong mới
/// vỡ `gate score` 0/100:
/// - `illustrations`: định danh phải hợp lệ và trỏ tới file/component có thật, đồng thời phải được
///   ít nhất một cảnh dùng (`scenes[].main_component`/`custom_component` hoặc `visuals.toml`).
/// - `sfx_cues` phải nhất quán hai chiều với `scenes[].sfx_prompts`.
///
/// Chỉ chạy ở enforce mode: storyboard có `asset_contract` dạng object, không phải lane factory
/// (lane factory cấm custom_scene nên có bộ luật riêng ở Gate 3).
fn check_asset_contract_consistency(lesson_dir: &Path) -> Vec<GateViolation> {
    const FILE: &str = "storyboard.json";
    const FIX_ILLUS: &str = "Sửa asset_contract.illustrations thành tên component/file có thật, \
                            ví dụ `TyphoonPatternMap` cho custom_scenes/TyphoonPatternMap.tsx";
    const FIX_SFX: &str = "Chép nguyên văn prompt SFX trong scenes[].sfx_prompts vào \
                           asset_contract.sfx_cues (không dùng mã rút gọn như sfx_01_...)";

    let mut violations = Vec::new();
    let path = lesson_dir.join(FILE);
    let Ok(raw) = fs::read_to_string(&path) else {
        return violations;
    };
    let Ok(storyboard) = serde_json::from_str::<serde_json::Value>(strip_bom(&raw)) else {
        return violations;
    };
    let Some(contract) = storyboard
        .get("asset_contract")
        .and_then(serde_json::Value::as_object)
    else {
        return violations;
    };
    if is_factory_lane(lesson_dir).unwrap_or(false) {
        return violations;
    }

    let mut declared_illustrations: Vec<(usize, String)> = Vec::new();
    if let Some(arr) = contract
        .get("illustrations")
        .and_then(serde_json::Value::as_array)
    {
        for (idx, item) in arr.iter().enumerate() {
            let Some(raw_id) = contract_entry_id(item) else {
                violations.push(GateViolation::error(
                    "DIR_ASSET_CONTRACT_INVALID",
                    Some(FILE.to_string()),
                    None,
                    None,
                    format!(
                        "asset_contract.illustrations[{idx}] không có định danh chuỗi \
                         (hợp lệ: chuỗi phẳng hoặc object có `id`/`name`/`component`)"
                    ),
                    Some(FIX_ILLUS),
                ));
                continue;
            };
            let norm = normalize_illustration_id(raw_id);
            let name = norm
                .strip_prefix("illustrations/")
                .unwrap_or(norm.as_str())
                .to_string();
            if !illustration_target_exists(lesson_dir, &name) {
                violations.push(GateViolation::error(
                    "DIR_ASSET_CONTRACT_INVALID",
                    Some(FILE.to_string()),
                    None,
                    None,
                    format!(
                        "asset_contract.illustrations[{idx}] = '{raw_id}' không trỏ tới tài sản có \
                         thật (thiếu custom_scenes/{name}.tsx và illustrations/{name}.png|jpg|webp)"
                    ),
                    Some(FIX_ILLUS),
                ));
                continue;
            }
            declared_illustrations.push((idx, norm));
        }
    }

    if !declared_illustrations.is_empty() {
        let referenced = referenced_components(lesson_dir, &storyboard);
        for (idx, norm) in declared_illustrations {
            if !referenced.contains(&norm) {
                let name = norm.strip_prefix("illustrations/").unwrap_or(&norm);
                violations.push(GateViolation::error(
                    "DIR_ASSET_CONTRACT_MISMATCH",
                    Some(FILE.to_string()),
                    None,
                    None,
                    format!(
                        "asset_contract.illustrations[{idx}] = '{name}' nhưng không cảnh nào dùng \
                         (scenes[].main_component hoặc component trong visuals.toml)"
                    ),
                    Some(
                        "Gắn component vào cảnh dùng nó, hoặc bỏ khai báo thừa khỏi asset_contract",
                    ),
                ));
            }
        }
    }

    let mut scene_sfx: HashSet<String> = HashSet::new();
    if let Some(scenes) = storyboard
        .get("scenes")
        .and_then(serde_json::Value::as_array)
    {
        for scene in scenes {
            if let Some(arr) = scene
                .get("sfx_prompts")
                .and_then(serde_json::Value::as_array)
            {
                for item in arr.iter().filter_map(serde_json::Value::as_str) {
                    let norm = normalize_sfx_id(item);
                    if !norm.is_empty() {
                        scene_sfx.insert(norm);
                    }
                }
            }
        }
    }
    let mut declared_sfx: HashSet<String> = HashSet::new();
    if let Some(arr) = contract
        .get("sfx_cues")
        .and_then(serde_json::Value::as_array)
    {
        for item in arr.iter() {
            let Some(raw_id) = contract_entry_id(item) else {
                continue;
            };
            let norm = normalize_sfx_id(raw_id);
            if !norm.is_empty() {
                declared_sfx.insert(norm);
            }
        }
    }

    if declared_sfx.is_empty() && !scene_sfx.is_empty() {
        violations.push(GateViolation::error(
            "DIR_ASSET_CONTRACT_MISMATCH",
            Some(FILE.to_string()),
            None,
            None,
            format!(
                "scenes[].sfx_prompts có {} cue nhưng asset_contract.sfx_cues rỗng",
                scene_sfx.len()
            ),
            Some(FIX_SFX),
        ));
    } else {
        for cue in &declared_sfx {
            if !scene_sfx.contains(cue) {
                let name = cue.strip_prefix("sfx/").unwrap_or(cue);
                violations.push(GateViolation::error(
                    "DIR_ASSET_CONTRACT_MISMATCH",
                    Some(FILE.to_string()),
                    None,
                    None,
                    format!(
                        "asset_contract.sfx_cues khai báo '{name}' nhưng không cảnh nào dùng cue này \
                         trong scenes[].sfx_prompts"
                    ),
                    Some(FIX_SFX),
                ));
            }
        }
        for cue in &scene_sfx {
            if !declared_sfx.contains(cue) {
                let name = cue.strip_prefix("sfx/").unwrap_or(cue);
                violations.push(GateViolation::error(
                    "DIR_ASSET_CONTRACT_MISMATCH",
                    Some(FILE.to_string()),
                    None,
                    None,
                    format!(
                        "cảnh dùng SFX '{name}' nhưng không khai báo trong asset_contract.sfx_cues"
                    ),
                    Some(FIX_SFX),
                ));
            }
        }
    }

    violations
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
        // Chặn sớm lệch asset_contract ngay tại Gate 2 (thay vì build/render xong mới vỡ gate score).
        violations.extend(check_asset_contract_consistency(lesson_dir));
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
