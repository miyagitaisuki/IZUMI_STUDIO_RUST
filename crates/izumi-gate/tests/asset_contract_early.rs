//! Integration tests cho việc chặn sớm lỗi lệch `asset_contract` ở Gate 2 (director) và Gate 3
//! (coder), cộng với các ca biên của `asset_extract` / `scorecard`.
//!
//! Mục tiêu: lỗi lệch hợp đồng (scene_id thay vì tên component, mã SFX thay vì prompt, tài sản
//! khai báo nhưng không có file) phải lộ ra ngay khi chạy gate, không đợi build + render xong mới
//! vỡ `gate score` 0/100.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{json, Value};

use izumi_gate::asset_extract::{
    extract_lesson_assets, DEFAULT_MIN_IMAGE_HEIGHT, DEFAULT_MIN_IMAGE_WIDTH,
};
use izumi_gate::coder::run_coder_gate;
use izumi_gate::director::run_director_gate;
use izumi_gate::scorecard::{check_asset_contract, AssetContract};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir_name = format!("izumi_gate_contract_{label}_{}_{id}", std::process::id());
        let path = std::env::temp_dir().join(dir_name);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn write(&self, rel: &str, content: &str) {
        let path = self.path.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent dir");
        }
        fs::write(&path, content).expect("write fixture file");
    }

    fn write_json(&self, rel: &str, value: &Value) {
        self.write(rel, &serde_json::to_string_pretty(value).expect("json"));
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

const SFX_A: &str =
    "dramatic typhoon news opening sting with deep wind swell and alert chime, 0.8s";
const SFX_B: &str = "warm gentle outro chime with soft fade, 1.0s";

/// Storyboard tối thiểu nhưng đúng hình dạng file thật: `asset_contract` + `scenes[]` với
/// `main_component` (template) và `sfx_prompts`.
fn storyboard(illustrations: Value, sfx_cues: Value, scenes: Vec<Value>) -> Value {
    json!({
        "lesson_id": "test-contract",
        "level": "N2",
        "profile": "japanese_lesson_v1",
        "lane": "creative",
        "aspect": "16:9",
        "title": "Bài test hợp đồng tài sản",
        "asset_contract": {
            "blender_shots": [],
            "ai_images": [],
            "illustrations": illustrations,
            "sfx_cues": sfx_cues,
        },
        "scenes": scenes,
    })
}

fn custom_scene(scene_id: &str, component: &str, sfx: &[&str]) -> Value {
    json!({
        "scene_id": scene_id,
        "main_component": "custom_scene",
        "custom_component": component,
        "sfx_prompts": sfx,
        "cue_start": 1,
        "cue_end": 2,
    })
}

fn visuals_toml(components: &[&str]) -> String {
    let mut out = String::from("[intro]\ntitle = \"Bài test\"\n\n");
    for (idx, comp) in components.iter().enumerate() {
        out.push_str(&format!(
            "[[scene]]\nid = \"s{idx}\"\ncall = \"custom_scene\"\ncomponent = \"{comp}\"\n\n"
        ));
    }
    out
}

fn codes(report: &izumi_gate::report::GateReport) -> Vec<String> {
    report.violations.iter().map(|v| v.code.clone()).collect()
}

fn contract_codes(report: &izumi_gate::report::GateReport) -> Vec<String> {
    codes(report)
        .into_iter()
        .filter(|c| c.starts_with("DIR_ASSET_CONTRACT") || c.starts_with("CODER_ASSET_CONTRACT"))
        .collect()
}

// ---------------------------------------------------------------- Director (Gate 2)

#[test]
fn director_accepts_consistent_contract() {
    let dir = TempDir::new("dir_ok");
    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    dir.write_json(
        "storyboard.json",
        &storyboard(
            json!(["UsedCard"]),
            json!([SFX_A]),
            vec![custom_scene("s1", "UsedCard", &[SFX_A])],
        ),
    );

    let report = run_director_gate(dir.path(), false);
    assert!(
        contract_codes(&report).is_empty(),
        "hợp đồng nhất quán không được báo lỗi, nhận: {:?}",
        contract_codes(&report)
    );
}

#[test]
fn director_flags_scene_ids_used_as_illustrations() {
    // Đúng lỗi đã gặp ở try-n2-30-36: liệt scene_id thay vì tên component .tsx.
    let dir = TempDir::new("dir_scene_ids");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write_json(
        "storyboard.json",
        &storyboard(
            json!(["s02_custom_typhoon_pattern_map"]),
            json!([SFX_A]),
            vec![custom_scene(
                "s02_custom_typhoon_pattern_map",
                "UsedCard",
                &[SFX_A],
            )],
        ),
    );

    let report = run_director_gate(dir.path(), false);
    assert!(
        codes(&report).contains(&"DIR_ASSET_CONTRACT_INVALID".to_string()),
        "phải báo INVALID cho illustration không có file thật, nhận: {:?}",
        codes(&report)
    );
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.message.contains("s02_custom_typhoon_pattern_map")),
        "thông điệp phải nêu rõ định danh sai"
    );
}

