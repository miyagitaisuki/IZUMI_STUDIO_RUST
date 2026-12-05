//! Test endpoint ghi của `TexttsClient` (Chặng 3 · Mục 3.1): `/api/v1/assemble`, `/api/v1/check-audio`.
//! Mock server (axum) ghi lại body để kiểm hình dạng gửi đi; hình dạng phản hồi lấy từ `services/textts/server.py`.
//! Test drift đọc `services/textts/server.py` và so tên trường với các class pydantic.

use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::http::StatusCode;
use axum::routing::post;
use axum::{Json, Router};
use izumi_pipeline::clients::ClientError;
use izumi_pipeline::textts::{
    AssembleRequest, AssembleSegment, CheckAudioRequest, JlptLevel, OutputFormat, TexttsClient,
};
use serde_json::Value;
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

const ASSEMBLE_OK: &str = r#"{"ok":true,"filename":"ghep","folder":"/out/ghep","duration_s":1.5,
  "files":{"audio":"/out/ghep/ghep.mp3","audio_url":"http://x/files/ghep/ghep.mp3"},
  "marks":[0,500],"thu_them":1}"#;

const CHECK_OK: &str = r#"{"ok":false,"checked":2,
  "suspicious":[{"id":"L2","display":"日本","heard":"にほん","score":0.4,"ok":false}],
  "results":[{"id":"L1","display":"こんにちは","heard":"こんにちは","score":1.0,"ok":true},
             {"id":"L2","display":"日本","heard":"にほん","score":0.4,"ok":false}]}"#;

fn sample_assemble() -> AssembleRequest {
    AssembleRequest {
        filename: "ghep".to_string(),
        engine: "aivis".to_string(),
        voice: None,
        segments: vec![
            AssembleSegment::speech("こんにちは"),
            AssembleSegment::pause(500),
        ],
        format: OutputFormat::Mp3,
        lufs: Some(-16.0),
        level: Some(JlptLevel::N5),
    }
}

fn sample_check() -> CheckAudioRequest {
    CheckAudioRequest {
        script: "[1] こんにちは".to_string(),
        engine: "aivis".to_string(),
        roles: None,
        threshold: 0.9,
    }
}

#[tokio::test]
async fn assemble_posts_server_shape_and_parses_response() {
    let captured: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
    let cap = captured.clone();
    let router = Router::new().route(
        "/api/v1/assemble",
        post(move |Json(body): Json<Value>| {
            let cap = cap.clone();
            async move {
                *cap.lock().expect("lock") = Some(body);
                (StatusCode::OK, ASSEMBLE_OK)
            }
        }),
    );
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}/"));

    let resp = client
        .assemble(&sample_assemble())
        .await
        .expect("assemble ok");
    assert!(resp.ok);
    assert_eq!(resp.folder, "/out/ghep");
    assert_eq!(resp.marks, vec![0, 500]);
    assert_eq!(
        resp.files.get("audio").map(String::as_str),
        Some("/out/ghep/ghep.mp3")
    );

    let body = captured
        .lock()
        .expect("lock")
        .clone()
        .expect("server nhận body");
    assert_eq!(body["segments"][0]["type"], "speech");
    assert_eq!(body["segments"][0]["text"], "こんにちは");
    assert_eq!(body["segments"][1]["type"], "pause");
    assert_eq!(body["segments"][1]["ms"], 500);
    assert_eq!(body["format"], "mp3");
    assert_eq!(body["level"], "N5");
    assert!(body["voice"].is_null(), "voice None phải gửi là null");
}

#[tokio::test]
async fn assemble_rejects_empty_segments_without_sending() {
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    let router = Router::new().route(
        "/api/v1/assemble",
        post(move || {
            let h = h.clone();
            async move {
                h.fetch_add(1, Ordering::SeqCst);
                (StatusCode::OK, ASSEMBLE_OK)
            }
        }),
    );
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let mut req = sample_assemble();
    req.segments.clear();
    let err = client
        .assemble(&req)
        .await
        .expect_err("segments rỗng phải lỗi");
    assert!(matches!(err, ClientError::InvalidRequest { .. }), "{err:?}");
    assert_eq!(hits.load(Ordering::SeqCst), 0, "không được gửi request đi");
}

#[tokio::test]
async fn assemble_rejects_pause_over_limit_without_sending() {
    let client = TexttsClient::new("http://127.0.0.1:9");
    let mut req = sample_assemble();
    req.segments = vec![AssembleSegment::pause(600_001)];
    let err = client
        .assemble(&req)
        .await
        .expect_err("ms vượt 600000 phải lỗi");
    match err {
        ClientError::InvalidRequest { reason, .. } => {
            assert!(reason.contains("600000"), "{reason}")
        }
        other => panic!("sai loại lỗi: {other:?}"),
    }
}

