//! Bước 2b native (Chặng 3 · Mục 3.3): sinh ảnh và SFX qua IMEJI v2 từ `storyboard.json`.
//!
//! Đối chiếu với `apps/opencut/pipeline/2b_gen_assets.py`: Python là **mức sàn** hành vi, không phải trần.
//! Các điểm chặt hơn Python có chủ đích (ghi trong README, mục PR #32, `INTENTIONAL_STRICTNESS`):
//! 1. Xin GPU lease cho cả batch bằng `GpuLeaseGuard` (Python không xin lease).
//! 2. Khóa cache băm đủ tham số yêu cầu (`imeji:<sha256>`), không chỉ prompt.
//! 3. Chỉ dùng lại cache khi file kết quả còn trên đĩa.
//! 4. Request được kiểm luật (`validate`) trước khi gửi, ở `ImejiV2Client`.
//! 5. Mỗi GET `/jobs/{id}` và `/…?meta=true` có retry giới hạn, ở `ImejiV2Client`.
//!
//! Lỗi một cảnh dừng cả batch và không ghi manifest (giống Python). Chạy lại thì cảnh đã sinh nằm trong cache.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use izumi_db::{DbError, IzumiDb};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use crate::clients::ClientError;
use crate::imeji::{
    AssetKind, AudioSfxRequest, GenerateResponse, ImageGenerateRequest, ImejiV2Client,
};
use crate::imeji_start::{ensure_running, ImejiAutostart, ImejiStartError};
use crate::lease_guard::{acquire_gpu_or_fallback, GpuLeaseGuard, LeaseError};

/// Tiền tố khóa `scene_cache` cho asset IMEJI (không cần migration: dùng chung bảng).
pub const CACHE_PREFIX: &str = "imeji:";
/// Marker mục asset trong `build/filtered_api_docs.md`, giống `2b_gen_assets._DOCS_MARKER`.
pub const DOCS_MARKER: &str = "## 4. Assets từ IMEJI v2 (`build/imeji_assets.json`)";
/// Tên người giữ lease, giống nhãn Python (`2b_gen_assets`).
pub const HOLDER: &str = "2b_gen_assets";
/// Thời hạn lease (giây), cùng mức với `izumi_pipeline` khi xin lease.
pub const LEASE_TTL_SEC: u64 = 1800;

const DEFAULT_IMEJI_URL: &str = "http://127.0.0.1:8002";
const IMAGE_WAIT_SEC: f64 = 120.0;
const SFX_WAIT_SEC: f64 = 90.0;
const MAX_WAIT_SEC: f64 = 300.0;
const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(600);
const UNLOAD_FAILED_HINT: &str = "không nhả được VRAM của IMEJI (bỏ qua, giống Python)";