#[test]
fn director_flags_declared_component_not_used_by_any_scene() {
    let dir = TempDir::new("dir_unused");
    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write(
        "custom_scenes/UnusedCard.tsx",
        "export default () => null;\n",
    );
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    dir.write_json(
        "storyboard.json",
        &storyboard(
            json!(["UsedCard", "UnusedCard"]),
            json!([SFX_A]),
            vec![custom_scene("s1", "UsedCard", &[SFX_A])],
        ),
    );

    let report = run_director_gate(dir.path(), false);
    let mismatch: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.code == "DIR_ASSET_CONTRACT_MISMATCH")
        .collect();
    assert_eq!(
        mismatch.len(),
        1,
        "chỉ UnusedCard lệch, nhận: {:?}",
        codes(&report)
    );
    assert!(mismatch[0].message.contains("UnusedCard"));
}

#[test]
fn director_flags_sfx_codes_instead_of_prompts() {
    // Đúng lỗi thứ hai ở try-n2-30-36: `sfx_cues` ghi mã rút gọn thay vì prompt nguyên văn.
    let dir = TempDir::new("dir_sfx_codes");
    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    dir.write_json(
        "storyboard.json",
        &storyboard(
            json!(["UsedCard"]),
            json!(["sfx_01_news_jingle"]),
            vec![custom_scene("s1", "UsedCard", &[SFX_A])],
        ),
    );

    let report = run_director_gate(dir.path(), false);
    let mismatch: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.code == "DIR_ASSET_CONTRACT_MISMATCH")
        .collect();
    assert_eq!(
        mismatch.len(),
        2,
        "một chiều thiếu cue khai báo, một chiều cue thừa, nhận: {:?}",
        codes(&report)
    );
}

#[test]
fn director_flags_sfx_prompt_missing_from_contract() {
    let dir = TempDir::new("dir_sfx_missing_decl");
    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    dir.write_json(
        "storyboard.json",
        &storyboard(
            json!(["UsedCard"]),
            json!([SFX_A]),
            vec![
                custom_scene("s1", "UsedCard", &[SFX_A]),
                custom_scene("s2", "UsedCard", &[SFX_B]),
            ],
        ),
    );

    let report = run_director_gate(dir.path(), false);
    assert!(
        report.violations.iter().any(|v| {
            v.code == "DIR_ASSET_CONTRACT_MISMATCH" && v.message.contains("outro chime")
        }),
        "phải báo cue dùng trong cảnh nhưng chưa khai báo, nhận: {:?}",
        codes(&report)
    );
}

#[test]
fn director_skips_contract_rules_without_asset_contract() {
    let dir = TempDir::new("dir_no_contract");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    dir.write_json(
        "storyboard.json",
        &json!({
            "lesson_id": "legacy-shape",
            "scenes": [{"scene_id": "s1", "main_component": "custom_scene"}],
        }),
    );

    let report = run_director_gate(dir.path(), false);
    assert!(
        contract_codes(&report).is_empty(),
        "không có asset_contract thì không áp luật hợp đồng, nhận: {:?}",
        contract_codes(&report)
    );
}

