use std::collections::HashSet;
use std::fs;
use std::path::{Component, Path};
use std::time::Instant;

use serde::Deserialize;
use walkdir::WalkDir;

use crate::approval::{approval_violation, APPROVAL_FILE};
use crate::asset_extract::{
    detect_lesson_asset_mode, extract_lesson_assets, LessonAssetMode, DEFAULT_MIN_IMAGE_HEIGHT,
    DEFAULT_MIN_IMAGE_WIDTH,
};
use crate::hash::{sha256_normalized, strip_bom};
use crate::lane::{is_factory_lane, lane_violations};
use crate::presets::load_overlay_presets;
use crate::report::{GateMetrics, GateReport, GateViolation, Severity};
use crate::scorecard::check_asset_contract;
use crate::tsc::custom_scenes_tsc_error;
use crate::tsx_approval::{tsx_approval_violation, TSX_APPROVAL_FILE};
use crate::tsx_ast::{check_tsx_gate_extras, check_tsx_source};

#[derive(Debug, Deserialize)]
struct SceneManifest {
    expected_script_hash: Option<String>,
    script_file: Option<String>,
    #[serde(default)]
    scenes: Vec<ManifestScene>,
}

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum SceneKind {
    Vislib,
    CustomScene,
}

#[derive(Debug, Deserialize)]
struct ManifestScene {
    kind: SceneKind,
    overlay: Option<String>,
}

fn is_safe_relative_path(rel: &str) -> bool {
    let path = Path::new(rel);
    if path.is_absolute() {
        return false;
    }
    !path.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    })
}

fn inspect_manifest_or_toml(
    lesson_dir: &Path,
    allowed_overlays: &HashSet<String>,
    metrics: &mut GateMetrics,
    violations: &mut Vec<GateViolation>,
) {
    let json_path = lesson_dir.join("scenes.json");
    if json_path.is_file() {
        let Ok(raw) = fs::read_to_string(&json_path) else {
            violations.push(GateViolation::error(
                "CODER_MANIFEST_READ",
                Some("scenes.json".to_string()),
                None,
                None,
                "Failed to read scenes.json",
                None,
            ));
            return;
        };

        let manifest: SceneManifest = match serde_json::from_str(strip_bom(&raw)) {
            Ok(val) => val,
            Err(err) => {
                violations.push(GateViolation::error(
                    "CODER_MANIFEST_SCHEMA",
                    Some("scenes.json".to_string()),
                    None,
                    None,
                    format!("Invalid scenes.json schema: {err}"),
                    None,
                ));
                return;
            }
        };

        for scene in &manifest.scenes {
            match scene.kind {
                SceneKind::CustomScene => metrics.custom_scenes += 1,
                SceneKind::Vislib => metrics.vislib_scenes += 1,
            }
            if let Some(ref ov) = scene.overlay {
                if !allowed_overlays.contains(ov) {
                    violations.push(GateViolation::error(
                        "CODER_INVALID_OVERLAY",
                        Some("scenes.json".to_string()),
                        None,
                        None,
                        format!("Unknown presets.OVERLAY constant '{ov}'"),
                        Some("Use one of the 17 allowlisted presets.OVERLAY constants"),
                    ));
                }
            }
        }
        metrics.total_scenes = manifest.scenes.len();

        if let (Some(expected), Some(script_rel)) =
            (manifest.expected_script_hash, manifest.script_file)
        {
            if !is_safe_relative_path(&script_rel) {
                metrics.hash_ok = Some(false);
                violations.push(GateViolation::error(
                    "CODER_UNSAFE_PATH",
                    Some(script_rel),
                    None,
                    None,
                    "script_file must be a relative path inside lesson_dir",
                    Some("Remove '..' or absolute path from script_file"),
                ));
                return;
            }
            let script_path = lesson_dir.join(&script_rel);
            match fs::read_to_string(&script_path) {
                Ok(content) => {
                    let actual = sha256_normalized(&content);
                    let ok = actual.eq_ignore_ascii_case(&expected);
                    metrics.hash_ok = Some(ok);
                    if !ok {
                        violations.push(GateViolation::error(
                            "CODER_HASH_MISMATCH",
                            Some(script_rel),
                            None,
                            None,
                            format!("Script SHA256 mismatch: expected {expected}, got {actual}"),
                            Some("Regenerate visuals from the latest approved script"),
                        ));
                    }
                }
                Err(err) => {
                    metrics.hash_ok = Some(false);
                    violations.push(GateViolation::error(
                        "CODER_SCRIPT_MISSING",
                        Some(script_rel),
                        None,
                        None,
                        format!("Referenced script file could not be read: {err}"),
                        None,
                    ));
                }
            }
        }
        return;
    }

    let toml_path = lesson_dir.join("visuals.toml");
    if toml_path.is_file() {
        inspect_visuals_toml(&toml_path, allowed_overlays, metrics, violations);
    }
}

