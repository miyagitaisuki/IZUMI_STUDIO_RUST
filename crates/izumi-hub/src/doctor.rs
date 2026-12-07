//! Ecosystem environment diagnostics (`izumi doctor`, ported from `hub/izumi/doctor.py`, Chặng 6.2d).
//!
//! Each check returns `ok`, `warn`, or `fail` with an actionable hint. Secret environment variable
//! values (API keys, tokens) are never recorded or formatted (`obs-no-sensitive-data`).

use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::registry::{Registry, Service, ServiceKind};

/// Secret environment variables whose values must NEVER be exposed in diagnostic output.
pub const SECRET_ENVS: &[(&str, &str)] = &[
    (
        "ANTHROPIC_API_KEY",
        "opencut_scenes.py tự sinh cảnh bằng Claude",
    ),
    (
        "LESSON_JOBS_TOKEN",
        "bắt buộc nếu lesson_jobs nghe ngoài 127.0.0.1",
    ),
];

/// Non-secret optional environment variables reported by [`run`].
pub const OPTIONAL_ENVS: &[(&str, &str)] = &[
    (
        "OPENCUT_TAGGER_PYTHON",
        "python có fugashi (bộ đọc thứ hai của OpenCut)",
    ),
    ("LINE_CUT_CHROME", "Chrome/Edge để line_cut render"),
    (
        "YOUTUBE_CLIENT",
        "OAuth client cho bước đăng YouTube (người duyệt)",
    ),
];

const REQUIRED_MODULES: &[(&str, &[&str])] = &[
    (
        "textts",
        &["fastapi", "uvicorn", "pydub", "aiohttp", "pydantic", "yaml"],
    ),
    ("imeji", &["fastapi", "uvicorn"]),
    ("lesson_jobs", &["faster_whisper", "fugashi"]),
];

/// Diagnostic severity level for a single [`Check`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CheckLevel {
    /// Check passed cleanly.
    Ok,
    /// Non-blocking issue or optional dependency missing.
    Warn,
    /// Blocking issue that prevents a service or tool from working.
    Fail,
}

impl CheckLevel {
    /// Returns the wire string (`"ok"`, `"warn"`, or `"fail"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

/// Result of a single diagnostic check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    /// Check category (`"hub"`, `"repos"`, `"tools"`, `"services"`, `"env"`).
    pub group: String,
    /// Item name within `group`.
    pub name: String,
    /// Severity level (`ok`, `warn`, `fail`).
    pub level: CheckLevel,
    /// Human-readable status detail (never contains secret values).
    pub detail: String,
    /// Optional remediation hint.
    pub hint: String,
}

impl Check {
    /// Creates a new [`Check`] entry.
    #[must_use]
    pub fn new(
        group: impl Into<String>,
        name: impl Into<String>,
        level: CheckLevel,
        detail: impl Into<String>,
        hint: impl Into<String>,
    ) -> Self {
        Self {
            group: group.into(),
            name: name.into(),
            level,
            detail: detail.into(),
            hint: hint.into(),
        }
    }
}

/// Runs ecosystem diagnostics using the current process environment.
#[must_use]
pub fn run(reg: &Registry, check_modules: bool) -> Vec<Check> {
    run_with_env(reg, check_modules, |k| std::env::var(k).ok())
}

