use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Subcommand};
use izumi_db::IzumiDb;
use izumi_mcp::McpContext;
use izumi_media::mix::{MixOptions, DEFAULT_DUCK_RATIO, DEFAULT_DUCK_THRESHOLD, DEFAULT_MUSIC_DB};
use izumi_media::video_qc::{check_video, default_report_path, VideoSpec};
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
    /// Nối intro logo 16:9 với intro của bài
    BrandConcat {
        clip: PathBuf,

        #[arg(short, long)]
        out: PathBuf,

        #[command(flatten)]
        common: AssetArgs,
    },
    /// Gắn logo góc (Short: thêm intro dọc) vào video đã mix
    BrandApply {
        video: PathBuf,

        #[arg(short, long)]
        out: PathBuf,

        #[arg(long)]
        short: bool,

        #[command(flatten)]
        common: AssetArgs,
    },
    /// Trộn nhạc nền (ducking), chuông chương và hiệu ứng vào video
    Mix {
        video: PathBuf,

        #[arg(short, long)]
        out: PathBuf,

        #[arg(long)]
        markers: Option<PathBuf>,

        #[arg(long)]
        bgm: Option<PathBuf>,

        #[arg(long)]
        mood: Option<String>,

        #[arg(long)]
        ink_events: Option<PathBuf>,

        #[arg(long)]
        sfx_events: Option<PathBuf>,

        #[arg(long, default_value_t = DEFAULT_MUSIC_DB, allow_negative_numbers = true)]
        music_db: f64,

        #[arg(long, default_value_t = DEFAULT_DUCK_THRESHOLD)]
        duck_threshold: f64,

        #[arg(long, default_value_t = DEFAULT_DUCK_RATIO)]
        duck_ratio: f64,

        #[arg(long, default_value_t = 0.0)]
        bgm_delay: f64,

        #[command(flatten)]
        common: AssetArgs,
    },
    /// Sinh nhạc đệm và hiệu ứng cơ bản (CC0) vào assets/audio
    MakeSounds {
        #[command(flatten)]
        common: AssetArgs,
    },
    /// Kiểm video cuối: khung, codec, âm lượng, khung đen; ghi file đuôi .qc-video.json cạnh video
    QcVideo {
        video: PathBuf,

        /// Short: 1080x1920, dưới 60 s
        #[arg(long)]
        short: bool,

        #[arg(long)]
        json: Option<PathBuf>,

        #[arg(long, default_value_t = 3_600_000)]
        timeout_ms: u64,
    },
}

#[derive(Debug, Args)]
pub struct AssetArgs {
    /// Thư mục assets của OpenCut; mặc định `IZUMI_ASSETS_DIR`, rồi tìm từ thư mục hiện tại lên
    #[arg(long)]
    assets_dir: Option<PathBuf>,

    #[arg(long, default_value_t = 3_600_000)]
    timeout_ms: u64,
}

impl AssetArgs {
    fn dir(&self) -> Result<PathBuf, String> {
        // CLONE_REASON: trả đường dẫn sở hữu, args chỉ được mượn
        let explicit = self.assets_dir.clone();
        if let Some(dir) =
            explicit.or_else(|| std::env::var_os("IZUMI_ASSETS_DIR").map(PathBuf::from))
        {
            return Ok(dir);
        }
        let cwd = std::env::current_dir().map_err(|e| e.to_string())?;
        cwd.ancestors()
            .flat_map(|base| [base.join("assets"), base.join("apps/opencut/assets")])
            .find(|dir| dir.join("brand").is_dir())
            .ok_or_else(|| {
                "không tìm thấy assets/brand; truyền --assets-dir hoặc đặt IZUMI_ASSETS_DIR"
                    .to_string()
            })
    }
}

fn media_exit(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
    }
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
        MediaCommands::BrandConcat { clip, out, common } => media_exit(
            async {
                let brand = common.dir()?.join("brand");
                izumi_media::brand::concat(&brand, &clip, &out, common.timeout_ms)
                    .await
                    .map_err(|e| e.to_string())?;
                println!("{}", out.display());
                Ok(())
            }
            .await,
        ),
        MediaCommands::BrandApply {
            video,
            out,
            short,
            common,
        } => media_exit(
            async {
                let brand = common.dir()?.join("brand");
                izumi_media::brand::apply(&brand, &video, &out, short, common.timeout_ms)
                    .await
                    .map_err(|e| e.to_string())?;
                println!("{}", out.display());
                Ok(())
            }
            .await,
        ),
        MediaCommands::Mix {
            video,
            out,
            markers,
            bgm,
            mood,
            ink_events,
            sfx_events,
            music_db,
            duck_threshold,
            duck_ratio,
            bgm_delay,
            common,
        } => media_exit(
            async {
                let mut opts = MixOptions::new(video, out, common.dir()?.join("audio"));
                opts.markers = markers;
                opts.bgm = bgm;
                opts.mood = mood;
                opts.ink_events = ink_events;
                opts.sfx_events = sfx_events;
                opts.music_db = music_db;
                opts.duck_threshold = duck_threshold;
                opts.duck_ratio = duck_ratio;
                opts.bgm_delay_s = bgm_delay;
                izumi_media::mix::mix(&opts, common.timeout_ms)
                    .await
                    .map_err(|e| e.to_string())?;
                println!("{}", opts.out.display());
                Ok(())
            }
            .await,
        ),
        MediaCommands::MakeSounds { common } => media_exit(
            async {
                let audio = common.dir()?.join("audio");
                izumi_media::sounds::make(&audio, common.timeout_ms)
                    .await
                    .map_err(|e| e.to_string())
            }
            .await,
        ),
        MediaCommands::QcVideo {
            video,
            short,
            json,
            timeout_ms,
        } => {
            let report_path = json.unwrap_or_else(|| default_report_path(&video));
            match check_video(&video, VideoSpec::lesson(short), &report_path, timeout_ms).await {
                Ok(report) => {
                    for (name, ok) in &report.checks {
                        println!("  {} {name}", if *ok { "ok  " } else { "FAIL" });
                    }
                    println!("{} {}", report.status, report_path.display());
                    ExitCode::from(u8::from(!report.passed()))
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::from(2)
                }
            }
        }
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