fn extract_overlay_names_from_value(val: &toml_edit::Value, out: &mut Vec<String>) {
    match val {
        toml_edit::Value::String(s) => out.push(s.value().to_string()),
        toml_edit::Value::InlineTable(t) => {
            if let Some(k) = t.get("kind").and_then(toml_edit::Value::as_str) {
                out.push(k.to_string());
            }
        }
        toml_edit::Value::Array(arr) => {
            for elem in arr.iter() {
                extract_overlay_names_from_value(elem, out);
            }
        }
        _ => {}
    }
}

fn extract_overlay_names(item: &toml_edit::Item) -> Vec<String> {
    let mut out = Vec::new();
    match item {
        toml_edit::Item::Value(v) => extract_overlay_names_from_value(v, &mut out),
        toml_edit::Item::Table(t) => {
            if let Some(k) = t.get("kind").and_then(toml_edit::Item::as_str) {
                out.push(k.to_string());
            }
        }
        _ => {}
    }
    out
}

fn check_scene_overlays(
    idx: usize,
    overlay_names: &[String],
    allowed_overlays: &HashSet<String>,
    violations: &mut Vec<GateViolation>,
) {
    for overlay in overlay_names {
        let norm = overlay.trim().to_ascii_lowercase();
        if !norm.is_empty() && !allowed_overlays.contains(&norm) {
            violations.push(GateViolation::error(
                "CODER_INVALID_OVERLAY",
                Some("visuals.toml".to_string()),
                None,
                None,
                format!("Scene #{idx} uses unknown overlay '{overlay}'"),
                Some("Use one of the allowlisted overlay presets in presets.rs"),
            ));
        }
    }
}

fn inspect_visuals_toml(
    toml_path: &Path,
    allowed_overlays: &HashSet<String>,
    metrics: &mut GateMetrics,
    violations: &mut Vec<GateViolation>,
) {
    let raw = match fs::read_to_string(toml_path) {
        Ok(text) => text,
        Err(err) => {
            violations.push(GateViolation::error(
                "CODER_VISUALS_TOML_READ",
                Some("visuals.toml".to_string()),
                None,
                None,
                format!("Failed to read visuals.toml: {err}"),
                None,
            ));
            return;
        }
    };
    let clean = strip_bom(&raw);
    let doc: toml_edit::DocumentMut = match clean.parse() {
        Ok(d) => d,
        Err(err) => {
            violations.push(GateViolation::error(
                "CODER_VISUALS_TOML_SYNTAX",
                Some("visuals.toml".to_string()),
                None,
                None,
                format!("Invalid visuals.toml syntax: {err}"),
                Some("Sửa lỗi cú pháp TOML trong visuals.toml rồi chạy lại gate"),
            ));
            return;
        }
    };

    let mut total = 0usize;
    let mut custom = 0usize;
    match doc.get("scene") {
        Some(toml_edit::Item::ArrayOfTables(scenes)) => {
            for (idx, tbl) in scenes.iter().enumerate() {
                total += 1;
                if tbl.get("call").and_then(toml_edit::Item::as_str) == Some("custom_scene") {
                    custom += 1;
                }
                if let Some(ov_item) = tbl.get("overlay") {
                    let names = extract_overlay_names(ov_item);
                    check_scene_overlays(idx, &names, allowed_overlays, violations);
                }
            }
        }
        Some(toml_edit::Item::Value(toml_edit::Value::Array(arr))) => {
            for (idx, elem) in arr.iter().enumerate() {
                if let toml_edit::Value::InlineTable(tbl) = elem {
                    total += 1;
                    if tbl.get("call").and_then(toml_edit::Value::as_str) == Some("custom_scene") {
                        custom += 1;
                    }
                    if let Some(ov_val) = tbl.get("overlay") {
                        let mut names = Vec::new();
                        extract_overlay_names_from_value(ov_val, &mut names);
                        check_scene_overlays(idx, &names, allowed_overlays, violations);
                    }
                }
            }
        }
        _ => {}
    }
    metrics.total_scenes = total;
    metrics.custom_scenes = custom;
    metrics.vislib_scenes = total.saturating_sub(custom);
}

