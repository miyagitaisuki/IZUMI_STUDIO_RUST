mod doctor;

use anyhow::Context;
use clap::{Parser, Subcommand};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Debug, Parser)]
#[command(name = "izumi", version, about = "Izumi Studio Rust CLI")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Diagnose local tools, GPU/VRAM, service ports, and workspace layout.
    Doctor {
        /// Print clean JSON output to stdout.
        #[arg(long)]
        json: bool,

        /// Project root path to inspect (defaults to IZUMI_ROOT or current working directory).
        #[arg(long)]
        root: Option<PathBuf>,

        /// Timeout in milliseconds per check.
        #[arg(long, default_value_t = 800)]
        timeout_ms: u64,
    },
}

fn resolve_root(root: Option<PathBuf>) -> anyhow::Result<PathBuf> {
    if let Some(path) = root {
        return Ok(path);
    }
    if let Some(env_root) = std::env::var_os("IZUMI_ROOT")
        && !env_root.is_empty()
    {
        return Ok(PathBuf::from(env_root));
    }
    std::env::current_dir().context("failed to resolve current working directory")
}

async fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    match cli.command {
        Commands::Doctor {
            json,
            root,
            timeout_ms,
        } => {
            let root_path = resolve_root(root)?;
            let report = doctor::run_doctor(&root_path, timeout_ms).await;
            let code = doctor::exit_code(report.overall);

            if json {
                let text = doctor::format::render_json(&report)
                    .context("failed to serialize doctor report")?;
                println!("{text}");
            } else {
                print!("{}", doctor::format::render_table(&report));
            }

            Ok(ExitCode::from(code as u8))
        }
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli).await {
        Ok(code) => code,
        Err(err) => {
            eprintln!("Error: {err:#}");
            ExitCode::from(1)
        }
    }
}