// ---------------------------------------------------------------- Coder (Gate 3)

#[test]
fn coder_flags_missing_illustration_file_before_render() {
    let dir = TempDir::new("coder_missing_illus");
    dir.write("visuals.toml", &visuals_toml(&["GhostCard"]));
    dir.write_json(
        "storyboard.json",
        &storyboard(
            json!(["GhostCard"]),
            json!([]),
            vec![custom_scene("s1", "GhostCard", &[])],
        ),
    );

    let report = run_coder_gate(dir.path(), false, None);
    let early: Vec<_> = report
        .violations
        .iter()
        .filter(|v| v.code == "CODER_ASSET_CONTRACT_EARLY")
        .collect();
    assert!(
        early.iter().any(|v| v.message.contains("illustration")),
        "phải báo sớm thiếu illustration trước khi render, nhận: {:?}",
        codes(&report)
    );
}

#[test]
fn coder_skips_ai_images_before_manifest_exists() {
    let dir = TempDir::new("coder_no_manifest");
    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    let mut sb = storyboard(
        json!(["UsedCard"]),
        json!([]),
        vec![custom_scene("s1", "UsedCard", &[])],
    );
    sb["asset_contract"]["ai_images"] = json!(["ai_images/ai_01_news_studio"]);
    dir.write_json("storyboard.json", &sb);

    let report = run_coder_gate(dir.path(), false, None);
    assert!(
        !report
            .violations
            .iter()
            .any(|v| v.code == "CODER_ASSET_CONTRACT_EARLY" && v.message.contains("ai_image")),
        "chưa có manifest 2B thì không được báo oan ai_image, nhận: {:?}",
        codes(&report)
    );
}

#[test]
fn coder_checks_ai_images_once_manifest_present() {
    let dir = TempDir::new("coder_with_manifest");
    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    let mut sb = storyboard(
        json!(["UsedCard"]),
        json!([]),
        vec![custom_scene("s1", "UsedCard", &[])],
    );
    sb["asset_contract"]["ai_images"] = json!(["ai_images/ai_01_news_studio"]);
    dir.write_json("storyboard.json", &sb);
    dir.write_json(
        "build/imeji_assets.json",
        &json!({
            "images": {
                "s1": [{
                    "asset_id": "img_unrelated",
                    "disk_path": "does/not/exist.png",
                    "remotion_src": "imeji-images/img_unrelated.png"
                }]
            },
            "sfx": {}
        }),
    );

    let report = run_coder_gate(dir.path(), false, None);
    assert!(
        report
            .violations
            .iter()
            .any(|v| v.code == "CODER_ASSET_CONTRACT_EARLY" && v.message.contains("ai_image")),
        "có manifest thì phải đối chiếu ai_image, nhận: {:?}",
        codes(&report)
    );
}

#[test]
fn coder_skips_legacy_exempt_lessons() {
    // LegacyExempt = có director_plan.*, không có visuals.toml → ngoài phạm vi enforce.
    let dir = TempDir::new("coder_legacy");
    dir.write(
        "director_plan.json",
        "{\"lane\":\"creative\",\"scenes\":[]}",
    );
    let mut sb = storyboard(
        json!(["GhostCard"]),
        json!([]),
        vec![custom_scene("s1", "GhostCard", &[])],
    );
    sb["asset_contract"]["ai_images"] = json!(["ai_images/ai_01_news_studio"]);
    dir.write_json("storyboard.json", &sb);

    let report = run_coder_gate(dir.path(), false, None);
    assert!(
        !report
            .violations
            .iter()
            .any(|v| v.code.starts_with("CODER_ASSET_CONTRACT")),
        "lesson legacy phải được miễn, nhận: {:?}",
        codes(&report)
    );
}

