//! Lesson lifecycle management (`lessons/` archive, restore, and path relocation).
//!
//! Ports `hub/izumi/lessons.py` to Rust with atomic manifest persistence, cross-volume
//! move fallback, and transactional SQLite WAL relocation.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::Local;
use rusqlite::{params, types::ValueRef, Connection};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::registry::Registry;

/// Preview directory prefixes moved into the archive alongside intermediate MP4s.
pub const PREVIEW_DIRS: &[&str] = &["_preview", "preview", "_frames", "_check", "_prev"];

/// Manifest filename stored inside the archive destination directory.
pub const MANIFEST_FILENAME: &str = "archive.json";

/// Errors returned by lesson archive, restore, and relocation operations.
#[derive(Debug, Error)]
pub enum LessonError {
    /// Archive destination points to or inside the source `lessons/` directory.
    #[error("kho lưu trữ ({dest}) phải nằm ngoài thư mục lessons ({root})")]
    ArchiveInsideLessons { root: PathBuf, dest: PathBuf },

    /// Requested lesson does not exist in the archive manifest.
    #[error("kho {dest} không có bài {lesson}")]
    LessonNotInArchive { dest: PathBuf, lesson: String },

    /// Relocated text failed JSON validation before overwriting the file.
    #[error("file JSON không hợp lệ sau khi đổi đường dẫn {file}: {detail}")]
    InvalidJsonAfterRelocate { file: PathBuf, detail: String },

    /// Filesystem I/O failure.
    #[error("lỗi đọc/ghi {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// JSON serialization or deserialization failure.
    #[error("lỗi JSON tại {path}: {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },

    /// SQLite database failure during relocation.
    #[error("lỗi SQLite tại {path}: {source}")]
    Sqlite {
        path: PathBuf,
        #[source]
        source: rusqlite::Error,
    },
}

/// Per-lesson lifecycle summary produced by [`plan`] and [`archive`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LessonPlanRow {
    pub lesson: String,
    pub total: u64,
    pub movable: Vec<String>,
    pub movable_bytes: u64,
    pub finals: usize,
    pub eligible: bool,
    pub reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub moved: Option<Vec<String>>,
}

/// On-disk archive manifest (`archive.json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveManifest {
    #[serde(default)]
    pub lessons: BTreeMap<String, ArchiveEntry>,
}

/// Single archived lesson entry inside [`ArchiveManifest`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArchiveEntry {
    #[serde(default)]
    pub items: Vec<String>,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<String>,
}

/// Result returned by [`restore`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RestoreReport {
    pub lesson: String,
    pub to: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub restored: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub would_restore: Option<Vec<String>>,
    pub skipped: Vec<String>,
}

/// Per-file replacement count returned by [`relocate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelocateFileRow {
    pub file: String,
    pub replacements: usize,
}

/// Per-table replacement count returned by [`relocate_sqlite`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RelocateTableRow {
    pub table: String,
    pub replacements: usize,
}

/// Resolves the `lessons/` directory from an explicit override or the `opencut` repo.
#[must_use]
pub fn lessons_dir(reg: &Registry, override_dir: Option<&Path>) -> Option<PathBuf> {
    if let Some(dir) = override_dir {
        return Some(dir.to_path_buf());
    }
    reg.repo("opencut")
        .and_then(|repo| repo.path.as_ref())
        .map(|path| path.join("lessons"))
}

/// Scans `root` and reports archive eligibility for each lesson directory.
///
/// # Errors
///
/// Returns [`LessonError::Io`] if `root` or a lesson subdirectory cannot be read.
pub fn plan(root: &Path, days: f64) -> Result<Vec<LessonPlanRow>, LessonError> {
    plan_at(root, days, SystemTime::now())
}

