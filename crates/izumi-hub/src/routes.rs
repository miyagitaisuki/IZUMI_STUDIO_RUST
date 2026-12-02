use std::sync::Arc;

use axum::extract::State;
use axum::Json;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::{HubError, MAX_TTL_SEC, MIN_TTL_SEC};
use crate::gpu::VramInfo;
use crate::state::{HubState, LeaseStatusView};

#[derive(Debug, Serialize, Deserialize)]
pub struct HealthResponse {
    pub status: String,
    pub version: String,
    pub uptime_sec: u64,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct StatusResponse {
    pub status: String,
    pub uptime_sec: u64,
    pub gpu_lease: Option<LeaseStatusView>,
    pub vram: VramInfo,
}

#[derive(Debug, Deserialize)]
pub struct AcquireRequest {
    pub holder: String,
    #[serde(default = "default_ttl_sec")]
    pub ttl_sec: u64,
    #[serde(default)]
    pub min_vram_mb: u64,
    pub evict_aoi: Option<bool>,
}

fn default_ttl_sec() -> u64 {
    300
}

#[derive(Debug, Deserialize)]
pub struct HeartbeatRequest {
    pub lease_id: Uuid,
    #[serde(default = "default_ttl_sec")]
    pub extend_sec: u64,
}

#[derive(Debug, Deserialize)]
pub struct ReleaseRequest {
    pub lease_id: Option<Uuid>,
    #[serde(default)]
    pub force: bool,
}

#[derive(Debug, Serialize, Deserialize)]
pub struct ReleaseResponse {
    pub released: bool,
}

pub async fn health(State(state): State<Arc<HubState>>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        uptime_sec: state.uptime_sec(),
    })
}

pub async fn status(State(state): State<Arc<HubState>>) -> Json<StatusResponse> {
    let gpu_lease = state.current_lease_view();
    let vram = state.vram_probe.probe().await;

    Json(StatusResponse {
        status: "ok".to_string(),
        uptime_sec: state.uptime_sec(),
        gpu_lease,
        vram,
    })
}

pub async fn gpu_acquire(
    State(state): State<Arc<HubState>>,
    Json(req): Json<AcquireRequest>,
) -> Result<Json<LeaseStatusView>, HubError> {
    let holder = req.holder.trim();
    if holder.is_empty() {
        return Err(HubError::InvalidHolder);
    }
    if !(MIN_TTL_SEC..=MAX_TTL_SEC).contains(&req.ttl_sec) {
        return Err(HubError::InvalidTtl);
    }

    let acquire_guard = state.begin_acquire(holder)?;
    let is_aoi = holder.eq_ignore_ascii_case("aoi");
    let should_evict = req.evict_aoi.unwrap_or(!is_aoi);

    if should_evict && !is_aoi {
        let outcome = state.evictor.evict_all().await;
        tracing::info!(holder = %holder, ?outcome, "Aoi eviction step completed");
    }

    if req.min_vram_mb > 0 {
        let vram = state.vram_probe.probe().await;
        if vram.available {
            if vram.free_mb < req.min_vram_mb {
                return Err(HubError::InsufficientVram {
                    required_mb: req.min_vram_mb,
                    free_mb: vram.free_mb,
                });
            }
        } else {
            tracing::warn!(
                holder = %holder,
                min_vram_mb = req.min_vram_mb,
                "nvidia-smi unavailable; skipping numeric VRAM check while keeping lease lock"
            );
        }
    }

    let view = acquire_guard.commit(req.ttl_sec)?;
    Ok(Json(view))
}

pub async fn gpu_heartbeat(
    State(state): State<Arc<HubState>>,
    Json(req): Json<HeartbeatRequest>,
) -> Result<Json<LeaseStatusView>, HubError> {
    if !(MIN_TTL_SEC..=MAX_TTL_SEC).contains(&req.extend_sec) {
        return Err(HubError::InvalidTtl);
    }

    let view = state.heartbeat(req.lease_id, req.extend_sec)?;
    Ok(Json(view))
}

pub async fn gpu_release(
    State(state): State<Arc<HubState>>,
    Json(req): Json<ReleaseRequest>,
) -> Result<Json<ReleaseResponse>, HubError> {
    state.release(req.lease_id, req.force)?;
    Ok(Json(ReleaseResponse { released: true }))
}
