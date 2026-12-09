//! Bước tts native (Chặng 3 · Mục 3.2): tổng hợp giọng hội thoại qua textts và cache theo nội dung.
//!
//! Python dựng thân yêu cầu (`opencut_ptc.py:textts_dialogue`) và giữ vòng QC nghe lại. Rust làm phần
//! truyền tải: lấy từ điển cách đọc, tính khóa, kiểm cache, gọi `POST /api/v1/dialogue` đúng một lần,
//! tải mp3/srt/timeline về thư mục bài, rồi ghi cache.
//!
//! - **Khóa** `tts:<sha256>`: JSON chuẩn hóa của thân yêu cầu + từ điển `readings` + `aivis_dict`.
//!   Golden: `tests/parity_tts` (sinh bởi `tools/gen_tts_key_golden.py` từ `scripts/tts_cache_key.py`).
//! - **Cache:** `scene_cache` với `output_path` = file âm thanh. Chỉ tin cache khi đủ mp3/srt/timeline/meta
//!   còn trên đĩa và đường dẫn khớp. Meta (`<tên>.tts-dialogue.json`) là phản hồi đầy đủ của textts.
//! - **Từ điển bắt buộc:** không lấy được `readings` thì dừng, không cache, không bỏ qua.
//! - **Lease GPU:** một `GpuLeaseGuard` cho cả bước (POST đến khi tải xong). Aivis chạy được cả CUDA/DirectML,
//!   nên xin lease là biện pháp thận trọng; hub tắt thì chạy không lease.
//! - **Lỗi (D1):** lỗi thì dừng, không ghi cache. POST không retry.
//!
//! Khác biệt có chủ đích so với Python (chặt hơn, xem README mục 3.2 · INTENTIONAL_STRICTNESS):
//! khóa băm cả `aivis_dict`; kiểm file tồn tại trước khi tin cache; từ điển bắt buộc; meta bắt buộc khi cache.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use izumi_db::{DbError, IzumiDb};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use thiserror::Error;

use crate::clients::ClientError;
use crate::lease_guard::{acquire_gpu_or_fallback, GpuLeaseGuard, LeaseError};
use crate::textts::{AudioContainer, DialogueRequest, TexttsClient};

/// Tiền tố khóa `scene_cache` cho bước tts (dùng chung bảng, không cần migration).
pub const CACHE_PREFIX: &str = "tts:";
/// Phiên bản công thức khóa. Đổi công thức thì đổi chuỗi này và golden cùng lúc.
pub const KEY_VERSION: &str = "izumi-tts-v1";
/// Người giữ lease của bước tts.
pub const HOLDER: &str = "tts_dialogue";
/// TTL lease (giây): dài hơn timeout POST dialogue (1200 s) cộng đệm.
pub const LEASE_TTL_SEC: u64 = 1800;
/// Timeout tải một file từ `/files/` (giây).
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(120);
/// Đuôi file meta cạnh các file âm thanh (không trùng `<tên>.tts.json` của Python).
const META_SUFFIX: &str = ".tts-dialogue.json";

/// JSON chuẩn hóa: khóa sắp xếp, gọn, không escape ký tự không phải ASCII (khớp `canonical_json` của Python).
pub fn canonical_json(value: &Value) -> String {
    // Value chỉ có khóa chuỗi, nên serialize không thể lỗi; chuỗi rỗng không bao giờ xảy ra.
    serde_json::to_string(value).unwrap_or_default()
}

/// Khóa cache của một lần tổng hợp (khớp `tts_key` của `scripts/tts_cache_key.py`).
pub fn tts_key(body: &Value, readings: &Value, aivis_dict: &Value) -> String {
    let payload = json!({
        "version": KEY_VERSION,
        "body": body,
        "readings": readings,
        "aivis_dict": aivis_dict,
    });
    hex::encode(Sha256::digest(canonical_json(&payload).as_bytes()))
}

