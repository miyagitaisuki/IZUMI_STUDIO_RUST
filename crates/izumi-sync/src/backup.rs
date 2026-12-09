//! Resumable Google Drive video backup with post-upload SHA-256 verification.
//!
//! Ports `apps/opencut/scripts/backup_videos_drive.py` to Rust, upgrading from shell-out
//! `gdrive` CLI to native Google Drive v3 resumable chunked uploads (`Content-Range`)
//! with streaming SHA-256 integrity verification and bounded exponential backoff.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use reqwest::header::{CONTENT_RANGE, CONTENT_TYPE, LOCATION};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

use crate::SyncError;

/// Default Google Drive `youtube` backup folder ID.
pub const DEFAULT_YOUTUBE_DRIVE_ID: &str = "1J9YwznWigSZeSr0MB71R_JxvvTrGSyKl";

/// Default Google API origin (overrideable for mock tests).
pub const DEFAULT_API_BASE: &str = "https://www.googleapis.com";

/// Default resumable chunk size (8 MiB — multiple of Google Drive's 256 KiB requirement).
pub const DEFAULT_CHUNK_BYTES: usize = 8 * 1024 * 1024;

const DRIVE_FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const MAX_RETRIES: usize = 5;

/// Classifies a lesson folder name into its Drive course folder.
#[must_use]
pub fn detect_course(lesson_name: &str) -> &'static str {
    let low = lesson_name.to_ascii_lowercase();
    if low.starts_with("try-n2-") || low.starts_with("tryn2") {
        "tryn2"
    } else if low.contains("minna") {
        "MINNA"
    } else if low.starts_with("biz-") {
        "THUONG-MAI"
    } else {
        "KHAC"
    }
}

/// Classifies a video filename into `"Short"` or `"Long"`.
#[must_use]
pub fn detect_kind(filename: &str) -> &'static str {
    if filename.to_ascii_lowercase().contains(".short") {
        "Short"
    } else {
        "Long"
    }
}

/// Collects `(lesson_name, mp4_path)` pairs for all `*.final.mp4` files inside a single
/// lesson directory or across all subdirectories of `lessons_dir`.
///
/// # Errors
///
/// Returns [`SyncError::Io`] if directory traversal fails.
pub fn collect_videos(
    target: Option<&Path>,
    lessons_dir: &Path,
) -> Result<Vec<(String, PathBuf)>, SyncError> {
    let roots: Vec<PathBuf> = match target {
        Some(dir) => vec![dir.to_path_buf()],
        None => {
            if !lessons_dir.is_dir() {
                return Ok(Vec::new());
            }
            let mut dirs: Vec<PathBuf> = fs::read_dir(lessons_dir)?
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect();
            dirs.sort();
            dirs
        }
    };

    let mut out = Vec::new();
    for ldir in roots {
        if !ldir.is_dir() {
            continue;
        }
        let lesson_name = ldir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut mp4s: Vec<PathBuf> = fs::read_dir(&ldir)?
            .flatten()
            .map(|e| e.path())
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.ends_with(".final.mp4"))
            })
            .collect();
        mp4s.sort();
        for mp4 in mp4s {
            // CLONE_REASON: pair owned lesson name with each discovered final MP4
            out.push((lesson_name.clone(), mp4));
        }
    }
    Ok(out)
}

/// Streams a file to compute `(size_bytes, lowercase_sha256_hex)` without loading the entire
/// video into RAM.
///
/// # Errors
///
/// Returns [`SyncError::Io`] if reading the file fails.
pub fn stream_sha256(path: &Path) -> Result<(u64, String), SyncError> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 256 * 1024];
    let mut total = 0u64;
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    Ok((total, hex::encode(hasher.finalize())))
}

/// Remote Drive file metadata returned during folder listing or after upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriveFileMeta {
    pub id: String,
    pub name: String,
    #[serde(default, rename = "mimeType")]
    pub mime_type: String,
    #[serde(default)]
    pub size: Option<String>,
    #[serde(default, rename = "sha256Checksum")]
    pub sha256_checksum: Option<String>,
}

/// Per-video outcome recorded in [`BackupSummary`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupItemResult {
    pub lesson: String,
    pub file: String,
    pub course: String,
    pub kind: String,
    pub action: String,
    pub size_bytes: u64,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drive_file_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// Aggregated result of [`DriveBackupClient::backup_videos`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackupSummary {
    pub uploaded: usize,
    pub skipped: usize,
    pub failed: usize,
    pub items: Vec<BackupItemResult>,
}

/// Resumable Google Drive v3 backup client with SHA-256 post-upload verification.
pub struct DriveBackupClient {
    access_token: String,
    api_base: String,
    chunk_bytes: usize,
    retry_base_delay: Duration,
    client: reqwest::Client,
}

