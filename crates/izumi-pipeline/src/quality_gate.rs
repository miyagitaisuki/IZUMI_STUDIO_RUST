//! Hidden Quality Gate orchestrator (Tier 2 in `izumi-pipeline`).
//!
//! Runs after `--stage preview`:
//! 1. Explicitly releases any held [`GpuLeaseGuard`] so 16 GB VRAM/RAM is free before Critic.
//! 2. Executes offline Tier-1 checks in `izumi-gate` (rubric budget + Director asset contract).
//! 3. Short-circuits on Tier-1 Enforce failures without spending Critic tokens.
//! 4. Calls the configured Blind Critic HTTP endpoint (zero producer chat history).
//! 5. Persists the resulting [`Scorecard`] into `izumi-db` (`quality_scores`) and compares
//!    against the median-of-5 historical baseline for the same `(profile, rubric_version)`.
//! 6. Fails closed to [`QualityGateStatus::PendingHumanReview`] on network/API errors.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use izumi_db::{DbError, IzumiDb, QualityBaseline, QualityScoreInput};
use izumi_gate::rubric::{
    load_rubric, CriticSettings, MediaRichnessBudget, PillarRule, RubricMode,
};
use izumi_gate::scorecard::{
    check_asset_contract, evaluate_media_budget, evaluate_scorecard, render_scorecard_markdown,
    validate_critic_scores, AssetContract, AssetInventory, ScoreVerdict, Scorecard,
};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use uuid::Uuid;

use crate::lease_guard::GpuLeaseGuard;
use crate::preview_manifest::{PreviewFrame, PreviewManifest};
use crate::telemetry::redact_text;

/// Default window for historical median baseline comparison.
pub const DEFAULT_BASELINE_WINDOW: usize = 5;

/// Default timeout for Blind Critic HTTP calls (seconds).
pub const DEFAULT_CRITIC_TIMEOUT_SECS: u64 = 60;

/// Default Gemini model used by the built-in Blind Critic.
pub const DEFAULT_GEMINI_CRITIC_MODEL: &str = "gemini-4-hydrogen";

/// Default Gemini REST API base URL.
pub const DEFAULT_GEMINI_API_BASE: &str = "https://generativelanguage.googleapis.com";

const MAX_GEMINI_ANCHORS: usize = 3;
/// Upper bound on preview frames forwarded to Gemini Critic under Adaptive Sampling (Phase 3.5).
pub const MAX_GEMINI_PREVIEW_FRAMES: usize = 24;
const MAX_INLINE_IMAGE_BYTES: u64 = 10 * 1024 * 1024;
/// Cap on total raw bytes sent via `inlineData` before Gemini File API fallback (Phase 3.5).
pub const MAX_TOTAL_INLINE_BYTES: u64 = 14 * 1024 * 1024;
const MAX_CRITIC_RETRIES: usize = 2;

/// Errors raised before or during telemetry persistence in the hidden quality gate.
#[derive(Debug, Error)]
pub enum QualityGateError {
    #[error("rubric error: {0}")]
    Rubric(String),

    #[error("database error: {0}")]
    Db(#[from] DbError),

    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Configuration for the Tier-2 Blind Critic HTTP endpoint or built-in Gemini Critic.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlindCriticConfig {
    /// HTTP(S) endpoint accepting [`BlindCriticRequest`] and returning [`BlindCriticResponse`].
    pub endpoint: Option<String>,
    /// Optional Bearer API token (e.g. local Aoi token or cloud gateway secret).
    #[serde(default, skip_serializing)]
    pub api_key: Option<String>,
    /// Gemini API key for built-in Gemini Blind Critic when `endpoint` is unset.
    #[serde(default, skip_serializing)]
    pub gemini_api_key: Option<String>,
    /// Gemini model ID for built-in Blind Critic (defaults to [`DEFAULT_GEMINI_CRITIC_MODEL`]).
    #[serde(default)]
    pub gemini_model: Option<String>,
    /// Optional Gemini API base URL override (defaults to [`DEFAULT_GEMINI_API_BASE`]).
    #[serde(default)]
    pub gemini_base_url: Option<String>,
    /// Request timeout in seconds (defaults to [`DEFAULT_CRITIC_TIMEOUT_SECS`]).
    pub timeout_secs: u64,
}

impl Default for BlindCriticConfig {
    fn default() -> Self {
        Self {
            endpoint: None,
            api_key: None,
            gemini_api_key: None,
            gemini_model: None,
            gemini_base_url: None,
            timeout_secs: DEFAULT_CRITIC_TIMEOUT_SECS,
        }
    }
}

impl fmt::Debug for BlindCriticConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BlindCriticConfig")
            .field("endpoint", &self.endpoint)
            .field("api_key", &self.api_key.as_ref().map(|_| "[REDACTED]"))
            .field(
                "gemini_api_key",
                &self.gemini_api_key.as_ref().map(|_| "[REDACTED]"),
            )
            .field("gemini_model", &self.gemini_model)
            .field("gemini_base_url", &self.gemini_base_url)
            .field("timeout_secs", &self.timeout_secs)
            .finish()
    }
}

