use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use chrono::{DateTime, Duration, Utc};
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::sync::Notify;
use tower::ServiceExt;

use izumi_hub::build_router;
use izumi_hub::gpu::{AoiEvictor, EvictOutcome, VramInfo, VramProbe};
use izumi_hub::state::{Clock, HubState};

struct MockClock {
    now: Mutex<DateTime<Utc>>,
}

impl MockClock {
    fn new(now: DateTime<Utc>) -> Self {
        Self {
            now: Mutex::new(now),
        }
    }

    fn advance_secs(&self, secs: i64) {
        let mut guard = self.now.lock().expect("clock lock");
        *guard += Duration::seconds(secs);
    }
}

impl Clock for MockClock {
    fn now(&self) -> DateTime<Utc> {
        *self.now.lock().expect("clock lock")
    }
}

struct MockVramProbe {
    info: VramInfo,
}

#[async_trait]
impl VramProbe for MockVramProbe {
    async fn probe(&self) -> VramInfo {
        self.info.clone()
    }
}

struct MockEvictor {
    calls: AtomicUsize,
    outcome: EvictOutcome,
    gate: Option<(Arc<Notify>, Arc<Notify>)>,
}

impl MockEvictor {
    fn simple(outcome: EvictOutcome) -> Self {
        Self {
            calls: AtomicUsize::new(0),
            outcome,
            gate: None,
        }
    }

    fn call_count(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl AoiEvictor for MockEvictor {
    async fn evict_all(&self) -> EvictOutcome {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some((entered, release)) = &self.gate {
            entered.notify_one();
            release.notified().await;
        }
        self.outcome.clone()
    }
}

fn mock_vram(free_mb: u64) -> VramInfo {
    VramInfo {
        available: true,
        gpu_name: Some("Mock RTX 5060 Ti".to_string()),
        total_mb: 16384,
        used_mb: 16384_u64.saturating_sub(free_mb),
        free_mb,
    }
}

async fn send_json(
    app: &axum::Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
) -> (StatusCode, Value) {
    let mut builder = Request::builder().method(method).uri(uri);
    let req = if let Some(payload) = body {
        builder = builder.header("content-type", "application/json");
        builder
            .body(Body::from(payload.to_string()))
            .expect("build request")
    } else {
        builder.body(Body::empty()).expect("build request")
    };

    let resp = app.clone().oneshot(req).await.expect("oneshot");
    let status = resp.status();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    let parsed: Value = serde_json::from_slice(&bytes).expect("valid json response");
    (status, parsed)
}

#[tokio::test]
async fn acquire_conflict_heartbeat_and_release_flow() {
    let clock = Arc::new(MockClock::new(Utc::now()));
    let evictor = Arc::new(MockEvictor::simple(EvictOutcome::AlreadyEmpty));
    let state = Arc::new(HubState::new(
        clock,
        Arc::new(MockVramProbe {
            info: mock_vram(12000),
        }),
        evictor,
    ));
    let app = build_router(state);

    let (st, lease) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "imeji_v2", "ttl_sec": 300 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let lease_id = lease["lease_id"].as_str().expect("lease_id").to_string();

    // Conflict for another holder
    let (st, err) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "blender", "ttl_sec": 120 })),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);
    assert_eq!(err["error"], "gpu_busy");

    // Heartbeat with valid id
    let (st, _) = send_json(
        &app,
        "POST",
        "/gpu/heartbeat",
        Some(json!({ "lease_id": lease_id, "extend_sec": 600 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    // Release with wrong id -> 404
    let (st, _) = send_json(
        &app,
        "POST",
        "/gpu/release",
        Some(json!({ "lease_id": uuid::Uuid::new_v4(), "force": false })),
    )
    .await;
    assert_eq!(st, StatusCode::NOT_FOUND);

    // Release with correct id -> 200
    let (st, body) = send_json(
        &app,
        "POST",
        "/gpu/release",
        Some(json!({ "lease_id": lease_id, "force": false })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["released"], true);
}

#[tokio::test]
async fn lease_expires_via_clock_and_validates_inputs() {
    let clock = Arc::new(MockClock::new(Utc::now()));
    let state = Arc::new(HubState::new(
        Arc::clone(&clock) as Arc<dyn Clock>,
        Arc::new(MockVramProbe {
            info: mock_vram(10000),
        }),
        Arc::new(MockEvictor::simple(EvictOutcome::SkippedUnavailable)),
    ));
    let app = build_router(state);

    // Empty holder -> 400
    let (st, err) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "   ", "ttl_sec": 60 })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert_eq!(err["error"], "invalid_holder");

    // Out of range TTL -> 400
    let (st, err) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "imeji_v2", "ttl_sec": 0 })),
    )
    .await;
    assert_eq!(st, StatusCode::BAD_REQUEST);
    assert_eq!(err["error"], "invalid_ttl");

    // Acquire with 60s TTL, then advance clock 61s -> new holder succeeds
    let (st, _) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "imeji_v2", "ttl_sec": 60 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    clock.advance_secs(61);

    let (st, body) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "blender", "ttl_sec": 60 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["holder"], "blender");
}

