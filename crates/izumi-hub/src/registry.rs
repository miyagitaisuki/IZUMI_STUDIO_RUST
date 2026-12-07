//! Service registry of the Izumi Studio ecosystem (ported from `hub/izumi/registry.py`, Chặng 6.2).
//!
//! Loads built-in defaults for repositories, services, shared environment variables, and MCP
//! profiles, deep-merges overrides from `izumi.json`, resolves paths and `{placeholder}` values,
//! validates dependency graphs (rejecting cycles and unknown keys), and computes topological start
//! order.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use thiserror::Error;

/// Executable suffix on the current platform (`".exe"` on Windows, `""` elsewhere).
pub const EXE_SUFFIX: &str = if cfg!(windows) { ".exe" } else { "" };

/// Repository key representing the unified monorepo root.
pub const STUDIO_REPO: &str = "studio";

/// Monorepo relative paths for bundled sub-repositories.
pub const MONO_PATHS: &[(&str, &str)] = &[
    ("opencut", "apps/opencut"),
    ("line_cut", "packages/line_cut"),
    ("imeji", "services/imeji"),
    ("textts", "services/textts"),
    ("izumi_blender", "packages/izumi_blender"),
];

/// Sub-repositories sharing the root Bun workspace in monorepo layout.
pub const BUN_WORKSPACE_REPOS: &[&str] = &["opencut", "line_cut"];

/// Default MCP tool deny patterns (publishing and uploading always require human approval).
pub const DEFAULT_MCP_DENY: &[&str] = &["*publish*", "*upload*"];

/// Separator used between service name and tool name in public MCP tool identifiers.
pub const MCP_NAME_SEP: &str = "__";

const KNOWN_SERVICE_KEYS: &[&str] = &[
    "title",
    "kind",
    "repo",
    "cwd",
    "command",
    "host",
    "port",
    "health",
    "url_env",
    "depends_on",
    "env",
    "mcp",
    "python",
    "binary",
    "start_timeout",
    "description",
    "links",
    "data_dirs",
    "enabled",
    "group",
    "commands",
];

/// Errors returned while loading, validating, or querying a [`Registry`].
#[derive(Debug, Error)]
pub enum RegistryError {
    /// Failed to read `izumi.json` from disk.
    #[error("failed to read config {path}: {source}")]
    ReadConfig {
        /// Path that could not be read.
        path: PathBuf,
        /// Underlying I/O error.
        #[source]
        source: std::io::Error,
    },

    /// `izumi.json` contained invalid JSON.
    #[error("{path}: invalid json at line {line}: {message}")]
    InvalidJson {
        /// Path that failed to parse.
        path: PathBuf,
        /// 1-based line number reported by `serde_json`.
        line: usize,
        /// Parser error message.
        message: String,
    },

    /// `layout` was not one of `auto`, `mono`, or `workspace`.
    #[error("layout must be auto, mono, or workspace (got '{value}')")]
    InvalidLayout {
        /// The invalid layout string.
        value: String,
    },

    /// Service entry contained one or more unrecognized keys.
    #[error("service '{service}': unknown keys {keys:?}")]
    UnknownServiceKeys {
        /// Service identifier.
        service: String,
        /// Sorted list of unknown keys.
        keys: Vec<String>,
    },

    /// Service `kind` was not `daemon`, `external`, or `tool`.
    #[error("service '{service}': kind must be daemon, external, or tool (got '{kind}')")]
    InvalidServiceKind {
        /// Service identifier.
        service: String,
        /// The invalid kind value.
        kind: String,
    },

    /// Daemon service was missing a non-empty `command`.
    #[error("service '{service}': daemon requires a non-empty 'command'")]
    MissingDaemonCommand {
        /// Service identifier.
        service: String,
    },

    /// Service referenced a repository key that does not exist.
    #[error("service '{service}': repo '{repo}' is not declared")]
    UnknownRepo {
        /// Service identifier.
        service: String,
        /// Missing repository key.
        repo: String,
    },

    /// Service listed a dependency that does not exist.
    #[error("service '{service}': dependency '{dependency}' does not exist")]
    UnknownDependency {
        /// Service identifier.
        service: String,
        /// Missing dependency name.
        dependency: String,
    },

    /// Service dependency graph contained a cycle.
    #[error("dependency cycle: {chain}")]
    DependencyCycle {
        /// Cycle path formatted as `a -> b -> a`.
        chain: String,
    },

    /// Requested service name was not found in the registry.
    #[error("unknown service '{name}'; available: {available}")]
    ServiceNotFound {
        /// Requested service name.
        name: String,
        /// Comma-separated list of known service names.
        available: String,
    },

    /// Requested MCP profile name was not found in the registry.
    #[error("unknown mcp profile '{name}'; available: {available}")]
    UnknownMcpProfile {
        /// Requested profile name.
        name: String,
        /// Comma-separated list of known profile names.
        available: String,
    },

    /// A field inside `izumi.json` had an invalid type or value.
    #[error("invalid config field '{field}': {detail}")]
    InvalidConfigField {
        /// Field name or path.
        field: String,
        /// Explanation of the mismatch.
        detail: String,
    },
}

/// Service runtime kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceKind {
    /// Managed HTTP daemon started and stopped by Hub.
    Daemon,
    /// External desktop/standalone application checked by Hub only.
    External,
    /// Command-line tool (optionally exposing an MCP server).
    Tool,
}

impl ServiceKind {
    /// Returns the lowercase wire name (`"daemon"`, `"external"`, `"tool"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Daemon => "daemon",
            Self::External => "external",
            Self::Tool => "tool",
        }
    }
}

/// Repository layout mode configured in `izumi.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LayoutMode {
    /// Use monorepo layout when all [`MONO_PATHS`] directories exist under studio root.
    Auto,
    /// Force unified monorepo layout.
    Mono,
    /// Force legacy multi-repo workspace layout.
    Workspace,
}

/// MCP server configuration attached to a [`Service`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpConfig {
    /// Command tokens used to spawn the MCP server.
    #[serde(default)]
    pub command: Vec<String>,
    /// Extra environment variables (supporting `{placeholder}` expansion).
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Additional tool deny glob patterns scoped to this service.
    #[serde(default)]
    pub deny: Vec<String>,
    /// Optional tool allowlist glob patterns scoped to this service.
    #[serde(default)]
    pub allow: Option<Vec<String>>,
}

/// Registered repository metadata and resolved local path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Repo {
    /// Unique repository key (e.g. `"opencut"`, `"textts"`).
    pub key: String,
    /// Human-readable repository title.
    pub title: String,
    /// Resolved local directory, if found or explicitly configured.
    pub path: Option<PathBuf>,
    /// Upstream Git URL, if known.
    pub url: String,
    /// Dependency installation commands run in `path`.
    pub install: Vec<String>,
    /// Whether this repository lives inside the unified studio monorepo.
    pub in_studio: bool,
}

/// Registered service specification.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Service {
    /// Unique service identifier.
    pub name: String,
    /// Human-readable service title.
    pub title: String,
    /// Service kind (`daemon`, `external`, or `tool`).
    pub kind: ServiceKind,
    /// Owning repository key, if any.
    pub repo: Option<String>,
    /// Working directory relative to the owning repository.
    pub cwd: String,
    /// Command tokens (supporting `{placeholder}` expansion).
    pub command: Vec<String>,
    /// Bind host (defaults to `"127.0.0.1"`).
    pub host: String,
    /// Listening TCP port, if the service serves HTTP.
    pub port: Option<u16>,
    /// Relative HTTP health endpoint path (e.g. `"/health"`).
    pub health: Option<String>,
    /// Environment variable name exported for service discovery (e.g. `"TEXTTS_URL"`).
    pub url_env: Option<String>,
    /// Names of services that must start before this service.
    pub depends_on: Vec<String>,
    /// Service-specific environment overrides.
    pub env: BTreeMap<String, String>,
    /// Optional MCP server configuration.
    pub mcp: Option<McpConfig>,
    /// Explicit Python interpreter override.
    pub python: Option<String>,
    /// Explicit binary path template (e.g. `"{opencut_bin}"`).
    pub binary: Option<String>,
    /// Startup readiness timeout in seconds.
    pub start_timeout: f64,
    /// Human-readable description.
    pub description: String,
    /// Named dashboard links (label -> relative path).
    pub links: BTreeMap<String, String>,
    /// Named data directories (label -> relative path) tracked for disk usage.
    pub data_dirs: BTreeMap<String, String>,
    /// Whether the service is enabled.
    pub enabled: bool,
    /// Optional group name for starting/stopping related services together.
    pub group: Option<String>,
    /// Optional command catalog specification (`openapi`, `mcp`, `cli`).
    pub commands: Option<Value>,
}