/// Inputs to [`run_hidden_quality_gate`].
#[derive(Debug, Clone)]
pub struct QualityGateRequest {
    /// Target type: `"lesson"` or `"pr"`.
    pub target_type: String,
    /// Lesson code (e.g. `"biz-mail-ch4-2"`) or PR identifier (e.g. `"pr-94"`).
    pub target_id: String,
    /// Rubric profile name (e.g. `"japanese_lesson_v1"`, `"personal_memory_pet"`).
    pub profile: String,
    /// Optional on-disk rubrics directory overriding embedded defaults.
    pub rubrics_dir: Option<PathBuf>,
    /// Whether hard technical gates (audio QC, zero black frames, AST/TSX) passed.
    pub technical_passed: bool,
    /// Observed multi-modal asset inventory across all 4 layers.
    pub inventory: AssetInventory,
    /// Asset contract committed at Director stage.
    pub expected_contract: AssetContract,
    /// Asset contract actually delivered by Coder.
    pub delivered_contract: AssetContract,
    /// Preview frame paths (from `preview_manifest.json`) forwarded to Blind Media Critic.
    pub preview_frames: Vec<String>,
    /// Blind Critic endpoint configuration.
    pub critic: BlindCriticConfig,
}

/// Blind payload sent to the external/local Critic (strictly zero producer chat history).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlindCriticRequest {
    pub target_type: String,
    pub target_id: String,
    pub profile: String,
    pub rubric_version: String,
    pub pillars: BTreeMap<String, PillarRule>,
    pub media_richness_budget: MediaRichnessBudget,
    pub critic_settings: CriticSettings,
    pub inventory: AssetInventory,
    pub preview_frames: Vec<String>,
}

/// Single pillar grade returned by the Blind Critic.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriticPillarGrade {
    pub score: u32,
    #[serde(default)]
    pub notes: Vec<String>,
}

/// Optional token usage metadata returned by a Gemini or custom HTTP Blind Critic.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriticUsage {
    #[serde(default)]
    pub input_tokens: Option<u64>,
    #[serde(default)]
    pub output_tokens: Option<u64>,
    #[serde(default)]
    pub thoughts_tokens: Option<u64>,
}

/// JSON response expected from the Blind Critic endpoint.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BlindCriticResponse {
    pub pillars: BTreeMap<String, CriticPillarGrade>,
}

fn u64_field(map: &serde_json::Map<String, serde_json::Value>, key: &str) -> Option<u64> {
    map.get(key).and_then(serde_json::Value::as_u64)
}

/// Fail-safe parser for Gemini `usageMetadata`; missing or null fields stay `None`.
pub(crate) fn extract_gemini_usage(resp_json: &serde_json::Value) -> Option<CriticUsage> {
    let meta = resp_json.get("usageMetadata")?.as_object()?;
    let input_tokens = u64_field(meta, "promptTokenCount");
    let output_tokens = u64_field(meta, "candidatesTokenCount");
    let thoughts_tokens = u64_field(meta, "thoughtsTokenCount");
    if input_tokens.is_none() && output_tokens.is_none() && thoughts_tokens.is_none() {
        return None;
    }
    Some(CriticUsage {
        input_tokens,
        output_tokens,
        thoughts_tokens,
    })
}

/// Fail-safe parser for optional `usage` object on custom HTTP Blind Critic responses.
pub(crate) fn extract_http_critic_usage(resp_json: &serde_json::Value) -> Option<CriticUsage> {
    let usage = resp_json.get("usage")?.as_object()?;
    let input_tokens = u64_field(usage, "input_tokens");
    let output_tokens = u64_field(usage, "output_tokens");
    let thoughts_tokens = u64_field(usage, "thoughts_tokens");
    if input_tokens.is_none() && output_tokens.is_none() && thoughts_tokens.is_none() {
        return None;
    }
    Some(CriticUsage {
        input_tokens,
        output_tokens,
        thoughts_tokens,
    })
}

/// Estimates USD cost for known Gemini critic models (returns `None` for unknown models).
pub(crate) fn estimate_gemini_cost_usd(model: &str, usage: &CriticUsage) -> Option<f64> {
    let lower = model.to_ascii_lowercase();
    let (in_per_m, out_per_m) = if lower.contains("2.5-pro") || lower.contains("3-pro") {
        (1.25_f64, 10.0_f64)
    } else if lower.contains("flash-lite") {
        (0.10_f64, 0.40_f64)
    } else if lower.contains("flash") {
        (0.30_f64, 2.50_f64)
    } else {
        return None;
    };
    let in_tok = usage.input_tokens.unwrap_or(0) as f64;
    let out_tok = usage
        .output_tokens
        .unwrap_or(0)
        .saturating_add(usage.thoughts_tokens.unwrap_or(0)) as f64;
    Some((in_tok * in_per_m + out_tok * out_per_m) / 1_000_000.0)
}

/// Final pipeline control decision from the hidden quality gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum QualityGateStatus {
    /// Passed total score, pillar floors, media budget, and asset contract.
    Passed,
    /// Advisory profile recorded score & feedback without blocking.
    Advisory,
    /// Blocked pipeline due to technical gate, budget, contract drop, low score, or fail floor.
    Blocked,
    /// Fail-closed hold when Blind Critic is unreachable, unconfigured, or returned bad data.
    PendingHumanReview { reason: String },
}

/// Full outcome returned by [`run_hidden_quality_gate`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QualityGateOutcome {
    pub record_id: String,
    pub status: QualityGateStatus,
    pub scorecard: Option<Scorecard>,
    pub baseline: Option<QualityBaseline>,
    pub delta_vs_baseline: Option<f64>,
    pub markdown_report: String,
}

fn non_empty_trimmed(val: Option<&str>) -> Option<&str> {
    val.map(str::trim).filter(|s| !s.is_empty())
}

