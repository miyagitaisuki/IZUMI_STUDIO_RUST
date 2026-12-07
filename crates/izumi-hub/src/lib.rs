pub mod capacity;
pub mod commands;
pub mod contracts;
pub mod doctor;
pub mod error;
pub mod gpu;
pub mod health;
pub mod lessons;
pub mod logpump;
pub mod machine;
pub mod mcp_gateway;
pub mod pipeline;
pub mod registry;
pub mod repos;
pub mod routes;
pub mod server;
pub mod shadow;
pub mod state;
pub mod supervisor;

use std::io::ErrorKind;
use std::net::SocketAddr;
use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;
use tokio::net::TcpListener;

use crate::error::HubError;
use crate::gpu::NvidiaSmiProbe;
use crate::state::{HubState, SystemClock};

#[derive(Debug, Clone)]
pub struct HubConfig {
    pub port: u16,
}

impl Default for HubConfig {
    fn default() -> Self {
        Self { port: 8700 }
    }
}

pub fn build_router(state: Arc<HubState>) -> Router {
    Router::new()
        .route("/health", get(routes::health))
        .route("/status", get(routes::status))
        .route("/gpu/acquire", post(routes::gpu_acquire))
        .route("/gpu/heartbeat", post(routes::gpu_heartbeat))
        .route("/gpu/release", post(routes::gpu_release))
        .with_state(state)
}

pub async fn run_server(config: HubConfig) -> Result<(), HubError> {
    let addr = SocketAddr::from(([127, 0, 0, 1], config.port));
    let listener = TcpListener::bind(addr).await.map_err(|err| {
        if err.kind() == ErrorKind::AddrInUse {
            HubError::PortInUse { port: config.port }
        } else {
            HubError::Io(err)
        }
    })?;

    let state = Arc::new(HubState::new(
        Arc::new(SystemClock),
        Arc::new(NvidiaSmiProbe::default()),
    ));
    let app = build_router(state);

    tracing::info!(%addr, "Izumi Hub listening");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    tracing::info!("Izumi Hub shut down cleanly");
    Ok(())
}

async fn shutdown_signal() {
    if let Err(err) = tokio::signal::ctrl_c().await {
        tracing::error!(error = %err, "Failed to install Ctrl+C handler");
    }
}
