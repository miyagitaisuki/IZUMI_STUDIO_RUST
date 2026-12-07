//! CLI commands for Izumi Quality Engine (`izumi gate profiles`, `score`, `promote-anchor`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Args;
use izumi_db::IzumiDb;
use izumi_gate::rubric::{builtin_profile_names, load_rubric, RubricMode};
use izumi_gate::scorecard::{AssetContract, AssetInventory};
use izumi_pipeline::preview_manifest::PreviewManifest;
use izumi_pipeline::quality_gate::{
    run_hidden_quality_gate, BlindCriticConfig, QualityGateRequest, QualityGateStatus,
    DEFAULT_CRITIC_TIMEOUT_SECS,
};
use serde::Serialize;
use sha2::{Digest, Sha256};

/// Default maximum anchor image size in KiB (prevents `.git` bloat).
pub const DEFAULT_MAX_ANCHOR_KB: u64 = 150;

/// Maximum number of anchor images allowed per rubric profile.
pub const MAX_ANCHORS_PER_PROFILE: usize = 3;

const ALLOWED_ANCHOR_EXTS: &[&str] = &["webp", "jpg", "jpeg", "png"];
const ALLOWED_PREVIEW_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp"];

#[derive(Debug, Args)]
pub struct QualityScoreArgs {
    /// Lesson directory path
    pub lesson_dir: PathBuf,

    /// Rubric profile name (e.g. japanese_lesson_v1, personal_memory_pet, experimental)
    #[arg(long, default_value = "japanese_lesson_v1")]
    pub profile: String,

    /// Optional on-disk rubrics directory overriding embedded built-in profiles
    #[arg(long)]
    pub rubrics_dir: Option<PathBuf>,

    /// Optional JSON file for AssetInventory (defaults to `<lesson>/build/asset_inventory.json`)
    #[arg(long)]
    pub inventory: Option<PathBuf>,

    /// Optional JSON file containing Director expected AssetContract
    #[arg(long)]
    pub expected_contract: Option<PathBuf>,

    /// Optional JSON file containing Coder delivered AssetContract
    #[arg(long)]
    pub delivered_contract: Option<PathBuf>,

    /// SQLite DB path for `quality_scores` (defaults to `IZUMI_DB_PATH` or `workspace/opencut.db`)
    #[arg(long)]
    pub db: Option<PathBuf>,

    /// Blind Critic HTTP endpoint (falls back to IZUMI_CRITIC_URL env var)
    #[arg(long)]
    pub critic_url: Option<String>,

    /// Optional Bearer token for Blind Critic (falls back to IZUMI_CRITIC_API_KEY env var)
    #[arg(long)]
    pub critic_key: Option<String>,

    /// Gemini model for built-in Blind Critic (env: IZUMI_CRITIC_MODEL, default: gemini-4-hydrogen)
    #[arg(long)]
    pub critic_model: Option<String>,

    /// Timeout in seconds for Blind Critic HTTP request
    #[arg(long, default_value_t = DEFAULT_CRITIC_TIMEOUT_SECS)]
    pub critic_timeout_secs: u64,

    /// Skip running Director/Coder static gates before scoring (assumes technical_passed = true)
    #[arg(long)]
    pub skip_technical_gate: bool,

    /// Output full QualityGateOutcome JSON to stdout
    #[arg(long)]
    pub json: bool,
}

#[derive(Debug, Args)]
pub struct PromoteAnchorArgs {
    /// Path to the compressed anchor image (.webp/.jpg/.jpeg/.png, <= 150 KB by default)
    pub image_path: PathBuf,

    /// Target rubric profile name (e.g. japanese_lesson_v1, personal_memory_pet)
    #[arg(long)]
    pub profile: String,

    /// Root directory containing per-profile anchor folders
    #[arg(long, default_value = "crates/izumi-gate/rubrics/anchors")]
    pub anchors_root: PathBuf,

    /// Maximum allowed anchor size in KiB (default 150 KiB to keep Git lean)
    #[arg(long, default_value_t = DEFAULT_MAX_ANCHOR_KB)]
    pub max_kb: u64,

