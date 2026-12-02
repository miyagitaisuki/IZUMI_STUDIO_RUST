use std::process::Stdio;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VramInfo {
    pub available: bool,
    pub gpu_name: Option<String>,
    pub total_mb: u64,
    pub used_mb: u64,
    pub free_mb: u64,
}

impl VramInfo {
    pub fn unavailable() -> Self {
        Self {
            available: false,
            gpu_name: None,
            total_mb: 0,
            used_mb: 0,
            free_mb: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvictOutcome {
    Evicted { models_unloaded: usize },
    AlreadyEmpty,
    SkippedUnavailable,
    TimedOut,
}

#[async_trait]
pub trait VramProbe: Send + Sync {
    async fn probe(&self) -> VramInfo;
}

#[async_trait]
pub trait AoiEvictor: Send + Sync {
    async fn evict_all(&self) -> EvictOutcome;
}

pub fn parse_nvidia_smi_vram(stdout: &str) -> Option<VramInfo> {
    let first_line = stdout.lines().find(|line| !line.trim().is_empty())?;
    let parts: Vec<&str> = first_line.split(',').map(str::trim).collect();
    if parts.len() < 4 {
        return None;
    }

    let name = parts[0];
    let total_mb = parts[1].parse::<u64>().ok()?;
    let used_mb = parts[2].parse::<u64>().ok()?;
    let free_mb = parts[3].parse::<u64>().ok()?;

    if name.is_empty() {
        return None;
    }

    Some(VramInfo {
        available: true,
        gpu_name: Some(name.to_string()),
        total_mb,
        used_mb,
        free_mb,
    })
}

pub struct NvidiaSmiProbe {
    timeout_ms: u64,
}

impl NvidiaSmiProbe {
    pub fn new(timeout_ms: u64) -> Self {
        Self { timeout_ms }
    }
}

impl Default for NvidiaSmiProbe {
    fn default() -> Self {
        Self::new(1500)
    }
}

#[async_trait]
impl VramProbe for NvidiaSmiProbe {
    async fn probe(&self) -> VramInfo {
        let mut cmd = Command::new("nvidia-smi");
        cmd.args([
            "--query-gpu=name,memory.total,memory.used,memory.free",
            "--format=csv,noheader,nounits",
        ])
        .stdin(Stdio::null())
        .kill_on_drop(true);

        let wait = Duration::from_millis(self.timeout_ms);
        let timed = tokio::time::timeout(wait, cmd.output()).await;
        match timed {
            Ok(Ok(output)) if output.status.success() => {
                let stdout = String::from_utf8_lossy(&output.stdout);
                parse_nvidia_smi_vram(&stdout).unwrap_or_else(VramInfo::unavailable)
            }
            _ => VramInfo::unavailable(),
        }
    }
}

#[derive(Debug, Deserialize)]
struct OllamaPsResponse {
    #[serde(default)]
    models: Vec<OllamaModelEntry>,
}

#[derive(Debug, Deserialize)]
struct OllamaModelEntry {
    name: String,
}

pub struct OllamaEvictor {
    base_url: String,
    client: reqwest::Client,
    poll_interval: Duration,
    max_wait: Duration,
}

impl OllamaEvictor {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
            poll_interval: Duration::from_millis(500),
            max_wait: Duration::from_secs(5),
        }
    }

    async fn list_loaded_models(&self) -> Result<Vec<String>, reqwest::Error> {
        let url = format!("{}/api/ps", self.base_url);
        let resp = self
            .client
            .get(&url)
            .timeout(Duration::from_millis(1500))
            .send()
            .await?
            .error_for_status()?;
        let parsed: OllamaPsResponse = resp.json().await?;
        Ok(parsed.models.into_iter().map(|m| m.name).collect())
    }
}

#[async_trait]
impl AoiEvictor for OllamaEvictor {
    async fn evict_all(&self) -> EvictOutcome {
        let loaded = match self.list_loaded_models().await {
            Ok(models) => models,
            Err(err) => {
                tracing::warn!(error = %err, "Ollama unavailable during Aoi eviction; continuing");
                return EvictOutcome::SkippedUnavailable;
            }
        };

        if loaded.is_empty() {
            return EvictOutcome::AlreadyEmpty;
        }

        let generate_url = format!("{}/api/generate", self.base_url);
        for model in &loaded {
            let payload = serde_json::json!({
                "model": model,
                "keep_alive": 0
            });
            if let Err(err) = self
                .client
                .post(&generate_url)
                .timeout(Duration::from_secs(3))
                .json(&payload)
                .send()
                .await
            {
                tracing::warn!(model = %model, error = %err, "Failed to send keep_alive=0");
            }
        }

        let deadline = Instant::now() + self.max_wait;
        loop {
            match self.list_loaded_models().await {
                Ok(remaining) if remaining.is_empty() => {
                    return EvictOutcome::Evicted {
                        models_unloaded: loaded.len(),
                    };
                }
                Ok(_) => {}
                Err(err) => {
                    tracing::warn!(error = %err, "Ollama ps poll failed after unload");
                    return EvictOutcome::SkippedUnavailable;
                }
            }

            if Instant::now() >= deadline {
                tracing::warn!("Timed out waiting for Ollama models to unload");
                return EvictOutcome::TimedOut;
            }
            tokio::time::sleep(self.poll_interval).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nvidia_smi_vram_csv() {
        let raw = "NVIDIA GeForce RTX 5060 Ti, 16384, 1200, 15184\r\n";
        let info = parse_nvidia_smi_vram(raw).expect("valid vram csv");
        assert!(info.available);
        assert_eq!(info.gpu_name.as_deref(), Some("NVIDIA GeForce RTX 5060 Ti"));
        assert_eq!(info.total_mb, 16384);
        assert_eq!(info.used_mb, 1200);
        assert_eq!(info.free_mb, 15184);
    }

    #[test]
    fn rejects_invalid_vram_csv() {
        assert_eq!(parse_nvidia_smi_vram(""), None);
        assert_eq!(parse_nvidia_smi_vram("GPU, bad, 0, 0"), None);
    }
}
