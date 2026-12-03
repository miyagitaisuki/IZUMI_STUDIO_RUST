use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;
use izumi_gate::report::{GateReport, Severity};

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
            let loc = match (&v.file, v.line, v.column) {
                (Some(f), Some(l), Some(c)) => format!("{f}:{l}:{c}"),
                (Some(f), _, _) => f.clone(),
                _ => "-".to_string(),
            };
            println!("  [{sev}] {} ({loc}) - {}", v.code, v.message);
        }
    }

    ExitCode::from(if report.passed { 0 } else { 1 })
}

pub fn run_gate_command(cmd: GateCommands) -> ExitCode {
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
    }
}