impl Service {
    /// Base HTTP URL (`http://{host}:{port}`) if a port is configured.
    #[must_use]
    pub fn url(&self) -> Option<String> {
        self.port.map(|port| format!("http://{}:{port}", self.host))
    }

    /// Full HTTP health-check URL if both `port` and non-empty `health` path are configured.
    #[must_use]
    pub fn health_url(&self) -> Option<String> {
        let base = self.url()?;
        let health = self.health.as_deref().filter(|h| !h.is_empty())?;
        Some(format!("{base}{health}"))
    }
}

/// Resolved MCP profile returned by [`Registry::mcp_profile`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedMcpProfile {
    /// Profile name (e.g. `"full"`, `"video"`, `"ops"`).
    pub name: String,
    /// Human-readable description.
    pub description: String,
    /// Ordered list of enabled service names included in this profile.
    pub services: Vec<String>,
    /// Per-service allowlist glob patterns.
    pub allow: BTreeMap<String, Vec<String>>,
}

/// Checks whether `studio` contains all monorepo sub-directories defined in [`MONO_PATHS`].
#[must_use]
pub fn is_mono(studio: &Path) -> bool {
    MONO_PATHS.iter().all(|(_, rel)| studio.join(rel).is_dir())
}

/// Formats a public MCP tool name (`"textts"` + `"textts_create_audio"` -> `"textts__create_audio"`).
///
/// Mirrors `hub/izumi/mcp_gateway.py:public_name`.
#[must_use]
pub fn mcp_public_name(service: &str, tool: &str) -> String {
    let prefix = format!("{service}_");
    let short = match tool.strip_prefix(&prefix) {
        Some(rest) if !rest.is_empty() => rest,
        _ => tool,
    };
    format!("{service}{MCP_NAME_SEP}{short}")
}

/// Resolves the default `izumi.json` path (`IZUMI_CONFIG` env var or `<hub_root>/izumi.json`).
#[must_use]
pub fn config_path(hub_root: &Path) -> PathBuf {
    if let Some(env) = env_non_empty("IZUMI_CONFIG") {
        return PathBuf::from(env);
    }
    hub_root.join("izumi.json")
}

/// Service registry holding merged configuration, repositories, services, and MCP profiles.
#[derive(Debug, Clone)]
pub struct Registry {
    hub_root: PathBuf,
    studio: PathBuf,
    config: Map<String, Value>,
    mono: bool,
    workspace: PathBuf,
    state_dir: PathBuf,
    python: String,
    hub_host: String,
    hub_port: u16,
    log_max_bytes: u64,
    log_keep: usize,
    mcp_deny: Vec<String>,
    mcp_profiles: Map<String, Value>,
    repo_order: Vec<String>,
    repos: HashMap<String, Repo>,
    service_order: Vec<String>,
    services: HashMap<String, Service>,
}

impl Registry {
    /// Builds a [`Registry`] from a JSON configuration object and `hub_root` directory.
    ///
    /// # Errors
    ///
    /// Returns a [`RegistryError`] if `config` is not a JSON object, `layout` is invalid, a
    /// service contains unknown keys / invalid `kind` / missing daemon `command` / unknown repo or
    /// dependency, or the service dependency graph contains a cycle.
    pub fn from_value(config: Value, hub_root: PathBuf) -> Result<Self, RegistryError> {
        let config_map = match config {
            Value::Null => Map::new(),
            Value::Object(map) => map,
            other => {
                return Err(RegistryError::InvalidConfigField {
                    field: "root".to_string(),
                    detail: format!("expected JSON object, got {other}"),
                });
            }
        };

        let studio = hub_root
            .parent()
            .map(Path::to_path_buf)
            // CLONE_REASON: fallback to hub_root when it has no parent directory
            .unwrap_or_else(|| hub_root.clone());

        let layout_str = config_map
            .get("layout")
            .and_then(Value::as_str)
            .unwrap_or("auto");
        let layout = match layout_str {
            "auto" => LayoutMode::Auto,
            "mono" => LayoutMode::Mono,
            "workspace" => LayoutMode::Workspace,
            other => {
                return Err(RegistryError::InvalidLayout {
                    value: other.to_string(),
                });
            }
        };

        let mono = match layout {
            LayoutMode::Mono => true,
            LayoutMode::Workspace => false,
            LayoutMode::Auto => is_mono(&studio),
        };

        let workspace = if let Some(ws) = config_map.get("workspace").and_then(Value::as_str) {
            expand_tilde(ws)
        } else if mono {
            studio
                .parent()
                .map(Path::to_path_buf)
                // CLONE_REASON: fallback to studio when studio has no parent directory
                .unwrap_or_else(|| studio.clone())
        } else {
            // CLONE_REASON: workspace defaults to hub_root parent (studio) in non-mono layout
            studio.clone()
        };

        let state_dir = config_map
            .get("state_dir")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| hub_root.join(".izumi"));

        let python = config_map
            .get("python")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(ToString::to_string)
            .unwrap_or_else(default_python);

        let hub_obj = config_map.get("hub").and_then(Value::as_object);
        let hub_host = hub_obj
            .and_then(|h| h.get("host"))
            .and_then(Value::as_str)
            .unwrap_or("127.0.0.1")
            .to_string();
        let hub_port = match hub_obj.and_then(|h| h.get("port")) {
            None | Some(Value::Null) => 8700,
            Some(v) => parse_u16_field("hub.port", v)?,
        };

        let logs_obj = config_map.get("logs").and_then(Value::as_object);
        let log_max_mb = logs_obj
            .and_then(|l| l.get("max_mb"))
            .and_then(Value::as_f64)
            .unwrap_or(10.0);
        let log_max_bytes = (log_max_mb.max(0.0) * 1024.0 * 1024.0) as u64;
        let log_keep = logs_obj
            .and_then(|l| l.get("keep"))
            .and_then(Value::as_u64)
            .map(|n| n as usize)
            .unwrap_or(5);

        let mcp_obj = config_map.get("mcp").and_then(Value::as_object);
        let mcp_deny = match mcp_obj.and_then(|m| m.get("deny")) {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect(),
            _ => DEFAULT_MCP_DENY.iter().map(|s| (*s).to_string()).collect(),
        };

        let default_profiles = default_mcp_profiles();
        let mcp_profiles = match mcp_obj
            .and_then(|m| m.get("profiles"))
            .and_then(Value::as_object)
        {
            Some(ov) => deep_merge_map(&default_profiles, ov),
            None => default_profiles,
        };

        let (repo_order, repos) = load_repos(&config_map, &workspace, &studio, mono);
        let (service_order, services) = load_services(&config_map, &repos)?;