// ---------------------------------------------------------------- asset_extract

#[test]
fn sfx_key_is_accepted_only_when_file_exists_on_disk() {
    let dir = TempDir::new("sfx_key_fallback");
    let real_sfx = dir.path().join("build/real_sfx.ogg");
    fs::create_dir_all(real_sfx.parent().expect("parent")).expect("mkdir");
    fs::write(&real_sfx, b"OggS").expect("write sfx");
    let real_sfx_str = real_sfx.display().to_string();

    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    dir.write_json(
        "storyboard.json",
        &storyboard(
            json!(["UsedCard"]),
            json!(["sfx/card_open"]),
            vec![custom_scene("s1", "UsedCard", &[])],
        ),
    );
    dir.write_json(
        "build/imeji_assets.json",
        &json!({
            "images": {},
            "sfx": {
                "s1": [{
                    "asset_id": "aud_ok",
                    "key": "card_open",
                    "disk_path": real_sfx_str,
                }]
            }
        }),
    );

    let extracted = extract_lesson_assets(
        dir.path(),
        DEFAULT_MIN_IMAGE_WIDTH,
        DEFAULT_MIN_IMAGE_HEIGHT,
    )
    .expect("extract assets");
    assert!(
        extracted
            .delivered_contract
            .sfx_cues
            .iter()
            .any(|id| id == "sfx/card_open"),
        "file thật tồn tại thì nhận `key` để không drop oan, nhận: {:?}",
        extracted.delivered_contract.sfx_cues
    );
}

#[test]
fn sfx_without_prompt_or_file_stays_fail_closed() {
    let dir = TempDir::new("sfx_key_missing_file");
    dir.write("custom_scenes/UsedCard.tsx", "export default () => null;\n");
    dir.write("visuals.toml", &visuals_toml(&["UsedCard"]));
    dir.write_json(
        "storyboard.json",
        &storyboard(
            json!(["UsedCard"]),
            json!(["sfx/card_open"]),
            vec![custom_scene("s1", "UsedCard", &[])],
        ),
    );
    dir.write_json(
        "build/imeji_assets.json",
        &json!({
            "images": {},
            "sfx": {
                "s1": [{
                    "asset_id": "aud_missing",
                    "key": "card_open",
                    "disk_path": "does/not/exist.ogg",
                }]
            }
        }),
    );

    let extracted = extract_lesson_assets(
        dir.path(),
        DEFAULT_MIN_IMAGE_WIDTH,
        DEFAULT_MIN_IMAGE_HEIGHT,
    )
    .expect("extract assets");
    assert!(
        !extracted
            .delivered_contract
            .sfx_cues
            .iter()
            .any(|id| id == "sfx/card_open"),
        "file không tồn tại thì giữ fail-closed, nhận: {:?}",
        extracted.delivered_contract.sfx_cues
    );
    assert!(
        extracted
            .layer2_errors
            .iter()
            .any(|e| e.contains("LAYER2_ASSET_MISSING")),
        "phải ghi lỗi Layer-2 cho file thiếu, nhận: {:?}",
        extracted.layer2_errors
    );
}

// ---------------------------------------------------------------- scorecard detail

#[test]
fn contract_drop_detail_lists_delivered_assets() {
    let expected = AssetContract {
        illustrations: vec!["illustrations/GhostCard".to_string()],
        ..AssetContract::default()
    };
    let delivered = AssetContract {
        illustrations: vec!["illustrations/OtherCard".to_string()],
        ..AssetContract::default()
    };

    let drops = check_asset_contract(&expected, &delivered);
    assert_eq!(drops.len(), 1);
    assert!(
        drops[0].detail.contains("illustrations/OtherCard"),
        "detail phải liệt kê tài sản đã giao để dễ đối chiếu, nhận: {}",
        drops[0].detail
    );
    assert!(
        drops[0].detail.contains("delivered_contract.json"),
        "detail phải nhắc kiểm tra expected vs delivered_contract, nhận: {}",
        drops[0].detail
    );
}
