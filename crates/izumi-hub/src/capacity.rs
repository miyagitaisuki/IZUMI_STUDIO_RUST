//! Capacity monitoring: storage usage, disk free percentage, and scaling thresholds.
//!
//! Ports `hub/izumi/capacity.py` to Rust: never follows symlinks or Windows directory
//! junctions, enforces a scan time budget, and caches disk scans with [`SharedCache`].

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::pipeline::{CacheMeta, SharedCache};
use crate::registry::Registry;

/// One mebibyte in bytes.
pub const MB: u64 = 1024 * 1024;

/// One gibibyte in bytes.
pub const GB: u64 = 1024 * MB;

/// Default per-directory scan time budget in seconds.
pub const SCAN_BUDGET_S: f64 = 20.0;

const DEFAULT_LIMITS: &[(&str, f64)] = &[
    ("jobs_total", 2000.0),
    ("overview_ms", 300.0),
    ("mcp_tools", 120.0),
    ("git_mb", 1024.0),
    ("data_gb", 200.0),
    ("disk_free_pct", 15.0),
];

fn next_step_for(key: &str) -> &'static str {
    match key {
        "jobs_total" => {
            "Giai đoạn 1: API tóm tắt + phân trang trong lesson_jobs (docs/SCALING.md mục 4)"
        }
        "overview_ms" => "Giai đoạn 1: API tóm tắt + phân trang trong lesson_jobs",
        "mcp_tools" => "Dùng `izumi mcp --profile <tên>` cho từng loại việc",
        "git_mb" => "Giai đoạn 2: chuyển file nhị phân ra kho theo nội dung, git chỉ giữ danh mục",
        "data_gb" => "Giai đoạn 2: chính sách giữ lại nóng/ấm/lạnh (izumi gc)",
        "disk_free_pct" => "Giai đoạn 2: dọn dữ liệu trung gian hoặc chuyển bản lạnh sang ổ khác",
        _ => "",
    }
}

/// Single capacity indicator evaluated against its scaling threshold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Metric {
    pub name: String,
    pub label: String,
    pub value: Option<f64>,
    pub limit: f64,
    pub unit: String,
    pub level: String,
    pub detail: String,
    pub next_step: String,
    pub path: Option<String>,
    pub approx: bool,
}

/// Full capacity report returned by [`report`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CapacityReport {
    pub level: String,
    pub metrics: Vec<Metric>,
    pub limits: BTreeMap<String, f64>,
    pub scan: CacheMeta,
}

/// Directory entry tracked by [`scan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedDir {
    pub label: String,
    pub path: PathBuf,
    pub kind: String,
}

/// Result of [`dir_size`]: total bytes, file count, and whether the time budget expired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DirSizeResult {
    pub bytes: u64,
    pub files: u64,
    pub approx: bool,
}

/// Returns effective scaling limits, merging `izumi.json` `"limits"` overrides over defaults.
#[must_use]
pub fn limits(reg: &Registry) -> BTreeMap<String, f64> {
    let mut out: BTreeMap<String, f64> = DEFAULT_LIMITS
        .iter()
        .map(|(k, v)| ((*k).to_string(), *v))
        .collect();
    if let Some(overrides) = reg.config().get("limits").and_then(Value::as_object) {
        for (k, v) in overrides {
            if out.contains_key(k) {
                if let Some(num) = v.as_f64() {
                    // CLONE_REASON: override known limit key in limits map
                    let key = k.clone();
                    out.insert(key, num);
                }
            }
        }
    }
    out
}

/// Evaluates `value` against `limit`, returning `"ok"`, `"warn"`, `"over"`, or `"unknown"`.
#[must_use]
pub fn evaluate_level(value: Option<f64>, limit: f64, lower_is_bad: bool) -> &'static str {
    let Some(val) = value else {
        return "unknown";
    };
    if lower_is_bad {
        if val < limit {
            "over"
        } else if val < limit * 1.25 {
            "warn"
        } else {
            "ok"
        }
    } else if val >= limit {
        "over"
    } else if val >= limit * 0.8 {
        "warn"
    } else {
        "ok"
    }
}