        Ok(Self {
            hub_root,
            studio,
            config: config_map,
            mono,
            workspace,
            state_dir,
            python,
            hub_host,
            hub_port,
            log_max_bytes,
            log_keep,
            mcp_deny,
            mcp_profiles,
            repo_order,
            repos,
            service_order,
            services,
        })
    }

    /// Loads a [`Registry`] from a JSON file path (or defaults when the file does not exist).
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::ReadConfig`] if the file exists but cannot be read,
    /// [`RegistryError::InvalidJson`] if parsing fails, or any validation error from
    /// [`Self::from_value`].
    pub fn load(path: Option<&Path>, hub_root: PathBuf) -> Result<Self, RegistryError> {
        let cfg_path = match path {
            Some(p) => p.to_path_buf(),
            None => config_path(&hub_root),
        };
        let value = if cfg_path.is_file() {
            let text = std::fs::read_to_string(&cfg_path).map_err(|source| {
                RegistryError::ReadConfig {
                    // CLONE_REASON: attach path to error context
                    path: cfg_path.clone(),
                    source,
                }
            })?;
            serde_json::from_str::<Value>(&text).map_err(|err| RegistryError::InvalidJson {
                path: cfg_path,
                line: err.line(),
                message: err.to_string(),
            })?
        } else {
            Value::Object(Map::new())
        };
        Self::from_value(value, hub_root)
    }

    /// Returns the hub directory root.
    #[must_use]
    pub fn hub_root(&self) -> &Path {
        &self.hub_root
    }

    /// Returns the studio root directory (`hub_root.parent()`).
    #[must_use]
    pub fn studio(&self) -> &Path {
        &self.studio
    }

    /// Returns `true` when operating in unified monorepo layout.
    #[must_use]
    pub const fn is_mono_layout(&self) -> bool {
        self.mono
    }

    /// Returns the resolved workspace root directory.
    #[must_use]
    pub fn workspace(&self) -> &Path {
        &self.workspace
    }

    /// Returns the runtime state directory (defaults to `<hub_root>/.izumi`).
    #[must_use]
    pub fn state_dir(&self) -> &Path {
        &self.state_dir
    }

    /// Returns the merged raw configuration object (`izumi.json` overrides).
    #[must_use]
    pub fn config(&self) -> &Map<String, Value> {
        &self.config
    }

    /// Returns the configured Hub bind host.
    #[must_use]
    pub fn hub_host(&self) -> &str {
        &self.hub_host
    }

    /// Returns the configured Hub bind port.
    #[must_use]
    pub const fn hub_port(&self) -> u16 {
        self.hub_port
    }

    /// Returns the maximum log file size in bytes before rotation.
    #[must_use]
    pub const fn log_max_bytes(&self) -> u64 {
        self.log_max_bytes
    }

    /// Returns the number of rotated log files to retain.
    #[must_use]
    pub const fn log_keep(&self) -> usize {
        self.log_keep
    }

    /// Returns the default Python interpreter path.
    #[must_use]
    pub fn python(&self) -> &str {
        &self.python
    }

    /// Returns the global MCP deny glob patterns.
    #[must_use]
    pub fn mcp_deny_patterns(&self) -> &[String] {
        &self.mcp_deny
    }

    /// Looks up a repository by key.
    #[must_use]
    pub fn repo(&self, key: &str) -> Option<&Repo> {
        self.repos.get(key)
    }

    /// Iterates over all repositories in deterministic declaration order.
    pub fn repos(&self) -> impl Iterator<Item = &Repo> {
        self.repo_order.iter().filter_map(|k| self.repos.get(k))
    }

    /// Returns repositories that maintain their own Git history (excluding monorepo sub-dirs).
    #[must_use]
    pub fn git_repos(&self) -> Vec<&Repo> {
        self.repos().filter(|r| !r.in_studio).collect()
    }

    /// Looks up a service by name.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::ServiceNotFound`] if `name` is not registered.
    pub fn get(&self, name: &str) -> Result<&Service, RegistryError> {
        self.services
            .get(name)
            .ok_or_else(|| RegistryError::ServiceNotFound {
                name: name.to_string(),
                available: self.service_order.join(", "),
            })
    }

    /// Iterates over all registered services in declaration order.
    pub fn services(&self) -> impl Iterator<Item = &Service> {
        self.service_order
            .iter()
            .filter_map(|k| self.services.get(k))
    }

    /// Returns all currently enabled services in declaration order.
    #[must_use]
    pub fn enabled(&self) -> Vec<&Service> {
        self.services().filter(|s| s.enabled).collect()
    }

    /// Computes topological startup order (dependencies before dependents).
    ///
    /// When `names` is empty, computes startup order for all enabled services.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::ServiceNotFound`] if any name in `names` does not exist.
    pub fn start_order(&self, names: &[&str]) -> Result<Vec<&Service>, RegistryError> {
        let roots: Vec<&str> = if names.is_empty() {
            self.enabled()
                .into_iter()
                .map(|s| s.name.as_str())
                .collect()
        } else {
            names.to_vec()
        };

        let mut order: Vec<&str> = Vec::with_capacity(self.services.len());
        let mut seen: HashSet<&str> = HashSet::with_capacity(self.services.len());

        fn visit<'a>(
            reg: &'a Registry,
            name: &'a str,
            seen: &mut HashSet<&'a str>,
            order: &mut Vec<&'a str>,
        ) -> Result<(), RegistryError> {
            let svc = reg.get(name)?;
            if !seen.insert(svc.name.as_str()) {
                return Ok(());
            }
            for dep in &svc.depends_on {
                if let Some(dep_svc) = reg.services.get(dep) {
                    if dep_svc.enabled {
                        visit(reg, dep_svc.name.as_str(), seen, order)?;
                    }
                }
            }
            order.push(svc.name.as_str());
            Ok(())
        }

        for root in roots {
            visit(self, root, &mut seen, &mut order)?;
        }

        let mut resolved = Vec::with_capacity(order.len());
        for name in order {
            resolved.push(self.get(name)?);
        }
        Ok(resolved)
    }

    /// Expands `names` to include enabled services sharing the same `group`, preserving order.
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::ServiceNotFound`] if any name in `names` does not exist.
    pub fn with_group(&self, names: &[&str]) -> Result<Vec<String>, RegistryError> {
        let mut out: Vec<String> = Vec::new();
        for &name in names {
            let svc = self.get(name)?;
            push_unique(&mut out, &svc.name);
            if let Some(group) = svc.group.as_deref() {
                for other in self.services() {
                    if other.enabled && other.group.as_deref() == Some(group) {
                        push_unique(&mut out, &other.name);
                    }
                }
            }
        }
        Ok(out)
    }

    /// Returns all direct and transitive dependents of `name`.
    #[must_use]
    pub fn dependents(&self, name: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut frontier: Vec<String> = vec![name.to_string()];
        while let Some(cur) = frontier.pop() {
            for svc in self.services() {
                if svc.depends_on.iter().any(|d| d == &cur)
                    && !out.iter().any(|existing| existing == &svc.name)
                {
                    // CLONE_REASON: store owned service name in result and BFS frontier
                    out.push(svc.name.clone());
                    // CLONE_REASON: enqueue service name for transitive dependent discovery
                    frontier.push(svc.name.clone());
                }
            }
        }
        out
    }

    /// Resolves the repository directory for `svc`, if it declares one.
    #[must_use]
    pub fn repo_path(&self, svc: &Service) -> Option<&Path> {
        let key = svc.repo.as_deref()?;
        self.repos.get(key)?.path.as_deref()
    }

    /// Resolves the working directory for `svc`.
    #[must_use]
    pub fn workdir(&self, svc: &Service) -> PathBuf {
        match self.repo_path(svc) {
            None => {
                // CLONE_REASON: return owned working directory path
                self.hub_root.clone()
            }
            Some(base) if svc.cwd.is_empty() => base.to_path_buf(),
            Some(base) => base.join(&svc.cwd),
        }
    }

    /// Resolves the Python interpreter for `svc`: service override > repo venv > registry default.
    #[must_use]
    pub fn python_for(&self, svc: &Service) -> String {
        if let Some(py) = svc.python.as_deref().filter(|s| !s.is_empty()) {
            return py.to_string();
        }
        if let Some(base) = self.repo_path(svc) {
            for venv in [".venv", "venv"] {
                for (dir, exe) in [("Scripts", "python.exe"), ("bin", "python")] {
                    let cand = base.join(venv).join(dir).join(exe);
                    if cand.is_file() {
                        return cand.to_string_lossy().into_owned();
                    }
                }
            }
        }
        // CLONE_REASON: return owned default python path string
        self.python.clone()
    }

    /// Resolves the `opencut` CLI binary path.
    #[must_use]
    pub fn opencut_bin(&self) -> String {
        if let Some(env) = env_non_empty("OPENCUT_BIN") {
            return env;
        }
        match self.repos.get("opencut").and_then(|r| r.path.as_deref()) {
            Some(base) => base
                .join("target")
                .join("release")
                .join(format!("opencut{EXE_SUFFIX}"))
                .to_string_lossy()
                .into_owned(),
            None => format!("opencut{EXE_SUFFIX}"),
        }
    }

    /// Resolves the headless Blender executable path.
    #[must_use]
    pub fn blender_bin(&self) -> String {
        if let Some(env) = env_non_empty("BLENDER_BIN") {
            return env;
        }
        if let Some(cfg) = self
            .config
            .get("blender_bin")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            return cfg.to_string();
        }

        let name = format!("blender{EXE_SUFFIX}");
        let tools_dir = self.studio.join("data").join("tools").join("blender");
        if let Ok(entries) = std::fs::read_dir(&tools_dir) {
            let mut candidates: Vec<(Vec<u64>, PathBuf)> = entries
                .flatten()
                .filter_map(|entry| {
                    let dir_path = entry.path();
                    if !dir_path.is_dir() {
                        return None;
                    }
                    let bin = dir_path.join(&name);
                    if !bin.is_file() {
                        return None;
                    }
                    let version = extract_version_key(&entry.file_name().to_string_lossy());
                    Some((version, bin))
                })
                .collect();
            candidates.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
            if let Some((_, best)) = candidates.pop() {
                return best.to_string_lossy().into_owned();
            }
        }
        name
    }

    /// Resolves the AivisSpeech Engine executable path.
    #[must_use]
    pub fn aivis_bin(&self) -> String {
        if let Some(env) = env_non_empty("AIVIS_BIN") {
            return env;
        }
        if let Some(cfg) = self
            .config
            .get("aivis_bin")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            return cfg.to_string();
        }
        if cfg!(windows) {
            let appdata = std::env::var("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_else(|_| user_home().join("AppData").join("Roaming"));
            let base = appdata.join("textts-gui").join("aivis");
            let preferred = base.join("Windows-x64").join("run.exe");
            if preferred.is_file() {
                return preferred.to_string_lossy().into_owned();
            }
            if let Some(found) = find_first_named_file(&base, "run.exe") {
                return found.to_string_lossy().into_owned();
            }
            return preferred.to_string_lossy().into_owned();
        }
        "aivisspeech-engine".to_string()
    }

    /// Computes placeholder key-value pairs for expanding commands and env vars of `svc`.
    #[must_use]
    pub fn placeholders(&self, svc: &Service) -> BTreeMap<String, String> {
        let mut ph = BTreeMap::new();
        ph.insert("python".to_string(), self.python_for(svc));
        // CLONE_REASON: populate placeholder map with service host string
        ph.insert("host".to_string(), svc.host.clone());
        ph.insert(
            "port".to_string(),
            svc.port.map(|p| p.to_string()).unwrap_or_default(),
        );
        ph.insert("url".to_string(), svc.url().unwrap_or_default());
        ph.insert(
            "repo".to_string(),
            self.repo_path(svc)
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
        ph.insert(
            "hub".to_string(),
            self.hub_root.to_string_lossy().into_owned(),
        );
        ph.insert("exe".to_string(), EXE_SUFFIX.to_string());
        ph.insert("opencut_bin".to_string(), self.opencut_bin());
        ph.insert("blender_bin".to_string(), self.blender_bin());
        ph.insert("aivis_bin".to_string(), self.aivis_bin());
        ph
    }

    /// Expands `{placeholder}` tokens in `values` using `svc`'s placeholder map.
    #[must_use]
    pub fn expand(&self, svc: &Service, values: &[String]) -> Vec<String> {
        let ph = self.placeholders(svc);
        values.iter().map(|v| fill_placeholders(v, &ph)).collect()
    }

    /// Expands the command tokens for `svc`.
    #[must_use]
    pub fn command_for(&self, svc: &Service) -> Vec<String> {
        self.expand(svc, &svc.command)
    }

    /// Computes shared cross-service path environment variables (`DEFAULT_SHARED_ENV` + overrides).
    #[must_use]
    pub fn shared_env(&self) -> BTreeMap<String, String> {
        let defaults = default_shared_env();
        let merged = match self.config.get("shared_env").and_then(Value::as_object) {
            Some(ov) => deep_merge_map(&defaults, ov),
            None => defaults,
        };
        let mut out = BTreeMap::new();
        for (key, item) in merged {
            let (tmpl, if_exists) = match &item {
                Value::String(s) => (s.as_str(), false),
                Value::Object(obj) => (
                    obj.get("path").and_then(Value::as_str).unwrap_or(""),
                    obj.get("if_exists")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                ),
                _ => continue,
            };
            let Some(val) = expand_repo_placeholders(tmpl, &self.repos) else {
                continue;
            };
            if val.is_empty() {
                continue;
            }
            let path = PathBuf::from(&val);
            if if_exists && !path.exists() {
                continue;
            }
            out.insert(key, path.to_string_lossy().into_owned());
        }
        out
    }

    /// Returns `*_URL` discovery environment variables for all services plus `IZUMI_HUB_URL`.
    #[must_use]
    pub fn service_urls(&self) -> BTreeMap<String, String> {
        let mut env = BTreeMap::new();
        for svc in self.services() {
            if let (Some(url_env), Some(url)) = (svc.url_env.as_deref(), svc.url()) {
                env.insert(url_env.to_string(), url);
            }
        }
        env.insert(
            "IZUMI_HUB_URL".to_string(),
            format!("http://{}:{}", self.hub_host, self.hub_port),
        );
        env
    }

    /// Returns extra tool directories (configured `tool_dirs` + `~/.proto/bin`) that exist on disk.
    #[must_use]
    pub fn tool_dirs(&self) -> Vec<PathBuf> {
        let mut cands: Vec<PathBuf> = self
            .config
            .get("tool_dirs")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(expand_tilde))
                    .collect()
            })
            .unwrap_or_default();
        cands.push(user_home().join(".proto").join("bin"));
        cands.into_iter().filter(|p| p.is_dir()).collect()
    }

    /// Builds the child process environment map for `svc`.
    #[must_use]
    pub fn env_for(
        &self,
        svc: &Service,
        extra: Option<&BTreeMap<String, String>>,
    ) -> BTreeMap<String, String> {
        let mut env: BTreeMap<String, String> = std::env::vars().collect();

        let path_key = env
            .keys()
            .find(|k| k.eq_ignore_ascii_case("PATH"))
            // CLONE_REASON: retain existing platform PATH key casing (e.g. Path on Windows)
            .cloned()
            .unwrap_or_else(|| "PATH".to_string());
        let existing_path = env.get(&path_key).map(String::as_str).unwrap_or("");
        let mut path_entries: Vec<PathBuf> = std::env::split_paths(existing_path).collect();
        let mut changed_path = false;
        for dir in self.tool_dirs() {
            if !path_entries.contains(&dir) {
                path_entries.push(dir);
                changed_path = true;
            }
        }
        if changed_path {
            if let Ok(joined) = std::env::join_paths(&path_entries) {
                env.insert(path_key, joined.to_string_lossy().into_owned());
            }
        }

        for (k, v) in self.shared_env() {
            env.insert(k, v);
        }
        for (k, v) in self.service_urls() {
            env.insert(k, v);
        }
        env.entry("PYTHONIOENCODING".to_string())
            .or_insert_with(|| "utf-8".to_string());
        env.entry("PYTHONUTF8".to_string())
            .or_insert_with(|| "1".to_string());
        env.entry("PYTHONUNBUFFERED".to_string())
            .or_insert_with(|| "1".to_string());

        let ph = self.placeholders(svc);
        for (k, v) in &svc.env {
            // CLONE_REASON: insert owned environment variable key into child env map
            env.insert(k.clone(), fill_placeholders(v, &ph));
        }
        if let Some(extra_map) = extra {
            for (k, v) in extra_map {
                // CLONE_REASON: insert owned extra environment variable key into child env map
                env.insert(k.clone(), fill_placeholders(v, &ph));
            }
        }
        env
    }

    /// Returns enabled services that declare an MCP server command.
    #[must_use]
    pub fn mcp_servers(&self) -> Vec<&Service> {
        self.enabled()
            .into_iter()
            .filter(|s| s.mcp.as_ref().is_some_and(|m| !m.command.is_empty()))
            .collect()
    }

    /// Returns all configured MCP profile names in sorted order.
    #[must_use]
    pub fn mcp_profile_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self.mcp_profiles.keys().cloned().collect();
        names.sort_unstable();
        names
    }

    /// Resolves a named MCP profile (defaults to `"full"` when `name` is `None`).
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::UnknownMcpProfile`] if the profile name is not defined.
    pub fn mcp_profile(&self, name: Option<&str>) -> Result<ResolvedMcpProfile, RegistryError> {
        let prof_name = name.unwrap_or("full");
        let Some(prof) = self.mcp_profiles.get(prof_name).and_then(Value::as_object) else {
            let mut keys: Vec<&str> = self.mcp_profiles.keys().map(String::as_str).collect();
            keys.sort_unstable();
            return Err(RegistryError::UnknownMcpProfile {
                name: prof_name.to_string(),
                available: keys.join(", "),
            });
        };

        let enabled_tools: Vec<String> = self
            .enabled()
            .into_iter()
            .filter(|s| {
                s.commands.is_some() || s.mcp.as_ref().is_some_and(|m| !m.command.is_empty())
            })
            // CLONE_REASON: collect owned service names for resolved profile
            .map(|s| s.name.clone())
            .collect();

        let services = match prof.get("services") {
            None | Some(Value::String(_)) => enabled_tools,
            Some(Value::Array(arr)) => arr
                .iter()
                .filter_map(Value::as_str)
                .filter(|n| enabled_tools.iter().any(|e| e == n))
                .map(ToString::to_string)
                .collect(),
            Some(_) => Vec::new(),
        };

        let mut allow = BTreeMap::new();
        if let Some(allow_obj) = prof.get("allow").and_then(Value::as_object) {
            for (svc_name, patterns) in allow_obj {
                if let Some(arr) = patterns.as_array() {
                    let list = arr
                        .iter()
                        .filter_map(|v| v.as_str().map(ToString::to_string))
                        .collect();
                    // CLONE_REASON: store owned service key in profile allow map
                    allow.insert(svc_name.clone(), list);
                }
            }
        }

        let description = prof
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();

        Ok(ResolvedMcpProfile {
            name: prof_name.to_string(),
            description,
            services,
            allow,
        })
    }

    /// Returns `true` when `tool` on `svc` is blocked by global or per-service MCP allow/deny rules.
    #[must_use]
    pub fn mcp_denied(&self, svc: &Service, tool: &str) -> bool {
        if let Some(allow) = svc.mcp.as_ref().and_then(|m| m.allow.as_deref()) {
            if !allow.iter().any(|p| glob_match(tool, p)) {
                return true;
            }
        }
        let tool_lower = tool.to_lowercase();
        let in_global = self
            .mcp_deny
            .iter()
            .any(|p| glob_match(&tool_lower, &p.to_lowercase()));
        if in_global {
            return true;
        }
        svc.mcp.as_ref().is_some_and(|m| {
            m.deny
                .iter()
                .any(|p| glob_match(&tool_lower, &p.to_lowercase()))
        })
    }

    /// Serializes a summary JSON object compatible with `hub/izumi/registry.py:to_dict`.
    #[must_use]
    pub fn to_summary_json(&self) -> Value {
        let mut repos_map = Map::new();
        for repo in self.repos() {
            repos_map.insert(
                // CLONE_REASON: JSON map key requires owned String
                repo.key.clone(),
                json!({
                    "title": repo.title,
                    "path": repo.path.as_ref().map(|p| p.to_string_lossy().into_owned()),
                    "url": repo.url,
                }),
            );
        }

        let mut services_map = Map::new();
        for svc in self.services() {
            services_map.insert(
                // CLONE_REASON: JSON map key requires owned String
                svc.name.clone(),
                json!({
                    "title": svc.title,
                    "kind": svc.kind.as_str(),
                    "repo": svc.repo,
                    "url": svc.url(),
                    "health": svc.health,
                    "depends_on": svc.depends_on,
                    "enabled": svc.enabled,
                    "description": svc.description,
                    "mcp": svc.mcp.is_some(),
                    "links": svc.links,
                    "commands": svc.commands.is_some(),
                }),
            );
        }

        json!({
            "workspace": self.workspace.to_string_lossy().into_owned(),
            "layout": if self.mono { "mono" } else { "workspace" },
            "hub": { "host": self.hub_host, "port": self.hub_port },
            "repos": repos_map,
            "services": services_map,
        })
    }

    /// Generates an initial `izumi.json` document describing this machine's detected repositories.
    #[must_use]
    pub fn init_config_json(&self) -> Value {
        let mut repos_map = Map::new();
        for repo in self.repos() {
            if !repo.in_studio && repo.key != STUDIO_REPO {
                if let Some(path) = repo.path.as_deref() {
                    repos_map.insert(
                        // CLONE_REASON: JSON map key requires owned String
                        repo.key.clone(),
                        Value::String(path.to_string_lossy().into_owned()),
                    );
                }
            }
        }
        json!({
            "layout": if self.mono { "mono" } else { "workspace" },
            "workspace": self.workspace.to_string_lossy().into_owned(),
            "python": self.python,
            "hub": { "host": self.hub_host, "port": self.hub_port },
            "repos": repos_map,
            "services": {},
            "mcp": { "deny": self.mcp_deny },
        })
    }
}

