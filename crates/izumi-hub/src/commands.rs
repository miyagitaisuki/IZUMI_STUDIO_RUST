//! Command catalog (P4): OpenAPI 3.x and CLI manifest (`izumi.commands.json`) command discovery,
//! schema validation, caching (`<state_dir>/commands.json`), deny-list enforcement, and CLI
//! invocation (ported from `hub/izumi/commands.py`, Chặng 6.3b).

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use thiserror::Error;

use crate::registry::{Registry, RegistryError, Service};

/// Cache schema version stored in `<state_dir>/commands.json`.
pub const CACHE_VERSION: u32 = 1;

const HTTP_METHODS: &[&str] = &["get", "post", "put", "patch", "delete"];

/// Errors returned by [`Catalog`] and command invocation helpers.
#[derive(Debug, Error)]
pub enum CommandError {
    /// Registry lookup error.
    #[error(transparent)]
    Registry(#[from] RegistryError),

    /// Command is blocked by global or per-service `mcp.deny` rules.
    #[error("lệnh '{name}' bị chặn bởi cấu hình deny")]
    Denied {
        /// Full command name (`service.short`).
        name: String,
    },

    /// Command name was not found in the catalog.
    #[error("không có lệnh '{name}' trong danh mục")]
    NotFound {
        /// Full command name.
        name: String,
    },

    /// Missing one or more required parameters.
    #[error("{name}: thiếu tham số bắt buộc: {missing}")]
    MissingRequired {
        /// Full command name.
        name: String,
        /// Comma-separated missing parameter names.
        missing: String,
    },

    /// Unexpected parameters not declared in the command's input schema.
    #[error("{name}: tham số không có trong schema: {extra}")]
    UnknownParams {
        /// Full command name.
        name: String,
        /// Comma-separated unexpected parameter names.
        extra: String,
    },

    /// Command's owning repository is not configured or missing on disk.
    #[error("{name}: không tìm thấy repo của {service}")]
    MissingRepo {
        /// Full command name.
        name: String,
        /// Service name.
        service: String,
    },

    /// CLI process exited with a non-zero exit code.
    #[error("{name}: exit {code}\n{detail}")]
    CliFailed {
        /// Full command name.
        name: String,
        /// Non-zero exit code.
        code: i32,
        /// Combined stdout/stderr tail.
        detail: String,
    },

    /// Spawning or I/O failure.
    #[error("{name}: {detail}")]
    Io {
        /// Full command name or context label.
        name: String,
        /// Error detail.
        detail: String,
    },
}

/// Single command entry in the unified catalog (`<service>.<short>`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandSpec {
    /// Full qualified name (`<service>.<short>`).
    pub name: String,
    /// Owning service name.
    pub service: String,
    /// Human-readable description.
    pub description: String,
    /// JSON Schema describing accepted arguments.
    pub input_schema: Value,
    /// Origin source (`"openapi"`, `"cli"`, or `"mcp"`).
    pub source: String,
    /// Source-specific execution metadata (`method`/`path`/`body` or `cwd`/`argv`/`path_params`).
    #[serde(default)]
    pub target: Value,
    /// Whether the command is read-only.
    #[serde(default)]
    pub readonly: bool,
    /// Whether the command is destructive (e.g. `DELETE`).
    #[serde(default)]
    pub destructive: bool,
    /// Whether the description was written by a human (not auto-generated from the function name).
    #[serde(default = "default_true")]
    pub documented: bool,
}

impl CommandSpec {
    /// Returns the short name after `<service>.`.
    #[must_use]
    pub fn short(&self) -> &str {
        self.name
            .split_once('.')
            .map(|(_, s)| s)
            .unwrap_or(&self.name)
    }

    /// Returns the MCP tool identifier (`service.name` -> `service__name`).
    #[must_use]
    pub fn tool_name(&self) -> String {
        self.name.replace('.', "__")
    }
}