/// Deterministic variant of [`plan`] using an explicit `now` timestamp.
///
/// # Errors
///
/// Returns [`LessonError::Io`] if `root` or a lesson subdirectory cannot be read.
pub fn plan_at(root: &Path, days: f64, now: SystemTime) -> Result<Vec<LessonPlanRow>, LessonError> {
    let now_secs = system_time_to_secs(now);
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in read_dir_entries(root)? {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if path.is_dir() && !name_str.starts_with('_') && !name_str.starts_with('.') {
            dirs.push(path);
        }
    }
    dirs.sort_by_key(|p| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default()
    });

    let mut rows = Vec::with_capacity(dirs.len());
    for dir in dirs {
        let lesson = dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut finals: Vec<PathBuf> = Vec::new();
        let mut movable: Vec<PathBuf> = Vec::new();

        for entry in read_dir_entries(&dir)? {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_file() {
                if is_final(&name) {
                    finals.push(path);
                } else if has_mp4_extension(&path) {
                    movable.push(path);
                }
            } else if path.is_dir() && is_preview_dir(&name) {
                movable.push(path);
            }
        }
        movable.sort();

        let newest_final = finals
            .iter()
            .filter_map(|f| fs::metadata(f).ok()?.modified().ok())
            .map(system_time_to_secs)
            .reduce(f64::max);

        let age_days = newest_final.map(|mtime| (now_secs - mtime) / 86_400.0);
        let (reason, eligible) = if finals.is_empty() {
            ("chưa có bản final".to_string(), false)
        } else if let Some(age) = age_days.filter(|age| *age < days) {
            (
                format!(
                    "final mới {:.0} ngày (< {})",
                    age.max(0.0),
                    format_days(days)
                ),
                false,
            )
        } else if movable.is_empty() {
            ("không còn file trung gian".to_string(), false)
        } else {
            ("đủ điều kiện".to_string(), true)
        };

        let movable_names: Vec<String> = movable
            .iter()
            .filter_map(|m| m.file_name().map(|n| n.to_string_lossy().into_owned()))
            .collect();
        let movable_bytes: u64 = movable.iter().map(|m| entry_size(m)).sum();

        rows.push(LessonPlanRow {
            lesson,
            total: entry_size(&dir),
            movable: movable_names,
            movable_bytes,
            finals: finals.len(),
            eligible,
            reason,
            action: None,
            moved: None,
        });
    }
    Ok(rows)
}

