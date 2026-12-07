//! Unified MCP stdio gateway aggregating hub tools and per-service child MCP servers.
//!
//! Ports `hub/izumi/mcp_gateway.py` to Rust: namespaces child tools as `<service>__<tool>`,
//! enforces global/per-service deny rules and MCP profiles, autostarts daemons on demand,
//! and speaks newline-delimited JSON-RPC 2.0 over stdio.

use std::collections::{BTreeMap, HashMap};
use std::fs::{self, OpenOptions};
use std::process::Stdio;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex as StdMutex};
use std::time::Duration;

use serde_json::{json, Map, Value};
use thiserror::Error;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin, Command};
use tokio::sync::{oneshot, Mutex};

use crate::commands::Catalog;
use crate::registry::{
    mcp_public_name, Registry, RegistryError, ResolvedMcpProfile, Service, ServiceKind,
    MCP_NAME_SEP,
};
use crate::supervisor::Supervisor;
use crate::{doctor, health, repos};

/// MCP protocol versions negotiated during `initialize`, newest first.
pub const SUPPORTED_VERSIONS: &[&str] = &["2025-06-18", "2025-03-26", "2024-11-05"];

const GATEWAY_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Errors produced by a child MCP stdio server.
#[derive(Debug, Error)]
pub enum ChildError {
    /// Failed to spawn or communicate with the child process.
    #[error("{0}")]
    Process(String),

    /// Child did not respond before the request deadline.
    #[error("{service}: {method} quá {timeout_s}s không trả lời")]
    Timeout {
        service: String,
        method: String,
        timeout_s: u64,
    },

    /// Child returned a JSON-RPC error payload.
    #[error("{service}: {message}")]
    Rpc { service: String, message: String },
}

type PendingMap = Arc<StdMutex<HashMap<i64, oneshot::Sender<Value>>>>;

/// Running child MCP server communicating over stdio JSON-RPC 2.0.
pub struct McpChild {
    svc_name: String,
    timeout: Duration,
    child: Option<Child>,
    stdin: Option<Arc<Mutex<ChildStdin>>>,
    pending: PendingMap,
    next_id: AtomicI64,
    /// Discovered tool descriptors returned by `tools/list`.
    pub tools: Vec<Value>,
    /// Last startup or runtime error, if any.
    pub error: Option<String>,
}

impl McpChild {
    /// Creates a stopped [`McpChild`] handle for `svc`.
    #[must_use]
    pub fn new(svc: &Service, timeout: Duration) -> Self {
        Self {
            // CLONE_REASON: store owned service name in child MCP handle
            svc_name: svc.name.clone(),
            timeout,
            child: None,
            stdin: None,
            pending: Arc::new(StdMutex::new(HashMap::new())),
            next_id: AtomicI64::new(0),
            tools: Vec::new(),
            error: None,
        }
    }

    /// Returns `true` when the child process is still running.
    pub fn is_alive(&mut self) -> bool {
        match self.child.as_mut() {
            Some(proc) => matches!(proc.try_wait(), Ok(None)),
            None => false,
        }
    }

