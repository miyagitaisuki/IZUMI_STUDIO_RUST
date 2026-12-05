#![cfg(unix)] // Bước giả dùng `sh`: chỉ chạy trên Unix; Windows bỏ qua file này.
//! Chặng 1 · Mục 1.4: `job_steps` ghi đúng trạng thái từng bước, và `--from` chạy đúng đoạn còn lại.
//!
//! Dùng `sh -c` làm bước giả (không cần FFmpeg, GPU hay máy Windows). Hub không có
//! (cổng 1), nên bước không cần GPU chạy thẳng.

use std::fs;
use std::path::{Path, PathBuf};

use izumi_db::IzumiDb;
use izumi_pipeline::orchestrator::run_plan_with_db;
use izumi_pipeline::plan::{BuildPlan, BuildStage, Step};

const HUB_UNREACHABLE: &str = "http://127.0.0.1:1";

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("izumi_job_steps_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn shell_step(label: &str, script: &str, cwd: &Path) -> Step {
    Step {
        label: label.to_string(),
        program: "sh".to_string(),
        args: vec!["-c".to_string(), script.to_string()],
        cwd: cwd.to_path_buf(),
        needs_gpu: false,
        timeout_s: 30,
        inputs: Vec::new(),
        outputs: Vec::new(),
        native: None,
    }
}

fn plan(steps: Vec<Step>) -> BuildPlan {
    BuildPlan {
        lesson_id: "try-n2-test".to_string(),
        stage: BuildStage::Full,
        steps,
    }
}

#[tokio::test]
async fn failing_step_is_recorded_and_job_marked_failed() {
    let dir = temp_dir("fail");
    let p = plan(vec![
        shell_step("a", "exit 0", &dir),
        shell_step("b", "exit 3", &dir),
        shell_step("c", "exit 0", &dir),
    ]);
    let db = IzumiDb::open_in_memory().expect("db");

    let result = run_plan_with_db(&p, &dir, &db, None, HUB_UNREACHABLE, None, false).await;
    assert!(result.is_err(), "bước b lỗi thì phải trả Err");

    let failed = db.list_jobs(Some("failed"), 10).expect("list failed");
    assert_eq!(failed.len(), 1, "đúng một job phải ở trạng thái failed");
    let job_id = &failed[0].job_id;

    let steps = db.list_job_steps(job_id).expect("steps");
    let status_of = |label: &str| {
        steps
            .iter()
            .find(|s| s.step_label == label)
            .map(|s| (s.status.clone(), s.exit_code))
    };
    assert_eq!(status_of("a"), Some(("done".to_string(), Some(0))));
    assert_eq!(status_of("b"), Some(("failed".to_string(), Some(3))));
    assert_eq!(status_of("c"), None, "bước sau lỗi không được chạy");

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn from_flag_runs_only_the_requested_suffix() {
    let dir = temp_dir("from");
    let p = plan(vec![
        shell_step("a", "exit 0", &dir),
        shell_step("b", "exit 0", &dir),
        shell_step("c", "exit 0", &dir),
    ]);
    let db = IzumiDb::open_in_memory().expect("db");

    let report = run_plan_with_db(&p, &dir, &db, Some("b"), HUB_UNREACHABLE, None, false)
        .await
        .expect("--from b chạy thành công");
    let labels: Vec<&str> = report.steps.iter().map(|s| s.label.as_str()).collect();
    assert_eq!(labels, vec!["b", "c"]);

    let job_id = report.job_id.expect("job_id");
    let steps = db.list_job_steps(&job_id).expect("steps");
    let recorded: Vec<&str> = steps.iter().map(|s| s.step_label.as_str()).collect();
    assert_eq!(recorded, vec!["b", "c"], "bước a không được ghi");
    assert!(steps.iter().all(|s| s.status == "done"));

    let job = db.get_job(&job_id).expect("get").expect("job");
    assert_eq!(job.status, "done");

    let _ = fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn resume_from_failed_step_after_fix_completes_the_job() {
    let dir = temp_dir("resume");
    let db = IzumiDb::open_in_memory().expect("db");

    // Lần 1: bước b lỗi.
    let first = plan(vec![
        shell_step("a", "exit 0", &dir),
        shell_step("b", "exit 3", &dir),
        shell_step("c", "exit 0", &dir),
    ]);
    assert!(
        run_plan_with_db(&first, &dir, &db, None, HUB_UNREACHABLE, None, false)
            .await
            .is_err()
    );

    // Lần 2: đã sửa lỗi, chạy lại từ b. Job mới phải hoàn tất.
    let fixed = plan(vec![
        shell_step("a", "exit 0", &dir),
        shell_step("b", "exit 0", &dir),
        shell_step("c", "exit 0", &dir),
    ]);
    let report = run_plan_with_db(&fixed, &dir, &db, Some("b"), HUB_UNREACHABLE, None, false)
        .await
        .expect("resume ok");
    let job_id = report.job_id.expect("job_id");
    let job = db.get_job(&job_id).expect("get").expect("job");
    assert_eq!(job.status, "done");

    let _ = fs::remove_dir_all(&dir);
}
