//! Localhost HTTP and TCP health checks for registered services (ported from `hub/izumi/health.py`,
//! Chặng 6.2c).
//!
//! Uses direct `tokio::net::TcpStream` connections to avoid proxy interference and external HTTP
//! client dependencies.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::registry::{Registry, RegistryError, Service};

const MAX_HEALTH_BODY_BYTES: usize = 256 * 1024;

/// Health check snapshot for a single [`Service`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Health {
    /// Service name.
    pub name: String,
    /// `true` when the service responded with HTTP `< 500` (or TCP port open if no health path).
    pub up: bool,
    /// HTTP status code, if an HTTP health check received a response.
    pub http_status: Option<u16>,
    /// Round-trip latency in milliseconds, if the check connected.
    pub latency_ms: Option<u64>,
    /// Human-readable status detail or error reason.
    pub detail: String,
    /// Parsed JSON response body (object, or `{"value": ...}` for non-object JSON).
    pub info: Option<Value>,
}

/// Checks whether a TCP connection to `host:port` succeeds within `timeout`.
pub async fn port_open(host: &str, port: u16, timeout: Duration) -> bool {
    let addr = format!("{host}:{port}");
    matches!(
        tokio::time::timeout(timeout, TcpStream::connect(&addr)).await,
        Ok(Ok(_))
    )
}

/// Performs a single health check against `svc` within `timeout`.
pub async fn check(svc: &Service, timeout: Duration) -> Health {
    let Some(port) = svc.port else {
        return Health {
            // CLONE_REASON: populate owned service name in Health snapshot
            name: svc.name.clone(),
            up: false,
            http_status: None,
            latency_ms: None,
            detail: "không có cổng (công cụ CLI)".to_string(),
            info: None,
        };
    };

    let t0 = Instant::now();
    let Some(health_path) = svc.health.as_deref().filter(|h| !h.is_empty()) else {
        let ok = port_open(&svc.host, port, timeout).await;
        return Health {
            // CLONE_REASON: populate owned service name in Health snapshot
            name: svc.name.clone(),
            up: ok,
            http_status: None,
            latency_ms: Some(t0.elapsed().as_millis() as u64),
            detail: if ok {
                "cổng mở".to_string()
            } else {
                "cổng đóng".to_string()
            },
            info: None,
        };
    };

    match http_get_local(&svc.host, port, health_path, timeout).await {
        Ok((status, body)) => {
            let latency_ms = Some(t0.elapsed().as_millis() as u64);
            let info = parse_json_info(&body);
            let up = status < 500;
            Health {
                // CLONE_REASON: populate owned service name in Health snapshot
                name: svc.name.clone(),
                up,
                http_status: Some(status),
                latency_ms,
                detail: if up {
                    String::new()
                } else {
                    format!("HTTP {status}")
                },
                info,
            }
        }
        Err(reason) => Health {
            // CLONE_REASON: populate owned service name in Health snapshot
            name: svc.name.clone(),
            up: false,
            http_status: None,
            latency_ms: None,
            detail: format!("không kết nối được ({reason})"),
            info: None,
        },
    }
}

/// Checks health of all enabled services (or the specified `names`) concurrently.
///
/// # Errors
///
/// Returns [`RegistryError::ServiceNotFound`] if any entry in `names` is unknown.
pub async fn check_all(
    reg: &Registry,
    names: &[&str],
    timeout: Duration,
) -> Result<BTreeMap<String, Health>, RegistryError> {
    let services: Vec<Service> = if names.is_empty() {
        reg.enabled()
            .into_iter()
            // CLONE_REASON: own Service specs for concurrent health probe tasks
            .cloned()
            .collect()
    } else {
        let mut list = Vec::with_capacity(names.len());
        for &n in names {
            // CLONE_REASON: own Service spec for concurrent health probe task
            list.push(reg.get(n)?.clone());
        }
        list
    };

    let mut handles = Vec::with_capacity(services.len());
    for svc in services {
        handles.push(tokio::spawn(async move { check(&svc, timeout).await }));
    }

    let mut out = BTreeMap::new();
    for handle in handles {
        if let Ok(h) = handle.await {
            // CLONE_REASON: BTreeMap key requires owned service name
            out.insert(h.name.clone(), h);
        }
    }
    Ok(out)
}