/// Runs ecosystem diagnostics using an injected environment lookup closure (`api-sans-io`,
/// safe for parallel tests without mutating process-global environment variables).
#[must_use]
pub fn run_with_env<F>(reg: &Registry, check_modules: bool, mut env_get: F) -> Vec<Check>
where
    F: FnMut(&str) -> Option<String>,
{
    let mut checks = Vec::new();

    // --- hub ---
    let ws_ok = reg.workspace().is_dir();
    checks.push(Check::new(
        "hub",
        "workspace",
        if ws_ok {
            CheckLevel::Ok
        } else {
            CheckLevel::Fail
        },
        reg.workspace().to_string_lossy(),
        if ws_ok {
            ""
        } else {
            "đặt 'workspace' trong izumi.json"
        },
    ));

    // --- repos ---
    for repo in reg.repos() {
        match repo.path.as_deref() {
            None => checks.push(Check::new(
                "repos",
                &repo.key,
                CheckLevel::Warn,
                "không tìm thấy",
                format!(
                    "git clone {} vào {}, hoặc ghi đường dẫn vào izumi.json > repos",
                    repo.url,
                    reg.workspace().display()
                ),
            )),
            Some(path) if !path.is_dir() => checks.push(Check::new(
                "repos",
                &repo.key,
                CheckLevel::Fail,
                format!("{} không tồn tại", path.display()),
                "sửa đường dẫn trong izumi.json",
            )),
            Some(path) if repo.in_studio => checks.push(Check::new(
                "repos",
                &repo.key,
                CheckLevel::Ok,
                format!("{} (trong repo gộp)", path.display()),
                "",
            )),
            Some(path) => {
                let is_git = path.join(".git").exists();
                checks.push(Check::new(
                    "repos",
                    &repo.key,
                    if is_git {
                        CheckLevel::Ok
                    } else {
                        CheckLevel::Warn
                    },
                    path.to_string_lossy(),
                    if is_git {
                        ""
                    } else {
                        "không phải git repo: `izumi repos` sẽ bỏ qua"
                    },
                ));
            }
        }
    }

    // --- tools ---
    for (tool, args, hint) in [
        (
            "git",
            "--version",
            "cài Git để `izumi repos` hoạt động (winget install Git.Git)",
        ),
        (
            "ffmpeg",
            "-version",
            "textts cần ffmpeg trên PATH (winget install Gyan.FFmpeg)",
        ),
        (
            "node",
            "--version",
            "line_cut và cảnh Remotion của OpenCut cần Node >= 20",
        ),
        (
            "bun",
            "--version",
            "OpenCut apps/intro cần bun (cài proto rồi `proto install bun`)",
        ),
        ("cargo", "--version", "chỉ cần khi build CLI Rust `opencut`"),
    ] {
        if let Some(bin) = find_in_path(tool) {
            let ver =
                tool_version(&bin, args).unwrap_or_else(|| bin.to_string_lossy().into_owned());
            checks.push(Check::new("tools", tool, CheckLevel::Ok, ver, ""));
        } else {
            checks.push(Check::new(
                "tools",
                tool,
                CheckLevel::Warn,
                "không có trên PATH",
                hint,
            ));
        }
    }

    let oc = reg.opencut_bin();
    let oc_path = Path::new(&oc);
    if oc_path.is_file() || find_in_path(&oc).is_some() {
        checks.push(Check::new("tools", "opencut", CheckLevel::Ok, &oc, ""));
    } else {
        checks.push(Check::new(
            "tools",
            "opencut",
            CheckLevel::Warn,
            format!("chưa có {oc}"),
            "build: `cargo build --release -p opencut-cli`, hoặc đặt OPENCUT_BIN",
        ));
    }

    if let Ok(blender_svc) = reg.get("blender") {
        if blender_svc.enabled {
            let bl = reg.blender_bin();
            if Path::new(&bl).is_file() || find_in_path(&bl).is_some() {
                checks.push(Check::new("tools", "blender", CheckLevel::Ok, &bl, ""));
            } else {
                checks.push(Check::new(
                    "tools",
                    "blender",
                    CheckLevel::Warn,
                    "chưa có Blender (dự án mở rộng, tùy chọn)",
                    "python packages/izumi_blender/cli.py install --zip <blender-4.5.x-windows-x64.zip>",
                ));
            }
        }
    }

    // --- services ---
    for svc in reg.enabled() {
        if svc.kind == ServiceKind::Tool {
            continue;
        }
        let port_up = svc
            .port
            .is_some_and(|p| tcp_port_open(&svc.host, p, Duration::from_millis(300)));

        if svc.kind == ServiceKind::External {
            let url = svc.url().unwrap_or_default();
            checks.push(Check::new(
                "services",
                &svc.name,
                if port_up {
                    CheckLevel::Ok
                } else {
                    CheckLevel::Warn
                },
                if port_up {
                    format!("đang chạy ở {url}")
                } else {
                    "chưa chạy".to_string()
                },
                if port_up {
                    String::new()
                } else {
                    format!("mở {}", svc.title)
                },
            ));
            continue;
        }

        if let Some(repo_key) = svc.repo.as_deref() {
            if reg.repo_path(svc).is_none() {
                checks.push(Check::new(
                    "services",
                    &svc.name,
                    CheckLevel::Fail,
                    format!("thiếu repo {repo_key}"),
                    "xem mục repos ở trên",
                ));
                continue;
            }
        }

        let mut problems: Vec<String> = Vec::new();
        let mut hints: Vec<String> = Vec::new();

        if let Some(entry) = entry_file(reg, svc) {
            if !entry.is_file() {
                problems.push(format!("thiếu {}", entry.display()));
            }
        }

        let py = reg.python_for(svc);
        if check_modules {
            if let Some((_, mods)) = REQUIRED_MODULES.iter().find(|(k, _)| *k == svc.name) {
                match missing_python_modules(&py, mods) {
                    None => problems.push(format!("không chạy được python: {py}")),
                    Some(missing) if !missing.is_empty() => {
                        problems.push(format!("thiếu module: {}", missing.join(", ")));
                        hints.push(format!(
                            "{py} -m pip install -r requirements.txt (trong {})",
                            reg.workdir(svc).display()
                        ));
                    }
                    Some(_) => {}
                }
            }
        }

        let state = if port_up {
            "đang chạy"
        } else {
            "đang tắt"
        };
        if problems.is_empty() {
            let url = svc.url().unwrap_or_default();
            checks.push(Check::new(
                "services",
                &svc.name,
                CheckLevel::Ok,
                format!("{state} · {url} · python {py}"),
                "",
            ));
        } else {
            checks.push(Check::new(
                "services",
                &svc.name,
                CheckLevel::Fail,
                format!("{state}; {}", problems.join("; ")),
                hints.join("; "),
            ));
        }
    }

    // --- env (NEVER expose secret values) ---
    for &(key, why) in SECRET_ENVS {
        let present = env_get(key).is_some_and(|v| !v.is_empty());
        checks.push(Check::new(
            "env",
            key,
            if present {
                CheckLevel::Ok
            } else {
                CheckLevel::Warn
            },
            if present {
                "đã đặt"
            } else {
                "chưa đặt"
            },
            if present { "" } else { why },
        ));
    }
    for &(key, why) in OPTIONAL_ENVS {
        match env_get(key).filter(|v| !v.is_empty()) {
            Some(val) => checks.push(Check::new("env", key, CheckLevel::Ok, val, "")),
            None => checks.push(Check::new("env", key, CheckLevel::Warn, "chưa đặt", why)),
        }
    }

    // --- links (junctions / symlinks) ---
    for row in crate::machine::link_status(reg) {
        let level = if row.state == "ok" {
            CheckLevel::Ok
        } else if row.optional || matches!(row.state.as_str(), "no_target" | "unresolved") {
            CheckLevel::Warn
        } else {
            CheckLevel::Fail
        };
        let hint = if row.state == "ok" {
            ""
        } else {
            "chạy: izumi link"
        };
        checks.push(Check::new("links", row.name, level, row.detail, hint));
    }

    // --- secrets (.env presence only; never expose values) ---
    for row in crate::machine::secret_status(reg) {
        let level = if row.state == "ok" {
            CheckLevel::Ok
        } else {
            CheckLevel::Warn
        };
        let hint = if row.state == "ok" {
            ""
        } else {
            row.why.as_str()
        };
        checks.push(Check::new("secrets", row.key, level, row.state, hint));
    }

    checks
}

