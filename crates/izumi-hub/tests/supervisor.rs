//! Integration tests porting all 6 cases from `hub/tests/test_supervisor.py`,
//! `test_running_service_log_rotates` from `hub/tests/test_phase0.py`, and
//! `test_supervisor_watchdog_respects_stopped_and_enforces_backoff_limit` from
//! `hub/tests/test_phase4b.py` (Chặng 6.2c).

use std::collections::HashMap;
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use izumi_hub::health;
use izumi_hub::logpump::rotated_path;
use izumi_hub::registry::Registry;
use izumi_hub::supervisor::{ActionResult, Supervisor};
use serde_json::{json, Value};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

const FAKE_SERVER_PY: &str = r#"import json, os, sys
from http.server import BaseHTTPRequestHandler, HTTPServer

if os.environ.get("FAKE_CRASH"):
    print("boom: cấu hình hỏng", flush=True)
    sys.exit(2)

port = int(sys.argv[1])
dep = os.environ.get("DEP_URL", "")
spam_n = int(os.environ.get("FAKE_SPAM", "0"))

class H(BaseHTTPRequestHandler):
    def log_message(self, fmt, *args):
        pass
    def do_GET(self):
        if self.path == "/spam":
            for i in range(spam_n):
                print(f"dong log {i:06d} " + "x" * 40, flush=True)
            body = b'{"spammed":true}'
        else:
            body = json.dumps({"ok": True, "dep": dep}).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

HTTPServer(("127.0.0.1", port), H).serve_forever()
"#;