impl DriveBackupClient {
    /// Creates a client targeting Google Drive (`https://www.googleapis.com`).
    #[must_use]
    pub fn new(access_token: impl Into<String>) -> Self {
        Self {
            access_token: access_token.into(),
            api_base: DEFAULT_API_BASE.to_string(),
            chunk_bytes: DEFAULT_CHUNK_BYTES,
            retry_base_delay: Duration::from_secs(2),
            client: reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
        }
    }

    /// Overrides the API base URL (for mock integration tests).
    #[must_use]
    pub fn with_api_base(mut self, base: impl Into<String>) -> Self {
        self.api_base = base.into().trim_end_matches('/').to_string();
        self
    }

    /// Overrides the resumable chunk size in bytes (minimum 1 byte).
    #[must_use]
    pub fn with_chunk_bytes(mut self, bytes: usize) -> Self {
        self.chunk_bytes = bytes.max(1);
        self
    }

    /// Overrides the base exponential backoff delay (useful for fast tests).
    #[must_use]
    pub fn with_retry_base_delay(mut self, delay: Duration) -> Self {
        self.retry_base_delay = delay;
        self
    }

    /// Lists direct non-trashed children inside `folder_id`.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Http`], [`SyncError::DriveApi`], or [`SyncError::Json`].
    pub async fn list_children(&self, folder_id: &str) -> Result<Vec<DriveFileMeta>, SyncError> {
        let query = format!("'{folder_id}' in parents and trashed = false");
        let url = format!("{}/drive/v3/files", self.api_base);
        let body = self
            .send_with_retry(|| {
                self.client
                    .get(&url)
                    .bearer_auth(&self.access_token)
                    .timeout(Duration::from_secs(30))
                    .query(&[
                        ("q", query.as_str()),
                        ("pageSize", "500"),
                        ("fields", "files(id,name,mimeType,size,sha256Checksum)"),
                    ])
            })
            .await?;
        let parsed: Value = serde_json::from_str(&body)?;
        let files = parsed
            .get("files")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut out = Vec::with_capacity(files.len());
        for item in files {
            out.push(serde_json::from_value::<DriveFileMeta>(item)?);
        }
        Ok(out)
    }

    /// Finds an existing subfolder named `name` under `parent_id`, or creates it.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError`] on Drive API or network errors.
    pub async fn ensure_folder(
        &self,
        parent_id: &str,
        name: &str,
        cache: &mut HashMap<(String, String), String>,
    ) -> Result<String, SyncError> {
        let key = (parent_id.to_string(), name.to_string());
        if let Some(id) = cache.get(&key) {
            // CLONE_REASON: return cached Drive folder ID
            return Ok(id.clone());
        }
        for item in self.list_children(parent_id).await? {
            if item.name == name && item.mime_type == DRIVE_FOLDER_MIME {
                // CLONE_REASON: store resolved folder ID in cache before returning
                let cached = item.id.clone();
                cache.insert(key, cached);
                return Ok(item.id);
            }
        }
        let url = format!("{}/drive/v3/files?fields=id,name,mimeType", self.api_base);
        let payload = json!({
            "name": name,
            "mimeType": DRIVE_FOLDER_MIME,
            "parents": [parent_id]
        });
        let body = self
            .send_with_retry(|| {
                self.client
                    .post(&url)
                    .bearer_auth(&self.access_token)
                    .timeout(Duration::from_secs(30))
                    .json(&payload)
            })
            .await?;
        let created: DriveFileMeta = serde_json::from_str(&body)?;
        // CLONE_REASON: cache newly created folder ID
        let cached = created.id.clone();
        cache.insert(key, cached);
        Ok(created.id)
    }

    /// Uploads a single file using Google Drive v3 resumable chunked upload and verifies
    /// the returned `sha256Checksum` against `expected_sha256`.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::ChecksumMismatch`] if the remote checksum disagrees with the
    /// local file, or [`SyncError::DriveApi`] / [`SyncError::Io`] on transfer errors.
    pub async fn upload_resumable(
        &self,
        local_path: &Path,
        parent_id: &str,
        expected_size: u64,
        expected_sha256: &str,
    ) -> Result<DriveFileMeta, SyncError> {
        let filename = local_path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "video.mp4".to_string());

        let init_url = format!(
            concat!(
                "{}/upload/drive/v3/files?uploadType=resumable",
                "&fields=id,name,mimeType,size,sha256Checksum"
            ),
            self.api_base
        );
        let metadata = json!({
            "name": filename,
            "parents": [parent_id]
        });

        let session_uri = self
            .init_resumable_session_with_retry(&init_url, expected_size, &metadata)
            .await?;

        let mut file = File::open(local_path)?;
        let mut offset = 0u64;
        let mut buf = vec![0u8; self.chunk_bytes];
        let mut final_meta: Option<DriveFileMeta> = None;

