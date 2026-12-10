use std::time::Duration;

use serde_json::{json, Value};
use thiserror::Error;

use crate::telemetry::redact_text;

#[derive(Debug, Clone)]
pub struct PipelineConfig {
    pub hub_url: String,
    pub aivis_url: String,
    pub imeji_v2_url: String,
    pub remotion_dir: Option<String>,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            hub_url: "http://127.0.0.1:8700".to_string(),
            aivis_url: "http://127.0.0.1:10101".to_string(),
            imeji_v2_url: "http://127.0.0.1:8002".to_string(),
            remotion_dir: None,
        }
    }
}

#[derive(Debug, Error)]
pub enum ClientError {
    #[error("HTTP error calling {endpoint}: {source}")]
    Http {
        endpoint: String,
        #[source]
        source: reqwest::Error,
    },

    #[error("service at {endpoint} returned status {status}: {body}")]
    Status {
        endpoint: String,
        status: u16,
        body: String,
    },

    #[error("missing expected field '{0}' in response")]
    MissingField(&'static str),

    #[error("invalid response from {endpoint}: {reason}")]
    InvalidResponse { endpoint: String, reason: String },

    /// Yêu cầu sai luật phía server, bị chặn trước khi gửi đi.
    #[error("invalid request for {endpoint}: {reason}")]
    InvalidRequest { endpoint: String, reason: String },
}

/// Khoảng chờ trước mỗi lần thử lại GET: 2 lần retry, tổng tối đa 3 lần gọi (1 đầu + 2 retry).
pub const GET_RETRY_BACKOFF: [Duration; 2] = [Duration::from_millis(500), Duration::from_secs(1)];

/// Lỗi tạm thời ở tầng HTTP: chỉ 502/503/504 mới đáng thử lại. 4xx là lỗi của yêu cầu, thử lại vô ích.
pub(crate) fn is_transient_status(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 502..=504)
}

/// GET có thử lại lỗi tạm thời (kết nối lỗi, timeout, 502/503/504).
/// Chỉ dùng cho GET: lệnh POST ra lệnh cho GPU (bật lò vẽ, lò đọc), thử lại có thể chạy trùng và tốn GPU.
pub(crate) async fn get_with_retry(
    client: &reqwest::Client,
    url: &str,
    timeout: Duration,
    backoff: &[Duration],
) -> Result<reqwest::Response, ClientError> {
    let mut retries = 0usize;
    loop {
        let retry_reason = match client.get(url).timeout(timeout).send().await {
            Ok(resp) if is_transient_status(resp.status()) => {
                if retries == backoff.len() {
                    return Ok(resp); // hết lượt thử: để decode báo lỗi Status kèm thân lỗi
                }
                Some(format!("HTTP {}", resp.status().as_u16()))
            }
            Ok(resp) => return Ok(resp),
            Err(source) if source.is_connect() || source.is_timeout() => {
                if retries == backoff.len() {
                    return Err(ClientError::Http {
                        endpoint: url.to_string(),
                        source,
                    });
                }
                Some(source.to_string())
            }
            Err(source) => {
                return Err(ClientError::Http {
                    endpoint: url.to_string(),
                    source,
                })
            }
        };
        if let Some(reason) = retry_reason {
            let wait = backoff[retries];
            tracing::warn!(
                target: "izumi_pipeline::retry",
                stage = "http_get",
                target_url = %redact_text(url, 180),
                retry_count = retries + 1,
                error = %redact_text(&reason, 240),
                recovery = format!("backoff_{}ms", wait.as_millis()),
                "retrying transient HTTP GET"
            );
            tokio::time::sleep(wait).await;
            retries += 1;
        }
    }
}

/// The `pid` lets the hub free the lease if this process dies while holding it.
fn acquire_payload(holder: &str, ttl_sec: u64, min_vram_mb: u64) -> Value {
    json!({
        "holder": holder,
        "ttl_sec": ttl_sec,
        "min_vram_mb": min_vram_mb,
        "evict_aoi": true,
        "pid": std::process::id(),
    })
}

pub struct HubLeaseClient {
    base_url: String,
    client: reqwest::Client,
}

