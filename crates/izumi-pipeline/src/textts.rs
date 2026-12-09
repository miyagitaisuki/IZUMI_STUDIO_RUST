//! Client có kiểu cho `services/textts` (Chặng 3 · Mục 3.1).
//!
//! Hình dạng dữ liệu theo `services/textts/server.py`:
//! - `GET /api/v1/health` → `{status, default_engine, aivis_connected, ..., version, capabilities}`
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

use crate::clients::{get_with_retry, ClientError, GET_RETRY_BACKOFF};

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
    #[serde(default)]
    pub capabilities: Vec<String>,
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

// ---- Hội thoại và bài học (`/api/v1/dialogue`, `/api/v1/lesson`) ----

/// Cảm xúc của vai (`RoleInput.emotion`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Emotion {
    Neutral,
    Happy,
    Sad,
    Angry,
    Surprised,
}

/// Tốc độ của vai (`RoleInput.speed`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speed {
    Slow,
    Normal,
    Fast,
}

/// Cấu hình một vai (`RoleInput` trong server.py). Mặc định của pydantic: `gain_db = 0`.
/// `serde(default)`: Python chỉ gửi `name` cho vai thường, phần còn lại lấy mặc định như server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct RoleInput {
    pub voice: Option<String>,
    pub character: Option<String>,
    pub name: String,
    pub emotion: Option<Emotion>,
    pub speed: Option<Speed>,
    pub pitch: Option<i32>,
    pub gain_db: f64,
}

impl Default for RoleInput {
    fn default() -> Self {
        Self {
            voice: None,
            character: None,
            name: String::new(),
            emotion: None,
            speed: None,
            pitch: None,
            gain_db: 0.0,
        }
    }
}

/// Một lớp nhạc nền có chỉnh âm lượng riêng (`BgmLayer`). Trường `ref` là từ khoá Rust.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BgmLayer {
    #[serde(rename = "ref")]
    pub reference: String,
    pub db: Option<f64>,
}

/// Phần tử trong danh sách nền: tên thường hoặc lớp có chỉnh âm lượng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BgmItem {
    Name(String),
    Layer(BgmLayer),
}

/// `options.bgm`: một tên, hoặc danh sách (`str | list[str | BgmLayer]`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum BgmSpec {
    One(String),
    Many(Vec<BgmItem>),
}

/// Nhịp đọc (`Timing` trong `core/models.py`, `extra="forbid"`). Mặc định của server.
/// `serde(default)`: thân yêu cầu có thể chỉ gửi vài khóa, phần còn lại lấy mặc định như server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timing {
    pub lead_in_ms: u32,
    pub turn_gap_ms: u32,
    pub same_speaker_gap_ms: u32,
    pub question_gap_ms: u32,
    pub sentence_pause_ms: u32,
    pub comma_pause_scale: f64,
    pub tail_ms: u32,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            lead_in_ms: 2000,
            turn_gap_ms: 600,
            same_speaker_gap_ms: 400,
            question_gap_ms: 200,
            sentence_pause_ms: 500,
            comma_pause_scale: 1.5,
            tail_ms: 2000,
        }
    }
}

/// Định dạng file xuất của bài nghe (`DialogueOptions.format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioContainer {
    Mp3,
    Wav,
}

/// Tuỳ chọn xuất (`DialogueOptions` trong server.py). `Default` đúng mặc định của server.
/// `serde(default)`: thân yêu cầu của Python chỉ gửi các khóa đã đổi, phần còn lại lấy mặc định như server.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DialogueOptions {
    pub format: AudioContainer,
    pub lufs: Option<f64>,
    pub slow: bool,
    pub srt: bool,
    pub worksheet: bool,
    pub role_play: Option<String>,
    pub shadow: bool,
    pub shadow_gap_ms: u32,
    pub bgm: Option<BgmSpec>,
    pub bgm_db: f64,
    pub level: Option<JlptLevel>,
    pub auto_qc: bool,
    pub qc_threshold: f64,
}

impl Default for DialogueOptions {
    fn default() -> Self {
        Self {
            format: AudioContainer::Mp3,
            lufs: Some(-16.0),
            slow: true,
            srt: true,
            worksheet: true,
            role_play: None,
            shadow: false,
            shadow_gap_ms: 1500,
            bgm: None,
            bgm_db: -20.0,
            level: None,
            auto_qc: false,
            qc_threshold: 0.9,
        }
    }
}

/// Body của `POST /api/v1/dialogue` (`DialogueRequest` trong server.py).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DialogueRequest {
    #[serde(default = "default_title")]
    pub title: String,
    pub filename: Option<String>,
    pub script: String,
    #[serde(default = "default_engine")]
    pub engine: String,
    pub roles: Option<BTreeMap<String, RoleInput>>,
    #[serde(default)]
    pub options: DialogueOptions,
    pub timing: Option<Timing>,
}

