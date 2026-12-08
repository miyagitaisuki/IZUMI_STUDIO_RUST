use std::borrow::Cow;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;
use izumi_gate::report::{GateReport, Severity};

use crate::canary_cmd::{run_canary_command, CanaryCommands};
use crate::quality_cmd::{
    run_handover_command, run_profiles_command, run_promote_anchor_command, run_score_command,
    HandoverArgs, PromoteAnchorArgs, QualityScoreArgs,
};

#[derive(Debug, Subcommand)]
pub enum GateCommands {
    /// Run Gate 2 (Director schema, cue coverage, short ordering, creative lane)
    Director {
        /// Lesson directory path
        lesson_dir: PathBuf,

        /// Output clean JSON report to stdout
        #[arg(long)]
        json: bool,

        /// Treat warnings as errors
        #[arg(long)]
        strict: bool,
    },
    /// Run Gate 3 (Coder TSX AST safety, presets.OVERLAY, SHA256, 50/50 balance)
    Coder {
        /// Lesson directory path
        lesson_dir: PathBuf,

        /// Output clean JSON report to stdout
        #[arg(long)]
        json: bool,

        /// Treat warnings as errors
        #[arg(long)]
        strict: bool,

        /// Optional custom presets.OVERLAY allowlist file
        #[arg(long)]
        presets_file: Option<PathBuf>,
    },
    /// Duyệt TSX của bài (P1 #11): băm `custom_scenes/**/*.tsx` vào `build/.approved_tsx_hash`.
    /// Không có `--yes` thì chỉ in danh sách và hash để đối chiếu, không ghi gì.
    /// Từ chối khi bài còn lỗi gate Coder.
    ApproveTsx {
        /// Lesson directory path
        lesson_dir: PathBuf,

        /// Thực sự ghi file duyệt (không có cờ này thì chỉ xem trước)
        #[arg(long)]
        yes: bool,
    },
    /// Run both Gate 2 (Director) and Gate 3 (Coder)
    All {
        /// Lesson directory path
        lesson_dir: PathBuf,

        /// Output clean JSON report to stdout
        #[arg(long)]
        json: bool,

        /// Treat warnings as errors
        #[arg(long)]
        strict: bool,

        /// Optional custom presets.OVERLAY allowlist file
        #[arg(long)]
        presets_file: Option<PathBuf>,
    },
    /// List available Quality Engine TOML rubric profiles
    Profiles {
        /// Optional on-disk rubrics directory overriding embedded defaults
        #[arg(long)]
        rubrics_dir: Option<PathBuf>,

        /// Output JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Run Izumi Quality Engine hidden gate (Tier-1 + Tier-2 Blind Critic + telemetry DB)
    Score(QualityScoreArgs),
    /// Promote a compressed anchor image (<= 150 KiB) into a rubric profile
    PromoteAnchor(PromoteAnchorArgs),
    /// Export Quality DB snapshot (scores, overrides, technical debt) to docs/CUTOVER-CH8.md
    Handover(HandoverArgs),
    /// Freeze and run Golden Canary checks for Blind Critic stability
    Canary {
        #[command(subcommand)]
        command: CanaryCommands,
    },
}

/// Định dạng vị trí vi phạm: `file:dòng:cột`, chỉ `file`, hoặc `-`.
///
/// Ownership: mượn `file`, không sở hữu gì. Borrowing: `Option<&str>` bất biến.
/// Allocation: chỉ khi có cả dòng và cột (`format!`); hai nhánh còn lại trả về tham chiếu.
/// Clone: không. Complexity: O(độ dài `file`).
fn format_location(file: Option<&str>, line: Option<u32>, column: Option<u32>) -> Cow<'_, str> {
    match (file, line, column) {
        (Some(f), Some(l), Some(c)) => Cow::Owned(format!("{f}:{l}:{c}")),
        (Some(f), _, _) => Cow::Borrowed(f),
        _ => Cow::Borrowed("-"),
    }
}

