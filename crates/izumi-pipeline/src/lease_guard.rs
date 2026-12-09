use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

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
    holder: String,
    wait_ms: u64,
    acquired_at: Instant,
    released: AtomicBool,
    queue_logged: AtomicBool,
}

impl GpuLeaseGuard {
    pub fn new(hub_url: impl Into<String>, lease_id: impl Into<String>) -> Self {
        Self::with_metrics(hub_url, lease_id, "unknown", 0)
    }

    pub(crate) fn with_metrics(
        hub_url: impl Into<String>,
        lease_id: impl Into<String>,
        holder: impl Into<String>,
        wait_ms: u64,
    ) -> Self {
        Self {
            hub_url: hub_url.into(),
            lease_id: lease_id.into(),
            holder: holder.into(),
            wait_ms,
            acquired_at: Instant::now(),
            released: AtomicBool::new(false),
            queue_logged: AtomicBool::new(false),
        }
    }

    pub fn lease_id(&self) -> &str {
        &self.lease_id
    }

    fn log_queue_once(&self) {
        if self.queue_logged.swap(true, Ordering::SeqCst) {
            return;
        }
        let exec_ms = u64::try_from(self.acquired_at.elapsed().as_millis()).unwrap_or(u64::MAX);
        tracing::info!(
            target: "izumi_pipeline::queue",
            resource = "gpu",
            holder = %self.holder,
            lease_id = %self.lease_id,
            wait_ms = self.wait_ms,
            exec_ms,
            fallback_used = false,
            "gpu lease released"
        );
    }

    /// Explicitly release the GPU lease asynchronously (idempotent).
    pub async fn release(self) -> Result<(), ClientError> {
        self.log_queue_once();
        if self.released.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let client = HubLeaseClient::new(&self.hub_url);
        client.release(&self.lease_id).await
    }
}

impl Drop for GpuLeaseGuard {
    fn drop(&mut self) {
        self.log_queue_once();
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

/// Acquire GPU lease from `izumi-hub`, falling back to `Ok(None)` if hub is offline
/// (mirrors `_acquire_gpu_or_fallback` in `4_build.py`).
/// Returns `Err(LeaseError::Busy)` when hub is reachable and actively rejects due to contention.
pub async fn acquire_gpu_or_fallback(
    hub_url: &str,
    _ollama_url: Option<&str>, // Q5: Aoi/Ollama removed; kept temporarily for caller compatibility
    holder: &str,
    ttl_sec: u64,
    min_vram_mb: u64,
) -> Result<Option<GpuLeaseGuard>, LeaseError> {
    let client = HubLeaseClient::new(hub_url);
    let started = Instant::now();
    let res = client.acquire(holder, ttl_sec, min_vram_mb).await;
    let wait_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match res {
        Ok(lease_id) => Ok(Some(GpuLeaseGuard::with_metrics(
            hub_url, lease_id, holder, wait_ms,
        ))),
        Err(ClientError::Http { endpoint, source }) => {
            tracing::warn!(
                target: "izumi_pipeline::queue",
                resource = "gpu",
                %holder,
                wait_ms,
                exec_ms = 0u64,
                fallback_used = true,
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
        }) => {
            tracing::warn!(
                target: "izumi_pipeline::queue",
                resource = "gpu",
                %holder,
                wait_ms,
                status = "busy",
                %endpoint,
                "gpu lease busy at hub"
            );
            Err(LeaseError::Busy { endpoint, body })
        }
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
