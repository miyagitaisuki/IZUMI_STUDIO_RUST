//! Auto-extraction of `AssetInventory`, `expected_contract`, and `delivered_contract`
//! from real lesson sources (`storyboard.json`, `visuals.toml`, `blender_shots/`,
//! `illustrations/`, `custom_scenes/`, and `build/imeji_assets.json` / `assets2b_manifest.json`),
//! plus Layer-2 fail-closed physical existence and minimum-resolution checks.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use toml_edit::DocumentMut;
use walkdir::WalkDir;

use crate::scorecard::{AssetContract, AssetInventory};

/// Default minimum width (px) for Layer-2 image asset verification.
pub const DEFAULT_MIN_IMAGE_WIDTH: u32 = 256;

/// Default minimum height (px) for Layer-2 image asset verification.
pub const DEFAULT_MIN_IMAGE_HEIGHT: u32 = 256;

const IMAGE_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp"];

/// Lesson classification for Layer-2 auto-extraction and fail-closed enforcement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LessonAssetMode {
    /// Modern lesson with both `storyboard.json` and `visuals.toml` (fail-closed Layer-2).
    Enforce,
    /// Legacy lesson (`director_plan.*`), explicitly exempt from Layer-2.
    LegacyExempt,
    /// Missing `storyboard.json` or `visuals.toml` without legacy markers.
    Incomplete,
}

/// Result of auto-extracting asset inventory, contracts, and Layer-2 checks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExtractedLessonAssets {
    pub mode: LessonAssetMode,
    pub inventory: AssetInventory,
    pub expected_contract: AssetContract,
    pub delivered_contract: AssetContract,
    pub layer2_errors: Vec<String>,
}

/// Normalizes a Blender shot reference to `blender_shots/<stem>`.
#[must_use]
pub fn normalize_blender_id(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    let leaf = trimmed.rsplit('/').next().unwrap_or(trimmed.as_str());
    let stem = leaf
        .strip_suffix(".json")
        .or_else(|| leaf.strip_suffix(".mp4"))
        .unwrap_or(leaf);
    if stem.is_empty() {
        String::new()
    } else {
        format!("blender_shots/{stem}")
    }
}

/// Normalizes an illustration or custom-scene component reference to `illustrations/<path>`.
#[must_use]
pub fn normalize_illustration_id(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    let without_prefix = trimmed
        .strip_prefix("illustrations/")
        .or_else(|| trimmed.strip_prefix("custom_scenes/"))
        .unwrap_or(trimmed.as_str());
    let clean = without_prefix
        .strip_suffix(".tsx")
        .unwrap_or(without_prefix);
    if clean.is_empty() {
        String::new()
    } else {
        format!("illustrations/{clean}")
    }
}

/// Normalizes an AI image reference to `ai_images/<name>`.
#[must_use]
pub fn normalize_ai_image_id(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    let leaf = trimmed
        .strip_prefix("imeji-images/")
        .unwrap_or(trimmed.as_str())
        .rsplit('/')
        .next()
        .unwrap_or(trimmed.as_str());
    if leaf.is_empty() {
        String::new()
    } else {
        format!("ai_images/{leaf}")
    }
}

/// Normalizes an SFX cue identifier to `sfx/<name>`.
#[must_use]
pub fn normalize_sfx_id(raw: &str) -> String {
    let trimmed = raw.trim().replace('\\', "/");
    let leaf = trimmed
        .strip_prefix("imeji-audio/")
        .or_else(|| trimmed.strip_prefix("sfx/"))
        .unwrap_or(trimmed.as_str());
    if leaf.is_empty() {
        String::new()
    } else {
        format!("sfx/{leaf}")
    }
}

/// Detects whether `lesson_dir` is `Enforce`, `LegacyExempt`, or `Incomplete`.
#[must_use]
pub fn detect_lesson_asset_mode(lesson_dir: &Path) -> LessonAssetMode {
    let has_director_plan = [
        "director_plan.json",
        "director_plan.yaml",
        "director_plan.yml",
        "director_plan.md",
    ]
    .iter()
    .any(|name| lesson_dir.join(name).is_file());

    if lesson_dir.join("storyboard.json").is_file() && lesson_dir.join("visuals.toml").is_file() {
        return LessonAssetMode::Enforce;
    }

    if has_director_plan {
        return LessonAssetMode::LegacyExempt;
    }

    LessonAssetMode::Incomplete
}

