//! YouTube and Facebook video publishing with mandatory QC + Human Approval Gate.
//!
//! Ports `apps/opencut/scripts/publish_youtube.py` and `publish_facebook.py` to Rust.
//! Enforces fail-closed human approval: no upload endpoint can execute unless
//! [`PublishApproval`] certifies both `qc_passed == true` and explicit human sign-off.

use std::collections::BTreeSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use chrono::{DateTime, Utc};
use reqwest::header::{CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, LOCATION};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use thiserror::Error;

const DEFAULT_YOUTUBE_BASE: &str = "https://www.googleapis.com";
const DEFAULT_GRAPH_BASE: &str = "https://graph.facebook.com/v21.0";
const MIN_FB_SCHEDULE_LEAD_SECS: i64 = 10 * 60;
/// Chunk size (8 MiB, multiple of 256 KiB) for resumable disk-streaming video uploads.
const RESUMABLE_CHUNK_BYTES: usize = 8 * 1024 * 1024;

/// Errors returned by publish validation, approval gating, and platform API calls.
#[derive(Debug, Error)]
pub enum PublishError {
    /// Refused to publish because automated video/audio QC did not pass.
    #[error("từ chối đăng: bài chưa đạt QC (qc_passed=false)")]
    QcNotPassed,

    /// Refused to publish because explicit human approval is missing.
    #[error("từ chối đăng: bắt buộc có xác nhận duyệt từ thầy trước khi đăng")]
    HumanApprovalRequired,

    /// Description, schedule timestamp, or input validation error.
    #[error("dữ liệu đăng không hợp lệ: {0}")]
    Validation(String),

    /// Filesystem I/O failure.
    #[error("lỗi I/O: {0}")]
    Io(#[from] std::io::Error),

    /// JSON parse or serialization failure.
    #[error("lỗi JSON: {0}")]
    Json(#[from] serde_json::Error),

    /// HTTP transport failure.
    #[error("lỗi HTTP: {0}")]
    Http(#[from] reqwest::Error),

    /// Non-2xx response from YouTube or Facebook API.
    #[error("lỗi API {platform} ({status}): {body}")]
    Api {
        platform: &'static str,
        status: u16,
        body: String,
    },
}

/// Fail-closed approval record required before any real publish upload can run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishApproval {
    /// Must be `true` (automated QC passed with 0 errors).
    pub qc_passed: bool,
    /// Must be `true` (human explicitly clicked Approve / Publish).
    pub human_approved: bool,
    /// Identifier of the human approver (must be non-empty).
    pub approved_by: String,
    /// Optional ISO-8601 timestamp when approval was granted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approved_at: Option<String>,
}

/// Verifies that both automated QC and explicit human sign-off are present.
///
/// # Errors
///
/// Returns [`PublishError::QcNotPassed`] or [`PublishError::HumanApprovalRequired`].
pub fn verify_publish_gate(approval: &PublishApproval) -> Result<(), PublishError> {
    if !approval.qc_passed {
        return Err(PublishError::QcNotPassed);
    }
    if !approval.human_approved || approval.approved_by.trim().is_empty() {
        return Err(PublishError::HumanApprovalRequired);
    }
    Ok(())
}

/// Supported publish platforms.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PublishTarget {
    Youtube,
    Facebook,
}

/// Resolves a deduplicated list of publish targets, defaulting to `[Youtube]` when empty.
#[must_use]
pub fn resolve_publish_targets(raw: &[&str]) -> Vec<PublishTarget> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for item in raw {
        for part in item.split(',') {
            let target = match part.trim().to_ascii_lowercase().as_str() {
                "youtube" | "yt" => Some(PublishTarget::Youtube),
                "facebook" | "fb" => Some(PublishTarget::Facebook),
                _ => None,
            };
            if let Some(t) = target {
                let key = match t {
                    PublishTarget::Youtube => 0u8,
                    PublishTarget::Facebook => 1u8,
                };
                if seen.insert(key) {
                    out.push(t);
                }
            }
        }
    }
    if out.is_empty() {
        out.push(PublishTarget::Youtube);
    }
    out
}

