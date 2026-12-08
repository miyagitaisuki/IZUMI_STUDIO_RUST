//! CLI subcommands for Golden Canary (`izumi gate canary freeze | run`).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Args, Subcommand};
use izumi_db::IzumiDb;
use izumi_gate::asset_extract::{
    extract_lesson_assets, DEFAULT_MIN_IMAGE_HEIGHT, DEFAULT_MIN_IMAGE_WIDTH,
};
use izumi_gate::rubric::load_rubric;
use izumi_gate::scorecard::{AssetContract, AssetInventory};
use izumi_pipeline::canary::{
    discover_canary_cases, freeze_canary_case, run_canary_case, CanaryStatus, FreezeCanaryInput,
};
use izumi_pipeline::preview_manifest::PreviewManifest;
use izumi_pipeline::quality_gate::{BlindCriticConfig, DEFAULT_CRITIC_TIMEOUT_SECS};

const ALLOWED_PREVIEW_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp"];

#[derive(Debug, Subcommand)]
pub enum CanaryCommands {
    /// Freeze a lesson's preview frames, manifest, and asset contracts as a Golden Canary case
    Freeze(CanaryFreezeArgs),
    /// Run Blind Critic against frozen Golden Canary cases (±3 pts Warning + N=2, >= ±5 pts Fail)
    Run(CanaryRunArgs),
}

#[derive(Debug, Args)]
pub struct CanaryFreezeArgs {
    /// Source lesson directory containing `_preview/` and `storyboard.json`/`visuals.toml`
    pub lesson_dir: PathBuf,

    /// Canary case name (defaults to lesson directory name)
    #[arg(long)]
    pub name: Option<String>,

    /// Rubric profile name
    #[arg(long, default_value = "japanese_lesson_v1")]
    pub profile: String,

    /// Optional course tag for multi-course canary coverage (e.g. try-n2, biz-mail)
    #[arg(long)]
    pub course_tag: Option<String>,

    /// Expected baseline score (0..=100). If omitted, reads latest score from quality DB
    #[arg(long)]
    pub expected_score: Option<u32>,

    /// Optional on-disk rubrics directory overriding built-in defaults
    #[arg(long)]
    pub rubrics_dir: Option<PathBuf>,

    /// Root directory where frozen canary cases live (default: workspace/canary)
    #[arg(long, default_value = "workspace/canary")]
    pub canary_dir: PathBuf,

    /// Optional SQLite DB path for looking up latest score when `--expected-score` is omitted
    #[arg(long)]
    pub db: Option<PathBuf>,
}

#[derive(Debug, Args)]
pub struct CanaryRunArgs {
    /// Root directory containing frozen canary cases (default: workspace/canary)
    #[arg(long, default_value = "workspace/canary")]
    pub canary_dir: PathBuf,

    /// Optional profile filter (e.g. japanese_lesson_v1)
    #[arg(long)]
    pub profile: Option<String>,

    /// Optional course tag filter (e.g. try-n2)
    #[arg(long)]
    pub course_tag: Option<String>,

    /// Optional on-disk rubrics directory overriding built-in defaults
    #[arg(long)]
    pub rubrics_dir: Option<PathBuf>,

    /// Blind Critic HTTP endpoint URL (defaults to IZUMI_CRITIC_URL or built-in Gemini Critic)
    #[arg(long)]
    pub critic_url: Option<String>,

    /// Optional Bearer token for custom Critic endpoint (defaults to IZUMI_CRITIC_API_KEY)
    #[arg(long)]
    pub critic_key: Option<String>,

    /// Optional Gemini model ID override (defaults to IZUMI_CRITIC_MODEL)
    #[arg(long)]
    pub critic_model: Option<String>,

    /// Request timeout in seconds
    #[arg(long, default_value_t = DEFAULT_CRITIC_TIMEOUT_SECS)]
    pub timeout_secs: u64,