    /// Actually copy the anchor file and update anchors.sha256 (dry-run without --yes)
    #[arg(long)]
    pub yes: bool,
}

#[derive(Debug, Serialize)]
struct ProfileSummary {
    name: String,
    version: String,
    mode: String,
    min_total_score: u32,
    pillars: usize,
}

fn is_valid_profile_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn is_safe_anchor_filename(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn resolve_default_db_path(lesson_dir: &Path, build_dir: &Path) -> PathBuf {
    if let Ok(env_db) = std::env::var("IZUMI_DB_PATH") {
        let trimmed = env_db.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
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
    build_dir.join("izumi_quality.db")
}

fn read_json_or_default<T>(path: Option<&Path>, fallback: Option<PathBuf>) -> Result<T, String>
where
    T: serde::de::DeserializeOwned + Default,
{
    let chosen = match path {
        Some(p) => Some(p.to_path_buf()),
        None => fallback.filter(|p| p.is_file()),
    };
    let Some(target) = chosen else {
        return Ok(T::default());
    };
    let raw = fs::read_to_string(&target)
        .map_err(|e| format!("failed to read {}: {e}", target.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("invalid JSON in {}: {e}", target.display()))
}

fn scan_preview_images(preview_dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(preview_dir) else {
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
        .into_iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}

fn load_preview_frames(lesson_dir: &Path) -> Vec<String> {
    let preview_dir = lesson_dir.join("_preview");
    let manifest_path = preview_dir.join("manifest.json");
    let manifest = fs::read_to_string(&manifest_path)
        .ok()
        .and_then(|raw| PreviewManifest::parse(&raw).ok())
        .filter(|m| !m.frames.is_empty());
    if let Some(m) = manifest {
        let valid: Vec<String> = m
            .frames
            .into_iter()
            .filter_map(|f| {
                let p = Path::new(&f.path);
                let resolved = if p.is_absolute() {
                    p.to_path_buf()
                } else {
                    let under_preview = preview_dir.join(p);
                    if under_preview.is_file() {
                        under_preview
                    } else {
                        lesson_dir.join(p)
                    }
                };
                if fs::metadata(&resolved).is_ok_and(|meta| meta.is_file() && meta.len() > 0) {
                    Some(resolved.to_string_lossy().into_owned())
                } else {
                    None
                }
            })
            .collect();
        if !valid.is_empty() {
            return valid;
        }
    }
    scan_preview_images(&preview_dir)
}

fn sha256_file_hex(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    let digest = Sha256::digest(&bytes);
    Ok(hex::encode(digest))
}

/// Lists built-in rubric profiles (with optional on-disk overrides).
pub fn run_profiles_command(rubrics_dir: Option<&Path>, as_json: bool) -> ExitCode {
    let mut rows = Vec::new();
    for name in builtin_profile_names() {
        match load_rubric(name, rubrics_dir) {
            Ok(p) => rows.push(ProfileSummary {
                name: p.name,
                version: p.version,
                mode: format!("{:?}", p.mode).to_lowercase(),
                min_total_score: p.min_total_score,
                pillars: p.pillars.len(),
            }),
            Err(err) => {
                eprintln!("Failed to load profile '{name}': {err}");
                return ExitCode::from(1);
            }
        }
    }

    if as_json {
        match serde_json::to_string_pretty(&rows) {
            Ok(out) => println!("{out}"),
            Err(err) => {
                eprintln!("Failed to serialize profiles: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        println!("Izumi Quality Rubric Profiles ({}):", rows.len());
        for r in &rows {
            println!(
                "  - {} v{} [mode={}, min_total={}, pillars={}]",
                r.name, r.version, r.mode, r.min_total_score, r.pillars
            );
        }
    }
    ExitCode::SUCCESS
}

/// Runs the hidden quality gate (Tier-1 + Tier-2 Blind Critic + `izumi-db` telemetry).
pub async fn run_score_command(args: QualityScoreArgs) -> ExitCode {
    if !args.lesson_dir.is_dir() {
        eprintln!("Lesson directory not found: {}", args.lesson_dir.display());
        return ExitCode::from(2);
    }

    let build_dir = args.lesson_dir.join("build");
    let default_inv_path = build_dir.join("asset_inventory.json");
    if args.inventory.is_none() && !default_inv_path.is_file() {
        if let Ok(rubric) = load_rubric(&args.profile, args.rubrics_dir.as_deref()) {
            if rubric.mode == RubricMode::Enforce {
                eprintln!(
                    "Missing required asset inventory for Enforce profile '{}': {} (pass --inventory <path>)",
                    rubric.name,
                    default_inv_path.display()
                );
                return ExitCode::from(2);
            }
        }
    }
    let inventory: AssetInventory =
        match read_json_or_default(args.inventory.as_deref(), Some(default_inv_path)) {
            Ok(v) => v,
            Err(err) => {
                eprintln!("Invalid asset inventory: {err}");
                return ExitCode::from(2);
            }
        };
    let expected_contract: AssetContract = match read_json_or_default(
        args.expected_contract.as_deref(),
        Some(build_dir.join("expected_contract.json")),
    ) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("Invalid expected contract: {err}");
            return ExitCode::from(2);
        }
    };
    let delivered_contract: AssetContract = match read_json_or_default(
        args.delivered_contract.as_deref(),
        Some(build_dir.join("delivered_contract.json")),
    ) {
        Ok(v) => v,
        Err(err) => {
            eprintln!("Invalid delivered contract: {err}");
            return ExitCode::from(2);
        }
    };

    let technical_passed = if args.skip_technical_gate {
        true
    } else {
        izumi_gate::run_all_gates(&args.lesson_dir, false, None).passed
    };

    let db_path = args
        .db
        .unwrap_or_else(|| resolve_default_db_path(&args.lesson_dir, &build_dir));
    let db = match IzumiDb::open(&db_path) {
        Ok(db) => db,
        Err(err) => {
            eprintln!("Failed to open quality DB {}: {err}", db_path.display());
            return ExitCode::from(1);
        }
    };

    let critic_url = args
        .critic_url
        .or_else(|| std::env::var("IZUMI_CRITIC_URL").ok());
    let critic_key = args
        .critic_key
        .or_else(|| std::env::var("IZUMI_CRITIC_API_KEY").ok());
    let gemini_api_key = std::env::var("GEMINI_API_KEY").ok();
    let gemini_model = args
        .critic_model
        .or_else(|| std::env::var("IZUMI_CRITIC_MODEL").ok());
    let gemini_base_url = std::env::var("GEMINI_API_BASE").ok();
    let target_id = args
        .lesson_dir
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("lesson")
        .to_string();

    let req = QualityGateRequest {
        target_type: "lesson".to_string(),
        target_id,
        profile: args.profile,
        rubrics_dir: args.rubrics_dir,
        technical_passed,
        inventory,
        expected_contract,
        delivered_contract,
        preview_frames: load_preview_frames(&args.lesson_dir),
        critic: BlindCriticConfig {
            endpoint: critic_url,
            api_key: critic_key,
            gemini_api_key,
            gemini_model,
            gemini_base_url,
            timeout_secs: args.critic_timeout_secs,
        },
    };

    let outcome = match run_hidden_quality_gate(&req, None, &db).await {
        Ok(out) => out,
        Err(err) => {
            eprintln!("Quality gate error: {err}");
            return ExitCode::from(1);
        }
    };

    if args.json {
        match serde_json::to_string_pretty(&outcome) {
            Ok(out) => println!("{out}"),
            Err(err) => {
                eprintln!("Failed to serialize outcome: {err}");
                return ExitCode::from(1);
            }
        }
    } else {
        print!("{}", outcome.markdown_report);
        if let Some(delta) = outcome.delta_vs_baseline {
            println!("So với trung vị baseline cùng phiên bản: {delta:+.1} điểm");
        }
    }

    match outcome.status {
        QualityGateStatus::Passed | QualityGateStatus::Advisory => ExitCode::SUCCESS,
        QualityGateStatus::Blocked => ExitCode::from(1),
        QualityGateStatus::PendingHumanReview { .. } => ExitCode::from(3),
    }
}

/// Validates and promotes a compressed anchor image into `<anchors_root>/<profile>/`.
pub fn promote_anchor_impl(args: &PromoteAnchorArgs) -> Result<String, String> {
    let profile = args.profile.trim();
    if !is_valid_profile_name(profile) {
        return Err(format!("invalid rubric profile name: '{}'", args.profile));
    }
    if !args.image_path.is_file() {
        return Err(format!(
            "anchor image not found: {}",
            args.image_path.display()
        ));
    }

    let ext = args
        .image_path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !ALLOWED_ANCHOR_EXTS.contains(&ext.as_str()) {
        return Err(format!(
            "unsupported anchor extension '.{ext}' (allowed: {})",
            ALLOWED_ANCHOR_EXTS.join(", ")
        ));
    }

    if args.max_kb == 0 {
        return Err("max_kb must be >= 1".to_string());
    }
    let meta = fs::metadata(&args.image_path)
        .map_err(|e| format!("failed to stat {}: {e}", args.image_path.display()))?;
    let max_bytes = args.max_kb.saturating_mul(1024);
    if meta.len() == 0 || meta.len() > max_bytes {
        return Err(format!(
            "anchor size {} bytes must be 1..={} bytes ({} KiB limit; compress to WebP first)",
            meta.len(),
            max_bytes,
            args.max_kb
        ));
    }

    let file_name = args
        .image_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "invalid anchor filename".to_string())?;
    if !is_safe_anchor_filename(file_name) {
        return Err(format!(
            "unsafe anchor filename '{file_name}' (allowed: ASCII letters, digits, '.', '_', '-')"
        ));
    }
    let target_dir = args.anchors_root.join(profile);
    let target_path = target_dir.join(file_name);

    // Enforce max 3 anchors per profile (unless overwriting same filename).
    if target_dir.is_dir() {
        let mut existing = Vec::new();
        let entries = fs::read_dir(&target_dir)
            .map_err(|e| format!("failed to read {}: {e}", target_dir.display()))?;
        for entry in entries.flatten() {
            let p = entry.path();
            let p_ext = p
                .extension()
                .and_then(|e| e.to_str())
                .map(str::to_ascii_lowercase)
                .unwrap_or_default();
            if p.is_file() && ALLOWED_ANCHOR_EXTS.contains(&p_ext.as_str()) {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    existing.push(name.to_string());
                }
            }
        }
        if existing.len() >= MAX_ANCHORS_PER_PROFILE
            && !existing.iter().any(|n| n.eq_ignore_ascii_case(file_name))
        {
            return Err(format!(
                "profile '{profile}' already has {} anchors (limit {MAX_ANCHORS_PER_PROFILE}); \
                 remove an old anchor before promoting a new one",
                existing.len()
            ));
        }
    }

    let digest = sha256_file_hex(&args.image_path)?;
    if !args.yes {
        return Ok(format!(
            "Dry-run promote-anchor:\n  source: {} ({} bytes)\n  sha256: {digest}\n  \
             target: {}\nChưa ghi. Chạy lại với --yes để thăng hạng ảnh neo.",
            args.image_path.display(),
            meta.len(),
            target_path.display()
        ));
    }

    fs::create_dir_all(&target_dir)
        .map_err(|e| format!("failed to create {}: {e}", target_dir.display()))?;
    let same_target = fs::canonicalize(&args.image_path)
        .ok()
        .is_some_and(|src_c| {
            fs::canonicalize(&target_path)
                .ok()
                .is_some_and(|dst_c| src_c == dst_c)
        });
    if !same_target {
        if let Ok(entries) = fs::read_dir(&target_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    if name.eq_ignore_ascii_case(file_name) && name != file_name {
                        let _ = fs::remove_file(&p);
                    }
                }
            }
        }
        fs::copy(&args.image_path, &target_path)
            .map_err(|e| format!("failed to copy anchor to {}: {e}", target_path.display()))?;
    }

    // Rewrite deterministic anchors.sha256 manifest sorted by filename.
    let mut manifests: BTreeMap<String, String> = BTreeMap::new();
    let entries = fs::read_dir(&target_dir)
        .map_err(|e| format!("failed to scan {}: {e}", target_dir.display()))?;
    for entry in entries.flatten() {
        let p = entry.path();
        let p_ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        if p.is_file() && ALLOWED_ANCHOR_EXTS.contains(&p_ext.as_str()) {
            if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                manifests.insert(name.to_string(), sha256_file_hex(&p)?);
            }
        }
    }
    let mut sha_text = String::new();
    for (name, hash) in &manifests {
        let _ = writeln!(sha_text, "{hash}  {name}");
    }
    let sha_path = target_dir.join("anchors.sha256");
    fs::write(&sha_path, sha_text)
        .map_err(|e| format!("failed to write {}: {e}", sha_path.display()))?;

    Ok(format!(
        "Đã thăng hạng ảnh neo: {}\nCập nhật manifest: {} ({} ảnh neo)",
        target_path.display(),
        sha_path.display(),
        manifests.len()
    ))
}

