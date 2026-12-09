//! Hub dashboard, control API, and reverse proxy (`axum` server, default port 8700).
//!
//! Ports `hub/izumi/server.py` to Rust: serves the embedded dashboard HTML, enforces
//! `Host` allowlist + `X-Izumi: 1` CSRF guard + constant-time Bearer token auth, and
//! proxies `/svc/<service>/<path>` without leaking Hub credentials.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::net::{IpAddr, SocketAddr};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::{OriginalUri, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::any;
use axum::Router;
use serde_json::{json, Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

use crate::commands::Catalog;
use crate::registry::{Registry, RegistryError};
use crate::supervisor::Supervisor;
use crate::{capacity, contracts, doctor, lessons, pipeline, repos};

const DASHBOARD_HTML: &str = include_str!("../assets/dashboard.html");
const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");

const ASSET_EXTS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "svg"];
const MAX_PROXY_RESPONSE_BYTES: usize = 64 * 1024 * 1024;
const DEFAULT_PROFILE_NAMES: &[&str] = &["full", "video", "voice", "assets", "ops"];

const HOP_HEADERS: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailers",
    "transfer-encoding",
    "upgrade",
    "host",
    "content-length",
    "x-izumi",
    "authorization",
];

struct CachedOverview {
    value: Option<Value>,
    at: Option<Instant>,
    expires: Option<Instant>,
    took_ms: u64,
}

/// Shared state backing the `axum` dashboard and control server.
pub struct DashboardState {
    pub reg: Registry,
    pub sup: Supervisor,
    pub token: Option<String>,
    pub allowed_hosts: HashSet<String>,
    action_lock: Mutex<()>,
    overview_cache: Mutex<CachedOverview>,
    catalog: Mutex<Option<Catalog>>,
}

impl DashboardState {
    /// Creates a new [`DashboardState`] with the given security policy.
    #[must_use]
    pub fn new(
        reg: Registry,
        sup: Supervisor,
        token: Option<String>,
        allowed_hosts: HashSet<String>,
    ) -> Self {
        Self {
            reg,
            sup,
            token,
            allowed_hosts: allowed_hosts
                .into_iter()
                .map(|h| h.to_ascii_lowercase())
                .collect(),
            action_lock: Mutex::new(()),
            overview_cache: Mutex::new(CachedOverview {
                value: None,
                at: None,
                expires: None,
                took_ms: 0,
            }),
            catalog: Mutex::new(None),
        }
    }

    async fn get_overview(&self, fresh: bool) -> (Value, Value) {
        let mut guard = self.overview_cache.lock().await;
        let now = Instant::now();
        let expired = guard.expires.is_none_or(|e| now >= e);
        if fresh || guard.value.is_none() || expired {
            let t0 = Instant::now();
            let val = pipeline::overview(&self.reg).await;
            let took = t0.elapsed();
            let at = Instant::now();
            let ttl_s = (took.as_secs_f64() * 10.0).clamp(4.0, 60.0);
            guard.value = Some(val);
            guard.at = Some(at);
            guard.expires = Some(at + Duration::from_secs_f64(ttl_s));
            guard.took_ms = (took.as_secs_f64() * 1000.0).round() as u64;
        }
        let at = guard.at.unwrap_or(now);
        let expires = guard.expires.unwrap_or(at);
        let age_s = ((at.elapsed().as_secs_f64()) * 10.0).round() / 10.0;
        let ttl_s = ((expires.saturating_duration_since(at).as_secs_f64()) * 10.0).round() / 10.0;
        let meta = json!({
            "age_s": age_s,
            "ttl_s": ttl_s,
            "took_ms": guard.took_ms
        });
        // CLONE_REASON: return owned overview snapshot while retaining cache entry
        let val = guard.value.clone().unwrap_or_else(|| json!({}));
        (val, meta)
    }
}

/// Returns `true` when `host` refers to a loopback address (`127.0.0.1`, `::1`, `localhost`).
#[must_use]
pub fn is_loopback(host: &str) -> bool {
    let trimmed = host.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("localhost") {
        return true;
    }
    trimmed
        .trim_start_matches('[')
        .trim_end_matches(']')
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback())
}

pub(crate) fn resolve_izumi_bin() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| {
            let stem = p.file_stem()?.to_str()?;
            if stem.eq_ignore_ascii_case("izumi") {
                Some(p.to_string_lossy().into_owned())
            } else {
                None
            }
        })
        .unwrap_or_else(|| "izumi".to_string())
}

