use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Subcommand;
use izumi_db::IzumiDb;
use izumi_pipeline::clients::PipelineConfig;
use izumi_pipeline::orchestrator::{run_plan_with_db, verify_preview_gate};
use izumi_pipeline::plan::{build_lesson_plan, BuildStage, PlanEnv, PlanOptions, VisualsSource};
use izumi_pipeline::preview_stamp::InputDigest;
use izumi_pipeline::schema::{export_typescript_types, SceneBundle};

#[derive(Debug, Subcommand)]
pub enum PipelineCommands {
    /// Validate a declarative scene_bundle.json file
    Validate { bundle: PathBuf },
    /// Export auto-generated TypeScript definitions (ts-rs) for Remotion
    ExportTs { out_dir: PathBuf },
    /// Run Gate checks, validate bundle/plan, and orchestrate lesson build
    Build(Box<BuildArgs>),
    /// Bước 2b native: sinh ảnh/SFX qua IMEJI v2 từ storyboard đã duyệt (thay `2b_gen_assets.py`)
    Assets2b(Box<Assets2bArgs>),
    /// Bước 3.4 native: dựng shot Blender (blender_shots/*.json) với cache khóa nội dung và một lease GPU cho cả lô
    BlenderShots(Box<BlenderShotsArgs>),
    /// Bước 3.2 native: tổng hợp hội thoại qua textts với cache khóa nội dung (thay lời gọi tts trong `opencut_ptc.py`)
    Tts(Box<TtsArgs>),
    /// Chạy bài QBank native (--question / --chapter), thay `opencut_ptc.py lesson`
    Qbank(Box<QbankArgs>),
}

#[derive(Debug, clap::Args)]
pub struct QbankArgs {
    /// Thư mục đầu ra cho bài QBank
    #[arg(long)]
    pub out: PathBuf,

    /// Tên bài (mặc định: tên thư mục --out)
    #[arg(long)]
    pub name: Option<String>,

    /// Tiêu đề bài học
    #[arg(long)]
    pub title: Option<String>,

    /// ID câu hỏi QBank (có thể lặp lại nhiều lần)
    #[arg(long = "question")]
    pub questions: Vec<u64>,

    /// ID chương QBank (lấy toàn bộ câu nghe trong chương)
    #[arg(long)]
    pub chapter: Option<u64>,

    /// Giới hạn số câu khi dùng --chapter (0 = không giới hạn)
    #[arg(long, default_value_t = 0)]
    pub limit: usize,

    /// Giai đoạn cần chạy: all, tts, scenes, render
    #[arg(long, default_value = "all")]
    pub stage: String,

    /// Chỉ sinh kịch bản và kiểm tra, không gọi TTS/render
    #[arg(long)]
    pub dry_run: bool,

    /// Số lượt thử lại tối đa khi Engine QC dạy reading mới
    #[arg(long, default_value_t = 2)]
    pub max_attempts: usize,

    /// Địa chỉ Hub (mặc định: IZUMI_HUB_URL hoặc http://127.0.0.1:8700)
    #[arg(long)]
    pub hub_url: Option<String>,

    /// Thư mục gốc `apps/opencut` (tự suy ra từ --out nếu bỏ trống)
    #[arg(long)]
    pub repo_dir: Option<PathBuf>,
}

#[derive(Debug, clap::Args)]
pub struct TtsArgs {
    /// File JSON chứa đúng thân `POST /api/v1/dialogue` mà Python đã dựng
    #[arg(long)]
    pub body: PathBuf,

    /// Thư mục đích của mp3, srt, timeline và meta
    #[arg(long)]
    pub out_dir: PathBuf,

    /// Tên gốc của bài, ví dụ `1-02`
    #[arg(long)]
    pub name: String,

    /// Địa chỉ textts (mặc định: biến TEXTTS_URL, rồi http://127.0.0.1:8000)
    #[arg(long)]
    pub textts_url: Option<String>,
}

#[derive(Debug, clap::Args)]
pub struct BlenderShotsArgs {
    /// Thư mục bài (chứa blender_shots/*.json)
    pub lesson_dir: PathBuf,

    /// Chỉ liệt kê shot nào cần dựng, không khởi chạy Blender, không xin lease
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, clap::Args)]
pub struct Assets2bArgs {
    /// Thư mục bài (chứa storyboard.json đã duyệt), hoặc chính file storyboard.json
    pub lesson_dir: PathBuf,

    /// Chỉ liệt kê yêu cầu, không gọi IMEJI, không xin lease
    #[arg(long)]
    pub dry_run: bool,

    /// Không gọi /system/unload sau batch (giữ VRAM)
    #[arg(long)]
    pub keep_vram: bool,

    /// Giải image_prompt trong file `<bai>.visuals.json` này thay vì đọc storyboard
    #[arg(long)]
    pub visuals: Option<PathBuf>,