#[derive(Debug, Clone)]
pub struct TtsConfig {
    /// Địa chỉ textts, ví dụ `http://127.0.0.1:8000`.
    pub textts_url: String,
    /// Địa chỉ hub để xin lease GPU.
    pub hub_url: String,
    /// Thư mục đích của các file bài (mp3, srt, timeline, meta).
    pub out_dir: PathBuf,
    /// Tên gốc của bài (không kèm đuôi), ví dụ `1-02`.
    pub name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TtsStatus {
    /// Đã có cache hợp lệ: không gọi textts.
    Cached,
    /// Vừa tổng hợp và ghi cache.
    Rendered,
}

#[derive(Debug, Clone)]
pub struct TtsOutcome {
    pub status: TtsStatus,
    pub key: String,
    /// Phản hồi đầy đủ của textts, với `files` trỏ tới file đã nằm trong thư mục bài.
    pub response: Value,
    pub audio: PathBuf,
    pub srt: PathBuf,
    pub timeline: PathBuf,
    pub meta: PathBuf,
}

#[derive(Debug, Error)]
pub enum TtsError {
    #[error("thân yêu cầu dialogue không đọc được: {0}")]
    BadBody(String),

    #[error("yêu cầu không hợp lệ: {0}")]
    Invalid(String),

    #[error("không lấy được từ điển cách đọc từ textts (cần cho khóa cache): {0}")]
    Readings(ClientError),

    #[error("textts lỗi khi tổng hợp: {0}")]
    Dialogue(ClientError),