/// Builds the MCP client configuration snippets for Claude Code and Claude Desktop.
#[must_use]
pub fn mcp_config(reg: &Registry) -> Value {
    let izumi_bin = resolve_izumi_bin();
    let hub_root = reg.hub_root().to_string_lossy().into_owned();
    let mut env = BTreeMap::new();
    if let Ok(cfg) = std::env::var("IZUMI_CONFIG") {
        if !cfg.is_empty() {
            env.insert("IZUMI_CONFIG".to_string(), cfg);
        }
    }

    let flags: String = env
        .iter()
        .map(|(k, v)| format!("-e {k}=\"{v}\""))
        .collect::<Vec<_>>()
        .join(" ");
    let flag_part = if flags.is_empty() {
        String::new()
    } else {
        format!(" {flags}")
    };

    let mut profile_names: BTreeSet<String> = DEFAULT_PROFILE_NAMES
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    if let Some(extra) = reg
        .config()
        .get("mcp")
        .and_then(|m| m.get("profiles"))
        .and_then(Value::as_object)
    {
        for k in extra.keys() {
            // CLONE_REASON: include user-defined MCP profile name in mcp_config
            profile_names.insert(k.clone());
        }
    }

    let mut profiles = Map::new();
    let mut full_cmd = String::new();
    for name in &profile_names {
        let Ok(prof) = reg.mcp_profile(Some(name)) else {
            continue;
        };
        let suffix = if name == "full" {
            String::new()
        } else {
            format!(" --profile {name}")
        };
        let server = if name == "full" {
            "izumi".to_string()
        } else {
            format!("izumi-{name}")
        };
        let cmd = format!(
            "claude mcp add {server}{flag_part} -- \
             \"{izumi_bin}\" hub mcp --hub-root \"{hub_root}\"{suffix}"
        );
        if name == "full" {
            // CLONE_REASON: expose full profile CLI command at top level of mcp_config
            full_cmd = cmd.clone();
        }
        // CLONE_REASON: insert profile metadata into mcp_config profiles map
        let key = name.clone();
        profiles.insert(
            key,
            json!({
                "description": prof.description,
                "services": prof.services,
                "claude_code": cmd
            }),
        );
    }

    json!({
        "claude_code": full_cmd,
        "claude_desktop": {
            "mcpServers": {
                "izumi": {
                    "command": izumi_bin,
                    "args": ["hub", "mcp", "--hub-root", hub_root],
                    "env": env
                }
            }
        },
        "profiles": Value::Object(profiles)
    })
}

/// Validates bind host and token policy (`0` if allowed, `2` if public bind lacks token).
#[must_use]
pub fn validate_bind(host: &str, token: Option<&str>) -> i32 {
    if !is_loopback(host) && token.is_none_or(str::is_empty) {
        return 2;
    }
    0
}

/// Builds the full `axum::Router` for the Hub dashboard, control API, and `/svc/*` proxy.
pub fn build_dashboard_router(state: Arc<DashboardState>) -> Router {
    Router::new()
        .route("/", any(dispatch))
        .route("/{*rest}", any(dispatch))
        .with_state(state)
}

/// Binds and serves the Hub dashboard server on `host:port`, returning exit code `2` when
/// refusing a non-loopback bind without `IZUMI_TOKEN`.
pub async fn serve(reg: Registry, host: &str, port: u16, token: Option<String>) -> i32 {
    if validate_bind(host, token.as_deref()) != 0 {
        tracing::error!(
            %host,
            "Từ chối nghe {host}: ngoài 127.0.0.1 phải đặt IZUMI_TOKEN."
        );
        return 2;
    }
    let mut allowed = HashSet::from([
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ]);
    if !is_loopback(host) {
        allowed.insert(format!("{host}:{port}").to_ascii_lowercase());
        if let Ok(extra) = std::env::var("IZUMI_ALLOWED_HOSTS") {
            for item in extra.split(',') {
                let h = item.trim().to_ascii_lowercase();
                if !h.is_empty() {
                    allowed.insert(h);
                }
            }
        }
    }

    let addr_str = format!("{host}:{port}");
    let Ok(addr) = addr_str.parse::<SocketAddr>() else {
        tracing::error!(%addr_str, "Invalid bind address");
        return 2;
    };
    let Ok(listener) = TcpListener::bind(addr).await else {
        tracing::error!(%addr, "Failed to bind dashboard listener");
        return 1;
    };

    // CLONE_REASON: pass owned Registry to Supervisor
    let sup_reg = reg.clone();
    let state = Arc::new(DashboardState::new(
        reg,
        Supervisor::new(sup_reg),
        token,
        allowed,
    ));
    let app = build_dashboard_router(state);
    if axum::serve(listener, app).await.is_err() {
        return 1;
    }
    0
}

