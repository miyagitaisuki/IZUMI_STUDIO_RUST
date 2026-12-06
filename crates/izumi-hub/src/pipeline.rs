//! Pipeline overview aggregation and adaptive single-flight [`SharedCache`].
//!
//! Ports `hub/izumi/pipeline.py` to Rust: reads `lesson_jobs` (preferring `/jobs/summary`
//! with cached fallback to `/jobs`), `imeji` budget status, and `textts` health concurrently.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::registry::Registry;

/// Retry interval after `/jobs/summary` returns HTTP 404 before probing it again.
pub const SUMMARY_RETRY_SECS: f64 = 300.0;

const ACTIVE_STATUSES: &[&str] = &[
    "queued",
    "running",
    "queued_finish",
    "queued_publish",
    "publishing",
    "waiting_quota",
];

fn needs_human_reason(status: &str) -> Option<&'static str> {
    match status {
        "awaiting_approval" => {
            Some("chờ duyệt đăng (xem video rồi bấm Publish trong dashboard OpenCut)")
        }
        "quarantine" => Some("bị cách ly sau QC (nghe đoạn lỗi, sửa cách đọc, accept hoặc retry)"),
        "failed" => Some("lỗi (xem log, retry)"),
        _ => None,
    }
}

fn no_summary_map() -> &'static Mutex<HashMap<String, Instant>> {
    static MAP: OnceLock<Mutex<HashMap<String, Instant>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Clears the cached `/jobs/summary` 404 fallback map (intended for tests and resets).
pub fn clear_no_summary_cache() {
    if let Ok(mut guard) = no_summary_map().lock() {
        guard.clear();
    }
}

/// Metadata returned alongside every [`SharedCache::get`] lookup.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CacheMeta {
    pub age_s: f64,
    pub ttl_s: f64,
    pub took_ms: u64,
}

struct CacheSlot<T> {
    value: Option<T>,
    at: Option<Instant>,
    expires: Option<Instant>,
    took: Duration,
}

/// Single-flight cache with adaptive TTL (`clamp(min_ttl, factor * compute_time, max_ttl)`).
pub struct SharedCache<T, F>
where
    T: Clone,
    F: Fn() -> T,
{
    compute: F,
    min_ttl: Duration,
    factor: f64,
    max_ttl: Duration,
    slot: Mutex<CacheSlot<T>>,
}

impl<T, F> SharedCache<T, F>
where
    T: Clone,
    F: Fn() -> T,
{
    /// Creates a new [`SharedCache`] with adaptive TTL bounds in seconds.
    #[must_use]
    pub fn new(compute: F, min_ttl_s: f64, factor: f64, max_ttl_s: f64) -> Self {
        Self {
            compute,
            min_ttl: Duration::from_secs_f64(min_ttl_s.max(0.0)),
            factor: factor.max(0.0),
            max_ttl: Duration::from_secs_f64(max_ttl_s.max(min_ttl_s.max(0.0))),
            slot: Mutex::new(CacheSlot {
                value: None,
                at: None,
                expires: None,
                took: Duration::ZERO,
            }),
        }
    }

    /// Returns the cached value, recomputing under the single-flight lock when expired or
    /// when `force` is `true`.
    pub fn get(&self, force: bool) -> (T, CacheMeta) {
        let mut guard = match self.slot.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        let now = Instant::now();
        let expired = guard.expires.is_none_or(|exp| now >= exp);
        if force || guard.value.is_none() || expired {
            let t0 = Instant::now();
            let val = (self.compute)();
            let took = t0.elapsed();
            let at = Instant::now();
            let adaptive_s = (took.as_secs_f64() * self.factor)
                .max(self.min_ttl.as_secs_f64())
                .min(self.max_ttl.as_secs_f64());
            let ttl = Duration::from_secs_f64(adaptive_s);
            guard.value = Some(val);
            guard.took = took;
            guard.at = Some(at);
            guard.expires = Some(at + ttl);
        }

        let at = guard.at.unwrap_or(now);
        let expires = guard.expires.unwrap_or(at);
        let age_s = round_1(at.elapsed().as_secs_f64());
        let ttl_s = round_1(expires.saturating_duration_since(at).as_secs_f64());
        let took_ms = (guard.took.as_secs_f64() * 1000.0).round() as u64;
        let meta = CacheMeta {
            age_s,
            ttl_s,
            took_ms,
        };
        let value = match guard.value.as_ref() {
            // CLONE_REASON: return owned snapshot while retaining cache entry
            Some(v) => v.clone(),
            None => (self.compute)(),
        };
        (value, meta)
    }
}

