//! Test client dịch vụ với server HTTP giả trong tiến trình (Chặng 3 · Mục 3.5, Chặng 1 · Mục 1.3).
//!
//! Không cần AivisSpeech, Hub hay GPU: mỗi test dựng một server `axum` trên `127.0.0.1:0`
//! và ghi lại những yêu cầu client đã gửi.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use izumi_pipeline::clients::{AivisClient, ClientError};
use izumi_pipeline::lease_guard::GpuLeaseGuard;
use serde_json::Value;
use tokio::net::TcpListener;

#[derive(Default)]
struct Seen {
    /// (endpoint, tham số query `speaker`)
    calls: Vec<(String, Option<String>)>,
    /// body JSON gửi tới /synthesis
    synthesis_body: Option<Value>,
    /// lease_id gửi tới /gpu/release
    released: Vec<String>,
}

type Shared = Arc<Mutex<Seen>>;

#[derive(Clone)]
struct AivisMock {
    seen: Shared,
    audio_query_status: StatusCode,
    audio_query_body: &'static str,
    synthesis_status: StatusCode,
}

async fn spawn(router: Router) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind 127.0.0.1:0");
    let addr = listener.local_addr().expect("local addr");
    tokio::spawn(async move {
        let _ = axum::serve(listener, router).await;
    });
    addr
}