/// Per-service catalog loading status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceCatalogStatus {
    /// Source label (`"openapi"`, `"cli"`, `"mcp"`, or combined).
    pub source: String,
    /// Loading state (`"live"`, `"cached"`, or `"missing"`).
    pub state: String,
    /// Number of commands loaded for this service.
    pub count: usize,
    /// Optional error message if refresh failed.
    #[serde(default)]
    pub error: String,
}

/// Extracts [`CommandSpec`] entries from an OpenAPI 3.x JSON document (`hub/izumi/commands.py:from_openapi`).
#[must_use]
pub fn from_openapi(svc: &Service, doc: &Value, cfg: &Value) -> Vec<CommandSpec> {
    let empty_map = Map::new();
    let comps = doc
        .get("components")
        .and_then(|c| c.get("schemas"))
        .and_then(Value::as_object)
        .unwrap_or(&empty_map);
    let strip = string_list(cfg.get("strip"));
    let exclude = string_list(cfg.get("exclude"));

    let mut out = Vec::new();
    let mut used: HashSet<String> = HashSet::new();

    let Some(paths) = doc.get("paths").and_then(Value::as_object) else {
        return out;
    };

    for (path, ops_val) in paths {
        let Some(ops) = ops_val.as_object() else {
            continue;
        };
        let common_params = ops
            .get("parameters")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);

        for &method in HTTP_METHODS {
            let Some(op) = ops.get(method).and_then(Value::as_object) else {
                continue;
            };

            let op_id = op.get("operationId").and_then(Value::as_str).unwrap_or("");
            let raw_func = func_name_from_op_id(op_id, path, method);
            let mut func = op
                .get("x-izumi-name")
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(ToString::to_string)
                .unwrap_or_else(|| {
                    if raw_func.is_empty() {
                        sanitize_ident(&format!("{method}{path}"))
                    } else {
                        // CLONE_REASON: start mutable func name from extracted FastAPI op_id
                        raw_func.clone()
                    }
                });

            for pre in &strip {
                if let Some(rest) = func.strip_prefix(pre.as_str()) {
                    if !rest.is_empty() {
                        func = rest.to_string();
                        break;
                    }
                }
            }
            func = func.to_lowercase();

            if exclude.iter().any(|pat| glob_match(&func, pat)) {
                continue;
            }

            let mut name = format!("{}.{func}", svc.name);
            if !used.insert(
                // CLONE_REASON: track used full command names to detect collisions
                name.clone(),
            ) {
                name = format!("{name}_{method}");
                // CLONE_REASON: track disambiguated full command name
                used.insert(name.clone());
            }

            let mut props = Map::new();
            let mut required: Vec<String> = Vec::new();
            let mut path_params: Vec<String> = Vec::new();
            let mut query_params: Vec<String> = Vec::new();

            let op_params = op
                .get("parameters")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or(&[]);

            for prm_raw in common_params.iter().chain(op_params.iter()) {
                let prm = resolve_refs(prm_raw, comps, &[]);
                let loc = prm.get("in").and_then(Value::as_str).unwrap_or("");
                let pname = prm.get("name").and_then(Value::as_str).unwrap_or("");
                if (loc != "path" && loc != "query") || pname.is_empty() {
                    continue;
                }
                let mut sch = prm
                    .get("schema")
                    .and_then(Value::as_object)
                    .cloned()
                    .unwrap_or_default();
                if let Some(desc) = prm.get("description").and_then(Value::as_str) {
                    if !desc.is_empty() && !sch.contains_key("description") {
                        sch.insert("description".to_string(), Value::String(desc.to_string()));
                    }
                }
                props.insert(pname.to_string(), Value::Object(sch));
                if loc == "path" {
                    path_params.push(pname.to_string());
                } else {
                    query_params.push(pname.to_string());
                }
                let is_req = prm
                    .get("required")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                if (is_req || loc == "path") && !required.iter().any(|r| r == pname) {
                    required.push(pname.to_string());
                }
            }

            let mut body_mode: Option<&str> = None;
            let mut body_keys: Vec<String> = Vec::new();
            let content = op
                .get("requestBody")
                .and_then(|rb| rb.get("content"))
                .and_then(Value::as_object);

            if let Some(content_map) = content {
                if let Some(json_media) = content_map.get("application/json") {
                    let raw_schema = json_media.get("schema").unwrap_or(&Value::Null);
                    let resolved = resolve_refs(raw_schema, comps, &[]);
                    let bprops = resolved.get("properties").and_then(Value::as_object);
                    let overlap = bprops.is_some_and(|bp| bp.keys().any(|k| props.contains_key(k)));
                    if let (Some(bp), false) = (bprops, overlap) {
                        body_mode = Some("flatten");
                        for (k, v) in bp {
                            // CLONE_REASON: record flattened body property key
                            body_keys.push(k.clone());
                            // CLONE_REASON: insert flattened body property schema
                            props.insert(k.clone(), v.clone());
                        }
                        if let Some(breq) = resolved.get("required").and_then(Value::as_array) {
                            for r in breq.iter().filter_map(Value::as_str) {
                                if !required.iter().any(|existing| existing == r) {
                                    required.push(r.to_string());
                                }
                            }
                        }
                    } else {
                        body_mode = Some("field");
                        props.insert("body".to_string(), resolved);
                        let rb_req = op
                            .get("requestBody")
                            .and_then(|rb| rb.get("required"))
                            .and_then(Value::as_bool)
                            .unwrap_or(false);
                        if rb_req && !required.iter().any(|r| r == "body") {
                            required.push("body".to_string());
                        }
                    }
                } else if !content_map.is_empty() {
                    // Multipart/binary request bodies are skipped (not callable as JSON).
                    continue;
                }
            }

            let summary = op
                .get("summary")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let desc = op
                .get("description")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim();
            let documented = !desc.is_empty()
                || (!summary.is_empty()
                    && !summary.eq_ignore_ascii_case(&auto_title(&func))
                    && !summary.eq_ignore_ascii_case(&auto_title(&raw_func)));

            let description = if !summary.is_empty() {
                summary.to_string()
            } else if !desc.is_empty() {
                desc.lines().next().unwrap_or("").to_string()
            } else {
                auto_title(&func)
            };

            let mut schema = json!({
                "type": "object",
                "properties": props,
            });
            if !required.is_empty() {
                if let Some(obj) = schema.as_object_mut() {
                    obj.insert("required".to_string(), json!(required));
                }
            }

            let target = json!({
                "method": method.to_uppercase(),
                "path": path,
                "path_params": path_params,
                "query_params": query_params,
                "body": body_mode,
                "body_keys": body_keys,
            });

            out.push(CommandSpec {
                name,
                // CLONE_REASON: store owning service name in CommandSpec
                service: svc.name.clone(),
                description,
                input_schema: schema,
                source: "openapi".to_string(),
                target,
                readonly: method == "get",
                destructive: method == "delete",
                documented,
            });
        }
    }

    out
}