/// Archives intermediate files from eligible lessons into `dest/<lesson>/`.
///
/// When `apply` is `false`, performs a dry run without modifying the filesystem.
///
/// # Errors
///
/// Returns [`LessonError::ArchiveInsideLessons`] if `dest` is equal to or inside
/// `root`, or [`LessonError::Io`] / [`LessonError::Json`] on filesystem or manifest
/// errors.
pub fn archive(
    root: &Path,
    dest: &Path,
    days: f64,
    only: Option<&[&str]>,
    apply: bool,
) -> Result<Vec<LessonPlanRow>, LessonError> {
    let root_norm = resolve_existing_or_lexical(root);
    let dest_norm = resolve_existing_or_lexical(dest);
    if dest_norm == root_norm || dest_norm.starts_with(&root_norm) {
        return Err(LessonError::ArchiveInsideLessons {
            root: root.to_path_buf(),
            dest: dest.to_path_buf(),
        });
    }

    let eligible_rows: Vec<LessonPlanRow> = plan(root, days)?
        .into_iter()
        .filter(|row| {
            row.eligible
                && match only {
                    None => true,
                    Some(list) => list.iter().any(|name| *name == row.lesson),
                }
        })
        .collect();

    if !apply {
        return Ok(eligible_rows
            .into_iter()
            .map(|mut row| {
                row.action = Some("sẽ chuyển".to_string());
                row
            })
            .collect());
    }

    let mut manifest = load_manifest(dest)?;
    let mut out = Vec::with_capacity(eligible_rows.len());
    for mut row in eligible_rows {
        let mut moved = Vec::new();
        for name in &row.movable {
            let src = root.join(&row.lesson).join(name);
            let dst = dest.join(&row.lesson).join(name);
            if dst.exists() {
                continue;
            }
            if let Some(parent) = dst.parent() {
                create_dir_all_checked(parent)?;
            }
            move_entry(&src, &dst)?;
            // CLONE_REASON: record moved item name in archive result and manifest
            moved.push(name.clone());
        }

        let source_dir = root.join(&row.lesson).to_string_lossy().into_owned();
        // CLONE_REASON: look up or insert lesson entry key in archive manifest
        let lesson_key = row.lesson.clone();
        let entry = manifest
            .lessons
            .entry(lesson_key)
            .or_insert_with(|| ArchiveEntry {
                items: Vec::new(),
                source: source_dir,
                archived_at: None,
            });
        let mut merged: BTreeSet<String> = entry.items.iter().cloned().collect();
        merged.extend(moved.iter().cloned());
        entry.items = merged.into_iter().collect();
        entry.archived_at = Some(Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
        save_manifest(dest, &manifest)?;

        row.action = Some("đã chuyển".to_string());
        row.moved = Some(moved);
        out.push(row);
    }
    Ok(out)
}

/// Restores archived intermediate files for `lesson` from `dest` back to its recorded
/// source directory.
///
/// When `apply` is `false`, reports what would be restored without moving files.
///
/// # Errors
///
/// Returns [`LessonError::LessonNotInArchive`] if `lesson` is missing from `archive.json`,
/// or [`LessonError::Io`] / [`LessonError::Json`] on filesystem or manifest errors.
pub fn restore(dest: &Path, lesson: &str, apply: bool) -> Result<RestoreReport, LessonError> {
    let mut manifest = load_manifest(dest)?;
    let Some(entry) = manifest.lessons.get(lesson) else {
        return Err(LessonError::LessonNotInArchive {
            dest: dest.to_path_buf(),
            lesson: lesson.to_string(),
        });
    };

    let target = PathBuf::from(&entry.source);
    // CLONE_REASON: copy item list before mutating archive manifest
    let items = entry.items.clone();
    let mut back = Vec::new();
    let mut skipped = Vec::new();

    for name in &items {
        let src = dest.join(lesson).join(name);
        let dst = target.join(name);
        if !src.exists() || dst.exists() {
            // CLONE_REASON: record skipped item name in restore report
            skipped.push(name.clone());
            continue;
        }
        if apply {
            if let Some(parent) = dst.parent() {
                create_dir_all_checked(parent)?;
            }
            move_entry(&src, &dst)?;
        }
        // CLONE_REASON: record restored item name in restore report
        back.push(name.clone());
    }

    if apply {
        let restored_set: BTreeSet<&str> = back.iter().map(String::as_str).collect();
        if let Some(entry_mut) = manifest.lessons.get_mut(lesson) {
            entry_mut
                .items
                .retain(|item| !restored_set.contains(item.as_str()));
            if entry_mut.items.is_empty() {
                manifest.lessons.remove(lesson);
            }
        }
        save_manifest(dest, &manifest)?;
    }

    let to = target.to_string_lossy().into_owned();
    if apply {
        Ok(RestoreReport {
            lesson: lesson.to_string(),
            to,
            restored: Some(back),
            would_restore: None,
            skipped,
        })
    } else {
        Ok(RestoreReport {
            lesson: lesson.to_string(),
            to,
            restored: None,
            would_restore: Some(back),
            skipped,
        })
    }
}

/// Rewrites absolute `old_root` prefixes to `new_root` across all `.json` files under
/// `root`.
///
/// Only replaces prefixes followed by a path separator or closing quote (so sibling paths
/// such as `D:\AI\OPENCUT_cu` are untouched). When `apply` is `true`, validates JSON
/// before writing and optionally copies the original file to `backup`.
///
/// # Errors
///
/// Returns [`LessonError::InvalidJsonAfterRelocate`] if a rewritten file is no longer
/// valid JSON, or [`LessonError::Io`] on filesystem errors.
pub fn relocate(
    root: &Path,
    old_root: &str,
    new_root: &str,
    backup: Option<&Path>,
    apply: bool,
) -> Result<Vec<RelocateFileRow>, LessonError> {
    let old_parts = split_root_parts(old_root);
    let new_parts = split_root_parts(new_root);
    if old_parts.is_empty() || new_parts.is_empty() {
        return Ok(Vec::new());
    }

    let forms = [
        PrefixForm {
            needle: old_parts.join(r"\\"),
            replacement: new_parts.join(r"\\"),
            boundary: BoundaryMode::JsonBackslash,
        },
        PrefixForm {
            needle: old_parts.join("/"),
            replacement: new_parts.join("/"),
            boundary: BoundaryMode::JsonSlash,
        },
    ];

    let mut json_files = Vec::new();
    collect_json_files(root, &mut json_files)?;
    json_files.sort();

    let mut rows = Vec::new();
    for file in json_files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let (new_text, count) = apply_prefix_forms(&text, &forms);
        if count == 0 {
            continue;
        }
        let rel = file.strip_prefix(root).unwrap_or(&file);
        rows.push(RelocateFileRow {
            file: path_to_posix(rel),
            replacements: count,
        });

        if apply {
            serde_json::from_str::<serde_json::Value>(&new_text).map_err(|err| {
                LessonError::InvalidJsonAfterRelocate {
                    file: file.to_path_buf(),
                    detail: err.to_string(),
                }
            })?;
            if let Some(backup_root) = backup {
                let backup_file = backup_root.join(rel);
                if let Some(parent) = backup_file.parent() {
                    create_dir_all_checked(parent)?;
                }
                fs::copy(&file, &backup_file).map_err(|source| LessonError::Io {
                    path: backup_file,
                    source,
                })?;
            }
            fs::write(&file, new_text).map_err(|source| LessonError::Io {
                path: file.to_path_buf(),
                source,
            })?;
        }
    }
    Ok(rows)
}

