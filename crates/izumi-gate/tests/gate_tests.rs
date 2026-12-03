use std::fs;
use std::path::PathBuf;

use izumi_gate::director::{validate_short_order, CueRef, ShortSpec};
use izumi_gate::report::Severity;
use izumi_gate::tsx_ast::check_tsx_source;
use izumi_gate::{run_coder_gate, run_director_gate};

fn temp_test_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("izumi_gate_test_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

#[test]
fn short_cue_order_validates_strict_bounds() {
    let valid = ShortSpec {
        start: (0, 2),
        grammar: CueRef { cue: 3 },
        examples: vec![CueRef { cue: 4 }, CueRef { cue: 6 }],
    };
    assert!(validate_short_order(&valid, 0, "plan.json").is_empty());

    let bad_start = ShortSpec {
        start: (0, 3),
        grammar: CueRef { cue: 3 },
        examples: vec![CueRef { cue: 4 }],
    };
    let errs = validate_short_order(&bad_start, 0, "plan.json");
    assert_eq!(errs.len(), 1);
    assert_eq!(errs[0].code, "DIR_CUE_ORDER");

    let bad_examples = ShortSpec {
        start: (0, 1),
        grammar: CueRef { cue: 2 },
        examples: vec![CueRef { cue: 5 }, CueRef { cue: 5 }],
    };
    let errs2 = validate_short_order(&bad_examples, 0, "plan.json");
    assert_eq!(errs2.len(), 1);
    assert_eq!(errs2[0].code, "DIR_CUE_ORDER");
}

#[test]
fn tsx_ast_allows_ruby_text_and_sketch_kit_without_false_positives() {
    let valid_tsx = r#"
import React from "react";
import { AbsoluteFill } from "remotion";
import { RubyText } from "./custom-kit";
import { SketchBox } from "./sketch-kit";

const EXAMPLES = [{ jp: "来{き}たため", vi: "vì đã đến" }];

export const DemoScene: React.FC = () => (
  <AbsoluteFill>
    <SketchBox>
      <RubyText text={EXAMPLES[0].jp} />
      <RubyText text="来{き}たため" />
    </SketchBox>
  </AbsoluteFill>
);
"#;
    let violations = check_tsx_source("custom_scenes/Demo.tsx", valid_tsx);
    assert!(
        violations.is_empty(),
        "expected 0 violations, got: {violations:?}"
    );
}

#[test]
fn tsx_ast_catches_syntax_unsafe_apis_and_leaked_furigana() {
    let bad_tsx = r#"
import fs from "node:fs";
const x = require("child_process");
const dyn = import("fs");
export const Bad = () => {
  eval("1+1");
  const w = window["eval"];
  const s = `来{き}たため`;
  return (
    <div dangerouslySetInnerHTML={{ __html: s }}>
      {"漢字{かんじ}"}
    </div>
  );
};
"#;
    let violations = check_tsx_source("custom_scenes/Bad.tsx", bad_tsx);
    let codes: Vec<&str> = violations.iter().map(|v| v.code.as_str()).collect();
    assert!(codes.contains(&"CODER_UNSAFE_IMPORT"));
    assert!(codes.contains(&"CODER_UNSAFE_REQUIRE"));
    assert!(codes.contains(&"CODER_DYNAMIC_IMPORT"));
    assert!(codes.iter().filter(|&&c| c == "CODER_UNSAFE_API").count() >= 3);
    assert!(codes.iter().filter(|&&c| c == "CODER_RAW_FURIGANA").count() >= 2);
}

#[test]
fn tsx_ast_reports_syntax_errors_without_panicking() {
    let broken = "export const Broken = () => <div><span></div>;";
    let violations = check_tsx_source("custom_scenes/Broken.tsx", broken);
    assert!(violations.iter().any(|v| v.code == "CODER_TSX_SYNTAX"));
}

#[test]
fn coder_gate_handles_empty_lesson_without_nan() {
    let dir = temp_test_dir("empty_coder");
    let report = run_coder_gate(&dir, false, None);
    assert!(!report.passed);
    assert_eq!(report.metrics.total_scenes, 0);
    assert_eq!(report.metrics.custom_ratio, 0.0);
    assert!(report
        .violations
        .iter()
        .any(|v| v.code == "CODER_EMPTY_SCENES"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn coder_gate_validates_overlays_and_hash_parity() {
    let dir = temp_test_dir("valid_coder");
    let script_body = "\u{FEFF}line1\r\nline2\r\n";
    fs::write(dir.join("lesson.script.txt"), script_body).expect("write script");
    let expected_hash = izumi_gate::hash::sha256_normalized("line1\nline2\n");

    let manifest = serde_json::json!({
        "expected_script_hash": expected_hash,
        "script_file": "lesson.script.txt",
        "scenes": [
            { "kind": "vislib", "overlay": "camera_viewfinder" },
            { "kind": "custom_scene", "overlay": "striped_iris_wipe" }
        ]
    });
    fs::write(dir.join("scenes.json"), manifest.to_string()).expect("write manifest");

    let report = run_coder_gate(&dir, false, None);
    assert!(report.passed, "expected pass, got: {:?}", report.violations);
    assert_eq!(report.metrics.hash_ok, Some(true));
    assert_eq!(report.metrics.custom_ratio, 0.5);

    // Unknown overlay must fail
    let bad_manifest = serde_json::json!({
        "scenes": [
            { "kind": "vislib", "overlay": "unknown_overlay_xyz" },
            { "kind": "custom_scene", "overlay": "white_flash" }
        ]
    });
    fs::write(dir.join("scenes.json"), bad_manifest.to_string()).expect("write bad manifest");
    let bad_report = run_coder_gate(&dir, false, None);
    assert!(!bad_report.passed);
    assert!(bad_report
        .violations
        .iter()
        .any(|v| v.code == "CODER_INVALID_OVERLAY" && v.severity == Severity::Error));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_checks_creative_lane_and_cue_coverage() {
    let dir = temp_test_dir("director");
    let plan = serde_json::json!({
        "lane": "creative",
        "total_cues": 2,
        "scenes": [
            { "lane": "creative", "cues": [0, 1] }
        ],
        "shorts": [
            { "start": [0, 0], "grammar": { "cue": 1 }, "examples": [] }
        ]
    });
    fs::write(dir.join("director_plan.json"), plan.to_string()).expect("write plan");

    let report = run_director_gate(&dir, false);
    assert!(report.passed, "expected pass, got: {:?}", report.violations);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_accepts_storyboard_json_fallback() {
    let dir = temp_test_dir("storyboard_fallback");
    fs::write(
        dir.join("storyboard.json"),
        r#"{
  "lane": "creative",
  "short": "Legacy prose short description",
  "scenes": [
    { "lane": "creative", "cues": [0, 1] }
  ]
}"#,
    )
    .expect("write storyboard.json");

    let report = run_director_gate(&dir, false);
    assert!(report.passed, "expected pass, got: {:?}", report.violations);
    assert_eq!(report.metrics.total_scenes, 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_parses_director_plan_yaml_with_bom_and_flow_sequences() {
    let dir = temp_test_dir("director_yaml");
    // BOM + block/flow sequences + tuple `start` + nested mapping: các dạng YAML thật của bài học.
    let yaml = format!(
        "\u{feff}{}",
        r#"lane: creative
total_cues: 2
scenes:
  - lane: creative
    cues: [0, 1]
shorts:
  - start: [0, 0]
    grammar: { cue: 1 }
    examples: []
"#
    );
    fs::write(dir.join("director_plan.yaml"), &yaml).expect("write yaml plan");

    let report = run_director_gate(&dir, false);
    assert!(report.passed, "expected pass, got: {:?}", report.violations);
    assert_eq!(report.metrics.total_scenes, 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_reports_invalid_director_plan_yaml_without_panicking() {
    let dir = temp_test_dir("director_yaml_bad");
    fs::write(
        dir.join("director_plan.yaml"),
        "lane: creative\nscenes: [unclosed\n  - : :\n",
    )
    .expect("write bad yaml");

    let report = run_director_gate(&dir, false);
    assert!(!report.passed);
    assert!(report
        .violations
        .iter()
        .any(|v| v.code == "DIR_PLAN_SCHEMA" && v.severity == Severity::Error));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_checks_project_yaml_speed_against_series() {
    let dir = temp_test_dir("project_yaml");
    fs::write(
        dir.join("director_plan.json"),
        r#"{"lane":"creative","scenes":[{"lane":"creative","cues":[0]}]}"#,
    )
    .expect("write plan");
    // Minna no Nihongo chuẩn 1.0, nhưng project.yaml khai 1.2 -> phải cảnh báo.
    fs::write(
        dir.join("project.yaml"),
        "series: \"Minna no Nihongo\"\naivis_speed: 1.2\n",
    )
    .expect("write project.yaml");

    let report = run_director_gate(&dir, false);
    assert!(report
        .violations
        .iter()
        .any(|v| v.code == "DIR_SPEED_MISMATCH" && v.severity == Severity::Warning));

    // speed_scale thay cho aivis_speed, đúng chuẩn TRY! N2 -> không cảnh báo.
    fs::write(
        dir.join("project.yaml"),
        "series: TRY! N2\nspeed_scale: 1.02\n",
    )
    .expect("rewrite project.yaml");
    let report = run_director_gate(&dir, false);
    assert!(!report
        .violations
        .iter()
        .any(|v| v.code == "DIR_SPEED_MISMATCH"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_accepts_real_project_yaml_samples() {
    // Mẫu project.yaml thật trong gói Drive: bộ parse YAML mới không được từ chối chúng.
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../workspace/gemini-drive-pack");
    let mut checked = 0;
    for entry in walkdir::WalkDir::new(&root)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_name() == "project.yaml")
    {
        let dir = temp_test_dir(&format!("real_project_yaml_{checked}"));
        fs::copy(entry.path(), dir.join("project.yaml")).expect("copy sample");
        fs::write(
            dir.join("director_plan.json"),
            r#"{"lane":"creative","scenes":[{"lane":"creative","cues":[0]}]}"#,
        )
        .expect("write plan");

        let report = run_director_gate(&dir, false);
        assert!(
            !report
                .violations
                .iter()
                .any(|v| v.code == "DIR_PROJECT_YAML_SCHEMA"),
            "{} rejected: {:?}",
            entry.path().display(),
            report.violations
        );
        let _ = fs::remove_dir_all(&dir);
        checked += 1;
    }
    assert!(checked >= 1, "no project.yaml samples found under {root:?}");
}

fn storyboard_json(overlay: &str) -> String {
    serde_json::json!({
        "lesson_id": "bypass",
        "level": "N2",
        "scenes": [
            { "scene_id": "s00", "background": "bg", "main_component": "title_card",
              "overlay": ["dust_particles"], "anchor": "u00" },
            { "scene_id": "s01", "background": "bg", "main_component": "cards",
              "overlay": [overlay], "anchor": "u01" }
        ]
    })
    .to_string()
}

#[test]
fn director_plan_file_does_not_disable_storyboard_rules() {
    // Hồi quy: thêm một director_plan.json hợp lệ từng làm gate bỏ qua toàn bộ luật storyboard.
    let dir = temp_test_dir("plan_does_not_bypass");
    fs::write(dir.join("storyboard.json"), storyboard_json("sparkle_dust")).expect("write sb");

    let without_plan = run_director_gate(&dir, false);
    assert!(without_plan
        .violations
        .iter()
        .any(|v| v.code == "DIR_SB_OVERLAY"));

    fs::write(
        dir.join("director_plan.json"),
        r#"{"lane":"creative","scenes":[{"lane":"creative","cues":[0]}]}"#,
    )
    .expect("write plan");
    let with_plan = run_director_gate(&dir, false);
    assert!(!with_plan.passed, "got: {:?}", with_plan.violations);
    assert!(with_plan
        .violations
        .iter()
        .any(|v| v.code == "DIR_SB_OVERLAY"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn storyboard_and_plan_violations_are_combined() {
    let dir = temp_test_dir("sb_and_plan_combined");
    fs::write(dir.join("storyboard.json"), storyboard_json("sparkle_dust")).expect("write sb");
    fs::write(
        dir.join("director_plan.json"),
        r#"{"lane":"factory","scenes":[{"lane":"creative","cues":[0]}]}"#,
    )
    .expect("write plan");

    let report = run_director_gate(&dir, false);
    let codes: Vec<&str> = report.violations.iter().map(|v| v.code.as_str()).collect();
    assert!(codes.contains(&"DIR_SB_OVERLAY"), "got: {codes:?}");
    assert!(codes.contains(&"DIR_INVALID_LANE"), "got: {codes:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn clean_storyboard_with_clean_plan_passes() {
    let dir = temp_test_dir("sb_and_plan_clean");
    fs::write(
        dir.join("storyboard.json"),
        storyboard_json("dust_particles"),
    )
    .expect("write sb");
    fs::write(
        dir.join("director_plan.json"),
        r#"{"lane":"creative","scenes":[{"lane":"creative","cues":[0]}]}"#,
    )
    .expect("write plan");

    let report = run_director_gate(&dir, false);
    assert!(report.passed, "got: {:?}", report.violations);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn storyboard_with_zero_scenes_is_reported_not_silently_passed() {
    let dir = temp_test_dir("sb_zero_scenes");
    fs::write(
        dir.join("storyboard.json"),
        r#"{"lesson_id":"x","scenes":[]}"#,
    )
    .expect("write sb");
    let report = run_director_gate(&dir, false);
    assert!(!report.passed, "got: {:?}", report.violations);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_inherits_level_n2_from_project_yaml_for_storyboard() {
    let dir = temp_test_dir("sb_inherit_n2");
    fs::write(
        dir.join("project.yaml"),
        "lesson: try-n2-demo\nprofile: grammar\nlevel: N2\nresolution:\n  width: 1920\n  height: 1080\n",
    )
    .expect("write project.yaml");
    fs::write(
        dir.join("storyboard.json"),
        serde_json::json!({
            "lesson_id": "try-n2-demo",
            "scenes": [
                {
                    "scene_id": "s00",
                    "background": "bg",
                    "main_component": "title_card",
                    "overlay": ["dust_particles"],
                    "anchor": "u00"
                },
                {
                    "scene_id": "s01",
                    "background": "bg",
                    "main_component": "cards",
                    "overlay": ["dust_particles"],
                    "anchor": "u01",
                    "text_lines": ["日本語の勉強を続ける"]
                }
            ]
        })
        .to_string(),
    )
    .expect("write storyboard.json");

    let report = run_director_gate(&dir, false);
    assert!(
        report.passed,
        "expected pass with inherited N2, got: {:?}",
        report.violations
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_storyboard_level_overrides_project_yaml() {
    let dir = temp_test_dir("sb_override_level");
    fs::write(dir.join("project.yaml"), "level: N2\nprofile: grammar\n")
        .expect("write project.yaml");
    fs::write(
        dir.join("storyboard.json"),
        serde_json::json!({
            "lesson_id": "override-demo",
            "level": "N5",
            "scenes": [
                {
                    "scene_id": "s00",
                    "background": "bg",
                    "main_component": "title_card",
                    "overlay": ["dust_particles"],
                    "anchor": "u00"
                },
                {
                    "scene_id": "s01",
                    "background": "bg",
                    "main_component": "cards",
                    "overlay": ["dust_particles"],
                    "anchor": "u01",
                    "text_lines": ["日本語"]
                }
            ]
        })
        .to_string(),
    )
    .expect("write storyboard.json");

    let report = run_director_gate(&dir, false);
    assert!(!report.passed);
    assert!(report
        .violations
        .iter()
        .any(|v| v.code == "DIR_SB_FURIGANA"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_inherits_invalid_aspect_from_project_yaml() {
    let dir = temp_test_dir("sb_bad_aspect");
    fs::write(dir.join("project.yaml"), "level: N2\naspect: \"4:3\"\n")
        .expect("write project.yaml");
    fs::write(
        dir.join("storyboard.json"),
        serde_json::json!({
            "lesson_id": "bad-aspect",
            "scenes": [
                {
                    "scene_id": "s00",
                    "background": "bg",
                    "main_component": "title_card",
                    "overlay": ["dust_particles"],
                    "anchor": "u00"
                },
                {
                    "scene_id": "s01",
                    "background": "bg",
                    "main_component": "cards",
                    "overlay": ["dust_particles"],
                    "anchor": "u01"
                }
            ]
        })
        .to_string(),
    )
    .expect("write storyboard.json");

    let report = run_director_gate(&dir, false);
    assert!(!report.passed);
    assert!(report.violations.iter().any(|v| v.code == "DIR_SB_FIELD"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn director_gate_infers_aspect_from_project_yaml_resolution() {
    let dir = temp_test_dir("sb_infer_aspect");
    fs::write(
        dir.join("project.yaml"),
        "level: N2\nresolution:\n  width: 1080\n  height: 1920\n",
    )
    .expect("write project.yaml");
    fs::write(
        dir.join("storyboard.json"),
        serde_json::json!({
            "lesson_id": "short-vertical",
            "scenes": [
                {
                    "scene_id": "s00",
                    "background": "bg",
                    "main_component": "title_card",
                    "overlay": ["dust_particles"],
                    "anchor": "u00"
                },
                {
                    "scene_id": "s01",
                    "background": "bg",
                    "main_component": "cards",
                    "overlay": ["dust_particles"],
                    "anchor": "u01"
                }
            ]
        })
        .to_string(),
    )
    .expect("write storyboard.json");

    let report = run_director_gate(&dir, false);
    assert!(
        report.passed,
        "expected pass with inferred 9:16, got: {:?}",
        report.violations
    );
    let _ = fs::remove_dir_all(&dir);
}
