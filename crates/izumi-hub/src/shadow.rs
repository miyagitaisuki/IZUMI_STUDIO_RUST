//! Shadow parity runner comparing Python Hub (`:8700`) vs. Rust Hub (`:8701`).
//!
//! Sends read-only `GET` requests to both servers, strips volatile fields (`latency_ms`,
//! `pid`, `version`, `_cache`, timestamps), and reports any status-code or structural drift.

use std::collections::BTreeSet;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Default read-only endpoints verified during Chặng 6.6 shadow mode.
pub const DEFAULT_SHADOW_ENDPOINTS: &[&str] = &[
    "/api/health",
    "/api/registry",
    "/api/status",
    "/api/commands",
    "/api/contracts?scan=0",
    "/api/lessons",
    "/api/mcp-config",
    "/api/repos",
];

const VOLATILE_KEYS: &[&str] = &[
    "latency_ms",
    "pid",
    "version",
    "_cache",
    "age_s",
    "ttl_s",
    "took_ms",
    "mtime",
    "archived_at",
];

/// Configuration for a shadow parity run.
#[derive(Debug, Clone)]
pub struct ShadowConfig {
    /// Baseline Python Hub base URL (e.g. `http://127.0.0.1:8700`).
    pub baseline_url: String,
    /// Candidate Rust Hub base URL (e.g. `http://127.0.0.1:8701`).
    pub shadow_url: String,
    /// Optional Bearer token forwarded to both servers.
    pub token: Option<String>,
    /// Per-request HTTP timeout.
    pub timeout: Duration,
    /// Endpoint paths to compare (defaults to [`DEFAULT_SHADOW_ENDPOINTS`]).
    pub endpoints: Vec<String>,
}

impl ShadowConfig {
    /// Creates a [`ShadowConfig`] with [`DEFAULT_SHADOW_ENDPOINTS`] and a 5s timeout.
    #[must_use]
    pub fn new(baseline_url: impl Into<String>, shadow_url: impl Into<String>) -> Self {
        Self {
            baseline_url: baseline_url.into(),
            shadow_url: shadow_url.into(),
            token: None,
            timeout: Duration::from_secs(5),
            endpoints: DEFAULT_SHADOW_ENDPOINTS
                .iter()
                .map(|s| (*s).to_string())
                .collect(),
        }
    }
}

/// Comparison result for a single endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndpointShadowResult {
    pub endpoint: String,
    pub matched: bool,
    pub baseline_status: Option<u16>,
    pub shadow_status: Option<u16>,
    pub diffs: Vec<String>,
}

/// Aggregated shadow comparison report returned by [`run_shadow_check`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShadowReport {
    pub ok: bool,
    pub matched: usize,
    pub drifted: usize,
    pub baseline_url: String,
    pub shadow_url: String,
    pub endpoints: Vec<EndpointShadowResult>,
}

/// Runs read-only shadow parity comparison across all configured endpoints.
pub async fn run_shadow_check(cfg: &ShadowConfig) -> ShadowReport {
    let base = cfg.baseline_url.trim_end_matches('/');
    let cand = cfg.shadow_url.trim_end_matches('/');
    let mut results = Vec::with_capacity(cfg.endpoints.len());

    for ep in &cfg.endpoints {
        let base_url = format!("{base}{ep}");
        let cand_url = format!("{cand}{ep}");
        let (r_base, r_cand) = tokio::join!(
            http_get_raw(&base_url, cfg.token.as_deref(), cfg.timeout),
            http_get_raw(&cand_url, cfg.token.as_deref(), cfg.timeout),
        );

        let mut diffs = Vec::new();
        let mut base_status = None;
        let mut cand_status = None;

        match (r_base, r_cand) {
            (Ok((bs, bbody)), Ok((cs, cbody))) => {
                base_status = Some(bs);
                cand_status = Some(cs);
                if bs != cs {
                    diffs.push(format!("HTTP status drift: baseline={bs}, shadow={cs}"));
                } else {
                    compare_bodies(ep, &bbody, &cbody, &mut diffs);
                }
            }
            (Err(be), Ok((cs, _))) => {
                cand_status = Some(cs);
                diffs.push(format!("baseline unreachable: {be}"));
            }
            (Ok((bs, _)), Err(ce)) => {
                base_status = Some(bs);
                diffs.push(format!("shadow unreachable: {ce}"));
            }
            (Err(be), Err(ce)) => {
                diffs.push(format!("baseline unreachable: {be}"));
                diffs.push(format!("shadow unreachable: {ce}"));
            }
        }

        let matched = diffs.is_empty();
        results.push(EndpointShadowResult {
            // CLONE_REASON: store endpoint path in shadow report row
            endpoint: ep.clone(),
            matched,
            baseline_status: base_status,
            shadow_status: cand_status,
            diffs,
        });
    }

    let matched = results.iter().filter(|r| r.matched).count();
    let drifted = results.len().saturating_sub(matched);
    ShadowReport {
        ok: drifted == 0,
        matched,
        drifted,
        baseline_url: base.to_string(),
        shadow_url: cand.to_string(),
        endpoints: results,
    }
}

