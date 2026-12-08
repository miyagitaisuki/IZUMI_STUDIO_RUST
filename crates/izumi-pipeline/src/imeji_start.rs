//! Tự bật IMEJI v2 khi đang tắt (port `imeji_v2.ensure_running`): nhờ Hub trước, rồi mới tự spawn.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use crate::imeji::ImejiV2Client;

/// `start_timeout` của `imeji_v2` trong registry của Hub.
const START_TIMEOUT: Duration = Duration::from_secs(45);
/// Hub chờ dịch vụ khỏe rồi mới trả lời, nên hạn này phải dài hơn `START_TIMEOUT`.
const HUB_TIMEOUT: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_millis(500);

#[derive(Debug, thiserror::Error)]
pub enum ImejiStartError {
    #[error("IMEJI v2 đang tắt và không có script khởi động trong {0}")]
    NoLauncher(PathBuf),
    #[error("không chạy được '{program}': {source}")]
    Spawn {
        program: &'static str,
        source: std::io::Error,
    },
    #[error("IMEJI v2 không lên sau {0:?}")]
    Timeout(Duration),
}

#[derive(Debug, Clone)]
pub struct ImejiAutostart {
    /// Thư mục gốc IMEJI, chứa `deploy/`.
    pub imeji_root: PathBuf,
    pub timeout: Duration,
    pub poll_interval: Duration,
}

impl ImejiAutostart {
    #[must_use]
    pub fn new(imeji_root: impl Into<PathBuf>) -> Self {
        Self {
            imeji_root: imeji_root.into(),
            timeout: START_TIMEOUT,
            poll_interval: POLL_INTERVAL,
        }
    }
}

async fn healthy(client: &ImejiV2Client) -> bool {
    client.health().await.is_ok_and(|h| h.status == "ok")
}

/// Nhờ Hub bật `imeji_v2`. `false` khi Hub tắt hoặc từ chối.
async fn start_via_hub(hub_url: &str) -> bool {
    let url = format!(
        "{}/api/services/imeji_v2/start",
        hub_url.trim_end_matches('/')
    );
    let mut request = reqwest::Client::new()
        .post(url)
        .header("X-Izumi", "1")
        .timeout(HUB_TIMEOUT);
    if let Ok(token) = std::env::var("IZUMI_TOKEN") {
        if !token.is_empty() {
            request = request.bearer_auth(token);
        }
    }
    match request.send().await {
        Ok(response) => response.status().is_success(),
        Err(err) => {
            tracing::debug!(%err, "Hub không bật được IMEJI, chuyển sang tự spawn");
            false
        }
    }
}

/// Chạy script khởi động nền của IMEJI (vbs, không có thì ps1), không chờ.
fn spawn_launcher(imeji_root: &Path) -> Result<(), ImejiStartError> {
    let deploy = imeji_root.join("deploy");
    let vbs = deploy.join("imeji_v2_bg.vbs");
    let ps1 = deploy.join("run_imeji_v2.ps1");
    let (program, mut command) = if vbs.is_file() {
        let mut command = Command::new("wscript.exe");
        command.arg(vbs);
        ("wscript.exe", command)
    } else if ps1.is_file() {
        let mut command = Command::new("powershell.exe");
        command.args([
            "-NoProfile",
            "-ExecutionPolicy",
            "Bypass",
            "-WindowStyle",
            "Hidden",
            "-File",
        ]);
        command.arg(ps1);
        ("powershell.exe", command)
    } else {
        return Err(ImejiStartError::NoLauncher(deploy));
    };
    command
        .current_dir(imeji_root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    // Bỏ handle `Child` không giết tiến trình: dịch vụ sống tiếp sau bước này.
    command
        .spawn()
        .map(drop)
        .map_err(|source| ImejiStartError::Spawn { program, source })
}

/// Bảo đảm IMEJI v2 đang chạy trước khi gửi yêu cầu.
///
/// # Errors
/// Không có đường khởi động nào, hoặc quá hạn mà `/health` chưa trả `ok`.
pub async fn ensure_running(
    client: &ImejiV2Client,
    hub_url: &str,
    auto: &ImejiAutostart,
) -> Result<(), ImejiStartError> {
    if healthy(client).await {
        return Ok(());
    }
    if !start_via_hub(hub_url).await {
        spawn_launcher(&auto.imeji_root)?;
    }
    let deadline = Instant::now() + auto.timeout;
    loop {
        if healthy(client).await {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err(ImejiStartError::Timeout(auto.timeout));
        }
        tokio::time::sleep(auto.poll_interval).await;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use axum::extract::State;
    use axum::http::{HeaderMap, StatusCode};
    use axum::routing::{get, post};
    use axum::{Json, Router};
    use serde_json::{json, Value};

    use super::*;

    const NOWHERE: &str = "http://127.0.0.1:1";

    async fn health(State(up): State<Arc<AtomicBool>>) -> Json<Value> {
        let status = if up.load(Ordering::SeqCst) {
            "ok"
        } else {
            "starting"
        };
        Json(json!({ "status": status, "version": "2" }))
    }

    async fn start(State(up): State<Arc<AtomicBool>>, headers: HeaderMap) -> StatusCode {
        if headers.get("X-Izumi").is_none() {
            return StatusCode::FORBIDDEN;
        }
        up.store(true, Ordering::SeqCst);
        StatusCode::OK
    }

    /// Một server đóng cả hai vai: IMEJI (`/health`) và Hub (`/api/services/imeji_v2/start`).
    async fn fake(up: bool) -> (String, Arc<AtomicBool>) {
        let state = Arc::new(AtomicBool::new(up));
        let app = Router::new()
            .route("/health", get(health))
            .route("/api/services/imeji_v2/start", post(start))
            // CLONE_REASON: test đọc lại cờ sau khi server giữ một Arc
            .with_state(state.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let base = format!("http://{}", listener.local_addr().expect("addr"));
        tokio::spawn(async move { axum::serve(listener, app).await.expect("serve") });
        (base, state)
    }

    fn auto() -> ImejiAutostart {
        let mut auto = ImejiAutostart::new("khong/co/thu/muc");
        auto.timeout = Duration::from_millis(50);
        auto.poll_interval = Duration::from_millis(5);
        auto
    }

    #[tokio::test]
    async fn running_service_is_left_alone() {
        let (base, _) = fake(true).await;
        let client = ImejiV2Client::new(base.as_str());
        ensure_running(&client, NOWHERE, &auto())
            .await
            .expect("đã chạy");
    }

    #[tokio::test]
    async fn stopped_service_is_started_through_the_hub() {
        let (base, up) = fake(false).await;
        let client = ImejiV2Client::new(base.as_str());
        ensure_running(&client, &base, &auto())
            .await
            .expect("hub bật");
        assert!(up.load(Ordering::SeqCst));
    }

    #[tokio::test]
    async fn no_hub_and_no_launcher_is_an_error() {
        let client = ImejiV2Client::new(NOWHERE);
        let err = ensure_running(&client, NOWHERE, &auto())
            .await
            .expect_err("không có đường bật");
        assert!(matches!(err, ImejiStartError::NoLauncher(_)), "{err}");
    }
}
