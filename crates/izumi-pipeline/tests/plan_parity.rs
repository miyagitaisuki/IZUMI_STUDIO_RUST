//! Kiểm cấu trúc kế hoạch thuần Rust (`izumi_pipeline::plan::build_lesson_plan`) cho bài chuẩn
//! `visuals.toml` (Chặng 8: bỏ nhánh `gate coder` + `make_visuals.py` cũ).

use std::fs;
use std::path::{Path, PathBuf};

use izumi_pipeline::plan::{
    build_lesson_plan, BuildStage, NativeStep, PlanEnv, PlanOptions, VisualsSource,
};

fn setup_fake_try_n2_96_99(base: &Path) -> PathBuf {
    let lesson = base.join("lessons").join("try-n2-96-99");
    fs::create_dir_all(&lesson).expect("create fake lesson dir");
    fs::write(
        lesson.join("visuals.toml"),
        "schema = \"izumi.visuals.toml/1\"\n",
    )
    .expect("write visuals.toml");
    fs::write(
        lesson.join("storyboard.json"),
        serde_json::json!({
            "title": "TRY! N2 第10課（96〜99）満員電車 (2)",
            "bgm": "upbeat",
            "scenes": []
        })
        .to_string(),
    )
    .expect("write storyboard.json");
    fs::write(
        lesson.join("try-n2-96-99.short.visuals.json"),
        serde_json::json!({
            "scenes": [{ "template": "grammar", "cue": 24 }]
        })
        .to_string(),
    )
    .expect("write short visuals");
    // Kế hoạch đòi biết thời lượng bài (fail-closed); 600 s = bài dài.
    fs::write(lesson.join("project.yaml"), "target_duration_s: 600\n").expect("write yaml");
    lesson
}

fn build_plan_for(tag: &str, stage: BuildStage) -> izumi_pipeline::plan::BuildPlan {
    let tmp = std::env::temp_dir().join(format!("izumi_plan_rust_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let lesson = setup_fake_try_n2_96_99(&tmp);

    let env = PlanEnv {
        repo_dir: tmp.clone(),
        python_bin: "python".to_string(),
        bun_bin: "bun".to_string(),
        node_bin: "node".to_string(),
    };
    let opts = PlanOptions {
        stage,
        title_override: None,
        level: "N5".to_string(),
        visuals: VisualsSource::Auto,
        ..Default::default()
    };
    let plan = build_lesson_plan(&lesson, &env, &opts).expect("build rust plan");
    let _ = fs::remove_dir_all(&tmp);
    plan
}

#[test]
fn try_n2_96_99_full_plan_uses_vislib_toml_and_native_render() {
    let plan = build_plan_for("full", BuildStage::Full);
    assert_eq!(plan.steps.len(), 19, "Full plan thuần Rust có đúng 19 bước");
    assert_eq!(plan.steps[0].label, "vislib_toml");
    assert!(matches!(
        plan.steps[0].native,
        Some(NativeStep::VislibToml { .. })
    ));
    assert!(!plan.steps.iter().any(|s| s.label == "make_visuals"));
    assert!(!plan.steps.iter().any(|s| s.label == "gate coder"));

    let render = plan
        .steps
        .iter()
        .find(|step| step.label == "render")
        .expect("render step");
    match &render.native {
        Some(NativeStep::OpencutRender { project, output }) => {
            assert!(
                project.ends_with("try-n2-96-99.project.json"),
                "{project:?}"
            );
            assert!(output.ends_with("try-n2-96-99.mp4"), "{output:?}");
        }
        other => panic!("render step must carry OpencutRender, got {other:?}"),
    }
}

#[test]
fn try_n2_96_99_preview_plan_uses_vislib_toml_without_render() {
    let plan = build_plan_for("preview", BuildStage::Preview);
    assert_eq!(
        plan.steps.len(),
        10,
        "Preview plan thuần Rust có đúng 10 bước"
    );
    assert_eq!(plan.steps[0].label, "vislib_toml");
    assert!(!plan.steps.iter().any(|s| s.label == "make_visuals"));
    assert!(!plan.steps.iter().any(|s| s.label == "render"));
}