/// Mặc định của server khi thân yêu cầu không gửi `title`.
fn default_title() -> String {
    "hoi_thoai".to_string()
}

/// Mặc định của server khi thân yêu cầu không gửi `engine`.
fn default_engine() -> String {
    "aivis".to_string()
}

impl DialogueRequest {
    /// Yêu cầu với kịch bản và mặc định của server (`title = "hoi_thoai"`, engine `aivis`).
    pub fn new(script: impl Into<String>) -> Self {
        Self {
            title: "hoi_thoai".to_string(),
            filename: None,
            script: script.into(),
            engine: "aivis".to_string(),
            roles: None,
            options: DialogueOptions::default(),
            timing: None,
        }
    }

    /// Kiểm các ràng buộc `Field(ge=, le=)` của server để lỗi hiện ngay tại client.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(roles) = &self.roles {
            for (key, role) in roles {
                if let Some(p) = role.pitch {
                    check_range(&format!("roles.{key}.pitch"), f64::from(p), -50.0, 50.0)?;
                }
                check_range(&format!("roles.{key}.gain_db"), role.gain_db, -30.0, 12.0)?;
            }
        }
        check_range("options.bgm_db", self.options.bgm_db, -40.0, -6.0)?;
        check_range("options.qc_threshold", self.options.qc_threshold, 0.5, 1.0)?;
        if let Some(BgmSpec::Many(items)) = &self.options.bgm {
            for item in items {
                if let BgmItem::Layer(layer) = item {
                    if let Some(db) = layer.db {
                        check_range(&format!("bgm.{}.db", layer.reference), db, -40.0, -6.0)?;
                    }
                }
            }
        }
        if let Some(t) = &self.timing {
            check_range("timing.comma_pause_scale", t.comma_pause_scale, 0.0, 3.0)?;
        }
        Ok(())
    }
}

fn check_range(name: &str, value: f64, lo: f64, hi: f64) -> Result<(), String> {
    if value.is_finite() && (lo..=hi).contains(&value) {
        Ok(())
    } else {
        Err(format!("{name} phải trong [{lo}, {hi}], nhận {value}"))
    }
}

/// Từ vựng của bài (`VocabItem`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VocabItem {
    pub word: String,
    pub reading: String,
    pub meaning: String,
}

/// Câu hỏi nghe hiểu (`QuestionItem`). `answer` là số thứ tự đáp án, bắt đầu từ 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuestionItem {
    pub question: String,
    pub choices: Vec<String>,
    pub answer: Option<u32>,
    pub explanation: String,
}

/// Body của `POST /api/v1/lesson`: kế thừa `DialogueRequest` và thêm các trường bài học.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonRequest {
    #[serde(flatten)]
    pub base: DialogueRequest,
    pub vocab: Vec<VocabItem>,
    pub questions: Vec<QuestionItem>,
    pub roleplay: bool,
    pub shadowing: bool,
}

impl LessonRequest {
    /// Bài học với kịch bản và mặc định của server (có vai luyện nói và shadowing).
    pub fn new(script: impl Into<String>) -> Self {
        Self {
            base: DialogueRequest::new(script),
            vocab: Vec::new(),
            questions: Vec::new(),
            roleplay: true,
            shadowing: true,
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        self.base.validate()
    }
}

/// Một đoạn trên dòng thời gian (`timeline` trong phản hồi).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimelineItem {
    pub id: String,
    pub role: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
}

/// Nền đã dùng trong bài: đường dẫn file và độ to (`bgm` trong phản hồi).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BgmUsed {
    pub path: String,
    pub db: f64,
}

/// Phản hồi của `GET /api/v1/readings`. `aivis_dict` giữ dạng `Value` vì là từ điển riêng của engine,
/// cần băm nguyên văn vào khóa cache.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TexttsReadings {
    pub ok: bool,
    pub readings: BTreeMap<String, String>,
    #[serde(default)]
    pub aivis_dict: serde_json::Value,
}

/// Body của `POST /api/v1/readings` (`ReadingInput` trong server.py).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddReadingRequest {
    pub word: String,
    pub reading: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accent: Option<u32>,
}

impl AddReadingRequest {
    pub fn validate(&self) -> Result<(), String> {
        if self.word.trim().is_empty() {
            return Err("word không được rỗng".to_string());
        }
        if self.reading.trim().is_empty() {
            return Err("reading không được rỗng".to_string());
        }
        Ok(())
    }
}

/// Phản hồi của `POST /api/v1/readings`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddReadingResponse {
    pub ok: bool,
    pub word: String,
    pub reading: String,
    #[serde(default)]
    pub aivis_synced: bool,
}

