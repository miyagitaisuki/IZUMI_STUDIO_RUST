use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use clap::Subcommand;
use izumi_hub::mcp_gateway::serve_stdio;
use izumi_hub::registry::Registry;
use izumi_hub::server::serve as serve_dashboard;
use izumi_hub::shadow::{run_shadow_check, ShadowConfig};
use izumi_hub::HubConfig;
use serde_json::{json, Value};

#[derive(Debug, Subcommand)]
pub enum HubCommands {
    /// Start the local Izumi Hub HTTP server
    Up {
        /// Listening port on 127.0.0.1
        #[arg(long, default_value_t = 8700)]
        port: u16,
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
    /// Compare Python Hub (:8700) vs Rust Hub (:8701) in read-only shadow mode
    Shadow {
        /// Baseline Python Hub URL
        #[arg(long, default_value = "http://127.0.0.1:8700")]
        python_url: String,

        /// Shadow Rust Hub URL
        #[arg(long, default_value = "http://127.0.0.1:8701")]
        rust_url: String,

        /// Optional Bearer token forwarded to both servers
        #[arg(long)]
        token: Option<String>,

        /// Print raw JSON shadow report to stdout
        #[arg(long)]
        json: bool,
    },
    /// Serve the full Rust Hub dashboard, control API, and /svc/* proxy
    Dashboard {
        /// Bind host (non-loopback requires IZUMI_TOKEN)
        #[arg(long, default_value = "127.0.0.1")]
        host: String,

        /// Listening port (use 8701 for Chặng 6.6 shadow mode)
        #[arg(long, default_value_t = 8700)]
        port: u16,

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
        HubCommands::Shadow {
            python_url,
            rust_url,
            token,
            json: as_json,
        } => {
            let mut cfg = ShadowConfig::new(python_url, rust_url);
            cfg.token = token.or_else(|| std::env::var("IZUMI_TOKEN").ok());
            let rep = run_shadow_check(&cfg).await;
            if as_json {
                if let Ok(pretty) = serde_json::to_string_pretty(&rep) {
                    println!("{pretty}");
                }
            } else {
                println!(
                    "Hub Shadow: {}/{} matched ({} drifted) [{} vs {}]",
                    rep.matched,
                    rep.endpoints.len(),
                    rep.drifted,
                    rep.baseline_url,
                    rep.shadow_url
                );
                for ep in &rep.endpoints {
                    let tag = if ep.matched { "OK" } else { "DRIFT" };
                    println!("  [{tag}] {}", ep.endpoint);
                    for d in &ep.diffs {
                        println!("      - {d}");
                    }
                }
            }
            ExitCode::from(if rep.ok { 0 } else { 1 })
        }
        HubCommands::Dashboard {
            host,
            port,
            hub_root,
            token,
        } => {
            let root = resolve_hub_root(hub_root);
            let reg = match Registry::load(None, root) {
                Ok(r) => r,
                Err(err) => {
                    eprintln!("Failed to load Hub registry: {err}");
                    return ExitCode::from(1);
                }
            };
            let tok = token.or_else(|| std::env::var("IZUMI_TOKEN").ok().filter(|v| !v.is_empty()));
            let code = serve_dashboard(reg, &host, port, tok).await;
            let exit_u8 = u8::try_from(code).unwrap_or(1);
            ExitCode::from(exit_u8)
        }
        HubCommands::Mcp { profile, hub_root } => {
            let root = resolve_hub_root(hub_root);
            let reg = match Registry::load(None, root) {
                Ok(r) => r,
                Err(err) => {
                    eprintln!("Failed to load Hub registry: {err}");
                    return ExitCode::from(1);
                }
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