/// Extracts [`CommandSpec`] entries from a CLI manifest (`izumi.commands.json`).
#[must_use]
pub fn from_cli_manifest(svc: &Service, doc: &Value, cfg: &Value) -> Vec<CommandSpec> {
    let exclude = string_list(cfg.get("exclude"));
    let mut out = Vec::new();
    let Some(items) = doc.get("commands").and_then(Value::as_array) else {
        return out;
    };

    for item in items {
        let short = item
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_lowercase();
        if short.is_empty() || exclude.iter().any(|p| glob_match(&short, p)) {
            continue;
        }
        let params = item
            .get("params")
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default();
        let path_params: Vec<String> = params
            .iter()
            .filter(|(_, v)| is_path_schema(v))
            // CLONE_REASON: record path-typed parameter keys in CLI target
            .map(|(k, _)| k.clone())
            .collect();

        let mut schema = json!({
            "type": "object",
            "properties": params,
        });
        if let Some(req) = item.get("required").and_then(Value::as_array) {
            if !req.is_empty() {
                if let Some(obj) = schema.as_object_mut() {
                    // CLONE_REASON: copy required parameter list into input_schema
                    obj.insert("required".to_string(), Value::Array(req.clone()));
                }
            }
        }

        let desc = item
            .get("description")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim();
        let documented = !desc.is_empty();
        let description = if documented {
            desc.to_string()
        } else {
            auto_title(&short)
        };

        let argv = item
            .get("argv")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let cwd = item.get("cwd").and_then(Value::as_str).unwrap_or(".");
        let timeout = item.get("timeout").and_then(Value::as_f64);

        out.push(CommandSpec {
            name: format!("{}.{short}", svc.name),
            // CLONE_REASON: store owning service name in CommandSpec
            service: svc.name.clone(),
            description,
            input_schema: schema,
            source: "cli".to_string(),
            target: json!({
                "cwd": cwd,
                "argv": argv,
                "path_params": path_params,
                "timeout": timeout,
            }),
            readonly: item
                .get("readonly")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            destructive: item
                .get("destructive")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            documented,
        });
    }

    out
}

