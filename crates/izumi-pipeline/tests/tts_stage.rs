//! Hành vi bước tts native (Chặng 3 · 3.2) với textts GIẢ (axum). Không cần Aivis, GPU hay textts thật.

use std::collections::VecDeque;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::Router;
use izumi_db::IzumiDb;
use izumi_pipeline::tts::{run_dialogue, tts_key, TtsConfig, TtsError, TtsStatus, CACHE_PREFIX};
use serde_json::{json, Value};
use tokio::net::TcpListener;

struct Mock {
    readings: Mutex<Value>,
    readings_status: Mutex<u16>,
    /// Mã trạng thái theo từng lần POST dialogue (hết hàng đợi thì 200).
    dialogue_script: Mutex<VecDeque<u16>>,
    posts: AtomicUsize,
    /// Mã trạng thái của /files/* (đặt 404 để mô phỏng textts không có file).
    file_status: Mutex<u16>,
}

impl Mock {
    fn new() -> Self {
        Self {
            readings: Mutex::new(
                json!({"ok": true, "readings": {"日本": "にほん"}, "aivis_dict": []}),
            ),
            readings_status: Mutex::new(200),
            dialogue_script: Mutex::new(VecDeque::new()),
            posts: AtomicUsize::new(0),
            file_status: Mutex::new(200),
        }
    }
}

fn dialogue_ok(n: usize, with_audio_url: bool) -> Value {
    let mut files = json!({
        "audio": "/nonexistent/1-02.mp3",
        "srt": "/nonexistent/1-02.srt",
        "timeline_json": "/nonexistent/1-02.timeline.json",
        "srt_url": "http://127.0.0.1:1/files/1-02.srt",
        "timeline_json_url": "http://127.0.0.1:1/files/1-02.timeline.json",
    });
    if with_audio_url {
        files["audio_url"] = json!("http://127.0.0.1:1/files/1-02.mp3");
    }
    json!({
        "ok": true,
        "title": "hoi_thoai",
        "filename": "1-02",
        "bgm": [],
        "credits": [],
        "folder": "/nonexistent",
        "duration_s": 2.0,
        "line_count": n,
        "files": files,
        "timeline": [{"id": "L1", "role": "1", "start_ms": 0, "end_ms": 2000, "text": "こんにちは"}],
    })
}

async fn handle(
    State(mock): State<Arc<Mock>>,
    method: Method,
    uri: Uri,
    _body: Bytes,
) -> impl IntoResponse {
    let path = uri.path().to_string();
    match (method.as_str(), path.as_str()) {
        ("GET", "/api/v1/readings") => {
            let status = *mock.readings_status.lock().expect("lock");
            let body = mock.readings.lock().expect("lock").clone();
            (
                StatusCode::from_u16(status).expect("status"),
                axum::Json(body),
            )
                .into_response()
        }
        ("POST", "/api/v1/dialogue") => {
            let n = mock.posts.fetch_add(1, Ordering::SeqCst) + 1;
            let status = mock
                .dialogue_script
                .lock()
                .expect("lock")
                .pop_front()
                .unwrap_or(200);
            if status != 200 {
                return (
                    StatusCode::from_u16(status).expect("status"),
                    axum::Json(json!({"detail": "boom"})),
                )
                    .into_response();
            }
            (StatusCode::OK, axum::Json(dialogue_ok(n, true))).into_response()
        }
        ("GET", p) if p.starts_with("/files/") => {
            let status = *mock.file_status.lock().expect("lock");
            if status != 200 {
                return (StatusCode::from_u16(status).expect("status"), "missing").into_response();
            }
            let n = mock.posts.load(Ordering::SeqCst);
            (StatusCode::OK, format!("FILE:{p}:{n}").into_bytes()).into_response()
        }
        _ => (StatusCode::NOT_FOUND, "no route").into_response(),
    }
}

async fn spawn(mock: Arc<Mock>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr: SocketAddr = listener.local_addr().expect("addr");
    let app = Router::new().fallback(handle).with_state(mock);
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    format!("http://{addr}")
}

fn body(script: &str) -> Value {
    json!({
        "title": "hoi_thoai",
        "filename": "1-02",
        "script": script,
        "options": {"srt": true, "slow": false, "worksheet": false, "format": "mp3"},
        "timing": {"same_speaker_gap_ms": 1300, "turn_gap_ms": 1800},
    })
}

fn fresh_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("izumi_tts_{tag}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("mkdir");
    dir
}

