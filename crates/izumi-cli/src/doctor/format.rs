use crate::doctor::{CheckStatus, DoctorReport};
use std::fmt::Write;

fn status_badge(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Ok => "OK  ",
        CheckStatus::Warn => "WARN",
        CheckStatus::Fail => "FAIL",
    }
}

pub fn render_json(report: &DoctorReport) -> serde_json::Result<String> {
    serde_json::to_string_pretty(report)
}

pub fn render_table(report: &DoctorReport) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Izumi Doctor v{} ({}) | Root: {}",
        report.version, report.os, report.root_path
    );
    let _ = writeln!(out, "{}", "-".repeat(88));
    let _ = writeln!(
        out,
        "{:<6} {:<10} {:<16} {:<8} DETAIL",
        "STATUS", "CATEGORY", "NAME", "TIME"
    );
    let _ = writeln!(out, "{}", "-".repeat(88));

    for item in &report.checks {
        let time_str = format!("{}ms", item.latency_ms);
        let _ = writeln!(
            out,
            "[{:<4}] {:<10} {:<16} {:<8} {}",
            status_badge(item.status),
            item.category,
            item.name,
            time_str,
            item.detail
        );
    }

    let _ = writeln!(out, "{}", "-".repeat(88));
    let _ = writeln!(
        out,
        "Overall: {:?} | Total time: {} ms",
        report.overall, report.total_ms
    );
    out
}