fn encode_base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = chunk.get(1).copied().map_or(0, u32::from);
        let b2 = chunk.get(2).copied().map_or(0, u32::from);
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(char::from(TABLE[((triple >> 18) & 0x3f) as usize]));
        out.push(char::from(TABLE[((triple >> 12) & 0x3f) as usize]));
        if chunk.len() > 1 {
            out.push(char::from(TABLE[((triple >> 6) & 0x3f) as usize]));
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(char::from(TABLE[(triple & 0x3f) as usize]));
        } else {
            out.push('=');
        }
    }
    out
}

fn image_mime_type(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        _ => None,
    }
}

/// Selects up to `max_frames` paths spread evenly across start, middle, and end of `frames`.
#[must_use]
pub fn select_even_preview_frames(frames: &[String], max_frames: usize) -> Vec<&str> {
    if frames.is_empty() || max_frames == 0 {
        return Vec::new();
    }
    if frames.len() <= max_frames {
        return frames.iter().map(String::as_str).collect();
    }
    if max_frames == 1 {
        return vec![frames[0].as_str()];
    }
    let last = frames.len() - 1;
    let denom = max_frames - 1;
    (0..max_frames)
        .map(|i| frames[(i * last) / denom].as_str())
        .collect()
}

/// Computes adaptive preview frame count for Blind Critic (1 frame/sample up to cap).
#[must_use]
pub fn adaptive_preview_frame_limit(total_frames: usize) -> usize {
    total_frames.min(MAX_GEMINI_PREVIEW_FRAMES)
}

/// Gemini API connection settings shared by the blind-critic image upload path.
struct GeminiApi<'a> {
    client: &'a reqwest::Client,
    base: &'a str,
    api_key: &'a str,
}

impl GeminiApi<'_> {
    async fn upload_file(&self, mime: &str, bytes: Vec<u8>) -> Result<String, String> {
        let url = format!("{}/upload/v1beta/files", self.base);
        let resp = self
            .client
            .post(&url)
            .header("x-goog-api-key", self.api_key)
            .header("X-Goog-Upload-Protocol", "raw")
            .header(reqwest::header::CONTENT_TYPE, mime)
            .body(bytes)
            .send()
            .await
            .map_err(|e| format!("gemini file upload request failed: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let snippet: String = body.chars().take(200).collect();
            return Err(format!("gemini file upload HTTP {status}: {snippet}"));
        }
        let json = resp
            .json::<serde_json::Value>()
            .await
            .map_err(|e| format!("invalid gemini file upload JSON: {e}"))?;
        if json
            .pointer("/file/state")
            .and_then(serde_json::Value::as_str)
            == Some("FAILED")
        {
            return Err("gemini file upload returned state=FAILED".to_string());
        }
        json.pointer("/file/uri")
            .or_else(|| json.get("uri"))
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "gemini file upload response missing file.uri".to_string())
    }
}

async fn load_manifest_meta_by_filename(frames: &[String]) -> BTreeMap<String, PreviewFrame> {
    let mut map = BTreeMap::new();
    let Some(parent) = frames.first().and_then(|f| Path::new(f).parent()) else {
        return map;
    };
    let manifest_path = parent.join("manifest.json");
    let Ok(raw) = tokio::fs::read_to_string(&manifest_path).await else {
        return map;
    };
    let Ok(manifest) = PreviewManifest::parse(&raw) else {
        return map;
    };
    for frame in manifest.frames {
        if let Some(name) = Path::new(&frame.path).file_name().and_then(|n| n.to_str()) {
            map.insert(name.to_owned(), frame);
        }
    }
    map
}

fn format_frame_label(label: &str, file_name: &str, meta: Option<&PreviewFrame>) -> String {
    let Some(m) = meta else {
        return format!("{label}: {file_name}");
    };
    let mut tags = Vec::new();
    if let Some(id) = m.scene_id.as_deref() {
        tags.push(format!("scene={id}"));
    }
    if let Some(role) = m.role.as_deref() {
        tags.push(format!("role={role}"));
    }
    if let Some(ts) = m.timestamp_sec {
        tags.push(format!("t={ts:.2}s"));
    }
    if tags.is_empty() {
        format!("{label}: {file_name}")
    } else {
        format!("{label}: {file_name} [{}]", tags.join(", "))
    }
}

async fn append_image_part(
    api: &GeminiApi<'_>,
    parts: &mut Vec<serde_json::Value>,
    label: &str,
    path: &Path,
    frame_meta: Option<&PreviewFrame>,
    total_inline_bytes: &mut u64,
) -> Result<bool, String> {
    let Some(mime) = image_mime_type(path) else {
        tracing::warn!(path = %path.display(), "skipping unsupported image extension for critic");
        return Ok(false);
    };
    let Ok(meta) = tokio::fs::metadata(path).await else {
        tracing::warn!(path = %path.display(), "skipping unreadable or missing image for critic");
        return Ok(false);
    };
    let size = meta.len();
    if !meta.is_file() || size == 0 || size > MAX_INLINE_IMAGE_BYTES {
        tracing::warn!(
            path = %path.display(),
            size,
            max = MAX_INLINE_IMAGE_BYTES,
            "skipping empty or oversized image for critic"
        );
        return Ok(false);
    }
    let Ok(bytes) = tokio::fs::read(path).await else {
        tracing::warn!(path = %path.display(), "failed to read image bytes for critic");
        return Ok(false);
    };
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("image");
    let full_label = format_frame_label(label, file_name, frame_meta);
    if total_inline_bytes.saturating_add(size) > MAX_TOTAL_INLINE_BYTES {
        let file_uri = api.upload_file(mime, bytes).await?;
        parts.push(serde_json::json!({ "text": full_label }));
        parts.push(serde_json::json!({
            "fileData": {
                "mimeType": mime,
                "fileUri": file_uri,
            }
        }));
        return Ok(true);
    }
    *total_inline_bytes = total_inline_bytes.saturating_add(size);
    parts.push(serde_json::json!({ "text": full_label }));
    parts.push(serde_json::json!({
        "inlineData": {
            "mimeType": mime,
            "data": encode_base64(&bytes),
        }
    }));
    Ok(true)
}

