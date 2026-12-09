//! Registry-to-code contract verification (`izumi contracts`, ported from `hub/izumi/contracts.py`,
//! Chặng 6.3a).
//!
//! Verifies statically (without starting services) that ports, health routes, MCP server entry
//! points, CLI manifests (`izumi.commands.json`), environment variables (`*_URL`), and localhost
//! port references in source code match the [`Registry`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::registry::{Registry, RegistryError, Service};

/// External `*_URL` variables intentionally read by code but not provided by Hub.
pub const EXTERNAL_ENVS: &[&str] = &["SD_WEBUI_URL", "OPENCUT_WEBHOOK_URL"];

const CODE_EXTENSIONS: &[&str] = &["py", "ts", "tsx", "js", "mjs"];

const SKIP_DIRS: &[&str] = &[
    "node_modules",
    ".git",
    ".venv",
    "venv",
    "dist",
    "build",
    "target",
    "lessons",
    "__pycache__",
    "cache",
    "assets",
    "models",
    "raw",
    "output",
    "outputs",
    "tests",
    "test",
];

const FALLBACK_MARKERS: &[&str] = &["environ", "getenv", "process.env", "Deno.env", ".env("];

/// Severity level of a contract [`Finding`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FindingLevel {
    /// Contract matches source code.
    Ok,
    /// Non-fatal drift or hygiene warning.
    Warn,
    /// Hard mismatch between registry and source code.
    Fail,
}

impl FindingLevel {
    /// Returns the lowercase wire name (`"ok"`, `"warn"`, or `"fail"`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warn => "warn",
            Self::Fail => "fail",
        }
    }
}

/// Single contract verification result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// Service name (or `"env"` for unknown environment variable reads).
    pub service: String,
    /// Finding category (`"health"`, `"port"`, `"command"`, `"mcp"`, `"cli"`, `"hardcoded"`, or
    /// env var name).
    pub kind: String,
    /// Severity (`ok`, `warn`, `fail`).
    pub level: FindingLevel,
    /// Human-readable description.
    pub detail: String,
    /// Relative file path(s) where the evidence or drift was found.
    pub where_found: String,
}

impl Finding {
    /// Creates a new [`Finding`].
    #[must_use]
    pub fn new(
        service: impl Into<String>,
        kind: impl Into<String>,
        level: FindingLevel,
        detail: impl Into<String>,
        where_found: impl Into<String>,
    ) -> Self {
        Self {
            service: service.into(),
            kind: kind.into(),
            level,
            detail: detail.into(),
            where_found: where_found.into(),
        }
    }
}

/// Runs contract verification across all enabled services in `reg`.
///
/// When `scan_code` is `false` (quick mode), skips scanning all repository source files for
/// unknown `*_URL` reads and hardcoded localhost ports.
#[must_use]
pub fn check(reg: &Registry, scan_code: bool) -> Vec<Finding> {
    let mut out = Vec::new();
    out.extend(check_evidence(reg));
    out.extend(check_mcp_entries(reg));
    out.extend(check_cli_manifests(reg));
    if scan_code {
        out.extend(check_env_and_hardcoded(reg));
    }
    out
}

/// Counts `ok`, `warn`, and `fail` findings.
#[must_use]
pub fn summary(findings: &[Finding]) -> BTreeMap<&'static str, usize> {
    let mut out = BTreeMap::from([("ok", 0usize), ("warn", 0usize), ("fail", 0usize)]);
    for finding in findings {
        if let Some(slot) = out.get_mut(finding.level.as_str()) {
            *slot += 1;
        }
    }
    out
}

/// Generates `.mcp.json` configuration pointing to `izumi hub mcp` (optionally scoped to `profile`).
///
/// # Errors
///
/// Returns [`RegistryError::UnknownMcpProfile`] if `profile` is `Some` and not defined in `reg`.
pub fn project_mcp_json(reg: &Registry, profile: Option<&str>) -> Result<Value, RegistryError> {
    let hub_root = reg.hub_root().to_string_lossy().into_owned();
    let mut args = vec![
        "hub".to_string(),
        "mcp".to_string(),
        "--hub-root".to_string(),
        hub_root,
    ];
    if let Some(prof_name) = profile {
        let resolved = reg.mcp_profile(Some(prof_name))?;
        args.push("--profile".to_string());
        args.push(resolved.name);
    }
    Ok(json!({
        "mcpServers": {
            "izumi": {
                "command": crate::server::resolve_izumi_bin(),
                "args": args,
                "env": {}
            }
        }
    }))
}