async fn dispatch(
    State(state): State<Arc<DashboardState>>,
    method: Method,
    OriginalUri(uri): OriginalUri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let raw_path = uri.path();
    let parts: Vec<String> = raw_path
        .split('/')
        .filter(|seg| !seg.is_empty())
        .map(percent_decode)
        .collect();

    if method == Method::GET && (parts.is_empty() || parts == ["index.html"]) {
        if let Err(resp) = check_guards(&state, &method, &headers, false) {
            return resp;
        }
        return html_response(StatusCode::OK, DASHBOARD_HTML);
    }

    if let Err(resp) = check_guards(&state, &method, &headers, true) {
        return resp;
    }

    if parts.first().map(String::as_str) == Some("svc") && parts.len() >= 2 {
        let raw_rest = extract_raw_proxy_tail(raw_path);
        return handle_proxy(
            &state,
            &method,
            &headers,
            &parts[1],
            raw_rest,
            uri.query(),
            &body,
        )
        .await;
    }

    if parts.first().map(String::as_str) == Some("api") {
        let api_parts: Vec<&str> = parts[1..].iter().map(String::as_str).collect();
        let query = parse_query_map(uri.query());
        return handle_api(&state, &method, &api_parts, &query, &body).await;
    }

    json_response(
        StatusCode::NOT_FOUND,
        &json!({ "error": "không có đường dẫn này" }),
    )
}

fn check_guards(
    state: &DashboardState,
    method: &Method,
    headers: &HeaderMap,
    protected: bool,
) -> Result<(), Response> {
    let host = headers
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !state.allowed_hosts.contains(&host) {
        return Err(json_response(
            StatusCode::FORBIDDEN,
            &json!({ "error": format!("Host không hợp lệ: {host}") }),
        ));
    }

    if *method != Method::GET && *method != Method::HEAD {
        let csrf = headers
            .get("x-izumi")
            .and_then(|v| v.to_str().ok())
            .unwrap_or("");
        if csrf != "1" {
            return Err(json_response(
                StatusCode::FORBIDDEN,
                &json!({ "error": "thiếu header X-Izumi: 1" }),
            ));
        }
    }

    if protected {
        if let Some(expected) = state.token.as_deref() {
            let auth = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or("");
            let got = auth.strip_prefix("Bearer ").unwrap_or(auth).trim();
            if !ct_eq(got.as_bytes(), expected.as_bytes()) {
                return Err(json_response(
                    StatusCode::UNAUTHORIZED,
                    &json!({ "error": "cần Authorization: Bearer <IZUMI_TOKEN>" }),
                ));
            }
        }
    }
    Ok(())
}

async fn handle_api(
    state: &DashboardState,
    method: &Method,
    p: &[&str],
    q: &HashMap<String, String>,
    raw_body: &Bytes,
) -> Response {
    if *method == Method::GET {
        return handle_api_get(state, p, q).await;
    }
    if *method == Method::POST {
        return handle_api_post(state, p, raw_body).await;
    }
    json_response(
        StatusCode::NOT_FOUND,
        &json!({ "error": "không có API này" }),
    )
}

