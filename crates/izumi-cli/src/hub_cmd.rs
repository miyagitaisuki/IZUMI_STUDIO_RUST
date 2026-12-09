use std::path::PathBuf;
use std::process::{Command, ExitCode};
use std::time::Duration;

use clap::Subcommand;
use izumi_hub::capacity;
use izumi_hub::contracts::{self, project_mcp_json, FindingLevel};
use izumi_hub::mcp_gateway::serve_stdio;
use izumi_hub::registry::Registry;
use izumi_hub::repos;
use izumi_hub::server::{mcp_config, serve as serve_dashboard, validate_bind};
use izumi_hub::supervisor::{ActionResult, Supervisor};
use izumi_hub::HubConfig;
use serde_json::{json, Value};

#[derive(Debug, Subcommand)]
pub enum HubCommands {
    /// Start the local Izumi Hub GPU-lease HTTP server
    Up {
        /// Listening port on 127.0.0.1
        #[arg(long, default_value_t = 8700)]
        port: u16,
    },
    /// Start managed Hub services (all or named services, with dependencies)
    Start {
        /// Specific service names (empty = all enabled daemons)
        services: Vec<String>,

        /// Start only the named services without starting dependencies
        #[arg(long)]
        no_deps: bool,

        /// Print raw JSON results to stdout
        #[arg(long)]
        json: bool,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,
    },
    /// Stop managed Hub services
    Down {
        /// Specific service names (empty = all managed daemons)
        services: Vec<String>,

        /// Stop only the named services without stopping dependents
        #[arg(long)]
        no_dependents: bool,

        /// Graceful shutdown timeout in seconds
        #[arg(long, default_value_t = 8)]
        timeout_sec: u64,

        /// Print raw JSON results to stdout
        #[arg(long)]
        json: bool,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,
    },
    /// Tail recent log lines for a managed service
    Logs {
        /// Service name (e.g. textts, imeji_v2, aivis)
        service: String,

        /// Number of trailing lines to show
        #[arg(short = 'n', long, default_value_t = 80)]
        lines: usize,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,
    },
    /// Verify registry-to-code service contracts
    Contracts {
        /// Scan repository source files for unknown *_URL reads and hardcoded ports
        #[arg(long)]
        scan_code: bool,

        /// Print raw JSON findings to stdout
        #[arg(long)]
        json: bool,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,
    },
    /// Inspect ecosystem storage and pipeline capacity metrics
    Capacity {
        /// Force fresh disk scan instead of cached result
        #[arg(long)]
        fresh: bool,

        /// Print raw JSON capacity report to stdout
        #[arg(long)]
        json: bool,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,
    },
    /// Check Git status across configured ecosystem repositories
    Repos {
        /// Run git fetch before inspecting ahead/behind counts
        #[arg(long)]
        fetch: bool,

        /// Print raw JSON repository status list to stdout
        #[arg(long)]
        json: bool,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,
    },
    /// Print MCP client configuration JSON for Rust `izumi hub mcp`
    McpConfig {
        /// Optional MCP profile name (full, video, voice, assets, ops)
        #[arg(long)]
        profile: Option<String>,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,
    },
    /// Query live Hub and GPU lease status
    Status {
        /// Hub base URL
        #[arg(long, default_value = "http://127.0.0.1:8700")]
        url: String,

        /// Print raw JSON response to stdout
        #[arg(long)]
        json: bool,
    },
    /// Acquire the exclusive GPU lease
    Lease {
        /// Hub base URL
        #[arg(long, default_value = "http://127.0.0.1:8700")]
        url: String,

        /// Caller name (e.g. imeji_v2, blender, whisper, 4_build)
        #[arg(long)]
        holder: String,

        /// Lease TTL in seconds (10..=3600)
        #[arg(
            long,
            default_value_t = 300,
            value_parser = clap::value_parser!(u64).range(10..=3600)
        )]
        ttl_sec: u64,

        /// Minimum required free VRAM in MB
        #[arg(long, default_value_t = 0)]
        min_vram_mb: u64,

        /// Print raw JSON response to stdout
        #[arg(long)]
        json: bool,
    },
    /// Release an active GPU lease
    Release {
        /// Hub base URL
        #[arg(long, default_value = "http://127.0.0.1:8700")]
        url: String,

        /// Active lease UUID
        #[arg(long)]
        lease_id: Option<String>,

        /// Force-clear any active lease regardless of lease_id
        #[arg(long)]
        force: bool,

        /// Print raw JSON response to stdout
        #[arg(long)]
        json: bool,
    },
    /// Serve the full Rust Hub dashboard, control API, and /svc/* proxy
    Dashboard {
        /// Bind host (non-loopback requires IZUMI_TOKEN)
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Listening port
        #[arg(long, default_value_t = 8700)]
        port: u16,

        /// Start all enabled Hub services before serving the dashboard
        #[arg(long)]
        up: bool,

        /// Open the dashboard URL in the default browser
        #[arg(long)]
        open: bool,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,

        /// Optional Bearer token (defaults to IZUMI_TOKEN env var)
        #[arg(long)]
        token: Option<String>,
    },
    /// Run the unified Rust MCP stdio gateway
    Mcp {
        /// Optional MCP profile name (full, video, voice, assets, ops)
        #[arg(long)]
        profile: Option<String>,

        /// Hub root directory containing izumi.json (defaults to `<cwd>/hub`)
        #[arg(long)]
        hub_root: Option<PathBuf>,
    },
}