/// Builds a CLI argv list from `cmd`'s `target.argv` template and argument map.
#[must_use]
pub fn cli_argv(cmd: &CommandSpec, args: &Map<String, Value>) -> Vec<String> {
    let mut argv = Vec::new();
    let Some(tokens) = cmd.target.get("argv").and_then(Value::as_array) else {
        return argv;
    };

    for tok in tokens {
        if let Some(s) = tok.as_str() {
            argv.push(s.to_string());
            continue;
        }
        let Some(obj) = tok.as_object() else {
            continue;
        };
        if let Some(pos_key) = obj.get("pos").and_then(Value::as_str) {
            if let Some(val) = args.get(pos_key) {
                argv.push(arg_to_string(val));
            }
            continue;
        }
        let Some(param_key) = obj.get("param").and_then(Value::as_str) else {
            continue;
        };
        let Some(val) = args.get(param_key) else {
            continue;
        };
        if val.is_null() || val.as_bool() == Some(false) {
            continue;
        }
        if let Some(flag) = obj.get("flag").and_then(Value::as_str) {
            argv.push(flag.to_string());
        } else if let Some(opt) = obj.get("opt").and_then(Value::as_str) {
            argv.push(opt.to_string());
            argv.push(arg_to_string(val));
        } else if let Some(rep) = obj.get("repeat").and_then(Value::as_str) {
            match val {
                Value::Array(items) => {
                    for item in items {
                        argv.push(rep.to_string());
                        argv.push(arg_to_string(item));
                    }
                }
                other => {
                    argv.push(rep.to_string());
                    argv.push(arg_to_string(other));
                }
            }
        }
    }

    argv
}

/// In-memory and disk-cached command catalog backed by a [`Registry`].
pub struct Catalog {
    reg: Registry,
    cache_path: PathBuf,
    commands: BTreeMap<String, CommandSpec>,
    status: BTreeMap<String, ServiceCatalogStatus>,
}

impl Catalog {
    /// Creates an empty [`Catalog`] for `reg` (`cache_path = <state_dir>/commands.json`).
    #[must_use]
    pub fn new(reg: Registry) -> Self {
        let cache_path = reg.state_dir().join("commands.json");
        Self {
            reg,
            cache_path,
            commands: BTreeMap::new(),
            status: BTreeMap::new(),
        }
    }

    /// Returns the path to the persisted cache file `<state_dir>/commands.json`.
    #[must_use]
    pub fn cache_path(&self) -> &Path {
        &self.cache_path
    }

    /// Returns the per-service loading status map.
    #[must_use]
    pub fn status(&self) -> &BTreeMap<String, ServiceCatalogStatus> {
        &self.status
    }

    /// Lists loaded commands (optionally filtered to a single `service`).
    #[must_use]
    pub fn list(&self, service: Option<&str>) -> Vec<&CommandSpec> {
        self.commands
            .values()
            .filter(|c| service.is_none_or(|s| c.service == s))
            .collect()
    }