fn resolve_anchors_dir(anchors_dir: &str) -> Option<PathBuf> {
    let trimmed = anchors_dir.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(env_dir) = std::env::var("IZUMI_ANCHORS_DIR") {
        let env_path = PathBuf::from(env_dir.trim());
        if let Some(leaf) = Path::new(trimmed).file_name() {
            let scoped = env_path.join(leaf);
            if scoped.is_dir() {
                return Some(scoped);
            }
        }
        if env_path.is_dir() {
            return Some(env_path);
        }
    }
    let direct = PathBuf::from(trimmed);
    if direct.is_dir() {
        return Some(direct);
    }
    if !direct.is_absolute() {
        let mut bases = Vec::new();
        if let Ok(cwd) = std::env::current_dir() {
            bases.push(cwd);
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Some(parent) = exe.parent() {
                bases.push(parent.to_path_buf());
            }
        }
        for base in bases {
            for ancestor in base.ancestors() {
                let candidate = ancestor.join(&direct);
                if candidate.is_dir() {
                    return Some(candidate);
                }
            }
        }
    }
    tracing::warn!(
        anchors_dir = trimmed,
        "configured anchors_dir not found; Blind Critic will grade without visual anchors"
    );
    None
}

async fn collect_anchor_paths(anchors_dir: &str) -> Vec<PathBuf> {
    let Some(resolved) = resolve_anchors_dir(anchors_dir) else {
        return Vec::new();
    };
    let Ok(mut entries) = tokio::fs::read_dir(&resolved).await else {
        return Vec::new();
    };
    let mut paths = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let p = entry.path();
        if image_mime_type(&p).is_none() {
            continue;
        }
        if let Ok(ft) = entry.file_type().await {
            if ft.is_file() {
                paths.push(p);
            }
        }
    }
    paths.sort();
    paths.truncate(MAX_GEMINI_ANCHORS);
    paths
}

fn strip_json_fences(raw: &str) -> &str {
    let trimmed = raw.trim();
    let without_open = if let Some(rest) = trimmed.strip_prefix("```") {
        rest.split_once('\n')
            .map(|(_, body)| body)
            .unwrap_or(rest)
            .trim_start()
    } else {
        trimmed
    };
    without_open
        .strip_suffix("```")
        .map(str::trim_end)
        .unwrap_or(without_open)
}