async fn handle_hub_response(resp: reqwest::Response, as_json: bool) -> ExitCode {
    let status = resp.status();
    let ok = status.is_success();
    let raw = match resp.text().await {
        Ok(text) => text,
        Err(err) => {
            eprintln!("Failed to read Hub response body: {err}");
            return ExitCode::from(1);
        }
    };

    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
        if as_json {
            if let Ok(pretty) = serde_json::to_string_pretty(&val) {
                println!("{pretty}");
            }
        } else if let Some(err) = val.get("error").and_then(Value::as_str) {
            eprintln!("Hub error ({status}): {err} ({val})");
        } else if let Ok(pretty) = serde_json::to_string_pretty(&val) {
            println!("{pretty}");
        }
        return ExitCode::from(if ok { 0 } else { 1 });
    }

    eprintln!("Hub returned {status}: {raw}");
    ExitCode::from(if ok { 0 } else { 1 })
}

fn load_registry(hub_root: Option<PathBuf>) -> Result<Registry, ExitCode> {
    let root = resolve_hub_root(hub_root);
    Registry::load(None, root).map_err(|err| {
        eprintln!("Failed to load Hub registry: {err}");
        ExitCode::from(1)
    })
}

fn print_action_results(results: &[ActionResult], as_json: bool) -> ExitCode {
    if as_json {
        if let Ok(pretty) = serde_json::to_string_pretty(results) {
            println!("{pretty}");
        }
    } else {
        for r in results {
            let mark = if r.ok { "OK" } else { "ERR" };
            println!("[{mark}] {} ({}): {}", r.name, r.action, r.detail);
        }
    }
    let all_ok = results.iter().all(|r| r.ok);
    ExitCode::from(if all_ok { 0 } else { 1 })
}