async fn handle_api_get(
    state: &DashboardState,
    p: &[&str],
    q: &HashMap<String, String>,
) -> Response {
    match p {
        ["health"] => json_response(
            StatusCode::OK,
            &json!({ "ok": true, "version": SERVER_VERSION }),
        ),
        ["registry"] => json_response(StatusCode::OK, &state.reg.to_summary_json()),
        ["status"] => match state.sup.status(&[]).await {
            Ok(rows) => json_response(StatusCode::OK, &json!(rows)),
            Err(err) => err_response(StatusCode::BAD_REQUEST, &err.to_string()),
        },
        ["overview"] => {
            let fresh = q.get("fresh").is_some_and(|v| v == "1");
            let (mut data, meta) = state.get_overview(fresh).await;
            if let Some(obj) = data.as_object_mut() {
                obj.insert("_cache".to_string(), meta);
            }
            json_response(StatusCode::OK, &data)
        }
        ["capacity"] => {
            let fresh = q.get("fresh").is_some_and(|v| v == "1");
            let (data, meta) = state.get_overview(false).await;
            let took_ms = meta.get("took_ms").and_then(Value::as_f64);
            let rep = capacity::report(&state.reg, Some(&data), took_ms, None, fresh);
            json_response(StatusCode::OK, &json!(rep))
        }
        ["repos"] => {
            let fetch = q.get("fetch").is_some_and(|v| v == "1");
            let rows = repos::status_all(&state.reg, fetch);
            json_response(StatusCode::OK, &json!(rows))
        }
        ["doctor"] => {
            let check_mods = q.get("modules").is_some_and(|v| v == "1");
            let checks = doctor::run(&state.reg, check_mods);
            let summary = doctor::summary(&checks);
            json_response(
                StatusCode::OK,
                &json!({ "summary": summary, "checks": checks }),
            )
        }
        ["logs", name] => {
            if let Err(err) = state.reg.get(name) {
                return err_response(StatusCode::BAD_REQUEST, &err.to_string());
            }
            let lines = q
                .get("lines")
                .and_then(|v| v.parse::<usize>().ok())
                .unwrap_or(200)
                .clamp(1, 5000);
            let tail = state.sup.tail(name, lines);
            json_response(StatusCode::OK, &json!({ "name": name, "lines": tail }))
        }
        ["mcp-config"] => json_response(StatusCode::OK, &mcp_config(&state.reg)),
        ["contracts"] => {
            let scan_code = q.get("scan").is_none_or(|v| v != "0");
            let findings = contracts::check(&state.reg, scan_code);
            let summary = contracts::summary(&findings);
            json_response(
                StatusCode::OK,
                &json!({ "summary": summary, "findings": findings }),
            )
        }
        ["machine"] => json_response(
            StatusCode::OK,
            &json!({ "links": [], "secrets": [], "data": [] }),
        ),
        ["lessons"] => {
            let root = lessons::lessons_dir(&state.reg, None);
            let dest = state
                .reg
                .config()
                .get("lessons")
                .and_then(|l| l.get("archive"))
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let days = q
                .get("days")
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap_or(14.0);
            let Some(root_dir) = root else {
                return json_response(
                    StatusCode::OK,
                    &json!({ "root": Value::Null, "archive": dest, "rows": [] }),
                );
            };
            if !root_dir.is_dir() {
                return json_response(
                    StatusCode::OK,
                    &json!({
                        "root": root_dir.to_string_lossy(),
                        "archive": dest,
                        "rows": []
                    }),
                );
            }
            let root_display = root_dir.to_string_lossy().into_owned();
            match tokio::task::spawn_blocking(move || lessons::plan(&root_dir, days)).await {
                Ok(Ok(rows)) => json_response(
                    StatusCode::OK,
                    &json!({
                        "root": root_display,
                        "archive": dest,
                        "rows": rows
                    }),
                ),
                Ok(Err(err)) => err_response(StatusCode::BAD_REQUEST, &err.to_string()),
                Err(err) => err_response(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
            }
        }
        ["assets"] => handle_assets_list(&state.reg, q),
        ["assets", "file"] => handle_assets_file(&state.reg, q),
        ["commands"] | ["commands", _] => handle_commands_get(state, p, q).await,
        _ => json_response(
            StatusCode::NOT_FOUND,
            &json!({ "error": "không có API này" }),
        ),
    }
}

async fn handle_api_post(state: &DashboardState, p: &[&str], raw_body: &Bytes) -> Response {
    let body = match parse_json_object(raw_body) {
        Ok(obj) => obj,
        Err(msg) => return err_response(StatusCode::BAD_REQUEST, &msg),
    };

    match p {
        ["services", name, action @ ("start" | "stop" | "restart")] => {
            if let Err(err) = state.reg.get(name) {
                return err_response(StatusCode::BAD_REQUEST, &err.to_string());
            }
            let _guard = state.action_lock.lock().await;
            let res = match *action {
                "start" => state.sup.start(&[name], true, true).await,
                "stop" => {
                    let with_deps = body
                        .get("with_dependents")
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    state
                        .sup
                        .stop(&[name], with_deps, Duration::from_secs(10))
                        .await
                }
                _ => {
                    let _ = state
                        .sup
                        .stop(&[name], false, Duration::from_secs(10))
                        .await;
                    state.sup.start(&[name], true, true).await
                }
            };
            match res {
                Ok(results) => {
                    json_response(StatusCode::OK, &json!({ "results": results, "log": [] }))
                }
                Err(err) => err_response(StatusCode::BAD_REQUEST, &err.to_string()),
            }
        }
        ["up"] | ["down"] => {
            let names: Vec<String> = match body.get("services") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(arr)) => {
                    let mut out = Vec::with_capacity(arr.len());
                    for item in arr {
                        let Some(s) = item.as_str() else {
                            return err_response(
                                StatusCode::BAD_REQUEST,
                                "services phải là danh sách tên",
                            );
                        };
                        out.push(s.to_string());
                    }
                    out
                }
                Some(_) => {
                    return err_response(StatusCode::BAD_REQUEST, "services phải là danh sách tên");
                }
            };
            let refs: Vec<&str> = names.iter().map(String::as_str).collect();
            let _guard = state.action_lock.lock().await;
            let res = if p == ["up"] {
                state.sup.start(&refs, true, true).await
            } else {
                state.sup.stop(&refs, true, Duration::from_secs(10)).await
            };
            match res {
                Ok(results) => {
                    json_response(StatusCode::OK, &json!({ "results": results, "log": [] }))
                }
                Err(err) => err_response(StatusCode::BAD_REQUEST, &err.to_string()),
            }
        }
        ["lessons", "archive"] => {
            let Some(root) = lessons::lessons_dir(&state.reg, None).filter(|d| d.is_dir()) else {
                return err_response(StatusCode::BAD_REQUEST, "không thấy thư mục lessons");
            };
            let dest = body.get("to").and_then(Value::as_str).or_else(|| {
                state
                    .reg
                    .config()
                    .get("lessons")
                    .and_then(|l| l.get("archive"))
                    .and_then(Value::as_str)
            });
            let Some(dest_str) = dest.filter(|s| !s.is_empty()) else {
                return err_response(
                    StatusCode::BAD_REQUEST,
                    "chưa cấu hình lessons.archive trong izumi.json",
                );
            };
            let days = body.get("days").and_then(Value::as_f64).unwrap_or(14.0);
            let apply = body.get("apply").and_then(Value::as_bool).unwrap_or(false);
            let only_owned: Option<Vec<String>> =
                body.get("only").and_then(Value::as_array).map(|arr| {
                    arr.iter()
                        .filter_map(|v| v.as_str().map(ToString::to_string))
                        .collect()
                });
            let dest_path = PathBuf::from(dest_str);
            match tokio::task::spawn_blocking(move || {
                let only_refs: Option<Vec<&str>> = only_owned
                    .as_ref()
                    .map(|v| v.iter().map(String::as_str).collect());
                lessons::archive(&root, &dest_path, days, only_refs.as_deref(), apply)
            })
            .await
            {
                Ok(Ok(results)) => json_response(StatusCode::OK, &json!({ "results": results })),
                Ok(Err(err)) => err_response(StatusCode::BAD_REQUEST, &err.to_string()),
                Err(err) => err_response(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
            }
        }
        ["lessons", "restore"] => {
            let dest = body.get("to").and_then(Value::as_str).or_else(|| {
                state
                    .reg
                    .config()
                    .get("lessons")
                    .and_then(|l| l.get("archive"))
                    .and_then(Value::as_str)
            });
            let lesson = body.get("lesson").and_then(Value::as_str);
            let (Some(dest_str), Some(lesson_name)) = (
                dest.filter(|s| !s.is_empty()),
                lesson.filter(|s| !s.is_empty()),
            ) else {
                return err_response(StatusCode::BAD_REQUEST, "cần lesson và lessons.archive");
            };
            let apply = body.get("apply").and_then(Value::as_bool).unwrap_or(false);
            let dest_path = PathBuf::from(dest_str);
            let lesson_owned = lesson_name.to_string();
            match tokio::task::spawn_blocking(move || {
                lessons::restore(&dest_path, &lesson_owned, apply)
            })
            .await
            {
                Ok(Ok(result)) => json_response(StatusCode::OK, &json!({ "result": result })),
                Ok(Err(err)) => err_response(StatusCode::BAD_REQUEST, &err.to_string()),
                Err(err) => err_response(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string()),
            }
        }
        ["assets", "delete"] => {
            let Some(root) = assets_root(&state.reg) else {
                return err_response(
                    StatusCode::BAD_REQUEST,
                    "không thấy thư mục assets của imeji",
                );
            };
            let rel = body.get("path").and_then(Value::as_str).unwrap_or("");
            let target = match safe_asset_path(&root, rel) {
                Ok(p) => p,
                Err(msg) => return err_response(StatusCode::BAD_REQUEST, &msg),
            };
            if !target.is_file() {
                return err_response(StatusCode::NOT_FOUND, "không thấy file ảnh");
            }
            if let Err(err) = fs::remove_file(&target) {
                return err_response(StatusCode::INTERNAL_SERVER_ERROR, &err.to_string());
            }
            json_response(StatusCode::OK, &json!({ "ok": true, "deleted": rel }))
        }
        _ => json_response(
            StatusCode::NOT_FOUND,
            &json!({ "error": "không có API này" }),
        ),
    }
}