/// Fetches the `lesson_jobs` overview, preferring `GET /jobs/summary` and remembering 404
/// fallbacks to `GET /jobs` for [`SUMMARY_RETRY_SECS`].
pub async fn lesson_jobs(reg: &Registry, recent: usize) -> Value {
    let Some(svc) = reg.get("lesson_jobs").ok() else {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    };
    let Some(url) = svc.url() else {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    };
    if !svc.enabled {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    }

    let should_try_summary = no_summary_map()
        .lock()
        .ok()
        .and_then(|map| map.get(url.as_str()).copied())
        .is_none_or(|until| Instant::now() >= until);

    let mut body: Option<Map<String, Value>> = None;
    if should_try_summary {
        let summary_url = format!("{url}/jobs/summary");
        match http_get_json(&summary_url, Duration::from_secs(3)).await {
            Ok(data) if data.is_object() && data.get("counts").is_some() => {
                body = Some(from_summary(&data, recent));
            }
            Err(err) if !err.starts_with("HTTP 404") => {
                return json!({ "available": false, "error": err });
            }
            _ => {
                if let Ok(mut map) = no_summary_map().lock() {
                    // CLONE_REASON: store service base URL in 404 fallback cache
                    let cache_key = url.clone();
                    map.insert(
                        cache_key,
                        Instant::now() + Duration::from_secs_f64(SUMMARY_RETRY_SECS),
                    );
                }
            }
        }
    }

    let body = match body {
        Some(b) => b,
        None => {
            let jobs_url = format!("{url}/jobs");
            match http_get_json(&jobs_url, Duration::from_secs(60)).await {
                Ok(Value::Array(jobs)) => from_full_list(&jobs, recent),
                Ok(_) => return json!({ "available": false, "error": "dữ liệu lạ" }),
                Err(err) => return json!({ "available": false, "error": err }),
            }
        }
    };

    let active: i64 = body
        .get("counts")
        .and_then(Value::as_object)
        .map(|counts| {
            ACTIVE_STATUSES
                .iter()
                .filter_map(|s| counts.get(*s).and_then(Value::as_i64))
                .sum()
        })
        .unwrap_or(0);

    let mut out = body;
    out.insert("available".to_string(), Value::Bool(true));
    out.insert("active".to_string(), json!(active));
    out.insert("dashboard".to_string(), json!(format!("{url}/dashboard")));

    let quota_url = format!("{url}/quota");
    let quota_val = match http_get_json(&quota_url, Duration::from_secs(3)).await {
        Ok(val) if val.is_object() => val,
        Ok(_) => json!({ "error": Value::Null }),
        Err(err) => json!({ "error": err }),
    };
    out.insert("youtube_quota".to_string(), quota_val);
    Value::Object(out)
}