    /// Địa chỉ IMEJI v2 (mặc định: biến IMEJI_V2_URL, rồi http://127.0.0.1:8002)
    #[arg(long)]
    pub imeji_url: Option<String>,

    /// Thư mục gốc IMEJI (mặc định: biến IMEJI_ROOT, rồi `ROOT/services/imeji`)
    #[arg(long)]
    pub imeji_root: Option<PathBuf>,
}

#[derive(Debug, clap::Args)]
pub struct BuildArgs {
    pub lesson_dir: PathBuf,

    #[arg(long)]
    pub dry_run: bool,

    /// Stage to run: `all` (full) or `preview`
    #[arg(long, default_value = "all")]
    pub stage: String,

    /// Override lesson title
    #[arg(long)]
    pub title: Option<String>,

    /// JLPT level (N5..N1)
    #[arg(long, default_value = "N5")]
    pub level: String,

    /// Print the generated BuildPlan as JSON without running anything
    #[arg(long)]
    pub plan_json: bool,

    /// List step labels for the selected stage and exit
    #[arg(long)]
    pub list_steps: bool,

    /// Resume from a specific step label (e.g. `render`, `qc video`)
    #[arg(long = "from")]
    pub from_step: Option<String>,

    /// Reason to bypass the preview/DOM gate when running full build
    #[arg(long)]
    pub override_preview_gate: Option<String>,

    /// Reason to bypass the offline DB Quality Gate when running `--stage all` (stored on latest `run_id`)
    #[arg(long)]
    pub override_quality_gate: Option<String>,

    /// Path to `apps/opencut` repo root (auto-detected from lesson_dir if omitted)
    #[arg(long)]
    pub repo_dir: Option<PathBuf>,

    /// Force legacy declarative `scene_bundle.json` skeleton path
    #[arg(long)]
    pub bundle_only: bool,

    /// Nguồn visuals: `auto` (mặc định, dùng `visuals.toml`) hoặc `toml` (bắt buộc có file)
    #[arg(long, default_value = "auto")]
    pub visuals: String,

    #[arg(long)]
    pub db: Option<PathBuf>,

    #[arg(long, default_value = "http://127.0.0.1:8700")]
    pub hub_url: String,