async fn handle_commands_get(
    state: &DashboardState,
    p: &[&str],
    q: &HashMap<String, String>,
) -> Response {
    let mut guard = state.catalog.lock().await;
    if guard.is_none() {
        // CLONE_REASON: initialize lazy command Catalog with owned Registry
        let cat_reg = state.reg.clone();
        let mut cat = Catalog::new(cat_reg);
        cat.load_cli_manifests();
        *guard = Some(cat);
    }
    let Some(cat) = guard.as_mut() else {
        return err_response(StatusCode::INTERNAL_SERVER_ERROR, "catalog unavailable");
    };
    if q.get("refresh").is_some_and(|v| v == "1") {
        cat.load_cli_manifests();
    }
    if p.len() == 2 {
        return match cat.get(p[1]) {
            Ok(spec) => json_response(StatusCode::OK, &json!(spec)),
            Err(err) => err_response(StatusCode::BAD_REQUEST, &err.to_string()),
        };
    }
    let svc_filter = q.get("service").map(String::as_str);
    let kw = q.get("q").map(|s| s.to_lowercase());
    let cmds: Vec<Value> = cat
        .list(svc_filter)
        .into_iter()
        .filter(|c| match kw.as_deref() {
            None => true,
            Some(k) => {
                c.name.to_lowercase().contains(k) || c.description.to_lowercase().contains(k)
            }
        })
        .map(|c| json!(c))
        .collect();
    json_response(
        StatusCode::OK,
        &json!({ "services": cat.status(), "commands": cmds }),
    )
}

