//! Integration tests porting `hub/tests/test_contracts.py` and the contract cases of
//! `hub/tests/test_phase4a.py` (Chặng 6.3a).

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use izumi_hub::contracts::{self, project_mcp_json, FindingLevel};
use izumi_hub::registry::{is_mono, Registry, MONO_PATHS};
use serde_json::{json, Value};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct FakeStudio {
    root: PathBuf,
    studio: PathBuf,
    textts: PathBuf,
}

impl FakeStudio {
    fn new(label: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("izumi_hub_contracts_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&root);
        let studio = root.join("studio");
        for (_, rel) in MONO_PATHS {
            fs::create_dir_all(studio.join(rel)).expect("create mono dir");
        }
        fs::create_dir_all(studio.join("hub")).expect("create hub dir");

        let textts = studio.join("services/textts");
        write_file(
            &textts.join("server.py"),
            "@app.get(\"/api/v1/health\", summary=\"x\")\nparser.add_argument(\"--port\", type=int, default=8000, help=\"x\")\n",
        );
        write_file(&textts.join("ai_tools/mcp_server.py"), "# mcp\n");

        Self {
            root,
            studio,
            textts,
        }
    }

    fn registry(&self, textts_override: Value) -> Registry {
        let mut services = serde_json::Map::new();
        for off in [
            "aivis",
            "qbank",
            "imeji",
            "imeji_v2",
            "lesson_jobs",
            "opencut",
            "line_cut",
            "blender",
        ] {
            services.insert(off.to_string(), json!({ "enabled": false }));
        }
        if let Value::Object(ov) = textts_override {
            services.insert("textts".to_string(), Value::Object(ov));
        }
        Registry::from_value(json!({ "services": services }), self.studio.join("hub"))
            .expect("build fake studio registry")
    }
}

impl Drop for FakeStudio {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn write_file(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create parent");
    }
    fs::write(path, text).expect("write file");
}

fn by_kind<'a>(
    findings: &'a [contracts::Finding],
    service: &str,
) -> HashMap<&'a str, FindingLevel> {
    findings
        .iter()
        .filter(|f| f.service == service)
        .map(|f| (f.kind.as_str(), f.level))
        .collect()
}

#[test]
fn matching_code_is_ok() {
    let fake = FakeStudio::new("ok");
    let found = contracts::check(&fake.registry(json!({})), true);
    let kinds = by_kind(&found, "textts");
    assert_eq!(kinds.get("health"), Some(&FindingLevel::Ok));
    assert_eq!(kinds.get("port"), Some(&FindingLevel::Ok));
    assert_eq!(kinds.get("mcp"), Some(&FindingLevel::Ok));
    assert_eq!(contracts::summary(&found).get("fail"), Some(&0));
}

#[test]
fn registry_drift_is_fail() {
    let fake = FakeStudio::new("drift");
    let reg = fake.registry(json!({ "port": 8100, "health": "/healthz" }));
    let found = contracts::check(&reg, true);
    let kinds = by_kind(&found, "textts");
    assert_eq!(kinds.get("port"), Some(&FindingLevel::Fail));
    assert_eq!(kinds.get("health"), Some(&FindingLevel::Fail));
}

#[test]
fn missing_mcp_file_is_fail() {
    let fake = FakeStudio::new("missing_mcp");
    fs::remove_file(fake.textts.join("ai_tools/mcp_server.py")).expect("remove mcp_server.py");
    let found = contracts::check(&fake.registry(json!({})), true);
    assert_eq!(
        by_kind(&found, "textts").get("mcp"),
        Some(&FindingLevel::Fail)
    );
}