/// Phản hồi của `POST /api/v1/dialogue` (`_result` trong server.py).
/// `qc` chỉ có khi bật `options.auto_qc`; giữ dạng `Value` vì báo cáo QC chưa có mô hình riêng.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DialogueResponse {
    pub ok: bool,
    pub title: String,
    pub filename: String,
    pub bgm: Vec<BgmUsed>,
    pub credits: Vec<String>,
    pub folder: String,
    pub duration_s: f64,
    pub line_count: u64,
    pub files: BTreeMap<String, String>,
    pub timeline: Vec<TimelineItem>,
    #[serde(default)]
    pub qc: Option<serde_json::Value>,
}

/// Phản hồi của `POST /api/v1/lesson`: như bài nghe, thêm số từ vựng và số câu hỏi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonResponse {
    pub ok: bool,
    pub title: String,
    pub filename: String,
    pub bgm: Vec<BgmUsed>,
    pub credits: Vec<String>,
    pub folder: String,
    pub duration_s: f64,
    pub line_count: u64,
    pub files: BTreeMap<String, String>,
    pub timeline: Vec<TimelineItem>,
    pub vocab_count: u64,
    pub question_count: u64,
}

const READINGS_PATH: &str = "/api/v1/readings";
const DIALOGUE_PATH: &str = "/api/v1/dialogue";
const LESSON_PATH: &str = "/api/v1/lesson";

pub struct TexttsClient {
    base_url: String,
    client: reqwest::Client,
    retry_backoff: Vec<Duration>,
    get_timeout: Option<Duration>,
}

impl TexttsClient {
    pub fn new(base_url: impl Into<String>) -> Self {
        Self {
            base_url: base_url.into().trim_end_matches('/').to_string(),
            client: reqwest::Client::new(),
            retry_backoff: GET_RETRY_BACKOFF.to_vec(),
            get_timeout: None,
        }
    }

    /// Ghi đè khoảng chờ thử lại GET (test dùng khoảng ngắn để chạy nhanh).
    pub fn with_retry_backoff(mut self, backoff: Vec<Duration>) -> Self {
        self.retry_backoff = backoff;
        self
    }

    /// Ghi đè timeout của mọi GET (test timeout không phải chờ 10–15 s).
    pub fn with_get_timeout(mut self, timeout: Duration) -> Self {
        self.get_timeout = Some(timeout);
        self
    }

    pub async fn health(&self) -> Result<TexttsHealth, ClientError> {
        self.get_json("/api/v1/health", Duration::from_secs(10))
            .await
    }

    pub async fn speakers(&self) -> Result<TexttsSpeakers, ClientError> {
        self.get_json("/api/v1/speakers", Duration::from_secs(15))
            .await
    }

    /// Từ điển cách đọc chữ Hán (`GET /api/v1/readings`). Dùng cho khóa cache tts: đổi từ điển thì khóa đổi.
    pub async fn readings(&self) -> Result<TexttsReadings, ClientError> {
        self.get_json("/api/v1/readings", Duration::from_secs(15))
            .await
    }

    /// Thêm hoặc cập nhật cách đọc một từ chữ Hán (`POST /api/v1/readings`).
    pub async fn add_reading(
        &self,
        req: &AddReadingRequest,
    ) -> Result<AddReadingResponse, ClientError> {
        req.validate()
            .map_err(|reason| ClientError::InvalidRequest {
                endpoint: READINGS_PATH.to_string(),
                reason,
            })?;
        self.post_json(READINGS_PATH, req, Duration::from_secs(20))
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

    /// Sinh âm thanh hội thoại trọn gói. Một bài có thể mất nhiều phút, nên timeout dài.
    pub async fn dialogue(&self, req: &DialogueRequest) -> Result<DialogueResponse, ClientError> {
        req.validate()
            .map_err(|reason| ClientError::InvalidRequest {
                endpoint: DIALOGUE_PATH.to_string(),
                reason,
            })?;
        self.post_json(DIALOGUE_PATH, req, Duration::from_secs(1200))
            .await
    }

    /// Gói bài học: bài nghe, bản chậm, shadowing, đóng vai, từ vựng, câu hỏi, phiếu.
    pub async fn lesson(&self, req: &LessonRequest) -> Result<LessonResponse, ClientError> {
        req.validate()
            .map_err(|reason| ClientError::InvalidRequest {
                endpoint: LESSON_PATH.to_string(),
                reason,
            })?;
        self.post_json(LESSON_PATH, req, Duration::from_secs(1800))
            .await
    }

    async fn get_json<T: for<'de> Deserialize<'de>>(
        &self,
        path: &str,
        timeout: Duration,
    ) -> Result<T, ClientError> {
        let endpoint = format!("{}{}", self.base_url, path);
        // GET có retry giới hạn (xem clients::get_with_retry); POST không đi qua đây.
        let timeout = self.get_timeout.unwrap_or(timeout);
        let resp = get_with_retry(&self.client, &endpoint, timeout, &self.retry_backoff).await?;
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
pub(crate) async fn decode<T: for<'de> Deserialize<'de>>(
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