struct TempWorkspace {
    root: PathBuf,
    server_script: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("izumi_hub_sup_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp workspace");
        fs::create_dir_all(root.join("hub")).expect("create hub dir");
        let server_script = root.join("fake_server.py");
        fs::write(&server_script, FAKE_SERVER_PY).expect("write fake_server.py");
        Self {
            root,
            server_script,
        }
    }

    fn path(&self) -> &Path {
        &self.root
    }

    fn http_service(&self, port: u16, extra: Value) -> Value {
        let mut obj = match extra {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        obj.entry("title".to_string())
            .or_insert_with(|| json!("Fake HTTP"));
        obj.entry("kind".to_string())
            .or_insert_with(|| json!("daemon"));
        obj.entry("command".to_string()).or_insert_with(|| {
            json!([
                python_bin(),
                self.server_script.to_string_lossy(),
                port.to_string()
            ])
        });
        obj.entry("port".to_string()).or_insert_with(|| json!(port));
        obj.entry("health".to_string())
            .or_insert_with(|| json!("/health"));
        obj.entry("start_timeout".to_string())
            .or_insert_with(|| json!(15.0));
        Value::Object(obj)
    }

    fn registry(&self, services: Value, extra: Value) -> Registry {
        let mut cfg = match extra {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        cfg.insert("layout".to_string(), json!("workspace"));
        cfg.insert("workspace".to_string(), json!(self.root.to_string_lossy()));
        cfg.insert(
            "state_dir".to_string(),
            json!(self.root.join(".izumi").to_string_lossy()),
        );
        // Disable default services so tests only touch their own services.
        let mut svc_map = serde_json::Map::new();
        for disabled in [
            "aivis",
            "qbank",
            "textts",
            "imeji",
            "imeji_v2",
            "lesson_jobs",
            "opencut",
            "line_cut",
            "blender",
        ] {
            svc_map.insert(disabled.to_string(), json!({ "enabled": false }));
        }
        if let Value::Object(custom) = services {
            for (k, v) in custom {
                svc_map.insert(k, v);
            }
        }
        cfg.insert("services".to_string(), Value::Object(svc_map));
        Registry::from_value(Value::Object(cfg), self.root.join("hub")).expect("build registry")
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind ephemeral port");
    listener.local_addr().expect("local addr").port()
}

fn python_bin() -> String {
    if let Ok(py) = std::env::var("PYTHON") {
        if !py.is_empty() {
            return py;
        }
    }
    if cfg!(windows) {
        "python".to_string()
    } else {
        "python3".to_string()
    }
}

#[tokio::test]
async fn up_status_down() {
    let ws = TempWorkspace::new("up_down");
    let p1 = free_port();
    let p2 = free_port();
    let reg = ws.registry(
        json!({
            "base": ws.http_service(p1, json!({})),
            "app": ws.http_service(p2, json!({
                "depends_on": ["base"],
                "env": { "DEP_URL": "{url}" }
            }))
        }),
        json!({}),
    );
    let sup = Supervisor::new(reg);

    let res = sup.start(&["app"], true, true).await.expect("start app");
    let names: Vec<&str> = res.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["base", "app"]);
    assert!(
        res.iter().all(|r| r.ok && r.action == "started"),
        "unexpected start results: {res:?}"
    );

    let rows: HashMap<String, _> = sup
        .status(&[])
        .await
        .expect("status")
        .into_iter()
        .map(|r| (r.name.clone(), r))
        .collect();
    let app_row = rows.get("app").expect("app status");
    assert_eq!(app_row.state, "up");
    assert!(app_row.managed);
    assert_eq!(
        app_row
            .info
            .as_ref()
            .and_then(|v| v.get("dep"))
            .and_then(Value::as_str),
        Some(format!("http://127.0.0.1:{p2}").as_str())
    );
    let base_pid = rows.get("base").and_then(|r| r.pid).expect("base pid");

    let again = sup.start(&["base"], true, true).await.expect("start again");
    assert_eq!(again[0].action, "running");

    let stopped = sup
        .stop(&["base"], true, Duration::from_secs(5))
        .await
        .expect("stop base");
    let stopped_names: Vec<&str> = stopped.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(stopped_names, vec!["app", "base"]);
    assert!(!sup.pid_alive(base_pid));
    let base_health = health::check(
        sup.registry().get("base").expect("base"),
        Duration::from_secs(1),
    )
    .await;
    assert!(!base_health.up);
}

#[tokio::test]
async fn stop_only_leaves_dependents_running() {
    let ws = TempWorkspace::new("stop_only");
    let p1 = free_port();
    let p2 = free_port();
    let reg = ws.registry(
        json!({
            "base": ws.http_service(p1, json!({})),
            "app": ws.http_service(p2, json!({ "depends_on": ["base"] }))
        }),
        json!({}),
    );
    let sup = Supervisor::new(reg);

    sup.start(&["app"], true, true).await.expect("start app");
    let stopped = sup
        .stop(&["base"], false, Duration::from_secs(5))
        .await
        .expect("stop base only");
    assert_eq!(stopped.len(), 1);
    assert_eq!(stopped[0].name, "base");

    let app_health = health::check(
        sup.registry().get("app").expect("app"),
        Duration::from_secs(1),
    )
    .await;
    assert!(app_health.up);

    let _ = sup.stop(&[], true, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn crash_reports_log_tail_and_soft_dependency() {
    let ws = TempWorkspace::new("crash");
    let p1 = free_port();
    let p2 = free_port();
    let reg = ws.registry(
        json!({
            "base": ws.http_service(p1, json!({ "env": { "FAKE_CRASH": "1" } })),
            "app": ws.http_service(p2, json!({ "depends_on": ["base"] }))
        }),
        json!({}),
    );
    let sup = Supervisor::new(reg);

    let res: HashMap<String, ActionResult> = sup
        .start(&["app"], true, true)
        .await
        .expect("start")
        .into_iter()
        .map(|r| (r.name.clone(), r))
        .collect();

    let base = res.get("base").expect("base result");
    assert!(!base.ok);
    assert!(
        base.detail.contains("boom: cấu hình hỏng"),
        "expected crash tail in detail, got: {}",
        base.detail
    );

    let app = res.get("app").expect("app result");
    assert!(app.ok, "soft dependency should still allow app to start");
    assert!(
        app.detail.contains("phụ thuộc chưa chạy: base"),
        "expected soft dependency warning, got: {}",
        app.detail
    );
    assert_eq!(sup.managed_pid("base"), None);

    let _ = sup.stop(&[], true, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn stop_service_started_by_another_live_process() {
    let ws = TempWorkspace::new("cross_proc");
    let p1 = free_port();
    let reg = ws.registry(json!({ "base": ws.http_service(p1, json!({})) }), json!({}));

    // Simulate another process (e.g. dashboard) starting `base` via a separate Supervisor instance.
    let other_sup = Supervisor::new(reg.clone());
    let started = other_sup
        .start(&["base"], true, true)
        .await
        .expect("other start");
    assert!(started[0].ok, "other start failed: {:?}", started[0]);

    // A brand-new Supervisor instance (different child map) stops `base` using only `.izumi/run/base.json`.
    let this_sup = Supervisor::new(reg);
    let stopped = this_sup
        .stop(&["base"], true, Duration::from_secs(5))
        .await
        .expect("cross-process stop");
    assert!(stopped[0].ok, "stop failed: {:?}", stopped[0]);

    tokio::time::sleep(Duration::from_millis(200)).await;
    let h = health::check(
        this_sup.registry().get("base").expect("base"),
        Duration::from_secs(1),
    )
    .await;
    assert!(!h.up);
    assert_eq!(this_sup.managed_pid("base"), None);
}

#[tokio::test]
async fn missing_repo_returns_missing() {
    let ws = TempWorkspace::new("missing_repo");
    let p1 = free_port();
    let reg = ws.registry(
        json!({ "ghost": ws.http_service(p1, json!({ "repo": "ghost" })) }),
        json!({
            "repos": {
                "ghost": { "path": ws.path().join("khong_co").to_string_lossy() }
            }
        }),
    );
    let sup = Supervisor::new(reg);
    let res = sup
        .start(&["ghost"], true, true)
        .await
        .expect("start ghost");
    assert!(!res[0].ok);
    assert_eq!(res[0].action, "missing");
}

#[tokio::test]
async fn external_service_is_never_spawned() {
    let ws = TempWorkspace::new("external");
    let p1 = free_port();
    let reg = ws.registry(
        json!({
            "ext": {
                "title": "Ext",
                "kind": "external",
                "port": p1,
                "health": "/health"
            }
        }),
        json!({}),
    );
    let sup = Supervisor::new(reg);
    let res = sup.start(&["ext"], true, true).await.expect("start ext");
    assert_eq!(res[0].action, "external");
    assert!(!res[0].ok);
}

#[tokio::test]
async fn running_service_log_rotates() {
    let ws = TempWorkspace::new("log_rot");
    let p1 = free_port();
    let reg = ws.registry(
        json!({
            "spam": ws.http_service(p1, json!({ "env": { "FAKE_SPAM": "2000" } }))
        }),
        json!({ "logs": { "max_mb": 0.05, "keep": 2 } }),
    );
    let sup = Supervisor::new(reg);

    let started = sup.start(&["spam"], true, true).await.expect("start spam");
    assert!(started[0].ok, "spam failed to start: {:?}", started[0]);

    let mut spam_svc = sup.registry().get("spam").expect("spam").clone();
    spam_svc.health = Some("/spam".to_string());
    for _ in 0..3 {
        let h = health::check(&spam_svc, Duration::from_secs(10)).await;
        assert!(h.up, "spam endpoint failed: {h:?}");
    }
    tokio::time::sleep(Duration::from_millis(500)).await;

    let log = sup.log_path("spam");
    assert!(rotated_path(&log, 1).exists(), "expected spam.log.1");
    assert!(!rotated_path(&log, 3).exists(), "spam.log.3 must not exist");
    let max_bytes = (0.05 * 1024.0 * 1024.0) as u64;
    assert!(
        fs::metadata(&log).expect("stat spam.log").len() <= max_bytes,
        "spam.log exceeded rotation limit"
    );
    let last = sup.tail("spam", 1);
    assert!(
        last.first()
            .is_some_and(|line| line.starts_with("dong log 001999")),
        "unexpected last log line: {last:?}"
    );

    let _ = sup.stop(&[], true, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn watchdog_respects_stopped_and_enforces_backoff_limit() {
    let ws = TempWorkspace::new("watchdog");
    let p1 = free_port();
    let reg = ws.registry(
        json!({ "textts": ws.http_service(p1, json!({ "enabled": true })) }),
        json!({}),
    );
    let sup = Supervisor::new(reg);
    fs::create_dir_all(sup.run_dir()).expect("create run_dir");
    let st_path = sup.state_path("textts");

    // 1) desired_state="stopped" -> must never auto-restart
    fs::write(
        &st_path,
        json!({ "pid": 999_999, "desired_state": "stopped" }).to_string(),
    )
    .expect("write stopped state");

    let calls = AtomicUsize::new(0);
    let r0 = sup
        .watchdog_tick_with(
            100.0,
            2,
            300.0,
            &[2.0, 5.0],
            |_| false,
            |svc| {
                calls.fetch_add(1, Ordering::Relaxed);
                async move { ActionResult::new(svc.name, true, "started", "ok") }
            },
        )
        .await;
    assert!(r0.is_empty());
    assert_eq!(calls.load(Ordering::Relaxed), 0);

    // 2) desired_state="running" with dead PID -> restart with backoff 2s, 5s, max_retries=2
    fs::write(
        &st_path,
        json!({ "pid": 999_999, "desired_state": "running" }).to_string(),
    )
    .expect("write running state");

    // Attempt 1 at t=100
    let r1 = sup
        .watchdog_tick_with(
            100.0,
            2,
            300.0,
            &[2.0, 5.0],
            |_| false,
            |svc| {
                calls.fetch_add(1, Ordering::Relaxed);
                async move { ActionResult::new(svc.name, true, "started", "ok") }
            },
        )
        .await;
    assert_eq!(r1.len(), 1);
    assert_eq!(r1[0].action, "started");

    // Still inside backoff (t=101 < 100 + 5? Wait: len(hist)==1 -> delay = backoffs[1] = 5.0, t=101 < 105) -> skipped
    let r_skip = sup
        .watchdog_tick_with(
            101.0,
            2,
            300.0,
            &[2.0, 5.0],
            |_| false,
            |svc| {
                calls.fetch_add(1, Ordering::Relaxed);
                async move { ActionResult::new(svc.name, true, "started", "ok") }
            },
        )
        .await;
    assert!(r_skip.is_empty());

    // Attempt 2 at t=106 -> runs
    let r2 = sup
        .watchdog_tick_with(
            106.0,
            2,
            300.0,
            &[2.0, 5.0],
            |_| false,
            |svc| {
                calls.fetch_add(1, Ordering::Relaxed);
                async move { ActionResult::new(svc.name, true, "started", "ok") }
            },
        )
        .await;
    assert_eq!(r2.len(), 1);
    assert_eq!(calls.load(Ordering::Relaxed), 2);

    // Attempt 3 at t=120 -> exceeds max_retries=2 -> watchdog_exhausted
    let r3 = sup
        .watchdog_tick_with(
            120.0,
            2,
            300.0,
            &[2.0, 5.0],
            |_| false,
            |svc| {
                calls.fetch_add(1, Ordering::Relaxed);
                async move { ActionResult::new(svc.name, true, "started", "ok") }
            },
        )
        .await;
    assert_eq!(r3.len(), 1);
    assert_eq!(r3[0].action, "watchdog_exhausted");
    assert_eq!(
        sup.read_raw_state("textts")
            .and_then(|v| v
                .get("desired_state")
                .and_then(Value::as_str)
                .map(ToString::to_string))
            .as_deref(),
        Some("watchdog_exhausted")
    );
}
