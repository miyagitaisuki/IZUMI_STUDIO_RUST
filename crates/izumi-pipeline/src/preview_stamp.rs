//! Dấu băm SHA-256 của bộ đầu vào đã dùng để dựng `_preview/`.
//!
//! `--stage preview` ghi dấu này sau khi chạy xong; `verify_preview_gate` so lại trước khi
//! cho dựng bản đầy đủ, để preview cũ không được dùng cho đầu vào đã sửa.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Đường dẫn file dấu băm, tương đối với thư mục bài.
pub const STAMP_PATH: &str = "_preview/inputs.sha256.json";

const ROOT_FILES: [&str; 5] = [
    "visuals.toml",
    "make_visuals.py",
    "storyboard.json",
    "project.yaml",
    "thumbnail.json",
];
const SCRIPT_SUFFIX: &str = ".script.vi.txt";
const SUB_DIRS: [(&str, &str); 2] = [("custom_scenes", ".tsx"), ("blender_shots", ".json")];

/// Băm theo từng file đầu vào, khóa là đường dẫn tương đối dùng `/`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputDigest {
    files: BTreeMap<String, String>,
}

impl InputDigest {
    /// Băm mọi file đầu vào đang có trong `lesson_dir`.
    ///
    /// # Errors
    /// Lỗi I/O khi liệt kê thư mục hoặc đọc một file đầu vào.
    pub fn compute(lesson_dir: &Path) -> io::Result<Self> {
        let mut names = Vec::new();
        for name in ROOT_FILES {
            if lesson_dir.join(name).is_file() {
                names.push(name.to_string());
            }
        }
        names.extend(files_with_suffix(lesson_dir, SCRIPT_SUFFIX)?);
        for (sub, suffix) in SUB_DIRS {
            let dir = lesson_dir.join(sub);
            if dir.is_dir() {
                let found = files_with_suffix(&dir, suffix)?;
                names.extend(found.into_iter().map(|name| format!("{sub}/{name}")));
            }
        }

        let mut files = BTreeMap::new();
        for name in names {
            let bytes = fs::read(lesson_dir.join(&name))?;
            files.insert(name, format!("{:x}", Sha256::digest(&bytes)));
        }
        Ok(Self { files })
    }

    /// Một chuỗi SHA-256 đại diện cho cả bộ đầu vào, để gắn vào điểm chất lượng.
    #[must_use]
    pub fn fingerprint(&self) -> String {
        let mut hasher = Sha256::new();
        for (name, hash) in &self.files {
            hasher.update(name.as_bytes());
            hasher.update([0]);
            hasher.update(hash.as_bytes());
            hasher.update([0]);
        }
        format!("{:x}", hasher.finalize())
    }

    /// Tên các file được thêm, xóa hoặc đổi nội dung so với `other`.
    #[must_use]
    pub fn changed_from(&self, other: &Self) -> Vec<String> {
        let names: BTreeSet<&String> = self.files.keys().chain(other.files.keys()).collect();
        // CLONE_REASON: trả danh sách tên sở hữu riêng, `names` chỉ mượn từ hai bộ băm
        names
            .into_iter()
            .filter(|name| self.files.get(*name) != other.files.get(*name))
            .cloned()
            .collect()
    }

    /// Đọc dấu băm đã ghi; `Ok(None)` khi chưa có file.
    ///
    /// # Errors
    /// Lỗi I/O, hoặc JSON hỏng (`InvalidData`).
    pub fn read_stamp(lesson_dir: &Path) -> io::Result<Option<Self>> {
        match fs::read_to_string(lesson_dir.join(STAMP_PATH)) {
            Ok(raw) => serde_json::from_str(&raw)
                .map(Some)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Ghi dấu băm vào [`STAMP_PATH`].
    ///
    /// # Errors
    /// Lỗi I/O khi tạo `_preview/` hoặc ghi file.
    pub fn write_stamp(&self, lesson_dir: &Path) -> io::Result<()> {
        let path = lesson_dir.join(STAMP_PATH);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let raw = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        fs::write(path, raw)
    }

    /// Xóa dấu băm cũ; không có file thì thôi.
    ///
    /// # Errors
    /// Lỗi I/O khác `NotFound`.
    pub fn remove_stamp(lesson_dir: &Path) -> io::Result<()> {
        match fs::remove_file(lesson_dir.join(STAMP_PATH)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

fn files_with_suffix(dir: &Path, suffix: &str) -> io::Result<Vec<String>> {
    let mut out = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(suffix) && entry.path().is_file() {
            out.push(name);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn lesson(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("izumi_stamp_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("custom_scenes")).expect("mkdir custom_scenes");
        fs::create_dir_all(dir.join("blender_shots")).expect("mkdir blender_shots");
        dir
    }

    #[test]
    fn every_listed_input_changes_the_digest() {
        let dir = lesson("inputs");
        let inputs = [
            "visuals.toml",
            "make_visuals.py",
            "storyboard.json",
            "project.yaml",
            "thumbnail.json",
            "demo.script.vi.txt",
            "custom_scenes/Card.tsx",
            "blender_shots/b0.json",
        ];
        for name in inputs {
            fs::write(dir.join(name), "a").expect("write");
        }
        let before = InputDigest::compute(&dir).expect("digest");
        for name in inputs {
            fs::write(dir.join(name), "b").expect("rewrite");
            let after = InputDigest::compute(&dir).expect("digest");
            assert_eq!(after.changed_from(&before), vec![name.to_string()]);
            assert_ne!(after.fingerprint(), before.fingerprint());
            fs::write(dir.join(name), "a").expect("restore");
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn generated_outputs_are_not_inputs() {
        let dir = lesson("outputs");
        let before = InputDigest::compute(&dir).expect("digest");
        fs::write(dir.join("demo.visuals.json"), "{}").expect("write");
        fs::write(dir.join("layout_report.json"), "{}").expect("write");
        assert_eq!(InputDigest::compute(&dir).expect("digest"), before);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stamp_round_trips_and_removal_is_idempotent() {
        let dir = lesson("stamp");
        fs::write(dir.join("project.yaml"), "a").expect("write");
        let digest = InputDigest::compute(&dir).expect("digest");
        assert!(InputDigest::read_stamp(&dir).expect("read").is_none());
        digest.write_stamp(&dir).expect("write stamp");
        assert_eq!(InputDigest::read_stamp(&dir).expect("read"), Some(digest));
        InputDigest::remove_stamp(&dir).expect("remove");
        InputDigest::remove_stamp(&dir).expect("remove again");
        let _ = fs::remove_dir_all(&dir);
    }
}