fn cfg(url: &str, out: &Path) -> TtsConfig {
    TtsConfig {
        textts_url: url.to_string(),
        hub_url: "http://127.0.0.1:1".to_string(),
        out_dir: out.to_path_buf(),
        name: "1-02".to_string(),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn render_then_cache_hit_without_posting_again() {
    let mock = Arc::new(Mock::new());
    let url = spawn(Arc::clone(&mock)).await;
    let out = fresh_dir("cache");
    let db = IzumiDb::open_in_memory().expect("db");
    let c = cfg(&url, &out);

    let first = run_dialogue(&body("[1] こんにちは\n"), &c, &db)
        .await
        .expect("lượt 1");
    assert_eq!(first.status, TtsStatus::Rendered);
    assert_eq!(mock.posts.load(Ordering::SeqCst), 1);
    assert_eq!(
        fs::read_to_string(&first.audio).expect("mp3"),
        "FILE:/files/1-02.mp3:1"
    );
    assert!(first.srt.is_file() && first.timeline.is_file() && first.meta.is_file());

    let second = run_dialogue(&body("[1] こんにちは\n"), &c, &db)
        .await
        .expect("lượt 2");
    assert_eq!(second.status, TtsStatus::Cached);
    assert_eq!(second.key, first.key);
    assert_eq!(
        mock.posts.load(Ordering::SeqCst),
        1,
        "cache hit không được POST lại"
    );
    assert_eq!(second.response["line_count"], json!(1));
}

#[tokio::test(flavor = "multi_thread")]
async fn changed_readings_rerender_because_key_changes() {
    let mock = Arc::new(Mock::new());
    let url = spawn(Arc::clone(&mock)).await;
    let out = fresh_dir("readings");
    let db = IzumiDb::open_in_memory().expect("db");
    let c = cfg(&url, &out);
    let b = body("[1] こんにちは\n");

    let first = run_dialogue(&b, &c, &db).await.expect("lượt 1");
    *mock.readings.lock().expect("lock") =
        json!({"ok": true, "readings": {"日本": "にほん", "生": "せい"}, "aivis_dict": []});
    let second = run_dialogue(&b, &c, &db).await.expect("lượt 2");

    assert_eq!(
        second.status,
        TtsStatus::Rendered,
        "đổi từ điển phải tổng hợp lại"
    );
    assert_ne!(first.key, second.key);
    assert_eq!(mock.posts.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn changed_script_rerenders() {
    let mock = Arc::new(Mock::new());
    let url = spawn(Arc::clone(&mock)).await;
    let out = fresh_dir("script");
    let db = IzumiDb::open_in_memory().expect("db");
    let c = cfg(&url, &out);

    run_dialogue(&body("[1] こんにちは\n"), &c, &db)
        .await
        .expect("lượt 1");
    let second = run_dialogue(&body("[1] さようなら\n"), &c, &db)
        .await
        .expect("lượt 2");
    assert_eq!(second.status, TtsStatus::Rendered);
    assert_eq!(mock.posts.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn textts_error_stops_without_cache_and_next_run_renders() {
    let mock = Arc::new(Mock::new());
    mock.dialogue_script.lock().expect("lock").push_back(500);
    let url = spawn(Arc::clone(&mock)).await;
    let out = fresh_dir("fail");
    let db = IzumiDb::open_in_memory().expect("db");
    let c = cfg(&url, &out);
    let b = body("[1] こんにちは\n");

    let err = run_dialogue(&b, &c, &db).await.expect_err("phải lỗi");
    assert!(
        matches!(err, TtsError::Dialogue(_)),
        "lỗi không đúng: {err}"
    );
    assert_eq!(mock.posts.load(Ordering::SeqCst), 1, "POST không retry");
    assert!(!out.join("1-02.mp3").exists(), "lỗi không được để lại file");

    let key = tts_key(&b, &json!({"日本": "にほん"}), &json!([]));
    assert!(db
        .get_scene_cache(&format!("{CACHE_PREFIX}{key}"))
        .expect("db")
        .is_none());

    let ok = run_dialogue(&b, &c, &db)
        .await
        .expect("lượt sau phải thành công");
    assert_eq!(ok.status, TtsStatus::Rendered);
    assert_eq!(mock.posts.load(Ordering::SeqCst), 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn unavailable_readings_stops_before_posting() {
    let mock = Arc::new(Mock::new());
    *mock.readings_status.lock().expect("lock") = 500;
    let url = spawn(Arc::clone(&mock)).await;
    let out = fresh_dir("readings_down");
    let db = IzumiDb::open_in_memory().expect("db");

    let err = run_dialogue(&body("[1] こんにちは\n"), &cfg(&url, &out), &db)
        .await
        .expect_err("không có từ điển thì phải dừng");
    assert!(
        matches!(err, TtsError::Readings(_)),
        "lỗi không đúng: {err}"
    );
    assert_eq!(mock.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn invalid_body_is_rejected_before_network() {
    let mock = Arc::new(Mock::new());
    let url = spawn(Arc::clone(&mock)).await;
    let out = fresh_dir("invalid");
    let db = IzumiDb::open_in_memory().expect("db");
    let mut b = body("[1] こんにちは\n");
    b["roles"] = json!({"1": {"name": "A", "pitch": 60}});

    let err = run_dialogue(&b, &cfg(&url, &out), &db)
        .await
        .expect_err("pitch 60 phải bị chặn");
    assert!(matches!(err, TtsError::Invalid(_)), "lỗi không đúng: {err}");
    assert_eq!(mock.posts.load(Ordering::SeqCst), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_download_url_is_reported() {
    let mock = Arc::new(Mock::new());
    let url = spawn(Arc::clone(&mock)).await;
    let out = fresh_dir("nourl");
    let db = IzumiDb::open_in_memory().expect("db");
    // Đường dẫn cục bộ không tồn tại và không có audio_url: không có cách nào lấy file audio.
    let mut b = body("[1] こんにちは\n");
    b["folder"] = json!(null);
    *mock.file_status.lock().expect("lock") = 404;
    let err = run_dialogue(&b, &cfg(&url, &out), &db)
        .await
        .expect_err("file 404 phải lỗi");
    assert!(
        matches!(
            err,
            TtsError::Download { .. } | TtsError::MissingFile { .. }
        ),
        "lỗi không đúng: {err}"
    );
    assert!(!out.join("1-02.mp3").exists());
}
