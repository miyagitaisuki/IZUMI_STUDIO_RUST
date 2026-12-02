use crate::doctor::tools::run_command_with_timeout;
use crate::doctor::{CheckItem, CheckStatus};
use std::time::{Duration, Instant};

const NVIDIA_ARGS: &[&str] = &[
    "--query-gpu=name,memory.total,memory.used,memory.free,driver_version",
    "--format=csv,noheader,nounits",
];

/// Parses `nvidia-smi` CSV output into a formatted summary string.
pub fn parse_nvidia_smi_output(raw: &str) -> Result<String, String> {
    let line = raw
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .ok_or_else(|| "nvidia-smi returned empty output".to_string())?;

    let parts: Vec<&str> = line.split(',').map(str::trim).collect();
    if parts.len() < 5 {
        return Err(format!("unexpected nvidia-smi output format: {line}"));
    }

    let name = parts[0];
    let total = parts[1]
        .parse::<u64>()
        .map_err(|_| format!("invalid total VRAM: {}", parts[1]))?;
    let used = parts[2]
        .parse::<u64>()
        .map_err(|_| format!("invalid used VRAM: {}", parts[2]))?;
    let free = parts[3]
        .parse::<u64>()
        .map_err(|_| format!("invalid free VRAM: {}", parts[3]))?;
    let driver = parts[4];

    if name.is_empty() || driver.is_empty() {
        return Err(format!("incomplete nvidia-smi fields: {line}"));
    }

    Ok(format!(
        "{name} | VRAM: {used}/{total} MB (Free: {free} MB) | Driver {driver}"
    ))
}

pub async fn check_gpu(timeout: Duration) -> CheckItem {
    let start = Instant::now();
    let (status, detail) = match run_command_with_timeout("nvidia-smi", NVIDIA_ARGS, timeout).await
    {
        Ok(output) if output.status.success() => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            match parse_nvidia_smi_output(&stdout) {
                Ok(summary) => (CheckStatus::Ok, summary),
                Err(err) => (CheckStatus::Warn, err),
            }
        }
        Ok(output) => {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let msg = stderr.trim();
            if msg.is_empty() {
                (
                    CheckStatus::Warn,
                    format!("nvidia-smi exited with status {}", output.status),
                )
            } else {
                (CheckStatus::Warn, msg.to_string())
            }
        }
        Err(_) => (
            CheckStatus::Warn,
            "nvidia-smi not found (non-NVIDIA or driver unavailable)".to_string(),
        ),
    };

    CheckItem {
        category: "gpu".to_string(),
        name: "nvidia_gpu".to_string(),
        status,
        required: false,
        detail,
        latency_ms: start.elapsed().as_millis() as u64,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_valid_nvidia_smi_csv() {
        let raw = "NVIDIA GeForce RTX 5060 Ti, 16384, 1240, 15144, 572.16\n";
        let parsed = parse_nvidia_smi_output(raw).expect("should parse valid output");
        assert_eq!(
            parsed,
            "NVIDIA GeForce RTX 5060 Ti | VRAM: 1240/16384 MB (Free: 15144 MB) | Driver 572.16"
        );
    }

    #[test]
    fn parse_empty_nvidia_smi_csv_returns_err() {
        assert!(parse_nvidia_smi_output("   \n  ").is_err());
    }

    #[test]
    fn parse_malformed_nvidia_smi_csv_returns_err() {
        assert!(parse_nvidia_smi_output("NVIDIA GPU, not_a_number").is_err());
        assert!(parse_nvidia_smi_output("NVIDIA GPU, abc, 100, 200, 570.00").is_err());
    }
}
