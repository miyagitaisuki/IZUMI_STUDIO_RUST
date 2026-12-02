use std::fmt::Write;

use super::{CheckStatus, DoctorReport};

fn status_badge(status: &CheckStatus) -> &'static str {
    match status {
        CheckStatus::Ok => "OK  ",
        CheckStatus::Warn => "WARN",
        CheckStatus::Fail => "FAIL",
    }
}

pub fn format_human(report: &DoctorReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Izumi Doctor v{} ({}) | Root: {}",
        report.version, report.os, report.root_path
    );
    let _ = writeln!(
        out,
        "Overall: {} | Total: {} ms",
        status_badge(&report.overall).trim(),
        report.total_ms
    );
    let _ = writeln!(out);

    for item in &report.checks {
        let req_tag = if item.required { "req" } else { "opt" };
        let _ = writeln!(
            out,
            "[{}] {:<9} {:<15} ({req_tag}, {:>4} ms) - {}",
            status_badge(&item.status),
            item.category,
            item.name,
            item.latency_ms,
            item.detail
        );
    }

    out
}

pub fn format_json(report: &DoctorReport) -> Result<String, serde_json::Error> {
    serde_json::to_string_pretty(report)
}
