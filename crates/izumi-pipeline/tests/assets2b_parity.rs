//! Parity bước 2b native (Chặng 3 · 3.3): chạy `assets2b::run` trên từng ca trong `tests/parity_2b/`
//! với IMEJI giả (axum) và so với golden do `apps/opencut/pipeline/2b_gen_assets.py` sinh ra
//! (`python tools/gen_2b_parity_golden.py`). Golden không được sửa tay: lệch thì sửa Rust, không sửa golden.
//!
//! Khác biệt có chủ đích (không phải nới lỏng):
//! - Rust không gửi `GET /system/health` (Python dò trước mỗi lần gọi; quyết định C1 không tự khởi động IMEJI).
//! - Yêu cầu SFX của Rust có thêm `negative_prompt: ""` (server mặc định là "", tương đương khi không gửi).
//! - Đường dẫn tài sản được thay bằng `<ASSETS>` ở cả hai phía.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{Method, StatusCode, Uri};
use axum::response::IntoResponse;
use axum::{Json, Router};
use izumi_db::IzumiDb;
use izumi_pipeline::assets2b::{run, Assets2bConfig};
use serde_json::{json, Value};
use tokio::net::TcpListener;

const PLACEHOLDER: &str = "<ASSETS>";

struct Logged {
    method: String,
    path: String,
    body: Value,
}

/// Cùng quy tắc với bản Python: phần tử đầu được dùng, hết kịch bản thì lặp phần tử cuối.
#[derive(Default)]
struct Fake {
    script: Mutex<HashMap<String, VecDeque<(u16, Value)>>>,
    log: Mutex<Vec<Logged>>,
}

async fn handle(
    State(fake): State<Arc<Fake>>,
    method: Method,
    uri: Uri,
    body: Bytes,
) -> impl IntoResponse {
    let path = uri
        .path_and_query()
        .map(|p| p.as_str())
        .unwrap_or_else(|| uri.path())
        .to_owned();
    let body_val = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body).unwrap_or(Value::Null)
    };
    let key = format!("{method} {path}");
    fake.log.lock().expect("lock log").push(Logged {
        method: method.to_string(),
        path: path.clone(),
        body: body_val,
    });
    let reply = {
        let mut script = fake.script.lock().expect("lock script");
        match script.get_mut(&key) {
            Some(seq) if seq.len() > 1 => seq.pop_front(),
            Some(seq) => seq.front().cloned(),
            None => None,
        }
    };
    match reply {
        Some((code, payload)) => (
            StatusCode::from_u16(code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
            Json(payload),
        ),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "detail": format!("no script for {key}") })),
        ),
    }
}

async fn spawn_fake(script_json: &Value) -> (String, Arc<Fake>) {
    let mut script = HashMap::new();
    if let Some(obj) = script_json.as_object() {
        for (key, seq) in obj {
            let items: VecDeque<(u16, Value)> = seq
                .as_array()
                .map(|arr| {
                    arr.iter()
                        .map(|pair| {
                            let code = pair[0].as_u64().unwrap_or(500) as u16;
                            (code, pair[1].clone())
                        })
                        .collect()
                })
                .unwrap_or_default();
            script.insert(key.to_owned(), items);
        }
    }
    let fake = Arc::new(Fake {
        script: Mutex::new(script),
        log: Mutex::new(Vec::new()),
    });
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("addr");
    let app = Router::new().fallback(handle).with_state(Arc::clone(&fake));
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (format!("http://{addr}"), fake)
}

fn cases_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("parity_2b")
}

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("đọc {}: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("JSON {}: {e}", path.display()))
}

/// Thay đường dẫn tài sản bằng `<ASSETS>`, giống `gen_2b_parity_golden._normalize`.
fn normalize_text(text: &str, assets: &str) -> String {
    let fwd = assets.replace('\\', "/");
    let mut out = text.replace(assets, PLACEHOLDER);
    if fwd != assets {
        out = out.replace(&fwd, PLACEHOLDER);
    }
    if out.contains(PLACEHOLDER) {
        out = out.replace('\\', "/");
    }
    out
}

fn normalize_value(v: &Value, assets: &str) -> Value {
    match v {
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(k, val)| (k.to_owned(), normalize_value(val, assets)))
                .collect(),
        ),
        Value::Array(arr) => Value::Array(arr.iter().map(|x| normalize_value(x, assets)).collect()),
        Value::String(s) => Value::String(normalize_text(s, assets)),
        other => other.clone(), // CLONE_REASON: giá trị vô hướng, chỉ dùng để so sánh
    }
}