    /// Loads CLI manifests for all enabled services that declare `commands.cli`.
    pub fn load_cli_manifests(&mut self) {
        let services: Vec<Service> = self
            .reg
            .enabled()
            .into_iter()
            // CLONE_REASON: own Service specs while mutating self.commands and self.status
            .cloned()
            .collect();

        for svc in services {
            let Some(cfg) = svc.commands.as_ref() else {
                continue;
            };
            let Some(rel_cli) = cfg.get("cli").and_then(Value::as_str) else {
                continue;
            };
            let Some(base) = self.reg.repo_path(&svc) else {
                continue;
            };
            let manifest_path = base.join(rel_cli);
            let Ok(text) = fs::read_to_string(&manifest_path) else {
                self.status.insert(
                    // CLONE_REASON: store service status under owned service name
                    svc.name.clone(),
                    ServiceCatalogStatus {
                        source: "cli".to_string(),
                        state: "missing".to_string(),
                        count: 0,
                        error: format!("không đọc được {}", manifest_path.display()),
                    },
                );
                continue;
            };
            let Ok(doc) = serde_json::from_str::<Value>(&text) else {
                self.status.insert(
                    // CLONE_REASON: store service status under owned service name
                    svc.name.clone(),
                    ServiceCatalogStatus {
                        source: "cli".to_string(),
                        state: "missing".to_string(),
                        count: 0,
                        error: format!("JSON lỗi ở {}", manifest_path.display()),
                    },
                );
                continue;
            };
            let cmds = from_cli_manifest(&svc, &doc, cfg);
            let count = self.register_filtered(&svc, cmds);
            self.status.insert(
                // CLONE_REASON: store service status under owned service name
                svc.name.clone(),
                ServiceCatalogStatus {
                    source: "cli".to_string(),
                    state: "live".to_string(),
                    count,
                    error: String::new(),
                },
            );
        }
    }

    /// Registers OpenAPI commands for `service_name` from a parsed OpenAPI document, applying
    /// `mcp.deny` filtering.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::Registry`] if `service_name` is unknown.
    pub fn register_openapi_doc(
        &mut self,
        service_name: &str,
        doc: &Value,
    ) -> Result<usize, CommandError> {
        // CLONE_REASON: own Service spec while mutating self.commands
        let svc = self.reg.get(service_name)?.clone();
        let cfg = svc.commands.as_ref().cloned().unwrap_or_else(|| json!({}));
        let cmds = from_openapi(&svc, doc, &cfg);
        let count = self.register_filtered(&svc, cmds);
        self.status.insert(
            svc.name,
            ServiceCatalogStatus {
                source: "openapi".to_string(),
                state: "live".to_string(),
                count,
                error: String::new(),
            },
        );
        Ok(count)
    }

    /// Saves the current catalog snapshot to `<state_dir>/commands.json`.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::Io`] if writing the cache file fails.
    pub fn save_cache(&self) -> Result<(), CommandError> {
        if let Some(parent) = self.cache_path.parent() {
            fs::create_dir_all(parent).map_err(|err| CommandError::Io {
                name: "cache".to_string(),
                detail: err.to_string(),
            })?;
        }
        let payload = json!({
            "version": CACHE_VERSION,
            "commands": self.commands,
            "status": self.status,
        });
        let text = serde_json::to_string_pretty(&payload).map_err(|err| CommandError::Io {
            name: "cache".to_string(),
            detail: err.to_string(),
        })?;
        fs::write(&self.cache_path, text).map_err(|err| CommandError::Io {
            name: "cache".to_string(),
            detail: err.to_string(),
        })
    }