/// Rewrites `old_root` prefixes to `new_root` across all text columns in a SQLite
/// database (`opencut.db`).
///
/// When `apply` is `true`, checkpoints the WAL (`TRUNCATE`), copies the database to
/// `backup` if provided, updates all matching cells inside a single SQLite transaction,
/// and checkpoints the WAL again.
///
/// # Errors
///
/// Returns [`LessonError::Sqlite`] on database errors or [`LessonError::Io`] if backup
/// creation fails.
pub fn relocate_sqlite(
    db: &Path,
    old_root: &str,
    new_root: &str,
    backup: Option<&Path>,
    apply: bool,
) -> Result<Vec<RelocateTableRow>, LessonError> {
    let old_parts = split_root_parts(old_root);
    let new_parts = split_root_parts(new_root);
    if old_parts.is_empty() || new_parts.is_empty() {
        return Ok(Vec::new());
    }

    let forms = [
        PrefixForm {
            needle: old_parts.join(r"\\"),
            replacement: new_parts.join(r"\\"),
            boundary: BoundaryMode::SqliteJsonBackslash,
        },
        PrefixForm {
            needle: old_parts.join(r"\"),
            replacement: new_parts.join(r"\"),
            boundary: BoundaryMode::SqliteSingleBackslash,
        },
        PrefixForm {
            needle: old_parts.join("/"),
            replacement: new_parts.join("/"),
            boundary: BoundaryMode::SqliteSlash,
        },
    ];

    let mut conn = Connection::open(db).map_err(|source| LessonError::Sqlite {
        path: db.to_path_buf(),
        source,
    })?;
    conn.busy_timeout(Duration::from_secs(30))
        .map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?;
    conn.execute_batch("PRAGMA foreign_keys = ON;")
        .map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?;

    let tables = list_user_tables(&conn, db)?;
    let mut changes: Vec<(String, String, i64, String)> = Vec::new();
    let mut rows = Vec::new();

    for table in &tables {
        let cols = list_table_columns(&conn, db, table)?;
        let query = format!("SELECT rowid, * FROM \"{}\"", escape_ident(table));
        let mut stmt = match conn.prepare(&query) {
            Ok(stmt) => stmt,
            Err(err) if err.to_string().contains("no such column: rowid") => continue,
            Err(source) => {
                return Err(LessonError::Sqlite {
                    path: db.to_path_buf(),
                    source,
                });
            }
        };
        let mut cursor = stmt.query([]).map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?;

        let mut table_replacements = 0usize;
        while let Some(row) = cursor.next().map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })? {
            let rowid: i64 = row.get(0).map_err(|source| LessonError::Sqlite {
                path: db.to_path_buf(),
                source,
            })?;
            for (idx, col) in cols.iter().enumerate() {
                let val_ref = row.get_ref(idx + 1).map_err(|source| LessonError::Sqlite {
                    path: db.to_path_buf(),
                    source,
                })?;
                if let ValueRef::Text(bytes) = val_ref {
                    if let Ok(text) = std::str::from_utf8(bytes) {
                        let (updated, count) = apply_prefix_forms(text, &forms);
                        if count > 0 {
                            // CLONE_REASON: record table name for batched SQLite update
                            let t_name = table.clone();
                            // CLONE_REASON: record column name for batched SQLite update
                            let c_name = col.clone();
                            changes.push((t_name, c_name, rowid, updated));
                            table_replacements += count;
                        }
                    }
                }
            }
        }
        if table_replacements > 0 {
            rows.push(RelocateTableRow {
                // CLONE_REASON: return table name in relocation report
                table: table.clone(),
                replacements: table_replacements,
            });
        }
    }

    if apply && !changes.is_empty() {
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|source| LessonError::Sqlite {
                path: db.to_path_buf(),
                source,
            })?;
        if let Some(backup_dir) = backup {
            create_dir_all_checked(backup_dir)?;
            let db_name = db
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "database.db".to_string());
            let backup_file = backup_dir.join(db_name);
            fs::copy(db, &backup_file).map_err(|source| LessonError::Io {
                path: backup_file,
                source,
            })?;
        }
        let tx = conn.transaction().map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?;
        for (table, col, rowid, new_val) in &changes {
            let sql = format!(
                "UPDATE \"{}\" SET \"{}\" = ?1 WHERE rowid = ?2",
                escape_ident(table),
                escape_ident(col)
            );
            tx.execute(&sql, params![new_val, rowid])
                .map_err(|source| LessonError::Sqlite {
                    path: db.to_path_buf(),
                    source,
                })?;
        }
        tx.commit().map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?;
        conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
            .map_err(|source| LessonError::Sqlite {
                path: db.to_path_buf(),
                source,
            })?;
    }

    Ok(rows)
}

