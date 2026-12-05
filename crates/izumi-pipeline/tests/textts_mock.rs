//! Test `TexttsClient` với server HTTP giả (Chặng 3 · Mục 3.1, 3.5).
//! Hình dạng phản hồi lấy từ `services/textts/server.py`.

use std::net::SocketAddr;

use axum::http::StatusCode;
use axum::routing::get;
use axum::Router;
use izumi_pipeline::clients::ClientError;
use izumi_pipeline::textts::TexttsClient;
use tokio::net::TcpListener;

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

const HEALTH_OK: &str = r#"{"status":"ok","default_engine":"aivis","aivis_connected":true,
  "aivis_url":"http://127.0.0.1:10101","cache_dir":"/cache","version":"1.3.0","thu_them":1}"#;

#[tokio::test]
async fn health_parses_typed_fields_and_ignores_extra_fields() {
    let router = Router::new().route("/api/v1/health", get(|| async { HEALTH_OK }));
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}/"));

    let h = client.health().await.expect("health ok");
    assert_eq!(h.status, "ok");
    assert!(h.aivis_connected);
    assert_eq!(h.version, "1.3.0");
}

#[tokio::test]
async fn health_missing_required_field_is_invalid_response() {
    let router = Router::new().route("/api/v1/health", get(|| async { r#"{"status":"ok"}"# }));
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let result = client.health().await;
    assert!(
        matches!(result, Err(ClientError::InvalidResponse { ref endpoint, .. }) if endpoint.ends_with("/api/v1/health")),
        "được {result:?}"
    );
}

#[tokio::test]
async fn speakers_returns_voice_options() {
    let body = r#"{"ok":true,"engine":"aivis","speakers":[
        {"value":"2","label":"四国めたん (ノーマル)"},
        {"value":"3","label":"ずんだもん (ノーマル)"}]}"#;
    let router = Router::new().route("/api/v1/speakers", get(move || async move { body }));
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let s = client.speakers().await.expect("speakers ok");
    assert!(s.ok);
    assert_eq!(s.engine, "aivis");
    assert_eq!(s.speakers.len(), 2);
    assert_eq!(s.speakers[1].value, "3");
    assert_eq!(s.speakers[1].label, "ずんだもん (ノーマル)");
}

#[tokio::test]
async fn speakers_503_when_aivis_is_down_is_status_error() {
    let router = Router::new().route(
        "/api/v1/speakers",
        get(|| async {
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Không kết nối được tới AivisSpeech Engine",
            )
        }),
    );
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    match client.speakers().await {
        Err(ClientError::Status {
            endpoint,
            status,
            body,
        }) => {
            assert!(endpoint.ends_with("/api/v1/speakers"));
            assert_eq!(status, 503);
            assert!(body.contains("AivisSpeech"));
        }
        other => panic!("kỳ vọng Status 503, được {other:?}"),
    }
}

#[tokio::test]
async fn unreachable_textts_is_http_error() {
    let client = TexttsClient::new("http://127.0.0.1:1");
    let result = client.health().await;
    assert!(
        matches!(result, Err(ClientError::Http { .. })),
        "được {result:?}"
    );
}