/// So request theo đúng golden. Khóa Python gửi phải khớp; khóa thừa của Rust chỉ được là `negative_prompt` rỗng ở SFX.
fn assert_requests(case: &str, expected: &Value, actual: &[Logged]) {
    let exp = expected
        .as_array()
        .unwrap_or_else(|| panic!("[{case}] requests.json không phải mảng"));
    assert_eq!(
        exp.len(),
        actual.len(),
        "[{case}] số request lệch: python={} rust={}",
        exp.len(),
        actual.len()
    );
    for (i, (e, a)) in exp.iter().zip(actual.iter()).enumerate() {
        assert_eq!(e["method"], a.method.as_str(), "[{case}] #{i} method");
        assert_eq!(e["path"], a.path.as_str(), "[{case}] #{i} path");
        let eb = &e["body"];
        let ab = &a.body;
        if eb.is_null() {
            assert!(
                ab.is_null(),
                "[{case}] #{i} không có body ở python nhưng rust gửi {ab}"
            );
            continue;
        }
        let (Some(em), Some(am)) = (eb.as_object(), ab.as_object()) else {
            panic!("[{case}] #{i} body không phải object");
        };
        for (k, v) in em {
            assert_eq!(am.get(k), Some(v), "[{case}] #{i} body.{k}");
        }
        for (k, v) in am {
            if em.contains_key(k) {
                continue;
            }
            let allowed = a.path == "/audio/sfx" && k == "negative_prompt" && v == "";
            assert!(allowed, "[{case}] #{i} khóa thừa không được phép: {k}={v}");
        }
    }
}

fn copy_into(src: &Path, dst: &Path) {
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent).expect("mkdir");
    }
    fs::copy(src, dst).unwrap_or_else(|e| panic!("copy {}: {e}", src.display()));
}

#[tokio::test(flavor = "multi_thread")]
async fn assets2b_matches_python_golden_on_every_case() {
    let mut names: Vec<PathBuf> = fs::read_dir(cases_dir())
        .expect("đọc tests/parity_2b")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .collect();
    names.sort();
    assert!(!names.is_empty(), "không có ca parity 2b nào");

    for case_dir in names {
        let case = case_dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        run_one(&case, &case_dir).await;
    }
}

async fn run_one(case: &str, case_dir: &Path) {
    let args = read_json(&case_dir.join("args.json"));
    let dry_run = args["dry_run"].as_bool().unwrap_or(false);
    let keep_vram = args["keep_vram"].as_bool().unwrap_or(false);
    let script = read_json(&case_dir.join("imeji_script.json"));
    let outcome = read_json(&case_dir.join("expected").join("outcome.json"));
    let ok = outcome["ok"].as_bool().expect("outcome.ok");

    let root = std::env::temp_dir().join(format!("izumi_2b_parity_{case}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let lesson = root.join("lesson");
    let build = lesson.join("build");
    fs::create_dir_all(&build).expect("mkdir build");
    copy_into(
        &case_dir.join("storyboard.json"),
        &lesson.join("storyboard.json"),
    );
    copy_into(
        &case_dir.join("build_input").join(".approved_hash"),
        &build.join(".approved_hash"),
    );
    let docs_in = case_dir.join("build_input").join("filtered_api_docs.md");
    if docs_in.exists() {
        copy_into(&docs_in, &build.join("filtered_api_docs.md"));
    }
    let assets = root.join("imeji_root").join("assets");
    fs::create_dir_all(&assets).expect("mkdir assets");
    let assets_str = assets.to_string_lossy().into_owned();

    let (base, fake) = spawn_fake(&script).await;
    let mut cfg = Assets2bConfig::new(base, "http://127.0.0.1:1", &assets);
    cfg.dry_run = dry_run;
    cfg.unload_after = !keep_vram;
    cfg.poll_interval = std::time::Duration::from_millis(1);
    let db = IzumiDb::open_in_memory().expect("db");

    let result = run(&lesson, &cfg, &db).await;
    match (ok, &result) {
        (true, Ok(_)) => {}
        (false, Err(err)) => {
            let want = outcome["error_contains"].as_str().expect("error_contains");
            assert!(
                err.to_string().contains(want),
                "[{case}] lỗi '{err}' không chứa '{want}'"
            );
        }
        (true, Err(err)) => panic!("[{case}] kỳ vọng thành công, rust lỗi: {err}"),
        (false, Ok(_)) => panic!("[{case}] kỳ vọng lỗi, rust thành công"),
    }

    let logged = fake.log.lock().expect("lock log");
    let requests = read_json(&case_dir.join("expected").join("requests.json"));
    assert_requests(case, &requests, &logged);
    drop(logged);

    if ok {
        let want_manifest = read_json(&case_dir.join("expected").join("imeji_assets.json"));
        let got_manifest = read_json(&build.join("imeji_assets.json"));
        assert_eq!(
            normalize_value(&got_manifest, &assets_str),
            want_manifest,
            "[{case}] imeji_assets.json lệch golden"
        );
        let want_docs = case_dir.join("expected").join("filtered_api_docs.md");
        if want_docs.exists() {
            let want = fs::read_to_string(&want_docs).expect("đọc docs golden");
            let got = fs::read_to_string(build.join("filtered_api_docs.md")).expect("đọc docs");
            assert_eq!(
                normalize_text(&got, &assets_str),
                want,
                "[{case}] filtered_api_docs.md lệch golden"
            );
        }
    } else {
        assert!(
            !build.join("imeji_assets.json").exists(),
            "[{case}] lỗi thì không được ghi manifest (D1)"
        );
    }

    let _ = fs::remove_dir_all(&root);
}
