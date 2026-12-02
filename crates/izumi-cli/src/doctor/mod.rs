pub mod format;
pub mod gpu;
pub mod services;
pub mod tools;

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CheckStatus {
    Ok,
    Warn,
    Fail,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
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

pub fn elapsed_ms(started: Instant) -> u64 {
    u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX)
}

pub fn compute_overall(checks: &[CheckItem]) -> CheckStatus {
    if checks
        .iter()
        .any(|item| item.required && item.status == CheckStatus::Fail)
    {
        return CheckStatus::Fail;
    }
    if checks
        .iter()
        .any(|item| item.status == CheckStatus::Warn || item.status == CheckStatus::Fail)
    {
        return CheckStatus::Warn;
    }
    CheckStatus::Ok
}

pub fn exit_code_for(overall: &CheckStatus) -> u8 {
    match overall {
        CheckStatus::Ok | CheckStatus::Warn => 0,
        CheckStatus::Fail => 1,
    }
}

pub fn check_workspace(root: &Path) -> Vec<CheckItem> {
    let mut items = Vec::with_capacity(2);

    let root_start = Instant::now();
    let root_exists = root.is_dir();
    items.push(CheckItem {
        category: "workspace".to_string(),
        name: "root_dir".to_string(),
        status: if root_exists {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail
        },
        required: true,
        detail: if root_exists {
            format!("Found {}", root.display())
        } else {
            format!("Directory not found: {}", root.display())
        },
        latency_ms: elapsed_ms(root_start),
    });

    let layout_start = Instant::now();
    let has_cargo = root.join("Cargo.toml").is_file();
    let has_remotion = root.join("apps").join("remotion").is_dir();
    let (layout_status, layout_detail) = match (has_cargo, has_remotion) {
        (true, true) => (
            CheckStatus::Ok,
            "Cargo.toml and apps/remotion detected".to_string(),
        ),
        (true, false) => (
            CheckStatus::Warn,
            "Cargo.toml found, but apps/remotion is not present yet".to_string(),
        ),
        (false, true) => (
            CheckStatus::Warn,
            "apps/remotion found, but Cargo.toml is missing".to_string(),
        ),
        (false, false) => (
            CheckStatus::Warn,
            "Neither Cargo.toml nor apps/remotion found in root".to_string(),
        ),
    };
    items.push(CheckItem {
        category: "workspace".to_string(),
        name: "project_layout".to_string(),
        status: layout_status,
        required: false,
        detail: layout_detail,
        latency_ms: elapsed_ms(layout_start),
    });

    items
}

pub async fn run_doctor(root: PathBuf, timeout_ms: u64) -> DoctorReport {
    let started = Instant::now();

    let (tool_checks, gpu_check, service_checks) = tokio::join!(
        tools::check_all(timeout_ms),
        gpu::check_nvidia(timeout_ms),
        services::check_all(timeout_ms),
    );
    let workspace_checks = check_workspace(&root);

    let total_items = tool_checks.len() + 1 + service_checks.len() + workspace_checks.len();
    let mut checks = Vec::with_capacity(total_items);
    checks.extend(tool_checks);
    checks.push(gpu_check);
    checks.extend(service_checks);
    checks.extend(workspace_checks);

    let overall = compute_overall(&checks);

    DoctorReport {
        version: env!("CARGO_PKG_VERSION").to_string(),
        os: std::env::consts::OS.to_string(),
        root_path: root.display().to_string(),
        overall,
        total_ms: elapsed_ms(started),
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
            detail: "detail".to_string(),
            latency_ms: 1,
        }
    }

    #[test]
    fn overall_is_ok_when_all_ok() {
        let checks = vec![sample_item(CheckStatus::Ok, true)];
        let overall = compute_overall(&checks);
        assert_eq!(overall, CheckStatus::Ok);
        assert_eq!(exit_code_for(&overall), 0);
    }

    #[test]
    fn overall_is_warn_when_optional_warns() {
        let checks = vec![
            sample_item(CheckStatus::Ok, true),
            sample_item(CheckStatus::Warn, false),
        ];
        let overall = compute_overall(&checks);
        assert_eq!(overall, CheckStatus::Warn);
        assert_eq!(exit_code_for(&overall), 0);
    }

    #[test]
    fn overall_is_fail_when_required_fails() {
        let checks = vec![
            sample_item(CheckStatus::Fail, true),
            sample_item(CheckStatus::Warn, false),
        ];
        let overall = compute_overall(&checks);
        assert_eq!(overall, CheckStatus::Fail);
        assert_eq!(exit_code_for(&overall), 1);
    }
}
