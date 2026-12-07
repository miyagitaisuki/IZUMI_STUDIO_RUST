//! Client IMEJI v2 (cổng 8002): sinh ảnh, SFX, theo dõi job, nhả VRAM (Chặng 3 · Mục 3.1).
//!
//! Kiểu lấy từ `services/imeji/imeji/v2/api/schemas.py` (`ImageGenerateRequest`, `AudioSFXRequest`);
//! test drift ở cuối file đọc chính file đó để bắt lệch tên trường. Mặc định lấy từ `imeji_v2.py`
//! để kết quả khớp bước Python `2b_gen_assets.py`.
//!
//! Quy tắc thử lại: chỉ GET có retry (`clients::get_with_retry`). POST ra lệnh cho GPU nên một lần gửi,
//! không thử lại (quyết định Chặng 3: tránh lò chạy trùng khi phản hồi bị rớt).

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::clients::{get_with_retry, ClientError, GET_RETRY_BACKOFF};
use crate::textts::decode;

const IMAGE_GENERATE_PATH: &str = "/image/generate";
const AUDIO_SFX_PATH: &str = "/audio/sfx";
const SYSTEM_UNLOAD_PATH: &str = "/system/unload";
const JOB_PATH_PREFIX: &str = "/jobs/";
const HEALTH_PATH: &str = "/health";

/// Phản hồi của `GET /health` từ IMEJI v2.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImejiHealth {
    pub status: String,
    pub version: String,
    #[serde(default)]
    pub profile: Option<String>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// Đúng `ImageGenerateRequest` ở server. Trường `None` không gửi đi (server dùng mặc định của nó).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImageGenerateRequest {
    pub prompt: String,
    pub negative_prompt: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_preset: Option<String>,
    pub seed: i64,
    pub tags: Vec<String>,
    pub use_cache: bool,
    pub semantic_reuse: bool,
    pub wait: bool,
    pub wait_timeout_sec: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub transparent_bg: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bg_mode: Option<String>,
}

impl ImageGenerateRequest {
    /// Mặc định giống `imeji_v2.generate_image` (Python).
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            negative_prompt: String::new(),
            width: None,
            height: None,
            style_preset: Some("ui_flat".to_string()),
            seed: 42,
            tags: vec!["opencut".to_string()],
            use_cache: true,
            semantic_reuse: true,
            wait: true,
            wait_timeout_sec: 120.0,
            transparent_bg: None,
            bg_mode: None,
        }
    }

    /// Kiểm tra đúng các ràng buộc `Field(...)` của server, trước khi gửi.
    pub fn validate(&self) -> Result<(), String> {
        validate_prompt(&self.prompt, 2000)?;
        validate_size("width", self.width)?;
        validate_size("height", self.height)?;
        validate_wait(self.wait_timeout_sec)
    }
}

/// Đúng `AudioSFXRequest` ở server.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AudioSfxRequest {
    pub prompt: String,
    pub negative_prompt: String,
    pub category: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub style_preset: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duration_sec: Option<f64>,
    pub seed: i64,
    pub tags: Vec<String>,
    pub use_cache: bool,
    pub semantic_reuse: bool,
    pub wait: bool,
    pub wait_timeout_sec: f64,
}

impl AudioSfxRequest {
    /// Mặc định giống `imeji_v2.generate_sfx` (Python).
    pub fn new(prompt: impl Into<String>) -> Self {
        Self {
            prompt: prompt.into(),
            negative_prompt: String::new(),
            category: "game_fx".to_string(),
            style_preset: None,
            duration_sec: None,
            seed: 42,
            tags: vec!["opencut".to_string(), "sfx".to_string()],
            use_cache: true,
            semantic_reuse: true,
            wait: true,
            wait_timeout_sec: 90.0,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        validate_prompt(&self.prompt, 1500)?;
        if let Some(d) = self.duration_sec {
            if !(0.1..=90.0).contains(&d) {
                return Err(format!("duration_sec {d} ngoài khoảng 0.1–90"));
            }
        }
        validate_wait(self.wait_timeout_sec)
    }
}

/// Phản hồi của `/image/generate` và `/audio/sfx`: `completed` kèm `asset_id`, hoặc `job_id` để chờ.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct GenerateResponse {
    pub status: String,
    #[serde(default)]
    pub job_id: Option<String>,
    #[serde(default)]
    pub asset_id: Option<String>,
    #[serde(default)]
    pub cache_hit: bool,
    #[serde(default)]
    pub provider: Option<String>,
}

/// Phản hồi của `/jobs/{id}`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct JobStatus {
    pub job_id: String,
    pub status: String,
    #[serde(default)]
    pub asset_id: Option<String>,
    #[serde(default)]
    pub error_message: Option<String>,
}