fn assets_root(reg: &Registry) -> Option<PathBuf> {
    let repo = reg.repo("imeji")?;
    let p = repo.path.as_ref()?.join("assets");
    p.is_dir().then_some(p)
}

fn safe_asset_path(root: &Path, rel: &str) -> Result<PathBuf, String> {
    if rel.trim().is_empty() {
        return Err("thiếu tham số path".to_string());
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute()
        || rel_path
            .components()
            .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
    {
        return Err("đường dẫn ngoài thư mục assets".to_string());
    }
    let base = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let joined = base.join(rel_path);
    let target = joined.canonicalize().unwrap_or(joined);
    if target == base || !target.starts_with(&base) {
        return Err("đường dẫn ngoài thư mục assets".to_string());
    }
    let ext_ok = target
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ASSET_EXTS.iter().any(|ok| e.eq_ignore_ascii_case(ok)));
    if !ext_ok {
        return Err("chỉ hỗ trợ file ảnh".to_string());
    }
    Ok(target)
}

fn handle_assets_list(reg: &Registry, q: &HashMap<String, String>) -> Response {
    let Some(root) = assets_root(reg) else {
        return json_response(
            StatusCode::OK,
            &json!({ "root": Value::Null, "categories": [], "total": 0, "items": [] }),
        );
    };
    let cat_filter = q.get("cat").map(|s| s.trim()).unwrap_or("");
    let kw = q
        .get("q")
        .map(|s| s.trim().to_lowercase())
        .unwrap_or_default();
    let limit = q
        .get("limit")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(120)
        .clamp(1, 500);
    let offset = q
        .get("offset")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(0);
    let skip_cats = ["cache", "thumbnails", "metadata", "audio"];

    let mut items: Vec<(f64, Value)> = Vec::new();
    let mut cat_counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if !path.is_file() {
                continue;
            }
            let ext_ok = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| ASSET_EXTS.iter().any(|ok| e.eq_ignore_ascii_case(ok)));
            if !ext_ok {
                continue;
            }
            let rel_path = path.strip_prefix(&root).unwrap_or(&path);
            let rel_posix = path_to_posix(rel_path);
            let top_cat = rel_path
                .parent()
                .and_then(|p| p.components().next())
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "(root)".to_string());
            if cat_filter.is_empty() && skip_cats.contains(&top_cat.as_str()) {
                continue;
            }
            if !cat_filter.is_empty() && top_cat != cat_filter {
                continue;
            }
            // CLONE_REASON: count assets per top-level category
            let cat_key = top_cat.clone();
            *cat_counts.entry(cat_key).or_insert(0) += 1;
            if !kw.is_empty() && !rel_posix.to_lowercase().contains(&kw) {
                continue;
            }
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_secs_f64())
                .unwrap_or(0.0);
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            items.push((
                mtime,
                json!({
                    "path": rel_posix,
                    "name": name,
                    "category": top_cat,
                    "size": meta.len(),
                    "mtime": mtime
                }),
            ));
        }
    }

    items.sort_by(|a, b| b.0.total_cmp(&a.0));
    let total = items.len();
    let page: Vec<Value> = items
        .into_iter()
        .skip(offset)
        .take(limit)
        .map(|(_, v)| v)
        .collect();
    let cats: Vec<Value> = cat_counts
        .into_iter()
        .map(|(name, count)| json!({ "name": name, "count": count }))
        .collect();

    json_response(
        StatusCode::OK,
        &json!({
            "root": root.to_string_lossy(),
            "categories": cats,
            "total": total,
            "items": page
        }),
    )
}

