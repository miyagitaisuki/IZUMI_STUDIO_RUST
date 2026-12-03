use std::path::PathBuf;
use std::process::ExitCode;

use clap::Subcommand;
use izumi_db::IzumiDb;
use izumi_mcp::McpContext;
use izumi_media::DEFAULT_TARGET_LUFS;

#[derive(Debug, Subcommand)]
pub enum DbCommands {
    /// Initialize SQLite WAL schema at the target database path
    Init {
        #[arg(long, default_value = "workspace/opencut.db")]
        db: PathBuf,
    },
    /// List recent lesson jobs
    Jobs {
        #[arg(long, default_value = "workspace/opencut.db")]
        db: PathBuf,

        #[arg(long)]
        status: Option<String>,

        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
}

#[derive(Debug, Subcommand)]
pub enum MediaCommands {
    /// Generate a 3x2 (6-panel) contact sheet using -fps_mode vfr for Aoi QC
    ContactSheet {
        input: PathBuf,
        output: PathBuf,

        #[arg(long, default_value_t = 480)]
        tile_width: u32,

        #[arg(long, default_value_t = 60_000)]
        timeout_ms: u64,
    },
    /// Normalize audio loudness to target LUFS (default -16.0)
    Normalize {
        input: PathBuf,
        output: PathBuf,

        #[arg(long, default_value_t = DEFAULT_TARGET_LUFS)]
        target_lufs: f64,

        #[arg(long, default_value_t = 120_000)]
        timeout_ms: u64,
    },
}

#[derive(Debug, Subcommand)]
pub enum McpCommands {
    /// Run JSON-RPC 2.0 MCP server over UTF-8 stdio
    Serve {
        #[arg(long, default_value = "workspace/opencut.db")]
        db: PathBuf,
    },
}

pub fn run_db_command(cmd: DbCommands) -> ExitCode {
    match cmd {
        DbCommands::Init { db } => match IzumiDb::open(&db) {
            Ok(_) => {
                println!("Initialized SQLite WAL database at {}", db.display());
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("DB init failed: {err}");
                ExitCode::from(1)
            }
        },
        DbCommands::Jobs { db, status, limit } => match IzumiDb::open(&db) {
            Ok(conn) => match conn.list_jobs(status.as_deref(), limit) {
                Ok(jobs) => {
                    if let Ok(out) = serde_json::to_string_pretty(&jobs) {
                        println!("{out}");
                    }
                    ExitCode::from(0)
                }
                Err(err) => {
                    eprintln!("DB query failed: {err}");
                    ExitCode::from(1)
                }
            },
            Err(err) => {
                eprintln!("Failed to open DB: {err}");
                ExitCode::from(1)
            }
        },
    }
}

pub async fn run_media_command(cmd: MediaCommands) -> ExitCode {
    match cmd {
        MediaCommands::ContactSheet {
            input,
            output,
            tile_width,
            timeout_ms,
        } => match izumi_media::generate_contact_sheet(&input, &output, tile_width, timeout_ms)
            .await
        {
            Ok(()) => {
                println!("Generated 3x2 contact sheet at {}", output.display());
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("Contact sheet failed: {err}");
                ExitCode::from(1)
            }
        },
        MediaCommands::Normalize {
            input,
            output,
            target_lufs,
            timeout_ms,
        } => match izumi_media::normalize_audio(&input, &output, target_lufs, timeout_ms).await {
            Ok(()) => {
                println!(
                    "Normalized audio ({target_lufs:.1} LUFS) -> {}",
                    output.display()
                );
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("Audio normalize failed: {err}");
                ExitCode::from(1)
            }
        },
    }
}

pub async fn run_mcp_command(cmd: McpCommands) -> ExitCode {
    match cmd {
        McpCommands::Serve { db } => match IzumiDb::open(&db) {
            Ok(conn) => match izumi_mcp::serve_stdio(McpContext { db: conn }).await {
                Ok(()) => ExitCode::from(0),
                Err(err) => {
                    eprintln!("MCP stdio error: {err}");
                    ExitCode::from(1)
                }
            },
            Err(err) => {
                eprintln!("Failed to open DB for MCP: {err}");
                ExitCode::from(1)
            }
        },
    }
}