        while offset < expected_size || expected_size == 0 {
            let read_len = if expected_size == 0 {
                0
            } else {
                read_exact_or_eof(&mut file, &mut buf)?
            };
            if read_len == 0 && expected_size > 0 {
                break;
            }
            let chunk = buf[..read_len].to_vec();
            let end = if read_len == 0 {
                0
            } else {
                offset + (read_len as u64) - 1
            };
            let range_hdr = if expected_size == 0 {
                "bytes */0".to_string()
            } else {
                format!("bytes {offset}-{end}/{expected_size}")
            };

            let (status, body) = self
                .put_chunk_with_retry(&session_uri, &range_hdr, &chunk)
                .await?;
            if status == 308 {
                offset += read_len as u64;
                continue;
            }
            if (200..300).contains(&status) {
                final_meta = Some(serde_json::from_str::<DriveFileMeta>(&body)?);
                break;
            }
            return Err(SyncError::DriveApi { status, body });
        }

        let meta = final_meta.ok_or_else(|| SyncError::DriveApi {
            status: 500,
            body: "resumable upload ended without completion metadata".to_string(),
        })?;

        if let Some(remote_hash) = meta.sha256_checksum.as_deref() {
            if !remote_hash.eq_ignore_ascii_case(expected_sha256) {
                return Err(SyncError::ChecksumMismatch {
                    file: filename,
                    expected: expected_sha256.to_string(),
                    actual: remote_hash.to_string(),
                });
            }
        }
        Ok(meta)
    }

    /// Backs up all `*.final.mp4` videos under `target` (or `lessons_dir`) into
    /// `<root_id>/<course>/<Long|Short>/`, skipping files already present with matching hash.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::Io`] if scanning local directories fails.
    pub async fn backup_videos(
        &self,
        target: Option<&Path>,
        lessons_dir: &Path,
        root_id: &str,
        dry_run: bool,
    ) -> Result<BackupSummary, SyncError> {
        let backup_started = Instant::now();
        let videos = collect_videos(target, lessons_dir)?;
        let mut folder_cache: HashMap<(String, String), String> = HashMap::new();
        let mut remote_cache: HashMap<String, HashMap<String, DriveFileMeta>> = HashMap::new();
        let mut items = Vec::with_capacity(videos.len());
        let mut uploaded = 0usize;
        let mut skipped = 0usize;
        let mut failed = 0usize;

        for (lesson, mp4) in videos {
            let file_name = mp4
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let course = detect_course(&lesson).to_string();
            let kind = detect_kind(&file_name).to_string();
            let (size_bytes, sha256) = stream_sha256(&mp4)?;

            if dry_run {
                items.push(BackupItemResult {
                    lesson,
                    file: file_name,
                    course,
                    kind,
                    action: "dry_run".to_string(),
                    size_bytes,
                    sha256,
                    drive_file_id: None,
                    error: None,
                });
                continue;
            }

            let step = async {
                let course_id = self
                    .ensure_folder(root_id, &course, &mut folder_cache)
                    .await?;
                let kind_id = self
                    .ensure_folder(&course_id, &kind, &mut folder_cache)
                    .await?;
                if !remote_cache.contains_key(&kind_id) {
                    let children = self.list_children(&kind_id).await?;
                    let map: HashMap<String, DriveFileMeta> = children
                        .into_iter()
                        .filter(|c| c.mime_type != DRIVE_FOLDER_MIME)
                        .map(|c| {
                            // CLONE_REASON: index remote file metadata by filename
                            let key = c.name.clone();
                            (key, c)
                        })
                        .collect();
                    // CLONE_REASON: cache folder listing by Drive folder ID
                    let cache_key = kind_id.clone();
                    remote_cache.insert(cache_key, map);
                }

                if let Some(existing) = remote_cache.get(&kind_id).and_then(|m| m.get(&file_name)) {
                    let hash_ok = existing
                        .sha256_checksum
                        .as_deref()
                        .is_none_or(|h| h.eq_ignore_ascii_case(&sha256));
                    if hash_ok {
                        return Ok::<(bool, DriveFileMeta), SyncError>((
                            true,
                            // CLONE_REASON: return existing remote file metadata when skipped
                            existing.clone(),
                        ));
                    }
                }

                let meta = self
                    .upload_resumable(&mp4, &kind_id, size_bytes, &sha256)
                    .await?;
                if let Some(map) = remote_cache.get_mut(&kind_id) {
                    // CLONE_REASON: record newly uploaded file in remote folder cache
                    let name_key = meta.name.clone();
                    // CLONE_REASON: store uploaded file metadata in cache
                    let meta_copy = meta.clone();
                    map.insert(name_key, meta_copy);
                }
                Ok((false, meta))
            }
            .await;

            match step {
                Ok((true, meta)) => {
                    skipped += 1;
                    items.push(BackupItemResult {
                        lesson,
                        file: file_name,
                        course,
                        kind,
                        action: "skipped".to_string(),
                        size_bytes,
                        sha256,
                        drive_file_id: Some(meta.id),
                        error: None,
                    });
                }
                Ok((false, meta)) => {
                    uploaded += 1;
                    items.push(BackupItemResult {
                        lesson,
                        file: file_name,
                        course,
                        kind,
                        action: "uploaded".to_string(),
                        size_bytes,
                        sha256,
                        drive_file_id: Some(meta.id),
                        error: None,
                    });
                }
                Err(err) => {
                    failed += 1;
                    items.push(BackupItemResult {
                        lesson,
                        file: file_name,
                        course,
                        kind,
                        action: "failed".to_string(),
                        size_bytes,
                        sha256,
                        drive_file_id: None,
                        error: Some(err.to_string()),
                    });
                }
            }
        }

        let duration_ms = u64::try_from(backup_started.elapsed().as_millis()).unwrap_or(u64::MAX);
        tracing::info!(
            target: "izumi_sync::backup",
            uploaded,
            skipped,
            failed,
            dry_run,
            duration_ms,
            "drive backup completed"
        );
        Ok(BackupSummary {
            uploaded,
            skipped,
            failed,
            items,
        })
    }

    async fn send_with_retry<F>(&self, mut build: F) -> Result<String, SyncError>
    where
        F: FnMut() -> reqwest::RequestBuilder,
    {
        let mut delay = self.retry_base_delay;
        for attempt in 0..MAX_RETRIES {
            let resp = build().send().await?;
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            if (200..300).contains(&status) {
                return Ok(body);
            }
            if is_retryable(status) && attempt + 1 < MAX_RETRIES {
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(60));
                continue;
            }
            return Err(SyncError::DriveApi { status, body });
        }
        Err(SyncError::DriveApi {
            status: 503,
            body: "retry exhausted".to_string(),
        })
    }

    async fn init_resumable_session_with_retry(
        &self,
        init_url: &str,
        expected_size: u64,
        metadata: &Value,
    ) -> Result<String, SyncError> {
        let mut delay = self.retry_base_delay;
        for attempt in 0..MAX_RETRIES {
            let resp = self
                .client
                .post(init_url)
                .bearer_auth(&self.access_token)
                .header("X-Upload-Content-Type", "video/mp4")
                .header("X-Upload-Content-Length", expected_size.to_string())
                .timeout(Duration::from_secs(30))
                .json(metadata)
                .send()
                .await?;
            let status = resp.status().as_u16();
            if (200..300).contains(&status) {
                return resp
                    .headers()
                    .get(LOCATION)
                    .and_then(|v| v.to_str().ok())
                    .map(ToString::to_string)
                    .ok_or_else(|| SyncError::DriveApi {
                        status: 500,
                        body: "missing Location header from resumable upload init".to_string(),
                    });
            }
            let body = resp.text().await.unwrap_or_default();
            if is_retryable(status) && attempt + 1 < MAX_RETRIES {
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(60));
                continue;
            }
            return Err(SyncError::DriveApi { status, body });
        }
        Err(SyncError::DriveApi {
            status: 503,
            body: "resumable session init retry exhausted".to_string(),
        })
    }

    async fn put_chunk_with_retry(
        &self,
        session_uri: &str,
        content_range: &str,
        chunk: &[u8],
    ) -> Result<(u16, String), SyncError> {
        let mut delay = self.retry_base_delay;
        for attempt in 0..MAX_RETRIES {
            let resp = self
                .client
                .put(session_uri)
                .header(CONTENT_TYPE, "video/mp4")
                .header(CONTENT_RANGE, content_range)
                .timeout(Duration::from_secs(120))
                .body(chunk.to_vec())
                .send()
                .await?;
            let status = resp.status().as_u16();
            let body = resp.text().await.unwrap_or_default();
            if status == 308 || (200..300).contains(&status) {
                return Ok((status, body));
            }
            if is_retryable(status) && attempt + 1 < MAX_RETRIES {
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_secs(60));
                continue;
            }
            return Err(SyncError::DriveApi { status, body });
        }
        Err(SyncError::DriveApi {
            status: 503,
            body: "chunk upload retry exhausted".to_string(),
        })
    }
}

fn is_retryable(status: u16) -> bool {
    matches!(status, 429 | 500 | 502 | 503 | 504)
}

fn read_exact_or_eof(file: &mut File, buf: &mut [u8]) -> Result<usize, std::io::Error> {
    let mut filled = 0usize;
    while filled < buf.len() {
        let n = file.read(&mut buf[filled..])?;
        if n == 0 {
            break;
        }
        filled += n;
    }
    Ok(filled)
}