#[derive(Debug, Clone, Copy)]
enum BoundaryMode {
    JsonBackslash,
    JsonSlash,
    SqliteJsonBackslash,
    SqliteSingleBackslash,
    SqliteSlash,
}

struct PrefixForm {
    needle: String,
    replacement: String,
    boundary: BoundaryMode,
}

fn boundary_matches(rest: &str, mode: BoundaryMode) -> bool {
    match mode {
        BoundaryMode::JsonBackslash => rest.starts_with(r"\\") || rest.starts_with('"'),
        BoundaryMode::JsonSlash => rest.starts_with('/') || rest.starts_with('"'),
        BoundaryMode::SqliteJsonBackslash => {
            rest.is_empty() || rest.starts_with(r"\\") || rest.starts_with('"')
        }
        BoundaryMode::SqliteSingleBackslash => {
            if rest.is_empty() || rest.starts_with('"') {
                return true;
            }
            if rest.starts_with(r"\\") {
                return false;
            }
            if rest.starts_with('\\') {
                return true;
            }
            rest.chars()
                .next()
                .is_some_and(|ch| ch != '\\' && !ch.is_alphanumeric() && ch != '_')
        }
        BoundaryMode::SqliteSlash => {
            if rest.is_empty() || rest.starts_with('/') || rest.starts_with('"') {
                return true;
            }
            rest.chars()
                .next()
                .is_some_and(|ch| ch != '/' && !ch.is_alphanumeric() && ch != '_')
        }
    }
}