#[derive(Debug, thiserror::Error)]
pub enum Assets2bError {
    /// Thông điệp giữ đúng chữ của `_verify_approved` trong Python.
    #[error("{0}")]
    NotApproved(String),
    #[error("storyboard.json không hợp lệ: {0}")]
    InvalidStoryboard(String),
    #[error(transparent)]
    Lease(#[from] LeaseError),
    #[error(transparent)]
    Imeji(#[from] ClientError),
    #[error(transparent)]
    Start(#[from] ImejiStartError),
    #[error("IMEJI v2 job '{job_id}' failed: {message}")]
    JobFailed { job_id: String, message: String },
    #[error("IMEJI v2 job '{job_id}' timed out after {secs}s")]
    JobTimeout { job_id: String, secs: f64 },
    #[error("phản hồi IMEJI không đúng hợp đồng: {0}")]
    BadResponse(String),
    #[error(transparent)]
    Db(#[from] DbError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error(transparent)]
    Json(#[from] serde_json::Error),
}

/// Cấu hình chạy. `unload_after` tương ứng với `not --keep-vram` của Python.
#[derive(Debug, Clone)]
pub struct Assets2bConfig {
    pub imeji_url: String,
    pub hub_url: String,
    /// Thư mục asset của IMEJI (`<IMEJI_ROOT>/assets`), nơi `file_relpath` được ghép vào.
    pub assets_dir: PathBuf,
    pub dry_run: bool,
    pub unload_after: bool,
    pub poll_interval: Duration,
    /// Tự bật IMEJI khi cần sinh asset; `None` thì coi như dịch vụ đã chạy.
    pub autostart: Option<ImejiAutostart>,
}

impl Assets2bConfig {
    pub fn new(
        imeji_url: impl Into<String>,
        hub_url: impl Into<String>,
        assets_dir: impl Into<PathBuf>,
    ) -> Self {
        Self {
            imeji_url: imeji_url.into(),
            hub_url: hub_url.into(),
            assets_dir: assets_dir.into(),
            dry_run: false,
            unload_after: true,
            poll_interval: DEFAULT_POLL_INTERVAL,
            autostart: None,
        }
    }

    /// Cấu hình chạy thật trong dự án: tham số, rồi `IMEJI_V2_URL` / `IMEJI_ROOT`, rồi mặc định
    /// dưới `root`; có tự bật IMEJI.
    #[must_use]
    pub fn for_project(
        root: &Path,
        hub_url: &str,
        imeji_url: Option<String>,
        imeji_root: Option<PathBuf>,
    ) -> Self {
        let env = |key: &str| std::env::var(key).ok().filter(|v| !v.trim().is_empty());
        let url = imeji_url
            .or_else(|| env("IMEJI_V2_URL"))
            .unwrap_or_else(|| DEFAULT_IMEJI_URL.to_owned());
        let imeji_root = imeji_root
            .or_else(|| env("IMEJI_ROOT").map(PathBuf::from))
            .unwrap_or_else(|| root.join("services").join("imeji"));
        let mut cfg = Self::new(url, hub_url, imeji_root.join("assets"));
        cfg.autostart = Some(ImejiAutostart::new(imeji_root));
        cfg
    }
}

/// DB dùng chung của dự án, nơi có `scene_cache`.
#[must_use]
pub fn project_db_path(root: &Path) -> PathBuf {
    root.join("workspace").join("opencut.db")
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assets2bOutcome {
    pub manifest_path: PathBuf,
    pub has_requests: bool,
    pub docs_updated: bool,
}

/// Chạy đầy đủ bước 2b cho một bài. Trả lỗi nếu cổng duyệt, lease, IMEJI hay ghi file thất bại.
pub async fn run(
    lesson_dir: &Path,
    cfg: &Assets2bConfig,
    db: &IzumiDb,
) -> Result<Assets2bOutcome, Assets2bError> {
    verify_approved(lesson_dir)?;

    let sb_path = lesson_dir.join("storyboard.json");
    let sb: Value = serde_json::from_slice(&read_bytes(&sb_path)?)?;
    let lesson_id = lesson_id_of(&sb, lesson_dir);
    let plan = build_plan(&sb)?;
    let has_requests = plan
        .iter()
        .any(|s| !s.images.is_empty() || !s.sfx.is_empty());

    let client = ImejiV2Client::new(cfg.imeji_url.as_str());
    let lease: Option<GpuLeaseGuard> = if has_requests && !cfg.dry_run {
        prepare_gpu(&client, cfg).await?
    } else {
        None
    };

    let generated = generate_all(&plan, &lesson_id, &client, cfg, db).await;
    let manifest = match generated {
        Ok(m) => m,
        Err(err) => {
            release_lease(lease).await;
            return Err(err);
        }
    };

    let manifest_value = manifest_json(&lesson_id, &manifest);
    let build_dir = lesson_dir.join("build");
    fs::create_dir_all(&build_dir).map_err(|source| Assets2bError::Io {
        path: build_dir.to_path_buf(),
        source,
    })?;
    let manifest_path = build_dir.join("imeji_assets.json");
    let mut text = serde_json::to_string_pretty(&manifest_value)?;
    text.push('\n');
    write_bytes(&manifest_path, text.as_bytes())?;

    if has_requests && !cfg.dry_run && cfg.unload_after {
        if let Err(err) = client.unload().await {
            tracing::warn!(%err, "{UNLOAD_FAILED_HINT}");
        }
    }
    release_lease(lease).await;

    let docs_updated = if has_requests && !cfg.dry_run {
        append_docs(lesson_dir, &manifest)?
    } else {
        false
    };

    Ok(Assets2bOutcome {
        manifest_path,
        has_requests,
        docs_updated,
    })
}

/// Bật IMEJI nếu được yêu cầu, rồi xin lease cho cả lô.
async fn prepare_gpu(
    client: &ImejiV2Client,
    cfg: &Assets2bConfig,
) -> Result<Option<GpuLeaseGuard>, Assets2bError> {
    if let Some(auto) = &cfg.autostart {
        ensure_running(client, &cfg.hub_url, auto).await?;
    }
    Ok(acquire_gpu_or_fallback(&cfg.hub_url, None, HOLDER, LEASE_TTL_SEC, 0).await?)
}

/// Giải `image_prompt` / `images[].prompt` còn trống ảnh trong `visuals.json`
/// (port `imeji_v2.resolve_visuals_assets`). Trả số ảnh đã gắn; không có file thì 0.
///
/// # Errors
/// File không phải JSON, IMEJI hoặc lease lỗi, hoặc không ghi lại được file.
pub async fn resolve_visuals(
    visuals_path: &Path,
    cfg: &Assets2bConfig,
    db: &IzumiDb,
) -> Result<usize, Assets2bError> {
    if !visuals_path.is_file() {
        return Ok(0);
    }
    let mut data: Value = serde_json::from_slice(&read_bytes(visuals_path)?)?;
    let pending = pending_visuals(&data)?;
    if pending.is_empty() || cfg.dry_run {
        return Ok(0);
    }
    let lesson_id = visuals_path
        .parent()
        .and_then(Path::file_name)
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();

    let client = ImejiV2Client::new(cfg.imeji_url.as_str());
    let lease = prepare_gpu(&client, cfg).await?;
    let mut generated = 0;
    let mut failure = None;
    for item in &pending {
        let tags = ["opencut", item.tag];
        match image_asset(&client, cfg, db, &lesson_id, tags, &item.spec).await {
            Ok(asset) if !asset.remotion_src.is_empty() => {
                if let Some(slot) = data
                    .pointer_mut(&item.object)
                    .and_then(Value::as_object_mut)
                {
                    slot.insert(item.field.to_owned(), Value::String(asset.remotion_src));
                    generated += 1;
                }
            }
            Ok(_) => {}
            Err(err) => {
                failure = Some(err);
                break;
            }
        }
    }
    if generated > 0 && cfg.unload_after {
        if let Err(err) = client.unload().await {
            tracing::warn!(%err, "{UNLOAD_FAILED_HINT}");
        }
    }
    release_lease(lease).await;
    if let Some(err) = failure {
        return Err(err);
    }
    if generated > 0 {
        let mut text = serde_json::to_string_pretty(&data)?;
        text.push('\n');
        write_bytes(visuals_path, text.as_bytes())?;
    }
    Ok(generated)
}

/// Một ảnh còn thiếu trong `visuals.json`: object chứa nó (JSON pointer) và trường cần điền.
#[derive(Debug)]
struct PendingVisual {
    object: String,
    field: &'static str,
    tag: &'static str,
    spec: ImageSpec,
}

fn pending_visuals(data: &Value) -> Result<Vec<PendingVisual>, Assets2bError> {
    let mut pending = Vec::new();
    let scenes = data.get("scenes").and_then(Value::as_array);
    for (i, sc) in scenes.into_iter().flatten().enumerate() {
        let sid = i.to_string();
        if truthy(sc.get("image_prompt")) && !truthy(sc.get("image")) {
            pending.push(PendingVisual {
                object: format!("/scenes/{i}"),
                field: "image",
                tag: "visuals",
                spec: visual_spec(&sid, &sc["image_prompt"], sc, None)?,
            });
        }
        let images = sc.get("images").and_then(Value::as_array);
        for (j, im) in images.into_iter().flatten().enumerate() {
            if truthy(im.get("prompt")) && !truthy(im.get("src")) {
                pending.push(PendingVisual {
                    object: format!("/scenes/{i}/images/{j}"),
                    field: "src",
                    tag: "image_scene",
                    spec: visual_spec(&sid, &im["prompt"], im, Some(sc))?,
                });
            }
        }
    }
    Ok(pending)
}

/// Preset khi mục và cảnh không chỉ định. Prompt xin khung 16:9 là nền cảnh: `ui_flat` ra icon
/// 256×256 không dùng làm nền được, nên dùng `bg_anime` (khác biệt có chủ đích với bản Python).
fn default_style(prompt: &str) -> &'static str {
    if prompt.contains("16:9") {
        "bg_anime"
    } else {
        "ui_flat"
    }
}

/// `style_preset` lấy của mục, không có thì của cảnh, rồi theo prompt; `seed` của mục, mặc định 42.
fn visual_spec(
    sid: &str,
    prompt: &Value,
    item: &Value,
    scene: Option<&Value>,
) -> Result<ImageSpec, Assets2bError> {
    let style = |v: &Value| {
        v.get("style_preset")
            .filter(|s| truthy(Some(*s)))
            .map(as_text)
    };
    let prompt = as_text(prompt);
    let style_preset = style(item)
        .or_else(|| scene.and_then(style))
        .unwrap_or_else(|| default_style(&prompt).to_owned());
    Ok(ImageSpec {
        raw: Value::Null,
        prompt,
        style_preset,
        width: None,
        height: None,
        negative: String::new(),
        seed: optional_i64(item, "seed", sid, 0)?.unwrap_or(42),
        caption: Value::Null,
    })
}

/// Cổng duyệt, port của `_verify_approved` (so SHA-256 của `storyboard.json` với `.approved_hash`).
pub fn verify_approved(lesson_dir: &Path) -> Result<(), Assets2bError> {
    let sb_path = lesson_dir.join("storyboard.json");
    if !sb_path.exists() {
        return Err(Assets2bError::NotApproved(format!(
            "missing {}",
            sb_path.display()
        )));
    }
    let hash_path = lesson_dir.join("build").join(".approved_hash");
    if !hash_path.exists() {
        return Err(Assets2bError::NotApproved(format!(
            "missing {} — run `izumi gate director {}` first",
            hash_path.display(),
            sb_path.display()
        )));
    }
    let approved: Value = serde_json::from_slice(&read_bytes(&hash_path)?)
        .map_err(|e| Assets2bError::NotApproved(format!("corrupt .approved_hash: {e}")))?;
    let actual = hex::encode(Sha256::digest(read_bytes(&sb_path)?));
    let expected = approved.get("storyboard_sha256").and_then(Value::as_str);
    if expected != Some(actual.as_str()) {
        return Err(Assets2bError::NotApproved(format!(
            "storyboard.json modified since approval — re-run `izumi gate director {}`",
            sb_path.display()
        )));
    }
    Ok(())
}

/// Một cảnh đã đọc từ storyboard, giữ thứ tự như Python (ảnh trước, rồi SFX).
#[derive(Debug, Clone)]
struct ScenePlan {
    sid: String,
    images: Vec<ImageSpec>,
    sfx: Vec<SfxSpec>,
}

#[derive(Debug, Clone)]
struct ImageSpec {
    /// Yêu cầu gốc (dict), dùng cho `dry_run.request` như Python.
    raw: Value,
    prompt: String,
    style_preset: String,
    width: Option<u32>,
    height: Option<u32>,
    negative: String,
    seed: i64,
    caption: Value,
}

#[derive(Debug, Clone)]
struct SfxSpec {
    raw: Value,
    key: String,
    prompt: String,
    category: String,
    style_preset: Option<String>,
    duration_sec: Option<f64>,
    seed: i64,
}

fn lesson_id_of(sb: &Value, lesson_dir: &Path) -> String {
    match sb.get("lesson_id") {
        Some(Value::String(s)) if !s.is_empty() => s.to_owned(),
        _ => lesson_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
    }
}

/// Giá trị "đúng nghĩa Python": chuỗi lấy nguyên, còn lại chuyển thành chuỗi JSON.
fn as_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.to_owned(),
        other => other.to_string(),
    }
}

/// Python: `req if isinstance(req, dict) else {"prompt": str(req)}`.
fn as_request(v: &Value) -> Value {
    if v.is_object() {
        v.clone() // CLONE_REASON: giữ bản gốc cho dry_run.request, không thay đổi đầu vào
    } else {
        json!({ "prompt": as_text(v) })
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Object(o)) => !o.is_empty(),
        Some(Value::Number(_)) => true,
    }
}

fn build_plan(sb: &Value) -> Result<Vec<ScenePlan>, Assets2bError> {
    let scenes = sb.get("scenes").and_then(Value::as_array);
    let mut plan = Vec::new();
    for sc in scenes.into_iter().flatten() {
        let sid = sc.get("scene_id").map(as_text).unwrap_or_default();

        let mut img_raw: Vec<Value> = Vec::new();
        if truthy(sc.get("image_prompt")) {
            if let Some(p) = sc.get("image_prompt") {
                img_raw.push(as_request(p));
            }
        }
        for item in sc
            .get("image_prompts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            img_raw.push(as_request(item));
        }
        let mut images = Vec::new();
        for (idx, raw) in img_raw.into_iter().enumerate() {
            images.push(image_spec(&sid, idx, raw)?);
        }

        let mut sfx = Vec::new();
        for (idx, item) in sc
            .get("sfx_prompts")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .enumerate()
        {
            sfx.push(sfx_spec(&sid, idx, as_request(item))?);
        }

        if !images.is_empty() || !sfx.is_empty() {
            plan.push(ScenePlan { sid, images, sfx });
        }
    }
    Ok(plan)
}

fn image_spec(sid: &str, idx: usize, raw: Value) -> Result<ImageSpec, Assets2bError> {
    let prompt = raw.get("prompt").map(as_text).ok_or_else(|| {
        Assets2bError::InvalidStoryboard(format!("ảnh cảnh {sid}[{idx}] thiếu prompt"))
    })?;
    let style_preset = raw
        .get("style_preset")
        .filter(|v| truthy(Some(*v)))
        .map(as_text)
        .unwrap_or_else(|| default_style(&prompt).to_owned());
    let width = optional_u32(&raw, "width", sid, idx)?;
    let height = optional_u32(&raw, "height", sid, idx)?;
    let negative = raw
        .get("negative_prompt")
        .filter(|v| truthy(Some(*v)))
        .map(as_text)
        .unwrap_or_default();
    let seed = optional_i64(&raw, "seed", sid, idx)?.unwrap_or(42 + idx as i64);
    let caption = raw
        .get("caption")
        .cloned()
        .unwrap_or_else(|| Value::String(String::new()));
    Ok(ImageSpec {
        raw,
        prompt,
        style_preset,
        width,
        height,
        negative,
        seed,
        caption,
    })
}

fn sfx_spec(sid: &str, idx: usize, raw: Value) -> Result<SfxSpec, Assets2bError> {
    let prompt = raw.get("prompt").map(as_text).ok_or_else(|| {
        Assets2bError::InvalidStoryboard(format!("SFX cảnh {sid}[{idx}] thiếu prompt"))
    })?;
    let key = raw
        .get("key")
        .filter(|v| truthy(Some(*v)))
        .map(as_text)
        .unwrap_or_else(|| format!("{sid}_sfx_{idx}"));
    let category = raw
        .get("category")
        .filter(|v| truthy(Some(*v)))
        .map(as_text)
        .unwrap_or_else(|| "game_fx".to_owned());
    let style_preset = raw
        .get("style_preset")
        .filter(|v| truthy(Some(*v)))
        .map(as_text);
    let duration_sec = match raw.get("duration_sec") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_f64().ok_or_else(|| {
            Assets2bError::InvalidStoryboard(format!(
                "SFX cảnh {sid}[{idx}] duration_sec không phải số"
            ))
        })?),
    };
    let seed = optional_i64(&raw, "seed", sid, idx)?.unwrap_or(42 + idx as i64);
    Ok(SfxSpec {
        raw,
        key,
        prompt,
        category,
        style_preset,
        duration_sec,
        seed,
    })
}

