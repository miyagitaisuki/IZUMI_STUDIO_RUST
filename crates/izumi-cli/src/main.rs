mod canary_cmd;
mod diag_cmd;
mod doctor;
mod gate_cmd;
mod hub_cmd;
mod parity_cmd;
mod quality_cmd;
mod scene_cmd;
mod step3_cmd;
mod step4_cmd;
mod vislib_cmd;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use diag_cmd::DiagCommands;
use gate_cmd::GateCommands;
use hub_cmd::HubCommands;
use parity_cmd::ParityCommands;
use scene_cmd::ScenePlanArgs;
use step3_cmd::{DbCommands, McpCommands, MediaCommands};
use step4_cmd::{PipelineCommands, SyncCommands};
use vislib_cmd::VislibCommands;

#[derive(Debug, Parser)]
#[command(name = "izumi", version, about = "Izumi Studio Rust CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Diagnose local tools, GPU/VRAM, service ports, and workspace setup
    Doctor {
        /// Output clean JSON report to stdout
        #[arg(long)]
        json: bool,

        /// Project root directory to inspect (defaults to IZUMI_ROOT env or current dir)
        #[arg(long)]
        root: Option<PathBuf>,

        /// Timeout per tool or service check in milliseconds (50..=30000)
        #[arg(
            long,
            default_value_t = 800,
            value_parser = clap::value_parser!(u64).range(50..=30000)
        )]
        timeout_ms: u64,
    },
    /// Manage the local Izumi Hub server and GPU Lease
    Hub {
        #[command(subcommand)]
        command: HubCommands,
    },
    /// Run Director (Gate 2) and Coder (Gate 3) quality checks
    Gate {
        #[command(subcommand)]
        command: GateCommands,
    },
    /// Compare built lesson metrics against golden baselines
    Parity {
        #[command(subcommand)]
        command: ParityCommands,
    },
    /// Manage SQLite WAL database (lesson_jobs & scene_cache)
    Db {
        #[command(subcommand)]
        command: DbCommands,
    },
    /// Run FFmpeg media helpers (contact-sheet 3x2, -16 LUFS loudnorm)
    Media {
        #[command(subcommand)]
        command: MediaCommands,
    },
    /// Run native Rust MCP server over UTF-8 stdio
    Mcp {
        #[command(subcommand)]
        command: McpCommands,
    },
    /// Validate SceneBundle, export ts-rs bindings, and orchestrate lesson builds
    Pipeline {
        #[command(subcommand)]
        command: PipelineCommands,
    },
    /// Pack and verify Drive handoff manifests (handoff.json)
    Sync {
        #[command(subcommand)]
        command: SyncCommands,
    },
    /// Ghi hoặc kiểm file kế hoạch cảnh (scene_cache, Mục 5.3 PR 2): nguồn sự thật cho lesson.ts và opencut_ptc.py
    ScenePlan {
        #[command(flatten)]
        args: ScenePlanArgs,
    },
    /// Validate visuals.json (schema + rules mirrored from validate.ts) and export its TS types
    Vislib {
        #[command(subcommand)]
        command: VislibCommands,
    },
    /// Export per-job telemetry and bottleneck reports (timeline, perf, cost, retries)
    Diag {
        #[command(subcommand)]
        command: DiagCommands,
    },
}

pub(crate) fn resolve_root(root_arg: Option<PathBuf>) -> PathBuf {
    if let Some(path) = root_arg {
        return path;
    }
    if let Ok(env_root) = std::env::var("IZUMI_ROOT") {
        if !env_root.trim().is_empty() {
            return PathBuf::from(env_root);
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

#[tokio::main]
async fn main() -> ExitCode {
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .try_init();
    let cli = Cli::parse();

    match cli.command {
        Commands::Doctor {
            json,
            root,
            timeout_ms,
        } => {
            let root_path = resolve_root(root);
            let report = doctor::run_doctor(root_path, timeout_ms).await;

            if json {
                match doctor::format::format_json(&report) {
                    Ok(output) => println!("{output}"),
                    Err(err) => {
                        eprintln!("Failed to serialize doctor report: {err}");
                        return ExitCode::from(1);
                    }
                }
            } else {
                print!("{}", doctor::format::format_human(&report));
            }

            ExitCode::from(doctor::exit_code_for(&report.overall))
        }
        Commands::Hub { command } => hub_cmd::run_hub_command(command).await,
        Commands::Gate { command } => gate_cmd::run_gate_command(command).await,
        Commands::Parity { command } => parity_cmd::run_parity_command(command),
        Commands::Db { command } => step3_cmd::run_db_command(command),
        Commands::Media { command } => step3_cmd::run_media_command(command).await,
        Commands::Mcp { command } => step3_cmd::run_mcp_command(command).await,
        Commands::Pipeline { command } => step4_cmd::run_pipeline_command(command).await,
        Commands::Sync { command } => step4_cmd::run_sync_command(command).await,
        Commands::Vislib { command } => vislib_cmd::run_vislib_command(command),
        Commands::Diag { command } => diag_cmd::run_diag_command(command),
        Commands::ScenePlan { args } => scene_cmd::run_scene_plan(args),
    }
}