#[tokio::test]
async fn evict_aoi_runs_even_with_zero_min_vram_and_handles_acquiring_conflict() {
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let evictor = Arc::new(MockEvictor {
        calls: AtomicUsize::new(0),
        outcome: EvictOutcome::Evicted { models_unloaded: 1 },
        gate: Some((Arc::clone(&entered), Arc::clone(&release))),
    });

    let state = Arc::new(HubState::new(
        Arc::new(MockClock::new(Utc::now())),
        Arc::new(MockVramProbe {
            info: mock_vram(14000),
        }),
        Arc::clone(&evictor) as Arc<dyn AoiEvictor>,
    ));
    let app = build_router(state);

    let app_a = app.clone();
    let task_a = tokio::spawn(async move {
        send_json(
            &app_a,
            "POST",
            "/gpu/acquire",
            Some(json!({ "holder": "imeji_v2", "ttl_sec": 60, "min_vram_mb": 0 })),
        )
        .await
    });

    // Wait until Request A is actively inside evict_all() (Acquiring state)
    entered.notified().await;

    // Request B gets 409 gpu_acquiring immediately without blocking
    let (st_b, err_b) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "blender", "ttl_sec": 60 })),
    )
    .await;
    assert_eq!(st_b, StatusCode::CONFLICT);
    assert_eq!(err_b["error"], "gpu_acquiring");

    // /status stays responsive while Acquiring
    let (st_status, _) = send_json(&app, "GET", "/status", None).await;
    assert_eq!(st_status, StatusCode::OK);

    release.notify_one();
    let (st_a, _) = task_a.await.expect("join task A");
    assert_eq!(st_a, StatusCode::OK);
    assert_eq!(evictor.call_count(), 1);
}

#[tokio::test]
async fn insufficient_vram_returns_503_and_restores_idle() {
    let state = Arc::new(HubState::new(
        Arc::new(MockClock::new(Utc::now())),
        Arc::new(MockVramProbe {
            info: mock_vram(2000),
        }),
        Arc::new(MockEvictor::simple(EvictOutcome::AlreadyEmpty)),
    ));
    let app = build_router(state);

    let (st, err) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "imeji_v2", "ttl_sec": 60, "min_vram_mb": 4000 })),
    )
    .await;
    assert_eq!(st, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(err["error"], "insufficient_vram");

    // Drop-guard must have restored Idle so a smaller request succeeds
    let (st2, _) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "whisper", "ttl_sec": 60, "min_vram_mb": 1000 })),
    )
    .await;
    assert_eq!(st2, StatusCode::OK);
}

#[tokio::test]
async fn health_and_force_release_work() {
    let state = Arc::new(HubState::new(
        Arc::new(MockClock::new(Utc::now())),
        Arc::new(MockVramProbe {
            info: mock_vram(12000),
        }),
        Arc::new(MockEvictor::simple(EvictOutcome::AlreadyEmpty)),
    ));
    let app = build_router(state);

    let (st, health) = send_json(&app, "GET", "/health", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(health["status"], "ok");

    let (st, _) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "imeji_v2", "ttl_sec": 120 })),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, body) = send_json(&app, "POST", "/gpu/release", Some(json!({ "force": true }))).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(body["released"], true);

    let (st, status) = send_json(&app, "GET", "/status", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(status["gpu_lease"].is_null());
}

#[tokio::test]
async fn force_release_during_acquiring_preempts_stale_commit() {
    let entered = Arc::new(Notify::new());
    let release = Arc::new(Notify::new());
    let evictor = Arc::new(MockEvictor {
        calls: AtomicUsize::new(0),
        outcome: EvictOutcome::Evicted { models_unloaded: 1 },
        gate: Some((Arc::clone(&entered), Arc::clone(&release))),
    });
    let state = Arc::new(HubState::new(
        Arc::new(MockClock::new(Utc::now())),
        Arc::new(MockVramProbe {
            info: mock_vram(14000),
        }),
        evictor,
    ));
    let app = build_router(state);

    let app_a = app.clone();
    let task_a = tokio::spawn(async move {
        send_json(
            &app_a,
            "POST",
            "/gpu/acquire",
            Some(json!({ "holder": "imeji_v2", "ttl_sec": 60 })),
        )
        .await
    });

    entered.notified().await;

    // Force-release while Request A is still evicting
    let (st_force, _) =
        send_json(&app, "POST", "/gpu/release", Some(json!({ "force": true }))).await;
    assert_eq!(st_force, StatusCode::OK);

    // Request B acquires GPU without evicting (holder = Aoi)
    let (st_b, body_b) = send_json(
        &app,
        "POST",
        "/gpu/acquire",
        Some(json!({ "holder": "Aoi", "ttl_sec": 60 })),
    )
    .await;
    assert_eq!(st_b, StatusCode::OK);
    assert_eq!(body_b["holder"], "Aoi");

    // Now Request A finishes evict_all() and attempts to commit -> must be preempted (409)
    release.notify_one();
    let (st_a, err_a) = task_a.await.expect("join task A");
    assert_eq!(st_a, StatusCode::CONFLICT);
    assert_eq!(err_a["error"], "lease_preempted");

    // Verify Aoi still holds the GPU lease untouched
    let (st_status, status) = send_json(&app, "GET", "/status", None).await;
    assert_eq!(st_status, StatusCode::OK);
    assert_eq!(status["gpu_lease"]["holder"], "Aoi");
}