// ---------------------------------------------------------------------------
// Internal loading & validation helpers
// ---------------------------------------------------------------------------

fn load_repos(
    config: &Map<String, Value>,
    workspace: &Path,
    studio: &Path,
    mono: bool,
) -> (Vec<String>, HashMap<String, Repo>) {
    let defaults = default_repos();
    let overrides = config.get("repos").and_then(Value::as_object);

    let mut order: Vec<String> = defaults.iter().map(|(k, _)| (*k).to_string()).collect();
    if let Some(ov) = overrides {
        for key in ov.keys() {
            if !order.iter().any(|existing| existing == key) {
                // CLONE_REASON: record custom repository key in deterministic order
                order.push(key.clone());
            }
        }
    }

    let default_map: HashMap<&str, Value> = defaults.into_iter().collect();
    let mut repos: HashMap<String, Repo> = HashMap::with_capacity(order.len() + 1);

    for key in &order {
        let mut spec = match default_map.get(key.as_str()).and_then(Value::as_object) {
            Some(obj) => {
                // CLONE_REASON: clone base repository spec before applying overrides
                obj.clone()
            }
            None => Map::new(),
        };

        if let Some(ov_val) = overrides.and_then(|m| m.get(key)) {
            match ov_val {
                Value::String(path_str) => {
                    // CLONE_REASON: store overridden path string in spec
                    spec.insert("path".to_string(), Value::String(path_str.clone()));
                }
                Value::Object(ov_obj) => {
                    for (k, v) in ov_obj {
                        // CLONE_REASON: merge override key/value into repo spec
                        spec.insert(k.clone(), v.clone());
                    }
                }
                _ => {}
            }
        }

        let mut in_studio = false;
        let path = if let Some(raw_path) = spec
            .get("path")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
        {
            let expanded = expand_tilde(raw_path);
            if expanded.is_absolute() {
                Some(expanded)
            } else {
                Some(workspace.join(expanded))
            }
        } else if mono {
            if let Some((_, rel)) = MONO_PATHS.iter().find(|(k, _)| *k == key.as_str()) {
                in_studio = true;
                Some(studio.join(rel))
            } else {
                let cands = extract_candidates(&spec, key);
                find_dir_case_insensitive(workspace, &cands)
            }
        } else {
            let cands = extract_candidates(&spec, key);
            find_dir_case_insensitive(workspace, &cands)
        };

        let title = spec
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(key)
            .to_string();
        let url = spec
            .get("url")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let install = spec
            .get("install")
            .and_then(Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(|v| v.as_str().map(ToString::to_string))
                    .collect()
            })
            .unwrap_or_default();

        repos.insert(
            // CLONE_REASON: insert owned repository key into map
            key.clone(),
            Repo {
                // CLONE_REASON: store repository key inside Repo struct
                key: key.clone(),
                title,
                path,
                url,
                install,
                in_studio,
            },
        );
    }

    if mono && !repos.contains_key(STUDIO_REPO) {
        for &bun_repo in BUN_WORKSPACE_REPOS {
            if let Some(repo) = repos.get_mut(bun_repo) {
                if repo.in_studio {
                    repo.install
                        .retain(|cmd| !cmd.starts_with("bun ") && !cmd.starts_with("npm "));
                }
            }
        }
        order.push(STUDIO_REPO.to_string());
        repos.insert(
            STUDIO_REPO.to_string(),
            Repo {
                key: STUDIO_REPO.to_string(),
                title: "izumi-studio (repo gộp)".to_string(),
                path: Some(studio.to_path_buf()),
                url: String::new(),
                install: vec!["bun install".to_string()],
                in_studio: false,
            },
        );
    }

    (order, repos)
}