fn handle_assets_file(reg: &Registry, q: &HashMap<String, String>) -> Response {
    let rel = q.get("path").map(String::as_str).unwrap_or("");
    let Some(root) = assets_root(reg) else {
        // Still reject traversal paths cleanly with 400 even when imeji/assets is absent.
        if rel.is_empty()
            || Path::new(rel).is_absolute()
            || Path::new(rel)
                .components()
                .any(|c| matches!(c, Component::ParentDir | Component::Prefix(_)))
        {
            return err_response(StatusCode::BAD_REQUEST, "đường dẫn ngoài thư mục assets");
        }
        return err_response(StatusCode::NOT_FOUND, "không thấy thư mục assets của imeji");
    };
    let target = match safe_asset_path(&root, rel) {
        Ok(p) => p,
        Err(msg) => return err_response(StatusCode::BAD_REQUEST, &msg),
    };
    let Ok(bytes) = fs::read(&target) else {
        return err_response(StatusCode::NOT_FOUND, "không thấy file ảnh");
    };
    let ctype = match target
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("webp") => "image/webp",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        _ => "application/octet-stream",
    };
    let mut headers = HeaderMap::new();
    headers.insert(
        HeaderName::from_static("content-type"),
        HeaderValue::from_static(ctype),
    );
    headers.insert(
        HeaderName::from_static("cache-control"),
        HeaderValue::from_static("no-store"),
    );
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    (StatusCode::OK, headers, bytes).into_response()
}

fn extract_raw_proxy_tail(raw_path: &str) -> &str {
    let after_leading = raw_path.trim_start_matches('/');
    let Some((_svc, after_svc)) = after_leading.split_once('/') else {
        return "";
    };
    let after_svc = after_svc.trim_start_matches('/');
    match after_svc.split_once('/') {
        Some((_name, rest)) => rest.trim_start_matches('/'),
        None => "",
    }
}

fn has_unsafe_proxy_target(s: &str) -> bool {
    if s.bytes()
        .any(|b| matches!(b, b'\r' | b'\n' | b'\0' | b' ' | b'\t'))
    {
        return true;
    }
    let lower = s.to_ascii_lowercase();
    lower.contains("%0d") || lower.contains("%0a") || lower.contains("%00")
}

async fn handle_proxy(
    state: &DashboardState,
    method: &Method,
    req_headers: &HeaderMap,
    svc_name: &str,
    rest: &str,
    query: Option<&str>,
    body: &Bytes,
) -> Response {
    if has_unsafe_proxy_target(rest) || query.is_some_and(has_unsafe_proxy_target) {
        return err_response(StatusCode::BAD_REQUEST, "đường dẫn proxy không hợp lệ");
    }

    let svc = match state.reg.get(svc_name) {
        Ok(s) => s,
        Err(RegistryError::ServiceNotFound { .. }) => {
            return err_response(
                StatusCode::BAD_REQUEST,
                &format!("không có dịch vụ {svc_name}"),
            );
        }
        Err(err) => return err_response(StatusCode::BAD_REQUEST, &err.to_string()),
    };
    let Some(port) = svc.port else {
        return err_response(
            StatusCode::BAD_REQUEST,
            &format!("{svc_name} không có cổng HTTP"),
        );
    };

    let target_path = match query {
        Some(qs) if !qs.is_empty() => format!("/{rest}?{qs}"),
        _ => format!("/{rest}"),
    };
    let host = svc.host.as_str();

    let mut wire =
        format!("{method} {target_path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n");
    let mut svc_auth: Option<String> = None;
    for (k, v) in req_headers {
        let lower = k.as_str().to_ascii_lowercase();
        if lower == "x-service-authorization" {
            if let Ok(s) = v.to_str() {
                svc_auth = Some(s.to_string());
            }
            continue;
        }
        if HOP_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        if let Ok(val) = v.to_str() {
            wire.push_str(&format!("{}: {val}\r\n", k.as_str()));
        }
    }
    if let Some(auth) = svc_auth {
        wire.push_str(&format!("Authorization: {auth}\r\n"));
    }
    if !body.is_empty() {
        wire.push_str(&format!("Content-Length: {}\r\n", body.len()));
    }
    wire.push_str("\r\n");

    let fut = async {
        let mut stream = TcpStream::connect((host, port))
            .await
            .map_err(|e| e.to_string())?;
        stream
            .write_all(wire.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        if !body.is_empty() {
            stream.write_all(body).await.map_err(|e| e.to_string())?;
        }
        let mut raw = Vec::new();
        let limit = MAX_PROXY_RESPONSE_BYTES as u64;
        stream
            .take(limit.saturating_add(1))
            .read_to_end(&mut raw)
            .await
            .map_err(|e| e.to_string())?;
        if raw.len() > MAX_PROXY_RESPONSE_BYTES {
            return Err(format!(
                "phản hồi vượt giới hạn {} MiB",
                MAX_PROXY_RESPONSE_BYTES / (1024 * 1024)
            ));
        }
        Ok::<Vec<u8>, String>(raw)
    };

    let raw = match tokio::time::timeout(Duration::from_secs(120), fut).await {
        Ok(Ok(bytes)) => bytes,
        Ok(Err(err)) => {
            return err_response(
                StatusCode::BAD_GATEWAY,
                &format!("{svc_name} không trả lời: {err}"),
            );
        }
        Err(_) => {
            return err_response(
                StatusCode::BAD_GATEWAY,
                &format!("{svc_name} không trả lời: timeout"),
            );
        }
    };

    let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return err_response(StatusCode::BAD_GATEWAY, "phản hồi HTTP không hợp lệ");
    };
    let head = String::from_utf8_lossy(&raw[..sep]);
    let status_code = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .and_then(|c| StatusCode::from_u16(c).ok())
        .unwrap_or(StatusCode::BAD_GATEWAY);

    let mut resp_headers = HeaderMap::new();
    let mut is_chunked = false;
    for line in head.lines().skip(1) {
        let Some((k, v)) = line.split_once(':') else {
            continue;
        };
        let lower = k.trim().to_ascii_lowercase();
        let val_trimmed = v.trim();
        if lower == "transfer-encoding" && val_trimmed.to_ascii_lowercase().contains("chunked") {
            is_chunked = true;
        }
        if HOP_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        if let (Ok(hname), Ok(hval)) = (
            HeaderName::from_bytes(k.trim().as_bytes()),
            HeaderValue::from_str(val_trimmed),
        ) {
            resp_headers.append(hname, hval);
        }
    }

    let body_slice = &raw[sep + 4..];
    let payload = if is_chunked {
        decode_chunked(body_slice)
    } else {
        body_slice.to_vec()
    };
    (status_code, resp_headers, payload).into_response()
}

