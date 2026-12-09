//! Parity tests for Chặng 6.5c (`hub/tests/test_server.py` — 8/8 cases).

use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::net::TcpListener as StdTcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use izumi_hub::pipeline;
use izumi_hub::registry::Registry;
use izumi_hub::server::{build_dashboard_router, is_loopback, mcp_config, serve, DashboardState};
use izumi_hub::supervisor::Supervisor;
use serde_json::{json, Value};
use tower::ServiceExt;

static COUNTER: AtomicU64 = AtomicU64::new(0);

const FAKE_JOBS_HTTP_PY: &str = r#"
import http.server, json, sys
sys.stdout.reconfigure(encoding="utf-8")

port = int(sys.argv[1])
print(f"listening on 127.0.0.1:{port}", flush=True)

class H(http.server.BaseHTTPRequestHandler):
    def _send(self, code, data):
        raw = json.dumps(data).encode("utf-8")
        self.send_response(code)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def do_GET(self):
        if self.path == "/health":
            self._send(200, {"ok": True})
        elif self.path == "/jobs/summary":
            self._send(404, {"error": "not found"})
        elif self.path == "/jobs":
            self._send(200, [
                {"id": "j1", "status": "awaiting_approval", "spec": {"name": "bai1"}},
                {"id": "j2", "status": "running", "spec": {"name": "bai2"}},
            ])
        elif self.path == "/quota":
            self._send(200, {"used": 1600, "remaining": 8400})
        else:
            self._send(404, {"error": "unknown"})

    def do_POST(self):
        n = int(self.headers.get("Content-Length") or 0)
        raw = self.rfile.read(n) if n else b"{}"
        body = json.loads(raw.decode("utf-8"))
        self._send(200, {"echo": body, "auth": self.headers.get("Authorization")})

    def log_message(self, *args):
        pass

http.server.HTTPServer(("127.0.0.1", port), H).serve_forever()
"#;

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("izumi_hub_srv_{label}_{}_{id}", std::process::id()));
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

fn free_port() -> u16 {
    let listener = StdTcpListener::bind("127.0.0.1:0").expect("bind free port");
    listener.local_addr().expect("local_addr").port()
}

fn make_hub(
    label: &str,
    token: Option<&str>,
) -> (TempDir, Registry, Arc<DashboardState>, axum::Router) {
    let tmp = TempDir::new(label);
    let repo_dir = tmp.path().join("fake");
    fs::create_dir_all(&repo_dir).expect("mkdir fake");
    fs::write(repo_dir.join("jobs_svc.py"), FAKE_JOBS_HTTP_PY).expect("write jobs_svc.py");

    let svc_port = free_port();
    let cfg = json!({
        "workspace": tmp.path().to_string_lossy(),
        "state_dir": tmp.path().join("state").to_string_lossy(),
        "repos": {
            "fake": { "title": "Fake", "candidates": ["fake"] }
        },
        "services": {
            "lesson_jobs": {
                "title": "Jobs",
                "kind": "daemon",
                "repo": "fake",
                "command": ["{python}", "jobs_svc.py", "{port}"],
                "port": svc_port,
                "health": "/health",
                "depends_on": [],
                "start_timeout": 15.0
            },
            "textts": { "enabled": false },
            "imeji": { "enabled": false }
        }
    });
    let reg = Registry::from_value(cfg, tmp.path().join("hub")).expect("build registry");
    let sup = Supervisor::new(reg.clone());
    let allowed = HashSet::from(["127.0.0.1:8700".to_string(), "localhost:8700".to_string()]);
    let state = Arc::new(DashboardState::new(
        reg.clone(),
        sup,
        token.map(ToString::to_string),
        allowed,
    ));
    let app = build_dashboard_router(Arc::clone(&state));
    (tmp, reg, state, app)
}

