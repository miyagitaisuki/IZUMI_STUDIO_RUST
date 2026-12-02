use std::time::{Duration, Instant};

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

pub async fn check_all(timeout_ms: u64) -> Vec<CheckItem> {
    let (hub, aivis, textts, imeji_v2, lesson_jobs, ollama) = tokio::join!(
        check_tcp_service("izumi_hub", 8700, timeout_ms),
        check_tcp_service("aivis_speech", 10101, timeout_ms),
        check_tcp_service("textts", 8000, timeout_ms),
        check_tcp_service("imeji_v2", 8002, timeout_ms),
        check_tcp_service("lesson_jobs", 8790, timeout_ms),
        check_tcp_service("ollama_aoi", 11434, timeout_ms),
    );

    vec![hub, aivis, textts, imeji_v2, lesson_jobs, ollama]
}

#[cfg(test)]
mod tests {
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn detects_open_and_closed_tcp_ports() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind local port");
        let port = listener.local_addr().expect("local addr").port();

        let open_res = check_tcp_service("test_open", port, 500).await;
        assert_eq!(open_res.status, CheckStatus::Ok);
        assert!(!open_res.required);

        drop(listener);

        let closed_res = check_tcp_service("test_closed", port, 500).await;
        assert_eq!(closed_res.status, CheckStatus::Warn);
        assert!(!closed_res.required);
    }
}