    /// Allow running a canary frozen under a different rubric version
    #[arg(long)]
    pub allow_rubric_mismatch: bool,

    /// Output JSON results to stdout
    #[arg(long)]
    pub json: bool,
}

fn collect_lesson_preview_frames(lesson_dir: &Path) -> Vec<PathBuf> {
    let preview_dir = lesson_dir.join("_preview");
    let manifest_path = preview_dir.join("manifest.json");
    if let Ok(raw) = fs::read_to_string(&manifest_path) {
        if let Ok(manifest) = PreviewManifest::parse(&raw) {
            let valid: Vec<PathBuf> = manifest
                .frames
                .into_iter()
                .filter_map(|f| {
                    let p = Path::new(&f.path);
                    let resolved = if p.is_absolute() {
                        p.to_path_buf()
                    } else {
                        let under = preview_dir.join(p);
                        if under.is_file() {
                            under
                        } else {
                            lesson_dir.join(p)
                        }
                    };
                    fs::metadata(&resolved)
                        .is_ok_and(|m| m.is_file() && m.len() > 0)
                        .then_some(resolved)
                })
                .collect();
            if !valid.is_empty() {
                return valid;
            }
        }
    }
    let Ok(entries) = fs::read_dir(&preview_dir) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            ALLOWED_PREVIEW_EXTS.contains(&ext.as_str())
                && fs::metadata(p).is_ok_and(|m| m.is_file() && m.len() > 0)
        })
        .collect();
    paths.sort();
    paths
}

fn read_json_default<T: serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

fn resolve_expected_score(
    explicit: Option<u32>,
    target_id: &str,
    db_override: Option<&Path>,
) -> Result<u32, String> {
    if let Some(score) = explicit {
        return Ok(score);
    }
    let db_path = db_override
        .map(Path::to_path_buf)
        .or_else(|| std::env::var("IZUMI_DB_PATH").ok().map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("workspace").join("opencut.db"));
    let db = IzumiDb::open(&db_path)
        .map_err(|e| format!("failed to open quality DB {}: {e}", db_path.display()))?;
    let latest = db
        .latest_quality_score_for_target("lesson", target_id)
        .map_err(|e| format!("failed to query quality DB: {e}"))?;
    match latest {
        Some(row) if row.passed => Ok(row.total_score),
        Some(row) => Err(format!(
            "latest score for '{target_id}' is {} ({}) — pass --expected-score explicitly",
            row.total_score, row.verdict
        )),
        None => Err(format!(
            "no quality score found for '{target_id}' in {} — pass --expected-score <0..100>",
            db_path.display()
        )),
    }
}

fn run_canary_freeze(args: CanaryFreezeArgs) -> ExitCode {
    if !args.lesson_dir.is_dir() {
        eprintln!("Lesson directory not found: {}", args.lesson_dir.display());
        return ExitCode::from(2);
    }
    let name = args.name.unwrap_or_else(|| {
        args.lesson_dir
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("lesson")
            .to_string()
    });
    let rubric = match load_rubric(&args.profile, args.rubrics_dir.as_deref()) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("Failed to load rubric '{}': {err}", args.profile);
            return ExitCode::from(2);
        }
    };
    let expected_score =
        match resolve_expected_score(args.expected_score, &name, args.db.as_deref()) {
            Ok(s) => s,
            Err(err) => {
                eprintln!("Cannot determine expected_score: {err}");
                return ExitCode::from(2);
            }
        };

    let frames = collect_lesson_preview_frames(&args.lesson_dir);
    let manifest_path = args.lesson_dir.join("_preview").join("manifest.json");
    let build_dir = args.lesson_dir.join("build");
    let (inventory, expected_contract, delivered_contract) = match extract_lesson_assets(
        &args.lesson_dir,
        DEFAULT_MIN_IMAGE_WIDTH,
        DEFAULT_MIN_IMAGE_HEIGHT,
    ) {
        Ok(ext) => (ext.inventory, ext.expected_contract, ext.delivered_contract),
        Err(_) => (
            read_json_default::<AssetInventory>(&build_dir.join("asset_inventory.json")),
            read_json_default::<AssetContract>(&build_dir.join("expected_contract.json")),
            read_json_default::<AssetContract>(&build_dir.join("delivered_contract.json")),
        ),
    };

    let input = FreezeCanaryInput {
        name,
        profile: rubric.name,
        rubric_version: rubric.version,
        course_tag: args.course_tag,
        expected_score,
        source_preview_frames: frames,
        source_manifest: manifest_path.is_file().then_some(manifest_path),
        inventory,
        expected_contract,
        delivered_contract,
    };

    match freeze_canary_case(&args.canary_dir, &input) {
        Ok(spec_path) => {
            println!(
                "Frozen Golden Canary '{}' (expected {}/100, {} frame(s)) -> {}",
                input.name,
                input.expected_score,
                input.source_preview_frames.len(),
                spec_path.display()
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("Failed to freeze Golden Canary: {err}");
            ExitCode::from(1)
        }
    }
}