    /// Gộp bước `dom audit` + `preview` thành 1 bước `audit preview` (dùng chung 1 Chromium)
    #[arg(long)]
    pub audit_preview: bool,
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
    /// Back up *.final.mp4 videos to Google Drive using resumable upload + SHA-256 check
    Backup {
        /// Optional single lesson directory (defaults to all lessons in --lessons-dir)
        lesson_dir: Option<PathBuf>,

        /// Root lessons directory when lesson_dir is omitted
        #[arg(long, default_value = "apps/opencut/lessons")]
        lessons_dir: PathBuf,

        /// Target Google Drive root folder ID
        #[arg(long, default_value = izumi_sync::backup::DEFAULT_YOUTUBE_DRIVE_ID)]
        drive_root: String,

        /// Google Drive OAuth access token (defaults to GDRIVE_ACCESS_TOKEN env var)
        #[arg(long)]
        token: Option<String>,

        /// Print planned backup actions without uploading
        #[arg(long)]
        dry_run: bool,

        /// Print JSON summary to stdout
        #[arg(long)]
        json: bool,
    },
    /// Show YouTube Data API daily quota usage and next Pacific midnight reset
    Quota {
        /// Path to quota.json ledger
        #[arg(long, default_value = "apps/opencut/lessons/_jobs/quota.json")]
        ledger: PathBuf,

        /// Daily quota unit limit
        #[arg(long, default_value_t = izumi_sync::quota::DEFAULT_DAILY_LIMIT)]
        limit: u64,

        /// Print JSON output to stdout
        #[arg(long)]
        json: bool,
    },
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
        PipelineCommands::Assets2b(args) => run_assets2b(*args).await,
        PipelineCommands::BlenderShots(args) => run_blender_shots(*args).await,
        PipelineCommands::Tts(args) => run_tts(*args).await,
        PipelineCommands::Qbank(args) => run_qbank(*args).await,
        PipelineCommands::Build(args) => {
            let BuildArgs {
                lesson_dir,
                dry_run,
                stage,
                title,
                level,
                plan_json,
                list_steps,
                from_step,
                override_preview_gate,
                override_quality_gate,
                repo_dir,
                bundle_only,
                visuals,
                db,
                hub_url,
                audit_preview,
            } = *args;
            // I/O không đồng bộ: tránh chặn runtime tokio bằng is_dir()/is_file()/canonicalize.
            let is_dir = tokio::fs::metadata(&lesson_dir)
                .await
                .map(|m| m.is_dir())
                .unwrap_or(false);
            if !is_dir {
                eprintln!("Lesson directory not found: {}", lesson_dir.display());
                return ExitCode::from(2);
            }

            let has_visuals_toml = tokio::fs::metadata(lesson_dir.join("visuals.toml"))
                .await
                .map(|m| m.is_file())
                .unwrap_or(false);
            let use_lesson_plan = !bundle_only
                && (has_visuals_toml || plan_json || list_steps || from_step.is_some());

            if use_lesson_plan {
                let parsed_stage = match parse_build_stage(&stage) {
                    Some(s) => s,
                    None => {
                        eprintln!("Invalid --stage '{stage}' (expected 'all' or 'preview')");
                        return ExitCode::from(2);
                    }
                };
                let raw_lesson = tokio::fs::canonicalize(&lesson_dir)
                    .await
                    .unwrap_or(lesson_dir);
                let abs_lesson = strip_win_verbatim(raw_lesson);
                let opencut_root = repo_dir.unwrap_or_else(|| infer_opencut_repo_dir(&abs_lesson));
                let env = PlanEnv {
                    repo_dir: opencut_root,
                    python_bin: "python".to_string(),
                    bun_bin: "bun".to_string(),
                    node_bin: "node".to_string(),
                };
                let visuals = match parse_visuals_source(&visuals) {
                    Some(v) => v,
                    None => {
                        eprintln!("Invalid --visuals '{visuals}' (expected 'auto' or 'toml')");
                        return ExitCode::from(2);
                    }
                };
                let opts = PlanOptions {
                    stage: parsed_stage,
                    title_override: title,
                    level,
                    visuals,
                    combined_audit_preview: audit_preview,
                };
                let plan = match build_lesson_plan(&abs_lesson, &env, &opts) {
                    Ok(p) => p,
                    Err(err) => {
                        eprintln!("Failed to build plan: {err}");
                        return ExitCode::from(2);
                    }
                };

                if list_steps {
                    for (idx, step) in plan.steps.iter().enumerate() {
                        println!("{}. {}", idx + 1, step.label);
                    }
                    return ExitCode::from(0);
                }

                if plan_json {
                    match serde_json::to_string_pretty(&plan) {
                        Ok(out) => {
                            println!("{out}");
                            return ExitCode::from(0);
                        }
                        Err(err) => {
                            eprintln!("Failed to serialize plan: {err}");
                            return ExitCode::from(1);
                        }
                    }
                }

                if !dry_run && parsed_stage == BuildStage::Full {
                    if let Err(err) =
                        verify_preview_gate(&abs_lesson, override_preview_gate.as_deref())
                    {
                        eprintln!("Preview gate blocked full build: {err}");
                        return ExitCode::from(2);
                    }
                }

                let db_path = resolve_pipeline_db_path(db.as_deref(), &abs_lesson);
                let conn = match IzumiDb::open(&db_path) {
                    Ok(c) => Arc::new(c),
                    Err(err) => {
                        eprintln!("Failed to open DB: {err}");
                        return ExitCode::from(1);
                    }
                };

                if !dry_run && parsed_stage == BuildStage::Full {
                    if let Err(err) = verify_offline_quality_gate(
                        &abs_lesson,
                        &conn,
                        override_quality_gate.as_deref(),
                    ) {
                        eprintln!("Quality gate blocked --stage all: {err}");
                        return ExitCode::from(2);
                    }
                }

                // Dấu băm preview chỉ ghi cho lượt chạy đủ bước: `--from` có thể dùng lại
                // đầu ra cũ nên giữ nguyên dấu cũ (đầu vào đổi thì cổng sẽ chặn).
                let preview_inputs =
                    if !dry_run && parsed_stage == BuildStage::Preview && from_step.is_none() {
                        match InputDigest::remove_stamp(&abs_lesson)
                            .and_then(|()| InputDigest::compute(&abs_lesson))
                        {
                            Ok(digest) => Some(digest),
                            Err(err) => {
                                eprintln!("Failed to hash preview inputs: {err}");
                                return ExitCode::from(1);
                            }
                        }
                    } else {
                        None
                    };

                match run_plan_with_db(
                    &plan,
                    &abs_lesson,
                    &conn,
                    from_step.as_deref(),
                    &hub_url,
                    None,
                    dry_run,
                )
                .await
                {
                    Ok(report) => {
                        if let Some(before) = preview_inputs {
                            if let Err(err) = stamp_preview(&abs_lesson, &before) {
                                eprintln!("Preview not stamped: {err}");
                                return ExitCode::from(2);
                            }
                        }
                        if !dry_run && parsed_stage == BuildStage::Preview {
                            if let Err(err) =
                                verify_preview_gate(&abs_lesson, override_preview_gate.as_deref())
                            {
                                eprintln!("Preview gate failed after preview stage: {err}");
                                return ExitCode::from(2);
                            }
                        }
                        if let Ok(out) = serde_json::to_string_pretty(&report) {
                            println!("{out}");
                        }
                        ExitCode::from(0)
                    }
                    Err(err) => {
                        eprintln!("Build failed: {err}");
                        ExitCode::from(1)
                    }
                }
            } else {
                let db_path = resolve_pipeline_db_path(db.as_deref(), &lesson_dir);
                let conn = match IzumiDb::open(&db_path) {
                    Ok(c) => Arc::new(c),
                    Err(err) => {
                        eprintln!("Failed to open DB: {err}");
                        return ExitCode::from(1);
                    }
                };

                // Đường bundle cũng phải qua đủ hai cổng, không được thành lối đi vòng.
                if !dry_run {
                    let raw = tokio::fs::canonicalize(&lesson_dir).await;
                    // CLONE_REASON: lesson_dir còn dùng cho run_build phía dưới
                    let abs_lesson = strip_win_verbatim(raw.unwrap_or_else(|_| lesson_dir.clone()));
                    if let Err(err) =
                        verify_preview_gate(&abs_lesson, override_preview_gate.as_deref())
                    {
                        eprintln!("Preview gate blocked bundle build: {err}");
                        return ExitCode::from(2);
                    }
                    if let Err(err) = verify_offline_quality_gate(
                        &abs_lesson,
                        &conn,
                        override_quality_gate.as_deref(),
                    ) {
                        eprintln!("Quality gate blocked bundle build: {err}");
                        return ExitCode::from(2);
                    }
                }

                let cfg = PipelineConfig {
                    hub_url,
                    ..PipelineConfig::default()
                };
                match izumi_pipeline::orchestrator::run_build(&lesson_dir, &cfg, &conn, dry_run)
                    .await
                {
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
}

pub async fn run_sync_command(cmd: SyncCommands) -> ExitCode {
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
        SyncCommands::Backup {
            lesson_dir,
            lessons_dir,
            drive_root,
            token,
            dry_run,
            json: as_json,
        } => {
            let tok = token
                .or_else(|| std::env::var("GDRIVE_ACCESS_TOKEN").ok())
                .unwrap_or_default();
            if !dry_run && tok.trim().is_empty() {
                eprintln!(
                    "Missing Drive token: pass --token or set GDRIVE_ACCESS_TOKEN (or --dry-run)"
                );
                return ExitCode::from(2);
            }
            let client = izumi_sync::backup::DriveBackupClient::new(tok);
            match client
                .backup_videos(lesson_dir.as_deref(), &lessons_dir, &drive_root, dry_run)
                .await
            {
                Ok(summary) => {
                    if as_json {
                        if let Ok(pretty) = serde_json::to_string_pretty(&summary) {
                            println!("{pretty}");
                        }
                    } else {
                        println!(
                            "Backup: uploaded={}, skipped={}, failed={} ({} item(s))",
                            summary.uploaded,
                            summary.skipped,
                            summary.failed,
                            summary.items.len()
                        );
                    }
                    ExitCode::from(if summary.failed == 0 { 0 } else { 1 })
                }
                Err(err) => {
                    eprintln!("Backup failed: {err}");
                    ExitCode::from(1)
                }
            }
        }
        SyncCommands::Quota {
            ledger,
            limit,
            json: as_json,
        } => {
            let q = izumi_sync::quota::QuotaLedger::new(ledger, limit);
            let now = chrono::Utc::now();
            let day = izumi_sync::quota::pacific_day(now);
            let reset = izumi_sync::quota::next_reset(now);
            match (q.used(Some(&day)), q.remaining(Some(&day))) {
                (Ok(used), Ok(remaining)) => {
                    if as_json {
                        let out = serde_json::json!({
                            "pacific_day": day,
                            "used": used,
                            "remaining": remaining,
                            "limit": limit,
                            "next_reset_utc": reset.to_rfc3339(),
                        });
                        if let Ok(pretty) = serde_json::to_string_pretty(&out) {
                            println!("{pretty}");
                        }
                    } else {
                        let reset_str = reset.to_rfc3339();
                        println!(
                            "YouTube Quota ({day}): used={used}/{limit}, remaining={remaining}, reset={reset_str}"
                        );
                    }
                    ExitCode::from(0)
                }
                (Err(err), _) | (_, Err(err)) => {
                    eprintln!("Failed to read quota ledger: {err}");
                    ExitCode::from(1)
                }
            }
        }
    }
}

fn parse_visuals_source(raw: &str) -> Option<VisualsSource> {
    match raw {
        "auto" => Some(VisualsSource::Auto),
        "toml" => Some(VisualsSource::Toml),
        _ => None,
    }
}

fn parse_build_stage(raw: &str) -> Option<BuildStage> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "all" | "full" => Some(BuildStage::Full),
        "preview" => Some(BuildStage::Preview),
        _ => None,
    }
}