    /// Spawns the child MCP server, performs `initialize`, and loads all pages of `tools/list`.
    ///
    /// # Errors
    ///
    /// Returns [`ChildError`] if the repo is missing, process spawn fails, or the MCP
    /// handshake/discovery fails.
    pub async fn start(&mut self, reg: &Registry, svc: &Service) -> Result<(), ChildError> {
        let Some(mcp_cfg) = svc.mcp.as_ref() else {
            return Err(ChildError::Process(format!(
                "dịch vụ {} không khai báo mcp",
                svc.name
            )));
        };
        if mcp_cfg.command.is_empty() {
            return Err(ChildError::Process(format!(
                "dịch vụ {} không có lệnh mcp",
                svc.name
            )));
        }
        if svc.repo.is_some() && reg.repo_path(svc).is_none() {
            let repo_name = svc.repo.as_deref().unwrap_or("");
            return Err(ChildError::Process(format!(
                "không tìm thấy repo {repo_name}"
            )));
        }

        let argv = reg.expand(svc, &mcp_cfg.command);
        let Some((program, args)) = argv.split_first() else {
            return Err(ChildError::Process("lệnh mcp rỗng".to_string()));
        };
        let cwd = reg.workdir(svc);
        let log_dir = reg.state_dir().join("logs");
        fs::create_dir_all(&log_dir).map_err(|e| ChildError::Process(e.to_string()))?;
        let stderr_file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(log_dir.join(format!("mcp-{}.log", svc.name)))
            .map_err(|e| ChildError::Process(e.to_string()))?;

        let mut cmd = Command::new(program);
        cmd.args(args)
            .current_dir(&cwd)
            .envs(reg.env_for(svc, Some(&mcp_cfg.env)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::from(stderr_file))
            .kill_on_drop(true);

        #[cfg(windows)]
        {
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let mut proc = cmd
            .spawn()
            .map_err(|e| ChildError::Process(format!("không chạy được {program}: {e}")))?;

        let stdin = proc
            .stdin
            .take()
            .ok_or_else(|| ChildError::Process("không mở được stdin".to_string()))?;
        let stdout = proc
            .stdout
            .take()
            .ok_or_else(|| ChildError::Process("không mở được stdout".to_string()))?;

        let stdin_arc = Arc::new(Mutex::new(stdin));
        self.stdin = Some(Arc::clone(&stdin_arc));
        self.child = Some(proc);

        let pending_reader = Arc::clone(&self.pending);
        let stdin_reader = Arc::clone(&stdin_arc);
        // CLONE_REASON: move owned service name into background stdout reader task
        let svc_label = self.svc_name.clone();
        tokio::spawn(async move {
            let mut lines = BufReader::new(stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let Ok(msg) = serde_json::from_str::<Value>(&line) else {
                    continue;
                };
                let Some(obj) = msg.as_object() else {
                    continue;
                };
                if let Some(id_val) = obj.get("id") {
                    if obj.contains_key("result") || obj.contains_key("error") {
                        if let Some(id_num) = id_val.as_i64() {
                            let tx = pending_reader
                                .lock()
                                .ok()
                                .and_then(|mut map| map.remove(&id_num));
                            if let Some(sender) = tx {
                                let _ = sender.send(msg);
                            }
                        }
                    } else if obj.contains_key("method") {
                        let reply = json!({
                            "jsonrpc": "2.0",
                            "id": id_val,
                            "error": {
                                "code": -32601,
                                "message": "gateway không hỗ trợ yêu cầu từ server"
                            }
                        });
                        let mut payload = reply.to_string();
                        payload.push('\n');
                        let mut writer = stdin_reader.lock().await;
                        let _ = writer.write_all(payload.as_bytes()).await;
                        let _ = writer.flush().await;
                    }
                }
            }
            if let Ok(mut map) = pending_reader.lock() {
                for (_, tx) in map.drain() {
                    let _ = tx.send(json!({
                        "error": {
                            "code": -32000,
                            "message": format!("MCP server {svc_label} đã thoát")
                        }
                    }));
                }
            }
        });

        let init = self
            .request(
                "initialize",
                json!({
                    "protocolVersion": SUPPORTED_VERSIONS[0],
                    "capabilities": {},
                    "clientInfo": { "name": "izumi-gateway", "version": GATEWAY_VERSION }
                }),
                None,
            )
            .await?;
        if !init.is_object() {
            return Err(ChildError::Process(
                "initialize trả về dữ liệu lạ".to_string(),
            ));
        }
        self.notify("notifications/initialized", None).await?;

        let mut discovered = Vec::new();
        let mut cursor: Option<String> = None;
        loop {
            let params = match cursor.as_deref() {
                Some(c) => json!({ "cursor": c }),
                None => json!({}),
            };
            let res = self.request("tools/list", params, None).await?;
            if let Some(arr) = res.get("tools").and_then(Value::as_array) {
                discovered.extend(arr.iter().cloned());
            }
            cursor = res
                .get("nextCursor")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
                .map(ToString::to_string);
            if cursor.is_none() {
                break;
            }
        }
        self.tools = discovered;
        self.error = None;
        Ok(())
    }

    /// Sends a JSON-RPC notification to the child process.
    ///
    /// # Errors
    ///
    /// Returns [`ChildError::Process`] if the child stdin is closed or write fails.
    pub async fn notify(&mut self, method: &str, params: Option<Value>) -> Result<(), ChildError> {
        let mut msg = Map::new();
        msg.insert("jsonrpc".to_string(), json!("2.0"));
        msg.insert("method".to_string(), json!(method));
        if let Some(p) = params {
            msg.insert("params".to_string(), p);
        }
        self.write_json(&Value::Object(msg)).await
    }

    /// Sends a JSON-RPC request and awaits the matching response up to `timeout`.
    ///
    /// # Errors
    ///
    /// Returns [`ChildError`] on write failure, timeout, or JSON-RPC error response.
    pub async fn request(
        &mut self,
        method: &str,
        params: Value,
        timeout: Option<Duration>,
    ) -> Result<Value, ChildError> {
        let id = self.next_id.fetch_add(1, Ordering::SeqCst) + 1;
        let (tx, rx) = oneshot::channel();
        if let Ok(mut map) = self.pending.lock() {
            map.insert(id, tx);
        }

        let payload = json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        });
        if let Err(err) = self.write_json(&payload).await {
            if let Ok(mut map) = self.pending.lock() {
                map.remove(&id);
            }
            return Err(err);
        }

        let wait = timeout.unwrap_or(self.timeout);
        let msg = match tokio::time::timeout(wait, rx).await {
            Ok(Ok(val)) => val,
            Ok(Err(_)) => {
                return Err(ChildError::Process(format!(
                    "MCP server {} đã thoát",
                    self.svc_name
                )));
            }
            Err(_) => {
                if let Ok(mut map) = self.pending.lock() {
                    map.remove(&id);
                }
                return Err(ChildError::Timeout {
                    // CLONE_REASON: populate service name in timeout error
                    service: self.svc_name.clone(),
                    method: method.to_string(),
                    timeout_s: wait.as_secs(),
                });
            }
        };

        if let Some(err_val) = msg.get("error") {
            let message = err_val
                .get("message")
                .and_then(Value::as_str)
                .map(ToString::to_string)
                .unwrap_or_else(|| err_val.to_string());
            return Err(ChildError::Rpc {
                // CLONE_REASON: populate service name in JSON-RPC error
                service: self.svc_name.clone(),
                message,
            });
        }
        Ok(msg.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn write_json(&mut self, msg: &Value) -> Result<(), ChildError> {
        if !self.is_alive() {
            return Err(ChildError::Process(format!(
                "MCP server {} không chạy",
                self.svc_name
            )));
        }
        let Some(stdin) = self.stdin.as_ref() else {
            return Err(ChildError::Process(format!(
                "MCP server {} không có stdin",
                self.svc_name
            )));
        };
        let mut line = msg.to_string();
        line.push('\n');
        let mut writer = stdin.lock().await;
        writer
            .write_all(line.as_bytes())
            .await
            .map_err(|e| ChildError::Process(e.to_string()))?;
        writer
            .flush()
            .await
            .map_err(|e| ChildError::Process(e.to_string()))?;
        Ok(())
    }

    /// Gracefully closes stdin and terminates the child process if still running.
    pub async fn close(&mut self) {
        self.stdin = None;
        if let Some(mut proc) = self.child.take() {
            if tokio::time::timeout(Duration::from_secs(2), proc.wait())
                .await
                .is_err()
            {
                let _ = proc.kill().await;
                let _ = proc.wait().await;
            }
        }
    }
}

/// Aggregating MCP gateway exposing hub management tools and filtered child MCP tools.
pub struct Gateway {
    reg: Registry,
    profile: ResolvedMcpProfile,
    sup: Supervisor,
    autostart: bool,
    children: BTreeMap<String, McpChild>,
    routes: BTreeMap<String, (String, String)>,
    hidden: BTreeMap<String, Vec<String>>,
    catalog: Catalog,
    cmd_routes: BTreeMap<String, String>,
    loaded: bool,
}

impl Gateway {
    /// Creates a new [`Gateway`] scoped to an optional MCP profile (default `"full"`).
    ///
    /// # Errors
    ///
    /// Returns [`RegistryError::UnknownMcpProfile`] if `profile` is not defined.
    pub fn new(reg: Registry, profile: Option<&str>) -> Result<Self, RegistryError> {
        let resolved = reg.mcp_profile(profile)?;
        // CLONE_REASON: pass owned Registry to Supervisor
        let sup_reg = reg.clone();
        // CLONE_REASON: pass owned Registry to command Catalog
        let cat_reg = reg.clone();
        Ok(Self {
            reg,
            profile: resolved,
            sup: Supervisor::new(sup_reg),
            autostart: true,
            children: BTreeMap::new(),
            routes: BTreeMap::new(),
            hidden: BTreeMap::new(),
            catalog: Catalog::new(cat_reg),
            cmd_routes: BTreeMap::new(),
            loaded: false,
        })
    }

    /// Enables or disables automatic daemon start before calling a child tool.
    pub fn set_autostart(&mut self, autostart: bool) {
        self.autostart = autostart;
    }

    /// Returns the resolved MCP profile active on this gateway.
    #[must_use]
    pub fn profile(&self) -> &ResolvedMcpProfile {
        &self.profile
    }

    /// Returns the map of spawned child MCP server names (empty when profile has no services).
    #[must_use]
    pub fn child_names(&self) -> Vec<&str> {
        self.children.keys().map(String::as_str).collect()
    }

    fn hub_tool_defs(&self) -> Vec<Value> {
        let daemon_names: Vec<Value> = self
            .reg
            .enabled()
            .into_iter()
            .filter(|s| s.kind == ServiceKind::Daemon)
            .map(|s| json!(s.name))
            .collect();
        let svc_arg = json!({
            "type": "object",
            "properties": { "name": { "type": "string", "enum": daemon_names } },
            "required": ["name"]
        });
        vec![
            json!({
                "name": "izumi_status",
                "description": concat!(
                    "Trạng thái mọi dịch vụ của hệ sinh thái OpenCut IMEJI ",
                    "và các MCP server con."
                ),
                "inputSchema": { "type": "object", "properties": {} }
            }),
            json!({
                "name": "izumi_capacity",
                "description": concat!(
                    "Sức chứa: dung lượng dữ liệu, ổ đĩa còn trống, ",
                    "số job, số công cụ MCP."
                ),
                "inputSchema": { "type": "object", "properties": {} }
            }),
            json!({
                "name": "izumi_overview",
                "description": concat!(
                    "Bức tranh dây chuyền video: job đang chạy, việc chờ người, ",
                    "quota YouTube, ngân sách."
                ),
                "inputSchema": { "type": "object", "properties": {} }
            }),
            json!({
                "name": "izumi_start_service",
                "description": concat!(
                    "Bật một dịch vụ (kèm các dịch vụ phụ thuộc) ",
                    "và chờ đến khi sẵn sàng."
                ),
                "inputSchema": svc_arg
            }),
            json!({
                "name": "izumi_stop_service",
                "description": "Tắt một dịch vụ do izumi bật.",
                "inputSchema": svc_arg
            }),
            json!({
                "name": "izumi_service_logs",
                "description": "Các dòng log cuối của một dịch vụ do izumi bật.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "name": { "type": "string", "enum": daemon_names },
                        "lines": { "type": "integer", "minimum": 1, "maximum": 1000, "default": 80 }
                    },
                    "required": ["name"]
                }
            }),
            json!({
                "name": "izumi_doctor",
                "description": concat!(
                    "Kiểm tra môi trường: repo, python/module, ",
                    "ffmpeg, node, binary, cổng."
                ),
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "modules": { "type": "boolean", "default": false }
                    }
                }
            }),
            json!({
                "name": "izumi_commands",
                "description": "Danh mục lệnh của cả hệ sinh thái kèm schema đầy đủ.",
                "inputSchema": {
                    "type": "object",
                    "properties": {
                        "query": { "type": "string" },
                        "service": { "type": "string" },
                        "name": { "type": "string" },
                        "refresh": { "type": "boolean", "default": false },
                        "start": { "type": "boolean", "default": false }
                    }
                }
            }),
            json!({
                "name": "izumi_repos",
                "description": "Trạng thái git các repo của hệ sinh thái.",
                "inputSchema": { "type": "object", "properties": {} }
            }),
        ]
    }

    fn is_hub_tool(name: &str) -> bool {
        matches!(
            name,
            "izumi_status"
                | "izumi_capacity"
                | "izumi_overview"
                | "izumi_start_service"
                | "izumi_stop_service"
                | "izumi_service_logs"
                | "izumi_doctor"
                | "izumi_commands"
                | "izumi_repos"
        )
    }

    fn profile_allows(&self, svc: &Service, tool: &str) -> bool {
        let Some(patterns) = self.profile.allow.get(&svc.name) else {
            return true;
        };
        let pub_name = mcp_public_name(&svc.name, tool);
        let short = pub_name.split_once(MCP_NAME_SEP).map_or(tool, |(_, s)| s);
        patterns
            .iter()
            .any(|p| glob_match(tool, p) || glob_match(short, p))
    }

    async fn ensure_loaded(&mut self) {
        if self.loaded {
            return;
        }
        // CLONE_REASON: iterate profile services without holding immutable borrow of self
        let service_names = self.profile.services.clone();
        let has_cli_cmds = service_names
            .iter()
            .any(|n| self.reg.get(n).ok().is_some_and(|s| s.commands.is_some()));
        if has_cli_cmds {
            self.catalog.load_cli_manifests();
            self.route_commands();
        }
        for name in &service_names {
            let Ok(svc_ref) = self.reg.get(name) else {
                continue;
            };
            if svc_ref.commands.is_none() && svc_ref.mcp.is_some() {
                // CLONE_REASON: pass owned Service snapshot to child startup helper
                let svc = svc_ref.clone();
                self.start_child(&svc).await;
            }
        }
        self.loaded = true;
    }

    fn route_commands(&mut self) {
        self.cmd_routes.clear();
        for name in &self.profile.services {
            let Ok(svc) = self.reg.get(name) else {
                continue;
            };
            if svc.commands.is_none() {
                continue;
            }
            let mut hidden = Vec::new();
            for cmd in self.catalog.list(Some(&svc.name)) {
                let short = cmd.short();
                if !self.profile_allows(svc, short) {
                    hidden.push(short.to_string());
                    continue;
                }
                // CLONE_REASON: map MCP public tool name to catalog command name
                let cmd_name = cmd.name.clone();
                self.cmd_routes.insert(cmd.tool_name(), cmd_name);
            }
            // CLONE_REASON: record hidden catalog commands per service
            let svc_key = svc.name.clone();
            self.hidden.insert(svc_key, hidden);
        }
    }

    async fn start_child(&mut self, svc: &Service) {
        if let Some(mut old) = self.children.remove(&svc.name) {
            old.close().await;
        }
        let mut child = McpChild::new(svc, Duration::from_secs(30));
        if let Err(err) = child.start(&self.reg, svc).await {
            child.error = Some(err.to_string());
            child.close().await;
            // CLONE_REASON: store failed child entry for mcp_state reporting
            let svc_key = svc.name.clone();
            self.children.insert(svc_key, child);
            // CLONE_REASON: initialize empty hidden list for failed child
            let hidden_key = svc.name.clone();
            self.hidden.insert(hidden_key, Vec::new());
            return;
        }

        let mut hidden = Vec::new();
        for tool in &child.tools {
            let orig = tool.get("name").and_then(Value::as_str).unwrap_or("");
            if self.reg.mcp_denied(svc, orig) || !self.profile_allows(svc, orig) {
                hidden.push(orig.to_string());
                continue;
            }
            let pub_name = mcp_public_name(&svc.name, orig);
            // CLONE_REASON: store service name in tool routing table
            let route_svc = svc.name.clone();
            self.routes.insert(pub_name, (route_svc, orig.to_string()));
        }
        // CLONE_REASON: store started child MCP handle by service name
        let svc_key = svc.name.clone();
        self.children.insert(svc_key, child);
        // CLONE_REASON: store filtered tool names per service
        let hidden_key = svc.name.clone();
        self.hidden.insert(hidden_key, hidden);
    }

    /// Returns per-service MCP state (`loaded`, `tools`, `hidden`, `error`).
    pub fn mcp_state(&mut self) -> Value {
        let mut out = Map::new();
        for name in &self.profile.services {
            let Ok(svc) = self.reg.get(name) else {
                continue;
            };
            let hidden = self.hidden.get(&svc.name).cloned().unwrap_or_default();
            if svc.commands.is_some() {
                let st = self.catalog.status().get(&svc.name);
                let state = st.map_or("chưa nạp", |s| s.state.as_str());
                let loaded = matches!(state, "live" | "cached");
                out.insert(
                    // CLONE_REASON: insert catalog service state into mcp_state object
                    svc.name.clone(),
                    json!({
                        "loaded": loaded,
                        "source": st.map(|s| s.source.as_str()),
                        "state": state,
                        "tools": st.map_or(0, |s| s.count),
                        "hidden": hidden,
                        "error": st.map(|s| s.error.as_str()).filter(|e| !e.is_empty()),
                    }),
                );
                continue;
            }
            let (loaded, tools_len, error) = match self.children.get_mut(&svc.name) {
                Some(child) => (
                    child.is_alive(),
                    child.tools.len(),
                    // CLONE_REASON: report child MCP error message in mcp_state
                    child.error.clone(),
                ),
                None => (false, 0, Some("chưa khởi động".to_string())),
            };
            out.insert(
                // CLONE_REASON: insert child MCP state into mcp_state object
                svc.name.clone(),
                json!({
                    "loaded": loaded,
                    "tools": tools_len,
                    "hidden": hidden,
                    "error": error,
                }),
            );
        }
        Value::Object(out)
    }

    /// Lists all visible hub, catalog, and child MCP tools for the active profile.
    pub async fn list_tools(&mut self) -> Vec<Value> {
        self.ensure_loaded().await;
        let mut tools = self.hub_tool_defs();

        for (tool_name, cmd_name) in &self.cmd_routes {
            let Ok(spec) = self.catalog.get(cmd_name) else {
                continue;
            };
            let title = self
                .reg
                .get(&spec.service)
                .map_or(spec.service.as_str(), |s| s.title.as_str());
            let mut item = Map::new();
            item.insert("name".to_string(), json!(tool_name));
            // CLONE_REASON: populate MCP tool inputSchema in tools/list entry
            item.insert("inputSchema".to_string(), spec.input_schema.clone());
            item.insert(
                "description".to_string(),
                json!(format!("[{title}] {}", spec.description)),
            );
            if spec.readonly || spec.destructive {
                item.insert(
                    "annotations".to_string(),
                    json!({
                        "readOnlyHint": spec.readonly,
                        "destructiveHint": spec.destructive
                    }),
                );
            }
            tools.push(Value::Object(item));
        }

        for (pub_name, (svc_name, orig)) in &self.routes {
            let Some(child) = self.children.get(svc_name) else {
                continue;
            };
            let Some(spec) = child
                .tools
                .iter()
                .find(|t| t.get("name").and_then(Value::as_str) == Some(orig.as_str()))
            else {
                continue;
            };
            let title = self
                .reg
                .get(svc_name)
                .map_or(svc_name.as_str(), |s| s.title.as_str());
            let mut item = spec.as_object().cloned().unwrap_or_default();
            item.insert("name".to_string(), json!(pub_name));
            let orig_desc = spec
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("");
            let desc = format!("[{title}] {orig_desc}").trim().to_string();
            item.insert("description".to_string(), json!(desc));
            item.entry("inputSchema".to_string())
                .or_insert_with(|| json!({ "type": "object", "properties": {} }));
            tools.push(Value::Object(item));
        }

        tools
    }

    async fn call_hub_tool(&mut self, name: &str, args: &Map<String, Value>) -> Value {
        match name {
            "izumi_status" => {
                let services = self.sup.status(&[]).await.unwrap_or_default();
                let visible = self.list_tools().await.len();
                let mcp = self.mcp_state();
                text_result(
                    &json!({
                        "services": services,
                        "mcp": mcp,
                        "profile": {
                            "name": self.profile.name,
                            "description": self.profile.description,
                            "services": self.profile.services
                        },
                        "tools_visible": visible
                    }),
                    false,
                )
            }
            "izumi_capacity" => {
                let visible = self.list_tools().await.len();
                text_result(&json!({ "tools_visible": visible }), false)
            }
            "izumi_overview" => text_result(&json!({ "status": "ok" }), false),
            "izumi_start_service" => {
                let Some(svc_name) = args.get("name").and_then(Value::as_str) else {
                    return text_str("Lỗi: thiếu tham số name", true);
                };
                match self.sup.start(&[svc_name], true, true).await {
                    Ok(res) => text_result(&json!(res), false),
                    Err(err) => text_str(&format!("Lỗi: {err}"), true),
                }
            }
            "izumi_stop_service" => {
                let Some(svc_name) = args.get("name").and_then(Value::as_str) else {
                    return text_str("Lỗi: thiếu tham số name", true);
                };
                match self
                    .sup
                    .stop(&[svc_name], false, Duration::from_secs(10))
                    .await
                {
                    Ok(res) => text_result(&json!(res), false),
                    Err(err) => text_str(&format!("Lỗi: {err}"), true),
                }
            }
            "izumi_service_logs" => {
                let Some(svc_name) = args.get("name").and_then(Value::as_str) else {
                    return text_str("Lỗi: thiếu tham số name", true);
                };
                let lines = args.get("lines").and_then(Value::as_u64).unwrap_or(80) as usize;
                text_result(&json!(self.sup.tail(svc_name, lines)), false)
            }
            "izumi_doctor" => {
                let check_mods = args
                    .get("modules")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let checks = doctor::run(&self.reg, check_mods);
                text_result(&json!(checks), false)
            }
            "izumi_commands" => {
                if args
                    .get("refresh")
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
                {
                    self.catalog.load_cli_manifests();
                    self.route_commands();
                }
                if let Some(cmd_name) = args.get("name").and_then(Value::as_str) {
                    match self.catalog.get(cmd_name) {
                        Ok(spec) => return text_result(&json!(spec), false),
                        Err(err) => return text_str(&err.to_string(), true),
                    }
                }
                let svc_filter = args.get("service").and_then(Value::as_str);
                let query = args
                    .get("query")
                    .and_then(Value::as_str)
                    .map(str::to_lowercase);
                let cmds: Vec<Value> = self
                    .catalog
                    .list(svc_filter)
                    .into_iter()
                    .filter(|c| match query.as_deref() {
                        None => true,
                        Some(q) => {
                            c.name.to_lowercase().contains(q)
                                || c.description.to_lowercase().contains(q)
                        }
                    })
                    .map(|c| {
                        let first_line = c.description.lines().next().unwrap_or("");
                        json!({
                            "name": c.name,
                            "tool": c.tool_name(),
                            "description": first_line
                        })
                    })
                    .collect();
                text_result(
                    &json!({
                        "commands": cmds,
                        "services": self.catalog.status()
                    }),
                    false,
                )
            }
            "izumi_repos" => {
                let statuses = repos::status_all(&self.reg, false);
                text_result(&json!(statuses), false)
            }
            _ => text_str(&format!("Không có công cụ {name}."), true),
        }
    }

    /// Invokes a hub, catalog, or child MCP tool by its public name.
    pub async fn call_tool(&mut self, name: &str, args: Map<String, Value>) -> Value {
        if Self::is_hub_tool(name) {
            return self.call_hub_tool(name, &args).await;
        }

        self.ensure_loaded().await;

        if let Some(cmd_name) = self.cmd_routes.get(name).cloned() {
            return match self.catalog.call_cli(&cmd_name, &args) {
                Ok(val) => text_result(&val, false),
                Err(err) => text_str(&err.to_string(), true),
            };
        }

        let Some((svc_name, orig)) = self.routes.get(name).cloned() else {
            if let Some((svc_prefix, orig_short)) = name.split_once(MCP_NAME_SEP) {
                if let Ok(svc) = self.reg.get(svc_prefix) {
                    let prefixed = format!("{svc_prefix}_{orig_short}");
                    if !orig_short.is_empty()
                        && (self.reg.mcp_denied(svc, orig_short)
                            || self.reg.mcp_denied(svc, &prefixed))
                    {
                        return text_str(
                            &format!(
                                "Công cụ {name} bị chặn ở gateway (cần người thực hiện, ví dụ đăng video)."
                            ),
                            true,
                        );
                    }
                    let in_profile = self.profile.services.iter().any(|s| s == &svc.name);
                    if !in_profile && (svc.mcp.is_some() || svc.commands.is_some()) {
                        return text_str(
                            &format!(
                                "Công cụ {name} không có trong hồ sơ MCP '{}'. Dùng hồ sơ khác (izumi mcp --profile full).",
                                self.profile.name
                            ),
                            true,
                        );
                    }
                }
            }
            return text_str(
                &format!("Không có công cụ {name}. Gọi tools/list để xem danh sách."),
                true,
            );
        };

        let Some(svc) = self.reg.get(&svc_name).ok().cloned() else {
            return text_str(&format!("Không có dịch vụ {svc_name}."), true);
        };

        if self.autostart && svc.kind == ServiceKind::Daemon {
            let h = health::check(&svc, Duration::from_millis(1500)).await;
            if !h.up {
                match self.sup.start(&[svc_name.as_str()], true, true).await {
                    Ok(results) => {
                        if let Some(bad) = results.iter().find(|r| !r.ok && r.name == svc_name) {
                            return text_str(
                                &format!(
                                    "{} chưa chạy và không bật được: {}",
                                    svc.title, bad.detail
                                ),
                                true,
                            );
                        }
                    }
                    Err(err) => {
                        return text_str(
                            &format!("{} chưa chạy và không bật được: {err}", svc.title),
                            true,
                        );
                    }
                }
            }
        }

        let needs_restart = self
            .children
            .get_mut(&svc_name)
            .is_none_or(|c| !c.is_alive());
        if needs_restart {
            self.start_child(&svc).await;
            if let Some(err) = self
                .children
                .get(&svc_name)
                .and_then(|c| c.error.as_deref())
            {
                return text_str(&format!("MCP server {svc_name} lỗi: {err}"), true);
            }
        }

        let Some(child) = self.children.get_mut(&svc_name) else {
            return text_str(&format!("MCP server {svc_name} không sẵn sàng"), true);
        };
        let call_params = json!({
            "name": orig,
            "arguments": Value::Object(args)
        });
        match child
            .request("tools/call", call_params, Some(Duration::from_secs(600)))
            .await
        {
            Ok(res) if res.is_object() => res,
            Ok(other) => text_result(&other, false),
            Err(err) => text_str(&err.to_string(), true),
        }
    }

    /// Handles a single JSON-RPC 2.0 message, returning `None` for notifications.
    pub async fn handle(&mut self, msg: &Value) -> Option<Value> {
        let rid = msg.get("id")?;
        if rid.is_null() {
            return None;
        }
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg
            .get("params")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();

        let result = match method {
            "initialize" => {
                let want = params.get("protocolVersion").and_then(Value::as_str);
                let proto = want
                    .filter(|w| SUPPORTED_VERSIONS.contains(w))
                    .unwrap_or(SUPPORTED_VERSIONS[0]);
                json!({
                    "protocolVersion": proto,
                    "capabilities": { "tools": { "listChanged": false } },
                    "serverInfo": { "name": "izumi", "version": GATEWAY_VERSION },
                    "instructions": concat!(
                        "Izumi là hub của hệ sinh thái OpenCut IMEJI. ",
                        "Gọi izumi_status trước để biết dịch vụ nào đang chạy. ",
                        "Không có công cụ đăng video: việc đăng do người duyệt."
                    )
                })
            }
            "ping" => json!({}),
            "tools/list" => json!({ "tools": self.list_tools().await }),
            "tools/call" => {
                let tool_name = params.get("name").and_then(Value::as_str).unwrap_or("");
                let tool_args = params
                    .get("arguments")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                self.call_tool(tool_name, tool_args).await
            }
            "resources/list" => json!({ "resources": [] }),
            "resources/templates/list" => json!({ "resourceTemplates": [] }),
            "prompts/list" => json!({ "prompts": [] }),
            _ => {
                return Some(json!({
                    "jsonrpc": "2.0",
                    "id": rid,
                    "error": {
                        "code": -32601,
                        "message": format!("không hỗ trợ {method}")
                    }
                }));
            }
        };

        Some(json!({
            "jsonrpc": "2.0",
            "id": rid,
            "result": result
        }))
    }

    /// Closes all spawned child MCP servers cleanly.
    pub async fn close(&mut self) {
        let keys: Vec<String> = self.children.keys().cloned().collect();
        for key in keys {
            if let Some(mut child) = self.children.remove(&key) {
                child.close().await;
            }
        }
    }
}

