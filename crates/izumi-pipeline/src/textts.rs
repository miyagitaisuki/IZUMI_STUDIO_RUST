//! Client có kiểu cho các endpoint chỉ đọc của `services/textts` (Chặng 3 · Mục 3.1).
//!
//! Hình dạng dữ liệu theo `services/textts/server.py`:
//! - `GET /api/v1/health` → `{status, default_engine, aivis_connected, aivis_url, cache_dir, version}`
//! - `GET /api/v1/speakers` → `{ok, engine, speakers: [{value, label}]}` (chỉ giọng "ノーマル")
//!
//! Trường thừa trong phản hồi bị bỏ qua (serde mặc định), nên textts thêm trường mới không làm client vỡ.
//! Trường thiếu hoặc sai kiểu thì báo `ClientError::InvalidResponse`, không đoán giá trị.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::clients::ClientError;

/// Phản hồi của `GET /api/v1/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TexttsHealth {
    pub status: String,
    pub default_engine: String,
    pub aivis_connected: bool,
    pub aivis_url: String,
    pub version: String,
}

/// Một giọng đọc: `value` là mã style của AivisSpeech, `label` là tên hiển thị.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceOption {
    pub value: String,
    pub label: String,
}

/// Phản hồi của `GET /api/v1/speakers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TexttsSpeakers {
    pub ok: bool,
    pub engine: String,
    pub speakers: Vec<VoiceOption>,
}

pub struct TexttsClient {
    base_url: String,
    client: reqwest::Client,
}

impl TexttsClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
        }
    }

    pub async fn health(&self) -> Result<TexttsHealth, ClientError> {
        self.get_json("/api/v1/health", Duration::from_secs(10))
            .await
    }

    pub async fn speakers(&self) -> Result<TexttsSpeakers, ClientError> {
        self.get_json("/api/v1/speakers", Duration::from_secs(15))
            .await
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        timeout: Duration,
    ) -> Result<T, ClientError> {
        let endpoint = format!("{}{}", self.base_url, path);
        let resp = self
            .client
            .get(&endpoint)
            .timeout(timeout)
            .send()
            .await
            .map_err(|source| ClientError::Http {
                endpoint: endpoint.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; endpoint còn dùng ở nhánh Status/InvalidResponse
                source,
            })?;
        let status = resp.status();
        let body = resp.text().await.map_err(|source| ClientError::Http {
            endpoint: endpoint.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; endpoint còn dùng ở nhánh parse
            source,
        })?;
        if !status.is_success() {
            return Err(ClientError::Status {
                endpoint,
                status: status.as_u16(),
                body,
            });
        }
        serde_json::from_str::<T>(&body).map_err(|err| ClientError::InvalidResponse {
            endpoint,
            reason: err.to_string(),
        })
    }
}