// ---------------------------------------------------------------------------
// Evidence checks (service health routes, default ports, CLI/app entry points)
// ---------------------------------------------------------------------------

fn check_evidence(reg: &Registry) -> Vec<Finding> {
    let mut out = Vec::new();

    for svc in reg.enabled() {
        let specs: &[(&str, &str)] = match svc.name.as_str() {
            "textts" => &[("health", "server.py"), ("port", "server.py")],
            "imeji" => &[
                ("health", "imeji/server.py"),
                ("port", "imeji/cli.py"),
                ("command", "imeji/cli.py"),
            ],
            "imeji_v2" => &[
                ("health", "imeji/v2/api/router_system.py"),
                ("command", "imeji/v2/api/app.py"),
            ],
            "lesson_jobs" => &[
                ("health", "scripts/_lesson_jobs/http_api.py"),
                ("port", "scripts/lesson_jobs.py"),
                ("command", "scripts/lesson_jobs.py"),
            ],
            "opencut" => &[("mcp", "apps/cli/src/main.rs")],
            _ => continue,
        };

        if reg.repo_path(svc).is_none() {
            let repo_name = svc.repo.as_deref().unwrap_or("");
            out.push(Finding::new(
                &svc.name,
                "repo",
                FindingLevel::Warn,
                format!("không tìm thấy repo {repo_name}: bỏ qua"),
                "",
            ));
            continue;
        }

        let base = reg.workdir(svc);
        for &(kind, rel) in specs {
            if kind == "port" && svc.port.is_none() {
                continue;
            }
            let path = base.join(rel);
            let Ok(text) = fs::read_to_string(&path) else {
                out.push(Finding::new(
                    &svc.name,
                    kind,
                    FindingLevel::Fail,
                    format!("thiếu file {rel}"),
                    path.to_string_lossy(),
                ));
                continue;
            };

            let matched = match_evidence(svc, kind, &text);
            if matched {
                let want = match kind {
                    "health" => svc.health.as_deref().unwrap_or(""),
                    "port" => "",
                    _ => rel,
                };
                let detail = if kind == "port" {
                    format!("port {} khớp code", svc.port.unwrap_or(0))
                } else {
                    format!("{kind} {want} khớp code")
                };
                out.push(Finding::new(&svc.name, kind, FindingLevel::Ok, detail, rel));
            } else {
                let want = match kind {
                    "health" => format!("health {}", svc.health.as_deref().unwrap_or("")),
                    "port" => format!("cổng mặc định {}", svc.port.unwrap_or(0)),
                    _ => kind.to_string(),
                };
                out.push(Finding::new(
                    &svc.name,
                    kind,
                    FindingLevel::Fail,
                    format!("registry ghi {want} nhưng code không có"),
                    rel,
                ));
            }
        }
    }

    out
}