/// Computes `(bytes, files, approx)` under `path` without following symlinks or Windows
/// directory junctions, stopping early if `budget_s` elapses.
#[must_use]
pub fn dir_size(path: &Path, budget_s: f64) -> DirSizeResult {
    let mut bytes = 0u64;
    let mut files = 0u64;
    let deadline = Instant::now() + Duration::from_secs_f64(budget_s.max(0.0));
    let mut stack = vec![path.to_path_buf()];

    while let Some(cur) = stack.pop() {
        if Instant::now() > deadline {
            return DirSizeResult {
                bytes,
                files,
                approx: true,
            };
        }
        let Ok(entries) = fs::read_dir(&cur) else {
            continue;
        };
        for entry in entries.flatten() {
            let entry_path = entry.path();
            let Ok(meta) = fs::symlink_metadata(&entry_path) else {
                continue;
            };
            if is_link_or_junction(&meta) {
                continue;
            }
            if meta.is_dir() {
                stack.push(entry_path);
            } else if meta.is_file() {
                bytes = bytes.saturating_add(meta.len());
                files = files.saturating_add(1);
            }
        }
    }

    DirSizeResult {
        bytes,
        files,
        approx: false,
    }
}

/// Collects all tracked directories: enabled service `data_dirs`, repo `.git` dirs, and
/// `izumi/state`.
#[must_use]
pub fn data_dirs(reg: &Registry) -> Vec<TrackedDir> {
    let mut out = Vec::new();
    for svc in reg.enabled() {
        let base = reg.repo_path(svc);
        for (label, rel) in &svc.data_dirs {
            let p = expand_tilde(rel);
            let full = if p.is_absolute() {
                p
            } else {
                let Some(base_dir) = base else {
                    continue;
                };
                base_dir.join(p)
            };
            out.push(TrackedDir {
                label: format!("{}/{label}", svc.name),
                path: full,
                kind: "data".to_string(),
            });
        }
    }
    for repo in reg.repos() {
        if let Some(repo_path) = repo.path.as_ref() {
            let git_dir = repo_path.join(".git");
            if git_dir.is_dir() {
                out.push(TrackedDir {
                    label: format!("{}/.git", repo.key),
                    path: git_dir,
                    kind: "git".to_string(),
                });
            }
        }
    }
    out.push(TrackedDir {
        label: "izumi/state".to_string(),
        path: reg.state_dir().to_path_buf(),
        kind: "data".to_string(),
    });
    out
}

/// Scans tracked data directories and underlying disk free space against scaling limits.
#[must_use]
pub fn scan(reg: &Registry, budget_s: f64) -> Vec<Metric> {
    let lim = limits(reg);
    let mut metrics = Vec::new();
    let mut devices: BTreeMap<String, PathBuf> = BTreeMap::new();

    for item in data_dirs(reg) {
        if !item.path.is_dir() {
            continue;
        }
        if let Some(dev_key) = device_key(&item.path) {
            devices
                .entry(dev_key)
                .or_insert_with(|| item.path.to_path_buf());
        }
        let sz = dir_size(&item.path, budget_s);
        let key = if item.kind == "git" {
            "git_mb"
        } else {
            "data_gb"
        };
        let unit_mult = if key == "git_mb" {
            MB as f64
        } else {
            GB as f64
        };
        let limit_bytes = lim.get(key).copied().unwrap_or(0.0) * unit_mult;
        let size_f = sz.bytes as f64;
        let lvl = evaluate_level(Some(size_f), limit_bytes, false);
        let approx_suffix = if sz.approx {
            " (chưa quét hết)"
        } else {
            ""
        };
        metrics.push(Metric {
            name: key.to_string(),
            label: item.label,
            value: Some(size_f),
            limit: limit_bytes,
            unit: "bytes".to_string(),
            level: lvl.to_string(),
            detail: format!(
                "{} / {} · {} file{approx_suffix}",
                fmt_val(size_f, "bytes"),
                fmt_val(limit_bytes, "bytes"),
                sz.files
            ),
            next_step: if lvl != "ok" {
                next_step_for(key).to_string()
            } else {
                String::new()
            },
            path: Some(item.path.to_string_lossy().into_owned()),
            approx: sz.approx,
        });
    }

    if reg.workspace().is_dir() {
        if let Some(dev_key) = device_key(reg.workspace()) {
            devices
                .entry(dev_key)
                .or_insert_with(|| reg.workspace().to_path_buf());
        }
    }

    let disk_limit = lim.get("disk_free_pct").copied().unwrap_or(15.0);
    for path in devices.values() {
        let Some((free, total)) = disk_usage(path) else {
            continue;
        };
        let pct = if total > 0 {
            100.0 * (free as f64) / (total as f64)
        } else {
            0.0
        };
        let lvl = evaluate_level(Some(pct), disk_limit, true);
        let drive = drive_label(path);
        metrics.push(Metric {
            name: "disk_free_pct".to_string(),
            label: format!("ổ {drive}"),
            value: Some((pct * 10.0).round() / 10.0),
            limit: disk_limit,
            unit: "%".to_string(),
            level: lvl.to_string(),
            detail: format!(
                "còn trống {} / {} ({pct:.0}%)",
                fmt_val(free as f64, "bytes"),
                fmt_val(total as f64, "bytes")
            ),
            next_step: if lvl != "ok" {
                next_step_for("disk_free_pct").to_string()
            } else {
                String::new()
            },
            path: Some(drive),
            approx: false,
        });
    }

    metrics
}