    #[error(transparent)]
    Lease(#[from] LeaseError),

    #[error("textts không cho file {key} và không có URL tải về")]
    MissingFile { key: String },

    #[error("không tải được {url}: {reason}")]
    Download { url: String, reason: String },

    #[error("lỗi file {path}: {reason}")]
    Io { path: PathBuf, reason: String },

    #[error(transparent)]
    Db(#[from] DbError),
}

/// Tổng hợp một bài hội thoại. `body` là đúng thân `POST /api/v1/dialogue` mà Python đã dựng.
pub async fn run_dialogue(
    body: &Value,
    cfg: &TtsConfig,
    db: &IzumiDb,
) -> Result<TtsOutcome, TtsError> {
    // CLONE_REASON: from_value nhận quyền sở hữu, còn `body` gốc vẫn cần cho khóa cache
    let req: DialogueRequest =
        serde_json::from_value(body.clone()).map_err(|e| TtsError::BadBody(e.to_string()))?;
    req.validate().map_err(TtsError::Invalid)?;

    let client = TexttsClient::new(&cfg.textts_url);
    let readings = client.readings().await.map_err(TtsError::Readings)?;
    let readings_value = json!(readings.readings);
    let key = tts_key(body, &readings_value, &readings.aivis_dict);
    let cache_key = format!("{CACHE_PREFIX}{key}");

    let ext = match req.options.format {
        AudioContainer::Mp3 => "mp3",
        AudioContainer::Wav => "wav",
    };
    let audio = cfg.out_dir.join(format!("{}.{ext}", cfg.name));
    let srt = cfg.out_dir.join(format!("{}.srt", cfg.name));
    let timeline = cfg.out_dir.join(format!("{}.timeline.json", cfg.name));
    let meta = cfg.out_dir.join(format!("{}{META_SUFFIX}", cfg.name));

    let key_prefix = &key[..key.len().min(12)];
    if let Some((response, saved_ms)) =
        cached_response(db, &cache_key, &audio, &srt, &timeline, &meta)?
    {
        tracing::info!(
            target: "izumi_pipeline::cache",
            layer = "tts",
            %key_prefix,
            hit = true,
            saved_ms_est = saved_ms.max(0) as u64,
            "tts cache hit"
        );
        return Ok(TtsOutcome {
            status: TtsStatus::Cached,
            key,
            response,
            audio,
            srt,
            timeline,
            meta,
        });
    }

    let mut lease: Option<GpuLeaseGuard> =
        acquire_gpu_or_fallback(&cfg.hub_url, None, HOLDER, LEASE_TTL_SEC, 0).await?;
    let render_started = Instant::now();
    let result = render(&client, &req, cfg, &audio, &srt, &timeline, &meta).await;
    let render_ms = i64::try_from(render_started.elapsed().as_millis()).unwrap_or(i64::MAX);
    if let Some(guard) = lease.take() {
        let _ = guard.release().await;
    }
    let response = result?;

    db.put_scene_cache_timed(
        &cache_key,
        &cfg.name,
        &key,
        &audio.display().to_string(),
        render_ms,
    )?;
    tracing::info!(
        target: "izumi_pipeline::cache",
        layer = "tts",
        %key_prefix,
        hit = false,
        saved_ms_est = 0u64,
        render_ms,
        "tts cache miss"
    );
    Ok(TtsOutcome {
        status: TtsStatus::Rendered,
        key,
        response,
        audio,
        srt,
        timeline,
        meta,
    })
}

/// Trả meta của lần tổng hợp trước nếu cache còn dùng được; ngược lại `None` (sẽ tổng hợp lại).
fn cached_response(
    db: &IzumiDb,
    cache_key: &str,
    audio: &Path,
    srt: &Path,
    timeline: &Path,
    meta: &Path,
) -> Result<Option<(Value, i64)>, TtsError> {
    if !(audio.is_file() && srt.is_file() && timeline.is_file() && meta.is_file()) {
        return Ok(None);
    }
    let Some(entry) = db.get_scene_cache(cache_key)? else {
        return Ok(None);
    };
    if entry.output_path != audio.display().to_string() {
        return Ok(None);
    }
    // Meta hỏng thì coi như không có cache: tổng hợp lại thay vì trả dữ liệu thiếu.
    let text = fs::read_to_string(meta).map_err(|e| io_err(meta, e))?;
    Ok(serde_json::from_str::<Value>(&text)
        .ok()
        .map(|val| (val, entry.render_duration_ms)))
}

async fn render(
    client: &TexttsClient,
    req: &DialogueRequest,
    cfg: &TtsConfig,
    audio: &Path,
    srt: &Path,
    timeline: &Path,
    meta: &Path,
) -> Result<Value, TtsError> {
    let response = client.dialogue(req).await.map_err(TtsError::Dialogue)?;
    fs::create_dir_all(&cfg.out_dir).map_err(|e| io_err(&cfg.out_dir, e))?;

    let targets = [("audio", audio), ("srt", srt), ("timeline_json", timeline)];
    let http = reqwest::Client::new();
    let mut files = serde_json::Map::new();
    for (key, target) in targets {
        fetch_file(&http, &response.files, key, target, &cfg.textts_url).await?;
        files.insert(key.to_string(), json!(target.display().to_string()));
    }

    let mut value =
        serde_json::to_value(&response).map_err(|e| TtsError::BadBody(e.to_string()))?;
    if let Some(obj) = value.as_object_mut() {
        obj.insert("files".to_string(), Value::Object(files));
    }
    fs::write(meta, canonical_pretty(&value)).map_err(|e| io_err(meta, e))?;
    Ok(value)
}

/// Lấy một file: dùng đường dẫn cục bộ nếu máy này có, không thì tải từ `/files/` qua `textts_url`.
async fn fetch_file(
    http: &reqwest::Client,
    files: &std::collections::BTreeMap<String, String>,
    key: &str,
    target: &Path,
    textts_url: &str,
) -> Result<(), TtsError> {
    if let Some(local) = files.get(key) {
        let local = PathBuf::from(local);
        if local.is_file() {
            if local != target {
                fs::copy(&local, target).map_err(|e| io_err(target, e))?;
            }
            return Ok(());
        }
    }
    let Some(url) = files.get(&format!("{key}_url")) else {
        return Err(TtsError::MissingFile {
            key: key.to_string(),
        });
    };
    // textts báo http://127.0.0.1:8000/files/...; tải từ textts_url mà lần chạy này dùng.
    let path = url_path(url);
    let request_url = format!("{}{}", textts_url.trim_end_matches('/'), path);
    let resp = http
        .get(&request_url)
        .timeout(DOWNLOAD_TIMEOUT)
        .send()
        .await
        .map_err(|e| TtsError::Download {
            url: request_url.clone(),
            reason: e.to_string(),
        })?;
    if !resp.status().is_success() {
        return Err(TtsError::Download {
            url: request_url,
            reason: format!("HTTP {}", resp.status().as_u16()),
        });
    }
    let bytes = resp.bytes().await.map_err(|e| TtsError::Download {
        url: request_url.clone(),
        reason: e.to_string(),
    })?;
    fs::write(target, &bytes).map_err(|e| io_err(target, e))?;
    Ok(())
}

/// Phần đường dẫn của một URL (`http://h:p/files/a.mp3` -> `/files/a.mp3`); URL không có `/` thì giữ nguyên.
fn url_path(url: &str) -> String {
    let after_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    match after_scheme.find('/') {
        Some(idx) => after_scheme[idx..].to_string(),
        None => "/".to_string(),
    }
}

fn canonical_pretty(value: &Value) -> String {
    // Value không có lỗi serialize; xem canonical_json.
    serde_json::to_string_pretty(value).unwrap_or_default() + "\n"
}

fn io_err(path: &Path, source: std::io::Error) -> TtsError {
    TtsError::Io {
        path: path.to_path_buf(),
        reason: source.to_string(),
    }
}
