//! Process supervisor with dependency ordering, integrated rotating log pump, cross-process state
//! files (`.izumi/run/<name>.json`), and crash-recovery watchdog with backoff
//! (ported from `hub/izumi/supervisor.py`, Chặng 6.2c).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use thiserror::Error;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::health::{self, Health};
use crate::logpump::{tail_with_rotated, RotatingWriter};
use crate::registry::{Registry, RegistryError, Service, ServiceKind};

const LOG_CHANNEL_CAPACITY: usize = 256;

/// Default watchdog retry limit within [`DEFAULT_WATCHDOG_WINDOW_SECS`].
pub const DEFAULT_WATCHDOG_MAX_RETRIES: usize = 3;

/// Default watchdog sliding window in seconds (`5 minutes`).
pub const DEFAULT_WATCHDOG_WINDOW_SECS: f64 = 300.0;

/// Default watchdog retry backoff delays in seconds.
pub const DEFAULT_WATCHDOG_BACKOFFS: &[f64] = &[2.0, 5.0, 15.0];

/// Errors returned by [`Supervisor`] operations.
#[derive(Debug, Error)]
pub enum SupervisorError {
    /// Registry lookup or configuration error.
    #[error(transparent)]
    Registry(#[from] RegistryError),

    /// Executable program for a service could not be found.
    #[error("{service}: không tìm thấy chương trình {program}")]
    ProgramNotFound {
        /// Service name.
        service: String,
        /// Missing program token.
        program: String,
    },

    /// Spawning the service process failed.
    #[error("{service}: không chạy được dịch vụ: {source}")]
    SpawnFailed {
        /// Service name.
        service: String,
        /// Underlying OS spawn error.
        #[source]
        source: std::io::Error,
    },

    /// Filesystem I/O error while reading/writing state or log files.
    #[error("supervisor i/o error at {path}: {source}")]
    Io {
        /// File or directory path.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },
}

/// Outcome of a single start, stop, or watchdog action on a service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResult {
    /// Service name.
    pub name: String,
    /// `true` when the requested action succeeded.
    pub ok: bool,
    /// Machine-readable action outcome (`"started"`, `"running"`, `"stopped"`, `"missing"`,
    /// `"external"`, `"failed"`, `"unmanaged"`, `"port_busy"`, `"tool"`, `"watchdog_exhausted"`).
    pub action: String,
    /// Human-readable diagnostic message.
    pub detail: String,
}

impl ActionResult {
    /// Creates a new [`ActionResult`].
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        ok: bool,
        action: impl Into<String>,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            ok,
            action: action.into(),
            detail: detail.into(),
        }
    }
}

/// Persisted state record stored in `.izumi/run/<service>.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceStateFile {
    /// OS process identifier.
    pub pid: u32,
    /// Expanded command line used to start the process.
    #[serde(default)]
    pub command: Vec<String>,
    /// Working directory of the process.
    #[serde(default)]
    pub cwd: String,
    /// ISO-8601 local timestamp when the service was started.
    #[serde(default)]
    pub started_at: String,
    /// Desired lifecycle state (`"running"`, `"stopped"`, or `"watchdog_exhausted"`).
    #[serde(default)]
    pub desired_state: String,
}

/// Status row returned by [`Supervisor::status`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServiceStatus {
    /// Service name.
    pub name: String,
    /// Service title.
    pub title: String,
    /// Service kind (`daemon`, `external`, `tool`).
    pub kind: ServiceKind,
    /// Current runtime state (`"up"`, `"starting"`, `"down"`, `"tool"`).
    pub state: String,
    /// Base HTTP URL if configured.
    pub url: Option<String>,
    /// Managed process ID, if alive and managed by Hub.
    pub pid: Option<u32>,
    /// Whether the running service is managed by Hub.
    pub managed: bool,
    /// Health probe latency in milliseconds.
    pub latency_ms: Option<u64>,
    /// Diagnostic detail from health check.
    pub detail: String,
    /// Declared dependencies.
    pub depends_on: Vec<String>,
    /// Human-readable description.
    pub description: String,
    /// Owning repository key.
    pub repo: Option<String>,
    /// Dashboard links.
    pub links: BTreeMap<String, String>,
    /// Parsed JSON payload returned by the service's health endpoint.
    pub info: Option<Value>,
}