fn infer_opencut_repo_dir(lesson_dir: &Path) -> PathBuf {
    if let Some(lessons_dir) = lesson_dir.parent() {
        if lessons_dir.file_name().and_then(|n| n.to_str()) == Some("lessons") {
            if let Some(repo) = lessons_dir.parent() {
                return repo.to_path_buf();
            }
        }
    }
    std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join("apps")
        .join("opencut")
}

/// Tổ tiên gần nhất của thư mục bài chứa `packages/izumi_blender`, tức gốc repo Izumi.
fn find_repo_root(lesson_dir: &Path) -> Option<PathBuf> {
    let abs = strip_win_verbatim(std::fs::canonicalize(lesson_dir).ok()?);
    abs.ancestors()
        .find(|dir| dir.join("packages").join("izumi_blender").is_dir())
        .map(Path::to_path_buf)
}

/// Gốc repo cho lệnh nhận thư mục bài: `IZUMI_ROOT` nếu có, rồi suy từ thư mục bài, rồi cwd.
fn repo_root_for_lesson(lesson_dir: &Path) -> PathBuf {
    let has_env_root = std::env::var("IZUMI_ROOT").is_ok_and(|v| !v.trim().is_empty());
    if !has_env_root {
        if let Some(root) = find_repo_root(lesson_dir) {
            return root;
        }
    }
    crate::resolve_root(None)
}