fn optional_u32(
    raw: &Value,
    field: &str,
    sid: &str,
    idx: usize,
) -> Result<Option<u32>, Assets2bError> {
    match raw.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .and_then(|n| u32::try_from(n).ok())
            .map(Some)
            .ok_or_else(|| {
                Assets2bError::InvalidStoryboard(format!(
                    "ảnh cảnh {sid}[{idx}] {field} không phải số nguyên hợp lệ"
                ))
            }),
    }
}

fn optional_i64(
    raw: &Value,
    field: &str,
    sid: &str,
    idx: usize,
) -> Result<Option<i64>, Assets2bError> {
    match raw.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_i64().map(Some).ok_or_else(|| {
            Assets2bError::InvalidStoryboard(format!(
                "cảnh {sid}[{idx}] {field} không phải số nguyên"
            ))
        }),
    }
}

/// Asset đã có sau khi sinh hoặc lấy từ cache (đủ để ghi manifest).
#[derive(Debug, Clone)]
struct Asset {
    asset_id: String,
    disk_path: String,
    remotion_src: String,
    cache_hit: bool,
}

/// Manifest giữ thứ tự cảnh như `dict` của Python; cảnh trùng `scene_id` thì ghi đè tại chỗ.
#[derive(Debug, Default)]
struct Manifest {
    images: Vec<(String, Vec<Value>)>,
    sfx: Vec<(String, Vec<Value>)>,
}