/// Checks whether an OS process `pid` (not tracked as a direct child) is alive and not a zombie.
#[must_use]
pub fn os_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let filter = format!("PID eq {pid}");
        let Ok(out) = std::process::Command::new("tasklist")
            .args(["/FI", &filter, "/NH", "/FO", "CSV"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
        else {
            return false;
        };
        let stdout = String::from_utf8_lossy(&out.stdout);
        let needle = format!(",\"{pid}\",");
        stdout.contains(&needle)
    }

    #[cfg(unix)]
    {
        let proc_stat = PathBuf::from(format!("/proc/{pid}/stat"));
        if let Ok(content) = fs::read_to_string(&proc_stat) {
            if let Some(after_comm) = content.rsplit_once(')').map(|(_, r)| r) {
                let state = after_comm.split_whitespace().next().unwrap_or("");
                return state != "Z" && !state.is_empty();
            }
            return true;
        }
        if Path::new("/proc/self").exists() {
            return false;
        }
        // Fallback for Unix without /proc (e.g. macOS).
        std::process::Command::new("ps")
            .args(["-o", "stat=", "-p", &pid.to_string()])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                let s = String::from_utf8_lossy(&o.stdout);
                let trimmed = s.trim();
                !trimmed.is_empty() && !trimmed.starts_with('Z')
            })
            .unwrap_or(false)
    }
}

/// Process supervisor managing service lifecycle, health polling, rotating logs, and watchdog.
pub struct Supervisor {
    reg: Registry,
    run_dir: PathBuf,
    log_dir: PathBuf,
    children: Mutex<HashMap<u32, Child>>,
    log_tasks: Mutex<HashMap<u32, JoinHandle<()>>>,
    watchdog_history: Mutex<HashMap<String, Vec<f64>>>,
    desired: Mutex<HashMap<String, String>>,
}

impl Supervisor {
    /// Creates a new [`Supervisor`] backed by `reg`.
    #[must_use]
    pub fn new(reg: Registry) -> Self {
        let run_dir = reg.state_dir().join("run");
        let log_dir = reg.state_dir().join("logs");
        Self {
            reg,
            run_dir,
            log_dir,
            children: Mutex::new(HashMap::new()),
            log_tasks: Mutex::new(HashMap::new()),
            watchdog_history: Mutex::new(HashMap::new()),
            desired: Mutex::new(HashMap::new()),
        }
    }

    /// Returns a reference to the underlying [`Registry`].
    #[must_use]
    pub fn registry(&self) -> &Registry {
        &self.reg
    }

    /// Returns the runtime PID state directory (`.izumi/run`).
    #[must_use]
    pub fn run_dir(&self) -> &Path {
        &self.run_dir
    }

    /// Returns the log directory (`.izumi/logs`).
    #[must_use]
    pub fn log_dir(&self) -> &Path {
        &self.log_dir
    }

    /// Returns the state file path `.izumi/run/<name>.json`.
    #[must_use]
    pub fn state_path(&self, name: &str) -> PathBuf {
        self.run_dir.join(format!("{name}.json"))
    }

    /// Returns the primary log file path `.izumi/logs/<name>.log`.
    #[must_use]
    pub fn log_path(&self, name: &str) -> PathBuf {
        self.log_dir.join(format!("{name}.log"))
    }

    /// Checks whether `pid` is alive (reaping finished children owned by this supervisor first).
    #[must_use]
    pub fn pid_alive(&self, pid: u32) -> bool {
        if pid == 0 {
            return false;
        }
        if let Ok(mut map) = self.children.lock() {
            if let Some(child) = map.get_mut(&pid) {
                match child.try_wait() {
                    Ok(None) => return true,
                    Ok(Some(_)) | Err(_) => {
                        map.remove(&pid);
                        return false;
                    }
                }
            }
        }
        os_pid_alive(pid)
    }