/// Validates a YouTube description against long-form or Shorts editorial requirements.
#[must_use]
pub fn validate_description(desc: &str, is_short: bool) -> Vec<String> {
    let mut errs = Vec::new();
    let trimmed = desc.trim();
    if trimmed.is_empty() {
        errs.push("mô tả trống".to_string());
        return errs;
    }
    if !trimmed.contains("Giấy phép và ghi công") {
        errs.push("thiếu mục 'Giấy phép và ghi công'".to_string());
    }
    if !is_short {
        if !trimmed.contains("Cách học hiệu quả") {
            errs.push("thiếu mục 'Cách học hiệu quả'".to_string());
        }
        if !trimmed.contains("Những việc không nên làm") {
            errs.push("thiếu mục 'Những việc không nên làm'".to_string());
        }
    }
    errs
}

/// Parses an ISO-8601 YouTube duration (e.g. `"PT4M09S"`) into `(total_seconds, "M:SS")`.
#[must_use]
pub fn parse_iso_duration(iso: &str) -> (u64, String) {
    let body = iso
        .strip_prefix("PT")
        .or_else(|| iso.strip_prefix("pt"))
        .unwrap_or("");
    let mut hours = 0u64;
    let mut mins = 0u64;
    let mut secs = 0u64;
    let mut num = 0u64;

    for ch in body.chars() {
        if let Some(d) = ch.to_digit(10) {
            num = num.saturating_mul(10).saturating_add(u64::from(d));
        } else {
            match ch.to_ascii_uppercase() {
                'H' => hours = num,
                'M' => mins = num,
                'S' => secs = num,
                _ => {}
            }
            num = 0;
        }
    }
    let total = hours * 3600 + mins * 60 + secs;
    let formatted = if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}")
    } else {
        format!("{mins}:{secs:02}")
    };
    (total, formatted)
}

/// Extracts YouTube chapter timestamps from a `*.markers.json` file, preferring a non-`intro`
/// label at timestamp `0.0`.
///
/// # Errors
///
/// Returns [`PublishError::Io`] or [`PublishError::Json`] if the markers file cannot be read.
pub fn chapters_from_markers(markers_path: &Path) -> Result<Vec<(f64, String)>, PublishError> {
    let raw = fs::read_to_string(markers_path)?;
    let items: Vec<Value> = serde_json::from_str(&raw)?;
    let mut out: Vec<(f64, String)> = Vec::new();
    for item in items {
        let Some(t) = item.get("time").and_then(Value::as_f64) else {
            continue;
        };
        let label = item
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_string();
        if label.is_empty() {
            continue;
        }
        if t.abs() < 1e-6 {
            if let Some(first) = out.first_mut().filter(|(ft, _)| ft.abs() < 1e-6) {
                if first.1.eq_ignore_ascii_case("intro") && !label.eq_ignore_ascii_case("intro") {
                    first.1 = label;
                }
                continue;
            }
        }
        out.push((t, label));
    }
    Ok(out)
}

/// Resolves the OAuth token file path for a YouTube account (`"viet"` inherits `legacy_path`).
#[must_use]
pub fn token_path_for(account: &str, legacy_path: &Path, token_dir: &Path) -> PathBuf {
    let clean = account.trim().to_ascii_lowercase();
    if (clean.is_empty() || clean == "viet") && legacy_path.is_file() {
        return legacy_path.to_path_buf();
    }
    token_dir.join(format!("{clean}.json"))
}

/// Validates a Facebook `publish_at` ISO-8601 timestamp (must be at least 10 minutes ahead).
///
/// # Errors
///
/// Returns [`PublishError::Validation`] if the timestamp is invalid or too soon.
pub fn parse_facebook_publish_at(iso: &str, now: DateTime<Utc>) -> Result<i64, PublishError> {
    let dt = DateTime::parse_from_rfc3339(iso.trim())
        .map_err(|e| PublishError::Validation(format!("thời gian publish_at không hợp lệ: {e}")))?
        .with_timezone(&Utc);
    let ts = dt.timestamp();
    if ts < now.timestamp() + MIN_FB_SCHEDULE_LEAD_SECS {
        return Err(PublishError::Validation(
            "Facebook yêu cầu scheduled_publish_time cách hiện tại ít nhất 10 phút".to_string(),
        ));
    }
    Ok(ts)
}

