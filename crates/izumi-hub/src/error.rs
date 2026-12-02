use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;
use thiserror::Error;

pub const MIN_TTL_SEC: u64 = 10;
pub const MAX_TTL_SEC: u64 = 3600;

#[derive(Debug, Error)]
pub enum HubError {
    #[error("holder must not be empty")]
    InvalidHolder,

    #[error("ttl_sec must be between {MIN_TTL_SEC} and {MAX_TTL_SEC}")]
    InvalidTtl,

    #[error("gpu is currently held by {holder}")]
    GpuBusy { holder: String, expires_in_sec: i64 },

    #[error("gpu lease is currently being acquired by {holder}")]
    GpuAcquiring { holder: String },

    #[error("gpu acquire attempt was preempted by a force release")]
    LeasePreempted,

    #[error("insufficient VRAM: required {required_mb} MB, free {free_mb} MB")]
    InsufficientVram { required_mb: u64, free_mb: u64 },

    #[error("lease not found or already expired")]
    LeaseNotFound,

    #[error("Port {port} is already in use")]
    PortInUse { port: u16 },

    #[error("server I/O error: {0}")]
    Io(#[from] std::io::Error),
}

impl IntoResponse for HubError {
    fn into_response(self) -> Response {
        let (status, body) = match self {
            Self::InvalidHolder => (
                StatusCode::BAD_REQUEST,
                json!({ "error": "invalid_holder" }),
            ),
            Self::InvalidTtl => (
                StatusCode::BAD_REQUEST,
                json!({
                    "error": "invalid_ttl",
                    "min": MIN_TTL_SEC,
                    "max": MAX_TTL_SEC
                }),
            ),
            Self::GpuBusy {
                holder,
                expires_in_sec,
            } => (
                StatusCode::CONFLICT,
                json!({
                    "error": "gpu_busy",
                    "holder": holder,
                    "expires_in_sec": expires_in_sec
                }),
            ),
            Self::GpuAcquiring { holder } => (
                StatusCode::CONFLICT,
                json!({
                    "error": "gpu_acquiring",
                    "holder": holder
                }),
            ),
            Self::LeasePreempted => (StatusCode::CONFLICT, json!({ "error": "lease_preempted" })),
            Self::InsufficientVram {
                required_mb,
                free_mb,
            } => (
                StatusCode::SERVICE_UNAVAILABLE,
                json!({
                    "error": "insufficient_vram",
                    "required_mb": required_mb,
                    "free_mb": free_mb
                }),
            ),
            Self::LeaseNotFound => (StatusCode::NOT_FOUND, json!({ "error": "lease_not_found" })),
            Self::PortInUse { port } => (
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({ "error": "port_in_use", "port": port }),
            ),
            Self::Io(err) => (
                StatusCode::INTERNAL_SERVER_ERROR,
                json!({ "error": "internal_io", "detail": err.to_string() }),
            ),
        };

        (status, Json(body)).into_response()
    }
}
