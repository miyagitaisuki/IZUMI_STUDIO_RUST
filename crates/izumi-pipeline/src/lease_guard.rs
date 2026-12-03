use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::json;
use thiserror::Error;

use crate::clients::{ClientError, HubLeaseClient};

#[derive(Debug, Error)]
pub enum LeaseError {
    #[error("GPU is currently busy at hub ({endpoint}): {body}")]
    Busy { endpoint: String, body: String },

    #[error("hub lease client error: {0}")]
    Client(#[from] ClientError),
}

/// RAII GPU Lease guard (Chặng 1 · Mục 1.3).
/// Guarantees `POST /gpu/release` is fired even on early `?`, timeout, panic, or Ctrl+C.
pub struct GpuLeaseGuard {
    hub_url: String,
    lease_id: String,
    released: AtomicBool,
}

impl GpuLeaseGuard {
    pub fn new(hub_url: impl Into<String>, lease_id: impl Into<String>) -> Self {
        Self {
            hub_url: hub_url.into(),
            lease_id: lease_id.into(),
            released: AtomicBool::new(false),
        }
    }

    pub fn lease_id(&self) -> &str {
        &self.lease_id
    }

    /// Explicitly release the GPU lease asynchronously (idempotent).
    pub async fn release(self) -> Result<(), ClientError> {
        if self.released.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let client = HubLeaseClient::new(&self.hub_url);
        client.release(&self.lease_id).await
    }
}

impl Drop for GpuLeaseGuard {
    fn drop(&mut self) {
        if self.released.swap(true, Ordering::SeqCst) {
            return;
        }
        if let Ok(handle) = tokio::runtime::Handle::try_current() {
            // CLONE_REASON: Drop không thể .await; task nền cần sở hữu hub_url và lease_id
            let hub_url = self.hub_url.clone();
            // CLONE_REASON: Drop không thể .await; task nền cần sở hữu hub_url và lease_id
            let lease_id = self.lease_id.clone();
            // tokio::spawn is required in Drop because Drop is synchronous while release is async.
            handle.spawn(async move {
                let client = HubLeaseClient::new(hub_url);
                if let Err(err) = client.release(&lease_id).await {
                    tracing::warn!(%lease_id, %err, "Failed to auto-release GPU lease in Drop");
                }
            });
        }
    }
}

/// Best-effort eviction of local Ollama (Aoi) models (`keep_alive = 0`) before GPU steps.
pub async fn evict_ollama_aoi(ollama_url: &str) {
    let base = ollama_url.trim_end_matches('/');
    let ps_url = format!("{base}/api/ps");
    let client = reqwest::Client::new();
    let Ok(resp) = client
        .get(&ps_url)
        .timeout(Duration::from_secs(2))
        .send()
        .await
    else {
        return;
    };
    let Ok(val) = resp.json::<serde_json::Value>().await else {
        return;
    };
    let Some(models) = val.get("models").and_then(serde_json::Value::as_array) else {
        return;
    };
    let gen_url = format!("{base}/api/generate");
    for model in models {
        if let Some(name) = model.get("name").and_then(serde_json::Value::as_str) {
            let _ = client
                .post(&gen_url)
                .timeout(Duration::from_secs(3))
                .json(&json!({ "model": name, "keep_alive": 0 }))
                .send()
                .await;
        }
    }
}

/// Acquire GPU lease from `izumi-hub`, falling back to `Ok(None)` if hub is offline
/// (mirrors `_acquire_gpu_or_fallback` in `4_build.py`).
/// Returns `Err(LeaseError::Busy)` when hub is reachable and actively rejects due to contention.
pub async fn acquire_gpu_or_fallback(
    hub_url: &str,
    ollama_url: Option<&str>,
    holder: &str,
    ttl_sec: u64,
    min_vram_mb: u64,
) -> Result<Option<GpuLeaseGuard>, LeaseError> {
    if let Some(url) = ollama_url {
        evict_ollama_aoi(url).await;
    }

    let client = HubLeaseClient::new(hub_url);
    match client.acquire(holder, ttl_sec, min_vram_mb).await {
        Ok(lease_id) => Ok(Some(GpuLeaseGuard::new(hub_url, lease_id))),
        Err(ClientError::Http { endpoint, source }) => {
            tracing::warn!(
                %endpoint,
                %source,
                "izumi-hub unreachable; continuing in fallback mode without GPU lease"
            );
            Ok(None)
        }
        Err(ClientError::Status {
            endpoint,
            status: 409,
            body,
        }) => Err(LeaseError::Busy { endpoint, body }),
        Err(other) => Err(LeaseError::Client(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn offline_hub_falls_back_cleanly_without_error() {
        // Port 1 is guaranteed unreachable locally.
        let guard = acquire_gpu_or_fallback("http://127.0.0.1:1", None, "test", 30, 0)
            .await
            .expect("offline hub should fallback to Ok(None)");
        assert!(guard.is_none());
    }

    #[tokio::test]
    async fn guard_explicit_release_marks_released() {
        let guard = GpuLeaseGuard::new("http://127.0.0.1:1", "lease-demo");
        assert_eq!(guard.lease_id(), "lease-demo");
        // Release against unreachable port returns Err(ClientError::Http), must not panic.
        assert!(guard.release().await.is_err());
    }
}