/// Reads `(width, height)` from PNG, JPEG, or WebP headers without external image crates.
///
/// # Errors
///
/// Returns an error string if the file cannot be read or is not a valid PNG/JPEG/WebP image.
pub fn read_image_dimensions(path: &Path) -> Result<(u32, u32), String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    if bytes.is_empty() {
        return Err(format!("empty image file: {}", path.display()));
    }

    // PNG: 8-byte signature + IHDR chunk (width @ 16..20, height @ 20..24 big-endian)
    if bytes.len() >= 24 && bytes.starts_with(b"\x89PNG\r\n\x1a\n") && &bytes[12..16] == b"IHDR" {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Ok((w, h));
    }

    // WebP: "RIFF" + 4 bytes + "WEBP"
    if bytes.len() >= 25 && bytes.starts_with(b"RIFF") && &bytes[8..12] == b"WEBP" {
        let chunk = &bytes[12..16];
        if chunk == b"VP8X" && bytes.len() >= 30 {
            let w = 1 + u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]);
            let h = 1 + u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]);
            return Ok((w, h));
        }
        if chunk == b"VP8L" {
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let w = (bits & 0x3FFF) + 1;
            let h = ((bits >> 14) & 0x3FFF) + 1;
            return Ok((w, h));
        }
        if chunk == b"VP8 " && bytes.len() >= 30 && bytes[23..26] == [0x9D, 0x01, 0x2A] {
            let w = u32::from_le_bytes([bytes[26], bytes[27], 0, 0]) & 0x3FFF;
            let h = u32::from_le_bytes([bytes[28], bytes[29], 0, 0]) & 0x3FFF;
            return Ok((w, h));
        }
    }

    // JPEG: SOI (FF D8), scan SOF markers, stop at SOS (0xDA) entropy data
    if bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 3 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            while i < bytes.len() && bytes[i] == 0xFF {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let marker = bytes[i];
            i += 1;
            if marker == 0xDA {
                break;
            }
            if marker == 0xD8 || marker == 0xD9 || marker == 0x01 || (0xD0..=0xD7).contains(&marker)
            {
                continue;
            }
            if i + 1 >= bytes.len() {
                break;
            }
            let seg_len = usize::from(u16::from_be_bytes([bytes[i], bytes[i + 1]]));
            let is_sof = matches!(
                marker,
                0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
            );
            if is_sof && i + 6 < bytes.len() {
                let h = u32::from(u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]));
                let w = u32::from(u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]));
                return Ok((w, h));
            }
            if seg_len < 2 {
                break;
            }
            i = i.saturating_add(seg_len);
        }
    }

    Err(format!(
        "unsupported or corrupt image header: {}",
        path.display()
    ))
}

fn check_image_file_layer2(
    path: &Path,
    label: &str,
    min_width: u32,
    min_height: u32,
    errors: &mut Vec<String>,
) {
    let meta = match fs::metadata(path) {
        Ok(m) if m.is_file() && m.len() > 0 => m,
        Ok(_) => {
            errors.push(format!("LAYER2_ASSET_EMPTY: {label} ({})", path.display()));
            return;
        }
        Err(_) => {
            errors.push(format!(
                "LAYER2_ASSET_MISSING: {label} ({})",
                path.display()
            ));
            return;
        }
    };
    let _ = meta;
    match read_image_dimensions(path) {
        Ok((w, h)) => {
            if w < min_width || h < min_height {
                errors.push(format!(
                    "LAYER2_MIN_RES_FAILED: {label} is {w}x{h}, required >= {min_width}x{min_height}"
                ));
            }
        }
        Err(err) => {
            errors.push(format!("LAYER2_IMAGE_CORRUPT: {label}: {err}"));
        }
    }
}

#[derive(Debug, Default)]
struct Assets2bParsed {
    image_count: usize,
    sfx_count: usize,
    image_paths: Vec<(String, String, PathBuf)>,
    sfx_paths: Vec<(String, PathBuf)>,
    missing_entries: Vec<String>,
    scenes_with_images: BTreeSet<String>,
    sfx_prompts: BTreeSet<String>,
}

fn find_assets2b_manifest(lesson_dir: &Path) -> Option<PathBuf> {
    let build_dir = lesson_dir.join("build");
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for name in ["assets2b_manifest.json", "imeji_assets.json"] {
        let cand = build_dir.join(name);
        if cand.is_file() {
            let mtime = fs::metadata(&cand)
                .and_then(|m| m.modified())
                .unwrap_or(std::time::SystemTime::UNIX_EPOCH);
            match &best {
                Some((best_t, _)) if mtime <= *best_t => {}
                _ => best = Some((mtime, cand)),
            }
        }
    }
    best.map(|(_, p)| p)
}

