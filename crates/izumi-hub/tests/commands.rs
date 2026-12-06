//! Integration tests porting OpenAPI parsing, CLI execution + path mapping, deny-list, and
//! cache round-trip cases from `hub/tests/test_commands.py` (Chặng 6.3b).

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use izumi_hub::commands::{from_openapi, Catalog, CommandError};
use izumi_hub::registry::Registry;
use serde_json::{json, Map, Value};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

const CLI_SCRIPT: &str = r#"import argparse, json, sys
p = argparse.ArgumentParser()
sub = p.add_subparsers(dest="cmd")
r = sub.add_parser("report")
r.add_argument("target")
r.add_argument("--level")
r.add_argument("--tag", action="append")
r.add_argument("--loud", action="store_true")
a = p.parse_args()
if a.target.endswith("hong"):
    print("hỏng rồi", file=sys.stderr)
    sys.exit(3)
print("đang kiểm...")
print(json.dumps({"target": a.target, "level": a.level, "tag": a.tag, "loud": a.loud}, ensure_ascii=False))
"#;

fn sample_openapi() -> Value {
    json!({
        "openapi": "3.1.0",
        "paths": {
            "/health": {"get": {"operationId": "health_health_get", "summary": "Health"}},
            "/items/{item_id}": {
                "get": {
                    "operationId": "api_get_item_items__item_id__get",
                    "summary": "Xem một mục",
                    "parameters": [
                        {"name": "item_id", "in": "path", "required": true, "schema": {"type": "string"}},
                        {"name": "full", "in": "query", "schema": {"type": "boolean"}}
                    ]
                },
                "delete": {
                    "operationId": "api_delete_item_items__item_id__delete",
                    "summary": "Api Delete Item",
                    "parameters": [
                        {"name": "item_id", "in": "path", "required": true, "schema": {"type": "string"}}
                    ]
                }
            },
            "/audio/sfx": {
                "post": {
                    "operationId": "generate_sfx_audio_sfx_post",
                    "summary": "Sinh SFX",
                    "requestBody": {
                        "required": true,
                        "content": {
                            "application/json": {
                                "schema": {"$ref": "#/components/schemas/SFX"}
                            }
                        }
                    }
                }
            },
            "/publish": {
                "post": {"operationId": "publish_now_publish_post", "summary": "Đăng"}
            },
            "/upload": {
                "post": {
                    "operationId": "upload_upload_post",
                    "summary": "Tải lên",
                    "requestBody": {"content": {"multipart/form-data": {"schema": {}}}}
                }
            }
        },
        "components": {
            "schemas": {
                "SFX": {
                    "type": "object",
                    "required": ["prompt"],
                    "properties": {
                        "prompt": {"type": "string"},
                        "opts": {"$ref": "#/components/schemas/Opts"}
                    }
                },
                "Opts": {
                    "type": "object",
                    "properties": {"seed": {"type": "integer"}}
                }
            }
        }
    })
}

struct TempWorkspace {
    root: PathBuf,
    repo: PathBuf,
}

impl TempWorkspace {
    fn new(label: &str) -> Self {
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let root = std::env::temp_dir().join(format!("izumi_hub_cmd_{label}_{pid}_{seq}"));
        let _ = fs::remove_dir_all(&root);
        let repo = root.join("FakeRepo");
        fs::create_dir_all(&repo).expect("create FakeRepo");
        Self { root, repo }
    }

    fn repo(&self) -> &Path {
        &self.repo
    }

    fn registry(&self, services: Value) -> Registry {
        let mut svc_map = serde_json::Map::new();
        for off in [
            "aivis",
            "qbank",
            "textts",
            "imeji",
            "imeji_v2",
            "lesson_jobs",
            "opencut",
            "line_cut",
            "blender",
        ] {
            svc_map.insert(off.to_string(), json!({ "enabled": false }));
        }
        if let Value::Object(custom) = services {
            for (k, v) in custom {
                svc_map.insert(k, v);
            }
        }
        Registry::from_value(
            json!({
                "layout": "workspace",
                "workspace": self.root.to_string_lossy(),
                "state_dir": self.root.join(".izumi").to_string_lossy(),
                "repos": { "fake": { "title": "FakeRepo", "path": self.repo.to_string_lossy() } },
                "services": Value::Object(svc_map)
            }),
            self.root.join("hub"),
        )
        .expect("build registry")
    }
}

impl Drop for TempWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn python_bin() -> String {
    if let Ok(py) = std::env::var("PYTHON") {
        if !py.is_empty() {
            return py;
        }
    }
    if cfg!(windows) {
        "python".to_string()
    } else {
        "python3".to_string()
    }
}

#[test]
fn from_openapi_names_params_body() {
    let ws = TempWorkspace::new("openapi");
    let reg = ws.registry(json!({
        "api": {
            "title": "API",
            "kind": "daemon",
            "command": ["python", "api.py"],
            "port": 9999,
            "commands": { "openapi": "/openapi.json", "strip": ["api_"], "exclude": ["health"] }
        }
    }));
    let svc = reg.get("api").expect("api service");
    let cmds: HashMap<String, _> = from_openapi(
        svc,
        &sample_openapi(),
        &json!({ "strip": ["api_"], "exclude": ["health"] }),
    )
    .into_iter()
    .map(|c| (c.name.clone(), c))
    .collect();

    assert!(!cmds.contains_key("api.health"));
    assert!(!cmds.contains_key("api.upload"));
    assert!(cmds.contains_key("api.get_item"));

    let get = &cmds["api.get_item"];
    assert_eq!(get.target["path_params"], json!(["item_id"]));
    assert_eq!(get.target["query_params"], json!(["full"]));
    assert_eq!(get.input_schema["required"], json!(["item_id"]));
    assert!(get.readonly && get.documented);

    let del = &cmds["api.delete_item"];
    assert!(!del.documented);
    assert!(del.destructive);

    let sfx = &cmds["api.generate_sfx"];
    assert_eq!(sfx.target["body"], json!("flatten"));
    assert_eq!(sfx.input_schema["required"], json!(["prompt"]));
    assert_eq!(
        sfx.input_schema["properties"]["opts"]["properties"]["seed"]["type"],
        json!("integer")
    );
}