impl HubLeaseClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
        }
    }

    pub async fn acquire(
        &self,
        holder: &str,
        ttl_sec: u64,
        min_vram_mb: u64,
    ) -> Result<String, ClientError> {
        let endpoint = format!("{}/gpu/acquire", self.base_url);
        let payload = acquire_payload(holder, ttl_sec, min_vram_mb);
        let resp = self
            .client
            .post(&endpoint)
            .header("X-Izumi", "1")
            .timeout(Duration::from_secs(12))
            .json(&payload)
            .send()
            .await
            .map_err(|source| ClientError::Http {
                endpoint: endpoint.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; endpoint còn dùng ở nhánh Status phía sau
                source,
            })?;

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(ClientError::Status {
                endpoint,
                status: status.as_u16(),
                body,
            });
        }
        let parsed: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
        parsed
            .get("lease_id")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .ok_or(ClientError::MissingField("lease_id"))
    }

    pub async fn release(&self, lease_id: &str) -> Result<(), ClientError> {
        let endpoint = format!("{}/gpu/release", self.base_url);
        let payload = json!({ "lease_id": lease_id, "force": false });
        let resp = self
            .client
            .post(&endpoint)
            .header("X-Izumi", "1")
            .timeout(Duration::from_secs(3))
            .json(&payload)
            .send()
            .await
            .map_err(|source| ClientError::Http {
                endpoint: endpoint.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; endpoint còn dùng ở nhánh Status phía sau
                source,
            })?;
        let status = resp.status();
        if !status.is_success() {
            let body = resp.text().await.unwrap_or_default();
            return Err(ClientError::Status {
                endpoint,
                status: status.as_u16(),
                body,
            });
        }
        Ok(())
    }
}

pub struct AivisClient {
    base_url: String,
    client: reqwest::Client,
}

impl AivisClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
        }
    }

    pub async fn synthesize_wav(
        &self,
        text: &str,
        speaker_id: u32,
        speed_scale: f64,
    ) -> Result<Vec<u8>, ClientError> {
        let query_url = format!("{}/audio_query", self.base_url);
        let q_resp = self
            .client
            .post(&query_url)
            .timeout(Duration::from_secs(10))
            .query(&[("text", text), ("speaker", &speaker_id.to_string())])
            .send()
            .await
            .map_err(|source| ClientError::Http {
                endpoint: query_url.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; query_url còn dùng ở nhánh Status phía sau
                source,
            })?;
        let q_status = q_resp.status();
        let q_body = q_resp.text().await.unwrap_or_default();
        if !q_status.is_success() {
            return Err(ClientError::Status {
                endpoint: query_url,
                status: q_status.as_u16(),
                body: q_body,
            });
        }

        // JSON hỏng phải báo lỗi: nếu thay bằng `{}` thì /synthesis vẫn chạy với query rỗng, lỗi sẽ âm thầm.
        let mut query_json: Value =
            serde_json::from_str(&q_body).map_err(|err| ClientError::InvalidResponse {
                endpoint: query_url.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; query_url còn dùng ở các nhánh sau
                reason: err.to_string(),
            })?;
        if let Some(obj) = query_json.as_object_mut() {
            obj.insert("speedScale".to_string(), json!(speed_scale));
        }

        let synth_url = format!("{}/synthesis", self.base_url);
        let s_resp = self
            .client
            .post(&synth_url)
            .timeout(Duration::from_secs(30))
            .query(&[("speaker", &speaker_id.to_string())])
            .json(&query_json)
            .send()
            .await
            .map_err(|source| ClientError::Http {
                endpoint: synth_url.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; synth_url còn dùng ở nhánh Status phía sau
                source,
            })?;
        let s_status = s_resp.status();
        if !s_status.is_success() {
            let body = s_resp.text().await.unwrap_or_default();
            return Err(ClientError::Status {
                endpoint: synth_url,
                status: s_status.as_u16(),
                body,
            });
        }

        let bytes = s_resp.bytes().await.map_err(|source| ClientError::Http {
            endpoint: synth_url,
            source,
        })?;
        Ok(bytes.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::acquire_payload;

    #[test]
    fn a_lease_request_names_the_calling_process() {
        let payload = acquire_payload("scenes", 60, 0);
        assert_eq!(payload["pid"], std::process::id());
        assert_eq!(payload["holder"], "scenes");
    }
}