fn replace_prefix_with_boundary(
    input: &str,
    needle: &str,
    replacement: &str,
    mode: BoundaryMode,
) -> (String, usize) {
    if needle.is_empty() {
        return (input.to_string(), 0);
    }
    let needle_len = needle.len();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0usize;
    let mut count = 0usize;

    while pos < input.len() {
        if pos + needle_len <= input.len()
            && input.is_char_boundary(pos + needle_len)
            && input[pos..pos + needle_len].eq_ignore_ascii_case(needle)
            && boundary_matches(&input[pos + needle_len..], mode)
        {
            out.push_str(replacement);
            pos += needle_len;
            count += 1;
            continue;
        }
        let Some(ch) = input[pos..].chars().next() else {
            break;
        };
        out.push(ch);
        pos += ch.len_utf8();
    }
    (out, count)
}

fn apply_prefix_forms(text: &str, forms: &[PrefixForm]) -> (String, usize) {
    let mut current = text.to_string();
    let mut total = 0usize;
    for form in forms {
        let (next, count) =
            replace_prefix_with_boundary(&current, &form.needle, &form.replacement, form.boundary);
        current = next;
        total += count;
    }
    (current, total)
}

fn split_root_parts(raw: &str) -> Vec<&str> {
    raw.trim()
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect()
}

fn escape_ident(name: &str) -> String {
    name.replace('"', "\"\"")
}

fn list_user_tables(conn: &Connection, db: &Path) -> Result<Vec<String>, LessonError> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'")
        .map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?;
    let iter = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?;
    let mut out = Vec::new();
    for item in iter {
        out.push(item.map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?);
    }
    Ok(out)
}

fn list_table_columns(
    conn: &Connection,
    db: &Path,
    table: &str,
) -> Result<Vec<String>, LessonError> {
    let sql = format!("PRAGMA table_info(\"{}\")", escape_ident(table));
    let mut stmt = conn.prepare(&sql).map_err(|source| LessonError::Sqlite {
        path: db.to_path_buf(),
        source,
    })?;
    let iter = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?;
    let mut out = Vec::new();
    for item in iter {
        out.push(item.map_err(|source| LessonError::Sqlite {
            path: db.to_path_buf(),
            source,
        })?);
    }
    Ok(out)
}

fn is_final(name: &str) -> bool {
    name.ends_with(".final.mp4")
}

fn has_mp4_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("mp4"))
}

fn is_preview_dir(name: &str) -> bool {
    PREVIEW_DIRS.iter().any(|prefix| name.starts_with(prefix))
}

fn system_time_to_secs(ts: SystemTime) -> f64 {
    ts.duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

fn format_days(days: f64) -> String {
    if (days - days.round()).abs() < 1e-9 {
        format!("{days:.0}")
    } else {
        format!("{days}")
    }
}

fn entry_size(path: &Path) -> u64 {
    if path.is_file() {
        return fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    }
    let mut total = 0u64;
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            total += fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
        } else if p.is_dir() {
            total += entry_size(&p);
        }
    }
    total
}

fn read_dir_entries(dir: &Path) -> Result<Vec<fs::DirEntry>, LessonError> {
    let reader = fs::read_dir(dir).map_err(|source| LessonError::Io {
        path: dir.to_path_buf(),
        source,
    })?;
    let mut out = Vec::new();
    for item in reader {
        out.push(item.map_err(|source| LessonError::Io {
            path: dir.to_path_buf(),
            source,
        })?);
    }
    Ok(out)
}

fn collect_json_files(dir: &Path, out: &mut Vec<PathBuf>) -> Result<(), LessonError> {
    if !dir.is_dir() {
        return Ok(());
    }
    for entry in read_dir_entries(dir)? {
        let path = entry.path();
        if path.is_dir() {
            collect_json_files(&path, out)?;
        } else if path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("json"))
        {
            out.push(path);
        }
    }
    Ok(())
}