fn extract_gemini_text(resp_json: &serde_json::Value) -> Option<String> {
    let parts = resp_json
        .get("candidates")?
        .as_array()?
        .first()?
        .get("content")?
        .get("parts")?
        .as_array()?;
    let mut combined = String::new();
    for part in parts {
        if part.get("thought").and_then(serde_json::Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(text) = part.get("text").and_then(serde_json::Value::as_str) {
            if !text.trim().is_empty() {
                combined.push_str(text);
            }
        }
    }
    if combined.trim().is_empty() {
        None
    } else {
        Some(combined)
    }
}

fn build_gemini_prompt(payload: &BlindCriticRequest) -> Result<String, String> {
    let pillars_json = serde_json::to_string_pretty(&payload.pillars)
        .map_err(|e| format!("failed to serialize pillars: {e}"))?;
    let budget_json = serde_json::to_string_pretty(&payload.media_richness_budget)
        .map_err(|e| format!("failed to serialize media_richness_budget: {e}"))?;
    let settings_json = serde_json::to_string_pretty(&payload.critic_settings)
        .map_err(|e| format!("failed to serialize critic settings: {e}"))?;
    let inventory_json = serde_json::to_string_pretty(&payload.inventory)
        .map_err(|e| format!("failed to serialize inventory: {e}"))?;

    Ok(format!(
        concat!(
            "You are an independent Blind Quality Critic for IZUMI Studio.\n",
            "You have ZERO producer chat history; grade strictly from the rubric, ",
            "asset inventory, anchor references, and preview frames.\n\n",
            "Target: {} '{}'\n",
            "Profile: {} v{}\n\n",
            "Rubric Pillars (integer score MUST be 0..=weight; NEVER use 0..100 scale):\n{}\n\n",
            "Rubric Media Richness Budget (expected baseline thresholds for this profile):\n{}\n\n",
            "Scoring Calibration Bands (apply per pillar relative to its weight):\n",
            "- 90%..=100% of weight: Broadcast-ready, zero visible defects in this pillar.\n",
            "- 80%..=89% of weight: Solid quality meeting channel standard, only minor nitpicks.\n",
            "- 60%..=79% of weight: Noticeable defects that need targeted fixes before release.\n",
            "- <60% of weight: Major/broken issues failing floor.\n",
            "Grading Rule: If a pillar has zero defects, award >= 90% of its weight (do not cap at 80%).\n",
            "Every deduction MUST cite a concrete preview frame filename or observed ",
            "inventory metric.\n",
            "Repeated-Defect Cap: If the same defect type appears across multiple preview frames, ",
            "deduct AT MOST ONCE per pillar (do NOT stack identical deductions per frame).\n\n",
            "Critic Settings:\n{}\n\n",
            "Observed Asset Inventory:\n{}\n\n",
            "Return ONLY valid JSON matching:\n",
            "{{\"pillars\": {{\"<pillar_name>\": {{\"score\": <int>, \"notes\": [\"...\"]}}}}}}\n",
            "Include EVERY pillar listed above (exact keys, no extra keys) and keep notes concise in Vietnamese.",
        ),
        payload.target_type,
        payload.target_id,
        payload.profile,
        payload.rubric_version,
        pillars_json,
        budget_json,
        settings_json,
        inventory_json,
    ))
}

async fn call_gemini_blind_critic(
    cfg: &BlindCriticConfig,
    api_key: &str,
    payload: &BlindCriticRequest,
) -> Result<BlindCriticResponse, String> {
    let base = non_empty_trimmed(cfg.gemini_base_url.as_deref())
        .unwrap_or(DEFAULT_GEMINI_API_BASE)
        .trim_end_matches('/');
    let model =
        non_empty_trimmed(cfg.gemini_model.as_deref()).unwrap_or(DEFAULT_GEMINI_CRITIC_MODEL);
    if !model
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err(format!("invalid gemini critic model id: '{model}'"));
    }

    let timeout = Duration::from_secs(cfg.timeout_secs.max(1));
    let client = reqwest::Client::builder()
        .timeout(timeout)
        .build()
        .map_err(|e| format!("failed to build HTTP client: {e}"))?;

    let api = GeminiApi {
        client: &client,
        base,
        api_key,
    };

    let prompt = build_gemini_prompt(payload)?;
    let mut parts = vec![serde_json::json!({ "text": prompt })];

    let mut total_inline_bytes = 0u64;
    for anchor in collect_anchor_paths(&payload.critic_settings.anchors_dir).await {
        let _ = append_image_part(
            &api,
            &mut parts,
            "Anchor reference",
            &anchor,
            None,
            &mut total_inline_bytes,
        )
        .await?;
    }
    let manifest_meta = load_manifest_meta_by_filename(&payload.preview_frames).await;
    let frame_limit = adaptive_preview_frame_limit(payload.preview_frames.len());
    let selected_frames = select_even_preview_frames(&payload.preview_frames, frame_limit);
    let mut attached_frames = 0usize;
    for frame in selected_frames {
        let path = Path::new(frame);
        let meta = path
            .file_name()
            .and_then(|n| n.to_str())
            .and_then(|name| manifest_meta.get(name));
        if append_image_part(
            &api,
            &mut parts,
            "Preview frame",
            path,
            meta,
            &mut total_inline_bytes,
        )
        .await?
        {
            attached_frames += 1;
        }
    }
    if payload.target_type == "lesson" && attached_frames == 0 {
        return Err("no valid preview frames attached for lesson critic (fail-closed)".to_string());
    }

    let body = serde_json::json!({
        "contents": [{
            "role": "user",
            "parts": parts,
        }],
        "generationConfig": {
            "temperature": 0.0,
            "responseMimeType": "application/json",
            "thinkingConfig": {
                "thinkingLevel": "MEDIUM"
            }
        }
    });

    let url = format!("{base}/v1beta/models/{model}:generateContent");
    let mut resp_opt = None;
    let mut last_err = String::new();
    for attempt in 0..=MAX_CRITIC_RETRIES {
        match client
            .post(&url)
            .header("x-goog-api-key", api_key)
            .json(&body)
            .send()
            .await
        {
            Ok(resp) => {
                let status = resp.status();
                if status.is_success() {
                    resp_opt = Some(resp);
                    break;
                }
                let retryable = matches!(status.as_u16(), 429 | 500 | 502 | 503 | 504);
                let err_body = resp.text().await.unwrap_or_default();
                let snippet: String = err_body.chars().take(400).collect();
                last_err = format!("gemini critic HTTP {status}: {snippet}");
                if !retryable || attempt == MAX_CRITIC_RETRIES {
                    return Err(last_err);
                }
            }
            Err(err) => {
                last_err = format!("gemini critic request failed: {err}");
                if attempt == MAX_CRITIC_RETRIES {
                    return Err(last_err);
                }
            }
        }
        let backoff_ms = 200u64.saturating_mul(1u64 << attempt);
        tracing::warn!(
            target: "izumi_pipeline::retry",
            stage = "blind_critic",
            target_url = %redact_text(&url, 180),
            retry_count = attempt + 1,
            error = %redact_text(&last_err, 300),
            recovery = format!("backoff_{backoff_ms}ms"),
            "retrying gemini blind critic request"
        );
        tokio::time::sleep(Duration::from_millis(backoff_ms)).await;
    }
    let resp = resp_opt.ok_or(last_err)?;

    let resp_json = resp
        .json::<serde_json::Value>()
        .await
        .map_err(|e| format!("invalid gemini critic HTTP JSON: {e}"))?;
    let raw_text = extract_gemini_text(&resp_json).ok_or_else(|| {
        "gemini critic response missing candidates[0].content.parts text".to_string()
    })?;
    let cleaned = strip_json_fences(&raw_text);
    let parsed = serde_json::from_str::<BlindCriticResponse>(cleaned)
        .map_err(|e| format!("invalid gemini critic JSON scorecard: {e}"))?;
    if parsed.pillars.is_empty() {
        return Err("gemini critic returned empty pillars map".to_string());
    }
    if let Some(u) = extract_gemini_usage(&resp_json) {
        let cost_usd = estimate_gemini_cost_usd(model, &u);
        tracing::info!(
            target: "izumi_pipeline::ai_cost",
            stage = "blind_critic",
            model = %model,
            input_tokens = ?u.input_tokens,
            output_tokens = ?u.output_tokens,
            thoughts_tokens = ?u.thoughts_tokens,
            cost_usd = ?cost_usd,
            "gemini blind critic token usage"
        );
    }
    Ok(parsed)
}