fn match_evidence(svc: &Service, kind: &str, text: &str) -> bool {
    let health = svc.health.as_deref().unwrap_or("");
    let port = svc.port.unwrap_or(0);

    match (svc.name.as_str(), kind) {
        ("textts", "health") => contains_either_quote(text, &format!("@app.get(\"{health}\"")),
        ("textts" | "imeji", "port") => {
            let pat = format!("\"--port\", type=int, default={port}");
            let pat_sq = format!("'--port', type=int, default={port}");
            contains_word_end(text, &pat) || contains_word_end(text, &pat_sq)
        }
        ("imeji", "health") => {
            let p1 = format!("@app.get(\"{health}\",");
            let p2 = format!("@app.get(\"{health}\")");
            contains_either_quote(text, &p1) || contains_either_quote(text, &p2)
        }
        ("imeji" | "lesson_jobs", "command") => contains_either_quote(text, "add_parser(\"serve\""),
        ("imeji_v2", "health") => {
            let p1 = format!("@router.get(\"{health}\",");
            let p2 = format!("@router.get(\"{health}\")");
            contains_either_quote(text, &p1) || contains_either_quote(text, &p2)
        }
        ("imeji_v2", "command") => {
            text.lines()
                .any(|ln| ln.starts_with("app =") || ln.starts_with("app="))
                || text.contains("create_app(")
                || text.contains("FastAPI(")
        }
        ("lesson_jobs", "health") => {
            let parts: Vec<&str> = health
                .trim_matches('/')
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            let dq = parts
                .iter()
                .map(|p| format!("\"{p}\""))
                .collect::<Vec<_>>()
                .join(", ");
            let sq = parts
                .iter()
                .map(|p| format!("'{p}'"))
                .collect::<Vec<_>>()
                .join(", ");
            text.contains(&format!("parts == [{dq}]")) || text.contains(&format!("parts == [{sq}]"))
        }
        ("lesson_jobs", "port") => {
            contains_either_quote(text, &format!("\"LESSON_JOBS_PORT\", \"{port}\""))
        }
        ("opencut", "mcp") => contains_word_end(text, "Command::Mcp"),
        _ => true,
    }
}

fn contains_either_quote(text: &str, double_quoted: &str) -> bool {
    text.contains(double_quoted) || text.contains(&double_quoted.replace('"', "'"))
}

fn contains_word_end(text: &str, needle: &str) -> bool {
    let mut start = 0;
    while let Some(pos) = text[start..].find(needle) {
        let end = start + pos + needle.len();
        let next_is_word = text[end..]
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || c == '_');
        if !next_is_word {
            return true;
        }
        start = end;
    }
    false
}

// ---------------------------------------------------------------------------
// MCP entry files
// ---------------------------------------------------------------------------

fn check_mcp_entries(reg: &Registry) -> Vec<Finding> {
    let mut out = Vec::new();
    for svc in reg.mcp_servers() {
        if svc.name == "opencut" || reg.repo_path(svc).is_none() {
            continue;
        }
        let Some(mcp) = svc.mcp.as_ref() else {
            continue;
        };
        let base = reg.workdir(svc);
        let cmd = reg.expand(svc, &mcp.command);
        let target = if let Some(idx) = cmd.iter().position(|t| t == "-m") {
            cmd.get(idx + 1)
                .map(|m| base.join(format!("{}.py", m.replace('.', "/"))))
        } else {
            cmd.iter()
                .skip(1)
                .find(|t| t.ends_with(".py"))
                .map(|c| base.join(c))
        };
        let Some(target_path) = target else {
            continue;
        };
        let rel = target_path
            .strip_prefix(&base)
            .unwrap_or(&target_path)
            .to_string_lossy()
            .replace('\\', "/");
        let ok = target_path.is_file();
        out.push(Finding::new(
            &svc.name,
            "mcp",
            if ok {
                FindingLevel::Ok
            } else {
                FindingLevel::Fail
            },
            if ok {
                format!("MCP server {rel}")
            } else {
                format!("MCP server {rel} không tồn tại")
            },
            rel,
        ));
    }
    out
}

// ---------------------------------------------------------------------------
// CLI manifests (`izumi.commands.json`)
// ---------------------------------------------------------------------------

/// `izumi_bin.py` chuyển tiếp sang binary Rust: lệnh con và cờ phải có trong mã clap của
/// `izumi-cli`. `base` là thư mục app (`apps/opencut`).
fn missing_in_rust_cli<'a>(base: &Path, words: Vec<&'a str>) -> Vec<&'a str> {
    let src = base.join("../../crates/izumi-cli/src");
    let text: String = fs::read_dir(src)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "rs"))
        .filter_map(|entry| fs::read_to_string(entry.path()).ok())
        .collect();
    words
        .into_iter()
        .filter(|word| match word.strip_prefix("--") {
            Some(flag) => !has_word(&text, &flag.replace('-', "_"), Some(':')),
            None => !has_word(&text, &pascal_case(word), None),
        })
        .collect()
}

fn pascal_case(kebab: &str) -> String {
    kebab
        .split('-')
        .flat_map(|part| {
            let mut chars = part.chars();
            chars
                .next()
                .map(|first| first.to_ascii_uppercase())
                .into_iter()
                .chain(chars)
        })
        .collect()
}

