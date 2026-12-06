//! Bước `native` "gate coder" (Chặng 2 · Mục 2.1): chạy `izumi_gate::run_coder_gate` trong tiến trình.
//! Các ca dùng lại fixture parity của izumi-gate (`ok` lấy từ `coder_golden.json`), không đụng máy.

use std::fs;
use std::path::{Path, PathBuf};

use izumi_pipeline::plan::{native_gate_coder_step, NativeStep, Step};
use izumi_pipeline::runner::{run_step, RunnerError};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../izumi-gate/tests/parity_coder")
        .join(name)
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("izumi_native_gate_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    dir
}

fn native_step_for(lesson: &Path) -> Step {
    // `lesson` là thư mục đầu vào của gate; log được ghi vào `run_dir`, không vào fixture.
    native_gate_coder_step("python", &repo_root(), lesson)
}

#[tokio::test]
async fn native_gate_passes_on_valid_fixture() {
    let run_dir = scratch("pass");
    let step = native_step_for(&fixture("06_valid_bom_crlf_hash"));

    let res = run_step(&step, &run_dir, "http://127.0.0.1:1")
        .await
        .expect("bước phải PASS");
    assert_eq!(res.exit_code, 0);
    assert!(!res.timed_out);

    let log = fs::read_to_string(&res.log_path).expect("đọc log");
    assert!(
        log.contains("\"passed\": true"),
        "log phải có báo cáo PASS: {log}"
    );
    let _ = fs::remove_dir_all(&run_dir);
}

#[tokio::test]
async fn native_gate_fails_like_python_exit_1() {
    let run_dir = scratch("fail");
    let step = native_step_for(&fixture("07_import_node_fs"));

    let err = run_step(&step, &run_dir, "http://127.0.0.1:1")
        .await
        .expect_err("bước phải FAIL");
    match err {
        RunnerError::NonZeroExit {
            exit_code,
            log_path,
            ..
        } => {
            assert_eq!(exit_code, 1, "FAIL phải thoát 1 như 3_gate_coder.py");
            let log = fs::read_to_string(&log_path).expect("đọc log");
            assert!(
                log.contains("\"passed\": false"),
                "log phải có báo cáo FAIL: {log}"
            );
        }
        other => panic!("sai loại lỗi: {other:?}"),
    }
    let _ = fs::remove_dir_all(&run_dir);
}

#[test]
fn native_step_keeps_python_equivalent_command() {
    let step = native_step_for(&fixture("01_valid_balanced_50_50"));
    assert_eq!(step.program, "python");
    assert!(
        step.args
            .iter()
            .any(|a| a.ends_with("3_gate_coder.py") || a.contains("pipeline/3_gate_coder.py")),
        "lệnh tương đương Python phải trỏ tới 3_gate_coder.py: {:?}",
        step.args
    );
    assert!(matches!(step.native, Some(NativeStep::GateCoder { .. })));
}

#[test]
fn plain_steps_serialize_without_native_field() {
    // Bước subprocess không có `native` trong JSON, nên golden plan cũ không đổi.
    let step = Step {
        label: "x".to_string(),
        program: "python".to_string(),
        args: vec![],
        cwd: PathBuf::from("."),
        needs_gpu: false,
        timeout_s: 900,
        inputs: vec![],
        outputs: vec![],
        native: None,
    };
    let json = serde_json::to_string(&step).expect("serialize");
    assert!(
        !json.contains("native"),
        "bước thường không được có khoá native: {json}"
    );
}