    /// Reads the raw JSON state file `.izumi/run/<name>.json` without deleting stale entries.
    #[must_use]
    pub fn read_raw_state(&self, name: &str) -> Option<Value> {
        let path = self.state_path(name);
        let text = fs::read_to_string(path).ok()?;
        let val: Value = serde_json::from_str(&text).ok()?;
        if val.is_object() {
            Some(val)
        } else {
            None
        }
    }

    /// Reads the live state file for `name`, removing stale state files when the PID is dead.
    #[must_use]
    pub fn state(&self, name: &str) -> Option<ServiceStateFile> {
        let path = self.state_path(name);
        let text = fs::read_to_string(&path).ok()?;
        let st: ServiceStateFile = serde_json::from_str(&text).ok()?;
        if !self.pid_alive(st.pid) {
            let _ = fs::remove_file(&path);
            return None;
        }
        Some(st)
    }

    /// Returns the PID of `name` if it is managed and currently alive.
    #[must_use]
    pub fn managed_pid(&self, name: &str) -> Option<u32> {
        self.state(name).map(|st| st.pid)
    }

    /// Reads the last `lines` lines from `<name>.log` (backfilling from `<name>.log.1`).
    #[must_use]
    pub fn tail(&self, name: &str, lines: usize) -> Vec<String> {
        tail_with_rotated(&self.log_path(name), lines).unwrap_or_default()
    }