/// Converts a YouTube description into a clean Facebook Video / Reel caption.
#[must_use]
pub fn format_facebook_caption(
    title: &str,
    yt_desc: &str,
    is_short: bool,
    chapters: &[(f64, String)],
) -> String {
    let mut parts = Vec::new();
    let header_icon = if is_short { "⚡" } else { "🇯🇵" };
    parts.push(format!("{header_icon} {}", title.trim()));

    let mut body_lines = Vec::new();
    let mut tips = Vec::new();
    let mut in_tips = false;
    let mut stop_section = false;

    for raw_line in yt_desc.lines() {
        let line = raw_line.trim();
        if line.contains("Những việc không nên làm") || line.contains("Giấy phép và ghi công")
        {
            stop_section = true;
            in_tips = false;
            continue;
        }
        if stop_section {
            continue;
        }
        if line == title.trim() {
            continue;
        }
        if line.contains("đăng ký kênh") || line.starts_with("Dự án:") {
            continue;
        }
        if line.starts_with("Cách học hiệu quả") {
            in_tips = true;
            continue;
        }
        if in_tips {
            if line.is_empty() {
                in_tips = false;
            } else {
                tips.push(line.to_string());
            }
            continue;
        }
        if !line.is_empty() {
            body_lines.push(line.to_string());
        }
    }

    if !body_lines.is_empty() {
        parts.push(body_lines.join("\n"));
    }
    if !tips.is_empty() {
        parts.push(format!("💡 Mẹo học nhanh:\n{}", tips.join("\n")));
    }

    let valid_chapters: Vec<String> = chapters
        .iter()
        .filter(|(_, lbl)| !lbl.eq_ignore_ascii_case("outro"))
        .map(|(t, lbl)| {
            let secs = (*t).max(0.0).round() as u64;
            format!("{}:{:02} {}", secs / 60, secs % 60, lbl)
        })
        .collect();
    if !is_short && !valid_chapters.is_empty() {
        parts.push(format!(
            "⏱ Nội dung bài học:\n{}",
            valid_chapters.join("\n")
        ));
    }

    let tags = if is_short {
        "#ReelsTiengNhat #HocTiengNhat #TiengNhatOnline"
    } else if title.contains("Minna") || yt_desc.contains("Minna") {
        "#MinnaNoNihongo #HocTiengNhat #TiengNhatOnline"
    } else {
        "#HocTiengNhat #TiengNhatOnline #JLPT"
    };
    parts.push(tags.to_string());
    parts.join("\n\n")
}

/// Request payload for updating an existing YouTube video's metadata/schedule.
#[derive(Debug, Clone)]
pub struct YouTubeUpdateRequest {
    pub video_id: String,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub category_id: String,
    pub privacy_status: String,
    pub publish_at: Option<String>,
    pub clear_schedule: bool,
}

pub struct YouTubeUploadRequest {
    pub video_path: PathBuf,
    pub title: String,
    pub description: String,
    pub tags: Vec<String>,
    pub category_id: String,
    pub privacy_status: String,
    pub publish_at: Option<String>,
    pub is_short: bool,
}

/// YouTube Data API v3 client with fail-closed approval gating.
pub struct YouTubeClient {
    access_token: String,
    api_base: String,
    client: reqwest::Client,
}

impl YouTubeClient {
    /// Creates a new [`YouTubeClient`] using an OAuth2 access token.
    #[must_use]
    pub fn new(access_token: impl Into<String>) -> Self {
        Self {
            access_token: access_token.into(),
            api_base: DEFAULT_YOUTUBE_BASE.to_string(),
            client: no_redirect_client(),
        }
    }

    /// Overrides the API origin (for mock tests).
    #[must_use]
    pub fn with_api_base(mut self, base: impl Into<String>) -> Self {
        self.api_base = base.into().trim_end_matches('/').to_string();
        self
    }