/// Bước 2b native: đọc cấu hình, chạy `izumi_pipeline::assets2b::run`, in đúng dòng kết quả như `2b_gen_assets.py`.
async fn run_tts(args: TtsArgs) -> ExitCode {
    let root = crate::resolve_root(None);
    let textts_url = args
        .textts_url
        .or_else(|| {
            std::env::var("TEXTTS_URL")
                .ok()
                .filter(|v| !v.trim().is_empty())
        })
        .unwrap_or_else(|| "http://127.0.0.1:8000".to_string());
    let hub_url = PipelineConfig::default().hub_url;

    let raw = match std::fs::read_to_string(&args.body) {
        Ok(text) => text,
        Err(err) => {
            eprintln!("[tts] FAIL: không đọc được {}: {err}", args.body.display());
            return ExitCode::from(1);
        }
    };
    let body: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("[tts] FAIL: JSON của {} hỏng: {err}", args.body.display());
            return ExitCode::from(1);
        }
    };

    let db_path = root.join("workspace").join("opencut.db");
    let db = match IzumiDb::open(&db_path) {
        Ok(db) => db,
        Err(err) => {
            eprintln!("[tts] FAIL: không mở được {}: {err}", db_path.display());
            return ExitCode::from(1);
        }
    };

    let cfg = izumi_pipeline::tts::TtsConfig {
        textts_url,
        hub_url,
        out_dir: args.out_dir,
        name: args.name.clone(),
    };
    match izumi_pipeline::tts::run_dialogue(&body, &cfg, &db).await {
        Ok(outcome) => {
            let status = match outcome.status {
                izumi_pipeline::tts::TtsStatus::Cached => "cached",
                izumi_pipeline::tts::TtsStatus::Rendered => "rendered",
            };
            let mut response = outcome.response;
            if let Some(obj) = response.as_object_mut() {
                obj.insert("izumi_status".to_string(), serde_json::json!(status));
                obj.insert("izumi_key".to_string(), serde_json::json!(outcome.key));
            }
            println!("IZUMI_TTS_RESULT {response}");
            eprintln!(
                "[tts] {status}: {} ({})",
                args.name,
                outcome.audio.display()
            );
            ExitCode::from(0)
        }
        Err(err) => {
            eprintln!("[tts] FAIL: {}: {err}", args.name);
            ExitCode::from(1)
        }
    }
}

async fn run_blender_shots(args: BlenderShotsArgs) -> ExitCode {
    let root = repo_root_for_lesson(&args.lesson_dir);
    let hub_url = PipelineConfig::default().hub_url;
    let mut cfg = izumi_pipeline::blender::BlenderShotsConfig::new(&root, hub_url);
    cfg.dry_run = args.dry_run;
    cfg.python_bin = std::env::var("IZUMI_PYTHON")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "python".to_string());
    cfg.blender_bin = std::env::var("BLENDER_BIN")
        .ok()
        .filter(|v| !v.trim().is_empty());

    let db_path = root.join("workspace").join("opencut.db");
    let db = match IzumiDb::open(&db_path) {
        Ok(db) => db,
        Err(err) => {
            eprintln!(
                "[blender_shots] FAIL: không mở được {}: {err}",
                db_path.display()
            );
            return ExitCode::from(1);
        }
    };

    let name = args
        .lesson_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match izumi_pipeline::blender::run_shots(&args.lesson_dir, &cfg, &db).await {
        Ok(outcome) => {
            for shot in &outcome.shots {
                println!(
                    "[blender_shots] {:?}: {} -> {}",
                    shot.status,
                    shot.stem,
                    shot.output.display()
                );
            }
            println!("[blender_shots] OK: {name} ({} shot)", outcome.shots.len());
            ExitCode::from(0)
        }
        Err(err) => {
            eprintln!("[blender_shots] FAIL: {name}: {err}");
            ExitCode::from(1)
        }
    }
}