pub fn run_promote_anchor_command(args: PromoteAnchorArgs) -> ExitCode {
    match promote_anchor_impl(&args) {
        Ok(msg) => {
            println!("{msg}");
            ExitCode::SUCCESS
        }
        Err(err) => {
            eprintln!("promote-anchor failed: {err}");
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = COUNTER.fetch_add(1, Ordering::Relaxed);
            let dir_name = format!("izumi_cli_q3_{label}_{}_{id}", std::process::id());
            let path = std::env::temp_dir().join(dir_name);
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("mkdir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn promote_anchor_enforces_size_limit_count_limit_and_writes_sha256() {
        let tmp = TempDir::new("anchor");
        let anchors_root = tmp.path.join("anchors");
        let small = tmp.path.join("a1.webp");
        fs::write(&small, vec![1u8; 1024]).expect("write a1");

        // Oversized image (> 150 KiB) rejected fail-closed
        let big = tmp.path.join("too_big.webp");
        fs::write(&big, vec![2u8; 160 * 1024]).expect("write big");
        let big_args = PromoteAnchorArgs {
            image_path: big,
            profile: "japanese_lesson_v1".to_string(),
            anchors_root: anchors_root.clone(),
            max_kb: 150,
            yes: true,
        };
        assert!(promote_anchor_impl(&big_args).is_err());

        // Dry-run does not copy
        let dry = PromoteAnchorArgs {
            image_path: small.clone(),
            profile: "japanese_lesson_v1".to_string(),
            anchors_root: anchors_root.clone(),
            max_kb: 150,
            yes: false,
        };
        let dry_msg = promote_anchor_impl(&dry).expect("dry-run");
        assert!(dry_msg.contains("Dry-run"));
        assert!(!anchors_root.join("japanese_lesson_v1").exists());

        // Promote 3 anchors succeeds and writes anchors.sha256
        for name in ["a1.webp", "a2.webp", "a3.webp"] {
            let src = tmp.path.join(name);
            fs::write(&src, vec![3u8; 512]).expect("write src");
            let args = PromoteAnchorArgs {
                image_path: src,
                profile: "japanese_lesson_v1".to_string(),
                anchors_root: anchors_root.clone(),
                max_kb: 150,
                yes: true,
            };
            promote_anchor_impl(&args).expect("promote");
        }
        let sha_file = anchors_root
            .join("japanese_lesson_v1")
            .join("anchors.sha256");
        let sha_text = fs::read_to_string(&sha_file).expect("read sha");
        assert_eq!(sha_text.lines().count(), 3);

        // 4th distinct anchor rejected (limit 3)
        let fourth = tmp.path.join("a4.webp");
        fs::write(&fourth, vec![4u8; 512]).expect("write a4");
        let fourth_args = PromoteAnchorArgs {
            image_path: fourth,
            profile: "japanese_lesson_v1".to_string(),
            anchors_root,
            max_kb: 150,
            yes: true,
        };
        assert!(promote_anchor_impl(&fourth_args).is_err());
    }

    #[test]
    fn load_preview_frames_falls_back_to_preview_dir_images_without_manifest() {
        let tmp = TempDir::new("preview_fallback");
        let preview_dir = tmp.path.join("_preview");
        fs::create_dir_all(&preview_dir).expect("mkdir _preview");

        // Write non-image, empty image, and valid images
        fs::write(preview_dir.join("layout_report.json"), "{}").expect("write json");
        fs::write(preview_dir.join("00_empty.png"), []).expect("write empty");
        fs::write(preview_dir.join("02_mid.png"), [137u8, 80, 78, 71]).expect("write png2");
        fs::write(preview_dir.join("01_open.png"), [137u8, 80, 78, 71]).expect("write png1");

        let frames = load_preview_frames(&tmp.path);
        assert_eq!(frames.len(), 2);
        assert!(frames[0].ends_with("01_open.png"));
        assert!(frames[1].ends_with("02_mid.png"));

        // When manifest.json exists with valid frames, manifest order takes precedence
        let manifest = concat!(
            r#"{"version":1,"frames":[{"path":"02_mid.png","#,
            r#""start":0.0,"end":1.0,"cues":[0,1],"template":"vn"}]}"#,
        );
        fs::write(preview_dir.join("manifest.json"), manifest).expect("write manifest");
        let manifest_frames = load_preview_frames(&tmp.path);
        assert_eq!(manifest_frames.len(), 1);
        assert!(manifest_frames[0].ends_with("02_mid.png"));

        // Broken JSON or empty frames manifest falls back to scanning _preview/
        fs::write(preview_dir.join("manifest.json"), "{broken").expect("write broken");
        assert_eq!(load_preview_frames(&tmp.path).len(), 2);

        fs::write(
            preview_dir.join("manifest.json"),
            r#"{"version":1,"frames":[]}"#,
        )
        .expect("write empty frames");
        assert_eq!(load_preview_frames(&tmp.path).len(), 2);

        // Stale manifest pointing to non-existent file falls back to scanning _preview/
        let stale_manifest = concat!(
            r#"{"version":1,"frames":[{"path":"deleted_old_frame.png","#,
            r#""start":0.0,"end":1.0,"cues":[0],"template":"vn"}]}"#,
        );
        fs::write(preview_dir.join("manifest.json"), stale_manifest).expect("write stale");
        assert_eq!(load_preview_frames(&tmp.path).len(), 2);
    }

    #[test]
    fn promote_anchor_rejects_zero_max_kb_and_handles_same_target_safely() {
        let tmp = TempDir::new("anchor_edge");
        let anchors_root = tmp.path.join("anchors");
        let src = tmp.path.join("a1.webp");
        fs::write(&src, vec![7u8; 256]).expect("write a1");

        let zero_kb = PromoteAnchorArgs {
            image_path: src.clone(),
            profile: "japanese_lesson_v1".to_string(),
            anchors_root: anchors_root.clone(),
            max_kb: 0,
            yes: true,
        };
        assert!(promote_anchor_impl(&zero_kb).is_err());

        // Promote once, then promote directly from target path -> must NOT truncate to 0 bytes
        let first = PromoteAnchorArgs {
            image_path: src,
            profile: "japanese_lesson_v1".to_string(),
            anchors_root: anchors_root.clone(),
            max_kb: 150,
            yes: true,
        };
        promote_anchor_impl(&first).expect("first promote");
        let target = anchors_root.join("japanese_lesson_v1").join("a1.webp");
        let self_promote = PromoteAnchorArgs {
            image_path: target.clone(),
            profile: "japanese_lesson_v1".to_string(),
            anchors_root,
            max_kb: 150,
            yes: true,
        };
        promote_anchor_impl(&self_promote).expect("self promote");
        assert_eq!(fs::metadata(&target).expect("stat").len(), 256);
    }
}