/// Loại asset để đọc metadata: `/image/{id}?meta=true` hoặc `/audio/{id}?meta=true`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AssetKind {
    Image,
    Audio,
}

impl AssetKind {
    fn segment(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Audio => "audio",
        }
    }
}

/// Metadata asset: chỉ trường đường dẫn tương đối mà `imeji_v2._asset_paths` dùng.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct AssetMeta {
    #[serde(default)]
    pub file_relpath: String,
}

pub struct ImejiV2Client {
    base_url: String,
    client: reqwest::Client,
    retry_backoff: Vec<Duration>,
    get_timeout: Option<Duration>,
}

impl ImejiV2Client {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
            retry_backoff: GET_RETRY_BACKOFF.to_vec(),
            get_timeout: None,
        }
    }

    /// Ghi đè khoảng chờ thử lại GET (test dùng khoảng ngắn).
    pub fn with_retry_backoff(mut self, backoff: Vec<Duration>) -> Self {
        self.retry_backoff = backoff;
        self
    }

    /// Ghi đè timeout của mọi GET (test timeout không phải chờ).
    pub fn with_get_timeout(mut self, timeout: Duration) -> Self {
        self.get_timeout = Some(timeout);
        self
    }

    /// POST `/image/generate`. Không thử lại (xem đầu file).
    pub async fn generate_image(
        &self,
        req: &ImageGenerateRequest,
    ) -> Result<GenerateResponse, ClientError> {
        req.validate()
            .map_err(|reason| ClientError::InvalidRequest {
                endpoint: IMAGE_GENERATE_PATH.to_string(),
                reason,
            })?;
        let timeout = Duration::from_secs_f64(req.wait_timeout_sec + 15.0);
        self.post_json(IMAGE_GENERATE_PATH, req, timeout).await
    }

    /// POST `/audio/sfx`. Không thử lại (xem đầu file).
    pub async fn generate_sfx(
        &self,
        req: &AudioSfxRequest,
    ) -> Result<GenerateResponse, ClientError> {
        req.validate()
            .map_err(|reason| ClientError::InvalidRequest {
                endpoint: AUDIO_SFX_PATH.to_string(),
                reason,
            })?;
        let timeout = Duration::from_secs_f64(req.wait_timeout_sec + 15.0);
        self.post_json(AUDIO_SFX_PATH, req, timeout).await
    }

    /// GET `/health`, có thử lại lỗi tạm thời.
    pub async fn health(&self) -> Result<ImejiHealth, ClientError> {
        self.get_json(HEALTH_PATH, Duration::from_secs(5)).await
    }

    /// GET `/jobs/{id}`, có thử lại lỗi tạm thời.
    pub async fn get_job(&self, job_id: &str) -> Result<JobStatus, ClientError> {
        self.get_json(
            &format!("{JOB_PATH_PREFIX}{job_id}"),
            Duration::from_secs(10),
        )
        .await
    }

    /// GET `/{image|audio}/{id}?meta=true`, có thử lại lỗi tạm thời.
    pub async fn asset_meta(
        &self,
        kind: AssetKind,
        asset_id: &str,
    ) -> Result<AssetMeta, ClientError> {
        let path = format!("/{}/{asset_id}?meta=true", kind.segment());
        self.get_json(&path, Duration::from_secs(10)).await
    }

    /// POST `/system/unload`: nhả model khỏi VRAM. Không thử lại.
    pub async fn unload(&self) -> Result<serde_json::Value, ClientError> {
        self.post_json(
            SYSTEM_UNLOAD_PATH,
            &serde_json::json!({}),
            Duration::from_secs(15),
        )
        .await
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        timeout: Duration,
    ) -> Result<T, ClientError> {
        let endpoint = format!("{}{}", self.base_url, path);
        let timeout = self.get_timeout.unwrap_or(timeout);
        let resp = get_with_retry(&self.client, &endpoint, timeout, &self.retry_backoff).await?;
        decode(endpoint, resp).await
    }

    async fn post_json<B: Serialize, T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
        timeout: Duration,
    ) -> Result<T, ClientError> {
        let endpoint = format!("{}{}", self.base_url, path);
        let resp = self
            .client
            .post(&endpoint)
            .timeout(timeout)
            .json(body)
            .send()
            .await
            .map_err(|source| ClientError::Http {
                endpoint: endpoint.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; endpoint còn dùng ở nhánh Status/InvalidResponse
                source,
            })?;
        decode(endpoint, resp).await
    }
}

fn validate_prompt(prompt: &str, max_chars: usize) -> Result<(), String> {
    let n = prompt.chars().count();
    if n == 0 || n > max_chars {
        return Err(format!("prompt dài {n} ký tự, cần 1–{max_chars}"));
    }
    Ok(())
}