fn load_services(
    config: &Map<String, Value>,
    repos: &HashMap<String, Repo>,
) -> Result<(Vec<String>, HashMap<String, Service>), RegistryError> {
    let defaults = default_services();
    let overrides = config.get("services").and_then(Value::as_object);

    let mut order: Vec<String> = defaults.iter().map(|(k, _)| (*k).to_string()).collect();
    if let Some(ov) = overrides {
        for name in ov.keys() {
            if !order.iter().any(|existing| existing == name) {
                // CLONE_REASON: preserve custom service name in deterministic order
                order.push(name.clone());
            }
        }
    }

    let default_map: HashMap<&str, Value> = defaults.into_iter().collect();
    let mut services: HashMap<String, Service> = HashMap::with_capacity(order.len());

    for name in &order {
        let base_obj = match default_map.get(name.as_str()).and_then(Value::as_object) {
            Some(obj) => {
                // CLONE_REASON: clone base service spec before merging overrides
                obj.clone()
            }
            None => Map::new(),
        };
        let merged = match overrides.and_then(|m| m.get(name)) {
            Some(Value::Object(ov_obj)) => deep_merge_map(&base_obj, ov_obj),
            Some(Value::Null) | None => base_obj,
            Some(other) => {
                return Err(RegistryError::InvalidConfigField {
                    field: format!("services.{name}"),
                    detail: format!("expected JSON object, got {other}"),
                });
            }
        };

        let mut unknown: Vec<String> = merged
            .keys()
            .filter(|k| !KNOWN_SERVICE_KEYS.contains(&k.as_str()))
            // CLONE_REASON: collect unknown key names for error reporting
            .cloned()
            .collect();
        if !unknown.is_empty() {
            unknown.sort();
            return Err(RegistryError::UnknownServiceKeys {
                // CLONE_REASON: attach service name to error
                service: name.clone(),
                keys: unknown,
            });
        }

        let svc = parse_service(name, &merged)?;
        if svc.kind == ServiceKind::Daemon && svc.command.is_empty() {
            return Err(RegistryError::MissingDaemonCommand {
                // CLONE_REASON: attach service name to error
                service: name.clone(),
            });
        }
        if let Some(repo_key) = svc.repo.as_deref() {
            if !repos.contains_key(repo_key) {
                return Err(RegistryError::UnknownRepo {
                    // CLONE_REASON: attach service name to error
                    service: name.clone(),
                    repo: repo_key.to_string(),
                });
            }
        }
        // CLONE_REASON: map key requires owned service name
        services.insert(name.clone(), svc);
    }

    for name in &order {
        if let Some(svc) = services.get(name) {
            for dep in &svc.depends_on {
                if !services.contains_key(dep) {
                    return Err(RegistryError::UnknownDependency {
                        // CLONE_REASON: attach service name to error
                        service: svc.name.clone(),
                        // CLONE_REASON: attach missing dependency name to error
                        dependency: dep.clone(),
                    });
                }
            }
        }
    }

    check_cycles(&order, &services)?;
    Ok((order, services))
}

