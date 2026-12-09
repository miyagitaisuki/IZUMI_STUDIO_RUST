//! Integration tests porting all 10 cases from `hub/tests/test_registry.py` plus edge cases
//! for monorepo layout, service groups, `shared_env`, and MCP profiles (Chặng 6.2a).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use izumi_hub::registry::{
    mcp_public_name, Registry, RegistryError, ServiceKind, MONO_PATHS, STUDIO_REPO,
};
use serde_json::{json, Value};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

/// RAII temporary workspace directory cleaned up automatically on Drop (`test-fixture-raii`).
struct TempWorkspace {
    root: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("izumi_hub_reg_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp workspace");
        for name in ["OPENCUT", "imeji", "textts", "demix"] {
            fs::create_dir_all(root.join(name)).expect("create repo dir");
        }
        Self { root }
    }

    fn path(&self) -> &Path {
        &self.root
    }

    fn registry(&self, overrides: Value) -> Result<Registry, RegistryError> {
        let mut map = match overrides {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        map.insert(
            "workspace".to_string(),
            Value::String(self.root.to_string_lossy().into_owned()),
        );
        Registry::from_value(Value::Object(map), self.root.join("imeji_izumi"))
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

#[test]
fn repo_detection_is_case_insensitive() {
    let ws = TempWorkspace::new("case");
    let reg = ws.registry(json!({})).expect("valid registry");
    assert_eq!(
        reg.repo("opencut").and_then(|r| r.path.as_deref()),
        Some(ws.path().join("OPENCUT").as_path())
    );
    assert_eq!(reg.repo("line_cut").and_then(|r| r.path.as_deref()), None);
}

#[test]
fn repo_override_relative_to_workspace() {
    let ws = TempWorkspace::new("rel");
    fs::create_dir_all(ws.path().join("khac")).expect("create custom dir");
    let reg = ws
        .registry(json!({ "repos": { "line_cut": "khac" } }))
        .expect("valid registry");
    assert_eq!(
        reg.repo("line_cut").and_then(|r| r.path.as_deref()),
        Some(ws.path().join("khac").as_path())
    );
}

#[test]
fn start_order_puts_dependencies_first() {
    let ws = TempWorkspace::new("order");
    let reg = ws
        .registry(json!({
            "services": {
                "worker": {
                    "title": "Worker",
                    "kind": "daemon",
                    "repo": "opencut",
                    "command": ["echo", "ok"],
                    "depends_on": ["textts", "imeji_v2"]
                }
            }
        }))
        .expect("valid registry");
    let order: Vec<&str> = reg
        .start_order(&["worker"])
        .expect("start_order")
        .into_iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(order.last().copied(), Some("worker"));
    let aivis_idx = order
        .iter()
        .position(|&n| n == "aivis")
        .expect("aivis present");
    let textts_idx = order
        .iter()
        .position(|&n| n == "textts")
        .expect("textts present");
    assert!(aivis_idx < textts_idx);
    assert!(order.contains(&"textts"));
    assert!(order.contains(&"imeji_v2"));
}

#[test]
fn dependents_tracks_direct_and_transitive_edges() {
    let ws = TempWorkspace::new("deps");
    let reg = ws
        .registry(json!({
            "services": {
                "worker": {
                    "title": "Worker",
                    "kind": "daemon",
                    "repo": "opencut",
                    "command": ["echo", "ok"],
                    "depends_on": ["textts", "imeji_v2"]
                }
            }
        }))
        .expect("valid registry");

    let textts_deps: HashSet<String> = reg.dependents("textts").into_iter().collect();
    assert_eq!(textts_deps, HashSet::from(["worker".to_string()]));

    let aivis_deps: HashSet<String> = reg.dependents("aivis").into_iter().collect();
    assert_eq!(
        aivis_deps,
        HashSet::from(["textts".to_string(), "worker".to_string()])
    );
}

#[test]
fn service_override_is_deep_merged() {
    let ws = TempWorkspace::new("merge");
    let reg = ws
        .registry(json!({
            "services": {
                "textts": {
                    "port": 9000,
                    "mcp": { "deny": ["*delete*"] }
                }
            }
        }))
        .expect("valid registry");

    let svc = reg.get("textts").expect("textts service");
    assert_eq!(svc.url().as_deref(), Some("http://127.0.0.1:9000"));
    assert_eq!(
        svc.mcp.as_ref().map(|m| m.command.as_slice()),
        Some(&["{python}".to_string(), "ai_tools/mcp_server.py".to_string()][..])
    );
    assert!(reg.mcp_denied(svc, "textts_delete_output"));
    assert!(!reg.mcp_denied(svc, "textts_create_audio"));
}

#[test]
fn publish_denied_by_default() {
    let ws = TempWorkspace::new("deny");
    let reg = ws.registry(json!({})).expect("valid registry");
    let opencut = reg.get("opencut").expect("opencut service");
    assert!(reg.mcp_denied(opencut, "publish_youtube"));
    assert!(reg.mcp_denied(opencut, "Upload_Video"));
}

#[test]
fn placeholders_and_service_urls_in_env() {
    let ws = TempWorkspace::new("env");
    let reg = ws.registry(json!({})).expect("valid registry");

    let textts = reg.get("textts").expect("textts");
    let cmd = reg.command_for(textts);
    assert_eq!(
        &cmd[cmd.len() - 4..],
        &["--host", "127.0.0.1", "--port", "8000"]
    );

    let env = reg.env_for(reg.get("textts").expect("textts"), None);
    assert_eq!(
        env.get("TEXTTS_URL").map(String::as_str),
        Some("http://127.0.0.1:8000")
    );
    assert_eq!(
        env.get("QBANK_URL").map(String::as_str),
        Some("http://127.0.0.1:8765")
    );
    assert_eq!(
        env.get("IMEJI_URL").map(String::as_str),
        Some("http://127.0.0.1:8001")
    );
    assert_eq!(
        env.get("IZUMI_HUB_URL").map(String::as_str),
        Some("http://127.0.0.1:8700")
    );

    assert_eq!(reg.get("qbank").expect("qbank").kind, ServiceKind::External);

    let aivis = reg.get("aivis").expect("aivis");
    assert_eq!(aivis.kind, ServiceKind::Daemon);
    let aivis_cmd = reg.command_for(aivis);
    assert_eq!(
        &aivis_cmd[aivis_cmd.len() - 4..],
        &["--host", "127.0.0.1", "--port", "10101"]
    );

    let reg_custom = ws
        .registry(json!({ "aivis_bin": "/custom/aivis/run.exe" }))
        .expect("custom aivis_bin");
    assert_eq!(
        reg_custom.command_for(reg_custom.get("aivis").expect("aivis"))[0],
        "/custom/aivis/run.exe"
    );
}

#[test]
fn repo_venv_python_is_preferred() {
    let ws = TempWorkspace::new("venv");
    let venv_bin = ws.path().join("textts").join(".venv").join("bin");
    fs::create_dir_all(&venv_bin).expect("create venv bin");
    let py = venv_bin.join("python");
    fs::write(&py, "").expect("create dummy python");

    let reg = ws.registry(json!({})).expect("valid registry");
    assert_eq!(
        reg.python_for(reg.get("textts").expect("textts")),
        py.to_string_lossy()
    );
}

#[test]
fn invalid_configs_are_rejected() {
    let ws = TempWorkspace::new("invalid");

    // Missing daemon command
    let err = ws
        .registry(json!({ "services": { "x": { "kind": "daemon" } } }))
        .expect_err("missing command");
    assert!(matches!(err, RegistryError::MissingDaemonCommand { .. }));

    // Unknown service key
    let err = ws
        .registry(json!({ "services": { "textts": { "unknown_key": 1 } } }))
        .expect_err("unknown key");
    assert!(matches!(err, RegistryError::UnknownServiceKeys { .. }));

    // Missing dependency
    let err = ws
        .registry(json!({ "services": { "textts": { "depends_on": ["khong_co"] } } }))
        .expect_err("missing dep");
    assert!(matches!(err, RegistryError::UnknownDependency { .. }));

    // Dependency cycle: aivis -> textts -> aivis
    let err = ws
        .registry(json!({ "services": { "aivis": { "depends_on": ["textts"] } } }))
        .expect_err("cycle");
    assert!(matches!(err, RegistryError::DependencyCycle { .. }));

    // Invalid layout
    let err = ws
        .registry(json!({ "layout": "invalid" }))
        .expect_err("invalid layout");
    assert!(matches!(err, RegistryError::InvalidLayout { .. }));
}

#[test]
fn public_name_matches_python_gateway() {
    assert_eq!(
        mcp_public_name("textts", "textts_create_audio"),
        "textts__create_audio"
    );
    assert_eq!(mcp_public_name("qbank", "list_tree"), "qbank__list_tree");
    assert_eq!(mcp_public_name("imeji", "imeji_"), "imeji__imeji_");
}

#[test]
fn mono_layout_auto_detects_studio_and_strips_js_installs() {
    let ws = TempWorkspace::new("mono");
    let studio = ws.path().join("studio_root");
    let hub_root = studio.join("hub");
    fs::create_dir_all(&hub_root).expect("create hub");
    for (_, rel) in MONO_PATHS {
        fs::create_dir_all(studio.join(rel)).expect("create mono dir");
    }

    let reg = Registry::from_value(json!({}), hub_root).expect("mono registry");
    assert!(reg.is_mono_layout());
    assert!(reg.repo(STUDIO_REPO).is_some());
    let opencut = reg.repo("opencut").expect("opencut repo");
    assert!(opencut.in_studio);
    assert!(!opencut
        .install
        .iter()
        .any(|c| c.starts_with("bun ") || c.starts_with("npm ")));
}

#[test]
fn with_group_and_mcp_profiles_work() {
    let ws = TempWorkspace::new("profiles");
    let reg = ws.registry(json!({})).expect("valid registry");

    // imeji is disabled by default; imeji_v2 is enabled in group "imeji"
    let grouped = reg.with_group(&["imeji_v2"]).expect("with_group");
    assert_eq!(grouped, vec!["imeji_v2".to_string()]);

    let ops = reg.mcp_profile(Some("ops")).expect("ops profile");
    assert!(ops.services.is_empty());

    let video = reg.mcp_profile(Some("video")).expect("video profile");
    assert!(video.services.contains(&"textts".to_string()));
    assert!(video.services.contains(&"imeji_v2".to_string()));
    assert!(!video.services.contains(&"imeji".to_string()));

    let err = reg
        .mcp_profile(Some("khong_ton_tai"))
        .expect_err("unknown profile");
    assert!(matches!(err, RegistryError::UnknownMcpProfile { .. }));
}