fn print_gate_report(report: &GateReport, as_json: bool) -> ExitCode {
    if as_json {
        match serde_json::to_string_pretty(report) {
            Ok(out) => println!("{out}"),
            Err(err) => {
                eprintln!("Failed to serialize gate report: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        let verdict = if report.passed { "PASS" } else { "FAIL" };
        println!(
            "Izumi Gate [{}] -> {} ({} errors, {} warnings, {} ms)",
            report.gate, verdict, report.error_count, report.warning_count, report.duration_ms
        );
        for v in &report.violations {
            let sev = match v.severity {
                Severity::Error => "ERR ",
                Severity::Warning => "WARN",
            };
            let loc = format_location(v.file.as_deref(), v.line, v.column);
            println!("  [{sev}] {} ({loc}) - {}", v.code, v.message);
        }
    }

    ExitCode::from(if report.passed { 0 } else { 1 })
}

pub async fn run_gate_command(cmd: GateCommands) -> ExitCode {
    match cmd {
        GateCommands::Director {
            lesson_dir,
            json,
            strict,
        } => {
            if !lesson_dir.is_dir() {
                eprintln!("Lesson directory not found: {}", lesson_dir.display());
                return ExitCode::from(2);
            }
            let report = izumi_gate::run_director_gate(&lesson_dir, strict);
            print_gate_report(&report, json)
        }
        GateCommands::ApproveTsx { lesson_dir, yes } => {
            if !lesson_dir.is_dir() {
                eprintln!("Lesson directory not found: {}", lesson_dir.display());
                return ExitCode::from(2);
            }
            let plan = match izumi_gate::tsx_approval::prepare_tsx_approval(&lesson_dir) {
                Ok(plan) => plan,
                Err(msg) => {
                    eprintln!("Không duyệt được: {msg}");
                    return ExitCode::from(1);
                }
            };
            println!("TSX cần duyệt ({} file):", plan.files.len());
            for (rel, digest) in &plan.files {
                println!("  {digest}  {rel}");
            }
            println!("Hash gộp: {}", plan.digest);
            if !yes {
                println!("Chưa ghi. Chạy lại với --yes để duyệt.");
                return ExitCode::SUCCESS;
            }
            match izumi_gate::tsx_approval::write_tsx_approval(&lesson_dir, &plan) {
                Ok(path) => {
                    println!("Đã duyệt: {}", path.display());
                    ExitCode::SUCCESS
                }
                Err(msg) => {
                    eprintln!("Ghi duyệt thất bại: {msg}");
                    ExitCode::from(1)
                }
            }
        }
        GateCommands::Coder {
            lesson_dir,
            json,
            strict,
            presets_file,
        } => {
            if !lesson_dir.is_dir() {
                eprintln!("Lesson directory not found: {}", lesson_dir.display());
                return ExitCode::from(2);
            }
            let report = izumi_gate::run_coder_gate(&lesson_dir, strict, presets_file.as_deref());
            print_gate_report(&report, json)
        }
        GateCommands::All {
            lesson_dir,
            json,
            strict,
            presets_file,
        } => {
            if !lesson_dir.is_dir() {
                eprintln!("Lesson directory not found: {}", lesson_dir.display());
                return ExitCode::from(2);
            }
            let report = izumi_gate::run_all_gates(&lesson_dir, strict, presets_file.as_deref());
            print_gate_report(&report, json)
        }
        GateCommands::Profiles { rubrics_dir, json } => {
            run_profiles_command(rubrics_dir.as_deref(), json)
        }
        GateCommands::Score(args) => run_score_command(args).await,
        GateCommands::PromoteAnchor(args) => run_promote_anchor_command(args),
        GateCommands::Handover(args) => run_handover_command(args),
        GateCommands::Canary { command } => run_canary_command(command).await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_formats_all_shapes_without_allocating_for_borrowed_cases() {
        assert_eq!(format_location(None, None, None), "-");
        assert_eq!(format_location(None, Some(3), Some(4)), "-");
        assert_eq!(format_location(Some("a.tsx"), None, None), "a.tsx");
        assert_eq!(format_location(Some("a.tsx"), Some(3), None), "a.tsx");
        assert_eq!(
            format_location(Some("a.tsx"), Some(3), Some(9)),
            "a.tsx:3:9"
        );
        assert!(matches!(
            format_location(Some("a.tsx"), None, None),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            format_location(None, None, None),
            Cow::Borrowed(_)
        ));
    }

    #[test]
    fn location_handles_empty_file_name() {
        assert_eq!(format_location(Some(""), None, None), "");
        assert_eq!(format_location(Some(""), Some(1), Some(1)), ":1:1");
    }
}
