#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::time::Duration;

use izumi_db::{IzumiDb, LessonJob};
use izumi_gate::report::GateReport;
use izumi_sync::HandoffManifest;
use serde_json::{json, Value};

fn normalize_url(url: &str) -> String {
    let trimmed = url.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        "http://127.0.0.1:8700".to_string()
    } else {
        trimmed.to_string()
    }
}

#[tauri::command]
async fn cmd_hub_status(hub_url: String) -> Result<Value, String> {
    let endpoint = format!("{}/status", normalize_url(&hub_url));
    let client = reqwest::Client::new();
    let resp = client
        .get(&endpoint)
        .timeout(Duration::from_secs(3))
        .send()
        .await
        .map_err(|err| format!("Cannot reach Hub at {endpoint}: {err}"))?;
    resp.json::<Value>()
        .await
        .map_err(|err| format!("Invalid Hub JSON: {err}"))
}

#[tauri::command]
async fn cmd_hub_force_release(hub_url: String) -> Result<Value, String> {
    let endpoint = format!("{}/gpu/release", normalize_url(&hub_url));
    let client = reqwest::Client::new();
    let resp = client
        .post(&endpoint)
        .timeout(Duration::from_secs(3))
        .json(&json!({ "force": true }))
        .send()
        .await
        .map_err(|err| format!("Cannot reach Hub at {endpoint}: {err}"))?;
    resp.json::<Value>()
        .await
        .map_err(|err| format!("Invalid Hub JSON: {err}"))
}

#[tauri::command]
fn cmd_run_gate(lesson_dir: String, strict: bool) -> Result<GateReport, String> {
    let path = PathBuf::from(lesson_dir.trim());
    if !path.is_dir() {
        return Err(format!("Lesson directory not found: {}", path.display()));
    }
    Ok(izumi_gate::run_all_gates(&path, strict, None))
}

#[tauri::command]
fn cmd_list_jobs(db_path: String, limit: usize) -> Result<Vec<LessonJob>, String> {
    let path = PathBuf::from(db_path.trim());
    let db = IzumiDb::open(&path).map_err(|err| err.to_string())?;
    db.list_jobs(None, limit).map_err(|err| err.to_string())
}

#[tauri::command]
fn cmd_verify_handoff(lesson_dir: String) -> Result<HandoffManifest, String> {
    let path = PathBuf::from(lesson_dir.trim());
    izumi_sync::verify_handoff(&path).map_err(|err| err.to_string())
}

#[tauri::command]
fn cmd_export_ts(out_dir: String) -> Result<String, String> {
    let path = PathBuf::from(out_dir.trim());
    izumi_pipeline::schema::export_typescript_types(&path).map_err(|err| err.to_string())?;
    Ok(format!("Exported TypeScript bindings to {}", path.display()))
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            cmd_hub_status,
            cmd_hub_force_release,
            cmd_run_gate,
            cmd_list_jobs,
            cmd_verify_handoff,
            cmd_export_ts,
        ])
        .run(tauri::generate_context!())
        .unwrap_or_else(|err| eprintln!("Izumi Studio UI error: {err}"));
}

#[cfg(test)]
mod tests {
    use super::normalize_url;

    #[test]
    fn normalizes_hub_url_cleanly() {
        assert_eq!(normalize_url(""), "http://127.0.0.1:8700");
        assert_eq!(
            normalize_url(" http://127.0.0.1:8701/ "),
            "http://127.0.0.1:8701"
        );
    }
}
