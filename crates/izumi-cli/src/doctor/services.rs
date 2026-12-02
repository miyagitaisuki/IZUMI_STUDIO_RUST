use crate::doctor::{CheckItem, CheckStatus};
use std::net::SocketAddr;
use std::time::{Duration, Instant};
use tokio::net::TcpStream;

struct ServiceSpec {
    name: &'static str,
    port: u16,
}

const SERVICES: &[ServiceSpec] = &[
    ServiceSpec {
        name: "izumi_hub",
        port: 8700,
    },
    ServiceSpec {
        name: "aivis_speech",
        port: 10101,
    },
    ServiceSpec {
        name: "textts",
        port: 8000,
    },
    ServiceSpec {
        name: "imeji_v2",
        port: 8002,
    },
    ServiceSpec {
        name: "lesson_jobs",
        port: 8790,
    },
    ServiceSpec {
        name: "ollama_aoi",
        port: 11434,
    },
];

pub async fn check_tcp_port(name: &str, addr: SocketAddr, timeout: Duration) -> CheckItem {
    let start = Instant::now();
    let (status, detail) = match tokio::time::timeout(timeout, TcpStream::connect(addr)).await {
        Ok(Ok(_stream)) => (CheckStatus::Ok, format!("{addr} reachable")),
        Ok(Err(err)) => (CheckStatus::Warn, format!("{addr} unavailable ({err})")),
        Err(_) => (
            CheckStatus::Warn,
            format!("{addr} timed out after {} ms", timeout.as_millis()),
        ),
    };

    CheckItem {
        category: "service".to_string(),
        name: name.to_string(),
        status,
        required: false,
        detail,
        latency_ms: start.elapsed().as_millis() as u64,
    }
}

async fn check_service(spec: &ServiceSpec, timeout: Duration) -> CheckItem {
    let addr = SocketAddr::from(([127, 0, 0, 1], spec.port));
    check_tcp_port(spec.name, addr, timeout).await
}

pub async fn check_all_services(timeout: Duration) -> Vec<CheckItem> {
    let (hub, aivis, textts, imeji, jobs, ollama) = tokio::join!(
        check_service(&SERVICES[0], timeout),
        check_service(&SERVICES[1], timeout),
        check_service(&SERVICES[2], timeout),
        check_service(&SERVICES[3], timeout),
        check_service(&SERVICES[4], timeout),
        check_service(&SERVICES[5], timeout),
    );
    vec![hub, aivis, textts, imeji, jobs, ollama]
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn tcp_port_check_succeeds_when_listening() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");

        let item = check_tcp_port("test_svc", addr, Duration::from_millis(300)).await;
        assert_eq!(item.status, CheckStatus::Ok);
        assert!(!item.required);
    }

    #[tokio::test]
    async fn tcp_port_check_warns_when_closed() {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind ephemeral port");
        let addr = listener.local_addr().expect("local addr");
        drop(listener);

        let item = check_tcp_port("closed_svc", addr, Duration::from_millis(100)).await;
        assert_eq!(item.status, CheckStatus::Warn);
        assert!(!item.required);
    }
}