fn put_scene(list: &mut Vec<(String, Vec<Value>)>, sid: &str, entries: Vec<Value>) {
    if let Some(slot) = list.iter_mut().find(|(k, _)| k == sid) {
        slot.1 = entries;
    } else {
        list.push((sid.to_owned(), entries));
    }
}

async fn generate_all(
    plan: &[ScenePlan],
    lesson_id: &str,
    client: &ImejiV2Client,
    cfg: &Assets2bConfig,
    db: &IzumiDb,
) -> Result<Manifest, Assets2bError> {
    let mut manifest = Manifest::default();
    for scene in plan {
        if !scene.images.is_empty() {
            let mut entries = Vec::with_capacity(scene.images.len());
            for img in &scene.images {
                if cfg.dry_run {
                    entries.push(json!({ "dry_run": true, "request": img.raw }));
                    continue;
                }
                let tags = [lesson_id, scene.sid.as_str()];
                let asset = image_asset(client, cfg, db, lesson_id, tags, img).await?;
                entries.push(json!({
                    "asset_id": asset.asset_id,
                    "disk_path": asset.disk_path,
                    "remotion_src": asset.remotion_src,
                    "caption": img.caption,
                    "cache_hit": asset.cache_hit,
                    "prompt": img.prompt,
                }));
            }
            put_scene(&mut manifest.images, &scene.sid, entries);
        }
        if !scene.sfx.is_empty() {
            let mut entries = Vec::with_capacity(scene.sfx.len());
            for s in &scene.sfx {
                if cfg.dry_run {
                    entries.push(json!({ "dry_run": true, "request": s.raw }));
                    continue;
                }
                let asset = sfx_asset(client, cfg, db, lesson_id, &scene.sid, s).await?;
                entries.push(json!({
                    "key": s.key,
                    "asset_id": asset.asset_id,
                    "disk_path": asset.disk_path,
                    "remotion_src": asset.remotion_src,
                    "cache_hit": asset.cache_hit,
                    "prompt": s.prompt,
                }));
            }
            put_scene(&mut manifest.sfx, &scene.sid, entries);
        }
    }
    Ok(manifest)
}

