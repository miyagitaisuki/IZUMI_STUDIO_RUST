use std::time::{Duration, Instant};

use izumi_pipeline::imeji::ImejiV2Client;
use izumi_pipeline::textts::TexttsClient;
use tokio::net::TcpStream;

use super::{elapsed_ms, CheckItem, CheckStatus};

pub async fn check_tcp_service(name: &str, port: u16, timeout_ms: u64) -> CheckItem {
    let started = Instant::now();
    let timed = tokio::time::timeout(
        Duration::from_millis(timeout_ms),
        TcpStream::connect(("127.0.0.1", port)),
    )
    .await;
    let latency_ms = elapsed_ms(started);

    let (status, detail) = match timed {
        Ok(Ok(_stream)) => (CheckStatus::Ok, format!("127.0.0.1:{port} reachable")),
        Ok(Err(_)) => (
            CheckStatus::Warn,
            format!("127.0.0.1:{port} closed (service not running)"),
        ),
        Err(_) => (
            CheckStatus::Warn,
            format!("127.0.0.1:{port} timed out after {timeout_ms} ms"),
        ),
    };

    CheckItem {
        category: "service".to_string(),
        name: name.to_string(),
        status,
        required: false,
        detail,
        latency_ms,
    }
}

fn format_caps(caps: &[String]) -> String {
    if caps.is_empty() {
        "none".to_string()
    } else {
        caps.join(", ")
    }
}

async fn check_textts_service(port: u16, timeout_ms: u64) -> CheckItem {
    let started = Instant::now();
    let item = check_tcp_service("textts", port, timeout_ms).await;
    if item.status != CheckStatus::Ok {
        return item;
    }

    let client = TexttsClient::new(format!("http://127.0.0.1:{port}"))
        .with_retry_backoff(Vec::new())
        .with_get_timeout(Duration::from_millis(timeout_ms));
    let (status, detail) = match client.health().await {
        Ok(h) => {
            let caps = format_caps(&h.capabilities);
            if h.aivis_connected {
                (
                    CheckStatus::Ok,
                    format!("127.0.0.1:{port} reachable (v{}, caps: {caps})", h.version),
                )
            } else {
                (
                    CheckStatus::Warn,
                    format!(
                        "127.0.0.1:{port} v{} running, but aivis_connected=false (caps: {caps})",
                        h.version
                    ),
                )
            }
        }
        Err(err) => (
            CheckStatus::Warn,
            format!("127.0.0.1:{port} open, /api/v1/health failed: {err}"),
        ),
    };

    CheckItem {
        category: "service".to_string(),
        name: "textts".to_string(),
        status,
        required: false,
        detail,
        latency_ms: elapsed_ms(started),
    }
}

async fn check_imeji_v2_service(port: u16, timeout_ms: u64) -> CheckItem {
    let started = Instant::now();
    let item = check_tcp_service("imeji_v2", port, timeout_ms).await;
    if item.status != CheckStatus::Ok {
        return item;
    }

    let client = ImejiV2Client::new(format!("http://127.0.0.1:{port}"))
        .with_retry_backoff(Vec::new())
        .with_get_timeout(Duration::from_millis(timeout_ms));
    let (status, detail) = match client.health().await {
        Ok(h) => {
            let caps = format_caps(&h.capabilities);
            (
                CheckStatus::Ok,
                format!("127.0.0.1:{port} reachable (v{}, caps: {caps})", h.version),
            )
        }
        Err(err) => (
            CheckStatus::Warn,
            format!("127.0.0.1:{port} open, /health failed: {err}"),
        ),
    };

    CheckItem {
        category: "service".to_string(),
        name: "imeji_v2".to_string(),
        status,
        required: false,
        detail,
        latency_ms: elapsed_ms(started),
    }
}

pub async fn check_all(timeout_ms: u64) -> Vec<CheckItem> {
    let (hub, aivis, textts, imeji_v2, lesson_jobs) = tokio::join!(
        check_tcp_service("izumi_hub", 8700, timeout_ms),
        check_tcp_service("aivis_speech", 10101, timeout_ms),
        check_textts_service(8000, timeout_ms),
        check_imeji_v2_service(8002, timeout_ms),
        check_tcp_service("lesson_jobs", 8790, timeout_ms),
    );

    vec![hub, aivis, textts, imeji_v2, lesson_jobs]
}