fn compare_bodies(endpoint: &str, base_raw: &[u8], cand_raw: &[u8], diffs: &mut Vec<String>) {
    let base_json = serde_json::from_slice::<Value>(base_raw);
    let cand_json = serde_json::from_slice::<Value>(cand_raw);
    match (base_json, cand_json) {
        (Ok(bv), Ok(cv)) => {
            let bn = normalize_value(&bv);
            let cn = normalize_value(&cv);
            diff_json(endpoint, &bn, &cn, diffs);
        }
        (Err(be), Ok(_)) => diffs.push(format!("baseline invalid JSON: {be}")),
        (Ok(_), Err(ce)) => diffs.push(format!("shadow invalid JSON: {ce}")),
        (Err(_), Err(_)) => {
            if base_raw != cand_raw {
                diffs.push("non-JSON response bodies differ".to_string());
            }
        }
    }
}

fn normalize_value(val: &Value) -> Value {
    match val {
        Value::Object(obj) => {
            let mut out = Map::new();
            for (k, v) in obj {
                if VOLATILE_KEYS.contains(&k.as_str()) {
                    continue;
                }
                // CLONE_REASON: insert normalized key into scrubbed JSON object
                let key = k.clone();
                out.insert(key, normalize_value(v));
            }
            Value::Object(out)
        }
        Value::Array(arr) => Value::Array(arr.iter().map(normalize_value).collect()),
        Value::String(s) if s.contains('\\') => Value::String(s.replace('\\', "/")),
        // CLONE_REASON: preserve scalar JSON value after normalization
        other => other.clone(),
    }
}

fn diff_json(path: &str, base: &Value, cand: &Value, diffs: &mut Vec<String>) {
    if diffs.len() >= 16 {
        return;
    }
    match (base, cand) {
        (Value::Object(bo), Value::Object(co)) => {
            let keys: BTreeSet<&str> = bo.keys().chain(co.keys()).map(String::as_str).collect();
            for key in keys {
                let child = format!("{path}.{key}");
                match (bo.get(key), co.get(key)) {
                    (Some(bv), Some(cv)) => diff_json(&child, bv, cv, diffs),
                    (Some(_), None) => diffs.push(format!("{child}: missing in shadow")),
                    (None, Some(_)) => diffs.push(format!("{child}: extra in shadow")),
                    (None, None) => {}
                }
            }
        }
        (Value::Array(ba), Value::Array(ca)) => {
            if ba.len() != ca.len() {
                diffs.push(format!(
                    "{path}: array length drift baseline={} shadow={}",
                    ba.len(),
                    ca.len()
                ));
                return;
            }
            for (idx, (bv, cv)) in ba.iter().zip(ca.iter()).enumerate() {
                let child = format!("{path}[{idx}]");
                diff_json(&child, bv, cv, diffs);
            }
        }
        _ if base != cand => {
            diffs.push(format!("{path}: baseline={base} shadow={cand}"));
        }
        _ => {}
    }
}

fn parse_http_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("unsupported URL scheme: {url}"))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((h, p)) => {
            let port_num = p
                .parse::<u16>()
                .map_err(|_| format!("invalid port in URL: {url}"))?;
            (h.to_string(), port_num)
        }
        None => (authority.to_string(), 80u16),
    };
    Ok((host, port, path.to_string()))
}

async fn http_get_raw(
    url: &str,
    token: Option<&str>,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    let (host, port, path) = parse_http_url(url)?;
    let auth_line = match token.filter(|t| !t.is_empty()) {
        Some(t) => format!("Authorization: Bearer {t}\r\n"),
        None => String::new(),
    };
    let req = format!(
        "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\n\
         {auth_line}Connection: close\r\n\r\n"
    );
    let fut = async {
        let mut stream = TcpStream::connect((host.as_str(), port))
            .await
            .map_err(|e| e.to_string())?;
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        stream
            .read_to_end(&mut raw)
            .await
            .map_err(|e| e.to_string())?;
        parse_http_response(&raw)
    };
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| "timeout".to_string())?
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err("invalid HTTP response".to_string());
    };
    let head = String::from_utf8_lossy(&raw[..sep]);
    let status: u16 = head
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "missing HTTP status".to_string())?;
    let is_chunked = head.lines().any(|line| {
        line.split_once(':').is_some_and(|(k, v)| {
            k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    });
    let body_slice = &raw[sep + 4..];
    let body = if is_chunked {
        decode_chunked(body_slice)
    } else {
        body_slice.to_vec()
    };
    Ok((status, body))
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
