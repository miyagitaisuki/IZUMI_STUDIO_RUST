//! Parity tests for Chặng 6.5b (`hub/tests/test_mcp_gateway.py` + `test_phase0.py` MCP profiles — 8/8 cases).

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use izumi_hub::mcp_gateway::{serve_stdio, Gateway};
use izumi_hub::registry::{Registry, RegistryError};
use izumi_hub::supervisor::Supervisor;
use serde_json::{json, Map, Value};
use tokio::io::BufReader;

static COUNTER: AtomicU64 = AtomicU64::new(0);

const FAKE_MCP_PY: &str = r#"
import json, sys
sys.stdin.reconfigure(encoding="utf-8")
sys.stdout.reconfigure(encoding="utf-8")

for line in sys.stdin:
    line = line.strip()
    if not line:
        continue
    msg = json.loads(line)
    rid = msg.get("id")
    method = msg.get("method")
    if rid is None:
        continue
    if method == "initialize":
        res = {"protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": {"name": "fake"}}
    elif method == "tools/list":
        res = {"tools": [
            {"name": "fake_hello", "description": "say hi", "inputSchema": {"type": "object"}},
            {"name": "publish_now", "description": "danger", "inputSchema": {"type": "object"}},
            {"name": "other_tool", "description": "other", "inputSchema": {"type": "object"}},
        ]}
    elif method == "tools/call":
        p = msg.get("params") or {}
        tname = p.get("name", "")
        who = (p.get("arguments") or {}).get("who", "world")
        res = {"content": [{"type": "text", "text": f"hello {who} via {tname}"}], "isError": False}
    else:
        res = {}
    sys.stdout.write(json.dumps({"jsonrpc": "2.0", "id": rid, "result": res}) + "\n")
    sys.stdout.flush()
"#;

const FAKE_HTTP_PY: &str = r#"
import http.server, json, sys

port = int(sys.argv[1])

class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.end_headers()
        self.wfile.write(json.dumps({"ok": True}).encode())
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
            std::env::temp_dir().join(format!("izumi_hub_mcp_{label}_{}_{id}", std::process::id()));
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
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind free port");
    listener.local_addr().expect("local_addr").port()
}

fn make_gateway_registry(tmp: &TempDir, extra_mcp: Option<Value>) -> Registry {
    let fake_repo = tmp.path().join("fake");
    fs::create_dir_all(&fake_repo).expect("mkdir fake");
    fs::write(fake_repo.join("mcp.py"), FAKE_MCP_PY).expect("write mcp.py");
    fs::write(fake_repo.join("http_svc.py"), FAKE_HTTP_PY).expect("write http_svc.py");

    let port = free_port();
    let mut cfg = json!({
        "workspace": tmp.path().to_string_lossy(),
        "state_dir": tmp.path().join("state").to_string_lossy(),
        "repos": {
            "fake": { "title": "Fake", "candidates": ["fake"] }
        },
        "services": {
            "fake": {
                "title": "Fake",
                "kind": "daemon",
                "repo": "fake",
                "command": ["{python}", "http_svc.py", "{port}"],
                "port": port,
                "health": "/health",
                "start_timeout": 15.0,
                "mcp": { "command": ["{python}", "mcp.py"] }
            },
            "broken": {
                "title": "Broken",
                "kind": "tool",
                "repo": "fake",
                "mcp": { "command": ["khong-co-lenh-nay"] }
            }
        }
    });
    if let Some(mcp_val) = extra_mcp {
        cfg["mcp"] = mcp_val;
    }
    Registry::from_value(cfg, tmp.path().join("hub")).expect("build registry")
}

#[tokio::test]
async fn test_aggregates_namespaces_and_filters() {
    let tmp = TempDir::new("aggregates");
    let reg = make_gateway_registry(&tmp, None);
    let mut gw = Gateway::new(reg, None).expect("gateway");

    let names: BTreeSet<String> = gw
        .list_tools()
        .await
        .into_iter()
        .filter_map(|t| {
            t.get("name")
                .and_then(Value::as_str)
                .map(ToString::to_string)
        })
        .collect();
    assert!(names.contains("fake__hello"));
    assert!(names.contains("izumi_status"));
    assert!(!names.contains("fake__publish_now"));

    let state = gw.mcp_state();
    assert_eq!(state["fake"]["hidden"], json!(["publish_now"]));
    assert!(state["broken"]["error"]
        .as_str()
        .is_some_and(|e| e.contains("khong-co-lenh-nay")));

    gw.close().await;
}

#[tokio::test]
async fn test_call_autostarts_daemon() {
    let tmp = TempDir::new("autostart");
    let reg = make_gateway_registry(&tmp, None);
    let sup = Supervisor::new(reg.clone());
    let mut gw = Gateway::new(reg, None).expect("gateway");

    let mut args = Map::new();
    args.insert("who".to_string(), json!("Izumi"));
    let res = gw.call_tool("fake__hello", args).await;
    assert_eq!(res["isError"], json!(false), "unexpected error: {res}");
    assert_eq!(
        res["content"][0]["text"],
        json!("hello Izumi via fake_hello")
    );
    assert!(sup.managed_pid("fake").is_some());

    gw.close().await;
    let _ = sup.stop(&[], false, Duration::from_secs(5)).await;
}

#[tokio::test]
async fn test_denied_and_unknown() {
    let tmp = TempDir::new("denied_unknown");
    let reg = make_gateway_registry(&tmp, None);
    let mut gw = Gateway::new(reg, None).expect("gateway");

    let denied = gw.call_tool("fake__publish_now", Map::new()).await;
    assert_eq!(denied["isError"], json!(true));
    assert!(denied["content"][0]["text"]
        .as_str()
        .is_some_and(|s| s.contains("bị chặn")));

    let unknown = gw.call_tool("fake__khong_co", Map::new()).await;
    assert_eq!(unknown["isError"], json!(true));

    gw.close().await;
}