    /// Queries live health and managed status for `names` (or all enabled services if empty).
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::ServiceNotFound`] if any entry in `names` is unknown.
    pub async fn status(&self, names: &[&str]) -> Result<Vec<ServiceStatus>, RegistryError> {
        let checks = health::check_all(&self.reg, names, Duration::from_secs(2)).await?;
        let services: Vec<&Service> = if names.is_empty() {
            self.reg.enabled()
        } else {
            let mut list = Vec::with_capacity(names.len());
            for &n in names {
                list.push(self.reg.get(n)?);
            }
            list
        };

        let mut rows = Vec::with_capacity(services.len());
        for svc in services {
            let h = checks.get(&svc.name);
            let pid = self.managed_pid(&svc.name);
            let up = h.is_some_and(|x| x.up);
            let state = if svc.kind == ServiceKind::Tool {
                "tool"
            } else if up {
                "up"
            } else if pid.is_some() {
                "starting"
            } else {
                "down"
            };
            rows.push(ServiceStatus {
                // CLONE_REASON: populate owned ServiceStatus DTO fields
                name: svc.name.clone(),
                // CLONE_REASON: populate owned ServiceStatus DTO fields
                title: svc.title.clone(),
                kind: svc.kind,
                state: state.to_string(),
                url: svc.url(),
                pid,
                managed: pid.is_some(),
                latency_ms: h.and_then(|x| x.latency_ms),
                detail: if svc.kind == ServiceKind::Tool {
                    String::new()
                } else {
                    // CLONE_REASON: copy health detail string into owned ServiceStatus DTO
                    h.map(|x| x.detail.clone()).unwrap_or_default()
                },
                // CLONE_REASON: populate owned ServiceStatus DTO fields
                depends_on: svc.depends_on.clone(),
                // CLONE_REASON: populate owned ServiceStatus DTO fields
                description: svc.description.clone(),
                // CLONE_REASON: populate owned ServiceStatus DTO fields
                repo: svc.repo.clone(),
                // CLONE_REASON: populate owned ServiceStatus DTO fields
                links: svc.links.clone(),
                info: h.and_then(|x| {
                    // CLONE_REASON: copy parsed JSON health payload into status DTO
                    x.info.clone()
                }),
            });
        }
        Ok(rows)
    }

    /// Starts `names` (or all enabled services if empty) in topological dependency order.
    ///
    /// Dependencies are soft (matching `hub/izumi/supervisor.py`): if a dependency fails to start,
    /// dependents still attempt to start and append a warning in `detail`.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::ServiceNotFound`] if any entry in `names` is unknown.
    pub async fn start(
        &self,
        names: &[&str],
        with_deps: bool,
        wait: bool,
    ) -> Result<Vec<ActionResult>, RegistryError> {
        let grouped_owned: Vec<String> = if names.is_empty() {
            Vec::new()
        } else {
            self.reg.with_group(names)?
        };
        let grouped_refs: Vec<&str> = grouped_owned.iter().map(String::as_str).collect();

        let targets: Vec<Service> = if with_deps {
            self.reg
                .start_order(&grouped_refs)?
                .into_iter()
                // CLONE_REASON: own Service specs across async start iterations
                .cloned()
                .collect()
        } else {
            let mut list = Vec::with_capacity(grouped_refs.len());
            for &n in &grouped_refs {
                // CLONE_REASON: own Service spec across async start iteration
                list.push(self.reg.get(n)?.clone());
            }
            list
        };

        let mut results = Vec::with_capacity(targets.len());
        let mut failed: HashSet<String> = HashSet::new();

        for svc in targets {
            let mut res = self.start_one(&svc, wait).await;
            let broken: Vec<&str> = svc
                .depends_on
                .iter()
                .filter(|d| failed.contains(d.as_str()))
                .map(String::as_str)
                .collect();
            if !broken.is_empty() && res.ok {
                res.detail.push_str(&format!(
                    " · cảnh báo: phụ thuộc chưa chạy: {}",
                    broken.join(", ")
                ));
            }
            if !res.ok {
                // CLONE_REASON: track failed service name for downstream soft-dependency warnings
                failed.insert(svc.name.clone());
            }
            results.push(res);
        }

        Ok(results)
    }

    /// Starts a single [`Service`], optionally waiting until its health check passes.
    pub async fn start_one(&self, svc: &Service, wait: bool) -> ActionResult {
        if svc.kind == ServiceKind::Tool {
            return ActionResult::new(
                &svc.name,
                true,
                "tool",
                "công cụ CLI, không có tiến trình nền",
            );
        }

        let initial_health = health::check(svc, Duration::from_millis(1500)).await;
        if initial_health.up {
            let url = svc.url().unwrap_or_default();
            return ActionResult::new(&svc.name, true, "running", format!("đã chạy ở {url}"));
        }

        if svc.kind == ServiceKind::External {
            let url = svc.url().unwrap_or_default();
            return ActionResult::new(
                &svc.name,
                false,
                "external",
                format!(
                    "chưa chạy ở {url}: hãy mở {} (izumi không tự bật app này)",
                    svc.title
                ),
            );
        }

        if let Some(pid) = self.managed_pid(&svc.name) {
            if !wait {
                return ActionResult::new(&svc.name, true, "starting", "đang khởi động");
            }
            let h = self.wait_for_service(svc, pid).await;
            return ActionResult::new(
                &svc.name,
                h.up,
                if h.up { "started" } else { "failed" },
                h.detail,
            );
        }

        if let Some(repo_key) = svc.repo.as_deref() {
            if self.reg.repo_path(svc).is_none() {
                return ActionResult::new(
                    &svc.name,
                    false,
                    "missing",
                    format!(
                        "không tìm thấy repo '{repo_key}' trong {} (khai báo trong izumi.json)",
                        self.reg.workspace().display()
                    ),
                );
            }
        }

        let cwd = self.reg.workdir(svc);
        if !cwd.is_dir() {
            return ActionResult::new(
                &svc.name,
                false,
                "missing",
                format!("không có thư mục {}", cwd.display()),
            );
        }

        if let Some(port) = svc.port {
            if health::port_open(&svc.host, port, Duration::from_millis(500)).await {
                return ActionResult::new(
                    &svc.name,
                    false,
                    "port_busy",
                    format!(
                        "cổng {port} đang bị chương trình khác chiếm nhưng health check không đạt"
                    ),
                );
            }
        }

        let cmd = self.reg.command_for(svc);
        let pid = match self.spawn_service(svc, &cmd, &cwd) {
            Ok(pid) => pid,
            Err(err) => return ActionResult::new(&svc.name, false, "failed", err.to_string()),
        };

        if !wait {
            return ActionResult::new(&svc.name, true, "starting", format!("pid {pid}"));
        }

        let h = self.wait_for_service(svc, pid).await;
        if h.up {
            let url = svc.url().unwrap_or_default();
            let ms = h.latency_ms.unwrap_or(0);
            return ActionResult::new(
                &svc.name,
                true,
                "started",
                format!("pid {pid}, {url} ({ms} ms)"),
            );
        }

        let exited = !self.pid_alive(pid);
        if exited {
            self.drain_log_task(pid, Duration::from_millis(500)).await;
            let _ = fs::remove_file(self.state_path(&svc.name));
        }
        let tail = self.tail(&svc.name, 15).join("\n");
        ActionResult::new(
            &svc.name,
            false,
            "failed",
            format!("{}\n--- log cuối ---\n{tail}", h.detail),
        )
    }

    /// Stops `names` (or all managed services if empty) in reverse dependency order.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::ServiceNotFound`] if any entry in `names` is unknown.
    pub async fn stop(
        &self,
        names: &[&str],
        with_dependents: bool,
        timeout: Duration,
    ) -> Result<Vec<ActionResult>, RegistryError> {
        let explicit_set: HashSet<&str> = names.iter().copied().collect();
        let order: Vec<Service> = if !names.is_empty() {
            let mut wanted: Vec<String> = Vec::new();
            for name in self.reg.with_group(names)? {
                let _ = self.reg.get(&name)?;
                if with_dependents {
                    for dep in self.reg.dependents(&name) {
                        if !wanted.contains(&dep) {
                            wanted.push(dep);
                        }
                    }
                }
                if !wanted.contains(&name) {
                    wanted.push(name);
                }
            }
            let wanted_refs: Vec<&str> = wanted.iter().map(String::as_str).collect();
            let mut rev = self.reg.start_order(&wanted_refs)?;
            rev.reverse();
            rev.into_iter()
                .filter(|s| wanted.contains(&s.name))
                // CLONE_REASON: own Service specs across async stop iterations
                .cloned()
                .collect()
        } else {
            let mut rev = self.reg.start_order(&[])?;
            rev.reverse();
            rev.into_iter()
                // CLONE_REASON: own Service specs across async stop iterations
                .cloned()
                .collect()
        };

        let mut results = Vec::new();
        for svc in order {
            let Some(mut st) = self.state(&svc.name) else {
                if explicit_set.contains(svc.name.as_str()) {
                    if svc.kind == ServiceKind::Daemon
                        && health::check(&svc, Duration::from_secs(1)).await.up
                    {
                        results.push(ActionResult::new(
                            &svc.name,
                            false,
                            "unmanaged",
                            "đang chạy nhưng không do izumi bật; hãy tắt ở nơi đã bật",
                        ));
                    } else {
                        results.push(ActionResult::new(&svc.name, true, "stopped", "không chạy"));
                    }
                }
                continue;
            };

            let pid = st.pid;
            self.terminate_pid(pid, timeout).await;
            let still_alive = self.pid_alive(pid);

            if let Ok(mut hist) = self.watchdog_history.lock() {
                hist.remove(&svc.name);
            }
            if let Ok(mut desired) = self.desired.lock() {
                // CLONE_REASON: update desired state map with owned service name
                desired.insert(svc.name.clone(), "stopped".to_string());
            }

            if !still_alive {
                let _ = fs::remove_file(self.state_path(&svc.name));
            } else {
                st.desired_state = "stopped".to_string();
                let _ = write_json_file(&self.state_path(&svc.name), &st);
            }

            results.push(ActionResult::new(
                &svc.name,
                !still_alive,
                if still_alive { "failed" } else { "stopped" },
                if still_alive {
                    format!("pid {pid} vẫn còn chạy")
                } else {
                    format!("pid {pid}")
                },
            ));
        }

        Ok(results)
    }

    /// Runs one watchdog tick using the real OS liveness probe and [`Self::start_one`].
    pub async fn watchdog_tick(
        &self,
        max_retries: usize,
        window_s: f64,
        backoffs: &[f64],
    ) -> Vec<ActionResult> {
        let now_s = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0);
        self.watchdog_tick_with(
            now_s,
            max_retries,
            window_s,
            backoffs,
            |pid| self.pid_alive(pid),
            |svc| async move { self.start_one(&svc, false).await },
        )
        .await
    }

    /// Deterministic watchdog tick accepting injected liveness probe and starter callback
    /// (`api-sans-io`, matching `hub/tests/test_phase4b.py`).
    pub async fn watchdog_tick_with<FAlive, FStart, Fut>(
        &self,
        now_s: f64,
        max_retries: usize,
        window_s: f64,
        backoffs: &[f64],
        mut is_alive: FAlive,
        mut start_fn: FStart,
    ) -> Vec<ActionResult>
    where
        FAlive: FnMut(u32) -> bool,
        FStart: FnMut(Service) -> Fut,
        Fut: Future<Output = ActionResult>,
    {
        let mut actions = Vec::new();
        let enabled_daemons: Vec<Service> = self
            .reg
            .enabled()
            .into_iter()
            .filter(|s| s.kind == ServiceKind::Daemon)
            // CLONE_REASON: own enabled daemon specs across async restart calls
            .cloned()
            .collect();

        for svc in enabled_daemons {
            let raw_state = self.read_raw_state(&svc.name);
            let desired_from_file = raw_state
                .as_ref()
                .and_then(|v| v.get("desired_state"))
                .and_then(Value::as_str)
                .map(ToString::to_string);
            let desired_from_mem = self.desired.lock().ok().and_then(|m| {
                // CLONE_REASON: copy desired state string out of mutex guard before releasing lock
                m.get(&svc.name).cloned()
            });
            let desired = desired_from_file.or(desired_from_mem);
            if desired.as_deref() != Some("running") {
                continue;
            }

            let pid = raw_state
                .as_ref()
                .and_then(|v| v.get("pid"))
                .and_then(Value::as_u64)
                .and_then(|p| u32::try_from(p).ok())
                .unwrap_or(0);

            if pid > 0 && is_alive(pid) {
                if let Ok(mut hist_map) = self.watchdog_history.lock() {
                    let filtered: Vec<f64> = hist_map
                        .get(&svc.name)
                        .map(|h| {
                            h.iter()
                                .copied()
                                .filter(|&t| now_s - t <= window_s)
                                .collect()
                        })
                        .unwrap_or_default();
                    if filtered.is_empty() {
                        hist_map.remove(&svc.name);
                    } else {
                        // CLONE_REASON: store filtered retry timestamps under owned service name
                        hist_map.insert(svc.name.clone(), filtered);
                    }
                }
                continue;
            }

            let mut hist: Vec<f64> = self
                .watchdog_history
                .lock()
                .ok()
                .and_then(|m| {
                    m.get(&svc.name).map(|h| {
                        h.iter()
                            .copied()
                            .filter(|&t| now_s - t <= window_s)
                            .collect()
                    })
                })
                .unwrap_or_default();

            if hist.len() >= max_retries {
                if let Ok(mut desired_map) = self.desired.lock() {
                    // CLONE_REASON: record watchdog_exhausted state under owned service name
                    let key = svc.name.clone();
                    desired_map.insert(key, "watchdog_exhausted".to_string());
                }
                let mut out_obj = match raw_state {
                    Some(Value::Object(m)) => m,
                    _ => serde_json::Map::new(),
                };
                out_obj.insert(
                    "desired_state".to_string(),
                    Value::String("watchdog_exhausted".to_string()),
                );
                let _ = fs::create_dir_all(&self.run_dir);
                let _ = write_json_file(&self.state_path(&svc.name), &Value::Object(out_obj));
                tracing::warn!(
                    service = %svc.name,
                    max_retries,
                    window_s,
                    "watchdog stopped auto-restarting service after retry limit"
                );
                actions.push(ActionResult::new(
                    &svc.name,
                    false,
                    "watchdog_exhausted",
                    format!(
                        "đã thử khởi động lại {max_retries} lần trong {}s",
                        window_s as u64
                    ),
                ));
                continue;
            }

            let delay = if backoffs.is_empty() {
                0.0
            } else {
                backoffs[hist.len().min(backoffs.len() - 1)]
            };
            if let Some(&last_ts) = hist.last() {
                if (now_s - last_ts) < delay {
                    continue;
                }
            }

            hist.push(now_s);
            let attempt = hist.len();
            if let Ok(mut hist_map) = self.watchdog_history.lock() {
                // CLONE_REASON: store updated retry history under owned service name
                hist_map.insert(svc.name.clone(), hist);
            }
            tracing::warn!(
                service = %svc.name,
                pid,
                attempt,
                max_retries,
                "watchdog detected crashed service — restarting"
            );
            let res = start_fn(svc).await;
            actions.push(res);
        }

        actions
    }

    // -----------------------------------------------------------------------
    // Internal spawn, wait, and terminate helpers
    // -----------------------------------------------------------------------

    async fn drain_log_task(&self, pid: u32, max_wait: Duration) {
        let handle = self.log_tasks.lock().ok().and_then(|mut m| m.remove(&pid));
        if let Some(mut task) = handle {
            if tokio::time::timeout(max_wait, &mut task).await.is_err() {
                task.abort();
            }
        }
    }

    async fn wait_for_service(&self, svc: &Service, pid: u32) -> Health {
        let timeout = Duration::from_secs_f64(svc.start_timeout.max(1.0));
        health::wait_healthy(svc, timeout, Duration::from_millis(250), || {
            self.pid_alive(pid)
        })
        .await
    }

    fn spawn_service(
        &self,
        svc: &Service,
        cmd: &[String],
        cwd: &Path,
    ) -> Result<u32, SupervisorError> {
        let Some((program, args)) = cmd.split_first() else {
            return Err(SupervisorError::ProgramNotFound {
                // CLONE_REASON: attach service name to error
                service: svc.name.clone(),
                program: String::new(),
            });
        };

        if !program_exists(program, cwd) {
            return Err(SupervisorError::ProgramNotFound {
                // CLONE_REASON: attach service name to error
                service: svc.name.clone(),
                program: program.to_string(),
            });
        }

        fs::create_dir_all(&self.run_dir).map_err(|source| SupervisorError::Io {
            // CLONE_REASON: attach run_dir path to I/O error
            path: self.run_dir.clone(),
            source,
        })?;
        fs::create_dir_all(&self.log_dir).map_err(|source| SupervisorError::Io {
            // CLONE_REASON: attach log_dir path to I/O error
            path: self.log_dir.clone(),
            source,
        })?;

        let log_path = self.log_path(&svc.name);
        let stamp = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
        let mut writer = RotatingWriter::open(
            // CLONE_REASON: pass owned log path to RotatingWriter
            log_path.clone(),
            self.reg.log_max_bytes(),
            self.reg.log_keep(),
        )
        .map_err(|err| SupervisorError::Io {
            path: log_path,
            source: std::io::Error::other(err.to_string()),
        })?;

        let banner = format!("\n===== izumi start {stamp}: {}\n", cmd.join(" "));
        let _ = writer.write_bytes(banner.as_bytes());

        let env_map = self.reg.env_for(svc, None);
        let mut command = Command::new(program);
        command
            .args(args)
            .current_dir(cwd)
            .env_clear()
            .envs(&env_map)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        #[cfg(windows)]
        {
            const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW);
        }

        let mut child = command
            .spawn()
            .map_err(|source| SupervisorError::SpawnFailed {
                // CLONE_REASON: attach service name to spawn error
                service: svc.name.clone(),
                source,
            })?;

        let pid = child.id().unwrap_or(0);
        let (tx, mut rx) = mpsc::channel::<Vec<u8>>(LOG_CHANNEL_CAPACITY);

        if let Some(stdout) = child.stdout.take() {
            // CLONE_REASON: share bounded mpsc sender with stdout reader task
            let tx_out = tx.clone();
            tokio::spawn(async move {
                pump_reader(stdout, tx_out).await;
            });
        }
        if let Some(stderr) = child.stderr.take() {
            // CLONE_REASON: share bounded mpsc sender with stderr reader task
            let tx_err = tx.clone();
            tokio::spawn(async move {
                pump_reader(stderr, tx_err).await;
            });
        }
        drop(tx);

        let writer_handle = tokio::task::spawn_blocking(move || {
            while let Some(line) = rx.blocking_recv() {
                if writer.write_bytes(&line).is_err() {
                    break;
                }
            }
            writer.close();
        });

        if let Ok(mut map) = self.children.lock() {
            map.insert(pid, child);
        }
        if let Ok(mut tasks) = self.log_tasks.lock() {
            tasks.insert(pid, writer_handle);
        }
        if let Ok(mut desired) = self.desired.lock() {
            // CLONE_REASON: record running desired state under owned service name
            desired.insert(svc.name.clone(), "running".to_string());
        }

        let st_json = json!({
            "pid": pid,
            "command": cmd,
            "cwd": cwd.to_string_lossy(),
            "started_at": stamp,
            "desired_state": "running",
        });
        write_json_file(&self.state_path(&svc.name), &st_json)?;
        Ok(pid)
    }

    async fn terminate_pid(&self, pid: u32, timeout: Duration) {
        if pid == 0 {
            return;
        }

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T"])
                .creation_flags(CREATE_NO_WINDOW)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;

            let wait_cap = timeout.min(Duration::from_secs(3));
            let deadline = tokio::time::Instant::now() + wait_cap;
            while tokio::time::Instant::now() < deadline && self.pid_alive(pid) {
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            if self.pid_alive(pid) {
                let _ = Command::new("taskkill")
                    .args(["/PID", &pid.to_string(), "/T", "/F"])
                    .creation_flags(CREATE_NO_WINDOW)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await;
                tokio::time::sleep(Duration::from_millis(200)).await;
                let _ = self.pid_alive(pid);
            }
        }

        #[cfg(unix)]
        {
            let pid_str = pid.to_string();
            let _ = Command::new("kill")
                .args(["-TERM", &pid_str])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .await;

            let deadline = tokio::time::Instant::now() + timeout;
            while tokio::time::Instant::now() < deadline && self.pid_alive(pid) {
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            if self.pid_alive(pid) {
                let _ = Command::new("kill")
                    .args(["-KILL", &pid_str])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .await;
                tokio::time::sleep(Duration::from_millis(200)).await;
                let _ = self.pid_alive(pid);
            }
        }

        // Ensure owned child handle is dropped/reaped and log task is cleaned up.
        if let Ok(mut map) = self.children.lock() {
            if let Some(child) = map.get_mut(&pid) {
                let _ = child.try_wait();
            }
            if !os_pid_alive(pid) {
                map.remove(&pid);
            }
        }
        self.drain_log_task(pid, Duration::from_millis(200)).await;
    }
}

