pub mod format;
pub mod gpu;
pub mod services;
pub mod tools;

use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CheckItem {
    pub category: String,
    pub name: String,
    pub status: CheckStatus,
    pub required: bool,
    pub detail: String,
    pub latency_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DoctorReport {
    pub version: String,
    pub os: String,
    pub root_path: String,
    pub overall: CheckStatus,
    pub total_ms: u64,
    pub checks: Vec<CheckItem>,
}

/// Computes overall report status from individual check results.
///
/// Fails if any required check fails, warns if any check warns (or an optional check fails),
/// and returns `Ok` otherwise.
pub fn compute_overall(checks: &[CheckItem]) -> CheckStatus {
    if checks
        .iter()
        .any(|c| c.required && c.status == CheckStatus::Fail)
    {
        return CheckStatus::Fail;
    }

    if checks
        .iter()
        .any(|c| matches!(c.status, CheckStatus::Warn | CheckStatus::Fail))
    {
        return CheckStatus::Warn;
    }

    CheckStatus::Ok
}

/// Maps `CheckStatus` to process exit code (`1` on `Fail`, `0` on `Ok` or `Warn`).
pub fn exit_code(overall: CheckStatus) -> i32 {
    match overall {
        CheckStatus::Fail => 1,
        CheckStatus::Ok | CheckStatus::Warn => 0,
    }
}

pub fn check_workspace(root_path: &Path) -> Vec<CheckItem> {
    let start_root = Instant::now();
    let root_exists = root_path.exists() && root_path.is_dir();
    let root_check = CheckItem {
        category: "workspace".to_string(),
        name: "root_path".to_string(),
        status: if root_exists {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail
        },
        required: true,
        detail: if root_exists {
            format!("{} exists", root_path.display())
        } else {
            format!(
                "{} does not exist or is not a directory",
                root_path.display()
            )
        },
        latency_ms: start_root.elapsed().as_millis() as u64,
    };

    let start_markers = Instant::now();
    let has_cargo = root_path.join("Cargo.toml").exists();
    let has_remotion = root_path.join("apps").join("remotion").exists();
    let markers_status = if has_cargo || has_remotion {
        CheckStatus::Ok
    } else {
        CheckStatus::Warn
    };
    let markers_detail = match (has_cargo, has_remotion) {
        (true, true) => "Cargo.toml and apps/remotion found".to_string(),
        (true, false) => "Cargo.toml found (apps/remotion not created yet)".to_string(),
        (false, true) => "apps/remotion found (Cargo.toml missing)".to_string(),
        (false, false) => "neither Cargo.toml nor apps/remotion found in root_path".to_string(),
    };
    let markers_check = CheckItem {
        category: "workspace".to_string(),
        name: "project_markers".to_string(),
        status: markers_status,
        required: false,
        detail: markers_detail,
        latency_ms: start_markers.elapsed().as_millis() as u64,
    };

    vec![root_check, markers_check]
}

pub async fn run_doctor(root_path: &Path, timeout_ms: u64) -> DoctorReport {
    let start = Instant::now();
    let timeout = Duration::from_millis(timeout_ms);

    let (tool_checks, gpu_check, service_checks) = tokio::join!(
        tools::check_all_tools(timeout),
        gpu::check_gpu(timeout),
        services::check_all_services(timeout),
    );
    let workspace_checks = check_workspace(root_path);

    let mut checks =
        Vec::with_capacity(tool_checks.len() + 1 + service_checks.len() + workspace_checks.len());
    checks.extend(tool_checks);
    checks.push(gpu_check);
    checks.extend(service_checks);
    checks.extend(workspace_checks);

    let overall = compute_overall(&checks);
    let total_ms = start.elapsed().as_millis() as u64;

    DoctorReport {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        root_path: root_path.display().to_string(),
        overall,
        total_ms,
        checks,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(status: CheckStatus, required: bool) -> CheckItem {
        CheckItem {
            category: "tool".to_string(),
            name: "sample".to_string(),
            status,
            required,
            detail: String::new(),
            latency_ms: 1,
        }
    }

    #[test]
    fn compute_overall_variants_and_exit_codes() {
        let all_ok = vec![
            sample_item(CheckStatus::Ok, true),
            sample_item(CheckStatus::Ok, false),
        ];
        assert_eq!(compute_overall(&all_ok), CheckStatus::Ok);
        assert_eq!(exit_code(CheckStatus::Ok), 0);

        let with_warn = vec![
            sample_item(CheckStatus::Ok, true),
            sample_item(CheckStatus::Warn, false),
        ];
        assert_eq!(compute_overall(&with_warn), CheckStatus::Warn);
        assert_eq!(exit_code(CheckStatus::Warn), 0);

        let optional_fail_becomes_warn = vec![
            sample_item(CheckStatus::Ok, true),
            sample_item(CheckStatus::Fail, false),
        ];
        assert_eq!(
            compute_overall(&optional_fail_becomes_warn),
            CheckStatus::Warn
        );

        let required_fail = vec![
            sample_item(CheckStatus::Warn, false),
            sample_item(CheckStatus::Fail, true),
        ];
        assert_eq!(compute_overall(&required_fail), CheckStatus::Fail);
        assert_eq!(exit_code(CheckStatus::Fail), 1);
    }

    #[test]
    fn check_workspace_missing_dir_fails_required_root() {
        let missing = Path::new("Z:\\__izumi_nonexistent_workspace_dir__");
        let checks = check_workspace(missing);
        assert_eq!(checks[0].name, "root_path");
        assert!(checks[0].required);
        assert_eq!(checks[0].status, CheckStatus::Fail);
    }
}