#[tokio::test]
async fn test_hub_tool() {
    let tmp = TempDir::new("hub_tool");
    let reg = make_gateway_registry(&tmp, None);
    let mut gw = Gateway::new(reg, None).expect("gateway");

    let res = gw.call_tool("izumi_status", Map::new()).await;
    let text = res["content"][0]["text"].as_str().expect("status text");
    let data: Value = serde_json::from_str(text).expect("parse status json");
    let names: Vec<&str> = data["services"]
        .as_array()
        .expect("services array")
        .iter()
        .filter_map(|s| s.get("name").and_then(Value::as_str))
        .collect();
    assert!(names.contains(&"fake"));
    assert!(names.contains(&"broken"));

    gw.close().await;
}

#[tokio::test]
async fn test_stdio_protocol() {
    let tmp = TempDir::new("stdio");
    let reg = make_gateway_registry(&tmp, None);
    let msgs = vec![
        json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05"}}),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        json!({"jsonrpc": "2.0", "id": 2, "method": "ping"}),
        json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "izumi_repos", "arguments": {}}}),
        json!({"jsonrpc": "2.0", "id": 4, "method": "khong/co"}),
    ];
    let mut input = msgs
        .into_iter()
        .map(|m| m.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    input.push_str("\nnot json\n");

    let mut out_buf: Vec<u8> = Vec::new();
    serve_stdio(reg, BufReader::new(input.as_bytes()), &mut out_buf, None)
        .await
        .expect("serve_stdio");

    let out_str = String::from_utf8(out_buf).expect("utf8");
    let mut replies: BTreeMap<Option<i64>, Value> = BTreeMap::new();
    for line in out_str.lines() {
        let val: Value = serde_json::from_str(line).expect("parse reply");
        let id = val.get("id").and_then(Value::as_i64);
        replies.insert(id, val);
    }

    assert_eq!(
        replies[&Some(1)]["result"]["protocolVersion"],
        json!("2024-11-05")
    );
    assert_eq!(replies[&Some(2)]["result"], json!({}));
    assert_eq!(replies[&Some(3)]["result"]["isError"], json!(false));
    assert_eq!(replies[&Some(4)]["error"]["code"], json!(-32601));
    assert_eq!(replies[&None]["error"]["code"], json!(-32700));
}

#[tokio::test]
async fn test_profiles_filter_tools() {
    let tmp = TempDir::new("profiles");
    let reg = make_gateway_registry(
        &tmp,
        Some(json!({
            "profiles": {
                "chi_hello": { "services": ["fake"], "allow": { "fake": ["hello"] } },
                "trong": { "services": [] }
            }
        })),
    );

    let mut gw_full = Gateway::new(reg.clone(), None).expect("full gw");
    let full_names: BTreeSet<String> = gw_full
        .list_tools()
        .await
        .into_iter()
        .filter_map(|t| {
            t.get("name")
                .and_then(Value::as_str)
                .map(ToString::to_string)
        })
        .collect();
    assert!(full_names.contains("fake__hello"));
    assert!(full_names.contains("izumi_capacity"));
    gw_full.close().await;

    let mut gw_hello = Gateway::new(reg.clone(), Some("chi_hello")).expect("hello gw");
    let hello_non_hub: BTreeSet<String> = gw_hello
        .list_tools()
        .await
        .into_iter()
        .filter_map(|t| {
            t.get("name")
                .and_then(Value::as_str)
                .map(ToString::to_string)
        })
        .filter(|n| !n.starts_with("izumi_"))
        .collect();
    assert_eq!(
        hello_non_hub,
        ["fake__hello".to_string()].into_iter().collect()
    );
    gw_hello.close().await;

    let mut gw_empty = Gateway::new(reg, Some("trong")).expect("empty gw");
    let empty_names: Vec<String> = gw_empty
        .list_tools()
        .await
        .into_iter()
        .filter_map(|t| {
            t.get("name")
                .and_then(Value::as_str)
                .map(ToString::to_string)
        })
        .collect();
    assert!(empty_names.iter().all(|n| n.starts_with("izumi_")));
    assert!(gw_empty.child_names().is_empty());

    let blocked = gw_empty.call_tool("fake__hello", Map::new()).await;
    assert!(blocked["content"][0]["text"]
        .as_str()
        .is_some_and(|s| s.contains("không có trong hồ sơ")));
    gw_empty.close().await;
}

#[test]
fn test_unknown_profile() {
    let tmp = TempDir::new("unknown_profile");
    let reg = make_gateway_registry(&tmp, None);
    let err = match Gateway::new(reg, Some("khong_co")) {
        Ok(_) => panic!("expected unknown profile error"),
        Err(e) => e,
    };
    assert!(matches!(err, RegistryError::UnknownMcpProfile { .. }));
}

#[test]
fn test_default_profiles_exist() {
    let tmp = TempDir::new("default_profiles");
    let reg = Registry::from_value(json!({}), tmp.path().join("hub")).expect("default reg");
    let names: BTreeSet<String> = reg.mcp_profile_names().into_iter().collect();
    let expected: BTreeSet<String> = ["full", "video", "voice", "assets", "ops"]
        .into_iter()
        .map(ToString::to_string)
        .collect();
    assert_eq!(names, expected);
    let ops = reg.mcp_profile(Some("ops")).expect("ops profile");
    assert!(ops.services.is_empty());
}