fn open_dashboard_browser(host: &str, port: u16) {
    let connect_host = if host == "0.0.0.0" || host == "::" || host == "[::]" {
        "127.0.0.1"
    } else {
        host
    };
    let url = if connect_host.contains(':') && !connect_host.starts_with('[') {
        format!("http://[{connect_host}]:{port}/")
    } else {
        format!("http://{connect_host}:{port}/")
    };
    #[cfg(target_os = "windows")]
    let _ = Command::new("cmd").args(["/C", "start", "", &url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(&url).spawn();
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    let _ = Command::new("xdg-open").arg(&url).spawn();
}

pub async fn run_hub_command(cmd: HubCommands) -> ExitCode {
    match cmd {
        HubCommands::Up { port } => {
            let _ = tracing_subscriber::fmt()
                .with_env_filter(
                    tracing_subscriber::EnvFilter::try_from_default_env()
                        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
                )
                .try_init();

            let cfg = HubConfig { port };
            match izumi_hub::run_server(cfg).await {
                Ok(()) => ExitCode::from(0),
                Err(err) => {
                    eprintln!("{err}");
                    ExitCode::from(1)
                }
            }
        }
        HubCommands::Start {
            services,
            no_deps,
            json: as_json,
            hub_root,
        } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let sup = Supervisor::new(reg);
            let names: Vec<&str> = services.iter().map(String::as_str).collect();
            match sup.start(&names, !no_deps, true).await {
                Ok(results) => print_action_results(&results, as_json),
                Err(err) => {
                    eprintln!("Failed to start services: {err}");
                    ExitCode::from(1)
                }
            }
        }
        HubCommands::Down {
            services,
            no_dependents,
            timeout_sec,
            json: as_json,
            hub_root,
        } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let sup = Supervisor::new(reg);
            let names: Vec<&str> = services.iter().map(String::as_str).collect();
            match sup
                .stop(&names, !no_dependents, Duration::from_secs(timeout_sec))
                .await
            {
                Ok(results) => print_action_results(&results, as_json),
                Err(err) => {
                    eprintln!("Failed to stop services: {err}");
                    ExitCode::from(1)
                }
            }
        }
        HubCommands::Logs {
            service,
            lines,
            hub_root,
        } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let sup = Supervisor::new(reg);
            for line in sup.tail(&service, lines) {
                println!("{line}");
            }
            ExitCode::from(0)
        }
        HubCommands::Contracts {
            scan_code,
            json: as_json,
            hub_root,
        } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let findings = contracts::check(&reg, scan_code);
            let summary = contracts::summary(&findings);
            let has_fail = findings.iter().any(|f| f.level == FindingLevel::Fail);
            if as_json {
                let payload = json!({ "summary": summary, "findings": findings });
                if let Ok(pretty) = serde_json::to_string_pretty(&payload) {
                    println!("{pretty}");
                }
            } else {
                for f in &findings {
                    let lvl = f.level.as_str().to_ascii_uppercase();
                    println!(
                        "[{lvl}] {}:{} ({}) — {}",
                        f.service, f.kind, f.where_found, f.detail
                    );
                }
                println!(
                    "Contracts summary: ok={} warn={} fail={}",
                    summary.get("ok").copied().unwrap_or(0),
                    summary.get("warn").copied().unwrap_or(0),
                    summary.get("fail").copied().unwrap_or(0)
                );
            }
            ExitCode::from(if has_fail { 1 } else { 0 })
        }
        HubCommands::Capacity {
            fresh,
            json: as_json,
            hub_root,
        } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let rep = capacity::report(&reg, None, None, None, fresh);
            if as_json {
                if let Ok(pretty) = serde_json::to_string_pretty(&rep) {
                    println!("{pretty}");
                }
            } else {
                println!("Capacity overall: {}", rep.level);
                for m in &rep.metrics {
                    let val = m
                        .value
                        .map_or_else(|| "-".to_string(), |v| format!("{v:.1} {}", m.unit));
                    println!("  [{}] {}: {} ({})", m.level, m.label, val, m.detail);
                }
            }
            ExitCode::from(if rep.level == "over" { 1 } else { 0 })
        }
        HubCommands::Repos {
            fetch,
            json: as_json,
            hub_root,
        } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let rows = repos::status_all(&reg, fetch);
            if as_json {
                if let Ok(pretty) = serde_json::to_string_pretty(&rows) {
                    println!("{pretty}");
                }
            } else {
                for r in &rows {
                    let branch = r.branch.as_deref().unwrap_or("-");
                    println!(
                        "[{}] {} ({branch}, changed={})",
                        r.state.as_str(),
                        r.key,
                        r.changed
                    );
                }
            }
            ExitCode::from(0)
        }
        HubCommands::McpConfig { profile, hub_root } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let out = if let Some(prof) = profile.as_deref() {
                match project_mcp_json(&reg, Some(prof)) {
                    Ok(v) => v,
                    Err(err) => {
                        eprintln!("Failed to build MCP config: {err}");
                        return ExitCode::from(1);
                    }
                }
            } else {
                mcp_config(&reg)
            };
            if let Ok(pretty) = serde_json::to_string_pretty(&out) {
                println!("{pretty}");
            }
            ExitCode::from(0)
        }
        HubCommands::Status { url, json } => {
            let client = reqwest::Client::new();
            let endpoint = format!("{}/status", url.trim_end_matches('/'));
            match client
                .get(&endpoint)
                .timeout(Duration::from_secs(3))
                .send()
                .await
            {
                Ok(resp) => handle_hub_response(resp, json).await,
                Err(err) => {
                    eprintln!("Failed to reach Hub at {endpoint}: {err}");
                    ExitCode::from(1)
                }
            }
        }
        HubCommands::Lease {
            url,
            holder,
            ttl_sec,
            min_vram_mb,
            json: as_json,
        } => {
            let client = reqwest::Client::new();
            let endpoint = format!("{}/gpu/acquire", url.trim_end_matches('/'));
            let payload = json!({
                "holder": holder,
                "ttl_sec": ttl_sec,
                "min_vram_mb": min_vram_mb,
            });
            match client
                .post(&endpoint)
                .timeout(Duration::from_secs(12))
                .json(&payload)
                .send()
                .await
            {
                Ok(resp) => handle_hub_response(resp, as_json).await,
                Err(err) => {
                    eprintln!("Failed to call {endpoint}: {err}");
                    ExitCode::from(1)
                }
            }
        }
        HubCommands::Release {
            url,
            lease_id,
            force,
            json: as_json,
        } => {
            if lease_id.is_none() && !force {
                eprintln!("Error: provide --lease-id <UUID> or pass --force");
                return ExitCode::from(2);
            }

            let client = reqwest::Client::new();
            let endpoint = format!("{}/gpu/release", url.trim_end_matches('/'));
            let payload = json!({
                "lease_id": lease_id,
                "force": force,
            });
            match client
                .post(&endpoint)
                .timeout(Duration::from_secs(3))
                .json(&payload)
                .send()
                .await
            {
                Ok(resp) => handle_hub_response(resp, as_json).await,
                Err(err) => {
                    eprintln!("Failed to call {endpoint}: {err}");
                    ExitCode::from(1)
                }
            }
        }
        HubCommands::Dashboard {
            host,
            port,
            up,
            open,
            hub_root,
            token,
        } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let tok = token.or_else(|| std::env::var("IZUMI_TOKEN").ok().filter(|v| !v.is_empty()));
            if validate_bind(&host, tok.as_deref()) != 0 {
                let code = serve_dashboard(reg, &host, port, tok).await;
                let exit_u8 = u8::try_from(code).unwrap_or(1);
                return ExitCode::from(exit_u8);
            }
            if up {
                // CLONE_REASON: share loaded Registry with Supervisor before passing to serve
                let sup = Supervisor::new(reg.clone());
                match sup.start(&[], true, true).await {
                    Ok(results) => {
                        let _ = print_action_results(&results, false);
                    }
                    Err(err) => {
                        eprintln!("Warning: failed to start Hub services: {err}");
                    }
                }
            }
            if open {
                open_dashboard_browser(&host, port);
            }
            let code = serve_dashboard(reg, &host, port, tok).await;
            let exit_u8 = u8::try_from(code).unwrap_or(1);
            ExitCode::from(exit_u8)
        }
        HubCommands::Mcp { profile, hub_root } => {
            let reg = match load_registry(hub_root) {
                Ok(r) => r,
                Err(code) => return code,
            };
            let reader = tokio::io::BufReader::new(tokio::io::stdin());
            let writer = tokio::io::stdout();
            match serve_stdio(reg, reader, writer, profile.as_deref()).await {
                Ok(()) => ExitCode::from(0),
                Err(err) => {
                    eprintln!("MCP gateway error: {err}");
                    ExitCode::from(1)
                }
            }
        }
    }
}

fn resolve_hub_root(explicit: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = explicit {
        return dir;
    }
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let hub_sub = cwd.join("hub");
    if hub_sub.is_dir() {
        hub_sub
    } else {
        cwd
    }
}