/// Fetches the `imeji` budget status snapshot when enabled.
pub async fn imeji_budget(reg: &Registry) -> Value {
    let Some(svc) = reg.get("imeji").ok() else {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    };
    let Some(url) = svc.url() else {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    };
    if !svc.enabled {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    }

    let endpoint = format!("{url}/v1/budget/status");
    let data = match http_get_json(&endpoint, Duration::from_secs(3)).await {
        Ok(Value::Object(obj)) => obj,
        Ok(_) => return json!({ "available": false, "error": "dữ liệu lạ" }),
        Err(err) => return json!({ "available": false, "error": err }),
    };

    let mut out = Map::new();
    out.insert("available".to_string(), Value::Bool(true));
    for key in [
        "billing_month",
        "hard_cap_vnd",
        "used_vnd",
        "remaining_vnd",
        "percent_used",
        "blocked",
    ] {
        // CLONE_REASON: project budget field from HTTP JSON payload into overview object
        let val = data.get(key).cloned().unwrap_or(Value::Null);
        out.insert(key.to_string(), val);
    }
    Value::Object(out)
}

/// Fetches the `textts` health snapshot when enabled.
pub async fn textts(reg: &Registry) -> Value {
    let Some(svc) = reg.get("textts").ok() else {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    };
    let Some(health_url) = svc.health_url() else {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    };
    if !svc.enabled {
        return json!({
            "available": false,
            "error": "chưa khai báo hoặc đã tắt trong izumi.json"
        });
    }

    match http_get_json(&health_url, Duration::from_secs(3)).await {
        Ok(data) => json!({ "available": true, "health": data }),
        Err(err) => json!({ "available": false, "error": err }),
    }
}

/// Aggregates `lesson_jobs`, `imeji_budget`, and `textts` concurrently.
pub async fn overview(reg: &Registry) -> Value {
    let (lj, ib, tt) = tokio::join!(lesson_jobs(reg, 8), imeji_budget(reg), textts(reg));
    json!({
        "lesson_jobs": lj,
        "imeji_budget": ib,
        "textts": tt
    })
}

fn job_row(job: &Value) -> Map<String, Value> {
    let spec = job.get("spec").and_then(Value::as_object);
    let name = spec
        .and_then(|s| s.get("name"))
        .filter(|v| !v.is_null())
        .or_else(|| job.get("name"));
    let title = spec
        .and_then(|s| s.get("title"))
        .filter(|v| !v.is_null())
        .or_else(|| {
            spec.and_then(|s| s.get("publish"))
                .and_then(|p| p.get("title"))
                .filter(|v| !v.is_null())
        })
        .or_else(|| job.get("title"));
    let err_trunc: String = job
        .get("error")
        .and_then(Value::as_str)
        .unwrap_or("")
        .chars()
        .take(300)
        .collect();

    let mut out = Map::new();
    // CLONE_REASON: copy job id into normalized summary row
    out.insert(
        "id".to_string(),
        job.get("id").cloned().unwrap_or(Value::Null),
    );
    // CLONE_REASON: copy job status into normalized summary row
    out.insert(
        "status".to_string(),
        job.get("status").cloned().unwrap_or(Value::Null),
    );
    // CLONE_REASON: copy resolved job name into normalized summary row
    out.insert("name".to_string(), name.cloned().unwrap_or(Value::Null));
    // CLONE_REASON: copy resolved job title into normalized summary row
    out.insert("title".to_string(), title.cloned().unwrap_or(Value::Null));
    out.insert("error".to_string(), Value::String(err_trunc));
    // CLONE_REASON: copy updated timestamp into normalized summary row
    out.insert(
        "updated".to_string(),
        job.get("updated").cloned().unwrap_or(Value::Null),
    );
    out
}

