//! `izumi vislib`: kiểm và xuất schema `visuals.json` (Chặng 4 · mục 4.1).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use izumi_vislib::scan::{check_path, FileReport};
use izumi_vislib::{export_typescript_types, SKIPPED_RULES};

#[derive(Debug, Subcommand)]
pub enum VislibCommands {
    /// Kiểm `visuals.json`: một file, hoặc cả thư mục (quét đệ quy `*.visuals.json`)
    Validate {
        /// File `.visuals.json` hoặc thư mục, ví dụ `lessons/`
        path: PathBuf,

        /// Xuất báo cáo JSON ra stdout
        #[arg(long)]
        json: bool,

        /// Coi cảnh báo và khóa lạ là lỗi
        #[arg(long)]
        strict: bool,
    },
    /// Xuất TypeScript bindings của schema vislib (ts-rs)
    ExportTs {
        /// Thư mục đích, ví dụ `apps/opencut/apps/intro/src/types/generated/vislib`
        #[arg(long)]
        out: PathBuf,
    },
}

pub fn run_vislib_command(command: VislibCommands) -> ExitCode {
    match command {
        VislibCommands::Validate { path, json, strict } => validate_command(&path, json, strict),
        VislibCommands::ExportTs { out } => match export_typescript_types(&out) {
            Ok(()) => {
                println!("Đã xuất TypeScript vào {}", out.display());
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("{err}");
                ExitCode::from(2)
            }
        },
    }
}

/// Mã thoát: 0 = đạt, 1 = có file lỗi (hoặc cảnh báo khi `--strict`), 2 = lỗi I/O hoặc không có file.
fn validate_command(path: &Path, json: bool, strict: bool) -> ExitCode {
    let reports = match check_path(path) {
        Ok(reports) => reports,
        Err(err) => {
            eprintln!("{err}");
            return ExitCode::from(2);
        }
    };
    if reports.is_empty() {
        eprintln!(
            "Không tìm thấy file *.visuals.json trong {}",
            path.display()
        );
        return ExitCode::from(2);
    }

    if json {
        match serde_json::to_string_pretty(&reports) {
            Ok(out) => println!("{out}"),
            Err(err) => {
                eprintln!("Không xuất được JSON: {err}");
                return ExitCode::from(2);
            }
        }
    } else {
        print_human(&reports, strict);
    }

    let failed = reports.iter().any(|f| is_failure(f, strict));
    ExitCode::from(if failed { 1 } else { 0 })
}

fn is_failure(file: &FileReport, strict: bool) -> bool {
    match (&file.parse_error, &file.report) {
        (Some(_), _) => true,
        (None, Some(report)) => {
            !report.errors.is_empty()
                || (strict && (!report.warnings.is_empty() || !report.unknown_keys.is_empty()))
        }
        (None, None) => true,
    }
}

fn print_human(reports: &[FileReport], strict: bool) {
    let total = reports.len();
    let parsed = reports.iter().filter(|f| f.parse_error.is_none()).count();
    let mut errors = 0usize;
    let mut warnings = 0usize;
    let mut unknown = 0usize;

    for file in reports {
        match (&file.parse_error, &file.report) {
            (Some(err), _) => {
                println!("[PARSE] {}: {err}", file.path);
            }
            (None, Some(report)) => {
                errors += report.errors.len();
                warnings += report.warnings.len();
                unknown += report.unknown_keys.len();
                for msg in &report.errors {
                    println!("[ERR ] {}: {msg}", file.path);
                }
                for msg in &report.warnings {
                    println!("[WARN] {msg}");
                }
                for msg in &report.unknown_keys {
                    println!("[KEY ] {msg}");
                }
            }
            (None, None) => {}
        }
    }

    let verdict = if reports.iter().any(|f| is_failure(f, strict)) {
        "KHÔNG ĐẠT"
    } else {
        "ĐẠT"
    };
    println!(
        "vislib validate: {verdict} — {total} file, parse OK {parsed}/{total}, {errors} lỗi, {warnings} cảnh báo, {unknown} khóa lạ{}",
        if strict { " (strict)" } else { "" }
    );
    println!(
        "Chưa kiểm ở đợt 1 (cần ngữ cảnh ngoài file): {}.",
        SKIPPED_RULES.join("; ")
    );
}