async fn call_blind_critic(
    cfg: &BlindCriticConfig,
    payload: &BlindCriticRequest,
) -> Result<BlindCriticResponse, String> {
    if let Some(endpoint) = non_empty_trimmed(cfg.endpoint.as_deref()) {
        let timeout = Duration::from_secs(cfg.timeout_secs.max(1));
        let client = reqwest::Client::builder()
            .timeout(timeout)
            .build()
            .map_err(|e| format!("failed to build HTTP client: {e}"))?;

        let mut req = client.post(endpoint).json(payload);
        if let Some(key) = non_empty_trimmed(cfg.api_key.as_deref()) {
            req = req.bearer_auth(key);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| format!("critic request failed: {e}"))?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            let snippet: String = body.chars().take(400).collect();
            return Err(format!("critic HTTP {status}: {snippet}"));
        }

        let raw_json = resp
            .json::<serde_json::Value>()
            .await
            .map_err(|e| format!("invalid critic JSON response: {e}"))?;
        if let Some(u) = extract_http_critic_usage(&raw_json) {
            tracing::info!(
                target: "izumi_pipeline::ai_cost",
                stage = "blind_critic",
                model = "custom_http_critic",
                input_tokens = ?u.input_tokens,
                output_tokens = ?u.output_tokens,
                thoughts_tokens = ?u.thoughts_tokens,
                "custom HTTP blind critic token usage"
            );
        }
        let parsed = serde_json::from_value::<BlindCriticResponse>(raw_json)
            .map_err(|e| format!("invalid critic JSON response: {e}"))?;
        if parsed.pillars.is_empty() {
            return Err("critic returned empty pillars map".to_string());
        }
        return Ok(parsed);
    }

    if let Some(gemini_key) = non_empty_trimmed(cfg.gemini_api_key.as_deref()) {
        return call_gemini_blind_critic(cfg, gemini_key, payload).await;
    }

    Err("blind critic endpoint or GEMINI_API_KEY not configured".to_string())
}