/// `needle` đứng thành một từ; có `then` thì ký tự khác trắng kế tiếp phải là nó.
fn has_word(text: &str, needle: &str, then: Option<char>) -> bool {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(needle).any(|(at, _)| {
        let rest = &text[at + needle.len()..];
        !text[..at].chars().next_back().is_some_and(is_word)
            && !rest.chars().next().is_some_and(is_word)
            && then.is_none_or(|c| rest.trim_start().starts_with(c))
    })
}

fn check_cli_manifests(reg: &Registry) -> Vec<Finding> {
    let mut out = Vec::new();
    for svc in reg.enabled() {
        let Some(rel_cli) = svc
            .commands
            .as_ref()
            .and_then(|c| c.get("cli"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        if reg.repo_path(svc).is_none() {
            continue;
        }
        let path = reg.workdir(svc).join(rel_cli);
        let rel_name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| rel_cli.to_string());
        if !path.is_file() {
            out.push(Finding::new(
                &svc.name,
                "cli",
                FindingLevel::Fail,
                format!("không có file khai báo {rel_name}"),
                path.to_string_lossy(),
            ));
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            out.push(Finding::new(
                &svc.name,
                "cli",
                FindingLevel::Fail,
                format!("không đọc được {rel_name}"),
                &rel_name,
            ));
            continue;
        };
        let doc: Value = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(err) => {
                out.push(Finding::new(
                    &svc.name,
                    "cli",
                    FindingLevel::Fail,
                    format!("{rel_name} lỗi JSON: {err}"),
                    &rel_name,
                ));
                continue;
            }
        };

        let base = path.parent().unwrap_or_else(|| Path::new("."));
        let commands = doc
            .get("commands")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        let mut bad: Vec<String> = Vec::new();

        for item in commands {
            let name = item.get("name").and_then(Value::as_str).unwrap_or("?");
            let argv = item
                .get("argv")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let cwd_rel = item.get("cwd").and_then(Value::as_str).unwrap_or(".");
            let cwd = base.join(cwd_rel);

            let mut script: Option<PathBuf> = None;
            let mut after: Vec<&Value> = Vec::new();
            for (i, tok) in argv.iter().enumerate() {
                let Some(s) = tok.as_str() else { continue };
                if s == "-m" {
                    if let Some(mod_name) = argv.get(i + 1).and_then(Value::as_str) {
                        let mod_path = cwd.join(mod_name.replace('.', "/"));
                        script = Some(if mod_path.is_dir() {
                            mod_path.join("__main__.py")
                        } else {
                            mod_path.with_extension("py")
                        });
                        after = argv.iter().skip(i + 2).collect();
                        break;
                    }
                }
                if s.ends_with(".py")
                    || s.ends_with(".ts")
                    || s.ends_with(".js")
                    || s.ends_with(".mjs")
                {
                    script = Some(cwd.join(s));
                    after = argv.iter().skip(i + 1).collect();
                    break;
                }
            }

            let Some(script_path) = script.filter(|p| p.is_file()) else {
                bad.push(format!("{name}: không thấy script"));
                continue;
            };
            let script_text = fs::read_to_string(&script_path).unwrap_or_default();
            let script_name = script_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();

            let mut words: Vec<&str> = Vec::new();
            for tok in &after {
                if let Some(s) = tok.as_str() {
                    if !s.starts_with('{') {
                        words.push(s);
                    }
                } else if let Some(obj) = tok.as_object() {
                    for k in ["opt", "flag", "repeat"] {
                        if let Some(val) = obj.get(k).and_then(Value::as_str) {
                            words.push(val);
                        }
                    }
                }
            }

            let missing: Vec<&str> = if script_name == "izumi_bin.py" {
                missing_in_rust_cli(base, words)
            } else {
                words
                    .into_iter()
                    .filter(|w| {
                        !script_text.contains(&format!("\"{w}\""))
                            && !script_text.contains(&format!("'{w}'"))
                    })
                    .collect()
            };
            if !missing.is_empty() {
                bad.push(format!(
                    "{name}: {script_name} không có {}",
                    missing.join(", ")
                ));
            }

            let params: BTreeSet<&str> = item
                .get("params")
                .and_then(Value::as_object)
                .map(|m| m.keys().map(String::as_str).collect())
                .unwrap_or_default();
            let used: BTreeSet<&str> = argv
                .iter()
                .filter_map(|t| {
                    let obj = t.as_object()?;
                    obj.get("pos")
                        .or_else(|| obj.get("param"))
                        .and_then(Value::as_str)
                })
                .collect();

            let unused_params: Vec<&str> = params.difference(&used).copied().collect();
            if !unused_params.is_empty() {
                bad.push(format!(
                    "{name}: tham số không dùng trong argv: {}",
                    unused_params.join(", ")
                ));
            }
            let undeclared: Vec<&str> = used.difference(&params).copied().collect();
            if !undeclared.is_empty() {
                bad.push(format!(
                    "{name}: argv dùng tham số chưa khai báo: {}",
                    undeclared.join(", ")
                ));
            }
        }

        if bad.is_empty() {
            out.push(Finding::new(
                &svc.name,
                "cli",
                FindingLevel::Ok,
                format!("{} lệnh CLI khớp script", commands.len()),
                &rel_name,
            ));
        } else {
            let preview: Vec<&str> = bad.iter().take(6).map(String::as_str).collect();
            out.push(Finding::new(
                &svc.name,
                "cli",
                FindingLevel::Fail,
                format!("{}/{} lệnh CLI lệch với script", bad.len(), commands.len()),
                preview.join("; "),
            ));
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Source-code scan for unknown *_URL reads & hardcoded localhost ports
// ---------------------------------------------------------------------------

fn check_env_and_hardcoded(reg: &Registry) -> Vec<Finding> {
    let mut provided: BTreeSet<String> = BTreeSet::from(["IZUMI_HUB_URL".to_string()]);
    let mut ports: HashMap<u16, String> = HashMap::new();

    for svc in reg.services() {
        if let Some(url_env) = svc.url_env.as_deref() {
            provided.insert(url_env.to_string());
        }
        for k in svc.env.keys() {
            if k.ends_with("_URL") {
                // CLONE_REASON: record service-provided *_URL env key
                provided.insert(k.clone());
            }
        }
        if let Some(mcp) = svc.mcp.as_ref() {
            for k in mcp.env.keys() {
                if k.ends_with("_URL") {
                    // CLONE_REASON: record MCP-provided *_URL env key
                    provided.insert(k.clone());
                }
            }
        }
        if let Some(port) = svc.port {
            // CLONE_REASON: map port number to owning service name
            ports.insert(port, svc.name.clone());
        }
    }

    let mut unknown: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut hardcoded: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();

    for repo in reg.repos() {
        if repo.key == "studio" {
            continue;
        }
        let Some(root) = repo.path.as_deref().filter(|p| p.is_dir()) else {
            continue;
        };
        for file in collect_code_files(root) {
            let Ok(text) = fs::read_to_string(&file) else {
                continue;
            };
            let rel_path = file
                .strip_prefix(root)
                .unwrap_or(&file)
                .to_string_lossy()
                .replace('\\', "/");
            let rel = format!("{}:{rel_path}", repo.key);

            for var in find_env_url_reads(&text) {
                if !provided.contains(&var) && !EXTERNAL_ENVS.contains(&var.as_str()) {
                    // CLONE_REASON: store relative file path in unknown env map
                    unknown.entry(var).or_default().insert(rel.clone());
                }
            }

            if !ports.is_empty() {
                let is_py = file.extension().and_then(|e| e.to_str()) == Some("py");
                let non_code = if is_py {
                    py_non_code_lines(&text)
                } else {
                    BTreeSet::new()
                };
                for (idx, line) in text.lines().enumerate() {
                    let lineno = idx + 1;
                    if non_code.contains(&lineno) {
                        continue;
                    }
                    if FALLBACK_MARKERS.iter().any(|m| line.contains(m)) {
                        continue;
                    }
                    for port in find_localhost_ports(line) {
                        if let Some(svc_name) = ports.get(&port) {
                            hardcoded
                                // CLONE_REASON: map hardcoded port hit to owning service name
                                .entry(svc_name.clone())
                                .or_default()
                                // CLONE_REASON: record relative file path for hardcoded port
                                .insert(rel.clone());
                        }
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    for (var, files) in unknown {
        let sample: Vec<&str> = files.iter().take(5).map(String::as_str).collect();
        out.push(Finding::new(
            "env",
            &var,
            FindingLevel::Warn,
            format!(
                "code đọc {var} nhưng registry không cấp ({} file)",
                files.len()
            ),
            sample.join(", "),
        ));
    }
    for (svc_name, files) in hardcoded {
        let port = reg.get(&svc_name).ok().and_then(|s| s.port).unwrap_or(0);
        let sample: Vec<&str> = files.iter().take(5).map(String::as_str).collect();
        out.push(Finding::new(
            &svc_name,
            "hardcoded",
            FindingLevel::Warn,
            format!(
                "{} file ghi cứng địa chỉ cổng {port} (nên đọc biến *_URL)",
                files.len()
            ),
            sample.join(", "),
        ));
    }
    out
}

fn collect_code_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            let Ok(meta) = fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() {
                continue;
            }
            if meta.is_dir() {
                if !SKIP_DIRS.contains(&name_str.as_ref()) && !name_str.starts_with('.') {
                    stack.push(path);
                }
            } else if meta.is_file() {
                let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
                if CODE_EXTENSIONS.contains(&ext)
                    && !name_str.starts_with("test_")
                    && !name_str.contains(".test.")
                {
                    out.push(path);
                }
            }
        }
    }
    out
}

fn find_env_url_reads(text: &str) -> Vec<String> {
    const PREFIXES: &[&str] = &[
        "os.environ.get(",
        "os.getenv(",
        "os.environ[",
        "process.env.",
    ];
    let mut found = Vec::new();
    for &prefix in PREFIXES {
        let mut rest = text;
        while let Some(pos) = rest.find(prefix) {
            let after = &rest[pos + prefix.len()..];
            let trimmed = after.trim_start_matches(['"', '\'']);
            let ident_len = trimmed
                .bytes()
                .take_while(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
                .count();
            if ident_len > 4 {
                let var = &trimmed[..ident_len];
                if var.as_bytes()[0].is_ascii_uppercase() && var.ends_with("_URL") {
                    found.push(var.to_string());
                }
            }
            rest = after;
        }
    }
    found
}

fn find_localhost_ports(line: &str) -> Vec<u16> {
    let mut ports = Vec::new();
    for host in ["127.0.0.1:", "localhost:"] {
        let mut rest = line;
        while let Some(pos) = rest.find(host) {
            let after = &rest[pos + host.len()..];
            let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() {
                if let Ok(port) = digits.parse::<u16>() {
                    ports.push(port);
                }
            }
            rest = after;
        }
    }
    ports
}

/// Identifies 1-based line numbers in a Python file that are pure `#` comments or triple-quoted
/// docstrings so hardcoded-port scanning ignores documentation examples.
fn py_non_code_lines(text: &str) -> BTreeSet<usize> {
    let mut skip = BTreeSet::new();
    let mut in_triple: Option<&'static str> = None;

    for (idx, line) in text.lines().enumerate() {
        let lineno = idx + 1;
        let trimmed = line.trim();

        if let Some(delim) = in_triple {
            skip.insert(lineno);
            if trimmed.contains(delim) {
                in_triple = None;
            }
            continue;
        }

        if trimmed.starts_with('#') {
            skip.insert(lineno);
            continue;
        }

        for delim in ["\"\"\"", "'''"] {
            if let Some(after_open) = trimmed.strip_prefix(delim) {
                skip.insert(lineno);
                if !after_open.contains(delim) {
                    in_triple = Some(delim);
                }
                break;
            }
        }
    }
    skip
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn izumi_bin_words_are_checked_against_the_rust_cli() {
        let app = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/opencut");
        let known = vec!["media", "qc-video", "--bgm-delay"];
        assert!(missing_in_rust_cli(&app, known).is_empty());
        assert_eq!(
            missing_in_rust_cli(&app, vec!["khong-co", "--khong-co"]),
            ["khong-co", "--khong-co"]
        );
    }
}