    /// Loads cached commands from `<state_dir>/commands.json` (marking loaded services `"cached"`).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::Io`] if the cache exists but cannot be parsed.
    pub fn load_cache(&mut self) -> Result<usize, CommandError> {
        if !self.cache_path.is_file() {
            return Ok(0);
        }
        let text = fs::read_to_string(&self.cache_path).map_err(|err| CommandError::Io {
            name: "cache".to_string(),
            detail: err.to_string(),
        })?;
        let doc: Value = serde_json::from_str(&text).map_err(|err| CommandError::Io {
            name: "cache".to_string(),
            detail: err.to_string(),
        })?;
        let Some(cmds_obj) = doc.get("commands").and_then(Value::as_object) else {
            return Ok(0);
        };
        let mut loaded = 0usize;
        for (name, val) in cmds_obj {
            // CLONE_REASON: deserialize CommandSpec from cached JSON object
            let owned_val = val.clone();
            if let Ok(spec) = serde_json::from_value::<CommandSpec>(owned_val) {
                if let Ok(svc) = self.reg.get(&spec.service) {
                    if !self.reg.mcp_denied(svc, spec.short()) {
                        // CLONE_REASON: insert cached command key into catalog map
                        self.commands.insert(name.clone(), spec);
                        loaded += 1;
                    }
                }
            }
        }
        if let Some(st_obj) = doc.get("status").and_then(Value::as_object) {
            for (svc_name, val) in st_obj {
                // CLONE_REASON: deserialize ServiceCatalogStatus from cached JSON object
                let owned_val = val.clone();
                if let Ok(mut st) = serde_json::from_value::<ServiceCatalogStatus>(owned_val) {
                    st.state = "cached".to_string();
                    // CLONE_REASON: store cached service status under owned name
                    self.status.insert(svc_name.clone(), st);
                }
            }
        }
        Ok(loaded)
    }