/// Đối chiếu sớm hợp đồng tài sản ngay tại Gate 3 để chặn lỗi "build + render xong mới vỡ
/// `gate score` 0/100":
/// - Luôn kiểm `blender_shots` và `illustrations` (dữ liệu có thật trên đĩa ngay từ lúc code).
/// - Chỉ kiểm `ai_images`/`sfx_cues` khi manifest 2B đã tồn tại — trước bước sinh ảnh thì chưa có
///   gì để đối chiếu, kiểm sớm sẽ báo oan.
/// - Bỏ qua hoàn toàn lesson `LegacyExempt`/`Incomplete` (chưa có storyboard + visuals.toml).
fn early_contract_violations(lesson_dir: &Path) -> Vec<GateViolation> {
    if detect_lesson_asset_mode(lesson_dir) != LessonAssetMode::Enforce {
        return Vec::new();
    }
    let build_dir = lesson_dir.join("build");
    let manifest_present = build_dir.join("imeji_assets.json").is_file()
        || build_dir.join("assets2b_manifest.json").is_file();

    let extracted = match extract_lesson_assets(
        lesson_dir,
        DEFAULT_MIN_IMAGE_WIDTH,
        DEFAULT_MIN_IMAGE_HEIGHT,
    ) {
        Ok(value) => value,
        Err(msg) => {
            return vec![GateViolation::error(
                "CODER_ASSET_CONTRACT_EXTRACT",
                Some("storyboard.json".to_string()),
                None,
                None,
                format!("Không trích được hợp đồng tài sản để đối chiếu sớm: {msg}"),
                Some("Kiểm tra storyboard.json và build/imeji_assets.json hợp lệ"),
            )];
        }
    };

    check_asset_contract(&extracted.expected_contract, &extracted.delivered_contract)
        .into_iter()
        .filter(|drop| match drop.kind.as_str() {
            "blender_3d" | "illustration" => true,
            "ai_image" | "audio_sfx" => manifest_present,
            _ => false,
        })
        .map(|drop| {
            GateViolation::error(
                "CODER_ASSET_CONTRACT_EARLY",
                Some(format!("build/delivered_contract.json ({})", drop.kind)),
                None,
                None,
                format!("{} (asset: {})", drop.detail, drop.asset_id),
                Some(
                    "Bổ sung tài sản vào đúng lớp trước khi render; đối chiếu \
                     build/expected_contract.json với build/delivered_contract.json",
                ),
            )
        })
        .collect()
}