async fn image_asset(
    client: &ImejiV2Client,
    cfg: &Assets2bConfig,
    db: &IzumiDb,
    lesson_id: &str,
    tags: [&str; 2],
    img: &ImageSpec,
) -> Result<Asset, Assets2bError> {
    let key = cache_key(&json!({
        "kind": "image",
        "prompt": img.prompt,
        "negative_prompt": img.negative,
        "style_preset": img.style_preset,
        "width": img.width,
        "height": img.height,
        "seed": img.seed,
        "tags": tags,
        "use_cache": true,
        "semantic_reuse": true,
    }))?;
    if let Some(hit) = cached_asset(db, cfg, &key)? {
        return Ok(hit);
    }

    let mut req = ImageGenerateRequest::new(img.prompt.as_str());
    req.negative_prompt = img.negative.to_owned();
    req.width = img.width;
    req.height = img.height;
    req.style_preset = Some(img.style_preset.to_owned());
    req.seed = img.seed;
    req.tags = tags.map(str::to_owned).to_vec();
    req.wait_timeout_sec = IMAGE_WAIT_SEC.min(MAX_WAIT_SEC);

    let gen_started = Instant::now();
    let res = client.generate_image(&req).await?;
    let asset_id = resolve_job(client, cfg, &res, req.wait_timeout_sec).await?;
    let gen_ms = i64::try_from(gen_started.elapsed().as_millis()).unwrap_or(i64::MAX);
    let info = asset_info(client, cfg, AssetKind::Image, &asset_id).await?;
    store_if_present(db, &key, lesson_id, &asset_id, &info.disk_path, gen_ms)?;
    Ok(Asset {
        asset_id,
        disk_path: info.disk_path,
        remotion_src: info.remotion_src,
        cache_hit: res.cache_hit,
    })
}

