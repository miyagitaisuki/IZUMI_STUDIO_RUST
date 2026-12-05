//! Client có kiểu cho `services/textts` (Chặng 3 · Mục 3.1).
//!
//! Hình dạng dữ liệu theo `services/textts/server.py`:
//! - `GET /api/v1/health` → `{status, default_engine, aivis_connected, aivis_url, cache_dir, version}`
//! - `GET /api/v1/speakers` → `{ok, engine, speakers: [{value, label}]}` (chỉ giọng "ノーマル")
//! - `POST /api/v1/assemble` → `AssembleRequest` / `{ok, filename, folder, duration_s, files, marks}`
//! - `POST /api/v1/check-audio` → `CheckAudioRequest` / `{ok, checked, suspicious, results}`
//!
//! Trường thừa trong phản hồi bị bỏ qua (serde mặc định), nên textts thêm trường mới không làm client vỡ.
//! Trường thiếu hoặc sai kiểu thì báo `ClientError::InvalidResponse`, không đoán giá trị.
//! Yêu cầu sai luật (vd. `segments` rỗng) bị chặn ở phía client bằng `ClientError::InvalidRequest`, không gửi đi.
//! Tên trường của request được ghim vào `server.py` bằng test drift (`tests/textts_write.rs`).

use std::collections::BTreeMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::clients::ClientError;

const ASSEMBLE_PATH: &str = "/api/v1/assemble";
const CHECK_AUDIO_PATH: &str = "/api/v1/check-audio";

/// Giới hạn của server (`AssembleRequest.segments`: `min_length=1, max_length=2000`).
pub const ASSEMBLE_MAX_SEGMENTS: usize = 2000;
/// Giới hạn của server (`AssembleSegment.ms`: `le=600_000`).
pub const ASSEMBLE_MAX_PAUSE_MS: u32 = 600_000;

/// Phản hồi của `GET /api/v1/health`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TexttsHealth {
    pub status: String,
    pub default_engine: String,
    pub aivis_connected: bool,
    pub aivis_url: String,
    pub version: String,
}

/// Một giọng đọc: `value` là mã style của AivisSpeech, `label` là tên hiển thị.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VoiceOption {
    pub value: String,
    pub label: String,
}

/// Phản hồi của `GET /api/v1/speakers`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TexttsSpeakers {
    pub ok: bool,
    pub engine: String,
    pub speakers: Vec<VoiceOption>,
}

/// Loại đoạn của `assemble`: `type` trong server.py.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SegmentKind {
    /// Đọc chữ bằng engine.
    Speech,
    /// File âm thanh có sẵn, gửi kèm base64.
    Audio,
    /// Khoảng lặng `ms`.
    Pause,
}

/// Định dạng file của đoạn `audio` (server nhận bốn định dạng này).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SegmentFormat {
    Mp3,
    Wav,
    Ogg,
    M4a,
}

/// Định dạng file xuất của `assemble` (server chỉ nhận `mp3` hoặc `wav`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    Mp3,
    Wav,
}

/// Trình độ JLPT của `assemble` (`level`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum JlptLevel {
    N5,
    N4,
    N3,
    N2,
    N1,
}

/// Một đoạn của `POST /api/v1/assemble` (`AssembleSegment` trong server.py).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssembleSegment {
    #[serde(rename = "type")]
    pub kind: SegmentKind,
    pub text: String,
    pub voice: Option<String>,
    pub audio_b64: String,
    pub format: SegmentFormat,
    pub ms: u32,
}

impl AssembleSegment {
    /// Đoạn đọc chữ bằng giọng mặc định của yêu cầu (`voice = None`).
    pub fn speech(text: impl Into<String>) -> Self {
        Self {
            kind: SegmentKind::Speech,
            text: text.into(),
            voice: None,
            audio_b64: String::new(),
            format: SegmentFormat::Mp3,
            ms: 0,
        }
    }

    /// Khoảng lặng `ms` mili-giây.
    pub fn pause(ms: u32) -> Self {
        Self {
            kind: SegmentKind::Pause,
            text: String::new(),
            voice: None,
            audio_b64: String::new(),
            format: SegmentFormat::Mp3,
            ms,
        }
    }
}

/// Body của `POST /api/v1/assemble` (`AssembleRequest` trong server.py).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssembleRequest {
    pub filename: String,
    pub engine: String,
    pub voice: Option<String>,
    pub segments: Vec<AssembleSegment>,
    pub format: OutputFormat,
    pub lufs: Option<f64>,
    pub level: Option<JlptLevel>,
}

impl AssembleRequest {
    /// Kiểm các luật server kiểm bằng pydantic, để lỗi hiện ngay tại client.
    pub fn validate(&self) -> Result<(), String> {
        if self.segments.is_empty() {
            return Err("segments phải có ít nhất 1 đoạn".to_string());
        }
        if self.segments.len() > ASSEMBLE_MAX_SEGMENTS {
            return Err(format!(
                "segments tối đa {ASSEMBLE_MAX_SEGMENTS} đoạn, nhận {}",
                self.segments.len()
            ));
        }
        for (i, seg) in self.segments.iter().enumerate() {
            if seg.ms > ASSEMBLE_MAX_PAUSE_MS {
                return Err(format!(
                    "đoạn {}: ms tối đa {ASSEMBLE_MAX_PAUSE_MS}, nhận {}",
                    i + 1,
                    seg.ms
                ));
            }
        }
        Ok(())
    }
}

