//! Băm nội dung cảnh (port `scene_cache.py`: `compute_scene_hash`, `compute_scene_fingerprint`,
//! `compute_audio_segment_hash`). Đối chiếu từng byte với `tests/scene_cache_parity/golden.json`.

use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

use super::canonical::canonical_json;

/// Khóa phiên bản của scene_cache.py. Golden dùng giá trị này; sản xuất dùng băm nội dung (xem `renderer_fingerprint`).
pub const LEGACY_RENDERER_VERSION: &str = "v1";
pub const DEFAULT_FPS: i64 = 30;
pub const TRANSITION_SEC: f64 = 0.5;

/// Khóa không tính vào băm (metadata biên tập, không ảnh hưởng pixel).
const IGNORED_SCENE_KEYS: [&str; 5] = ["cue", "until_cue", "anchor", "anchor_end", "sfx"];

/// Số giây → mili giây, làm tròn half-even như `int(round(sec * 1000))` của Python.
pub fn ms(sec: f64) -> i64 {
    (sec * 1000.0).round_ties_even() as i64
}

pub fn sha256_hex(text: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(text.as_bytes());
    hex::encode(hasher.finalize())
}

/// `extract_outfit_id`: `izumi-layers:office:smile` → `office`; còn lại theo `izumi[-_/]<id>`.
pub fn extract_outfit_id(scene: &Map<String, Value>) -> String {
    let Some(sprite) = scene.get("sprite").and_then(Value::as_str) else {
        return String::new();
    };
    let s = sprite.trim();
    if s.is_empty() {
        return String::new();
    }
    if let Some(rest) = s.strip_prefix("izumi-layers:") {
        // Python: `s.split(":")[1]`, tức phần ngay sau `izumi-layers:`.
        return rest.split(':').next().unwrap_or("").to_string();
    }
    match find_izumi_id(s) {
        Some(id) => id.to_string(),
        None => s.to_string(),
    }
}

/// Tương đương `re.search(r"izumi[-_/]([a-z0-9_-]+)", s, re.IGNORECASE)`.
fn find_izumi_id(s: &str) -> Option<&str> {
    let lower = s.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut start = 0;
    while let Some(pos) = lower[start..].find("izumi") {
        let at = start + pos;
        let after = at + "izumi".len();
        if after < bytes.len() && matches!(bytes[after], b'-' | b'_' | b'/') {
            let id_start = after + 1;
            let id_len = bytes[id_start..]
                .iter()
                .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b == b'-')
                .count();
            if id_len > 0 {
                return Some(&s[id_start..id_start + id_len]);
            }
        }
        start = at + 1;
    }
    None
}

/// `extract_bg_id`: `background` đã cắt khoảng trắng, hoặc rỗng.
pub fn extract_bg_id(scene: &Map<String, Value>) -> String {
    scene
        .get("background")
        .and_then(Value::as_str)
        .map(|s| s.trim().to_string())
        .unwrap_or_default()
}

/// Thuộc tính hình ảnh của cảnh: bỏ khóa biên tập và giá trị null ở cấp cao nhất (`scene_visual_payload`).
pub fn scene_visual_payload(scene: &Map<String, Value>) -> Map<String, Value> {
    scene
        .iter()
        .filter(|(k, v)| !IGNORED_SCENE_KEYS.contains(&k.as_str()) && !v.is_null())
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

/// Băm TSX và `custom-kit.ts` cho cảnh `custom_scene` (`_custom_scene_source_hashes`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomSources {
    pub kit_sha256: Option<String>,
    pub tsx_sha256: Option<String>,
}

/// Payload hình ảnh kèm băm mã nguồn custom (nếu có), đúng thứ tự khóa của Python.
pub fn component_props(
    scene: &Map<String, Value>,
    custom: Option<&CustomSources>,
) -> Map<String, Value> {
    let mut payload = scene_visual_payload(scene);
    if let Some(custom) = custom {
        if let Some(kit) = &custom.kit_sha256 {
            payload.insert("_custom_kit_sha256".into(), Value::String(kit.clone()));
        }
        if let Some(tsx) = &custom.tsx_sha256 {
            payload.insert("_custom_tsx_sha256".into(), Value::String(tsx.clone()));
        }
    }
    payload
}