fn parse_service(name: &str, spec: &Map<String, Value>) -> Result<Service, RegistryError> {
    let kind_str = spec.get("kind").and_then(Value::as_str).unwrap_or("daemon");
    let kind = match kind_str {
        "daemon" => ServiceKind::Daemon,
        "external" => ServiceKind::External,
        "tool" => ServiceKind::Tool,
        other => {
            return Err(RegistryError::InvalidServiceKind {
                service: name.to_string(),
                kind: other.to_string(),
            });
        }
    };

    let port = match spec.get("port") {
        None | Some(Value::Null) => None,
        Some(v) => Some(parse_u16_field(&format!("services.{name}.port"), v)?),
    };

    let mcp = match spec.get("mcp") {
        None | Some(Value::Null) => None,
        Some(val) => Some(
            // CLONE_REASON: deserialize owned MCP config from merged JSON value
            serde_json::from_value::<McpConfig>(val.clone()).map_err(|err| {
                RegistryError::InvalidConfigField {
                    field: format!("services.{name}.mcp"),
                    detail: err.to_string(),
                }
            })?,
        ),
    };

    Ok(Service {
        name: name.to_string(),
        title: spec
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or(name)
            .to_string(),
        kind,
        repo: opt_string(spec.get("repo")),
        cwd: spec
            .get("cwd")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        command: string_vec(spec.get("command")),
        host: spec
            .get("host")
            .and_then(Value::as_str)
            .unwrap_or("127.0.0.1")
            .to_string(),
        port,
        health: opt_string(spec.get("health")),
        url_env: opt_string(spec.get("url_env")),
        depends_on: string_vec(spec.get("depends_on")),
        env: string_map(spec.get("env")),
        mcp,
        python: opt_string(spec.get("python")),
        binary: opt_string(spec.get("binary")),
        start_timeout: spec
            .get("start_timeout")
            .and_then(Value::as_f64)
            .unwrap_or(30.0),
        description: spec
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string(),
        links: string_map(spec.get("links")),
        data_dirs: string_map(spec.get("data_dirs")),
        enabled: spec.get("enabled").and_then(Value::as_bool).unwrap_or(true),
        group: opt_string(spec.get("group")),
        // CLONE_REASON: retain arbitrary JSON command catalog config
        commands: spec.get("commands").filter(|v| !v.is_null()).cloned(),
    })
}

fn check_cycles(
    order: &[String],
    services: &HashMap<String, Service>,
) -> Result<(), RegistryError> {
    let mut state: HashMap<&str, u8> = HashMap::with_capacity(order.len());

    fn visit<'a>(
        name: &'a str,
        services: &'a HashMap<String, Service>,
        state: &mut HashMap<&'a str, u8>,
        stack: &mut Vec<&'a str>,
    ) -> Result<(), RegistryError> {
        match state.get(name).copied() {
            Some(2) => return Ok(()),
            Some(1) => {
                stack.push(name);
                let chain = stack.join(" -> ");
                return Err(RegistryError::DependencyCycle { chain });
            }
            _ => {}
        }
        state.insert(name, 1);
        stack.push(name);
        if let Some(svc) = services.get(name) {
            for dep in &svc.depends_on {
                visit(dep.as_str(), services, state, stack)?;
            }
        }
        stack.pop();
        state.insert(name, 2);
        Ok(())
    }

    let mut stack = Vec::new();
    for name in order {
        visit(name.as_str(), services, &mut state, &mut stack)?;
    }
    Ok(())
}

