//! Test 3.5 (không cần GPU): client textts và IMEJI v2 với server HTTP giả đếm số lần gọi.
//! Quy tắc: GET thử lại lỗi tạm thời tối đa 3 lần gọi tổng cộng (1 đầu + 2 retry);
//! POST gửi đúng 1 lần, không thử lại (lò GPU không được chạy trùng).

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::Router;
use izumi_pipeline::clients::ClientError;
use izumi_pipeline::imeji::{AssetKind, AudioSfxRequest, ImageGenerateRequest, ImejiV2Client};
use izumi_pipeline::textts::TexttsClient;
use tokio::net::TcpListener;

const OK_HEALTH: &str = r#"{"status":"ok","default_engine":"aivis","aivis_connected":true,
  "aivis_url":"http://127.0.0.1:10101","cache_dir":"/cache","version":"1.3.0"}"#;

/// Kịch bản trả lời: lần gọi thứ i nhận phần tử i; hết kịch bản thì lặp phần tử cuối.
struct Script {
    replies: Mutex<VecDeque<(u16, &'static str)>>,
    hits: AtomicUsize,
    delay: Duration,
    last_body: Mutex<String>,
}

async fn respond(State(s): State<Arc<Script>>, body: String) -> impl IntoResponse {
    s.hits.fetch_add(1, Ordering::SeqCst);
    *s.last_body.lock().expect("lock body") = body;
    if !s.delay.is_zero() {
        tokio::time::sleep(s.delay).await;
    }
    let (code, text) = {
        let mut q = s.replies.lock().expect("lock replies");
        if q.len() > 1 {
            q.pop_front().expect("có phần tử")
        } else {
            *q.front().expect("kịch bản không rỗng")
        }
    };
    (
        StatusCode::from_u16(code).expect("mã HTTP hợp lệ"),
        [("content-type", "application/json")],
        text,
    )
}

async fn spawn(replies: Vec<(u16, &'static str)>, delay: Duration) -> (SocketAddr, Arc<Script>) {
    let script = Arc::new(Script {
        replies: Mutex::new(replies.into()),
        hits: AtomicUsize::new(0),
        delay,
        last_body: Mutex::new(String::new()),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let app = Router::new().fallback(respond).with_state(script.clone());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, script)
}

/// Khoảng chờ rút ngắn để test chạy nhanh; số lần gọi vẫn theo đúng chính sách thật.
fn fast_backoff() -> Vec<Duration> {
    vec![Duration::from_millis(1), Duration::from_millis(1)]
}

fn textts_at(addr: SocketAddr) -> TexttsClient {
    TexttsClient::new(format!("http://{addr}")).with_retry_backoff(fast_backoff())
}

fn imeji_at(addr: SocketAddr) -> ImejiV2Client {
    ImejiV2Client::new(format!("http://{addr}")).with_retry_backoff(fast_backoff())
}

// ---- textts: GET có retry ----

#[tokio::test]
async fn textts_get_recovers_after_two_transient_503s() {
    let (addr, s) = spawn(
        vec![(503, "{}"), (503, "{}"), (200, OK_HEALTH)],
        Duration::ZERO,
    )
    .await;
    let health = textts_at(addr)
        .health()
        .await
        .expect("lần thứ 3 thành công");
    assert_eq!(health.version, "1.3.0");
    assert_eq!(s.hits.load(Ordering::SeqCst), 3, "1 lần đầu + 2 lần retry");
}

#[tokio::test]
async fn textts_get_gives_up_after_three_calls_and_reports_status() {
    let (addr, s) = spawn(vec![(503, "aivis down")], Duration::ZERO).await;
    match textts_at(addr).health().await {
        Err(ClientError::Status { status, body, .. }) => {
            assert_eq!(status, 503);
            assert_eq!(body, "aivis down", "thân lỗi được giữ lại để báo cáo");
        }
        other => panic!("cần Status 503, được {other:?}"),
    }
    assert_eq!(s.hits.load(Ordering::SeqCst), 3, "không được quá 3 lần gọi");
}

#[tokio::test]
async fn textts_get_404_is_not_retried() {
    let (addr, s) = spawn(vec![(404, "not found")], Duration::ZERO).await;
    assert!(matches!(
        textts_at(addr).health().await,
        Err(ClientError::Status { status: 404, .. })
    ));
    assert_eq!(
        s.hits.load(Ordering::SeqCst),
        1,
        "4xx là lỗi yêu cầu, thử lại vô ích"
    );
}

#[tokio::test]
async fn textts_get_invalid_json_is_not_retried() {
    let (addr, s) = spawn(vec![(200, "{ not json")], Duration::ZERO).await;
    assert!(matches!(
        textts_at(addr).health().await,
        Err(ClientError::InvalidResponse { .. })
    ));
    assert_eq!(s.hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn textts_get_timeout_is_retried_then_reported() {
    let (addr, s) = spawn(vec![(200, OK_HEALTH)], Duration::from_millis(300)).await;
    let client = textts_at(addr).with_get_timeout(Duration::from_millis(50));
    assert!(matches!(
        client.health().await,
        Err(ClientError::Http { .. })
    ));
    assert_eq!(
        s.hits.load(Ordering::SeqCst),
        3,
        "timeout là lỗi tạm thời: thử đủ 3 lần"
    );
}

#[tokio::test]
async fn textts_unreachable_is_http_error_after_retries() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    drop(listener); // cổng đã đóng: kết nối bị từ chối
    assert!(matches!(
        textts_at(addr).health().await,
        Err(ClientError::Http { .. })
    ));
}

// ---- IMEJI v2 ----

#[tokio::test]
async fn imeji_generate_image_posts_once_even_on_503() {
    let (addr, s) = spawn(vec![(503, "busy")], Duration::ZERO).await;
    let req = ImageGenerateRequest::new("a red fox");
    assert!(matches!(
        imeji_at(addr).generate_image(&req).await,
        Err(ClientError::Status { status: 503, .. })
    ));
    assert_eq!(
        s.hits.load(Ordering::SeqCst),
        1,
        "POST không được thử lại: có thể chạy trùng GPU"
    );
}

#[tokio::test]
async fn imeji_generate_image_sends_contract_body_and_reads_completed() {
    let (addr, s) = spawn(
        vec![(
            200,
            r#"{"status":"completed","asset_id":"img_1","cache_hit":true,"provider":"sd"}"#,
        )],
        Duration::ZERO,
    )
    .await;
    let req = ImageGenerateRequest::new("a red fox");
    let res = imeji_at(addr)
        .generate_image(&req)
        .await
        .expect("completed");
    assert_eq!(res.asset_id.as_deref(), Some("img_1"));
    assert!(res.cache_hit);
    let sent: serde_json::Value =
        serde_json::from_str(&s.last_body.lock().expect("lock")).expect("body là JSON");
    assert_eq!(sent["prompt"], "a red fox");
    assert_eq!(sent["use_cache"], true);
    assert!(
        sent.get("width").is_none(),
        "trường không đặt thì không gửi"
    );
}

#[tokio::test]
async fn imeji_sfx_returns_job_id_when_queued() {
    let (addr, _s) = spawn(
        vec![(202, r#"{"status":"queued","job_id":"job_9"}"#)],
        Duration::ZERO,
    )
    .await;
    let res = imeji_at(addr)
        .generate_sfx(&AudioSfxRequest::new("door creak"))
        .await
        .expect("queued");
    assert_eq!(res.job_id.as_deref(), Some("job_9"));
    assert!(res.asset_id.is_none());
}

#[tokio::test]
async fn imeji_invalid_request_is_blocked_before_sending() {
    let (addr, s) = spawn(vec![(200, "{}")], Duration::ZERO).await;
    let bad = ImageGenerateRequest::new("");
    assert!(matches!(
        imeji_at(addr).generate_image(&bad).await,
        Err(ClientError::InvalidRequest { .. })
    ));
    assert_eq!(
        s.hits.load(Ordering::SeqCst),
        0,
        "không được gửi yêu cầu sai luật"
    );
}

#[tokio::test]
async fn imeji_get_job_recovers_after_502() {
    let (addr, s) = spawn(
        vec![
            (502, "bad gateway"),
            (200, r#"{"job_id":"j1","status":"done","asset_id":"a1"}"#),
        ],
        Duration::ZERO,
    )
    .await;
    let job = imeji_at(addr)
        .get_job("j1")
        .await
        .expect("lần 2 thành công");
    assert_eq!(job.status, "done");
    assert_eq!(job.asset_id.as_deref(), Some("a1"));
    assert_eq!(s.hits.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn imeji_asset_meta_reads_relpath_with_meta_query() {
    let (addr, s) = spawn(
        vec![(200, r#"{"asset_id":"a1","file_relpath":"images/a1.png"}"#)],
        Duration::ZERO,
    )
    .await;
    let meta = imeji_at(addr)
        .asset_meta(AssetKind::Image, "a1")
        .await
        .expect("meta");
    assert_eq!(meta.file_relpath, "images/a1.png");
    assert_eq!(s.hits.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn imeji_unload_post_is_not_retried() {
    let (addr, s) = spawn(vec![(500, "boom")], Duration::ZERO).await;
    assert!(matches!(
        imeji_at(addr).unload().await,
        Err(ClientError::Status { status: 500, .. })
    ));
    assert_eq!(s.hits.load(Ordering::SeqCst), 1);
}
