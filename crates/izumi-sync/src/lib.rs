pub mod backup;
pub mod quota;

use std::fs;
use std::path::{Component, Path};
use std::time::Duration;

use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;
use walkdir::WalkDir;

const IGNORED_DIRS: &[&str] = &[".git", "target", "node_modules", "_preview", "__pycache__"];

#[derive(Debug, Error)]
pub enum SyncError {
    #[error("invalid identifier '{0}': must not be empty or contain path separators")]
    InvalidIdentifier(String),

    #[error("unsafe relative path in handoff manifest: {0}")]
    UnsafePath(String),

    #[error("missing file referenced in handoff.json: {0}")]
    MissingFile(String),

    #[error("checksum mismatch for {file}: expected {expected}, got {actual}")]
    ChecksumMismatch {
        file: String,
        expected: String,
        actual: String,
    },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("Google Drive API error ({status}): {body}")]
    DriveApi { status: u16, body: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HandoffFile {
    pub relative_path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct HandoffManifest {
    pub book_group: String,
    pub lesson_code: String,
    pub drive_relative_dir: String,
    pub status: String,
    pub updated_at: String,
    pub files: Vec<HandoffFile>,
}

fn validate_segment(seg: &str) -> Result<(), SyncError> {
    let trimmed = seg.trim();
    if trimmed.is_empty()
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains("..")
    {
        return Err(SyncError::InvalidIdentifier(seg.to_string()));
    }
    Ok(())
}

fn is_safe_relative(rel: &str) -> bool {
    let p = Path::new(rel);
    if p.is_absolute() {
        return false;
    }
    !p.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    })
}

fn sha256_file(path: &Path) -> Result<(u64, String), SyncError> {
    let bytes = fs::read(path)?;
    let size = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    Ok((size, hex::encode(hasher.finalize())))
}

pub fn pack_handoff(
    lesson_dir: &Path,
    book_group: &str,
    lesson_code: &str,
    status: &str,
) -> Result<HandoffManifest, SyncError> {
    if !lesson_dir.is_dir() {
        return Err(SyncError::MissingFile(lesson_dir.display().to_string()));
    }
    validate_segment(book_group)?;
    validate_segment(lesson_code)?;
    if status.trim().is_empty() {
        return Err(SyncError::InvalidIdentifier("status".to_string()));
    }

    let mut files = Vec::new();
    let walker = WalkDir::new(lesson_dir).into_iter().filter_entry(|entry| {
        let name = entry.file_name().to_string_lossy();
        !(entry.file_type().is_dir() && IGNORED_DIRS.contains(&name.as_ref()))
    });

    for entry in walker.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Ok(rel) = path.strip_prefix(lesson_dir) else {
            continue;
        };
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        if rel_str == "handoff.json" {
            continue;
        }
        let (size_bytes, sha256) = sha256_file(path)?;
        files.push(HandoffFile {
            relative_path: rel_str,
            size_bytes,
            sha256,
        });
    }

    files.sort_by(|a, b| a.relative_path.cmp(&b.relative_path));

    let manifest = HandoffManifest {
        book_group: book_group.to_string(),
        lesson_code: lesson_code.to_string(),
        drive_relative_dir: format!("05_BAI-MOI/{book_group}/{lesson_code}"),
        status: status.to_string(),
        updated_at: Utc::now().to_rfc3339(),
        files,
    };

    let out_path = lesson_dir.join("handoff.json");
    let json = serde_json::to_string_pretty(&manifest)?;
    fs::write(out_path, json)?;
    Ok(manifest)
}

pub fn verify_handoff(lesson_dir: &Path) -> Result<HandoffManifest, SyncError> {
    let manifest_path = lesson_dir.join("handoff.json");
    let raw = fs::read_to_string(&manifest_path)?;
    let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(&raw);
    let manifest: HandoffManifest = serde_json::from_str(clean)?;

    for item in &manifest.files {
        if !is_safe_relative(&item.relative_path) {
            return Err(SyncError::UnsafePath(item.relative_path.clone())); // CLONE_REASON: lỗi sở hữu chuỗi; item chỉ được mượn từ manifest.files
        }
        let full = lesson_dir.join(&item.relative_path);
        if !full.is_file() {
            return Err(SyncError::MissingFile(item.relative_path.clone())); // CLONE_REASON: lỗi sở hữu chuỗi; item chỉ được mượn từ manifest.files
        }
        let (_, actual) = sha256_file(&full)?;
        if !actual.eq_ignore_ascii_case(&item.sha256) {
            return Err(SyncError::ChecksumMismatch {
                file: item.relative_path.clone(), // CLONE_REASON: lỗi sở hữu chuỗi; item chỉ được mượn từ manifest.files
                expected: item.sha256.clone(),    // CLONE_REASON: như trên, trường expected của lỗi
                actual,
            });
        }
    }

    Ok(manifest)
}

pub struct DriveSyncClient {
    access_token: String,
    client: reqwest::Client,
}

impl DriveSyncClient {
    pub fn new(access_token: impl Into<String>) -> Self {
        Self {
            access_token: access_token.into(),
            client: reqwest::Client::new(),
        }
    }

    pub async fn list_folder_files(&self, folder_id: &str) -> Result<serde_json::Value, SyncError> {
        let query = format!("'{folder_id}' in parents and trashed = false");
        let resp = self
            .client
            .get("https://www.googleapis.com/drive/v3/files")
            .bearer_auth(&self.access_token)
            .timeout(Duration::from_secs(15))
            .query(&[
                ("q", query.as_str()),
                ("fields", "files(id,name,mimeType,modifiedTime)"),
            ])
            .send()
            .await?;

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if !status.is_success() {
            return Err(SyncError::DriveApi {
                status: status.as_u16(),
                body,
            });
        }
        Ok(serde_json::from_str(&body)?)
    }
}

pub mod publish;

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_sync_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn pack_and_verify_detects_tampering_and_bad_segments() {
        let dir = temp_dir("pack");
        fs::write(dir.join("scene_bundle.json"), "{}").expect("write file");
        fs::create_dir_all(dir.join("_preview")).expect("create preview");
        fs::write(dir.join("_preview").join("ignored.png"), "x").expect("write ignored");

        assert!(pack_handoff(&dir, "../evil", "try-n2", "READY").is_err());

        let manifest =
            pack_handoff(&dir, "TRY-N2", "try-n2-1-8", "READY_FOR_GATE").expect("pack handoff");
        assert_eq!(manifest.drive_relative_dir, "05_BAI-MOI/TRY-N2/try-n2-1-8");
        assert_eq!(manifest.files.len(), 1);
        assert_eq!(manifest.files[0].relative_path, "scene_bundle.json");

        assert!(verify_handoff(&dir).is_ok());

        // Tamper file -> checksum mismatch
        fs::write(dir.join("scene_bundle.json"), "{\"changed\":true}").expect("tamper");
        assert!(matches!(
            verify_handoff(&dir),
            Err(SyncError::ChecksumMismatch { .. })
        ));

        let _ = fs::remove_dir_all(&dir);
    }
}