pub fn run_coder_gate(lesson_dir: &Path, strict: bool, presets_file: Option<&Path>) -> GateReport {
    let started = Instant::now();
    let mut violations = Vec::new();
    let mut metrics = GateMetrics::default();

    let allowed_overlays = match load_overlay_presets(presets_file) {
        Ok(set) => set,
        Err(msg) => {
            violations.push(GateViolation::error(
                "CODER_PRESETS_LOAD",
                presets_file.map(|p| p.display().to_string()),
                None,
                None,
                msg,
                None,
            ));
            let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
            return GateReport::build(
                "coder",
                lesson_dir.display().to_string(),
                strict,
                duration_ms,
                metrics,
                violations,
            );
        }
    };

    inspect_manifest_or_toml(lesson_dir, &allowed_overlays, &mut metrics, &mut violations);

    // Đối chiếu sớm asset_contract (Blender + illustrations, thêm AI/SFX khi đã có manifest 2B).
    violations.extend(early_contract_violations(lesson_dir));

    // Luật hash duyệt: chỉ kiểm khi có storyboard.json.
    if let Some(msg) = approval_violation(lesson_dir) {
        violations.push(GateViolation::error(
            "CODER_APPROVAL_HASH",
            Some(APPROVAL_FILE.to_string()),
            None,
            None,
            msg,
            Some("Chạy lại `izumi gate director` và duyệt lại storyboard.json"),
        ));
    }

    let custom_dir = lesson_dir.join("custom_scenes");
    let mut tsx_files = Vec::new();
    if custom_dir.is_dir() {
        // Đệ quy có chủ đích (nâng cấp an toàn so với glob 1 cấp của Python): không để file tsx lồng nhau lọt gate.
        for entry in WalkDir::new(&custom_dir).into_iter().flatten() {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|e| e.to_str()) == Some("tsx") {
                tsx_files.push(path.to_path_buf());
            }
        }
        tsx_files.sort();
    }

    // Luật lane factory (port 3_gate_coder.py): ở lane factory, Python chỉ báo vi phạm lane rồi dừng,
    // không kiểm từng file TSX nữa.
    for v in lane_violations(lesson_dir) {
        let code = match v.code {
            "LANE_FACTORY" => "CODER_LANE_FACTORY",
            _ => "CODER_LANE_UNREADABLE",
        };
        violations.push(GateViolation::error(
            code,
            Some(v.file.to_string()),
            None,
            None,
            v.message,
            Some("Bài lane factory không được dùng custom_scene hoặc custom_scenes/*.tsx"),
        ));
    }
    let factory = is_factory_lane(lesson_dir).unwrap_or(false);

    // Khóa duyệt TSX (P1 #11): TSX của bài phải được thầy duyệt và chưa đổi sau khi duyệt.
    // Lane factory đã cấm TSX ở trên, nên chỉ kiểm khi không phải factory.
    if !factory {
        if let Some(msg) = tsx_approval_violation(lesson_dir, &tsx_files) {
            violations.push(GateViolation::error(
                "CODER_APPROVAL_TSX",
                Some(TSX_APPROVAL_FILE.to_string()),
                None,
                None,
                msg,
                Some("Thầy duyệt lại custom_scenes/*.tsx rồi ghi build/.approved_tsx_hash"),
            ));
        }
    }

    let tsx_checked_from = violations.len();
    for tsx_path in tsx_files.iter().filter(|_| !factory) {
        let rel = tsx_path
            .strip_prefix(lesson_dir)
            .unwrap_or(tsx_path)
            .display()
            .to_string();
        // Đọc theo UTF-8, byte hỏng thành ký tự thay thế (như `errors="replace"` của Python).
        match fs::read(tsx_path) {
            Ok(bytes) => {
                let content = String::from_utf8_lossy(&bytes);
                violations.extend(map_tsx_codes(check_tsx_source(&rel, &content)));
                violations.extend(check_tsx_gate_extras(&rel, &content));
            }
            Err(err) => violations.push(GateViolation::error(
                "CODER_TSX_READ",
                Some(rel),
                None,
                None,
                format!("Failed to read TSX file: {err}"),
                None,
            )),
        }
    }

    // Luật tsc (port `_run_tsc_on_custom_scenes`): chỉ chạy khi có tsx, không ở lane factory,
    // và các kiểm TSX của bài không báo lỗi (như `if run_tsc and not errors` trong Python).
    let tsx_clean = !violations[tsx_checked_from..]
        .iter()
        .any(|v| v.severity == Severity::Error);
    if !factory && !tsx_files.is_empty() && tsx_clean {
        if let Some(msg) = custom_scenes_tsc_error(lesson_dir, &tsx_files) {
            violations.push(GateViolation::error(
                "CODER_TSX_TSC",
                Some("custom_scenes".to_string()),
                None,
                None,
                msg,
                Some("Sửa lỗi TypeScript trong custom_scenes/*.tsx rồi chạy lại gate"),
            ));
        }
    }

    if metrics.total_scenes == 0 {
        violations.push(GateViolation::error(
            "CODER_EMPTY_SCENES",
            None,
            None,
            None,
            "No scenes found in scenes.json or visuals.toml",
            Some("Provide a valid scenes.json manifest or visuals.toml"),
        ));
    } else {
        metrics.compute_ratio();
        if !(0.35..=0.65).contains(&metrics.custom_ratio) {
            violations.push(GateViolation::warning(
                "CODER_BALANCE_RATIO",
                None,
                None,
                None,
                format!(
                    "Custom scene ratio {:.1}% is outside the 50/50 target band (35%-65%)",
                    metrics.custom_ratio * 100.0
                ),
                Some("Balance vislib templates and custom_scenes/*.tsx near 50/50"),
            ));
        }
    }

    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    GateReport::build(
        "coder",
        lesson_dir.display().to_string(),
        strict,
        duration_ms,
        metrics,
        violations,
    )
}

/// Đổi mã của bộ soi oxc sang tên báo cáo của gate Python (`TSX_IMPORT`, `TSX_API`).
/// Mã không có trong Python (CODER_DYNAMIC_IMPORT, CODER_TSX_SYNTAX, CODER_RAW_FURIGANA) giữ nguyên.
fn map_tsx_codes(violations: Vec<GateViolation>) -> Vec<GateViolation> {
    violations
        .into_iter()
        .map(|mut v| {
            v.code = match v.code.as_str() {
                "CODER_UNSAFE_IMPORT" => "CODER_TSX_IMPORT".to_string(),
                "CODER_UNSAFE_API" | "CODER_UNSAFE_REQUIRE" => "CODER_TSX_API".to_string(),
                _ => v.code,
            };
            v
        })
        .collect()
}