fn deep_merge_map(
    base: &Map<String, Value>,
    override_map: &Map<String, Value>,
) -> Map<String, Value> {
    // CLONE_REASON: deep-merge produces a new owned JSON object without mutating defaults
    let mut out = base.clone();
    for (k, v) in override_map {
        match (out.get(k), v) {
            (Some(Value::Object(base_nested)), Value::Object(ov_nested)) => {
                let merged = deep_merge_map(base_nested, ov_nested);
                // CLONE_REASON: insert owned key into merged map
                out.insert(k.clone(), Value::Object(merged));
            }
            _ => {
                // CLONE_REASON: insert owned override key/value into merged map
                out.insert(k.clone(), v.clone());
            }
        }
    }
    out
}

fn find_dir_case_insensitive(workspace: &Path, names: &[String]) -> Option<PathBuf> {
    if !workspace.is_dir() {
        return None;
    }
    for name in names {
        if name.contains('/') {
            let cand = workspace.join(name);
            if cand.is_dir() {
                return Some(cand);
            }
        }
    }
    let wanted: Vec<String> = names
        .iter()
        .filter(|n| !n.contains('/'))
        .map(|n| n.to_lowercase())
        .collect();
    let entries: HashMap<String, PathBuf> = std::fs::read_dir(workspace)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.is_dir() {
                let lower = entry.file_name().to_string_lossy().to_lowercase();
                Some((lower, path))
            } else {
                None
            }
        })
        .collect();
    for want in wanted {
        if let Some(found) = entries.get(&want) {
            // CLONE_REASON: return owned PathBuf from directory scan map
            return Some(found.clone());
        }
    }
    None
}

fn extract_candidates(spec: &Map<String, Value>, fallback: &str) -> Vec<String> {
    let list = string_vec(spec.get("candidates"));
    if list.is_empty() {
        vec![fallback.to_string()]
    } else {
        list
    }
}

fn expand_tilde(raw: &str) -> PathBuf {
    if raw == "~" {
        return user_home();
    }
    if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
        return user_home().join(rest);
    }
    PathBuf::from(raw)
}

fn env_non_empty(key: &str) -> Option<String> {
    std::env::var(key).ok().filter(|v| !v.is_empty())
}

fn user_home() -> PathBuf {
    if let Some(home) = env_non_empty("HOME") {
        return PathBuf::from(home);
    }
    if let Some(profile) = env_non_empty("USERPROFILE") {
        return PathBuf::from(profile);
    }
    PathBuf::from(".")
}

fn default_python() -> String {
    if cfg!(windows) {
        "python.exe".to_string()
    } else {
        "python3".to_string()
    }
}

fn parse_u16_field(field: &str, value: &Value) -> Result<u16, RegistryError> {
    let n = value
        .as_u64()
        .ok_or_else(|| RegistryError::InvalidConfigField {
            field: field.to_string(),
            detail: format!("expected non-negative integer, got {value}"),
        })?;
    u16::try_from(n).map_err(|_| RegistryError::InvalidConfigField {
        field: field.to_string(),
        detail: format!("port {n} out of u16 range"),
    })
}

fn opt_string(val: Option<&Value>) -> Option<String> {
    val.and_then(Value::as_str).map(ToString::to_string)
}

