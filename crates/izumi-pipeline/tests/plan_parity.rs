//! Golden parity test: `izumi_pipeline::plan::build_lesson_plan` vs Python `4_build.py --plan-json`.
//!
//! Verifies 100% 0-diff parity on `tests/golden_lessons/try-n2-96-99/plan.full.json` (20 steps)
//! and `plan.preview.json` (11 steps) without depending on local Windows absolute paths.

use std::fs;
use std::path::{Path, PathBuf};

use izumi_pipeline::plan::{build_lesson_plan, BuildPlan, BuildStage, PlanEnv, PlanOptions};

fn golden_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden_lessons/try-n2-96-99")
}

/// Normalize path separators and replace machine-specific root/lesson prefixes so parity
/// compares exact step structure, flags, script paths, cwd, and GPU flags across OSes.
fn normalize_plan(plan: &BuildPlan, repo_str: &str, lesson_str: &str) -> BuildPlan {
    let norm = |s: &str| -> String {
        let unified = s.replace('\\', "/");
        let l_norm = lesson_str.replace('\\', "/");
        let r_norm = repo_str.replace('\\', "/");
        unified
            .replace(&l_norm, "<LESSON>")
            .replace(&r_norm, "<REPO>")
    };
    BuildPlan {
        lesson_id: plan.lesson_id.clone(),
        stage: plan.stage,
        steps: plan
            .steps
            .iter()
            .map(|st| {
                let prog = if st.program.to_ascii_lowercase().contains("python") {
                    "<PYTHON>".to_string()
                } else if st.program.to_ascii_lowercase().contains("bun") {
                    "<BUN>".to_string()
                } else {
                    st.program.clone()
                };
                izumi_pipeline::plan::Step {
                    label: st.label.clone(),
                    program: prog,
                    args: st.args.iter().map(|a| norm(a)).collect(),
                    cwd: PathBuf::from(norm(&st.cwd.display().to_string())),
                    needs_gpu: st.needs_gpu,
                    timeout_s: st.timeout_s,
                    inputs: Vec::new(),
                    outputs: Vec::new(),
                    native: None,
                }
            })
            .collect(),
    }
}

fn setup_fake_try_n2_96_99(base: &Path) -> PathBuf {
    let lesson = base.join("lessons").join("try-n2-96-99");
    fs::create_dir_all(&lesson).expect("create fake lesson dir");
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
    // Kế hoạch đòi biết thời lượng bài (fail-closed); 600 s = bài dài, đúng với golden.
    fs::write(
        lesson.join("project.yaml"),
        "target_duration_s: 600
",
    )
    .expect("write yaml");
    lesson
}

fn assert_matches_golden(golden_file: &str, stage: BuildStage, expected_steps: usize) {
    let golden_path = golden_dir().join(golden_file);
    let golden_raw = BuildPlan::load_python_golden(&golden_path).expect("load python golden");
    assert_eq!(golden_raw.steps.len(), expected_steps);

    let golden_repo = golden_raw.steps[0].cwd.display().to_string();
    let golden_lesson = format!("{golden_repo}\\lessons\\try-n2-96-99");
    let golden_norm = normalize_plan(&golden_raw, &golden_repo, &golden_lesson);

    let tmp = std::env::temp_dir().join(format!(
        "izumi_plan_parity_{golden_file}_{}",
        std::process::id()
    ));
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
        visuals: izumi_pipeline::plan::VisualsSource::Auto,
        ..Default::default()
    };
    let actual_raw = build_lesson_plan(&lesson, &env, &opts).expect("build rust plan");
    let actual_norm = normalize_plan(
        &actual_raw,
        &tmp.display().to_string(),
        &lesson.display().to_string(),
    );

    let diffs = actual_norm.diff_against_golden(&golden_norm);
    assert!(
        diffs.is_empty(),
        "Rust plan diverged from Python golden {golden_file}:\n{diffs:#?}"
    );
    // Mục 5.2: bước render (chỉ có ở plan Full) mang NativeStep::OpencutRender; golden bỏ qua trường native.
    if stage == BuildStage::Preview {
        let _ = fs::remove_dir_all(&tmp);
        return;
    }
    let render = actual_raw
        .steps
        .iter()
        .find(|step| step.label == "render")
        .expect("render step");
    match &render.native {
        Some(izumi_pipeline::plan::NativeStep::OpencutRender { project, output }) => {
            assert!(
                project.ends_with("try-n2-96-99.project.json"),
                "{project:?}"
            );
            assert!(output.ends_with("try-n2-96-99.mp4"), "{output:?}");
        }
        other => panic!("render step must carry OpencutRender, got {other:?}"),
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn try_n2_96_99_full_plan_matches_python_golden_20_steps() {
    assert_matches_golden("plan.full.json", BuildStage::Full, 20);
}

#[test]
fn try_n2_96_99_preview_plan_matches_python_golden_11_steps() {
    assert_matches_golden("plan.preview.json", BuildStage::Preview, 11);
}