async fn run_assets2b(mut args: Assets2bArgs) -> ExitCode {
    // Nhận cả đường dẫn storyboard.json, như `2b_gen_assets.py`.
    if args.lesson_dir.ends_with("storyboard.json") {
        args.lesson_dir.pop();
    }
    let root = repo_root_for_lesson(&args.lesson_dir);
    let hub_url = PipelineConfig::default().hub_url;
    let mut cfg = izumi_pipeline::assets2b::Assets2bConfig::for_project(
        &root,
        &hub_url,
        args.imeji_url,
        args.imeji_root,
    );
    cfg.dry_run = args.dry_run;
    cfg.unload_after = !args.keep_vram;

    let db_path = izumi_pipeline::assets2b::project_db_path(&root);
    let db = match IzumiDb::open(&db_path) {
        Ok(db) => db,
        Err(err) => {
            eprintln!(
                "[2b_gen_assets] FAIL: không mở được {}: {err}",
                db_path.display()
            );
            return ExitCode::from(1);
        }
    };

    if let Some(visuals) = args.visuals {
        return match izumi_pipeline::assets2b::resolve_visuals(&visuals, &cfg, &db).await {
            Ok(generated) => {
                println!(
                    "[2b_gen_assets] OK: {} (generated={generated})",
                    visuals.display()
                );
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("[2b_gen_assets] FAIL: {err}");
                ExitCode::from(1)
            }
        };
    }

    let name = args
        .lesson_dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    match izumi_pipeline::assets2b::run(&args.lesson_dir, &cfg, &db).await {
        Ok(outcome) => {
            println!(
                "[2b_gen_assets] OK: {name} (has_requests={}, manifest={})",
                outcome.has_requests,
                outcome.manifest_path.display()
            );
            ExitCode::from(0)
        }
        Err(err) => {
            eprintln!("[2b_gen_assets] FAIL: {err}");
            ExitCode::from(1)
        }
    }
}

/// Bỏ tiền tố verbatim `\\?\` trên Windows để Python/Node chuẩn hóa được `..` (tránh WinError 123).
/// Ghi dấu băm preview, trừ khi đầu vào bị sửa trong lúc đang dựng.
fn stamp_preview(lesson_dir: &Path, before: &InputDigest) -> Result<(), String> {
    let after = InputDigest::compute(lesson_dir).map_err(|e| e.to_string())?;
    let changed = after.changed_from(before);
    if !changed.is_empty() {
        return Err(format!(
            "inputs changed while the preview was building: {}",
            changed.join(", ")
        ));
    }
    after.write_stamp(lesson_dir).map_err(|e| e.to_string())
}

fn verify_offline_quality_gate(
    lesson_dir: &Path,
    db: &IzumiDb,
    override_reason: Option<&str>,
) -> Result<(), String> {
    use izumi_gate::asset_extract::{detect_lesson_asset_mode, LessonAssetMode};

    if detect_lesson_asset_mode(lesson_dir) == LessonAssetMode::LegacyExempt {
        return Ok(());
    }

    let lesson_id = lesson_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("lesson");
    let clean_override = override_reason.map(str::trim).filter(|r| !r.is_empty());

    let current_hash = InputDigest::compute(lesson_dir)
        .map_err(|e| format!("failed to hash lesson inputs: {e}"))?
        .fingerprint();

    match db
        .latest_quality_score_for_target("lesson", lesson_id)
        .map_err(|e| format!("DB lookup failed: {e}"))?
    {
        Some(latest) => {
            let accepted = latest.passed
                || latest.verdict == "PASS"
                || latest
                    .override_reason
                    .as_deref()
                    .is_some_and(|s| !s.trim().is_empty());
            // Điểm (hay override) chỉ có giá trị cho đúng bộ đầu vào đã được xét.
            let same_inputs = db
                .quality_inputs_hash(&latest.id)
                .map_err(|e| format!("DB lookup failed: {e}"))?
                .is_some_and(|hash| hash == current_hash);
            if accepted && same_inputs {
                return Ok(());
            }
            if let Some(reason) = clean_override {
                db.set_quality_override(&latest.id, reason)
                    .and_then(|_| db.set_quality_inputs_hash(&latest.id, &current_hash))
                    .map_err(|e| format!("failed to persist quality override: {e}"))?;
                return Ok(());
            }
            let problem = if accepted {
                "was judged on different lesson inputs".to_string()
            } else {
                format!(
                    "has verdict={} (score={}/100)",
                    latest.verdict, latest.total_score
                )
            };
            Err(format!(
                "latest run_id='{}' for '{lesson_id}' {problem}; run 'izumi gate score' or pass --override-quality-gate \"<reason>\"",
                latest.id
            ))
        }
        None => {
            if let Some(reason) = clean_override {
                let ts = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos())
                    .unwrap_or(0);
                let run_id = format!("override-{}-{ts}", std::process::id());
                let input = izumi_db::QualityScoreInput {
                    // CLONE_REASON: populate id for audit insert and override update
                    id: run_id.clone(),
                    target_type: "lesson".to_string(),
                    target_id: lesson_id.to_string(),
                    profile: "japanese_lesson_v1".to_string(),
                    rubric_version: izumi_gate::rubric::load_rubric("japanese_lesson_v1", None)
                        .map(|r| r.version)
                        .unwrap_or_else(|_| "1.0".to_string()),
                    total_score: 0,
                    passed: false,
                    verdict: "PENDING_HUMAN_REVIEW".to_string(),
                    asset_counts_json: "{}".to_string(),
                    pillars_json: "[]".to_string(),
                    critic_notes_json: "[\"override without prior quality score\"]".to_string(),
                };
                db.record_quality_score(&input)
                    .map_err(|e| format!("failed to record override audit row: {e}"))?;
                db.set_quality_override(&run_id, reason)
                    .and_then(|_| db.set_quality_inputs_hash(&run_id, &current_hash))
                    .map_err(|e| format!("failed to persist quality override: {e}"))?;
                return Ok(());
            }
            Err(format!(
                "no quality score found in DB for '{lesson_id}'; run 'izumi gate score {}' first or pass --override-quality-gate \"<reason>\"",
                lesson_dir.display()
            ))
        }
    }
}