async fn sfx_asset(
    client: &ImejiV2Client,
    cfg: &Assets2bConfig,
    db: &IzumiDb,
    lesson_id: &str,
    sid: &str,
    s: &SfxSpec,
) -> Result<Asset, Assets2bError> {
    let key = cache_key(&json!({
        "kind": "sfx",
        "prompt": s.prompt,
        "category": s.category,
        "style_preset": s.style_preset,
        "duration_sec": s.duration_sec,
        "seed": s.seed,
        "tags": [lesson_id, sid, "sfx"],
        "use_cache": true,
        "semantic_reuse": true,
    }))?;
    if let Some(hit) = cached_asset(db, cfg, &key)? {
        return Ok(hit);
    }

    let mut req = AudioSfxRequest::new(s.prompt.as_str());
    req.category = s.category.to_owned();
    req.style_preset = s.style_preset.clone(); // CLONE_REASON: Option<String> của spec còn dùng cho khóa cache và manifest
    req.duration_sec = s.duration_sec;
    req.seed = s.seed;
    req.tags = vec![lesson_id.to_owned(), sid.to_owned(), "sfx".to_owned()];
    req.wait_timeout_sec = SFX_WAIT_SEC.min(MAX_WAIT_SEC);

    let gen_started = Instant::now();
    let res = client.generate_sfx(&req).await?;
    let asset_id = resolve_job(client, cfg, &res, req.wait_timeout_sec).await?;
    let gen_ms = i64::try_from(gen_started.elapsed().as_millis()).unwrap_or(i64::MAX);
    let info = asset_info(client, cfg, AssetKind::Audio, &asset_id).await?;
    store_if_present(db, &key, lesson_id, &asset_id, &info.disk_path, gen_ms)?;
    Ok(Asset {
        asset_id,
        disk_path: info.disk_path,
        remotion_src: info.remotion_src,
        cache_hit: res.cache_hit,
    })
}

/// Khóa cache: SHA-256 của bản canonical (khóa JSON xếp theo thứ tự, vì `serde_json` không giữ thứ tự chèn).
fn cache_key(canonical: &Value) -> Result<String, Assets2bError> {
    let bytes = serde_json::to_vec(canonical)?;
    Ok(format!(
        "{CACHE_PREFIX}{}",
        hex::encode(Sha256::digest(bytes))
    ))
}

fn cached_asset(
    db: &IzumiDb,
    cfg: &Assets2bConfig,
    key: &str,
) -> Result<Option<Asset>, Assets2bError> {
    let Some(entry) = db.get_scene_cache(key)? else {
        return Ok(None);
    };
    let path = Path::new(&entry.output_path);
    if !path.is_file() {
        return Ok(None);
    }
    let key_prefix = &key[..key.len().min(18)];
    tracing::info!(
        target: "izumi_pipeline::cache",
        layer = "imeji",
        %key_prefix,
        hit = true,
        saved_ms_est = entry.render_duration_ms.max(0) as u64,
        "imeji cache hit"
    );
    let remotion_src = path
        .strip_prefix(&cfg.assets_dir)
        .map(|rel| remotion_from_relpath(&rel.to_string_lossy().replace('\\', "/")))
        .unwrap_or_default();
    Ok(Some(Asset {
        // TẠM THỜI (đã thầy duyệt, PR #33): `scene_cache` không có cột asset_id, nên cột `scene_hash`
        // đang giữ asset_id của IMEJI. Chặng 5 sẽ chuẩn hóa bằng migration thêm cột `asset_id`
        // (và trả `scene_hash` về đúng nghĩa băm cảnh). Xem README, mục PR #33.
        asset_id: entry.scene_hash,
        disk_path: entry.output_path,
        remotion_src,
        cache_hit: true,
    }))
}

fn store_if_present(
    db: &IzumiDb,
    key: &str,
    lesson_id: &str,
    asset_id: &str,
    disk_path: &str,
    render_duration_ms: i64,
) -> Result<(), Assets2bError> {
    if disk_path.is_empty() || !Path::new(disk_path).is_file() {
        return Ok(());
    }
    db.put_scene_cache_timed(key, lesson_id, asset_id, disk_path, render_duration_ms)?;
    let key_prefix = &key[..key.len().min(18)];
    tracing::info!(
        target: "izumi_pipeline::cache",
        layer = "imeji",
        %key_prefix,
        hit = false,
        saved_ms_est = 0u64,
        render_duration_ms,
        "imeji cache miss"
    );
    Ok(())
}

/// Nếu IMEJI trả `completed` thì lấy `asset_id`; nếu không thì chờ job theo đúng hợp đồng Python.
async fn resolve_job(
    client: &ImejiV2Client,
    cfg: &Assets2bConfig,
    res: &GenerateResponse,
    wait_sec: f64,
) -> Result<String, Assets2bError> {
    if res.status == "completed" {
        return res
            .asset_id
            .as_deref()
            .map(str::to_owned)
            .ok_or_else(|| Assets2bError::BadResponse(format!("thiếu asset_id: {res:?}")));
    }
    let job_id = res
        .job_id
        .as_deref()
        .ok_or_else(|| Assets2bError::BadResponse(format!("không có job_id: {res:?}")))?;
    poll_job(client, cfg, job_id, wait_sec).await
}