/// Evaluates pipeline-level metrics (`jobs_total`, `overview_ms`, `mcp_tools`).
#[must_use]
pub fn pipeline_metrics(
    reg: &Registry,
    overview: Option<&Value>,
    took_ms: Option<f64>,
    mcp_tools: Option<usize>,
) -> Vec<Metric> {
    let lim = limits(reg);
    let mut out = Vec::new();

    let jobs = overview.and_then(|ov| ov.get("lesson_jobs"));
    let available = jobs
        .and_then(|j| j.get("available"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let total = if available {
        jobs.and_then(|j| j.get("total")).and_then(Value::as_f64)
    } else {
        None
    };
    let source = jobs.and_then(|j| j.get("source")).and_then(Value::as_str);
    let jobs_limit = lim.get("jobs_total").copied().unwrap_or(2000.0);
    let jobs_lvl = evaluate_level(total, jobs_limit, false);
    let src_tag = if source == Some("summary") {
        " (API tóm tắt)"
    } else if total.is_some() {
        " (tải cả danh sách)"
    } else {
        ""
    };
    let detail = match total {
        None => "lesson_jobs chưa chạy".to_string(),
        Some(n) => format!("{n:.0} / {jobs_limit:.0}{src_tag}"),
    };
    let jobs_next = if matches!(jobs_lvl, "warn" | "over") && source != Some("summary") {
        next_step_for("jobs_total").to_string()
    } else {
        String::new()
    };
    out.push(Metric {
        name: "jobs_total".to_string(),
        label: "Số job trong lesson_jobs".to_string(),
        value: total,
        limit: jobs_limit,
        unit: String::new(),
        level: jobs_lvl.to_string(),
        detail,
        next_step: jobs_next,
        path: None,
        approx: false,
    });

    if let Some(ms) = took_ms {
        let ms_limit = lim.get("overview_ms").copied().unwrap_or(300.0);
        let lvl = evaluate_level(Some(ms), ms_limit, false);
        out.push(Metric {
            name: "overview_ms".to_string(),
            label: "Thời gian tổng hợp dây chuyền".to_string(),
            value: Some(ms),
            limit: ms_limit,
            unit: "ms".to_string(),
            level: lvl.to_string(),
            detail: format!("{ms:.0} ms / {ms_limit:.0} ms"),
            next_step: if matches!(lvl, "warn" | "over") {
                next_step_for("overview_ms").to_string()
            } else {
                String::new()
            },
            path: None,
            approx: false,
        });
    }

    if let Some(tools) = mcp_tools {
        let tools_limit = lim.get("mcp_tools").copied().unwrap_or(120.0);
        let tools_f = tools as f64;
        let lvl = evaluate_level(Some(tools_f), tools_limit, false);
        out.push(Metric {
            name: "mcp_tools".to_string(),
            label: "Số công cụ MCP agent thấy".to_string(),
            value: Some(tools_f),
            limit: tools_limit,
            unit: String::new(),
            level: lvl.to_string(),
            detail: format!("{tools} / {tools_limit:.0}"),
            next_step: if lvl != "ok" {
                next_step_for("mcp_tools").to_string()
            } else {
                String::new()
            },
            path: None,
            approx: false,
        });
    }

    out
}

type ScanCacheEntry = Arc<SharedCache<Vec<Metric>, Box<dyn Fn() -> Vec<Metric> + Send + Sync>>>;

fn scan_cache_map() -> &'static Mutex<HashMap<String, ScanCacheEntry>> {
    static MAP: OnceLock<Mutex<HashMap<String, ScanCacheEntry>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Runs [`scan`] behind a process-wide [`SharedCache`] keyed by `reg.state_dir()`.
#[must_use]
pub fn cached_scan(reg: &Registry) -> (Vec<Metric>, CacheMeta) {
    let key = reg.state_dir().to_string_lossy().into_owned();
    let entry = {
        let mut guard = match scan_cache_map().lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some(existing) = guard.get(&key) {
            Arc::clone(existing)
        } else {
            // CLONE_REASON: move owned Registry snapshot into cached scan closure
            let reg_owned = reg.clone();
            let compute: Box<dyn Fn() -> Vec<Metric> + Send + Sync> =
                Box::new(move || scan(&reg_owned, SCAN_BUDGET_S));
            let created = Arc::new(SharedCache::new(compute, 600.0, 20.0, 3600.0));
            guard.insert(key, Arc::clone(&created));
            created
        }
    };
    entry.get(false)
}

/// Builds a combined capacity report from pipeline metrics and cached storage scan.
#[must_use]
pub fn report(
    reg: &Registry,
    overview: Option<&Value>,
    took_ms: Option<f64>,
    mcp_tools: Option<usize>,
    fresh: bool,
) -> CapacityReport {
    if fresh {
        let key = reg.state_dir().to_string_lossy().into_owned();
        if let Ok(mut guard) = scan_cache_map().lock() {
            guard.remove(&key);
        }
    }
    let (storage, meta) = cached_scan(reg);
    let mut metrics = pipeline_metrics(reg, overview, took_ms, mcp_tools);
    metrics.extend(storage);

    let worst = if metrics.iter().any(|m| m.level == "over") {
        "over"
    } else if metrics.iter().any(|m| m.level == "warn") {
        "warn"
    } else {
        "ok"
    };

    CapacityReport {
        level: worst.to_string(),
        metrics,
        limits: limits(reg),
        scan: meta,
    }
}

fn fmt_val(n: f64, unit: &str) -> String {
    match unit {
        "bytes" => {
            if n >= GB as f64 {
                format!("{:.1} GB", n / (GB as f64))
            } else {
                format!("{:.0} MB", n / (MB as f64))
            }
        }
        "%" => format!("{n:.0}%"),
        "ms" => format!("{n:.0} ms"),
        _ => format!("{n:.0}"),
    }
}

fn expand_tilde(raw: &str) -> PathBuf {
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(raw)
}

#[cfg(unix)]
fn is_link_or_junction(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

#[cfg(windows)]
fn is_link_or_junction(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    meta.file_type().is_symlink() || (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

#[cfg(not(any(unix, windows)))]
fn is_link_or_junction(meta: &fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

#[cfg(unix)]
fn device_key(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    fs::metadata(path).ok().map(|m| m.dev().to_string())
}

#[cfg(windows)]
fn device_key(path: &Path) -> Option<String> {
    Some(drive_label(path).to_ascii_uppercase())
}

#[cfg(not(any(unix, windows)))]
fn device_key(path: &Path) -> Option<String> {
    Some(drive_label(path))
}

fn drive_label(path: &Path) -> String {
    if let Some(std::path::Component::Prefix(prefix)) = path.components().next() {
        return format!("{}\\", prefix.as_os_str().to_string_lossy());
    }
    if path.is_absolute() {
        return "/".to_string();
    }
    path.to_string_lossy().into_owned()
}

#[cfg(windows)]
fn disk_usage(path: &Path) -> Option<(u64, u64)> {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available_to_caller: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let wide: Vec<u16> = path
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_avail = 0u64;
    let mut total = 0u64;
    let mut total_free = 0u64;
    // SAFETY: `wide` is a NUL-terminated UTF-16 path and output pointers are valid locals.
    let ok =
        unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free_avail, &mut total, &mut total_free) };
    if ok != 0 && total > 0 {
        Some((free_avail, total))
    } else {
        None
    }
}

#[cfg(unix)]
fn disk_usage(path: &Path) -> Option<(u64, u64)> {
    let output = std::process::Command::new("df")
        .arg("-kP")
        .arg(path)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let data_line = stdout.lines().nth(1)?;
    let cols: Vec<&str> = data_line.split_whitespace().collect();
    if cols.len() < 4 {
        return None;
    }
    let total_kb: u64 = cols[1].parse().ok()?;
    let avail_kb: u64 = cols[3].parse().ok()?;
    Some((avail_kb.saturating_mul(1024), total_kb.saturating_mul(1024)))
}

#[cfg(not(any(unix, windows)))]
fn disk_usage(_path: &Path) -> Option<(u64, u64)> {
    None
}