fn validate_size(name: &str, value: Option<u32>) -> Result<(), String> {
    match value {
        Some(v) if !(64..=1024).contains(&v) => Err(format!("{name} {v} ngoài khoảng 64–1024")),
        _ => Ok(()),
    }
}

fn validate_wait(wait_timeout_sec: f64) -> Result<(), String> {
    if !(1.0..=300.0).contains(&wait_timeout_sec) {
        return Err(format!(
            "wait_timeout_sec {wait_timeout_sec} ngoài khoảng 1–300"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCHEMAS: &str = include_str!("../../../services/imeji/imeji/v2/api/schemas.py");

    /// Tên trường của một lớp Pydantic trong `schemas.py` (dòng `    tên: kiểu = ...` trực tiếp dưới lớp).
    fn class_fields(src: &str, class: &str) -> Vec<String> {
        let header = format!("class {class}(");
        let mut inside = false;
        let mut out = Vec::new();
        for line in src.lines() {
            if line.starts_with("class ") {
                inside = line.starts_with(&header);
                continue;
            }
            if inside && line.starts_with("    ") && !line.starts_with("     ") {
                if let Some((name, _)) = line.trim_start().split_once(':') {
                    if !name.is_empty()
                        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                    {
                        out.push(name.to_string());
                    }
                }
            }
        }
        out
    }

    fn keys_of<T: Serialize>(value: &T) -> Vec<String> {
        let v = serde_json::to_value(value).expect("serialize");
        let mut keys: Vec<String> = v.as_object().expect("object").keys().cloned().collect();
        keys.sort();
        keys
    }

    #[test]
    fn image_request_fields_match_server_schema() {
        let server = class_fields(SCHEMAS, "ImageGenerateRequest");
        assert!(
            server.len() >= 20,
            "phân tích schemas.py bị thiếu trường: {server:?}"
        );
        // Đủ mọi trường tùy chọn để lộ hết khóa JSON Rust có thể gửi.
        let full = ImageGenerateRequest {
            width: Some(512),
            height: Some(512),
            transparent_bg: Some(true),
            bg_mode: Some("none".into()),
            ..ImageGenerateRequest::new("p")
        };
        for key in keys_of(&full) {
            assert!(
                server.contains(&key),
                "Rust gửi '{key}' nhưng server không có trường này"
            );
        }
        assert!(server.contains(&"prompt".to_string()));
    }

    #[test]
    fn sfx_request_fields_match_server_schema() {
        let server = class_fields(SCHEMAS, "AudioSFXRequest");
        assert!(
            server.len() >= 10,
            "phân tích schemas.py bị thiếu trường: {server:?}"
        );
        let full = AudioSfxRequest {
            style_preset: Some("x".into()),
            duration_sec: Some(1.5),
            ..AudioSfxRequest::new("p")
        };
        for key in keys_of(&full) {
            assert!(
                server.contains(&key),
                "Rust gửi '{key}' nhưng server không có trường này"
            );
        }
    }

    #[test]
    fn defaults_match_python_client() {
        let img = ImageGenerateRequest::new("p");
        assert_eq!(img.seed, 42);
        assert_eq!(img.style_preset.as_deref(), Some("ui_flat"));
        assert!(img.use_cache && img.semantic_reuse && img.wait);
        assert_eq!(img.wait_timeout_sec, 120.0);
        let sfx = AudioSfxRequest::new("p");
        assert_eq!(sfx.category, "game_fx");
        assert_eq!(sfx.wait_timeout_sec, 90.0);
    }

    #[test]
    fn validate_rejects_what_server_would_reject() {
        assert!(ImageGenerateRequest::new("").validate().is_err());
        assert!(ImageGenerateRequest::new("x".repeat(2001))
            .validate()
            .is_err());
        assert!(ImageGenerateRequest::new("x".repeat(2000))
            .validate()
            .is_ok());
        let small = ImageGenerateRequest {
            width: Some(32),
            ..ImageGenerateRequest::new("p")
        };
        assert!(small.validate().is_err());
        let slow = ImageGenerateRequest {
            wait_timeout_sec: 301.0,
            ..ImageGenerateRequest::new("p")
        };
        assert!(slow.validate().is_err());
        let long_sfx = AudioSfxRequest {
            duration_sec: Some(91.0),
            ..AudioSfxRequest::new("p")
        };
        assert!(long_sfx.validate().is_err());
    }

    #[test]
    fn optional_fields_are_not_sent_when_unset() {
        let v = serde_json::to_value(ImageGenerateRequest::new("p")).expect("json");
        assert!(
            v.get("width").is_none(),
            "width không đặt thì không được gửi"
        );
        assert!(v.get("bg_mode").is_none());
    }
}