fn path_to_posix(path: &Path) -> String {
    path.components()
        .filter_map(|comp| match comp {
            Component::Normal(seg) => Some(seg.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("/")
}

fn load_manifest(archive_dir: &Path) -> Result<ArchiveManifest, LessonError> {
    let path = archive_dir.join(MANIFEST_FILENAME);
    if !path.is_file() {
        return Ok(ArchiveManifest::default());
    }
    let text = fs::read_to_string(&path).map_err(|source| LessonError::Io {
        path: path.to_path_buf(),
        source,
    })?;
    serde_json::from_str(&text).map_err(|source| LessonError::Json { path, source })
}

fn save_manifest(archive_dir: &Path, manifest: &ArchiveManifest) -> Result<(), LessonError> {
    create_dir_all_checked(archive_dir)?;
    let final_path = archive_dir.join(MANIFEST_FILENAME);
    let tmp_path = archive_dir.join(format!("{MANIFEST_FILENAME}.tmp"));
    let body = serde_json::to_string_pretty(manifest).map_err(|source| LessonError::Json {
        path: final_path.to_path_buf(),
        source,
    })?;
    fs::write(&tmp_path, body).map_err(|source| LessonError::Io {
        path: tmp_path.to_path_buf(),
        source,
    })?;
    match fs::rename(&tmp_path, &final_path) {
        Ok(()) => Ok(()),
        Err(_) if final_path.exists() => {
            fs::remove_file(&final_path).map_err(|source| LessonError::Io {
                path: final_path.to_path_buf(),
                source,
            })?;
            fs::rename(&tmp_path, &final_path).map_err(|source| LessonError::Io {
                path: final_path,
                source,
            })
        }
        Err(source) => Err(LessonError::Io {
            path: final_path,
            source,
        }),
    }
}

fn create_dir_all_checked(dir: &Path) -> Result<(), LessonError> {
    fs::create_dir_all(dir).map_err(|source| LessonError::Io {
        path: dir.to_path_buf(),
        source,
    })
}

fn move_entry(src: &Path, dst: &Path) -> Result<(), LessonError> {
    if fs::rename(src, dst).is_ok() {
        return Ok(());
    }
    if src.is_file() {
        fs::copy(src, dst).map_err(|source| LessonError::Io {
            path: dst.to_path_buf(),
            source,
        })?;
        fs::remove_file(src).map_err(|source| LessonError::Io {
            path: src.to_path_buf(),
            source,
        })?;
    } else if src.is_dir() {
        copy_dir_recursive(src, dst)?;
        fs::remove_dir_all(src).map_err(|source| LessonError::Io {
            path: src.to_path_buf(),
            source,
        })?;
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<(), LessonError> {
    create_dir_all_checked(dst)?;
    for entry in read_dir_entries(src)? {
        let child_src = entry.path();
        let child_dst = dst.join(entry.file_name());
        if child_src.is_dir() {
            copy_dir_recursive(&child_src, &child_dst)?;
        } else {
            fs::copy(&child_src, &child_dst).map_err(|source| LessonError::Io {
                path: child_dst,
                source,
            })?;
        }
    }
    Ok(())
}

fn resolve_existing_or_lexical(path: &Path) -> PathBuf {
    let anchored = if path.is_absolute() {
        path.to_path_buf()
    } else if let Ok(cwd) = std::env::current_dir() {
        cwd.join(path)
    } else {
        path.to_path_buf()
    };
    let resolved = if let Ok(canon) = anchored.canonicalize() {
        canon
    } else {
        let mut existing = anchored;
        let mut suffix = Vec::new();
        while !existing.exists() {
            let Some(name) = existing.file_name() else {
                break;
            };
            suffix.push(name.to_os_string());
            if !existing.pop() {
                break;
            }
        }
        let mut base = existing
            .canonicalize()
            .unwrap_or_else(|_| normalize_components(&existing));
        for part in suffix.into_iter().rev() {
            base.push(part);
        }
        normalize_components(&base)
    };
    strip_win_verbatim(&resolved)
}

fn normalize_components(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn strip_win_verbatim(path: &Path) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        PathBuf::from(rest)
    } else {
        path.to_path_buf()
    }
}