/// Counts `ok`, `warn`, and `fail` entries across `checks`.
#[must_use]
pub fn summary(checks: &[Check]) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::from([("ok", 0usize), ("warn", 0usize), ("fail", 0usize)]);
    for check in checks {
        if let Some(slot) = out.get_mut(check.level.as_str()) {
            *slot += 1;
        }
    }
    out
}

fn entry_file(reg: &Registry, svc: &Service) -> Option<PathBuf> {
    let cmd = reg.command_for(svc);
    for part in cmd.iter().skip(1) {
        if part.ends_with(".py") {
            return Some(reg.workdir(svc).join(part));
        }
    }
    None
}

fn tcp_port_open(host: &str, port: u16, timeout: Duration) -> bool {
    let Ok(addrs) = (host, port).to_socket_addrs() else {
        return false;
    };
    let addrs_vec: Vec<SocketAddr> = addrs.collect();
    addrs_vec
        .into_iter()
        .any(|addr| TcpStream::connect_timeout(&addr, timeout).is_ok())
}

fn find_in_path(name: &str) -> Option<PathBuf> {
    let direct = Path::new(name);
    if direct.is_file() {
        return Some(direct.to_path_buf());
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(name);
        if cand.is_file() {
            return Some(cand);
        }
        #[cfg(windows)]
        {
            for ext in [".exe", ".cmd", ".bat"] {
                let c = dir.join(format!("{name}{ext}"));
                if c.is_file() {
                    return Some(c);
                }
            }
        }
    }
    None
}

fn tool_version(bin: &Path, flag: &str) -> Option<String> {
    let mut cmd = Command::new(bin);
    cmd.arg(flag);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    let raw = if !out.stdout.is_empty() {
        out.stdout
    } else {
        out.stderr
    };
    let text = String::from_utf8_lossy(&raw);
    let first = text.lines().next().unwrap_or("").trim();
    Some(first.chars().take(120).collect())
}

fn missing_python_modules(python: &str, modules: &[&str]) -> Option<Vec<String>> {
    if modules.is_empty() {
        return Some(Vec::new());
    }
    let list_lit = modules
        .iter()
        .map(|m| format!("'{m}'"))
        .collect::<Vec<_>>()
        .join(",");
    let code = format!(
        "import importlib.util; print(','.join(m for m in [{list_lit}] if importlib.util.find_spec(m) is None))"
    );
    let mut cmd = Command::new(python);
    cmd.args(["-c", &code]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    let missing = stdout
        .trim()
        .split(',')
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .collect();
    Some(missing)
}