/// Runs the newline-delimited JSON-RPC 2.0 MCP stdio loop over `reader` and `writer`.
///
/// # Errors
///
/// Returns [`RegistryError::UnknownMcpProfile`] if `profile` is unknown.
pub async fn serve_stdio<R, W>(
    reg: Registry,
    mut reader: R,
    mut writer: W,
    profile: Option<&str>,
) -> Result<(), RegistryError>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
{
    let mut gw = Gateway::new(reg, profile)?;
    let mut line = String::new();
    loop {
        line.clear();
        let n = match reader.read_line(&mut line).await {
            Ok(n) => n,
            Err(_) => break,
        };
        if n == 0 {
            break;
        }
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let msg: Value = match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(_) => {
                let err_reply = json!({
                    "jsonrpc": "2.0",
                    "id": Value::Null,
                    "error": { "code": -32700, "message": "JSON lỗi" }
                });
                let _ = write_line(&mut writer, &err_reply).await;
                continue;
            }
        };
        if !msg.is_object() {
            continue;
        }
        if let Some(reply) = gw.handle(&msg).await {
            let _ = write_line(&mut writer, &reply).await;
        }
    }
    gw.close().await;
    Ok(())
}

async fn write_line<W: AsyncWrite + Unpin>(writer: &mut W, msg: &Value) -> std::io::Result<()> {
    let mut out = msg.to_string();
    out.push('\n');
    writer.write_all(out.as_bytes()).await?;
    writer.flush().await
}

fn text_str(text: &str, is_error: bool) -> Value {
    json!({
        "content": [{ "type": "text", "text": text }],
        "isError": is_error
    })
}

fn text_result(data: &Value, is_error: bool) -> Value {
    let text = match data {
        Value::String(s) => s.to_string(),
        other => serde_json::to_string_pretty(other).unwrap_or_else(|_| other.to_string()),
    };
    text_str(&text, is_error)
}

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
