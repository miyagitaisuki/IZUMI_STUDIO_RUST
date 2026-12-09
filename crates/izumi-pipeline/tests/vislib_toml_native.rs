//! Mục 4.6 PR 1: bước native `vislib_toml` và chọn nguồn visuals trong `BuildPlan`.

use std::fs;
use std::path::{Path, PathBuf};

use izumi_pipeline::plan::{
    build_lesson_plan, resolve_visuals_source, BuildStage, NativeStep, PlanEnv, PlanOptions,
    VisualsSource,
};
use izumi_pipeline::vislib_toml::{run_vislib_toml, VislibTomlError};
use izumi_vislib::RealFs;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/fixtures")
}

/// Thư mục `public` hermetic (không phụ thuộc asset intro không nằm trong git).
fn fixture_public() -> PathBuf {
    fixtures().join("vislib_core/_public")
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("izumi_vtoml_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn env_for(repo: &Path) -> PlanEnv {
    PlanEnv {
        repo_dir: repo.to_path_buf(),
        python_bin: "python".to_string(),
        bun_bin: "bun".to_string(),
        node_bin: "node".to_string(),
    }
}

#[test]
fn toml_only_lesson_uses_native_step_and_skips_make_visuals() {
    let root = scratch("plan_toml");
    let lesson = root.join("demo-toml");
    fs::create_dir_all(&lesson).expect("mkdir");
    fs::write(
        lesson.join("visuals.toml"),
        "schema = \"izumi.visuals.toml/1\"\n",
    )
    .expect("toml");
    // Kế hoạch đòi biết thời lượng bài (fail-closed).
    fs::write(lesson.join("project.yaml"), "target_duration_s: 600\n").expect("yaml");
    let plan = build_lesson_plan(&lesson, &env_for(&root), &PlanOptions::default()).expect("plan");
    assert_eq!(plan.steps[0].label, "vislib_toml");
    assert!(matches!(
        plan.steps[0].native,
        Some(NativeStep::VislibToml { .. })
    ));
    assert!(!plan.steps.iter().any(|s| s.label == "make_visuals"));
    assert!(!plan.steps.iter().any(|s| s.label == "gate coder"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn both_files_is_an_error_unless_a_side_is_chosen() {
    let root = scratch("both");
    let lesson = root.join("demo-both");
    fs::create_dir_all(&lesson).expect("mkdir");
    fs::write(lesson.join("visuals.toml"), "schema = \"x\"\n").expect("toml");
    fs::write(lesson.join("make_visuals.py"), "").expect("py");
    assert!(resolve_visuals_source(&lesson, VisualsSource::Auto).is_err());
    assert!(!resolve_visuals_source(&lesson, VisualsSource::Make).expect("make"));
    assert!(resolve_visuals_source(&lesson, VisualsSource::Toml).expect("toml"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn toml_choice_without_file_is_an_error() {
    let root = scratch("no_toml");
    let lesson = root.join("demo-make");
    fs::create_dir_all(&lesson).expect("mkdir");
    fs::write(lesson.join("make_visuals.py"), "").expect("py");
    // Kế hoạch đòi biết thời lượng bài (fail-closed).
    fs::write(lesson.join("project.yaml"), "target_duration_s: 600\n").expect("yaml");
    assert!(resolve_visuals_source(&lesson, VisualsSource::Toml).is_err());
    let opts = PlanOptions {
        stage: BuildStage::Full,
        title_override: None,
        level: "N5".to_string(),
        visuals: VisualsSource::Make,
        ..Default::default()
    };
    let plan = build_lesson_plan(&lesson, &env_for(&root), &opts).expect("plan");
    assert_eq!(plan.steps[0].label, "gate coder");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn rejected_toml_writes_json_log_and_no_visuals() {
    let root = scratch("reject");
    let lesson = root.join("bad");
    fs::create_dir_all(&lesson).expect("mkdir");
    fs::write(lesson.join("visuals.toml"), "schema = \"sai/1\"\n").expect("toml");
    let log = lesson.join("_logs").join("vislib_toml.log");
    let err = run_vislib_toml(&lesson, "bad", &root.join("no-public"), &log, &RealFs)
        .expect_err("must reject");
    assert!(matches!(err, VislibTomlError::Rejected { .. }));
    let body = fs::read_to_string(&log).expect("log");
    assert!(body
        .lines()
        .next()
        .expect("start")
        .contains("\"event\":\"start\""));
    assert!(body.contains("\"event\":\"error\""));
    assert!(body
        .trim_end()
        .lines()
        .last()
        .expect("summary")
        .contains("THẤT BẠI"));
    assert!(!lesson.join("bad.visuals.json").exists());
    let _ = fs::remove_dir_all(&root);
}

/// Fixture synth-01-basic qua bước native: gate kiểm asset trên đĩa, nên `vislib_toml_fixture_public`
/// (không có file cast/background thật) phải bị chặn đúng lỗi asset và không ghi `.visuals.json`.
/// Đầu ra byte-exact đã được khoá bởi `crates/izumi-vislib/tests/visuals_toml_golden.rs` (FakeAssets).
#[test]
fn synth_01_fixture_is_blocked_by_missing_assets_and_writes_nothing() {
    let public = fixture_public();
    let root = scratch("synth01");
    let lesson = root.join("synth-01-basic");
    fs::create_dir_all(&lesson).expect("mkdir");
    fs::copy(
        fixtures().join("visuals_toml/synth-01-basic/visuals.toml"),
        lesson.join("visuals.toml"),
    )
    .expect("copy toml");
    fs::copy(
        fixtures().join("vislib_ops/synth-01-basic/synth-01-basic.script.vi.txt"),
        lesson.join("synth-01-basic.script.vi.txt"),
    )
    .expect("copy script");
    let log = lesson.join("_logs").join("vislib_toml.log");
    let err = run_vislib_toml(&lesson, "synth-01-basic", &public, &log, &RealFs)
        .expect_err("assets are absent from the fixture public dir");
    assert!(matches!(err, VislibTomlError::Rejected { count: 5, .. }));
    let body = fs::read_to_string(&log).expect("log");
    assert!(body.contains("background not found"));
    assert!(body.contains("\"scene_index\":0"));
    assert!(!lesson.join("synth-01-basic.visuals.json").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn vislib_toml_runs_after_blender_shots_and_imeji_assets() {
    let dir = scratch("order_after_assets");
    let lesson = dir.join("lessons").join("demo");
    fs::create_dir_all(lesson.join("blender_shots")).expect("mkdir blender_shots");
    fs::write(
        lesson.join("visuals.toml"),
        "schema = \"izumi.visuals.toml/1\"\n",
    )
    .expect("write toml");
    fs::write(lesson.join("blender_shots").join("b0.json"), "{}").expect("write shot");
    fs::write(
        lesson.join("storyboard.json"),
        r#"{"scenes":[{"scene_id":"s1","image_prompt":"cozy cafe"}]}"#,
    )
    .expect("write storyboard");
    // Kế hoạch đòi biết thời lượng bài (fail-closed).
    fs::write(lesson.join("project.yaml"), "target_duration_s: 600\n").expect("yaml");
    let opts = PlanOptions {
        visuals: VisualsSource::Toml,
        ..Default::default()
    };
    let plan = build_lesson_plan(&lesson, &env_for(&dir), &opts).expect("plan");
    let labels: Vec<&str> = plan.steps.iter().map(|s| s.label.as_str()).collect();
    let idx_imeji = labels
        .iter()
        .position(|l| *l == "imeji assets")
        .expect("has imeji assets");
    let idx_blender = labels
        .iter()
        .position(|l| *l == "blender b0")
        .expect("has blender b0");
    let idx_toml = labels
        .iter()
        .position(|l| *l == "vislib_toml")
        .expect("has vislib_toml");
    assert!(
        idx_imeji < idx_toml && idx_blender < idx_toml,
        "vislib_toml must run after imeji assets and blender shots: {labels:?}"
    );
    let _ = fs::remove_dir_all(&dir);
}