async fn poll_job(
    client: &ImejiV2Client,
    cfg: &Assets2bConfig,
    job_id: &str,
    wait_sec: f64,
) -> Result<String, Assets2bError> {
    let started = Instant::now();
    let deadline = started + Duration::from_secs_f64(wait_sec);
    let mut polls = 0u32;
    loop {
        polls = polls.saturating_add(1);
        let job = client.get_job(job_id).await?;
        match job.status.as_str() {
            "completed" => {
                let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
                tracing::info!(
                    target: "izumi_pipeline::ai_cost",
                    stage = "assets_2b",
                    model = "imeji_local_gpu",
                    imeji_job_id = %job_id,
                    polls,
                    duration_ms,
                    cost_usd = 0.0_f64,
                    "imeji asset job completed"
                );
                return job.asset_id.ok_or_else(|| {
                    Assets2bError::BadResponse(format!(
                        "job '{job_id}' completed nhưng thiếu asset_id"
                    ))
                });
            }
            "failed" => {
                return Err(Assets2bError::JobFailed {
                    job_id: job_id.to_owned(),
                    message: job.error_message.unwrap_or_else(|| "None".to_owned()),
                });
            }
            _ => {}
        }
        if Instant::now() >= deadline {
            return Err(Assets2bError::JobTimeout {
                job_id: job_id.to_owned(),
                secs: wait_sec,
            });
        }
        tokio::time::sleep(cfg.poll_interval).await;
    }
}

#[derive(Debug)]
struct AssetInfo {
    disk_path: String,
    remotion_src: String,
}

async fn asset_info(
    client: &ImejiV2Client,
    cfg: &Assets2bConfig,
    kind: AssetKind,
    asset_id: &str,
) -> Result<AssetInfo, Assets2bError> {
    let meta = client.asset_meta(kind, asset_id).await?;
    let rel = meta.file_relpath.replace('\\', "/");
    if rel.is_empty() {
        return Ok(AssetInfo {
            disk_path: String::new(),
            remotion_src: String::new(),
        });
    }
    Ok(AssetInfo {
        disk_path: cfg.assets_dir.join(&rel).to_string_lossy().into_owned(),
        remotion_src: remotion_from_relpath(&rel),
    })
}

/// Giống `imeji_v2._asset_paths`: `images/…` → `imeji-images/…`, `audio/…` → `imeji-audio/…`.
fn remotion_from_relpath(rel: &str) -> String {
    if let Some(rest) = rel.strip_prefix("images/") {
        format!("imeji-images/{rest}")
    } else if let Some(rest) = rel.strip_prefix("audio/") {
        format!("imeji-audio/{rest}")
    } else {
        String::new()
    }
}

fn manifest_json(lesson_id: &str, manifest: &Manifest) -> Value {
    let mut images = Map::new();
    for (sid, entries) in &manifest.images {
        images.insert(sid.to_owned(), Value::Array(entries.to_owned()));
    }
    let mut sfx = Map::new();
    for (sid, entries) in &manifest.sfx {
        sfx.insert(sid.to_owned(), Value::Array(entries.to_owned()));
    }
    json!({
        "lesson_id": lesson_id,
        "bgm": Value::Null,
        "images": Value::Object(images),
        "sfx": Value::Object(sfx),
    })
}

/// Port của `_append_assets_to_filtered_docs`. Trả `true` nếu có ghi file.
fn append_docs(lesson_dir: &Path, manifest: &Manifest) -> Result<bool, Assets2bError> {
    let docs = lesson_dir.join("build").join("filtered_api_docs.md");
    if !docs.exists() {
        return Ok(false);
    }
    let raw = String::from_utf8(read_bytes(&docs)?).map_err(|e| Assets2bError::Io {
        path: docs.to_path_buf(),
        source: std::io::Error::new(std::io::ErrorKind::InvalidData, e),
    })?;
    let base = if raw.contains(DOCS_MARKER) {
        let head = raw.split(DOCS_MARKER).next().unwrap_or_default();
        format!("{}\n", head.trim_end())
    } else {
        raw
    };

    let mut lines: Vec<String> = vec![
        String::new(),
        DOCS_MARKER.to_owned(),
        "- Không cần tự tạo lại đường dẫn — dùng trực tiếp `remotion_src` dưới đây trong `image_scene(...)` hoặc `background`:".to_owned(),
    ];
    let header_len = lines.len();
    for (sid, entries) in &manifest.images {
        for (idx, im) in entries.iter().enumerate() {
            let remotion = str_field(im, "remotion_src");
            if remotion.is_empty() {
                continue;
            }
            let caption = str_field(im, "caption");
            let cap = if caption.is_empty() {
                String::new()
            } else {
                format!(" ({caption})")
            };
            lines.push(format!(
                "- **Image `{sid}`[{idx}]{cap}:** `src=\"{remotion}\"`"
            ));
        }
    }
    for (sid, entries) in &manifest.sfx {
        for s in entries {
            let disk = str_field(s, "disk_path");
            if disk.is_empty() {
                continue;
            }
            let key = str_field(s, "key");
            lines.push(format!("- **SFX `{sid}` (`{key}`):** `{disk}`"));
        }
    }

    if lines.len() == header_len {
        return Ok(false);
    }
    let text = format!("{base}{}\n", lines.join("\n"));
    write_bytes(&docs, text.as_bytes())?;
    Ok(true)
}

fn str_field(v: &Value, field: &str) -> String {
    v.get(field).map(as_text).unwrap_or_default()
}

