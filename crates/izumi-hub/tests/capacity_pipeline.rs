//! Parity tests for Chặng 6.5a (`hub/tests/test_phase0.py` capacity + pipeline — 5/5 cases).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Json, Router};
use izumi_hub::capacity;
use izumi_hub::pipeline::{self, SharedCache};
use izumi_hub::registry::Registry;
use serde_json::{json, Value};
use tokio::net::TcpListener;

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("izumi_hub_cap_{label}_{}_{id}", std::process::id()));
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
struct FakeLessonJobsState {
    summary_enabled: bool,
    calls: Arc<Mutex<BTreeMap<String, usize>>>,
}

impl FakeLessonJobsState {
    fn record(&self, path: &str) {
        let mut map = self.calls.lock().expect("lock calls");
        *map.entry(path.to_string()).or_insert(0) += 1;
    }
}

async fn spawn_fake_lesson_jobs(
    summary_enabled: bool,
) -> (
    u16,
    Arc<Mutex<BTreeMap<String, usize>>>,
    tokio::task::JoinHandle<()>,
) {
    let calls = Arc::new(Mutex::new(BTreeMap::new()));
    let state = FakeLessonJobsState {
        summary_enabled,
        calls: Arc::clone(&calls),
    };

    let app = Router::new()
        .route(
            "/jobs/summary",
            get(|State(st): State<FakeLessonJobsState>| async move {
                st.record("/jobs/summary");
                if st.summary_enabled {
                    (
                        StatusCode::OK,
                        Json(json!({
                            "total": 20000,
                            "counts": { "done": 19980, "quarantine": 10, "running": 10 },
                            "attention": [
                                { "id": "j9", "status": "quarantine", "spec": { "name": "bai9" } }
                            ],
                            "recent": []
                        })),
                    )
                } else {
                    (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" })))
                }
            }),
        )
        .route(
            "/jobs",
            get(|State(st): State<FakeLessonJobsState>| async move {
                st.record("/jobs");
                Json(json!([
                    { "id": "j1", "status": "done", "spec": { "name": "bai1" } },
                    { "id": "j2", "status": "running", "spec": { "name": "bai2" } }
                ]))
            }),
        )
        .route(
            "/quota",
            get(|State(st): State<FakeLessonJobsState>| async move {
                st.record("/quota");
                Json(json!({ "remaining": 9000 }))
            }),
        )
        .with_state(state);

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind fake lesson_jobs");
    let port = listener.local_addr().expect("local_addr").port();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (port, calls, handle)
}

fn make_registry(tmp: &TempDir, port: u16) -> Registry {
    let repo_dir = tmp.path().join("fake_repo");
    fs::create_dir_all(&repo_dir).expect("create repo dir");
    fs::write(repo_dir.join("sample.bin"), vec![b'x'; 4096]).expect("write sample file");

    let cfg = json!({
        "workspace": tmp.path().to_string_lossy(),
        "state_dir": tmp.path().join("state").to_string_lossy(),
        "repos": {
            "fake_repo": { "title": "Fake", "candidates": ["fake_repo"] }
        },
        "services": {
            "lesson_jobs": {
                "title": "Fake Lesson Jobs",
                "kind": "daemon",
                "repo": "fake_repo",
                "command": ["echo", "fake"],
                "port": port,
                "health": "/quota",
                "depends_on": [],
                "data_dirs": { "lessons": "." }
            },
            "textts": { "enabled": false },
            "imeji": { "enabled": false }
        },
        "limits": {
            "jobs_total": 100,
            "data_gb": 0.000001
        }
    });
    Registry::from_value(cfg, tmp.path().join("hub")).expect("build registry")
}

#[test]
fn test_single_flight_and_adaptive_ttl() {
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_ref = Arc::clone(&calls);
    let cache = Arc::new(SharedCache::new(
        move || {
            let n = calls_ref.fetch_add(1, Ordering::SeqCst) + 1;
            std::thread::sleep(Duration::from_millis(300));
            n
        },
        0.1,
        10.0,
        60.0,
    ));

    let results = Arc::new(Mutex::new(Vec::new()));
    let mut handles = Vec::new();
    for _ in 0..5 {
        let c = Arc::clone(&cache);
        let r = Arc::clone(&results);
        handles.push(std::thread::spawn(move || {
            let (val, _meta) = c.get(false);
            r.lock().expect("lock results").push(val);
        }));
    }
    for h in handles {
        h.join().expect("join thread");
    }

    assert_eq!(calls.load(Ordering::SeqCst), 1);
    assert_eq!(*results.lock().expect("lock results"), vec![1, 1, 1, 1, 1]);

    let (_val, meta) = cache.get(false);
    assert!(
        meta.ttl_s >= 2.9,
        "expected adaptive ttl >= 2.9, got {}",
        meta.ttl_s
    );

    let (val2, _meta2) = cache.get(true);
    assert_eq!(val2, 2);
    assert_eq!(calls.load(Ordering::SeqCst), 2);
}

/// `clear_no_summary_cache` xóa cache toàn cục: các test dùng nó phải chạy lần lượt.
static NO_SUMMARY_CACHE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

#[tokio::test]
async fn test_prefers_summary_api() {
    let tmp = TempDir::new("prefers_summary");
    let (port, calls, handle) = spawn_fake_lesson_jobs(true).await;
    let reg = make_registry(&tmp, port);
    let _cache = NO_SUMMARY_CACHE.lock().await;
    pipeline::clear_no_summary_cache();

    let ov = pipeline::lesson_jobs(&reg, 8).await;
    assert_eq!(ov["source"], json!("summary"));
    assert_eq!(ov["total"], json!(20000));
    assert_eq!(ov["counts"]["quarantine"], json!(10));
    assert_eq!(ov["attention"][0]["name"], json!("bai9"));
    assert!(!calls.lock().expect("lock calls").contains_key("/jobs"));

    handle.abort();
}

#[tokio::test]
async fn test_falls_back_and_remembers() {
    let tmp = TempDir::new("fallback_remembers");
    let (port, calls, handle) = spawn_fake_lesson_jobs(false).await;
    let reg = make_registry(&tmp, port);
    let _cache = NO_SUMMARY_CACHE.lock().await;
    pipeline::clear_no_summary_cache();

    let first = pipeline::lesson_jobs(&reg, 8).await;
    assert_eq!(first["source"], json!("full_list"));
    let second = pipeline::lesson_jobs(&reg, 8).await;
    assert_eq!(second["source"], json!("full_list"));

    let counts = calls.lock().expect("lock calls");
    assert_eq!(counts.get("/jobs/summary").copied(), Some(1));
    assert_eq!(counts.get("/jobs").copied(), Some(2));

    handle.abort();
}

#[tokio::test]
async fn test_capacity_report() {
    let tmp = TempDir::new("capacity_report");
    let (port, _calls, handle) = spawn_fake_lesson_jobs(false).await;
    let reg = make_registry(&tmp, port);
    let _cache = NO_SUMMARY_CACHE.lock().await;
    pipeline::clear_no_summary_cache();

    let ov: Value = pipeline::overview(&reg).await;
    let rep = capacity::report(&reg, Some(&ov), Some(450.0), Some(30), true);

    let by: BTreeMap<String, _> = rep
        .metrics
        .iter()
        .map(|m| (format!("{}:{}", m.name, m.label), m))
        .collect();

    assert_eq!(
        by.get("jobs_total:Số job trong lesson_jobs")
            .expect("jobs_total")
            .level,
        "ok"
    );
    assert_eq!(
        by.get("overview_ms:Thời gian tổng hợp dây chuyền")
            .expect("overview_ms")
            .level,
        "over"
    );
    assert_eq!(
        by.get("mcp_tools:Số công cụ MCP agent thấy")
            .expect("mcp_tools")
            .level,
        "ok"
    );

    let data = by
        .get("data_gb:lesson_jobs/lessons")
        .expect("lesson_jobs/lessons");
    assert_eq!(data.level, "over");
    assert!(data.next_step.contains("Giai đoạn 2"));
    assert!(rep.metrics.iter().any(|m| m.name == "disk_free_pct"));
    assert_eq!(rep.level, "over");

    handle.abort();
}

#[cfg(unix)]
#[test]
fn test_does_not_follow_links() {
    use std::os::unix::fs::symlink;

    let tmp = TempDir::new("no_follow_links");
    let root = tmp.path();
    fs::create_dir_all(root.join("a")).expect("mkdir a");
    fs::write(root.join("a").join("f.bin"), vec![b'x'; 1000]).expect("write f.bin");
    symlink(root, root.join("loop")).expect("dir symlink");
    symlink(root.join("a").join("f.bin"), root.join("link.bin")).expect("file symlink");

    let res = capacity::dir_size(root, capacity::SCAN_BUDGET_S);
    assert_eq!(res.bytes, 1000);
    assert_eq!(res.files, 1);
    assert!(!res.approx);
}