/// Runs the hidden quality gate after `--stage preview`, releasing `gpu_lease` first.
///
/// Taking `gpu_lease` by value guarantees the GPU/VRAM lease is released before calling
/// the Blind Critic. Network or schema failures from the Critic fail closed to
/// [`QualityGateStatus::PendingHumanReview`] and are still logged to `izumi-db`.
///
/// # Errors
///
/// Returns [`QualityGateError`] if the rubric cannot be loaded or `izumi-db` fails.
pub async fn run_hidden_quality_gate(
    req: &QualityGateRequest,
    gpu_lease: Option<GpuLeaseGuard>,
    db: &IzumiDb,
) -> Result<QualityGateOutcome, QualityGateError> {
    // 1. Always release GPU lease before invoking any Tier-2 Critic (16 GB RAM/VRAM rule).
    if let Some(guard) = gpu_lease {
        let lease_id = guard.lease_id().to_string();
        if let Err(err) = guard.release().await {
            tracing::warn!(
                %lease_id,
                %err,
                "failed to release GPU lease prior to blind critic; continuing safely"
            );
        }
    }

    // 2. Load rubric profile (disk override first, then built-in).
    let rubric =
        load_rubric(&req.profile, req.rubrics_dir.as_deref()).map_err(QualityGateError::Rubric)?;
    let baseline = db.quality_baseline(&rubric.name, &rubric.version, DEFAULT_BASELINE_WINDOW)?;

    // 3. Run offline Tier-1 checks in izumi-gate.
    let budget_violations = evaluate_media_budget(&rubric, &req.inventory);
    let contract_drops = if rubric.technical_gate.require_asset_contract_match {
        check_asset_contract(&req.expected_contract, &req.delivered_contract)
    } else {
        Vec::new()
    };

    let record_id = Uuid::new_v4().to_string();
    let asset_counts_json = serde_json::to_string(&req.inventory)?;

    // 4. Short-circuit hard technical failures (any mode) or Enforce Tier-1 failures.
    let budget_or_contract_failed = !budget_violations.is_empty() || !contract_drops.is_empty();
    if !req.technical_passed || (budget_or_contract_failed && rubric.mode == RubricMode::Enforce) {
        let empty_scores = BTreeMap::new();
        let card = evaluate_scorecard(
            &rubric,
            &empty_scores,
            req.technical_passed,
            budget_violations,
            contract_drops,
        );
        let markdown_report = render_scorecard_markdown(&card);
        let pillars_json = serde_json::to_string(&card.pillars)?;
        let db_input = QualityScoreInput {
            // CLONE_REASON: record_id returned in outcome and stored in DB
            id: record_id.clone(),
            // CLONE_REASON: owned target_type for DB insert
            target_type: req.target_type.clone(),
            // CLONE_REASON: owned target_id for DB insert
            target_id: req.target_id.clone(),
            // CLONE_REASON: owned profile name for DB insert
            profile: rubric.name.clone(),
            // CLONE_REASON: owned rubric version for DB insert
            rubric_version: rubric.version.clone(),
            total_score: card.total_score,
            passed: false,
            verdict: "FAIL".to_string(),
            asset_counts_json,
            pillars_json,
            critic_notes_json: "[]".to_string(),
        };
        db.record_quality_score(&db_input)?;
        return Ok(QualityGateOutcome {
            record_id,
            status: QualityGateStatus::Blocked,
            scorecard: Some(card),
            baseline,
            delta_vs_baseline: None,
            markdown_report,
        });
    }

    // 5. Call Tier-2 Blind Critic (fail-closed on network/schema error).
    let critic_req = BlindCriticRequest {
        // CLONE_REASON: serialize target_type in blind critic payload
        target_type: req.target_type.clone(),
        // CLONE_REASON: serialize target_id in blind critic payload
        target_id: req.target_id.clone(),
        // CLONE_REASON: serialize profile name in blind critic payload
        profile: rubric.name.clone(),
        // CLONE_REASON: serialize rubric version in blind critic payload
        rubric_version: rubric.version.clone(),
        // CLONE_REASON: serialize rubric pillars in blind critic payload
        pillars: rubric.pillars.clone(),
        // CLONE_REASON: serialize media_richness_budget in blind critic payload
        media_richness_budget: rubric.media_richness_budget.clone(),
        // CLONE_REASON: serialize critic settings in blind critic payload
        critic_settings: rubric.critic.clone(),
        // CLONE_REASON: serialize asset inventory in blind critic payload
        inventory: req.inventory.clone(),
        // CLONE_REASON: serialize preview frame paths in blind critic payload
        preview_frames: req.preview_frames.clone(),
    };

    let critic_resp = match call_blind_critic(&req.critic, &critic_req).await {
        Ok(resp) => resp,
        Err(reason) => {
            let input_summary = format!(
                "{}:{} frames={}",
                req.target_type,
                req.target_id,
                req.preview_frames.len()
            );
            tracing::info!(
                target: "izumi_pipeline::ai_agent",
                agent = "blind_critic",
                %input_summary,
                output_summary = "pending_human_review",
                decision_reason = %redact_text(&reason, 300),
                "blind critic fail-closed"
            );
            let notes_json = serde_json::to_string(&vec![&reason])?;
            let db_input = QualityScoreInput {
                // CLONE_REASON: record_id returned in outcome and stored in DB
                id: record_id.clone(),
                // CLONE_REASON: owned target_type for DB insert
                target_type: req.target_type.clone(),
                // CLONE_REASON: owned target_id for DB insert
                target_id: req.target_id.clone(),
                // CLONE_REASON: owned profile name for DB insert
                profile: rubric.name.clone(),
                // CLONE_REASON: owned rubric version for DB insert
                rubric_version: rubric.version.clone(),
                total_score: 0,
                passed: false,
                verdict: "PENDING_HUMAN_REVIEW".to_string(),
                asset_counts_json,
                pillars_json: "[]".to_string(),
                critic_notes_json: notes_json,
            };
            db.record_quality_score(&db_input)?;
            let markdown_report = format!(
                "### Quality Gate — `{}` v{} (PENDING_HUMAN_REVIEW)\n\n- Lý do: {reason}\n",
                rubric.name, rubric.version
            );
            return Ok(QualityGateOutcome {
                record_id,
                status: QualityGateStatus::PendingHumanReview { reason },
                scorecard: None,
                baseline,
                delta_vs_baseline: None,
                markdown_report,
            });
        }
    };

    // 6. Validate Critic schema strictly (1-to-1 pillars & score <= weight) before scoring.
    let input_summary = format!(
        "{}:{} frames={}",
        req.target_type,
        req.target_id,
        req.preview_frames.len()
    );
    tracing::info!(
        target: "izumi_pipeline::ai_agent",
        agent = "blind_critic",
        %input_summary,
        output_summary = %format!("pillars={}", critic_resp.pillars.len()),
        decision_reason = "critic_scorecard_received",
        "blind critic completed"
    );
    let mut raw_scores: BTreeMap<String, (u32, Vec<String>)> = BTreeMap::new();
    let mut all_notes: Vec<String> = Vec::new();
    for (pillar, grade) in critic_resp.pillars {
        all_notes.extend(grade.notes.iter().cloned());
        raw_scores.insert(pillar, (grade.score, grade.notes));
    }
    if let Err(reason) = validate_critic_scores(&rubric, &raw_scores) {
        let notes_json = serde_json::to_string(&vec![&reason])?;
        let db_input = QualityScoreInput {
            // CLONE_REASON: record_id returned in outcome and stored in DB
            id: record_id.clone(),
            // CLONE_REASON: owned target_type for DB insert
            target_type: req.target_type.clone(),
            // CLONE_REASON: owned target_id for DB insert
            target_id: req.target_id.clone(),
            // CLONE_REASON: owned profile name for DB insert
            profile: rubric.name.clone(),
            // CLONE_REASON: owned rubric version for DB insert
            rubric_version: rubric.version.clone(),
            total_score: 0,
            passed: false,
            verdict: "PENDING_HUMAN_REVIEW".to_string(),
            asset_counts_json,
            pillars_json: "[]".to_string(),
            critic_notes_json: notes_json,
        };
        db.record_quality_score(&db_input)?;
        let markdown_report = format!(
            "### Quality Gate — `{}` v{} (PENDING_HUMAN_REVIEW)\n\n- Lý do: {reason}\n",
            rubric.name, rubric.version
        );
        return Ok(QualityGateOutcome {
            record_id,
            status: QualityGateStatus::PendingHumanReview { reason },
            scorecard: None,
            baseline,
            delta_vs_baseline: None,
            markdown_report,
        });
    }

    let card = evaluate_scorecard(
        &rubric,
        &raw_scores,
        req.technical_passed,
        budget_violations,
        contract_drops,
    );
    let delta_vs_baseline = baseline
        .as_ref()
        .map(|b| f64::from(card.total_score) - b.median_score);

    let (status, passed, verdict_str) = match card.verdict {
        ScoreVerdict::Pass => (QualityGateStatus::Passed, true, "PASS"),
        ScoreVerdict::Advisory => (QualityGateStatus::Advisory, false, "ADVISORY"),
        ScoreVerdict::Fail => (QualityGateStatus::Blocked, false, "FAIL"),
    };

    let markdown_report = render_scorecard_markdown(&card);
    let pillars_json = serde_json::to_string(&card.pillars)?;
    let critic_notes_json = serde_json::to_string(&all_notes)?;

    let db_input = QualityScoreInput {
        // CLONE_REASON: record_id returned in outcome and stored in DB
        id: record_id.clone(),
        // CLONE_REASON: owned target_type for DB insert
        target_type: req.target_type.clone(),
        // CLONE_REASON: owned target_id for DB insert
        target_id: req.target_id.clone(),
        // CLONE_REASON: owned profile name for DB insert
        profile: rubric.name.clone(),
        // CLONE_REASON: owned rubric version for DB insert
        rubric_version: rubric.version.clone(),
        total_score: card.total_score,
        passed,
        verdict: verdict_str.to_string(),
        asset_counts_json,
        pillars_json,
        critic_notes_json,
    };
    db.record_quality_score(&db_input)?;

    Ok(QualityGateOutcome {
        record_id,
        status,
        scorecard: Some(card),
        baseline,
        delta_vs_baseline,
        markdown_report,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gemini_prompt_includes_media_richness_budget_from_rubric() {
        let rubric = load_rubric("japanese_lesson_v1", None).expect("load japanese_lesson_v1");
        let payload = BlindCriticRequest {
            target_type: "lesson".to_string(),
            target_id: "try-n2-1-8".to_string(),
            profile: rubric.name.clone(),
            rubric_version: rubric.version.clone(),
            pillars: rubric.pillars.clone(),
            media_richness_budget: rubric.media_richness_budget.clone(),
            critic_settings: rubric.critic.clone(),
            inventory: AssetInventory::default(),
            preview_frames: Vec::new(),
        };

        let prompt = build_gemini_prompt(&payload).expect("build_gemini_prompt");
        assert!(
            prompt.contains("Rubric Media Richness Budget"),
            "prompt must contain media richness budget header"
        );
        assert!(prompt.contains("\"min_blender_shots\""));
        assert!(prompt.contains("\"min_ai_images\""));
        assert!(prompt.contains("\"max_image_reuse_ratio\""));
        assert!(prompt.contains("\"min_illustrated_scene_ratio\""));
        assert!(prompt.contains("\"min_sfx_cues\""));
        assert!(prompt.contains("\"require_bgm_mood\""));
        assert!(
            prompt.contains("Repeated-Defect Cap"),
            "prompt must cap repeated deductions per defect type"
        );
    }

    #[test]
    fn adaptive_preview_limit_and_inline_cap_match_phase_3_5_spec() {
        assert_eq!(MAX_TOTAL_INLINE_BYTES, 14 * 1024 * 1024);
        assert_eq!(adaptive_preview_frame_limit(0), 0);
        assert_eq!(adaptive_preview_frame_limit(1), 1);
        assert_eq!(adaptive_preview_frame_limit(14), 14);
        assert_eq!(adaptive_preview_frame_limit(40), MAX_GEMINI_PREVIEW_FRAMES);

        let frames: Vec<String> = (0..30).map(|i| format!("{i:02}-vn.jpg")).collect();
        let picked =
            select_even_preview_frames(&frames, adaptive_preview_frame_limit(frames.len()));
        assert_eq!(picked.len(), MAX_GEMINI_PREVIEW_FRAMES);
        assert_eq!(picked.first().copied(), Some("00-vn.jpg"));
        assert_eq!(picked.last().copied(), Some("29-vn.jpg"));
    }
}

#[cfg(test)]
mod telemetry_usage_tests {
    use super::{
        estimate_gemini_cost_usd, extract_gemini_usage, extract_http_critic_usage, CriticUsage,
    };

    #[test]
    fn extract_gemini_usage_is_fail_safe_for_missing_and_partial_fields() {
        let empty = serde_json::json!({"candidates": []});
        assert_eq!(extract_gemini_usage(&empty), None);

        let partial = serde_json::json!({
            "usageMetadata": {
                "promptTokenCount": 1200,
                "candidatesTokenCount": 350,
                "thoughtsTokenCount": null
            }
        });
        assert_eq!(
            extract_gemini_usage(&partial),
            Some(CriticUsage {
                input_tokens: Some(1200),
                output_tokens: Some(350),
                thoughts_tokens: None,
            })
        );
    }

    #[test]
    fn estimate_gemini_cost_usd_includes_thoughts_and_ignores_unknown() {
        let u = CriticUsage {
            input_tokens: Some(1_000_000),
            output_tokens: Some(500_000),
            thoughts_tokens: Some(500_000),
        };
        let flash = estimate_gemini_cost_usd("gemini-2.5-flash", &u);
        assert!(flash.is_some_and(|v| (v - 2.80).abs() < 1e-6));
        assert_eq!(estimate_gemini_cost_usd("local-llama", &u), None);
    }

    #[test]
    fn extract_http_critic_usage_handles_absent_and_present_usage() {
        let absent = serde_json::json!({"pillars": {"visual": {"score": 20, "notes": []}}});
        assert_eq!(extract_http_critic_usage(&absent), None);

        let present = serde_json::json!({
            "pillars": {"visual": {"score": 20, "notes": []}},
            "usage": {"input_tokens": 900, "output_tokens": 120}
        });
        assert_eq!(
            extract_http_critic_usage(&present),
            Some(CriticUsage {
                input_tokens: Some(900),
                output_tokens: Some(120),
                thoughts_tokens: None,
            })
        );
    }
}