fn parse_assets2b_manifest(path: &Path) -> Result<Assets2bParsed, String> {
    let raw =
        fs::read_to_string(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let val: Value = serde_json::from_str(&raw)
        .map_err(|e| format!("invalid JSON in {}: {e}", path.display()))?;
    let mut parsed = Assets2bParsed::default();

    if let Some(images_obj) = val.get("images").and_then(Value::as_object) {
        for (scene_id, items) in images_obj {
            if let Some(arr) = items.as_array() {
                for (idx, item) in arr.iter().enumerate() {
                    let asset_id = item
                        .get("asset_id")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown");
                    let Some(disk_path) = item
                        .get("disk_path")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    else {
                        parsed.missing_entries.push(format!(
                            "LAYER2_ASSET_MISSING: {scene_id}[{idx}] ({asset_id}) missing disk_path in manifest"
                        ));
                        continue;
                    };
                    parsed.image_count += 1;
                    // CLONE_REASON: insert owned scene identifier into set
                    parsed.scenes_with_images.insert(scene_id.clone());
                    parsed.image_paths.push((
                        format!("{scene_id}[{idx}] ({asset_id})"),
                        asset_id.to_string(),
                        PathBuf::from(disk_path),
                    ));
                }
            }
        }
    }

    if let Some(sfx_obj) = val.get("sfx").and_then(Value::as_object) {
        for (scene_id, items) in sfx_obj {
            if let Some(arr) = items.as_array() {
                for (idx, item) in arr.iter().enumerate() {
                    let key = item.get("key").and_then(Value::as_str).unwrap_or("sfx");
                    let Some(disk_path) = item
                        .get("disk_path")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                    else {
                        parsed.missing_entries.push(format!(
                            "LAYER2_ASSET_MISSING: {scene_id}[{idx}] ({key}) missing disk_path in manifest"
                        ));
                        continue;
                    };
                    parsed.sfx_count += 1;
                    let disk = PathBuf::from(disk_path);
                    // File thật tồn tại → cho phép fallback sang `key` để không drop oan tài sản.
                    let on_disk = fs::metadata(&disk)
                        .map(|m| m.is_file() && m.len() > 0)
                        .unwrap_or(false);
                    let mut recorded = false;
                    if let Some(prompt) = item.get("prompt").and_then(Value::as_str) {
                        let norm = normalize_sfx_id(prompt);
                        if !norm.is_empty() {
                            parsed.sfx_prompts.insert(norm);
                            recorded = true;
                        }
                    }
                    // Manifest có thể ghi định danh bằng `key` (hoặc `prompt` rỗng). Chỉ nhận `key`
                    // khi disk_path trỏ tới file thật: nếu file không tồn tại thì giữ fail-closed,
                    // không được che giấu tài sản đã cam kết bị cắt.
                    if !recorded && on_disk {
                        let norm = normalize_sfx_id(key);
                        if !norm.is_empty() {
                            parsed.sfx_prompts.insert(norm);
                        }
                    }
                    parsed
                        .sfx_paths
                        .push((format!("{scene_id}[{idx}] ({key})"), disk));
                }
            }
        }
    }

    Ok(parsed)
}

fn scan_blender_shots(lesson_dir: &Path, errors: &mut Vec<String>) -> Vec<String> {
    let dir = lesson_dir.join("blender_shots");
    if !dir.is_dir() {
        return Vec::new();
    }
    let mut ids = BTreeSet::new();
    if let Ok(entries) = fs::read_dir(&dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("json"))
            {
                let stem = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                let norm = normalize_blender_id(stem);
                if !norm.is_empty() {
                    match fs::metadata(&path) {
                        Ok(m) if m.is_file() && m.len() > 0 => {
                            ids.insert(norm);
                        }
                        _ => errors.push(format!("LAYER2_ASSET_EMPTY: {norm}")),
                    }
                }
            }
        }
    }
    ids.into_iter().collect()
}

fn scan_illustrations_and_custom_scenes(
    lesson_dir: &Path,
    min_width: u32,
    min_height: u32,
    errors: &mut Vec<String>,
) -> Vec<String> {
    let mut ids = BTreeSet::new();

    let illus_dir = lesson_dir.join("illustrations");
    if illus_dir.is_dir() {
        for entry in WalkDir::new(&illus_dir).into_iter().flatten() {
            let path = entry.path();
            if !path.is_file() {
                continue;
            }
            if let Ok(rel) = path.strip_prefix(&illus_dir) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                let norm = normalize_illustration_id(&rel_str);
                if !norm.is_empty() {
                    let ext = path
                        .extension()
                        .and_then(|e| e.to_str())
                        .map(str::to_ascii_lowercase)
                        .unwrap_or_default();
                    if IMAGE_EXTS.contains(&ext.as_str()) {
                        check_image_file_layer2(path, &norm, min_width, min_height, errors);
                    }
                    ids.insert(norm);
                }
            }
        }
    }

    let custom_dir = lesson_dir.join("custom_scenes");
    if custom_dir.is_dir() {
        if let Ok(entries) = fs::read_dir(&custom_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("tsx"))
                {
                    let stem = path
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or_default();
                    let norm = normalize_illustration_id(stem);
                    if !norm.is_empty() {
                        match fs::metadata(&path) {
                            Ok(m) if m.is_file() && m.len() > 0 => {
                                ids.insert(norm);
                            }
                            _ => errors.push(format!("LAYER2_ASSET_EMPTY: {norm}")),
                        }
                    }
                }
            }
        }
    }

    ids.into_iter().collect()
}

fn read_project_yaml_meta(lesson_dir: &Path) -> (bool, Option<u64>) {
    let path = lesson_dir.join("project.yaml");
    let Ok(raw) = fs::read_to_string(&path) else {
        return (false, None);
    };
    let Ok(val) = serde_saphyr::from_str::<Value>(&raw) else {
        return (false, None);
    };
    let blender_exempt = val
        .get("blender_exempt")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let target_duration_s = val.get("target_duration_s").and_then(Value::as_u64);
    (blender_exempt, target_duration_s)
}

fn read_audio_duration_secs(lesson_dir: &Path) -> Option<u64> {
    let lesson_name = lesson_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("lesson");
    let candidates = [
        lesson_dir.join(format!("{lesson_name}.audio_manifest.json")),
        lesson_dir.join("audio_manifest.json"),
    ];
    for cand in candidates {
        let Ok(raw) = fs::read_to_string(&cand) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<Value>(&raw) else {
            continue;
        };
        if let Some(d) = val.get("total_duration").and_then(Value::as_f64) {
            return Some(d.round().max(0.0) as u64);
        }
        if let Some(arr) = val.get("utterances").and_then(Value::as_array) {
            let max_end = arr
                .iter()
                .filter_map(|u| u.get("end").and_then(Value::as_f64))
                .fold(0.0_f64, f64::max);
            if max_end > 0.0 {
                return Some(max_end.round() as u64);
            }
        }
    }
    None
}