fn from_summary(data: &Value, recent: usize) -> Map<String, Value> {
    let mut counts = Map::new();
    let mut counts_sum: i64 = 0;
    if let Some(obj) = data.get("counts").and_then(Value::as_object) {
        for (k, v) in obj {
            let n = v.as_i64().unwrap_or(0);
            counts_sum += n;
            // CLONE_REASON: copy status count key into summary counts map
            let key = k.clone();
            counts.insert(key, json!(n));
        }
    }

    let mut attention = Vec::new();
    if let Some(arr) = data.get("attention").and_then(Value::as_array) {
        for item in arr.iter().take(20) {
            if item.is_object() {
                let mut row = job_row(item);
                let status = item.get("status").and_then(Value::as_str).unwrap_or("");
                let what = needs_human_reason(status).unwrap_or("");
                row.insert("what".to_string(), Value::String(what.to_string()));
                attention.push(Value::Object(row));
            }
        }
    }

    let mut recent_rows = Vec::new();
    if let Some(arr) = data.get("recent").and_then(Value::as_array) {
        for item in arr.iter().take(recent) {
            recent_rows.push(Value::Object(job_row(item)));
        }
    }

    let total = data
        .get("total")
        .and_then(Value::as_i64)
        .unwrap_or(counts_sum);

    let mut out = Map::new();
    out.insert("total".to_string(), json!(total));
    out.insert("counts".to_string(), Value::Object(counts));
    out.insert("attention".to_string(), Value::Array(attention));
    out.insert("recent".to_string(), Value::Array(recent_rows));
    out.insert("source".to_string(), Value::String("summary".to_string()));
    out
}

fn from_full_list(jobs: &[Value], recent: usize) -> Map<String, Value> {
    let mut counts_map: BTreeMap<String, i64> = BTreeMap::new();
    let mut attention = Vec::new();

    for item in jobs {
        if !item.is_object() {
            continue;
        }
        let status = item.get("status").and_then(Value::as_str).unwrap_or("?");
        *counts_map.entry(status.to_string()).or_insert(0) += 1;
        if let Some(reason) = needs_human_reason(status) {
            if attention.len() < 20 {
                let mut row = job_row(item);
                row.insert("what".to_string(), Value::String(reason.to_string()));
                attention.push(Value::Object(row));
            }
        }
    }

    let mut counts = Map::new();
    for (k, v) in counts_map {
        counts.insert(k, json!(v));
    }

    let recent_rows: Vec<Value> = jobs
        .iter()
        .take(recent)
        .map(|j| Value::Object(job_row(j)))
        .collect();

    let mut out = Map::new();
    out.insert("total".to_string(), json!(jobs.len()));
    out.insert("counts".to_string(), Value::Object(counts));
    out.insert("attention".to_string(), Value::Array(attention));
    out.insert("recent".to_string(), Value::Array(recent_rows));
    out.insert("source".to_string(), Value::String("full_list".to_string()));
    out
}

fn round_1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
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

async fn http_get_json(url: &str, timeout: Duration) -> Result<Value, String> {
    let (host, port, path) = parse_http_url(url)?;
    let fut = async {
        let mut stream = TcpStream::connect((host.as_str(), port))
            .await
            .map_err(|e| e.to_string())?;
        let req = format!(
            "GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/json\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .await
            .map_err(|e| e.to_string())?;
        let mut raw = Vec::new();
        stream
            .read_to_end(&mut raw)
            .await
            .map_err(|e| e.to_string())?;
        parse_http_json_response(&raw)
    };
    tokio::time::timeout(timeout, fut)
        .await
        .map_err(|_| "timeout".to_string())?
}

fn parse_http_json_response(raw: &[u8]) -> Result<Value, String> {
    let Some(sep) = raw.windows(4).position(|w| w == b"\r\n\r\n") else {
        return Err("invalid HTTP response".to_string());
    };
    let head = String::from_utf8_lossy(&raw[..sep]);
    let status_line = head.lines().next().unwrap_or("");
    let status: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "missing HTTP status".to_string())?;
    if status >= 400 {
        return Err(format!("HTTP {status}"));
    }
    let is_chunked = head.lines().any(|line| {
        line.split_once(':').is_some_and(|(k, v)| {
            k.eq_ignore_ascii_case("transfer-encoding")
                && v.to_ascii_lowercase().contains("chunked")
        })
    });
    let body_slice = &raw[sep + 4..];
    let decoded = if is_chunked {
        decode_chunked(body_slice)
    } else {
        body_slice.to_vec()
    };
    serde_json::from_slice(&decoded).map_err(|e| e.to_string())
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