fn parse_json_object(raw: &Bytes) -> Result<Map<String, Value>, String> {
    if raw.is_empty() {
        return Ok(Map::new());
    }
    let val: Value = serde_json::from_slice(raw).map_err(|_| "body phải là JSON".to_string())?;
    match val {
        Value::Object(map) => Ok(map),
        _ => Err("body phải là object JSON".to_string()),
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn parse_query_map(raw: Option<&str>) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(qs) = raw else {
        return out;
    };
    for pair in qs.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (k, v) = match pair.split_once('=') {
            Some((k, v)) => (k, v),
            None => (pair, ""),
        };
        let key = percent_decode(&k.replace('+', " "));
        let val = percent_decode(&v.replace('+', " "));
        out.entry(key).or_insert(val);
    }
    out
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(hex_str) = std::str::from_utf8(&bytes[i + 1..i + 3]) {
                if let Ok(byte) = u8::from_str_radix(hex_str, 16) {
                    out.push(byte);
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn path_to_posix(path: &Path) -> String {
    path.components()
        .filter_map(|c| match c {
            Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn decode_chunked(mut input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(pos) = input.windows(2).position(|w| w == b"\r\n") {
        let size_str = String::from_utf8_lossy(&input[..pos]);
        let hex_part = size_str.split(';').next().unwrap_or("").trim();
        let Ok(size) = usize::from_str_radix(hex_part, 16) else {
            break;
        };
        input = &input[pos + 2..];
        if size == 0 || input.len() < size {
            break;
        }
        out.extend_from_slice(&input[..size]);
        input = &input[size..];
        if input.starts_with(b"\r\n") {
            input = &input[2..];
        }
    }
    out
}

fn json_response(status: StatusCode, body: &Value) -> Response {
    let payload = serde_json::to_vec(body).unwrap_or_else(|_| b"{}".to_vec());
    let mut headers = HeaderMap::new();
    headers.insert(
        HeaderName::from_static("content-type"),
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    headers.insert(
        HeaderName::from_static("cache-control"),
        HeaderValue::from_static("no-store"),
    );
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    (status, headers, payload).into_response()
}

fn html_response(status: StatusCode, body: &'static str) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        HeaderName::from_static("content-type"),
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    headers.insert(
        HeaderName::from_static("cache-control"),
        HeaderValue::from_static("no-store"),
    );
    headers.insert(
        HeaderName::from_static("x-content-type-options"),
        HeaderValue::from_static("nosniff"),
    );
    (status, headers, body).into_response()
}

fn err_response(status: StatusCode, message: &str) -> Response {
    json_response(status, &json!({ "error": message }))
}
