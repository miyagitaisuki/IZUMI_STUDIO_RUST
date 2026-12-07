//! Integration tests for Chặng 7.1 (`backup.rs` resumable Drive upload + `quota.rs` parity).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Path as AxumPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{Datelike, Duration as ChronoDuration, FixedOffset, TimeZone, Timelike, Utc, Weekday};
use izumi_sync::backup::{
    collect_videos, detect_course, detect_kind, stream_sha256, DriveBackupClient,
};
use izumi_sync::quota::{
    next_reset, next_schedule_slot, next_slot, pacific_day, pacific_offset_at, upload_units,
    QuotaLedger, LONG_WEEKDAYS,
};
use izumi_sync::SyncError;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("izumi_sync_71_{label}_{}_{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

#[derive(Clone)]
struct MockDriveState {
    base_url: String,
    corrupt_hash: bool,
    inner: Arc<Mutex<MockDriveInner>>,
}

struct MockDriveInner {
    next_id: usize,
    /// parent_id -> list of files/folders
    children: HashMap<String, Vec<Value>>,
    /// session_id -> (parent_id, name, expected_size, buffer)
    sessions: HashMap<String, (String, String, usize, Vec<u8>)>,
    chunks_received: usize,
}

async fn spawn_mock_drive(
    corrupt_hash: bool,
) -> (
    String,
    Arc<Mutex<MockDriveInner>>,
    tokio::task::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let base_url = format!("http://127.0.0.1:{port}");
    let inner = Arc::new(Mutex::new(MockDriveInner {
        next_id: 1,
        children: HashMap::new(),
        sessions: HashMap::new(),
        chunks_received: 0,
    }));
    let state = MockDriveState {
        base_url: base_url.clone(),
        corrupt_hash,
        inner: Arc::clone(&inner),
    };

    let app = Router::new()
        .route(
            "/drive/v3/files",
            get(
                |State(st): State<MockDriveState>,
                 Query(q): Query<HashMap<String, String>>| async move {
                    let query = q.get("q").cloned().unwrap_or_default();
                    let parent = query
                        .split('\'')
                        .nth(1)
                        .unwrap_or("")
                        .to_string();
                    let guard = st.inner.lock().expect("lock");
                    let files = guard.children.get(&parent).cloned().unwrap_or_default();
                    Json(json!({ "files": files }))
                },
            )
            .post(
                |State(st): State<MockDriveState>, Json(body): Json<Value>| async move {
                    let mut guard = st.inner.lock().expect("lock");
                    let id = format!("id_{}", guard.next_id);
                    guard.next_id += 1;
                    let name = body["name"].as_str().unwrap_or("").to_string();
                    let mime = body["mimeType"].as_str().unwrap_or("").to_string();
                    let parent = body["parents"][0].as_str().unwrap_or("").to_string();
                    let meta = json!({ "id": id, "name": name, "mimeType": mime });
                    guard.children.entry(parent).or_default().push(meta.clone());
                    (StatusCode::OK, Json(meta))
                },
            ),
        )
        .route(
            "/upload/drive/v3/files",
            post(
                |State(st): State<MockDriveState>,
                 headers: HeaderMap,
                 Json(body): Json<Value>| async move {
                    let mut guard = st.inner.lock().expect("lock");
                    let sid = format!("sess_{}", guard.next_id);
                    guard.next_id += 1;
                    let name = body["name"].as_str().unwrap_or("").to_string();
                    let parent = body["parents"][0].as_str().unwrap_or("").to_string();
                    let expected: usize = headers
                        .get("x-upload-content-length")
                        .and_then(|v| v.to_str().ok())
                        .and_then(|s| s.parse().ok())
                        .unwrap_or(0);
                    guard.sessions.insert(sid.clone(), (parent, name, expected, Vec::new()));
                    let loc = format!("{}/upload/session/{sid}", st.base_url);
                    let mut out_headers = HeaderMap::new();
                    out_headers.insert("location", loc.parse().expect("header"));
                    (StatusCode::OK, out_headers, Json(json!({ "ok": true })))
                },
            ),
        )
        .route(
            "/upload/session/{sid}",
            put(
                |State(st): State<MockDriveState>,
                 AxumPath(sid): AxumPath<String>,
                 body: Bytes| async move {
                    let mut guard = st.inner.lock().expect("lock");
                    guard.chunks_received += 1;
                    let Some((parent, name, expected, buf)) = guard.sessions.get_mut(&sid) else {
                        return (StatusCode::NOT_FOUND, Json(json!({ "error": "none" })))
                            .into_response();
                    };
                    buf.extend_from_slice(&body);
                    if buf.len() < *expected {
                        return StatusCode::PERMANENT_REDIRECT.into_response();
                    }
                    let hash = if st.corrupt_hash {
                        "0".repeat(64)
                    } else {
                        let mut h = Sha256::new();
                        h.update(&*buf);
                        hex::encode(h.finalize())
                    };
                    let total = buf.len().to_string();
                    let parent_owned = parent.clone();
                    let name_owned = name.clone();
                    let id = format!("file_{}", guard.next_id);
                    guard.next_id += 1;
                    let meta = json!({
                        "id": id,
                        "name": name_owned,
                        "mimeType": "video/mp4",
                        "size": total,
                        "sha256Checksum": hash
                    });
                    guard
                        .children
                        .entry(parent_owned)
                        .or_default()
                        .push(meta.clone());
                    let resp: Response = (StatusCode::OK, Json(meta)).into_response();
                    resp
                },
            ),
        )
        .with_state(state);

    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (base_url, inner, handle)
}

#[test]
fn course_and_kind_classification_matches_python() {
    assert_eq!(detect_course("try-n2-66-70"), "tryn2");
    assert_eq!(detect_course("minna-14"), "MINNA");
    assert_eq!(detect_course("biz-mail-ch4-2"), "THUONG-MAI");
    assert_eq!(detect_course("channel-intro-vn"), "KHAC");

    assert_eq!(detect_kind("try-n2-66-70.final.mp4"), "Long");
    assert_eq!(detect_kind("try-n2-66-70.short.final.mp4"), "Short");
}

#[tokio::test]
async fn resumable_backup_uploads_in_chunks_verifies_hash_and_skips_duplicates() {
    let tmp = TempDir::new("resumable_ok");
    let lesson = tmp.path().join("try-n2-66-70");
    fs::create_dir_all(&lesson).expect("mkdir");
    let mp4 = lesson.join("try-n2-66-70.final.mp4");
    fs::write(&mp4, vec![b'A'; 10_000]).expect("write mp4");
    let short_mp4 = lesson.join("try-n2-66-70.short.final.mp4");
    fs::write(&short_mp4, vec![b'B'; 4_000]).expect("write short");

    let collected = collect_videos(Some(&lesson), tmp.path()).expect("collect");
    assert_eq!(collected.len(), 2);

    let (base_url, inner, handle) = spawn_mock_drive(false).await;
    let client = DriveBackupClient::new("tok")
        .with_api_base(base_url)
        .with_chunk_bytes(3_000)
        .with_retry_base_delay(Duration::from_millis(5));

    let first = client
        .backup_videos(Some(&lesson), tmp.path(), "root_yt", false)
        .await
        .expect("first backup");
    assert_eq!(first.uploaded, 2);
    assert_eq!(first.skipped, 0);
    assert_eq!(first.failed, 0);
    assert!(inner.lock().expect("lock").chunks_received >= 6);

    // Second backup skips both files because name + SHA-256 already match on Drive
    let second = client
        .backup_videos(Some(&lesson), tmp.path(), "root_yt", false)
        .await
        .expect("second backup");
    assert_eq!(second.uploaded, 0);
    assert_eq!(second.skipped, 2);
    assert_eq!(second.failed, 0);

    handle.abort();
}

#[tokio::test]
async fn resumable_upload_rejects_corrupted_remote_checksum() {
    let tmp = TempDir::new("resumable_corrupt");
    let mp4 = tmp.path().join("biz-mail.final.mp4");
    fs::write(&mp4, b"hello video bytes").expect("write mp4");
    let (size, sha) = stream_sha256(&mp4).expect("sha256");

    let (base_url, _inner, handle) = spawn_mock_drive(true).await;
    let client = DriveBackupClient::new("tok")
        .with_api_base(base_url)
        .with_chunk_bytes(8);

    let err = client
        .upload_resumable(&mp4, "parent_1", size, &sha)
        .await
        .expect_err("must detect checksum mismatch");
    assert!(matches!(err, SyncError::ChecksumMismatch { .. }));

    handle.abort();
}

#[test]
fn quota_upload_units_follow_cost_table() {
    assert_eq!(upload_units(0, false, false), 1600);
    assert_eq!(upload_units(2, true, true), 1600 + 800 + 50 + 100);
}

#[test]
fn quota_ledger_books_until_limit_refunds_and_resets_next_pacific_day() {
    let tmp = TempDir::new("quota_ledger");
    let ledger = QuotaLedger::new(tmp.path().join("quota.json"), 3300);
    let now = Utc
        .with_ymd_and_hms(2026, 11, 20, 12, 0, 0)
        .single()
        .expect("utc");

    assert!(ledger
        .spend(1600, "a", "upload", Some(now))
        .expect("spend a"));
    assert!(ledger
        .spend(1600, "b", "upload", Some(now))
        .expect("spend b"));
    assert!(!ledger
        .spend(1600, "c", "upload", Some(now))
        .expect("spend c"));
    assert_eq!(ledger.used(Some(&pacific_day(now))).expect("used"), 3200);
    assert_eq!(ledger.remaining(Some(&pacific_day(now))).expect("rem"), 100);

    assert!(ledger
        .refund(1600, "b", "upload", Some(now))
        .expect("refund b"));
    assert_eq!(
        ledger
            .used(Some(&pacific_day(now)))
            .expect("used after refund"),
        1600
    );

    let tomorrow = now + ChronoDuration::days(1);
    assert_eq!(
        ledger.used(Some(&pacific_day(tomorrow))).expect("tomorrow"),
        0
    );

    let reset = next_reset(now);
    let local_reset = reset.with_timezone(&pacific_offset_at(reset));
    assert_eq!((local_reset.hour(), local_reset.minute()), (0, 0));
    assert!(reset > now);
    assert!(reset - now <= ChronoDuration::days(1));
}

#[test]
fn schedule_slots_skip_taken_times() {
    let vn = FixedOffset::east_opt(7 * 3600).expect("vn tz");
    let after = vn
        .with_ymd_and_hms(2026, 12, 7, 10, 0, 0)
        .single()
        .expect("mon")
        .with_timezone(&Utc);
    let first = next_slot(&[], after, 19, vn);
    let second = next_slot(&[first], after, 19, vn);
    assert_eq!(second - first, ChronoDuration::days(1));

    let long_slot = next_schedule_slot(&[], after, LONG_WEEKDAYS, &[19], vn).expect("long slot");
    assert_eq!(long_slot.with_timezone(&vn).weekday(), Weekday::Tue);
}