    /// Uploads a video to YouTube ONLY after [`verify_publish_gate`] and description validation.
    ///
    /// # Errors
    ///
    /// Returns [`PublishError::QcNotPassed`], [`PublishError::HumanApprovalRequired`],
    /// [`PublishError::Validation`], or API/IO errors.
    pub async fn upload_video_gated(
        &self,
        approval: &PublishApproval,
        req: &YouTubeUploadRequest,
    ) -> Result<String, PublishError> {
        verify_publish_gate(approval)?;
        let desc_errs = validate_description(&req.description, req.is_short);
        if !desc_errs.is_empty() {
            return Err(PublishError::Validation(desc_errs.join("; ")));
        }

        let total_len = fs::metadata(&req.video_path)?.len();
        if total_len == 0 {
            return Err(PublishError::Validation(
                "file video rỗng (0 byte)".to_string(),
            ));
        }
        let upload_started = Instant::now();

        let mut status_obj = Map::new();
        status_obj.insert("privacyStatus".to_string(), json!(req.privacy_status));
        if let Some(ref pub_at) = req.publish_at {
            status_obj.insert("publishAt".to_string(), json!(pub_at));
        }
        let body = json!({
            "snippet": {
                "title": req.title,
                "description": req.description,
                "tags": req.tags,
                "categoryId": req.category_id,
            },
            "status": Value::Object(status_obj),
        });

        let init_url = format!(
            "{}/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status",
            self.api_base
        );
        let init_resp = self
            .client
            .post(&init_url)
            .bearer_auth(&self.access_token)
            .header("X-Upload-Content-Type", "video/mp4")
            .header("X-Upload-Content-Length", total_len.to_string())
            .timeout(Duration::from_secs(30))
            .json(&body)
            .send()
            .await?;
        let init_status = init_resp.status().as_u16();
        if !(200..300).contains(&init_status) {
            let err_body = init_resp.text().await.unwrap_or_default();
            return Err(PublishError::Api {
                platform: "youtube",
                status: init_status,
                body: err_body,
            });
        }
        let upload_uri = init_resp
            .headers()
            .get(LOCATION)
            .and_then(|v| v.to_str().ok())
            .ok_or_else(|| PublishError::Api {
                platform: "youtube",
                status: 500,
                body: "missing Location header from YouTube resumable init".to_string(),
            })?
            .to_string();

        let mut offset: u64 = 0;
        let mut final_body = String::new();
        while offset < total_len {
            let remaining = total_len - offset;
            let to_read = usize::try_from(remaining.min(RESUMABLE_CHUNK_BYTES as u64))
                .unwrap_or(RESUMABLE_CHUNK_BYTES);
            // CLONE_REASON: owned PathBuf moved into tokio::task::spawn_blocking
            let chunk = read_file_chunk_async(req.video_path.clone(), offset, to_read).await?;
            if chunk.is_empty() {
                return Err(PublishError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "file video bị cắt ngắn trong khi tải lên",
                )));
            }
            let chunk_len = chunk.len() as u64;
            let end = offset + chunk_len - 1;
            let is_last = offset + chunk_len >= total_len;
            let range_hdr = format!("bytes {offset}-{end}/{total_len}");
            let put_resp = self
                .client
                .put(&upload_uri)
                .header(CONTENT_TYPE, "video/mp4")
                .header(CONTENT_LENGTH, chunk_len.to_string())
                .header(CONTENT_RANGE, range_hdr)
                .timeout(Duration::from_secs(300))
                .body(chunk)
                .send()
                .await?;
            let put_status = put_resp.status().as_u16();
            let put_text = put_resp.text().await.unwrap_or_default();
            if is_last {
                if !(200..300).contains(&put_status) {
                    return Err(PublishError::Api {
                        platform: "youtube",
                        status: put_status,
                        body: put_text,
                    });
                }
                final_body = put_text;
            } else if put_status != 308 && !(200..300).contains(&put_status) {
                return Err(PublishError::Api {
                    platform: "youtube",
                    status: put_status,
                    body: put_text,
                });
            }
            offset += chunk_len;
        }
        let put_text = final_body;
        let parsed: Value = serde_json::from_str(&put_text)?;
        let video_id = parsed
            .get("id")
            .and_then(Value::as_str)
            .map(ToString::to_string)
            .ok_or_else(|| PublishError::Api {
                platform: "youtube",
                status: 500,
                body: "YouTube upload response missing video id".to_string(),
            })?;
        let duration_ms = u64::try_from(upload_started.elapsed().as_millis()).unwrap_or(u64::MAX);
        tracing::info!(
            target: "izumi_sync::upload",
            platform = "youtube",
            video_id = %video_id,
            output_bytes = total_len,
            duration_ms,
            privacy = %req.privacy_status,
            "youtube upload completed"
        );
        Ok(video_id)
    }

    /// Updates video snippet/status metadata, optionally clearing `publishAt`.
    ///
    /// # Errors
    ///
    /// Returns [`PublishError::Api`] or [`PublishError::Http`] on failure.
    pub async fn update_video_full(
        &self,
        req: &YouTubeUpdateRequest,
    ) -> Result<Value, PublishError> {
        let mut status = Map::new();
        status.insert("privacyStatus".to_string(), json!(req.privacy_status));
        if !req.clear_schedule {
            if let Some(ref pub_at) = req.publish_at {
                status.insert("publishAt".to_string(), json!(pub_at));
            }
        }
        let payload = json!({
            "id": req.video_id,
            "snippet": {
                "title": req.title,
                "description": req.description,
                "tags": req.tags,
                "categoryId": req.category_id,
            },
            "status": Value::Object(status),
        });
        let url = format!("{}/youtube/v3/videos?part=snippet,status", self.api_base);
        let resp = self
            .client
            .put(&url)
            .bearer_auth(&self.access_token)
            .timeout(Duration::from_secs(30))
            .json(&payload)
            .send()
            .await?;
        parse_api_json("youtube", resp).await
    }

    /// Deletes a YouTube video by ID.
    ///
    /// # Errors
    ///
    /// Returns [`PublishError::Api`] or [`PublishError::Http`] on failure.
    pub async fn delete_video(&self, video_id: &str) -> Result<(), PublishError> {
        let url = format!("{}/youtube/v3/videos?id={video_id}", self.api_base);
        let resp = self
            .client
            .delete(&url)
            .bearer_auth(&self.access_token)
            .timeout(Duration::from_secs(30))
            .send()
            .await?;
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            Ok(())
        } else {
            let body = resp.text().await.unwrap_or_default();
            Err(PublishError::Api {
                platform: "youtube",
                status,
                body,
            })
        }
    }
}

