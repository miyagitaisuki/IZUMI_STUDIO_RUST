use serde_json::Value;
use std::process::Command;

#[test]
fn izumi_doctor_json_produces_valid_report_schema() {
    let bin = env!("CARGO_BIN_EXE_izumi");
    let output = Command::new(bin)
        .args(["doctor", "--json", "--timeout-ms", "200"])
        .output()
        .expect("failed to execute izumi binary");

    assert!(
        matches!(output.status.code(), Some(0 | 1)),
        "unexpected exit code: {:?}, stderr: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8(output.stdout).expect("stdout should be valid UTF-8");
    let parsed: Value = serde_json::from_str(&stdout).expect("stdout must be valid JSON");

    assert!(parsed.get("version").and_then(Value::as_str).is_some());
    assert!(parsed.get("os").and_then(Value::as_str).is_some());
    assert!(parsed.get("root_path").and_then(Value::as_str).is_some());
    assert!(parsed.get("overall").and_then(Value::as_str).is_some());
    assert!(parsed.get("total_ms").and_then(Value::as_u64).is_some());

    let checks = parsed
        .get("checks")
        .and_then(Value::as_array)
        .expect("checks must be an array");
    assert!(!checks.is_empty(), "checks array should not be empty");
}