fn extract_from_visuals_toml(lesson_dir: &Path) -> (usize, usize, usize, usize, Vec<String>) {
    let path = lesson_dir.join("visuals.toml");
    let Ok(raw) = fs::read_to_string(&path) else {
        return (0, 0, 0, 0, Vec::new());
    };
    let Ok(doc) = raw.parse::<DocumentMut>() else {
        return (0, 0, 0, 0, Vec::new());
    };
    let Some(scenes) = doc.get("scene").and_then(|v| v.as_array_of_tables()) else {
        return (0, 0, 0, 0, Vec::new());
    };

    let mut total_scenes = 0usize;
    let mut illustrated_scenes = 0usize;
    let mut total_image_refs = 0usize;
    let mut unique_refs = BTreeSet::new();
    let mut local_image_paths = Vec::new();

    for scene in scenes {
        total_scenes += 1;
        let bg = scene
            .get("bg")
            .or_else(|| scene.get("background"))
            .or_else(|| scene.get("image"))
            .and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let has_custom = scene
            .get("call")
            .and_then(|v| v.as_str())
            .is_some_and(|c| c == "custom_scene");
        let has_board = scene.get("board").is_some();

        if bg.is_some() || has_custom || has_board {
            illustrated_scenes += 1;
        }
        if let Some(bg_str) = bg {
            let bg_norm = bg_str.replace('\\', "/");
            total_image_refs += 1;
            // CLONE_REASON: insert normalized image reference into unique set
            unique_refs.insert(bg_norm.clone());
            if bg_norm.starts_with("illustrations/") {
                local_image_paths.push(bg_norm);
            }
        }
    }

    (
        total_scenes,
        illustrated_scenes,
        total_image_refs,
        unique_refs.len(),
        local_image_paths,
    )
}

/// Collects every `imeji-images/…` string value (not comments) in `visuals.toml`, as AI image IDs.
fn visuals_ai_image_refs(lesson_dir: &Path) -> BTreeSet<String> {
    fn walk_value(value: &toml_edit::Value, out: &mut BTreeSet<String>) {
        match value {
            toml_edit::Value::String(s) => {
                if s.value().starts_with("imeji-images/") {
                    out.insert(normalize_ai_image_id(s.value()));
                }
            }
            toml_edit::Value::Array(arr) => arr.iter().for_each(|v| walk_value(v, out)),
            toml_edit::Value::InlineTable(t) => t.iter().for_each(|(_, v)| walk_value(v, out)),
            _ => {}
        }
    }
    fn walk_item(item: &toml_edit::Item, out: &mut BTreeSet<String>) {
        match item {
            toml_edit::Item::Value(v) => walk_value(v, out),
            toml_edit::Item::Table(t) => t.iter().for_each(|(_, i)| walk_item(i, out)),
            toml_edit::Item::ArrayOfTables(a) => a
                .iter()
                .for_each(|t| t.iter().for_each(|(_, i)| walk_item(i, out))),
            toml_edit::Item::None => {}
        }
    }

    let mut out = BTreeSet::new();
    if let Ok(raw) = fs::read_to_string(lesson_dir.join("visuals.toml")) {
        if let Ok(doc) = raw.parse::<DocumentMut>() {
            doc.iter().for_each(|(_, item)| walk_item(item, &mut out));
        }
    }
    out
}

/// Maps delivered AI images onto the IDs the Director committed to, one expected ID per image.
///
/// The `IMEJI` manifest only knows generated IDs (`img_<hash>`), while `asset_contract.ai_images`
/// holds human file names, so an expected ID counts as delivered when, in order of preference:
/// 1. a manifest asset has that file name (with or without extension);
/// 2. `visuals.toml` renders it and the file physically exists beside the manifest images;
/// 3. the contract lines up 1-1 with the storyboard's prompted scenes (same count, same order)
///    and the manifest holds an image for that scene.
fn match_contract_ai_images(
    lesson_dir: &Path,
    contract: &[String],
    prompted_scenes: &[String],
    manifest: &Assets2bParsed,
    min_size: (u32, u32),
    errors: &mut Vec<String>,
) -> BTreeSet<String> {
    let used = visuals_ai_image_refs(lesson_dir);
    let images_dir = manifest
        .image_paths
        .first()
        .and_then(|(_, _, path)| path.parent());
    let positional = contract.len() == prompted_scenes.len();
    let mut delivered = BTreeSet::new();

    for (idx, id) in contract.iter().enumerate() {
        let file_name = id.strip_prefix("ai_images/").unwrap_or(id);
        let in_manifest = manifest.image_paths.iter().any(|(_, asset_id, path)| {
            asset_id == file_name || path.file_name().is_some_and(|n| n == file_name)
        });
        if in_manifest {
            // CLONE_REASON: delivered set owns the matched contract ID
            delivered.insert(id.clone());
            continue;
        }
        let on_disk = images_dir
            .map(|dir| dir.join(file_name))
            .filter(|path| used.contains(id) && path.is_file());
        if let Some(path) = on_disk {
            check_image_file_layer2(&path, id, min_size.0, min_size.1, errors);
            // CLONE_REASON: delivered set owns the matched contract ID
            delivered.insert(id.clone());
            continue;
        }
        let by_scene = positional
            && prompted_scenes
                .get(idx)
                .is_some_and(|sid| manifest.scenes_with_images.contains(sid));
        if by_scene {
            // CLONE_REASON: delivered set owns the matched contract ID
            delivered.insert(id.clone());
        }
    }
    delivered
}