async fn pump_reader<R>(reader: R, tx: mpsc::Sender<Vec<u8>>)
where
    R: tokio::io::AsyncRead + Unpin,
{
    let mut buf_reader = BufReader::new(reader);
    let mut line = Vec::new();
    loop {
        line.clear();
        match buf_reader.read_until(b'\n', &mut line).await {
            Ok(0) => break,
            Ok(_) => {
                let owned = std::mem::take(&mut line);
                if tx.send(owned).await.is_err() {
                    break;
                }
            }
            Err(_) => break,
        }
    }
}

fn write_json_file<T: Serialize>(path: &Path, value: &T) -> Result<(), SupervisorError> {
    let text = serde_json::to_string(value).map_err(|err| SupervisorError::Io {
        path: path.to_path_buf(),
        source: std::io::Error::other(err.to_string()),
    })?;
    fs::write(path, text).map_err(|source| SupervisorError::Io {
        path: path.to_path_buf(),
        source,
    })
}

fn program_exists(program: &str, cwd: &Path) -> bool {
    let direct = Path::new(program);
    if direct.is_file() || cwd.join(direct).is_file() {
        return true;
    }
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path_var) {
        if dir.join(program).is_file() {
            return true;
        }
        #[cfg(windows)]
        {
            for ext in [".exe", ".cmd", ".bat", ".com"] {
                if dir.join(format!("{program}{ext}")).is_file() {
                    return true;
                }
            }
        }
    }
    false
}