/// `compute_audio_segment_hash` cho một lát cue (nhánh `cues_slice`).
pub fn audio_segment_hash(cues: &[Map<String, Value>]) -> String {
    let base_start = cues.first().map(|c| num(c, "start")).unwrap_or(0.0);
    let payload: Vec<Value> = cues
        .iter()
        .map(|c| {
            let translation = c.get("translation").map(py_str).unwrap_or_default();
            serde_json::json!({
                "rel_start_ms": ms(num(c, "start") - base_start),
                "rel_end_ms": ms(num(c, "end") - base_start),
                "text": c.get("text").map(py_str).unwrap_or_default(),
                // `str(c.get("translation", "") or "")`: giá trị falsy thành chuỗi rỗng.
                "translation": if truthy(c.get("translation")) { translation } else { String::new() },
            })
        })
        .collect();
    let payload = Value::Array(payload);
    sha256_hex(&canonical_json(&payload))[..16].to_string()
}

/// `compute_scene_fingerprint`: 16 ký tự đầu của băm payload hình ảnh (kèm băm mã nguồn custom nếu có).
pub fn scene_fingerprint(scene: &Map<String, Value>, custom: Option<&CustomSources>) -> String {
    let payload = Value::Object(component_props(scene, custom));
    sha256_hex(&canonical_json(&payload))[..16].to_string()
}

/// Đầu vào của `compute_scene_hash`; trường tên giống tham số Python.
pub struct SceneHashInput<'a> {
    pub scene: &'a Map<String, Value>,
    pub aspect_ratio: &'a str,
    pub duration_frames: i64,
    pub audio_segment_hash: &'a str,
    pub beats: &'a [f64],
    pub captions: &'a [Value],
    pub next_scene_fingerprint: &'a str,
    pub transition_index: i64,
    pub pan_parity: i64,
    pub fps: i64,
    pub renderer_version: &'a str,
    pub custom: Option<&'a CustomSources>,
}

/// `SceneHash` đầy đủ (SHA-256 hex, 64 ký tự) của một đoạn cảnh.
pub fn scene_hash(input: &SceneHashInput<'_>) -> String {
    let beats_ms: Vec<Value> = input.beats.iter().map(|b| Value::from(ms(*b))).collect();
    let payload = serde_json::json!({
        "aspect_ratio": input.aspect_ratio,
        "audio_segment_hash": input.audio_segment_hash,
        "beats_ms": beats_ms,
        "bg_id": extract_bg_id(input.scene),
        "captions": input.captions,
        "component_props": component_props(input.scene, input.custom),
        "duration_frames": input.duration_frames,
        "fps": input.fps,
        "next_scene_fingerprint": input.next_scene_fingerprint,
        "outfit_id": extract_outfit_id(input.scene),
        "pan_parity": input.pan_parity,
        "renderer_version": input.renderer_version,
        "transition_index": input.transition_index,
    });
    sha256_hex(&canonical_json(&payload))
}

/// `int(x)` của Python cho khóa số trong JSON; thiếu hoặc không phải số thì `default`.
pub fn py_int(value: Option<&Value>, default: i64) -> i64 {
    match value {
        Some(Value::Number(n)) => n.as_f64().map(|f| f.trunc() as i64).unwrap_or(default),
        Some(Value::Bool(b)) => i64::from(*b),
        _ => default,
    }
}

fn num(map: &Map<String, Value>, key: &str) -> f64 {
    map.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

/// `str(v)` của Python cho giá trị JSON; `None` thành chữ `None`.
fn py_str(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "None".to_string(),
        Value::Bool(true) => "True".to_string(),
        Value::Bool(false) => "False".to_string(),
        other => canonical_json(other),
    }
}

fn truthy(value: Option<&Value>) -> bool {
    match value {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
    }
}
