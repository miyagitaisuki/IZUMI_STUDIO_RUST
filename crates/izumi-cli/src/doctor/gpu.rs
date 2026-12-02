use std::process::Stdio;
use std::time::{Duration, Instant};

use tokio::process::Command;

use super::{elapsed_ms, CheckItem, CheckStatus};

pub fn parse_nvidia_smi_csv(stdout: &str) -> Option<String> {
    let first_line = stdout.lines().find(|line| !line.trim().is_empty())?;
    let parts: Vec<&str> = first_line.split(',').map(str::trim).collect();
    if parts.len() < 5 {
        return None;
    }

    let name = parts[0];
    let total = parts[1].parse::<u64>().ok()?;
    let used = parts[2].parse::<u64>().ok()?;
    let free = parts[3].parse::<u64>().ok()?;
    let driver = parts[4];

    if name.is_empty() || driver.is_empty() {
        return None;
    }

    Some(format!(
        "{name} | VRAM: {used}/{total} MB (Free: {free} MB) | Driver {driver}"
    ))
}

pub async fn check_nvidia(timeout_ms: u64) -> CheckItem {
    let started = Instant::now();
    let mut cmd = Command::new("nvidia-smi");
    cmd.args([
        "--query-gpu=name,memory.total,memory.used,memory.free,driver_version",
        "--format=csv,noheader,nounits",
    ])
    .stdin(Stdio::null())
    .kill_on_drop(true);

    let timed = tokio::time::timeout(Duration::from_millis(timeout_ms), cmd.output()).await;
    let latency_ms = elapsed_ms(started);

    let (status, detail) = match timed {
        Ok(Ok(output)) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            match parse_nvidia_smi_csv(&stdout) {
                Some(parsed) => (CheckStatus::Ok, parsed),
                None => (
                    CheckStatus::Warn,
                    "nvidia-smi returned unexpected output format".to_string(),
                ),
            }
        }
        Ok(Ok(output)) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let msg = stderr.lines().next().unwrap_or("non-zero exit").trim();
            (
                CheckStatus::Warn,
                format!("nvidia-smi failed ({}): {msg}", output.status),
            )
        }
        Ok(Err(_)) => (
            CheckStatus::Warn,
            "nvidia-smi not found (non-NVIDIA or driver unavailable)".to_string(),
        ),
        Err(_) => (
            CheckStatus::Warn,
            format!("nvidia-smi timed out after {timeout_ms} ms"),
        ),
    };

    CheckItem {
        category: "gpu".to_string(),
        name: "nvidia_gpu".to_string(),
        status,
        required: false,
        detail,
        latency_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::parse_nvidia_smi_csv;

    #[test]
    fn parses_valid_nvidia_smi_output() {
        let sample = "NVIDIA GeForce RTX 5060 Ti, 16384, 1200, 15184, 572.16\r\n";
        let expected =
            "NVIDIA GeForce RTX 5060 Ti | VRAM: 1200/16384 MB (Free: 15184 MB) | Driver 572.16";
        assert_eq!(parse_nvidia_smi_csv(sample).as_deref(), Some(expected));
    }

    #[test]
    fn rejects_empty_or_malformed_output() {
        assert_eq!(parse_nvidia_smi_csv(""), None);
        assert_eq!(parse_nvidia_smi_csv("   \n"), None);
        assert_eq!(
            parse_nvidia_smi_csv("NVIDIA GPU, not_a_number, 0, 0, 572"),
            None
        );
        assert_eq!(parse_nvidia_smi_csv("only,two"), None);
    }
}