/// Facebook Graph API v21.0 client with fail-closed approval gating.
pub struct FacebookClient {
    page_id: String,
    access_token: String,
    graph_base: String,
    client: reqwest::Client,
}

impl FacebookClient {
    /// Creates a new [`FacebookClient`] for a Page ID and Page access token.
    #[must_use]
    pub fn new(page_id: impl Into<String>, access_token: impl Into<String>) -> Self {
        Self {
            page_id: page_id.into(),
            access_token: access_token.into(),
            graph_base: DEFAULT_GRAPH_BASE.to_string(),
            client: no_redirect_client(),
        }
    }

    /// Overrides the Graph API base URL (for mock tests).
    #[must_use]
    pub fn with_graph_base(mut self, base: impl Into<String>) -> Self {
        self.graph_base = base.into().trim_end_matches('/').to_string();
        self
    }

    /// Verifies the Page access token by querying `GET /{page_id}?fields=id,name`.
    ///
    /// # Errors
    ///
    /// Returns [`PublishError::Api`] or [`PublishError::Http`] if invalid.
    pub async fn verify_page_token(&self) -> Result<Value, PublishError> {
        let url = format!(
            "{}/{}?fields=id,name&access_token={}",
            self.graph_base, self.page_id, self.access_token
        );
        let resp = self
            .client
            .get(&url)
            .timeout(Duration::from_secs(15))
            .send()
            .await?;
        parse_api_json("facebook", resp).await
    }