async fn release_lease(lease: Option<GpuLeaseGuard>) {
    if let Some(guard) = lease {
        if let Err(err) = guard.release().await {
            tracing::warn!(%err, "Không release được GPU lease của bước 2b");
        }
    }
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, Assets2bError> {
    fs::read(path).map_err(|source| Assets2bError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn write_bytes(path: &Path, bytes: &[u8]) -> Result<(), Assets2bError> {
    fs::write(path, bytes).map_err(|source| Assets2bError::Io {
        path: path.to_path_buf(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_2b_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("build")).expect("create temp dir");
        dir
    }

    fn approve(dir: &Path, storyboard: &str) {
        fs::write(dir.join("storyboard.json"), storyboard).expect("write storyboard");
        let sha = hex::encode(Sha256::digest(storyboard.as_bytes()));
        fs::write(
            dir.join("build").join(".approved_hash"),
            json!({ "storyboard_sha256": sha }).to_string(),
        )
        .expect("write hash");
    }

    #[test]
    fn approval_detects_edit_after_approval() {
        let dir = temp_dir("approval");
        approve(&dir, r#"{"scenes":[]}"#);
        assert!(verify_approved(&dir).is_ok());
        fs::write(dir.join("storyboard.json"), r#"{"scenes":[{}]}"#).expect("edit");
        let err = verify_approved(&dir).expect_err("must reject edited storyboard");
        assert!(err.to_string().contains("modified since approval"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn widescreen_prompt_defaults_to_background_preset() {
        let style = |prompt: &str, item: Value| {
            visual_spec("s1", &json!(prompt), &item, None)
                .expect("spec")
                .style_preset
        };
        let bg = "office hall, 16:9 visual novel background";
        assert_eq!(style(bg, json!({})), "bg_anime");
        assert_eq!(style("red apple icon", json!({})), "ui_flat");
        assert_eq!(style(bg, json!({ "style_preset": "ui_flat" })), "ui_flat");

        let from_storyboard = image_spec("s1", 0, json!({ "prompt": bg })).expect("spec");
        assert_eq!(from_storyboard.style_preset, "bg_anime");
    }

    #[test]
    fn cache_key_changes_with_every_parameter() {
        let base = json!({ "prompt": "fox", "seed": 42, "width": null });
        let other_seed = json!({ "prompt": "fox", "seed": 43, "width": null });
        let other_width = json!({ "prompt": "fox", "seed": 42, "width": 512 });
        let a = cache_key(&base).expect("key");
        assert!(a.starts_with(CACHE_PREFIX));
        assert_eq!(a, cache_key(&base).expect("same key again"));
        assert_ne!(a, cache_key(&other_seed).expect("seed key"));
        assert_ne!(a, cache_key(&other_width).expect("width key"));
    }

    #[test]
    fn cached_asset_is_reused_only_when_file_exists() {
        let dir = temp_dir("cache");
        let assets = dir.join("assets");
        fs::create_dir_all(assets.join("images")).expect("assets dir");
        let file = assets.join("images").join("a1.png");
        let db = IzumiDb::open_in_memory().expect("db");
        let cfg = Assets2bConfig::new("http://x", "http://y", &assets);
        let key = "imeji:testkey";
        db.put_scene_cache(key, "lesson", "a1", &file.to_string_lossy())
            .expect("put");

        assert!(cached_asset(&db, &cfg, key).expect("lookup").is_none());

        fs::write(&file, b"png").expect("write asset");
        let hit = cached_asset(&db, &cfg, key).expect("lookup").expect("hit");
        assert_eq!(hit.asset_id, "a1");
        assert!(hit.cache_hit);
        assert_eq!(hit.remotion_src, "imeji-images/a1.png");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_empty_visual_slots_are_pending() {
        let data = json!({ "scenes": [
            { "image_prompt": "a", "style_preset": "anime", "seed": 7 },
            { "image_prompt": "b", "image": "x.png" },
            { "style_preset": "photo", "images": [
                { "prompt": "c" },
                { "prompt": "d", "src": "y.png" },
                { "prompt": "e", "style_preset": "ink" },
            ] },
            "không phải object",
        ] });
        let got: Vec<(String, &str, String, i64)> = pending_visuals(&data)
            .expect("pending")
            .into_iter()
            .map(|p| (p.object, p.field, p.spec.style_preset, p.spec.seed))
            .collect();
        assert_eq!(
            got,
            [
                ("/scenes/0".to_owned(), "image", "anime".to_owned(), 7),
                (
                    "/scenes/2/images/0".to_owned(),
                    "src",
                    "photo".to_owned(),
                    42
                ),
                ("/scenes/2/images/2".to_owned(), "src", "ink".to_owned(), 42),
            ]
        );
    }

    #[test]
    fn docs_section_is_replaced_not_duplicated() {
        let dir = temp_dir("docs");
        fs::write(
            dir.join("build").join("filtered_api_docs.md"),
            format!("# API\n\n{DOCS_MARKER}\n- cũ\n"),
        )
        .expect("write docs");
        let manifest = Manifest {
            images: vec![(
                "s01".to_owned(),
                vec![json!({
                    "remotion_src": "imeji-images/a1.png",
                    "caption": "Ảnh",
                })],
            )],
            sfx: vec![],
        };
        assert!(append_docs(&dir, &manifest).expect("append"));
        let text =
            fs::read_to_string(dir.join("build").join("filtered_api_docs.md")).expect("read");
        assert_eq!(text.matches(DOCS_MARKER).count(), 1);
        assert!(text.contains("- **Image `s01`[0] (Ảnh):** `src=\"imeji-images/a1.png\"`"));
        assert!(!text.contains("- cũ"));
        let _ = fs::remove_dir_all(&dir);
    }
}