fn resolve_pipeline_db_path(explicit: Option<&Path>, lesson_dir: &Path) -> PathBuf {
    if let Some(p) = explicit {
        return p.to_path_buf();
    }
    if let Some(env_db) = std::env::var_os("IZUMI_DB_PATH").filter(|v| !v.is_empty()) {
        return PathBuf::from(env_db);
    }
    let mut bases = vec![lesson_dir.to_path_buf()];
    if let Ok(cwd) = std::env::current_dir() {
        bases.push(cwd);
    }
    for base in bases {
        for ancestor in base.ancestors() {
            let ws = ancestor.join("workspace");
            if ws.is_dir() && ancestor.join("Cargo.toml").is_file() {
                return ws.join("opencut.db");
            }
        }
    }
    PathBuf::from("workspace/opencut.db")
}

fn strip_win_verbatim(path: PathBuf) -> PathBuf {
    let Some(s) = path.to_str() else {
        return path;
    };
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{unc}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path
}

async fn run_qbank(args: QbankArgs) -> ExitCode {
    let QbankArgs {
        out,
        name,
        title,
        questions,
        chapter,
        limit,
        stage,
        dry_run,
        max_attempts,
        hub_url,
        repo_dir,
    } = args;
    if !matches!(stage.as_str(), "all" | "tts" | "scenes" | "render") {
        eprintln!("Invalid --stage '{stage}' (expected 'all', 'tts', 'scenes', or 'render')");
        return ExitCode::from(2);
    }
    let abs_raw = tokio::fs::canonicalize(&out)
        .await
        .or_else(|_| std::path::absolute(&out))
        .unwrap_or(out);
    let abs_out = strip_win_verbatim(abs_raw);
    let lesson_name = name.unwrap_or_else(|| {
        abs_out
            .file_name()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("qbank")
            .to_string()
    });
    // CLONE_REASON: dùng tên bài làm tiêu đề mặc định khi không truyền --title
    let lesson_title = title.unwrap_or_else(|| lesson_name.clone());
    let resolved_repo = repo_dir.unwrap_or_else(|| infer_opencut_repo_dir(&abs_out));
    let resolved_hub = hub_url
        .or_else(|| std::env::var("IZUMI_HUB_URL").ok())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| "http://127.0.0.1:8700".to_string());
    let mut cfg = izumi_pipeline::qbank::QbankLessonConfig::from_env(
        abs_out,
        resolved_repo,
        "node".to_string(),
        lesson_name,
        lesson_title,
        resolved_hub,
    );
    cfg.question_ids = questions;
    cfg.chapter_id = chapter;
    cfg.limit = limit;
    cfg.stage = stage;
    cfg.dry_run = dry_run;
    cfg.max_attempts = max_attempts;

    match izumi_pipeline::qbank::run_qbank_lesson(&cfg).await {
        Ok(report) => {
            if let Ok(pretty) = serde_json::to_string_pretty(&report) {
                println!("{pretty}");
            }
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("izumi pipeline qbank failed: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_win_verbatim_removes_extended_prefix() {
        assert_eq!(
            strip_win_verbatim(PathBuf::from(r"\\?\D:\AI\izumi-studio-rust")),
            PathBuf::from(r"D:\AI\izumi-studio-rust")
        );
        assert_eq!(
            strip_win_verbatim(PathBuf::from(r"\\?\UNC\server\share\file")),
            PathBuf::from(r"\\server\share\file")
        );
        assert_eq!(
            strip_win_verbatim(PathBuf::from("relative/path")),
            PathBuf::from("relative/path")
        );
        assert_eq!(strip_win_verbatim(PathBuf::new()), PathBuf::new());
    }

    #[test]
    fn parse_build_stage_accepts_all_full_preview() {
        assert_eq!(parse_build_stage("all"), Some(BuildStage::Full));
        assert_eq!(parse_build_stage("FULL"), Some(BuildStage::Full));
        assert_eq!(parse_build_stage("preview"), Some(BuildStage::Preview));
        assert_eq!(parse_build_stage("unknown"), None);
    }

    #[test]
    fn infer_opencut_repo_dir_extracts_parent_of_lessons() {
        // Dựng đường dẫn bằng join để chạy đúng trên Windows và Linux (trước đây dùng chuỗi kiểu Windows).
        let repo = PathBuf::from("izumi-studio").join("apps").join("opencut");
        let p = repo.join("lessons").join("try-n2-96-99");
        assert_eq!(infer_opencut_repo_dir(&p), repo);
    }

    #[test]
    fn find_repo_root_walks_up_from_lesson_dir() {
        let root = std::env::temp_dir().join(format!("izumi_step4_root_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let lesson = root
            .join("apps")
            .join("opencut")
            .join("lessons")
            .join("demo");
        std::fs::create_dir_all(&lesson).expect("mkdir lesson");
        std::fs::create_dir_all(root.join("packages").join("izumi_blender")).expect("mkdir pkg");

        let expected = strip_win_verbatim(std::fs::canonicalize(&root).expect("canonicalize"));
        assert_eq!(find_repo_root(&lesson), Some(expected));
        assert_eq!(find_repo_root(&root.join("missing")), None);

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn offline_quality_gate_blocks_fail_and_scopes_override_to_run_id() {
        let db = IzumiDb::open_in_memory().expect("open db");
        let tmp = std::env::temp_dir().join(format!("izumi_step4_qg_{}", std::process::id()));
        let lesson = tmp.join("demo-lesson");
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&lesson).expect("mkdir lesson");
        std::fs::write(lesson.join("storyboard.json"), "{}").expect("sb");
        std::fs::write(
            lesson.join("visuals.toml"),
            "schema = \"izumi.visuals.toml/1\"\n",
        )
        .expect("toml");

        // Missing score blocks without override.
        assert!(verify_offline_quality_gate(&lesson, &db, None).is_err());

        // Failed run blocks without override.
        let fail_row = izumi_db::QualityScoreInput {
            id: "run-fail-1".to_string(),
            target_type: "lesson".to_string(),
            target_id: "demo-lesson".to_string(),
            profile: "japanese_lesson_v1".to_string(),
            rubric_version: "1.0".to_string(),
            total_score: 70,
            passed: false,
            verdict: "FAIL".to_string(),
            asset_counts_json: "{}".to_string(),
            pillars_json: "[]".to_string(),
            critic_notes_json: "[]".to_string(),
        };
        db.record_quality_score(&fail_row).expect("insert fail");
        assert!(verify_offline_quality_gate(&lesson, &db, None).is_err());

        // Override allows and persists on run-fail-1.
        verify_offline_quality_gate(&lesson, &db, Some("human checked")).expect("override pass");
        let latest = db
            .latest_quality_score_for_target("lesson", "demo-lesson")
            .expect("lookup")
            .expect("row");
        assert_eq!(latest.override_reason.as_deref(), Some("human checked"));

        // A newer failed run_id is blocked again (not permanently unlocked by lesson_id).
        let mut fail_row_2 = fail_row;
        fail_row_2.id = "run-fail-2".to_string();
        db.record_quality_score(&fail_row_2).expect("insert fail 2");
        assert!(verify_offline_quality_gate(&lesson, &db, None).is_err());

        // A PASS only counts for the inputs it judged.
        let mut pass_row = fail_row_2;
        pass_row.id = "run-pass".to_string();
        pass_row.passed = true;
        pass_row.verdict = "PASS".to_string();
        db.record_quality_score(&pass_row).expect("insert pass");
        assert!(verify_offline_quality_gate(&lesson, &db, None).is_err());
        let hash = InputDigest::compute(&lesson).expect("hash").fingerprint();
        db.set_quality_inputs_hash("run-pass", &hash).expect("bind");
        verify_offline_quality_gate(&lesson, &db, None).expect("bound pass");
        std::fs::write(lesson.join("storyboard.json"), r#"{"title":"edited"}"#).expect("edit");
        let err = verify_offline_quality_gate(&lesson, &db, None).expect_err("stale score");
        assert!(err.contains("different lesson inputs"), "got: {err}");

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