#[test]
fn hardcoded_address_and_unknown_env() {
    let fake = FakeStudio::new("hardcoded");
    write_file(
        &fake.textts.join("core/client.py"),
        "URL = \"http://127.0.0.1:8000/api\"\n\
         OK = os.environ.get(\"TEXTTS_URL\", \"http://127.0.0.1:8000\")\n\
         X = os.environ.get(\"BI_AN_URL\")\n\
         Y = os.environ.get(\"SD_WEBUI_URL\")\n",
    );
    write_file(
        &fake.textts.join("tests/test_x.py"),
        "URL = \"http://127.0.0.1:8000\"\n",
    );

    let found = contracts::check(&fake.registry(json!({})), true);
    let hard: Vec<_> = found.iter().filter(|f| f.kind == "hardcoded").collect();
    assert_eq!(hard.len(), 1);
    assert!(hard[0].where_found.contains("core/client.py"));
    assert!(!hard[0].where_found.contains("test_x.py"));

    let envs: BTreeSet<&str> = found
        .iter()
        .filter(|f| f.service == "env")
        .map(|f| f.kind.as_str())
        .collect();
    assert_eq!(envs, BTreeSet::from(["BI_AN_URL"]));
}

#[test]
fn quick_mode_skips_code_scan() {
    let fake = FakeStudio::new("quick");
    write_file(
        &fake.textts.join("core/client.py"),
        "URL = \"http://127.0.0.1:8000/api\"\n",
    );
    let found = contracts::check(&fake.registry(json!({})), false);
    assert!(found.iter().all(|f| f.kind != "hardcoded"));
}

#[test]
fn project_mcp_json_builds_full_and_profile() {
    let fake = FakeStudio::new("mcp_json");
    let reg = Registry::from_value(json!({}), fake.studio.join("hub")).expect("reg");

    let full = project_mcp_json(&reg, None).expect("full mcp json");
    let izumi = &full["mcpServers"]["izumi"];
    assert_eq!(izumi["command"], json!("izumi"));
    assert_eq!(
        izumi["args"],
        json!([
            "hub",
            "mcp",
            "--hub-root",
            fake.studio.join("hub").to_string_lossy().as_ref()
        ])
    );
    assert_eq!(izumi["env"], json!({}));

    let video = project_mcp_json(&reg, Some("video")).expect("video mcp json");
    let args = video["mcpServers"]["izumi"]["args"]
        .as_array()
        .expect("args array");
    assert_eq!(
        &args[args.len() - 2..],
        &[json!("--profile"), json!("video")]
    );

    assert!(project_mcp_json(&reg, Some("khong-co")).is_err());
}

#[test]
fn allows_izumi_hub_url_and_ignores_docstrings() {
    let fake = FakeStudio::new("p4a_ignore");
    write_file(
        &fake.studio.join("apps/opencut/pipeline/sample.py"),
        "\"\"\"Gọi http://127.0.0.1:8000 khi chạy local.\"\"\"\n\
         # Ghi chú: mặc định http://127.0.0.1:8000\n\
         import os\n\
         HUB = os.environ.get(\"IZUMI_HUB_URL\", \"http://127.0.0.1:7777\")\n",
    );
    let found = contracts::check(&fake.registry(json!({})), true);
    assert!(found
        .iter()
        .all(|f| !(f.service == "env" && f.kind == "IZUMI_HUB_URL")));
    assert!(found.iter().all(|f| f.kind != "hardcoded"));
}

#[test]
fn still_flags_real_hardcoded_port_in_code() {
    let fake = FakeStudio::new("p4a_flag");
    write_file(
        &fake.studio.join("apps/opencut/pipeline/bad_hardcode.py"),
        "URL = \"http://127.0.0.1:8000/api\"\n",
    );
    let found = contracts::check(&fake.registry(json!({})), true);
    let hard: Vec<_> = found
        .iter()
        .filter(|f| f.kind == "hardcoded" && f.service == "textts")
        .collect();
    assert_eq!(hard.len(), 1);
    assert!(hard[0].where_found.contains("bad_hardcode.py"));
}

#[test]
fn no_contract_drift_on_real_monorepo() {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let Some(studio_root) = manifest_dir.parent().and_then(Path::parent) else {
        return;
    };
    if !is_mono(studio_root) {
        return;
    }
    let reg = Registry::from_value(json!({}), studio_root.join("hub")).expect("real reg");
    let fails: Vec<_> = contracts::check(&reg, false)
        .into_iter()
        .filter(|f| f.level == FindingLevel::Fail)
        .collect();
    assert!(
        fails.is_empty(),
        "real monorepo contract drift detected: {fails:?}"
    );
}