/// Polls [`check`] until `svc` becomes healthy, `is_alive()` returns `false`, or `timeout` elapses.
pub async fn wait_healthy<F>(
    svc: &Service,
    timeout: Duration,
    interval: Duration,
    mut is_alive: F,
) -> Health
where
    F: FnMut() -> bool,
{
    let deadline = Instant::now() + timeout;
    let probe_timeout = Duration::from_secs(2).min(interval.saturating_mul(4));
    let mut last = Health {
        // CLONE_REASON: populate owned service name in initial Health snapshot
        name: svc.name.clone(),
        up: false,
        http_status: None,
        latency_ms: None,
        detail: "chưa kiểm tra".to_string(),
        info: None,
    };

    while Instant::now() < deadline {
        last = check(svc, probe_timeout).await;
        if last.up {
            return last;
        }
        if !is_alive() {
            last.detail = "tiến trình đã thoát trước khi sẵn sàng".to_string();
            return last;
        }
        tokio::time::sleep(interval).await;
    }

    last.detail = format!(
        "quá {:.0}s chưa sẵn sàng ({})",
        timeout.as_secs_f64(),
        last.detail
    );
    last
}

// ---------------------------------------------------------------------------
// Minimal HTTP/1.1 GET over local TCP (no proxy, no external HTTP crate)
// ---------------------------------------------------------------------------

async fn http_get_local(
    host: &str,
    port: u16,
    path: &str,
    timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    tokio::time::timeout(timeout, async move {
        let addr = format!("{host}:{port}");
        let mut stream = TcpStream::connect(&addr)
            .await
            .map_err(|e| e.to_string())?;
        let req_path = if path.starts_with('/') {
            path.to_string()
        } else {
            format!("/{path}")
        };
        let req = format!(
            "GET {req_path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nUser-Agent: izumi-hub\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| e.to_string())?;

        let mut raw = Vec::new();
        let mut limited = stream.take((MAX_HEALTH_BODY_BYTES + 16 * 1024) as u64);
        limited
            .read_to_end(&mut raw)
            .await
            .map_err(|e| e.to_string())?;

        parse_http_response(&raw)
    })
    .await
    .map_err(|_| "timed out".to_string())?
}

fn parse_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response".to_string())?;
    let header_text = String::from_utf8_lossy(&raw[..header_end]);
    let status_line = header_text
        .lines()
        .next()
        .ok_or_else(|| "empty HTTP status line".to_string())?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| format!("invalid HTTP status line: {status_line}"))?;

    let is_chunked = header_text.lines().any(|line| {
        let lower = line.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });

    let body_slice = &raw[header_end + 4..];
    let body = if is_chunked {
        decode_chunked(body_slice)
    } else {
        body_slice
            .iter()
            .copied()
            .take(MAX_HEALTH_BODY_BYTES)
            .collect()
    };
    Ok((status, body))
}

fn decode_chunked(input: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = input;
    while let Some(pos) = rest.windows(2).position(|w| w == b"\r\n") {
        let size_str = String::from_utf8_lossy(&rest[..pos]);
        let hex_part = size_str.split(';').next().unwrap_or("").trim();
        let Ok(chunk_len) = usize::from_str_radix(hex_part, 16) else {
            break;
        };
        if chunk_len == 0 {
            break;
        }
        let after_size = &rest[pos + 2..];
        if after_size.len() < chunk_len {
            out.extend_from_slice(after_size);
            break;
        }
        out.extend_from_slice(&after_size[..chunk_len]);
        if out.len() >= MAX_HEALTH_BODY_BYTES {
            out.truncate(MAX_HEALTH_BODY_BYTES);
            break;
        }
        let next_start = chunk_len + 2;
        if after_size.len() <= next_start {
            break;
        }
        rest = &after_size[next_start..];
    }
    out
}

fn parse_json_info(body: &[u8]) -> Option<Value> {
    let text = std::str::from_utf8(body).ok()?;
    let parsed: Value = serde_json::from_str(text).ok()?;
    match parsed {
        Value::Object(_) => Some(parsed),
        other => Some(serde_json::json!({ "value": other })),
    }
}
