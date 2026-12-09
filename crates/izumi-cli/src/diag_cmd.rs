use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;
use izumi_pipeline::telemetry::{resolve_latest_job_dir, write_job_summary_files};

#[derive(Debug, Subcommand)]
pub enum DiagCommands {
    /// Xuất gói báo cáo bottleneck (`timeline.json`, `perf.json`, `cost.json`, `retries.json`,
    /// `bottleneck.md`) từ `events.jsonl`.
    Export {
        /// Thư mục bài học (ví dụ `apps/opencut/lessons/try-n2-1-8`)
        lesson_dir: PathBuf,

        /// Mã job cụ thể (mặc định dùng job mới nhất từ `_logs/latest_job.json`)
        #[arg(long)]
        job: Option<String>,

        /// In toàn bộ `JobDiagBundle` ra stdout ở định dạng JSON
        #[arg(long)]
        json: bool,
    },
}

pub fn run_diag_command(command: DiagCommands) -> ExitCode {
    match command {
        DiagCommands::Export {
            lesson_dir,
            job,
            json,
        } => {
            let job_dir = match resolve_latest_job_dir(&lesson_dir, job.as_deref()) {
                Ok(dir) => dir,
                Err(err) => {
                    eprintln!("Khong tim thay telemetry cho bai: {err}");
                    return ExitCode::from(1);
                }
            };
            let bundle = match write_job_summary_files(&job_dir) {
                Ok(b) => b,
                Err(err) => {
                    eprintln!("Khong xuat duoc bao cao bottleneck: {err}");
                    return ExitCode::from(1);
                }
            };
            if json {
                match serde_json::to_string_pretty(&bundle) {
                    Ok(out) => println!("{out}"),
                    Err(err) => {
                        eprintln!("Loi serialize JSON: {err}");
                        return ExitCode::from(1);
                    }
                }
            } else {
                println!("{}", bundle.bottleneck_md);
                println!("Saved reports in: {}", bundle.job_dir.display());
            }
            ExitCode::SUCCESS
        }
    }
}