/// Auto-extracts `AssetInventory`, `expected_contract`, and `delivered_contract` from
/// `lesson_dir`, running Layer-2 physical existence and `min-res` checks for `Enforce` lessons.
///
/// # Errors
///
/// Returns an error string if `storyboard.json` or `assets2b_manifest.json`/`imeji_assets.json`
/// exists but cannot be parsed.
pub fn extract_lesson_assets(
    lesson_dir: &Path,
    min_width: u32,
    min_height: u32,
) -> Result<ExtractedLessonAssets, String> {
    let mode = detect_lesson_asset_mode(lesson_dir);
    let (blender_exempt, yaml_duration) = read_project_yaml_meta(lesson_dir);
    let mut layer2_errors = Vec::new();

    // 1. Scan real on-disk assets (Blender shots, illustrations/custom_scenes, assets2b manifest).
    let delivered_blender = scan_blender_shots(lesson_dir, &mut layer2_errors);
    let delivered_illustrations =
        scan_illustrations_and_custom_scenes(lesson_dir, min_width, min_height, &mut layer2_errors);

    let manifest_parsed = match find_assets2b_manifest(lesson_dir) {
        Some(path) => parse_assets2b_manifest(&path)?,
        None => Assets2bParsed::default(),
    };

    layer2_errors.extend_from_slice(&manifest_parsed.missing_entries);
    for (label, _, path) in &manifest_parsed.image_paths {
        check_image_file_layer2(path, label, min_width, min_height, &mut layer2_errors);
    }
    for (label, path) in &manifest_parsed.sfx_paths {
        match fs::metadata(path) {
            Ok(m) if m.is_file() && m.len() > 0 => {}
            Ok(_) => {
                layer2_errors.push(format!("LAYER2_ASSET_EMPTY: {label} ({})", path.display()))
            }
            Err(_) => {
                layer2_errors.push(format!(
                    "LAYER2_ASSET_MISSING: {label} ({})",
                    path.display()
                ));
            }
        }
    }

    // 2. Parse storyboard.json for expected contract & scene metadata.
    let mut exp_blender = BTreeSet::new();
    let mut exp_ai = BTreeSet::new();
    let mut exp_illus = BTreeSet::new();
    let mut exp_sfx = BTreeSet::new();
    let mut del_ai = BTreeSet::new();
    let mut has_bgm_mood = false;
    let mut storyboard_scenes = 0usize;
    let mut scene_expected_ai_by_id: BTreeMap<String, Vec<String>> = BTreeMap::new();

    let mut contract_ai: Vec<String> = Vec::new();
    let mut prompted_scenes: Vec<String> = Vec::new();

    let sb_path = lesson_dir.join("storyboard.json");
    if sb_path.is_file() {
        let raw = fs::read_to_string(&sb_path)
            .map_err(|e| format!("failed to read {}: {e}", sb_path.display()))?;
        let sb: Value = serde_json::from_str(&raw)
            .map_err(|e| format!("invalid JSON in {}: {e}", sb_path.display()))?;

        has_bgm_mood = sb
            .get("bgm")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.trim().is_empty())
            || sb
                .get("creative_direction")
                .and_then(|c| c.get("mood"))
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());

        if let Some(contract) = sb.get("asset_contract").and_then(Value::as_object) {
            if let Some(arr) = contract.get("blender_shots").and_then(Value::as_array) {
                for item in arr.iter().filter_map(Value::as_str) {
                    let norm = normalize_blender_id(item);
                    if !norm.is_empty() {
                        exp_blender.insert(norm);
                    }
                }
            }
            if let Some(arr) = contract.get("ai_images").and_then(Value::as_array) {
                for item in arr.iter().filter_map(Value::as_str) {
                    let norm = normalize_ai_image_id(item);
                    // CLONE_REASON: keep first occurrence in the ordered contract list
                    if !norm.is_empty() && exp_ai.insert(norm.clone()) {
                        contract_ai.push(norm);
                    }
                }
            }
            if let Some(arr) = contract.get("illustrations").and_then(Value::as_array) {
                for item in arr.iter().filter_map(Value::as_str) {
                    let norm = normalize_illustration_id(item);
                    if !norm.is_empty() {
                        exp_illus.insert(norm);
                    }
                }
            }
            if let Some(arr) = contract.get("sfx_cues").and_then(Value::as_array) {
                for item in arr.iter().filter_map(Value::as_str) {
                    let norm = normalize_sfx_id(item);
                    if !norm.is_empty() {
                        exp_sfx.insert(norm);
                    }
                }
            }
        }

        if let Some(scenes) = sb.get("scenes").and_then(Value::as_array) {
            storyboard_scenes = scenes.len();
            for scene in scenes {
                let sid = scene
                    .get("scene_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                if let Some(bg) = scene.get("background").and_then(Value::as_str) {
                    let bg_norm = bg.trim().replace('\\', "/");
                    if bg_norm.contains("blender-shots/") || bg_norm.contains("blender_shots/") {
                        let norm = normalize_blender_id(&bg_norm);
                        if !norm.is_empty() {
                            exp_blender.insert(norm);
                        }
                    } else if bg_norm.starts_with("imeji-images/") {
                        let norm = normalize_ai_image_id(&bg_norm);
                        if !norm.is_empty() {
                            // CLONE_REASON: store normalized id in expected set and per-scene map
                            exp_ai.insert(norm.clone());
                            if !sid.is_empty() {
                                scene_expected_ai_by_id
                                    // CLONE_REASON: key by scene_id
                                    .entry(sid.clone())
                                    .or_default()
                                    .push(norm);
                            }
                        }
                    } else if bg_norm.starts_with("illustrations/") {
                        let norm = normalize_illustration_id(&bg_norm);
                        if !norm.is_empty() {
                            exp_illus.insert(norm);
                        }
                    }
                }
                if let Some(comp) = scene.get("custom_component").and_then(Value::as_str) {
                    let norm = normalize_illustration_id(comp);
                    if !norm.is_empty() {
                        exp_illus.insert(norm);
                    }
                }
                if let Some(prompt) = scene.get("image_prompt").and_then(Value::as_str) {
                    if !prompt.trim().is_empty() && !sid.is_empty() {
                        // CLONE_REASON: remember prompted scenes in storyboard order
                        prompted_scenes.push(sid.clone());
                    }
                    if !prompt.trim().is_empty()
                        && !sid.is_empty()
                        && contract_ai.is_empty()
                        && !scene_expected_ai_by_id.contains_key(&sid)
                    {
                        let fallback_id = format!("ai_images/{sid}");
                        // CLONE_REASON: store fallback id in expected set and per-scene map
                        exp_ai.insert(fallback_id.clone());
                        scene_expected_ai_by_id
                            // CLONE_REASON: key by scene_id
                            .entry(sid.clone())
                            .or_default()
                            .push(fallback_id);
                    }
                }
                if let Some(sfx_arr) = scene.get("sfx_prompts").and_then(Value::as_array) {
                    for item in sfx_arr.iter().filter_map(Value::as_str) {
                        let norm = normalize_sfx_id(item);
                        if !norm.is_empty() {
                            exp_sfx.insert(norm);
                        }
                    }
                }
            }
        }
    }

    // Match delivered AI images from assets2b manifest back to normalized expected IDs.
    let mut matched_scenes = BTreeSet::new();
    for (sid, expected_ids) in &scene_expected_ai_by_id {
        if manifest_parsed.scenes_with_images.contains(sid) {
            matched_scenes.insert(sid.as_str());
            for id in expected_ids {
                // CLONE_REASON: record matched normalized AI image ID as delivered
                del_ai.insert(id.clone());
            }
        }
    }
    del_ai.extend(match_contract_ai_images(
        lesson_dir,
        &contract_ai,
        &prompted_scenes,
        &manifest_parsed,
        (min_width, min_height),
        &mut layer2_errors,
    ));
    for (label, asset_id, _) in &manifest_parsed.image_paths {
        let scene_key = label.split('[').next().unwrap_or_default();
        if !matched_scenes.contains(scene_key) {
            let norm = normalize_ai_image_id(asset_id);
            if !norm.is_empty() {
                del_ai.insert(norm);
            }
        }
    }

    // 3. Extract visuals.toml scene counts & verify any local `illustrations/` refs.
    let (toml_scenes, toml_illustrated, total_image_refs, unique_image_refs, local_illus_refs) =
        extract_from_visuals_toml(lesson_dir);
    for rel_path in local_illus_refs {
        let full = lesson_dir.join(&rel_path);
        let norm = normalize_illustration_id(&rel_path);
        check_image_file_layer2(&full, &norm, min_width, min_height, &mut layer2_errors);
    }

    let total_scenes = if toml_scenes > 0 {
        toml_scenes
    } else {
        storyboard_scenes
    };
    let duration_secs = read_audio_duration_secs(lesson_dir)
        .or(yaml_duration)
        .unwrap_or_else(|| (total_scenes as u64).saturating_mul(30));

    let inventory = AssetInventory {
        duration_secs,
        total_scenes,
        illustrated_scenes: toml_illustrated.max(total_scenes.min(manifest_parsed.image_count)),
        blender_shots: delivered_blender.len(),
        ai_images_generated: manifest_parsed.image_count,
        total_image_refs,
        unique_image_refs,
        sfx_cues: manifest_parsed.sfx_count,
        has_bgm_mood,
        blender_exempt,
    };

    let expected_contract = AssetContract {
        blender_shots: exp_blender.into_iter().collect(),
        ai_images: exp_ai.into_iter().collect(),
        illustrations: exp_illus.into_iter().collect(),
        sfx_cues: exp_sfx.into_iter().collect(),
    };
    let delivered_contract = AssetContract {
        blender_shots: delivered_blender,
        ai_images: del_ai.into_iter().collect(),
        illustrations: delivered_illustrations,
        sfx_cues: manifest_parsed.sfx_prompts.into_iter().collect(),
    };

    // Legacy lessons are explicitly exempt from Layer-2 fail-closed errors.
    if mode == LessonAssetMode::LegacyExempt {
        layer2_errors.clear();
    }

    Ok(ExtractedLessonAssets {
        mode,
        inventory,
        expected_contract,
        delivered_contract,
        layer2_errors,
    })
}