async fn call_app(
    app: &axum::Router,
    method: &str,
    path: &str,
    body: Option<Value>,
    extra_headers: &[(&str, &str)],
) -> (StatusCode, String) {
    let mut builder = Request::builder().method(method).uri(path);
    let has_host = extra_headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("host"));
    if !has_host {
        builder = builder.header("Host", "127.0.0.1:8700");
    }
    let has_csrf = extra_headers
        .iter()
        .any(|(k, _)| k.eq_ignore_ascii_case("x-izumi"));
    if method != "GET" && !has_csrf {
        builder = builder.header("X-Izumi", "1");
    }
    for &(k, v) in extra_headers {
        builder = builder.header(k, v);
    }
    let payload = match body {
        Some(v) => Body::from(v.to_string()),
        None => Body::empty(),
    };
    let req = builder.body(payload).expect("build request");
    let resp = app.clone().oneshot(req).await.expect("oneshot");
    let status = resp.status();
    let bytes = resp
        .into_body()
        .collect()
        .await
        .expect("collect body")
        .to_bytes();
    (status, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn test_dashboard_and_health() {
    let (_tmp, _reg, _st, app) = make_hub("dash_health", None);
    let (code, page) = call_app(&app, "GET", "/", None, &[]).await;
    assert_eq!(code, StatusCode::OK);
    assert!(page.contains("Izumi"));

    let (hcode, hbody) = call_app(&app, "GET", "/api/health", None, &[]).await;
    assert_eq!(hcode, StatusCode::OK);
    let parsed: Value = serde_json::from_str(&hbody).expect("health json");
    assert_eq!(parsed["ok"], json!(true));
}

#[tokio::test]
async fn test_lifecycle_overview_and_proxy() {
    let (_tmp, reg, state, app) = make_hub("lifecycle", None);
    pipeline::clear_no_summary_cache();

    let (code, body) = call_app(
        &app,
        "POST",
        "/api/services/lesson_jobs/start",
        Some(json!({})),
        &[],
    )
    .await;
    assert_eq!(code, StatusCode::OK, "start failed: {body}");
    let start_res: Value = serde_json::from_str(&body).expect("start json");
    assert_eq!(start_res["results"][0]["ok"], json!(true));

    let (scode, sbody) = call_app(&app, "GET", "/api/status", None, &[]).await;
    assert_eq!(scode, StatusCode::OK);
    let srows: Vec<Value> = serde_json::from_str(&sbody).expect("status json");
    let by_name: BTreeMap<String, Value> = srows
        .into_iter()
        .filter_map(|r| {
            let n = r.get("name")?.as_str()?.to_string();
            Some((n, r))
        })
        .collect();
    assert_eq!(by_name["lesson_jobs"]["state"], json!("up"));

    let (ocode, obody) = call_app(&app, "GET", "/api/overview", None, &[]).await;
    assert_eq!(ocode, StatusCode::OK);
    let ov_root: Value = serde_json::from_str(&obody).expect("overview json");
    let ov = &ov_root["lesson_jobs"];
    assert_eq!(ov["available"], json!(true));
    assert_eq!(
        ov["counts"],
        json!({ "awaiting_approval": 1, "running": 1 })
    );
    assert_eq!(ov["active"], json!(1));
    assert_eq!(ov["attention"][0]["name"], json!("bai1"));
    assert_eq!(ov["youtube_quota"]["remaining"], json!(8400));

    let (qcode, qbody) = call_app(&app, "GET", "/svc/lesson_jobs/quota", None, &[]).await;
    assert_eq!(qcode, StatusCode::OK);
    let qjson: Value = serde_json::from_str(&qbody).expect("quota json");
    assert_eq!(qjson["used"], json!(1600));

    let (pcode, pbody) = call_app(
        &app,
        "POST",
        "/svc/lesson_jobs/jobs/x/retry",
        Some(json!({ "force": true })),
        &[
            ("X-Service-Authorization", "Bearer abc"),
            ("Authorization", "Bearer hub-only"),
        ],
    )
    .await;
    assert_eq!(pcode, StatusCode::OK);
    let pjson: Value = serde_json::from_str(&pbody).expect("proxy json");
    assert_eq!(
        pjson,
        json!({ "echo": { "force": true }, "auth": "Bearer abc" })
    );

    let (lcode, lbody) = call_app(&app, "GET", "/api/logs/lesson_jobs?lines=5", None, &[]).await;
    assert_eq!(lcode, StatusCode::OK);
    let ljson: Value = serde_json::from_str(&lbody).expect("logs json");
    let lines = ljson["lines"].as_array().expect("lines array");
    assert!(lines.iter().any(|ln| {
        ln.as_str()
            .is_some_and(|s| s.contains("izumi start") || s.contains("listening"))
    }));

    let (stop_code, stop_body) = call_app(
        &app,
        "POST",
        "/api/services/lesson_jobs/stop",
        Some(json!({})),
        &[],
    )
    .await;
    assert_eq!(stop_code, StatusCode::OK);
    let stop_json: Value = serde_json::from_str(&stop_body).expect("stop json");
    assert_eq!(stop_json["results"][0]["action"], json!("stopped"));
    assert_eq!(
        pipeline::lesson_jobs(&reg, 8).await["available"],
        json!(false)
    );

    let _ = state.sup.stop(&[], false, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn test_csrf_and_host_guards() {
    let (_tmp, _reg, _st, app) = make_hub("guards", None);

    // POST without X-Izumi header -> 403
    let req = Request::builder()
        .method("POST")
        .uri("/api/up")
        .header("Host", "127.0.0.1:8700")
        .body(Body::from("{}"))
        .expect("req");
    let resp = app.clone().oneshot(req).await.expect("oneshot");
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // Evil Host header -> 403
    let (code, _) = call_app(
        &app,
        "GET",
        "/api/status",
        None,
        &[("Host", "evil.example:80")],
    )
    .await;
    assert_eq!(code, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_errors() {
    let (_tmp, _reg, _st, app) = make_hub("errors", None);
    let (c1, _) = call_app(&app, "GET", "/api/logs/khong_co", None, &[]).await;
    assert_eq!(c1, StatusCode::BAD_REQUEST);

    let (c2, _) = call_app(
        &app,
        "POST",
        "/api/up",
        Some(json!({ "services": "x" })),
        &[],
    )
    .await;
    assert_eq!(c2, StatusCode::BAD_REQUEST);

    let (c3, _) = call_app(&app, "GET", "/khong-co", None, &[]).await;
    assert_eq!(c3, StatusCode::NOT_FOUND);

    let (c4, body4) = call_app(&app, "GET", "/api/mcp-config", None, &[]).await;
    assert_eq!(c4, StatusCode::OK);
    let j4: Value = serde_json::from_str(&body4).expect("mcp-config json");
    assert!(j4["claude_code"]
        .as_str()
        .is_some_and(|s| s.contains("claude mcp add izumi")));
}

#[tokio::test]
async fn test_management_endpoints() {
    let (_tmp, _reg, _st, app) = make_hub("mgmt", None);

    let (c1, b1) = call_app(&app, "GET", "/api/contracts?scan=0", None, &[]).await;
    assert_eq!(c1, StatusCode::OK);
    let j1: Value = serde_json::from_str(&b1).expect("contracts json");
    assert!(j1.get("summary").is_some() && j1.get("findings").is_some());

    let (c2, b2) = call_app(&app, "GET", "/api/machine", None, &[]).await;
    assert_eq!(c2, StatusCode::OK);
    let j2: Value = serde_json::from_str(&b2).expect("machine json");
    assert!(j2.get("links").is_some() && j2.get("secrets").is_some() && j2.get("data").is_some());

    let (c3, b3) = call_app(&app, "GET", "/api/lessons", None, &[]).await;
    assert_eq!(c3, StatusCode::OK);
    let j3: Value = serde_json::from_str(&b3).expect("lessons json");
    assert!(j3.get("rows").is_some());

    let (c4, b4) = call_app(&app, "GET", "/api/assets", None, &[]).await;
    assert_eq!(c4, StatusCode::OK);
    let j4: Value = serde_json::from_str(&b4).expect("assets json");
    assert!(j4.get("items").is_some());

    let (c5, _) = call_app(
        &app,
        "GET",
        "/api/assets/file?path=../secret.txt",
        None,
        &[],
    )
    .await;
    assert_eq!(c5, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_token_required() {
    let (_tmp, _reg, _st, app) = make_hub("token", Some("bi-mat"));

    let (c1, _) = call_app(&app, "GET", "/api/status", None, &[]).await;
    assert_eq!(c1, StatusCode::UNAUTHORIZED);

    let (c2, _) = call_app(
        &app,
        "GET",
        "/api/status",
        None,
        &[("Authorization", "Bearer bi-mat")],
    )
    .await;
    assert_eq!(c2, StatusCode::OK);

    let (c3, _) = call_app(&app, "GET", "/", None, &[]).await;
    assert_eq!(c3, StatusCode::OK);
}

#[tokio::test]
async fn test_refuses_public_bind_without_token() {
    assert!(is_loopback("127.0.0.1") && is_loopback("localhost") && is_loopback("::1"));
    assert!(!is_loopback("0.0.0.0"));

    let tmp = TempDir::new("public_bind");
    let reg = Registry::from_value(json!({ "services": {} }), tmp.path().join("hub")).expect("reg");
    let rc = serve(reg, "0.0.0.0", free_port(), None).await;
    assert_eq!(rc, 2);
}

#[test]
fn test_mcp_config_shape() {
    let tmp = TempDir::new("mcp_shape");
    let reg = Registry::from_value(json!({}), tmp.path().join("hub")).expect("reg");
    let cfg = mcp_config(&reg);
    assert_eq!(
        cfg["claude_desktop"]["mcpServers"]["izumi"]["command"],
        json!("izumi")
    );
    assert_eq!(
        cfg["claude_desktop"]["mcpServers"]["izumi"]["args"],
        json!([
            "hub",
            "mcp",
            "--hub-root",
            tmp.path().join("hub").to_string_lossy().as_ref()
        ])
    );
    assert!(cfg["claude_desktop"]["mcpServers"]["izumi"]["env"]
        .get("PYTHONPATH")
        .is_none());
    let cli_cmd = cfg["claude_code"].as_str().expect("claude_code string");
    assert!(cli_cmd.contains(" hub mcp --hub-root "));
    assert!(!cli_cmd.contains("-m izumi"));
    assert!(!cli_cmd.contains("PYTHONPATH"));
}

#[tokio::test]
async fn test_proxy_rejects_crlf_injection() {
    let (_tmp, _reg, _state, app) = make_hub("proxy_crlf", None);
    let (code, body) = call_app(
        &app,
        "GET",
        "/svc/lesson_jobs/quota%0d%0aX-Injected:%201",
        None,
        &[],
    )
    .await;
    assert_eq!(code, StatusCode::BAD_REQUEST, "path crlf body: {body}");

    let (qcode, qbody) = call_app(
        &app,
        "GET",
        "/svc/lesson_jobs/quota?a=1%0aX-Injected:1",
        None,
        &[],
    )
    .await;
    assert_eq!(qcode, StatusCode::BAD_REQUEST, "query crlf body: {qbody}");
}
