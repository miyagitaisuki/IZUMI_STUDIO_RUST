//! Integration tests for Izumi Quality Engine PR Q1 (`rubric.rs` + `scorecard.rs`).

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use izumi_gate::rubric::{builtin_profile_names, load_rubric, parse_rubric_toml, RubricMode};
use izumi_gate::scorecard::{
    check_asset_contract, evaluate_media_budget, evaluate_scorecard, render_scorecard_markdown,
    AssetContract, AssetInventory, ScoreVerdict,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir_name = format!("izumi_gate_q1_{label}_{}_{id}", std::process::id());
        let path = std::env::temp_dir().join(dir_name);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[test]
fn loads_all_four_builtin_rubric_profiles() {
    for name in builtin_profile_names() {
        let prof = load_rubric(name, None).expect("load built-in rubric");
        assert_eq!(prof.name, *name);
        let sum: u32 = prof.pillars.values().map(|p| p.weight).sum();
        assert_eq!(sum, 100, "pillar weights must sum to 100 for {name}");
    }
    let exp = load_rubric("experimental", None).expect("experimental");
    assert_eq!(exp.mode, RubricMode::Advisory);
}

#[test]
fn japanese_lesson_catches_lazy_ai_across_all_four_asset_layers() {
    let rubric = load_rubric("japanese_lesson_v1", None).expect("jp rubric");
    let lazy = AssetInventory {
        duration_secs: 360,
        total_scenes: 10,
        illustrated_scenes: 2,  // 20% < 50%
        blender_shots: 0,       // < 1
        ai_images_generated: 0, // < 2
        total_image_refs: 10,
        unique_image_refs: 2, // 80% reuse > 35%
        sfx_cues: 0,          // < 3
        has_bgm_mood: false,
        blender_exempt: false,
    };
    let violations = evaluate_media_budget(&rubric, &lazy);
    let codes: Vec<&str> = violations.iter().map(|v| v.code.as_str()).collect();
    assert!(codes.contains(&"MEDIA_BLENDER_UNDER_BUDGET"));
    assert!(codes.contains(&"MEDIA_AI_IMAGE_UNDER_BUDGET"));
    assert!(codes.contains(&"MEDIA_IMAGE_REUSE_TOO_HIGH"));
    assert!(codes.contains(&"MEDIA_TEXT_ONLY_TOO_HIGH"));
    assert!(codes.contains(&"MEDIA_SFX_UNDER_BUDGET"));
    assert!(codes.contains(&"MEDIA_BGM_MOOD_MISSING"));

    // Rich lesson passes with 0 violations
    let rich = AssetInventory {
        duration_secs: 360,
        total_scenes: 10,
        illustrated_scenes: 7,
        blender_shots: 1,
        ai_images_generated: 3,
        total_image_refs: 10,
        unique_image_refs: 8,
        sfx_cues: 4,
        has_bgm_mood: true,
        blender_exempt: false,
    };
    assert!(evaluate_media_budget(&rubric, &rich).is_empty());
}

#[test]
fn personal_memory_pet_allows_zero_blender_and_zero_ai_images() {
    let rubric = load_rubric("personal_memory_pet", None).expect("pet rubric");
    let pet_video = AssetInventory {
        duration_secs: 300,
        total_scenes: 12,
        illustrated_scenes: 12,
        blender_shots: 0,
        ai_images_generated: 0,
        total_image_refs: 12,
        unique_image_refs: 12,
        sfx_cues: 0,
        has_bgm_mood: true,
        blender_exempt: false,
    };
    assert!(evaluate_media_budget(&rubric, &pet_video).is_empty());
}

#[test]
fn asset_contract_catches_dropped_assets_across_all_four_layers() {
    let expected = AssetContract {
        blender_shots: vec![
            "b0_business_desk_mail".to_string(),
            "b0_business_desk_mail".to_string(),
        ],
        ai_images: vec!["scene_office_morning".to_string()],
        illustrations: vec!["illus_email_structure".to_string()],
        sfx_cues: vec!["sfx_chime_keypoint".to_string()],
    };
    let delivered = AssetContract {
        blender_shots: vec![],
        ai_images: vec!["scene_office_morning".to_string()],
        illustrations: vec![],
        sfx_cues: vec![],
    };
    let drops = check_asset_contract(&expected, &delivered);
    assert_eq!(drops.len(), 3);
    assert!(drops
        .iter()
        .all(|d| d.code == "CODER_ASSET_CONTRACT_DROPPED"));
    let kinds: Vec<&str> = drops.iter().map(|d| d.kind.as_str()).collect();
    assert!(kinds.contains(&"blender_3d"));
    assert!(kinds.contains(&"illustration"));
    assert!(kinds.contains(&"audio_sfx"));
}

#[test]
fn scorecard_enforces_pillar_fail_floor_and_advisory_mode() {
    let jp = load_rubric("japanese_lesson_v1", None).expect("jp");
    // Total = 82 >= 80, but art_and_audio_fit = 14 < min_score 18 -> FAIL (điểm liệt!)
    let mut scores = BTreeMap::new();
    scores.insert("pedagogy_structure".to_string(), (20, vec![]));
    scores.insert("media_richness_assets".to_string(), (28, vec![]));
    scores.insert(
        "art_and_audio_fit".to_string(),
        (14, vec!["ảnh AI lệch tông".to_string()]),
    );
    scores.insert("technical_polish".to_string(), (20, vec![]));

    let card = evaluate_scorecard(&jp, &scores, true, vec![], vec![]);
    assert_eq!(card.total_score, 82);
    assert_eq!(card.verdict, ScoreVerdict::Fail);
    assert!(render_scorecard_markdown(&card).contains("LIỆT"));

    // Advisory profile (`experimental`) yields Advisory instead of Fail when technical passes
    let exp = load_rubric("experimental", None).expect("exp");
    let mut exp_scores = BTreeMap::new();
    exp_scores.insert("creative_direction".to_string(), (20, vec![]));
    exp_scores.insert("technical_polish".to_string(), (40, vec![]));
    let adv = evaluate_scorecard(&exp, &exp_scores, true, vec![], vec![]);
    assert_eq!(adv.verdict, ScoreVerdict::Advisory);
}

#[test]
fn disk_override_and_fail_closed_validation() {
    let tmp = TempDir::new("disk_override");
    let custom = r#"
name = "japanese_lesson_v2"
version = "2.0"
mode = "enforce"
min_total_score = 85

[pillars.pedagogy_structure]
weight = 50
min_score = 35

[pillars.art_and_audio_fit]
weight = 50
min_score = 40
"#;
    fs::write(tmp.path.join("japanese_lesson_v2.toml"), custom).expect("write v2");
    let loaded = load_rubric("japanese_lesson_v2", Some(&tmp.path)).expect("load v2");
    assert_eq!(loaded.version, "2.0");
    assert_eq!(loaded.min_total_score, 85);

    // Filename/name mismatch rejected fail-closed
    fs::write(tmp.path.join("wrong_alias.toml"), custom).expect("write alias");
    assert!(load_rubric("wrong_alias", Some(&tmp.path)).is_err());

    // Invalid weight sum (!= 100) rejected fail-closed
    let bad_weight = custom.replace("weight = 50\nmin_score = 40", "weight = 40\nmin_score = 30");
    assert!(parse_rubric_toml(&bad_weight).is_err());

    // min_total_score > 100 rejected fail-closed
    let bad_total = custom.replace("min_total_score = 85", "min_total_score = 105");
    assert!(parse_rubric_toml(&bad_total).is_err());

    // Out-of-range ratio (> 1.0) rejected fail-closed
    let bad_ratio = format!("{custom}\n[media_richness_budget]\nmax_image_reuse_ratio = 1.5\n");
    assert!(parse_rubric_toml(&bad_ratio).is_err());

    // Unknown TOML key typo rejected fail-closed (`deny_unknown_fields`)
    let bad_typo = format!("{custom}\n[media_richness_budget]\nmin_blendar_shots = 2\n");
    assert!(parse_rubric_toml(&bad_typo).is_err());

    // Empty pillars rejected fail-closed
    let no_pillars = r#"
name = "empty_pillars"
version = "1.0"
mode = "enforce"
min_total_score = 0
"#;
    assert!(parse_rubric_toml(no_pillars).is_err());
}

#[test]
fn ratio_clamping_and_zero_scene_budget_guard() {
    let weird = AssetInventory {
        duration_secs: 300,
        total_scenes: 5,
        illustrated_scenes: 9,
        ..Default::default()
    };
    assert!((weird.illustrated_scene_ratio() - 1.0).abs() < 1e-9);

    let jp = load_rubric("japanese_lesson_v1", None).expect("jp");
    let empty_scenes = AssetInventory {
        duration_secs: 300,
        total_scenes: 0,
        illustrated_scenes: 0,
        ..Default::default()
    };
    let violations = evaluate_media_budget(&jp, &empty_scenes);
    assert!(violations
        .iter()
        .any(|v| v.code == "MEDIA_TEXT_ONLY_TOO_HIGH"));
}

#[test]
fn coder_gate_accepts_visuals_toml_and_rejects_invalid_overlay() {
    let tmp = TempDir::new("coder_toml");
    let ok_toml = r#"
schema = "izumi.visuals.toml/1"

[[scene]]
call = "vn"
cue = 0
until = 1
bg = "OFFICE"
overlay = "god_ray"

[[scene]]
call = "custom_scene"
id = "s2"
component = "Demo"
span = [2, 3]
overlay = "shutter_flash"
"#;
    fs::write(tmp.path.join("visuals.toml"), ok_toml).expect("write ok toml");
    let rep = izumi_gate::run_coder_gate(&tmp.path, false, None);
    assert!(
        !rep.violations
            .iter()
            .any(|v| v.code == "CODER_EMPTY_SCENES"),
        "visuals.toml must not trigger CODER_EMPTY_SCENES: {:?}",
        rep.violations
    );
    assert_eq!(rep.metrics.total_scenes, 2);
    assert_eq!(rep.metrics.custom_scenes, 1);

    let bad_toml = ok_toml.replace("god_ray", "cinema_letterbox");
    fs::write(tmp.path.join("visuals.toml"), bad_toml).expect("write bad toml");
    let bad_rep = izumi_gate::run_coder_gate(&tmp.path, false, None);
    assert!(bad_rep
        .violations
        .iter()
        .any(|v| v.code == "CODER_INVALID_OVERLAY"));

    // Inline table overlay `{ kind = "cinema_letterbox" }` and inline `scene = [...]`
    let inline_toml = r#"
schema = "izumi.visuals.toml/1"
scene = [
  { call = "vn", cue = 0, until = 1, overlay = { kind = "cinema_letterbox", opacity = 0.5 } }
]
"#;
    fs::write(tmp.path.join("visuals.toml"), inline_toml).expect("write inline toml");
    let inline_rep = izumi_gate::run_coder_gate(&tmp.path, false, None);
    assert_eq!(inline_rep.metrics.total_scenes, 1);
    assert!(inline_rep
        .violations
        .iter()
        .any(|v| v.code == "CODER_INVALID_OVERLAY"));
}