/// Writes extracted `asset_inventory.json`, `expected_contract.json`, and
/// `delivered_contract.json` into `<lesson_dir>/build/`.
///
/// # Errors
///
/// Returns an error string if creating `build/` or writing JSON fails.
pub fn write_extracted_artifacts(
    lesson_dir: &Path,
    extracted: &ExtractedLessonAssets,
) -> Result<(), String> {
    let build_dir = lesson_dir.join("build");
    fs::create_dir_all(&build_dir)
        .map_err(|e| format!("failed to create {}: {e}", build_dir.display()))?;

    let inv_json = serde_json::to_string_pretty(&extracted.inventory)
        .map_err(|e| format!("failed to serialize asset_inventory: {e}"))?;
    fs::write(build_dir.join("asset_inventory.json"), inv_json)
        .map_err(|e| format!("failed to write asset_inventory.json: {e}"))?;

    let exp_json = serde_json::to_string_pretty(&extracted.expected_contract)
        .map_err(|e| format!("failed to serialize expected_contract: {e}"))?;
    fs::write(build_dir.join("expected_contract.json"), exp_json)
        .map_err(|e| format!("failed to write expected_contract.json: {e}"))?;

    let del_json = serde_json::to_string_pretty(&extracted.delivered_contract)
        .map_err(|e| format!("failed to serialize delivered_contract: {e}"))?;
    fs::write(build_dir.join("delivered_contract.json"), del_json)
        .map_err(|e| format!("failed to write delivered_contract.json: {e}"))?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir = std::env::temp_dir().join(format!(
                "izumi_gate_asset_extract_{label}_{}_{}",
                std::process::id(),
                n
            ));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("create tempdir");
            Self(dir)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn minimal_png_bytes(width: u32, height: u32) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        out.extend_from_slice(&13u32.to_be_bytes());
        out.extend_from_slice(b"IHDR");
        out.extend_from_slice(&width.to_be_bytes());
        out.extend_from_slice(&height.to_be_bytes());
        out.extend_from_slice(&[8, 6, 0, 0, 0]);
        out.extend_from_slice(&[0; 4]);
        out
    }

    #[test]
    fn normalizes_asset_ids_consistently() {
        assert_eq!(
            normalize_blender_id("blender-shots/try-n2-1-8/b0_hook_cafe_flyer.mp4"),
            "blender_shots/b0_hook_cafe_flyer"
        );
        assert_eq!(
            normalize_blender_id("b0_hook_cafe_flyer"),
            "blender_shots/b0_hook_cafe_flyer"
        );
        assert_eq!(
            normalize_illustration_id("custom_scenes/NoticeBoardCard.tsx"),
            "illustrations/NoticeBoardCard"
        );
        assert_eq!(
            normalize_illustration_id("illustrations/diagrams/flow.png"),
            "illustrations/diagrams/flow.png"
        );
        assert_eq!(
            normalize_ai_image_id("imeji-images/img_cafe.png"),
            "ai_images/img_cafe.png"
        );
        assert_eq!(normalize_sfx_id("sfx_chime_open"), "sfx/sfx_chime_open");
    }

    #[test]
    fn extracts_enforce_lesson_and_catches_layer2_missing_and_min_res() {
        let tmp = TempDir::new("case");
        let lesson = tmp.path();
        fs::create_dir_all(lesson.join("blender_shots")).expect("mkdir blender");
        fs::create_dir_all(lesson.join("illustrations")).expect("mkdir illus");
        fs::create_dir_all(lesson.join("build")).expect("mkdir build");

        fs::write(lesson.join("blender_shots/b0_hook.json"), "{}").expect("write shot");
        fs::write(
            lesson.join("illustrations/ok.png"),
            minimal_png_bytes(512, 512),
        )
        .expect("write ok png");
        fs::write(
            lesson.join("illustrations/tiny.png"),
            minimal_png_bytes(64, 64),
        )
        .expect("write tiny png");

        let sb = serde_json::json!({
            "lesson_id": "demo",
            "bgm": "lyria_test.mp3",
            "asset_contract": {
                "blender_shots": ["b0_hook"],
                "ai_images": ["img_s01.png"],
                "illustrations": ["ok.png"],
                "sfx_cues": ["sfx_ping"]
            },
            "scenes": [
                {
                    "scene_id": "s01",
                    "background": "imeji-images/img_s01.png",
                    "image_prompt": "cafe",
                    "sfx_prompts": ["sfx_ping"]
                }
            ]
        });
        fs::write(
            lesson.join("storyboard.json"),
            serde_json::to_string_pretty(&sb).expect("json"),
        )
        .expect("write sb");
        fs::write(
            lesson.join("visuals.toml"),
            "schema = \"izumi.visuals.toml/1\"\n[[scene]]\ncall = \"vn\"\ncue = 0\nbg = \"illustrations/ok.png\"\n",
        )
        .expect("write toml");

        let missing_img = lesson.join("build/missing_ai.png");
        let ok_sfx = lesson.join("build/ok_sfx.ogg");
        fs::write(&ok_sfx, b"OggS").expect("write ok sfx");
        let manifest = serde_json::json!({
            "images": {
                "s01": [{
                    "asset_id": "img_s01",
                    "disk_path": missing_img.display().to_string(),
                    "prompt": "cafe"
                }]
            },
            "sfx": {
                "s01": [{
                    "key": "s01_sfx_0",
                    "disk_path": ok_sfx.display().to_string(),
                    "prompt": "sfx_ping"
                }]
            }
        });
        fs::write(
            lesson.join("build/assets2b_manifest.json"),
            serde_json::to_string_pretty(&manifest).expect("manifest json"),
        )
        .expect("write manifest");

        let extracted = extract_lesson_assets(lesson, 256, 256).expect("extract");
        assert_eq!(extracted.mode, LessonAssetMode::Enforce);
        assert_eq!(extracted.inventory.blender_shots, 1);
        assert_eq!(extracted.inventory.ai_images_generated, 1);
        assert_eq!(extracted.inventory.sfx_cues, 1);
        assert!(extracted.inventory.has_bgm_mood);
        assert_eq!(
            extracted.expected_contract.blender_shots,
            vec!["blender_shots/b0_hook"]
        );
        assert_eq!(
            extracted.delivered_contract.blender_shots,
            vec!["blender_shots/b0_hook"]
        );
        assert!(extracted
            .layer2_errors
            .iter()
            .any(|e| e.contains("LAYER2_MIN_RES_FAILED")));
        assert!(extracted
            .layer2_errors
            .iter()
            .any(|e| e.contains("LAYER2_ASSET_MISSING")));
    }

    #[test]
    fn legacy_lesson_with_director_plan_is_exempt() {
        let tmp = TempDir::new("legacy_director");
        let lesson = tmp.path();
        fs::write(lesson.join("director_plan.json"), "{}").expect("write director_plan");
        fs::write(lesson.join("storyboard.json"), "{}").expect("write sb");

        let extracted = extract_lesson_assets(lesson, 256, 256).expect("extract");
        assert_eq!(extracted.mode, LessonAssetMode::LegacyExempt);
        assert!(extracted.layer2_errors.is_empty());
    }

    /// `imeji_assets.json` only knows `img_<hash>` IDs; the contract holds file names.
    #[test]
    fn maps_imeji_manifest_images_onto_contract_file_names() {
        let tmp = TempDir::new("imeji_mapping");
        let lesson = tmp.path();
        let images = lesson.join("assets/images");
        fs::create_dir_all(&images).expect("mkdir images");
        fs::create_dir_all(lesson.join("build")).expect("mkdir build");
        for name in ["img_a.png", "img_b.png", "ai_01_hall.png"] {
            fs::write(images.join(name), minimal_png_bytes(512, 512)).expect("write png");
        }

        let sb = serde_json::json!({
            "asset_contract": { "ai_images": ["ai_01_hall.png", "ai_02_bridge.png"] },
            "scenes": [
                { "scene_id": "s02", "background": "scenes/a.webp", "image_prompt": "hall" },
                { "scene_id": "s06", "background": "scenes/b.webp", "image_prompt": "bridge" }
            ]
        });
        fs::write(lesson.join("storyboard.json"), sb.to_string()).expect("write sb");
        fs::write(
            lesson.join("visuals.toml"),
            "[[scene]]\ncall = \"vn\"\nbg = \"imeji-images/ai_01_hall.png\"\n",
        )
        .expect("write toml");
        let entry = |id: &str| {
            serde_json::json!([{
                "asset_id": id,
                "disk_path": images.join(format!("{id}.png")).display().to_string()
            }])
        };
        let manifest = serde_json::json!({
            "images": { "s02": entry("img_a"), "s06": entry("img_b") }
        });
        fs::write(lesson.join("build/imeji_assets.json"), manifest.to_string())
            .expect("write manifest");

        let extracted = extract_lesson_assets(lesson, 256, 256).expect("extract");
        let expected = &extracted.expected_contract.ai_images;
        let delivered = &extracted.delivered_contract.ai_images;
        assert!(
            expected.iter().all(|id| delivered.contains(id)),
            "{delivered:?}"
        );
        assert!(crate::scorecard::check_asset_contract(
            &extracted.expected_contract,
            &extracted.delivered_contract
        )
        .is_empty());

        // A scene the manifest never rendered, with no file on disk, stays dropped.
        let manifest = serde_json::json!({ "images": { "s02": entry("img_a") } });
        fs::write(lesson.join("build/imeji_assets.json"), manifest.to_string())
            .expect("rewrite manifest");
        let extracted = extract_lesson_assets(lesson, 256, 256).expect("extract");
        let drops = crate::scorecard::check_asset_contract(
            &extracted.expected_contract,
            &extracted.delivered_contract,
        );
        assert_eq!(drops.len(), 1);
        assert_eq!(drops[0].asset_id, "ai_images/ai_02_bridge.png");
    }
}