/// Phản hồi của `POST /api/v1/assemble`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AssembleResponse {
    pub ok: bool,
    pub filename: String,
    pub folder: String,
    pub duration_s: f64,
    /// Đường dẫn và URL của các file xuất (server trả toàn chuỗi).
    pub files: BTreeMap<String, String>,
    /// Thời điểm bắt đầu của từng đoạn, mili-giây.
    pub marks: Vec<u64>,
}

/// Body của `POST /api/v1/check-audio` (`CheckAudioRequest` trong server.py).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckAudioRequest {
    pub script: String,
    pub engine: String,
    /// Cấu hình vai (`dict[str, RoleInput]`). Để `Value` vì client chưa mô hình hoá vai.
    pub roles: Option<serde_json::Value>,
    pub threshold: f64,
}

impl CheckAudioRequest {
    /// `threshold` server chỉ nhận trong [0.5, 1.0].
    pub fn validate(&self) -> Result<(), String> {
        if !(0.5..=1.0).contains(&self.threshold) {
            return Err(format!(
                "threshold phải trong [0.5, 1.0], nhận {}",
                self.threshold
            ));
        }
        Ok(())
    }
}

/// Kết quả so một câu: `heard` là lời nghe lại, `score` là độ khớp.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LineCheck {
    pub id: String,
    pub display: String,
    pub heard: String,
    pub score: f64,
    pub ok: bool,
}

/// Phản hồi của `POST /api/v1/check-audio`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckAudioResponse {
    pub ok: bool,
    pub checked: u64,
    pub suspicious: Vec<LineCheck>,
    pub results: Vec<LineCheck>,
}

pub struct TexttsClient {
    base_url: String,
    client: reqwest::Client,
}

impl TexttsClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
        }
    }

    pub async fn health(&self) -> Result<TexttsHealth, ClientError> {
        self.get_json("/api/v1/health", Duration::from_secs(10))
            .await
    }

    pub async fn speakers(&self) -> Result<TexttsSpeakers, ClientError> {
        self.get_json("/api/v1/speakers", Duration::from_secs(15))
            .await
    }

    /// Ghép nhiều đoạn thành một file. Có thể mất vài phút khi phải đọc nhiều đoạn.
    pub async fn assemble(&self, req: &AssembleRequest) -> Result<AssembleResponse, ClientError> {
        req.validate()
            .map_err(|reason| ClientError::InvalidRequest {
                endpoint: ASSEMBLE_PATH.to_string(),
                reason,
            })?;
        self.post_json(ASSEMBLE_PATH, req, Duration::from_secs(600))
            .await
    }

    /// Nghe lại từng câu và so với kịch bản.
    pub async fn check_audio(
        &self,
        req: &CheckAudioRequest,
    ) -> Result<CheckAudioResponse, ClientError> {
        req.validate()
            .map_err(|reason| ClientError::InvalidRequest {
                endpoint: CHECK_AUDIO_PATH.to_string(),
                reason,
            })?;
        self.post_json(CHECK_AUDIO_PATH, req, Duration::from_secs(600))
            .await
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        timeout: Duration,
    ) -> Result<T, ClientError> {
        let endpoint = format!("{}{}", self.base_url, path);
        let resp = self
            .client
            .get(&endpoint)
            .timeout(timeout)
            .send()
            .await
            .map_err(|source| ClientError::Http {
                endpoint: endpoint.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; endpoint còn dùng ở nhánh Status/InvalidResponse
                source,
            })?;
        decode(endpoint, resp).await
    }

    async fn post_json<B: Serialize, T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        body: &B,
        timeout: Duration,
    ) -> Result<T, ClientError> {
        let endpoint = format!("{}{}", self.base_url, path);
        let resp = self
            .client
            .post(&endpoint)
            .timeout(timeout)
            .json(body)
            .send()
            .await
            .map_err(|source| ClientError::Http {
                endpoint: endpoint.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; endpoint còn dùng ở nhánh Status/InvalidResponse
                source,
            })?;
        decode(endpoint, resp).await
    }
}

/// Đọc phản hồi: lỗi HTTP thành `Status` (kèm thân lỗi), JSON sai thành `InvalidResponse`.
async fn decode<T: for<'de> Deserialize<'de>>(
    endpoint: String,
    resp: reqwest::Response,
) -> Result<T, ClientError> {
    let status = resp.status();
    let body = resp.text().await.map_err(|source| ClientError::Http {
        endpoint: endpoint.clone(), // CLONE_REASON: closure map_err chỉ chạy ở đường lỗi; endpoint còn dùng ở nhánh parse
        source,
    })?;
    if !status.is_success() {
        return Err(ClientError::Status {
            endpoint,
            status: status.as_u16(),
            body,
        });
    }
    serde_json::from_str::<T>(&body).map_err(|err| ClientError::InvalidResponse {
        endpoint,
        reason: err.to_string(),
    })
}