async fn run_canary_suite(args: CanaryRunArgs) -> ExitCode {
    let cases = match discover_canary_cases(
        &args.canary_dir,
        args.profile.as_deref(),
        args.course_tag.as_deref(),
    ) {
        Ok(c) => c,
        Err(err) => {
            eprintln!("Failed to load Golden Canary cases: {err}");
            return ExitCode::from(2);
        }
    };
    if cases.is_empty() {
        eprintln!(
            "No Golden Canary cases found under {} (run `izumi gate canary freeze` first)",
            args.canary_dir.display()
        );
        return ExitCode::from(1);
    }

    let critic = BlindCriticConfig {
        endpoint: args
            .critic_url
            .or_else(|| std::env::var("IZUMI_CRITIC_URL").ok()),
        api_key: args
            .critic_key
            .or_else(|| std::env::var("IZUMI_CRITIC_API_KEY").ok()),
        gemini_api_key: std::env::var("GEMINI_API_KEY").ok(),
        gemini_model: args
            .critic_model
            .or_else(|| std::env::var("IZUMI_CRITIC_MODEL").ok()),
        gemini_base_url: std::env::var("GEMINI_API_BASE").ok(),
        timeout_secs: args.timeout_secs,
    };

    let mut results = Vec::with_capacity(cases.len());
    let mut any_fail = false;
    for (dir, spec) in &cases {
        let res = run_canary_case(
            dir,
            spec,
            args.rubrics_dir.as_deref(),
            &critic,
            args.allow_rubric_mismatch,
        )
        .await;
        if res.status == CanaryStatus::Fail {
            any_fail = true;
        }
        results.push(res);
    }

    if args.json {
        match serde_json::to_string_pretty(&results) {
            Ok(out) => println!("{out}"),
            Err(err) => {
                eprintln!("Failed to serialize canary results: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        println!("Izumi Golden Canary ({} case(s)):", results.len());
        for r in &results {
            let tag = match r.status {
                CanaryStatus::Pass => "PASS",
                CanaryStatus::Warning => "WARN",
                CanaryStatus::Fail => "FAIL",
            };
            println!(
                "  [{tag}] {} ({} v{}) expected={} runs={:?} max_delta={} — {}",
                r.name,
                r.profile,
                r.rubric_version,
                r.expected_score,
                r.scores,
                r.max_abs_delta,
                r.detail
            );
        }
    }

    ExitCode::from(if any_fail { 1 } else { 0 })
}

/// Entrypoint for `izumi gate canary <freeze|run>`.
pub async fn run_canary_command(cmd: CanaryCommands) -> ExitCode {
    match cmd {
        CanaryCommands::Freeze(args) => run_canary_freeze(args),
        CanaryCommands::Run(args) => run_canary_suite(args).await,
    }
}