    /// Uploads a long-form video to Facebook Page using Graph API 3-phase resumable upload
    /// (`start` -> `transfer` -> `finish`) ONLY after [`verify_publish_gate`].
    ///
    /// # Errors
    ///
    /// Returns [`PublishError`] on failed approval gate, I/O, or Graph API error.
    pub async fn upload_video_resumable_gated(
        &self,
        approval: &PublishApproval,
        video_path: &Path,
        title: &str,
        description: &str,
        published: bool,
    ) -> Result<String, PublishError> {
        verify_publish_gate(approval)?;
        let total_len = fs::metadata(video_path)?.len();
        if total_len == 0 {
            return Err(PublishError::Validation(
                "file video rỗng (0 byte)".to_string(),
            ));
        }
        let url = format!("{}/{}/videos", self.graph_base, self.page_id);

        // Phase 1: start
        let total_str = total_len.to_string();
        let start_resp = self
            .client
            .post(&url)
            .timeout(Duration::from_secs(60))
            .form(&[
                ("access_token", self.access_token.as_str()),
                ("upload_phase", "start"),
                ("file_size", total_str.as_str()),
            ])
            .send()
            .await?;
        let start_json = parse_api_json("facebook", start_resp).await?;
        let session_id = start_json
            .get("upload_session_id")
            .and_then(Value::as_str)
            .ok_or_else(|| PublishError::Api {
                platform: "facebook",
                status: 500,
                body: "missing upload_session_id".to_string(),
            })?
            .to_string();
        let video_id = start_json
            .get("video_id")
            .and_then(Value::as_str)
            .ok_or_else(|| PublishError::Api {
                platform: "facebook",
                status: 500,
                body: "missing video_id".to_string(),
            })?
            .to_string();

        // Phase 2: transfer (stream chunks from disk, max 8 MiB per request)
        let mut offset = parse_fb_offset(&start_json, "start_offset").unwrap_or(0);
        let mut end_offset = parse_fb_offset(&start_json, "end_offset")
            .unwrap_or_else(|| total_len.min(RESUMABLE_CHUNK_BYTES as u64));
        while offset < total_len {
            let raw_win = end_offset.saturating_sub(offset);
            let window = if raw_win == 0 {
                RESUMABLE_CHUNK_BYTES as u64
            } else {
                raw_win.min(RESUMABLE_CHUNK_BYTES as u64)
            };
            let remaining = total_len - offset;
            let to_read = usize::try_from(window.min(remaining)).unwrap_or(RESUMABLE_CHUNK_BYTES);
            let chunk = read_file_chunk_async(video_path.to_path_buf(), offset, to_read).await?;
            if chunk.is_empty() {
                return Err(PublishError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "file video bị cắt ngắn trong khi tải lên Facebook",
                )));
            }
            let offset_str = offset.to_string();
            let (boundary, mp_body) = build_multipart(
                &[
                    ("access_token", self.access_token.as_str()),
                    ("upload_phase", "transfer"),
                    ("upload_session_id", session_id.as_str()),
                    ("start_offset", offset_str.as_str()),
                ],
                Some((
                    "video_file_chunk",
                    "chunk.mp4",
                    "application/octet-stream",
                    &chunk,
                )),
            );
            let tx_resp = self
                .client
                .post(&url)
                .header(
                    CONTENT_TYPE,
                    format!("multipart/form-data; boundary={boundary}"),
                )
                .timeout(Duration::from_secs(180))
                .body(mp_body)
                .send()
                .await?;
            let tx_json = parse_api_json("facebook", tx_resp).await?;
            let chunk_len = chunk.len() as u64;
            match (
                parse_fb_offset(&tx_json, "start_offset"),
                parse_fb_offset(&tx_json, "end_offset"),
            ) {
                (Some(next_start), Some(next_end)) if next_start > offset => {
                    offset = next_start;
                    end_offset = next_end;
                }
                (None, None) => {
                    offset += chunk_len;
                    end_offset = offset
                        .saturating_add(RESUMABLE_CHUNK_BYTES as u64)
                        .min(total_len);
                }
                _ => {
                    return Err(PublishError::Api {
                        platform: "facebook",
                        status: 500,
                        body: format!("Facebook transfer offset did not advance: {tx_json}"),
                    });
                }
            }
        }

        // Phase 3: finish
        let pub_flag = if published { "true" } else { "false" };
        let fin_resp = self
            .client
            .post(&url)
            .timeout(Duration::from_secs(60))
            .form(&[
                ("access_token", self.access_token.as_str()),
                ("upload_phase", "finish"),
                ("upload_session_id", session_id.as_str()),
                ("title", title),
                ("description", description),
                ("published", pub_flag),
            ])
            .send()
            .await?;
        let _ = parse_api_json("facebook", fin_resp).await?;
        tracing::info!(
            target: "izumi_sync::upload",
            platform = "facebook",
            video_id = %video_id,
            published,
            "facebook upload completed"
        );
        Ok(video_id)
    }

    /// Uploads an `.srt` caption file using `application/octet-stream` and `<stem>.<locale>.srt`.
    ///
    /// # Errors
    ///
    /// Returns [`PublishError`] on I/O or Graph API failure.
    pub async fn upload_caption(
        &self,
        video_id: &str,
        srt_path: &Path,
        locale: &str,
    ) -> Result<Value, PublishError> {
        let bytes = fs::read(srt_path)?;
        let stem = srt_path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "caption".to_string());
        let filename = format!("{stem}.{locale}.srt");
        let (boundary, mp_body) = build_multipart(
            &[("access_token", self.access_token.as_str())],
            Some((
                "captions_file",
                &filename,
                "application/octet-stream",
                &bytes,
            )),
        );
        let url = format!("{}/{video_id}/captions", self.graph_base);
        let resp = self
            .client
            .post(&url)
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .timeout(Duration::from_secs(60))
            .body(mp_body)
            .send()
            .await?;
        parse_api_json("facebook", resp).await
    }

    /// Posts a comment containing the YouTube link onto a published Facebook video.
    ///
    /// # Errors
    ///
    /// Returns [`PublishError`] on Graph API failure.
    pub async fn comment_youtube_link(
        &self,
        video_id: &str,
        youtube_url: &str,
    ) -> Result<Value, PublishError> {
        let msg = format!("Xem bản đầy đủ trên YouTube: {youtube_url}");
        let url = format!("{}/{video_id}/comments", self.graph_base);
        let resp = self
            .client
            .post(&url)
            .timeout(Duration::from_secs(30))
            .form(&[
                ("access_token", self.access_token.as_str()),
                ("message", msg.as_str()),
            ])
            .send()
            .await?;
        parse_api_json("facebook", resp).await
    }
}