async fn audio_query(
    State(m): State<AivisMock>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> (StatusCode, String) {
    if let Ok(mut s) = m.seen.lock() {
        s.calls
            .push(("audio_query".into(), q.get("speaker").cloned()));
    }
    (m.audio_query_status, m.audio_query_body.to_string())
}

async fn synthesis(
    State(m): State<AivisMock>,
    Query(q): Query<std::collections::HashMap<String, String>>,
    Json(body): Json<Value>,
) -> (StatusCode, Vec<u8>) {
    if let Ok(mut s) = m.seen.lock() {
        s.calls
            .push(("synthesis".into(), q.get("speaker").cloned()));
        s.synthesis_body = Some(body);
    }
    if m.synthesis_status.is_success() {
        (m.synthesis_status, b"RIFF-fake-wav".to_vec())
    } else {
        (m.synthesis_status, b"synthesis down".to_vec())
    }
}

fn aivis_router(mock: AivisMock) -> Router {
    Router::new()
        .route("/audio_query", post(audio_query))
        .route("/synthesis", post(synthesis))
        .with_state(mock)
}

fn new_mock(
    audio_query_status: StatusCode,
    audio_query_body: &'static str,
    synthesis_status: StatusCode,
) -> (AivisMock, Shared) {
    let seen: Shared = Arc::new(Mutex::new(Seen::default()));
    let mock = AivisMock {
        seen: Arc::clone(&seen), // CLONE_REASON: test; mock và bên kiểm tra cùng giữ trạng thái
        audio_query_status,
        audio_query_body,
        synthesis_status,
    };
    (mock, seen)
}

#[tokio::test]
async fn aivis_success_sends_speaker_and_speed_and_returns_wav() {
    let (mock, seen) = new_mock(
        StatusCode::OK,
        r#"{"speedScale":1.0,"accent":"x"}"#,
        StatusCode::OK,
    );
    let addr = spawn(aivis_router(mock)).await;
    let client = AivisClient::new(format!("http://{addr}"));

    let wav = client
        .synthesize_wav("こんにちは", 3, 1.2)
        .await
        .expect("ok");
    assert_eq!(wav, b"RIFF-fake-wav");

    let s = seen.lock().expect("lock");
    assert_eq!(
        s.calls,
        vec![
            ("audio_query".to_string(), Some("3".to_string())),
            ("synthesis".to_string(), Some("3".to_string())),
        ]
    );
    let body = s.synthesis_body.as_ref().expect("synthesis body");
    assert_eq!(
        body["accent"], "x",
        "query từ audio_query phải được giữ nguyên"
    );
    assert_eq!(
        body["speedScale"], 1.2,
        "speed phải ghi đè speedScale của audio_query"
    );
}

#[tokio::test]
async fn aivis_audio_query_error_is_reported_with_its_endpoint() {
    let (mock, seen) = new_mock(StatusCode::INTERNAL_SERVER_ERROR, "boom", StatusCode::OK);
    let addr = spawn(aivis_router(mock)).await;
    let client = AivisClient::new(format!("http://{addr}"));

    match client.synthesize_wav("x", 1, 1.0).await {
        Err(ClientError::Status {
            endpoint, status, ..
        }) => {
            assert!(endpoint.ends_with("/audio_query"), "endpoint: {endpoint}");
            assert_eq!(status, 500);
        }
        other => panic!("kỳ vọng Status từ audio_query, được {other:?}"),
    }
    // Lỗi ở bước 1 thì không được gọi /synthesis.
    assert!(seen
        .lock()
        .expect("lock")
        .calls
        .iter()
        .all(|(e, _)| e == "audio_query"));
}

#[tokio::test]
async fn aivis_synthesis_error_is_reported_with_its_endpoint() {
    let (mock, _seen) = new_mock(
        StatusCode::OK,
        r#"{"speedScale":1.0}"#,
        StatusCode::SERVICE_UNAVAILABLE,
    );
    let addr = spawn(aivis_router(mock)).await;
    let client = AivisClient::new(format!("http://{addr}"));

    match client.synthesize_wav("x", 1, 1.0).await {
        Err(ClientError::Status {
            endpoint,
            status,
            body,
        }) => {
            assert!(endpoint.ends_with("/synthesis"), "endpoint: {endpoint}");
            assert_eq!(status, 503);
            assert_eq!(body, "synthesis down");
        }
        other => panic!("kỳ vọng Status từ synthesis, được {other:?}"),
    }
}

#[tokio::test]
async fn aivis_invalid_audio_query_json_is_an_error_not_silently_empty() {
    // Trước khi sửa: JSON hỏng bị thay bằng `{}` rồi vẫn gửi /synthesis, tạo lỗi âm thầm.
    let (mock, seen) = new_mock(StatusCode::OK, "không phải json", StatusCode::OK);
    let addr = spawn(aivis_router(mock)).await;
    let client = AivisClient::new(format!("http://{addr}"));

    let result = client.synthesize_wav("x", 1, 1.0).await;
    assert!(
        matches!(result, Err(ClientError::InvalidResponse { .. })),
        "kỳ vọng InvalidResponse, được {result:?}"
    );
    assert!(
        seen.lock().expect("lock").synthesis_body.is_none(),
        "không được gọi /synthesis"
    );
}

#[tokio::test]
async fn aivis_unreachable_service_is_http_error() {
    // Cổng 1 không có dịch vụ nào lắng nghe.
    let client = AivisClient::new("http://127.0.0.1:1");
    let result = client.synthesize_wav("x", 1, 1.0).await;
    assert!(
        matches!(result, Err(ClientError::Http { .. })),
        "được {result:?}"
    );
}

// ---- Vòng đời GPU lease (Chặng 1 · Mục 1.3) ----

#[derive(Clone)]
struct HubMock {
    seen: Shared,
}

async fn gpu_release(State(h): State<HubMock>, Json(body): Json<Value>) -> StatusCode {
    if let Ok(mut s) = h.seen.lock() {
        if let Some(id) = body.get("lease_id").and_then(Value::as_str) {
            s.released.push(id.to_string());
        }
    }
    StatusCode::OK
}

async fn spawn_hub() -> (String, Shared) {
    let seen: Shared = Arc::new(Mutex::new(Seen::default()));
    let router = Router::new()
        .route("/gpu/release", post(gpu_release))
        .with_state(HubMock {
            seen: Arc::clone(&seen),
        }); // CLONE_REASON: test; hub mock và bên kiểm tra cùng giữ trạng thái
    let addr = spawn(router).await;
    (format!("http://{addr}"), seen)
}

async fn wait_until_released(seen: &Shared, expected: usize) -> bool {
    for _ in 0..100 {
        if seen.lock().map(|s| s.released.len()).unwrap_or(0) >= expected {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    false
}

#[tokio::test]
async fn lease_guard_drop_releases_lease_on_hub() {
    let (hub_url, seen) = spawn_hub().await;
    {
        let _guard = GpuLeaseGuard::new(hub_url, "lease-drop");
        // Thoát khối không gọi release() tường minh: đường Drop phải tự giải phóng.
    }
    assert!(
        wait_until_released(&seen, 1).await,
        "Drop phải gửi /gpu/release"
    );
    assert_eq!(
        seen.lock().expect("lock").released,
        vec!["lease-drop".to_string()]
    );
}

#[tokio::test]
async fn lease_guard_explicit_release_is_sent_once_then_drop_is_silent() {
    let (hub_url, seen) = spawn_hub().await;
    let guard = GpuLeaseGuard::new(hub_url, "lease-once");
    guard.release().await.expect("release ok");
    // Guard đã tiêu thụ bởi release(); Drop không được gửi thêm lần nữa.
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(
        seen.lock().expect("lock").released,
        vec!["lease-once".to_string()]
    );
}