#[test]
fn catalog_denies_publish_validates_args_and_persists_cache() {
    let ws = TempWorkspace::new("catalog_cache");
    let reg = ws.registry(json!({
        "api": {
            "title": "API",
            "kind": "daemon",
            "command": ["python", "api.py"],
            "port": 9999,
            "commands": { "openapi": "/openapi.json", "strip": ["api_"], "exclude": ["health"] }
        }
    }));

    let mut cat = Catalog::new(reg.clone());
    cat.register_openapi_doc("api", &sample_openapi())
        .expect("register openapi");

    // *publish* is denied by default
    let err = cat.get("api.publish_now").expect_err("publish denied");
    assert!(matches!(err, CommandError::Denied { .. }));
    assert!(err.to_string().contains("bị chặn"));

    // Validation catches missing required & unknown args
    let sfx = cat.get("api.generate_sfx").expect("generate_sfx");
    let err_missing = cat
        .validate_args(sfx, &Map::new())
        .expect_err("missing prompt");
    assert!(matches!(err_missing, CommandError::MissingRequired { .. }));

    let mut bad_args = Map::new();
    bad_args.insert("prompt".to_string(), json!("x"));
    bad_args.insert("khong_co".to_string(), json!(1));
    let err_extra = cat
        .validate_args(sfx, &bad_args)
        .expect_err("unknown param");
    assert!(matches!(err_extra, CommandError::UnknownParams { .. }));

    // Cache round-trip
    cat.save_cache().expect("save cache");
    let mut cat2 = Catalog::new(reg);
    let loaded = cat2.load_cache().expect("load cache");
    assert!(loaded >= 2);
    assert_eq!(cat2.status()["api"].state, "cached");
    assert!(cat2.get("api.get_item").is_ok());
}

#[test]
fn cli_run_maps_arguments_and_paths() {
    let ws = TempWorkspace::new("cli_run");
    fs::write(ws.repo().join("tool_cli.py"), CLI_SCRIPT).expect("write tool_cli.py");
    let manifest = json!({
        "commands": [{
            "name": "report",
            "description": "Báo cáo thử",
            "cwd": ".",
            "argv": [
                python_bin(),
                "tool_cli.py",
                "report",
                { "pos": "target" },
                { "opt": "--level", "param": "level" },
                { "repeat": "--tag", "param": "tags" },
                { "flag": "--loud", "param": "loud" }
            ],
            "params": {
                "target": { "type": "string", "format": "path" },
                "level": { "type": "string" },
                "tags": { "type": "array", "items": { "type": "string" } },
                "loud": { "type": "boolean" }
            },
            "required": ["target"]
        }]
    });
    fs::write(
        ws.repo().join("izumi.commands.json"),
        serde_json::to_string(&manifest).expect("serialize manifest"),
    )
    .expect("write manifest");

    let reg = ws.registry(json!({
        "tool": {
            "title": "Tool",
            "kind": "tool",
            "repo": "fake",
            "commands": { "cli": "izumi.commands.json" }
        }
    }));

    let mut cat = Catalog::new(reg);
    cat.load_cli_manifests();
    assert_eq!(cat.status()["tool"].source, "cli");

    let mut args = Map::new();
    args.insert("target".to_string(), json!("lessons/a"));
    args.insert("level".to_string(), json!("N5"));
    args.insert("tags".to_string(), json!(["x", "y"]));
    args.insert("loud".to_string(), json!(true));

    let res = cat.call_cli("tool.report", &args).expect("call_cli");
    assert_eq!(res["ok"], json!(true));
    assert!(res["output"]
        .as_str()
        .is_some_and(|s| s.contains("đang kiểm")));
    let expected_target = ws.repo().join("lessons").join("a");
    let actual_target = res["result"]["target"]
        .as_str()
        .map(std::path::PathBuf::from);
    assert_eq!(actual_target.as_deref(), Some(expected_target.as_path()));
    assert_eq!(res["result"]["level"], json!("N5"));
    assert_eq!(res["result"]["tag"], json!(["x", "y"]));
    assert_eq!(res["result"]["loud"], json!(true));

    // Non-zero exit code surfaces exit code + stderr
    let mut fail_args = Map::new();
    fail_args.insert("target".to_string(), json!("hong"));
    let err = cat
        .call_cli("tool.report", &fail_args)
        .expect_err("expected exit 3");
    assert!(err.to_string().contains("exit 3"));
    assert!(err.to_string().contains("hỏng rồi"));

    // Unknown parameter rejected
    let mut bad_args = Map::new();
    bad_args.insert("target".to_string(), json!("a"));
    bad_args.insert("khong_co".to_string(), json!(1));
    assert!(cat.call_cli("tool.report", &bad_args).is_err());
}