    /// Looks up command `name`, rejecting denied commands with [`CommandError::Denied`].
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::Denied`] if `name` matches `mcp.deny`, or
    /// [`CommandError::NotFound`] if the command is not in the catalog.
    pub fn get(&self, name: &str) -> Result<&CommandSpec, CommandError> {
        if let Some((svc_name, short)) = name.split_once('.') {
            if let Ok(svc) = self.reg.get(svc_name) {
                if self.reg.mcp_denied(svc, short) {
                    return Err(CommandError::Denied {
                        name: name.to_string(),
                    });
                }
            }
        }
        self.commands
            .get(name)
            .ok_or_else(|| CommandError::NotFound {
                name: name.to_string(),
            })
    }

    /// Validates `args` against `cmd.input_schema` (required keys and unknown keys).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::MissingRequired`] or [`CommandError::UnknownParams`].
    pub fn validate_args(
        &self,
        cmd: &CommandSpec,
        args: &Map<String, Value>,
    ) -> Result<(), CommandError> {
        if let Some(req) = cmd.input_schema.get("required").and_then(Value::as_array) {
            let missing: Vec<&str> = req
                .iter()
                .filter_map(Value::as_str)
                .filter(|k| !args.contains_key(*k))
                .collect();
            if !missing.is_empty() {
                return Err(CommandError::MissingRequired {
                    // CLONE_REASON: attach command name to error
                    name: cmd.name.clone(),
                    missing: missing.join(", "),
                });
            }
        }
        let props: BTreeSet<&str> = cmd
            .input_schema
            .get("properties")
            .and_then(Value::as_object)
            .map(|m| m.keys().map(String::as_str).collect())
            .unwrap_or_default();
        let extra: Vec<&str> = args
            .keys()
            .map(String::as_str)
            .filter(|k| !props.contains(k))
            .collect();
        if !extra.is_empty() {
            return Err(CommandError::UnknownParams {
                // CLONE_REASON: attach command name to error
                name: cmd.name.clone(),
                extra: extra.join(", "),
            });
        }
        Ok(())
    }

    /// Executes a `source == "cli"` command with argument validation, relative-path resolution,
    /// and JSON stdout parsing (matching `hub/izumi/commands.py:_call_cli`).
    ///
    /// # Errors
    ///
    /// Returns [`CommandError`] on unknown/denied command, invalid args, missing repo, spawn
    /// failure, or non-zero exit code.
    pub fn call_cli(&self, name: &str, args: &Map<String, Value>) -> Result<Value, CommandError> {
        let cmd = self.get(name)?;
        self.validate_args(cmd, args)?;
        let svc = self.reg.get(&cmd.service)?;
        let base = self
            .reg
            .repo_path(svc)
            .ok_or_else(|| CommandError::MissingRepo {
                // CLONE_REASON: attach command name to error
                name: cmd.name.clone(),
                // CLONE_REASON: attach service name to error
                service: svc.name.clone(),
            })?;

        // CLONE_REASON: resolve relative path parameters without mutating caller's args map
        let mut resolved_args = args.clone();
        if let Some(path_params) = cmd.target.get("path_params").and_then(Value::as_array) {
            for k in path_params.iter().filter_map(Value::as_str) {
                if let Some(val) = resolved_args.get(k) {
                    let fixed = match val {
                        Value::Array(items) => Value::Array(
                            items
                                .iter()
                                .map(|v| Value::String(resolve_repo_path(base, &arg_to_string(v))))
                                .collect(),
                        ),
                        other => Value::String(resolve_repo_path(base, &arg_to_string(other))),
                    };
                    resolved_args.insert(k.to_string(), fixed);
                }
            }
        }

        let raw_argv = cli_argv(cmd, &resolved_args);
        let argv = self.reg.expand(svc, &raw_argv);
        let Some((program, rest_args)) = argv.split_first() else {
            return Err(CommandError::Io {
                // CLONE_REASON: attach command name to error
                name: cmd.name.clone(),
                detail: "argv rỗng".to_string(),
            });
        };

        let env_map = self.reg.env_for(svc, None);
        let cwd_rel = cmd.target.get("cwd").and_then(Value::as_str).unwrap_or(".");
        let cwd = base.join(cwd_rel);

        let resolved_bin = if program == "izumi" {
            crate::server::resolve_izumi_bin()
        } else {
            // CLONE_REASON: owned executable name when not resolving `izumi`
            program.clone()
        };
        let mut proc_cmd = ProcessCommand::new(resolved_bin);
        proc_cmd
            .args(rest_args)
            .current_dir(&cwd)
            .env_clear()
            .envs(&env_map);

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            proc_cmd.creation_flags(CREATE_NO_WINDOW);
        }

        let t0 = Instant::now();
        let output = proc_cmd.output().map_err(|err| CommandError::Io {
            // CLONE_REASON: attach command name to spawn error
            name: cmd.name.clone(),
            detail: format!("không chạy được {program}: {err}"),
        })?;

        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let code = output.status.code().unwrap_or(1);

        if code != 0 {
            let mut parts = Vec::new();
            if !stdout.is_empty() {
                parts.push(tail_chars(&stdout, 6000));
            }
            if !stderr.is_empty() {
                parts.push(tail_chars(&stderr, 3000));
            }
            return Err(CommandError::CliFailed {
                // CLONE_REASON: attach command name to CLI error
                name: cmd.name.clone(),
                code,
                detail: parts.join("\n"),
            });
        }

        if stdout.starts_with('{') || stdout.starts_with('[') {
            if let Ok(parsed) = serde_json::from_str::<Value>(&stdout) {
                return Ok(parsed);
            }
        }

        let seconds = (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        let mut out = json!({
            "ok": true,
            "seconds": seconds,
            "output": tail_chars(&stdout, 12_000),
        });
        if let Some(last_line) = stdout.lines().last() {
            if last_line.starts_with('{') || last_line.starts_with('[') {
                if let Ok(parsed) = serde_json::from_str::<Value>(last_line) {
                    if let Some(obj) = out.as_object_mut() {
                        obj.insert("result".to_string(), parsed);
                    }
                }
            }
        }
        if !stderr.is_empty() {
            if let Some(obj) = out.as_object_mut() {
                obj.insert(
                    "stderr".to_string(),
                    Value::String(tail_chars(&stderr, 3000)),
                );
            }
        }
        Ok(out)
    }

    fn register_filtered(&mut self, svc: &Service, cmds: Vec<CommandSpec>) -> usize {
        let mut count = 0usize;
        for cmd in cmds {
            if self.reg.mcp_denied(svc, cmd.short()) {
                continue;
            }
            // CLONE_REASON: insert command key into BTreeMap
            self.commands.insert(cmd.name.clone(), cmd);
            count += 1;
        }
        count
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

const fn default_true() -> bool {
    true
}

fn string_list(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(ToString::to_string))
                .collect()
        })
        .unwrap_or_default()
}