fn string_vec(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn string_map(val: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(obj) = val.and_then(Value::as_object) {
        for (k, v) in obj {
            let s = match v {
                Value::String(s) => {
                    // CLONE_REASON: store owned string value in BTreeMap
                    s.clone()
                }
                other => other.to_string(),
            };
            // CLONE_REASON: store owned key in BTreeMap
            out.insert(k.clone(), s);
        }
    }
    out
}

fn push_unique(vec: &mut Vec<String>, item: &str) {
    if !vec.iter().any(|existing| existing == item) {
        vec.push(item.to_string());
    }
}

fn fill_placeholders(value: &str, ph: &BTreeMap<String, String>) -> String {
    let mut out = value.to_string();
    for (k, v) in ph {
        let token = format!("{{{k}}}");
        if out.contains(&token) {
            out = out.replace(&token, v);
        }
    }
    out
}

fn expand_repo_placeholders(template: &str, repos: &HashMap<String, Repo>) -> Option<String> {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find("{repo:") {
        out.push_str(&rest[..start]);
        let after_prefix = &rest[start + "{repo:".len()..];
        let Some(end) = after_prefix.find('}') else {
            out.push_str(&rest[start..]);
            return Some(out);
        };
        let key = &after_prefix[..end];
        let valid_key = !key.is_empty()
            && key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !valid_key {
            out.push_str(&rest[start..start + "{repo:".len() + end + 1]);
        } else {
            let repo_path = repos.get(key)?.path.as_deref()?;
            out.push_str(&repo_path.to_string_lossy());
        }
        rest = &after_prefix[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

fn extract_version_key(name: &str) -> Vec<u64> {
    let mut nums = Vec::new();
    let mut cur: Option<u64> = None;
    for ch in name.chars() {
        if let Some(d) = ch.to_digit(10) {
            cur = Some(
                cur.unwrap_or(0)
                    .saturating_mul(10)
                    .saturating_add(u64::from(d)),
            );
        } else if let Some(n) = cur.take() {
            nums.push(n);
        }
    }
    if let Some(n) = cur {
        nums.push(n);
    }
    if nums.is_empty() {
        vec![0]
    } else {
        nums
    }
}

fn find_first_named_file(root: &Path, filename: &str) -> Option<PathBuf> {
    if !root.is_dir() {
        return None;
    }
    let mut stack = vec![root.to_path_buf()];
    let mut found = Vec::new();
    while let Some(dir) = stack.pop() {
        if let Ok(entries) = std::fs::read_dir(&dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if entry.file_name() == filename {
                    found.push(path);
                }
            }
        }
    }
    found.sort();
    found.into_iter().next()
}

/// Iterative glob matcher supporting `*` and `?` (matching Python `fnmatch.fnmatch` wildcards).
fn glob_match(text: &str, pattern: &str) -> bool {
    let t: Vec<char> = text.chars().collect();
    let p: Vec<char> = pattern.chars().collect();
    let (mut ti, mut pi) = (0usize, 0usize);
    let (mut star_pi, mut star_ti) = (None::<usize>, 0usize);

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            ti += 1;
            pi += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_pi = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(sp) = star_pi {
            pi = sp + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }

    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

// ---------------------------------------------------------------------------
// Built-in defaults (mirroring hub/izumi/registry.py)
// ---------------------------------------------------------------------------

fn default_repos() -> Vec<(&'static str, Value)> {
    vec![
        (
            "opencut",
            json!({
                "title": "OpenCut IMEJI (xưởng video)",
                "candidates": ["OpenCut", "Opencut", "OpenCut_IMEJI", "opencut-imeji"],
                "url": "https://github.com/miyagitaisuki/Opencut",
                "install": ["uv sync --python 3.12 --extra all", "bun install --cwd apps/intro"]
            }),
        ),
        (
            "imeji",
            json!({
                "title": "imeji (kho tài sản hình ảnh, Izumi)",
                "candidates": ["imeji"],
                "url": "https://github.com/miyagitaisuki/imeji",
                "install": ["{python} -m pip install -e ."]
            }),
        ),
        (
            "textts",
            json!({
                "title": "textts (giọng đọc, SRT, timeline)",
                "candidates": ["textts", "ttts/textts"],
                "url": "https://github.com/miyagitaisuki/textts",
                "install": ["{python} -m venv .venv", "{venv_python} -m pip install -r requirements.txt"]
            }),
        ),
        (
            "line_cut",
            json!({
                "title": "line_cut (nét vẽ tay)",
                "candidates": ["line_cut", "line-cut", "linecut", "LINE_OPEN/line_cut"],
                "url": "https://github.com/miyagitaisuki/line_cut",
                "install": ["npm install"]
            }),
        ),
        (
            "izumi_blender",
            json!({
                "title": "izumi_blender (Blender headless, dự án mở rộng)",
                "candidates": ["izumi_blender"]
            }),
        ),
    ]
}

fn default_shared_env() -> Map<String, Value> {
    let Value::Object(map) = json!({
        "IMEJI_ROOT": {"path": "{repo:imeji}"},
        "IMEJI_BASE_DIR": {"path": "{repo:imeji}"},
        "IMEJI_BG_DIR": {"path": "{repo:imeji}/raw/google_flow/background"},
        "IMEJI_EXE": {"path": "{repo:imeji}/dist/imeji.exe", "if_exists": true},
        "TEXTTS_OUTPUT_DIR": {"path": "{repo:textts}/output"}
    }) else {
        return Map::new();
    };
    map
}

fn default_mcp_profiles() -> Map<String, Value> {
    let Value::Object(map) = json!({
        "full": {"description": "Mọi công cụ của mọi dịch vụ", "services": "*"},
        "video": {
            "description": "Làm video bài giảng: OpenCut, giọng textts, tài sản IMEJI; bỏ việc quản trị (xóa, đề thi, sinh ảnh Gemini tốn tiền, điều khiển SD)",
            "services": ["opencut", "textts", "imeji", "imeji_v2"],
            "allow": {
                "textts": ["generate_*", "preview_script", "check_audio", "assemble", "get_speakers", "voice_bank",
                           "sounds*", "characters", "levels", "get_readings", "add_reading", "list_outputs", "get_output"],
                "imeji": ["search_assets", "resolve_asset", "get_asset_file", "izumi_*", "compose_izumi",
                          "validate_izumi_layers", "budget_status", "import_flow_scene"],
                "imeji_v2": ["generate_*", "get_*", "list_audio", "system_health", "system_unload"]
            }
        },
        "voice": {"description": "Giọng đọc và bài nghe: textts", "services": ["textts"]},
        "assets": {"description": "Tài sản hình ảnh và âm thanh: imeji, imeji v2", "services": ["imeji", "imeji_v2"]},
        "ops": {"description": "Vận hành: chỉ công cụ của hub (trạng thái, việc chờ người, sức chứa, log)", "services": []}
    }) else {
        return Map::new();
    };
    map
}

fn default_services() -> Vec<(&'static str, Value)> {
    vec![
        (
            "aivis",
            json!({
                "title": "AivisSpeech Engine",
                "kind": "daemon",
                "command": ["{aivis_bin}", "--host", "{host}", "--port", "{port}"],
                "port": 10101,
                "health": "/version",
                "url_env": "AIVIS_URL",
                "start_timeout": 90.0,
                "description": "Engine giọng đọc (app desktop AivisSpeech). textts gọi engine này để tổng hợp giọng."
            }),
        ),
        (
            "qbank",
            json!({
                "title": "QBank (app ngoài)",
                "kind": "external",
                "port": 8765,
                "health": "/api/version",
                "url_env": "QBANK_URL",
                "description": "App độc lập (không thuộc Izumi). Nguồn câu hỏi tùy chọn cho bài giảng: bật QBank riêng khi cần."
            }),
        ),
        (
            "textts",
            json!({
                "title": "textts API",
                "kind": "daemon",
                "repo": "textts",
                "command": ["{python}", "server.py", "--host", "{host}", "--port", "{port}"],
                "port": 8000,
                "health": "/api/v1/health",
                "url_env": "TEXTTS_URL",
                "depends_on": ["aivis"],
                "description": "Kịch bản -> giọng đọc, SRT, timeline, kiểm tra cách đọc.",
                "data_dirs": {"cache": "cache", "output": "output"},
                "commands": {"openapi": "/openapi.json", "exclude": ["health_check"]},
                "mcp": {
                    "command": ["{python}", "ai_tools/mcp_server.py"],
                    "env": {"TEXTTS_NO_AUTOSTART": "1", "TEXTTS_API_URL": "{url}"}
                }
            }),
        ),
        (
            "imeji",
            json!({
                "title": "imeji API (v1 — đã đóng)",
                "kind": "daemon",
                "repo": "imeji",
                "enabled": false,
                "command": ["{python}", "-m", "imeji.cli", "serve", "--host", "{host}", "--port", "{port}"],
                "port": 8001,
                "health": "/health",
                "url_env": "IMEJI_URL",
                "description": "[DEPRECATED — đã đóng v1, dùng imeji_v2 :8002] Tài sản hình ảnh dùng chung cũ.",
                "data_dirs": {"assets": "assets", "raw": "raw"},
                "group": "imeji",
                "commands": {"openapi": "/openapi.json", "strip": ["api_"], "exclude": ["health", "web_ui"]}
            }),
        ),
        (
            "imeji_v2",
            json!({
                "title": "imeji v2 Asset Engine",
                "kind": "daemon",
                "repo": "imeji",
                "command": ["{python}", "-m", "uvicorn", "imeji.v2.api.app:app", "--host", "{host}", "--port", "{port}", "--workers", "1"],
                "port": 8002,
                "health": "/system/health",
                "url_env": "IMEJI_V2_URL",
                "env": {"WEB_CONCURRENCY": "1"},
                "group": "imeji",
                "start_timeout": 45.0,
                "description": "Sinh ảnh local (SD) và âm thanh/nhạc nền/SFX (audio) cho OpenCut.",
                "commands": {"openapi": "/openapi.json", "exclude": ["health", "*web_ui"]},
                "mcp": {
                    "command": ["{python}", "-m", "imeji.mcp_server"],
                    "env": {"IMEJI_V2_URL": "{url}"}
                }
            }),
        ),
        (
            "lesson_jobs",
            json!({
                "title": "OpenCut Lesson Jobs",
                "kind": "daemon",
                "repo": "opencut",
                "command": ["{python}", "scripts/lesson_jobs.py", "serve", "--port", "{port}"],
                "port": 8790,
                "health": "/health",
                "url_env": "LESSON_JOBS_URL",
                "depends_on": ["textts", "imeji_v2"],
                "start_timeout": 45.0,
                "description": "Hàng đợi dựng video: textts -> cảnh -> render -> mix -> QC -> chờ người duyệt đăng.",
                "links": {"Dashboard": "/dashboard"},
                "data_dirs": {"lessons": "lessons"}
            }),
        ),
        (
            "opencut",
            json!({
                "title": "OpenCut CLI",
                "kind": "tool",
                "repo": "opencut",
                "binary": "{opencut_bin}",
                "description": "CLI Rust `opencut` (probe, render, check...) và MCP server của xưởng video.",
                "mcp": {"command": ["{opencut_bin}", "mcp"]},
                "commands": {"mcp": true, "cli": "izumi.commands.json"}
            }),
        ),
        (
            "line_cut",
            json!({
                "title": "line_cut",
                "kind": "tool",
                "repo": "line_cut",
                "description": "Nét vẽ tay (chữ, kanji, đánh dấu) xuất video alpha cho OpenCut."
            }),
        ),
        (
            "blender",
            json!({
                "title": "Blender (headless)",
                "kind": "tool",
                "repo": "izumi_blender",
                "binary": "{blender_bin}",
                "description": "Dựng shot 2.5D/3D bằng Blender chạy nền (EEVEE), xuất video hoặc chuỗi PNG cho Remotion ghép.",
                "env": {"BLENDER_BIN": "{blender_bin}"},
                "commands": {"cli": "izumi.commands.json"}
            }),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glob_match_supports_wildcards() {
        assert!(glob_match("publish_youtube", "*publish*"));
        assert!(glob_match("upload_video", "*upload*"));
        assert!(glob_match("generate_audio", "generate_*"));
        assert!(glob_match("a_b", "a?b"));
        assert!(!glob_match("create_audio", "*delete*"));
        assert!(!glob_match("ab", "a?b"));
    }

    #[test]
    fn extract_version_key_orders_semver_dirs() {
        assert!(
            extract_version_key("blender-4.5.17-windows-x64")
                > extract_version_key("blender-4.5.9-windows-x64")
        );
        assert!(extract_version_key("blender-5.3.0") > extract_version_key("blender-4.5.17"));
    }
}
