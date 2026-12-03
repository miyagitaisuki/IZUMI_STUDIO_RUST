use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::Subcommand;
use izumi_db::IzumiDb;
use izumi_pipeline::clients::PipelineConfig;
use izumi_pipeline::schema::{export_typescript_types, SceneBundle};

#[derive(Debug, Subcommand)]
pub enum PipelineCommands {
    /// Validate a declarative scene_bundle.json file
    Validate { bundle: PathBuf },
    /// Export auto-generated TypeScript definitions (ts-rs) for Remotion
    ExportTs { out_dir: PathBuf },
    /// Run Gate checks, validate bundle, and orchestrate lesson build
    Build {
        lesson_dir: PathBuf,

        #[arg(long)]
        dry_run: bool,

        #[arg(long, default_value = "workspace/opencut.db")]
        db: PathBuf,

        #[arg(long, default_value = "http://127.0.0.1:8700")]
        hub_url: String,
    },
}

#[derive(Debug, Subcommand)]
pub enum SyncCommands {
    /// Generate handoff.json with SHA256 checksums for a lesson directory
    Pack {
        lesson_dir: PathBuf,

        #[arg(long)]
        book: String,

        #[arg(long)]
        lesson: String,

        #[arg(long, default_value = "READY_FOR_GATE")]
        status: String,
    },
    /// Verify all files in a lesson directory against handoff.json SHA256 checksums
    Verify { lesson_dir: PathBuf },
}

pub async fn run_pipeline_command(cmd: PipelineCommands) -> ExitCode {
    match cmd {
        PipelineCommands::Validate { bundle } => match SceneBundle::load_from_file(&bundle) {
            Ok(parsed) => {
                println!(
                    "Valid SceneBundle '{}' ({} scenes, {} cues, {} fps)",
                    parsed.lesson_code,
                    parsed.scenes.len(),
                    parsed.cues.len(),
                    parsed.fps
                );
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("Invalid SceneBundle: {err}");
                ExitCode::from(1)
            }
        },
        PipelineCommands::ExportTs { out_dir } => match export_typescript_types(&out_dir) {
            Ok(()) => {
                println!("Exported TypeScript bindings to {}", out_dir.display());
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("TypeScript export failed: {err}");
                ExitCode::from(1)
            }
        },
        PipelineCommands::Build {
            lesson_dir,
            dry_run,
            db,
            hub_url,
        } => {
            if !lesson_dir.is_dir() {
                eprintln!("Lesson directory not found: {}", lesson_dir.display());
                return ExitCode::from(2);
            }
            let conn = match IzumiDb::open(&db) {
                Ok(c) => Arc::new(c),
                Err(err) => {
                    eprintln!("Failed to open DB: {err}");
                    return ExitCode::from(1);
                }
            };
            let cfg = PipelineConfig {
                hub_url,
                ..PipelineConfig::default()
            };
            match izumi_pipeline::orchestrator::run_build(&lesson_dir, &cfg, &conn, dry_run).await {
                Ok(summary) => {
                    if let Ok(out) = serde_json::to_string_pretty(&summary) {
                        println!("{out}");
                    }
                    ExitCode::from(0)
                }
                Err(err) => {
                    eprintln!("Build failed: {err}");
                    ExitCode::from(1)
                }
            }
        }
    }
}

pub fn run_sync_command(cmd: SyncCommands) -> ExitCode {
    match cmd {
        SyncCommands::Pack {
            lesson_dir,
            book,
            lesson,
            status,
        } => match izumi_sync::pack_handoff(&lesson_dir, &book, &lesson, &status) {
            Ok(manifest) => {
                println!(
                    "Packed {} files -> {} ({})",
                    manifest.files.len(),
                    manifest.drive_relative_dir,
                    manifest.status
                );
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("Handoff pack failed: {err}");
                ExitCode::from(1)
            }
        },
        SyncCommands::Verify { lesson_dir } => match izumi_sync::verify_handoff(&lesson_dir) {
            Ok(manifest) => {
                println!(
                    "Verified {} files for '{}' (SHA256 OK)",
                    manifest.files.len(),
                    manifest.lesson_code
                );
                ExitCode::from(0)
            }
            Err(err) => {
                eprintln!("Handoff verify failed: {err}");
                ExitCode::from(1)
            }
        },
    }
}