fn parse_fb_offset(val: &Value, key: &str) -> Option<u64> {
    let field = val.get(key)?;
    field
        .as_u64()
        .or_else(|| field.as_str().and_then(|s| s.parse::<u64>().ok()))
}

async fn read_file_chunk_async(
    path: PathBuf,
    offset: u64,
    max_len: usize,
) -> Result<Vec<u8>, PublishError> {
    tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
        let mut file = fs::File::open(&path)?;
        file.seek(SeekFrom::Start(offset))?;
        let mut buf = Vec::with_capacity(max_len.min(1024 * 1024));
        file.take(max_len as u64).read_to_end(&mut buf)?;
        Ok(buf)
    })
    .await
    .map_err(|err| PublishError::Io(std::io::Error::other(err.to_string())))?
    .map_err(PublishError::Io)
}

fn no_redirect_client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap_or_else(|_| reqwest::Client::new())
}

async fn parse_api_json(
    platform: &'static str,
    resp: reqwest::Response,
) -> Result<Value, PublishError> {
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap_or_default();
    if !(200..300).contains(&status) {
        return Err(PublishError::Api {
            platform,
            status,
            body: text,
        });
    }
    Ok(serde_json::from_str(&text)?)
}

fn build_multipart(
    fields: &[(&str, &str)],
    file: Option<(&str, &str, &str, &[u8])>,
) -> (String, Vec<u8>) {
    let payload_len = file.map_or(0, |(_, _, _, d)| d.len());
    let mut boundary = format!("----IzumiSyncBoundary72_{payload_len}");
    if let Some((_, _, _, data)) = file {
        while data
            .windows(boundary.len())
            .any(|w| w == boundary.as_bytes())
        {
            boundary.push('X');
        }
    }
    let mut out = Vec::new();
    for &(name, val) in fields {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
        );
        out.extend_from_slice(val.as_bytes());
        out.extend_from_slice(b"\r\n");
    }
    if let Some((field_name, filename, content_type, data)) = file {
        out.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
        out.extend_from_slice(
            format!(
                "Content-Disposition: form-data; name=\"{field_name}\"; \
                 filename=\"{filename}\"\r\n"
            )
            .as_bytes(),
        );
        out.extend_from_slice(format!("Content-Type: {content_type}\r\n\r\n").as_bytes());
        out.extend_from_slice(data);
        out.extend_from_slice(b"\r\n");
    }
    out.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    (boundary, out)
}