fn func_name_from_op_id(op_id: &str, path: &str, method: &str) -> String {
    let clean_path: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let suffix = format!("{clean_path}_{method}");
    if let Some(prefix) = op_id.strip_suffix(&suffix) {
        if !prefix.is_empty() {
            return prefix.to_string();
        }
    }
    op_id.to_string()
}

fn sanitize_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut prev_us = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
            prev_us = false;
        } else if !prev_us {
            out.push('_');
            prev_us = true;
        }
    }
    out.trim_matches('_').to_string()
}

fn auto_title(func: &str) -> String {
    func.replace('_', " ")
        .split_whitespace()
        .map(|w| {
            let mut chars = w.chars();
            match chars.next() {
                None => String::new(),
                Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn resolve_refs(schema: &Value, comps: &Map<String, Value>, seen: &[&str]) -> Value {
    match schema {
        Value::Array(arr) => {
            Value::Array(arr.iter().map(|v| resolve_refs(v, comps, seen)).collect())
        }
        Value::Object(obj) => {
            if let Some(ref_str) = obj.get("$ref").and_then(Value::as_str) {
                if let Some(key) = ref_str.strip_prefix("#/components/schemas/") {
                    if seen.contains(&key) {
                        return json!({ "type": "object" });
                    }
                    let Some(target) = comps.get(key) else {
                        return json!({ "type": "object" });
                    };
                    let mut next_seen = seen.to_vec();
                    next_seen.push(key);
                    let mut resolved = resolve_refs(target, comps, &next_seen);
                    if let Some(res_obj) = resolved.as_object_mut() {
                        for (k, v) in obj {
                            if k != "$ref" {
                                // CLONE_REASON: merge sibling schema fields alongside resolved $ref
                                let key = k.clone();
                                res_obj.insert(key, resolve_refs(v, comps, &next_seen));
                            }
                        }
                    }
                    return resolved;
                }
            }
            let mut out = Map::with_capacity(obj.len());
            for (k, v) in obj {
                // CLONE_REASON: insert owned schema key into resolved JSON object
                out.insert(k.clone(), resolve_refs(v, comps, seen));
            }
            Value::Object(out)
        }
        // CLONE_REASON: return primitive JSON value as-is
        other => other.clone(),
    }
}

fn is_path_schema(schema: &Value) -> bool {
    schema.get("format").and_then(Value::as_str) == Some("path")
        || schema
            .get("items")
            .and_then(|it| it.get("format"))
            .and_then(Value::as_str)
            == Some("path")
}

fn arg_to_string(val: &Value) -> String {
    match val {
        Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
        Value::String(s) => {
            // CLONE_REASON: return owned string argument token
            s.clone()
        }
        Value::Object(_) | Value::Array(_) => serde_json::to_string(val).unwrap_or_default(),
        other => other.to_string(),
    }
}

fn normalize_components(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn resolve_repo_path(base: &Path, raw: &str) -> String {
    let p = Path::new(raw);
    let abs = if p.is_absolute() {
        p.canonicalize().unwrap_or_else(|_| normalize_components(p))
    } else {
        let joined = base.join(p);
        joined
            .canonicalize()
            .unwrap_or_else(|_| normalize_components(&joined))
    };
    let s = abs.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.into_owned()
    }
}

fn tail_chars(text: &str, max_chars: usize) -> String {
    let count = text.chars().count();
    if count <= max_chars {
        return text.to_string();
    }
    let tail: String = text.chars().skip(count - max_chars).collect();
    format!("...\n{tail}")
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