#[cfg(test)]
mod tests {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpSocket};

    use super::*;

    async fn spawn_mock_http_get(
        expected_prefix: &'static [u8],
        status_line: &'static str,
        body: &'static str,
    ) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock server");
        let port = listener.local_addr().expect("local addr").port();
        tokio::spawn(async move {
            for _ in 0..3 {
                let Ok((mut stream, _)) = listener.accept().await else {
                    break;
                };
                let mut buf = [0u8; 512];
                let n = stream.read(&mut buf).await.unwrap_or(0);
                if buf[..n].starts_with(expected_prefix) {
                    let resp = format!(
                        concat!(
                            "{}\r\n",
                            "Content-Type: application/json\r\n",
                            "Content-Length: {}\r\n",
                            "Connection: close\r\n\r\n{}",
                        ),
                        status_line,
                        body.len(),
                        body,
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                }
            }
        });
        port
    }

    #[tokio::test]
    async fn detects_open_and_closed_tcp_ports() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind local port");
        let open_port = listener.local_addr().expect("local addr").port();

        let open_res = check_tcp_service("test_open", open_port, 500).await;
        assert_eq!(open_res.status, CheckStatus::Ok);
        assert!(!open_res.required);

        // Bind a socket without calling listen() so the OS reserves the port exclusively
        // and any connect attempt deterministically receives ConnectionRefused.
        let reserved = TcpSocket::new_v4().expect("create v4 socket");
        reserved
            .bind("127.0.0.1:0".parse().expect("valid addr"))
            .expect("bind reserved port");
        let closed_port = reserved.local_addr().expect("reserved addr").port();

        let closed_res = check_tcp_service("test_closed", closed_port, 500).await;
        assert_eq!(closed_res.status, CheckStatus::Warn);
        assert!(!closed_res.required);
        drop(reserved);
    }

    #[tokio::test]
    async fn probes_imeji_v2_health_version_and_capabilities() {
        let body = concat!(
            r#"{"status":"ok","version":"2.1.0","profile":"rtx5060ti","#,
            r#""capabilities":["image_generate","audio_sfx"]}"#,
        );
        let port = spawn_mock_http_get(b"GET /health ", "HTTP/1.1 200 OK", body).await;

        let item = check_imeji_v2_service(port, 1000).await;
        assert_eq!(item.status, CheckStatus::Ok);
        assert!(item.detail.contains("v2.1.0"));
        assert!(item.detail.contains("image_generate, audio_sfx"));

        let err_port =
            spawn_mock_http_get(b"GET /health ", "HTTP/1.1 500 Internal Server Error", "{}").await;
        let err_item = check_imeji_v2_service(err_port, 1000).await;
        assert_eq!(err_item.status, CheckStatus::Warn);
        assert!(err_item.detail.contains("/health failed"));
    }

    #[tokio::test]
    async fn probes_textts_health_capabilities_and_aivis_flag() {
        let ok_body = concat!(
            r#"{"status":"ok","default_engine":"aivis","aivis_connected":true,"#,
            r#""aivis_url":"http://127.0.0.1:10101","version":"1.3.0","#,
            r#""capabilities":["aivis_dialogue","check_audio"]}"#,
        );
        let ok_port = spawn_mock_http_get(b"GET /api/v1/health ", "HTTP/1.1 200 OK", ok_body).await;
        let ok_item = check_textts_service(ok_port, 1000).await;
        assert_eq!(ok_item.status, CheckStatus::Ok);
        assert!(ok_item.detail.contains("v1.3.0"));
        assert!(ok_item.detail.contains("aivis_dialogue, check_audio"));

        // Older textts without `capabilities` + aivis_connected=false -> Warn backward-compat
        let warn_body = concat!(
            r#"{"status":"ok","default_engine":"aivis","aivis_connected":false,"#,
            r#""aivis_url":"http://127.0.0.1:10101","version":"1.2.0"}"#,
        );
        let warn_port =
            spawn_mock_http_get(b"GET /api/v1/health ", "HTTP/1.1 200 OK", warn_body).await;
        let warn_item = check_textts_service(warn_port, 1000).await;
        assert_eq!(warn_item.status, CheckStatus::Warn);
        assert!(warn_item.detail.contains("aivis_connected=false"));
        assert!(warn_item.detail.contains("caps: none"));
    }
}
