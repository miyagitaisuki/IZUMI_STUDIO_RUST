//! Integration tests for Chặng 6.6 Hub shadow parity runner (`shadow.rs`).

use std::time::Duration;

use axum::http::{HeaderMap, StatusCode};
use axum::routing::get;
use axum::{Json, Router};
use izumi_hub::shadow::{run_shadow_check, ShadowConfig};
use serde_json::json;
use tokio::net::TcpListener;

async fn spawn_router(app: Router) -> (String, tokio::task::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://127.0.0.1:{port}"), handle)
}

#[tokio::test]
async fn shadow_reports_zero_drift_when_endpoints_match_ignoring_volatile_fields() {
    let base_app = Router::new()
        .route(
            "/api/health",
            get(|| async { Json(json!({ "ok": true, "version": "0.1.0-py" })) }),
        )
        .route(
            "/api/status",
            get(|| async {
                Json(json!([
                    { "name": "textts", "state": "up", "latency_ms": 12, "pid": 1001 }
                ]))
            }),
        );
    let cand_app = Router::new()
        .route(
            "/api/health",
            get(|| async { Json(json!({ "ok": true, "version": "0.1.0-rs" })) }),
        )
        .route(
            "/api/status",
            get(|| async {
                Json(json!([
                    { "name": "textts", "state": "up", "latency_ms": 3, "pid": 2002 }
                ]))
            }),
        );

    let (base_url, h1) = spawn_router(base_app).await;
    let (cand_url, h2) = spawn_router(cand_app).await;

    let mut cfg = ShadowConfig::new(base_url, cand_url);
    cfg.endpoints = vec!["/api/health".to_string(), "/api/status".to_string()];

    let rep = run_shadow_check(&cfg).await;
    assert!(rep.ok, "expected 0 drift, got: {rep:?}");
    assert_eq!(rep.matched, 2);
    assert_eq!(rep.drifted, 0);

    h1.abort();
    h2.abort();
}

#[tokio::test]
async fn shadow_detects_status_code_and_structural_drift() {
    let base_app = Router::new()
        .route("/api/health", get(|| async { Json(json!({ "ok": true })) }))
        .route(
            "/api/status",
            get(|| async { Json(json!([{ "name": "textts", "state": "up" }])) }),
        );
    let cand_app = Router::new()
        .route(
            "/api/health",
            get(|| async { StatusCode::SERVICE_UNAVAILABLE }),
        )
        .route(
            "/api/status",
            get(|| async { Json(json!([{ "name": "textts", "state": "down" }])) }),
        );

    let (base_url, h1) = spawn_router(base_app).await;
    let (cand_url, h2) = spawn_router(cand_app).await;

    let mut cfg = ShadowConfig::new(base_url, cand_url);
    cfg.endpoints = vec!["/api/health".to_string(), "/api/status".to_string()];

    let rep = run_shadow_check(&cfg).await;
    assert!(!rep.ok);
    assert_eq!(rep.matched, 0);
    assert_eq!(rep.drifted, 2);
    assert!(rep.endpoints[0].diffs[0].contains("HTTP status drift"));
    assert!(rep.endpoints[1].diffs[0].contains("state"));

    h1.abort();
    h2.abort();
}

#[tokio::test]
async fn shadow_reports_unreachable_endpoint_as_drift() {
    let base_app =
        Router::new().route("/api/health", get(|| async { Json(json!({ "ok": true })) }));
    let (base_url, h1) = spawn_router(base_app).await;

    // Bind and immediately drop a listener to guarantee an unused port.
    let dead_port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        l.local_addr().expect("addr").port()
    };
    let mut cfg = ShadowConfig::new(base_url, format!("http://127.0.0.1:{dead_port}"));
    cfg.timeout = Duration::from_secs(2);
    cfg.endpoints = vec!["/api/health".to_string()];

    let rep = run_shadow_check(&cfg).await;
    assert!(!rep.ok);
    assert_eq!(rep.drifted, 1);
    assert!(rep.endpoints[0].diffs[0].contains("shadow unreachable"));

    h1.abort();
}

#[tokio::test]
async fn shadow_forwards_bearer_token_when_configured() {
    let check_auth = |headers: HeaderMap| async move {
        let got = headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if got == "Bearer secret-66" {
            (StatusCode::OK, Json(json!({ "ok": true })))
        } else {
            (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "unauthorized" })),
            )
        }
    };

    let (base_url, h1) = spawn_router(Router::new().route("/api/health", get(check_auth))).await;
    let (cand_url, h2) = spawn_router(Router::new().route("/api/health", get(check_auth))).await;

    let mut cfg = ShadowConfig::new(base_url, cand_url);
    cfg.token = Some("secret-66".to_string());
    cfg.endpoints = vec!["/api/health".to_string()];

    let rep = run_shadow_check(&cfg).await;
    assert!(rep.ok, "expected auth pass, got: {rep:?}");
    assert_eq!(rep.endpoints[0].baseline_status, Some(200));
    assert_eq!(rep.endpoints[0].shadow_status, Some(200));

    h1.abort();
    h2.abort();
}
