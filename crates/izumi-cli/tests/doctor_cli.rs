use std::process::Command;

#[test]
fn doctor_json_outputs_valid_report() {
    let bin = env!("CARGO_BIN_EXE_izumi");
    let output = Command::new(bin)
        .args(["doctor", "--json", "--timeout-ms", "300"])
        .output()
        .expect("failed to execute izumi binary");

    let stdout = String::from_utf8(output.stdout).expect("stdout must be valid UTF-8");
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout must be valid JSON");

    assert!(parsed.get("version").and_then(|v| v.as_str()).is_some());
    assert!(parsed.get("os").and_then(|v| v.as_str()).is_some());
    assert!(parsed.get("overall").and_then(|v| v.as_str()).is_some());
    assert!(parsed.get("checks").and_then(|v| v.as_array()).is_some());
}

#[test]
fn doctor_fails_with_exit_code_1_when_root_missing() {
    let bin = env!("CARGO_BIN_EXE_izumi");
    let output = Command::new(bin)
        .args([
            "doctor",
            "--json",
            "--timeout-ms",
            "300",
            "--root",
            "__non_existent_izumi_root_dir_12345__",
        ])
        .output()
        .expect("failed to execute izumi binary");

    assert_eq!(output.status.code(), Some(1));
    let stdout = String::from_utf8(output.stdout).expect("stdout must be valid UTF-8");
    let parsed: serde_json::Value =
        serde_json::from_str(&stdout).expect("stdout must be valid JSON");
    assert_eq!(parsed.get("overall").and_then(|v| v.as_str()), Some("fail"));
}