#[tokio::test]
async fn assemble_server_422_is_status_error_with_body() {
    let router = Router::new().route(
        "/api/v1/assemble",
        post(|| async { (StatusCode::UNPROCESSABLE_ENTITY, r#"{"detail":"sai"}"#) }),
    );
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let err = client
        .assemble(&sample_assemble())
        .await
        .expect_err("422 phải lỗi");
    match err {
        ClientError::Status { status, body, .. } => {
            assert_eq!(status, 422);
            assert!(body.contains("sai"));
        }
        other => panic!("sai loại lỗi: {other:?}"),
    }
}

#[tokio::test]
async fn assemble_missing_marks_is_invalid_response() {
    let router = Router::new().route(
        "/api/v1/assemble",
        post(|| async {
            (
                StatusCode::OK,
                r#"{"ok":true,"filename":"g","folder":"/o","duration_s":1.0,"files":{}}"#,
            )
        }),
    );
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let err = client
        .assemble(&sample_assemble())
        .await
        .expect_err("thiếu marks phải lỗi");
    assert!(
        matches!(err, ClientError::InvalidResponse { .. }),
        "{err:?}"
    );
}

#[tokio::test]
async fn check_audio_posts_threshold_and_parses_suspicious() {
    let captured: Arc<Mutex<Option<Value>>> = Arc::new(Mutex::new(None));
    let cap = captured.clone();
    let router = Router::new().route(
        "/api/v1/check-audio",
        post(move |Json(body): Json<Value>| {
            let cap = cap.clone();
            async move {
                *cap.lock().expect("lock") = Some(body);
                (StatusCode::OK, CHECK_OK)
            }
        }),
    );
    let addr = spawn(router).await;
    let client = TexttsClient::new(format!("http://{addr}"));

    let resp = client.check_audio(&sample_check()).await.expect("check ok");
    assert!(!resp.ok);
    assert_eq!(resp.checked, 2);
    assert_eq!(resp.suspicious.len(), 1);
    assert_eq!(resp.suspicious[0].id, "L2");
    assert_eq!(resp.results.len(), 2);

    let body = captured
        .lock()
        .expect("lock")
        .clone()
        .expect("server nhận body");
    assert_eq!(body["threshold"], 0.9);
    assert_eq!(body["script"], "[1] こんにちは");
}

#[tokio::test]
async fn check_audio_threshold_out_of_range_without_sending() {
    let client = TexttsClient::new("http://127.0.0.1:9");
    let mut req = sample_check();
    req.threshold = 0.3;
    let err = client
        .check_audio(&req)
        .await
        .expect_err("threshold 0.3 phải lỗi");
    assert!(matches!(err, ClientError::InvalidRequest { .. }), "{err:?}");
}

// ---- Drift: tên trường và route phải khớp services/textts/server.py ----

fn server_source() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../services/textts/server.py"
    );
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("không đọc được {path}: {e}"))
}

/// Tên trường (annotated) trong thân một class pydantic, lấy theo dòng thụt lề 4 khoảng trắng.
fn class_fields(src: &str, class: &str) -> BTreeSet<String> {
    let header = format!("class {class}(");
    let start = src
        .find(&header)
        .unwrap_or_else(|| panic!("server.py không có {header}"));
    let mut out = BTreeSet::new();
    for line in src[start..].lines().skip(1) {
        if line.is_empty() {
            continue;
        }
        if !line.starts_with(' ') {
            break; // hết class
        }
        let Some(rest) = line.strip_prefix("    ") else {
            continue;
        };
        if rest.starts_with(' ') {
            continue; // thân sâu hơn, không phải trường của class
        }
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if !name.is_empty() && rest[name.len()..].starts_with(':') {
            out.insert(name);
        }
    }
    out
}

fn keys_of(value: &Value) -> BTreeSet<String> {
    value
        .as_object()
        .expect("request phải serialize thành object")
        .keys()
        .cloned()
        .collect()
}

#[test]
fn request_field_names_match_server_pydantic_models() {
    let src = server_source();

    let seg = serde_json::to_value(AssembleSegment::speech("x")).expect("serialize");
    assert_eq!(
        keys_of(&seg),
        class_fields(&src, "AssembleSegment"),
        "AssembleSegment lệch server.py"
    );

    let req = serde_json::to_value(sample_assemble()).expect("serialize");
    assert_eq!(
        keys_of(&req),
        class_fields(&src, "AssembleRequest"),
        "AssembleRequest lệch server.py"
    );

    let chk = serde_json::to_value(sample_check()).expect("serialize");
    assert_eq!(
        keys_of(&chk),
        class_fields(&src, "CheckAudioRequest"),
        "CheckAudioRequest lệch server.py"
    );
}

#[test]
fn write_routes_exist_in_server() {
    let src = server_source();
    assert!(
        src.contains(r#"@app.post("/api/v1/assemble""#),
        "thiếu route assemble"
    );
    assert!(
        src.contains(r#"@app.post("/api/v1/check-audio""#),
        "thiếu route check-audio"
    );
}
